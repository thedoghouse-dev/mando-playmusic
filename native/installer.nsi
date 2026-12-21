Unicode true
RequestExecutionLevel user
Name "Mando Play Music Native"
OutFile "..\release\Mando-Play-Music-Native-0.9.1-Setup.exe"
VIProductVersion "0.9.1.0"
VIAddVersionKey /LANG=1033 "ProductName" "Mando Play Music Native"
VIAddVersionKey /LANG=1033 "ProductVersion" "0.9.1"
VIAddVersionKey /LANG=1033 "FileDescription" "Mando Play Music Native Setup"
VIAddVersionKey /LANG=1033 "FileVersion" "0.9.1"
InstallDir "$LOCALAPPDATA\Programs\Mando Play Music Native"
Icon "..\build\icon.ico"
UninstallIcon "..\build\icon.ico"
SetCompressor /SOLID lzma
!include "MUI2.nsh"
!define MUI_ABORTWARNING
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\MandoNative.exe"
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"
!define REGKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\MandoMusicNative"
!define PLAYER "Software\Classes\Applications\MandoNative.exe"
!macro Supported ext
 WriteRegStr HKCU "${PLAYER}\SupportedTypes" ".${ext}" ""
!macroend
Section
 SetOutPath "$INSTDIR"
 File /oname=MandoNative.exe "target\release\mando-native.exe"
 File "assets\Presets-LICENSE.txt"
 WriteUninstaller "$INSTDIR\Uninstall.exe"
 CreateShortcut "$DESKTOP\Mando Play Music Native.lnk" "$INSTDIR\MandoNative.exe"
 CreateShortcut "$SMPROGRAMS\Mando Play Music Native.lnk" "$INSTDIR\MandoNative.exe"
 WriteRegStr HKCU "${REGKEY}" "DisplayName" "Mando Play Music Native"
 WriteRegStr HKCU "${REGKEY}" "DisplayVersion" "0.9.1"
 WriteRegStr HKCU "${REGKEY}" "DisplayIcon" "$INSTDIR\MandoNative.exe"
 WriteRegStr HKCU "${REGKEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
 WriteRegStr HKCU "${PLAYER}" "FriendlyAppName" "Mando Play Music Native"
 WriteRegStr HKCU "${PLAYER}\shell\open\command" "" '"$INSTDIR\MandoNative.exe" "%1"'
 !insertmacro Supported mp3
 !insertmacro Supported flac
 !insertmacro Supported wav
 !insertmacro Supported m4a
 !insertmacro Supported ogg
 !insertmacro Supported opus
 !insertmacro Supported webm
 !insertmacro Supported oga
 !insertmacro Supported mka
 !insertmacro Supported aiff
 !insertmacro Supported aac
SectionEnd
Section "Uninstall"
 DeleteRegKey HKCU "${REGKEY}"
 DeleteRegKey HKCU "${PLAYER}"
 Delete "$DESKTOP\Mando Play Music Native.lnk"
 Delete "$SMPROGRAMS\Mando Play Music Native.lnk"
 Delete "$INSTDIR\MandoNative.exe"
 Delete "$INSTDIR\Presets-LICENSE.txt"
 Delete "$INSTDIR\Uninstall.exe"
 RMDir "$INSTDIR"
SectionEnd
