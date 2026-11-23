param(
    [string]$Target = 'x86_64-pc-windows-msvc',
    [ValidateSet('release', 'release-lto-static', 'dev')][string]$Profile = 'release',
    [string]$Output = '',
    [ValidateSet('portable', 'nsis')][string]$Format = 'portable',
    [switch]$DryRun
)
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
# Do not invent a second uninstall identity. Existing Tauri NSIS entry remains supported.
if ($Format -eq 'nsis') {
    throw 'GPUI NSIS migration OPEN: verify the existing installer InstallDir and uninstall registry key first. Legacy entry: .github/scripts/bundle-windows.ps1 (default Tauri). Hooks: weather-renderer/gui/src-tauri/nsis-hooks.nsh. Portable is not installer acceptance.'
}
if ($Target -notin @('x86_64-pc-windows-msvc', 'aarch64-pc-windows-msvc')) { throw "unsupported MSVC target: $Target" }
$root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$previousLocation = Get-Location
function Invoke-Checked([scriptblock]$Command) {
    & $Command
    if ($LASTEXITCODE -ne 0) { throw "native command failed: $LASTEXITCODE" }
}
try {
    Set-Location $root
    $metadataText = & cargo metadata --locked --offline --no-deps --format-version 1
    if ($LASTEXITCODE -ne 0) { throw 'cargo metadata failed' }
    $metadata = $metadataText | ConvertFrom-Json
    $version = ($metadata.packages | Where-Object name -eq 'weather-app').version
    if (-not $Output) { $Output = Join-Path $metadata.target_directory 'gpui-candidate-windows' }
    if ($DryRun) {
        Write-Output "renderer=gui-gpui features=daemon,tui,gui-gpui target=$Target profile=$Profile version=$version crt-static portable-only; no SCM changes"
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
        Invoke-Checked { cargo build --locked --offline -p weather-app --no-default-features --features daemon,tui,gui-gpui --target $Target --profile $Profile }
    } finally { [Environment]::SetEnvironmentVariable('CARGO_ENCODED_RUSTFLAGS', $oldEncoded) }
    $profileDir = if ($Profile -eq 'dev') { 'debug' } else { $Profile }
    $binary = Join-Path $metadata.target_directory "$Target/$profileDir/weather-app.exe"
    if (Test-Path $Output) { throw "choose a fresh output directory: $Output" }
    New-Item -ItemType Directory $Output | Out-Null
    $Output = (Resolve-Path $Output).Path
    $archiveArch = if ($Target.StartsWith('aarch64')) { 'arm64' } else { 'x86_64' }
    $archive = Join-Path $Output "weather-windows-$archiveArch.tar.gz"
    $payload = Join-Path $Output 'payload'
    New-Item -ItemType Directory $payload | Out-Null
    Copy-Item $binary "$payload/weather.app.exe"
    Copy-Item LICENSE "$payload/LICENSE"
    'GPUI local candidate. Native GUI/Windows runtime compatibility OPEN. Static CRT requested, actual DLL inspection below. No SCM changes.' | Set-Content "$payload/CANDIDATE.txt"
    Invoke-Checked { python3 scripts/packaging/generate_notices.py --target $Target --output "$payload/THIRD_PARTY_NOTICES" }
    # Require actual DLL evidence, do not equate crt-static with a portable binary.
    $dependencies = & dumpbin /DEPENDENTS "$payload/weather.app.exe"
    if ($LASTEXITCODE -ne 0) { throw 'dumpbin dependency inspection failed' }
    $dependencies | Set-Content "$Output/dependencies.txt"
    if ($dependencies -match '(?i)(VCRUNTIME|MSVCP|ucrtbased)\S*\.dll') { throw 'external VC runtime dependency found' }
    Invoke-Checked { tar -C $payload -czf $archive weather.app.exe LICENSE CANDIDATE.txt THIRD_PARTY_NOTICES }
    $entries = & tar -tzf $archive
    if ($LASTEXITCODE -ne 0 -or 'weather.app.exe' -notin $entries) { throw 'portable archive layout invalid' }
    Remove-Item -Recurse $payload
    Get-ChildItem $Output -File | Sort-Object Name | ForEach-Object {
        "$((Get-FileHash -Algorithm SHA256 $_.FullName).Hash.ToLower())  $($_.Name)"
    } | Set-Content "$Output/SHA256SUMS"
} finally { Set-Location $previousLocation }
