# M3 阶段联测编排脚本（Windows / PowerShell 7）
#
# 覆盖：
# 1. 原生路径守卫通过后才创建隔离目录、写时钟/证据、启动 Debug 实例；
# 2. 每次启动后核对 runtimeMode=debug-test、dataRoot、databasePath 与本轮目录一致；
# 3. 正式版开机启动值/Toast 快捷方式哨兵在全部 Debug 操作后保持原样；
# 4. 启动补发、5 分钟节奏、WM_POWERBROADCAST 短睡眠补发、NtSuspend 长间隔兜底；
# 5. 逐项复盘、补录、关闭隐藏、后台提醒重显、重启续接、完成停止；
# 6. 设置页 Toast/开机启动/工作日历，路径修复只处理本安装授权项；
# 7. 无计划日手动空复盘、改日历后断点续接、18:29/18:31 截止与“昨天没有工作”；
# 8. 异常清理只停止本轮进程、只删除本轮创建且仍属于本轮安装的系统集成项。
#
# 数据全部为虚构内容；只使用 D:\WorkManager-test-data 下的隔离目录。
# 用法：pwsh -File scripts/verify/verify-m3-ui.ps1 [-Exe <path>] [-Root <dir>]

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
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
if ($Root -eq '') {
    $Root = Join-Path $TestRoot "m3-e2e-$stamp"
}
$Root = [System.IO.Path]::GetFullPath($Root)

$AppDir = Join-Path $Root 'app'
$DataRoot = Join-Path $AppDir 'data'
$EvidenceDir = Join-Path $Root 'evidence'
$ClockFile = Join-Path $Root 'clock.txt'
$Database = Join-Path $DataRoot 'database\work.db'

$CutoffRoot = Join-Path $TestRoot "m3-cutoff-$stamp"
$CutoffAppDir = Join-Path $CutoffRoot 'app'
$CutoffDataRoot = Join-Path $CutoffAppDir 'data'
$CutoffEvidence = Join-Path $CutoffRoot 'evidence'
$CutoffClock = Join-Path $CutoffRoot 'clock.txt'
$CutoffDatabase = Join-Path $CutoffDataRoot 'database\work.db'

$EmptyRoot = Join-Path $TestRoot "m3-empty-$stamp"
$EmptyAppDir = Join-Path $EmptyRoot 'app'
$EmptyDataRoot = Join-Path $EmptyAppDir 'data'
$EmptyEvidence = Join-Path $EmptyRoot 'evidence'
$EmptyClock = Join-Path $EmptyRoot 'clock.txt'
$EmptyDatabase = Join-Path $EmptyDataRoot 'database\work.db'

$CalendarRoot = Join-Path $TestRoot "m3-calendar-$stamp"
$CalendarAppDir = Join-Path $CalendarRoot 'app'
$CalendarDataRoot = Join-Path $CalendarAppDir 'data'
$CalendarEvidence = Join-Path $CalendarRoot 'evidence'
$CalendarClock = Join-Path $CalendarRoot 'clock.txt'
$CalendarDatabase = Join-Path $CalendarDataRoot 'database\work.db'

$ToastShortcut = Get-M3ShortcutPath $script:M3DebugShortcutName
$FormalShortcut = Get-M3ShortcutPath $script:M3FormalShortcutName

$script:Checks = New-Object System.Collections.Generic.List[object]
$script:StartedApps = New-Object System.Collections.Generic.List[object]
$script:AppDataRoots = @{}
$script:CurrentApp = $null
$script:CurrentErrLog = ''
$script:CleanupDone = $false
$script:FormalRunCreated = $false
$script:FormalShortcutCreated = $false
$script:DebugShortcutCreated = $false
$script:AutostartOwnedByRun = $false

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

function Set-M3Clock([string]$Path, [string]$Value) {
    [System.IO.File]::WriteAllText($Path, $Value, [System.Text.UTF8Encoding]::new($false))
}

Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public static class M3Native {
    [DllImport("ntdll.dll")] public static extern int NtSuspendProcess(IntPtr processHandle);
    [DllImport("ntdll.dll")] public static extern int NtResumeProcess(IntPtr processHandle);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool EnumWindows(EnumWindowsProc callback, IntPtr lParam);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint processId);
    [DllImport("user32.dll")] public static extern bool IsWindow(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hWnd, int nCmdShow);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowW(string className, string windowName);
    [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr hWnd, uint msg, UIntPtr wParam, IntPtr lParam);
    public delegate bool EnumWindowsProc(IntPtr hWnd, IntPtr lParam);
}
"@

function Get-MainWindowHandle([int]$ProcessId) {
    $script:TargetWindowPid = $ProcessId
    $script:FoundWindow = [IntPtr]::Zero
    $callback = [M3Native+EnumWindowsProc]{
        param($hWnd, $lParam)
        $windowPid = [uint32]0
        [void][M3Native]::GetWindowThreadProcessId($hWnd, [ref]$windowPid)
        if ($windowPid -eq $script:TargetWindowPid -and [M3Native]::IsWindowVisible($hWnd)) {
            $script:FoundWindow = $hWnd
            return $false
        }
        return $true
    }
    [void][M3Native]::EnumWindows($callback, [IntPtr]::Zero)
    return $script:FoundWindow
}

function Focus-M3Window($Process) {
    if ($null -eq $Process) { return }
    $handle = Get-MainWindowHandle $Process.Id
    if ($handle -ne [IntPtr]::Zero) {
        [void][M3Native]::ShowWindow($handle, 9)
        [void][M3Native]::SetForegroundWindow($handle)
    }
}

function Start-M3App([string]$ClockValue, [int]$Port, [string]$DataPath, [string]$ClockPath) {
    Set-M3Clock $ClockPath $ClockValue
    $env:WORKMANAGER_TEST_PORTABLE_ROOT = $DataPath
    $env:WORKMANAGER_TEST_CLOCK_FILE = $ClockPath
    $env:WORKMANAGER_TEST_REMINDER_TICK_MS = '2000'
    $env:WORKMANAGER_TEST_RESUME_GAP_MS = '4000'
    $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--remote-debugging-port=$Port"
    $logBase = Join-Path (Split-Path $ClockPath -Parent) "app-$Port"
    $workingDir = Join-Path (Split-Path (Split-Path $DataPath -Parent) -Parent) 'app'
    try {
        $process = Start-Process -FilePath $Exe -WorkingDirectory $workingDir -PassThru `
            -RedirectStandardOutput "$logBase-out.log" `
            -RedirectStandardError "$logBase-err.log"
    } finally {
        Remove-Item Env:WORKMANAGER_TEST_PORTABLE_ROOT -ErrorAction SilentlyContinue
        Remove-Item Env:WORKMANAGER_TEST_CLOCK_FILE -ErrorAction SilentlyContinue
        Remove-Item Env:WORKMANAGER_TEST_REMINDER_TICK_MS -ErrorAction SilentlyContinue
        Remove-Item Env:WORKMANAGER_TEST_RESUME_GAP_MS -ErrorAction SilentlyContinue
        Remove-Item Env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS -ErrorAction SilentlyContinue
    }
    $script:StartedApps.Add($process)
    $script:AppDataRoots[$process.Id] = $DataPath
    $script:CurrentApp = $process
    $script:CurrentErrLog = "$logBase-err.log"
    return $process
}

function Wait-Cdp([int]$Port, [int]$TimeoutSeconds = 60) {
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

function Invoke-NodeStage([string]$Stage, [int]$Port, [string]$Evidence, [string]$Clock, [string]$DataPath, [string]$DatabasePath, [switch]$NoFocus) {
    $node = (Get-Command node).Source
    $inspector = Join-Path $PSScriptRoot 'inspect-m3-ui.mjs'
    $arguments = @(
        $inspector, '--port', "$Port", '--stage', $Stage, '--evidence', $Evidence,
        '--clock', $Clock, '--data-root', $DataPath, '--database', $DatabasePath
    )
    if (-not $NoFocus) {
        Focus-M3Window $script:CurrentApp
        Start-Sleep -Milliseconds 300
    }
    & $node @arguments | Out-Host
    return [int]$LASTEXITCODE
}

function Invoke-Probe([string]$DatabasePath, [string]$Stage) {
    $python = (Get-Command python).Source
    $probeScript = Join-Path $PSScriptRoot 'probe-m3-db.py'
    $output = & $python $probeScript --database $DatabasePath --stage $Stage 2>&1
    $line = $output | Where-Object { $_ -like 'PROBE_M3_OK=*' } | Select-Object -First 1
    if (-not $line) {
        Add-Check "DB 探针可读取（$Stage）" $false (($output | Out-String).Trim())
        return $null
    }
    return ($line.Substring('PROBE_M3_OK='.Length) | ConvertFrom-Json)
}

function Stop-M3App($Process) {
    if ($null -eq $Process) { return }
    $dataPath = $script:AppDataRoots[$Process.Id]
    try {
        if (-not $Process.HasExited) {
            Stop-Process -Id $Process.Id -Force -ErrorAction SilentlyContinue
            [void]$Process.WaitForExit(10000)
        }
    } catch {
        # 已退出。
    } finally {
        # 只清理使用本轮隔离 WebView2 数据目录的残留子进程，避免下一个实例被 profile 锁阻塞。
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
        [void]$script:StartedApps.Remove($Process)
        if ($script:CurrentApp -eq $Process) { $script:CurrentApp = $null }
    }
}

function Start-RoundApp([string]$ClockValue, [string]$DataPath, [string]$DatabasePath) {
    $port = Get-FreePort
    $root = Split-Path (Split-Path $DataPath -Parent) -Parent
    $clockPath = Join-Path $root 'clock.txt'
    $cachePath = Join-Path $DataPath 'cache\webview2'
    $lastError = '未启动'
    for ($attempt = 1; $attempt -le 3; $attempt++) {
        Start-Sleep -Seconds 3
        $process = Start-M3App $ClockValue $port $DataPath $clockPath
        if (-not (Wait-Cdp $port 60)) {
            Stop-M3App $process
            $lastError = 'CDP 不可用'
            $port = Get-FreePort
            continue
        }
        try {
            Assert-M3InstanceIdentity $port $process.Id $DataPath $DatabasePath
            return [pscustomobject]@{ Process = $process; Port = $port }
        } catch {
            $lastError = $_.Exception.Message
            Stop-M3App $process
            if ($lastError -like '*身份不匹配*') { throw $lastError }
            # 页面首帧未就绪：停掉本轮实例后重置其 WebView2 缓存再试一次。
            if (Test-Path -LiteralPath $cachePath) {
                Remove-Item -LiteralPath $cachePath -Recurse -Force -ErrorAction SilentlyContinue
            }
            $port = Get-FreePort
        }
    }
    throw ('启动本轮 Debug 实例失败：' + $lastError)
}

function Assert-DebugChannelClean {
    $existingRun = Get-M3RunValue $script:M3DebugRunValue
    $existingMarker = Get-M3RunValue $script:M3DebugRunMarker
    Add-Check 'Debug 开机启动值前置隔离' ($null -eq $existingRun -and $null -eq $existingMarker) (
        'run=' + [string]$existingRun + ' marker=' + [string]$existingMarker
    )
    if ($null -ne $existingRun -or $null -ne $existingMarker) {
        throw '检测到其他 Debug 实例的开机启动配置，拒绝覆盖；请先手动确认并清理。'
    }
    $shortcutExists = Test-Path -LiteralPath $ToastShortcut
    Add-Check 'Debug Toast 快捷方式前置隔离' (-not $shortcutExists) $ToastShortcut
    if ($shortcutExists) {
        throw '检测到其他 Debug 实例的 Toast 快捷方式，拒绝替换；请先手动确认并清理。'
    }
    # 前置确认 Debug 路径上没有其他实例的文件；此后该路径上的文件都视为本轮创建。
    $script:DebugShortcutCreated = $true
}

function Send-PowerResume($Process, [string]$Label) {
    $window = [IntPtr]::Zero
    $deadline = (Get-Date).AddSeconds(10)
    while ((Get-Date) -lt $deadline) {
        $window = [M3Native]::FindWindowW('WorkManagerPowerMonitor', [NullString]::Value)
        if ($window -ne [IntPtr]::Zero) { break }
        Start-Sleep -Milliseconds 200
    }
    if ($window -eq [IntPtr]::Zero) {
        Add-Check ($Label + '恢复信号窗口存在') $false 'FindWindowW 未找到 WorkManagerPowerMonitor'
        return $false
    }
    $windowPid = [uint32]0
    [void][M3Native]::GetWindowThreadProcessId($window, [ref]$windowPid)
    if ($windowPid -ne $Process.Id) {
        Add-Check ($Label + '恢复信号窗口属于本轮进程') $false ('windowPid=' + [string]$windowPid + ' expected=' + [string]$Process.Id)
        return $false
    }
    # 一次 Windows 恢复通常会连续发送 SUSPEND 与 AUTOMATIC，验证只补发一次。
    [void][M3Native]::PostMessageW($window, 0x0218, [System.UIntPtr]::new([uint64]0x0007), [IntPtr]::Zero)
    Start-Sleep -Milliseconds 50
    [void][M3Native]::PostMessageW($window, 0x0218, [System.UIntPtr]::new([uint64]0x0012), [IntPtr]::Zero)
    return $true
}

function Count-NotifyLines([string]$Path, [string]$Reason) {
    if (-not (Test-Path -LiteralPath $Path)) { return 0 }
    return @(Select-String -LiteralPath $Path -Pattern ('notify reason=[^ ]+ mode=' + $Reason) -ErrorAction SilentlyContinue).Count
}

function Invoke-M3Cleanup {
    if ($script:CleanupDone) { return }
    $script:CleanupDone = $true
    $apps = @($script:StartedApps.ToArray())
    foreach ($appProcess in $apps) {
        Stop-M3App $appProcess
    }
    $script:StartedApps.Clear()
    $script:AppDataRoots.Clear()
    $script:CurrentApp = $null
    try {
        $cleared = Clear-M3OwnedAutostart $Database { param($db, $stage) Invoke-Probe $db $stage }
        if ($cleared) { Write-Host 'CLEANUP_AUTOSTART=removed-owned' }
    } catch {
        Write-Host ('CLEANUP_AUTOSTART_ERROR=' + $_.Exception.Message)
    }
    if ($script:DebugShortcutCreated -and (Test-Path -LiteralPath $ToastShortcut)) {
        Remove-Item -LiteralPath $ToastShortcut -Force -ErrorAction SilentlyContinue
    }
    if ($script:AutostartOwnedByRun) {
        # 前置检查已证明没有其他 Debug 实例的启动项；本轮创建/篡改的值直接恢复为空。
        Remove-ItemProperty -Path $script:M3RunKey -Name $script:M3DebugRunValue -ErrorAction SilentlyContinue
        Remove-ItemProperty -Path $script:M3RunKey -Name $script:M3DebugRunMarker -ErrorAction SilentlyContinue
    }
    if ($script:FormalRunCreated) {
        Remove-ItemProperty -Path $script:M3RunKey -Name $script:M3FormalRunValue -ErrorAction SilentlyContinue
    }
    if ($script:FormalShortcutCreated -and (Test-Path -LiteralPath $FormalShortcut)) {
        Remove-Item -LiteralPath $FormalShortcut -Force -ErrorAction SilentlyContinue
    }
}

$startedAt = Get-Date
Write-Host "M3_E2E_ROOT=$Root"
Write-Host "M3_E2E_EXE=$Exe"

try {
    # -----------------------------------------------------------------------
    # 0. 原生路径守卫先于任何目录/文件/进程操作。
    # -----------------------------------------------------------------------
    Assert-M3PathGuard -Kind 'test-root' -Arguments @{ Path = $TestRoot } -Label '测试根信任锚' | Out-Null
    Add-Check '原生路径守卫：测试根信任锚' $true $TestRoot
    Assert-M3PathGuard -Kind 'uat-root-target' -Arguments @{ Path = $Root } -Label '主用例根目录' | Out-Null
    Add-Check '原生路径守卫：主用例目录创建目标' $true $Root
    Assert-M3PathGuard -Kind 'uat-root-target' -Arguments @{ Path = $CutoffRoot } -Label '截止用例根目录' | Out-Null
    Assert-M3PathGuard -Kind 'uat-root-target' -Arguments @{ Path = $EmptyRoot } -Label '空复盘用例根目录' | Out-Null
    Assert-M3PathGuard -Kind 'uat-root-target' -Arguments @{ Path = $CalendarRoot } -Label '改日历用例根目录' | Out-Null
    Add-Check '原生路径守卫：附加用例目录创建目标' $true 'cutoff/empty/calendar'

    # 正式配置哨兵：测试结束后逐字恢复；Debug 操作不得修改这些值。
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
    Add-Check '正式配置哨兵已建立' ($null -ne $formalBaseline.runValue -and $formalBaseline.shortcutExists) (
        'run=' + [string]$formalBaseline.runValue + ' shortcut=' + $FormalShortcut
    )
    Assert-DebugChannelClean

    New-Item -ItemType Directory -Force -Path $AppDir, $DataRoot, $CutoffAppDir, $CutoffDataRoot, $EmptyAppDir, $EmptyDataRoot, $CalendarAppDir, $CalendarDataRoot | Out-Null
    Assert-M3PathGuard -Kind 'uat-root' -Arguments @{ Path = $Root } -Label '主用例根目录' | Out-Null
    Assert-M3PathGuard -Kind 'uat-root' -Arguments @{ Path = $CutoffRoot } -Label '截止用例根目录' | Out-Null
    Assert-M3PathGuard -Kind 'uat-root' -Arguments @{ Path = $EmptyRoot } -Label '空复盘用例根目录' | Out-Null
    Assert-M3PathGuard -Kind 'uat-root' -Arguments @{ Path = $CalendarRoot } -Label '改日历用例根目录' | Out-Null
    Assert-M3PathGuard -Kind 'database-target' -Arguments @{ Path = $Database } -Label '主用例数据库目标' | Out-Null
    Assert-M3PathGuard -Kind 'database-target' -Arguments @{ Path = $CutoffDatabase } -Label '截止用例数据库目标' | Out-Null
    Assert-M3PathGuard -Kind 'database-target' -Arguments @{ Path = $EmptyDatabase } -Label '空复盘用例数据库目标' | Out-Null
    Assert-M3PathGuard -Kind 'database-target' -Arguments @{ Path = $CalendarDatabase } -Label '改日历用例数据库目标' | Out-Null
    Add-Check '原生路径守卫：目录身份与数据库创建目标' $true '四个隔离用例'

    foreach ($pair in @(
        @($Root, $EvidenceDir), @($CutoffRoot, $CutoffEvidence),
        @($EmptyRoot, $EmptyEvidence), @($CalendarRoot, $CalendarEvidence)
    )) {
        Assert-M3PathGuard -Kind 'evidence-dir-target' -Arguments @{ UatRoot = $pair[0]; Path = $pair[1] } -Label ('证据目录 ' + $pair[1]) | Out-Null
        New-Item -ItemType Directory -Force -Path $pair[1] | Out-Null
    }
    Add-Check '原生路径守卫：证据目录创建目标' $true '四个隔离证据目录'

    # -----------------------------------------------------------------------
    # 1. 主用例：首次启动建库、seed、09:00 链路。
    # -----------------------------------------------------------------------
    $init = Start-RoundApp '2026-12-07T08:00:00+08:00' $DataRoot $Database
    Add-Check '首次启动实例身份（Debug/数据库）' $true ''
    Start-Sleep -Seconds 2
    Stop-M3App $init.Process
    Add-Check '首次启动创建数据库' (Test-Path $Database -PathType Leaf) $Database
    Assert-M3PathGuard -Kind 'database' -Arguments @{ Path = $Database } -Label '主用例数据库' | Out-Null

    $python = (Get-Command python).Source
    $seedOutput = & $python (Join-Path $PSScriptRoot 'seed-m3.py') --database $Database 2>&1
    Add-Check '写入虚构计划种子' (($LASTEXITCODE -eq 0) -and (($seedOutput | Out-String) -match 'SEED_M3_OK')) (($seedOutput | Out-String).Trim())

    $initialProbe = Invoke-Probe $Database 'initial'
    if ($null -ne $initialProbe) {
        Add-Check '初始 schema 为 12' ($initialProbe.schemaVersion -eq 12) "$($initialProbe.schemaVersion)"
        Add-Check '初始 migration 含 0012' ($initialProbe.hasMigration0012 -eq $true) "$($initialProbe.migrationCount)"
        Add-Check '初始无复盘记录' ($initialProbe.reviews.Count -eq 0) "$($initialProbe.reviews.Count)"
        Add-Check '初始官方日历已导入' ($initialProbe.calendarCounts.official -gt 80) "$($initialProbe.calendarCounts.official)"
    }

    $first = Start-RoundApp '2026-12-07T09:00:00+08:00' $DataRoot $Database
    $firstExit = Invoke-NodeStage 'first' $first.Port $EvidenceDir $ClockFile $DataRoot $Database
    Add-Check '首轮 UI 检查（入口/提醒/到岗/5 分钟）' ($firstExit -eq 0) "exit=$firstExit"

    # 短睡眠：不经过 90 秒间隔，直接用 Windows 恢复消息触发一次补发。
    $first.Process.Refresh()
    $firstPid = $first.Process.Id
    $windowHandle = Get-MainWindowHandle $firstPid
    Add-Check '主窗口初始可见' ($windowHandle -ne [IntPtr]::Zero -and [M3Native]::IsWindowVisible($windowHandle)) "hwnd=$windowHandle"

    Set-M3Clock $ClockFile '2026-12-07T09:08:00+08:00'
    $resumeBefore = Count-NotifyLines $script:CurrentErrLog 'resume'
    $signalSent = Send-PowerResume $first.Process '短睡眠'
    Add-Check '短睡眠恢复信号已发送且属于本轮进程' $signalSent ''
    Start-Sleep -Seconds 4
    $resumeAfter = Count-NotifyLines $script:CurrentErrLog 'resume'
    Add-Check '短睡眠恢复只补发一次' (($resumeAfter - $resumeBefore) -eq 1) (
        'delta=' + [string]($resumeAfter - $resumeBefore)
    )
    $shortProbe = Invoke-Probe $Database 'short-resume'
    if ($null -ne $shortProbe) {
        Add-Check '短睡眠补发即使距上次不足 5 分钟仍发生' (
            $null -ne $shortProbe.reminder.lastSentAt -and $shortProbe.reminder.lastSentAt.StartsWith('2026-12-07T01:08')
        ) "$($shortProbe.reminder.lastSentAt)"
    }
    $shortExit = Invoke-NodeStage 'short-resume' $first.Port $EvidenceDir $ClockFile $DataRoot $Database
    Add-Check '短睡眠提醒横幅可见且可关闭' ($shortExit -eq 0) "exit=$shortExit"

    # 模拟睡眠：挂起进程 6 秒后恢复；调度器按恢复间隔兜底补发一次。
    $suspendResult = [M3Native]::NtSuspendProcess($first.Process.Handle)
    Start-Sleep -Seconds 6
    $resumeResult = [M3Native]::NtResumeProcess($first.Process.Handle)
    Add-Check '模拟睡眠挂起/恢复调用成功' (($suspendResult -eq 0) -and ($resumeResult -eq 0)) "suspend=$suspendResult resume=$resumeResult"
    Start-Sleep -Seconds 1
    $resumeExit = Invoke-NodeStage 'resume' $first.Port $EvidenceDir $ClockFile $DataRoot $Database
    Add-Check '睡眠恢复补发与两项逐项保存' ($resumeExit -eq 0) "exit=$resumeExit"

    Start-Sleep -Seconds 1
    $first.Process.Refresh()
    Add-Check '点击关闭后进程仍在运行' (-not $first.Process.HasExited) "pid=$firstPid"
    $hidden = $windowHandle -ne [IntPtr]::Zero -and -not [M3Native]::IsWindowVisible($windowHandle)
    Add-Check '点击关闭后主窗口隐藏' $hidden "hwnd=$windowHandle"

    Set-M3Clock $ClockFile '2026-12-07T09:14:00+08:00'
    Start-Sleep -Seconds 6
    $first.Process.Refresh()
    $visibleAfterReminder = $windowHandle -ne [IntPtr]::Zero -and [M3Native]::IsWindowVisible($windowHandle)
    Add-Check '后台提醒重新显示主窗口' $visibleAfterReminder ''
    if ($visibleAfterReminder) {
        $trayExit = Invoke-NodeStage 'tray-reminder' $first.Port $EvidenceDir $ClockFile $DataRoot $Database
        Add-Check '托盘提醒横幅可见且进度保留' ($trayExit -eq 0) "exit=$trayExit"
    }

    $resumeProbe = Invoke-Probe $Database 'after-resume'
    if ($null -ne $resumeProbe) {
        Add-Check '到岗记录恰有一条' ($resumeProbe.attendance.Count -eq 1) "$($resumeProbe.attendance.Count)"
        Add-Check '计划上班时间与实际到岗分别保存' (
            $resumeProbe.attendance.Count -eq 1 -and
            $null -ne $resumeProbe.attendance[0].plannedStartAt -and
            $null -ne $resumeProbe.attendance[0].actualArrivalAt
        ) ($resumeProbe.attendance | ConvertTo-Json -Compress)
        Add-Check '复盘处于进行中' ($resumeProbe.reviews[0].status -eq 'in_progress') "$($resumeProbe.reviews[0].status)"
        Add-Check '两项结果已逐项保存' (
            $resumeProbe.reviewItems.Count -eq 3 -and
            ($resumeProbe.reviewItems.result -contains 'progressed') -and
            ($resumeProbe.reviewItems.result -contains 'completed')
        ) ($resumeProbe.reviewItems | ConvertTo-Json -Compress)
        Add-Check '补录条目存在且归属实际日期' (
            @($resumeProbe.reviewItems | Where-Object { $_.source -eq 'unplanned' }).Count -eq 1
        ) ($resumeProbe.reviewItems | ConvertTo-Json -Compress)
        Add-Check '补录进度记录写入实际工作日' (
            (@($resumeProbe.logs).Count -ge 1) -and
            (@($resumeProbe.logs | Where-Object { $_.workDate -eq '2026-12-04' }).Count -ge 1)
        ) ($resumeProbe.logs | ConvertTo-Json -Compress)
        Add-Check '已完成项生命周期为 completed' ($resumeProbe.workItems.itemBStatus -eq 'completed') "$($resumeProbe.workItems.itemBStatus)"
        Add-Check '有推进项生命周期为 in_progress' ($resumeProbe.workItems.itemAStatus -eq 'in_progress') "$($resumeProbe.workItems.itemAStatus)"
        Add-Check '提醒状态已持久化' ($null -ne $resumeProbe.reminder.lastSentAt) "$($resumeProbe.reminder.lastSentAt)"
    }
    Stop-M3App $first.Process
    Write-Host 'FLOW_NOTE=重启编排使用强制结束，不计为“明确退出”验证'

    # -----------------------------------------------------------------------
    # 2. 09:15 重启：启动补发、断点续接、完成复盘、设置页。
    # -----------------------------------------------------------------------
    $second = Start-RoundApp '2026-12-07T09:15:00+08:00' $DataRoot $Database
    $restartExit = Invoke-NodeStage 'restart' $second.Port $EvidenceDir $ClockFile $DataRoot $Database
    Add-Check '重启续接、完成复盘与设置页 UI' ($restartExit -eq 0) "exit=$restartExit"
    if (Test-Path -LiteralPath $ToastShortcut) { $script:DebugShortcutCreated = $true }

    $completedProbe = Invoke-Probe $Database 'completed'
    $installId = $null
    if ($null -ne $completedProbe) {
        $installId = [string]$completedProbe.settings.installation_id
        Add-Check '安装标识已生成' (-not [string]::IsNullOrWhiteSpace($installId)) $installId
        Add-Check '复盘已完成且非无工作' (
            $completedProbe.reviews[0].status -eq 'completed' -and
            $completedProbe.reviews[0].noWorkConfirmed -eq $false
        ) ($completedProbe.reviews | ConvertTo-Json -Compress)
        Add-Check '完成后待复盘数量为 0' ($completedProbe.reviews.Count -eq 1) "$($completedProbe.reviews.Count)"
        Add-Check '状态历史包含 progressed 与 completed' (
            ($completedProbe.history.eventType -contains 'progressed') -and
            ($completedProbe.history.eventType -contains 'completed')
        ) ($completedProbe.history.eventType -join ',')
        Add-Check '上班时间持久化为 09:00' ($completedProbe.settings.work_start_time -eq '09:00') "$($completedProbe.settings.work_start_time)"
        Add-Check 'Toast 已授权开启' ($completedProbe.settings.windows_toast_enabled -eq $true) "$($completedProbe.settings.windows_toast_enabled)"
        Add-Check '工作日历手动覆盖存在' ($completedProbe.calendarCounts.manual -eq 1) "$($completedProbe.calendarCounts.manual)"
    }

    $debugRunValue = Get-M3RunValue $script:M3DebugRunValue
    $debugMarker = Get-M3RunValue $script:M3DebugRunMarker
    $expectedRun = '"' + $Exe + '"'
    Add-Check 'Debug 开机启动注册项指向当前 EXE' ($debugRunValue -eq $expectedRun) "$debugRunValue"
    Add-Check 'Debug 开机启动标记属于本安装' ($debugMarker -eq $installId) "$debugMarker"
    if ($debugRunValue -eq $expectedRun -and $debugMarker -eq $installId) {
        $script:AutostartOwnedByRun = $true
    }
    if (Test-Path -LiteralPath $ToastShortcut) { $script:DebugShortcutCreated = $true }
    Add-Check 'Debug Toast 快捷方式存在' (Test-Path -LiteralPath $ToastShortcut -PathType Leaf) $ToastShortcut

    $formalDuring = Get-M3FormalConfigSnapshot
    foreach ($check in (Compare-M3FormalConfig $formalBaseline $formalDuring)) {
        Add-Check $check.name $check.pass $check.detail
    }

    $second.Process.Refresh()
    Add-Check '设置检查后重启实例仍在运行' (-not $second.Process.HasExited) "pid=$($second.Process.Id)"
    Stop-M3App $second.Process

    # 便携目录移动：篡改本安装已授权的启动项路径，下一次启动应自动修复。
    Set-ItemProperty -Path $script:M3RunKey -Name $script:M3DebugRunValue -Value '"C:\fake\WorkManager.exe"'
    $cleanup = Start-RoundApp '2026-12-07T09:30:00+08:00' $DataRoot $Database
    Start-Sleep -Milliseconds 800
    $repairedRunValue = Get-M3RunValue $script:M3DebugRunValue
    Add-Check '启动修复便携移动后的开机启动路径' ($repairedRunValue -eq $expectedRun) "$repairedRunValue"

    # 非本安装授权：标记不匹配时不得改写路径。
    Set-ItemProperty -Path $script:M3RunKey -Name $script:M3DebugRunMarker -Value '00000000-0000-4000-8000-000000000000'
    Set-ItemProperty -Path $script:M3RunKey -Name $script:M3DebugRunValue -Value '"C:\fake\OtherInstance.exe"'
    Stop-M3App $cleanup.Process
    $cleanup2 = Start-RoundApp '2026-12-07T09:31:00+08:00' $DataRoot $Database
    Start-Sleep -Milliseconds 800
    $untouchedRunValue = Get-M3RunValue $script:M3DebugRunValue
    Add-Check '非本安装授权的启动项路径不被改写' ($untouchedRunValue -eq '"C:\fake\OtherInstance.exe"') "$untouchedRunValue"
    Set-ItemProperty -Path $script:M3RunKey -Name $script:M3DebugRunValue -Value $expectedRun
    Set-ItemProperty -Path $script:M3RunKey -Name $script:M3DebugRunMarker -Value $installId

    $cleanupExit = Invoke-NodeStage 'settings-cleanup' $cleanup2.Port $EvidenceDir $ClockFile $DataRoot $Database
    Add-Check '关闭 Toast/开机启动并恢复日历默认' ($cleanupExit -eq 0) "exit=$cleanupExit"
    Add-Check 'Debug Toast 快捷方式已清理' (-not (Test-Path -LiteralPath $ToastShortcut)) $ToastShortcut
    $runValueAfter = Get-M3RunValue $script:M3DebugRunValue
    $markerAfter = Get-M3RunValue $script:M3DebugRunMarker
    Add-Check 'Debug 开机启动注册项已清理' ($null -eq $runValueAfter -and $null -eq $markerAfter) (
        'run=' + [string]$runValueAfter + ' marker=' + [string]$markerAfter
    )

    $cleanupProbe = Invoke-Probe $Database 'cleanup'
    if ($null -ne $cleanupProbe) {
        Add-Check 'Toast 设置已关闭' ($cleanupProbe.settings.windows_toast_enabled -eq $false) "$($cleanupProbe.settings.windows_toast_enabled)"
        Add-Check '手动日历覆盖已清除' ($cleanupProbe.calendarCounts.manual -eq 0) "$($cleanupProbe.calendarCounts.manual)"
    }
    Stop-M3App $cleanup2.Process

    # -----------------------------------------------------------------------
    # 3. 18:29/18:31 截止。
    # -----------------------------------------------------------------------
    $cutoffInit = Start-RoundApp '2026-12-07T18:00:00+08:00' $CutoffDataRoot $CutoffDatabase
    Start-Sleep -Seconds 2
    Stop-M3App $cutoffInit.Process
    $cutoffSeed = & $python (Join-Path $PSScriptRoot 'seed-m3.py') --database $CutoffDatabase 2>&1
    Add-Check '18:30 用例写入种子' (($LASTEXITCODE -eq 0) -and (($cutoffSeed | Out-String) -match 'SEED_M3_OK')) ''

    $cutoff = Start-RoundApp '2026-12-07T18:29:00+08:00' $CutoffDataRoot $CutoffDatabase
    $cutoffExit = Invoke-NodeStage 'cutoff' $cutoff.Port $CutoffEvidence $CutoffClock $CutoffDataRoot $CutoffDatabase
    Add-Check '18:29 提醒与 18:30 截止' ($cutoffExit -eq 0) "exit=$cutoffExit"
    Start-Sleep -Seconds 2
    $cutoffProbe = Invoke-Probe $CutoffDatabase 'cutoff'
    if ($null -ne $cutoffProbe) {
        Add-Check '18:30 后未再次提醒（lastSent 停在 18:29）' (
            $null -ne $cutoffProbe.reminder.lastSentAt -and
            $cutoffProbe.reminder.lastSentAt.StartsWith('2026-12-07T10:29')
        ) "$($cutoffProbe.reminder.lastSentAt)"
        Add-Check '昨天没有工作完成复盘' (
            $cutoffProbe.reviews[0].status -eq 'completed' -and
            $cutoffProbe.reviews[0].noWorkConfirmed -eq $true
        ) ($cutoffProbe.reviews | ConvertTo-Json -Compress)
        Add-Check '无工作不改变事项生命周期' (
            $cutoffProbe.workItems.itemAStatus -eq 'not_started' -and
            $cutoffProbe.workItems.itemBStatus -eq 'not_started'
        ) ($cutoffProbe.workItems | ConvertTo-Json -Compress)
        Add-Check '无工作不写进度记录' (@($cutoffProbe.logs).Count -eq 0) "$(@($cutoffProbe.logs).Count)"
    }
    Stop-M3App $cutoff.Process

    # -----------------------------------------------------------------------
    # 4. 无计划日手动空复盘 + 重启不重复创建。
    # -----------------------------------------------------------------------
    $empty = Start-RoundApp '2026-12-07T09:00:00+08:00' $EmptyDataRoot $EmptyDatabase
    $emptyExit = Invoke-NodeStage 'empty-review' $empty.Port $EmptyEvidence $EmptyClock $EmptyDataRoot $EmptyDatabase
    Add-Check '无计划日可从总览开始空复盘并确认无工作' ($emptyExit -eq 0) "exit=$emptyExit"
    $emptyProbe = Invoke-Probe $EmptyDatabase 'empty-review'
    if ($null -ne $emptyProbe) {
        Add-Check '空复盘完成且无重复记录' (
            $emptyProbe.reviews.Count -eq 1 -and
            $emptyProbe.reviews[0].status -eq 'completed' -and
            $emptyProbe.reviews[0].noWorkConfirmed -eq $true
        ) ($emptyProbe.reviews | ConvertTo-Json -Compress)
        Add-Check '空复盘不写进度记录' (@($emptyProbe.logs).Count -eq 0) "$(@($emptyProbe.logs).Count)"
    }
    Stop-M3App $empty.Process

    $emptyRestart = Start-RoundApp '2026-12-07T09:30:00+08:00' $EmptyDataRoot $EmptyDatabase
    $emptyRestartExit = Invoke-NodeStage 'empty-review-restart' $emptyRestart.Port $EmptyEvidence $EmptyClock $EmptyDataRoot $EmptyDatabase
    Add-Check '重启后已完成日期不重复创建空复盘' ($emptyRestartExit -eq 0) "exit=$emptyRestartExit"
    Stop-M3App $emptyRestart.Process

    # -----------------------------------------------------------------------
    # 5. 改日历后断点续接。
    # -----------------------------------------------------------------------
    $calendarInit = Start-RoundApp '2026-12-07T08:00:00+08:00' $CalendarDataRoot $CalendarDatabase
    Start-Sleep -Seconds 2
    Stop-M3App $calendarInit.Process
    $calendarSeed = & $python (Join-Path $PSScriptRoot 'seed-m3.py') --database $CalendarDatabase 2>&1
    Add-Check '改日历用例写入种子' (($LASTEXITCODE -eq 0) -and (($calendarSeed | Out-String) -match 'SEED_M3_OK')) ''

    $calendar = Start-RoundApp '2026-12-07T09:00:00+08:00' $CalendarDataRoot $CalendarDatabase
    $calendarExit = Invoke-NodeStage 'calendar-partial' $calendar.Port $CalendarEvidence $CalendarClock $CalendarDataRoot $CalendarDatabase
    Add-Check '保存一项后把日期改为休息日' ($calendarExit -eq 0) "exit=$calendarExit"
    Stop-M3App $calendar.Process

    $calendarRestart = Start-RoundApp '2026-12-07T09:10:00+08:00' $CalendarDataRoot $CalendarDatabase
    $calendarResumeExit = Invoke-NodeStage 'calendar-resume' $calendarRestart.Port $CalendarEvidence $CalendarClock $CalendarDataRoot $CalendarDatabase
    Add-Check '改日历后重启仍能续接并完成原复盘' ($calendarResumeExit -eq 0) "exit=$calendarResumeExit"
    $calendarProbe = Invoke-Probe $CalendarDatabase 'calendar-resume'
    if ($null -ne $calendarProbe) {
        Add-Check '改日历后原复盘确认结果保留' (
            $calendarProbe.reviews.Count -eq 1 -and
            $calendarProbe.reviews[0].status -eq 'completed' -and
            (@($calendarProbe.reviewItems | Where-Object { $_.result -eq 'progressed' }).Count -eq 1) -and
            (@($calendarProbe.reviewItems | Where-Object { $_.result -eq 'completed' }).Count -eq 1)
        ) ($calendarProbe.reviewItems | ConvertTo-Json -Compress)
    }
    Stop-M3App $calendarRestart.Process

    # -----------------------------------------------------------------------
    # 6. 正式配置最终核对与汇总。
    # -----------------------------------------------------------------------
    $formalAfter = Get-M3FormalConfigSnapshot
    foreach ($check in (Compare-M3FormalConfig $formalBaseline $formalAfter)) {
        Add-Check ('最终：' + $check.name) $check.pass $check.detail
    }
} catch {
    Add-Check '编排未抛出异常' $false $_.Exception.Message
} finally {
    Invoke-M3Cleanup
}

$passed = ($script:Checks | Where-Object { $_.pass }).Count
$total = $script:Checks.Count
$summary = [pscustomobject]@{
    root = $Root
    exe = $Exe
    startedAt = $startedAt.ToString('o')
    finishedAt = (Get-Date).ToString('o')
    passed = $passed
    total = $total
    failed = $total - $passed
    checks = $script:Checks
}
$summaryPath = Join-Path $EvidenceDir 'm3-e2e-summary.json'
if (Test-Path -LiteralPath $EvidenceDir -PathType Container) {
    $summary | ConvertTo-Json -Depth 5 | Set-Content -Path $summaryPath -Encoding utf8
    Write-Host "M3_E2E_SUMMARY=$summaryPath passed=$passed total=$total"
}
else {
    Write-Host "M3_E2E_SUMMARY=not-written (evidence dir absent after fail-closed) passed=$passed total=$total"
}
if ($passed -ne $total) {
    exit 1
}
exit 0
