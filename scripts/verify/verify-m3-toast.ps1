# M3 Toast 授权/快捷方式/响应性专项（隔离 Debug 实例）。
param([string]$Exe = '')

$ErrorActionPreference = 'Stop'
$TestRoot = 'D:\WorkManager-test-data'
$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
if ($Exe -eq '') { $Exe = Join-Path $RepoRoot 'target\debug\workmanager.exe' }
$Exe = (Resolve-Path $Exe).Path
$Root = Join-Path $TestRoot ("m3-toast-" + (Get-Date -Format 'yyyyMMdd-HHmmss'))
$DataRoot = Join-Path $Root 'app\data'
$Evidence = Join-Path $Root 'evidence'
$Clock = Join-Path $Root 'clock.txt'
$Database = Join-Path $DataRoot 'database\work.db'
New-Item -ItemType Directory -Force -Path $DataRoot, $Evidence | Out-Null

Get-Process -Name 'workmanager' -ErrorAction SilentlyContinue |
    Where-Object { $_.Path -eq $Exe } |
    ForEach-Object { Stop-Process -Id $_.Id -Force -ErrorAction SilentlyContinue }
Start-Sleep -Milliseconds 500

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
$process = Start-Process -FilePath $Exe -WorkingDirectory (Join-Path $Root 'app') -PassThru `
    -RedirectStandardOutput "$logBase-out.log" -RedirectStandardError "$logBase-err.log"
Remove-Item Env:WORKMANAGER_TEST_PORTABLE_ROOT, Env:WORKMANAGER_TEST_CLOCK_FILE, Env:WORKMANAGER_TEST_REMINDER_TICK_MS, Env:WORKMANAGER_TEST_RESUME_GAP_MS, Env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS -ErrorAction SilentlyContinue

try {
    $deadline = (Get-Date).AddSeconds(60)
    $ready = $false
    while ((Get-Date) -lt $deadline) {
        try {
            $response = Invoke-WebRequest -Uri "http://127.0.0.1:$Port/json/list" -TimeoutSec 2 -UseBasicParsing
            if ($response.StatusCode -eq 200) { $ready = $true; break }
        } catch { Start-Sleep -Milliseconds 300 }
    }
    if (-not $ready) { throw 'CDP 不可用' }
    $node = (Get-Command node).Source
    & $node (Join-Path $PSScriptRoot 'inspect-m3-ui.mjs') --port $Port --stage toast-smoke --evidence $Evidence --clock $Clock | Out-Host
    $nodeExit = $LASTEXITCODE
    Write-Host "TOAST_SMOKE_NODE_EXIT=$nodeExit"
    Write-Host "TOAST_SMOKE_ROOT=$Root"
    Write-Host '--- app stderr ---'
    Get-Content "$logBase-err.log" -ErrorAction SilentlyContinue
    Write-Host '--- app stdout tail ---'
    Get-Content "$logBase-out.log" -ErrorAction SilentlyContinue | Select-Object -Last 10
} finally {
    if (-not $process.HasExited) {
        Stop-Process -Id $process.Id -Force -ErrorAction SilentlyContinue
        [void]$process.WaitForExit(10000)
    }
}
exit $nodeExit
