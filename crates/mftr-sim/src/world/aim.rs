//! What a press would do, before it's made (25 §8): the shapes an ability aimed at a point would
//! have. The cast runs on a copy of the caster through the step's own code (`try_cast`,
//! `fire_due`, `geo::aftermath`), so a preview can't disagree with what the cast then does.

use super::geo::{End, Snag};
use super::*;
use crate::strike::Shape;
use crate::terrain::FixtureKind;

/// What a piece of a preview stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AimRole {
    /// It hits here.
    Hit,
    /// It may go on here: a split's halves, off a trinket.
    Then,
    /// Where a strike hits hardest.
    Sweet,
    /// Stone, a tunnel, a trinket or mist will be here.
    Place,
    /// The caster's way, and where it ends.
    Way,
    Land,
    /// Who it would take.
    Target,
    /// How far it reaches.
    Reach,
}

impl AimRole {
    pub fn key(self) -> &'static str {
        match self {
            AimRole::Hit => "hit",
            AimRole::Then => "then",
            AimRole::Sweet => "sweet",
            AimRole::Place => "place",
            AimRole::Way => "way",
            AimRole::Land => "land",
            AimRole::Target => "target",
            AimRole::Reach => "reach",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum AimShape {
    /// Everything within `radius` of the line through `points` (0: just the line).
    Path {
        points: Vec<Vec2>,
        radius: f32,
    },
    Circle {
        center: Vec2,
        radius: f32,
    },
    /// Everything within `radius` of any of them.
    Discs {
        centers: Vec<Vec2>,
        radius: f32,
    },
    /// A corner list.
    Area {
        corners: Vec<Vec2>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct AimPiece {
    pub role: AimRole,
    pub shape: AimShape,
}

/// The most legs of a shot that are followed (banks, trinkets, a return).
const LEGS: usize = 12;
/// Corners along half the arc of a cone.
const ARC: usize = 8;

/// Whether the cursor matters to this effect: what doesn't aim is cast at once in every mode.
pub fn aims(e: &Effect) -> bool {
    match e {
        Effect::Area(a) => a.range > 0.0,
        Effect::Support(s) => s.range > 0.0,
        Effect::Shield(_) | Effect::Brace(_) | Effect::Guard(_) | Effect::Form(_) | Effect::Haul(_) => false,
        Effect::HaulIn(_) | Effect::Hold(_) | Effect::Tide(_) | Effect::Turn(_) => false,
        _ => true,
    }
}

/// How far from the caster it can be put or find somebody; `None` if its own shape shows that.
fn reach(e: &Effect) -> Option<f32> {
    let r = match e {
        Effect::Area(a) => a.range,
        Effect::Blink(b) => b.range,
        Effect::Dash(d) => d.range,
        Effect::Support(s) => s.range,
        Effect::Lunge(l) => l.range,
        Effect::Claim(c) => c.range,
        Effect::Raise(r) if !r.along => r.range,
        Effect::Passage(p) => p.range,
        Effect::Mirror(m) => m.range,
        Effect::Moor(m) => m.range,
        Effect::HaulIn(h) => h.range,
        Effect::Mist(m) => m.range,
        Effect::Effigy(e) => e.range,
        Effect::Trade(t) => t.range,
        Effect::Strings(s) => s.range,
        Effect::Ride(r) => r.range,
        Effect::Call(c) => c.range,
        Effect::Throw(t) => t.range,
        Effect::Steal(s) => s.range,
        _ => 0.0,
    };
    (r > 0.0).then_some(r)
}

/// A strike's shape on the ground.
fn outline(s: &Shape, origin: Vec2, dir: Vec2) -> AimShape {
    let side = crate::flight::left(dir);
    match *s {
        Shape::Rect { from, to, half_width: w } => AimShape::Area {
            corners: vec![
                origin + dir * from - side * w,
                origin + dir * to - side * w,
                origin + dir * to + side * w,
                origin + dir * from + side * w,
            ],
        },
        Shape::Cone { radius, angle } => {
            let mut corners = vec![origin];
            for i in 0..=2 * ARC {
                let turn = i as f32 / ARC as f32 - 1.0;
                let (c, s) = crate::strike::cos_sin(angle * 0.5 * turn.abs());
                corners.push(origin + (dir * c + side * (s * turn.signum())) * radius);
            }
            AimShape::Area { corners }
        }
        Shape::Arc { from, radius, angle } => {
            let (mut far, mut near) = (Vec::new(), Vec::new());
            for i in 0..=2 * ARC {
                let turn = i as f32 / ARC as f32 - 1.0;
                let (c, s) = crate::strike::cos_sin(angle * 0.5 * turn.abs());
                let ray = dir * c + side * (s * turn.signum());
                far.push(origin + ray * radius);
                near.push(origin + ray * from);
            }
            far.extend(near.into_iter().rev());
            AimShape::Area { corners: far }
        }
        Shape::Circle { ahead, radius } => AimShape::Circle { center: origin + dir * ahead, radius },
    }
}

impl World {
    /// Whether the press of `slot` would be aimed with the cursor.
    pub fn aims(&self, me: UnitId, slot: u8) -> bool {
        let Some(u) = self.unit(me) else { return false };
        let v = u.variant_at(slot, SimTime::end_of(self.tick));
        let Some(a) = u.ability_at(slot, v) else { return false };
        match a.effect {
            // Stepping out of a friend goes somewhere; letting a star or a brace go doesn't.
            Effect::Release => matches!(u.ability(slot).map(|a| a.effect), Some(Effect::Ride(_))),
            // Round the anchor there's nothing to aim.
            Effect::Strike(crate::strike::Strike { shape: Shape::Circle { ahead: 0.0, .. }, .. }) => false,
            e => aims(&e),
        }
    }

    /// What casting `slot` at `cursor` now would do. `None`: it can't be cast now. Whatever keeps
    /// the caster busy only for a moment (a wind-up, a dash) doesn't count: such a press waits.
    /// `from`: where the caster is drawn, if that isn't quite where the last step left it.
    pub fn aim(&self, me: UnitId, slot: u8, cursor: Vec2, from: Option<Vec2>) -> Option<Vec<AimPiece>> {
        let mut unit = self.unit(me)?.clone();
        unit.state.pos = from.unwrap_or(unit.state.pos);
        let (t, map) = (SimTime::end_of(self.tick), &*self.map);
        let st = &mut unit.state;
        (st.cast, st.dash, st.attack, st.recovery, st.buffered, st.echo) = (None, None, None, None, None, None);
        if !unit.can_cast(t, slot) {
            return None;
        }
        let effect = unit.ability_at(slot, unit.variant_at(slot, t))?.effect;
        let from = unit.state.pos;
        let mut out = Vec::new();
        let mut put = |role: AimRole, shape: AimShape| out.push(AimPiece { role, shape });
        if let Some(r) = reach(&effect) {
            put(AimRole::Reach, AimShape::Circle { center: from, radius: r });
        }
        let roster: Vec<Target> = self.units.iter().filter(|u| u.targetable()).map(Target::of).collect();
        let hidden = &self.hidden[unit.team as usize];
        let (mut fired, mut events) = (Vec::new(), Vec::new());
        let ctx = CastContext { roster: &roster, hidden, fixtures: &self.fixtures, fired: &mut fired };
        try_cast(&mut unit, slot, cursor, t, 0, map, ctx, &mut events);
        let mut way = vec![from];
        if let Some(c) = unit.state.cast {
            // A strike steps into its blow; then it falls.
            run(&mut unit, t, map, &mut way);
            if unit.state.dash.is_some_and(|d| d.end_at < c.fire_at) {
                unit.state.dash = None;
            }
            fire_due(&mut unit, c.fire_at, &roster, &self.fixtures, &mut fired, map, &mut events);
            run(&mut unit, c.fire_at, map, &mut way);
        } else {
            run(&mut unit, t, map, &mut way);
        }
        if let Some(d) = unit.state.dash {
            fire_due(&mut unit, d.end_at, &roster, &self.fixtures, &mut fired, map, &mut events); // it lands
            way.push(unit.state.pos);
        }
        let mut moved = way.iter().any(|p| p.distance(from) > 1.0);
        let who = |id: UnitId| {
            let u = self.unit(id)?;
            Some(AimShape::Circle { center: u.state.pos, radius: u.gameplay_radius })
        };
        let (mut mist, mut puff) = (Vec::new(), 0.0);
        for e in &events {
            match *e {
                SimEvent::Blinked { to, .. } if !matches!(effect, Effect::Effigy(_)) => {
                    way = vec![from, to];
                    moved = true;
                }
                SimEvent::Veiled { center, radius, .. } => {
                    mist.push(center);
                    puff = radius;
                }
                _ => {}
            }
        }
        if !mist.is_empty() {
            put(AimRole::Place, AimShape::Discs { centers: mist, radius: puff });
        }
        if unit.state.kit.ride != UnitId(0) && matches!(effect, Effect::Ride(_)) {
            who(unit.state.kit.ride).into_iter().for_each(|s| put(AimRole::Target, s));
        }
        let mine = self.unit(me)?.state.kit.robbed_until;
        if matches!(effect, Effect::Steal(_)) && unit.state.kit.robbed_until != mine {
            who(unit.state.kit.robbed).into_iter().for_each(|s| put(AimRole::Target, s));
        }
        let mut walls: Vec<(Vec2, Vec2, f32)> = Vec::new();
        for f in fired {
            match f {
                Fired::Missile(m) => {
                    if let Some(to) = self.follow(m, &unit, &mut put) {
                        way = vec![from, to];
                        moved = true;
                    }
                }
                Fired::Area(a) => put(AimRole::Hit, AimShape::Circle { center: a.center, radius: a.radius }),
                Fired::Channel(c) => {
                    let points = vec![c.origin, c.origin + c.dir * c.spec.range];
                    put(AimRole::Hit, AimShape::Path { points, radius: c.spec.radius });
                }
                Fired::Fixture(x) => match x.kind {
                    // A wall's sections are one wall.
                    FixtureKind::Wall { .. } => match walls.last_mut() {
                        Some(w) if w.1.distance(x.a) < 1.0 => w.1 = x.b,
                        _ => walls.push((x.a, x.b, x.radius)),
                    },
                    FixtureKind::Tunnel { .. } => {
                        put(AimRole::Way, AimShape::Path { points: vec![x.a, x.b], radius: 0.0 });
                        put(AimRole::Place, AimShape::Circle { center: x.a, radius: x.radius });
                        put(AimRole::Place, AimShape::Circle { center: x.b, radius: x.radius });
                    }
                    // The blow around it says where the anchor comes down.
                    FixtureKind::Anchor => {}
                    FixtureKind::Mirror { .. } | FixtureKind::Hold | FixtureKind::Tide { .. } => {
                        put(AimRole::Place, AimShape::Circle { center: x.a, radius: x.radius });
                    }
                },
                // A rising wall's blow is where the wall is.
                Fired::Sweep(_) if matches!(effect, Effect::Raise(_)) => {}
                Fired::Sweep(s) => {
                    put(AimRole::Hit, outline(&s.shape, s.origin, s.dir));
                    if let Some(w) = s.sweet {
                        put(AimRole::Sweet, outline(&w.shape, s.origin, s.dir));
                    }
                }
                Fired::Strike { target, .. }
                | Fired::Support { target, .. }
                | Fired::Call { target, .. }
                | Fired::Claim { target, .. } => {
                    // Riding in with a shield names its friend twice.
                    if !matches!(effect, Effect::Ride(_)) {
                        who(target).into_iter().for_each(|s| put(AimRole::Target, s));
                    }
                }
                Fired::Effigy { spec, center, dir, .. } => {
                    if spec.scatter > 0.0 {
                        put(AimRole::Place, AimShape::Circle { center, radius: spec.scatter });
                    } else if spec.range > 0.0 {
                        // Thrown ahead: it stands there.
                        put(AimRole::Place, AimShape::Circle { center, radius: unit.collision_radius });
                    } else {
                        put(AimRole::Way, AimShape::Path { points: vec![from, from + dir * 300.0], radius: 0.0 });
                    }
                }
                Fired::Strings { spec, point, .. } => {
                    put(AimRole::Hit, AimShape::Circle { center: point, radius: spec.radius });
                }
                Fired::Throw { spec, point, .. } => {
                    let body = self.units.iter().find(|u| u.state.kit.ride == me && u.state.kit.held);
                    let to = point - from;
                    let body = body.map_or(unit.collision_radius, |u| u.collision_radius);
                    let far = to.length().min(spec.range);
                    let center = blink_landing(map, from, to.normalize_or_zero(), far, body);
                    put(AimRole::Hit, AimShape::Circle { center, radius: spec.radius });
                }
                _ => {}
            }
        }
        for (a, b, radius) in walls {
            let side = crate::flight::left((b - a).normalize_or_zero()) * radius;
            put(AimRole::Place, AimShape::Area { corners: vec![a - side, b - side, b + side, a + side] });
        }
        if moved {
            let center = *way.last()?;
            put(AimRole::Way, AimShape::Path { points: thinned(way), radius: 0.0 });
            put(AimRole::Land, AimShape::Circle { center, radius: unit.collision_radius });
        }
        Some(out)
    }

    /// The way of `m` among walls and trinkets, people left aside but for where a star would part
    /// on the first of them. Returns where it drags its owner.
    fn follow(&self, m: Missile, owner: &Unit, put: &mut impl FnMut(AimRole, AimShape)) -> Option<Vec2> {
        let map: &Map = &self.map;
        let (mut units, mut fixtures) = (self.units.clone(), self.fixtures.clone());
        let me = units.iter_mut().find(|u| u.id == m.owner)?;
        *me = owner.clone();
        me.state.dash = None;
        let mut queue = vec![(m, AimRole::Hit)];
        let mut legs = 0;
        while let Some((m, role)) = queue.pop() {
            legs += 1;
            if legs > LEGS {
                break;
            }
            let mut points = vec![m.origin];
            let (mut a, last) = (m.spawn_at, m.end_at());
            let mut parts: Option<SimTime> = None;
            let (at, end) = loop {
                let b = SimTime((a.0 / SUBTICKS as u64 + 1) * SUBTICKS as u64).min(last);
                let met = geo::snag(&m, a, b, map, &fixtures);
                let until = met.map_or(b, |(at, _)| at);
                if m.spec.flight.split.range > 0.0 && parts.is_none() {
                    parts = units
                        .iter()
                        .filter(|u| u.team != m.team && u.targetable() && !u.kind.is_structure())
                        .filter(|u| u.kind != UnitKind::Ward)
                        .filter_map(|u| m.first_hit(a, until, a, u.state.pos, u.state.pos, u.gameplay_radius))
                        .min();
                }
                points.push(m.position_at(until));
                match met {
                    Some((at, snag)) => break (at, End::Snag(snag)),
                    None if b >= last => break (last, End::Spent),
                    None => a = b,
                }
            };
            put(role, AimShape::Path { points: thinned(points), radius: m.spec.radius });
            if let Some(at) = parts {
                queue.extend(geo::halves(&m, m.position_at(at), at).map(|h| (h, AimRole::Then)));
            }
            let (mut struck, mut events) = (Vec::new(), Vec::new());
            let (born, burst) = geo::aftermath(
                &m,
                m.position_at(at),
                at,
                end,
                &mut units,
                &mut fixtures,
                &self.hidden,
                &mut struck,
                map,
                at,
                &mut events,
            );
            if let Some(b) = burst {
                put(role, AimShape::Circle { center: b.center, radius: b.radius });
            }
            // Off a wall it's still the same shot; off a trinket it's looking for somebody.
            let next = if matches!(end, End::Snag(Snag::Wall(_))) { role } else { AimRole::Then };
            queue.extend(born.into_iter().map(|n| (n, next)));
        }
        units.iter().find(|u| u.id == m.owner)?.state.dash.map(|d| d.to)
    }
}

/// `points` without those that lie on the line between their neighbors.
fn thinned(points: Vec<Vec2>) -> Vec<Vec2> {
    let mut out: Vec<Vec2> = Vec::new();
    for (i, &p) in points.iter().enumerate() {
        let next = points.get(i + 1);
        if let (Some(&a), Some(&b)) = (out.last(), next) {
            let (to, all) = (p - a, b - a);
            // Off the line by less than a unit, and not turning back.
            if (to.x * all.y - to.y * all.x).abs() < all.length() && to.dot(b - p) >= 0.0 {
                continue;
            }
        }
        out.push(p);
    }
    out
}

/// Carry out `unit`'s dash as the step would, tick by tick, up to its end; its way is added to
/// `way`.
fn run(unit: &mut Unit, from: SimTime, map: &Map, way: &mut Vec<Vec2>) {
    let Some(d) = unit.state.dash else { return };
    let mut t = from;
    while t < d.end_at {
        let next = SimTime((t.0 / SUBTICKS as u64 + 1) * SUBTICKS as u64).min(d.end_at);
        unit.state.dash_advance(secs(SimDuration(next.0 - t.0)), unit.collision_radius, map);
        t = next;
        way.push(unit.state.pos);
    }
}
