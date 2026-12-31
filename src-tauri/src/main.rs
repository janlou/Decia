#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
#[cfg(not(windows))]
use std::time::Duration;
use tauri::Manager;
use tauri::menu::{MenuBuilder, MenuItemBuilder};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::window::{ProgressBarState, ProgressBarStatus};

static WORKING_ACTIVE: AtomicBool = AtomicBool::new(false);
static WORKING_ANIM_GEN: AtomicUsize = AtomicUsize::new(0);

fn is_overlay_label(label: &str) -> bool {
    matches!(label, "voice-overlay" | "dap-overlay" | "dap-cursor-overlay")
}

fn main_app_window(app: &tauri::AppHandle) -> Option<tauri::WebviewWindow> {
    app.webview_windows().into_values().find(|w| !is_overlay_label(w.label()))
}

fn clear_taskbar_progress(app: &tauri::AppHandle) {
    WORKING_ACTIVE.store(false, Ordering::SeqCst);
    WORKING_ANIM_GEN.fetch_add(1, Ordering::SeqCst);
    if let Some(win) = main_app_window(app) {
        let _ = win.set_progress_bar(ProgressBarState {
            status: Some(ProgressBarStatus::None),
            progress: None,
        });
    }
}

/// Reflects the app-wide "any session is working" state on the OS taskbar / dock:
/// - Windows: native indeterminate marquee (`TBPF_INDETERMINATE`) loops by itself.
/// - macOS: Dock tile progress bar (drawn by tao); animated back and forth since
///   macOS has no native marquee.
/// - Linux: Unity launcher progress via libunity (when available); animated too.
fn apply_working_progress(app: &tauri::AppHandle, working: bool) {
    WORKING_ACTIVE.store(working, Ordering::SeqCst);
    let gen = WORKING_ANIM_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    let _ = gen;
    let Some(win) = main_app_window(app) else { return; };
    if !working {
        let _ = win.set_progress_bar(ProgressBarState {
            status: Some(ProgressBarStatus::None),
            progress: None,
        });
        return;
    }
    #[cfg(windows)]
    {
        let _ = win.set_progress_bar(ProgressBarState {
            status: Some(ProgressBarStatus::Indeterminate),
            progress: None,
        });
    }
    #[cfg(not(windows))]
    {
        let _ = win.set_progress_bar(ProgressBarState {
            status: Some(ProgressBarStatus::Indeterminate),
            progress: Some(0),
        });
        let anim_win = win.clone();
        std::thread::spawn(move || {
            let mut pos: u64 = 0;
            let mut forward = true;
            while WORKING_ACTIVE.load(Ordering::SeqCst)
                && WORKING_ANIM_GEN.load(Ordering::SeqCst) == gen
            {
                std::thread::sleep(Duration::from_millis(80));
                if !WORKING_ACTIVE.load(Ordering::SeqCst)
                    || WORKING_ANIM_GEN.load(Ordering::SeqCst) != gen
                {
                    break;
                }
                if forward {
                    pos = (pos + 4).min(100);
                    if pos >= 100 {
                        forward = false;
                    }
                } else {
                    pos = pos.saturating_sub(4);
                    if pos == 0 {
                        forward = true;
                    }
                }
                let _ = anim_win.set_progress_bar(ProgressBarState {
                    status: Some(ProgressBarStatus::Indeterminate),
                    progress: Some(pos),
                });
            }
        });
    }
}

fn main() {
    decia::platform::init_app_identity();
    if !decia::platform::acquire_single_instance_lock("Decia_Application_Single_Instance_Mutex_v1") {
        if let Ok(addr) = "127.0.0.1:8787".parse::<SocketAddr>() {
            if let Ok(mut stream) = std::net::TcpStream::connect_timeout(&addr, std::time::Duration::from_millis(400)) {
                let _ = stream.set_write_timeout(Some(std::time::Duration::from_millis(400)));
                use std::io::Write;
                let _ = stream.write_all(b"POST /api/window/focus HTTP/1.1\r\nHost: 127.0.0.1:8787\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
            }
        }
        decia::platform::focus_existing_app_window();
        return;
    }
    decia::browser::kill_orphaned_browser_processes();
    decia::browser::cleanup_all_profiles();

    std::thread::spawn(|| {
        let rt = match tokio::runtime::Runtime::new() {
            Ok(rt) => rt,
            Err(_) => return,
        };
        rt.block_on(async {
            let addr: SocketAddr = "127.0.0.1:8787".parse().unwrap();
            decia::run_server(addr, None).await;
        });
    });

    let _ = tauri::Builder::default()
        .setup(|app| {
            let handle = app.handle().clone();

            let handle_cb = app.handle().clone();
            decia::platform::set_show_window_callback(move || {
                if let Some(win) = handle_cb.webview_windows().values().find(|w| !is_overlay_label(w.label())) {
                    if decia::storage::is_window_maximized() {
                        let _ = win.maximize();
                    }
                    let _ = win.show();
                    let _ = win.unminimize();
                    let _ = win.set_focus();
                }
            });

            // Taskbar / dock looping progress while any session is working
            let progress_handle = app.handle().clone();
            decia::platform::set_working_state_callback(move |working| {
                let h = progress_handle.clone();
                let _ = progress_handle.run_on_main_thread(move || {
                    apply_working_progress(&h, working);
                });
            });

            // Cross-platform native Child WebView browser (WebView2 / WKWebView / WebKitGTK)
            let cb_handle = app.handle().clone();
            let child_wv_slot: std::sync::Arc<std::sync::Mutex<Option<tauri::Webview>>> =
                std::sync::Arc::new(std::sync::Mutex::new(None));
            decia::platform::set_child_browser_callback(move |cmd| {
                use decia::platform::ChildBrowserCmd;
                let h = cb_handle.clone();
                let slot = child_wv_slot.clone();
                let _ = cb_handle.run_on_main_thread(move || {
                    const CHILD_LABEL: &str = "browser-child";
                    let log_line = |msg: &str| {
                        use std::io::Write;
                        let p = std::env::temp_dir().join("decia_child_wv.log");
                        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p) {
                            let _ = writeln!(f, "{}", msg);
                        }
                    };
                    let get_wv = || -> Option<tauri::Webview> {
                        if let Ok(g) = slot.lock() {
                            if let Some(w) = g.as_ref() {
                                return Some(w.clone());
                            }
                        }
                        h.get_webview(CHILD_LABEL)
                    };
                    match cmd {
                        ChildBrowserCmd::Open { url, x, y, w, h: bh } => {
                            let safe_url = if url.starts_with("http://") || url.starts_with("https://") || url.starts_with("file://") {
                                url
                            } else if url.len() >= 3 && url.as_bytes()[0].is_ascii_alphabetic() && url.as_bytes()[1] == b':' {
                                format!("file:///{}", url.replace('\\', "/"))
                            } else {
                                format!("https://{}", url)
                            };
                            let Ok(parsed) = safe_url.parse::<tauri::Url>() else { return; };
                            let wants_visible = w >= 20.0 && bh >= 20.0;
                            if let Some(existing) = get_wv() {
                                if wants_visible {
                                    let rect = tauri::Rect {
                                        position: tauri::LogicalPosition::new(x, y).into(),
                                        size: tauri::LogicalSize::new(w, bh).into(),
                                    };
                                    if let Err(e) = existing.set_bounds(rect) {
                                        log_line(&format!("OPEN_EXISTING_SET_BOUNDS_ERR: {e}"));
                                    }
                                    let _ = existing.show();
                                } else {
                                    let _ = existing.hide();
                                }
                                let _ = existing.navigate(parsed);
                                decia::platform::update_child_browser_state(|st| {
                                    st.active = true;
                                    st.url = safe_url;
                                    st.loading = true;
                                });
                                return;
                            }
                            let Some(main_win) = h.windows().into_values().find(|w| !is_overlay_label(w.label())) else {
                                log_line("NO_MAIN_WIN");
                                return;
                            };
                            let builder = tauri::webview::WebviewBuilder::new(
                                CHILD_LABEL,
                                tauri::WebviewUrl::External(parsed),
                            )
                            .on_page_load(|_wv, payload| {
                                let u = payload.url().to_string();
                                let loading = matches!(payload.event(), tauri::webview::PageLoadEvent::Started);
                                decia::platform::update_child_browser_state(|st| {
                                    st.active = true;
                                    if !u.is_empty() && u != "about:blank" {
                                        st.url = u;
                                    }
                                    st.loading = loading;
                                });
                            })
                            .on_document_title_changed(|_wv, title| {
                                if let Some(rest) = title.strip_prefix("__DECIA_EV__:") {
                                    if let Some((id_str, json_str)) = rest.split_once(':') {
                                        if let Ok(id) = id_str.parse::<u64>() {
                                            decia::platform::resolve_child_browser_eval_json(id, json_str);
                                        }
                                    }
                                } else if let Some(rest) = title.strip_prefix("__DECIA_EV_P__:") {
                                    let mut parts = rest.splitn(4, ':');
                                    if let (Some(id_s), Some(idx_s), Some(tot_s), Some(chunk)) =
                                        (parts.next(), parts.next(), parts.next(), parts.next())
                                    {
                                        if let (Ok(id), Ok(idx), Ok(tot)) =
                                            (id_s.parse::<u64>(), idx_s.parse::<usize>(), tot_s.parse::<usize>())
                                        {
                                            decia::platform::resolve_child_browser_eval_chunk(id, idx, tot, chunk);
                                        }
                                    }
                                }
                            })
                            .on_navigation(|nav_url| {
                                let u = nav_url.to_string();
                                if u.starts_with("http://") || u.starts_with("https://") || u.starts_with("file://") {
                                    decia::platform::update_child_browser_state(|st| {
                                        st.active = true;
                                        st.url = u;
                                    });
                                    true
                                } else {
                                    false
                                }
                            });
                            match main_win.add_child(
                                builder,
                                tauri::LogicalPosition::new(x, y),
                                tauri::LogicalSize::new(w.max(10.0), bh.max(10.0)),
                            ) {
                                Ok(new_wv) => {
                                    if !wants_visible {
                                        let _ = new_wv.hide();
                                    }
                                    if let Ok(mut g) = slot.lock() {
                                        *g = Some(new_wv);
                                    }
                                    decia::platform::update_child_browser_state(|st| {
                                        st.active = true;
                                        st.url = safe_url;
                                        st.loading = true;
                                    });
                                }
                                Err(e) => {
                                    log_line(&format!("ADD_CHILD_ERR: {e}"));
                                }
                            }
                        }
                        ChildBrowserCmd::SetBounds { x, y, w, h: bh, visible } => {
                            let Some(existing) = get_wv() else {
                                log_line("SET_BOUNDS_NO_WV");
                                return;
                            };
                            if visible && w >= 10.0 && bh >= 10.0 {
                                let pos = tauri::LogicalPosition::new(x, y);
                                let sz = tauri::LogicalSize::new(w, bh);
                                if let Err(e) = existing.set_bounds(tauri::Rect {
                                    position: pos.into(),
                                    size: sz.into(),
                                }) {
                                    log_line(&format!("SET_BOUNDS_ERR: {e}"));
                                }
                                let _ = existing.set_position(pos);
                                let _ = existing.set_size(sz);
                                if let Err(e) = existing.show() {
                                    log_line(&format!("SHOW_ERR: {e}"));
                                }
                            } else if let Err(e) = existing.hide() {
                                log_line(&format!("HIDE_ERR: {e}"));
                            }
                        }
                        ChildBrowserCmd::Navigate { url } => {
                            let safe_url = if url.starts_with("http://") || url.starts_with("https://") || url.starts_with("file://") {
                                url
                            } else if url.len() >= 3 && url.as_bytes()[0].is_ascii_alphabetic() && url.as_bytes()[1] == b':' {
                                format!("file:///{}", url.replace('\\', "/"))
                            } else {
                                format!("https://{}", url)
                            };
                            if let (Ok(parsed), Some(existing)) = (safe_url.parse::<tauri::Url>(), get_wv()) {
                                let _ = existing.navigate(parsed);
                                decia::platform::update_child_browser_state(|st| {
                                    st.active = true;
                                    st.url = safe_url;
                                    st.loading = true;
                                });
                            }
                        }
                        ChildBrowserCmd::History { delta } => {
                            if let Some(existing) = get_wv() {
                                let js = if delta < 0 { "window.history.back();" } else { "window.history.forward();" };
                                let _ = existing.eval(js);
                            }
                        }
                        ChildBrowserCmd::Reload => {
                            if let Some(existing) = get_wv() {
                                let _ = existing.eval("window.location.reload();");
                            }
                        }
                        ChildBrowserCmd::Eval { id, js } => {
                            if let Some(existing) = get_wv() {
                                let wrapped = format!(
                                    "(async()=>{{let __v=null;try{{__v=await (async()=>{{{}}})();}}catch(e){{__v={{__err:String(e)}};}}let __s='null';try{{__s=JSON.stringify(__v);if(__s===undefined)__s='null';}}catch(e){{__s=JSON.stringify({{__err:String(e)}});}}try{{const __cur=document.title||'';if(!__cur.startsWith('__DECIA_EV'))window.__deciaOldTitle=__cur;const __MAX=3200;if(__s.length<=__MAX){{const __tag='__DECIA_EV__:{}:';document.title=__tag+__s;}}else{{const __tot=Math.ceil(__s.length/__MAX);for(let __i=0;__i<__tot;__i++){{document.title='__DECIA_EV_P__:{}:'+__i+':'+__tot+':'+__s.slice(__i*__MAX,(__i+1)*__MAX);if(__i+1<__tot)await new Promise(__r=>setTimeout(__r,15));}}}}setTimeout(()=>{{try{{if((document.title||'').startsWith('__DECIA_EV'))document.title=window.__deciaOldTitle||'';}}catch(_){{}}}},45);}}catch(_){{try{{fetch('http://127.0.0.1:8787/api/browser/child/eval_result',{{method:'POST',mode:'no-cors',headers:{{'Content-Type':'text/plain'}},body:JSON.stringify({{id:{},value:__v}})}});}}catch(__){{}}}}}})();",
                                    js, id, id, id
                                );
                                let _ = existing.eval(&wrapped);
                            } else {
                                decia::platform::resolve_child_browser_eval_err(id, "no_webview");
                            }
                        }
                        ChildBrowserCmd::Close => {
                            let taken = slot.lock().ok().and_then(|mut g| g.take()).or_else(|| h.get_webview(CHILD_LABEL));
                            if let Some(existing) = taken {
                                let _ = existing.close();
                            }
                            decia::platform::update_child_browser_state(|st| {
                                st.active = false;
                                st.url.clear();
                                st.loading = false;
                            });
                        }
                    }
                });
            });
            let already_working = decia::agent::active_sessions()
                .lock()
                .map(|s| !s.is_empty())
                .unwrap_or(false);
            apply_working_progress(app.handle(), already_working);

            // Set up System Tray
            if let Some(icon) = app.default_window_icon() {
                let open_item = MenuItemBuilder::with_id("open", "Open Decia").build(app)?;
                let exit_item = MenuItemBuilder::with_id("exit", "Exit").build(app)?;
                let tray_menu = MenuBuilder::new(app)
                    .items(&[&open_item, &exit_item])
                    .build()?;

                let _tray = TrayIconBuilder::new()
                    .icon(icon.clone())
                    .tooltip("Decia")
                    .menu(&tray_menu)
                    .show_menu_on_left_click(false)
                    .on_menu_event(|app, event| {
                        match event.id().as_ref() {
                            "open" => {
                                if let Some(win) = app.webview_windows().values().find(|w| !is_overlay_label(w.label())) {
                                    if decia::storage::is_window_maximized() {
                                        let _ = win.maximize();
                                    }
                                    let _ = win.show();
                                    let _ = win.unminimize();
                                    let _ = win.set_focus();
                                }
                            }
                            "exit" => {
                                clear_taskbar_progress(app);
                                decia::platform::apply_prevent_sleep(false);
                                decia::browser::close_browser_sync();
                                app.exit(0);
                            }
                            _ => {}
                        }
                    })
                    .on_tray_icon_event(|tray, event| {
                        if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                            let app = tray.app_handle();
                            if let Some(win) = app.webview_windows().values().find(|w| !is_overlay_label(w.label())) {
                                if decia::storage::is_window_maximized() {
                                    let _ = win.maximize();
                                }
                                let _ = win.show();
                                let _ = win.unminimize();
                                let _ = win.set_focus();
                            }
                        }
                    })
                    .build(app)?;
            }

            // Prepare native window decorations BEFORE showing window so there is ZERO startup flash
            if let Some(win) = handle.webview_windows().values().find(|w| !is_overlay_label(w.label())) {
                if decia::storage::is_window_maximized() {
                    let _ = win.maximize();
                }
                #[cfg(windows)]
                {
                    if let Ok(hwnd) = win.hwnd() {
                        decia::platform::apply_native_window_decorations(hwnd.0 as isize, "dark");
                    }
                }
                let _ = win.show();
                decia::storage::enable_window_state_tracking();
            }

            // Floating always-on-top voice assistant overlay widget (bottom-right corner)
            let overlay_handle = handle.clone();
            std::thread::spawn(move || {
                // Wait briefly for the local HTTP server to bind
                std::thread::sleep(std::time::Duration::from_millis(600));
                let Ok(url) = "http://127.0.0.1:8787/voice-overlay".parse() else { return; };
                let overlay_res = tauri::WebviewWindowBuilder::new(
                    &overlay_handle,
                    "voice-overlay",
                    tauri::WebviewUrl::External(url),
                )
                .title("Decia Voice")
                .inner_size(260.0, 148.0)
                .decorations(false)
                .transparent(true)
                .shadow(false)
                .always_on_top(true)
                .skip_taskbar(true)
                .resizable(false)
                .focused(false)
                .visible(false)
                .build();

                if let Ok(ov) = overlay_res {
                    let _ = ov.set_ignore_cursor_events(true);
                    #[cfg(windows)]
                    if let Ok(hwnd) = ov.hwnd() {
                        decia::platform::apply_transparent_overlay_style(hwnd.0 as isize);
                    }
                    if let Ok(Some(mon)) = ov.primary_monitor() {
                        let sf = mon.scale_factor();
                        let mw = mon.size().width as f64 / sf;
                        let mh = mon.size().height as f64 / sf;
                        let _ = ov.set_position(tauri::LogicalPosition::new(
                            (mw - 278.0).max(16.0),
                            (mh - 205.0).max(16.0),
                        ));
                    }
                    // Ensure overlay starts strictly hidden after applying Win32 styles & position.
                    let _ = ov.hide();
                    let wake_gen = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
                    let overlay_open = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
                    let mut rx = decia::kws::subscribe_events();
                    loop {
                        let ev = match rx.blocking_recv() {
                            Ok(v) => v,
                            Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                            Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                        };
                        let kind = ev.get("ev").and_then(|v| v.as_str()).unwrap_or("");
                        if kind == "wake_detected" {
                            // Never open or duplicate a second widget while the previous one is still open/closing.
                            if overlay_open.load(std::sync::atomic::Ordering::SeqCst) {
                                continue;
                            }
                            wake_gen.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                            if decia::storage::read_settings().is_voice_widget_enabled() {
                                let my_gen = wake_gen.load(std::sync::atomic::Ordering::SeqCst);
                                overlay_open.store(true, std::sync::atomic::Ordering::SeqCst);
                                decia::kws::set_voice_overlay_busy(true);
                                #[cfg(windows)]
                                {
                                    if let Ok(hwnd) = ov.hwnd() {
                                        decia::platform::show_overlay_no_activate(hwnd.0 as isize);
                                    } else {
                                        let _ = ov.show();
                                    }
                                }
                                #[cfg(not(windows))]
                                {
                                    let _ = ov.show();
                                }
                                // Safety watchdog: never leave the voice overlay stuck open forever if an event is dropped.
                                let wg = wake_gen.clone();
                                let oo = overlay_open.clone();
                                let ov_h = ov.clone();
                                std::thread::spawn(move || {
                                    std::thread::sleep(std::time::Duration::from_secs(75));
                                    if wg.load(std::sync::atomic::Ordering::SeqCst) == my_gen
                                        && oo.load(std::sync::atomic::Ordering::SeqCst)
                                    {
                                        #[cfg(windows)]
                                        if let Ok(hwnd) = ov_h.hwnd() {
                                            decia::platform::hide_overlay(hwnd.0 as isize);
                                        }
                                        let _ = ov_h.hide();
                                        oo.store(false, std::sync::atomic::Ordering::SeqCst);
                                        decia::kws::set_voice_overlay_busy(false);
                                    }
                                });
                            }
                        } else if kind == "voice_done" {
                            let cancelled = ev.get("cancelled").and_then(|v| v.as_bool()).unwrap_or(false);
                            let delay_ms = if cancelled { 950 } else { 1300 };
                            let my_gen = wake_gen.load(std::sync::atomic::Ordering::SeqCst);
                            let wg = wake_gen.clone();
                            let oo = overlay_open.clone();
                            let ov_h = ov.clone();
                            std::thread::spawn(move || {
                                std::thread::sleep(std::time::Duration::from_millis(delay_ms));
                                if wg.load(std::sync::atomic::Ordering::SeqCst) == my_gen {
                                    #[cfg(windows)]
                                    if let Ok(hwnd) = ov_h.hwnd() {
                                        decia::platform::hide_overlay(hwnd.0 as isize);
                                    }
                                    let _ = ov_h.hide();
                                    oo.store(false, std::sync::atomic::Ordering::SeqCst);
                                    decia::kws::set_voice_overlay_busy(false);
                                }
                            });
                        }
                    }
                }
            });

            // Floating always-on-top DAP control HUD (bottom-left) + full-screen colored virtual cursor overlay
            let dap_handle = handle.clone();
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(850));
                let hud_url = match "http://127.0.0.1:8787/dap-overlay".parse() {
                    Ok(u) => u,
                    Err(_) => return,
                };
                let cur_url = match "http://127.0.0.1:8787/dap-cursor-overlay".parse() {
                    Ok(u) => u,
                    Err(_) => return,
                };
                let hud_res = tauri::WebviewWindowBuilder::new(
                    &dap_handle,
                    "dap-overlay",
                    tauri::WebviewUrl::External(hud_url),
                )
                .title("Decia DAP Overlay")
                .inner_size(416.0, 128.0)
                .decorations(false)
                .transparent(true)
                .shadow(false)
                .always_on_top(true)
                .skip_taskbar(true)
                .resizable(false)
                .focused(false)
                .visible(false)
                .build();

                let cur_res = tauri::WebviewWindowBuilder::new(
                    &dap_handle,
                    "dap-cursor-overlay",
                    tauri::WebviewUrl::External(cur_url),
                )
                .title("Decia DAP Cursor")
                .inner_size(1920.0, 1080.0)
                .decorations(false)
                .transparent(true)
                .shadow(false)
                .always_on_top(true)
                .skip_taskbar(true)
                .resizable(false)
                .focused(false)
                .visible(false)
                .build();

                let hud_opt = hud_res.ok();
                let cur_opt = cur_res.ok();
                if let Some(ref hud) = hud_opt {
                    let _ = hud.set_ignore_cursor_events(true);
                    #[cfg(windows)]
                    if let Ok(hwnd) = hud.hwnd() {
                        decia::platform::apply_transparent_overlay_style(hwnd.0 as isize);
                    }
                    if let Ok(Some(mon)) = hud.primary_monitor() {
                        let sf = mon.scale_factor();
                        let mh = mon.size().height as f64 / sf;
                        let _ = hud.set_position(tauri::LogicalPosition::new(14.0, (mh - 190.0).max(16.0)));
                    }
                    let _ = hud.hide();
                }
                if let Some(ref cur) = cur_opt {
                    let _ = cur.set_ignore_cursor_events(true);
                    #[cfg(windows)]
                    if let Ok(hwnd) = cur.hwnd() {
                        decia::platform::apply_transparent_overlay_style(hwnd.0 as isize);
                    }
                    if let Ok(Some(mon)) = cur.primary_monitor() {
                        let sf = mon.scale_factor();
                        let mw = mon.size().width as f64 / sf;
                        let mh = mon.size().height as f64 / sf;
                        let _ = cur.set_position(tauri::LogicalPosition::new(0.0, 0.0));
                        let _ = cur.set_size(tauri::LogicalSize::new(mw, mh));
                    }
                    let _ = cur.hide();
                }

                let mut rx = decia::dap::subscribe_events();
                let mut visible = false;
                while let Ok(ev) = rx.blocking_recv() {
                    if ev.get("ev").and_then(|v| v.as_str()) == Some("dap_state") {
                        let active = ev.get("active").and_then(|v| v.as_bool()).unwrap_or(false);
                        if active && !visible {
                            visible = true;
                            if let Some(ref cur) = cur_opt {
                                if let Ok(Some(mon)) = cur.primary_monitor() {
                                    let sf = mon.scale_factor();
                                    let mw = mon.size().width as f64 / sf;
                                    let mh = mon.size().height as f64 / sf;
                                    let _ = cur.set_position(tauri::LogicalPosition::new(0.0, 0.0));
                                    let _ = cur.set_size(tauri::LogicalSize::new(mw, mh));
                                }
                                let _ = cur.show();
                            }
                            if let Some(ref hud) = hud_opt {
                                let _ = hud.show();
                            }
                        } else if !active && visible {
                            visible = false;
                            if let Some(ref hud) = hud_opt {
                                let _ = hud.hide();
                            }
                            if let Some(ref cur) = cur_opt {
                                let _ = cur.hide();
                            }
                        }
                    }
                }
            });

            std::thread::spawn(move || {
                // Ensure theme is applied and handle fallback redirect
                for _ in 0..10 {
                    decia::platform::set_native_window_theme("dark");
                    std::thread::sleep(std::time::Duration::from_millis(50));
                }

                // Fallback watchdog: only redirect if STILL on local splash screen and not yet on 8787
                std::thread::sleep(std::time::Duration::from_millis(10000));
                if let Some(win) = handle.webview_windows().values().find(|w| !is_overlay_label(w.label())) {
                    if let Ok(current_url) = win.url() {
                        if !current_url.as_str().contains("8787") {
                            let _ = win.eval("if (!window.redirected) { window.location.replace('http://127.0.0.1:8787?desktop=1'); }");
                        }
                    }
                }
            });
            Ok(())
        })
        .on_window_event(|window, event| {
            if is_overlay_label(window.label()) {
                if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    let _ = window.hide();
                }
                return;
            }
            match event {
                tauri::WindowEvent::Focused(focused) => {
                    if *focused {
                        let _ = window.show();
                    }
                }
                tauri::WindowEvent::Resized(_) => {
                    if let Ok(is_min) = window.is_minimized() {
                        if !is_min {
                            if let Ok(is_max) = window.is_maximized() {
                                decia::storage::set_window_maximized(is_max);
                            }
                        }
                    }
                    if let Some(wv) = window.app_handle().get_webview("main") {
                        let _ = wv.eval("if(typeof _scheduleChildBrowserBounds==='function'){_lastChildBoundsSig='';_scheduleChildBrowserBounds();}");
                    }
                }
                tauri::WindowEvent::CloseRequested { api, .. } => {
                    if decia::storage::is_keep_in_tray_enabled() {
                        api.prevent_close();
                        let _ = window.hide();
                        #[cfg(windows)]
                        {
                            if let Ok(h) = window.hwnd() {
                                let hwnd_raw = h.0 as isize;
                                unsafe extern "system" {
                                    fn ShowWindow(hWnd: isize, nCmdShow: i32) -> i32;
                                    fn GetAncestor(hWnd: isize, gaFlags: u32) -> isize;
                                }
                                unsafe {
                                    const GA_ROOT: u32 = 2;
                                    const SW_HIDE: i32 = 0;
                                    let root = GetAncestor(hwnd_raw, GA_ROOT);
                                    if root != 0 && root != hwnd_raw {
                                        ShowWindow(root, SW_HIDE);
                                    }
                                    ShowWindow(hwnd_raw, SW_HIDE);
                                }
                            }
                            let saved_hwnd = decia::platform::get_app_hwnd();
                            if saved_hwnd != 0 {
                                unsafe extern "system" {
                                    fn ShowWindow(hWnd: isize, nCmdShow: i32) -> i32;
                                }
                                unsafe {
                                    ShowWindow(saved_hwnd, 0);
                                }
                            }
                        }
                    } else {
                        decia::kws::stop_listening();
                        decia::platform::apply_prevent_sleep(false);
                        decia::browser::close_browser_sync();
                        if let Ok(is_min) = window.is_minimized() {
                            if !is_min {
                                if let Ok(is_max) = window.is_maximized() {
                                    decia::storage::set_window_maximized(is_max);
                                }
                            }
                        }
                        for lbl in ["voice-overlay", "dap-overlay", "dap-cursor-overlay"] {
                            if let Some(ov) = window.app_handle().get_webview_window(lbl) {
                                let _ = ov.destroy();
                            }
                        }
                        clear_taskbar_progress(window.app_handle());
                        window.app_handle().exit(0);
                    }
                }
                tauri::WindowEvent::Destroyed => {
                    clear_taskbar_progress(window.app_handle());
                    decia::platform::apply_prevent_sleep(false);
                    decia::browser::close_browser_sync();
                }
                _ => {}
            }
        })
        .run(tauri::generate_context!());
}
