//! `sounds.ron`: a pack's sounds as recipes, and how one is rendered.
//!
//! ```ron
//! (
//!     pack: "rook",
//!     sounds: [(
//!         name: "maul", events: ["attack.impact"], level: -19, takes: 3, pitch: 0.05,
//!         room: (of: "field", wet: -16),
//!         layers: [
//!             (strike: (of: "plate", size: 1.4, hard: 0.7, ring: 0.3)),
//!             (gain: -4, thump: (from: 160, to: 52)),
//!             (at: 0.02, gain: -12, grains: (of: "stone", count: 12, size: (0.1, 0.4), over: 0.3)),
//!         ],
//!     )],
//! )
//! ```
//!
//! Every layer is one physical event: exactly one of the generators, its start `at` seconds, its
//! `gain` in dB (each generator comes out at the same body level, so gains compare), and a tone
//! chain that runs in this order: `env`, `low`, `high`, `eq`, `drive`. `takes` renders the sound
//! several times with every piece landing a little differently, as in life; the game never plays
//! the same take twice in a row. `level` is how loud it is in the game (LUFS over 300 ms), which
//! the build turns into the binding's volume, so every sound sits where it's meant to.

use nanoserde::DeRon;

use crate::SR;
use crate::air::{self, Boom, Fire, Noise, Spark, Thump, Whoosh};
use crate::dsp::{self, Biquad, Buf, Rng, Svf, curve, db, env, samples};
use crate::modal::{self, Grains, Scrape, Strike};
use crate::space::{Room, reflect};
use crate::tone::{self, Pluck, Throat, Tone};

/// The file's peak: full use of the format, with room for the codec's ripple.
pub const PEAK: f32 = 0.84;

#[derive(Clone, Debug, DeRon)]
pub struct Recipe {
    pub pack: String,
    pub sounds: Vec<Sound>,
}

#[derive(Clone, Debug, DeRon)]
pub struct Sound {
    pub name: String,
    pub events: Vec<String>,
    /// How loud in the game: LUFS over its loudest 300 ms.
    pub level: f32,
    /// Random pitch per play, ± this fraction.
    #[nserde(default)]
    pub pitch: f32,
    /// How many takes: `name_1`, `name_2` … (one take keeps the name).
    #[nserde(default = "1")]
    pub takes: u32,
    #[nserde(default)]
    pub stereo: bool,
    #[nserde(default)]
    pub room: Option<Room>,
    /// Low end and presence, dB: (below 200 Hz, above 3 kHz). Left out, a little presence: blows
    /// carry most of their energy low, and small speakers and busy fights eat what's left.
    #[nserde(default)]
    pub tilt: Option<(f32, f32)>,
    /// Three-band compression, 0 to 1.
    #[nserde(default = "0.35")]
    pub glue: f32,
    /// Saturation of the whole, dB.
    #[nserde(default)]
    pub warm: f32,
    /// Nothing below this, Hz.
    #[nserde(default = "32.0")]
    pub floor: f32,
    /// Cut here with a short fade, seconds.
    #[nserde(default)]
    pub cut: Option<f32>,
    /// Keeps its tail to the last (see [`TAIL`]): for a sound that is known by how it rings away.
    #[nserde(default)]
    pub whole: bool,
    /// Ambience: loops, the last so many seconds melting into the start.
    #[nserde(default)]
    pub looped: Option<f32>,
    /// Why this one may hold a high, pure note (the whistle check fails without it).
    #[nserde(default)]
    pub sings: Option<String>,
    pub layers: Vec<Layer>,
}

#[derive(Clone, Debug, DeRon)]
pub struct Layer {
    #[nserde(default)]
    pub at: f32,
    #[nserde(default)]
    pub gain: f32,
    /// Placement, -1 to 1.
    #[nserde(default)]
    pub pan: f32,
    /// (attack, hold, time to fall 60 dB). Sustained sources need one; struck ones have their own.
    #[nserde(default)]
    pub env: Option<(f32, f32, f32)>,
    /// (seconds, dB) of level on top of `env`, for shapes it can't make.
    #[nserde(default)]
    pub swell: Vec<(f32, f32)>,
    /// A low-pass over time: (seconds, Hz).
    #[nserde(default)]
    pub low: Vec<(f32, f32)>,
    /// A high-pass over time.
    #[nserde(default)]
    pub high: Vec<(f32, f32)>,
    /// Bells: (Hz, dB, Q).
    #[nserde(default)]
    pub eq: Vec<(f32, f32, f32)>,
    #[nserde(default)]
    pub drive: f32,
    /// Its own share of the room, dB on top of the sound's; -60 keeps it dry.
    #[nserde(default)]
    pub wet: f32,
    /// Played backwards, ending at `at` plus its length: air drawn in.
    #[nserde(default)]
    pub reverse: bool,
    /// Again: (times, seconds apart, dB each time).
    #[nserde(default)]
    pub again: Option<(u32, f32, f32)>,

    #[nserde(default)]
    pub strike: Option<Strike>,
    #[nserde(default)]
    pub grains: Option<Grains>,
    #[nserde(default)]
    pub scrape: Option<Scrape>,
    #[nserde(default)]
    pub noise: Option<Noise>,
    #[nserde(default)]
    pub whoosh: Option<Whoosh>,
    #[nserde(default)]
    pub boom: Option<Boom>,
    #[nserde(default)]
    pub thump: Option<Thump>,
    #[nserde(default)]
    pub fire: Option<Fire>,
    #[nserde(default)]
    pub spark: Option<Spark>,
    #[nserde(default)]
    pub pluck: Option<Pluck>,
    #[nserde(default)]
    pub tone: Option<Tone>,
    #[nserde(default)]
    pub throat: Option<Throat>,
}

impl Layer {
    /// The layer's own time: its envelope's, for sources that would go on forever.
    fn time(&self) -> Result<f32, String> {
        let (a, h, d) = self.env.ok_or("a sustained source needs an env")?;
        Ok((a + h + d * 1.05).min(30.0))
    }

    fn source(&self, rng: &mut Rng) -> Result<Buf, String> {
        let made = [
            self.strike.is_some(),
            self.grains.is_some(),
            self.scrape.is_some(),
            self.noise.is_some(),
            self.whoosh.is_some(),
            self.boom.is_some(),
            self.thump.is_some(),
            self.fire.is_some(),
            self.spark.is_some(),
            self.pluck.is_some(),
            self.tone.is_some(),
            self.throat.is_some(),
        ];
        if made.iter().filter(|m| **m).count() != 1 {
            return Err("each layer has exactly one source".into());
        }
        if let Some(s) = &self.strike {
            let mut s = s.clone();
            s.size *= rng.about(0.045);
            s.hard = (s.hard * rng.about(0.08)).min(1.0);
            return Ok(Buf::mono(modal::strike(&s, rng, 80)?));
        }
        if let Some(s) = &self.grains {
            return modal::grains(s, rng);
        }
        if let Some(s) = &self.scrape {
            return Ok(Buf::mono(modal::scrape(s, rng)?));
        }
        if let Some(s) = &self.noise {
            return air::noise(s, self.time()?, rng);
        }
        if let Some(s) = &self.whoosh {
            let mut s = s.clone();
            s.speed *= rng.about(0.06);
            s.over *= rng.about(0.05);
            return air::whoosh(&s, rng);
        }
        if let Some(s) = &self.boom {
            return Ok(air::boom(s, rng));
        }
        if let Some(s) = &self.thump {
            let mut s = s.clone();
            let k = rng.about(0.035);
            (s.from, s.to) = (s.from * k, s.to * k);
            return Ok(Buf::mono(air::thump(&s)));
        }
        if let Some(s) = &self.fire {
            return Ok(air::fire(s, self.time()?, rng));
        }
        if let Some(s) = &self.spark {
            return Ok(air::spark(s, self.time()?, rng));
        }
        if let Some(s) = &self.pluck {
            return Ok(Buf::mono(tone::pluck(s, rng)?));
        }
        if let Some(s) = &self.tone {
            return tone::tone(s, self.time()?, rng);
        }
        let s = self.throat.as_ref().expect("counted above");
        Ok(Buf::mono(tone::throat(s, self.time()?, rng)?))
    }

    /// The layer alone, at its gain.
    fn render(&self, rng: &mut Rng) -> Result<Buf, String> {
        let mut b = self.source(rng)?;
        b.each(|v| {
            if let Some(e) = self.env {
                v.iter_mut().enumerate().for_each(|(i, x)| *x *= env(i as f32 / SR, e));
            }
            if !self.swell.is_empty() {
                // In dB, so straight lines.
                let up: Vec<(f32, f32)> = self.swell.iter().map(|&(t, g)| (t, db(g))).collect();
                v.iter_mut().enumerate().for_each(|(i, x)| *x *= curve(&up, i as f32 / SR));
            }
            for (points, high) in [(&self.low, false), (&self.high, true)] {
                if points.is_empty() {
                    continue;
                }
                let mut f = Svf::default();
                for (i, x) in v.iter_mut().enumerate() {
                    if i % 16 == 0 {
                        f.tune(curve(points, i as f32 / SR), 0.707);
                    }
                    let y = f.run(*x);
                    *x = if high { y.high } else { y.low };
                }
            }
            for &(hz, gain, q) in &self.eq {
                Biquad::bell(hz, gain, q).over(v);
            }
        });
        let body = b.body();
        if body < 1e-7 {
            return Err("silent layer".into());
        }
        // Every source at the same body level, so gains and drives mean the same everywhere.
        b.scale(0.2 / body);
        if self.drive > 0.0 {
            b.each(|v| dsp::saturate(v, self.drive));
            let body = b.body();
            b.scale(0.2 / body);
        }
        if self.reverse {
            let last = b.l.iter().rposition(|v| v.abs() > 0.002).unwrap_or(0) + 1;
            b.each(|v| {
                v.truncate(last);
                v.reverse();
                // It stops dead, as a reversed blow does, but without a click.
                let (n, k) = (v.len(), samples(0.004).min(v.len()));
                v[n - k..].iter_mut().enumerate().for_each(|(i, x)| *x *= 1.0 - (i + 1) as f32 / k as f32);
            });
        }
        b.scale(db(self.gain));
        Ok(b)
    }
}

/// Take `take` (from 0) of a sound, mastered, at [`PEAK`].
pub fn render(s: &Sound, take: u32) -> Result<Buf, String> {
    let named = |e: String| format!("{}: {e}", s.name);
    if s.layers.is_empty() {
        return Err(named("no layers".into()));
    }
    let mut rng = Rng::new(&s.name, u64::from(take) + 1);
    let (mut dry, mut send) = (Buf::default(), Buf::default());
    for (li, l) in s.layers.iter().enumerate() {
        let mut own = rng.fork();
        let (times, gap, step) = l.again.unwrap_or((1, 0.0, 0.0));
        let mut at = l.at;
        for k in 0..times.clamp(1, 64) {
            let b = l.render(&mut own).map_err(|e| named(format!("layer {}: {e}", li + 1)))?;
            // Takes differ in time and weight as well as in the pieces.
            let g = db(step * k as f32 + own.bi() * 0.7);
            let late = if l.at > 0.0 || k > 0 { own.about(0.03) } else { 1.0 };
            let (gl, gr) = dsp::pan(l.pan);
            dry.add(&b, samples(at * late), g * gl, g * gr);
            if s.room.is_some() && l.wet > -50.0 {
                let w = g * db(l.wet);
                send.add(&b, samples(at * late), w * gl, w * gr);
            }
            at += gap * own.about(0.06);
        }
    }
    if let Some(room) = &s.room {
        let wet = reflect(&send, room).map_err(named)?;
        dry.add(&wet, 0, 1.0, 1.0);
    }
    master(s, dry).map_err(named)
}

/// Where a tail ends: once it's this quiet in the game (dB, as `Sound::level` counts) it's more than
/// 12 dB under the softest wind, and nobody hears it. Never less than 26 dB under the sound's own height.
const TAIL: f32 = -56.0;

/// Sounds that end when they're over and no sooner: a match's own moments, the weather, ultimates,
/// what `sings`, and those whose recipe says so.
fn whole(s: &Sound) -> bool {
    const WHOLE: [&str; 8] = ["match.", "base.", "structure.", "kill.", "death.", "weather.", "level.", "air."];
    let ultimate = |e: &str| e.starts_with('r') && matches!(e.split_once('.'), Some(("r" | "r2" | "r3" | "r4", _)));
    s.whole
        || s.sings.is_some()
        || s.looped.is_some()
        || s.events.iter().any(|e| ultimate(e) || WHOLE.iter().any(|w| e.starts_with(w)))
}

/// Ends `b` where its tail goes under [`TAIL`], fading over the last tenth of a second.
fn end_tail(s: &Sound, b: &mut Buf) {
    let step = samples(0.02);
    let power = |v: &[f32]| v.iter().map(|x| x * x).sum::<f32>();
    let pieces: Vec<f32> = b.l.chunks(step).zip(b.r.chunks(step)).map(|(l, r)| power(l) + power(r)).collect();
    // Its height over a tenth of a second: near enough what `level` is about.
    let top = pieces.windows(5.min(pieces.len())).map(|w| w.iter().sum::<f32>() / w.len() as f32).fold(0.0, f32::max);
    let under = top * db(-(s.level - TAIL).max(26.0)).powi(2);
    let Some(last) = pieces.iter().rposition(|p| *p > under) else { return };
    let fade = samples(0.1);
    let n = (last + 1) * step + fade;
    if n >= b.len() {
        return;
    }
    b.each(|v| {
        v.truncate(n);
        v[n - fade..].iter_mut().enumerate().for_each(|(i, x)| {
            let u = 1.0 - (i + 1) as f32 / fade as f32;
            *x *= u * u * (3.0 - 2.0 * u);
        });
    });
}

fn master(s: &Sound, mut b: Buf) -> Result<Buf, String> {
    if !s.stereo {
        b = Buf::mono(b.mid());
    }
    b.each(|v| {
        Biquad::high_pass(s.floor.max(20.0), 0.707).over(v);
        let (low, high) = s.tilt.unwrap_or((-1.0, 4.5));
        Biquad::shelf(200.0, low, true).over(v);
        Biquad::shelf(2400.0, high, false).over(v);
    });
    dsp::glue(&mut b, s.glue);
    if s.warm > 0.0 {
        let body = b.body().max(1e-6);
        b.scale(0.2 / body);
        b.each(|v| dsp::saturate(v, s.warm));
    }
    let peak = b.peak();
    if peak <= 1e-6 {
        return Err("silent".into());
    }
    b.scale(PEAK / peak);
    // A stray spike shouldn't decide the level: what sticks out over the body is held.
    let headroom = PEAK / b.body().max(1e-6);
    if headroom > db(17.0) {
        b.scale(headroom / db(17.0));
        dsp::limit(&mut b, PEAK);
    }
    if let Some(over) = s.looped {
        return Ok(loop_over(b, over, s.cut));
    }
    if let Some(cut) = s.cut {
        let n = samples(cut).min(b.len());
        b.each(|v| v.truncate(n));
    }
    if !whole(s) {
        end_tail(s, &mut b);
    }
    // To where it's 58 dB down, then a short fade.
    let floor = PEAK * db(-58.0);
    let last = |v: &[f32]| v.iter().rposition(|x| x.abs() > floor).map_or(1, |i| i + 1);
    let n = last(&b.l).max(last(&b.r));
    let fade = samples(if s.cut.is_some() { 0.06 } else { 0.02 }).min(n);
    b.each(|v| {
        v.truncate(n);
        v[n - fade..].iter_mut().enumerate().for_each(|(i, x)| {
            let u = 1.0 - (i + 1) as f32 / fade as f32;
            *x *= u * u * (3.0 - 2.0 * u);
        });
    });
    Ok(b)
}

/// The end melts into the beginning, at equal power (they're different noise).
fn loop_over(mut b: Buf, over: f32, cut: Option<f32>) -> Buf {
    let k = samples(over);
    let whole = cut.map_or(b.len(), |c| samples(c) + k).min(b.len());
    let n = whole.saturating_sub(k).max(k);
    b.each(|v| {
        v.truncate(whole);
        for i in 0..k.min(v.len().saturating_sub(n)) {
            let u = i as f32 / k as f32 * std::f32::consts::FRAC_PI_2;
            v[i] = v[i] * u.sin() + v[n + i] * u.cos();
        }
        v.truncate(n);
    });
    let peak = b.peak();
    if peak > PEAK {
        b.scale(PEAK / peak);
    }
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A burst of noise and a long, quiet one behind it.
    fn burst(event: &str, more: &str) -> Buf {
        let text = format!(
            r#"(pack: "x", sounds: [(name: "x", events: ["{event}"], level: -24, {more} layers: [
                (env: (0.001, 0.05, 0.1), noise: (band: [(0, 1000)])), (gain: -20, env: (0.001, 0.0, 3.0), noise: (band: [(0, 1000)])),
            ])])"#
        );
        let r = Recipe::deserialize_ron(&text).unwrap();
        render(&r.sounds[0], 0).unwrap()
    }

    #[test]
    fn a_tail_ends_where_nobody_hears_it() {
        let (short, long) = (burst("q.fire", ""), burst("q.fire", "whole: true,"));
        assert!(short.len() * 10 < long.len() * 8, "{} of {}", short.len(), long.len());
        // What is left is the same sound, but for the last tenth of a second.
        let same = short.len() - samples(0.1);
        assert_eq!(short.l[..same], long.l[..same]);
        assert!(short.l.last().unwrap().abs() < 1e-4, "it ends in silence");
        let lost = &long.l[same..];
        let quiet = (lost.iter().map(|x| x * x).sum::<f32>() / lost.len() as f32).sqrt();
        assert!(quiet < loudest(&long) * db(-26.0), "{quiet}");
    }

    fn loudest(b: &Buf) -> f32 {
        b.l.chunks(samples(0.1))
            .map(|c| (c.iter().map(|x| x * x).sum::<f32>() / c.len() as f32).sqrt())
            .fold(0.0, f32::max)
    }

    #[test]
    fn ultimates_and_a_matchs_moments_ring_out() {
        let long = burst("q.fire", "whole: true,").len();
        for event in ["r.fire", "r2.detonate", "match.victory", "structure.fall"] {
            assert_eq!(burst(event, "").len(), long, "{event}");
        }
        assert!(burst("rampart.rise", "").len() < long);
    }
}
