# M3 联测隔离专项：
# 1. 目录联接（Junction）作为本轮根目录时，verify-m3-ui.ps1 必须在创建目录/写时钟/启动前
#    fail-closed；目标已有 evidence 目录和旧汇总时仍零写入、零清理，汇总只输出到终端；
# 2. 普通旧目录（旧数据库/旧汇总/旧时钟）被预检拒绝，旧内容与正式/Debug 配置保持原样；
# 3. “已有 Debug 系统配置”场景使用隔离测试键与 Toast 替身，配置夹具先做原生路径和
#    Debug 配置预检；拒绝后原值保留、只输出终端汇总；夹具按“创建前状态/本轮写入”哨兵撤销；
# 4. 同一 Debug EXE 的另一个实例（独立便携根目录）在 M3 联测期间必须持续存活，联测只操作
#    本轮进程与仍属于本轮安装的资源；
# 5. 时钟保护：首次创建独占、后续写入经实际路径/重解析点/链接数/文件身份检查；检查器拒绝时
#    编排立即停止，不再写下一个时钟；
# 6. 故障清理：先证明本轮已创建系统资源，再注入失败，按当前安装归属与本轮创建记录清理；
# 7. 种子/探针把原始绝对路径交给原生守卫：经 Junction 的数据库路径必须被拒绝且不写库。
param([string]$Exe = '')

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'M3VerifyCommon.ps1')

if ($Exe -eq '') { $Exe = Join-Path $script:M3RepoRoot 'target\debug\workmanager.exe' }
$Exe = (Resolve-Path $Exe).Path
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$TestRoot = $script:M3TestRoot
$ToastShortcut = Get-M3ShortcutPath $script:M3DebugShortcutName
$VerifyScript = Join-Path $PSScriptRoot 'verify-m3-ui.ps1'
$script:Checks = New-Object System.Collections.Generic.List[object]
$script:Decoy = $null
$script:DecoyRoot = ''
$script:FailClosed = $false
$script:FailClosedReason = ''
$script:IsolatedBaseKey = ''
$script:IsolatedRunKey = ''
$script:IsolatedAppKey = ''
$script:IsolatedShortcutDir = ''
$script:IsolatedConfigParent = ''
$script:IsolatedCreated = $false
$script:FixtureOps = New-Object System.Collections.ArrayList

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

function Invoke-VerifyM3Ui([string[]]$Arguments) {
    $previousErrorAction = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        $output = & powershell.exe -NoProfile -ExecutionPolicy Bypass -File $VerifyScript @Arguments 2>&1 | Out-String
        $exitCode = [int]$LASTEXITCODE
    } finally {
        $ErrorActionPreference = $previousErrorAction
    }
    return [pscustomobject]@{ Output = $output; ExitCode = $exitCode }
}

function Invoke-VerifyM3Toast([string[]]$Arguments) {
    $previousErrorAction = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        $output = & powershell.exe -NoProfile -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot 'verify-m3-toast.ps1') @Arguments 2>&1 | Out-String
        $exitCode = [int]$LASTEXITCODE
    } finally {
        $ErrorActionPreference = $previousErrorAction
    }
    return [pscustomobject]@{ Output = $output; ExitCode = $exitCode }
}

function Test-OutputTerminalOnly([string]$Output) {
    return ($Output -match 'M3_E2E_SUMMARY=terminal-only') -and
        ($Output -notmatch 'M3_E2E_SUMMARY=[A-Za-z]:\\')
}

function Get-IsolationValue([string]$KeyPath, [string]$Name) {
    return (Get-ItemProperty -Path $KeyPath -Name $Name -ErrorAction SilentlyContinue).$Name
}

function Get-IsolationFixtureSnapshot {
    $shortcut = Join-Path $script:IsolatedShortcutDir $script:M3DebugShortcutName
    return [pscustomobject]@{
        run            = Get-IsolationValue $script:IsolatedRunKey $script:M3DebugRunValue
        legacy         = Get-IsolationValue $script:IsolatedRunKey $script:M3DebugRunMarker
        owner          = Get-IsolationValue $script:IsolatedAppKey $script:M3DebugInstallValue
        shortcutExists = Test-Path -LiteralPath $shortcut -PathType Leaf
        shortcutSha    = if (Test-Path -LiteralPath $shortcut -PathType Leaf) { (Get-FileHash -LiteralPath $shortcut -Algorithm SHA256).Hash } else { $null }
    }
}

function Set-IsolationFixtureValue([string]$KeyPath, [string]$Name, [string]$Value) {
    $before = Get-IsolationValue $KeyPath $Name
    Set-ItemProperty -Path $KeyPath -Name $Name -Value $Value
    [void]$script:FixtureOps.Add([pscustomobject]@{
        kind = 'value'; keyPath = $KeyPath; name = $Name; before = $before; written = $Value
    })
}

function Set-IsolationFixtureShortcut([string]$Text) {
    $shortcut = Join-Path $script:IsolatedShortcutDir $script:M3DebugShortcutName
    $beforeText = $null
    $beforeExists = Test-Path -LiteralPath $shortcut -PathType Leaf
    if ($beforeExists) { $beforeText = [System.IO.File]::ReadAllText($shortcut) }
    [System.IO.File]::WriteAllText($shortcut, $Text, [System.Text.UTF8Encoding]::new($false))
    [void]$script:FixtureOps.Add([pscustomobject]@{
        kind = 'shortcut'; path = $shortcut; beforeExists = $beforeExists; beforeText = $beforeText
        writtenText = $Text; writtenSha = (Get-FileHash -LiteralPath $shortcut -Algorithm SHA256).Hash
    })
}

# 只撤回仍等于本轮实际写入内容的配置项；已被外部改动的值保留并报告。
function Restore-IsolationFixture {
    if ($script:FixtureOps.Count -eq 0) { return }
    for ($index = $script:FixtureOps.Count - 1; $index -ge 0; $index--) {
        $operation = $script:FixtureOps[$index]
        if ($operation.kind -eq 'value') {
            $current = Get-IsolationValue $operation.keyPath $operation.name
            if ($current -eq $operation.written) {
                if ($null -eq $operation.before) {
                    Remove-ItemProperty -Path $operation.keyPath -Name $operation.name -ErrorAction SilentlyContinue
                } else {
                    Set-ItemProperty -Path $operation.keyPath -Name $operation.name -Value $operation.before
                }
            } else {
                Write-Host ('ISOLATION_FIXTURE_KEEP value=' + $operation.name + ' reason=current-changed')
            }
        } elseif ($operation.kind -eq 'shortcut') {
            if (Test-Path -LiteralPath $operation.path -PathType Leaf) {
                $currentSha = (Get-FileHash -LiteralPath $operation.path -Algorithm SHA256).Hash
                if ($currentSha -eq $operation.writtenSha) {
                    if ($operation.beforeExists) {
                        [System.IO.File]::WriteAllText($operation.path, $operation.beforeText, [System.Text.UTF8Encoding]::new($false))
                    } else {
                        Remove-Item -LiteralPath $operation.path -Force -ErrorAction SilentlyContinue
                    }
                } else {
                    Write-Host 'ISOLATION_FIXTURE_KEEP shortcut reason=current-changed'
                }
            }
        }
    }
    $script:FixtureOps.Clear()
}

function Get-IsolationRegistryValueNames([string]$KeyPath) {
    if (-not (Test-Path -LiteralPath $KeyPath)) { return @() }
    $item = Get-ItemProperty -Path $KeyPath -ErrorAction SilentlyContinue
    if ($null -eq $item) { return @() }
    return @($item.PSObject.Properties |
        Where-Object { $_.Name -notin @('PSPath', 'PSParentPath', 'PSChildName', 'PSDrive', 'PSProvider') } |
        ForEach-Object { $_.Name })
}

function Remove-IsolationConfigNamespace {
    Restore-IsolationFixture
    if (-not $script:IsolatedCreated) { return }
    $runResidual = @(Get-IsolationRegistryValueNames $script:IsolatedRunKey)
    $appResidual = @(Get-IsolationRegistryValueNames $script:IsolatedAppKey)
    $allowedRun = @($script:M3DebugRunValue, $script:M3DebugRunMarker)
    $allowedApp = @($script:M3DebugInstallValue)
    $unexpected = @($runResidual | Where-Object { $allowedRun -notcontains $_ }) +
        @($appResidual | Where-Object { $allowedApp -notcontains $_ })
    if ($unexpected.Count -gt 0) {
        Add-Check '隔离配置命名空间无异常残留值' $false ($unexpected -join ',')
        return
    }
    if (Test-Path -LiteralPath $script:IsolatedBaseKey) {
        Remove-Item -LiteralPath $script:IsolatedBaseKey -Recurse -Force -ErrorAction SilentlyContinue
    }
    if (Test-Path -LiteralPath $script:IsolatedConfigParent) {
        Remove-Item -LiteralPath $script:IsolatedConfigParent -Recurse -Force -ErrorAction SilentlyContinue
    }
    $script:IsolatedCreated = $false
}

function New-IsolationConfigNamespace {
    $script:IsolatedBaseKey = 'HKCU:\Software\WorkManager\M3Isolation-' + $stamp
    $script:IsolatedRunKey = $script:IsolatedBaseKey + '\Run'
    $script:IsolatedAppKey = $script:IsolatedBaseKey + '\App'
    $script:IsolatedConfigParent = Join-Path $TestRoot ('m3-iso-config-' + $stamp)
    $script:IsolatedShortcutDir = Join-Path $script:IsolatedConfigParent 'shortcuts'
    $namespaceFresh = (-not (Test-Path -LiteralPath $script:IsolatedBaseKey)) -and
        (-not (Test-Path -LiteralPath $script:IsolatedConfigParent))
    Add-Check '隔离测试配置命名空间运行前不存在' $namespaceFresh ($script:IsolatedBaseKey + ' | ' + $script:IsolatedConfigParent)
    if (-not $namespaceFresh) {
        throw '隔离测试配置命名空间已存在，拒绝覆盖既有测试配置。'
    }
    New-Item -Path $script:IsolatedRunKey -Force | Out-Null
    New-Item -Path $script:IsolatedAppKey -Force | Out-Null
    New-Item -ItemType Directory -Force -Path $script:IsolatedShortcutDir | Out-Null
    $script:IsolatedCreated = $true
}

function Assert-RealConfigUnchanged([string]$Label) {
    $current = Get-M3DebugConfigSnapshot
    $debugChecks = Compare-M3DebugConfig $script:RealDebugBefore $current
    Add-Check ($Label + '：真实 Debug 配置未变化') (
        @($debugChecks | Where-Object { -not $_.pass }).Count -eq 0
    ) (($debugChecks | ForEach-Object { $_.detail }) -join '; ')
    $currentFormal = Get-M3FormalConfigSnapshot
    $formalChecks = Compare-M3FormalConfig $script:RealFormalBefore $currentFormal
    Add-Check ($Label + '：真实正式版配置未变化') (
        @($formalChecks | Where-Object { -not $_.pass }).Count -eq 0
    ) (($formalChecks | ForEach-Object { $_.detail }) -join '; ')
}

$realDebugBefore = Get-M3DebugConfigSnapshot
$realFormalBefore = Get-M3FormalConfigSnapshot
$script:RealDebugBefore = $realDebugBefore
$script:RealFormalBefore = $realFormalBefore

$e2eRoot = $null
try {
    # ------------------------------------------------------------------
    # 0. 预检：真实 Debug 配置必须干净，之后才允许创建任何配置夹具/写测试配置。
    # ------------------------------------------------------------------
    Assert-M3PathGuard -Kind 'test-root' -Arguments @{ Path = $TestRoot } -Label '测试根信任锚' | Out-Null
    Add-Check '原生路径守卫：测试根信任锚' $true $TestRoot

    $realConfigClean = ($null -eq $realDebugBefore.runValue) -and
        ($null -eq $realDebugBefore.legacyValue) -and
        ($null -eq $realDebugBefore.installOwner) -and
        (-not $realDebugBefore.shortcutExists)
    Add-Check '预检：真实 Debug 系统配置干净' $realConfigClean (
        'run=' + [string]$realDebugBefore.runValue + ' legacy=' + [string]$realDebugBefore.legacyValue +
        ' owner=' + [string]$realDebugBefore.installOwner + ' shortcut=' + [string]$realDebugBefore.shortcutExists
    )
    if (-not $realConfigClean) {
        $script:FailClosed = $true
        $script:FailClosedReason = '检测到真实 Debug 系统配置（Run/安装归属/旧标记/Toast 快捷方式），保留原值并拒绝创建配置夹具。'
        Write-Host ('M3_ISOLATION_FAIL_CLOSED=' + $script:FailClosedReason)
    }

    if (-not $script:FailClosed) {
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

        $junctionResult = Invoke-VerifyM3Ui @('-Exe', $Exe, '-Root', $junctionLink)
        $afterTree = Get-TreeSnapshot $junctionTarget
        $beforeNames = ($beforeTree | ForEach-Object { $_.path }) -join '|'
        $afterNames = ($afterTree | ForEach-Object { $_.path }) -join '|'
        $beforeHash = ($beforeTree | Where-Object { $_.path -eq '\evidence\m3-e2e-summary.json' }).sha256
        $afterHash = ($afterTree | Where-Object { $_.path -eq '\evidence\m3-e2e-summary.json' }).sha256
        Add-Check '联接根目录被原生守卫拒绝' ($junctionResult.ExitCode -ne 0 -and $junctionResult.Output -match 't1-04-path-rejected') ('exit=' + [string]$junctionResult.ExitCode)
        Add-Check '拒绝后未创建任何新文件/目录' ($beforeNames -eq $afterNames) ('before=' + $beforeTree.Count + ' after=' + $afterTree.Count)
        Add-Check '拒绝后已有旧汇总内容不变' ($beforeHash -eq $afterHash -and
            [System.IO.File]::ReadAllText($oldSummaryPath) -eq $oldSummaryText) ([string]$afterHash)
        Add-Check '拒绝后汇总只输出到终端' (Test-OutputTerminalOnly $junctionResult.Output) ''
        Add-Check '拒绝后未创建应用目录或时钟文件' (
            -not (Test-Path -LiteralPath (Join-Path $junctionTarget 'app')) -and
            -not (Test-Path -LiteralPath (Join-Path $junctionTarget 'clock.txt'))
        ) ''
        Assert-RealConfigUnchanged '联接根拒绝后'
        try { [System.IO.Directory]::Delete($junctionLink, $false) } catch { }
        Add-Check '联接删除后目标旧文件仍存在' (Test-Path -LiteralPath $oldSummaryPath -PathType Leaf) ''
        Remove-Item -LiteralPath $junctionTarget -Force -Recurse -ErrorAction SilentlyContinue

        # ------------------------------------------------------------------
        # 1b. 普通旧目录：已有数据库/旧汇总/旧时钟必须被预检拒绝；旧内容与两份真实
        #     配置保持原样，不能把旧数据库的安装 ID 当作本轮清理依据。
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

        $oldResult = Invoke-VerifyM3Ui @('-Exe', $Exe, '-Root', $oldRoot)
        $oldAfter = Get-TreeSnapshot $oldRoot
        $oldSignatureAfter = ($oldAfter | ForEach-Object { "$($_.path)|$($_.sha256)" }) -join ';'
        Add-Check '旧目录（旧数据库/旧汇总/旧时钟）被预检拒绝' (
            $oldResult.ExitCode -ne 0 -and $oldResult.Output -match 'M3_E2E_FAIL_CLOSED='
        ) ('exit=' + [string]$oldResult.ExitCode)
        Add-Check '拒绝后旧目录内容逐字不变' ($oldSignatureBefore -eq $oldSignatureAfter) (
            'before=' + $oldBefore.Count + ' after=' + $oldAfter.Count
        )
        Add-Check '拒绝后旧数据库内容不变' (
            [System.IO.File]::ReadAllText($oldDatabase) -eq $oldDatabaseText
        ) (Get-M3DisplayPath $oldDatabase)
        Add-Check '拒绝后旧汇总内容不变' (
            [System.IO.File]::ReadAllText($oldSummary) -eq $oldSummaryText
        ) (Get-M3DisplayPath $oldSummary)
        Add-Check '拒绝后旧目录未留下本轮系统配置' (
            $null -eq (Get-M3RunValue $script:M3DebugRunValue) -and
            $null -eq (Get-M3RunValue $script:M3DebugRunMarker) -and
            $null -eq (Get-M3InstallOwner 'Debug') -and
            -not (Test-Path -LiteralPath $ToastShortcut)
        ) ''
        Add-Check '拒绝后汇总只输出到终端' (Test-OutputTerminalOnly $oldResult.Output) ''
        Assert-RealConfigUnchanged '旧目录拒绝后'
        Remove-Item -LiteralPath $oldRoot -Force -Recurse -ErrorAction SilentlyContinue

        # ------------------------------------------------------------------
        # 1c. “已有配置”拒绝使用隔离测试键与 Toast 替身，不做真实配置夹具。
        # ------------------------------------------------------------------
        New-IsolationConfigNamespace
        $isolatedArgs = @(
            '-TestRunKey', $script:IsolatedRunKey,
            '-TestAppKey', $script:IsolatedAppKey,
            '-TestShortcutDir', $script:IsolatedShortcutDir
        )

        # 1c-0 没有任何已有配置时，隔离测试配置模式必须拒绝运行真实产品联测。
        $refuseRoot0 = Join-Path $TestRoot "m3-iso-refuse-no-fixture-$stamp"
        Assert-M3PathGuard -Kind 'uat-root-target' -Arguments @{ Path = $refuseRoot0 } -Label '无夹具拒绝用例根' | Out-Null
        $noFixtureResult = Invoke-VerifyM3Ui (@('-Exe', $Exe, '-Root', $refuseRoot0) + $isolatedArgs)
        Add-Check '无已有配置时隔离测试配置模式 fail-closed' (
            $noFixtureResult.ExitCode -ne 0 -and
            $noFixtureResult.Output -match 'M3_TEST_FAIL_CLOSED=PASS reason=no-existing-config' -and
            $noFixtureResult.Output -match 'M3_TEST_CONFIG_ISOLATION=PASS reason=no-existing-config'
        ) ('exit=' + [string]$noFixtureResult.ExitCode)
        Add-Check '无已有配置时未创建本轮目录' (-not (Test-Path -LiteralPath $refuseRoot0)) $refuseRoot0
        Assert-RealConfigUnchanged '无夹具拒绝后'

        # 1c-1 已有 Debug 自启（Run + 旧标记 + 安装归属）：拒绝且原值保留。
        $refuseRoot1 = Join-Path $TestRoot "m3-iso-refuse-autostart-$stamp"
        Assert-M3PathGuard -Kind 'uat-root-target' -Arguments @{ Path = $refuseRoot1 } -Label '已有自启拒绝用例根' | Out-Null
        $fixtureRoundId = '44444444-4444-4444-8444-444444444444'
        $fixtureForeignId = '55555555-5555-4555-8555-555555555555'
        $fixtureForeignRun = '"C:\Foreign\WorkManager.exe"'
        Set-IsolationFixtureValue $script:IsolatedRunKey $script:M3DebugRunValue $fixtureForeignRun
        Set-IsolationFixtureValue $script:IsolatedRunKey $script:M3DebugRunMarker $fixtureRoundId
        Set-IsolationFixtureValue $script:IsolatedAppKey $script:M3DebugInstallValue $fixtureForeignId
        $fixtureBeforeAutostart = Get-IsolationFixtureSnapshot
        $refuseAutostartResult = Invoke-VerifyM3Ui (@('-Exe', $Exe, '-Root', $refuseRoot1) + $isolatedArgs)
        $fixtureAfterAutostart = Get-IsolationFixtureSnapshot
        Add-Check '已有自启：使用隔离测试键并标记隔离配置' (
            $refuseAutostartResult.Output -match 'M3_E2E_TEST_CONFIG=isolated'
        ) ''
        Add-Check '已有自启：编排拒绝且 fail-closed' (
            $refuseAutostartResult.ExitCode -ne 0 -and
            $refuseAutostartResult.Output -match 'M3_TEST_FAIL_CLOSED=PASS reason=existing-autostart' -and
            $refuseAutostartResult.Output -match 'M3_TEST_CONFIG_ISOLATION=PASS reason=existing-autostart'
        ) ('exit=' + [string]$refuseAutostartResult.ExitCode)
        Add-Check '已有自启：拒绝后原值逐项保留' (
            $fixtureAfterAutostart.run -eq $fixtureBeforeAutostart.run -and
            $fixtureAfterAutostart.legacy -eq $fixtureBeforeAutostart.legacy -and
            $fixtureAfterAutostart.owner -eq $fixtureBeforeAutostart.owner
        ) (($fixtureAfterAutostart | ConvertTo-Json -Compress))
        Add-Check '已有自启：拒绝后未创建本轮目录' (-not (Test-Path -LiteralPath $refuseRoot1)) $refuseRoot1
        Add-Check '已有自启：拒绝后汇总只输出到终端' (Test-OutputTerminalOnly $refuseAutostartResult.Output) ''
        Assert-RealConfigUnchanged '已有自启拒绝后'
        Restore-IsolationFixture

        # 1c-2 已有 Debug Toast 快捷方式替身：拒绝且替身字节不变。
        $refuseRoot2 = Join-Path $TestRoot "m3-iso-refuse-toast-$stamp"
        Assert-M3PathGuard -Kind 'uat-root-target' -Arguments @{ Path = $refuseRoot2 } -Label '已有 Toast 拒绝用例根' | Out-Null
        $fixtureShortcutText = 'existing debug toast shortcut stand-in'
        Set-IsolationFixtureShortcut $fixtureShortcutText
        $fixtureBeforeToast = Get-IsolationFixtureSnapshot
        $refuseToastResult = Invoke-VerifyM3Ui (@('-Exe', $Exe, '-Root', $refuseRoot2) + $isolatedArgs)
        $fixtureAfterToast = Get-IsolationFixtureSnapshot
        Add-Check '已有 Toast：编排拒绝且 fail-closed' (
            $refuseToastResult.ExitCode -ne 0 -and
            $refuseToastResult.Output -match 'M3_TEST_FAIL_CLOSED=PASS reason=existing-toast' -and
            $refuseToastResult.Output -match 'M3_TEST_CONFIG_ISOLATION=PASS reason=existing-toast'
        ) ('exit=' + [string]$refuseToastResult.ExitCode)
        Add-Check '已有 Toast：拒绝后快捷方式字节不变' (
            $fixtureAfterToast.shortcutExists -and
            $fixtureAfterToast.shortcutSha -eq $fixtureBeforeToast.shortcutSha
        ) ([string]$fixtureAfterToast.shortcutSha)
        Add-Check '已有 Toast：拒绝后未创建自启配置' (
            $null -eq $fixtureAfterToast.run -and $null -eq $fixtureAfterToast.legacy -and $null -eq $fixtureAfterToast.owner
        ) ''
        Add-Check '已有 Toast：拒绝后未创建本轮目录' (-not (Test-Path -LiteralPath $refuseRoot2)) $refuseRoot2
        Add-Check '已有 Toast：拒绝后汇总只输出到终端' (Test-OutputTerminalOnly $refuseToastResult.Output) ''
        Assert-RealConfigUnchanged '已有 Toast 拒绝后'
        Restore-IsolationFixture

        # 1c-3 配置夹具哨兵：只撤回仍等于本轮写入内容的值；被外部改动的值保留。
        $sentinelRunName = $script:M3DebugRunValue
        Set-IsolationFixtureValue $script:IsolatedRunKey $sentinelRunName 'round-written-run'
        Set-IsolationFixtureValue $script:IsolatedRunKey $script:M3DebugRunMarker 'round-written-legacy'
        Set-ItemProperty -Path $script:IsolatedRunKey -Name $sentinelRunName -Value 'externally-changed-run'
        Restore-IsolationFixture
        $sentinelRunAfter = Get-IsolationValue $script:IsolatedRunKey $sentinelRunName
        $sentinelLegacyAfter = Get-IsolationValue $script:IsolatedRunKey $script:M3DebugRunMarker
        Add-Check '配置夹具哨兵只撤回仍属于本轮的值' (
            $sentinelRunAfter -eq 'externally-changed-run' -and $null -eq $sentinelLegacyAfter
        ) ('run=' + [string]$sentinelRunAfter + ' legacy=' + [string]$sentinelLegacyAfter)
        Remove-ItemProperty -Path $script:IsolatedRunKey -Name $sentinelRunName -ErrorAction SilentlyContinue

        Remove-IsolationConfigNamespace
        Add-Check '隔离配置命名空间已清理' (
            -not (Test-Path -LiteralPath $script:IsolatedBaseKey) -and
            -not (Test-Path -LiteralPath $script:IsolatedConfigParent)
        ) $script:IsolatedBaseKey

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

        $e2eResult = Invoke-VerifyM3Ui @('-Exe', $Exe)
        $rootMatch = [regex]::Match($e2eResult.Output, 'M3_E2E_ROOT=([^\r\n]+)')
        if ($rootMatch.Success) { $e2eRoot = $rootMatch.Groups[1].Value.Trim() }
        Add-Check '正式 M3 联测（含合法时钟多次更新）通过' (
            $e2eResult.ExitCode -eq 0 -and
            $e2eResult.Output -match 'M3_TEST_STAGE=PASS stage=first' -and
            $e2eResult.Output -match 'M3_TEST_STAGE=PASS stage=short-resume' -and
            $e2eResult.Output -match 'M3_TEST_STAGE=PASS stage=restart'
        ) ('exit=' + [string]$e2eResult.ExitCode)
        $script:Decoy.Refresh()
        Add-Check '同一 EXE 的对照实例仍存活' (-not $script:Decoy.HasExited) ('pid=' + [string]$script:Decoy.Id)
        Add-Check '对照实例数据库仍可读' (Test-Path -LiteralPath $decoyDatabase -PathType Leaf) $decoyDatabase
        Assert-RealConfigUnchanged '正式 M3 联测后'

        # ------------------------------------------------------------------
        # 2b. 时钟保护：检查器与编排使用同一份守卫。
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
        Add-Check '其他用例的时钟路径被检查器拒绝' (
            $otherClockExit -eq 2 -and $otherClockOutput -match 'INSPECT_M3_CLOCK_REJECTED' -and
            $otherClockOutput -match 'clock path is not this round'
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
        Add-Check '时钟重解析点目标被检查器拒绝' (
            $reparseExit -eq 2 -and $reparseOutput -match 'INSPECT_M3_CLOCK_REJECTED' -and
            $reparseOutput -match 'clock target is not a regular file|clock target resolves'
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
        Add-Check '时钟硬链接目标被检查器拒绝' (
            $hardlinkExit -eq 2 -and $hardlinkOutput -match 'INSPECT_M3_CLOCK_REJECTED' -and
            $hardlinkOutput -match 'hard link'
        ) ('exit=' + [string]$hardlinkExit)
        Add-Check '时钟硬链接目标内容未被写入' (
            [System.IO.File]::ReadAllText($clockTargetFile) -eq $clockTargetText
        ) (Get-M3DisplayPath $clockTargetFile)
        Remove-Item -LiteralPath $clockFile -Force -ErrorAction SilentlyContinue

        # 共享时钟守卫：首次独占创建 + 合法更新。
        $guardClockRoot = Join-Path $TestRoot "m3-iso-clock-legal-$stamp"
        Assert-M3PathGuard -Kind 'uat-root-target' -Arguments @{ Path = $guardClockRoot } -Label '合法时钟用例根' | Out-Null
        New-Item -ItemType Directory -Force -Path (Join-Path $guardClockRoot 'app\data') | Out-Null
        $guardClockFile = Join-Path $guardClockRoot 'clock.txt'
        $guardClockScript = Join-Path $PSScriptRoot 'm3-clock.mjs'
        $previousErrorAction = $ErrorActionPreference
        $ErrorActionPreference = 'Continue'
        try {
            $createOutput = & $node $guardClockScript --data-root (Join-Path $guardClockRoot 'app\data') `
                --clock $guardClockFile --value '2026-12-07T09:01:00+08:00' --create 2>&1 | Out-String
            $createExit = $LASTEXITCODE
            $createContent = if (Test-Path -LiteralPath $guardClockFile -PathType Leaf) {
                [System.IO.File]::ReadAllText($guardClockFile)
            } else { $null }
            $updateOutput = & $node $guardClockScript --data-root (Join-Path $guardClockRoot 'app\data') `
                --clock $guardClockFile --value '2026-12-07T09:02:00+08:00' 2>&1 | Out-String
            $updateExit = $LASTEXITCODE
        } finally {
            $ErrorActionPreference = $previousErrorAction
        }
        Add-Check '共享时钟守卫首次独占创建成功' (
            $createExit -eq 0 -and $createOutput -match 'M3_CLOCK_OK=' -and
            $createContent -eq '2026-12-07T09:01:00+08:00'
        ) ('exit=' + [string]$createExit + ' content=' + [string]$createContent)
        Add-Check '共享时钟守卫合法更新成功' (
            $updateExit -eq 0 -and $updateOutput -match 'M3_CLOCK_OK=' -and
            [System.IO.File]::ReadAllText($guardClockFile) -eq '2026-12-07T09:02:00+08:00'
        ) ('exit=' + [string]$updateExit)

        # R7-T01～T04：真实部分写入、零字节进度和 I/O 异常注入。
        $clockTestLog = Join-Path $TestRoot "m3-clock-tests-$stamp.txt"
        $previousErrorAction = $ErrorActionPreference
        $ErrorActionPreference = 'Continue'
        try {
            $clockTestOutput = & $node --test (Join-Path $PSScriptRoot 'm3-clock.test.mjs') 2>&1 | Out-String
            $clockTestExit = [int]$LASTEXITCODE
        } finally {
            $ErrorActionPreference = $previousErrorAction
        }
        [System.IO.File]::WriteAllText($clockTestLog, $clockTestOutput, [System.Text.UTF8Encoding]::new($false))
        $clockTestPass = [regex]::Match($clockTestOutput, '(?m)^# pass (\d+)')
        $clockTestFail = [regex]::Match($clockTestOutput, '(?m)^# fail (\d+)')
        Add-Check 'R7 时钟写入回归测试（T01～T04）通过' (
            $clockTestExit -eq 0 -and $clockTestPass.Success -and
            [int]$clockTestPass.Groups[1].Value -ge 15 -and
            $clockTestFail.Success -and [int]$clockTestFail.Groups[1].Value -eq 0
        ) ('exit=' + [string]$clockTestExit + ' pass=' + [string]$clockTestPass.Groups[1].Value + ' fail=' + [string]$clockTestFail.Groups[1].Value + ' log=' + $clockTestLog)

        # PowerShell 编排只使用显式传入的本轮目录；首次创建独占，既有文件不得覆盖。
        $psClockRoot = Join-Path $TestRoot "m3-iso-clock-ps-$stamp"
        Assert-M3PathGuard -Kind 'uat-root-target' -Arguments @{ Path = $psClockRoot } -Label 'PowerShell 时钟用例根' | Out-Null
        New-Item -ItemType Directory -Force -Path (Join-Path $psClockRoot 'app\data') | Out-Null
        $psClockFile = Join-Path $psClockRoot 'clock.txt'
        $psCreateOk = $false
        $psUpdateOk = $false
        try {
            Set-M3RoundClock $psClockRoot $psClockFile '2026-12-07T09:03:00+08:00'
            $psCreateOk = [System.IO.File]::ReadAllText($psClockFile) -eq '2026-12-07T09:03:00+08:00'
            Set-M3RoundClock $psClockRoot $psClockFile '2026-12-07T09:04:00+08:00'
            $psUpdateOk = [System.IO.File]::ReadAllText($psClockFile) -eq '2026-12-07T09:04:00+08:00'
        } catch {
            Write-Host ('ISOLATION_PS_CLOCK_ERROR=' + $_.Exception.Message)
        }
        Add-Check '编排时钟首次创建成功' $psCreateOk ''
        Add-Check '编排时钟合法更新成功' $psUpdateOk ''

        $psExistingRoot = Join-Path $TestRoot "m3-iso-clock-existing-$stamp"
        Assert-M3PathGuard -Kind 'uat-root-target' -Arguments @{ Path = $psExistingRoot } -Label '既有时钟用例根' | Out-Null
        New-Item -ItemType Directory -Force -Path (Join-Path $psExistingRoot 'app\data') | Out-Null
        $psExistingClock = Join-Path $psExistingRoot 'clock.txt'
        $psExistingText = '2026-12-07T08:00:00+08:00'
        [System.IO.File]::WriteAllText($psExistingClock, $psExistingText, [System.Text.UTF8Encoding]::new($false))
        $psExistingRejected = $false
        try { Set-M3RoundClock $psExistingRoot $psExistingClock '2026-12-07T09:00:00+08:00' } catch { $psExistingRejected = $true }
        Add-Check '编排首次创建拒绝覆盖既有 clock.txt' (
            $psExistingRejected -and [System.IO.File]::ReadAllText($psExistingClock) -eq $psExistingText
        ) ''

        $psHardlinkRoot = Join-Path $TestRoot "m3-iso-clock-hardlink-$stamp"
        Assert-M3PathGuard -Kind 'uat-root-target' -Arguments @{ Path = $psHardlinkRoot } -Label '硬链接时钟用例根' | Out-Null
        New-Item -ItemType Directory -Force -Path (Join-Path $psHardlinkRoot 'app\data') | Out-Null
        $psHardlinkClock = Join-Path $psHardlinkRoot 'clock.txt'
        Set-M3RoundClock $psHardlinkRoot $psHardlinkClock '2026-12-07T09:00:00+08:00'
        $psHardlinkOther = Join-Path $psHardlinkRoot 'other-round-clock.txt'
        $psHardlinkOtherText = '2026-12-07T10:30:00+08:00'
        [System.IO.File]::WriteAllText($psHardlinkOther, $psHardlinkOtherText, [System.Text.UTF8Encoding]::new($false))
        Remove-Item -LiteralPath $psHardlinkClock -Force
        New-Item -ItemType HardLink -Path $psHardlinkClock -Target $psHardlinkOther | Out-Null
        $psHardlinkRejected = $false
        try { Set-M3RoundClock $psHardlinkRoot $psHardlinkClock '2026-12-07T09:05:00+08:00' } catch { $psHardlinkRejected = $true }
        Add-Check '编排时钟更新拒绝硬链接写穿' (
            $psHardlinkRejected -and [System.IO.File]::ReadAllText($psHardlinkOther) -eq $psHardlinkOtherText
        ) ''

        # 检查器拒绝后，编排必须立即停止：目标内容不再被 PowerShell 后续写入。
        $tamperRoot = Join-Path $TestRoot "m3-iso-clock-tamper-$stamp"
        Assert-M3PathGuard -Kind 'uat-root-target' -Arguments @{ Path = $tamperRoot } -Label '时钟中止用例根' | Out-Null
        $tamperResult = Invoke-VerifyM3Ui @('-Exe', $Exe, '-Root', $tamperRoot, '-TamperClockBeforeInspector')
        $tamperTargetFile = Join-Path $tamperRoot 'clock-other-round.txt'
        $tamperTargetText = '2026-12-07T09:00:00+08:00'
        $tamperTargetUnchanged = (Test-Path -LiteralPath $tamperTargetFile -PathType Leaf) -and
            ([System.IO.File]::ReadAllText($tamperTargetFile) -eq $tamperTargetText)
        Add-Check '检查器拒绝时钟后编排退出失败' (
            $tamperResult.ExitCode -ne 0 -and
            $tamperResult.Output -match 'M3_E2E_CLOCK_TAMPERED=hardlink' -and
            $tamperResult.Output -match 'INSPECT_M3_CLOCK_REJECTED' -and
            $tamperResult.Output -match 'M3_E2E_CLOCK_HALTED=' -and
            $tamperResult.Output -match 'M3_TEST_CLOCK_HALTED=PASS'
        ) ('exit=' + [string]$tamperResult.ExitCode)
        Add-Check '检查器拒绝后编排未再写其他轮次时钟' $tamperTargetUnchanged (Get-M3DisplayPath $tamperTargetFile)
        Add-Check '检查器拒绝后未继续后续联测阶段' (
            $tamperResult.Output -notmatch 'M3_TEST_STAGE=PASS stage=first' -and
            $tamperResult.Output -notmatch 'M3_TEST_STAGE=PASS stage=short-resume' -and
            $tamperResult.Output -notmatch 'M3_TEST_STAGE=PASS stage=restart'
        ) ''
        Assert-RealConfigUnchanged '时钟中止用例后'

        # R7-T05：普通 I/O 拒绝（只读时钟导致 open r+ EPERM）也必须走统一拒绝出口。
        $denyRoot = Join-Path $TestRoot "m3-iso-clock-deny-$stamp"
        Assert-M3PathGuard -Kind 'uat-root-target' -Arguments @{ Path = $denyRoot } -Label '时钟 I/O 拒绝用例根' | Out-Null
        $denyResult = Invoke-VerifyM3Ui @('-Exe', $Exe, '-Root', $denyRoot, '-DenyClockWriteBeforeInspector')
        $denyClockFile = Join-Path $denyRoot 'clock.txt'
        $denyClockText = if (Test-Path -LiteralPath $denyClockFile -PathType Leaf) {
            [System.IO.File]::ReadAllText($denyClockFile)
        } else { $null }
        Add-Check '普通 I/O 拒绝进入检查器统一出口并终止编排' (
            $denyResult.ExitCode -ne 0 -and
            $denyResult.Output -match 'M3_E2E_CLOCK_WRITE_DENIED=readonly' -and
            $denyResult.Output -match 'INSPECT_M3_CLOCK_REJECTED' -and
            $denyResult.Output -match 'openSync' -and
            $denyResult.Output -match 'EPERM' -and
            $denyResult.Output -match 'M3_E2E_CLOCK_HALTED=' -and
            $denyResult.Output -match 'M3_TEST_CLOCK_HALTED=PASS'
        ) ('exit=' + [string]$denyResult.ExitCode)
        Add-Check '普通 I/O 拒绝后时钟未被截断或改写' (
            $denyClockText -eq '2026-12-07T09:00:00+08:00'
        ) ('content=' + [string]$denyClockText)
        Add-Check '普通 I/O 拒绝后未继续当前阶段或后续阶段' (
            $denyResult.Output -notmatch 'M3_TEST_STAGE=PASS stage=first' -and
            $denyResult.Output -notmatch 'M3_TEST_STAGE=PASS stage=short-resume' -and
            $denyResult.Output -notmatch 'M3_TEST_STAGE=PASS stage=restart'
        ) ''
        Assert-RealConfigUnchanged '普通 I/O 拒绝用例后'
        if (Test-Path -LiteralPath $denyClockFile -PathType Leaf) {
            (Get-Item -LiteralPath $denyClockFile -Force).IsReadOnly = $false
        }
        Remove-Item -LiteralPath $denyRoot -Force -Recurse -ErrorAction SilentlyContinue
        Remove-Item -LiteralPath $tamperRoot -Force -Recurse -ErrorAction SilentlyContinue
        Remove-Item -LiteralPath $clockRoot -Force -Recurse -ErrorAction SilentlyContinue
        Remove-Item -LiteralPath $otherClockRoot -Force -Recurse -ErrorAction SilentlyContinue
        Remove-Item -LiteralPath $guardClockRoot -Force -Recurse -ErrorAction SilentlyContinue
        Remove-Item -LiteralPath $psClockRoot -Force -Recurse -ErrorAction SilentlyContinue
        Remove-Item -LiteralPath $psExistingRoot -Force -Recurse -ErrorAction SilentlyContinue
        Remove-Item -LiteralPath $psHardlinkRoot -Force -Recurse -ErrorAction SilentlyContinue

        # ------------------------------------------------------------------
        # 2b-2. R7-T06：Toast 编排收到时钟拒绝后必须立即停止，安装 C 不得启动。
        # ------------------------------------------------------------------
        $toastHaltRoot = Join-Path $TestRoot "m3-iso-toast-halt-$stamp"
        Assert-M3PathGuard -Kind 'uat-root-target' -Arguments @{ Path = $toastHaltRoot } -Label 'Toast 时钟中止用例根' | Out-Null
        New-Item -ItemType Directory -Force -Path $toastHaltRoot | Out-Null
        $toastHaltResult = Invoke-VerifyM3Toast @(
            '-Exe', $Exe, '-CaseRoot', $toastHaltRoot, '-TamperClockBeforeConflict'
        )
        $toastClockA = Join-Path $toastHaltRoot 'clock.txt'
        $toastClockB = Join-Path ($toastHaltRoot + '-b') 'clock.txt'
        $toastClockC = Join-Path ($toastHaltRoot + '-c') 'clock.txt'
        $toastCanary = Join-Path ($toastHaltRoot + '-b') 'clock-other-round.txt'
        $toastCanaryText = if (Test-Path -LiteralPath $toastCanary -PathType Leaf) {
            [System.IO.File]::ReadAllText($toastCanary)
        } else { $null }
        Add-Check 'Toast 检查器拒绝时钟后输出拒绝标记并终止编排' (
            $toastHaltResult.ExitCode -ne 0 -and
            $toastHaltResult.Output -match 'TOAST_CLOCK_TAMPERED=hardlink stage=toast-conflict' -and
            $toastHaltResult.Output -match 'INSPECT_M3_CLOCK_REJECTED' -and
            $toastHaltResult.Output -match 'TOAST_CLOCK_HALTED=' -and
            $toastHaltResult.Output -match 'M3_TEST_CLOCK_HALTED=PASS'
        ) ('exit=' + [string]$toastHaltResult.ExitCode)
        Add-Check 'Toast 拒绝发生在安装 A 完成后且未执行安装 B/C 阶段' (
            $toastHaltResult.Output -match 'TOAST_STAGE=PASS stage=install-a' -and
            $toastHaltResult.Output -notmatch 'TOAST_STAGE=PASS stage=install-b' -and
            $toastHaltResult.Output -notmatch 'TOAST_STAGE=PASS stage=install-c'
        ) ''
        Add-Check 'Toast 拒绝后未创建安装 C 时钟' (
            (Test-Path -LiteralPath $toastClockA -PathType Leaf) -and
            (Test-Path -LiteralPath $toastClockB -PathType Leaf) -and
            -not (Test-Path -LiteralPath $toastClockC)
        ) ('a=' + [string](Test-Path -LiteralPath $toastClockA) + ' b=' + [string](Test-Path -LiteralPath $toastClockB) + ' c=' + [string](Test-Path -LiteralPath $toastClockC))
        Add-Check 'Toast 硬链接 Canary 内容未被写穿' (
            $toastCanaryText -eq '2026-12-07T10:30:00+08:00'
        ) ('content=' + [string]$toastCanaryText)
        Add-Check 'Toast 时钟中止后未留下 Test Debug 系统资源' (
            -not (Test-Path -LiteralPath $ToastShortcut) -and
            $null -eq (Get-M3RunValue $script:M3DebugRunValue) -and
            $null -eq (Get-M3RunValue $script:M3DebugRunMarker) -and
            $null -eq (Get-M3InstallOwner 'Debug')
        ) ('shortcut=' + [string](Test-Path -LiteralPath $ToastShortcut))
        Assert-RealConfigUnchanged 'Toast 时钟中止用例后'
        foreach ($caseRoot in @($toastHaltRoot, ($toastHaltRoot + '-b'), ($toastHaltRoot + '-c'))) {
            Remove-Item -LiteralPath $caseRoot -Force -Recurse -ErrorAction SilentlyContinue
        }

        # ------------------------------------------------------------------
        # 2c. 故障清理：先证明本轮已创建资源，再触发失败并核对按归属清理。
        # ------------------------------------------------------------------
        $faultRoot = Join-Path $TestRoot "m3-iso-fault-$stamp"
        Assert-M3PathGuard -Kind 'uat-root-target' -Arguments @{ Path = $faultRoot } -Label '故障清理用例根' | Out-Null
        $faultResult = Invoke-VerifyM3Ui @('-Exe', $Exe, '-Root', $faultRoot, '-FaultAfterSettings')
        $expectedFaultRun = '"' + (Join-Path $faultRoot 'app\workmanager.exe') + '"'
        $faultCreatedProved = ($faultResult.Output -match 'M3_E2E_FAULT_CREATED') -and
            ($faultResult.Output -match [regex]::Escape('shortcut=True')) -and
            ($faultResult.Output -match [regex]::Escape('expectedRun=' + $expectedFaultRun)) -and
            ($faultResult.Output -match 'owner=[0-9a-fA-F-]{36}')
        Add-Check '故障清理：先证明本轮确实创建系统资源' $faultCreatedProved ''
        Add-Check '故障注入在设置页创建系统资源后中止' (
            $faultResult.ExitCode -ne 0 -and $faultResult.Output -match 'M3_E2E_FAULT_INJECTED=after-settings'
        ) ('exit=' + [string]$faultResult.ExitCode)
        Add-Check '故障后 Debug 开机启动按本轮归属清理' (
            $null -eq (Get-M3RunValue $script:M3DebugRunValue) -and
            $null -eq (Get-M3RunValue $script:M3DebugRunMarker) -and
            $null -eq (Get-M3InstallOwner 'Debug')
        ) ('run=' + [string](Get-M3RunValue $script:M3DebugRunValue) + ' owner=' + [string](Get-M3InstallOwner 'Debug'))
        Add-Check '故障后 Debug Toast 快捷方式已清理' (-not (Test-Path -LiteralPath $ToastShortcut)) $ToastShortcut
        Assert-RealConfigUnchanged '故障清理后'
        Add-Check '故障后本轮数据库保留供诊断' (
            Test-Path -LiteralPath (Join-Path $faultRoot 'app\data\database\work.db') -PathType Leaf
        ) (Get-M3DisplayPath $faultRoot)
        Remove-Item -LiteralPath $faultRoot -Force -Recurse -ErrorAction SilentlyContinue

        # ------------------------------------------------------------------
        # 2d. 清理归属语义：当前安装归属优先，旧标记仅在归属为空时作辅助证据。
        # ------------------------------------------------------------------
        $ownershipBase = 'HKCU:\Software\WorkManager\M3Isolation-Ownership-' + $stamp
        $ownershipRunKey = $ownershipBase + '\Run'
        $ownershipAppKey = $ownershipBase + '\App'
        New-Item -Path $ownershipRunKey, $ownershipAppKey -Force | Out-Null
        $realRunKey = $script:M3RunKey
        $realAppKey = $script:M3AppKey
        $script:M3RunKey = $ownershipRunKey
        $script:M3AppKey = $ownershipAppKey
        $ownedRoundId = '66666666-6666-4666-8666-666666666666'
        $ownedForeignId = '77777777-7777-4777-8777-777777777777'
        $ownedExpectedRun = '"D:\WorkManager-test-data\round\app\workmanager.exe"'
        $ownedForeignRun = '"C:\Foreign\WorkManager.exe"'

        function Reset-OwnershipFixture([string]$Owner, [string]$Legacy, [string]$RunValue) {
            Remove-ItemProperty -Path $ownershipRunKey -Name $script:M3DebugRunValue -ErrorAction SilentlyContinue
            Remove-ItemProperty -Path $ownershipRunKey -Name $script:M3DebugRunMarker -ErrorAction SilentlyContinue
            Remove-ItemProperty -Path $ownershipAppKey -Name $script:M3DebugInstallValue -ErrorAction SilentlyContinue
            if ($null -ne $RunValue) { Set-ItemProperty -Path $ownershipRunKey -Name $script:M3DebugRunValue -Value $RunValue }
            if ($null -ne $Legacy) { Set-ItemProperty -Path $ownershipRunKey -Name $script:M3DebugRunMarker -Value $Legacy }
            if ($null -ne $Owner) { Set-ItemProperty -Path $ownershipAppKey -Name $script:M3DebugInstallValue -Value $Owner }
        }
        function Read-OwnershipFixture {
            return [pscustomobject]@{
                run = (Get-M3RunValue $script:M3DebugRunValue)
                legacy = (Get-M3RunValue $script:M3DebugRunMarker)
                owner = (Get-M3InstallOwner 'Debug')
            }
        }

        Reset-OwnershipFixture $ownedForeignId $ownedRoundId $ownedForeignRun
        $conflictCleared = Clear-M3OwnedAutostart -InstallId $ownedRoundId -RoundCreated $true -ExpectedRunValue $ownedExpectedRun
        $conflictAfter = Read-OwnershipFixture
        Add-Check '清理归属：当前归属是另一安装时保留其启动命令' (
            (-not $conflictCleared) -and $conflictAfter.run -eq $ownedForeignRun -and
            $conflictAfter.owner -eq $ownedForeignId -and $conflictAfter.legacy -eq $ownedRoundId
        ) (($conflictAfter | ConvertTo-Json -Compress))

        Reset-OwnershipFixture $null $ownedRoundId $ownedExpectedRun
        $legacyCleared = Clear-M3OwnedAutostart -InstallId $ownedRoundId -RoundCreated $true -ExpectedRunValue $ownedExpectedRun
        $legacyAfter = Read-OwnershipFixture
        Add-Check '清理归属：当前归属为空时旧标记可作为辅助证据清理' (
            $legacyCleared -and $null -eq $legacyAfter.run -and [string]::IsNullOrWhiteSpace([string]$legacyAfter.owner)
        ) (($legacyAfter | ConvertTo-Json -Compress))

        Reset-OwnershipFixture $ownedRoundId $null $ownedExpectedRun
        $ownerCleared = Clear-M3OwnedAutostart -InstallId $ownedRoundId -RoundCreated $true -ExpectedRunValue $ownedExpectedRun
        $ownerAfter = Read-OwnershipFixture
        Add-Check '清理归属：当前归属是本轮时按创建记录清理' (
            $ownerCleared -and $null -eq $ownerAfter.run -and $null -eq $ownerAfter.owner
        ) (($ownerAfter | ConvertTo-Json -Compress))

        Reset-OwnershipFixture $ownedRoundId $ownedRoundId $ownedForeignRun
        $mismatchCleared = Clear-M3OwnedAutostart -InstallId $ownedRoundId -RoundCreated $true -ExpectedRunValue $ownedExpectedRun
        $mismatchAfter = Read-OwnershipFixture
        Add-Check '清理归属：当前 Run 值与本轮记录不一致时保留' (
            (-not $mismatchCleared) -and $mismatchAfter.run -eq $ownedForeignRun -and $mismatchAfter.owner -eq $ownedRoundId
        ) (($mismatchAfter | ConvertTo-Json -Compress))

        Reset-OwnershipFixture $null $null $ownedExpectedRun
        $noEvidenceCleared = Clear-M3OwnedAutostart -InstallId $ownedRoundId -RoundCreated $true -ExpectedRunValue $ownedExpectedRun
        $noEvidenceAfter = Read-OwnershipFixture
        Add-Check '清理归属：归属与旧标记都无法确认时保留' (
            (-not $noEvidenceCleared) -and $noEvidenceAfter.run -eq $ownedExpectedRun
        ) (($noEvidenceAfter | ConvertTo-Json -Compress))

        Reset-OwnershipFixture $ownedRoundId $null $ownedExpectedRun
        $noRecordCleared = Clear-M3OwnedAutostart -InstallId $ownedRoundId -RoundCreated $false -ExpectedRunValue ''
        $noRecordAfter = Read-OwnershipFixture
        Add-Check '清理归属：本轮没有创建记录时不清理' (
            (-not $noRecordCleared) -and $noRecordAfter.run -eq $ownedExpectedRun -and $noRecordAfter.owner -eq $ownedRoundId
        ) (($noRecordAfter | ConvertTo-Json -Compress))

        $script:M3RunKey = $realRunKey
        $script:M3AppKey = $realAppKey
        if ($ownershipBase.StartsWith('HKCU:\Software\WorkManager\M3Isolation-Ownership-')) {
            Remove-Item -LiteralPath $ownershipBase -Recurse -Force -ErrorAction SilentlyContinue
        }
        Add-Check '清理归属用例隔离键已删除' (-not (Test-Path -LiteralPath $ownershipBase)) $ownershipBase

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
                $probeExit -eq 2 -and $probeOutput -match 'PROBE_M3_ERROR=native-path-guard'
            ) ('exit=' + [string]$probeExit + ' ' + $probeOutput.Trim())
            Add-Check '种子把原始 Junction 路径交给原生守卫并拒绝' (
                $seedExit -eq 2 -and $seedOutput -match 'SEED_M3_ERROR=native-path-guard'
            ) ('exit=' + [string]$seedExit + ' ' + $seedOutput.Trim())
            Add-Check '被拒绝后数据库内容未变化' ($beforeDbHash -eq $afterDbHash) ([string]$afterDbHash)
            try { [System.IO.Directory]::Delete($dbLink, $false) } catch { }
        }
        else {
            Add-Check '种子/探针 Junction 守卫用例已执行' $false '未从 M3 联测输出读取到本轮根目录'
        }
    }

    # 最终：真实 Debug 与正式版配置必须回到运行前状态，不留测试值。
    Assert-RealConfigUnchanged '隔离专项结束'
    Add-Check '真实 Debug 配置无测试残留' (
        $null -eq (Get-M3RunValue $script:M3DebugRunValue) -and
        $null -eq (Get-M3RunValue $script:M3DebugRunMarker) -and
        $null -eq (Get-M3InstallOwner 'Debug') -and
        -not (Test-Path -LiteralPath $ToastShortcut)
    ) ''
}
catch {
    $detail = $_.Exception.Message
    if (-not [string]::IsNullOrWhiteSpace($_.ScriptStackTrace)) {
        $detail = $detail + ' @ ' + $_.ScriptStackTrace
    }
    Add-Check '隔离专项未抛出异常' $false $detail
}
finally {
    Stop-Decoy
    Restore-IsolationFixture
    if ($script:IsolatedCreated) {
        # 异常退出也清理隔离测试命名空间；只删除本轮创建且仍在测试根内的路径。
        if ($script:IsolatedConfigParent -and $script:IsolatedConfigParent.StartsWith($TestRoot + '\', [System.StringComparison]::OrdinalIgnoreCase) -and
            (Test-Path -LiteralPath $script:IsolatedConfigParent)) {
            Remove-Item -LiteralPath $script:IsolatedConfigParent -Recurse -Force -ErrorAction SilentlyContinue
        }
        if ($script:IsolatedBaseKey -and $script:IsolatedBaseKey.StartsWith('HKCU:\Software\WorkManager\M3Isolation-') -and
            (Test-Path -LiteralPath $script:IsolatedBaseKey)) {
            Remove-Item -LiteralPath $script:IsolatedBaseKey -Recurse -Force -ErrorAction SilentlyContinue
        }
        $script:IsolatedCreated = $false
    }
}

$passed = ($script:Checks | Where-Object { $_.pass }).Count
$total = $script:Checks.Count
$summary = [pscustomobject]@{
    startedAt = (Get-Date).ToString('o')
    failClosed = $script:FailClosed
    failClosedReason = $script:FailClosedReason
    passed = $passed
    total = $total
    failed = $total - $passed
    checks = $script:Checks
}
if ($script:FailClosed) {
    $terminalJson = (ConvertTo-M3SanitizedValue $summary) | ConvertTo-Json -Depth 12
    Write-Host "M3_ISOLATION_SUMMARY=terminal-only passed=$passed total=$total"
    Write-Host $terminalJson
    exit 1
}
$evidenceDir = Join-Path $TestRoot "m3-isolation-$stamp"
if (Test-Path -LiteralPath $TestRoot -PathType Container) {
    New-Item -ItemType Directory -Force -Path $evidenceDir | Out-Null
    Write-M3SanitizedSummary $summary (Join-Path $evidenceDir 'm3-isolation-summary.json') | Out-Null
    Write-Host "M3_ISOLATION_SUMMARY=$(Join-Path $evidenceDir 'm3-isolation-summary.json') passed=$passed total=$total"
}
if ($passed -ne $total) { exit 1 }
exit 0
