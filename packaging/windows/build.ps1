$ErrorActionPreference = "Stop"

$RootDir = (Resolve-Path (Join-Path $PSScriptRoot "..\..")).Path
$OutDir = if ($env:OUT_DIR) { $env:OUT_DIR } else { Join-Path $RootDir "dist\packages\windows" }
$TargetDir = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $RootDir "target" }
$Version = (Get-Content -Raw (Join-Path $RootDir "VERSION")).Trim()
# MSI versions are numeric only.
$NumericVersion = ($Version -split "[-+]")[0]
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null

function Assert-Success($What) {
  if ($LASTEXITCODE -ne 0) { throw "$What failed with exit code $LASTEXITCODE" }
}

function Find-Tool($Name, $Fallbacks) {
  $Command = Get-Command $Name -ErrorAction SilentlyContinue
  if ($Command) { return $Command.Source }
  foreach ($Path in $Fallbacks) {
    if ($Path -and (Test-Path $Path)) { return $Path }
  }
  throw "$Name not found"
}

Set-Location $RootDir
cargo build --release -p inkling-app -p inkling-service -p inkling-cli
Assert-Success "cargo build"

$BinDir = Join-Path $TargetDir "release"
$Stage = Join-Path $TargetDir "package-windows"
Remove-Item -Recurse -Force -ErrorAction SilentlyContinue $Stage
New-Item -ItemType Directory -Force -Path $Stage | Out-Null
Copy-Item (Join-Path $BinDir "inkling-app.exe") $Stage
Copy-Item (Join-Path $RootDir "packaging\icons\icon.ico") $Stage
Set-Content -Path (Join-Path $Stage "installed-by-msi") -Value "msi" -NoNewline

$MakeNsis = Find-Tool "makensis" @("${env:ProgramFiles(x86)}\NSIS\makensis.exe")
$Setup = Join-Path $OutDir "inkling-setup-$Version-windows-x86_64.exe"
& $MakeNsis "-DVERSION=$Version" "-DSOURCE_DIR=$Stage" "-DOUT_FILE=$Setup" (Join-Path $PSScriptRoot "installer.nsi")
Assert-Success "makensis"
Copy-Item -Force $Setup (Join-Path $OutDir "inkling-windows-x86_64-setup.exe")

# WiX 3, preinstalled on GitHub's Windows runners.
$WixBin = if ($env:WIX) { Join-Path $env:WIX "bin" } else { "${env:ProgramFiles(x86)}\WiX Toolset v3.14\bin" }
$Candle = Find-Tool "candle" @((Join-Path $WixBin "candle.exe"))
$Light = Find-Tool "light" @((Join-Path $WixBin "light.exe"))
$WixObj = Join-Path $Stage "inkling.wixobj"
$Msi = Join-Path $OutDir "inkling-$Version-windows-x86_64.msi"
& $Candle -nologo -arch x64 "-dVersion=$NumericVersion" "-dSourceDir=$Stage" -out $WixObj (Join-Path $PSScriptRoot "inkling.wxs")
Assert-Success "candle"
& $Light -nologo -spdb -out $Msi $WixObj
Assert-Success "light"
Copy-Item -Force $Msi (Join-Path $OutDir "inkling-windows-x86_64.msi")

$Versioned = Join-Path $OutDir "inkling-$Version-windows-x86_64.zip"
$Canonical = Join-Path $OutDir "inkling-windows-x86_64.zip"
Compress-Archive -Force -Path `
  (Join-Path $BinDir "inkling-app.exe"), `
  (Join-Path $BinDir "inkling-library.exe"), `
  (Join-Path $BinDir "inkling-command.exe") `
  -DestinationPath $Versioned
Copy-Item -Force -Path $Versioned -Destination $Canonical

Write-Host "Windows unsigned packages (NSIS .exe, .msi, portable .zip) ready in $OutDir"
