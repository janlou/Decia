use std::net::SocketAddr;
use axum::{
    routing::{get, post},
    Router,
    middleware,
};

pub mod crypto;
pub mod db;
pub mod storage;
pub mod tools;
pub mod security;
pub mod sandbox;
pub mod providers;
pub mod preclear;
pub mod platform;
pub mod pdf;
pub mod sessions;
pub mod context;
pub mod decision;
pub mod access;
pub mod projects;
pub mod handlers;
pub mod core;
pub use core as agent;
pub mod expert;
pub mod mcp;
pub mod mcp_store;
pub mod builtins;
pub use builtins::skills as builtin_skills;
pub mod skills;
pub mod symbols;
pub mod indexer;
pub mod embeddings;
pub mod autoheal;
pub mod terminal;
pub mod automations;
pub mod model_caps;
pub mod browser;
pub mod i18n;
pub mod native_tools;
pub mod updater;
pub mod exported_files;
pub mod model3d;
pub mod kws;
pub use builtins::dap;

use platform::{BIND_ADDR, get_platform, open_data_dir};
use security::security_headers_and_origin_guard;
use handlers::{
    index, ui_css, ui_classic_css, ui_glass_css, ui_classic_js, ui_glass_js, favicon, icon_png, decia_vector_png, window_focus_handler, settings_page, get_settings, update_settings,
    provider_key, provider_delete, provider_test, provider_models, test_connection,
    access_level_set, access_answer, capability_answer, mcp_probe_handler,
    diff_apply_handler, diff_reject_handler, git_status_handler,
};
use context::context_get;
use sessions::{sessions_list, sessions_create, sessions_fork, sessions_update, sessions_events, sessions_append, sessions_truncate_handler, sessions_compact_handler, sessions_purge_archived_handler, diff_get_handler};
use projects::{projects_list_handler, projects_create_handler, projects_rename_handler};
use terminal::{
    terminal_exec_handler, terminal_kill_handler, terminal_processes_handler, terminal_logs_handler,
    terminal_remove_handler, terminal_clear_finished_handler, terminal_stdin_handler, kill_all_processes,
};
use automations::{
    automations_list_handler, automations_save_handler, automations_delete_handler,
    automations_toggle_handler, automations_run_now_handler, automations_status_handler,
    start_automation_engine,
};
use agent::{agent_cmd, agent_cmd_stream, agent_cancel, agent_skip, agent_tip};

pub fn create_router() -> Router {
    crate::embeddings::startup_verify_semantic_setting();
    crate::projects::start_dreaming_engine();
    crate::indexer::start_idle_indexing_engine();
    crate::updater::startup_verify_and_schedule();
    if tokio::runtime::Handle::try_current().is_ok() {
        tokio::spawn(async {
            crate::embeddings::probe_all_models().await;
        });
    }
    Router::new()
        .route("/", get(index))
        .route("/ui.css", get(ui_css))
        .route("/ui/classic.css", get(ui_classic_css))
        .route("/ui/glass.css", get(ui_glass_css))
        .route("/ui/liquid.css", get(handlers::ui_liquid_css))
        .route("/hljs.min.js", get(crate::handlers::hljs_js))
        .route("/i18n.js", get(crate::handlers::ui_i18n_js_handler))
        .route("/ui/ui-icons.js", get(handlers::ui_icons_js))
        .route("/ui/ui-diff-exports.js", get(handlers::ui_diff_exports_js))
        .route("/ui/ui-terminal.js", get(handlers::ui_terminal_js))
        .route("/ui/ui-attachments.js", get(handlers::ui_attachments_js))
        .route("/ui/ui-automations.js", get(handlers::ui_automations_js))
        .route("/ui/ui-mind-skills.js", get(handlers::ui_mind_skills_js))
        .route("/ui/ui-mcp.js", get(handlers::ui_mcp_js))
        .route("/ui/ui-notifications-search.js", get(handlers::ui_notifications_search_js))
        .route("/ui/ui-providers.js", get(handlers::ui_providers_js))
        .route("/ui/ui-compose.js", get(handlers::ui_compose_js))
        .route("/ui/ui-chat.js", get(handlers::ui_chat_js))
        .route("/ui/ui-agent-stream.js", get(handlers::ui_agent_stream_js))
        .route("/ui/ui-send-queue.js", get(handlers::ui_send_queue_js))
        .route("/ui/ui-settings.js", get(handlers::ui_settings_js))
        .route("/ui/ui-sessions.js", get(handlers::ui_sessions_js))
        .route("/ui/ui-misc.js", get(handlers::ui_misc_js))
        .route("/ui/ui-browser.js", get(handlers::ui_browser_js))
        .route("/ui/ui-providers-nodes.js", get(handlers::ui_providers_nodes_js))
        .route("/ui/classic.js", get(ui_classic_js))
        .route("/ui/glass.js", get(ui_glass_js))
        .route("/ui/liquid.js", get(handlers::ui_liquid_js))
        .route("/favicon.ico", get(favicon))
        .route("/icon.png", get(icon_png))
        .route("/assets/decia_vector.png", get(decia_vector_png))
        .route("/settings", get(settings_page))
        .route("/api/settings", get(get_settings).post(update_settings))
        .route("/api/semantic/status", get(embeddings::semantic_status_handler))
        .route("/api/semantic/probe", post(embeddings::semantic_probe_handler))
        .route("/api/semantic/download/start", post(embeddings::semantic_download_start_handler))
        .route("/api/semantic/download/pause", post(embeddings::semantic_download_pause_handler))
        .route("/api/semantic/download/resume", post(embeddings::semantic_download_resume_handler))
        .route("/api/semantic/download/cancel", post(embeddings::semantic_download_cancel_handler))
        .route("/api/semantic/toggle", post(embeddings::semantic_toggle_handler))
        .route("/api/update/status", get(updater::update_status_handler))
        .route("/api/update/check", post(updater::update_check_handler))
        .route("/api/update/download/start", post(updater::update_download_start_handler))
        .route("/api/update/download/pause", post(updater::update_download_pause_handler))
        .route("/api/update/download/resume", post(updater::update_download_resume_handler))
        .route("/api/update/download/cancel", post(updater::update_download_cancel_handler))
        .route("/api/update/restart", post(updater::update_restart_handler))
        .route("/api/update/whats_new_ack", post(updater::update_whats_new_ack_handler))
        .route("/api/provider_key", post(provider_key))
        .route("/api/provider_delete", post(provider_delete))
        .route("/api/provider_test", post(provider_test))
        .route("/api/provider_models", post(provider_models))
        .route("/api/platform", get(get_platform))
        .route("/api/open_data_dir", post(open_data_dir))
        .route("/api/open_projects_dir", post(platform::open_projects_dir))
        .route("/api/open_file_in_explorer", post(platform::open_file_in_explorer_handler))
        .route("/api/inspect_token", post(platform::inspect_token_handler))
        .route("/api/inspect_tokens", post(platform::inspect_tokens_batch_handler))
        .route("/api/open_url", post(platform::open_url_handler))
        .route("/api/set_projects_dir", post(platform::set_projects_dir))
        .route("/api/browse_projects_dir", post(platform::browse_projects_dir))
        .route("/api/notify", post(platform::send_notification))
        .route("/api/window/focus", post(window_focus_handler))
        .route("/api/window/pending_focus", get(dap::pending_focus_handler))
        .route("/api/clipboard", get(platform::get_clipboard))
        .route("/api/proxy/status", get(handlers::proxy_status_handler))
        .route("/api/proxy/test", post(handlers::proxy_test_handler))
        .route("/api/window/theme", post(platform::window_theme_handler))
        .route("/api/context", get(context_get))
        .route("/api/agent", post(agent_cmd))
        .route("/api/agent/stream", post(agent_cmd_stream))
        .route("/api/agent/cancel", post(agent_cancel))
        .route("/api/agent/skip_preclear", post(agent_skip))
        .route("/api/agent/tip", post(agent_tip))
        .route("/api/diff", get(diff_get_handler))
        .route("/api/diff/apply", post(diff_apply_handler))
        .route("/api/diff/reject", post(diff_reject_handler))
        .route("/api/exported_file/raw", get(model3d::raw_exported_file_handler))
        .route("/api/exported_file/mesh", get(model3d::model3d_mesh_handler))
        .route("/api/project/resolve_file", get(platform::resolve_project_file_handler))
        .route("/api/project/file_text", get(model3d::project_file_text_handler))
        .route("/api/sessions", get(sessions_list).post(sessions_create))
        .route("/api/sessions/fork", post(sessions_fork))
        .route("/api/sessions/update", post(sessions_update))
        .route("/api/sessions/events", get(sessions_events))
        .route("/api/sessions/append", post(sessions_append))
        .route("/api/sessions/truncate", post(sessions_truncate_handler))
        .route("/api/sessions/purge_archived", post(sessions_purge_archived_handler))
        .route("/api/sessions/export_file", post(handlers::sessions_export_file_handler))
        .route("/api/session/compact", post(sessions_compact_handler))
        .route("/api/git/status", get(git_status_handler))
        .route("/api/projects", get(projects_list_handler).post(projects_create_handler))
        .route("/api/projects/rename", post(projects_rename_handler))
        .route("/api/projects/mind", get(crate::projects::project_mind_get_handler))
        .route("/api/projects/mind/approve", post(crate::projects::project_mind_approve_handler))
        .route("/api/projects/mind/reject", post(crate::projects::project_mind_reject_handler))
        .route("/api/projects/mind/edit", post(crate::projects::project_mind_edit_handler))
        .route("/api/projects/mind/notes", post(crate::projects::project_mind_update_notes_handler))
        .route("/api/projects/mind/settings", post(crate::projects::project_mind_settings_handler))
        .route("/api/resolve_folder_path", post(crate::projects::resolve_folder_path_handler))
        .route("/test-connection", post(test_connection))
        .route("/api/access_level", post(access_level_set))
        .route("/api/access/answer", post(access_answer))
        .route("/api/capability/answer", post(capability_answer))
        .route("/api/mcp/probe", post(mcp_probe_handler))
        .route("/api/mcp/recommended", get(mcp_store::recommended_mcp_list_handler))
        .route("/api/mcp/recommended/check_updates", post(mcp_store::recommended_mcp_check_updates_handler))
        .route("/api/mcp/recommended/install", post(mcp_store::recommended_mcp_install_handler))
        .route("/api/mcp/recommended/status", get(mcp_store::recommended_mcp_status_handler))
        .route("/api/mcp/recommended/cancel", post(mcp_store::recommended_mcp_cancel_handler))
        .route("/api/mcp/recommended/uninstall", post(mcp_store::recommended_mcp_uninstall_handler))
        .route("/api/skills", get(skills::skills_list_handler))
        .route("/api/skills/get", post(skills::skills_get_handler))
        .route("/api/skills/sync_schema", post(skills::skills_sync_schema_handler))
        .route("/api/skills/save", post(skills::skills_save_handler))
        .route("/api/skills/import_zip", post(skills::skills_import_zip_handler).layer(axum::extract::DefaultBodyLimit::max(32 * 1024 * 1024)))
        .route("/api/skills/import_folder", post(skills::skills_import_folder_handler).layer(axum::extract::DefaultBodyLimit::max(32 * 1024 * 1024)))
        .route("/api/skills/toggle", post(skills::skills_toggle_handler))
        .route("/api/skills/delete", post(skills::skills_delete_handler))
        .route("/api/skills/open_dir", post(skills::skills_open_dir_handler))
        .route("/api/terminal/processes", get(terminal_processes_handler))
        .route("/api/terminal/exec", post(terminal_exec_handler))
        .route("/api/terminal/kill", post(terminal_kill_handler))
        .route("/api/terminal/remove", post(terminal_remove_handler))
        .route("/api/terminal/clear_finished", post(terminal_clear_finished_handler))
        .route("/api/voice/status", get(kws::get_voice_status))
        .route("/api/voice/probe", post(kws::probe_voice_models))
        .route("/api/voice/download/start", post(kws::start_voice_download))
        .route("/api/voice/download/pause", post(kws::pause_voice_download))
        .route("/api/voice/download/resume", post(kws::resume_voice_download))
        .route("/api/voice/download/cancel", post(kws::cancel_voice_download))
        .route("/api/voice/toggle", post(kws::toggle_voice_assistant))
        .route("/api/voice/activation", post(kws::set_voice_activation))
        .route("/api/voice/ptt_suspend", post(kws::set_voice_ptt_suspended))
        .route("/api/voice/cancel", post(kws::cancel_voice_utterance))
        .route("/api/voice/stream_target", post(kws::set_voice_stream_target))
        .route("/api/voice/events", get(kws::voice_events_sse))
        .route("/api/audio_models/status", get(kws::audio_models::audio_models_status_handler))
        .route("/api/audio_models/list", post(kws::audio_models::audio_models_list_handler))
        .route("/api/audio_models/add", post(kws::audio_models::audio_models_add_handler))
        .route("/api/audio_models/delete", post(kws::audio_models::audio_models_delete_handler))
        .route("/api/audio_models/test", post(kws::audio_models::audio_models_test_handler))
        .route("/api/audio_models/set_transcription", post(kws::audio_models::set_transcription_model_handler))
        .route("/api/audio_models/set_speech", post(kws::audio_models::set_speech_model_handler))
        .route("/api/audio_models/set_speech_speed", post(kws::audio_models::set_speech_speed_handler))
        .route("/api/audio_models/speech_synthesize", post(kws::audio_models::speech_synthesize_handler))
        .route("/api/sessions/bookmarks", get(kws::audio_models::get_session_bookmarks_handler))
        .route("/api/sessions/bookmark", post(kws::audio_models::toggle_session_bookmark_handler))
        .route("/voice-overlay", get(kws::voice_overlay_html))
        .route("/dap-overlay", get(dap::dap_overlay_html))
        .route("/dap-cursor-overlay", get(dap::dap_cursor_overlay_html))
        .route("/api/dap/status", get(dap::dap_status_handler))
        .route("/api/dap/select", post(dap::dap_select_handler))
        .route("/api/dap/events", get(dap::dap_events_sse))
        .route("/api/terminal/logs", get(terminal_logs_handler).post(terminal_logs_handler))
        .route("/api/terminal/stdin", post(terminal_stdin_handler))
        .route("/api/automations", get(automations_list_handler).post(automations_save_handler))
        .route("/api/automations/delete", post(automations_delete_handler))
        .route("/api/automations/toggle", post(automations_toggle_handler))
        .route("/api/automations/run_now", post(automations_run_now_handler))
        .route("/api/automations/status", get(automations_status_handler))
        .route("/api/code_search", post(handlers::code_search_handler))
        .route("/api/auto_heal", post(handlers::auto_heal_handler))
        .route("/api/browser/state", get(handlers::browser_state_handler))
        .route("/api/browser/frame", get(handlers::browser_frame_handler))
        .route("/api/browser/fast_click", post(handlers::browser_fast_click_handler))
        .route("/api/browser/wheel", post(handlers::browser_wheel_handler))
        .route("/api/browser/key", post(handlers::browser_key_handler))
        .route("/api/browser/navigate", post(handlers::browser_navigate_handler))
        .route("/api/browser/click", post(handlers::browser_click_handler))
        .route("/api/browser/type", post(handlers::browser_type_handler))
        .route("/api/browser/scroll", post(handlers::browser_scroll_handler))
        .route("/api/browser/history", post(handlers::browser_history_handler))
        .route("/api/browser/close", post(handlers::browser_close_handler))
        .route("/api/browser/child/state", get(handlers::browser_child_state_handler))
        .route("/api/browser/child/open", post(handlers::browser_child_open_handler))
        .route("/api/browser/child/bounds", post(handlers::browser_child_bounds_handler))
        .route("/api/browser/child/navigate", post(handlers::browser_child_navigate_handler))
        .route("/api/browser/child/history", post(handlers::browser_child_history_handler))
        .route("/api/browser/child/reload", post(handlers::browser_child_reload_handler))
        .route("/api/browser/child/close", post(handlers::browser_child_close_handler))
        .route("/api/browser/child/eval_result", post(handlers::browser_child_eval_result_handler))
        .layer(middleware::from_fn(security_headers_and_origin_guard))
}

pub async fn run_server(addr: SocketAddr, rx_shutdown: Option<tokio::sync::oneshot::Receiver<()>>) {
    crate::db::ensure_migrated();
    crate::skills::ensure_skills_dir();
    crate::browser::cleanup_all_profiles();
    let startup_settings = crate::storage::read_settings();
    crate::platform::apply_prevent_sleep(startup_settings.is_prevent_sleep());
    start_automation_engine();

    println!("Decia agent running at http://{} (port dedicated: 8787)", addr);

    let app = create_router();

    let mut listener = None;
    for _ in 0..60 {
        match tokio::net::TcpListener::bind(addr).await {
            Ok(l) => {
                listener = Some(l);
                break;
            }
            Err(_) => {
                tokio::time::sleep(std::time::Duration::from_millis(500)).await;
            }
        }
    }
    let listener = match listener {
        Some(l) => l,
        None => {
            eprintln!("Failed to bind to server address {}: another instance may already be running.", addr);
            return;
        }
    };

    crate::kws::sync_with_settings(&storage::read_settings());
    if let Some(rx) = rx_shutdown {
        if let Err(e) = axum::serve(listener, app)
            .with_graceful_shutdown(async { let _ = rx.await; })
            .await
        {
            eprintln!("Decia server error: {}", e);
        }
    } else if let Err(e) = axum::serve(listener, app).await {
        eprintln!("Decia server error: {}", e);
    }
    crate::kws::stop_listening();
    crate::browser::close_browser_sync();
    crate::platform::apply_prevent_sleep(false);
}

pub async fn run_standalone() {
    let addr: SocketAddr = std::env::var("DECIA_BIND")
        .unwrap_or_else(|_| BIND_ADDR.to_string())
        .parse()
        .unwrap();

    let (tx_shutdown, rx_shutdown) = tokio::sync::oneshot::channel::<()>();
    tokio::spawn(async move {
        let _ = tokio::signal::ctrl_c().await;
        kill_all_processes();
        crate::browser::close_browser_sync();
    crate::platform::apply_prevent_sleep(false);
        let _ = tx_shutdown.send(());
    });

    run_server(addr, Some(rx_shutdown)).await;
}
