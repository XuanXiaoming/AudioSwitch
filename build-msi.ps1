# Builds the release binary, a per-user MSI installer, and a portable zip.
# Requirements: Rust toolchain + .NET runtime (8/10) on PATH.
# WiX is fetched from NuGet on first use into .tools\wix (no admin needed).
param(
    [string]$Version = "0.3.0",
    [switch]$SkipBuild
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $MyInvocation.MyCommand.Path
Set-Location $root

if (-not $SkipBuild) {
    cargo build --release -p AudioSwitch -p audioswitch-settings
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }
}

$dist = Join-Path $root "dist"
New-Item -ItemType Directory -Force -Path $dist | Out-Null
$exe = Join-Path $root "target\release\AudioSwitch.exe"
$settingsExe = Join-Path $root "target\release\AudioSwitchSettings.exe"
if (-not (Test-Path $exe)) { throw "release binary not found: $exe" }
if (-not (Test-Path $settingsExe)) { throw "settings binary not found: $settingsExe" }

# Portable zip
$portableDir = Join-Path $dist "AudioSwitch-$Version-x64-portable"
New-Item -ItemType Directory -Force -Path $portableDir | Out-Null
Copy-Item $exe (Join-Path $portableDir "AudioSwitch.exe") -Force
Copy-Item $settingsExe (Join-Path $portableDir "AudioSwitchSettings.exe") -Force
Copy-Item (Join-Path $root "README.md") $portableDir -Force
Copy-Item (Join-Path $root "LICENSE-MIT") $portableDir -Force
Copy-Item (Join-Path $root "LICENSE-APACHE") $portableDir -Force
$zip = Join-Path $dist "AudioSwitch-$Version-x64-portable.zip"
if (Test-Path $zip) { Remove-Item $zip -Force }
Compress-Archive -Path (Join-Path $portableDir "*") -DestinationPath $zip

# WiX (dotnet tool layout from NuGet, run with dotnet wix.dll)
$wixVersion = "5.0.2"
$wixDir = Join-Path $root ".tools\wix"
$wixDll = Join-Path $wixDir "wix.dll"
if (-not (Test-Path $wixDll)) {
    New-Item -ItemType Directory -Force -Path $wixDir | Out-Null
    $nupkg = Join-Path $wixDir "wix.zip"
    Invoke-WebRequest -Uri "https://api.nuget.org/v3-flatcontainer/wix/$wixVersion/wix.$wixVersion.nupkg" -OutFile $nupkg
    $extract = Join-Path $wixDir "pkg"
    if (Test-Path $extract) { Remove-Item $extract -Recurse -Force }
    Expand-Archive -Path $nupkg -DestinationPath $extract
    Copy-Item (Join-Path $extract "tools\net6.0\any\*") $wixDir -Recurse -Force
    Remove-Item $nupkg -Force
}

$msi = Join-Path $dist "AudioSwitch-$Version-x64.msi"
if (Test-Path $msi) { Remove-Item $msi -Force }
$wixTemp = Join-Path $root ".tools\tmp"
New-Item -ItemType Directory -Force -Path $wixTemp | Out-Null
$env:TEMP = $wixTemp
$env:TMP = $wixTemp
$wxs = Join-Path $root "installer\AudioSwitch.wxs"
$icon = Join-Path $root "assets\icon.ico"
& dotnet $wixDll build $wxs `
    -arch x64 `
    -d "Version=$Version" `
    -d "ExePath=$exe" `
    -d "SettingsExePath=$settingsExe" `
    -d "IconPath=$icon" `
    -o $msi
if ($LASTEXITCODE -ne 0) { throw "WiX build failed" }

Write-Output "Artifacts:"
Get-ChildItem $dist | Select-Object Name, Length | Format-Table -AutoSize
