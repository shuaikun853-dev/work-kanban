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
