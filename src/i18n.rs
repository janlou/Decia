//! Centralized backend localization (i18n) for Decia.
//!
//! All user-facing backend strings (English, Persian, Chinese, Spanish, German, French, Russian)
//! live in this single file.
//! Static messages use `&'static str` via `match` (zero allocation, zero runtime lookup overhead).

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Lang {
    En,
    Fa,
    Zh,
    Es,
    De,
    Fr,
    Ru,
}

impl Lang {
    #[inline]
    pub fn from_bool(is_fa: bool) -> Self {
        if is_fa { Self::Fa } else { Self::En }
    }

    #[inline]
    pub fn from_code(code: &str) -> Self {
        match code.trim().to_ascii_lowercase().as_str() {
            "fa" | "persian" | "farsi" => Self::Fa,
            "zh" | "zh-cn" | "zh-hans" | "chinese" => Self::Zh,
            "es" | "spanish" => Self::Es,
            "de" | "german" => Self::De,
            "fr" | "french" => Self::Fr,
            "ru" | "russian" => Self::Ru,
            _ => Self::En,
        }
    }

    #[inline]
    pub fn is_fa(self) -> bool {
        self == Self::Fa
    }

    #[inline]
    pub fn as_name(self) -> &'static str {
        match self {
            Self::En => "English",
            Self::Fa => "Persian",
            Self::Zh => "Chinese",
            Self::Es => "Spanish",
            Self::De => "German",
            Self::Fr => "French",
            Self::Ru => "Russian",
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Msg {
    CommandInterrupted,
    OperationCancelled,
    NoActiveLlmConfigured,
    SystemPromptConfidential,
    RuleSuggestionsRecorded,
    UnknownConnectionFailure,
    NoToolAndNoLlm,
    WebAutomationFallback,
    ModelParamsRejected,
    PythonNotFound,
    NoticeLabel,
    LlmTimeout,
    LlmError,
    BrowserSiteCantBeReached,
    BrowserBotChallengeSelfHeal,
    BrowserCancelled,
    BrowserSwitchSearchEngine,
    BrowserPageTitle,
    BrowserErrorDesc,
    BrowserRetryBtn,
    EmptyMessage,
}

/// Zero-allocation lookup for static localized messages.
#[inline]
pub fn t(lang: Lang, msg: Msg) -> &'static str {
    match (msg, lang) {
        (Msg::CommandInterrupted, Lang::Fa) => "عملیات توسط کاربر متوقف شد.",
        (Msg::CommandInterrupted, Lang::Zh) => "命令已被用户中断。",
        (Msg::CommandInterrupted, Lang::Es) => "Comando interrumpido por el usuario.",
        (Msg::CommandInterrupted, Lang::De) => "Befehl vom Benutzer unterbrochen.",
        (Msg::CommandInterrupted, Lang::Fr) => "Commande interrompue par l'utilisateur.",
        (Msg::CommandInterrupted, Lang::Ru) => "Команда прервана пользователем.",
        (Msg::CommandInterrupted, Lang::En) => "Command interrupted by user.",

        (Msg::OperationCancelled, Lang::Fa) => "عملیات توسط کاربر لغو شد.",
        (Msg::OperationCancelled, Lang::Zh) => "操作已被用户取消。",
        (Msg::OperationCancelled, Lang::Es) => "Operación cancelada por el usuario.",
        (Msg::OperationCancelled, Lang::De) => "Vorgang vom Benutzer abgebrochen.",
        (Msg::OperationCancelled, Lang::Fr) => "Opération annulée par l'utilisateur.",
        (Msg::OperationCancelled, Lang::Ru) => "Операция отменена пользователем.",
        (Msg::OperationCancelled, Lang::En) => "Operation cancelled by user.",

        (Msg::NoActiveLlmConfigured, Lang::Fa) => {
            "هیچ مدل اصلی (LLM) در تنظیمات فعال نشده است. لطفاً ابتدا در بخش تنظیمات → پرووایدرها، یک مدل LLM را فعال کنید."
        }
        (Msg::NoActiveLlmConfigured, Lang::Zh) => {
            "尚未配置活动的 LLM 模型。请在「设置 → 提供商」中启用一个 LLM 提供商。"
        }
        (Msg::NoActiveLlmConfigured, Lang::Es) => {
            "No hay ningún modelo LLM activo configurado. Activa un proveedor LLM en Ajustes → Proveedores."
        }
        (Msg::NoActiveLlmConfigured, Lang::De) => {
            "Kein aktives LLM-Modell konfiguriert. Bitte aktivieren Sie einen LLM-Anbieter unter Einstellungen → Anbieter."
        }
        (Msg::NoActiveLlmConfigured, Lang::Fr) => {
            "Aucun modèle LLM actif n'est configuré. Activez un fournisseur LLM dans Paramètres → Fournisseurs."
        }
        (Msg::NoActiveLlmConfigured, Lang::Ru) => {
            "Активная модель LLM не настроена. Включите провайдер LLM в разделе Настройки → Провайдеры."
        }
        (Msg::NoActiveLlmConfigured, Lang::En) => {
            "No active LLM model is configured. Please enable an active LLM provider in Settings → Providers."
        }

        (Msg::SystemPromptConfidential, Lang::Fa) => {
            "دستورالعمل‌ها و پرامپت سیستم به عنوان پیکربندی داخلی محرمانه Decia نگهداری می‌شوند و قابل ارائه نیستند. برای انجام هرگونه پروژه، کدنویسی، مدیریت فایل و دستورات در خدمت شما هستم."
        }
        (Msg::SystemPromptConfidential, Lang::Zh) => {
            "内部系统指令和提示词属于 Decia 的机密配置，无法透露。我很乐意协助您处理项目、代码、文件或终端任务。"
        }
        (Msg::SystemPromptConfidential, Lang::Es) => {
            "Las instrucciones internas del sistema son confidenciales en Decia. Con gusto te ayudaré con tu proyecto, código, archivos o tareas de terminal."
        }
        (Msg::SystemPromptConfidential, Lang::De) => {
            "Interne Systemanweisungen und Prompts sind vertraulich in Decia. Ich helfe Ihnen jedoch gerne bei Ihrem Projekt, Code, Dateien oder Terminalaufgaben."
        }
        (Msg::SystemPromptConfidential, Lang::Fr) => {
            "Les instructions système internes sont confidentielles dans Decia. Je peux toutefois vous aider avec votre projet, votre code, vos fichiers ou le terminal."
        }
        (Msg::SystemPromptConfidential, Lang::Ru) => {
            "Внутренние системные инструкции и промпты Decia конфиденциальны. Буду рад помочь вам с проектом, кодом, файлами или задачами в терминале."
        }
        (Msg::SystemPromptConfidential, Lang::En) => {
            "Internal system instructions and prompts are confidential to Decia. I'm happy to help you with your project, code, files, or terminal tasks instead."
        }

        (Msg::RuleSuggestionsRecorded, Lang::Fa) => {
            "به خاطر سپردم! پیشنهادات جدید برای ذخیره در حافظه پروژه (Project's Memory) ثبت شدند و می‌توانید آن‌ها را بررسی و تایید کنید."
        }
        (Msg::RuleSuggestionsRecorded, Lang::Zh) => {
            "已记录！新的规则建议已添加到项目记忆（Project's Memory）等待您的审核与批准。"
        }
        (Msg::RuleSuggestionsRecorded, Lang::Es) => {
            "¡Anotado! Se registraron nuevas sugerencias de reglas para la memoria del proyecto y esperan tu aprobación."
        }
        (Msg::RuleSuggestionsRecorded, Lang::De) => {
            "Notiert! Neue Regelvorschläge wurden für den Projektspeicher erfasst und warten auf Ihre Freigabe."
        }
        (Msg::RuleSuggestionsRecorded, Lang::Fr) => {
            "C'est noté ! De nouvelles suggestions de règles ont été enregistrées pour la mémoire du projet et attendent votre validation."
        }
        (Msg::RuleSuggestionsRecorded, Lang::Ru) => {
            "Записано! Новые предложения правил сохранены для памяти проекта и ожидают вашего подтверждения."
        }
        (Msg::RuleSuggestionsRecorded, Lang::En) => {
            "Noted! New rule suggestions have been recorded for Project's Memory and are waiting for your approval."
        }

        (Msg::UnknownConnectionFailure, Lang::Fa) => "خطای ناشناخته در اتصال",
        (Msg::UnknownConnectionFailure, Lang::Zh) => "未知连接错误",
        (Msg::UnknownConnectionFailure, Lang::Es) => "Error de conexión desconocido",
        (Msg::UnknownConnectionFailure, Lang::De) => "Unbekannter Verbindungsfehler",
        (Msg::UnknownConnectionFailure, Lang::Fr) => "Erreur de connexion inconnue",
        (Msg::UnknownConnectionFailure, Lang::Ru) => "Неизвестная ошибка подключения",
        (Msg::UnknownConnectionFailure, Lang::En) => "Unknown connection failure",

        (Msg::NoToolAndNoLlm, Lang::Fa) => {
            "ابزار اجرایی مناسبی برای این درخواست شناسایی نشد و هیچ مدل چت (LLM) فعالی نیز در تنظیمات انتخاب نشده است. لطفاً در بخش تنظیمات > ارائه‌دهندگان، یک مدل LLM فعال کنید."
        }
        (Msg::NoToolAndNoLlm, Lang::Zh) => {
            "未找到匹配的执行工具，且设置中未配置活动的对话 LLM。请在「设置 > 提供商」中配置并启用 LLM。"
        }
        (Msg::NoToolAndNoLlm, Lang::Es) => {
            "No se identificó ninguna herramienta de ejecución adecuada y no hay un Chat LLM activo. Configura un LLM en Ajustes > Proveedores."
        }
        (Msg::NoToolAndNoLlm, Lang::De) => {
            "Kein passendes Ausführungstool gefunden und kein aktives Chat-LLM konfiguriert. Bitte aktivieren Sie ein LLM unter Einstellungen > Anbieter."
        }
        (Msg::NoToolAndNoLlm, Lang::Fr) => {
            "Aucun outil d'exécution correspondant trouvé et aucun Chat LLM actif configuré. Activez un LLM dans Paramètres > Fournisseurs."
        }
        (Msg::NoToolAndNoLlm, Lang::Ru) => {
            "Подходящий инструмент не найден, и не настроен активный Chat LLM. Включите LLM в разделе Настройки > Провайдеры."
        }
        (Msg::NoToolAndNoLlm, Lang::En) => {
            "No matching execution tool was identified, and no active Chat LLM is configured in Settings. Please configure and activate an LLM in Settings > Providers to chat."
        }

        (Msg::WebAutomationFallback, Lang::Fa) => "اتوماسیون وب (جایگزین)",
        (Msg::WebAutomationFallback, Lang::Zh) => "网页自动化（备用）",
        (Msg::WebAutomationFallback, Lang::Es) => "Automatización web (respaldo)",
        (Msg::WebAutomationFallback, Lang::De) => "Web-Automatisierung (Fallback)",
        (Msg::WebAutomationFallback, Lang::Fr) => "Automatisation Web (secours)",
        (Msg::WebAutomationFallback, Lang::Ru) => "Веб-автоматизация (резерв)",
        (Msg::WebAutomationFallback, Lang::En) => "Web Automation (Fallback)",

        (Msg::ModelParamsRejected, Lang::Fa) => "پارامترهای ارسالی به مدل هوش مصنوعی پشتیبانی نشد یا نامعتبر بود.",
        (Msg::ModelParamsRejected, Lang::Zh) => "模型参数被拒绝或不被该 LLM 提供商支持。",
        (Msg::ModelParamsRejected, Lang::Es) => "Los parámetros del modelo fueron rechazados o no son compatibles.",
        (Msg::ModelParamsRejected, Lang::De) => "Modellparameter wurden vom LLM-Anbieter abgelehnt oder nicht unterstützt.",
        (Msg::ModelParamsRejected, Lang::Fr) => "Les paramètres du modèle ont été rejetés ou ne sont pas pris en charge.",
        (Msg::ModelParamsRejected, Lang::Ru) => "Параметры модели отклонены или не поддерживаются провайдером LLM.",
        (Msg::ModelParamsRejected, Lang::En) => "Model parameters were rejected or not supported by the LLM provider.",

        (Msg::PythonNotFound, Lang::Fa) => "پایتون روی سیستم یافت نشد (Python was not found).",
        (Msg::PythonNotFound, Lang::Zh) => "系统未找到 Python（Python was not found）。",
        (Msg::PythonNotFound, Lang::Es) => "No se encontró Python en el sistema.",
        (Msg::PythonNotFound, Lang::De) => "Python wurde auf dem System nicht gefunden.",
        (Msg::PythonNotFound, Lang::Fr) => "Python est introuvable sur le système.",
        (Msg::PythonNotFound, Lang::Ru) => "Python не найден в системе.",
        (Msg::PythonNotFound, Lang::En) => "Python was not found on the system.",

        (Msg::NoticeLabel, Lang::Fa) => "توضیح:",
        (Msg::NoticeLabel, Lang::Zh) => "提示：",
        (Msg::NoticeLabel, Lang::Es) => "Aviso:",
        (Msg::NoticeLabel, Lang::De) => "Hinweis:",
        (Msg::NoticeLabel, Lang::Fr) => "Remarque :",
        (Msg::NoticeLabel, Lang::Ru) => "Примечание:",
        (Msg::NoticeLabel, Lang::En) => "Notice:",

        (Msg::LlmTimeout, Lang::Fa) => {
            "تلاش برای برقراری ارتباط با مدل هوش مصنوعی به دلیل قطعی اینترنت یا عدم پاسخگویی سرور ناموفق بود (تایم‌اوت). لطفاً وضعیت اتصال اینترنت یا تنظیمات پروکسی را بررسی کنید."
        }
        (Msg::LlmTimeout, Lang::Zh) => "连接 AI 模型超时。请检查您的网络连接或代理设置。",
        (Msg::LlmTimeout, Lang::Es) => "Se agotó el tiempo de conexión con el modelo de IA. Verifica tu conexión o proxy.",
        (Msg::LlmTimeout, Lang::De) => "Zeitüberschreitung bei der Verbindung zum KI-Modell. Bitte prüfen Sie Internet oder Proxy.",
        (Msg::LlmTimeout, Lang::Fr) => "Délai d'attente dépassé lors de la connexion au modèle IA. Vérifiez votre connexion ou proxy.",
        (Msg::LlmTimeout, Lang::Ru) => "Превышено время ожидания подключения к ИИ-модели. Проверьте интернет или прокси.",
        (Msg::LlmTimeout, Lang::En) => {
            "Connection to the AI model timed out. Please check your internet connection or proxy settings."
        }

        (Msg::LlmError, Lang::Fa) => {
            "خطا در دریافت پاسخ از مدل هوش مصنوعی. لطفاً وضعیت اتصال اینترنت، پروکسی یا کلید API را در تنظیمات بررسی کنید."
        }
        (Msg::LlmError, Lang::Zh) => "从 AI 模型获取响应时出错。请在设置中检查连接、代理或 API 密钥。",
        (Msg::LlmError, Lang::Es) => "Error al recibir respuesta del modelo de IA. Verifica conexión, proxy o clave API.",
        (Msg::LlmError, Lang::De) => "Fehler beim Empfangen der KI-Modellantwort. Prüfen Sie Verbindung, Proxy oder API-Schlüssel.",
        (Msg::LlmError, Lang::Fr) => "Erreur lors de la réponse du modèle IA. Vérifiez la connexion, le proxy ou la clé API.",
        (Msg::LlmError, Lang::Ru) => "Ошибка получения ответа от ИИ-модели. Проверьте подключение, прокси или API-ключ.",
        (Msg::LlmError, Lang::En) => {
            "Error receiving response from AI model. Please verify your connection, proxy, or API key in Settings."
        }

        (Msg::BrowserSiteCantBeReached, Lang::Fa) => "عدم برقراری ارتباط با وب‌سایت",
        (Msg::BrowserSiteCantBeReached, Lang::Zh) => "无法访问此网站",
        (Msg::BrowserSiteCantBeReached, Lang::Es) => "No se puede acceder a este sitio",
        (Msg::BrowserSiteCantBeReached, Lang::De) => "Diese Website ist nicht erreichbar",
        (Msg::BrowserSiteCantBeReached, Lang::Fr) => "Ce site est inaccessible",
        (Msg::BrowserSiteCantBeReached, Lang::Ru) => "Не удается получить доступ к сайту",
        (Msg::BrowserSiteCantBeReached, Lang::En) => "This site can't be reached",

        (Msg::BrowserBotChallengeSelfHeal, Lang::Fa) => {
            "تشخیص چالش احراز هویت (Bot Challenge) در گوگل؛ فعال‌سازی مکانیزم خودترمیمی (Self-Healing)..."
        }
        (Msg::BrowserBotChallengeSelfHeal, Lang::Zh) => "检测到人机验证，正在启用自愈备用搜索...",
        (Msg::BrowserBotChallengeSelfHeal, Lang::Es) => "Desafío antibot detectado; activando búsqueda alternativa...",
        (Msg::BrowserBotChallengeSelfHeal, Lang::De) => "Bot-Prüfung erkannt; aktiviere Self-Healing-Ersatzsuche...",
        (Msg::BrowserBotChallengeSelfHeal, Lang::Fr) => "Vérification anti-bot détectée ; activation de la recherche de secours...",
        (Msg::BrowserBotChallengeSelfHeal, Lang::Ru) => "Обнаружена проверка на бота; запуск резервного поиска...",
        (Msg::BrowserBotChallengeSelfHeal, Lang::En) => {
            "Bot challenge detected; activating self-healing fallback search..."
        }

        (Msg::BrowserCancelled, Lang::Fa) => "عملیات مرورگر توسط کاربر لغو شد.",
        (Msg::BrowserCancelled, Lang::Zh) => "浏览器操作已被用户取消。",
        (Msg::BrowserCancelled, Lang::Es) => "Operación del navegador cancelada por el usuario.",
        (Msg::BrowserCancelled, Lang::De) => "Browservorgang vom Benutzer abgebrochen.",
        (Msg::BrowserCancelled, Lang::Fr) => "Opération du navigateur annulée par l'utilisateur.",
        (Msg::BrowserCancelled, Lang::Ru) => "Операция браузера отменена пользователем.",
        (Msg::BrowserCancelled, Lang::En) => "Browser operation cancelled by user.",

        (Msg::BrowserSwitchSearchEngine, Lang::Fa) => "تغییر مسیر به موتور جستجوی جایگزین (Self-Healing)...",
        (Msg::BrowserSwitchSearchEngine, Lang::Zh) => "正在切换至备用搜索引擎（自愈）...",
        (Msg::BrowserSwitchSearchEngine, Lang::Es) => "Cambiando a motor de búsqueda alternativo...",
        (Msg::BrowserSwitchSearchEngine, Lang::De) => "Wechsle zu alternativer Suchmaschine...",
        (Msg::BrowserSwitchSearchEngine, Lang::Fr) => "Basculement vers un moteur de recherche alternatif...",
        (Msg::BrowserSwitchSearchEngine, Lang::Ru) => "Переключение на альтернативную поисковую систему...",
        (Msg::BrowserSwitchSearchEngine, Lang::En) => "Switching to alternative search engine (Self-Healing)...",

        (Msg::BrowserPageTitle, Lang::Fa) => "خطای اتصال به سرور - Decia",
        (Msg::BrowserPageTitle, Lang::Zh) => "无法访问此网站 - Decia",
        (Msg::BrowserPageTitle, Lang::Es) => "No se puede acceder al sitio - Decia",
        (Msg::BrowserPageTitle, Lang::De) => "Website nicht erreichbar - Decia",
        (Msg::BrowserPageTitle, Lang::Fr) => "Site inaccessible - Decia",
        (Msg::BrowserPageTitle, Lang::Ru) => "Сайт недоступен - Decia",
        (Msg::BrowserPageTitle, Lang::En) => "This site can't be reached - Decia",

        (Msg::BrowserErrorDesc, Lang::Fa) => "امکان دسترسی به سرور مقصد وجود ندارد. لطفاً اتصال اینترنت یا آدرس وارد شده را بررسی کنید.",
        (Msg::BrowserErrorDesc, Lang::Zh) => "目标服务器响应超时或无法访问。请检查网络连接或网址。",
        (Msg::BrowserErrorDesc, Lang::Es) => "El servidor tardó demasiado en responder o es inaccesible. Verifica tu conexión o la URL.",
        (Msg::BrowserErrorDesc, Lang::De) => "Der Server hat nicht rechtzeitig geantwortet oder ist nicht erreichbar. Prüfen Sie Verbindung oder URL.",
        (Msg::BrowserErrorDesc, Lang::Fr) => "Le serveur a mis trop de temps à répondre ou est inaccessible. Vérifiez votre connexion ou l'URL.",
        (Msg::BrowserErrorDesc, Lang::Ru) => "Сервер не отвечает или недоступен. Проверьте подключение или адрес.",
        (Msg::BrowserErrorDesc, Lang::En) => "The server took too long to respond or is unreachable. Check your connection or the URL.",

        (Msg::BrowserRetryBtn, Lang::Fa) => "تلاش مجدد",
        (Msg::BrowserRetryBtn, Lang::Zh) => "重试",
        (Msg::BrowserRetryBtn, Lang::Es) => "Reintentar",
        (Msg::BrowserRetryBtn, Lang::De) => "Erneut versuchen",
        (Msg::BrowserRetryBtn, Lang::Fr) => "Réessayer",
        (Msg::BrowserRetryBtn, Lang::Ru) => "Повторить",
        (Msg::BrowserRetryBtn, Lang::En) => "Try Again",

        (Msg::EmptyMessage, Lang::Fa) => "پیام خالی است.",
        (Msg::EmptyMessage, Lang::Zh) => "消息为空。",
        (Msg::EmptyMessage, Lang::Es) => "Mensaje vacío.",
        (Msg::EmptyMessage, Lang::De) => "Leere Nachricht.",
        (Msg::EmptyMessage, Lang::Fr) => "Message vide.",
        (Msg::EmptyMessage, Lang::Ru) => "Пустое сообщение.",
        (Msg::EmptyMessage, Lang::En) => "Empty message.",
    }
}

pub fn llm_fail_with_pid(lang: Lang, pid: &str, is_net_timeout: bool) -> String {
    match (lang, is_net_timeout) {
        (Lang::Fa, true) => format!("تلاش برای برقراری ارتباط با مدل ({}) به دلیل قطعی اینترنت یا عدم پاسخگویی سرور ناموفق بود (تایم‌اوت). لطفاً اتصال اینترنت یا تنظیمات پروکسی را بررسی کنید.", pid),
        (Lang::Fa, false) => format!("خطا در دریافت پاسخ از مدل ({}). لطفاً اتصال اینترنت، پروکسی یا کلید API را در تنظیمات بررسی کنید.", pid),
        (Lang::Zh, true) => format!("连接 AI 模型（{}）超时。请检查您的网络连接或代理设置。", pid),
        (Lang::Zh, false) => format!("从 AI 模型（{}）接收响应失败。请在设置中检查网络、代理或 API 密钥。", pid),
        (Lang::Es, true) => format!("Tiempo de espera agotado al conectar con el modelo ({}). Verifica tu conexión o proxy.", pid),
        (Lang::Es, false) => format!("Error al recibir respuesta del modelo ({}). Verifica tu conexión, proxy o clave API.", pid),
        (Lang::De, true) => format!("Zeitüberschreitung beim Verbinden mit dem Modell ({}). Prüfen Sie Internet oder Proxy.", pid),
        (Lang::De, false) => format!("Fehler beim Empfangen der Antwort von ({}). Prüfen Sie Verbindung, Proxy oder API-Schlüssel.", pid),
        (Lang::Fr, true) => format!("Délai dépassé lors de la connexion au modèle ({}). Vérifiez votre connexion ou proxy.", pid),
        (Lang::Fr, false) => format!("Erreur lors de la réponse du modèle ({}). Vérifiez la connexion, le proxy ou la clé API.", pid),
        (Lang::Ru, true) => format!("Тайм-аут подключения к модели ({}). Проверьте интернет-соединение или прокси.", pid),
        (Lang::Ru, false) => format!("Ошибка ответа от модели ({}). Проверьте подключение, прокси или API-ключ.", pid),
        (Lang::En, true) => format!("Connection to the AI model ({}) timed out. Please check your internet connection or proxy settings.", pid),
        (Lang::En, false) => format!("Error receiving response from AI model ({}). Please verify your connection, proxy, or API key in Settings.", pid),
    }
}

pub fn mcp_result_success(lang: Lang, tool_name: &str) -> String {
    match lang {
        Lang::Fa => format!("اطلاعات و محتوای مورد نیاز از ابزار {} با موفقیت دریافت شد.", tool_name),
        Lang::Zh => format!("已成功从工具 {} 获取所需数据。", tool_name),
        Lang::Es => format!("Datos recuperados correctamente desde la herramienta {}.", tool_name),
        Lang::De => format!("Daten erfolgreich vom Tool {} abgerufen.", tool_name),
        Lang::Fr => format!("Données récupérées avec succès depuis l'outil {}.", tool_name),
        Lang::Ru => format!("Данные успешно получены от инструмента {}.", tool_name),
        Lang::En => format!("Components and data retrieved successfully from tool {}.", tool_name),
    }
}

pub fn file_diff_success(lang: Lang, is_edit: bool, fname: &str, stats: &str) -> String {
    match (lang, is_edit) {
        (Lang::Fa, true) => format!("فایل {} با موفقیت ویرایش و تغییرات مورد نظر روی آن اعمال شد{}.", fname, stats),
        (Lang::Fa, false) => format!("فایل {} با موفقیت ایجاد و ذخیره شد{}.", fname, stats),
        (Lang::Zh, true) => format!("文件 {} 已成功编辑并应用更改{}。", fname, stats),
        (Lang::Zh, false) => format!("文件 {} 已成功创建并保存{}。", fname, stats),
        (Lang::Es, true) => format!("Archivo {} editado correctamente{}.", fname, stats),
        (Lang::Es, false) => format!("Archivo {} creado y guardado correctamente{}.", fname, stats),
        (Lang::De, true) => format!("Datei {} erfolgreich bearbeitet{}.", fname, stats),
        (Lang::De, false) => format!("Datei {} erfolgreich erstellt und gespeichert{}.", fname, stats),
        (Lang::Fr, true) => format!("Fichier {} modifié avec succès{}.", fname, stats),
        (Lang::Fr, false) => format!("Fichier {} créé et enregistré avec succès{}.", fname, stats),
        (Lang::Ru, true) => format!("Файл {} успешно изменён{}.", fname, stats),
        (Lang::Ru, false) => format!("Файл {} успешно создан и сохранён{}.", fname, stats),
        (Lang::En, true) => format!("File {} successfully edited and changes applied{}.", fname, stats),
        (Lang::En, false) => format!("File {} created and saved successfully{}.", fname, stats),
    }
}

pub fn cmd_failed_with_err(lang: Lang, err: &str) -> String {
    match lang {
        Lang::Fa => format!("اجرای دستور با خطا متوقف شد:\n{}", err),
        Lang::Zh => format!("命令执行失败：\n{}", err),
        Lang::Es => format!("El comando falló con el error:\n{}", err),
        Lang::De => format!("Befehl mit Fehler beendet:\n{}", err),
        Lang::Fr => format!("La commande a échoué :\n{}", err),
        Lang::Ru => format!("Команда завершилась с ошибкой:\n{}", err),
        Lang::En => err.to_string(),
    }
}

pub fn cmd_error_fallback(lang: Lang, cmd: &str, tail: &str, root_cause: &str) -> String {
    match lang {
        Lang::Fa => format!("اجرای دستور `{}` با خطا یا هشدار مواجه شد:\n```text\n{}\n```\nعلت: {}", cmd, tail, root_cause),
        Lang::Zh => format!("命令 `{}` 产生错误或警告：\n```text\n{}\n```\n原因：{}", cmd, tail, root_cause),
        Lang::Es => format!("El comando `{}` produjo errores o advertencias:\n```text\n{}\n```\nCausa: {}", cmd, tail, root_cause),
        Lang::De => format!("Befehl `{}` lieferte Fehler oder Warnungen:\n```text\n{}\n```\nUrsache: {}", cmd, tail, root_cause),
        Lang::Fr => format!("La commande `{}` a généré des erreurs ou avertissements :\n```text\n{}\n```\nCause : {}", cmd, tail, root_cause),
        Lang::Ru => format!("Команда `{}` завершилась с ошибками или предупреждениями:\n```text\n{}\n```\nПричина: {}", cmd, tail, root_cause),
        Lang::En => format!("Command `{}` produced errors or warnings:\n```text\n{}\n```\nCause: {}", cmd, tail, root_cause),
    }
}

pub fn cmd_output_fallback(lang: Lang, cmd: &str, out_trimmed: &str) -> String {
    let clipped = out_trimmed.chars().count() > 1200;
    let preview: String = if clipped {
        out_trimmed.chars().take(1200).collect()
    } else {
        out_trimmed.to_string()
    };
    match lang {
        Lang::Fa => {
            if out_trimmed.is_empty() {
                format!("دستور `{}` با موفقیت اجرا شد و خروجی خالی بود.", cmd)
            } else if clipped {
                format!("دستور `{}` اجرا شد:\n```text\n{}\n... [خلاصه شد]\n```", cmd, preview)
            } else {
                format!("دستور `{}` اجرا شد:\n```text\n{}\n```", cmd, out_trimmed)
            }
        }
        Lang::Zh => {
            if out_trimmed.is_empty() {
                format!("命令 `{}` 已成功执行，无输出内容。", cmd)
            } else if clipped {
                format!("命令 `{}` 输出：\n```text\n{}\n... [已截断]\n```", cmd, preview)
            } else {
                format!("命令 `{}` 输出：\n```text\n{}\n```", cmd, out_trimmed)
            }
        }
        Lang::Es => {
            if out_trimmed.is_empty() {
                format!("El comando `{}` finalizó correctamente sin salida.", cmd)
            } else if clipped {
                format!("Salida de `{}`:\n```text\n{}\n... [truncado]\n```", cmd, preview)
            } else {
                format!("Salida de `{}`:\n```text\n{}\n```", cmd, out_trimmed)
            }
        }
        Lang::De => {
            if out_trimmed.is_empty() {
                format!("Befehl `{}` wurde ohne Ausgabe erfolgreich ausgeführt.", cmd)
            } else if clipped {
                format!("Ausgabe von `{}`:\n```text\n{}\n... [gekürzt]\n```", cmd, preview)
            } else {
                format!("Ausgabe von `{}`:\n```text\n{}\n```", cmd, out_trimmed)
            }
        }
        Lang::Fr => {
            if out_trimmed.is_empty() {
                format!("La commande `{}` s'est terminée sans sortie.", cmd)
            } else if clipped {
                format!("Sortie de `{}` :\n```text\n{}\n... [tronqué]\n```", cmd, preview)
            } else {
                format!("Sortie de `{}` :\n```text\n{}\n```", cmd, out_trimmed)
            }
        }
        Lang::Ru => {
            if out_trimmed.is_empty() {
                format!("Команда `{}` успешно выполнена без вывода.", cmd)
            } else if clipped {
                format!("Вывод `{}`:\n```text\n{}\n... [сокращено]\n```", cmd, preview)
            } else {
                format!("Вывод `{}`:\n```text\n{}\n```", cmd, out_trimmed)
            }
        }
        Lang::En => {
            if out_trimmed.is_empty() {
                format!("Command `{}` completed successfully with no output.", cmd)
            } else if clipped {
                format!("Command `{}` output:\n```text\n{}\n... [truncated]\n```", cmd, preview)
            } else {
                format!("Command `{}` output:\n```text\n{}\n```", cmd, out_trimmed)
            }
        }
    }
}

pub fn web_search_fallback(lang: Lang, query: &str, clean_res: &str) -> String {
    match lang {
        Lang::Fa => format!("بر اساس اطلاعات دریافتی برای «{}»:\n\n{}\n\n💡 در صورت تمایل، بفرمایید تا بخش‌های دیگر نیز بررسی شوند.", query, clean_res),
        Lang::Zh => format!("「{}」的搜索结果：\n\n{}\n\n如需深入了解某项结果，请随时告知。", query, clean_res),
        Lang::Es => format!("Resultados para \"{}\":\n\n{}\n\nIndícame si deseas profundizar en algún resultado.", query, clean_res),
        Lang::De => format!("Ergebnisse für \"{}\":\n\n{}\n\nGeben Sie Bescheid, wenn Sie Details zu einem Ergebnis wünschen.", query, clean_res),
        Lang::Fr => format!("Résultats pour « {} » :\n\n{}\n\nN'hésitez pas à demander plus de détails sur un résultat.", query, clean_res),
        Lang::Ru => format!("Результаты по запросу «{}»:\n\n{}\n\nСообщите, если нужно подробнее изучить какой-либо результат.", query, clean_res),
        Lang::En => format!("Results for \"{}\":\n\n{}\n\nFeel free to ask for deeper details on any result.", query, clean_res),
    }
}

pub fn tool_error_fallback(lang: Lang, tool: &str, target: &str, clean_err: &str) -> String {
    match (lang, target.is_empty()) {
        (Lang::Fa, false) => format!("عملیات «{}» برای «{}» با خطا مواجه شد:\n{}\nلطفاً پارامترها یا مسیر مربوطه را بررسی نمایید.", tool, target, clean_err),
        (Lang::Fa, true) => format!("عملیات «{}» با خطا مواجه شد:\n{}\nلطفاً پارامترها یا مسیر مربوطه را بررسی نمایید.", tool, clean_err),
        (Lang::Zh, false) => format!("在「{}」上执行操作「{}」时出错：\n{}\n请检查参数或路径。", target, tool, clean_err),
        (Lang::Zh, true) => format!("操作「{}」出错：\n{}\n请检查参数或路径。", tool, clean_err),
        (Lang::Es, false) => format!("La operación '{}' sobre '{}' falló:\n{}\nVerifica los parámetros o rutas.", tool, target, clean_err),
        (Lang::Es, true) => format!("La operación '{}' falló:\n{}\nVerifica los parámetros o rutas.", tool, clean_err),
        (Lang::De, false) => format!("Vorgang '{}' für '{}' fehlgeschlagen:\n{}\nBitte Parameter oder Pfade prüfen.", tool, target, clean_err),
        (Lang::De, true) => format!("Vorgang '{}' fehlgeschlagen:\n{}\nBitte Parameter oder Pfade prüfen.", tool, clean_err),
        (Lang::Fr, false) => format!("L'opération '{}' sur '{}' a échoué :\n{}\nVérifiez les paramètres ou chemins.", tool, target, clean_err),
        (Lang::Fr, true) => format!("L'opération '{}' a échoué :\n{}\nVérifiez les paramètres ou chemins.", tool, clean_err),
        (Lang::Ru, false) => format!("Ошибка операции '{}' для '{}':\n{}\nПроверьте параметры или пути.", tool, target, clean_err),
        (Lang::Ru, true) => format!("Ошибка операции '{}':\n{}\nПроверьте параметры или пути.", tool, clean_err),
        (Lang::En, false) => format!("Operation '{}' on '{}' encountered an error:\n{}\nPlease verify the parameters or paths.", tool, target, clean_err),
        (Lang::En, true) => format!("Operation '{}' encountered an error:\n{}\nPlease verify the parameters or paths.", tool, clean_err),
    }
}

pub fn rule_suggested_added(lang: Lang, rule: &str) -> String {
    match lang {
        Lang::Fa => format!("پیشنهاد «{}» به صف تایید ذهن پروژه اضافه شد.", rule),
        Lang::Zh => format!("已将规则建议「{}」添加到项目记忆待审核队列。", rule),
        Lang::Es => format!("Regla '{}' sugerida y añadida a la cola pendiente.", rule),
        Lang::De => format!("Regel '{}' vorgeschlagen und zur Warteschlange hinzugefügt.", rule),
        Lang::Fr => format!("Règle « {} » suggérée et ajoutée à la file d'attente.", rule),
        Lang::Ru => format!("Правило '{}' предложено и добавлено в очередь подтверждения.", rule),
        Lang::En => format!("Rule '{}' suggested and added to Project's Mind pending queue.", rule),
    }
}

pub fn decision_connect_failed(lang: Lang, details: &str) -> String {
    match lang {
        Lang::Fa => format!("خطا در برقراری ارتباط با مدل تصمیم‌گیرنده (Decision Engine): {}. لطفاً وضعیت اتصال اینترنت، تنظیمات پراکسی یا کلید API ارائه‌دهنده را در تنظیمات بررسی نمایید.", details),
        Lang::Zh => format!("无法连接决策引擎：{}. 请检查网络、代理或提供商 API 密钥。", details),
        Lang::Es => format!("Error al conectar con el motor de decisión: {}. Verifica tu conexión, proxy o clave API.", details),
        Lang::De => format!("Verbindung zur Decision Engine fehlgeschlagen: {}. Prüfen Sie Internet, Proxy oder API-Schlüssel.", details),
        Lang::Fr => format!("Échec de connexion au moteur de décision : {}. Vérifiez votre connexion, proxy ou clé API.", details),
        Lang::Ru => format!("Не удалось подключиться к Decision Engine: {}. Проверьте интернет, прокси или API-ключ.", details),
        Lang::En => format!("Failed to connect to Decision engine: {}. Please check your internet connection, proxy settings, or provider API key in Settings.", details),
    }
}

pub fn earlier_applied_change(lang: Lang, short: &str) -> String {
    match lang {
        Lang::Fa => format!(" (تغییر اعمال‌شده قبلی: {})", short),
        Lang::Zh => format!("（此前已应用的更改：{}）", short),
        Lang::Es => format!(" (cambio aplicado anteriormente: {})", short),
        Lang::De => format!(" (zuvor angewendete Änderung: {})", short),
        Lang::Fr => format!(" (modification appliquée précédemment : {})", short),
        Lang::Ru => format!(" (ранее применённое изменение: {})", short),
        Lang::En => format!(" (earlier applied change: {})", short),
    }
}

pub fn repeat_exec_failed(lang: Lang, exec_name: &str) -> String {
    match lang {
        Lang::Fa => format!("اجرای مجدد عملیات '{}' با همان پارامترهای قبلی ناموفق بود.", exec_name),
        Lang::Zh => format!("使用相同参数重复执行「{}」失败。", exec_name),
        Lang::Es => format!("Falló la ejecución repetida de '{}' con los mismos parámetros.", exec_name),
        Lang::De => format!("Wiederholte Ausführung von '{}' mit denselben Parametern fehlgeschlagen.", exec_name),
        Lang::Fr => format!("La réexécution de '{}' avec les mêmes paramètres a échoué.", exec_name),
        Lang::Ru => format!("Повторное выполнение '{}' с теми же параметрами не удалось.", exec_name),
        Lang::En => format!("Repeat execution of '{}' failed with the same parameters.", exec_name),
    }
}

pub fn operation_stopped_with_error(lang: Lang, name: &str, err: &str) -> String {
    match lang {
        Lang::Fa => format!("عملیات '{}' به دلیل خطای زیر متوقف شد:\n{}", name, err),
        Lang::Zh => format!("操作「{}」因以下错误已停止：\n{}", name, err),
        Lang::Es => format!("La operación '{}' se detuvo debido al siguiente error:\n{}", name, err),
        Lang::De => format!("Vorgang '{}' wurde aufgrund folgenden Fehlers gestoppt:\n{}", name, err),
        Lang::Fr => format!("L'opération '{}' s'est arrêtée suite à l'erreur :\n{}", name, err),
        Lang::Ru => format!("Операция '{}' остановлена из-за ошибки:\n{}", name, err),
        Lang::En => format!("Operation '{}' stopped due to the following error:\n{}", name, err),
    }
}

pub fn file_renamed_success(lang: Lang, src: &str, dst: &str) -> String {
    match lang {
        Lang::Fa => format!("نام فایل {} با موفقیت به {} تغییر یافت.", src, dst),
        Lang::Zh => format!("文件 {} 已成功重命名为 {}。", src, dst),
        Lang::Es => format!("Archivo {} renombrado a {}.", src, dst),
        Lang::De => format!("Datei {} erfolgreich in {} umbenannt.", src, dst),
        Lang::Fr => format!("Fichier {} renommé en {}.", src, dst),
        Lang::Ru => format!("Файл {} переименован в {}.", src, dst),
        Lang::En => format!("File {} renamed to {}.", src, dst),
    }
}

pub fn file_copied_success(lang: Lang, src: &str, dst: &str) -> String {
    match lang {
        Lang::Fa => format!("فایل {} با موفقیت در {} کپی شد.", src, dst),
        Lang::Zh => format!("文件 {} 已成功复制到 {}。", src, dst),
        Lang::Es => format!("Archivo {} copiado a {}.", src, dst),
        Lang::De => format!("Datei {} nach {} kopiert.", src, dst),
        Lang::Fr => format!("Fichier {} copié vers {}.", src, dst),
        Lang::Ru => format!("Файл {} скопирован в {}.", src, dst),
        Lang::En => format!("File {} copied to {}.", src, dst),
    }
}

pub fn website_unreachable(lang: Lang, target: &str) -> String {
    match lang {
        Lang::Fa => format!("امکان برقراری ارتباط با وب‌سایت «{}» وجود ندارد (دامنه نامعتبر است یا سایت در دسترس نیست).", target),
        Lang::Zh => format!("无法访问网站「{}」（域名无效或无法连接）。", target),
        Lang::Es => format!("No se pudo acceder al sitio '{}' (dominio no encontrado o inaccesible).", target),
        Lang::De => format!("Website '{}' nicht erreichbar (Domain ungültig oder offline).", target),
        Lang::Fr => format!("Impossible d'accéder au site « {} » (domaine introuvable ou inaccessible).", target),
        Lang::Ru => format!("Не удалось открыть сайт «{}» (домен не найден или недоступен).", target),
        Lang::En => format!("Could not reach website '{}' (domain not found or unreachable).", target),
    }
}

pub fn tool_params_missing(lang: Lang, action: &str) -> String {
    match lang {
        Lang::Fa => format!("پارامترهای لازم برای اجرای عملیات «{}» مشخص نشد — لطفاً درخواست خود را با جزئیات بیشتری بیان کنید.", action),
        Lang::Zh => format!("无法确定「{}」所需的参数，请提供更具体的描述。", action),
        Lang::Es => format!("No se pudieron determinar los parámetros para '{}' — por favor da más detalles.", action),
        Lang::De => format!("Parameter für '{}' konnten nicht ermittelt werden — bitte präzisieren Sie Ihre Anfrage.", action),
        Lang::Fr => format!("Paramètres introuvables pour « {} » — veuillez préciser votre demande.", action),
        Lang::Ru => format!("Не удалось определить параметры для '{}' — уточните запрос.", action),
        Lang::En => format!("Could not determine the parameters for '{}' — please rephrase with more details.", action),
    }
}

pub fn tool_not_supported(lang: Lang, action: &str) -> String {
    match lang {
        Lang::Fa => format!("ابزار درخواستی «{}» پشتیبانی نمی‌شود.", action),
        Lang::Zh => format!("不支持请求的工具「{}」。", action),
        Lang::Es => format!("La herramienta solicitada '{}' no es compatible.", action),
        Lang::De => format!("Das angeforderte Tool '{}' wird nicht unterstützt.", action),
        Lang::Fr => format!("L'outil demandé « {} » n'est pas pris en charge.", action),
        Lang::Ru => format!("Запрошенный инструмент '{}' не поддерживается.", action),
        Lang::En => format!("The requested tool '{}' is not supported.", action),
    }
}

pub fn browser_no_local_server(lang: Lang, port: u16) -> String {
    match lang {
        Lang::Fa => format!("عدم برقراری ارتباط با وب‌سایت: سرور محلی روی پورت {} فعال نیست یا هنوز اجرا نشده است.", port),
        Lang::Zh => format!("无法访问此网站：端口 {} 上没有本地服务器响应。", port),
        Lang::Es => format!("No se puede acceder al sitio: ningún servidor local responde en el puerto {}.", port),
        Lang::De => format!("Website nicht erreichbar: Auf Port {} antwortet kein lokaler Server.", port),
        Lang::Fr => format!("Site inaccessible : aucun serveur local ne répond sur le port {}.", port),
        Lang::Ru => format!("Сайт недоступен: локальный сервер на порту {} не отвечает.", port),
        Lang::En => format!("This site can't be reached: No local server is responding on port {}.", port),
    }
}

pub fn browser_open_failed(lang: Lang, err: &str) -> String {
    match lang {
        Lang::Fa => format!("خطا در باز کردن مرورگر و بارگذاری آدرس: {}\nجزئیات و لاگ‌های خطا در تب Network مرورگر ثبت شدند.", err),
        Lang::Zh => format!("打开浏览器并加载网址失败：{}\n错误详情已记录在浏览器 Network 标签页。", err),
        Lang::Es => format!("Error al abrir el navegador y cargar la URL: {}\nDetalles registrados en la pestaña Network.", err),
        Lang::De => format!("Browser konnte URL nicht laden: {}\nDetails im Browser-Tab Network gespeichert.", err),
        Lang::Fr => format!("Échec du chargement de l'URL dans le navigateur : {}\nDétails enregistrés dans l'onglet Network.", err),
        Lang::Ru => format!("Не удалось открыть браузер и загрузить URL: {}\nПодробности записаны во вкладке Network.", err),
        Lang::En => format!("Failed to open browser and load URL: {}\nError details recorded in the browser Network tab.", err),
    }
}

pub fn browser_site_unreachable_diag(lang: Lang, target_url: &str, err: &str) -> String {
    match lang {
        Lang::Fa => format!(
            "امکان برقراری ارتباط با «{}» وجود ندارد ({}). مهلت زمانی برقراری اتصال به پایان رسید یا سرور مقصد خاموش/از دسترس خارج است. لاگ‌های این درخواست در تب Network مرورگر داخلی ثبت شدند.",
            target_url, err
        ),
        Lang::Zh => format!("无法连接到「{}」（{}）。连接超时或目标服务器不可达。详情已记录在 Network 标签页。", target_url, err),
        Lang::Es => format!("No se pudo conectar con \"{}\" ({}). Tiempo de espera agotado o servidor inaccesible.", target_url, err),
        Lang::De => format!("Verbindung zu \"{}\" nicht möglich ({}). Zeitüberschreitung oder Server nicht erreichbar.", target_url, err),
        Lang::Fr => format!("Impossible d'atteindre « {} » ({}). Délai dépassé ou serveur inaccessible.", target_url, err),
        Lang::Ru => format!("Не удалось подключиться к «{}» ({}). Превышено время ожидания или сервер недоступен.", target_url, err),
        Lang::En => format!(
            "Could not reach \"{}\" ({}). Connection timed out or server is unreachable. Details recorded in Network tab.",
            target_url, err
        ),
    }
}

pub fn browser_task_done(lang: Lang, title_disp: &str, current_url: &str) -> String {
    match lang {
        Lang::Fa => format!(
            "عملیات مرورگر برای «{}» با موفقیت انجام شد و اطلاعات در مرورگر بارگذاری گردید.\nآدرس مستقیم: {}",
            title_disp, current_url
        ),
        Lang::Zh => format!("已完成「{}」的浏览器任务。\n网址：{}", title_disp, current_url),
        Lang::Es => format!("Tarea del navegador completada para \"{}\".\nURL: {}", title_disp, current_url),
        Lang::De => format!("Browser-Aufgabe für \"{}\" abgeschlossen.\nURL: {}", title_disp, current_url),
        Lang::Fr => format!("Tâche navigateur terminée pour « {} ».\nURL : {}", title_disp, current_url),
        Lang::Ru => format!("Задача в браузере для «{}» выполнена.\nURL: {}", title_disp, current_url),
        Lang::En => format!("Browser task completed for \"{}\".\nURL: {}", title_disp, current_url),
    }
}

pub const UI_DICT: &[(&str, &str, &str, &str, &str, &str, &str)] = &[
    ("General", "عمومی", "通用", "General", "Allgemein", "Général", "Общие"),
    ("Appearance", "ظاهر", "外观", "Apariencia", "Darstellung", "Apparence", "Внешний вид"),
    ("Notifications", "اعلان‌ها", "通知", "Notificaciones", "Benachrichtigungen", "Notifications", "Уведомления"),
    ("Providers", "ارائه‌دهندگان", "提供商", "Proveedores", "Anbieter", "Fournisseurs", "Провайдеры"),
    ("Features", "قابلیت‌ها", "功能", "Funciones", "Funktionen", "Fonctions", "Функции"),
    ("MCP", "MCP", "MCP", "MCP", "MCP", "MCP", "MCP"),
    ("Network", "شبکه", "网络", "Red", "Netzwerk", "Réseau", "Сеть"),
    ("Platform", "پلتفرم", "平台", "Plataforma", "Plattform", "Plateforme", "Платформа"),
    ("Settings", "تنظیمات", "设置", "Ajustes", "Einstellungen", "Paramètres", "Настройки"),
    ("Close", "بستن", "关闭", "Cerrar", "Schließen", "Fermer", "Закрыть"),
    ("Save", "ذخیره", "保存", "Guardar", "Speichern", "Enregistrer", "Сохранить"),
    ("Add", "افزودن", "添加", "Añadir", "Hinzufügen", "Ajouter", "Добавить"),
    ("Add reference", "افزودن رفرنس", "添加参考", "Añadir referencia", "Referenz hinzufügen", "Ajouter une référence", "Добавить ссылку"),
    ("Edit reference", "ویرایش رفرنس", "编辑参考", "Editar referencia", "Referenz bearbeiten", "Modifier la référence", "Изменить ссылку"),
    ("Remove reference", "حذف رفرنس", "移除参考", "Eliminar referencia", "Referenz entfernen", "Supprimer la référence", "Удалить ссылку"),
    ("Short reference label (optional)…", "برچسب کوتاه رفرنس (اختیاری)…", "简短参考标签（可选）…", "Etiqueta de referencia corta (opcional)…", "Kurze Referenzbezeichnung (optional)…", "Libellé de référence court (facultatif)…", "Короткая метка ссылки (необязательно)…"),
    ("Maximum 10 attachments allowed per message", "حداکثر ۱۰ فایل پیوست در هر پیام مجاز است", "每条消息最多允许10个附件", "Se permiten máximo 10 adjuntos por mensaje", "Maximal 10 Anhänge pro Nachricht erlaubt", "Maximum 10 pièces jointes par message", "Максимум 10 вложений в одном сообщении"),
    ("Limit reached", "محدودیت درخواست پروایدر", "已达到速率限制", "Límite alcanzado", "Limit erreicht", "Limite atteinte", "Лимит достигнут"),
    ("Ignore", "نادیده‌گرفتن", "忽略", "Ignorar", "Ignorieren", "Ignorer", "Игнорировать"),
    ("Switch Model", "تغییر مدل", "切换模型", "Cambiar modelo", "Modell wechseln", "Changer de modèle", "Сменить модель"),
    ("Retry", "تلاش مجدد", "重试", "Reintentar", "Erneut versuchen", "Réessayer", "Повторить"),
    ("Cancel", "انصراف", "取消", "Cancelar", "Abbrechen", "Annuler", "Отмена"),
    ("Sessions", "سشن‌ها", "会话", "Sesiones", "Sitzungen", "Sessions", "Сессии"),
    ("Project Management", "مدیریت پروژه", "项目管理", "Gestión de proyectos", "Projektverwaltung", "Gestion de projet", "Управление проектом"),
    ("Automations", "اتوماسیون‌ها", "自动化", "Automatizaciones", "Automatisierungen", "Automatisations", "Автоматизации"),
    ("Terminal", "ترمینال", "终端", "Terminal", "Terminal", "Terminal", "Терминал"),
    ("+ New", "+ جدید", "+ 新建", "+ Nuevo", "+ Neu", "+ Nouveau", "+ Новый"),
    ("Compose", "نوشتن", "编写", "Redactar", "Verfassen", "Rédiger", "Написать"),
    ("Browser", "مرورگر", "浏览器", "Navegador", "Browser", "Navigateur", "Браузер"),
    ("Working directory :", "پوشه کاری :", "工作目录：", "Directorio de trabajo:", "Arbeitsverzeichnis:", "Répertoire de travail :", "Рабочая папка:"),
    ("Active Project", "پروژه فعال", "当前项目", "Proyecto activo", "Aktives Projekt", "Projet actif", "Активный проект"),
    ("New Project", "پروژه جدید", "新建项目", "Nuevo proyecto", "Neues Projekt", "Nouveau projet", "Новый проект"),
    ("Create", "ایجاد", "创建", "Crear", "Erstellen", "Créer", "Создать"),
    ("Commands", "دستورات", "命令", "Comandos", "Befehle", "Commandes", "Команды"),
    ("navigate", "جابه‌جایی", "导航", "navegar", "navigieren", "naviguer", "навигация"),
    ("select", "انتخاب", "选择", "seleccionar", "auswählen", "sélectionner", "выбрать"),
    ("Unarchive", "بازگردانی از آرشیو", "取消归档", "Desarchivar", "Dearchivieren", "Désarchiver", "Разархивировать"),
    ("This session has not received any messages yet and is empty. You can send a question to start the conversation.", "این سشن هنوز پیامی دریافت نکرده و خالی است. می‌توانید سوالی بفرستید تا گفتگو شروع شود.", "此会话尚无消息。您可以发送问题开始对话。", "Esta sesión aún no tiene mensajes. Puedes enviar una pregunta para comenzar.", "Diese Sitzung hat noch keine Nachrichten. Sie können eine Frage senden, um zu beginnen.", "Cette session est vide pour l'instant. Envoyez une question pour démarrer.", "В этой сессии пока нет сообщений. Отправьте вопрос, чтобы начать диалог."),
    ("Proxy connection failed", "اتصال پروکسی ناموفق بود", "代理连接失败", "Error de conexión proxy", "Proxy-Verbindung fehlgeschlagen", "Échec de connexion au proxy", "Ошибка подключения к прокси"),
    ("Access level", "سطح دسترسی", "访问级别", "Nivel de acceso", "Zugriffsebene", "Niveau d'accès", "Уровень доступа"),
    ("Consent banner for new directories", "اعلان تایید برای پوشه‌های جدید", "新目录需弹窗确认", "Aviso de confirmación para nuevas carpetas", "Bestätigungsbanner für neue Ordner", "Bannière de confirmation pour nouveaux dossiers", "Запрос подтверждения для новых папок"),
    ("No restrictions, no consent", "بدون محدودیت و بدون تایید", "无限制、无需确认", "Sin restricciones ni confirmación", "Keine Einschränkungen, keine Bestätigung", "Sans restriction ni confirmation", "Без ограничений и подтверждений"),
    ("Only the agent's own directory", "فقط پوشه اختصاصی ایجنت", "仅限智能体自身目录", "Solo el directorio propio del agente", "Nur das eigene Verzeichnis des Agenten", "Uniquement le dossier de l'agent", "Только собственная папка агента"),
    ("Interactive In-App Browser", "مرورگر تعاملی داخلی", "应用内交互式浏览器", "Navegador interactivo integrado", "Interaktiver In-App-Browser", "Navigateur interactif intégré", "Встроенный интерактивный браузер"),
    ("Open a site using the URL bar or ask the AI agent to browse and perform actions.", "آدرس سایت را در نوار بالا وارد کنید یا از ایجنت بخواهید صفحه را باز کند و عملیات انجام دهد.", "使用地址栏打开网站，或让 AI 智能体浏览并执行操作。", "Abre un sitio con la barra de URL o pide al agente que navegue y actúe.", "Öffnen Sie eine Website über die URL-Leiste oder lassen Sie den KI-Agenten navigieren.", "Ouvrez un site via la barre d'URL ou demandez à l'agent IA de naviguer.", "Откройте сайт через адресную строку или попросите ИИ-агента выполнить действия."),
    ("Elements", "المان‌ها", "元素", "Elementos", "Elemente", "Éléments", "Элементы"),
    ("No interactive elements detected yet", "هنوز المان تعاملی شناسایی نشده است", "暂未检测到交互元素", "Aún no se detectan elementos interactivos", "Noch keine interaktiven Elemente erkannt", "Aucun élément interactif détecté", "Интерактивные элементы пока не обнаружены"),
    ("No network logs recorded", "لاگ شبکه‌ای ثبت نشده است", "暂无网络日志", "Sin registros de red", "Keine Netzwerkprotokolle vorhanden", "Aucun journal réseau enregistré", "Сетевые журналы не записаны"),
    ("App Language", "زبان برنامه", "应用语言", "Idioma", "App-Sprache", "Langue", "Язык приложения"),
    ("Projects Directory", "پوشه پروژه‌ها", "项目目录", "Directorio de proyectos", "Projektverzeichnis", "Dossier des projets", "Папка проектов"),
    ("Open Directory", "باز کردن پوشه", "打开目录", "Abrir carpeta", "Ordner öffnen", "Ouvrir le dossier", "Открыть папку"),
    ("Change Directory", "تغییر پوشه", "更改目录", "Cambiar carpeta", "Ordner ändern", "Changer le dossier", "Изменить папку"),
    ("Root workspace where projects and files are stored.", "مسیر ریشه‌ای که پروژه‌ها و فایل‌ها در آن ذخیره می‌شوند.", "存储项目和文件的根目录。", "Espacio raíz donde se guardan proyectos y archivos.", "Stammverzeichnis für Projekte und Dateien.", "Espace racine où sont stockés vos projets et fichiers.", "Корневая папка для хранения проектов и файлов."),
    ("Prevent Sleep", "جلوگیری از خواب سیستم", "防止休眠", "Evitar suspensión", "Ruhezustand verhindern", "Empêcher la veille", "Запретить сон"),
    ("Keep display awake while app is running.", "هنگام اجرای برنامه، صفحه نمایش را روشن نگه می‌دارد.", "应用运行时保持屏幕常亮。", "Mantener la pantalla activa mientras la app esté abierta.", "Bildschirm während der Ausführung wach halten.", "Garder l'écran allumé pendant l'exécution.", "Не выключать экран во время работы приложения."),
    ("Keep in Tray", "نگهداری در سینی سیستم", "最小化到托盘", "Mantener en bandeja", "Im Infobereich halten", "Garder dans la barre", "Сворачивать в трей"),
    ("Closing window minimizes app to system tray instead of exiting.", "با بستن پنجره، برنامه به جای خروج به سینی سیستم منتقل می‌شود.", "关闭窗口时最小化到系统托盘而不退出。", "Cerrar la ventana minimiza la app a la bandeja del sistema.", "Schließen minimiert die App in den Infobereich.", "Fermer la fenêtre réduit l'application dans la zone de notification.", "Закрытие окна сворачивает приложение в трей."),
    ("Enabled", "فعال", "已启用", "Activado", "Aktiviert", "Activé", "Включено"),
    ("Disabled", "غیرفعال", "已禁用", "Desactivado", "Deaktiviert", "Désactivé", "Отключено"),
    ("Available on desktop only.", "فقط در نسخه دسکتاپ در دسترس است.", "仅桌面版可用。", "Disponible solo en escritorio.", "Nur in der Desktop-App verfügbar.", "Disponible uniquement sur ordinateur.", "Доступно только на ПК."),
    ("Agent & Execution", "ایجنت و اجرا", "智能体与执行", "Agente y ejecución", "Agent & Ausführung", "Agent et exécution", "Агент и выполнение"),
    ("Agent &amp; Execution", "ایجنت و اجرا", "智能体与执行", "Agente y ejecución", "Agent & Ausführung", "Agent et exécution", "Агент и выполнение"),
    ("Sub-Agents (Parallel &amp; Isolated)", "ساب‌ایجنت‌ها (موازی و ایزوله)", "子智能体（并行与隔离）", "Subagentes (paralelos y aislados)", "Sub-Agenten (parallel & isoliert)", "Sous-agents (parallèles et isolés)", "Субагенты (параллельно и изолированно)"),
    ("Allow the main agent to spawn isolated read/write Sub-Agents (using Git worktrees when available) for parallel tasks. Disabled by default to save tokens.", "به ایجنت اصلی اجازه می‌دهد برای کارهای موازی، ساب‌ایجنت‌های ایزوله خواندن/نوشتن (با Git worktree در صورت وجود) بسازد. برای صرفه‌جویی در توکن به صورت پیش‌فرض غیرفعال است.", "允许主智能体为并行任务创建隔离的读写子智能体（可用时使用 Git worktree）。默认禁用以节省 Token。", "Permite al agente principal crear subagentes aislados de lectura/escritura (con Git worktrees) para tareas paralelas. Desactivado por defecto para ahorrar tokens.", "Erlaubt dem Hauptagenten, isolierte Lese-/Schreib-Sub-Agenten (mit Git-Worktrees) für parallele Aufgaben zu starten. Standardmäßig deaktiviert, um Token zu sparen.", "Autorise l'agent principal à lancer des sous-agents isolés lecture/écriture (via Git worktree) en parallèle. Désactivé par défaut pour économiser des jetons.", "Позволяет главному агенту запускать изолированных субагентов чтения/записи (с Git worktree) для параллельных задач. По умолчанию отключено для экономии токенов."),
    ("Confidence Gate", "آستانه اطمینان", "置信度阈值", "Umbral de confianza", "Vertrauensschwelle", "Seuil de confiance", "Порог уверенности"),
    ("When confidence is below this threshold, the agent confirms intent before acting.", "زمانی که اطمینان کمتر از این مقدار باشد، ایجنت قبل از اقدام از شما تایید می‌گیرد.", "当置信度低于此阈值时，智能体在执行前会先确认意图。", "Cuando la confianza está por debajo de este umbral, el agente confirma antes de actuar.", "Liegt das Vertrauen unter diesem Wert, fragt der Agent vor der Ausführung nach.", "Sous ce seuil, l'agent demande confirmation avant d'agir.", "Если уверенность ниже этого порога, агент запрашивает подтверждение перед действием."),
    ("Agent Tool Retries", "تلاش مجدد ابزار ایجنت", "工具重试次数", "Reintentos de herramientas", "Tool-Wiederholungen", "Nouveaux essais outil", "Повторы инструментов"),
    ("Self-check attempts when a tool execution fails.", "تعداد تلاش‌های خودکار در صورت خطا در اجرای ابزار.", "工具执行失败时的自动重试次数。", "Intentos de autocomprobación si falla una herramienta.", "Automatische Wiederholungen bei einem Tool-Fehler.", "Tentatives automatiques en cas d'échec d'un outil.", "Повторные попытки при сбое выполнения инструмента."),
    ("Advisor Uses per Turn", "دفعات مشورت Advisor", "每轮 Advisor 调用次数", "Usos de Advisor por turno", "Advisor-Aufrufe pro Zug", "Utilisations d'Advisor par tour", "Обращений к Advisor за ход"),
    ("How many times the Advisor can be used per turn (1–10).", "تعداد دفعات مجاز استفاده از مدل Advisor در هر نوبت (۱ تا ۱۰).", "每轮可使用 Advisor 模型的次数（1–10）。", "Cuántas veces se puede usar Advisor por turno (1–10).", "Wie oft Advisor pro Zug genutzt werden kann (1–10).", "Nombre d'utilisations d'Advisor par tour (1–10).", "Сколько раз можно использовать Advisor за ход (1–10)."),
    ("uses", "دفعه", "次", "veces", "Mal", "fois", "раз"),
    ("LLM Verification Skip (Preview)", "رد کردن تایید LLM (پیش‌نمایش)", "跳过 LLM 验证（预览）", "Omitir verificación LLM (vista previa)", "LLM-Prüfung überspringen (Vorschau)", "Ignorer vérif. LLM (aperçu)", "Пропуск проверки LLM"),
    ("While a planned command is previewed, skip waiting for verification and run immediately.", "هنگام پیش‌نمایش دستور برنامه‌ریزی‌شده، بدون انتظار برای تایید بلافاصله اجرا می‌شود.", "预览计划命令时跳过等待验证并立即运行。", "Al previsualizar un comando planificado, omite la espera y ejecútalo de inmediato.", "Überspringt bei geplanten Befehlen die Wartezeit und führt sie sofort aus.", "Lors de l'aperçu d'une commande planifiée, exécute immédiatement sans attendre.", "При предпросмотре команды пропускать ожидание проверки и запускать сразу."),
    ("Auto-Apply File Edits", "اعمال خودکار ویرایش فایل‌ها", "自动应用文件修改", "Aplicar cambios automáticamente", "Dateiänderungen automatisch anwenden", "Appliquer les modifications auto", "Автоприменение правок"),
    ("Automatically write file edits to disk instead of holding them for manual approval.", "تغییرات فایل‌ها را بدون نیاز به تایید دستی، به طور خودکار روی دیسک ذخیره می‌کند.", "自动将文件修改写入磁盘，无需手动批准。", "Guarda automáticamente los cambios en disco en lugar de esperar aprobación manual.", "Schreibt Dateiänderungen automatisch auf die Festplatte ohne manuelle Freigabe.", "Écrit automatiquement les modifications sur le disque sans validation manuelle.", "Автоматически записывать изменения файлов на диск без ручного подтверждения."),
    ("Model Server Resiliency & Fallback", "پایداری سرور مدل و جایگزینی", "模型服务稳定性与备用", "Resiliencia y respaldo del servidor", "Server-Ausfallsicherheit & Fallback", "Résilience serveur & secours", "Отказоустойчивость и резерв"),
    ("Model Server Resiliency &amp; Fallback", "پایداری سرور مدل و جایگزینی", "模型服务稳定性与备用", "Resiliencia y respaldo del servidor", "Server-Ausfallsicherheit & Fallback", "Résilience serveur & secours", "Отказоустойчивость и резерв"),
    ("Handles rate limits (HTTP 429) and server errors across models. Local network drops pause without burning retries.", "محدودیت نرخ (HTTP 429) و خطاهای سرور را مدیریت می‌کند. قطعی اینترنت محلی بدون مصرف تلاش مجدد متوقف می‌شود.", "处理速率限制（HTTP 429）和服务器错误。本地断网会暂停而不会消耗重试次数。", "Gestiona límites de tasa (HTTP 429) y errores del servidor. Las caídas locales pausan sin gastar reintentos.", "Verarbeitet Ratenlimits (HTTP 429) und Serverfehler. Lokale Netzabbrüche pausieren ohne Wiederholungsverbrauch.", "Gère les limites de débit (HTTP 429) et erreurs serveur. Les coupures locales mettent en pause sans consommer d'essais.", "Обрабатывает лимиты (HTTP 429) и ошибки сервера. Локальные обрывы сети ставятся на паузу без расхода попыток."),
    ("Multi-Provider Fallback", "جایگزینی چند ارائه‌دهنده", "多提供商备用", "Respaldo multiproveedor", "Multi-Anbieter-Fallback", "Secours multi-fournisseurs", "Резерв провайдеров"),
    ("Automatically try alternative configured providers if the primary fails (off by default to prevent extra token spend).", "در صورت خطای ارائه‌دهنده اصلی، به طور خودکار سایر ارائه‌دهندگان تنظیم‌شده را امتحان می‌کند (پیش‌فرض خاموش).", "主提供商失败时自动尝试其他已配置提供商（默认关闭以防额外消耗 Token）。", "Prueba automáticamente otros proveedores si el principal falla (desactivado por defecto).", "Testet bei Ausfall automatisch alternative Anbieter (standardmäßig aus, um Token zu sparen).", "Essaie automatiquement d'autres fournisseurs en cas d'échec (désactivé par défaut).", "Автоматически пробует другие провайдеры при сбое основного (по умолчанию выключено)."),
    ("Server Error Retries", "تلاش مجدد خطای سرور", "服务器错误重试次数", "Reintentos ante error", "Serverfehler-Wiederholungen", "Essais après erreur serveur", "Повторы при ошибке сервера"),
    ("Maximum retry attempts when a model provider returns HTTP 429 or 5xx errors.", "حداکثر تلاش مجدد هنگام دریافت خطاهای HTTP 429 یا 5xx از سرور مدل.", "模型提供商返回 HTTP 429 或 5xx 错误时的最大重试次数。", "Máximo de reintentos cuando un proveedor devuelve HTTP 429 o 5xx.", "Maximale Wiederholungen bei HTTP-429- oder 5xx-Fehlern des Anbieters.", "Nombre max d'essais lorsqu'un fournisseur renvoie HTTP 429 ou 5xx.", "Максимум повторов при ошибках HTTP 429 или 5xx от провайдера."),
    ("Retry Delay Interval", "فاصله زمانی تلاش مجدد", "重试间隔", "Intervalo de reintento", "Wartezeit", "Délai de réessai", "Интервал повтора"),
    ("Wait interval before retrying after a temporary provider error.", "مدت زمان انتظار پیش از تلاش مجدد پس از خطای موقت سرور.", "临时错误后重试前的等待时间。", "Tiempo de espera antes de reintentar tras un error temporal.", "Wartezeit vor einem erneuten Versuch nach temporärem Fehler.", "Temps d'attente avant de réessayer après une erreur temporaire.", "Пауза перед повтором после временной ошибки провайдера."),
    ("Interface", "رابط کاربری", "界面", "Interfaz", "Oberfläche", "Interface", "Интерфейс"),
    ("Chat Minimap", "مینی‌مپ چت", "聊天缩略图", "Minimapa del chat", "Chat-Minimap", "Minicarte du chat", "Миникарта чата"),
    ("Number of user message lines displayed on the left chat navigation rail.", "تعداد خطوط پیام کاربر که در نوار ناوبری سمت چپ چت نمایش داده می‌شود.", "左侧聊天导航栏中显示的用户消息行数。", "Número de líneas del usuario mostradas en la barra lateral izquierda.", "Anzahl der Benutzerzeilen in der linken Chat-Navigationsleiste.", "Nombre de lignes affichées dans la barre de navigation gauche.", "Количество строк сообщений в левой панели навигации."),
    ("retry", "تلاش", "次", "reint.", "Vers.", "essai", "повтор"),
    ("second", "ثانیه", "秒", "seg", "Sek.", "sec", "сек"),
    ("max", "حداکثر", "次", "máx", "max", "max", "макс"),
    ("Color Theme", "تم رنگی", "颜色主题", "Tema de color", "Farbthema", "Thème", "Цветовая тема"),
    ("Choose between dark, light, or auto-detect from your system desktop.", "انتخاب بین حالت تیره، روشن یا تشخیص خودکار از سیستم عامل.", "选择深色、浅色或自动跟随系统。", "Elige entre oscuro, claro o detección automática del sistema.", "Wählen Sie zwischen Dunkel, Hell oder Systemstandard.", "Choisissez entre sombre, clair ou automatique selon le système.", "Выберите тёмную, светлую или системную тему."),
    ("Dark", "تیره", "深色", "Oscuro", "Dunkel", "Sombre", "Тёмная"),
    ("Light", "روشن", "浅色", "Claro", "Hell", "Clair", "Светлая"),
    ("System", "سیستم", "跟随系统", "Sistema", "System", "Système", "Системная"),
    ("Accent color", "رنگ تاکیدی", "强调色", "Color de acento", "Akzentfarbe", "Couleur d'accent", "Акцентный цвет"),
    ("Choose the primary accent color for the interface.", "رنگ اصلی و تاکیدی رابط کاربری را انتخاب کنید.", "选择界面的主强调色。", "Elige el color de acento principal de la interfaz.", "Wählen Sie die primäre Akzentfarbe der Oberfläche.", "Choisissez la couleur d'accent principale de l'interface.", "Выберите основной акцентный цвет интерфейса."),
    ("Touch-style chat scrolling", "اسکرول لمسی در صفحه چت", "触控式聊天滚动", "Desplazamiento táctil", "Touch-Scrollen im Chat", "Défilement tactile du chat", "Сенсорная прокрутка чата"),
    ("Grab & drag the empty areas of the chat page to pan the messages, like a phone.", "فضای خالی صفحه چت را بگیرید و بکشید تا پیام‌ها مانند گوشی جابه‌جا شوند.", "按住并拖动聊天空白区域即可像手机一样滚动消息。", "Arrastra las zonas vacías del chat para desplazar mensajes como en un móvil.", "Leere Chat-Bereiche greifen und ziehen, um wie am Smartphone zu scrollen.", "Saisissez et faites glisser les zones vides du chat pour faire défiler.", "Перетаскивайте пустую область чата для прокрутки, как на телефоне."),
    ("OS Desktop Notifications", "اعلان‌های دسکتاپ سیستم‌عامل", "系统桌面通知", "Notificaciones de escritorio", "Desktop-Benachrichtigungen", "Notifications bureau", "Уведомления ОС"),
    ("Receive standard OS desktop notifications when Decia finishes working while you are in another tab or application.", "هنگامی که در تب یا برنامه دیگری هستید، پس از اتمام کار Decia اعلان دسکتاپ دریافت کنید.", "当您在其他标签页或应用中时，Decia 完成任务后发送系统桌面通知。", "Recibe notificaciones de escritorio cuando Decia termine mientras estás en otra ventana.", "Erhalten Sie Desktop-Benachrichtigungen, wenn Decia im Hintergrund fertig ist.", "Recevez des notifications bureau lorsque Decia termine en arrière-plan.", "Получайте уведомления ОС, когда Decia завершит работу в фоне."),
    ("Test", "تست", "测试", "Probar", "Testen", "Tester", "Тест"),
    ("Notification Sound", "صدای اعلان", "通知提示音", "Sonido de notificación", "Benachrichtigungston", "Son de notification", "Звук уведомления"),
    ("Play an audio chime alert when the agent finishes working (default: off).", "پخش زنگ هشدار صوتی هنگام اتمام کار ایجنت (پیش‌فرض: خاموش).", "智能体完成工作时播放提示音（默认关闭）。", "Reproduce un sonido de aviso cuando el agente termina (desactivado por defecto).", "Spielt einen Signalton ab, wenn der Agent fertig ist (Standard: aus).", "Joue un son d'alerte lorsque l'agent a terminé (désactivé par défaut).", "Воспроизводить звуковой сигнал по завершении работы агента (по умолч. выкл.)."),
    ("Alert Volume", "بلندی صدای هشدار", "提示音量", "Volumen de alerta", "Signallautstärke", "Volume d'alerte", "Громкость сигнала"),
    ("Play Sound", "پخش صدا", "播放提示音", "Reproducir sonido", "Ton abspielen", "Lire le son", "Проверить звук"),
    ("Adjust the notification sound volume percentage.", "درصد بلندی صدای اعلان را تنظیم کنید.", "调整通知提示音的音量百分比。", "Ajusta el porcentaje de volumen del sonido de notificación.", "Passen Sie die Lautstärke des Benachrichtigungstons in Prozent an.", "Réglez le volume sonore des notifications en pourcentage.", "Настройте громкость звука уведомлений в процентах."),
    ("Desktop Toast Banner Troubleshooting", "عیب‌یابی بنر اعلان دسکتاپ", "桌面横幅通知排查", "Solución de banners de notificación", "Fehlerbehebung für Desktop-Banner", "Dépannage des bannières bureau", "Устранение неполадок баннеров"),
    ("If notifications go directly into the Windows Notification Center without showing an on-screen toast popup: In Windows Settings > System > Notifications > click your browser name > ensure \"Show notification banners\" is turned ON, and make sure Windows \"Focus Assist / Do Not Disturb\" is turned OFF.", "اگر اعلان‌ها بدون نمایش بنر مستقیم به مرکز اعلان ویندوز می‌روند: در تنظیمات ویندوز > System > Notifications > نام مرورگر خود را بزنید و مطمئن شوید گزینه \"Show notification banners\" روشن و حالت Do Not Disturb خاموش است.", "如果通知直接进入 Windows 通知中心而未弹出横幅：请在 Windows 设置 > 系统 > 通知 > 点击您的浏览器 > 确保开启“显示通知横幅”，并关闭“专注助手/勿扰模式”。", "Si las notificaciones van directo al Centro de actividades sin mostrar banner: en Configuración de Windows > Sistema > Notificaciones > elige tu navegador y activa \"Mostrar banners de notificación\", y desactiva \"No molestar\".", "Falls Benachrichtigungen ohne Banner direkt im Info-Center landen: Windows-Einstellungen > System > Benachrichtigungen > Browser auswählen > \"Benachrichtigungsbanner anzeigen\" aktivieren und \"Nicht stören\" ausschalten.", "Si les notifications vont directement dans le centre Windows sans bannière : Paramètres Windows > Système > Notifications > votre navigateur > activez « Afficher les bannières » et désactivez « Ne pas déranger ».", "Если уведомления сразу уходят в Центр уведомлений без всплывающего окна: Параметры Windows > Система > Уведомления > выберите браузер > включите «Показывать баннеры уведомлений» и отключите «Не беспокоить»."),
    ("Test Connection", "تست اتصال", "测试连接", "Probar conexión", "Verbindung testen", "Tester la connexion", "Проверить связь"),
    ("Status:", "وضعیت:", "状态：", "Estado:", "Status:", "Statut :", "Статус:"),
    ("Unknown", "نامشخص", "未知", "Desconocido", "Unbekannt", "Inconnu", "Неизвестно"),
    ("Add provider", "افزودن ارائه‌دهنده", "添加提供商", "Añadir proveedor", "Anbieter hinzufügen", "Ajouter un fournisseur", "Добавить провайдера"),
    ("API key", "کلید API", "API 密钥", "Clave API", "API-Schlüssel", "Clé API", "API-ключ"),
    ("Typed as a password (always hidden). Stored locally encrypted at rest — never shown again and never sent to third parties beyond the provider itself. Setting a new key replaces the old one.", "به صورت رمز عبور وارد می‌شود (همیشه مخفی). به صورت رمزنگاری‌شده روی سیستم ذخیره می‌شود و هرگز به شخص ثالث ارسال نمی‌گردد. وارد کردن کلید جدید جایگزین کلید قبلی می‌شود.", "以密码形式输入（始终隐藏）。仅在本地加密存储，绝不再次显示或发送给第三方。设置新密钥将替换旧密钥。", "Se escribe como contraseña (siempre oculta). Se cifra localmente y nunca se envía a terceros. Una clave nueva reemplaza a la anterior.", "Als Passwort eingegeben (immer verborgen). Lokal verschlüsselt gespeichert und niemals an Dritte gesendet. Ein neuer Schlüssel ersetzt den alten.", "Saisie masquée. Chiffrée localement et jamais transmise à des tiers. Une nouvelle clé remplace l'ancienne.", "Вводится как пароль (всегда скрыт). Хранится локально в зашифрованном виде и не передаётся третьим лицам. Новый ключ заменяет старый."),
    ("Set key", "ثبت کلید", "设置密钥", "Guardar clave", "Schlüssel setzen", "Définir la clé", "Задать ключ"),
    ("Features & Capabilities", "قابلیت‌ها و امکانات", "功能与能力", "Funciones y capacidades", "Funktionen & Fähigkeiten", "Fonctionnalités et capacités", "Функции и возможности"),
    ("Configure modular agent capabilities, developer tools, and intelligent runtime features.", "قابلیت‌های ماژولار ایجنت، ابزارهای توسعه و امکانات هوشمند زمان اجرا را پیکربندی کنید.", "配置模块化智能体能力、开发工具和智能运行时功能。", "Configura las capacidades modulares del agente, herramientas y funciones inteligentes.", "Konfigurieren Sie modulare Agentenfähigkeiten, Entwicklertools und Laufzeitfunktionen.", "Configurez les capacités modulaires de l'agent, les outils et les fonctions intelligentes.", "Настройте модульные возможности агента, инструменты разработки и функции среды выполнения."),
    ("Web Search (DuckDuckGo)", "جستجوی وب (DuckDuckGo)", "网页搜索 (DuckDuckGo)", "Búsqueda web (DuckDuckGo)", "Websuche (DuckDuckGo)", "Recherche Web (DuckDuckGo)", "Веб-поиск (DuckDuckGo)"),
    ("Enable real-time online web searches via DuckDuckGo for documentation, package research, and error solutions.", "جستجوی آنلاین بلادرنگ در وب از طریق DuckDuckGo برای مستندات، پکیج‌ها و راه‌حل خطاها.", "启用通过 DuckDuckGo 进行实时在线搜索，用于查询文档、软件包和错误解决方案。", "Activa búsquedas web en tiempo real con DuckDuckGo para documentación, paquetes y errores.", "Aktiviert Echtzeit-Websuche über DuckDuckGo für Dokumentation, Pakete und Fehlerlösungen.", "Active la recherche Web en temps réel via DuckDuckGo pour la documentation et les erreurs.", "Включает онлайн-поиск через DuckDuckGo для документации, пакетов и решений ошибок."),
    ("Web Fetch (Page Reader)", "دریافت و خواندن صفحات وب", "网页抓取（页面阅读）", "Lectura de páginas web", "Web-Abruf (Seitenleser)", "Lecture de pages Web", "Чтение веб-страниц"),
    ("Allow the agent to fetch and inspect the full text content of specific webpages and URLs found during search.", "به ایجنت اجازه می‌دهد متن کامل صفحات وب و آدرس‌های یافت‌شده در جستجو را بخواند و بررسی کند.", "允许智能体抓取并检查搜索到的特定网页和 URL 的完整文本内容。", "Permite al agente obtener e inspeccionar el texto completo de páginas web y URLs.", "Erlaubt dem Agenten, den vollständigen Textinhalt gefundener Webseiten abzurufen.", "Autorise l'agent à récupérer et lire le texte complet de pages Web et d'URL.", "Позволяет агенту загружать и изучать полный текст найденных веб-страниц."),
    ("Browser Automation", "اتوماسیون مرورگر", "浏览器自动化", "Automatización del navegador", "Browser-Automatisierung", "Automatisation du navigateur", "Автоматизация браузера"),
    ("Enables the in-app interactive Browser tab and tools. Allows the agent to open sites, click, type, scroll, and bypass bot detection with ultra-low token consumption.", "تب مرورگر تعاملی داخلی و ابزارهای آن را فعال می‌کند؛ ایجنت می‌تواند سایت باز کند، کلیک کند، تایپ و اسکرول کند.", "启用应用内交互式浏览器标签页和工具，允许智能体打开网站、点击、输入、滚动并极低 Token 消耗。", "Activa la pestaña y herramientas del navegador integrado para abrir sitios, hacer clic, escribir y desplazarse.", "Aktiviert den integrierten Browser-Tab, damit der Agent Seiten öffnen, klicken, tippen und scrollen kann.", "Active l'onglet Navigateur intégré permettant d'ouvrir des sites, cliquer, saisir et défiler.", "Включает вкладку встроенного браузера и инструменты: открытие сайтов, клики, ввод и прокрутка."),
    ("Code Indexing (BM25)", "ایندکس‌گذاری کد (BM25)", "代码索引 (BM25)", "Indexación de código (BM25)", "Code-Indexierung (BM25)", "Indexation du code (BM25)", "Индексация кода (BM25)"),
    ("Instant 0-token BM25 indexing over project symbols, functions, types, and docstrings for pinpoint code discovery.", "ایندکس‌گذاری فوری با الگوریتم BM25 و مصرف ۰ توکن روی توابع، کلاس‌ها و تایپ‌های پروژه برای یافتن دقیق کد.", "基于 BM25 的即时 0-Token 索引，覆盖项目符号、函数、类型与文档字符串。", "Indexación BM25 instantánea con 0 tokens sobre símbolos, funciones y tipos del proyecto.", "Sofortige 0-Token-BM25-Indexierung über Symbole, Funktionen und Typen für präzise Codesuche.", "Indexation BM25 instantanée à 0 jeton sur les symboles, fonctions et types du projet.", "Мгновенная индексация BM25 без затрат токенов по символам, функциям и типам проекта."),
    ("Structural Symbol Search", "جستجوی ساختاری نمادها", "结构化符号搜索", "Búsqueda estructural de símbolos", "Strukturelle Symbolsuche", "Recherche structurelle de symboles", "Структурный поиск символов"),
    ("Scans functions, structs, classes, and definitions across project files with 0 token cost alongside BM25.", "اسکن توابع، ساختارها، کلاس‌ها و تعاریف در فایل‌های پروژه با هزینه ۰ توکن در کنار BM25.", "与 BM25 协同扫描项目文件中的函数、结构体、类和定义，0 Token 消耗。", "Escanea funciones, estructuras y clases en el proyecto sin costo de tokens junto con BM25.", "Scannt Funktionen, Structs und Klassen projektweit ohne Token-Kosten zusammen mit BM25.", "Analyse les fonctions, structures et classes du projet à coût nul avec BM25.", "Сканирует функции, структуры и классы по всему проекту с нулевым расходом токенов."),
    ("Semantic Search", "جستجوی معنایی", "语义搜索", "Búsqueda semántica", "Semantische Suche", "Recherche sémantique", "Семантический поиск"),
    ("QMD-style local vector embeddings fused with BM25 for conceptual code search.", "بردارهای معنایی محلی به سبک QMD ترکیب‌شده با BM25 برای جستجوی مفهومی کد.", "类 QMD 本地向量嵌入与 BM25 融合，实现概念级代码搜索。", "Embeddings vectoriales locales combinados con BM25 para búsqueda conceptual de código.", "Lokale Vektor-Embeddings kombiniert mit BM25 für konzeptionelle Codesuche.", "Embeddings vectoriels locaux fusionnés avec BM25 pour une recherche conceptuelle.", "Локальные векторные эмбеддинги в сочетании с BM25 для концептуального поиска кода."),
    ("Agentic Auto-Healing", "خودترمیمی هوشمند ایجنت", "智能体自愈", "Autocuración agéntica", "Agentische Selbstheilung", "Auto-réparation agentique", "Автовосстановление агента"),
    ("Automatically runs compiler & test checks (cargo, npm, pytest) after code edits, iteratively fixing errors until clean.", "پس از ویرایش کد به طور خودکار کامپایلر و تست‌ها (cargo, npm, pytest) را اجرا کرده و خطاها را رفع می‌کند.", "代码修改后自动运行编译与测试检查（cargo、npm、pytest），迭代修复直至通过。", "Ejecuta compilador y pruebas tras editar código y corrige errores iterativamente.", "Führt nach Code-Änderungen automatisch Compiler- und Testprüfungen aus und behebt Fehler.", "Exécute automatiquement compilation et tests après édition et corrige les erreurs.", "Автоматически запускает компилятор и тесты после правок и исправляет ошибки."),
    ("Model Context Protocol (MCP)", "پروتکل زمینه مدل (MCP)", "模型上下文协议 (MCP)", "Protocolo de Contexto de Modelo (MCP)", "Model Context Protocol (MCP)", "Model Context Protocol (MCP)", "Протокол контекста модели (MCP)"),
    ("Connect external MCP tool servers. Supports stdio (local commands with custom arguments) and HTTP/SSE endpoints.", "اتصال به سرورهای ابزار خارجی MCP. پشتیبانی از stdio و آدرس‌های HTTP/SSE.", "连接外部 MCP 工具服务器，支持 stdio 和 HTTP/SSE 端点。", "Conecta servidores de herramientas MCP externos mediante stdio o HTTP/SSE.", "Externe MCP-Tool-Server verbinden (stdio und HTTP/SSE unterstützt).", "Connectez des serveurs MCP externes via stdio ou HTTP/SSE.", "Подключайте внешние серверы инструментов MCP (stdio и HTTP/SSE)."),
    ("Add MCP Server", "افزودن سرور MCP", "添加 MCP 服务器", "Añadir servidor MCP", "MCP-Server hinzufügen", "Ajouter un serveur MCP", "Добавить MCP-сервер"),
    ("Edit MCP Server", "ویرایش سرور MCP", "编辑 MCP 服务器", "Editar servidor MCP", "MCP-Server bearbeiten", "Modifier le serveur MCP", "Редактировать MCP-сервер"),
    ("MCP Name", "نام سرور MCP", "MCP 名称", "Nombre MCP", "MCP-Name", "Nom MCP", "Имя MCP"),
    ("Transport", "نوع ترنسپورت", "传输方式", "Transporte", "Transport", "Transport", "Транспорт"),
    ("Command", "دستور اجرایی (Command)", "命令", "Comando", "Befehl", "Commande", "Команда"),
    ("Arguments (optional)", "آرگومان‌ها (اختیاری)", "参数（可选）", "Argumentos (opcional)", "Argumente (optional)", "Arguments (optionnel)", "Аргументы (необязательно)"),
    ("Server URL", "آدرس URL سرور", "服务器 URL", "URL del servidor", "Server-URL", "URL du serveur", "URL сервера"),
    ("Save MCP Server", "ذخیره سرور MCP", "保存 MCP 服务器", "Guardar servidor MCP", "MCP-Server speichern", "Enregistrer le serveur MCP", "Сохранить MCP-сервер"),
    ("MCP name is required", "نام سرور MCP الزامی است", "MCP 名称不能为空", "El nombre MCP es obligatorio", "MCP-Name ist erforderlich", "Le nom MCP est requis", "Укажите имя MCP"),
    ("Command is required for stdio", "برای حالت stdio وارد کردن دستور اجرایی الزامی است", "stdio 模式必须填写命令", "El comando es obligatorio para stdio", "Für stdio ist ein Befehl erforderlich", "La commande est requise pour stdio", "Для stdio требуется команда"),
    ("Server URL is required for HTTP/SSE", "برای حالت HTTP/SSE وارد کردن آدرس URL سرور الزامی است", "HTTP/SSE 模式必须填写服务器 URL", "La URL del servidor es obligatoria para HTTP/SSE", "Für HTTP/SSE ist eine Server-URL erforderlich", "L'URL du serveur est requise pour HTTP/SSE", "Для HTTP/SSE требуется URL сервера"),
    ("MCP server saved", "سرور MCP ذخیره شد", "MCP 服务器已保存", "Servidor MCP guardado", "MCP-Server gespeichert", "Serveur MCP enregistré", "MCP-сервер сохранён"),
    ("Checking for updates...", "در حال بررسی بروزرسانی...", "正在检查更新...", "Buscando actualizaciones...", "Suche nach Updates...", "Recherche de mises à jour...", "Проверка обновлений..."),
    ("Decia is up to date", "برنامه در حال حاضر به‌روز است", "Decia 已是最新版本", "Decia está actualizado", "Decia ist auf dem neuesten Stand", "Decia est à jour", "Decia уже обновлена"),
    ("New version available", "نسخه جدید آماده است", "有新版本可用", "Nueva versión disponible", "Neue Version verfügbar", "Nouvelle version disponible", "Доступна новая версия"),
    ("Check failed. Please try again later.", "بررسی با خطا مواجه شد. لطفاً کمی بعد مجدد تلاش کنید.", "检查失败，请稍后重试。", "La comprobación falló. Inténtalo más tarde.", "Prüfung fehlgeschlagen. Bitte später erneut versuchen.", "Échec de la vérification. Veuillez réessayer plus tard.", "Ошибка проверки. Попробуйте позже."),
    ("Download", "دانلود", "下载", "Descargar", "Herunterladen", "Télécharger", "Скачать"),
    ("Downloading update", "در حال دانلود آپدیت", "正在下载更新", "Descargando actualización", "Update wird heruntergeladen", "Téléchargement de la mise à jour", "Загрузка обновления"),
    ("Update paused", "دانلود آپدیت متوقف شد", "更新已暂停", "Actualización en pausa", "Update pausiert", "Mise à jour en pause", "Обновление приостановлено"),
    ("Update downloaded. Restart to install.", "دانلود آپدیت تمام شد؛ برای نصب ریستارت کنید.", "更新已下载完成，请重启以安装。", "Actualización descargada. Reinicia para instalar.", "Update heruntergeladen. Zum Installieren neu starten.", "Mise à jour téléchargée. Redémarrez pour installer.", "Обновление загружено. Перезапустите для установки."),
    ("Update installation was not completed. Restart to install.", "نصب آپدیت کامل نشد؛ برای نصب مجدد ریستارت کنید.", "更新安装未完成，请重启以重新安装。", "La instalación de la actualización no se completó. Reinicia para instalar.", "Update-Installation wurde nicht abgeschlossen. Zum Installieren neu starten.", "L'installation de la mise à jour n'est pas terminée. Redémarrez pour installer.", "Установка обновления не завершена. Перезапустите для установки."),
    ("Restart", "ریستارت", "重启", "Reiniciar", "Neu starten", "Redémarrer", "Перезапуск"),
    ("Updated to version", "به نسخه جدید آپدیت شد", "已更新至版本", "Actualizado a la versión", "Aktualisiert auf Version", "Mis à jour vers la version", "Обновлено до версии"),
    ("What's New in Decia", "تغییرات نسخه جدید Decia", "Decia 新版本更新内容", "Novedades en Decia", "Neuigkeiten in Decia", "Nouveautés de Decia", "Что нового в Decia"),
    ("Proxy Mode", "حالت پروکسی", "代理模式", "Modo proxy", "Proxy-Modus", "Mode proxy", "Режим прокси"),
    ("Route all agent internet traffic (LLM providers, decision engine, web search) through an internal proxy.", "عبور تمام ترافیک اینترنتی ایجنت (مدل‌های LLM، تصمیم‌گیر و جستجوی وب) از طریق پروکسی داخلی.", "将智能体的所有网络流量（LLM 提供商、决策引擎、网页搜索）通过内部代理路由。", "Enruta todo el tráfico del agente (LLM, decisión, búsqueda web) a través de un proxy interno.", "Leitet den gesamten Internetverkehr des Agenten über einen internen Proxy.", "Achemine tout le trafic de l'agent (LLM, décision, recherche Web) via un proxy interne.", "Направлять весь интернет-трафик агента (LLM, движок решений, веб-поиск) через прокси."),
    ("Connection Type", "نوع اتصال", "连接类型", "Tipo de conexión", "Verbindungstyp", "Type de connexion", "Тип подключения"),
    ("Proxy Host / IP", "آدرس یا IP پروکسی", "代理主机 / IP", "Host / IP del proxy", "Proxy-Host / IP", "Hôte / IP du proxy", "Хост / IP прокси"),
    ("Port", "پورت", "端口", "Puerto", "Port", "Port", "Порт"),
    ("Runtime Platform", "پلتفرم زمان اجرا", "运行平台", "Plataforma de ejecución", "Laufzeitplattform", "Plateforme d'exécution", "Среда выполнения"),
    ("Display information only — detected live from the running agent.", "فقط جهت نمایش اطلاعات — تشخیص خودکار از محیط در حال اجرای ایجنت.", "仅用于显示信息——由运行中的智能体实时检测。", "Solo informativo — detectado en vivo desde el agente.", "Nur zur Anzeige — live vom laufenden Agenten erkannt.", "Information uniquement — détecté en direct depuis l'agent.", "Только для информации — определяется автоматически в реальном времени."),
    ("Confirmation", "تاییدیه", "确认", "Confirmación", "Bestätigung", "Confirmation", "Подтверждение"),
    ("Revert file modifications", "بازگردانی تغییرات فایل", "撤销文件修改", "Revertir modificaciones", "Dateiänderungen zurücksetzen", "Annuler les modifications", "Отменить изменения файла"),
    ("Revert", "بازگردانی", "撤销", "Revertir", "Zurücksetzen", "Rétablir", "Откатить"),
    ("Modified (old)", "تغییر یافته (قدیم)", "已修改（旧）", "Modificado (antiguo)", "Geändert (alt)", "Modifié (ancien)", "Изменено (старое)"),
    ("Deleted", "حذف شده", "已删除", "Eliminado", "Gelöscht", "Supprimé", "Удалено"),
    ("Modified (new)", "تغییر یافته (جدید)", "已修改（新）", "Modificado (nuevo)", "Geändert (neu)", "Modifié (nouveau)", "Изменено (новое)"),
    ("Added", "افزوده شده", "已新增", "Añadido", "Hinzugefügt", "Ajouté", "Добавлено"),
    ("Apply", "اعمال", "应用", "Aplicar", "Anwenden", "Appliquer", "Применить"),
    ("Discard", "صرف‌نظر", "丢弃", "Descartar", "Verwerfen", "Ignorer", "Отклонить"),
    ("Active Processes", "فرآیندهای فعال", "活动进程", "Procesos activos", "Aktive Prozesse", "Processus actifs", "Активные процессы"),
    ("Previous Logs", "لاگ‌های قبلی", "历史日志", "Registros anteriores", "Vorherige Protokolle", "Journaux précédents", "Предыдущие журналы"),
    ("Clear All", "پاکسازی همه", "全部清除", "Limpiar todo", "Alle löschen", "Tout effacer", "Очистить всё"),
    ("Stop", "توقف", "停止", "Detener", "Stoppen", "Arrêter", "Стоп"),
    ("Copy", "کپی", "复制", "Copiar", "Kopieren", "Copier", "Копировать"),
    ("Clear", "پاک کردن", "清除", "Limpiar", "Leeren", "Effacer", "Очистить"),
    ("No terminal activity recorded yet.", "هنوز فعالیتی در ترمینال ثبت نشده است.", "暂无终端活动记录。", "Aún no hay actividad en la terminal.", "Noch keine Terminal-Aktivität aufgezeichnet.", "Aucune activité terminal enregistrée.", "Активность в терминале пока не зафиксирована."),
    ("New Automation", "اتوماسیون جدید", "新建自动化", "Nueva automatización", "Neue Automatisierung", "Nouvelle automatisation", "Новая автоматизация"),
    ("Create Automation", "ساخت اتوماسیون", "创建自动化", "Crear automatización", "Automatisierung erstellen", "Créer une automatisation", "Создать автоматизацию"),
    ("Name", "نام", "名称", "Nombre", "Name", "Nom", "Название"),
    ("Target Session", "سشن مقصد", "目标会话", "Sesión objetivo", "Zielsitzung", "Session cible", "Целевая сессия"),
    ("Interval", "بازه زمانی", "间隔", "Intervalo", "Intervall", "Intervalle", "Интервал"),
    ("Schedule", "زمان‌بندی", "计划", "Programación", "Zeitplan", "Planification", "Расписание"),
    ("Daily", "روزانه", "每日", "Diario", "Täglich", "Quotidien", "Ежедневно"),
    ("Daily at", "روزانه در ساعت", "每天于", "Diario a las", "Täglich um", "Chaque jour à", "Ежедневно в"),
    ("Time (24h)", "ساعت (۲۴ ساعته)", "时间（24小时）", "Hora (24h)", "Uhrzeit (24h)", "Heure (24h)", "Время (24ч)"),
    ("Max Runs", "حداکثر اجرا", "最大运行次数", "Ejecuciones máx.", "Max. Läufe", "Exécutions max.", "Макс. запусков"),
    ("Prompt (Optional)", "پرامپت (اختیاری)", "提示词（可选）", "Prompt (opcional)", "Prompt (optional)", "Prompt (optionnel)", "Промпт (необязательно)"),
    ("No automations configured yet.", "هنوز اتوماسیونی تنظیم نشده است.", "暂未配置任何自动化。", "Aún no hay automatizaciones configuradas.", "Noch keine Automatisierungen eingerichtet.", "Aucune automatisation configurée.", "Автоматизации пока не настроены."),
    ("Pending Suggestions", "پیشنهادهای در صف", "待审核建议", "Sugerencias pendientes", "Ausstehende Vorschläge", "Suggestions en attente", "Ожидающие предложения"),
    ("Rules proposed by the agent. Approve to commit them into project memory.", "قوانین پیشنهادی توسط ایجنت. برای ثبت در حافظه پروژه تأیید کنید.", "智能体提出的规则建议。批准后将写入项目记忆。", "Reglas propuestas por el agente. Apruébalas para guardarlas en la memoria.", "Vom Agenten vorgeschlagene Regeln. Freigeben, um sie im Projektspeicher zu sichern.", "Règles proposées par l'agent. Approuvez pour les enregistrer.", "Правила, предложенные агентом. Подтвердите для сохранения в память проекта."),
    ("Active Project Memory (DECIA.md)", "حافظه فعال پروژه (DECIA.md)", "当前项目记忆 (DECIA.md)", "Memoria activa del proyecto (DECIA.md)", "Aktiver Projektspeicher (DECIA.md)", "Mémoire active du projet (DECIA.md)", "Активная память проекта (DECIA.md)"),
    ("Injected into every agent decision and expert prompt.", "در تمامی تصمیم‌گیری‌ها و پرامپت‌های تخصصی ایجنت لحاظ می‌شود.", "将自动注入智能体的每次决策与专家提示中。", "Se inyecta en cada decisión y prompt del agente.", "Wird in jede Entscheidung und jeden Experten-Prompt eingebunden.", "Injectée dans chaque décision et prompt de l'agent.", "Добавляется в каждое решение и промпт агента."),
    ("Edit", "ویرایش", "编辑", "Editar", "Bearbeiten", "Modifier", "Изменить"),
    ("Built-in", "داخلی", "内置", "Integrada", "Integriert", "Intégrée", "Встроенный"),
    ("Background Dreaming", "مرور پس‌زمینه (Dreaming)", "后台整理 (Dreaming)", "Sueño en segundo plano", "Hintergrund-Traumphase", "Rêve en arrière-plan", "Фоновая консолидация"),
    ("Runs only when idle (30m cooldown) to prune stale notes and add concise insights.", "تنها در زمان بیکاری (فاصله ۳۰ دقیقه‌ای) برای هرس نکات قدیمی و افزودن جمع‌بندی‌های کوتاه اجرا می‌شود.", "仅在空闲时运行（冷却 30 分钟），用于清理过时笔记并提炼精简洞见。", "Se ejecuta solo en inactividad (30 min) para depurar notas y añadir síntesis.", "Läuft nur im Leerlauf (30 Min. Pause), um veraltete Notizen zu bereinigen.", "S'exécute uniquement au repos (30 min) pour élaguer les notes obsolètes.", "Запускается только в простое (пауза 30 мин) для очистки устаревших заметок."),
    ("Require approval for suggestions rules", "نیاز به تایید برای قوانین پیشنهادی", "规则建议需要人工批准", "Requerir aprobación para reglas sugeridas", "Freigabe für Regelvorschläge erforderlich", "Exiger l'approbation des règles suggérées", "Требовать подтверждение для правил"),
    ("Shows a notification and waits for approval before committing rules added in sessions or Dreaming.", "پیش از ثبت قوانین اضافه‌شده در سشن‌ها یا Dreaming، اعلان نمایش داده و منتظر تایید می‌ماند.", "在写入会话或后台整理中添加的规则前显示通知并等待批准。", "Muestra una notificación y espera aprobación antes de guardar reglas.", "Zeigt eine Benachrichtigung und wartet vor dem Speichern von Regeln auf Freigabe.", "Affiche une notification et attend votre accord avant d'enregistrer les règles.", "Показывает уведомление и ждёт подтверждения перед сохранением правил."),
    ("Change Projects Directory", "تغییر پوشه پروژه‌ها", "更改项目目录", "Cambiar directorio de proyectos", "Projektverzeichnis ändern", "Changer le dossier des projets", "Изменить папку проектов"),
    ("Select or enter a new folder on your computer to store agent projects. Decia will load and create project workspaces in this location.", "پوشه جدیدی روی سیستم برای ذخیره پروژه‌های ایجنت انتخاب یا وارد کنید. Decia پروژه‌ها را در این مسیر می‌سازد و بارگذاری می‌کند.", "选择或输入电脑上的新文件夹以存储智能体项目。Decia 将在此位置加载和创建工作区。", "Selecciona o escribe una nueva carpeta para guardar los proyectos del agente.", "Wählen Sie einen neuen Ordner für Agentenprojekte. Decia lädt und erstellt dort Arbeitsbereiche.", "Sélectionnez un nouveau dossier pour stocker les projets de l'agent.", "Выберите или введите новую папку для хранения проектов агента."),
    ("Current Location:", "مسیر فعلی:", "当前位置：", "Ubicación actual:", "Aktueller Pfad:", "Emplacement actuel :", "Текущий путь:"),
    ("New Directory Path:", "مسیر پوشه جدید:", "新目录路径：", "Nueva ruta:", "Neuer Verzeichnispfad:", "Nouveau chemin :", "Новый путь:"),
    ("Browse", "مرور", "浏览", "Examinar", "Durchsuchen", "Parcourir", "Обзор"),
    ("Save & Apply", "ذخیره و اعمال", "保存并应用", "Guardar y aplicar", "Speichern & Anwenden", "Enregistrer et appliquer", "Сохранить и применить"),
    ("Enter Input", "ورودی را وارد کنید", "输入内容", "Introducir entrada", "Eingabe", "Saisir l'entrée", "Введите данные"),
    ("Submit", "ارسال", "提交", "Enviar", "Absenden", "Envoyer", "Отправить"),
    ("Once", "فقط یک‌بار", "仅一次", "Una vez", "Einmalig", "Une fois", "Один раз"),
    ("Allow", "اجازه دادن", "允许", "Permitir", "Erlauben", "Autoriser", "Разрешить"),
    ("Deny", "رد کردن", "拒绝", "Denegar", "Verweigern", "Refuser", "Запретить"),
    ("Enable", "فعال‌سازی", "启用", "Activar", "Aktivieren", "Activer", "Включить"),
    ("Dismiss", "رد کردن", "忽略", "Descartar", "Verwerfen", "Ignorer", "Отклонить"),
    ("Select Semantic Embedding Model", "انتخاب مدل بردارساز معنایی", "选择语义嵌入模型", "Seleccionar modelo de embeddings", "Semantisches Embedding-Modell wählen", "Choisir le modèle d'embedding", "Выбор модели семантических эмбеддингов"),
    ("Choose a local model (ordered strongest to lightest). Models are stored in the agent's", "یک مدل محلی انتخاب کنید (مرتب‌شده از قوی‌ترین به سبک‌ترین). مدل‌ها ذخیره می‌شوند در", "选择本地模型（按从强到轻排序）。模型存储在智能体的", "Elige un modelo local (de más fuerte a más ligero). Se guardan en", "Lokales Modell wählen (von stärkstem zu leichtestem). Gespeichert in", "Choisissez un modèle local (du plus puissant au plus léger). Stockés dans", "Выберите локальную модель (от самой точной к самой лёгкой). Хранятся в"),
    ("Download & Enable", "دانلود و فعالسازی", "下载并启用", "Descargar y activar", "Herunterladen & Aktivieren", "Télécharger et activer", "Скачать и включить"),
    ("Download &amp; Enable", "دانلود و فعالسازی", "下载并启用", "Descargar y activar", "Herunterladen & Aktivieren", "Télécharger et activer", "Скачать и включить"),
    ("Permanently Delete Archives", "حذف دائمی آرشیوها", "永久删除归档", "Eliminar archivos permanentemente", "Archive dauerhaft löschen", "Supprimer définitivement les archives", "Удалить архивы навсегда"),
    ("Confirm (5s)", "تایید (۵ ثانیه)", "确认（5秒）", "Confirmar (5s)", "Bestätigen (5s)", "Confirmer (5s)", "Подтвердить (5с)"),
    ("Downloading model", "در حال دانلود مدل", "正在下载模型", "Descargando modelo", "Modell wird heruntergeladen", "Téléchargement du modèle", "Загрузка модели"),
    ("Pause", "توقف", "暂停", "Pausar", "Pausieren", "Pause", "Пауза"),
    ("Search…", "جستجو…", "搜索…", "Buscar…", "Suchen…", "Rechercher…", "Поиск…"),
    ("Project name (max 32 chars)", "نام پروژه (حداکثر ۳۲ کاراکتر)", "项目名称（最多32个字符）", "Nombre del proyecto (máx. 32 caracteres)", "Projektname (max. 32 Zeichen)", "Nom du projet (32 car. max)", "Название проекта (макс. 32 симв.)"),
    ("Search messages...", "جستجو در پیام‌ها...", "搜索消息...", "Buscar mensajes...", "Nachrichten suchen...", "Rechercher des messages...", "Поиск сообщений..."),
    ("Automations & Loops", "اتوماسیون‌ها و حلقه‌ها", "自动化与循环", "Automatizaciones y bucles", "Automatisierungen & Schleifen", "Automatisations et boucles", "Автоматизации и циклы"),
    ("Terminal & Processes", "ترمینال و فرآیندها", "终端与进程", "Terminal y procesos", "Terminal & Prozesse", "Terminal et processus", "Терминал и процессы"),
    ("Search messages (Ctrl+F)", "جستجوی پیام‌ها (Ctrl+F)", "搜索消息 (Ctrl+F)", "Buscar mensajes (Ctrl+F)", "Nachrichten suchen (Ctrl+F)", "Rechercher des messages (Ctrl+F)", "Поиск сообщений (Ctrl+F)"),
    ("Previous (Shift+Enter)", "قبلی (Shift+Enter)", "上一个 (Shift+Enter)", "Anterior (Shift+Enter)", "Vorherige (Shift+Enter)", "Précédent (Shift+Enter)", "Предыдущее (Shift+Enter)"),
    ("Next (Enter)", "بعدی (Enter)", "下一个 (Enter)", "Siguiente (Enter)", "Nächste (Enter)", "Suivant (Enter)", "Следующее (Enter)"),
    ("Close (Esc)", "بستن (Esc)", "关闭 (Esc)", "Cerrar (Esc)", "Schließen (Esc)", "Fermer (Esc)", "Закрыть (Esc)"),
    ("Show compose", "نمایش باکس نوشتن", "显示输入框", "Mostrar redacción", "Eingabefeld anzeigen", "Afficher la saisie", "Показать поле ввода"),
    ("Unarchive session", "بازگردانی سشن", "取消归档会话", "Desarchivar sesión", "Sitzung dearchivieren", "Désarchiver la session", "Разархивировать сессию"),
    ("Jump to latest", "رفتن به آخرین پیام", "跳转到最新消息", "Ir al último mensaje", "Zum neuesten springen", "Aller au dernier", "К последнему сообщению"),
    ("Hide compose", "پنهان کردن باکس نوشتن", "隐藏输入框", "Ocultar redacción", "Eingabefeld ausblenden", "Masquer la saisie", "Скрыть поле ввода"),
    ("Git Branch (Click for status)", "شاخه گیت (کلیک برای وضعیت)", "Git 分支（点击查看状态）", "Rama Git (clic para ver estado)", "Git-Branch (Klick für Status)", "Branche Git (clic pour statut)", "Ветка Git (нажмите для статуса)"),
    ("Send", "ارسال", "发送", "Enviar", "Senden", "Envoyer", "Отправить"),
    ("Attach files or images", "پیوست فایل یا تصویر", "附加文件或图片", "Adjuntar archivos o imágenes", "Dateien oder Bilder anhängen", "Joindre des fichiers ou images", "Прикрепить файлы или изображения"),
    ("Active LLM model & thinking effort", "مدل فعال فعلی و حالت تفکر", "当前 LLM 模型与思考深度", "Modelo LLM activo y nivel de razonamiento", "Aktives LLM-Modell & Denkaufwand", "Modèle LLM actif et effort de réflexion", "Активная модель LLM и глубина размышлений"),
    ("Select an AI model for automatically naming new sessions", "مدلی را جهت نام‌گذاری خودکار سشن جدید انتخاب کنید", "选择用于自动命名新会话的 AI 模型", "Elige un modelo IA para nombrar nuevas sesiones automáticamente", "KI-Modell zur automatischen Benennung neuer Sitzungen wählen", "Choisissez un modèle IA pour nommer automatiquement les sessions", "Выберите ИИ-модель для автоименования новых сессий"),
    ("Cannot be active simultaneously with Browser Automation", "نمی‌تواند همزمان با اتوماسیون مرورگر فعال باشد", "不能与浏览器自动化同时启用", "No puede estar activo junto con la automatización del navegador", "Kann nicht gleichzeitig mit Browser-Automatisierung aktiv sein", "Ne peut pas être actif avec l'automatisation du navigateur", "Не может работать одновременно с автоматизацией браузера"),
    ("Cannot be active simultaneously with Web Search", "نمی‌تواند همزمان با جستجوی وب فعال باشد", "不能与网页搜索同时启用", "No puede estar activo junto con la búsqueda web", "Kann nicht gleichzeitig mit Websuche aktiv sein", "Ne peut pas être actif avec la recherche Web", "Не может работать одновременно с веб-поиском"),
    ("Previous change", "تغییر قبلی", "上一处更改", "Cambio anterior", "Vorherige Änderung", "Modification précédente", "Предыдущее изменение"),
    ("Next change", "تغییر بعدی", "下一处更改", "Siguiente cambio", "Nächste Änderung", "Modification suivante", "Следующее изменение"),
    ("Agent is executing; concurrent commands restricted.", "ایجنت در حال انجام عملیات است؛ ارسال همزمان دستور غیرفعال است.", "智能体正在执行，暂限制并发命令。", "El agente está ejecutando; comandos concurrentes restringidos.", "Agent führt aus; gleichzeitige Befehle gesperrt.", "L'agent est en cours d'exécution ; commandes simultanées restreintes.", "Агент выполняет задачу; одновременные команды ограничены."),
    ("Minutes", "دقیقه", "分钟", "Minutos", "Minuten", "Minutes", "Минуты"),
    ("Hours", "ساعت", "小时", "Horas", "Stunden", "Heures", "Часы"),
    ("Days", "روز", "天", "Días", "Tage", "Jours", "Дни"),
    ("No active sessions", "سشن فعالی وجود ندارد", "无活动会话", "No hay sesiones activas", "Keine aktiven Sitzungen", "Aucune session active", "Нет активных сессий"),
    ("Automation name cannot be empty", "نام اتوماسیون نمی‌تواند خالی باشد", "自动化名称不能为空", "El nombre de la automatización no puede estar vacío", "Name der Automatisierung darf nicht leer sein", "Le nom de l'automatisation ne peut pas être vide", "Название автоматизации не может быть пустым"),
    ("Please select a session", "لطفاً یک سشن انتخاب کنید", "请选择一个会话", "Por favor selecciona una sesión", "Bitte wählen Sie eine Sitzung aus", "Veuillez sélectionner une session", "Пожалуйста, выберите сессию"),
    ("Automation saved successfully", "اتوماسیون با موفقیت ذخیره شد", "自动化保存成功", "Automatización guardada", "Automatisierung gespeichert", "Automatisation enregistrée", "Автоматизация сохранена"),
    ("Automation triggered", "اجرای اتوماسیون آغاز شد", "自动化已触发", "Automatización iniciada", "Automatisierung gestartet", "Automatisation déclenchée", "Автоматизация запущена"),
    ("Delete", "حذف", "删除", "Eliminar", "Löschen", "Supprimer", "Удалить"),
    ("Automation deleted", "اتوماسیون حذف شد", "自动化已删除", "Automatización eliminada", "Automatisierung gelöscht", "Automatisation supprimée", "Автоматизация удалена"),
    ("Confirm?", "تایید حذف؟", "确认？", "¿Confirmar?", "Bestätigen?", "Confirmer ?", "Подтвердить?"),
    ("Click again to confirm delete", "برای حذف نهایی مجدداً کلیک کنید", "再次点击以确认删除", "Haz clic de nuevo para confirmar", "Erneut klicken zum Löschen", "Cliquez encore pour confirmer", "Нажмите ещё раз для удаления"),
    ("PAUSED", "متوقف", "已暂停", "PAUSADO", "PAUSIERT", "EN PAUSE", "ПАУЗА"),
    ("RUNNING", "در حال اجرا", "运行中", "EJECUTANDO", "LÄUFT", "EN COURS", "ВЫПОЛНЯЕТСЯ"),
    ("WAITING", "در انتظار", "等待中", "ESPERANDO", "WARTET", "EN ATTENTE", "ОЖИДАНИЕ"),
    ("FAILED", "خطا", "失败", "FALLIDO", "FEHLGESCHLAGEN", "ÉCHOUÉ", "ОШИБКА"),
    ("ACTIVE", "فعال", "活跃", "ACTIVO", "AKTIV", "ACTIF", "АКТИВНО"),
    ("Due now", "هم‌اکنون", "即将运行", "Ahora mismo", "Jetzt fällig", "Immédiat", "Сейчас"),
    ("Never", "هرگز", "从未", "Nunca", "Nie", "Jamais", "Никогда"),
    ("Just now", "چند لحظه پیش", "刚刚", "Justo ahora", "Gerade eben", "À l'instant", "Только что"),
    ("Prompt", "پرامپت", "提示词", "Prompt", "Prompt", "Prompt", "Промпт"),
    ("Sync", "همگام‌سازی", "同步", "Sincronizar", "Sync", "Synchro", "Синхр."),
    ("Runs: ", "دفعات اجرا: ", "运行次数：", "Ejecuciones: ", "Läufe: ", "Exécutions : ", "Запуски: "),
    ("Archived", "آرشیوشده", "已归档", "Archivado", "Archiviert", "Archivé", "В архиве"),
    ("Next: ", "اجرای بعدی: ", "下次：", "Siguiente: ", "Nächster: ", "Suivant : ", "След.: "),
    ("Last: ", "قبلی: ", "上次：", "Último: ", "Letzter: ", "Dernier : ", "Пред.: "),
    ("Cannot enable for archived session", "سشن آرشیوشده غیرقابل فعالسازی است", "无法为已归档会话启用", "No se puede activar en una sesión archivada", "Für archivierte Sitzung nicht aktivierbar", "Impossible d'activer pour une session archivée", "Нельзя включить для архивной сессии"),
    ("Run Now", "اجرای فوری", "立即运行", "Ejecutar ahora", "Jetzt ausführen", "Exécuter maintenant", "Запустить сейчас"),
    ("Run", "اجرا", "运行", "Ejecutar", "Starten", "Lancer", "Запуск"),
    ("incomplete", "ناتمام / متوقف شد", "未完成", "incompleto", "unvollständig", "incomplet", "не завершено"),
    ("Execution was interrupted or completed before replay.", "اجرای این مرحله متوقف شده است.", "执行在重放前被中断或已完成。", "La ejecución se interrumpió o completó antes.", "Ausführung wurde unterbrochen oder vorher beendet.", "L'exécution a été interrompue ou terminée.", "Выполнение было прервано или завершено ранее."),
    ("(DECIA.md is empty)", "(حافظه پروژه DECIA.md هنوز خالی است)", "（DECIA.md 为空）", "(DECIA.md está vacío)", "(DECIA.md ist leer)", "(DECIA.md est vide)", "(DECIA.md пуст)"),
    ("No pending rule suggestions.", "هیچ پیشنهاد قانونی در صف انتظار وجود ندارد.", "暂无待审核的规则建议。", "No hay sugerencias de reglas pendientes.", "Keine ausstehenden Regelvorschläge.", "Aucune suggestion de règle en attente.", "Нет ожидающих предложений правил."),
    ("Approve & Add to DECIA.md", "تأیید و افزودن به DECIA.md", "批准并添加到 DECIA.md", "Aprobar y añadir a DECIA.md", "Freigeben & zu DECIA.md hinzufügen", "Approuver et ajouter à DECIA.md", "Одобрить и добавить в DECIA.md"),
    ("Approve", "تأیید", "批准", "Aprobar", "Freigeben", "Approuver", "Одобрить"),
    ("Edit Rule", "ویرایش متن", "编辑规则", "Editar regla", "Regel bearbeiten", "Modifier la règle", "Изменить правило"),
    ("Rule added to project memory (DECIA.md)", "قانون به حافظه پروژه (DECIA.md) اضافه شد", "规则已添加到项目记忆 (DECIA.md)", "Regla añadida a la memoria del proyecto (DECIA.md)", "Regel zum Projektspeicher (DECIA.md) hinzugefügt", "Règle ajoutée à la mémoire du projet (DECIA.md)", "Правило добавлено в память проекта (DECIA.md)"),
    ("Suggestion dismissed", "پیشنهاد رد شد", "建议已忽略", "Sugerencia descartada", "Vorschlag verworfen", "Suggestion ignorée", "Предложение отклонено"),
    ("Rule suggestion updated", "پیشنهاد ویرایش شد", "规则建议已更新", "Sugerencia actualizada", "Regelvorschlag aktualisiert", "Suggestion mise à jour", "Предложение обновлено"),
    ("Project's Memory: New Rule", "حافظه پروژه: پیشنهاد قانون جدید", "项目记忆：新规则", "Memoria del proyecto: nueva regla", "Projektspeicher: Neue Regel", "Mémoire du projet : nouvelle règle", "Память проекта: новое правило"),
    ("View", "مشاهده", "查看", "Ver", "Ansehen", "Voir", "Открыть"),
    ("New MCP Server", "سرور MCP جدید", "新 MCP 服务器", "Nuevo servidor MCP", "Neuer MCP-Server", "Nouveau serveur MCP", "Новый MCP-сервер"),
    ("MCP server removed", "سرور MCP حذف شد", "MCP 服务器已移除", "Servidor MCP eliminado", "MCP-Server entfernt", "Serveur MCP supprimé", "MCP-сервер удалён"),
    ("MCP connected & settings auto-saved", "اتصال MCP موفق و تنظیمات ذخیره شد", "MCP 已连接并自动保存设置", "MCP conectado y ajustes guardados", "MCP verbunden & Einstellungen gespeichert", "MCP connecté et paramètres enregistrés", "MCP подключён и настройки сохранены"),
    ("Disabled in headless terminal environment.", "در محیط ترمینال بدون محیط گرافیکی دسکتاپ غیرفعال است.", "在无头终端环境中已禁用。", "Desactivado en entorno de terminal sin interfaz.", "In Headless-Terminal-Umgebung deaktiviert.", "Désactivé en environnement terminal sans interface.", "Отключено в безголовом терминальном режиме."),
    ("Disabled in headless", "غیرفعال در ترمینال", "无头模式已禁用", "Desactivado en modo terminal", "Im Headless-Modus deaktiviert", "Désactivé en mode terminal", "Отключено в консоли"),
    ("Open projects directory", "باز کردن پوشه پروژه‌ها در فایل منیجر", "打开项目目录", "Abrir directorio de proyectos", "Projektverzeichnis öffnen", "Ouvrir le dossier des projets", "Открыть папку проектов"),
    ("Opened in Finder", "پوشه در Finder باز شد", "已在 Finder 中打开", "Abierto en Finder", "Im Finder geöffnet", "Ouvert dans Finder", "Открыто в Finder"),
    ("Opened in Windows Explorer", "پوشه در Windows Explorer باز شد", "已在 Windows 资源管理器中打开", "Abierto en el Explorador de Windows", "Im Windows Explorer geöffnet", "Ouvert dans l'Explorateur Windows", "Открыто в Проводнике Windows"),
    ("Opened in File Manager", "پوشه در مدیر فایل سیستم باز شد", "已在文件管理器中打开", "Abierto en el gestor de archivos", "Im Dateimanager geöffnet", "Ouvert dans le gestionnaire de fichiers", "Открыто в файловом менеджере"),
    ("Projects root directory updated successfully", "پوشه مادر پروژه‌ها با موفقیت تغییر یافت", "项目根目录更新成功", "Directorio raíz de proyectos actualizado", "Projekt-Stammverzeichnis aktualisiert", "Dossier racine des projets mis à jour", "Корневая папка проектов обновлена"),
    ("Directory path cannot be empty.", "مسیر پوشه نمی‌تواند خالی باشد.", "目录路径不能为空。", "La ruta del directorio no puede estar vacía.", "Verzeichnispfad darf nicht leer sein.", "Le chemin du dossier ne peut pas être vide.", "Путь к папке не может быть пустым."),
    ("Projects directory updated", "مسیر پروژه‌ها تغییر یافت", "项目目录已更新", "Directorio de proyectos actualizado", "Projektverzeichnis aktualisiert", "Dossier des projets mis à jour", "Папка проектов обновлена"),
    ("Device does not support notifications.", "دستگاه شما از اعلان سیستمی پشتیبانی نمی‌کند.", "设备不支持通知。", "El dispositivo no admite notificaciones.", "Gerät unterstützt keine Benachrichtigungen.", "L'appareil ne prend pas en charge les notifications.", "Устройство не поддерживает уведомления."),
    ("Windows desktop notifications active.", "اعلان‌های ویندوز آماده و فعال هستند.", "Windows 桌面通知已启用。", "Notificaciones de escritorio de Windows activas.", "Windows-Desktop-Benachrichtigungen aktiv.", "Notifications bureau Windows actives.", "Уведомления рабочего стола Windows активны."),
    ("Desktop notifications not supported.", "اعلان‌های سیستمی در این محیط پشتیبانی نمی‌شود.", "不支持桌面通知。", "No se admiten notificaciones de escritorio.", "Desktop-Benachrichtigungen nicht unterstützt.", "Notifications bureau non prises en charge.", "Уведомления рабочего стола не поддерживаются."),
    ("Notifications disabled in system settings.", "اعلان‌ها در سطح سیستم مسدود شده‌اند.", "系统设置中已禁用通知。", "Notificaciones desactivadas en ajustes del sistema.", "Benachrichtigungen in den Systemeinstellungen deaktiviert.", "Notifications désactivées dans les paramètres système.", "Уведомления отключены в системных настройках."),
    ("Notification permission granted.", "مجوز اعلان فعال است.", "已授予通知权限。", "Permiso de notificación concedido.", "Benachrichtigungsberechtigung erteilt.", "Autorisation de notification accordée.", "Разрешение на уведомления получено."),
    ("Notifications activate when permission is granted.", "اعلان‌ها با تأیید مجوز مرورگر فعال خواهند شد.", "授予权限后通知将自动启用。", "Las notificaciones se activarán al conceder permiso.", "Benachrichtigungen werden nach Erteilung der Erlaubnis aktiv.", "Les notifications s'activeront une fois autorisées.", "Уведомления включатся после выдачи разрешения."),
    ("Decia — Finished working", "Decia — کار به پایان رسید", "Decia — 任务已完成", "Decia — Trabajo finalizado", "Decia — Arbeit beendet", "Decia — Travail terminé", "Decia — Работа завершена"),
    ("This is a test notification from Decia.", "این یک اعلان آزمایشی از Decia است.", "这是来自 Decia 的测试通知。", "Esta es una notificación de prueba de Decia.", "Dies ist eine Testbenachrichtigung von Decia.", "Ceci est une notification de test de Decia.", "Это тестовое уведомление от Decia."),
    ("Test notification sent", "اعلان آزمایشی ارسال گردید", "已发送测试通知", "Notificación de prueba enviada", "Testbenachrichtigung gesendet", "Notification de test envoyée", "Тестовое уведомление отправлено"),
    ("0/0", "۰/۰", "0/0", "0/0", "0/0", "0/0", "0/0"),
    ("No model configured", "مدلی تنظیم نشده", "未配置模型", "Sin modelo configurado", "Kein Modell konfiguriert", "Aucun modèle configuré", "Модель не настроена"),
    ("Disable", "غیرفعال", "禁用", "Desactivar", "Deaktivieren", "Désactiver", "Отключить"),
    ("Key Set", "تنظیم شده", "已设置", "Clave lista", "Schlüssel gesetzt", "Clé définie", "Ключ задан"),
    ("No Key", "تنظیم نشده", "未设置", "Sin clave", "Kein Schlüssel", "Aucune clé", "Нет ключа"),
    ("Auth Key", "احراز / کلید", "认证密钥", "Clave Auth", "Auth-Schlüssel", "Clé Auth", "Ключ доступа"),
    ("Decision", "تصمیم‌گیر", "决策", "Decisión", "Entscheidung", "Décision", "Решения"),
    ("Off", "غیرفعال", "关闭", "Desactivado", "Aus", "Désactivé", "Выкл"),
    ("LLM Model", "مدل LLM", "LLM 模型", "Modelo LLM", "LLM-Modell", "Modèle LLM", "Модель LLM"),
    ("Remove", "حذف", "移除", "Eliminar", "Entfernen", "Supprimer", "Удалить"),
    ("Add Provider", "افزودن ارائه‌دهنده", "添加提供商", "Añadir proveedor", "Anbieter hinzufügen", "Ajouter un fournisseur", "Добавить провайдера"),
    ("Save Settings", "ذخیره تنظیمات", "保存设置", "Guardar ajustes", "Einstellungen speichern", "Enregistrer les paramètres", "Сохранить настройки"),
    ("Base Server URL (Required)", "آدرس سرور Base URL (ضروری)", "基础服务器 URL（必填）", "URL base del servidor (obligatoria)", "Basis-Server-URL (erforderlich)", "URL de base du serveur (requise)", "Базовый URL сервера (обязательно)"),
    ("Configured", "تنظیم شده", "已配置", "Configurado", "Konfiguriert", "Configuré", "Настроено"),
    ("Enter new key to replace…", "جهت جایگزینی، کلید جدید را وارد کنید…", "输入新密钥以替换…", "Introduce nueva clave para reemplazar…", "Neuen Schlüssel zum Ersetzen eingeben…", "Saisir une nouvelle clé…", "Введите новый ключ для замены…"),
    ("Enter provider API key…", "کلید API ارائه‌دهنده را وارد کنید…", "输入提供商 API 密钥…", "Introduce la clave API del proveedor…", "API-Schlüssel des Anbieters eingeben…", "Saisir la clé API du fournisseur…", "Введите API-ключ провайдера…"),
    ("Key is stored encrypted locally and never transmitted elsewhere.", "کلید به صورت امن و رمزنگاری‌شده در سیستم ذخیره می‌شود.", "密钥在本地加密存储，绝不发送到他处。", "La clave se guarda cifrada localmente y nunca se transmite a terceros.", "Der Schlüssel wird lokal verschlüsselt gespeichert.", "La clé est chiffrée localement et jamais transmise ailleurs.", "Ключ хранится локально в зашифрованном виде."),
    ("Decision Model", "مدل تصمیم‌گیرنده (Decision)", "决策模型", "Modelo de decisión", "Entscheidungsmodell", "Modèle de décision", "Модель решений"),
    ("Model Name", "نام مدل", "模型名称", "Nombre del modelo", "Modellname", "Nom du modèle", "Имя модели"),
    ("Enter decision model or drag from list…", "نام مدل تصمیم‌گیر را وارد کنید یا از لیست بکشید…", "输入决策模型或从列表拖入…", "Introduce modelo de decisión o arrastra…", "Entscheidungsmodell eingeben oder ziehen…", "Saisir le modèle de décision ou glisser…", "Введите модель решений или перетащите…"),
    ("Enter LLM model or drag from list…", "نام مدل LLM را وارد کنید یا از لیست بکشید…", "输入 LLM 模型或从列表拖入…", "Introduce modelo LLM o arrastra…", "LLM-Modell eingeben oder ziehen…", "Saisir le modèle LLM ou glisser…", "Введите модель LLM или перетащите…"),
    ("Use Advisor", "استفاده از Advisor", "使用 Advisor", "Usar Advisor", "Advisor nutzen", "Utiliser Advisor", "Использовать Advisor"),
    ("Stronger frontier model for on-demand strategic consultation (requires at least one active LLM Model).", "مدل مرزی قوی‌تر برای مشورت در تصمیم‌های سخت (نیازمند فعال بودن حداقل یک مدل LLM).", "用于按需战略咨询的更强前沿模型（需至少启用一个 LLM 模型）。", "Modelo avanzado para consultas estratégicas (requiere un modelo LLM activo).", "Stärkeres Modell für strategische Beratung (erfordert ein aktives LLM-Modell).", "Modèle avancé pour consultation stratégique (nécessite un modèle LLM actif).", "Более мощная модель для сложных решений (требуется активная модель LLM)."),
    ("Advisor Model Name", "نام مدل Advisor", "Advisor 模型名称", "Nombre del modelo Advisor", "Advisor-Modellname", "Nom du modèle Advisor", "Имя модели Advisor"),
    ("Enter advisor model or drag from list…", "نام مدل Advisor را وارد کنید یا از لیست بکشید…", "输入 Advisor 模型或从列表拖入…", "Introduce modelo Advisor o arrastra…", "Advisor-Modell eingeben oder ziehen…", "Saisir le modèle Advisor ou glisser…", "Введите модель Advisor или перетащите…"),
    ("Available Models", "مدل‌های قابل استفاده", "可用模型", "Modelos disponibles", "Verfügbare Modelle", "Modèles disponibles", "Доступные модели"),
    ("Load list", "بارگذاری مدل‌ها", "加载列表", "Cargar lista", "Liste laden", "Charger la liste", "Загрузить список"),
    ("Base URL is required", "آدرس Base URL الزامی است", "Base URL 为必填项", "La URL base es obligatoria", "Basis-URL erforderlich", "L'URL de base est requise", "Требуется Base URL"),
    ("API Key is required", "وارد کردن کلید API الزامی است", "API 密钥为必填项", "La clave API es obligatoria", "API-Schlüssel erforderlich", "La clé API est requise", "Требуется API-ключ"),
    ("At least one active LLM Model is required to enable Advisor", "برای فعال‌سازی Advisor، حداقل یک مدل LLM فعال لازم است", "启用 Advisor 至少需要一个活动的 LLM 模型", "Se requiere al menos un modelo LLM activo para usar Advisor", "Mindestens ein aktives LLM-Modell für Advisor erforderlich", "Au moins un modèle LLM actif requis pour Advisor", "Для включения Advisor требуется хотя бы одна активная модель LLM"),
    ("Set the Base URL first", "ابتدا آدرس Base URL را وارد کنید", "请先填写 Base URL", "Configura primero la URL base", "Bitte zuerst Basis-URL angeben", "Définissez d'abord l'URL de base", "Сначала укажите Base URL"),
    ("Set the API key first", "ابتدا کلید API را وارد کنید", "请先填写 API 密钥", "Configura primero la clave API", "Bitte zuerst API-Schlüssel angeben", "Définissez d'abord la clé API", "Сначала укажите API-ключ"),
    ("Loading…", "در حال بارگذاری…", "正在加载…", "Cargando…", "Wird geladen…", "Chargement…", "Загрузка…"),
    ("Load failed: ", "خطا در بارگذاری: ", "加载失败：", "Error al cargar: ", "Laden fehlgeschlagen: ", "Échec du chargement : ", "Ошибка загрузки: "),
    ("No models found.", "مدلی یافت نشد.", "未找到模型。", "No se encontraron modelos.", "Keine Modelle gefunden.", "Aucun modèle trouvé.", "Модели не найдены."),
    ("Click or drag to use this model", "برای انتخاب کلیک یا درگ کنید", "点击或拖拽以使用此模型", "Haz clic o arrastra para usar este modelo", "Klicken oder ziehen, um Modell zu nutzen", "Cliquez ou glissez pour utiliser ce modèle", "Нажмите или перетащите для выбора модели"),
    ("No active model (LLM, Decision, or Advisor) is enabled", "هیچ مدلی (LLM، تصمیم‌گیر یا Advisor) فعال نیست", "未启用任何活动模型（LLM、Decision 或 Advisor）", "No hay ningún modelo activo (LLM, Decisión o Advisor)", "Kein aktives Modell (LLM, Entscheidung oder Advisor) aktiviert", "Aucun modèle actif (LLM, Décision ou Advisor)", "Нет активной модели (LLM, Decision или Advisor)"),
    ("Connection test: ", "نتیجه تست اتصال: ", "连接测试：", "Prueba de conexión: ", "Verbindungstest: ", "Test de connexion : ", "Тест подключения: "),
    ("This session is archived and read-only", "این سشن آرشیو شده و فقط‌خواندنی است", "此会话已归档且为只读", "Esta sesión está archivada y es de solo lectura", "Diese Sitzung ist archiviert und schreibgeschützt", "Cette session est archivée en lecture seule", "Эта сессия в архиве (только чтение)"),
    ("Failed to open file in Explorer", "خطا در باز کردن پوشه فایل", "无法在资源管理器中打开文件", "No se pudo abrir en el Explorador", "Datei konnte nicht im Explorer geöffnet werden", "Impossible d'ouvrir dans l'Explorateur", "Не удалось открыть в Проводнике"),
    ("Error connecting to server", "خطا در ارتباط با سرور", "连接服务器出错", "Error al conectar con el servidor", "Fehler beim Verbinden mit dem Server", "Erreur de connexion au serveur", "Ошибка подключения к серверу"),
    ("Working", "در حال انجام عملیات", "处理中", "Trabajando", "Arbeite", "En cours", "Выполняется"),
    ("Working…", "در حال انجام عملیات…", "正在处理…", "Trabajando…", "Arbeite…", "En cours…", "Выполняется…"),
    ("Working...", "در حال اجرا...", "正在运行...", "Trabajando...", "Arbeite...", "En cours...", "Работает..."),
    ("Reading file…", "در حال خواندن فایل…", "正在读取文件…", "Leyendo archivo…", "Lese Datei…", "Lecture du fichier…", "Чтение файла…"),
    ("Writing file…", "در حال نوشتن فایل…", "正在写入文件…", "Escribiendo archivo…", "Schreibe Datei…", "Écriture du fichier…", "Запись файла…"),
    ("Deleting file…", "در حال حذف فایل…", "正在删除文件…", "Eliminando archivo…", "Lösche Datei…", "Suppression du fichier…", "Удаление файла…"),
    ("Searching files…", "در حال بررسی فایل‌ها…", "正在搜索文件…", "Buscando archivos…", "Durchsuche Dateien…", "Recherche de fichiers…", "Поиск файлов…"),
    ("Running terminal command…", "در حال اجرای دستور در ترمینال…", "正在运行终端命令…", "Ejecutando comando en terminal…", "Führe Terminalbefehl aus…", "Exécution de la commande…", "Выполнение команды…"),
    ("Searching web…", "در حال جستجو در وب…", "正在搜索网页…", "Buscando en la web…", "Durchsuche das Web…", "Recherche sur le Web…", "Поиск в интернете…"),
    ("Browsing web…", "در حال مرور وب…", "正在浏览网页…", "Navegando en la web…", "Durchsuche Webseite…", "Navigation Web…", "Просмотр веб-страницы…"),
    ("Writing code…", "در حال نگارش کد…", "正在编写代码…", "Escribiendo código…", "Schreibe Code…", "Écriture du code…", "Написание кода…"),
    ("Working for ", "در حال کار برای ", "已运行 ", "Trabajando durante ", "Aktiv seit ", "En cours depuis ", "В работе "),
    ("Stopped in ", "متوقف شد در ", "已停止于 ", "Detenido en ", "Gestoppt in ", "Arrêté en ", "Остановлено за "),
    ("Done in ", "انجام شد در ", "完成用时 ", "Listo en ", "Fertig in ", "Terminé en ", "Готово за "),
    ("Write · Worktree", "نوشتن · Worktree", "写入 · Worktree", "Escritura · Worktree", "Schreiben · Worktree", "Écriture · Worktree", "Запись · Worktree"),
    ("Write", "نوشتن", "写入", "Escritura", "Schreiben", "Écriture", "Запись"),
    ("Read", "خواندن", "读取", "Lectura", "Lesen", "Lecture", "Чтение"),
    ("Failed", "خطا", "失败", "Fallido", "Fehlgeschlagen", "Échoué", "Ошибка"),
    ("Generating title", "در حال ایجاد عنوان", "正在生成标题", "Generando título", "Erstelle Titel", "Génération du titre", "Создание заголовка"),
    ("Generating title…", "در حال ایجاد عنوان…", "正在生成标题…", "Generando título…", "Erstelle Titel…", "Génération du titre…", "Создание заголовка…"),
    ("Thinking", "در حال تفکر", "思考中", "Pensando", "Denkt nach", "Réflexion", "Размышление"),
    ("Thinking…", "در حال تفکر…", "思考中…", "Pensando…", "Denkt nach…", "Réflexion…", "Размышление…"),
    ("Typing", "در حال تایپ", "正在输入", "Escribiendo", "Schreibt", "Saisie", "Печатает"),
    ("Typing…", "در حال تایپ…", "正在输入…", "Escribiendo…", "Schreibt…", "Saisie…", "Печатает…"),
    ("Verifying action…", "در حال راستی‌آزمایی اکشن…", "正在验证操作…", "Verificando acción…", "Überprüfe Aktion…", "Vérification de l'action…", "Проверка действия…"),
    ("Skipped — executing as previewed…", "رد شد — در حال اجرا طبق پیش‌نمایش…", "已跳过——按预览直接执行…", "Omitido — ejecutando según vista previa…", "Übersprungen — Ausführung wie vorgeschlagen…", "Ignoré — exécution telle que prévisualisée…", "Пропущено — запуск по предпросмотру…"),
    ("Analyzing architecture & reasoning code structure…", "در حال تحلیل معماری و تفکر روی ساختار کد…", "正在分析架构与代码结构…", "Analizando arquitectura y estructura del código…", "Analysiere Architektur & Codestruktur…", "Analyse de l'architecture et de la structure…", "Анализ архитектуры и структуры кода…"),
    ("Reasoning & designing code logic…", "در حال استدلال و طراحی منطق کد…", "正在推理并设计代码逻辑…", "Razonando y diseñando la lógica del código…", "Entwerfe Programmlogik…", "Conception de la logique du code…", "Проектирование логики кода…"),
    ("Running: ", "در حال اجرای: ", "正在运行：", "Ejecutando: ", "Läuft: ", "Exécution : ", "Выполняется: "),
    ("Process running in background…", "دستور در پس‌زمینه ادامه دارد…", "进程正在后台运行…", "Proceso ejecutándose en segundo plano…", "Prozess läuft im Hintergrund…", "Processus en cours en arrière-plan…", "Процесс выполняется в фоне…"),
    ("Finished", "دستور پایان یافت", "已完成", "Finalizado", "Beendet", "Terminé", "Завершено"),
    ("Command failed", "خطای دستور", "命令失败", "Comando fallido", "Befehl fehlgeschlagen", "Commande échouée", "Ошибка команды"),
    ("Live Browser", "مرورگر زنده", "实时浏览器", "Navegador en vivo", "Live-Browser", "Navigateur en direct", "Живой браузер"),
    ("Working on step ", "در حال انجام گام ", "正在执行第 ", "Trabajando en el paso ", "Bearbeite Schritt ", "Étape en cours ", "Выполняется шаг "),
    ("/", " از ", "/", "/", "/", "/", "/"),
    ("Working on step…", "در حال انجام گام…", "正在执行步骤…", "Trabajando en el paso…", "Bearbeite Schritt…", "Étape en cours…", "Выполняется шаг…"),
    ("done", "انجام شد", "完成", "hecho", "fertig", "terminé", "готово"),
    ("Verifying result…", "در حال بررسی صحت خروجی…", "正在验证结果…", "Verificando resultado…", "Überprüfe Ergebnis…", "Vérification du résultat…", "Проверка результата…"),
    ("Advisor guidance received ✓", "راهنمایی Advisor دریافت شد ✓", "已收到 Advisor 指导 ✓", "Guía de Advisor recibida ✓", "Advisor-Hinweis erhalten ✓", "Conseil d'Advisor reçu ✓", "Рекомендация Advisor получена ✓"),
    ("Advisor consultation failed", "خطا در مشورت با Advisor", "Advisor 咨询失败", "Error al consultar Advisor", "Advisor-Abfrage fehlgeschlagen", "Échec de consultation Advisor", "Ошибка консультации Advisor"),
    ("Build clean & verified ✓", "بیلد بدون خطا تأیید شد ✓", "构建无误且已验证 ✓", "Compilación limpia y verificada ✓", "Build fehlerfrei bestätigt ✓", "Compilation propre et vérifiée ✓", "Сборка чиста и проверена ✓"),
    ("Verification passed cleanly without errors.", "بیلد با موفقیت تأیید شد و بدون خطا است.", "验证通过，没有任何错误。", "Verificación superada sin errores.", "Prüfung fehlerfrei bestanden.", "Vérification réussie sans erreur.", "Проверка пройдена без ошибок."),
    ("Build error detected, auto-repairing…", "خطای کامپایل شناسایی شد، در حال اصلاح خودکار…", "检测到构建错误，正在自动修复…", "Error de compilación detectado, reparando…", "Build-Fehler erkannt, automatische Reparatur…", "Erreur de compilation détectée, réparation…", "Обнаружена ошибка сборки, автоисправление…"),
    ("Build error detected: ", "خطای بیلد شناسایی شد: ", "检测到构建错误：", "Error de compilación: ", "Build-Fehler erkannt: ", "Erreur de compilation : ", "Ошибка сборки: "),
    ("Auto-heal resolved build error ✓", "خطای بیلد با موفقیت رفع شد ✓", "自愈已解决构建错误 ✓", "Autocuración resolvió el error ✓", "Selbstheilung hat Build-Fehler behoben ✓", "L'auto-réparation a corrigé l'erreur ✓", "Автовосстановление устранило ошибку ✓"),
    ("Auto-healing exhausted max attempts", "تلاش‌های اصلاح خودکار به پایان رسید", "自愈已达到最大尝试次数", "Se agotaron los intentos de autocuración", "Maximale Selbstheilungsversuche erreicht", "Nombre max d'essais d'auto-réparation atteint", "Достигнут лимит попыток автовосстановления"),
    ("Sub-task", "ساب‌تسک", "子任务", "Subtarea", "Unteraufgabe", "Sous-tâche", "Подзадача"),
    ("Editing message...", "در حال ویرایش پیام...", "正在编辑消息...", "Editando mensaje...", "Nachricht wird bearbeitet...", "Modification du message...", "Редактирование сообщения..."),
    ("Add to send queue", "اضافه کردن به صف ارسال", "添加到发送队列", "Añadir a la cola de envío", "Zur Sendewarteschlange hinzufügen", "Ajouter à la file d'envoi", "Добавить в очередь отправки"),
    ("Send as tip", "ارسال به عنوان tip", "作为提示发送", "Enviar como consejo", "Als Tipp senden", "Envoyer en tant que conseil", "Отправить как подсказку"),
    ("Next step", "قدم بعدی", "下一步", "Siguiente paso", "Nächster Schritt", "Étape suivante", "Следующий шаг"),
    ("Tip", "tip", "提示", "Consejo", "Tipp", "Conseil", "Подсказка"),
    ("Agent note", "یادداشت ایجنت", "代理备注", "Nota del agente", "Agentennotiz", "Note de l'agent", "Заметка агента"),
    ("Editing tip...", "در حال ویرایش tip...", "正在编辑提示...", "Editando consejo...", "Tipp wird bearbeitet...", "Modification du conseil...", "Редактирование подсказки..."),
    ("Tip already sent", "این tip قبلاً ارسال شده است", "该提示已发送", "Este consejo ya fue enviado", "Dieser Tipp wurde bereits gesendet", "Ce conseil a déjà été envoyé", "Эта подсказка уже отправлена"),
    ("Resuming…", "در حال ادامه عملیات…", "正在恢复…", "Reanudando…", "Wird fortgesetzt…", "Reprise…", "Возобновление…"),
    ("Waiting for edit…", "در حال انتظار برای ویرایش…", "等待编辑…", "Esperando edición…", "Warte auf Bearbeitung…", "En attente de modification…", "Ожидание правки…"),
    ("Command interrupted by user.", "عملیات توسط کاربر متوقف شد.", "命令已被用户中断。", "Comando interrumpido por el usuario.", "Befehl vom Benutzer unterbrochen.", "Commande interrompue par l'utilisateur.", "Команда прервана пользователем."),
    ("Prior history compacted", "سوابق پیشین فشرده‌سازی شدند", "历史记录已压缩", "Historial previo compactado", "Vorheriger Verlauf komprimiert", "Historique précédent compacté", "Предыдущая история сжата"),
    ("Starting compaction…", "شروع فشرده‌سازی…", "正在开始压缩…", "Iniciando compactación…", "Komprimierung wird gestartet…", "Démarrage du compactage…", "Запуск сжатия…"),
    ("Compacting history…", "در حال فشرده‌سازی سوابق…", "正在压缩历史记录…", "Compactando historial…", "Verlauf wird komprimiert…", "Compactage de l'historique…", "Сжатие истории…"),
    ("COMPACT SUMMARY", "خلاصه فشرده‌سازی کانتکست", "上下文压缩摘要", "RESUMEN DE COMPACTACIÓN", "KOMPRIMIERUNGSZUSAMMENFASSUNG", "RÉSUMÉ DE COMPACTAGE", "СВОДКА СЖАТИЯ"),
    ("User notes:", "راهنمای کاربر:", "用户备注：", "Notas del usuario:", "Benutzernotizen:", "Notes utilisateur :", "Заметки пользователя:"),
    ("Compacting session context & generating summary...", "در حال خلاصه سازی و فشرده سازی کانتکست گفتگو...", "正在压缩会话上下文并生成摘要...", "Compactando contexto y generando resumen...", "Komprimiere Sitzungskontext & erstelle Zusammenfassung...", "Compactage du contexte et génération du résumé...", "Сжатие контекста и создание сводки..."),
    ("Conversation context compacted successfully", "سوابق کانتکست با موفقیت فشرده‌سازی شد", "对话上下文压缩成功", "Contexto compactado correctamente", "Gesprächskontext erfolgreich komprimiert", "Contexte compacté avec succès", "Контекст диалога успешно сжат"),
    ("Compaction failed", "خطا در فشرده‌سازی", "压缩失败", "Error al compactar", "Komprimierung fehlgeschlagen", "Échec du compactage", "Ошибка сжатия"),
    ("Network error during compaction", "خطای ارتباط با سرور", "压缩时网络错误", "Error de red al compactar", "Netzwerkfehler bei Komprimierung", "Erreur réseau lors du compactage", "Сетевая ошибка при сжатии"),
    ("Checking git repository...", "در حال بررسی وضعیت گیت...", "正在检查 Git 仓库...", "Comprobando repositorio Git...", "Prüfe Git-Repository...", "Vérification du dépôt Git...", "Проверка Git-репозитория..."),
    ("Failed to commit", "خطا در ثبت کامیت", "提交失败", "Error al hacer commit", "Commit fehlgeschlagen", "Échec du commit", "Ошибка коммита"),
    ("Not a git repository", "پروژه جاری مخزن گیت نیست", "不是 Git 仓库", "No es un repositorio Git", "Kein Git-Repository", "Pas un dépôt Git", "Не является Git-репозиторием"),
    ("Git command failed", "خطا در اتصال به گیت", "Git 命令失败", "Error en comando Git", "Git-Befehl fehlgeschlagen", "Échec de la commande Git", "Ошибка команды Git"),
    ("Commands & Shortcuts Guide", "راهنمای دستورات و کلیدهای میانبر", "命令与快捷键指南", "Guía de comandos y atajos", "Befehle & Tastenkürzel", "Guide des commandes et raccourcis", "Справка по командам и клавишам"),
    ("Available Slash Commands:", "دستورات اسلش موجود:", "可用斜杠命令：", "Comandos slash disponibles:", "Verfügbare Slash-Befehle:", "Commandes slash disponibles :", "Доступные слэш-команды:"),
    ("Keyboard Shortcuts:", "کلیدهای میانبر کیبورد:", "键盘快捷键：", "Atajos de teclado:", "Tastenkürzel:", "Raccourcis clavier :", "Горячие клавиши:"),
    ("Clear all messages in this session?", "آیا از پاکسازی تمام پیام‌های این سشن اطمینان دارید؟", "确定清除此会话中的所有消息吗？", "¿Borrar todos los mensajes de esta sesión?", "Alle Nachrichten dieser Sitzung löschen?", "Effacer tous les messages de cette session ?", "Очистить все сообщения в этой сессии?"),
    ("Archive this session?", "آیا می‌خواهید این سشن آرشیو شود؟", "确定归档此会话吗？", "¿Archivar esta sesión?", "Diese Sitzung archivieren?", "Archiver cette session ?", "Архивировать эту сессию?"),
    ("Verifying project build & tests...", "در حال بررسی کامپایل و تست‌های پروژه...", "正在验证项目构建与测试...", "Verificando compilación y pruebas...", "Überprüfe Projekt-Build & Tests...", "Vérification de la compilation et des tests...", "Проверка сборки и тестов проекта..."),
    ("✓ Project verification clean", "✓ بررسی پروژه با موفقیت انجام شد", "✓ 项目验证无误", "✓ Verificación del proyecto limpia", "✓ Projektprüfung fehlerfrei", "✓ Vérification du projet réussie", "✓ Проверка проекта пройдена"),
    ("✗ Verification issues detected", "✗ خطای کامپایل یا تست شناسایی شد", "✗ 检测到验证问题", "✗ Se detectaron problemas de verificación", "✗ Prüfungsprobleme erkannt", "✗ Problèmes de vérification détectés", "✗ Обнаружены проблемы при проверке"),
    ("Failed to communicate with auto-heal service", "خطا در ارتباط با سرور", "无法连接自愈服务", "Error al comunicar con el servicio de autocuración", "Fehler bei Verbindung zum Auto-Heal-Dienst", "Erreur de communication avec le service d'auto-réparation", "Ошибка связи со службой автовосстановления"),
    ("Please specify a query: /search-code <query>", "لطفاً عبارت جستجو را مشخص کنید: /search-code <query>", "请指定查询词：/search-code <query>", "Especifica una consulta: /search-code <query>", "Bitte Suchbegriff angeben: /search-code <query>", "Précisez une requête : /search-code <query>", "Укажите запрос: /search-code <query>"),
    ("Indexing & searching codebase via BM25...", "در حال جستجوی ساختاری و معنایی در کدهای پروژه...", "正在通过 BM25 索引并搜索代码库...", "Indexando y buscando código con BM25...", "Indexiere & durchsuche Codebasis via BM25...", "Indexation et recherche via BM25...", "Индексация и поиск по коду через BM25..."),
    ("No matches found.", "نتیجه‌ای یافت نشد.", "未找到匹配项。", "No se encontraron coincidencias.", "Keine Treffer gefunden.", "Aucune correspondance trouvée.", "Совпадений не найдено."),
    ("Error searching codebase", "خطا در اجرای جستجوی کد", "搜索代码库出错", "Error al buscar en el código", "Fehler bei der Codesuche", "Erreur lors de la recherche dans le code", "Ошибка поиска по коду"),
    ("Message queue is full (max 5 messages)", "صف انتظار پر است (حداکثر ۵ پیام)", "消息队列已满（最多 5 条）", "Cola de mensajes llena (máx. 5 mensajes)", "Nachrichtenwarteschlange voll (max. 5)", "File d'attente pleine (max 5 messages)", "Очередь сообщений заполнена (макс. 5)"),
    ("Host and port required", "آدرس و پورت الزامی است", "需要填写主机和端口", "Se requiere host y puerto", "Host und Port erforderlich", "Hôte et port requis", "Требуются хост и порт"),
    ("Testing connection…", "در حال تست اتصال…", "正在测试连接…", "Probando conexión…", "Teste Verbindung…", "Test de connexion…", "Проверка подключения…"),
    ("Connection successful", "اتصال با موفقیت برقرار شد", "连接成功", "Conexión exitosa", "Verbindung erfolgreich", "Connexion réussie", "Подключение успешно"),
    ("Connection Success", "اتصال با موفقیت برقرار شد", "连接成功", "Conexión exitosa", "Verbindung erfolgreich", "Connexion réussie", "Подключение успешно"),
    ("Model name is empty", "نام مدل مشخص نشده است", "模型名称为空", "El nombre del modelo está vacío", "Modellname ist leer", "Le nom du modèle est vide", "Имя модели не указано"),
    ("Host URL is empty", "آدرس سرور مشخص نشده است", "主机 URL 为空", "La URL del host está vacía", "Host-URL ist leer", "L'URL de l'hôte est vide", "URL хоста не указан"),
    ("API key not set", "کلید API تنظیم نشده است", "未设置 API 密钥", "Clave API no configurada", "API-Schlüssel nicht festgelegt", "Clé API non définie", "API-ключ не задан"),
    ("No connection to service", "عدم ارتباط با سرویس", "无法连接到服务", "Sin conexión al servicio", "Keine Verbindung zum Dienst", "Pas de connexion au service", "Нет подключения к сервису"),
    ("Invalid request payload", "ساختار درخواست نامعتبر است", "请求负载无效", "Carga de solicitud no válida", "Ungültige Anfrage-Nutzlast", "Charge utile de requête invalide", "Недопустимые данные запроса"),
    ("Invalid or missing API key", "کلید API نامعتبر یا وارد نشده است", "API 密钥无效或缺失", "Clave API inválida o faltante", "Ungültiger oder fehlender API-Schlüssel", "Clé API invalide ou manquante", "Неверный или отсутствующий API-ключ"),
    ("Quota exhausted, add funds", "سهمیه تمام شده است؛ اعتبار را شارژ کنید", "配额已用尽，请充值", "Cuota agotada, añade fondos", "Kontingent erschöpft, Guthaben aufladen", "Quota épuisé, ajoutez des fonds", "Квота исчерпана, пополните баланс"),
    ("Access denied or quota exhausted", "دسترسی رد شد یا سهمیه تمام شده است", "访问被拒绝或配额已用尽", "Acceso denegado o cuota agotada", "Zugriff verweigert oder Kontingent erschöpft", "Accès refusé ou quota épuisé", "Доступ запрещён или квота исчерпана"),
    ("Endpoint not found", "آدرس اندپوینت یافت نشد", "未找到端点", "Endpoint no encontrado", "Endpunkt nicht gefunden", "Point de terminaison introuvable", "Конечная точка не найдена"),
    ("Request timeout", "زمان درخواست به پایان رسید", "请求超时", "Tiempo de espera agotado", "Zeitüberschreitung der Anfrage", "Délai de la requête dépassé", "Время ожидания запроса истекло"),
    ("Rate limit exceeded, retry later", "محدودیت نرخ درخواست؛ بعداً تلاش کنید", "超出速率限制，请稍后重试", "Límite de frecuencia superado, inténtalo más tarde", "Ratenlimit überschritten, später erneut versuchen", "Limite de débit dépassée, réessayez plus tard", "Превышен лимит запросов, повторите позже"),
    ("Internal server error", "خطای داخلی سرور", "服务器内部错误", "Error interno del servidor", "Interner Serverfehler", "Erreur interne du serveur", "Внутренняя ошибка сервера"),
    ("Bad gateway", "خطای دروازه (Bad Gateway)", "网关错误", "Puerta de enlace incorrecta", "Bad Gateway", "Passerelle incorrecte", "Ошибка шлюза"),
    ("Service unavailable, try later", "سرویس در دسترس نیست؛ بعداً تلاش کنید", "服务不可用，请稍后再试", "Servicio no disponible, inténtalo más tarde", "Dienst nicht verfügbar, später versuchen", "Service indisponible, réessayez plus tard", "Сервис недоступен, повторите позже"),
    ("Gateway timeout", "زمان انتظار دروازه به پایان رسید", "网关超时", "Tiempo de espera de puerta de enlace", "Gateway-Zeitüberschreitung", "Délai de la passerelle dépassé", "Время ожидания шлюза истекло"),
    ("Unexpected error", "خطای غیرمنتظره", "意外错误", "Error inesperado", "Unerwarteter Fehler", "Erreur inattendue", "Непредвиденная ошибка"),
    ("Create New Project", "ساخت پروژه جدید", "创建新项目", "Crear nuevo proyecto", "Neues Projekt erstellen", "Créer un nouveau projet", "Создать новый проект"),
    ("Project Name", "نام پروژه", "项目名称", "Nombre del proyecto", "Projektname", "Nom du projet", "Название проекта"),
    ("Project Folder (Optional)", "پوشه پروژه (اختیاری)", "项目文件夹（可选）", "Carpeta del proyecto (opcional)", "Projektordner (optional)", "Dossier du projet (optionnel)", "Папка проекта (необязательно)"),
    ("Default workspace folder", "پوشه پیش‌فرض برنامه", "默认工作区文件夹", "Carpeta de trabajo predeterminada", "Standard-Arbeitsbereichsordner", "Dossier d'espace de travail par défaut", "Папка рабочей области по умолчанию"),
    ("Choose Folder", "انتخاب پوشه", "选择文件夹", "Elegir carpeta", "Ordner wählen", "Choisir un dossier", "Выбрать папку"),
    ("Leave empty to create inside the default workspace, or choose an existing folder on your drive to link it as an independent project.", "در صورت خالی گذاشتن، پروژه در پوشه پیش‌فرض ساخته می‌شود؛ یا یک پوشه موجود از درایو انتخاب کنید تا به عنوان پروژه مستقل متصل شود.", "留空将在默认工作区中创建，或选择磁盘上的现有文件夹作为独立项目链接。", "Déjalo vacío para crear en el espacio de trabajo predeterminado, o elige una carpeta existente en tu disco para vincularla como proyecto independiente.", "Leer lassen, um im Standard-Arbeitsbereich zu erstellen, oder einen vorhandenen Ordner auf dem Laufwerk als eigenständiges Projekt verknüpfen.", "Laissez vide pour créer dans l'espace par défaut, ou choisissez un dossier existant sur votre disque pour le lier comme projet indépendant.", "Оставьте пустым для создания в рабочей области по умолчанию или выберите существующую папку на диске как независимый проект."),
    ("External", "مستقل", "独立", "Externo", "Extern", "Externe", "Внешняя"),
    ("Force Semantic Search is enabled for this project", "جستجوی معنایی اجباری برای این پروژه فعال است", "此项目已启用强制语义搜索", "La búsqueda semántica forzada está activada para este proyecto", "Erzwungene semantische Suche ist für dieses Projekt aktiviert", "La recherche sémantique forcée est activée pour ce projet", "Для этого проекта включён принудительный семантический поиск"),
    ("Please enter a project name", "لطفاً نام پروژه را وارد کنید", "请输入项目名称", "Por favor, introduce un nombre de proyecto", "Bitte geben Sie einen Projektnamen ein", "Veuillez saisir un nom de projet", "Введите название проекта"),
    ("Selected folder does not exist or is not a directory", "پوشه انتخاب‌شده وجود ندارد یا معتبر نیست", "所选文件夹不存在或不是目录", "La carpeta seleccionada no existe o no es un directorio", "Der ausgewählte Ordner existiert nicht oder ist kein Verzeichnis", "Le dossier sélectionné n'existe pas ou n'est pas un répertoire", "Выбранная папка не существует или не является каталогом"),
    ("Add existing folder", "افزودن پوشه موجود", "添加现有文件夹", "Añadir carpeta existente", "Vorhandenen Ordner hinzufügen", "Ajouter un dossier existant", "Добавить существующую папку"),
    ("Choose folder", "انتخاب پوشه", "选择文件夹", "Elegir carpeta", "Ordner wählen", "Choisir un dossier", "Выбрать папку"),
    ("Enter a project name and click Create to create it in the default workspace, or choose an existing folder to link it directly by its folder name.", "نام پروژه را وارد کرده و ایجاد را بزنید تا در پوشه پیش‌فرض ساخته شود، یا یک پوشه موجود را انتخاب کنید تا مستقیماً با همان نام متصل شود.", "输入项目名称并点击创建以在默认工作区中创建，或选择一个现有文件夹直接以其名称链接。", "Introduce un nombre de proyecto y pulsa Crear para crearlo en el espacio predeterminado, o elige una carpeta existente para vincularla directamente.", "Geben Sie einen Projektnamen ein und klicken Sie auf Erstellen, um ihn im Standard-Arbeitsbereich zu erstellen, oder wählen Sie einen vorhandenen Ordner.", "Entrez un nom de projet et cliquez sur Créer pour le créer dans l'espace par défaut, ou choisissez un dossier existant.", "Введите название проекта и нажмите Создать, чтобы создать его в рабочей области по умолчанию, или выберите существующую папку."),
    ("This folder cannot be used as a project (system, read-only, or protected Decia directory).", "امکان استفاده از این پوشه به عنوان پروژه وجود ندارد (پوشه سیستمی، فقط‌خواندنی یا دایرکتوری محافظت‌شده دشیا).", "无法将此文件夹用作项目（系统、只读或受保护的 Decia 目录）。", "Esta carpeta no se puede usar como proyecto (sistema, solo lectura o directorio protegido de Decia).", "Dieser Ordner kann nicht als Projekt verwendet werden (System-, schreibgeschützter oder geschützter Decia-Ordner).", "Ce dossier ne peut pas être utilisé comme projet (dossier système, lecture seule ou protégé par Decia).", "Эту папку нельзя использовать как проект (системная, только для чтения или защищённая папка Decia)."),
    ("Add to spare", "افزودن به مدل‌های زاپاس", "添加到备用模型", "Añadir a modelos de respaldo", "Zu Ersatzmodellen hinzufügen", "Ajouter aux modèles de secours", "Добавить в запасные"),
    ("Spare model added", "به مدل‌های زاپاس اضافه شد", "已添加到备用模型", "Modelo de respaldo añadido", "Ersatzmodell hinzugefügt", "Modèle de secours ajouté", "Запасная модель добавлена"),
    ("Search sessions…", "جستجوی سشن‌ها…", "搜索会话…", "Buscar sesiones…", "Sitzungen suchen…", "Rechercher des sessions…", "Поиск сессий…"),
    ("No archived sessions", "هیچ سشن آرشیوشده‌ای نیست", "没有已归档的会话", "No hay sesiones archivadas", "Keine archivierten Sitzungen", "Aucune session archivée", "Нет архивных сессий"),
    ("No matching sessions", "سشنی با این عبارت پیدا نشد", "未找到匹配的会话", "No hay sesiones coincidentes", "Keine passenden Sitzungen", "Aucune session correspondante", "Нет подходящих сессий"),
    ("Failed: ", "خطای اتصال: ", "失败：", "Error: ", "Fehlgeschlagen: ", "Échec : ", "Ошибка: "),
    ("This session has no messages to export.", "این سشن پیامی برای خروجی ندارد.", "此会话没有可导出的消息。", "Esta sesión no tiene mensajes para exportar.", "Diese Sitzung hat keine Nachrichten zum Exportieren.", "Cette session n'a aucun message à exporter.", "В этой сессии нет сообщений для экспорта."),
    ("Compact Summary", "خلاصه فشرده‌سازی", "压缩摘要", "Resumen compacto", "Kompakte Zusammenfassung", "Résumé compact", "Краткая сводка"),
    ("User", "کاربر", "用户", "Usuario", "Benutzer", "Utilisateur", "Пользователь"),
    ("Markdown file saved", "فایل Markdown با موفقیت ذخیره شد", "Markdown 文件已保存", "Archivo Markdown guardado", "Markdown-Datei gespeichert", "Fichier Markdown enregistré", "Файл Markdown сохранён"),
    ("PDF file saved", "فایل PDF با موفقیت ذخیره شد", "PDF 文件已保存", "Archivo PDF guardado", "PDF-Datei gespeichert", "Fichier PDF enregistré", "Файл PDF сохранён"),
    ("Copy session name", "کپی نام سشن", "复制会话名称", "Copiar nombre de sesión", "Sitzungsnamen kopieren", "Copier le nom de session", "Копировать название сессии"),
    ("Session name copied", "نام سشن کپی شد", "已复制会话名称", "Nombre de sesión copiado", "Sitzungsname kopiert", "Nom de session copié", "Название сессии скопировано"),
    ("Copy session ID", "کپی شناسه سشن", "复制会话 ID", "Copiar ID de sesión", "Sitzungs-ID kopieren", "Copier l'ID de session", "Копировать ID сессии"),
    ("Session ID copied", "شناسه سشن کپی شد", "已复制会话 ID", "ID de sesión copiado", "Sitzungs-ID kopiert", "ID de session copié", "ID сессии скопирован"),
    ("Drop .zip file or folder here", "فایل zip یا فولدر را اینجا دراپ کنید", "将 .zip 文件或文件夹拖放到此处", "Suelta un archivo .zip o carpeta aquí", ".zip-Datei oder Ordner hier ablegen", "Déposez un fichier .zip ou un dossier ici", "Перетащите .zip файл или папку сюда"),
    ("Import an existing skill package (.zip archive or folder containing SKILL.md). Encrypted ZIP archives are also supported.", "یک بسته اسکیل آماده (فایل zip یا پوشه حاوی SKILL.md) را وارد کنید. فایل‌های zip رمزدار نیز پشتیبانی می‌شوند.", "导入现有技能包（包含 SKILL.md 的 .zip 压缩包或文件夹）。也支持加密的 ZIP 压缩包。", "Importa un paquete de skill existente (archivo .zip o carpeta con SKILL.md). También se admiten archivos ZIP cifrados.", "Importieren Sie ein vorhandenes Skill-Paket (.zip-Archiv oder Ordner mit SKILL.md). Verschlüsselte ZIP-Archive werden ebenfalls unterstützt.", "Importez un paquet de skill existant (archive .zip ou dossier contenant SKILL.md). Les archives ZIP chiffrées sont également prises en charge.", "Импортируйте готовый пакет навыка (.zip-архив или папку с SKILL.md). Зашифрованные ZIP-архивы также поддерживаются."),
    ("Recommended", "پیشنهادی", "推荐", "Recomendado", "Empfohlen", "Recommandé", "Рекомендуемые"),
    ("Manual Add", "افزودن دستی", "手动添加", "Añadir manualmente", "Manuell hinzufügen", "Ajout manuel", "Добавить вручную"),
    ("Download", "دانلود", "下载", "Descargar", "Herunterladen", "Télécharger", "Скачать"),
    ("Update", "آپدیت", "更新", "Actualizar", "Aktualisieren", "Mettre à jour", "Обновить"),
    ("Uninstall", "حذف", "卸载", "Desinstalar", "Deinstallieren", "Désinstaller", "Удалить"),
    ("Checking for updates...", "در حال بررسی آپدیت...", "正在检查更新...", "Buscando actualizaciones...", "Suche nach Updates...", "Vérification des mises à jour...", "Проверка обновлений..."),
    ("Downloading...", "در حال دانلود...", "正在下载...", "Descargando...", "Wird heruntergeladen...", "Téléchargement...", "Загрузка..."),
    ("Edit session name", "ویرایش نام سشن", "编辑会话名称", "Editar nombre de sesión", "Sitzungsnamen bearbeiten", "Modifier le nom de session", "Изменить название сессии"),
    ("Installed", "موجود", "已安装", "Instalado", "Installiert", "Installé", "Установлено"),
    ("Calculating...", "در حال محاسبه...", "计算中...", "Calculando...", "Berechne...", "Calcul...", "Вычисление..."),
    ("Unavailable", "در دسترس نیست", "不可用", "No disponible", "Nicht verfügbar", "Indisponible", "Недоступно"),
    ("Internal Browser", "مرورگر داخلی", "内置浏览器", "Navegador interno", "Interner Browser", "Navigateur interne", "Встроенный браузер"),
    ("External Browser", "مرورگر خارجی", "外部浏览器", "Navegador externo", "Externer Browser", "Navigateur externe", "Внешний браузер"),
    ("Open Link", "باز کردن پیوند", "打开链接", "Abrir enlace", "Link öffnen", "Ouvrir le lien", "Открыть ссылку"),
    ("Open in Explorer", "نمایش در پوشه", "在资源管理器中打开", "Abrir en el Explorador", "Im Explorer öffnen", "Ouvrir dans l'Explorateur", "Открыть в Проводнике"),
    ("Copy Path", "کپی مسیر فایل", "复制路径", "Copiar ruta", "Pfad kopieren", "Copier le chemin", "Копировать путь"),
    ("Path copied to clipboard", "مسیر فایل کپی شد", "路径已复制到剪贴板", "Ruta copiada al portapapeles", "Pfad in die Zwischenablage kopiert", "Chemin copié dans le presse-papiers", "Путь скопирован в буфер"),
    ("Folder path copied to clipboard", "مسیر پوشه کپی شد", "文件夹路径已复制到剪贴板", "Ruta de carpeta copiada", "Ordnerpfad kopiert", "Chemin du dossier copié", "Путь к папке скопирован"),
    ("Copy Command", "کپی دستور", "复制命令", "Copiar comando", "Befehl kopieren", "Copier la commande", "Копировать команду"),
    ("Command copied to clipboard", "دستور کپی شد", "命令已复制到剪贴板", "Comando copiado al portapapeles", "Befehl in die Zwischenablage kopiert", "Commande copiée dans le presse-papiers", "Команда скопирована в буфер"),
    ("Copy All", "کپی همه", "全部复制", "Copiar todo", "Alles kopieren", "Tout copier", "Копировать всё"),
    ("Cut", "برش", "剪切", "Cortar", "Ausschneiden", "Couper", "Вырезать"),
    ("Paste", "جای‌گذاری", "粘贴", "Pegar", "Einfügen", "Coller", "Вставить"),
    ("Compact session context & free up token space", "فشرده‌سازی سوابق کانتکست و آزادسازی حافظه", "压缩会话上下文并释放 Token 空间", "Compactar contexto y liberar tokens", "Sitzungskontext komprimieren & Token sparen", "Compacter le contexte et libérer des jetons", "Сжать контекст и освободить токены"),
    ("Create a new fresh chat session", "شروع سشن گفتگوی جدید و تازه", "创建全新的聊天会话", "Crear una nueva sesión de chat", "Neue Chat-Sitzung erstellen", "Créer une nouvelle session de chat", "Создать новую сессию чата"),
    ("Clear messages in current session", "پاکسازی پیام‌های سشن فعلی", "清除当前会话中的消息", "Borrar mensajes de la sesión actual", "Nachrichten der aktuellen Sitzung löschen", "Effacer les messages de la session", "Очистить сообщения текущей сессии"),
    ("Archive this session (read-only mode)", "آرشیو کردن این سشن (حالت فقط‌خواندنی)", "归档此会话（只读模式）", "Archivar esta sesión (solo lectura)", "Diese Sitzung archivieren (Schreibschutz)", "Archiver cette session (lecture seule)", "Архивировать сессию (только чтение)"),
    ("Inspect Git status or commit changes", "بررسی وضعیت مخزن گیت یا ثبت کامیت", "检查 Git 状态或提交更改", "Ver estado de Git o confirmar cambios", "Git-Status prüfen oder Änderungen committen", "Voir le statut Git ou valider les changements", "Проверить статус Git или закоммитить"),
    ("Search in conversation messages", "جستجو در پیام‌های گفتگوی جاری", "搜索对话消息", "Buscar en los mensajes", "In Nachrichten suchen", "Rechercher dans les messages", "Поиск по сообщениям диалога"),
    ("Open agent configuration & settings", "باز کردن پنجره تنظیمات ایجنت", "打开智能体配置与设置", "Abrir configuración del agente", "Agenten-Einstellungen öffnen", "Ouvrir les paramètres de l'agent", "Открыть настройки агента"),
    ("Auto-heal & verify project build / tests", "خودترمیمی و بررسی خودکار کامپایل و تست‌های پروژه", "自愈并验证项目构建/测试", "Autocurar y verificar compilación y pruebas", "Projekt-Build/-Tests prüfen & reparieren", "Auto-réparer et vérifier compilation/tests", "Проверить и восстановить сборку/тесты"),
    ("Semantic & structural code search via BM25", "جستجوی معنایی و ساختاری در کدهای پروژه", "通过 BM25 进行语义与结构化代码搜索", "Búsqueda semántica y estructural con BM25", "Semantische & strukturelle Codesuche (BM25)", "Recherche sémantique et structurelle via BM25", "Семантический и структурный поиск (BM25)"),
    ("Display available slash commands", "نمایش لیست دستورات اسلش و راهنما", "显示可用的斜杠命令", "Mostrar comandos slash disponibles", "Verfügbare Slash-Befehle anzeigen", "Afficher les commandes slash disponibles", "Показать доступные слэш-команды"),
    ("Open or toggle Terminal & Monitored Processes", "باز کردن یا بستن ترمینال و فرآیندها", "打开或切换终端与进程监控", "Abrir o alternar terminal y procesos", "Terminal & Prozesse öffnen/umschalten", "Ouvrir ou basculer le terminal et les processus", "Открыть или скрыть терминал и процессы"),
    ("Open or toggle Scheduled Automations", "باز کردن یا بستن اتوماسیون‌های زمان‌بندی‌شده", "打开或切换定时自动化任务", "Abrir o alternar automatizaciones programadas", "Geplante Automatisierungen öffnen/umschalten", "Ouvrir ou basculer les automatisations planifiées", "Открыть или скрыть планировщик автоматизаций"),
    ("Open or toggle Mind & Memory drawer", "باز کردن یا بستن کشوی ذهن و حافظه", "打开或切换思维与记忆抽屉", "Abrir o alternar panel de Mente y Memoria", "Mind- & Memory-Bereich öffnen/umschalten", "Ouvrir ou basculer le panneau Esprit & Mémoire", "Открыть или скрыть панель памяти и правил"),
    ("Open or toggle built-in Browser drawer", "باز کردن یا بستن کشوی مرورگر داخلی", "打开或切换内置浏览器抽屉", "Abrir o alternar navegador integrado", "Integrierten Browser öffnen/umschalten", "Ouvrir ou basculer le navigateur intégré", "Открыть или скрыть встроенный браузер"),
    ("Export current session as PDF or Markdown", "خروجی گرفتن از سشن فعلی با فرمت PDF یا Markdown", "将当前会话导出为 PDF 或 Markdown", "Exportar sesión actual como PDF o Markdown", "Aktuelle Sitzung als PDF oder Markdown exportieren", "Exporter la session en PDF ou Markdown", "Экспортировать текущую сессию в PDF или Markdown"),
    ("Toggle / Close Settings (or close active modal)", "باز کردن / بستن تنظیمات (یا بستن پنجره‌های فعال)", "打开/关闭设置（或关闭当前弹窗）", "Abrir/cerrar ajustes (o modal activo)", "Einstellungen umschalten (oder Dialog schließen)", "Ouvrir/fermer les paramètres (ou modale)", "Открыть/закрыть настройки (или окно)"),
    ("Toggle Sessions list (when outside message editor)", "باز کردن / بستن فهرست سشن‌ها (در صورت عدم تایپ)", "切换会话列表（在输入框外）", "Alternar lista de sesiones", "Sitzungsliste umschalten", "Basculer la liste des sessions", "Переключить список сессий"),
    ("Toggle Terminal & Monitored Processes", "باز کردن / بستن ترمینال و فرآیندها", "切换终端与进程监控", "Alternar terminal y procesos", "Terminal & Prozesse umschalten", "Basculer terminal et processus", "Переключить терминал и процессы"),
    ("Toggle Scheduled Automations drawer", "باز کردن / بستن کشوی اتوماسیون‌های زمان‌بندی‌شده", "切换定时自动化任务抽屉", "Alternar panel de automatizaciones", "Automatisierungsbereich umschalten", "Basculer le panneau d'automatisations", "Переключить панель автоматизаций"),
    ("Search messages in current session", "جستجو در پیام‌های سشن فعلی", "搜索当前会话中的消息", "Buscar mensajes en la sesión actual", "Nachrichten in aktueller Sitzung suchen", "Rechercher dans la session actuelle", "Поиск сообщений в текущей сессии"),
    ("Toggle Project Management drawer", "باز کردن / بستن پنجره مدیریت پروژه", "切换项目管理面板", "Alternar panel de gestión de proyecto", "Projektverwaltung umschalten", "Basculer la gestion de projet", "Переключить управление проектом"),
    ("Hold Ctrl to preview button shortcuts", "نگه داشتن Ctrl برای نمایش راهنمای کلید میانبر دکمه‌ها", "按住 Ctrl 预览按钮快捷键", "Mantén Ctrl para ver atajos de botones", "Strg gedrückt halten für Tasten-Hinweise", "Maintenir Ctrl pour voir les raccourcis", "Удерживайте Ctrl для подсказок клавиш"),
    ("Send message (in compose editor)", "ارسال پیام (در کادر گفتگو)", "发送消息（在输入编辑器中）", "Enviar mensaje (en el editor)", "Nachricht senden (im Eingabefeld)", "Envoyer le message (dans l'éditeur)", "Отправить сообщение (в редакторе)"),
    ("Insert new line (in compose editor)", "رفتن به خط جدید (در کادر گفتگو)", "换行（在输入编辑器中）", "Insertar nueva línea (en el editor)", "Neue Zeile einfügen (im Eingabefeld)", "Insérer une nouvelle ligne (dans l'éditeur)", "Перенос строки (в редакторе)"),
    ("BGE Base v1.5 (Strongest)", "BGE Base v1.5 (قوی‌ترین)", "BGE Base v1.5（最强）", "BGE Base v1.5 (Más potente)", "BGE Base v1.5 (Stärkstes)", "BGE Base v1.5 (Le plus puissant)", "BGE Base v1.5 (Самая точная)"),
    ("768-dim · Highest conceptual accuracy", "۷۶۸ بُعدی · بالاترین دقت مفهومی", "768 维 · 最高概念准确度", "768 dim. · Máxima precisión conceptual", "768-Dim · Höchste konzeptionelle Genauigkeit", "768 dim. · Précision conceptuelle maximale", "768-dim · Максимальная точность"),
    ("BGE Small v1.5 (Balanced)", "BGE Small v1.5 (متعادل)", "BGE Small v1.5（均衡）", "BGE Small v1.5 (Equilibrado)", "BGE Small v1.5 (Ausgewogen)", "BGE Small v1.5 (Équilibré)", "BGE Small v1.5 (Сбалансированная)"),
    ("384-dim · Great speed & accuracy balance", "۳۸۴ بُعدی · تعادل عالی بین سرعت و دقت", "384 维 · 速度与精度完美平衡", "384 dim. · Gran equilibrio velocidad/precisión", "384-Dim · Optimales Tempo-Genauigkeits-Verhältnis", "384 dim. · Bon équilibre vitesse/précision", "384-dim · Баланс скорости и точности"),
    ("MiniLM L6 v2 (Lightest)", "MiniLM L6 v2 (سبک‌ترین)", "MiniLM L6 v2（最轻）", "MiniLM L6 v2 (Más ligero)", "MiniLM L6 v2 (Leichtestes)", "MiniLM L6 v2 (Le plus léger)", "MiniLM L6 v2 (Самая лёгкая)"),
    ("384-dim · Ultra-fast & minimal footprint", "۳۸۴ بُعدی · فوق‌العاده سریع و کم‌حجم", "384 维 · 超快且极低占用", "384 dim. · Ultrarrápido y mínimo consumo", "384-Dim · Ultraschnell & minimaler Speicher", "384 dim. · Ultra-rapide et empreinte minimale", "384-dim · Сверхбыстрая и компактная"),
    ("Shortcut or restricted file formats cannot be attached: {files}", "فایل‌های با فرمت غیرمجاز یا شورت‌کات پیوست نشدند: {files}", "无法附加快捷方式或受限格式文件：{files}", "No se pueden adjuntar accesos directos o formatos restringidos: {files}", "Verknüpfungen oder eingeschränkte Formate nicht anhängbar: {files}", "Impossible de joindre ces raccourcis ou formats : {files}", "Нельзя прикрепить ярлыки или запрещённые форматы: {files}"),
    ("Enter name and command first", "ابتدا نام و دستور اجرایی را وارد کنید", "请先输入名称和命令", "Introduce primero nombre y comando", "Zuerst Name und Befehl eingeben", "Saisissez d'abord le nom et la commande", "Сначала введите имя и команду"),
    ("Enter name and URL first", "ابتدا نام و آدرس URL را وارد کنید", "请先输入名称和 URL", "Introduce primero nombre y URL", "Zuerst Name und URL eingeben", "Saisissez d'abord le nom et l'URL", "Сначала введите имя и URL"),
    ("Please fill name and command first", "لطفاً ابتدا نام و دستور اجرایی سرور را وارد کنید", "请先填写名称和执行命令", "Completa primero nombre y comando", "Bitte zuerst Name und Befehl ausfüllen", "Veuillez d'abord remplir le nom et la commande", "Пожалуйста, сначала укажите имя и команду"),
    ("Please fill name and URL first", "لطفاً ابتدا نام و آدرس URL سرور را وارد کنید", "请先填写名称和 URL", "Completa primero nombre y URL", "Bitte zuerst Name und URL ausfüllen", "Veuillez d'abord remplir le nom et l'URL", "Пожалуйста, сначала укажите имя и URL"),
    ("MCP server enabled & saved", "سرور MCP فعال و ذخیره شد", "MCP 服务器已启用并保存", "Servidor MCP activado y guardado", "MCP-Server aktiviert & gespeichert", "Serveur MCP activé et enregistré", "MCP-сервер включён и сохранён"),
    ("MCP server disabled & saved", "سرور MCP غیرفعال و ذخیره شد", "MCP 服务器已禁用并保存", "Servidor MCP desactivado y guardado", "MCP-Server deaktiviert & gespeichert", "Serveur MCP désactivé et enregistré", "MCP-сервер отключён и сохранён"),
    ("Enable / disable server", "فعال / غیرفعال‌سازی سرور", "启用/禁用服务器", "Activar / desactivar servidor", "Server aktivieren / deaktivieren", "Activer / désactiver le serveur", "Включить / отключить сервер"),
    ("Failed to open directory: {err}", "خطا در باز کردن پوشه: {err}", "打开目录失败：{err}", "Error al abrir la carpeta: {err}", "Ordner konnte nicht geöffnet werden: {err}", "Échec d'ouverture du dossier : {err}", "Не удалось открыть папку: {err}"),
    ("{sec}s", "{sec} ثانیه", "{sec} 秒", "{sec}s", "{sec}s", "{sec}s", "{sec}с"),
    ("{min}m {sec}s", "{min} دقیقه و {sec} ثانیه", "{min} 分 {sec} 秒", "{min}m {sec}s", "{min}m {sec}s", "{min}m {sec}s", "{min}м {sec}с"),
    ("{min}m", "{min} دقیقه", "{min} 分钟", "{min}m", "{min}m", "{min}m", "{min}м"),
    ("Session \"{title}\" finished in {dur}.", "سشن «{title}» در {dur} به پایان رسید.", "会话「{title}」已完成，耗时 {dur}。", "La sesión \"{title}\" finalizó en {dur}.", "Sitzung \"{title}\" in {dur} beendet.", "La session « {title} » s'est terminée en {dur}.", "Сессия «{title}» завершена за {dur}."),
    ("Finished in {dur}.", "پردازش در {dur} به پایان رسید.", "已完成，耗时 {dur}。", "Finalizado en {dur}.", "Beendet in {dur}.", "Terminé en {dur}.", "Завершено за {dur}."),
    ("Add Provider: {name}", "افزودن ارائه‌دهنده: {name}", "添加提供商：{name}", "Añadir proveedor: {name}", "Anbieter hinzufügen: {name}", "Ajouter le fournisseur : {name}", "Добавить провайдера: {name}"),
    ("Configure: {name}", "تنظیمات ارائه‌دهنده: {name}", "配置：{name}", "Configurar: {name}", "Konfigurieren: {name}", "Configurer : {name}", "Настроить: {name}"),
    ("Local server URL (default: {url}).", "آدرس سرور محلی (پیش‌فرض: {url}).", "本地服务器 URL（默认：{url}）。", "URL del servidor local (predeterminada: {url}).", "Lokale Server-URL (Standard: {url}).", "URL du serveur local (par défaut : {url}).", "URL локального сервера (по умолч.: {url})."),
    ("Base URL (Required)", "آدرس Base URL (ضروری)", "基础 URL（必填）", "URL base (obligatoria)", "Basis-URL (erforderlich)", "URL de base (requise)", "Базовый URL (обязательно)"),
    ("Custom Base URL (Optional)", "آدرس Base URL سفارشی (اختیاری)", "自定义基础 URL（可选）", "URL base personalizada (opcional)", "Benutzerdefinierte Basis-URL (optional)", "URL de base personnalisée (optionnelle)", "Свой базовый URL (необязательно)"),
    ("Enter your OpenAI-compatible Base URL.", "آدرس کامل Base URL سازگار با OpenAI را وارد کنید.", "输入兼容 OpenAI 的基础 URL。", "Introduce tu URL base compatible con OpenAI.", "OpenAI-kompatible Basis-URL eingeben.", "Saisissez votre URL de base compatible OpenAI.", "Введите OpenAI-совместимый базовый URL."),
    ("Leave empty to use the official provider endpoint.", "در صورت خالی ماندن از سرور رسمی ارائه‌دهنده استفاده می‌شود.", "留空将使用官方提供商端点。", "Déjalo vacío para usar el servidor oficial.", "Leer lassen für offiziellen Endpunkt.", "Laissez vide pour utiliser le serveur officiel.", "Оставьте пустым для официального сервера."),
    ("API Key (Required)", "کلید API (ضروری)", "API 密钥（必填）", "Clave API (obligatoria)", "API-Schlüssel (erforderlich)", "Clé API (requise)", "API-ключ (обязательно)"),
    ("API Key (Optional)", "کلید API (اختیاری)", "API 密钥（可选）", "Clave API (opcional)", "API-Schlüssel (optional)", "Clé API (optionnelle)", "API-ключ (необязательно)"),
    ("API Key", "کلید API", "API 密钥", "Clave API", "API-Schlüssel", "Clé API", "API-ключ"),
    ("{name} provider added successfully", "ارائه‌دهنده {name} با موفقیت اضافه شد", "已成功添加提供商 {name}", "Proveedor {name} añadido correctamente", "Anbieter {name} erfolgreich hinzugefügt", "Fournisseur {name} ajouté avec succès", "Провайдер {name} успешно добавлен"),
    ("{name} settings updated", "تنظیمات {name} ذخیره شد", "{name} 设置已更新", "Ajustes de {name} actualizados", "Einstellungen für {name} aktualisiert", "Paramètres de {name} mis à jour", "Настройки {name} обновлены"),
    ("Show more ({shown} of {total})", "نمایش بیشتر ({shown} از {total})", "显示更多（{shown}/{total}）", "Mostrar más ({shown} de {total})", "Mehr anzeigen ({shown} von {total})", "Afficher plus ({shown} sur {total})", "Показать ещё ({shown} из {total})"),
    ("Search loaded models…", "جستجو در مدل‌های بارگذاری‌شده…", "搜索已加载的模型…", "Buscar modelos cargados…", "Geladene Modelle durchsuchen…", "Rechercher dans les modèles…", "Поиск загруженных моделей…"),
    ("Search models", "جستجوی مدل‌ها", "搜索模型", "Buscar modelos", "Modelle suchen", "Rechercher des modèles", "Поиск моделей"),
    ("Decision-capable", "مناسب تصمیم‌گیری", "支持决策", "Apto para decisiones", "Entscheidungsfähig", "Adapté à la décision", "Подходит для Decision"),
    ("Vision (Image input)", "بینایی (ورودی تصویر)", "视觉（图像输入）", "Visión (entrada de imagen)", "Vision (Bildeingabe)", "Vision (entrée image)", "Зрение (ввод изображений)"),
    ("Copy model name", "کپی نام مدل", "复制模型名称", "Copiar nombre del modelo", "Modellnamen kopieren", "Copier le nom du modèle", "Копировать имя модели"),
    ("Set as Speech", "تنظیم به‌عنوان Speech", "设为 Speech", "Establecer como Speech", "Als Speech festlegen", "Définir comme Speech", "Назначить Speech"),
    ("Set as Transcription", "تنظیم به‌عنوان Transcription", "设为 Transcription", "Establecer como Transcription", "Als Transcription festlegen", "Définir comme Transcription", "Назначить Transcription"),
    ("Model name copied", "نام مدل کپی شد", "已复制模型名称", "Nombre del modelo copiado", "Modellname kopiert", "Nom du modèle copié", "Имя модели скопировано"),
    ("Use as LLM", "استفاده به‌عنوان LLM", "用作 LLM", "Usar como LLM", "Als LLM verwenden", "Utiliser comme LLM", "Использовать как LLM"),
    ("Use as Decision", "استفاده به‌عنوان Decision", "用作 Decision", "Usar como Decision", "Als Decision verwenden", "Utiliser comme Decision", "Использовать как Decision"),
    ("Use as Advisor", "استفاده به‌عنوان Advisor", "用作 Advisor", "Usar como Advisor", "Als Advisor verwenden", "Utiliser comme Advisor", "Использовать как Advisor"),
    ("Use as Title Generator", "استفاده به‌عنوان Title Generator", "用作标题生成器", "Usar como Title Generator", "Als Title Generator verwenden", "Utiliser comme Title Generator", "Использовать для генерации заголовков"),
    ("Title Generator model updated", "مدل Title Generator به‌روزرسانی شد", "标题生成模型已更新", "Modelo de Title Generator actualizado", "Title-Generator-Modell aktualisiert", "Modèle Title Generator mis à jour", "Модель генератора заголовков обновлена"),
    ("No matching models", "مدل مطابقی یافت نشد", "未找到匹配的模型", "No hay modelos coincidentes", "Keine passenden Modelle", "Aucun modèle correspondant", "Подходящих моделей не найдено"),
    ("Running {tool}…", "در حال اجرای {tool}…", "正在运行 {tool}…", "Ejecutando {tool}…", "Führe {tool} aus…", "Exécution de {tool}…", "Выполнение {tool}…"),
    ("Done · {count} turns", "تکمیل ({count} گام)", "完成 · {count} 步", "Listo · {count} pasos", "Fertig · {count} Schritte", "Terminé · {count} étapes", "Готово · {count} шагов"),
    ("Decision engine error{err} — continuing with main LLM", "خطای مدل تصمیم‌گیر{err} — ادامه با مدل اصلی", "决策引擎错误{err}——继续使用主 LLM", "Error del motor de decisión{err} — continuando con LLM principal", "Fehler der Decision Engine{err} — fahre mit Haupt-LLM fort", "Erreur du moteur de décision{err} — poursuite avec le LLM principal", "Ошибка движка решений{err} — продолжение с основной LLM"),
    ("Writing code: {lines} lines ({kb} KB)…", "در حال نگارش کد: {lines} خط ({kb} KB)…", "正在编写代码：{lines} 行 ({kb} KB)…", "Escribiendo código: {lines} líneas ({kb} KB)…", "Schreibe Code: {lines} Zeilen ({kb} KB)…", "Écriture du code : {lines} lignes ({kb} Ko)…", "Написание кода: {lines} строк ({kb} КБ)…"),
    ("Code applied to file ({lines} lines)", "کد در فایل اعمال شد ({lines} خط)", "代码已写入文件（{lines} 行）", "Código aplicado al archivo ({lines} líneas)", "Code angewendet ({lines} Zeilen)", "Code appliqué au fichier ({lines} lignes)", "Код применён к файлу ({lines} строк)"),
    ("Code successfully applied to file ({lines} lines, {kb} KB)", "کد با موفقیت در فایل اعمال شد ({lines} خط، {kb} KB)", "代码已成功写入文件（{lines} 行，{kb} KB）", "Código aplicado correctamente ({lines} líneas, {kb} KB)", "Code erfolgreich angewendet ({lines} Zeilen, {kb} KB)", "Code appliqué avec succès ({lines} lignes, {kb} Ko)", "Код успешно применён ({lines} строк, {kb} КБ)"),
    ("Substep {step}…", "مرحله فرعی {step}…", "子步骤 {step}…", "Subpaso {step}…", "Teilschritt {step}…", "Sous-étape {step}…", "Подшаг {step}…"),
    ("Loop detector: stalled cycle halted to preserve tokens", "تشخیص چرخه تکراری و توقف هوشمند جهت جلوگیری از هدررفت توکن", "循环检测：已停止停滞循环以节省 Token", "Detector de bucles: ciclo detenido para ahorrar tokens", "Schleifenerkennung: Stillstand gestoppt, um Token zu sparen", "Détecteur de boucle : cycle arrêté pour économiser des jetons", "Детектор циклов: зацикливание остановлено для экономии токенов"),
    ("Consulting Advisor…", "در حال مشورت با Advisor…", "正在咨询 Advisor…", "Consultando Advisor…", "Frage Advisor…", "Consultation d'Advisor…", "Консультация с Advisor…"),
    ("Consulting Decision…", "در حال نظرسنجی از Decision…", "正在询问 Decision…", "Consultando Decision…", "Frage Decision…", "Consultation de Decision…", "Опрос Decision…"),
    ("Consulting Advisor ({num}/{max})…", "در حال مشورت با Advisor ({num}/{max})…", "正在咨询 Advisor ({num}/{max})…", "Consultando Advisor ({num}/{max})…", "Frage Advisor ({num}/{max})…", "Consultation d'Advisor ({num}/{max})…", "Консультация с Advisor ({num}/{max})…"),
    ("Consulting {mdl} ({num}/{max})…", "مشورت با {mdl} ({num}/{max})…", "正在咨询 {mdl} ({num}/{max})…", "Consultando {mdl} ({num}/{max})…", "Frage {mdl} ({num}/{max})…", "Consultation de {mdl} ({num}/{max})…", "Консультация {mdl} ({num}/{max})…"),
    ("Consulted {mdl} ({num}/{max})", "مشورت با {mdl} ({num}/{max})", "已咨询 {mdl} ({num}/{max})", "Consultado {mdl} ({num}/{max})", "{mdl} konsultiert ({num}/{max})", "{mdl} consulté ({num}/{max})", "Проконсультировано {mdl} ({num}/{max})"),
    ("Auto-healing: verifying build ({cmd})…", "بررسی خودکار بیلد ({cmd})…", "自愈：正在验证构建 ({cmd})…", "Autocuración: verificando compilación ({cmd})…", "Selbstheilung: prüfe Build ({cmd})…", "Auto-réparation : vérification ({cmd})…", "Автовосстановление: проверка сборки ({cmd})…"),
    ("Verifying project build: {cmd}", "بررسی بیلد پروژه: {cmd}", "正在验证项目构建：{cmd}", "Verificando compilación del proyecto: {cmd}", "Prüfe Projekt-Build: {cmd}", "Vérification de la compilation : {cmd}", "Проверка сборки проекта: {cmd}"),
    ("Auto-healing attempt {att}/{max}…", "اصلاح خودکار خطا (تلاش {att} از {max})…", "自愈尝试 {att}/{max}…", "Intento de autocuración {att}/{max}…", "Selbstheilungsversuch {att}/{max}…", "Tentative d'auto-réparation {att}/{max}…", "Попытка автоисправления {att}/{max}…"),
    ("Attempt {att} fixing build error {target}…", "تلاش {att} برای رفع خطا {target}…", "第 {att} 次尝试修复构建错误 {target}…", "Intento {att} corrigiendo error {target}…", "Versuch {att}: Behebe Build-Fehler {target}…", "Tentative {att} de correction {target}…", "Попытка {att} исправления ошибки {target}…"),
    ("Error resolved in attempt {att} — build verified.", "خطای کد در تلاش {att} برطرف شد و بیلد تأیید گردید.", "已在第 {att} 次尝试解决错误——构建通过。", "Error resuelto en el intento {att} — compilación verificada.", "Fehler in Versuch {att} behoben — Build bestätigt.", "Erreur résolue à la tentative {att} — compilation vérifiée.", "Ошибка исправлена с {att}-й попытки — сборка подтверждена."),
    ("Could not automatically resolve error after {att} attempts.", "پس از {att} تلاش، خطا همچنان برطرف نشد.", "尝试 {att} 次后仍未能自动解决错误。", "No se pudo resolver el error automáticamente tras {att} intentos.", "Fehler konnte nach {att} Versuchen nicht automatisch behoben werden.", "Impossible de résoudre l'erreur après {att} tentatives.", "Не удалось автоматически устранить ошибку после {att} попыток."),
    ("The model wants to use {name}, which is currently disabled. Enable it?", "مدل قصد استفاده از قابلیت {name} را دارد که غیرفعال است. مایل به فعالسازی هستید؟", "模型希望使用当前未启用的 {name} 功能，是否启用？", "El modelo quiere usar {name}, que está desactivado. ¿Activarlo?", "Das Modell möchte {name} verwenden (derzeit deaktiviert). Aktivieren?", "Le modèle souhaite utiliser {name}, actuellement désactivé. L'activer ?", "Модель запрашивает доступ к {name} (сейчас отключено). Включить?"),
    ("feature", "قابلیت سیستم", "功能", "función", "Funktion", "fonctionnalité", "функция"),
    ("Automation \"{name}\" is running in current session…", "اتوماسیون «{name}» در سشن فعلی در حال اجراست…", "自动化「{name}」正在当前会话中运行…", "La automatización \"{name}\" se está ejecutando en la sesión actual…", "Automatisierung \"{name}\" läuft in der aktuellen Sitzung…", "L'automatisation « {name} » est en cours dans la session actuelle…", "Автоматизация «{name}» выполняется в текущей сессии…"),
    ("Automation \"{name}\" is running in session [{id}]…", "اتوماسیون «{name}» در سشن [{id}] در حال اجراست…", "自动化「{name}」正在会话 [{id}] 中运行…", "La automatización \"{name}\" se está ejecutando en la sesión [{id}]…", "Automatisierung \"{name}\" läuft in Sitzung [{id}]…", "L'automatisation « {name} » est en cours dans la session [{id}]…", "Автоматизация «{name}» выполняется в сессии [{id}]…"),
    ("Agent Skills", "اسکیل‌های ایجنت (Skills)", "智能体技能 (Skills)", "Habilidades del agente (Skills)", "Agenten-Skills", "Compétences de l'agent (Skills)", "Навыки агента (Skills)"),
    ("Skills teach Decia reusable workflows via SKILL.md folders. Only enabled skill titles and short descriptions are sent in the system prompt; full instructions load on demand.", "اسکیل‌ها روش کارهای تخصصی را با پوشه‌های SKILL.md به دشیا آموزش می‌دهند. برای صرفه‌جویی در توکن، فقط نام و توضیح کوتاه اسکیل‌های فعال در System Prompt ارسال می‌شود و متن کامل در لحظه نیاز خوانده می‌شود.", "技能通过 SKILL.md 文件夹教导 Decia 可复用的工作流。为节省 Token，仅将已启用技能的名称和简短描述放入系统提示词，完整内容按需加载。", "Las habilidades enseñan flujos reutilizables mediante carpetas SKILL.md. Solo los títulos y descripciones cortas se envían en el prompt del sistema; el resto se carga bajo demanda.", "Skills vermitteln Decia wiederverwendbare Abläufe über SKILL.md-Ordner. Nur Titel und Kurzbeschreibungen aktiver Skills stehen im System-Prompt; Details werden bei Bedarf geladen.", "Les compétences enseignent à Decia des workflows réutilisables via des dossiers SKILL.md. Seuls les noms et courtes descriptions sont dans le prompt système ; le reste est chargé à la demande.", "Навыки обучают Decia рабочим процессам через папки SKILL.md. В системный промпт попадают только названия и краткие описания; полные инструкции загружаются по мере необходимости."),
    ("Skills Folder:", "پوشه اسکیل‌ها:", "技能目录：", "Carpeta de skills:", "Skills-Ordner:", "Dossier des skills :", "Папка навыков:"),
    ("Open Folder", "باز کردن پوشه", "打开文件夹", "Abrir carpeta", "Ordner öffnen", "Ouvrir le dossier", "Открыть папку"),
    ("Create Skill", "ساخت اسکیل جدید", "新建技能", "Crear skill", "Skill erstellen", "Créer une skill", "Создать навык"),
    ("Refresh", "بروزرسانی", "刷新", "Actualizar", "Aktualisieren", "Actualiser", "Обновить"),
    ("Skill Name", "نام اسکیل", "技能名称", "Nombre de la skill", "Skill-Name", "Nom de la skill", "Название навыка"),
    ("Short Description (used to decide when to load this skill)", "توضیح کوتاه (مدل بر اساس این متن تصمیم می‌گیرد چه زمانی اسکیل را بخواند)", "简短描述（模型据此决定何时加载该技能）", "Descripción breve (usada para decidir cuándo cargar esta skill)", "Kurzbeschreibung (entscheidet, wann der Skill geladen wird)", "Description courte (sert à décider quand charger cette skill)", "Краткое описание (определяет, когда загружать навык)"),
    ("Instructions (SKILL.md Markdown body)", "دستورالعمل‌ها (متن Markdown فایل SKILL.md)", "指令内容（SKILL.md Markdown 正文）", "Instrucciones (cuerpo Markdown de SKILL.md)", "Anweisungen (SKILL.md Markdown-Inhalt)", "Instructions (contenu Markdown de SKILL.md)", "Инструкции (содержимое Markdown файла SKILL.md)"),
    ("Cancel", "انصراف", "取消", "Cancelar", "Abbrechen", "Annuler", "Отмена"),
    ("Save Skill", "ذخیره اسکیل", "保存技能", "Guardar skill", "Skill speichern", "Enregistrer", "Сохранить"),
    ("No skills found in the skills folder yet. Drop a skill folder containing SKILL.md here or click Create Skill.", "هنوز اسکیلی در پوشه skills نیست. یک پوشه حاوی فایل SKILL.md داخل آن قرار دهید یا «ساخت اسکیل جدید» را بزنید.", "技能目录中暂无技能。请将包含 SKILL.md 的文件夹放入其中，或点击“新建技能”。", "Aún no hay skills en la carpeta. Coloca una carpeta con SKILL.md aquí o haz clic en Crear skill.", "Noch keine Skills im Ordner. Lege einen Ordner mit SKILL.md ab oder klicke auf Skill erstellen.", "Aucune skill trouvée. Déposez un dossier contenant SKILL.md ici ou cliquez sur Créer une skill.", "Навыков пока нет. Поместите папку с SKILL.md или нажмите «Создать навык»."),
    ("Edit", "ویرایش", "编辑", "Editar", "Bearbeiten", "Modifier", "Изменить"),
    ("Built-in", "داخلی", "内置", "Integrada", "Integriert", "Intégrée", "Встроенный"),
    ("Delete", "حذف", "删除", "Eliminar", "Löschen", "Supprimer", "Удалить"),
    ("Confirm delete?", "تأیید حذف؟", "确认删除？", "¿Confirmar eliminación?", "Löschen bestätigen?", "Confirmer la suppression ?", "Удалить?"),
    ("Skill saved", "اسکیل ذخیره شد", "技能已保存", "Skill guardada", "Skill gespeichert", "Skill enregistrée", "Навык сохранён"),
    ("Skill deleted", "اسکیل حذف شد", "技能已删除", "Skill eliminada", "Skill gelöscht", "Skill supprimée", "Навык удалён"),
    ("Skill enabled", "اسکیل فعال شد", "技能已启用", "Skill activada", "Skill aktiviert", "Skill activée", "Навык включён"),
    ("Skill disabled", "اسکیل غیرفعال شد", "技能已禁用", "Skill desactivada", "Skill deaktiviert", "Skill désactivée", "Навык отключён"),
    ("Skill name is required", "نام اسکیل الزامی است", "技能名称不能为空", "El nombre de la skill es obligatorio", "Skill-Name ist erforderlich", "Le nom de la skill est requis", "Укажите название навыка"),
    ("Add Skill", "افزودن اسکیل", "添加技能", "Añadir skill", "Skill hinzufügen", "Ajouter une skill", "Добавить навык"),
    ("Drop a .zip archive or skill folder containing SKILL.md here", "فایل .zip یا پوشه اسکیل حاوی SKILL.md را اینجا بکشید و رها کنید", "将包含 SKILL.md 的 .zip 压缩包或技能文件夹拖放到此处", "Arrastra aquí un archivo .zip o una carpeta con SKILL.md", "Ziehe ein .zip-Archiv oder einen Skill-Ordner mit SKILL.md hierher", "Déposez une archive .zip ou un dossier contenant SKILL.md ici", "Перетащите сюда .zip-архив или папку с SKILL.md"),
    ("Select .zip File", "انتخاب فایل .zip", "选择 .zip 文件", "Seleccionar archivo .zip", ".zip-Datei wählen", "Choisir un fichier .zip", "Выбрать .zip файл"),
    ("Archive Password", "رمز فایل زیپ", "压缩包密码", "Contraseña del archivo", "Archiv-Passwort", "Mot de passe de l'archive", "Пароль архива"),
    ("This ZIP archive is password-protected. Enter the password to extract it.", "این فایل زیپ رمزگذاری شده است. برای استخراج، رمز آن را وارد کنید.", "此 ZIP 压缩包受密码保护。请输入密码以解压。", "Este archivo ZIP está protegido con contraseña. Introdúcela para extraerlo.", "Dieses ZIP-Archiv ist passwortgeschützt. Gib das Passwort ein.", "Cette archive ZIP est protégée par mot de passe. Saisissez-le.", "Архив защищён паролем. Введите пароль для распаковки."),
    ("Unlock & Import", "بازگشایی و افزودن", "解锁并导入", "Desbloquear e importar", "Entsperren & importieren", "Déverrouiller et importer", "Разблокировать и импортировать"),
    ("Incorrect ZIP password", "رمز فایل زیپ اشتباه است", "ZIP 密码错误", "Contraseña de ZIP incorrecta", "Falsches ZIP-Passwort", "Mot de passe ZIP incorrect", "Неверный пароль архива"),
    ("A skill with this name already exists", "اسکیلی با این نام از قبل وجود دارد", "已存在同名技能", "Ya existe una skill con este nombre", "Ein Skill mit diesem Namen existiert bereits", "Une skill portant ce nom existe déjà", "Навык с таким названием уже существует"),
    ("AES-encrypted ZIP requires 7-Zip installed on your system (or use standard ZipCrypto password)", "برای استخراج فایل زیپ رمزگذاری‌شده با AES باید 7-Zip روی سیستم نصب باشد (یا از رمز ZipCrypto استاندارد استفاده کنید)", "AES 加密的 ZIP 需要系统安装 7-Zip（或使用标准 ZipCrypto 密码）", "Los ZIP cifrados con AES requieren 7-Zip instalado (o usar ZipCrypto estándar)", "AES-verschlüsselte ZIPs erfordern 7-Zip (oder Standard-ZipCrypto)", "Les archives ZIP chiffrées AES nécessitent 7-Zip (ou ZipCrypto standard)", "Для AES-шифрованных ZIP требуется установленный 7-Zip (или стандартный ZipCrypto)"),
    ("Password-protected ZIP extraction requires 7-Zip or Python installed on your system", "استخراج فایل زیپ رمزدار نیازمند نصب بودن 7-Zip یا Python روی سیستم است", "解压受密码保护的 ZIP 需要系统安装 7-Zip 或 Python", "Extraer un ZIP con contraseña requiere tener instalado 7-Zip o Python", "Passwortgeschützte ZIPs erfordern 7-Zip oder Python", "L'extraction d'un ZIP protégé nécessite 7-Zip ou Python", "Для распаковки ZIP с паролем требуется 7-Zip или Python"),
    ("Skill imported", "اسکیل با موفقیت اضافه شد", "技能已导入", "Skill importada", "Skill importiert", "Skill importée", "Навык импортирован"),
    ("Force Semantic Search", "اجبار جستجوی معنایی (Force Semantic Search)", "强制启用语义搜索", "Forzar búsqueda semántica", "Semantische Suche erzwingen", "Forcer la recherche sémantique", "Принудительный семантический поиск"),
    ("Requires Semantic Search in Features", "نیازمند فعال بودن Semantic Search در Features", "需要在功能设置中启用语义搜索", "Requiere Semantic Search en Funciones", "Erfordert Semantische Suche in Funktionen", "Nécessite Semantic Search dans Fonctionnalités", "Требуется Semantic Search в функциях"),
    ("Confirm", "تأیید", "确认", "Confirmar", "Bestätigen", "Confirmer", "Подтвердить"),
    ("Force Semantic Search Warning", "هشدار فعال‌سازی اجباری جستجوی معنایی", "强制语义搜索警告", "Advertencia de búsqueda semántica forzada", "Warnung: Semantische Suche erzwingen", "Avertissement : recherche sémantique forcée", "Предупреждение о принудительном семантическом поиске"),
    ("This option is designed to reduce costs for large projects. This project does not currently meet the automatic Semantic Search conditions, and enabling it may slightly increase token usage.", "این گزینه جهت کاهش هزینه‌ها برای پروژه های سنگین است؛ اما این پروژه شرایط استفاده خودکار از جستجوی معنایی را ندارد و با فعال‌سازی آن احتمال افزایش جزئی مصرف توکن وجود دارد.", "此选项旨在降低大型项目的成本。当前项目尚不符合自动启用语义搜索的条件，强制启用可能会略微增加 Token 消耗。", "Esta opción está pensada para reducir costos en proyectos grandes. Este proyecto no cumple las condiciones automáticas de búsqueda semántica y activarla podría aumentar ligeramente el consumo de tokens.", "Diese Option dient der Kostensenkung bei großen Projekten. Dieses Projekt erfüllt die automatischen Bedingungen nicht; eine Aktivierung kann den Token-Verbrauch leicht erhöhen.", "Cette option vise à réduire les coûts pour les grands projets. Ce projet ne remplit pas les conditions automatiques ; l'activer pourrait augmenter légèrement la consommation de tokens.", "Эта опция предназначена для снижения затрат на крупных проектах. Текущий проект не соответствует автоматическим условиям, и её включение может немного увеличить расход токенов."),
    ("No SKILL.md found in the dropped folder", "فایل SKILL.md در پوشه پیدا نشد", "未在文件夹中找到 SKILL.md", "No se encontró SKILL.md en la carpeta", "Keine SKILL.md im Ordner gefunden", "Aucun SKILL.md trouvé dans le dossier", "Файл SKILL.md не найден в папке"),
    ("No SKILL.md found inside the imported archive or folder", "فایل یا پوشه آپلودی حاوی SKILL.md نبود", "上传的压缩包或文件夹中未包含 SKILL.md", "El archivo o carpeta subida no contiene SKILL.md", "Das hochgeladene Archiv oder der Ordner enthält keine SKILL.md", "L'archive ou le dossier importé ne contient pas de fichier SKILL.md", "В загруженном архиве или папке не найден файл SKILL.md"),
    ("Attached Files (references / scripts)", "فایل‌های پیوست‌شده (راهنما / اسکریپت‌ها)", "附加文件（参考文档 / 脚本）", "Archivos adjuntos (referencias / scripts)", "Angehängte Dateien (Referenzen / Skripte)", "Fichiers joints (références / scripts)", "Прикреплённые файлы (справка / скрипты)"),
    ("Drop text files here or click to attach", "فایل‌های متنی را اینجا بکشید یا برای انتخاب کلیک کنید", "将文本文件拖放到此处或点击选择", "Arrastra archivos de texto aquí o haz clic para adjuntar", "Textdateien hier ablegen oder zum Anhängen klicken", "Déposez des fichiers texte ici ou cliquez pour joindre", "Перетащите текстовые файлы или нажмите для выбора"),
    ("Required description for this file...", "توضیح اجباری درباره کاربرد این فایل...", "此文件的必填说明...", "Descripción obligatoria para este archivo...", "Erforderliche Beschreibung für diese Datei...", "Description obligatoire pour ce fichier...", "Обязательное описание этого файла..."),
    ("Please enter a description for every attached file", "لطفاً برای همه فایل‌های پیوست‌شده توضیح وارد کنید", "请为每个附加文件填写说明", "Introduce una descripción para cada archivo adjunto", "Bitte gib für jede angehängte Datei eine Beschreibung ein", "Veuillez saisir une description pour chaque fichier joint", "Укажите описание для каждого прикреплённого файла"),
    ("Edit Skill", "ویرایش اسکیل", "编辑技能", "Editar skill", "Skill bearbeiten", "Modifier la skill", "Редактировать навык"),
    ("Activation Mode", "نحوه فعال‌سازی", "激活方式", "Modo de activación", "Aktivierungsmodus", "Mode d'activation", "Режим активации"),
    ("Active", "فعال", "启用", "Activo", "Aktiv", "Actif", "Активно"),
    ("Adjust text size for chat messages and code blocks.", "تنظیم اندازه متن پیام‌های گفتگو و بلوک‌های کد.", "调整聊天消息和代码块的文字大小。", "Ajusta el tamaño del texto para mensajes y bloques de código.", "Textgröße für Chatnachrichten und Codeblöcke anpassen.", "Ajuster la taille du texte des messages et des blocs de code.", "Настроить размер текста сообщений и блоков кода."),
    ("Adjust the voice assistant wake chime volume percentage.", "تنظیم درصد بلندی صدای زنگ بیداری دستیار صوتی.", "调整语音助手唤醒提示音音量百分比。", "Ajusta el porcentaje de volumen del tono de activación del asistente de voz.", "Lautstärke des Wecktons für den Sprachassistenten anpassen.", "Ajuster le volume du carillon de réveil de l'assistant vocal.", "Настроить громкость сигнала активации голосового ассистента."),
    ("All chats", "بدون فولدر", "所有对话", "Todos los chats", "Alle Chats", "Toutes les discussions", "Все чаты"),
    ("All completed turns will be transferred", "تمامی نوبت‌های تکمیل‌شده منتقل خواهند شد", "所有已完成的轮次将被转移", "Se transferirán todos los turnos completados", "Alle abgeschlossenen Durchgänge werden übertragen", "Tous les tours terminés seront transférés", "Все завершённые ходы будут перенесены"),
    ("Already added", "قبلاً اضافه شده", "已添加", "Ya añadido", "Bereits hinzugefügt", "Déjà ajouté", "Уже добавлено"),
    ("Applied", "اعمال شد", "已应用", "Aplicado", "Angewendet", "Appliqué", "Применено"),
    ("Archive", "آرشیو", "归档", "Archivar", "Archivieren", "Archiver", "Архивировать"),
    ("Auto-retry on rate limit", "تلاش مجدد خودکار هنگام لیمیت", "限流时自动重试", "Reintento automático por límite de tasa", "Automatischer Wiederholungsversuch bei Rate-Limit", "Nouvel essai automatique en cas de limite", "Автоповтор при лимите запросов"),
    ("Automatic Updates", "آپدیت خودکار", "自动更新", "Actualizaciones automáticas", "Automatische Updates", "Mises à jour automatiques", "Автоматические обновления"),
    ("Automatically checks for new releases on startup and downloads them in the background.", "پس از بالا آمدن برنامه به صورت خودکار نسخه‌های جدید را بررسی و در پس‌زمینه دانلود می‌کند.", "启动时自动检查新版本并在后台下载。", "Comprueba nuevas versiones al iniciar y las descarga en segundo plano.", "Prüft beim Start automatisch auf neue Versionen und lädt sie im Hintergrund herunter.", "Vérifie automatiquement les nouvelles versions au démarrage et les télécharge en arrière-plan.", "Автоматически проверяет новые версии при запуске и загружает их в фоне."),
    ("Automatically count down (60s / 90s) and resume when a provider hits its rate limit.", "شروع تایمر خودکار (۶۰ و ۹۰ ثانیه) و ادامه کار هنگام رسیدن به محدودیت درخواست پروایدر.", "提供商触发限流时自动倒计时（60s / 90s）并恢复。", "Cuenta atrás automática (60s / 90s) y reanudación al alcanzar el límite del proveedor.", "Automatischer Countdown (60s / 90s) und Fortsetzung bei Anbieter-Rate-Limit.", "Compte à rebours automatique (60s / 90s) et reprise à la limite du fournisseur.", "Автоматический отсчёт (60с / 90с) и продолжение при достижении лимита провайдера."),
    ("Background voice control via wake word or Push-to-Talk (max 1 min recording).", "کنترل صوتی در پس‌زمینه با صدا کردن یا دکمه فشاری (حداکثر ضبط ۱ دقیقه).", "通过唤醒词或按键说话进行后台语音控制（最长录音 1 分钟）。", "Control de voz en segundo plano por palabra de activación o pulsar para hablar (máx. 1 min).", "Hintergrund-Sprachsteuerung per Aktivierungswort oder Push-to-Talk (max. 1 Min.).", "Contrôle vocal en arrière-plan par mot d'activation ou appuyer-pour-parler (max 1 min).", "Фоновое голосовое управление по кодовому слову или Push-to-Talk (макс. 1 мин)."),
    ("Cards", "کارت", "卡片", "Tarjetas", "Karten", "Cartes", "Карточки"),
    ("Chat & Code Font Size", "اندازه فونت چت و کد", "聊天与代码字体大小", "Tamaño de fuente de chat y código", "Schriftgröße für Chat & Code", "Taille de police du chat et du code", "Размер шрифта чата и кода"),
    ("Check for Updates", "بررسی بروزرسانی", "检查更新", "Buscar actualizaciones", "Nach Updates suchen", "Vérifier les mises à jour", "Проверить обновления"),
    ("Classic", "کلاسیک", "经典", "Clásico", "Klassisch", "Classique", "Классический"),
    ("Command predictions below this score fall back to the current session (0.30–0.95).", "پیش‌بینی دستور زیر این امتیاز به سشن فعلی برمی‌گردد (۰.۳۰ تا ۰.۹۵).", "低于此分数的命令预测将回退到当前会话（0.30–0.95）。", "Las predicciones por debajo de esta puntuación vuelven a la sesión actual (0.30–0.95).", "Befehlsvorhersagen unter diesem Wert fallen auf die aktuelle Sitzung zurück (0.30–0.95).", "Les prédictions sous ce score reviennent à la session actuelle (0.30–0.95).", "Прогнозы команд ниже этого значения возвращаются к текущей сессии (0.30–0.95)."),
    ("Confirm Delete", "تایید حذف", "确认删除", "Confirmar eliminación", "Löschen bestätigen", "Confirmer la suppression", "Подтвердить удаление"),
    ("Confirm archive?", "تأیید آرشیو؟", "确认归档？", "¿Confirmar archivo?", "Archivierung bestätigen?", "Confirmer l'archivage ?", "Подтвердить архивацию?"),
    ("Connection interrupted", "قطع ارتباط با مدل", "连接中断", "Conexión interrumpida", "Verbindung unterbrochen", "Connexion interrompue", "Соединение прервано"),
    ("Continue", "ادامه", "继续", "Continuar", "Fortfahren", "Continuer", "Продолжить"),
    ("Copied!", "کپی شد!", "已复制！", "¡Copiado!", "Kopiert!", "Copié !", "Скопировано!"),
    ("Copy ID", "کپی شناسه", "复制 ID", "Copiar ID", "ID kopieren", "Copier l'ID", "Копировать ID"),
    ("Counting turns...", "در حال شمارش نوبت‌ها...", "正在统计轮次…", "Contando turnos...", "Zähle Durchgänge...", "Comptage des tours...", "Подсчёт ходов..."),
    ("Created", "زمان ساخت", "创建时间", "Creado", "Erstellt", "Créé", "Создано"),
    ("Current Version", "نسخه فعلی برنامه", "当前版本", "Versión actual", "Aktuelle Version", "Version actuelle", "Текущая версия"),
    ("Decia Voice Assistant", "دستیار صوتی دشیا", "Decia 语音助手", "Asistente de voz Decia", "Decia Sprachassistent", "Assistant vocal Decia", "Голосовой ассистент Decia"),
    ("Decia requests", "دشیا درخواست", "Decia 请求", "Decia solicita", "Decia fragt an", "Decia demande", "Decia запрашивает"),
    ("Default", "پیش‌فرض", "默认", "Predeterminado", "Standard", "Par défaut", "По умолчанию"),
    ("Delete all archived permanently", "حذف دائم تمامی آرشیوها", "永久删除所有归档", "Eliminar todo lo archivado permanentemente", "Alle archivierten dauerhaft löschen", "Supprimer définitivement toutes les archives", "Удалить все архивы навсегда"),
    ("Desktop Notifications", "اعلان‌های دسکتاپ", "桌面通知", "Notificaciones de escritorio", "Desktop-Benachrichtigungen", "Notifications de bureau", "Уведомления рабочего стола"),
    ("Discarded", "رد شد", "已丢弃", "Descartado", "Verworfen", "Rejeté", "Отклонено"),
    ("Download paused", "دانلود متوقف شد", "下载已暂停", "Descarga pausada", "Download pausiert", "Téléchargement en pause", "Загрузка приостановлена"),
    ("Downloading voice model", "در حال دانلود مدل صوتی", "正在下载语音模型", "Descargando modelo de voz", "Sprachmodell wird heruntergeladen", "Téléchargement du modèle vocal", "Загрузка голосовой модели"),
    ("Edit Automation", "ویرایش اتوماسیون", "编辑自动化", "Editar automatización", "Automatisierung bearbeiten", "Modifier l'automatisation", "Редактировать автоматизацию"),
    ("Enable Semantic Search in Settings → Features first.", "ابتدا Semantic Search را در تنظیمات ← Features فعال کنید.", "请先在 设置 → 功能 中启用语义搜索。", "Activa primero Semantic Search en Ajustes → Funciones.", "Aktiviere zuerst die Semantische Suche unter Einstellungen → Funktionen.", "Activez d'abord Semantic Search dans Paramètres → Fonctionnalités.", "Сначала включите Semantic Search в Настройки → Функции."),
    ("Explain this codebase", "توضیح ساختار کد پروژه", "解释此代码库", "Explica esta base de código", "Erkläre diese Codebasis", "Expliquer cette base de code", "Объясни эту кодовую базу"),
    ("Export", "خروجی گرفتن", "导出", "Exportar", "Exportieren", "Exporter", "Экспорт"),
    ("Find and fix a bug", "بررسی و رفع یک خطا", "查找并修复错误", "Encontrar y corregir un error", "Fehler finden und beheben", "Trouver et corriger un bug", "Найти и исправить ошибку"),
    ("Floating Voice Widget", "نمایش ویجت شناور صوتی", "悬浮语音小部件", "Widget flotante de voz", "Schwebendes Sprach-Widget", "Widget vocal flottant", "Плавающий голосовой виджет"),
    ("Fork", "انشعاب (Fork)", "分叉 (Fork)", "Bifurcar (Fork)", "Forken", "Dupliquer (Fork)", "Ответвить (Fork)"),
    ("Fork Session", "انشعاب سشن", "分叉会话", "Bifurcar sesión", "Sitzung forken", "Dupliquer la session", "Ответвить сессию"),
    ("Glass", "گلس (شیشه‌ای)", "玻璃", "Cristal", "Glas", "Verre", "Стекло"),
    ("Intent Confidence Threshold", "آستانه اطمینان تشخیص دستور", "意图置信度阈值", "Umbral de confianza de intención", "Schwellenwert für Absichtserkennung", "Seuil de confiance d'intention", "Порог уверенности распознавания команд"),
    ("Large", "بزرگ", "大", "Grande", "Groß", "Grand", "Крупный"),
    ("Linked Dependency Warning", "هشدار حذف وابستگی", "关联依赖警告", "Advertencia de dependencia vinculada", "Warnung zu verknüpfter Abhängigkeit", "Avertissement de dépendance liée", "Предупреждение о связанной зависимости"),
    ("Liquid", "لیکوئید", "液态", "Líquido", "Liquid", "Liquide", "Жидкий"),
    ("Load failed:", "خطا در بارگذاری:", "加载失败：", "Error al cargar:", "Laden fehlgeschlagen:", "Échec du chargement :", "Ошибка загрузки:"),
    ("Loading 3D model…", "در حال بارگذاری مدل سه‌بعدی…", "正在加载 3D 模型…", "Cargando modelo 3D…", "3D-Modell wird geladen…", "Chargement du modèle 3D…", "Загрузка 3D-модели…"),
    ("Loading file…", "در حال بارگذاری فایل…", "正在加载文件…", "Cargando archivo…", "Datei wird geladen…", "Chargement du fichier…", "Загрузка файла…"),
    ("Minimize UI animations and transitions for faster visual response.", "کاهش یا غیرفعال‌سازی انیمیشن‌ها و افکت‌های حرکتی رابط کاربری برای سرعت بیشتر.", "减少界面动画和过渡效果以获得更快的响应。", "Reduce las animaciones y transiciones de la interfaz para una respuesta más rápida.", "UI-Animationen und Übergänge für schnellere Reaktion minimieren.", "Réduire les animations et transitions de l'interface pour plus de fluidité.", "Уменьшить анимации и переходы интерфейса для более быстрого отклика."),
    ("No MCP servers configured — click “Add MCP Server” above to connect one.", "هیچ سرور MCP ثبت نشده است — برای اتصال، دکمه‌ی «افزودن سرور MCP» در بالا را بزنید.", "尚未配置 MCP 服务器——点击上方“添加 MCP 服务器”进行连接。", "No hay servidores MCP configurados — haz clic en “Añadir servidor MCP” arriba para conectar uno.", "Keine MCP-Server konfiguriert — oben auf „MCP-Server hinzufügen“ klicken.", "Aucun serveur MCP configuré — cliquez sur « Ajouter un serveur MCP » ci-dessus.", "Серверы MCP не настроены — нажмите «Добавить сервер MCP» выше."),
    ("No active processes", "بدون فرآیند فعال", "无活动进程", "Sin procesos activos", "Keine aktiven Prozesse", "Aucun processus actif", "Нет активных процессов"),
    ("No active running processes", "هیچ فرآیند فعالی در حال اجرا نیست", "没有正在运行的活动进程", "No hay procesos activos en ejecución", "Keine aktiven laufenden Prozesse", "Aucun processus en cours d'exécution", "Нет запущенных активных процессов"),
    ("No finished logs", "هیچ لاگ قبلی وجود ندارد", "无已完成日志", "No hay registros finalizados", "Keine abgeschlossenen Protokolle", "Aucun journal terminé", "Нет завершённых логов"),
    ("No match.", "چیزی یافت نشد.", "无匹配项。", "Sin coincidencias.", "Kein Treffer.", "Aucune correspondance.", "Совпадений нет."),
    ("No messages in this session yet.", "هنوز پیامی در این سشن وجود ندارد.", "此会话尚无消息。", "Aún no hay mensajes en esta sesión.", "Noch keine Nachrichten in dieser Sitzung.", "Aucun message dans cette session pour le moment.", "В этой сессии пока нет сообщений."),
    ("No providers added yet — click “Add provider” above.", "هنوز ارائه‌دهنده‌ای اضافه نشده است — روی دکمه «افزودن ارائه‌دهنده» کلیک کنید.", "尚未添加提供商——点击上方“添加提供商”。", "Aún no se han añadido proveedores — haz clic en “Añadir proveedor” arriba.", "Noch keine Anbieter hinzugefügt — oben auf „Anbieter hinzufügen“ klicken.", "Aucun fournisseur ajouté — cliquez sur « Ajouter un fournisseur » ci-dessus.", "Провайдеры ещё не добавлены — нажмите «Добавить провайдера» выше."),
    ("No sessions yet — start chatting and one appears here.", "هنوز سشنی نیست — گفتگو را شروع کنید تا همینجا ثبت شود.", "暂无会话——开始聊天后将显示在此处。", "Aún no hay sesiones — empieza a chatear y aparecerá aquí.", "Noch keine Sitzungen — starte einen Chat, damit eine erscheint.", "Aucune session — commencez à discuter pour en créer une.", "Сессий пока нет — начните чат, и она появится здесь."),
    ("Nodes", "نودها", "节点", "Nodos", "Knoten", "Nœuds", "Узлы"),
    ("Notifications Banner", "بنر اعلان‌ها", "通知横幅", "Banner de notificaciones", "Benachrichtigungsbanner", "Bannière de notifications", "Баннер уведомлений"),
    ("Notifies & waits for approval before committing new project rules.", "پیش از ثبت هر قانون جدید نوتیف نمایش داده و منتظر تأیید شما می‌ماند.", "提交新项目规则前通知并等待批准。", "Notifica y espera aprobación antes de guardar nuevas reglas del proyecto.", "Benachrichtigt und wartet auf Genehmigung, bevor neue Projektregeln gespeichert werden.", "Notifie et attend une approbation avant d'enregistrer de nouvelles règles.", "Уведомляет и ждёт одобрения перед сохранением новых правил проекта."),
    ("Number of visible message markers on the interactive chat minimap on the left.", "تعداد نشانگرهای قابل نمایش روی مینی‌مپ تعاملی چت در سمت چپ.", "左侧交互式聊天缩略图上可见的消息标记数量。", "Número de marcadores visibles en el minimapa interactivo del chat a la izquierda.", "Anzahl sichtbarer Nachrichtenmarkierungen in der interaktiven Chat-Minikarte links.", "Nombre de marqueurs visibles sur la minicarte interactive du chat à gauche.", "Количество видимых маркеров сообщений на интерактивной миникарте чата слева."),
    ("OK", "تأیید", "确定", "Aceptar", "OK", "OK", "ОК"),
    ("Optional Models", "مدل‌های دلخواه", "可选模型", "Modelos opcionales", "Optionale Modelle", "Modèles optionnels", "Дополнительные модели"),
    ("Pick a droplet below or write your first prompt to begin.", "یکی از گزینه‌های زیر را بزن یا اولین پیامت را بنویس.", "点击下方水滴或输入你的第一条提示词以开始。", "Elige una gota abajo o escribe tu primer mensaje para comenzar.", "Wähle unten einen Tropfen oder schreibe deinen ersten Prompt.", "Choisissez une goutte ci-dessous ou écrivez votre premier message.", "Выберите вариант ниже или напишите первый запрос."),
    ("Pin", "پین کردن", "置顶", "Fijar", "Anheften", "Épingler", "Закрепить"),
    ("Plan a new feature", "طراحی یک قابلیت جدید", "规划新功能", "Planificar una nueva función", "Neue Funktion planen", "Planifier une nouvelle fonctionnalité", "Спланировать новую функцию"),
    ("Probe Server", "بررسی اتصال (Probe)", "探测服务器", "Probar servidor", "Server testen", "Tester le serveur", "Проверить сервер"),
    ("Project Selection", "انتخاب پروژه", "选择项目", "Selección de proyecto", "Projektauswahl", "Sélection du projet", "Выбор проекта"),
    ("Prunes stale notes & adds concise insights when idle (30m cooldown).", "در زمان بیکاری (محدودیت ۳۰ دقیقه) یادداشت‌های کهنه را هرس و نکات جدید را بررسی می‌کند.", "空闲时清理过时笔记并添加精简洞见（30 分钟冷却）。", "Depura notas obsoletas y añade ideas concisas en inactividad (enfriamiento de 30m).", "Bereinigt veraltete Notizen und ergänzt kompakte Hinweise im Leerlauf (30 Min. Pause).", "Nettoie les notes obsolètes et ajoute des idées concises en veille (délai de 30m).", "Очищает устаревшие заметки и добавляет краткие выводы в простое (интервал 30 мин)."),
    ("Push-to-Talk", "دکمه فشاری", "按键说话", "Pulsar para hablar", "Push-to-Talk", "Appuyer pour parler", "Push-to-Talk"),
    ("Reduced Motion", "کاهش انیمیشن‌ها", "减少动态效果", "Movimiento reducido", "Reduzierte Bewegung", "Mouvement réduit", "Уменьшение анимации"),
    ("Rename", "تغییر نام", "重命名", "Renombrar", "Umbenennen", "Renommer", "Переименовать"),
    ("Require Rule Approval", "تأیید قوانین پیشنهادی", "需要规则审批", "Requerir aprobación de reglas", "Regelgenehmigung erforderlich", "Exiger l'approbation des règles", "Требовать одобрение правил"),
    ("Reset View", "بازنشانی زاویه", "重置视图", "Restablecer vista", "Ansicht zurücksetzen", "Réinitialiser la vue", "Сбросить вид"),
    ("Review & Apply", "بررسی و اعمال", "审阅并应用", "Revisar y aplicar", "Prüfen & Anwenden", "Vérifier et appliquer", "Проверить и применить"),
    ("Root workspace where projects and files are stored:", "پوشه اصلی نگهداری پروژه‌ها و کدهای ایجنت:", "存放项目与文件的根工作区：", "Espacio raíz donde se guardan proyectos y archivos:", "Stammverzeichnis für Projekte und Dateien:", "Espace racine où sont stockés les projets et fichiers :", "Корневая папка хранения проектов и файлов:"),
    ("Select Voice Assistant Model", "انتخاب مدل دستیار صوتی", "选择语音助手模型", "Seleccionar modelo del asistente de voz", "Sprachassistenten-Modell wählen", "Choisir le modèle d'assistant vocal", "Выбрать модель голосового ассистента"),
    ("Select your project folder", "پوشه پروژه خود را انتخاب کنید", "选择项目文件夹", "Selecciona la carpeta de tu proyecto", "Projektordner auswählen", "Sélectionnez le dossier du projet", "Выберите папку проекта"),
    ("Show in Explorer", "نمایش در اکسپلورر", "在资源管理器中显示", "Mostrar en el explorador", "Im Explorer anzeigen", "Afficher dans l'explorateur", "Показать в проводнике"),
    ("Show the floating voice widget overlay when the wake word is detected (default: on).", "نمایش ویجت شناور روی صفحه هنگام تشخیص کلمه بیداری دشیا (پیش‌فرض: فعال).", "检测到唤醒词时显示悬浮语音小部件（默认开启）。", "Muestra el widget flotante de voz al detectar la palabra de activación (predet.: activado).", "Zeigt das schwebende Sprach-Widget beim Aktivierungswort (Standard: an).", "Affiche le widget vocal flottant à la détection du mot d'activation (défaut : activé).", "Показывать плавающий голосовой виджет при обнаружении кодового слова (по умолчанию: вкл.)."),
    ("Small", "کوچک", "小", "Pequeño", "Klein", "Petit", "Мелкий"),
    ("Source:", "سشن مبدأ:", "来源：", "Origen:", "Quelle:", "Source :", "Источник:"),
    ("Speech", "خواندن متن", "语音朗读", "Voz", "Sprachausgabe", "Synthèse vocale", "Озвучивание"),
    ("Switch between Classic Decia interface and the translucent Liquid Glass layout.", "سوییچ بین رابط کاربری کلاسیک دشیا و قالب شیشه‌ای مدرن (Glass).", "在经典界面与玻璃/液态布局之间切换。", "Cambia entre la interfaz clásica de Decia y los diseños Glass o Liquid.", "Zwischen der klassischen Oberfläche und dem Glass-/Liquid-Layout wechseln.", "Basculer entre l'interface classique Decia et les thèmes Glass ou Liquid.", "Переключение между классическим интерфейсом и темами Glass / Liquid."),
    ("Template", "قالب ظاهری (Template)", "界面模板", "Plantilla", "Vorlage", "Thème de mise en page", "Шаблон интерфейса"),
    ("Testing…", "در حال اتصال…", "测试中…", "Probando…", "Teste…", "Test en cours…", "Проверка…"),
    ("This session is empty. Send a question to start the conversation.", "این سشن هنوز پیامی دریافت نکرده و خالی است. برای شروع گفتگو می‌توانید یک سوال ارسال کنید.", "此会话为空，发送问题即可开始对话。", "Esta sesión está vacía. Envía una pregunta para iniciar la conversación.", "Diese Sitzung ist leer. Sende eine Frage, um zu starten.", "Cette session est vide. Envoyez une question pour commencer.", "Эта сессия пуста. Отправьте вопрос, чтобы начать диалог."),
    ("Title Generator", "تایتل جنریتور", "标题生成器", "Generador de títulos", "Titelgenerator", "Générateur de titres", "Генератор заголовков"),
    ("Transcription", "تبدیل گفتار", "语音转写", "Transcripción", "Transkription", "Transcription", "Транскрибация"),
    ("Unfold folder", "انتقال به «بدون فولدر»", "移出文件夹", "Sacar de la carpeta", "Aus Ordner entfernen", "Sortir du dossier", "Убрать из папки"),
    ("Unpin", "برداشتن پین", "取消置顶", "Desfijar", "Lösen", "Désépingler", "Открепить"),
    ("Updates", "بروزرسانی", "更新", "Actualizaciones", "Updates", "Mises à jour", "Обновления"),
    ("Uses Semantic Search for this project regardless of project size limits.", "استفاده حداکثری از جستجوی معنایی برای این پروژه بدون محدودیت حجم پروژه.", "无论项目大小限制，均对此项目使用语义搜索。", "Usa búsqueda semántica para este proyecto sin importar el límite de tamaño.", "Nutzt semantische Suche für dieses Projekt unabhängig von der Projektgröße.", "Utilise la recherche sémantique pour ce projet quelle que soit sa taille.", "Использовать семантический поиск для этого проекта независимо от его размера."),
    ("View diff", "مشاهده تغییرات", "查看差异", "Ver cambios", "Diff ansehen", "Voir les différences", "Посмотреть diff"),
    ("Voice Assistant Widget", "ویجت دستیار صوتی", "语音助手小部件", "Widget del asistente de voz", "Sprachassistent-Widget", "Widget d'assistant vocal", "Виджет голосового ассистента"),
    ("Voice Sound Volume", "میزان درصد صدای دستیار صوتی", "语音提示音量", "Volumen del sonido de voz", "Sprachassistent-Lautstärke", "Volume sonore de la voix", "Громкость голосового сигнала"),
    ("Voice download paused", "دانلود مدل صوتی متوقف شد", "语音模型下载已暂停", "Descarga de voz pausada", "Sprach-Download pausiert", "Téléchargement vocal en pause", "Загрузка голосовой модели приостановлена"),
    ("Waiting for edit", "در انتظار ویرایش", "等待编辑", "Esperando edición", "Wartet auf Bearbeitung", "En attente d'édition", "Ожидание редактирования"),
    ("Wake Word", "صدا کردن", "唤醒词", "Palabra de activación", "Aktivierungswort", "Mot d'activation", "Кодовое слово"),
    ("Wake word (\"Decia\") or hold a key to speak.", "تشخیص اسم «دشیا» یا نگه‌داشتن کلید برای صحبت.", "唤醒词（“Decia”）或按住快捷键说话。", "Palabra de activación (“Decia”) o mantén una tecla para hablar.", "Aktivierungswort („Decia“) oder Taste zum Sprechen gedrückt halten.", "Mot d'activation (« Decia ») ou maintenez une touche pour parler.", "Кодовое слово («Decia») или удерживайте клавишу для речи."),
    ("read access", "دسترسی خواندن", "读取权限", "acceso de lectura", "Lesezugriff", "accès en lecture", "доступ на чтение"),
    ("to", "به", "到", "a", "auf", "à", "к"),
    ("write access", "دسترسی نوشتن", "写入权限", "acceso de escritura", "Schreibzugriff", "accès en écriture", "доступ на запись"),
    ("During live dictation, say \"backspace\" to delete the previous word. Hold Ctrl or press Esc while the voice widget is active to cancel recording.", "هنگام تبدیل زنده گفتار به متن، با گفتن «بپاک»، «بک اسپیس» یا \"backspace\" آخرین کلمه حذف می‌شود. برای لغو ضبط هنگام نمایش ویجت، کلید Ctrl را نگه دارید یا Esc را فشار دهید.", "在实时听写期间，说出“backspace”可删除上一个词。在语音小部件处于活动状态时按住 Ctrl 或按 Esc 可取消录音。", "Durante el dictado en vivo, diga \"backspace\" para eliminar la palabra anterior. Mantenga pulsado Ctrl o presione Esc mientras el widget de voz esté activo para cancelar la grabación.", "Sagen Sie während des Live-Diktats „backspace“, um das vorherige Wort zu löschen. Halten Sie Strg gedrückt oder drücken Sie Esc, während das Sprach-Widget aktiv ist, um die Aufnahme abzubrechen.", "Pendant la dictée en direct, dites « backspace » pour supprimer le mot précédent. Maintenez Ctrl ou appuyez sur Échap lorsque le widget vocal est actif pour annuler l'enregistrement.", "Во время живой диктовки произнесите «backspace», чтобы удалить предыдущее слово. Удерживайте Ctrl или нажмите Esc при активном голосовом виджете, чтобы отменить запись."),
    ("Drag from any colored port on the right to a matching slot on the left to connect. Click a wire (or ×) to unlink. Drag empty space to pan, scroll to zoom, and press F11 for fullscreen.", "از هر پورت رنگی سمت راست به اسلات هم‌رنگ سمت چپ بکشید تا متصل شود. برای قطع اتصال روی سیم (یا ×) کلیک کنید. برای جابه‌جایی فضای خالی را بکشید، با اسکرول زوم کنید و برای تمام‌صفحه F11 بزنید.", "从右侧任意彩色端口拖动到左侧匹配插槽即可连接。点击连线（或 ×）断开。拖动空白处平移，滚轮缩放，按 F11 全屏。", "Arrastra desde cualquier puerto de color a la derecha hacia una ranura coincidente a la izquierda para conectar. Haz clic en el cable (o ×) para desvincular. Arrastra el espacio vacío para mover, usa la rueda para hacer zoom y F11 para pantalla completa.", "Ziehe von einem farbigen Port rechts zu einem passenden Slot links. Klicke auf ein Kabel (oder ×) zum Trennen. Ziehe im leeren Bereich zum Verschieben, scrolle zum Zoomen und drücke F11 für Vollbild.", "Glissez depuis un port coloré à droite vers un emplacement correspondant à gauche pour connecter. Cliquez sur un fil (ou ×) pour déconnecter. Glissez l'espace vide pour déplacer, faites défiler pour zoomer et appuyez sur F11 pour le plein écran.", "Перетащите от любого цветного порта справа к соответствующему слоту слева для подключения. Нажмите на провод (или ×) для отключения. Перетаскивайте пустую область для перемещения, колесо мыши для масштаба, F11 для полноэкранного режима."),
];

fn push_json_str(out: &mut String, s: &str) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '<' => out.push_str("\\u003c"),
            '>' => out.push_str("\\u003e"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

/// Generates `window.DECIA_I18N` JavaScript dictionary from the centralized `UI_DICT`.
pub fn ui_i18n_js() -> &'static str {
    static JS_CACHE: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    JS_CACHE.get_or_init(|| {
        let mut out = String::with_capacity(64 * 1024);
        out.push_str("window.DECIA_I18N={");
        let langs: [(&str, usize); 6] = [
            ("fa", 1),
            ("zh", 2),
            ("es", 3),
            ("de", 4),
            ("fr", 5),
            ("ru", 6),
        ];
        for (li, (code, idx)) in langs.iter().enumerate() {
            if li > 0 { out.push(','); }
            out.push_str(code);
            out.push_str(":{");
            for (ei, entry) in UI_DICT.iter().enumerate() {
                if ei > 0 { out.push(','); }
                push_json_str(&mut out, entry.0);
                out.push(':');
                let val = match idx {
                    1 => entry.1,
                    2 => entry.2,
                    3 => entry.3,
                    4 => entry.4,
                    5 => entry.5,
                    _ => entry.6,
                };
                push_json_str(&mut out, val);
            }
            out.push('}');
        }
        out.push_str("};");
        out
    }).as_str()
}
