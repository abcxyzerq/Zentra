; Zentra, installed for one user without administrator rights. It lives beside the
; old Zentra in its own folder and registry key; its shortcut replaces the old one. Built by scripts/release.mjs, which
; passes VERSION, APP (the program), NOTICES, ICON and OUT.
Unicode true
!include "MUI2.nsh"

!define NAME "Zentra"
!define EXE "zentra-native.exe"
; Not "Zentra": that is the old Zentra's key.
!define KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\ZentraNative"

Name "${NAME}"
OutFile "${OUT}"
RequestExecutionLevel user
; Not chosen by the user, so it can never be the old Zentra folder.
InstallDir "$LOCALAPPDATA\Programs\${NAME}"
SetCompressor /SOLID lzma
VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "${NAME}"
VIAddVersionKey "FileDescription" "${NAME} setup"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "Apache-2.0"

!define MUI_ICON "${ICON}"
!define MUI_UNICON "${ICON}"
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!define MUI_COMPONENTSPAGE_NODESC
!insertmacro MUI_UNPAGE_COMPONENTS
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

; A running program cannot be opened for writing.
!macro refuseWhileRunning
  IfFileExists "$INSTDIR\${EXE}" 0 free
  ClearErrors
  FileOpen $0 "$INSTDIR\${EXE}" a
  IfErrors 0 close
  MessageBox MB_OK|MB_ICONEXCLAMATION "${NAME} is running. Close it, then start this again." /SD IDOK
  SetErrorLevel 1
  Abort
  close:
  FileClose $0
  free:
!macroend

Function .onInit
  !insertmacro refuseWhileRunning
FunctionEnd

Function un.onInit
  !insertmacro refuseWhileRunning
FunctionEnd

Section
  SetOutPath "$INSTDIR"
  File "/oname=${EXE}" "${APP}"
  File "/oname=licenses.txt" "${NOTICES}"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  CreateShortcut "$SMPROGRAMS\${NAME}.lnk" "$INSTDIR\${EXE}" "--live"
  WriteRegStr HKCU "${KEY}" "DisplayName" "${NAME}"
  WriteRegStr HKCU "${KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${KEY}" "DisplayIcon" "$INSTDIR\${EXE}"
  WriteRegStr HKCU "${KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${KEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKCU "${KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${KEY}" "NoRepair" 1
SectionEnd

Section "un.Program"
  SectionIn RO
  Delete "$INSTDIR\${EXE}"
  Delete "$INSTDIR\licenses.txt"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\${NAME}.lnk"
  DeleteRegKey HKCU "${KEY}"
SectionEnd

; Unticked, and so also left by a silent uninstall. The old Zentra keeps its data elsewhere.
Section /o "un.Delete my data (charts, drawings, journal, settings)"
  RMDir /r "$APPDATA\Zentra"
SectionEnd
