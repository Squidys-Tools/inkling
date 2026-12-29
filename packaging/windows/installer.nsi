; Per-user installer. It keeps the folder, registry keys and shortcuts the earlier
; inkling installer used, so running it upgrades that install in place.
;
;   /S       silent
;   /P       passive: progress only, no questions
;   /UPDATE  updating an install: add no desktop shortcut
;   /R       start inkling when done
;
; Build: makensis -DVERSION=x.y.z -DSOURCE_DIR=<dir> -DOUT_FILE=<setup.exe> installer.nsi

Unicode true
!include "MUI2.nsh"
!include "FileFunc.nsh"
!include "x64.nsh"

!define NAME "Inkling"
!define EXE "inkling-app.exe"
!define OLD_EXE "inkling-desktop.exe"
!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${NAME}"
!define PRODUCT_KEY "Software\getinkling\${NAME}"

Name "${NAME}"
OutFile "${OUT_FILE}"
RequestExecutionLevel user
InstallDir "$LOCALAPPDATA\${NAME}"
InstallDirRegKey HKCU "${PRODUCT_KEY}" ""
SetCompressor /SOLID lzma

!define MUI_ICON "${SOURCE_DIR}\icon.ico"
!define MUI_UNICON "${SOURCE_DIR}\icon.ico"

Var Passive
Var Update
Var Relaunch

!define MUI_PAGE_CUSTOMFUNCTION_PRE SkipIfPassive
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!define MUI_PAGE_CUSTOMFUNCTION_PRE SkipIfPassive
!define MUI_FINISHPAGE_RUN "$INSTDIR\${EXE}"
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

!macro HasFlag FLAG VAR
  ${GetParameters} $R0
  ClearErrors
  ${GetOptions} $R0 "${FLAG}" $R1
  ${If} ${Errors}
    StrCpy ${VAR} 0
  ${Else}
    StrCpy ${VAR} 1
  ${EndIf}
!macroend

Function .onInit
  !insertmacro HasFlag "/P" $Passive
  !insertmacro HasFlag "/UPDATE" $Update
  !insertmacro HasFlag "/R" $Relaunch
  ${If} $Passive = 1
    SetAutoClose true
  ${EndIf}
FunctionEnd

Function SkipIfPassive
  ${If} $Passive = 1
    Abort
  ${EndIf}
FunctionEnd

; Windows holds a running executable open. The updater starts this installer as
; inkling exits, so give it up to 30 seconds before asking.
!macro WaitForExit UN FILE
  ${If} ${FileExists} "$INSTDIR\${FILE}"
    StrCpy $R2 0
    ${UN}retry_${__LINE__}:
    ClearErrors
    FileOpen $R3 "$INSTDIR\${FILE}" a
    ${If} ${Errors}
      IntOp $R2 $R2 + 1
      ${If} $R2 < 60
        Sleep 500
        Goto ${UN}retry_${__LINE__}
      ${EndIf}
      MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "${NAME} is still running. Quit it, then choose Retry." /SD IDCANCEL IDRETRY ${UN}again_${__LINE__}
      SetErrorLevel 1
      Abort "${NAME} is still running."
      ${UN}again_${__LINE__}:
      StrCpy $R2 0
      Goto ${UN}retry_${__LINE__}
    ${EndIf}
    FileClose $R3
  ${EndIf}
!macroend

Section "Install"
  !insertmacro WaitForExit "i" "${EXE}"
  !insertmacro WaitForExit "i" "${OLD_EXE}"

  SetOutPath "$INSTDIR"
  File "${SOURCE_DIR}\${EXE}"
  File "${SOURCE_DIR}\icon.ico"
  Delete "$INSTDIR\${OLD_EXE}"
  WriteUninstaller "$INSTDIR\uninstall.exe"

  CreateShortcut "$SMPROGRAMS\${NAME}.lnk" "$INSTDIR\${EXE}"
  ; A desktop shortcut left by the earlier app points at its executable: repoint it.
  ${If} $Update = 0
  ${OrIf} ${FileExists} "$DESKTOP\${NAME}.lnk"
    CreateShortcut "$DESKTOP\${NAME}.lnk" "$INSTDIR\${EXE}"
  ${EndIf}

  WriteRegStr HKCU "${PRODUCT_KEY}" "" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "${NAME}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" "$\"$INSTDIR\${EXE}$\""
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "Publisher" "getinkling"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "InstallLocation" "$\"$INSTDIR$\""
  WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" "$\"$INSTDIR\uninstall.exe$\""
  WriteRegStr HKCU "${UNINSTALL_KEY}" "QuietUninstallString" "$\"$INSTDIR\uninstall.exe$\" /S"
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  IntFmt $0 "0x%08X" $0
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "EstimatedSize" $0
SectionEnd

Function .onInstSuccess
  ${If} $Relaunch = 1
    Exec '"$INSTDIR\${EXE}"'
  ${EndIf}
FunctionEnd

; The library is the user's and lives elsewhere: uninstalling never touches it.
Section "Uninstall"
  !insertmacro WaitForExit "u" "${EXE}"
  Delete "$INSTDIR\${EXE}"
  Delete "$INSTDIR\icon.ico"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\${NAME}.lnk"
  Delete "$DESKTOP\${NAME}.lnk"
  DeleteRegKey HKCU "${UNINSTALL_KEY}"
  DeleteRegKey HKCU "${PRODUCT_KEY}"
SectionEnd
