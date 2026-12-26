//! Threads (`mftr_sim::world::tie`): where the second throw goes, when to haul, whom to bind and
//! when to drop the knot; and for whoever hangs on one, how to get off it. Read from the parts, so
//! any champion made of them is played, and fought, the same way.

use crate::agent::{Agent, Ctx};
use crate::micro::{self, cast};
use crate::{aim, kit};
use mftr_sim::ability::{Ability, Effect, LineSkillshot, Rider};
use mftr_sim::world::{Tie, TieEnd, TieKind};
use mftr_sim::{CommandKind, QPoint, SimDuration, SimTime, Unit, UnitId, UnitKind, Vec2};

fn acting(c: &Ctx) -> bool {
    let st = &c.me.state;
    st.stunned_until > c.now || st.dash.is_some() || st.cast.is_some()
}

fn share(u: &Unit) -> f32 {
    u.state.health / u.stats.max_health.max(1.0)
}

fn champions<'a, 'w>(c: &'a Ctx<'a, 'w>) -> impl Iterator<Item = &'w Unit> + 'a {
    c.b.enemies.iter().copied().filter(|e| e.targetable() && e.seeming() == UnitKind::Champion)
}

/// Whether `ab`'s next cast is one this module aims: a knot, or a thread's second throw.
pub fn aims(c: &Ctx, slot: u8, ab: &Ability) -> bool {
    let second = c.me.state.kit.stage_at(slot, c.now) > 0;
    ab.has(|r| matches!(r, Rider::Knot { .. }) || second && matches!(r, Rider::Thread { .. }))
}

fn mine<'a, 'w>(c: &'a Ctx<'a, 'w>) -> impl Iterator<Item = &'w Tie> + 'a {
    let me = c.me.id;
    c.b.world.ties().iter().filter(move |t| t.owner == me)
}

/// Every think: the second throw, a haul that would tell, a knot among several of them.
pub fn play(a: &mut Agent, c: &Ctx) -> Option<CommandKind> {
    if crate::tier::off("hooks") || acting(c) {
        return None;
    }
    let champion = c.me.champion?.def();
    if !champion.abilities.iter().any(|x| x.has(|r| matches!(r, Rider::Thread { .. } | Rider::Knot { .. })))
        && !champion.abilities.iter().any(|x| matches!(x.effect, Effect::Haul(_)))
    {
        return None;
    }
    // (The other end first: a haul spends what it pulls on.)
    second(a, c).or_else(|| haul(c)).or_else(|| knot(a, c))
}

/// Whether a line thrown from here to `to` gets there: no champion but those in its way.
fn clear(c: &Ctx, l: &LineSkillshot, to: Vec2, but: &[UnitId]) -> bool {
    let bodies =
        c.b.enemies.iter().filter(|u| u.targetable() && !but.contains(&u.id)).map(|u| (u.state.pos, u.gameplay_radius));
    !kit::line_blocked(c.me.state.pos, to, l.radius, bodies) && open_until(c, to) > 0.97
}

/// How much of the way to `to` is open ground.
fn open_until(c: &Ctx, to: Vec2) -> f32 {
    let (from, map) = (c.me.state.pos, c.b.world.map());
    let n = (from.distance(to) / 40.0).ceil().max(1.0) as u32;
    (1..=n).map(|i| i as f32 / n as f32).find(|k| !map.walkable(from.lerp(to, *k), 10.0)).unwrap_or(1.0)
}

/// How well a throw at `x` would do now, 0 to 1: how wide it is against how far `x` could walk
/// while it flies. Finer than `kit::hit_chance`, which takes anything close for certain: what
/// tells a good moment is that they're held, or busy with a swing or a cast of their own.
fn catches(c: &Ctx, ab: &Ability, x: &Unit) -> f32 {
    let t = kit::impact_time(ab, c.me.state.pos.distance(x.state.pos));
    let free = (t - kit::locked_for(x, c.now) - kit::DODGE_REACTION * 0.5).max(0.0);
    let wide = kit::width(ab) + x.gameplay_radius;
    wide / (wide + x.state.speed_at(c.now) * free)
}

/// The first throw's target: whoever it's likely to find who has somebody by them to be tied to,
/// and rather `target`. Learners throw at whom they fight.
pub fn first<'w>(a: &Agent, c: &Ctx<'_, 'w>, ab: &Ability, target: &'w Unit) -> &'w Unit {
    let thread = ab.riders.iter().find_map(|r| if let Rider::Thread { reach, .. } = r { Some(*reach) } else { None });
    let (Some(len), true) = (thread, a.p.strategy >= 1 && !crate::tier::off("second_throw")) else { return target };
    let from = c.me.state.pos;
    let near = |x: &Unit| x.state.pos.distance(from) < kit::reach(ab) * 0.9;
    let worth = |x: &Unit| {
        let partner = champions(c)
            .filter(|y| y.id != x.id && near(y))
            .map(|y| y.state.pos.distance(x.state.pos))
            .fold(f32::MAX, f32::min);
        let tied = if partner < len as f32 * 0.55 { 0.8 } else { 0.0 };
        catches(c, ab, x) * (1.0 + tied + if x.id == target.id { 0.35 } else { 0.0 })
    };
    champions(c).filter(|x| near(x)).max_by(|x, y| worth(x).total_cmp(&worth(y))).unwrap_or(target)
}

fn second(a: &mut Agent, c: &Ctx) -> Option<CommandKind> {
    let (me, now) = (c.me, c.now);
    let (slot, ab, l) = (0..4u8).filter(|s| me.can_cast(now, *s)).find_map(|s| {
        let ab = me.ability_now(s, now)?;
        let thrown = me.state.kit.stage_at(s, now) > 0 && ab.has(|r| matches!(r, Rider::Thread { .. }));
        if let Effect::Line(l) = ab.effect { thrown.then_some((s, ab, l)) } else { None }
    })?;
    // (Nothing yet: the first is still in the air.)
    let t = mine(c).find(|t| t.slot == slot && t.kind == TieKind::Thread)?;
    let from = me.state.pos;
    let reach = |u: &Unit| u.state.pos.distance(from) < l.range * 0.92;
    let at = |a: &mut Agent, u: &Unit| aim::aim(&ab, from, u, now, a.p.lead, a.p.aim_error, a.rng());
    match (t.a, t.b) {
        (TieEnd::Unit(held), TieEnd::Loose) => {
            let u = c.b.world.unit(held)?;
            let near = |x: &&Unit| x.id != held && reach(x) && x.state.pos.distance(u.state.pos) < t.len * 0.85;
            // To another champion, or to the wall behind them: at once, for whoever could be tied
            // walks out of it sooner than a better moment comes. Learners take whoever's nearest
            // the first; the others the surest, and whoever's in the way of one will do as well.
            let learned = a.p.strategy >= 1 && !crate::tier::off("second_throw");
            let all: Vec<&Unit> = champions(c).filter(near).collect();
            let ids: Vec<UnitId> = all.iter().map(|x| x.id).chain([held]).collect();
            let gap = |x: &Unit| x.state.pos.distance(u.state.pos);
            let other = if learned {
                // (Near each other, a haul makes them meet.)
                let worth = |x: &Unit| catches(c, &ab, x) * if gap(x) < 450.0 { 1.25 } else { 1.0 };
                let open = all.iter().filter(|x| clear(c, &l, x.state.pos, &ids));
                open.max_by(|x, y| worth(x).total_cmp(&worth(y)))
            } else {
                let open = all.iter().filter(|x| clear(c, &l, x.state.pos, &[held, x.id]));
                open.min_by(|x, y| gap(x).total_cmp(&gap(y)))
            };
            if let Some(x) = other {
                return Some(cast(slot, at(a, x)));
            }
            let way = (u.state.pos - from).normalize_or_zero();
            let wall = [0.0f32, 0.2, -0.2, 0.45, -0.45].into_iter().find_map(|turn| {
                let (s, k) = turn.sin_cos();
                let end = from + Vec2::new(way.x * k - way.y * s, way.x * s + way.y * k) * l.range * 0.97;
                let hit = from.lerp(end, open_until(c, end));
                let close = hit.distance(end) > 1.0 && hit.distance(u.state.pos) < 380.0;
                (close && clear(c, &l, from.lerp(hit, 0.93), &[held])).then_some(end)
            });
            wall.map(|end| cast(slot, end))
        }
        (TieEnd::Loose, TieEnd::At(_)) => {
            // Whoever's weakest, by how surely it finds them.
            let learned = a.p.strategy >= 1 && !crate::tier::off("second_throw");
            let ground = |x: &Unit| (1.5 - share(x)) * if learned { catches(c, &ab, x) } else { 1.0 };
            let x = champions(c)
                .filter(|x| reach(x) && clear(c, &l, x.state.pos, &[x.id]))
                .max_by(|x, y| ground(x).total_cmp(&ground(y)))?;
            Some(cast(slot, at(a, x)))
        }
        _ => None,
    }
}

fn haul(c: &Ctx) -> Option<CommandKind> {
    let (me, now) = (c.me, c.now);
    let (slot, h) = (0..4u8).filter(|s| me.can_cast(now, *s)).find_map(|s| match me.ability_now(s, now)?.effect {
        Effect::Haul(h) => Some((s, h)),
        _ => None,
    })?;
    let fires = now.plus(h.windup);
    let unit = |e: TieEnd| e.unit().and_then(|id| c.b.world.unit(id));
    let person = |u: &Unit| u.seeming() == UnitKind::Champion;
    let spot = |e: TieEnd| match e {
        TieEnd::At(p) => Some(p),
        TieEnd::Loose => Some(me.state.pos),
        TieEnd::Unit(_) => unit(e).map(|u| u.state.pos),
    };
    // Whom the thread would cut: one of them will do, or a good part of their wave.
    let cuts = |t: &Tie| {
        let (Some(a), Some(b), false) = (spot(t.a), spot(t.b), t.a == TieEnd::Loose) else { return false };
        let on = |u: &&Unit| {
            let then = u.state.pos + crate::memory::velocity(u, now) * 0.45;
            !t.has(u.id) && mftr_sim::map::dist_point_segment(then, a, b) < h.radius + u.gameplay_radius * 0.6
        };
        // (Not a friend out of a fight that's going well.)
        let stays = t.kind == TieKind::Friend
            && unit(t.a).zip(unit(t.b)).is_some_and(|(x, y)| x.state.pos.distance(y.state.pos) > 450.0);
        let people = champions(c).filter(|u| on(u)).count();
        people >= 2 || !stays && (people == 1 || c.b.enemy_minions.iter().copied().filter(on).count() >= 3)
    };
    if mine(c).filter(|t| t.until > fires && t.from <= now && t.kind != TieKind::Spoke).any(cuts) {
        return Some(cast(slot, me.state.pos));
    }
    let good =
        mine(c).filter(|t| t.until > fires && t.from <= now).any(|t| match (t.kind, unit(t.a), unit(t.b), t.b) {
            // The two of them meet.
            (TieKind::Thread, Some(x), Some(y), _) => {
                let gap = x.collision_radius + y.collision_radius + 10.0;
                (person(x) || person(y)) && x.state.pos.distance(y.state.pos) - gap < h.distance * 1.8
            }
            // Nailed or in the ring: to the middle of it.
            (TieKind::Thread, Some(x), _, TieEnd::At(p)) => person(x) && x.state.pos.distance(p) < h.distance * 1.1,
            (TieKind::Spoke, Some(x), _, TieEnd::At(p)) => {
                let others = mine(c).filter(|o| o.knot == t.knot && o.kind == TieKind::Spoke).count();
                // While it lasts they share every blow: the pull ends it.
                let going = t.until.secs_since(now) < 1.6;
                person(x) && going && (x.state.pos.distance(p) < h.distance || others > 1)
            }
            // The spindle in the ground: somebody stands between it and her.
            (TieKind::Thread, None, _, TieEnd::At(p)) => champions(c).any(|x| {
                let way = me.state.pos - p;
                let (len, dir) = (way.length(), way.normalize_or_zero());
                let along = (x.state.pos - p).dot(dir);
                // (It's there half a second and a little later.)
                let then = x.state.pos + crate::memory::velocity(x, now) * 0.45;
                let off = then - p - dir * (then - p).dot(dir);
                along > 0.0 && along < len && off.length() < h.radius + x.gameplay_radius * 0.6
            }),
            // A friend who'd rather be here.
            (TieKind::Friend, Some(x), Some(y), _) => {
                let friend = if x.id == me.id { y } else { x };
                let near = |p: Vec2| c.b.enemies.iter().map(|e| e.state.pos.distance(p)).fold(f32::MAX, f32::min);
                let there = near(friend.state.pos);
                share(friend) < 0.4 && there < 500.0 && near(me.state.pos) > there + 200.0
            }
            _ => false,
        });
    good.then(|| cast(slot, me.state.pos))
}

/// The knot: at whoever has the most of them round it.
fn knot(a: &mut Agent, c: &Ctx) -> Option<CommandKind> {
    let (me, now) = (c.me, c.now);
    let (slot, ab, l, radius) = (0..4u8).filter(|s| me.can_cast(now, *s)).find_map(|s| {
        let ab = me.ability_now(s, now)?;
        let radius =
            ab.riders.iter().find_map(|r| if let Rider::Knot { radius, .. } = r { Some(*radius) } else { None })?;
        if let Effect::Line(l) = ab.effect { Some((s, ab, l, radius as f32)) } else { None }
    })?;
    let from = me.state.pos;
    let friends = c.b.allies.iter().filter(|x| x.id != me.id && x.state.alive() && x.state.pos.distance(from) < 1100.0);
    let friends = friends.count();
    let (n, t) = champions(c)
        .filter(|x| x.state.pos.distance(from) < l.range * 0.85)
        .map(|x| (champions(c).filter(|y| y.state.pos.distance(x.state.pos) < radius * 0.75).count(), x))
        .max_by_key(|(n, _)| *n)?;
    // Alone with one: to hold it for the kill.
    let one = n == 1 && share(t) < 0.45 && share(me) > 0.35 && (friends > 0 || share(t) < 0.3);
    if !(one || n >= 2 && friends > 0) || a.rng_f32() > a.p.ability_use {
        return None;
    }
    Some(cast(slot, aim::aim(&ab, from, t, now, a.p.lead, a.p.aim_error, a.rng())))
}

/// A `Bind` for whoever's being hit: not on herself, not when she couldn't bear it, and again
/// only to give her part away. `None`: nobody; what `micro::support` does with other shields
/// doesn't fit.
pub fn bind(c: &Ctx, slot: u8, ab: &Ability, range: f32) -> Option<CommandKind> {
    let (me, now) = (c.me, c.now);
    let hit = |u: &Unit| c.memory.damage_on(u.id, 2.0, now) / u.stats.max_health.max(1.0);
    let friends = || {
        c.b.allies
            .iter()
            .copied()
            .filter(|u| u.id != me.id && u.targetable() && u.kind == UnitKind::Champion)
            .filter(|u| u.state.pos.distance(me.state.pos) < range)
    };
    if me.state.kit.stage_at(slot, now) > 0 {
        // Her own end is hurting her: to the friend who's best off.
        let t = mine(c).find(|t| t.kind == TieKind::Friend && t.slot == slot && t.has(me.id))?;
        let to = friends().filter(|u| !t.has(u.id)).max_by(|x, y| share(x).total_cmp(&share(y)))?;
        return (share(me) < 0.4 && share(to) > 0.55).then(|| cast(slot, to.state.pos));
    }
    if share(me) < 0.35 || !ab.has(|r| matches!(r, Rider::Bind { .. })) {
        return None;
    }
    friends()
        .map(|u| (hit(u) * 3.0 + if share(u) < 0.5 && hit(u) > 0.0 { 0.4 } else { 0.0 }, u))
        .max_by(|x, y| x.0.total_cmp(&y.0))
        .filter(|x| x.0 > 0.16) // one good blow: it carries the next ones too
        .map(|(_, u)| cast(slot, u.state.pos))
}

/// Hanging on an enemy's thread: when it burns white, off it with a dash, or walk away from the
/// other end so that the two don't meet; and with nothing better to do, let it run out of length.
pub fn slip(a: &mut Agent, c: &Ctx) -> Option<Slip> {
    let (me, st, now) = (c.me, &c.me.state, c.now);
    if crate::tier::off("hooks") || a.p.strategy == 0 || acting(c) {
        return None;
    }
    let id = mftr_sim::kit::worn_id(me);
    let on = |t: &&Tie| t.team != me.team && t.kind != TieKind::Friend && (t.has(me.id) || t.has(id));
    let t = c.b.world.ties().iter().filter(on).max_by_key(|t| (t.haul_at.0 != 0, t.id))?;
    let other = match (t.b, t.other(me.id).and_then(|o| c.b.world.unit(o))) {
        (_, Some(u)) => u.state.pos,
        (TieEnd::At(p), _) => p,
        _ => c.b.world.unit(t.owner)?.state.pos,
    };
    let away = (st.pos - other).normalize_or_zero();
    if t.haul_at.0 != 0 {
        // Everyone sees it turn white; not everyone in time, or at all.
        let windup = c.b.world.unit(t.owner).and_then(|u| {
            let h = u
                .champion?
                .def()
                .abilities
                .iter()
                .find_map(|x| if let Effect::Haul(h) = x.effect { Some(h) } else { None });
            h.map(|h| h.windup)
        });
        let seen = SimTime(t.haul_at.0.saturating_sub(windup.unwrap_or(SimDuration::from_millis(500)).0));
        // Decided once for each pull.
        if a.haul_seen.is_none_or(|(at, ..)| at != t.haul_at) {
            let late = (a.p.reaction_ms + (a.rng_f32() * 2.0 - 1.0) * a.p.reaction_spread_ms).max(120.0);
            let will = a.rng_f32() < (a.p.dodge + 0.1).min(0.95);
            a.haul_seen = Some((t.haul_at, seen.plus(SimDuration::from_millis(late as u64)), will));
        }
        let (_, react_at, will) = a.haul_seen?;
        if will && now < react_at {
            a.wake_at(react_at);
        }
        if !will || now < react_at {
            return None;
        }
        return Some(Slip::Now(away));
    }
    // Tied to a friend, nobody close to fight: apart, until it snaps.
    let near = c.b.enemies.iter().any(|e| e.state.pos.distance(st.pos) < me.attack.map_or(150.0, |s| s.range) + 100.0);
    let pair = t.a.unit().is_some() && t.b.unit().is_some();
    let to = st.pos + away * 250.0;
    let far = st.pos.distance(other) > t.len * 0.45;
    let open = c.b.world.map().walkable(to, 40.0) && !micro::turret_unsafe(c, to);
    (pair && far && !near && st.attack.is_none() && open)
        .then(|| Slip::Walk(CommandKind::MoveTo(QPoint::from_vec2(to))))
}

/// What to do about a thread.
pub enum Slip {
    /// It's about to haul: dash, this way if there's a choice, or walk.
    Now(Vec2),
    Walk(CommandKind),
}
