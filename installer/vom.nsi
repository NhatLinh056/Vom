; Bộ cài Vòm. Chỉ cài cho người đang dùng máy, nên không cần quyền quản trị.
; makensis -DVERSION=1.7.0 -DEXE=duong\dan\vom.exe -DOUT=Vom-Setup.exe installer/vom.nsi
Unicode true
SetCompressor /SOLID lzma
!include MUI2.nsh
!include LogicLib.nsh
!include Sections.nsh
!include FileFunc.nsh

!define RUN "Software\Microsoft\Windows\CurrentVersion\Run"
!define GONE "Software\Microsoft\Windows\CurrentVersion\Uninstall\Vom"

Name "Vòm"
OutFile "${OUT}"
InstallDir "$LOCALAPPDATA\Programs\Vom"
InstallDirRegKey HKCU "${GONE}" "InstallLocation"
RequestExecutionLevel user
ManifestDPIAware true
BrandingText "Vòm ${VERSION}"
VIProductVersion "${VERSION}.0"
VIAddVersionKey ProductName "Vòm"
VIAddVersionKey FileDescription "Bộ cài Vòm"
VIAddVersionKey FileVersion "${VERSION}"
VIAddVersionKey ProductVersion "${VERSION}"
VIAddVersionKey LegalCopyright ""

!define MUI_ICON "..\assets\icon.ico"
!define MUI_UNICON "..\assets\icon.ico"
!define MUI_COMPONENTSPAGE_NODESC
!define MUI_FINISHPAGE_RUN "$INSTDIR\Vom.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Mở Vòm ngay"
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "Vietnamese"
!insertmacro MUI_LANGUAGE "English"

; Bản đang chạy tự lưu rồi đóng; đợi tới 10 giây.
!macro CLOSE un
Function ${un}CloseVom
  StrCpy $1 0
  ${Do}
    FindWindow $0 "Window Class" "Vòm"
    ${If} $0 == 0
      ${ExitDo}
    ${EndIf}
    ${If} $1 == 0
      SendMessage $0 16 0 0 /TIMEOUT=2000
    ${EndIf}
    Sleep 250
    IntOp $1 $1 + 1
  ${LoopUntil} $1 >= 40
  Sleep 400
FunctionEnd
!macroend
!insertmacro CLOSE ""
!insertmacro CLOSE "un."

Section "Vòm" SecApp
  SectionIn RO
  Call CloseVom
  SetOutPath "$INSTDIR"
  File "/oname=Vom.exe" "${EXE}"
  CreateShortcut "$SMPROGRAMS\Vòm.lnk" "$INSTDIR\Vom.exe"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  WriteRegStr HKCU "${GONE}" "DisplayName" "Vòm"
  WriteRegStr HKCU "${GONE}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${GONE}" "DisplayIcon" "$INSTDIR\Vom.exe"
  WriteRegStr HKCU "${GONE}" "Publisher" "NhatLinh056"
  WriteRegStr HKCU "${GONE}" "URLInfoAbout" "https://github.com/NhatLinh056/Vom"
  WriteRegStr HKCU "${GONE}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${GONE}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegStr HKCU "${GONE}" "QuietUninstallString" '"$INSTDIR\Uninstall.exe" /S'
  WriteRegDWORD HKCU "${GONE}" "NoModify" 1
  WriteRegDWORD HKCU "${GONE}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  WriteRegDWORD HKCU "${GONE}" "EstimatedSize" "$0"
SectionEnd

Section "Chạy cùng Windows" SecRun
  WriteRegStr HKCU "${RUN}" "Vom" '"$INSTDIR\Vom.exe"'
SectionEnd

Section /o "Biểu tượng ngoài màn hình" SecDesk
  CreateShortcut "$DESKTOP\Vòm.lnk" "$INSTDIR\Vom.exe"
SectionEnd

Section "-"
  ${IfNot} ${SectionIsSelected} ${SecRun}
    DeleteRegValue HKCU "${RUN}" "Vom"
  ${EndIf}
SectionEnd

Section "Uninstall"
  Call un.CloseVom
  Delete "$INSTDIR\Vom.exe"
  Delete "$INSTDIR\Vom.exe.old"
  Delete "$INSTDIR\Vom.exe.new"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\Vòm.lnk"
  Delete "$DESKTOP\Vòm.lnk"
  DeleteRegValue HKCU "${RUN}" "Vom"
  DeleteRegKey HKCU "${GONE}"
  MessageBox MB_YESNO|MB_ICONQUESTION|MB_DEFBUTTON2 "Xóa luôn việc cần làm, cài đặt và link lịch đã lưu trên máy này?" /SD IDNO IDNO keep
  RMDir /r "$APPDATA\Vom"
  keep:
SectionEnd
