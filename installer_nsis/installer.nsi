Unicode True
RequestExecutionLevel user
SetCompressor /SOLID lzma

!include "MUI2.nsh"
!include "FileFunc.nsh"

Name "Decia"
OutFile "..\target\Decia-Setup-0.1.1.exe"
InstallDir "$LOCALAPPDATA\Decia"
InstallDirRegKey HKCU "Software\Decia" "Install_Dir"

!define MUI_ICON "icon.ico"
!define MUI_UNICON "icon.ico"

!define MUI_HEADERIMAGE
!define MUI_HEADERIMAGE_BITMAP "header.bmp"
!define MUI_WELCOMEFINISHPAGE_BITMAP "welcome.bmp"
!define MUI_UNWELCOMEFINISHPAGE_BITMAP "welcome.bmp"

BrandingText "Decia AI Agent • دشیا"

!define MUI_ABORTWARNING

; Welcome Page
!insertmacro MUI_PAGE_WELCOME

; Security Advisory Page (replacing standard license)
!define MUI_LICENSEPAGE_TEXT_TOP $(SEC_TITLE)
!define MUI_LICENSEPAGE_TEXT_BOTTOM $(SEC_AGREE)
!define MUI_LICENSEPAGE_BUTTON $(SEC_BTN)
!insertmacro MUI_PAGE_LICENSE $(mySecurityNotice)

; Directory Page
!insertmacro MUI_PAGE_DIRECTORY

; Instfiles Page
!insertmacro MUI_PAGE_INSTFILES

; Finish Page
!define MUI_FINISHPAGE_RUN "$INSTDIR\Decia.exe"
!define MUI_FINISHPAGE_RUN_TEXT $(RUN_TEXT)
!insertmacro MUI_PAGE_FINISH

; Uninstaller Pages
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

; Languages (English default, Farsi selectable)
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "Farsi"

LicenseLangString mySecurityNotice ${LANG_ENGLISH} "security_en.txt"
LicenseLangString mySecurityNotice ${LANG_FARSI} "security_fa.txt"

LangString SEC_TITLE ${LANG_ENGLISH} "Security & Local System Permissions Advisory:"
LangString SEC_TITLE ${LANG_FARSI} "راهنما و هشدارهای امنیتی و سطح دسترسی‌ها:"

LangString SEC_AGREE ${LANG_ENGLISH} "Please review the security guidelines above, then click Continue."
LangString SEC_AGREE ${LANG_FARSI} "لطفاً نکات امنیتی فوق را مطالعه فرموده و سپس بر روی ادامه کلیک نمایید."

LangString SEC_BTN ${LANG_ENGLISH} "Continue"
LangString SEC_BTN ${LANG_FARSI} "ادامه"

LangString RUN_TEXT ${LANG_ENGLISH} "Launch Decia Agent now"
LangString RUN_TEXT ${LANG_FARSI} "اجرای دستیار هوشمند دشیا"

Section "Decia Core" SecCore
  SetOutPath "$INSTDIR"
  
  File "Decia.exe"
  File "icon.ico"
  
  WriteUninstaller "$INSTDIR\uninstall.exe"
  
  CreateDirectory "$SMPROGRAMS\Decia"
  CreateShortcut "$SMPROGRAMS\Decia\Decia.lnk" "$INSTDIR\Decia.exe" "" "$INSTDIR\icon.ico" 0
  CreateShortcut "$SMPROGRAMS\Decia\Uninstall Decia.lnk" "$INSTDIR\uninstall.exe" "" "$INSTDIR\uninstall.exe" 0
  CreateShortcut "$DESKTOP\Decia.lnk" "$INSTDIR\Decia.exe" "" "$INSTDIR\icon.ico" 0
  
  WriteRegStr HKCU "Software\Decia" "Install_Dir" "$INSTDIR"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Decia" "DisplayName" "Decia 0.1.1"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Decia" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Decia" "DisplayIcon" '"$INSTDIR\icon.ico"'
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Decia" "DisplayVersion" "0.1.1"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Decia" "Publisher" "Decia Project"
SectionEnd

Section "Uninstall"
  Delete "$DESKTOP\Decia.lnk"
  Delete "$SMPROGRAMS\Decia\Decia.lnk"
  Delete "$SMPROGRAMS\Decia\Uninstall Decia.lnk"
  RMDir "$SMPROGRAMS\Decia"
  
  Delete "$INSTDIR\Decia.exe"
  Delete "$INSTDIR\icon.ico"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  
  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Decia"
  DeleteRegKey HKCU "Software\Decia"
SectionEnd

Function .onInit
  !insertmacro MUI_LANGDLL_DISPLAY
FunctionEnd
