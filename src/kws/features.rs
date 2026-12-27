//! Log-mel front-end. Must match `training/features.py` exactly.
//!
//! 16 kHz mono, frame 400 / hop 160, symmetric Hann, FFT 512 (zero padded), power spectrum,
//! 40 HTK mel filters 50..6500 Hz, ln(mel + 1e-5).

pub const WIN: usize = 400;
pub const HOP: usize = 160;
pub const NFFT: usize = 512;
pub const NMEL: usize = 40;
pub const NBIN: usize = NFFT / 2 + 1;
const FMIN: f64 = 50.0;
const FMAX: f64 = 6500.0;
const SR: f64 = 16000.0;
const EPS: f32 = 1e-5;

fn hz2mel(f: f64) -> f64 {
    2595.0 * (1.0 + f / 700.0).log10()
}
fn mel2hz(m: f64) -> f64 {
    700.0 * (10f64.powf(m / 2595.0) - 1.0)
}

pub struct Mel {
    hann: Vec<f32>,
    tw_re: Vec<f32>,
    tw_im: Vec<f32>,
    rev: Vec<u16>,
    /// per mel band: (first bin, weights)
    fb: Vec<(usize, Vec<f32>)>,
    re: Vec<f32>,
    im: Vec<f32>,
}

impl Mel {
    pub fn new() -> Self {
        let hann = (0..WIN)
            .map(|n| (0.5 - 0.5 * (2.0 * std::f64::consts::PI * n as f64 / (WIN - 1) as f64).cos()) as f32)
            .collect();
        let tw_re = (0..NFFT / 2)
            .map(|k| (2.0 * std::f64::consts::PI * k as f64 / NFFT as f64).cos() as f32)
            .collect();
        let tw_im = (0..NFFT / 2)
            .map(|k| (-(2.0 * std::f64::consts::PI * k as f64 / NFFT as f64).sin()) as f32)
            .collect();
        let bits = NFFT.trailing_zeros();
        let rev = (0..NFFT)
            .map(|i| ((i as u32).reverse_bits() >> (32 - bits)) as u16)
            .collect();

        let (m0, m1) = (hz2mel(FMIN), hz2mel(FMAX));
        let pts: Vec<f64> = (0..NMEL + 2)
            .map(|i| mel2hz(m0 + (m1 - m0) * i as f64 / (NMEL + 1) as f64))
            .collect();
        let mut fb = Vec::with_capacity(NMEL);
        for m in 0..NMEL {
            let (lo, c, hi) = (pts[m], pts[m + 1], pts[m + 2]);
            let mut first = usize::MAX;
            let mut w = Vec::new();
            for k in 0..NBIN {
                let f = k as f64 * SR / NFFT as f64;
                let v = ((f - lo) / (c - lo)).min((hi - f) / (hi - c)).max(0.0);
                if v > 0.0 {
                    if first == usize::MAX {
                        first = k;
                    }
                    w.push(v as f32);
                } else if first != usize::MAX {
                    break;
                }
            }
            fb.push((first, w));
        }
        Mel { hann, tw_re, tw_im, rev, fb, re: vec![0.0; NFFT], im: vec![0.0; NFFT] }
    }

    /// `x` must hold at least `WIN` samples. Writes `NMEL` log-mel values.
    pub fn frame(&mut self, x: &[f32], out: &mut [f32]) {
        for i in 0..NFFT {
            let j = self.rev[i] as usize;
            self.re[j] = if i < WIN { x[i] * self.hann[i] } else { 0.0 };
            self.im[j] = 0.0;
        }
        let mut len = 2;
        while len <= NFFT {
            let half = len / 2;
            let step = NFFT / len;
            let mut i = 0;
            while i < NFFT {
                for k in 0..half {
                    let (wr, wi) = (self.tw_re[k * step], self.tw_im[k * step]);
                    let (a, b) = (i + k, i + k + half);
                    let tr = self.re[b] * wr - self.im[b] * wi;
                    let ti = self.re[b] * wi + self.im[b] * wr;
                    self.re[b] = self.re[a] - tr;
                    self.im[b] = self.im[a] - ti;
                    self.re[a] += tr;
                    self.im[a] += ti;
                }
                i += len;
            }
            len <<= 1;
        }
        for (m, (first, w)) in self.fb.iter().enumerate() {
            let mut s = 0.0f32;
            for (j, wt) in w.iter().enumerate() {
                let k = first + j;
                s += wt * (self.re[k] * self.re[k] + self.im[k] * self.im[k]);
            }
            out[m] = (s + EPS).ln();
        }
    }
}
