# =============================================================================
# M2 关闭专项输出目录守卫负向测试（M2 独立复核修复 3 的专项验收脚本）
#
# 目的：证明 test-m2-close-target.ps1 的自定义 -OutputDir 在父级目录是真实
# Windows Junction 时，会在创建目录、复制 EXE、启动实例之前 fail-closed：
#   a) 子进程退出码为 1，输出包含规划期原生路径守卫拒绝；
#   b) OutputDir 与 Junction 真实目标下都没有创建任何内容；
#   c) 没有 instance-a / instance-b，也没有从本沙箱启动的 WorkManager 进程。
#
# 用法：
#   powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify\test-m2-close-target-guard.ps1
#   可选：-ExePath <Debug EXE> -Port 9380 -SecondPort 9381
#
# 安全与清理：
# - 只在 D:\WorkManager-test-data\ 下创建本次唯一的 m2-close-guard-* 沙箱；
# - 沙箱内 junction-parent（真实 Junction）指向 real-target，OutputDir 位于
#   junction 父级之下，用于模拟“自定义输出目录遇到父级目录联接”；
# - 清理前确认沙箱是专用测试根下的普通目录；先删除 Junction 入口（不递归进入），
#   确认真实目标仍在后再删除本次沙箱；绝不删除测试根本身或正式目录；
# - 只使用虚构数据，不启动产品实例；不访问正式运行目录 D:\WorkManager。
#
# 退出码：0 = 全部 PASS；1 = 存在 FAIL。
# =============================================================================

[CmdletBinding()]
param(
    [string]$ExePath = '',
    [int]$Port = 9380,
    [int]$SecondPort = 9381
)

$ErrorActionPreference = 'Stop'
$script:TestRoot = 'D:\WorkManager-test-data'
$script:RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$script:CloseTargetScript = Join-Path $PSScriptRoot 'test-m2-close-target.ps1'
$script:Checks = New-Object System.Collections.ArrayList
$script:Sandbox = ''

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

function Test-TcpPortOpen([int]$TargetPort) {
    try {
        $client = New-Object System.Net.Sockets.TcpClient
        try {
            $async = $client.BeginConnect('127.0.0.1', $TargetPort, $null, $null)
            if (-not $async.AsyncWaitHandle.WaitOne(500)) { return $false }
            $client.EndConnect($async)
            return $true
        }
        finally { $client.Close() }
    }
    catch { return $false }
}

# 选择未占用的相邻端口；不改变待测脚本行为，只避免本机端口冲突导致前置失败。
function Select-FreePort([int]$StartPort) {
    foreach ($candidate in ($StartPort..($StartPort + 40))) {
        if (-not (Test-TcpPortOpen $candidate)) { return $candidate }
    }
    throw ('无法找到空闲 CDP 端口：' + [string]$StartPort)
}

function Assert-SandboxPathSafe([string]$Path) {
    $full = [System.IO.Path]::GetFullPath($Path).TrimEnd('\')
    $root = [System.IO.Path]::GetFullPath($script:TestRoot).TrimEnd('\')
    if ([string]::Equals($full, $root, [System.StringComparison]::OrdinalIgnoreCase)) {
        throw ('沙箱不能是专用测试根目录本身：' + $full)
    }
    if (-not $full.StartsWith($root + '\', [System.StringComparison]::OrdinalIgnoreCase)) {
        throw ('沙箱不在专用测试根目录下，拒绝操作：' + $full)
    }
    if (-not [string]::Equals($full, [System.IO.Path]::GetFullPath($script:Sandbox).TrimEnd('\'), [System.StringComparison]::OrdinalIgnoreCase)) {
        throw ('路径不是本脚本本次创建的沙箱，拒绝操作：' + $full)
    }
    return $full
}

$mainError = $null
$cleanupOk = $false

try {
    # 1. 前置条件
    if ([string]::IsNullOrWhiteSpace($ExePath)) {
        $ExePath = Join-Path $script:RepoRoot 'target\debug\workmanager.exe'
    }
    else {
        $ExePath = [System.IO.Path]::GetFullPath($ExePath)
    }
    Write-Check 'precondition.debugExeExists' (Test-Path -LiteralPath $ExePath -PathType Leaf) $ExePath
    Write-Check 'precondition.closeTargetScriptExists' (Test-Path -LiteralPath $script:CloseTargetScript -PathType Leaf) $script:CloseTargetScript
    Write-Check 'precondition.testRootExists' (Test-Path -LiteralPath $script:TestRoot -PathType Container) $script:TestRoot
    $preconditionFailures = @($script:Checks | Where-Object { -not $_.pass }).Count
    if ($preconditionFailures -gt 0) {
        throw '前置条件不满足，未创建沙箱'
    }

    $freePort = Select-FreePort $Port
    $freeSecondPort = Select-FreePort ([Math]::Max($freePort + 1, $SecondPort))
    Write-Check 'setup.portsAvailable' (($freePort -ne $freeSecondPort)) ('port=' + [string]$freePort + ' secondPort=' + [string]$freeSecondPort)

    # 2. 创建本次唯一沙箱：普通目录 + 真实目标 + 父级 Junction
    $script:Sandbox = Join-Path $script:TestRoot ('m2-close-guard-' + (Get-Date -Format 'yyyyMMdd-HHmmss') + '-' + [guid]::NewGuid().ToString('N').Substring(0, 8))
    [void](Assert-SandboxPathSafe $script:Sandbox)
    Write-Check 'setup.sandboxAbsentBeforeCreate' (-not (Test-Path -LiteralPath $script:Sandbox)) $script:Sandbox
    New-Item -ItemType Directory -Path $script:Sandbox | Out-Null
    $realTarget = Join-Path $script:Sandbox 'real-target'
    New-Item -ItemType Directory -Path $realTarget | Out-Null
    $junctionParent = Join-Path $script:Sandbox 'junction-parent'
    New-Item -ItemType Junction -Path $junctionParent -Target $realTarget | Out-Null
    $junctionItem = Get-Item -LiteralPath $junctionParent -Force
    Write-Check 'setup.junctionParentIsRealJunction' ([string]$junctionItem.LinkType -eq 'Junction') ('linkType=' + [string]$junctionItem.LinkType + ' target=' + [string]$junctionItem.Target)
    Write-Check 'setup.realTargetExists' (Test-Path -LiteralPath $realTarget -PathType Container) $realTarget

    $outputDir = Join-Path $junctionParent 'out'
    Write-Check 'setup.outputDirAbsent' (-not (Test-Path -LiteralPath $outputDir)) $outputDir
    $realTargetChildrenBefore = @(Get-ChildItem -LiteralPath $realTarget -Force | Select-Object -ExpandProperty Name)
    Write-Check 'setup.realTargetEmpty' ($realTargetChildrenBefore.Count -eq 0) ('entries=' + ($realTargetChildrenBefore -join ','))

    # 3. 调用待测脚本：父级 Junction 必须在任何写入/启动之前被拒绝
    Write-Host '--- invoke test-m2-close-target.ps1 with -OutputDir below a junction parent (must fail closed) ---'
    $childArguments = @(
        '-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass',
        '-File', $script:CloseTargetScript,
        '-OutputDir', $outputDir,
        '-ExePath', $ExePath,
        '-Port', [string]$freePort,
        '-SecondPort', [string]$freeSecondPort
    )
    $childOutput = & powershell.exe @childArguments 2>&1 | Out-String
    $childExitCode = $LASTEXITCODE
    Write-Host $childOutput.Trim()

    Write-Check 'child.exitCodeIsOne' ($childExitCode -eq 1) ('exitCode=' + [string]$childExitCode)
    Write-Check 'child.plannedPathGuardRejected' ($childOutput -match 'FAIL setup\.outputDirPlannedPathGuard') 'expect FAIL setup.outputDirPlannedPathGuard'
    Write-Check 'child.failClosedMessage' ($childOutput -match 'SETUP_GUARD_REJECTED') 'expect SETUP_GUARD_REJECTED'
    Write-Check 'child.outputDirNewChecked' ($childOutput -match 'PASS setup\.outputDirNew') 'expect PASS setup.outputDirNew before guard'
    Write-Check 'child.didNotReportPass' ($childOutput -notmatch 'M2_CLOSE_TARGET=PASS') 'must not claim PASS'
    Write-Check 'child.neverCreatedIsolatedRoot' ($childOutput -notmatch 'PASS setup\.createdIsolatedTestRoot') 'must not create isolated root'

    # 4. 断言没有任何写入或实例目录
    Write-Check 'assert.outputDirNotCreated' (-not (Test-Path -LiteralPath $outputDir)) $outputDir
    Write-Check 'assert.realTargetStillEmpty' (@(Get-ChildItem -LiteralPath $realTarget -Force).Count -eq 0) $realTarget
    Write-Check 'assert.noInstanceADirectory' (-not (Test-Path -LiteralPath (Join-Path $outputDir 'instance-a'))) 'instance-a must not exist'
    Write-Check 'assert.noInstanceBDirectory' (-not (Test-Path -LiteralPath (Join-Path $outputDir 'instance-b'))) 'instance-b must not exist'
    $sandboxEntries = @(Get-ChildItem -LiteralPath $script:Sandbox -Force | Select-Object -ExpandProperty Name | Sort-Object)
    Write-Check 'assert.sandboxOnlyExpectedEntries' (($sandboxEntries -join ',') -eq 'junction-parent,real-target') ('entries=' + ($sandboxEntries -join ','))

    # 5. 断言没有从本沙箱启动的 WorkManager 进程（未启动实例）
    $sandboxProcesses = @()
    foreach ($process in @(Get-Process -Name 'workmanager' -ErrorAction SilentlyContinue)) {
        try {
            $processPath = [string]$process.Path
            if ($processPath.StartsWith($script:Sandbox, [System.StringComparison]::OrdinalIgnoreCase)) {
                $sandboxProcesses += $process
            }
        }
        catch { }
    }
    Write-Check 'assert.noProcessFromSandbox' ($sandboxProcesses.Count -eq 0) ('count=' + [string]$sandboxProcesses.Count)
}
catch {
    $mainError = $_.Exception.Message
}
finally {
    # 6. 清理：先删除 Junction 入口（不递归进入真实目标），再删除本次沙箱
    try {
        if (-not [string]::IsNullOrWhiteSpace($script:Sandbox)) {
            $safeSandbox = Assert-SandboxPathSafe $script:Sandbox
            if (Test-Path -LiteralPath $safeSandbox -PathType Container) {
                $junctionParent = Join-Path $safeSandbox 'junction-parent'
                $realTarget = Join-Path $safeSandbox 'real-target'
                if (Test-Path -LiteralPath $junctionParent) {
                    [System.IO.Directory]::Delete($junctionParent)
                    Write-Check 'cleanup.junctionEntryRemovedOnly' (-not (Test-Path -LiteralPath $junctionParent)) $junctionParent
                    Write-Check 'cleanup.realTargetPreservedUntilSandboxDelete' (Test-Path -LiteralPath $realTarget -PathType Container) $realTarget
                }
                Remove-Item -LiteralPath $safeSandbox -Recurse -Force -ErrorAction Stop
                Write-Check 'cleanup.sandboxRemoved' (-not (Test-Path -LiteralPath $safeSandbox)) $safeSandbox
                $cleanupOk = -not (Test-Path -LiteralPath $safeSandbox)
            }
            else {
                $cleanupOk = $true
            }
        }
        else {
            $cleanupOk = $true
        }
    }
    catch {
        Write-Host ('CLEANUP_FAIL: ' + $_.Exception.Message)
        $cleanupOk = $false
    }
}

if ($null -ne $mainError) {
    Write-Check 'test.unexpectedError' $false $mainError
}
Write-Check 'cleanup.ok' ([bool]$cleanupOk) ('sandbox=' + $script:Sandbox)

$passCount = @($script:Checks | Where-Object { $_.pass }).Count
$failCount = @($script:Checks | Where-Object { -not $_.pass }).Count
$totalCount = @($script:Checks).Count
Write-Host ''
Write-Host ('M2_CLOSE_GUARD_TOTAL=' + [string]$totalCount + ' PASS=' + [string]$passCount + ' FAIL=' + [string]$failCount)
Write-Host 'M2_CLOSE_GUARD_EXPECTED: junctionParentOutputDirExit=1 guardsRejectedBeforeWrite=true instancesStarted=0'
if ($failCount -eq 0) {
    Write-Host 'M2_CLOSE_GUARD=PASS'
    exit 0
}
Write-Host 'M2_CLOSE_GUARD=FAIL'
exit 1
