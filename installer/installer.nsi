; NSIS script — trình cài đặt cho Windows (per-user, không cần admin)
Unicode true
!include "MUI2.nsh"
!include "FileFunc.nsh"

!define APP_NAME "Rust yt-dlp GUI"
!define APP_EXE "rust-yt-dlp-gui.exe"
!define APP_VERSION "0.7.6"
!define PUBLISHER "Rust yt-dlp GUI"
!define APP_DIR "$LOCALAPPDATA\Programs\RustYtDlpGui"
!define APP_REGKEY "Software\RustYtDlpGui"
!define UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\RustYtDlpGui"

Name "${APP_NAME} ${APP_VERSION}"
OutFile "..\dist\RustYtDlpGui-${APP_VERSION}-setup.exe"
InstallDir "${APP_DIR}"
InstallDirRegKey HKCU "${APP_REGKEY}" "InstallDir"
RequestExecutionLevel user
SetCompressor /SOLID lzma
ShowInstDetails show
ShowUninstDetails show

VIProductVersion "${APP_VERSION}.0"
VIAddVersionKey "ProductName" "${APP_NAME}"
VIAddVersionKey "FileDescription" "${APP_NAME} - trình tải video/audio"
VIAddVersionKey "FileVersion" "${APP_VERSION}.0"
VIAddVersionKey "LegalCopyright" "MIT License"
VIAddVersionKey "CompanyName" "${PUBLISHER}"

!define MUI_ABORTWARNING
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "Vietnamese"
!insertmacro MUI_LANGUAGE "English"

Section "Cài đặt" SecMain
  SetOutPath "$INSTDIR"
  File "..\target\release\${APP_EXE}"
  File "..\README.md"
  File "..\README.EN.md"
  File "..\LICENSE"

  CreateDirectory "$SMPROGRAMS\Rust yt-dlp GUI"
  CreateShortcut "$SMPROGRAMS\Rust yt-dlp GUI\Rust yt-dlp GUI.lnk" "$INSTDIR\${APP_EXE}"
  CreateShortcut "$SMPROGRAMS\Rust yt-dlp GUI\Gỡ cài đặt.lnk" "$INSTDIR\uninstall.exe"
  CreateShortcut "$DESKTOP\Rust yt-dlp GUI.lnk" "$INSTDIR\${APP_EXE}"

  WriteRegStr HKCU "${APP_REGKEY}" "InstallDir" "$INSTDIR"
  WriteUninstaller "$INSTDIR\uninstall.exe"

  WriteRegStr HKCU "${UNINST_KEY}" "DisplayName" "${APP_NAME}"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayVersion" "${APP_VERSION}"
  WriteRegStr HKCU "${UNINST_KEY}" "Publisher" "${PUBLISHER}"
  WriteRegStr HKCU "${UNINST_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINST_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayIcon" "$INSTDIR\${APP_EXE}"
  WriteRegStr HKCU "${UNINST_KEY}" "InstallDate" "$(GetDate)"
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoRepair" 1

  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  IntFmt $0 "0x%08X" $0
  WriteRegDWORD HKCU "${UNINST_KEY}" "EstimatedSize" "$0"

  MessageBox MB_ICONINFORMATION|MB_OK "Cài đặt xong.$\r$\n$\r$\nLần chạy đầu tiên, app sẽ tự tải yt-dlp mới nhất.$\r$\nBạn cũng có thể bấm ⚙ Cài đặt › Cập nhật yt-dlp để cập nhật thủ công."
SectionEnd

Section "Gỡ cài đặt" SecUninstall
  ClearErrors
  Delete "$INSTDIR\${APP_EXE}"
  ; Xoá exe lỗi nghĩa là app đang chạy: dừng ngay, không xoá tools/tmp
  ; dưới app đang tải và không gỡ phím tắt/registry dở dang.
  IfErrors 0 exeDeleted
  MessageBox MB_OK|MB_ICONSTOP "Ứng dụng đang chạy. Hãy đóng ứng dụng rồi gỡ cài đặt lại."
  Abort
exeDeleted:
  Delete "$INSTDIR\uninstall.exe"
  Delete "$INSTDIR\README.md"
  Delete "$INSTDIR\README.EN.md"
  Delete "$INSTDIR\LICENSE"
  ; Dữ liệu portable nằm cạnh file .exe: tools (yt-dlp/ffmpeg), tmp, settings.json.
  RMDir /r "$INSTDIR\tools"
  RMDir /r "$INSTDIR\tmp"
  ; Settings/history/archive là dữ liệu của người dùng: hỏi trước khi xoá,
  ; chọn Yes thì giữ lại trong thư mục cài (cài lại sẽ dùng tiếp).
  MessageBox MB_YESNO|MB_ICONQUESTION "Giữ lại cài đặt, lịch sử tải và danh sách đã tải không? (tools và file tạm vẫn bị xoá)" IDYES keepData
  Delete "$INSTDIR\settings.json"
  Delete "$INSTDIR\settings.json.bak"
  Delete "$INSTDIR\history.json"
  Delete "$INSTDIR\history.json.bak"
  Delete "$INSTDIR\download-archive.txt"

keepData:
  RMDir "$INSTDIR"
  Delete "$DESKTOP\Rust yt-dlp GUI.lnk"
  RMDir /r "$SMPROGRAMS\Rust yt-dlp GUI"
  DeleteRegKey HKCU "${UNINST_KEY}"
  DeleteRegKey HKCU "${APP_REGKEY}"
SectionEnd
