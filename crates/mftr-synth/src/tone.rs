//! Pitched sources: plucked strings, ensembles, breath and throats. Magic here is made of breath,
//! hum and struck glass in chords rather than a lone sliding oscillator, which reads as a beep.

use std::f32::consts::{PI, TAU};

use nanoserde::DeRon;

use crate::SR;
use crate::dsp::{Buf, Drift, Rng, Svf, curve, pan, samples};

/// A plucked or released string (Karplus-Strong): a delay line as long as the string, losing a
/// little brightness on every trip.
#[derive(Clone, Debug, DeRon)]
pub struct Pluck {
    pub notes: Vec<f32>,
    #[nserde(default = "0.6")]
    pub t60: f32,
    /// How bright the pluck, 0 (thumb) to 1 (plectrum).
    #[nserde(default = "0.5")]
    pub bright: f32,
    /// How fast it dulls, 0 (steel) to 1 (gut, slack rope).
    #[nserde(default = "0.4")]
    pub dull: f32,
    /// Seconds between the notes (a strum).
    #[nserde(default)]
    pub strum: f32,
    /// How far the pitch starts above and settles, semitones: a hard-drawn string.
    #[nserde(default)]
    pub snap: f32,
}

pub fn pluck(s: &Pluck, rng: &mut Rng) -> Result<Vec<f32>, String> {
    if s.notes.is_empty() || s.notes.iter().any(|&n| !(20.0..=4000.0).contains(&n)) {
        return Err("a pluck needs notes of 20–4000 Hz".into());
    }
    let mut out = Vec::new();
    for (k, &note) in s.notes.iter().enumerate() {
        let hz = note * rng.about(0.003);
        let at = samples(s.strum * k as f32);
        let n = samples(s.t60 * 1.2 + 0.05);
        let size = (SR / hz) as usize + 4;
        let mut line = vec![0.0f32; size * 2];
        // The pluck: noise, darker for a soft finger, minus itself at the plucking point.
        let mut f = Svf::at(700.0 + 9000.0 * s.bright * s.bright, 0.6);
        let burst: Vec<f32> = (0..size).map(|_| f.run(rng.bi()).low).collect();
        let point = ((size as f32) * rng.range(0.12, 0.22)) as usize;
        let mean = burst.iter().sum::<f32>() / size as f32;
        let (mut w, mut lp) = (0usize, 0.0f32);
        let k_lp = 1.0 - 0.72 * s.dull;
        if out.len() < at + n {
            out.resize(at + n, 0.0);
        }
        let len = line.len();
        for i in 0..n {
            let t = i as f32 / SR;
            let bend = 2f32.powf(s.snap / 12.0 * (-t / 0.018).exp());
            // The low-pass delays by about (1-k)/k samples: taken off the line.
            let d = (SR / (hz * bend) - (1.0 - k_lp) / k_lp).clamp(2.0, (len - 3) as f32);
            let (di, df) = (d as usize, d.fract());
            let a = line[(w + len - di) % len];
            let b = line[(w + len - di - 1) % len];
            let back = a + (b - a) * df;
            lp += k_lp * (back - lp);
            let g = 10f32.powf(-3.0 * d / (s.t60 * SR));
            let mut x = lp * g;
            if i < size {
                x += burst[i] - mean;
                if i >= point {
                    x -= (burst[i - point] - mean) * 0.9;
                }
            }
            line[w] = x;
            w = (w + 1) % len;
            out[at + i] += x;
        }
    }
    Ok(out)
}

/// A sustained pitched source.
#[derive(Clone, Debug, DeRon)]
pub struct Tone {
    /// `hum`, `breath`, `choir`, `strings`, `brass`, `glass`, `beam` or `fm`.
    pub of: String,
    pub notes: Vec<f32>,
    /// Spread of the voices, cents.
    #[nserde(default = "9.0")]
    pub detune: f32,
    /// (seconds, semitones) the pitch moves by.
    #[nserde(default)]
    pub glide: Vec<(f32, f32)>,
    /// (semitones, Hz).
    #[nserde(default)]
    pub vibrato: Option<(f32, f32)>,
    /// `fm`: the modulator's ratio and (start, end) index.
    #[nserde(default)]
    pub fm: Option<(f32, f32, f32)>,
    /// `choir`: the vowel, `ah`, `oh`, `oo`, `eh`, `ee` or `mm`.
    #[nserde(default)]
    pub vowel: Option<String>,
}

/// A saw without the aliasing (PolyBLEP).
fn saw(p: f32, dt: f32) -> f32 {
    let blep = if p < dt {
        let t = p / dt;
        2.0 * t - t * t - 1.0
    } else if p > 1.0 - dt {
        let t = (p - 1.0) / dt;
        t * t + 2.0 * t + 1.0
    } else {
        0.0
    };
    2.0 * p - 1.0 - blep
}

/// First four formants (Hz, relative level) of an adult throat.
fn vowel(name: &str) -> Result<[(f32, f32); 4], String> {
    Ok(match name {
        "ah" => [(730.0, 1.0), (1090.0, 0.55), (2440.0, 0.12), (3300.0, 0.06)],
        "oh" => [(500.0, 1.0), (840.0, 0.4), (2410.0, 0.05), (3200.0, 0.03)],
        "oo" => [(310.0, 1.0), (800.0, 0.16), (2240.0, 0.025), (3200.0, 0.012)],
        "uh" => [(600.0, 1.0), (1190.0, 0.35), (2390.0, 0.08), (3300.0, 0.04)],
        "eh" => [(530.0, 1.0), (1840.0, 0.3), (2480.0, 0.14), (3400.0, 0.06)],
        "ee" => [(280.0, 1.0), (2250.0, 0.16), (2900.0, 0.12), (3500.0, 0.06)],
        "mm" => [(250.0, 1.0), (1100.0, 0.06), (2100.0, 0.02), (3100.0, 0.008)],
        _ => return Err(format!("vowel `{name}` (ah, oh, oo, uh, eh, ee, mm)")),
    })
}

pub fn tone(s: &Tone, len: f32, rng: &mut Rng) -> Result<Buf, String> {
    const KINDS: &[&str] = &["hum", "breath", "choir", "strings", "brass", "glass", "beam", "fm"];
    if !KINDS.contains(&s.of.as_str()) {
        return Err(format!("tone `{}` (known: {})", s.of, KINDS.join(", ")));
    }
    if s.notes.is_empty() || s.notes.iter().any(|&n| !(16.0..=6000.0).contains(&n)) {
        return Err("a tone needs notes of 16–6000 Hz".into());
    }
    let n = samples(len);
    let mut out = Buf::silent(n);
    let voices = match s.of.as_str() {
        "choir" => 4,
        "strings" | "beam" => 4,
        "breath" => 1,
        _ => 3,
    };
    let throat = vowel(s.vowel.as_deref().unwrap_or("ah"))?;
    for &note in &s.notes {
        for v in 0..voices {
            let mut r = rng.fork();
            let spread = if voices == 1 { 0.0 } else { v as f32 / (voices - 1) as f32 * 2.0 - 1.0 };
            let hz = note * 2f32.powf((spread * s.detune + r.bi() * s.detune * 0.25) / 1200.0);
            let (gl, gr) = pan(spread * 0.7);
            let late = r.range(0.0, 0.012);
            let mut wander = Drift::new(r.range(3.0, 5.5), r.fork());
            let mut breath = Drift::new(6.0, r.fork());
            let mut p = r.uni();
            let mut pm = 0.0f32;
            let glass: [f32; 4] = [1.0, 2.32, 4.25, 6.63];
            let mut parts = [r.uni(), r.uni(), r.uni(), r.uni()];
            let mut forms: Vec<Svf> = throat.iter().map(|f| Svf::at(f.0, 7.0)).collect();
            let mut tubes: Vec<[Svf; 2]> = (1..=3).map(|_| [Svf::default(); 2]).collect();
            let mut soft = Svf::at((hz * 9.0).clamp(900.0, 9000.0), 0.6);
            for i in 0..n {
                let t = i as f32 / SR - late;
                if t < 0.0 {
                    continue;
                }
                let semis = curve_semis(&s.glide, t)
                    + s.vibrato.map_or(0.0, |(d, f)| d * (TAU * f * t + spread).sin() * (t / 0.25).min(1.0))
                    + (wander.run() - 0.5) * s.detune * 0.008;
                let f = hz * 2f32.powf(semis / 12.0);
                let dt = f / SR;
                p = (p + dt).fract();
                let x = match s.of.as_str() {
                    "hum" => {
                        let a = TAU * p;
                        let sway = 0.7 + 0.6 * breath.run();
                        a.sin() + 0.34 * sway * (2.0 * a).sin() + 0.13 * (3.0 * a).sin() + 0.05 * sway * (4.0 * a).sin()
                    }
                    "breath" => {
                        if i % 32 == 0 {
                            for (k, tube) in tubes.iter_mut().enumerate() {
                                for t in tube.iter_mut() {
                                    t.tune(f * (k + 1) as f32, 11.0);
                                }
                            }
                        }
                        let w = r.bi();
                        let sway = 0.6 + 0.8 * breath.run();
                        let mut y = 0.0;
                        for (k, tube) in tubes.iter_mut().enumerate() {
                            let a = tube[0].run(w).band;
                            y += tube[1].run(a).band * [1.0, 0.4, 0.2][k];
                        }
                        (y * 6.0 + soft.run(w).band * 0.05) * sway
                    }
                    "choir" => {
                        let src = saw(p, dt) + r.bi() * 0.12;
                        forms.iter_mut().zip(&throat).map(|(f, (_, g))| f.run(src).band * g).sum::<f32>() * 1.6
                    }
                    "strings" => soft.run(saw(p, dt)).low,
                    "brass" => {
                        // Lips: brighter as they're blown harder, a small scoop into the note.
                        let blow = (t / 0.045).min(1.0) * (0.55 + 0.45 * (1.0 - (t / len)).max(0.0));
                        pm = (pm + dt).fract();
                        let a = TAU * (p - 0.3 * (-t / 0.02).exp());
                        (a + 2.6 * blow * (TAU * pm).sin()).sin() * 0.8 + r.bi() * 0.02 * blow
                    }
                    "glass" => {
                        let mut y = 0.0;
                        for (k, q) in parts.iter_mut().enumerate() {
                            *q = (*q + dt * glass[k]).fract();
                            y += (TAU * *q).sin() * [1.0, 0.3, 0.08, 0.02][k];
                        }
                        y * (0.75 + 0.5 * breath.run())
                    }
                    "beam" => {
                        // A torn, humming column: saws beating, and noise let through in their time.
                        let a = saw(p, dt);
                        let tear = r.bi() * (1.0 - p).powi(3);
                        soft.run(a * 0.8 + tear * 1.4).low
                    }
                    _ => {
                        let (ratio, i0, i1) = s.fm.unwrap_or((1.0, 1.0, 0.2));
                        pm = (pm + dt * ratio).fract();
                        let index = i0 + (i1 - i0) * (t / len).min(1.0).sqrt();
                        (TAU * p + index * (TAU * pm).sin()).sin()
                    }
                };
                out.l[i] += x * gl;
                out.r[i] += x * gr;
            }
        }
    }
    Ok(out)
}

/// Semitones move in straight lines (they're already a ratio).
fn curve_semis(points: &[(f32, f32)], t: f32) -> f32 {
    if points.is_empty() {
        return 0.0;
    }
    if t <= points[0].0 {
        return points[0].1;
    }
    for w in points.windows(2) {
        if t < w[1].0 {
            return w[0].1 + (w[1].1 - w[0].1) * (t - w[0].0) / (w[1].0 - w[0].0).max(1e-6);
        }
    }
    points[points.len() - 1].1
}

/// A throat: vocal folds that shake a little unevenly, and the shape of the mouth moving.
/// Efforts, growls, creatures; never words.
#[derive(Clone, Debug, DeRon)]
pub struct Throat {
    /// (seconds, Hz) the folds' pitch: 90 a man, 180 a woman, 45 a beast.
    pub pitch: Vec<(f32, f32)>,
    /// (seconds, vowel) the mouth moves through.
    pub mouth: Vec<(f32, String)>,
    /// The head's size against an adult's: 2 is a troll, 0.6 an imp.
    #[nserde(default = "1.0")]
    pub size: f32,
    /// Air against voice, 0 to 1.
    #[nserde(default = "0.25")]
    pub breath: f32,
    /// Growl, 0 to 1.
    #[nserde(default = "0.2")]
    pub rough: f32,
}

pub fn throat(s: &Throat, len: f32, rng: &mut Rng) -> Result<Vec<f32>, String> {
    if s.pitch.is_empty() || s.mouth.is_empty() {
        return Err("a throat needs a pitch and a mouth".into());
    }
    let shapes: Vec<(f32, [(f32, f32); 4])> =
        s.mouth.iter().map(|(t, v)| Ok((*t, vowel(v)?))).collect::<Result<_, String>>()?;
    let n = samples(len);
    let mut f: Vec<Svf> = vec![Svf::default(); 4];
    let mut gains = [0.0f32; 4];
    let mut out = Vec::with_capacity(n);
    let (mut p, mut cycle, mut jit, mut shim) = (0.0f32, 0u32, 1.0f32, 1.0f32);
    let mut growl = Drift::new(38.0 / s.size, rng.fork());
    let mut last = 0.0;
    let mut chest = Svf::at(150.0 / s.size, 0.8);
    let mut lips = Svf::at(5200.0 / s.size.sqrt(), 0.6);
    for i in 0..n {
        let t = i as f32 / SR;
        if i % 32 == 0 {
            for k in 0..4 {
                let hz: Vec<(f32, f32)> = shapes.iter().map(|(t, v)| (*t, v[k].0)).collect();
                let g: Vec<(f32, f32)> = shapes.iter().map(|(t, v)| (*t, v[k].1)).collect();
                f[k].tune(curve(&hz, t) / s.size, 6.0 + k as f32 * 2.0);
                gains[k] = curve(&g, t);
            }
        }
        p += curve(&s.pitch, t) * jit / SR;
        if p >= 1.0 {
            p -= 1.0;
            cycle += 1;
            jit = 1.0 + rng.bi() * (0.012 + 0.11 * s.rough);
            // Rough voices double: every other pulse weaker.
            shim = 1.0 + rng.bi() * 0.25 * s.rough - if cycle.is_multiple_of(2) { 0.55 * s.rough } else { 0.0 };
        }
        // Rosenberg's glottal pulse: opens over 40 % of the cycle, shuts fast.
        let g = if p < 0.4 {
            0.5 * (1.0 - (PI * p / 0.4).cos())
        } else if p < 0.56 {
            ((p - 0.4) / 0.16 * PI / 2.0).cos()
        } else {
            0.0
        };
        let g = g * shim * (1.0 - 0.6 * s.rough + 1.2 * s.rough * growl.run());
        let air = rng.bi() * s.breath * (0.25 + 0.75 * g) * 0.5;
        // Lips radiate the change in flow.
        let src = (g * (1.0 - s.breath) + air * 0.4) - last * 0.96;
        last = g * (1.0 - s.breath) + air * 0.4;
        let mouth: f32 = f.iter_mut().zip(gains).map(|(f, g)| f.run(src).band * g).sum();
        out.push(lips.run(mouth * 5.0).low + chest.run(src).band * 0.8);
    }
    Ok(out)
}
