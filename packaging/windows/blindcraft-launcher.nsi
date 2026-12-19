; BlindCraft Launcher's Windows installer, built by the release workflow:
;   makensis /DVERSION=<version> /DEXE=<path to blindcraft-launcher.exe> /DOUTFILE=<setup.exe> blindcraft-launcher.nsi
; Installs for the current user only (no administrator), into
; %LOCALAPPDATA%\Programs\BlindCraft Launcher, with a Start menu entry and an uninstaller.
; The launcher updates itself with "setup.exe /S /after-update": no screens, and the new copy is
; started when the install is done. A plain /S install starts nothing.

Unicode true
!include "MUI2.nsh"
!include "FileFunc.nsh"

!define APPNAME "BlindCraft Launcher"
!define UNINSTKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\BlindCraftLauncher"

Name "${APPNAME}"
OutFile "${OUTFILE}"
InstallDir "$LOCALAPPDATA\Programs\BlindCraft Launcher"
InstallDirRegKey HKCU "Software\BlindCraft Launcher" "InstallDir"
RequestExecutionLevel user
SetCompressor /SOLID lzma

VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "${APPNAME}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "FileDescription" "${APPNAME} installer"
VIAddVersionKey "CompanyName" "The BlindCraft Team"
VIAddVersionKey "LegalCopyright" "The BlindCraft Team"

!define MUI_ICON "blindcraft-launcher.ico"
!define MUI_UNICON "blindcraft-launcher.ico"
!define MUI_FINISHPAGE_RUN "$INSTDIR\blindcraft-launcher.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Open ${APPNAME}"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

; After "/after-update": starts the launcher that is now in place (the new one, or the old one
; if it couldn't be replaced), so a silent update never leaves the launcher closed.
Function RestartAfterUpdate
  ${GetParameters} $R1
  ClearErrors
  ${GetOptions} $R1 "/after-update" $R0
  IfErrors done
  Exec '"$INSTDIR\blindcraft-launcher.exe" --after-update'
  done:
FunctionEnd

Section "Install"
  SetOutPath "$INSTDIR"
  ; After a self-update the old copy may still be closing: wait for it, ten seconds with the
  ; installer's screens, a minute without (no one is there to choose Retry).
  StrCpy $2 20
  IfSilent 0 +2
  StrCpy $2 120
  StrCpy $0 0
  retry:
    IfFileExists "$INSTDIR\blindcraft-launcher.exe" 0 copy
    ClearErrors
    FileOpen $1 "$INSTDIR\blindcraft-launcher.exe" a
    IfErrors locked
    FileClose $1
    Goto copy
  locked:
    IntOp $0 $0 + 1
    IntCmp $0 $2 0 0 ask
    Sleep 500
    Goto retry
  ask:
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "BlindCraft Launcher is still open, so it can't be replaced. Close it and choose Retry." /SD IDCANCEL IDRETRY again
    Call RestartAfterUpdate
    Abort
  again:
    StrCpy $0 0
    Goto retry
  copy:
  File "/oname=blindcraft-launcher.exe" "${EXE}"
  File "blindcraft-launcher.ico"
  File "/oname=README.md" "..\..\README.md"
  File "/oname=ACCESSIBILITY.md" "..\..\ACCESSIBILITY.md"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateShortCut "$SMPROGRAMS\${APPNAME}.lnk" "$INSTDIR\blindcraft-launcher.exe" "" "$INSTDIR\blindcraft-launcher.ico"
  WriteRegStr HKCU "Software\BlindCraft Launcher" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTKEY}" "DisplayName" "${APPNAME}"
  WriteRegStr HKCU "${UNINSTKEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTKEY}" "Publisher" "The BlindCraft Team"
  WriteRegStr HKCU "${UNINSTKEY}" "DisplayIcon" "$INSTDIR\blindcraft-launcher.ico"
  WriteRegStr HKCU "${UNINSTKEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTKEY}" "URLInfoAbout" "https://github.com/BlindCraftTeam/blindcraft-launcher"
  WriteRegStr HKCU "${UNINSTKEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegDWORD HKCU "${UNINSTKEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTKEY}" "NoRepair" 1
  Call RestartAfterUpdate
SectionEnd

Section "Uninstall"
  Delete "$SMPROGRAMS\${APPNAME}.lnk"
  Delete "$INSTDIR\blindcraft-launcher.exe"
  Delete "$INSTDIR\blindcraft-launcher.ico"
  Delete "$INSTDIR\README.md"
  Delete "$INSTDIR\ACCESSIBILITY.md"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  DeleteRegKey HKCU "${UNINSTKEY}"
  DeleteRegKey HKCU "Software\BlindCraft Launcher"
SectionEnd
