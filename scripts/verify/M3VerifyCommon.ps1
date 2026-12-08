# M3 Debug 联测公共辅助：原生路径守卫、实例身份核对与系统集成清理。
#
# 本文件只被 scripts/verify/verify-m3-ui.ps1 与 verify-m3-toast.ps1 点源引用；
# 被点源时只定义函数与常量，不产生文件系统或注册表副作用。
#
# 路径安全复用仓库既有 `guard-t1-04-path.ps1`，不在这里重新实现字符串前缀判断。
# 系统集成只允许操作本构建通道（Debug/测试）自己的注册表值、安装标记和快捷方式；
# 正式版 `WorkManager` 值、`WorkManager.lnk` 与其他实例的 Debug 配置一律不触碰。

$script:M3TestRoot = 'D:\WorkManager-test-data'
$script:M3FormalRoot = 'D:\WorkManager'
$script:M3RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$script:M3GuardScript = Join-Path $PSScriptRoot 'guard-t1-04-path.ps1'
$script:M3CloseHelper = Join-Path $PSScriptRoot 'close-m2-window.mjs'
$script:M3RunKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$script:M3DebugRunValue = 'WorkManager.Debug'
$script:M3DebugRunMarker = 'WorkManager.Debug.Install'
$script:M3DebugShortcutName = 'WorkManager.Debug.lnk'
$script:M3FormalRunValue = 'WorkManager'
$script:M3FormalShortcutName = 'WorkManager.lnk'

function Invoke-M3PathGuard([string]$Kind, [hashtable]$Arguments) {
    $parameters = @(
        '-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass',
        '-File', $script:M3GuardScript, '-Kind', $Kind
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

function Test-M3GuardVerified($GuardResult) {
    return ($null -ne $GuardResult) -and
        ($GuardResult.ExitCode -eq 0) -and
        ($null -ne $GuardResult.Result) -and
        ($GuardResult.Result.ok -eq $true)
}

function Get-M3GuardFailureDetail($GuardResult) {
    if ($null -eq $GuardResult) { return 'guardResult=unavailable' }
    $code = ''
    $message = ''
    if ($null -ne $GuardResult.Result) {
        $code = [string]$GuardResult.Result.code
        $message = [string]$GuardResult.Result.message
    }
    return ('guardExitCode=' + [string]$GuardResult.ExitCode + ' code=' + $code + ' output=' + $message)
}

function Assert-M3PathGuard([string]$Kind, [hashtable]$Arguments, [string]$Label) {
    $result = Invoke-M3PathGuard -Kind $Kind -Arguments $Arguments
    if (-not (Test-M3GuardVerified $result)) {
        throw ('原生路径守卫拒绝 ' + $Label + '：' + (Get-M3GuardFailureDetail $result))
    }
    return $result
}

# 用真实运行时健康检查核对：本进程是 Debug 测试模式，且 dataRoot/databasePath 与本轮隔离目录逐字一致。
# 页面首帧可能尚未就绪（helper 返回 2），在超时内重试；身份不匹配（helper 返回 3）立即失败。
function Assert-M3InstanceIdentity([int]$Port, [int]$ProcessId, [string]$DataRoot, [string]$Database) {
    if ($null -eq $ProcessId -or $ProcessId -le 0) {
        throw '实例身份核对缺少本轮启动的进程 ID'
    }
    $node = (Get-Command node).Source
    $deadline = (Get-Date).AddSeconds(45)
    $lastOutput = ''
    while ((Get-Date) -lt $deadline) {
        $output = & $node $script:M3CloseHelper $Port --data-root $DataRoot --database $Database --pid $ProcessId --verify-only 2>&1 | Out-String
        $code = $LASTEXITCODE
        if ($code -eq 0) {
            Write-Host ($output.Trim())
            return
        }
        if ($code -eq 3) {
            throw ('实例身份不匹配（exit=3）：' + $output.Trim())
        }
        $lastOutput = $output.Trim()
        Start-Sleep -Milliseconds 400
    }
    throw ('实例身份核对失败（exit=2）：端口 ' + [string]$Port + '、pid ' + [string]$ProcessId + ' 不是本轮 Debug 实例。' + $lastOutput)
}

function Get-M3ShortcutPath([string]$Name) {
    return (Join-Path $env:APPDATA ('Microsoft\Windows\Start Menu\Programs\' + $Name))
}

function Get-M3RunValue([string]$Name) {
    return (Get-ItemProperty -Path $script:M3RunKey -Name $Name -ErrorAction SilentlyContinue).$Name
}

function Get-M3FormalConfigSnapshot {
    $shortcut = Get-M3ShortcutPath $script:M3FormalShortcutName
    $hash = $null
    if (Test-Path -LiteralPath $shortcut -PathType Leaf) {
        $hash = (Get-FileHash -LiteralPath $shortcut -Algorithm SHA256).Hash
    }
    return [pscustomobject]@{
        runValue        = Get-M3RunValue $script:M3FormalRunValue
        shortcutExists  = (Test-Path -LiteralPath $shortcut)
        shortcutSha256  = $hash
    }
}

function Compare-M3FormalConfig($Before, $After) {
    $checks = New-Object System.Collections.ArrayList
    [void]$checks.Add([pscustomobject]@{
        name = '正式版开机启动值未被 Debug 实例修改'
        pass = ($Before.runValue -eq $After.runValue)
        detail = ('before=' + [string]$Before.runValue + ' after=' + [string]$After.runValue)
    })
    [void]$checks.Add([pscustomobject]@{
        name = '正式版 Toast 快捷方式未被 Debug 实例替换或删除'
        pass = ($Before.shortcutExists -eq $After.shortcutExists) -and
               ($Before.shortcutSha256 -eq $After.shortcutSha256)
        detail = ('exists ' + [string]$Before.shortcutExists + '->' + [string]$After.shortcutExists + ' sha ' + [string]$Before.shortcutSha256 + '->' + [string]$After.shortcutSha256)
    })
    return $checks
}

# 清理本轮创建、且安装标记仍属于本轮安装的 Debug 开机启动项；其他实例的值保持原样。
function Clear-M3OwnedAutostart([string]$Database, [scriptblock]$Probe) {
    $marker = Get-M3RunValue $script:M3DebugRunMarker
    if ([string]::IsNullOrWhiteSpace($marker)) { return $false }
    $installId = $null
    if (Test-Path -LiteralPath $Database -PathType Leaf) {
        try {
            $probeResult = & $Probe $Database 'cleanup'
            if ($null -ne $probeResult -and $null -ne $probeResult.settings) {
                $installId = [string]$probeResult.settings.installation_id
            }
        } catch {
            $installId = $null
        }
    }
    if ([string]::IsNullOrWhiteSpace($installId) -or $installId -ne $marker) {
        Write-Host ('CLEANUP_KEEP_AUTOSTART marker=' + $marker + ' installId=' + [string]$installId)
        return $false
    }
    Remove-ItemProperty -Path $script:M3RunKey -Name $script:M3DebugRunValue -ErrorAction SilentlyContinue
    Remove-ItemProperty -Path $script:M3RunKey -Name $script:M3DebugRunMarker -ErrorAction SilentlyContinue
    return $true
}
