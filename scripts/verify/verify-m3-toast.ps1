# M3 Toast 授权/快捷方式/安装归属/超时响应专项（隔离 Debug 实例）。
#
# 复用仓库既有原生路径守卫；启动后核对 runtimeMode=debug-test 与 dataRoot/databasePath/PID。
# 正式版 `WorkManager` 注册表值、安装归属与 `WorkManager.lnk` 哨兵始终保持原样；
# 本脚本只操作属于本轮安装 ID 的 Debug 资源。
#
# 覆盖：
# 1. 安装 A 开启 Toast：快捷方式存在、说明含 A 的安装 ID、HKCU Run 不写安装标记；
# 2. 同通道安装 B 尝试覆盖/关闭：A 的文件哈希、A 的数据库授权状态原样保留；
# 3. 安装 A 关闭 Toast：只删除 A 的快捷方式；
# 4. 快捷方式后台写入超时：界面收到失败后，后台任务即使随后完成也不发布/删除文件。
param([string]$Exe = '')

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'M3VerifyCommon.ps1')

$TestRoot = $script:M3TestRoot
if ($Exe -eq '') { $Exe = Join-Path $script:M3RepoRoot 'target\debug\workmanager.exe' }
$Exe = (Resolve-Path $Exe).Path
$ExeSha256 = (Get-FileHash -LiteralPath $Exe -Algorithm SHA256).Hash
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$RootA = Join-Path $TestRoot "m3-toast-a-$stamp"
$RootB = Join-Path $TestRoot "m3-toast-b-$stamp"
$RootC = Join-Path $TestRoot "m3-toast-timeout-$stamp"
$RunExeA = Join-Path $RootA 'app\workmanager.exe'
$DataA = Join-Path $RootA 'app\data'
$DataB = Join-Path $RootB 'app\data'
$DataC = Join-Path $RootC 'app\data'
$DatabaseA = Join-Path $DataA 'database\work.db'
$DatabaseB = Join-Path $DataB 'database\work.db'
$DatabaseC = Join-Path $DataC 'database\work.db'
$EvidenceA = Join-Path $RootA 'evidence'
$EvidenceB = Join-Path $RootB 'evidence'
$EvidenceC = Join-Path $RootC 'evidence'
$ClockA = Join-Path $RootA 'clock.txt'
$ClockB = Join-Path $RootB 'clock.txt'
$ClockC = Join-Path $RootC 'clock.txt'
$Evidence = $EvidenceA
$ToastShortcut = Get-M3ShortcutPath $script:M3DebugShortcutName
$FormalShortcut = Get-M3ShortcutPath $script:M3FormalShortcutName

$script:Checks = New-Object System.Collections.Generic.List[object]
$script:Processes = New-Object System.Collections.Generic.List[object]
$script:ProcessStartTimes = @{}
$script:ProcessDataRoots = @{}
$script:FormalRunCreated = $false
$script:FormalShortcutCreated = $false
$script:InstallIds = New-Object System.Collections.Generic.List[string]

function Add-Check([string]$Name, [bool]$Pass, [string]$Detail = '') {
    $script:Checks.Add([pscustomobject]@{ name = $Name; pass = $Pass; detail = $Detail })
    $status = if ($Pass) { 'PASS' } else { 'FAIL' }
    Write-Host "$status $Name$(if ($Detail -ne '') { " - $Detail" } else { '' })"
}

function Get-FreePort {
    $listener = [System.Net.Sockets.TcpListener]::new([System.Net.IPAddress]::Loopback, 0)
    $listener.Start()
    try { return ([System.Net.IPEndPoint]$listener.LocalEndpoint).Port } finally { $listener.Stop() }
}

function Start-ToastApp([string]$Label, [string]$DataRoot, [string]$Database, [string]$EvidenceDir, [hashtable]$ExtraEnv = @{}) {
    $appDir = Join-Path (Split-Path (Split-Path $DataRoot -Parent) -Parent) 'app'
    New-Item -ItemType Directory -Force -Path $appDir, $DataRoot, $EvidenceDir | Out-Null
    $runExe = Join-Path $appDir 'workmanager.exe'
    if (-not (Test-Path -LiteralPath $runExe -PathType Leaf)) {
        Copy-Item -LiteralPath $Exe -Destination $runExe -Force
    }
    $clock = Join-Path (Split-Path $appDir -Parent) 'clock.txt'
    [System.IO.File]::WriteAllText($clock, '2026-12-07T09:00:00+08:00', [System.Text.UTF8Encoding]::new($false))
    $port = Get-FreePort
    $env:WORKMANAGER_TEST_PORTABLE_ROOT = $DataRoot
    $env:WORKMANAGER_TEST_CLOCK_FILE = $clock
    $env:WORKMANAGER_TEST_REMINDER_TICK_MS = '2000'
    $env:WORKMANAGER_TEST_RESUME_GAP_MS = '4000'
    $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--remote-debugging-port=$port"
    foreach ($key in $ExtraEnv.Keys) { Set-Item -Path ('Env:' + $key) -Value ([string]$ExtraEnv[$key]) }
    $logBase = Join-Path (Split-Path $appDir -Parent) "app-$port"
    try {
        $process = Start-Process -FilePath $runExe -WorkingDirectory $appDir -PassThru `
            -RedirectStandardOutput "$logBase-out.log" -RedirectStandardError "$logBase-err.log"
    } finally {
        foreach ($name in @(
            'WORKMANAGER_TEST_PORTABLE_ROOT', 'WORKMANAGER_TEST_CLOCK_FILE',
            'WORKMANAGER_TEST_REMINDER_TICK_MS', 'WORKMANAGER_TEST_RESUME_GAP_MS',
            'WORKMANAGER_TEST_TOAST_TIMEOUT_MS', 'WORKMANAGER_TEST_TOAST_JOB_DELAY_MS',
            'WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS'
        )) {
            Remove-Item ('Env:' + $name) -ErrorAction SilentlyContinue
        }
    }
    $script:Processes.Add([pscustomobject]@{ Process = $process; Port = $port; AppDir = $appDir; RunExe = $runExe; Evidence = $EvidenceDir })
    $script:ProcessStartTimes[$process.Id] = $process.StartTime
    $script:ProcessDataRoots[$process.Id] = $DataRoot

    $deadline = (Get-Date).AddSeconds(60)
    $ready = $false
    while ((Get-Date) -lt $deadline) {
        try {
            $response = Invoke-WebRequest -Uri "http://127.0.0.1:$port/json/list" -TimeoutSec 2 -UseBasicParsing
            if ($response.StatusCode -eq 200) { $ready = $true; break }
        } catch { Start-Sleep -Milliseconds 300 }
    }
    if (-not $ready) { throw ($Label + ' CDP 不可用') }
    Assert-M3InstanceIdentity $port $process.Id $DataRoot $Database
    Add-Check ($Label + ' 实例身份（Debug/数据库/PID）') $true ''
    return [pscustomobject]@{ Process = $process; Port = $port; AppDir = $appDir; RunExe = $runExe }
}

function Stop-ToastApp($App) {
    if ($null -eq $App) { return }
    $process = $App.Process
    $expectedStart = $script:ProcessStartTimes[$process.Id]
    $dataRoot = $script:ProcessDataRoots[$process.Id]
    if ($null -eq $expectedStart -or [string]::IsNullOrWhiteSpace($dataRoot)) {
        Write-Host ('CLEANUP_KEEP_PROCESS pid=' + [string]$process.Id + ' reason=not-this-round')
        return
    }
    try {
        $process.Refresh()
        if (-not $process.HasExited -and $process.StartTime -ne $expectedStart) {
            Write-Host ('CLEANUP_KEEP_PROCESS pid=' + [string]$process.Id + ' reason=start-time-changed')
            return
        }
        if (-not $process.HasExited) {
            Stop-Process -Id $process.Id -Force -ErrorAction SilentlyContinue
            [void]$process.WaitForExit(10000)
        }
    } catch { }
    $deadline = (Get-Date).AddSeconds(15)
    while ((Get-Date) -lt $deadline) {
        $stale = @(Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe'" -ErrorAction SilentlyContinue |
            Where-Object { $_.CommandLine -and $_.CommandLine.Contains($dataRoot) })
        if ($stale.Count -eq 0) { break }
        foreach ($child in $stale) { Stop-Process -Id $child.ProcessId -Force -ErrorAction SilentlyContinue }
        Start-Sleep -Milliseconds 300
    }
    for ($index = $script:Processes.Count - 1; $index -ge 0; $index--) {
        if ($script:Processes[$index].Process.Id -eq $process.Id) {
            $script:Processes.RemoveAt($index)
        }
    }
    [void]$script:ProcessStartTimes.Remove($process.Id)
    [void]$script:ProcessDataRoots.Remove($process.Id)
}

function Invoke-ToastStage([int]$Port, [string]$Stage, [string]$EvidenceDir, [string]$Clock, [string]$DataRoot, [string]$Database) {
    $node = (Get-Command node).Source
    $previousErrorAction = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        & $node (Join-Path $PSScriptRoot 'inspect-m3-ui.mjs') --port $Port --stage $Stage --evidence $EvidenceDir `
            --clock $Clock --data-root $DataRoot --database $Database | Out-Host
        return [int]$LASTEXITCODE
    } finally {
        $ErrorActionPreference = $previousErrorAction
    }
}

function Invoke-Probe([string]$Database) {
    $python = (Get-Command python).Source
    $previousErrorAction = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        $output = & $python (Join-Path $PSScriptRoot 'probe-m3-db.py') --database $Database --stage toast 2>&1
    } finally {
        $ErrorActionPreference = $previousErrorAction
    }
    $line = $output | Where-Object { $_ -like 'PROBE_M3_OK=*' } | Select-Object -First 1
    if (-not $line) { return $null }
    return ($line.Substring('PROBE_M3_OK='.Length) | ConvertFrom-Json)
}

function Get-InstallId([string]$Database) {
    $probe = Invoke-Probe $Database
    if ($null -eq $probe -or $null -eq $probe.settings) { return $null }
    $id = [string]$probe.settings.installation_id
    if (-not [string]::IsNullOrWhiteSpace($id) -and -not $script:InstallIds.Contains($id)) {
        [void]$script:InstallIds.Add($id)
    }
    return $id
}

function Invoke-Cleanup {
    foreach ($app in @($script:Processes.ToArray())) {
        Stop-ToastApp $app
    }
    if (Test-Path -LiteralPath $ToastShortcut -PathType Leaf) {
        $info = Get-M3ShortcutInfo $ToastShortcut
        $owned = $false
        foreach ($id in $script:InstallIds) {
            if (Test-M3ShortcutOwnedBy $info $id) { $owned = $true; break }
        }
        if ($owned) {
            Remove-Item -LiteralPath $ToastShortcut -Force -ErrorAction SilentlyContinue
            Write-Host 'CLEANUP_SHORTCUT=removed-owned'
        } else {
            Write-Host ('CLEANUP_KEEP_SHORTCUT ' + [string]$info.description)
        }
    }
    try {
        $cleared = Clear-M3OwnedAutostart $DatabaseA { param($db, $stage) Invoke-Probe $db }
        if ($cleared) { Write-Host 'CLEANUP_AUTOSTART=removed-owned' }
    } catch {
        Write-Host ('CLEANUP_AUTOSTART_ERROR=' + $_.Exception.Message)
    }
    if ($script:FormalRunCreated) {
        Remove-ItemProperty -Path $script:M3RunKey -Name $script:M3FormalRunValue -ErrorAction SilentlyContinue
    }
    if ($script:FormalShortcutCreated -and (Test-Path -LiteralPath $FormalShortcut)) {
        Remove-Item -LiteralPath $FormalShortcut -Force -ErrorAction SilentlyContinue
    }
}

$appA = $null
$appB = $null
$appC = $null
$shortcutBefore = $null
try {
    Assert-M3PathGuard -Kind 'test-root' -Arguments @{ Path = $TestRoot } -Label '测试根信任锚' | Out-Null
    Add-Check '原生路径守卫：测试根信任锚' $true $TestRoot
    Assert-M3PathGuard -Kind 'uat-root-target' -Arguments @{ Path = $RootA } -Label 'Toast A 用例根目录' | Out-Null
    Assert-M3PathGuard -Kind 'uat-root-target' -Arguments @{ Path = $RootB } -Label 'Toast B 用例根目录' | Out-Null
    Assert-M3PathGuard -Kind 'uat-root-target' -Arguments @{ Path = $RootC } -Label 'Toast 超时用例根目录' | Out-Null

    $formalBefore = Get-M3FormalConfigSnapshot
    if ($null -eq $formalBefore.runValue) {
        Set-ItemProperty -Path $script:M3RunKey -Name $script:M3FormalRunValue -Value '"C:\WorkManagerFormalSentinel\WorkManager.exe"'
        $script:FormalRunCreated = $true
    }
    if (-not $formalBefore.shortcutExists) {
        [System.IO.File]::WriteAllText($FormalShortcut, 'WorkManager formal Toast shortcut sentinel', [System.Text.UTF8Encoding]::new($false))
        $script:FormalShortcutCreated = $true
    }
    $formalBaseline = Get-M3FormalConfigSnapshot
    Add-Check '正式配置哨兵已建立' ($null -ne $formalBaseline.runValue -and $formalBaseline.shortcutExists) ''

    $existingRun = Get-M3RunValue $script:M3DebugRunValue
    $existingLegacy = Get-M3RunValue $script:M3DebugRunMarker
    $existingOwner = Get-M3InstallOwner 'Debug'
    $existingShortcut = Test-Path -LiteralPath $ToastShortcut
    Add-Check 'Debug 系统设置前置隔离' (
        $null -eq $existingRun -and $null -eq $existingLegacy -and $null -eq $existingOwner -and -not $existingShortcut
    ) ('run=' + [string]$existingRun + ' legacy=' + [string]$existingLegacy + ' owner=' + [string]$existingOwner)
    if ($null -ne $existingRun -or $null -ne $existingLegacy -or $null -ne $existingOwner -or $existingShortcut) {
        throw '检测到其他 Debug 实例的系统设置，拒绝覆盖。'
    }

    New-Item -ItemType Directory -Force -Path (Join-Path $RootA 'app'), $DataA, $EvidenceA,
        (Join-Path $RootB 'app'), $DataB, $EvidenceB,
        (Join-Path $RootC 'app'), $DataC, $EvidenceC | Out-Null
    Copy-Item -LiteralPath $Exe -Destination $RunExeA -Force
    foreach ($case in @(
        @{ root = $RootA; db = $DatabaseA; evidence = $EvidenceA; label = 'A' },
        @{ root = $RootB; db = $DatabaseB; evidence = $EvidenceB; label = 'B' },
        @{ root = $RootC; db = $DatabaseC; evidence = $EvidenceC; label = 'C' }
    )) {
        Assert-M3PathGuard -Kind 'uat-root' -Arguments @{ Path = $case.root } -Label ('Toast ' + $case.label + ' 用例根目录') | Out-Null
        Assert-M3PathGuard -Kind 'database-target' -Arguments @{ Path = $case.db } -Label ('Toast ' + $case.label + ' 数据库目标') | Out-Null
        Assert-M3PathGuard -Kind 'evidence-dir-target' -Arguments @{ UatRoot = $case.root; Path = $case.evidence } -Label ('Toast ' + $case.label + ' 证据目录') | Out-Null
    }

    # ------------------------------------------------------------------
    # A：开启 Toast，创建带安装 ID 的快捷方式；HKCU Run 不写归属标记。
    # ------------------------------------------------------------------
    $appA = Start-ToastApp '安装 A' $DataA $DatabaseA $EvidenceA
    $enableExit = Invoke-ToastStage $appA.Port 'toast-enable' $EvidenceA $ClockA $DataA $DatabaseA
    Add-Check '安装 A 开启 Toast 流程返回' ($enableExit -eq 0) ('exit=' + [string]$enableExit)
    $installIdA = Get-InstallId $DatabaseA
    $probeA = Invoke-Probe $DatabaseA
    Add-Check '安装 A 已生成安装 ID' (-not [string]::IsNullOrWhiteSpace($installIdA)) ([string]$installIdA)
    Add-Check '安装 A 的 Toast 授权已保存' ($null -ne $probeA -and $probeA.settings.windows_toast_enabled -eq $true) (
        [string]$probeA.settings.windows_toast_enabled
    )
    $shortcutA = Get-M3ShortcutInfo $ToastShortcut
    Add-Check '安装 A 的快捷方式存在且归属正确' (Test-M3ShortcutOwnedBy $shortcutA $installIdA) (
        (Get-M3SanitizedText ([string]$shortcutA.description))
    )
    Add-Check '安装 A 的快捷方式目标指向本轮隔离 EXE' (
        $null -ne $shortcutA -and [System.IO.Path]::GetFullPath($shortcutA.target) -eq [System.IO.Path]::GetFullPath($RunExeA)
    ) (Get-M3DisplayExePath ([string]$shortcutA.target))
    Add-Check 'HKCU Run 未写入安装归属标记' (
        $null -eq (Get-M3RunValue $script:M3DebugRunValue) -and $null -eq (Get-M3RunValue $script:M3DebugRunMarker)
    ) ''
    $shortcutBefore = $shortcutA
    Stop-ToastApp $appA

    # ------------------------------------------------------------------
    # B：同通道不同安装，尝试覆盖/关闭 A 的快捷方式。
    # ------------------------------------------------------------------
    $appB = Start-ToastApp '安装 B' $DataB $DatabaseB $EvidenceB
    $conflictExit = Invoke-ToastStage $appB.Port 'toast-conflict' $EvidenceB $ClockB $DataB $DatabaseB
    Add-Check '安装 B 覆盖/关闭被拒绝且流程返回' ($conflictExit -eq 0) ('exit=' + [string]$conflictExit)
    $installIdB = Get-InstallId $DatabaseB
    Add-Check '安装 B 是不同安装 ID' (
        -not [string]::IsNullOrWhiteSpace($installIdB) -and $installIdB -ne $installIdA
    ) ([string]$installIdB)
    $shortcutAfterB = Get-M3ShortcutInfo $ToastShortcut
    Add-Check '安装 B 操作后 A 的快捷方式字节不变' (
        $null -ne $shortcutBefore -and $null -ne $shortcutAfterB -and
        $shortcutBefore.sha256 -eq $shortcutAfterB.sha256
    ) ([string]$shortcutAfterB.sha256)
    Add-Check '安装 B 操作后 A 的快捷方式仍归属 A' (Test-M3ShortcutOwnedBy $shortcutAfterB $installIdA) ''
    $probeAAfterB = Invoke-Probe $DatabaseA
    Add-Check '安装 B 操作后 A 的授权状态保持开启' (
        $null -ne $probeAAfterB -and $probeAAfterB.settings.windows_toast_enabled -eq $true
    ) ([string]$probeAAfterB.settings.windows_toast_enabled)
    $probeB = Invoke-Probe $DatabaseB
    Add-Check '安装 B 自身授权状态保持关闭' (
        $null -ne $probeB -and $null -ne $probeB.settings -and
        ($null -eq $probeB.settings.windows_toast_enabled -or $probeB.settings.windows_toast_enabled -eq $false)
    ) ([string]$probeB.settings.windows_toast_enabled)
    Add-Check '安装 B 未创建 HKCU Run 归属标记' (
        $null -eq (Get-M3RunValue $script:M3DebugRunValue) -and $null -eq (Get-M3RunValue $script:M3DebugRunMarker)
    ) ''
    Stop-ToastApp $appB

    # ------------------------------------------------------------------
    # A 再次启动并关闭 Toast：只删除 A 的快捷方式。
    # ------------------------------------------------------------------
    $appA = Start-ToastApp '安装 A（关闭）' $DataA $DatabaseA $EvidenceA
    $disableExit = Invoke-ToastStage $appA.Port 'toast-disable' $EvidenceA $ClockA $DataA $DatabaseA
    Add-Check '安装 A 关闭 Toast 流程返回' ($disableExit -eq 0) ('exit=' + [string]$disableExit)
    Add-Check '安装 A 关闭后快捷方式已删除' (-not (Test-Path -LiteralPath $ToastShortcut)) $ToastShortcut
    $probeADisabled = Invoke-Probe $DatabaseA
    Add-Check '安装 A 关闭后授权状态为关闭' (
        $null -ne $probeADisabled -and $probeADisabled.settings.windows_toast_enabled -eq $false
    ) ([string]$probeADisabled.settings.windows_toast_enabled)
    Stop-ToastApp $appA

    # ------------------------------------------------------------------
    # C：后台写入超时。界面收到失败后，后台任务延迟完成也不得发布文件。
    # ------------------------------------------------------------------
    New-Item -ItemType Directory -Force -Path (Join-Path $RootC 'app'), $DataC | Out-Null
    $appC = Start-ToastApp '安装 C（超时）' $DataC $DatabaseC $EvidenceC @{
        WORKMANAGER_TEST_TOAST_TIMEOUT_MS = '600'
        WORKMANAGER_TEST_TOAST_JOB_DELAY_MS = '2500'
    }
    $timeoutExit = Invoke-ToastStage $appC.Port 'toast-timeout' $EvidenceC $ClockC $DataC $DatabaseC
    Add-Check '超时专项界面收到失败且返回' ($timeoutExit -eq 0) ('exit=' + [string]$timeoutExit)
    Start-Sleep -Seconds 2
    Add-Check '超时后后台任务未发布快捷方式' (-not (Test-Path -LiteralPath $ToastShortcut)) $ToastShortcut
    $probeC = Invoke-Probe $DatabaseC
    Add-Check '超时后安装 C 授权状态保持关闭' (
        $null -ne $probeC -and $null -ne $probeC.settings -and
        ($null -eq $probeC.settings.windows_toast_enabled -or $probeC.settings.windows_toast_enabled -eq $false)
    ) ([string]$probeC.settings.windows_toast_enabled)
    Add-Check '超时后 HKCU Run/归属保持未创建' (
        $null -eq (Get-M3RunValue $script:M3DebugRunValue) -and
        $null -eq (Get-M3RunValue $script:M3DebugRunMarker) -and
        $null -eq (Get-M3InstallOwner 'Debug')
    ) ''
    Stop-ToastApp $appC

    $formalAfter = Get-M3FormalConfigSnapshot
    foreach ($check in (Compare-M3FormalConfig $formalBaseline $formalAfter)) {
        Add-Check $check.name $check.pass $check.detail
    }
} catch {
    Add-Check 'Toast 专项未抛出异常' $false $_.Exception.Message
} finally {
    Invoke-Cleanup
}

$passed = ($script:Checks | Where-Object { $_.pass }).Count
$total = $script:Checks.Count
$summary = [pscustomobject]@{
    root = (Get-M3DisplayPath $RootA)
    exe = (Get-M3DisplayExePath $Exe)
    build = [pscustomobject]@{ sourceSha256 = $ExeSha256 }
    startedAt = (Get-Date).ToString('o')
    passed = $passed
    total = $total
    failed = $total - $passed
    checks = $script:Checks
}
if (Test-Path -LiteralPath $Evidence -PathType Container) {
    Write-M3SanitizedSummary $summary (Join-Path $Evidence 'm3-toast-summary.json') | Out-Null
}
Write-Host "TOAST_SMOKE_ROOT=$RootA"
if ($passed -ne $total) { exit 1 }
exit 0
