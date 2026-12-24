//! The small parts: random numbers, filters, envelopes, saturation, dynamics and loudness.

use std::f32::consts::{PI, TAU};

use crate::SR;

/// A deterministic generator (splitmix64), seeded by name so the same recipe always gives the
/// same sound.
#[derive(Clone)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: &str, salt: u64) -> Rng {
        let h = seed.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
        let mut r = Rng(h ^ salt.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        r.next();
        r
    }
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    /// 0 to 1.
    pub fn uni(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1u64 << 24) as f32
    }
    /// -1 to 1: white noise.
    pub fn bi(&mut self) -> f32 {
        self.uni() * 2.0 - 1.0
    }
    pub fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.uni()
    }
    /// Around 1, within ± `amount` as a ratio.
    pub fn about(&mut self, amount: f32) -> f32 {
        (1.0 + amount).powf(self.bi())
    }
    /// An exponentially distributed wait with this mean (a Poisson process's gaps).
    pub fn wait(&mut self, mean: f32) -> f32 {
        -(1.0 - self.uni()).max(1e-6).ln() * mean
    }
    /// A stream of its own, so adding a draw to one layer never changes another.
    pub fn fork(&mut self) -> Rng {
        Rng(self.next())
    }
}

pub fn db(x: f32) -> f32 {
    10f32.powf(x / 20.0)
}

pub fn to_db(x: f32) -> f32 {
    20.0 * x.max(1e-9).log10()
}

pub fn samples(seconds: f32) -> usize {
    (seconds.max(0.0) * SR) as usize
}

/// A stereo buffer. Mono sources are the same in both.
#[derive(Clone, Default)]
pub struct Buf {
    pub l: Vec<f32>,
    pub r: Vec<f32>,
}

impl Buf {
    pub fn silent(n: usize) -> Buf {
        Buf { l: vec![0.0; n], r: vec![0.0; n] }
    }
    pub fn mono(v: Vec<f32>) -> Buf {
        Buf { r: v.clone(), l: v }
    }
    pub fn len(&self) -> usize {
        self.l.len()
    }
    pub fn is_empty(&self) -> bool {
        self.l.is_empty()
    }
    pub fn grow(&mut self, n: usize) {
        if n > self.len() {
            self.l.resize(n, 0.0);
            self.r.resize(n, 0.0);
        }
    }
    pub fn each(&mut self, mut f: impl FnMut(&mut Vec<f32>)) {
        f(&mut self.l);
        f(&mut self.r);
    }
    pub fn scale(&mut self, g: f32) {
        self.each(|c| c.iter_mut().for_each(|v| *v *= g));
    }
    /// Mix `o` in from sample `at`, with a gain for each side.
    pub fn add(&mut self, o: &Buf, at: usize, gl: f32, gr: f32) {
        self.grow(at + o.len());
        for i in 0..o.len() {
            self.l[at + i] += o.l[i] * gl;
            self.r[at + i] += o.r[i] * gr;
        }
    }
    pub fn mid(&self) -> Vec<f32> {
        self.l.iter().zip(&self.r).map(|(a, b)| (a + b) * 0.5).collect()
    }
    pub fn peak(&self) -> f32 {
        self.l.iter().chain(&self.r).fold(0.0f32, |m, v| m.max(v.abs()))
    }
    /// The loudest 50 ms, as RMS: how big a layer is, whatever it's made of.
    pub fn body(&self) -> f32 {
        loudest(&self.mid(), 0.05)
    }
}

/// The highest RMS over any window of `seconds`.
pub fn loudest(v: &[f32], seconds: f32) -> f32 {
    let w = samples(seconds).max(1);
    let hop = (w / 5).max(1);
    let mut best = 0.0f32;
    let mut i = 0;
    while i < v.len() {
        let e: f32 = v[i..(i + w).min(v.len())].iter().map(|x| x * x).sum();
        best = best.max(e / w as f32);
        i += hop;
    }
    best.sqrt()
}

/// Equal-power pan gains, -1 (left) to 1.
pub fn pan(p: f32) -> (f32, f32) {
    let a = (p.clamp(-1.0, 1.0) + 1.0) * PI / 4.0;
    (a.cos() * std::f32::consts::SQRT_2, a.sin() * std::f32::consts::SQRT_2)
}

/// Points of (seconds, value), joined by ratio (as pitch and brightness move); held at the ends.
pub fn curve(points: &[(f32, f32)], t: f32) -> f32 {
    let Some(first) = points.first() else { return 1.0 };
    if t <= first.0 {
        return first.1;
    }
    for w in points.windows(2) {
        let ((t0, a), (t1, b)) = (w[0], w[1]);
        if t < t1 {
            let u = (t - t0) / (t1 - t0).max(1e-6);
            return if a > 0.0 && b > 0.0 { a * (b / a).powf(u) } else { a + (b - a) * u };
        }
    }
    points[points.len() - 1].1
}

/// Attack, hold, then an exponential fall of 60 dB in `t60`, as real things die away.
pub fn env(t: f32, (a, h, t60): (f32, f32, f32)) -> f32 {
    if t < 0.0 {
        0.0
    } else if t < a {
        let s = (t / a * PI / 2.0).sin();
        s * s
    } else if t < a + h {
        1.0
    } else {
        (-6.908 * (t - a - h) / t60.max(1e-3)).exp()
    }
}

/// A state variable filter (topology preserving), safe to sweep. Second order.
#[derive(Clone, Copy, Default)]
pub struct Svf {
    s1: f32,
    s2: f32,
    g: f32,
    k: f32,
}

/// The three outputs of an [`Svf`]; `band` is scaled to unity gain at the center.
pub struct Bands {
    pub low: f32,
    pub band: f32,
    pub high: f32,
}

impl Svf {
    pub fn at(hz: f32, q: f32) -> Svf {
        let mut f = Svf::default();
        f.tune(hz, q);
        f
    }
    pub fn tune(&mut self, hz: f32, q: f32) {
        self.g = (PI * hz.clamp(8.0, SR * 0.47) / SR).tan();
        self.k = 1.0 / q.max(0.1);
    }
    pub fn run(&mut self, x: f32) -> Bands {
        let a = 1.0 / (1.0 + self.g * (self.g + self.k));
        let high = (x - (self.g + self.k) * self.s1 - self.s2) * a;
        let band = self.g * high + self.s1;
        self.s1 = self.g * high + band;
        let low = self.g * band + self.s2;
        self.s2 = self.g * band + low;
        Bands { low, band: band * self.k, high }
    }
}

/// A one-pole low-pass.
#[derive(Clone, Copy, Default)]
pub struct Pole {
    y: f32,
    k: f32,
}

impl Pole {
    pub fn at(hz: f32) -> Pole {
        Pole { y: 0.0, k: 1.0 - (-TAU * hz / SR).exp() }
    }
    pub fn run(&mut self, x: f32) -> f32 {
        self.y += self.k * (x - self.y);
        self.y
    }
}

/// Smooth random movement at about `hz`, 0 to 1 (gusts, flicker, a hand that isn't a machine).
pub struct Drift {
    from: f32,
    to: f32,
    u: f32,
    step: f32,
    rng: Rng,
}

impl Drift {
    pub fn new(hz: f32, mut rng: Rng) -> Drift {
        Drift { from: rng.uni(), to: rng.uni(), u: rng.uni(), step: hz / SR, rng }
    }
    pub fn run(&mut self) -> f32 {
        self.u += self.step;
        if self.u >= 1.0 {
            self.u -= 1.0;
            self.from = self.to;
            self.to = self.rng.uni();
        }
        let s = self.u * self.u * (3.0 - 2.0 * self.u);
        self.from + (self.to - self.from) * s
    }
}

/// Pink noise (Kellet's filter).
#[derive(Default)]
pub struct Pink([f32; 3]);

impl Pink {
    pub fn run(&mut self, w: f32) -> f32 {
        self.0[0] = 0.99765 * self.0[0] + w * 0.099_046;
        self.0[1] = 0.963 * self.0[1] + w * 0.296_516_4;
        self.0[2] = 0.57 * self.0[2] + w * 1.052_691_3;
        (self.0[0] + self.0[1] + self.0[2] + w * 0.1848) * 0.25
    }
}

/// A fixed biquad, for the tone controls and the loudness weighting.
#[derive(Clone, Copy)]
pub struct Biquad {
    b: [f32; 3],
    a: [f32; 2],
    z: [f32; 2],
}

impl Biquad {
    fn make(b: [f32; 3], a: [f32; 3]) -> Biquad {
        Biquad { b: b.map(|v| v / a[0]), a: [a[1] / a[0], a[2] / a[0]], z: [0.0; 2] }
    }
    /// A bell of `gain` dB.
    pub fn bell(hz: f32, gain: f32, q: f32) -> Biquad {
        let a = db(gain / 2.0);
        let w = TAU * hz.min(SR * 0.45) / SR;
        let al = w.sin() / (2.0 * q);
        let c = -2.0 * w.cos();
        Biquad::make([1.0 + al * a, c, 1.0 - al * a], [1.0 + al / a, c, 1.0 - al / a])
    }
    /// A shelf of `gain` dB below (`low`) or above `hz`.
    pub fn shelf(hz: f32, gain: f32, low: bool) -> Biquad {
        let a = db(gain / 2.0);
        let w = TAU * hz.min(SR * 0.45) / SR;
        let c = if low { w.cos() } else { -w.cos() };
        let s = w.sin() / 2.0 * std::f32::consts::SQRT_2 * 2.0 * a.sqrt();
        let f = if low { 1.0 } else { -1.0 };
        let (p, m) = (a + 1.0, a - 1.0);
        Biquad::make(
            [a * (p - m * c + s), f * 2.0 * a * (m - p * c), a * (p - m * c - s)],
            [p + m * c + s, -f * 2.0 * (m + p * c), p + m * c - s],
        )
    }
    pub fn high_pass(hz: f32, q: f32) -> Biquad {
        let w = TAU * hz / SR;
        let (al, c) = (w.sin() / (2.0 * q), w.cos());
        Biquad::make([(1.0 + c) / 2.0, -1.0 - c, (1.0 + c) / 2.0], [1.0 + al, -2.0 * c, 1.0 - al])
    }
    pub fn run(&mut self, x: f32) -> f32 {
        let y = self.b[0] * x + self.z[0];
        self.z[0] = self.b[1] * x - self.a[0] * y + self.z[1];
        self.z[1] = self.b[2] * x - self.a[1] * y;
        y
    }
    pub fn over(mut self, v: &mut [f32]) {
        v.iter_mut().for_each(|x| *x = self.run(*x));
    }
}

/// Soft saturation, four times oversampled so the new harmonics don't fold back as whistles.
/// `drive` in dB; the level of quiet passages is kept.
pub fn saturate(v: &mut [f32], drive: f32) {
    if drive <= 0.0 {
        return;
    }
    let g = db(drive);
    let mut up = [Svf::at(SR * 0.11, 0.54), Svf::at(SR * 0.11, 1.31)];
    let mut down = up;
    let mut last = 0.0;
    for x in v.iter_mut() {
        let mut y = 0.0;
        for k in 1..=4 {
            // Linear steps, then smoothed at the higher rate (0.11 × 4 = 0.44 of the base rate).
            let mut s = last + (*x - last) * k as f32 / 4.0;
            for f in &mut up {
                s = f.run(s).low;
            }
            // A little asymmetry: even harmonics, warmer than tanh alone.
            let d = s * g;
            s = ((d + 0.12 * d * d / (1.0 + d.abs())).tanh()) / g;
            for f in &mut down {
                s = f.run(s).low;
            }
            y = s;
        }
        last = *x;
        *x = y;
    }
}

/// Gentle compression in three bands: evens out a sound so its body and air both carry at low
/// volume. `amount` 0 to 1.
pub fn glue(b: &mut Buf, amount: f32) {
    if amount <= 0.0 || b.is_empty() {
        return;
    }
    let split = |v: &[f32]| -> [Vec<f32>; 3] {
        let (mut a, mut c) = (Pole::at(180.0), Pole::at(2600.0));
        let mut out = [Vec::with_capacity(v.len()), Vec::with_capacity(v.len()), Vec::with_capacity(v.len())];
        for &x in v {
            let low = a.run(x);
            let high = (x - low) - c.run(x - low);
            out[0].push(low);
            out[1].push(x - low - high);
            out[2].push(high);
        }
        out
    };
    let (mut l, mut r) = (split(&b.l), split(&b.r));
    let whole = b.body().max(1e-6);
    for band in 0..3 {
        let thr = whole * [0.55, 0.45, 0.22][band];
        let (att, rel) = (1.0 - (-1.0 / (0.004 * SR)).exp(), 1.0 - (-1.0 / (0.09 * SR)).exp());
        let mut e = 0.0f32;
        for i in 0..l[band].len() {
            let p = (l[band][i].powi(2) + r[band][i].powi(2)) * 0.5;
            e += (p - e) * if p > e { att } else { rel };
            let level = e.sqrt();
            // 3:1 above the threshold, and as much brought up just under it.
            let g = if level > thr { (level / thr).powf(-0.66 * amount) } else { 1.0 + 0.5 * amount * (level / thr) };
            l[band][i] *= g;
            r[band][i] *= g;
        }
    }
    for i in 0..b.len() {
        b.l[i] = l[0][i] + l[1][i] + l[2][i];
        b.r[i] = r[0][i] + r[1][i] + r[2][i];
    }
}

/// A look-ahead limiter: nothing passes `ceiling`, and gain moves over a few milliseconds.
pub fn limit(b: &mut Buf, ceiling: f32) {
    let n = b.len();
    let look = samples(0.0025).max(1);
    let need: Vec<f32> = (0..n)
        .map(|i| {
            let p = b.l[i].abs().max(b.r[i].abs());
            if p > ceiling { ceiling / p } else { 1.0 }
        })
        .collect();
    // The lowest gain needed within the look-ahead, released over 60 ms, then smoothed.
    let mut held = vec![1.0f32; n];
    let mut q: std::collections::VecDeque<usize> = std::collections::VecDeque::new();
    for i in (0..n).rev() {
        while q.back().is_some_and(|&j| need[j] >= need[i]) {
            q.pop_back();
        }
        q.push_back(i);
        while q.front().is_some_and(|&j| j > i + look) {
            q.pop_front();
        }
        held[i] = need[*q.front().expect("just pushed")];
    }
    let rel = 1.0 - (-1.0 / (0.06 * SR)).exp();
    let mut g = 1.0f32;
    let mut sum = look as f32;
    let mut ring = vec![1.0f32; look];
    for i in 0..n {
        g = if held[i] < g { held[i] } else { g + (held[i] - g) * rel };
        sum += g - ring[i % look];
        ring[i % look] = g;
        let s = (sum / look as f32).min(need[i]);
        b.l[i] *= s;
        b.r[i] *= s;
    }
}

/// Loudness of the loudest 300 ms, in LUFS (the K-weighting of BS.1770). Short sounds read
/// quieter, as ears hear them: they sum over about that long.
pub fn loudness(b: &Buf) -> f32 {
    let weigh = |v: &[f32]| -> Vec<f32> {
        let mut o = v.to_vec();
        Biquad::shelf(1500.0, 4.0, false).over(&mut o);
        Biquad::high_pass(38.0, 0.5).over(&mut o);
        o
    };
    let (l, r) = (weigh(&b.l), weigh(&b.r));
    let w = samples(0.3);
    let hop = samples(0.02);
    let mut best = 0.0f32;
    let mut i = 0;
    while i < l.len() {
        let e = (i + w).min(l.len());
        let s: f32 = l[i..e].iter().chain(&r[i..e]).map(|x| x * x).sum();
        best = best.max(s / w as f32);
        i += hop;
    }
    // Both sides the same (mono) counts as one channel in the middle, not two.
    -0.691 + 10.0 * (best * 0.5).max(1e-12).log10()
}
