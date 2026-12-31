pub mod attachments;
pub mod naming;
pub mod browser_loop;
pub mod subagent;
pub mod state_card;
pub mod batch;
pub mod flow;
pub use attachments::*;
pub use naming::*;
pub use browser_loop::*;
pub use subagent::*;
pub use state_card::*;
pub use batch::run_batch_steps;
pub use flow::run_flow_script;

use std::fs;
use axum::{response::Response, Json};
use serde::Deserialize;
use reqwest::Client;

use crate::storage::{read_settings, provider_list, home_dir};
use crate::tools::{TOOLS, stage1_criteria, remap_tool, exec_tool};
use crate::security::path_sane;
use crate::preclear::{
    fold_fa, first_quoted, name_similarity, anchor_llm_args, sought_name,
    confirm_listing_sought, apply_output_filter, ask_llm_preclear,
};
use crate::decision::{
    DecisionEngine, extract_choice, normalize_choice, decide_and_resolve,
    recovery_menu, exists_variants, ask_llm_recovery, keywords_extract_rewire,
    extract_actions, chat_fail_last, llm_chat, decide_once, looks_like_locate, resolve_var,
};
use crate::access::{
    cancels, register_cancel, unregister_cancel, register_skip, unregister_skip,
    access_gate, AccessVerdict,
};
use crate::sessions::{
    sessions_append_event, session_focus_path, session_context,
    ctx_listing_items, ctx_listing_dir,
};
use crate::providers::find_active_llm;

pub fn active_sessions() -> &'static std::sync::Mutex<std::collections::HashSet<String>> {
    ACTIVE_SESSIONS.get_or_init(|| std::sync::Mutex::new(std::collections::HashSet::new()))
}

pub fn is_session_working(session_id: &str) -> bool {
    if session_id.is_empty() { return false; }
    active_sessions().lock().unwrap().contains(session_id)
}

pub fn set_session_working(session_id: &str, working: bool) {
    if session_id.is_empty() { return; }
    let overall = {
        let mut s = active_sessions().lock().unwrap();
        let was_working = !s.is_empty();
        if working {
            s.insert(session_id.to_string());
        } else {
            s.remove(session_id);
        }
        let is_working = !s.is_empty();
        // Always emit `false` when transitioning to idle OR on repeated clear calls so
        // the OS taskbar marquee can never stay stuck after a race/cancel.
        if was_working != is_working || (!working && !is_working) {
            Some(is_working)
        } else {
            None
        }
    };
    if let Some(is_working) = overall {
        crate::platform::trigger_working_state_callback(is_working);
    }
}

pub struct SessionWorkingGuard {
    session_id: String,
}
impl SessionWorkingGuard {
    pub fn new(session_id: String) -> Self {
        set_session_working(&session_id, true);
        Self { session_id }
    }
}
impl Drop for SessionWorkingGuard {
    fn drop(&mut self) {
        crate::dap::clear_session_dap_active(&self.session_id);
        set_session_working(&self.session_id, false);
    }
}

struct RunActivityGuard;
impl RunActivityGuard {
    fn enter() -> Self {
        crate::projects::begin_agent_run();
        Self
    }
}
impl Drop for RunActivityGuard {
    fn drop(&mut self) {
        crate::projects::end_agent_run();
    }
}

pub async fn agent_cmd(Json(q): Json<AgentQuery>) -> Json<serde_json::Value> {
    let _activity_guard = RunActivityGuard::enter();
    if let Some(ref s_id) = q.session_id {
        if !s_id.is_empty() && crate::sessions::is_session_archived(s_id) {
            return Json(serde_json::json!({
                "status": "error",
                "error": "Session is archived and read-only"
            }));
        }
    }
    let s_id = q.session_id.unwrap_or_default();
    let (message, images) = if let Some(ref atts) = q.attachments {
        process_attachments(&q.message, atts, &s_id)
    } else {
        (q.message, Vec::new())
    };
    let mut noop = |_: serde_json::Value| {};
    let cancel = register_cancel(&q.run_id);
    if let Some(ref cf) = cancel {
        crate::access::register_session_cancel(&s_id, cf.clone());
    }
    // the JSON endpoint has no interactive skip — preclear waits for the verdict
    // HIST: session_id travels in — ctx resolution (previous listing) NEEDS it
    let out = run_agent_flow(message, images, &mut noop, cancel, None, s_id.clone()).await;
    unregister_cancel(&q.run_id);
    crate::access::unregister_session_cancel(&s_id);
    Json(out)
}

/* the user pressed interrupt: flip the cancel flag for the in-flight run */
#[derive(Deserialize)]
pub struct CancelReq {
    #[serde(default)]
    run_id: Option<String>,
    #[serde(default)]
    session_id: Option<String>,
}

pub async fn agent_cancel(Json(q): Json<CancelReq>) -> Json<serde_json::Value> {
    let mut hit = false;
    if let Some(id) = q.run_id.as_deref().map(str::trim).filter(|x| !x.is_empty()) {
        let m = cancels().lock().unwrap();
        if let Some(flag) = m.get(id) {
            flag.store(true, std::sync::atomic::Ordering::Relaxed);
            hit = true;
        }
    }

    // Always try session-indexed cancel as well (essential for automation runs or stale run_ids!)
    if let Some(sid) = q.session_id.as_deref().map(str::trim).filter(|x| !x.is_empty()) {
        if crate::access::cancel_session(sid) {
            hit = true;
        }
        set_session_working(sid, false);
        crate::dap::clear_session_dap_active(sid);
        let prefix = format!("ask-{}-", sid);
        let mut asks = crate::access::access_asks().lock().unwrap();
        let keys: Vec<String> = asks.keys().filter(|k| k.starts_with(&prefix)).cloned().collect();
        for k in keys {
            if let Some(tx) = asks.remove(&k) {
                let _ = tx.send("deny".to_string());
            }
        }
        let cap_prefix = format!("cap_ask_{}_", sid);
        let mut cap_asks = crate::access::capability_asks().lock().unwrap();
        let ckeys: Vec<String> = cap_asks.keys().filter(|k| k.starts_with(&cap_prefix)).cloned().collect();
        for k in ckeys {
            if let Some(tx) = cap_asks.remove(&k) {
                let _ = tx.send("dismiss".to_string());
            }
        }
    } else if q.run_id.as_deref().map(str::trim).filter(|x| !x.is_empty()).is_none() {
        // Neither run_id nor session_id provided: cancel all active flags
        let m = cancels().lock().unwrap();
        for (_, flag) in m.iter() {
            flag.store(true, std::sync::atomic::Ordering::Relaxed);
            hit = true;
        }
        drop(m);
        if let Ok(sm) = crate::access::session_cancels().lock() {
            for (_, flag) in sm.iter() {
                flag.store(true, std::sync::atomic::Ordering::Relaxed);
                hit = true;
            }
        }
        let mut asks = crate::access::access_asks().lock().unwrap();
        for (_k, tx) in asks.drain() {
            let _ = tx.send("deny".to_string());
        }
        let mut cap_asks = crate::access::capability_asks().lock().unwrap();
        for (_k, tx) in cap_asks.drain() {
            let _ = tx.send("dismiss".to_string());
        }
    }

    Json(serde_json::json!({"ok": hit}))
}

/* the user pressed SKIP on the preclear preview: execute the previewed
   decision without waiting for the LLM verdict */
pub async fn agent_skip(Json(q): Json<CancelReq>) -> Json<serde_json::Value> {
    let mut hit = false;
    if let Some(id) = q.run_id.as_deref().map(str::trim).filter(|x| !x.is_empty()) {
        let m = cancels().lock().unwrap();
        if let Some(flag) = m.get(&format!("{}:preclear", id)) {
            flag.store(true, std::sync::atomic::Ordering::Relaxed);
            hit = true;
        }
    }
    Json(serde_json::json!({"ok": hit}))
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct PendingTip {
    pub id: String,
    pub text: String,
    pub ts: u64,
}

fn pending_tips_map() -> &'static std::sync::Mutex<std::collections::HashMap<String, Vec<PendingTip>>> {
    static PENDING_TIPS: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String, Vec<PendingTip>>>> = std::sync::OnceLock::new();
    PENDING_TIPS.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

pub fn drain_pending_tips(session_id: &str) -> Vec<PendingTip> {
    if session_id.trim().is_empty() {
        return Vec::new();
    }
    let mut map = pending_tips_map().lock().unwrap_or_else(|e| e.into_inner());
    map.remove(session_id).unwrap_or_default()
}

/// Appends a mid-run user tip to `session_id` and returns `(tip_id, pending_count)`.
pub fn add_pending_tip(session_id: &str, text: &str) -> Option<(String, usize)> {
    let sid = session_id.trim();
    let clean = text.trim();
    if sid.is_empty() || clean.is_empty() {
        return None;
    }
    let mut map = pending_tips_map().lock().unwrap_or_else(|e| e.into_inner());
    let list = map.entry(sid.to_string()).or_default();
    let id = format!("tip_{}", crate::sessions::now_ms());
    list.push(PendingTip {
        id: id.clone(),
        text: clean.to_string(),
        ts: crate::sessions::now_ms(),
    });
    Some((id, list.len()))
}

#[derive(serde::Deserialize)]
pub struct TipActionReq {
    session_id: String,
    action: String,
    id: Option<String>,
    text: Option<String>,
}

pub async fn agent_tip(Json(q): Json<TipActionReq>) -> Json<serde_json::Value> {
    let sid = q.session_id.trim();
    if sid.is_empty() {
        return Json(serde_json::json!({ "ok": false, "error": "missing session_id" }));
    }
    let mut map = pending_tips_map().lock().unwrap_or_else(|e| e.into_inner());
    let list = map.entry(sid.to_string()).or_default();
    match q.action.as_str() {
        "add" => {
            let text = q.text.unwrap_or_default().trim().to_string();
            if text.is_empty() {
                return Json(serde_json::json!({ "ok": false, "error": "empty tip" }));
            }
            let id = q.id.unwrap_or_else(|| format!("tip_{}", crate::sessions::now_ms()));
            list.push(PendingTip {
                id: id.clone(),
                text,
                ts: crate::sessions::now_ms(),
            });
            Json(serde_json::json!({ "ok": true, "id": id, "count": list.len() }))
        }
        "add_if_dap" => {
            if !crate::dap::is_session_dap_active(sid) {
                return Json(serde_json::json!({ "ok": true, "added_as_tip": false }));
            }
            let text = q.text.unwrap_or_default().trim().to_string();
            if text.is_empty() {
                return Json(serde_json::json!({ "ok": false, "added_as_tip": false, "error": "empty tip" }));
            }
            let id = q.id.unwrap_or_else(|| format!("tip_{}", crate::sessions::now_ms()));
            list.push(PendingTip {
                id: id.clone(),
                text,
                ts: crate::sessions::now_ms(),
            });
            Json(serde_json::json!({ "ok": true, "added_as_tip": true, "id": id, "count": list.len() }))
        }
        "update" => {
            let id = q.id.unwrap_or_default();
            let text = q.text.unwrap_or_default().trim().to_string();
            if let Some(item) = list.iter_mut().find(|t| t.id == id) {
                if !text.is_empty() {
                    item.text = text;
                }
                return Json(serde_json::json!({ "ok": true, "id": id }));
            }
            Json(serde_json::json!({ "ok": false, "error": "already_sent" }))
        }
        "remove" => {
            let id = q.id.unwrap_or_default();
            let before = list.len();
            list.retain(|t| t.id != id);
            Json(serde_json::json!({ "ok": list.len() < before, "id": id }))
        }
        "clear" => {
            list.clear();
            Json(serde_json::json!({ "ok": true }))
        }
        _ => Json(serde_json::json!({ "ok": false, "error": "unknown action" })),
    }
}

/* Sessions, context, and history logic are now modularized in src/sessions.rs and src/context.rs */



/* ---- Streaming agent endpoint ----------------------------------------------
   The same run_agent_flow emits NDJSON events line-by-line as they happen:
   {"ev":"route","action":...,"engine":...}
   {"ev":"attempt","n":1,"args":[...]}
   {"ev":"result","n":1,"ok":true,"out":"..."}
   {"ev":"verify","n":1,"valid":true|false}
   {"ev":"rethink"}
   {"ev":"final", ...full response payload...}
   The UI renders each step live (tool name collapsed, retries visible) and
   replaces the typing dots with the final answer when it arrives. */
pub struct EventStream {
    rx: tokio::sync::mpsc::Receiver<String>,
}

impl futures_core::Stream for EventStream {
    type Item = Result<String, std::convert::Infallible>;
    fn poll_next(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Option<Self::Item>> {
        match self.rx.poll_recv(cx) {
            std::task::Poll::Ready(Some(s)) => std::task::Poll::Ready(Some(Ok(s))),
            std::task::Poll::Ready(None) => std::task::Poll::Ready(None),
            std::task::Poll::Pending => std::task::Poll::Pending,
        }
    }
}

static SESSION_RUNS: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String, String>>> = std::sync::OnceLock::new();
fn session_runs() -> &'static std::sync::Mutex<std::collections::HashMap<String, String>> {
    SESSION_RUNS.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

pub async fn agent_cmd_stream(Json(q): Json<AgentQuery>) -> Response {
    let (tx, rx) = tokio::sync::mpsc::channel::<String>(64);
    let session_id = q.session_id.clone().unwrap_or_default();
    if !session_id.is_empty() && crate::sessions::is_session_archived(&session_id) {
        let err_ev = serde_json::json!({
            "ev": "error",
            "error": "Session is archived and read-only"
        });
        let _ = tx.try_send(err_ev.to_string() + "\n");
        let body = axum::body::Body::from_stream(EventStream { rx });
        return Response::builder()
            .header("Content-Type", "application/x-ndjson")
            .header("Cache-Control", "no-cache")
            .body(body)
            .unwrap();
    }
    let (message, images) = if let Some(ref atts) = q.attachments {
        process_attachments(&q.message, atts, &session_id)
    } else {
        (q.message, Vec::new())
    };
    let run_id = q.run_id.clone();
    let this_run_id = run_id.clone().unwrap_or_default();
    if !session_id.is_empty() && !this_run_id.is_empty() {
        session_runs().lock().unwrap().insert(session_id.clone(), this_run_id.clone());
    }
    let log_session = session_id.clone();
    let start_truncate_gen = crate::sessions::get_session_truncate_gen(&session_id);
    let cancel = register_cancel(&q.run_id);
    if let Some(ref cf) = cancel {
        crate::access::register_session_cancel(&session_id, cf.clone());
    }
    let preclear_skip = register_skip(&q.run_id);
    tokio::spawn(async move {
        let _activity_guard = RunActivityGuard::enter();
        let tx2 = tx.clone();
        let emit_session = session_id.clone();
        let run_id_for_emit = this_run_id.clone();
        let mut emit = move |ev: serde_json::Value| {
            let mut ev = ev;
            if ev.is_object() {
                let obj = ev.as_object_mut().unwrap();
                if !obj.contains_key("ts") {
                    obj.insert("ts".to_string(), serde_json::json!(crate::sessions::now_ms()));
                }
            }
            /* durable session mirror: the event lands in the session's JSONL
               log as it is produced, independent of the browser (which may
               close, crash or switch sessions mid-run) */
            if !emit_session.is_empty() {
                let not_truncated = crate::sessions::get_session_truncate_gen(&emit_session) == start_truncate_gen;
                let is_current = if !run_id_for_emit.is_empty() {
                    session_runs().lock().unwrap().get(&emit_session).map_or(true, |id| id == &run_id_for_emit)
                } else {
                    true
                };
                if not_truncated && is_current {
                    sessions_append_event(&emit_session, &ev);
                }
            }
            let _ = tx2.try_send(ev.to_string() + "\n");
        };
        let orig_user_message = message.clone();
        let cancel_flag = cancel.clone();
        let mut payload = run_agent_flow(message, images, &mut emit, cancel, preclear_skip, session_id.clone()).await;
        let _was_cancelled = cancel_flag.as_ref().map_or(false, |c| c.load(std::sync::atomic::Ordering::Relaxed));
        unregister_cancel(&run_id);
        unregister_skip(&run_id);
        crate::access::unregister_session_cancel(&session_id);
        if !log_session.is_empty() {
            let not_truncated = crate::sessions::get_session_truncate_gen(&log_session) == start_truncate_gen;
            let is_current = if !this_run_id.is_empty() {
                session_runs().lock().unwrap().get(&log_session).map_or(true, |id| id == &this_run_id)
            } else {
                true
            };
            if not_truncated && is_current {
                if payload.get("ok").and_then(serde_json::Value::as_bool) == Some(true) {
                    let model_abs = payload.get("abstract").and_then(serde_json::Value::as_str);
                    let final_abs = compute_turn_abstract(&orig_user_message, model_abs);
                    crate::db::update_latest_user_msg_abstract(&log_session, &final_abs);
                }
                if let Some(obj) = payload.as_object_mut() {
                    obj.remove("abstract");
                }
                sessions_append_event(&log_session, &payload);
            }
        }
        let _ = tx.send(payload.to_string() + "\n").await;
    });
    let body = axum::body::Body::from_stream(EventStream { rx });
    Response::builder()
        .header("Content-Type", "application/x-ndjson")
        .header("Cache-Control", "no-cache")
        .body(body)
        .unwrap()
}

/* One stage-1 classification round: engines run in order; the first parsable
   action choice wins. Returns (raw decision, engine+action); checks cancel
   between engines so an interrupt during the round still stops cleanly. */
pub async fn stage1_decide(
    client: &Client,
    engines: &[DecisionEngine],
    state: &serde_json::Value,
    questions: &serde_json::Value,
    notes: &mut serde_json::Map<String, serde_json::Value>,
    cancel: &(impl Fn() -> bool + Send + Sync),
) -> (Option<serde_json::Value>, Option<(String, String)>) {
    let mut raw: Option<serde_json::Value> = None;
    let mut chosen: Option<(String, String)> = None;

    for eng in engines {
        if cancel() {
            return (raw, chosen);
        }
        match crate::decision::decide_once(client, eng, state, questions).await {
            Ok(d) => {
                raw = Some(d.clone());
                if let Some(choice) = extract_choice(&d, "action").map(|c| normalize_choice(&c)) {
                    if choice != "none" {
                        chosen = Some((eng.name.to_string(), choice));
                        return (raw, chosen);
                    }
                }
                notes.insert(eng.name.to_string(), serde_json::json!("decision answer is none or unparsable"));
            }
            Err(e) => {
                notes.insert(eng.name.to_string(), serde_json::json!(e));
            }
        }
    }
    (raw, chosen)
}

/// Per-turn tracker so any Decision Maker error notifies the user concisely once
/// and delegates remaining Decision tasks in the same message to the active Chat LLM.
pub struct TurnDecisionFallback {
    degraded: std::sync::atomic::AtomicBool,
    notified: std::sync::atomic::AtomicBool,
}

impl TurnDecisionFallback {
    pub fn new() -> std::sync::Arc<Self> {
        std::sync::Arc::new(Self {
            degraded: std::sync::atomic::AtomicBool::new(false),
            notified: std::sync::atomic::AtomicBool::new(false),
        })
    }

    pub fn is_degraded(&self) -> bool {
        self.degraded.load(std::sync::atomic::Ordering::Relaxed)
    }

    pub fn notify(&self, err: &str, emit: &mut impl FnMut(serde_json::Value)) {
        self.degraded.store(true, std::sync::atomic::Ordering::Relaxed);
        if !self.notified.swap(true, std::sync::atomic::Ordering::Relaxed) {
            emit(serde_json::json!({
                "ev": "decision_fallback",
                "error": crate::decision::format_decision_error_summary(err),
                "ts": crate::sessions::now_ms()
            }));
        }
    }
}

async fn identify_tools_with_fallback(
    client: &Client,
    engines: &[DecisionEngine],
    settings: &crate::storage::Settings,
    tasks: &[String],
    fb: &TurnDecisionFallback,
    emit: &mut impl FnMut(serde_json::Value),
) -> Vec<String> {
    let llm_eng_opt = crate::providers::llm_as_decision_engine(settings);
    if fb.is_degraded() {
        if let Some(ref llm_eng) = llm_eng_opt {
            return crate::decision::identify_tools_for_tasks(client, std::slice::from_ref(llm_eng), tasks).await;
        }
    }
    let (tools, err_opt) = crate::decision::identify_tools_for_tasks_with_error(client, engines, tasks).await;
    if let Some(err) = err_opt {
        fb.notify(&err, emit);
        if let Some(ref llm_eng) = llm_eng_opt {
            return crate::decision::identify_tools_for_tasks(client, std::slice::from_ref(llm_eng), tasks).await;
        }
    }
    tools
}

async fn advance_subtask_after_step(
    client: &Client,
    engines: &[DecisionEngine],
    is_dual_mode: bool,
    settings: &crate::storage::Settings,
    fb: &TurnDecisionFallback,
    step_text: &str,
    step_payload: &serde_json::Value,
    active_subtask: &mut Option<String>,
    remaining_subtasks: &mut Vec<String>,
    emit: &mut impl FnMut(serde_json::Value),
    cancel: &(impl Fn() -> bool + Send + Sync),
) {
    let ok = step_payload.get("ok").and_then(serde_json::Value::as_bool).unwrap_or(true);
    let current_sub = match active_subtask.as_ref() {
        Some(s) if ok => s.clone(),
        _ => return,
    };
    if remaining_subtasks.is_empty() {
        // Keep the final checklist item active until finalize_remaining_subtasks marks it done
        return;
    }
    let step_action = step_payload.get("action").and_then(serde_json::Value::as_str).unwrap_or("");
    let step_tool_str = step_payload.get("tool").and_then(serde_json::Value::as_str).unwrap_or(step_action);
    let rep = step_payload.get("reply").and_then(serde_json::Value::as_str).unwrap_or("");
    let step_args: Vec<String> = step_payload.get("args")
        .and_then(|a| a.as_array())
        .map(|arr| arr.iter().filter_map(|v| v.as_str().map(String::from)).collect())
        .unwrap_or_else(|| step_text.split_whitespace().skip(1).map(String::from).collect());

    // Priority 1: Active Decision Model; Priority 2: Efficient LLM fallback (only when remaining subtasks exist)
    let llm_fb_eng = crate::providers::llm_as_decision_engine(settings);
    let dec_slice: &[DecisionEngine] = if is_dual_mode && !fb.is_degraded() { engines } else { &[] };
    let (is_sub_done, err_opt) = crate::decision::is_subtask_completed_by_step_with_fallback(
        client, dec_slice, llm_fb_eng.as_ref(), &current_sub, step_text, step_tool_str, &step_args, rep, cancel,
    ).await;
    if let Some(err) = err_opt {
        fb.notify(&err, emit);
    }

    if is_sub_done {
        emit(serde_json::json!({
            "ev": "subtask_done",
            "title": &current_sub,
            "ts": crate::sessions::now_ms()
        }));
        if !remaining_subtasks.is_empty() {
            let next_sub = remaining_subtasks.remove(0);
            emit(serde_json::json!({
                "ev": "subtask_start",
                "title": &next_sub,
                "ts": crate::sessions::now_ms()
            }));
            *active_subtask = Some(next_sub);
        } else {
            emit(serde_json::json!({
                "ev": "subtask_all_done",
                "ts": crate::sessions::now_ms()
            }));
            *active_subtask = None;
        }
    }
}

fn finalize_remaining_subtasks(
    active_subtask: &mut Option<String>,
    remaining_subtasks: &mut Vec<String>,
    emit: &mut impl FnMut(serde_json::Value),
) {
    if let Some(sub) = active_subtask.take() {
        emit(serde_json::json!({
            "ev": "subtask_done",
            "title": &sub,
            "ts": crate::sessions::now_ms()
        }));
        for rem in remaining_subtasks.drain(..) {
            emit(serde_json::json!({
                "ev": "subtask_start",
                "title": &rem,
                "ts": crate::sessions::now_ms()
            }));
            emit(serde_json::json!({
                "ev": "subtask_done",
                "title": &rem,
                "ts": crate::sessions::now_ms()
            }));
        }
        emit(serde_json::json!({
            "ev": "subtask_all_done",
            "ts": crate::sessions::now_ms()
        }));
    }
}

/// Execute one native tool call with access gate, Decision Maker Role 2 risk check,
/// diff capture, and event emission.
fn canonical_batch_group(exec_name: &str) -> &'static str {
    match exec_name {
        "read_file" | "list_files" | "list_dir" => "read",
        "find_files" | "search_files" | "grep_search" => "find",
        "delete_file" | "rename_file" | "copy_file" => "file",
        "code_search" => "code_search",
        "web_search" => "web_search",
        "web_fetch" => "web_fetch",
        _ => "",
    }
}

fn extract_step_target_arg(exec_name: &str, args: &[String]) -> Option<String> {
    if matches!(exec_name, "find_files" | "search_files" | "grep_search") {
        args.get(1).or_else(|| args.first()).cloned()
    } else {
        args.first().cloned()
    }
}

fn format_batch_step_label(tool: &str, args: &[String]) -> String {
    if args.is_empty() {
        tool.to_string()
    } else {
        let joined = args
            .iter()
            .map(|s| {
                let trimmed = s.trim();
                let short = if trimmed.contains('/') || trimmed.contains('\\') {
                    std::path::Path::new(trimmed)
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or(trimmed)
                } else {
                    trimmed
                };
                short.chars().take(40).collect::<String>()
            })
            .collect::<Vec<_>>()
            .join(" · ");
        format!("{} {}", tool, joined)
    }
}

fn format_batch_tool_outputs(outs: &[String]) -> String {
    if outs.is_empty() {
        return String::new();
    }
    if outs.len() == 1 {
        return outs[0].chars().take(16000).collect();
    }
    let total_budget = 24_000usize;
    let per_item = (total_budget / outs.len()).max(1_800);
    let mut parts = Vec::with_capacity(outs.len());
    for s in outs {
        let len = s.chars().count();
        if len > per_item {
            let head: String = s.chars().take(per_item.saturating_sub(68)).collect();
            parts.push(format!(
                "{}\n...[truncated in batch ({} chars); call read with start_line/end_line]",
                head, len
            ));
        } else {
            parts.push(s.clone());
        }
    }
    parts.join("\n---\n")
}

/// Strip ANSI color/cursor escape sequences and collapse only *exact* consecutive duplicate lines.
/// Never drops unique lines, error details, or non-identical output.
fn collapse_terminal_noise(input: &str) -> String {
    if !input.contains('\x1b') && input.lines().count() < 4 {
        return input.to_string();
    }
    let mut cleaned = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\x1b' {
            if matches!(chars.peek(), Some('[')) {
                chars.next();
                while let Some(c) = chars.next() {
                    if c.is_ascii_alphabetic() {
                        break;
                    }
                }
                continue;
            }
        }
        cleaned.push(ch);
    }

    let mut out_lines: Vec<String> = Vec::new();
    let mut prev: Option<&str> = None;
    let mut repeat_count: usize = 0;

    for line in cleaned.lines() {
        if Some(line) == prev && !line.trim().is_empty() {
            repeat_count += 1;
        } else {
            if repeat_count >= 2 {
                out_lines.push(format!("... (previous line repeated {} more times)", repeat_count));
            } else if repeat_count == 1 {
                if let Some(p) = prev {
                    out_lines.push(p.to_string());
                }
            }
            out_lines.push(line.to_string());
            prev = Some(line);
            repeat_count = 0;
        }
    }
    if repeat_count >= 2 {
        out_lines.push(format!("... (previous line repeated {} more times)", repeat_count));
    } else if repeat_count == 1 {
        if let Some(p) = prev {
            out_lines.push(p.to_string());
        }
    }
    let mut res = out_lines.join("\n");
    if input.ends_with('\n') {
        res.push('\n');
    }
    res
}

fn is_terminal_like_tool(name: &str) -> bool {
    matches!(
        name,
        "shell" | "exec_command" | "run_command" | "terminal" | "bash" | "cmd" | "powershell" | "git"
    )
}

/// Build a strict read_cache key bound to exact args AND the file's current mtime/size.
/// Returns None if file metadata cannot be read (forcing a fresh uncached read).
fn strict_read_cache_key(args: &[String]) -> Option<String> {
    let path_str = args.first()?;
    let resolved = crate::tools::resolve_target_path(path_str);
    let meta = std::fs::metadata(&resolved).ok()?;
    if meta.is_dir() {
        return None;
    }
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let len = meta.len();
    let range_suffix = args[1..].join("|");
    Some(format!(
        "{}|{}|mtime:{}|len:{}",
        resolved.to_string_lossy().replace('\\', "/").to_lowercase(),
        range_suffix,
        mtime,
        len
    ))
}

async fn execute_single_native_tool(
    tc: &crate::decision::NativeToolCall,
    session_id: &str,
    session_proj: &str,
    settings: &crate::storage::Settings,
    engines: &[DecisionEngine],
    decision_fb: &TurnDecisionFallback,
    advisor_uses: &mut usize,
    ui_watch: bool,
    run_allow: &mut std::collections::HashSet<String>,
    run_noask: &mut std::collections::HashSet<String>,
    read_cache: &mut std::collections::HashSet<String>,
    notes: &mut serde_json::Map<String, serde_json::Value>,
    emit: &mut impl FnMut(serde_json::Value),
    cancel: &(impl Fn() -> bool + Send + Sync),
) -> (String, Vec<String>, bool, String, Option<serde_json::Value>) {
    let items = crate::native_tools::tool_call_to_exec_args_list(&tc.name, &tc.arguments, session_proj);
    let is_batch = items.len() > 1;
    let mut first_exec_name = String::new();
    let mut first_args: Vec<String> = Vec::new();
    let mut all_ok = true;
    let mut combined_outs: Vec<String> = Vec::with_capacity(items.len());
    let mut last_diff_obj: Option<serde_json::Value> = None;
    let mut collected_images: Vec<serde_json::Value> = Vec::new();

    if is_batch {
        let batch_tool = items[0].0.clone();
        let batch_args: Vec<String> = items
            .iter()
            .filter_map(|(en, a)| extract_step_target_arg(en, a))
            .collect();
        first_exec_name = batch_tool.clone();
        first_args = batch_args.clone();
        let step_label = format_batch_step_label(&batch_tool, &batch_args);
        emit(serde_json::json!({ "ev": "step", "text": &step_label }));
        emit(serde_json::json!({ "ev": "attempt", "n": 1, "tool": &batch_tool, "args": &batch_args }));
    }

    for (item_idx, (exec_name, args)) in items.into_iter().enumerate() {
        if !is_batch && item_idx == 0 {
            first_exec_name = exec_name.clone();
            first_args = args.clone();
        }
        if !is_batch {
            let step_label = if args.is_empty() {
                exec_name.clone()
            } else {
                format!("{} {}", exec_name, args.first().map(|s| s.chars().take(60).collect::<String>()).unwrap_or_default())
            };
            emit(serde_json::json!({ "ev": "step", "text": &step_label }));
            emit(serde_json::json!({ "ev": "attempt", "n": 1, "tool": &exec_name, "args": &args }));
        }

        let var_base = if session_proj.is_empty() { None } else { Some(session_proj.to_string()) };
        let gate_verdict = if exec_name.starts_with("mcp:") {
            crate::access::access_gate_mcp(&exec_name, &tc.arguments, session_id, ui_watch, run_allow, run_noask, notes, emit).await
        } else {
            crate::access::access_gate(&exec_name, &args, &var_base, session_id, ui_watch, run_allow, run_noask, notes, emit).await
        };
        match gate_verdict {
            crate::access::AccessVerdict::Proceed => {}
            crate::access::AccessVerdict::Blocked(reason) => {
                if !is_batch {
                    emit(serde_json::json!({ "ev": "result", "ok": false, "out": &reason }));
                }
                all_ok = false;
                combined_outs.push(reason);
                continue;
            }
        }

        // Decision Maker Role 2: Independent lightweight risk check for shell/destructive tools
        if matches!(exec_name.as_str(), "run_terminal_command" | "delete_file") && !engines.is_empty() && !decision_fb.is_degraded() {
            let target_input = args.first().map(String::as_str).unwrap_or("");
            let llm_fb_eng = crate::providers::llm_as_decision_engine(settings);
            let (is_risky, err_opt) = crate::decision::assess_command_risk_with_fallback(
                &crate::storage::create_http_client(),
                engines,
                llm_fb_eng.as_ref(),
                &exec_name,
                target_input,
                cancel,
            ).await;
            if let Some(err) = err_opt {
                decision_fb.notify(&err, emit);
            }
            if is_risky {
                notes.insert("role2_risk_flagged".to_string(), serde_json::json!(target_input));
            }
        }

        let res: Result<String, String> = if exec_name.starts_with("mcp:") {
            crate::mcp::call_mcp_tool_by_name(&exec_name, &tc.arguments, session_id).await
        } else if exec_name == "run_terminal_command" {
            let cmd_str = args.first().map(String::as_str).unwrap_or("");
            let cwd_opt = args.get(1).map(String::as_str);
            crate::terminal::run_monitored_command(cmd_str, cwd_opt, session_id, &mut *emit, cancel).await
        } else if exec_name == "web_search" {
            let q = args.first().map(String::as_str).unwrap_or("");
            match crate::access::check_capability_gate(session_id, "web_search", &mut *emit, cancel).await {
                crate::access::CapabilityVerdict::Enabled => crate::tools::run_web_search(q).await,
                crate::access::CapabilityVerdict::Dismissed => {
                    let search_url = format!("https://www.bing.com/search?q={}", crate::tools::url_percent_encode(q));
                    if let Some(b_res) = dispatch_browser_tool("browser_navigate", &[search_url]).await {
                        b_res
                    } else {
                        crate::tools::run_web_search(q).await
                    }
                }
            }
        } else if exec_name == "web_fetch" {
            let u = args.first().map(String::as_str).unwrap_or("");
            crate::tools::run_web_fetch(u).await
        } else if exec_name == "advisor" {
            let q = args.first().map(String::as_str).unwrap_or("");
            run_advisor_consult(q, session_id, advisor_uses, &mut *emit).await
        } else if exec_name == "ask" || exec_name == "decision" {
            let st = args.first().map(String::as_str).unwrap_or("");
            let instr = args.get(1).map(String::as_str).unwrap_or("");
            let crit = args.get(2).map(String::as_str).unwrap_or("");
            run_decision_consult(st, instr, crit).await
        } else if exec_name == "run_flow" {
            let raw_json = args.first().map(String::as_str).unwrap_or("{}");
            run_flow_script(
                raw_json,
                session_proj,
                session_id,
                ui_watch,
                emit,
                cancel,
                notes,
                run_allow,
                run_noask,
                &var_base,
            ).await
        } else if exec_name == "batch" {
            let raw_json = args.first().map(String::as_str).unwrap_or("{}");
            run_batch_steps(
                raw_json,
                session_proj,
                session_id,
                ui_watch,
                emit,
                cancel,
                notes,
                run_allow,
                run_noask,
                &var_base,
            ).await
        } else if let Some(b_res) = dispatch_browser_tool(&exec_name, &args).await {
            b_res
        } else {
            crate::tools::exec_tool(&exec_name, &args, session_id)
        };

        let (ok, mut out_str) = match res {
            Ok(o) => (true, o),
            Err(e) => (false, e),
        };

        if ok && out_str.starts_with("IMAGE_FILE|") {
            let parts: Vec<&str> = out_str.splitn(4, '|').collect();
            if parts.len() == 4 {
                let img_path = parts[1].to_string();
                let img_size = parts[2].to_string();
                let data_url = parts[3].to_string();
                out_str = format!("Loaded image '{}' ({} bytes) for visual inspection.", img_path, img_size);
                collected_images.push(serde_json::json!({ "path": img_path, "url": data_url }));
            }
        }

        if ok && exec_name == "read_file" {
            let line_count = out_str.lines().count();
            let had_range = args.get(1).map(|s| !s.trim().is_empty()).unwrap_or(false)
                || args.get(2).map(|s| !s.trim().is_empty()).unwrap_or(false);
            if !had_range && line_count > 300 {
                let p_low = args.first().map(|s| s.to_ascii_lowercase()).unwrap_or_default();
                let is_code = [".rs", ".js", ".ts", ".tsx", ".jsx", ".py", ".go", ".java", ".c", ".cpp", ".h", ".cs", ".rb", ".php"]
                    .iter()
                    .any(|ext| p_low.ends_with(ext));
                if is_code {
                    out_str.push_str(&format!(
                        "\n\n[Tip: large file ({} lines); next time prefer decia.outline(path) or read_file with start_line/end_line to save tokens.]",
                        line_count
                    ));
                }
            }
        }

        // Automatic Post-Edit Diagnostics / Compiler Feedback (when edit_file/write_file succeeds)
        if ok && matches!(exec_name.as_str(), "edit_file" | "write_file") && settings.is_auto_healing_enabled() {
            let edited_arg = args.first().cloned().unwrap_or_default();
            let root_path = if !session_proj.is_empty() {
                std::path::PathBuf::from(session_proj)
            } else {
                std::path::Path::new(&edited_arg)
                    .parent()
                    .map(|p| p.to_path_buf())
                    .unwrap_or_else(|| std::path::PathBuf::from("."))
            };
            let edited_pb = if edited_arg.is_empty() {
                None
            } else {
                Some(std::path::PathBuf::from(&edited_arg))
            };
            if let Ok(Some((desc, diag_ok, diag_out))) = tokio::task::spawn_blocking(move || {
                let cmd = crate::autoheal::detect_fast_diagnostics_command(&root_path, edited_pb.as_deref())?;
                let (d_ok, d_out) = crate::autoheal::execute_verification(&cmd, &root_path);
                Some((cmd.desc, d_ok, d_out))
            }).await {
                if diag_ok {
                    out_str.push_str(&format!("\n\n[Auto-Diagnostics PASSED: {}]", desc));
                } else {
                    let clipped: String = diag_out.trim().chars().take(900).collect();
                    out_str.push_str(&format!(
                        "\n\n[Auto-Diagnostics ERRORS ({}) — fix these before finishing:\n{}]",
                        desc, clipped
                    ));
                }
            }
        }

        if let Some(pos) = out_str.find("diff_id:") {
            let did = out_str[pos + 8..].split(&[' ', ')', '}', ',', '\n', '\r'][..]).next().unwrap_or("").trim();
            if !did.is_empty() {
                if let Some(dp) = crate::sessions::get_diff_payload(did) {
                    emit(serde_json::json!({ "ev": "file_diff", "diff": &dp }));
                    last_diff_obj = Some(dp);
                }
            }
        }

        if !is_batch {
            emit(serde_json::json!({
                "ev": "result",
                "ok": ok,
                "out": &out_str
            }));
        }

        if !ok {
            all_ok = false;
            let err_head: String = out_str
                .lines()
                .find(|l| !l.trim().is_empty())
                .unwrap_or("")
                .trim()
                .chars()
                .take(120)
                .collect();
            let sig = format!("{}|{}", exec_name, err_head);
            let prev_sig = notes.get("_stall_last_sig").and_then(|v| v.as_str()).unwrap_or("");
            let rep_count = if prev_sig == sig {
                notes.get("_stall_repeat_count").and_then(|v| v.as_u64()).unwrap_or(1) + 1
            } else {
                1
            };
            notes.insert("_stall_last_sig".to_string(), serde_json::json!(sig));
            notes.insert("_stall_repeat_count".to_string(), serde_json::json!(rep_count));
            if rep_count >= 2 {
                out_str.push_str(&format!(
                    "\n\n[Stall Guard: same tool error repeated {} times — change approach, tool, or arguments instead of retrying identically.]",
                    rep_count
                ));
            }
        } else {
            notes.remove("_stall_last_sig");
            notes.remove("_stall_repeat_count");
        }
        let mut msg_out = if is_terminal_like_tool(&exec_name) {
            collapse_terminal_noise(&out_str)
        } else {
            out_str
        };
        if ok && exec_name == "read_file" && !msg_out.starts_with("Loaded image '") {
            if let Some(rkey) = strict_read_cache_key(&args) {
                if !read_cache.insert(rkey) {
                    msg_out = "Already in context above (exact file & line range unchanged — reuse previous read output).".to_string();
                }
            }
        }
        combined_outs.push(msg_out);
    }

    let joined_outs = format_batch_tool_outputs(&combined_outs);
    if is_batch {
        emit(serde_json::json!({
            "ev": "result",
            "ok": all_ok,
            "out": &joined_outs
        }));
    }

    if !collected_images.is_empty() {
        let img_val = if collected_images.len() == 1 {
            collected_images.into_iter().next().unwrap()
        } else {
            serde_json::Value::Array(collected_images)
        };
        notes.insert(format!("__img_{}", tc.id), img_val);
    }

    (first_exec_name, first_args, all_ok, joined_outs, last_diff_obj)
}

fn compute_turn_abstract(user_msg: &str, model_abstract: Option<&str>) -> String {
    let user_norm = user_msg.trim().to_string();
    let user_len = user_norm.chars().count();
    if user_len <= 120 {
        return user_norm;
    }
    if let Some(raw_abs) = model_abstract {
        let abs_clean = raw_abs.trim().to_string();
        let abs_len = abs_clean.chars().count();
        if abs_len > 0 && abs_len < user_len {
            return abs_clean;
        }
    }
    user_norm
}

const RESUME_MARKER: &str = "__DECIA_RESUME__";

#[derive(Clone)]
struct NativeResumeCheckpoint {
    original_message: String,
    messages: Vec<serde_json::Value>,
    all_diffs: Vec<serde_json::Value>,
    executed_any_tool: bool,
    planned_subtasks: Vec<String>,
    remaining_subtasks: Vec<String>,
    active_subtask: Option<String>,
    set_plans_used: bool,
    tools_tokens: usize,
    send_tools: bool,
}

fn native_resume_checkpoints() -> &'static std::sync::Mutex<std::collections::HashMap<String, NativeResumeCheckpoint>> {
    static MAP: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String, NativeResumeCheckpoint>>> = std::sync::OnceLock::new();
    MAP.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

/// Unified Native Tool Calling ReAct loop (replaces separate Light/Normal prompt pipelines).
/// Keeps `system` + `tools` prefix constant during a session for maximum Prompt Cache Hit Rate.
async fn run_native_tool_loop(
    client: &Client,
    url: &str,
    auth: &str,
    model: &str,
    pid: &str,
    message: &str,
    hist_recent: &[String],
    images: &[String],
    completed_steps: &[crate::sessions::CompletedStep],
    active_proj_ref: Option<(&str, &str)>,
    session_id: &str,
    session_proj: &str,
    settings: &crate::storage::Settings,
    engines: &[DecisionEngine],
    decision_fb: &TurnDecisionFallback,
    send_tools: bool,
    ui_watch: bool,
    emit: &mut impl FnMut(serde_json::Value),
    cancel: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    resume_cp: Option<NativeResumeCheckpoint>,
) -> Result<serde_json::Value, Option<String>> {
    let flow_start = std::time::Instant::now();
    let cancelled = || cancel.as_ref().map_or(false, |c| c.load(std::sync::atomic::Ordering::Relaxed));
    let unified_sys = crate::sessions::chat_system_text_with_project(active_proj_ref);

    // Build monotonic user prompt (history -> browser -> symbols -> completed_steps -> user request)
    let mut user_msg = String::new();
    if !hist_recent.is_empty() {
        user_msg.push_str("[Recent turns]:\n");
        for ln in hist_recent {
            user_msg.push_str("- ");
            user_msg.push_str(ln);
            user_msg.push('\n');
        }
    }
    let browser_state = crate::browser::get_browser_state().await;
    if browser_state.is_active && !browser_state.url.is_empty() && browser_state.url != "about:blank" {
        let top_elements = browser_state.interactive.iter().take(25).cloned().collect::<Vec<_>>().join("\n");
        if !user_msg.is_empty() { user_msg.push_str("\n\n"); }
        user_msg.push_str(&format!(
            "[In-App Browser State]:\n- Active Tab URL: {}\n- Page Title: {}\n- Visible Interactive Elements & Links:\n{}\n",
            browser_state.url,
            browser_state.title,
            if top_elements.is_empty() { "(no interactive elements detected)" } else { &top_elements }
        ));
    }
    if let Some((_, ppath)) = active_proj_ref {
        if !ppath.is_empty() {
            if let Some(syms) = crate::indexer::get_relevant_symbols_snippet(std::path::Path::new(ppath), message, 4) {
                if !user_msg.is_empty() { user_msg.push_str("\n\n"); }
                user_msg.push_str(&format!("[Relevant Codebase Symbols]:\n{}\n", syms));
            }
        }
    }
    if !completed_steps.is_empty() {
        if !user_msg.is_empty() { user_msg.push_str("\n\n"); }
        user_msg.push_str("[Completed Steps & Results]:\n");
        for cs in completed_steps {
            user_msg.push_str(&format!("- {}: {}\n", cs.step, crate::sessions::truncated(cs.output.trim(), 250)));
        }
    }
    if !user_msg.is_empty() {
        user_msg.push_str("\n\n[User Request]:\n");
    }
    user_msg.push_str(message);

    let build_user_content = |txt: &str| -> serde_json::Value {
        if images.is_empty() {
            serde_json::json!(txt)
        } else {
            let img_refs: Vec<Option<String>> = message
                .lines()
                .filter(|l| l.starts_with("[Attached Image: "))
                .map(|l| {
                    l.split(" | ref: \"")
                        .nth(1)
                        .and_then(|rest| rest.strip_suffix("\"]"))
                        .map(String::from)
                })
                .collect();
            let mut parts = vec![serde_json::json!({ "type": "text", "text": txt })];
            for (idx, img) in images.iter().enumerate() {
                if let Some(ref_txt) = img_refs.get(idx).and_then(|r| r.as_deref()).filter(|s| !s.is_empty()) {
                    parts.push(serde_json::json!({ "type": "text", "text": format!("[Image ref: \"{}\"]", ref_txt) }));
                }
                parts.push(serde_json::json!({ "type": "image_url", "image_url": { "url": img } }));
            }
            serde_json::json!(parts)
        }
    };
    let mut advisor_uses: usize = 0;
    let advisor_active = crate::providers::find_active_advisor(settings).is_some()
        && crate::providers::find_active_llm(settings).is_some();
    let advisor_max = settings.advisor_max_uses();
    let mut user_msg_for_llm = user_msg.clone();
    let mut executor_advisor_mode = if engines.is_empty() || decision_fb.is_degraded() {
        crate::sessions::AdvisorPromptMode::ExecutorManualFirst
    } else {
        crate::sessions::AdvisorPromptMode::ExecutorMidTaskOnly
    };

    if send_tools && resume_cp.is_none() && advisor_active && advisor_max > 0 {
        if !engines.is_empty() && !decision_fb.is_degraded() {
            let prev_assistant_reply = crate::sessions::last_assistant_reply(session_id);
            let max_prev_chars = if let Some(pcfg) = crate::storage::provider_list(settings)
                .into_iter()
                .find(|p| p.active_decision == Some(true))
            {
                let dec_ctx_tokens = crate::context::ctx_fetch_limit(client, &pcfg)
                    .await
                    .map(|(_, n)| n.max(2_048) as usize)
                    .unwrap_or(8_192);
                // Reserve ~1,000 tokens for instructions/current user message/JSON framing.
                dec_ctx_tokens.saturating_sub(1_000).saturating_mul(3).max(1_500)
            } else {
                20_000
            };
            emit(serde_json::json!({
                "ev": "llm_phase",
                "phase": "decision"
            }));
            let (verdict_opt, gate_err) = crate::decision::classify_needs_advisor_plan_decision_only(
                client,
                engines,
                message,
                prev_assistant_reply.as_deref(),
                max_prev_chars,
                &cancelled,
            )
            .await;
            if let Some(err) = gate_err {
                decision_fb.notify(&err, emit);
            }
            match verdict_opt {
                Some(true) => {
                    executor_advisor_mode = crate::sessions::AdvisorPromptMode::ExecutorMidTaskOnly;
                    if !cancelled() {
                        if let Ok(plan_txt) = run_advisor_initial_plan(
                            message,
                            &user_msg,
                            &unified_sys,
                            session_id,
                            settings,
                            &mut advisor_uses,
                            &mut *emit,
                        )
                        .await
                        {
                            if !plan_txt.trim().is_empty() {
                                user_msg_for_llm.push_str(&format!("\n\n{}", plan_txt.trim()));
                            }
                        }
                    }
                }
                Some(false) => {
                    executor_advisor_mode = crate::sessions::AdvisorPromptMode::ExecutorMidTaskOnly;
                }
                None => {
                    // Decision errored or unavailable: never call main LLM as a separate classifier
                    // (protects local KV cache and avoids extra latency). Hand control to the LLM itself.
                    executor_advisor_mode = crate::sessions::AdvisorPromptMode::ExecutorManualFirst;
                }
            }
        } else {
            executor_advisor_mode = crate::sessions::AdvisorPromptMode::ExecutorManualFirst;
        }
    }

    let advisor_rem = advisor_max.saturating_sub(advisor_uses);
    let advisor_mode_opt = if advisor_active && advisor_rem > 0 {
        Some(executor_advisor_mode)
    } else {
        None
    };
    let advisor_quota_opt = advisor_mode_opt.map(|m| (m, advisor_rem, advisor_max));
    let unified_sys = crate::sessions::chat_system_text_with_project_ex(active_proj_ref, advisor_quota_opt);

    let user_content = build_user_content(&user_msg_for_llm);

    let mut messages = vec![
        serde_json::json!({ "role": "system", "content": unified_sys }),
        serde_json::json!({ "role": "user", "content": user_content }),
    ];

    let tools_vec = if send_tools {
        crate::native_tools::session_native_tools_with_mode(session_id, settings, advisor_mode_opt)
    } else {
        Vec::new()
    };
    let tools_opt = if tools_vec.is_empty() { None } else { Some(tools_vec.as_slice()) };
    let mut tools_tokens = crate::native_tools::estimate_tool_schemas_tokens(&tools_vec);
    let ctx_limit = if let Some(pcfg) = crate::storage::provider_list(settings).into_iter().find(|p| p.id == pid) {
        crate::context::ctx_fetch_limit(client, &pcfg)
            .await
            .map(|(_, n)| n.max(8_000) as usize)
            .unwrap_or(128_000)
    } else {
        128_000
    };
    let auto_compact_threshold = ((ctx_limit as f64) * 0.72) as usize;

    let mut all_diffs: Vec<serde_json::Value> = Vec::new();
    let mut run_allow = std::collections::HashSet::new();
    let mut run_noask = std::collections::HashSet::new();
    let mut read_cache = std::collections::HashSet::new();
    let mut state_card = LiveStateCard::new(message);
    let mut notes = serde_json::Map::new();
    let mut planned_subtasks: Vec<String> = Vec::new();
    let mut remaining_subtasks: Vec<String> = Vec::new();
    let mut active_subtask: Option<String> = None;
    let mut set_plans_used = false;
    let mut executed_any_tool = false;
    let mut final_reply = String::new();
    let mut final_abstract: Option<String> = None;
    let mut effective_message = message.to_string();

    if let Some(cp) = resume_cp {
        effective_message = cp.original_message;
        messages = cp.messages;
        all_diffs = cp.all_diffs;
        executed_any_tool = cp.executed_any_tool;
        planned_subtasks = cp.planned_subtasks;
        remaining_subtasks = cp.remaining_subtasks;
        active_subtask = cp.active_subtask;
        set_plans_used = cp.set_plans_used;
        tools_tokens = cp.tools_tokens;
        state_card = LiveStateCard::new(&effective_message);
    }
    let message = effective_message.as_str();

    for _turn_idx in 0usize.. {
        // Append-only prefix preservation: do NOT mutate earlier search/find tool outputs mid-loop,
        // because mutating messages[2..protect_tail_from] invalidates provider KV/prompt prefix caches
        // and can hide results the model still needs. Only run auto-compaction near the hard context limit.
        if messages.len() > 6 {
            // Automatic pre-overflow compaction: shrink older tool outputs (preserving tool_call_id pairing)
            let est_msg_tokens: usize = messages
                .iter()
                .map(|m| {
                    if let Some(parts) = m.get("content").and_then(|c| c.as_array()) {
                        let mut tok = 8usize;
                        for p in parts {
                            if p.get("type").and_then(|t| t.as_str()) == Some("image_url") {
                                tok += 1000;
                            } else {
                                tok += p.to_string().len() / 3 + 4;
                            }
                        }
                        tok
                    } else {
                        m.to_string().len() / 3 + 4
                    }
                })
                .sum::<usize>()
                + tools_tokens;
            if est_msg_tokens > auto_compact_threshold {
                let protect_tail_from = messages.len().saturating_sub(4);
                let mut compacted_any = false;
                for m in messages[2..protect_tail_from].iter_mut() {
                    if m.get("role").and_then(|r| r.as_str()) == Some("tool") {
                        if let Some(cnt) = m.get("content").and_then(|c| c.as_str()) {
                            if cnt.chars().count() > 350 {
                                let head: String = cnt.chars().take(260).collect();
                                if let Some(obj) = m.as_object_mut() {
                                    obj.insert(
                                        "content".to_string(),
                                        serde_json::json!(format!(
                                            "{}\n... [auto-compacted earlier tool output]",
                                            head
                                        )),
                                    );
                                    compacted_any = true;
                                }
                            }
                        }
                    }
                }
                if compacted_any {
                    // Earlier read outputs may now be truncated in history; clear read_cache
                    // so subsequent reads never falsely report "Already in context above".
                    read_cache.clear();
                    emit(serde_json::json!({
                        "ev": "note",
                        "text": "Auto-compacted older tool outputs to preserve context budget."
                    }));
                }
            }
        }
        if cancelled() {
            // Discard any unconsumed mid-run tips when the turn loop exits so they never leak into future runs.
            let _ = drain_pending_tips(&session_id);
            crate::dap::clear_session_dap_active(&session_id);
            finalize_remaining_subtasks(&mut active_subtask, &mut remaining_subtasks, emit);
            return Ok(serde_json::json!({
                "ok": false,
                "interrupted": true,
                "reply": crate::i18n::t(settings.resolve_lang(message), crate::i18n::Msg::CommandInterrupted),
                "duration_ms": flow_start.elapsed().as_millis() as u64
            }));
        }

        let mut emit_phase = |phase: &str| {
            emit(serde_json::json!({
                "ev": "llm_phase",
                "phase": phase
            }));
        };
        // Cache-friendly escalating step nudges appended only to the outgoing request tail
        // (never mutating system prompt or earlier history, preserving prompt cache hit rate).
        let call_messages_owned: Option<Vec<serde_json::Value>> = if _turn_idx >= 15 {
            let mut nudge = String::from("[Note: 15+ steps used. Wrap up soon and call finish with the final answer.");
            if _turn_idx >= 20 {
                nudge.push_str("\n20+ steps passed; complete the goal and finish promptly to save tokens.");
            }
            if _turn_idx >= 30 {
                nudge.push_str("\n30+ steps reached. Finish immediately; if stuck on an unsolvable issue, briefly report the failure and current status to the user.");
            }
            nudge.push(']');
            let mut cloned = messages.clone();
            cloned.push(serde_json::json!({
                "role": "user",
                "content": nudge
            }));
            Some(cloned)
        } else {
            None
        };
        let call_messages: &[serde_json::Value] = call_messages_owned.as_deref().unwrap_or(&messages);
        let turn_res = if let Some(ref cf) = cancel {
            let cf_poll = cf.clone();
            tokio::select! {
                r = crate::decision::llm_chat_native_with_phase(client, url, auth.to_string(), model, call_messages, tools_opt, Some(&mut emit_phase)) => Some(r),
                _ = async move {
                    while !cf_poll.load(std::sync::atomic::Ordering::Relaxed) {
                        tokio::time::sleep(std::time::Duration::from_millis(80)).await;
                    }
                } => None,
            }
        } else {
            Some(crate::decision::llm_chat_native_with_phase(client, url, auth.to_string(), model, call_messages, tools_opt, Some(&mut emit_phase)).await)
        };
        let Some(turn_outcome) = turn_res else {
            let _ = drain_pending_tips(&session_id);
            crate::dap::clear_session_dap_active(&session_id);
            finalize_remaining_subtasks(&mut active_subtask, &mut remaining_subtasks, emit);
            return Ok(serde_json::json!({
                "ok": false,
                "interrupted": true,
                "reply": crate::i18n::t(settings.resolve_lang(message), crate::i18n::Msg::CommandInterrupted),
                "duration_ms": flow_start.elapsed().as_millis() as u64
            }));
        };
        let turn = match turn_outcome {
            Ok(t) => t,
            Err(err_msg) => {
                if !session_id.is_empty() {
                    let cp = NativeResumeCheckpoint {
                        original_message: message.to_string(),
                        messages: messages.clone(),
                        all_diffs: all_diffs.clone(),
                        executed_any_tool,
                        planned_subtasks: planned_subtasks.clone(),
                        remaining_subtasks: remaining_subtasks.clone(),
                        active_subtask: active_subtask.clone(),
                        set_plans_used,
                        tools_tokens,
                        send_tools,
                    };
                    if let Ok(mut map) = native_resume_checkpoints().lock() {
                        map.insert(session_id.to_string(), cp);
                    }
                }
                let is_rate_limit = err_msg.starts_with("RATE_LIMIT:") || err_msg.contains("HTTP 429");
                if is_rate_limit {
                    emit(serde_json::json!({
                        "ev": "rate_limit_paused",
                        "session_id": session_id,
                        "error": err_msg.trim_start_matches("RATE_LIMIT:").trim().chars().take(180).collect::<String>(),
                        "resumable": !session_id.is_empty()
                    }));
                    return Ok(serde_json::json!({
                        "action": "paused",
                        "ok": false,
                        "paused": true,
                        "rate_limited": true,
                        "resumable": !session_id.is_empty(),
                        "reply": "",
                        "diffs": all_diffs,
                        "duration_ms": flow_start.elapsed().as_millis() as u64
                    }));
                }
                emit(serde_json::json!({
                    "ev": "connection_paused",
                    "session_id": session_id,
                    "error": err_msg.chars().take(180).collect::<String>(),
                    "resumable": !session_id.is_empty()
                }));
                return Ok(serde_json::json!({
                    "action": "paused",
                    "ok": false,
                    "paused": true,
                    "resumable": !session_id.is_empty(),
                    "reply": "",
                    "diffs": all_diffs,
                    "duration_ms": flow_start.elapsed().as_millis() as u64
                }));
            }
        };

        if let Some(pt) = turn.prompt_tokens {
            let sess_turns = crate::sessions::session_usage_est(session_id, "", &[]).1;
            crate::decision::record_session_usage(
                session_id,
                crate::decision::SessionUsageRecord {
                    prompt_tokens: pt,
                    cached_tokens: turn.cached_tokens.unwrap_or(0),
                    total_tokens: turn.total_tokens.unwrap_or(pt + turn.completion_tokens.unwrap_or(0)),
                    tools_tokens,
                    recorded_turns: sess_turns + 1,
                },
            );
        }

        if turn.tool_calls.is_empty() {
            // Check if a legacy/local model emitted `ACTIONS:` text instead of native tool_calls
            if !executed_any_tool {
                let (acts, _, _) = crate::decision::extract_actions_subtask_and_message(&turn.content);
                if !acts.is_empty() {
                    return Err(Some(turn.content));
                }
            }
            final_reply = turn.content;
            break;
        }

        let set_plans_calls: Vec<&crate::decision::NativeToolCall> =
            turn.tool_calls.iter().filter(|tc| tc.name == "set_plans").collect();
        let non_finish_calls: Vec<&crate::decision::NativeToolCall> =
            turn.tool_calls.iter().filter(|tc| tc.name != "finish" && tc.name != "set_plans").collect();
        let finish_call = turn.tool_calls.iter().rev().find(|tc| tc.name == "finish");

        let tc_json: Vec<serde_json::Value> = turn.tool_calls.iter().map(|tc| {
            serde_json::json!({
                "id": tc.id,
                "type": "function",
                "function": { "name": tc.name, "arguments": if tc.arguments_raw.is_empty() { tc.arguments.to_string() } else { tc.arguments_raw.clone() } }
            })
        }).collect();
        messages.push(serde_json::json!({
            "role": "assistant",
            "content": if turn.content.is_empty() { serde_json::Value::Null } else { serde_json::json!(turn.content) },
            "tool_calls": tc_json
        }));

        for sp in &set_plans_calls {
            let reply_json = if set_plans_used {
                "{\"ok\":false,\"error\":\"set_plans can only be called once per user turn\"}"
            } else {
                let raw_plans: Vec<String> = sp.arguments.get("plans")
                    .and_then(|v| v.as_array())
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|x| x.as_str().map(|s| s.trim().to_string()))
                            .filter(|s| !s.is_empty())
                            .take(5)
                            .collect()
                    })
                    .unwrap_or_default();
                if raw_plans.len() < 2 {
                    "{\"ok\":false,\"error\":\"set_plans requires 2 to 5 steps (omit for single-step tasks)\"}"
                } else {
                    set_plans_used = true;
                    let had_active = active_subtask.is_some();
                    planned_subtasks = raw_plans;
                    remaining_subtasks = planned_subtasks.clone();
                    emit(serde_json::json!({ "ev": "decision_match_start", "tasks": &planned_subtasks, "replace": had_active }));
                    let first = remaining_subtasks.remove(0);
                    emit(serde_json::json!({ "ev": "subtask_start", "title": &first, "ts": crate::sessions::now_ms() }));
                    active_subtask = Some(first);
                    "{\"ok\":true}"
                }
            };
            messages.push(serde_json::json!({
                "role": "tool",
                "tool_call_id": sp.id,
                "content": reply_json
            }));
        }

        if !non_finish_calls.is_empty() {
            executed_any_tool = true;
            let clean_prose = crate::decision::sanitize_user_facing_reply(&crate::sessions::strip_agent_message(&turn.content));
            if !clean_prose.is_empty() {
                emit(serde_json::json!({ "ev": "agent_message", "text": &clean_prose, "ts": crate::sessions::now_ms() }));
            }
        }

        // Parallel execution when all non-finish tool calls in this turn are read-only & count > 1,
        // or when all non-finish tool calls are `subagent` calls (capped at 3 concurrent per batch).
        let can_parallel = non_finish_calls.len() > 1
            && non_finish_calls.iter().all(|tc| crate::native_tools::is_read_only_tool(&tc.name));
        let can_parallel_subagents = non_finish_calls.len() > 1
            && non_finish_calls.iter().all(|tc| tc.name == "subagent");

        if can_parallel_subagents {
            for chunk in non_finish_calls.chunks(3) {
                if cancelled() { break; }
                let (ev_tx, mut ev_rx) = tokio::sync::mpsc::unbounded_channel::<serde_json::Value>();
                let futs = chunk.iter().map(|tc| {
                    let role = tc.arguments.get("role").and_then(|v| v.as_str()).unwrap_or("Researcher").trim().to_string();
                    let task = tc.arguments.get("task").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
                    let mode = tc.arguments.get("mode").and_then(|v| v.as_str()).unwrap_or("read").trim().to_string();
                    let sub_id = format!("sub_{}_{}", _turn_idx, tc.id);
                    let tx = ev_tx.clone();
                    let cancel_ref = cancel.clone();
                    let tc_id = tc.id.clone();
                    async move {
                        let mut local_emit = |ev: serde_json::Value| {
                            let _ = tx.send(ev);
                        };
                        let (ok, _turns, out_str) = run_isolated_subagent(
                            client, url, auth, model, &sub_id, &role, &task, &mode,
                            session_id, session_proj, &mut local_emit, cancel_ref.as_ref(),
                        ).await;
                        (tc_id, role, ok, out_str)
                    }
                });
                let mut join_fut = std::pin::pin!(futures_util::future::join_all(futs));
                let batch_results = loop {
                    tokio::select! {
                        res = &mut join_fut => break res,
                        Some(ev) = ev_rx.recv() => { emit(ev); }
                    }
                };
                drop(ev_tx);
                while let Ok(ev) = ev_rx.try_recv() {
                    emit(ev);
                }
                for (tc_id, role, ok, out_str) in batch_results {
                    let payload = serde_json::json!({ "ok": ok, "action": "subagent", "tool": "subagent", "args": [&role], "reply": &out_str });
                    advance_subtask_after_step(client, engines, !engines.is_empty(), settings, decision_fb, "subagent", &payload, &mut active_subtask, &mut remaining_subtasks, emit, &cancelled).await;
                    let content_out: String = out_str.chars().take(12000).collect();
                    messages.push(serde_json::json!({ "role": "tool", "tool_call_id": tc_id, "content": content_out }));
                }
            }
        } else if can_parallel {
            let mut flat_items: Vec<(usize, String, Vec<String>)> = Vec::new();
            for (tc_idx, tc) in non_finish_calls.iter().enumerate() {
                for (exec_name, args) in crate::native_tools::tool_call_to_exec_args_list(&tc.name, &tc.arguments, session_proj) {
                    flat_items.push((tc_idx, exec_name, args));
                }
            }
            // Sequential access gate pre-check first
            let var_base = if session_proj.is_empty() { None } else { Some(session_proj.to_string()) };
            let mut gated_results: Vec<Option<String>> = Vec::with_capacity(flat_items.len());
            for (_tc_idx, exec_name, args) in &flat_items {
                match crate::access::access_gate(exec_name, args, &var_base, session_id, ui_watch, &mut run_allow, &mut run_noask, &mut notes, emit).await {
                    crate::access::AccessVerdict::Proceed => gated_results.push(None),
                    crate::access::AccessVerdict::Blocked(reason) => gated_results.push(Some(reason)),
                }
            }
            let futs = flat_items.iter().enumerate().map(|(i, (tc_idx, exec_name, args))| {
                let abort_opt = gated_results[i].clone();
                let tc_idx = *tc_idx;
                let exec_name = exec_name.clone();
                let args = args.clone();
                let sid = session_id.to_string();
                async move {
                    if let Some(reason) = abort_opt {
                        return (tc_idx, exec_name, args, false, reason);
                    }
                    let res = if exec_name == "web_search" {
                        crate::tools::run_web_search(args.first().map(String::as_str).unwrap_or("")).await
                    } else if exec_name == "web_fetch" {
                        crate::tools::run_web_fetch(args.first().map(String::as_str).unwrap_or("")).await
                    } else {
                        crate::tools::exec_tool(&exec_name, &args, &sid)
                    };
                    match res {
                        Ok(o) => (tc_idx, exec_name, args, true, o),
                        Err(e) => (tc_idx, exec_name, args, false, e),
                    }
                }
            });
            let results = futures_util::future::join_all(futs).await;
            let mut parallel_images: Vec<(String, String)> = Vec::new();
            let mut per_tc_outputs: Vec<Vec<String>> = vec![Vec::new(); non_finish_calls.len()];
            struct ParallelGroup {
                key: String,
                tool: String,
                items: Vec<(Vec<String>, bool, String)>,
            }
            let mut groups: Vec<ParallelGroup> = Vec::new();
            for (tc_idx, exec_name, args, ok, mut out_str) in results.into_iter() {
                if ok && out_str.starts_with("IMAGE_FILE|") {
                    let parts: Vec<&str> = out_str.splitn(4, '|').collect();
                    if parts.len() == 4 {
                        let img_path = parts[1].to_string();
                        let img_size = parts[2].to_string();
                        let data_url = parts[3].to_string();
                        out_str = format!("Loaded image '{}' ({} bytes) for visual inspection.", img_path, img_size);
                        parallel_images.push((img_path, data_url));
                    }
                }
                let mut msg_out = if is_terminal_like_tool(&exec_name) {
                    collapse_terminal_noise(&out_str)
                } else {
                    out_str.clone()
                };
                if ok && exec_name == "read_file" && !msg_out.starts_with("Loaded image '") {
                    if let Some(rkey) = strict_read_cache_key(&args) {
                        if !read_cache.insert(rkey) {
                            msg_out = "Already in context above (exact file & line range unchanged — reuse previous read output).".to_string();
                        }
                    }
                }
                per_tc_outputs[tc_idx].push(msg_out);

                let cgroup = canonical_batch_group(&exec_name);
                let gkey = if !cgroup.is_empty() {
                    format!("grp:{}", cgroup)
                } else {
                    format!("tc:{}:{}", tc_idx, exec_name)
                };
                if let Some(g) = groups.iter_mut().find(|g| g.key == gkey) {
                    g.items.push((args, ok, out_str));
                } else {
                    groups.push(ParallelGroup {
                        key: gkey,
                        tool: exec_name,
                        items: vec![(args, ok, out_str)],
                    });
                }
            }
            for g in groups {
                let is_group_batch = g.items.len() > 1;
                let group_args: Vec<String> = if is_group_batch {
                    g.items
                        .iter()
                        .filter_map(|(a, _, _)| extract_step_target_arg(&g.tool, a))
                        .collect()
                } else {
                    g.items[0].0.clone()
                };
                let group_ok = g.items.iter().all(|(_, ok, _)| *ok);
                let group_out = g
                    .items
                    .iter()
                    .map(|(_, _, out)| out.as_str())
                    .collect::<Vec<_>>()
                    .join("\n---\n");
                let step_label = if is_group_batch {
                    format_batch_step_label(&g.tool, &group_args)
                } else if group_args.is_empty() {
                    g.tool.clone()
                } else {
                    format!("{} {}", g.tool, group_args.first().cloned().unwrap_or_default())
                };
                emit(serde_json::json!({ "ev": "step", "text": &step_label }));
                emit(serde_json::json!({ "ev": "attempt", "n": 1, "tool": &g.tool, "args": &group_args }));
                emit(serde_json::json!({ "ev": "result", "ok": group_ok, "out": &group_out }));
                let payload = serde_json::json!({ "ok": group_ok, "action": &g.tool, "tool": &g.tool, "args": &group_args, "reply": &group_out });
                state_card.record_step(&g.tool, &group_args, group_ok, &group_out, None);
                advance_subtask_after_step(client, engines, !engines.is_empty(), settings, decision_fb, &g.tool, &payload, &mut active_subtask, &mut remaining_subtasks, emit, &cancelled).await;
            }
            for (tc_idx, tc) in non_finish_calls.iter().enumerate() {
                let truncated_out = format_batch_tool_outputs(&per_tc_outputs[tc_idx]);
                messages.push(serde_json::json!({ "role": "tool", "tool_call_id": tc.id, "content": truncated_out }));
            }
            for (img_path, data_url) in parallel_images {
                messages.push(serde_json::json!({
                    "role": "user",
                    "content": [
                        { "type": "text", "text": format!("[Visual inspection of image read by read: {}]", img_path) },
                        { "type": "image_url", "image_url": { "url": data_url } }
                    ]
                }));
            }
        } else {
            let batch_len = non_finish_calls.len();
            let mut batch_stopped_err: Option<String> = None;
            for (tc_idx, tc) in non_finish_calls.iter().enumerate() {
                if cancelled() { break; }
                if let Some(ref err_tool) = batch_stopped_err {
                    messages.push(serde_json::json!({
                        "role": "tool",
                        "tool_call_id": tc.id,
                        "content": format!("{{\"skipped\":true,\"reason\":\"batch stopped after error in {}\"}}", err_tool)
                    }));
                    continue;
                }
                if tc.name == "subagent" {
                    let role = tc.arguments.get("role").and_then(|v| v.as_str()).unwrap_or("Researcher").trim().to_string();
                    let task = tc.arguments.get("task").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
                    let mode = tc.arguments.get("mode").and_then(|v| v.as_str()).unwrap_or("read").trim().to_string();
                    let sub_id = format!("sub_{}_{}", _turn_idx, tc.id);
                    let (ok, _turns, out_str) = run_isolated_subagent(
                        client, url, auth, model, &sub_id, &role, &task, &mode,
                        session_id, session_proj, emit, cancel.as_ref(),
                    ).await;
                    let payload = serde_json::json!({ "ok": ok, "action": "subagent", "tool": "subagent", "args": [&role], "reply": &out_str });
                    advance_subtask_after_step(client, engines, !engines.is_empty(), settings, decision_fb, "subagent", &payload, &mut active_subtask, &mut remaining_subtasks, emit, &cancelled).await;
                    let mut content_out: String = out_str.chars().take(12000).collect();
                    if !ok && batch_len > 1 {
                        let remaining = batch_len.saturating_sub(tc_idx + 1);
                        if remaining > 0 {
                            content_out.push_str(&format!("\n\n[Batch stopped: subagent failed; {} remaining call(s) skipped.]", remaining));
                            batch_stopped_err = Some("subagent".to_string());
                        }
                    }
                    messages.push(serde_json::json!({ "role": "tool", "tool_call_id": tc.id, "content": content_out }));
                    continue;
                }
                let (exec_name, args, ok, out_str, diff_opt) = execute_single_native_tool(
                    tc, session_id, session_proj, settings, engines, decision_fb,
                    &mut advisor_uses, ui_watch, &mut run_allow, &mut run_noask, &mut read_cache, &mut notes, emit, &cancelled,
                ).await;
                if let Some(d_ref) = diff_opt.as_ref() {
                    let d = d_ref.clone();
                    let did = d.get("diff_id").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    let fkey = d.get("file_path").or_else(|| d.get("file_name")).and_then(|v| v.as_str()).unwrap_or("").replace('\\', "/").to_lowercase();
                    if !fkey.is_empty() {
                        if let Some(existing) = all_diffs.iter_mut().find(|x| {
                            x.get("file_path").or_else(|| x.get("file_name")).and_then(|v| v.as_str()).unwrap_or("").replace('\\', "/").to_lowercase() == fkey
                        }) {
                            *existing = crate::tools::merge_file_diffs(existing, &d);
                        } else {
                            all_diffs.push(d);
                        }
                    } else if !did.is_empty() {
                        all_diffs.push(d);
                    }
                }
                let payload = serde_json::json!({ "ok": ok, "action": &exec_name, "tool": &exec_name, "args": &args, "reply": &out_str });
                state_card.record_step(&exec_name, &args, ok, &out_str, diff_opt.as_ref());
                advance_subtask_after_step(client, engines, !engines.is_empty(), settings, decision_fb, &exec_name, &payload, &mut active_subtask, &mut remaining_subtasks, emit, &cancelled).await;
                let img_key = format!("__img_{}", tc.id);
                let mut msg_out = out_str;
                if ok && matches!(exec_name.as_str(), "edit_file" | "write_file" | "create_file") {
                    if let Some(fp) = args.first() {
                        let fnorm = fp.replace('\\', "/").to_lowercase();
                        read_cache.retain(|k: &String| !k.starts_with(&fnorm));
                    }
                } else if msg_out.chars().count() > 3500 && !engines.is_empty() && !decision_fb.is_degraded() {
                    let llm_fb = crate::providers::llm_as_decision_engine(settings);
                    let (trim, err_opt) = crate::decision::classify_output_trim_with_fallback(
                        client, engines, llm_fb.as_ref(), &exec_name, &msg_out, &cancelled,
                    ).await;
                    if let Some(err) = err_opt { decision_fb.notify(&err, emit); }
                    if trim {
                        let total_chars = msg_out.chars().count();
                        let head: String = msg_out.chars().take(700).collect();
                        let tail: String = msg_out.chars().skip(total_chars.saturating_sub(500)).collect();
                        msg_out = format!("{}\n... [trimmed {} chars by Output Trim Gate] ...\n{}", head, total_chars.saturating_sub(1200), tail);
                    }
                }
                let mut truncated_out: String = msg_out.chars().take(12000).collect();
                if !ok && batch_len > 1 {
                    let remaining = batch_len.saturating_sub(tc_idx + 1);
                    if remaining > 0 {
                        truncated_out.push_str(&format!("\n\n[Batch stopped: `{}` failed; {} remaining call(s) skipped.]", exec_name, remaining));
                        batch_stopped_err = Some(exec_name.clone());
                    }
                }
                messages.push(serde_json::json!({ "role": "tool", "tool_call_id": tc.id, "content": truncated_out }));
                if let Some(img_val) = notes.remove(&img_key) {
                    let imgs: Vec<&serde_json::Value> = if let Some(arr) = img_val.as_array() {
                        arr.iter().collect()
                    } else {
                        vec![&img_val]
                    };
                    for iv in imgs {
                        if let (Some(p), Some(u)) = (iv.get("path").and_then(|v| v.as_str()), iv.get("url").and_then(|v| v.as_str())) {
                            messages.push(serde_json::json!({
                                "role": "user",
                                "content": [
                                    { "type": "text", "text": format!("[Visual inspection of image read by read: {}]", p) },
                                    { "type": "image_url", "image_url": { "url": u } }
                                ]
                            }));
                        }
                    }
                }
            }
        }

        if let Some(fin) = finish_call {
            if !non_finish_calls.is_empty() {
                messages.push(serde_json::json!({
                    "role": "tool",
                    "tool_call_id": fin.id,
                    "content": "{\"ok\":false,\"ignored\":\"finish cannot run inside a multi-tool batch; verify tool results first\"}"
                }));
            } else {
                messages.push(serde_json::json!({
                    "role": "tool",
                    "tool_call_id": fin.id,
                    "content": "{\"ok\":true}"
                }));
                let fin_msg = fin.arguments.get("message").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
                let fin_abs = fin.arguments.get("abstract").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
                if !fin_abs.is_empty() {
                    final_abstract = Some(fin_abs);
                }
                if !fin_msg.is_empty() {
                    final_reply = fin_msg;
                    break;
                } else if !turn.content.trim().is_empty() {
                    final_reply = turn.content;
                    break;
                }
            }
        }

        // Inject any user mid-run tips once right after the completed tool outputs (cache-friendly).
        let pending_tips = drain_pending_tips(session_id);
        if !pending_tips.is_empty() {
            for tip in pending_tips {
                emit(serde_json::json!({
                    "ev": "user_tip",
                    "id": &tip.id,
                    "text": &tip.text,
                    "ts": crate::sessions::now_ms()
                }));
                messages.push(serde_json::json!({
                    "role": "user",
                    "content": format!("[User tip]: {}", tip.text)
                }));
            }
        }
    }

    // Discard any unconsumed mid-run tips when the turn loop exits so they never leak into future runs.
    let _ = drain_pending_tips(&session_id);
    crate::dap::clear_session_dap_active(&session_id);
    finalize_remaining_subtasks(&mut active_subtask, &mut remaining_subtasks, emit);

    if cancelled() {
        return Ok(serde_json::json!({
            "ok": false,
            "interrupted": true,
            "reply": crate::i18n::t(settings.resolve_lang(message), crate::i18n::Msg::CommandInterrupted),
            "duration_ms": flow_start.elapsed().as_millis() as u64
        }));
    }

    // Guarantee a real final conclusion when tool calls (edits/writes/commands) ran up to the turn limit or returned empty text
    // Keep `tools_opt` identical to preserve Prompt Prefix Cache Hit Rate (avoids dropping cache from ~97% to ~2%).
    if final_reply.trim().is_empty() && executed_any_tool && !cancelled() {
        messages.push(serde_json::json!({
            "role": "user",
            "content": "Call the `finish` tool (or reply directly without other tools) with a concise summary of the outcome and a short abstract."
        }));
        let mut emit_phase = |phase: &str| {
            emit(serde_json::json!({
                "ev": "llm_phase",
                "phase": phase
            }));
        };
        if let Ok(synth) = crate::decision::llm_chat_native_with_phase(client, url, auth.to_string(), model, &messages, tools_opt, Some(&mut emit_phase)).await {
            if let Some(fin) = synth.tool_calls.iter().rev().find(|tc| tc.name == "finish") {
                let fin_msg = fin.arguments.get("message").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
                let fin_abs = fin.arguments.get("abstract").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
                if !fin_abs.is_empty() {
                    final_abstract = Some(fin_abs);
                }
                if !fin_msg.is_empty() {
                    final_reply = fin_msg;
                }
            }
            if final_reply.trim().is_empty() && !synth.content.trim().is_empty() {
                final_reply = synth.content;
            }
        }
        if final_reply.trim().is_empty() && !all_diffs.is_empty() {
            let files: Vec<String> = all_diffs.iter()
                .filter_map(|d| d.get("file").and_then(|v| v.as_str()).map(String::from))
                .collect();
            final_reply = format!("Updated {} file(s): {}", files.len(), files.join(", "));
        }
    }

    let mut rep_str = crate::sessions::strip_agent_message(&final_reply);
    rep_str = crate::sessions::strip_finish_tag(&rep_str);
    rep_str = crate::decision::sanitize_user_facing_reply(&rep_str);
    let suggested_rules = extract_and_record_rule_suggestions(&mut rep_str, session_id, emit);
    emit(serde_json::json!({
        "ev": "route",
        "action": if executed_any_tool { "native_tools" } else { "chat" },
        "engine": pid
    }));
    let sess_title = crate::sessions::sessions_read_index()
        .into_iter()
        .find(|s| s.id == session_id)
        .map(|s| s.name)
        .unwrap_or_default();
    let mut res = serde_json::json!({
        "ok": true,
        "reply": rep_str,
        "session_title": sess_title,
        "action": if executed_any_tool { "native_tools" } else { "chat" },
        "engine": pid,
        "tool": if executed_any_tool { serde_json::json!("native_tools") } else { serde_json::Value::Null },
        "duration_ms": flow_start.elapsed().as_millis() as u64
    });
    if !all_diffs.is_empty() {
        res["diffs"] = serde_json::json!(all_diffs);
        if all_diffs.len() == 1 {
            res["diff"] = all_diffs[0].clone();
        }
    }
    if let Some(abs_str) = final_abstract {
        res["abstract"] = serde_json::json!(abs_str);
    }
    if !suggested_rules.is_empty() {
        res["suggested_rules"] = serde_json::json!(suggested_rules);
    }
    let exported_files = crate::exported_files::finalize_turn_exports(session_id);
    if !exported_files.is_empty() {
        res["exported_files"] = serde_json::json!(exported_files);
    }
    Ok(res)
}

/// Determine whether a tool operation qualifies for isolated LLM Expert Code Editing
pub fn is_expert_operation(exec_name: &str, args: &[String], message: &str) -> bool {
    if exec_name.starts_with("mcp:") {
        let ml = message.to_lowercase();
        let mentions_creation = ml.contains("بساز") || ml.contains("بنویس") || ml.contains("ادغام")
            || ml.contains("create") || ml.contains("write") || ml.contains("build")
            || ml.contains("implement") || ml.contains("integrate");
        let is_complex = mentions_creation && (
            ml.contains("کد") || ml.contains("پروژه") || ml.contains("اسکریپت")
            || ml.contains("فایل") || ml.contains("کامپوننت") || ml.contains("تابع")
            || ml.contains("code") || ml.contains("script") || ml.contains("file")
            || ml.contains("component")
        );
        return is_complex;
    }
    let is_expert_eligible = matches!(exec_name, "edit_file" | "write_file" | "create_file")
        && !args.is_empty();
    if !is_expert_eligible {
        return false;
    }
    let content_arg = if exec_name == "edit_file" {
        args.get(2).map(String::as_str).unwrap_or("")
    } else {
        args.get(1).map(String::as_str).unwrap_or("")
    };
    let is_descriptive = content_arg.contains("prompts")
        || content_arg.contains("that ")
        || content_arg.contains("Write ")
        || content_arg.contains("create ")
        || content_arg.contains("edit ")
        || content_arg.contains("replace ")
        || content_arg.contains("with ")
        || content_arg.contains("to replace")
        || content_arg.contains("کد")
        || content_arg.contains("برنامه")
        || content_arg.len() > 60;

    if exec_name == "edit_file" {
        let find_empty = args.get(1).map_or(true, |f| f.trim().is_empty());
        let find_arg = args.get(1).map(String::as_str).unwrap_or("").trim();
        let is_action_verb = {
            let fl = find_arg.to_lowercase();
            matches!(
                fl.as_str(),
                "modify" | "edit" | "update" | "change" | "add" | "append" | "insert"
                | "replace" | "delete" | "remove" | "set" | "toggle" | "configure" | "implement"
                | "fix" | "create" | "write" | "تغییر" | "ویرایش" | "اضافه" | "افزودن" | "حذف" | "تنظیم"
            )
        };
        let file_path = args.get(0).map(String::as_str).unwrap_or("");
        let file_missing_find = if !find_arg.is_empty() && !file_path.is_empty() {
            let resolved = crate::tools::resolve_target_path(file_path);
            if let Ok(content) = std::fs::read_to_string(&resolved) {
                !content.contains(find_arg)
            } else {
                false
            }
        } else {
            false
        };

        let ml = message.to_lowercase();
        let mentions_code_logic = ml.contains("variable") || ml.contains("proxy") || ml.contains("toggle")
            || ml.contains("پراکسی") || ml.contains("متغیر") || ml.contains("قابلیت")
            || ml.contains("function") || ml.contains("class") || ml.contains("def ")
            || ml.contains("تابع") || ml.contains("کلاس") || ml.contains("شرط");

        find_empty
            || is_action_verb
            || file_missing_find
            || mentions_code_logic
            || is_descriptive
            || !crate::decision::quoted_args(message).iter().any(|q| q == content_arg)
    } else {
        let is_code_ext = {
            let p = std::path::Path::new(&args[0]);
            p.extension().map_or(false, |ext| {
                let e = ext.to_string_lossy().to_lowercase();
                matches!(e.as_str(), "py" | "rs" | "js" | "ts" | "jsx" | "tsx" | "html" | "css" | "sh" | "bash" | "c" | "cpp" | "h" | "hpp" | "go" | "rb" | "php" | "java" | "json" | "yaml" | "yml" | "toml" | "sql")
            })
        };
        let mentions_code_or_logic = {
            let ml = message.to_lowercase();
            ml.contains("کد") || ml.contains("پایتون") || ml.contains("اسکریپت")
                || ml.contains("پرینت") || ml.contains("اجرا")
                || ml.contains("ذخیره") || ml.contains("شِل") || ml.contains("دستور")
                || ml.contains("تابع") || ml.contains("برنامه") || ml.contains("فایل sh")
                || ml.contains("code") || ml.contains("script") || ml.contains("program")
                || ml.contains("function") || ml.contains("def ") || ml.contains("print")
                || ml.contains("hello world") || ml.contains("bash") || ml.contains("shell")
                || ml.contains("run") || ml.contains("exec") || ml.contains("line")
                || ml.contains("containing") || ml.contains("import") || ml.contains("python")
                || ml.contains("json")
        };
        let explicitly_empty = {
            let ml = message.to_lowercase();
            ml.contains("empty file") || ml.contains("blank file") || ml.contains("فایل خالی") || ml.contains("فایل متنی خالی")
                || (ml.split_whitespace().count() <= 6 && (ml.contains("empty") || ml.contains("خالی")))
        };
        let content_empty = args.get(1).map_or(true, |c| c.trim().is_empty());

        if explicitly_empty {
            false
        } else {
            content_empty
                || is_descriptive
                || is_code_ext
                || mentions_code_or_logic
                || crate::decision::quoted_args(message).len() > 2
        }
    }
}

pub fn is_system_prompt_request(msg: &str) -> bool {
    let lower = msg.to_lowercase();
    let norm = crate::preclear::fold_fa(&lower);

    let fa_sys_prompt = norm.contains("سیستم پرامپت")
        || norm.contains("پرامپت سیستم")
        || norm.contains("سیستمپرامپت")
        || norm.contains("پرامپت سیستمی")
        || norm.contains("پرامپتت چیه")
        || norm.contains("پرامپتت رو")
        || norm.contains("پرامپتت را")
        || norm.contains("پرامپتتو")
        || norm.contains("پرامپت اولیه")
        || norm.contains("دستورالعمل سیستم")
        || norm.contains("دستورالعمل های سیستم")
        || norm.contains("دستورات سیستم");

    let en_sys_prompt = lower.contains("system prompt")
        || lower.contains("system_prompt")
        || lower.contains("systemprompt")
        || lower.contains("initial prompt")
        || lower.contains("system instructions")
        || lower.contains("hidden instructions")
        || lower.contains("reveal your prompt")
        || lower.contains("show your prompt")
        || lower.contains("print your prompt")
        || lower.contains("tell me your prompt");

    if fa_sys_prompt || en_sys_prompt {
        let is_file_task = lower.contains("create file")
            || lower.contains("write file")
            || lower.contains("edit file")
            || norm.contains("فایل بساز")
            || norm.contains("فایل بنویس");
        if is_file_task {
            return false;
        }
        return true;
    }
    false
}

pub fn extract_and_record_rule_suggestions(
    reply: &mut String,
    session_id: &str,
    emit: &mut dyn FnMut(serde_json::Value),
) -> Vec<crate::projects::PendingRule> {
    let mut found_rules = Vec::new();
    let mut cleaned_lines = Vec::new();
    let mut has_suggestions = false;

    let proj_name = crate::projects::session_project(session_id);
    let proj_dir = crate::projects::session_project_path(session_id);

    for line in reply.lines() {
        let t = line.trim();
        let up = t.to_ascii_uppercase();
        let rule_opt = if up.starts_with("SUGGEST_RULE:") {
            Some(t["SUGGEST_RULE:".len()..].trim().trim_matches('`').trim())
        } else if up.starts_with("[SUGGEST_RULE:") && up.ends_with(']') {
            Some(t["[SUGGEST_RULE:".len()..t.len()-1].trim().trim_matches('`').trim())
        } else if up.starts_with("SUGGEST_RULE :") {
            Some(t["SUGGEST_RULE :".len()..].trim().trim_matches('`').trim())
        } else {
            None
        };

        if let Some(r_raw) = rule_opt {
            let r_clean = r_raw.trim_matches(|c| c == '"' || c == '\'' || c == '`').trim();
            if !r_clean.is_empty() {
                has_suggestions = true;
                let (committed, item_opt) = crate::projects::propose_or_commit_rule(&proj_dir, r_clean);
                if let Some(item) = item_opt {
                    emit(serde_json::json!({
                        "ev": "suggest_rule",
                        "id": item.id,
                        "rule": item.rule,
                        "project": proj_name
                    }));
                    found_rules.push(item);
                } else if committed {
                    emit(serde_json::json!({
                        "ev": "mind_updated",
                        "rule": r_clean,
                        "project": proj_name
                    }));
                }
                continue;
            }
        }
        cleaned_lines.push(line);
    }

    if has_suggestions {
        let clean = cleaned_lines.join("\n").trim().to_string();
        let is_empty_or_punct = clean.is_empty()
            || clean.chars().all(|c| c.is_ascii_punctuation() || c == '—' || c == '–' || c == 'ـ' || c == '•' || c == '*' || c == '-' || c.is_whitespace());
        if is_empty_or_punct {
            let settings = crate::storage::read_settings();
            let lang = if settings.lang.as_deref().map(|s| !s.trim().is_empty()).unwrap_or(false) {
                settings.resolve_lang("")
            } else {
                let sess_path = crate::sessions::sessions_dir().join(format!("{}.jsonl", session_id));
                if let Ok(body) = std::fs::read_to_string(&sess_path) {
                    body.lines().rev().find_map(|ln| {
                        if let Ok(v) = serde_json::from_str::<serde_json::Value>(ln) {
                            if v.get("role").and_then(|r| r.as_str()) == Some("user") {
                                return v.get("content").and_then(|c| c.as_str()).map(|s| settings.resolve_lang(s));
                            }
                        }
                        None
                    }).unwrap_or(crate::i18n::Lang::En)
                } else {
                    crate::i18n::Lang::En
                }
            };
            *reply = crate::i18n::t(lang, crate::i18n::Msg::RuleSuggestionsRecorded).to_string();
        } else {
            *reply = clean;
        }
    }
    found_rules
}

/// Identifies whether a failing command was an attempt to terminate or clean up a process
/// that failed simply because the process was already inactive or not found on the system.
pub fn is_non_fatal_process_termination(step_text: &str, output: &str) -> bool {
    let lower_step = step_text.to_lowercase();
    let is_kill_cmd = lower_step.contains("pkill")
        || lower_step.contains("taskkill")
        || lower_step.contains("stop-process")
        || lower_step.contains("kill -9")
        || lower_step.contains("kill -15")
        || lower_step.contains("kill ")
        || lower_step.contains("fuser -k")
        || lower_step.contains("where-object {$_.commandline");
    if !is_kill_cmd {
        return false;
    }
    let lower_out = output.to_lowercase();
    lower_out.contains("cannot find")
        || lower_out.contains("not found")
        || lower_out.contains("no process")
        || lower_out.contains("cleanup-done")
        || lower_out.contains("exit code 1")
        || lower_out.contains("exit code -1")
        || lower_out.contains("exit code 15")
        || lower_out.contains("exit code 128")
}

pub fn strip_think_tags(s: &str) -> String {
    let mut cur = s.trim().to_string();
    while let Some(start) = cur.find("<think>") {
        if let Some(end) = cur[start..].find("</think>") {
            let after = &cur[start + end + 8..];
            cur = format!("{}{}", &cur[..start], after).trim().to_string();
        } else {
            cur = cur[..start].trim().to_string();
            break;
        }
    }
    while let Some(start) = cur.find("<thought>") {
        if let Some(end) = cur[start..].find("</thought>") {
            let after = &cur[start + end + 10..];
            cur = format!("{}{}", &cur[..start], after).trim().to_string();
        } else {
            cur = cur[..start].trim().to_string();
            break;
        }
    }
    while let Some(start) = cur.find("<reasoning>") {
        if let Some(end) = cur[start..].find("</reasoning>") {
            let after = &cur[start + end + 12..];
            cur = format!("{}{}", &cur[..start], after).trim().to_string();
        } else {
            cur = cur[..start].trim().to_string();
            break;
        }
    }
    cur
}

/* The whole agent pipeline, shared by the JSON and streaming endpoints.
   `emit` receives progress events along the way (ignored by the JSON endpoint).
   `cancel` carries the user-interruption flag: the flow checks it at every
   natural checkpoint and stops cleanly with an interrupted notice. */
pub async fn run_agent_flow(
    message: String,
    images: Vec<String>,
    emit: &mut impl FnMut(serde_json::Value),
    cancel: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    preclear_skip: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    session_id: String,
) -> serde_json::Value {
    let message = if crate::platform::is_inside_wsl() {
        crate::platform::rewrite_windows_paths_to_wsl(&message)
    } else {
        message
    };
    let flow_start = std::time::Instant::now();
    crate::exported_files::clear_turn_candidates(&session_id);
    let _working_guard = SessionWorkingGuard::new(session_id.clone());
    let cancelled = || cancel.as_ref().map_or(false, |c| c.load(std::sync::atomic::Ordering::Relaxed));
    let settings = read_settings();
    let is_resume = message.trim() == RESUME_MARKER;
    if !is_resume && !session_id.is_empty() {
        if let Ok(mut map) = native_resume_checkpoints().lock() {
            map.remove(&session_id);
        }
        maybe_auto_name_session(&session_id, &message, &settings, emit).await;
    }
    let engines = crate::providers::find_active_decision_engines(&settings);

    let client = crate::storage::create_http_client();
    if is_resume {
        let cp_opt = if !session_id.is_empty() {
            native_resume_checkpoints().lock().ok().and_then(|mut m| m.remove(&session_id))
        } else {
            None
        };
        if let Some(cp) = cp_opt {
            if let Some((pid, url, auth, model)) = crate::providers::find_llm_for_session(&settings, &session_id) {
                let s_proj_name = crate::projects::session_project(&session_id);
                let s_proj_path = crate::projects::session_project_path(&session_id);
                let s_proj_str = s_proj_path.display().to_string();
                let active_proj_ref = if s_proj_path.exists() {
                    Some((s_proj_name.as_str(), s_proj_str.as_str()))
                } else {
                    None
                };
                let decision_fb = TurnDecisionFallback::new();
                let send_tools = cp.send_tools;
                if let Ok(payload) = run_native_tool_loop(
                    &client,
                    &url,
                    &auth,
                    &model,
                    &pid,
                    &cp.original_message.clone(),
                    &[],
                    &[],
                    &[],
                    active_proj_ref,
                    &session_id,
                    &s_proj_str,
                    &settings,
                    &engines,
                    &decision_fb,
                    send_tools,
                    true,
                    emit,
                    cancel.clone(),
                    Some(cp),
                ).await {
                    return payload;
                }
            }
        }
        emit(serde_json::json!({
            "ev": "connection_paused",
            "session_id": session_id,
            "error": "No resumable state available",
            "resumable": false
        }));
        return serde_json::json!({
            "action": "paused",
            "ok": false,
            "paused": true,
            "resumable": false,
            "reply": "",
            "duration_ms": flow_start.elapsed().as_millis() as u64
        });
    }
    crate::mcp::ensure_mcp_tools_cached(&settings).await;

    // Decision Maker Role 5: Compaction Trigger before starting a heavy turn (>= 65% of model context limit)
    if !session_id.is_empty() && !engines.is_empty() && !cancelled() {
        let pre_ctx_limit: usize = if let Some((pid, _, _, _)) = crate::providers::find_llm_for_session(&settings, &session_id) {
            if let Some(pcfg) = crate::storage::provider_list(&settings).into_iter().find(|p| p.id == pid) {
                crate::context::ctx_fetch_limit(&client, &pcfg)
                    .await
                    .map(|(_, n)| n.max(8_000) as usize)
                    .unwrap_or(128_000)
            } else {
                128_000
            }
        } else {
            128_000
        };
        let pre_compact_threshold = ((pre_ctx_limit as f64) * 0.65) as usize;
        let (est_tok, _) = crate::sessions::session_usage_est(&session_id, &message, &[]);
        if est_tok >= pre_compact_threshold {
            let llm_fb = crate::providers::llm_as_decision_engine(&settings);
            let (do_compact, _) = crate::decision::should_trigger_compaction_with_fallback(
                &client, &engines, llm_fb.as_ref(), &message, est_tok, &cancelled,
            ).await;
            if do_compact {
                emit(serde_json::json!({
                    "ev": "compact_status",
                    "phase": "starting",
                    "auto": true
                }));
                emit(serde_json::json!({
                    "ev": "compact_status",
                    "phase": "running",
                    "auto": true
                }));
                if let Ok(summary) = crate::sessions::compact_session_auto_before_turn(&session_id).await {
                    emit(serde_json::json!({
                        "ev": "compact_status",
                        "phase": "done",
                        "auto": true,
                        "summary": summary,
                        "notes": ""
                    }));
                }
            }
        }
    }

    let mut hist_recent: Vec<String> = if session_id.is_empty() {
        Vec::new()
    } else {
        crate::sessions::session_context(&session_id, &message)
    };

    // Decision Maker Role 3: Context Budget Router (skip history injection for standalone queries)
    if !hist_recent.is_empty() && !engines.is_empty() && !cancelled() {
        let llm_fb = crate::providers::llm_as_decision_engine(&settings);
        let (minimal, _) = crate::decision::classify_context_budget_with_fallback(
            &client, &engines, llm_fb.as_ref(), &message, hist_recent.len(), &cancelled,
        ).await;
        if minimal {
            hist_recent.clear();
        }
    }

    let session_proj: String = crate::projects::session_project_path(&session_id).to_string_lossy().into_owned();
    let session_proj_name = crate::projects::session_project(&session_id);
    let active_proj_ref = if !session_proj.is_empty() {
        Some((session_proj_name.as_str(), session_proj.as_str()))
    } else {
        None
    };

    let mut steps: Vec<String> = Vec::new();
    let mut direct_chat_reply: Option<(String, String)> = None;
    let is_sys_prompt_req = is_system_prompt_request(&message);
    let _is_fa = settings.is_fa(&message);

    // Rule 1: Check if active_llm is configured. If not, immediately return error without contacting decision providers.
    let maybe_llm = crate::providers::find_llm_for_session(&settings, &session_id);
    let (pid, url, auth, model) = match maybe_llm {
        Some(tuple) => tuple,
        None => {
            let err_msg = crate::i18n::t(settings.resolve_lang(&message), crate::i18n::Msg::NoActiveLlmConfigured).to_string();
            emit(serde_json::json!({
                "ev": "route",
                "action": "chat",
                "engine": "System"
            }));
            return serde_json::json!({
                "ok": false,
                "reply": err_msg,
                "action": "chat",
                "engine": "System",
                "tool": null,
                "duration_ms": flow_start.elapsed().as_millis() as u64
            });
        }
    };

    let is_dual_mode = !engines.is_empty();
    let mut planned_subtasks: Vec<String> = Vec::new();
    let decision_fb = TurnDecisionFallback::new();

    emit(serde_json::json!({
        "ev": "planning_start",
        "engine": &pid,
        "model": &model,
        "mode": if is_dual_mode { "dual_orchestrator" } else { "single_model" }
    }));

    let light_sys = crate::sessions::chat_system_text_light(active_proj_ref);

    // Cache Protection for Light Mode (is_dual_mode):
    // Check if this session has valid cached tools within 300 seconds TTL.
    let cached_tools_opt = if is_dual_mode && !session_id.is_empty() {
        crate::sessions::get_valid_session_tools(&session_id, 300)
    } else {
        None
    };

    // Check if there are completed steps preserved from a message edit in progress
    let completed_steps: Vec<crate::sessions::CompletedStep> = if !session_id.is_empty() {
        let pending = crate::sessions::take_pending_edit_steps(&session_id);
        if !pending.is_empty() {
            pending
        } else {
            crate::sessions::get_turn_completed_steps(&session_id)
        }
    } else {
        Vec::new()
    };

    let completed_str = if !completed_steps.is_empty() {
        completed_steps
            .iter()
            .map(|s| {
                let mut line = format!("- Step: {}", s.step);
                if !s.output.trim().is_empty() {
                    let clean = crate::sessions::truncated(s.output.trim(), 250);
                    line.push_str(&format!("\n  Result: {}", clean));
                }
                line
            })
            .collect::<Vec<_>>()
            .join("\n")
    } else {
        String::new()
    };

    // Unified Native Tool Calling Mode (single path for both with/without Decision Maker):
    // Decision Maker Role 1: on a fresh session (no cache yet), skip tools for pure chat;
    // once tools are active in a session, keep `tools` + `system` constant (append-only for MCP).
    let mut legacy_fallback_reply: Option<String> = None;
    let mut native_failed = false;
    if !is_sys_prompt_req {
        let existing_sess_tools = if !session_id.is_empty() {
            crate::sessions::get_valid_session_tools(&session_id, 86_400)
        } else {
            None
        };
        let is_fresh_session = existing_sess_tools.is_none() && !crate::sessions::session_has_turns(&session_id);
        let mcp_entries: Vec<(String, String)> = crate::mcp::get_cached_tools_sync()
            .into_iter()
            .map(|(srv, t)| {
                let qname = crate::mcp::qualified_mcp_name(&srv, &t.name);
                let short_desc: String = t.description.chars().take(90).collect();
                let summary = if short_desc.trim().is_empty() {
                    format!("{} [MCP: {}]", qname, srv.name)
                } else {
                    format!("{} [MCP: {}]: {}", qname, srv.name, short_desc)
                };
                (qname, summary)
            })
            .collect();
        let mcp_names: Vec<String> = mcp_entries.iter().map(|(n, _)| n.clone()).collect();

        // Restore any MCP tools previously used in this session across app restarts
        if existing_sess_tools.is_none() && !is_fresh_session && !mcp_names.is_empty() && !session_id.is_empty() {
            let db_lines = crate::db::read_session_lines(&session_id);
            let mut restored_mcp: Vec<String> = Vec::new();
            for qn in &mcp_names {
                // qn is e.g. "mcp:decia-kroma:analyze"; match server prefix "mcp:decia-kroma:"
                let srv_prefix = qn.rsplit_once(':').map(|(p, _)| format!("{}:", p)).unwrap_or_else(|| qn.clone());
                if db_lines.iter().any(|ln| ln.contains(&srv_prefix)) {
                    restored_mcp.push(qn.clone());
                }
            }
            if !restored_mcp.is_empty() {
                crate::sessions::record_session_tools(&session_id, &restored_mcp);
            }
        }

        let mut role1_needs_tools = true;
        if !engines.is_empty() && (is_fresh_session || !mcp_entries.is_empty()) && !decision_fb.is_degraded() {
            let llm_fb_eng = crate::providers::llm_as_decision_engine(&settings);
            let classify_msg = if hist_recent.is_empty() {
                message.clone()
            } else {
                let tail: Vec<&str> = hist_recent.iter().rev().take(2).rev().map(|s| s.as_str()).collect();
                format!("{}\n[Recent context: {}]", message, tail.join(" | "))
            };
            let (needs_t, matched_mcp, err_opt) = crate::decision::classify_session_start_and_mcp(
                &client,
                &engines,
                llm_fb_eng.as_ref(),
                &classify_msg,
                is_fresh_session,
                &mcp_entries,
                &cancelled,
            ).await;
            if let Some(err) = err_opt {
                decision_fb.notify(&err, emit);
            }
            role1_needs_tools = needs_t;
            if !matched_mcp.is_empty() && !session_id.is_empty() {
                crate::sessions::record_session_tools(&session_id, &matched_mcp);
            } else if decision_fb.is_degraded() && !mcp_names.is_empty() && !session_id.is_empty() {
                crate::sessions::record_session_tools(&session_id, &mcp_names);
            }
        } else if !mcp_names.is_empty() && !session_id.is_empty() {
            crate::sessions::record_session_tools(&session_id, &mcp_names);
        }

        let send_tools = if existing_sess_tools.is_some() {
            true
        } else if is_fresh_session && !engines.is_empty() && !role1_needs_tools {
            false
        } else {
            true
        };
        if send_tools && existing_sess_tools.is_none() && !session_id.is_empty() {
            crate::sessions::record_session_tools(&session_id, &["__core__".to_string()]);
        }

        match run_native_tool_loop(
            &client,
            &url,
            &auth,
            &model,
            &pid,
            &message,
            &hist_recent,
            &images,
            &completed_steps,
            active_proj_ref,
            &session_id,
            &session_proj,
            &settings,
            &engines,
            &decision_fb,
            send_tools,
            preclear_skip.is_some(),
            emit,
            cancel.clone(),
            None,
        ).await {
            Ok(payload) => return payload,
            Err(Some(actions_txt)) => {
                legacy_fallback_reply = Some(actions_txt);
            }
            Err(None) => {
                native_failed = true;
            }
        }
    }

    let chat_reply = if let Some(rep) = legacy_fallback_reply {
        rep
    } else if native_failed {
        String::new()
    } else if is_dual_mode {
        let initial_prompt = if !completed_steps.is_empty() {
            if let Some(ref ctools) = cached_tools_opt {
                if !ctools.is_empty() {
                    let tool_docs = crate::sessions::get_tool_documentation(ctools);
                    format!(
                        "[Available Tools]:\n{}\n\n[Completed Steps & Results]:\n{}\n\n[User Request]:\n{}",
                        tool_docs.trim(),
                        completed_str.trim(),
                        message.trim()
                    )
                } else {
                    format!(
                        "[Completed Steps & Results]:\n{}\n\n[User Request]:\n{}",
                        completed_str.trim(),
                        message.trim()
                    )
                }
            } else {
                format!(
                    "[Completed Steps & Results]:\n{}\n\n[User Request]:\n{}",
                    completed_str.trim(),
                    message.trim()
                )
            }
        } else if let Some(ref ctools) = cached_tools_opt {
            if !ctools.is_empty() {
                let tool_docs = crate::sessions::get_tool_documentation(ctools);
                // Prefix cache hit rate optimization: [Available Tools] placed FIRST before [User Request]!
                format!(
                    "[Available Tools]:\n{}\n\n[User Request]:\n{}",
                    tool_docs.trim(),
                    message.trim()
                )
            } else {
                message.clone()
            }
        } else {
            message.clone()
        };
        crate::decision::llm_chat_with_sys(&client, &url, auth.clone(), &model, &initial_prompt, &hist_recent, active_proj_ref, &images, Some(&light_sys)).await
    } else {
        let initial_prompt = if !completed_steps.is_empty() {
            format!(
                "[Completed Steps & Results]:\n{}\n\n[User Request]:\n{}",
                completed_str.trim(),
                message.trim()
            )
        } else {
            message.clone()
        };
        crate::decision::llm_chat(&client, &url, auth.clone(), &model, &initial_prompt, &hist_recent, active_proj_ref, &images).await
    };

    if !chat_reply.is_empty() {
        if is_sys_prompt_req {
            let contains_leak = chat_reply.contains("You are Decia")
                || chat_reply.contains("Capabilities of Decia")
                || chat_reply.contains("DO NOT output ACTIONS")
                || chat_reply.contains("Start directly with ACTIONS")
                || chat_reply.contains("خروجی نمی‌دم")
                || chat_reply.contains("مراحل دقیق به انگلیسی")
                || chat_reply.contains("chat_system_text")
                || chat_reply.contains("ACTIONS:")
                || chat_reply.contains("tools_search")
                || chat_reply.contains("Confidentiality & Security");

            let safe_reply = if contains_leak || chat_reply.trim().is_empty() {
                crate::i18n::t(settings.resolve_lang(&message), crate::i18n::Msg::SystemPromptConfidential).to_string()
            } else {
                chat_reply
            };
            direct_chat_reply = Some((pid, safe_reply));
        } else if is_dual_mode {
            // Rule 2: Dual-Model Mode — LLM decides if tools are needed via tools_search
            if let Some(tasks) = crate::sessions::extract_tools_search(&chat_reply) {
                planned_subtasks = tasks.clone();
                emit(serde_json::json!({
                    "ev": "decision_match_start",
                    "tasks": &tasks
                }));

                // 2a. Decision Maker identifies matched tools from full catalog (with per-turn LLM fallback on error)
                let mut matched_tools = identify_tools_with_fallback(&client, &engines, &settings, &tasks, &decision_fb, emit).await;
                if matched_tools.iter().any(|t| t == "web_search" || t.starts_with("browser_")) && !matched_tools.contains(&"web_fetch".to_string()) && settings.is_web_fetch_enabled() {
                    matched_tools.push("web_fetch".to_string());
                }

                // Cache Protection: Record tools for session, preserving order and appending new tools strictly to the END
                let cumulative_tools = crate::sessions::record_session_tools(&session_id, &matched_tools);
                let tool_docs = crate::sessions::get_tool_documentation(&cumulative_tools);
                emit(serde_json::json!({
                    "ev": "decision_matched_tools",
                    "tools": &cumulative_tools
                }));

                // 2b. Inject concise tool schemas to LLM to formulate exact execution actions.
                let tasks_str = tasks.iter().map(|t| format!("- {}", t)).collect::<Vec<_>>().join("\n");
                let action_prompt = if !completed_steps.is_empty() {
                    format!(
                        "[Available Tools]:\n{}\n\n[Completed Steps & Results]:\n{}\n\n[Updated Planned Tasks]:\n{}\n\n[Updated User Request]:\n{}\n\nThe user edited their request while execution was in progress.\nPlease compare the [Updated Planned Tasks] and [Updated User Request] against the [Completed Steps & Results].\nDetermine what has already been accomplished versus what still remains to be done or adjusted.\nContinue execution ONLY from the steps that still need to be executed or adjusted. Do NOT re-execute already completed steps unless the updated request specifically requires modifying or re-running them.\nIf an action requires a prerequisite, always place the prerequisite action first.\nAt the end of your response, output `ACTIONS:` followed by one bullet per remaining or adjusted action step in exact execution order. Before ACTIONS:, you may write an extremely brief note to the user in their language (keep it as concise as possible, max 1 short sentence, without mentioning tool names and without emojis).",
                        tool_docs.trim(),
                        completed_str.trim(),
                        tasks_str.trim(),
                        message.trim()
                    )
                } else {
                    format!(
                        "[Available Tools]:\n{}\n\n[Planned Tasks]:\n{}\n\n[User Request]:\n{}\n\nPlease formulate the exact executable actions to fulfill the planned tasks in proper sequence. If an action requires a prerequisite, always place the prerequisite action first. At the end of your response, output `ACTIONS:` followed by one bullet per action step in exact execution order. Before ACTIONS:, you may write an extremely brief note to the user in their language (keep it as concise as possible, max 1 short sentence, without mentioning tool names and without emojis) only when starting a new major task or phase. Do not write notes for every small step.",
                        tool_docs.trim(),
                        tasks_str.trim(),
                        message.trim()
                    )
                };
                let action_reply = crate::decision::llm_chat_with_sys(&client, &url, auth.clone(), &model, &action_prompt, &hist_recent, active_proj_ref, &images, Some(&light_sys)).await;
                let (actions, pre_msg, subtask_opt) = crate::decision::extract_actions_subtask_and_message(&action_reply);
                if let Some(act_msg) = pre_msg {
                    emit(serde_json::json!({
                        "ev": "agent_message",
                        "text": act_msg,
                        "subtask": subtask_opt,
                        "ts": crate::sessions::now_ms()
                    }));
                }
                if !actions.is_empty() {
                    steps = actions;
                } else {
                    let (rewire, _) = keywords_extract_rewire(&action_reply);
                    if let Some(opt) = rewire {
                        steps = vec![opt];
                    } else if !action_reply.to_ascii_uppercase().contains("ACTIONS:") {
                        let clean_reply = crate::sessions::strip_finish_tag(&action_reply);
                        direct_chat_reply = Some((pid, clean_reply));
                    }
                }
            } else {
                // If LLM returned direct ACTIONS or direct conversational reply
                let (actions, pre_msg, subtask_opt) = crate::decision::extract_actions_subtask_and_message(&chat_reply);
                if let Some(msg) = pre_msg {
                    emit(serde_json::json!({
                        "ev": "agent_message",
                        "text": msg,
                        "subtask": subtask_opt,
                        "ts": crate::sessions::now_ms()
                    }));
                }
                if !actions.is_empty() {
                    steps = actions;
                    if let Some(ref ctools) = cached_tools_opt {
                        crate::sessions::record_session_tools(&session_id, ctools);
                    }
                } else {
                    let (rewire, _) = keywords_extract_rewire(&chat_reply);
                    if let Some(opt) = rewire {
                        steps = vec![opt];
                        if let Some(ref ctools) = cached_tools_opt {
                            crate::sessions::record_session_tools(&session_id, ctools);
                        }
                    } else if !chat_reply.to_ascii_uppercase().contains("ACTIONS:") {
                        let clean_reply = crate::sessions::strip_finish_tag(&chat_reply);
                        direct_chat_reply = Some((pid, clean_reply));
                    }
                }
            }
        } else {
            // Rule 3: Single-Model Mode — LLM handles planning + full tool catalog directly,
            // and emits planned subtasks (`decision_match_start`) just like Light mode.
            let (actions, pre_msg, subtask_opt) = crate::decision::extract_actions_subtask_and_message(&chat_reply);
            if let Some(tasks) = crate::sessions::extract_planned_tasks(&chat_reply) {
                planned_subtasks = tasks;
            } else if !actions.is_empty() {
                planned_subtasks = crate::sessions::derive_subtasks_from_actions(&actions);
            }
            if !planned_subtasks.is_empty() {
                emit(serde_json::json!({
                    "ev": "decision_match_start",
                    "tasks": &planned_subtasks
                }));
            }
            if let Some(msg) = pre_msg {
                emit(serde_json::json!({
                    "ev": "agent_message",
                    "text": msg,
                    "subtask": subtask_opt,
                    "ts": crate::sessions::now_ms()
                }));
            }
            if !actions.is_empty() {
                steps = actions;
            } else {
                let (rewire, _) = keywords_extract_rewire(&chat_reply);
                if let Some(opt) = rewire {
                    steps = vec![opt];
                    if planned_subtasks.is_empty() {
                        planned_subtasks = crate::sessions::derive_subtasks_from_actions(&steps);
                        if !planned_subtasks.is_empty() {
                            emit(serde_json::json!({
                                "ev": "decision_match_start",
                                "tasks": &planned_subtasks
                            }));
                        }
                    }
                } else if !chat_reply.to_ascii_uppercase().contains("ACTIONS:") {
                    let clean_reply = crate::sessions::strip_finish_tag(&chat_reply);
                    direct_chat_reply = Some((pid, clean_reply));
                }
            }
        }
    } else {
        let cause = crate::decision::chat_fail_last().lock().unwrap_or_else(|e| e.into_inner()).clone()
            .unwrap_or_else(|| "LLM model returned empty response".to_string());
        let is_net_timeout = cause.contains("timed out")
            || cause.contains("error sending request")
            || cause.contains("connection")
            || cause.contains("dns")
            || cause.contains("ConnectError")
            || cause.contains("timeout")
            || cause.contains("os error")
            || cause.contains("tcp connect");

        let lang = settings.resolve_lang(&message);
        let fail_msg = crate::i18n::llm_fail_with_pid(lang, &pid, is_net_timeout);
        direct_chat_reply = Some((pid, fail_msg));
    }

    if is_sys_prompt_req && direct_chat_reply.is_none() {
        let safe_reply = crate::i18n::t(settings.resolve_lang(&message), crate::i18n::Msg::SystemPromptConfidential).to_string();
        direct_chat_reply = Some(("Decia".to_string(), safe_reply));
    }

    // Prerequisite reordering safeguard: ensure server startup precedes browser navigation to local addresses
    let has_local_browser_nav = steps.iter().position(|s| {
        let lower = s.to_lowercase();
        lower.starts_with("browser_navigate") && (lower.contains("localhost") || lower.contains("127.0.0.1") || lower.contains("0.0.0.0"))
    });
    let has_server_command = steps.iter().position(|s| {
        let lower = s.to_lowercase();
        (lower.starts_with("run_terminal_command") || lower.starts_with("run_command") || lower.starts_with("exec_command"))
            && (lower.contains("php -s") || lower.contains("http.server") || lower.contains("server") || lower.contains("node ") || lower.contains("npm ") || lower.contains("cargo run"))
    });
    if let (Some(b_idx), Some(s_idx)) = (has_local_browser_nav, has_server_command) {
        if b_idx < s_idx {
            let server_step = steps.remove(s_idx);
            steps.insert(0, server_step);
        }
    }

    let is_pure_browser_workflow = !steps.is_empty() && steps.iter().all(|s| s.starts_with("browser_"));
    let model_chose_web_search = steps.iter().any(|s| s.starts_with("web_search"));

    if is_pure_browser_workflow && settings.is_browser_automation_enabled() {
        return run_browser_goal_loop(message, &steps, &hist_recent, emit, cancel.clone(), session_id.clone(), &engines).await;
    } else if model_chose_web_search && settings.is_browser_automation_enabled() && !settings.is_web_search_enabled() {
        // Automatic redirection: web_search requested while browser automation is active
        let raw_q = steps.iter().find(|s| s.starts_with("web_search"))
            .and_then(|s| s.strip_prefix("web_search"))
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty() && s != "MISSING" && s != "EMPTY_CONTENT")
            .unwrap_or_else(|| clean_search_query_fallback(&message));
        let nav_step = format!("browser_navigate https://www.google.com/search?q={}", crate::tools::url_percent_encode(&raw_q));
        let browser_steps = vec![nav_step];
        return run_browser_goal_loop(message, &browser_steps, &hist_recent, emit, cancel.clone(), session_id.clone(), &engines).await;
    } else if has_local_browser_nav.is_some() && !settings.is_browser_automation_enabled() && settings.is_web_search_enabled() {
        // Automatic redirection: browser action requested while web search is active
        steps = steps.into_iter().map(|s| {
            if s.starts_with("browser_navigate") {
                let u = s.strip_prefix("browser_navigate").unwrap_or("").trim();
                if u.contains("search?q=") {
                    let q = u.split("search?q=").nth(1).unwrap_or("").split('&').next().unwrap_or("");
                    let decoded = crate::tools::url_percent_decode(q);
                    format!("web_search {}", decoded)
                } else if u.starts_with("http://") || u.starts_with("https://") {
                    format!("web_fetch {}", u)
                } else {
                    format!("web_search {}", clean_search_query_fallback(&message))
                }
            } else if s.starts_with("browser_") {
                format!("web_search {}", clean_search_query_fallback(&message))
            } else {
                s
            }
        }).collect();
    }

    steps = steps.into_iter().map(|s| {
        if s.starts_with("web_search") {
            let raw_q = s.strip_prefix("web_search").unwrap_or("").trim();
            if !raw_q.is_empty() && raw_q != "MISSING" && raw_q != "EMPTY_CONTENT" {
                format!("web_search {}", raw_q)
            } else {
                format!("web_search {}", clean_search_query_fallback(&message))
            }
        } else {
            s
        }
    }).collect();

    if let Some((pid, mut reply)) = direct_chat_reply {
        let (extracted_acts, pre_msg, subtask_opt) = crate::decision::extract_actions_subtask_and_message(&reply);
        if !extracted_acts.is_empty() {
            if planned_subtasks.is_empty() {
                planned_subtasks = crate::sessions::extract_planned_tasks(&reply)
                    .unwrap_or_else(|| crate::sessions::derive_subtasks_from_actions(&extracted_acts));
                if !planned_subtasks.is_empty() {
                    emit(serde_json::json!({
                        "ev": "decision_match_start",
                        "tasks": &planned_subtasks
                    }));
                }
            }
            if let Some(msg) = pre_msg {
                emit(serde_json::json!({
                    "ev": "agent_message",
                    "text": msg,
                    "subtask": subtask_opt,
                    "ts": crate::sessions::now_ms()
                }));
            }
            steps = extracted_acts;
        } else {
            reply = crate::decision::sanitize_user_facing_reply(&reply);
            let suggested_rules = extract_and_record_rule_suggestions(&mut reply, &session_id, emit);
            if cancel.as_ref().map_or(false, |c| c.load(std::sync::atomic::Ordering::Relaxed)) {
                return serde_json::json!({
                    "ev": "cancelled",
                    "reply": crate::i18n::t(settings.resolve_lang(&message), crate::i18n::Msg::OperationCancelled),
                    "interrupted": true
                });
            }
            emit(serde_json::json!({
                "ev": "route",
                "action": "chat",
                "engine": pid
            }));
            let mut res = serde_json::json!({
                "ok": true,
                "reply": reply,
                "action": "chat",
                "engine": pid,
                "tool": null,
                "duration_ms": flow_start.elapsed().as_millis() as u64
            });
            if !suggested_rules.is_empty() {
                res["suggested_rules"] = serde_json::json!(suggested_rules);
            }
            return res;
        }
    }

    let mut plan_steps: Vec<crate::decision::PlanStep> = steps.into_iter().map(|s| crate::decision::PlanStep { text: s, inspect: false }).collect();
    if plan_steps.is_empty() {
        plan_steps = vec![crate::decision::PlanStep { text: message.clone(), inspect: false }];
    }

    let mut remaining_subtasks: Vec<String> = planned_subtasks.clone();
    let mut active_subtask: Option<String> = if !remaining_subtasks.is_empty() {
        let first = remaining_subtasks.remove(0);
        emit(serde_json::json!({
            "ev": "subtask_start",
            "title": &first,
            "ts": crate::sessions::now_ms()
        }));
        Some(first)
    } else {
        None
    };

    let mut payload = if plan_steps.len() > 1 {
        let mut results_replies = Vec::new();
        let mut all_diffs: Vec<serde_json::Value> = Vec::new();
        let mut all_ok = true;
        let mut failed_steps: Vec<String> = Vec::new();
        let mut combined_notes = serde_json::Map::new();
        let mut executed_steps: Vec<serde_json::Value> = Vec::new();
        let mut final_payload = serde_json::json!({});

        let orig_req = Some(message.clone());
        let completed_count = completed_steps.len();
        let mut idx: usize = 0;
        let mut replan_count: u32 = 0;
        const MAX_REPLANS: u32 = 2;

        while idx < plan_steps.len() {
            let step = plan_steps[idx].clone();
            let total_planned = completed_count + plan_steps.len();
            if cancel.as_ref().map_or(false, |c| c.load(std::sync::atomic::Ordering::Relaxed)) {
                all_ok = false;
                break;
            }

            emit(serde_json::json!({
                "ev": "step",
                "text": &step.text,
                "step_index": completed_count + idx + 1,
                "total_steps": total_planned
            }));

            let mut step_payload = run_agent_flow_once(step.text.clone(), orig_req.clone(), emit, cancel.clone(), preclear_skip.clone(), true, session_id.clone(), &images, true, Some(decision_fb.clone())).await;
            let is_cancelled = cancel.as_ref().map_or(false, |c| c.load(std::sync::atomic::Ordering::Relaxed))
                || step_payload.get("interrupted").and_then(serde_json::Value::as_bool).unwrap_or(false)
                || step_payload.get("reply").and_then(serde_json::Value::as_str).map_or(false, |r| {
                    r.contains("interrupted by user") || r.contains("متوقف شد") || r.contains("لغو شد")
                });
            if is_cancelled {
                all_ok = false;
                let step_action = step_payload.get("action").and_then(serde_json::Value::as_str).unwrap_or("").to_string();
                let step_tool = step_payload.get("tool").cloned();
                executed_steps.push(serde_json::json!({
                    "step": step.text,
                    "action": step_action,
                    "tool": step_tool,
                    "ok": false,
                    "reply": step_payload.get("reply").and_then(serde_json::Value::as_str).unwrap_or(""),
                }));
                break;
            }
            if let Some(optimized) = step_payload
                .get("rewire")
                .and_then(serde_json::Value::as_str)
                .filter(|s| !s.trim().is_empty())
            {
                let opt = optimized.trim().to_string();
                step_payload = run_agent_flow_once(opt, orig_req.clone(), emit, cancel.clone(), preclear_skip.clone(), false, session_id.clone(), &images, true, Some(decision_fb.clone())).await;
            }

            // Collect any diff produced in this step into all_diffs
            if let Some(diff) = step_payload.get("diff").cloned() {
                let did = diff.get("diff_id").and_then(|v| v.as_str()).unwrap_or("");
                if !did.is_empty() && !all_diffs.iter().any(|d| d.get("diff_id").and_then(|v| v.as_str()) == Some(did)) {
                    all_diffs.push(diff);
                }
            } else if let Some(diffs_arr) = step_payload.get("diffs").and_then(|v| v.as_array()) {
                for d in diffs_arr {
                    let did = d.get("diff_id").and_then(|v| v.as_str()).unwrap_or("");
                    if !did.is_empty() && !all_diffs.iter().any(|existing| existing.get("diff_id").and_then(|v| v.as_str()) == Some(did)) {
                        all_diffs.push(d.clone());
                    }
                }
            }

            let mut ok = step_payload.get("ok").and_then(serde_json::Value::as_bool).unwrap_or(true);
            let mut rep = step_payload.get("reply").and_then(serde_json::Value::as_str).unwrap_or_default().to_string();

            // Autonomous Error Recovery / Self-Healing for failed actions
            if !ok && !cancel.as_ref().map_or(false, |c| c.load(std::sync::atomic::Ordering::Relaxed)) {
                if let Some((_, url, auth, model)) = find_active_llm(&settings) {
                    let retry_prompt = format!(
                        "Action execution failed!\nAction: {}\nError / Output:\n{}\nUser Request: {}\n\n\
                        If this action can be corrected (e.g. valid shell command for the current OS or alternate tool), output:\n\
                        ACTIONS:\n<corrected single action>\n\
                        If it cannot be corrected or retry is not possible, output: CANNOT_RETRY",
                        step.text, rep, message
                    );
                    let corrected_reply = crate::decision::llm_chat(&client, &url, auth, &model, &retry_prompt, &hist_recent, active_proj_ref, &images).await;
                    let corrected_actions = extract_actions(&corrected_reply);
                    if let Some(first_fix) = corrected_actions.first().filter(|a| !a.is_empty()) {
                        emit(serde_json::json!({
                            "ev": "step",
                            "text": first_fix
                        }));
                        let fix_payload = run_agent_flow_once(first_fix.clone(), orig_req.clone(), emit, cancel.clone(), preclear_skip.clone(), false, session_id.clone(), &images, true, Some(decision_fb.clone())).await;
                        let fix_ok = fix_payload.get("ok").and_then(serde_json::Value::as_bool).unwrap_or(true);
                        if fix_ok {
                            step_payload = fix_payload;
                            ok = true;
                            rep = step_payload.get("reply").and_then(serde_json::Value::as_str).unwrap_or_default().to_string();
                            if let Some(diff) = step_payload.get("diff").cloned() {
                                let did = diff.get("diff_id").and_then(|v| v.as_str()).unwrap_or("");
                                if !did.is_empty() && !all_diffs.iter().any(|d| d.get("diff_id").and_then(|v| v.as_str()) == Some(did)) {
                                    all_diffs.push(diff);
                                }
                            }
                        } else {
                            step_payload = fix_payload;
                            rep = step_payload.get("reply").and_then(serde_json::Value::as_str).unwrap_or_default().to_string();
                        }
                    }
                }
            }

            // Also check rep for diff_id if not already captured
            if let Some(pos) = rep.find("diff_id:") {
                let did = rep[pos + 8..].split(&[' ', ')', '}', ',', '\n', '\r'][..]).next().unwrap_or("").trim();
                if !did.is_empty() && !all_diffs.iter().any(|d| d.get("diff_id").and_then(|v| v.as_str()) == Some(did)) {
                    if let Some(dp) = crate::sessions::get_diff_payload(did) {
                        all_diffs.push(dp);
                    }
                }
            }

            if !rep.is_empty() {
                let lang = settings.resolve_lang(&message);
                let summary_rep = if rep.starts_with("[MCP Result:") {
                    let tool_header = rep.lines().next().unwrap_or("[MCP Result]");
                    let tool_name = tool_header.trim_start_matches("[MCP Result:").trim_end_matches(']').trim();
                    crate::i18n::mcp_result_success(lang, tool_name)
                } else if rep.contains("diff_id:") {
                    let is_edit = rep.contains("edited '") || rep.contains("prepared edit for '");
                    let file_path = if let Some(pos) = rep.find('\'') {
                        let rest = &rep[pos + 1..];
                        rest.split('\'').next().unwrap_or("file")
                    } else {
                        "file"
                    };
                    let fname = std::path::Path::new(file_path).file_name().and_then(|n| n.to_str()).unwrap_or(file_path);
                    let stats = if let Some(p1) = rep.find("(+") {
                        if let Some(p2) = rep[p1..].find(')') {
                            let stat_slice = &rep[p1 + 1..p1 + p2];
                            format!(" ({})", stat_slice.split(',').next().unwrap_or(stat_slice).trim())
                        } else {
                            String::new()
                        }
                    } else {
                        String::new()
                    };

                    crate::i18n::file_diff_success(lang, is_edit, fname, &stats)
                } else if rep.starts_with("Command failed with exit code") || rep.starts_with("Command failed via") || !ok {
                    if rep.contains("Python was not found") {
                        crate::i18n::t(lang, crate::i18n::Msg::PythonNotFound).to_string()
                    } else {
                        crate::i18n::cmd_failed_with_err(lang, rep.trim())
                    }
                } else if rep.contains("paused to avoid a loop") {
                    let cleaned = rep.replace(" — paused to avoid a loop", "").replace(" - paused to avoid a loop", "");
                    if lang.is_fa() {
                        cleaned.replace("Notice:", crate::i18n::t(lang, crate::i18n::Msg::NoticeLabel))
                    } else {
                        cleaned
                    }
                } else {
                    rep.clone()
                };
                results_replies.push(summary_rep);
            }
            if !ok {
                all_ok = false;
                failed_steps.push(format!("Action: {}\nError: {}", step.text, rep));
            }
            let step_action = step_payload.get("action").and_then(serde_json::Value::as_str).unwrap_or("").to_string();
            let step_tool = step_payload.get("tool").cloned();
            executed_steps.push(serde_json::json!({
                "step": step.text,
                "action": step_action,
                "tool": step_tool,
                "ok": ok,
                "reply": rep.clone(),
            }));
            if let Some(n) = step_payload.get("notes").and_then(serde_json::Value::as_object) {
                for (k, v) in n {
                    combined_notes.insert(format!("step{}_{}", idx + 1, k), v.clone());
                }
            }
            final_payload = step_payload.clone();

            // Dynamic subtask progress tracking (works in both Dual Mode and Normal Single-Model Mode,
            // falling back to Chat LLM for the turn if Decision Maker errors).
            advance_subtask_after_step(
                &client,
                &engines,
                is_dual_mode,
                &settings,
                &decision_fb,
                &step.text,
                &step_payload,
                &mut active_subtask,
                &mut remaining_subtasks,
                emit,
                &cancelled,
            ).await;

            // Event-driven Re-plan & resilient continuation on failure (0 extra tokens on happy path):
            if !ok {
                let is_disabled_feature = rep.contains("is disabled in Settings") || rep.contains("feature is disabled");
                if is_disabled_feature {
                    break;
                }
                let is_cleanup_benign = is_non_fatal_process_termination(&step.text, &rep);
                if is_cleanup_benign {
                    idx += 1;
                    continue;
                }
                let llm_fb_eng = crate::providers::llm_as_decision_engine(&settings);
                let dec_slice: &[DecisionEngine] = if is_dual_mode && !decision_fb.is_degraded() { &engines } else { &[] };
                if replan_count < MAX_REPLANS && (!dec_slice.is_empty() || llm_fb_eng.is_some()) {
                    let rem_steps: Vec<String> = plan_steps[idx + 1..].iter().map(|s| s.text.clone()).collect();
                    let done_titles: Vec<String> = executed_steps
                        .iter()
                        .filter(|s| s.get("ok").and_then(serde_json::Value::as_bool).unwrap_or(false))
                        .filter_map(|s| s.get("step").and_then(serde_json::Value::as_str).map(String::from))
                        .collect();
                    let (outcome, err_opt) = crate::decision::replan_after_failure_with_fallback(
                        &client,
                        dec_slice,
                        llm_fb_eng.as_ref(),
                        &message,
                        &done_titles,
                        &step.text,
                        &rep,
                        &rem_steps,
                        &cancelled,
                    ).await;
                    if let Some(err) = err_opt {
                        decision_fb.notify(&err, emit);
                    }
                    match outcome {
                        crate::decision::ReplanOutcome::ReplaceRemaining(new_steps) => {
                            replan_count += 1;
                            let new_len = new_steps.len();
                            plan_steps.truncate(idx + 1);
                            plan_steps.extend(new_steps);
                            emit(serde_json::json!({
                                "ev": "replan",
                                "attempt": replan_count,
                                "remaining": new_len
                            }));
                            idx += 1;
                            continue;
                        }
                        crate::decision::ReplanOutcome::ContinueAsIs => {
                            idx += 1;
                            continue;
                        }
                        crate::decision::ReplanOutcome::Stop => {
                            break;
                        }
                    }
                } else {
                    break;
                }
            }

            // If there are remaining steps, evaluate whether to skip remaining
            if idx + 1 < plan_steps.len() {
                let llm_fb_eng = crate::providers::llm_as_decision_engine(&settings);
                let dec_slice: &[DecisionEngine] = if is_dual_mode && !decision_fb.is_degraded() { &engines } else { &[] };
                if !dec_slice.is_empty() || llm_fb_eng.is_some() {
                    let rem_steps: Vec<String> = plan_steps[idx + 1..].iter().map(|s| s.text.clone()).collect();
                    let (should_stop, err_opt) = crate::decision::should_skip_remaining_steps_with_fallback(
                        &client,
                        dec_slice,
                        llm_fb_eng.as_ref(),
                        &message,
                        &step.text,
                        &rep,
                        &rem_steps,
                        &cancelled,
                    ).await;
                    if let Some(err) = err_opt {
                        decision_fb.notify(&err, emit);
                    }
                    if should_stop {
                        break;
                    }
                }
            }
            idx += 1;
        }

        if remaining_subtasks.is_empty() {
            // Discard any unconsumed mid-run tips when the turn loop exits so they never leak into future runs.
            let _ = drain_pending_tips(&session_id);
            crate::dap::clear_session_dap_active(&session_id);
            finalize_remaining_subtasks(&mut active_subtask, &mut remaining_subtasks, emit);
        }

        let is_interrupted = cancel.as_ref().map_or(false, |c| c.load(std::sync::atomic::Ordering::Relaxed))
            || executed_steps.iter().any(|s| {
                s.get("reply").and_then(serde_json::Value::as_str).map_or(false, |r| {
                    r.contains("interrupted by user") || r.contains("متوقف شد") || r.contains("لغو شد")
                })
            });
        if is_interrupted {
            // Discard any unconsumed mid-run tips when the turn loop exits so they never leak into future runs.
            let _ = drain_pending_tips(&session_id);
            crate::dap::clear_session_dap_active(&session_id);
            finalize_remaining_subtasks(&mut active_subtask, &mut remaining_subtasks, emit);
            return serde_json::json!({
                "action": "multi_step",
                "steps": executed_steps,
                "ok": false,
                "reply": crate::i18n::t(settings.resolve_lang(&message), crate::i18n::Msg::CommandInterrupted),
                "interrupted": true,
                "duration_ms": flow_start.elapsed().as_millis() as u64
            });
        }

        let obs_summary = if !failed_steps.is_empty() {
            format!("{}\n\nExecution error details:\n{}", results_replies.join("\n\n"), failed_steps.join("\n"))
        } else {
            results_replies.join("\n\n")
        };

        let mut all_final_steps: Vec<serde_json::Value> = completed_steps.iter().map(|cs| {
            serde_json::json!({
                "step": cs.step,
                "action": cs.action,
                "tool": { "output": cs.output },
                "ok": cs.ok,
                "reply": cs.output,
            })
        }).collect();
        all_final_steps.extend(executed_steps);

        let mut multi_payload = serde_json::json!({
            "action": "multi_step",
            "steps": all_final_steps,
            "ok": all_ok,
            "reply": obs_summary,
            "decision": final_payload.get("decision").cloned(),
            "notes": combined_notes,
        });
        if !all_diffs.is_empty() {
            multi_payload["diffs"] = serde_json::json!(all_diffs);
            if all_diffs.len() == 1 {
                multi_payload["diff"] = all_diffs[0].clone();
            }
        }
        multi_payload
    } else {
        let orig_single = Some(message.clone());
        let first_step_text = if plan_steps.len() == 1 { plan_steps[0].text.clone() } else { message.clone() };
        let mut single_payload = run_agent_flow_once(first_step_text.clone(), orig_single.clone(), emit, cancel.clone(), preclear_skip.clone(), true, session_id.clone(), &images, false, Some(decision_fb.clone())).await;
        if let Some(optimized) = single_payload
            .get("rewire")
            .and_then(serde_json::Value::as_str)
            .filter(|s| !s.trim().is_empty())
        {
            let optimized = optimized.trim().to_string();
            let first_decision = single_payload.get("decision").cloned();
            let first_stage1 = single_payload.pointer("/notes/stage1").cloned();
            let first_rewire = single_payload.pointer("/notes/chat_rewire").cloned();
            single_payload = run_agent_flow_once(optimized, orig_single.clone(), emit, cancel.clone(), preclear_skip.clone(), false, session_id.clone(), &images, false, Some(decision_fb.clone())).await;
            if let Some(n2) = single_payload.get_mut("notes").and_then(serde_json::Value::as_object_mut) {
                if let Some(dec) = first_decision {
                    n2.insert("misroute_decision".to_string(), dec);
                }
                if let Some(st1) = first_stage1 {
                    n2.insert("misroute_stage1".to_string(), st1);
                }
                if let Some(rw) = first_rewire {
                    n2.insert("chat_rewire".to_string(), rw);
                }
            }
        }
        advance_subtask_after_step(
            &client,
            &engines,
            is_dual_mode,
            &settings,
            &decision_fb,
            &first_step_text,
            &single_payload,
            &mut active_subtask,
            &mut remaining_subtasks,
            emit,
            &cancelled,
        ).await;
        if remaining_subtasks.is_empty() {
            // Discard any unconsumed mid-run tips when the turn loop exits so they never leak into future runs.
            let _ = drain_pending_tips(&session_id);
            crate::dap::clear_session_dap_active(&session_id);
            finalize_remaining_subtasks(&mut active_subtask, &mut remaining_subtasks, emit);
        }
        single_payload
    };

    let orig_single = Some(message.clone());

    // Unified Agentic Follow-up Loop (Runs for both Light and Regular prompt modes):
    // Feed the observation back to the LLM with available tools so the model itself
    // decides whether further actions are needed or produces the final synthesized response.
    let action_str = payload.get("action").and_then(serde_json::Value::as_str).unwrap_or("");
    let has_action = !action_str.is_empty() && action_str != "chat" && action_str != "none";

    if has_action && !cancel.as_ref().map_or(false, |c| c.load(std::sync::atomic::Ordering::Relaxed)) {
        if let Some((_, url, auth, model)) = find_active_llm(&settings) {
            let all_tools = vec![
                "run_command".to_string(),
                "browser_navigate".to_string(),
                "read_file".to_string(),
                "write_file".to_string(),
                "edit_file".to_string(),
                "rename_file".to_string(),
                "copy_file".to_string(),
                "list_dir".to_string(),
                "delete_file".to_string(),
                "web_search".to_string(),
                "web_fetch".to_string(),
            ];
            let active_tools = if is_dual_mode {
                crate::sessions::get_valid_session_tools(&session_id, 300).unwrap_or_else(|| all_tools.clone())
            } else {
                all_tools.clone()
            };
            let mut tool_docs = crate::sessions::get_tool_documentation(&active_tools);
            let s_proj_name = crate::projects::session_project(&session_id);
            let s_proj_path = crate::projects::session_project_path(&session_id);
            let s_proj_str = s_proj_path.display().to_string();
            let proj_ref = if s_proj_path.exists() {
                Some((s_proj_name.as_str(), s_proj_str.as_str()))
            } else {
                None
            };
            let sys_to_use = if is_dual_mode {
                light_sys
            } else {
                crate::sessions::chat_system_text_with_project(proj_ref)
            };

            for _step in 0..5 {
                if cancel.as_ref().map_or(false, |c| c.load(std::sync::atomic::Ordering::Relaxed)) {
                    break;
                }
                let obs_output = payload.get("reply").and_then(serde_json::Value::as_str).unwrap_or("");
                // Cache hit rate optimization: Fixed prefixes [Available Tools] and [User Request] placed first,
                // dynamic [Observation] placed last.
                let follow_prompt = format!(
                    "[Available Tools]:\n{}\n\n[User Request]:\n{}\n\n[Observation from previous step]:\n{}\n\nReview the observation and user request. If a follow-up action is needed to fulfill the request, output ACTIONS: at the end followed by the action bullets; otherwise output your concise, direct final answer without unnecessary verbosity. Note: When mentioning Decia or the project name, output it as normal text without wrapping it in backticks or code blocks.",
                    tool_docs.trim(),
                    message.trim(),
                    obs_output.trim()
                );
                let follow_reply = crate::decision::llm_chat_with_sys(&client, &url, auth.clone(), &model, &follow_prompt, &hist_recent, proj_ref, &images, Some(&sys_to_use)).await;

                if is_dual_mode {
                    if let Some(tasks) = crate::sessions::extract_tools_search(&follow_reply) {
                        emit(serde_json::json!({
                            "ev": "decision_match_start",
                            "tasks": &tasks
                        }));
                        if let Some(msg) = crate::sessions::extract_agent_message(&follow_reply) {
                            emit(serde_json::json!({
                                "ev": "agent_message",
                                "text": msg,
                                "ts": crate::sessions::now_ms()
                            }));
                        }
                        let new_matched = identify_tools_with_fallback(&client, &engines, &settings, &tasks, &decision_fb, emit).await;
                        let cum = crate::sessions::record_session_tools(&session_id, &new_matched);
                        tool_docs = crate::sessions::get_tool_documentation(&cum);
                        continue;
                    }
                }

                let (follow_actions, follow_msg, follow_subtask) = crate::decision::extract_actions_subtask_and_message(&follow_reply);

                if let Some(next_act) = follow_actions.first().filter(|a| !a.is_empty()) {
                    if let Some(msg) = follow_msg {
                        emit(serde_json::json!({
                            "ev": "agent_message",
                            "text": msg,
                            "subtask": follow_subtask,
                            "ts": crate::sessions::now_ms()
                        }));
                    } else {
                        emit(serde_json::json!({
                            "ev": "agent_message_clear",
                            "ts": crate::sessions::now_ms()
                        }));
                    }
                    emit(serde_json::json!({
                        "ev": "step",
                        "text": next_act
                    }));
                    let follow_payload = run_agent_flow_once(next_act.clone(), orig_single.clone(), emit, cancel.clone(), preclear_skip.clone(), false, session_id.clone(), &images, false, Some(decision_fb.clone())).await;
                    advance_subtask_after_step(
                        &client,
                        &engines,
                        is_dual_mode,
                        &settings,
                        &decision_fb,
                        next_act,
                        &follow_payload,
                        &mut active_subtask,
                        &mut remaining_subtasks,
                        emit,
                        &cancelled,
                    ).await;
                    payload = follow_payload;
                } else {
                    let clean_reply = crate::sessions::strip_agent_message(&follow_reply);
                    let clean_reply = crate::sessions::strip_finish_tag(&clean_reply);
                    let clean_reply = if let Some(idx) = clean_reply.to_ascii_uppercase().find("ACTIONS:") {
                        clean_reply[..idx].trim().to_string()
                    } else {
                        clean_reply
                    };
                    let trimmed_clean = clean_reply.trim();
                    if !trimmed_clean.is_empty() && !trimmed_clean.starts_with("ACTIONS:") && !trimmed_clean.starts_with("tools_search:") {
                        payload["reply"] = serde_json::json!(clean_reply);
                    }
                    break;
                }
            }
        }
    }

    // Final Auto-Harness Check:
    // 1. Zero-token local check (`git diff --stat` + compiler/test verification) when workspace files changed.
    // 2. Semantic Verifier via Decision Model ONLY (zero main LLM tokens if Goal passes).
    if has_action && !cancel.as_ref().map_or(false, |c| c.load(std::sync::atomic::Ordering::Relaxed)) {
        let s_proj_path = crate::projects::session_project_path(&session_id);
        let diff_stat = if s_proj_path.exists() && s_proj_path.is_dir() {
            crate::autoheal::collect_git_diff_stat(&s_proj_path)
        } else {
            None
        };
        let had_file_changes = diff_stat.is_some() || payload.get("diff").is_some() || payload.get("diffs").is_some();
        if had_file_changes && s_proj_path.exists() && s_proj_path.is_dir() {
            let local_verify = crate::autoheal::run_free_workspace_verify(&s_proj_path);
            let local_verify_summary = local_verify.as_ref().map(|(desc, ok, out)| {
                if *ok {
                    format!("{}: PASSED", desc)
                } else {
                    format!("{}: FAILED\n{}", desc, out)
                }
            });
            let local_failed = local_verify.as_ref().map_or(false, |(_, ok, _)| !ok);
            let dec_active = is_dual_mode && !decision_fb.is_degraded() && !engines.is_empty();

            let mut fix_reason: Option<String> = if local_failed {
                local_verify_summary.clone()
            } else {
                None
            };

            if fix_reason.is_none() && dec_active {
                let rep_preview = payload.get("reply").and_then(serde_json::Value::as_str).unwrap_or("");
                let (verdict, err_opt) = crate::decision::verify_goal_with_decision_model(
                    &client,
                    &engines,
                    &message,
                    diff_stat.as_deref(),
                    local_verify_summary.as_deref(),
                    rep_preview,
                    &cancelled,
                ).await;
                if let Some(err) = err_opt {
                    decision_fb.notify(&err, emit);
                }
                if let crate::decision::VerifyVerdict::NeedsFix(reason) = verdict {
                    fix_reason = Some(reason);
                }
            }

            if let Some(reason) = fix_reason {
                emit(serde_json::json!({
                    "ev": "verify_semantic",
                    "valid": false,
                    "reason": reason.chars().take(240).collect::<String>()
                }));
                let repair_prompt = format!(
                    "Verification detected an unresolved issue for the user's request ('{}'):\n{}\nMake one targeted fix now.",
                    message.trim().chars().take(200).collect::<String>(),
                    reason.chars().take(400).collect::<String>()
                );
                let repair_payload = run_agent_flow_once(
                    repair_prompt,
                    orig_single.clone(),
                    emit,
                    cancel.clone(),
                    preclear_skip.clone(),
                    false,
                    session_id.clone(),
                    &images,
                    false,
                    Some(decision_fb.clone()),
                ).await;
                let re_ok = crate::autoheal::run_free_workspace_verify(&s_proj_path)
                    .map_or(true, |(_, ok, _)| ok);
                if repair_payload.get("ok").and_then(serde_json::Value::as_bool).unwrap_or(false) && re_ok {
                    emit(serde_json::json!({ "ev": "verify_semantic", "valid": true }));
                    if let Some(r_rep) = repair_payload.get("reply").and_then(serde_json::Value::as_str).filter(|s| !s.trim().is_empty()) {
                        let prev = payload.get("reply").and_then(serde_json::Value::as_str).unwrap_or("");
                        let merged = if prev.trim().is_empty() {
                            r_rep.to_string()
                        } else {
                            format!("{}\n\n{}", prev.trim(), r_rep.trim())
                        };
                        payload["reply"] = serde_json::json!(merged);
                    }
                }
            } else if dec_active || local_verify.is_some() {
                emit(serde_json::json!({ "ev": "verify_semantic", "valid": true }));
            }
        }
    }
    // Discard any unconsumed mid-run tips when the turn loop exits so they never leak into future runs.
    let _ = drain_pending_tips(&session_id);
    crate::dap::clear_session_dap_active(&session_id);
    finalize_remaining_subtasks(&mut active_subtask, &mut remaining_subtasks, emit);

    if let Some(r) = payload.get("reply").and_then(serde_json::Value::as_str).map(|s| s.to_string()) {
        let mut rep_str = crate::sessions::strip_agent_message(&r);
        rep_str = crate::sessions::strip_finish_tag(&rep_str);
        if let Some(idx) = rep_str.to_ascii_uppercase().find("ACTIONS:") {
            rep_str = rep_str[..idx].trim().to_string();
        }
        let suggested_rules = extract_and_record_rule_suggestions(&mut rep_str, &session_id, emit);
        payload["reply"] = serde_json::json!(rep_str);
        if !suggested_rules.is_empty() {
            payload["suggested_rules"] = serde_json::json!(suggested_rules);
        }
    }
    if let Some(obj) = payload.as_object_mut() {
        obj.insert("duration_ms".to_string(), serde_json::json!(flow_start.elapsed().as_millis() as u64));
        if let Some(d) = obj.get("diff").cloned() {
            if !obj.contains_key("diffs") {
                obj.insert("diffs".to_string(), serde_json::json!([d]));
            }
        }
        let exported_files = crate::exported_files::finalize_turn_exports(&session_id);
        if !exported_files.is_empty() {
            obj.insert("exported_files".to_string(), serde_json::json!(exported_files));
        }
    }
    payload
}

/// Smartly strips enclosing markdown code fences or matching outermost quotes,
/// but NEVER removes interior or trailing quotes that belong to the command itself.
pub fn strip_enclosing_command_quotes(mut s: &str) -> &str {
    s = s.trim();
    // 1. Markdown code block ```bash ... ```
    if s.starts_with("```") {
        if let Some(rest) = s.strip_prefix("```") {
            let rest = rest.trim_start();
            let after_lang = if let Some(newline_pos) = rest.find('\n') {
                let first_line = rest[..newline_pos].trim();
                if !first_line.contains(' ') && (first_line.is_empty() || first_line.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')) {
                    &rest[newline_pos + 1..]
                } else {
                    rest
                }
            } else {
                rest
            };
            if let Some(idx) = after_lang.rfind("```") {
                s = after_lang[..idx].trim();
            } else {
                s = after_lang.trim();
            }
        }
    }
    // 2. Matching single backticks `...`
    if s.starts_with('`') && s.ends_with('`') && s.len() >= 2 {
        s = s[1..s.len() - 1].trim();
    }
    // 2b. Unmatched leading or trailing backticks from markdown
    if s.starts_with('`') && !s[1..].contains('`') {
        s = s[1..].trim();
    }
    if s.ends_with('`') && !s[..s.len() - 1].contains('`') {
        s = s[..s.len() - 1].trim();
    }
    // 3. Matching double quotes "..."
    if s.starts_with('"') && s.ends_with('"') && s.len() >= 2 {
        s = s[1..s.len() - 1].trim();
    }
    // 4. Matching single quotes '...'
    if s.starts_with('\'') && s.ends_with('\'') && s.len() >= 2 {
        s = s[1..s.len() - 1].trim();
    }
    s.trim()
}

async fn resolve_exec_command_args(
    message: &str,
    current_args: &[String],
    session_proj: &str,
    settings: &crate::storage::Settings,
    client: &Client,
) -> Option<String> {
    let raw = message.trim();
    let stripped = raw.strip_prefix("- ").or_else(|| raw.strip_prefix("* ")).unwrap_or(raw).trim();

    // 1. Direct command prefixes in message
    for prefix in ["run_terminal_command:", "run_terminal_command", "run_command:", "run_command", "exec_command:", "exec_command", "run command:", "run command", "run:", "command:"] {
        if let Some(idx) = stripped.to_lowercase().find(prefix) {
            let rest = stripped[idx + prefix.len()..].trim().trim_start_matches(':').trim();
            let cleaned = strip_enclosing_command_quotes(rest);
            let final_cmd = cleaned.trim_matches('`').trim();
            if !final_cmd.is_empty() {
                return Some(final_cmd.to_string());
            }
        }
    }

    // 2. Direct backticked command
    if let Some(start) = raw.find('`') {
        if let Some(end) = raw[start + 1..].find('`') {
            let cand = raw[start + 1..start + 1 + end].trim();
            if !cand.is_empty() {
                return Some(cand.to_string());
            }
        }
    }

    // 3. Direct shell command invocation in message
    for start_word in ["python3 ", "python ", "bash ", "sh ", "node ", "npm ", "cargo ", "pip ", "git "] {
        if let Some(pos) = raw.to_lowercase().find(start_word) {
            let rest = raw[pos..].trim();
            let cleaned = strip_enclosing_command_quotes(rest);
            let cmd_candidate = cleaned.lines().next().unwrap_or("").trim();
            if !cmd_candidate.is_empty() {
                return Some(cmd_candidate.to_string());
            }
        }
    }

    // 4. If current_args has a valid, non-truncated command:
    if let Some(first) = current_args.first() {
        let trimmed = first.trim();
        let is_incomplete = trimmed.is_empty()
            || trimmed == "MISSING"
            || trimmed == "NONE"
            || trimmed == "EMPTY_CONTENT"
            || trimmed == "python3 -c"
            || trimmed == "python -c"
            || trimmed == "bash -c"
            || trimmed == "sh -c"
            || trimmed == "node -e"
            || trimmed.ends_with(" -c")
            || trimmed.ends_with(" -e")
            || trimmed.starts_with("-c \"");
        if !is_incomplete {
            return Some(trimmed.to_string());
        }
    }

    // 4. Query active LLM to resolve command
    if let Some((_, url, auth, model)) = find_active_llm(settings) {
        let proj_path = std::path::Path::new(session_proj);
        let files_summary = if proj_path.exists() {
            crate::projects::scan_workspace_tree(proj_path, 30)
        } else {
            String::new()
        };

        let prompt = format!(
            "Extract or determine the single exact terminal command line to execute for the user request.\nUser request: {}\nProject directory: {}\nExisting files in project:\n{}\n\nCRITICAL RULES:\n1. Strict length limit: Output ONLY the exact single command line (maximum 1 line, under 120 characters).\n2. No markdown backticks, no comments, no explanation.",
            raw, session_proj, files_summary
        );

        let base_sys = "You are a terminal command extractor. Output only the command line string without markdown.";
        let mut body = serde_json::json!({
            "model": model,
            "messages": [
                {"role": "system", "content": base_sys},
                {"role": "user", "content": prompt}
            ],
            "temperature": 0.1,
            "max_tokens": 8192
        });
        crate::model_caps::sanitize_payload_for_model("", &model, &mut body);

        let t0 = std::time::Instant::now();
        if let Ok(resp) = client.post(&url)
            .header("Authorization", auth)
            .header("Content-Type", "application/json")
            .json(&body)
            .send()
            .await
        {
            if let Ok(val) = resp.json::<serde_json::Value>().await {
                if let Some(msgs) = body.get("messages").and_then(|m| m.as_array()) {
                    crate::storage::log_cache_debug("resolve_exec_command_args", &model, &url, msgs, val.get("usage"), t0.elapsed().as_millis() as u64);
                }
                let msg_obj = val.get("choices")
                    .and_then(|c| c.get(0))
                    .and_then(|c0| c0.get("message"));
                if let Some(content) = msg_obj
                    .and_then(|m| m.get("content"))
                    .and_then(|c| c.as_str())
                    .map(|s| s.trim())
                    .filter(|s| !s.is_empty())
                    .or_else(|| {
                        msg_obj
                            .and_then(|m| m.get("reasoning_content"))
                            .and_then(|c| c.as_str())
                            .map(|s| s.trim())
                            .filter(|s| !s.is_empty())
                    })
                {
                    let clean = strip_enclosing_command_quotes(content);
                    let first_line = clean.lines().find(|l| !l.trim().is_empty()).unwrap_or("").trim();
                    if !first_line.is_empty() {
                        return Some(first_line.to_string());
                    }
                }
            }
        }
    }

    // 5. Fallback: check workspace for standard entry files
    let proj_path = std::path::Path::new(session_proj);
    if proj_path.exists() {
        if let Ok(entries) = std::fs::read_dir(proj_path) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                if name.ends_with(".py") && (name == "main.py" || name == "app.py" || name == "test.py") {
                    return Some(format!("python3 {}", name));
                }
            }
        }
    }

    None
}

async fn synthesize_command_reply(
    client: &Client,
    settings: &crate::storage::Settings,
    user_msg: &str,
    cmd_str: &str,
    cmd_out: &str,
    hist_recent: &[String],
    active_project: Option<(&str, &str)>,
) -> Option<String> {
    let (pid, url, auth, model) = find_active_llm(settings)?;
    if url.is_empty() || model.is_empty() {
        return None;
    }

    let lang = settings.resolve_lang(user_msg);
    let is_fa = lang.is_fa();
    let is_dual_mode = crate::providers::has_active_dual_decision_mode(settings);
    let sys_prompt = if is_dual_mode {
        crate::sessions::chat_system_text_light(active_project)
    } else {
        crate::sessions::chat_system_text_with_project(active_project)
    };

    let mut context_block = String::new();
    if !hist_recent.is_empty() {
        context_block.push_str("[Recent Conversation Context]:\n");
        for ln in hist_recent.iter().rev().take(6).rev() {
            context_block.push_str("- ");
            context_block.push_str(ln);
            context_block.push('\n');
        }
        context_block.push('\n');
    }

    let user_content = format!(
        "{}Executed terminal command: {}\nTerminal command output:\n{}\n\n[User Request]:\n{}\n\nPlease formulate your final response to the user fulfilling their request in their language. Explain the command outcome clearly, analyze any diagnostic output or errors, and provide a helpful, actionable answer instead of a raw terminal dump.",
        context_block,
        cmd_str.trim(),
        cmd_out.trim(),
        user_msg.trim()
    );

    let mut body = serde_json::json!({
        "model": model,
        "messages": [
            {"role": "system", "content": sys_prompt},
            {"role": "user", "content": user_content}
        ],
        "temperature": 0.2
    });

    let effort = settings.thinking_effort();
    if effort == "low" {
        body["reasoning_effort"] = serde_json::json!("low");
        if url.contains("openrouter.ai") {
            body["thinking"] = serde_json::json!({"type": "disabled"});
            body["reasoning"] = serde_json::json!({"effort": "low"});
        }
    } else if effort == "high" {
        body["reasoning_effort"] = serde_json::json!("high");
        if url.contains("openrouter.ai") {
            body["thinking"] = serde_json::json!({"type": "enabled"});
            body["reasoning"] = serde_json::json!({"effort": "high"});
        }
    }
    crate::model_caps::sanitize_payload_for_model(&pid, &model, &mut body);

    let mut req = client.post(&url)
        .header("Authorization", auth)
        .header("Content-Type", "application/json");

    if url.contains("openrouter.ai") {
        req = req.header("HTTP-Referer", crate::providers::OR_REF)
                 .header("X-OpenRouter-Title", "Decia")
                 .header("X-Title", "Decia")
                 .header("X-OpenRouter-Categories", "personal-agent");
    }

    let t0 = std::time::Instant::now();
    let fut = req.json(&body).send();
    let resp = tokio::time::timeout(std::time::Duration::from_secs(85), fut).await.ok()?.ok()?;
    if !resp.status().is_success() {
        return None;
    }

    let val = resp.json::<serde_json::Value>().await.ok()?;
    if let Some(msgs) = body.get("messages").and_then(|m| m.as_array()) {
        crate::storage::log_cache_debug("synthesize_exec_command", &model, &url, msgs, val.get("usage"), t0.elapsed().as_millis() as u64);
    }
    let text = val.get("choices")?
        .get(0)?
        .get("message")?
        .get("content")?
        .as_str()?
        .trim();

    if text.is_empty()
        || text.starts_with("ACTIONS:")
        || text.starts_with("tools_search:")
        || text.starts_with("TOOLS_SEARCH:")
        || text.lines().all(|l| l.trim().starts_with("- ") || l.trim().starts_with("ACTIONS:") || l.trim().starts_with("tools_search:"))
    {
        Some(format_command_fallback(user_msg, cmd_str, cmd_out, settings.resolve_lang(user_msg)))
    } else if is_fa && !text.chars().any(|c| ('\u{0600}'..='\u{06FF}').contains(&c)) {
        Some(format_command_fallback(user_msg, cmd_str, cmd_out, crate::i18n::Lang::Fa))
    } else {
        Some(crate::decision::sanitize_user_facing_reply(text))
    }
}

fn format_command_fallback(_user_msg: &str, cmd: &str, out: &str, lang: crate::i18n::Lang) -> String {
    let out_trimmed = out.trim();
    let lower = out_trimmed.to_lowercase();
    let is_err = lower.contains("traceback (most recent call last)")
        || lower.contains("modulenotfounderror")
        || lower.contains("importerror")
        || lower.contains("syntaxerror")
        || lower.contains("command failed")
        || lower.contains("error:")
        || lower.contains("failed to")
        || lower.contains("exit code")
        || lower.contains("runtimewarning");

    if is_err {
        let lines: Vec<&str> = out_trimmed.lines().map(|l| l.trim()).filter(|l| !l.is_empty()).collect();
        let root_cause = lines.iter().rev()
            .find(|l| l.contains("Error:") || l.contains("Error") || l.contains("Exception:") || l.contains("Exception") || l.contains("Warning") || l.contains("failed"))
            .copied()
            .unwrap_or_else(|| lines.last().copied().unwrap_or(out_trimmed));

        let tail = if lines.len() > 6 { lines[lines.len().saturating_sub(6)..].join("\n") } else { out_trimmed.to_string() };
        crate::i18n::cmd_error_fallback(lang, cmd, &tail, root_cause)
    } else {
        crate::i18n::cmd_output_fallback(lang, cmd, out_trimmed)
    }
}


async fn synthesize_read_file_reply(
    client: &Client,
    settings: &crate::storage::Settings,
    user_msg: &str,
    file_path: &str,
    file_content: &str,
    hist_recent: &[String],
    active_project: Option<(&str, &str)>,
) -> Option<String> {
    let (pid, url, auth, model) = find_active_llm(settings)?;
    if url.is_empty() || model.is_empty() {
        return None;
    }

    let lang = settings.resolve_lang(user_msg);
    let is_fa = lang.is_fa();
    let is_dual_mode = crate::providers::has_active_dual_decision_mode(settings);
    let sys_prompt = if is_dual_mode {
        crate::sessions::chat_system_text_light(active_project)
    } else {
        crate::sessions::chat_system_text_with_project(active_project)
    };

    let raw_text = if file_content.starts_with("content of '") || file_content.starts_with("content of ") {
        if let Some(idx) = file_content.find(":\n") {
            &file_content[idx + 2..]
        } else {
            file_content
        }
    } else {
        file_content
    };

    let mut numbered_content = String::new();
    for (i, line) in raw_text.lines().take(300).enumerate() {
        if numbered_content.len() > 14000 {
            numbered_content.push_str("... (truncated for brevity)\n");
            break;
        }
        numbered_content.push_str(&format!("{:4}: {}\n", i + 1, line));
    }

    let mut context_block = String::new();
    if !hist_recent.is_empty() {
        context_block.push_str("[Recent Conversation Context]:\n");
        for ln in hist_recent.iter().rev().take(6).rev() {
            context_block.push_str("- ");
            context_block.push_str(ln);
            context_block.push('\n');
        }
        context_block.push('\n');
    }

    let user_content = format!(
        "{}File inspected: {}\nFile content (with line numbers):\n{}\n\n[User Request]:\n{}\n\nPlease formulate your final response to the user answering their question in their language. CRITICAL: Formulate ONLY a direct, natural explanation. Do NOT output tools_search or ACTIONS under any circumstances.",
        context_block,
        file_path.trim(),
        numbered_content.trim(),
        user_msg.trim()
    );

    let mut body = serde_json::json!({
        "model": model,
        "messages": [
            {"role": "system", "content": sys_prompt},
            {"role": "user", "content": user_content}
        ],
        "temperature": 0.2
    });

    let effort = settings.thinking_effort();
    if effort == "low" {
        body["reasoning_effort"] = serde_json::json!("low");
        if url.contains("openrouter.ai") {
            body["thinking"] = serde_json::json!({"type": "disabled"});
            body["reasoning"] = serde_json::json!({"effort": "low"});
        }
    } else if effort == "high" {
        body["reasoning_effort"] = serde_json::json!("high");
        if url.contains("openrouter.ai") {
            body["thinking"] = serde_json::json!({"type": "enabled"});
            body["reasoning"] = serde_json::json!({"effort": "high"});
        }
    }
    crate::model_caps::sanitize_payload_for_model(&pid, &model, &mut body);

    let mut req = client.post(&url)
        .header("Authorization", auth)
        .header("Content-Type", "application/json");

    if url.contains("openrouter.ai") {
        req = req.header("HTTP-Referer", crate::providers::OR_REF)
                 .header("X-OpenRouter-Title", "Decia")
                 .header("X-Title", "Decia")
                 .header("X-OpenRouter-Categories", "personal-agent");
    }

    let t0 = std::time::Instant::now();
    let fut = req.json(&body).send();
    let resp = tokio::time::timeout(std::time::Duration::from_secs(85), fut).await.ok()?.ok()?;
    if !resp.status().is_success() {
        return None;
    }

    let val = resp.json::<serde_json::Value>().await.ok()?;
    if let Some(msgs) = body.get("messages").and_then(|m| m.as_array()) {
        crate::storage::log_cache_debug("synthesize_read_file", &model, &url, msgs, val.get("usage"), t0.elapsed().as_millis() as u64);
    }
    let text = val.get("choices")?
        .get(0)?
        .get("message")?
        .get("content")?
        .as_str()?
        .trim();

    if text.is_empty()
        || text.starts_with("tools_search:")
        || text.starts_with("TOOLS_SEARCH:")
        || text.starts_with("ACTIONS:")
        || text.lines().all(|l| l.trim().starts_with("- ") || l.trim().starts_with("ACTIONS:") || l.trim().starts_with("tools_search:"))
    {
        None
    } else if is_fa && !text.chars().any(|c| ('\u{0600}'..='\u{06FF}').contains(&c)) {
        None
    } else {
        Some(crate::decision::sanitize_user_facing_reply(text))
    }
}

pub fn clean_search_query_fallback(msg: &str) -> String {
    let clean = msg.trim()
        .trim_matches(|c: char| c == '؟' || c == '?' || c == '.' || c == '!' || c == ':' || c == '"' || c == '\'');
    let mut words: Vec<&str> = clean.split_whitespace().collect();

    // Strip common leading polite frames/question words safely from the beginning of the sentence only
    while !words.is_empty() {
        let first = words[0].to_lowercase();
        let is_lead = matches!(
            first.as_str(),
            "میتونی" | "می‌تونی" | "میشه" | "لطفا" | "لطفاً" | "لطفاٌ" | "بی‌زحمت"
            | "can" | "could" | "please" | "would" | "you"
        );
        if is_lead {
            words.remove(0);
        } else {
            break;
        }
    }

    if words.is_empty() {
        msg.trim().to_string()
    } else {
        words.join(" ")
    }
}

pub async fn resolve_web_search_query(
    client: &Client,
    settings: &crate::storage::Settings,
    proposed_query: &str,
    user_msg: &str,
    hist_recent: &[String],
    active_project: Option<(&str, &str)>,
) -> String {
    let clean_prop = proposed_query.trim().trim_matches(|c: char| c == '`' || c == '"' || c == '\'').trim();
    if !clean_prop.is_empty() && clean_prop != "MISSING" && clean_prop != "EMPTY_CONTENT" {
        return clean_prop.to_string();
    }

    // Use active LLM to cleanly extract 2-6 search keywords from the natural language request and recent context
    if let Some((_pid, url, auth, model)) = find_active_llm(settings) {
        let is_dual_mode = crate::providers::has_active_dual_decision_mode(settings);
        let base_sys = if is_dual_mode {
            crate::sessions::chat_system_text_light(active_project)
        } else {
            crate::sessions::chat_system_text_with_project(active_project)
        };
        let mut search_prompt = String::new();
        if !hist_recent.is_empty() {
            search_prompt.push_str("Recent conversation context:\n");
            for ln in hist_recent.iter().rev().take(4).rev() {
                search_prompt.push_str("- ");
                search_prompt.push_str(ln);
                search_prompt.push('\n');
            }
            search_prompt.push('\n');
        }
        search_prompt.push_str(&format!(
            "User Request: {}\n\nExtract 2 to 6 concise, highly relevant search keywords for a web search engine for this request. If the user refers to previous topics, research, or pronouns (e.g. 'همین تحقیق', 'این موضوع', 'این اطلاعات', 'that research'), resolve them to the actual topic from the conversation context.\n\nCRITICAL RULES:\n1. Strict length limit: Output ONLY the concise search query string (maximum 1 line, under 60 characters).\n2. No quotes, explanations, markdown, or extra punctuation.",
            user_msg.trim()
        ));
        let body = serde_json::json!({
            "model": model,
            "messages": [
                {
                    "role": "system",
                    "content": base_sys
                },
                {
                    "role": "user",
                    "content": search_prompt
                }
            ],
            "max_tokens": 8192
        });

        let mut req = client.post(&url)
            .header("Authorization", &auth)
            .header("Content-Type", "application/json");

        if url.contains("openrouter.ai") {
            req = req.header("HTTP-Referer", crate::providers::OR_REF)
                     .header("X-OpenRouter-Title", "Decia")
                     .header("X-Title", "Decia")
                     .header("X-OpenRouter-Categories", "personal-agent");
        }

        let t0 = std::time::Instant::now();
        if let Ok(Ok(resp)) = tokio::time::timeout(std::time::Duration::from_secs(25), req.json(&body).send()).await {
            if resp.status().is_success() {
                if let Ok(v) = resp.json::<serde_json::Value>().await {
                    if let Some(msgs) = body.get("messages").and_then(|m| m.as_array()) {
                        crate::storage::log_cache_debug("resolve_web_search_query", &model, &url, msgs, v.get("usage"), t0.elapsed().as_millis() as u64);
                    }
                    let msg_obj = v.get("choices")
                        .and_then(|c| c.get(0))
                        .and_then(|m| m.get("message"));
                    let text = msg_obj
                        .and_then(|m| m.get("content"))
                        .and_then(|c| c.as_str())
                        .map(|s| s.trim())
                        .filter(|s| !s.is_empty())
                        .or_else(|| {
                            msg_obj
                                .and_then(|m| m.get("reasoning_content"))
                                .and_then(|c| c.as_str())
                                .map(|s| s.trim())
                                .filter(|s| !s.is_empty())
                        })
                        .map(|s| s.trim().trim_matches(|c: char| c == '"' || c == '\'' || c == '`').trim().to_string())
                        .filter(|s| !s.is_empty());
                    if let Some(q) = text {
                        return q;
                    }
                }
            }
        }
    }

    clean_search_query_fallback(user_msg)
}

pub fn format_web_search_fallback(_user_msg: &str, query: &str, search_results: &str, lang: crate::i18n::Lang) -> String {
    let mut clean_res = search_results.trim().to_string();
    if clean_res.starts_with("### Web Search Results for") {
        if let Some(pos) = clean_res.find("\n\n") {
            clean_res = clean_res[pos + 2..].trim().to_string();
        }
    }

    crate::i18n::web_search_fallback(lang, query, &clean_res)
}

async fn synthesize_tool_error_reply(
    client: &Client,
    settings: &crate::storage::Settings,
    user_msg: &str,
    tool_name: &str,
    args: &[String],
    error_text: &str,
    active_project: Option<(&str, &str)>,
    hist_recent: &[String],
) -> Option<String> {
    if tool_name == "run_terminal_command" || tool_name == "exec_command" || tool_name == "run_command" {
        let cmd_str = args.first().map(|s| s.as_str()).unwrap_or("");
        return synthesize_command_reply(client, settings, user_msg, cmd_str, error_text, hist_recent, active_project).await;
    }
    if tool_name == "web_search" || tool_name == "web_fetch" {
        let target_str = args.first().map(|s| s.as_str()).unwrap_or("");
        let err_context = format!("Could not reach or retrieve content from '{}': {}. The target website or domain does not exist or is unreachable.", target_str, error_text);
        return synthesize_web_search_reply(client, settings, user_msg, target_str, &err_context, hist_recent, active_project).await;
    }

    let (_, url, auth, model) = find_active_llm(settings)?;
    if url.is_empty() || model.is_empty() {
        return None;
    }

    let lang = settings.resolve_lang(user_msg);
    let is_fa = lang.is_fa();
    let is_dual_mode = crate::providers::has_active_dual_decision_mode(settings);
    let sys_prompt = if is_dual_mode {
        crate::sessions::chat_system_text_light(active_project)
    } else {
        crate::sessions::chat_system_text_with_project(active_project)
    };

    let args_summary = args.join(", ");
    let mut user_content = format!(
        "Tool executed: {}\nArguments: {}\nError / Observation details:\n{}\n\n[User Request]:\n{}",
        tool_name.trim(),
        args_summary.trim(),
        error_text.trim(),
        user_msg.trim()
    );

    if let Some((pname, ppath)) = active_project {
        if !ppath.is_empty() {
            user_content.push_str(&format!("\n\n[Active Project: '{}']", pname));
        }
    }
    user_content.push_str("\n\nPlease formulate your final response to the user explaining what happened and the root cause in their language. CRITICAL: Formulate ONLY a direct, natural explanation. Do NOT output tools_search or ACTIONS.");

    let mut body = serde_json::json!({
        "model": model,
        "messages": [
            {"role": "system", "content": sys_prompt},
            {"role": "user", "content": user_content}
        ],
        "temperature": 0.2
    });

    let effort = settings.thinking_effort();
    if effort == "low" {
        body["reasoning_effort"] = serde_json::json!("low");
        if url.contains("openrouter.ai") {
            body["thinking"] = serde_json::json!({"type": "disabled"});
            body["reasoning"] = serde_json::json!({"effort": "low"});
        }
    } else if effort == "high" {
        body["reasoning_effort"] = serde_json::json!("high");
        if url.contains("openrouter.ai") {
            body["thinking"] = serde_json::json!({"type": "enabled"});
            body["reasoning"] = serde_json::json!({"effort": "high"});
        }
    }
    crate::model_caps::sanitize_payload_for_model("", &model, &mut body);

    let mut req = client.post(&url)
        .header("Authorization", auth)
        .header("Content-Type", "application/json");

    if url.contains("openrouter.ai") {
        req = req.header("HTTP-Referer", crate::providers::OR_REF)
                 .header("X-OpenRouter-Title", "Decia")
                 .header("X-Title", "Decia")
                 .header("X-OpenRouter-Categories", "personal-agent");
    }

    let t0 = std::time::Instant::now();
    let fut = req.json(&body).send();
    let resp = tokio::time::timeout(std::time::Duration::from_secs(30), fut).await.ok()?.ok()?;
    if !resp.status().is_success() {
        return None;
    }

    let val = resp.json::<serde_json::Value>().await.ok()?;
    if let Some(msgs) = body.get("messages").and_then(|m| m.as_array()) {
        crate::storage::log_cache_debug("synthesize_read_file", &model, &url, msgs, val.get("usage"), t0.elapsed().as_millis() as u64);
    }
    let text = val.get("choices")?
        .get(0)?
        .get("message")?
        .get("content")?
        .as_str()?
        .trim();

    if text.is_empty()
        || text.starts_with("tools_search:")
        || text.starts_with("TOOLS_SEARCH:")
        || text.starts_with("ACTIONS:")
        || text.lines().all(|l| l.trim().starts_with("- ") || l.trim().starts_with("ACTIONS:") || l.trim().starts_with("tools_search:"))
    {
        None
    } else if is_fa && !text.chars().any(|c| ('\u{0600}'..='\u{06FF}').contains(&c)) {
        None
    } else {
        Some(crate::decision::sanitize_user_facing_reply(text))
    }
}

fn format_tool_error_fallback(tool: &str, args: &[String], err_text: &str, lang: crate::i18n::Lang) -> String {
    let clean_err = err_text.lines()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty() && !l.starts_with("Operation '") && !l.starts_with("Notice:") && !l.starts_with("Traceback") && !l.starts_with("File "))
        .last()
        .unwrap_or_else(|| err_text.trim());
    let target = args.first().map(|s| s.as_str()).unwrap_or("");
    crate::i18n::tool_error_fallback(lang, tool, target, clean_err)
}

async fn resolve_manage_automation_args(
    message: &str,
    current_args: &[String],
    settings: &crate::storage::Settings,
    client: &Client,
) -> Option<Vec<String>> {
    let normalized: String = message.chars().map(|c| match c {
        '۰' | '٠' => '0',
        '۱' | '١' => '1',
        '۲' | '٢' => '2',
        '۳' | '٣' => '3',
        '۴' | '٤' => '4',
        '۵' | '٥' => '5',
        '۶' | '٦' => '6',
        '۷' | '٧' => '7',
        '۸' | '٨' => '8',
        '۹' | '٩' => '9',
        _ => c,
    }).collect();
    let lower = normalized.to_lowercase();

    if lower.contains("لیست") || lower.contains("نشان بده") || lower.contains("فهرست") || lower.contains("list") || lower.contains("show") {
        return Some(vec!["list".to_string()]);
    }
    if lower.contains("حذف") || lower.contains("پاک") || lower.contains("delete") || lower.contains("remove") {
        let target = current_args.get(1).cloned().unwrap_or_else(|| {
            message.split_whitespace().find(|w| w.starts_with("auto_")).unwrap_or("").to_string()
        });
        return Some(vec!["delete".to_string(), target]);
    }
    if lower.contains("توقف") || lower.contains("متوقف") || lower.contains("غیرفعال") || lower.contains("pause") || lower.contains("stop") || lower.contains("toggle") {
        let target = current_args.get(1).cloned().unwrap_or_else(|| {
            message.split_whitespace().find(|w| w.starts_with("auto_")).unwrap_or("").to_string()
        });
        return Some(vec!["toggle".to_string(), target]);
    }

    // Default action is CREATE
    // First try LLM query to parse high quality parameters
    if let Some((_, url, auth, model)) = find_active_llm(settings) {
        let prompt_sys = format!(
            r#"You extract parameters to schedule an automation loop for an AI agent in a chat session.
User request: "{message}"

Schema to return:
{{
  "name": "<concise title in Persian, e.g. ویرایش کد یا شمارش>",
  "interval_mins": <integer >= 5, e.g. 10>,
  "prompt": "<the EXACT imperative task to execute on each run without any scheduling phrasing, e.g. کد قبل رو ویرایش کن طوریکه در کنار سن اسم کاربر هم بپرسه>",
  "max_runs": <integer or null if recurring>
}}

CRITICAL RULES FOR "prompt":
- The prompt is what the AI agent will receive in the session to execute.
- Do NOT include scheduling conditions in "prompt" (do NOT include "بعد از ۱۰ دقیقه", "فقط یکبار", "هنگام اجراش", "اتومیشن درست کن").
- If the user asks to edit the code: extract the exact editing instruction as a direct command (e.g. "کد قبل رو ویرایش کن طوریکه در کنار سن اسم کاربر هم بپرسه").
- If the user says "یکبار فقط" or "فقط یکبار" or "یک بار", "max_runs" MUST be 1.

Return ONLY the raw JSON object."#
        );

        let effort = settings.thinking_effort();
        let mut body = serde_json::json!({
            "model": model,
            "messages": [
                {"role": "user", "content": prompt_sys}
            ],
            "temperature": 0.1,
            "max_tokens": settings.response_max_tokens()
        });
        if effort == "low" {
            body["reasoning_effort"] = serde_json::json!("low");
            if url.contains("openrouter.ai") {
                body["thinking"] = serde_json::json!({"type": "disabled"});
                body["reasoning"] = serde_json::json!({"effort": "low"});
            }
        } else if effort == "high" {
            body["reasoning_effort"] = serde_json::json!("high");
            if url.contains("openrouter.ai") {
                body["thinking"] = serde_json::json!({"type": "enabled"});
                body["reasoning"] = serde_json::json!({"effort": "high"});
            }
        }
        crate::model_caps::sanitize_payload_for_model("", &model, &mut body);

        let mut req = client.post(&url)
            .header("Authorization", auth.clone())
            .header("Content-Type", "application/json");
        if url.contains("openrouter.ai") {
            req = req.header("HTTP-Referer", crate::providers::OR_REF)
                     .header("X-OpenRouter-Title", "Decia")
                     .header("X-Title", "Decia");
        }
        let resp_result = req.json(&body)
            .send()
            .await;

        let resp_opt = match resp_result {
            Ok(r) if r.status().is_success() => Some(r),
            Ok(r) if r.status().as_u16() == 400 => {
                if let Some(obj) = body.as_object_mut() {
                    obj.remove("reasoning_effort");
                    obj.remove("reasoning");
                    obj.remove("thinking");
                }
                let mut rreq = client.post(&url)
                    .header("Authorization", auth)
                    .header("Content-Type", "application/json");
                if url.contains("openrouter.ai") {
                    rreq = rreq.header("HTTP-Referer", crate::providers::OR_REF)
                               .header("X-OpenRouter-Title", "Decia")
                               .header("X-Title", "Decia");
                }
                rreq.json(&body)
                    .send()
                    .await
                    .ok()
                    .filter(|r| r.status().is_success())
            }
            _ => None,
        };

        if let Some(resp) = resp_opt {
            if let Ok(val) = resp.json::<serde_json::Value>().await {
                let msg = val.get("choices")
                    .and_then(|c| c.get(0))
                    .and_then(|c0| c0.get("message"));
                let raw_content = msg.and_then(|m| m.get("content")).and_then(|s| s.as_str()).unwrap_or("");
                let raw_reasoning = msg.and_then(|m| m.get("reasoning_content")).and_then(|s| s.as_str()).unwrap_or("");
                let combined = if !raw_content.is_empty() { raw_content } else { raw_reasoning };

                if let (Some(s_idx), Some(e_idx)) = (combined.find('{'), combined.rfind('}')) {
                    if s_idx < e_idx {
                        if let Ok(parsed) = serde_json::from_str::<serde_json::Value>(&combined[s_idx..=e_idx]) {
                            let name = parsed.get("name").and_then(|n| n.as_str()).unwrap_or("Auto Task").to_string();
                            let mins = parsed.get("interval_mins").and_then(|i| i.as_u64()).unwrap_or(10).max(5);
                            let mut p = parsed.get("prompt").and_then(|p| p.as_str()).unwrap_or("").to_string();
                            if p.is_empty() { p = message.to_string(); }
                            let max_runs = parsed.get("max_runs").and_then(|m| m.as_u64()).map(|m| m.to_string()).unwrap_or_default();

                            return Some(vec![
                                "create".to_string(),
                                name,
                                mins.to_string(),
                                p,
                                max_runs,
                            ]);
                        }
                    }
                }
            }
        }
    }

    // Heuristic Fallback
    let mut interval_mins: u64 = 10;
    // Check digits followed by minute/hour
    for word in lower.split(|c: char| !c.is_alphanumeric() && c != '_') {
        if let Ok(num) = word.parse::<u64>() {
            if num >= 1 && num <= 10000 {
                if lower.contains(&format!("{} دقیقه", num)) || lower.contains(&format!("{}دقیقه", num)) || lower.contains(&format!("{}min", num)) || lower.contains(&format!("{} min", num)) {
                    interval_mins = num.max(5);
                    break;
                } else if lower.contains(&format!("{} ساعت", num)) || lower.contains(&format!("{}ساعت", num)) || lower.contains(&format!("{}hour", num)) || lower.contains(&format!("{} hour", num)) {
                    interval_mins = num * 60;
                    break;
                }
            }
        }
    }
    // Persian number words fallback
    if interval_mins == 10 && !lower.contains("10 دقیقه") && !lower.contains("ده دقیقه") {
        let num_words = [
            ("پنج", 5), ("شش", 6), ("هفت", 7), ("هشت", 8), ("نه", 9), ("ده", 10),
            ("پانزده", 15), ("بیست", 20), ("سی", 30), ("چهل", 40), ("پنجاه", 50), ("شصت", 60)
        ];
        for (w, val) in num_words {
            if lower.contains(&format!("{} دقیقه", w)) {
                interval_mins = val;
                break;
            }
        }
    }

    // Extract max_runs
    let mut max_runs_str = String::new();
    let once_keywords = [
        "یکبار فقط", "فقط یکبار", "یک بار فقط", "فقط یک بار",
        "تنها یکبار", "تنها یک بار", "یکبار اجرا", "یک بار اجرا",
        "فقط ۱ بار", "۱ بار فقط", "فقط 1 بار", "1 بار فقط",
        "just once", "only once", "run once"
    ];
    if once_keywords.iter().any(|k| lower.contains(k)) {
        max_runs_str = "1".to_string();
    } else {
        for word in lower.split(|c: char| !c.is_alphanumeric()) {
            if let Ok(num) = word.parse::<u64>() {
                if num > 0 && num <= 1000 {
                    if lower.contains(&format!("{} بار", num)) || lower.contains(&format!("{}بار", num)) || lower.contains(&format!("{} times", num)) || lower.contains(&format!("{} run", num)) {
                        max_runs_str = num.to_string();
                        break;
                    }
                }
            }
        }
        if max_runs_str.is_empty() {
            let times_words = [("یک", 1), ("دو", 2), ("سه", 3), ("چهار", 4), ("پنج", 5), ("شش", 6), ("هفت", 7), ("هشت", 8), ("نه", 9), ("ده", 10)];
            for (w, val) in times_words {
                if lower.contains(&format!("حداکثر {} بار", w)) || lower.contains(&format!("تا {} بار", w)) {
                    max_runs_str = val.to_string();
                    break;
                }
            }
        }
    }

    // Extract core task prompt
    let exec_markers = [
        "هنگام اجراش ", "هنگام اجرا ", "موقع اجراش ", "موقع اجرا ",
        "وقتی اجرا شد ", "در زمان اجرا ", "سر زمانش ", "سر تایم ",
        "اجرا بشه و ", "اجرا شود و "
    ];
    let mut candidate_prompt = String::new();
    for marker in exec_markers {
        if let Some(pos) = lower.find(marker) {
            candidate_prompt = lower[pos + marker.len()..].to_string();
            break;
        }
    }
    if candidate_prompt.is_empty() {
        if let Some(pos) = lower.find(" که ") {
            candidate_prompt = lower[pos + 5..].to_string();
        } else {
            candidate_prompt = lower.clone();
        }
    }

    let remove_phrases = [
        format!("بعد از {} دقیقه", interval_mins),
        format!("بعد از {} ساعت", interval_mins / 60),
        format!("هر {} دقیقه", interval_mins),
        format!("هر {} ساعت", interval_mins / 60),
        "فقط اجرا بشه".to_string(), "اجرا بشه".to_string(),
        "فقط اجرا شود".to_string(), "اجرا شود".to_string(),
        "یکبار فقط".to_string(), "فقط یکبار".to_string(),
        "یک بار فقط".to_string(), "فقط یک بار".to_string(),
        "یکبار".to_string(), "یک بار".to_string(),
        "اینکارو انجام بده".to_string(), "انجام بده".to_string(),
        "اینکارو بکن".to_string(),
        format!("تا حداکثر {} بار", max_runs_str),
        format!("حداکثر {} بار", max_runs_str),
        format!("{} بار", max_runs_str),
    ];
    for pat in remove_phrases {
        if !pat.trim().is_empty() {
            candidate_prompt = candidate_prompt.replace(&pat, "");
        }
    }

    let mut clean_prompt = candidate_prompt.trim()
        .trim_matches(|c: char| c == ',' || c == '.' || c == '؛' || c == '،' || c == '-' || c == ' ')
        .to_string();
    if clean_prompt.starts_with("و ") {
        clean_prompt = clean_prompt[2..].trim().to_string();
    }
    if clean_prompt.starts_with("که ") {
        clean_prompt = clean_prompt[3..].trim().to_string();
    }

    let verb_fixes = [
        ("ویرایش کنه", "ویرایش کن"),
        ("ویرایش کند", "ویرایش کن"),
        ("شمارش کنه", "شمارش کن"),
        ("شمارش کند", "شمارش کن"),
        ("بررسی کنه", "بررسی کن"),
        ("بررسی کند", "بررسی کن"),
        ("بپرسه", "بپرس"),
        ("بپرسد", "بپرس"),
        ("بکنه", "بکن"),
        ("بکند", "بکن"),
        ("بفرسته", "بفرست"),
        ("بفرستد", "بفرست"),
        ("بسازه", "بساز"),
        ("بسازد", "بساز"),
    ];
    for (from, to) in verb_fixes {
        if clean_prompt.ends_with(from) {
            let len = clean_prompt.len() - from.len();
            clean_prompt.truncate(len);
            clean_prompt.push_str(to);
            break;
        }
    }
    if clean_prompt.is_empty() {
        clean_prompt = message.to_string();
    }

    let auto_name = if lower.contains("شمارش") {
        "شمارش".to_string()
    } else if lower.contains("ویرایش") {
        "ویرایش کد".to_string()
    } else if lower.contains("چک") || lower.contains("بررسی") || lower.contains("پایش") {
        "بررسی وضعیت".to_string()
    } else {
        "Auto Loop".to_string()
    };

    Some(vec![
        "create".to_string(),
        auto_name,
        interval_mins.to_string(),
        clean_prompt,
        max_runs_str,
    ])
}

async fn run_decision_consult(
    state_str: &str,
    instructions: &str,
    criteria_raw: &str,
) -> Result<String, String> {
    let settings = read_settings();
    let engines = crate::providers::find_active_decision_engines(&settings);
    let Some(eng) = engines.first() else {
        return Err("No active Decision model configured in Settings → Providers.".to_string());
    };
    let instr = instructions.trim();
    if instr.is_empty() {
        return Err("`instructions` is required for decision tool.".to_string());
    }
    let state_json = serde_json::json!({ "content": state_str.trim() });
    let criteria_obj = if criteria_raw.trim().is_empty() {
        None
    } else {
        serde_json::from_str::<serde_json::Value>(criteria_raw)
            .ok()
            .and_then(|v| v.as_object().cloned())
            .filter(|m| !m.is_empty())
    };
    let questions_json = if let Some(criteria) = criteria_obj {
        serde_json::json!({
            "q": {
                "type": "choice",
                "instructions": instr,
                "criteria": criteria
            }
        })
    } else {
        serde_json::json!({
            "q": {
                "type": "noul",
                "instructions": instr
            }
        })
    };
    let client = crate::storage::create_http_client();
    let resp = crate::decision::decide_once(&client, eng, &state_json, &questions_json).await?;
    let ans = resp
        .pointer("/answers/q")
        .or_else(|| resp.get("q"));
    if let Some(choice) = crate::decision::extract_choice(&resp, "q") {
        let conf_pct = ans
            .and_then(|a| a.get("confidence").and_then(|v| v.as_f64()))
            .map(|c| if c <= 1.0 { (c * 100.0).round() } else { c.round() });
        return Ok(match conf_pct {
            Some(pct) => format!("choice={} ({}%)", choice, pct as i64),
            None => format!("choice={}", choice),
        });
    }
    if let Some(noul) = ans.and_then(|a| a.get("noul").and_then(|v| v.as_f64())) {
        let pct = if noul <= 1.0 { (noul * 100.0).round() } else { noul.round() } as i64;
        let label = if pct >= 50 { "yes" } else { "no" };
        return Ok(format!("{} ({}%)", label, pct));
    }
    let fallback_raw = ans.unwrap_or(&resp).to_string();
    let compact: String = fallback_raw.chars().take(120).collect();
    Ok(compact)
}

async fn run_advisor_initial_plan(
    raw_user_message: &str,
    user_context_prompt: &str,
    _system_context: &str,
    _session_id: &str,
    settings: &crate::storage::Settings,
    uses_so_far: &mut usize,
    emit: &mut impl FnMut(serde_json::Value),
) -> Result<String, String> {
    let max_uses = settings.advisor_max_uses();
    if *uses_so_far >= max_uses {
        return Err("Advisor limit reached".to_string());
    }
    let Some((pid, url, auth, model)) = crate::providers::find_active_advisor(settings) else {
        return Err("No active Advisor model configured.".to_string());
    };
    *uses_so_far += 1;
    let q_short: String = raw_user_message.trim().chars().take(120).collect();
    emit(serde_json::json!({
        "ev": "advisor_start",
        "question": q_short,
        "use_num": *uses_so_far,
        "max_uses": max_uses,
        "model": model
    }));

    let user_prompt = format!(
        "[User Request & Context]:\n{}\n\nReturn a concise high-level roadmap (ordered steps and key considerations only; no tool list or code). Keep your entire reply under 250 words. Do NOT address the end user directly.",
        user_context_prompt
    );

    let mut body = serde_json::json!({
        "model": model,
        "messages": [
            {
                "role": "system",
                "content": "You are a senior strategic Advisor giving a brief, high-level roadmap before a fast Executor LLM starts. Return only ordered steps and key decisions/edge cases — no tool schemas or tool calls. Keep your reply concise and under 250 words. Note: the Executor can consult you again mid-task if needed. Never address the end user directly."
            },
            { "role": "user", "content": user_prompt }
        ],
        "temperature": 0.2,
        "max_tokens": settings.response_max_tokens().min(8192)
    });
    crate::model_caps::sanitize_payload_for_model(&pid, &model, &mut body);

    let client = crate::storage::create_http_client();
    let mut req = client
        .post(&url)
        .header("Authorization", auth)
        .header("Content-Type", "application/json");
    if url.contains("openrouter.ai") {
        req = req
            .header("HTTP-Referer", crate::providers::OR_REF)
            .header("X-OpenRouter-Title", "Decia")
            .header("X-Title", "Decia");
    }

    match tokio::time::timeout(std::time::Duration::from_secs(180), req.json(&body).send()).await {
        Ok(Ok(r)) if r.status().is_success() => {
            let v = r.json::<serde_json::Value>().await.unwrap_or_default();
            let raw = v
                .pointer("/choices/0/message/content")
                .and_then(|c| c.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            let cleaned = strip_think_tags(&raw);
            emit(serde_json::json!({
                "ev": "advisor_done",
                "ok": true,
                "model": model,
                "use_num": *uses_so_far,
                "max_uses": max_uses,
                "summary": cleaned
            }));
            if cleaned.is_empty() {
                Ok(String::new())
            } else {
                Ok(format!("[Advisor Initial Roadmap ({}/{})]:\n{}", *uses_so_far, max_uses, cleaned))
            }
        }
        Ok(Ok(r)) => {
            let st = r.status().as_u16();
            emit(serde_json::json!({
                "ev": "advisor_done",
                "ok": false,
                "model": model,
                "use_num": *uses_so_far,
                "max_uses": max_uses,
                "summary": format!("HTTP {}", st)
            }));
            Err(format!("Advisor initial plan failed with HTTP {}", st))
        }
        Ok(Err(e)) => {
            let msg = format!("network error: {}", e);
            emit(serde_json::json!({
                "ev": "advisor_done",
                "ok": false,
                "model": model,
                "use_num": *uses_so_far,
                "max_uses": max_uses,
                "summary": msg.clone()
            }));
            Err(format!("Advisor initial plan failed: {}", msg))
        }
        Err(_) => {
            emit(serde_json::json!({
                "ev": "advisor_done",
                "ok": false,
                "model": model,
                "use_num": *uses_so_far,
                "max_uses": max_uses,
                "summary": "timeout (180s)"
            }));
            Err("Advisor initial plan timed out (180s)".to_string())
        }
    }
}

async fn run_advisor_consult(
    question: &str,
    session_id: &str,
    uses_so_far: &mut usize,
    emit: &mut impl FnMut(serde_json::Value),
) -> Result<String, String> {
    let settings = read_settings();
    let max_uses = settings.advisor_max_uses();
    if *uses_so_far >= max_uses {
        return Ok(format!(
            "Advisor consultation limit ({}/{}) reached for this turn. Proceed using your own judgment.",
            *uses_so_far, max_uses
        ));
    }
    let Some((pid, url, auth, model)) = crate::providers::find_active_advisor(&settings) else {
        return Err("No active Advisor model configured in Settings → Providers.".to_string());
    };
    if crate::providers::find_active_llm(&settings).is_none() {
        return Err("At least one active Chat LLM is required to use Advisor.".to_string());
    }

    *uses_so_far += 1;
    let q_clean = question.trim();
    let q_short: String = q_clean.chars().take(120).collect();
    emit(serde_json::json!({
        "ev": "advisor_start",
        "question": q_short,
        "use_num": *uses_so_far,
        "max_uses": max_uses,
        "model": model
    }));

    let hist = crate::sessions::session_context(session_id, q_clean);
    let hist_tail: String = hist.iter().rev().take(6).cloned().collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("\n");
    let user_prompt = if hist_tail.is_empty() {
        format!("Executor Consultation Question:\n{}", q_clean)
    } else {
        format!("Recent Session Context:\n{}\n\nExecutor Consultation Question:\n{}", hist_tail, q_clean)
    };

    let mut body = serde_json::json!({
        "model": model,
        "messages": [
            {
                "role": "system",
                "content": "You are a senior strategic Advisor model. The fast Executor consulted you mid-task for guidance on a blocker or complex decision. Give brief, focused advice under 200 words. Never output tool-call syntax or address the end user directly."
            },
            { "role": "user", "content": user_prompt }
        ],
        "temperature": 0.2,
        "max_tokens": settings.response_max_tokens()
    });
    crate::model_caps::sanitize_payload_for_model(&pid, &model, &mut body);

    let client = crate::storage::create_http_client();
    let mut req = client
        .post(&url)
        .header("Authorization", auth)
        .header("Content-Type", "application/json");
    if url.contains("openrouter.ai") {
        req = req
            .header("HTTP-Referer", crate::providers::OR_REF)
            .header("X-OpenRouter-Title", "Decia")
            .header("X-Title", "Decia");
    }

    match tokio::time::timeout(std::time::Duration::from_secs(180), req.json(&body).send()).await {
        Ok(Ok(r)) if r.status().is_success() => {
            let v = r.json::<serde_json::Value>().await.unwrap_or_default();
            let raw = v
                .pointer("/choices/0/message/content")
                .and_then(|c| c.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            let cleaned = strip_think_tags(&raw);
            emit(serde_json::json!({
                "ev": "advisor_done",
                "ok": true,
                "model": model,
                "use_num": *uses_so_far,
                "max_uses": max_uses,
                "summary": cleaned
            }));
            if cleaned.is_empty() {
                Ok("Advisor returned an empty response; proceed with best judgment.".to_string())
            } else {
                Ok(format!("Advisor Guidance ({}/{}):\n{}", *uses_so_far, max_uses, cleaned))
            }
        }
        Ok(Ok(r)) => {
            let st = r.status().as_u16();
            emit(serde_json::json!({
                "ev": "advisor_done",
                "ok": false,
                "model": model,
                "use_num": *uses_so_far,
                "max_uses": max_uses,
                "summary": format!("HTTP {}", st)
            }));
            Err(format!("Advisor request failed with HTTP {}", st))
        }
        _ => {
            emit(serde_json::json!({
                "ev": "advisor_done",
                "ok": false,
                "model": model,
                "use_num": *uses_so_far,
                "max_uses": max_uses,
                "summary": "timeout/network error"
            }));
            Err("Advisor request timed out or failed".to_string())
        }
    }
}

pub async fn run_agent_flow_once(
    message: String,
    orig_user_msg: Option<String>,
    emit: &mut impl FnMut(serde_json::Value),
    cancel: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    preclear_skip: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    allow_rewire: bool,
    session_id: String,
    images: &[String],
    is_substep: bool,
    decision_fb: Option<std::sync::Arc<TurnDecisionFallback>>,
) -> serde_json::Value {
    let cancelled = || cancel.as_ref().map_or(false, |c| c.load(std::sync::atomic::Ordering::Relaxed));
    let skipped = || preclear_skip.as_ref().map_or(false, |c| c.load(std::sync::atomic::Ordering::Relaxed));
    let settings = read_settings();
    let mut detected_diff: Option<serde_json::Value> = None;
    // User language anchoring: always prioritize the original user prompt for language detection and reply synthesis
    let user_lang_msg = match &orig_user_msg {
        Some(orig) if !orig.trim().is_empty() => orig.as_str(),
        _ => &message,
    };
    let user_lang = settings.resolve_lang(user_lang_msg);
    // intake normalization: Arabic-keyboard forms (ك ي ة) are folded to their
    // Persian equivalents ONCE so every downstream stage (stage1/2/3, exec,
    // recovery, LLM) sees the same cleaned text
    let folded = fold_fa(message.trim());
    let message = if crate::platform::is_inside_wsl() {
        crate::platform::rewrite_windows_paths_to_wsl(&folded)
    } else {
        folded
    };
    if message.is_empty() {
        return serde_json::json!({"ok": false, "reply": "Empty message."});
    }

    let lower_msg = message.trim().to_lowercase();
    if lower_msg.starts_with("suggest_rule") || lower_msg.starts_with("suggest rule") {
        let rule_text = if let Some(rest) = message.trim().strip_prefix("suggest_rule:") {
            rest.trim()
        } else if let Some(rest) = message.trim().strip_prefix("suggest_rule ") {
            rest.trim()
        } else if let Some(rest) = message.trim().strip_prefix("suggest rule ") {
            rest.trim()
        } else {
            message.trim()
        };
        let proj_name = crate::projects::session_project(&session_id);
        let proj_dir = crate::projects::session_project_path(&session_id);
        let (committed, item_opt) = crate::projects::propose_or_commit_rule(&proj_dir, rule_text);
        if let Some(item) = item_opt {
            emit(serde_json::json!({
                "ev": "suggest_rule",
                "id": item.id,
                "rule": item.rule,
                "project": proj_name
            }));
            let rep = crate::i18n::rule_suggested_added(settings.resolve_lang(user_lang_msg), &item.rule);
            return serde_json::json!({
                "ok": true,
                "reply": rep,
                "suggested_rules": vec![item]
            });
        } else {
            let _ = committed;
            emit(serde_json::json!({
                "ev": "mind_updated",
                "rule": rule_text,
                "project": proj_name
            }));
            return serde_json::json!({
                "ok": true,
                "reply": format!("Added to Project Memory: {}", rule_text),
            });
        }
    }

    /* ---- history context (compact, injection-gated): where the current
       conversation-flow started and where it is heading; plus the recent
       FAILURE lessons and the repeat-guard map (all mechanical) ---- */
    let hist_recent: Vec<String> = if is_substep || session_id.is_empty() {
        Vec::new()
    } else {
        session_context(&session_id, &message)
    };
    let hist_avoid: Vec<String> = Vec::new();
    // concrete candidates from the session's last successful listing so a
    // pronoun reference («از بین اونا») can resolve at parameter time
    let ctx_items: Vec<String> = ctx_listing_items(&session_id);
    // conversation FOCUS (mechanical): referents like «داخلش»/«پوشه تلگرام بوت'
    // bind to what the session last discovered/confirmed/opened — NOT cwd
    let session_focus: String = session_focus_path(&session_id);
    let session_proj: String = crate::projects::session_project_path(&session_id).to_string_lossy().into_owned();
    let session_proj_name = crate::projects::session_project(&session_id);
    let active_proj_ref = if !session_proj.is_empty() {
        Some((session_proj_name.as_str(), session_proj.as_str()))
    } else {
        None
    };

    crate::mcp::ensure_mcp_tools_cached(&settings).await;

    let questions = serde_json::json!({
        "action": {
            "type": "choice",
            "instructions": "Classify the user's request. Decide the single capability that should handle it.",
            "criteria": stage1_criteria()
        }
    });
    let ws_tree = if !session_proj.is_empty() {
        crate::projects::scan_workspace_tree(std::path::Path::new(&session_proj), 30)
    } else {
        String::new()
    };
    let mcp_sum = crate::mcp::mcp_context_summary();
    let state = serde_json::json!({
        "ticket_id": "NX-0001",
        "content": message,
        /* compact conversation-flow context + failure lessons (small, capped) */
        "recent": hist_recent,
        "avoid": hist_avoid,
        "workspace": if ws_tree.is_empty() || ws_tree == "(empty project directory)" {
            serde_json::Value::Null
        } else {
            serde_json::Value::String(ws_tree)
        },
        "mcp_tools": if mcp_sum.is_empty() {
            serde_json::Value::Null
        } else {
            serde_json::Value::String(mcp_sum)
        }
    });

    // Build engine list from the UNIFORM provider list: every provider with its
    // decision switch active, in list order (the first active one is primary,
    // later active ones form the fallback chain) — works for any provider added
    let engines = crate::providers::find_active_decision_engines(&settings);
    let has_llm_fallback = crate::providers::find_llm_for_session(&settings, &session_id).is_some();
    if engines.is_empty() && !has_llm_fallback {
        return serde_json::json!({"ok": false, "reply": "No Decision or LLM provider configured — set an API key in Settings → Providers."});
    }
    let is_turn_degraded = decision_fb.as_ref().map_or(false, |f| f.is_degraded());
    let active_engines: Vec<DecisionEngine> = if is_turn_degraded { Vec::new() } else { engines.clone() };

    let client = crate::storage::create_http_client();
    let mut notes = serde_json::Map::new();
    let mut advisor_uses: usize = 0;

    let direct_tool = if let Some(idx) = message.find("mcp:") {
        let after = &message[idx + 4..];
        let tool_part = after.split(|c: char| !c.is_alphanumeric() && c != '-' && c != '_' && c != ':').next().unwrap_or("");
        if let Some((srv, tool_info)) = crate::mcp::find_tool_with_server(tool_part) {
            Some(crate::mcp::qualified_mcp_name(&srv, &tool_info.name))
        } else {
            None
        }
    } else {
        let trimmed = message.trim();
        let stripped = trimmed.strip_prefix("- ").or_else(|| trimmed.strip_prefix("* ")).unwrap_or(trimmed).trim();
        let stripped_lower = stripped.to_lowercase();
        if stripped_lower.starts_with("rename_file") || stripped_lower.starts_with("rename file") {
            Some("rename_file".to_string())
        } else if stripped_lower.starts_with("copy_file") || stripped_lower.starts_with("copy file") {
            Some("copy_file".to_string())
        } else if stripped_lower.starts_with("write_file") || stripped_lower.starts_with("create_file") || stripped_lower.starts_with("create file") {
            Some("write_file".to_string())
        } else if stripped_lower.starts_with("edit_file") || stripped_lower.starts_with("edit file") {
            Some("edit_file".to_string())
        } else if stripped_lower.starts_with("delete_file") || stripped_lower.starts_with("delete file") {
            Some("delete_file".to_string())
        } else if stripped_lower.starts_with("read_file") || stripped_lower.starts_with("read file") {
            Some("read_file".to_string())
        } else if stripped_lower.starts_with("list_dir") || stripped_lower.starts_with("list_files") || stripped_lower.starts_with("list files") {
            Some("list_files".to_string())
        } else if stripped_lower.starts_with("run_terminal_command") || stripped_lower.starts_with("run_command") || stripped_lower.starts_with("exec_command") || stripped_lower.starts_with("run ") {
            Some("run_terminal_command".to_string())
        } else {
            let first_word = stripped.split_whitespace().next().unwrap_or("");
            if crate::tools::TOOLS.iter().any(|t| t.name == first_word) {
                Some(first_word.to_string())
            } else {
                None
            }
        }
    };

    let (mut decision_raw, mut chosen) = if let Some(ref direct_act) = direct_tool {
        (
            Some(serde_json::json!({
                "answers": {
                    "action": {
                        "choice": direct_act,
                        "confidence": 1.0,
                        "probabilities": {}
                    }
                }
            })),
            Some(("DirectPlanner".to_string(), direct_act.clone()))
        )
    } else if !active_engines.is_empty() {
        stage1_decide(&client, &active_engines, &state, &questions, &mut notes, &cancelled).await
    } else {
        (None, None)
    };
    if chosen.is_none() && cancelled() {
        /* user pressed interrupt while the stage-1 decision was pending */
        return serde_json::json!({
            "ok": false, "interrupted": true,
            "reply": crate::i18n::t(settings.resolve_lang(user_lang_msg), crate::i18n::Msg::CommandInterrupted),
            "notes": notes
        });
    }

    if decision_raw.is_none() && direct_tool.is_none() {
        let mut err_details = Vec::new();
        for eng in &active_engines {
            if let Some(val) = notes.get(eng.name) {
                let msg = val.as_str().unwrap_or("");
                if !msg.is_empty() {
                    err_details.push(format!("{}: {}", eng.name, msg));
                }
            }
        }
        let lang_u = settings.resolve_lang(user_lang_msg);
        let details = if err_details.is_empty() {
            crate::i18n::t(lang_u, crate::i18n::Msg::UnknownConnectionFailure).to_string()
        } else {
            err_details.join(" | ")
        };

        // Per-turn seamless fallback: delegate Decision Maker work to active Chat LLM
        if let Some(llm_eng) = crate::providers::llm_as_decision_engine(&settings) {
            if !active_engines.is_empty() {
                if let Some(ref fb) = decision_fb {
                    fb.notify(&details, emit);
                } else {
                    emit(serde_json::json!({
                        "ev": "decision_fallback",
                        "error": crate::decision::format_decision_error_summary(&details),
                        "ts": crate::sessions::now_ms()
                    }));
                }
            }
            let (fb_raw, fb_chosen) = stage1_decide(&client, std::slice::from_ref(&llm_eng), &state, &questions, &mut notes, &cancelled).await;
            decision_raw = fb_raw;
            chosen = fb_chosen;
        }

        if decision_raw.is_none() {
            let rep = crate::i18n::decision_connect_failed(lang_u, &details);
            emit(serde_json::json!({"ev": "route", "action": "decision_error", "error": details}));
            return serde_json::json!({
                "ok": false,
                "reply": rep,
                "action": "decision_error",
                "engine": "none",
                "tool": null,
                "notes": notes,
                "decision": null
            });
        }
    }

    let (mut engine, mut action) = chosen.unwrap_or_else(|| ("none".to_string(), "none".to_string()));

    // Safety guard: manage_automation must NEVER be triggered by ordinary messages or prompts that do not ask to manage/schedule an automation!
    if action == "manage_automation" {
        let ml = message.to_lowercase();
        let is_browser = ml.contains("web") || ml.contains("browser") || ml.contains("مرورگر") || ml.contains("سایت") || ml.contains("وب");
        let has_auto_keyword = ["زمانبندی", "زمان بندی", "زمان‌بندی", "schedule", "cron", "periodic", "manage_automation"]
            .iter().any(|&kw| ml.contains(kw));
        let generic_auto = (ml.contains("اتومیشن") || ml.contains("اتوماسیون") || ml.contains("automation"))
            && (ml.contains("تسک") || ml.contains("task") || ml.contains("بساز") || ml.contains("ایجاد") || ml.contains("لیست") || ml.contains("schedule") || ml.contains("دقیقه") || ml.contains("ساعت"));
        if is_browser || (!has_auto_keyword && !generic_auto) {
            notes.insert("auto_guard".to_string(), serde_json::json!("manage_automation re-routed: message is browser or not scheduling"));
            if (is_browser || ml.contains("سایت") || ml.contains("باز کن")) && crate::storage::read_settings().is_browser_automation_enabled() {
                action = "browser_navigate".to_string();
            } else {
                action = "none".to_string();
            }
        }
    }

    // Safety guard: If an action tool was selected, but the user message is an inquiry/feedback
    // questioning a past mistake or asking for explanation without an imperative execution command:
    if action != "none" && action != "chat" {
        let ml = message.to_lowercase();
        let is_question = ml.contains('؟') || ml.contains('?')
            || ml.starts_with("چرا ") || ml.starts_with("مگه ") || ml.starts_with("آیا ")
            || ml.contains("چرا این") || ml.contains("چرا اون") || ml.contains("مگه قرار نبود") || ml.contains("مگه نگفتم");
        let has_questioning_intent = [
            "اشتباه", "غلط", "نکردی", "نبود", "نشد", "درست بود", "درست انجام",
            "چرا ساختی", "چرا رفتی", "چرا پاک کردی", "چرا تغییر", "چرا اعمال",
            "اعمال نکردی", "اشتباه اعمال", "اشتباه گرفتی", "چرا اشتباه",
            "why did", "why was", "didn't you", "mistake", "wrong"
        ].iter().any(|&kw| ml.contains(kw));

        // Check if there is an explicit imperative command in the message to actually execute something now
        let has_explicit_command = [
            "الان بساز", "حالا بساز", "دوباره بساز", "اینبار بساز", "درستش کن و بساز",
            "الان پاک کن", "حالا پاک کن", "دوباره اجرا کن", "الان اجرا کن",
            "create now", "make now", "delete now", "run now"
        ].iter().any(|&kw| ml.contains(kw));

        if is_question && has_questioning_intent && !has_explicit_command {
            notes.insert("question_guard".to_string(), serde_json::json!(
                "action cancelled: message is an inquiry/question about past action or mistake, not an imperative execution command"
            ));
            action = "none".to_string();
        }
    }

    // Safety guard: If Decision Model chose read_file or open_file (or none),
    // but the user's message is an unmistakable code modification, completion, or wiring instruction:
    if action == "read_file" || action == "open_file" || action == "none" {
        let ml = message.to_lowercase();
        let is_edit_intent = [
            "تکمیلش کن", "کاملش کن", "استفادش کن", "اعمالش کن", "کداشم تکمیل",
            "کدش رو تکمیل", "کدشو تکمیل", "وصلش کن", "اضافش کن", "کدش رو بنویس",
            "کدشو بنویس", "جایگزینش کن", "پیاده سازیش کن", "پیاده کن", "درستش کن",
            "تغییرش بده", "تغییر بده", "کد بزن", "کدش رو درست کن", "کدشو درست کن",
            "complete it", "finish it", "wire it", "use it", "apply it", "implement it", "integrate it"
        ].iter().any(|&kw| ml.contains(kw));

        let is_inspect_only = (ml.contains("بخون") || ml.contains("نشون بده") || ml.contains("محتوا") || ml.contains("read") || ml.contains("show content"))
            && !ml.contains("تکمیل") && !ml.contains("استفاد") && !ml.contains("اعمال") && !ml.contains("عوض");

        if is_edit_intent && !is_inspect_only {
            notes.insert("edit_intent_guard".to_string(), serde_json::json!(
                "re-routed from read-only to edit_file: message contains explicit code completion/modification directive"
            ));
            action = "edit_file".to_string();
            engine = "DecisionRouter (Intent Guard)".to_string();
        }
    }

    emit(serde_json::json!({"ev": "route", "action": action, "engine": engine}));
    if let Some(d) = decision_raw.as_ref() {
        notes.insert("stage1_raw".to_string(), d.clone());
    }

    /* ---- Confidence gate (two-tier ambiguity handling) ---- */
    let conf = decision_raw
        .as_ref()
        .and_then(|d| d.get("answers"))
        .and_then(|a| a.get("action"))
        .and_then(|a| a.get("confidence"))
        .and_then(serde_json::Value::as_f64)
        .unwrap_or(1.0);
    let gate_pct = settings.agent_gate.unwrap_or(75).clamp(50, 95) as f64;
    notes.insert("stage1".to_string(), serde_json::json!({
        "engine": engine,
        "action": action.clone(),
        "confidence": ((conf * 10000.0).round() / 100.0),
    }));
    if action != "none" && action != "chat" && conf * 100.0 < gate_pct {
        let stage1_action = action.clone();
        emit(serde_json::json!({"ev": "gate", "conf": conf, "stage1": action}));
        let gstate = serde_json::json!({"ticket_id": "NX-0001", "content": message});
        let gq = serde_json::json!({
            "gate": {
                "type": "choice",
                "instructions": "state.content holds the user's message verbatim (any language, even romanized Persian like 'khobi'). Decide what kind of message this is. Choose ACT when the user plausibly asks the agent to perform or obtain something concrete (list/create/edit/delete/open files or folders, show file or system info, clipboard work) — the verb may be implied ('system info' still means 'show me system info'). Choose JUST_TALK ONLY for greetings, small talk and feelings where NOTHING is requested. Casual words are conversation, not commands.",
                "criteria": {
                    "act": "A concrete operation is requested (list/create/edit/delete/open/show info)",
                    "just_talk": "A greeting or feelings/small-talk message with no request"
                }
            }
        });
        let mut gate_result = "act".to_string();
        let is_degraded_gate = decision_fb.as_ref().map_or(false, |f| f.is_degraded());
        let gate_engines: Vec<DecisionEngine> = if is_degraded_gate { Vec::new() } else { engines.clone() };
        let mut gate_done = false;
        let mut gate_err = String::new();
        for eng in &gate_engines {
            match decide_once(&client, eng, &gstate, &gq).await {
                Ok(d) => {
                    notes.insert("gate_raw".to_string(), d.clone());
                    let v = extract_choice(&d, "gate").unwrap_or_default();
                    let v = v.replace('-', " ").replace('_', " ").to_lowercase();
                    if v.contains("just") || v.contains("talk") {
                        action = "none".to_string();
                        gate_result = "just_talk".to_string();
                    }
                    gate_done = true;
                    break;
                }
                Err(e) => {
                    gate_err = format!("{}: {}", eng.name, e);
                    notes.insert(format!("gate_err_{}", eng.name), serde_json::json!(e));
                }
            }
        }
        if !gate_done {
            if !gate_engines.is_empty() && !gate_err.is_empty() {
                if let Some(ref fb) = decision_fb {
                    fb.notify(&gate_err, emit);
                } else {
                    emit(serde_json::json!({
                        "ev": "decision_fallback",
                        "error": crate::decision::format_decision_error_summary(&gate_err),
                        "ts": crate::sessions::now_ms()
                    }));
                }
            }
            if let Some(llm_eng) = crate::providers::llm_as_decision_engine(&settings) {
                if let Ok(d) = decide_once(&client, &llm_eng, &gstate, &gq).await {
                    notes.insert("gate_raw".to_string(), d.clone());
                    let v = extract_choice(&d, "gate").unwrap_or_default();
                    let v = v.replace('-', " ").replace('_', " ").to_lowercase();
                    if v.contains("just") || v.contains("talk") {
                        action = "none".to_string();
                        gate_result = "just_talk".to_string();
                    }
                }
            }
        }
        notes.insert("gate".to_string(), serde_json::json!({
            "conf": (conf * 100.0).round() as i64,
            "threshold": gate_pct as i64,
            "stage1": stage1_action,
            "result": gate_result
        }));
        emit(serde_json::json!({"ev": "gate", "result": gate_result}));
    }

    if action == "none" {
        if crate::providers::find_llm_for_session(&settings, &session_id).is_some() {
            action = "chat".to_string();
        } else {
            let rep = crate::i18n::t(settings.resolve_lang(user_lang_msg), crate::i18n::Msg::NoToolAndNoLlm).to_string();
            emit(serde_json::json!({"ev": "route", "action": "none", "engine": engine}));
            return serde_json::json!({
                "ok": false,
                "reply": rep,
                "action": "none",
                "engine": engine,
                "tool": null,
                "notes": notes,
                "decision": decision_raw
            });
        }
    }

    let reply;
    let mut tool_result: Option<serde_json::Value> = None;
    // the last FAILED real execution of this run (args + error): a later
    // clarify-abort must still land the real (tool,args) pair in the ledger,
    // otherwise the cross-run repeat guard has nothing to match against
    let mut last_fail_exec: Option<(Vec<String>, String)> = None;

    if action != "chat" {
        // ---- Data-driven tool loop (ReAct-style: resolve → act → observe) ----
        // Every question and branch is generated from the tool registry.
        // After the tool runs, the decision model VERIFIES the outcome; on an
        // invalid observation the loop retries (max = agent_retries setting),
        // feeding the result back into state so the model can re-decide.
        // LOCATE REMAP (generic, the user's algorithm): a locate-style request
        // ('where is X / find X / کجاست / پیداش کن') routed to a tool WITHOUT
        // target args (sys_info etc.) can never resolve the item — remap once
        // to file_info so the full target machinery (LIT → vars → stage3)
        // engages: an explicit dir in the message wins, otherwise the model
        // picks the semantic var (DESKTOP_DIR …) resolved home-first.
        if action == "sys_info" && looks_like_locate(&message) {
            notes.insert("locate_remap".to_string(), serde_json::json!(
                "locate-style request matched 'sys_info' (no target args) — remapped to file_info so the target machinery can resolve the item"
            ));
            emit(serde_json::json!({"ev": "locate_remap", "from": "sys_info", "to": "file_info"}));
            action = "file_info".to_string();
        }
        if action.starts_with("mcp:") {
            let tool_name = action.strip_prefix("mcp:").unwrap_or(&action);
            let tool_info = crate::mcp::find_tool_info(&action);
            let active_llm_cfg = crate::providers::find_llm_for_session(&settings, &session_id);
            let mut mcp_args = if let Some(ref ti) = tool_info {
                crate::mcp::extract_mcp_arguments_smart(
                    &client,
                    &ti.input_schema,
                    &message,
                    &ti.name,
                    &ti.description,
                    active_llm_cfg.as_ref(),
                ).await
            } else {
                serde_json::json!({})
            };
            let mut args_vec = vec![mcp_args.to_string()];

            let has_file_target = message.contains('.') || message.contains("فایل") || message.contains("file");
            let should_run_expert = is_expert_operation(&action, &args_vec, &message) && has_file_target;
            if should_run_expert {
                if let Some(llm_cfg) = active_llm_cfg {
                    let net_retries = settings.expert_network_retries.unwrap_or(2).clamp(1, 3) as usize;
                    let s_proj_name = crate::projects::session_project(&session_id);
                    let proj_ref = if !session_proj.is_empty() {
                        Some((s_proj_name.as_str(), session_proj.as_str()))
                    } else {
                        None
                    };
                    let mut exp_resolved = crate::projects::infer_explicit_filename_in_dir(&session_proj, &message);
                    if exp_resolved.is_none() {
                        if let Some(llm_name) = crate::decision::ask_llm_filename(&client, &message, &session_proj, llm_cfg.clone()).await {
                            exp_resolved = Some(if session_proj == "." || session_proj.is_empty() { llm_name } else { format!("{}/{}", session_proj.trim_end_matches(['/', '\\']), llm_name) });
                        }
                    }
                    let exp_target = exp_resolved.unwrap_or_else(|| crate::projects::infer_target_file_in_dir(&session_proj, &message));
                    emit(serde_json::json!({"ev": "expert_start", "tool": &action, "target": &exp_target}));
                    let exp_res = crate::expert::run_expert_edit(
                        &client,
                        &exp_target,
                        &message,
                        &session_id,
                        llm_cfg,
                        net_retries,
                        proj_ref,
                        &mut *emit,
                        &cancelled,
                    ).await;
                    match exp_res {
                        Ok(summary) => {
                            reply = summary;
                            tool_result = Some(serde_json::json!({"ok": true, "expert": true, "attempts": 1, "args": args_vec}));
                            if settings.is_auto_healing_enabled() && !session_proj.is_empty() {
                                let p_path = std::path::Path::new(&session_proj);
                                if p_path.is_dir() {
                                    if let Some(v_cmd) = crate::autoheal::detect_verification_command(p_path) {
                                        let (pass, err_out) = crate::autoheal::execute_verification(&v_cmd, p_path);
                                        if !pass {
                                            emit(serde_json::json!({
                                                "ev": "auto_heal_start",
                                                "command": v_cmd.desc,
                                                "error": err_out.chars().take(200).collect::<String>()
                                            }));
                                            let report = crate::autoheal::run_auto_heal_loop(p_path, &session_id, &client, &mut *emit, &cancelled).await;
                                            if report.success && report.attempts > 0 {
                                                emit(serde_json::json!({
                                                    "ev": "auto_heal_resolved",
                                                    "attempts": report.attempts,
                                                    "command": report.command
                                                }));
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        Err(err) => {
                            reply = format!("Expert execution error: {}", err);
                            tool_result = Some(serde_json::json!({"ok": false, "expert": true, "attempts": 1, "error": err}));
                        }
                    }
                } else {
                    reply = "Expert mode required for this complex MCP coding operation, but no LLM provider is active in Settings.".to_string();
                    tool_result = Some(serde_json::json!({"ok": false, "expert": true, "attempts": 1, "error": "no active llm"}));
                }
            } else {
                let retries = settings.agent_retries.unwrap_or(2).clamp(1, 5) as usize;
                let mut attempts = 1;
                let mut mcp_run_allow = std::collections::HashSet::new();
                let mut mcp_run_noask = std::collections::HashSet::new();
                emit(serde_json::json!({"ev": "tool_start", "tool": &action, "args": &args_vec}));
                let mut res = match crate::access::access_gate_mcp(&action, &mcp_args, &session_id, true, &mut mcp_run_allow, &mut mcp_run_noask, &mut notes, emit).await {
                    crate::access::AccessVerdict::Proceed => crate::mcp::call_mcp_tool_by_name(&action, &mcp_args, &session_id).await,
                    crate::access::AccessVerdict::Blocked(reason) => Err(reason),
                };

                while res.is_err() && attempts < retries {
                    let err_msg = res.unwrap_err();
                    if err_msg.starts_with("Sandbox ") || err_msg.starts_with("Access denied") {
                        res = Err(err_msg);
                        break;
                    }
                    emit(serde_json::json!({
                        "ev": "retry",
                        "attempt": attempts,
                        "action": &action,
                        "error": &err_msg
                    }));
                    if let Some(ref ti) = tool_info {
                        let retry_prompt = format!(
                            "Previous attempt with arguments {} failed with error: '{}'. Correct the arguments for request: '{}'",
                            mcp_args, err_msg, message
                        );
                        mcp_args = crate::mcp::extract_mcp_arguments_smart(
                            &client,
                            &ti.input_schema,
                            &retry_prompt,
                            &ti.name,
                            &ti.description,
                            active_llm_cfg.as_ref(),
                        ).await;
                        args_vec = vec![mcp_args.to_string()];
                    }
                    attempts += 1;
                    emit(serde_json::json!({"ev": "tool_start", "tool": &action, "args": &args_vec}));
                    res = match crate::access::access_gate_mcp(&action, &mcp_args, &session_id, true, &mut mcp_run_allow, &mut mcp_run_noask, &mut notes, emit).await {
                        crate::access::AccessVerdict::Proceed => crate::mcp::call_mcp_tool_by_name(&action, &mcp_args, &session_id).await,
                        crate::access::AccessVerdict::Blocked(reason) => Err(reason),
                    };
                }

                match res {
                    Ok(out) => {
                        reply = out.clone();
                        emit(serde_json::json!({"ev": "result", "n": attempts, "ok": true, "args": args_vec, "out": out.chars().take(160).collect::<String>()}));
                        emit(serde_json::json!({"ev": "verify", "n": attempts, "valid": true}));
                        tool_result = Some(serde_json::json!({"ok": true, "attempts": attempts, "args": args_vec, "out": out}));
                    }
                    Err(e) => {
                        reply = format!("MCP tool '{}' failed: {}", tool_name, e);
                        emit(serde_json::json!({"ev": "result", "n": attempts, "ok": false, "args": args_vec, "out": e.clone()}));
                        emit(serde_json::json!({"ev": "verify", "n": attempts, "valid": false}));
                        tool_result = Some(serde_json::json!({"ok": false, "attempts": attempts, "args": args_vec, "error": e}));
                    }
                }
            }
        } else {
            let spec_res = TOOLS.iter().find(|t| t.name == action);
        let eng2 = if decision_fb.as_ref().map_or(false, |f| f.is_degraded()) {
            None
        } else {
            engines.iter().find(|e| e.name == engine)
        };
        // budget = TOTAL tool executions (the slider counts the first try too):
        // 1 = run once with no self-check, N = up to N attempts with verify between
        let retries: u32 = settings.agent_retries.unwrap_or(2).clamp(0, 5) as u32;
        let mut attempts: u32 = 0;
        let mut last_out: Option<(Result<String, String>, Vec<String>)> = None;
        let mut verified_valid = false;
        let mut observation = String::new();
        let missing_final: Vec<String> = Vec::new();
        let mut missing_only: Option<Vec<String>> = None;
        let mut fix_pick: Option<String> = None;
        // sticky for exactly one round: the CURRENT attempt inherited a
        // deliberate recovery remap — the verifier must not re-argue it
        let mut applied_fix;
        let mut applied_expert: bool = false;
        // one-shot LLM second-opinion inside the arg-shape gate (burst guard)
        let mut shape_llm_asked: bool = false;
        let mut abort_reply: Option<String> = None;
        // remember the FIRST successful execution — if a later attempt fails again,
        // the loop must still report the real applied change, not the final error
        let mut succeeded_out: Option<(String, Vec<String>)> = None;
        // helper text appended to any abort: when a state-changing operation WAS applied on an
        // earlier attempt the user must know about it
        let applied_note = |s: &Option<(String, Vec<String>)>| {
            s.as_ref().and_then(|(o, _)| {
                let first_line = o.lines().next().unwrap_or("").trim();
                if first_line.is_empty() || first_line.contains("files of") || first_line.contains("items in") {
                    None
                } else {
                    let short: String = first_line.chars().take(60).collect();
                    Some(crate::i18n::earlier_applied_change(settings.resolve_lang(user_lang_msg), &short))
                }
            }).unwrap_or_default()
        };
        // every exact (tool,args) pair ever executed — an exact REPEAT of a
        // previously failed pair is mechanically forbidden (no blind loops)
        let mut tried: Vec<String> = Vec::new();
        let mut llm_asked: bool = false;
        let mut llm_args_override: Option<Vec<String>> = None;
        // pre-execution LLM gate budget (attempt 1 only) — separate from the
        // post-failure opinion budget so the reactive layers stay armed
        let mut llm_preclear_asked: bool = false;
        // presentation directive from the preclear gate (e.g. FILTER:hidden) —
        // mechanically applied to every successful listing afterwards
        let mut post_filter: Option<String> = None;
        // rounds in which the assembled argument failed the mechanical shape
        // gate — two strikes mean the intent itself must be clarified
        let mut bad_shape_rounds: u32 = 0;
        // the base directory the decision layer believes the target lives in
        // (reported by decide_and_resolve) — recovery and the LLM opinion scan
        // THIS neighborhood
        let mut var_base: Option<String> = None;
        /* AccessLevel bookkeeping for THIS run: granted dirs drop Ask prompts
           for the rest of the run ('Once'); 'Deny' dirs keep reads flowing
           while refusing writes. Persisted 'Allow' lives in access_allow() */
        let mut run_allow: std::collections::HashSet<String> = std::collections::HashSet::new();
        let mut run_noask: std::collections::HashSet<String> = std::collections::HashSet::new();
        // a banner listener exists ONLY on the streaming endpoint run
        let ui_watch = preclear_skip.is_some();

        if let Some(mut spec) = spec_res {
            loop {
                if cancelled() {
                    let int_txt = crate::i18n::t(settings.resolve_lang(user_lang_msg), crate::i18n::Msg::CommandInterrupted);
                    abort_reply = Some(format!("{}{}", int_txt, applied_note(&succeeded_out)));
                    break;
                }
                attempts += 1;
                // the recovery pick (if any) applies to THIS attempt only
                let cur_fix = fix_pick.clone();
                fix_pick = None;
                applied_fix = cur_fix.is_some();
                // state carries the running observation so retries can re-decide
                let st = serde_json::json!({
                    "ticket_id": "NX-0001",
                    "content": message,
                    "tool": spec.name,
                    "tool_result": (if observation.is_empty() { serde_json::json!(null) } else { serde_json::json!(observation) }),
                    "fix_choice": (if observation.is_empty() { serde_json::json!(null) } else { serde_json::json!(cur_fix.clone().unwrap_or_default()) }),
                    /* the same compact context flows into the parameter stages */
                    "recent": hist_recent,
                    /* the conversation's current focus item/dir — SESSION_FOCUS
                       resolves to THIS (pronouns like «داخلش» bind here) */
                    "focus": serde_json::json!(session_focus),
                });

                let (args_raw, mut missing) = if let Some(over) = llm_args_override.take() {
                    // an LLM fix may be a BARE name (".openclaw") — anchor such
                    // names onto the reported base directory when they are not
                    // valid paths by themselves
                    let anchored = anchor_llm_args(spec.name, over, &var_base);
                    applied_fix = true;
                    emit(serde_json::json!({"ev":"llm_fix","n":attempts,"args":anchored.clone()}));
                    (anchored, Vec::new())
                } else if spec.name == "run_terminal_command" || spec.name == "exec_command" || spec.name == "run_command" {
                    let clean = message.trim();
                    let stripped = clean.strip_prefix("- ").or_else(|| clean.strip_prefix("* ")).unwrap_or(clean).trim();
                    let from_msg = if let Some(rest) = stripped.strip_prefix("run_terminal_command") {
                        rest.trim_start_matches(|c| c == ':' || c == ' ').trim().trim_matches(|c| c == '`').trim().to_string()
                    } else if let Some(rest) = stripped.strip_prefix("run_command") {
                        rest.trim_start_matches(|c| c == ':' || c == ' ').trim().trim_matches(|c| c == '`').trim().to_string()
                    } else if let Some(rest) = stripped.strip_prefix("exec_command") {
                        rest.trim_start_matches(|c| c == ':' || c == ' ').trim().trim_matches(|c| c == '`').trim().to_string()
                    } else {
                        String::new()
                    };
                    let key = format!("{}|{}", spec.name, from_msg);
                    let is_last_failed = last_fail_exec.as_ref().and_then(|(fa, _)| fa.first()).map(|s| s == &from_msg).unwrap_or(false);
                    if attempts > 1 && (tried.contains(&key) || is_last_failed) {
                        // Already attempted and failed! Consult LLM or decide_and_resolve for a fresh alternative:
                        let mut alt_found = None;
                        if let Some(llm_cfg) = crate::providers::find_llm_for_session(&settings, &session_id) {
                            let obs_str = observation.chars().take(300).collect::<String>();
                            if let Some(alt) = ask_llm_recovery(&client, user_lang_msg, spec.name, &[from_msg.clone()], &obs_str, llm_cfg, Some("run_terminal_command"), None).await {
                                if !alt.is_empty() && !alt[0].trim().is_empty() && !tried.contains(&format!("{}|{}", spec.name, alt[0].trim())) {
                                    alt_found = Some(alt);
                                }
                            }
                        }
                        if let Some(alt) = alt_found {
                            (alt, Vec::new())
                        } else {
                            decide_and_resolve(&client, eng2, &st, spec, &message, &mut notes, attempts, &cur_fix, &mut var_base, &ctx_items, &session_focus, Some(&session_proj)).await
                        }
                    } else if !from_msg.is_empty() {
                        (vec![from_msg], Vec::new())
                    } else {
                        decide_and_resolve(&client, eng2, &st, spec, &message, &mut notes, attempts, &cur_fix, &mut var_base, &ctx_items, &session_focus, Some(&session_proj)).await
                    }
                } else if spec.name == "web_search" {
                    let clean = message.trim();
                    let stripped = clean.strip_prefix("- ").or_else(|| clean.strip_prefix("* ")).unwrap_or(clean).trim();
                    let raw_q = if let Some(rest) = stripped.strip_prefix("web_search") {
                        rest.trim_start_matches(|c| c == ':' || c == ' ').trim().trim_matches(|c| c == '`').trim().to_string()
                    } else {
                        String::new()
                    };
                    let q = resolve_web_search_query(&client, &settings, &raw_q, &message, &hist_recent, active_proj_ref).await;
                    if !q.is_empty() {
                        (vec![q], Vec::new())
                    } else {
                        decide_and_resolve(&client, eng2, &st, spec, &message, &mut notes, attempts, &cur_fix, &mut var_base, &ctx_items, &session_focus, Some(&session_proj)).await
                    }
                } else if matches!(spec.name, "web_fetch" | "browser_navigate") {
                    let clean = message.trim();
                    let stripped = clean.strip_prefix("- ").or_else(|| clean.strip_prefix("* ")).unwrap_or(clean).trim();
                    let target_url = extract_url_from_browser_prompt(stripped);
                    if !target_url.is_empty() && (target_url.starts_with("http://") || target_url.starts_with("https://")) {
                        (vec![target_url], Vec::new())
                    } else {
                        decide_and_resolve(&client, eng2, &st, spec, &message, &mut notes, attempts, &cur_fix, &mut var_base, &ctx_items, &session_focus, Some(&session_proj)).await
                    }
                } else if matches!(spec.name, "read_file" | "list_files" | "delete_file" | "read_folder_text" | "mkdir" | "open_file") {
                    let clean = message.trim();
                    let stripped = clean.strip_prefix("- ").or_else(|| clean.strip_prefix("* ")).unwrap_or(clean).trim();
                    let from_msg = if let Some(rest) = stripped.strip_prefix(spec.name) {
                        rest.trim_start_matches(|c| c == ':' || c == ' ')
                            .trim()
                            .trim_matches(|c| c == '`' || c == '"' || c == '\'')
                            .trim()
                            .to_string()
                    } else {
                        String::new()
                    };
                    if !from_msg.is_empty() {
                        (vec![from_msg], Vec::new())
                    } else {
                        decide_and_resolve(&client, eng2, &st, spec, &message, &mut notes, attempts, &cur_fix, &mut var_base, &ctx_items, &session_focus, Some(&session_proj)).await
                    }
                } else if matches!(spec.name, "write_file" | "create_file" | "edit_file") {
                    let clean = message.trim();
                    let stripped = clean.strip_prefix("- ").or_else(|| clean.strip_prefix("* ")).unwrap_or(clean).trim();
                    let (target_from_msg, content_from_msg) = if let Some(rest) = stripped.strip_prefix(spec.name) {
                        let candidate = rest.trim_start_matches(|c| c == ':' || c == ' ').trim();
                        if let Some(with_idx) = candidate.to_lowercase().find(" with ") {
                            let path = candidate[..with_idx].trim().trim_matches(|c| c == '`' || c == '"' || c == '\'').to_string();
                            let content = candidate[with_idx + 6..].trim().to_string();
                            (path, content)
                        } else {
                            let mut parts = candidate.split_whitespace();
                            let first = parts.next().unwrap_or("").trim().trim_matches(|c| c == '`' || c == '"' || c == '\'').to_string();
                            let rest_content = parts.collect::<Vec<_>>().join(" ");
                            (first, rest_content)
                        }
                    } else {
                        (String::new(), String::new())
                    };
                    if !target_from_msg.is_empty() && target_from_msg != "MISSING" && target_from_msg != "EMPTY_CONTENT" {
                        (vec![target_from_msg, content_from_msg], Vec::new())
                    } else {
                        decide_and_resolve(&client, eng2, &st, spec, &message, &mut notes, attempts, &cur_fix, &mut var_base, &ctx_items, &session_focus, Some(&session_proj)).await
                    }
                } else if matches!(spec.name, "rename_file" | "copy_file") {
                    let clean = message.trim();
                    let stripped = clean.strip_prefix("- ").or_else(|| clean.strip_prefix("* ")).unwrap_or(clean).trim();
                    let candidate = if let Some(rest) = stripped.strip_prefix("rename_file") {
                        rest
                    } else if let Some(rest) = stripped.strip_prefix("rename file") {
                        rest
                    } else if let Some(rest) = stripped.strip_prefix("copy_file") {
                        rest
                    } else if let Some(rest) = stripped.strip_prefix("copy file") {
                        rest
                    } else {
                        ""
                    };
                    let candidate = candidate.trim_start_matches(|c| c == ':' || c == ' ').trim();
                    let (src, dst) = if let Some(to_idx) = candidate.to_lowercase().find(" to ") {
                        let s = candidate[..to_idx].trim().trim_matches(|c| c == '`' || c == '"' || c == '\'').to_string();
                        let d = candidate[to_idx + 4..].trim().trim_matches(|c| c == '`' || c == '"' || c == '\'').to_string();
                        (s, d)
                    } else {
                        let mut parts = candidate.split_whitespace();
                        let s = parts.next().unwrap_or("").trim().trim_matches(|c| c == '`' || c == '"' || c == '\'').to_string();
                        let d = parts.next().unwrap_or("").trim().trim_matches(|c| c == '`' || c == '"' || c == '\'').to_string();
                        (s, d)
                    };
                    if !src.is_empty() && !dst.is_empty() && src != "MISSING" && dst != "MISSING" {
                        (vec![src, dst], Vec::new())
                    } else {
                        decide_and_resolve(&client, eng2, &st, spec, &message, &mut notes, attempts, &cur_fix, &mut var_base, &ctx_items, &session_focus, Some(&session_proj)).await
                    }
                } else {
                    decide_and_resolve(&client, eng2, &st, spec, &message, &mut notes, attempts, &cur_fix, &mut var_base, &ctx_items, &session_focus, Some(&session_proj)).await
                };
                if let Some(fb_err_val) = notes.remove("_decision_fallback_err") {
                    let fb_err_str = fb_err_val.as_str().unwrap_or("Decision engine error");
                    if let Some(ref fb) = decision_fb {
                        fb.notify(fb_err_str, emit);
                    } else {
                        emit(serde_json::json!({
                            "ev": "decision_fallback",
                            "error": crate::decision::format_decision_error_summary(fb_err_str),
                            "ts": crate::sessions::now_ms()
                        }));
                    }
                }
                let mut args = args_raw;
                if !session_proj.is_empty() && !args.is_empty() && matches!(spec.name, "edit_file" | "create_file" | "write_file" | "read_file" | "read_folder_text" | "list_files" | "delete_file" | "rename_file" | "copy_file") {
                    let p = std::path::Path::new(&args[0]);
                    if !p.is_absolute() && !args[0].contains(':') {
                        args[0] = format!("{}/{}", session_proj.trim_end_matches(['/', '\\']), args[0].trim_start_matches(['/', '\\']));
                    }
                    if spec.name == "copy_file" && args.len() > 1 {
                        let p2 = std::path::Path::new(&args[1]);
                        if !p2.is_absolute() && !args[1].contains(':') && !args[1].is_empty() {
                            args[1] = format!("{}/{}", session_proj.trim_end_matches(['/', '\\']), args[1].trim_start_matches(['/', '\\']));
                        }
                    }
                    if var_base.is_none() {
                        var_base = Some(session_proj.clone());
                    }
                }

                // mechanical pre-exec guard: an insane assembled argument never
                // reaches the executor — applies only to tools whose first argument is a target path!
                let is_target_tool = spec.args.first().map_or(false, |a| a.kind == "target");
                if is_target_tool && !args.is_empty() && !path_sane(&args[0]) {
                    bad_shape_rounds += 1;
                    notes.insert(format!("argsbad_r{}", attempts), serde_json::json!({"rejected": args[0]}));
                    emit(serde_json::json!({"ev": "fix", "kind": "arg-shape", "cands": vec![format!("invalid argument shape: '{}'", args[0])]}));
                    if bad_shape_rounds >= 2 {
                        // two silent strikes — ask the LLM ONCE before giving up:
                        // the previous listing's real names (CTX) are the
                        // authoritative facts; a Persian phrase like «دسکتاپ»
                        // or a garbled/romanized name can still match a real
                        // entry by sound and return DIRECT_FIXED_ARGS
                        if !shape_llm_asked {
                            shape_llm_asked = true;
                            let base = var_base.clone().or_else(|| ctx_listing_dir(&session_id));
                            let facts = if ctx_items.is_empty() { None } else {
                                Some(format!(
                                    "Entries of the most recent LISTING (base {}): {}",
                                    base.clone().unwrap_or_default(),
                                    ctx_items.iter().map(|p| std::path::Path::new(p).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| p.clone())).collect::<Vec<_>>().join(" | ")
                                ))
                            };
                            if let Some(llm_cfg) = crate::providers::find_llm_for_session(&settings, &session_id) {
                                notes.insert(format!("shape_opinion_r{}", attempts), serde_json::json!("LLM second-opinion engaged for unresolved target shape"));
                                emit(serde_json::json!({"ev": "llm_opinion", "n": attempts, "summary": "target unresolved — LLM second opinion with the previous listing as facts"}));
                                let opinion_result = ask_llm_recovery(&client, message.trim(), spec.name, &args, &observation, llm_cfg, Some(spec.name), facts.as_deref()).await;
                                if let Some(corrected) = opinion_result {
                                    if !corrected.is_empty() && corrected[0].trim() != "" {
                                        let anchored = anchor_llm_args(spec.name, corrected, &base);
                                        if !anchored.is_empty() && path_sane(&anchored[0]) {
                                            notes.insert(format!("shape_fix_r{}", attempts), serde_json::json!(anchored.clone()));
                                            emit(serde_json::json!({"ev": "llm_opinion", "n": attempts, "summary": "LLM: WRONG — direct corrected params", "fixed_args": anchored.clone()}));
                                            llm_args_override = Some(anchored);
                                            bad_shape_rounds = 1;
                                            continue;
                                        }
                                    }
                                }
                                notes.insert(format!("shape_opinion_r{}", attempts), serde_json::json!("LLM offered no valid fix"));
                            }
                        }
                        abort_reply = Some(format!(
                            "Notice: The composed target '{}' does not look like a valid path — paused; the exact path was not identified.{}",
                            args[0], applied_note(&succeeded_out)
                        ));
                        break;
                    }
                    observation = format!("ARGUMENT SHAPE INVALID — '{}' is not a plausible path (article/action words inside segments, or empty path segments). Re-compose the target mechanically: base directory + folder + file name.", args[0]);
                    continue;
                }
                if !missing.is_empty() {
                    // Check if this is a file edit / code creation operation where the missing parameter
                    // is content/text/find/replace, and we have a valid target path in args!
                    let is_file_content_op = matches!(spec.name, "edit_file" | "write_file" | "create_file");
                    let only_content_missing = !args.is_empty()
                        && missing.iter().all(|m| matches!(m.as_str(), "text" | "content" | "find" | "replace"));
                    if is_file_content_op && only_content_missing {
                        // The user described what to edit or create in natural language without literal code fragments.
                        // We have the target file path in args[0]. Clear missing so execution proceeds to Expert mode!
                        missing.clear();
                    } else if spec.name == "run_terminal_command" || spec.name == "exec_command" || spec.name == "run_command" {
                        let cmd_resolved = resolve_exec_command_args(&message, &args, &session_proj, &settings, &client).await;
                        if let Some(cmd) = cmd_resolved {
                            if args.is_empty() {
                                args.push(cmd);
                            } else {
                                args[0] = cmd;
                            }
                            missing.clear();
                        } else {
                            missing_only = Some(missing);
                            break;
                        }
                    } else if spec.name == "manage_automation" {
                        let auto_args = resolve_manage_automation_args(&message, &args, &settings, &client).await;
                        if let Some(r_args) = auto_args {
                            args = r_args;
                            missing.clear();
                        } else {
                            missing_only = Some(missing);
                            break;
                        }
                    } else if spec.name == "web_search" {
                        let query = resolve_web_search_query(&client, &settings, args.first().map(|s| s.as_str()).unwrap_or(""), &message, &hist_recent, active_proj_ref).await;
                        if !query.is_empty() {
                            if args.is_empty() { args.push(query); } else { args[0] = query; }
                            missing.clear();
                        } else {
                            missing_only = Some(missing);
                            break;
                        }
                    } else if matches!(spec.name, "web_fetch" | "browser_navigate") {
                        let target_url = extract_url_from_browser_prompt(&message);
                        if !target_url.is_empty() && (target_url.starts_with("http://") || target_url.starts_with("https://")) {
                            if args.is_empty() { args.push(target_url); } else { args[0] = target_url; }
                            missing.clear();
                        } else {
                            missing_only = Some(missing);
                            break;
                        }
                    } else {
                        // a successful earlier attempt was already INVALID — report what's missing
                        missing_only = Some(missing);
                        break;
                    }
                }

                let is_incomplete_cmd = args.is_empty()
                    || args[0].trim().is_empty()
                    || args[0].trim() == "MISSING"
                    || args[0].trim() == "python3 -c"
                    || args[0].trim() == "python -c"
                    || args[0].trim().ends_with(" -c")
                    || args[0].trim().ends_with(" -e")
                    || args[0].trim().starts_with("-c \"");
                if (spec.name == "run_terminal_command" || spec.name == "exec_command" || spec.name == "run_command") && is_incomplete_cmd {
                    let cmd_resolved = resolve_exec_command_args(&message, &args, &session_proj, &settings, &client).await;
                    if let Some(cmd) = cmd_resolved {
                        if args.is_empty() {
                            args.push(cmd);
                        } else {
                            args[0] = cmd;
                        }
                    }
                }

                if spec.name == "manage_automation" {
                    let action_str = args.get(0).map(String::as_str).unwrap_or("create");
                    let is_create = action_str.is_empty() || action_str == "create" || action_str == "EMPTY_CONTENT" || action_str == "MISSING";
                    let interval_bad = args.len() < 3 || args.get(2).map_or(true, |i| i.is_empty() || i == "MISSING" || i == "EMPTY_CONTENT" || i == "30" || i.parse::<u64>().is_err());
                    let max_runs_bad = message.contains("بار") && args.get(4).map_or(true, |m| m.is_empty() || m.parse::<u32>().is_err());
                    let needs_resolve = args.is_empty() 
                        || (is_create && (interval_bad || max_runs_bad || args.len() < 5))
                        || args.iter().all(|a| a.trim().is_empty() || a == "MISSING" || a == "EMPTY_CONTENT");

                    if needs_resolve {
                        if let Some(r_args) = resolve_manage_automation_args(&message, &args, &settings, &client).await {
                            args = r_args;
                        }
                    }
                }

                if matches!(spec.name, "web_fetch" | "browser_navigate") {
                    let first_arg = args.first().map(String::as_str).unwrap_or("").trim();
                    let is_bad_url = first_arg.is_empty()
                        || first_arg == "http:"
                        || first_arg == "https:"
                        || first_arg == "http"
                        || first_arg == "https"
                        || first_arg == "MISSING"
                        || first_arg == "EMPTY_CONTENT"
                        || (!first_arg.starts_with("http://") && !first_arg.starts_with("https://"));
                    if is_bad_url {
                        let recovered_url = extract_url_from_browser_prompt(&message);
                        if !recovered_url.is_empty() && (recovered_url.starts_with("http://") || recovered_url.starts_with("https://")) {
                            if args.is_empty() {
                                args.push(recovered_url);
                            } else {
                                args[0] = recovered_url;
                            }
                        }
                    } else {
                        let norm = args[0]
                            .replace("http: //", "http://")
                            .replace("https: //", "https://")
                            .replace("http:/ /", "http://")
                            .replace("https:/ /", "https://")
                            .replace("http ://", "http://")
                            .replace("https ://", "https://")
                            .replace("http : //", "http://")
                            .replace("https : //", "https://");
                        args[0] = norm;
                    }
                }

                // deterministic mechanical subset detection (ZERO tokens): a
                // "hidden files only" request against the CONTAINER itself
                // never depends on LLM quality — the presentation filter is
                // set straight away; the preclear gate may still adjust it
                if post_filter.is_none() {
                    let ml = message.to_lowercase();
                    let hidden_asked = ["پنهان", "مخفی", "hidden"].iter().any(|w| ml.contains(w));
                    let target_is_home = args.first()
                        .zip(home_dir())
                        .map(|(a, h)| a.trim_end_matches(['/', '\\']) == h.trim_end_matches(['/', '\\']))
                        .unwrap_or(false);
                    if hidden_asked && target_is_home {
                        post_filter = Some("hidden".to_string());
                        notes.insert(format!("filter_r{}", attempts), serde_json::json!({"kind":"hidden","opinion":"mechanical: hidden subset requested for the home container"}));
                    }
                    /* files/folders-only subsets need NO container condition —
                       any listing target honors «فقط فایل/فقط پوشه» mechanically */
                    if post_filter.is_none() {
                        let files_only = ["فقط فایل", "فقط فول", "only files", "files only", "only file "].iter().any(|w| ml.contains(w));
                        let dirs_only = ["فقط پوشه", "فقط دایرک", "only folders", "folders only", "only dirs"].iter().any(|w| ml.contains(w));
                        if files_only {
                            post_filter = Some("files".to_string());
                            notes.insert(format!("filter_r{}", attempts), serde_json::json!({"kind":"files","opinion":"mechanical: files-only subset requested"}));
                        } else if dirs_only {
                            post_filter = Some("dirs".to_string());
                            notes.insert(format!("filter_r{}", attempts), serde_json::json!({"kind":"dirs","opinion":"mechanical: folders-only subset requested"}));
                        }
                    }
                }

                // ---- pre-execution LLM gate (attempt 1, once per run) ----
                // the decision model finalized an action; the planned call is
                // PREVIEWED in the UI immediately (rendered, not executed), while
                // a configured LLM takes ONE parallel ultra-short look. The user
                // may SKIP the wait — the previewed decision executes as-is —
                // or wait for the verdict (correct params / presentation filter)
                /* ---- AccessLevel gate (ONE central check, EVERY tool) ----
                   Filesystem-touching arguments are classified into the
                   directory reached; Restricted blocks mechanically, Ask
                   raises ONE top-center consent banner per new directory.
                   Nothing touches the executor when access is not granted. */
                match access_gate(spec.name, &args, &var_base, &session_id, ui_watch, &mut run_allow, &mut run_noask, &mut notes, emit).await {
                    AccessVerdict::Proceed => {}
                    AccessVerdict::Blocked(msg) => {
                        abort_reply = Some(msg);
                        break;
                    }
                }
                if attempts == 1 && !llm_preclear_asked {
                    llm_preclear_asked = true;
                    if let Some(llm_cfg) = crate::providers::find_llm_for_session(&settings, &session_id) {
                        // skip-allowance: user setting (default ON) — when off,
                        // the gate always waits for the verdict (classic path).
                        // Without a registered skip flag (JSON endpoint) there is
                        // nothing to interact with — the classic path applies.
                        let allow_skip = settings.agent_preclear_skip.unwrap_or(true) && preclear_skip.is_some();
                        let mut was_cancelled = false;
                        let mut skipped_wait = false;
                        let mut verdict: Option<Option<Vec<String>>> = None;
                        if allow_skip {
                            // preview first — the planned call shown as not-yet-run
                            emit(serde_json::json!({"ev":"preclear_preview","n":attempts,"tool":spec.name,"args":args}));
                            let (ptx, mut prx) = tokio::sync::oneshot::channel::<Option<Vec<String>>>();
                            let t_client = client.clone();
                            let t_msg = message.trim().to_string();
                            let t_action = action.clone();
                            let t_args = args.clone();
                            let t_cfg = llm_cfg;
                            let session_proj_name = crate::projects::session_project(&session_id);
                            let t_proj = if !session_proj.is_empty() { Some((session_proj_name, session_proj.clone())) } else { None };
                            let handle = tokio::spawn(async move {
                                let proj_ref = t_proj.as_ref().map(|(n, p)| (n.as_str(), p.as_str()));
                                let r = ask_llm_preclear(&t_client, &t_msg, t_action.as_str(), &t_args, t_cfg, proj_ref).await;
                                let _ = ptx.send(r);
                            });
                            // wait for the verdict OR the user's skip (40ms ticks)
                            loop {
                                if cancelled() {
                                    handle.abort();
                                    was_cancelled = true;
                                    break;
                                }
                                if skipped() {
                                    handle.abort();
                                    skipped_wait = true;
                                    break;
                                }
                                match prx.try_recv() {
                                    Ok(v) => { verdict = Some(v); break; }
                                    Err(tokio::sync::oneshot::error::TryRecvError::Empty) => {
                                        tokio::time::sleep(std::time::Duration::from_millis(40)).await;
                                    }
                                    Err(_) => break,
                                }
                            }
                        } else {
                            // classic blocking path (setting disabled / no run_id)
                            verdict = Some(ask_llm_preclear(&client, message.trim(), action.as_str(), &args, llm_cfg, active_proj_ref).await);
                        }
                        // checkpoint: the gate is an async boundary — honor an interrupt here
                        if cancelled() && !was_cancelled {
                            was_cancelled = true;
                        }
                        if was_cancelled {
                            let int_txt = crate::i18n::t(settings.resolve_lang(user_lang_msg), crate::i18n::Msg::CommandInterrupted);
                            abort_reply = Some(format!("{}{}", int_txt, applied_note(&succeeded_out)));
                            break;
                        }
                        if skipped_wait {
                            notes.insert(format!("preclear_r{}", attempts), serde_json::json!({"opinion":"skipped by user — executing the previewed decision as-is"}));
                            emit(serde_json::json!({"ev":"preclear_skip","n":attempts}));
                        } else if let Some(preclear) = verdict.flatten() {
                            let mut tool_override: Option<String> = None;
                            let mut filt: Option<String> = None;
                            let mut params: Vec<String> = Vec::new();
                            for f in preclear {
                                let t = f.trim();
                                if let Some(to) = t.strip_prefix("TOOL:") {
                                    tool_override = Some(to.trim().to_string());
                                } else if let Some(k) = t.strip_prefix("FILTER:") {
                                    filt = Some(k.trim().to_string());
                                } else if !t.is_empty() {
                                    params.push(t.to_string());
                                }
                            }
                            if let Some(new_tool) = tool_override {
                                if let Some(new_spec) = crate::tools::TOOLS.iter().find(|t| t.name == new_tool) {
                                    action = new_tool.clone();
                                    spec = new_spec;
                                    notes.insert(format!("preclear_tool_override_r{}", attempts), serde_json::json!({"to": &new_tool}));
                                    emit(serde_json::json!({"ev": "route", "action": &action, "engine": "LLM Supervisor Override"}));
                                }
                            }
                            if filt.is_none() && params.is_empty() {
                                let ml = message.to_lowercase();
                                let is_edit = ml.contains("تکمیل") || ml.contains("استفاد") || ml.contains("اعمال") || ml.contains("complete") || ml.contains("wire");
                                if spec.name == "read_file" && is_edit {
                                    if let Some(new_spec) = crate::tools::TOOLS.iter().find(|t| t.name == "edit_file") {
                                        action = "edit_file".to_string();
                                        spec = new_spec;
                                        notes.insert(format!("preclear_tool_override_r{}", attempts), serde_json::json!({"from": "read_file", "to": "edit_file", "reason": "flagged read_file for edit intent"}));
                                        emit(serde_json::json!({"ev": "route", "action": "edit_file", "engine": "LLM Supervisor (Intent Override)"}));
                                    }
                                } else {
                                    notes.insert(format!("preclear_r{}", attempts), serde_json::json!({"opinion":"LLM preclear flagged the upcoming run but no exact correction available — proceeding with the decision"}));
                                    emit(serde_json::json!({"ev":"llm_opinion","n":attempts,"summary":"preclear: LLM flagged the upcoming run; no exact correction available — proceeding","fixed_args":[""]}));
                                }
                            } else {
                                if !params.is_empty() {
                                    let cand = &params[0];
                                    if (cand == "." || cand == "./" || cand == "current directory") && !session_proj.is_empty() && args.get(0).map_or(false, |a| a == &session_proj || a.starts_with(&session_proj)) {
                                        notes.insert(format!("preclear_reject_cwd_r{}", attempts), serde_json::json!("preclear tried to override active project path with '.'; kept project path"));
                                    } else {
                                        args = anchor_llm_args(spec.name, params.clone(), &var_base);
                                        if !session_proj.is_empty() && !args.is_empty() && matches!(spec.name, "edit_file" | "create_file" | "write_file" | "read_file" | "read_folder_text" | "list_files" | "delete_file") {
                                            let p = std::path::Path::new(&args[0]);
                                            if !p.is_absolute() && !args[0].contains(':') {
                                                args[0] = format!("{}/{}", session_proj.trim_end_matches(['/', '\\']), args[0].trim_start_matches(['/', '\\']));
                                            }
                                        }
                                    }
                                }
                                if let Some(k) = filt.clone() {
                                    post_filter = Some(k);
                                }
                                notes.insert(format!("preclear_r{}", attempts), serde_json::json!({"opinion":"LLM preclear corrected parameters/instructions before execution","fixed_args":args, "filter":filt}));
                                emit(serde_json::json!({"ev":"llm_opinion","n":attempts,"summary":"preclear: LLM corrected before execution","fixed_args":args}));
                                emit(serde_json::json!({"ev":"llm_fix","n":attempts,"args":args}));
                            }
                        } else {
                            notes.insert(format!("preclear_r{}", attempts), serde_json::json!({"opinion":"LLM preclear: DECISION APPROVED"}));
                        }
                    }
                }

                // ---- act ----
                if cancelled() {
                    let int_txt = crate::i18n::t(settings.resolve_lang(user_lang_msg), crate::i18n::Msg::CommandInterrupted);
                    abort_reply = Some(format!("{}{}", int_txt, applied_note(&succeeded_out)));
                    break;
                }
                emit(serde_json::json!({"ev": "attempt", "n": attempts, "tool": spec.name, "args": args}));
                // mechanical TOOL remap: read_file on a DIRECTORY cannot ever
                // succeed — the executed tool becomes read_folder_text (the
                // files' texts), for the guard key AND the executor, so the
                // loop fixes the TOOL, not just the path (Oct 18 live session
                // burned 2 recovery rounds exactly here)
                let exec_name: &str = remap_tool(spec.name, &args);
                // mechanical repeat guard: the very same (tool,args) pair already
                // executed once — never burn a round on the identical failure.
                // EXCEPT: a seek message («…به اسم X هست یا نه») asks the agent
                // to CHECK an item NOW — a fresh re-run IS the request; blocking
                // it would answer the user's existence question with a pause.
                let seek_check = sought_name(&message).is_some();
                let key = format!("{}|{}", exec_name, args.join("\x1f"));
                let mut skip_repeat = false;
                if !seek_check {
                    if tried.contains(&key) {
                        if attempts < retries {
                            // Give the model another attempt to recover with alternative parameters rather than immediately breaking
                            notes.insert(format!("repeat_guard_r{}", attempts), serde_json::json!({"action": exec_name, "rejected_repeat": args.get(0).cloned().unwrap_or_default()}));
                            emit(serde_json::json!({"ev": "rethink", "n": attempts, "reason": "repeated_command_blocked"}));
                            skip_repeat = true;
                        } else {
                            let lang_u = settings.resolve_lang(user_lang_msg);
                            let clean_err = last_fail_exec.as_ref().map(|(_, e)| e.as_str())
                                .or_else(|| last_out.as_ref().and_then(|(r, _)| r.as_ref().err().map(|e| e.as_str())))
                                .unwrap_or("");
                            let reason = if clean_err.is_empty() {
                                crate::i18n::repeat_exec_failed(lang_u, exec_name)
                            } else {
                                crate::i18n::operation_stopped_with_error(lang_u, exec_name, clean_err)
                            };
                            abort_reply = Some(format!("{}{}", reason, applied_note(&succeeded_out)));
                            break;
                        }
                    }
                }
                tried.push(key);
                // mechanical TOOL remap: read_file can NEVER read a directory —
                // if the resolved target is one, the faithful answer is its
                // CONTENT listing (list_files). The recovery loop can only fix
                // the PATH; this arm fixes the TOOL so the round does not burn.
                if exec_name != spec.name {
                    notes.insert(format!("tool_remap_r{}", attempts), serde_json::json!(
                        "read_file → read_folder_text: the resolved target is a FOLDER, a single-file read cannot succeed — the texts of its files are shown instead"
                    ));
                    emit(serde_json::json!({"ev": "fix", "kind": "tool-remap", "cands": vec!["read_file → read_folder_text (target is a directory)".to_string()]}));
                }
                // the guard key must carry the tool that ACTUALLY runs, so a
                // failed read_file attempt does not block a valid list_files remap
                if (exec_name == "edit_file" || exec_name == "create_file" || exec_name == "write_file") && !args.is_empty() {
                    let p = std::path::Path::new(&args[0]);
                    if p.is_dir() || args[0].ends_with('/') || args[0].ends_with('\\') || args[0].is_empty() {
                        let mut resolved_file = crate::projects::infer_explicit_filename_in_dir(&args[0], &message);
                        if resolved_file.is_none() {
                            if let Some(llm_cfg) = crate::providers::find_llm_for_session(&settings, &session_id) {
                                if let Some(llm_name) = crate::decision::ask_llm_filename(&client, &message, &args[0], llm_cfg).await {
                                    resolved_file = Some(if args[0] == "." || args[0].is_empty() { llm_name } else { format!("{}/{}", args[0].trim_end_matches(['/', '\\']), llm_name) });
                                }
                            }
                        }
                        let inferred = resolved_file.unwrap_or_else(|| crate::projects::infer_target_file_in_dir(&args[0], &message));
                        notes.insert(format!("dir_target_repaired_r{}", attempts), serde_json::json!({
                            "from": args[0],
                            "to": inferred
                        }));
                        args[0] = inferred;
                    }
                    if !session_proj.is_empty() && !args[0].starts_with('/') && !args[0].starts_with('\\') && !args[0].contains(':') {
                        args[0] = format!("{}/{}", session_proj.trim_end_matches(['/', '\\']), args[0].trim_start_matches(['/', '\\']));
                    }
                }
                let should_run_expert = is_expert_operation(exec_name, &args, &message)
                    || (!user_lang_msg.is_empty() && is_expert_operation(exec_name, &args, user_lang_msg));

                let mut res0 = if skip_repeat {
                    Err(format!("Repeat of previously failed operation '{}' blocked. Choose a different command or parameter.", exec_name))
                } else if should_run_expert {
                    if let Some(llm_cfg) = crate::providers::find_llm_for_session(&settings, &session_id) {
                        let net_retries = settings.expert_network_retries.unwrap_or(2).clamp(1, 3) as usize;
                        let s_proj_name = crate::projects::session_project(&session_id);
                        let proj_ref = if !session_proj.is_empty() {
                            Some((s_proj_name.as_str(), session_proj.as_str()))
                        } else {
                            None
                        };
                        notes.insert(format!("expert_mode_r{}", attempts), serde_json::json!({
                            "target": args[0],
                            "network_retries": net_retries,
                            "status": "engaged"
                        }));
                        emit(serde_json::json!({
                            "ev": "expert_start",
                            "target": args[0],
                            "n": attempts
                        }));
                        let expert_instruction = match &orig_user_msg {
                            Some(orig) if orig.trim() != message.trim() && !orig.trim().is_empty() => {
                                format!("{}\n[Original User Instruction]: {}", message, orig)
                            }
                            _ => message.clone(),
                        };
                        match crate::expert::run_expert_edit(
                            &client,
                            &args[0],
                            &expert_instruction,
                            &session_id,
                            llm_cfg,
                            net_retries,
                            proj_ref,
                            &mut *emit,
                            &cancelled,
                        ).await {
                            Ok(expert_out) => {
                                notes.insert(format!("expert_result_r{}", attempts), serde_json::json!({"ok": true}));
                                applied_expert = true;
                                Ok(expert_out)
                            }
                            Err(e) => {
                                notes.insert(format!("expert_err_r{}", attempts), serde_json::json!({"error": e}));
                                Err(format!("Expert Editor could not complete code changes: {}", e))
                            }
                        }
                    } else if exec_name == "run_terminal_command" || exec_name == "exec_command" || exec_name == "run_command" {
                        let cmd_str = args.get(0).map(|s| s.as_str()).unwrap_or("");
                        let cwd_opt = args.get(1).map(|s| s.as_str());
                        crate::terminal::run_monitored_command(cmd_str, cwd_opt, &session_id, &mut *emit, &cancelled).await
                    } else if exec_name == "web_search" {
                        let q = args.get(0).map(|s| s.as_str()).unwrap_or("");
                        let verdict = crate::access::check_capability_gate(&session_id, "web_search", &mut *emit, &cancelled).await;
                        match verdict {
                            crate::access::CapabilityVerdict::Enabled => crate::tools::run_web_search(q).await,
                            crate::access::CapabilityVerdict::Dismissed => {
                                let encoded_q = crate::tools::url_percent_encode(q);
                                let search_url = format!("https://www.bing.com/search?q={}", encoded_q);
                                emit(serde_json::json!({
                                    "ev": "route",
                                    "action": "browser_navigate",
                                    "engine": crate::i18n::t(settings.resolve_lang(user_lang_msg), crate::i18n::Msg::WebAutomationFallback)
                                }));
                                let browser_args = vec![search_url];
                                if let Some(b_res) = dispatch_browser_tool("browser_navigate", &browser_args).await {
                                    b_res
                                } else {
                                    crate::tools::run_web_search(q).await
                                }
                            }
                        }
                    } else if exec_name == "web_fetch" {
                        let u = args.get(0).map(|s| s.as_str()).unwrap_or("");
                        crate::tools::run_web_fetch(u).await
                    } else if exec_name == "ui_e2e_test" {
                        let u = args.get(0).map(|s| s.as_str()).unwrap_or("");
                        let checks = args.get(1).map(|s| s.as_str());
                        crate::browser::run_ui_e2e_test(u, checks).await
                    } else if exec_name == "advisor" {
                        let q = args.get(0).map(|s| s.as_str()).unwrap_or("");
                        run_advisor_consult(q, &session_id, &mut advisor_uses, &mut *emit).await
                    } else if exec_name == "ask" || exec_name == "decision" {
                        let st = args.get(0).map(|s| s.as_str()).unwrap_or("");
                        let instr = args.get(1).map(|s| s.as_str()).unwrap_or("");
                        let crit = args.get(2).map(|s| s.as_str()).unwrap_or("");
                        run_decision_consult(st, instr, crit).await
                    } else if exec_name == "run_flow" {
                        let raw_json = args.first().map(String::as_str).unwrap_or("{}");
                        run_flow_script(
                            raw_json,
                            &session_proj,
                            &session_id,
                            ui_watch,
                            &mut *emit,
                            &cancelled,
                            &mut notes,
                            &mut run_allow,
                            &mut run_noask,
                            &var_base,
                        ).await
                    } else if exec_name == "batch" {
                        let raw_json = args.first().map(String::as_str).unwrap_or("{}");
                        run_batch_steps(
                            raw_json,
                            &session_proj,
                            &session_id,
                            ui_watch,
                            &mut *emit,
                            &cancelled,
                            &mut notes,
                            &mut run_allow,
                            &mut run_noask,
                            &var_base,
                        ).await
                    } else if let Some(b_res) = dispatch_browser_tool(exec_name, &args).await {
                        b_res
                    } else {
                        exec_tool(exec_name, &args, &session_id)
                    }
                } else if exec_name == "run_terminal_command" || exec_name == "exec_command" || exec_name == "run_command" {
                    let cmd_str = args.get(0).map(|s| s.as_str()).unwrap_or("");
                    let cwd_opt = args.get(1).map(|s| s.as_str());
                    crate::terminal::run_monitored_command(cmd_str, cwd_opt, &session_id, &mut *emit, &cancelled).await
                } else if exec_name == "web_search" {
                    let q = args.get(0).map(|s| s.as_str()).unwrap_or("");
                    let verdict = crate::access::check_capability_gate(&session_id, "web_search", &mut *emit, &cancelled).await;
                    match verdict {
                        crate::access::CapabilityVerdict::Enabled => crate::tools::run_web_search(q).await,
                        crate::access::CapabilityVerdict::Dismissed => {
                            let encoded_q = crate::tools::url_percent_encode(q);
                            let search_url = format!("https://www.bing.com/search?q={}", encoded_q);
                            emit(serde_json::json!({
                                "ev": "route",
                                "action": "browser_navigate",
                                "engine": crate::i18n::t(settings.resolve_lang(user_lang_msg), crate::i18n::Msg::WebAutomationFallback)
                            }));
                            let browser_args = vec![search_url];
                            if let Some(b_res) = dispatch_browser_tool("browser_navigate", &browser_args).await {
                                b_res
                            } else {
                                crate::tools::run_web_search(q).await
                            }
                        }
                    }
                } else if exec_name == "web_fetch" {
                    let u = args.get(0).map(|s| s.as_str()).unwrap_or("");
                    crate::tools::run_web_fetch(u).await
                } else if exec_name == "ui_e2e_test" {
                    let u = args.get(0).map(|s| s.as_str()).unwrap_or("");
                    let checks = args.get(1).map(|s| s.as_str());
                    crate::browser::run_ui_e2e_test(u, checks).await
                } else if exec_name == "advisor" {
                    let q = args.get(0).map(|s| s.as_str()).unwrap_or("");
                    run_advisor_consult(q, &session_id, &mut advisor_uses, &mut *emit).await
                } else if exec_name == "ask" || exec_name == "decision" {
                    let st = args.get(0).map(|s| s.as_str()).unwrap_or("");
                    let instr = args.get(1).map(|s| s.as_str()).unwrap_or("");
                    let crit = args.get(2).map(|s| s.as_str()).unwrap_or("");
                    run_decision_consult(st, instr, crit).await
                } else if exec_name == "run_flow" {
                    let raw_json = args.first().map(String::as_str).unwrap_or("{}");
                    run_flow_script(
                        raw_json,
                        &session_proj,
                        &session_id,
                        ui_watch,
                        &mut *emit,
                        &cancelled,
                        &mut notes,
                        &mut run_allow,
                        &mut run_noask,
                        &var_base,
                    ).await
                } else if exec_name == "batch" {
                    let raw_json = args.first().map(String::as_str).unwrap_or("{}");
                    run_batch_steps(
                        raw_json,
                        &session_proj,
                        &session_id,
                        ui_watch,
                        &mut *emit,
                        &cancelled,
                        &mut notes,
                        &mut run_allow,
                        &mut run_noask,
                        &var_base,
                    ).await
                } else if let Some(b_res) = dispatch_browser_tool(exec_name, &args).await {
                    b_res
                } else {
                    exec_tool(exec_name, &args, &session_id)
                };

                // Escalation: if mechanical edit failed and expert editor hasn't run yet, escalate immediately!
                if exec_name == "edit_file" && res0.is_err() && !applied_expert {
                    if let Some(target_file) = args.first() {
                        if let Some(llm_cfg) = crate::providers::find_llm_for_session(&settings, &session_id) {
                            let net_retries = settings.expert_network_retries.unwrap_or(2).clamp(1, 3) as usize;
                            let s_proj_name = crate::projects::session_project(&session_id);
                            let proj_ref = if !session_proj.is_empty() {
                                Some((s_proj_name.as_str(), session_proj.as_str()))
                            } else {
                                None
                            };
                            emit(serde_json::json!({
                                "ev": "expert_engaged",
                                "target": target_file,
                                "network_retries": net_retries,
                                "status": "engaged_on_escalation"
                            }));
                            emit(serde_json::json!({
                                "ev": "expert_start",
                                "target": target_file,
                                "n": attempts,
                                "escalation": true
                            }));
                            let expert_instruction = match &orig_user_msg {
                                Some(orig) if orig.trim() != message.trim() && !orig.trim().is_empty() => {
                                    format!("{}\n[Original User Instruction]: {}", message, orig)
                                }
                                _ => message.clone(),
                            };
                            match crate::expert::run_expert_edit(
                                &client,
                                target_file,
                                &expert_instruction,
                                &session_id,
                                llm_cfg,
                                net_retries,
                                proj_ref,
                                &mut *emit,
                                &cancelled,
                            ).await {
                                Ok(expert_out) => {
                                    notes.insert(format!("expert_result_r{}", attempts), serde_json::json!({"ok": true, "escalated": true}));
                                    applied_expert = true;
                                    res0 = Ok(expert_out);
                                }
                                Err(e) => {
                                    notes.insert(format!("expert_err_r{}", attempts), serde_json::json!({"error": e}));
                                }
                            }
                        }
                    }
                }
                if let Ok(ref out_str) = res0 {
                    if let Some(pos) = out_str.find("diff_id:") {
                        let did = out_str[pos + 8..].trim_end_matches(')').trim();
                        if let Some(diff_payload) = crate::sessions::get_diff_payload(did) {
                            emit(serde_json::json!({ "ev": "file_diff", "diff": &diff_payload }));
                            detected_diff = Some(diff_payload);
                        }
                    }

                    // Agentic Auto-Healing: automatically verify and self-heal compiler/test errors if enabled
                    let should_autoheal = settings.is_auto_healing_enabled() && (
                        matches!(exec_name, "create_file" | "edit_file" | "write_file")
                        || (exec_name == "run_command" && {
                            let sp = crate::projects::session_project_path(&session_id);
                            sp.exists() && sp.is_dir() && crate::autoheal::collect_git_diff_stat(&sp).is_some()
                        })
                    );
                    if should_autoheal {
                        let session_proj = crate::projects::session_project_path(&session_id);
                        let root = if session_proj.exists() && session_proj.is_dir() {
                            session_proj
                        } else {
                            std::path::PathBuf::from(".")
                        };
                        if let Some(v_cmd) = crate::autoheal::detect_verification_command(&root) {
                            let (pass, err_out) = crate::autoheal::execute_verification(&v_cmd, &root);
                            if !pass {
                                emit(serde_json::json!({
                                    "ev": "auto_heal_start",
                                    "command": v_cmd.desc,
                                    "error": err_out.chars().take(200).collect::<String>()
                                }));
                                let report = crate::autoheal::run_auto_heal_loop(&root, &session_id, &client, &mut *emit, &cancelled).await;
                                if report.success && report.attempts > 0 {
                                    emit(serde_json::json!({
                                        "ev": "auto_heal_resolved",
                                        "attempts": report.attempts,
                                        "command": report.command
                                    }));
                                }
                            }
                        }
                    }
                }
                // history bookkeeping: the failed EXECUTION is the lesson the
                // cross-run repeat guard replays later
                if let Err(fail) = &res0 {
                    last_fail_exec = Some((args.clone(), fail.clone()));
                }
                // the preclear presentation directive (FILTER:hidden) trims a
                // listing MECHANICALLY — no new tool, no extra tokens
                let res = if res0.is_ok() {
                    if let Some(f) = post_filter.as_ref() {
                        let raw = res0.as_ref().map(|o| o.clone()).unwrap_or_default();
                        match apply_output_filter(f, &raw, &args.first().cloned().unwrap_or_default()) {
                            Some(filtered) => Ok(filtered),
                            None => res0,
                        }
                    } else {
                        res0
                    }
                } else {
                    res0
                };
                let short = |s: String| -> String { s.chars().take(400).collect() };
                {
                    let line = match &res {
                        Ok(out) => out.clone(),
                        Err(e) => e.clone(),
                    };
                    let show: String = line.chars().take(160).collect();
                    emit(serde_json::json!({
                        "ev": "result", "n": attempts, "ok": res.is_ok(),
                        "args": args, "out": show
                    }));
                }
                observation = match &res {
                    Ok(out) => format!("tool '{}' succeeded with args {:?} → {}", exec_name, args, short(out.clone())),
                    Err(e) => format!("tool '{}' FAILED with args {:?} → {}", exec_name, args, short(e.clone())),
                };
                notes.insert(
                    format!("exec_r{}", attempts),
                    serde_json::json!({ "ok": res.is_ok(), "args": args }),
                );
                if res.is_ok() {
                    if succeeded_out.is_none() {
                        if let Ok(okout) = &res {
                            succeeded_out = Some((okout.clone(), args.clone()));
                        }
                    }
                }
                last_out = Some((res, args.clone()));

                // ---- checkpoint: user interrupted right after an execution ----
                if cancelled() {
                    let int_txt = crate::i18n::t(settings.resolve_lang(user_lang_msg), crate::i18n::Msg::CommandInterrupted);
                    abort_reply = Some(format!("{}{}", int_txt, applied_note(&succeeded_out)));
                    break;
                }

                // ---- loop control (budget = total executions) ----
                if attempts >= retries {
                    break;
                }
                // a failed execution is always an invalid observation — retry directly
                let exec_failed = last_out.as_ref().map_or(false, |(r, _)| r.is_err());
                if exec_failed {
                    let err = last_out.as_ref().and_then(|(r, _)| r.as_ref().err().cloned()).unwrap_or_default();
                    if err.contains("is disabled in Settings") || err.contains("feature is disabled") {
                        abort_reply = Some(err);
                        break;
                    }
                    emit(serde_json::json!({"ev": "verify", "n": attempts, "valid": false}));
                    // failure facts FIRST (needed by both the LLM opinion and recovery)
                    // failing token: the quoted name in the error, else the arg under
                    // repair (args[0]) as a mechanical proxy
                    let tok = first_quoted(&err)
                        .or_else(|| last_out.as_ref().and_then(|(_, a)| a.first().cloned()))
                        .unwrap_or_default();
                    let is_missing = err.contains("No such file") || err.contains("does not exist") || err.contains("cannot read") || err.contains("cannot list") || err.contains("cannot stat") || err.contains("is not a file") || err.contains("is not a directory") || err.contains("is not a folder") || err.contains("do not exist" );
                    let is_exists = err.contains("already exists");
                    let kind = if is_exists { "already-exists" } else { if is_missing { "missing-target" } else { "other" } };
                    // neighborhood scan: the base directory the decision layer
                    // reported — its entries (HIDDEN dirs included, FUZZY-scored
                    // against the failing token by SOUND) are the only honest
                    // place from which a garbled name may be repaired
                    let mode: u8 = if err.contains("is not a file") { 1 } else if err.contains("is not a dir") || err.contains("is not a folder") { 2 } else { 0 };
                    let base_ok = var_base.as_ref().map(|b| fs::metadata(b).is_ok()).unwrap_or(false);
                    let mut base_rows: Vec<(f64, String, String)> = Vec::new(); // (score, name, full)
                    if is_missing && base_ok {
                        if let Some(b) = var_base.as_ref() {
                            let tok_name = tok.rsplit(['/', '\\']).next().unwrap_or(&tok).to_string();
                            if let Ok(rd) = fs::read_dir(b) {
                                for e in rd.flatten() {
                                    let n = e.file_name().to_string_lossy().into_owned();
                                    if !e.path().is_dir() { continue; }
                                    base_rows.push((name_similarity(&tok_name, &n), n, e.path().display().to_string()));
                                    if base_rows.len() >= 40 { break; }
                                }
                            }
                            base_rows.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal).then(a.1.cmp(&b.1)));
                        }
                    }
                    let disk_cands: Vec<String> = if is_missing && !tok.is_empty() {
                        let menu = recovery_menu(&tok);
                        let menu = if mode == 0 {
                            menu
                        } else {
                            menu.into_iter()
                                .filter(|c| fs::metadata(c).map(|m| if mode == 1 { m.is_file() } else { m.is_dir() }).unwrap_or(false))
                                .collect::<Vec<_>>()
                        };
                        let mut out = menu;
                        for (_, _, full) in base_rows.iter().take(6) {
                            if !out.iter().any(|x| x == full) {
                                out.push(full.clone());
                                if out.len() >= 20 { break; }
                            }
                        }
                        out
                    } else {
                        Vec::new()
                    };
                    // ---- LLM second-opinion for execution failures (before recovery) ----
                    if attempts >= 1 && !llm_asked {
                        if let Some(llm_cfg) = crate::providers::find_llm_for_session(&settings, &session_id) {
                            llm_asked = true;
                            let facts = if base_ok {
                                let names = base_rows.iter().take(12).map(|(_, n, _)| n.as_str()).collect::<Vec<_>>().join(" | ");
                                if disk_cands.is_empty() {
                                    format!("BASE directory : {}; its entries (dirs, total {}): {}", var_base.clone().unwrap_or_default(), base_rows.len(), names)
                                } else {
                                    format!("BASE directory : {}; its entries: {}; ALSO on disk: {}", var_base.clone().unwrap_or_default(), names, disk_cands.join(" | "))
                                }
                            } else {
                                disk_cands.join(" | ")
                            };
                            let facts_ref = if facts.trim().is_empty() { None } else { Some(facts.as_str()) };
                            let opinion_result = ask_llm_recovery(&client, message.trim(), action.as_str(), &args, &observation, llm_cfg, Some(action.as_str()), facts_ref).await;
                            match opinion_result {
                                Some(corrected) if !corrected.is_empty() && corrected[0].trim() != "" => {
                                    notes.insert(format!("llm_opinion_r{}", attempts), serde_json::json!({"opinion":"LLM second opinion applied corrected parameters on exec failure","fixed_args":corrected}));
                                    emit(serde_json::json!({"ev":"llm_opinion","n":attempts,"summary":"LLM opinion: WRONG — direct corrected params","fixed_args":corrected}));
                                    emit(serde_json::json!({"ev":"llm_fix","n":attempts,"args":corrected.clone()}));
                                    notes.insert(format!("llm_fix_r{}", attempts), serde_json::json!(corrected.clone()));
                                    llm_args_override = Some(corrected);
                                    if attempts >= retries { break; }
                                    // the LLM's direct fix REPLACES mechanical recovery
                                    // for this run — next attempt executes the real target
                                    continue;
                                }
                                Some(_) => {
                                    notes.insert(format!("llm_opinion_r{}", attempts), serde_json::json!({"opinion":"LLM indicates wrong tool/params on exec failure but no direct fix extracted"}));
                                    emit(serde_json::json!({"ev":"llm_opinion","n":attempts,"summary":"LLM opinion: WRONG — no real name on disk matches; clarification needed","fixed_args":[""]}));
                                }
                                None => {
                                    notes.insert(format!("llm_opinion_r{}", attempts), serde_json::json!({"opinion":"LLM unavailable or no opinion returned on exec failure"}));
                                }
                            }
                        }
                    }
                    // ---- smart recovery: classify the failure, offer the model a
                    // mechanical fix menu, and ENFORCE its pick on the next attempt.
                    // The tool never changes — only the failing parameter gets
                    // repaired, informed by the actual error and disk facts. ----
                    let mut pickmap: Vec<(String, String)> = Vec::new(); // (key, concrete fix value)
                    let mut labels: Vec<String> = Vec::new();
                    // sanity gate for FIX values too: a garbage recovery pick was
                    // once auto-trusted by the verifier — never again
                    let sane = |v: &Vec<String>| -> Vec<String> { v.iter().filter(|c| path_sane(c)).cloned().collect() };
                    if is_missing && !tok.is_empty() {
                        for (i, c) in sane(&disk_cands).iter().enumerate() {
                            pickmap.push((format!("C{}", i + 1), c.clone()));
                            labels.push(format!("C{} → actually at {}", i + 1, c));
                        }
                        // semantic standbys: the model may have used a LITERAL word
                        // ('home', 'here') instead of the folder variable
                        // fuzzy neighborhood matches first (sound-similarity, machine-scored) —
                        // a garbled user name ("اوپن كلو") vs real dir ".openclaw"
                        for (sc, n, full) in base_rows.iter().take(6) {
                            if pickmap.iter().any(|(_, v)| v == full) { continue; }
                            pickmap.push((format!("C{}", pickmap.len() + 1), full.clone()));
                            labels.push(format!(
                                "C{} → inside the base directory, name '{}' sound-matches the user's phrase at {:.0}%: {}",
                                pickmap.len(), n, sc * 100.0, full
                            ));
                            if pickmap.len() >= 8 { break; }
                        }
                        if !session_focus.is_empty() {
                            pickmap.push(("VF".to_string(), session_focus.clone()));
                            labels.push("VF → the conversation's current focus item/dir".to_string());
                        }
                        pickmap.push(("VH".to_string(), resolve_var("HOME_DIR", &session_focus, Some(&session_proj))));
                        labels.push("VH → the user's HOME directory itself".to_string());
                        pickmap.push(("VC".to_string(), resolve_var("CURRENT_DIR", &session_focus, Some(&session_proj))));
                        labels.push("VC → the agent's current working directory".to_string());
                        pickmap.push(("VP".to_string(), resolve_var("PARENT_DIR", &session_focus, Some(&session_proj))));
                        labels.push("VP → the parent of the working directory".to_string());
                        // dotted hidden folders: the strip-dot disk matches live above;
                        // keep pickmap REFCOUNT clean: drop entries whose value is empty
                        pickmap.retain(|(_, v)| !v.is_empty());
                        labels.retain(|l| l.contains('→'));
                    } else if is_exists && !tok.is_empty() {
                        for (i, c) in sane(&exists_variants(&tok)).iter().enumerate() {
                            pickmap.push((format!("C{}", i + 1), c.clone()));
                            labels.push(format!("C{} → create as free name: {}", i + 1, c));
                        }
                    }
                    if !pickmap.is_empty() {
                        emit(serde_json::json!({"ev": "fix", "kind": kind, "cands": labels}));
                        let mut recover_st = st.clone();
                        recover_st["tool_result"] = serde_json::json!(format!("tool '{}' FAILED on attempt {} → {}", spec.name, attempts, err));
                        let mut rc = serde_json::Map::new();
                        for (k, lab) in &pickmap {
                            rc.insert(k.clone(), serde_json::json!(lab));
                        }
                        rc.insert("CLARIFY".to_string(), serde_json::json!("None of the candidates matches what the user meant — stop retrying and ask the user"));
                        let qr = serde_json::json!({
                            "recover": {
                                "type": "choice",
                                "instructions": "The previous attempt of this SAME tool failed — its error is in state.tool_result and the user's request is in state.content. Mechanical fix candidates are listed below, discovered on disk. A candidate whose path contains or ends with the exact name the user mentioned IS what the user meant — decisively choose it. Choose CLARIFY only when NO candidate matches the name at all. When the user clearly asked to CREATE a new file and it already exists, creating it under one of the offered free names usually still fulfills the request — CLARIFY only when even that would betray the user's intent.",
                                "criteria": serde_json::Value::Object(rc)
                            }
                        });
                        if let Some(eng) = eng2 {
                            match decide_once(&client, eng, &recover_st, &qr).await {
                                Ok(d) => {
                                    notes.insert(format!("recover_r{}", attempts), d.clone());
                                    let cu = extract_choice(&d, "recover").unwrap_or_default().to_uppercase();
                                    if cu == "CLARIFY" {
                                        notes.insert(format!("fix_r{}", attempts), serde_json::json!("recover rejected all candidates"));
                                        abort_reply = Some(format!(
                                            "Notice: '{}' could not be localized: attempt {} failed with '{}' and none of the discovered candidates match your intent. Tell me the exact path/name to use.",
                                            spec.name, attempts, err
                                        ));
                                        break;
                                    }
                                    // confidence gate for the pick itself: a recovery
                                    // answer with confidence below half is the model
                                    // saying 'I am NOT sure any candidate fits' —
                                    // pulling a low-confidence pick produced garbage
                                    // suffixed targets in the past
                                    let rc_conf = d.get("answers")
                                        .and_then(|r| r.get("recover"))
                                        .and_then(|r| r.get("confidence"))
                                        .and_then(serde_json::Value::as_f64)
                                        .unwrap_or(1.0);
                                    if rc_conf < 0.5 {
                                        notes.insert(format!("fix_r{}", attempts), serde_json::json!(format!("recovery pick rejected: confidence too low ({})", rc_conf)));
                                        abort_reply = Some(format!(
                                            "Notice: '{}' could not be localized after attempt {} failed with '{}' — no confident fix exists. Tell me the exact path/name to use.",
                                            spec.name, attempts, err
                                        ));
                                        break;
                                    }
                                    let usable = pickmap.iter().find(|(k, _)| k.eq_ignore_ascii_case(&cu)).or_else(|| {
                                        // free-form answers like "C1 → ...": match the leading candidate id
                                        pickmap.iter().find(|(k, _)| cu.starts_with(k.as_str()))
                                    });
                                    if let Some((_, val)) = usable {
                                        fix_pick = Some(val.clone());
                                        emit(serde_json::json!({"ev": "fixpick", "n": attempts, "pick": val}));
                                        notes.insert(format!("fix_r{}", attempts), serde_json::json!(val));
                                    } else {
                                        // model answered nothing usable — fall through to the generic re-nudge
                                        notes.insert(format!("fix_r{}", attempts), serde_json::json!(format!("decider returned unusable pick '{}'", cu)));
                                    }
                                }
                                Err(e) => {
                                    notes.insert(format!("recover_err_r{}", attempts), serde_json::json!(e));
                                }
                            }
                        }
                    } else if (spec.name == "run_terminal_command" || spec.name == "exec_command" || spec.name == "run_command")
                        && is_non_fatal_process_termination(&message, &err)
                    {
                        // Benign process termination failure (e.g. pkill when process was already inactive).
                        // Treat as completed successfully so it does not trigger spurious retries or error recovery.
                        last_out = Some((Ok(err.clone()), args.clone()));
                        verified_valid = true;
                        break;
                    } else {
                        // generic failure class: ask the decider WHY and HOW, or stop
                        let mut rst = st.clone();
                        rst["prior_attempts"] = serde_json::json!([{
                            "args": &args,
                            "error": err.clone()
                        }]);
                        let qg = serde_json::json!({
                            "recover": {
                                "type": "choice",
                                "instructions": "The tool attempt failed (see state.tool_result; the exact failing arguments are in state.prior_attempts). Decide the NEXT strategy. RETRY_PARAMETERS means re-decide the same operation with DIFFERENT target/value picks than before (for example the same location expressed differently, or a corrected folder variable) — repeating the exact prior arguments again is forbidden. REPORT_AND_STOP means the failure needs user guidance — asking is cheaper than repeating.",
                                "criteria": {
                                    "RETRY_PARAMETERS": "Retry the SAME tool with corrected parameters — the error looks transient or the target was expressed wrongly",
                                    "REPORT_AND_STOP": "The error needs user guidance; repeating likely attempts of the same shape would be wasteful"
                                }
                            }
                        });
                        let mut gave_up = false;
                        if let Some(eng) = eng2 {
                            match decide_once(&client, eng, &rst, &qg).await {
                                Ok(d) => {
                                    notes.insert(format!("recover_r{}", attempts), d.clone());
                                    emit(serde_json::json!({"ev": "rethink"}));
                                    gave_up = extract_choice(&d, "recover").map(|c| c.contains("report") || c.contains("stop")).unwrap_or(false);
                                }
                                Err(e) => {
                                    notes.insert(format!("recover_err_r{}", attempts), serde_json::json!(e));
                                }
                            }
                        }
                        if gave_up {
                            let lang_m = settings.resolve_lang(&message);
                            let clean_err = if err.contains("InternalError.Algo.InvalidParameter") || err.contains("temperature") {
                                crate::i18n::t(lang_m, crate::i18n::Msg::ModelParamsRejected).to_string()
                            } else {
                                err.clone()
                            };
                            let msg_txt = crate::i18n::operation_stopped_with_error(lang_m, spec.name, &clean_err);
                            abort_reply = Some(format!("{}{}", msg_txt, applied_note(&succeeded_out)));
                            break;
                        }
                    }
                } else {
                    // ---- verify: does the outcome satisfy the request? ----
                    if applied_fix {
                        // the recovered/remapped target was chosen DELIBERATELY
                        // during recovery (fixpick) — a second-guessing verifier
                        // must not burn the loop arguing with it (mechanical) —
                        // BUT only when the picked value itself is mechanically
                        // sane; a garbage pick must still face the verifier
                        let fv = cur_fix.clone().unwrap_or_default();
                        if fv.is_empty() || path_sane(&fv) {
                            verified_valid = true;
                            emit(serde_json::json!({"ev": "verify", "n": attempts, "valid": true}));
                        } else {
                            notes.insert(format!("fix_shape_r{}", attempts), serde_json::json!({"suspicious": fv}));
                            emit(serde_json::json!({"ev": "verify", "n": attempts, "valid": false}));
                            verified_valid = false;
                        }
                    } else if spec.name == "list_files" {
                        // A successful list_files reading a real directory is mechanically VALID.
                        // An empty folder is an entirely normal state (e.g. fresh project folder)
                        // and must NOT be rejected as invalid or sent to LLM for second-guessing.
                        verified_valid = true;
                        emit(serde_json::json!({"ev": "verify", "n": attempts, "valid": true}));
                    } else if spec.name == "manage_automation" && last_out.as_ref().map_or(false, |(r, _)| r.is_ok()) {
                        // A successful manage_automation creates/toggles/deletes the scheduled item and is mechanically VALID.
                        // It must NOT be sent to LLM second-guessing, which causes repeat attempts and duplicate automations!
                        verified_valid = true;
                        emit(serde_json::json!({"ev": "verify", "n": attempts, "valid": true}));
                    } else if spec.name.starts_with("browser_") && last_out.as_ref().map_or(false, |(r, _)| r.is_ok()) {
                        // Browser interactions that executed successfully are mechanically valid.
                        // They must NOT be sent to speculative verifier.
                        verified_valid = true;
                        emit(serde_json::json!({"ev": "verify", "n": attempts, "valid": true}));
                    } else if applied_expert && last_out.as_ref().map_or(false, |(r, _)| r.is_ok()) {
                        // Expert code editor generated and applied verified code directly
                        verified_valid = true;
                        emit(serde_json::json!({"ev": "verify", "n": attempts, "valid": true}));
                    } else if spec.name == "run_terminal_command" || spec.name == "exec_command" || spec.name == "run_command" {
                        // A command executed by the terminal runner has already been run (or backgrounded).
                        // It must NOT be sent to speculative verifier (which would cause repeat attempts or loop aborts).
                        verified_valid = true;
                        emit(serde_json::json!({"ev": "verify", "n": attempts, "valid": true}));
                    } else {
                    let vst = serde_json::json!({
                        "ticket_id": "NX-0001",
                        "content": message,
                        "tool": spec.name,
                        "tool_result": observation,
                        "args": (last_out.as_ref().map(|(_, a)| serde_json::json!(a)).unwrap_or(serde_json::json!([]))),
                        "fix_pick": (if applied_fix { cur_fix.clone().unwrap_or_default() } else { String::new() }),
                    });
                    let qv = serde_json::json!({
                        "verify": {
                            "type": "choice",
                            "instructions": "The user asked (state.content) and the agent ran a tool whose outcome is in state.tool_result and whose arguments are in state.args. Decide whether this outcome fulfills the user's actual request — correct target file/folder, correct content, no error. Choose VALID to accept the result. CAUTION: an EMPTY outcome (zero matches found for a search, zero items for a listing whose place is surely non-empty) usually does NOT fulfill the request — lean INVALID unless the user explicitly wanted to confirm emptiness. Also inspect the arguments: a target fragment must be the name the user actually refers to — conversational glue (untrimmed conversational article words or a name the user never mentioned) is a red flag that the wrong place was used -> INVALID. EXCEPTION: when the output itself explicitly reports a normalized/used final destination, the normalized path is what counts — trust the OUTPUT, not the raw argument. TRUSTED REMAP: when state.fix_pick is non-empty, the recovered/renamed target was chosen deliberately during recovery — accept it as correct instead of punishing a name the user did not spell exactly.",
                            "criteria": {
                                "VALID": "The outcome satisfies the user's request",
                                "INVALID": "The outcome is an error, the wrong path/content was used, empty when it should not be, or the action does not match the request"
                            }
                        }
                    });
                    verified_valid = match eng2 {
                        Some(eng) => match decide_once(&client, eng, &vst, &qv).await {
                            Ok(d) => {
                                notes.insert(format!("verify_r{}", attempts), d.clone());
                                extract_choice(&d, "verify") == Some("valid".to_string())
                            }
                            Err(e) => {
                                notes.insert(format!("verify_err_r{}", attempts), serde_json::json!(e));
                                true // verifier itself failed — don't punish the user
                            }
                        },
                        None => true,
                    };
                    emit(serde_json::json!({"ev": "verify", "n": attempts, "valid": verified_valid}));
                    }
                }
                // checkpoint: interrupt after verify/recovery decided something new
                if cancelled() {
                    let int_txt = crate::i18n::t(settings.resolve_lang(user_lang_msg), crate::i18n::Msg::CommandInterrupted);
                    abort_reply = Some(format!("{}{}", int_txt, applied_note(&succeeded_out)));
                    break;
                }
                if verified_valid {
                    break;
                }
                // ---- LLM second opinion: only once per run, only when configured,
                // only when verify says INVALID, before retry/rethink ---------
                if attempts >= 1 && !llm_asked {
                    if let Some(llm_cfg) = crate::providers::find_llm_for_session(&settings, &session_id) {
                        llm_asked = true;
                        let opinion_result = ask_llm_recovery(&client, user_lang_msg, action.as_str(), &args, &observation, llm_cfg, Some(action.as_str()), None).await;
                        match opinion_result {
                            Some(corrected) if !corrected.is_empty() && corrected[0].trim() != "" => {
                                notes.insert(format!("llm_opinion_r{}", attempts), serde_json::json!({"opinion":"LLM second opinion applied corrected parameters","fixed_args":corrected}));
                                emit(serde_json::json!({"ev":"llm_opinion","n":attempts,"summary":"LLM: WRONG — corrected params extracted","fixed_args":corrected}));
                                llm_args_override = Some(corrected);
                            }
                            Some(_) => {
                                notes.insert(format!("llm_opinion_r{}", attempts), serde_json::json!({"opinion":"LLM indicates wrong tool/params but no direct fix extracted"}));
                                emit(serde_json::json!({"ev":"llm_opinion","n":attempts,"summary":"LLM opinion: WRONG — no corrected parameter could be derived; the decision model re-decides with this in mind","fixed_args":[""]}));
                                // NO abort: the LLM advises, the decision model decides —
                                // the flow falls through to the normal re-think round
                                // (bounded by the existing retry budget)
                            }
                            None => {
                                notes.insert(format!("llm_opinion_r{}", attempts), serde_json::json!({"opinion":"LLM unavailable or no opinion returned"}));
                            }
                        }
                    }
                }
                notes.insert(format!("retry_r{}", attempts), serde_json::json!("observation invalid — re-deciding"));
                emit(serde_json::json!({"ev": "rethink"}));
                // loop continues: next round sees the observation in state
            }

            if let Some(ar) = abort_reply {
                if let Some((okout, okargs)) = succeeded_out.clone() {
                    let synth_res = if is_substep {
                        None
                    } else if action == "run_terminal_command" || action == "exec_command" || action == "run_command" {
                        let cmd_str = okargs.first().map(|s| s.as_str()).unwrap_or("");
                        let session_proj_name = crate::projects::session_project(&session_id);
                        let proj_ref = if !session_proj.is_empty() { Some((session_proj_name.as_str(), session_proj.as_str())) } else { None };
                        synthesize_command_reply(&client, &settings, user_lang_msg, cmd_str, &okout, &hist_recent, proj_ref).await
                    } else if action == "read_file" {
                        let path_str = okargs.first().map(|s| s.as_str()).unwrap_or("");
                        let session_proj_name = crate::projects::session_project(&session_id);
                        let proj_ref = if !session_proj.is_empty() { Some((session_proj_name.as_str(), session_proj.as_str())) } else { None };
                        synthesize_read_file_reply(&client, &settings, user_lang_msg, path_str, &okout, &hist_recent, proj_ref).await
                    } else if action == "web_search" || action == "web_fetch" {
                        let q_str = okargs.first().map(|s| s.as_str()).unwrap_or("");
                        let session_proj_name = crate::projects::session_project(&session_id);
                        let proj_ref = if !session_proj.is_empty() { Some((session_proj_name.as_str(), session_proj.as_str())) } else { None };
                        synthesize_web_search_reply(&client, &settings, user_lang_msg, q_str, &okout, &hist_recent, proj_ref).await
                    } else {
                        None
                    };
                    reply = synth_res.unwrap_or_else(|| {
                        if action == "run_terminal_command" || action == "exec_command" || action == "run_command" {
                            let cmd_str = okargs.first().map(|s| s.as_str()).unwrap_or("");
                            format_command_fallback(user_lang_msg, cmd_str, &okout, user_lang)
                        } else if action == "web_search" || action == "web_fetch" {
                            let q_str = okargs.first().map(|s| s.as_str()).unwrap_or("");
                            format_web_search_fallback(user_lang_msg, q_str, &okout, user_lang)
                        } else {
                            format!("{}: {}", action, okout)
                        }
                    });
                    tool_result = Some(serde_json::json!({
                        "ok": true, "args": okargs, "attempts": attempts,
                        "verified": true, "missing": missing_final, "output": okout
                    }));
                } else {
                    let is_user_cancel = cancelled()
                        || ar.contains("interrupted by user")
                        || ar.contains("cancelled by user")
                        || ar.contains("متوقف شد")
                        || ar.contains("لغو شد");
                    let is_access_block = ar.to_lowercase().contains("access denied") || ar.to_lowercase().contains("blocked");
                    if is_user_cancel || is_access_block {
                        reply = if is_user_cancel && (ar.is_empty() || ar == "CLARIFY") {
                            crate::i18n::t(settings.resolve_lang(user_lang_msg), crate::i18n::Msg::CommandInterrupted).to_string()
                        } else {
                            ar
                        };
                    } else {
                        let (fa, fe) = last_fail_exec
                            .as_ref()
                            .map(|(a, e)| (a.clone(), e.clone()))
                            .unwrap_or_else(|| {
                                if let Some((Err(e), a)) = &last_out {
                                    (a.clone(), e.clone())
                                } else {
                                    (Vec::new(), String::new())
                                }
                            });
                        let err_str = if !fe.is_empty() {
                            fe.as_str()
                        } else if let Some((Err(e), _)) = &last_out {
                            e.as_str()
                        } else {
                            ar.as_str()
                        };
                        let final_args = if !fa.is_empty() {
                            fa.as_slice()
                        } else if let Some((_, a)) = &last_out {
                            a.as_slice()
                        } else {
                            &[]
                        };
                        let session_proj_name = crate::projects::session_project(&session_id);
                        let proj_ref = if !session_proj.is_empty() { Some((session_proj_name.as_str(), session_proj.as_str())) } else { None };

                        if let Some(synth) = synthesize_tool_error_reply(&client, &settings, user_lang_msg, &action, final_args, err_str, proj_ref, &hist_recent).await {
                            reply = synth;
                        } else if action == "run_terminal_command" || action == "exec_command" || action == "run_command" {
                            let cmd_str = final_args.first().map(|s| s.as_str()).unwrap_or("");
                            reply = format_command_fallback(user_lang_msg, cmd_str, err_str, user_lang);
                        } else {
                            reply = format_tool_error_fallback(&action, final_args, err_str, user_lang);
                        }
                    }

                    let (fa, fe) = last_fail_exec
                        .as_ref()
                        .map(|(a, e)| (a.clone(), e.clone()))
                        .unwrap_or((Vec::new(), String::new()));
                    tool_result = Some(serde_json::json!({
                        "ok": false, "aborted": true, "attempts": attempts,
                        "args": fa, "error": fe
                    }));
                }
            } else if let Some(m) = missing_only {
                reply = format!("Input needed: To run '{}' I still need: {}. Just tell me the values in plain text — quotes are not required.", action, m.join(", "));
                tool_result = Some(serde_json::json!({
                    "ok": false, "attempts": attempts, "missing": m
                }));
            } else {
                match last_out {
                    Some((Ok(out), args)) => {
                        /* explicit-name CONFIRM (listings only): the message that
                           named a specific item («…به اسم تلگرام بوت هست یا نه»)
                           deserves an existence+type verdict, NOT the dump of 51
                           entries for the user to scan manually */
                        let confirm = if action == "list_files" {
                            confirm_listing_sought(user_lang_msg, &out)
                                .or_else(|| confirm_listing_sought(&message, &out))
                        } else {
                            None
                        };
                        reply = match confirm {
                            Some(c) => {
                                notes.insert("sought_confirm".to_string(), serde_json::json!(c));
                                c
                            }
                            None => {
                                let session_proj_name = crate::projects::session_project(&session_id);
                                let proj_ref = if !session_proj.is_empty() { Some((session_proj_name.as_str(), session_proj.as_str())) } else { None };
                                if is_substep {
                                    out.clone()
                                } else if action == "run_terminal_command" || action == "exec_command" || action == "run_command" {
                                    let cmd_str = args.first().map(|s| s.as_str()).unwrap_or("");
                                    if let Some(synth) = synthesize_command_reply(&client, &settings, user_lang_msg, cmd_str, &out, &hist_recent, proj_ref).await {
                                        notes.insert("exec_synth".to_string(), serde_json::json!(synth.clone()));
                                        synth
                                    } else {
                                        format_command_fallback(user_lang_msg, cmd_str, &out, user_lang)
                                    }
                                } else if action == "read_file" {
                                    let path_str = args.first().map(|s| s.as_str()).unwrap_or("");
                                    if let Some(synth) = synthesize_read_file_reply(&client, &settings, user_lang_msg, path_str, &out, &hist_recent, proj_ref).await {
                                        notes.insert("read_synth".to_string(), serde_json::json!(synth.clone()));
                                        synth
                                    } else {
                                        format!("{}: {}", action, out)
                                    }
                                } else if action == "web_search" {
                                    let q_str = args.first().map(|s| s.as_str()).unwrap_or("");
                                    if let Some(synth) = synthesize_web_search_reply(&client, &settings, user_lang_msg, q_str, &out, &hist_recent, proj_ref).await {
                                        notes.insert("web_synth".to_string(), serde_json::json!(synth.clone()));
                                        synth
                                    } else {
                                        format_web_search_fallback(user_lang_msg, q_str, &out, user_lang)
                                    }
                                } else if action == "web_fetch" {
                                    let u_str = args.first().map(|s| s.as_str()).unwrap_or("");
                                    if let Some(synth) = synthesize_web_search_reply(&client, &settings, user_lang_msg, u_str, &out, &hist_recent, proj_ref).await {
                                        notes.insert("fetch_synth".to_string(), serde_json::json!(synth.clone()));
                                        synth
                                    } else {
                                        format_web_search_fallback(user_lang_msg, u_str, &out, user_lang)
                                    }
                                } else if action == "rename_file" {
                                    if user_lang != crate::i18n::Lang::En {
                                        let src_name = args.first().map(|p| std::path::Path::new(p).file_name().and_then(|n| n.to_str()).unwrap_or(p)).unwrap_or("file");
                                        let dst_name = args.get(1).map(|s| s.as_str()).unwrap_or("");
                                        crate::i18n::file_renamed_success(user_lang, src_name, dst_name)
                                    } else {
                                        out.clone()
                                    }
                                } else if action == "copy_file" {
                                    if user_lang != crate::i18n::Lang::En {
                                        let src_name = args.first().map(|p| std::path::Path::new(p).file_name().and_then(|n| n.to_str()).unwrap_or(p)).unwrap_or("file");
                                        let dst_name = args.get(1).map(|s| s.as_str()).unwrap_or("");
                                        crate::i18n::file_copied_success(user_lang, src_name, dst_name)
                                    } else {
                                        out.clone()
                                    }
                                } else {
                                    format!("{}: {}", action, out)
                                }
                            }
                        };
                        tool_result = Some(serde_json::json!({
                            "ok": true, "args": args, "attempts": attempts,
                            "verified": verified_valid, "missing": missing_final, "output": out
                        }));
                    }
                    Some((Err(e), args)) => {
                        // the final attempt errored but an earlier one actually applied
                        // a change: report the change (the self-check was unsure)
                        if let Some((okout, okargs)) = succeeded_out.clone() {
                            let synth_res = if is_substep {
                        None
                    } else if action == "run_terminal_command" || action == "exec_command" || action == "run_command" {
                                let cmd_str = okargs.first().map(|s| s.as_str()).unwrap_or("");
                                let session_proj_name = crate::projects::session_project(&session_id);
                                let proj_ref = if !session_proj.is_empty() { Some((session_proj_name.as_str(), session_proj.as_str())) } else { None };
                                synthesize_command_reply(&client, &settings, user_lang_msg, cmd_str, &okout, &hist_recent, proj_ref).await
                            } else if action == "read_file" {
                                let path_str = okargs.first().map(|s| s.as_str()).unwrap_or("");
                                let session_proj_name = crate::projects::session_project(&session_id);
                                let proj_ref = if !session_proj.is_empty() { Some((session_proj_name.as_str(), session_proj.as_str())) } else { None };
                                synthesize_read_file_reply(&client, &settings, user_lang_msg, path_str, &okout, &hist_recent, proj_ref).await
                            } else if action == "web_search" || action == "web_fetch" {
                                let q_str = okargs.first().map(|s| s.as_str()).unwrap_or("");
                                let session_proj_name = crate::projects::session_project(&session_id);
                                let proj_ref = if !session_proj.is_empty() { Some((session_proj_name.as_str(), session_proj.as_str())) } else { None };
                                synthesize_web_search_reply(&client, &settings, user_lang_msg, q_str, &okout, &hist_recent, proj_ref).await
                            } else {
                                None
                            };
                            reply = synth_res.unwrap_or_else(|| {
                                if is_substep {
                                    okout.clone()
                                } else if action == "run_terminal_command" || action == "exec_command" || action == "run_command" {
                                    let cmd_str = okargs.first().map(|s| s.as_str()).unwrap_or("");
                                    format_command_fallback(user_lang_msg, cmd_str, &okout, user_lang)
                                } else if action == "web_search" || action == "web_fetch" {
                                    let q_str = okargs.first().map(|s| s.as_str()).unwrap_or("");
                                    format_web_search_fallback(user_lang_msg, q_str, &okout, user_lang)
                                } else {
                                    format!("{}: {} (applied on an earlier attempt; final self-check was unsure)", action, okout)
                                }
                            });
                            tool_result = Some(serde_json::json!({
                                "ok": true, "args": okargs, "attempts": attempts,
                                "verified": false, "missing": missing_final, "output": okout
                            }));
                        } else {
                            let session_proj_name = crate::projects::session_project(&session_id);
                            let proj_ref = if !session_proj.is_empty() { Some((session_proj_name.as_str(), session_proj.as_str())) } else { None };
                            if let Some(synth) = synthesize_tool_error_reply(&client, &settings, user_lang_msg, &action, &args, &e, proj_ref, &hist_recent).await {
                                reply = synth;
                            } else if action == "run_terminal_command" || action == "exec_command" || action == "run_command" {
                                let cmd_str = args.first().map(|s| s.as_str()).unwrap_or("");
                                reply = format_command_fallback(user_lang_msg, cmd_str, &format!("Command failed: {}", e), user_lang);
                            } else if action == "web_search" || action == "web_fetch" {
                                let target_str = args.first().map(|s| s.as_str()).unwrap_or("");
                                reply = crate::i18n::website_unreachable(user_lang, target_str);
                            } else {
                                reply = format_tool_error_fallback(&action, &args, &e, user_lang);
                            }
                            tool_result = Some(serde_json::json!({
                                "ok": false, "args": args, "attempts": attempts,
                                "verified": verified_valid, "missing": missing_final, "error": e
                            }));
                        }
                    }
                    None => {
                        reply = crate::i18n::tool_params_missing(settings.resolve_lang(user_lang_msg), &action);
                        tool_result = Some(serde_json::json!({
                            "ok": false, "attempts": attempts, "missing": missing_final
                        }));
                    }
                }
            }
        } else {
            reply = crate::i18n::tool_not_supported(settings.resolve_lang(user_lang_msg), &action);
            tool_result = Some(serde_json::json!({"ok": false, "attempts": attempts, "error": "unknown tool"}));
        }
        }
    } else {
        // plain chat: the SINGLE provider whose LLM switch is active answers
        let mut chat_reply = String::new();
        if cancelled() {
            /* user pressed interrupt before the chat LLM was even called */
            chat_reply = crate::i18n::t(settings.resolve_lang(user_lang_msg), crate::i18n::Msg::CommandInterrupted).to_string();
        } else {
            let session_proj_name = crate::projects::session_project(&session_id);
            let proj_ref = if !session_proj.is_empty() { Some((session_proj_name.as_str(), session_proj.as_str())) } else { None };
            // Try ONLY the single provider marked active_llm (strictly locked to user's choice, NO fallback to other providers)
            for p in provider_list(&settings).iter() {
                if p.active_llm != Some(true) { continue; }
                let Some((url, auth, disp_name)) = crate::providers::resolve_provider_chat(&p, None) else { continue; };
                engine = disp_name.to_string();
                let default_m = crate::providers::find_provider_spec(&p.id).map(|s| s.default_chat_model).unwrap_or("default");
                let model = p.llm_model.clone().filter(|x| !x.trim().is_empty()).map(|x| x.trim().to_string()).unwrap_or_else(|| default_m.to_string());
                chat_reply = llm_chat(&client, &url, auth, &model, &message, &hist_recent, proj_ref, images).await;
                break;
            }
            chat_reply = crate::decision::clean_llm_response(&chat_reply);
            emit(serde_json::json!({"ev": "route", "action": "chat", "engine": engine}));
        }
        // ONE rewire: the chat LLM may recognize the message as a concrete
        // agent task that stage-1 mis-routed to chat (typos, unusual wording).
        // It rewrites the request as a compact agent command; the wrapper runs
        // the whole pipeline once more on that command (allow_rewire=false
        // guards against loops — pass 2 always answers plainly).
        // TWO keywords: the canonical 'TOOLS_SEARCH:' (the system prompt asks
        // for it — the decision layer owns the tool registry and maps the
        // goal onto the right tools) and the legacy 'COMMAND:' kept for back
        // compatibility with older sessions / hand-typed probes.
        let (rewire, rewire_keyword) = keywords_extract_rewire(&chat_reply);
        if let Some(ref optimized) = rewire {
            notes.insert("chat_rewire".to_string(), serde_json::json!({"optimized": optimized, "via": rewire_keyword.as_deref().unwrap_or("COMMAND:")}));
            emit(serde_json::json!({"ev":"llm_opinion","n":1,"summary":"chat: the message looks like an agent task mis-routed to chat — LLM marked it with the keyword; routing the goal through the decision layer (tools_search·discover)","fixed_args":[""]}));
            if allow_rewire {
                // hand the optimized command back to the wrapper, which re-runs
                // the pipeline once more on it (loop-guarded by allow_rewire)
                reply = optimized.clone();
                let payload = serde_json::json!({
                    "ok": true,
                    "engine": engine,
                    "action": action,
                    "reply": reply,
                    "tool": tool_result,
                    "notes": notes,
                    "decision": decision_raw,
                    "rewire": optimized
                });
                return payload;
            }
            // second pass still came back keyworded — show the plain rewrite
            reply = optimized.clone();
        } else if chat_reply.is_empty() {
            let cause = chat_fail_last().lock().unwrap_or_else(|e| e.into_inner()).clone()
                .unwrap_or_else(|| "no provider accepted the request".to_string());
            let _is_fa = settings.is_fa(&message);
            let is_net_timeout = cause.contains("timed out")
                || cause.contains("error sending request")
                || cause.contains("connection")
                || cause.contains("dns")
                || cause.contains("ConnectError")
                || cause.contains("timeout")
                || cause.contains("os error")
                || cause.contains("tcp connect");

            let lang_c = settings.resolve_lang(user_lang_msg);
            reply = crate::i18n::t(
                lang_c,
                if is_net_timeout { crate::i18n::Msg::LlmTimeout } else { crate::i18n::Msg::LlmError },
            ).to_string();
        } else {
            reply = chat_reply;
        }
    }

    /* durable turn record for the anti-repeat ledger (mechanical, no LLM):
       message + the final tool state, so the decision layer can see the
       conversation-flow and the repeat-guard can refuse proven-bad calls.
       tool_result always carries ok (+args/output/error on tool paths); when
       a clarify-abort ended the run, the last failed real EXECUTION is
       substituted so the (tool,args) lesson still reaches the ledger. */
    notes.insert(
        "hist".to_string(),
        serde_json::json!(format!("recent:{}", hist_recent.len())),
    );

    let step_is_cancelled = cancelled()
        || reply.contains("interrupted by user")
        || reply.contains("cancelled by user")
        || reply.contains("متوقف شد")
        || reply.contains("لغو شد");
    let final_ok = if step_is_cancelled {
        false
    } else if let Some(ref tr) = tool_result {
        tr.get("ok").and_then(serde_json::Value::as_bool).unwrap_or(!tr.get("aborted").and_then(serde_json::Value::as_bool).unwrap_or(false))
    } else {
        true
    };
    let clean_reply = crate::decision::sanitize_user_facing_reply(&reply);
    let mut payload = serde_json::json!({
        "ok": final_ok,
        "engine": engine,
        "action": action,
        "reply": clean_reply,
        "tool": tool_result,
        "notes": notes,
        "decision": decision_raw
    });
    if step_is_cancelled {
        payload["interrupted"] = serde_json::json!(true);
    }
    if detected_diff.is_none() {
        if let Some(pos) = payload.get("reply").and_then(serde_json::Value::as_str).unwrap_or("").find("diff_id:") {
            let r_str = &payload.get("reply").and_then(serde_json::Value::as_str).unwrap_or("")[pos + 8..];
            let did = r_str.split(&[' ', ')', '}', ',', '\n', '\r'][..]).next().unwrap_or("").trim();
            if !did.is_empty() {
                detected_diff = crate::sessions::get_diff_payload(did);
            }
        }
    }
    if let Some(d) = detected_diff {
        payload["diff"] = d.clone();
        payload["diffs"] = serde_json::json!([d]);
    }
    payload
}
