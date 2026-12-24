//! Struck, broken and scraped solids. A solid rings in modes: each a frequency that decays on its
//! own. What a thing is made of is in the pattern of those frequencies and, more, in how fast they
//! die (stone and wood swallow the high ones at once, steel keeps them); how hard and with what it
//! is hit is in the length of the contact, which decides how many of them wake.

use std::f32::consts::{PI, TAU};

use nanoserde::DeRon;

use crate::SR;
use crate::dsp::{Buf, Rng, Svf, env, pan, samples};

/// How a material's modes are laid out.
#[derive(Clone, Copy)]
enum Law {
    /// A solid lump or a board: modes crowd in from the first, irregularly, spreading as a power.
    Dense(f32),
    /// Fixed ratios.
    Ratios(&'static [f32]),
}

/// A material: `f0` is the lowest mode of a hand-sized piece, `t60` how long that mode rings,
/// `damp` how much faster the higher ones die, `click` the contact's own noise and `edge` the
/// corner of it.
#[derive(Clone, Copy)]
struct Material {
    name: &'static str,
    law: Law,
    modes: usize,
    f0: f32,
    t60: f32,
    damp: f32,
    click: f32,
    edge: f32,
    /// Modes come in beating pairs this far apart (rings and bells are never perfectly round).
    split: f32,
}

const BELL: &[f32] = &[0.5, 1.0, 1.183, 1.506, 2.0, 2.514, 2.662, 3.011, 4.166, 5.433, 6.796, 8.215];
const GLASS: &[f32] = &[1.0, 2.32, 4.25, 6.63, 9.38, 12.2];
const DISC: &[f32] = &[1.0, 1.37, 1.73, 2.05, 2.33, 2.71, 3.12, 3.55, 3.91, 4.11, 5.2, 6.3];
const SKIN: &[f32] = &[1.0, 1.59, 2.14, 2.3, 2.65, 2.92, 3.16, 3.5, 3.6, 4.06, 4.6, 5.13];
const KETTLE: &[f32] = &[1.0, 1.5, 1.99, 2.44, 2.9, 3.36, 0.62, 1.71];
const TUBE: &[f32] = &[1.0, 2.76, 5.4, 0.45, 1.9, 3.6];
const MEAT: &[f32] = &[1.0, 1.9, 2.7, 3.9, 5.6];

const MATERIALS: &[Material] = &[
    m("stone", Law::Dense(1.05), 44, 560.0, 0.17, 0.8, 0.45, 3400.0, 0.0),
    m("slate", Law::Dense(1.05), 40, 820.0, 0.2, 0.65, 0.35, 4800.0, 0.0),
    m("earth", Law::Dense(1.0), 18, 120.0, 0.15, 1.0, 0.9, 850.0, 0.0),
    m("wood", Law::Dense(1.15), 28, 300.0, 0.19, 0.85, 0.28, 2400.0, 0.0),
    m("hollow", Law::Ratios(TUBE), 6, 240.0, 0.22, 0.9, 0.25, 2200.0, 0.02),
    m("bone", Law::Dense(1.2), 16, 640.0, 0.1, 0.55, 0.28, 4200.0, 0.0),
    m("plate", Law::Dense(1.1), 52, 270.0, 0.7, 0.5, 0.22, 5000.0, 0.003),
    m("blade", Law::Dense(1.25), 34, 430.0, 0.62, 0.35, 0.2, 6500.0, 0.005),
    m("iron", Law::Dense(1.15), 24, 720.0, 0.26, 0.4, 0.2, 5200.0, 0.01),
    m("coin", Law::Ratios(DISC), 12, 2300.0, 0.16, 0.2, 0.15, 7500.0, 0.012),
    m("glass", Law::Ratios(GLASS), 6, 1050.0, 0.45, 0.5, 0.25, 7000.0, 0.004),
    m("ice", Law::Dense(1.1), 36, 1100.0, 0.13, 0.45, 0.35, 7000.0, 0.0),
    m("bell", Law::Ratios(BELL), 12, 440.0, 1.9, 0.75, 0.15, 3500.0, 0.0035),
    m("gong", Law::Dense(1.05), 80, 92.0, 2.6, 0.7, 0.15, 1800.0, 0.004),
    m("drum", Law::Ratios(SKIN), 12, 82.0, 0.3, 0.75, 0.4, 1800.0, 0.0),
    m("kettle", Law::Ratios(KETTLE), 8, 98.0, 1.1, 0.6, 0.25, 1300.0, 0.0),
    m("flesh", Law::Ratios(MEAT), 5, 98.0, 0.17, 0.9, 0.9, 1200.0, 0.0),
    m("leather", Law::Ratios(MEAT), 5, 190.0, 0.09, 0.7, 1.1, 2400.0, 0.0),
    m("water", Law::Ratios(&[1.0]), 1, 700.0, 0.11, 0.0, 0.05, 3000.0, 0.0),
];

#[allow(clippy::too_many_arguments)]
const fn m(
    name: &'static str,
    law: Law,
    modes: usize,
    f0: f32,
    t60: f32,
    damp: f32,
    click: f32,
    edge: f32,
    split: f32,
) -> Material {
    Material { name, law, modes, f0, t60, damp, click, edge, split }
}

fn material(name: &str) -> Result<&'static Material, String> {
    MATERIALS.iter().find(|m| m.name == name).ok_or_else(|| {
        format!("material `{name}` (known: {})", MATERIALS.iter().map(|m| m.name).collect::<Vec<_>>().join(", "))
    })
}

/// One blow on one thing.
#[derive(Clone, Debug, DeRon)]
pub struct Strike {
    pub of: String,
    /// 1 is a hand-sized piece; bigger is lower.
    #[nserde(default = "1.0")]
    pub size: f32,
    /// The striker: 0 a fingertip or a felt mallet, 0.5 wood, 1 steel.
    #[nserde(default = "0.6")]
    pub hard: f32,
    /// How long it rings against its material's own time (a hand on it: 0.2).
    #[nserde(default = "1.0")]
    pub ring: f32,
    /// The contact's noise against the material's own.
    #[nserde(default = "1.0")]
    pub click: f32,
    /// Extra small contacts as the two settle, 0 to 1: a clean tap to a clatter.
    #[nserde(default = "0.3")]
    pub rough: f32,
    /// A gong's bloom: seconds its high modes take to wake.
    #[nserde(default)]
    pub bloom: f32,
    /// The lowest mode in Hz, instead of the material's own for the size (tuned things).
    #[nserde(default)]
    pub note: Option<f32>,
}

struct Mode {
    hz: f32,
    t60: f32,
    amp: f32,
}

fn modes(m: &Material, f0: f32, ring: f32, hard: f32, max: usize, rng: &mut Rng) -> Vec<Mode> {
    let mut out = Vec::new();
    let spot = rng.range(0.13, 0.42);
    let n = m.modes.min(max);
    let count = match m.law {
        Law::Dense(_) => n,
        Law::Ratios(r) => r.len().min(n),
    };
    for k in 0..count {
        let ratio = match m.law {
            // A few modes always sit close above the lowest: alone, it would sing.
            Law::Dense(p) => ((k + 4) as f32 / 4.0).powf(p) * if k == 0 { 1.0 } else { rng.range(0.93, 1.09) },
            Law::Ratios(r) => r[k] * rng.range(0.996, 1.004),
        };
        let hz = f0 * ratio;
        if hz > 15_000.0 {
            continue;
        }
        // Where it's hit decides which modes move; heavier objects favor their low ones.
        let at = match m.law {
            Law::Dense(_) => rng.range(0.25, 1.0),
            Law::Ratios(_) => 0.3 + 0.7 * (PI * (k + 1) as f32 * spot).sin().abs(),
        };
        let tilt = 1.15 - 0.75 * hard;
        let amp = at * ratio.max(0.5).powf(-tilt);
        let uneven = if matches!(m.law, Law::Dense(_)) { rng.range(0.65, 1.15) } else { 1.0 };
        let t60 = (m.t60 * ring * uneven * ratio.max(0.5).powf(-m.damp)).max(0.004);
        if m.split > 0.0 {
            let d = m.split * rng.range(0.4, 1.0);
            out.push(Mode { hz: hz * (1.0 - d), t60, amp: amp * 0.6 });
            out.push(Mode { hz: hz * (1.0 + d), t60: t60 * 0.9, amp: amp * 0.45 });
        } else {
            out.push(Mode { hz, t60, amp });
        }
    }
    out
}

/// Runs `drive` through the modes.
fn ring_out(modes: &[Mode], drive: &[f32], n: usize, bloom: f32, out: &mut [f32]) {
    let low = modes.iter().fold(f32::MAX, |m, x| m.min(x.hz));
    for m in modes {
        let r = 10f32.powf(-3.0 / (m.t60 * SR));
        let w = TAU * m.hz / SR;
        let (a1, a2, b) = (2.0 * r * w.cos(), -r * r, w.sin() * m.amp);
        let (mut y1, mut y2) = (0.0f32, 0.0f32);
        let last = (drive.len() + samples(m.t60 * 1.3)).min(n);
        // High modes of a gong fill in after the blow.
        let rise = bloom * (m.hz / low).log2().max(0.0) * 0.25;
        for (i, o) in out.iter_mut().enumerate().take(last) {
            let x = drive.get(i).copied().unwrap_or(0.0);
            let y = a1 * y1 + a2 * y2 + b * x;
            (y2, y1) = (y1, y);
            *o += if rise > 0.0 { y * (1.0 - (-(i as f32) / SR / rise).exp()) } else { y };
        }
    }
}

pub fn strike(s: &Strike, rng: &mut Rng, max_modes: usize) -> Result<Vec<f32>, String> {
    let m = material(&s.of)?;
    let size = s.size.max(0.05);
    let f0 = s.note.unwrap_or(m.f0 / size);
    // The contact: hard on hard is over in a fifth of a millisecond; soft and heavy lasts.
    let contact = (0.0002 + 0.006 * (1.0 - s.hard).powi(3)) * size.powf(0.4);
    // Small pieces have less to ring with.
    let ring = s.ring * if matches!(m.law, Law::Dense(_)) { size.powf(0.35).clamp(0.3, 1.8) } else { 1.0 };
    let ms = modes(m, f0, ring, s.hard, max_modes, rng);
    let longest = ms.iter().fold(0.02f32, |t, x| t.max(x.t60));
    let n = samples((longest * 1.1 + 0.05 + s.bloom).min(6.0));
    let mut drive = vec![0.0f32; samples(0.05)];
    let mut tap = |at: f32, len: f32, amp: f32, rng: &mut Rng| {
        let (i0, k) = (samples(at), samples(len).max(2));
        for i in 0..k {
            if let Some(d) = drive.get_mut(i0 + i) {
                let s = (PI * (i as f32 + 0.5) / k as f32).sin();
                *d += amp * s * s * (1.0 + 0.35 * rng.bi()) * 60.0 / k as f32;
            }
        }
    };
    tap(0.0, contact, 1.0, rng);
    let mut at = 0.0;
    for k in 0..(s.rough * 6.0).round() as usize {
        at += rng.range(0.0015, 0.007) * size.powf(0.3);
        let fall = 0.62f32.powi(k as i32 + 1) * rng.range(0.4, 1.0);
        tap(at, contact * rng.range(0.7, 1.4), fall * s.rough.sqrt(), rng);
    }
    let mut out = vec![0.0f32; n];
    ring_out(&ms, &drive, n, s.bloom, &mut out);
    let top = out.iter().fold(1e-6f32, |m, v| m.max(v.abs()));
    // All the modes start together: that spike is held down, so the ring after it is heard.
    out.iter_mut().for_each(|v| *v = (*v / top * 2.2).tanh());
    if m.name == "water" {
        // A bubble: its pitch rises as it reaches the surface.
        let (mut p, up) = (0.0f32, rng.range(0.5, 2.5));
        for (i, o) in out.iter_mut().enumerate() {
            let t = i as f32 / SR;
            p += f0 * (1.0 + up * t / 0.06) / SR;
            *o = (TAU * p).sin() * env(t, (0.002, 0.0, m.t60 * s.ring * size.powf(0.5)));
        }
    }
    // The contact itself: grit, a slap, a tick. Noise that lasts a few contact times.
    let click = m.click * s.click;
    if click > 0.0 {
        let edge = m.edge * (0.45 + 0.75 * s.hard) * size.powf(-0.25);
        let (mut f, mut g) = (Svf::at(edge, 0.7), Svf::at(edge * 0.35, 0.6));
        let len = (0.007 + contact * 2.5) * size.powf(0.35) * (1.0 + s.rough);
        for (i, o) in out.iter_mut().enumerate().take(samples(len * 1.6)) {
            let t = i as f32 / SR;
            let w = rng.bi();
            *o += click * (f.run(w).band * 0.9 + g.run(w).low * 0.8) * env(t, (0.0004, 0.0, len));
        }
    }
    Ok(out)
}

/// Many small blows: debris, gravel, shards, coins, chains, bubbles, settling dust.
#[derive(Clone, Debug, DeRon)]
pub struct Grains {
    pub of: String,
    #[nserde(default = "40")]
    pub count: u32,
    /// Piece sizes, smallest to largest; small ones are far more common, as in anything broken.
    pub size: (f32, f32),
    /// Seconds they fall over.
    pub over: f32,
    /// `burst` (thick at first, then thinning), `even`, `rise` (gathering) or `swell`.
    #[nserde(default)]
    pub shape: Option<String>,
    #[nserde(default = "0.7")]
    pub hard: f32,
    #[nserde(default = "1.0")]
    pub ring: f32,
    /// Each piece bounces on, 0 (dead) to 0.8 (a coin on a table).
    #[nserde(default)]
    pub bounce: f32,
    /// How clumped they are, 0 to 1 (chain links move in handfuls).
    #[nserde(default)]
    pub clump: f32,
    /// Pitches in Hz the pieces take (a chime tree), instead of their size's.
    #[nserde(default)]
    pub notes: Vec<f32>,
    /// Stereo spread, 0 to 1.
    #[nserde(default = "0.6")]
    pub wide: f32,
}

pub fn grains(g: &Grains, rng: &mut Rng) -> Result<Buf, String> {
    let shape = g.shape.as_deref().unwrap_or("burst");
    if !["burst", "even", "rise", "swell"].contains(&shape) {
        return Err(format!("grain shape `{shape}` (burst, even, rise, swell)"));
    }
    if g.count == 0 || g.count > 4000 {
        return Err("grain count 1–4000".into());
    }
    // A few pieces of each kind, thrown many times at slightly different speeds.
    let kinds = 14.max(g.notes.len());
    let mut pieces = Vec::new();
    for k in 0..kinds {
        let u = (k as f32 + rng.uni()) / kinds as f32;
        // Sizes by a power law.
        let size = g.size.0 * (g.size.1 / g.size.0).powf(u * u);
        let note = (!g.notes.is_empty()).then(|| g.notes[k % g.notes.len()] * rng.about(0.004));
        let s = Strike {
            of: g.of.clone(),
            size,
            hard: g.hard,
            ring: g.ring * rng.range(0.6, 1.2),
            click: 0.8,
            rough: 0.15,
            bloom: 0.0,
            note,
        };
        pieces.push((strike(&s, rng, 9)?, (size / g.size.1).powf(0.8)));
    }
    let mut out = Buf::silent(samples(g.over));
    let mut handful = (0.0f32, 0u32);
    for _ in 0..g.count {
        let u = if handful.1 > 0 {
            handful.1 -= 1;
            handful.0 + rng.wait(0.018) / g.over.max(0.01)
        } else {
            let u = rng.uni();
            let u = match shape {
                "burst" => -(1.0 - u * 0.985).ln() / 4.2,
                "rise" => 1.0 + (1.0 - u * 0.985).ln() / 4.2,
                "swell" => (u + rng.uni()) / 2.0,
                _ => u,
            };
            if rng.uni() < g.clump {
                handful = (u, 2 + (rng.uni() * 7.0) as u32);
            }
            u
        };
        let u = u.clamp(0.0, 1.1);
        let (piece, weight) = &pieces[(rng.uni() * pieces.len() as f32) as usize % pieces.len()];
        let level = match shape {
            "burst" => (1.0 - u * 0.75).max(0.12),
            "rise" => 0.2 + 0.8 * u,
            "swell" => (PI * u.min(1.0)).sin().max(0.05),
            _ => 1.0,
        };
        let mut amp = level * weight * rng.uni().powf(1.6).max(0.05);
        let mut t = u * g.over;
        let mut gap = rng.range(0.05, 0.16) * (0.4 + g.bounce);
        let speed = if g.notes.is_empty() { rng.range(0.8, 1.25) } else { 1.0 };
        let p = rng.bi() * g.wide;
        loop {
            let (gl, gr) = pan(p);
            let at = samples(t);
            let len = (piece.len() as f32 / speed) as usize;
            out.grow(at + len);
            for i in 0..len {
                let x = i as f32 * speed;
                let j = x as usize;
                let f = x - j as f32;
                let v = piece.get(j).copied().unwrap_or(0.0) * (1.0 - f) + piece.get(j + 1).copied().unwrap_or(0.0) * f;
                out.l[at + i] += v * amp * gl;
                out.r[at + i] += v * amp * gr;
            }
            amp *= g.bounce;
            t += gap;
            gap *= g.bounce.max(0.3).sqrt();
            if amp < 0.03 || gap < 0.008 {
                break;
            }
        }
    }
    Ok(out)
}

/// Stick and slip: a bow drawn, a door, stone dragged over stone, rope under load. Something
/// catches and lets go, unevenly, and each slip rings the body.
#[derive(Clone, Debug, DeRon)]
pub struct Scrape {
    pub of: String,
    #[nserde(default = "1.0")]
    pub size: f32,
    /// Slips a second over time: 20 creaks, 200 groans, 900 grinds.
    pub rate: Vec<(f32, f32)>,
    pub over: f32,
    /// How uneven, 0 to 1.
    #[nserde(default = "0.5")]
    pub rough: f32,
    #[nserde(default = "0.5")]
    pub hard: f32,
    #[nserde(default = "1.0")]
    pub ring: f32,
    /// Grit between the two, 0 to 1.
    #[nserde(default)]
    pub grit: f32,
}

pub fn scrape(s: &Scrape, rng: &mut Rng) -> Result<Vec<f32>, String> {
    let m = material(&s.of)?;
    if s.rate.is_empty() {
        return Err("a scrape needs a rate".into());
    }
    let n = samples(s.over);
    let mut drive = vec![0.0f32; n];
    let mut t = 0.0;
    let width = samples(0.0004 + 0.0025 * (1.0 - s.hard).powi(2)).max(2);
    while t < s.over {
        let rate = crate::dsp::curve(&s.rate, t).max(2.0);
        let amp = rng.uni().powf(0.3 + 2.0 * s.rough);
        let at = samples(t);
        for i in 0..width {
            if let Some(d) = drive.get_mut(at + i) {
                *d += amp * (PI * i as f32 / width as f32).sin() * 20.0 / width as f32;
            }
        }
        t += (1.0 + s.rough * rng.bi()).max(0.15) / rate;
    }
    if s.grit > 0.0 {
        let mut lvl = 0.0f32;
        for d in &mut drive {
            // Grit bites as the surfaces move: noise that follows the slips.
            lvl = lvl * 0.9985 + d.abs() * 0.02;
            *d += rng.bi() * lvl * s.grit * 3.0;
        }
    }
    let ms = modes(m, m.f0 / s.size.max(0.05), s.ring * 0.8, s.hard, 24, rng);
    let mut out = vec![0.0f32; n + samples(0.2)];
    let len = out.len();
    ring_out(&ms, &drive, len, 0.0, &mut out);
    Ok(out)
}
