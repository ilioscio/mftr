//! Plays built on a kit's hook (25): when to raise a guard, take a form and let its bank go, set
//! up doubles and trade places with them, and to strike on the beat. Read from the ability data,
//! so any champion made of the same parts is played the same way.

use crate::agent::{Agent, Ctx};
use crate::dodge::Threat;
use crate::kit;
use crate::micro::{self, cast};
use mftr_sim::ability::{Effect, Rider};
use mftr_sim::{CommandKind, SimDuration, SimTime, Unit, UnitKind, Vec2};

fn secs(d: SimDuration) -> f32 {
    d.0 as f32 / mftr_sim::time::SUBTICKS_PER_SECOND as f32
}

/// The slot whose cast now is `f`, if it's ready.
fn ready<T>(c: &Ctx, f: impl Fn(Effect) -> Option<T>) -> Option<(u8, T)> {
    (0..4u8).filter(|s| c.me.can_cast(c.now, *s)).find_map(|s| f(c.me.ability_now(s, c.now)?.effect).map(|x| (s, x)))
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
    let (slot, _) = ready(c, |e| match e {
        Effect::Effigy(x) if x.scatter <= 0.0 || st.health / max < 0.2 => Some(x),
        _ => None,
    })?;
    Some(cast(slot, st.pos))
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
    if a.rng_f32() > a.p.ability_use {
        return None;
    }
    if let Some((slot, e)) = ready(c, |e| if let Effect::Effigy(x) = e { Some(x) } else { None }) {
        let ring = e.scatter > 0.0;
        let at = st.pos + (t.state.pos - st.pos).normalize_or_zero() * d.min(e.range);
        if ring && worth && d < e.range + 250.0 {
            return Some(cast(slot, at));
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
