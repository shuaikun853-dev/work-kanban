# M4 历史查询与报表阶段联测编排（Windows / PowerShell 7）
#
# 覆盖：
# 1. 原生路径守卫通过后才创建隔离目录、复制 Debug EXE、启动实例；
# 2. 首次启动创建 schema 13 隔离数据库后写入虚构历史/日报/周报数据；
# 3. A1～A3、A5 真实 WebView2 界面联测（历史四种维度、日报、周报、月报）；
# 4. A4 模拟 M5 工作档案清理（只删除 work_items）后重启，历史与报表仍可还原；
# 5. 重启前后日报/周报/月报统计一致，只读探针核对 schema 13、快照唯一和稳定 ID。
#
# 数据全部为虚构内容；只使用 D:\WorkManager-test-data 下的隔离目录。
# 用法：pwsh -File scripts/verify/verify-m4-ui.ps1 [-Exe <path>] [-Root <dir>]

param(
    [string]$Exe = '',
    [string]$Root = ''
)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'M3VerifyCommon.ps1')

$TestRoot = $script:M3TestRoot
if ($Exe -eq '') {
    $Exe = Join-Path $script:M3RepoRoot 'target\debug\workmanager.exe'
}
$Exe = (Resolve-Path $Exe).Path
$ExeSha256 = (Get-FileHash -LiteralPath $Exe -Algorithm SHA256).Hash
$ExeSizeBytes = (Get-Item -LiteralPath $Exe).Length
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
if ($Root -eq '') {
    $Root = Join-Path $TestRoot "m4-e2e-$stamp"
}
$Root = [System.IO.Path]::GetFullPath($Root)

$AppDir = Join-Path $Root 'app'
$DataRoot = Join-Path $AppDir 'data'
$Database = Join-Path $DataRoot 'database\work.db'
$EvidenceDir = Join-Path $Root 'evidence'
$RunExe = Join-Path $AppDir 'workmanager.exe'
$Fingerprint = Join-Path $EvidenceDir 'm4-fingerprint.json'

$script:Checks = New-Object System.Collections.Generic.List[object]
$script:StartedApps = New-Object System.Collections.Generic.List[object]
$script:AppDataRoots = @{}
$script:AppStartTimes = @{}
$script:CurrentApp = $null
$script:CleanupDone = $false

function Add-Check([string]$Name, [bool]$Pass, [string]$Detail = '') {
    $script:Checks.Add([pscustomobject]@{ name = $Name; pass = $Pass; detail = $Detail })
    $status = if ($Pass) { 'PASS' } else { 'FAIL' }
    Write-Host "$status $Name$(if ($Detail -ne '') { " - $Detail" } else { '' })"
}

function Get-FreePort {
    $listener = [System.Net.Sockets.TcpListener]::new([System.Net.IPAddress]::Loopback, 0)
    $listener.Start()
    try {
        return ([System.Net.IPEndPoint]$listener.LocalEndpoint).Port
    } finally {
        $listener.Stop()
    }
}

function Wait-Cdp([int]$Port, [int]$TimeoutSeconds = 90) {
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

function Stop-M4App($Process) {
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

function Start-M4App {
    $port = Get-FreePort
    $logBase = Join-Path $Root "app-$port"
    $env:WORKMANAGER_TEST_PORTABLE_ROOT = $DataRoot
    $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--remote-debugging-port=$port"
    try {
        $process = Start-Process -FilePath $RunExe -WorkingDirectory $AppDir -PassThru `
            -RedirectStandardOutput "$logBase-out.log" `
            -RedirectStandardError "$logBase-err.log"
    } finally {
        Remove-Item Env:WORKMANAGER_TEST_PORTABLE_ROOT -ErrorAction SilentlyContinue
        Remove-Item Env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS -ErrorAction SilentlyContinue
    }
    $script:StartedApps.Add($process)
    $script:AppDataRoots[$process.Id] = $DataRoot
    $script:AppStartTimes[$process.Id] = $process.StartTime
    $script:CurrentApp = $process
    if (-not (Wait-Cdp $port 90)) {
        Stop-M4App $process
        throw ('CDP 不可用（port=' + [string]$port + '）')
    }
    Assert-M3InstanceIdentity $port $process.Id $DataRoot $Database
    return [pscustomobject]@{ Process = $process; Port = $port }
}

function Invoke-M4Cleanup {
    if ($script:CleanupDone) { return }
    $script:CleanupDone = $true
    foreach ($appProcess in @($script:StartedApps.ToArray())) {
        Stop-M4App $appProcess
    }
}

function Invoke-NodeStage([string]$Stage, [int]$Port, [string]$Compare = '') {
    $node = (Get-Command node).Source
    $inspector = Join-Path $PSScriptRoot 'inspect-m4-ui.mjs'
    $arguments = @(
        $inspector, '--port', "$Port", '--stage', $Stage, '--evidence', $EvidenceDir,
        '--data-root', $DataRoot, '--database', $Database
    )
    if ($Compare -ne '') {
        $arguments += @('--compare', $Compare)
    }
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
        throw ('Node 检查器非零退出（exit=' + [string]$exitCode + '）：' + $text.Substring(0, [Math]::Min(600, $text.Length)))
    }
}

function Invoke-PythonStage([string]$ScriptName, [string]$Stage = '') {
    $python = (Get-Command python).Source
    $script = Join-Path $PSScriptRoot $ScriptName
    $arguments = @($script, '--database', $Database)
    if ($Stage -ne '') { $arguments += @('--stage', $Stage) }
    $previousErrorAction = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        $output = & $python @arguments 2>&1
        $exitCode = [int]$LASTEXITCODE
    } finally {
        $ErrorActionPreference = $previousErrorAction
    }
    $text = ($output | Out-String).Trim()
    if ($exitCode -ne 0) {
        throw ($ScriptName + ' 非零退出（exit=' + [string]$exitCode + '）：' + $text)
    }
    return $text
}

$startedAt = Get-Date
Write-Host "M4_E2E_ROOT=$Root"
Write-Host "M4_E2E_EXE=$Exe"

try {
    # 0. 只读预检：测试根、用例根目标、数据库与证据目标全部先于任何写入。
    Assert-M3PathGuard -Kind 'test-root' -Arguments @{ Path = $TestRoot } -Label '测试根信任锚' | Out-Null
    Add-Check '原生路径守卫：测试根信任锚' $true $TestRoot
    Assert-M3PathGuard -Kind 'uat-root-target' -Arguments @{ Path = $Root } -Label 'M4 用例根目录' | Out-Null
    Add-Check '原生路径守卫：M4 用例根创建目标' $true $Root
    Assert-M3FreshRoundRoot $Root 'M4 用例根目录'
    Add-Check 'M4 用例根为新建或空目录' $true '拒绝复用旧数据库/旧证据'

    New-Item -ItemType Directory -Path $AppDir -Force | Out-Null
    New-Item -ItemType Directory -Path $EvidenceDir -Force | Out-Null
    Copy-Item -LiteralPath $Exe -Destination $RunExe -Force
    Assert-M3PathGuard -Kind 'uat-root' -Arguments @{ Path = $Root } -Label 'M4 用例根' | Out-Null
    Assert-M3PathGuard -Kind 'database-target' -Arguments @{ Path = $Database } -Label 'M4 数据库目标' | Out-Null
    Assert-M3PathGuard -Kind 'evidence-dir-target' -Arguments @{ UatRoot = $Root; Path = $EvidenceDir } -Label 'M4 证据目录' | Out-Null
    Add-Check '原生路径守卫：数据库与证据目标' $true 'database/evidence'

    # 1. 首次启动创建 schema 13 数据库；随后停止并写入虚构数据。
    $first = Start-M4App
    Add-Check '首次启动：Debug 实例身份与 schema 13 数据库' $true $Database
    Start-Sleep -Seconds 2
    Stop-M4App $first.Process

    $seedOutput = Invoke-PythonStage 'seed-m4.py'
    $seedLine = ($seedOutput -split "`r?`n" | Where-Object { $_ -like 'SEED_M4_OK=*' } | Select-Object -First 1)
    if (-not $seedLine) { throw ('种子脚本未返回 SEED_M4_OK：' + $seedOutput) }
    $seed = $seedLine.Substring('SEED_M4_OK='.Length) | ConvertFrom-Json
    Add-Check '虚构数据写入 schema 13 隔离库' ($seed.schemaVersion -eq 13 -and $seed.workItems -eq 17) ($seedLine)

    # 2. A1～A3/A5、P2-02/P2-03/P2-04 真实界面联测。
    $second = Start-M4App
    Add-Check '第二轮启动：Debug 实例身份' $true ('pid=' + [string]$second.Process.Id)
    Invoke-NodeStage 'first' $second.Port
    Add-Check 'A1～A3/A5 与 P2-02/P2-03/P2-04 检查器通过' $true 'm4-ui-first.json'
    if (-not (Test-Path -LiteralPath $Fingerprint)) {
        throw '第一轮检查器未生成 m4-fingerprint.json'
    }

    # 2.1 P1：完成 09-23 复盘后不打开该日日报，直接查周报和历史。
    Invoke-NodeStage 'refresh' $second.Port
    Add-Check 'P1 复盘后直接查询周报/历史检查器通过' $true 'm4-ui-refresh.json'
    Stop-M4App $second.Process
    Start-Sleep -Seconds 2

    # 3. A4：模拟 M5 工作档案清理，只删除 work_items。
    $cleanupOutput = Invoke-PythonStage 'cleanup-m4-archive.py'
    $cleanupLine = ($cleanupOutput -split "`r?`n" | Where-Object { $_ -like 'CLEANUP_M4_OK=*' } | Select-Object -First 1)
    if (-not $cleanupLine) { throw ('清理脚本未返回 CLEANUP_M4_OK：' + $cleanupOutput) }
    $cleanup = $cleanupLine.Substring('CLEANUP_M4_OK='.Length) | ConvertFrom-Json
    Add-Check 'A4 模拟档案清理：work_items 清空、引用级联、保留表不变' (
        $cleanup.after.work_items -eq 0 -and
        $cleanup.after.work_logs -eq 0 -and
        $cleanup.after.work_item_history -eq 0 -and
        $cleanup.after.daily_report_snapshots -eq $cleanup.before.daily_report_snapshots -and
        $cleanup.after.daily_review_items -eq $cleanup.before.daily_review_items -and
        $cleanup.after.daily_plan_items -eq $cleanup.before.daily_plan_items
    ) $cleanupLine

    $third = Start-M4App
    Add-Check '第三轮启动：清理后 Debug 实例身份' $true ('pid=' + [string]$third.Process.Id)
    Invoke-NodeStage 'cleaned' $third.Port $Fingerprint
    Add-Check 'A4 清理后历史与报表检查器通过' $true 'm4-ui-cleaned.json'
    Stop-M4App $third.Process
    Start-Sleep -Seconds 2

    # 4. 只读数据库探针与汇总。
    $probeOutput = Invoke-PythonStage 'probe-m4-db.py' 'cleaned'
    $probeLine = ($probeOutput -split "`r?`n" | Where-Object { $_ -like 'PROBE_M4_OK=*' } | Select-Object -First 1)
    if (-not $probeLine) { throw ('探针未返回 PROBE_M4_OK：' + $probeOutput) }
    $probe = $probeLine.Substring('PROBE_M4_OK='.Length) | ConvertFrom-Json
    Add-Check '只读探针：schema 13 与 0013 migration' (
        $probe.schemaVersion -eq 13 -and $probe.integrity -eq 'ok' -and
        $probe.hasMigration0013 -eq $true -and $probe.duplicateSnapshotDates -eq 0
    ) ('schema=' + [string]$probe.schemaVersion + ' snapshots=' + [string]$probe.tableCounts.daily_report_snapshots)
    Add-Check '只读探针：日报快照保留稳定事项 ID' (
        @($probe.snapshots | Where-Object { $_.workDate -eq '2026-12-08' }).Count -eq 1 -and
        $probe.tableCounts.work_items -eq 0 -and
        $probe.tableCounts.daily_review_items -gt 0
    ) ('work_items=' + [string]$probe.tableCounts.work_items)
    $refreshSnapshot = @($probe.snapshots | Where-Object { $_.workDate -eq '2026-09-23' })
    $m1Snapshot = @($probe.snapshots | Where-Object { $_.workDate -eq '2026-09-22' })
    Add-Check '只读探针：清理后快照仍保留生命周期完成事实' (
        $refreshSnapshot.Count -eq 1 -and
        $refreshSnapshot[0].reviewStatus -eq 'completed' -and
        $refreshSnapshot[0].completedItemCount -eq 1 -and
        $m1Snapshot.Count -eq 1 -and
        $m1Snapshot[0].completedItemCount -eq 1
    ) ('refreshCompleted=' + [string]$refreshSnapshot[0].completedItemCount + ' m1Completed=' + [string]$m1Snapshot[0].completedItemCount)

    $firstEvidence = Get-Content -LiteralPath (Join-Path $EvidenceDir 'm4-ui-first.json') -Raw -Encoding UTF8 | ConvertFrom-Json
    $refreshEvidence = Get-Content -LiteralPath (Join-Path $EvidenceDir 'm4-ui-refresh.json') -Raw -Encoding UTF8 | ConvertFrom-Json
    $cleanedEvidence = Get-Content -LiteralPath (Join-Path $EvidenceDir 'm4-ui-cleaned.json') -Raw -Encoding UTF8 | ConvertFrom-Json

    # 汇总数字只能来自真实执行结果：先固定本轮全部检查，再写入，最后回读复核。
    # 汇总文件写入只是证据保存，不登记为新的测试项。
    $orchestratorChecks = @($script:Checks.ToArray())
    $failed = @($orchestratorChecks | Where-Object { -not $_.pass })
    $total = [int]$firstEvidence.total + [int]$refreshEvidence.total + [int]$cleanedEvidence.total + $orchestratorChecks.Count
    $passed = [int]$firstEvidence.passed + [int]$refreshEvidence.passed + [int]$cleanedEvidence.passed + ($orchestratorChecks.Count - $failed.Count)

    $summary = [pscustomobject]@{
        task = 'M4 历史查询与报表'
        generatedAt = (Get-Date).ToUniversalTime().ToString('o')
        exe = Get-M3DisplayExePath $Exe
        exeSha256 = $ExeSha256
        exeSizeBytes = $ExeSizeBytes
        runtimeMode = 'debug-test'
        root = Get-M3DisplayPath $Root
        schemaVersion = $probe.schemaVersion
        migrationCount = $probe.migrationCount
        first = [pscustomobject]@{ passed = $firstEvidence.passed; total = $firstEvidence.total; failed = $firstEvidence.failed }
        refresh = [pscustomobject]@{ passed = $refreshEvidence.passed; total = $refreshEvidence.total; failed = $refreshEvidence.failed }
        cleaned = [pscustomobject]@{ passed = $cleanedEvidence.passed; total = $cleanedEvidence.total; failed = $cleanedEvidence.failed }
        orchestratorChecks = $orchestratorChecks
        total = $total
        passed = $passed
        failed = $failed.Count
        snapshots = $probe.snapshots
        tableCounts = $probe.tableCounts
        duplicateSnapshotDates = $probe.duplicateSnapshotDates
        seed = $seed
        cleanup = $cleanup
    }
    $summaryPath = Join-Path $EvidenceDir 'm4-e2e-summary.json'
    Write-M3SanitizedSummary $summary $summaryPath | Out-Null

    $written = Get-Content -LiteralPath $summaryPath -Raw -Encoding UTF8 | ConvertFrom-Json
    $writtenChecks = @($written.orchestratorChecks)
    $recomputedTotal = [int]$written.first.total + [int]$written.refresh.total + [int]$written.cleaned.total + $writtenChecks.Count
    $recomputedPassed = [int]$written.first.passed + [int]$written.refresh.passed + [int]$written.cleaned.passed +
        @($writtenChecks | Where-Object { $_.pass }).Count
    if (
        [int]$written.total -ne $recomputedTotal -or
        [int]$written.passed -ne $recomputedPassed -or
        ([int]$written.total - [int]$written.passed) -ne [int]$written.failed
    ) {
        throw ('汇总 JSON 与真实检查数量不一致：written=' + [string]$written.passed + '/' + [string]$written.total +
            ' recomputed=' + [string]$recomputedPassed + '/' + [string]$recomputedTotal)
    }

    Write-Host "M4_E2E_RESULT passed=$passed total=$total"
    Write-Host "M4_E2E_EVIDENCE=$summaryPath"
    if ($failed.Count -gt 0) {
        foreach ($failure in $failed) {
            Write-Host ('M4_E2E_FAILED_CHECK=' + $failure.name + ' ' + $failure.detail)
        }
        exit 1
    }
    exit 0
} catch {
    Write-Host ('M4_E2E_ERROR=' + $_.Exception.Message)
    $failed = $_.Exception.Message
    Write-Host "M4_TEST_FAIL_CLOSED=1"
    exit 1
} finally {
    Invoke-M4Cleanup
}
