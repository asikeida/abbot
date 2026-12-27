Unicode true
Name "汽水畅行助手"
OutFile "release/汽水畅行助手-2.1.3-Setup-x64.exe"
InstallDir "$LOCALAPPDATA\Programs\abbot"
RequestExecutionLevel user
SetCompressor /SOLID lzma
!define MUI_ICON "app\abbot.ico"
!define MUI_UNICON "app\abbot.ico"
VIProductVersion "2.1.3.0"
VIAddVersionKey "ProductName" "汽水畅行助手"
VIAddVersionKey "FileDescription" "汽水畅行助手安装程序"
VIAddVersionKey "FileVersion" "2.1.3"
VIAddVersionKey "LegalCopyright" "汽水畅行助手"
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
File "app\abbot.exe"
Delete "$DESKTOP\abbot.lnk"
Delete "$SMPROGRAMS\abbot.lnk"
File "app\abbot.ico"
SetOutPath "$INSTDIR\runtime\platform-tools"
SetOverwrite ifnewer
File "app\platform-tools\*"
SetOverwrite on
SetOutPath "$INSTDIR\runtime"
CreateShortcut "$DESKTOP\汽水畅行助手.lnk" "$INSTDIR\runtime\abbot.exe" "" "$INSTDIR\runtime\abbot.ico" 0
CreateShortcut "$SMPROGRAMS\汽水畅行助手.lnk" "$INSTDIR\runtime\abbot.exe" "" "$INSTDIR\runtime\abbot.ico" 0
WriteUninstaller "$INSTDIR\Uninstall.exe"
WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\abbot" "DisplayName" "汽水畅行助手"
WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\abbot" "UninstallString" '"$INSTDIR\Uninstall.exe"'
WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\abbot" "DisplayIcon" "$INSTDIR\runtime\abbot.ico"
WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\abbot" "DisplayVersion" "2.1.3"
WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\abbot" "InstallLocation" "$INSTDIR"
WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\abbot" "NoModify" 1
WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\abbot" "NoRepair" 1
WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\abbot" "EstimatedSize" 23000
SectionEnd
Section "Uninstall"
SetRegView 64
StrCmp $INSTDIR "$LOCALAPPDATA\Programs\abbot" +2
Abort
SetOutPath "$TEMP"
retry:
System::Call 'kernel32::CreateFileW(w "$INSTDIR\runtime\abbot.exe", i 0x10000, i 7, p 0, i 3, i 0, p 0) p.r0'
StrCmp $0 -1 0 unlocked
IfFileExists "$INSTDIR\runtime\abbot.exe" 0 cleanup
MessageBox MB_RETRYCANCEL "请先关闭汽水畅行助手，再点重试。" IDRETRY retry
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
Delete "$DESKTOP\汽水畅行助手.lnk"
Delete "$SMPROGRAMS\汽水畅行助手.lnk"
DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\abbot"
Delete "$INSTDIR\Uninstall.exe"
RMDir "$INSTDIR"
SectionEnd
