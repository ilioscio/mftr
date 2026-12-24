//! What a sound is like, in numbers and pictures. The people writing these recipes with a
//! machine's help can't all listen, so the claims are checked: does a hit start at once, is the
//! weight where a heavy thing has it, and does anything whistle.

use std::f32::consts::{PI, TAU};

use crate::SR;
use crate::dsp::{Buf, loudest, loudness, samples, to_db};

const N: usize = 2048;
const HOP: usize = 512;

/// In-place radix-2 FFT.
fn fft(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let (wr, wi) = ((TAU / len as f32).cos(), -(TAU / len as f32).sin());
        for i in (0..n).step_by(len) {
            let (mut cr, mut ci) = (1.0f32, 0.0f32);
            for k in i..i + len / 2 {
                let (a, b) = (re[k + len / 2], im[k + len / 2]);
                let (tr, ti) = (a * cr - b * ci, a * ci + b * cr);
                (re[k + len / 2], im[k + len / 2]) = (re[k] - tr, im[k] - ti);
                re[k] += tr;
                im[k] += ti;
                (cr, ci) = (cr * wr - ci * wi, cr * wi + ci * wr);
            }
        }
        len <<= 1;
    }
}

/// Power spectra, one frame every 11.6 ms.
pub fn spectra(v: &[f32]) -> Vec<Vec<f32>> {
    let mut out = Vec::new();
    let mut at = 0;
    while at == 0 || at + N / 4 < v.len() {
        let (mut re, mut im) = (vec![0.0f32; N], vec![0.0f32; N]);
        for (i, r) in re.iter_mut().enumerate() {
            // Frames are centered on `at`.
            if let Some(x) = (at + i).checked_sub(N / 2).and_then(|j| v.get(j)) {
                *r = x * (0.5 - 0.5 * (TAU * i as f32 / N as f32).cos());
            }
        }
        fft(&mut re, &mut im);
        out.push((0..N / 2).map(|k| re[k] * re[k] + im[k] * im[k]).collect());
        at += HOP;
    }
    out
}

fn hz(bin: usize) -> f32 {
    bin as f32 * SR / N as f32
}

/// A narrow partial that holds: what the ear calls a whistle or a beep.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Whistle {
    pub hz: f32,
    pub seconds: f32,
    /// Its level against the sound's loudest frame, dB.
    pub level: f32,
}

#[derive(Clone, Debug, Default)]
pub struct Report {
    pub seconds: f32,
    pub loudness: f32,
    /// Peak over the loudest 50 ms, dB: over 12 is a snap, under 6 a drone.
    pub crest: f32,
    /// Seconds from 10 % to 90 % of its highest level.
    pub attack: f32,
    /// Where its energy sits, Hz.
    pub centroid: f32,
    /// 0 a pure tone, 1 white noise.
    pub flatness: f32,
    /// Share of the energy over 250 Hz in narrow peaks: 0 noise, 1 beeps.
    pub tonal: f32,
    /// Energy below 120 Hz, to 500, to 2k, to 6k, above; percent.
    pub bands: [f32; 5],
    /// The worst sustained partial above 1.5 kHz.
    pub whistle: Option<Whistle>,
}

/// Peaks at least this far over their surroundings are partials.
const STANDS_OUT: f32 = 25.0; // 14 dB as power

pub fn report(b: &Buf) -> Report {
    let v = b.mid();
    let peak = b.peak().max(1e-9);
    let floor = peak * 0.0032;
    let last = v.iter().rposition(|x| x.abs() > floor).map_or(0, |i| i + 1);
    let mut r = Report {
        seconds: last as f32 / SR,
        loudness: loudness(b),
        crest: to_db(peak / loudest(&v, 0.05).max(1e-9)),
        ..Report::default()
    };
    // The attack, on a 3 ms envelope.
    let w = samples(0.003);
    let e: Vec<f32> =
        v.chunks((w / 3).max(1)).map(|c| (c.iter().map(|x| x * x).sum::<f32>() / c.len() as f32).sqrt()).collect();
    let top = e.iter().fold(0.0f32, |m, x| m.max(*x));
    let hi = e.iter().position(|x| *x >= top * 0.9).unwrap_or(0);
    let lo = e[..=hi].iter().rposition(|x| *x < top * 0.1).map_or(0, |i| i + 1);
    r.attack = (hi.saturating_sub(lo)) as f32 * (w / 3) as f32 / SR;

    let frames = spectra(&v);
    let energy: Vec<f32> = frames.iter().map(|f| f.iter().sum()).collect();
    let loud = energy.iter().fold(0.0f32, |m, x| m.max(*x)).max(1e-20);
    let mut sum = vec![0.0f32; N / 2];
    let (mut flat, mut frames_in) = (0.0, 0.0);
    let (mut narrow, mut over) = (0.0f32, 1e-20f32);
    // Whistles are followed from frame to frame: (Hz, first frame, last frame, best level).
    let mut tracks: Vec<(f32, usize, usize, f32)> = Vec::new();
    for (fi, f) in frames.iter().enumerate() {
        if energy[fi] < loud * 1e-5 {
            continue;
        }
        for (s, x) in sum.iter_mut().zip(f) {
            *s += x;
        }
        let range = 5..465; // 100 Hz to 10 kHz
        let log: f32 = f[range.clone()].iter().map(|x| (x + 1e-20).ln()).sum::<f32>() / range.len() as f32;
        let mean: f32 = f[range.clone()].iter().sum::<f32>() / range.len() as f32;
        flat += log.exp() / (mean + 1e-20) * energy[fi];
        frames_in += energy[fi];
        for k in 12..690 {
            over += f[k];
            if f[k] < f[k - 1] || f[k] < f[k + 1] {
                continue;
            }
            // Against the median a third of an octave around it, its own lobe left out.
            let reach = (k / 8).max(7);
            let mut near: Vec<f32> =
                (k.saturating_sub(reach)..(k + reach).min(N / 2)).filter(|j| j.abs_diff(k) > 3).map(|j| f[j]).collect();
            near.sort_by(f32::total_cmp);
            let median = near[near.len() / 2].max(1e-20);
            let peak: f32 = f[k - 2..=k + 2].iter().sum();
            if f[k] < median * STANDS_OUT {
                continue;
            }
            narrow += peak;
            if hz(k) < 1500.0 || peak < loud * 1e-3 {
                continue;
            }
            let level = 10.0 * (peak / loud).log10();
            match tracks.iter_mut().find(|t| fi - t.2 <= 2 && fi != t.2 && (hz(k) / t.0 - 1.0).abs() < 0.04) {
                Some(t) => {
                    (t.0, t.2) = (hz(k), fi);
                    t.3 = t.3.max(level);
                }
                None => tracks.push((hz(k), fi, fi, level)),
            }
        }
    }
    let total: f32 = sum.iter().sum::<f32>().max(1e-20);
    r.centroid = sum.iter().enumerate().map(|(k, x)| hz(k) * x).sum::<f32>() / total;
    r.flatness = flat / f32::max(frames_in, 1e-20);
    r.tonal = (narrow / over).min(1.0);
    for (k, x) in sum.iter().enumerate() {
        let b = [120.0, 500.0, 2000.0, 6000.0].iter().position(|&e| hz(k) < e).unwrap_or(4);
        r.bands[b] += x / total * 100.0;
    }
    r.whistle = tracks
        .iter()
        .map(|t| Whistle { hz: t.0, seconds: (t.2 - t.1) as f32 * HOP as f32 / SR, level: t.3 })
        .filter(|w| w.seconds >= 0.06)
        .max_by(|a, b| annoyance(a).total_cmp(&annoyance(b)));
    r
}

/// Longer and louder is worse.
fn annoyance(w: &Whistle) -> f32 {
    w.seconds * 10f32.powf(w.level / 20.0)
}

impl Report {
    /// Would the owner call it a whistle? A partial above 1.5 kHz held an eighth of a second at
    /// a level that sticks out.
    pub fn whistles(&self) -> bool {
        self.whistle.is_some_and(|w| w.seconds > 0.12 && w.level > -16.0 && annoyance(&w) > 0.03)
    }

    /// Would the owner call it a beep? Nearly all of it a few narrow partials, and those where
    /// speech is rather than down in a hum.
    pub fn beeps(&self) -> bool {
        self.tonal > 0.7 && self.flatness < 0.04 && self.bands[2] + self.bands[3] + self.bands[4] > 35.0
    }

    pub fn line(&self) -> String {
        let w = self.whistle.map_or("-".into(), |w| {
            format!(
                "{:.0} Hz {:.0} ms {:.0} dB{}",
                w.hz,
                w.seconds * 1000.0,
                w.level,
                if self.whistles() { " !" } else { "" }
            )
        });
        format!(
            "{:5.2}s {:6.1} LUFS  crest {:4.1}  attack {:4.0} ms  centroid {:5.0}  flat {:.2}  tonal {:.2}  bands {:3.0} {:3.0} {:3.0} {:3.0} {:3.0}  whistle {w}{}",
            self.seconds,
            self.loudness,
            self.crest,
            self.attack * 1000.0,
            self.centroid,
            self.flatness,
            self.tonal,
            self.bands[0],
            self.bands[1],
            self.bands[2],
            self.bands[3],
            self.bands[4],
            if self.beeps() { "  BEEP" } else { "" },
        )
    }
}

/// Energy in 24 bands about as wide as the ear's, over a sound's loudest 200 ms.
fn ear(v: &[f32]) -> [f32; 24] {
    let f = spectra(v);
    let e: Vec<f32> = f.iter().map(|f| f.iter().sum()).collect();
    let w = 17.min(f.len());
    let at = (0..=f.len() - w)
        .max_by(|&a, &b| e[a..a + w].iter().sum::<f32>().total_cmp(&e[b..b + w].iter().sum::<f32>()))
        .unwrap_or(0);
    let mut out = [0.0; 24];
    for f in &f[at..at + w] {
        for (k, x) in f.iter().enumerate().skip(1) {
            let z = 13.0 * (0.000_76 * hz(k)).atan() + 3.5 * (hz(k) / 7500.0).powi(2).atan();
            out[(z as usize).min(23)] += x / w as f32;
        }
    }
    out
}

/// How much of `a` is covered by `b` when they play together, 0 to 1, at these gains (dB): the
/// share of `a`'s ear bands (weighted by level) where `b` is over 6 dB louder, spread upward as
/// masking is.
pub fn masked(a: &Buf, gain_a: f32, b: &Buf, gain_b: f32) -> f32 {
    let (ea, eb) = (ear(&a.mid()), ear(&b.mid()));
    let g = 10f32.powf((gain_b - gain_a) / 10.0);
    let mut cover = [0.0f32; 24];
    for z in 0..24 {
        for (y, e) in eb.iter().enumerate().take(z + 1) {
            cover[z] = cover[z].max(e * g * 10f32.powf(-1.2 * (z - y) as f32));
        }
        if z + 1 < 24 {
            cover[z] = cover[z].max(eb[z + 1] * g * 10f32.powf(-2.5));
        }
    }
    let weight = |x: f32| x.max(1e-12).powf(0.3);
    let all: f32 = ea.iter().map(|x| weight(*x)).sum();
    ea.iter().zip(cover).filter(|(a, c)| *c > **a * 4.0).map(|(a, _)| weight(*a)).sum::<f32>() / all
}

/// A sine of `hz` for tests and calibration.
pub fn sine(hz: f32, seconds: f32) -> Buf {
    Buf::mono((0..samples(seconds)).map(|i| (2.0 * PI * hz * i as f32 / SR).sin()).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsp::Rng;

    #[test]
    fn a_whistle_is_caught_and_noise_is_not() {
        let r = report(&sine(3000.0, 0.4));
        assert!(r.whistles(), "{r:?}");
        assert!((r.whistle.unwrap().hz - 3000.0).abs() < 30.0);
        assert!(r.tonal > 0.9 && r.flatness < 0.05, "{r:?}");
        let mut rng = Rng::new("noise", 0);
        let n = report(&Buf::mono((0..samples(0.4)).map(|_| rng.bi()).collect()));
        assert!(!n.whistles() && n.flatness > 0.4 && n.tonal < 0.1, "{n:?}");
        // A low hum may hold.
        assert!(!report(&sine(300.0, 0.4)).whistles());
    }

    #[test]
    fn loudness_reads_a_full_scale_1k_sine_right() {
        // BS.1770: a 0 dBFS 1 kHz sine in one channel is -3.01 LUFS.
        let l = loudness(&sine(997.0, 1.0));
        assert!((l + 3.0).abs() < 0.4, "{l}");
    }

    #[test]
    fn a_loud_neighbor_masks_and_a_distant_one_does_not() {
        let (a, b) = (sine(500.0, 0.3), sine(520.0, 0.3));
        assert!(masked(&a, 0.0, &b, 20.0) > 0.5);
        assert!(masked(&a, 0.0, &sine(6000.0, 0.3), 0.0) < 0.2);
    }
}
