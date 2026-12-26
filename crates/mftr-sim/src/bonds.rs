//! What ties units together (25 §4.6): bones that get up as puppets, puppets pulled by their
//! strings, a soul torn out, the doomed who rise for the other side; riding inside an ally,
//! calling one home and throwing them on; motes of light; a stolen ultimate.
//!
//! The specs are parts any champion file may use; the numbers come from there. What makes units
//! or touches others happens on the server; what happens to the caster itself is predicted.

use crate::ability::{Ability, Cc, Damage, Effect, Pulses, Rider, variant};
use crate::champion::AttackSpec;
use crate::data::{DataError, Fields, Line, cc_field, cc_or, damage, int, ms_of, write_damage};
use crate::gear;
use crate::items::Passive;
use crate::kit::{Summon, SummonKind};
use crate::map::Map;
use crate::math::Vec2;
use crate::rng::Pcg32;
use crate::time::{SUBTICKS_PER_SECOND, SimDuration, SimTime, TICK_DT};
use crate::world::{
    Area, Brain, DamageOrigin, DashMode, DashMove, Order, SimEvent, Team, Unit, UnitId, UnitKind, UnitState,
};

/// Pull the strings: every puppet of the caster's within `reach` of the point leaps there, and
/// `delay` later they land together. Nothing to pull, no cast.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Strings {
    /// How far from the caster the point may be.
    pub range: f32,
    pub reach: f32,
    pub radius: f32,
    pub delay: SimDuration,
    /// One puppet's; each more adds `each` of it.
    pub damage: Damage,
    pub each: f32,
    /// With this many or more, `cc` too.
    pub need: u8,
    pub cc: Cc,
}

/// Become light inside the allied champion nearest the cursor: untargetable, carried along. The
/// recast (`Release`) steps out, up to `step` toward the cursor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ride {
    pub range: f32,
    pub duration: SimDuration,
    /// For the ally.
    pub shield: f32,
    pub shield_ap: f32,
    pub step: f32,
}

/// Call the allied champion nearest the cursor: they turn to light and fly to the caster, who
/// holds them for up to `hold` (`Throw`, the recast, sends them on).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Call {
    pub range: f32,
    pub hold: SimDuration,
}

/// Throw whoever was called: over walls, to land on enemies.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Throw {
    pub range: f32,
    pub speed: f32,
    pub radius: f32,
    pub damage: Damage,
    pub cc: Cc,
}

impl Throw {
    /// Seconds in the air over `distance`: never less than it takes to see the mark on the
    /// ground and walk out of it (D10).
    pub fn airtime(&self, distance: f32) -> f32 {
        (distance / self.speed.max(1.0)).max(crate::ability::reaction_needed(self.radius))
    }
}

/// Take a copy of the ultimate of the enemy champion nearest the cursor, to cast once within
/// `keep`. The same champion can't be robbed again for `again`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Steal {
    pub range: f32,
    pub keep: SimDuration,
    pub again: SimDuration,
}

/// What a blink leaves behind: a burst where the caster was.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Left {
    pub radius: f32,
    pub delay: SimDuration,
    pub damage: Damage,
    pub cc: Cc,
}

impl Left {
    pub const NONE: Left = Left { radius: 0.0, delay: SimDuration(0), damage: Damage::NONE, cc: Cc::None };

    pub fn some(&self) -> bool {
        self.radius > 0.0
    }
}

/// How fast light flies to whoever it rides in.
pub const CARRY_SPEED: f32 = 2200.0;
/// How near the cursor an ally must be to be ridden, or an enemy to be robbed.
pub const PICK: f32 = 300.0;
/// A stolen ultimate that was cast is remembered this long, for what it still does (its
/// recasts, its form, what it hits).
pub const SPENT_FOR: SimDuration = SimDuration::from_millis(14_000);
/// Attack damage turns to ability power at this rate in a thief's hands.
const AD_TO_AP: f32 = 0.7;

// --- Champion files ---------------------------------------------------------------------------

/// The names [`effect`] takes.
pub const EFFECTS: [&str; 5] = ["Strings", "Ride", "Call", "Throw", "Steal"];

fn dmg(f: &mut Fields) -> Result<Damage, DataError> {
    let (v, a) = f.req("damage")?;
    damage(v, &a)
}

fn whole(f: &mut Fields, key: &str, max: u64) -> Result<u64, DataError> {
    let (v, a) = f.req(key)?;
    int(v, &a, max)
}

pub(crate) fn effect(kind: &str, f: &mut Fields) -> Result<Option<Effect>, DataError> {
    Ok(Some(match kind {
        "Strings" => Effect::Strings(Strings {
            range: f.f32("range")?,
            reach: f.f32("reach")?,
            radius: f.f32("radius")?,
            delay: f.ms("delay_ms")?,
            damage: dmg(f)?,
            each: f.f32_or("each", 0.0)?,
            need: whole(f, "need", 9)? as u8,
            cc: cc_or(f)?,
        }),
        "Ride" => Effect::Ride(Ride {
            range: f.f32("range")?,
            duration: f.ms("duration_ms")?,
            shield: f.f32_or("shield", 0.0)?,
            shield_ap: f.f32_or("shield_ap", 0.0)?,
            step: f.f32_or("step", 0.0)?,
        }),
        "Call" => Effect::Call(Call { range: f.f32("range")?, hold: f.ms("hold_ms")? }),
        "Throw" => Effect::Throw(Throw {
            range: f.f32("range")?,
            speed: f.f32("speed")?,
            radius: f.f32("radius")?,
            damage: dmg(f)?,
            cc: cc_or(f)?,
        }),
        "Steal" => Effect::Steal(Steal { range: f.f32("range")?, keep: f.ms("keep_ms")?, again: f.ms_or("again_ms")? }),
        _ => return Ok(None),
    }))
}

pub(crate) fn write_effect(e: &Effect) -> Option<String> {
    let mut l = Line::new();
    Some(match *e {
        Effect::Strings(s) => {
            l.put("range", s.range).put("reach", s.reach).put("radius", s.radius).put("delay_ms", ms_of(s.delay));
            l.put("damage", write_damage(&s.damage)).opt("each", s.each).put("need", s.need);
            cc_field(&mut l, s.cc);
            l.wrap("Strings")
        }
        Effect::Ride(r) => l
            .put("range", r.range)
            .put("duration_ms", ms_of(r.duration))
            .opt("shield", r.shield)
            .opt("shield_ap", r.shield_ap)
            .opt("step", r.step)
            .wrap("Ride"),
        Effect::Call(c) => l.put("range", c.range).put("hold_ms", ms_of(c.hold)).wrap("Call"),
        Effect::Throw(t) => {
            l.put("range", t.range).put("speed", t.speed).put("radius", t.radius);
            l.put("damage", write_damage(&t.damage));
            cc_field(&mut l, t.cc);
            l.wrap("Throw")
        }
        Effect::Steal(s) => {
            l.put("range", s.range).put("keep_ms", ms_of(s.keep)).opt_ms("again_ms", s.again).wrap("Steal")
        }
        _ => return None,
    })
}

/// `Blink(..., left: (radius, delay_ms, damage, cc))`.
pub(crate) fn left(f: &mut Fields) -> Result<Left, DataError> {
    let Some((v, at)) = f.take("left") else { return Ok(Left::NONE) };
    let mut f = Fields::of(v, &at, None)?;
    let out = Left { radius: f.f32("radius")?, delay: f.ms("delay_ms")?, damage: dmg(&mut f)?, cc: cc_or(&mut f)? };
    f.done()?;
    Ok(out)
}

pub(crate) fn write_left(l: &mut Line, x: &Left) {
    if x.some() {
        let mut w = Line::new();
        w.put("radius", x.radius).put("delay_ms", ms_of(x.delay)).put("damage", write_damage(&x.damage));
        cc_field(&mut w, x.cc);
        l.put("left", w.wrap(""));
    }
}

/// The names [`rider`] takes.
pub const RIDERS: [&str; 4] = ["Wake", "Doom", "Soul", "Mend"];

pub(crate) fn rider(kind: &str, f: &mut Fields) -> Result<Option<Rider>, DataError> {
    Ok(Some(match kind {
        "Wake" => Rider::Wake { duration: f.ms("duration_ms")?, share_pct: whole(f, "share_pct", 100)? as u8 },
        "Doom" => Rider::Doom {
            duration: f.ms("duration_ms")?,
            rise: f.ms("rise_ms")?,
            share_pct: whole(f, "share_pct", 100)? as u8,
        },
        "Soul" => Rider::Soul {
            duration: f.ms("duration_ms")?,
            share_pct: whole(f, "share_pct", 100)? as u8,
            tear: whole(f, "tear", 3000)? as u16,
            slow_pct: whole(f, "slow_pct", 90)? as u8,
            slow: f.ms("slow_ms")?,
        },
        "Mend" => Rider::Mend { heal: f.f32("heal")?, heal_ap: f.f32_or("heal_ap", 0.0)? },
        _ => return Ok(None),
    }))
}

pub(crate) fn write_rider(r: &Rider) -> Option<String> {
    let mut l = Line::new();
    Some(match *r {
        Rider::Wake { duration, share_pct } => {
            l.put("duration_ms", ms_of(duration)).put("share_pct", share_pct).wrap("Wake")
        }
        Rider::Doom { duration, rise, share_pct } => {
            l.put("duration_ms", ms_of(duration)).put("rise_ms", ms_of(rise)).put("share_pct", share_pct).wrap("Doom")
        }
        Rider::Soul { duration, share_pct, tear, slow_pct, slow } => l
            .put("duration_ms", ms_of(duration))
            .put("share_pct", share_pct)
            .put("tear", tear)
            .put("slow_pct", slow_pct)
            .put("slow_ms", ms_of(slow))
            .wrap("Soul"),
        Rider::Mend { heal, heal_ap } => l.put("heal", heal).opt("heal_ap", heal_ap).wrap("Mend"),
        _ => return None,
    })
}

// --- A stolen ultimate ------------------------------------------------------------------------

/// `a` in the hands of whoever stole it: what it did with attack damage it does with ability power.
pub fn stolen(mut a: Ability) -> Ability {
    for e in a.effects_mut() {
        if let Some(d) = e.damage_mut() {
            d.ap_ratio += d.ad_ratio * AD_TO_AP;
            d.ad_ratio = 0.0;
        }
        if let Effect::Blink(b) = e {
            let d = &mut b.left.damage;
            d.ap_ratio += d.ad_ratio * AD_TO_AP;
            d.ad_ratio = 0.0;
        }
    }
    a
}

// --- Riding -----------------------------------------------------------------------------------

/// Everyone riding in somebody flies to them, or is where they are (after everyone moved; the
/// client predicts it too). Ends when there's nobody to ride in. Whoever's time runs out steps out
/// beside their host, on the side their own base is: nobody stands inside anybody.
pub(crate) fn carry(units: &mut [Unit], s1: SimTime, map: &Map) {
    for i in 0..units.len() {
        let k = &units[i].state.kit;
        if k.ride == UnitId(0) {
            continue;
        }
        let host = k.ride;
        let at = units.iter().find(|u| u.id == host && u.state.alive()).map(|u| u.state.pos);
        let beside =
            units[i].collision_radius + units.iter().find(|u| u.id == host).map_or(0.0, |u| u.collision_radius);
        let (team, body) = (units[i].team, units[i].collision_radius);
        let st = &mut units[i].state;
        match at {
            Some(pos) if st.alive() && st.kit.riding(s1) => {
                let to = pos - st.pos;
                let step = CARRY_SPEED * TICK_DT;
                st.pos = if to.length() <= step { pos } else { st.pos + to.normalize_or_zero() * step };
            }
            Some(pos) if st.alive() => {
                st.kit.end_ride();
                if st.pos.distance(pos) < beside {
                    let home = map.layout.champion_spawn.get(team as usize).map_or(Vec2::ZERO, |h| *h - pos);
                    st.pos = aside(map, pos, home, beside + 30.0, body);
                    (st.detour, st.stuck) = (None, 0);
                }
            }
            _ => st.kit.end_ride(),
        }
    }
}

/// A walkable spot `far` from `from`, as nearly toward `way` as there is one.
fn aside(map: &Map, from: Vec2, way: Vec2, far: f32, body: f32) -> Vec2 {
    let ahead = if way == Vec2::ZERO { Vec2::new(-1.0, 0.0) } else { way.normalize_or_zero() };
    let left = Vec2::new(-ahead.y, ahead.x);
    const H: f32 = std::f32::consts::FRAC_1_SQRT_2;
    [(1.0, 0.0), (H, H), (H, -H), (0.0, 1.0), (0.0, -1.0), (-H, H), (-H, -H), (-1.0, 0.0)]
        .into_iter()
        .map(|(a, l)| from + ahead * a * far + left * l * far)
        .find(|p| map.walkable(*p, body) && map.in_bounds(*p, body))
        .unwrap_or(from)
}

/// `target` turns to light and flies to `owner` (server).
pub(crate) fn call(units: &mut [Unit], owner: UnitId, target: UnitId, hold: SimDuration, at: SimTime, map: &Map) {
    let Some(from) = units.iter().find(|u| u.id == owner && u.state.alive()).map(|u| u.state.pos) else { return };
    let Some(u) = units.iter_mut().find(|u| u.id == target && u.targetable()) else { return };
    let st = &mut u.state;
    let flight = st.pos.distance(from) / CARRY_SPEED;
    st.cancel_attack(at);
    (st.cast, st.echo, st.dash, st.recovery, st.buffered) = (None, None, None, None, None);
    st.recall_until = SimTime(0);
    st.set_order(Order::Idle, map);
    st.kit.ride = owner;
    st.kit.held = true;
    st.kit.ride_until = at.plus(SimDuration((flight * SUBTICKS_PER_SECOND as f32) as u64 + hold.0));
}

/// `owner` throws whoever it holds toward `point` (server): the landing, marked on the ground.
#[allow(clippy::too_many_arguments)]
pub(crate) fn throw(
    units: &mut [Unit],
    owner: UnitId,
    slot: u8,
    v: u8,
    spec: &Throw,
    point: Vec2,
    at: SimTime,
    map: &Map,
    events: &mut Vec<SimEvent>,
) -> Option<Area> {
    let o = units.iter().find(|u| u.id == owner && u.state.alive())?;
    let (from, team, stats, facing) = (o.state.pos, o.team, o.stats, o.state.facing);
    let rank = o.state.progress.ranks.get(slot as usize).copied().unwrap_or(1);
    let bonus = o.ability(slot).map_or(0.0, |a| a.bonus_damage_at(rank));
    let u = units.iter_mut().find(|u| u.state.kit.ride == owner && u.state.kit.held && u.state.alive())?;
    let (id, body) = (u.id, u.collision_radius);
    let st = &mut u.state;
    let way = point - from;
    let dir = if way == Vec2::ZERO { facing } else { way.normalize_or_zero() };
    let to = crate::world::blink_landing(map, from, dir, way.length().min(spec.range), body);
    let time = (spec.airtime(to.distance(from)) * SUBTICKS_PER_SECOND as f32) as u64;
    let end_at = SimTime(at.0 + time);
    st.kit.end_ride();
    st.pos = from;
    st.face(dir);
    st.detour = None;
    let speed = to.distance(from) / (time as f32 / SUBTICKS_PER_SECOND as f32);
    st.dash = Some(DashMove { mode: DashMode::Through, ..DashMove::to(dir, to, speed, end_at) });
    events.push(SimEvent::Dashed { unit: id, from, to, at, end_at });
    Some(Area {
        id: 0,
        owner,
        team,
        center: to,
        radius: spec.radius,
        spawn_at: at,
        detonate_at: end_at,
        kind: spec.damage.kind,
        power: spec.damage.raw(stats.attack_damage, stats.ability_power) + bonus,
        cast_seq: 0,
        cc: spec.cc,
        shot: 0,
        slot,
        pulses: Pulses::NONE,
        lingering: false,
        variant: v,
    })
}

// --- Bones, puppets, souls, motes (server) ----------------------------------------------------

/// Bones this far outside the circle still get up: nobody should have to aim at a bone's edge.
const WAKE_BESIDE: f32 = 60.0;
/// How near an enemy champion must come to crush bones, and an ally to take a mote.
const CRUSH: f32 = 75.0;
const TAKE: f32 = 105.0;
const MOTE_FOR: SimDuration = SimDuration::from_millis(20_000);
const MOTES_MOST: usize = 3;
const MOTE_HASTE: u8 = 15;
const MOTE_HASTE_FOR: SimDuration = SimDuration::from_millis(1500);
/// A puppet looks this far for an enemy, keeps this close to its owner, and turns back beyond.
const PUPPET_NOTICE: f32 = 550.0;
const PUPPET_HEEL: f32 = 260.0;
const PUPPET_LEASH: f32 = 950.0;
/// At most this many puppets each (whoever made them).
const PUPPETS_MOST: usize = 9;

pub fn is_puppet_of(u: &Unit, owner: UnitId) -> bool {
    u.summon.is_some_and(|s| s.owner == owner && matches!(s.kind, SummonKind::Puppet | SummonKind::Risen))
}

fn gone(u: &mut Unit, at: SimTime, events: &mut Vec<SimEvent>) {
    let st = &mut u.state;
    *st = UnitState { respawn_at: Some(SimTime(u64::MAX)), facing: st.facing, ..UnitState::new(st.pos, 0.0) };
    events.push(SimEvent::Died { unit: u.id, killer: u.id, at, respawn_at: SimTime(u64::MAX) });
}

fn tied(kind: SummonKind, owner: UnitId, slot: u8, until: SimTime, share_pct: u8) -> Summon {
    Summon { slot, until, share_pct, ..Summon::proxy(kind, owner) }
}

/// A small unit of `owner`'s that a kit makes.
fn small(id: UnitId, team: Team, pos: Vec2, radii: (f32, f32), stats: crate::champion::Stats, s: Summon) -> Unit {
    let mut u = Unit::new(id, UnitKind::Summon, team, pos, radii, stats);
    u.brain = Some(Brain::Summon);
    u.summon = Some(s);
    u
}

/// The puppet a pile of bones gets up as.
fn puppet(id: UnitId, o: &Unit, pos: Vec2, slot: u8, until: SimTime, share_pct: u8) -> Unit {
    let level = o.state.progress.level.max(1) as f32;
    let stats = crate::champion::Stats {
        max_health: 130.0 + 22.0 * level,
        armor: 15.0 + 2.0 * level,
        magic_resist: 15.0 + 1.5 * level,
        attack_damage: 10.0 + 2.0 * level + o.stats.ability_power * share_pct as f32 / 100.0,
        move_speed: 380.0,
        ..crate::champion::Stats::NONE
    };
    let mut u = small(id, o.team, pos, (24.0, 45.0), stats, tied(SummonKind::Puppet, o.id, slot, until, 100));
    u.attack = Some(AttackSpec { range: 110.0, attack_speed: 0.8, windup_fraction: 0.3, bolt_speed: 0.0 });
    u.state.facing = o.state.facing;
    u
}

/// What `units`' puppets do next: fight whoever their owner fights, else the nearest enemy,
/// else keep to the owner.
pub(crate) fn heel(units: &mut [Unit], hidden: &[Vec<UnitId>; 3], map: &Map) {
    if !units.iter().any(|u| u.brain == Some(Brain::Summon) && u.summon.is_some_and(|s| is_walker(s.kind))) {
        return;
    }
    struct Seen {
        id: UnitId,
        team: Team,
        pos: Vec2,
        wild: bool,
        champion: bool,
    }
    let seen: Vec<Seen> = units
        .iter()
        .filter(|u| u.targetable() && !u.kind.is_structure() && u.kind != UnitKind::Ward)
        .map(|u| Seen {
            id: u.id,
            team: u.team,
            pos: u.state.pos,
            wild: u.kind == UnitKind::Monster,
            champion: u.seeming() == UnitKind::Champion,
        })
        .collect();
    let owners: Vec<(UnitId, Vec2, Order)> = units
        .iter()
        .filter(|u| u.kind == UnitKind::Champion && u.state.alive())
        .map(|u| (u.id, u.state.pos, u.state.order))
        .collect();
    for u in units.iter_mut().filter(|u| u.brain == Some(Brain::Summon) && u.state.alive()) {
        let Some(s) = u.summon.filter(|s| is_walker(s.kind)) else { continue };
        let Some(&(_, home, order)) = owners.iter().find(|(id, ..)| *id == s.owner) else { continue };
        if u.state.dash.is_some() || u.state.attack.is_some() {
            continue;
        }
        let me = u.state.pos;
        let hide = &hidden[u.team as usize];
        let after = if let Order::Attack(id) = order { Some(id) } else { None };
        let now = if let Order::Attack(id) = u.state.order { Some(id) } else { None };
        let pick = seen
            .iter()
            .filter(|t| t.team != u.team && hide.binary_search(&t.id).is_err())
            .filter(|t| !t.wild || after == Some(t.id))
            .filter(|t| t.pos.distance(me) <= PUPPET_NOTICE && t.pos.distance(home) <= PUPPET_LEASH)
            .min_by(|a, b| {
                // The owner's target, then the one it's on, then champions before others.
                let rank = |t: &Seen| {
                    let d = t.pos.distance(me);
                    d - if after == Some(t.id) { 600.0 } else { 0.0 }
                        - if now == Some(t.id) { 120.0 } else { 0.0 }
                        - if t.champion { 200.0 } else { 0.0 }
                };
                rank(a).total_cmp(&rank(b)).then(a.id.cmp(&b.id))
            });
        match pick {
            Some(t) if now != Some(t.id) => u.state.set_order(Order::Attack(t.id), map),
            Some(_) => {}
            None if me.distance(home) > PUPPET_HEEL => {
                // Somewhere near the owner, each to its own side; not a new path every tick.
                let n = u.id.0;
                let side = Vec2::new(
                    ((n % 3) as f32 - 1.0) * 105.0 + (n * 7 % 5) as f32 * 18.0,
                    ((n / 3 % 3) as f32 - 1.0) * 105.0 + (n * 3 % 7) as f32 * 14.0,
                );
                let to = home + side;
                let going = u.state.path.goal().is_some_and(|g| g.distance(to) < 200.0);
                if !going || now.is_some() {
                    u.state.set_order(Order::MoveTo(crate::QPoint::from_vec2(to)), map);
                }
            }
            None if now.is_some() => u.state.set_order(Order::Idle, map),
            None => {}
        }
    }
}

fn is_walker(k: SummonKind) -> bool {
    matches!(k, SummonKind::Puppet | SummonKind::Risen)
}

/// Pull `owner`'s strings (server): its puppets leap to `point`, and the landing is an area.
#[allow(clippy::too_many_arguments)]
pub(crate) fn pull(
    units: &mut [Unit],
    owner: UnitId,
    slot: u8,
    v: u8,
    spec: &Strings,
    point: Vec2,
    at: SimTime,
    s1: SimTime,
    map: &Map,
    events: &mut Vec<SimEvent>,
) -> Option<Area> {
    let o = units.iter().find(|u| u.id == owner)?;
    let (team, stats) = (o.team, o.stats);
    let rank = o.state.progress.ranks.get(slot as usize).copied().unwrap_or(1);
    let bonus = o.ability(slot).map_or(0.0, |a| a.bonus_damage_at(rank));
    let end_at = at.plus(spec.delay).max(SimTime(s1.0 + 1));
    let mut n = 0u32;
    for u in units.iter_mut().filter(|u| is_puppet_of(u, owner) && u.state.alive()) {
        let st = &mut u.state;
        if st.pos.distance(point) > spec.reach || st.dash.is_some() || u.held_by.is_some() {
            continue;
        }
        n += 1;
        // Each to its own spot around the point.
        let side = Vec2::new(((n % 3) as f32 - 1.0) * 45.0, ((n / 3 % 3) as f32 - 1.0) * 45.0);
        let way = point + side - st.pos;
        let dir = way.normalize_or_zero();
        let to = crate::world::blink_landing(map, st.pos, dir, way.length(), u.collision_radius);
        let time = (end_at.0 - s1.0) as f32 / SUBTICKS_PER_SECOND as f32;
        let speed = to.distance(st.pos) / time;
        st.cancel_attack(at);
        st.face(dir);
        st.set_order(Order::Idle, map);
        st.dash = Some(DashMove { mode: DashMode::Through, ..DashMove::to(dir, to, speed, end_at) });
        events.push(SimEvent::Dashed { unit: u.id, from: st.pos, to, at, end_at });
    }
    if n == 0 {
        return None;
    }
    let one = spec.damage.raw(stats.attack_damage, stats.ability_power) + bonus;
    Some(Area {
        id: 0,
        owner,
        team,
        center: point,
        radius: spec.radius,
        spawn_at: at,
        detonate_at: end_at,
        kind: spec.damage.kind,
        power: one * (1.0 + spec.each * (n - 1) as f32),
        cast_seq: 0,
        cc: if n >= spec.need as u32 { spec.cc } else { Cc::None },
        shot: 0,
        slot,
        pulses: Pulses::NONE,
        lingering: false,
        variant: v,
    })
}

/// `owner`'s bones within `blast` get up.
fn wake(units: &mut Vec<Unit>, next: &mut u32, blast: &Area, events: &mut Vec<SimEvent>) {
    let Some(o) = units.iter().find(|u| u.id == blast.owner && u.state.alive()).cloned() else { return };
    let Some((duration, share_pct)) = o.ability(blast.slot).and_then(|a| {
        a.riders
            .iter()
            .find_map(|r| if let Rider::Wake { duration, share_pct } = *r { Some((duration, share_pct)) } else { None })
    }) else {
        return;
    };
    let mut room =
        PUPPETS_MOST.saturating_sub(units.iter().filter(|u| is_puppet_of(u, o.id) && u.state.alive()).count());
    let mut up = Vec::new();
    for u in units.iter_mut() {
        let bones = u.summon.is_some_and(|s| s.kind == SummonKind::Bones && s.owner == o.id) && u.state.alive();
        if bones && room > 0 && u.state.pos.distance(blast.center) <= blast.radius + WAKE_BESIDE {
            room -= 1;
            up.push(u.state.pos);
            gone(u, blast.detonate_at, events);
        }
    }
    for pos in up {
        units.push(puppet(UnitId(*next), &o, pos, blast.slot, blast.detonate_at.plus(duration), share_pct));
        *next += 1;
    }
}

/// Whose doom `u` died under: the mark it carried, or one that the blow itself brought.
fn doomed_by(units: &[Unit], u: &Unit, at: SimTime, events: &[SimEvent]) -> Option<(UnitId, SimDuration, u8)> {
    let doom = |owner: UnitId| {
        let o = units.iter().find(|o| o.id == owner && o.state.alive())?;
        (0..4).find_map(|s| {
            o.ability(s)?.riders.iter().find_map(|r| {
                if let Rider::Doom { rise, share_pct, .. } = *r { Some((owner, rise, share_pct, s)) } else { None }
            })
        })
    };
    let k = &u.state.kit;
    if k.doom_until > at
        && let Some((o, rise, share, _)) = doom(k.doom_by)
    {
        return Some((o, rise, share));
    }
    events.iter().rev().find_map(|e| match *e {
        SimEvent::Damage { source, target, origin: DamageOrigin::Ability(slot), .. } if target == u.id => {
            doom(source).filter(|d| d.3 == slot).map(|(o, rise, share, _)| (o, rise, share))
        }
        _ => None,
    })
}

/// After a tick's effects: what the dead leave, what blasts wake, whom hits mark, whose souls
/// come out, and what lies about to be walked over.
#[allow(clippy::too_many_arguments)]
pub(crate) fn settle(
    units: &mut Vec<Unit>,
    next: &mut u32,
    map: &Map,
    rng: &mut Pcg32,
    blasts: &[Area],
    events: &mut Vec<SimEvent>,
    from: usize,
    s0: SimTime,
    s1: SimTime,
) {
    let any = |f: &dyn Fn(&Unit) -> bool| units.iter().any(f);
    let made = any(&|u| u.summon.is_some());
    let has_rider = |u: &Unit| {
        u.kind == UnitKind::Champion
            && (0..4).any(|s| {
                u.ability(s).is_some_and(|a| {
                    a.has(|r| matches!(r, Rider::Wake { .. } | Rider::Doom { .. } | Rider::Soul { .. }))
                })
            })
    };
    let passive =
        |u: &Unit| u.champion.filter(|_| u.kind == UnitKind::Champion).map_or(Passive::None, |c| c.def().passive);
    let keepers = any(&|u| matches!(passive(u), Passive::Remains { .. } | Passive::Motes { .. }));
    if !made && !keepers && !any(&has_rider) {
        return;
    }
    let tick: Vec<SimEvent> = events[from..].to_vec();

    // Hits first: marks and souls.
    for e in &tick {
        let SimEvent::Damage { source, target, origin: DamageOrigin::Ability(slot), at, .. } = *e else { continue };
        let Some(o) = units.iter().find(|u| u.id == source && u.kind == UnitKind::Champion) else { continue };
        let Some(a) = o.ability(slot) else { continue };
        let here = o.state.pos;
        for r in a.riders {
            match r {
                Rider::Doom { duration, .. } => {
                    if let Some(t) = champion(units, target) {
                        (t.state.kit.doom_by, t.state.kit.doom_until) = (source, at.plus(duration));
                    }
                }
                Rider::Soul { duration, share_pct, .. } => {
                    let Some(t) = champion(units, target) else { continue };
                    let mut soul = t.clone();
                    let away = (t.state.pos - here).normalize_or_zero();
                    let victim = t.state.pos;
                    soul.id = UnitId(*next);
                    soul.kind = UnitKind::Summon;
                    soul.owner = None;
                    soul.brain = Some(Brain::Summon);
                    soul.attack = None;
                    soul.collision_radius = 0.0;
                    let pos = crate::world::blink_landing(map, here, away, 130.0, 30.0);
                    soul.state = UnitState {
                        health: soul.stats.max_health,
                        progress: soul.state.progress,
                        facing: (victim - pos).normalize_or_zero(),
                        ..UnitState::new(pos, 0.0)
                    };
                    soul.summon = Some(Summon {
                        tied: target,
                        ..tied(SummonKind::Soul, source, slot, at.plus(duration), share_pct)
                    });
                    // One soul to a champion: an older one goes back.
                    for old in units.iter_mut().filter(|u| u.state.alive()) {
                        if old.summon.is_some_and(|s| s.kind == SummonKind::Soul && s.tied == target) {
                            gone(old, at, events);
                        }
                    }
                    *next += 1;
                    units.push(soul);
                }
                _ => {}
            }
        }
    }

    // What hurts a soul hurts its owner.
    for e in &tick {
        let SimEvent::Damage { source, target, origin, kind, amount, absorbed, at, .. } = *e else { continue };
        let Some(s) = units.iter().find(|u| u.id == target).and_then(|u| u.summon) else { continue };
        if s.kind == SummonKind::Soul
            && let Some(t) = champion(units, s.tied)
        {
            crate::world::damage(t, source, origin, (amount + absorbed) * s.share_pct as f32 / 100.0, kind, at, events);
        }
    }

    // The dead: bones for whoever gathers them, and the doomed get up.
    let dead: Vec<(UnitId, SimTime)> = events[from..]
        .iter()
        .filter_map(|e| if let SimEvent::Died { unit, at, .. } = *e { Some((unit, at)) } else { None })
        .collect();
    for (id, at) in dead {
        let Some(u) = units.iter().find(|u| u.id == id).cloned() else { continue };
        if !matches!(u.kind, UnitKind::Champion | UnitKind::Minion | UnitKind::Monster) {
            continue;
        }
        if u.kind == UnitKind::Champion {
            let doom = doomed_by(units, &u, at, &events[from..]);
            if let Some(v) = units.iter_mut().find(|v| v.id == id) {
                (v.state.kit.doom_by, v.state.kit.doom_until) = (UnitId(0), SimTime(0));
            }
            if let Some((by, rise, share)) = doom
                && let Some(o) = units.iter().find(|o| o.id == by)
            {
                let mut r = u.clone();
                r.id = UnitId(*next);
                *next += 1;
                r.kind = UnitKind::Summon;
                r.team = o.team;
                r.owner = None;
                r.brain = Some(Brain::Summon);
                r.state = UnitState {
                    health: u.stats.max_health * share as f32 / 100.0,
                    progress: u.state.progress,
                    facing: u.state.facing,
                    ..UnitState::new(u.state.pos, u.stats.move_speed)
                };
                r.summon = Some(tied(SummonKind::Risen, by, 0, at.plus(rise), share));
                units.push(r);
                continue; // no bones: it's using them
            }
        }
        let keep: Vec<(UnitId, Team, u8, SimDuration)> = units
            .iter()
            .filter(|o| o.team != u.team && o.state.alive())
            .filter_map(|o| match passive(o) {
                Passive::Remains { radius, most, ms } if o.state.pos.distance(u.state.pos) <= radius => {
                    Some((o.id, o.team, most, SimDuration::from_millis(ms)))
                }
                _ => None,
            })
            .collect();
        for (owner, team, most, lasts) in keep {
            let mine: Vec<UnitId> = units
                .iter()
                .filter(|b| {
                    b.state.alive() && b.summon.is_some_and(|s| s.kind == SummonKind::Bones && s.owner == owner)
                })
                .map(|b| b.id)
                .collect();
            if mine.len() >= most as usize
                && let Some(old) = mine.iter().min().copied()
                && let Some(b) = units.iter_mut().find(|b| b.id == old)
            {
                gone(b, at, events);
            }
            let stats = crate::champion::Stats { max_health: 1.0, ..crate::champion::Stats::NONE };
            let s = tied(SummonKind::Bones, owner, 0, at.plus(lasts), 0);
            units.push(small(UnitId(*next), team, u.state.pos, (0.0, 30.0), stats, s));
            *next += 1;
        }
    }

    for b in blasts {
        wake(units, next, b, events);
    }

    // Lying about: bones are crushed, motes taken; a soul too far from its owner tears.
    let walkers: Vec<(UnitId, Team, Vec2)> = units
        .iter()
        .filter(|u| u.kind == UnitKind::Champion && u.targetable() && !u.state.flying())
        .map(|u| (u.id, u.team, u.state.pos))
        .collect();
    let mut taken: Vec<(UnitId, UnitId)> = Vec::new();
    let mut torn: Vec<(UnitId, UnitId, u8)> = Vec::new();
    for u in units.iter_mut().filter(|u| u.state.alive()) {
        let Some(s) = u.summon else { continue };
        let pos = u.state.pos;
        let near = |foe: bool, reach: f32| {
            walkers.iter().find(|(_, t, p)| (*t != u.team) == foe && p.distance(pos) <= reach).map(|w| w.0)
        };
        match s.kind {
            SummonKind::Bones if near(true, CRUSH).is_some() => gone(u, s1, events),
            SummonKind::Mote => {
                if let Some(who) = near(false, TAKE) {
                    taken.push((s.owner, who));
                    gone(u, s1, events);
                }
            }
            SummonKind::Soul => {
                let far = walkers.iter().find(|w| w.0 == s.tied).map(|w| w.2.distance(pos));
                torn.extend(far.filter(|d| *d > 0.0).map(|_| (u.id, s.owner, s.slot)));
            }
            _ => {}
        }
    }
    for (soul, owner, slot) in torn {
        let Some(Rider::Soul { tear, slow_pct, slow, .. }) = units
            .iter()
            .find(|u| u.id == owner)
            .and_then(|o| o.ability(slot))
            .and_then(|a| a.riders.into_iter().find(|r| matches!(r, Rider::Soul { .. })))
        else {
            continue;
        };
        let Some((pos, who)) = units.iter().find(|u| u.id == soul).and_then(|u| Some((u.state.pos, u.summon?.tied)))
        else {
            continue;
        };
        if units.iter().any(|u| u.id == who && u.state.pos.distance(pos) > tear as f32) {
            if let Some(t) = champion(units, who) {
                let st = &mut t.state;
                st.slow = st.slow.max(slow_pct);
                st.slowed_until = st.slowed_until.max(s1.plus(slow));
            }
            if let Some(u) = units.iter_mut().find(|u| u.id == soul) {
                gone(u, s1, events);
            }
        }
    }
    for (owner, who) in taken {
        let Some(o) = units.iter().find(|u| u.id == owner) else { continue };
        let Passive::Motes { heal, ability_power, most, .. } = passive(o) else { continue };
        let power = 1.0 + o.stats.heal_power;
        if let Some(t) = champion(units, who) {
            gear::heal(t, heal * power, s1, events);
            t.state.fx.hasten(MOTE_HASTE, s1.plus(MOTE_HASTE_FOR), 500, s1);
        }
        if who != owner
            && let Some(o) = units.iter_mut().find(|u| u.id == owner)
        {
            let p = &mut o.state.progress;
            p.light = (p.light as f32 + ability_power).min(most as f32).min(250.0) as u8;
        }
    }

    // New motes, each keeper in its own time.
    let due: Vec<(UnitId, Team, Vec2)> = units
        .iter()
        .filter(|u| u.state.alive() && !u.state.recalling())
        .filter_map(|u| match passive(u) {
            Passive::Motes { every_ms, .. } => {
                let every = SimDuration::from_millis(every_ms).0.max(1);
                let shift = u.id.0 as u64 * 977;
                ((s0.0 + shift) / every != (s1.0 + shift) / every).then_some((u.id, u.team, u.state.pos))
            }
            _ => None,
        })
        .collect();
    for (owner, team, pos) in due {
        let mine = units
            .iter()
            .filter(|u| u.state.alive() && u.summon.is_some_and(|s| s.kind == SummonKind::Mote && s.owner == owner));
        if mine.count() >= MOTES_MOST {
            continue;
        }
        // Somewhere about, where one can walk.
        const AROUND: [(f32, f32); 8] = [
            (1.0, 0.0),
            (0.707_106_77, 0.707_106_77),
            (0.0, 1.0),
            (-0.707_106_77, 0.707_106_77),
            (-1.0, 0.0),
            (-0.707_106_77, -0.707_106_77),
            (0.0, -1.0),
            (0.707_106_77, -0.707_106_77),
        ];
        let (x, y) = AROUND[(rng.next_u32() % 8) as usize];
        let far = 260.0 + (rng.next_u32() % 160) as f32;
        let at = crate::world::blink_landing(map, pos, Vec2::new(x, y), far, 65.0);
        units.push(mote(UnitId(*next), team, at, owner, s1));
        *next += 1;
    }
}

/// A mote of `owner`'s light, lit at `now`.
pub(crate) fn mote(id: UnitId, team: Team, at: Vec2, owner: UnitId, now: SimTime) -> Unit {
    let stats = crate::champion::Stats { max_health: 1.0, ..crate::champion::Stats::NONE };
    small(id, team, at, (0.0, 40.0), stats, tied(SummonKind::Mote, owner, 0, now.plus(MOTE_FOR), 0))
}

fn champion(units: &mut [Unit], id: UnitId) -> Option<&mut Unit> {
    units.iter_mut().find(|u| u.id == id && u.kind == UnitKind::Champion && u.state.alive())
}

/// What a missile that mends gives the allies it passes, if it does.
pub(crate) fn mend(units: &[Unit], owner: UnitId, slot: u8, v: u8) -> Option<f32> {
    if variant::effect(v) != variant::BASE && variant::effect(v) != variant::EMPOWERED {
        return None;
    }
    let o = units.iter().find(|u| u.id == owner && u.kind == UnitKind::Champion)?;
    let rank = o.state.progress.ranks.get(slot as usize).copied().unwrap_or(1);
    let a = o.ability(slot)?;
    a.riders.iter().find_map(|r| match *r {
        Rider::Mend { heal, heal_ap } => {
            let raw = heal + heal_ap * o.stats.ability_power + a.bonus_damage_at(rank) * 0.6;
            Some(raw * (1.0 + o.stats.heal_power))
        }
        _ => None,
    })
}
