//! The still world's shade (15 §7, 29 W3): what the trees, rocks, structures and cliffs keep off
//! the ground, baked once per map into one small texture the ground's and the cliffs' shaders read.
//!
//! - **R, openness:** how much sky each spot sees (255 all of it): dark under a pine, at a
//!   boulder's foot, round a turret. The Mobile renderer has no ambient occlusion of its own,
//!   and this is most of what makes things stand on the ground rather than hover over it.
//! - **G, sun:** how much of the sun's light reaches it past what stands still (255 all of it).
//!   Used where the graphics settings draw no shadows, so even the lowest preset's trees and
//!   cliffs cast one.
//!
//! One texel is [`TEXEL_M`] across, over the map and [`MARGIN_M`] past each edge.

pub const TEXEL_M: f32 = 0.16;
pub const MARGIN_M: f32 = 20.0;
/// A cliff's shadow is walked in this many steps.
const CLIFF_STEPS: usize = 8;

/// Something that stands still: where, and its shape as the light sees it.
#[derive(Clone, Copy, Debug)]
pub struct Caster {
    /// Meters, on the ground.
    pub x: f32,
    pub z: f32,
    /// Its widest half-width (m), and how high its top is over its foot.
    pub radius: f32,
    pub height: f32,
    /// How high the foot of its widest part is: 0 for a rock, the lowest boughs of a pine.
    pub crown: f32,
    /// How much light it takes: 1 stone, less for leaves and grass.
    pub dense: f32,
    /// How pointed it is: 0 a drum, 1 a cone.
    pub taper: f32,
}

pub struct Shade {
    pub width: usize,
    pub height: usize,
    /// RG8, row-major from (-[`MARGIN_M`], -[`MARGIN_M`]).
    pub rg: Vec<u8>,
}

/// Bakes the shade of `casters` and of the cliffs over a map `size_m` across. `cliff(x, z)` says
/// whether there's a cliff at a point (m); they're `cliff_m` tall. `sun` points the way the
/// light travels (y down).
pub fn bake(
    size_m: (f32, f32),
    casters: &[Caster],
    cliff: impl Fn(f32, f32) -> bool,
    cliff_m: f32,
    sun: [f32; 3],
) -> Shade {
    let w = ((size_m.0 + 2.0 * MARGIN_M) / TEXEL_M).ceil() as usize;
    let h = ((size_m.1 + 2.0 * MARGIN_M) / TEXEL_M).ceil() as usize;
    let mut open = vec![1.0f32; w * h];
    let mut lit = vec![1.0f32; w * h];
    // Where the shadow of a point one meter up falls.
    let down = (-sun[1]).max(0.2);
    let slide = (sun[0] / down, sun[2] / down);
    // Every texel within `r` of a point, with how far out it is (0..1).
    let disc = |layer: &mut [f32], x: f32, z: f32, r: f32, f: &dyn Fn(f32) -> f32| {
        let (cx, cz) = ((x + MARGIN_M) / TEXEL_M, (z + MARGIN_M) / TEXEL_M);
        let rt = r / TEXEL_M;
        let (x0, x1) = (((cx - rt).floor().max(0.0)) as usize, ((cx + rt).ceil().max(0.0) as usize).min(w));
        let (z0, z1) = (((cz - rt).floor().max(0.0)) as usize, ((cz + rt).ceil().max(0.0) as usize).min(h));
        for tz in z0..z1 {
            for tx in x0..x1 {
                let (dx, dz) = (tx as f32 + 0.5 - cx, tz as f32 + 0.5 - cz);
                let d = (dx * dx + dz * dz).sqrt() / rt.max(0.5);
                if d < 1.0 {
                    let v = &mut layer[tz * w + tx];
                    *v = v.min(f(d));
                }
            }
        }
    };
    for c in casters {
        // Occlusion: deep at the foot, and a wide faint one under a crown.
        let foot = if c.crown > 0.0 { c.radius * 0.45 } else { c.radius * 1.45 };
        disc(&mut open, c.x, c.z, foot, &|d| 1.0 - 0.62 * c.dense * (1.0 - ease(d)));
        if c.crown > 0.0 {
            disc(&mut open, c.x, c.z, c.radius * 1.5, &|d| 1.0 - 0.36 * c.dense * (1.0 - ease(d)));
        }
        // The shadow: the body's rounds from its crown to its top, each slid down the light.
        let steps =
            ((c.height * (slide.0.hypot(slide.1)) / (c.radius * 0.25).max(TEXEL_M)).ceil() as usize).clamp(3, 40);
        for s in 0..=steps {
            let t = s as f32 / steps as f32;
            let y = c.crown + (c.height - c.crown) * t;
            let r = c.radius * (1.0 - c.taper * t);
            let soft = (TEXEL_M * 1.5 / r.max(TEXEL_M)).min(0.9);
            disc(&mut lit, c.x + slide.0 * y, c.z + slide.1 * y, r + TEXEL_M, &|d| {
                1.0 - c.dense * (1.0 - smooth(1.0 - soft, 1.0, d))
            });
        }
    }
    // The cliffs' shadows: a spot below is dark if, walking up the light, it meets one.
    for tz in 0..h {
        for tx in 0..w {
            let x = (tx as f32 + 0.5) * TEXEL_M - MARGIN_M;
            let z = (tz as f32 + 0.5) * TEXEL_M - MARGIN_M;
            if x < 0.0 || z < 0.0 || x > size_m.0 || z > size_m.1 || cliff(x, z) {
                continue;
            }
            let hit = (1..=CLIFF_STEPS)
                .find(|&k| {
                    let y = cliff_m * k as f32 / CLIFF_STEPS as f32;
                    cliff(x - slide.0 * y, z - slide.1 * y)
                })
                .is_some();
            if hit {
                lit[tz * w + tx] = 0.0;
            }
        }
    }
    // Soft edges: a blur of a texel or two.
    let lit = soften(&lit, w, h);
    let mut rg = Vec::with_capacity(w * h * 2);
    for (o, l) in open.iter().zip(&lit) {
        rg.extend([(o * 255.0).round() as u8, (l * 255.0).round() as u8]);
    }
    Shade { width: w, height: h, rg }
}

fn ease(d: f32) -> f32 {
    smooth(0.15, 1.0, d)
}

fn smooth(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A 3×3 box blur (edges keep their value).
fn soften(src: &[f32], w: usize, h: usize) -> Vec<f32> {
    let mut mid = src.to_vec();
    for row in 0..h {
        for x in 1..w.saturating_sub(1) {
            let i = row * w + x;
            mid[i] = (src[i - 1] + src[i] + src[i + 1]) / 3.0;
        }
    }
    let mut out = mid.clone();
    for row in 1..h.saturating_sub(1) {
        for x in 0..w {
            let i = row * w + x;
            out[i] = (mid[i - w] + mid[i] + mid[i + w]) / 3.0;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const SUN: [f32; 3] = [0.38, -0.79, -0.48];

    fn at(s: &Shade, x: f32, z: f32) -> (u8, u8) {
        let i = ((z + MARGIN_M) / TEXEL_M) as usize * s.width + ((x + MARGIN_M) / TEXEL_M) as usize;
        (s.rg[i * 2], s.rg[i * 2 + 1])
    }

    #[test]
    fn a_tree_darkens_its_foot_and_throws_its_shadow_down_the_light() {
        let tree = Caster { x: 10.0, z: 10.0, radius: 1.2, height: 4.0, crown: 0.8, dense: 0.9, taper: 0.9 };
        let s = bake((20.0, 20.0), &[tree], |_, _| false, 1.4, SUN);
        assert_eq!(s.rg.len(), s.width * s.height * 2);
        assert_eq!(at(&s, 3.0, 3.0), (255, 255));
        assert!(at(&s, 10.0, 10.0).0 < 130);
        // Halfway up the tree, slid along the light; and nothing on the sunny side.
        let y = 2.0;
        assert!(at(&s, 10.0 + 0.38 / 0.79 * y, 10.0 - 0.48 / 0.79 * y).1 < 80);
        assert_eq!(at(&s, 10.0 - 1.8, 10.0 + 1.8).1, 255);
    }

    #[test]
    fn a_cliff_shades_the_ground_beyond_it_but_not_its_own_top() {
        let s = bake((20.0, 20.0), &[], |x, _| x < 5.0, 1.4, SUN);
        assert!(at(&s, 5.3, 10.0).1 < 60);
        assert_eq!(at(&s, 7.0, 10.0).1, 255);
        assert_eq!(at(&s, 2.0, 10.0).1, 255);
    }
}
