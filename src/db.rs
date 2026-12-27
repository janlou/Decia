use std::fs;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use rusqlite::{Connection, params};
use crate::sessions::SessionMeta;
use crate::storage::data_dir;

static DB_CONN: OnceLock<Mutex<Connection>> = OnceLock::new();

pub fn db_path() -> PathBuf {
    data_dir().join("decia.db")
}

fn open_and_init() -> Connection {
    let dir = data_dir();
    let _ = fs::create_dir_all(&dir);
    let conn = Connection::open(db_path()).expect("Failed to open decia.db");
    let _ = conn.execute_batch(
        "PRAGMA journal_mode = DELETE;
         PRAGMA synchronous = NORMAL;
         CREATE TABLE IF NOT EXISTS meta (
             key TEXT PRIMARY KEY,
             value TEXT NOT NULL
         );
         CREATE TABLE IF NOT EXISTS sessions (
             id TEXT PRIMARY KEY,
             name TEXT NOT NULL,
             created_ms INTEGER NOT NULL,
             updated_ms INTEGER NOT NULL,
             archived INTEGER NOT NULL DEFAULT 0,
             folder TEXT,
             archived_ms INTEGER,
             project TEXT,
             pinned INTEGER,
             pinned_ms INTEGER,
             auto_named INTEGER,
             llm_model TEXT
         );
         CREATE TABLE IF NOT EXISTS session_events (
             seq INTEGER PRIMARY KEY AUTOINCREMENT,
             session_id TEXT NOT NULL,
             ts INTEGER NOT NULL,
             data TEXT NOT NULL
         );
         CREATE INDEX IF NOT EXISTS idx_session_events_sid ON session_events(session_id, seq);
         CREATE TABLE IF NOT EXISTS model_caps (
             model_key TEXT PRIMARY KEY,
             supports_temperature INTEGER,
             supports_reasoning_effort INTEGER,
             use_max_completion_tokens INTEGER
         );
         CREATE TABLE IF NOT EXISTS automations (
             id TEXT PRIMARY KEY,
             data TEXT NOT NULL
         );
         CREATE TABLE IF NOT EXISTS session_diffs (
             diff_id TEXT PRIMARY KEY,
             session_id TEXT NOT NULL,
             ts INTEGER NOT NULL,
             data TEXT NOT NULL
         );
         CREATE INDEX IF NOT EXISTS idx_session_diffs_sid ON session_diffs(session_id);
         CREATE TABLE IF NOT EXISTS session_snapshots (
             id INTEGER PRIMARY KEY AUTOINCREMENT,
             session_id TEXT NOT NULL,
             turn_ts INTEGER NOT NULL,
             file_path TEXT NOT NULL,
             existed INTEGER NOT NULL,
             content TEXT NOT NULL
         );
         CREATE INDEX IF NOT EXISTS idx_session_snapshots_sid ON session_snapshots(session_id, turn_ts);
         CREATE TABLE IF NOT EXISTS provider_keys (
             provider_id TEXT PRIMARY KEY,
             encrypted_key TEXT NOT NULL,
             updated_ms INTEGER NOT NULL
         );
         CREATE TABLE IF NOT EXISTS project_dream_state (
             project_key TEXT PRIMARY KEY,
             last_dream_ms INTEGER NOT NULL,
             last_seen_session_ms INTEGER NOT NULL
         );
         CREATE TABLE IF NOT EXISTS project_settings (
             project_key TEXT PRIMARY KEY,
             force_semantic_search INTEGER NOT NULL DEFAULT 0
         );
         CREATE TABLE IF NOT EXISTS session_exported_files (
             id TEXT PRIMARY KEY,
             session_id TEXT NOT NULL,
             ts INTEGER NOT NULL,
             file_path TEXT NOT NULL,
             file_name TEXT NOT NULL,
             ext TEXT NOT NULL,
             kind TEXT NOT NULL,
             mcp_id TEXT NOT NULL
         );
         CREATE INDEX IF NOT EXISTS idx_session_exported_files_sid ON session_exported_files(session_id);
         CREATE TABLE IF NOT EXISTS session_bookmarks (
             session_id TEXT NOT NULL,
             msg_key TEXT NOT NULL,
             created_at INTEGER NOT NULL,
             PRIMARY KEY (session_id, msg_key)
         );",
    );
    let _ = conn.execute("ALTER TABLE session_events ADD COLUMN abstract TEXT", []);
    let _ = conn.execute("ALTER TABLE project_settings ADD COLUMN custom_path TEXT", []);
    let _ = conn.execute("ALTER TABLE sessions ADD COLUMN llm_model TEXT", []);
    migrate_legacy_json_if_needed(&conn);
    migrate_legacy_model_caps_if_needed(&conn);
    migrate_legacy_automations_if_needed(&conn);
    conn
}

fn db() -> &'static Mutex<Connection> {
    DB_CONN.get_or_init(|| Mutex::new(open_and_init()))
}

/// Ensures the SQLite database is initialized and legacy JSON/JSONL sessions are migrated.
pub fn ensure_migrated() {
    drop(db().lock());
}

fn migrate_legacy_json_if_needed(conn: &Connection) {
    let already: Option<String> = conn
        .query_row("SELECT value FROM meta WHERE key = 'migrated_v1'", [], |r| r.get(0))
        .ok();
    if already.as_deref() == Some("1") {
        return;
    }

    let sdir = data_dir().join("sessions");
    let tx = match conn.unchecked_transaction() {
        Ok(t) => t,
        Err(_) => return,
    };

    // 1. Migrate sessions/index.json
    let index_path = sdir.join("index.json");
    if let Ok(raw) = fs::read_to_string(&index_path) {
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
            if let Ok(list) = serde_json::from_value::<Vec<SessionMeta>>(
                val.get("sessions").cloned().unwrap_or(serde_json::Value::Null),
            ) {
                for m in list {
                    let _ = tx.execute(
                        "INSERT OR IGNORE INTO sessions
                         (id, name, created_ms, updated_ms, archived, folder, archived_ms, project, pinned, pinned_ms, auto_named)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                        params![
                            m.id,
                            m.name,
                            m.created_ms as i64,
                            m.updated_ms as i64,
                            if m.archived { 1i64 } else { 0i64 },
                            m.folder,
                            m.archived_ms.map(|v| v as i64),
                            m.project,
                            m.pinned.map(|b| if b { 1i64 } else { 0i64 }),
                            m.pinned_ms.map(|v| v as i64),
                            m.auto_named.map(|b| if b { 1i64 } else { 0i64 }),
                        ],
                    );
                }
            }
        }
    }

    // 2. Migrate sessions/*.jsonl (skip *.history.*.jsonl backups)
    if let Ok(entries) = fs::read_dir(&sdir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let Some(fname) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if !fname.ends_with(".jsonl") || fname.contains(".history.") {
                continue;
            }
            let sid = fname.trim_end_matches(".jsonl").to_string();
            if sid.is_empty() {
                continue;
            }
            let existing_count: i64 = tx
                .query_row(
                    "SELECT COUNT(*) FROM session_events WHERE session_id = ?1",
                    params![&sid],
                    |r| r.get(0),
                )
                .unwrap_or(0);
            if existing_count > 0 {
                continue;
            }
            if let Ok(body) = fs::read_to_string(&path) {
                for line in body.lines() {
                    let trimmed = line.trim();
                    if trimmed.is_empty() {
                        continue;
                    }
                    if let Ok(rec) = serde_json::from_str::<serde_json::Value>(trimmed) {
                        let ts = rec.get("ts").and_then(serde_json::Value::as_u64).unwrap_or(0) as i64;
                        let data_str = rec
                            .get("data")
                            .map(|d| d.to_string())
                            .unwrap_or_else(|| "{}".to_string());
                        let _ = tx.execute(
                            "INSERT INTO session_events (session_id, ts, data) VALUES (?1, ?2, ?3)",
                            params![&sid, ts, data_str],
                        );
                    }
                }
            }
        }
    }

    let _ = tx.execute(
        "INSERT OR REPLACE INTO meta (key, value) VALUES ('migrated_v1', '1')",
        [],
    );
    let _ = tx.commit();
}

pub fn read_session_index() -> Vec<SessionMeta> {
    let conn = db().lock().unwrap_or_else(|e| e.into_inner());
    let mut stmt = match conn.prepare(
        "SELECT id, name, created_ms, updated_ms, archived, folder, archived_ms, project, pinned, pinned_ms, auto_named, llm_model
         FROM sessions ORDER BY rowid ASC",
    ) {
        Ok(s) => s,
        Err(_) => return Vec::new(),
    };
    let rows = stmt.query_map([], |r| {
        Ok(SessionMeta {
            id: r.get(0)?,
            name: r.get(1)?,
            created_ms: r.get::<_, i64>(2)? as u64,
            updated_ms: r.get::<_, i64>(3)? as u64,
            archived: r.get::<_, i64>(4)? != 0,
            folder: r.get(5)?,
            archived_ms: r.get::<_, Option<i64>>(6)?.map(|v| v as u64),
            project: r.get(7)?,
            pinned: r.get::<_, Option<i64>>(8)?.map(|v| v != 0),
            pinned_ms: r.get::<_, Option<i64>>(9)?.map(|v| v as u64),
            auto_named: r.get::<_, Option<i64>>(10)?.map(|v| v != 0),
            llm_model: r.get(11)?,
        })
    });
    match rows {
        Ok(iter) => iter.filter_map(Result::ok).collect(),
        Err(_) => Vec::new(),
    }
}

pub fn write_session_index(list: &[SessionMeta]) {
    let conn = db().lock().unwrap_or_else(|e| e.into_inner());
    let Ok(tx) = conn.unchecked_transaction() else {
        return;
    };
    let _ = tx.execute("DELETE FROM sessions", []);
    for m in list {
        let _ = tx.execute(
            "INSERT INTO sessions
             (id, name, created_ms, updated_ms, archived, folder, archived_ms, project, pinned, pinned_ms, auto_named, llm_model)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            params![
                m.id,
                m.name,
                m.created_ms as i64,
                m.updated_ms as i64,
                if m.archived { 1i64 } else { 0i64 },
                m.folder,
                m.archived_ms.map(|v| v as i64),
                m.project,
                m.pinned.map(|b| if b { 1i64 } else { 0i64 }),
                m.pinned_ms.map(|v| v as i64),
                m.auto_named.map(|b| if b { 1i64 } else { 0i64 }),
                m.llm_model,
            ],
        );
    }
    let _ = tx.commit();
}

pub fn append_session_event(session_id: &str, ts: u64, data: &serde_json::Value) {
    let conn = db().lock().unwrap_or_else(|e| e.into_inner());
    let data_str = data.to_string();
    let _ = conn.execute(
        "INSERT INTO session_events (session_id, ts, data) VALUES (?1, ?2, ?3)",
        params![session_id, ts as i64, data_str],
    );
    let _ = conn.execute(
        "UPDATE sessions SET updated_ms = ?1 WHERE id = ?2",
        params![ts as i64, session_id],
    );
}

pub fn read_session_lines(session_id: &str) -> Vec<String> {
    if session_id.trim().is_empty() {
        return Vec::new();
    }
    let conn = db().lock().unwrap_or_else(|e| e.into_inner());
    let mut stmt = match conn.prepare(
        "SELECT ts, data FROM session_events WHERE session_id = ?1 ORDER BY seq ASC",
    ) {
        Ok(s) => s,
        Err(_) => return Vec::new(),
    };
    let rows = stmt.query_map(params![session_id], |r| {
        let ts: i64 = r.get(0)?;
        let data_str: String = r.get(1)?;
        Ok((ts as u64, data_str))
    });
    let mut out = Vec::new();
    if let Ok(iter) = rows {
        for item in iter.flatten() {
            let (ts, data_str) = item;
            out.push(format!("{{\"ts\":{},\"data\":{}}}", ts, data_str));
        }
    }
    out
}

pub fn read_session_lines_with_abstract(session_id: &str) -> Vec<(String, Option<String>)> {
    if session_id.trim().is_empty() {
        return Vec::new();
    }
    let conn = db().lock().unwrap_or_else(|e| e.into_inner());
    let mut stmt = match conn.prepare(
        "SELECT ts, data, abstract FROM session_events WHERE session_id = ?1 ORDER BY seq ASC",
    ) {
        Ok(s) => s,
        Err(_) => return Vec::new(),
    };
    let rows = stmt.query_map(params![session_id], |r| {
        let ts: i64 = r.get(0)?;
        let data_str: String = r.get(1)?;
        let abs: Option<String> = r.get(2)?;
        Ok((ts as u64, data_str, abs))
    });
    let mut out = Vec::new();
    if let Ok(iter) = rows {
        for item in iter.flatten() {
            let (ts, data_str, abs) = item;
            out.push((format!("{{\"ts\":{},\"data\":{}}}", ts, data_str), abs));
        }
    }
    out
}

pub fn update_latest_user_msg_abstract(session_id: &str, abstract_text: &str) {
    if session_id.trim().is_empty() || abstract_text.trim().is_empty() {
        return;
    }
    let conn = db().lock().unwrap_or_else(|e| e.into_inner());
    let mut target_seq: Option<i64> = None;
    if let Ok(mut stmt) = conn.prepare(
        "SELECT seq, data FROM session_events WHERE session_id = ?1 ORDER BY seq DESC LIMIT 30",
    ) {
        if let Ok(rows) = stmt.query_map(params![session_id], |r| {
            let seq: i64 = r.get(0)?;
            let data_str: String = r.get(1)?;
            Ok((seq, data_str))
        }) {
            for row in rows.flatten() {
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(&row.1) {
                    if v.get("ev").and_then(|e| e.as_str()) == Some("user_msg") {
                        target_seq = Some(row.0);
                        break;
                    }
                }
            }
        }
    }
    if let Some(seq) = target_seq {
        let _ = conn.execute(
            "UPDATE session_events SET abstract = ?1 WHERE seq = ?2",
            params![abstract_text, seq],
        );
    }
}

pub fn replace_session_lines(session_id: &str, lines: &[String]) {
    let conn = db().lock().unwrap_or_else(|e| e.into_inner());
    let mut existing_abs: Vec<Option<String>> = Vec::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT abstract FROM session_events WHERE session_id = ?1 ORDER BY seq ASC",
    ) {
        if let Ok(rows) = stmt.query_map(params![session_id], |r| r.get::<_, Option<String>>(0)) {
            for r in rows.flatten() {
                existing_abs.push(r);
            }
        }
    }
    let Ok(tx) = conn.unchecked_transaction() else {
        return;
    };
    let _ = tx.execute(
        "DELETE FROM session_events WHERE session_id = ?1",
        params![session_id],
    );
    for (idx, ln) in lines.iter().enumerate() {
        let trimmed = ln.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Ok(rec) = serde_json::from_str::<serde_json::Value>(trimmed) {
            let ts = rec.get("ts").and_then(serde_json::Value::as_u64).unwrap_or(0) as i64;
            let data_str = rec
                .get("data")
                .map(|d| d.to_string())
                .unwrap_or_else(|| "{}".to_string());
            let abs_opt = rec
                .get("abstract")
                .and_then(|a| a.as_str())
                .map(String::from)
                .or_else(|| existing_abs.get(idx).cloned().flatten());
            let _ = tx.execute(
                "INSERT INTO session_events (session_id, ts, data, abstract) VALUES (?1, ?2, ?3, ?4)",
                params![session_id, ts, data_str, abs_opt],
            );
        }
    }
    let _ = tx.commit();
}

pub fn delete_session_events(session_id: &str) {
    let conn = db().lock().unwrap_or_else(|e| e.into_inner());
    let _ = conn.execute(
        "DELETE FROM session_events WHERE session_id = ?1",
        params![session_id],
    );
    let _ = conn.execute(
        "DELETE FROM session_diffs WHERE session_id = ?1",
        params![session_id],
    );
    let _ = conn.execute(
        "DELETE FROM session_snapshots WHERE session_id = ?1",
        params![session_id],
    );
    let _ = conn.execute(
        "DELETE FROM session_exported_files WHERE session_id = ?1",
        params![session_id],
    );
}

pub fn save_session_diff(diff_id: &str, session_id: &str, ts: u64, data: &str) {
    let conn = db().lock().unwrap_or_else(|e| e.into_inner());
    let _ = conn.execute(
        "INSERT OR REPLACE INTO session_diffs (diff_id, session_id, ts, data) VALUES (?1, ?2, ?3, ?4)",
        params![diff_id, session_id, ts as i64, data],
    );
}

pub fn load_session_diff(diff_id: &str) -> Option<String> {
    let conn = db().lock().unwrap_or_else(|e| e.into_inner());
    conn.query_row(
        "SELECT data FROM session_diffs WHERE diff_id = ?1",
        params![diff_id],
        |r| r.get(0),
    )
    .ok()
}

pub fn save_session_exported_file(
    id: &str,
    session_id: &str,
    ts: u64,
    file_path: &str,
    file_name: &str,
    ext: &str,
    kind: &str,
    mcp_id: &str,
) {
    let conn = db().lock().unwrap_or_else(|e| e.into_inner());
    let _ = conn.execute(
        "INSERT OR REPLACE INTO session_exported_files (id, session_id, ts, file_path, file_name, ext, kind, mcp_id) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![id, session_id, ts as i64, file_path, file_name, ext, kind, mcp_id],
    );
}

pub fn list_session_exported_file_ids(session_id: &str) -> std::collections::HashSet<String> {
    let mut set = std::collections::HashSet::new();
    if session_id.trim().is_empty() {
        return set;
    }
    let conn = db().lock().unwrap_or_else(|e| e.into_inner());
    if let Ok(mut stmt) = conn.prepare("SELECT id FROM session_exported_files WHERE session_id = ?1") {
        if let Ok(rows) = stmt.query_map(params![session_id], |r| r.get::<_, String>(0)) {
            for id in rows.flatten() {
                set.insert(id);
            }
        }
    }
    set
}

pub fn delete_session_exported_files_by_ids(ids: &[String]) {
    if ids.is_empty() {
        return;
    }
    let conn = db().lock().unwrap_or_else(|e| e.into_inner());
    for id in ids {
        let _ = conn.execute("DELETE FROM session_exported_files WHERE id = ?1", params![id]);
    }
}

pub fn get_session_exported_file_path(id: &str) -> Option<String> {
    let conn = db().lock().unwrap_or_else(|e| e.into_inner());
    conn.query_row(
        "SELECT file_path FROM session_exported_files WHERE id = ?1",
        params![id],
        |r| r.get(0),
    )
    .ok()
}

pub fn read_session_events_with_seq(session_id: &str) -> Vec<(i64, u64, String)> {
    if session_id.trim().is_empty() {
        return Vec::new();
    }
    let conn = db().lock().unwrap_or_else(|e| e.into_inner());
    let mut stmt = match conn.prepare(
        "SELECT seq, ts, data FROM session_events WHERE session_id = ?1 ORDER BY seq ASC",
    ) {
        Ok(s) => s,
        Err(_) => return Vec::new(),
    };
    let rows = stmt.query_map(params![session_id], |r| {
        let seq: i64 = r.get(0)?;
        let ts: i64 = r.get(1)?;
        let data_str: String = r.get(2)?;
        Ok((seq, ts as u64, data_str))
    });
    let mut out = Vec::new();
    if let Ok(iter) = rows {
        for item in iter.flatten() {
            out.push(item);
        }
    }
    out
}

pub fn update_session_event_by_seq(seq: i64, data_str: &str) {
    let conn = db().lock().unwrap_or_else(|e| e.into_inner());
    let _ = conn.execute(
        "UPDATE session_events SET data = ?1 WHERE seq = ?2",
        params![data_str, seq],
    );
}

pub fn insert_session_events_before_seq(
    session_id: &str,
    before_seq: i64,
    events: &[(u64, serde_json::Value)],
) {
    if session_id.trim().is_empty() || events.is_empty() {
        return;
    }
    let mut conn = db().lock().unwrap_or_else(|e| e.into_inner());
    let tx = match conn.transaction() {
        Ok(t) => t,
        Err(_) => return,
    };
    let mut tail: Vec<(i64, String, Option<String>)> = Vec::new();
    {
        if let Ok(mut stmt) = tx.prepare(
            "SELECT ts, data, abstract FROM session_events WHERE session_id = ?1 AND seq >= ?2 ORDER BY seq ASC",
        ) {
            if let Ok(rows) = stmt.query_map(params![session_id, before_seq], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, Option<String>>(2)?,
                ))
            }) {
                for row in rows.flatten() {
                    tail.push(row);
                }
            }
        }
    }
    let _ = tx.execute(
        "DELETE FROM session_events WHERE session_id = ?1 AND seq >= ?2",
        params![session_id, before_seq],
    );
    for (ts, val) in events {
        if let Ok(s) = serde_json::to_string(val) {
            let _ = tx.execute(
                "INSERT INTO session_events (session_id, ts, data) VALUES (?1, ?2, ?3)",
                params![session_id, *ts as i64, s],
            );
        }
    }
    for (ts, data, abs) in tail {
        let _ = tx.execute(
            "INSERT INTO session_events (session_id, ts, data, abstract) VALUES (?1, ?2, ?3, ?4)",
            params![session_id, ts, data, abs],
        );
    }
    let _ = tx.commit();
}

pub fn save_file_snapshot(session_id: &str, turn_ts: u64, file_path: &str, existed: bool, content: &str) {
    let conn = db().lock().unwrap_or_else(|e| e.into_inner());
    let _ = conn.execute(
        "INSERT INTO session_snapshots (session_id, turn_ts, file_path, existed, content) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![session_id, turn_ts as i64, file_path, if existed { 1i64 } else { 0i64 }, content],
    );
}

pub fn take_snapshots_since(session_id: &str, target_ts: u64) -> Vec<(u64, String, bool, String)> {
    let conn = db().lock().unwrap_or_else(|e| e.into_inner());
    let mut out = Vec::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT turn_ts, file_path, existed, content FROM session_snapshots WHERE session_id = ?1 AND turn_ts >= ?2 ORDER BY turn_ts ASC, id ASC",
    ) {
        if let Ok(rows) = stmt.query_map(params![session_id, target_ts as i64], |r| {
            Ok((
                r.get::<_, i64>(0)?.max(0) as u64,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)? != 0,
                r.get::<_, String>(3)?,
            ))
        }) {
            for row in rows.flatten() {
                out.push(row);
            }
        }
    }
    let _ = conn.execute(
        "DELETE FROM session_snapshots WHERE session_id = ?1 AND turn_ts >= ?2",
        params![session_id, target_ts as i64],
    );
    out
}

pub fn get_all_provider_keys() -> std::collections::HashMap<String, String> {
    let conn = db().lock().unwrap_or_else(|e| e.into_inner());
    let mut out = std::collections::HashMap::new();
    if let Ok(mut stmt) = conn.prepare("SELECT provider_id, encrypted_key FROM provider_keys") {
        if let Ok(rows) = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))) {
            for (pid, ek) in rows.flatten() {
                out.insert(pid, ek);
            }
        }
    }
    out
}

pub fn set_provider_key(provider_id: &str, encrypted_key: &str, updated_ms: u64) {
    let conn = db().lock().unwrap_or_else(|e| e.into_inner());
    if encrypted_key.trim().is_empty() {
        let _ = conn.execute("DELETE FROM provider_keys WHERE provider_id = ?1", params![provider_id]);
    } else {
        let _ = conn.execute(
            "INSERT OR REPLACE INTO provider_keys (provider_id, encrypted_key, updated_ms) VALUES (?1, ?2, ?3)",
            params![provider_id, encrypted_key, updated_ms as i64],
        );
    }
}

pub fn delete_provider_key(provider_id: &str) {
    let conn = db().lock().unwrap_or_else(|e| e.into_inner());
    let _ = conn.execute("DELETE FROM provider_keys WHERE provider_id = ?1", params![provider_id]);
}

fn opt_bool_to_i64(v: Option<bool>) -> Option<i64> {
    v.map(|b| if b { 1 } else { 0 })
}

fn i64_to_opt_bool(v: Option<i64>) -> Option<bool> {
    v.map(|n| n != 0)
}

fn migrate_legacy_model_caps_if_needed(conn: &Connection) {
    let already: Option<String> = conn
        .query_row("SELECT value FROM meta WHERE key = 'migrated_caps_v1'", [], |r| r.get(0))
        .ok();
    if already.as_deref() == Some("1") {
        return;
    }
    let caps_path = data_dir().join("decia-model-caps.json");
    if let Ok(raw) = fs::read_to_string(&caps_path) {
        if let Ok(map) = serde_json::from_str::<std::collections::HashMap<String, crate::model_caps::ModelProfile>>(&raw) {
            if let Ok(tx) = conn.unchecked_transaction() {
                for (k, p) in map {
                    let _ = tx.execute(
                        "INSERT OR IGNORE INTO model_caps (model_key, supports_temperature, supports_reasoning_effort, use_max_completion_tokens)
                         VALUES (?1, ?2, ?3, ?4)",
                        params![
                            k,
                            opt_bool_to_i64(p.supports_temperature),
                            opt_bool_to_i64(p.supports_reasoning_effort),
                            opt_bool_to_i64(p.use_max_completion_tokens),
                        ],
                    );
                }
                let _ = tx.execute("INSERT OR REPLACE INTO meta (key, value) VALUES ('migrated_caps_v1', '1')", []);
                let _ = tx.commit();
                return;
            }
        }
    }
    let _ = conn.execute("INSERT OR REPLACE INTO meta (key, value) VALUES ('migrated_caps_v1', '1')", []);
}

pub fn load_all_model_caps() -> std::collections::HashMap<String, crate::model_caps::ModelProfile> {
    let conn = db().lock().unwrap_or_else(|e| e.into_inner());
    let mut map = std::collections::HashMap::new();
    let mut stmt = match conn.prepare(
        "SELECT model_key, supports_temperature, supports_reasoning_effort, use_max_completion_tokens FROM model_caps",
    ) {
        Ok(s) => s,
        Err(_) => return map,
    };
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            crate::model_caps::ModelProfile {
                supports_temperature: i64_to_opt_bool(r.get(1)?),
                supports_reasoning_effort: i64_to_opt_bool(r.get(2)?),
                use_max_completion_tokens: i64_to_opt_bool(r.get(3)?),
            },
        ))
    });
    if let Ok(iter) = rows {
        for item in iter.flatten() {
            map.insert(item.0, item.1);
        }
    }
    map
}

pub fn upsert_model_cap(key: &str, p: &crate::model_caps::ModelProfile) {
    let conn = db().lock().unwrap_or_else(|e| e.into_inner());
    let _ = conn.execute(
        "INSERT OR REPLACE INTO model_caps (model_key, supports_temperature, supports_reasoning_effort, use_max_completion_tokens)
         VALUES (?1, ?2, ?3, ?4)",
        params![
            key,
            opt_bool_to_i64(p.supports_temperature),
            opt_bool_to_i64(p.supports_reasoning_effort),
            opt_bool_to_i64(p.use_max_completion_tokens),
        ],
    );
}

fn migrate_legacy_automations_if_needed(conn: &Connection) {
    let already: Option<String> = conn
        .query_row("SELECT value FROM meta WHERE key = 'migrated_automations_v1'", [], |r| r.get(0))
        .ok();
    if already.as_deref() == Some("1") {
        return;
    }
    let auto_path = data_dir().join("decia-automations.json");
    if let Ok(raw) = fs::read_to_string(&auto_path) {
        if let Ok(list) = serde_json::from_str::<Vec<crate::automations::Automation>>(&raw) {
            if let Ok(tx) = conn.unchecked_transaction() {
                for a in list {
                    if let Ok(json) = serde_json::to_string(&a) {
                        let _ = tx.execute(
                            "INSERT OR IGNORE INTO automations (id, data) VALUES (?1, ?2)",
                            params![a.id, json],
                        );
                    }
                }
                let _ = tx.execute("INSERT OR REPLACE INTO meta (key, value) VALUES ('migrated_automations_v1', '1')", []);
                let _ = tx.commit();
                return;
            }
        }
    }
    let _ = conn.execute("INSERT OR REPLACE INTO meta (key, value) VALUES ('migrated_automations_v1', '1')", []);
}

pub fn load_all_automations() -> Vec<crate::automations::Automation> {
    let conn = db().lock().unwrap_or_else(|e| e.into_inner());
    let mut list = Vec::new();
    let mut stmt = match conn.prepare("SELECT data FROM automations ORDER BY rowid ASC") {
        Ok(s) => s,
        Err(_) => return list,
    };
    let rows = stmt.query_map([], |r| r.get::<_, String>(0));
    if let Ok(iter) = rows {
        for raw in iter.flatten() {
            if let Ok(a) = serde_json::from_str::<crate::automations::Automation>(&raw) {
                list.push(a);
            }
        }
    }
    list
}

pub fn save_all_automations(list: &[crate::automations::Automation]) {
    let conn = db().lock().unwrap_or_else(|e| e.into_inner());
    let Ok(tx) = conn.unchecked_transaction() else {
        return;
    };
    let _ = tx.execute("DELETE FROM automations", []);
    for a in list {
        if let Ok(json) = serde_json::to_string(a) {
            let _ = tx.execute(
                "INSERT INTO automations (id, data) VALUES (?1, ?2)",
                params![a.id, json],
            );
        }
    }
    let _ = tx.commit();
}

pub fn load_project_dream_state(project_key: &str) -> (u64, u64) {
    let conn = db().lock().unwrap_or_else(|e| e.into_inner());
    conn.query_row(
        "SELECT last_dream_ms, last_seen_session_ms FROM project_dream_state WHERE project_key = ?1",
        params![project_key],
        |r| Ok((r.get::<_, i64>(0)? as u64, r.get::<_, i64>(1)? as u64)),
    )
    .unwrap_or((0, 0))
}

pub fn save_project_dream_state(project_key: &str, last_dream_ms: u64, last_seen_session_ms: u64) {
    let conn = db().lock().unwrap_or_else(|e| e.into_inner());
    let _ = conn.execute(
        "INSERT INTO project_dream_state (project_key, last_dream_ms, last_seen_session_ms)
         VALUES (?1, ?2, ?3)
         ON CONFLICT(project_key) DO UPDATE SET
           last_dream_ms = excluded.last_dream_ms,
           last_seen_session_ms = excluded.last_seen_session_ms",
        params![project_key, last_dream_ms as i64, last_seen_session_ms as i64],
    );
}

pub fn load_project_force_semantic(project_key: &str) -> bool {
    let conn = db().lock().unwrap_or_else(|e| e.into_inner());
    conn.query_row(
        "SELECT force_semantic_search FROM project_settings WHERE project_key = ?1",
        params![project_key],
        |r| Ok(r.get::<_, i64>(0)? != 0),
    )
    .unwrap_or(false)
}

pub fn save_project_force_semantic(project_key: &str, enabled: bool) {
    let conn = db().lock().unwrap_or_else(|e| e.into_inner());
    let _ = conn.execute(
        "INSERT INTO project_settings (project_key, force_semantic_search)
         VALUES (?1, ?2)
         ON CONFLICT(project_key) DO UPDATE SET
           force_semantic_search = excluded.force_semantic_search",
        params![project_key, if enabled { 1i64 } else { 0i64 }],
    );
}

pub fn clear_all_project_force_semantic() {
    let conn = db().lock().unwrap_or_else(|e| e.into_inner());
    let _ = conn.execute("UPDATE project_settings SET force_semantic_search = 0", []);
}

pub fn load_project_custom_path(project_key: &str) -> Option<String> {
    let conn = db().lock().unwrap_or_else(|e| e.into_inner());
    conn.query_row(
        "SELECT custom_path FROM project_settings WHERE project_key = ?1",
        params![project_key],
        |r| r.get::<_, Option<String>>(0),
    )
    .ok()
    .flatten()
    .map(|s| s.trim().to_string())
    .filter(|s| !s.is_empty())
}

pub fn save_project_custom_path(project_key: &str, custom_path: Option<&str>) {
    let conn = db().lock().unwrap_or_else(|e| e.into_inner());
    let val = custom_path.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let _ = conn.execute(
        "INSERT INTO project_settings (project_key, force_semantic_search, custom_path)
         VALUES (?1, 0, ?2)
         ON CONFLICT(project_key) DO UPDATE SET
           custom_path = excluded.custom_path",
        params![project_key, val],
    );
}

pub fn list_custom_project_paths() -> Vec<(String, String)> {
    let conn = db().lock().unwrap_or_else(|e| e.into_inner());
    let mut stmt = match conn.prepare("SELECT project_key, custom_path FROM project_settings WHERE custom_path IS NOT NULL AND TRIM(custom_path) != ''") {
        Ok(s) => s,
        Err(_) => return vec![],
    };
    let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)));
    let mut out = vec![];
    if let Ok(iter) = rows {
        for r in iter.flatten() {
            out.push(r);
        }
    }
    out
}

pub fn list_force_semantic_projects() -> Vec<String> {
    let conn = db().lock().unwrap_or_else(|e| e.into_inner());
    let mut stmt = match conn.prepare("SELECT project_key FROM project_settings WHERE force_semantic_search != 0") {
        Ok(s) => s,
        Err(_) => return vec![],
    };
    let rows = stmt.query_map([], |r| r.get::<_, String>(0));
    let mut out = vec![];
    if let Ok(iter) = rows {
        for r in iter.flatten() {
            out.push(r);
        }
    }
    out
}

pub fn get_meta(key: &str) -> Option<String> {
    let conn = db().lock().unwrap_or_else(|e| e.into_inner());
    conn.query_row(
        "SELECT value FROM meta WHERE key = ?1",
        params![key],
        |r| r.get(0),
    )
    .ok()
}

pub fn set_meta(key: &str, value: &str) {
    let conn = db().lock().unwrap_or_else(|e| e.into_inner());
    let _ = conn.execute(
        "INSERT OR REPLACE INTO meta (key, value) VALUES (?1, ?2)",
        params![key, value],
    );
}

pub fn delete_meta(key: &str) {
    let conn = db().lock().unwrap_or_else(|e| e.into_inner());
    let _ = conn.execute("DELETE FROM meta WHERE key = ?1", params![key]);
}

pub fn rename_project_records(old_name: &str, new_name: &str) {
    let conn = db().lock().unwrap_or_else(|e| e.into_inner());
    let _ = conn.execute(
        "UPDATE project_settings SET project_key = ?2 WHERE project_key = ?1",
        params![old_name, new_name],
    );
    let _ = conn.execute(
        "UPDATE sessions SET project = ?2 WHERE project = ?1",
        params![old_name, new_name],
    );
}

pub fn list_session_bookmarks(session_id: &str) -> Vec<String> {
    let mut out = Vec::new();
    let conn = DB_CONN.get_or_init(|| Mutex::new(open_and_init()));
    if let Ok(guard) = conn.lock() {
        if let Ok(mut stmt) = guard.prepare(
            "SELECT msg_key FROM session_bookmarks WHERE session_id = ?1 ORDER BY created_at ASC",
        ) {
            if let Ok(rows) = stmt.query_map(params![session_id], |row| row.get::<_, String>(0)) {
                for r in rows.flatten() {
                    out.push(r);
                }
            }
        }
    }
    out
}

pub fn vault_key_get() -> Option<String> {
    let conn = DB_CONN.get_or_init(|| Mutex::new(open_and_init()));
    let guard = conn.lock().ok()?;
    let _ = guard.execute_batch(
        "CREATE TABLE IF NOT EXISTS vault_internal (id TEXT PRIMARY KEY, key_hex TEXT NOT NULL);"
    );
    guard
        .query_row(
            "SELECT key_hex FROM vault_internal WHERE id = 'master_v3'",
            [],
            |row| row.get::<_, String>(0),
        )
        .ok()
}

pub fn vault_key_set(key_hex: &str) -> Result<(), String> {
    let conn = DB_CONN.get_or_init(|| Mutex::new(open_and_init()));
    let guard = conn.lock().map_err(|e| e.to_string())?;
    guard
        .execute_batch(
            "CREATE TABLE IF NOT EXISTS vault_internal (id TEXT PRIMARY KEY, key_hex TEXT NOT NULL);"
        )
        .map_err(|e| e.to_string())?;
    guard
        .execute(
            "INSERT OR REPLACE INTO vault_internal (id, key_hex) VALUES ('master_v3', ?1)",
            params![key_hex],
        )
        .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn vault_key_purge() {
    if let Ok(guard) = DB_CONN.get_or_init(|| Mutex::new(open_and_init())).lock() {
        let _ = guard.execute_batch("DROP TABLE IF EXISTS vault_internal;");
    }
}

pub fn set_session_bookmark(session_id: &str, msg_key: &str, bookmarked: bool, now_ms: u64) -> Result<(), String> {
    let conn = DB_CONN.get_or_init(|| Mutex::new(open_and_init()));
    let guard = conn.lock().map_err(|e| e.to_string())?;
    if bookmarked {
        guard
            .execute(
                "INSERT OR REPLACE INTO session_bookmarks (session_id, msg_key, created_at) VALUES (?1, ?2, ?3)",
                params![session_id, msg_key, now_ms as i64],
            )
            .map_err(|e| e.to_string())?;
    } else {
        guard
            .execute(
                "DELETE FROM session_bookmarks WHERE session_id = ?1 AND msg_key = ?2",
                params![session_id, msg_key],
            )
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}
