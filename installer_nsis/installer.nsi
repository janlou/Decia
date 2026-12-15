Unicode True
RequestExecutionLevel user
SetCompressor /SOLID lzma

!include "MUI2.nsh"
!include "FileFunc.nsh"

Name "Decia"
OutFile "..\target\Decia-Setup-0.1.3.exe"
InstallDir "$LOCALAPPDATA\Decia"
InstallDirRegKey HKCU "Software\Decia" "Install_Dir"

!define MUI_ICON "icon.ico"
!define MUI_UNICON "icon.ico"

!define MUI_HEADERIMAGE
!define MUI_HEADERIMAGE_BITMAP "header.bmp"
!define MUI_WELCOMEFINISHPAGE_BITMAP "welcome.bmp"
!define MUI_UNWELCOMEFINISHPAGE_BITMAP "welcome.bmp"

BrandingText "Decia AI Agent"

!define MUI_ABORTWARNING
!define MUI_LANGDLL_ALLLANGUAGES

; Welcome Page
!insertmacro MUI_PAGE_WELCOME

; Security Advisory Page (replacing standard license)
!define MUI_LICENSEPAGE_TEXT_TOP $(SEC_TITLE)
!define MUI_LICENSEPAGE_TEXT_BOTTOM $(SEC_AGREE)
!define MUI_LICENSEPAGE_BUTTON $(SEC_BTN)
!insertmacro MUI_PAGE_LICENSE $(mySecurityNotice)

; Directory Page
!insertmacro MUI_PAGE_DIRECTORY

; Components Page (Optional Desktop & Start Menu Shortcuts)
!insertmacro MUI_PAGE_COMPONENTS

; Instfiles Page
!insertmacro MUI_PAGE_INSTFILES

; Finish Page
!define MUI_FINISHPAGE_RUN "$INSTDIR\Decia.exe"
!define MUI_FINISHPAGE_RUN_TEXT $(RUN_TEXT)
!insertmacro MUI_PAGE_FINISH

; Uninstaller Pages
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_COMPONENTS
!insertmacro MUI_UNPAGE_INSTFILES

; Languages (All 7 languages supported by Decia)
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "Farsi"
!insertmacro MUI_LANGUAGE "SimpChinese"
!insertmacro MUI_LANGUAGE "Spanish"
!insertmacro MUI_LANGUAGE "German"
!insertmacro MUI_LANGUAGE "French"
!insertmacro MUI_LANGUAGE "Russian"

LicenseLangString mySecurityNotice ${LANG_ENGLISH} "security_en.txt"
LicenseLangString mySecurityNotice ${LANG_FARSI} "security_fa.txt"
LicenseLangString mySecurityNotice ${LANG_SIMPCHINESE} "security_zh.txt"
LicenseLangString mySecurityNotice ${LANG_SPANISH} "security_es.txt"
LicenseLangString mySecurityNotice ${LANG_GERMAN} "security_de.txt"
LicenseLangString mySecurityNotice ${LANG_FRENCH} "security_fr.txt"
LicenseLangString mySecurityNotice ${LANG_RUSSIAN} "security_ru.txt"

LangString SEC_TITLE ${LANG_ENGLISH} "Security & Local System Permissions Advisory:"
LangString SEC_TITLE ${LANG_FARSI} "راهنما و هشدارهای امنیتی و سطح دسترسی‌ها:"
LangString SEC_TITLE ${LANG_SIMPCHINESE} "安全与本地系统权限提示："
LangString SEC_TITLE ${LANG_SPANISH} "Aviso de seguridad y permisos del sistema local:"
LangString SEC_TITLE ${LANG_GERMAN} "Hinweis zu Sicherheit und lokalen Systemberechtigungen:"
LangString SEC_TITLE ${LANG_FRENCH} "Avis de sécurité et d'autorisations système :"
LangString SEC_TITLE ${LANG_RUSSIAN} "Уведомление о безопасности и локальных разрешениях:"

LangString SEC_AGREE ${LANG_ENGLISH} "Please review the security guidelines above, then click Continue."
LangString SEC_AGREE ${LANG_FARSI} "لطفاً نکات امنیتی فوق را مطالعه فرموده و سپس بر روی ادامه کلیک نمایید."
LangString SEC_AGREE ${LANG_SIMPCHINESE} "请阅读以上安全提示，然后点击“继续”。"
LangString SEC_AGREE ${LANG_SPANISH} "Por favor, revisa las indicaciones de seguridad y haz clic en Continuar."
LangString SEC_AGREE ${LANG_GERMAN} "Bitte lesen Sie die Sicherheitshinweise oben und klicken Sie auf Weiter."
LangString SEC_AGREE ${LANG_FRENCH} "Veuillez lire les consignes de sécurité ci-dessus, puis cliquez sur Continuer."
LangString SEC_AGREE ${LANG_RUSSIAN} "Пожалуйста, ознакомьтесь с рекомендациями выше и нажмите «Продолжить»."

LangString SEC_BTN ${LANG_ENGLISH} "Continue"
LangString SEC_BTN ${LANG_FARSI} "ادامه"
LangString SEC_BTN ${LANG_SIMPCHINESE} "继续"
LangString SEC_BTN ${LANG_SPANISH} "Continuar"
LangString SEC_BTN ${LANG_GERMAN} "Weiter"
LangString SEC_BTN ${LANG_FRENCH} "Continuer"
LangString SEC_BTN ${LANG_RUSSIAN} "Продолжить"

LangString RUN_TEXT ${LANG_ENGLISH} "Launch Decia Agent now"
LangString RUN_TEXT ${LANG_FARSI} "اجرای دستیار هوشمند دشیا"
LangString RUN_TEXT ${LANG_SIMPCHINESE} "立即启动 Decia"
LangString RUN_TEXT ${LANG_SPANISH} "Iniciar Decia ahora"
LangString RUN_TEXT ${LANG_GERMAN} "Decia jetzt starten"
LangString RUN_TEXT ${LANG_FRENCH} "Lancer Decia maintenant"
LangString RUN_TEXT ${LANG_RUSSIAN} "Запустить Decia сейчас"

LangString SEC_CORE_NAME ${LANG_ENGLISH} "Decia Application (Required)"
LangString SEC_CORE_NAME ${LANG_FARSI} "برنامه اصلی دشیا (الزامی)"
LangString SEC_CORE_NAME ${LANG_SIMPCHINESE} "Decia 主程序（必选）"
LangString SEC_CORE_NAME ${LANG_SPANISH} "Aplicación Decia (Obligatorio)"
LangString SEC_CORE_NAME ${LANG_GERMAN} "Decia-Anwendung (Erforderlich)"
LangString SEC_CORE_NAME ${LANG_FRENCH} "Application Decia (Requis)"
LangString SEC_CORE_NAME ${LANG_RUSSIAN} "Приложение Decia (обязательно)"

LangString SEC_DESKTOP_NAME ${LANG_ENGLISH} "Desktop Shortcut"
LangString SEC_DESKTOP_NAME ${LANG_FARSI} "ایجاد میانبر روی دسکتاپ"
LangString SEC_DESKTOP_NAME ${LANG_SIMPCHINESE} "创建桌面快捷方式"
LangString SEC_DESKTOP_NAME ${LANG_SPANISH} "Acceso directo en el escritorio"
LangString SEC_DESKTOP_NAME ${LANG_GERMAN} "Desktop-Verknüpfung"
LangString SEC_DESKTOP_NAME ${LANG_FRENCH} "Raccourci sur le Bureau"
LangString SEC_DESKTOP_NAME ${LANG_RUSSIAN} "Ярлык на рабочем столе"

LangString SEC_STARTMENU_NAME ${LANG_ENGLISH} "Start Menu Shortcuts"
LangString SEC_STARTMENU_NAME ${LANG_FARSI} "ایجاد میانبر در منوی استارت"
LangString SEC_STARTMENU_NAME ${LANG_SIMPCHINESE} "创建开始菜单快捷方式"
LangString SEC_STARTMENU_NAME ${LANG_SPANISH} "Accesos directos en el menú Inicio"
LangString SEC_STARTMENU_NAME ${LANG_GERMAN} "Startmenü-Verknüpfungen"
LangString SEC_STARTMENU_NAME ${LANG_FRENCH} "Raccourcis du menu Démarrer"
LangString SEC_STARTMENU_NAME ${LANG_RUSSIAN} "Ярлыки в меню «Пуск»"

LangString DESC_CORE ${LANG_ENGLISH} "Core Decia application files and uninstaller."
LangString DESC_CORE ${LANG_FARSI} "فایل‌های اصلی برنامه دشیا و ابزار حذف برنامه."
LangString DESC_CORE ${LANG_SIMPCHINESE} "Decia 核心程序文件及卸载程序。"
LangString DESC_CORE ${LANG_SPANISH} "Archivos principales de Decia y desinstalador."
LangString DESC_CORE ${LANG_GERMAN} "Zentrale Decia-Programmdateien und Deinstallationsprogramm."
LangString DESC_CORE ${LANG_FRENCH} "Fichiers principaux de Decia et programme de désinstallation."
LangString DESC_CORE ${LANG_RUSSIAN} "Основные файлы Decia и программа удаления."

LangString DESC_DESKTOP ${LANG_ENGLISH} "Creates a Decia shortcut icon on your Desktop."
LangString DESC_DESKTOP ${LANG_FARSI} "یک میانبر برای اجرای سریع دشیا روی دسکتاپ ایجاد می‌کند."
LangString DESC_DESKTOP ${LANG_SIMPCHINESE} "在桌面创建 Decia 快捷方式。"
LangString DESC_DESKTOP ${LANG_SPANISH} "Crea un acceso directo de Decia en el escritorio."
LangString DESC_DESKTOP ${LANG_GERMAN} "Erstellt eine Decia-Verknüpfung auf dem Desktop."
LangString DESC_DESKTOP ${LANG_FRENCH} "Crée un raccourci Decia sur votre Bureau."
LangString DESC_DESKTOP ${LANG_RUSSIAN} "Создаёт ярлык Decia на рабочем столе."

LangString DESC_STARTMENU ${LANG_ENGLISH} "Adds Decia and Uninstall shortcuts to the Windows Start Menu."
LangString DESC_STARTMENU ${LANG_FARSI} "میانبرهای دشیا را به منوی استارت ویندوز اضافه می‌کند."
LangString DESC_STARTMENU ${LANG_SIMPCHINESE} "在 Windows 开始菜单中添加 Decia 快捷方式。"
LangString DESC_STARTMENU ${LANG_SPANISH} "Agrega accesos directos de Decia al menú Inicio de Windows."
LangString DESC_STARTMENU ${LANG_GERMAN} "Fügt Decia-Verknüpfungen zum Windows-Startmenü hinzu."
LangString DESC_STARTMENU ${LANG_FRENCH} "Ajoute les raccourcis Decia au menu Démarrer de Windows."
LangString DESC_STARTMENU ${LANG_RUSSIAN} "Добавляет ярлыки Decia в меню «Пуск» Windows."

LangString UNSEC_APP_NAME ${LANG_ENGLISH} "Decia Application (Required)"
LangString UNSEC_APP_NAME ${LANG_FARSI} "فایل‌های برنامه دشیا (الزامی)"
LangString UNSEC_APP_NAME ${LANG_SIMPCHINESE} "Decia 应用程序（必选）"
LangString UNSEC_APP_NAME ${LANG_SPANISH} "Aplicación Decia (Obligatorio)"
LangString UNSEC_APP_NAME ${LANG_GERMAN} "Decia-Anwendung (Erforderlich)"
LangString UNSEC_APP_NAME ${LANG_FRENCH} "Application Decia (Requis)"
LangString UNSEC_APP_NAME ${LANG_RUSSIAN} "Приложение Decia (обязательно)"

LangString UNSEC_DATA_NAME ${LANG_ENGLISH} "Delete Application Data (Keep Projects)"
LangString UNSEC_DATA_NAME ${LANG_FARSI} "حذف داده‌های برنامه (حفظ پوشه پروژه‌ها)"
LangString UNSEC_DATA_NAME ${LANG_SIMPCHINESE} "删除应用数据（保留项目文件夹）"
LangString UNSEC_DATA_NAME ${LANG_SPANISH} "Eliminar datos de la aplicación (conservar proyectos)"
LangString UNSEC_DATA_NAME ${LANG_GERMAN} "Anwendungsdaten löschen (Projekte behalten)"
LangString UNSEC_DATA_NAME ${LANG_FRENCH} "Supprimer les données de l'application (conserver les projets)"
LangString UNSEC_DATA_NAME ${LANG_RUSSIAN} "Удалить данные приложения (сохранить проекты)"

LangString UNDESC_APP ${LANG_ENGLISH} "Removes the Decia executable, shortcuts, and registry entries."
LangString UNDESC_APP ${LANG_FARSI} "فایل اجرایی دشیا، میانبرها و کلیدهای رجیستری را حذف می‌کند."
LangString UNDESC_APP ${LANG_SIMPCHINESE} "移除 Decia 可执行文件、快捷方式和注册表项。"
LangString UNDESC_APP ${LANG_SPANISH} "Elimina el ejecutable de Decia, accesos directos y entradas del registro."
LangString UNDESC_APP ${LANG_GERMAN} "Entfernt die Decia-Programmdatei, Verknüpfungen und Registrierungseinträge."
LangString UNDESC_APP ${LANG_FRENCH} "Supprime l'exécutable Decia, les raccourcis et les entrées du registre."
LangString UNDESC_APP ${LANG_RUSSIAN} "Удаляет исполняемый файл Decia, ярлыки и записи реестра."

LangString UNDESC_DATA ${LANG_ENGLISH} "Deletes decia.db, code_index.db, settings, logs, and skills folder. Your projects folder will NOT be deleted."
LangString UNDESC_DATA ${LANG_FARSI} "فایل‌های decia.db، code_index.db، تنظیمات، لاگ‌ها و پوشه skills را حذف می‌کند. پوشه پروژه‌های شما حذف نخواهد شد."
LangString UNDESC_DATA ${LANG_SIMPCHINESE} "删除 decia.db、code_index.db、设置、日志和 skills 文件夹。您的项目文件夹不会被删除。"
LangString UNDESC_DATA ${LANG_SPANISH} "Elimina decia.db, code_index.db, configuración, registros y la carpeta skills. Su carpeta de proyectos NO se eliminará."
LangString UNDESC_DATA ${LANG_GERMAN} "Löscht decia.db, code_index.db, Einstellungen, Protokolle und den Ordner skills. Ihr Projektordner wird NICHT gelöscht."
LangString UNDESC_DATA ${LANG_FRENCH} "Supprime decia.db, code_index.db, les paramètres, les journaux et le dossier skills. Votre dossier de projets ne sera PAS supprimé."
LangString UNDESC_DATA ${LANG_RUSSIAN} "Удаляет decia.db, code_index.db, настройки, журналы и папку skills. Ваша папка проектов НЕ будет удалена."

Function .onInit
  !insertmacro MUI_LANGDLL_DISPLAY
FunctionEnd

Section "$(SEC_CORE_NAME)" SecCore
  SectionIn RO
  SetOutPath "$INSTDIR"
  
  File "Decia.exe"
  File "icon.ico"
  
  WriteUninstaller "$INSTDIR\uninstall.exe"
  
  WriteRegStr HKCU "Software\Decia" "Install_Dir" "$INSTDIR"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Decia" "DisplayName" "Decia 0.1.3"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Decia" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Decia" "DisplayIcon" '"$INSTDIR\icon.ico"'
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Decia" "DisplayVersion" "0.1.3"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Decia" "Publisher" "github.com/janlou"
SectionEnd

Section "$(SEC_DESKTOP_NAME)" SecDesktop
  CreateShortcut "$DESKTOP\Decia.lnk" "$INSTDIR\Decia.exe" "" "$INSTDIR\icon.ico" 0
SectionEnd

Section "$(SEC_STARTMENU_NAME)" SecStartMenu
  CreateDirectory "$SMPROGRAMS\Decia"
  CreateShortcut "$SMPROGRAMS\Decia\Decia.lnk" "$INSTDIR\Decia.exe" "" "$INSTDIR\icon.ico" 0
  CreateShortcut "$SMPROGRAMS\Decia\Uninstall Decia.lnk" "$INSTDIR\uninstall.exe" "" "$INSTDIR\uninstall.exe" 0
SectionEnd

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${SecCore} $(DESC_CORE)
  !insertmacro MUI_DESCRIPTION_TEXT ${SecDesktop} $(DESC_DESKTOP)
  !insertmacro MUI_DESCRIPTION_TEXT ${SecStartMenu} $(DESC_STARTMENU)
!insertmacro MUI_FUNCTION_DESCRIPTION_END

Section "un.$(UNSEC_APP_NAME)" un_SecApp
  SectionIn RO
  Delete "$DESKTOP\Decia.lnk"
  Delete "$SMPROGRAMS\Decia\Decia.lnk"
  Delete "$SMPROGRAMS\Decia\Uninstall Decia.lnk"
  RMDir "$SMPROGRAMS\Decia"

  Delete "$INSTDIR\Decia.exe"
  Delete "$INSTDIR\icon.ico"
  Delete "$INSTDIR\uninstall.exe"

  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Decia"
  DeleteRegKey HKCU "Software\Decia"
SectionEnd

Section /o "un.$(UNSEC_DATA_NAME)" un_SecData
  Delete "$INSTDIR\decia.db"
  Delete "$INSTDIR\decia.db-wal"
  Delete "$INSTDIR\decia.db-shm"
  Delete "$INSTDIR\code_index.db"
  Delete "$INSTDIR\code_index.db-wal"
  Delete "$INSTDIR\code_index.db-shm"
  Delete "$INSTDIR\decia-settings.json"
  Delete "$INSTDIR\cache_debug.log"
  RMDir /r "$INSTDIR\skills"
  RMDir /r "$INSTDIR\mcps"
SectionEnd

Section "-un.Cleanup"
  RMDir "$INSTDIR"
SectionEnd

!insertmacro MUI_UNFUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${un_SecApp} $(UNDESC_APP)
  !insertmacro MUI_DESCRIPTION_TEXT ${un_SecData} $(UNDESC_DATA)
!insertmacro MUI_UNFUNCTION_DESCRIPTION_END
