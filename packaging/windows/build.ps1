$ErrorActionPreference = "Stop"

$RootDir = (Resolve-Path (Join-Path $PSScriptRoot "..\..")).Path
$OutDir = if ($env:OUT_DIR) { $env:OUT_DIR } else { Join-Path $RootDir "dist\packages\windows" }
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null

Set-Location $RootDir
bun run --cwd apps/renderer build
cargo build --release -p inkling-desktop -p inkling-service -p inkling-cli

if (Get-Command cargo-tauri -ErrorAction SilentlyContinue) {
  Push-Location (Join-Path $RootDir "crates\inkling-desktop")
  cargo tauri build --bundles nsis
  Pop-Location
  $BundleRoot = Join-Path (if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $RootDir "target" }) "release\bundle"
  Get-ChildItem -Path $BundleRoot -Recurse -Include *.exe | Copy-Item -Destination $OutDir
}

$BinDir = Join-Path (if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $RootDir "target" }) "release"
$Version = (Get-Content -Raw (Join-Path $RootDir "VERSION")).Trim()
$ZipPath = Join-Path $OutDir "inkling-$Version-windows-x86_64.zip"
Compress-Archive -Force -Path `
  (Join-Path $BinDir "inkling-desktop.exe"), `
  (Join-Path $BinDir "inkling-service.exe"), `
  (Join-Path $BinDir "inkling-cli.exe") `
  -DestinationPath $ZipPath

Get-ChildItem -Path $OutDir -File | Where-Object { $_.Name -ne "SHA256SUMS.txt" } | ForEach-Object {
  $Hash = (Get-FileHash -Algorithm SHA256 -Path $_.FullName).Hash.ToLowerInvariant()
  "$Hash  $($_.Name)"
} | Set-Content -Path (Join-Path $OutDir "SHA256SUMS.txt") -Encoding ASCII

Write-Host "Windows unsigned packages ready in $OutDir"
