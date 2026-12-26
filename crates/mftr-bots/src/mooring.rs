//! Plays of a kit with an anchor, and against one (docs/design/new-champion-kedge.md): where to
//! throw it, when to go after it, whom to pin on held ground, which way the water should run. And
//! what everybody must know of that ground: no dash starts on it, and a tide is left sideways.
//!
//! Read from the ability data, so any champion made of the same parts is played the same way.

use crate::agent::{Agent, Ctx};
use crate::aim;
use crate::fight;
use crate::kit;
use crate::micro::{self, cast};
use mftr_sim::ability::{Ability, Effect};
use mftr_sim::anchor::{self, Hold, Moor, TAKE_UP};
use mftr_sim::terrain::FixtureKind;
use mftr_sim::{CommandKind, QPoint, SimDuration, Unit, UnitKind, Vec2};

fn secs(d: SimDuration) -> f32 {
    d.0 as f32 / mftr_sim::time::SUBTICKS_PER_SECOND as f32
}

fn share(u: &Unit) -> f32 {
    u.state.health / u.stats.max_health.max(1.0)
}

/// The slot whose cast now is `f`, if it's ready, and where it starts from.
fn ready<T>(c: &Ctx, f: impl Fn(&Ability) -> Option<T>) -> Option<(u8, Vec2, T)> {
    (0..4u8)
        .filter(|s| c.can(*s))
        .find_map(|s| f(&c.me.ability_now(s, c.now)?).map(|x| (s, kit::origin(c.me, s, c.now), x)))
}

/// Enemy champions in sight that can be hit.
fn champions<'a, 'w>(c: &'a Ctx<'a, 'w>) -> impl Iterator<Item = &'w Unit> + 'a {
    micro::foes(c).filter(|e| e.seeming() == UnitKind::Champion)
}

/// How a fight around `p` reads.
fn odds(c: &Ctx, p: Vec2) -> f32 {
    let (us, them) = c.b.engagement(p, 900.0, Some(c.memory));
    fight::outcome(&us, &them)
}

/// Whether whoever stands at `p` can only walk off it.
pub fn pinned(c: &Ctx, p: Vec2) -> bool {
    anchor::held(c.b.world.fixtures(), p, c.now).is_some()
}

/// `t` has thrown its anchor and stands there bare-handed: softer, and without its best blow.
pub fn disarmed(t: &Unit) -> bool {
    t.anchored() && t.state.kit.planted().is_some()
}

/// Going for `t`.
pub fn fight(a: &mut Agent, c: &Ctx, t: &Unit) -> Option<CommandKind> {
    if !c.me.anchored() || crate::tier::off("anchor") || a.rng_f32() > a.p.ability_use {
        return None;
    }
    tide(a, c)
        .or_else(|| swing(a, c))
        .or_else(|| hold(a, c))
        .or_else(|| throw(a, c, t))
        .or_else(|| haul(c, t))
        .or_else(|| walk_to_it(c, t))
}

/// Swing the planted anchor when somebody is within its ring.
fn swing(a: &Agent, c: &Ctx) -> Option<CommandKind> {
    let (at, _) = c.me.state.kit.planted()?;
    let (slot, _, s) = ready(c, |ab| if let Effect::Strike(s) = ab.effect { Some(s) } else { None })?;
    let caught = champions(c).any(|e| {
        let p = aim::predict(e, c.now, secs(s.windup), a.p.lead);
        s.shape.touches(at, Vec2::new(1.0, 0.0), p, e.gameplay_radius * 0.5)
    });
    caught.then(|| cast(slot, at))
}

/// Throw it where it catches the most, or before somebody she can't reach on foot. In somebody's
/// face she keeps it: it's her best blow, unless it lands where she'll have it back at once.
fn throw(a: &mut Agent, c: &Ctx, t: &Unit) -> Option<CommandKind> {
    let (me, now) = (c.me, c.now);
    let (slot, _, (ab, m)) = ready(c, |ab| if let Effect::Moor(m) = ab.effect { Some((*ab, m)) } else { None })?;
    let from = me.state.pos;
    let late = secs(m.windup) + secs(m.delay);
    let reach = me.attack.map_or(150.0, |s| s.range) + t.gameplay_radius;
    let pts: Vec<(Vec2, f32, f32)> = champions(c)
        .filter(|e| e.state.pos.distance(from) < m.range + m.radius + 200.0)
        .map(|e| {
            let p = aim::predict(e, now, late, a.p.lead.max(0.4));
            (p, e.gameplay_radius, chance(&m, e, c))
        })
        .collect();
    let (at, sure) = aim::best_area(from, m.range, m.radius, &pts)?;
    let d = t.state.pos.distance(from);
    let far = d > reach + 90.0;
    // On her way it's back in her hands with a shield, and costs her nothing.
    let along = at.distance(from) < 170.0;
    let leaving = crate::memory::velocity(t, now).dot((t.state.pos - from).normalize_or_zero()) > 60.0;
    let bar = if along || (far && leaving) {
        0.35
    } else if far {
        0.45
    } else {
        1.2
    };
    if sure < bar || (!c.dive && !far && !along && share(me) < 0.4) {
        return None;
    }
    // Where she'd never go to fetch it: not from there.
    if micro::turret_unsafe(c, at) && odds(c, at) < 0.3 {
        return None;
    }
    let e = aim::aim(&ab, from, t, now, a.p.lead, a.p.aim_error, a.rng());
    Some(cast(slot, at.lerp(e, if at.distance(e) < m.radius { 0.3 } else { 0.0 })))
}

/// How likely `e` is still there when it lands.
fn chance(m: &Moor, e: &Unit, c: &Ctx) -> f32 {
    let free = (secs(m.windup) + secs(m.delay) - kit::locked_for(e, c.now) - kit::DODGE_REACTION).max(0.0);
    let far = e.state.speed_at(c.now) * free;
    let need = m.radius + e.gameplay_radius;
    if far < need { 0.95 } else { (need / far).clamp(0.08, 0.85) }
}

/// Hand over hand to it, when it stands by whoever she's after and she'd get there with health to
/// spare: not under their turret, nor into more of them than she has friends for.
fn haul(c: &Ctx, t: &Unit) -> Option<CommandKind> {
    let (slot, at) = way(c)?;
    let (me, from) = (c.me, c.me.state.pos);
    let reach = me.attack.map_or(150.0, |s| s.range) + t.gameplay_radius;
    let gap = from.distance(t.state.pos);
    let near = at.distance(t.state.pos) < reach + 130.0;
    let kills = micro::team_burst(c, t, 900.0) >= t.state.health;
    if !near || gap < reach + 80.0 || !(kills || share(me) > 0.35) {
        return None;
    }
    let bar = -0.05 - 0.2 * c.persona.nerve - if kills { 0.3 } else { 0.0 };
    (!micro::turret_unsafe(c, at) && odds(c, at) > bar).then(|| cast(slot, at))
}

/// The haul, if she can go now: its slot, and where to.
fn way(c: &Ctx) -> Option<(u8, Vec2)> {
    let me = c.me;
    let (at, lands) = me.state.kit.planted()?;
    let (slot, _, h) = ready(c, |ab| if let Effect::HaulIn(h) = ab.effect { Some(h) } else { None })?;
    let go = lands <= c.now && me.state.pos.distance(at) <= h.range && me.state.rooted_until <= c.now;
    go.then_some((slot, at))
}

/// Bare-handed with it lying a few steps off, no farther from `t` than she is: take it up.
fn walk_to_it(c: &Ctx, t: &Unit) -> Option<CommandKind> {
    let (at, _) = c.me.state.kit.planted()?;
    let from = c.me.state.pos;
    let d = from.distance(at);
    let on_the_way = d + at.distance(t.state.pos) < from.distance(t.state.pos) + 160.0;
    (d > TAKE_UP * 0.8 && d < 450.0 && on_the_way && !micro::turret_unsafe(c, at))
        .then(|| CommandKind::MoveTo(QPoint::from_vec2(at)))
}

/// Pin somebody who'd get away, or come in, by anything but walking: when a dash of theirs may be
/// ready, and it matters where they are.
fn hold(a: &Agent, c: &Ctx) -> Option<CommandKind> {
    let (slot, at, h) = ready(c, |ab| if let Effect::Hold(h) = ab.effect { Some(h) } else { None })?;
    let caught: Vec<&Unit> = champions(c).filter(|e| stays(&h, at, e, c)).collect();
    let flies = |e: &&&Unit| !micro::escapes_down(a, c, e) && moves(e, c);
    let n = caught.iter().filter(flies).count();
    let worth = caught.iter().filter(flies).any(|e| share(e) < 0.65 || c.memory.damage_on(e.id, 2.0, c.now) > 0.0);
    // (She stands off it when she'd haul: the ground refuses her too.)
    let hauls = c.me.state.kit.planted().is_some() && c.me.state.pos.distance(at) < h.radius && way(c).is_some();
    let friends = c.b.allies.iter().filter(|u| u.state.alive() && u.state.pos.distance(at) < 900.0).count();
    let mine = c.me.state.pos.distance(at) < 500.0;
    (!hauls && (mine || friends >= 2) && (n >= 2 || (n == 1 && worth))).then(|| cast(slot, at))
}

/// `e` is still on that ground when it begins to hold.
fn stays(h: &Hold, at: Vec2, e: &Unit, c: &Ctx) -> bool {
    aim::predict(e, c.now, secs(h.delay), 1.0).distance(at) < h.radius - 30.0
}

/// Whether anything in `u`'s kit moves it at a bound (the spells everybody may have aside).
fn moves(u: &Unit, c: &Ctx) -> bool {
    (0..4u8).filter_map(|s| crate::hooks::apparent(u, s, c.now)).any(|x| {
        let k = kit::use_of(&x);
        k.moves || matches!(x.effect, Effect::Trade(_) | Effect::Ride(_))
    })
}

/// The tide of ours that's running in, if there's one to turn.
fn running(c: &Ctx) -> Option<(u8, Vec2)> {
    let (slot, ..) = ready(c, |ab| matches!(ab.effect, Effect::Turn(_)).then_some(()))?;
    let is = |f: &&mftr_sim::terrain::Fixture| {
        f.owner == c.me.id && matches!(f.kind, FixtureKind::Tide { out: false, .. }) && c.now < f.until
    };
    c.b.world.fixtures().iter().find(is).map(|f| (slot, f.a))
}

/// The water in, at two or more of them with help at hand and the fight ours; out again when it
/// has turned against us.
fn tide(a: &Agent, c: &Ctx) -> Option<CommandKind> {
    if let Some((slot, at)) = running(c) {
        return (odds(c, at) < -0.2).then(|| cast(slot, at));
    }
    let (slot, at, t) = ready(c, |ab| if let Effect::Tide(t) = ab.effect { Some(t) } else { None })?;
    let inside: Vec<&Unit> = champions(c).filter(|e| e.state.pos.distance(at) < t.radius * 0.85).collect();
    let friends =
        c.b.allies.iter().filter(|u| u.id != c.me.id && u.state.alive() && u.state.pos.distance(at) < t.radius * 1.3);
    let (n, help) = (inside.len(), friends.count());
    // Leaving, and hurt: the one it's made for.
    let runs = |e: &&Unit| {
        let v = crate::memory::velocity(e, c.now);
        share(e) < 0.6 && v.dot((e.state.pos - at).normalize_or_zero()) > 80.0
    };
    let running = inside.iter().filter(|e| runs(e)).count();
    let good = odds(c, at) > if a.p.strategy == 0 { -0.3 } else { 0.0 };
    (good && ((n >= 2 && help >= 1) || running >= 2)).then(|| cast(slot, at))
}

/// Getting out: turn the water to carry us off, haul to an anchor that lies the right way.
pub fn slip(c: &Ctx, fleeing: bool) -> Option<CommandKind> {
    if !c.me.anchored() || crate::tier::off("anchor") {
        return None;
    }
    let from = c.me.state.pos;
    let near = |p: Vec2| c.b.enemies.iter().map(|e| e.state.pos.distance(p)).fold(f32::MAX, f32::min);
    if near(from) > 900.0 || !fleeing {
        return None;
    }
    if let Some((slot, at)) = running(c) {
        return Some(cast(slot, at));
    }
    let home = c.k.homes[c.b.team as usize];
    let (slot, at) = way(c)?;
    let better = at.distance(home) + 200.0 < from.distance(home) && near(at) > near(from) + 200.0;
    (better && !micro::turret_unsafe(c, at)).then(|| cast(slot, at))
}

/// Nobody to fight, and the anchor lies about: fetch it, on foot when it's near.
pub fn fetch(c: &Ctx) -> Option<CommandKind> {
    let (at, lands) = c.me.state.kit.planted().filter(|_| c.me.anchored())?;
    let from = c.me.state.pos;
    let calm = |p: Vec2, r: f32| !c.b.enemies.iter().any(|e| e.state.pos.distance(p) < r);
    let d = from.distance(at);
    if lands > c.now || crate::tier::off("anchor") || !calm(from, 500.0) || !calm(at, 700.0) {
        return None;
    }
    if micro::turret_unsafe(c, at) || d > 1600.0 {
        return None;
    }
    if d > 350.0
        && let Some((slot, at)) = way(c)
    {
        return Some(cast(slot, at));
    }
    Some(CommandKind::MoveTo(QPoint::from_vec2(at)))
}

/// The way to run toward `to` with a tide of theirs against us and somebody at our heels: across
/// it, where it doesn't slow. (With nobody close, straight out is sooner over.)
pub fn across(c: &Ctx, to: Vec2) -> Vec2 {
    let me = c.me;
    let from = me.state.pos;
    let dir = (to - from).normalize_or_zero();
    let fixtures = c.b.world.fixtures();
    if dir == Vec2::ZERO || anchor::current(fixtures, me.team, from, dir, c.now) >= 1.0 {
        return to;
    }
    let chased = c.b.enemies.iter().any(|e| {
        let gap = e.state.pos - from;
        gap.length() < e.attack.map_or(150.0, |s| s.range).min(350.0) + 200.0 && gap.dot(dir) < 0.0
    });
    if !chased || crate::tier::off("across") {
        return to;
    }
    // Turned just far enough to be free of it, to the side that's open.
    let turn = |s: f32| {
        let (sin, cos) = (s * 0.906, 0.423); // 65 degrees
        from + Vec2::new(dir.x * cos - dir.y * sin, dir.x * sin + dir.y * cos) * 400.0
    };
    let free = |p: &Vec2| {
        c.b.world.map().walkable(*p, 40.0)
            && anchor::current(fixtures, me.team, from, (*p - from).normalize_or_zero(), c.now) >= 1.0
    };
    [turn(1.0), turn(-1.0)]
        .into_iter()
        .filter(free)
        .min_by(|a, b| a.distance(to).total_cmp(&b.distance(to)))
        .unwrap_or(to)
}
