//! What bots do with the ground and with shots that turn (25 §4.1–4.3): walls behind whoever runs
//! and before whoever chases, a tunnel home, throws that end at a wall, stars split beside
//! somebody, a trinket to shoot at, mist to drop out of sight in, and a brace held while it pays.
//!
//! Each reads the ability's own numbers, so creator champions' kits get the same plays.

use crate::agent::{Agent, Ctx};
use crate::aim;
use crate::kit;
use crate::micro::{cast, foes};
use mftr_sim::ability::{Ability, Cc, Effect};
use mftr_sim::terrain::{self, FixtureKind};
use mftr_sim::{CommandKind, QPoint, SimDuration, Unit, UnitKind, Vec2};

fn secs(d: SimDuration) -> f32 {
    d.0 as f32 / mftr_sim::time::SUBTICKS_PER_SECOND as f32
}

/// How much more (or less) a throw at `t` is worth for where it ends: into a wall it stuns,
/// through one it takes `t` away from its team, and in the open it may just save it.
pub fn throw_worth(c: &Ctx, ab: &Ability, t: &Unit, team_dps: f32) -> f32 {
    let Effect::Strike(s) = ab.effect else { return 0.0 };
    let Cc::Push { distance, wall, through } = s.cc else { return 0.0 };
    let me = c.me.state.pos;
    let dir = (t.state.pos - me).normalize_or_zero();
    let map = c.b.world.map();
    if through {
        // Over a wall or not, it's worth most toward our side, where it lands alone.
        let to = terrain::through_landing(map, t.state.pos, dir, distance as f32, 200.0, 35.0);
        let near = |p: Vec2, ours: bool| {
            let team = if ours { &c.b.allies } else { &c.b.enemies };
            team.iter().filter(|u| u.id != t.id && u.state.alive() && u.state.pos.distance(p) < 700.0).count() as f32
        };
        let swing = near(to, true) - near(to, false) + near(t.state.pos, false);
        return 60.0 * swing.clamp(-1.5, 3.0);
    }
    let (_, stopped) = terrain::shove(map, t.state.pos, dir, distance as f32, 35.0);
    if stopped {
        return secs(wall) * team_dps + 80.0;
    }
    // Away from us, on open ground: only good when it's the one coming at us.
    if t.attack.is_some_and(|a| a.range > 300.0) || t.state.health < t.stats.max_health * 0.35 { -90.0 } else { 0.0 }
}

/// The plays that wait on what's already out: the second press of a brace or a split shot, and a
/// brace when it's about to hurt. Every think, whatever else the bot is at.
pub fn reflex(a: &mut Agent, c: &Ctx) -> Option<CommandKind> {
    let me = c.me;
    let st = &me.state;
    let now = c.now;
    let max = me.stats.max_health.max(1.0);
    for slot in 0..4u8 {
        if !me.can_cast(now, slot) {
            continue;
        }
        let (Some(base), Some(ab)) = (me.ability(slot), me.ability_now(slot, now)) else { continue };
        match (base.effect, ab.effect) {
            (Effect::Brace(b), Effect::Release) => {
                let left = st.kit.brace_until.secs_since(now).max(0.0);
                let inside: Vec<&Unit> = champions(c, b.radius - 20.0).collect();
                // Full enough, or the last of them is about to step out of it.
                let leaving = inside.len() == 1 && {
                    let p = aim::predict(inside[0], now, 0.25, 1.0);
                    p.distance(st.pos) > b.radius - 10.0
                };
                let kills = inside.iter().any(|e| {
                    let raw = b.damage.raw(me.stats.attack_damage, me.stats.ability_power) + st.kit.stored;
                    kit::mitigated(b.damage.kind, raw, e) >= e.state.health
                });
                if !inside.is_empty() && (kills || leaving || left < 0.35 || st.kit.stored >= b.cap * 0.85) {
                    return Some(cast(slot, st.pos));
                }
            }
            (_, Effect::Brace(b)) => {
                // Against a hit that's coming: the damage of the last moment says it's on.
                let hit = c.memory.damage_on(me.id, 1.2, now) / max;
                let near = champions(c, b.radius + 250.0).count();
                let close = champions(c, b.radius).count();
                // Up close it's a blow of its own: any trade will do.
                if near > 0 && (hit > 0.07 || (close > 0 && hit > 0.015) || (near >= 2 && close > 0)) {
                    return Some(cast(slot, st.pos));
                }
            }
            (Effect::Line(l), Effect::Release) if l.flight.split.range > 0.0 => {
                // Split when one of the two halves would meet somebody.
                let star = c.b.world.missiles().iter().find(|m| m.owner == me.id && m.slot == slot && m.leg == 0);
                let Some(m) = star else { continue };
                let (at, dir) = (m.position_at(now), m.heading_at(now));
                let across = Vec2::new(-dir.y, dir.x);
                let meets = foes(c).filter(|e| e.seeming() == UnitKind::Champion).any(|e| {
                    let d = (e.state.pos - at).dot(across).abs();
                    let p = aim::predict(e, now, d / m.speed_at(m.travelled_at(now)).max(1.0), a.p.lead);
                    let rel = p - at;
                    rel.dot(across).abs() < l.flight.split.range
                        && rel.dot(across).abs() > l.radius + e.gameplay_radius
                        && rel.dot(dir).abs() < l.radius + e.gameplay_radius * 0.7
                });
                if meets {
                    return Some(cast(slot, at));
                }
            }
            _ => {}
        }
    }
    hide(c)
}

/// Mist, for whoever is being focused beside a wall (or stands by one with somebody coming).
fn hide(c: &Ctx) -> Option<CommandKind> {
    let me = c.me;
    let st = &me.state;
    if c.b.world.veiled(me) || champions(c, 750.0).next().is_none() {
        return None;
    }
    let hit = c.memory.damage_on(me.id, 1.5, c.now) / me.stats.max_health.max(1.0);
    if hit < 0.12 {
        return None;
    }
    for slot in 0..4u8 {
        if let Some(Effect::Mist(m)) = me.ability_now(slot, c.now).map(|a| a.effect)
            && me.can_cast(c.now, slot)
            && let Some(wall) = terrain::nearest_wall(c.b.world.map(), st.pos, m.reach.min(260.0))
        {
            return Some(cast(slot, st.pos.lerp(wall, 0.5)));
        }
    }
    None
}

/// In a fight with `t`: the terrain worth making first.
pub fn fight(a: &mut Agent, c: &Ctx, t: &Unit) -> Option<CommandKind> {
    if t.seeming() != UnitKind::Champion {
        return None;
    }
    let me = c.me;
    let now = c.now;
    let from = me.state.pos;
    let d = from.distance(t.state.pos);
    let map = c.b.world.map();
    let fleeing = {
        let to = aim::predict(t, now, 0.5, 1.0) - t.state.pos;
        to.length() > 80.0 && to.dot(t.state.pos - from) > 0.0
    };
    for slot in 0..4u8 {
        if !me.can_cast(now, slot) {
            continue;
        }
        let Some(ab) = me.ability_now(slot, now) else { continue };
        match ab.effect {
            Effect::Raise(r) if r.along => {
                if d > r.length * 0.75 || a.rng_f32() > a.p.ability_use {
                    continue;
                }
                // Along whoever it catches most of, as each is likely to be there.
                let to = aim::aim(&ab, from, t, now, a.p.lead, a.p.aim_error, a.rng());
                let dir = (to - from).normalize_or_zero();
                let speed = r.length / (secs(r.delay) + secs(r.stagger) * r.sections as f32).max(0.1);
                let caught = champions(c, r.length)
                    .filter(|e| {
                        let far = e.state.pos.distance(from);
                        let p = aim::predict(e, now, secs(r.windup) + far / speed, a.p.lead.max(0.5));
                        let rel = p - from;
                        rel.dot(dir) > 0.0 && (rel - dir * rel.dot(dir)).length() < r.radius + e.gameplay_radius
                    })
                    .count();
                let (kind, raw) = kit::raw_damage(&ab, me, kit::rank(me, slot, true));
                let kills = kit::mitigated(kind, raw, t) + kit::attack_damage(me, t) >= t.state.health;
                let help =
                    c.b.allies
                        .iter()
                        .any(|x| x.id != me.id && x.state.alive() && x.state.pos.distance(t.state.pos) < 1000.0);
                if caught >= 2 || (caught == 1 && (kills || help && t.state.health < t.stats.max_health * 0.7)) {
                    return Some(cast(slot, to));
                }
            }
            Effect::Raise(r) => {
                // Behind whoever is running, where it can't be there first.
                let dir = (t.state.pos - from).normalize_or_zero();
                let late = secs(r.windup) + secs(r.delay);
                let at = aim::predict(t, now, late, 1.0) + dir * (r.radius + 130.0);
                let wins = c.dive || t.state.health < t.stats.max_health * 0.6;
                if fleeing && wins && at.distance(from) <= r.range && map.walkable(at, 20.0) {
                    return Some(cast(slot, at));
                }
            }
            Effect::Mirror(m) if trinket(c).is_none() => {
                // Up where our shot meets it and it sees the target, a little to one side.
                let bolt = (0..4u8).any(|s| {
                    s != slot
                        && me.can_cast(now, s)
                        && matches!(me.ability_now(s, now).map(|x| x.effect), Some(Effect::Line(_)))
                });
                if bolt && d < m.range + m.reach * 0.7 {
                    let dir = (t.state.pos - from).normalize_or_zero();
                    let side = if a.rng_f32() < 0.5 { 1.0 } else { -1.0 };
                    let at = from + dir * (d * 0.6).min(m.range * 0.9) + Vec2::new(-dir.y, dir.x) * side * 160.0;
                    if map.line_of_sight(from, at) && map.line_of_sight(at, t.state.pos) {
                        return Some(cast(slot, at));
                    }
                }
            }
            // Shots at the trinket rather than past everybody in the way.
            Effect::Line(l) if !l.flight.pierce && slot != 3 => {
                if let Some((at, reach)) = trinket(c)
                    && at.distance(from) < l.range * 0.9
                    && at.distance(t.state.pos) < reach * 0.9
                    && map.line_of_sight(from, at)
                {
                    return Some(cast(slot, at));
                }
            }
            _ => {}
        }
    }
    None
}

/// Our own trinket, while it hangs there: where, and how far it sends shots.
fn trinket(c: &Ctx) -> Option<(Vec2, f32)> {
    c.b.world.fixtures().iter().find_map(|f| match f.kind {
        FixtureKind::Mirror { reach, uses, .. } if f.owner == c.me.id && f.active(c.now) && uses > 0 => {
            Some((f.a, reach))
        }
        _ => None,
    })
}

/// Away from `chaser` toward `safe`: into our own open tunnel, else digging one, else a wall
/// between us.
pub fn escape(c: &Ctx, safe: Vec2, chaser: &Unit) -> Option<CommandKind> {
    let me = c.me;
    let now = c.now;
    let from = me.state.pos;
    // One of ours is open (or about to be) and goes the right way: in.
    let way = c.b.world.fixtures().iter().find(|f| {
        f.team == me.team
            && matches!(f.kind, FixtureKind::Tunnel { .. })
            && now < f.until
            && f.a.distance(from) < 450.0
            && f.b.distance(safe) + 250.0 < from.distance(safe)
    });
    if let Some(f) = way {
        return Some(CommandKind::MoveTo(QPoint::from_vec2(f.a)));
    }
    let gap = chaser.state.pos.distance(from);
    for slot in 0..4u8 {
        if !me.can_cast(now, slot) {
            continue;
        }
        match me.ability_now(slot, now).map(|a| a.effect) {
            Some(Effect::Passage(p)) if gap > 180.0 => {
                let dir = (safe - from).normalize_or_zero();
                return Some(cast(slot, from + dir * p.range));
            }
            Some(Effect::Raise(r)) if !r.along && gap > 220.0 => {
                let dir = (chaser.state.pos - from).normalize_or_zero();
                return Some(cast(slot, from + dir * (gap * 0.45).min(r.range)));
            }
            _ => {}
        }
    }
    None
}

/// Enemy champions in sight within `r` of us.
fn champions<'a, 'w>(c: &'a Ctx<'a, 'w>, r: f32) -> impl Iterator<Item = &'w Unit> + 'a {
    let at = c.me.state.pos;
    foes(c).filter(move |e| e.seeming() == UnitKind::Champion && e.state.pos.distance(at) <= r + e.gameplay_radius)
}
