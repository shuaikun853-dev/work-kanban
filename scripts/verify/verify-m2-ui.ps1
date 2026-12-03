# =============================================================================
# WorkManager M2 Debug UI/数据库端到端编排脚本（A1～A10 阶段联测）
#
# 用法：
#   powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify\verify-m2-ui.ps1
#   或：-ExePath <target\debug\workmanager.exe> -OutputDir D:\WorkManager-test-data\m2-ui-manual -Port 9360
#   最小窗口/标题栏联测：-MinWindow（默认检查脚本 scripts\verify\inspect-m2-min-window.mjs）
#
# 前置条件：
# - Debug 构建产物 `target\debug\workmanager.exe`（`npm run tauri -- build --debug --no-bundle`）；
# - `node`、系统 `python`（标准库 sqlite3）在 PATH 中；
# - `scripts\verify\inspect-m2-ui.mjs`、`inspect-m2-min-window.mjs`、`seed-m2-schema8.py`、
#   `probe-m2-db.py` 已就绪；`-MinWindow` 时最小窗口脚本必须存在；
# - 测试数据只能放在 D 盘隔离目录 D:\WorkManager-test-data\ 下，绝不写入正式目录
#   D:\WorkManager 或其他盘。
#
# 目录布局（全部在受守卫的 UAT 根目录内）：
#   <UatRoot>\app\WorkManager.exe                    复制后的 Debug EXE
#   <UatRoot>\app\data                               WORKMANAGER_TEST_PORTABLE_ROOT（数据根目录）
#   <UatRoot>\app\data\database\work.db              Debug 实例真实 SQLite 数据库
#   <UatRoot>\evidence\m2-ui.json                    首轮检查证据（A1～A7/A9/A10）
#   <UatRoot>\evidence\m2-min-window.json            最小窗口检查证据（-MinWindow）
#   <UatRoot>\evidence\m2-ui-restart.json            重启轮检查证据（A8）
#   <UatRoot>\evidence\m2-expected.json              重启轮读取的期望状态
#   <UatRoot>\evidence\m2-db-pre-upgrade.json        schema 8 升级前只读探针（A10 基线）
#   <UatRoot>\evidence\m2-db-after-main.json         首轮关闭后 schema 10 只读探针
#   <UatRoot>\evidence\m2-db-after-restart.json      重启轮关闭后只读探针
#   <UatRoot>\evidence\m2-ui-orchestration.json      编排汇总
#   <UatRoot>\*.png                                  截图（overview/today/upcoming/...）
#
# 步骤（默认模式 = schema 8 种子基线 + A10 升级合并验证）：
# 1. 路径安全：先验证专用测试根目录信任锚，再校验输出目录为专用测试根下的新目录/空目录；
# 2. 复制 Debug EXE 为 <UatRoot>\app\WorkManager.exe；
# 3. seed-m2-schema8.py 在 <app>\data 创建真实 schema 8 数据库（2 项目 / 7 事项 /
#    4 历史 / 2 子任务 / 1 创建组 2 成员）并做一次 schema 8 只读探针（A10 基线）；
# 4. 启动 Debug 实例：WORKMANAGER_TEST_PORTABLE_ROOT=<app>\data +
#    WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=<port>，等待主窗口与 CDP；
# 5. 运行 `node scripts\verify\inspect-m2-ui.mjs <port> <UatRoot> --upgrade`：
#    schema 8→10 升级验证（A10）、A1 多日期计划、A2 置顶、A3 取消置顶/完成清置顶、
#    A4 自动排序、A5 开始/切换/跳过、A6 补录与两条进度、A7 四页面、A9 标题栏普通窗口；
#    脚本最后真实点击最小化按钮（不退出）；
# 6. 编排脚本用 Win32 IsIconic 断言窗口已最小化并还原；-MinWindow 时调整到 860×640，
#    运行 inspect-m2-min-window.mjs（最小窗口布局/标题栏/对话框检查，最后真实点击关闭）；
#    非 -MinWindow 时由编排脚本发送标准关闭消息；
# 7. 断言首轮进程真实退出码为 0；运行 probe-m2-db.py 只读探针（schema 10、migrations 1～10、
#    种子数据保留、置顶/focus/每日顺序/work_logs 顺序），读取 m2-expected.json 比对期望状态；
# 8. 重启同一 UAT 目录运行 `inspect-m2-ui.mjs --restart`（A8 持久化，最后真实点击关闭）；
# 断言进程退出码 0，再次运行只读探针比对；
# 9. 输出机器可读汇总 <UatRoot>\evidence\m2-ui-orchestration.json。
#
# 安全约束（复用 T1-03/T1-04 已验证设施）：
# - 测试根信任锚与 Windows 原生句柄重解析点/最终路径/卷身份校验；输出目录、数据库文件
#   及其全部祖先、证据目录/证据文件在关键写操作前重复校验；身份无法确认时 fail-closed；
# - 证据写入只允许 <UatRoot>\evidence\ 的直接 .json 子文件；截图只允许 <UatRoot> 的直接
#   .png 子文件且目标不存在；
# - 只使用虚构测试数据；不删除/覆盖正式目录或其他证据目录；
# - 路径检查与后续文件操作之间仍存在 TOCTOU 窗口，按 DEC-029 / Issue #2 延期，本脚本
#   不宣称已消除。
#
# 退出码约定：0 = 全部通过（允许显式记录的 SKIP/INFO）；1 = 存在 FAIL；2 = 前置条件不满足
# （EXE / node / python / 校验脚本缺失、输出目录非法、种子写入失败、应用无法启动、CDP 不可用）。
# =============================================================================

[CmdletBinding()]
param(
    [string]$ExePath = '',
    [string]$OutputDir = '',
    [int]$Port = 9360,
    [switch]$MinWindow,
    [string]$MinWindowScript = ''
)

$ErrorActionPreference = 'Stop'
$script:Failed = $false
$script:DbChecks = New-Object System.Collections.ArrayList
$script:EvidenceDir = $null
$script:MinWindowResizeOk = $null

# T1-04 路径安全模块：复用 T1-03 原生句柄校验 + T1-04 数据库/证据边界。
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
    if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) { return $null }
    try {
        return (Get-Content -LiteralPath $Path -Raw -Encoding UTF8 | ConvertFrom-Json)
    }
    catch {
        return $null
    }
}

function Get-EvidenceFileList([string]$Directory) {
    if (-not (Test-Path -LiteralPath $Directory)) { return @() }
    return @(Get-ChildItem -LiteralPath $Directory -File | Sort-Object Name | Select-Object -ExpandProperty Name)
}

function Add-DbCheck([string]$Name, [bool]$Pass, [string]$Detail) {
    [void]$script:DbChecks.Add([pscustomobject]@{ name = $Name; pass = $Pass; detail = $Detail })
    if ($Pass) {
        Write-Host "PASS $Name - $Detail"
    }
    else {
        $script:Failed = $true
        Write-Host "FAIL $Name - $Detail"
    }
}

function Initialize-Win32Window {
    if (-not ('Win32Window' -as [type])) {
        Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class Win32Window {
    [DllImport("user32.dll", SetLastError=true)]
    public static extern bool SetWindowPos(IntPtr hWnd, IntPtr hWndInsertAfter, int X, int Y, int cx, int cy, uint uFlags);
    [DllImport("user32.dll", SetLastError=true)]
    public static extern bool GetWindowRect(IntPtr hWnd, out RECT lpRect);
    [DllImport("user32.dll", SetLastError=true)]
    public static extern bool ShowWindow(IntPtr hWnd, int nCmdShow);
    [DllImport("user32.dll", SetLastError=true)]
    public static extern bool SetForegroundWindow(IntPtr hWnd);
    [DllImport("user32.dll", SetLastError=true)]
    public static extern bool IsIconic(IntPtr hWnd);
    [DllImport("user32.dll", SetLastError=true)]
    public static extern bool PostMessage(IntPtr hWnd, uint msg, IntPtr wParam, IntPtr lParam);
    [DllImport("user32.dll", SetLastError=true)]
    public static extern bool EnumWindows(EnumWindowsProc lpEnumFunc, IntPtr lParam);
    [DllImport("user32.dll", SetLastError=true)]
    public static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint lpdwProcessId);
    [DllImport("user32.dll", CharSet=CharSet.Unicode, SetLastError=true)]
    public static extern int GetWindowText(IntPtr hWnd, StringBuilder lpString, int nMaxCount);
    [DllImport("user32.dll", SetLastError=true)]
    public static extern bool IsWindowVisible(IntPtr hWnd);
    public delegate bool EnumWindowsProc(IntPtr hWnd, IntPtr lParam);
    [StructLayout(LayoutKind.Sequential)]
    public struct RECT { public int Left; public int Top; public int Right; public int Bottom; }

    /// <summary>按进程 + 可见 + 标题 + 尺寸查找真实应用主窗口，排除 Debug 控制台/16x16 辅助窗口。</summary>
    public static IntPtr FindVisibleMainWindow(uint targetPid, string expectedTitle, int minWidth, int minHeight) {
        IntPtr found = IntPtr.Zero;
        EnumWindows(delegate(IntPtr hWnd, IntPtr lParam) {
            uint pid;
            GetWindowThreadProcessId(hWnd, out pid);
            if (pid != targetPid || !IsWindowVisible(hWnd)) {
                return true;
            }
            StringBuilder title = new StringBuilder(256);
            GetWindowText(hWnd, title, 256);
            if (title.ToString() != expectedTitle) {
                return true;
            }
            RECT rect;
            if (!GetWindowRect(hWnd, out rect)) {
                return true;
            }
            if (rect.Right - rect.Left < minWidth || rect.Bottom - rect.Top < minHeight) {
                return true;
            }
            found = hWnd;
            return false;
        }, IntPtr.Zero);
        return found;
    }
}
"@
    }
}

function Get-AppMainWindowHandle([System.Diagnostics.Process]$Process, [int]$TimeoutSeconds = 40) {
    Initialize-Win32Window
    $deadline = (Get-Date).AddSeconds($TimeoutSeconds)
    while ((Get-Date) -lt $deadline) {
        try { $Process.Refresh() } catch { return [IntPtr]::Zero }
        if ($Process.HasExited) { return [IntPtr]::Zero }
        $candidate = [Win32Window]::FindVisibleMainWindow([uint32]$Process.Id, 'WorkManager', 400, 300)
        if ($candidate -ne [IntPtr]::Zero) {
            return $candidate
        }
        Start-Sleep -Milliseconds 250
    }
    return [IntPtr]::Zero
}

function Wait-MainWindow([System.Diagnostics.Process]$Process, [int]$TimeoutSeconds) {
    # Debug 构建的进程还带有控制台窗口（标题为 EXE 路径）和 16x16 辅助窗口，
    # Process.MainWindowHandle 可能指向它们；这里按标题 “WorkManager” + 可见 + 尺寸查找真实应用窗口。
    $hwnd = Get-AppMainWindowHandle -Process $Process -TimeoutSeconds $TimeoutSeconds
    if ($hwnd -ne [IntPtr]::Zero) {
        Initialize-Win32Window
        $rect = New-Object Win32Window+RECT
        [void][Win32Window]::GetWindowRect($hwnd, [ref]$rect)
        Write-Host ("main window found: hwnd=$hwnd rect={0}x{1}" -f ($rect.Right - $rect.Left), ($rect.Bottom - $rect.Top))
    }
    return $hwnd
}

function Wait-CdpEndpoint([int]$DebugPort, [int]$TimeoutSeconds) {
    $deadline = (Get-Date).AddSeconds($TimeoutSeconds)
    $url = 'http://127.0.0.1:' + $DebugPort + '/json/version'
    while ((Get-Date) -lt $deadline) {
        try {
            $response = Invoke-WebRequest -UseBasicParsing -Uri $url -TimeoutSec 2
            if ($null -ne $response -and $response.StatusCode -eq 200) {
                return $true
            }
        }
        catch {
            # CDP 端口尚未就绪；继续等待，不伪造成功。
        }
        Start-Sleep -Milliseconds 300
    }
    return $false
}

function Start-M2App([string]$AppExe, [string]$WorkingDirectory, [string]$DataRoot, [int]$DebugPort) {
    $env:WORKMANAGER_TEST_PORTABLE_ROOT = $DataRoot
    $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--remote-debugging-port=$DebugPort"
    try {
        $process = Start-Process -FilePath $AppExe -WorkingDirectory $WorkingDirectory -PassThru
    }
    finally {
        Remove-Item Env:WORKMANAGER_TEST_PORTABLE_ROOT -ErrorAction SilentlyContinue
        Remove-Item Env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS -ErrorAction SilentlyContinue
    }
    $hwnd = Wait-MainWindow -Process $process -TimeoutSeconds 40
    return [pscustomobject]@{ Process = $process; Hwnd = $hwnd }
}

function Set-WindowSize([IntPtr]$Hwnd, [int]$Width, [int]$Height) {
    Initialize-Win32Window
    $SWP_NOZORDER = 0x0004
    $SWP_SHOWWINDOW = 0x0040
    $SW_RESTORE = 9
    # WebView2 在窗口被遮挡/后台时可能延迟布局传播；先恢复并激活真实窗口再调整尺寸。
    [void][Win32Window]::ShowWindow($Hwnd, $SW_RESTORE)
    [void][Win32Window]::SetForegroundWindow($Hwnd)
    Start-Sleep -Milliseconds 400
    for ($attempt = 0; $attempt -lt 8; $attempt++) {
        $ok = [Win32Window]::SetWindowPos($Hwnd, [IntPtr]::Zero, 40, 40, $Width, $Height, ($SWP_NOZORDER -bor $SWP_SHOWWINDOW))
        Start-Sleep -Milliseconds 300
        if ($ok) {
            $rect = New-Object Win32Window+RECT
            [void][Win32Window]::GetWindowRect($Hwnd, [ref]$rect)
            $actualWidth = $rect.Right - $rect.Left
            $actualHeight = $rect.Bottom - $rect.Top
            if ([Math]::Abs($actualWidth - $Width) -le 4 -and [Math]::Abs($actualHeight - $Height) -le 4) {
                # 最小化/还原动画或 Tauri 恢复逻辑可能在稍后覆盖第一次尺寸；等待后复验稳定才返回成功。
                Start-Sleep -Milliseconds 1200
                $stable = New-Object Win32Window+RECT
                [void][Win32Window]::GetWindowRect($Hwnd, [ref]$stable)
                $stableWidth = $stable.Right - $stable.Left
                $stableHeight = $stable.Bottom - $stable.Top
                if ([Math]::Abs($stableWidth - $Width) -le 4 -and [Math]::Abs($stableHeight - $Height) -le 4) {
                    Write-Host ("min window resize verified (stable): {0}x{1} (attempt={2})" -f $stableWidth, $stableHeight, $attempt)
                    return $true
                }
                Write-Host ("min window resize not stable: {0}x{1} after initial {2}x{3}" -f $stableWidth, $stableHeight, $actualWidth, $actualHeight)
            }
            else {
                Write-Host ("min window resize attempt {0}: got {1}x{2}" -f $attempt, $actualWidth, $actualHeight)
            }
        }
        else {
            Write-Host ("min window resize attempt {0}: SetWindowPos returned false" -f $attempt)
        }
        Start-Sleep -Milliseconds 300
    }
    return $false
}

function Test-MainWindowMinimized([IntPtr]$Hwnd, [int]$TimeoutMs = 6000) {
    Initialize-Win32Window
    # 最小化是异步 UI 操作：真实点击后短暂轮询 IsIconic，避免把动画时序当成失败。
    $deadline = (Get-Date).AddMilliseconds($TimeoutMs)
    $last = $false
    while ((Get-Date) -lt $deadline) {
        $last = [Win32Window]::IsIconic($Hwnd)
        if ($last) {
            return $true
        }
        Start-Sleep -Milliseconds 200
    }
    return $last
}

function Wait-WindowRestored([IntPtr]$Hwnd, [int]$TimeoutMs = 10000) {
    Initialize-Win32Window
    $deadline = (Get-Date).AddMilliseconds($TimeoutMs)
    $SW_RESTORE = 9
    while ((Get-Date) -lt $deadline) {
        if ([Win32Window]::IsIconic($Hwnd)) {
            [void][Win32Window]::ShowWindow($Hwnd, $SW_RESTORE)
            Start-Sleep -Milliseconds 300
            continue
        }
        $first = New-Object Win32Window+RECT
        [void][Win32Window]::GetWindowRect($Hwnd, [ref]$first)
        Start-Sleep -Milliseconds 300
        $second = New-Object Win32Window+RECT
        [void][Win32Window]::GetWindowRect($Hwnd, [ref]$second)
        $stableWidth = $second.Right - $second.Left
        $stableHeight = $second.Bottom - $second.Top
        $rectSane = $stableWidth -ge 400 -and $stableHeight -ge 300
        $rectStable = ($first.Left -eq $second.Left) -and ($first.Top -eq $second.Top) -and ($first.Right -eq $second.Right) -and ($first.Bottom -eq $second.Bottom)
        if ($rectStable -and $rectSane) {
            Write-Host ("window restored and rect stable: {0}x{1}" -f $stableWidth, $stableHeight)
            return $true
        }
    }
    return $false
}

function Restore-MainWindow([IntPtr]$Hwnd) {
    Initialize-Win32Window
    $SW_RESTORE = 9
    [void][Win32Window]::ShowWindow($Hwnd, $SW_RESTORE)
    [void][Win32Window]::SetForegroundWindow($Hwnd)
    [void](Wait-WindowRestored -Hwnd $Hwnd -TimeoutMs 10000)
}

function Close-M2App([System.Diagnostics.Process]$Process, [int]$DebugPort = 0, [string]$CloseHelperScript = '', [IntPtr]$Hwnd = [IntPtr]::Zero) {
    if (-not $Process.HasExited) {
        # 首轮检查脚本若未自行点击真实关闭按钮，这里先向真实应用窗口发送 WM_CLOSE；
        # 两次尝试后仍未退出时，再通过 CDP 真实点击标题栏关闭按钮兜底，
        # 仍不退出才判失败；绝不用强制结束进程制造“正常退出”。
        Initialize-Win32Window
        if ($Hwnd -ne [IntPtr]::Zero) {
            [void][Win32Window]::PostMessage($Hwnd, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero)
        }
        else {
            try { [void]$Process.CloseMainWindow() } catch { }
        }
        if (-not $Process.WaitForExit(10000)) {
            Start-Sleep -Milliseconds 500
            if ($Hwnd -ne [IntPtr]::Zero) {
                [void][Win32Window]::PostMessage($Hwnd, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero)
            }
            else {
                try { [void]$Process.CloseMainWindow() } catch { }
            }
            if (-not $Process.WaitForExit(10000)) {
                if ($DebugPort -gt 0 -and -not [string]::IsNullOrWhiteSpace($CloseHelperScript) -and (Test-Path -LiteralPath $CloseHelperScript -PathType Leaf)) {
                    Write-Host ("INFO close fallback via CDP real click (port=" + $DebugPort + ")")
                    & node $CloseHelperScript $DebugPort | Out-Null
                    if ($Process.WaitForExit(15000)) {
                        return $Process.ExitCode
                    }
                }
                try { $Process.Kill() } catch { }
                try { $Process.WaitForExit(5000) | Out-Null } catch { }
                return $null
            }
        }
    }
    return $Process.ExitCode
}

function Invoke-DbProbe([string]$PythonPath, [string]$ProbeScript, [string]$Stage) {
    $probePath = Join-Path $script:EvidenceDir ('m2-db-' + $Stage + '.json')
    [void](Assert-UatDatabasePathStillSafe -Stage ('before database probe ' + $Stage))
    Assert-UatEvidenceFileStillSafe -Path $probePath -Stage ('before database probe ' + $Stage)
    if (Test-Path -LiteralPath $probePath) {
        Remove-Item -LiteralPath $probePath -Force
    }
    # Python 直接以 UTF-8 写 JSON 文件，避开 PowerShell 5.1 原生命令 stdout 解码差异。
    & $PythonPath -X utf8 $ProbeScript $databasePath --output $probePath --evidence-dir $script:EvidenceDir | Out-Null
    $exitCode = $LASTEXITCODE
    [void](Assert-UatDatabasePathStillSafe -Stage ('after database probe ' + $Stage))
    $probe = $null
    if (Test-Path -LiteralPath $probePath -PathType Leaf) {
        $probe = Read-JsonFile $probePath
    }
    return [pscustomobject]@{ ExitCode = $exitCode; Probe = $probe; Path = $probePath }
}

function Add-ProbeBaseChecks([string]$Prefix, $Probe, [int]$ExpectedSchemaVersion, [bool]$ExpectWal = $true) {
    Add-DbCheck -Name ($Prefix + '.readable') -Pass ($null -ne $Probe) -Detail 'probe JSON readable'
    if ($null -eq $Probe) { return }
    Add-DbCheck -Name ($Prefix + '.statusOk') -Pass ([string]$Probe.status -eq 'ok' -and [string]$Probe.scope -eq 'uat') -Detail ('status=' + [string]$Probe.status + ' scope=' + [string]$Probe.scope)
    Add-DbCheck -Name ($Prefix + '.schemaVersion') -Pass ([int]$Probe.schema_version -eq $ExpectedSchemaVersion) -Detail ('schema_version=' + [string]$Probe.schema_version + ' expected=' + [string]$ExpectedSchemaVersion)
    Add-DbCheck -Name ($Prefix + '.integrityOk') -Pass ([string]$Probe.integrity_check -eq 'ok') -Detail ([string]$Probe.integrity_check)
    if ($ExpectWal) {
        Add-DbCheck -Name ($Prefix + '.journalModeWal') -Pass ([string]$Probe.journal_mode -eq 'wal') -Detail ('journal_mode=' + [string]$Probe.journal_mode)
    }
    else {
        Add-DbCheck -Name ($Prefix + '.journalModePresent') -Pass (-not [string]::IsNullOrWhiteSpace([string]$Probe.journal_mode)) -Detail ('journal_mode=' + [string]$Probe.journal_mode)
    }
    Add-DbCheck -Name ($Prefix + '.foreignKeyViolationsZero') -Pass ([int]$Probe.foreign_key_violations -eq 0) -Detail ('violations=' + [string]$Probe.foreign_key_violations)
    $versions = @($Probe.schema_migrations.versions)
    $names = @($Probe.schema_migrations.names)
    $migrationOk = ($versions.Count -eq $ExpectedSchemaVersion -and $names.Count -eq $ExpectedSchemaVersion)
    if ($migrationOk) {
        for ($index = 0; $index -lt $ExpectedSchemaVersion; $index++) {
            if ([int]$versions[$index] -ne ($index + 1)) { $migrationOk = $false }
        }
    }
    Add-DbCheck -Name ($Prefix + '.migrationsContiguous') -Pass $migrationOk -Detail (($versions -join ',') + ' names=' + ($names.Count))
    if ($ExpectedSchemaVersion -eq 10) {
        Add-DbCheck -Name ($Prefix + '.m2TablesPresent') -Pass ([bool]$Probe.tables.m2_tables_present -eq $true) -Detail ('m2_tables_present=' + [string]$Probe.tables.m2_tables_present)
    }
}

function Add-ProbeSeedPreservationChecks([string]$Prefix, $Probe, $PreProbe) {
    if ($null -eq $Probe -or $null -eq $PreProbe) {
        Add-DbCheck -Name ($Prefix + '.seedBaselineAvailable') -Pass $false -Detail '缺少升级前 schema 8 探针，无法比对种子数据保留'
        return
    }
    $pre = $PreProbe.schema8
    Add-DbCheck -Name ($Prefix + '.workItemsPreserved') -Pass ([int]$Probe.schema8.work_items.total -eq [int]$pre.work_items.total) -Detail ('after=' + [string]$Probe.schema8.work_items.total + ' before=' + [string]$pre.work_items.total)
    # 种子历史行必须原样保留；M2 会追加 planned/started/switched/completed 事件，因此只比较
    # 原有事件类型计数不减少，不比较历史总行数（总行数会因新业务事件增加）。
    $preHistory = $pre.work_item_history.event_type_counts
    $afterHistory = $Probe.schema8.work_item_history.event_type_counts
    $historyPreserved = ([int]$afterHistory.completed -ge [int]$preHistory.completed) -and ([int]$afterHistory.abandoned -eq [int]$preHistory.abandoned) -and ([int]$afterHistory.restored -eq [int]$preHistory.restored)
    Add-DbCheck -Name ($Prefix + '.historyPreserved') -Pass $historyPreserved -Detail ('after=' + ($afterHistory | ConvertTo-Json -Compress) + ' before=' + ($preHistory | ConvertTo-Json -Compress))
    Add-DbCheck -Name ($Prefix + '.projectsPreserved') -Pass ([int]$Probe.schema8.projects.total -eq [int]$pre.projects.total -and [int]$Probe.schema8.projects.archived -eq [int]$pre.projects.archived) -Detail ('after=' + [string]$Probe.schema8.projects.total + ' before=' + [string]$pre.projects.total)
    Add-DbCheck -Name ($Prefix + '.subtasksPreserved') -Pass ([int]$Probe.schema8.subtasks.total -eq [int]$pre.subtasks.total -and [int]$Probe.schema8.subtasks.completed -eq [int]$pre.subtasks.completed) -Detail ('after=' + [string]$Probe.schema8.subtasks.total + '/' + [string]$Probe.schema8.subtasks.completed + ' before=' + [string]$pre.subtasks.total + '/' + [string]$pre.subtasks.completed)
    Add-DbCheck -Name ($Prefix + '.creationGroupsPreserved') -Pass ([int]$Probe.schema8.creation_groups.total -eq [int]$pre.creation_groups.total -and [int]$Probe.schema8.creation_groups.members_total -eq [int]$pre.creation_groups.members_total) -Detail ('after=' + [string]$Probe.schema8.creation_groups.total + '/' + [string]$Probe.schema8.creation_groups.members_total + ' before=' + [string]$pre.creation_groups.total + '/' + [string]$pre.creation_groups.members_total)
    # M2 编辑截止日期等非空字段只会增加非空计数，不得减少种子已有字段值。
    $scoredPreserved = ([int]$Probe.schema8.work_items.with_importance -ge [int]$pre.work_items.with_importance) -and ([int]$Probe.schema8.work_items.with_due_date -ge [int]$pre.work_items.with_due_date) -and ([int]$Probe.schema8.work_items.with_work_link -ge [int]$pre.work_items.with_work_link)
    Add-DbCheck -Name ($Prefix + '.scoredFieldsPreserved') -Pass $scoredPreserved -Detail ('importance=' + [string]$Probe.schema8.work_items.with_importance + ' due=' + [string]$Probe.schema8.work_items.with_due_date + ' link=' + [string]$Probe.schema8.work_items.with_work_link + ' before importance/due/link=' + [string]$pre.work_items.with_importance + '/' + [string]$pre.work_items.with_due_date + '/' + [string]$pre.work_items.with_work_link)
}

function Add-ProbeM2Checks([string]$Prefix, $Probe, $Expected) {
    if ($null -eq $Probe -or $null -eq $Probe.m2) {
        Add-DbCheck -Name ($Prefix + '.m2DataReadable') -Pass $false -Detail 'probe 缺少 m2 数据区'
        return
    }
    $m2 = $Probe.m2
    $expectedAvailable = $null -ne $Expected
    Add-DbCheck -Name ($Prefix + '.expectedAvailable') -Pass $expectedAvailable -Detail 'm2-expected.json readable'

    $lifecycle = $Probe.schema8.work_items.lifecycle_counts
    $lifecycleOk = $false
    if ($expectedAvailable) {
        $lifecycleOk = [int]$lifecycle.pending -eq [int]$Expected.lifecycleCounts.pending -and
            [int]$lifecycle.not_started -eq [int]$Expected.lifecycleCounts.not_started -and
            [int]$lifecycle.in_progress -eq [int]$Expected.lifecycleCounts.in_progress -and
            [int]$lifecycle.completed -eq [int]$Expected.lifecycleCounts.completed -and
            [int]$lifecycle.abandoned -eq [int]$Expected.lifecycleCounts.abandoned
    }
    Add-DbCheck -Name ($Prefix + '.lifecycleCounts') -Pass $lifecycleOk -Detail (($lifecycle | ConvertTo-Json -Compress))

    $expectedPinned = @()
    if ($expectedAvailable) {
        $expectedPinned = @($Expected.pinned | ForEach-Object { [string]$_.id + ':' + [string]$_.rank })
    }
    $actualPinned = @($m2.pinned_ranks | ForEach-Object { [string]$_.id + ':' + [string]$_.pinned_rank })
    Add-DbCheck -Name ($Prefix + '.pinnedRanks') -Pass ($expectedAvailable -and (($expectedPinned -join ',') -eq ($actualPinned -join ','))) -Detail ('actual=' + ($actualPinned -join ',') + ' expected=' + ($expectedPinned -join ','))

    $focusOk = [int]$m2.focus_state.row_count -eq 1 -and $null -ne $m2.focus_state.singleton_ids -and @($m2.focus_state.singleton_ids).Count -eq 1 -and [int]$m2.focus_state.singleton_ids[0] -eq 1
    if ($expectedAvailable) {
        $focusOk = $focusOk -and [string]$m2.focus_state.current_work_item_id -eq [string]$Expected.currentWorkId
    }
    Add-DbCheck -Name ($Prefix + '.focusState') -Pass $focusOk -Detail ('row_count=' + [string]$m2.focus_state.row_count + ' current=' + [string]$m2.focus_state.current_work_item_id + ' expected=' + $(if ($expectedAvailable) { [string]$Expected.currentWorkId } else { 'n/a' }))

    $todayPlanOk = $false
    $todayIds = @()
    if ($expectedAvailable) {
        $todayPlan = @($m2.daily_plans.days | Where-Object { [string]$_.work_date -eq [string]$Expected.businessDate })
        if ($todayPlan.Count -eq 1) {
            $todayIds = @($todayPlan[0].items | ForEach-Object { [string]$_.work_item_id })
            $todayPlanOk = ($todayIds -join ',') -eq (@($Expected.todayPlanWorkItemIds) -join ',')
        }
    }
    Add-DbCheck -Name ($Prefix + '.dailyPlanOrder') -Pass $todayPlanOk -Detail ('today=' + ($todayIds -join ',') + ' expected=' + $(if ($expectedAvailable) { (@($Expected.todayPlanWorkItemIds) -join ',') } else { 'n/a' }))

    $futurePlanOk = $false
    $futureIds = @()
    if ($expectedAvailable) {
        $futurePlan = @($m2.daily_plans.days | Where-Object { [string]$_.work_date -eq [string]$Expected.futureDate })
        if ($futurePlan.Count -eq 1) {
            $futureIds = @($futurePlan[0].items | ForEach-Object { [string]$_.work_item_id })
            $futurePlanOk = ($futureIds.Count -ge 1) -and ($futureIds -contains [string]$Expected.pendingItemId)
        }
    }
    Add-DbCheck -Name ($Prefix + '.futurePlanExists') -Pass $futurePlanOk -Detail ('future=' + ($futureIds -join ',') + ' date=' + $(if ($expectedAvailable) { [string]$Expected.futureDate } else { 'n/a' }))
    $logIds = @($m2.work_logs.by_write_order | ForEach-Object { [string]$_.id })
    $expectedLogIds = @()
    if ($expectedAvailable) { $expectedLogIds = @($Expected.workLogIds | ForEach-Object { [string]$_ }) }
    Add-DbCheck -Name ($Prefix + '.workLogOrder') -Pass ($expectedAvailable -and $logIds.Count -eq 2 -and ($logIds -join ',') -eq ($expectedLogIds -join ',')) -Detail ('actual=' + ($logIds -join ',') + ' expected=' + ($expectedLogIds -join ','))

    Add-DbCheck -Name ($Prefix + '.focusEventsPresent') -Pass ([int]$m2.focus_switch_events.total -ge 4) -Detail ('events=' + [string]$m2.focus_switch_events.total + ' types=' + ($m2.focus_switch_events.event_type_counts | ConvertTo-Json -Compress))
    $eventTypeCounts = $m2.focus_switch_events.event_type_counts
    $eventTypesOk = [int]$eventTypeCounts.started -ge 2 -and [int]$eventTypeCounts.switched -ge 1 -and [int]$eventTypeCounts.skipped -ge 1 -and [int]$eventTypeCounts.ended -eq 0
    Add-DbCheck -Name ($Prefix + '.focusEventTypes') -Pass $eventTypesOk -Detail ('started=' + [string]$eventTypeCounts.started + ' switched=' + [string]$eventTypeCounts.switched + ' skipped=' + [string]$eventTypeCounts.skipped + ' ended=' + [string]$eventTypeCounts.ended)
    Add-DbCheck -Name ($Prefix + '.noUnresolvedFollowUps') -Pass ([int]$m2.focus_switch_events.pending_unresolved -eq 0) -Detail ('pending_unresolved=' + [string]$m2.focus_switch_events.pending_unresolved + ' resolved=' + [string]$m2.focus_switch_events.resolved)
}

# 校验 schema 8 夹具数据在升级到 schema 10 后仍保留（A10）。
function Add-FixturePreservedChecks([string]$Prefix, $Probe) {
    if ($null -eq $Probe) { return }
    $historyCounts = $Probe.schema8.work_item_history.event_type_counts
    Add-DbCheck -Name ($Prefix + '.workItemsPreserved') -Pass ([int]$Probe.schema8.work_items.total -ge 7) -Detail ('work_items=' + [string]$Probe.schema8.work_items.total + ' (schema8 fixture expected >= 7)')
    Add-DbCheck -Name ($Prefix + '.lifecyclePreserved') -Pass ([int]$Probe.schema8.work_items.lifecycle_counts.not_started -ge 1 -and [int]$Probe.schema8.work_items.lifecycle_counts.in_progress -ge 1 -and [int]$Probe.schema8.work_items.lifecycle_counts.completed -ge 1 -and [int]$Probe.schema8.work_items.lifecycle_counts.pending -ge 1) -Detail ('lifecycle=' + ($Probe.schema8.work_items.lifecycle_counts | ConvertTo-Json -Compress))
    Add-DbCheck -Name ($Prefix + '.historyPreserved') -Pass ([int]$historyCounts.completed -ge 1 -and [int]$historyCounts.abandoned -ge 1 -and [int]$historyCounts.restored -ge 1) -Detail ('history=' + ($historyCounts | ConvertTo-Json -Compress))
    Add-DbCheck -Name ($Prefix + '.subtasksPreserved') -Pass ([int]$Probe.schema8.subtasks.total -ge 2) -Detail ('subtasks=' + [string]$Probe.schema8.subtasks.total)
    Add-DbCheck -Name ($Prefix + '.creationGroupPreserved') -Pass ([int]$Probe.schema8.creation_groups.total -ge 1 -and [int]$Probe.schema8.creation_groups.members_total -ge 2) -Detail ('groups=' + [string]$Probe.schema8.creation_groups.total + ' members=' + [string]$Probe.schema8.creation_groups.members_total)
    Add-DbCheck -Name ($Prefix + '.scoredFieldsPreserved') -Pass ([int]$Probe.schema8.work_items.with_importance -ge 2 -and [int]$Probe.schema8.work_items.with_due_date -ge 2 -and [int]$Probe.schema8.work_items.with_work_link -ge 2) -Detail ('importance=' + [string]$Probe.schema8.work_items.with_importance + ' due=' + [string]$Probe.schema8.work_items.with_due_date + ' link=' + [string]$Probe.schema8.work_items.with_work_link)
}

# ---------------------------------------------------------------------------
# 前置条件：测试根信任锚、EXE、node/python、验证脚本
# ---------------------------------------------------------------------------
$repoRoot = Resolve-RepoRoot

try {
    $trustRecord = Assert-T103UatTrustedTestRoot -TestRoot $script:T103UatTestRoot -FormalRoot $script:T103UatFormalRoot
}
catch {
    Write-Host ("PRECONDITION_FAILED: " + $_.Exception.Message)
    exit 2
}
Write-Host ("F1 test-root trust anchor verified: components=" + $trustRecord.existingComponentCount + " volumeIdentity=verified finalPath=verified")

if ([string]::IsNullOrWhiteSpace($ExePath)) {
    $ExePath = Join-Path $repoRoot 'target\debug\workmanager.exe'
}
else {
    $ExePath = [System.IO.Path]::GetFullPath($ExePath)
}
if (-not (Test-Path -LiteralPath $ExePath -PathType Leaf)) {
    Write-Host "PRECONDITION_FAILED: Debug EXE not found: $ExePath"
    exit 2
}

$nodeCommand = Get-Command node -ErrorAction SilentlyContinue
if ($null -eq $nodeCommand) {
    Write-Host 'PRECONDITION_FAILED: node not found (inspect-m2-ui.mjs requires Node.js)'
    exit 2
}
$pythonCommand = Get-Command python -ErrorAction SilentlyContinue
if ($null -eq $pythonCommand) {
    Write-Host 'PRECONDITION_FAILED: python not found (stdlib sqlite3 read-only probe required)'
    exit 2
}

$inspectScript = Join-Path $repoRoot 'scripts\verify\inspect-m2-ui.mjs'
$probeScript = Join-Path $repoRoot 'scripts\verify\probe-m2-db.py'
$seedScript = Join-Path $repoRoot 'scripts\verify\seed-m2-schema8.py'
$guardScript = Join-Path $repoRoot 'scripts\verify\guard-t1-04-path.ps1'
$guardModule = Join-Path $repoRoot 'scripts\verify\t1_04_path_guard.py'
$pathModule = Join-Path $repoRoot 'scripts\verify\T1-04UatPath.ps1'
$closeHelperScript = Join-Path $repoRoot 'scripts\verify\close-m2-window.mjs'
if ([string]::IsNullOrWhiteSpace($MinWindowScript)) {
    $MinWindowScript = Join-Path $repoRoot 'scripts\verify\inspect-m2-min-window.mjs'
}
else {
    $MinWindowScript = [System.IO.Path]::GetFullPath($MinWindowScript)
}
$requiredScripts = @($inspectScript, $probeScript, $seedScript, $guardScript, $guardModule, $pathModule, $closeHelperScript)
if ($MinWindow) { $requiredScripts += $MinWindowScript }
foreach ($required in $requiredScripts) {
    if (-not (Test-Path -LiteralPath $required -PathType Leaf)) {
        Write-Host "PRECONDITION_FAILED: verification script missing: $required"
        exit 2
    }
}

$exeInfo = Get-Item -LiteralPath $ExePath
$exeSha256 = (Get-FileHash -LiteralPath $ExePath -Algorithm SHA256).Hash.ToLowerInvariant()

# ---------------------------------------------------------------------------
# 输出目录：专用测试根下新目录/空目录；原生路径校验通过后再创建
# ---------------------------------------------------------------------------
if ([string]::IsNullOrWhiteSpace($OutputDir)) {
    $OutputDir = 'D:\WorkManager-test-data\m2-ui-' + (Get-Date -Format 'yyyyMMdd-HHmmss')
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
Assert-UatOutputDirStillSafe -Directory $appDir -Stage 'before copying EXE'
Copy-Item -LiteralPath $ExePath -Destination $appExe -Force
Assert-UatOutputDirStillSafe -Directory $appDir -Stage 'after copying EXE (before app start)'

$dataRoot = Join-Path $appDir 'data'
$databasePath = Join-Path $dataRoot 'database\work.db'
$script:EvidenceDir = Join-Path $outputFull 'evidence'

Write-Host "M2 UI verification: exe=$ExePath sha256=$exeSha256 size=$($exeInfo.Length) output=$outputFull port=$Port minWindow=$([bool]$MinWindow)"

# ---------------------------------------------------------------------------
# schema 8 种子基线（默认模式：整个 E2E 都基于 seed-m2-schema8.py）
# ---------------------------------------------------------------------------
Write-Host '--- Creating schema 8 fixture (seed-m2-schema8.py) ---'
& $pythonCommand.Source -X utf8 $seedScript $dataRoot | Out-Null
$seedExit = $LASTEXITCODE
if ($seedExit -ne 0) {
    Write-Host "PRECONDITION_FAILED: seed-m2-schema8.py exit=$seedExit"
    exit 2
}
$dbIdentityAfterSeed = Assert-UatDatabasePathStillSafe -Stage 'after schema8 seed'
New-Item -ItemType Directory -Force -Path $script:EvidenceDir | Out-Null
[void](Assert-UatEvidenceDirStillSafe -Stage 'after creating evidence dir')

$preUpgradeProbe = Invoke-DbProbe -PythonPath $pythonCommand.Source -ProbeScript $probeScript -Stage 'pre-upgrade'
Add-ProbeBaseChecks -Prefix 'dbProbe.preUpgrade' -Probe $preUpgradeProbe.Probe -ExpectedSchemaVersion 8 -ExpectWal $false
Add-DbCheck -Name 'dbProbe.preUpgrade.noM2Tables' -Pass ($null -ne $preUpgradeProbe.Probe -and [bool]$preUpgradeProbe.Probe.tables.m2_tables_present -eq $false) -Detail ('m2_tables_present=' + $(if ($null -ne $preUpgradeProbe.Probe) { [string]$preUpgradeProbe.Probe.tables.m2_tables_present } else { 'n/a' }))
$preSeedRowOk = $false
if ($null -ne $preUpgradeProbe.Probe -and $null -ne $preUpgradeProbe.Probe.schema8) {
    $preSeed = $preUpgradeProbe.Probe.schema8
    $preSeedRowOk = ([int]$preSeed.work_items.total -eq 7) -and ([int]$preSeed.work_item_history.total -eq 4) -and ([int]$preSeed.subtasks.total -eq 2) -and ([int]$preSeed.creation_groups.total -eq 1) -and ([int]$preSeed.creation_groups.members_total -eq 2)
}
Add-DbCheck -Name 'dbProbe.preUpgrade.seedRows' -Pass $preSeedRowOk -Detail 'seed=2 projects / 7 work items / 4 history / 2 subtasks / 1 group 2 members'
if ($preUpgradeProbe.ExitCode -ne 0) {
    Add-DbCheck -Name 'dbProbe.preUpgrade.exitCode' -Pass $false -Detail ('exitCode=' + [string]$preUpgradeProbe.ExitCode)
}
$preUpgradeBaseline = $preUpgradeProbe.Probe

# ---------------------------------------------------------------------------
# 阶段 1：首轮主检查（A1～A7/A9 普通窗口/A10；最后真实点击最小化）
# ---------------------------------------------------------------------------
$first = Start-M2App -AppExe $appExe -WorkingDirectory $appDir -DataRoot $dataRoot -DebugPort $Port
if ($first.Hwnd -eq [IntPtr]::Zero) {
    Write-Host "PRECONDITION_FAILED: Debug main window did not appear (exited=$($first.Process.HasExited))"
    if (-not $first.Process.HasExited) { try { $first.Process.Kill() } catch { } }
    exit 2
}

$cdpOk = Wait-CdpEndpoint -DebugPort $Port -TimeoutSeconds 60
$mainExit = 1
$minExit = $null
$firstExitCode = $null
$mainWindowMinimized = $null
$probeAfterMain = $null
$expected = $null

if (-not $cdpOk) {
    $script:Failed = $true
    Write-Host 'FAIL firstRound.cdpUnavailable'
}

if ($cdpOk) {
    Write-Host '--- Running M2 first-round UI checks (inspect-m2-ui.mjs --upgrade) ---'
    & node $inspectScript $Port $outputFull --upgrade
    $mainExit = $LASTEXITCODE
    if ($mainExit -ne 0) { $script:Failed = $true }
}

# 首轮脚本最后真实点击最小化按钮；由编排脚本用 Win32 IsIconic 断言。
if ($cdpOk -and $mainExit -eq 0) {
    if ($first.Process.HasExited) {
        $script:Failed = $true
        Write-Host "FAIL firstRound.appExitedUnexpectedly exitCode=$($first.Process.ExitCode)"
    }
    else {
        $mainWindowMinimized = Test-MainWindowMinimized -Hwnd $first.Hwnd
        Add-DbCheck -Name 'ui.mainWindow.minimizedByTitlebarClick' -Pass $mainWindowMinimized -Detail ('IsIconic=' + [string]$mainWindowMinimized)
        Restore-MainWindow -Hwnd $first.Hwnd
        if ($MinWindow) {
            Write-Host '--- Resizing to minimum supported window 860x640 ---'
            $script:MinWindowResizeOk = Set-WindowSize -Hwnd $first.Hwnd -Width 860 -Height 640
            Add-DbCheck -Name 'ui.minWindow.resizedTo860x640' -Pass ([bool]$script:MinWindowResizeOk) -Detail ('resizeOk=' + [string]$script:MinWindowResizeOk)
            if (-not $script:MinWindowResizeOk) {
                $script:Failed = $true
            }
            Start-Sleep -Seconds 2
            Write-Host '--- Running M2 minimum window / titlebar checks (inspect-m2-min-window.mjs) ---'
            & node $MinWindowScript $Port $outputFull
            $minExit = $LASTEXITCODE
            if ($minExit -ne 0) { $script:Failed = $true }
        }
        else {
            Write-Host 'INFO minWindow.skipped - -MinWindow not requested'
        }
        $firstExitCode = Close-M2App -Process $first.Process -DebugPort $Port -CloseHelperScript $closeHelperScript -Hwnd $first.Hwnd
        if ($null -eq $firstExitCode) {
            $script:Failed = $true
            Write-Host 'FAIL firstClose.processDidNotExit'
        }
        elseif ($firstExitCode -ne 0) {
            $script:Failed = $true
            Write-Host "FAIL firstClose.nonZeroExit exitCode=$firstExitCode"
        }
    }
}
else {
    if (-not $first.Process.HasExited) {
        if ($first.Hwnd -ne [IntPtr]::Zero) { Restore-MainWindow -Hwnd $first.Hwnd }
        $firstExitCode = Close-M2App -Process $first.Process -DebugPort $Port -CloseHelperScript $closeHelperScript -Hwnd $first.Hwnd
        if ($null -eq $firstExitCode) {
            $script:Failed = $true
            Write-Host 'FAIL firstClose.processDidNotExit'
        }
        elseif ($firstExitCode -ne 0) {
            $script:Failed = $true
            Write-Host "FAIL firstClose.nonZeroExit exitCode=$firstExitCode"
        }
    }
    else {
        $firstExitCode = $first.Process.ExitCode
    }
}

# 首轮关闭后：数据库必须真实存在于便携目录 SQLite，再做只读探针。
$dbIdentityAfterMain = Assert-UatDatabasePathStillSafe -Stage 'after first app close'
Assert-SameDatabaseIdentity -Before $dbIdentityAfterSeed -After $dbIdentityAfterMain -Stage 'after first app close'
$probeAfterMain = Invoke-DbProbe -PythonPath $pythonCommand.Source -ProbeScript $probeScript -Stage 'after-main'
$expected = Read-JsonFile (Join-Path $script:EvidenceDir 'm2-expected.json')
Add-ProbeBaseChecks -Prefix 'dbProbe.afterMain' -Probe $probeAfterMain.Probe -ExpectedSchemaVersion 10
Add-ProbeSeedPreservationChecks -Prefix 'dbProbe.afterMain' -Probe $probeAfterMain.Probe -PreProbe $preUpgradeBaseline
Add-ProbeM2Checks -Prefix 'dbProbe.afterMain' -Probe $probeAfterMain.Probe -Expected $expected
Add-FixturePreservedChecks -Prefix 'dbProbe.afterMain' -Probe $probeAfterMain.Probe
if ($probeAfterMain.ExitCode -ne 0) {
    Add-DbCheck -Name 'dbProbe.afterMain.exitCode' -Pass $false -Detail ('exitCode=' + [string]$probeAfterMain.ExitCode)
}

# ---------------------------------------------------------------------------
# 阶段 2：关闭 → 重启同一 UAT 目录，A8 持久化（脚本最后真实点击关闭）
# ---------------------------------------------------------------------------
$secondExitCode = $null
$restartExit = $null
$probeAfterRestart = $null
$canRestart = ($null -ne $expected) -and ($mainExit -eq 0) -and ($firstExitCode -eq 0)
if (-not $canRestart) {
    $script:Failed = $true
    Write-Host 'FAIL persistence.prerequisiteMissing - 首轮未通过或缺少 m2-expected.json，跳过重启轮'
}
else {
    $secondPort = $Port + 1
    Write-Host "--- Restarting Debug app (port $secondPort) for A8 persistence checks ---"
    Assert-UatOutputDirStillSafe -Directory $appDir -Stage 'before restart (application copy)'
    $dbIdentityBeforeRestart = Assert-UatDatabasePathStillSafe -Stage 'before restart (database write)'
    $second = Start-M2App -AppExe $appExe -WorkingDirectory $appDir -DataRoot $dataRoot -DebugPort $secondPort
    if ($second.Hwnd -eq [IntPtr]::Zero) {
        $script:Failed = $true
        Write-Host "FAIL persistence.restartMainWindowMissing (exited=$($second.Process.HasExited))"
        if (-not $second.Process.HasExited) { try { $second.Process.Kill() } catch { } }
    }
    else {
        $restartCdpOk = Wait-CdpEndpoint -DebugPort $secondPort -TimeoutSeconds 60
        if (-not $restartCdpOk) {
            $script:Failed = $true
            Write-Host 'FAIL persistence.cdpUnavailable'
        }
        else {
            Write-Host '--- Running M2 restart persistence checks (inspect-m2-ui.mjs --restart) ---'
            & node $inspectScript $secondPort $outputFull --restart
            $restartExit = $LASTEXITCODE
            if ($restartExit -ne 0) { $script:Failed = $true }
        }
        $secondExitCode = Close-M2App -Process $second.Process -DebugPort $secondPort -CloseHelperScript $closeHelperScript -Hwnd $second.Hwnd
        if ($null -eq $secondExitCode) {
            $script:Failed = $true
            Write-Host 'FAIL secondClose.processDidNotExit'
        }
        elseif ($secondExitCode -ne 0) {
            $script:Failed = $true
            Write-Host "FAIL secondClose.nonZeroExit exitCode=$secondExitCode"
        }

        $dbIdentityAfterRestart = Assert-UatDatabasePathStillSafe -Stage 'after restart app close'
        Assert-SameDatabaseIdentity -Before $dbIdentityBeforeRestart -After $dbIdentityAfterRestart -Stage 'after restart app close'
        $probeAfterRestart = Invoke-DbProbe -PythonPath $pythonCommand.Source -ProbeScript $probeScript -Stage 'after-restart'
        Add-ProbeBaseChecks -Prefix 'dbProbe.afterRestart' -Probe $probeAfterRestart.Probe -ExpectedSchemaVersion 10
        Add-ProbeSeedPreservationChecks -Prefix 'dbProbe.afterRestart' -Probe $probeAfterRestart.Probe -PreProbe $preUpgradeBaseline
        Add-ProbeM2Checks -Prefix 'dbProbe.afterRestart' -Probe $probeAfterRestart.Probe -Expected $expected
        Add-FixturePreservedChecks -Prefix 'dbProbe.afterRestart' -Probe $probeAfterRestart.Probe
        if ($probeAfterRestart.ExitCode -ne 0) {
            Add-DbCheck -Name 'dbProbe.afterRestart.exitCode' -Pass $false -Detail ('exitCode=' + [string]$probeAfterRestart.ExitCode)
        }
    }
}

# ---------------------------------------------------------------------------
# 汇总机器可读证据
# ---------------------------------------------------------------------------
$mainEvidence = Read-JsonFile (Join-Path $script:EvidenceDir 'm2-ui.json')
$minWindowEvidence = Read-JsonFile (Join-Path $script:EvidenceDir 'm2-min-window.json')
$restartEvidence = Read-JsonFile (Join-Path $script:EvidenceDir 'm2-ui-restart.json')

function Get-EvidenceProperty($Evidence, [string]$Name) {
    if ($null -eq $Evidence) { return $null }
    $property = $Evidence.PSObject.Properties[$Name]
    if ($null -eq $property) { return $null }
    return $property.Value
}
function Get-CheckCount($Evidence) {
    $checks = Get-EvidenceProperty $Evidence 'checks'
    if ($null -ne $checks) { return @($checks).Count }
    return $null
}
function Get-FailedCount($Evidence) {
    $failed = Get-EvidenceProperty $Evidence 'failed'
    if ($null -ne $failed) { return @($failed).Count }
    $checks = Get-EvidenceProperty $Evidence 'checks'
    if ($null -ne $checks) { return @($checks | Where-Object { -not $_.pass }).Count }
    return $null
}

$mainCheckCount = Get-CheckCount $mainEvidence
$mainFailedCount = Get-FailedCount $mainEvidence
$minWindowCheckCount = Get-CheckCount $minWindowEvidence
$minWindowFailedCount = Get-FailedCount $minWindowEvidence
$restartCheckCount = Get-CheckCount $restartEvidence
$restartFailedCount = Get-FailedCount $restartEvidence

if ($mainExit -eq 0 -and $null -eq $mainCheckCount) { $script:Failed = $true; Write-Host 'FAIL mainUi.evidenceMissing' }
if ($MinWindow -and $minExit -eq 0 -and $null -eq $minWindowCheckCount) { $script:Failed = $true; Write-Host 'FAIL minWindow.evidenceMissing' }
if ($restartExit -eq 0 -and $canRestart -and $null -eq $restartCheckCount) { $script:Failed = $true; Write-Host 'FAIL persistence.evidenceMissing' }
foreach ($failedCount in @($mainFailedCount, $minWindowFailedCount, $restartFailedCount)) {
    if ($null -ne $failedCount -and $failedCount -gt 0) { $script:Failed = $true }
}
$dbFailedCount = @($script:DbChecks | Where-Object { -not $_.pass }).Count
if ($dbFailedCount -gt 0) { $script:Failed = $true }

$screenshots = @(Get-EvidenceFileList $outputFull | Where-Object { $_ -like '*.png' })
$summary = [ordered]@{
    task                        = 'M2'
    generatedAt                 = (Get-Date).ToUniversalTime().ToString('o')
    exePath                     = $ExePath
    exeSha256                   = $exeSha256
    exeSizeBytes                = $exeInfo.Length
    outputDir                   = $outputFull
    appDir                      = $appDir
    dataRoot                    = $dataRoot
    databasePath                = $databasePath
    remoteDebugPort             = $Port
    schema8Fixture              = $true
    minWindowRequested          = [bool]$MinWindow
    minWindowResizeOk           = $script:MinWindowResizeOk
    mainUiCheckExitCode         = $mainExit
    mainUiCheckCount            = $mainCheckCount
    mainUiFailedCheckCount      = $mainFailedCount
    mainWindowMinimizedByClick  = $mainWindowMinimized
    minWindowCheckExit          = if ($MinWindow) { $minExit } else { $null }
    minWindowCheckCount         = $minWindowCheckCount
    minWindowFailedCheckCount   = $minWindowFailedCount
    firstCloseExitCode          = $firstExitCode
    restartCheckExitCode        = $restartExit
    restartCheckCount           = $restartCheckCount
    restartFailedCheckCount     = $restartFailedCount
    secondCloseExitCode         = $secondExitCode
    dbCheckCount                = @($script:DbChecks).Count
    dbFailedCheckCount          = $dbFailedCount
    dbChecks                    = @($script:DbChecks)
    evidenceDir                 = $script:EvidenceDir
    expectedPath                = Join-Path $script:EvidenceDir 'm2-expected.json'
    pathGuard                   = [ordered]@{
        trustAnchorVerified               = $true
        outputDirectoryVerified           = $true
        databasePathAndAncestorsVerified  = $true
        databaseFileReparsePointRejected  = $true
        evidenceDirectoryBoundaryVerified = $true
        evidenceFileBoundaryVerified      = $true
        volumeIdentityVerified            = $true
        concurrentReplacementRisk         = 'DEC-029 / Issue #2 remains deferred and unresolved'
    }
    dbProbePreUpgrade           = if ($null -ne $preUpgradeProbe) { $preUpgradeProbe.Path } else { $null }
    dbProbeAfterMain            = if ($null -ne $probeAfterMain) { $probeAfterMain.Path } else { $null }
    dbProbeAfterRestart         = if ($null -ne $probeAfterRestart) { $probeAfterRestart.Path } else { $null }
    evidenceFiles               = Get-EvidenceFileList $script:EvidenceDir
    screenshots                 = $screenshots
    pass                        = (-not $script:Failed)
}

$summaryPath = Join-Path $script:EvidenceDir 'm2-ui-orchestration.json'
Assert-UatEvidenceFileStillSafe -Path $summaryPath -Stage 'before writing orchestration summary'
$summaryJson = $summary | ConvertTo-Json -Depth 10
Set-Content -LiteralPath $summaryPath -Value $summaryJson -Encoding UTF8
Write-Host "M2 evidence summary: $summaryPath"
Write-Host $summaryJson

if ($script:Failed) { exit 1 }
Write-Host 'M2_DEBUG_UI_E2E=PASS'
exit 0
