# M3 Toast 授权/快捷方式/响应性专项（隔离 Debug 实例）。
#
# 复用仓库既有原生路径守卫；启动后核对 runtimeMode=debug-test 与 dataRoot/databasePath。
# 正式版 `WorkManager` 注册表值与 `WorkManager.lnk` 哨兵始终保持原样；本脚本只操作
# Debug 通道的 `WorkManager.Debug` 值/标记与 `WorkManager.Debug.lnk`。
param([string]$Exe = '')

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'M3VerifyCommon.ps1')

$TestRoot = $script:M3TestRoot
if ($Exe -eq '') { $Exe = Join-Path $script:M3RepoRoot 'target\debug\workmanager.exe' }
$Exe = (Resolve-Path $Exe).Path
$Root = Join-Path $TestRoot ("m3-toast-" + (Get-Date -Format 'yyyyMMdd-HHmmss'))
$AppDir = Join-Path $Root 'app'
$DataRoot = Join-Path $AppDir 'data'
$Evidence = Join-Path $Root 'evidence'
$Clock = Join-Path $Root 'clock.txt'
$Database = Join-Path $DataRoot 'database\work.db'
$ToastShortcut = Get-M3ShortcutPath $script:M3DebugShortcutName
$FormalShortcut = Get-M3ShortcutPath $script:M3FormalShortcutName

$script:Process = $null
$script:FormalRunCreated = $false
$script:FormalShortcutCreated = $false
$script:DebugShortcutCreated = $false
$script:Checks = New-Object System.Collections.Generic.List[object]

function Add-Check([string]$Name, [bool]$Pass, [string]$Detail = '') {
    $script:Checks.Add([pscustomobject]@{ name = $Name; pass = $Pass; detail = $Detail })
    $status = if ($Pass) { 'PASS' } else { 'FAIL' }
    Write-Host "$status $Name$(if ($Detail -ne '') { " - $Detail" } else { '' })"
}

function Stop-RoundProcess {
    if ($null -eq $script:Process) { return }
    try {
        if (-not $script:Process.HasExited) {
            Stop-Process -Id $script:Process.Id -Force -ErrorAction SilentlyContinue
            [void]$script:Process.WaitForExit(10000)
        }
    } catch { }
    $script:Process = $null
}

function Invoke-Cleanup {
    Stop-RoundProcess
    if ($script:DebugShortcutCreated -and (Test-Path -LiteralPath $ToastShortcut)) {
        Remove-Item -LiteralPath $ToastShortcut -Force -ErrorAction SilentlyContinue
    }
    if ($script:FormalRunCreated) {
        Remove-ItemProperty -Path $script:M3RunKey -Name $script:M3FormalRunValue -ErrorAction SilentlyContinue
    }
    if ($script:FormalShortcutCreated -and (Test-Path -LiteralPath $FormalShortcut)) {
        Remove-Item -LiteralPath $FormalShortcut -Force -ErrorAction SilentlyContinue
    }
}

$nodeExit = 1
try {
    Assert-M3PathGuard -Kind 'test-root' -Arguments @{ Path = $TestRoot } -Label '测试根信任锚' | Out-Null
    Add-Check '原生路径守卫：测试根信任锚' $true $TestRoot
    Assert-M3PathGuard -Kind 'uat-root-target' -Arguments @{ Path = $Root } -Label 'Toast 用例根目录' | Out-Null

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

    $debugRun = Get-M3RunValue $script:M3DebugRunValue
    $debugMarker = Get-M3RunValue $script:M3DebugRunMarker
    Add-Check 'Debug 开机启动值前置隔离' ($null -eq $debugRun -and $null -eq $debugMarker) (
        'run=' + [string]$debugRun + ' marker=' + [string]$debugMarker
    )
    if ($null -ne $debugRun -or $null -ne $debugMarker) {
        throw '检测到其他 Debug 实例的开机启动配置，拒绝覆盖。'
    }
    $existingShortcut = Test-Path -LiteralPath $ToastShortcut
    Add-Check 'Debug Toast 快捷方式前置隔离' (-not $existingShortcut) $ToastShortcut
    if ($existingShortcut) {
        throw '检测到其他 Debug 实例的 Toast 快捷方式，拒绝替换。'
    }
    # 前置确认 Debug 路径上没有其他实例的文件；此后该路径上的文件都视为本轮创建。
    $script:DebugShortcutCreated = $true

    New-Item -ItemType Directory -Force -Path $AppDir, $DataRoot | Out-Null
    Assert-M3PathGuard -Kind 'uat-root' -Arguments @{ Path = $Root } -Label 'Toast 用例根目录' | Out-Null
    Assert-M3PathGuard -Kind 'database-target' -Arguments @{ Path = $Database } -Label 'Toast 用例数据库目标' | Out-Null
    Assert-M3PathGuard -Kind 'evidence-dir-target' -Arguments @{ UatRoot = $Root; Path = $Evidence } -Label 'Toast 证据目录目标' | Out-Null
    New-Item -ItemType Directory -Force -Path $Evidence | Out-Null

    $listener = [System.Net.Sockets.TcpListener]::new([System.Net.IPAddress]::Loopback, 0)
    $listener.Start()
    $Port = ([System.Net.IPEndPoint]$listener.LocalEndpoint).Port
    $listener.Stop()

    [System.IO.File]::WriteAllText($Clock, '2026-12-07T09:00:00+08:00', [System.Text.UTF8Encoding]::new($false))
    $env:WORKMANAGER_TEST_PORTABLE_ROOT = $DataRoot
    $env:WORKMANAGER_TEST_CLOCK_FILE = $Clock
    $env:WORKMANAGER_TEST_REMINDER_TICK_MS = '2000'
    $env:WORKMANAGER_TEST_RESUME_GAP_MS = '4000'
    $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--remote-debugging-port=$Port"
    $logBase = Join-Path $Root "app-$Port"
    $script:Process = Start-Process -FilePath $Exe -WorkingDirectory $AppDir -PassThru `
        -RedirectStandardOutput "$logBase-out.log" -RedirectStandardError "$logBase-err.log"
    Remove-Item Env:WORKMANAGER_TEST_PORTABLE_ROOT, Env:WORKMANAGER_TEST_CLOCK_FILE, Env:WORKMANAGER_TEST_REMINDER_TICK_MS, Env:WORKMANAGER_TEST_RESUME_GAP_MS, Env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS -ErrorAction SilentlyContinue

    $deadline = (Get-Date).AddSeconds(60)
    $ready = $false
    while ((Get-Date) -lt $deadline) {
        try {
            $response = Invoke-WebRequest -Uri "http://127.0.0.1:$Port/json/list" -TimeoutSec 2 -UseBasicParsing
            if ($response.StatusCode -eq 200) { $ready = $true; break }
        } catch { Start-Sleep -Milliseconds 300 }
    }
    if (-not $ready) { throw 'CDP 不可用' }
    Assert-M3InstanceIdentity $Port $script:Process.Id $DataRoot $Database
    Add-Check 'Toast 实例身份（Debug/数据库）' $true ''

    $node = (Get-Command node).Source
    & $node (Join-Path $PSScriptRoot 'inspect-m3-ui.mjs') --port $Port --stage toast-smoke --evidence $Evidence --clock $Clock --data-root $DataRoot --database $Database | Out-Host
    $nodeExit = $LASTEXITCODE
    Add-Check 'Toast 开启/关闭流程返回' ($nodeExit -eq 0) "exit=$nodeExit"

    $shortcutExists = Test-Path -LiteralPath $ToastShortcut
    $script:DebugShortcutCreated = $shortcutExists -or $script:DebugShortcutCreated
    Add-Check '关闭 Toast 后 Debug 快捷方式已清理' (-not $shortcutExists) $ToastShortcut
    $debugRunAfter = Get-M3RunValue $script:M3DebugRunValue
    Add-Check 'Toast 专项未创建 Debug 开机启动项' ($null -eq $debugRunAfter) "$debugRunAfter"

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
    root = $Root
    exe = $Exe
    startedAt = (Get-Date).ToString('o')
    passed = $passed
    total = $total
    failed = $total - $passed
    checks = $script:Checks
}
$summary | ConvertTo-Json -Depth 5 | Set-Content -Path (Join-Path $Evidence 'm3-toast-summary.json') -Encoding utf8
Write-Host "TOAST_SMOKE_NODE_EXIT=$nodeExit"
Write-Host "TOAST_SMOKE_ROOT=$Root"
Write-Host '--- app stderr ---'
Get-Content (Join-Path $Root "app-$Port-err.log") -ErrorAction SilentlyContinue
Write-Host '--- app stdout tail ---'
Get-Content (Join-Path $Root "app-$Port-out.log") -ErrorAction SilentlyContinue | Select-Object -Last 10
if ($passed -ne $total -or $nodeExit -ne 0) { exit 1 }
exit 0
