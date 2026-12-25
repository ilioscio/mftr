//! How a skillshot flies (25 §4.2): small parts that combine on any `LineSkillshot`. A missile
//! can pierce, swing out in an arc, roll and gather speed, stop at walls, bank off them or fly
//! farther over them, split to both sides, jump on to the next enemy, come back, and burst where
//! it ends.
//!
//! **Every path stays a closed form** of the missile's spawn parameters (03a §6): what a wall,
//! a hit or a split changes is a *new* missile from that point, so clients draw exactly what the
//! server judges. A missile's position after flying `x` units along its aim is
//! `origin + dir·x + side·(lean·x + bend·x²)`, which is closed under starting later
//! ([`rebase`]): an enemy that sees it only part way learns nothing about where it came from.

use crate::ability::Cc;
use crate::map::{Map, segments_intersect};
use crate::math::Vec2;

/// What terrain does to a missile.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum WallRule {
    /// Flies over walls as if they weren't there (every skillshot before doc 25).
    #[default]
    Ignore,
    /// Ends at the first wall.
    Stop,
    /// Banks off up to `times` walls: each one gives back `refill` of the full range and
    /// multiplies the damage by `amp`.
    Bank { times: u8, refill: f32, amp: f32 },
    /// Distance flown over walls costs only `cost` of itself.
    Soar { cost: f32 },
}

/// Splitting to both sides at a right angle: on the first hit, at the end of the flight, or when
/// the caster recasts.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Split {
    /// How far the halves fly; 0: doesn't split.
    pub range: f32,
    /// Share of the damage each half deals.
    pub share: f32,
}

/// A chained shot takes at least this long from one enemy to the next (seconds): among enemies
/// who stand close it waits where it struck, or its jumps would be one flash nobody can read.
pub const JUMP_SECONDS: f32 = 0.125;

/// Jumping on to the nearest other enemy after a hit.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Chain {
    pub count: u8,
    /// How far the next enemy may be from the one struck.
    pub reach: f32,
    /// The damage is multiplied by this at each jump.
    pub share: f32,
    /// May strike the same enemy again (not twice in a row).
    pub again: bool,
}

/// An explosion where the missile ends (a hit, a wall or its full range).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Burst {
    /// 0: none.
    pub radius: f32,
    /// Share of the missile's damage. A missile that bursts and doesn't pierce deals its damage
    /// only here.
    pub share: f32,
    pub cc: Cc,
    /// Instead of `cc`, when it's a wall it burst against (`Cc::None`: no difference).
    pub wall_cc: Cc,
}

impl Burst {
    pub const NONE: Burst = Burst { radius: 0.0, share: 0.0, cc: Cc::None, wall_cc: Cc::None };
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flight {
    /// Passes through units, each hit once.
    pub pierce: bool,
    /// Swings out this far to the caster's left at mid flight and back onto the aim at its end.
    pub bow: f32,
    /// Ends at the aimed point instead of its full range.
    pub to_point: bool,
    /// Gathers speed, units per second per second.
    pub accel: f32,
    pub walls: WallRule,
    pub split: Split,
    pub chain: Chain,
    /// Flies back to its caster from where it ends, hitting again.
    pub returns: bool,
    /// A wall it ends at pulls its caster in.
    pub grapple: bool,
    pub burst: Burst,
}

impl Flight {
    /// Straight, and gone at its first hit: every skillshot before doc 25.
    pub const NONE: Flight = Flight {
        pierce: false,
        bow: 0.0,
        to_point: false,
        accel: 0.0,
        walls: WallRule::Ignore,
        split: Split { range: 0.0, share: 0.0 },
        chain: Chain { count: 0, reach: 0.0, share: 0.0, again: false },
        returns: false,
        grapple: false,
        burst: Burst::NONE,
    };

    pub fn is_none(&self) -> bool {
        *self == Flight::NONE
    }

    /// Something about it depends on walls.
    pub fn minds_walls(&self) -> bool {
        self.walls != WallRule::Ignore
    }
}

impl Default for Flight {
    fn default() -> Self {
        Flight::NONE
    }
}

/// The vector 90° to the left of `d` (counter-clockwise, +y up).
pub fn left(d: Vec2) -> Vec2 {
    Vec2::new(-d.y, d.x)
}

/// `(lean, bend)` of an arc that swings out `bow` and is back on the aim after `range`.
pub fn arc(bow: f32, range: f32) -> (f32, f32) {
    if bow == 0.0 || range <= 0.0 { (0.0, 0.0) } else { (4.0 * bow / range, -4.0 * bow / (range * range)) }
}

/// How far along its aim a missile is after `secs`.
pub fn travelled(speed: f32, accel: f32, secs: f32) -> f32 {
    speed * secs + 0.5 * accel * secs * secs
}

/// Seconds to fly `dist` along the aim.
pub fn time_to(speed: f32, accel: f32, dist: f32) -> f32 {
    if accel <= 0.0 {
        dist / speed
    } else {
        // v·t + a·t²/2 = d, in the form that doesn't cancel.
        2.0 * dist / (speed + (speed * speed + 2.0 * accel * dist).sqrt())
    }
}

/// Offset from the origin after `x` units along the aim.
pub fn offset(dir: Vec2, lean: f32, bend: f32, x: f32) -> Vec2 {
    if lean == 0.0 && bend == 0.0 {
        return dir * x;
    }
    dir * x + left(dir) * (lean * x + bend * x * x)
}

/// The heading after `x` units along the aim (unit length).
pub fn heading(dir: Vec2, lean: f32, bend: f32, x: f32) -> Vec2 {
    if lean == 0.0 && bend == 0.0 {
        return dir;
    }
    (dir + left(dir) * (lean + 2.0 * bend * x)).normalize_or_zero()
}

/// The lean of the same path started `x` units in (its bend doesn't change).
pub fn rebase(lean: f32, bend: f32, x: f32) -> f32 {
    lean + 2.0 * bend * x
}

/// The first wall edge crossed going from `a` to `b`: the share of the way there, and the
/// edge's normal facing `a`.
pub fn first_wall(map: &Map, a: Vec2, b: Vec2) -> Option<(f32, Vec2)> {
    let mid = a.lerp(b, 0.5);
    let reach = a.distance(b) * 0.5 + 1.0;
    let d = b - a;
    let mut best: Option<(f32, Vec2)> = None;
    for (p, q) in map.edges_within(mid, reach) {
        if !segments_intersect(a, b, p, q) {
            continue;
        }
        let e = q - p;
        let den = d.x * e.y - d.y * e.x;
        if den == 0.0 {
            continue;
        }
        let w = p - a;
        let tau = ((w.x * e.y - w.y * e.x) / den).clamp(0.0, 1.0);
        if best.is_none_or(|(t, _)| tau < t) {
            let n = left(e).normalize_or_zero();
            best = Some((tau, if n.dot(d) > 0.0 { -n } else { n }));
        }
    }
    best
}

/// `d` mirrored off a surface with normal `n`.
pub fn mirrored(d: Vec2, n: Vec2) -> Vec2 {
    (d - n * (2.0 * d.dot(n))).normalize_or_zero()
}

/// How far a missile with `range` gets from `from` along `dir` when flying over walls costs only
/// `cost` of the distance (in steps of 25 u, and never past three times its range).
pub fn soaring_range(map: &Map, from: Vec2, dir: Vec2, range: f32, cost: f32) -> f32 {
    const STEP: f32 = 25.0;
    let (mut left, mut at) = (range, 0.0);
    while left > 0.0 && at < range * 3.0 {
        let over = !map.walkable(from + dir * (at + STEP * 0.5), 0.0);
        let spend = if over { STEP * cost } else { STEP };
        if spend > left {
            // The last bit of a step.
            return at + STEP * left / spend;
        }
        left -= spend;
        at += STEP;
    }
    at
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::MapId;

    fn walled() -> Map {
        let w = vec![Vec2::new(500.0, 0.0), Vec2::new(600.0, 0.0), Vec2::new(600.0, 1000.0), Vec2::new(500.0, 1000.0)];
        Map::new(MapId::Custom, vec![w], Vec::new(), Some(Vec2::new(2000.0, 1000.0)))
    }

    #[test]
    fn an_arc_swings_out_and_comes_back() {
        let d = Vec2::new(1.0, 0.0);
        let (lean, bend) = arc(200.0, 1000.0);
        assert!((offset(d, lean, bend, 500.0) - Vec2::new(500.0, 200.0)).length() < 0.01);
        assert!((offset(d, lean, bend, 1000.0) - Vec2::new(1000.0, 0.0)).length() < 0.01);
        assert!(heading(d, lean, bend, 0.0).y > 0.5 && heading(d, lean, bend, 1000.0).y < -0.5);
        // Started later, it's the same path.
        let (x0, x) = (300.0, 450.0);
        let late = offset(d, lean, bend, x0) + offset(d, rebase(lean, bend, x0), bend, x);
        assert!((late - offset(d, lean, bend, x0 + x)).length() < 0.01);
    }

    #[test]
    fn a_rolling_missile_gathers_speed() {
        let t = time_to(400.0, 800.0, 1000.0);
        assert!((travelled(400.0, 800.0, t) - 1000.0).abs() < 0.01);
        assert!(t < 1000.0 / 400.0);
        assert_eq!(time_to(500.0, 0.0, 1000.0), 2.0);
    }

    #[test]
    fn walls_are_found_and_mirror_a_path() {
        let m = walled();
        let (tau, n) = first_wall(&m, Vec2::new(300.0, 500.0), Vec2::new(700.0, 700.0)).unwrap();
        assert!((tau - 0.5).abs() < 1e-3, "{tau}");
        assert_eq!(n, Vec2::new(-1.0, 0.0));
        let d = mirrored(Vec2::new(0.6, 0.8), n);
        assert!((d - Vec2::new(-0.6, 0.8)).length() < 1e-5);
        assert!(first_wall(&m, Vec2::new(100.0, 500.0), Vec2::new(400.0, 500.0)).is_none());
    }

    #[test]
    fn soaring_flies_farther_over_walls() {
        let m = walled();
        let d = Vec2::new(1.0, 0.0);
        let over = soaring_range(&m, Vec2::new(300.0, 500.0), d, 400.0, 0.25);
        assert!((over - 475.0).abs() < 13.0, "{over}");
        assert_eq!(soaring_range(&m, Vec2::new(700.0, 500.0), d, 400.0, 0.25), 400.0);
    }
}
