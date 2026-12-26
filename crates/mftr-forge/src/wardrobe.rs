//! Wardrobe items (22 §4, BW5): what the forge does for an item beyond an ordinary part.
//!
//! An item is authored once on the reference body and fitted to every base at build time
//! (`mftr_blender.wardrobe`); in a base it is a catalog part like any other (`part.<slot>.<id>`),
//! flagged `covers` in the base's parts list. Where the old parts hid the body by bone (`hides`),
//! a covering item hides **the body under it, by its geometry** (22 §4.4): a body triangle goes
//! when each of its corners, looking out along its normal, meets the item within `REACH`. So a
//! shirt hides the torso it covers and nothing else, whatever the body's shape, and the body's
//! skin never pokes through it in motion.
//!
//! The same measure gives the QA harness (22 §4.8) its numbers: [`fit`].

use mftr_pack::glb::{Model, Primitive};

/// How far out from the skin an item still covers it (m): a draped hem hangs well off the body.
/// Only the item's faces that look the same way as the skin count (`FACING`), so the inside of
/// an arm, which faces a tunic's side, isn't hidden by it.
pub const REACH: f32 = 0.12;
/// How closely an item's face must look the way the skin does to cover it (cosine).
pub const FACING: f32 = 0.3;

type V3 = [f32; 3];

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn norm(a: V3) -> V3 {
    let l = dot(a, a).sqrt().max(1e-12);
    [a[0] / l, a[1] / l, a[2] / l]
}

/// Item triangles in a uniform grid, for short rays.
struct Grid {
    cell: f32,
    tris: Vec<[V3; 3]>,
    cells: std::collections::HashMap<(i32, i32, i32), Vec<u32>>,
    lo: V3,
    hi: V3,
}

impl Grid {
    fn new(tris: Vec<[V3; 3]>, cell: f32) -> Grid {
        let mut cells: std::collections::HashMap<(i32, i32, i32), Vec<u32>> = std::collections::HashMap::new();
        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        for (i, t) in tris.iter().enumerate() {
            let (mut a, mut b) = ([f32::MAX; 3], [f32::MIN; 3]);
            for p in t {
                for k in 0..3 {
                    a[k] = a[k].min(p[k]);
                    b[k] = b[k].max(p[k]);
                }
            }
            for k in 0..3 {
                lo[k] = lo[k].min(a[k]);
                hi[k] = hi[k].max(b[k]);
            }
            let c0 = a.map(|x| (x / cell).floor() as i32);
            let c1 = b.map(|x| (x / cell).floor() as i32);
            for x in c0[0]..=c1[0] {
                for y in c0[1]..=c1[1] {
                    for z in c0[2]..=c1[2] {
                        cells.entry((x, y, z)).or_default().push(i as u32);
                    }
                }
            }
        }
        Grid { cell, tris, cells, lo, hi }
    }

    /// The nearest hit along `d` from `o` within `len` on a triangle whose normal looks along
    /// `look` by at least `min` (cosine).
    fn first(&self, o: V3, d: V3, len: f32, look: V3, min: f32) -> Option<f32> {
        let e = [o[0] + d[0] * len, o[1] + d[1] * len, o[2] + d[2] * len];
        let c0 = [0, 1, 2].map(|k| (o[k].min(e[k]) / self.cell).floor() as i32);
        let c1 = [0, 1, 2].map(|k| (o[k].max(e[k]) / self.cell).floor() as i32);
        let mut seen = std::collections::HashSet::new();
        let mut best: Option<f32> = None;
        for x in c0[0]..=c1[0] {
            for y in c0[1]..=c1[1] {
                for z in c0[2]..=c1[2] {
                    for &t in self.cells.get(&(x, y, z)).map_or(&[][..], Vec::as_slice) {
                        if !seen.insert(t) {
                            continue;
                        }
                        let tri = &self.tris[t as usize];
                        if dot(norm(cross(sub(tri[1], tri[0]), sub(tri[2], tri[0]))), look) < min {
                            continue;
                        }
                        if let Some(s) = ray_tri(o, d, tri).filter(|s| *s <= len) {
                            best = Some(best.map_or(s, |b: f32| b.min(s)));
                        }
                    }
                }
            }
        }
        best
    }

    /// Whether the segment from `o` along unit `d` for `len` meets a triangle; with `facing`,
    /// only a triangle whose normal looks along `d` by at least that cosine.
    fn hits(&self, o: V3, d: V3, len: f32, facing: Option<f32>) -> bool {
        let e = [o[0] + d[0] * len, o[1] + d[1] * len, o[2] + d[2] * len];
        for k in 0..3 {
            if o[k].max(e[k]) < self.lo[k] || o[k].min(e[k]) > self.hi[k] {
                return false;
            }
        }
        let c0 = [0, 1, 2].map(|k| (o[k].min(e[k]) / self.cell).floor() as i32);
        let c1 = [0, 1, 2].map(|k| (o[k].max(e[k]) / self.cell).floor() as i32);
        let mut seen = std::collections::HashSet::new();
        for x in c0[0]..=c1[0] {
            for y in c0[1]..=c1[1] {
                for z in c0[2]..=c1[2] {
                    for &t in self.cells.get(&(x, y, z)).map_or(&[][..], Vec::as_slice) {
                        if !seen.insert(t) {
                            continue;
                        }
                        let tri = &self.tris[t as usize];
                        if let Some(f) = facing
                            && dot(norm(cross(sub(tri[1], tri[0]), sub(tri[2], tri[0]))), d) < f
                        {
                            continue;
                        }
                        if ray_tri(o, d, tri).is_some_and(|s| s <= len) {
                            return true;
                        }
                    }
                }
            }
        }
        false
    }
}

/// Möller–Trumbore: the distance along `d` from `o` to triangle `t`, either face.
fn ray_tri(o: V3, d: V3, t: &[V3; 3]) -> Option<f32> {
    let e1 = sub(t[1], t[0]);
    let e2 = sub(t[2], t[0]);
    let p = cross(d, e2);
    let det = dot(e1, p);
    if det.abs() < 1e-10 {
        return None;
    }
    let inv = 1.0 / det;
    let s = sub(o, t[0]);
    let u = dot(s, p) * inv;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = cross(s, e1);
    let v = dot(d, q) * inv;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let dist = dot(e2, q) * inv;
    (dist > 0.0).then_some(dist)
}

/// Each vertex's normal: the area-weighted mean of its triangles'.
fn normals(p: &Primitive) -> Vec<V3> {
    let mut n = vec![[0.0f32; 3]; p.positions.len()];
    for t in p.indices.chunks(3) {
        let (a, b, c) = (p.positions[t[0] as usize], p.positions[t[1] as usize], p.positions[t[2] as usize]);
        let f = cross(sub(b, a), sub(c, a));
        for &i in t {
            for k in 0..3 {
                n[i as usize][k] += f[k];
            }
        }
    }
    n.into_iter().map(norm).collect()
}

/// A garment's lining (its inside near the open edges, `mftr_blender.sewing`) is marked by its
/// vertices' occlusion alpha at most this.
pub const LINING: f32 = 0.6;

/// The triangles of the meshes `of`, as they are in `model`; without the lining's when
/// `outside` (its faces look inward, the wrong way for which side of a garment is out).
fn triangles(model: &Model, of: &[usize], outside: bool) -> Vec<[V3; 3]> {
    let mut out = Vec::new();
    for &mi in of {
        for p in &model.meshes[mi] {
            for t in p.indices.chunks(3) {
                let lining = t.iter().all(|&i| p.colors.get(i as usize).is_some_and(|c| c[3] <= LINING));
                if outside && lining {
                    continue;
                }
                out.push([p.positions[t[0] as usize], p.positions[t[1] as usize], p.positions[t[2] as usize]]);
            }
        }
    }
    out
}

/// Per primitive of `body`, whether each vertex lies under an item (its outward ray meets one
/// within `REACH`). The vertex starts a hair inside the skin, so an item touching it counts.
fn under(body: &[Primitive], items: &Grid) -> Vec<Vec<bool>> {
    body.iter()
        .map(|p| {
            let n = normals(p);
            p.positions
                .iter()
                .zip(&n)
                .map(|(v, d)| {
                    let o = [v[0] - d[0] * 0.002, v[1] - d[1] * 0.002, v[2] - d[2] * 0.002];
                    items.hits(o, *d, REACH, Some(FACING))
                })
                .collect()
        })
        .collect()
}

/// Hide the triangles of the body meshes (`body`, mesh indices) under the covering items
/// (`items`, mesh indices) of a dressed, unposed `model`: those whose three corners are all
/// under one.
pub fn hide_covered(model: &mut Model, body: &[usize], items: &[usize]) {
    if items.is_empty() {
        return;
    }
    let grid = Grid::new(triangles(model, items, false), 0.04);
    for &mi in body {
        let masks = under(&model.meshes[mi], &grid);
        for (p, mask) in model.meshes[mi].iter_mut().zip(masks) {
            let kept: Vec<u32> =
                p.indices.chunks(3).filter(|t| !t.iter().all(|&i| mask[i as usize])).flatten().copied().collect();
            p.triangles = kept.len() / 3;
            p.indices = kept;
        }
    }
}

/// How far above the head's joint (the neck's top) the skull's middle is in a base (m, bind
/// pose): where `hide_hair` looks out from.
pub const SKULL: f32 = 0.12;

/// Hide the hair (`hair`, mesh indices) under worn headwear (`headwear`) in a dressed, unposed
/// `model` (22 §7 item 5: the owner's call, hair hides under a helmet): a hair vertex is under
/// it when the line from the skull's middle (`centre`) out through the vertex meets the
/// headwear before `REACH` past it, so the hair a helmet covers goes, and so does any that
/// would poke through it; a ponytail falling below it stays. Its triangles go when all three
/// corners are under.
pub fn hide_hair(model: &mut Model, hair: &[usize], headwear: &[usize], centre: V3) {
    if hair.is_empty() || headwear.is_empty() {
        return;
    }
    let grid = Grid::new(triangles(model, headwear, false), 0.04);
    for &mi in hair {
        for p in model.meshes[mi].iter_mut() {
            let mask: Vec<bool> = p
                .positions
                .iter()
                .map(|v| {
                    let off = sub(*v, centre);
                    let len = dot(off, off).sqrt();
                    len > 1e-6 && grid.hits(centre, norm(off), len + REACH, None)
                })
                .collect();
            let kept: Vec<u32> =
                p.indices.chunks(3).filter(|t| !t.iter().all(|&i| mask[i as usize])).flatten().copied().collect();
            p.triangles = kept.len() / 3;
            p.indices = kept;
        }
    }
}

/// The layers, inner to outer (22 §4.1): an item of a later layer is pushed clear of a worn item
/// of an earlier one. Accessories and parts without a layer aren't pushed.
pub const LAYERS: [&str; 3] = ["under", "over", "armor"];

/// The deepest an outer garment's vertex may sit inside an inner one and still be pushed out (m):
/// past it, the vertex isn't over that garment at all.
pub const MAX_PUSH: f32 = 0.02;

/// How far an outer layer stands clear of the inner one it covers (m).
pub const LAYER_GAP: f32 = 0.006;

/// The closest point of triangle `t` to `p` (Ericson, Real-Time Collision Detection 5.1.5).
fn closest(p: V3, t: &[V3; 3]) -> V3 {
    let (a, b, c) = (t[0], t[1], t[2]);
    let (ab, ac, ap) = (sub(b, a), sub(c, a), sub(p, a));
    let (d1, d2) = (dot(ab, ap), dot(ac, ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bp = sub(p, b);
    let (d3, d4) = (dot(ab, bp), dot(ac, bp));
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3);
        return [a[0] + ab[0] * v, a[1] + ab[1] * v, a[2] + ab[2] * v];
    }
    let cp = sub(p, c);
    let (d5, d6) = (dot(ab, cp), dot(ac, cp));
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6);
        return [a[0] + ac[0] * w, a[1] + ac[1] * w, a[2] + ac[2] * w];
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return [b[0] + (c[0] - b[0]) * w, b[1] + (c[1] - b[1]) * w, b[2] + (c[2] - b[2]) * w];
    }
    let den = 1.0 / (va + vb + vc);
    let (v, w) = (vb * den, vc * den);
    [a[0] + ab[0] * v + ac[0] * w, a[1] + ab[1] * v + ac[1] * w, a[2] + ab[2] * v + ac[2] * w]
}

/// Push the outer item's vertices (`outer` meshes) clear of the inner item (`inner` meshes) of
/// a dressed, unposed `model`: a vertex within `reach` of the inner surface, inside it or nearer
/// than `LAYER_GAP` outside, goes out along the inner face's normal (22 §4.3). Only the pairs
/// worn together, once, at forge. `apart`: the outer moves on its own over the inner (a steel
/// guard on a shoulder), so what it covers at rest shows once the arm goes up, and stays.
pub fn layer(model: &mut Model, inner: &[usize], outer: &[usize], reach: f32, apart: bool) {
    // The outer garment out past the inner; then what of the inner it covers goes, as the body
    // under a garment does (the inner's vertices poking through the middle of the outer's large
    // faces would show).
    clear(model, inner, outer, reach, 1.0);
    tuck(model, outer, inner);
    if !apart {
        hide_covered(model, inner, outer);
        hide_flecks(model, inner, outer);
    }
}

/// Hide what of `inner` a robe goes all the way round: a boot's shaft on its inner side faces the
/// other leg, not the cloth, so it isn't "covered", and came out through the back at full stride.
/// (Three sides of four: a ray can slip out by a seam.)
pub fn hide_within(model: &mut Model, inner: usize, outer: usize) {
    let grid = Grid::new(triangles(model, &[outer], false), 0.04);
    let round = [[1.0, 0.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 0.0, -1.0]];
    for p in &mut model.meshes[inner] {
        let within: Vec<bool> = p
            .positions
            .iter()
            .map(|v| round.iter().filter(|d| grid.hits(*v, **d, ROBE_WIDTH, None)).count() >= 3)
            .collect();
        let kept: Vec<u32> =
            p.indices.chunks(3).filter(|t| !t.iter().all(|&i| within[i as usize])).flatten().copied().collect();
        p.triangles = kept.len() / 3;
        p.indices = kept;
    }
}

/// How far across a robe `hide_within` looks for its sides (m).
const ROBE_WIDTH: f32 = 0.6;

/// How alike a garment and what's under it must move for the one to stand for the other (0..1, the
/// bones they share).
const TOGETHER: f32 = 0.3;

/// How much of a vertex's weights are on bones a garment there hangs on too (0..1).
fn shared(there: &Bones, j: &[u32; 4], w: &[f32; 4]) -> f32 {
    (0..4).map(|k| there.iter().find(|(b, _)| *b == j[k]).map_or(0.0, |(_, x)| x.min(w[k]))).sum()
}

/// Each primitive's triangles of `inner` that `outer` doesn't move with, near as it may lie at
/// rest: a trouser leg behind a coat's tail.
pub fn loose_under(model: &Model, inner: usize, outer: usize) -> Vec<Vec<[u32; 3]>> {
    let cloth = Cloth::new(model, &[outer]);
    let loose = |p: &Primitive, i: usize| -> bool {
        let (Some(j), Some(w)) = (p.joints.get(i), p.weights.get(i)) else { return false };
        let Some((_, there)) = cloth.at(p.positions[i], REACH) else { return true };
        shared(&there, j, w) < TOGETHER
    };
    model.meshes[inner]
        .iter()
        .map(|p| {
            let free: Vec<bool> = (0..p.positions.len()).map(|i| loose(p, i)).collect();
            p.indices.as_chunks::<3>().0.iter().filter(|t| t.iter().all(|&i| free[i as usize])).copied().collect()
        })
        .collect()
}

/// Each primitive's triangles of the skin `body` one looks down on inside an open collar: a collar
/// lies outside the neck, so the neck is "covered", but nothing lies over it, and the camera looks
/// from above. From the height `neck` up (that joint's), beside no shoulder.
pub fn seen_into(model: &Model, body: usize, items: &[usize], neck: f32) -> Vec<Vec<[u32; 3]>> {
    let grid = Grid::new(triangles(model, items, false), 0.04);
    model.meshes[body]
        .iter()
        .map(|p| {
            let n = normals(p);
            let open: Vec<bool> = (p.positions.iter().zip(&n))
                .map(|(v, d)| {
                    let up = norm([d[0] * 0.2, 1.0, d[2] * 0.2]);
                    v[1] > neck && v[0].abs() < NECK_WIDE && !grid.hits(*v, up, ENCLOSED, None)
                })
                .collect();
            p.indices.as_chunks::<3>().0.iter().filter(|t| t.iter().all(|&i| open[i as usize])).copied().collect()
        })
        .collect()
}

/// How far out from the middle a neck goes (m).
const NECK_WIDE: f32 = 0.10;

/// Put back those of the triangles `kept` (`loose_under`, `seen_into`) that are gone since.
pub fn put_back(model: &mut Model, mesh: usize, kept: &[Vec<[u32; 3]>]) {
    for (p, kept) in model.meshes[mesh].iter_mut().zip(kept) {
        let have: std::collections::HashSet<[u32; 3]> = p.indices.as_chunks::<3>().0.iter().copied().collect();
        p.indices.extend(kept.iter().filter(|t| !have.contains(*t)).flatten());
        p.triangles = p.indices.len() / 3;
    }
}

/// Hide what still comes through an outer garment a little: the skin's or the inner's triangles with all three
/// corners under it or less than `FLECK` out through it.
pub fn hide_flecks(model: &mut Model, inner: &[usize], outer: &[usize]) {
    const FLECK: f32 = 0.015;
    let tris = triangles(model, outer, true);
    if tris.is_empty() {
        return;
    }
    let grid = Grid::new(tris, 0.04);
    for &mi in inner {
        let masks = under(&model.meshes[mi], &grid);
        for (p, mask) in model.meshes[mi].iter_mut().zip(masks) {
            let n = normals(p);
            let gone: Vec<bool> = (0..p.positions.len())
                .map(|i| {
                    let (v, d) = (p.positions[i], n[i]);
                    let o = [v[0] + d[0] * 0.001, v[1] + d[1] * 0.001, v[2] + d[2] * 0.001];
                    mask[i] || grid.first(o, [-d[0], -d[1], -d[2]], FLECK, d, 0.3).is_some()
                })
                .collect();
            let kept: Vec<u32> =
                p.indices.chunks(3).filter(|t| !t.iter().all(|&i| gone[i as usize])).flatten().copied().collect();
            p.triangles = kept.len() / 3;
            p.indices = kept;
        }
    }
}

/// How large a patch of skin left under clothes may be to go (triangles), and how far its faces
/// may look before they meet cloth (m): across an upper arm.
const ISLAND: usize = 160;
const ENCLOSED: f32 = 0.25;

/// Hide the skin that clothes enclose without lying over it: an armpit's crease faces the arm, not
/// the sleeve, so it isn't "covered", and comes through the cloth when the arm goes up. Only
/// small patches cut off from all other skin, and only where three faces in four look at cloth (a
/// bare elbow beside a clothed chest: up to 70%; an armpit's crease: 75 to 90%).
pub fn hide_enclosed(model: &mut Model, body: &[usize], items: &[usize]) {
    let grid = Grid::new(triangles(model, items, false), 0.04);
    for &mi in body {
        for p in model.meshes[mi].iter_mut() {
            // Corners in the same place are one, whatever else differs between them.
            let mut places = std::collections::HashMap::new();
            let place: Vec<usize> = p
                .positions
                .iter()
                .map(|v| {
                    let n = places.len();
                    *places.entry(v.map(|x| (x * 1e5).round() as i32)).or_insert(n)
                })
                .collect();
            let mut up: Vec<usize> = (0..places.len()).collect();
            fn top(up: &mut [usize], mut a: usize) -> usize {
                while up[a] != a {
                    up[a] = up[up[a]];
                    a = up[a];
                }
                a
            }
            for t in p.indices.as_chunks::<3>().0 {
                for i in [1, 2] {
                    let (a, b) = (top(&mut up, place[t[0] as usize]), top(&mut up, place[t[i] as usize]));
                    up[a] = b;
                }
            }
            // Per patch: its size, and how many of its faces look at cloth.
            let mut patches: std::collections::HashMap<usize, (usize, usize)> = std::collections::HashMap::new();
            for t in p.indices.as_chunks::<3>().0 {
                let [a, b, c] = t.map(|i| p.positions[i as usize]);
                let n = norm(cross(sub(b, a), sub(c, a)));
                let patch = patches.entry(top(&mut up, place[t[0] as usize])).or_insert((0, 0));
                patch.0 += 1;
                if patch.0 <= ISLAND {
                    let o = [0, 1, 2].map(|k| (a[k] + b[k] + c[k]) / 3.0 - n[k] * 0.002);
                    patch.1 += usize::from(grid.hits(o, n, ENCLOSED, None));
                }
            }
            let kept: Vec<u32> = p
                .indices
                .chunks(3)
                .filter(|t| {
                    let (size, seen) = patches[&top(&mut up, place[t[0] as usize])];
                    size > ISLAND || seen * 4 < size * 3
                })
                .flatten()
                .copied()
                .collect();
            p.triangles = kept.len() / 3;
            p.indices = kept;
        }
    }
}

/// How far under a swinging garment another one still swings with it (m): all of it to `FOLLOW`,
/// less and less out to `FOLLOW_REACH`.
const FOLLOW: f32 = 0.035;
const FOLLOW_REACH: f32 = 0.09;

type Bones = Vec<(u32, f32)>;

/// A garment's faces and what they hang on, to ask what the one near a point moves with.
struct Cloth {
    grid: Grid,
    weights: Vec<[Bones; 3]>,
}

impl Cloth {
    fn new(model: &Model, outer: &[usize]) -> Self {
        let mut tris: Vec<[V3; 3]> = Vec::new();
        let mut weights: Vec<[Bones; 3]> = Vec::new();
        for &mi in outer {
            for p in &model.meshes[mi] {
                for t in p.indices.as_chunks::<3>().0 {
                    let of = |i: u32| -> Option<(V3, Bones)> {
                        let (at, j, w) =
                            (p.positions.get(i as usize)?, p.joints.get(i as usize)?, p.weights.get(i as usize)?);
                        Some((*at, (0..4).filter(|&k| w[k] > 0.0).map(|k| (j[k], w[k])).collect()))
                    };
                    if let [Some(a), Some(b), Some(c)] = t.map(of) {
                        tris.push([a.0, b.0, c.0]);
                        weights.push([a.1, b.1, c.1]);
                    }
                }
            }
        }
        Self { grid: Grid::new(tris, 0.04), weights }
    }

    /// How far the garment is from a point, and its bones there; none beyond `reach`.
    fn at(&self, at: V3, reach: f32) -> Option<(f32, Bones)> {
        let span = (reach / self.grid.cell).ceil() as i32;
        let c = at.map(|x| (x / self.grid.cell).floor() as i32);
        let mut best: Option<(f32, u32, V3)> = None;
        for x in -span..=span {
            for y in -span..=span {
                for z in -span..=span {
                    for &t in self.grid.cells.get(&(c[0] + x, c[1] + y, c[2] + z)).map_or(&[][..], Vec::as_slice) {
                        let q = closest(at, &self.grid.tris[t as usize]);
                        let d = dot(sub(at, q), sub(at, q));
                        if best.is_none_or(|b| (d, t) < (b.0, b.1)) {
                            best = Some((d, t, q));
                        }
                    }
                }
            }
        }
        let (d, t, q) = best?;
        let d = d.sqrt();
        if d >= reach {
            return None;
        }
        // The outer's weights there, from its triangle's corners.
        let [a, b, c] = self.grid.tris[t as usize];
        let area = |a: V3, b: V3, c: V3| {
            let n = cross(sub(b, a), sub(c, a));
            dot(n, n).sqrt()
        };
        let share = [area(q, b, c), area(q, c, a), area(q, a, b)];
        let all: f32 = share.iter().sum::<f32>().max(1e-12);
        let mut there: Bones = Vec::new();
        let mut put = |j: u32, w: f32| match there.iter_mut().find(|(k, _)| *k == j) {
            Some((_, have)) => *have += w,
            None => there.push((j, w)),
        };
        for (corner, s) in self.weights[t as usize].iter().zip(share) {
            for &(j, w) in corner {
                put(j, w * s / all);
            }
        }
        Some((d, there))
    }
}

/// A garment lying close under one that swings (`outer`, on the chains `swings` marks among the
/// joints) swings with it there: it takes that one's weights at the nearest point. On its own
/// weights a jacket's skirt would follow the thighs while the tabard over it hangs, and come
/// through it at the first step. `wraps`: the inner one goes round a limb, and follows only as far
/// as the two share its bones: a tabard over a thigh, but never a cape behind the leg,
/// which drew boots and trousers out after it like a web.
pub fn follow(model: &mut Model, inner: &[usize], outer: &[usize], swings: &[bool], wraps: bool) {
    let cloth = Cloth::new(model, outer);
    let swing = |bones: &Bones| -> f32 {
        bones.iter().filter(|(j, _)| swings.get(*j as usize) == Some(&true)).map(|(_, w)| w).sum()
    };
    if !cloth.weights.iter().flatten().any(|b| swing(b) > 0.0) {
        return;
    }
    for &mi in inner {
        for p in model.meshes[mi].iter_mut() {
            for (v, at) in p.positions.iter().enumerate() {
                if v >= p.joints.len() || v >= p.weights.len() {
                    continue;
                }
                let Some((d, there)) = cloth.at(*at, FOLLOW_REACH) else { continue };
                let near = 1.0 - ((d - FOLLOW) / (FOLLOW_REACH - FOLLOW)).clamp(0.0, 1.0);
                let k = near * near * (3.0 - 2.0 * near) * (swing(&there) * 8.0).min(1.0);
                let k = if wraps {
                    let alike = shared(&there, &p.joints[v], &p.weights[v]);
                    k * ((alike - 0.5) / 0.25).clamp(0.0, 1.0)
                } else {
                    k
                };
                if k <= 0.0 {
                    continue;
                }
                let (j, w) = (&mut p.joints[v], &mut p.weights[v]);
                let mut mixed: Bones = there.iter().map(|&(j, x)| (j, x * k)).collect();
                for i in 0..4 {
                    match mixed.iter_mut().find(|(b, _)| *b == j[i]) {
                        Some((_, have)) => *have += w[i] * (1.0 - k),
                        None => mixed.push((j[i], w[i] * (1.0 - k))),
                    }
                }
                // The four strongest.
                mixed.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
                mixed.truncate(4);
                let sum: f32 = mixed.iter().map(|m| m.1).sum::<f32>().max(1e-12);
                for i in 0..4 {
                    let (b, x) = mixed.get(i).copied().unwrap_or((0, 0.0));
                    j[i] = b as _;
                    w[i] = x / sum;
                }
            }
        }
    }
}

/// The slots whose items are tight over a limb (boots, bracers, gloves): what is worn under one
/// is tucked into it (`tuck_in`), not covered by it pushed out over it (`layer`), which a shell
/// a few millimetres off the skin can't be without going lumpy (trousers in boots).
pub const TUCKING: [&str; 3] = ["feet", "arms", "hands"];

/// How far out an inner garment may stand from a tucking item and still be taken in (m): loose
/// trousers over a boot's shaft.
pub const TUCK_REACH: f32 = 0.08;

/// `layer` for an outer item of a `TUCKING` slot: the inner garment goes in under it, the outer
/// keeps its shape (three rounds: each takes in what the last one's smoothing left out); then
/// what of the inner it covers goes.
pub fn tuck_in(model: &mut Model, inner: &[usize], outer: &[usize]) {
    for _ in 0..3 {
        pull_in(model, outer, inner, TUCK_REACH);
    }
    hide_covered(model, inner, outer);
    hide_flecks(model, inner, outer);
}

/// Move the inner garment's vertices (`inner` meshes; not its lining) that lie outside the outer
/// item, or less than `LAYER_GAP` inside it, to `LAYER_GAP` inside it, along the outer face's
/// normal: those within `reach` of it, beside one of its faces (not above its top or below its
/// bottom: the nearest point is square to the face), on the near side. Neighbours follow
/// smoothly, so the garment gathers in at a boot's top.
fn pull_in(model: &mut Model, outer: &[usize], inner: &[usize], reach: f32) {
    let tris = triangles(model, outer, true);
    if tris.is_empty() {
        return;
    }
    let grid = Grid::new(tris, 0.04);
    let span = (reach / grid.cell).ceil() as i32;
    let mut pulls: Vec<(V3, V3)> = Vec::new();
    for &mi in inner {
        for p in model.meshes[mi].iter() {
            let own = normals(p);
            for (i, (v, vn)) in p.positions.iter().zip(&own).enumerate() {
                if p.colors.get(i).is_some_and(|c| c[3] <= LINING) {
                    continue;
                }
                let c = v.map(|x| (x / grid.cell).floor() as i32);
                let mut best: Option<(f32, V3, V3)> = None;
                let mut seen = std::collections::HashSet::new();
                for x in -span..=span {
                    for y in -span..=span {
                        for z in -span..=span {
                            for &t in grid.cells.get(&(c[0] + x, c[1] + y, c[2] + z)).map_or(&[][..], Vec::as_slice) {
                                if !seen.insert(t) {
                                    continue;
                                }
                                let tri = &grid.tris[t as usize];
                                let q = closest(*v, tri);
                                let d = dot(sub(*v, q), sub(*v, q));
                                if d < reach * reach && best.is_none_or(|b| d < b.0) {
                                    best = Some((d, q, norm(cross(sub(tri[1], tri[0]), sub(tri[2], tri[0])))));
                                }
                            }
                        }
                    }
                }
                let Some((d, q, n)) = best else { continue };
                let s = dot(sub(*v, q), n);
                // The near side only (a boot's far wall, its inside, looks away); outside, only
                // square to the face (a thigh above a boot's top isn't in it).
                if dot(n, *vn) < 0.0 || s <= -LAYER_GAP || (s > 0.0 && s < 0.5 * d.sqrt()) {
                    continue;
                }
                let k = s + LAYER_GAP;
                pulls.push((*v, [-n[0] * k, -n[1] * k, -n[2] * k]));
            }
        }
    }
    spread(model, inner, &pulls);
}

/// Pull the inner garment's vertices that poke through the outer garment back in under it: a
/// vertex whose inward ray (back along its normal) meets the outer's outside within `POKE`, the
/// outer face looking the way the vertex does, goes in past it by `LAYER_GAP`; its neighbours
/// follow smoothly. Vertices below a hem never meet the outer that way and stay.
fn tuck(model: &mut Model, outer: &[usize], inner: &[usize]) {
    const POKE: f32 = 0.04;
    let tris = triangles(model, outer, true);
    if tris.is_empty() {
        return;
    }
    let grid = Grid::new(tris, 0.04);
    let mut pulls: Vec<(V3, V3)> = Vec::new();
    for &mi in inner {
        for p in &model.meshes[mi] {
            let n = normals(p);
            for (i, (v, d)) in p.positions.iter().zip(&n).enumerate() {
                if p.colors.get(i).is_some_and(|c| c[3] <= LINING) {
                    continue;
                }
                let back = [-d[0], -d[1], -d[2]];
                let o = [v[0] + d[0] * 0.001, v[1] + d[1] * 0.001, v[2] + d[2] * 0.001];
                if let Some(s) = grid.first(o, back, POKE, *d, 0.3) {
                    let k = s + LAYER_GAP;
                    pulls.push((*v, [back[0] * k, back[1] * k, back[2] * k]));
                }
            }
        }
    }
    spread(model, inner, &pulls);
}

/// Move the vertices of `meshes` by a smooth field made of `moves` (place, displacement): each
/// takes the strongest one near it, fading to nothing `SPREAD` away (neighbours move together,
/// no face folds over; a lining a few millimetres in moves with its outside).
fn spread(model: &mut Model, meshes: &[usize], moves: &[(V3, V3)]) {
    const SPREAD: f32 = 0.05;
    if moves.is_empty() {
        return;
    }
    let mut near: std::collections::HashMap<(i32, i32, i32), Vec<usize>> = std::collections::HashMap::new();
    for (i, (p, _)) in moves.iter().enumerate() {
        let c = p.map(|x| (x / SPREAD).floor() as i32);
        near.entry((c[0], c[1], c[2])).or_default().push(i);
    }
    for &mi in meshes {
        for p in model.meshes[mi].iter_mut() {
            for v in p.positions.iter_mut() {
                let c = v.map(|x| (x / SPREAD).floor() as i32);
                let mut best = [0.0f32; 3];
                for x in -1..=1 {
                    for y in -1..=1 {
                        for z in -1..=1 {
                            for &i in near.get(&(c[0] + x, c[1] + y, c[2] + z)).map_or(&[][..], Vec::as_slice) {
                                let (q, d) = moves[i];
                                let r2 = dot(sub(*v, q), sub(*v, q)) / (SPREAD * SPREAD);
                                if r2 < 1.0 {
                                    let w = (1.0 - r2) * (1.0 - r2);
                                    let d = [d[0] * w, d[1] * w, d[2] * w];
                                    if dot(d, d) > dot(best, best) {
                                        best = d;
                                    }
                                }
                            }
                        }
                    }
                }
                for k in 0..3 {
                    v[k] += best[k];
                }
            }
        }
    }
}

/// Move the vertices of `moving` clear of the surface of `fixed`: outside it by `LAYER_GAP`
/// (`side` 1) or inside it (`side` -1), those within `reach` of it.
fn clear(model: &mut Model, fixed: &[usize], moving: &[usize], reach: f32, side: f32) {
    let (inner, outer) = (fixed, moving);
    let tris = triangles(model, inner, true);
    if tris.is_empty() {
        return;
    }
    let grid = Grid::new(tris, 0.04);
    let span = (reach / grid.cell).ceil() as i32;
    // Each vertex's push first; then each takes the largest push within `TWIN` of it, so a
    // garment's outside and its lining (a few millimetres in) move as one.
    let mut pushes: Vec<(V3, V3)> = Vec::new();
    for &mi in outer {
        for p in model.meshes[mi].iter() {
            let own = normals(p);
            for (v, vn) in p.positions.iter().zip(&own) {
                let c = v.map(|x| (x / grid.cell).floor() as i32);
                let mut best: Option<(f32, V3, V3)> = None;
                let mut seen = std::collections::HashSet::new();
                for x in -span..=span {
                    for y in -span..=span {
                        for z in -span..=span {
                            for &t in grid.cells.get(&(c[0] + x, c[1] + y, c[2] + z)).map_or(&[][..], Vec::as_slice) {
                                if !seen.insert(t) {
                                    continue;
                                }
                                let tri = &grid.tris[t as usize];
                                let q = closest(*v, tri);
                                let d = dot(sub(*v, q), sub(*v, q));
                                if d < reach * reach && best.is_none_or(|b| d < b.0) {
                                    best = Some((d, q, norm(cross(sub(tri[1], tri[0]), sub(tri[2], tri[0])))));
                                }
                            }
                        }
                    }
                }
                if let Some((_, q, n)) = best {
                    // Along the fixed surface's normal, toward the side wanted; only by a face
                    // looking the way this vertex does (a coat beside the legs isn't inside the
                    // trousers' far side), and never far.
                    let n = [n[0] * side, n[1] * side, n[2] * side];
                    let s = dot(sub(*v, q), n);
                    if dot(n, *vn) < 0.3 || s < -MAX_PUSH {
                        continue;
                    }
                    if s < LAYER_GAP {
                        pushes.push((*v, [n[0] * (LAYER_GAP - s), n[1] * (LAYER_GAP - s), n[2] * (LAYER_GAP - s)]));
                    }
                }
            }
        }
    }
    spread(model, outer, &pushes);
}

/// The QA harness's two numbers for an item on a posed or sculpted body (22 §4.8), both from
/// skinned positions (`face::skinned`):
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Fit {
    /// Body vertices still shown (not hidden under the item) with the item's outside (not its
    /// lining) less than 1.5 cm in under them: skin through cloth.
    pub poke: usize,
    /// Item vertices farther than `GAP` from any body vertex: cloth floating off the body.
    pub gaps: usize,
    pub item_vertices: usize,
}

/// The places of the body vertices `fit` counts as poking through (for finding them).
pub fn poke_points(model: &Model, pos: &[Vec<Vec<V3>>], body: &[usize], item: &[usize]) -> Vec<V3> {
    let item_tris: Vec<[V3; 3]> = item
        .iter()
        .flat_map(|&mi| {
            model.meshes[mi].iter().zip(&pos[mi]).flat_map(|(p, q)| {
                // The garment's outside only: skin over its lining can't be seen.
                p.indices
                    .chunks(3)
                    .filter(|t| !t.iter().all(|&i| p.colors.get(i as usize).is_some_and(|c| c[3] <= LINING)))
                    .map(move |t| [q[t[0] as usize], q[t[1] as usize], q[t[2] as usize]])
            })
        })
        .collect();
    let grid = Grid::new(item_tris, 0.04);
    let mut out = Vec::new();
    for &mi in body {
        for (p, q) in model.meshes[mi].iter().zip(&pos[mi]) {
            let posed = Primitive { positions: q.clone(), indices: p.indices.clone(), ..Primitive::default() };
            let n = normals(&posed);
            let shown: std::collections::HashSet<u32> = p.indices.iter().copied().collect();
            for (i, (v, d)) in q.iter().zip(&n).enumerate() {
                if shown.contains(&(i as u32)) && grid.hits(*v, [-d[0], -d[1], -d[2]], 0.015, None) {
                    out.push(*v);
                }
            }
        }
    }
    out
}

/// How far off the body an item vertex may float before it counts as a gap (m).
pub const GAP: f32 = 0.03;

/// Measure an item (`item` meshes) against the body (`body` meshes) at `pos` (skinned positions
/// per mesh, primitive and vertex, as `face::skinned` gives them).
pub fn fit(model: &Model, pos: &[Vec<Vec<V3>>], body: &[usize], item: &[usize]) -> Fit {
    let item_tris: Vec<[V3; 3]> = item
        .iter()
        .flat_map(|&mi| {
            model.meshes[mi].iter().zip(&pos[mi]).flat_map(|(p, q)| {
                // The garment's outside only: skin over its lining can't be seen.
                p.indices
                    .chunks(3)
                    .filter(|t| !t.iter().all(|&i| p.colors.get(i as usize).is_some_and(|c| c[3] <= LINING)))
                    .map(move |t| [q[t[0] as usize], q[t[1] as usize], q[t[2] as usize]])
            })
        })
        .collect();
    let grid = Grid::new(item_tris, 0.04);
    // Skin that pokes through: a shown body vertex whose inward ray (back along its normal)
    // meets the item close by, i.e. the item's surface lies just *inside* the skin there.
    let mut poke = 0;
    let mut body_pts: Vec<V3> = Vec::new();
    for &mi in body {
        for (p, q) in model.meshes[mi].iter().zip(&pos[mi]) {
            let posed = Primitive { positions: q.clone(), indices: p.indices.clone(), ..Primitive::default() };
            let n = normals(&posed);
            let shown: std::collections::HashSet<u32> = p.indices.iter().copied().collect();
            for (i, (v, d)) in q.iter().zip(&n).enumerate() {
                body_pts.push(*v);
                if !shown.contains(&(i as u32)) {
                    continue;
                }
                let back = [-d[0], -d[1], -d[2]];
                if grid.hits(*v, back, 0.015, None) {
                    poke += 1;
                }
            }
        }
    }
    // Gaps: item vertices far from every body vertex (a coarse grid of the body's points).
    let cell = GAP;
    let mut cells: std::collections::HashMap<(i32, i32, i32), Vec<V3>> = std::collections::HashMap::new();
    for b in &body_pts {
        cells.entry((b.map(|x| (x / cell).floor() as i32)).into()).or_default().push(*b);
    }
    let (mut gaps, mut n) = (0, 0);
    for &mi in item {
        for q in &pos[mi] {
            for v in q {
                n += 1;
                let c = v.map(|x| (x / cell).floor() as i32);
                let mut near = false;
                'search: for x in -1..=1 {
                    for y in -1..=1 {
                        for z in -1..=1 {
                            for b in cells.get(&(c[0] + x, c[1] + y, c[2] + z)).map_or(&[][..], Vec::as_slice) {
                                if dot(sub(*b, *v), sub(*b, *v)) < GAP * GAP {
                                    near = true;
                                    break 'search;
                                }
                            }
                        }
                    }
                }
                if !near {
                    gaps += 1;
                }
            }
        }
    }
    Fit { poke, gaps, item_vertices: n }
}

/// One QA harness measure (22 §4.8): an outfit on a base, the body as one slider set it.
#[derive(Clone, Debug)]
pub struct Check {
    pub base: String,
    /// The items worn, by id.
    pub outfit: Vec<String>,
    /// What the body is at: `neutral`, or a body slider at an end (`body_bulk +1`).
    pub body: String,
    /// The outermost item's measure.
    pub fit: Fit,
}

/// How many body vertices may poke through an item before it fails the harness.
pub const POKE_MAX: usize = 12;

/// The QA harness (22 §4.8): every covering item, and each pair of them in layers, on every
/// humanoid base, at neutral and at each body slider's ends. Its numbers are `Fit`'s for the
/// outermost item worn; an outfit fails on more than `POKE_MAX` vertices poking through.
pub fn check(c: &crate::Catalog) -> Vec<Check> {
    check_bodies(c, true)
}

/// `check`, at neutral only when `sliders` is false (the quick form the tests run).
pub fn check_bodies(c: &crate::Catalog, sliders: bool) -> Vec<Check> {
    use crate::looks::{Gender, Looks};
    let mut out = Vec::new();
    let sliders_too = sliders;
    let sliders: Vec<String> = crate::body::presets().iter().map(|p| p.id.clone()).collect();
    for (build, gendered) in crate::looks::BUILDS {
        if !gendered || !build.starts_with("humanoid") {
            continue;
        }
        for gender in [Gender::Masculine, Gender::Feminine] {
            let base = Looks { build: build.to_string(), gender, ..Looks::default() };
            let key = base.base_key();
            let items: Vec<&crate::Part> = c.parts(&key).iter().filter(|p| p.covers).collect();
            let mut outfits: Vec<Vec<&crate::Part>> = items.iter().map(|p| vec![*p]).collect();
            for a in &items {
                for b in &items {
                    let (ra, rb) =
                        (LAYERS.iter().position(|l| *l == a.layer), LAYERS.iter().position(|l| *l == b.layer));
                    if a.slot != b.slot && ra.is_some() && rb.is_some() && ra < rb {
                        outfits.push(vec![*a, *b]);
                    }
                }
            }
            for outfit in outfits {
                let ids: Vec<String> = outfit.iter().map(|p| p.id.clone()).collect();
                let mut bodies = vec![("neutral".to_string(), Vec::new())];
                for s in sliders.iter().filter(|_| sliders_too) {
                    for v in [-1.0f32, 1.0] {
                        bodies.push((format!("{s} {v:+}"), vec![(s.clone(), v)]));
                    }
                }
                for (name, shape) in bodies {
                    let looks = Looks { outfit: ids.clone(), shape, ..base.clone() };
                    // At rest: the clips (most of a forge) don't move what's measured.
                    let Ok(m) = c.forge_at_rest(&looks) else { continue };
                    let m = &m;
                    let pos = crate::face::skinned(m);
                    let body: Vec<usize> =
                        m.nodes.iter().filter(|n| !n.name.starts_with("part.")).filter_map(|n| n.mesh).collect();
                    let top = outfit.iter().max_by_key(|p| LAYERS.iter().position(|l| *l == p.layer)).unwrap();
                    let item: Vec<usize> = m
                        .nodes
                        .iter()
                        .filter(|n| n.name.strip_prefix("part.") == Some(top.id.as_str()))
                        .filter_map(|n| n.mesh)
                        .collect();
                    out.push(Check {
                        base: key.clone(),
                        outfit: ids.clone(),
                        body: name,
                        fit: fit(m, &pos, &body, &item),
                    });
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quad(z: f32, s: f32) -> Primitive {
        // A square at height z facing +z (counter-clockwise from above), split in two.
        Primitive {
            positions: vec![[-s, -s, z], [s, -s, z], [s, s, z], [-s, s, z]],
            indices: vec![0, 1, 2, 0, 2, 3],
            triangles: 2,
            ..Primitive::default()
        }
    }

    #[test]
    fn a_covering_item_hides_the_skin_under_it_and_nothing_else() {
        let mut m = Model::default();
        // The body: a big square; the item: a small one 1 cm above its middle, and nothing
        // over its corners.
        m.meshes.push(vec![quad(0.0, 0.2)]);
        m.meshes.push(vec![quad(0.01, 0.5)]);
        hide_covered(&mut m, &[0], &[1]);
        assert_eq!(m.meshes[0][0].triangles, 0, "under the item");
        let mut m = Model::default();
        m.meshes.push(vec![quad(0.0, 0.2)]);
        m.meshes.push(vec![quad(0.01, 0.05)]);
        hide_covered(&mut m, &[0], &[1]);
        assert_eq!(m.meshes[0][0].triangles, 2, "the item covers none of the corners");
        // Too far out to cover.
        let mut m = Model::default();
        m.meshes.push(vec![quad(0.0, 0.2)]);
        m.meshes.push(vec![quad(0.2, 0.5)]);
        hide_covered(&mut m, &[0], &[1]);
        assert_eq!(m.meshes[0][0].triangles, 2);
    }

    #[test]
    fn a_neck_inside_an_open_collar_stays() {
        // Skin facing out (+x) at a neck's height, a collar's wall 3 cm outside it: covered, but
        // from above one looks down on it. With cloth over it too, or lower down, it goes.
        let wall = |x: f32, y0: f32, y1: f32| Primitive {
            positions: vec![[x, y0, 0.05], [x, y0, -0.05], [x, y1, -0.05], [x, y1, 0.05]],
            indices: vec![0, 1, 2, 0, 2, 3],
            triangles: 2,
            ..Primitive::default()
        };
        let lid = Primitive {
            positions: vec![[-0.2, 1.7, 0.2], [0.2, 1.7, 0.2], [0.2, 1.7, -0.2], [-0.2, 1.7, -0.2]],
            ..quad(0.0, 1.0)
        };
        let left = |cloth: Vec<Primitive>, neck: f32| {
            let mut m = Model::default();
            m.meshes.push(vec![wall(0.05, 1.5, 1.6)]);
            m.meshes.push(cloth);
            let seen = seen_into(&m, 0, &[1], neck);
            hide_covered(&mut m, &[0], &[1]);
            assert_eq!(m.meshes[0][0].triangles, 0, "covered");
            put_back(&mut m, 0, &seen);
            m.meshes[0][0].triangles
        };
        let collar = wall(0.08, 1.4, 1.61);
        assert_eq!(left(vec![collar.clone()], 1.45), 2);
        assert_eq!(left(vec![collar.clone(), lid], 1.45), 0);
        assert_eq!(left(vec![collar], 1.7), 0);
    }

    fn tube(r: f32, z0: f32, z1: f32) -> Primitive {
        // An open tube round the z axis, facing out: 16 sides, a ring every 5 cm.
        let (sides, rings) = (16u32, ((z1 - z0) / 0.05).round() as u32);
        let mut positions = Vec::new();
        for k in 0..=rings {
            for i in 0..sides {
                let a = std::f32::consts::TAU * i as f32 / sides as f32;
                positions.push([r * a.cos(), r * a.sin(), z0 + (z1 - z0) * k as f32 / rings as f32]);
            }
        }
        let mut indices = Vec::new();
        for k in 0..rings {
            for i in 0..sides {
                let (a, b) = (k * sides + i, k * sides + (i + 1) % sides);
                indices.extend([a, b, b + sides, a, b + sides, a + sides]);
            }
        }
        let triangles = indices.len() / 3;
        Primitive { positions, indices, triangles, ..Primitive::default() }
    }

    #[test]
    fn skin_that_clothes_enclose_goes_and_skin_in_an_opening_stays() {
        // A patch of skin facing a sleeve's wall 10 cm off, from the wall's inside.
        let mut wall = quad(0.1, 0.3);
        wall.indices = vec![0, 2, 1, 0, 3, 2];
        let mut m = Model::default();
        m.meshes.push(vec![quad(0.0, 0.05)]);
        m.meshes.push(vec![wall]);
        hide_covered(&mut m, &[0], &[1]);
        assert_eq!(m.meshes[0][0].triangles, 2, "the wall looks the other way: not covered");
        hide_enclosed(&mut m, &[0], &[1]);
        assert_eq!(m.meshes[0][0].triangles, 0, "enclosed");
        // The same patch with nothing before it.
        let mut m = Model::default();
        m.meshes.push(vec![quad(0.0, 0.05)]);
        m.meshes.push(vec![quad(-0.1, 0.3)]);
        hide_enclosed(&mut m, &[0], &[1]);
        assert_eq!(m.meshes[0][0].triangles, 2);
    }

    #[test]
    fn what_a_guard_that_moves_apart_covers_stays() {
        // A sleeve and a wider cuff over its middle.
        let worn = |apart| {
            let mut m = Model::default();
            m.meshes.push(vec![tube(0.05, 0.0, 0.8)]);
            m.meshes.push(vec![tube(0.07, 0.2, 0.6)]);
            layer(&mut m, &[0], &[1], 0.05, apart);
            m.meshes[0][0].triangles
        };
        assert!(worn(false) < tube(0.05, 0.0, 0.8).triangles, "a garment hides what's under it");
        assert_eq!(worn(true), tube(0.05, 0.0, 0.8).triangles);
    }

    #[test]
    fn trousers_go_into_a_boot_and_stay_out_above_it() {
        // Loose trousers (8 cm round) and a boot (5 cm round) up to 45 cm: what's in the boot's
        // height goes in under it and is hidden; well above its top, the trousers are as they were.
        let mut m = Model::default();
        m.meshes.push(vec![tube(0.08, 0.0, 0.8)]);
        m.meshes.push(vec![tube(0.05, 0.0, 0.45)]);
        tuck_in(&mut m, &[0], &[1]);
        let r = |v: &V3| (v[0] * v[0] + v[1] * v[1]).sqrt();
        for v in &m.meshes[0][0].positions {
            if v[2] < 0.4 {
                assert!(r(v) < 0.048, "{v:?} still outside the boot");
            } else if v[2] > 0.6 {
                assert!((r(v) - 0.08).abs() < 1e-4, "{v:?} moved, well above the boot");
            }
        }
        assert!(m.meshes[0][0].triangles < tube(0.08, 0.0, 0.8).triangles, "what's in the boot is hidden");
        // The boot keeps its shape.
        assert!(m.meshes[1][0].positions.iter().all(|v| (r(v) - 0.05).abs() < 1e-4));
    }
}
