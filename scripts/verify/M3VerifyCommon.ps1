# M3 Debug 联测公共辅助：原生路径守卫、实例身份核对、系统集成归属与证据脱敏。
#
# 本文件只被 scripts/verify/verify-m3-ui.ps1、verify-m3-toast.ps1 与
# test-m3-isolation.ps1 点源引用；被点源时只定义函数与常量，不产生文件系统或注册表副作用。
#
# 路径安全复用仓库既有 `guard-t1-04-path.ps1`，不在这里重新实现字符串前缀判断。
# 系统集成只允许操作本构建通道（Debug/测试）自己的注册表值、安装归属和快捷方式；
# 正式版 `WorkManager` 值、`WorkManager.lnk` 与其他实例的 Debug 配置一律不触碰。
# 安装归属保存在 HKCU\Software\WorkManager，HKCU Run 只保存实际启动命令。

$script:M3TestRoot = 'D:\WorkManager-test-data'
$script:M3FormalRoot = 'D:\WorkManager'
$script:M3RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$script:M3GuardScript = Join-Path $PSScriptRoot 'guard-t1-04-path.ps1'
$script:M3CloseHelper = Join-Path $PSScriptRoot 'close-m2-window.mjs'
$script:M3RunKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$script:M3AppKey = 'HKCU:\Software\WorkManager'
$script:M3DebugRunValue = 'WorkManager.Debug'
$script:M3DebugRunMarker = 'WorkManager.Debug.Install'
$script:M3DebugInstallValue = 'WorkManager.Debug.Install'
$script:M3FormalRunValue = 'WorkManager'
$script:M3FormalInstallValue = 'WorkManager.Install'
$script:M3DebugShortcutName = 'WorkManager.Debug.lnk'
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
    $previousErrorAction = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        $output = & powershell.exe @parameters 2>&1 | Out-String
        $exitCode = $LASTEXITCODE
    } finally {
        $ErrorActionPreference = $previousErrorAction
    }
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
        $detail = Get-M3GuardFailureDetail $result
        $exception = New-Object System.Exception ('原生路径守卫拒绝 ' + $Label + '：' + $detail)
        $exception.Data.Add('M3GuardRejected', $true)
        throw $exception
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
        $previousErrorAction = $ErrorActionPreference
        $ErrorActionPreference = 'Continue'
        try {
            $output = & $node $script:M3CloseHelper $Port --data-root $DataRoot --database $Database --pid $ProcessId --verify-only 2>&1 | Out-String
            $code = $LASTEXITCODE
        } finally {
            $ErrorActionPreference = $previousErrorAction
        }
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

function Get-M3InstallOwner([string]$Channel = 'Debug') {
    $name = if ($Channel -eq 'Formal') { $script:M3FormalInstallValue } else { $script:M3DebugInstallValue }
    return (Get-ItemProperty -Path $script:M3AppKey -Name $name -ErrorAction SilentlyContinue).$name
}

function Set-M3InstallOwner([string]$InstallId, [string]$Channel = 'Debug') {
    $name = if ($Channel -eq 'Formal') { $script:M3FormalInstallValue } else { $script:M3DebugInstallValue }
    Set-ItemProperty -Path $script:M3AppKey -Name $name -Value $InstallId
}

function Remove-M3InstallOwner([string]$Channel = 'Debug') {
    $name = if ($Channel -eq 'Formal') { $script:M3FormalInstallValue } else { $script:M3DebugInstallValue }
    Remove-ItemProperty -Path $script:M3AppKey -Name $name -ErrorAction SilentlyContinue
}

function Get-M3ShortcutInfo([string]$Path) {
    if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) { return $null }
    $shell = New-Object -ComObject WScript.Shell
    try {
        $shortcut = $shell.CreateShortcut($Path)
        return [pscustomobject]@{
            path        = $Path
            description = [string]$shortcut.Description
            target      = [string]$shortcut.TargetPath
            arguments   = [string]$shortcut.Arguments
            sha256      = (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash
        }
    } catch {
        return [pscustomobject]@{
            path        = $Path
            description = ''
            target      = ''
            arguments   = ''
            sha256      = (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash
        }
    } finally {
        [void][System.Runtime.InteropServices.Marshal]::ReleaseComObject($shell)
    }
}

function Test-M3ShortcutOwnedBy($ShortcutInfo, [string]$InstallId) {
    if ($null -eq $ShortcutInfo -or [string]::IsNullOrWhiteSpace($InstallId)) { return $false }
    return ($ShortcutInfo.description -eq ('WorkManager 复盘提醒|install=' + $InstallId))
}

function Get-M3FormalConfigSnapshot {
    $shortcut = Get-M3ShortcutInfo (Get-M3ShortcutPath $script:M3FormalShortcutName)
    return [pscustomobject]@{
        runValue         = Get-M3RunValue $script:M3FormalRunValue
        installOwner     = Get-M3InstallOwner 'Formal'
        shortcutExists   = ($null -ne $shortcut)
        shortcutSha256   = if ($null -ne $shortcut) { $shortcut.sha256 } else { $null }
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
    [void]$checks.Add([pscustomobject]@{
        name = '正式版安装归属未被 Debug 实例修改'
        pass = ($Before.installOwner -eq $After.installOwner)
        detail = ('before=' + [string]$Before.installOwner + ' after=' + [string]$After.installOwner)
    })
    return $checks
}

# 清理本轮创建、且安装归属仍属于本轮安装的 Debug 开机启动项；其他实例的值保持原样。
function Clear-M3OwnedAutostart([string]$Database, [scriptblock]$Probe) {
    $owner = Get-M3InstallOwner 'Debug'
    $legacy = Get-M3RunValue $script:M3DebugRunMarker
    $runValue = Get-M3RunValue $script:M3DebugRunValue
    if ([string]::IsNullOrWhiteSpace($owner) -and [string]::IsNullOrWhiteSpace($legacy) -and
        [string]::IsNullOrWhiteSpace($runValue)) {
        return $false
    }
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
    $owned = (-not [string]::IsNullOrWhiteSpace($installId)) -and
        (($owner -eq $installId) -or ([string]::IsNullOrWhiteSpace($owner) -and $legacy -eq $installId))
    if (-not $owned) {
        Write-Host ('CLEANUP_KEEP_AUTOSTART owner=' + [string]$owner + ' legacy=' + [string]$legacy + ' installId=' + [string]$installId)
        return $false
    }
    if (-not [string]::IsNullOrWhiteSpace($runValue)) {
        Remove-ItemProperty -Path $script:M3RunKey -Name $script:M3DebugRunValue -ErrorAction SilentlyContinue
    }
    if ($legacy -eq $installId) {
        Remove-ItemProperty -Path $script:M3RunKey -Name $script:M3DebugRunMarker -ErrorAction SilentlyContinue
    }
    if ($owner -eq $installId) {
        Remove-M3InstallOwner 'Debug'
    }
    return $true
}

# 证据脱敏：仓库内 EXE 用相对路径，外部 EXE 用占位符，测试根/用户目录用固定标记。
function Get-M3DisplayExePath([string]$Path) {
    if ([string]::IsNullOrWhiteSpace($Path)) { return '<none>' }
    $full = [System.IO.Path]::GetFullPath($Path)
    if ($full.StartsWith($script:M3RepoRoot + '\', [System.StringComparison]::OrdinalIgnoreCase)) {
        return ($full.Substring($script:M3RepoRoot.Length + 1) -replace '\\', '/')
    }
    if ($full.StartsWith($script:M3TestRoot + '\', [System.StringComparison]::OrdinalIgnoreCase)) {
        return ('<test-root>/' + ($full.Substring($script:M3TestRoot.Length + 1) -replace '\\', '/'))
    }
    return '<external-exe>'
}

function Get-M3DisplayPath([string]$Path, [string]$Fallback = '<path>') {
    if ([string]::IsNullOrWhiteSpace($Path)) { return $Fallback }
    $full = [System.IO.Path]::GetFullPath($Path)
    if ($full.StartsWith($script:M3TestRoot + '\', [System.StringComparison]::OrdinalIgnoreCase)) {
        return ('<test-root>/' + ($full.Substring($script:M3TestRoot.Length + 1) -replace '\\', '/'))
    }
    if ($full.StartsWith($script:M3RepoRoot + '\', [System.StringComparison]::OrdinalIgnoreCase)) {
        return ('<repo>/' + ($full.Substring($script:M3RepoRoot.Length + 1) -replace '\\', '/'))
    }
    return $Fallback
}

function Get-M3SanitizedText([string]$Text) {
    if ([string]::IsNullOrEmpty($Text)) { return $Text }
    $value = $Text
    $value = $value.Replace($script:M3RepoRoot, '<repo>')
    if (-not [string]::IsNullOrWhiteSpace($env:APPDATA)) {
        $value = $value.Replace($env:APPDATA, '%APPDATA%')
    }
    if (-not [string]::IsNullOrWhiteSpace($env:USERPROFILE)) {
        $value = $value.Replace($env:USERPROFILE, '%USERPROFILE%')
    }
    $value = $value.Replace($script:M3TestRoot, '<test-root>')
    $value = $value.Replace('C:\WorkManagerFormalSentinel', '<formal-sentinel>')
    return $value
}

function ConvertTo-M3SanitizedValue($Value) {
    if ($null -eq $Value) { return $null }
    if ($Value -is [string]) { return (Get-M3SanitizedText $Value) }
    if ($Value -is [System.Collections.IDictionary]) {
        $result = [ordered]@{}
        foreach ($key in $Value.Keys) {
            $result[[string]$key] = ConvertTo-M3SanitizedValue $Value[$key]
        }
        return $result
    }
    if ($Value -is [System.Collections.IEnumerable] -and -not ($Value -is [string])) {
        $items = @()
        foreach ($item in $Value) { $items += ,(ConvertTo-M3SanitizedValue $item) }
        return $items
    }
    if ($Value -is [pscustomobject]) {
        $result = [ordered]@{}
        foreach ($property in $Value.PSObject.Properties) {
            $result[$property.Name] = ConvertTo-M3SanitizedValue $property.Value
        }
        return $result
    }
    return $Value
}

function Write-M3SanitizedSummary($Summary, [string]$Path) {
    $sanitized = ConvertTo-M3SanitizedValue $Summary
    $json = $sanitized | ConvertTo-Json -Depth 12
    Set-Content -Path $Path -Value $json -Encoding utf8
    return $Path
}
