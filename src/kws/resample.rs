//! Cheap streaming resampler to 16 kHz: 4th-order Butterworth low-pass (2 biquads) + linear interpolation.

struct Biquad {
    b0: f64, b1: f64, b2: f64, a1: f64, a2: f64,
    z1: f64, z2: f64,
}

impl Biquad {
    fn lowpass(fs: f64, fc: f64, q: f64) -> Self {
        let w0 = 2.0 * std::f64::consts::PI * fc / fs;
        let (s, c) = w0.sin_cos();
        let alpha = s / (2.0 * q);
        let a0 = 1.0 + alpha;
        Biquad {
            b0: (1.0 - c) / 2.0 / a0,
            b1: (1.0 - c) / a0,
            b2: (1.0 - c) / 2.0 / a0,
            a1: -2.0 * c / a0,
            a2: (1.0 - alpha) / a0,
            z1: 0.0,
            z2: 0.0,
        }
    }
    #[inline]
    fn run(&mut self, x: f64) -> f64 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        y
    }
}

pub struct Resampler {
    passthrough: bool,
    lp: Vec<Biquad>,
    step: f64,
    phase: f64,
    prev: f32,
}

impl Resampler {
    pub fn new(in_rate: u32) -> Self {
        let fs = in_rate as f64;
        let passthrough = in_rate == 16_000;
        let lp = if in_rate > 16_000 {
            let fc = 7200.0f64.min(0.45 * fs);
            vec![Biquad::lowpass(fs, fc, 0.5412), Biquad::lowpass(fs, fc, 1.3066)]
        } else {
            vec![]
        };
        Resampler { passthrough, lp, step: fs / 16_000.0, phase: 0.0, prev: 0.0 }
    }

    /// Appends resampled samples to `out`.
    pub fn process(&mut self, x: &[f32], out: &mut Vec<f32>) {
        if self.passthrough {
            out.extend_from_slice(x);
            return;
        }
        for &s in x {
            let mut v = s as f64;
            for b in self.lp.iter_mut() {
                v = b.run(v);
            }
            let cur = v as f32;
            while self.phase < 1.0 {
                out.push(self.prev + (cur - self.prev) * self.phase as f32);
                self.phase += self.step;
            }
            self.phase -= 1.0;
            self.prev = cur;
        }
    }
}
