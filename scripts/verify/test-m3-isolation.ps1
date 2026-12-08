# M3 联测隔离专项：
# 1. 目录联接（Junction）作为本轮根目录时，verify-m3-ui.ps1 必须在创建目录/写时钟/启动前
#    fail-closed；目标已有 evidence 目录和旧汇总时仍零写入、零清理，汇总只输出到终端；
# 2. 同一 Debug EXE 的另一个实例（独立便携根目录）在 M3 联测期间必须持续存活，联测只操作
#    本轮进程与仍属于本轮安装的资源；
# 3. 种子/探针把原始绝对路径交给原生守卫：经 Junction 的数据库路径必须被拒绝且不写库。
param([string]$Exe = '')

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'M3VerifyCommon.ps1')

if ($Exe -eq '') { $Exe = Join-Path $script:M3RepoRoot 'target\debug\workmanager.exe' }
$Exe = (Resolve-Path $Exe).Path
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$TestRoot = $script:M3TestRoot
$ToastShortcut = Get-M3ShortcutPath $script:M3DebugShortcutName
$script:Checks = New-Object System.Collections.Generic.List[object]
$script:Decoy = $null
$script:DecoyRoot = ''

function Add-Check([string]$Name, [bool]$Pass, [string]$Detail = '') {
    $script:Checks.Add([pscustomobject]@{ name = $Name; pass = $Pass; detail = $Detail })
    $status = if ($Pass) { 'PASS' } else { 'FAIL' }
    Write-Host "$status $Name$(if ($Detail -ne '') { " - $Detail" } else { '' })"
}

function Stop-Decoy {
    if ($null -eq $script:Decoy) { return }
    try {
        if (-not $script:Decoy.HasExited) {
            Stop-Process -Id $script:Decoy.Id -Force -ErrorAction SilentlyContinue
            [void]$script:Decoy.WaitForExit(10000)
        }
    } catch { }
    if (-not [string]::IsNullOrWhiteSpace($script:DecoyRoot)) {
        Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe'" -ErrorAction SilentlyContinue |
            Where-Object { $_.CommandLine -and $_.CommandLine.Contains($script:DecoyRoot) } |
            ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
    }
    $script:Decoy = $null
}

function Get-TreeSnapshot([string]$Root) {
    $items = @(Get-ChildItem -LiteralPath $Root -Recurse -Force -ErrorAction SilentlyContinue |
        Sort-Object FullName | ForEach-Object {
            [pscustomobject]@{
                path = $_.FullName.Substring($Root.Length)
                sha256 = if ($_.PSIsContainer) { '<dir>' } else { (Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash }
            }
        })
    return $items
}

$e2eRoot = $null
try {
    Assert-M3PathGuard -Kind 'test-root' -Arguments @{ Path = $TestRoot } -Label '测试根信任锚' | Out-Null
    Add-Check '原生路径守卫：测试根信任锚' $true $TestRoot

    # ------------------------------------------------------------------
    # 1. 联接根目录 + 已存在的证据目录/旧汇总：拒绝后零写入、零清理。
    # ------------------------------------------------------------------
    $junctionTarget = Join-Path $TestRoot "m3-iso-target-$stamp"
    $junctionLink = Join-Path $TestRoot "m3-iso-link-$stamp"
    Assert-M3PathGuard -Kind 'uat-root-target' -Arguments @{ Path = $junctionTarget } -Label '联接目标目录' | Out-Null
    New-Item -ItemType Directory -Force -Path (Join-Path $junctionTarget 'evidence') | Out-Null
    $oldSummaryPath = Join-Path $junctionTarget 'evidence\m3-e2e-summary.json'
    $oldSummaryText = '{"stage":"old-summary","passed":7,"total":7,"sentinel":"keep-me"}'
    [System.IO.File]::WriteAllText($oldSummaryPath, $oldSummaryText, [System.Text.UTF8Encoding]::new($false))
    [System.IO.File]::WriteAllText((Join-Path $junctionTarget 'keep-sentinel.txt'), 'do-not-touch', [System.Text.UTF8Encoding]::new($false))
    $beforeTree = Get-TreeSnapshot $junctionTarget
    New-Item -ItemType Junction -Path $junctionLink -Target $junctionTarget | Out-Null
    Add-Check '已创建真实目录联接' (
        (Test-Path -LiteralPath $junctionLink) -and
        ((Get-Item -LiteralPath $junctionLink).Attributes -band [System.IO.FileAttributes]::ReparsePoint)
    ) $junctionLink

    $output = & powershell.exe -NoProfile -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot 'verify-m3-ui.ps1') -Exe $Exe -Root $junctionLink 2>&1 | Out-String
    $exitCode = $LASTEXITCODE
    $afterTree = Get-TreeSnapshot $junctionTarget
    $beforeNames = ($beforeTree | ForEach-Object { $_.path }) -join '|'
    $afterNames = ($afterTree | ForEach-Object { $_.path }) -join '|'
    $beforeHash = ($beforeTree | Where-Object { $_.path -eq '\evidence\m3-e2e-summary.json' }).sha256
    $afterHash = ($afterTree | Where-Object { $_.path -eq '\evidence\m3-e2e-summary.json' }).sha256
    Add-Check '联接根目录被原生守卫拒绝' ($exitCode -ne 0 -and $output -match '原生路径守卫拒绝|uat-root-target|path-rejected') ('exit=' + [string]$exitCode)
    Add-Check '拒绝后未创建任何新文件/目录' ($beforeNames -eq $afterNames) ('before=' + $beforeTree.Count + ' after=' + $afterTree.Count)
    Add-Check '拒绝后已有旧汇总内容不变' ($beforeHash -eq $afterHash -and
        [System.IO.File]::ReadAllText($oldSummaryPath) -eq $oldSummaryText) ([string]$afterHash)
    Add-Check '拒绝后汇总只输出到终端' (
        $output -match 'M3_E2E_SUMMARY=terminal-only' -and
        $output -notmatch 'M3_E2E_SUMMARY=[A-Za-z]:\\'
    ) ''
    Add-Check '拒绝后未创建应用目录或时钟文件' (
        -not (Test-Path -LiteralPath (Join-Path $junctionTarget 'app')) -and
        -not (Test-Path -LiteralPath (Join-Path $junctionTarget 'clock.txt'))
    ) ''
    try { [System.IO.Directory]::Delete($junctionLink, $false) } catch { }
    Add-Check '联接删除后目标旧文件仍存在' (Test-Path -LiteralPath $oldSummaryPath -PathType Leaf) ''
    Remove-Item -LiteralPath $junctionTarget -Force -Recurse -ErrorAction SilentlyContinue

    # ------------------------------------------------------------------
    # 1b. 普通旧目录：已有数据库/旧汇总/旧时钟必须被预检拒绝；旧内容和已有
    #     启动项保持原样，不能把旧数据库的安装 ID 当作本轮清理依据。
    # ------------------------------------------------------------------
    $oldRoot = Join-Path $TestRoot "m3-iso-old-$stamp"
    Assert-M3PathGuard -Kind 'uat-root-target' -Arguments @{ Path = $oldRoot } -Label '旧目录用例根' | Out-Null
    $oldDatabaseDir = Join-Path $oldRoot 'app\data\database'
    $oldEvidenceDir = Join-Path $oldRoot 'evidence'
    New-Item -ItemType Directory -Force -Path $oldDatabaseDir, $oldEvidenceDir | Out-Null
    $oldDatabase = Join-Path $oldDatabaseDir 'work.db'
    $oldSummary = Join-Path $oldEvidenceDir 'm3-e2e-summary.json'
    $oldClock = Join-Path $oldRoot 'clock.txt'
    $oldDatabaseText = 'SQLite format 3`0old-database-not-opened'
    $oldSummaryText = '{"stage":"old-summary","passed":7,"total":7,"sentinel":"keep-me"}'
    $oldClockText = '2026-12-07T09:00:00+08:00'
    [System.IO.File]::WriteAllText($oldDatabase, $oldDatabaseText, [System.Text.UTF8Encoding]::new($false))
    [System.IO.File]::WriteAllText($oldSummary, $oldSummaryText, [System.Text.UTF8Encoding]::new($false))
    [System.IO.File]::WriteAllText($oldClock, $oldClockText, [System.Text.UTF8Encoding]::new($false))
    $oldBefore = Get-TreeSnapshot $oldRoot
    $oldSignatureBefore = ($oldBefore | ForEach-Object { "$($_.path)|$($_.sha256)" }) -join ';'

    $foreignInstallId = '33333333-3333-4333-8333-333333333333'
    $foreignRunValue = '"C:\Foreign\WorkManager.exe"'
    Set-ItemProperty -Path $script:M3RunKey -Name $script:M3DebugRunValue -Value $foreignRunValue
    Set-M3InstallOwner $foreignInstallId 'Debug'
    if (Test-Path -LiteralPath $ToastShortcut) {
        throw '检测到其他 Debug Toast 快捷方式，拒绝覆盖；请先手动确认并清理。'
    }
    $foreignShortcutText = 'foreign debug toast shortcut sentinel'
    [System.IO.File]::WriteAllText($ToastShortcut, $foreignShortcutText, [System.Text.UTF8Encoding]::new($false))
    $foreignShortcutSha = (Get-FileHash -LiteralPath $ToastShortcut -Algorithm SHA256).Hash
    $formalBeforeOld = Get-M3FormalConfigSnapshot

    $previousErrorAction = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        $oldOutput = & powershell.exe -NoProfile -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot 'verify-m3-ui.ps1') -Exe $Exe -Root $oldRoot 2>&1 | Out-String
        $oldExit = $LASTEXITCODE
    } finally {
        $ErrorActionPreference = $previousErrorAction
    }
    $oldAfter = Get-TreeSnapshot $oldRoot
    $oldSignatureAfter = ($oldAfter | ForEach-Object { "$($_.path)|$($_.sha256)" }) -join ';'
    $formalAfterOld = Get-M3FormalConfigSnapshot
    Add-Check '旧目录（旧数据库/旧汇总/旧时钟）被预检拒绝' (
        $oldExit -ne 0 -and $oldOutput -match 'M3_E2E_FAIL_CLOSED='
    ) ('exit=' + [string]$oldExit)
    Add-Check '拒绝后旧目录内容逐字不变' ($oldSignatureBefore -eq $oldSignatureAfter) (
        'before=' + $oldBefore.Count + ' after=' + $oldAfter.Count
    )
    Add-Check '拒绝后旧数据库内容不变' (
        [System.IO.File]::ReadAllText($oldDatabase) -eq $oldDatabaseText
    ) (Get-M3DisplayPath $oldDatabase)
    Add-Check '拒绝后旧汇总内容不变' (
        [System.IO.File]::ReadAllText($oldSummary) -eq $oldSummaryText
    ) (Get-M3DisplayPath $oldSummary)
    Add-Check '拒绝后已有 Debug 启动项保持原样' (
        (Get-M3RunValue $script:M3DebugRunValue) -eq $foreignRunValue -and
        (Get-M3InstallOwner 'Debug') -eq $foreignInstallId
    ) ((Get-M3SanitizedText ([string](Get-M3RunValue $script:M3DebugRunValue))) + ' owner=' + [string](Get-M3InstallOwner 'Debug'))
    Add-Check '拒绝后已有 Debug Toast 快捷方式保持原样' (
        (Test-Path -LiteralPath $ToastShortcut -PathType Leaf) -and
        (Get-FileHash -LiteralPath $ToastShortcut -Algorithm SHA256).Hash -eq $foreignShortcutSha
    ) $ToastShortcut
    Add-Check '拒绝后汇总只输出到终端' (
        $oldOutput -match 'M3_E2E_SUMMARY=terminal-only' -and
        $oldOutput -notmatch 'M3_E2E_SUMMARY=[A-Za-z]:\\'
    ) ''
    Add-Check '拒绝后正式配置保持预检前状态' (
        $formalBeforeOld.runValue -eq $formalAfterOld.runValue -and
        $formalBeforeOld.shortcutExists -eq $formalAfterOld.shortcutExists -and
        $formalBeforeOld.shortcutSha256 -eq $formalAfterOld.shortcutSha256 -and
        $formalBeforeOld.installOwner -eq $formalAfterOld.installOwner
    ) ''
    Remove-ItemProperty -Path $script:M3RunKey -Name $script:M3DebugRunValue -ErrorAction SilentlyContinue
    Remove-M3InstallOwner 'Debug'
    Remove-Item -LiteralPath $ToastShortcut -Force -ErrorAction SilentlyContinue
    Remove-Item -LiteralPath $oldRoot -Force -Recurse -ErrorAction SilentlyContinue

    # ------------------------------------------------------------------
    # 2. 同一 EXE 的另一实例：独立便携根目录，只启动建库，不参与联测。
    # ------------------------------------------------------------------
    $script:DecoyRoot = Join-Path $TestRoot "m3-iso-decoy-$stamp"
    Assert-M3PathGuard -Kind 'uat-root-target' -Arguments @{ Path = $script:DecoyRoot } -Label '对照实例根目录' | Out-Null
    New-Item -ItemType Directory -Force -Path (Join-Path $script:DecoyRoot 'app\data') | Out-Null
    Assert-M3PathGuard -Kind 'uat-root' -Arguments @{ Path = $script:DecoyRoot } -Label '对照实例根目录' | Out-Null
    $decoyDatabase = Join-Path $script:DecoyRoot 'app\data\database\work.db'
    $env:WORKMANAGER_TEST_PORTABLE_ROOT = Join-Path $script:DecoyRoot 'app\data'
    $env:WORKMANAGER_TEST_CLOCK_FILE = Join-Path $script:DecoyRoot 'clock.txt'
    [System.IO.File]::WriteAllText((Join-Path $script:DecoyRoot 'clock.txt'), '2026-12-07T09:00:00+08:00', [System.Text.UTF8Encoding]::new($false))
    $script:Decoy = Start-Process -FilePath $Exe -WorkingDirectory (Join-Path $script:DecoyRoot 'app') -PassThru `
        -RedirectStandardOutput (Join-Path $script:DecoyRoot 'out.log') `
        -RedirectStandardError (Join-Path $script:DecoyRoot 'err.log')
    if ($null -eq $script:Decoy) { throw '对照实例启动失败' }
    Remove-Item Env:WORKMANAGER_TEST_PORTABLE_ROOT, Env:WORKMANAGER_TEST_CLOCK_FILE -ErrorAction SilentlyContinue
    $deadline = (Get-Date).AddSeconds(60)
    while ((Get-Date) -lt $deadline -and -not (Test-Path -LiteralPath $decoyDatabase -PathType Leaf)) {
        Start-Sleep -Milliseconds 500
    }
    Add-Check '对照实例已启动并建库' ((Test-Path -LiteralPath $decoyDatabase -PathType Leaf) -and -not $script:Decoy.HasExited) ('pid=' + [string]$script:Decoy.Id)

    $e2eOutput = & powershell.exe -NoProfile -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot 'verify-m3-ui.ps1') -Exe $Exe 2>&1 | Out-String
    $e2eExit = $LASTEXITCODE
    $rootMatch = [regex]::Match($e2eOutput, 'M3_E2E_ROOT=([^\r\n]+)')
    if ($rootMatch.Success) { $e2eRoot = $rootMatch.Groups[1].Value.Trim() }
    Add-Check '正式 M3 联测通过' ($e2eExit -eq 0) ('exit=' + [string]$e2eExit)
    $script:Decoy.Refresh()
    Add-Check '同一 EXE 的对照实例仍存活' (-not $script:Decoy.HasExited) ('pid=' + [string]$script:Decoy.Id)
    Add-Check '对照实例数据库仍可读' (Test-Path -LiteralPath $decoyDatabase -PathType Leaf) $decoyDatabase

    # ------------------------------------------------------------------
    # 2b. 时钟写入绑定：其他用例的时钟路径与重解析点/联接目标必须被拒绝，
    #     且目标内容不被写入。
    # ------------------------------------------------------------------
    $clockRoot = Join-Path $TestRoot "m3-iso-clock-$stamp"
    $otherClockRoot = Join-Path $TestRoot "m3-iso-clock-other-$stamp"
    Assert-M3PathGuard -Kind 'uat-root-target' -Arguments @{ Path = $clockRoot } -Label '时钟用例根' | Out-Null
    Assert-M3PathGuard -Kind 'uat-root-target' -Arguments @{ Path = $otherClockRoot } -Label '其他用例时钟根' | Out-Null
    New-Item -ItemType Directory -Force -Path (Join-Path $clockRoot 'app\data'), (Join-Path $clockRoot 'evidence'), $otherClockRoot | Out-Null
    $clockFile = Join-Path $clockRoot 'clock.txt'
    $otherClockFile = Join-Path $otherClockRoot 'clock.txt'
    $clockText = '2026-12-07T09:00:00+08:00'
    $otherClockText = '2026-12-07T10:00:00+08:00'
    [System.IO.File]::WriteAllText($clockFile, $clockText, [System.Text.UTF8Encoding]::new($false))
    [System.IO.File]::WriteAllText($otherClockFile, $otherClockText, [System.Text.UTF8Encoding]::new($false))
    $node = (Get-Command node).Source
    $inspector = Join-Path $PSScriptRoot 'inspect-m3-ui.mjs'
    $clockDataRoot = Join-Path $clockRoot 'app\data'
    $clockEvidence = Join-Path $clockRoot 'evidence'
    $fakeDatabase = Join-Path $clockDataRoot 'database\work.db'

    $previousErrorAction = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        $otherClockOutput = & $node $inspector --port 1 --stage first --evidence $clockEvidence `
            --clock $otherClockFile --data-root $clockDataRoot --database $fakeDatabase 2>&1 | Out-String
        $otherClockExit = $LASTEXITCODE
    } finally {
        $ErrorActionPreference = $previousErrorAction
    }
    Add-Check '其他用例的时钟路径被拒绝' (
        $otherClockExit -eq 2 -and $otherClockOutput -match 'clock path is not this round'
    ) ('exit=' + [string]$otherClockExit)
    Add-Check '其他用例时钟内容未被写入' (
        [System.IO.File]::ReadAllText($otherClockFile) -eq $otherClockText
    ) (Get-M3DisplayPath $otherClockFile)
    Add-Check '本轮时钟未被其他用例路径写入' (
        [System.IO.File]::ReadAllText($clockFile) -eq $clockText
    ) (Get-M3DisplayPath $clockFile)

    Remove-Item -LiteralPath $clockFile -Force
    $clockTarget = Join-Path $clockRoot 'clock-target'
    New-Item -ItemType Directory -Force -Path $clockTarget | Out-Null
    $clockTargetFile = Join-Path $clockTarget 'keep.txt'
    $clockTargetText = 'clock-reparse-target-do-not-touch'
    [System.IO.File]::WriteAllText($clockTargetFile, $clockTargetText, [System.Text.UTF8Encoding]::new($false))
    $clockLinkKind = ''
    try {
        New-Item -ItemType SymbolicLink -Path $clockFile -Target $clockTargetFile | Out-Null
        $clockLinkKind = 'symbolicLink'
    } catch {
        New-Item -ItemType Junction -Path $clockFile -Target $clockTarget | Out-Null
        $clockLinkKind = 'junction'
    }
    $previousErrorAction = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        $reparseOutput = & $node $inspector --port 1 --stage first --evidence $clockEvidence `
            --clock $clockFile --data-root $clockDataRoot --database $fakeDatabase 2>&1 | Out-String
        $reparseExit = $LASTEXITCODE
    } finally {
        $ErrorActionPreference = $previousErrorAction
    }
    Add-Check '时钟重解析点目标被拒绝' (
        $reparseExit -eq 2 -and $reparseOutput -match 'clock target is not a regular file|clock target resolves'
    ) ('exit=' + [string]$reparseExit + ' kind=' + $clockLinkKind)
    Add-Check '时钟联接目标内容未被写入' (
        [System.IO.File]::ReadAllText($clockTargetFile) -eq $clockTargetText
    ) (Get-M3DisplayPath $clockTargetFile)
    $clockLinkItem = Get-Item -LiteralPath $clockFile -Force -ErrorAction SilentlyContinue
    if ($null -ne $clockLinkItem -and (($clockLinkItem.Attributes -band [System.IO.FileAttributes]::ReparsePoint) -ne 0)) {
        if ($clockLinkItem.PSIsContainer) {
            try { [System.IO.Directory]::Delete($clockFile, $false) } catch { }
        } else {
            Remove-Item -LiteralPath $clockFile -Force -ErrorAction SilentlyContinue
        }
    }

    New-Item -ItemType HardLink -Path $clockFile -Target $clockTargetFile | Out-Null
    $previousErrorAction = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        $hardlinkOutput = & $node $inspector --port 1 --stage first --evidence $clockEvidence `
            --clock $clockFile --data-root $clockDataRoot --database $fakeDatabase 2>&1 | Out-String
        $hardlinkExit = $LASTEXITCODE
    } finally {
        $ErrorActionPreference = $previousErrorAction
    }
    Add-Check '时钟硬链接目标被拒绝' (
        $hardlinkExit -eq 2 -and $hardlinkOutput -match 'hard link'
    ) ('exit=' + [string]$hardlinkExit)
    Add-Check '时钟硬链接目标内容未被写入' (
        [System.IO.File]::ReadAllText($clockTargetFile) -eq $clockTargetText
    ) (Get-M3DisplayPath $clockTargetFile)
    Remove-Item -LiteralPath $clockFile -Force -ErrorAction SilentlyContinue

    Remove-Item -LiteralPath $clockRoot -Force -Recurse -ErrorAction SilentlyContinue
    Remove-Item -LiteralPath $otherClockRoot -Force -Recurse -ErrorAction SilentlyContinue

    # ------------------------------------------------------------------
    # 2c. 本轮创建开机启动/Toast 资源后注入异常：只清理本轮归属的资源，
    #     正式配置恢复到预检前状态。
    # ------------------------------------------------------------------
    $faultRoot = Join-Path $TestRoot "m3-iso-fault-$stamp"
    Assert-M3PathGuard -Kind 'uat-root-target' -Arguments @{ Path = $faultRoot } -Label '故障清理用例根' | Out-Null
    $formalBeforeFault = Get-M3FormalConfigSnapshot
    $previousErrorAction = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        $faultOutput = & powershell.exe -NoProfile -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot 'verify-m3-ui.ps1') `
            -Exe $Exe -Root $faultRoot -FaultAfterSettings 2>&1 | Out-String
        $faultExit = $LASTEXITCODE
    } finally {
        $ErrorActionPreference = $previousErrorAction
    }
    $formalAfterFault = Get-M3FormalConfigSnapshot
    Add-Check '故障注入在设置页创建系统资源后中止' (
        $faultExit -ne 0 -and $faultOutput -match 'M3_E2E_FAULT_INJECTED=after-settings'
    ) ('exit=' + [string]$faultExit)
    Add-Check '故障后 Debug 开机启动按本轮归属清理' (
        $null -eq (Get-M3RunValue $script:M3DebugRunValue) -and
        $null -eq (Get-M3RunValue $script:M3DebugRunMarker) -and
        $null -eq (Get-M3InstallOwner 'Debug')
    ) ('run=' + [string](Get-M3RunValue $script:M3DebugRunValue) + ' owner=' + [string](Get-M3InstallOwner 'Debug'))
    Add-Check '故障后 Debug Toast 快捷方式已清理' (-not (Test-Path -LiteralPath $ToastShortcut)) $ToastShortcut
    Add-Check '故障后正式配置恢复预检前状态' (
        $formalBeforeFault.runValue -eq $formalAfterFault.runValue -and
        $formalBeforeFault.shortcutExists -eq $formalAfterFault.shortcutExists -and
        $formalBeforeFault.shortcutSha256 -eq $formalAfterFault.shortcutSha256 -and
        $formalBeforeFault.installOwner -eq $formalAfterFault.installOwner
    ) ''
    Add-Check '故障后本轮数据库保留供诊断' (
        Test-Path -LiteralPath (Join-Path $faultRoot 'app\data\database\work.db') -PathType Leaf
    ) (Get-M3DisplayPath $faultRoot)
    Remove-Item -LiteralPath $faultRoot -Force -Recurse -ErrorAction SilentlyContinue

    # ------------------------------------------------------------------
    # 3. 种子/探针原始绝对路径经 Junction：原生守卫拒绝且数据库不变。
    # ------------------------------------------------------------------
    if ($null -ne $e2eRoot) {
        $e2eDatabase = Join-Path $e2eRoot 'app\data\database\work.db'
        $dbParent = Split-Path $e2eDatabase -Parent
        $dbLink = Join-Path $TestRoot "m3-iso-dblink-$stamp"
        New-Item -ItemType Junction -Path $dbLink -Target $dbParent | Out-Null
        $linkedDatabase = Join-Path $dbLink 'work.db'
        $beforeDbHash = (Get-FileHash -LiteralPath $e2eDatabase -Algorithm SHA256).Hash
        $python = (Get-Command python).Source
        $previousErrorAction = $ErrorActionPreference
        $ErrorActionPreference = 'Continue'
        try {
            $probeOutput = & $python (Join-Path $PSScriptRoot 'probe-m3-db.py') --database $linkedDatabase --stage junction 2>&1 | Out-String
            $probeExit = $LASTEXITCODE
            $seedOutput = & $python (Join-Path $PSScriptRoot 'seed-m3.py') --database $linkedDatabase 2>&1 | Out-String
            $seedExit = $LASTEXITCODE
        } finally {
            $ErrorActionPreference = $previousErrorAction
        }
        $afterDbHash = (Get-FileHash -LiteralPath $e2eDatabase -Algorithm SHA256).Hash
        Add-Check '探针把原始 Junction 路径交给原生守卫并拒绝' (
            $probeExit -eq 2 -and $probeOutput -match 'native-path-guard|path-rejected|重解析|reparse'
        ) ('exit=' + [string]$probeExit + ' ' + $probeOutput.Trim())
        Add-Check '种子把原始 Junction 路径交给原生守卫并拒绝' (
            $seedExit -eq 2 -and $seedOutput -match 'native-path-guard|path-rejected|重解析|reparse'
        ) ('exit=' + [string]$seedExit + ' ' + $seedOutput.Trim())
        Add-Check '被拒绝后数据库内容未变化' ($beforeDbHash -eq $afterDbHash) ([string]$afterDbHash)
        try { [System.IO.Directory]::Delete($dbLink, $false) } catch { }
    }
    else {
        Add-Check '种子/探针 Junction 守卫用例已执行' $false '未从 M3 联测输出读取到本轮根目录'
    }
} catch {
    $detail = $_.Exception.Message
    if (-not [string]::IsNullOrWhiteSpace($_.ScriptStackTrace)) {
        $detail = $detail + ' @ ' + $_.ScriptStackTrace
    }
    Add-Check '隔离专项未抛出异常' $false $detail
} finally {
    Stop-Decoy
}

$passed = ($script:Checks | Where-Object { $_.pass }).Count
$total = $script:Checks.Count
$summary = [pscustomobject]@{
    startedAt = (Get-Date).ToString('o')
    passed = $passed
    total = $total
    failed = $total - $passed
    checks = $script:Checks
}
$evidenceDir = Join-Path $TestRoot "m3-isolation-$stamp"
if (Test-Path -LiteralPath $TestRoot -PathType Container) {
    New-Item -ItemType Directory -Force -Path $evidenceDir | Out-Null
    Write-M3SanitizedSummary $summary (Join-Path $evidenceDir 'm3-isolation-summary.json') | Out-Null
    Write-Host "M3_ISOLATION_SUMMARY=$(Join-Path $evidenceDir 'm3-isolation-summary.json') passed=$passed total=$total"
}
if ($passed -ne $total) { exit 1 }
exit 0
