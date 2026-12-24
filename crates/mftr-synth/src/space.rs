//! Where a sound happens: a few early reflections, then a diffuse tail from a feedback delay
//! network of eight lines. Baked into the file: the game never runs a reverb.

use nanoserde::DeRon;

use crate::SR;
use crate::dsp::{Buf, Pole, Svf, db, samples};

/// A room and how much of it, dB against the dry sound.
#[derive(Clone, Debug, DeRon)]
pub struct Room {
    pub of: String,
    pub wet: f32,
    /// Longer or shorter than the room's own time.
    #[nserde(default = "1.0")]
    pub long: f32,
}

struct Place {
    name: &'static str,
    /// Seconds to fall 60 dB, low and high.
    t60: (f32, f32),
    /// Lengths of the lines against a hall's.
    size: f32,
    pre: f32,
    /// Early reflections: (seconds, gain, side).
    early: &'static [(f32, f32, f32)],
    /// Early against late.
    late: f32,
    low_cut: f32,
    high_cut: f32,
}

const PLACES: &[Place] = &[
    // Open ground with a few things standing about: most of a match.
    Place {
        name: "field",
        t60: (0.55, 0.3),
        size: 0.8,
        pre: 0.012,
        early: &[(0.013, 0.5, -0.6), (0.021, 0.42, 0.7), (0.034, 0.3, -0.2), (0.047, 0.24, 0.5), (0.068, 0.16, -0.8)],
        late: 0.45,
        low_cut: 160.0,
        high_cut: 5200.0,
    },
    // Rock walls some way off: big blows roll.
    Place {
        name: "canyon",
        t60: (1.7, 0.7),
        size: 1.5,
        pre: 0.045,
        early: &[(0.052, 0.42, -0.8), (0.087, 0.36, 0.8), (0.142, 0.25, -0.4), (0.211, 0.18, 0.6), (0.305, 0.11, -0.7)],
        late: 0.7,
        low_cut: 90.0,
        high_cut: 3200.0,
    },
    Place {
        name: "hall",
        t60: (1.9, 1.1),
        size: 1.1,
        pre: 0.022,
        early: &[(0.017, 0.4, -0.5), (0.027, 0.35, 0.6), (0.041, 0.3, 0.1), (0.059, 0.22, -0.7)],
        late: 1.0,
        low_cut: 140.0,
        high_cut: 6500.0,
    },
    Place {
        name: "crypt",
        t60: (2.2, 0.6),
        size: 0.95,
        pre: 0.016,
        early: &[(0.011, 0.55, -0.4), (0.019, 0.5, 0.5), (0.029, 0.42, -0.7), (0.038, 0.35, 0.8)],
        late: 1.0,
        low_cut: 80.0,
        high_cut: 2600.0,
    },
    // Not a place: light that lingers.
    Place {
        name: "ether",
        t60: (2.4, 2.0),
        size: 1.3,
        pre: 0.03,
        early: &[(0.031, 0.2, -0.9), (0.043, 0.2, 0.9)],
        late: 1.0,
        low_cut: 260.0,
        high_cut: 9000.0,
    },
    Place {
        name: "tight",
        t60: (0.2, 0.14),
        size: 0.3,
        pre: 0.002,
        early: &[(0.004, 0.6, -0.5), (0.0071, 0.5, 0.5), (0.0113, 0.4, -0.2), (0.0158, 0.3, 0.3)],
        late: 0.6,
        low_cut: 120.0,
        high_cut: 7500.0,
    },
];

const LINES: [f32; 8] = [0.0297, 0.0371, 0.0411, 0.0437, 0.0533, 0.0617, 0.0671, 0.0787];

/// The room's answer to `dry` alone (without it).
pub fn reflect(dry: &Buf, room: &Room) -> Result<Buf, String> {
    let p = PLACES.iter().find(|p| p.name == room.of).ok_or_else(|| {
        format!("room `{}` (known: {})", room.of, PLACES.iter().map(|p| p.name).collect::<Vec<_>>().join(", "))
    })?;
    let (low_t, high_t) = (p.t60.0 * room.long, p.t60.1 * room.long);
    let n = dry.len() + samples(low_t * 1.1 + 0.3);
    let mut out = Buf::silent(n);
    let input = |i: usize| -> (f32, f32) { if i < dry.len() { (dry.l[i], dry.r[i]) } else { (0.0, 0.0) } };
    // Early: each a duller copy from its own side.
    for &(t, g, side) in p.early {
        let mut f = Pole::at(p.high_cut);
        let at = samples(t);
        for i in at..n {
            let (l, r) = input(i - at);
            let x = f.run((l + r) * 0.5) * g;
            out.l[i] += x * (1.0 - side).min(1.0);
            out.r[i] += x * (1.0 + side).min(1.0);
        }
    }
    // Diffusers, then the network.
    struct Pass {
        v: Vec<f32>,
        i: usize,
    }
    impl Pass {
        fn run(&mut self, x: f32) -> f32 {
            let d = self.v[self.i];
            let y = d - 0.62 * x;
            self.v[self.i] = x + 0.62 * y;
            self.i = (self.i + 1) % self.v.len();
            y
        }
    }
    let pass = |ms: f32| Pass { v: vec![0.0; samples(ms / 1000.0 * p.size.max(0.4)).max(8)], i: 0 };
    let mut dl = [pass(4.7), pass(7.9), pass(12.3)];
    let mut dr = [pass(5.3), pass(8.7), pass(11.1)];
    let mut lines: Vec<(Vec<f32>, usize, Pole, f32, f32)> = LINES
        .iter()
        .map(|&t| {
            let len = samples(t * p.size).max(32);
            let secs = len as f32 / SR;
            let gl = 10f32.powf(-3.0 * secs / low_t);
            let gh = 10f32.powf(-3.0 * secs / high_t);
            (vec![0.0; len], 0, Pole::at(1800.0), gl, gh)
        })
        .collect();
    let pre = samples(p.pre);
    let (mut hl, mut hr) = (Svf::at(p.low_cut, 0.6), Svf::at(p.low_cut, 0.6));
    let (mut tl, mut tr) = (Pole::at(p.high_cut), Pole::at(p.high_cut));
    for i in pre..n {
        let (mut l, mut r) = input(i - pre);
        for d in &mut dl {
            l = d.run(l);
        }
        for d in &mut dr {
            r = d.run(r);
        }
        let mut x = [0.0f32; 8];
        for (k, (v, at, damp, gl, gh)) in lines.iter_mut().enumerate() {
            let y = v[*at];
            let low = damp.run(y);
            x[k] = low * *gl + (y - low) * *gh;
        }
        let (a, b) = (
            x[0] + x[2] - x[4] + x[6],
            x[1] - x[3] + x[5] + x[7],
        );
        out.l[i] += hl.run(tl.run(a)).high * 0.4 * p.late;
        out.r[i] += hr.run(tr.run(b)).high * 0.4 * p.late;
        // An 8-point Hadamard mix.
        for step in [1, 2, 4] {
            let mut k = 0;
            while k < 8 {
                for j in k..k + step {
                    let (u, v) = (x[j], x[j + step]);
                    x[j] = u + v;
                    x[j + step] = u - v;
                }
                k += step * 2;
            }
        }
        for (k, (v, at, ..)) in lines.iter_mut().enumerate() {
            v[*at] = x[k] * 0.353_553_4 + if k % 2 == 0 { l } else { r } * 0.5;
            *at = (*at + 1) % v.len();
        }
    }
    out.scale(db(room.wet));
    Ok(out)
}
