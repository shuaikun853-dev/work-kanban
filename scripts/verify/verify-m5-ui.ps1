# M5 数据清理 / 备份恢复 / 附件路径真实 WebView2 界面联测编排（Windows / PowerShell 7）
#
# 覆盖：
# 1. 原生路径守卫与新建隔离根；seed-m5.py 用真实 migration 0001～0013 创建 schema 13 库；
# 2. 启动 Debug EXE，应用真实 migration 升级到 schema 15 后先跑只读探针；
# 3. inspect-m5-ui.mjs stage first：附件新增/打开/失效/重读/重选、清理预览与执行、
#    清理前后历史与报表指纹、备份/恢复/损坏备份/旧 schema 备份；
# 4. 停止后 probe after-restore 与重启后 node restart + probe restart；
# 5. 独立回滚场景：SQLite trigger 注入 → 清理失败回滚 → 移除 trigger → 重试成功；
# 6. 汇总 JSON 由真实检查数量重算并回读复核，输出 M5_E2E_RESULT / 证据路径。
#
# 数据全部为虚构内容；只使用 D:\WorkManager-test-data 下的本轮新建目录；绝不写入
# D:\WorkManager。附件“原始文件被删除”只发生在隔离的 files 目录，且由测试自身删除。
#
# 用法：
#   pwsh -File scripts/verify/verify-m5-ui.ps1 [-Exe <path>] [-Root <dir>]

param(
    [string]$Exe = '',
    [string]$Root = ''
)

$ErrorActionPreference = 'Stop'
# Python/Node 的中文输出与 JSON 证据统一按 UTF-8 解码，避免标题被代码页破坏。
$OutputEncoding = [System.Text.UTF8Encoding]::new($false)
[Console]::OutputEncoding = $OutputEncoding
$env:PYTHONIOENCODING = 'utf-8'

. (Join-Path $PSScriptRoot 'M3VerifyCommon.ps1')

$TestRoot = $script:M3TestRoot
if ($Exe -eq '') {
    $Exe = Join-Path $script:M3RepoRoot 'target\debug\workmanager.exe'
}
$Exe = (Resolve-Path $Exe).Path
$ExeSha256 = (Get-FileHash -LiteralPath $Exe -Algorithm SHA256).Hash
$ExeSizeBytes = (Get-Item -LiteralPath $Exe).Length
$script:ExeBuiltAt = (Get-Item -LiteralPath $Exe).LastWriteTime.ToUniversalTime().ToString('o')
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'

if ($Root -eq '') {
    $Root = Join-Path $TestRoot "m5-e2e-$stamp"
}
$Root = [System.IO.Path]::GetFullPath($Root)
$RollbackRoot = [System.IO.Path]::GetFullPath((Join-Path $TestRoot "m5-e2e-rollback-$stamp"))

$script:Checks = New-Object System.Collections.Generic.List[object]
$script:StartedApps = New-Object System.Collections.Generic.List[object]
$script:AppDataRoots = @{}
$script:AppStartTimes = @{}
$script:CurrentApp = $null
$script:CleanupDone = $false
$script:EvidenceDirs = @{}

function Add-M5Check([string]$Name, [bool]$Pass, [string]$Detail = '') {
    $script:Checks.Add([pscustomobject]@{ name = $Name; pass = $Pass; detail = $Detail })
    $status = if ($Pass) { 'PASS' } else { 'FAIL' }
    Write-Host "$status $Name$(if ($Detail -ne '') { ' - ' + $Detail } else { '' })"
}

function Get-M5FreePort {
    $listener = [System.Net.Sockets.TcpListener]::new([System.Net.IPAddress]::Loopback, 0)
    $listener.Start()
    try {
        return ([System.Net.IPEndPoint]$listener.LocalEndpoint).Port
    } finally {
        $listener.Stop()
    }
}

function Wait-M5Cdp([int]$Port, [int]$TimeoutSeconds = 90) {
    $deadline = (Get-Date).AddSeconds($TimeoutSeconds)
    while ((Get-Date) -lt $deadline) {
        try {
            $response = Invoke-WebRequest -Uri "http://127.0.0.1:$Port/json/list" -TimeoutSec 2 -UseBasicParsing
            if ($response.StatusCode -eq 200 -and $response.Content -match 'webSocketDebuggerUrl') {
                return $true
            }
        } catch {
            Start-Sleep -Milliseconds 300
        }
    }
    return $false
}

function Stop-M5App($Process) {
    if ($null -eq $Process) { return }
    $dataPath = $script:AppDataRoots[$Process.Id]
    $expectedStart = $script:AppStartTimes[$Process.Id]
    $owned = ($null -ne $dataPath)
    if ($owned -and $null -ne $expectedStart) {
        try {
            $Process.Refresh()
            $owned = (-not $Process.HasExited) -and ($Process.StartTime -eq $expectedStart)
        } catch {
            $owned = $false
        }
    }
    if (-not $owned) {
        Write-Host ('CLEANUP_KEEP_PROCESS pid=' + [string]$Process.Id + ' reason=not-this-round')
        return
    }
    try {
        if (-not $Process.HasExited) {
            Stop-Process -Id $Process.Id -Force -ErrorAction SilentlyContinue
            [void]$Process.WaitForExit(10000)
        }
    } catch {
        # 已退出。
    } finally {
        if (-not [string]::IsNullOrWhiteSpace($dataPath)) {
            $deadline = (Get-Date).AddSeconds(15)
            while ((Get-Date) -lt $deadline) {
                $stale = @(Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe'" -ErrorAction SilentlyContinue |
                    Where-Object { $_.CommandLine -and $_.CommandLine.Contains($dataPath) })
                if ($stale.Count -eq 0) { break }
                foreach ($child in $stale) {
                    Stop-Process -Id $child.ProcessId -Force -ErrorAction SilentlyContinue
                }
                Start-Sleep -Milliseconds 300
            }
        }
        [void]$script:AppDataRoots.Remove($Process.Id)
        [void]$script:AppStartTimes.Remove($Process.Id)
        [void]$script:StartedApps.Remove($Process)
        if ($script:CurrentApp -eq $Process) { $script:CurrentApp = $null }
    }
}

function Start-M5App([string]$RoundRoot, [string]$PickPath) {
    $appDir = Join-Path $RoundRoot 'app'
    $dataRoot = Join-Path $appDir 'data'
    $database = Join-Path $dataRoot 'database\work.db'
    $runExe = Join-Path $appDir 'workmanager.exe'
    $port = Get-M5FreePort
    $logBase = Join-Path $RoundRoot ("app-" + [string]$port)
    $env:WORKMANAGER_TEST_PORTABLE_ROOT = $dataRoot
    $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--remote-debugging-port=$port"
    # 文件选择器调试接缝：每次选择都重新读取该文件内容作为路径。
    $env:WORKMANAGER_TEST_ATTACHMENT_PATH = "@$PickPath"
    try {
        $process = Start-Process -FilePath $runExe -WorkingDirectory $appDir -PassThru `
            -RedirectStandardOutput "$logBase-out.log" `
            -RedirectStandardError "$logBase-err.log"
    } finally {
        Remove-Item Env:WORKMANAGER_TEST_PORTABLE_ROOT -ErrorAction SilentlyContinue
        Remove-Item Env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS -ErrorAction SilentlyContinue
        Remove-Item Env:WORKMANAGER_TEST_ATTACHMENT_PATH -ErrorAction SilentlyContinue
    }
    $script:StartedApps.Add($process)
    $script:AppDataRoots[$process.Id] = $dataRoot
    $script:AppStartTimes[$process.Id] = $process.StartTime
    $script:CurrentApp = $process
    if (-not (Wait-M5Cdp $port 90)) {
        Stop-M5App $process
        throw ('CDP 不可用（port=' + [string]$port + '）')
    }
    Assert-M3InstanceIdentity $port $process.Id $dataRoot $database
    return [pscustomobject]@{ Process = $process; Port = $port; DataRoot = $dataRoot; Database = $database }
}

function Invoke-M5Cleanup {
    if ($script:CleanupDone) { return }
    $script:CleanupDone = $true
    foreach ($appProcess in @($script:StartedApps.ToArray())) {
        Stop-M5App $appProcess
    }
    Remove-Item Env:PYTHONIOENCODING -ErrorAction SilentlyContinue
}

function Get-M5MarkerJson([string]$Text, [string]$Prefix) {
    $line = @($Text -split "`r?`n" | Where-Object { $_.Trim().StartsWith($Prefix) } | Select-Object -First 1)
    if ($line.Count -eq 0) {
        throw ('脚本未返回 ' + $Prefix + '：' + $Text)
    }
    return ($line[0].Trim().Substring($Prefix.Length) | ConvertFrom-Json)
}

function Invoke-M5Python([string]$ScriptName, [string[]]$Arguments) {
    $python = (Get-Command python).Source
    $script = Join-Path $PSScriptRoot $ScriptName
    $all = @($script) + $Arguments
    $previousErrorAction = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        $output = & $python @all 2>&1
        $exitCode = [int]$LASTEXITCODE
    } finally {
        $ErrorActionPreference = $previousErrorAction
    }
    $text = (@($output) | Out-String).Trim()
    if ($exitCode -ne 0) {
        throw ($ScriptName + ' 非零退出（exit=' + [string]$exitCode + '）：' + $text)
    }
    return $text
}

function Invoke-M5NodeStage(
    [int]$Port,
    [string]$Stage,
    [string]$FactsPath,
    [string]$EvidenceDir,
    [string]$DataRoot,
    [string]$Database
) {
    $node = (Get-Command node).Source
    $inspector = Join-Path $PSScriptRoot 'inspect-m5-ui.mjs'
    $arguments = @(
        $inspector, '--port', "$Port", '--stage', $Stage, '--evidence', $EvidenceDir,
        '--data-root', $DataRoot, '--database', $Database, '--facts', $FactsPath
    )
    $previousErrorAction = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        $output = @()
        & $node @arguments 2>&1 | Tee-Object -Variable output | Out-Host
        $exitCode = [int]$LASTEXITCODE
    } finally {
        $ErrorActionPreference = $previousErrorAction
    }
    if ($exitCode -ne 0) {
        $text = ($output | Out-String).Trim()
        throw ('Node 检查器非零退出（stage=' + $Stage + ' exit=' + [string]$exitCode + '）：' +
            $text.Substring(0, [Math]::Min(1000, $text.Length)))
    }
    $evidenceFile = Join-Path $EvidenceDir ("m5-ui-$Stage.json")
    if (-not (Test-Path -LiteralPath $evidenceFile -PathType Leaf)) {
        throw ('检查器未生成证据：' + $evidenceFile)
    }
    $payload = Get-Content -LiteralPath $evidenceFile -Raw -Encoding UTF8 | ConvertFrom-Json
    if ([int]$payload.total -ne ([int]$payload.passed + [int]$payload.failed)) {
        throw ('阶段证据计数不一致：' + $evidenceFile)
    }
    Add-M5Check ("检查器阶段 " + $Stage) ([int]$payload.failed -eq 0) `
        ('passed=' + [string]$payload.passed + ' total=' + [string]$payload.total)
    return [pscustomobject]@{ Stage = $Stage; Path = $evidenceFile; Payload = $payload }
}

function Invoke-M5Probe(
    [string]$Database,
    [string]$Stage,
    [string]$FactsPath,
    [string]$BackupsDir
) {
    $text = Invoke-M5Python 'probe-m5-db.py' @(
        '--database', $Database, '--stage', $Stage, '--facts', $FactsPath,
        '--backups-dir', $BackupsDir
    )
    return Get-M5MarkerJson $text 'PROBE_M5_OK='
}

function New-M5Round([string]$RoundRoot) {
    $appDir = Join-Path $RoundRoot 'app'
    $dataRoot = Join-Path $appDir 'data'
    $databaseDir = Join-Path $dataRoot 'database'
    $database = Join-Path $databaseDir 'work.db'
    $backupsDir = Join-Path $dataRoot 'backups'
    $filesDir = Join-Path $RoundRoot 'files'
    $evidenceDir = Join-Path $RoundRoot 'evidence'

    Assert-M3PathGuard -Kind 'test-root' -Arguments @{ Path = $TestRoot } -Label '测试根信任锚' | Out-Null
    Add-M5Check '原生路径守卫：测试根信任锚' $true $TestRoot
    Assert-M3PathGuard -Kind 'uat-root-target' -Arguments @{ Path = $RoundRoot } -Label 'M5 用例根目录' | Out-Null
    Add-M5Check '原生路径守卫：M5 用例根创建目标' $true (Get-M3DisplayPath $RoundRoot)
    Assert-M3FreshRoundRoot $RoundRoot 'M5 用例根目录'
    Add-M5Check 'M5 用例根为新建或空目录' $true '拒绝复用旧数据库/旧证据'

    New-Item -ItemType Directory -Path $databaseDir -Force | Out-Null
    New-Item -ItemType Directory -Path $backupsDir -Force | Out-Null
    New-Item -ItemType Directory -Path $filesDir -Force | Out-Null
    New-Item -ItemType Directory -Path $evidenceDir -Force | Out-Null
    Copy-Item -LiteralPath $Exe -Destination (Join-Path $appDir 'workmanager.exe') -Force

    Assert-M3PathGuard -Kind 'uat-root' -Arguments @{ Path = $RoundRoot } -Label 'M5 用例根' | Out-Null
    Assert-M3PathGuard -Kind 'database-target' -Arguments @{ Path = $database } -Label 'M5 数据库目标' | Out-Null
    Assert-M3PathGuard -Kind 'uat-root' -Arguments @{ Path = $filesDir } -Label 'M5 附件目录' | Out-Null
    Assert-M3PathGuard -Kind 'uat-root' -Arguments @{ Path = $backupsDir } -Label 'M5 备份目录' | Out-Null
    Assert-M3PathGuard -Kind 'evidence-dir-target' -Arguments @{ UatRoot = $RoundRoot; Path = $evidenceDir } -Label 'M5 证据目录' | Out-Null
    Add-M5Check '原生路径守卫：数据库/附件/备份/证据目标' $true 'database/files/backups/evidence'
    $script:EvidenceDirs[$RoundRoot] = $evidenceDir

    return [pscustomobject]@{
        Root = $RoundRoot
        AppDir = $appDir
        DataRoot = $dataRoot
        Database = $database
        BackupsDir = $backupsDir
        FilesDir = $filesDir
        EvidenceDir = $evidenceDir
        PickPath = (Join-Path $filesDir 'pick-path.txt')
        FactsPath = (Join-Path $evidenceDir 'm5-seed-facts.json')
    }
}

function Seed-M5Round($Round) {
    $seedText = Invoke-M5Python 'seed-m5.py' @(
        '--root', $Round.Root, '--database', $Round.Database,
        '--files-dir', $Round.FilesDir, '--backups-dir', $Round.BackupsDir
    )
    $seed = Get-M5MarkerJson $seedText 'SEED_M5_OK='
    Add-M5Check 'seed-m5.py 创建 schema 13 隔离库' (
        [int]$seed.schemaVersion -eq 13 -and
        [int]$seed.workItems -eq 5 -and
        [string]$seed.dueItemId -eq 'm5-item-due' -and
        [string]$seed.attachItemId -eq 'm5-item-attach'
    ) ('schema=' + [string]$seed.schemaVersion + ' items=' + [string]$seed.workItems + ' W=' + [string]$seed.dates.w)

    # 只把 UI 检查需要的事实写入证据；绝对路径不进入证据 JSON。
    $facts = [ordered]@{
        schemaVersion = $seed.schemaVersion
        today = $seed.today
        workItems = $seed.workItems
        dates = $seed.dates
        week = $seed.week
        month = $seed.month
        dueItemId = $seed.dueItemId
        freshItemId = $seed.freshItemId
        abandonedItemId = $seed.abandonedItemId
        openItemId = $seed.openItemId
        attachItemId = $seed.attachItemId
        oldBackupItemId = $seed.oldBackupItemId
        dueEnteredOn = $seed.dueEnteredOn
        freshEnteredOn = $seed.freshEnteredOn
        abandonedEnteredOn = $seed.abandonedEnteredOn
        expectedDueOn = $seed.expectedDueOn
        dueOnIsToday = $seed.dueOnIsToday
        titles = $seed.titles
        attachmentNames = $seed.attachmentNames
        hashes = $seed.hashes
        backupFiles = $seed.backupFiles
    }
    Assert-M3PathGuard -Kind 'evidence-file' -Arguments @{
        UatRoot = $Round.Root; EvidenceDirectory = $Round.EvidenceDir; Path = $Round.FactsPath
    } -Label 'M5 种子事实' | Out-Null
    Write-M3SanitizedSummary $facts $Round.FactsPath | Out-Null
    return $seed
}

function Invoke-M5PythonInline([string]$Code, [string[]]$Arguments) {
    $python = (Get-Command python).Source
    $previousErrorAction = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        # 通过 stdin 传入代码，避免 Windows PowerShell 5.1 向原生进程传参时剥离引号。
        $output = @($Code) | & $python - @Arguments 2>&1
        $exitCode = [int]$LASTEXITCODE
    } finally {
        $ErrorActionPreference = $previousErrorAction
    }
    if ($exitCode -ne 0) {
        throw ('Python 内联命令失败（exit=' + [string]$exitCode + '）：' + ((@($output) | Out-String).Trim()))
    }
    return ((@($output) | Out-String).Trim())
}

$startedAt = Get-Date
$exeDisplay = Get-M3DisplayExePath $Exe
Write-Host "M5_E2E_ROOT=$Root"
Write-Host "M5_E2E_ROLLBACK_ROOT=$RollbackRoot"
Write-Host "M5_E2E_EXE=$exeDisplay"
Write-Host "M5_E2E_EXE_SHA256=$ExeSha256"

try {
    # 0. 主场景隔离根与脚本静态校验。
    $main = New-M5Round $Root

    $parserErrors = $null
    $parserTokens = $null
    [System.Management.Automation.Language.Parser]::ParseFile($PSCommandPath, [ref]$parserTokens, [ref]$parserErrors) | Out-Null
    Add-M5Check 'PowerShell 解析器校验 verify-m5-ui.ps1' (@($parserErrors).Count -eq 0) `
        ('errors=' + [string]@($parserErrors).Count)

    $previousErrorAction = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        $nodeCheckOutput = & node --check (Join-Path $PSScriptRoot 'inspect-m5-ui.mjs') 2>&1
        $nodeCheckExit = [int]$LASTEXITCODE
    } finally {
        $ErrorActionPreference = $previousErrorAction
    }
    Add-M5Check 'node --check inspect-m5-ui.mjs' ($nodeCheckExit -eq 0) `
        ((@($nodeCheckOutput) | Out-String).Trim())

    $pythonAst = @'
import ast, sys
ast.parse(open(sys.argv[1], encoding="utf-8").read())
print("PY_AST_OK")
'@
    $pythonAstOutput = Invoke-M5PythonInline $pythonAst @((Join-Path $PSScriptRoot 'seed-m5.py'))
    Add-M5Check 'Python AST 校验 seed-m5.py' ($pythonAstOutput -match 'PY_AST_OK') 'ok'
    $pythonAstOutput = Invoke-M5PythonInline $pythonAst @((Join-Path $PSScriptRoot 'probe-m5-db.py'))
    Add-M5Check 'Python AST 校验 probe-m5-db.py' ($pythonAstOutput -match 'PY_AST_OK') 'ok'

    # 1. schema 13 种子 → 启动 → schema 15 → 启动后只读探针。
    $mainSeed = Seed-M5Round $main
    $firstApp = Start-M5App $main.Root $main.PickPath
    Add-M5Check '首次启动：Debug 实例身份与 schema 15 数据库' $true (Get-M3DisplayPath $main.Database)

    $probeFirst = Invoke-M5Probe $main.Database 'first' $main.FactsPath $main.BackupsDir
    Add-M5Check '只读探针(first)：schema 15 / attachments / 0014 / 0015' (
        [int]$probeFirst.schemaVersion -eq 15 -and
        [string]$probeFirst.integrity -eq 'ok' -and
        [int]$probeFirst.migrationCount -eq 15 -and
        $probeFirst.hasAttachmentTable -eq $true -and
        $probeFirst.migrationHas0014 -eq $true -and
        $probeFirst.migrationHas0015 -eq $true
    ) ('schema=' + [string]$probeFirst.schemaVersion + ' migrations=' + [string]$probeFirst.migrationCount)
    Add-M5Check '只读探针(first)：五个夹具事项全部存在且附件表为空' (
        $probeFirst.dueItemPresent -eq $true -and
        $probeFirst.freshItemPresent -eq $true -and
        $probeFirst.abandonedItemPresent -eq $true -and
        $probeFirst.openItemPresent -eq $true -and
        [int]$probeFirst.tableCounts.attachments -eq 0
    ) ('items=' + [string]$probeFirst.tableCounts.work_items + ' attachments=' + [string]$probeFirst.tableCounts.attachments)
    Add-M5Check '只读探针(first)：W/K/O 快照与 W 快照稳定 ID/标题' (
        $probeFirst.wSnapshotPresent -eq $true -and
        $probeFirst.wSnapshotHasDueId -eq $true -and
        $probeFirst.wSnapshotHasDueTitle -eq $true -and
        $probeFirst.kSnapshotPresent -eq $true -and
        $probeFirst.oSnapshotPresent -eq $true -and
        [int]$probeFirst.tableCounts.work_items -eq 5
    ) ('snapshots=' + [string]@($probeFirst.snapshotDates).Count)
    Add-M5Check '只读探针(first)：两份种子备份可枚举' (
        @($probeFirst.backups).Contains($mainSeed.backupFiles.corrupt) -and
        @($probeFirst.backups).Contains($mainSeed.backupFiles.oldSchema)
    ) (($probeFirst.backups -join ', '))
    $abandonedDate = [string]$mainSeed.abandonedEnteredOn
    Add-M5Check '只读探针(first)：ABANDONED 进入日无计划/无快照（覆盖修复后真实路径）' (
        -not (@($probeFirst.snapshotDates) -contains $abandonedDate) -and
        -not (@($probeFirst.dailyPlanDates) -contains $abandonedDate)
    ) ('abandonedEnteredOn=' + $abandonedDate +
        ' snapshots=' + (@($probeFirst.snapshotDates) -join ',') +
        ' plans=' + (@($probeFirst.dailyPlanDates) -join ','))

    # 2. 真实界面主场景。
    $firstEvidence = Invoke-M5NodeStage $firstApp.Port 'first' $main.FactsPath $main.EvidenceDir $main.DataRoot $main.Database
    Stop-M5App $firstApp.Process
    Start-Sleep -Seconds 2

    # 3. 主场景最终状态（附件重选后保留 1 条；清理/恢复后 DUE 等已删除，O 已清空）。
    $probeAfterRestore = Invoke-M5Probe $main.Database 'after-restore' $main.FactsPath $main.BackupsDir
    Add-M5Check '只读探针(after-restore)：清理/恢复后生命周期与 schema' (
        [int]$probeAfterRestore.schemaVersion -eq 14 -and
        [string]$probeAfterRestore.integrity -eq 'ok' -and
        $probeAfterRestore.dueItemPresent -eq $false -and
        $probeAfterRestore.abandonedItemPresent -eq $false -and
        $probeAfterRestore.freshItemPresent -eq $true -and
        $probeAfterRestore.openItemPresent -eq $true
    ) ('work_items=' + [string]$probeAfterRestore.tableCounts.work_items +
        ' attachments=' + [string]$probeAfterRestore.tableCounts.attachments)
    Add-M5Check '只读探针(after-restore)：O 计划/快照已删除、K 保留、W 快照仍含 DUE' (
        $probeAfterRestore.oPlanPresent -eq $false -and
        $probeAfterRestore.oSnapshotPresent -eq $false -and
        $probeAfterRestore.kPlanPresent -eq $true -and
        $probeAfterRestore.kSnapshotPresent -eq $true -and
        $probeAfterRestore.wSnapshotHasDueId -eq $true -and
        $probeAfterRestore.wSnapshotHasDueTitle -eq $true
    ) ('snapshotDates=' + (@($probeAfterRestore.snapshotDates) -join ', '))
    Add-M5Check '只读探针(after-restore)：DUE/ABANDONED 关联记录已清理，附件路径保留 1 条' (
        [int]$probeAfterRestore.tableCounts.work_logs -eq 0 -and
        [int]$probeAfterRestore.tableCounts.subtasks -eq 0 -and
        [int]$probeAfterRestore.tableCounts.attachments -eq 1
    ) ('logs=' + [string]$probeAfterRestore.tableCounts.work_logs +
        ' subtasks=' + [string]$probeAfterRestore.tableCounts.subtasks +
        ' attachments=' + [string]$probeAfterRestore.tableCounts.attachments)
    $preRestoreFiles = @($probeAfterRestore.backups | Where-Object { $_ -like 'workmanager-prerestore-*' })
    $newManualFiles = @($probeAfterRestore.backups | Where-Object {
            $_ -like 'workmanager-backup-*' -and
            $_ -ne $mainSeed.backupFiles.corrupt -and
            $_ -ne $mainSeed.backupFiles.oldSchema
        })
    Add-M5Check '只读探针(after-restore)：备份列表含 prerestore 与新建手动备份' (
        $preRestoreFiles.Count -ge 1 -and $newManualFiles.Count -ge 1
    ) (($probeAfterRestore.backups -join ', '))
    $invalidBackupNames = @($probeAfterRestore.backups | Where-Object {
            $_ -notmatch '^workmanager-(backup|prerestore)-\d{8}T\d{6}\d{3}-[0-9a-fA-F]{4}\.db$'
        })
    Add-M5Check '只读探针(after-restore)：备份列表只含可恢复文件（排除 WAL/SHM 附属文件）' (
        $invalidBackupNames.Count -eq 0
    ) (($invalidBackupNames -join ', '))

    # 4. 重启后：O 不被 backfill/report 重新生成；K/OPEN/FRESH/备份保留。
    $restartApp = Start-M5App $main.Root $main.PickPath
    Add-M5Check '重启：Debug 实例身份' $true ('pid=' + [string]$restartApp.Process.Id)
    $restartEvidence = Invoke-M5NodeStage $restartApp.Port 'restart' $main.FactsPath $main.EvidenceDir $main.DataRoot $main.Database
    Stop-M5App $restartApp.Process
    Start-Sleep -Seconds 2

    $probeRestart = Invoke-M5Probe $main.Database 'restart' $main.FactsPath $main.BackupsDir
    Add-M5Check '只读探针(restart)：重启后 schema/事项/附件' (
        [int]$probeRestart.schemaVersion -eq 14 -and
        [string]$probeRestart.integrity -eq 'ok' -and
        $probeRestart.dueItemPresent -eq $false -and
        $probeRestart.abandonedItemPresent -eq $false -and
        $probeRestart.freshItemPresent -eq $true -and
        $probeRestart.openItemPresent -eq $true -and
        [int]$probeRestart.tableCounts.attachments -eq 1
    ) ('schema=' + [string]$probeRestart.schemaVersion + ' attachments=' + [string]$probeRestart.tableCounts.attachments)
    Add-M5Check '只读探针(restart)：backfill 后 O 日期仍无快照/计划，K 仍可读' (
        $probeRestart.oSnapshotPresent -eq $false -and
        $probeRestart.oPlanPresent -eq $false -and
        $probeRestart.kSnapshotPresent -eq $true -and
        $probeRestart.kPlanPresent -eq $true -and
        $probeRestart.wSnapshotHasDueId -eq $true -and
        $probeRestart.wSnapshotHasDueTitle -eq $true
    ) ('snapshots=' + (@($probeRestart.snapshotDates) -join ', '))
    Add-M5Check '只读探针(restart)：备份保留 prerestore 条目' (
        @($probeRestart.backups | Where-Object { $_ -like 'workmanager-prerestore-*' }).Count -ge 1
    ) (($probeRestart.backups -join ', '))

    # 5. 附件文件事实：原始文件由测试删除；重选文件存在且哈希未变。
    $originalPath = Join-Path $main.FilesDir $mainSeed.attachmentNames.original
    $replacementPath = Join-Path $main.FilesDir $mainSeed.attachmentNames.replacement
    $replacementHash = (Get-FileHash -LiteralPath $replacementPath -Algorithm SHA256).Hash.ToLowerInvariant()
    $pickPathContent = (Get-Content -LiteralPath $main.PickPath -Raw -Encoding UTF8).Trim()
    Add-M5Check '附件文件：原始文件已被测试删除，重选文件哈希不变' (
        -not (Test-Path -LiteralPath $originalPath) -and
        (Test-Path -LiteralPath $replacementPath) -and
        $replacementHash -eq ([string]$mainSeed.hashes.replacement).ToLowerInvariant()
    ) ('replacementSha256=' + $replacementHash)
    Add-M5Check '附件文件：pick-path.txt 已指向重选文件' (
        $pickPathContent -eq [System.IO.Path]::GetFullPath($replacementPath)
    ) 'pick-path 已更新'

    # 6. 回滚场景：触发器注入 → 清理失败 → 移除触发器 → 重试成功。
    $rollback = New-M5Round $RollbackRoot
    $rollbackSeed = Seed-M5Round $rollback
    Assert-M3PathGuard -Kind 'database' -Arguments @{ Path = $rollback.Database } -Label '回滚场景数据库' | Out-Null
    $injectCode = @'
import sqlite3, sys
connection = sqlite3.connect(sys.argv[1])
connection.execute("CREATE TRIGGER m5_fail_delete BEFORE DELETE ON work_items BEGIN SELECT RAISE(ABORT, 'injected cleanup failure'); END;")
connection.commit()
trigger = connection.execute("SELECT name FROM sqlite_master WHERE type='trigger' AND name='m5_fail_delete'").fetchone()
connection.close()
if not trigger:
    raise SystemExit(3)
print("TRIGGER_INJECTED_OK")
'@
    $injectOutput = Invoke-M5PythonInline $injectCode @($rollback.Database)
    Add-M5Check '回滚场景：注入 m5_fail_delete SQLite 触发器' ($injectOutput -match 'TRIGGER_INJECTED_OK') 'trigger ready'

    $rollbackApp = Start-M5App $rollback.Root $rollback.PickPath
    Add-M5Check '回滚场景：Debug 实例身份' $true ('pid=' + [string]$rollbackApp.Process.Id)
    $rollbackEvidence = Invoke-M5NodeStage $rollbackApp.Port 'rollback' $rollback.FactsPath $rollback.EvidenceDir $rollback.DataRoot $rollback.Database
    Stop-M5App $rollbackApp.Process
    Start-Sleep -Seconds 2

    $probeRollback = Invoke-M5Probe $rollback.Database 'after-cleanup' $rollback.FactsPath $rollback.BackupsDir
    Add-M5Check '只读探针(rollback)：清理失败后 DUE/ABANDONED 与日志仍在' (
        [int]$probeRollback.schemaVersion -eq 14 -and
        [string]$probeRollback.integrity -eq 'ok' -and
        $probeRollback.dueItemPresent -eq $true -and
        $probeRollback.abandonedItemPresent -eq $true -and
        [int]$probeRollback.tableCounts.work_logs -eq 1 -and
        $probeRollback.oSnapshotPresent -eq $true
    ) ('work_items=' + [string]$probeRollback.tableCounts.work_items +
        ' logs=' + [string]$probeRollback.tableCounts.work_logs)

    $dropCode = @'
import sqlite3, sys
connection = sqlite3.connect(sys.argv[1])
connection.execute("DROP TRIGGER IF EXISTS m5_fail_delete")
connection.commit()
trigger = connection.execute("SELECT name FROM sqlite_master WHERE type='trigger' AND name='m5_fail_delete'").fetchone()
connection.close()
if trigger:
    raise SystemExit(3)
print("TRIGGER_DROPPED_OK")
'@
    $dropOutput = Invoke-M5PythonInline $dropCode @($rollback.Database)
    Add-M5Check '回滚场景：移除故障注入触发器' ($dropOutput -match 'TRIGGER_DROPPED_OK') 'trigger removed'

    $retryApp = Start-M5App $rollback.Root $rollback.PickPath
    Add-M5Check '重试场景：Debug 实例身份' $true ('pid=' + [string]$retryApp.Process.Id)
    $retryEvidence = Invoke-M5NodeStage $retryApp.Port 'rollback-retry' $rollback.FactsPath $rollback.EvidenceDir $retryApp.DataRoot $retryApp.Database
    Stop-M5App $retryApp.Process
    Start-Sleep -Seconds 2

    $probeRetry = Invoke-M5Probe $rollback.Database 'after-restore' $rollback.FactsPath $rollback.BackupsDir
    Add-M5Check '只读探针(retry)：移除触发器后 DUE/ABANDONED 已删除，O 已清理' (
        [int]$probeRetry.schemaVersion -eq 14 -and
        [string]$probeRetry.integrity -eq 'ok' -and
        $probeRetry.dueItemPresent -eq $false -and
        $probeRetry.abandonedItemPresent -eq $false -and
        $probeRetry.freshItemPresent -eq $true -and
        $probeRetry.openItemPresent -eq $true -and
        $probeRetry.oSnapshotPresent -eq $false -and
        $probeRetry.oPlanPresent -eq $false -and
        [int]$probeRetry.tableCounts.work_logs -eq 0
    ) ('work_items=' + [string]$probeRetry.tableCounts.work_items +
        ' logs=' + [string]$probeRetry.tableCounts.work_logs)

    # 7. 汇总：只按真实检查数量重算，写入后回读复核。
    $orchestratorChecks = @($script:Checks.ToArray())
    $failed = @($orchestratorChecks | Where-Object { -not $_.pass })
    $nodeEvidences = @(
        $firstEvidence, $restartEvidence, $rollbackEvidence, $retryEvidence
    )
    $total = $orchestratorChecks.Count + ($nodeEvidences | ForEach-Object { [int]$_.Payload.total } | Measure-Object -Sum).Sum
    $passed = ($orchestratorChecks.Count - $failed.Count) +
        ($nodeEvidences | ForEach-Object { [int]$_.Payload.passed } | Measure-Object -Sum).Sum

    $summary = [pscustomobject]@{
        task = 'M5 数据清理、备份恢复与附件路径'
        generatedAt = (Get-Date).ToUniversalTime().ToString('o')
        exe = $exeDisplay
        exeSha256 = $ExeSha256
        exeSizeBytes = $ExeSizeBytes
        exeBuildCommand = 'npm run tauri -- build --debug --no-bundle'
        exeBuiltAt = $script:ExeBuiltAt
        runtimeMode = 'debug-test'
        root = Get-M3DisplayPath $Root
        rollbackRoot = Get-M3DisplayPath $RollbackRoot
        schemaVersion = [int]$probeRestart.schemaVersion
        knownFindings = @(
            [pscustomobject]@{
                id = 'M5-ABANDONED-ENTRY-SNAPSHOT'
                status = 'fixed-and-verified'
                summary = '修复前：已放弃事项进入 abandoned 状态的业务日若没有计划/复盘/快照，执行清理返回 cleanup-snapshot-missing。修复后：RetentionService::refresh_dates 只为 completed 事项收集/要求 entered_on 快照日期；abandoned 进入日没有每日数据也能正常清理。'
                fix = 'crates/workmanager-core/src/maintenance/retention.rs：refresh_dates 增加 lifecycle_status == completed 条件。'
                regressionTest = 'crates/workmanager-core/tests/retention.rs::abandoned_item_without_a_daily_snapshot_can_still_be_cleaned（cargo test --test retention，7/7 PASS）'
                e2eEvidence = 'seed 中 ABANDONED 进入日已无计划/无快照；probe first 断言该日无 plan/snapshot，清理预览与执行仍将 ABANDONED 删除；证据见 m5-e2e-summary.json / m5-retention-regression.json。'
                preFixEvidence = 'm5-defect-abandoned-snapshot.json（上一轮修复前复现，保留原始证据）。'
            },
            [pscustomobject]@{
                id = 'DEV-EXE-DEVURL'
                status = 'test-tooling-note'
                summary = 'cargo build 生成的 Debug EXE 使用 devUrl http://localhost:1420，不能独立启动；本轮验证使用 npm run tauri -- build --debug --no-bundle 的内嵌资源产物。'
                evidence = 'm5-debug-artifact-devurl-evidence.json'
            }
        )
        seed = [pscustomobject]@{
            today = $mainSeed.today
            w = $mainSeed.dates.w
            o = $mainSeed.dates.o
            k = $mainSeed.dates.k
            expectedDueOn = $mainSeed.expectedDueOn
            dueOnIsToday = $mainSeed.dueOnIsToday
            attachmentOriginalHash = $mainSeed.hashes.original
            attachmentReplacementHash = $mainSeed.hashes.replacement
        }
        first = [pscustomobject]@{ passed = $firstEvidence.Payload.passed; total = $firstEvidence.Payload.total; failed = $firstEvidence.Payload.failed }
        restart = [pscustomobject]@{ passed = $restartEvidence.Payload.passed; total = $restartEvidence.Payload.total; failed = $restartEvidence.Payload.failed }
        rollback = [pscustomobject]@{ passed = $rollbackEvidence.Payload.passed; total = $rollbackEvidence.Payload.total; failed = $rollbackEvidence.Payload.failed }
        rollbackRetry = [pscustomobject]@{ passed = $retryEvidence.Payload.passed; total = $retryEvidence.Payload.total; failed = $retryEvidence.Payload.failed }
        probeFirst = [pscustomobject]@{
            tableCounts = $probeFirst.tableCounts
            snapshotDates = $probeFirst.snapshotDates
            backups = $probeFirst.backups
        }
        probeAfterRestore = [pscustomobject]@{
            tableCounts = $probeAfterRestore.tableCounts
            snapshotDates = $probeAfterRestore.snapshotDates
            dailyPlanDates = $probeAfterRestore.dailyPlanDates
            backups = $probeAfterRestore.backups
        }
        probeRestart = [pscustomobject]@{
            tableCounts = $probeRestart.tableCounts
            snapshotDates = $probeRestart.snapshotDates
            dailyPlanDates = $probeRestart.dailyPlanDates
            backups = $probeRestart.backups
        }
        probeRollback = [pscustomobject]@{
            tableCounts = $probeRollback.tableCounts
            snapshotDates = $probeRollback.snapshotDates
        }
        probeRetry = [pscustomobject]@{
            tableCounts = $probeRetry.tableCounts
            snapshotDates = $probeRetry.snapshotDates
            dailyPlanDates = $probeRetry.dailyPlanDates
        }
        attachmentReplacementSha256 = $replacementHash
        orchestratorChecks = $orchestratorChecks
        total = $total
        passed = $passed
        failed = $failed.Count
    }
    $summaryPath = Join-Path $main.EvidenceDir 'm5-e2e-summary.json'
    Assert-M3PathGuard -Kind 'evidence-file' -Arguments @{
        UatRoot = $main.Root; EvidenceDirectory = $main.EvidenceDir; Path = $summaryPath
    } -Label 'M5 汇总证据' | Out-Null
    Write-M3SanitizedSummary $summary $summaryPath | Out-Null

    $written = Get-Content -LiteralPath $summaryPath -Raw -Encoding UTF8 | ConvertFrom-Json
    $writtenChecks = @($written.orchestratorChecks)
    $recomputedTotal = $writtenChecks.Count +
        [int]$written.first.total + [int]$written.restart.total +
        [int]$written.rollback.total + [int]$written.rollbackRetry.total
    $recomputedPassed = @($writtenChecks | Where-Object { $_.pass }).Count +
        [int]$written.first.passed + [int]$written.restart.passed +
        [int]$written.rollback.passed + [int]$written.rollbackRetry.passed
    if (
        [int]$written.total -ne $recomputedTotal -or
        [int]$written.passed -ne $recomputedPassed -or
        ([int]$written.total - [int]$written.passed) -ne [int]$written.failed
    ) {
        throw ('汇总 JSON 与真实检查数量不一致：written=' + [string]$written.passed + '/' + [string]$written.total +
            ' recomputed=' + [string]$recomputedPassed + '/' + [string]$recomputedTotal)
    }

    Write-Host "M5_E2E_RESULT passed=$passed total=$total"
    Write-Host "M5_E2E_EVIDENCE=$summaryPath"
    if ($failed.Count -gt 0) {
        foreach ($failure in $failed) {
            Write-Host ('M5_E2E_FAILED_CHECK=' + $failure.name + ' ' + $failure.detail)
        }
        exit 1
    }
    exit 0
} catch {
    Write-Host ('M5_E2E_ERROR=' + $_.Exception.Message)
    Write-Host 'M5_TEST_FAIL_CLOSED=1'
    exit 1
} finally {
    Invoke-M5Cleanup
}
