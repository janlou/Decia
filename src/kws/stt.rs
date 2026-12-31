use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

static TINYASR_CACHE: OnceLock<Mutex<Option<(PathBuf, tinyasr::Models)>>> = OnceLock::new();

fn cache() -> &'static Mutex<Option<(PathBuf, tinyasr::Models)>> {
    TINYASR_CACHE.get_or_init(|| Mutex::new(None))
}

fn is_hallucination(s: &str) -> bool {
    let t = s.trim();
    if t.is_empty() {
        return true;
    }
    let lower = t.to_lowercase();
    matches!(
        lower.as_str(),
        "[blank_audio]" | "(blank audio)" | "[silence]" | "(silence)" | "[music]" | "(music)" | "[inaudible]"
    ) || (t.starts_with('[') && t.ends_with(']'))
        || (t.starts_with('(') && t.ends_with(')'))
}

fn norm_kw(tok: &str) -> String {
    tok.trim_matches(|c: char| !c.is_alphanumeric() && c != '\u{200c}')
        .replace('\u{200c}', "")
        .replace('-', "")
        .replace('ي', "ی")
        .replace('ك', "ک")
        .to_lowercase()
}

/// Apply voice-driven word deletion across all languages:
/// - `backspace` (fixed keyword in all languages)
/// - `بپاک` / `بک اسپیس` / `بک‌اسپیس` (Persian)
/// Each keyword removes itself AND the preceding word.
pub fn apply_voice_backspace(text: &str) -> String {
    apply_voice_backspace_counted(text).0
}

pub fn apply_voice_backspace_counted(text: &str) -> (String, usize) {
    let tokens: Vec<&str> = text.split_whitespace().collect();
    let mut kept: Vec<&str> = Vec::with_capacity(tokens.len());
    let mut removed = 0usize;
    let mut i = 0;
    while i < tokens.len() {
        let cur = norm_kw(tokens[i]);
        // Two-token English form: "back space"
        if cur == "back" && i + 1 < tokens.len() && norm_kw(tokens[i + 1]) == "space" {
            let _ = kept.pop();
            removed += 1;
            i += 2;
            continue;
        }
        // Two-token Persian form: "بک اسپیس"
        if cur == "بک" && i + 1 < tokens.len() && norm_kw(tokens[i + 1]) == "اسپیس" {
            let _ = kept.pop();
            removed += 1;
            i += 2;
            continue;
        }
        // Single-token keywords
        if matches!(cur.as_str(), "backspace" | "بپاک" | "بکاسپیس") {
            let _ = kept.pop();
            removed += 1;
            i += 1;
            continue;
        }
        kept.push(tokens[i]);
        i += 1;
    }
    (kept.join(" "), removed)
}

#[cfg(windows)]
mod win_prio {
    extern "system" {
        fn GetCurrentThread() -> isize;
        fn SetThreadPriority(thread: isize, priority: i32) -> i32;
    }
    const THREAD_PRIORITY_NORMAL: i32 = 0;
    const THREAD_PRIORITY_BELOW_NORMAL: i32 = -1;

    pub struct BelowNormalGuard;
    impl BelowNormalGuard {
        pub fn enter() -> Self {
            unsafe {
                let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
            }
            Self
        }
    }
    impl Drop for BelowNormalGuard {
        fn drop(&mut self) {
            unsafe {
                let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_NORMAL);
            }
        }
    }
}

fn ensure_models_loaded<'a>(
    guard: &'a mut Option<(PathBuf, tinyasr::Models)>,
    model_path: &Path,
) -> Result<&'a tinyasr::Models, String> {
    let vad_path = model_path
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join("silero_vad.onnx");
    if !vad_path.exists() {
        return Err("TinyASR VAD file (silero_vad.onnx) is missing; re-download the voice model.".to_string());
    }
    let need_load = match guard.as_ref() {
        Some((p, _)) => p != model_path,
        None => true,
    };
    if need_load {
        let asr_bytes = std::fs::read(model_path)
            .map_err(|e| format!("cannot read tinyasr model: {e}"))?;
        let vad_bytes = std::fs::read(&vad_path)
            .map_err(|e| format!("cannot read silero_vad.onnx: {e}"))?;
        let models = tinyasr::Models::load(tinyasr::Files {
            asr: &asr_bytes,
            vad: &vad_bytes,
        })
        .map_err(|e| format!("cannot load tinyasr model: {e:?}"))?;
        *guard = Some((model_path.to_path_buf(), models));
    }
    Ok(&guard.as_ref().unwrap().1)
}

/// Pre-loads the selected local TinyASR model in a quiet background thread so the
/// very first wake word or Push-to-Talk streams immediately with zero extra RAM
/// beyond normal active use.
pub fn warmup_model_bg(model_path: PathBuf) {
    std::thread::spawn(move || {
        #[cfg(windows)]
        let _prio_guard = win_prio::BelowNormalGuard::enter();
        if let Ok(mut guard) = cache().try_lock() {
            let _ = ensure_models_loaded(&mut guard, &model_path);
        }
    });
}

pub fn transcribe_pcm16k(model_path: &Path, lang: &str, samples: &[f32]) -> Result<String, String> {
    if samples.len() < 3200 {
        return Ok(String::new());
    }
    let mut guard = cache().lock().map_err(|_| "tinyasr cache lock poisoned".to_string())?;
    let models = ensure_models_loaded(&mut guard, model_path)?;

    let lang_list: Vec<&str> = lang
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    let active_langs: &[&str] = if lang_list.is_empty() { &["fa"] } else { &lang_list };

    #[cfg(windows)]
    let _prio_guard = win_prio::BelowNormalGuard::enter();

    let mut session = tinyasr::Session::new(models, active_langs, Default::default());
    let mut words_out: Vec<String> = Vec::new();
    for ev in session.push(samples).into_iter().chain(session.finish()) {
        if let tinyasr::Event::Commit(words) = ev {
            for w in words {
                let s = w.text.trim();
                if !s.is_empty() {
                    words_out.push(s.to_string());
                }
            }
        }
    }
    let joined = apply_voice_backspace(&words_out.join(" "));
    if is_hallucination(&joined) {
        Ok(String::new())
    } else {
        Ok(joined)
    }
}

/// Handle to a real-time, incremental TinyASR streaming session.
/// Processes only new PCM chunks as they arrive (zero re-decoding) and emits
/// instant word-by-word updates via `Event::Partial`, `Event::Commit`, and `Event::Replace`.
pub struct LiveStreamHandle {
    tx: std::sync::mpsc::Sender<LiveMsg>,
    cancelled: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

enum LiveMsg {
    Push(Vec<f32>),
    Finish(std::sync::mpsc::Sender<Result<String, String>>),
    Cancel,
}

fn format_words_slice(words: &[tinyasr::Word]) -> Vec<String> {
    let mut out = Vec::with_capacity(words.len());
    for w in words {
        let s = w.text.trim();
        if !s.is_empty() {
            out.push(s.to_string());
        }
    }
    out
}

fn build_live_text(committed: &[String], partial: &[String]) -> (String, usize) {
    let mut all = Vec::with_capacity(committed.len() + partial.len());
    all.extend_from_slice(committed);
    all.extend_from_slice(partial);
    let (joined, bs_count) = apply_voice_backspace_counted(&all.join(" "));
    if is_hallucination(&joined) {
        (String::new(), bs_count)
    } else {
        (joined, bs_count)
    }
}

impl LiveStreamHandle {
    pub fn start<F>(model_path: PathBuf, lang: String, mut on_partial: F) -> Self
    where
        F: FnMut(String, bool) + Send + 'static,
    {
        let (tx, rx) = std::sync::mpsc::channel::<LiveMsg>();
        let cancelled = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let cancelled_worker = cancelled.clone();
        std::thread::spawn(move || {
            // Acquire cache lock cooperatively so a cancelled stream never blocks a new utterance.
            let mut guard = loop {
                if cancelled_worker.load(std::sync::atomic::Ordering::Relaxed) {
                    return;
                }
                match cache().try_lock() {
                    Ok(g) => break g,
                    Err(std::sync::TryLockError::WouldBlock) => {
                        std::thread::sleep(std::time::Duration::from_millis(10));
                    }
                    Err(std::sync::TryLockError::Poisoned(_)) => {
                        while let Ok(msg) = rx.recv() {
                            if let LiveMsg::Finish(rtx) = msg {
                                let _ = rtx.send(Err("tinyasr cache lock poisoned".to_string()));
                                break;
                            }
                            if matches!(msg, LiveMsg::Cancel) {
                                break;
                            }
                        }
                        return;
                    }
                }
            };
            let models = match ensure_models_loaded(&mut guard, &model_path) {
                Ok(m) => m,
                Err(e) => {
                    while let Ok(msg) = rx.recv() {
                        if let LiveMsg::Finish(rtx) = msg {
                            let _ = rtx.send(Err(e.clone()));
                            break;
                        }
                        if matches!(msg, LiveMsg::Cancel) {
                            break;
                        }
                    }
                    return;
                }
            };
            let lang_list: Vec<&str> = lang
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .collect();
            let active_langs: &[&str] = if lang_list.is_empty() { &["fa"] } else { &lang_list };

            let mut session = tinyasr::Session::new(models, active_langs, Default::default());
            let mut committed: Vec<String> = Vec::new();
            let mut partial: Vec<String> = Vec::new();
            let mut last_emitted = String::new();
            let mut last_bs_count: usize = 0;

            let apply_events = |events: Vec<tinyasr::Event>,
                                committed: &mut Vec<String>,
                                partial: &mut Vec<String>| {
                for ev in events {
                    match ev {
                        tinyasr::Event::Commit(words) => {
                            committed.extend(format_words_slice(&words));
                            partial.clear();
                        }
                        tinyasr::Event::Replace(words) => {
                            *committed = format_words_slice(&words);
                            partial.clear();
                        }
                        tinyasr::Event::Partial { open, tail } => {
                            let mut next = format_words_slice(&open);
                            next.extend(format_words_slice(&tail));
                            *partial = next;
                        }
                        _ => {}
                    }
                }
            };

            while let Ok(msg) = rx.recv() {
                if cancelled_worker.load(std::sync::atomic::Ordering::Relaxed) {
                    if let LiveMsg::Finish(rtx) = msg {
                        let _ = rtx.send(Ok(String::new()));
                    }
                    break;
                }
                match msg {
                    LiveMsg::Push(chunk) => {
                        if chunk.is_empty() {
                            continue;
                        }
                        let evs = session.push(&chunk);
                        if cancelled_worker.load(std::sync::atomic::Ordering::Relaxed) {
                            break;
                        }
                        if !evs.is_empty() {
                            apply_events(evs, &mut committed, &mut partial);
                            let (cur, bs_count) = build_live_text(&committed, &partial);
                            let bs_triggered = bs_count > last_bs_count;
                            if bs_count != last_bs_count {
                                last_bs_count = bs_count;
                            }
                            if bs_triggered || (!cur.is_empty() && cur != last_emitted) {
                                last_emitted = cur.clone();
                                on_partial(cur, bs_triggered);
                            }
                        }
                    }
                    LiveMsg::Finish(rtx) => {
                        let evs = session.finish();
                        if !evs.is_empty() {
                            apply_events(evs, &mut committed, &mut partial);
                        }
                        partial.clear();
                        let (final_text, _) = build_live_text(&committed, &partial);
                        let _ = rtx.send(Ok(final_text));
                        break;
                    }
                    LiveMsg::Cancel => {
                        break;
                    }
                }
            }
        });
        Self { tx, cancelled }
    }

    pub fn push(&self, chunk: Vec<f32>) {
        if !self.cancelled.load(std::sync::atomic::Ordering::Relaxed) {
            let _ = self.tx.send(LiveMsg::Push(chunk));
        }
    }

    pub fn finish(self) -> Result<String, String> {
        let (rtx, rrx) = std::sync::mpsc::channel();
        self.tx
            .send(LiveMsg::Finish(rtx))
            .map_err(|_| "tinyasr stream worker closed".to_string())?;
        rrx.recv()
            .map_err(|_| "tinyasr stream finish failed".to_string())?
    }

    pub fn cancel(self) {
        self.cancelled.store(true, std::sync::atomic::Ordering::SeqCst);
        let _ = self.tx.send(LiveMsg::Cancel);
    }
}

fn repetition_key(token: &str) -> String {
    token
        .trim_matches(|c: char| !c.is_alphanumeric() && c != '\u{200c}')
        .to_lowercase()
}

pub fn repetition_candidates(text: &str) -> Vec<String> {
    let trimmed = text.trim();
    let tokens: Vec<&str> = trimmed.split_whitespace().collect();
    let n = tokens.len();
    let mut out = vec![trimmed.to_string()];
    if n < 4 {
        return out;
    }
    let keys: Vec<String> = tokens.iter().map(|t| repetition_key(t)).collect();

    let mut best: Option<(usize, usize, usize)> = None;
    for p in 2..=(n / 2) {
        for s in 0..=(n - 2 * p) {
            let block = &keys[s..s + p];
            let mut count = 1usize;
            let mut j = s + p;
            while j + p <= n && keys[j..j + p] == *block {
                count += 1;
                j += p;
            }
            if count < 2 {
                continue;
            }
            let mut tail = 0usize;
            while j + tail < n && keys[j + tail] == keys[s + tail % p] {
                tail += 1;
            }
            let coverage = count * p + tail;
            if coverage * 2 < n {
                continue;
            }
            let replace = match best {
                None => true,
                Some((bc, bs, bp)) => {
                    coverage > bc || (coverage == bc && (p < bp || (p == bp && s < bs)))
                }
            };
            if replace {
                best = Some((coverage, s, p));
            }
        }
    }
    let Some((_, s, p)) = best else {
        return out;
    };
    for r in 0..p {
        let mut parts: Vec<&str> = Vec::with_capacity(p);
        for k in 0..p {
            parts.push(tokens[s + (r + k) % p]);
        }
        let cand = parts.join(" ");
        if !out.iter().any(|x| x == &cand) {
            out.push(cand);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repetition_candidates_recovers_rotated_loop() {
        let rep = "open tab open tab open tab open tab";
        let c = repetition_candidates(rep);
        assert_eq!(c[0], rep);
        assert!(c.iter().any(|x| x == "open tab"), "expected canonical rotation in {c:?}");
        let plain = repetition_candidates("create new session");
        assert_eq!(plain, vec!["create new session".to_string()]);
    }

    #[test]
    fn voice_backspace_removes_keyword_and_previous_word() {
        assert_eq!(apply_voice_backspace("open wrong backspace sessions"), "open sessions");
        assert_eq!(apply_voice_backspace("hello world. Backspace, friend"), "hello friend");
        assert_eq!(apply_voice_backspace("first second backspace backspace"), "");
        assert_eq!(apply_voice_backspace("سلام اشتباه بپاک خوبی"), "سلام خوبی");
        assert_eq!(apply_voice_backspace("سلام اشتباه بک اسپیس خوبی"), "سلام خوبی");
    }
}
