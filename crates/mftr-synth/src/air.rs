//! Moving air: whooshes, blasts, fire and electricity. All of it is noise; what it is noise *of*
//! is in how its band, strength and flutter move together.

use std::f32::consts::{PI, TAU};

use nanoserde::DeRon;

use crate::SR;
use crate::dsp::{Buf, Drift, Pink, Pole, Rng, Svf, curve, env, pan, samples, saturate};

/// Noise through a moving band.
#[derive(Clone, Debug, DeRon)]
pub struct Noise {
    /// (seconds, Hz) the band's center.
    pub band: Vec<(f32, f32)>,
    /// How narrow: 0.5 wide air, 3 a hollow tube. Capped at 6: past that noise whistles.
    #[nserde(default = "0.7")]
    pub q: f32,
    /// `white` (hiss), `pink` (breath) or `brown` (rumble).
    #[nserde(default)]
    pub color: Option<String>,
    /// Gusts: (depth 0–1, about how many a second).
    #[nserde(default)]
    pub gust: Option<(f32, f32)>,
    /// Independent left and right.
    #[nserde(default)]
    pub wide: bool,
}

pub fn noise(s: &Noise, len: f32, rng: &mut Rng) -> Result<Buf, String> {
    if s.band.is_empty() {
        return Err("noise needs a band".into());
    }
    let color = s.color.as_deref().unwrap_or("white");
    if !["white", "pink", "brown"].contains(&color) {
        return Err(format!("noise color `{color}` (white, pink, brown)"));
    }
    let side = |rng: &mut Rng, mut gust: Option<Drift>| -> Vec<f32> {
        let mut out = Vec::with_capacity(samples(len));
        let q = s.q.clamp(0.3, 6.0);
        // Two in a row at a lower Q each: steeper skirts without a resonant peak.
        let (mut a, mut b) = (Svf::at(1000.0, q.sqrt()), Svf::at(1000.0, q.sqrt()));
        let (mut pink, mut brown) = (Pink::default(), Pole::at(60.0));
        for i in 0..samples(len) {
            if i % 16 == 0 {
                let hz = curve(&s.band, i as f32 / SR);
                a.tune(hz, q.sqrt());
                b.tune(hz, q.sqrt());
            }
            let w = rng.bi();
            let x = match color {
                "pink" => pink.run(w) * 1.6,
                "brown" => brown.run(w) * 9.0,
                _ => w,
            };
            let g = match (&mut gust, s.gust) {
                (Some(d), Some((depth, _))) => 1.0 - depth + depth * d.run().powf(1.5) * 1.6,
                _ => 1.0,
            };
            out.push(b.run(a.run(x).band).band * g);
        }
        out
    };
    let gust = rng.fork();
    let drift = |g: &Rng| s.gust.map(|(_, hz)| Drift::new(hz, g.clone()));
    let l = side(&mut rng.fork(), drift(&gust));
    Ok(if s.wide { Buf { r: side(&mut rng.fork(), drift(&gust)), l } } else { Buf::mono(l) })
}

/// Something through the air: a blade, a staff, a fist of stone, a cloak, an arrow, a body. The
/// air's band follows the speed and the edge's thickness, and its strength the speed cubed.
#[derive(Clone, Debug, DeRon)]
pub struct Whoosh {
    pub of: String,
    #[nserde(default = "1.0")]
    pub size: f32,
    #[nserde(default = "1.0")]
    pub speed: f32,
    pub over: f32,
    /// When it is fastest, 0 to 1 through.
    #[nserde(default = "0.55")]
    pub peak: f32,
    /// Where it goes: pan from, to.
    #[nserde(default)]
    pub path: Option<(f32, f32)>,
}

struct Edge {
    name: &'static str,
    hz: f32,
    q: f32,
    /// Of the push of air under it, the edge's own band, and the hiss above.
    mix: (f32, f32, f32),
    flutter: f32,
}

const EDGES: &[Edge] = &[
    Edge { name: "blade", hz: 1250.0, q: 1.5, mix: (0.35, 1.0, 0.4), flutter: 0.15 },
    Edge { name: "staff", hz: 620.0, q: 1.2, mix: (0.7, 1.0, 0.22), flutter: 0.2 },
    Edge { name: "heavy", hz: 270.0, q: 0.8, mix: (1.0, 0.9, 0.14), flutter: 0.3 },
    Edge { name: "cloth", hz: 480.0, q: 0.6, mix: (0.4, 0.8, 0.35), flutter: 0.85 },
    Edge { name: "arrow", hz: 1900.0, q: 1.7, mix: (0.2, 1.0, 0.55), flutter: 0.25 },
    Edge { name: "body", hz: 380.0, q: 0.7, mix: (0.9, 0.9, 0.25), flutter: 0.4 },
];

pub fn whoosh(s: &Whoosh, rng: &mut Rng) -> Result<Buf, String> {
    let e = EDGES.iter().find(|e| e.name == s.of).ok_or_else(|| {
        format!("whoosh of `{}` (known: {})", s.of, EDGES.iter().map(|e| e.name).collect::<Vec<_>>().join(", "))
    })?;
    let n = samples(s.over);
    let base = e.hz * s.speed / s.size.max(0.05);
    let (mut under, mut edge, mut edge2, mut hiss) = (Svf::default(), Svf::default(), Svf::default(), Svf::default());
    let (mut pink, mut roof) = (Pink::default(), Svf::default());
    let mut flap = Drift::new(if e.name == "cloth" { 34.0 } else { 55.0 }, rng.fork());
    let mut out = Buf::silent(n);
    let peak = s.peak.clamp(0.05, 0.95);
    for i in 0..n {
        let u = i as f32 / n as f32;
        // Up to speed and away: quick in, quicker out for a peak past the middle.
        let v = if u < peak {
            (u / peak * PI / 2.0).sin().powi(2)
        } else {
            ((1.0 - u) / (1.0 - peak) * PI / 2.0).sin().powi(2)
        };
        if i % 16 == 0 {
            // Doppler: falls as it passes.
            let hz = base * (0.35 + 0.65 * v) * if u > peak { 1.0 - 0.18 * (u - peak) / (1.0 - peak) } else { 1.0 };
            under.tune(hz * 0.33, 0.6);
            edge.tune(hz, e.q);
            edge2.tune(hz * 1.7, e.q);
            hiss.tune(hz * 3.2, 0.5);
            roof.tune((hz * 5.0).min(12_000.0), 0.6);
        }
        let w = pink.run(rng.bi()) * 1.8;
        let g = v.powf(2.2) * (1.0 - e.flutter + e.flutter * 1.8 * flap.run().powi(2));
        let x = under.run(w).low * 2.2 * e.mix.0
            + (edge.run(w).band + 0.5 * edge2.run(w).band) * e.mix.1
            + hiss.run(w).band * e.mix.2;
        let x = roof.run(x).low;
        let (gl, gr) = s.path.map_or((1.0, 1.0), |(a, b)| pan(a + (b - a) * u));
        out.l[i] = x * g * gl;
        out.r[i] = x * g * gr;
    }
    Ok(out)
}

/// A blast: the pressure front, the burning air closing down from bright to dark, the ground's
/// thump and what rolls on after.
#[derive(Clone, Debug, DeRon)]
pub struct Boom {
    /// 0.3 a firecracker, 1 a bomb, 3 a building.
    #[nserde(default = "1.0")]
    pub size: f32,
    /// How sharp the front is, 0 to 1.
    #[nserde(default = "0.6")]
    pub crack: f32,
    #[nserde(default = "1.0")]
    pub sub: f32,
    #[nserde(default = "0.5")]
    pub rumble: f32,
    /// How bright the air starts, 0 to 1.
    #[nserde(default = "0.6")]
    pub bright: f32,
    #[nserde(default = "9.0")]
    pub drive: f32,
}

pub fn boom(s: &Boom, rng: &mut Rng) -> Buf {
    let size = s.size.max(0.1);
    let len = (0.5 + 1.3 * size.sqrt() * (0.6 + 0.6 * s.rumble)).min(4.0);
    let n = samples(len);
    let sub = thump(&Thump {
        from: 190.0 / size.sqrt(),
        to: 46.0 / size.powf(0.35),
        fall: 0.035 * size.sqrt(),
        t60: 0.42 * size.sqrt(),
        knock: 0.4,
    });
    let side = |rng: &mut Rng, roll: Rng| -> Vec<f32> {
        let mut v = Vec::with_capacity(n);
        let (mut f, mut f2, mut low) = (Svf::default(), Svf::default(), Svf::at(150.0 / size.powf(0.3), 0.6));
        let mut pink = Pink::default();
        let mut swell = Drift::new(9.0, roll);
        let mut boil = Drift::new(70.0, rng.fork());
        for i in 0..n {
            let t = i as f32 / SR;
            if i % 16 == 0 {
                let top = 1500.0 + 9000.0 * s.bright;
                let hz = 170.0 / size.powf(0.4)
                    + top * (-t / (0.035 * size.sqrt())).exp()
                    + 700.0 * (-t / (0.16 * size)).exp();
                f.tune(hz, 0.6);
                f2.tune(hz * 1.4, 0.6);
            }
            let w = rng.bi();
            let a = 0.8 * (-t / (0.05 * size.sqrt())).exp() + 0.35 * (-t / (0.2 * size.sqrt())).exp();
            let body = f2.run(f.run(w).low).low * a * (1.0 - (-t / 0.0008).exp()) * (0.75 + 0.5 * boil.run());
            let roll = low.run(pink.run(w)).low
                * s.rumble
                * 1.4
                * (1.0 - (-t / 0.05).exp())
                * (-t / (0.33 * size.sqrt())).exp()
                * swell.run().powf(1.3);
            v.push(body * 2.2 + roll);
        }
        // The front: one sharp wave, then torn air.
        let front = samples(0.0011);
        for (i, x) in v.iter_mut().enumerate().take(samples(0.012)) {
            let t = i as f32 / SR;
            let wave = if i < front { 1.0 - 2.0 * i as f32 / front as f32 } else { 0.0 };
            *x += s.crack * (wave * 1.5 + rng.bi() * 1.3 * (-t / 0.0022).exp());
        }
        saturate(&mut v, s.drive);
        v
    };
    let roll = rng.fork();
    let mut out = Buf { l: side(&mut rng.fork(), roll.clone()), r: side(&mut rng.fork(), roll) };
    out.add(&Buf::mono(sub), 0, s.sub * 0.55, s.sub * 0.55);
    out
}

/// A weight landing: a low tone that falls as it settles, with enough above it to be heard on
/// laptop speakers.
#[derive(Clone, Debug, DeRon)]
pub struct Thump {
    pub from: f32,
    pub to: f32,
    /// Seconds the fall takes to mostly happen.
    #[nserde(default = "0.03")]
    pub fall: f32,
    #[nserde(default = "0.25")]
    pub t60: f32,
    /// Harmonics, 0 to 1.
    #[nserde(default = "0.4")]
    pub knock: f32,
}

pub fn thump(s: &Thump) -> Vec<f32> {
    let mut p = 0.0f32;
    let n = samples(s.t60 * 1.15 + 0.02);
    let mut v = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f32 / SR;
        p += (s.to + (s.from - s.to) * (-t / s.fall.max(0.001)).exp()) / SR;
        let x = (TAU * p).sin();
        let bent = (x * (1.0 + 3.0 * s.knock)).tanh();
        v.push((x * (1.0 - s.knock) + bent * s.knock) * env(t, (0.0015, 0.0, s.t60)));
    }
    v
}

/// Flame: a roar that flickers, a hiss, and wood or air cracking in it.
#[derive(Clone, Debug, DeRon)]
pub struct Fire {
    #[nserde(default = "1.0")]
    pub size: f32,
    #[nserde(default = "1.0")]
    pub roar: f32,
    #[nserde(default = "0.4")]
    pub hiss: f32,
    /// Cracks a second.
    #[nserde(default = "30.0")]
    pub crackle: f32,
    /// How fast it flickers against a torch's: a jet is steadier and faster.
    #[nserde(default = "1.0")]
    pub flicker: f32,
}

pub fn fire(s: &Fire, len: f32, rng: &mut Rng) -> Buf {
    let n = samples(len);
    let size = s.size.max(0.1);
    let shared = rng.fork();
    let side = |rng: &mut Rng, flame: Rng| -> Vec<f32> {
        let mut v = Vec::with_capacity(n);
        let mut lick = Drift::new(11.0 * s.flicker / size.sqrt(), flame.clone());
        let mut tongue = Drift::new(31.0 * s.flicker / size.sqrt(), rng.fork());
        let mut pink = Pink::default();
        let (mut a, mut b, mut c) =
            (Svf::at(120.0 / size.sqrt(), 0.7), Svf::at(430.0 / size.sqrt(), 0.6), Svf::at(3400.0, 0.5));
        for _ in 0..n {
            let w = rng.bi();
            let p = pink.run(w) * 2.0;
            let f = 0.35 + 0.9 * lick.run() + 0.5 * tongue.run() * tongue.run();
            v.push((a.run(p).band * 1.5 + b.run(p).band) * f * s.roar + c.run(w).band * s.hiss * 0.35 * f * f);
        }
        v
    };
    let mut out = Buf { l: side(&mut rng.fork(), shared.clone()), r: side(&mut rng.fork(), shared) };
    // Cracks: tiny breaks, each a few milliseconds of a small stiff thing. Mostly faint, a few loud.
    if s.crackle > 0.0 {
        let mut t = rng.wait(1.0 / s.crackle);
        while t < len {
            let hz = 700.0 * (9.0f32).powf(rng.uni());
            let mut f = Svf::at(hz, rng.range(1.2, 4.0));
            let amp = 0.05 * (rng.uni().max(0.004)).powf(-0.55);
            let (gl, gr) = pan(rng.bi() * 0.8);
            let (at, dur) = (samples(t), rng.range(0.003, 0.014));
            for i in 0..samples(dur * 1.5) {
                let x = f.run(rng.bi()).band * amp * env(i as f32 / SR, (0.0002, 0.0003, dur));
                if at + i < n {
                    out.l[at + i] += x * gl * 1.6;
                    out.r[at + i] += x * gr * 1.6;
                }
            }
            t += rng.wait(1.0 / s.crackle);
        }
    }
    out
}

/// Electricity: an arc that breaks and strikes again a hundred uneven times a second.
#[derive(Clone, Debug, DeRon)]
pub struct Spark {
    /// Strikes a second.
    #[nserde(default = "110.0")]
    pub rate: f32,
    /// 0 a steady buzz, 1 wild.
    #[nserde(default = "0.6")]
    pub wild: f32,
    /// Brightness, Hz.
    #[nserde(default = "3200.0")]
    pub edge: f32,
    /// The first crack, 0 to 1.
    #[nserde(default)]
    pub snap: f32,
}

pub fn spark(s: &Spark, len: f32, rng: &mut Rng) -> Buf {
    let n = samples(len);
    let mut out = Buf::silent(n);
    let mut on = Drift::new(16.0, rng.fork());
    let mut t = 0.0;
    let mut place = 0.0f32;
    while t < len {
        let alive = {
            let mut a = 0.0;
            for _ in 0..samples(0.5 / s.rate) {
                a = on.run();
            }
            a
        };
        let amp = if alive < s.wild * 0.45 { 0.06 } else { rng.uni().powf(1.0 + s.wild) };
        let dur = rng.range(0.0008, 0.0045);
        let (mut f, mut g) = (Svf::at(s.edge * rng.about(0.7), 0.8), Svf::at(s.edge * 0.22 * rng.about(0.5), 0.9));
        place = (place + rng.bi() * 0.35).clamp(-0.9, 0.9);
        let (gl, gr) = pan(place);
        let at = samples(t);
        for i in 0..samples(dur * 2.2) {
            let w = rng.bi();
            let x = (f.run(w).band + 0.8 * g.run(w).band) * amp * env(i as f32 / SR, (0.0001, 0.0, dur));
            if at + i < n {
                out.l[at + i] += x * gl;
                out.r[at + i] += x * gr;
            }
        }
        t += (1.0 + s.wild * rng.bi() * 0.95).max(0.08) / s.rate;
    }
    if s.snap > 0.0 {
        let mut f = Svf::at(900.0, 0.5);
        for i in 0..samples(0.05).min(n) {
            let t = i as f32 / SR;
            let w = rng.bi();
            let x = (w * (-t / 0.0016).exp() + f.run(w).band * (-t / 0.012).exp() * 1.4) * s.snap * 1.8;
            out.l[i] += x;
            out.r[i] += x;
        }
    }
    out.each(|v| saturate(v, 6.0));
    out
}
