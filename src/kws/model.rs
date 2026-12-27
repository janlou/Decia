//! Minimal int8-weight CNN runtime (conv / depthwise conv / global-avg-pool / linear).
//!
//! Blob layout (little endian), produced by `training/export.py`:
//!   "DKW1" | f32 threshold | u16 n_layers |
//!   per layer: u8 kind (0 conv, 1 gap, 2 linear)
//!     conv  : u16 cin cout kh kw sh sw ph pw groups | u8 relu
//!     linear: u16 in out | u8 relu
//!     then (conv/linear) f32 scale[cout] | f32 bias[cout] | i8 weights[cout * cin/groups * kh * kw]
//!   weight real value = i8 * scale[cout]   (BatchNorm already folded in)

struct Layer {
    kind: u8,
    cin: usize,
    cout: usize,
    kh: usize,
    kw: usize,
    sh: usize,
    sw: usize,
    ph: usize,
    pw: usize,
    groups: usize,
    relu: bool,
    scale: Vec<f32>,
    bias: Vec<f32>,
    w: Vec<i8>,
}

pub struct Model {
    layers: Vec<Layer>,
    pub threshold: f32,
    a: Vec<f32>,
    b: Vec<f32>,
}

struct Rd<'a> {
    d: &'a [u8],
    p: usize,
}
impl<'a> Rd<'a> {
    fn u8(&mut self) -> Result<u8, &'static str> {
        let v = *self.d.get(self.p).ok_or("model truncated")?;
        self.p += 1;
        Ok(v)
    }
    fn u16(&mut self) -> Result<usize, &'static str> {
        Ok(self.u8()? as usize | (self.u8()? as usize) << 8)
    }
    fn f32(&mut self) -> Result<f32, &'static str> {
        let s = self.d.get(self.p..self.p + 4).ok_or("model truncated")?;
        self.p += 4;
        Ok(f32::from_le_bytes([s[0], s[1], s[2], s[3]]))
    }
    fn f32s(&mut self, n: usize) -> Result<Vec<f32>, &'static str> {
        (0..n).map(|_| self.f32()).collect()
    }
    fn i8s(&mut self, n: usize) -> Result<Vec<i8>, &'static str> {
        let s = self.d.get(self.p..self.p + n).ok_or("model truncated")?;
        self.p += n;
        Ok(s.iter().map(|&b| b as i8).collect())
    }
}

impl Model {
    pub fn load(blob: &[u8]) -> Result<Self, &'static str> {
        if blob.len() < 10 || &blob[0..4] != b"DKW1" {
            return Err("bad model magic");
        }
        let mut r = Rd { d: blob, p: 4 };
        let threshold = r.f32()?;
        let n = r.u16()?;
        let mut layers = Vec::with_capacity(n);
        for _ in 0..n {
            let kind = r.u8()?;
            let mut l = Layer {
                kind, cin: 0, cout: 0, kh: 1, kw: 1, sh: 1, sw: 1, ph: 0, pw: 0, groups: 1, relu: false,
                scale: vec![], bias: vec![], w: vec![],
            };
            match kind {
                0 => {
                    l.cin = r.u16()?; l.cout = r.u16()?; l.kh = r.u16()?; l.kw = r.u16()?;
                    l.sh = r.u16()?; l.sw = r.u16()?; l.ph = r.u16()?; l.pw = r.u16()?; l.groups = r.u16()?;
                    l.relu = r.u8()? != 0;
                }
                1 => {}
                2 => {
                    l.cin = r.u16()?; l.cout = r.u16()?;
                    l.relu = r.u8()? != 0;
                }
                _ => return Err("unknown layer"),
            }
            if kind != 1 {
                l.scale = r.f32s(l.cout)?;
                l.bias = r.f32s(l.cout)?;
                l.w = r.i8s(l.cout * (l.cin / l.groups) * l.kh * l.kw)?;
            }
            layers.push(l);
        }
        Ok(Model { layers, threshold, a: Vec::new(), b: Vec::new() })
    }

    pub fn n_params(&self) -> usize {
        self.layers.iter().map(|l| l.w.len()).sum()
    }

    /// `input`: [T=98][F=40] row-major (already mean-normalised). Returns the raw logit.
    pub fn forward(&mut self, input: &[f32], h0: usize, w0: usize) -> f32 {
        let (mut cur, mut nxt) = (std::mem::take(&mut self.a), std::mem::take(&mut self.b));
        cur.clear();
        cur.extend_from_slice(input);
        let (mut c, mut h, mut w) = (1usize, h0, w0);
        for l in &self.layers {
            match l.kind {
                0 => {
                    let oh = (h + 2 * l.ph - l.kh) / l.sh + 1;
                    let ow = (w + 2 * l.pw - l.kw) / l.sw + 1;
                    nxt.clear();
                    nxt.resize(l.cout * oh * ow, 0.0);
                    conv(l, &cur, h, w, oh, ow, &mut nxt);
                    c = l.cout; h = oh; w = ow;
                }
                1 => {
                    nxt.clear();
                    let n = (h * w) as f32;
                    for ch in 0..c {
                        nxt.push(cur[ch * h * w..(ch + 1) * h * w].iter().sum::<f32>() / n);
                    }
                    h = 1; w = 1;
                }
                _ => {
                    nxt.clear();
                    for o in 0..l.cout {
                        let row = &l.w[o * l.cin..(o + 1) * l.cin];
                        let s: f32 = row.iter().zip(cur.iter()).map(|(&a, &b)| a as f32 * b).sum();
                        let v = s * l.scale[o] + l.bias[o];
                        nxt.push(if l.relu { v.max(0.0) } else { v });
                    }
                    c = l.cout;
                }
            }
            std::mem::swap(&mut cur, &mut nxt);
        }
        let out = cur[0];
        self.a = cur;
        self.b = nxt;
        out
    }
}

fn conv(l: &Layer, x: &[f32], h: usize, w: usize, oh: usize, ow: usize, out: &mut [f32]) {
    let cin_g = l.cin / l.groups;
    let cout_g = l.cout / l.groups;
    for co in 0..l.cout {
        let g = co / cout_g;
        let acc = &mut out[co * oh * ow..(co + 1) * oh * ow];
        for ci in 0..cin_g {
            let xc = &x[(g * cin_g + ci) * h * w..(g * cin_g + ci + 1) * h * w];
            for ky in 0..l.kh {
                for kx in 0..l.kw {
                    let wt = l.w[((co * cin_g + ci) * l.kh + ky) * l.kw + kx] as f32;
                    if wt == 0.0 {
                        continue;
                    }
                    // valid output-x range for this kernel column
                    let ox_lo = if l.pw > kx { (l.pw - kx + l.sw - 1) / l.sw } else { 0 };
                    let ox_hi = if w + l.pw > kx { ((w + l.pw - kx - 1) / l.sw + 1).min(ow) } else { 0 };
                    for oy in 0..oh {
                        let iy = oy * l.sh + ky;
                        if iy < l.ph || iy - l.ph >= h {
                            continue;
                        }
                        let xr = &xc[(iy - l.ph) * w..(iy - l.ph + 1) * w];
                        let ar = &mut acc[oy * ow..(oy + 1) * ow];
                        if l.sw == 1 && ox_hi > ox_lo {
                            let off = ox_lo + kx - l.pw;
                            let n = ox_hi - ox_lo;
                            for (a, &v) in ar[ox_lo..ox_hi].iter_mut().zip(&xr[off..off + n]) {
                                *a += wt * v;
                            }
                        } else {
                            for ox in ox_lo..ox_hi {
                                ar[ox] += wt * xr[ox * l.sw + kx - l.pw];
                            }
                        }
                    }
                }
            }
        }
        let (s, b) = (l.scale[co], l.bias[co]);
        for v in acc.iter_mut() {
            let y = *v * s + b;
            *v = if l.relu { y.max(0.0) } else { y };
        }
    }
}
