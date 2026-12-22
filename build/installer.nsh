; electron-builder picks this file up as nsis.include. customInstall runs after the install
; is registered; NSIS registers it and exits 0 even when it wrote no files (for example when
; the install folder cannot be created), which leaves an "inkling" entry pointing at nothing.

; A customCheckAppRunning macro replaces electron-builder's default rather than wrapping it,
; so provide the process information it expects before delegating to the stock close logic.
!include "getProcessInfo.nsh"
!include LogicLib.nsh
Var pid

!define INKLING_COMPANION_RUN_KEY "Software\Microsoft\Windows\CurrentVersion\Run"
!define INKLING_COMPANION_RUN_VALUE "inkling companion"
!ifndef BUILD_UNINSTALLER
  !define MUI_CUSTOMFUNCTION_ABORT inklingInstallerUserAbort
!endif

Var inklingCompanionClosed
Var inklingCompanionRestored

!macro inklingBackupCompanion
  ${If} ${isUpdated}
    ReadRegStr $R9 HKEY_CURRENT_USER "${INKLING_COMPANION_RUN_KEY}" "${INKLING_COMPANION_RUN_VALUE}"
    ${If} $R9 != ""
    ${AndIf} ${FileExists} "$INSTDIR\resources\companion\inkling-companion.exe"
      CopyFiles /SILENT "$INSTDIR\resources\companion\inkling-companion.exe" "$PLUGINSDIR\inkling-companion-backup.exe"
    ${EndIf}
  ${EndIf}
!macroend

!macro inklingRestoreCompanion
  ${If} $inklingCompanionClosed == "1"
  ${AndIf} $inklingCompanionRestored != "1"
  ${AndIf} ${isUpdated}
    ReadRegStr $R9 HKEY_CURRENT_USER "${INKLING_COMPANION_RUN_KEY}" "${INKLING_COMPANION_RUN_VALUE}"
    ${If} $R9 != ""
      ${IfNot} ${FileExists} "$INSTDIR\resources\companion\inkling-companion.exe"
        ${If} ${FileExists} "$PLUGINSDIR\inkling-companion-backup.exe"
          CreateDirectory "$INSTDIR\resources\companion"
          CopyFiles /SILENT "$PLUGINSDIR\inkling-companion-backup.exe" "$INSTDIR\resources\companion\inkling-companion.exe"
        ${EndIf}
      ${EndIf}
      ${If} ${FileExists} "$INSTDIR\resources\companion\inkling-companion.exe"
        DetailPrint `Restarting inkling capture companion.`
        Exec `$R9`
        StrCpy $inklingCompanionRestored "1"
      ${EndIf}
    ${EndIf}
  ${EndIf}
!macroend

!macro inklingRecoverCompanion
  ${If} $inklingCompanionClosed == "1"
  ${AndIf} ${isUpdated}
    ${If} ${FileExists} "$PLUGINSDIR\inkling-companion-backup.exe"
      CreateDirectory "$INSTDIR\resources\companion"
      Delete "$INSTDIR\resources\companion\inkling-companion.exe"
      CopyFiles /SILENT "$PLUGINSDIR\inkling-companion-backup.exe" "$INSTDIR\resources\companion\inkling-companion.exe"
    ${EndIf}
    !insertmacro inklingRestoreCompanion
  ${EndIf}
!macroend

!macro inklingCloseCompanion
  ${If} $CmdPath == ""
    StrCpy $CmdPath "$SYSDIR\cmd.exe"
  ${EndIf}
  DetailPrint `Closing inkling capture companion.`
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
    nsExec::Exec `"$PowerShellPath" -NoProfile -NonInteractive -C "$$companion = Join-Path '$R7' 'resources\companion\inkling-companion.exe'; Get-CimInstance -ClassName Win32_Process | ? {$$_.Name -eq 'inkling-companion.exe' -and $$_.Path -and $$_.Path.Equals($$companion, 'CurrentCultureIgnoreCase')} | % { Stop-Process -Id $$_.ProcessId -Force }"`
  ${Else}
    !ifdef INSTALL_MODE_PER_ALL_USERS
      nsExec::Exec `taskkill /F /IM "inkling-companion.exe"`
    !else
      nsExec::Exec `"$CmdPath" /C taskkill /F /IM "inkling-companion.exe" /FI "USERNAME eq %USERNAME%"`
    !endif
  ${EndIf}
  Pop $R8
  Sleep 300
  StrCpy $inklingCompanionClosed "1"
  StrCpy $inklingCompanionRestored "0"
!macroend

; Close inkling first. If that close is canceled or fails, the installer quits before
; touching the companion; once the companion is closed, installer-owned recovery below
; must either restart it or leave its binary available for the next login entry.
!macro customCheckAppRunning
  !insertmacro IS_POWERSHELL_AVAILABLE
  !insertmacro _CHECK_APP_RUNNING
  !insertmacro inklingBackupCompanion
  !insertmacro inklingCloseCompanion
!macroend

!macro customUnInstallCheck
  IfErrors 0 +3
  DetailPrint `Uninstall was not successful. Not able to launch uninstaller!`
  Return

  ${if} $R0 != 0
    !insertmacro inklingRecoverCompanion
    MessageBox MB_OK|MB_ICONEXCLAMATION "$(uninstallFailed): $R0" /SD IDOK
    DetailPrint `Uninstall was not successful. Uninstaller error code: $R0.`
    SetErrorLevel 2
    Quit
  ${endif}
!macroend

!macro customInstall
  ${IfNot} ${FileExists} "$INSTDIR\${APP_EXECUTABLE_FILENAME}"
    DeleteRegKey SHELL_CONTEXT "${UNINSTALL_REGISTRY_KEY}"
    !ifdef UNINSTALL_REGISTRY_KEY_2
      DeleteRegKey SHELL_CONTEXT "${UNINSTALL_REGISTRY_KEY_2}"
    !endif
    DeleteRegKey SHELL_CONTEXT "${INSTALL_REGISTRY_KEY}"
    Delete "$newStartMenuLink"
    Delete "$newDesktopLink"
    !insertmacro inklingRecoverCompanion
    ; apps/setup reads exit code 3 as "no files were written".
    SetErrorLevel 3
    Quit
  ${EndIf}

  ; An automatic quit-install does not relaunch inkling. When the user's login entry exists,
  ; it already carries the exact companion binary, library and wake/defer arguments, so the
  ; installer can restore the enabled background capture path after replacing the files.
  !insertmacro inklingRestoreCompanion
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

!macro customHeader
  !ifndef BUILD_UNINSTALLER
  Function inklingInstallerUserAbort
    !insertmacro inklingRecoverCompanion
  FunctionEnd

  Function .onInstFailed
    !insertmacro inklingRecoverCompanion
  FunctionEnd
  !endif
!macroend
