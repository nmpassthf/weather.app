Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

if ($env:WEATHER_RENDERER -and $env:WEATHER_RENDERER -ne 'gpui') {
    throw 'Only GPUI is supported; legacy renderer removed'
}

foreach ($name in @("TESTED_COMMIT", "SOURCE_RUN", "GITHUB_RUN_ID")) {
    if ([string]::IsNullOrWhiteSpace([Environment]::GetEnvironmentVariable($name))) {
        throw "$name is required"
    }
}

function Invoke-NativeCommand {
    param(
        [Parameter(Mandatory = $true)]
        [scriptblock]$Command,
        [Parameter(Mandatory = $true)]
        [string]$Description
    )

    & $Command
    if ($LASTEXITCODE -ne 0) {
        throw "$Description failed with exit code $LASTEXITCODE"
    }
}

function Write-ArtifactMetadata {
    param(
        [Parameter(Mandatory = $true)]
        [string]$Directory,
        [Parameter(Mandatory = $true)]
        [string]$Target
    )

    [ordered]@{
        target = $Target
        commit = $env:TESTED_COMMIT
        source_run = $env:SOURCE_RUN
        bundle_run = $env:GITHUB_RUN_ID
    } | ConvertTo-Json | Set-Content -Encoding utf8NoBOM "$Directory/manifest.json"

    $checksums = Get-ChildItem $Directory -File |
        Where-Object Name -ne "SHA256SUMS" |
        Sort-Object Name |
        ForEach-Object {
            $hash = (Get-FileHash -Algorithm SHA256 $_.FullName).Hash.ToLower()
            "$hash  $($_.Name)"
        }
    $checksums | Set-Content -Encoding utf8NoBOM "$Directory/SHA256SUMS"
}

$previousLocation = Get-Location
$repositoryRoot = (Resolve-Path (Join-Path $PSScriptRoot "../..")).Path
try {
    Set-Location $repositoryRoot

    # NSIS remains fail-closed on unresolved old installer identity. A portable
    # candidate alone must never satisfy the existing two-artifact CI contract.
    Invoke-NativeCommand -Description "GPUI NSIS bundle" -Command {
        ./scripts/package-windows.ps1 -Format nsis -Output target/release/bundle/windows-nsis
    }
    Invoke-NativeCommand -Description "GPUI portable bundle" -Command {
        ./scripts/package-windows.ps1 -Format portable -Output target/release/bundle/windows-portable
    }
    New-Item -ItemType Directory -Force dist/windows-nsis | Out-Null
    New-Item -ItemType Directory -Force dist/windows-tar | Out-Null
    Copy-Item target/release/bundle/windows-nsis/*.exe dist/windows-nsis/
    Copy-Item target/release/bundle/windows-portable/*.tar.gz dist/windows-tar/

    Write-ArtifactMetadata dist/windows-nsis windows-x86_64-nsis
    Write-ArtifactMetadata dist/windows-tar windows-x86_64-tar
}
finally {
    Set-Location $previousLocation
}
