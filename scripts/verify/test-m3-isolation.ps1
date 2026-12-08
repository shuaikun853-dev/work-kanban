# M3 联测隔离专项：
# 1. 目录联接（Junction）作为本轮根目录时，verify-m3-ui.ps1 必须在创建目录/写时钟/启动前 fail-closed；
# 2. 同一 Debug EXE 的另一个实例（独立便携根目录）在 M3 联测期间必须持续存活，联测只操作本轮进程。
param([string]$Exe = '')

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'M3VerifyCommon.ps1')

if ($Exe -eq '') { $Exe = Join-Path $script:M3RepoRoot 'target\debug\workmanager.exe' }
$Exe = (Resolve-Path $Exe).Path
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$TestRoot = $script:M3TestRoot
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

try {
    Assert-M3PathGuard -Kind 'test-root' -Arguments @{ Path = $TestRoot } -Label '测试根信任锚' | Out-Null
    Add-Check '原生路径守卫：测试根信任锚' $true $TestRoot

    $junctionTarget = Join-Path $TestRoot "m3-iso-target-$stamp"
    $junctionLink = Join-Path $TestRoot "m3-iso-link-$stamp"
    Assert-M3PathGuard -Kind 'uat-root-target' -Arguments @{ Path = $junctionTarget } -Label '联接目标目录' | Out-Null
    New-Item -ItemType Directory -Force -Path $junctionTarget | Out-Null
    New-Item -ItemType Junction -Path $junctionLink -Target $junctionTarget | Out-Null
    Add-Check '已创建真实目录联接' ((Test-Path -LiteralPath $junctionLink) -and ((Get-Item -LiteralPath $junctionLink).Attributes -band [System.IO.FileAttributes]::ReparsePoint)) $junctionLink

    $output = & powershell.exe -NoProfile -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot 'verify-m3-ui.ps1') -Exe $Exe -Root $junctionLink 2>&1 | Out-String
    $exitCode = $LASTEXITCODE
    $writes = @(Get-ChildItem -LiteralPath $junctionTarget -Force -ErrorAction SilentlyContinue)
    Add-Check '联接根目录被原生守卫拒绝' ($exitCode -ne 0 -and $output -match '原生路径守卫拒绝|uat-root-target|path-rejected') ('exit=' + [string]$exitCode)
    Add-Check '联接拒绝后未创建任何目录/文件' ($writes.Count -eq 0) ('entries=' + [string]$writes.Count)
    Remove-Item -LiteralPath $junctionLink -Force -ErrorAction SilentlyContinue
    Remove-Item -LiteralPath $junctionTarget -Force -Recurse -ErrorAction SilentlyContinue

    # 同一 EXE 的另一实例：独立便携根目录，只启动建库，不参与联测。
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
    Remove-Item Env:WORKMANAGER_TEST_PORTABLE_ROOT, Env:WORKMANAGER_TEST_CLOCK_FILE -ErrorAction SilentlyContinue
    $deadline = (Get-Date).AddSeconds(60)
    while ((Get-Date) -lt $deadline -and -not (Test-Path -LiteralPath $decoyDatabase -PathType Leaf)) {
        Start-Sleep -Milliseconds 500
    }
    Add-Check '对照实例已启动并建库' ((Test-Path -LiteralPath $decoyDatabase -PathType Leaf) -and -not $script:Decoy.HasExited) ('pid=' + [string]$script:Decoy.Id)

    $e2eOutput = & powershell.exe -NoProfile -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot 'verify-m3-ui.ps1') -Exe $Exe 2>&1 | Out-String
    $e2eExit = $LASTEXITCODE
    Add-Check '正式 M3 联测通过' ($e2eExit -eq 0) ('exit=' + [string]$e2eExit)
    $script:Decoy.Refresh()
    Add-Check '同一 EXE 的对照实例仍存活' (-not $script:Decoy.HasExited) ('pid=' + [string]$script:Decoy.Id)
    Add-Check '对照实例数据库仍可读' (Test-Path -LiteralPath $decoyDatabase -PathType Leaf) $decoyDatabase
} catch {
    Add-Check '隔离专项未抛出异常' $false $_.Exception.Message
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
    $summary | ConvertTo-Json -Depth 5 | Set-Content -Path (Join-Path $evidenceDir 'm3-isolation-summary.json') -Encoding utf8
    Write-Host "M3_ISOLATION_SUMMARY=$(Join-Path $evidenceDir 'm3-isolation-summary.json') passed=$passed total=$total"
}
if ($passed -ne $total) { exit 1 }
exit 0
