; electron-builder picks this file up as nsis.include. customInstall runs after the install
; is registered; NSIS registers it and exits 0 even when it wrote no files (for example when
; the install folder cannot be created), which leaves an "inkling" entry pointing at nothing.

; A customCheckAppRunning macro replaces electron-builder's default rather than wrapping it,
; so provide the process information it expects before delegating to the stock close logic.
!include "getProcessInfo.nsh"
Var pid

!define INKLING_COMPANION_RUN_KEY "Software\Microsoft\Windows\CurrentVersion\Run"
!define INKLING_COMPANION_RUN_VALUE "inkling companion"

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
!macroend

; The stock close logic knows inkling.exe and other processes under INSTDIR only when
; PowerShell is available. The companion is a second executable, so close it explicitly
; before the stock update/uninstall flow retries and replaces the installation.
!macro customCheckAppRunning
  !insertmacro IS_POWERSHELL_AVAILABLE
  !insertmacro inklingCloseCompanion
  !insertmacro _CHECK_APP_RUNNING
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
    ; apps/setup reads exit code 3 as "no files were written".
    SetErrorLevel 3
    Quit
  ${EndIf}

  ; An automatic quit-install does not relaunch inkling. When the user's login entry exists,
  ; it already carries the exact companion binary, library and wake/defer arguments, so the
  ; installer can restore the enabled background capture path after replacing the files.
  ${If} ${isUpdated}
    ReadRegStr $R9 HKEY_CURRENT_USER "${INKLING_COMPANION_RUN_KEY}" "${INKLING_COMPANION_RUN_VALUE}"
    ${If} $R9 != ""
      DetailPrint `Restarting inkling capture companion.`
      Exec `$R9`
    ${EndIf}
  ${EndIf}
!macroend

!macro customUnInstall
  ; The running binary can keep the old installation tree busy even after the first close check.
  !insertmacro inklingCloseCompanion
  ; Update runs the uninstaller too, but only a real uninstall removes the user's login entry.
  ${IfNot} ${isUpdated}
    DeleteRegValue HKEY_CURRENT_USER "${INKLING_COMPANION_RUN_KEY}" "${INKLING_COMPANION_RUN_VALUE}"
  ${EndIf}
!macroend
