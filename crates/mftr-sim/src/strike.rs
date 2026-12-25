//! Strikes (25 §4.3): a weapon's reach as a shape on the ground. The caster winds up (its aim
//! shown to everyone), may step forward meanwhile, and everything inside the shape is hit at the
//! same instant. A strike can have a sweet spot: a smaller shape that hits harder.

use crate::ability::{Cc, Damage, reaction_needed};
use crate::map::dist_point_segment;
use crate::math::Vec2;
use crate::time::{SUBTICKS_PER_SECOND, SimDuration};

/// A shape on the ground in front of whoever strikes, along its aim.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    /// From `from` to `to` units ahead, `half_width` to each side.
    Rect { from: f32, to: f32, half_width: f32 },
    /// From the striker out to `radius`, `angle` degrees wide (at most 180).
    Cone { radius: f32, angle: f32 },
    /// The outer part of a cone, from `from` on.
    Arc { from: f32, radius: f32, angle: f32 },
    /// A circle `ahead` units in front.
    Circle { ahead: f32, radius: f32 },
}

/// The part of a strike that hits hardest.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sweet {
    pub shape: Shape,
    /// Multiplies the damage.
    pub amp: f32,
    /// Instead of the strike's own.
    pub cc: Cc,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Strike {
    pub windup: SimDuration,
    pub shape: Shape,
    pub damage: Damage,
    pub cc: Cc,
    pub sweet: Option<Sweet>,
    /// The caster moves this far toward the cursor during the windup (walls stop it).
    pub step: f32,
    /// Thrown back this far after it, over walls.
    pub kick: f32,
    /// Hits only the nearest champion in it.
    pub first: bool,
    /// The caster goes along with whoever it pushes.
    pub follow: bool,
}

impl Strike {
    /// The narrowest way out of the shape: across it, or out of its far end.
    pub fn reaction_needed(&self) -> f32 {
        reaction_needed(self.shape.half_width())
    }

    pub fn reaction_time(&self) -> f32 {
        self.windup.0 as f32 / SUBTICKS_PER_SECOND as f32
    }

    /// The farthest point it reaches from where the caster began.
    pub fn reach(&self) -> f32 {
        self.step + self.shape.reach()
    }
}

/// Cosine and sine of `degrees` in 0–90, by their series: only basic arithmetic, so the same on
/// every machine (see `math`). Good to 1e-6.
pub fn cos_sin(degrees: f32) -> (f32, f32) {
    let x = degrees.clamp(0.0, 90.0) as f64 * (core::f64::consts::PI / 180.0);
    let x2 = x * x;
    let cos = 1.0 - x2 / 2.0 * (1.0 - x2 / 12.0 * (1.0 - x2 / 30.0 * (1.0 - x2 / 56.0 * (1.0 - x2 / 90.0))));
    let sin = x * (1.0 - x2 / 6.0 * (1.0 - x2 / 20.0 * (1.0 - x2 / 42.0 * (1.0 - x2 / 72.0 * (1.0 - x2 / 110.0)))));
    (cos as f32, sin as f32)
}

impl Shape {
    /// Whether a circle of `radius` at `p` touches the shape of a striker at `origin` aiming
    /// along the unit vector `dir`.
    pub fn touches(&self, origin: Vec2, dir: Vec2, p: Vec2, radius: f32) -> bool {
        let rel = p - origin;
        let (x, y) = (rel.dot(dir), rel.x * -dir.y + rel.y * dir.x);
        match *self {
            Shape::Rect { from, to, half_width } => {
                let (dx, dy) = (x - x.clamp(from, to), y - y.clamp(-half_width, half_width));
                dx * dx + dy * dy <= radius * radius
            }
            Shape::Circle { ahead, radius: r } => {
                let (dx, reach) = (x - ahead, r + radius);
                dx * dx + y * y <= reach * reach
            }
            Shape::Arc { from, radius: r, angle } => {
                x * x + y * y >= (from - radius).max(0.0) * (from - radius).max(0.0)
                    && Shape::Cone { radius: r, angle }.touches(origin, dir, p, radius)
            }
            Shape::Cone { radius: r, angle } => {
                let reach = r + radius;
                if x * x + y * y > reach * reach {
                    return false;
                }
                let (c, s) = cos_sin(angle * 0.5);
                let (y, edge) = (y.abs(), Vec2::new(c * r, s * r));
                // Between the edges, or touching the nearer one.
                (x * s >= y * c && x >= 0.0) || dist_point_segment(Vec2::new(x, y), Vec2::ZERO, edge) <= radius
            }
        }
    }

    /// `k` times as large.
    pub fn grown(self, k: f32) -> Shape {
        match self {
            Shape::Rect { from, to, half_width } => Shape::Rect { from, to: to * k, half_width: half_width * k },
            Shape::Cone { radius, angle } => Shape::Cone { radius: radius * k, angle },
            Shape::Arc { from, radius, angle } => Shape::Arc { from: from * k, radius: radius * k, angle },
            Shape::Circle { ahead, radius } => Shape::Circle { ahead: ahead * k, radius: radius * k },
        }
    }

    pub fn reach(&self) -> f32 {
        match *self {
            Shape::Rect { to, .. } => to,
            Shape::Cone { radius, .. } | Shape::Arc { radius, .. } => radius,
            Shape::Circle { ahead, radius } => ahead + radius,
        }
    }

    /// Half the shape's narrowest extent: how far a target in its middle has to walk.
    pub fn half_width(&self) -> f32 {
        match *self {
            Shape::Rect { from, to, half_width } => half_width.min((to - from) * 0.5),
            Shape::Circle { radius, .. } => radius,
            Shape::Arc { from, radius, .. } => (radius - from) * 0.5,
            Shape::Cone { radius, angle } => {
                let (_, s) = cos_sin(angle * 0.5);
                (radius * 0.6 * s).min(radius * 0.5)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const O: Vec2 = Vec2::new(100.0, 100.0);
    const D: Vec2 = Vec2::new(0.6, 0.8);

    fn at(x: f32, y: f32) -> Vec2 {
        O + D * x + crate::flight::left(D) * y
    }

    #[test]
    #[allow(clippy::disallowed_methods)] // the library is what it's checked against
    fn series_match_the_library() {
        for d in 0..=90 {
            let (c, s) = cos_sin(d as f32);
            let r = (d as f64).to_radians();
            assert!((c as f64 - r.cos()).abs() < 1e-5 && (s as f64 - r.sin()).abs() < 1e-5, "{d}: {c} {s}");
        }
    }

    #[test]
    fn a_rect_reaches_its_edges_and_no_farther() {
        let r = Shape::Rect { from: 50.0, to: 400.0, half_width: 60.0 };
        for (x, y, hit) in [
            (200.0, 0.0, true),
            (200.0, 120.0, true),
            (200.0, 130.0, false),
            (460.0, 0.0, true),
            (470.0, 0.0, false),
            (-10.0, 0.0, true),
            (-20.0, 0.0, false),
            // The corner is round: a target off both edges is out.
            (450.0, 110.0, false),
        ] {
            assert_eq!(r.touches(O, D, at(x, y), 65.0), hit, "{x} {y}");
        }
    }

    #[test]
    fn a_cone_and_a_circle() {
        let c = Shape::Cone { radius: 400.0, angle: 90.0 };
        for (x, y, hit) in [
            (300.0, 0.0, true),
            (300.0, 290.0, true),
            (460.0, 0.0, true),
            (470.0, 0.0, false),
            (100.0, 180.0, true),
            (0.0, 200.0, false),
            (-60.0, 0.0, true),
            (-70.0, 0.0, false),
        ] {
            assert_eq!(c.touches(O, D, at(x, y), 65.0), hit, "{x} {y}");
        }
        let k = Shape::Circle { ahead: 300.0, radius: 100.0 };
        assert!(k.touches(O, D, at(300.0, 160.0), 65.0) && !k.touches(O, D, at(300.0, 170.0), 65.0));
        assert_eq!(k.reach(), 400.0);
    }
}
