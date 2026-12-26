Unicode true
Name "Abbot"
OutFile "../outputs/Abbot-1.1.0-Setup-x64.exe"
InstallDir "$LOCALAPPDATA\Programs\Abbot"
RequestExecutionLevel user
SetCompressor /SOLID zlib
!define MUI_ICON "app\Abbot.ico"
!define MUI_UNICON "app\Abbot.ico"
VIProductVersion "1.1.0.0"
VIAddVersionKey "ProductName" "Abbot"
VIAddVersionKey "FileDescription" "Abbot Setup"
VIAddVersionKey "FileVersion" "1.1.0"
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
ReadRegDWORD $0 HKLM "SOFTWARE\Microsoft\VisualStudio\14.0\VC\Runtimes\x64" "Installed"
${If} $0 != 1
InitPluginsDir
SetOutPath "$PLUGINSDIR"
File vc.exe
ExecWait '"$PLUGINSDIR\vc.exe" /install /passive /norestart' $1
${If} $1 == 3010
SetRebootFlag true
${ElseIf} $1 != 0
${AndIf} $1 != 1638
MessageBox MB_OK "无法安装 Visual C++ 运行库，请安装 x64 运行库后重试。"
Abort
${EndIf}
${EndIf}
SetOutPath "$INSTDIR\runtime"
File /r "app\*"
CreateShortcut "$DESKTOP\Abbot.lnk" "$INSTDIR\runtime\pythonw.exe" '"$INSTDIR\runtime\gui.py"' "$INSTDIR\runtime\Abbot.ico" 0
CreateShortcut "$SMPROGRAMS\Abbot.lnk" "$INSTDIR\runtime\pythonw.exe" '"$INSTDIR\runtime\gui.py"' "$INSTDIR\runtime\Abbot.ico" 0
WriteUninstaller "$INSTDIR\Uninstall.exe"
WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Abbot" "DisplayName" "Abbot"
WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Abbot" "UninstallString" '"$INSTDIR\Uninstall.exe"'
WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Abbot" "DisplayIcon" "$INSTDIR\runtime\Abbot.ico"
WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Abbot" "DisplayVersion" "1.1.0"
WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Abbot" "InstallLocation" "$INSTDIR"
WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Abbot" "NoModify" 1
WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Abbot" "NoRepair" 1
WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Abbot" "EstimatedSize" 267264
SectionEnd
Section "Uninstall"
SetRegView 64
StrCmp $INSTDIR "$LOCALAPPDATA\Programs\Abbot" +2
Abort
SetOutPath "$TEMP"
retry:
System::Call 'kernel32::CreateFileW(w "$INSTDIR\runtime\pythonw.exe", i 0x10000, i 7, p 0, i 3, i 0, p 0) p.r0'
StrCmp $0 -1 0 unlocked
IfFileExists "$INSTDIR\runtime\pythonw.exe" 0 cleanup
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
Delete "$DESKTOP\Abbot.lnk"
Delete "$SMPROGRAMS\Abbot.lnk"
DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Abbot"
Delete "$INSTDIR\Uninstall.exe"
RMDir "$INSTDIR"
SectionEnd
