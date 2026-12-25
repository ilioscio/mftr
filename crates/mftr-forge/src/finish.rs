//! The finish (29 §4.8): a forged champion's last coat, painted into its vertex colors once it's
//! dressed and settled, as a miniature painter's is. Flat paint reads as plastic; this gives each
//! surface what tells the eye what it's made of, for every recipe alike and at no cost per frame:
//!
//! - **Shade** where one thing lies under or against another (under a collar, inside a hood,
//!   between the fingers), found by casting short rays from every vertex.
//! - **Edges**: what sticks out is worn lighter, on metal most; what folds in is darker.
//! - **Hems**: cloth and leather darken to a bound edge where they end.
//! - **The brush**: the tone and warmth of a color drift a little over a hand's breadth.
//!
//! The shade goes to the alpha (the shader tints it by what it falls on), the rest to the color.
//! What's finer than the vertices, folds and brush marks, is the champion shader's.

use mftr_pack::glb::{Model, Primitive};
use std::collections::{BTreeMap, HashMap};

/// How far a surface shades another (m).
const REACH: f32 = 0.3;
/// The rays start this far off the surface (m), clear of its own bends.
const LIFT: f32 = 0.006;
const RAYS: usize = 20;
/// The grid's cells (m).
const CELL: f32 = 0.05;

#[derive(Clone, Copy, PartialEq)]
enum Stuff {
    Skin,
    Cloth,
    Metal,
    Accent,
}

type V3 = [f32; 3];

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn add(a: V3, b: V3, k: f32) -> V3 {
    [a[0] + b[0] * k, a[1] + b[1] * k, a[2] + b[2] * k]
}
fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn unit(a: V3) -> V3 {
    let l = dot(a, a).sqrt();
    if l > 1e-9 { a.map(|x| x / l) } else { [0.0, 1.0, 0.0] }
}
fn smooth(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Every triangle of the model by the grid cells it touches.
struct Grid {
    tris: Vec<[V3; 3]>,
    /// The cells' triangles, end to end; a cell's are `start[c]..start[c + 1]`.
    start: Vec<u32>,
    list: Vec<u32>,
    lo: V3,
    n: [usize; 3],
}

impl Grid {
    fn new(tris: Vec<[V3; 3]>) -> Option<Grid> {
        let mut lo = [f32::MAX; 3];
        let mut hi = [f32::MIN; 3];
        for p in tris.iter().flatten() {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        let size = [0, 1, 2].map(|k| hi[k] - lo[k]);
        // A forge takes any file (D83): nothing sane is ten meters across.
        if tris.is_empty() || size.iter().any(|s| !s.is_finite() || *s > 10.0) {
            return None;
        }
        let n = size.map(|s| (s / CELL) as usize + 1);
        let mut g = Grid { tris, start: vec![0; n[0] * n[1] * n[2] + 1], list: Vec::new(), lo, n };
        let boxes: Vec<[[usize; 2]; 3]> = g
            .tris
            .iter()
            .map(|t| {
                [0, 1, 2].map(|k| {
                    let at = |v: f32| ((v - lo[k]) / CELL) as usize;
                    [at(t[0][k].min(t[1][k]).min(t[2][k])), at(t[0][k].max(t[1][k]).max(t[2][k]))]
                })
            })
            .collect();
        let each = |b: &[[usize; 2]; 3], f: &mut dyn FnMut(usize)| {
            for z in b[2][0]..=b[2][1] {
                for y in b[1][0]..=b[1][1] {
                    for x in b[0][0]..=b[0][1] {
                        f((z * n[1] + y) * n[0] + x);
                    }
                }
            }
        };
        for b in &boxes {
            each(b, &mut |c| g.start[c + 1] += 1);
        }
        for c in 1..g.start.len() {
            g.start[c] += g.start[c - 1];
        }
        let mut next = g.start.clone();
        g.list = vec![0; *g.start.last()? as usize];
        for (i, b) in boxes.iter().enumerate() {
            each(b, &mut |c| {
                g.list[next[c] as usize] = i as u32;
                next[c] += 1;
            });
        }
        Some(g)
    }

    /// How far along the ray the nearest triangle is, within [`REACH`].
    fn hit(&self, from: V3, way: V3) -> Option<f32> {
        // Step from cell to cell along the ray.
        let mut cell = [0i32; 3];
        let (mut next, mut step) = ([f32::MAX; 3], [f32::MAX; 3]);
        for k in 0..3 {
            let at = (from[k] - self.lo[k]) / CELL;
            cell[k] = at.floor() as i32;
            if way[k].abs() > 1e-6 {
                step[k] = CELL / way[k].abs();
                let ahead = if way[k] > 0.0 { cell[k] as f32 + 1.0 - at } else { at - cell[k] as f32 };
                next[k] = ahead * step[k];
            }
        }
        let mut best = REACH;
        let mut entered = 0.0;
        while entered < best {
            if (0..3).all(|k| cell[k] >= 0 && (cell[k] as usize) < self.n[k]) {
                let c = (cell[2] as usize * self.n[1] + cell[1] as usize) * self.n[0] + cell[0] as usize;
                for &i in &self.list[self.start[c] as usize..self.start[c + 1] as usize] {
                    if let Some(t) = cut(&self.tris[i as usize], from, way)
                        && t < best
                    {
                        best = t;
                    }
                }
            }
            let k = (0..3).min_by(|&a, &b| next[a].total_cmp(&next[b])).unwrap_or(0);
            if next[k] == f32::MAX {
                break;
            }
            entered = next[k];
            next[k] += step[k];
            cell[k] += if way[k] > 0.0 { 1 } else { -1 };
        }
        (best < REACH).then_some(best)
    }
}

/// Where a ray cuts a triangle, from either side (Möller–Trumbore).
fn cut(t: &[V3; 3], from: V3, way: V3) -> Option<f32> {
    let (e1, e2) = (sub(t[1], t[0]), sub(t[2], t[0]));
    let p = cross(way, e2);
    let det = dot(e1, p);
    if det.abs() < 1e-12 {
        return None;
    }
    let s = sub(from, t[0]);
    let u = dot(s, p) / det;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = cross(s, e1);
    let v = dot(way, q) / det;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let d = dot(e2, q) / det;
    (d > 1e-5).then_some(d)
}

/// Rays over the hemisphere about +Z, most of them near it (as light through a dome counts).
fn dome() -> [V3; RAYS] {
    std::array::from_fn(|i| {
        let z = (1.0 - (i as f32 + 0.5) / RAYS as f32).sqrt();
        let (s, c) = (i as f32 * 2.399_963).sin_cos();
        let r = (1.0 - z * z).sqrt();
        [c * r, s * r, z]
    })
}

/// A point of a mesh, however many vertices sit there.
#[derive(Clone, Default)]
struct Spot {
    at: V3,
    normal: V3,
    /// The sum over its edges of how far each falls away behind its tangent plane, and how many.
    bend: f32,
    edges: f32,
    open: f32,
    /// On an edge only one face has: where a garment ends.
    hem: bool,
}

/// Smooth noise over space, about -1..1, `size` meters to a swing.
fn drift(p: V3, size: f32) -> f32 {
    let q = p.map(|x| x / size);
    let base = q.map(f32::floor);
    let f = [0, 1, 2].map(|k| smooth(0.0, 1.0, q[k] - base[k]));
    let mut sum = 0.0;
    for corner in 0..8u32 {
        let on = [corner & 1, corner >> 1 & 1, corner >> 2 & 1];
        let mut h = 2_166_136_261u32;
        let mut w = 1.0;
        for k in 0..3 {
            h = (h ^ (base[k] as i32 + on[k] as i32) as u32).wrapping_mul(16_777_619);
            h ^= h >> 15;
            w *= if on[k] == 1 { f[k] } else { 1.0 - f[k] };
        }
        h = h.wrapping_mul(0x9E37_79B1);
        sum += w * ((h >> 8) as f32 / 8_388_608.0 - 1.0);
    }
    sum
}

/// How many threads one forge's rays may use (`use_threads`).
static THREADS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(4);

/// Let each forge use `n` threads for its rays, from now on (4 at most, and to begin with). What
/// it makes is the same with any number.
pub fn use_threads(n: usize) {
    THREADS.store(n.clamp(1, 4), std::sync::atomic::Ordering::Relaxed);
}

/// Give a forged `model`, at rest, its finish.
pub fn apply(model: &mut Model) {
    let stuff: Vec<Option<Stuff>> = model
        .materials
        .iter()
        .map(|m| match m.as_str() {
            "skin" => Some(Stuff::Skin),
            "cloth" => Some(Stuff::Cloth),
            "metal" => Some(Stuff::Metal),
            "accent" => Some(Stuff::Accent),
            _ => None,
        })
        .collect();
    let mut tris = Vec::new();
    for p in model.meshes.iter().flatten() {
        for t in p.indices.as_chunks::<3>().0 {
            if let [Some(a), Some(b), Some(c)] = t.map(|i| p.positions.get(i as usize).copied()) {
                tris.push([a, b, c]);
            }
        }
    }
    let Some(grid) = Grid::new(tris) else { return };
    let rays = dome();
    for mesh in &mut model.meshes {
        let (mut spots, of) = spots(mesh);
        // The rays are nearly all of the work: a share to each of a few threads, this one's
        // among them.
        let cast = |part: &mut [Spot]| {
            for spot in part {
                spot.open = openness(&grid, &rays, spot.at, spot.normal);
            }
        };
        let share = spots.len().div_ceil(THREADS.load(std::sync::atomic::Ordering::Relaxed)).max(1);
        std::thread::scope(|s| {
            let mut parts = spots.chunks_mut(share);
            let ours = parts.next();
            for part in parts {
                s.spawn(|| cast(part));
            }
            cast(ours.unwrap_or_default());
        });
        for (p, of) in mesh.iter_mut().zip(&of) {
            let Some(stuff) = p.material.and_then(|m| stuff.get(m).copied().flatten()) else { continue };
            for (v, &spot) in of.iter().enumerate() {
                if v >= p.colors.len() || crate::eyes::is_eye(p, v) {
                    continue;
                }
                let hair = p.uvs.get(v).is_some_and(|u| (14.0..16.0).contains(&u[0]));
                let c = &mut p.colors[v];
                *c = coat(*c, stuff, &spots[spot as usize], hair);
            }
        }
    }
}

/// A mesh's points (its primitives share them), and which each vertex of each primitive is.
fn spots(mesh: &[Primitive]) -> (Vec<Spot>, Vec<Vec<u32>>) {
    let mut found: HashMap<[i32; 3], u32> = HashMap::new();
    let mut spots: Vec<Spot> = Vec::new();
    let of: Vec<Vec<u32>> = mesh
        .iter()
        .map(|p| {
            p.positions
                .iter()
                .map(|&at| {
                    *found.entry(at.map(|x| (x * 20_000.0).round() as i32)).or_insert_with(|| {
                        spots.push(Spot { at, ..Spot::default() });
                        spots.len() as u32 - 1
                    })
                })
                .collect()
        })
        .collect();
    // In order, so that the sums over them come out the same to the last bit every time.
    let mut edges: BTreeMap<(u32, u32), u32> = BTreeMap::new();
    for (p, of) in mesh.iter().zip(&of) {
        for t in p.indices.as_chunks::<3>().0 {
            let [Some(&a), Some(&b), Some(&c)] = t.map(|i| of.get(i as usize)) else { continue };
            let at = |i: u32| spots[i as usize].at;
            let n = cross(sub(at(b), at(a)), sub(at(c), at(a)));
            for i in [a, b, c] {
                let s = &mut spots[i as usize];
                s.normal = add(s.normal, n, 1.0);
            }
            for (i, j) in [(a, b), (b, c), (c, a)] {
                *edges.entry((i.min(j), i.max(j))).or_default() += 1;
            }
        }
    }
    for s in &mut spots {
        s.normal = unit(s.normal);
    }
    for (&(i, j), &faces) in &edges {
        let (i, j) = (i as usize, j as usize);
        let way = unit(sub(spots[j].at, spots[i].at));
        let (bi, bj) = (-dot(spots[i].normal, way), dot(spots[j].normal, way));
        for (k, b) in [(i, bi), (j, bj)] {
            spots[k].bend += b;
            spots[k].edges += 1.0;
            spots[k].hem |= faces == 1;
        }
    }
    (spots, of)
}

fn openness(grid: &Grid, rays: &[V3; RAYS], at: V3, n: V3) -> f32 {
    let side = if n[1].abs() < 0.9 { [0.0, 1.0, 0.0] } else { [1.0, 0.0, 0.0] };
    let u = unit(cross(side, n));
    let v = cross(n, u);
    let from = add(at, n, LIFT);
    let mut shut = 0.0;
    for r in rays {
        let way = add(add(n.map(|x| x * r[2]), u, r[0]), v, r[1]);
        if let Some(d) = grid.hit(from, way) {
            // Near things shade more than far ones.
            let far = d / REACH;
            shut += 1.0 - far * far;
        }
    }
    1.0 - shut / RAYS as f32
}

/// One vertex's color under its finish.
fn coat(c: [f32; 4], stuff: Stuff, s: &Spot, hair: bool) -> [f32; 4] {
    if hair {
        // Locks lie on locks everywhere: only their depths, and softly (the shader draws strands).
        let k = mix(0.72, 1.0, smooth(0.1, 0.6, s.open));
        return [c[0] * k, c[1] * k, c[2] * k, c[3]];
    }
    let bend = if s.edges > 0.0 { s.bend / s.edges } else { 0.0 };
    let (out, fold) = (smooth(0.06, 0.42, bend), smooth(0.02, 0.3, -bend));
    // A wide soft shade everywhere, deep where it's nearly shut in.
    let deep = 1.0 - smooth(0.12, 0.7, s.open);
    let brush = drift(s.at, 0.11) * 0.65 + drift(s.at, 0.045) * 0.35;
    let (mut tone, wear, warmth) = match stuff {
        Stuff::Skin => (1.0 + 0.06 * out - 0.1 * fold - 0.16 * deep, 0.0, 0.03),
        Stuff::Cloth => (1.0 + 0.22 * out - 0.4 * fold - 0.55 * deep + 0.14 * brush, 0.07 * out, 0.09),
        Stuff::Metal => (1.0 + 0.7 * out - 0.55 * fold - 0.6 * deep + 0.2 * brush, 0.2 * out, 0.05),
        Stuff::Accent => (1.0 + 0.1 * out - 0.35 * fold - 0.45 * deep + 0.06 * brush, 0.0, 0.0),
    };
    if s.hem && stuff == Stuff::Cloth {
        tone *= 0.62;
    }
    let hue = warmth * brush;
    let tint = [1.0 + hue, 1.0, 1.0 - hue];
    let lum = (c[0] + c[1] + c[2]) / 3.0;
    let mut o = c;
    for k in 0..3 {
        o[k] = (mix(c[k], lum.max(0.12) * 1.25, wear) * tone.max(0.15) * tint[k]).clamp(0.0, 1.0);
    }
    o[3] = c[3] * mix(0.25, 1.0, smooth(0.1, 0.95, s.open));
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A floor of small squares with a box standing on it.
    fn room() -> Model {
        let mut p = Primitive { material: Some(0), ..Primitive::default() };
        let mut quad = |a: V3, b: V3, c: V3, d: V3| {
            let i = p.positions.len() as u32;
            p.positions.extend([a, b, c, d]);
            p.colors.extend([[0.5, 0.5, 0.5, 1.0]; 4]);
            p.indices.extend([i, i + 1, i + 2, i, i + 2, i + 3]);
        };
        for x in 0..20 {
            for z in 0..20 {
                let (x0, z0) = (x as f32 * 0.1, z as f32 * 0.1);
                quad([x0, 0.0, z0], [x0, 0.0, z0 + 0.1], [x0 + 0.1, 0.0, z0 + 0.1], [x0 + 0.1, 0.0, z0]);
            }
        }
        // A wall rising from the middle, facing +X.
        quad([1.0, 0.0, 2.0], [1.0, 0.0, 0.0], [1.0, 0.6, 0.0], [1.0, 0.6, 2.0]);
        p.triangles = p.indices.len() / 3;
        Model { materials: vec!["cloth".into()], meshes: vec![vec![p]], ..Model::default() }
    }

    #[test]
    fn shade_gathers_in_corners_and_open_ground_keeps_its_light() {
        let mut m = room();
        apply(&mut m);
        let p = &m.meshes[0][0];
        let alpha = |x: f32, z: f32| {
            let near = |a: &V3| (a[0] - x).abs() + (a[2] - z).abs() + a[1];
            let i = (0..p.positions.len())
                .min_by(|&a, &b| near(&p.positions[a]).total_cmp(&near(&p.positions[b])))
                .unwrap();
            p.colors[i][3]
        };
        assert!(alpha(1.1, 1.0) < 0.97, "by the wall: {}", alpha(1.1, 1.0));
        assert!(alpha(1.7, 1.0) > 0.98, "in the open: {}", alpha(1.7, 1.0));
    }

    #[test]
    fn a_broken_file_is_left_as_it_is() {
        let mut m = room();
        m.meshes[0][0].positions[0] = [f32::NAN, 0.0, 0.0];
        m.meshes[0][0].positions[5] = [1.0e30, 0.0, 0.0];
        m.meshes[0][0].indices.push(9_999_999);
        let before = m.meshes[0][0].colors.clone();
        apply(&mut m);
        assert_eq!(m.meshes[0][0].colors, before);
    }
}
