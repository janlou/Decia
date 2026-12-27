use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};

static WHISPER_CACHE: OnceLock<Mutex<Option<(PathBuf, WhisperContext)>>> = OnceLock::new();

fn cache() -> &'static Mutex<Option<(PathBuf, WhisperContext)>> {
    WHISPER_CACHE.get_or_init(|| Mutex::new(None))
}

fn is_hallucination(s: &str) -> bool {
    let t = s.trim();
    if t.is_empty() {
        return true;
    }
    let lower = t.to_lowercase();
    matches!(
        lower.as_str(),
        "[blank_audio]" | "(blank audio)" | "[silence]" | "(silence)" | "[music]" | "(music)" | "[inaudible]" | "you" | "thank you."
    ) || (t.starts_with('[') && t.ends_with(']'))
        || (t.starts_with('(') && t.ends_with(')'))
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

pub fn transcribe_pcm16k(model_path: &Path, lang: &str, samples: &[f32]) -> Result<String, String> {
    if samples.len() < 3200 {
        return Ok(String::new());
    }
    let mut guard = cache().lock().map_err(|_| "whisper cache lock poisoned".to_string())?;
    let need_load = match guard.as_ref() {
        Some((p, _)) => p != model_path,
        None => true,
    };
    if need_load {
        let p_str = model_path.to_str().ok_or_else(|| "invalid model path".to_string())?;
        let ctx = WhisperContext::new_with_params(p_str, WhisperContextParameters::default())
            .map_err(|e| format!("cannot load whisper model: {e}"))?;
        *guard = Some((model_path.to_path_buf(), ctx));
    }
    let ctx = &guard.as_ref().unwrap().1;
    let mut state = ctx
        .create_state()
        .map_err(|e| format!("cannot create whisper state: {e}"))?;

    let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
    // Cap threads to half of available cores (2..=3) to avoid pegging CPU
    let n_threads = std::thread::available_parallelism()
        .map(|n| (n.get() / 2).clamp(2, 3))
        .unwrap_or(2) as i32;
    params.set_n_threads(n_threads);
    params.set_language(Some(lang));
    params.set_translate(false);
    params.set_no_context(true);
    // Keep Whisper's built-in repetition guard active: with temperature_inc == 0.0
    // the decoder never retries, so a greedy repetition loop (same phrase repeated
    // until max_tokens) can never recover. 0.2 is whisper.cpp's default fallback step.
    params.set_temperature(0.0);
    params.set_temperature_inc(0.2);
    // Bound the token budget by utterance duration (roughly 12 tokens/sec + margin)
    // so a looping decode cannot run away to the full 96-token cap on a short command.
    let dur_secs = samples.len() as f32 / 16000.0;
    let max_tokens = ((dur_secs * 12.0).round() as i32 + 16).clamp(24, 96);
    params.set_max_tokens(max_tokens);
    params.set_suppress_blank(true);
    params.set_suppress_nst(true);
    params.set_print_special(false);
    params.set_print_progress(false);
    params.set_print_realtime(false);
    params.set_print_timestamps(false);
    params.set_no_timestamps(true);
    params.set_single_segment(true);

    // Shrink encoder audio_ctx to match actual utterance duration (50 frames/sec + 1.5s margin)
    // instead of always encoding a full 30-second (1500-frame) window.
    let est_frames = (samples.len() / 320) + 75;
    let aligned_frames = ((est_frames + 63) / 64) * 64;
    if aligned_frames < 1500 {
        params.set_audio_ctx(aligned_frames.max(128) as i32);
    }

    #[cfg(windows)]
    let _prio_guard = win_prio::BelowNormalGuard::enter();

    state
        .full(params, samples)
        .map_err(|e| format!("whisper inference failed: {e}"))?;

    let n_seg = state.full_n_segments();
    let mut out = String::new();
    for i in 0..n_seg {
        if let Some(seg) = state.get_segment(i) {
            if let Ok(txt) = seg.to_str_lossy() {
                let t = txt.trim();
                if !is_hallucination(t) {
                    if !out.is_empty() {
                        out.push(' ');
                    }
                    out.push_str(t);
                }
            }
        }
    }
    Ok(out.trim().to_string())
}

fn repetition_key(token: &str) -> String {
    token
        .trim_matches(|c: char| !c.is_alphanumeric() && c != '\u{200c}')
        .to_lowercase()
}

/// Returns candidate transcripts for a possibly looping STT output.
///
/// The first element is always the original (trimmed) text. When the transcript is a
/// repeated phrase loop, additional elements are all cyclic rotations of the repeated
/// block, because an STT decode window often starts mid-phrase (e.g. the tail of the
/// first repetition appears before the loop). Callers should classify every candidate
/// and keep the one the intent model scores highest.
pub fn repetition_candidates(text: &str) -> Vec<String> {
    let trimmed = text.trim();
    let tokens: Vec<&str> = trimmed.split_whitespace().collect();
    let n = tokens.len();
    let mut out = vec![trimmed.to_string()];
    if n < 4 {
        return out;
    }
    let keys: Vec<String> = tokens.iter().map(|t| repetition_key(t)).collect();

    // Find the periodic token run (period >= 2 tokens, repeated >= 2 times) that
    // covers the largest number of tokens, requiring it to span at least half the
    // transcript so ordinary accidental word repeats are never collapsed.
    let mut best: Option<(usize, usize, usize)> = None; // (coverage, start, period)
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
            // STT may cut the final repetition mid-phrase: count the matching prefix.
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
        let rep = "ها رو باز کن تب سیشن ها رو باز کن تب سیشن ها رو باز کن تب سیشن ها رو باز کن تب سیشن ها رو باز کن تب سیشن ها رو باز ک";
        let c = repetition_candidates(rep);
        assert_eq!(c[0], rep);
        assert!(
            c.iter().any(|x| x == "تب سیشن ها رو باز کن"),
            "expected canonical rotation in {c:?}"
        );
        let twice = repetition_candidates("تب سیشن ها رو باز کن تب سیشن ها رو باز کن");
        assert!(twice.iter().any(|x| x == "تب سیشن ها رو باز کن"), "{twice:?}");
        let plain = repetition_candidates("سشن جدید باز کن");
        assert_eq!(plain, vec!["سشن جدید باز کن".to_string()]);
    }
}
