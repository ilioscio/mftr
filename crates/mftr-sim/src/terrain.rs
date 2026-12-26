//! Things a champion sets into the world, and moving through and along terrain (25 §4.1).
//!
//! **Fixtures** are the anchored things: a raised wall, a tunnel, a mirror for shots. They have
//! an exact start and end on the integer timeline and are announced before they start, so a
//! client knows of a wall before its own champion could walk into it.
//!
//! A standing wall is terrain: [`Terrain`] patches the map with it, and everything that asks the
//! map (walking, paths, sight, blinks, bots) sees it without knowing it was raised.

use std::sync::Arc;

use crate::collision::{DIRECTIONS_16, constrained_move};
use crate::flight::{first_wall, left};
use crate::hash::StateSink;
use crate::map::{Map, closest_point_on_segment};
use crate::math::Vec2;
use crate::time::{SimDuration, SimTime};
use crate::world::{Team, UnitId};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FixtureKind {
    /// Raised stone from `a` to `b`, `radius` to each side: blocks walking and sight for all,
    /// and the other team's missiles if `stops_shots`.
    Wall { stops_shots: bool },
    /// A one-way passage: a champion of either team who walks into the mouth at `a` is carried to
    /// `b` at `speed`, through any wall between. Its owner's team gets a shield on the way.
    Tunnel { speed: f32, shield: f32 },
    /// Hangs at `a`: its owner's missiles that touch it fly on from there at the nearest enemy
    /// within `reach`, dealing `amp` times the damage. The first `uses` do.
    Mirror { reach: f32, amp: f32, uses: u8 },
    /// A planted anchor (`crate::anchor`): its owner's abilities come from here. Blocks nothing,
    /// nobody can hurt or move it; it ends when its owner takes it up.
    Anchor,
    /// Within `radius` no dash, blink, push or pull starts, for anybody.
    Hold,
    /// Water running to the middle, or `out`: its owner's team walks `with_pct` faster along it,
    /// the other `against_pct` slower against it. One that runs out took the place of one that ran
    /// in, which went slack at `turned`.
    Tide { with_pct: u8, against_pct: u8, out: bool, turned: SimTime },
}

/// How long the shield from riding an ally's tunnel lasts after coming out.
pub const TUNNEL_SHIELD: SimDuration = SimDuration::from_millis(2500);

/// Something set into the world at a place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fixture {
    pub id: u32,
    pub owner: UnitId,
    pub team: Team,
    pub a: Vec2,
    pub b: Vec2,
    pub radius: f32,
    /// It works from `from` until `until`; it's announced (and drawn coming) at once.
    pub from: SimTime,
    pub until: SimTime,
    pub slot: u8,
    pub cast_seq: u32,
    pub kind: FixtureKind,
}

impl Fixture {
    pub fn active(&self, t: SimTime) -> bool {
        t >= self.from && t < self.until
    }

    pub fn is_wall(&self) -> bool {
        matches!(self.kind, FixtureKind::Wall { .. })
    }

    /// A wall's outline.
    pub fn outline(&self) -> Vec<Vec2> {
        let d = (self.b - self.a).normalize_or_zero();
        let n = left(d) * self.radius;
        vec![self.a - n, self.b - n, self.b + n, self.a + n]
    }

    /// The point on it nearest `p` (its middle line).
    pub fn nearest(&self, p: Vec2) -> Vec2 {
        closest_point_on_segment(p, self.a, self.b)
    }

    pub fn hash_into(&self, h: &mut impl StateSink) {
        h.write_u32(self.id);
        h.write_u32(self.owner.0);
        h.write_u8(self.team as u8);
        for v in [self.a, self.b] {
            h.write_f32(v.x);
            h.write_f32(v.y);
        }
        h.write_f32(self.radius);
        h.write_u64(self.from.0);
        h.write_u64(self.until.0);
        h.write_u8(self.slot);
        match self.kind {
            FixtureKind::Wall { stops_shots } => {
                h.write_u8(0);
                h.write_u8(stops_shots as u8);
            }
            FixtureKind::Tunnel { speed, shield } => {
                h.write_u8(1);
                h.write_f32(speed);
                h.write_f32(shield);
            }
            FixtureKind::Mirror { reach, amp, uses } => {
                h.write_u8(2);
                h.write_f32(reach);
                h.write_f32(amp);
                h.write_u8(uses);
            }
            FixtureKind::Anchor => h.write_u8(3),
            FixtureKind::Hold => h.write_u8(4),
            FixtureKind::Tide { with_pct, against_pct, out, turned } => {
                h.write_u8(5);
                h.write_u8(with_pct);
                h.write_u8(against_pct);
                h.write_u8(out as u8);
                h.write_u64(turned.0);
            }
        }
    }
}

/// The map with the walls standing on it now, kept while they don't change. Re-simulation goes
/// back and forth over a wall's start and end, so the last few sets are remembered.
#[derive(Clone, Debug, Default)]
pub struct Terrain {
    /// The map without raised walls.
    base: Option<Arc<Map>>,
    patched: Vec<(Vec<[u32; 5]>, Arc<Map>)>,
}

/// Patched maps remembered.
const REMEMBERED: usize = 4;

impl Terrain {
    /// The map as `fixtures` leave it at `t`, given `current` (the map in use): `None` if that's
    /// it already.
    pub fn at(&mut self, current: &Arc<Map>, fixtures: &[Fixture], t: SimTime) -> Option<Arc<Map>> {
        let walls: Vec<&Fixture> = fixtures.iter().filter(|f| f.is_wall() && f.active(t)).collect();
        if walls.is_empty() {
            let base = self.base.take()?;
            self.base = Some(base.clone());
            return (!Arc::ptr_eq(&base, current)).then_some(base);
        }
        let base = self.base.get_or_insert_with(|| current.clone()).clone();
        let mut key: Vec<[u32; 5]> = walls
            .iter()
            .map(|f| [f.a.x.to_bits(), f.a.y.to_bits(), f.b.x.to_bits(), f.b.y.to_bits(), f.radius.to_bits()])
            .collect();
        key.sort_unstable();
        key.dedup();
        if let Some((_, m)) = self.patched.iter().find(|(k, _)| *k == key) {
            return (!Arc::ptr_eq(m, current)).then(|| m.clone());
        }
        // In key order, so the same walls give the same map however they were learned of.
        let outline = |k: &[u32; 5]| {
            walls
                .iter()
                .find(|f| [f.a.x, f.a.y, f.b.x, f.b.y, f.radius].map(f32::to_bits) == *k)
                .map(|f| f.outline())
                .unwrap_or_default()
        };
        let extra: Vec<Vec<Vec2>> = key.iter().map(outline).collect();
        let map = Arc::new(base.with_walls(&extra));
        if self.patched.len() >= REMEMBERED {
            self.patched.remove(0);
        }
        self.patched.push((key, map.clone()));
        Some(map)
    }

    /// The map without raised walls, given `current` (the map in use).
    pub fn ground<'a>(&'a self, current: &'a Arc<Map>) -> &'a Arc<Map> {
        self.base.as_ref().unwrap_or(current)
    }

    /// Another map was loaded: forget the old one.
    pub fn reset(&mut self) {
        *self = Terrain::default();
    }
}

/// The nearest open spot to `p` for a circle of `radius`: where a unit goes that a wall rose
/// under, or that stops flying over one.
pub fn nearest_open(map: &Map, p: Vec2, radius: f32) -> Vec2 {
    let open = |q: Vec2| map.walkable(q, radius) && map.in_bounds(q, radius);
    if open(p) {
        return p;
    }
    for ring in 1..=120 {
        let r = ring as f32 * 12.0;
        if let Some(d) = DIRECTIONS_16.iter().find(|d| open(p + **d * r)) {
            return p + *d * r;
        }
    }
    p
}

/// Where a move of `dist` along `dir` that passes through walls comes down: there, or, if that's
/// inside a wall, on its far side when at most `extra` farther, else as far as fits before it.
pub fn through_landing(map: &Map, from: Vec2, dir: Vec2, dist: f32, extra: f32, radius: f32) -> Vec2 {
    const STEP: f32 = 10.0;
    let open = |d: f32| {
        let p = from + dir * d;
        map.walkable(p, radius) && map.in_bounds(p, radius)
    };
    if open(dist) {
        return from + dir * dist;
    }
    let mut d = STEP;
    while d <= extra {
        if open(dist + d) {
            return from + dir * (dist + d);
        }
        d += STEP;
    }
    let mut d = dist - STEP;
    while d > 0.0 {
        if open(d) {
            return from + dir * d;
        }
        d -= STEP;
    }
    from
}

/// Whether a wall stands between `a` and `b`.
pub fn wall_between(map: &Map, a: Vec2, b: Vec2) -> bool {
    !map.line_of_sight(a, b)
}

/// Shoved `dist` along `dir`: where it ends, and whether a wall stopped it.
pub fn shove(map: &Map, from: Vec2, dir: Vec2, dist: f32, radius: f32) -> (Vec2, bool) {
    let to = from + dir * dist;
    match first_wall(map, from, to + dir * radius) {
        Some((tau, n)) => {
            // Back off along the way until the body no longer touches the wall.
            let hit = tau * (dist + radius);
            let facing = -(n.dot(dir));
            let back = if facing > 0.05 { radius / facing } else { radius };
            let mut d = (hit - back).clamp(0.0, dist);
            while d > 0.0 && !map.walkable(from + dir * d, radius - 0.5) {
                d = (d - 5.0).max(0.0);
            }
            (from + dir * d, true)
        }
        None if map.walkable(to, radius) => (to, false),
        // Grazing a corner: slide past it as a dash does.
        None => {
            let near = map.edges_within(from, dist + radius + 2.0);
            (constrained_move(from, dir * dist, radius, &[], &near), false)
        }
    }
}

/// The point on a wall nearest `p` within `reach`, if any.
pub fn nearest_wall(map: &Map, p: Vec2, reach: f32) -> Option<Vec2> {
    map.edges_within(p, reach)
        .into_iter()
        .map(|(a, b)| closest_point_on_segment(p, a, b))
        .map(|c| (c.distance(p), c))
        .filter(|(d, _)| *d <= reach)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, c)| c)
}

/// One stretch of skimming along a wall: from `pos` heading `dir`, `dist` units of travel that
/// keep to the wall's contour, around its corners. Returns the new position and heading.
pub fn skim(map: &Map, mut pos: Vec2, mut dir: Vec2, dist: f32, radius: f32) -> (Vec2, Vec2) {
    const STEP: f32 = 12.0;
    // How close the wall must be to hold on to it.
    let hold = radius + 30.0;
    let mut left_to_go = dist;
    while left_to_go > 0.0 {
        let step = left_to_go.min(STEP);
        left_to_go -= step;
        if let Some(c) = nearest_wall(map, pos, hold)
            && c.distance(pos) > 1e-3
            // Not when leaving it.
            && (pos - c).normalize_or_zero().dot(dir) < 0.35
        {
            // Along the wall, the way we were going.
            let out = (pos - c).normalize_or_zero();
            let along = left(out);
            dir = if along.dot(dir) >= 0.0 { along } else { -along };
            let want = pos + dir * step;
            // Then back to a body's width from it, so the next step still holds.
            let target = match nearest_wall(map, want, hold + STEP) {
                Some(c) if c.distance(want) > 1e-3 => c + (want - c).normalize_or_zero() * (radius + 1.0),
                _ => want,
            };
            let near = map.edges_within(pos, step * 2.0 + radius + 2.0);
            pos = constrained_move(pos, target - pos, radius, &[], &near);
        } else {
            let near = map.edges_within(pos, step + radius + 2.0);
            pos = constrained_move(pos, dir * step, radius, &[], &near);
        }
    }
    (pos, dir)
}

/// Points along the wall nearest `p` (within `reach`), `count` of them `gap` apart and `off` from
/// it, the middle one nearest `p`. Empty when there's no wall there.
pub fn contour(map: &Map, p: Vec2, reach: f32, count: usize, gap: f32, off: f32) -> Vec<Vec2> {
    let Some(c) = nearest_wall(map, p, reach) else { return Vec::new() };
    let out = (p - c).normalize_or_zero();
    // Clicked on the wall itself: whichever side is open.
    let out = if out == Vec2::ZERO || !map.walkable(c + out * off, off * 0.5) {
        match DIRECTIONS_16.iter().find(|d| map.walkable(c + **d * off, off * 0.5)) {
            Some(d) => *d,
            None => return Vec::new(),
        }
    } else {
        out
    };
    let start = c + out * off;
    let mut points = vec![start];
    for (side, n) in [(1.0, count / 2), (-1.0, (count.max(1) - 1) / 2)] {
        let (mut at, mut dir) = (start, left(out) * side);
        for _ in 0..n {
            (at, dir) = skim(map, at, dir, gap, off - 1.0);
            // Around a tight end the contour can stop: no two clouds in one place.
            if points.iter().any(|q| q.distance(at) < gap * 0.4) {
                break;
            }
            points.push(at);
        }
    }
    points
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::MapId;

    fn rect(x0: f32, y0: f32, x1: f32, y1: f32) -> Vec<Vec2> {
        vec![Vec2::new(x0, y0), Vec2::new(x1, y0), Vec2::new(x1, y1), Vec2::new(x0, y1)]
    }

    fn block() -> Map {
        Map::new(MapId::Custom, vec![rect(900.0, 900.0, 1300.0, 1300.0)], Vec::new(), Some(Vec2::new(3000.0, 2000.0)))
    }

    fn wall(a: Vec2, b: Vec2, from: u64, until: u64) -> Fixture {
        Fixture {
            id: 1,
            owner: UnitId(1),
            team: Team::Blue,
            a,
            b,
            radius: 40.0,
            from: SimTime(from),
            until: SimTime(until),
            slot: 1,
            cast_seq: 1,
            kind: FixtureKind::Wall { stops_shots: true },
        }
    }

    /// A patched map answers like one built with the wall from the start.
    #[test]
    fn a_patched_map_is_the_map_with_the_wall() {
        let base = block();
        let f = wall(Vec2::new(1700.0, 400.0), Vec2::new(1900.0, 1200.0), 0, 10);
        let patched = base.with_walls(&[f.outline()]);
        let built = Map::new(
            MapId::Custom,
            vec![rect(900.0, 900.0, 1300.0, 1300.0), f.outline()],
            Vec::new(),
            Some(Vec2::new(3000.0, 2000.0)),
        );
        for i in 0..60 {
            for j in 0..40 {
                let p = Vec2::new(i as f32 * 50.0 + 12.0, j as f32 * 50.0 + 12.0);
                assert_eq!(patched.walkable(p, 35.0), built.walkable(p, 35.0), "{p:?}");
                let q = Vec2::new(3000.0 - p.x, p.y);
                assert_eq!(patched.line_of_sight(p, q), built.line_of_sight(p, q));
            }
        }
        let (a, b) = (Vec2::new(1500.0, 800.0), Vec2::new(2200.0, 800.0));
        let path = patched.find_path(a, b);
        assert!(path.len() > 1, "goes around");
        assert_eq!(path, built.find_path(a, b));
        assert_eq!(base.find_path(a, b), vec![b]);
        // A goal under the new wall snaps to open ground.
        let under = patched.find_path(a, Vec2::new(1800.0, 800.0));
        assert!(patched.walkable(*under.last().unwrap(), 34.0));
    }

    #[test]
    fn terrain_follows_the_clock_both_ways() {
        let base = Arc::new(block());
        let fx = [wall(Vec2::new(1700.0, 400.0), Vec2::new(1700.0, 1200.0), 100, 200)];
        let mut t = Terrain::default();
        assert!(t.at(&base, &fx, SimTime(50)).is_none());
        let up = t.at(&base, &fx, SimTime(100)).expect("raised");
        assert!(!up.walkable(Vec2::new(1700.0, 800.0), 35.0));
        assert!(t.at(&up, &fx, SimTime(150)).is_none(), "unchanged");
        let down = t.at(&up, &fx, SimTime(200)).expect("fallen");
        assert!(Arc::ptr_eq(&down, &base));
        // Re-simulating back into it finds the same map.
        assert!(Arc::ptr_eq(&t.at(&down, &fx, SimTime(150)).unwrap(), &up));
    }

    #[test]
    fn landings_beyond_and_before_a_wall() {
        let m = block();
        let (from, d) = (Vec2::new(800.0, 1100.0), Vec2::new(1.0, 0.0));
        let far = through_landing(&m, from, d, 400.0, 200.0, 35.0);
        assert!(far.x >= 1335.0 && far.x < 1350.0, "{far:?}");
        let near = through_landing(&m, from, d, 300.0, 100.0, 35.0);
        assert!(near.x <= 865.0 && near.x > 850.0, "{near:?}");
        assert_eq!(through_landing(&m, from, -d, 400.0, 0.0, 35.0), Vec2::new(400.0, 1100.0));
        let p = nearest_open(&m, Vec2::new(1200.0, 1100.0), 35.0);
        assert!(m.walkable(p, 35.0) && p.distance(Vec2::new(1200.0, 1100.0)) < 160.0, "{p:?}");
    }

    #[test]
    fn a_shove_stops_at_a_wall_and_says_so() {
        let m = block();
        let (to, wall) = shove(&m, Vec2::new(700.0, 1100.0), Vec2::new(1.0, 0.0), 300.0, 35.0);
        assert!(wall && to.x > 855.0 && to.x <= 865.1, "{to:?}");
        let (to, wall) = shove(&m, Vec2::new(300.0, 1100.0), Vec2::new(1.0, 0.0), 300.0, 35.0);
        assert!(!wall && to == Vec2::new(600.0, 1100.0));
    }

    #[test]
    fn skimming_follows_the_contour_around_a_corner() {
        let m = block();
        // Along the left face upward, over the top.
        let (mut p, mut d) = (Vec2::new(864.0, 1000.0), Vec2::new(0.0, 1.0));
        for _ in 0..20 {
            (p, d) = skim(&m, p, d, 30.0, 35.0);
            assert!(m.walkable(p, 34.0), "{p:?}");
        }
        assert!(p.x > 1000.0 && p.y > 1320.0 && p.y < 1350.0 && d.x > 0.99, "{p:?} {d:?}");
    }

    #[test]
    fn a_contour_hugs_its_wall() {
        let m = block();
        let pts = contour(&m, Vec2::new(850.0, 1200.0), 200.0, 5, 160.0, 90.0);
        assert_eq!(pts.len(), 5);
        for p in &pts {
            let c = nearest_wall(&m, *p, 300.0).unwrap();
            assert!((c.distance(*p) - 90.0).abs() < 12.0, "{p:?}");
        }
        assert!(contour(&m, Vec2::new(300.0, 300.0), 100.0, 5, 160.0, 90.0).is_empty());
    }

    /// What raising a wall costs on the 5v5 map: `cargo test --release -p mftr-sim -- --ignored
    /// --nocapture patch_bench`.
    #[test]
    #[ignore]
    fn patch_bench() {
        let m = MapId::Crossroads.shared();
        let f = wall(Vec2::new(7000.0, 7000.0), Vec2::new(7300.0, 7200.0), 0, 1);
        let t = std::time::Instant::now();
        for _ in 0..100 {
            std::hint::black_box(m.with_walls(&[f.outline()]));
        }
        println!("{:.3} ms a wall", t.elapsed().as_secs_f64() * 10.0);
    }
}
