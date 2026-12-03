use std::sync::{Mutex, OnceLock};
use std::time::Duration;
use serde::{Deserialize, Serialize};
use axum::Json;
use crate::sessions::now_ms;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Automation {
    pub id: String,
    pub name: String,
    pub session_id: String,
    pub interval_secs: u64, // minimum 300 (5 minutes)
    #[serde(default)]
    pub prompt: Option<String>,
    pub enabled: bool,
    #[serde(default)]
    pub max_runs: Option<u32>, // optional execution limit
    #[serde(default)]
    pub run_count: u32,
    #[serde(default)]
    pub created_at: u64,
    #[serde(default)]
    pub last_run_at: Option<u64>,
    #[serde(default)]
    pub last_status: Option<String>, // "success" | "failed" | "waiting" | "running"
    #[serde(default)]
    pub last_error: Option<String>,
    #[serde(default)]
    pub next_run_at: Option<u64>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct AutomationTriggerEvent {
    pub ev: String, // "trigger" | "completed"
    pub automation_id: String,
    pub automation_name: String,
    pub session_id: String,
    pub has_prompt: bool,
    pub status: String,
    pub ts: u64,
}

static LATEST_EVENT: OnceLock<Mutex<Option<AutomationTriggerEvent>>> = OnceLock::new();

fn latest_event_store() -> &'static Mutex<Option<AutomationTriggerEvent>> {
    LATEST_EVENT.get_or_init(|| Mutex::new(None))
}

pub fn broadcast_automation_event(ev_type: &str, auto: &Automation) {
    let evt = AutomationTriggerEvent {
        ev: ev_type.to_string(),
        automation_id: auto.id.clone(),
        automation_name: auto.name.clone(),
        session_id: auto.session_id.clone(),
        has_prompt: auto.prompt.as_ref().map_or(false, |p| !p.trim().is_empty()),
        status: auto.last_status.clone().unwrap_or_else(|| "running".to_string()),
        ts: now_ms(),
    };
    if let Ok(mut lock) = latest_event_store().lock() {
        *lock = Some(evt);
    }
}

pub fn get_latest_automation_event() -> Option<AutomationTriggerEvent> {
    latest_event_store().lock().ok().and_then(|g| g.clone())
}

pub fn load_automations() -> Vec<Automation> {
    crate::db::load_all_automations()
}

pub fn save_automations(list: &[Automation]) {
    crate::db::save_all_automations(list);
}

pub fn update_automation_in_file(auto: &Automation) {
    let mut list = load_automations();
    if let Some(pos) = list.iter().position(|x| x.id == auto.id) {
        list[pos] = auto.clone();
    } else {
        list.push(auto.clone());
    }
    save_automations(&list);
}

pub fn upsert_automation(mut auto: Automation) -> Result<Automation, String> {
    if auto.name.trim().is_empty() {
        return Err("Automation name cannot be empty".to_string());
    }
    if auto.session_id.trim().is_empty() {
        return Err("Automation must be bound to a session".to_string());
    }
    // Enforce 5 minutes (300s) minimum interval
    if auto.interval_secs < 300 {
        auto.interval_secs = 300;
    }
    let now = now_ms();
    if auto.id.trim().is_empty() {
        auto.id = format!("auto_{:x}", now);
        auto.created_at = now;
        auto.next_run_at = Some(now + auto.interval_secs * 1000);
    } else {
        // If updating an existing one and next_run_at is not set
        if auto.next_run_at.is_none() {
            auto.next_run_at = Some(now + auto.interval_secs * 1000);
        }
    }

    let mut list = load_automations();
    if let Some(pos) = list.iter().position(|x| x.id == auto.id) {
        auto.run_count = list[pos].run_count;
        list[pos] = auto.clone();
    } else {
        list.push(auto.clone());
    }
    save_automations(&list);
    Ok(auto)
}

pub fn delete_automation(id: &str) -> bool {
    let mut list = load_automations();
    let initial_len = list.len();
    list.retain(|x| x.id != id);
    if list.len() != initial_len {
        save_automations(&list);
        true
    } else {
        false
    }
}

pub fn disable_automations_for_session(session_id: &str) {
    if session_id.trim().is_empty() {
        return;
    }
    let mut list = load_automations();
    let mut changed = false;
    for item in list.iter_mut() {
        if item.session_id == session_id && item.enabled {
            item.enabled = false;
            changed = true;
        }
    }
    if changed {
        save_automations(&list);
    }
}

pub fn toggle_automation(id: &str) -> Result<bool, String> {
    let mut list = load_automations();
    if let Some(item) = list.iter_mut().find(|x| x.id == id) {
        if !item.enabled && crate::sessions::is_session_archived(&item.session_id) {
            return Err("Cannot enable automation for an archived session".to_string());
        }
        item.enabled = !item.enabled;
        let state = item.enabled;
        if state {
            item.next_run_at = Some(now_ms() + item.interval_secs * 1000);
        }
        let list_clone = list.clone();
        save_automations(&list_clone);
        Ok(state)
    } else {
        Err("Automation not found".to_string())
    }
}

pub async fn run_single_automation(mut auto: Automation) {
    let session_id = auto.session_id.clone();

    // If session is archived, disable and abort
    if crate::sessions::is_session_archived(&session_id) {
        auto.enabled = false;
        auto.last_status = Some("failed".to_string());
        auto.last_error = Some("Session is archived and read-only".to_string());
        update_automation_in_file(&auto);
        return;
    }

    // Wait if session is currently working:
    // "تو بک اند ایجنت تشخیص میده اگه سشن روی working هست صبر میکنه یعنی حالت waiting میگیره تا اجرای دستور کاربر کامل بشه و بعد اتمام سریعا کارش رو انجام میده"
    let mut wait_count = 0;
    while crate::agent::is_session_working(&session_id) {
        auto.last_status = Some("waiting".to_string());
        update_automation_in_file(&auto);
        tokio::time::sleep(Duration::from_secs(2)).await;
        wait_count += 1;
        if wait_count > 300 {
            // max 10 minutes wait safeguard
            break;
        }
    }

    auto.last_status = Some("running".to_string());
    auto.last_run_at = Some(now_ms());
    update_automation_in_file(&auto);

    // Broadcast trigger event so UI can display temporary toast and blink green dot
    broadcast_automation_event("trigger", &auto);

    // Lock session as working while executing automation
    let _guard = crate::agent::SessionWorkingGuard::new(session_id.clone());

    if let Some(prompt_text) = auto.prompt.as_ref().filter(|p| !p.trim().is_empty()) {
        let prompt_clone = prompt_text.clone();

        // Append user prompt event marked with automation metadata (visible in session as requested)
        crate::sessions::sessions_append_event(&session_id, &serde_json::json!({
            "ev": "user_msg",
            "text": prompt_clone.clone(),
            "hidden": false,
            "automation_id": auto.id,
            "automation_name": auto.name,
            "ts": now_ms()
        }));

        let sid = session_id.clone();
        let aid = auto.id.clone();
        let aname = auto.name.clone();
        let mut emit = move |ev: serde_json::Value| {
            crate::sessions::sessions_append_event(&sid, &ev);
        };

        let mut out = crate::agent::run_agent_flow(prompt_clone, Vec::new(), &mut emit, None, None, session_id.clone()).await;
        if let Some(obj) = out.as_object_mut() {
            obj.insert("automation_id".to_string(), serde_json::json!(aid));
            obj.insert("automation_name".to_string(), serde_json::json!(aname));
        }
        crate::sessions::sessions_append_event(&session_id, &out);

        let status = out.get("status").and_then(serde_json::Value::as_str).unwrap_or("done");
        if status == "error" || status == "interrupted" {
            // "اگه یکبار اجرای حلقه automation با خطا رو به رو شد میره تا تایمر بعدی و به هیچ وجه retry نباید بکنه تا هزینه اضافی نندازه"
            auto.last_status = Some("failed".to_string());
            auto.last_error = out.get("error").and_then(serde_json::Value::as_str).map(|s| s.to_string());
        } else {
            auto.last_status = Some("success".to_string());
            auto.last_error = None;
        }
    } else {
        // "اگه پرامپت نبود فقط یک ارتباط میگیره مثل قبل (که هیستوری و ... هستن) اما پرامپت وجود نداره"
        crate::sessions::sessions_append_event(&session_id, &serde_json::json!({
            "ev": "automation_sync",
            "automation_id": auto.id,
            "automation_name": auto.name,
            "status": "ok",
            "ts": now_ms()
        }));

        auto.last_status = Some("success".to_string());
        auto.last_error = None;
    }

    auto.run_count += 1;
    if let Some(max) = auto.max_runs {
        if auto.run_count >= max {
            delete_automation(&auto.id);
            broadcast_automation_event("completed", &auto);
            return;
        }
    }

    update_automation_in_file(&auto);
    broadcast_automation_event("completed", &auto);
}

pub fn start_automation_engine() {
    tokio::spawn(async move {
        // Startup delay so Axum router and storage are ready
        tokio::time::sleep(Duration::from_secs(3)).await;

        // On agent startup: "اگه کاربر برنامه ایجنت رو بست دیگه لزومی نداره حلقه ها حفظ بشن بلکه کارشون فقط متوقف میشه تا زمان اجرای مجدد ایجنت"
        // Reset next_run_at for enabled automations so they don't fire all at once for missed past time
        let now = now_ms();
        let mut list = load_automations();
        for item in list.iter_mut() {
            if item.enabled {
                item.next_run_at = Some(now + item.interval_secs * 1000);
            }
        }
        save_automations(&list);

        loop {
            tokio::time::sleep(Duration::from_secs(2)).await;

            let cur_list = load_automations();
            let current_time = now_ms();

            for mut auto in cur_list {
                if !auto.enabled {
                    continue;
                }
                if crate::sessions::is_session_archived(&auto.session_id) {
                    auto.enabled = false;
                    update_automation_in_file(&auto);
                    continue;
                }

                let should_run = match auto.next_run_at {
                    Some(next) => current_time >= next,
                    None => {
                        auto.next_run_at = Some(current_time + auto.interval_secs * 1000);
                        update_automation_in_file(&auto);
                        false
                    }
                };

                if should_run {
                    // Update next_run_at right away before spawning execution
                    auto.next_run_at = Some(current_time + auto.interval_secs * 1000);
                    auto.last_status = Some("waiting".to_string());
                    update_automation_in_file(&auto);

                    let auto_clone = auto.clone();
                    tokio::spawn(async move {
                        run_single_automation(auto_clone).await;
                    });
                }
            }
        }
    });
}

// Agent tool implementation: "خود ایجنت هم باید بتونه روی سشن فعلی خودش درصورتیکه خودش نیاز دونست یا کاربر ازش خواست اتومیشن ایجاد کنه"
pub fn manage_automation_tool(args: &[String], session_id: &str) -> Result<String, String> {
    let action_raw = args.get(0).map(String::as_str).unwrap_or("create").trim().to_lowercase();
    let action = if action_raw.is_empty() || action_raw == "missing" || action_raw == "empty_content" {
        "create".to_string()
    } else {
        action_raw
    };
    let name = args.get(1).map(String::as_str).unwrap_or("").trim();
    let interval_str = args.get(2).map(String::as_str).unwrap_or("30").trim();
    let prompt_raw = args.get(3).map(String::as_str).unwrap_or("").trim();
    let max_runs_raw = args.get(4).map(String::as_str).unwrap_or("").trim();
    let max_runs = max_runs_raw.parse::<u32>().ok().filter(|&x| x > 0);

    match action.as_str() {
        "create" | "add" => {
            if session_id.is_empty() {
                return Err("No active session context to bind automation to".to_string());
            }
            if crate::sessions::is_session_archived(session_id) {
                return Err("Cannot create automation for an archived session".to_string());
            }
            let mins: u64 = interval_str.parse().unwrap_or(30);
            let interval_secs = (mins.max(5)) * 60;
            let auto_name = if name.is_empty() { "Auto Loop".to_string() } else { name.to_string() };
            let auto_prompt = if prompt_raw.is_empty() || prompt_raw == "EMPTY_CONTENT" || prompt_raw == "MISSING" {
                None
            } else {
                Some(prompt_raw.to_string())
            };

            let auto = Automation {
                id: String::new(),
                name: auto_name.clone(),
                session_id: session_id.to_string(),
                interval_secs,
                prompt: auto_prompt,
                enabled: true,
                max_runs,
                run_count: 0,
                created_at: 0,
                last_run_at: None,
                last_status: None,
                last_error: None,
                next_run_at: None,
            };

            let saved = upsert_automation(auto)?;
            let limit_str = if let Some(m) = saved.max_runs { format!(" (max {} runs)", m) } else { String::new() };
            Ok(format!("Created automation '{}' (ID: {}) for session '{}' running every {} minutes{}.", saved.name, saved.id, session_id, saved.interval_secs / 60, limit_str))
        }
        "list" => {
            let list = load_automations();
            let session_autos: Vec<_> = list.into_iter().filter(|x| x.session_id == session_id).collect();
            if session_autos.is_empty() {
                Ok(format!("No automations configured for session '{}'.", session_id))
            } else {
                let lines: Vec<String> = session_autos.iter().map(|a| {
                    let lim = a.max_runs.map_or(String::new(), |m| format!(", runs: {}/{}", a.run_count, m));
                    format!("- [{}] '{}' (ID: {}): every {}m, enabled: {}, status: {}{}",
                        if a.enabled { "ENABLED" } else { "PAUSED" },
                        a.name, a.id, a.interval_secs / 60, a.enabled,
                        a.last_status.as_deref().unwrap_or("none"),
                        lim
                    )
                }).collect();
                Ok(format!("Automations for session '{}':\n{}", session_id, lines.join("\n")))
            }
        }
        "toggle" => {
            let target = if !name.is_empty() { name } else { interval_str };
            let list = load_automations();
            let found = list.iter().find(|x| x.id == target || x.name.eq_ignore_ascii_case(target));
            if let Some(item) = found {
                let id = item.id.clone();
                match toggle_automation(&id) {
                    Ok(new_state) => Ok(format!("Automation '{}' is now {}.", id, if new_state { "ENABLED" } else { "PAUSED" })),
                    Err(e) => Err(e),
                }
            } else {
                Err(format!("Automation '{}' not found.", target))
            }
        }
        "delete" | "remove" => {
            let target = if !name.is_empty() { name } else { interval_str };
            let list = load_automations();
            let found = list.iter().find(|x| x.id == target || x.name.eq_ignore_ascii_case(target));
            if let Some(item) = found {
                let id = item.id.clone();
                if delete_automation(&id) {
                    Ok(format!("Automation '{}' successfully deleted.", id))
                } else {
                    Err("Failed to delete automation".to_string())
                }
            } else {
                Err(format!("Automation '{}' not found.", target))
            }
        }
        _ => Err(format!("Unknown action '{}'. Valid actions are 'create', 'list', 'toggle', 'delete'.", action))
    }
}

// HTTP handlers for frontend
pub async fn automations_list_handler() -> Json<serde_json::Value> {
    let mut list = load_automations();
    let mut changed = false;
    let mut enriched = Vec::with_capacity(list.len());
    for item in list.iter_mut() {
        let arch = crate::sessions::is_session_archived(&item.session_id);
        if arch && item.enabled {
            item.enabled = false;
            changed = true;
        }
        let mut val = serde_json::to_value(&*item).unwrap_or_default();
        if let Some(obj) = val.as_object_mut() {
            obj.insert("session_archived".to_string(), serde_json::json!(arch));
        }
        enriched.push(val);
    }
    if changed {
        save_automations(&list);
    }
    Json(serde_json::json!({ "ok": true, "automations": enriched }))
}

#[derive(Deserialize)]
pub struct AutomationSaveReq {
    #[serde(default)]
    pub id: Option<String>,
    pub name: String,
    pub session_id: String,
    pub interval_secs: u64,
    #[serde(default)]
    pub prompt: Option<String>,
    #[serde(default)]
    pub enabled: Option<bool>,
    #[serde(default)]
    pub max_runs: Option<u32>,
}

pub async fn automations_save_handler(Json(q): Json<AutomationSaveReq>) -> Json<serde_json::Value> {
    if crate::sessions::is_session_archived(&q.session_id) {
        return Json(serde_json::json!({
            "ok": false,
            "error": "Cannot create or attach automation to an archived session"
        }));
    }
    let auto = Automation {
        id: q.id.unwrap_or_default(),
        name: q.name,
        session_id: q.session_id,
        interval_secs: q.interval_secs,
        prompt: q.prompt.filter(|p| !p.trim().is_empty()),
        enabled: q.enabled.unwrap_or(true),
        max_runs: q.max_runs.filter(|&m| m > 0),
        run_count: 0,
        created_at: 0,
        last_run_at: None,
        last_status: None,
        last_error: None,
        next_run_at: None,
    };
    match upsert_automation(auto) {
        Ok(saved) => Json(serde_json::json!({ "ok": true, "automation": saved })),
        Err(e) => Json(serde_json::json!({ "ok": false, "error": e })),
    }
}

#[derive(Deserialize)]
pub struct AutomationIdReq {
    pub id: String,
}

pub async fn automations_delete_handler(Json(q): Json<AutomationIdReq>) -> Json<serde_json::Value> {
    let ok = delete_automation(&q.id);
    Json(serde_json::json!({ "ok": ok }))
}

pub async fn automations_toggle_handler(Json(q): Json<AutomationIdReq>) -> Json<serde_json::Value> {
    match toggle_automation(&q.id) {
        Ok(state) => Json(serde_json::json!({ "ok": true, "enabled": state })),
        Err(e) => Json(serde_json::json!({ "ok": false, "error": e })),
    }
}

pub async fn automations_run_now_handler(Json(q): Json<AutomationIdReq>) -> Json<serde_json::Value> {
    let list = load_automations();
    if let Some(mut auto) = list.into_iter().find(|x| x.id == q.id) {
        if crate::sessions::is_session_archived(&auto.session_id) {
            auto.enabled = false;
            update_automation_in_file(&auto);
            return Json(serde_json::json!({
                "ok": false,
                "error": "Cannot run automation on an archived session"
            }));
        }
        tokio::spawn(async move {
            run_single_automation(auto).await;
        });
        Json(serde_json::json!({ "ok": true, "message": "Automation triggered" }))
    } else {
        Json(serde_json::json!({ "ok": false, "error": "Automation not found" }))
    }
}

pub async fn automations_status_handler() -> Json<serde_json::Value> {
    let list = load_automations();
    let evt = get_latest_automation_event();
    Json(serde_json::json!({
        "ok": true,
        "automations": list,
        "latest_event": evt,
    }))
}
