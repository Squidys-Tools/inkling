; electron-builder picks this file up as nsis.include. It builds two programs from it: the
; installer, whose files inkling-install.exe (apps/installer) puts in place, and the uninstaller.

!include LogicLib.nsh

!define INKLING_COMPANION_RUN_KEY "Software\Microsoft\Windows\CurrentVersion\Run"
!define INKLING_COMPANION_RUN_VALUE "inkling companion"

!ifndef BUILD_UNINSTALLER

; inkling-install.exe closes what runs from the install folder, once the new files are ready.
!macro customCheckAppRunning
!macroend

; The login entry of "Keep running after quit" carries the exact program and library, so an update
; can put inkling's background service back. An inkling that is already open keeps its window.
!macro inklingRestoreCompanion
  ${If} ${isUpdated}
    ReadRegStr $R9 HKEY_CURRENT_USER "${INKLING_COMPANION_RUN_KEY}" "${INKLING_COMPANION_RUN_VALUE}"
    ${If} $R9 != ""
    ${AndIf} ${FileExists} "$INSTDIR\resources\companion\inkling-companion.exe"
      Exec `$R9`
    ${EndIf}
  ${EndIf}
!macroend

; Replaces electron-builder's uninstall-then-copy (patches/app-builder-lib). The old version keeps
; every file until its new one is ready, and nothing is registered for a version that is not there.
!macro customInstallFiles
  InitPluginsDir
  File "/oname=$PLUGINSDIR\inkling-install.exe" "${PROJECT_DIR}\.artifacts\installer\inkling-install.exe"

  ; Packs the app without ever unpacking it here: inkling-install.exe reads it from this
  ; installer. It must stay uncompressed, for that and for differential downloads.
  Goto inklingAppPacked
  !ifdef COMPRESS
    SetCompress off
  !endif
  !ifdef APP_ARM64
    File "/oname=$PLUGINSDIR\app.7z" "${APP_ARM64}"
  !else
    File "/oname=$PLUGINSDIR\app.7z" "${APP_64}"
  !endif
  !ifdef COMPRESS
    SetCompress "${COMPRESS}"
  !endif
  inklingAppPacked:

  nsExec::Exec `"$PLUGINSDIR\inkling-install.exe" apply --from "$EXEPATH" --to "$INSTDIR" --cache "$LOCALAPPDATA\${APP_INSTALLER_STORE_FILE}"`
  Pop $R8
  ${If} $R8 != "0"
    ; It ends with a small code of its own unless something ended it, maybe halfway.
    nsExec::Exec `"$PLUGINSDIR\inkling-install.exe" recover --to "$INSTDIR"`
    Pop $R7
    !insertmacro inklingRestoreCompanion
    ; The app closed for this update, so the user gets it back; it reports the failure itself.
    ${If} ${isForceRun}
    ${AndIf} ${FileExists} "$INSTDIR\${APP_EXECUTABLE_FILENAME}"
      ${StdUtils.ExecShellAsUser} $R7 "$INSTDIR\${APP_EXECUTABLE_FILENAME}" "open" "--updated"
    ${EndIf}
    ${If} $R8 == "error"
      StrCpy $R8 6
    ${EndIf}
    SetErrorLevel $R8
    Quit
  ${EndIf}

  ; An install that moves to another folder still takes the old one away.
  ReadRegStr $R8 SHELL_CONTEXT "${INSTALL_REGISTRY_KEY}" InstallLocation
  ${If} $R8 != ""
  ${AndIf} $R8 != $INSTDIR
    !insertmacro uninstallOldVersion SHELL_CONTEXT
    !insertmacro handleUninstallResult SHELL_CONTEXT
  ${EndIf}

  SetOutPath $INSTDIR
  !ifdef UNINSTALLER_ICON
    File "/oname=uninstallerIcon.ico" "${UNINSTALLER_ICON}"
  !endif
  File "/oname=${UNINSTALL_FILENAME}" "${UNINSTALLER_OUT_FILE}"
!macroend

; Only an install that moved to another folder gets here, with the new one already in place. What
; is left of the old folder does no harm, and electron-builder's own message would block a silent run.
!macro customUnInstallCheck
!macroend

!macro customInstall
  !insertmacro inklingRestoreCompanion
!macroend

!else

; A customCheckAppRunning macro replaces electron-builder's default rather than wrapping it,
; so provide the process information it expects before delegating to the stock close logic.
!include "getProcessInfo.nsh"
Var pid

!macro inklingCloseCompanion
  ${If} $CmdPath == ""
    StrCpy $CmdPath "$SYSDIR\cmd.exe"
  ${EndIf}
  DetailPrint `Closing inkling's background service.`
  StrLen $R6 $INSTDIR
  StrCpy $R7 ""
  StrCpy $R5 0
  ${Do}
    StrCpy $R4 $INSTDIR 1 $R5
    ${If} $R4 == `'`
      StrCpy $R7 "$R7''"
    ${Else}
      StrCpy $R7 "$R7$R4"
    ${EndIf}
    IntOp $R5 $R5 + 1
  ${LoopUntil} $R5 >= $R6
  ${If} $IsPowerShellAvailable == 0
    nsExec::Exec `"$PowerShellPath" -NoProfile -NonInteractive -C "$$resources = Join-Path '$R7' 'resources\'; Get-CimInstance -ClassName Win32_Process | ? {$$_.Name -in 'inkling-companion.exe','inkling-library.exe','inkling-command.exe' -and $$_.Path -and $$_.Path.StartsWith($$resources, 'CurrentCultureIgnoreCase')} | % { Stop-Process -Id $$_.ProcessId -Force }"`
  ${Else}
    !ifdef INSTALL_MODE_PER_ALL_USERS
      nsExec::Exec `taskkill /F /IM "inkling-companion.exe" /IM "inkling-library.exe" /IM "inkling-command.exe"`
    !else
      nsExec::Exec `"$CmdPath" /C taskkill /F /IM "inkling-companion.exe" /IM "inkling-library.exe" /IM "inkling-command.exe" /FI "USERNAME eq %USERNAME%"`
    !endif
  ${EndIf}
  Pop $R8
  Sleep 300
!macroend

!macro customCheckAppRunning
  !insertmacro IS_POWERSHELL_AVAILABLE
  ; The Rust library service starts its worker, an inkling.exe, again when that is closed first.
  !insertmacro inklingCloseCompanion
  !insertmacro _CHECK_APP_RUNNING
  !insertmacro inklingCloseCompanion
!macroend

!macro customUnInstall
  ; The running binary can keep the old installation tree busy even after the first close check.
  !insertmacro inklingCloseCompanion
  ; Update runs the uninstaller too, but only a real uninstall removes the user's login entry.
  ${IfNot} ${isUpdated}
    DeleteRegValue HKEY_CURRENT_USER "${INKLING_COMPANION_RUN_KEY}" "${INKLING_COMPANION_RUN_VALUE}"
    ; `inkling path add` can put the `inkling` command on the user's PATH; nothing of it may outlive the app.
    ${If} ${FileExists} "$INSTDIR\resources\bin\user-path.ps1"
      nsExec::Exec '"$SYSDIR\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -NonInteractive -ExecutionPolicy Bypass -File "$INSTDIR\resources\bin\user-path.ps1" remove'
      Pop $R9
    ${EndIf}
  ${EndIf}
!macroend

; Only an installer from before apps/installer runs this to update, when a user goes back to one.
; electron-builder's atomic update removal uses Abort when a file is busy. In a silent
; update that can leave the uninstaller waiting instead of returning, so the installer
; never reaches its companion recovery path. Keep the same atomic move/restore behavior,
; but return an explicit nonzero status the parent installer can own.
!macro customRemoveFiles
  ${If} ${isUpdated}
    CreateDirectory "$PLUGINSDIR\old-install"

    Push ""
    Call un.atomicRMDir
    Pop $R0

    ${If} $R0 != 0
      DetailPrint "File is busy, aborting: $R0"
      Push ""
      Call un.restoreFiles
      Pop $R0
      SetErrorLevel 4
      Quit
    ${EndIf}
  ${EndIf}

  SetOutPath $TEMP
  ${If} ${isUpdated}
    ClearErrors
    RMDir /r $INSTDIR
    ${If} ${Errors}
      Push ""
      Call un.restoreFiles
      Pop $R0
      SetErrorLevel 5
      Quit
    ${EndIf}
  ${Else}
    RMDir /r $INSTDIR
  ${EndIf}
!macroend

!endif
