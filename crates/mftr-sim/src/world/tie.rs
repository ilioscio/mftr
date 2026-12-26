//! Threads between two people (docs/design/new-champion-troth.md): what happens to one end
//! happens to the other. A thrown spindle ties enemies to each other or nails one to a spot, a
//! knot on the ground ties everybody near it, a friend's thread carries part of their hurt, and a
//! haul pulls all of them tight. Any champion file may use the parts; the numbers come from there.
//!
//! One rule for them all: a thread has two ends, and breaks when either end dashes, blinks or is
//! thrown, or when they're too far apart (a friend's only by distance). **What passes along a
//! thread is finished:** it is `DamageOrigin::Tie`, which no item, passive, augment, turret or
//! other thread answers to, and it runs after everything that looks at the tick's blows.
//!
//! Threads are the server's. What the tied player's own client must know to predict its walk is a
//! circle round a fixed point ([`Leash`], in `Kit`), which it's told with the rest of its state.

use super::*;
use crate::ability::Damage;
use crate::data::{DataError, Fields, Line, damage as read_damage, int, ms_of, write_damage};
use crate::map::dist_point_segment;

/// Pull every thread of the caster's tight. After `windup`, in which each of them burns white,
/// the ends on enemies are dragged `distance` toward each other (or toward the nail, the knot, or
/// the caster), take `damage`, and are stunned for `stun` if they meet. Friends are drawn `friend`
/// toward the other end, unhurt. The caster stands her ground. A spindle that nobody hangs on
/// flies back to her instead and strikes everyone on its way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Haul {
    pub windup: SimDuration,
    pub distance: f32,
    pub friend: f32,
    pub damage: Damage,
    pub stun: SimDuration,
    /// The spindle's way back.
    pub speed: f32,
    pub radius: f32,
}

/// One end of a thread.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TieEnd {
    /// Nothing yet: in its owner's hand.
    Loose,
    Unit(UnitId),
    At(Vec2),
}

impl TieEnd {
    pub fn unit(self) -> Option<UnitId> {
        if let TieEnd::Unit(u) = self { Some(u) } else { None }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TieKind {
    /// Thrown at enemies: a loose end in somebody, a spindle in the ground, two people, or one
    /// person and the spot they're nailed to.
    Thread = 0,
    /// Between friends.
    Friend = 1,
    /// A knot on the ground; at `from` threads run out of it.
    Knot = 2,
    /// One person's thread to a knot.
    Spoke = 3,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tie {
    pub id: u32,
    pub owner: UnitId,
    pub team: Team,
    /// The ability it came from.
    pub slot: u8,
    pub kind: TieKind,
    pub a: TieEnd,
    pub b: TieEnd,
    pub from: SimTime,
    pub until: SimTime,
    /// It's about to be hauled, then (0: it isn't).
    pub haul_at: SimTime,
    /// Two people: how far apart they may be. Nailed: how far from the spot. A knot: its radius.
    pub len: f32,
    /// Of what one end suffers, the other suffers this much too (a friend: instead).
    pub share_pct: u8,
    /// Whoever strikes somebody on it is healed by this much of the blow.
    pub feed_pct: u8,
    /// The knot a spoke belongs to; on a knot, itself once its threads are out.
    pub knot: u32,
}

impl Tie {
    pub fn has(&self, id: UnitId) -> bool {
        self.a == TieEnd::Unit(id) || self.b == TieEnd::Unit(id)
    }

    /// Whoever is at the end that isn't `id`.
    pub fn other(&self, id: UnitId) -> Option<UnitId> {
        if self.a == TieEnd::Unit(id) { self.b.unit() } else { self.a.unit().filter(|_| self.has(id)) }
    }

    /// The spot somebody is held to.
    pub fn nail(&self) -> Option<Vec2> {
        match (self.a, self.b) {
            (TieEnd::Unit(_), TieEnd::At(p)) => Some(p),
            _ => None,
        }
    }

    pub(super) fn hash_into(&self, h: &mut impl StateSink) {
        h.write_u32(self.id);
        h.write_u32(self.owner.0);
        h.write_u8(self.kind as u8 | self.slot << 2);
        for e in [self.a, self.b] {
            match e {
                TieEnd::Loose => h.write_u8(0),
                TieEnd::Unit(u) => h.write_u32(u.0),
                TieEnd::At(p) => {
                    h.write_f32(p.x);
                    h.write_f32(p.y);
                }
            }
        }
        for t in [self.from, self.until, self.haul_at] {
            h.write_u64(t.0);
        }
        h.write_f32(self.len);
        h.write_u8(self.share_pct);
        h.write_u8(self.feed_pct);
        h.write_u32(self.knot);
    }
}

/// Held to a spot: can't walk farther from `at` than `len` (or than it already is) until then.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Leash {
    pub at: Vec2,
    pub len: f32,
    pub until: SimTime,
}

impl Leash {
    pub const NONE: Leash = Leash { at: Vec2::ZERO, len: 0.0, until: SimTime(0) };

    pub fn some(&self) -> bool {
        self.until.0 != 0
    }

    /// Where a step from `from` to `to` ends: along the circle where it would leave it.
    pub(super) fn hold(&self, from: Vec2, to: Vec2, at: SimTime, open: impl Fn(Vec2) -> bool) -> Vec2 {
        if self.until <= at {
            return to;
        }
        let limit = self.len.max(from.distance(self.at));
        if to.distance(self.at) <= limit {
            return to;
        }
        let slid = self.at + (to - self.at).normalize_or_zero() * limit;
        if open(slid) { slid } else { from }
    }
}

/// A thread's missile ended: on somebody, or (`None`) at `pos`, against a wall or not.
#[derive(Clone, Copy, Debug)]
pub(super) struct Caught {
    pub owner: UnitId,
    pub slot: u8,
    pub variant: u8,
    pub target: Option<UnitId>,
    pub pos: Vec2,
    pub wall: bool,
    pub at: SimTime,
}

/// A friend to be tied: `(owner, slot, variant, friend, when)`.
pub(super) type Bound = (UnitId, u8, u8, UnitId, SimTime);
/// A haul that fired: `(owner, slot, spec, power, when)`.
pub(super) type Hauled = (UnitId, u8, Haul, f32, SimTime);

/// What a thread's missile passes by: everyone but champions, and on the second throw whoever has
/// the loose end already.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Passes {
    Lesser,
    LesserAnd(UnitId),
}

fn rider_of(units: &[Unit], owner: UnitId, slot: u8) -> Option<Rider> {
    let a = units.iter().find(|u| u.id == owner && u.kind == UnitKind::Champion)?.ability(slot)?;
    a.riders.into_iter().find(|r| matches!(r, Rider::Thread { .. } | Rider::Bind { .. } | Rider::Knot { .. }))
}

/// Whether `m` carries a thread, and whom it passes by.
pub(super) fn carries(units: &[Unit], ties: &[Tie], m: &Missile) -> Option<Passes> {
    if m.item != 0 {
        return None;
    }
    Some(match rider_of(units, m.owner, m.slot)? {
        Rider::Thread { .. } if variant::effect(m.variant) == variant::STAGE_1 => {
            loose(ties, m.owner, m.slot).and_then(|t| t.a.unit()).map_or(Passes::Lesser, Passes::LesserAnd)
        }
        Rider::Thread { .. } | Rider::Knot { .. } => Passes::Lesser,
        _ => return None,
    })
}

/// The owner's thread that still waits for its second end.
fn loose(ties: &[Tie], owner: UnitId, slot: u8) -> Option<&Tie> {
    ties.iter().find(|t| {
        t.owner == owner
            && t.slot == slot
            && t.kind == TieKind::Thread
            && (t.a == TieEnd::Loose || t.b == TieEnd::Loose)
    })
}

/// Who can be tied: people and beasts, and whatever passes for a champion.
fn tieable(u: &Unit) -> bool {
    u.targetable()
        && (matches!(u.kind, UnitKind::Champion | UnitKind::Minion | UnitKind::Monster)
            || u.seeming() == UnitKind::Champion)
}

fn place(units: &[Unit], e: TieEnd) -> Option<Vec2> {
    match e {
        TieEnd::Loose => None,
        TieEnd::At(p) => Some(p),
        TieEnd::Unit(id) => units.iter().find(|u| u.id == id).map(|u| u.state.pos),
    }
}

/// Who left the ground they stood on by more than walking, and when. A champion who traded places
/// with its double isn't among them: the thread stays with the body that stands there.
fn thrown(events: &[SimEvent]) -> Vec<(UnitId, SimTime)> {
    let traded = |id: UnitId| events.iter().any(|e| matches!(e, SimEvent::Traded { unit, .. } if *unit == id));
    events
        .iter()
        .filter_map(|e| match *e {
            SimEvent::Dashed { unit, at, .. } => Some((unit, at)),
            SimEvent::Blinked { unit, at, .. } if !traded(unit) => Some((unit, at)),
            _ => None,
        })
        .collect()
}

fn breaks(t: &Tie, moved: &[(UnitId, SimTime)]) -> bool {
    t.kind != TieKind::Friend && moved.iter().any(|(u, at)| t.has(*u) && *at >= t.from)
}

/// Before the tick (server): how much of its hurt each unit's friend takes.
pub(super) fn mark(units: &mut [Unit], ties: &[Tie], s0: SimTime) {
    for u in units.iter_mut() {
        u.bear = 0;
    }
    for t in ties.iter().filter(|t| t.kind == TieKind::Friend && t.until > s0) {
        let (Some(a), Some(b)) = (t.a.unit(), t.b.unit()) else { continue };
        if [a, b].iter().all(|id| units.iter().any(|u| u.id == *id && u.targetable())) {
            for u in units.iter_mut().filter(|u| u.id == a || u.id == b) {
                u.bear = u.bear.max(t.share_pct);
            }
        }
    }
}

/// A burden shared is a burden halved: this much of what's kept off one friend reaches the other.
pub const BORNE: f32 = 0.5;

/// How near two dragged together, or one to a knot, count as having met.
const KNOT_GAP: f32 = 90.0;
const NAIL_GAP: f32 = 30.0;

/// The hauls that fired this tick (server, with its other hits). Returns who immobilized a
/// champion, and when.
#[allow(clippy::too_many_arguments)]
pub(super) fn pull(
    units: &mut [Unit],
    ties: &mut Vec<Tie>,
    missiles: &mut Vec<Missile>,
    next: &mut u32,
    hauls: &[Hauled],
    rng: &mut Pcg32,
    map: &Map,
    events: &mut Vec<SimEvent>,
    since: usize,
    s1: SimTime,
) -> Vec<(UnitId, SimTime)> {
    let mut held = Vec::new();
    if hauls.is_empty() {
        return held;
    }
    let moved = thrown(&events[since..]);
    for &(owner, slot, spec, power, at) in hauls {
        let Some((team, hand)) = units.iter().find(|u| u.id == owner).map(|u| (u.team, u.state.pos)) else { continue };
        let mut tight: Vec<Tie> = Vec::new();
        ties.retain(|t| {
            let mine = t.owner == owner && t.haul_at == at && !breaks(t, &moved);
            if mine {
                tight.push(*t);
            }
            !mine
        });
        events.extend(tight.iter().map(|t| SimEvent::Untied { id: t.id, at, snapped: false }));
        // The thread itself cuts whoever it lies across as it's pulled tight, friends' braids too.
        let lines: Vec<(Vec2, Vec2)> = tight
            .iter()
            .filter(|t| t.a != TieEnd::Loose)
            .filter_map(|t| Some((place(units, t.a)?, place(units, t.b).unwrap_or(hand))))
            .collect();
        let mut cut: Vec<UnitId> = units
            .iter()
            .filter(|u| u.team != team && tieable(u) && !tight.iter().any(|t| t.has(u.id)))
            .filter(|u| {
                let near = |&(a, b): &(Vec2, Vec2)| dist_point_segment(u.state.pos, a, b);
                lines.iter().any(|l| near(l) < spec.radius + u.gameplay_radius)
            })
            .map(|u| u.id)
            .collect();
        cut.sort_unstable();
        // Everybody's way is worked out before anybody goes: (who, toward, how far, met).
        let mut ways: Vec<(UnitId, Vec2, f32, bool)> = Vec::new();
        for t in &tight {
            if t.kind == TieKind::Friend {
                for (me, to) in [(t.a, t.b), (t.b, t.a)] {
                    let (Some(id), Some(to)) = (me.unit(), place(units, to)) else { continue };
                    if id != owner {
                        draw(units, id, to, spec.friend, at, s1, map, events);
                    }
                }
                continue;
            }
            if t.a == TieEnd::Loose {
                // Nobody hangs on it: the spindle comes back.
                let Some(p) = place(units, t.b).filter(|_| t.kind == TieKind::Thread) else { continue };
                let way = hand - p;
                let line = LineSkillshot {
                    windup: SimDuration(0),
                    speed: spec.speed,
                    radius: spec.radius,
                    range: way.length(),
                    damage: spec.damage,
                    cc: Cc::None,
                    flight: crate::flight::Flight { pierce: true, ..crate::flight::Flight::NONE },
                };
                if line.range < 50.0 {
                    continue;
                }
                let m = Missile {
                    id: *next,
                    owner,
                    team,
                    origin: p,
                    dir: way.normalize_or_zero(),
                    spec: line,
                    spawn_at: at,
                    cast_seq: at.0 as u32,
                    power,
                    shot: 0,
                    slot,
                    item: 0,
                    variant: variant::BASE,
                    lean: 0.0,
                    bend: 0.0,
                    leg: 0,
                    pass: 0,
                };
                *next += 1;
                events.push(SimEvent::MissileSpawned(m));
                missiles.push(m);
                continue;
            }
            let (Some(pa), pb) = (place(units, t.a), place(units, t.b).unwrap_or(hand)) else { continue };
            let apart = pa.distance(pb);
            let body = |e: TieEnd| {
                e.unit().and_then(|id| units.iter().find(|u| u.id == id)).map_or(0.0, |u| u.collision_radius)
            };
            // Whoever stands on held ground stays: the other comes all the way, or they don't meet.
            let stays = |e: TieEnd| e.unit().is_some_and(|id| units.iter().any(|u| u.id == id && u.held_by.is_some()));
            let (a, b) = (t.a.unit(), t.b.unit());
            let (gap, ends) = match (t.kind, t.b) {
                (TieKind::Spoke, _) => (KNOT_GAP, 1.0),
                (_, TieEnd::At(_)) => (NAIL_GAP, 1.0),
                (_, TieEnd::Loose) => (100.0, 1.0),
                _ => (body(t.a) + body(t.b) + 10.0, 2.0),
            };
            let ends = ends - (stays(t.a) as u8 + stays(t.b) as u8) as f32;
            let far = ((apart - gap).max(0.0) / ends.max(1.0)).min(spec.distance);
            // A loose end is only drawn to her hand: there's nobody and nothing to meet.
            let meets = t.b != TieEnd::Loose && apart - gap <= spec.distance * ends;
            ways.extend(a.map(|id| (id, pb, far, meets)));
            ways.extend(b.map(|id| (id, pa, far, meets)));
        }
        let mut done: Vec<UnitId> = Vec::new();
        for (id, toward, far, meets) in ways {
            if done.contains(&id) {
                continue; // on two of her threads: one pull
            }
            done.push(id);
            let amp = damage_amp(units, owner, id, true, rng);
            let by = Hitter::find(units, owner, at);
            let Some(u) = units.iter_mut().find(|u| u.id == id && u.targetable()) else { continue };
            if guarded(u, at, events) {
                continue;
            }
            let goal = u.state.pos + (toward - u.state.pos).normalize_or_zero() * far;
            let mut hard = false;
            if far > 1.0 {
                hard |= apply_cc(u, Cc::Pull { to: 0, hold: SimDuration(0) }, owner, at, goal, s1, map, events);
            }
            if meets && spec.stun.0 > 0 {
                let way = SimDuration((far / PULL_SPEED * SUBTICKS_PER_SECOND as f32) as u64);
                hard |= apply_cc(u, Cc::Stun(SimDuration(way.0 + spec.stun.0)), owner, at, goal, s1, map, events);
            }
            if hard {
                held.push((owner, at));
            }
            let origin = DamageOrigin::Ability(slot);
            let dealt = deal_damage(u, &by, origin, power * amp, spec.damage.kind, at, events);
            after_ability_hit(units, owner, id, dealt, at, events);
        }
        for id in cut {
            let amp = damage_amp(units, owner, id, true, rng);
            let by = Hitter::find(units, owner, at);
            let Some(u) = units.iter_mut().find(|u| u.id == id && u.targetable()) else { continue };
            if guarded(u, at, events) {
                continue;
            }
            let dealt = deal_damage(u, &by, DamageOrigin::Ability(slot), power * amp, spec.damage.kind, at, events);
            after_ability_hit(units, owner, id, dealt, at, events);
        }
    }
    held
}

/// Draw the friend `id` up to `far` toward `to`: whatever they're doing goes on.
#[allow(clippy::too_many_arguments)]
fn draw(
    units: &mut [Unit],
    id: UnitId,
    to: Vec2,
    far: f32,
    at: SimTime,
    s1: SimTime,
    map: &Map,
    events: &mut Vec<SimEvent>,
) {
    let Some(u) = units.iter_mut().find(|u| u.id == id && u.targetable()) else { return };
    if let Some(by) = u.held_by {
        // On held ground nobody is moved, by friends either.
        events.push(SimEvent::Held { unit: id, by, at, own: false });
        return;
    }
    let way = to - u.state.pos;
    let far = far.min(way.length() - 100.0);
    if far <= 1.0 || u.state.dash.is_some() {
        return;
    }
    let dir = way.normalize_or_zero();
    let goal = blink_landing(map, u.state.pos, dir, far, u.collision_radius);
    let far = goal.distance(u.state.pos);
    if far <= 1.0 {
        return;
    }
    let end_at = SimTime(s1.0 + ((far / PULL_SPEED * SUBTICKS_PER_SECOND as f32).ceil() as u64).max(1));
    let st = &mut u.state;
    st.recall_until = SimTime(0);
    st.detour = None;
    st.dash = Some(DashMove { mode: DashMode::Through, ..DashMove::to(dir, goal, PULL_SPEED, end_at) });
    events.push(SimEvent::Dashed { unit: id, from: st.pos, to: goal, at, end_at });
}

/// After a tick's effects, and after all that answers to them (server): new threads, what runs
/// along those there are, and the end of others.
#[allow(clippy::too_many_arguments)]
pub(super) fn settle(
    units: &mut [Unit],
    ties: &mut Vec<Tie>,
    next: &mut u32,
    helped: &mut Vec<(UnitId, UnitId, SimTime)>,
    caught: &[Caught],
    bound: &[Bound],
    events: &mut Vec<SimEvent>,
    since: usize,
    s1: SimTime,
) {
    let marked = units.iter().any(|u| u.state.kit.strung_until.0 != 0 || u.state.kit.leashes.iter().any(Leash::some));
    if ties.is_empty() && caught.is_empty() && bound.is_empty() && !marked {
        return;
    }
    let before = ties.clone();
    let tick: Vec<SimEvent> = events[since..].to_vec();
    let mut gone: Vec<(u32, SimTime, bool)> = Vec::new();

    // A thread stays with the body that stands there.
    for e in &tick {
        let SimEvent::Traded { unit, with, .. } = *e else { continue };
        for end in ties.iter_mut().flat_map(|t| [&mut t.a, &mut t.b]) {
            match *end {
                TieEnd::Unit(u) if u == unit => *end = TieEnd::Unit(with),
                TieEnd::Unit(u) if u == with => *end = TieEnd::Unit(unit),
                _ => {}
            }
        }
    }

    for c in caught {
        attach(units, ties, next, c, &mut gone);
    }
    for &(owner, slot, v, friend, at) in bound {
        let Some(Rider::Bind { duration, reach, share_pct }) = rider_of(units, owner, slot) else { continue };
        let Some(team) = units.iter().find(|u| u.id == owner).map(|u| u.team) else { continue };
        let old = ties.iter().position(|t| t.owner == owner && t.slot == slot && t.kind == TieKind::Friend);
        // Again, at another friend: her own end goes to them.
        if let Some(t) = old.map(|i| &mut ties[i])
            && variant::effect(v) == variant::STAGE_1
        {
            if !t.has(friend) {
                (t.b, t.until) = (TieEnd::Unit(friend), at.plus(duration));
            }
            continue;
        }
        if let Some(i) = old {
            gone.push((ties.remove(i).id, at, false));
        }
        let id = fresh(next);
        ties.push(Tie {
            id,
            owner,
            team,
            slot,
            kind: TieKind::Friend,
            a: TieEnd::Unit(friend),
            b: TieEnd::Unit(owner),
            from: at,
            until: at.plus(duration),
            haul_at: SimTime(0),
            len: reach as f32,
            share_pct,
            feed_pct: 0,
            knot: 0,
        });
    }

    let moved = thrown(&tick);
    ties.retain(|t| {
        let off = breaks(t, &moved);
        if off {
            gone.push((t.id, s1, true));
        }
        !off
    });

    // A haul on its way shows on every thread it will pull, and goes with the cast.
    for e in &tick {
        let SimEvent::CastStarted { unit, slot, variant: v, fire_at, at, .. } = *e else { continue };
        let is = units.iter().find(|u| u.id == unit).and_then(|u| u.ability_at(slot, v));
        if matches!(is.map(|a| a.effect), Some(Effect::Haul(_))) {
            for t in ties.iter_mut().filter(|t| t.owner == unit && t.from <= at) {
                t.haul_at = fire_at;
            }
        }
    }
    for t in ties.iter_mut().filter(|t| t.haul_at.0 != 0) {
        let on = units.iter().any(|u| u.id == t.owner && u.state.cast.is_some_and(|c| c.fire_at == t.haul_at));
        if !on {
            t.haul_at = SimTime(0);
        }
    }

    share(units, ties, helped, &tick, events);
    spin(units, ties, next, helped, events, s1);

    // The end of the others: time, death, distance.
    let empty: Vec<u32> = ties
        .iter()
        .filter(|k| k.kind == TieKind::Knot && k.knot != 0 && !ties.iter().any(|t| t.knot == k.id && t.id != k.id))
        .map(|k| k.id)
        .collect();
    ties.retain(|t| {
        let alive = |id: UnitId| units.iter().any(|u| u.id == id && u.state.alive());
        let ends = [t.a, t.b];
        let over = t.until <= s1
            || empty.contains(&t.id)
            || !alive(t.owner)
            || ends.iter().any(|e| e.unit().is_some_and(|id| !alive(id)));
        let far = matches!((t.a, t.b), (TieEnd::Unit(_), TieEnd::Unit(_)))
            && place(units, t.a).zip(place(units, t.b)).is_some_and(|(a, b)| a.distance(b) > t.len);
        let inside = ends
            .iter()
            .filter_map(|e| e.unit())
            .any(|id| units.iter().any(|u| u.id == id && u.state.kit.ride != UnitId(0)));
        if over || far || inside {
            gone.push((t.id, if t.until <= s1 { t.until } else { s1 }, !over));
        }
        !(over || far || inside)
    });

    // What those tied, and she who holds the threads, must know themselves.
    for u in units.iter_mut() {
        let leash = |kind: TieKind| {
            ties.iter().filter(|t| t.kind == kind && t.a == TieEnd::Unit(u.id)).find_map(|t| {
                let at = t.nail()?;
                Some(Leash { at, len: t.len, until: t.until })
            })
        };
        let leashes = [leash(TieKind::Thread), leash(TieKind::Spoke)].map(|l| l.unwrap_or(Leash::NONE));
        let strung = ties.iter().filter(|t| t.owner == u.id).map(|t| t.until).max().unwrap_or(SimTime(0));
        (u.state.kit.leashes, u.state.kit.strung_until) = (leashes, strung);
    }

    for t in ties.iter().filter(|t| !before.contains(t)) {
        events.push(SimEvent::Tied(*t));
    }
    for (id, at, snapped) in gone {
        if before.iter().any(|t| t.id == id) {
            events.push(SimEvent::Untied { id, at, snapped });
        }
    }
}

fn fresh(next: &mut u32) -> u32 {
    *next += 1;
    *next - 1
}

/// A spindle came to its end.
fn attach(units: &[Unit], ties: &mut Vec<Tie>, next: &mut u32, c: &Caught, gone: &mut Vec<(u32, SimTime, bool)>) {
    let Some(rider) = rider_of(units, c.owner, c.slot) else { return };
    let Some(team) = units.iter().find(|u| u.id == c.owner && u.state.alive()).map(|u| u.team) else { return };
    // Who died of it, or can't be tied, isn't.
    let body = c.target.and_then(|id| units.iter().find(|u| u.id == id && tieable(u))).map(|u| (u.id, u.state.pos));
    if c.target.is_some() && body.is_none() {
        return;
    }
    let mut new = Tie {
        id: 0,
        owner: c.owner,
        team,
        slot: c.slot,
        kind: TieKind::Thread,
        a: TieEnd::Loose,
        b: TieEnd::Loose,
        from: c.at,
        until: c.at,
        haul_at: SimTime(0),
        len: 0.0,
        share_pct: 0,
        feed_pct: 0,
        knot: 0,
    };
    match rider {
        Rider::Thread { duration, reach, share_pct, feed_pct, .. } if variant::effect(c.variant) == variant::BASE => {
            ties.retain(|t| {
                let old = t.owner == c.owner && t.slot == c.slot && t.kind == TieKind::Thread;
                if old {
                    gone.push((t.id, c.at, false));
                }
                !old
            });
            match body {
                Some((id, _)) => new.a = TieEnd::Unit(id),
                None => new.b = TieEnd::At(c.pos),
            }
            new.id = fresh(next);
            (new.until, new.len, new.share_pct) = (c.at.plus(duration), reach as f32, share_pct);
            new.feed_pct = feed_pct;
            ties.push(new);
        }
        Rider::Thread { duration, nail, .. } => {
            let Some(id) = loose(ties, c.owner, c.slot).map(|t| t.id) else { return };
            let Some(t) = ties.iter_mut().find(|t| t.id == id) else { return };
            let spot = |t: &mut Tie, who: UnitId, at: Vec2, p: Vec2| {
                (t.a, t.b) = (TieEnd::Unit(who), TieEnd::At(p));
                (t.from, t.until, t.len) = (c.at, c.at.plus(nail), at.distance(p).max(100.0));
            };
            match (t.a, t.b, body) {
                (TieEnd::Unit(a), _, Some((b, _))) if a != b => {
                    t.b = TieEnd::Unit(b);
                    (t.from, t.until) = (c.at, c.at.plus(duration));
                }
                (TieEnd::Unit(a), _, None) if c.wall => {
                    let Some(at) = units.iter().find(|u| u.id == a).map(|u| u.state.pos) else { return };
                    spot(t, a, at, c.pos);
                }
                (_, TieEnd::At(p), Some((b, at))) => spot(t, b, at, p),
                _ => {}
            }
        }
        Rider::Knot { delay, duration, radius, share_pct, feed_pct } => {
            let Some((_, at)) = body else { return };
            new.id = fresh(next);
            (new.kind, new.b) = (TieKind::Knot, TieEnd::At(at));
            new.from = c.at.plus(delay);
            (new.until, new.len, new.share_pct) = (new.from.plus(duration), radius as f32, share_pct);
            new.feed_pct = feed_pct;
            ties.push(new);
        }
        _ => {}
    }
}

/// The knots whose time has come: threads to every enemy champion near.
fn spin(
    units: &mut [Unit],
    ties: &mut Vec<Tie>,
    next: &mut u32,
    helped: &mut Vec<(UnitId, UnitId, SimTime)>,
    events: &mut Vec<SimEvent>,
    s1: SimTime,
) {
    let mut out: Vec<Tie> = Vec::new();
    for k in ties.iter_mut().filter(|t| t.kind == TieKind::Knot && t.knot == 0 && t.from <= s1) {
        k.knot = k.id;
        let TieEnd::At(p) = k.b else { continue };
        for u in units.iter_mut().filter(|u| u.team != k.team && u.targetable()) {
            let near = u.seeming() == UnitKind::Champion && u.state.pos.distance(p) <= k.len;
            if !near || guarded(u, s1, events) {
                continue;
            }
            helped.push((k.owner, u.id, s1));
            out.push(Tie { id: fresh(next), kind: TieKind::Spoke, a: TieEnd::Unit(u.id), from: s1, ..*k });
        }
    }
    ties.extend(out);
}

/// What this tick's blows send along the threads. Only champions' blows run between enemies.
fn share(
    units: &mut [Unit],
    ties: &[Tie],
    helped: &mut Vec<(UnitId, UnitId, SimTime)>,
    tick: &[SimEvent],
    events: &mut Vec<SimEvent>,
) {
    for e in tick {
        let SimEvent::Damage { source, target, origin, kind, amount, absorbed, at, .. } = *e else { continue };
        let felt = amount + absorbed;
        if origin == DamageOrigin::Tie || felt <= 0.0 {
            continue;
        }
        // Between friends: the part that `damage_with` kept off this one.
        let bear = units.iter().find(|u| u.id == target).map_or(0, |u| u.bear);
        if bear > 0
            && let Some(t) = ties.iter().find(|t| t.kind == TieKind::Friend && t.share_pct == bear && t.has(target))
            && let Some(u) = t.other(target).and_then(|id| units.iter_mut().find(|u| u.id == id))
        {
            let p = bear as f32 / 100.0;
            // It never kills: a friend is worn down, not spent.
            let shield = if u.state.shield_until > at { u.state.shield } else { 0.0 };
            let most = (u.state.health - 1.0).max(0.0) + shield;
            super::damage(u, source, DamageOrigin::Tie, (felt * p / (1.0 - p) * BORNE).min(most), kind, at, events);
        }
        let striker = crate::kit::credit(units, source);
        let Some(team) = units.iter().find(|u| u.id == striker && u.kind == UnitKind::Champion).map(|u| u.team) else {
            continue;
        };
        // What's tied feeds whoever strikes it: a champion, or what passes for one.
        let on = |t: &&Tie| t.team == team && t.kind != TieKind::Friend && t.has(target) && t.from < at;
        let fed = ties.iter().filter(on).map(|t| t.feed_pct).max().unwrap_or(0);
        if fed > 0 && units.iter().any(|u| u.id == target && u.seeming() == UnitKind::Champion) {
            let u = units.iter_mut().find(|u| u.id == striker).expect("found above");
            gear::heal(u, felt * fed as f32 / 100.0, at, events);
        }
        // To whom, and how much: once each, however many threads there are.
        let mut to: Vec<(UnitId, u8, UnitId)> = Vec::new();
        for t in ties.iter().filter(|t| t.team == team && t.kind != TieKind::Friend && t.has(target) && t.from < at) {
            let others: Vec<UnitId> = match t.kind {
                TieKind::Spoke => ties
                    .iter()
                    .filter(|o| o.kind == TieKind::Spoke && o.knot == t.knot && o.id != t.id)
                    .filter_map(|o| o.a.unit())
                    .collect(),
                _ => t.other(target).into_iter().collect(),
            };
            for id in others {
                match to.iter_mut().find(|x| x.0 == id) {
                    Some(x) => x.1 = x.1.max(t.share_pct),
                    None => to.push((id, t.share_pct, t.owner)),
                }
            }
        }
        for (id, pct, owner) in to {
            let Some(u) = units.iter_mut().find(|u| u.id == id && u.targetable()) else { continue };
            // The striker's own modifiers are in it already: only the magic resist is left.
            let by = Hitter::plain(source, UnitKind::Champion);
            let hurt = gear::mitigate(u, &by, felt * pct as f32 / 100.0, DamageKind::Magic, false, at);
            // The blow is its striker's, a kill by it too; whoever tied them helped.
            super::damage(u, source, DamageOrigin::Tie, hurt, DamageKind::Magic, at, events);
            helped.push((striker, id, at));
            helped.push((owner, id, at));
        }
    }
}

// --- Champion files ---------------------------------------------------------------------------

/// The names [`effect`] and [`rider`] take.
pub const EFFECTS: [&str; 1] = ["Haul"];
pub const RIDERS: [&str; 3] = ["Thread", "Bind", "Knot"];

pub(crate) fn effect(kind: &str, f: &mut Fields) -> Result<Option<Effect>, DataError> {
    if kind != "Haul" {
        return Ok(None);
    }
    Ok(Some(Effect::Haul(Haul {
        windup: f.ms("windup_ms")?,
        distance: f.f32("distance")?,
        friend: f.f32_or("friend", 0.0)?,
        damage: {
            let (v, a) = f.req("damage")?;
            read_damage(v, &a)?
        },
        stun: f.ms_or("stun_ms")?,
        speed: f.f32("speed")?,
        radius: f.f32("radius")?,
    })))
}

pub(crate) fn write_effect(h: &Haul) -> String {
    let mut l = Line::new();
    l.put("windup_ms", ms_of(h.windup)).put("distance", h.distance).opt("friend", h.friend);
    l.put("damage", write_damage(&h.damage)).opt_ms("stun_ms", h.stun);
    l.put("speed", h.speed).put("radius", h.radius);
    l.wrap("Haul")
}

pub(crate) fn rider(kind: &str, f: &mut Fields) -> Result<Option<Rider>, DataError> {
    let whole = |f: &mut Fields, key: &str, max: u64| {
        let (v, a) = f.req(key)?;
        int(v, &a, max)
    };
    Ok(Some(match kind {
        "Thread" => Rider::Thread {
            duration: f.ms("duration_ms")?,
            nail: f.ms("nail_ms")?,
            reach: whole(f, "reach", 3000)? as u16,
            share_pct: whole(f, "share_pct", 100)? as u8,
            feed_pct: f.int_or("feed_pct", 100, 0)? as u8,
        },
        "Bind" => Rider::Bind {
            duration: f.ms("duration_ms")?,
            reach: whole(f, "reach", 3000)? as u16,
            share_pct: whole(f, "share_pct", 90)? as u8,
        },
        "Knot" => Rider::Knot {
            delay: f.ms("delay_ms")?,
            duration: f.ms("duration_ms")?,
            radius: whole(f, "radius", 3000)? as u16,
            share_pct: whole(f, "share_pct", 100)? as u8,
            feed_pct: f.int_or("feed_pct", 100, 0)? as u8,
        },
        _ => return Ok(None),
    }))
}

pub(crate) fn write_rider(r: &Rider) -> Option<String> {
    let mut l = Line::new();
    Some(match *r {
        Rider::Thread { duration, nail, reach, share_pct, feed_pct } => l
            .put("duration_ms", ms_of(duration))
            .put("nail_ms", ms_of(nail))
            .put("reach", reach)
            .put("share_pct", share_pct)
            .opt("feed_pct", feed_pct as f32)
            .wrap("Thread"),
        Rider::Bind { duration, reach, share_pct } => {
            l.put("duration_ms", ms_of(duration)).put("reach", reach).put("share_pct", share_pct).wrap("Bind")
        }
        Rider::Knot { delay, duration, radius, share_pct, feed_pct } => l
            .put("delay_ms", ms_of(delay))
            .put("duration_ms", ms_of(duration))
            .put("radius", radius)
            .put("share_pct", share_pct)
            .opt("feed_pct", feed_pct as f32)
            .wrap("Knot"),
        _ => return None,
    })
}
