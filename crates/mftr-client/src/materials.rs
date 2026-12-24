//! The world's painted materials (15 §3.1, 29 W1): grass, dirt, paving, rock and water as
//! tileable textures, painted here when the client starts instead of being worked out per pixel.
//! Nothing ships: like the noise ([`crate::noise`]) they're made at load, from strokes and stones.
//!
//! They hold **tone, not color**: the season's palette colors them in the shader, so one set of
//! paintings serves every season. The light is painted in, as a hand-painted game texture's is:
//! from the sun's side ([`LIGHT`], the lower left of the screen), and for the camera that never
//! turns, so blades of grass stand *up the screen*.
//!
//! Each layer of the array is [`SIZE`]² RGBA texels:
//!
//! | Layer | R | G | B | A |
//! |---|---|---|---|---|
//! | [`GRASS`] | tone, root to lit tip | clover and seed heads | openness (0 between tufts) | height |
//! | [`DIRT`] | tone | embedded stones | openness | height |
//! | [`PAVING`] | tone | the slab's id | openness (0 in the joints) | height |
//! | [`ROCK`] | tone | moss would grow here | openness (0 in the cracks) | height |
//! | [`WATER`] | foam's lace | caustics' net | ripple slope x | ripple slope y |
//! | [`SNOW`] | tone | glints | openness | height |
//! | [`LEAVES`] | a broadleaf crown's tone | a conifer's | the crown's openness | the conifer's |
//!
//! [`macro_noise`] is four independent fBms in one RGBA texture: one fetch where the shaders took
//! sixteen.

/// Texels along each side of a layer.
pub const SIZE: usize = 1024;
pub const GRASS: usize = 0;
pub const DIRT: usize = 1;
pub const PAVING: usize = 2;
pub const ROCK: usize = 3;
pub const WATER: usize = 4;
pub const SNOW: usize = 5;
pub const LEAVES: usize = 6;
pub const LAYERS: usize = 7;
/// Texels along each side of [`macro_noise`].
pub const MACRO_SIZE: usize = 512;
/// Lattice cells of [`macro_noise`]'s first octave across the texture.
pub const MACRO_CELLS: usize = 16;

/// Toward the light in the painting: x right, y down the screen, z out of the ground. The sun
/// stands at the lower left (`main.gd`).
pub const LIGHT: [f32; 3] = [-0.52, 0.42, 0.74];

const N: i32 = SIZE as i32;

/// A small deterministic generator over the shaders' own hash.
struct Rng(u32, u32);

impl Rng {
    fn new(seed: u32) -> Rng {
        Rng(seed, 1)
    }
    fn unit(&mut self) -> f32 {
        self.1 = self.1.wrapping_add(1);
        (pcg2d(self.0, self.1).0 >> 8) as f32 / 16_777_216.0
    }
    fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.unit()
    }
}

fn hash(i: i32, j: i32, seed: u32) -> f32 {
    (pcg2d((i as u32).wrapping_add(seed.wrapping_mul(7919)), j as u32).0 >> 8) as f32 / 16_777_215.0
}

fn smooth(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// The shader's 2D PCG hash (`w_pcg2d`): u32 arithmetic wrapping as the GPU's does.
fn pcg2d(x: u32, y: u32) -> (u32, u32) {
    let mut x = x.wrapping_mul(1664525).wrapping_add(1013904223);
    let mut y = y.wrapping_mul(1664525).wrapping_add(1013904223);
    x = x.wrapping_add(y.wrapping_mul(1664525));
    y = y.wrapping_add(x.wrapping_mul(1664525));
    x ^= x >> 16;
    y ^= y >> 16;
    x = x.wrapping_add(y.wrapping_mul(1664525));
    y = y.wrapping_add(x.wrapping_mul(1664525));
    x ^= x >> 16;
    y ^= y >> 16;
    (x, y)
}

/// Smooth value noise over a lattice that repeats every `cells`; `x` and `y` in cells.
fn value(x: f32, y: f32, cells: i32, seed: u32) -> f32 {
    let (i, j) = (x.floor(), y.floor());
    let (fx, fy) = (x - i, y - j);
    let (u, v) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
    let (i, j) = (i as i32, j as i32);
    let at = |i: i32, j: i32| hash(i.rem_euclid(cells), j.rem_euclid(cells), seed);
    mix(mix(at(i, j), at(i + 1, j), u), mix(at(i, j + 1), at(i + 1, j + 1), u), v)
}

/// fBm that tiles over the unit square: `cells` lattice cells across in the first octave. About
/// 0..1, its mean 0.5.
fn fbm(u: f32, v: f32, cells: i32, octaves: u32, seed: u32) -> f32 {
    let (mut sum, mut amp, mut total, mut c) = (0.0, 0.5, 0.0, cells);
    for o in 0..octaves {
        sum += amp * value(u * c as f32, v * c as f32, c, seed + o * 31);
        total += amp;
        amp *= 0.5;
        c *= 2;
    }
    sum / total
}

/// One layer while it's painted: four planes that wrap at their edges.
struct Canvas {
    tone: Vec<f32>,
    mask: Vec<f32>,
    height: Vec<f32>,
}

impl Canvas {
    fn new() -> Canvas {
        let n = SIZE * SIZE;
        Canvas { tone: vec![0.0; n], mask: vec![0.0; n], height: vec![0.0; n] }
    }

    fn index(x: i32, y: i32) -> usize {
        (y.rem_euclid(N) * N + x.rem_euclid(N)) as usize
    }

    /// Paint every texel over what's there, a band of rows to each of a few threads: `f(u, v, was)`
    /// gives the new [tone, mask, height].
    fn each(&mut self, f: impl Fn(f32, f32, [f32; 3]) -> [f32; 3] + Sync) {
        const BANDS: usize = 4;
        let band = SIZE * SIZE / BANDS;
        let f = &f;
        std::thread::scope(|s| {
            let planes = self.tone.chunks_mut(band).zip(self.mask.chunks_mut(band)).zip(self.height.chunks_mut(band));
            for (b, ((tone, mask), height)) in planes.enumerate() {
                s.spawn(move || {
                    for i in 0..band {
                        let at = b * band + i;
                        let u = ((at % SIZE) as f32 + 0.5) / SIZE as f32;
                        let v = ((at / SIZE) as f32 + 0.5) / SIZE as f32;
                        [tone[i], mask[i], height[i]] = f(u, v, [tone[i], mask[i], height[i]]);
                    }
                });
            }
        });
    }

    /// Every texel within `r` of (`cx`, `cy`), wrapping, as (index, offset x, offset y).
    fn around(cx: f32, cy: f32, r: f32, f: impl FnMut(usize, f32, f32)) {
        Canvas::rows(cx, cy, r, i32::MIN, i32::MAX, f);
    }

    /// The same, wrapping only from side to side: past the top and the bottom is clipped.
    fn clipped(cx: f32, cy: f32, r: f32, f: impl FnMut(usize, f32, f32)) {
        Canvas::rows(cx, cy, r, 0, N - 1, f);
    }

    fn rows(cx: f32, cy: f32, r: f32, top: i32, bottom: i32, mut f: impl FnMut(usize, f32, f32)) {
        let (x0, x1) = ((cx - r).floor() as i32, (cx + r).ceil() as i32);
        let (y0, y1) = (((cy - r).floor() as i32).max(top), ((cy + r).ceil() as i32).min(bottom));
        for y in y0..=y1 {
            for x in x0..=x1 {
                f(Canvas::index(x, y), x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
            }
        }
    }

    /// Light the height from [`LIGHT`]: `strength` times how much each slope faces it.
    fn light(&mut self, relief: f32, strength: f32) {
        let mut add = vec![0.0f32; SIZE * SIZE];
        for y in 0..N {
            for x in 0..N {
                let h = |dx, dy| self.height[Canvas::index(x + dx, y + dy)];
                let gx = (h(1, 0) - h(-1, 0)) * relief;
                let gy = (h(0, 1) - h(0, -1)) * relief;
                let len = (gx * gx + gy * gy + 1.0).sqrt();
                let facing = (-gx * LIGHT[0] - gy * LIGHT[1] + LIGHT[2]) / len;
                add[Canvas::index(x, y)] = (facing - LIGHT[2]) * strength;
            }
        }
        for (t, a) in self.tone.iter_mut().zip(add) {
            *t += a;
        }
    }

    /// How open each texel is: 1 on what stands proud of its surroundings, 0 deep between.
    fn openness(&self, radius: usize, depth: f32) -> Vec<f32> {
        let blurred = blur(&blur(&self.height, radius), radius);
        self.height.iter().zip(blurred).map(|(h, b)| (1.0 + (h - b) * depth).clamp(0.0, 1.0)).collect()
    }

    fn pack(&self, open: &[f32]) -> Vec<u8> {
        let mut out = Vec::with_capacity(SIZE * SIZE * 4);
        for (i, o) in open.iter().enumerate() {
            out.extend([byte(self.tone[i]), byte(self.mask[i]), byte(*o), byte(self.height[i])]);
        }
        out
    }
}

fn byte(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// A wrapping box blur of `r` texels each way.
fn blur(src: &[f32], r: usize) -> Vec<f32> {
    let k = 1.0 / (2 * r + 1) as f32;
    let pass = |src: &[f32], step: usize, stride: usize| {
        let mut out = vec![0.0f32; src.len()];
        for line in 0..SIZE {
            let at = |i: usize| src[line * stride + (i % SIZE) * step];
            let mut sum: f32 = (0..=2 * r).map(|i| at(i + SIZE - r)).sum();
            for i in 0..SIZE {
                out[line * stride + i * step] = sum * k;
                sum += at(i + r + 1) - at(i + SIZE - r);
            }
        }
        out
    };
    let rows = pass(src, 1, SIZE);
    pass(&rows, SIZE, 1)
}

/// Every layer, in order, each RGBA8 of [`SIZE`]². Painted on a thread each.
pub fn layers() -> Vec<Vec<u8>> {
    let painters: [fn() -> Vec<u8>; LAYERS] = [grass, dirt, paving, rock, water, snow, leaves];
    std::thread::scope(|s| {
        let running: Vec<_> = painters.iter().map(|p| s.spawn(p)).collect();
        running.into_iter().map(|t| t.join().expect("painting a material")).collect()
    })
}

/// A meadow: tufts of blades fanning up the screen, painted from the far side to the near so
/// they overlap as standing grass does; dark at the roots, lit at the tips.
fn grass() -> Vec<u8> {
    let mut c = Canvas::new();
    c.each(|u, v, _| [0.22 + 0.12 * fbm(u, v, 12, 4, 3), 0.0, 0.05]);
    // Tufts on a jittered grid, so the meadow is covered evenly without looking planted. Rows go
    // on past the top and the bottom (the same tufts as on the other side, clipped), so what
    // overlaps what is right across the seam too.
    let across: i32 = 70;
    let step = SIZE as f32 / across as f32;
    for row in -4..across + 5 {
        for col in 0..across {
            let mut rng = Rng::new(101 + (row.rem_euclid(across) * across + col) as u32);
            let x = (col as f32 + rng.unit()) * step;
            let y = (row as f32 + rng.unit()) * step;
            let (u, v) = (x / SIZE as f32, y.rem_euclid(SIZE as f32) / SIZE as f32);
            let clump = fbm(u, v, 7, 3, 17);
            let lush = smooth(0.32, 0.68, clump);
            let blades = 4 + (rng.unit() * 4.0) as i32;
            let tone = 0.46 + 0.16 * (clump - 0.5) + rng.range(-0.06, 0.06);
            let lean = (fbm(u, v, 5, 2, 29) - 0.5) * 1.5;
            for b in 0..blades {
                let fan = (b as f32 + 0.5) / blades as f32 - 0.5;
                let len = rng.range(21.0, 38.0) * mix(0.75, 1.3, lush);
                let angle = lean + fan * 1.8 + rng.range(-0.15, 0.15);
                let bend = angle * 0.7 + rng.range(-0.2, 0.2);
                blade(&mut c, x + fan * 9.0, y, len, angle, bend, rng.range(2.1, 3.4), tone + rng.range(-0.05, 0.06));
            }
            // Here and there a seed head or a clover leaf, for the season's flowers.
            if rng.unit() < 0.05 * lush {
                let (hx, hy) = (x + rng.range(-6.0, 6.0), y - rng.range(16.0, 28.0));
                Canvas::clipped(hx, hy, 5.0, |i, dx, dy| {
                    let k = 1.0 - smooth(2.2, 3.6, (dx * dx + dy * dy).sqrt());
                    c.mask[i] = c.mask[i].max(k);
                    c.tone[i] = mix(c.tone[i], 0.8, k * 0.6);
                });
            }
        }
    }
    let open = c.openness(9, 1.1);
    c.pack(&open)
}

/// One blade from its root at (`x`, `y`): `len` texels, leaving at `angle` from straight up and
/// curving by `bend`, `width` at its root.
#[allow(clippy::too_many_arguments)]
fn blade(c: &mut Canvas, x: f32, y: f32, len: f32, angle: f32, bend: f32, width: f32, tone: f32) {
    let steps = (len * 1.2) as i32;
    let (mut px, mut py) = (x, y);
    for s in 0..=steps {
        let t = s as f32 / steps as f32;
        let a = angle + bend * t * t;
        px += a.sin() * len / steps as f32;
        py -= a.cos() * len / steps as f32;
        let r = width * (1.0 - t * t * 0.85);
        // Dark at the root, lit at the tip, and a lighter edge toward the light.
        let shade = tone * mix(0.62, 1.28, t.powf(0.8));
        Canvas::clipped(px, py, r + 1.0, |i, dx, dy| {
            let k = 1.0 - smooth(r - 0.6, r + 0.6, (dx * dx + dy * dy).sqrt());
            if k > 0.0 {
                let side = 1.0 - 0.16 * (dx / r).clamp(-1.0, 1.0);
                c.tone[i] = mix(c.tone[i], shade * side, k);
                c.height[i] = mix(c.height[i], 0.1 + 0.75 * t, k);
                c.mask[i] *= 1.0 - k;
            }
        });
    }
}

/// Foliage as the camera sees it, two in one layer: leaves shingled down a crown, and a conifer's
/// needles hanging in sprays. The upper lies over the lower, dark at the stem and lit at the tip.
fn leaves() -> Vec<u8> {
    let (mut c, mut needles) = (Canvas::new(), Canvas::new());
    c.each(|u, v, _| [0.16 + 0.1 * fbm(u, v, 16, 3, 83), 0.0, 0.0]);
    needles.each(|u, v, _| [0.2 + 0.1 * fbm(u, v, 16, 3, 89), 0.0, 0.0]);
    let across: i32 = 64;
    let step = SIZE as f32 / across as f32;
    for row in (-3..across + 4).rev() {
        for col in 0..across {
            let mut rng = Rng::new(9001 + (row.rem_euclid(across) * across + col) as u32);
            for _ in 0..3 {
                let x = (col as f32 + rng.unit()) * step;
                let y = (row as f32 + rng.unit()) * step;
                let (u, v) = (x / SIZE as f32, y.rem_euclid(SIZE as f32) / SIZE as f32);
                let tone = 0.5 + 0.34 * (fbm(u, v, 9, 3, 97) - 0.5) + rng.range(-0.09, 0.09);
                leaf(&mut c, x, y, rng.range(15.0, 25.0), rng.range(-1.25, 1.25), tone);
            }
            let x = (col as f32 + rng.unit()) * step;
            let y = (row as f32 + rng.unit()) * step;
            let (u, v) = (x / SIZE as f32, y.rem_euclid(SIZE as f32) / SIZE as f32);
            let tone = 0.48 + 0.3 * (fbm(u, v, 8, 3, 101) - 0.5) + rng.range(-0.05, 0.05);
            let lean = rng.range(-0.5, 0.5);
            for k in 0..7 {
                let fan = k as f32 / 6.0 - 0.5;
                let angle = std::f32::consts::PI + lean + fan * 1.9;
                blade(
                    &mut needles,
                    x,
                    y,
                    rng.range(13.0, 24.0) * (1.1 - fan.abs()),
                    angle,
                    -fan * 0.7,
                    1.7,
                    tone + rng.range(-0.06, 0.06),
                );
            }
        }
    }
    c.mask = std::mem::take(&mut needles.tone);
    let open = c.openness(8, 1.0);
    c.height = needles.openness(8, 1.0);
    c.pack(&open)
}

/// One leaf hanging from (`x`, `y`): `len` texels, `angle` from straight down; pointed, folded
/// along its rib so one half takes the light.
fn leaf(c: &mut Canvas, x: f32, y: f32, len: f32, angle: f32, tone: f32) {
    let (s, co) = angle.sin_cos();
    let (mx, my) = (x + s * len * 0.5, y + co * len * 0.5);
    let wide = len * 0.3;
    let lit = if co * LIGHT[0] - s * LIGHT[1] > 0.0 { 1.0 } else { -1.0 };
    Canvas::clipped(mx, my, len * 0.55, |i, dx, dy| {
        let t = (dx * s + dy * co) / len + 0.5;
        let w = dx * co - dy * s;
        if !(0.0..=1.0).contains(&t) {
            return;
        }
        let reach = wide * (t * std::f32::consts::PI).sin().max(0.0).powf(0.75) * mix(1.15, 0.85, t);
        let k = 1.0 - smooth(reach - 1.0, reach + 0.3, w.abs());
        if k <= 0.0 {
            return;
        }
        let half = if w * lit > 0.0 { 1.12 } else { 0.88 };
        let rib = 1.0 + 0.14 * (1.0 - smooth(0.4, 1.4, w.abs()));
        c.tone[i] = mix(c.tone[i], tone * mix(0.58, 1.3, t.powf(0.8)) * half * rib, k);
        c.height[i] = mix(c.height[i], 0.15 + 0.7 * t, k);
    });
}

/// Trodden earth: broad dabs of a dry brush over soft hollows, hairline cracks where it dried,
/// and stones of every size bedded in it, in drifts.
fn dirt() -> Vec<u8> {
    let mut c = Canvas::new();
    c.each(|u, v, _| {
        let broad = fbm(u, v, 5, 4, 41);
        let fine = fbm(u, v, 48, 3, 43);
        let h = 0.26 + 0.34 * (broad - 0.5) + 0.09 * (fine - 0.5);
        [0.5 + 0.3 * (broad - 0.5) + 0.14 * (fine - 0.5), 0.0, h]
    });
    let mut rng = Rng::new(202);
    // The brush: flat dabs a little lighter or darker than what's under them, laid the way the
    // ground lies.
    for _ in 0..2600 {
        let (x, y) = (rng.unit() * SIZE as f32, rng.unit() * SIZE as f32);
        let (u, v) = (x / SIZE as f32, y / SIZE as f32);
        let turn = fbm(u, v, 4, 2, 47) * 6.0 + rng.range(-0.4, 0.4);
        let (len, wide) = (rng.range(14.0, 46.0), rng.range(6.0, 16.0));
        let by = rng.range(-0.055, 0.055);
        let (s, co) = turn.sin_cos();
        let bristle = rng.unit() * 40.0;
        Canvas::around(x, y, len, |i, dx, dy| {
            let along = (dx * co + dy * s) / len;
            let across = (dy * co - dx * s) / wide;
            if across.abs() > 1.0 || along.abs() > 1.0 {
                return;
            }
            let hair = 0.86 + 0.14 * (across * 9.0 + bristle).sin();
            let k = (1.0 - smooth(0.55, 1.0, along.abs())) * (1.0 - smooth(0.75, 1.0, across.abs())) * hair;
            c.tone[i] += by * k;
            c.height[i] += by * k * 0.25;
        });
    }
    // Boot prints pressed in, a stride apart, going wherever they went; worn to a hint.
    for _ in 0..34 {
        let (mut x, mut y) = (rng.unit() * SIZE as f32, rng.unit() * SIZE as f32);
        let mut way = rng.unit() * std::f32::consts::TAU;
        let deep = rng.range(0.05, 0.1);
        for k in 0..6 + (rng.unit() * 5.0) as i32 {
            way += rng.range(-0.2, 0.2);
            let (s, co) = way.sin_cos();
            (x, y) = (x + co * 44.0, y + s * 44.0);
            let off = if k % 2 == 0 { 11.0 } else { -11.0 };
            print(&mut c, x - s * off, y + co * off, way, deep * rng.range(0.5, 1.0));
        }
    }
    // Cracks: the edges of big cells, only in the few places the ground dried out, wandering,
    // and broken off here and there.
    let cells = Cells::new(9, 9, 53, 0.85);
    c.each(|u, v, [tone, mask, height]| {
        let dry = smooth(0.6, 0.7, fbm(u, v, 4, 3, 59)) * smooth(0.4, 0.56, fbm(u, v, 26, 2, 73));
        if dry <= 0.0 {
            return [tone, mask, height];
        }
        let wu = u + (fbm(u, v, 20, 3, 61) - 0.5) * 0.035;
        let wv = v + (fbm(u, v, 20, 3, 67) - 0.5) * 0.035;
        let k = (1.0 - smooth(0.8, 2.8, cells.at(wu, wv).edge * SIZE as f32)) * dry;
        [tone - 0.15 * k, mask, height - 0.1 * k]
    });
    c.light(9.0, 0.34);
    // Stones: many grains, few cobbles, in drifts.
    for k in 0..1150 {
        let (x, y) = (rng.unit() * SIZE as f32, rng.unit() * SIZE as f32);
        let drift = smooth(0.46, 0.7, fbm(x / SIZE as f32, y / SIZE as f32, 6, 3, 71));
        if rng.unit() > 0.1 + 0.9 * drift {
            continue;
        }
        let big = rng.unit().powf(5.0);
        let r = if k % 3 == 0 { rng.range(1.5, 3.0) } else { 2.5 + 11.0 * big };
        stone(&mut c, &mut rng, x, y, r);
    }
    let open = c.openness(6, 2.4);
    c.pack(&open)
}

/// One boot print: a sole and a heel sunk `deep`, a crumb of earth pushed up round them.
fn print(c: &mut Canvas, x: f32, y: f32, way: f32, deep: f32) {
    let (s, co) = way.sin_cos();
    for (at, long, wide) in [(6.0, 11.0, 7.0), (-10.0, 6.0, 5.5)] {
        Canvas::around(x + co * at, y + s * at, long * 1.6, |i, dx, dy| {
            let d = ((dx * co + dy * s) / long).hypot((dy * co - dx * s) / wide);
            let sunk = 1.0 - smooth(0.8, 1.02, d);
            let rim = smooth(0.9, 1.08, d) * (1.0 - smooth(1.1, 1.45, d));
            c.tone[i] += deep * (0.45 * rim - 0.7 * sunk);
            c.height[i] += deep * (0.5 * rim - sunk);
        });
    }
}

/// A stone of radius about `r`, half buried: a chipped outline, a flat worn top, a lit shoulder
/// and the shadow it drops away from the light.
fn stone(c: &mut Canvas, rng: &mut Rng, x: f32, y: f32, r: f32) {
    let sides = 5 + (rng.unit() * 4.0) as usize;
    let turn = rng.unit() * std::f32::consts::TAU;
    let squash = rng.range(0.55, 1.0);
    let (ts, tc) = turn.sin_cos();
    let reach: Vec<f32> = (0..sides).map(|_| rng.range(0.7, 1.08)).collect();
    let tone = rng.range(0.42, 0.62);
    // How far (dx, dy) is out from the middle: 1 on the outline.
    let out = |dx: f32, dy: f32| {
        let (a, b) = (dx * tc + dy * ts, (dy * tc - dx * ts) / squash);
        let mut m = 0.0f32;
        for (k, reach) in reach.iter().enumerate() {
            let (s, co) = (k as f32 / sides as f32 * std::f32::consts::TAU).sin_cos();
            m = m.max((a * co + b * s) / (r * reach * 0.88));
        }
        m
    };
    // Its shadow and the dirt banked round it.
    Canvas::around(x - LIGHT[0] * r * 0.55, y - LIGHT[1] * r * 0.55, r * 1.5 + 2.0, |i, dx, dy| {
        let k = 1.0 - smooth(0.7, 1.35, out(dx, dy));
        c.tone[i] *= 1.0 - 0.42 * k;
    });
    let base = c.height[Canvas::index(x as i32, y as i32)];
    let soft = (1.2 / r).min(0.5);
    Canvas::around(x, y, r * 1.3 + 1.0, |i, dx, dy| {
        let d = out(dx, dy);
        let k = 1.0 - smooth(1.0 - soft, 1.0 + soft * 0.4, d);
        if k <= 0.0 {
            return;
        }
        // The shoulder's slope faces out; the top is flat.
        let shoulder = smooth(0.45, 1.0, d);
        let len = (dx * dx + dy * dy).sqrt().max(0.01);
        let facing = (dx * LIGHT[0] + dy * LIGHT[1]) / len;
        let t = tone + 0.1 + shoulder * facing * 0.42;
        c.tone[i] = mix(c.tone[i], t, k);
        c.mask[i] = mix(c.mask[i], 1.0, k);
        c.height[i] = mix(c.height[i], (base + 0.18 + 0.2 * (r / 13.0) * (1.0 - shoulder)).min(1.0), k);
    });
}

/// Points on a jittered grid that wraps, for cells of any shape.
struct Cells {
    nx: i32,
    ny: i32,
    /// Each point's place (0..1 across the texture), and its weight: heavier cells grow.
    points: Vec<(f32, f32, f32, u32)>,
}

struct Cell {
    /// Distance to the nearest edge between two cells (0..1 across the texture).
    edge: f32,
    id: u32,
    /// From the cell's point.
    dx: f32,
    dy: f32,
}

impl Cells {
    fn new(nx: i32, ny: i32, seed: u32, jitter: f32) -> Cells {
        let mut points = Vec::new();
        for j in 0..ny {
            for i in 0..nx {
                // Every other row set over by half, as masonry is.
                let shift = if j % 2 == 0 { 0.25 } else { 0.75 };
                let x = (i as f32 + shift + (hash(i, j, seed) - 0.5) * jitter) / nx as f32;
                let y = (j as f32 + 0.5 + (hash(i, j, seed + 1) - 0.5) * jitter) / ny as f32;
                points.push((x, y, hash(i, j, seed + 2), pcg2d(i as u32 + seed, j as u32).1));
            }
        }
        Cells { nx, ny, points }
    }

    fn at(&self, u: f32, v: f32) -> Cell {
        // Distances with both axes scaled to cells, so stretched cells stay straight-sided.
        let (sx, sy) = (self.nx as f32, self.ny as f32);
        let (ci, cj) = ((u * sx).floor() as i32, (v * sy).floor() as i32);
        let mut best = (f32::MAX, 0.0, 0.0, 0u32, 0.0);
        let mut near = [(0.0f32, 0.0f32, 0.0f32); 25];
        let mut n = 0;
        for j in cj - 2..=cj + 2 {
            for i in ci - 2..=ci + 2 {
                let (wi, wj) = (i.rem_euclid(self.nx), j.rem_euclid(self.ny));
                let p = self.points[(wj * self.nx + wi) as usize];
                let dx = (p.0 + ((i - wi) / self.nx) as f32 - u) * sx;
                let dy = (p.1 + ((j - wj) / self.ny) as f32 - v) * sy;
                let w = p.2 * 0.22;
                let d = dx * dx + dy * dy - w;
                near[n] = (dx, dy, w);
                n += 1;
                if d < best.0 {
                    best = (d, dx, dy, p.3, w);
                }
            }
        }
        // To the nearest edge: the (weighted) bisector with each neighbour.
        let mut edge = f32::MAX;
        for &(dx, dy, w) in &near[..n] {
            let (ex, ey) = (dx - best.1, dy - best.2);
            let len2 = ex * ex + ey * ey;
            if len2 > 1e-6 {
                let other = dx * dx + dy * dy - w;
                edge = edge.min((other - best.0) / (2.0 * len2.sqrt()));
            }
        }
        Cell { edge: edge / sx.max(sy), id: best.3, dx: -best.1, dy: -best.2 }
    }
}

/// Flagstones: big worn slabs, each its own tone and tilt, chipped at the rims, lit along the
/// edges that face the light, with dark sunken joints.
fn paving() -> Vec<u8> {
    let mut c = Canvas::new();
    let cells = Cells::new(9, 9, 83, 0.62);
    c.each(|u, v, _| {
        let wu = u + (fbm(u, v, 10, 2, 89) - 0.5) * 0.02;
        let wv = v + (fbm(u, v, 10, 2, 97) - 0.5) * 0.02;
        let cell = cells.at(wu, wv);
        let id = (cell.id >> 8) as f32 / 16_777_215.0;
        let chips = (fbm(u, v, 40, 3, 101) - 0.5) * 9.0;
        // Joints wide here and tight there, the rims broken where the frost got in.
        let joint = 0.6 + 3.0 * smooth(0.3, 0.75, fbm(u, v, 11, 2, 109));
        let e = cell.edge * SIZE as f32 + chips.min(0.0) - joint;
        let top = smooth(0.0, 6.0, e);
        // A tilt of its own, and a surface pitted by weather.
        let a = id * std::f32::consts::TAU;
        let tilt = (cell.dx * a.cos() + cell.dy * a.sin()) * 0.05;
        let pits = fbm(u, v, 64, 3, 103);
        let worn = fbm(u, v, 14, 3, 107);
        let height = top * (0.62 + tilt + 0.1 * (worn - 0.5) - 0.12 * smooth(0.6, 0.75, pits));
        let slab = 0.53 + 0.24 * (((cell.id & 255) as f32 / 255.0) - 0.5);
        let grit = 0.13 + 0.16 * fbm(u, v, 90, 2, 113);
        // Worn pale in the middle, grimy toward the rim.
        let wear = 0.1 * smooth(4.0, 34.0, e) - 0.06;
        let tone = mix(grit, slab + wear + 0.2 * (worn - 0.5) + 0.12 * (pits - 0.5), top);
        [tone, id, height]
    });
    // Hairline cracks across a few slabs.
    let mut rng = Rng::new(303);
    for _ in 0..34 {
        let (mut x, mut y) = (rng.unit() * SIZE as f32, rng.unit() * SIZE as f32);
        let mut a = rng.unit() * std::f32::consts::TAU;
        for _ in 0..(rng.range(30.0, 90.0) as i32) {
            a += rng.range(-0.35, 0.35);
            x += a.cos() * 1.5;
            y += a.sin() * 1.5;
            Canvas::around(x, y, 1.6, |i, dx, dy| {
                let k = 1.0 - smooth(0.4, 1.5, (dx * dx + dy * dy).sqrt());
                c.tone[i] -= 0.12 * k;
                c.height[i] -= 0.05 * k;
            });
        }
    }
    c.light(5.0, 0.3);
    let open = c.openness(7, 1.6);
    c.pack(&open)
}

/// A cliff's face: blocks split along level beds, each a few flat facets, lit on top and dark
/// underneath. Up in the texture is up the cliff.
fn rock() -> Vec<u8> {
    let mut c = Canvas::new();
    let beds = Cells::new(7, 14, 131, 0.7);
    let facets = Cells::new(17, 26, 137, 0.9);
    c.each(|u, v, _| {
        let wu = u + (fbm(u, v, 8, 3, 139) - 0.5) * 0.05;
        let wv = v + (fbm(u, v, 8, 3, 149) - 0.5) * 0.04;
        let bed = beds.at(wu, wv);
        let facet = facets.at(wu, wv);
        let id = (bed.id & 255) as f32 / 255.0;
        let fid = (facet.id & 255) as f32 / 255.0;
        let e = bed.edge * SIZE as f32 - 3.5 * smooth(0.35, 0.7, fbm(u, v, 13, 2, 163));
        let body = smooth(0.0, 6.0, e);
        let slope = |id: u32, dx: f32, dy: f32, k: f32| {
            let a = (id >> 16) as f32 / 65535.0 * std::f32::consts::TAU;
            (dx * a.cos() + dy * a.sin()) * k
        };
        let h = 0.5
            + 0.22 * (id - 0.5)
            + slope(facet.id, facet.dx, facet.dy, 0.16)
            + slope(bed.id, bed.dx, bed.dy, 0.1)
            + 0.08 * (fbm(u, v, 40, 3, 151) - 0.5);
        let height = h * (0.35 + 0.65 * body);
        let tone = mix(
            0.18,
            0.49 + 0.22 * (id - 0.5) + 0.1 * (fid - 0.5) + 0.2 * (fbm(u, v, 24, 3, 157) - 0.5) - 0.3 * bed.dy,
            body,
        );
        // Moss takes the tops of the blocks.
        [tone, smooth(0.1, 0.45, -bed.dy) * body, height]
    });
    // Lit from above as well as from the side: a cliff's ledges catch the sky.
    c.light(7.0, 0.42);
    let open = c.openness(8, 2.0);
    c.pack(&open)
}

/// Settled snow: soft drifts with an edge the wind cut, dimples, and glints here and there.
fn snow() -> Vec<u8> {
    let mut c = Canvas::new();
    let mut rng = Rng::new(404);
    c.each(|u, v, _| {
        let bend = (fbm(u, v, 4, 2, 233) - 0.5) * 0.12;
        let drift = fbm(u + bend, v * 1.0 + bend, 6, 3, 239);
        // Ridges: a fold in the noise, steep on one side.
        let ridge = 1.0 - (2.0 * fbm(u + bend, v - bend, 5, 2, 241) - 1.0).abs();
        let h = 0.35 + 0.35 * (drift - 0.5) + 0.2 * smooth(0.55, 1.0, ridge) + 0.05 * (fbm(u, v, 40, 3, 251) - 0.5);
        [0.52 + 0.1 * (drift - 0.5), 0.0, h]
    });
    for _ in 0..70 {
        let (x, y) = (rng.unit() * SIZE as f32, rng.unit() * SIZE as f32);
        let r = rng.range(10.0, 26.0);
        Canvas::around(x, y, r, |i, dx, dy| {
            let k = 1.0 - smooth(0.2, 1.0, (dx * dx + dy * dy).sqrt() / r);
            c.height[i] -= 0.03 * k;
        });
    }
    c.light(24.0, 0.5);
    for _ in 0..900 {
        let i = Canvas::index((rng.unit() * SIZE as f32) as i32, (rng.unit() * SIZE as f32) as i32);
        c.mask[i] = rng.range(0.5, 1.0);
    }
    let open = c.openness(12, 2.0);
    c.pack(&open)
}

/// Water's figures: the lace foam breaks into, the net of light on the bed, and the slopes of
/// small ripples.
fn water() -> Vec<u8> {
    let lace = Cells::new(15, 15, 163, 0.95);
    let holes = Cells::new(34, 34, 167, 0.95);
    let net = Cells::new(12, 12, 173, 0.95);
    let net2 = Cells::new(17, 17, 179, 0.95);
    // The planes hold the foam, the light and the ripples' height here.
    let mut c = Canvas::new();
    c.each(|u, v, _| {
        let wu = u + (fbm(u, v, 9, 3, 181) - 0.5) * 0.09;
        let wv = v + (fbm(u, v, 9, 3, 191) - 0.5) * 0.09;
        let web = 1.0 - smooth(0.0, 0.016, lace.at(wu, wv).edge);
        let fine = 1.0 - smooth(0.0, 0.007, holes.at(wu, wv).edge);
        let foam = (web * 0.8 + fine * 0.42 + 0.35 * (fbm(u, v, 12, 3, 193) - 0.5)).clamp(0.0, 1.0);
        let a = 1.0 - smooth(0.0, 0.03, net.at(wu, wv).edge);
        let b = 1.0 - smooth(0.0, 0.022, net2.at(wv, wu).edge);
        let light = (a * a * 0.62 + b * b * 0.45).clamp(0.0, 1.0);
        let ripple = fbm(u + 0.02 * (v * std::f32::consts::TAU * 3.0).sin(), v, 14, 4, 197);
        [foam, light, ripple]
    });
    let foam = blur(&c.tone, 1);
    let light = blur(&c.mask, 2);
    let ripple = c.height;
    let ripple = blur(&ripple, 2);
    let mut out = Vec::with_capacity(SIZE * SIZE * 4);
    for y in 0..N {
        for x in 0..N {
            let i = Canvas::index(x, y);
            let h = |dx, dy| ripple[Canvas::index(x + dx, y + dy)];
            let slope = |d: f32| byte(0.5 + d * 11.0);
            out.extend([byte(foam[i]), byte(light[i]), slope(h(2, 0) - h(-2, 0)), slope(h(0, 2) - h(0, -2))]);
        }
    }
    out
}

/// Four independent fBms (five octaves, [`MACRO_CELLS`] cells across), each stretched to fill
/// 0..1 with its mean at 0.5: RGBA8, [`MACRO_SIZE`]² texels, tiling.
pub fn macro_noise() -> Vec<u8> {
    let n = MACRO_SIZE;
    let channels: Vec<Vec<f32>> = std::thread::scope(|s| {
        let running: Vec<_> = (0..4u32)
            .map(|k| {
                s.spawn(move || {
                    let at = |x: usize, y: usize| {
                        let (u, v) = ((x as f32 + 0.5) / n as f32, (y as f32 + 0.5) / n as f32);
                        // Bent by another noise, so no lattice shows.
                        let bend = |seed| (fbm(u, v, 8, 2, seed) - 0.5) * 0.09;
                        fbm(u + bend(211 + k), v + bend(223 + k), MACRO_CELLS as i32, 5, 227 + k * 13)
                    };
                    (0..n * n).map(|i| at(i % n, i / n)).collect::<Vec<f32>>()
                })
            })
            .collect();
        running.into_iter().map(|t| t.join().expect("the macro noise")).collect()
    });
    let mut out = vec![0u8; n * n * 4];
    for (k, ch) in channels.iter().enumerate() {
        let mean = ch.iter().sum::<f32>() / ch.len() as f32;
        let dev = (ch.iter().map(|v| (v - mean) * (v - mean)).sum::<f32>() / ch.len() as f32).sqrt();
        for (i, v) in ch.iter().enumerate() {
            out[i * 4 + k] = byte(0.5 + (v - mean) / dev * 0.21);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mean(layer: &[u8], channel: usize) -> f32 {
        let sum: u64 = layer.iter().skip(channel).step_by(4).map(|&v| v as u64).sum();
        sum as f32 / (layer.len() / 4) as f32 / 255.0
    }

    /// The mean step in tone across the seams, against the largest between two columns or rows
    /// inside (a slab's joint may run right along either).
    fn seam(layer: &[u8]) -> f32 {
        let tone = |x: usize, y: usize| layer[(y * SIZE + x) * 4] as f32;
        let across = |x: usize| (0..SIZE).map(|k| (tone(x, k) - tone((x + 1) % SIZE, k)).abs()).sum::<f32>();
        let down = |y: usize| (0..SIZE).map(|k| (tone(k, y) - tone(k, (y + 1) % SIZE)).abs()).sum::<f32>();
        let inside = |f: &dyn Fn(usize) -> f32| (0..40).map(|k| f(3 + k * 25)).fold(0.0, f32::max);
        (across(SIZE - 1) / inside(&across)).max(down(SIZE - 1) / inside(&down))
    }

    #[test]
    fn layers_tile_and_keep_their_tone_near_the_middle() {
        let layers = layers();
        assert_eq!(layers.len(), LAYERS);
        for (k, layer) in layers.iter().enumerate() {
            assert_eq!(layer.len(), SIZE * SIZE * 4, "layer {k}");
            assert!(seam(layer) < 1.2, "layer {k}: a seam of {}", seam(layer));
        }
        // The palette's middle is the tone's: a season's colors come out as they're written.
        for k in [GRASS, DIRT, PAVING, ROCK, SNOW] {
            let m = mean(&layers[k], 0);
            assert!((0.38..0.62).contains(&m), "layer {k}: mean tone {m}");
        }
    }

    #[test]
    fn the_macro_noise_fills_its_range() {
        let m = macro_noise();
        assert_eq!(m.len(), MACRO_SIZE * MACRO_SIZE * 4);
        for k in 0..4 {
            assert!((mean(&m, k) - 0.5).abs() < 0.02);
            let (lo, hi) = m.iter().skip(k).step_by(4).fold((255, 0), |(l, h), &v| (l.min(v), h.max(v)));
            assert!(lo < 20 && hi > 235, "channel {k}: {lo}..{hi}");
        }
    }
}
