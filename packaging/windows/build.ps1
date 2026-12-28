$ErrorActionPreference = "Stop"

$RootDir = (Resolve-Path (Join-Path $PSScriptRoot "..\..")).Path
$OutDir = if ($env:OUT_DIR) { $env:OUT_DIR } else { Join-Path $RootDir "dist\packages\windows" }
$TargetDir = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $RootDir "target" }
$Version = (Get-Content -Raw (Join-Path $RootDir "VERSION")).Trim()
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null

Set-Location $RootDir
bun run --cwd apps/renderer build
cargo build --release -p inkling-service -p inkling-cli

Push-Location (Join-Path $RootDir "crates\inkling-desktop")
try {
  if (Get-Command cargo-tauri -ErrorAction SilentlyContinue) {
    cargo tauri build --bundles nsis,msi --features tauri-gui
  } else {
    bun x @tauri-apps/cli@2 build --bundles nsis,msi --features tauri-gui
  }
} finally {
  Pop-Location
}

$BundleRoot = Join-Path $TargetDir "release\bundle"
$NsisExe = Get-ChildItem -Path (Join-Path $BundleRoot "nsis") -Filter "*.exe" -ErrorAction SilentlyContinue | Select-Object -First 1
if (-not $NsisExe) {
  throw "Expected NSIS installer .exe in $BundleRoot\nsis"
}
Copy-Item -Force -Path $NsisExe.FullName -Destination (Join-Path $OutDir "inkling-setup-$Version-windows-x86_64.exe")
Copy-Item -Force -Path $NsisExe.FullName -Destination (Join-Path $OutDir "inkling-windows-x86_64-setup.exe")

$MsiPkg = Get-ChildItem -Path (Join-Path $BundleRoot "msi") -Filter "*.msi" -ErrorAction SilentlyContinue | Select-Object -First 1
if ($MsiPkg) {
  Copy-Item -Force -Path $MsiPkg.FullName -Destination (Join-Path $OutDir "inkling-$Version-windows-x86_64.msi")
  Copy-Item -Force -Path $MsiPkg.FullName -Destination (Join-Path $OutDir "inkling-windows-x86_64.msi")
}

$BinDir = Join-Path $TargetDir "release"
$Versioned = Join-Path $OutDir "inkling-$Version-windows-x86_64.zip"
$Canonical = Join-Path $OutDir "inkling-windows-x86_64.zip"
Compress-Archive -Force -Path `
  (Join-Path $BinDir "inkling-desktop.exe"), `
  (Join-Path $BinDir "inkling-library.exe"), `
  (Join-Path $BinDir "inkling-command.exe") `
  -DestinationPath $Versioned
Copy-Item -Force -Path $Versioned -Destination $Canonical

Write-Host "Windows unsigned packages (NSIS .exe, .msi, portable .zip) ready in $OutDir"
