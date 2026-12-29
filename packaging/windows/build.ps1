$ErrorActionPreference = "Stop"

$RootDir = (Resolve-Path (Join-Path $PSScriptRoot "..\..")).Path
$OutDir = if ($env:OUT_DIR) { $env:OUT_DIR } else { Join-Path $RootDir "dist\packages\windows" }
$TargetDir = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $RootDir "target" }
$Version = (Get-Content -Raw (Join-Path $RootDir "VERSION")).Trim()
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null

Set-Location $RootDir
cargo build --release -p inkling-app -p inkling-service -p inkling-cli

$BinDir = Join-Path $TargetDir "release"
$AppExe = Join-Path $BinDir "inkling-app.exe"
$LibExe = Join-Path $BinDir "inkling-library.exe"
$CliExe = Join-Path $BinDir "inkling-command.exe"
$IconPath = Join-Path $RootDir "packaging\icons\icon.ico"

$VersionedZip = Join-Path $OutDir "inkling-$Version-windows-x86_64.zip"
$CanonicalZip = Join-Path $OutDir "inkling-windows-x86_64.zip"
Compress-Archive -Force -Path $AppExe, $LibExe, $CliExe -DestinationPath $VersionedZip
Copy-Item -Force -Path $VersionedZip -Destination $CanonicalZip

$Makensis = Get-Command makensis -ErrorAction SilentlyContinue
if (-not $Makensis -and (Test-Path "C:\Program Files (x86)\NSIS\makensis.exe")) {
  $Makensis = Get-Item "C:\Program Files (x86)\NSIS\makensis.exe"
}
if ($Makensis) {
  $NsisScript = Join-Path ([System.IO.Path]::GetTempPath()) "inkling-installer-$Version.nsi"
  $InstallerOut = Join-Path $OutDir "inkling-setup-$Version-windows-x86_64.exe"
  $IconLine = if (Test-Path $IconPath) { "Icon `"$IconPath`"" } else { "" }
  @"
Unicode True
Name "Inkling $Version"
OutFile "$InstallerOut"
$IconLine
InstallDir "`$LOCALAPPDATA\Programs\Inkling"
RequestExecutionLevel user

Section "Install"
  SetOutPath "`$INSTDIR"
  File "$AppExe"
  File "$LibExe"
  File "$CliExe"
  CreateDirectory "`$SMPROGRAMS\Inkling"
  CreateShortcut "`$SMPROGRAMS\Inkling\Inkling.lnk" "`$INSTDIR\inkling-app.exe"
  WriteUninstaller "`$INSTDIR\Uninstall.exe"
SectionEnd

Section "Uninstall"
  Delete "`$SMPROGRAMS\Inkling\Inkling.lnk"
  RMDir "`$SMPROGRAMS\Inkling"
  Delete "`$INSTDIR\inkling-app.exe"
  Delete "`$INSTDIR\inkling-library.exe"
  Delete "`$INSTDIR\inkling-command.exe"
  Delete "`$INSTDIR\Uninstall.exe"
  RMDir "`$INSTDIR"
SectionEnd
"@ | Set-Content -Encoding UTF8 -Path $NsisScript
  & $Makensis.FullName $NsisScript
  Remove-Item -Force $NsisScript -ErrorAction SilentlyContinue
  Copy-Item -Force -Path $InstallerOut -Destination (Join-Path $OutDir "inkling-windows-x86_64-setup.exe")
} else {
  Write-Warning "makensis not found; skipping NSIS installer generation"
}

Write-Host "Windows native Rune packages (NSIS .exe, portable .zip) ready in $OutDir"
