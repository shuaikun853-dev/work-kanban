# =============================================================================
# WorkManager 绿色便携发布包构建
#
# 从 src-tauri/tauri.conf.json 读取真实版本，把已构建的 Release EXE 与说明文件
# 打包为可直接解压运行的目录和 ZIP。不生成安装器，不修改 EXE，不包含任何数据。
#
# 用法：
#   powershell -NoProfile -ExecutionPolicy Bypass -File scripts\release\build-portable.ps1
#   ... -ExePath <path> -OutputRoot <dir>
#
# 退出码：0=成功；2=前置条件不满足；1=打包失败。
# 依赖 Windows PowerShell 5.1 自带 Compress-Archive，不新增第三方工具。
# =============================================================================
#requires -Version 5.1
[CmdletBinding()]
param(
    [string]$ExePath = '',
    [string]$OutputRoot = ''
)

$ErrorActionPreference = 'Stop'
$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path

if ([string]::IsNullOrWhiteSpace($ExePath)) {
    $ExePath = Join-Path $repoRoot 'target\release\workmanager.exe'
}
if ([string]::IsNullOrWhiteSpace($OutputRoot)) {
    $OutputRoot = Join-Path $repoRoot 'target\release'
}

$configPath = Join-Path $repoRoot 'src-tauri\tauri.conf.json'
if (-not (Test-Path $configPath)) { Write-Error "缺少 Tauri 配置：$configPath"; exit 2 }
if (-not (Test-Path $ExePath)) { Write-Error "缺少 Release EXE：$ExePath（先运行 npm run tauri -- build --no-bundle）"; exit 2 }

$version = (Get-Content $configPath -Raw | ConvertFrom-Json).version
if ([string]::IsNullOrWhiteSpace($version)) { Write-Error '无法从 tauri.conf.json 读取版本'; exit 2 }

$fileVersion = (Get-Item $ExePath).VersionInfo.FileVersion
if ($fileVersion -ne $version) {
    Write-Error "EXE 文件版本 $fileVersion 与配置版本 $version 不一致，拒绝打包"
    exit 2
}

$packageName = "WorkManager-portable-$version"
$packageDir = Join-Path $OutputRoot "portable\$packageName"
$zipPath = Join-Path $OutputRoot "$packageName.zip"
$guidePath = Join-Path $repoRoot 'docs\release\使用说明.txt'
$noticePath = Join-Path $repoRoot 'docs\release\THIRD-PARTY-NOTICES.txt'
foreach ($required in @($guidePath, $noticePath)) {
    if (-not (Test-Path $required)) { Write-Error "缺少发布说明文件：$required"; exit 2 }
}

# 只清理本脚本自己的输出目录，避免误删其他构建产物。
if (Test-Path $packageDir) { Remove-Item -Path $packageDir -Recurse -Force }
if (Test-Path $zipPath) { Remove-Item -Path $zipPath -Force }
New-Item -ItemType Directory -Path $packageDir -Force | Out-Null

Copy-Item -Path $ExePath -Destination (Join-Path $packageDir 'WorkManager.exe')
Copy-Item -Path $guidePath -Destination (Join-Path $packageDir '使用说明.txt')
Copy-Item -Path $noticePath -Destination (Join-Path $packageDir '第三方许可证说明.txt')

# 发布包只允许运行文件和说明，禁止带入数据、数据库、日志、源码或构建缓存。
$allowed = @('WorkManager.exe', '使用说明.txt', '第三方许可证说明.txt')
$unexpected = @(Get-ChildItem -Path $packageDir -Force | Where-Object { $allowed -notcontains $_.Name })
if ($unexpected.Count -gt 0) {
    Write-Error ('发布目录包含不允许的文件：' + (($unexpected | ForEach-Object { $_.Name }) -join ', '))
    exit 1
}
if (Test-Path (Join-Path $packageDir 'data')) {
    Write-Error '发布目录不得包含 data 目录'
    exit 1
}

Compress-Archive -Path $packageDir -DestinationPath $zipPath -CompressionLevel Optimal

$exeHash = (Get-FileHash -Path (Join-Path $packageDir 'WorkManager.exe') -Algorithm SHA256).Hash
$zipHash = (Get-FileHash -Path $zipPath -Algorithm SHA256).Hash
$exeBytes = (Get-Item (Join-Path $packageDir 'WorkManager.exe')).Length
$zipBytes = (Get-Item $zipPath).Length

$summary = [ordered]@{
    version      = $version
    package_dir  = $packageDir
    zip_path     = $zipPath
    exe_bytes    = $exeBytes
    exe_sha256   = $exeHash
    zip_bytes    = $zipBytes
    zip_sha256   = $zipHash
    files        = @($allowed)
}
$summaryPath = Join-Path $OutputRoot "$packageName.release.json"
($summary | ConvertTo-Json -Depth 3) | Set-Content -Path $summaryPath -Encoding UTF8

Write-Output "VERSION: $version"
Write-Output "PACKAGE_DIR: $packageDir"
Write-Output "ZIP: $zipPath ($zipBytes bytes)"
Write-Output "EXE_BYTES: $exeBytes"
Write-Output "EXE_SHA256: $exeHash"
Write-Output "ZIP_SHA256: $zipHash"
Write-Output "SUMMARY: $summaryPath"
exit 0
