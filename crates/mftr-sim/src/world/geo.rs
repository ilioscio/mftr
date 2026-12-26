//! Doc 25's terrain and geometry in the simulation step: fixtures and the map they stand in,
//! dashes through and along walls, pushes, strikes, and what a missile does where it ends
//! (`flight`). A child of `world` so it can share the step's private parts.

use super::*;
use crate::flight::{self, WallRule};
use crate::strike::{Shape, Sweet};
use crate::terrain::{Fixture, FixtureKind, nearest_open, nearest_wall, shove, skim, through_landing};

/// How fast a push carries its target, a kick its caster, a grapple its owner.
pub const PUSH_SPEED: f32 = 1500.0;
pub const KICK_SPEED: f32 = 1200.0;
pub const GRAPPLE_SPEED: f32 = 1700.0;
/// How near a wall's coming or going must be for units to plan their way anew.
const REPLAN: f32 = 1500.0;
/// How much farther than its range a dash through a wall may come down.
pub const THROUGH_EXTRA: f32 = 150.0;

/// How a dash treats walls.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DashMode {
    /// Slides along them.
    #[default]
    Slide,
    /// Passes through them.
    Through,
    /// Follows their contour.
    Skim,
    /// Through them, on top of a rising wall: a move order hops off.
    Ride,
    /// Through them, slowly, while firing: hard crowd control ends it.
    Recoil,
    /// Over them, hand over hand to one's own anchor: a root or hard crowd control ends it.
    Haul,
}

impl DashMode {
    pub const ALL: [DashMode; 6] =
        [DashMode::Slide, DashMode::Through, DashMode::Skim, DashMode::Ride, DashMode::Recoil, DashMode::Haul];

    /// Whether the unit may be inside a wall on the way.
    pub fn passes_walls(self) -> bool {
        matches!(self, DashMode::Through | DashMode::Ride | DashMode::Recoil | DashMode::Haul)
    }

    /// For a unit dragged from `pos`: through the wall if it's inside one.
    pub(super) fn over(map: &Map, pos: Vec2, radius: f32) -> DashMode {
        if map.walkable(pos, radius - 1.0) { DashMode::Slide } else { DashMode::Through }
    }
}

/// The time `dist` takes at `speed`, at least a sub-tick.
pub(super) fn travel(dist: f32, speed: f32) -> SimDuration {
    SimDuration(((dist / speed * SUBTICKS_PER_SECOND as f32).ceil() as u64).max(1))
}

/// A strike's shape about to hit (`strike::Strike` at its fire, a wall's section as it rises).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sweep {
    pub owner: UnitId,
    pub team: Team,
    pub origin: Vec2,
    pub dir: Vec2,
    pub shape: Shape,
    pub sweet: Option<Sweet>,
    pub power: f32,
    pub kind: DamageKind,
    pub cc: Cc,
    pub at: SimTime,
    pub slot: u8,
    pub cast_seq: u32,
    /// Only the nearest champion.
    pub first: bool,
    /// The owner goes along with whoever it pushes.
    pub follow: bool,
}

/// Damage waiting for a pushed unit to meet the wall it's flying at (`Passive::Shatter`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Impact {
    pub at: SimTime,
    pub owner: UnitId,
    pub target: UnitId,
}

impl World {
    /// The things standing in the world (and those announced, not yet standing).
    pub fn fixtures(&self) -> &[Fixture] {
        &self.fixtures
    }

    /// Prediction: the fixtures the client knows of, before (re)simulating.
    pub fn set_fixtures(&mut self, fixtures: Vec<Fixture>) {
        self.fixtures = fixtures;
    }

    /// Bring the map to `s0`: walls that stand are part of it. On the tick a wall comes or
    /// goes, whoever stands where it rose moves aside and units near it plan their way anew.
    /// That's a function of the fixtures and the time only, so prediction repeats it exactly.
    pub(super) fn raise_terrain(&mut self, s0: SimTime) {
        let before = SimTime(s0.0.saturating_sub(SUBTICKS as u64));
        self.fixtures.retain(|f| f.until > before);
        if let Some(m) = self.terrain.at(&self.map, &self.fixtures, s0) {
            self.map = m;
        }
        let since = |at: SimTime| at > before && at <= s0;
        let changed: Vec<Fixture> =
            self.fixtures.iter().filter(|f| f.is_wall() && (since(f.from) || since(f.until))).copied().collect();
        if changed.is_empty() {
            return;
        }
        let map: &Map = &self.map;
        for u in self.units.iter_mut().filter(|u| u.state.alive() && u.collision_radius > 0.0) {
            if u.kind.is_structure() || !changed.iter().any(|f| f.nearest(u.state.pos).distance(u.state.pos) <= REPLAN)
            {
                continue;
            }
            let st = &mut u.state;
            if st.flying() {
                continue;
            }
            if !st.dash.is_some_and(|d| d.mode.passes_walls()) {
                st.pos = nearest_open(map, st.pos, u.collision_radius);
            }
            st.detour = None;
            if matches!(st.order, Order::Attack(_)) {
                st.path = Path::EMPTY; // looked at again this tick
            } else if st.dash.is_none() {
                st.route(map);
            }
        }
    }

    /// Champions whose passive asks whether a wall is near (Bedrock, Vantage).
    pub(super) fn mark_walls(&mut self) {
        let map: &Map = &self.map;
        for u in self.units.iter_mut().filter(|u| u.kind == UnitKind::Champion) {
            let wants = gear::of(u).find(|p| matches!(p, Passive::Bedrock { .. } | Passive::Vantage { .. }));
            u.by_wall = match wants {
                Some((Passive::Bedrock { reach, .. } | Passive::Vantage { reach, .. }, _)) => {
                    nearest_wall(map, u.state.pos, reach).is_some()
                }
                _ => false,
            };
        }
    }
}

/// A champion that ordered itself into a tunnel's mouth and stands in it is carried through
/// (not off held ground: told so once, at the order, `ordered`).
pub(super) fn enter_tunnels(
    unit: &mut Unit,
    fixtures: &[Fixture],
    t: SimTime,
    ordered: bool,
    map: &Map,
    events: &mut Vec<SimEvent>,
) {
    if unit.kind != UnitKind::Champion || fixtures.is_empty() {
        return;
    }
    let (id, team, radius, stats) = (unit.id, unit.team, unit.collision_radius, unit.stats);
    let st = &mut unit.state;
    let Order::MoveTo(goal) = st.order else { return };
    if !st.can_move(t) {
        return;
    }
    let into =
        |f: &Fixture| f.active(t) && goal.to_vec2().distance(f.a) <= f.radius && st.pos.distance(f.a) <= f.radius;
    let Some((f, speed, shield)) = fixtures.iter().filter(|f| into(f)).find_map(|f| match f.kind {
        FixtureKind::Tunnel { speed, shield } => Some((*f, speed, shield)),
        _ => None,
    }) else {
        return;
    };
    if crate::anchor::held(fixtures, st.pos, t).is_some() {
        if ordered {
            mooring::refuses(fixtures, id, st.pos, t, events);
        }
        return;
    }
    let to = nearest_open(map, f.b, radius);
    let dir = (to - st.pos).normalize_or_zero();
    let end_at = t.plus(travel(st.pos.distance(to), speed));
    st.dash = Some(DashMove { mode: DashMode::Through, ..DashMove::to(dir, to, speed, end_at) });
    st.face(dir);
    st.set_order(Order::Idle, map);
    events.push(SimEvent::Dashed { unit: id, from: st.pos, to, at: t, end_at });
    if team == f.team && shield > 0.0 {
        gear::shield_state(st, &stats, id, shield, end_at.plus(crate::terrain::TUNNEL_SHIELD), t, events);
    }
}

impl DashMove {
    /// A plain dash toward `to`.
    pub fn to(dir: Vec2, to: Vec2, speed: f32, end_at: SimTime) -> DashMove {
        DashMove { dir, to, speed, end_at, strike: None, recover: SimDuration(0), variant: 0, mode: DashMode::Slide }
    }
}

impl UnitState {
    /// One segment of a dash that doesn't slide.
    pub(super) fn dash_through(&mut self, d: DashMove, dt: f32, radius: f32, map: &Map) {
        let step = d.speed * dt;
        if d.mode == DashMode::Skim {
            let (pos, dir) = skim(map, self.pos, d.dir, step, radius);
            self.pos = pos;
            if let Some(d) = &mut self.dash {
                d.dir = dir;
            }
            self.face(dir);
            return;
        }
        let rest = d.to - self.pos;
        self.pos = if step >= rest.length() { d.to } else { self.pos + d.dir * step };
    }

    /// A dash through walls came to its end, or was cut short: onto open ground.
    pub(super) fn settle_on(&mut self, map: &Map, radius: f32) {
        self.pos = nearest_open(map, self.pos, radius);
        self.stuck = 0;
    }

    /// A move order on a rising wall hops off it, toward `goal`'s side.
    pub(super) fn hop_off(&mut self, goal: Vec2, radius: f32, map: &Map) {
        let Some(d) = self.dash.filter(|d| d.mode == DashMode::Ride) else { return };
        let side = flight::left(d.dir);
        let side = if side.dot(goal - self.pos) >= 0.0 { side } else { -side };
        self.pos = nearest_open(map, self.pos + side * 130.0, radius);
        self.dash = None;
    }
}

/// The dash an ability `d` starts from `from` toward `dir`, `len` of it asked for.
pub(super) fn plan_dash(
    map: &Map,
    from: Vec2,
    dir: Vec2,
    len: f32,
    d: &crate::ability::Dash,
    radius: f32,
    t: SimTime,
) -> DashMove {
    let dist = len.min(d.range);
    if d.skim > 0.0 {
        // More of it along a wall, if there's one on the way.
        let straight = from + dir * d.range;
        let touches =
            flight::first_wall(map, from, straight + dir * radius).is_some() || !map.walkable(straight, radius);
        let dist = if touches { d.skim } else { dist };
        let (to, _) = skim(map, from, dir, dist, radius);
        return DashMove { mode: DashMode::Skim, ..DashMove::to(dir, to, d.speed, t.plus(travel(dist, d.speed))) };
    }
    if d.through {
        let to = through_landing(map, from, dir, dist, THROUGH_EXTRA, radius);
        let end_at = t.plus(travel(from.distance(to), d.speed));
        return DashMove { mode: DashMode::Through, ..DashMove::to(dir, to, d.speed, end_at) };
    }
    DashMove::to(dir, from + dir * dist, d.speed, t.plus(travel(dist, d.speed)))
}

/// Thrown backwards over walls: `dist` away from `dir`, taking `time` or going at `KICK_SPEED`.
pub(super) fn plan_kick(
    map: &Map,
    from: Vec2,
    dir: Vec2,
    dist: f32,
    time: Option<SimDuration>,
    radius: f32,
    t: SimTime,
) -> DashMove {
    let to = through_landing(map, from, -dir, dist, THROUGH_EXTRA, radius);
    let len = from.distance(to);
    let (time, mode) = match time {
        Some(d) => (d, DashMode::Recoil),
        None => (travel(len, KICK_SPEED), DashMode::Through),
    };
    let speed = len / secs(time).max(1e-3);
    DashMove { mode, ..DashMove::to(-dir, to, speed.max(1.0), t.plus(time)) }
}

/// What firing `effect` along `dir` does to its caster: a strike's kick, a beam's recoil, a ride.
pub(super) fn after_fire(
    unit: &mut Unit,
    effect: &Effect,
    dir: Vec2,
    t: SimTime,
    map: &Map,
    fixtures: &[Fixture],
    events: &mut Vec<SimEvent>,
) {
    let (id, radius) = (unit.id, unit.collision_radius);
    let st = &mut unit.state;
    let dash = match *effect {
        Effect::Strike(s) if s.kick > 0.0 => plan_kick(map, st.pos, dir, s.kick, None, radius, t),
        Effect::Beam(b) if b.recoil > 0.0 => {
            plan_kick(map, st.pos, dir, b.recoil * secs(b.duration), Some(b.duration), radius, t)
        }
        Effect::Raise(r) if r.ride => {
            // The crest reaches the far end as its last section rises.
            let time = SimDuration(r.delay.0 + r.stagger.0 * r.sections as u64);
            let ahead = 2.0 * (r.radius + radius) + 40.0;
            let to = through_landing(map, st.pos, dir, r.length + ahead, 2.0 * THROUGH_EXTRA, radius);
            let speed = st.pos.distance(to) / secs(time);
            DashMove { mode: DashMode::Ride, ..DashMove::to(dir, to, speed.max(1.0), t.plus(time)) }
        }
        _ => return,
    };
    if mooring::refuses(fixtures, id, st.pos, t, events) {
        return; // the blow falls, the caster stays
    }
    st.dash = Some(dash);
    st.detour = None;
    events.push(SimEvent::Dashed { unit: id, from: st.pos, to: dash.to, at: t, end_at: dash.end_at });
}

/// Fire the parts of an ability this module knows, at `t` (`deliver`).
#[allow(clippy::too_many_arguments)]
pub(super) fn deliver_geo(
    unit: &Unit,
    effect: &Effect,
    c: &EchoCast,
    bonus: f32,
    scale: f32,
    grown: f32,
    t: SimTime,
    map: &Map,
    fired: &mut Vec<Fired>,
) {
    let (id, team, stats, here) = (unit.id, unit.team, unit.stats, unit.cast_from(c.variant));
    let raw = |d: &crate::ability::Damage| (d.raw(stats.attack_damage, stats.ability_power) + bonus) * scale;
    let fixture = |a: Vec2, b: Vec2, radius: f32, from: SimTime, duration: SimDuration, kind: FixtureKind| Fixture {
        id: 0,
        owner: id,
        team,
        a,
        b,
        radius,
        from,
        until: from.plus(duration),
        slot: c.slot,
        cast_seq: c.seq,
        kind,
    };
    let sweep = Sweep {
        owner: id,
        team,
        origin: here,
        dir: c.dir,
        shape: Shape::Circle { ahead: 0.0, radius: 0.0 },
        sweet: None,
        power: 0.0,
        kind: DamageKind::Magic,
        cc: Cc::None,
        at: t,
        slot: c.slot,
        cast_seq: c.seq,
        first: false,
        follow: false,
    };
    match *effect {
        Effect::Strike(s) => fired.push(Fired::Sweep(Sweep {
            shape: s.shape.grown(grown),
            sweet: s.sweet.map(|w| Sweet { shape: w.shape.grown(grown), ..w }),
            power: raw(&s.damage),
            kind: s.damage.kind,
            cc: s.cc,
            first: s.first,
            follow: s.follow,
            ..sweep
        })),
        Effect::Raise(r) => {
            let (a, along) = if r.along {
                (here + c.dir * (r.radius + unit.collision_radius + 20.0), c.dir)
            } else {
                let side = flight::left(c.dir);
                (c.point - side * (r.length * 0.5), side)
            };
            let hurts = r.damage != crate::ability::Damage::NONE;
            let sections = r.sections.max(1);
            let each = r.length / sections as f32;
            for i in 0..sections {
                let from = t.plus(SimDuration(r.delay.0 + r.stagger.0 * i as u64));
                let p = a + along * (each * i as f32);
                let kind = FixtureKind::Wall { stops_shots: r.stops_shots };
                fired.push(Fired::Fixture(fixture(p, p + along * each, r.radius, from, r.duration, kind)));
                if hurts || r.cc != Cc::None {
                    fired.push(Fired::Sweep(Sweep {
                        origin: p,
                        dir: along,
                        shape: Shape::Rect { from: 0.0, to: each, half_width: r.radius },
                        power: if hurts { raw(&r.damage) } else { 0.0 },
                        kind: r.damage.kind,
                        cc: r.cc,
                        at: from,
                        ..sweep
                    }));
                }
            }
        }
        Effect::Passage(p) => {
            let far = here.distance(c.point).clamp(200.0, p.range);
            let b = through_landing(map, here, c.dir, far, THROUGH_EXTRA, unit.collision_radius);
            let shield = if p.shield > 0.0 { p.shield + bonus } else { 0.0 };
            let kind = FixtureKind::Tunnel { speed: p.speed, shield };
            fired.push(Fired::Fixture(fixture(here, b, p.radius, t.plus(p.delay), p.duration, kind)));
        }
        Effect::Mirror(m) => {
            let kind = FixtureKind::Mirror { reach: m.reach, amp: m.amp, uses: m.uses };
            fired.push(Fired::Fixture(fixture(c.point, c.point, m.radius, t.plus(m.delay), m.duration, kind)));
        }
        Effect::Moor(m) => mooring::moor(unit, &m, c, raw(&m.damage), t, map, fired),
        _ => {}
    }
}

/// The start of a line skillshot's flight aimed at `point`: its arc, and what the point and the
/// walls make of its range.
pub(super) fn launch(m: &mut Missile, point: Vec2, map: &Map) {
    let full = m.spec.range;
    let f = &mut m.spec.flight;
    if f.is_none() {
        return;
    }
    if f.to_point {
        m.spec.range = m.origin.distance(point).clamp(150.0_f32.min(full), full);
    }
    if f.bow != 0.0 {
        (m.lean, m.bend) = flight::arc(f.bow * m.spec.range / full, m.spec.range);
    }
    if let WallRule::Soar { cost } = f.walls {
        m.spec.range = flight::soaring_range(map, m.origin, m.dir, m.spec.range, cost);
        f.walls = WallRule::Ignore;
    }
}

/// What stops or turns a missile where no unit is.
#[derive(Clone, Copy, Debug)]
pub(super) enum Snag {
    /// A wall (its normal, toward the missile) the missile minds.
    Wall(Vec2),
    /// An enemy wall that stops shots.
    Shielded,
    /// Its owner's mirror, by index in the fixtures.
    Mirror(usize),
    /// Nothing: its owner asked it to split here.
    Asked,
}

/// The first thing but a unit that `m` meets in `[a, b]`.
pub(super) fn snag(m: &Missile, a: SimTime, b: SimTime, map: &Map, fixtures: &[Fixture]) -> Option<(SimTime, Snag)> {
    if a > b || (fixtures.is_empty() && !m.spec.flight.minds_walls()) {
        return None;
    }
    let (p, q) = (m.position_at(a), m.position_at(b));
    let mut found: Vec<(f32, Snag)> = Vec::new();
    if m.spec.flight.minds_walls()
        && let Some((tau, n)) = flight::first_wall(map, p, q)
    {
        found.push((tau, Snag::Wall(n)));
    }
    for (i, f) in fixtures.iter().enumerate() {
        match f.kind {
            FixtureKind::Wall { stops_shots: true } if f.team != m.team && f.active(a) => {
                let o = f.outline();
                let taus = (0..4).filter_map(|k| crossing(p, q, o[k], o[(k + 1) % 4]));
                if let Some(tau) = taus.min_by(f32::total_cmp) {
                    found.push((tau, Snag::Shielded));
                }
            }
            // Not one that starts inside it (it was just sent on from there).
            FixtureKind::Mirror { uses, .. }
                if uses > 0 && f.owner == m.owner && f.active(a) && m.origin.distance(f.a) > f.radius =>
            {
                if let Some(tau) = first_contact(p, q, f.a, f.a, f.radius + m.spec.radius) {
                    found.push((tau, Snag::Mirror(i)));
                }
            }
            _ => {}
        }
    }
    let (tau, s) = found.into_iter().min_by(|a, b| a.0.total_cmp(&b.0))?;
    Some((SimTime(a.0 + (tau * (b.0 - a.0) as f32) as u64), s))
}

/// Where `a → b` crosses `p → q`, along the first.
fn crossing(a: Vec2, b: Vec2, p: Vec2, q: Vec2) -> Option<f32> {
    if !crate::map::segments_intersect(a, b, p, q) {
        return None;
    }
    let (d, e, w) = (b - a, q - p, p - a);
    let den = d.x * e.y - d.y * e.x;
    (den != 0.0).then(|| ((w.x * e.y - w.y * e.x) / den).clamp(0.0, 1.0))
}

/// `m` flying on from `p`, where it ended.
fn next_leg(m: &Missile, p: Vec2, at: SimTime, dir: Vec2, range: f32, power: f32) -> Missile {
    let mut n =
        Missile { origin: p, dir, lean: 0.0, bend: 0.0, spawn_at: at, power, leg: m.leg.saturating_add(1), ..*m };
    n.spec.range = range.max(1.0);
    n.spec.speed = m.speed_at(m.travelled_at(at));
    n.spec.flight.bow = 0.0;
    n
}

/// `m` off the wall it met at `p`, if it banks (again).
fn banked(m: &Missile, p: Vec2, at: SimTime, normal: Vec2) -> Option<Missile> {
    let WallRule::Bank { times: 1.., refill, amp } = m.spec.flight.walls else { return None };
    let WallRule::Bank { times, .. } = m.spec.flight.walls else { return None };
    let left = (m.spec.range - m.travelled_at(at)) + m.spec.range * refill;
    let mut n = next_leg(m, p, at, flight::mirrored(m.heading_at(at), normal), left, m.power * amp);
    // Off the wall, so it doesn't meet it again at once.
    n.origin = p + normal;
    n.spec.flight.walls = WallRule::Bank { times: times - 1, refill, amp };
    Some(n)
}

/// When `m` meets a wall that matters to it, by the step's own arithmetic, and how it flies on
/// from there: clients show it before the server's word arrives.
pub fn wall_turn(m: &Missile, map: &Map) -> Option<(SimTime, Option<Missile>)> {
    if !matches!(m.spec.flight.walls, WallRule::Stop | WallRule::Bank { .. }) {
        return None;
    }
    let end = m.end_at();
    let mut a = m.spawn_at;
    while a < end {
        let b = SimTime((a.0 / SUBTICKS as u64 + 1) * SUBTICKS as u64).min(end);
        if let Some((at, Snag::Wall(n))) = snag(m, a, b, map, &[]) {
            return Some((at, banked(m, m.position_at(at), at, n)));
        }
        a = b;
    }
    None
}

/// Why a missile ended.
#[derive(Clone, Copy, Debug)]
pub(super) enum End {
    /// On a unit.
    Hit(UnitId),
    Spent,
    Snag(Snag),
}

/// What comes of `m` ending at `p`, at `at`: more missiles, a burst, its owner pulled to a wall.
/// `struck`: what its volley has hit.
#[allow(clippy::too_many_arguments)]
pub(super) fn aftermath(
    m: &Missile,
    p: Vec2,
    at: SimTime,
    end: End,
    units: &mut [Unit],
    fixtures: &mut [Fixture],
    hidden: &[Vec<UnitId>; 3],
    struck: &mut Vec<VolleyHit>,
    map: &Map,
    s1: SimTime,
    events: &mut Vec<SimEvent>,
) -> (Vec<Missile>, Option<Area>) {
    let f = m.spec.flight;
    let mut born = Vec::new();
    let leg = |dir: Vec2, range: f32, power: f32| next_leg(m, p, at, dir, range, power);
    let near = |units: &[Unit], from: Vec2, reach: f32, champions: bool, skip: &dyn Fn(UnitId) -> bool| {
        units
            .iter()
            .filter(|u| u.team != m.team && u.targetable() && !u.kind.is_structure() && u.kind != UnitKind::Ward)
            .filter(|u| !champions || u.kind == UnitKind::Champion)
            .filter(|u| !hidden[m.team as usize].contains(&u.id) && !skip(u.id))
            .map(|u| (u.state.pos.distance(from), u.id, u.state.pos))
            .filter(|(d, ..)| *d <= reach)
            .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))
    };
    match end {
        End::Hit(target) => {
            if f.split.range > 0.0 {
                born.extend(halves(m, p, at));
            }
            if f.chain.count > 0 {
                // Somebody new first; `again` settles for anyone but the last.
                let been = |id: UnitId| {
                    id == target
                        || struck.iter().any(|h| h.target == id && h.owner == m.owner && h.cast_seq == m.cast_seq)
                };
                let last = |id: UnitId| id == target;
                let mut next = near(units, p, f.chain.reach, false, &been);
                if next.is_none() && f.chain.again {
                    next = near(units, p, f.chain.reach, false, &last);
                }
                if let Some((d, _, q)) = next {
                    let mut n = leg((q - p).normalize_or_zero(), d + 150.0, m.power * f.chain.share);
                    n.spec.flight.chain.count -= 1;
                    n.spec.flight.walls = WallRule::Ignore;
                    // What the way to the first it'll touch doesn't take of a jump's time, it waits.
                    let touch = units
                        .iter()
                        .filter(|u| u.team != m.team && u.targetable() && !u.kind.is_structure())
                        .filter(|u| u.kind != UnitKind::Ward && if f.chain.again { !last(u.id) } else { !been(u.id) })
                        .filter_map(|u| n.first_hit(at, n.end_at(), at, u.state.pos, u.state.pos, u.gameplay_radius))
                        .min();
                    let gap = SimDuration((flight::JUMP_SECONDS * SUBTICKS_PER_SECOND as f32) as u64);
                    let way = touch.map_or(gap.0, |t| t.0 - at.0);
                    n.spawn_at = SimTime(at.0 + gap.0.saturating_sub(way));
                    if f.chain.again {
                        n.pass = m.pass.saturating_add(1);
                        let (owner, cast_seq, echo, pass) = n.volley();
                        struck.push(VolleyHit { owner, cast_seq, echo, target, pass });
                    }
                    if n.dir != Vec2::ZERO {
                        born.push(n);
                    }
                }
            }
        }
        End::Snag(Snag::Wall(normal)) => {
            if let Some(n) = banked(m, p, at, normal) {
                born.push(n);
                return (born, None);
            }
            if f.grapple
                && let Some(o) = units.iter_mut().find(|u| u.id == m.owner && u.state.alive())
            {
                pull_to_wall(o, p + normal * (o.collision_radius + 5.0), at, s1, map, events);
            }
        }
        End::Snag(Snag::Mirror(i)) => {
            if let Some(fix) = fixtures.get_mut(i)
                && let FixtureKind::Mirror { reach, amp, uses } = &mut fix.kind
            {
                let center = fix.a;
                let any = |_: UnitId| false;
                let goal = near(units, center, *reach, true, &any).or_else(|| near(units, center, *reach, false, &any));
                let dir = goal.map_or(Vec2::ZERO, |(.., q)| (q - center).normalize_or_zero());
                let dir = if dir == Vec2::ZERO { m.heading_at(at) } else { dir };
                let mut n = leg(dir, *reach * 1.25, m.power * *amp);
                n.origin = center;
                born.push(n);
                *uses -= 1;
                if *uses == 0 {
                    fix.until = at;
                    events.push(SimEvent::FixtureGone { id: fix.id, at });
                }
            }
            return (born, None);
        }
        End::Snag(Snag::Asked) => return (halves(m, p, at).into(), None),
        End::Snag(Snag::Shielded) => return (born, None),
        End::Spent => {
            if f.returns
                && let Some(o) = units.iter().find(|u| u.id == m.owner && u.state.alive())
            {
                let to = o.state.pos - p;
                let mut n = leg(to.normalize_or_zero(), to.length(), m.power);
                n.spec.flight.returns = false;
                n.pass = m.pass.saturating_add(1);
                if n.dir != Vec2::ZERO {
                    born.push(n);
                }
            }
        }
    }
    let burst = (f.burst.radius > 0.0).then(|| {
        let on_wall = matches!(end, End::Snag(Snag::Wall(_)));
        Area {
            id: 0,
            owner: m.owner,
            team: m.team,
            center: p,
            radius: f.burst.radius,
            spawn_at: at,
            detonate_at: at,
            kind: m.spec.damage.kind,
            power: m.power * f.burst.share,
            cast_seq: m.cast_seq,
            cc: if on_wall && f.burst.wall_cc != Cc::None { f.burst.wall_cc } else { f.burst.cc },
            shot: m.shot,
            slot: m.slot,
            pulses: Pulses::NONE,
            lingering: false,
            variant: m.variant,
        }
    });
    (born, burst)
}

/// The two halves of `m` splitting at `p`: off to both sides at right angles.
pub(super) fn halves(m: &Missile, p: Vec2, at: SimTime) -> [Missile; 2] {
    let ahead = m.heading_at(at);
    let half = |dir: Vec2, shot: u8| {
        let mut n = Missile {
            origin: p,
            dir,
            lean: 0.0,
            bend: 0.0,
            spawn_at: at,
            power: m.power * m.spec.flight.split.share,
            shot: m.shot + shot,
            leg: m.leg.saturating_add(1),
            ..*m
        };
        n.spec.range = m.spec.flight.split.range;
        n.spec.flight.split = flight::Split::default();
        n.spec.flight.bow = 0.0;
        n
    };
    [half(flight::left(ahead), 0), half(-flight::left(ahead), 1)]
}

/// A hop came down: beside any unit but the hopper, its recast opens.
pub(super) fn hop_on(unit: &mut Unit, slot: u8, v: u8, t: SimTime, roster: &[Target]) {
    let Some(a) = unit.ability(slot) else { return };
    let (here, stage) = (unit.state.pos, variant::effect(v) + 1);
    let reach = unit.gameplay_radius + crate::ability::HOP_REACH;
    let beside = roster.iter().any(|r| r.id != unit.id && r.pos.distance(here) <= reach + r.radius);
    if beside && stage <= a.recast.count() {
        unit.state.kit.open_recast(slot, stage, t.plus(a.recast.gap), t.plus(a.recast.window));
    }
}

/// A brace ends: what it stored bursts out around the caster.
pub(super) fn unbrace(unit: &mut Unit, t: SimTime, fired: &mut Vec<Fired>) {
    let (slot, stored) = (unit.state.kit.brace_slot, unit.state.kit.stored);
    let was = unit.state.kit.brace_until;
    unit.state.kit.end_brace();
    unit.state.kit.close_recast(slot);
    let Some(a) = unit.ability(slot) else { return };
    let Effect::Brace(b) = a.effect else { return };
    if was.0 == 0 {
        return;
    }
    let rank = unit.state.progress.ranks.get(slot as usize).copied().unwrap_or(1);
    let raw = b.damage.raw(unit.stats.attack_damage, unit.stats.ability_power) + a.bonus_damage_at(rank);
    fired.push(Fired::Area(Area {
        id: 0,
        owner: unit.id,
        team: unit.team,
        center: unit.state.pos,
        radius: b.radius,
        spawn_at: t,
        detonate_at: t,
        kind: b.damage.kind,
        power: raw + stored,
        cast_seq: 0,
        cc: b.cc,
        shot: 0,
        slot,
        pulses: Pulses::NONE,
        lingering: false,
        variant: variant::STAGE_1,
    }));
}

/// A grapple that met a wall pulls its owner there.
fn pull_to_wall(o: &mut Unit, to: Vec2, at: SimTime, s1: SimTime, map: &Map, events: &mut Vec<SimEvent>) {
    if let Some(by) = o.held_by {
        events.push(SimEvent::Held { unit: o.id, by, at, own: false });
        return;
    }
    let st = &mut o.state;
    if st.dash.is_some() || st.stunned_until > at || st.rooted_until > at {
        return;
    }
    let to = nearest_open(map, to, o.collision_radius);
    let way = to - st.pos;
    if way.length() < 20.0 {
        return;
    }
    let dir = way.normalize_or_zero();
    let end_at = s1.plus(travel(way.length(), GRAPPLE_SPEED));
    st.dash = Some(DashMove { mode: DashMode::Through, ..DashMove::to(dir, to, GRAPPLE_SPEED, end_at) });
    st.detour = None;
    st.recovery = None;
    st.face(dir);
    events.push(SimEvent::Dashed { unit: o.id, from: st.pos, to, at, end_at });
}

/// A push away from `from` (`apply_cc`): the dash it forces, and whether a wall stops it.
pub(super) fn plan_push(
    st: &UnitState,
    radius: f32,
    from: Vec2,
    distance: f32,
    through: bool,
    s1: SimTime,
    map: &Map,
) -> (DashMove, bool) {
    let dir = match (st.pos - from).normalize_or_zero() {
        Vec2::ZERO => -st.facing,
        d => d,
    };
    let (to, wall, mode) = if through {
        (through_landing(map, st.pos, dir, distance, THROUGH_EXTRA, radius), false, DashMode::Through)
    } else {
        let (to, wall) = shove(map, st.pos, dir, distance, radius);
        (to, wall, DashMode::over(map, st.pos, radius))
    };
    let end_at = s1.plus(travel(st.pos.distance(to), PUSH_SPEED));
    (DashMove { mode, ..DashMove::to(dir, to, PUSH_SPEED, end_at) }, wall)
}

/// A unit's motion this tick: id, team, hitbox, where it began and ended.
pub(super) type Motion = (UnitId, Team, f32, Vec2, Vec2);

/// The strikes that are due by `s1`. Returns who immobilized a champion, and when.
#[allow(clippy::too_many_arguments)]
pub(super) fn resolve_sweeps(
    units: &mut [Unit],
    sweeps: &mut Vec<Sweep>,
    swept: &mut Vec<(UnitId, u32, UnitId)>,
    motion: &[Motion],
    rng: &mut Pcg32,
    s0: SimTime,
    s1: SimTime,
    map: &Map,
    events: &mut Vec<SimEvent>,
) -> Vec<(UnitId, SimTime)> {
    let mut held = Vec::new();
    let mut due: Vec<Sweep> = Vec::new();
    sweeps.retain(|s| {
        if s.at <= s1 {
            due.push(*s);
        }
        s.at > s1
    });
    due.sort_by_key(|s| (s.at, s.owner));
    for s in due {
        let frac = (s.at.0.saturating_sub(s0.0)) as f32 / SUBTICKS as f32;
        let mut hits: Vec<(f32, UnitId, Vec2, f32)> = motion
            .iter()
            .filter(|(_, team, ..)| *team != s.team)
            .map(|&(id, _, r, q0, q1)| (q0.lerp(q1, frac), id, r))
            .filter(|&(p, _, r)| s.shape.touches(s.origin, s.dir, p, r))
            .filter(|&(_, id, _)| !swept.contains(&(s.owner, s.cast_seq, id)))
            .map(|(p, id, r)| (p.distance(s.origin), id, p, r))
            .collect();
        hits.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        if s.first {
            hits.retain(|h| units.iter().any(|u| u.id == h.1 && u.kind == UnitKind::Champion && u.targetable()));
            hits.truncate(1);
        }
        for (_, id, p, r) in hits {
            swept.push((s.owner, s.cast_seq, id));
            let sweet = s.sweet.filter(|w| w.shape.touches(s.origin, s.dir, p, r));
            let power = s.power * sweet.map_or(1.0, |w| w.amp);
            let cc = sweet.map(|w| w.cc).filter(|c| *c != Cc::None).unwrap_or(s.cc);
            let amp = damage_amp(units, s.owner, id, true, rng);
            let by = Hitter::find(units, s.owner, s.at);
            let Some(u) = units.iter_mut().find(|u| u.id == id) else { continue };
            if guarded(u, s.at, events) {
                continue;
            }
            if apply_cc(u, cc, s.owner, s.at, s.origin, s1, map, events) {
                held.push((s.owner, s.at));
            }
            let (trip, stuck) = (u.state.dash, u.held_by.is_some());
            let dealt = deal_damage(u, &by, DamageOrigin::Ability(s.slot), power * amp, s.kind, s.at, events);
            after_ability_hit(units, s.owner, id, dealt, s.at, events);
            // Along with whoever it sent flying, to stop in front of them.
            if s.follow
                && matches!(cc, Cc::Push { .. })
                && let Some(d) = trip.filter(|_| !stuck)
                && let Some(o) = units.iter_mut().find(|u| u.id == s.owner && u.state.alive() && u.held_by.is_none())
            {
                let to = nearest_open(map, d.to - d.dir * 130.0, o.collision_radius);
                let way = to - o.state.pos;
                let speed = way.length() / secs(SimDuration(d.end_at.0.saturating_sub(s1.0).max(1)));
                let dir = way.normalize_or_zero();
                o.state.dash =
                    Some(DashMove { mode: DashMode::Through, ..DashMove::to(dir, to, speed.max(1.0), d.end_at) });
                o.state.recovery = None;
                o.state.detour = None;
                events.push(SimEvent::Dashed { unit: o.id, from: o.state.pos, to, at: s.at, end_at: d.end_at });
            }
        }
    }
    swept.retain(|(owner, seq, _)| sweeps.iter().any(|s| s.owner == *owner && s.cast_seq == *seq));
    held
}

/// Pushes into walls: note this tick's (`Slammed`), and settle those that arrived: Shatter's
/// damage, and its owner's shield.
pub(super) fn resolve_impacts(
    units: &mut [Unit],
    impacts: &mut Vec<Impact>,
    since: usize,
    s1: SimTime,
    events: &mut Vec<SimEvent>,
) {
    impacts.extend(events[since..].iter().filter_map(|e| match *e {
        SimEvent::Slammed { unit, by, at, .. } => Some(Impact { at, owner: by, target: unit }),
        _ => None,
    }));
    let mut due: Vec<Impact> = Vec::new();
    impacts.retain(|i| {
        if i.at <= s1 {
            due.push(*i);
        }
        i.at > s1
    });
    for i in due {
        let Some(o) = units.iter().find(|u| u.id == i.owner && u.state.alive()) else { continue };
        let Some((Passive::Shatter { base, per_level, shield }, _)) =
            gear::of(o).find(|p| matches!(p, Passive::Shatter { .. }))
        else {
            continue;
        };
        let raw = base + per_level * (o.state.progress.level.max(1) - 1) as f32;
        let by = Hitter::of(o, i.at);
        let Some(u) = units.iter_mut().find(|u| u.id == i.target && u.kind == UnitKind::Champion) else { continue };
        deal_damage(u, &by, DamageOrigin::Passive, raw, DamageKind::Magic, i.at, events);
        if let Some(o) = units.iter_mut().find(|u| u.id == i.owner) {
            gear::shield(o, raw * shield, i.at.plus(SimDuration::from_millis(4000)), i.at, events);
        }
    }
}

/// Where a champion's bolt goes on to after its target (`Passive::Ricochet`), if anywhere.
pub(super) fn ricochet(units: &[Unit], b: &Bolt, at: SimTime, hidden: &[Vec<UnitId>; 3]) -> Option<Bolt> {
    let o = units.iter().find(|u| u.id == b.owner && u.kind == UnitKind::Champion)?;
    let Some((Passive::Ricochet { reach, share, more_at }, _)) =
        gear::of(o).find(|p| matches!(p, Passive::Ricochet { .. }))
    else {
        return None;
    };
    let jumps = 1 + (more_at > 0 && o.state.progress.level >= more_at) as u8;
    if b.leg >= jumps {
        return None;
    }
    let from = units.iter().find(|u| u.id == b.target)?.state.pos;
    let next = units
        .iter()
        .filter(|u| u.team != b.team && u.id != b.target && u.targetable())
        .filter(|u| matches!(u.kind, UnitKind::Champion | UnitKind::Minion | UnitKind::Monster))
        .filter(|u| !hidden[b.team as usize].contains(&u.id))
        .map(|u| (u.state.pos.distance(from), u.id))
        .filter(|(d, _)| *d <= reach)
        .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))?;
    let power = b.power * share;
    Some(Bolt { id: 0, target: next.1, origin: from, pos: from, launched_at: at, power, leg: b.leg + 1, ..*b })
}

/// Trajectory: how much more the owner's abilities deal to a target this far away.
pub(super) fn distance_amp(o: &Unit, t: &Unit) -> f32 {
    match gear::of(o).find(|p| matches!(p, Passive::Trajectory { .. })) {
        Some((Passive::Trajectory { near, far, amp }, _)) => {
            1.0 + amp * ((o.state.pos.distance(t.state.pos) - near) / (far - near).max(1.0)).clamp(0.0, 1.0)
        }
        _ => 1.0,
    }
}

/// What this module keeps between ticks (nothing on worlds that don't use it).
pub(super) fn hash_world(w: &World, h: &mut StateHasher) {
    if !w.fixtures.is_empty() {
        h.write_u32(0x4649_5854);
        for f in &w.fixtures {
            f.hash_into(h);
        }
    }
    for s in &w.sweeps {
        h.write_u32(s.owner.0);
        h.write_u64(s.at.0);
        h.write_f32(s.origin.x);
        h.write_f32(s.origin.y);
        h.write_f32(s.power);
    }
    for (o, seq, t) in &w.swept {
        h.write_u32(o.0);
        h.write_u32(*seq);
        h.write_u32(t.0);
    }
    for t in &w.ties {
        t.hash_into(h);
    }
    for i in &w.impacts {
        h.write_u64(i.at.0);
        h.write_u32(i.owner.0);
        h.write_u32(i.target.0);
    }
}

#[cfg(test)]
mod tests;
