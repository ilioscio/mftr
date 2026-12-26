//! Plays built on a kit's hook (25): when to raise a guard, take a form and let its bank go, set
//! up doubles and trade places with them, to strike on the beat, to heat a furnace and what to
//! steal. Read from the ability data,
//! so any champion made of the same parts is played the same way.

use crate::agent::{Agent, Ctx};
use crate::dodge::Threat;
use crate::kit;
use crate::micro::{self, cast};
use mftr_sim::ability::{Ability, Effect, Rider, variant};
use mftr_sim::items::Passive;
use mftr_sim::kit::SummonKind;
use mftr_sim::{CommandKind, SimDuration, SimTime, Unit, UnitKind, Vec2};

fn secs(d: SimDuration) -> f32 {
    d.0 as f32 / mftr_sim::time::SUBTICKS_PER_SECOND as f32
}

/// The slot whose cast now is `f`, if it's ready.
fn ready<T>(c: &Ctx, f: impl Fn(Effect) -> Option<T>) -> Option<(u8, T)> {
    (0..4u8).filter(|s| c.can(*s)).find_map(|s| f(c.me.ability_now(s, c.now)?.effect).map(|x| (s, x)))
}

fn acting(c: &Ctx) -> bool {
    let st = &c.me.state;
    st.stunned_until > c.now || st.dash.is_some() || st.cast.is_some()
}

/// An ability is about to hit us: hold the guard up for it. For what would hold us or hurt us,
/// and sooner with someone in reach of its answer.
pub fn guard(c: &Ctx, t: &Threat, walks_out: bool) -> Option<CommandKind> {
    if crate::tier::off("hooks") || acting(c) {
        return None;
    }
    let (slot, g) = ready(c, |e| if let Effect::Guard(g) = e { Some(g) } else { None })?;
    if t.hits_in > (secs(g.duration) - 0.15).min(0.55) || t.hits_in < 0.02 {
        return None;
    }
    let answers = c.b.enemies.iter().any(|e| e.state.pos.distance(c.me.state.pos) < g.radius + e.gameplay_radius);
    let hurt = c.me.state.health < c.me.stats.max_health * 0.6;
    // A small shot from far off isn't worth it: that's the bait.
    (answers || ((t.hard || hurt) && !walks_out)).then(|| cast(slot, c.me.state.pos))
}

/// Whether hitting `t` with an ability now would only ring its guard. Learners don't look.
pub fn guarded(a: &Agent, c: &Ctx, t: &Unit) -> bool {
    a.p.strategy >= 1 && t.state.kit.guarding(c.now)
}

/// What anyone can see `u` would cast from `slot`: burning hands say that the next one is
/// white-hot, the flame over a thief's head whose ultimate it holds.
pub fn apparent(u: &Unit, slot: u8, now: SimTime) -> Option<Ability> {
    let hot = u.champion.is_some_and(|c| u.state.kit.empowers(c.def().passive, now));
    let slots = if u.anchored() { 4 } else { 3 };
    if hot && slot < slots { u.ability_at(slot, variant::EMPOWERED) } else { u.ability(slot) }
}

fn hot(c: &Ctx) -> bool {
    c.me.champion.is_some_and(|ch| c.me.state.kit.empowers(ch.def().passive, c.now))
}

/// White-hot, with time left to use it: not for minions.
pub fn saves_heat(a: &Agent, c: &Ctx) -> bool {
    a.p.strategy >= 1 && !crate::tier::off("hooks") && hot(c) && c.me.state.kit.heat_until.secs_since(c.now) > 2.0
}

/// A stolen ultimate about to burn out: now or never.
pub fn burning_out(c: &Ctx) -> bool {
    let k = &c.me.state.kit;
    k.loaded(c.now) && k.stolen_until.secs_since(c.now) < 7.0
}

/// R would take an ultimate now, not cast one.
pub fn thief(c: &Ctx) -> bool {
    matches!(c.me.ability(3).map(|a| a.effect), Some(Effect::Steal(_)))
}

/// Take the ultimate that's worth the most to us against `t`, from whoever in reach has it.
fn steal(c: &Ctx, t: &Unit) -> Option<CommandKind> {
    let (slot, s) = ready(c, |e| if let Effect::Steal(s) = e { Some(s) } else { None })?;
    let k = &c.me.state.kit;
    let rank = kit::rank(c.me, slot, true);
    let worth = |a: &Ability| {
        let own = match a.effect {
            Effect::Form(f) => 90.0 + if f.flying { 60.0 } else { 0.0 },
            Effect::Effigy(e) => 60.0 * e.count.max(1) as f32,
            // Nobody to call, nothing in it.
            Effect::Call(x) => {
                let far = |u: &&&Unit| (700.0..x.range).contains(&u.state.pos.distance(c.me.state.pos));
                if c.b.allies.iter().filter(far).count() > 0 { 120.0 } else { 0.0 }
            }
            _ => 0.0,
        };
        let (kind, raw) = kit::raw_damage(a, c.me, rank);
        own + kit::mitigated(kind, raw, t) + kit::cc_seconds(a) * 80.0
    };
    c.b.enemies
        .iter()
        .filter(|e| e.targetable() && e.seeming() == UnitKind::Champion)
        .filter(|e| e.state.pos.distance(c.me.state.pos) <= s.range)
        .filter(|e| !(e.id == k.robbed && k.robbed_until > c.now))
        .filter_map(|e| {
            let a = e.champion?.ability(3).filter(|a| !matches!(a.effect, Effect::Steal(_)))?;
            Some((worth(&mftr_sim::bonds::stolen(a)), e))
        })
        .filter(|(w, _)| *w > 60.0)
        .max_by(|x, y| x.0.total_cmp(&y.0))
        .map(|(_, e)| cast(slot, e.state.pos))
}

/// A stolen ultimate that reaches less far than our own attacks: walk in for it, once `t` is worn
/// down or the flame is about to go out, and not into a crowd or its turret.
fn step_in(c: &Ctx, t: &Unit) -> Option<CommandKind> {
    let (me, now) = (c.me, c.now);
    let ab = me.ability_now(3, now).filter(|_| me.state.kit.loaded(now) && me.can_cast(now, 3))?;
    let reach = kit::reach(&ab);
    let range = me.attack.map_or(150.0, |s| s.range);
    if !kit::use_of(&ab).damage || reach <= 0.0 || reach >= range {
        return None;
    }
    let share = |u: &Unit| u.state.health / u.stats.max_health.max(1.0);
    let crowd = c.b.enemies.iter().filter(|e| e.state.pos.distance(t.state.pos) < 700.0).count();
    let d = me.state.pos.distance(t.state.pos);
    let in_reach = d < reach * 0.75 + t.gameplay_radius;
    if in_reach || d > range + 200.0 || crowd > 1 || share(me) < 0.45 || !(burning_out(c) || share(t) < 0.5) {
        return None;
    }
    let to = t.state.pos + (me.state.pos - t.state.pos).normalize_or_zero() * reach * 0.6;
    let open = c.b.world.map().walkable(to, 40.0) && !micro::turret_unsafe(c, to);
    open.then(|| CommandKind::MoveTo(mftr_sim::QPoint::from_vec2(to)))
}

/// Two stokes in, and the big one is ready behind the third: hop aside for it, if there's
/// nothing cheaper to cast and `t` is where the big one reaches.
fn stoke(a: &Agent, c: &Ctx, t: &Unit) -> Option<CommandKind> {
    let Passive::Furnace { stacks, .. } = c.me.champion?.def().passive else { return None };
    let (st, now) = (&c.me.state, c.now);
    if a.p.strategy < 2 || st.kit.heat + 1 != stacks || st.kit.heat_until <= now {
        return None;
    }
    let soon = |s: u8| st.cooldowns[s as usize] <= now.plus(SimDuration::from_millis(700));
    let d = st.pos.distance(t.state.pos);
    let big = (0..3u8).any(|s| {
        soon(s)
            && c.me
                .ability_at(s, variant::EMPOWERED)
                .is_some_and(|x| kit::cc_seconds(&x) > 0.0 && kit::reach(&x) * 0.75 > d)
    });
    let (slot, b) = ready(c, |e| if let Effect::Blink(b) = e { Some(b) } else { None })?;
    let others =
        (0..3u8).filter(|s| *s != slot && c.can(*s)).any(|s| c.me.ability(s).is_some_and(|x| kit::reach(&x) > d));
    if !big || slot > 2 || others || st.health < c.me.stats.max_health * 0.3 {
        return None;
    }
    // Across the line between them, a little back when it's close.
    let to = (t.state.pos - st.pos).normalize_or_zero();
    let back = if d < 450.0 { 0.6 } else { 0.0 };
    [1.0, -1.0]
        .map(|side| st.pos + (Vec2::new(-to.y, to.x) * side - to * back).normalize_or_zero() * b.range)
        .into_iter()
        .find(|p| c.b.world.map().walkable(*p, 40.0) && !micro::turret_unsafe(c, *p))
        .map(|p| cast(slot, p))
}

/// Our own doubles still standing.
fn doubles<'a, 'w>(c: &'a Ctx<'a, 'w>) -> impl Iterator<Item = &'w Unit> + 'a {
    let me = c.me.id;
    c.b.world.units().iter().filter(move |u| mftr_sim::kit::is_effigy_of(u, me) && u.state.alive())
}

fn nearest_enemy(c: &Ctx, p: Vec2) -> f32 {
    c.b.enemies.iter().map(|e| e.state.pos.distance(p)).fold(f32::MAX, f32::min)
}

/// In trouble: leave a double behind to be hit in our place, or trade places with one that's
/// better off.
pub fn slip(c: &Ctx, fleeing: bool) -> Option<CommandKind> {
    if crate::tier::off("hooks") || acting(c) {
        return None;
    }
    if let Some(cmd) = crate::mooring::slip(c, fleeing) {
        return Some(cmd);
    }
    let (me, st) = (c.me, &c.me.state);
    let max = me.stats.max_health.max(1.0);
    let focused = c.memory.damage_on(me.id, 1.5, c.now) / max > 0.14 + 0.06 * c.persona.nerve.max(0.0);
    let low = st.health / max < 0.4;
    let near = nearest_enemy(c, st.pos);
    if near > 700.0 || st.kit.stealthed(c.now) || !(fleeing || focused || low) {
        return None;
    }
    if let Some((slot, tr)) = ready(c, |e| if let Effect::Trade(t) = e { Some(t) } else { None })
        && (low || fleeing)
        && let Some(d) = doubles(c)
            .filter(|d| d.state.pos.distance(st.pos) <= tr.range)
            .filter(|d| nearest_enemy(c, d.state.pos) > near + 250.0 && !micro::turret_unsafe(c, d.state.pos))
            .max_by(|a, b| nearest_enemy(c, a.state.pos).total_cmp(&nearest_enemy(c, b.state.pos)))
    {
        return Some(cast(slot, d.state.pos));
    }
    // (The ring is for a fight; it's spent on getting away only when nearly dead.)
    let (slot, x) = ready(c, |e| match e {
        Effect::Effigy(x) if x.scatter <= 0.0 || st.health / max < 0.2 => Some(x),
        _ => None,
    })?;
    // (One that's thrown goes the way out, to trade with.)
    let home = c.k.homes[c.b.team as usize];
    let out = if x.scatter <= 0.0 { (home - st.pos).normalize_or_zero() * x.range } else { Vec2::ZERO };
    Some(cast(slot, st.pos + out))
}

/// Going for `t`: what the kit sets up before the blows, and what it finishes with.
pub fn fight(a: &mut Agent, c: &Ctx, t: &Unit) -> Option<CommandKind> {
    if crate::tier::off("hooks") || acting(c) || t.seeming() != UnitKind::Champion {
        return None;
    }
    let (me, st, now) = (c.me, &c.me.state, c.now);
    let d = st.pos.distance(t.state.pos);
    let reach = me.attack.map_or(150.0, |s| s.range) + t.gameplay_radius;
    let share = t.state.health / t.stats.max_health.max(1.0);
    let crowd = c.b.enemies.iter().filter(|e| e.state.pos.distance(st.pos) < 900.0).count();
    // Worth something with a long cooldown: a real fight, not the end of one.
    let worth = crowd >= 2 || (share > 0.3 && st.health > me.stats.max_health * 0.2);

    if let Some(cmd) = crate::mooring::fight(a, c, t) {
        return Some(cmd);
    }
    // Through a double that stands by them, when they're out of our reach: the next hit comes
    // from the dark, and from behind.
    if d > reach + 150.0
        && let Some((slot, tr)) = ready(c, |e| if let Effect::Trade(t) = e { Some(t) } else { None })
        && let Some(twin) = doubles(c)
            .filter(|u| u.state.pos.distance(st.pos) <= tr.range)
            .filter(|u| u.state.pos.distance(t.state.pos) < reach + 60.0)
            .find(|u| !micro::turret_unsafe(c, u.state.pos))
    {
        return Some(cast(slot, twin.state.pos));
    }
    if let Some(cmd) = soul(c, t, reach) {
        return Some(cmd);
    }
    if a.rng_f32() > a.p.ability_use {
        return None;
    }
    if let Some(cmd) = steal(c, t).or_else(|| stoke(a, c, t)).or_else(|| step_in(c, t)) {
        return Some(cmd);
    }
    if let Some(cmd) = strings(a, c, t).or_else(|| raise(c, t)) {
        return Some(cmd);
    }
    if let Some((slot, e)) = ready(c, |e| if let Effect::Effigy(x) = e { Some(x) } else { None }) {
        let ring = e.scatter > 0.0;
        let at = st.pos + (t.state.pos - st.pos).normalize_or_zero() * d.min(e.range);
        if ring && worth && d < e.range + 250.0 {
            return Some(cast(slot, at));
        }
        // One thrown ahead stands behind them, to come through.
        if !ring && e.range > 0.0 {
            if d > reach + 60.0 && d < e.range + 100.0 && worth {
                return Some(cast(slot, at));
            }
            return None;
        }
        // One double: it walks at them while we come round unseen.
        if !ring && d > reach + 60.0 && d < 750.0 && !st.kit.stealthed(now) {
            return Some(cast(slot, st.pos));
        }
    }
    if worth
        && d < reach + 250.0
        && let Some((slot, _)) = ready(c, |e| if let Effect::Form(f) = e { Some(f) } else { None })
    {
        return Some(cast(slot, t.state.pos));
    }
    None
}

/// Our units of this kind, still about.
fn made<'a, 'w>(c: &'a Ctx<'a, 'w>, kind: SummonKind) -> impl Iterator<Item = &'w Unit> + 'a {
    let me = c.me.id;
    let is = move |u: &&Unit| u.state.alive() && u.summon.is_some_and(|s| s.kind == kind && s.owner == me);
    c.b.world.units().iter().filter(is)
}

/// Where `t` will be in `secs` if it goes on as it goes (people rarely go on all the way).
fn ahead(c: &Ctx, t: &Unit, secs: f32) -> Vec2 {
    t.state.pos + crate::memory::velocity(t, c.now) * secs * 0.6
}

/// Pull the strings on `t`: with enough puppets to hold it, with any for a kill, or on somebody
/// who can't walk off the spot.
fn strings(a: &Agent, c: &Ctx, t: &Unit) -> Option<CommandKind> {
    let (slot, s) = ready(c, |e| if let Effect::Strings(s) = e { Some(s) } else { None })?;
    let at = ahead(c, t, secs(s.delay));
    if c.me.state.pos.distance(at) > s.range + s.radius * 0.5 {
        return None;
    }
    let n = bonds_near(c, at, s.reach);
    let held = t.state.rooted_until > c.now || t.state.stunned_until > c.now || t.state.slowed_until > c.now;
    let low = t.state.health / t.stats.max_health.max(1.0) < 0.25;
    // A learner pulls as soon as there's a string.
    let enough = if a.p.strategy == 0 { 1 } else { s.need as usize };
    (n >= enough || (n > 0 && (held || low))).then(|| cast(slot, at))
}

fn bonds_near(c: &Ctx, at: Vec2, reach: f32) -> usize {
    made(c, SummonKind::Puppet).chain(made(c, SummonKind::Risen)).filter(|u| u.state.pos.distance(at) <= reach).count()
}

/// Raise the dead for a fight with `t`: under its feet when the bones lie there, else where the
/// most of them are, if they're near enough to matter.
fn raise(c: &Ctx, t: &Unit) -> Option<CommandKind> {
    let (slot, ar) = (0..3u8).filter(|s| c.can(*s)).find_map(|s| {
        let ab = c.me.ability_now(s, c.now)?;
        let wakes = ab.has(|r| matches!(r, Rider::Wake { .. }));
        if let Effect::Area(ar) = ab.effect { wakes.then_some((s, ar)) } else { None }
    })?;
    let bones: Vec<Vec2> = made(c, SummonKind::Bones).map(|b| b.state.pos).collect();
    let hit = ahead(c, t, secs(ar.windup) + secs(ar.delay));
    let worth = |p: Vec2| {
        let n = bones.iter().filter(|b| b.distance(p) <= ar.radius + 40.0).count() as f32;
        n + if hit.distance(p) <= ar.radius { 1.2 } else { 0.0 }
    };
    let me = c.me.state.pos;
    let best = bones
        .iter()
        .flat_map(|b| [*b, (*b + hit) * 0.5])
        .filter(|p| p.distance(me) <= ar.range && p.distance(t.state.pos) < 700.0)
        .max_by(|a, b| worth(*a).total_cmp(&worth(*b)))?;
    (worth(best) >= 2.0).then(|| cast(slot, best))
}

/// `t` is out of reach but its soul isn't: hit that.
fn soul(c: &Ctx, t: &Unit, reach: f32) -> Option<CommandKind> {
    let me = c.me.state.pos;
    if me.distance(t.state.pos) <= reach {
        return None;
    }
    let is = |u: &&Unit| {
        u.team != c.me.team
            && u.targetable()
            && u.summon.is_some_and(|s| s.kind == SummonKind::Soul && s.tied == t.id)
            && u.state.pos.distance(me) <= reach + 60.0
    };
    c.b.world.units().iter().find(is).map(|u| CommandKind::Attack(u.id))
}

/// An enemy's bones or a friend's light lies close by and nobody's about to punish it: walk
/// over it.
pub fn tread(a: &Agent, c: &Ctx) -> Option<CommandKind> {
    if crate::tier::off("hooks") || a.p.strategy == 0 || acting(c) || c.me.state.attack.is_some() {
        return None;
    }
    let me = c.me.state.pos;
    if nearest_enemy(c, me) < 550.0 - 150.0 * c.persona.nerve {
        return None;
    }
    if let Some(cmd) = crate::mooring::fetch(c) {
        return Some(cmd);
    }
    if let Some(p) = mote(c) {
        return Some(CommandKind::MoveTo(mftr_sim::QPoint::from_vec2(p)));
    }
    let is =
        |u: &&Unit| u.state.alive() && u.team != c.me.team && u.summon.is_some_and(|s| s.kind == SummonKind::Bones);
    c.b.world
        .units()
        .iter()
        .filter(is)
        .map(|u| u.state.pos)
        .filter(|p| p.distance(me) < 320.0 && nearest_enemy(c, *p) > 450.0 && !micro::turret_unsafe(c, *p))
        .min_by(|a, b| a.distance(me).total_cmp(&b.distance(me)))
        .map(|p| CommandKind::MoveTo(mftr_sim::QPoint::from_vec2(p)))
}

fn share(u: &Unit) -> f32 {
    u.state.health / u.stats.max_health.max(1.0)
}

/// Inside a friend, or in somebody's hands: nothing to walk to and nothing to dodge. A guest
/// makes the host's fight its own, and steps out when that's over or the host is about to fall.
pub fn carried(a: &mut Agent, c: &Ctx) -> Option<CommandKind> {
    let (me, st, now) = (c.me, &c.me.state, c.now);
    if st.kit.held {
        return None; // (they were called for a reason)
    }
    let host = c.b.allies.iter().find(|u| u.id == st.kit.ride && u.state.alive())?;
    let near = nearest_enemy(c, st.pos);
    let there = st.pos.distance(host.state.pos) < 40.0;
    if there && a.rng_f32() < a.p.ability_use {
        // Whatever goes off around us goes off around the host.
        for slot in 0..4u8 {
            let Some(ab) = me.ability_now(slot, now).filter(|_| c.can(slot)) else { continue };
            let cmd = match ab.effect {
                Effect::Area(ar) if ar.range == 0.0 && near < ar.radius => Some(st.pos),
                Effect::Line(l) if !l.flight.pierce || near < l.range * 0.8 => {
                    c.b.enemies
                        .iter()
                        .filter(|e| e.targetable())
                        .min_by(|x, y| x.state.pos.distance(st.pos).total_cmp(&y.state.pos.distance(st.pos)))
                        .map(|e| ahead(c, e, kit::impact_time(&ab, e.state.pos.distance(st.pos))))
                        .filter(|p| p.distance(st.pos) < l.range)
                }
                _ => None,
            };
            if let Some(at) = cmd {
                return Some(cast(slot, at));
            }
        }
    }
    let (slot, _) = ready(c, |e| matches!(e, Effect::Release).then_some(()))?;
    let falling = share(host) < 0.18 && c.memory.damage_on(host.id, 1.0, now) > 0.0;
    let quiet = near > 1000.0 && st.kit.ride_until.secs_since(now) < 2.5;
    (falling || quiet).then(|| {
        // Out on the side away from them.
        let foe =
            c.b.enemies.iter().min_by(|x, y| x.state.pos.distance(st.pos).total_cmp(&y.state.pos.distance(st.pos)));
        let away = foe.map_or(Vec2::ZERO, |e| (st.pos - e.state.pos).normalize_or_zero());
        cast(slot, st.pos + away * 250.0)
    })
}

/// Friends as light: mend them with a wave, go into one that needs us or that we need, call one
/// out of trouble or into our fight, and throw whoever we hold.
pub fn light(a: &mut Agent, c: &Ctx) -> Option<CommandKind> {
    if crate::tier::off("hooks") || acting(c) {
        return None;
    }
    let (me, st, now) = (c.me, &c.me.state, c.now);
    let friends = || c.b.allies.iter().copied().filter(|u| u.id != me.id && u.targetable() && !u.state.recalling());
    let hit = |u: &Unit, s: f32| c.memory.damage_on(u.id, s, now) / u.stats.max_health.max(1.0);
    let near = nearest_enemy(c, st.pos);

    if let Some((slot, t)) = ready(c, |e| if let Effect::Throw(t) = e { Some(t) } else { None }) {
        let held = c.b.allies.iter().find(|u| u.state.kit.ride == me.id && u.state.kit.held)?;
        if held.state.pos.distance(st.pos) > 60.0 {
            return None;
        }
        // Whoever was called hurt goes home, whoever came whole goes in.
        if share(held) < 0.4 {
            let home = (c.k.homes[c.b.team as usize] - st.pos).normalize_or_zero();
            return (near < 900.0).then(|| cast(slot, st.pos + home * t.range));
        }
        let lands = |e: &Unit| ahead(c, e, t.airtime(e.state.pos.distance(st.pos)));
        let caught = |p: Vec2| c.b.enemies.iter().filter(|e| lands(e).distance(p) < t.radius).count();
        let at =
            c.b.enemies
                .iter()
                .map(|e| lands(e))
                .filter(|p| p.distance(st.pos) < t.range + t.radius * 0.5 && !micro::turret_unsafe(c, *p))
                .max_by_key(|p| caught(*p))?;
        return Some(cast(slot, at));
    }

    if let Some((slot, k)) = ready(c, |e| if let Effect::Call(k) = e { Some(k) } else { None }) {
        let far = |u: &&Unit| {
            let d = u.state.pos.distance(st.pos);
            d < k.range && d > 700.0 && !crate::mooring::pinned(c, u.state.pos)
        };
        // Out of trouble, if it's any better here.
        let dying = friends()
            .filter(far)
            .find(|u| share(u) < 0.35 && hit(u, 1.5) > 0.02 && near > 800.0 && nearest_enemy(c, u.state.pos) < 700.0);
        // Into a fight worth having: somebody whole who isn't in one.
        let crowd = c.b.enemies.iter().filter(|e| e.state.pos.distance(st.pos) < 900.0).count();
        let fresh = friends().filter(far).find(|u| {
            crowd > 0
                && share(u) > 0.65
                && share(me) > 0.35
                && nearest_enemy(c, u.state.pos) > 1000.0
                && (crowd >= 2 || c.b.enemies.iter().any(|e| e.state.pos.distance(st.pos) < 900.0 && share(e) < 0.7))
        });
        if let Some(u) = dying.or(fresh) {
            return Some(cast(slot, u.state.pos));
        }
    }

    if let Some((slot, r)) = ready(c, |e| if let Effect::Ride(r) = e { Some(r) } else { None }) {
        let hurt = near < 800.0 && (hit(me, 1.5) > 0.12 || (share(me) < 0.35 && hit(me, 2.5) > 0.0));
        let nova = ready(c, |e| match e {
            Effect::Area(ar) if ar.range == 0.0 => Some(ar.radius),
            _ => None,
        });
        let best = friends()
            .filter(|u| u.state.pos.distance(st.pos) < r.range && share(u) > 0.2)
            .map(|u| {
                let close = nearest_enemy(c, u.state.pos);
                let mut want = hit(u, 2.0) * 3.0 + if share(u) < 0.5 && hit(u, 1.0) > 0.0 { 0.25 } else { 0.0 };
                // Carried in with the water ready.
                want += if nova.is_some_and(|(_, reach)| close < reach) { 0.35 } else { 0.0 };
                want += if hurt { 0.3 + 0.3 * share(u) + if close > near + 150.0 { 0.2 } else { 0.0 } } else { 0.0 };
                (want, u)
            })
            .max_by(|x, y| x.0.total_cmp(&y.0));
        if let Some((want, u)) = best
            && want > 0.45
        {
            return Some(cast(slot, u.state.pos));
        }
    }

    // A wave that mends, at whoever needs it most, and rather with an enemy behind them.
    let (slot, l, heal) = (0..3u8).filter(|s| me.can_cast(now, *s)).find_map(|s| {
        let ab = me.ability_now(s, now)?;
        let Effect::Line(l) = ab.effect else { return None };
        ab.riders.iter().find_map(|r| match *r {
            Rider::Mend { heal, heal_ap } => Some((s, l, heal + heal_ap * me.stats.ability_power)),
            _ => None,
        })
    })?;
    let at = friends()
        .filter(|u| u.state.pos.distance(st.pos) < l.range * 0.9)
        .filter(|u| u.stats.max_health - u.state.health > heal * 1.2)
        .map(|u| {
            let dir = (u.state.pos - st.pos).normalize_or_zero();
            let through = c.b.enemies.iter().any(|e| {
                let to = e.state.pos - st.pos;
                let along = to.dot(dir);
                along > 0.0 && along < l.range && (to - dir * along).length() < l.radius + e.gameplay_radius
            });
            ((1.0 - share(u)) * 1.2 + if through { 0.35 } else { 0.0 }, ahead(c, u, 0.4))
        })
        .max_by(|x, y| x.0.total_cmp(&y.0))
        .filter(|x| x.0 > 0.45)?
        .1;
    (a.rng_f32() < a.p.ability_use).then(|| cast(slot, at))
}

/// A mote of a friend's lies close by, and there's use for it.
fn mote(c: &Ctx) -> Option<Vec2> {
    let me = c.me.state.pos;
    let own = |s: &mftr_sim::kit::Summon| s.kind == SummonKind::Mote && (share(c.me) < 0.92 || s.owner == c.me.id);
    c.b.world
        .units()
        .iter()
        .filter(|u| u.state.alive() && u.team == c.me.team && u.summon.as_ref().is_some_and(own))
        .map(|u| u.state.pos)
        .filter(|p| p.distance(me) < 380.0 && nearest_enemy(c, *p) > 500.0 && !micro::turret_unsafe(c, *p))
        .min_by(|a, b| a.distance(me).total_cmp(&b.distance(me)))
}

/// What `slot`'s cast adds from the form's bank, and whether to let it go now: for a kill, or
/// before the form runs out.
pub fn bank(c: &Ctx, slot: u8) -> Option<(f32, bool)> {
    let k = &c.me.state.kit;
    let holds = c.me.ability(slot)?.has(|r| *r == Rider::Bank) && k.stage_at(slot, c.now) > 0;
    holds.then(|| (k.bank, !k.formed(c.now) || k.form_until.secs_since(c.now) < 1.8))
}

/// How long until `slot`'s follow-up is on the beat, when it's worth waiting for: the target
/// stays in reach (it's held, or close), and this tier listens.
pub fn beat_wait(a: &Agent, c: &Ctx, slot: u8, t: &Unit) -> Option<SimTime> {
    if crate::tier::off("hooks") || a.p.strategy == 0 {
        return None;
    }
    let ab = c.me.ability(slot)?;
    let k = &c.me.state.kit;
    if !ab.recast.has_beat() || k.stage_at(slot, c.now) == 0 {
        return None;
    }
    let from = SimTime(k.stage_from[slot as usize].0 - ab.recast.gap.0 + ab.recast.beat_from.0);
    if c.now >= from {
        return None;
    }
    let wait = from.secs_since(c.now);
    let v = crate::memory::velocity(t, c.now);
    let there = (t.state.pos + v * wait).distance(c.me.state.pos);
    let now = c.me.ability_now(slot, c.now)?;
    (there < kit::reach(&now) + t.gameplay_radius * 0.5).then_some(from)
}
