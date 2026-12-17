# =============================================================================
# WorkManager T1-04 多项目独立副本创建 Release UI/IPC 端到端编排脚本
#
# 用法：
#   powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify\verify-t1-04-ui.ps1
#   或：-ExePath <target\release\workmanager.exe> -OutputDir D:\WorkManager-test-data\t1-04-ui-manual -Port 9355
#
# 步骤：
# 1. 复制 Release EXE 到 D 盘独立 UAT 便携目录并启动（WebView2 远程调试端口）；
# 2. 运行 inspect-t1-04-ui.mjs：应用壳/导航、多项目选择计数、两项目/三项目批量创建、
#    未归属/单项目 T1-03 回归、归档项目历史关联、对话框打开后项目归档整批失败、
#    绕过 UI 直接 IPC 校验、重复提交保护、Bridge 严格契约、刷新失败三态、截图与证据；
# 3. 调整为最小支持窗口 860×640，运行 inspect-t1-04-min-window.mjs（最后点击红色关闭圆点），
#    本脚本验证进程真实退出码为 0；
# 4. python 标准库只读探针检查 UAT 数据库（schema 6、12 条 pending、4 个创建组、
#    9 条成员关系、无孤儿成员、无多组工作副本、外键干净）；
# 5. 原子回滚故障注入：应用关闭时向 UAT 数据库安装真实 SQLite TRIGGER（项目 C 的
#    第二条工作副本插入真实 ABORT），重新启动应用 → UI 批量创建 A+C 必须整批失败；
#    关闭后只读探针确认工作/创建组/成员数量完全不变，随后移除 trigger；
# 6. 重启持久化：再次启动同一 UAT 目录 → 12 条记录与创建组持久化、选择器不含归档项目、
#    重启后再批量创建 A+B（14 条 / 5 组 / 11 成员）；关闭后只读探针确认；
# 7. 输出机器可读汇总 t1-04-ui-orchestration.json。
#
# 安全约束（继承 T1-03 已验证设施，见 T1-03UatPath.ps1）：
# - 输出目录必须位于专用测试根目录 D:\WorkManager-test-data\ 之下；
# - 测试根目录信任锚、Windows 原生句柄重解析点/最终路径/卷身份校验，身份无法确认时 fail closed；
# - 故障注入只在 UAT 独立数据库执行，绝不在正式数据目录 D:\WorkManager 执行；
# - 所有测试数据虚构；不删除/覆盖正式目录或其他证据目录。
# - 路径检查与后续文件操作之间仍存在 TOCTOU 窗口，本脚本不宣称已消除该风险（DEC-029）。
# =============================================================================

[CmdletBinding()]
param(
    [string]$ExePath = '',
    [string]$OutputDir = '',
    [int]$Port = 9355
)

$ErrorActionPreference = 'Stop'
Add-Type -TypeDefinition @"
using System;
using System.Text;
using System.Runtime.InteropServices;
public static class T1CloseNative {
    [DllImport("user32.dll", SetLastError=true)]
    public static extern bool IsWindowVisible(IntPtr hWnd);
    [DllImport("user32.dll", SetLastError=true)]
    public static extern bool PostMessage(IntPtr hWnd, uint msg, IntPtr wParam, IntPtr lParam);
}
public static class T1WindowFinder {
    public delegate bool EnumWindowsProc(IntPtr hWnd, IntPtr lParam);
    [DllImport("user32.dll")] public static extern bool EnumWindows(EnumWindowsProc cb, IntPtr lParam);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint pid);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hWnd);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetClassNameW(IntPtr hWnd, StringBuilder sb, int max);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowTextW(IntPtr hWnd, StringBuilder sb, int max);
}
"@
$script:Failed = $false
$script:DbChecks = New-Object System.Collections.ArrayList
$script:MinWindowResizeOk = $false
$script:MinWindowNative = $null
$script:MinWindowViewport = $null
$script:MinWindowIdentityVerified = $false
$script:MinWindowAttempts = 0

function Get-FreeCdpPort {
    $listener = [System.Net.Sockets.TcpListener]::new([System.Net.IPAddress]::Loopback, 0)
    $listener.Start()
    try { return ([System.Net.IPEndPoint]$listener.LocalEndpoint).Port } finally { $listener.Stop() }
}

function Test-CdpPortFree([int]$Candidate) {
    if ($Candidate -le 0 -or $Candidate -gt 65535) { return $false }
    $listener = $null
    try {
        $listener = [System.Net.Sockets.TcpListener]::new([System.Net.IPAddress]::Loopback, $Candidate)
        $listener.Start()
        return $true
    } catch {
        return $false
    } finally {
        if ($null -ne $listener) { $listener.Stop() }
    }
}

# 固定端口可能被上次异常退出的实例占用；CDP 端口被占用时不能把旧实例当成新实例验证。
if (-not (Test-CdpPortFree $Port)) {
    $newPort = Get-FreeCdpPort
    Write-Host ("PORT_REASSIGNED requested=$Port actual=$newPort reason=occupied")
    $Port = $newPort
}

. (Join-Path $PSScriptRoot 'T1-04UatPath.ps1')

function Assert-UatOutputDirStillSafe([string]$Directory, [string]$Stage) {
    try {
        $guard = Assert-T103NativePathSafety -RequestedPath $Directory -TestRoot $script:T103UatTestRoot -FormalRoot $script:T103UatFormalRoot
        Write-Host ("P3 safety re-check passed ({0}): components={1} volumeIdentityMatch={2} finalPathInsideRoot={3}" -f $Stage, $guard.checkedComponentCount, $guard.volumeIdentityMatch, $guard.finalPathInsideRoot)
    }
    catch {
        Write-Host ("PRECONDITION_FAILED: native path re-check failed ({0}): {1}" -f $Stage, $_.Exception.Message)
        exit 2
    }
}

function Assert-UatDatabasePathStillSafe([string]$Stage) {
    try {
        $record = Assert-T104UatDatabaseFile -Path $databasePath
        Write-Host ("T104-01 database path guard passed ({0}): parent={1} finalPath=verified volumeIdentity=verified reparsePoints=rejected" -f $Stage, [bool]$record.parent.path)
        return $record
    }
    catch {
        Write-Host ("PRECONDITION_FAILED: database native path guard failed ({0}): {1}" -f $Stage, $_.Exception.Message)
        exit 2
    }
}

function Assert-UatEvidenceFileStillSafe([string]$Path, [string]$Stage) {
    try {
        [void](Assert-T104UatEvidenceFile -DatabasePath $databasePath -EvidenceDirectory $script:EvidenceDir -Path $Path)
        Write-Host ("T104-01 evidence path guard passed ({0}): directChildOfEvidence=true finalPath=verified" -f $Stage)
    }
    catch {
        Write-Host ("PRECONDITION_FAILED: evidence native path guard failed ({0}): {1}" -f $Stage, $_.Exception.Message)
        exit 2
    }
}

function Assert-UatEvidenceDirStillSafe([string]$Stage) {
    try {
        $record = Assert-T104UatEvidenceDirectory -DatabasePath $databasePath -EvidenceDirectory $script:EvidenceDir
        Write-Host ("T104-01 evidence directory guard passed ({0}): directChildOfUatRoot=true finalPath=verified" -f $Stage)
        return $record
    }
    catch {
        Write-Host ("PRECONDITION_FAILED: evidence directory native path guard failed ({0}): {1}" -f $Stage, $_.Exception.Message)
        exit 2
    }
}

function Assert-SameDatabaseIdentity($Before, $After, [string]$Stage) {
    if ($null -eq $Before -or $null -eq $After) {
        Write-Host ("PRECONDITION_FAILED: missing database identity record ({0})" -f $Stage)
        exit 2
    }
    if ([string]$Before.database.finalPath -ne [string]$After.database.finalPath -or
        [string]$Before.database.fileIdHex -ne [string]$After.database.fileIdHex -or
        [string]$Before.database.volumeSerialNumber -ne [string]$After.database.volumeSerialNumber) {
        Write-Host ("PRECONDITION_FAILED: database path identity changed ({0})" -f $Stage)
        exit 2
    }
    Write-Host ("T104-01 database identity re-check passed ({0}): finalPath/fileId/volume unchanged" -f $Stage)
}

function Resolve-RepoRoot {
    return (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
}

function Read-JsonFile([string]$Path) {
    if (-not (Test-Path $Path -PathType Leaf)) { return $null }
    try { return (Get-Content -Path $Path -Raw -Encoding UTF8 | ConvertFrom-Json) } catch { return $null }
}

function Get-EvidenceFileList([string]$Directory) {
    if (-not (Test-Path $Directory)) { return @() }
    return @(Get-ChildItem $Directory -File | Sort-Object Name | Select-Object -ExpandProperty Name)
}

function Get-T104SanitizedText([string]$Text) {
    if ([string]::IsNullOrEmpty($Text)) { return $Text }
    $value = $Text.Replace($repoRoot, '<repo>')
    if (-not [string]::IsNullOrWhiteSpace($env:USERPROFILE)) {
        $value = $value.Replace($env:USERPROFILE, '%USERPROFILE%')
    }
    if (-not [string]::IsNullOrWhiteSpace($env:APPDATA)) {
        $value = $value.Replace($env:APPDATA, '%APPDATA%')
    }
    if (-not [string]::IsNullOrWhiteSpace($script:T103UatTestRoot)) {
        $value = $value.Replace($script:T103UatTestRoot, '<test-root>')
    }
    return $value
}

function Get-T104DisplayPath([string]$Path, [string]$Fallback = '<path>') {
    if ([string]::IsNullOrWhiteSpace($Path)) { return $Fallback }
    $full = [System.IO.Path]::GetFullPath($Path)
    if ($full.StartsWith($repoRoot + '\', [System.StringComparison]::OrdinalIgnoreCase)) {
        return (Get-T104SanitizedText ($full.Substring($repoRoot.Length + 1)))
    }
    if (-not [string]::IsNullOrWhiteSpace($script:T103UatTestRoot) -and
        $full.StartsWith($script:T103UatTestRoot + '\', [System.StringComparison]::OrdinalIgnoreCase)) {
        return ('<test-root>/' + ($full.Substring($script:T103UatTestRoot.Length + 1) -replace '\\', '/'))
    }
    return '<external-path>'
}

function Add-DbCheck([string]$Name, [bool]$Pass, [string]$Detail) {
    [void]$script:DbChecks.Add([pscustomobject]@{ name = $Name; pass = $Pass; detail = $Detail })
    if ($Pass) {
        Write-Host "PASS $Name — $Detail"
    }
    else {
        $script:Failed = $true
        Write-Host "FAIL $Name — $Detail"
    }
}

function Find-AppMainWindow([int]$ProcessId) {
    $script:FindWindowTargetPid = $ProcessId
    $script:FindWindowResult = [IntPtr]::Zero
    $callback = [T1WindowFinder+EnumWindowsProc]{
        param($hWnd, $lParam)
        $windowPid = [uint32]0
        [void][T1WindowFinder]::GetWindowThreadProcessId($hWnd, [ref]$windowPid)
        if ($windowPid -ne $script:FindWindowTargetPid) { return $true }
        if (-not [T1WindowFinder]::IsWindowVisible($hWnd)) { return $true }
        $class = New-Object System.Text.StringBuilder 256
        [void][T1WindowFinder]::GetClassNameW($hWnd, $class, 256)
        $title = New-Object System.Text.StringBuilder 256
        [void][T1WindowFinder]::GetWindowTextW($hWnd, $title, 256)
        if ($class.ToString() -eq 'Tauri Window' -and $title.ToString() -eq 'WorkManager') {
            $script:FindWindowResult = $hWnd
            return $false
        }
        return $true
    }
    [void][T1WindowFinder]::EnumWindows($callback, [IntPtr]::Zero)
    return $script:FindWindowResult
}

function Wait-MainWindow([System.Diagnostics.Process]$Process, [int]$TimeoutSeconds) {
    $deadline = (Get-Date).AddSeconds($TimeoutSeconds)
    while ((Get-Date) -lt $deadline) {
        try { $Process.Refresh() } catch { return [IntPtr]::Zero }
        if ($Process.HasExited) { return [IntPtr]::Zero }
        # 必须按真实 Tauri 主窗口类/标题查找：MainWindowHandle 可能先返回同进程的
        # 隐藏辅助窗口，导致尺寸检查改错窗口（视口不变化）。
        $main = Find-AppMainWindow $Process.Id
        if ($main -ne [IntPtr]::Zero) { return $main }
        Start-Sleep -Milliseconds 250
    }
    return [IntPtr]::Zero
}

function Wait-Cdp([int]$Port, [int]$TimeoutSeconds = 60) {
    $deadline = (Get-Date).AddSeconds($TimeoutSeconds)
    while ((Get-Date) -lt $deadline) {
        try {
            $response = Invoke-WebRequest -Uri "http://127.0.0.1:$Port/json/list" -TimeoutSec 2 -UseBasicParsing
            if ($response.StatusCode -eq 200 -and $response.Content -match 'webSocketDebuggerUrl') { return $true }
        } catch {
            Start-Sleep -Milliseconds 300
        }
    }
    return $false
}

function Assert-ReleaseIdentity([int]$Port, [System.Diagnostics.Process]$Process, [string]$DataRoot, [string]$Database) {
    $helper = Join-Path $PSScriptRoot 'request-app-exit.mjs'
    $deadline = (Get-Date).AddSeconds(45)
    $lastOutput = ''
    while ((Get-Date) -lt $deadline) {
        $previousErrorAction = $ErrorActionPreference
        $ErrorActionPreference = 'Continue'
        try {
            $output = & node $helper $Port --data-root $DataRoot --database $Database --pid $Process.Id --runtime-mode release --verify-only 2>&1 | Out-String
            $code = $LASTEXITCODE
        } finally {
            $ErrorActionPreference = $previousErrorAction
        }
        if ($code -eq 0) {
            Write-Host ($output.Trim())
            return
        }
        if ($code -eq 3) {
            throw ('CDP 实例身份不匹配（exit=3）：' + $output.Trim())
        }
        $lastOutput = $output.Trim()
        Start-Sleep -Milliseconds 500
    }
    throw ('CDP 实例身份核对失败（exit=2）：端口 ' + [string]$Port + ' 不是本轮 Release 实例。' + $lastOutput)
}

function Start-ReleaseApp([string]$AppExe, [string]$WorkingDirectory, [int]$DebugPort, [string]$DataRoot, [string]$Database) {
    $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--remote-debugging-port=$DebugPort"
    try {
        $process = Start-Process -FilePath $AppExe -WorkingDirectory $WorkingDirectory -PassThru
    }
    finally {
        Remove-Item Env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS -ErrorAction SilentlyContinue
    }
    $hwnd = Wait-MainWindow -Process $process -TimeoutSeconds 40
    if ($hwnd -ne [IntPtr]::Zero) {
        if (-not (Wait-Cdp $DebugPort 60)) {
            throw ('CDP 不可用：端口 ' + [string]$DebugPort)
        }
        Assert-ReleaseIdentity $DebugPort $process $DataRoot $Database
    }
    return [pscustomobject]@{ Process = $process; Hwnd = $hwnd; IdentityVerified = ($hwnd -ne [IntPtr]::Zero) }
}

function Set-WindowSize([IntPtr]$Hwnd, [int]$Width, [int]$Height) {
    if (-not ('Win32Window' -as [type])) {
        Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public static class Win32Window {
    [DllImport("user32.dll", SetLastError=true)]
    public static extern bool SetWindowPos(IntPtr hWnd, IntPtr hWndInsertAfter, int X, int Y, int cx, int cy, uint uFlags);
    [DllImport("user32.dll", SetLastError=true)]
    public static extern bool GetWindowRect(IntPtr hWnd, out RECT lpRect);
    [DllImport("user32.dll", SetLastError=true)]
    public static extern bool GetClientRect(IntPtr hWnd, out RECT lpRect);
    [DllImport("user32.dll", SetLastError=true)]
    public static extern bool ShowWindow(IntPtr hWnd, int nCmdShow);
    [DllImport("user32.dll", SetLastError=true)]
    public static extern bool SetForegroundWindow(IntPtr hWnd);
    [DllImport("user32.dll", SetLastError=true)]
    public static extern bool IsWindowVisible(IntPtr hWnd);
    [DllImport("user32.dll", SetLastError=true)]
    public static extern bool IsIconic(IntPtr hWnd);
    [DllImport("user32.dll", SetLastError=true)]
    public static extern bool IsZoomed(IntPtr hWnd);
    [DllImport("user32.dll", SetLastError=true)]
    public static extern uint GetDpiForWindow(IntPtr hWnd);
    [DllImport("user32.dll", SetLastError=true)]
    public static extern bool PostMessage(IntPtr hWnd, uint msg, IntPtr wParam, IntPtr lParam);
    [StructLayout(LayoutKind.Sequential)]
    public struct RECT { public int Left; public int Top; public int Right; public int Bottom; }
}
"@
    }
    $SWP_NOZORDER = 0x0004
    $SWP_SHOWWINDOW = 0x0040
    $SW_RESTORE = 9
    # WebView2 在窗口被遮挡/后台时可能延迟布局传播；先恢复并激活真实窗口，
    # 再调整尺寸，避免最小窗口检查读到旧视口（不是跳过检查）。
    [void][Win32Window]::ShowWindow($Hwnd, $SW_RESTORE)
    [void][Win32Window]::SetForegroundWindow($Hwnd)
    $attempts = 0
    $result = $null
    for ($attempt = 0; $attempt -lt 5; $attempt++) {
        $attempts = $attempt + 1
        $ok = [Win32Window]::SetWindowPos($Hwnd, [IntPtr]::Zero, 40, 40, $Width, $Height, ($SWP_NOZORDER -bor $SWP_SHOWWINDOW))
        Start-Sleep -Milliseconds 300
        if ($ok) {
            $rect = New-Object Win32Window+RECT
            $client = New-Object Win32Window+RECT
            [void][Win32Window]::GetWindowRect($Hwnd, [ref]$rect)
            [void][Win32Window]::GetClientRect($Hwnd, [ref]$client)
            $actualWidth = $rect.Right - $rect.Left
            $actualHeight = $rect.Bottom - $rect.Top
            $result = [pscustomobject]@{
                ok = $false
                hwnd = ('0x{0:X}' -f $Hwnd.ToInt64())
                windowClass = 'Tauri Window'
                windowTitle = 'WorkManager'
                requested = ('{0}x{1}' -f $Width, $Height)
                window = ('{0}x{1}' -f $actualWidth, $actualHeight)
                rect = ('{0},{1},{2},{3}' -f $rect.Left, $rect.Top, $rect.Right, $rect.Bottom)
                client = ('{0}x{1}' -f ($client.Right - $client.Left), ($client.Bottom - $client.Top))
                dpi = [Win32Window]::GetDpiForWindow($Hwnd)
                visible = [Win32Window]::IsWindowVisible($Hwnd)
                iconic = [Win32Window]::IsIconic($Hwnd)
                zoomed = [Win32Window]::IsZoomed($Hwnd)
                attempts = $attempts
            }
            if ([Math]::Abs($actualWidth - $Width) -le 4 -and [Math]::Abs($actualHeight - $Height) -le 4) {
                $result.ok = $true
                Write-Host ("min window resize verified: {0}x{1} dpi={2}" -f $actualWidth, $actualHeight, $result.dpi)
                return $result
            }
            Write-Host ("min window resize attempt {0}: got {1}x{2}" -f $attempt, $actualWidth, $actualHeight)
        }
        else {
            Write-Host ("min window resize attempt {0}: SetWindowPos returned false" -f $attempt)
        }
    }
    if ($null -eq $result) {
        $result = [pscustomobject]@{
            ok = $false; hwnd = ('0x{0:X}' -f $Hwnd.ToInt64()); windowClass = 'Tauri Window'; windowTitle = 'WorkManager';
            requested = ('{0}x{1}' -f $Width, $Height); window = 'unknown'; rect = 'unknown';
            client = 'unknown'; dpi = 0; visible = $false; iconic = $false; zoomed = $false; attempts = $attempts
        }
    }
    return $result
}

function Get-ViewportMetrics([int]$Port) {
    $reader = Join-Path $PSScriptRoot 'read-window-metrics.mjs'
    $previousErrorAction = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        $output = & node $reader $Port 2>&1 | Out-String
        $exitCode = $LASTEXITCODE
    } finally {
        $ErrorActionPreference = $previousErrorAction
    }
    if ($exitCode -ne 0) { return $null }
    $line = ($output -split "`r?`n" | Where-Object { $_.Trim().StartsWith('{') } | Select-Object -Last 1)
    if ([string]::IsNullOrWhiteSpace($line)) { return $null }
    try { return ($line | ConvertFrom-Json) } catch { return $null }
}

function Wait-MinWindowViewport([int]$Port, [int]$TimeoutSeconds = 20) {
    $deadline = (Get-Date).AddSeconds($TimeoutSeconds)
    $last = $null
    while ((Get-Date) -lt $deadline) {
        $last = Get-ViewportMetrics $Port
        if ($null -ne $last -and
            $last.innerWidth -ge 840 -and $last.innerWidth -le 900 -and
            $last.innerHeight -ge 600) {
            return $last
        }
        Start-Sleep -Milliseconds 300
    }
    return $last
}

function Close-ReleaseApp([System.Diagnostics.Process]$Process, [int]$DebugPort = 0, [string]$DataRoot = '', [string]$Database = '', [IntPtr]$Hwnd = [IntPtr]::Zero) {
    if ($Process.HasExited) { return $Process.ExitCode }
    # 关闭按钮的真实语义是隐藏到托盘。
    if ($Hwnd -ne [IntPtr]::Zero) {
        [void][T1CloseNative]::PostMessage($Hwnd, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero)
    }
    else {
        try { [void]$Process.CloseMainWindow() } catch { }
    }
    Start-Sleep -Seconds 1
    $Process.Refresh()
    $alive = -not $Process.HasExited
    $hidden = $alive -and $Hwnd -ne [IntPtr]::Zero -and -not [T1CloseNative]::IsWindowVisible($Hwnd)
    Add-DbCheck -Name ('window.close.alive_' + [string]$Process.Id) -Pass $alive -Detail '关闭后进程应继续运行'
    Add-DbCheck -Name ('window.close.hidden_' + [string]$Process.Id) -Pass $hidden -Detail '关闭后主窗口应隐藏'
    if (-not $alive) { return $Process.ExitCode }
    if (-not $hidden) {
        Add-DbCheck -Name ('window.close.notHidden_' + [string]$Process.Id) -Pass $false -Detail '关闭后窗口仍可见'
        try { $Process.Kill() } catch { }
        try { $Process.WaitForExit(5000) | Out-Null } catch { }
        return $null
    }
    if ($DebugPort -gt 0 -and -not [string]::IsNullOrWhiteSpace($DataRoot) -and -not [string]::IsNullOrWhiteSpace($Database)) {
        $exitHelper = Join-Path $PSScriptRoot 'request-app-exit.mjs'
        & node $exitHelper $DebugPort --pid $Process.Id --data-root $DataRoot --database $Database --runtime-mode release | Out-Host
        $helperExit = $LASTEXITCODE
        if ($helperExit -eq 0 -and $Process.WaitForExit(15000)) {
            Add-DbCheck -Name ('window.explicitExit.exited_' + [string]$Process.Id) -Pass ($Process.ExitCode -eq 0) -Detail ('exit_code=' + [string]$Process.ExitCode)
            return $Process.ExitCode
        }
        Add-DbCheck -Name ('window.explicitExit.exited_' + [string]$Process.Id) -Pass $false -Detail ('helperExit=' + [string]$helperExit + '；明确退出后进程未结束')
    }
    else {
        Add-DbCheck -Name ('window.explicitExit.exited_' + [string]$Process.Id) -Pass $false -Detail '缺少 CDP/身份参数'
    }
    try { $Process.Kill() } catch { }
    try { $Process.WaitForExit(5000) | Out-Null } catch { }
    return $null
}

function Invoke-DbProbe([string]$PythonPath, [string]$ProbeScript, [string]$DatabasePath, [string]$Stage, [string]$OutputDir) {
    $probePath = Join-Path $script:EvidenceDir ('t1-04-db-' + $Stage + '.json')
    [void](Assert-UatDatabasePathStillSafe -Stage ('before database probe ' + $Stage))
    Assert-UatEvidenceFileStillSafe -Path $probePath -Stage ('before database probe ' + $Stage)
    if (Test-Path -LiteralPath $probePath) {
        Remove-Item -LiteralPath $probePath -Force
    }
    & $PythonPath -X utf8 $ProbeScript $DatabasePath $Stage $probePath --evidence-dir $script:EvidenceDir | Out-Null
    $exitCode = $LASTEXITCODE
    [void](Assert-UatDatabasePathStillSafe -Stage ('after database probe ' + $Stage))
    $probe = $null
    if (Test-Path -LiteralPath $probePath -PathType Leaf) {
        try { $probe = Get-Content -LiteralPath $probePath -Raw -Encoding UTF8 | ConvertFrom-Json } catch { $probe = $null }
    }
    return [pscustomobject]@{ ExitCode = $exitCode; Probe = $probe; Path = $probePath }
}

function Invoke-FaultControl([string]$PythonPath, [string]$ControlScript, [string]$Action, [string]$DatabasePath, [string]$ProjectId) {
    [void](Assert-UatDatabasePathStillSafe -Stage ('before fault control ' + $Action))
    if ([string]::IsNullOrWhiteSpace($ProjectId)) {
        & $PythonPath -X utf8 $ControlScript $Action $DatabasePath | Out-Null
    }
    else {
        & $PythonPath -X utf8 $ControlScript $Action $DatabasePath $ProjectId | Out-Null
    }
    $exitCode = $LASTEXITCODE
    [void](Assert-UatDatabasePathStillSafe -Stage ('after fault control ' + $Action))
    return $exitCode
}

function Add-ProbeCommonChecks([string]$Prefix, $Probe) {
    Add-DbCheck -Name ($Prefix + '.readable') -Pass ($null -ne $Probe) -Detail 'probe JSON readable'
    if ($null -eq $Probe) { return }
    Add-DbCheck -Name ($Prefix + '.probeStatusOk') -Pass ([string]$Probe.status -eq 'ok' -and [string]$Probe.scope -eq 'uat') -Detail ('status=' + [string]$Probe.status + ' scope=' + [string]$Probe.scope)
    Add-DbCheck -Name ($Prefix + '.schemaVersion15') -Pass ([int]$Probe.schema_version -eq 15) -Detail ('schema_version=' + [string]$Probe.schema_version)
    Add-DbCheck -Name ($Prefix + '.integrityOk') -Pass ([string]$Probe.integrity_check -eq 'ok') -Detail ([string]$Probe.integrity_check)
    Add-DbCheck -Name ($Prefix + '.journalModeWal') -Pass ([string]$Probe.journal_mode -eq 'wal') -Detail ([string]$Probe.journal_mode)
    Add-DbCheck -Name ($Prefix + '.foreignKeysEnabled') -Pass ([bool]$Probe.foreign_keys -eq $true) -Detail ('foreign_keys=' + [string]$Probe.foreign_keys)
    Add-DbCheck -Name ($Prefix + '.requiredTablesPresent') -Pass ([bool]$Probe.required_tables_present -eq $true) -Detail ('required_tables_present=' + [string]$Probe.required_tables_present)
    $migrationVersions = @($Probe.migration_versions)
    $migrationNames = @($Probe.migration_names)
    $expectedMigrationNames = @(
        '0001_initial_foundation',
        '0002_projects',
        '0003_work_items',
        '0004_work_item_creation_groups',
        '0005_work_item_work_link',
        '0006_creation_group_source_project',
        '0007_work_item_status_history',
        '0008_subtasks',
        '0009_daily_work_management',
        '0010_work_item_history_daily_events',
        '0011_daily_plan_restore_watermark',
        '0012_daily_review_and_calendar',
        '0013_daily_report_snapshots',
        '0014_attachments',
        '0015_focus_events_independent_retention'
    )
    $migrationListOk = ($migrationVersions.Count -eq 15 -and $migrationNames.Count -eq 15)
    if ($migrationListOk) {
        for ($migrationIndex = 0; $migrationIndex -lt 15; $migrationIndex++) {
            if (([int]$migrationVersions[$migrationIndex] -ne ($migrationIndex + 1)) -or ([string]$migrationNames[$migrationIndex] -ne [string]$expectedMigrationNames[$migrationIndex])) {
                $migrationListOk = $false
            }
        }
    }
    Add-DbCheck -Name ($Prefix + '.migrations1To15') -Pass $migrationListOk -Detail (($migrationVersions -join ',') + ' ' + ($migrationNames -join ','))
    Add-DbCheck -Name ($Prefix + '.foreignKeyViolationsZero') -Pass ([int]$Probe.foreign_key_violations -eq 0) -Detail ('violations=' + [string]$Probe.foreign_key_violations)
    Add-DbCheck -Name ($Prefix + '.allRowsPending') -Pass ([int]$Probe.work_items_pending -eq [int]$Probe.work_items_total -and [int]$Probe.work_items_other_status -eq 0) -Detail ('total=' + [string]$Probe.work_items_total + ' pending=' + [string]$Probe.work_items_pending)
    Add-DbCheck -Name ($Prefix + '.noOrphanMembers') -Pass ([int]$Probe.orphan_creation_group_members -eq 0) -Detail ('orphan=' + [string]$Probe.orphan_creation_group_members)
    Add-DbCheck -Name ($Prefix + '.noGroupsWithoutMembers') -Pass ([int]$Probe.creation_groups_without_members -eq 0) -Detail ('empty_groups=' + [string]$Probe.creation_groups_without_members)
    Add-DbCheck -Name ($Prefix + '.noWorkItemInMultipleGroups') -Pass ([int]$Probe.work_items_with_multiple_groups -eq 0) -Detail ('multi_group=' + [string]$Probe.work_items_with_multiple_groups)
    Add-DbCheck -Name ($Prefix + '.allBatchItemsPending') -Pass ([int]$Probe.batch_items_not_pending -eq 0) -Detail ('not_pending=' + [string]$Probe.batch_items_not_pending)
}

$repoRoot = Resolve-RepoRoot

# F1：任何写操作前验证专用测试根目录信任锚（缺失或身份不确定时 fail closed，不自动创建）。
try {
    $trustRecord = Assert-T103UatTrustedTestRoot -TestRoot $script:T103UatTestRoot -FormalRoot $script:T103UatFormalRoot
}
catch {
    Write-Host ("PRECONDITION_FAILED: " + $_.Exception.Message)
    exit 2
}
Write-Host ("F1 test-root trust anchor verified: components=" + $trustRecord.existingComponentCount + " volumeIdentity=verified finalPath=verified")

if ([string]::IsNullOrWhiteSpace($ExePath)) {
    $ExePath = Join-Path $repoRoot 'target\release\workmanager.exe'
}
else {
    $ExePath = [System.IO.Path]::GetFullPath($ExePath)
}
if (-not (Test-Path $ExePath -PathType Leaf)) {
    Write-Host "PRECONDITION_FAILED: Release EXE not found: $ExePath"
    exit 2
}

$pythonCommand = Get-Command python -ErrorAction SilentlyContinue
if ($null -eq $pythonCommand) {
    Write-Host 'PRECONDITION_FAILED: python not found (stdlib sqlite3 read-only probe required)'
    exit 2
}
$probeScript = Join-Path $repoRoot 'scripts\verify\probe-t1-04-db.py'
$controlScript = Join-Path $repoRoot 'scripts\verify\control-t1-04-fault.py'
$guardScript = Join-Path $repoRoot 'scripts\verify\guard-t1-04-path.ps1'
$guardModule = Join-Path $repoRoot 'scripts\verify\t1_04_path_guard.py'
foreach ($required in @($probeScript, $controlScript, $guardScript, $guardModule)) {
    if (-not (Test-Path $required -PathType Leaf)) {
        Write-Host "PRECONDITION_FAILED: verification script missing: $required"
        exit 2
    }
}

$exeInfo = Get-Item $ExePath
$exeSha256 = (Get-FileHash -Path $ExePath -Algorithm SHA256).Hash.ToLowerInvariant()

if ([string]::IsNullOrWhiteSpace($OutputDir)) {
    $OutputDir = 'D:\WorkManager-test-data\t1-04-ui-' + (Get-Date -Format 'yyyyMMdd-HHmmss')
}
try {
    $outputFull = Resolve-T103UatOutputDirectory -RequestedPath $OutputDir
}
catch {
    Write-Host ("PRECONDITION_FAILED: " + $_.Exception.Message)
    exit 2
}
New-Item -ItemType Directory -Force -Path $outputFull | Out-Null
Assert-UatOutputDirStillSafe -Directory $outputFull -Stage 'after creating UAT root'

$appDir = Join-Path $outputFull 'app'
New-Item -ItemType Directory -Force -Path $appDir | Out-Null
Assert-UatOutputDirStillSafe -Directory $appDir -Stage 'after creating app dir'
$appExe = Join-Path $appDir 'WorkManager.exe'
Copy-Item -Path $ExePath -Destination $appExe -Force
Assert-UatOutputDirStillSafe -Directory $appDir -Stage 'after copying EXE (before app start)'
$databasePath = Join-Path $appDir 'data\database\work.db'
$prerequisitePath = Join-Path $outputFull 't1-04-prerequisite.json'
$script:EvidenceDir = Join-Path $outputFull 'evidence'

Write-Host "T1-04 UI verification: exe=$ExePath sha256=$exeSha256 size=$($exeInfo.Length) output=$outputFull port=$Port"

$mainExit = 1
$minExit = 1
$faultExit = 1
$persistExit = 1
$firstExitCode = $null
$faultCloseExitCode = $null
$persistCloseExitCode = $null
$probeAfterMain = $null
$probeAfterFault = $null
$probeAfterRestart = $null

# ---------------------------------------------------------------------------
# 阶段 1：主 UI/IPC 检查 + 最小窗口/关闭按钮检查
# ---------------------------------------------------------------------------
$first = Start-ReleaseApp -AppExe $appExe -WorkingDirectory $appDir -DebugPort $Port -DataRoot (Join-Path $appDir 'data') -Database $databasePath
$script:MinWindowIdentityVerified = [bool]$first.IdentityVerified
if ($first.Hwnd -eq [IntPtr]::Zero) {
    Write-Host "PRECONDITION_FAILED: Release main window did not appear (exited=$($first.Process.HasExited))"
    if (-not $first.Process.HasExited) { try { $first.Process.Kill() } catch { } }
    exit 2
}
Start-Sleep -Seconds 1

try {
    Write-Host '--- Running T1-04 main UI/IPC checks ---'
    & node (Join-Path $repoRoot 'scripts\verify\inspect-t1-04-ui.mjs') $Port $outputFull
    $mainExit = $LASTEXITCODE
    if ($mainExit -ne 0) { $script:Failed = $true }

    Write-Host '--- Resizing to minimum supported window 860x640 ---'
    Write-Host ("first app pid={0} hwnd={1} exited={2}" -f $first.Process.Id, $first.Hwnd, $first.Process.HasExited)
    $script:MinWindowNative = Set-WindowSize -Hwnd $first.Hwnd -Width 860 -Height 640
    $script:MinWindowResizeOk = [bool]$script:MinWindowNative.ok
    if (-not $script:MinWindowResizeOk) {
        $script:Failed = $true
        Write-Host ('FAIL minWindow.setWindowPos ' + ($script:MinWindowNative | ConvertTo-Json -Compress))
    }
    else {
        Write-Host ("window rect after resize: " + [string]$script:MinWindowNative.rect + ' dpi=' + [string]$script:MinWindowNative.dpi)
    }
    $script:MinWindowViewport = Wait-MinWindowViewport $Port 20
    if ($null -eq $script:MinWindowViewport -or
        $script:MinWindowViewport.innerWidth -lt 840 -or $script:MinWindowViewport.innerWidth -gt 900 -or
        $script:MinWindowViewport.innerHeight -lt 600) {
        # 第二次触发 WM_SIZE：最小化/还原后再设置一次尺寸，仅用于让 WebView2 传播布局。
        Write-Host ('min window viewport not settled: ' + ($script:MinWindowViewport | ConvertTo-Json -Compress))
        [void][Win32Window]::ShowWindow($first.Hwnd, 6)
        Start-Sleep -Milliseconds 500
        [void][Win32Window]::ShowWindow($first.Hwnd, 9)
        Start-Sleep -Milliseconds 300
        $script:MinWindowNative = Set-WindowSize -Hwnd $first.Hwnd -Width 860 -Height 640
        $script:MinWindowResizeOk = [bool]$script:MinWindowNative.ok
        $script:MinWindowViewport = Wait-MinWindowViewport $Port 20
    }
    $env:T1_MIN_NATIVE_WINDOW = [string]$script:MinWindowNative.window
    $env:T1_MIN_NATIVE_RECT = [string]$script:MinWindowNative.rect
    $env:T1_MIN_NATIVE_CLIENT = [string]$script:MinWindowNative.client
    $env:T1_MIN_NATIVE_DPI = [string]$script:MinWindowNative.dpi
    $env:T1_MIN_NATIVE_VISIBLE = [string]$script:MinWindowNative.visible
    $env:T1_MIN_VIEWPORT = ($script:MinWindowViewport | ConvertTo-Json -Compress)
    Start-Sleep -Seconds 2
    Write-Host '--- Running minimum window / close button checks ---'
    & node (Join-Path $repoRoot 'scripts\verify\inspect-t1-04-min-window.mjs') $Port $outputFull
    $minExit = $LASTEXITCODE
    Remove-Item Env:T1_MIN_NATIVE_WINDOW, Env:T1_MIN_NATIVE_RECT, Env:T1_MIN_NATIVE_CLIENT, Env:T1_MIN_NATIVE_DPI, Env:T1_MIN_NATIVE_VISIBLE, Env:T1_MIN_VIEWPORT -ErrorAction SilentlyContinue
    if ($minExit -ne 0) { $script:Failed = $true }
}
finally {
    $firstExitCode = Close-ReleaseApp -Process $first.Process -DebugPort $Port -DataRoot (Join-Path $appDir 'data') -Database $databasePath -Hwnd $first.Hwnd
    if ($null -eq $firstExitCode) {
        $script:Failed = $true
        Write-Host 'FAIL firstClose.processDidNotExit'
    }
}
if ($firstExitCode -ne 0) {
    $script:Failed = $true
    Write-Host "FAIL firstClose.nonZeroExit exitCode=$firstExitCode"
}

# 主阶段数据库只读探针：12 条工作副本 / 4 个创建组 / 9 条成员关系。
# T104-01：先验证实际数据库文件及其全部祖先，再创建证据目录并验证其身份。
$dbIdentityAfterMain = Assert-UatDatabasePathStillSafe -Stage 'after main app close (before evidence dir)'
New-Item -ItemType Directory -Force -Path $script:EvidenceDir | Out-Null
[void](Assert-UatEvidenceDirStillSafe -Stage 'after creating UAT evidence dir')
$probeAfterMain = Invoke-DbProbe -PythonPath $pythonCommand.Source -ProbeScript $probeScript -DatabasePath $databasePath -Stage 'after-main' -OutputDir $outputFull
Add-ProbeCommonChecks -Prefix 'dbProbe.afterMain' -Probe $probeAfterMain.Probe
if ($null -ne $probeAfterMain.Probe) {
    $probe = $probeAfterMain.Probe
    Add-DbCheck -Name 'dbProbe.afterMain.workItems14' -Pass ([int]$probe.work_items_total -eq 14) -Detail ('work_items=' + [string]$probe.work_items_total)
    Add-DbCheck -Name 'dbProbe.afterMain.pending14' -Pass ([int]$probe.work_items_pending -eq 14) -Detail ('pending=' + [string]$probe.work_items_pending)
    Add-DbCheck -Name 'dbProbe.afterMain.unassigned1' -Pass ([int]$probe.work_items_null_project -eq 1) -Detail ('null_project=' + [string]$probe.work_items_null_project)
    Add-DbCheck -Name 'dbProbe.afterMain.archivedLink1' -Pass ([int]$probe.work_items_linked_archived -eq 1) -Detail ('linked_archived=' + [string]$probe.work_items_linked_archived)
    Add-DbCheck -Name 'dbProbe.afterMain.linkedActive12' -Pass ([int]$probe.work_items_linked_active -eq 12) -Detail ('linked_active=' + [string]$probe.work_items_linked_active)
    Add-DbCheck -Name 'dbProbe.afterMain.projects4Archived1' -Pass ([int]$probe.projects_total -eq 4 -and [int]$probe.projects_archived -eq 1) -Detail ('projects=' + [string]$probe.projects_total + ' archived=' + [string]$probe.projects_archived)
    Add-DbCheck -Name 'dbProbe.afterMain.creationGroups5' -Pass ([int]$probe.creation_groups_total -eq 5) -Detail ('groups=' + [string]$probe.creation_groups_total)
    Add-DbCheck -Name 'dbProbe.afterMain.members11' -Pass ([int]$probe.creation_group_members_total -eq 11) -Detail ('members=' + [string]$probe.creation_group_members_total)
    $histogram = $probe.creation_group_size_histogram
    Add-DbCheck -Name 'dbProbe.afterMain.groupSizeHistogram' -Pass ([int]$histogram.'2' -eq 4 -and [int]$histogram.'3' -eq 1) -Detail ($histogram | ConvertTo-Json -Compress)
}

# ---------------------------------------------------------------------------
# 阶段 2：原子回滚故障注入（真实 SQLite TRIGGER，仅 UAT 数据库）
# ---------------------------------------------------------------------------
$prerequisite = Read-JsonFile $prerequisitePath
$projectCId = $null
if ($null -ne $prerequisite -and $null -ne $prerequisite.projects -and $null -ne $prerequisite.projects.C) {
    $projectCId = [string]$prerequisite.projects.C.id
}
if ([string]::IsNullOrWhiteSpace($projectCId)) {
    Write-Host 'FAIL fault.projectCIdMissing — prerequisite JSON does not contain project C id'
    $script:Failed = $true
}
else {
    # T104-01 顺序：先验证实际数据库路径与身份，再执行故障注入；
    # 注入后、启动应用前、应用关闭后、移除后都重新验证路径身份。
    $dbIdentityBeforeFault = Assert-UatDatabasePathStillSafe -Stage 'before fault install'
    Write-Host "--- Installing atomic-rollback fault trigger for project C ($projectCId) ---"
    $installExit = Invoke-FaultControl -PythonPath $pythonCommand.Source -ControlScript $controlScript -Action 'install' -DatabasePath $databasePath -ProjectId $projectCId
    if ($installExit -ne 0) {
        $script:Failed = $true
        Write-Host "FAIL fault.installExit=$installExit"
    }
    $dbIdentityAfterInstall = Assert-UatDatabasePathStillSafe -Stage 'after fault install before app start'
    Assert-SameDatabaseIdentity -Before $dbIdentityBeforeFault -After $dbIdentityAfterInstall -Stage 'after fault install'

    $faultPort = Get-FreeCdpPort
    Assert-UatOutputDirStillSafe -Directory $appDir -Stage 'before fault-phase app start (application copy)'
    [void](Assert-UatDatabasePathStillSafe -Stage 'before fault-phase app start (database write)')
    $second = Start-ReleaseApp -AppExe $appExe -WorkingDirectory $appDir -DebugPort $faultPort -DataRoot (Join-Path $appDir 'data') -Database $databasePath
    if ($second.Hwnd -eq [IntPtr]::Zero) {
        $script:Failed = $true
        Write-Host "FAIL fault.mainWindowMissing (exited=$($second.Process.HasExited))"
        if (-not $second.Process.HasExited) { try { $second.Process.Kill() } catch { } }
    }
    else {
        Start-Sleep -Seconds 1
        try {
            & node (Join-Path $repoRoot 'scripts\verify\inspect-t1-04-fault.mjs') $faultPort $outputFull $prerequisitePath
            $faultExit = $LASTEXITCODE
            if ($faultExit -ne 0) { $script:Failed = $true }
        }
        finally {
            $faultCloseExitCode = Close-ReleaseApp -Process $second.Process -DebugPort $faultPort -DataRoot (Join-Path $appDir 'data') -Database $databasePath -Hwnd $second.Hwnd
            if ($null -eq $faultCloseExitCode) {
                $script:Failed = $true
                Write-Host 'FAIL faultClose.processDidNotExit'
            }
        }
        if ($faultCloseExitCode -ne 0) {
            $script:Failed = $true
            Write-Host "FAIL faultClose.nonZeroExit exitCode=$faultCloseExitCode"
        }
    }

    $dbIdentityAfterFaultApp = Assert-UatDatabasePathStillSafe -Stage 'after fault app close before trigger removal'
    Assert-SameDatabaseIdentity -Before $dbIdentityBeforeFault -After $dbIdentityAfterFaultApp -Stage 'after fault app close'

    $removeExit = Invoke-FaultControl -PythonPath $pythonCommand.Source -ControlScript $controlScript -Action 'remove' -DatabasePath $databasePath -ProjectId ''
    if ($removeExit -ne 0) {
        $script:Failed = $true
        Write-Host "FAIL fault.removeExit=$removeExit"
    }
    $dbIdentityAfterRemove = Assert-UatDatabasePathStillSafe -Stage 'after fault trigger removal before probe'
    Assert-SameDatabaseIdentity -Before $dbIdentityBeforeFault -After $dbIdentityAfterRemove -Stage 'after fault trigger removal'

    $probeAfterFault = Invoke-DbProbe -PythonPath $pythonCommand.Source -ProbeScript $probeScript -DatabasePath $databasePath -Stage 'after-fault' -OutputDir $outputFull
    Add-ProbeCommonChecks -Prefix 'dbProbe.afterFault' -Probe $probeAfterFault.Probe
    if ($null -ne $probeAfterFault.Probe) {
        $faultProbe = $probeAfterFault.Probe
        Add-DbCheck -Name 'dbProbe.afterFault.workItemsStill14' -Pass ([int]$faultProbe.work_items_total -eq 14) -Detail ('work_items=' + [string]$faultProbe.work_items_total)
        Add-DbCheck -Name 'dbProbe.afterFault.creationGroupsStill5' -Pass ([int]$faultProbe.creation_groups_total -eq 5) -Detail ('groups=' + [string]$faultProbe.creation_groups_total)
        Add-DbCheck -Name 'dbProbe.afterFault.membersStill11' -Pass ([int]$faultProbe.creation_group_members_total -eq 11) -Detail ('members=' + [string]$faultProbe.creation_group_members_total)
        $faultHistogram = $faultProbe.creation_group_size_histogram
        Add-DbCheck -Name 'dbProbe.afterFault.noFaultBatchResidue' -Pass ([int]$faultProbe.work_items_total -eq 14 -and [int]$faultProbe.creation_groups_total -eq 5 -and [int]$faultProbe.creation_group_members_total -eq 11 -and [int]$faultHistogram.'2' -eq 4 -and [int]$faultHistogram.'3' -eq 1) -Detail ('work_items=' + [string]$faultProbe.work_items_total + ' groups=' + [string]$faultProbe.creation_groups_total + ' members=' + [string]$faultProbe.creation_group_members_total)
    }
}

# ---------------------------------------------------------------------------
# 阶段 3：重启持久化 + 重启后批量创建
# ---------------------------------------------------------------------------
if (-not (Test-Path $prerequisitePath -PathType Leaf)) {
    $script:Failed = $true
    Write-Host 'FAIL persistence.prerequisiteMissing — main check did not write t1-04-prerequisite.json'
}
else {
    $persistPort = Get-FreeCdpPort
    Write-Host "--- Restarting Release (port $persistPort) for persistence checks ---"
    Assert-UatOutputDirStillSafe -Directory $appDir -Stage 'before persistence-phase app start (application copy)'
    $dbIdentityBeforeRestart = Assert-UatDatabasePathStillSafe -Stage 'before persistence-phase app start (database write)'
    $third = Start-ReleaseApp -AppExe $appExe -WorkingDirectory $appDir -DebugPort $persistPort -DataRoot (Join-Path $appDir 'data') -Database $databasePath
    if ($third.Hwnd -eq [IntPtr]::Zero) {
        $script:Failed = $true
        Write-Host "FAIL persistence.restartMainWindowMissing (exited=$($third.Process.HasExited))"
        if (-not $third.Process.HasExited) { try { $third.Process.Kill() } catch { } }
    }
    else {
        Start-Sleep -Seconds 1
        try {
            & node (Join-Path $repoRoot 'scripts\verify\inspect-t1-04-persistence.mjs') $persistPort $outputFull $prerequisitePath
            $persistExit = $LASTEXITCODE
            if ($persistExit -ne 0) { $script:Failed = $true }
        }
        finally {
            $persistCloseExitCode = Close-ReleaseApp -Process $third.Process -DebugPort $persistPort -DataRoot (Join-Path $appDir 'data') -Database $databasePath -Hwnd $third.Hwnd
            if ($null -eq $persistCloseExitCode) {
                $script:Failed = $true
                Write-Host 'FAIL persistenceClose.processDidNotExit'
            }
        }
        if ($persistCloseExitCode -ne 0) {
            $script:Failed = $true
            Write-Host "FAIL persistenceClose.nonZeroExit exitCode=$persistCloseExitCode"
        }

        $dbIdentityAfterRestartApp = Assert-UatDatabasePathStillSafe -Stage 'after persistence app close before probe'
        Assert-SameDatabaseIdentity -Before $dbIdentityBeforeRestart -After $dbIdentityAfterRestartApp -Stage 'after persistence app close'

        $probeAfterRestart = Invoke-DbProbe -PythonPath $pythonCommand.Source -ProbeScript $probeScript -DatabasePath $databasePath -Stage 'after-restart' -OutputDir $outputFull
        Add-ProbeCommonChecks -Prefix 'dbProbe.afterRestart' -Probe $probeAfterRestart.Probe
        if ($null -ne $probeAfterRestart.Probe) {
            $restartProbe = $probeAfterRestart.Probe
            Add-DbCheck -Name 'dbProbe.afterRestart.workItems16' -Pass ([int]$restartProbe.work_items_total -eq 16) -Detail ('work_items=' + [string]$restartProbe.work_items_total)
            Add-DbCheck -Name 'dbProbe.afterRestart.pending16' -Pass ([int]$restartProbe.work_items_pending -eq 16) -Detail ('pending=' + [string]$restartProbe.work_items_pending)
            Add-DbCheck -Name 'dbProbe.afterRestart.creationGroups6' -Pass ([int]$restartProbe.creation_groups_total -eq 6) -Detail ('groups=' + [string]$restartProbe.creation_groups_total)
            Add-DbCheck -Name 'dbProbe.afterRestart.members13' -Pass ([int]$restartProbe.creation_group_members_total -eq 13) -Detail ('members=' + [string]$restartProbe.creation_group_members_total)
            $restartHistogram = $restartProbe.creation_group_size_histogram
            Add-DbCheck -Name 'dbProbe.afterRestart.groupSizeHistogram' -Pass ([int]$restartHistogram.'2' -eq 5 -and [int]$restartHistogram.'3' -eq 1) -Detail ($restartHistogram | ConvertTo-Json -Compress)
            Add-DbCheck -Name 'dbProbe.afterRestart.newBatchPersisted' -Pass ([int]$restartProbe.work_items_total -eq 16 -and [int]$restartProbe.creation_groups_total -eq 6 -and [int]$restartProbe.creation_group_members_total -eq 13 -and [int]$restartHistogram.'2' -eq 5) -Detail ('work_items=' + [string]$restartProbe.work_items_total + ' groups=' + [string]$restartProbe.creation_groups_total + ' members=' + [string]$restartProbe.creation_group_members_total)
            Add-DbCheck -Name 'dbProbe.afterRestart.noArchivedLinkLost' -Pass ([int]$restartProbe.work_items_linked_archived -eq 1) -Detail ('linked_archived=' + [string]$restartProbe.work_items_linked_archived)
        }
    }
}

# ---------------------------------------------------------------------------
# 汇总机器可读证据
# ---------------------------------------------------------------------------
$mainEvidence = Read-JsonFile (Join-Path $outputFull 't1-04-ui-evidence.json')
$minWindowEvidence = Read-JsonFile (Join-Path $outputFull 't1-04-min-window-evidence.json')
$faultEvidence = Read-JsonFile (Join-Path $outputFull 't1-04-fault-evidence.json')
$persistenceEvidence = Read-JsonFile (Join-Path $outputFull 't1-04-persistence-evidence.json')

function Get-CheckCount($Evidence) {
    if ($null -ne $Evidence -and $null -ne $Evidence.checks) { return @($Evidence.checks).Count }
    return $null
}
function Get-FailedCount($Evidence) {
    if ($null -ne $Evidence -and $null -ne $Evidence.failed) { return @($Evidence.failed).Count }
    return $null
}

$mainCheckCount = Get-CheckCount $mainEvidence
$mainFailedCount = Get-FailedCount $mainEvidence
$minWindowCheckCount = Get-CheckCount $minWindowEvidence
$minWindowFailedCount = Get-FailedCount $minWindowEvidence
$faultCheckCount = Get-CheckCount $faultEvidence
$faultFailedCount = Get-FailedCount $faultEvidence
$persistenceCheckCount = Get-CheckCount $persistenceEvidence
$persistenceFailedCount = Get-FailedCount $persistenceEvidence

if ($mainExit -eq 0 -and $null -eq $mainCheckCount) { $script:Failed = $true; Write-Host 'FAIL mainUi.evidenceMissing' }
if ($minExit -eq 0 -and $null -eq $minWindowCheckCount) { $script:Failed = $true; Write-Host 'FAIL minWindow.evidenceMissing' }
if ($faultExit -eq 0 -and $null -eq $faultCheckCount) { $script:Failed = $true; Write-Host 'FAIL fault.evidenceMissing' }
if ($persistExit -eq 0 -and $null -eq $persistenceCheckCount) { $script:Failed = $true; Write-Host 'FAIL persistence.evidenceMissing' }
foreach ($failedCount in @($mainFailedCount, $minWindowFailedCount, $faultFailedCount, $persistenceFailedCount)) {
    if ($null -ne $failedCount -and $failedCount -gt 0) { $script:Failed = $true }
}

$dbFailedCount = @($script:DbChecks | Where-Object { -not $_.pass }).Count
if ($dbFailedCount -gt 0) { $script:Failed = $true }

$summary = [ordered]@{
    task                        = 'T1-04'
    generatedAt                 = (Get-Date).ToUniversalTime().ToString('o')
    exePath                     = (Get-T104DisplayPath $ExePath)
    exeSha256                   = $exeSha256
    exeSizeBytes                = $exeInfo.Length
    outputDir                   = (Get-T104DisplayPath $outputFull)
    appDir                      = (Get-T104DisplayPath $appDir)
    databasePath                = (Get-T104DisplayPath $databasePath)
    remoteDebugPort             = $Port
    mainUiCheckExitCode         = $mainExit
    mainUiCheckCount            = $mainCheckCount
    mainUiFailedCheckCount      = $mainFailedCount
    minWindowCheckExit          = $minExit
    minWindowCheckCount         = $minWindowCheckCount
    minWindowFailedCheckCount   = $minWindowFailedCount
    minWindowResizeOk           = $script:MinWindowResizeOk
    minWindowIdentityVerified   = $script:MinWindowIdentityVerified
    minWindowNative             = $script:MinWindowNative
    minWindowViewport           = $script:MinWindowViewport
    firstCloseExitCode          = $firstExitCode
    faultCheckExitCode          = $faultExit
    faultCheckCount             = $faultCheckCount
    faultFailedCheckCount       = $faultFailedCount
    faultCloseExitCode          = $faultCloseExitCode
    persistenceCheckExitCode    = $persistExit
    persistenceCheckCount       = $persistenceCheckCount
    persistenceFailedCheckCount = $persistenceFailedCount
    persistenceCloseExitCode    = $persistCloseExitCode
    dbCheckCount                = @($script:DbChecks).Count
    dbFailedCheckCount          = $dbFailedCount
    dbChecks                    = @($script:DbChecks | ForEach-Object {
        [pscustomobject]@{
            name = $_.name
            pass = $_.pass
            detail = (Get-T104SanitizedText ([string]$_.detail))
        }
    })
    evidenceDir                 = (Get-T104DisplayPath $script:EvidenceDir)
    pathGuard                   = [ordered]@{
        trustAnchorVerified                  = $true
        databasePathAndAncestorsVerified     = $true
        databaseFileReparsePointRejected     = $true
        evidenceDirectoryBoundaryVerified    = $true
        evidenceFileBoundaryVerified         = $true
        volumeIdentityVerified               = $true
        staticReparsePointsRejected          = $true
        concurrentReplacementRisk            = 'DEC-029 / Issue #2 remains deferred and unresolved'
    }
    dbProbeAfterMain            = if ($null -ne $probeAfterMain) { Get-T104DisplayPath $probeAfterMain.Path } else { $null }
    dbProbeAfterFault           = if ($null -ne $probeAfterFault) { Get-T104DisplayPath $probeAfterFault.Path } else { $null }
    dbProbeAfterRestart         = if ($null -ne $probeAfterRestart) { Get-T104DisplayPath $probeAfterRestart.Path } else { $null }
    evidenceFiles               = Get-EvidenceFileList $outputFull
    screenshots                 = @(Get-EvidenceFileList $outputFull | Where-Object { $_ -like '*.png' })
    pass                        = (-not $script:Failed)
}
$summaryPath = Join-Path $outputFull 't1-04-ui-orchestration.json'
$summary | ConvertTo-Json -Depth 8 | Set-Content -Path $summaryPath -Encoding UTF8
Write-Host "T1-04 evidence summary: $summaryPath"
Write-Host ($summary | ConvertTo-Json -Depth 8)

if ($script:Failed) { exit 1 }
Write-Host 'T1_04_RELEASE_UI_E2E=PASS'
exit 0
