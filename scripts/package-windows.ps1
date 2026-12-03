param(
    [string]$Target = 'x86_64-pc-windows-msvc',
    [ValidateSet('release', 'release-lto-static', 'dev')][string]$Profile = 'release',
    [string]$Output = '',
    [ValidateSet('portable', 'nsis')][string]$Format = 'portable',
    [switch]$DryRun
)
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

if ($Target -notin @('x86_64-pc-windows-msvc', 'aarch64-pc-windows-msvc')) {
    throw "unsupported MSVC target: $Target"
}
$root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$previousLocation = Get-Location

function Invoke-Checked([scriptblock]$Command) {
    & $Command
    if ($LASTEXITCODE -ne 0) { throw "native command failed: $LASTEXITCODE" }
}

function Resolve-MakeNsis {
    if ($env:MAKENSIS -and (Test-Path $env:MAKENSIS)) { return $env:MAKENSIS }
    $cmd = Get-Command makensis -ErrorAction SilentlyContinue
    if ($cmd) { return $cmd.Source }
    foreach ($candidate in @(
        'C:\Program Files (x86)\NSIS\makensis.exe',
        'C:\Program Files\NSIS\makensis.exe'
    )) {
        if (Test-Path $candidate) { return $candidate }
    }
    throw 'makensis.exe not found; install NSIS or set MAKENSIS'
}

try {
    Set-Location $root
    $metadataText = & cargo metadata --locked --no-deps --format-version 1
    if ($LASTEXITCODE -ne 0) { throw 'cargo metadata failed' }
    $metadata = $metadataText | ConvertFrom-Json
    $version = ($metadata.packages | Where-Object name -eq 'weather-app').version
    $profileDir = if ($Profile -eq 'dev') { 'debug' } else { $Profile }
    if (-not $Output) { $Output = Join-Path $metadata.target_directory "$Target/$profileDir/bundle" }
    if ($DryRun) {
        Write-Output "renderer=gpui features=desktop target=$Target profile=$Profile version=$version format=$Format crt-static"
        return
    }
    if (-not $IsWindows) { throw 'Windows host required' }
    $flagName = 'CARGO_TARGET_' + $Target.Replace('-', '_').ToUpper() + '_RUSTFLAGS'
    $oldEncoded = [Environment]::GetEnvironmentVariable('CARGO_ENCODED_RUSTFLAGS')
    if ($null -ne $oldEncoded) {
        $flags = @($oldEncoded.Split([char]31) | Where-Object { $_ })
    } else {
        $rawFlags = [Environment]::GetEnvironmentVariable('RUSTFLAGS')
        if ($null -eq $rawFlags) { $rawFlags = [Environment]::GetEnvironmentVariable($flagName) }
        $flags = @($rawFlags -split '\s+' | Where-Object { $_ })
    }
    $flags += @('-C', 'target-feature=+crt-static', "--remap-path-prefix=$root=/weather")
    if ($env:USERPROFILE) { $flags += "--remap-path-prefix=$env:USERPROFILE=/build-home" }
    try {
        [Environment]::SetEnvironmentVariable('CARGO_ENCODED_RUSTFLAGS', ($flags -join [char]31))
        Invoke-Checked { cargo build --locked -p weather-app --no-default-features --features desktop --target $Target --profile $Profile }
    } finally {
        [Environment]::SetEnvironmentVariable('CARGO_ENCODED_RUSTFLAGS', $oldEncoded)
    }

    $binary = Join-Path $metadata.target_directory "$Target/$profileDir/weather-app.exe"
    if (Test-Path $Output) { Remove-Item -Recurse -Force $Output }
    New-Item -ItemType Directory $Output | Out-Null
    $Output = (Resolve-Path $Output).Path
    $archiveArch = if ($Target.StartsWith('aarch64')) { 'arm64' } else { 'x86_64' }
    $payload = Join-Path $Output 'payload'
    New-Item -ItemType Directory $payload | Out-Null
    Copy-Item $binary "$payload/weather.app.exe"
    Copy-Item LICENSE "$payload/LICENSE"
    Copy-Item "weather-renderer/gpui/3rdparty/THIRD_PARTY_NOTICES.txt" "$payload/THIRD_PARTY_NOTICES.txt"

    $dumpbin = Get-Command dumpbin -ErrorAction SilentlyContinue
    if ($dumpbin) {
        $dependencies = & $dumpbin.Source /DEPENDENTS "$payload/weather.app.exe"
        if ($LASTEXITCODE -ne 0) { throw 'dumpbin dependency inspection failed' }
        $dependencies | Set-Content "$Output/dependencies.txt"
        if ($dependencies -match '(?i)(VCRUNTIME|MSVCP|ucrtbased)\S*\.dll') {
            throw 'external VC runtime dependency found'
        }
    }

    if ($Format -eq 'nsis') {
        $makensis = Resolve-MakeNsis
        Copy-Item "weather-renderer/gpui/assets/bundle-icons/icon.ico" "$payload/icon.ico"
        Copy-Item "scripts/packaging/windows/nsis-hooks.nsh" "$payload/nsis-hooks.nsh"
        Copy-Item "scripts/packaging/windows/installer.nsi" "$payload/installer.nsi"
        $installer = Join-Path $Output "Weather_${version}_${archiveArch}-setup.exe"
        Invoke-Checked {
            & $makensis "/DVERSION=$version" "/DOUTFILE=$installer" (Join-Path $payload 'installer.nsi')
        }
        if (-not (Test-Path $installer)) { throw 'NSIS installer output missing' }
    } else {
        $archive = Join-Path $Output "weather-windows-$archiveArch.tar.gz"
        Invoke-Checked { tar -C $payload -czf $archive weather.app.exe LICENSE THIRD_PARTY_NOTICES.txt }
        $entries = & tar -tzf $archive
        if ($LASTEXITCODE -ne 0 -or 'weather.app.exe' -notin $entries) {
            throw 'portable archive layout invalid'
        }
    }

    Remove-Item -Recurse $payload
    Get-ChildItem $Output -File | Where-Object Name -ne 'SHA256SUMS' | Sort-Object Name | ForEach-Object {
        "$((Get-FileHash -Algorithm SHA256 $_.FullName).Hash.ToLower())  $($_.Name)"
    } | Set-Content "$Output/SHA256SUMS"
} finally {
    Set-Location $previousLocation
}
