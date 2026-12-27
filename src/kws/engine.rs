//! Streaming wake-word engine.
//!
//! Stage 0 (always on, ~µs per 10 ms): DC-blocker + frame energy + adaptive noise-floor VAD gate.
//! Stage 1 (only while the gate is open): log-mel (incremental) + int8 CNN every 80 ms,
//!         temporal smoothing (N consecutive hits) + cool-down.
//! When the gate is closed nothing but stage 0 runs - no FFT, no network, no allocations.

use super::features::{Mel, HOP, NMEL, WIN};
use super::model::Model;

pub const SR: usize = 16_000;
const WINDOW: usize = SR; // 1 s analysis window
const T: usize = (WINDOW - WIN) / HOP + 1; // 98 frames
const RING: usize = 1 << 15;
const MEL_RING: usize = 128;

#[derive(Clone)]
pub struct Config {
    pub threshold: f32,
    /// consecutive windows above threshold required
    pub min_hits: u32,
    /// seconds of silence after a detection
    pub cooldown: f32,
    /// run the network every N*10 ms while speech is active
    pub infer_every: u64,
    /// gate opens when frame energy > floor + on_db (and > abs_min_db) for 3 frames
    pub on_db: f32,
    pub off_db: f32,
    pub abs_min_db: f32,
    /// keep the best-scoring window of each speech segment (for --dump)
    pub keep_segments: bool,
}

pub enum Event {
    Detected { p: f32, t: f64 },
    VadOpen { t: f64 },
    VadClose { t: f64 },
    Score { p: f32, t: f64 },
    Level { db: f32, floor: f32, active: bool, t: f64 },
    Segment { best_p: f32, window: Vec<f32>, t: f64 },
}

pub struct Engine {
    cfg: Config,
    model: Model,
    mel: Mel,
    pub emit_level: bool,
    ring: Vec<f32>,
    total: u64,
    // DC blocker / gentle high-pass (fc ≈ 80 Hz @ 16 kHz)
    dc_x: f32,
    dc_y: f32,
    // energy frame
    acc: f32,
    acc_n: usize,
    peak: f32,
    prev_y: f32,
    zc: u32,
    prev_e: f32,
    fcount: u64,
    // VAD
    floor: f32,
    above: u32,
    active: bool,
    hang: u32,
    active_frames: u32,
    // Transient / brief loud sound / keyboard-click suppression
    impulse_suppress_until: u64,
    loud_frames: u32,
    cur_streak: u32,
    cur_gap: u32,
    max_streak_loud: u32,
    voiced_frames: u32,
    // mel cache
    mel_ring: Vec<f32>,
    mel_next: u64,
    feat: Vec<f32>,
    // decision
    hits: u32,
    smooth_p: f32,
    suppress_until: u64,
    best_p: f32,
    best_win: Vec<f32>,
}

const HANG: u32 = 40; // 400 ms hold-over after the last loud frame

impl Engine {
    pub fn new(model: Model, cfg: Config) -> Self {
        Engine {
            cfg, model, mel: Mel::new(), emit_level: false,
            ring: vec![0.0; RING], total: 0, dc_x: 0.0, dc_y: 0.0, acc: 0.0, acc_n: 0, peak: 0.0, prev_y: 0.0, zc: 0, prev_e: -60.0, fcount: 0,
            floor: -60.0, above: 0, active: false, hang: 0, active_frames: 0,
            impulse_suppress_until: 0,
            loud_frames: 0,
            cur_streak: 0,
            cur_gap: 0,
            max_streak_loud: 0,
            voiced_frames: 0,
            mel_ring: vec![0.0; MEL_RING * NMEL], mel_next: 0, feat: vec![0.0; T * NMEL],
            hits: 0, smooth_p: 0.0, suppress_until: 0, best_p: 0.0, best_win: Vec::new(),
        }
    }

    pub fn threshold(&self) -> f32 {
        self.cfg.threshold
    }

    fn secs(&self) -> f64 {
        self.total as f64 / SR as f64
    }

    /// Feed 16 kHz mono samples (any chunk size).
    pub fn push(&mut self, x: &[f32], sink: &mut dyn FnMut(Event)) {
        for &s in x {
            // DC blocker (fc ≈ 13 Hz — matches decia.bin training front-end exactly)
            let y = s - self.dc_x + 0.995 * self.dc_y;
            self.dc_x = s;
            self.dc_y = y;
            self.ring[(self.total as usize) & (RING - 1)] = y;
            self.total += 1;
            self.acc += y * y;
            let a = y.abs();
            if a > self.peak {
                self.peak = a;
            }
            if (y >= 0.0) != (self.prev_y >= 0.0) {
                self.zc += 1;
            }
            self.prev_y = y;
            self.acc_n += 1;
            if self.acc_n == HOP {
                let rms = (self.acc / HOP as f32 + 1e-10).sqrt();
                let e = 20.0 * rms.log10();
                let crest_db = 20.0 * ((self.peak + 1e-5) / rms).log10();
                let zcr = self.zc as f32 / HOP as f32;
                self.acc = 0.0;
                self.acc_n = 0;
                self.peak = 0.0;
                self.zc = 0;
                self.fcount += 1;
                self.on_frame(e, crest_db, zcr, sink);
            }
        }
    }

    fn on_frame(&mut self, e: f32, _crest_db: f32, _zcr: f32, sink: &mut dyn FnMut(Event)) {
        let (on_db, off_db, abs_min) = (self.cfg.on_db, self.cfg.off_db, self.cfg.abs_min_db);
        self.prev_e = e;

        // No per-frame impulse kill-switch: plosives like the initial "د" in "دشیا"
        // naturally jump fast in energy. Non-speech rejection runs cleanly on the full
        // 1-second mel spectrogram in verify_speech_window() only when the CNN triggers.

        if self.fcount <= 30 {
            // 300 ms calibration of the noise floor
            self.floor = if self.fcount == 1 { e } else { self.floor * 0.9 + e * 0.1 };
        } else if !self.active {
            let loud = e > self.floor + on_db && e > abs_min;
            self.above = if loud { self.above + 1 } else { 0 };
            // Fast down, slow up — clamp huge spikes so sneezes/impulses don't poison the noise floor
            let e_clamped = e.min(self.floor + 18.0);
            self.floor += (e_clamped - self.floor) * if e < self.floor { 0.25 } else { 0.018 };
            if self.above >= 3 {
                self.active = true;
                self.hang = HANG;
                self.active_frames = 0;
                self.loud_frames = 3;
                self.hits = 0;
                self.smooth_p = 0.0;
                self.best_p = 0.0;
                sink(Event::VadOpen { t: self.secs() });
            }
        } else {
            self.active_frames += 1;
            if e > self.floor + off_db && e > abs_min {
                self.hang = HANG;
                self.loud_frames += 1;
            } else {
                self.hang -= 1;
            }
            if self.active_frames > 300 {
                // Continuous loud background (TV, chatter, fan): gently adapt floor so gate stays responsive
                let e_clamped = e.min(self.floor + 14.0);
                self.floor += (e_clamped - self.floor) * 0.012;
            }
            if self.hang == 0 {
                self.active = false;
                self.above = 0;
                self.hits = 0;
                self.smooth_p = 0.0;
                sink(Event::VadClose { t: self.secs() });
                if self.cfg.keep_segments && !self.best_win.is_empty() {
                    sink(Event::Segment { best_p: self.best_p, window: std::mem::take(&mut self.best_win), t: self.secs() });
                }
            } else if self.fcount % self.cfg.infer_every == 0 {
                self.infer(sink);
            }
        }
        if self.emit_level && self.fcount % 5 == 0 {
            sink(Event::Level { db: e, floor: self.floor, active: self.active, t: self.secs() });
        }
    }

    fn infer(&mut self, sink: &mut dyn FnMut(Event)) {
        if self.fcount < T as u64 + 3 {
            return;
        }
        // last fully available mel frame: covers samples [j*160, j*160+400)
        let last = (self.total - WIN as u64) / HOP as u64;
        let first = last + 1 - T as u64;
        let start = self.mel_next.max(first);
        let mut buf = [0.0f32; WIN];
        for j in start..=last {
            let base = (j as usize) * HOP;
            for (i, b) in buf.iter_mut().enumerate() {
                *b = self.ring[(base + i) & (RING - 1)];
            }
            let o = (j as usize % MEL_RING) * NMEL;
            self.mel.frame(&buf, &mut self.mel_ring[o..o + NMEL]);
        }
        self.mel_next = last + 1;
        // gather window + per-band mean removal (CMN)
        let mut mean = [0.0f32; NMEL];
        for (t, j) in (first..=last).enumerate() {
            let o = (j as usize % MEL_RING) * NMEL;
            for m in 0..NMEL {
                let v = self.mel_ring[o + m];
                self.feat[t * NMEL + m] = v;
                mean[m] += v;
            }
        }
        for t in 0..T {
            for m in 0..NMEL {
                self.feat[t * NMEL + m] -= mean[m] / T as f32;
            }
        }
        let logit = self.model.forward(&self.feat, T, NMEL);
        let p = 1.0 / (1.0 + (-logit).exp());
        let t = self.secs();
        sink(Event::Score { p, t });

        if self.cfg.keep_segments && p >= self.best_p {
            self.best_p = p;
            self.best_win.clear();
            let st = self.total as usize - WINDOW;
            self.best_win.extend((0..WINDOW).map(|i| self.ring[(st + i) & (RING - 1)]));
        }

        // Normal EMA + consecutive-hit tracking (responsive to fast natural speech).
        self.smooth_p = self.smooth_p * 0.25 + p * 0.75;
        if p > self.cfg.threshold {
            self.hits += 1;
        } else if self.hits > 0 && p > self.cfg.threshold * 0.85 && self.smooth_p > self.cfg.threshold * 0.88 {
            // tolerate a single minor dip on fast speech
        } else {
            self.hits = 0;
        }
        if self.hits >= self.cfg.min_hits && self.total >= self.suppress_until {
            // Verify on the actual 1s log-mel spectrogram (no extra FFT, volume-invariant).
            // Blocks keyboard clicks, mouse clicks, claps & sharp isolated bangs while
            // letting quiet, normal, and fast spoken "دشیا" pass cleanly.
            if !self.verify_speech_window(first, last) {
                self.hits = 0;
                self.smooth_p *= 0.4;
                return;
            }
            self.suppress_until = self.total + (self.cfg.cooldown * SR as f32) as u64;
            self.hits = 0;
            self.smooth_p = 0.0;
            sink(Event::Detected { p, t });
        }
    }

    /// Volume-invariant 1s log-mel verifier run ONLY when the CNN triggers.
    /// Separates human vowel speech from keyboard clicks, mouse clicks, claps & brief bangs.
    fn verify_speech_window(&self, first: u64, last: u64) -> bool {
        let mut speech_e = [0.0f32; T];
        let mut high_e = [0.0f32; T];
        let mut n = 0usize;
        for j in first..=last {
            if n >= T {
                break;
            }
            let o = (j as usize % MEL_RING) * NMEL;
            let mut lm = 0.0f32;
            for m in 2..18.min(NMEL) {
                lm += self.mel_ring[o + m];
            }
            let mut hi = 0.0f32;
            for m in 26..NMEL {
                hi += self.mel_ring[o + m];
            }
            speech_e[n] = lm / 16.0;
            high_e[n] = hi / (NMEL.saturating_sub(26).max(1) as f32);
            n += 1;
        }
        if n < 20 {
            return false;
        }
        let mut sorted = speech_e[..n].to_vec();
        sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let floor = sorted[n / 4]; // 25th percentile = window's own noise floor
        let p95 = sorted[(n * 95) / 100];
        let dyn_range = p95 - floor;
        // Must have some clear energy above the window's own background
        if dyn_range < 0.70 {
            return false;
        }
        let thr = floor + 0.45 * dyn_range;
        let mut active_speech = 0usize;
        let mut vowel_frames = 0usize;
        let mut longest_run = 0usize;
        let mut cur_run = 0usize;
        let mut cur_gap = 0usize;
        for i in 0..n {
            let s = speech_e[i];
            let h = high_e[i];
            if s >= thr {
                active_speech += 1;
                cur_gap = 0;
                cur_run += 1;
                if cur_run > longest_run {
                    longest_run = cur_run;
                }
                // Low-mid vowel dominance over high-frequency click/hiss energy
                if s >= h - 0.15 {
                    vowel_frames += 1;
                }
            } else {
                cur_gap += 1;
                if cur_gap > 4 {
                    cur_run = 0;
                }
            }
        }
        // Real spoken "دشیا" (even fast/quiet): >= 120ms active vocal energy, >= 90ms vowel-dominant,
        // and at least one ~100ms continuous vocal core (allowing 40ms consonant gap like 'د'/'ش').
        // Isolated keyboard clicks (20-40ms) or scattered high-freq snaps fail cleanly.
        active_speech >= 12 && vowel_frames >= 9 && longest_run >= 10
    }
}
