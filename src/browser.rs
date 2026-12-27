use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::time::{Duration, Instant};
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::Mutex;
use tokio_tungstenite::{connect_async, tungstenite::protocol::Message};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ElementRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InteractiveElement {
    pub index: usize,
    pub role: String,
    pub text: String,
    pub x: i32,
    pub y: i32,
    pub rect: ElementRect,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct NetworkLogItem {
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub method: String,
    #[serde(default)]
    pub status: u16,
    #[serde(default)]
    pub mime_type: String,
    #[serde(default)]
    pub timestamp: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct BrowserState {
    pub is_active: bool,
    pub url: String,
    pub title: String,
    pub screenshot: String, // Base64 JPEG data URI or empty
    pub interactive: Vec<String>, // Compact lines: [1] button "Login"
    pub elements: Vec<InteractiveElement>,
    pub network_logs: Vec<NetworkLogItem>,
    pub last_action: String,
    pub error: Option<String>,
    #[serde(default)]
    pub is_bot_challenge: bool,
    #[serde(default)]
    pub challenge_type: Option<String>,
    #[serde(default)]
    pub scroll_y: i32,
    #[serde(default)]
    pub max_scroll: i32,
    #[serde(default)]
    pub scroll_percent: u32,
    #[serde(default)]
    pub at_bottom: bool,
    #[serde(default)]
    pub at_top: bool,
}

struct RunningBrowser {
    process: Child,
    ws_url: String,
    _port: u16,
    _profile_dir: PathBuf,
    state: BrowserState,
    msg_id: u64,
    last_active: Instant,
}

static BROWSER_SESSION: Mutex<Option<RunningBrowser>> = Mutex::const_new(None);
static LAST_TARGET_URL: std::sync::RwLock<String> = std::sync::RwLock::new(String::new());

/// Finds system Chromium-based browser (Edge, Chrome, Brave) across Windows, macOS, and Linux
pub fn find_system_browser() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        let paths = [
            r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
            r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
            r"C:\Program Files\Google\Chrome\Application\chrome.exe",
            r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",
        ];
        for p in paths {
            let pb = PathBuf::from(p);
            if pb.exists() {
                return Some(pb);
            }
        }
        if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
            let user_chrome = PathBuf::from(&local_app_data).join(r"Google\Chrome\Application\chrome.exe");
            if user_chrome.exists() {
                return Some(user_chrome);
            }
            let user_edge = PathBuf::from(&local_app_data).join(r"Microsoft\Edge\Application\msedge.exe");
            if user_edge.exists() {
                return Some(user_edge);
            }
        }
    }

    #[cfg(target_os = "macos")]
    {
        let paths = [
            "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
            "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
            "/Applications/Brave Browser.app/Contents/MacOS/Brave Browser",
            "/Applications/Chromium.app/Contents/MacOS/Chromium",
        ];
        for p in paths {
            let pb = PathBuf::from(p);
            if pb.exists() {
                return Some(pb);
            }
        }
    }

    #[cfg(target_os = "linux")]
    {
        let binaries = [
            "google-chrome",
            "google-chrome-stable",
            "chromium",
            "chromium-browser",
            "microsoft-edge",
            "brave-browser",
        ];
        for b in binaries {
            if let Ok(out) = Command::new("which").arg(b).output() {
                if out.status.success() {
                    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
                    if !s.is_empty() {
                        return Some(PathBuf::from(s));
                    }
                }
            }
        }
    }

    None
}

/// Helper to find a free TCP port for remote debugging
fn find_free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .and_then(|l| l.local_addr())
        .map(|a| a.port())
        .unwrap_or(9444)
}

type CdpWsStream = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;
static CDP_CONN: Mutex<Option<(String, CdpWsStream)>> = Mutex::const_new(None);

async fn cdp_send_recv_on_stream(
    ws_stream: &mut CdpWsStream,
    current_id: u64,
    req_text: &str,
) -> Result<Value, String> {
    ws_stream
        .send(Message::Text(req_text.to_string()))
        .await
        .map_err(|e| format!("Failed to send CDP message: {}", e))?;

    let timeout_duration = Duration::from_secs(10);
    let start = Instant::now();
    while start.elapsed() < timeout_duration {
        match tokio::time::timeout(Duration::from_secs(3), ws_stream.next()).await {
            Ok(Some(Ok(msg))) => {
                if let Message::Text(txt) = msg {
                    if let Ok(v) = serde_json::from_str::<Value>(&txt) {
                        if v.get("id").and_then(|id| id.as_u64()) == Some(current_id) {
                            if let Some(err) = v.get("error") {
                                return Err(err.to_string());
                            }
                            return Ok(v.get("result").cloned().unwrap_or(json!({})));
                        }
                    }
                } else if matches!(msg, Message::Close(_)) {
                    return Err("CDP WS closed".to_string());
                }
            }
            Ok(Some(Err(e))) => return Err(format!("WS receive error: {}", e)),
            Ok(None) => return Err("CDP WS stream ended".to_string()),
            Err(_) => break,
        }
    }
    Ok(json!({}))
}

/// Helper function to execute a CDP command over a persistent WebSocket connection
async fn cdp_send_recv(
    ws_url: &str,
    msg_id: &mut u64,
    method: &str,
    params: Value,
) -> Result<Value, String> {
    *msg_id += 1;
    let current_id = *msg_id;
    let req_text = json!({
        "id": current_id,
        "method": method,
        "params": params
    })
    .to_string();

    let mut conn_guard = CDP_CONN.lock().await;
    if let Some((ref cached_url, ref mut stream)) = *conn_guard {
        if cached_url == ws_url {
            match cdp_send_recv_on_stream(stream, current_id, &req_text).await {
                Ok(v) => return Ok(v),
                Err(e) if e.starts_with('{') => return Err(e), // CDP JSON error, keep socket alive
                Err(_) => {
                    *conn_guard = None;
                }
            }
        } else {
            *conn_guard = None;
        }
    }

    let (mut ws_stream, _) = tokio::time::timeout(
        Duration::from_secs(4),
        connect_async(ws_url),
    )
    .await
    .map_err(|_| "WebSocket connect timed out".to_string())?
    .map_err(|e| format!("CDP WS connect error: {}", e))?;

    let res = cdp_send_recv_on_stream(&mut ws_stream, current_id, &req_text).await;
    if res.is_ok() || matches!(&res, Err(e) if e.starts_with('{')) {
        *conn_guard = Some((ws_url.to_string(), ws_stream));
    }
    res
}

/// Forcefully removes a directory even if temporary lock handles exist
pub fn remove_dir_forceful(path: &Path) -> std::io::Result<()> {
    if !path.exists() {
        return Ok(());
    }
    if std::fs::remove_dir_all(path).is_ok() {
        return Ok(());
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("cmd")
            .args(["/C", "rmdir", "/S", "/Q", &path.to_string_lossy()])
            .creation_flags(0x08000000) // CREATE_NO_WINDOW
            .status();
    }
    if !path.exists() {
        Ok(())
    } else {
        std::fs::remove_dir_all(path)
    }
}

/// Forcefully terminates a process and all of its spawned child processes on Windows/Unix
pub fn kill_process_tree(child: &mut Child) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let pid = child.id();
        let _ = std::process::Command::new("taskkill")
            .args(["/F", "/T", "/PID", &pid.to_string()])
            .creation_flags(0x08000000) // CREATE_NO_WINDOW
            .output();
    }
    let _ = child.kill();
    let _ = child.wait();
}

pub fn static_profile_dir() -> PathBuf {
    std::env::temp_dir().join("decia_session")
}

/// Cleans up any stale dynamic numbered profile directories from previous versions
pub fn cleanup_all_profiles() {
    let temp_root = std::env::temp_dir();
    let Ok(entries) = std::fs::read_dir(&temp_root) else { return; };
    for entry in entries.flatten() {
        if let Ok(ft) = entry.file_type() {
            if ft.is_dir() {
                let name = entry.file_name();
                let name_str = name.to_string_lossy();
                // Purge any legacy or dynamic numbered directories (e.g. decia_profile_1234, decia_browser_profile_5678)
                if name_str.starts_with("decia_profile_") || name_str.starts_with("decia_browser_profile_") {
                    let _ = remove_dir_forceful(&entry.path());
                }
            }
        }
    }
}

/// Terminate any orphaned browser processes (e.g. from prior crashes or restarts)
/// that are holding the static decia_session profile lock, and clean up lockfiles.
pub fn kill_orphaned_browser_processes() {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("powershell")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                "Get-CimInstance Win32_Process -Filter \"Name = 'msedge.exe' or Name = 'chrome.exe' or Name = 'brave.exe'\" | Where-Object { $_.CommandLine -like '*decia_session*' } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force }"
            ])
            .creation_flags(0x08000000) // CREATE_NO_WINDOW
            .output();
    }
    #[cfg(not(windows))]
    {
        let _ = std::process::Command::new("pkill")
            .args(["-9", "-f", "decia_session"])
            .output();
    }

    let profile = static_profile_dir();
    if profile.exists() {
        for lock_name in ["lockfile", "SingletonLock", "SingletonCookie", "SingletonSocket"] {
            let lf = profile.join(lock_name);
            if lf.exists() {
                let _ = std::fs::remove_file(&lf);
            }
        }
    }
}

/// Initializes or returns the active browser session
async fn ensure_running_browser() -> Result<String, String> {
    let mut guard = BROWSER_SESSION.lock().await;
    if let Some(ref mut session) = *guard {
        // Check if process still alive
        if let Ok(None) = session.process.try_wait() {
            session.last_active = Instant::now();
            return Ok(session.ws_url.clone());
        }
    }

    // Clean up any stale/dead previous session handle
    if let Some(mut old_session) = guard.take() {
        kill_process_tree(&mut old_session.process);
    }

    // Clean up any old dynamic numbered directories from earlier versions
    cleanup_all_profiles();

    // Terminate any leftover orphaned browser processes holding decia_session
    kill_orphaned_browser_processes();

    let bin = find_system_browser()
        .ok_or_else(|| "No Chromium-based browser (Edge, Chrome, Brave) found on the system.".to_string())?;

    let port = find_free_port();
    let profile_dir = static_profile_dir();
    let _ = std::fs::create_dir_all(&profile_dir);

    let mut cmd = Command::new(&bin);
    cmd.arg(format!("--remote-debugging-port={}", port))
        .arg("--remote-allow-origins=*")
        .arg("--remote-debugging-address=127.0.0.1")
        .arg("--headless=new")
        .arg("--disable-gpu")
        .arg("--no-first-run")
        .arg("--no-default-browser-check")
        .arg("--disable-blink-features=AutomationControlled")
        .arg("--incognito")
        .arg("--disk-cache-size=1")
        .arg("--media-cache-size=1")
        .arg("--disable-gpu-shader-disk-cache")
        .arg("--disable-application-cache")
        .arg("--disable-background-networking")
        .arg("--disable-component-update")
        .arg("--disable-sync")
        .arg("--disable-default-apps")
        .arg("--disable-extensions")
        .arg("--metrics-recording-only")
        .arg("--lang=fa-IR,fa,en-US,en")
        .arg("--window-size=1080,1350")
        .arg(r#"--user-agent=Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36"#)
        .arg(format!("--user-data-dir={}", profile_dir.display()))
        .arg("about:blank");

    let mut child = cmd.spawn().map_err(|e| format!("Failed to spawn browser binary: {}", e))?;

    // Wait for CDP endpoint to become ready
    let client = reqwest::Client::builder()
        .timeout(Duration::from_millis(1500))
        .no_proxy()
        .build()
        .unwrap_or_default();

    let mut ws_url = String::new();
    let start_wait = Instant::now();
    while start_wait.elapsed() < Duration::from_secs(12) {
        if let Ok(Some(status)) = child.try_wait() {
            return Err(format!("Browser process exited prematurely with status: {}", status));
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
        if let Ok(res) = client.get(format!("http://127.0.0.1:{}/json/version", port)).send().await {
            if let Ok(v) = res.json::<Value>().await {
                if let Some(u) = v.get("webSocketDebuggerUrl").and_then(|x| x.as_str()) {
                    ws_url = u.to_string();
                    break;
                }
            }
        }
    }

    if ws_url.is_empty() {
        kill_process_tree(&mut child);
        return Err("Browser remote debugging endpoint did not initialize in time.".to_string());
    }

    // Now get the page target WS URL
    let mut page_ws_url = ws_url.clone();
    if let Ok(res) = client.get(format!("http://127.0.0.1:{}/json/list", port)).send().await {
        if let Ok(targets) = res.json::<Vec<Value>>().await {
            if let Some(target) = targets.iter().find(|t| t.get("type").and_then(|s| s.as_str()) == Some("page")) {
                if let Some(p_url) = target.get("webSocketDebuggerUrl").and_then(|s| s.as_str()) {
                    page_ws_url = p_url.to_string();
                }
            }
        }
    }

    // Apply anti-detection stealth scripts
    let mut msg_id = 0;
    let stealth_script = r#"
        Object.defineProperty(navigator, 'webdriver', { get: () => undefined });
        window.chrome = { runtime: {}, loadTimes: function() {}, csi: function() {}, app: {} };
        const originalQuery = window.navigator.permissions.query;
        if (originalQuery) {
            window.navigator.permissions.query = (parameters) => (
                parameters.name === 'notifications' ?
                    Promise.resolve({ state: Notification.permission }) :
                    originalQuery(parameters)
            );
        }
    "#;
    let _ = cdp_send_recv(&page_ws_url, &mut msg_id, "Page.enable", json!({})).await;
    let _ = cdp_send_recv(&page_ws_url, &mut msg_id, "DOM.enable", json!({})).await;
    let _ = cdp_send_recv(&page_ws_url, &mut msg_id, "Runtime.enable", json!({})).await;
    let _ = cdp_send_recv(&page_ws_url, &mut msg_id, "Network.enable", json!({})).await;
    let _ = cdp_send_recv(&page_ws_url, &mut msg_id, "Network.setExtraHTTPHeaders", json!({
        "headers": {
            "Accept-Language": "en-US,en;q=0.9,fa;q=0.8"
        }
    })).await;

    // Pre-emptively set GDPR / Cookie consent rejection cookies for Google to prevent European consent walls
    let consent_domains = [".google.com", ".google.nl", ".google.co.uk", ".google.de", ".google.fr"];
    for dom in consent_domains {
        let _ = cdp_send_recv(&page_ws_url, &mut msg_id, "Network.setCookie", json!({
            "name": "SOCS",
            "value": "CAESHAgBEhJnd3NfMjAyMzA4MTAtMF9SQzIaAmVuIAEaBgiAo_CmBg",
            "domain": dom,
            "path": "/",
            "secure": true,
            "httpOnly": false,
            "sameSite": "Lax"
        })).await;
        let _ = cdp_send_recv(&page_ws_url, &mut msg_id, "Network.setCookie", json!({
            "name": "CONSENT",
            "value": "PENDING+999",
            "domain": dom,
            "path": "/",
            "secure": true,
            "httpOnly": false,
            "sameSite": "Lax"
        })).await;
    }

    let _ = cdp_send_recv(&page_ws_url, &mut msg_id, "Page.addScriptToEvaluateOnNewDocument", json!({
        "source": stealth_script
    })).await;
    let _ = cdp_send_recv(&page_ws_url, &mut msg_id, "Emulation.setDeviceMetricsOverride", json!({
        "width": 1080,
        "height": 1350,
        "deviceScaleFactor": 1,
        "mobile": false
    })).await;

    let session = RunningBrowser {
        process: child,
        ws_url: page_ws_url.clone(),
        _port: port,
        _profile_dir: profile_dir,
        state: BrowserState {
            is_active: true,
            url: "about:blank".to_string(),
            title: "Blank".to_string(),
            ..Default::default()
        },
        msg_id,
        last_active: Instant::now(),
    };

    *guard = Some(session);
    Ok(page_ws_url)
}

/// JS snippet to extract compact a11y tree and clickable element coordinates
const EXTRACTOR_SCRIPT: &str = r#"
(() => {
    const isVisible = (el) => {
        if (!el) return false;
        const rect = el.getBoundingClientRect();
        if (rect.width === 0 || rect.height === 0) return false;
        const style = window.getComputedStyle(el);
        return style.display !== 'none' && style.visibility !== 'hidden' && style.opacity !== '0';
    };

    const host = window.location.hostname.toLowerCase();
    const isGoogle = host.includes('google.');
    const isBing = host.includes('bing.');
    const isDuckDuckGo = host.includes('duckduckgo.');

    // Boilerplate filters per search engine to save tokens
    const googleFilter = [
        'terms', 'privacy', 'how search works', 'business', 'advertising', 'about',
        'i\'m feeling lucky', 'ik doe een gok', 'instellingen', 'voorwaarden',
        'ons derde decennium', 'over', 'store', 'spraakgestuurd', 'zoeken op afbeelding',
        'gesproken zoekopdracht', 'ai-modus', 'meer opties', 'hulp', 'help',
        'feedback', 'send feedback', 'consumer information', 'dark theme', 'safety',
        'afbeeldingen', 'inloggen', 'sign in', 'nederland', 'adverteren', 'bedrijf',
        'hoe werkt zoeken', 'privacyvoorwaarden'
    ];

    const bingFilter = [
        'privacy and cookies', 'legal', 'advertise', 'about our ads', 'help',
        'feedback', 'msn', 'outlook', 'rewards', 'terms of use'
    ];

    const ddgFilter = [
        'about duckduckgo', 'privacy policy', 'twitter', 'reddit', 'help',
        'newsletter', 'careers', 'spread duckduckgo'
    ];

    const isFilteredOut = (text) => {
        const t = text.toLowerCase().trim();
        if (isGoogle && googleFilter.some(k => t === k || t.startsWith(k + ' ') || t.endsWith(' ' + k))) return true;
        if (isBing && bingFilter.some(k => t === k || t.startsWith(k + ' ') || t.endsWith(' ' + k))) return true;
        if (isDuckDuckGo && ddgFilter.some(k => t === k || t.startsWith(k + ' ') || t.endsWith(' ' + k))) return true;
        return false;
    };

    const isContainer = (el) => {
        if (!el || !el.tagName) return true;
        const tag = el.tagName.toLowerCase();
        if (['body', 'html', 'main', 'header', 'footer', 'nav', 'form', 'article', 'section'].includes(tag)) return true;
        if (tag === 'div' && el.children.length > 2) return true;
        return false;
    };

    // Prevent target="_blank" so all links and popups open in the same in-app view
    try {
        document.querySelectorAll('a[target]').forEach(a => a.removeAttribute('target'));
        window.open = function(url) { if (url) window.location.href = url; return window; };
    } catch(e) {}

    const selectors = 'a[href], button, input, select, textarea, [role="button"], [role="link"], [role="checkbox"], [role="tab"], [role="menuitem"], [tabindex]:not([tabindex="-1"]), h1, h2, h3, h4, [role="heading"], a[id*="download" i], button[id*="download" i], a[class*="download" i], button[class*="download" i]';
    const elements = document.querySelectorAll(selectors);
    const interactive = [];
    const elementsMap = [];
    let idx = 1;

    elements.forEach(el => {
        if (!isVisible(el)) return;
        if (isContainer(el)) return;
        
        // Strip Google Translate wrappers from links if present
        if (el.tagName && el.tagName.toLowerCase() === 'a' && el.href) {
            try {
                if (el.href.includes('.translate.goog')) {
                    const parsed = new URL(el.href);
                    const origHost = parsed.hostname.replace(/\.translate\.goog$/, '').replace(/-/g, '.');
                    el.href = 'https://' + origHost + parsed.pathname + parsed.search;
                }
            } catch(e) {}
        }

        let text = (el.innerText || el.getAttribute('aria-label') || el.getAttribute('placeholder') || el.getAttribute('title') || (el.querySelector('img') ? el.querySelector('img').alt : '') || el.value || '').trim();
        text = text.replace(/\s+/g, ' ').slice(0, 80);
        const tag = el.tagName.toLowerCase();
        let role = tag === 'a' ? 'link' : tag;
        if (tag === 'input') {
            role = 'input:' + (el.type || 'text');
        } else if (tag === 'textarea') {
            role = 'searchbox';
        } else if (tag === 'h1' || tag === 'h2' || tag === 'h3' || tag === 'h4') {
            role = 'heading';
        } else if (el.getAttribute('role')) {
            role = el.getAttribute('role');
        } else if (el.id && el.id.toLowerCase().includes('download')) {
            role = 'section';
        }

        // Filter out empty buttons or links with no descriptive text or label
        if ((role === 'link' || role === 'button' || role === 'heading') && !text) return;

        // Filter out search engine footer/boilerplate items to reduce token usage
        if (isFilteredOut(text)) return;

        // Tag DOM element with unique index for bulletproof click, focus & scroll targeting
        try {
            el.setAttribute('data-decia-idx', idx.toString());
        } catch(e) {}

        const rect = el.getBoundingClientRect();
        let targetHref = '';
        if (el.tagName && el.tagName.toLowerCase() === 'a' && el.href && !el.href.startsWith('javascript:')) {
            targetHref = el.href;
        }
        const hrefInfo = targetHref ? ` (href: "${targetHref.slice(0, 100)}")` : '';
        interactive.push(`[${idx}] ${role} "${text}"${hrefInfo}`);
        elementsMap.push({
            index: idx,
            role: role,
            text: text,
            x: Math.round(rect.left + rect.width / 2),
            y: Math.round(rect.top + rect.height / 2),
            rect: {
                x: Math.round(rect.left),
                y: Math.round(rect.top),
                width: Math.round(rect.width),
                height: Math.round(rect.height)
            }
        });
        idx++;
    });

    // Collect performance resource network logs
    const perfLogs = [];
    try {
        const entries = window.performance.getEntriesByType('resource');
        entries.slice(-25).reverse().forEach(e => {
            perfLogs.push({
                url: e.name,
                method: e.initiatorType ? e.initiatorType.toUpperCase() : 'GET',
                status: e.responseStatus || 200,
                mime_type: e.initiatorType || '',
                timestamp: Math.round(e.startTime || Date.now())
            });
        });
    } catch(e) {}

    // Detect browser error pages (e.g. site can't be reached, connection timeout)
    let pageError = null;
    const docTitle = document.title || '';
    const currentHref = window.location.href || '';
    const bodyText = (document.body ? document.body.innerText : '') || '';

    const errI18n = typeof __decia_err_i18n !== 'undefined' ? __decia_err_i18n : {};
    const targetUrlOverride = typeof __decia_target_url !== 'undefined' ? __decia_target_url : '';

    if (currentHref.startsWith('chrome-error://') || docTitle.includes('ERR_') || docTitle.includes('can’t be reached') || docTitle.includes('can\'t be reached') || docTitle.includes('Problem loading page') || bodyText.includes('ERR_CONNECTION') || bodyText.includes('ERR_NAME_NOT_RESOLVED') || bodyText.includes('This site can’t be reached') || bodyText.includes('This site can\'t be reached')) {
        let code = 'ERR_CONNECTION_FAILED';
        const m = (docTitle + ' ' + bodyText).match(/ERR_[A-Z0-9_]+/);
        if (m) code = m[0];
        pageError = code + ': This site cannot be reached';
        const displayUrl = targetUrlOverride || (currentHref.startsWith('chrome-error://') ? (window.location.search ? decodeURIComponent(window.location.search.replace(/^\?/, '')) : '') : currentHref) || 'Unknown URL';

        const cleanLogs = perfLogs.filter(p => !p.url.startsWith('chrome-error://'));
        cleanLogs.unshift({
            url: displayUrl,
            method: 'GET',
            status: 0,
            mime_type: code + ' (Failed)',
            timestamp: Date.now()
        });
        perfLogs.length = 0;
        perfLogs.push(...cleanLogs);

        // Replace Edge default error screen with minimal Decia error card
        try {
            if (!document.getElementById('decia-error-wrapper')) {
                const pageTitle = errI18n.pageTitle || 'This site can\'t be reached - Decia';
                const mainHeading = errI18n.mainHeading || 'This site can\'t be reached';
                const descText = errI18n.descText || 'The server took too long to respond or is unreachable. Check your connection or the URL.';
                const retryBtnText = errI18n.retryBtnText || 'Try Again';
                const dir = errI18n.dir || 'ltr';

                document.title = pageTitle;
                document.documentElement.innerHTML = `
                <head>
                  <meta charset="utf-8">
                  <title>${pageTitle}</title>
                  <style>
                    * { box-sizing: border-box; margin: 0; padding: 0; }
                    body {
                      background-color: #0b0f19 !important;
                      color: #f1f5f9 !important;
                      font-family: system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif;
                      height: 100vh;
                      width: 100vw;
                      display: flex;
                      align-items: center;
                      justify-content: center;
                      overflow: hidden;
                      direction: ${dir};
                      padding: 1.5rem;
                    }
                    .decia-card {
                      background: rgba(18, 24, 38, 0.98);
                      border: 1px solid rgba(255, 255, 255, 0.08);
                      border-radius: 1rem;
                      padding: 1.8rem 1.6rem;
                      max-width: 440px;
                      width: 100%;
                      text-align: center;
                      box-shadow: 0 20px 45px rgba(0, 0, 0, 0.6);
                    }
                    .decia-icon {
                      width: 44px;
                      height: 44px;
                      margin: 0 auto 0.9rem;
                      border-radius: 50%;
                      background: rgba(239, 68, 68, 0.12);
                      border: 1px solid rgba(239, 68, 68, 0.25);
                      display: flex;
                      align-items: center;
                      justify-content: center;
                      color: #ef4444;
                    }
                    h2 { font-size: 1.05rem; font-weight: 700; color: #f8fafc; margin-bottom: 0.5rem; }
                    p.target-url {
                      font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
                      font-size: 0.78rem;
                      color: #94a3b8;
                      margin-bottom: 0.65rem;
                      word-break: break-all;
                      direction: ltr;
                      background: rgba(0, 0, 0, 0.3);
                      border: 1px solid rgba(255, 255, 255, 0.05);
                      padding: 0.35rem 0.6rem;
                      border-radius: 0.4rem;
                    }
                    p.desc { font-size: 0.8rem; color: #64748b; margin-bottom: 1rem; line-height: 1.5; }
                    .code-chip {
                      display: inline-block;
                      font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
                      font-size: 0.74rem;
                      font-weight: 600;
                      color: #fca5a5;
                      background: rgba(239, 68, 68, 0.08);
                      border: 1px solid rgba(239, 68, 68, 0.2);
                      padding: 0.22rem 0.6rem;
                      border-radius: 0.4rem;
                      margin-bottom: 1.15rem;
                      direction: ltr;
                    }
                    .btn-retry {
                      background: #38bdf8;
                      color: #0b0f19;
                      font-weight: 700;
                      font-size: 0.82rem;
                      padding: 0.5rem 1.4rem;
                      border: none;
                      border-radius: 0.5rem;
                      cursor: pointer;
                      transition: filter 0.15s ease;
                    }
                    .btn-retry:hover { filter: brightness(1.15); }
                  </style>
                </head>
                <body id="decia-error-wrapper">
                  <div class="decia-card">
                    <div class="decia-icon">
                      <svg width="22" height="22" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2">
                        <circle cx="12" cy="12" r="10"></circle>
                        <line x1="12" y1="8" x2="12" y2="12"></line>
                        <line x1="12" y1="16" x2="12.01" y2="16"></line>
                      </svg>
                    </div>
                    <h2>${mainHeading}</h2>
                    <p class="target-url">${displayUrl}</p>
                    <p class="desc">${descText}</p>
                    <div><span class="code-chip">${code}</span></div>
                    <div>
                      <button type="button" class="btn-retry" onclick="window.location.reload()">${retryBtnText}</button>
                    </div>
                  </div>
                </body>
                `;
            }
        } catch(e) {}
    }

    // Detect bot challenges and CAPTCHAs (e.g. Google sorry/index, Cloudflare)
    let isBotChallenge = false;
    let challengeType = null;
    const bodyLower = bodyText.toLowerCase();
    const titleLower = docTitle.toLowerCase();
    const hrefLower = currentHref.toLowerCase();

    if (hrefLower.includes('/sorry/index') || hrefLower.includes('captcha') || titleLower.includes('unusual traffic') || bodyLower.includes('unusual traffic from your computer network') || bodyLower.includes('our systems have detected automated queries') || document.querySelector('form[action*="sorry"], div#recaptcha, iframe[src*="recaptcha"]')) {
        isBotChallenge = true;
        challengeType = 'google_bot_challenge';
    } else if (bodyLower.includes('checking your browser') || (bodyLower.includes('cloudflare') && (bodyLower.includes('turnstile') || bodyLower.includes('please wait') || titleLower.includes('just a moment')))) {
        isBotChallenge = true;
        challengeType = 'cloudflare_challenge';
    }

    const scrollY = Math.round(window.scrollY || window.pageYOffset || 0);
    const innerHeight = Math.round(window.innerHeight || document.documentElement.clientHeight || 0);
    const scrollHeight = Math.round(Math.max(
        document.body ? document.body.scrollHeight : 0,
        document.documentElement ? document.documentElement.scrollHeight : 0,
        document.body ? document.body.offsetHeight : 0,
        document.documentElement ? document.documentElement.offsetHeight : 0
    ));
    const maxScroll = Math.max(0, scrollHeight - innerHeight);
    const scrollPercent = maxScroll > 0 ? Math.min(100, Math.round((scrollY / maxScroll) * 100)) : 100;
    const atTop = scrollY <= 15;
    const atBottom = maxScroll <= 15 || scrollY >= (maxScroll - 15);

    const returnUrl = (currentHref.startsWith('chrome-error://') && targetUrlOverride) ? targetUrlOverride : window.location.href;

    return {
        title: document.title || '',
        url: returnUrl,
        interactive: interactive.slice(0, 60),
        elements: elementsMap.slice(0, 60),
        network_logs: perfLogs.slice(0, 30),
        error: pageError,
        is_bot_challenge: isBotChallenge,
        challenge_type: challengeType,
        scroll_y: scrollY,
        max_scroll: maxScroll,
        scroll_percent: scrollPercent,
        at_bottom: atBottom,
        at_top: atTop
    };
})()
"#;

/// JS snippet to automatically reject cookie / GDPR / data access consent and switch language to English
const SANITIZER_SCRIPT: &str = r#"
(() => {
    let acted = false;
    let action = 'none';

    const triggerClick = (el) => {
        try {
            el.scrollIntoView({ behavior: 'instant', block: 'center' });
            el.focus();
            const opts = { bubbles: true, cancelable: true, view: window, buttons: 1 };
            try { el.dispatchEvent(new PointerEvent('pointerdown', opts)); } catch(e) {}
            try { el.dispatchEvent(new MouseEvent('mousedown', opts)); } catch(e) {}
            try { el.dispatchEvent(new PointerEvent('pointerup', opts)); } catch(e) {}
            try { el.dispatchEvent(new MouseEvent('mouseup', opts)); } catch(e) {}
            try { el.dispatchEvent(new MouseEvent('click', opts)); } catch(e) {}
            if (typeof el.click === 'function') {
                el.click();
            }
            return true;
        } catch(e) {
            return false;
        }
    };

    // Gather all accessible frames/documents
    const docs = [document];
    try {
        document.querySelectorAll('iframe').forEach(f => {
            try {
                const idoc = f.contentDocument || f.contentWindow.document;
                if (idoc) docs.push(idoc);
            } catch(e) {}
        });
    } catch(e) {}

    const rejectTerms = [
        'alles afwijzen', 'afwijzen', 'weigeren', 'alles weigeren',
        'reject all', 'reject', 'decline all', 'decline',
        'alle ablehnen', 'ablehnen',
        'tout refuser', 'refuser',
        'rechazar todo', 'rechazar',
        'rifiuta tutto', 'rifiuta',
        'رد همه', 'رد کردن', 'رد',
        'opt out', 'dismiss', 'disagree', 'use necessary only', 'only necessary'
    ];

    // 1. REJECT COOKIE CONSENT / GDPR / DATA ACCESS REQUESTS
    for (const d of docs) {
        if (acted) break;

        // Dedicated check for European Google consent reject button ID (#W0wltc), jsname="tWT92d", or consent forms
        const gReject = d.getElementById('W0wltc') || 
                        d.querySelector('button[jsname="tWT92d"]') ||
                        d.querySelector('button[aria-label*="afwijzen" i], button[aria-label*="reject" i], button[aria-label*="ablehnen" i], form[action*="consent"] button');
        if (gReject) {
            if (triggerClick(gReject)) {
                acted = true;
                action = 'rejected_google_eu_consent';
                break;
            }
        }

        const allButtons = Array.from(d.querySelectorAll('button, [role="button"], input[type="button"], input[type="submit"], a, div[role="button"]'));
        for (const btn of allButtons) {
            const text = (btn.innerText || btn.textContent || btn.getAttribute('aria-label') || btn.value || '').trim().toLowerCase();
            if (text && rejectTerms.some(term => text === term || text.startsWith(term + ' ') || text.endsWith(' ' + term) || text.includes(term))) {
                if (triggerClick(btn)) {
                    acted = true;
                    action = 'rejected_consent: ' + text;
                    break;
                }
            }
        }

        if (!acted) {
            try {
                const xp = d.evaluate('.//button[contains(., "Alles afwijzen") or contains(., "Reject all") or contains(., "Alle ablehnen") or contains(., "Tout refuser")] | .//div[@role="button"][contains(., "Alles afwijzen") or contains(., "Reject all")]', d, null, XPathResult.FIRST_ORDERED_NODE_TYPE, null);
                if (xp && xp.singleNodeValue) {
                    if (triggerClick(xp.singleNodeValue)) {
                        acted = true;
                        action = 'rejected_consent_xpath';
                        break;
                    }
                }
            } catch(e) {}
        }
    }

    // 2. SWITCH TO ENGLISH IF NOT ENGLISH ON GOOGLE
    const isGoogleSearchHost = window.location.hostname.toLowerCase().includes('google.');
    const htmlLang = (document.documentElement.lang || '').toLowerCase();
    const isEnglish = htmlLang.startsWith('en');
    if (isGoogleSearchHost && !isEnglish) {
        const englishLink = document.querySelector('#SIvCob a') || 
                            Array.from(document.querySelectorAll('a, button, [role="button"]')).find(el => {
                                const t = (el.innerText || el.textContent || '').trim().toLowerCase();
                                const h = (el.getAttribute('href') || '').toLowerCase();
                                return (t === 'english' || (t.includes('english') && !t.includes('google')) || h.includes('hl=en')) && (h.includes('google.') || h.startsWith('/') || h.startsWith('?'));
                            });
        if (englishLink) {
            if (triggerClick(englishLink)) {
                acted = true;
                action = action === 'none' ? 'switched_to_english' : (action + ' & switched_to_english');
            }
        }
    }

    return { acted: acted, action: action };
})()
"#;

/// Waits for document.readyState === 'complete' or error page detection
async fn wait_for_page_settle(ws_url: &str, msg_id: &mut u64, max_ms: u64) {
    let start = std::time::Instant::now();
    let timeout = Duration::from_millis(max_ms);
    while start.elapsed() < timeout {
        tokio::time::sleep(Duration::from_millis(250)).await;
        let check = cdp_send_recv(
            ws_url,
            msg_id,
            "Runtime.evaluate",
            json!({
                "expression": "({ ready: document.readyState === 'complete', isErr: window.location.href.startsWith('chrome-error://') || (document.title && document.title.includes('ERR_')) || (document.body && (document.body.innerText.includes('ERR_CONNECTION') || document.body.innerText.includes('ERR_NAME_NOT_RESOLVED') || document.body.innerText.includes('This site can’t be reached'))) })",
                "returnByValue": true
            })
        ).await;
        if let Ok(res) = check {
            let val = res.get("result").and_then(|r| r.get("value"));
            let is_err = val.and_then(|v| v.get("isErr")).and_then(|b| b.as_bool()).unwrap_or(false);
            if is_err {
                break;
            }
            let is_ready = val.and_then(|v| v.get("ready")).and_then(|b| b.as_bool()).unwrap_or(false);
            if is_ready {
                break;
            }
        }
    }
    tokio::time::sleep(Duration::from_millis(300)).await;
}

/// Pre-flight sanitization for search engines and consent walls:
/// 1. Auto-reject cookie consent / GDPR data access dialogs
/// 2. Auto-switch to English if language option is present
pub async fn sanitize_search_engine_and_consent(ws_url: &str, msg_id: &mut u64) -> Result<bool, String> {
    let eval_res = cdp_send_recv(
        ws_url,
        msg_id,
        "Runtime.evaluate",
        json!({
            "expression": SANITIZER_SCRIPT,
            "returnByValue": true,
            "awaitPromise": true
        })
    ).await?;

    let val = eval_res.get("result").and_then(|r| r.get("value")).cloned().unwrap_or(json!({}));
    let acted = val.get("acted").and_then(|v| v.as_bool()).unwrap_or(false);
    if acted {
        tokio::time::sleep(Duration::from_millis(700)).await;
        let _ = cdp_send_recv(
            ws_url,
            msg_id,
            "Runtime.evaluate",
            json!({
                "expression": SANITIZER_SCRIPT,
                "returnByValue": true,
                "awaitPromise": true
            })
        ).await;
        tokio::time::sleep(Duration::from_millis(350)).await;
    }
    Ok(acted)
}

/// Updates internal page metadata and takes screenshot
async fn refresh_browser_state(
    ws_url: &str,
    msg_id: &mut u64,
) -> Result<(String, String, Vec<String>, Vec<InteractiveElement>, String, Vec<NetworkLogItem>, Option<String>, bool, Option<String>, i32, i32, u32, bool, bool), String> {
    let settings = crate::storage::read_settings();
    let lang = settings.resolve_lang("");
    let err_i18n = json!({
        "pageTitle": crate::i18n::t(lang, crate::i18n::Msg::BrowserPageTitle),
        "mainHeading": crate::i18n::t(lang, crate::i18n::Msg::BrowserSiteCantBeReached),
        "descText": crate::i18n::t(lang, crate::i18n::Msg::BrowserErrorDesc),
        "retryBtnText": crate::i18n::t(lang, crate::i18n::Msg::BrowserRetryBtn),
        "dir": if lang.is_fa() { "rtl" } else { "ltr" },
    });
    let last_target = LAST_TARGET_URL.read().map(|l| l.clone()).unwrap_or_default();
    let eval_expr = format!(
        "var __decia_err_i18n = {}; var __decia_target_url = {:?};\n{}",
        err_i18n, last_target, EXTRACTOR_SCRIPT
    );

    // 1. Evaluate extractor script
    let eval_res = cdp_send_recv(
        ws_url,
        msg_id,
        "Runtime.evaluate",
        json!({
            "expression": eval_expr,
            "returnByValue": true,
            "awaitPromise": true
        })
    ).await?;

    let val = eval_res.get("result").and_then(|r| r.get("value")).cloned().unwrap_or(json!({}));
    let title = val.get("title").and_then(|s| s.as_str()).unwrap_or("").to_string();
    let mut url = val.get("url").and_then(|s| s.as_str()).unwrap_or("").to_string();
    if (url.is_empty() || url.starts_with("chrome-error://")) && !last_target.is_empty() {
        url = last_target.clone();
    }
    let interactive: Vec<String> = val.get("interactive")
        .and_then(|arr| serde_json::from_value(arr.clone()).ok())
        .unwrap_or_default();
    let elements: Vec<InteractiveElement> = val.get("elements")
        .and_then(|arr| serde_json::from_value(arr.clone()).ok())
        .unwrap_or_default();
    let mut network_logs: Vec<NetworkLogItem> = val.get("network_logs")
        .and_then(|arr| serde_json::from_value(arr.clone()).ok())
        .unwrap_or_default();
    for l in &mut network_logs {
        if l.url.starts_with("chrome-error://") && !last_target.is_empty() {
            l.url = last_target.clone();
        }
    }
    let error: Option<String> = val.get("error").and_then(|v| v.as_str()).map(|s| s.to_string());
    let is_bot_challenge = val.get("is_bot_challenge").and_then(|v| v.as_bool()).unwrap_or(false);
    let challenge_type = val.get("challenge_type").and_then(|v| v.as_str()).map(|s| s.to_string());
    let scroll_y = val.get("scroll_y").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
    let max_scroll = val.get("max_scroll").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
    let scroll_percent = val.get("scroll_percent").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
    let at_bottom = val.get("at_bottom").and_then(|v| v.as_bool()).unwrap_or(false);
    let at_top = val.get("at_top").and_then(|v| v.as_bool()).unwrap_or(true);

    // 2. Capture screenshot as fast JPEG
    let shot_res = cdp_send_recv(
        ws_url,
        msg_id,
        "Page.captureScreenshot",
        json!({
            "format": "jpeg",
            "quality": 52,
            "optimizeForSpeed": true
        })
    ).await;

    let screenshot = match shot_res {
        Ok(res) => {
            if let Some(b64) = res.get("data").and_then(|s| s.as_str()) {
                format!("data:image/jpeg;base64,{}", b64)
            } else {
                String::new()
            }
        }
        Err(_) => String::new(),
    };

    Ok((url, title, interactive, elements, screenshot, network_logs, error, is_bot_challenge, challenge_type, scroll_y, max_scroll, scroll_percent, at_bottom, at_top))
}

static LOCAL_PORT_BRIDGES: Mutex<Option<HashMap<u16, u16>>> = Mutex::const_new(None);

/// Helper to parse local URL and extract host, port, and path_and_query
pub fn parse_local_port(url_str: &str) -> Option<(String, u16, String)> {
    let stripped = url_str.strip_prefix("http://").or_else(|| url_str.strip_prefix("https://"))?;
    let (host_port, path_query) = match stripped.find('/') {
        Some(idx) => (&stripped[..idx], &stripped[idx..]),
        None => (stripped, ""),
    };
    let (host, port_str) = match host_port.find(':') {
        Some(idx) => (&host_port[..idx], &host_port[idx + 1..]),
        None => (host_port, if url_str.starts_with("https://") { "443" } else { "80" }),
    };
    let host_lower = host.to_lowercase();
    if host_lower == "localhost" || host_lower == "127.0.0.1" || host_lower == "0.0.0.0" || host_lower == "10.255.255.254" || host_lower == "::1" || host_lower == "[::1]" {
        if let Ok(port) = port_str.parse::<u16>() {
            return Some((host.to_string(), port, path_query.to_string()));
        }
    }
    None
}

/// Creates or returns an existing Windows-native loopback TCP bridge for the given local port.
/// Bridges connections from a local port on Windows (accepted by Edge) to the target server port (e.g. running in WSL or host),
/// completely bypassing Windows Hyper-V mirrored socket timeouts and Chromium loopback isolation.
pub async fn get_or_create_local_bridge(target_port: u16) -> Result<u16, String> {
    let mut guard = LOCAL_PORT_BRIDGES.lock().await;
    let bridges = guard.get_or_insert_with(HashMap::new);
    if let Some(&bridge_port) = bridges.get(&target_port) {
        if let Ok(Ok(_)) = tokio::time::timeout(
            Duration::from_millis(400),
            tokio::net::TcpStream::connect(("127.0.0.1", bridge_port))
        ).await {
            return Ok(bridge_port);
        }
    }

    // Verify target port is actively listening on loopback (retry up to 4 times / 2s total for dev servers coming up)
    let mut connected = false;
    for _ in 0..4 {
        if let Ok(Ok(_)) = tokio::time::timeout(
            Duration::from_millis(500),
            tokio::net::TcpStream::connect(("127.0.0.1", target_port))
        ).await {
            connected = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(300)).await;
    }

    if !connected {
        return Err(format!("No local server is responding on port {}. Please verify that the server is started and running.", target_port));
    }

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await
        .map_err(|e| format!("Failed to bind local loopback bridge: {}", e))?;
    let bridge_port = listener.local_addr()
        .map_err(|e| format!("Failed to get bridge local address: {}", e))?.port();

    tokio::spawn(async move {
        loop {
            match listener.accept().await {
                Ok((mut client_stream, _)) => {
                    let target_addr = format!("127.0.0.1:{}", target_port);
                    tokio::spawn(async move {
                        if let Ok(mut target_stream) = tokio::net::TcpStream::connect(&target_addr).await {
                            let _ = tokio::io::copy_bidirectional(&mut client_stream, &mut target_stream).await;
                        }
                    });
                }
                Err(_) => break,
            }
        }
    });

    bridges.insert(target_port, bridge_port);
    Ok(bridge_port)
}

fn percent_decode_str(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let h1 = (bytes[i + 1] as char).to_digit(16);
            let h2 = (bytes[i + 2] as char).to_digit(16);
            if let (Some(a), Some(b)) = (h1, h2) {
                out.push((a * 16 + b) as u8);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn encode_file_url_path(p: &str) -> String {
    let norm = p.replace('\\', "/");
    let mut out = String::from("file:///");
    let trimmed = norm.trim_start_matches('/');
    for b in trimmed.as_bytes() {
        match b {
            b' ' => out.push_str("%20"),
            b'#' => out.push_str("%23"),
            b'?' => out.push_str("%3F"),
            b'%' => out.push_str("%25"),
            _ => out.push(*b as char),
        }
    }
    out
}

fn is_local_file_target(s: &str) -> bool {
    let lower = s.to_ascii_lowercase();
    if lower.starts_with("file://") || s.starts_with('/') {
        return true;
    }
    let b = s.as_bytes();
    b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/')
}

fn resolve_sandboxed_local_browser_url(
    raw: &str,
    settings: &crate::storage::Settings,
) -> Result<String, String> {
    let mut path_str = raw.trim().to_string();
    let lower = path_str.to_ascii_lowercase();
    if lower.starts_with("file://") {
        let rest = &path_str[7..];
        let rest_lc = rest.to_ascii_lowercase();
        let after_host = if let Some(r) = rest_lc.strip_prefix("localhost/") {
            &rest[(rest.len() - r.len())..]
        } else if rest.starts_with('/') {
            &rest[1..]
        } else {
            return Err("Sandbox blocked: remote UNC file:// host is not allowed".to_string());
        };
        let decoded = percent_decode_str(after_host);
        if cfg!(windows) {
            path_str = decoded;
        } else {
            path_str = format!("/{}", decoded.trim_start_matches('/'));
        }
    }

    if path_str.starts_with(r"\\") || path_str.starts_with("//") {
        return Err("Sandbox blocked: UNC network paths are not allowed".to_string());
    }

    if cfg!(windows) && path_str.starts_with("/mnt/") && path_str.len() >= 7 {
        let b = path_str.as_bytes();
        if b[5].is_ascii_alphabetic() && b[6] == b'/' {
            let drive = (b[5] as char).to_ascii_uppercase();
            path_str = format!("{}:/{}", drive, &path_str[7..]);
        }
    }

    if crate::sandbox::is_protected_decia_path(&path_str) {
        return Err("Sandbox blocked: access to protected Decia database/settings files is denied".to_string());
    }

    let norm_lc = path_str.replace('\\', "/").to_ascii_lowercase();
    for bad in [
        "/.ssh/", "/.aws/", "/.gnupg/", "/.env", "/.npmrc", "/.pypirc",
        "/id_rsa", "/id_ed25519", "/credentials", "/etc/shadow", "/etc/passwd",
        "/windows/system32/config",
    ] {
        if norm_lc.contains(bad) || norm_lc.ends_with("/.env") {
            return Err("Sandbox blocked: access to sensitive system or credential files is denied".to_string());
        }
    }

    let p = std::path::Path::new(&path_str);
    if !p.exists() {
        return Err(format!("Local file not found: {}", path_str));
    }

    let canon = std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let mut canon_str = canon.to_string_lossy().to_string();
    if canon_str.starts_with(r"\\?\") {
        canon_str = canon_str[4..].to_string();
    }

    if crate::sandbox::is_protected_decia_path(&canon_str) {
        return Err("Sandbox blocked: access to protected Decia database/settings files is denied".to_string());
    }

    let access_mode = settings.access_level.as_deref().unwrap_or("ask");
    if crate::sandbox::SandboxMode::from_access_mode(access_mode) == crate::sandbox::SandboxMode::Restricted {
        let proj_root = std::fs::canonicalize(crate::projects::projects_dir())
            .unwrap_or_else(|_| crate::projects::projects_dir());
        let mut proj_str = proj_root.to_string_lossy().to_string();
        if proj_str.starts_with(r"\\?\") {
            proj_str = proj_str[4..].to_string();
        }
        let canon_cmp = canon_str.replace('\\', "/").to_ascii_lowercase();
        let proj_cmp = proj_str.replace('\\', "/").to_ascii_lowercase();
        if !canon_cmp.starts_with(&proj_cmp) {
            return Err("Sandbox blocked (restricted mode): local browser navigation is limited to the projects workspace".to_string());
        }
    }

    Ok(encode_file_url_path(&canon_str))
}

/// Navigates to a URL
/// Mirror agent-driven navigation into the visible native child WebView (when supported).
/// Opens hidden (`0x0`) if the child WebView is not yet created so it never pops over Compose.
fn sync_child_browser_url(url: &str) {
    let trimmed = url.trim();
    if trimmed.is_empty() || trimmed == "about:blank" || trimmed.starts_with("chrome-error://") {
        return;
    }
    let child_st = crate::platform::get_child_browser_state();
    if !child_st.supported {
        return;
    }
    if child_st.active {
        if child_st.url != trimmed {
            crate::platform::send_child_browser_cmd(crate::platform::ChildBrowserCmd::Navigate {
                url: trimmed.to_string(),
            });
        }
    } else {
        crate::platform::send_child_browser_cmd(crate::platform::ChildBrowserCmd::Open {
            url: trimmed.to_string(),
            x: 0.0,
            y: 0.0,
            w: 0.0,
            h: 0.0,
        });
    }
}

/// Extract rendered visible text from the currently loaded page.
/// Routes to the visible native Child WebView on desktop; falls back to CDP in web mode.
pub async fn browser_get_visible_text(max_chars: usize) -> String {
    let child_st = crate::platform::get_child_browser_state();
    if child_st.supported && child_st.active {
        let js = r#"
            if (!document.body) return '';
            const sy = window.scrollY || window.pageYOffset || 0;
            const vh = window.innerHeight || 800;
            if (sy > 80) {
                const out = [];
                const seen = new Set();
                const blocks = document.querySelectorAll('h1,h2,h3,h4,p,li,tr,article,[role="row"]');
                for (const el of blocks) {
                    const r = el.getBoundingClientRect();
                    if (r.height <= 0 || r.width <= 0) continue;
                    if (r.bottom < -120 || r.top > vh + 240) continue;
                    if (el.children.length > 0 && el.tagName === 'ARTICLE') continue;
                    const t = (el.innerText || '').replace(/[ \t]{2,}/g, ' ').replace(/\n{2,}/g, ' | ').trim();
                    if (t && t.length > 2 && !seen.has(t)) {
                        seen.add(t);
                        out.push(t);
                    }
                }
                if (out.length > 0) return out.join('\n');
            }
            return (document.body.innerText || '').replace(/[ \t]{2,}/g, ' ').replace(/\n{3,}/g, '\n\n').trim();
        "#.to_string();
        if let Ok(val) = crate::platform::eval_child_browser_js(js, 4000).await {
            if let Some(txt) = val.as_str() {
                let t = txt.trim();
                if t.chars().count() > max_chars {
                    let clipped: String = t.chars().take(max_chars).collect();
                    return format!("{}…", clipped);
                }
                return t.to_string();
            }
        }
        return String::new();
    }

    let ws_opt = {
        let guard = BROWSER_SESSION.lock().await;
        guard.as_ref().map(|s| s.ws_url.clone())
    };
    let Some(ws_url) = ws_opt else {
        return String::new();
    };
    let mut msg_id = 9100u64;
    let expr = r#"(() => {
        if (!document.body) return '';
        const sy = window.scrollY || window.pageYOffset || 0;
        const vh = window.innerHeight || 800;
        if (sy > 80) {
            const topBound = -200;
            const botBound = vh + 400;
            const out = [];
            const seen = new Set();
            const blocks = document.querySelectorAll('h1,h2,h3,h4,p,li,tr,article,section,[role="row"]');
            for (const el of blocks) {
                const r = el.getBoundingClientRect();
                if (r.height <= 0 || r.width <= 0) continue;
                if (r.bottom < topBound || r.top > botBound) continue;
                if (el.children.length > 0 && (el.tagName === 'SECTION' || el.tagName === 'ARTICLE')) continue;
                const t = (el.innerText || '').replace(/[ \t]{2,}/g, ' ').replace(/\n{2,}/g, ' | ').trim();
                if (t && t.length > 2 && !seen.has(t)) {
                    seen.add(t);
                    out.push(t);
                }
            }
            if (out.length > 0) return out.join('\n');
        }
        const raw = document.body.innerText || '';
        return raw.replace(/[ \t]{2,}/g, ' ').replace(/\n{3,}/g, '\n\n').trim();
    })()"#;
    let Ok(res) = cdp_send_recv(
        &ws_url,
        &mut msg_id,
        "Runtime.evaluate",
        json!({ "expression": expr, "returnByValue": true }),
    )
    .await
    else {
        return String::new();
    };
    let txt = res
        .pointer("/result/value")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    if txt.chars().count() > max_chars {
        let clipped: String = txt.chars().take(max_chars).collect();
        format!("{}…", clipped)
    } else {
        txt.to_string()
    }
}

static LAST_CHILD_STATE: std::sync::RwLock<Option<BrowserState>> = std::sync::RwLock::new(None);

fn parse_interactive_to_elements(lines: &[String]) -> Vec<InteractiveElement> {
    lines
        .iter()
        .filter_map(|line| {
            let rest = line.strip_prefix('[')?;
            let (idx_s, after) = rest.split_once("] ")?;
            let index = idx_s.parse::<usize>().ok()?;
            let (role, rest2) = after.split_once(' ').unwrap_or((after, ""));
            let text = if let Some(q) = rest2.strip_prefix('"') {
                q.split('"').next().unwrap_or("").to_string()
            } else {
                rest2.trim().to_string()
            };
            Some(InteractiveElement {
                index,
                role: role.to_string(),
                text,
                x: 0,
                y: 0,
                rect: ElementRect { x: 0.0, y: 0.0, width: 0.0, height: 0.0 },
            })
        })
        .collect()
}

async fn child_extract_state(last_action: &str) -> Result<BrowserState, String> {
    let js = r#"
        const sel = 'a,button,input,textarea,select,[role="button"],[role="link"],[role="searchbox"]';
        const seen = new Set();
        const ordered = [];
        const pushFrom = (root) => {
            if (!root) return;
            for (const el of root.querySelectorAll(sel)) {
                if (!seen.has(el)) { seen.add(el); ordered.push(el); }
            }
        };
        // 1. Search inputs first
        for (const el of document.querySelectorAll('input[type="search"],[role="searchbox"],textarea')) {
            if (!seen.has(el)) { seen.add(el); ordered.push(el); }
        }
        // 2. Main content / search results next
        document.querySelectorAll('#rso,#search,main,[role="main"],article').forEach(pushFrom);
        // 3. Everything else
        pushFrom(document);

        const interactive = [];
        let idx = 1;
        for (const el of ordered) {
            if (idx > 30) break;
            const r = el.getBoundingClientRect();
            if (r.width <= 1 || r.height <= 1) continue;
            const tag = el.tagName.toLowerCase();
            const role = el.getAttribute('role') || (tag === 'a' ? 'link' : (tag === 'input' ? (el.type || 'input') : tag));
            const rawTxt = (el.innerText || el.getAttribute('aria-label') || el.getAttribute('placeholder') || el.getAttribute('title') || '').replace(/\s+/g, ' ').trim();
            const text = rawTxt.slice(0, 65);
            if (!text && tag !== 'input' && tag !== 'textarea') continue;
            const low = text.toLowerCase();
            if (low === 'skip to main content' || low === 'accessibility help' || low === 'google apps') continue;
            el.setAttribute('data-decia-idx', String(idx));
            const href = (tag === 'a' && el.href) ? el.href.slice(0, 95) : '';
            interactive.push('[' + idx + '] ' + role + (text ? ' "' + text + '"' : '') + (href ? ' (' + href + ')' : ''));
            idx++;
        }
        const sy = Math.round(window.scrollY || window.pageYOffset || 0);
        const vh = Math.round(window.innerHeight || 800);
        const sh = Math.round(Math.max(document.documentElement.scrollHeight || 0, (document.body && document.body.scrollHeight) || 0));
        const maxS = Math.max(0, sh - vh);
        const pct = maxS > 0 ? Math.min(100, Math.round((sy / maxS) * 100)) : 0;
        const __rawTitle = document.title || '';
        return {
            url: location.href || '',
            title: __rawTitle.startsWith('__DECIA_EV') ? (window.__deciaOldTitle || '') : __rawTitle,
            scroll_y: sy,
            max_scroll: maxS,
            scroll_percent: pct,
            at_top: sy <= 8,
            at_bottom: maxS <= 8 || sy >= maxS - 12,
            interactive
        };
    "#.to_string();
    let v = crate::platform::eval_child_browser_js(js, 8000).await?;
    if let Some(err) = v.get("__err").and_then(|x| x.as_str()) {
        return Err(err.to_string());
    }
    let interactive: Vec<String> = v
        .get("interactive")
        .and_then(|x| x.as_array())
        .map(|arr| arr.iter().filter_map(|s| s.as_str().map(String::from)).collect())
        .unwrap_or_default();
    let elements = parse_interactive_to_elements(&interactive);
    let st = BrowserState {
        is_active: true,
        url: v.get("url").and_then(|x| x.as_str()).unwrap_or("").to_string(),
        title: v.get("title").and_then(|x| x.as_str()).unwrap_or("").to_string(),
        screenshot: String::new(),
        interactive,
        elements,
        network_logs: Vec::new(),
        last_action: last_action.to_string(),
        error: None,
        is_bot_challenge: false,
        challenge_type: None,
        scroll_y: v.get("scroll_y").and_then(|x| x.as_i64()).unwrap_or(0) as i32,
        max_scroll: v.get("max_scroll").and_then(|x| x.as_i64()).unwrap_or(0) as i32,
        scroll_percent: v.get("scroll_percent").and_then(|x| x.as_u64()).unwrap_or(0) as u32,
        at_top: v.get("at_top").and_then(|x| x.as_bool()).unwrap_or(true),
        at_bottom: v.get("at_bottom").and_then(|x| x.as_bool()).unwrap_or(false),
    };
    if let Ok(mut g) = LAST_CHILD_STATE.write() {
        *g = Some(st.clone());
    }
    Ok(st)
}

async fn child_wait_settle(max_ms: u64) {
    let start = std::time::Instant::now();
    tokio::time::sleep(Duration::from_millis(250)).await;
    while start.elapsed().as_millis() < max_ms as u128 {
        if !crate::platform::get_child_browser_state().loading {
            break;
        }
        tokio::time::sleep(Duration::from_millis(140)).await;
    }
    tokio::time::sleep(Duration::from_millis(450)).await;
}

pub async fn browser_navigate(raw_url: &str) -> Result<BrowserState, String> {
    let settings = crate::storage::read_settings();
    if !settings.is_browser_automation_enabled() {
        return Err("Browser Automation is disabled in Settings > Features".to_string());
    }
    let child_st = crate::platform::get_child_browser_state();
    if child_st.supported {
        let trimmed = raw_url.trim();
        let target = if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
            trimmed.to_string()
        } else {
            format!("https://{}", trimmed)
        };
        if child_st.active {
            crate::platform::send_child_browser_cmd(crate::platform::ChildBrowserCmd::Navigate {
                url: target.clone(),
            });
        } else {
            crate::platform::send_child_browser_cmd(crate::platform::ChildBrowserCmd::Open {
                url: target.clone(),
                x: 0.0,
                y: 0.0,
                w: 0.0,
                h: 0.0,
            });
        }
        child_wait_settle(7000).await;
        return child_extract_state("Navigated").await;
    }
    let settings = crate::storage::read_settings();
    if !settings.is_browser_automation_enabled() {
        return Err("Browser Automation is disabled in Settings > Features".to_string());
    }

    let mut target_url = raw_url.trim()
        .trim_matches(|c: char| c == '`' || c == '"' || c == '\'' || c == '<' || c == '>')
        .replace("http: //", "http://")
        .replace("https: //", "https://")
        .replace("file: //", "file://")
        .trim()
        .to_string();

    if is_local_file_target(&target_url) {
        target_url = resolve_sandboxed_local_browser_url(&target_url, &settings)?;
    } else if !target_url.starts_with("http://") && !target_url.starts_with("https://") && !target_url.starts_with("about:") {
        let lower = target_url.to_lowercase();
        if lower.starts_with("localhost") || lower.starts_with("127.0.0.1") || lower.starts_with("0.0.0.0") || lower.starts_with("10.255.255.254") {
            target_url = format!("http://{}", target_url);
        } else {
            target_url = format!("https://{}", target_url);
        }
    }
    if let Ok(mut l) = LAST_TARGET_URL.write() {
        *l = target_url.clone();
    }

    let ws_url = ensure_running_browser().await?;
    let mut guard = BROWSER_SESSION.lock().await;
    let session = guard.as_mut().ok_or_else(|| "Browser session not available".to_string())?;

    if target_url.contains("google.") {
        for dom in [".google.com", ".google.nl", ".google.co.uk", ".google.de"] {
            let _ = cdp_send_recv(&ws_url, &mut session.msg_id, "Network.setCookie", json!({
                "name": "SOCS",
                "value": "CAESHAgBEhJnd3NfMjAyMzA4MTAtMF9SQzIaAmVuIAEaBgiAo_CmBg",
                "domain": dom,
                "path": "/",
                "secure": true,
                "httpOnly": false,
                "sameSite": "Lax"
            })).await;
            let _ = cdp_send_recv(&ws_url, &mut session.msg_id, "Network.setCookie", json!({
                "name": "CONSENT",
                "value": "PENDING+999",
                "domain": dom,
                "path": "/",
                "secure": true,
                "httpOnly": false,
                "sameSite": "Lax"
            })).await;
        }
    }

    let (nav_url, is_bridged) = if let Some((_orig_host, target_port, path_query)) = parse_local_port(&target_url) {
        match get_or_create_local_bridge(target_port).await {
            Ok(b_port) => (format!("http://127.0.0.1:{}{}", b_port, path_query), true),
            Err(_e) => {
                let lang = crate::storage::read_settings().resolve_lang("");
                let msg = crate::i18n::browser_no_local_server(lang, target_port);
                session.state.is_active = true;
                session.state.url = target_url.clone();
                session.state.title = crate::i18n::t(lang, crate::i18n::Msg::BrowserSiteCantBeReached).to_string();
                session.state.error = Some(msg.clone());
                session.state.last_action = "Connection Failed".to_string();
                return Ok(session.state.clone());
            }
        }
    } else {
        (target_url.clone(), false)
    };

    let nav_res = cdp_send_recv(
        &ws_url,
        &mut session.msg_id,
        "Page.navigate",
        json!({ "url": nav_url })
    ).await?;

    if let Some(err_txt) = nav_res.get("errorText").and_then(|s| s.as_str()) {
        let err_str = err_txt.to_string();
        let lang = crate::storage::read_settings().resolve_lang("");
        let log_item = NetworkLogItem {
            url: target_url.clone(),
            method: "GET".to_string(),
            status: 0,
            mime_type: format!("{} (Failed)", err_str),
            timestamp: std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0),
        };
        session.state.is_active = true;
        session.state.url = target_url.clone();
        session.state.title = crate::i18n::t(lang, crate::i18n::Msg::BrowserSiteCantBeReached).to_string();
        session.state.network_logs = vec![log_item];
        session.state.error = Some(format!("{}: Could not reach {}", err_str, target_url));
        session.state.last_action = format!("Failed: {}", err_str);
        return Ok(session.state.clone());
    }

    // Allow page to load & paint (up to 7000ms for slow/failing connections)
    wait_for_page_settle(&ws_url, &mut session.msg_id, 7000).await;

    // Check & dismiss consent (e.g. "Alles afwijzen", "Reject all") / switch to English if needed on search engines
    let target_lower = target_url.to_lowercase();
    if target_lower.contains("google.") || target_lower.contains("bing.") || target_lower.contains("duckduckgo.") {
        for _ in 0..2 {
            if let Ok(true) = sanitize_search_engine_and_consent(&ws_url, &mut session.msg_id).await {
                wait_for_page_settle(&ws_url, &mut session.msg_id, 2500).await;
            } else {
                break;
            }
        }
    }

    let mut state_tuple = refresh_browser_state(&ws_url, &mut session.msg_id).await?;
    if state_tuple.3.is_empty() && state_tuple.6.is_none() {
        tokio::time::sleep(Duration::from_millis(600)).await;
        if let Ok(retry) = refresh_browser_state(&ws_url, &mut session.msg_id).await {
            if !retry.3.is_empty() || retry.6.is_some() {
                state_tuple = retry;
            }
        }
    }
    let (mut url, title, interactive, elements, screenshot, mut network_logs, error, is_bot_challenge, challenge_type, scroll_y, max_scroll, scroll_percent, at_bottom, at_top) = state_tuple;

    if (url.is_empty() || url.starts_with("chrome-error://")) && !target_url.is_empty() {
        url = target_url.clone();
    }
    if is_bridged {
        url = target_url.clone();
        for log in &mut network_logs {
            if log.url.contains("127.0.0.1:") {
                log.url = target_url.clone();
            }
        }
    }

    session.state = BrowserState {
        is_active: true,
        url,
        title,
        screenshot,
        interactive,
        elements,
        network_logs,
        last_action: if error.is_some() { "Connection Failed".to_string() } else { "Navigated".to_string() },
        error: error.clone(),
        is_bot_challenge,
        challenge_type,
        scroll_y,
        max_scroll,
        scroll_percent,
        at_bottom,
        at_top,
    };

    sync_child_browser_url(&session.state.url);

    Ok(session.state.clone())
}

/// Clicks an element by index or coordinates
pub async fn browser_click(element_index: usize) -> Result<BrowserState, String> {
    let settings = crate::storage::read_settings();
    if !settings.is_browser_automation_enabled() {
        return Err("Browser Automation is disabled in Settings > Features".to_string());
    }
    let child_st = crate::platform::get_child_browser_state();
    if child_st.supported && child_st.active {
        let js = format!(
            "const el = document.querySelector('[data-decia-idx=\"{}\"]'); if (!el) return {{ ok: false }}; el.scrollIntoView({{ behavior: 'smooth', block: 'center' }}); await new Promise(r => setTimeout(r, 180)); el.click(); return {{ ok: true }};",
            element_index
        );
        let _ = crate::platform::eval_child_browser_js(js, 4000).await?;
        child_wait_settle(3500).await;
        return child_extract_state("Clicked").await;
    }

    let mut guard = BROWSER_SESSION.lock().await;
    let session = guard.as_mut().ok_or_else(|| "Browser session not active".to_string())?;
    let ws_url = session.ws_url.clone();

    let target_elem = session.state.elements.iter().find(|e| e.index == element_index)
        .cloned()
        .ok_or_else(|| format!("Element with index [{}] not found on page.", element_index))?;

    // 1. Scroll element into center of viewport, strip target="_blank", and dispatch clean click
    let click_script = format!(r#"
    (() => {{
        const el = document.querySelector('[data-decia-idx="{}"]');
        if (!el) return {{ found: false, x: 0, y: 0, href: null, isLink: false }};
        el.scrollIntoView({{ behavior: 'instant', block: 'center' }});
        const rect = el.getBoundingClientRect();
        const link = el.tagName === 'A' ? el : el.closest('a');
        if (link) {{
            link.removeAttribute('target');
            link.target = '_self';
        }}
        try {{ el.focus(); }} catch(e) {{}}
        try {{ el.click(); }} catch(e) {{}}
        const href = (link && link.href && !link.href.startsWith('javascript:')) ? link.href : null;
        return {{
            found: true,
            x: Math.round(rect.left + rect.width / 2),
            y: Math.round(rect.top + rect.height / 2),
            href: href,
            isLink: !!link
        }};
    }})()
    "#, element_index);

    let eval_res = cdp_send_recv(
        &ws_url,
        &mut session.msg_id,
        "Runtime.evaluate",
        json!({
            "expression": click_script,
            "returnByValue": true
        })
    ).await;

    let mut click_x = target_elem.x;
    let mut click_y = target_elem.y;
    let mut target_href: Option<String> = None;
    let mut is_link = false;

    if let Ok(ref res) = eval_res {
        if let Some(val) = res.get("result").and_then(|r| r.get("value")) {
            if let Some(x) = val.get("x").and_then(|v| v.as_i64()) {
                if x > 0 { click_x = x as i32; }
            }
            if let Some(y) = val.get("y").and_then(|v| v.as_i64()) {
                if y > 0 { click_y = y as i32; }
            }
            target_href = val.get("href").and_then(|v| v.as_str()).map(|s| s.to_string());
            is_link = val.get("isLink").and_then(|v| v.as_bool()).unwrap_or(false);
        }
    }

    // 2. Dispatch natural mouse events at centered coordinates if not a standard link
    if !is_link && click_x > 0 && click_y > 0 {
        let _ = cdp_send_recv(&ws_url, &mut session.msg_id, "Input.dispatchMouseEvent", json!({
            "type": "mouseMoved", "x": click_x, "y": click_y
        })).await;

        let _ = cdp_send_recv(&ws_url, &mut session.msg_id, "Input.dispatchMouseEvent", json!({
            "type": "mousePressed", "x": click_x, "y": click_y, "button": "left", "clickCount": 1
        })).await;

        tokio::time::sleep(Duration::from_millis(60)).await;

        let _ = cdp_send_recv(&ws_url, &mut session.msg_id, "Input.dispatchMouseEvent", json!({
            "type": "mouseReleased", "x": click_x, "y": click_y, "button": "left", "clickCount": 1
        })).await;
    }

    // 3. Fallback direct navigation if target is a link and page did not start navigation within 400ms
    if let Some(ref href) = target_href {
        tokio::time::sleep(Duration::from_millis(400)).await;
        let url_check = cdp_send_recv(&ws_url, &mut session.msg_id, "Runtime.evaluate", json!({
            "expression": "window.location.href",
            "returnByValue": true
        })).await;
        let cur_url = url_check.ok().and_then(|r| r.get("result").and_then(|v| v.get("value")).and_then(|s| s.as_str()).map(|s| s.to_string())).unwrap_or_default();
        if !cur_url.is_empty() && cur_url == session.state.url && cur_url != *href && !href.starts_with("javascript:") {
            let _ = cdp_send_recv(&ws_url, &mut session.msg_id, "Page.navigate", json!({ "url": href })).await;
        }
    }

    // Wait for document ready state and network settle
    wait_for_page_settle(&ws_url, &mut session.msg_id, 3500).await;

    // Check & dismiss consent ONLY if on search engine domain
    let cur_url_check = cdp_send_recv(&ws_url, &mut session.msg_id, "Runtime.evaluate", json!({
        "expression": "window.location.href",
        "returnByValue": true
    })).await;
    let new_url = cur_url_check.ok().and_then(|r| r.get("result").and_then(|v| v.get("value")).and_then(|s| s.as_str()).map(|s| s.to_string())).unwrap_or_default().to_lowercase();
    if new_url.contains("google.") || new_url.contains("bing.") || new_url.contains("duckduckgo.") {
        let _ = sanitize_search_engine_and_consent(&ws_url, &mut session.msg_id).await;
    }

    // Brief settle debounce after click
    tokio::time::sleep(Duration::from_millis(80)).await;

    let mut state_tuple = refresh_browser_state(&ws_url, &mut session.msg_id).await?;
    if state_tuple.3.is_empty() && state_tuple.6.is_none() {
        tokio::time::sleep(Duration::from_millis(250)).await;
        if let Ok(retry) = refresh_browser_state(&ws_url, &mut session.msg_id).await {
            if !retry.3.is_empty() || retry.6.is_some() {
                state_tuple = retry;
            }
        }
    }
    let (url, title, interactive, elements, screenshot, network_logs, error, is_bot_challenge, challenge_type, scroll_y, max_scroll, scroll_percent, at_bottom, at_top) = state_tuple;

    session.state = BrowserState {
        is_active: true,
        url,
        title,
        screenshot,
        interactive,
        elements,
        network_logs,
        last_action: format!("Clicked [{}] {} \"{}\"", target_elem.index, target_elem.role, target_elem.text),
        error,
        is_bot_challenge,
        challenge_type,
        scroll_y,
        max_scroll,
        scroll_percent,
        at_bottom,
        at_top,
    };

    sync_child_browser_url(&session.state.url);

    Ok(session.state.clone())
}

/// Clicks at exact coordinates on page
pub async fn browser_click_coords(x: i32, y: i32) -> Result<BrowserState, String> {
    let settings = crate::storage::read_settings();
    if !settings.is_browser_automation_enabled() {
        return Err("Browser Automation is disabled in Settings > Features".to_string());
    }

    let mut guard = BROWSER_SESSION.lock().await;
    let session = guard.as_mut().ok_or_else(|| "Browser session not active".to_string())?;
    let ws_url = session.ws_url.clone();

    let _ = cdp_send_recv(&ws_url, &mut session.msg_id, "Input.dispatchMouseEvent", json!({
        "type": "mouseMoved", "x": x, "y": y
    })).await;

    let _ = cdp_send_recv(&ws_url, &mut session.msg_id, "Input.dispatchMouseEvent", json!({
        "type": "mousePressed", "x": x, "y": y, "button": "left", "clickCount": 1
    })).await;

    tokio::time::sleep(Duration::from_millis(50)).await;

    let _ = cdp_send_recv(&ws_url, &mut session.msg_id, "Input.dispatchMouseEvent", json!({
        "type": "mouseReleased", "x": x, "y": y, "button": "left", "clickCount": 1
    })).await;

    wait_for_page_settle(&ws_url, &mut session.msg_id, 800).await;

    let mut state_tuple = refresh_browser_state(&ws_url, &mut session.msg_id).await?;
    if state_tuple.3.is_empty() && state_tuple.6.is_none() {
        tokio::time::sleep(Duration::from_millis(250)).await;
        if let Ok(retry) = refresh_browser_state(&ws_url, &mut session.msg_id).await {
            if !retry.3.is_empty() || retry.6.is_some() {
                state_tuple = retry;
            }
        }
    }
    let (url, title, interactive, elements, screenshot, network_logs, error, is_bot_challenge, challenge_type, scroll_y, max_scroll, scroll_percent, at_bottom, at_top) = state_tuple;

    session.state = BrowserState {
        is_active: true,
        url,
        title,
        screenshot,
        interactive,
        elements,
        network_logs,
        last_action: format!("Clicked at ({}, {})", x, y),
        error,
        is_bot_challenge,
        challenge_type,
        scroll_y,
        max_scroll,
        scroll_percent,
        at_bottom,
        at_top,
    };

    sync_child_browser_url(&session.state.url);

    Ok(session.state.clone())
}

/// Types text into an element
pub async fn browser_type(element_index: usize, text: &str, press_enter: bool) -> Result<BrowserState, String> {
    let settings = crate::storage::read_settings();
    if !settings.is_browser_automation_enabled() {
        return Err("Browser Automation is disabled in Settings > Features".to_string());
    }
    let child_st = crate::platform::get_child_browser_state();
    if child_st.supported && child_st.active {
        let txt_json = serde_json::to_string(text).unwrap_or_else(|_| "\"\"".to_string());
        let js = format!(
            "const el = document.querySelector('[data-decia-idx=\"{}\"]'); if (!el) return {{ ok: false }}; el.scrollIntoView({{ behavior: 'smooth', block: 'center' }}); el.focus(); const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value')?.set || Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype,'value')?.set; if (setter && (el.tagName==='INPUT'||el.tagName==='TEXTAREA')) setter.call(el, {txt}); else el.value = {txt}; el.dispatchEvent(new Event('input',{{bubbles:true}})); el.dispatchEvent(new Event('change',{{bubbles:true}})); if ({enter}) {{ el.dispatchEvent(new KeyboardEvent('keydown',{{key:'Enter',code:'Enter',keyCode:13,which:13,bubbles:true}})); el.dispatchEvent(new KeyboardEvent('keyup',{{key:'Enter',code:'Enter',keyCode:13,which:13,bubbles:true}})); if (el.form) {{ try {{ el.form.requestSubmit ? el.form.requestSubmit() : el.form.submit(); }} catch(_) {{}} }} }} return {{ ok: true }};",
            element_index,
            txt = txt_json,
            enter = if press_enter { "true" } else { "false" }
        );
        let _ = crate::platform::eval_child_browser_js(js, 4000).await?;
        if press_enter {
            child_wait_settle(4500).await;
        } else {
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        return child_extract_state("Typed").await;
    }

    // First click to focus element
    browser_click(element_index).await?;

    let mut guard = BROWSER_SESSION.lock().await;
    let session = guard.as_mut().ok_or_else(|| "Browser session not active".to_string())?;
    let ws_url = session.ws_url.clone();

    // Clear existing text if any before typing
    let clear_script = format!(r#"
    (() => {{
        const el = document.querySelector('[data-decia-idx="{}"]');
        if (el) {{
            try {{ el.focus(); }} catch(e) {{}}
            if ('value' in el) el.value = '';
        }}
    }})()
    "#, element_index);
    let _ = cdp_send_recv(&ws_url, &mut session.msg_id, "Runtime.evaluate", json!({ "expression": clear_script })).await;

    // Insert text via Input.insertText
    let _ = cdp_send_recv(&ws_url, &mut session.msg_id, "Input.insertText", json!({
        "text": text
    })).await;

    if press_enter {
        tokio::time::sleep(Duration::from_millis(100)).await;
        let _ = cdp_send_recv(&ws_url, &mut session.msg_id, "Input.dispatchKeyEvent", json!({
            "type": "keyDown", "windowsVirtualKeyCode": 13, "unmodifiedText": "\r", "text": "\r"
        })).await;
        let _ = cdp_send_recv(&ws_url, &mut session.msg_id, "Input.dispatchKeyEvent", json!({
            "type": "keyUp", "windowsVirtualKeyCode": 13, "unmodifiedText": "\r", "text": "\r"
        })).await;

        // Form submit fallback if Enter key did not navigate
        let submit_script = format!(r#"
        (() => {{
            const el = document.querySelector('[data-decia-idx="{}"]');
            if (el && el.form) {{
                try {{ el.form.submit(); }} catch(e) {{}}
            }}
        }})()
        "#, element_index);
        let _ = cdp_send_recv(&ws_url, &mut session.msg_id, "Runtime.evaluate", json!({ "expression": submit_script })).await;

        wait_for_page_settle(&ws_url, &mut session.msg_id, 1800).await;
    } else {
        tokio::time::sleep(Duration::from_millis(80)).await;
    }

    let mut state_tuple = refresh_browser_state(&ws_url, &mut session.msg_id).await?;
    if state_tuple.3.is_empty() && state_tuple.6.is_none() {
        tokio::time::sleep(Duration::from_millis(700)).await;
        if let Ok(retry) = refresh_browser_state(&ws_url, &mut session.msg_id).await {
            if !retry.3.is_empty() || retry.6.is_some() {
                state_tuple = retry;
            }
        }
    }
    let (url, title, interactive, elements, screenshot, network_logs, error, is_bot_challenge, challenge_type, scroll_y, max_scroll, scroll_percent, at_bottom, at_top) = state_tuple;

    session.state = BrowserState {
        is_active: true,
        url,
        title,
        screenshot,
        interactive,
        elements,
        network_logs,
        last_action: format!("Typed \"{}\" into element [{}]", text, element_index),
        error,
        is_bot_challenge,
        challenge_type,
        scroll_y,
        max_scroll,
        scroll_percent,
        at_bottom,
        at_top,
    };

    sync_child_browser_url(&session.state.url);

    Ok(session.state.clone())
}

/// Scrolls page in given direction ('down', 'up' or pixel delta) with boundary awareness
pub async fn browser_scroll(direction: &str) -> Result<BrowserState, String> {
    let settings = crate::storage::read_settings();
    if !settings.is_browser_automation_enabled() {
        return Err("Browser Automation is disabled in Settings > Features".to_string());
    }
    let child_st = crate::platform::get_child_browser_state();
    if child_st.supported && child_st.active {
        let dy = if direction.eq_ignore_ascii_case("up") {
            -550
        } else if let Ok(v) = direction.parse::<i32>() {
            v
        } else {
            550
        };
        let js = format!("window.scrollBy({{ top: {}, behavior: 'smooth' }}); return {{ ok: true }};", dy);
        let _ = crate::platform::eval_child_browser_js(js, 3000).await?;
        tokio::time::sleep(Duration::from_millis(420)).await;
        return child_extract_state("Scrolled").await;
    }

    let is_up = direction.eq_ignore_ascii_case("up");
    let dy = if is_up {
        -550
    } else if let Ok(val) = direction.parse::<i32>() {
        val
    } else {
        550
    };

    let mut guard = BROWSER_SESSION.lock().await;
    let session = guard.as_mut().ok_or_else(|| "Browser session not active".to_string())?;
    let ws_url = session.ws_url.clone();

    // Check if already at boundary before executing scroll
    if !is_up && session.state.at_bottom {
        session.state.last_action = "Already at bottom of page (100% - cannot scroll down further)".to_string();
        return Ok(session.state.clone());
    }
    if is_up && session.state.at_top {
        session.state.last_action = "Already at top of page (0% - cannot scroll up further)".to_string();
        return Ok(session.state.clone());
    }

    let expr = format!(r#"
    (() => {{
        const beforeY = Math.round(window.scrollY || window.pageYOffset || 0);
        window.scrollBy({{ top: {}, left: 0, behavior: 'instant' }});
        const afterY = Math.round(window.scrollY || window.pageYOffset || 0);
        return {{ beforeY: beforeY, afterY: afterY, moved: Math.abs(afterY - beforeY) > 2 }};
    }})()
    "#, dy);

    let _ = cdp_send_recv(&ws_url, &mut session.msg_id, "Runtime.evaluate", json!({
        "expression": expr,
        "returnByValue": true
    })).await;

    tokio::time::sleep(Duration::from_millis(45)).await;

    let (url, title, interactive, elements, screenshot, network_logs, error, is_bot_challenge, challenge_type, scroll_y, max_scroll, scroll_percent, at_bottom, at_top) = refresh_browser_state(&ws_url, &mut session.msg_id).await?;

    let last_action_str = if at_bottom && !is_up {
        "Scrolled down (Reached end of page: 100%)".to_string()
    } else if at_top && is_up {
        "Scrolled up (Reached top of page: 0%)".to_string()
    } else {
        format!("Scrolled {} (Position: {}%)", direction, scroll_percent)
    };

    session.state = BrowserState {
        is_active: true,
        url,
        title,
        screenshot,
        interactive,
        elements,
        network_logs,
        last_action: last_action_str,
        error,
        is_bot_challenge,
        challenge_type,
        scroll_y,
        max_scroll,
        scroll_percent,
        at_bottom,
        at_top,
    };

    sync_child_browser_url(&session.state.url);

    Ok(session.state.clone())
}

/// Scrolls smoothly directly to a numbered element, heading, or landmark section
pub async fn browser_scroll_to(element_index: usize) -> Result<BrowserState, String> {
    let child_st = crate::platform::get_child_browser_state();
    if child_st.supported && child_st.active {
        let js = format!(
            "const el = document.querySelector('[data-decia-idx=\"{}\"]'); if (el) el.scrollIntoView({{ behavior: 'smooth', block: 'center' }}); return {{ ok: !!el }};",
            element_index
        );
        let _ = crate::platform::eval_child_browser_js(js, 3000).await?;
        tokio::time::sleep(Duration::from_millis(380)).await;
        return child_extract_state("Scrolled").await;
    }
    let ws_url = ensure_running_browser().await?;
    let mut guard = BROWSER_SESSION.lock().await;
    let session = guard.as_mut().ok_or_else(|| "Browser session not active".to_string())?;

    let expr = format!(r#"
    (() => {{
        const el = document.querySelector('[data-decia-idx="{}"]');
        if (el) {{
            el.scrollIntoView({{ behavior: 'instant', block: 'center' }});
            return true;
        }}
        return false;
    }})()
    "#, element_index);

    let _ = cdp_send_recv(&ws_url, &mut session.msg_id, "Runtime.evaluate", json!({
        "expression": expr,
        "returnByValue": true
    })).await;

    tokio::time::sleep(Duration::from_millis(250)).await;

    let (url, title, interactive, elements, screenshot, network_logs, error, is_bot_challenge, challenge_type, scroll_y, max_scroll, scroll_percent, at_bottom, at_top) = refresh_browser_state(&ws_url, &mut session.msg_id).await?;

    session.state = BrowserState {
        is_active: true,
        url,
        title,
        screenshot,
        interactive,
        elements,
        network_logs,
        last_action: format!("Scrolled directly to element [{}] (Position: {}%)", element_index, scroll_percent),
        error,
        is_bot_challenge,
        challenge_type,
        scroll_y,
        max_scroll,
        scroll_percent,
        at_bottom,
        at_top,
    };

    sync_child_browser_url(&session.state.url);

    Ok(session.state.clone())
}

/// Gets the current browser state for UI and Model
pub async fn get_browser_state() -> BrowserState {
    if crate::platform::get_child_browser_state().supported {
        if let Ok(g) = LAST_CHILD_STATE.read() {
            if let Some(ref st) = *g {
                return st.clone();
            }
        }
    }
    let guard = BROWSER_SESSION.lock().await;
    if let Some(ref session) = *guard {
        session.state.clone()
    } else {
        BrowserState::default()
    }
}

fn decode_jpeg_b64(input: &str) -> Option<Vec<u8>> {
    fn val(b: u8) -> Option<u8> {
        match b {
            b'A'..=b'Z' => Some(b - b'A'),
            b'a'..=b'z' => Some(b - b'a' + 26),
            b'0'..=b'9' => Some(b - b'0' + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }
    let bytes: Vec<u8> = input.bytes().filter(|&b| b != b'\r' && b != b'\n' && b != b' ').collect();
    if bytes.is_empty() {
        return None;
    }
    let mut out = Vec::with_capacity(bytes.len() * 3 / 4);
    for chunk in bytes.chunks(4) {
        if chunk.len() < 2 {
            break;
        }
        let a = val(chunk[0])?;
        let b = val(chunk[1])?;
        out.push((a << 2) | (b >> 4));
        if chunk.len() > 2 && chunk[2] != b'=' {
            let c = val(chunk[2])?;
            out.push((b << 4) | (c >> 2));
            if chunk.len() > 3 && chunk[3] != b'=' {
                let d = val(chunk[3])?;
                out.push((c << 6) | d);
            }
        }
    }
    Some(out)
}

/// Captures a raw live JPEG frame over the persistent CDP WebSocket without running DOM extraction.
/// Returns `Some((jpeg_bytes, current_url, is_loading))`.
pub async fn capture_live_frame_jpeg() -> Option<(Vec<u8>, String, bool)> {
    let mut guard = BROWSER_SESSION.try_lock().ok()?;
    let session = guard.as_mut()?;
    if !session.state.is_active {
        return None;
    }
    let ws_url = session.ws_url.clone();
    let shot = cdp_send_recv(
        &ws_url,
        &mut session.msg_id,
        "Page.captureScreenshot",
        json!({
            "format": "jpeg",
            "quality": 58,
            "optimizeForSpeed": true
        }),
    )
    .await
    .ok()?;
    let b64 = shot.get("data").and_then(|v| v.as_str())?;
    let bytes = decode_jpeg_b64(b64)?;

    // Lightweight URL + readyState probe (fast, no DOM walk)
    let mut cur_url = session.state.url.clone();
    let mut is_loading = false;
    if let Ok(meta) = cdp_send_recv(
        &ws_url,
        &mut session.msg_id,
        "Runtime.evaluate",
        json!({
            "expression": "({ u: location.href, r: document.readyState })",
            "returnByValue": true
        }),
    )
    .await
    {
        if let Some(v) = meta.get("result").and_then(|r| r.get("value")) {
            if let Some(u) = v.get("u").and_then(|x| x.as_str()) {
                if !u.is_empty() && !u.starts_with("chrome-error://") && u != "about:blank" {
                    cur_url = u.to_string();
                    session.state.url = cur_url.clone();
                }
            }
            if let Some(r) = v.get("r").and_then(|x| x.as_str()) {
                is_loading = r != "complete";
            }
        }
    }
    Some((bytes, cur_url, is_loading))
}

/// Instant non-blocking user click at exact viewport coordinates (no DOM scrape or sleep!).
pub async fn browser_fast_click(x: i32, y: i32) -> Result<(), String> {
    let settings = crate::storage::read_settings();
    if !settings.is_browser_automation_enabled() {
        return Err("Browser Automation is disabled in Settings > Features".to_string());
    }
    let mut guard = BROWSER_SESSION.lock().await;
    let session = guard.as_mut().ok_or_else(|| "Browser session not active".to_string())?;
    let ws_url = session.ws_url.clone();
    let _ = cdp_send_recv(&ws_url, &mut session.msg_id, "Input.dispatchMouseEvent", json!({
        "type": "mouseMoved", "x": x, "y": y
    })).await;
    let _ = cdp_send_recv(&ws_url, &mut session.msg_id, "Input.dispatchMouseEvent", json!({
        "type": "mousePressed", "x": x, "y": y, "button": "left", "clickCount": 1
    })).await;
    let _ = cdp_send_recv(&ws_url, &mut session.msg_id, "Input.dispatchMouseEvent", json!({
        "type": "mouseReleased", "x": x, "y": y, "button": "left", "clickCount": 1
    })).await;
    session.state.last_action = format!("Clicked ({}, {})", x, y);
    Ok(())
}

/// Instant native CDP mouseWheel scroll at exact viewport coordinates (works in nested containers!).
pub async fn browser_wheel(x: i32, y: i32, dx: i32, dy: i32) -> Result<(), String> {
    let settings = crate::storage::read_settings();
    if !settings.is_browser_automation_enabled() {
        return Err("Browser Automation is disabled in Settings > Features".to_string());
    }
    let mut guard = BROWSER_SESSION.lock().await;
    let session = guard.as_mut().ok_or_else(|| "Browser session not active".to_string())?;
    let ws_url = session.ws_url.clone();
    let _ = cdp_send_recv(&ws_url, &mut session.msg_id, "Input.dispatchMouseEvent", json!({
        "type": "mouseWheel",
        "x": x,
        "y": y,
        "deltaX": dx,
        "deltaY": dy
    })).await;
    Ok(())
}

/// Sends direct keyboard input or special key to the active browser page.
pub async fn browser_send_key(key: &str, text: Option<&str>) -> Result<(), String> {
    let settings = crate::storage::read_settings();
    if !settings.is_browser_automation_enabled() {
        return Err("Browser Automation is disabled in Settings > Features".to_string());
    }
    let mut guard = BROWSER_SESSION.lock().await;
    let session = guard.as_mut().ok_or_else(|| "Browser session not active".to_string())?;
    let ws_url = session.ws_url.clone();

    if let Some(t) = text {
        if !t.is_empty() {
            let _ = cdp_send_recv(&ws_url, &mut session.msg_id, "Input.insertText", json!({ "text": t })).await;
            return Ok(());
        }
    }

    let (vk, txt_opt): (i32, Option<&str>) = match key {
        "Enter" => (13, Some("\r")),
        "Backspace" => (8, None),
        "Tab" => (9, Some("\t")),
        "Escape" => (27, None),
        "ArrowLeft" => (37, None),
        "ArrowUp" => (38, None),
        "ArrowRight" => (39, None),
        "ArrowDown" => (40, None),
        "Delete" => (46, None),
        "Home" => (36, None),
        "End" => (35, None),
        "PageUp" => (33, None),
        "PageDown" => (34, None),
        " " => (32, Some(" ")),
        _ => return Ok(()),
    };
    let mut down = json!({ "type": "keyDown", "key": key, "windowsVirtualKeyCode": vk });
    let mut up = json!({ "type": "keyUp", "key": key, "windowsVirtualKeyCode": vk });
    if let Some(ch) = txt_opt {
        down["text"] = json!(ch);
        down["unmodifiedText"] = json!(ch);
        up["text"] = json!(ch);
        up["unmodifiedText"] = json!(ch);
    }
    let _ = cdp_send_recv(&ws_url, &mut session.msg_id, "Input.dispatchKeyEvent", down).await;
    let _ = cdp_send_recv(&ws_url, &mut session.msg_id, "Input.dispatchKeyEvent", up).await;
    Ok(())
}

/// Runs automated UI / E2E health and assertion checks on a target URL
pub async fn run_ui_e2e_test(raw_url: &str, checks: Option<&str>) -> Result<String, String> {
    let url = raw_url.trim().trim_matches(|c: char| c == '`' || c == '"' || c == '\'');
    if url.is_empty() || url == "MISSING" {
        return Err("Target URL is required for ui_e2e_test".to_string());
    }
    let st = browser_navigate(url).await?;
    let mut issues: Vec<String> = Vec::new();
    if let Some(ref err) = st.error {
        issues.push(format!("Page error: {}", err));
    }
    if st.url.starts_with("chrome-error://") {
        issues.push(format!("Failed to load URL ({})", st.url));
    }
    let http_errors: Vec<String> = st
        .network_logs
        .iter()
        .filter(|l| l.status >= 400)
        .take(8)
        .map(|l| format!("HTTP {} {} {}", l.status, l.method, l.url))
        .collect();
    if !http_errors.is_empty() {
        issues.push(format!("Network errors: {}", http_errors.join("; ")));
    }

    let checks_vec: Vec<String> = checks
        .filter(|s| !s.trim().is_empty() && s.trim() != "EMPTY_CONTENT")
        .map(|s| {
            s.split(',')
                .map(|x| x.trim().to_string())
                .filter(|x| !x.is_empty())
                .collect()
        })
        .unwrap_or_default();

    let mut dom_summary = String::new();
    let ws_opt = {
        let guard = BROWSER_SESSION.lock().await;
        guard.as_ref().map(|s| s.ws_url.clone())
    };
    if let Some(ws_url) = ws_opt {
        let checks_json = serde_json::to_string(&checks_vec).unwrap_or_else(|_| "[]".to_string());
        let expr = format!(
            r#"(() => {{
                const checks = {checks};
                const brokenImgs = Array.from(document.querySelectorAll('img')).filter(i => i.complete && i.naturalWidth === 0).length;
                const overflowX = document.documentElement.scrollWidth > window.innerWidth + 2;
                const textLen = (document.body && document.body.innerText) ? document.body.innerText.trim().length : 0;
                const interactive = document.querySelectorAll('button,a,input,select,textarea').length;
                const bodyText = (document.body && document.body.innerText) ? document.body.innerText : '';
                const checkResults = checks.map(c => {{
                    let ok = false;
                    try {{ ok = !!document.querySelector(c); }} catch (_) {{}}
                    if (!ok) ok = bodyText.includes(c);
                    return {{ check: c, ok }};
                }});
                return {{ ready: document.readyState, textLen, brokenImgs, overflowX, interactive, checkResults }};
            }})()"#,
            checks = checks_json
        );
        let mut msg_id = 9000u64;
        if let Ok(res) = cdp_send_recv(
            &ws_url,
            &mut msg_id,
            "Runtime.evaluate",
            json!({ "expression": expr, "returnByValue": true }),
        )
        .await
        {
            if let Some(val) = res.pointer("/result/value") {
                let ready = val.get("ready").and_then(|v| v.as_str()).unwrap_or("unknown");
                let text_len = val.get("textLen").and_then(|v| v.as_u64()).unwrap_or(0);
                let broken_imgs = val.get("brokenImgs").and_then(|v| v.as_u64()).unwrap_or(0);
                let overflow_x = val.get("overflowX").and_then(|v| v.as_bool()).unwrap_or(false);
                let interactive = val.get("interactive").and_then(|v| v.as_u64()).unwrap_or(0);
                if text_len == 0 {
                    issues.push("Blank page (body text is empty)".to_string());
                }
                if broken_imgs > 0 {
                    issues.push(format!("{} broken image(s) detected", broken_imgs));
                }
                if overflow_x {
                    issues.push("Horizontal overflow detected (scrollWidth > innerWidth)".to_string());
                }
                if let Some(arr) = val.get("checkResults").and_then(|v| v.as_array()) {
                    for item in arr {
                        let c = item.get("check").and_then(|v| v.as_str()).unwrap_or("");
                        let ok = item.get("ok").and_then(|v| v.as_bool()).unwrap_or(false);
                        if !ok {
                            issues.push(format!("Assertion failed: '{}' not found", c));
                        }
                    }
                }
                dom_summary = format!(
                    "readyState={}, textLen={}, interactiveElements={}, brokenImages={}, horizontalOverflow={}",
                    ready, text_len, interactive, broken_imgs, overflow_x
                );
            }
        }
    }

    let status_label = if issues.is_empty() { "PASS" } else { "FAIL" };
    let mut report = format!(
        "UI E2E Test [{}]\nURL: {}\nTitle: {}\nDOM: {}\n",
        status_label, st.url, st.title, dom_summary
    );
    if issues.is_empty() {
        report.push_str("All DOM, layout, and network checks passed.");
    } else {
        report.push_str("Issues:\n");
        for iss in &issues {
            report.push_str(&format!("- {}\n", iss));
        }
    }
    Ok(report)
}

/// Navigate browser history back (delta = -1) or forward (delta = +1).
pub async fn browser_history_step(delta: i32) -> Result<Option<String>, String> {
    let settings = crate::storage::read_settings();
    if !settings.is_browser_automation_enabled() {
        return Err("Browser Automation is disabled in Settings > Features".to_string());
    }
    let mut guard = BROWSER_SESSION.lock().await;
    let session = guard.as_mut().ok_or_else(|| "Browser session not active".to_string())?;
    let ws_url = session.ws_url.clone();
    let hist = cdp_send_recv(&ws_url, &mut session.msg_id, "Page.getNavigationHistory", json!({})).await?;
    let cur_idx = hist.get("currentIndex").and_then(|v| v.as_i64()).unwrap_or(0);
    let entries = hist.get("entries").and_then(|v| v.as_array()).ok_or_else(|| "No history entries".to_string())?;
    let target_idx = cur_idx + delta as i64;
    if target_idx < 0 || target_idx >= entries.len() as i64 {
        return Ok(None);
    }
    let target_entry = &entries[target_idx as usize];
    let Some(entry_id) = target_entry.get("id").and_then(|v| v.as_i64()) else {
        return Ok(None);
    };
    let target_url = target_entry
        .get("url")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let _ = cdp_send_recv(
        &ws_url,
        &mut session.msg_id,
        "Page.navigateToHistoryEntry",
        json!({ "entryId": entry_id }),
    ).await?;
    // Give the page a brief window to commit & paint before returning
    tokio::time::sleep(Duration::from_millis(260)).await;
    if !target_url.is_empty() {
        session.state.url = target_url.clone();
    }
    session.state.last_action = if delta < 0 { "Back".to_string() } else { "Forward".to_string() };
    Ok(Some(target_url))
}

/// Closes the active browser session and terminates process tree (preserving the static tiny profile)
pub async fn close_browser() {
    let mut guard = BROWSER_SESSION.lock().await;
    if let Some(mut session) = guard.take() {
        kill_process_tree(&mut session.process);
    }
    kill_orphaned_browser_processes();
}

/// Closes the active browser session synchronously (preserving the static tiny profile)
pub fn close_browser_sync() {
    if let Ok(mut guard) = BROWSER_SESSION.try_lock() {
        if let Some(mut session) = guard.take() {
            kill_process_tree(&mut session.process);
        }
    }
    kill_orphaned_browser_processes();
}
