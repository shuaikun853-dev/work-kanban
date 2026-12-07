# M3 阶段联测编排脚本（Windows / PowerShell 7）
#
# 覆盖：
# 1. 首次启动创建 schema 12，写入虚构计划后重启；
# 2. 总览复盘入口、到岗、启动补发、5 分钟节奏、通用提醒文案；
# 3. 模拟睡眠恢复（挂起/恢复进程）补发一次提醒；
# 4. 逐项复盘两项、关闭窗口隐藏到托盘、后台提醒重新显示窗口；
# 5. 重启后断点续接并完成复盘、提醒停止；
# 6. 设置页：Toast 默认关闭与授权披露/启停/快捷方式、开机启动注册项、工作日历手动覆盖；
# 7. 18:29 提醒、18:30 后停止。
#
# 只使用 D:\WorkManager-test-data 下的隔离 Debug 数据；不写正式目录。
# 用法：pwsh -File scripts/verify/verify-m3-ui.ps1 [-Exe <path>] [-Root <dir>]

param(
    [string]$Exe = '',
    [string]$Root = ''
)

$ErrorActionPreference = 'Stop'
$TestRoot = 'D:\WorkManager-test-data'
$script:RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
if ($Exe -eq '') {
    $Exe = Join-Path $script:RepoRoot 'target\debug\workmanager.exe'
}
$Exe = (Resolve-Path $Exe).Path
if ($Root -eq '') {
    $stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
    $Root = Join-Path $TestRoot "m3-e2e-$stamp"
}
$Root = [System.IO.Path]::GetFullPath($Root)
$TestRootFull = [System.IO.Path]::GetFullPath($TestRoot)
if (-not $Root.StartsWith($TestRootFull + [System.IO.Path]::DirectorySeparatorChar)) {
    throw "测试根目录必须在 $TestRootFull 下：$Root"
}
if (-not (Test-Path $Exe -PathType Leaf)) {
    throw "找不到 Debug EXE：$Exe"
}

$AppDir = Join-Path $Root 'app'
$DataRoot = Join-Path $AppDir 'data'
$EvidenceDir = Join-Path $Root 'evidence'
$ClockFile = Join-Path $Root 'clock.txt'
$Database = Join-Path $DataRoot 'database\work.db'
$CutoffRoot = Join-Path $Root 'cutoff'
$CutoffDataRoot = Join-Path $CutoffRoot 'app\data'
$CutoffClock = Join-Path $CutoffRoot 'clock.txt'
$CutoffDatabase = Join-Path $CutoffDataRoot 'database\work.db'
$CutoffEvidence = Join-Path $CutoffRoot 'evidence'
$ToastShortcut = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs\WorkManager.lnk'

New-Item -ItemType Directory -Force -Path $AppDir, $DataRoot, $EvidenceDir | Out-Null
New-Item -ItemType Directory -Force -Path $CutoffDataRoot, $CutoffEvidence | Out-Null

$script:Checks = New-Object System.Collections.Generic.List[object]
$script:StartedApps = New-Object System.Collections.Generic.List[object]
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

function Assert-UnderRoot([string]$Path) {
    $full = [System.IO.Path]::GetFullPath($Path)
    if (-not $full.StartsWith($TestRootFull + [System.IO.Path]::DirectorySeparatorChar)) {
        throw "路径不在测试根目录下：$full"
    }
    return $full
}

Add-Type -TypeDefinition @"
using System;
using System.Text;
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
    [System.IO.File]::WriteAllText($ClockPath, $ClockValue, [System.Text.UTF8Encoding]::new($false))
    $env:WORKMANAGER_TEST_PORTABLE_ROOT = $DataPath
    $env:WORKMANAGER_TEST_CLOCK_FILE = $ClockPath
    $env:WORKMANAGER_TEST_REMINDER_TICK_MS = '2000'
    $env:WORKMANAGER_TEST_RESUME_GAP_MS = '4000'
    $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--remote-debugging-port=$Port"
    $logBase = Join-Path (Split-Path $ClockPath -Parent) "app-$Port"
    try {
        $process = Start-Process -FilePath $Exe -WorkingDirectory $AppDir -PassThru `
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
    $script:CurrentApp = $process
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

function Invoke-NodeStage([string]$Stage, [int]$Port, [string]$Evidence, [string]$Clock) {
    $node = (Get-Command node).Source
    $inspector = Join-Path $script:RepoRoot 'scripts\verify\inspect-m3-ui.mjs'
    $arguments = @($inspector, '--port', "$Port", '--stage', $Stage, '--evidence', $Evidence, '--clock', $Clock)
    Focus-M3Window $script:CurrentApp
    Start-Sleep -Milliseconds 300
    & $node @arguments | Out-Host
    return [int]$LASTEXITCODE
}

function Invoke-Probe([string]$DatabasePath, [string]$Stage) {
    $python = (Get-Command python).Source
    $probeScript = Join-Path $script:RepoRoot 'scripts\verify\probe-m3-db.py'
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
    try {
        if (-not $Process.HasExited) {
            Stop-Process -Id $Process.Id -Force -ErrorAction SilentlyContinue
            [void]$Process.WaitForExit(10000)
        }
    } catch {
        # 已退出。
    } finally {
        [void]$script:StartedApps.Remove($Process)
        if ($script:CurrentApp -eq $Process) { $script:CurrentApp = $null }
    }
}

$startedAt = Get-Date
Write-Host "M3_E2E_ROOT=$Root"
Write-Host "M3_E2E_EXE=$Exe"

# 清理同一 Debug EXE 的历史残留进程；不触碰正式目录或其他程序。
Get-Process -Name 'workmanager' -ErrorAction SilentlyContinue |
    Where-Object { $_.Path -eq $Exe } |
    ForEach-Object { Stop-Process -Id $_.Id -Force -ErrorAction SilentlyContinue }
Start-Sleep -Milliseconds 500

trap {
    foreach ($process in @($script:StartedApps)) {
        Stop-M3App $process
    }
    throw
}

# ---------------------------------------------------------------------------
# 1. 首次启动创建数据库，随后写入虚构计划。
# ---------------------------------------------------------------------------
$portInit = Get-FreePort
$initProcess = Start-M3App '2026-12-07T08:00:00+08:00' $portInit $DataRoot $ClockFile
$initReady = Wait-Cdp $portInit 60
Add-Check '首次启动 CDP 可用' $initReady ''
if (-not $initReady) {
    Stop-M3App $initProcess
    throw '首次启动失败，无法继续 M3 阶段联测'
}
Start-Sleep -Seconds 2
Stop-M3App $initProcess
Add-Check '首次启动创建数据库' (Test-Path $Database -PathType Leaf) $Database

$python = (Get-Command python).Source
$seedOutput = & $python (Join-Path $script:RepoRoot 'scripts\verify\seed-m3.py') --database $Database 2>&1
Add-Check '写入虚构计划种子' (($LASTEXITCODE -eq 0) -and (($seedOutput | Out-String) -match 'SEED_M3_OK')) (($seedOutput | Out-String).Trim())

$initialProbe = Invoke-Probe $Database 'initial'
if ($null -ne $initialProbe) {
    Add-Check '初始 schema 为 12' ($initialProbe.schemaVersion -eq 12) "$($initialProbe.schemaVersion)"
    Add-Check '初始 migration 含 0012' ($initialProbe.hasMigration0012 -eq $true) "$($initialProbe.migrationCount)"
    Add-Check '初始无复盘记录' ($initialProbe.reviews.Count -eq 0) "$($initialProbe.reviews.Count)"
    Add-Check '初始官方日历已导入' ($initialProbe.calendarCounts.official -gt 80) "$($initialProbe.calendarCounts.official)"
}

# ---------------------------------------------------------------------------
# 2. 09:00 启动：启动补发、到岗、5 分钟节奏。
# ---------------------------------------------------------------------------
$portFirst = Get-FreePort
$firstProcess = Start-M3App '2026-12-07T09:00:00+08:00' $portFirst $DataRoot $ClockFile
if (-not (Wait-Cdp $portFirst 60)) {
    Stop-M3App $firstProcess
    throw '首轮 CDP 不可用'
}
$firstExit = Invoke-NodeStage 'first' $portFirst $EvidenceDir $ClockFile
Add-Check '首轮 UI 检查（入口/提醒/到岗/5 分钟）' ($firstExit -eq 0) "exit=$firstExit"

# 模拟睡眠：挂起进程 6 秒后恢复；调度器应按 Resume 模式补发一次。
$firstProcess.Refresh()
$firstPid = $firstProcess.Id
$windowHandle = Get-MainWindowHandle $firstPid
if ($windowHandle -eq [IntPtr]::Zero) {
    $firstProcess.Refresh()
    $windowHandle = $firstProcess.MainWindowHandle
}
Add-Check '主窗口初始可见' ($windowHandle -ne [IntPtr]::Zero -and [M3Native]::IsWindowVisible($windowHandle)) "hwnd=$windowHandle"

# 模拟睡眠：挂起进程 6 秒后恢复；调度器应按 Resume 模式补发一次。
$suspendResult = [M3Native]::NtSuspendProcess($firstProcess.Handle)
Start-Sleep -Seconds 6
$resumeResult = [M3Native]::NtResumeProcess($firstProcess.Handle)
Add-Check '模拟睡眠挂起/恢复调用成功' (($suspendResult -eq 0) -and ($resumeResult -eq 0)) "suspend=$suspendResult resume=$resumeResult"
Start-Sleep -Seconds 1
$resumeExit = Invoke-NodeStage 'resume' $portFirst $EvidenceDir $ClockFile
Add-Check '睡眠恢复补发与两项逐项保存' ($resumeExit -eq 0) "exit=$resumeExit"

Start-Sleep -Seconds 1
$firstProcess.Refresh()
Add-Check '点击关闭后进程仍在运行' (-not $firstProcess.HasExited) "pid=$firstPid"
$hidden = $windowHandle -ne [IntPtr]::Zero -and -not [M3Native]::IsWindowVisible($windowHandle)
Add-Check '点击关闭后主窗口隐藏' $hidden "hwnd=$windowHandle"

[System.IO.File]::WriteAllText($ClockFile, '2026-12-07T09:12:00+08:00', [System.Text.UTF8Encoding]::new($false))
Start-Sleep -Seconds 6
$firstProcess.Refresh()
$visibleAfterReminder = $windowHandle -ne [IntPtr]::Zero -and [M3Native]::IsWindowVisible($windowHandle)
Add-Check '后台提醒重新显示主窗口' $visibleAfterReminder ''
if ($visibleAfterReminder) {
    $trayExit = Invoke-NodeStage 'tray-reminder' $portFirst $EvidenceDir $ClockFile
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
Stop-M3App $firstProcess

# ---------------------------------------------------------------------------
# 3. 09:15 重启：启动补发、断点续接、完成复盘、设置页。
# ---------------------------------------------------------------------------
$portSecond = Get-FreePort
$secondProcess = Start-M3App '2026-12-07T09:15:00+08:00' $portSecond $DataRoot $ClockFile
if (-not (Wait-Cdp $portSecond 60)) {
    Stop-M3App $secondProcess
    throw '重启后 CDP 不可用'
}
$restartExit = Invoke-NodeStage 'restart' $portSecond $EvidenceDir $ClockFile
Add-Check '重启续接、完成复盘与设置页 UI' ($restartExit -eq 0) "exit=$restartExit"

$completedProbe = Invoke-Probe $Database 'completed'
if ($null -ne $completedProbe) {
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

Add-Check 'Toast 快捷方式存在' (Test-Path $ToastShortcut -PathType Leaf) $ToastShortcut
$runKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$runValue = (Get-ItemProperty -Path $runKey -Name 'WorkManager' -ErrorAction SilentlyContinue).WorkManager
$expectedRun = '"' + $Exe + '"'
Add-Check '开机启动注册项指向当前 EXE' ($runValue -eq $expectedRun) "$runValue"

$secondProcess.Refresh()
Add-Check '设置检查后重启实例仍在运行' (-not $secondProcess.HasExited) "pid=$($secondProcess.Id)"
Stop-M3App $secondProcess
Start-Sleep -Milliseconds 500

# 模拟便携目录移动：篡改启动项路径，下一次启动应自动修复为当前 EXE。
Set-ItemProperty -Path $runKey -Name 'WorkManager' -Value '"C:\fake\WorkManager.exe"'

$portCleanup = Get-FreePort
$cleanupProcess = Start-M3App '2026-12-07T09:30:00+08:00' $portCleanup $DataRoot $ClockFile
if (-not (Wait-Cdp $portCleanup 60)) {
    Stop-M3App $cleanupProcess
    throw '清理轮 CDP 不可用'
}
Start-Sleep -Milliseconds 800
$repairedRunValue = (Get-ItemProperty -Path $runKey -Name 'WorkManager' -ErrorAction SilentlyContinue).WorkManager
Add-Check '启动修复便携移动后的开机启动路径' ($repairedRunValue -eq $expectedRun) "$repairedRunValue"
$cleanupExit = Invoke-NodeStage 'settings-cleanup' $portCleanup $EvidenceDir $ClockFile
Add-Check '关闭 Toast/开机启动并恢复日历默认' ($cleanupExit -eq 0) "exit=$cleanupExit"
Add-Check 'Toast 快捷方式已清理' (-not (Test-Path $ToastShortcut)) $ToastShortcut
$runValueAfter = (Get-ItemProperty -Path $runKey -Name 'WorkManager' -ErrorAction SilentlyContinue).WorkManager
Add-Check '开机启动注册项已清理' ($null -eq $runValueAfter) "$runValueAfter"

$cleanupProbe = Invoke-Probe $Database 'cleanup'
if ($null -ne $cleanupProbe) {
    Add-Check 'Toast 设置已关闭' ($cleanupProbe.settings.windows_toast_enabled -eq $false) "$($cleanupProbe.settings.windows_toast_enabled)"
    Add-Check '手动日历覆盖已清除' ($cleanupProbe.calendarCounts.manual -eq 0) "$($cleanupProbe.calendarCounts.manual)"
}
Stop-M3App $cleanupProcess

# ---------------------------------------------------------------------------
# 4. 18:29/18:31 提醒截止。
# ---------------------------------------------------------------------------
$portCutoff = Get-FreePort
$cutoffInit = Start-M3App '2026-12-07T18:00:00+08:00' $portCutoff $CutoffDataRoot $CutoffClock
if (-not (Wait-Cdp $portCutoff 60)) {
    Stop-M3App $cutoffInit
    throw '18:30 用例首次启动失败'
}
Start-Sleep -Seconds 2
Stop-M3App $cutoffInit
$cutoffSeed = & $python (Join-Path $script:RepoRoot 'scripts\verify\seed-m3.py') --database $CutoffDatabase 2>&1
Add-Check '18:30 用例写入种子' (($LASTEXITCODE -eq 0) -and (($cutoffSeed | Out-String) -match 'SEED_M3_OK')) ''

$cutoffProcess = Start-M3App '2026-12-07T18:29:00+08:00' $portCutoff $CutoffDataRoot $CutoffClock
if (-not (Wait-Cdp $portCutoff 60)) {
    Stop-M3App $cutoffProcess
    throw '18:30 用例 CDP 不可用'
}
$cutoffExit = Invoke-NodeStage 'cutoff' $portCutoff $CutoffEvidence $CutoffClock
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
Stop-M3App $cutoffProcess

# ---------------------------------------------------------------------------
# 5. 汇总
# ---------------------------------------------------------------------------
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
$summary | ConvertTo-Json -Depth 5 | Set-Content -Path $summaryPath -Encoding utf8
Write-Host "M3_E2E_SUMMARY=$summaryPath passed=$passed total=$total"
if ($passed -ne $total) {
    exit 1
}
exit 0
