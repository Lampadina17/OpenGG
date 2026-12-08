param(
    [Parameter(Mandatory = $true)]
    [string]$OutputDirectory,

    [Parameter(Mandatory = $true)]
    [string]$Target
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"

$version = "0.9.6"
$releaseHash = "086d9f1b5a99e643edc2cfaaac16051685b551e4c5ac0b32a57c58c0e529c001"
$licenseHash = "1f256ecad192880510e84ad60474eab7589218784b9a50bc7ceee34c2b91f1d5"
$noticesHash = "a60d5ee62f4d700caff38566f42874d554b8b530437c72804fb28b958cfbda9b"
$repository = "https://github.com/LibreHardwareMonitor/LibreHardwareMonitor"
$source = "https://raw.githubusercontent.com/LibreHardwareMonitor/LibreHardwareMonitor/" +
    "3d331e3370efb858411f19511373eff65a218701"

function Get-VerifiedFile {
    param(
        [Parameter(Mandatory = $true)][string]$Url,
        [Parameter(Mandatory = $true)][string]$Destination,
        [Parameter(Mandatory = $true)][string]$ExpectedHash
    )

    if (-not (Test-Path -LiteralPath $Destination -PathType Leaf)) {
        $download = "$Destination.download"
        try {
            Invoke-WebRequest -UseBasicParsing -Uri $Url -OutFile $download -TimeoutSec 180
            $actualHash = (Get-FileHash -LiteralPath $download -Algorithm SHA256).Hash
            if ($actualHash -ne $ExpectedHash) {
                throw "Downloaded sensor dependency checksum mismatch: $Destination"
            }
            Move-Item -LiteralPath $download -Destination $Destination -Force
        }
        finally {
            if (Test-Path -LiteralPath $download -PathType Leaf) {
                Remove-Item -LiteralPath $download
            }
        }
    }

    if ((Get-FileHash -LiteralPath $Destination -Algorithm SHA256).Hash -ne $ExpectedHash) {
        throw "Cached sensor dependency checksum mismatch: $Destination"
    }
}

function Export-SensorLibraries {
    param([string]$Archive, [string]$Destination)

    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $zip = [IO.Compression.ZipFile]::OpenRead($Archive)
    try {
        foreach ($entry in $zip.Entries) {
            if ($entry.FullName -match "[/\\]") {
                continue
            }

            # Retain library dependencies, not the upstream GUI, plotting UI or scheduler.
            $isLibrary = $entry.Name -like "*.dll" -and
                $entry.Name -notmatch "^(Aga\.|BlackSharp\.|OxyPlot\.|Microsoft\.Win32\.TaskScheduler)"
            if ($isLibrary) {
                $path = Join-Path $Destination $entry.Name
                [IO.Compression.ZipFileExtensions]::ExtractToFile($entry, $path, $true)
            }
            elseif ($entry.Name -eq "LibreHardwareMonitor.exe.config") {
                $path = Join-Path $Destination "opengg-cpu-sensors.exe.config"
                [IO.Compression.ZipFileExtensions]::ExtractToFile($entry, $path, $true)
            }
        }
    }
    finally {
        $zip.Dispose()
    }
}

if ($Target -notin @("x86_64-pc-windows-msvc", "x86_64-pc-windows-gnu")) {
    throw "The bundled CPU sensor helper requires a Windows x86-64 target: $Target"
}

$null = New-Item -ItemType Directory -Force -Path $OutputDirectory
$OutputDirectory = (Resolve-Path -LiteralPath $OutputDirectory).Path
$archive = Join-Path $OutputDirectory "libre-$version.zip"
$payload = Join-Path $OutputDirectory "payload-$version"
$null = New-Item -ItemType Directory -Force -Path $payload

# Downloads are checksum-verified data only: no installer, driver or managed code runs during build.
Get-VerifiedFile `
    -Url "$repository/releases/download/v$version/LibreHardwareMonitor.zip" `
    -Destination $archive `
    -ExpectedHash $releaseHash
Export-SensorLibraries -Archive $archive -Destination $payload
Get-VerifiedFile `
    -Url "$source/LICENSE" `
    -Destination (Join-Path $payload "LibreHardwareMonitor-LICENSE.txt") `
    -ExpectedHash $licenseHash
Get-VerifiedFile `
    -Url "$source/THIRD-PARTY-NOTICES.txt" `
    -Destination (Join-Path $payload "LibreHardwareMonitor-THIRD-PARTY-NOTICES.txt") `
    -ExpectedHash $noticesHash
Copy-Item -LiteralPath (Join-Path $PSScriptRoot "THIRD-PARTY-NOTICES.txt") -Destination $payload -Force

# A separate target directory avoids the parent Cargo build's artifact lock.
# This workspace member does not depend on the application, so the build cannot recurse.
$targetDirectory = Join-Path $OutputDirectory "rust-target"
$manifest = Join-Path $PSScriptRoot "Cargo.toml"
& cargo build --manifest-path $manifest --package opengg-cpu-sensors `
    --release --locked --offline --target $Target --target-dir $targetDirectory
if ($LASTEXITCODE -ne 0) {
    throw "Rust CPU sensor helper compilation failed (exit $LASTEXITCODE)"
}

$helper = Join-Path $targetDirectory "$Target/release/opengg-cpu-sensors.exe"
Copy-Item -LiteralPath $helper -Destination $payload -Force
