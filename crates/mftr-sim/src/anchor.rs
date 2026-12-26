//! An anchor and the ground it holds (docs/design/new-champion-kedge.md): the effects of a kit
//! whose abilities come from where its anchor stands, and the rules of the two kinds of ground it
//! makes. How the step plays them is `world::mooring`.
//!
//! The anchor is in its owner's hands or planted. That's the owner's own state (`Kit::anchor`), so
//! prediction has it; a [`FixtureKind::Anchor`] shows it to everybody else. While it's planted the
//! owner's abilities are their `empowered` selves, and start from it (`Unit::cast_from`).

use crate::ability::{Cc, Damage, Effect};
use crate::data::{DataError, Fields, Line, cc_field, cc_or, damage, ms_of, write_damage};
use crate::math::Vec2;
use crate::terrain::{Fixture, FixtureKind};
use crate::time::{SUBTICKS, SimDuration, SimTime};
use crate::world::Team;

/// How near a planted anchor its owner takes it up, just by being there.
pub const TAKE_UP: f32 = 110.0;
/// When a planted anchor ends by itself: never (and a time that can be sent and added to).
pub const NEVER: SimTime = SimTime((1 << 31) * SUBTICKS as u64);
/// Walking within 60 degrees of straight along a tide counts as with it (or against it); anything
/// else is across. The cosine.
const ALONG: f32 = 0.5;
/// Nearer its middle than this a tide pulls nowhere.
const SLACK: f32 = 60.0;

/// Throw the anchor to a point, over anything: it lands after `delay`, hurts whoever is within
/// `radius`, and stays planted there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moor {
    pub windup: SimDuration,
    pub range: f32,
    pub radius: f32,
    pub delay: SimDuration,
    pub damage: Damage,
    pub cc: Cc,
}

/// Haul oneself to the planted anchor, from up to `range`, over walls; it's in hand on arrival.
/// A root or a stun ends it on the way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HaulIn {
    pub range: f32,
    pub speed: f32,
}

/// Ground nobody can leave but by walking: no dash, blink, push or pull starts on it. It's shown
/// for `delay` before it holds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hold {
    pub radius: f32,
    pub delay: SimDuration,
    pub duration: SimDuration,
}

/// Water running to the middle of a ring: the caster's side walks in faster, the other side walks
/// out slower. [`Turn`], its recast, sends it the other way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tide {
    pub radius: f32,
    pub delay: SimDuration,
    pub duration: SimDuration,
    pub with_pct: u8,
    pub against_pct: u8,
}

/// The tide goes slack at once, and runs outward after `delay`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Turn {
    pub delay: SimDuration,
}

/// The names [`effect`] takes.
pub const EFFECTS: [&str; 5] = ["Moor", "HaulIn", "Hold", "Tide", "Turn"];

pub(crate) fn effect(kind: &str, f: &mut Fields) -> Result<Option<Effect>, DataError> {
    Ok(Some(match kind {
        "Moor" => Effect::Moor(Moor {
            windup: f.ms("windup_ms")?,
            range: f.f32("range")?,
            radius: f.f32("radius")?,
            delay: f.ms("delay_ms")?,
            damage: {
                let (v, a) = f.req("damage")?;
                damage(v, &a)?
            },
            cc: cc_or(f)?,
        }),
        "HaulIn" => Effect::HaulIn(HaulIn { range: f.f32("range")?, speed: f.f32("speed")? }),
        "Hold" => {
            Effect::Hold(Hold { radius: f.f32("radius")?, delay: f.ms("delay_ms")?, duration: f.ms("duration_ms")? })
        }
        "Tide" => Effect::Tide(Tide {
            radius: f.f32("radius")?,
            delay: f.ms("delay_ms")?,
            duration: f.ms("duration_ms")?,
            with_pct: f.int("with_pct", 100)? as u8,
            against_pct: f.int("against_pct", 90)? as u8,
        }),
        "Turn" => Effect::Turn(Turn { delay: f.ms("delay_ms")? }),
        _ => return Ok(None),
    }))
}

pub(crate) fn write_effect(e: &Effect) -> Option<String> {
    let mut l = Line::new();
    Some(match *e {
        Effect::Moor(m) => {
            l.put("windup_ms", ms_of(m.windup)).put("range", m.range).put("radius", m.radius);
            l.put("delay_ms", ms_of(m.delay)).put("damage", write_damage(&m.damage));
            cc_field(&mut l, m.cc);
            l.wrap("Moor")
        }
        Effect::HaulIn(h) => l.put("range", h.range).put("speed", h.speed).wrap("HaulIn"),
        Effect::Hold(h) => {
            l.put("radius", h.radius).put("delay_ms", ms_of(h.delay)).put("duration_ms", ms_of(h.duration)).wrap("Hold")
        }
        Effect::Tide(t) => l
            .put("radius", t.radius)
            .put("delay_ms", ms_of(t.delay))
            .put("duration_ms", ms_of(t.duration))
            .put("with_pct", t.with_pct)
            .put("against_pct", t.against_pct)
            .wrap("Tide"),
        Effect::Turn(t) => l.put("delay_ms", ms_of(t.delay)).wrap("Turn"),
        _ => return None,
    })
}

/// The ground that keeps whoever stands at `p` from being moved, at `t`: friend, foe or its maker.
pub fn held(fixtures: &[Fixture], p: Vec2, t: SimTime) -> Option<&Fixture> {
    fixtures.iter().find(|f| f.kind == FixtureKind::Hold && f.active(t) && p.distance(f.a) <= f.radius)
}

/// Whether the tide `f` has been turned by `t`: its successor is on its way.
pub fn slack(fixtures: &[Fixture], f: &Fixture, t: SimTime) -> bool {
    matches!(f.kind, FixtureKind::Tide { out: false, .. })
        && fixtures.iter().any(|g| {
            g.owner == f.owner
                && matches!(g.kind, FixtureKind::Tide { out: true, turned, .. } if turned <= t && turned >= f.from)
        })
}

/// What the tides make of the pace of somebody of `team` at `p` walking along the unit vector
/// `dir`: a factor. This is the simpler current: it only helps its own side and only hinders the
/// other, so nobody is ever slowed by a friend's or sped up by an enemy's.
pub fn current(fixtures: &[Fixture], team: Team, p: Vec2, dir: Vec2, t: SimTime) -> f32 {
    let mut k = 1.0;
    for f in fixtures {
        let FixtureKind::Tide { with_pct, against_pct, out, .. } = f.kind else { continue };
        let way = f.a - p;
        let far = way.length();
        if !f.active(t) || far > f.radius || far < SLACK || slack(fixtures, f, t) {
            continue;
        }
        let along = dir.dot(way * (1.0 / far)) * if out { -1.0 } else { 1.0 };
        if team == f.team && along >= ALONG {
            k *= 1.0 + with_pct as f32 / 100.0;
        } else if team != f.team && along <= -ALONG {
            k *= 1.0 - against_pct as f32 / 100.0;
        }
    }
    k
}
