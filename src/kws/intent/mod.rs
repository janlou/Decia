//! # AI Agent Ultra-Light Multilingual Intent Classifier
//!
//! A zero-dependency, sub-millisecond Rust module for mapping Speech-to-Text (STT)
//! transcripts to one of 21 AI Agent command intents across 7 languages:
//! `en`, `fa`, `zh`, `es`, `de`, `fr`, `ru` (with safe cross-lingual fallback for unknown languages).
//! Anything that does not match one of the 21 command classes (including normal prompts,
//! current-session messages and noise) falls back to `Intent::ComposeCurrent`.
//!
//! ## Quick Start
//! ```no_run
//! use ai_intent_classifier::{IntentClassifier, Intent};
//!
//! let model_bytes = include_bytes!("intent_model.bin");
//! let clf = IntentClassifier::from_bytes(model_bytes).expect("valid model");
//!
//! let pred = clf.predict("fa", "تنظیمات ام‌سی‌پی رو باز کن");
//! assert_eq!(pred.intent, Intent::OpenSettingsMcp);
//! ```

use std::collections::HashMap;

pub mod extractor;
pub use extractor::{extract_session_message, extract_session_name, SessionMessage, SessionName};
use std::fmt;
use std::fs;
use std::path::Path;

const MAGIC: [u8; 4] = *b"AICL";
const SUPPORTED_VERSION: u16 = 1;
const FLAG_QUANTIZED_I8: u16 = 1;
const HEADER_LEN: usize = 24;

const FNV_OFFSET_BASIS: u64 = 0xcbf29ce484222325;
const FNV_PRIME: u64 = 0x100000001b3;

/// The 21 trained command intents plus the `ComposeCurrent` fallback intent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Intent {
    /// Fallback for anything that is not one of the 21 command classes.
    ComposeCurrent,
    NewSession,
    SwitchSession,
    SendToSession,
    StopWorking,
    OpenTabSettings,
    OpenSettingsGeneral,
    OpenSettingsAppearance,
    OpenSettingsNotifications,
    OpenSettingsProviders,
    OpenSettingsFeatures,
    OpenSettingsSkills,
    OpenSettingsMcp,
    OpenSettingsNetwork,
    OpenSettingsPlatform,
    OpenSettingsUpdates,
    OpenTabProjects,
    OpenTabAutomations,
    OpenTabTerminal,
    OpenTabBrowser,
    OpenTabContext,
    OpenTabSessions,
}

impl Intent {
    /// Canonical uppercase string identifier matching the specification.
    pub fn as_str(&self) -> &'static str {
        match self {
            Intent::ComposeCurrent => "COMPOSE_CURRENT",
            Intent::NewSession => "NEW_SESSION",
            Intent::SwitchSession => "SWITCH_SESSION",
            Intent::SendToSession => "SEND_TO_SESSION",
            Intent::StopWorking => "STOP_WORKING",
            Intent::OpenTabSettings => "OPEN_TAB_SETTINGS",
            Intent::OpenSettingsGeneral => "OPEN_SETTINGS_GENERAL",
            Intent::OpenSettingsAppearance => "OPEN_SETTINGS_APPEARANCE",
            Intent::OpenSettingsNotifications => "OPEN_SETTINGS_NOTIFICATIONS",
            Intent::OpenSettingsProviders => "OPEN_SETTINGS_PROVIDERS",
            Intent::OpenSettingsFeatures => "OPEN_SETTINGS_FEATURES",
            Intent::OpenSettingsSkills => "OPEN_SETTINGS_SKILLS",
            Intent::OpenSettingsMcp => "OPEN_SETTINGS_MCP",
            Intent::OpenSettingsNetwork => "OPEN_SETTINGS_NETWORK",
            Intent::OpenSettingsPlatform => "OPEN_SETTINGS_PLATFORM",
            Intent::OpenSettingsUpdates => "OPEN_SETTINGS_UPDATES",
            Intent::OpenTabProjects => "OPEN_TAB_PROJECTS",
            Intent::OpenTabAutomations => "OPEN_TAB_AUTOMATIONS",
            Intent::OpenTabTerminal => "OPEN_TAB_TERMINAL",
            Intent::OpenTabBrowser => "OPEN_TAB_BROWSER",
            Intent::OpenTabContext => "OPEN_TAB_CONTEXT",
            Intent::OpenTabSessions => "OPEN_TAB_SESSIONS",
        }
    }

    /// Parse canonical string identifier into `Intent`.
    pub fn from_name(s: &str) -> Option<Self> {
        match s {
            "COMPOSE_CURRENT" => Some(Intent::ComposeCurrent),
            "NEW_SESSION" => Some(Intent::NewSession),
            "SWITCH_SESSION" => Some(Intent::SwitchSession),
            "SEND_TO_SESSION" => Some(Intent::SendToSession),
            "STOP_WORKING" => Some(Intent::StopWorking),
            "OPEN_TAB_SETTINGS" => Some(Intent::OpenTabSettings),
            "OPEN_SETTINGS_GENERAL" => Some(Intent::OpenSettingsGeneral),
            "OPEN_SETTINGS_APPEARANCE" => Some(Intent::OpenSettingsAppearance),
            "OPEN_SETTINGS_NOTIFICATIONS" => Some(Intent::OpenSettingsNotifications),
            "OPEN_SETTINGS_PROVIDERS" => Some(Intent::OpenSettingsProviders),
            "OPEN_SETTINGS_FEATURES" => Some(Intent::OpenSettingsFeatures),
            "OPEN_SETTINGS_SKILLS" => Some(Intent::OpenSettingsSkills),
            "OPEN_SETTINGS_MCP" => Some(Intent::OpenSettingsMcp),
            "OPEN_SETTINGS_NETWORK" => Some(Intent::OpenSettingsNetwork),
            "OPEN_SETTINGS_PLATFORM" => Some(Intent::OpenSettingsPlatform),
            "OPEN_SETTINGS_UPDATES" => Some(Intent::OpenSettingsUpdates),
            "OPEN_TAB_PROJECTS" => Some(Intent::OpenTabProjects),
            "OPEN_TAB_AUTOMATIONS" => Some(Intent::OpenTabAutomations),
            "OPEN_TAB_TERMINAL" => Some(Intent::OpenTabTerminal),
            "OPEN_TAB_BROWSER" => Some(Intent::OpenTabBrowser),
            "OPEN_TAB_CONTEXT" => Some(Intent::OpenTabContext),
            "OPEN_TAB_SESSIONS" => Some(Intent::OpenTabSessions),
            _ => None,
        }
    }
}

impl fmt::Display for Intent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Top candidate entry returned inside [`IntentPrediction`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Candidate {
    pub intent: Intent,
    pub confidence: f32,
}

/// Output of [`IntentClassifier::predict`].
#[derive(Debug, Clone, PartialEq)]
pub struct IntentPrediction {
    /// Final intent after applying the confidence threshold (falls back to `Intent::ComposeCurrent`).
    pub intent: Intent,
    /// Confidence score in `[0.0, 1.0]` for the returned intent.
    pub confidence: f32,
    /// Highest-scoring class prior to threshold fallback.
    pub raw_intent: Intent,
    /// Softmax probability of `raw_intent`.
    pub raw_confidence: f32,
    /// Normalized language code used during feature hashing (`"__unk__"` if unknown).
    pub normalized_lang: &'static str,
    /// True if the prediction fell back to `Intent::ComposeCurrent` because
    /// `raw_confidence < threshold`.
    pub fallback_triggered: bool,
    /// Top 3 ranked candidates with softmax probabilities.
    pub top_candidates: [Candidate; 3],
    /// Session-name slot extracted from the utterance (routing intents only).
    pub session_name: Option<SessionName>,
    /// Cleaned payload message for `SEND_TO_SESSION` (fa/en only; `None` otherwise).
    pub session_message: Option<SessionMessage>,
}

/// Errors encountered while loading or validating an `AICL` binary model.
#[derive(Debug)]
pub enum ClassifierError {
    Io(std::io::Error),
    InvalidHeader(&'static str),
    UnsupportedVersion(u16),
    ChecksumMismatch { expected: u32, actual: u32 },
    TruncatedPayload,
    InvalidUtf8,
    UnknownClass(String),
}

impl fmt::Display for ClassifierError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ClassifierError::Io(e) => write!(f, "I/O error: {e}"),
            ClassifierError::InvalidHeader(msg) => write!(f, "Invalid AICL header: {msg}"),
            ClassifierError::UnsupportedVersion(v) => write!(f, "Unsupported model version: {v}"),
            ClassifierError::ChecksumMismatch { expected, actual } => {
                write!(f, "CRC32 mismatch: expected 0x{expected:08x}, got 0x{actual:08x}")
            }
            ClassifierError::TruncatedPayload => write!(f, "Truncated AICL model payload"),
            ClassifierError::InvalidUtf8 => write!(f, "Invalid UTF-8 in model metadata"),
            ClassifierError::UnknownClass(c) => write!(f, "Unknown class name in model: {c}"),
        }
    }
}

impl std::error::Error for ClassifierError {}

impl From<std::io::Error> for ClassifierError {
    fn from(err: std::io::Error) -> Self {
        ClassifierError::Io(err)
    }
}

/// Ultra-lightweight, thread-safe (`Send + Sync`) multilingual intent classifier.
#[derive(Debug, Clone)]
pub struct IntentClassifier {
    num_buckets: usize,
    num_classes: usize,
    confidence_threshold: f32,
    supported_langs: Vec<String>,
    classes: Vec<Intent>,
    idf: Vec<f32>,
    biases: Vec<f32>,
    scales: Vec<f32>,
    /// Bucket-major quantized int8 weights: `weights[bucket * num_classes + class]`.
    weights_i8: Vec<i8>,
}

impl IntentClassifier {
    /// Load and validate a model from a file on disk.
    pub fn from_file<P: AsRef<Path>>(path: P) -> Result<Self, ClassifierError> {
        let bytes = fs::read(path)?;
        Self::from_bytes(&bytes)
    }

    /// Load and validate a model directly from an in-memory byte slice (e.g. `include_bytes!`).
    pub fn from_bytes(data: &[u8]) -> Result<Self, ClassifierError> {
        if data.len() < HEADER_LEN {
            return Err(ClassifierError::InvalidHeader("file shorter than 24 bytes"));
        }
        if data[0..4] != MAGIC {
            return Err(ClassifierError::InvalidHeader("magic bytes must be AICL"));
        }

        let version = u16::from_le_bytes([data[4], data[5]]);
        if version != SUPPORTED_VERSION {
            return Err(ClassifierError::UnsupportedVersion(version));
        }

        let flags = u16::from_le_bytes([data[6], data[7]]);
        if flags & FLAG_QUANTIZED_I8 == 0 {
            return Err(ClassifierError::InvalidHeader("only quantized int8 (flag=1) is supported"));
        }

        let num_buckets = u32::from_le_bytes([data[8], data[9], data[10], data[11]]) as usize;
        let num_classes = u16::from_le_bytes([data[12], data[13]]) as usize;
        let num_langs = u16::from_le_bytes([data[14], data[15]]) as usize;
        let confidence_threshold = f32::from_le_bytes([data[16], data[17], data[18], data[19]]);
        let expected_crc = u32::from_le_bytes([data[20], data[21], data[22], data[23]]);

        if num_buckets == 0 || num_classes < 3 {
            return Err(ClassifierError::InvalidHeader("invalid bucket or class count"));
        }

        let payload = &data[HEADER_LEN..];
        let actual_crc = crc32_ieee(payload);
        if actual_crc != expected_crc {
            return Err(ClassifierError::ChecksumMismatch {
                expected: expected_crc,
                actual: actual_crc,
            });
        }

        let mut cursor = 0usize;

        let mut supported_langs = Vec::with_capacity(num_langs);
        for _ in 0..num_langs {
            let s = read_len_prefixed_str(payload, &mut cursor)?;
            supported_langs.push(s);
        }

        let mut classes = Vec::with_capacity(num_classes);
        for _ in 0..num_classes {
            let name = read_len_prefixed_str(payload, &mut cursor)?;
            let intent = Intent::from_name(&name).ok_or(ClassifierError::UnknownClass(name))?;
            classes.push(intent);
        }

        let idf_bytes = num_buckets.checked_mul(2).ok_or(ClassifierError::TruncatedPayload)?;
        if cursor + idf_bytes > payload.len() {
            return Err(ClassifierError::TruncatedPayload);
        }
        let mut idf = Vec::with_capacity(num_buckets);
        for _ in 0..num_buckets {
            let q = u16::from_le_bytes([payload[cursor], payload[cursor + 1]]);
            cursor += 2;
            idf.push(q as f32 / 1024.0);
        }

        let vec_f32_bytes = num_classes.checked_mul(4).ok_or(ClassifierError::TruncatedPayload)?;
        if cursor + vec_f32_bytes * 2 > payload.len() {
            return Err(ClassifierError::TruncatedPayload);
        }

        let mut biases = Vec::with_capacity(num_classes);
        for _ in 0..num_classes {
            let v = f32::from_le_bytes([
                payload[cursor],
                payload[cursor + 1],
                payload[cursor + 2],
                payload[cursor + 3],
            ]);
            cursor += 4;
            biases.push(v);
        }

        let mut scales = Vec::with_capacity(num_classes);
        for _ in 0..num_classes {
            let v = f32::from_le_bytes([
                payload[cursor],
                payload[cursor + 1],
                payload[cursor + 2],
                payload[cursor + 3],
            ]);
            cursor += 4;
            scales.push(v);
        }

        let weights_len = num_buckets
            .checked_mul(num_classes)
            .ok_or(ClassifierError::TruncatedPayload)?;
        if cursor + weights_len > payload.len() {
            return Err(ClassifierError::TruncatedPayload);
        }
        let weights_i8: Vec<i8> = payload[cursor..cursor + weights_len]
            .iter()
            .map(|&b| b as i8)
            .collect();

        Ok(Self {
            num_buckets,
            num_classes,
            confidence_threshold,
            supported_langs,
            classes,
            idf,
            biases,
            scales,
            weights_i8,
        })
    }

    /// Override the default confidence threshold for the `Intent::ComposeCurrent` fallback.
    pub fn with_threshold(mut self, threshold: f32) -> Self {
        self.confidence_threshold = threshold.clamp(0.0, 1.0);
        self
    }

    /// Active confidence threshold below which predictions fall back to `Intent::ComposeCurrent`.
    pub fn threshold(&self) -> f32 {
        self.confidence_threshold
    }

    /// Language codes baked into the model.
    pub fn supported_langs(&self) -> &[String] {
        &self.supported_langs
    }

    /// Intent classes baked into the model, in class-index order.
    pub fn classes(&self) -> &[Intent] {
        &self.classes
    }

    /// Predict intent for `(lang, text)`.
    ///
    /// - `lang`: Active UI/STT language code (e.g., `"en"`, `"fa"`, `"fa-IR"`, `"zh-CN"`, `"es"`, `"de"`, `"fr"`, `"ru"`).
    ///   Unknown or empty codes safely fall back to cross-lingual shared features (`"__unk__"`).
    /// - `text`: Raw STT transcript or user utterance.
    pub fn predict(&self, lang: &str, text: &str) -> IntentPrediction {
        self.predict_with_threshold(lang, text, self.confidence_threshold)
    }

    /// Like [`predict`](Self::predict) but with an explicit confidence threshold override
    /// (clamped to `[0.0, 1.0]`) instead of the model's baked-in default.
    pub fn predict_with_threshold(&self, lang: &str, text: &str, threshold: f32) -> IntentPrediction {
        let threshold = threshold.clamp(0.0, 1.0);
        let norm_lang = normalize_lang(lang);
        let raw_feats = extract_raw_features(text, norm_lang);

        if raw_feats.is_empty() {
            let fallback_cand = Candidate {
                intent: Intent::ComposeCurrent,
                confidence: 1.0,
            };
            return IntentPrediction {
                intent: Intent::ComposeCurrent,
                confidence: 1.0,
                raw_intent: Intent::ComposeCurrent,
                raw_confidence: 1.0,
                normalized_lang: norm_lang,
                fallback_triggered: false,
                top_candidates: [fallback_cand, fallback_cand, fallback_cand],
                session_name: None,
                session_message: None,
            };
        }

        // Accumulate sparse hashed raw term frequencies
        let mut raw_buckets: HashMap<usize, f32> = HashMap::with_capacity(raw_feats.len() * 2);
        let nb = self.num_buckets as u64;
        let mut key_buf = String::with_capacity(64);

        for (feat, w) in &raw_feats {
            key_buf.clear();
            key_buf.push_str("*|");
            key_buf.push_str(feat);
            let b_shared = (fnv1a_64(key_buf.as_bytes()) % nb) as usize;
            *raw_buckets.entry(b_shared).or_insert(0.0) += w * 0.55;

            if norm_lang != "__unk__" {
                key_buf.clear();
                key_buf.push_str(norm_lang);
                key_buf.push('|');
                key_buf.push_str(feat);
                let b_lang = (fnv1a_64(key_buf.as_bytes()) % nb) as usize;
                *raw_buckets.entry(b_lang).or_insert(0.0) += *w;
            }
        }

        // Sublinear TF * IDF + L2 normalization
        let mut tfidf_vec: Vec<(usize, f32)> = Vec::with_capacity(raw_buckets.len());
        let mut sq_sum = 0.0f32;
        for (b, tf_raw) in raw_buckets {
            if tf_raw > 0.0 {
                let val = (1.0 + tf_raw.ln()) * self.idf[b];
                sq_sum += val * val;
                tfidf_vec.push((b, val));
            }
        }

        if sq_sum <= 0.0 {
            let fallback_cand = Candidate {
                intent: Intent::ComposeCurrent,
                confidence: 1.0,
            };
            return IntentPrediction {
                intent: Intent::ComposeCurrent,
                confidence: 1.0,
                raw_intent: Intent::ComposeCurrent,
                raw_confidence: 1.0,
                normalized_lang: norm_lang,
                fallback_triggered: false,
                top_candidates: [fallback_cand, fallback_cand, fallback_cand],
                session_name: None,
                session_message: None,
            };
        }

        let inv_norm = 1.0 / sq_sum.sqrt();
        for (_, v) in &mut tfidf_vec {
            *v *= inv_norm;
        }

        // Sparse dot product against bucket-major int8 weights
        let nc = self.num_classes;
        let mut acc = vec![0.0f32; nc];
        for (b, x) in &tfidf_vec {
            let row = &self.weights_i8[b * nc..(b + 1) * nc];
            for (c, &qw) in row.iter().enumerate() {
                acc[c] += (*x) * (qw as f32);
            }
        }

        let mut logits = Vec::with_capacity(nc);
        for c in 0..nc {
            logits.push(self.biases[c] + acc[c] * self.scales[c]);
        }

        // Numerically stable softmax
        let max_logit = logits.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        let mut probs = Vec::with_capacity(nc);
        let mut sum_exp = 0.0f32;
        for &l in &logits {
            let e = (l - max_logit).exp();
            sum_exp += e;
            probs.push(e);
        }
        let inv_sum = 1.0 / sum_exp;
        for p in &mut probs {
            *p *= inv_sum;
        }

        // Rank top 3 classes
        let mut ranked: Vec<(usize, f32)> = probs.iter().copied().enumerate().collect();
        ranked.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));

        let best_intent = self.classes[ranked[0].0];
        let best_prob = ranked[0].1;

        let top_candidates = [
            Candidate {
                intent: self.classes[ranked[0].0],
                confidence: ranked[0].1,
            },
            Candidate {
                intent: self.classes[ranked[1].0],
                confidence: ranked[1].1,
            },
            Candidate {
                intent: self.classes[ranked[2].0],
                confidence: ranked[2].1,
            },
        ];

        let fallback_triggered = best_prob < threshold;
        let final_intent = if fallback_triggered {
            Intent::ComposeCurrent
        } else {
            best_intent
        };

        let (session_name, session_message) = if final_intent == Intent::SwitchSession
            || final_intent == Intent::SendToSession
        {
            (
                extractor::extract_session_name(lang, text),
                if final_intent == Intent::SendToSession {
                    extractor::extract_session_message(lang, text)
                } else {
                    None
                },
            )
        } else {
            (None, None)
        };

        IntentPrediction {
            intent: final_intent,
            confidence: best_prob,
            raw_intent: best_intent,
            raw_confidence: best_prob,
            normalized_lang: norm_lang,
            fallback_triggered,
            top_candidates,
            session_name,
            session_message,
        }
    }
}

fn read_len_prefixed_str(buf: &[u8], cursor: &mut usize) -> Result<String, ClassifierError> {
    if *cursor >= buf.len() {
        return Err(ClassifierError::TruncatedPayload);
    }
    let len = buf[*cursor] as usize;
    *cursor += 1;
    if *cursor + len > buf.len() {
        return Err(ClassifierError::TruncatedPayload);
    }
    let s = std::str::from_utf8(&buf[*cursor..*cursor + len])
        .map_err(|_| ClassifierError::InvalidUtf8)?
        .to_string();
    *cursor += len;
    Ok(s)
}

fn crc32_ieee(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in data {
        crc ^= byte as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

#[inline]
fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut h = FNV_OFFSET_BASIS;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(FNV_PRIME);
    }
    h
}

/// Normalize BCP-47 / ISO language tag into one of the 7 supported codes or `"__unk__"`.
pub fn normalize_lang(lang: &str) -> &'static str {
    let trimmed = lang.trim();
    if trimmed.is_empty() {
        return "__unk__";
    }
    let lower = trimmed.to_ascii_lowercase();
    let primary = lower.split(['-', '_']).next().unwrap_or("");
    match primary {
        "en" | "eng" => "en",
        "fa" | "per" | "fas" => "fa",
        "zh" | "zho" | "cmn" => "zh",
        "es" | "spa" => "es",
        "de" | "deu" | "ger" => "de",
        "fr" | "fra" | "fre" => "fr",
        "ru" | "rus" => "ru",
        _ => "__unk__",
    }
}

#[inline]
fn is_cjk(ch: char) -> bool {
    let cp = ch as u32;
    (0x4E00..=0x9FFF).contains(&cp) || (0x3400..=0x4DBF).contains(&cp)
}

fn normalize_text(text: &str) -> (String, bool) {
    let has_question = text.contains('?') || text.contains('\u{061F}');
    let mut out = String::with_capacity(text.len());
    let mut prev_space = true;

    for raw_ch in text.trim().chars() {
        for mut ch in raw_ch.to_lowercase() {
            let cp = ch as u32;
            // Strip Arabic diacritics & tatweel
            if (0x064B..=0x065F).contains(&cp) || cp == 0x0670 || cp == 0x0640 {
                continue;
            }
            // Zero-width characters: ZWNJ -> space for consistent word segmentation
            if matches!(cp, 0x200C | 0x200B | 0x200D | 0xFEFF) {
                if !prev_space {
                    out.push(' ');
                    prev_space = true;
                }
                continue;
            }
            // Persian / Arabic unification
            ch = match ch {
                '\u{064A}' | '\u{06CC}' | '\u{0649}' | '\u{0626}' => '\u{06CC}', // ي ی ى ئ -> ی
                '\u{0643}' | '\u{06A9}' => '\u{06A9}',                         // ك ک -> ک
                '\u{06C0}' | '\u{0629}' => '\u{0647}',                         // ۀ ة -> ه
                '\u{0622}' | '\u{0623}' | '\u{0625}' => '\u{0627}',             // آ أ إ -> ا
                '\u{0624}' => '\u{0648}',                                      // ؤ -> و
                _ if (0x06F0..=0x06F9).contains(&cp) => {
                    char::from_u32('0' as u32 + (cp - 0x06F0)).unwrap_or(ch)
                }
                _ if (0x0660..=0x0669).contains(&cp) => {
                    char::from_u32('0' as u32 + (cp - 0x0660)).unwrap_or(ch)
                }
                _ => ch,
            };

            if ch.is_alphanumeric() {
                out.push(ch);
                prev_space = false;
            } else if !prev_space {
                out.push(' ');
                prev_space = true;
            }
        }
    }

    let trimmed = out.trim().to_string();
    (trimmed, has_question)
}

fn is_session_word(w: &str) -> bool {
    matches!(
        w,
        "session"
            | "sessions"
            | "chat"
            | "chats"
            | "thread"
            | "threads"
            | "conversation"
            | "conversations"
            | "سشن"
            | "چت"
            | "نشست"
            | "گفتگو"
            | "گفتگوی"
            | "مکالمه"
            | "محاوره"
            | "سیشن"
            | "چط"
            | "سشین"
            | "سسن"
            | "سشون"
            | "سیشون"
            | "سوشن"
            | "sesion"
            | "sesson"
            | "sestion"
            | "sesh"
            | "sesión"
            | "hilo"
            | "conversación"
            | "charla"
            | "sitzung"
            | "konversation"
            | "unterhaltung"
            | "gespräch"
            | "fil"
            | "discussion"
            | "сессия"
            | "сессии"
            | "сессию"
            | "чат"
            | "чату"
            | "диалог"
            | "переписку"
            | "ветка"
    )
}

fn is_directive_word(w: &str) -> bool {
    matches!(
        w,
        "tell"
            | "ask"
            | "send"
            | "forward"
            | "message"
            | "write"
            | "prompt"
            | "say"
            | "saying"
            | "says"
            | "telling"
            | "asking"
            | "instruct"
            | "بگو"
            | "بپرس"
            | "بفرست"
            | "بنویس"
            | "بخواه"
            | "پیام"
            | "ارسال"
            | "بده"
            | "بگی"
            | "بگم"
            | "بگید"
            | "بگین"
            | "بگوش"
            | "بدی"
            | "بدم"
            | "بدیم"
            | "بدهید"
            | "بفرستین"
            | "بفرستید"
            | "بفرستش"
            | "بپرسش"
            | "بخوام"
            | "بخوای"
            | "بخواد"
            | "بخواهد"
            | "دستور"
            | "dile"
            | "pídele"
            | "pidele"
            | "envía"
            | "envia"
            | "manda"
            | "escribe"
            | "reenvía"
            | "pregunta"
            | "sag"
            | "frag"
            | "sende"
            | "schicke"
            | "schreib"
            | "leite"
            | "bitte"
            | "lass"
            | "dis"
            | "demande"
            | "envoie"
            | "transmets"
            | "écris"
            | "ecris"
            | "скажи"
            | "попроси"
            | "отправь"
            | "передай"
            | "напиши"
            | "поручи"
    )
}

fn is_question_task_word(w: &str) -> bool {
    matches!(
        w,
        "how"
            | "what"
            | "why"
            | "which"
            | "explain"
            | "write"
            | "create"
            | "debug"
            | "refactor"
            | "compare"
            | "summarize"
            | "generate"
            | "optimize"
            | "translate"
            | "help"
            | "difference"
            | "چطور"
            | "چرا"
            | "چیه"
            | "کدوم"
            | "توضیح"
            | "بنویس"
            | "دیباگ"
            | "مقایسه"
            | "خلاصه"
            | "بهینه"
            | "ترجمه"
            | "تفاوت"
            | "چقدر"
            | "ایا"
            | "آیا"
            | "میشه"
            | "cómo"
            | "como"
            | "por"
            | "explica"
            | "escribe"
            | "compara"
            | "resume"
            | "ayúdame"
            | "ayudame"
            | "depurar"
            | "traduce"
            | "diferencia"
            | "wie"
            | "warum"
            | "was"
            | "welche"
            | "erkläre"
            | "erklare"
            | "schreibe"
            | "vergleiche"
            | "fasse"
            | "hilf"
            | "unterschied"
            | "übersetze"
            | "comment"
            | "pourquoi"
            | "quoi"
            | "quels"
            | "explique"
            | "écris"
            | "ecris"
            | "aide"
            | "différence"
            | "traduis"
            | "как"
            | "почему"
            | "что"
            | "какие"
            | "объясни"
            | "напиши"
            | "сравни"
            | "отладить"
            | "переведи"
            | "разница"
            | "помоги"
    )
}

/// Prefix rules applied only for fa/en (and unknown-lang fallback): they catch attached
/// Persian clitics ("سشنش", "سیشنو") and plural/verb inflections ("sessions", "telling").
/// Other languages never take this branch, so their features stay byte-identical.
const SESSION_PREFIXES: &[&str] = &[
    "سشن", "سیشن", "سشین", "سسن", "سشون", "سیشون", "سوشن", "نشست", "گفتگ", "مکالم", "محاور", "چت",
    "session", "sesion", "sesson", "sestion", "sesh", "chat", "chet", "thread", "conversation",
];
const DIRECTIVE_PREFIXES: &[&str] = &[
    "بگو", "بگی", "بگم", "بگید", "بگین", "بگوش", "بپرس", "بفرست", "بنویس", "بخواه", "بخوا",
    "بده", "بدی", "بدم", "بدیم", "بدهید", "پیام", "ارسال", "دستور",
    "tell", "ask", "send", "forward", "message", "say", "instruct",
];

/// STT-tolerant token canonicalization applied before feature hashing (fa/en only).
///
/// Whisper frequently mis-transcribes the session keyword ("سیشن/سشین/سسن/سشون" for
/// "سشن", "چط" for "چت") and the same for English ("sesion/sesson/sestion/sesh",
/// "chet"). Mapping those tokens onto the canonical spelling lets the already-trained
/// canonical features fire for variants that never appeared in training.
fn canonicalize_tokens(lang: &str, norm: &str) -> String {
    if lang != "fa" && lang != "en" {
        return norm.to_string();
    }
    let stems: &[(&str, &str)] = if lang == "fa" {
        &[
            ("سیشن", "سشن"),
            ("سشین", "سشن"),
            ("سسن", "سشن"),
            ("سشون", "سشن"),
            ("ساشن", "سشن"),
            ("سیشون", "سشن"),
            ("سوشن", "سشن"),
        ]
    } else {
        &[
            ("sestion", "session"),
            ("sesion", "session"),
            ("sesson", "session"),
            ("sesh", "session"),
        ]
    };
    let mut out = String::with_capacity(norm.len());
    for tok in norm.split(' ') {
        if tok.is_empty() {
            continue;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        if lang == "fa" && tok == "چط" {
            out.push_str("چت");
            continue;
        }
        if lang == "en" && tok == "chet" {
            out.push_str("chat");
            continue;
        }
        let mut mapped = false;
        for (from, to) in stems {
            if let Some(rest) = tok.strip_prefix(from) {
                out.push_str(to);
                out.push_str(rest);
                mapped = true;
                break;
            }
        }
        if !mapped {
            out.push_str(tok);
        }
    }
    out
}

fn extract_raw_features(text: &str, nlang: &str) -> Vec<(String, f32)> {
    let (norm, has_question) = normalize_text(text);
    if norm.is_empty() {
        return Vec::new();
    }
    let norm = canonicalize_tokens(nlang, &norm);

    let tokens: Vec<&str> = norm.split(' ').filter(|t| !t.is_empty()).collect();
    if tokens.is_empty() {
        return Vec::new();
    }

    let mut feats = Vec::with_capacity(tokens.len() * 8 + 32);
    if has_question {
        feats.push(("_meta:has_q".to_string(), 1.1));
    }

    let n = tokens.len();
    let len_bucket = match n {
        1 => "_len:1",
        2 => "_len:2",
        3 => "_len:3",
        4..=5 => "_len:4_5",
        6..=9 => "_len:6_9",
        _ => "_len:10p",
    };
    feats.push((len_bucket.to_string(), 1.0));
    if n <= 4 {
        feats.push(("_len:short".to_string(), 0.8));
    }
    if n >= 8 {
        feats.push(("_len:long".to_string(), 0.8));
    }

    feats.push((format!("^w:{}", tokens[0]), 1.3));
    if n >= 2 {
        feats.push((format!("^w2:{}_{}", tokens[0], tokens[1]), 1.3));
    }
    feats.push((format!("w$:{}", tokens[n - 1]), 1.0));

    for i in 0..n {
        feats.push((format!("w:{}", tokens[i]), 1.0));
        if i + 1 < n {
            feats.push((format!("w2:{}_{}", tokens[i], tokens[i + 1]), 1.25));
        }
        if i + 2 < n {
            feats.push((format!("w3:{}_{}_{}", tokens[i], tokens[i + 1], tokens[i + 2]), 1.2));
        }
    }

    // Character n-grams over bounded normalized text (256 chars max)
    let joined = tokens.join(" ");
    let joined_chars: Vec<char> = joined.chars().take(256).collect();
    let mut padded = Vec::with_capacity(joined_chars.len() + 2);
    padded.push(' ');
    padded.extend_from_slice(&joined_chars);
    padded.push(' ');

    if padded.len() >= 3 {
        for win in padded.windows(3) {
            let s: String = win.iter().collect();
            feats.push((format!("c3:{s}"), 0.55));
        }
    }
    if padded.len() >= 4 {
        for win in padded.windows(4) {
            let s: String = win.iter().collect();
            feats.push((format!("c4:{s}"), 0.55));
        }
    }

    // Compact (space-stripped) n-grams for CJK & Persian ZWNJ/space-collapsed robustness
    let compact: String = tokens.concat();
    let compact_chars: Vec<char> = compact.chars().take(256).collect();
    if compact_chars.len() >= 3 {
        for win in compact_chars.windows(3) {
            let s: String = win.iter().collect();
            feats.push((format!("cc3:{s}"), 0.35));
        }
    }

    let has_cjk = compact_chars.iter().any(|&c| is_cjk(c));
    if has_cjk {
        for i in 0..compact_chars.len() {
            if is_cjk(compact_chars[i]) {
                feats.push((format!("zh1:{}", compact_chars[i]), 0.85));
                if i + 1 < compact_chars.len() && is_cjk(compact_chars[i + 1]) {
                    feats.push((format!("zh2:{}{}", compact_chars[i], compact_chars[i + 1]), 1.15));
                }
            }
        }
    }

    let compact_bounded: String = compact_chars.iter().collect();
    let extended_cues = matches!(nlang, "fa" | "en" | "__unk__");
    let mut has_sess = tokens.iter().any(|&t| is_session_word(t));
    let mut has_dir = tokens.iter().any(|&t| is_directive_word(t));
    if extended_cues {
        if !has_sess {
            has_sess = tokens
                .iter()
                .any(|&t| SESSION_PREFIXES.iter().any(|p| t.starts_with(p)));
        }
        if !has_dir {
            has_dir = tokens
                .iter()
                .any(|&t| DIRECTIVE_PREFIXES.iter().any(|p| t.starts_with(p)));
        }
    }
    has_sess = has_sess || (has_cjk && ["会话", "对话", "聊天"].iter().any(|s| compact_bounded.contains(s)));
    has_dir = has_dir
        || (has_cjk
            && ["告诉", "问", "让", "发给", "发送", "发一", "转告", "顺便"]
                .iter()
                .any(|s| compact_bounded.contains(s)));
    let has_qword = tokens.iter().any(|&t| is_question_task_word(t))
        || (has_cjk
            && ["为什么", "怎么", "如何", "什么", "哪些", "解释", "对比", "总结", "翻译", "帮我调试", "写一个"]
                .iter()
                .any(|s| compact_bounded.contains(s)));

    if has_sess {
        feats.push(("_cue:sess".to_string(), 1.0));
    }
    if has_dir {
        feats.push(("_cue:dir".to_string(), 1.0));
    }
    if has_sess && has_dir {
        feats.push(("_cue:sess_dir".to_string(), 1.8));
    }
    if has_sess && !has_dir && n <= 6 {
        feats.push(("_cue:sess_only_short".to_string(), 1.5));
    }
    if has_qword {
        feats.push(("_cue:qword".to_string(), 1.2));
    }
    if has_qword && !(has_sess && has_dir) {
        feats.push(("_cue:prompt_like".to_string(), 1.1));
    }

    feats
}

#[cfg(test)]
mod tests {
    use super::*;

    fn load_embedded_classifier() -> IntentClassifier {
        let bytes = include_bytes!("intent_model.bin");
        IntentClassifier::from_bytes(bytes).expect("embedded model must parse cleanly")
    }

    #[test]
    fn test_binary_header_and_crc_validation() {
        let clf = load_embedded_classifier();
        assert_eq!(clf.supported_langs().len(), 7);
        // 21 fixed command classes + the trained COMPOSE_CURRENT hard-negative class
        assert_eq!(clf.classes().len(), 22);
        assert!(clf.threshold() > 0.45 && clf.threshold() < 0.55);
        assert_eq!(Intent::from_name("COMPOSE_CURRENT"), Some(Intent::ComposeCurrent));

        let mut corrupted = include_bytes!("intent_model.bin").to_vec();
        let last = corrupted.len() - 1;
        corrupted[last] ^= 0xFF;
        assert!(matches!(
            IntentClassifier::from_bytes(&corrupted),
            Err(ClassifierError::ChecksumMismatch { .. })
        ));

        let bad_magic = b"NOPE\x01\x00\x01\x00\x00\x10\x00\x00\x17\x00\x07\x00\x00\x00\x00\x00\x00\x00\x00\x00";
        assert!(matches!(
            IntentClassifier::from_bytes(bad_magic),
            Err(ClassifierError::InvalidHeader(_))
        ));
    }

    #[test]
    fn test_english_sensitive_boundaries() {
        let clf = load_embedded_classifier();

        assert_eq!(clf.predict("en", "open settings").intent, Intent::OpenTabSettings);
        assert_eq!(clf.predict("en", "open general tab in settings").intent, Intent::OpenSettingsGeneral);
        assert_eq!(clf.predict("en", "open the mcp tab").intent, Intent::OpenSettingsMcp);
        // Normal prompts / questions must fall back to COMPOSE_CURRENT
        assert_eq!(clf.predict("en", "How do I configure an MCP server in Rust?").intent, Intent::ComposeCurrent);
        assert_eq!(clf.predict("en", "Explain the difference between Mutex and RwLock in Rust").intent, Intent::ComposeCurrent);

        assert_eq!(clf.predict("en", "new session").intent, Intent::NewSession);
        assert_eq!(clf.predict("en", "switch to session backend refactor").intent, Intent::SwitchSession);
        assert_eq!(
            clf.predict("en", "switch to session backend refactor and tell it to fix the failing tests").intent,
            Intent::SendToSession
        );
        assert_eq!(clf.predict("en", "stop working").intent, Intent::StopWorking);
        assert_eq!(clf.predict("en", "open terminal").intent, Intent::OpenTabTerminal);
        assert_eq!(clf.predict("en", "open the sessions tab").intent, Intent::OpenTabSessions);
        assert_eq!(clf.predict("en", "show all sessions").intent, Intent::OpenTabSessions);
        // Raw STT repetition: the classifier scores the doubled phrase as OPEN_TAB_SESSIONS;
        // the agent collapses repetition loops before calling the classifier.
        assert_eq!(
            clf.predict("en", "open the sessions tab open the sessions tab").intent,
            Intent::OpenTabSessions
        );
        assert_eq!(clf.predict("en", "open session backend refactor").intent, Intent::SwitchSession);
    }

    #[test]
    fn test_persian_zwnj_and_stt_quirks() {
        let clf = load_embedded_classifier();

        assert_eq!(clf.predict("fa-IR", "تنظیمات رو باز کن").intent, Intent::OpenTabSettings);
        assert_eq!(clf.predict("fa", "تنظیمات ام‌سی‌پی رو باز کن").intent, Intent::OpenSettingsMcp);
        assert_eq!(clf.predict("fa", "تنظیمات ام سی پی رو باز کن").intent, Intent::OpenSettingsMcp);
        assert_eq!(clf.predict("fa", "چرا برنامه من کرش میکنه؟").intent, Intent::ComposeCurrent);
        assert_eq!(clf.predict("fa", "برو به سشن طراحی رابط").intent, Intent::SwitchSession);
        assert_eq!(
            clf.predict("fa", "به سشن طراحی رابط برو و بگو دکمه ذخیره رو بزرگتر کنه").intent,
            Intent::SendToSession
        );
        assert_eq!(clf.predict("fa", "پروژه‌ها رو باز کن").intent, Intent::OpenTabProjects);
        assert_eq!(clf.predict("fa", "مصرف کانتکست رو نشون بده").intent, Intent::OpenTabContext);

        // STT-tolerant canonicalization: session-keyword variants must not turn NEW_SESSION into SWITCH
        assert_eq!(clf.predict("fa", "سیشن جدید باز کن").intent, Intent::NewSession);
        assert_eq!(clf.predict("fa", "سشین جدید باز کن").intent, Intent::NewSession);
        assert_eq!(clf.predict("fa", "سشن ورکینگ رو متوقف کن").intent, Intent::StopWorking);
        assert_eq!(clf.predict("fa", "اتومیشن ها رو باز کن").intent, Intent::OpenTabAutomations);

        // Sessions list/tab must never be routed to SWITCH_SESSION / SEND_TO_SESSION
        assert_eq!(clf.predict("fa", "تب سیشنها را باز کن.").intent, Intent::OpenTabSessions);
        assert_eq!(clf.predict("fa", "تب سشن‌ها رو باز کن").intent, Intent::OpenTabSessions);
        assert_eq!(clf.predict("fa", "تب سشن ها را باز کن").intent, Intent::OpenTabSessions);
        assert_eq!(clf.predict("fa", "لیست سشن‌ها رو نشون بده").intent, Intent::OpenTabSessions);
        assert_eq!(clf.predict("fa", "سشن‌ها رو باز کن").intent, Intent::OpenTabSessions);
        assert_eq!(clf.predict("fa", "سیشن‌ها رو باز کن").intent, Intent::OpenTabSessions);
        // ... while a named session switch stays SWITCH_SESSION
        assert_eq!(clf.predict("fa", "سشن فلان رو باز کن").intent, Intent::SwitchSession);
        assert_eq!(clf.predict("fa", "سشن جدید باز کن").intent, Intent::NewSession);

        // Raw STT repetition loops fall back at the classifier level (the agent collapses repeats first).
        assert_eq!(
            clf.predict(
                "fa",
                "ها رو باز کن تب سیشن ها رو باز کن تب سیشن ها رو باز کن تب سیشن ها رو باز کن تب سیشن ها رو باز کن تب سیشن ها رو باز ک"
            )
            .intent,
            Intent::ComposeCurrent
        );
        assert_eq!(
            clf.predict("fa", "تب سیشن ها رو باز کن تب سیشن ها رو باز کن").intent,
            Intent::ComposeCurrent
        );
    }

    #[test]
    fn test_session_variants_and_cleaned_message() {
        let clf = load_embedded_classifier();

        let p1 = clf.predict("fa", "سیشن فلان رو باز کن");
        assert_eq!(p1.intent, Intent::SwitchSession);
        assert_eq!(p1.session_name.as_ref().map(|s| s.name.as_str()), Some("فلان"));
        assert!(p1.session_message.is_none());

        // STT-tolerant session keyword variants
        let p3 = clf.predict("fa", "به سشن فلان بگو کار قبلی رو تکرار کن");
        assert_eq!(p3.intent, Intent::SendToSession);
        assert_eq!(p3.session_name.as_ref().map(|s| s.name.as_str()), Some("فلان"));
        assert_eq!(
            p3.session_message.as_ref().map(|m| m.text.as_str()),
            Some("کار قبلی رو تکرار کن")
        );

        // Name-before-cue and cleaned payload (en)
        let p4 = clf.predict("en", "pull up the quarterly budget review session");
        assert_eq!(p4.intent, Intent::SwitchSession);
        assert_eq!(
            p4.session_name.as_ref().map(|s| s.name.as_str()),
            Some("quarterly budget review")
        );

        let p5 = clf.predict("en", "switch to the backend refactor session and tell it to fix the failing tests");
        assert_eq!(p5.intent, Intent::SendToSession);
        assert_eq!(p5.session_name.as_ref().map(|s| s.name.as_str()), Some("backend refactor"));
        assert_eq!(
            p5.session_message.as_ref().map(|m| m.text.as_str()),
            Some("fix the failing tests")
        );

        // Open + directive form (fa)
        let p_send = clf.predict("fa", "برو به سشن طراحی رابط و بگو دکمه ذخیره رو بزرگتر کنه");
        assert_eq!(p_send.intent, Intent::SendToSession);
        assert_eq!(p_send.session_name.as_ref().map(|s| s.name.as_str()), Some("طراحی رابط"));
        assert_eq!(
            p_send.session_message.as_ref().map(|m| m.text.as_str()),
            Some("دکمه ذخیره رو بزرگتر کنه")
        );

        // STT-tolerant session keyword variant with «که» before the payload
        let p_var = clf.predict("fa", "سشن طراحی رابط رو باز کن و بگو که پارسر رو بازنویسی کن");
        assert_eq!(p_var.intent, Intent::SendToSession);
        assert_eq!(p_var.session_name.as_ref().map(|s| s.name.as_str()), Some("طراحی رابط"));
        assert_eq!(
            p_var.session_message.as_ref().map(|m| m.text.as_str()),
            Some("پارسر رو بازنویسی کن")
        );
    }

    #[test]
    fn test_compose_current_hard_negatives() {
        let clf = load_embedded_classifier();

        // Hard negatives are trained directly as COMPOSE_CURRENT.
        for (lang, text) in [
            ("fa", "سشن کاربر توی ردیس چطور ذخیره میشه؟"),
            ("fa", "یه تابع بنویس که پیام رو به صف ارسال کنه"),
            ("fa", "چطور یه سرور ام‌سی‌پی بسازم و به ایجنت وصل کنم؟"),
            ("fa", "پروژه من چرا بیلد نمیشه"),
            ("en", "Write a terminal command to find large log files"),
            ("en", "How do I create a new session token securely in JWT?"),
        ] {
            let p = clf.predict(lang, text);
            assert_eq!(p.intent, Intent::ComposeCurrent, "{text}");
            assert_eq!(p.raw_intent, Intent::ComposeCurrent, "{text}");
        }
        // Paraphrase outside the trained commands falls back via the confidence threshold.
        assert_eq!(
            clf.predict("en", "tell the backend refactor session to fix the failing tests").intent,
            Intent::ComposeCurrent
        );

        // Free-form tails on command templates stay commands.
        for (lang, text) in [
            ("fa", "تب ترمینال رو باز کن و لیست فایل های موجود رو بگیر"),
            ("en", "open the terminal tab and list all files"),
        ] {
            let p = clf.predict(lang, text);
            assert_eq!(p.intent, Intent::OpenTabTerminal, "{text}");
            assert!(!p.fallback_triggered, "{text}");
        }
    }

    #[test]
    fn test_explicit_threshold_override() {
        let clf = load_embedded_classifier();
        assert_eq!(clf.predict("en", "open settings").intent, Intent::OpenTabSettings);
        let strict = clf.predict_with_threshold("en", "open settings", 0.999);
        assert_eq!(strict.intent, Intent::ComposeCurrent);
        assert_eq!(strict.raw_intent, Intent::OpenTabSettings);
        assert!(strict.fallback_triggered);
        let relaxed = clf.predict_with_threshold("en", "open settings", 0.5);
        assert_eq!(relaxed.intent, Intent::OpenTabSettings);
        assert!(!relaxed.fallback_triggered);
        // Threshold is clamped to [0, 1].
        assert_eq!(
            clf.predict_with_threshold("en", "open settings", -5.0).intent,
            Intent::OpenTabSettings
        );
        assert_eq!(
            clf.predict_with_threshold("en", "open settings", 5.0).intent,
            Intent::ComposeCurrent
        );
    }

    #[test]
    fn test_other_languages_fallback_safely() {
        let clf = load_embedded_classifier();

        // The trained corpus is en/fa; other languages must fall back to COMPOSE_CURRENT
        for (lang, text) in [
            ("zh", "为什么浏览器渲染这个网格布局错位了？"),
            ("zh", "切换到会话 后端重构"),
            ("de", "Terminal und Prozesse öffnen"),
            ("fr", "arrête l'agent"),
            ("ru", "останови агента"),
        ] {
            assert_eq!(
                clf.predict(lang, text).intent,
                Intent::ComposeCurrent,
                "{lang} {text} must fall back safely"
            );
        }
    }

    #[test]
    fn test_unknown_language_and_noise_fallback() {
        let clf = load_embedded_classifier();

        // Unknown language falls back safely to shared cross-lingual features
        let unk_pred = clf.predict("ja", "open terminal");
        assert_eq!(unk_pred.normalized_lang, "__unk__");
        assert_eq!(unk_pred.intent, Intent::OpenTabTerminal);

        // Empty or unrecognizable noise -> COMPOSE_CURRENT fallback
        assert_eq!(clf.predict("en", "").intent, Intent::ComposeCurrent);
        assert_eq!(clf.predict("en", "   ... ").intent, Intent::ComposeCurrent);
        assert_eq!(clf.predict("en", "uh huh testing one two").intent, Intent::ComposeCurrent);
        assert_eq!(clf.predict("ru", "эээ алло микрофон тест").intent, Intent::ComposeCurrent);
    }
}
