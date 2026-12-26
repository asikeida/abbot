Unicode true
Name "Abbot"
OutFile "release/Abbot-2.0.0-preview-Setup-x64.exe"
InstallDir "$LOCALAPPDATA\Programs\Abbot2"
RequestExecutionLevel user
SetCompressor /SOLID lzma
!define MUI_ICON "app\Abbot.ico"
!define MUI_UNICON "app\Abbot.ico"
VIProductVersion "2.0.0.0"
VIAddVersionKey "ProductName" "Abbot"
VIAddVersionKey "FileDescription" "Abbot Setup"
VIAddVersionKey "FileVersion" "2.0.0"
VIAddVersionKey "LegalCopyright" "Abbot"
!include "MUI2.nsh"
!include "x64.nsh"
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "SimpChinese"
Section
${IfNot} ${RunningX64}
MessageBox MB_OK "需要 64 位 Windows"
Abort
${EndIf}
SetRegView 64
SetOutPath "$INSTDIR\runtime"
File /r "app\*"
CreateShortcut "$DESKTOP\Abbot 2.lnk" "$INSTDIR\runtime\Abbot.exe" "" "$INSTDIR\runtime\Abbot.ico" 0
CreateShortcut "$SMPROGRAMS\Abbot 2.lnk" "$INSTDIR\runtime\Abbot.exe" "" "$INSTDIR\runtime\Abbot.ico" 0
WriteUninstaller "$INSTDIR\Uninstall.exe"
WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Abbot2" "DisplayName" "Abbot 2 Preview"
WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Abbot2" "UninstallString" '"$INSTDIR\Uninstall.exe"'
WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Abbot2" "DisplayIcon" "$INSTDIR\runtime\Abbot.ico"
WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Abbot2" "DisplayVersion" "2.0.0"
WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Abbot2" "InstallLocation" "$INSTDIR"
WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Abbot2" "NoModify" 1
WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Abbot2" "NoRepair" 1
WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Abbot2" "EstimatedSize" 23000
SectionEnd
Section "Uninstall"
SetRegView 64
StrCmp $INSTDIR "$LOCALAPPDATA\Programs\Abbot2" +2
Abort
SetOutPath "$TEMP"
retry:
System::Call 'kernel32::CreateFileW(w "$INSTDIR\runtime\Abbot.exe", i 0x10000, i 7, p 0, i 3, i 0, p 0) p.r0'
StrCmp $0 -1 0 unlocked
IfFileExists "$INSTDIR\runtime\Abbot.exe" 0 cleanup
MessageBox MB_RETRYCANCEL "请先关闭 Abbot，再点重试。" IDRETRY retry
Abort
unlocked:
System::Call 'kernel32::CloseHandle(p r0)'
cleanup:
System::Call 'kernel32::SetEnvironmentVariableW(w "ABBOT_ADB_PATH", w "$INSTDIR\runtime\platform-tools\adb.exe")'
nsExec::ExecToLog /TIMEOUT=10000 '"$SYSDIR\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -NonInteractive -Command "Get-Process adb -ErrorAction SilentlyContinue | Where-Object { $$_.Path -eq $$env:ABBOT_ADB_PATH } | Stop-Process -Force"'
Pop $0
Sleep 500
RMDir /r "$INSTDIR\runtime"
IfFileExists "$INSTDIR\runtime\*.*" 0 finished
MessageBox MB_RETRYCANCEL "部分文件仍被占用。请关闭相关程序后重试，或重启电脑后再次卸载。" IDRETRY retry
Abort
finished:
Delete "$DESKTOP\Abbot 2.lnk"
Delete "$SMPROGRAMS\Abbot 2.lnk"
DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Abbot2"
Delete "$INSTDIR\Uninstall.exe"
RMDir "$INSTDIR"
SectionEnd
