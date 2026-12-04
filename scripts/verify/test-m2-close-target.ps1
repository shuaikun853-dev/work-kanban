# =============================================================================
# M2 关闭兜底身份核对验收测试（M2 独立审计修复 5 的专项验收脚本）
#
# 目的：证明 close-m2-window.mjs 的 CDP 兜底只操作**本轮**隔离 Debug 实例：
#   a) 正确端口 + 正确身份（runtimeMode==='debug-test' 且 dataRoot/databasePath 一致）
#      → 身份核对通过并真实点击关闭按钮，对应实例正常退出（退出码 0）；
#   b) 正确端口 + 错误身份（期望另一个隔离实例的 dataRoot/databasePath）
#      → helper 以退出码 3 拒绝，且绝不点击关闭按钮，该实例进程仍存活。
#
# 用法：
#   powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify\test-m2-close-target.ps1
#   可选：-ExePath <Debug EXE> -OutputDir D:\WorkManager-test-data\m2-close-target-<唯一名>
#         -Port 9370 -SecondPort 9371
#
# 前置条件：
# - Debug 构建产物 target\debug\workmanager.exe（联测阶段由 lead 重新构建后真实运行）；
# - node 在 PATH；专用测试根目录 D:\WorkManager-test-data 已存在且通过原生路径守卫；
# - 两个 CDP 端口均未被占用；测试只使用虚构数据和独立隔离目录。
#
# 安全与清理：
# - 只在 D:\WorkManager-test-data\ 下创建本脚本专用的 m2-close-target-* 测试根；
# - -OutputDir 解析/生成默认值之后、New-Item 创建目录之前，复用现有原生路径守卫
#   guard-t1-04-path.ps1 校验专用测试根信任锚（test-root）与待创建目录
#   （uat-root-target）；越界、父级/自身重解析点（Junction / SymbolicLink）、卷身份
#   不一致、最终路径不符都在任何写入/复制 EXE/启动实例之前 fail-closed（退出码 1，
#   不创建目录、不复制、不启动）；
# - 创建目录之后、复制 EXE 之前再次用 uat-root 校验并记录卷序列号/文件 ID/最终路径/
#   身份摘要；启动实例之前再用 uat-root 复验一次；
# - 递归清理前再次 uat-root 校验并与创建后记录的身份比较；路径越界、守卫失败或身份
#   不一致时停止清理（不递归删除任何内容）、保留现场并记 FAIL；
# - 清理只删除本次创建的那个测试根（绝对路径前缀 + 原生身份记录值一致性校验），绝不
#   删除测试根本身、其他目录或正式目录；无法确认时保留现场并记 FAIL；
# - helper 拒绝时绝不代为点击关闭按钮。
#
# 退出码：0 = 全部 PASS；1 = 存在 FAIL（含前置条件/清理失败）。
# =============================================================================

[CmdletBinding()]
param(
    [string]$ExePath = '',
    [string]$OutputDir = '',
    [int]$Port = 9370,
    [int]$SecondPort = 9371
)

$ErrorActionPreference = 'Stop'
$script:TestRoot = 'D:\WorkManager-test-data'
$script:RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$script:CloseHelper = Join-Path $PSScriptRoot 'close-m2-window.mjs'
$script:GuardScript = Join-Path $PSScriptRoot 'guard-t1-04-path.ps1'
$script:Checks = New-Object System.Collections.ArrayList
$script:Instances = New-Object System.Collections.ArrayList
$script:CreatedTestRoot = ''
$script:CreatedRootIdentity = $null
$script:CleanupOk = $false

function Write-Check([string]$Name, [bool]$Pass, [string]$Detail = '') {
    [void]$script:Checks.Add([pscustomobject]@{ name = $Name; pass = $Pass; detail = $Detail })
    if ($Pass) {
        if ([string]::IsNullOrWhiteSpace($Detail)) { Write-Host ('PASS ' + $Name) }
        else { Write-Host ('PASS ' + $Name + ' - ' + $Detail) }
    }
    else {
        if ([string]::IsNullOrWhiteSpace($Detail)) { Write-Host ('FAIL ' + $Name) }
        else { Write-Host ('FAIL ' + $Name + ' - ' + $Detail) }
    }
}

# ---------------------------------------------------------------------------
# 原生路径守卫（复用 T1-04 唯一原生校验入口；独立进程调用，不污染本脚本作用域）
# ---------------------------------------------------------------------------
function Invoke-PathGuard([string]$Kind, [hashtable]$Arguments) {
    $parameters = @(
        '-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass',
        '-File', $script:GuardScript, '-Kind', $Kind
    )
    foreach ($key in $Arguments.Keys) {
        $parameters += ('-' + [string]$key)
        $parameters += [string]$Arguments[$key]
    }
    $output = & powershell.exe @parameters 2>&1 | Out-String
    $exitCode = $LASTEXITCODE
    $parsed = $null
    foreach ($line in ($output -split "`r?`n")) {
        $trimmed = $line.Trim()
        if (-not $trimmed.StartsWith('{')) { continue }
        try { $parsed = $trimmed | ConvertFrom-Json } catch { }
    }
    return [pscustomobject]@{ ExitCode = $exitCode; Result = $parsed; Output = $output.Trim() }
}

function Test-GuardVerified($GuardResult) {
    return ($null -ne $GuardResult) -and
        ($GuardResult.ExitCode -eq 0) -and
        ($null -ne $GuardResult.Result) -and
        ($GuardResult.Result.ok -eq $true)
}

function Get-GuardFailureDetail($GuardResult) {
    if ($null -eq $GuardResult) { return 'guardResult=unavailable' }
    $code = ''
    $message = ''
    if ($null -ne $GuardResult.Result) {
        $code = [string]$GuardResult.Result.code
        $message = [string]$GuardResult.Result.message
    }
    if ([string]::IsNullOrWhiteSpace($code)) {
        $match = [regex]::Match([string]$GuardResult.Output, '"code"\s*:\s*"([^"]+)"')
        if ($match.Success) { $code = $match.Groups[1].Value }
    }
    if ([string]::IsNullOrWhiteSpace($message)) {
        $message = [string]$GuardResult.Output
    }
    return ('guardExitCode=' + [string]$GuardResult.ExitCode + ' code=' + $code + ' output=' + $message.Trim())
}

# 从守卫 JSON 身份中提取并保存原生身份字段（卷序列号/文件 ID/最终路径/身份摘要）；
# 任一字段缺失都视为身份无法确认，返回 $null（调用方必须 fail-closed）。
function Get-GuardIdentityRecord($GuardResult) {
    if (-not (Test-GuardVerified $GuardResult)) { return $null }
    $identity = $GuardResult.Result.identity
    if ($null -eq $identity) { return $null }
    $record = [pscustomobject]@{
        path               = [string]$identity.path
        finalPath          = [string]$identity.finalPath
        volumeSerialNumber = [string]$identity.volumeSerialNumber
        fileIdHex          = [string]$identity.fileIdHex
        identityDigest     = [string]$identity.identityDigest
    }
    if ([string]::IsNullOrWhiteSpace($record.finalPath) -or
        [string]::IsNullOrWhiteSpace($record.volumeSerialNumber) -or
        [string]::IsNullOrWhiteSpace($record.fileIdHex) -or
        [string]::IsNullOrWhiteSpace($record.identityDigest)) {
        return $null
    }
    return $record
}

function Test-IdentityRecordEquals($Expected, $Actual) {
    if ($null -eq $Expected -or $null -eq $Actual) { return $false }
    $same = ($Expected.volumeSerialNumber -eq $Actual.volumeSerialNumber) -and
        ($Expected.fileIdHex -eq $Actual.fileIdHex) -and
        ($Expected.finalPath -eq $Actual.finalPath) -and
        ($Expected.identityDigest -eq $Actual.identityDigest)
    return [bool]$same
}

# 用 uat-root 原生守卫复验本次创建目录的身份，并与创建后记录的身份比较（卷序列号/
# 文件 ID/最终路径/身份摘要）。守卫失败或身份不一致时返回 $false，调用方必须 fail-closed。
function Test-CreatedRootIdentityUnchanged([string]$CheckName, [string]$Stage) {
    $guardResult = Invoke-PathGuard -Kind 'uat-root' -Arguments @{ Path = $script:CreatedTestRoot }
    $identity = Get-GuardIdentityRecord $guardResult
    $ok = Test-IdentityRecordEquals $script:CreatedRootIdentity $identity
    if ($ok) {
        Write-Check $CheckName $true ('stage=' + $Stage + ' identityDigest=' + $identity.identityDigest + ' finalPath=' + $identity.finalPath)
    }
    elseif ($null -eq $identity) {
        Write-Check $CheckName $false ('stage=' + $Stage + ' ' + (Get-GuardFailureDetail $guardResult))
    }
    elseif ($null -eq $script:CreatedRootIdentity) {
        Write-Check $CheckName $false ('stage=' + $Stage + ' recordedIdentity=missing currentIdentityDigest=' + $identity.identityDigest)
    }
    else {
        $mismatch = @()
        if ($script:CreatedRootIdentity.volumeSerialNumber -ne $identity.volumeSerialNumber) { $mismatch += 'volumeSerialNumber' }
        if ($script:CreatedRootIdentity.fileIdHex -ne $identity.fileIdHex) { $mismatch += 'fileIdHex' }
        if ($script:CreatedRootIdentity.finalPath -ne $identity.finalPath) { $mismatch += 'finalPath' }
        if ($script:CreatedRootIdentity.identityDigest -ne $identity.identityDigest) { $mismatch += 'identityDigest' }
        Write-Check $CheckName $false ('stage=' + $Stage + ' identityMismatch=' + ($mismatch -join ',') + ' recordedIdentityDigest=' + [string]$script:CreatedRootIdentity.identityDigest + ' currentIdentityDigest=' + $identity.identityDigest)
    }
    return [bool]$ok
}

# ---------------------------------------------------------------------------
# 端口 / 进程 / helper 调用
# ---------------------------------------------------------------------------
function Test-TcpPortOpen([int]$TargetPort) {
    $client = New-Object System.Net.Sockets.TcpClient
    try {
        $async = $client.BeginConnect('127.0.0.1', $TargetPort, $null, $null)
        if (-not $async.AsyncWaitHandle.WaitOne(300)) { return $false }
        $client.EndConnect($async)
        return $true
    }
    catch {
        return $false
    }
    finally {
        $client.Close()
    }
}

function Invoke-CloseHelper([int]$DebugPort, [string]$DataRoot, [string]$DatabasePath, [int]$ProcessId, [switch]$VerifyOnly) {
    $arguments = @(
        $script:CloseHelper,
        [string]$DebugPort,
        '--data-root', $DataRoot,
        '--database', $DatabasePath,
        '--pid', [string]$ProcessId
    )
    if ($VerifyOnly) { $arguments += '--verify-only' }
    # 捕获 helper 的 stdout+stderr 作为证据；PS 5.1 在 ErrorActionPreference=Stop 时会把
    # 原生 stderr 的重定向（2>&1）当成终止性错误，这里临时恢复 Continue 后原样还原。
    $previousErrorAction = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        $output = & node @arguments 2>&1 | Out-String
        $exitCode = $LASTEXITCODE
    }
    finally {
        $ErrorActionPreference = $previousErrorAction
    }
    return [pscustomobject]@{ ExitCode = $exitCode; Output = $output.Trim() }
}

# ---------------------------------------------------------------------------
# 两个隔离 Debug 实例：先建立独立 app/data 目录并复制 EXE，再单独启动进程。
# 拆成两步是为了在“复制 EXE 之后、启动实例之前”插入 uat-root 身份复验。
# ---------------------------------------------------------------------------
function New-IsolatedInstanceLayout([string]$Name, [string]$InstanceRoot, [int]$DebugPort) {
    $appDir = Join-Path $InstanceRoot 'app'
    New-Item -ItemType Directory -Force -Path $appDir | Out-Null
    $appExe = Join-Path $appDir 'WorkManager.exe'
    Copy-Item -LiteralPath $ExePath -Destination $appExe -Force
    $instance = [pscustomobject]@{
        Name         = $Name
        Process      = $null
        AppDir       = $appDir
        AppExe       = $appExe
        DataRoot     = (Join-Path $appDir 'data')
        DatabasePath = (Join-Path $appDir 'data\database\work.db')
        Port         = $DebugPort
    }
    [void]$script:Instances.Add($instance)
    return $instance
}

function Start-IsolatedInstanceProcess($Instance) {
    $env:WORKMANAGER_TEST_PORTABLE_ROOT = $Instance.DataRoot
    $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = '--remote-debugging-port=' + [string]$Instance.Port
    try {
        $Instance.Process = Start-Process -FilePath $Instance.AppExe -WorkingDirectory $Instance.AppDir -PassThru
    }
    finally {
        Remove-Item Env:WORKMANAGER_TEST_PORTABLE_ROOT -ErrorAction SilentlyContinue
        Remove-Item Env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS -ErrorAction SilentlyContinue
    }
    return $Instance.Process
}

function Wait-CdpEndpoint([int]$DebugPort, [int]$TimeoutSeconds) {
    $deadline = (Get-Date).AddSeconds($TimeoutSeconds)
    $url = 'http://127.0.0.1:' + $DebugPort + '/json/version'
    while ((Get-Date) -lt $deadline) {
        try {
            $response = Invoke-WebRequest -UseBasicParsing -Uri $url -TimeoutSec 2
            if ($null -ne $response -and $response.StatusCode -eq 200) { return $true }
        }
        catch {
            # CDP 尚未就绪；继续等待，不伪造成功。
        }
        Start-Sleep -Milliseconds 300
    }
    return $false
}

function Wait-InstanceIdentity($Instance, [int]$TimeoutSeconds) {
    $deadline = (Get-Date).AddSeconds($TimeoutSeconds)
    $lastResult = $null
    while ((Get-Date) -lt $deadline) {
        try { $Instance.Process.Refresh() } catch { }
        if ($Instance.Process.HasExited) { return $null }
        $lastResult = Invoke-CloseHelper -DebugPort $Instance.Port -DataRoot $Instance.DataRoot -DatabasePath $Instance.DatabasePath -ProcessId $Instance.Process.Id -VerifyOnly
        if ($lastResult.ExitCode -eq 0) { return $lastResult }
        Start-Sleep -Milliseconds 750
    }
    return $lastResult
}

function Test-ProcessAlive($Instance) {
    if ($null -eq $Instance -or $null -eq $Instance.Process) { return $false }
    try { $Instance.Process.Refresh() } catch { }
    return (-not $Instance.Process.HasExited)
}

# ---------------------------------------------------------------------------
# 清理：只删除本脚本本次创建的测试根；失败保留现场并记 FAIL
# ---------------------------------------------------------------------------
function Assert-CleanupTargetSafe([string]$Path) {
    $testRootFull = [System.IO.Path]::GetFullPath($script:TestRoot).TrimEnd('\')
    $full = [System.IO.Path]::GetFullPath($Path).TrimEnd('\')
    if ([string]::Equals($full, $testRootFull, [System.StringComparison]::OrdinalIgnoreCase)) {
        throw ("清理目标不能是专用测试根目录本身：{0}" -f $full)
    }
    if (-not $full.StartsWith($testRootFull + '\', [System.StringComparison]::OrdinalIgnoreCase)) {
        throw ("清理目标不在专用测试根目录下，拒绝删除：{0}" -f $full)
    }
    if ([string]::IsNullOrWhiteSpace($script:CreatedTestRoot) -or
        -not [string]::Equals($full, [System.IO.Path]::GetFullPath($script:CreatedTestRoot).TrimEnd('\'), [System.StringComparison]::OrdinalIgnoreCase)) {
        throw ("清理目标不是本脚本本次创建的测试目录，拒绝删除：{0}" -f $full)
    }
    return $full
}

function Stop-InstancesForCleanup {
    foreach ($instance in $script:Instances) {
        $process = $instance.Process
        if ($null -eq $process) { continue }
        try { $process.Refresh() } catch { }
        if ($process.HasExited) { continue }
        # 清理只在已通过身份核对的实例上尝试优雅关闭；失败才 Kill（仅清理，不计正常退出）。
        $closeResult = Invoke-CloseHelper -DebugPort $instance.Port -DataRoot $instance.DataRoot -DatabasePath $instance.DatabasePath -ProcessId $process.Id
        if ($closeResult.ExitCode -eq 0 -and $process.WaitForExit(15000)) {
            Write-Host ('CLEANUP instance ' + $instance.Name + ' closed gracefully exitCode=' + [string]$process.ExitCode)
            continue
        }
        Write-Host ('CLEANUP WARN instance ' + $instance.Name + ' graceful close failed (helperExit=' + [string]$closeResult.ExitCode + '); kill for cleanup only (not counted as normal exit)')
        try { $process.Kill() } catch { }
        try { [void]$process.WaitForExit(5000) } catch { }
    }
    Start-Sleep -Seconds 2
}

function Remove-CreatedTestRoot {
    if ([string]::IsNullOrWhiteSpace($script:CreatedTestRoot)) { return $true }
    try {
        $safePath = Assert-CleanupTargetSafe -Path $script:CreatedTestRoot
    }
    catch {
        Write-Host ('CLEANUP_FAIL safe path check: ' + $_.Exception.Message)
        return $false
    }
    # 递归删除之前：再次用原生 uat-root 守卫复验目录身份，并与创建后记录的身份比较。
    # 路径越界、守卫失败或身份不一致时停止清理（不递归删除任何内容），保留现场。
    $identityOk = Test-CreatedRootIdentityUnchanged -CheckName 'cleanup.identityReverifiedBeforeCleanup' -Stage 'before-recursive-cleanup'
    if (-not $identityOk) {
        Write-Host ('CLEANUP_FAIL native guard/identity re-verification failed; keep site: ' + $safePath)
        return $false
    }
    for ($attempt = 0; $attempt -lt 5; $attempt++) {
        try {
            if (-not (Test-Path -LiteralPath $safePath)) { return $true }
            Remove-Item -LiteralPath $safePath -Recurse -Force -ErrorAction Stop
            if (-not (Test-Path -LiteralPath $safePath)) { return $true }
        }
        catch {
            Start-Sleep -Seconds 2
        }
    }
    return (-not (Test-Path -LiteralPath $safePath))
}

# ---------------------------------------------------------------------------
# 主流程
# ---------------------------------------------------------------------------
$mainError = $null
$scenariosReady = $false

try {
    # 1. 前置条件
    if ([string]::IsNullOrWhiteSpace($ExePath)) {
        $ExePath = Join-Path $script:RepoRoot 'target\debug\workmanager.exe'
    }
    else {
        $ExePath = [System.IO.Path]::GetFullPath($ExePath)
    }
    Write-Check 'precondition.debugExeExists' (Test-Path -LiteralPath $ExePath -PathType Leaf) $ExePath
    Write-Check 'precondition.closeHelperExists' (Test-Path -LiteralPath $script:CloseHelper -PathType Leaf) $script:CloseHelper
    Write-Check 'precondition.pathGuardExists' (Test-Path -LiteralPath $script:GuardScript -PathType Leaf) $script:GuardScript
    $nodeCommand = Get-Command node -ErrorAction SilentlyContinue
    Write-Check 'precondition.nodeAvailable' ($null -ne $nodeCommand) $(if ($null -ne $nodeCommand) { $nodeCommand.Source } else { 'node not found in PATH' })
    Write-Check 'precondition.testRootExists' (Test-Path -LiteralPath $script:TestRoot -PathType Container) $script:TestRoot
    Write-Check 'precondition.distinctPorts' ($Port -ne $SecondPort) ('port=' + [string]$Port + ' secondPort=' + [string]$SecondPort)
    Write-Check 'precondition.portFree' (-not (Test-TcpPortOpen -TargetPort $Port)) ('127.0.0.1:' + [string]$Port)
    Write-Check 'precondition.secondPortFree' (-not (Test-TcpPortOpen -TargetPort $SecondPort)) ('127.0.0.1:' + [string]$SecondPort)
    if (Test-Path -LiteralPath $script:GuardScript -PathType Leaf) {
        $guardResult = Invoke-PathGuard -Kind 'test-root' -Arguments @{ Path = $script:TestRoot }
        $guardOk = $guardResult.ExitCode -eq 0 -and $null -ne $guardResult.Result -and $guardResult.Result.ok -eq $true
        Write-Check 'precondition.testRootTrustAnchor' $guardOk ('guardExitCode=' + [string]$guardResult.ExitCode)
    }
    $preconditionFailures = @($script:Checks | Where-Object { -not $_.pass }).Count
    if ($preconditionFailures -gt 0) {
        Write-Host 'PRECONDITION_FAILED: 前置条件不满足，未启动任何实例'
    }
    else {
        # 2. 解析 OutputDir；在任何写入/复制/启动之前，复用原生守卫做规划期校验（fail-closed）。
        if ([string]::IsNullOrWhiteSpace($OutputDir)) {
            $OutputDir = Join-Path $script:TestRoot ('m2-close-target-' + (Get-Date -Format 'yyyyMMdd-HHmmss'))
        }
        else {
            $OutputDir = [System.IO.Path]::GetFullPath($OutputDir)
        }
        $outputTrimmed = $OutputDir.TrimEnd('\')
        $testRootFull = [System.IO.Path]::GetFullPath($script:TestRoot).TrimEnd('\')
        $outputInsideTestRoot = $outputTrimmed.StartsWith($testRootFull + '\', [System.StringComparison]::OrdinalIgnoreCase)
        Write-Check 'setup.outputInsideTestRoot' $outputInsideTestRoot $OutputDir
        Write-Check 'setup.outputDirNew' (-not (Test-Path -LiteralPath $OutputDir)) $OutputDir

        # 2a. 原生守卫规划期校验：专用测试根信任锚（test-root）+ 待创建目录（uat-root-target）。
        # 越界、父级/自身重解析点、卷身份不一致、最终路径不符都在建目录/复制 EXE/启动实例
        # 之前 fail-closed（退出码 1，不写入任何内容）。
        $trustGuard = Invoke-PathGuard -Kind 'test-root' -Arguments @{ Path = $script:TestRoot }
        $trustOk = Test-GuardVerified $trustGuard
        if ($trustOk) {
            Write-Check 'setup.testRootTrustAnchorBeforeCreate' $true ('guardExitCode=0 path=' + $script:TestRoot)
        }
        else {
            Write-Check 'setup.testRootTrustAnchorBeforeCreate' $false ('path=' + $script:TestRoot + ' ' + (Get-GuardFailureDetail $trustGuard))
            Write-Host ('SETUP_GUARD_REJECTED: test-root 信任锚校验失败，未创建目录、未复制 EXE、未启动实例：' + (Get-GuardFailureDetail $trustGuard))
        }

        $plannedGuard = Invoke-PathGuard -Kind 'uat-root-target' -Arguments @{ Path = $OutputDir }
        $plannedOk = Test-GuardVerified $plannedGuard
        if ($plannedOk) {
            Write-Check 'setup.outputDirPlannedPathGuard' $true ('planned=' + [string]$plannedGuard.Result.planned + ' targetExists=' + [string]$plannedGuard.Result.targetExists + ' path=' + $OutputDir)
        }
        else {
            Write-Check 'setup.outputDirPlannedPathGuard' $false ('path=' + $OutputDir + ' ' + (Get-GuardFailureDetail $plannedGuard))
            Write-Host ('SETUP_GUARD_REJECTED: OutputDir 原生路径守卫拒绝，未创建目录、未复制 EXE、未启动实例：' + (Get-GuardFailureDetail $plannedGuard))
        }

        $setupWritable = $trustOk -and $plannedOk -and $outputInsideTestRoot -and
            (-not (Test-Path -LiteralPath $OutputDir)) -and
            ($null -ne $plannedGuard.Result) -and ($plannedGuard.Result.planned -eq $true)
        if (-not $setupWritable) {
            Write-Host 'PRECONDITION_FAILED: OutputDir 未通过创建前原生路径守卫（fail-closed，未创建目录、未复制 EXE、未启动实例）'
        }
        else {
            # 2b. 创建本次唯一测试根（必须位于测试根下且不存在；只清理本次创建值）
            New-Item -ItemType Directory -Force -Path $OutputDir | Out-Null
            $script:CreatedTestRoot = $OutputDir
            Write-Check 'setup.createdIsolatedTestRoot' (Test-Path -LiteralPath $OutputDir -PathType Container) $OutputDir

            # 2c. 创建后记录 uat-root 原生身份（卷序列号/文件 ID/最终路径/身份摘要）；
            # 复制 EXE 之前必须通过校验并记录。
            $createdGuard = Invoke-PathGuard -Kind 'uat-root' -Arguments @{ Path = $OutputDir }
            $createdIdentity = Get-GuardIdentityRecord $createdGuard
            $instanceA = $null
            $instanceB = $null
            if ($null -eq $createdIdentity) {
                Write-Check 'setup.outputDirIdentityGuard' $false ('stage=after-create-before-copy ' + (Get-GuardFailureDetail $createdGuard))
                Write-Check 'setup.outputDirIdentityRecorded' $false 'identity unavailable; skip EXE copy and instance start'
                Write-Host ('SETUP_GUARD_REJECTED: 创建后 uat-root 身份校验失败，未复制 EXE、未启动实例：' + (Get-GuardFailureDetail $createdGuard))
            }
            else {
                $script:CreatedRootIdentity = $createdIdentity
                Write-Check 'setup.outputDirIdentityGuard' $true ('stage=after-create-before-copy finalPath=' + $createdIdentity.finalPath + ' identityDigest=' + $createdIdentity.identityDigest)
                Write-Check 'setup.outputDirIdentityRecorded' $true ('fields=volumeSerialNumber,fileIdHex,finalPath,identityDigest identityDigest=' + $createdIdentity.identityDigest)

                # 3. 先建立两个隔离实例布局并复制 EXE；启动进程之前再次用 uat-root 复验身份。
                $instanceA = New-IsolatedInstanceLayout -Name 'A' -InstanceRoot (Join-Path $OutputDir 'instance-a') -DebugPort $Port
                $instanceB = New-IsolatedInstanceLayout -Name 'B' -InstanceRoot (Join-Path $OutputDir 'instance-b') -DebugPort $SecondPort
                $preStartIdentityOk = Test-CreatedRootIdentityUnchanged -CheckName 'setup.outputDirIdentityReverifiedBeforeStart' -Stage 'after-copy-before-instance-start'
                if ($preStartIdentityOk) {
                    [void](Start-IsolatedInstanceProcess $instanceA)
                    [void](Start-IsolatedInstanceProcess $instanceB)
                }
                else {
                    Write-Host 'SETUP_GUARD_REJECTED: 启动实例前 uat-root 身份复验失败，未启动任何实例；清理阶段将按身份守卫保留现场'
                }
            }

            $startedA = 'not-started'
            $dataRootA = 'n/a'
            if ($null -ne $instanceA -and $null -ne $instanceA.Process) {
                $startedA = 'pid=' + [string]$instanceA.Process.Id
                $dataRootA = [string]$instanceA.DataRoot
            }
            $startedB = 'not-started'
            $dataRootB = 'n/a'
            if ($null -ne $instanceB -and $null -ne $instanceB.Process) {
                $startedB = 'pid=' + [string]$instanceB.Process.Id
                $dataRootB = [string]$instanceB.DataRoot
            }
            Write-Check 'setup.instanceA.started' (Test-ProcessAlive $instanceA) ($startedA + ' dataRoot=' + $dataRootA + ' port=' + [string]$Port)
            Write-Check 'setup.instanceB.started' (Test-ProcessAlive $instanceB) ($startedB + ' dataRoot=' + $dataRootB + ' port=' + [string]$SecondPort)

            # 4. 等待 CDP / 核对实例身份 / 执行关闭目标场景（实例未启动时相关检查自然 FAIL）
            $cdpA = $false
            $cdpB = $false
            if (Test-ProcessAlive $instanceA) { $cdpA = Wait-CdpEndpoint -DebugPort $Port -TimeoutSeconds 90 }
            if (Test-ProcessAlive $instanceB) { $cdpB = Wait-CdpEndpoint -DebugPort $SecondPort -TimeoutSeconds 90 }
            Write-Check 'setup.instanceA.cdpReady' $cdpA ('port=' + [string]$Port)
            Write-Check 'setup.instanceB.cdpReady' $cdpB ('port=' + [string]$SecondPort)

            $identityA = $null
            $identityB = $null
            if ($cdpA -and (Test-ProcessAlive $instanceA)) {
                $identityA = Wait-InstanceIdentity -Instance $instanceA -TimeoutSeconds 120
            }
            if ($cdpB -and (Test-ProcessAlive $instanceB)) {
                $identityB = Wait-InstanceIdentity -Instance $instanceB -TimeoutSeconds 120
            }
            Write-Check 'setup.instanceA.identityVerified' ($null -ne $identityA) ('dataRoot=' + $instanceA.DataRoot + ' database=' + $instanceA.DatabasePath)
            Write-Check 'setup.instanceB.identityVerified' ($null -ne $identityB) ('dataRoot=' + $instanceB.DataRoot + ' database=' + $instanceB.DatabasePath)
            $scenariosReady = ($null -ne $identityA) -and ($null -ne $identityB)

            if (-not $scenariosReady) {
                Write-Host 'SCENARIOS_NOT_RUN: 两个隔离实例未能同时就绪，未执行关闭目标场景'
            }
            else {
                # 4. 场景 b：正确端口 + 错误身份 → 退出码 3 且实例仍存活
                Write-Host '--- scenario B: wrong identity on instance A port (must refuse, exit 3) ---'
                $wrongOnA = Invoke-CloseHelper -DebugPort $Port -DataRoot $instanceB.DataRoot -DatabasePath $instanceB.DatabasePath -ProcessId $instanceA.Process.Id
                $wrongOnARefused = ($wrongOnA.ExitCode -eq 3) -and ($wrongOnA.Output -notmatch 'CLOSE_BUTTON_CLICKED=true') -and ($wrongOnA.Output -notmatch 'IDENTITY_VERIFIED=true')
                Write-Check 'scenario.wrongIdentityOnPortA.refusedWithoutClick' $wrongOnARefused ('helperExitCode=' + [string]$wrongOnA.ExitCode)
                Start-Sleep -Seconds 2
                Write-Check 'scenario.wrongIdentityOnPortA.processStillAlive' (Test-ProcessAlive $instanceA) ('pid=' + [string]$instanceA.Process.Id)

                Write-Host '--- scenario B: wrong identity on instance B port (must refuse, exit 3) ---'
                $wrongOnB = Invoke-CloseHelper -DebugPort $SecondPort -DataRoot $instanceA.DataRoot -DatabasePath $instanceA.DatabasePath -ProcessId $instanceB.Process.Id
                $wrongOnBRefused = ($wrongOnB.ExitCode -eq 3) -and ($wrongOnB.Output -notmatch 'CLOSE_BUTTON_CLICKED=true') -and ($wrongOnB.Output -notmatch 'IDENTITY_VERIFIED=true')
                Write-Check 'scenario.wrongIdentityOnPortB.refusedWithoutClick' $wrongOnBRefused ('helperExitCode=' + [string]$wrongOnB.ExitCode)
                Start-Sleep -Seconds 2
                Write-Check 'scenario.wrongIdentityOnPortB.processStillAlive' (Test-ProcessAlive $instanceB) ('pid=' + [string]$instanceB.Process.Id)

                # 5. 场景 a：正确端口 + 正确身份 → helper 0 点击，实例正常退出码 0
                Write-Host '--- scenario A: correct identity on instance A port (must close gracefully) ---'
                $closeA = Invoke-CloseHelper -DebugPort $Port -DataRoot $instanceA.DataRoot -DatabasePath $instanceA.DatabasePath -ProcessId $instanceA.Process.Id
                Write-Check 'scenario.correctIdentityOnPortA.helperExitZero' ($closeA.ExitCode -eq 0) ('helperExitCode=' + [string]$closeA.ExitCode)
                $exitedA = $false
                if ($closeA.ExitCode -eq 0) { $exitedA = $instanceA.Process.WaitForExit(20000) }
                Write-Check 'scenario.correctIdentityOnPortA.processExited' $exitedA ('pid=' + [string]$instanceA.Process.Id)
                if ($exitedA) {
                    $exitCodeA = $instanceA.Process.ExitCode
                    Write-Check 'scenario.correctIdentityOnPortA.normalExitCodeZero' ($exitCodeA -eq 0) ('exitCode=' + [string]$exitCodeA)
                }
                else {
                    Write-Check 'scenario.correctIdentityOnPortA.normalExitCodeZero' $false 'process did not exit; exit code unavailable'
                }

                Write-Host '--- scenario A: correct identity on instance B port (must close gracefully) ---'
                $closeB = Invoke-CloseHelper -DebugPort $SecondPort -DataRoot $instanceB.DataRoot -DatabasePath $instanceB.DatabasePath -ProcessId $instanceB.Process.Id
                Write-Check 'scenario.correctIdentityOnPortB.helperExitZero' ($closeB.ExitCode -eq 0) ('helperExitCode=' + [string]$closeB.ExitCode)
                $exitedB = $false
                if ($closeB.ExitCode -eq 0) { $exitedB = $instanceB.Process.WaitForExit(20000) }
                Write-Check 'scenario.correctIdentityOnPortB.processExited' $exitedB ('pid=' + [string]$instanceB.Process.Id)
                if ($exitedB) {
                    $exitCodeB = $instanceB.Process.ExitCode
                    Write-Check 'scenario.correctIdentityOnPortB.normalExitCodeZero' ($exitCodeB -eq 0) ('exitCode=' + [string]$exitCodeB)
                }
                else {
                    Write-Check 'scenario.correctIdentityOnPortB.normalExitCodeZero' $false 'process did not exit; exit code unavailable'
                }
            }
        }
    }
}
catch {
    $mainError = $_.Exception.Message
}
finally {
    Stop-InstancesForCleanup
    $script:CleanupOk = Remove-CreatedTestRoot
}

if ($null -ne $mainError) {
    Write-Check 'test.unexpectedError' $false $mainError
}
Write-Check 'cleanup.createdTestRootRemoved' ([bool]$script:CleanupOk) $script:CreatedTestRoot

$passCount = @($script:Checks | Where-Object { $_.pass }).Count
$failCount = @($script:Checks | Where-Object { -not $_.pass }).Count
$totalCount = @($script:Checks).Count
Write-Host ''
Write-Host ('M2_CLOSE_TARGET_TOTAL=' + [string]$totalCount + ' PASS=' + [string]$passCount + ' FAIL=' + [string]$failCount)
Write-Host 'M2_CLOSE_TARGET_EXPECTED: correctIdentityExit=0 wrongIdentityExit=3 wrongIdentityMustNotClick=true'
if ($failCount -eq 0) {
    Write-Host 'M2_CLOSE_TARGET=PASS'
    exit 0
}
Write-Host 'M2_CLOSE_TARGET=FAIL'
exit 1
