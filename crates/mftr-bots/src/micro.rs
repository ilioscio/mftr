//! Combat micro (17 §7.2–§7.3): picking a target, choosing and aiming an ability (combos come
//! from the hit model), attacking and kiting, healing and shielding allies, escaping.

use crate::agent::{Agent, Ctx};
use crate::aim;
use crate::fight;
use crate::kit::{self, Archetype, use_of};
use mftr_sim::ability::Effect;
use mftr_sim::{CommandKind, QPoint, Unit, UnitId, UnitKind, Vec2};

pub fn cast(slot: u8, at: Vec2) -> CommandKind {
    CommandKind::Cast { slot, target: QPoint::from_vec2(at) }
}

/// The enemies a bot may fight: champions in sight, and in Horde the horde itself.
pub fn foes<'a, 'w>(c: &'a Ctx<'a, 'w>) -> impl Iterator<Item = &'w Unit> + 'a {
    let horde = c.b.world.rules().horde;
    c.b.enemies
        .iter()
        .copied()
        .chain(c.b.enemy_minions.iter().copied().filter(move |_| horde))
        .filter(|u| u.targetable())
}

/// Damage a second our champions near `at` deal (for valuing crowd control).
pub fn team_dps(c: &Ctx, at: Vec2) -> f32 {
    c.b.allies
        .iter()
        .filter(|a| a.state.alive() && a.state.pos.distance(at) < 1200.0)
        .map(|a| a.stats.attack_damage * a.attack.map_or(0.7, |s| s.attack_speed) + a.stats.ability_power * 0.4)
        .sum()
}

/// A turret of theirs covers `p` and standing there isn't worth its shots. It's fine while two
/// or more of our minions are in its range to take them (and it isn't already shooting us).
/// Going in for a champion is a dive, weighed by `dive_unsafe`.
pub fn turret_unsafe(c: &Ctx, p: Vec2) -> bool {
    if c.dive {
        return false; // decided already, its shots counted in (17 §16)
    }
    let me = c.me;
    c.b.enemy_turrets_covering(p, 120.0).any(|t| {
        let range = t.attack.map_or(775.0, |a| a.range);
        if t.state.order == mftr_sim::Order::Attack(me.id) {
            return true;
        }
        let tanks = c.b.ally_minions.iter().filter(|m| m.state.pos.distance(t.state.pos) <= range).count();
        tanks < 2
    })
}

/// What a turret deals `me` in `secs` of shooting at it, its first shot at once: each shot in a
/// row on a champion is half again the first's (01 §3), which is what makes a slow dive deadly.
pub fn turret_shots(t: &Unit, me: &Unit, secs: f32) -> f32 {
    let shots = 1 + (secs.max(0.0) * t.attack.map_or(0.83, |a| a.attack_speed)) as u32;
    let warm: f32 = (0..shots)
        .map(|i| 1.0 + mftr_sim::lane::TURRET_HEAT_STEP * i.min(mftr_sim::lane::TURRET_HEAT_MAX as u32) as f32)
        .sum();
    t.stats.attack_damage * warm * mftr_sim::combat::resist_multiplier(me.stats.armor)
}

/// Hitting champion `e` from where we'd stand puts us in reach of its turret, and it isn't worth
/// it. Our minions are no cover here: a turret turns on whoever hits its champion. A dive pays
/// only when the kill comes before the shots do, the walk out counted (17 §16).
pub fn dive_unsafe(c: &Ctx, e: &Unit) -> bool {
    if c.dive {
        return false;
    }
    let me = c.me;
    let (at, d) = (e.state.pos, e.state.pos.distance(me.state.pos));
    let reach = me.attack.map_or(150.0, |s| s.range) + e.gameplay_radius;
    let stand = if d <= reach { me.state.pos } else { at + (me.state.pos - at).normalize_or_zero() * reach * 0.95 };
    let Some(t) = c.b.enemy_turrets_covering(stand, 60.0).next() else { return false };
    let dives = c.strategy >= 2 || (c.strategy >= 1 && c.persona.nerve > 0.6);
    if !dives {
        return true;
    }
    let ours: Vec<&Unit> =
        c.b.allies.iter().copied().filter(|a| a.state.alive() && a.state.pos.distance(at) < 900.0).collect();
    let burst: f32 = ours.iter().map(|a| burst_on(a, e, c)).sum::<f32>() * 0.85;
    let dps: f32 = ours
        .iter()
        .map(|a| fight::power(a, c.now, true, |_| false).dps.against(e.stats.armor, e.stats.magic_resist))
        .sum::<f32>()
        * 0.7;
    let speed = me.state.speed_at(c.now).max(200.0);
    let kill = 1.0 + (d - reach).max(0.0) / speed + (e.state.health - burst).max(0.0) / dps.max(1.0);
    let out = (t.attack.map_or(775.0, |a| a.range) - stand.distance(t.state.pos)).max(0.0) / speed;
    // Whoever else is in there may be the one it shoots; count on it half the time.
    let mine = turret_shots(t, me, kill + out) / (1.0 + 0.5 * (ours.len() as f32 - 1.0).clamp(0.0, 2.0));
    let (us, them) = c.b.engagement(at, 1100.0, Some(c.memory));
    mine > me.state.health * (0.75 + 0.15 * c.persona.nerve) || fight::outcome(&us, &them) < 0.2 - 0.2 * c.persona.nerve
}

/// A structure we can take now without minions to tank it: no enemy champion there to defend
/// it (seen or likely), and our champions near it kill it before its shots would kill the
/// sturdiest of them (17 §6's numbers windows; Veteran and up).
pub fn siege_window(c: &Ctx, t: &Unit) -> bool {
    if c.strategy < 1 || !t.targetable() {
        return false;
    }
    let at = t.state.pos;
    if c.b.enemies.iter().any(|e| e.state.pos.distance(at) < 1400.0) || c.memory.danger(at, 1400.0, c.now) > 0.4 {
        return false;
    }
    let ours: Vec<&Unit> =
        c.b.allies.iter().copied().filter(|a| a.state.alive() && a.state.pos.distance(at) < 1300.0).collect();
    if ours.is_empty() {
        return false;
    }
    let dps: f32 = ours.iter().map(|a| a.stats.attack_damage * a.attack.map_or(0.7, |s| s.attack_speed)).sum::<f32>()
        * t.champion_damage_taken
        * mftr_sim::combat::resist_multiplier(t.stats.armor);
    let to_kill = t.state.health / dps.max(1.0);
    if t.kind != UnitKind::Turret {
        return true;
    }
    // Its shots ramp on one champion; the sturdiest takes them.
    let sturdiest = ours.iter().map(|a| a.state.health * (1.0 + a.stats.armor / 100.0)).fold(0.0, f32::max);
    let shot = t.stats.attack_damage * 2.0;
    let survives = sturdiest / (shot * t.attack.map_or(0.83, |s| s.attack_speed)).max(1.0);
    to_kill < survives * (0.7 + 0.25 * (ours.len() as f32 - 1.0)).min(1.5)
}

/// Our team's burst on `t` now: every ally within `reach` of it.
pub fn team_burst(c: &Ctx, t: &Unit, reach: f32) -> f32 {
    c.b.allies
        .iter()
        .filter(|a| a.state.alive() && a.state.pos.distance(t.state.pos) <= reach)
        .map(|a| burst_on(a, t, c))
        .sum()
}

/// `me`'s burst on `t` now: ready abilities (with their typical hit) and two attacks.
pub fn burst_on(me: &Unit, t: &Unit, c: &Ctx) -> f32 {
    let mut dmg = 2.0 * kit::attack_damage(me, t);
    for slot in 0..4u8 {
        if !me.can_cast(c.now, slot) {
            continue;
        }
        let Some(a) = me.ability_now(slot, c.now) else { continue };
        if !use_of(&a).damage {
            continue;
        }
        let (kind, raw) = kit::raw_damage(&a, me, kit::rank(me, slot, true));
        dmg += kit::mitigated(kind, raw, t) * 0.8;
    }
    dmg
}

/// How much more a diver wants a back-line carry, and how much farther it reaches for one.
const DIVE_WEIGHT: f32 = 1.6;
const DIVE_REACH: f32 = 400.0;

/// Pick the target to fight: how quickly we kill it, how much it hurts us, who allies (a human
/// above all) already hit, and the cost of reaching it.
pub fn pick_target<'w>(a: &Agent, c: &Ctx<'_, 'w>, chase: bool) -> Option<&'w Unit> {
    let me = c.me;
    let horde = c.b.world.rules().horde;
    let my_range = me.attack.map_or(150.0, |s| s.range);
    let back = me.champion.is_some_and(|ch| Archetype::of(ch).back());
    // Divers go for the carries behind the front line (17 §15): assassins, bruisers and
    // skirmishers, and any daredevil.
    let diver = me.champion.is_some_and(|ch| {
        matches!(Archetype::of(ch), Archetype::Assassin | Archetype::Bruiser | Archetype::Skirmisher)
    }) || c.persona.nerve > 0.6;
    let mut best: Option<(f32, &Unit)> = None;
    for t in foes(c) {
        let d = me.state.pos.distance(t.state.pos);
        let reach = my_range + t.gameplay_radius;
        let carry = t.seeming() == UnitKind::Champion && t.champion.is_some_and(|ch| Archetype::of(ch).back());
        let dive = diver && carry && !crate::tier::off("dive");
        let limit =
            if chase { 1300.0 + 300.0 * c.persona.nerve + if dive { DIVE_REACH } else { 0.0 } } else { reach + 280.0 };
        if d > limit {
            continue;
        }
        if t.seeming() == UnitKind::Champion && dive_unsafe(c, t) {
            continue;
        }
        let share = t.state.health / t.stats.max_health.max(1.0);
        let threat = c.b.enemy_power(t.id).map_or(60.0, |p| p.dps.total());
        // A selfish persona goes for the hurt and the kills (17 §13).
        let greed = c.persona.greed;
        let mut score = (1.0 + threat / 150.0) * (1.0 + (2.0 + greed.max(0.0)) * (1.0 - share));
        if burst_on(me, t, c) >= t.state.health {
            score *= 2.5 + greed; // a kill now
        }
        let focus = c.memory.damage_on(t.id, 2.0, c.now);
        score *= 1.0 + (focus / t.stats.max_health.max(1.0)).min(1.0);
        if crate::mooring::disarmed(t) {
            score *= 1.35; // now, before it has that back
        }
        // Follow a human's lead.
        let human_on_it = c.b.allies.iter().any(|ally| {
            ally.id != me.id && !c.is_bot(ally) && matches!(ally.state.order, mftr_sim::Order::Attack(id) if id == t.id)
        });
        if human_on_it {
            score *= 1.6;
        }
        // Peel (17 §7.2): supports and front-liners go for whoever is hurting our team, and so
        // does a selfless persona of any class (17 §13).
        let peels = me.champion.is_some_and(|ch| Archetype::of(ch).support() || Archetype::of(ch).front());
        if peels || greed < -0.4 {
            let on_us: f32 = c
                .memory
                .damage
                .iter()
                .filter(|(src, dst, _, at)| {
                    *src == t.id && c.now.secs_since(*at) < 2.0 && c.b.allies.iter().any(|a| a.id == *dst)
                })
                .map(|d| d.2)
                .sum();
            score *= 1.0 + (on_us / 250.0).min(1.5);
        }
        if dive {
            score *= DIVE_WEIGHT;
        }
        score /= 1.0 + (d - reach).max(0.0) / if dive { 1500.0 } else { 500.0 };
        // Back-liners don't walk past the front line for a target behind it.
        if back && t.seeming() == UnitKind::Champion {
            let shielded = c.b.enemies.iter().any(|f| {
                f.id != t.id
                    && f.state.pos.distance(me.state.pos) + 150.0 < d
                    && f.state.pos.distance(t.state.pos) < 600.0
            });
            if shielded && d > reach {
                score *= 0.5;
            }
        }
        if horde && t.seeming() != UnitKind::Champion {
            // The horde: siege minions outrange turrets, casters next; bosses take a while.
            let r = t.attack.map_or(0.0, |s| s.range);
            score *= match t.kind {
                UnitKind::Monster => 0.9,
                _ if (200.0..500.0).contains(&r) => 1.5,
                _ if r >= 500.0 => 1.2,
                _ => 1.0,
            };
            score *= 0.6;
        }
        if a.focus().is_some_and(|f| f == mftr_sim::kit::worn_id(t)) {
            score *= 1.35;
        }
        if best.is_none_or(|(s, _)| score > s) {
            best = Some((score, t));
        }
    }
    best.map(|(_, t)| t)
}

/// The best ability to cast at `target` (or into a group), if any is worth it now.
pub fn cast_best(a: &mut Agent, c: &Ctx, target: &Unit, aggressive: bool) -> Option<CommandKind> {
    best_cast(a, c, target, aggressive).map(|(_, cmd)| cmd)
}

/// Whether every escape `t` has (its dashes and blinks, the spell too) is down, as far as the
/// team can tell: casts it saw and the cooldowns they imply. Only the top tier tracks spells, so
/// for the others a Blink spell always counts as ready.
pub fn escapes_down(a: &Agent, c: &Ctx, t: &Unit) -> bool {
    let mut any = false;
    for slot in 0..mftr_sim::ability::SLOTS as u8 {
        let Some(ab) = t.ability(slot) else { continue };
        if !matches!(ab.effect, mftr_sim::ability::Effect::Dash(_) | mftr_sim::ability::Effect::Blink(_)) {
            continue;
        }
        any = true;
        if c.b.world.holds(t, &ab.effect, c.now) {
            continue;
        }
        if c.memory.ready(t, slot, c.now, a.p.tracking) {
            return false;
        }
    }
    any
}

/// A teammate who needs the health relic at `at` more than we do (at `share` of our health):
/// clearly more hurt, alive, and about as close to it, or close enough to come for it.
pub fn needs_more(c: &Ctx, at: Vec2, share: f32) -> bool {
    let mine = c.me.state.pos.distance(at);
    c.b.allies.iter().any(|a| {
        a.id != c.me.id
            && a.state.alive()
            && a.state.health / a.stats.max_health.max(1.0) + 0.2 < share
            && a.state.pos.distance(at) < (mine + 500.0).max(1500.0)
    })
}

/// A human teammate is finishing `t`: it's attacking it, in reach, and `t` is low.
/// Bot allies leave the kill to them (17 §8: playing with humans).
pub fn humans_kill(c: &Ctx, t: &Unit) -> bool {
    if t.seeming() != UnitKind::Champion || t.state.health > t.stats.max_health * 0.25 {
        return false;
    }
    c.b.allies.iter().any(|ally| {
        ally.id != c.me.id
            && !c.is_bot(ally)
            && ally.state.alive()
            && matches!(ally.state.order, mftr_sim::Order::Attack(id) if id == t.id)
            && ally.state.pos.distance(t.state.pos) <= ally.attack.map_or(150.0, |s| s.range) + 150.0
    })
}

/// The best ability to cast at `target` (or into a group) and what landing it is worth (damage
/// after resistances, crowd control valued as the damage that lands meanwhile).
pub fn best_cast(a: &mut Agent, c: &Ctx, target: &Unit, aggressive: bool) -> Option<(f32, CommandKind)> {
    let me = c.me;
    let now = c.now;
    if a.p.strategy >= 1 && humans_kill(c, target) || crate::hooks::guarded(a, c, target) {
        return None;
    }
    let horde = c.b.world.rules().horde;
    let dps = team_dps(c, me.state.pos);
    let mut best: Option<(f32, CommandKind)> = None;
    let blockers: Vec<(Vec2, f32)> =
        c.b.enemy_minions
            .iter()
            .chain(c.b.monsters.iter())
            .filter(|m| m.state.pos.distance(me.state.pos) < 1300.0)
            .map(|m| (m.state.pos, m.gameplay_radius))
            .collect();
    for slot in 0..6u8 {
        if !c.can(slot) {
            continue;
        }
        let Some(ab) = me.ability_now(slot, now) else { continue };
        let u = use_of(&ab);
        // (An anchor's plays are `mooring`'s: what comes from where it stands isn't aimed from here.)
        let apart = matches!(ab.effect, Effect::Moor(_)) || kit::origin(me, slot, now) != me.state.pos;
        if !u.damage || matches!(ab.effect, Effect::Claim(_)) || apart || crate::threads::aims(c, slot, &ab) {
            continue;
        }
        let target = crate::threads::first(a, c, &ab, target);
        if a.rng_f32() > a.p.ability_use {
            continue;
        }
        let rank = kit::rank(me, slot, true);
        // A form's bank goes out for a kill or at its end; until then it goes on ringing.
        let bank = crate::hooks::bank(c, slot);
        let ult = slot == 3 && bank.is_none() && !crate::hooks::burning_out(c);
        if let Some(from) = crate::hooks::beat_wait(a, c, slot, target) {
            a.wake_at(from);
            continue;
        }
        let banked = bank.map_or(0.0, |b| b.0);
        let d = me.state.pos.distance(target.state.pos);
        let reach = kit::reach(&ab);
        // Lunges: to close the gap (when committed) or to finish.
        if u.onto_enemy {
            if d > reach + target.gameplay_radius {
                continue;
            }
            let (kind, raw) = kit::raw_damage(&ab, me, rank);
            let dmg = kit::mitigated(kind, raw, target);
            let gap = d > me.attack.map_or(150.0, |s| s.range) + target.gameplay_radius + 40.0;
            let kills = dmg + kit::attack_damage(me, target) >= target.state.health;
            if !(kills || (aggressive && gap) || (!ult && aggressive && d < 400.0)) {
                continue;
            }
            if dive_unsafe(c, target) && !kills {
                continue;
            }
            let v = dmg * if kills { 3.0 } else { 1.0 } + kit::cc_seconds(&ab) * dps;
            if ult && !kills && dmg < target.state.health * 0.35 {
                continue;
            }
            if best.is_none_or(|(b, _)| v > b) {
                best = Some((v, cast(slot, target.state.pos)));
            }
            continue;
        }
        // Areas: wherever they catch the most.
        let value_of = |t: &Unit| -> f32 {
            let (kind, raw) = kit::raw_damage(&ab, me, rank);
            let raw = raw + banked;
            let w = if t.seeming() == UnitKind::Champion {
                1.0
            } else if horde {
                0.45
            } else {
                0.08
            };
            (kit::mitigated(kind, raw, t)
                + kit::cc_seconds(&ab) * dps * (t.seeming() == UnitKind::Champion) as u8 as f32)
                * w
        };
        let (point, value, chance) = match ab.effect {
            Effect::Area(ar) if ar.range == 0.0 => {
                // A nova around us.
                let mut v = 0.0;
                let mut hits_champion = false;
                for t in foes(c) {
                    let p = kit::hit_chance(&ab, me, t, now, false);
                    if p > 0.3 {
                        v += value_of(t) * p;
                        hits_champion |= t.seeming() == UnitKind::Champion;
                    }
                }
                if !hits_champion && !horde {
                    continue;
                }
                (me.state.pos, v, 1.0)
            }
            Effect::Area(ar) => {
                let t_impact = kit::impact_time(&ab, d);
                let pts: Vec<(Vec2, f32, f32)> = foes(c)
                    .filter(|t| t.state.pos.distance(me.state.pos) < ar.range + ar.radius + 300.0)
                    .map(|t| {
                        let p = aim::predict(t, now, t_impact, a.p.lead.max(0.5));
                        let chance = kit::hit_chance(&ab, me, t, now, false);
                        (p, t.gameplay_radius, value_of(t) * chance)
                    })
                    .collect();
                let Some((center, v)) = aim::best_area(me.state.pos, ar.range, ar.radius, &pts) else { continue };
                let hits_target = center.distance(aim::predict(target, now, t_impact, 1.0)) <= ar.radius + 20.0;
                let center = if hits_target {
                    // Aim error applies to the chosen center too.
                    let e = aim::aim(&ab, me.state.pos, target, now, a.p.lead, a.p.aim_error, a.rng());
                    center.lerp(e, 0.3)
                } else {
                    center
                };
                (center, v, 1.0)
            }
            _ => {
                if d > reach + target.gameplay_radius * 0.5 {
                    continue;
                }
                let aim_at = aim::aim(&ab, me.state.pos, target, now, a.p.lead, a.p.aim_error, a.rng());
                let blocked = u.blocked_by_units
                    && !ab.has(|r| matches!(r, mftr_sim::ability::Rider::Thread { .. }))
                    && kit::line_blocked(me.state.pos, target.state.pos, kit::width(&ab), blockers.iter().copied());
                let chance = kit::hit_chance(&ab, me, target, now, blocked);
                // A channel locks us: only from safety, or for a kill.
                if matches!(ab.effect, Effect::Beam(_))
                    && c.b.enemies.iter().any(|e| e.state.pos.distance(me.state.pos) < 550.0)
                {
                    continue;
                }
                (aim_at, (value_of(target) + crate::ground::throw_worth(c, &ab, target, dps)) * chance, chance)
            }
        };
        // No mana: a basic ability is worth casting at any fair chance (it comes back); hard
        // crowd control and long cooldowns wait for a likelier hit; ultimates for a good one.
        let cd = ab.cooldown_at(rank).0 as f32 / mftr_sim::time::SUBTICKS_PER_SECOND as f32;
        let min_chance = if ult {
            0.5
        } else if kit::cc_seconds(&ab) > 0.0 {
            if aggressive { 0.3 } else { 0.45 }
        } else if cd <= 9.0 {
            0.12
        } else {
            0.28
        };
        if chance < min_chance || value <= 0.0 {
            continue;
        }
        // Ultimates: for a kill, a big chunk, or more than one champion.
        let (kind, raw) = kit::raw_damage(&ab, me, rank);
        let on_target = kit::mitigated(kind, raw + banked, target);
        let kills = on_target * chance.max(0.6) + kit::attack_damage(me, target) >= target.state.health;
        if bank.is_some_and(|(_, last)| !last) && !kills {
            continue;
        }
        if ult && !horde && !kills && value < target.stats.max_health * 0.3 && value < on_target * 1.8 {
            continue;
        }
        if !aggressive && kit::cc_seconds(&ab) > 0.0 && !kills && value < on_target * 1.5 {
            // Hold crowd control for a fight, not a poke.
            continue;
        }
        let v = value * if kills { 2.5 } else { 1.0 } * if ult { 0.8 } else { 1.0 };
        if best.is_none_or(|(b, _)| v > b) {
            best = Some((v, cast(slot, point)));
        }
    }
    best
}

/// Whether casting `slot` at `at` can wait for our swing to land at `until`: cast now it would break
/// the swing off, so it waits unless it would lose more than the hit (17 §19). It goes at once to
/// interrupt a cast, to kill, on somebody about to be out of its reach or who stands still only
/// now, and when its follow-up's beat or window would pass. What doesn't break the swing off never waits.
pub fn can_wait(c: &Ctx, slot: u8, at: Vec2, until: mftr_sim::SimTime) -> bool {
    let (me, now) = (c.me, c.now);
    let Some(ab) = me.ability_now(slot, now) else { return false };
    if !kit::breaks_swing(&ab) || crate::tier::off("swing_casts") {
        return false;
    }
    // A follow-up: before its beat is over, or its window, with a moment to think it over again.
    let late = until.plus(mftr_sim::SimDuration::from_millis(200));
    let k = &me.state.kit;
    if k.stage_at(slot, now) > 0 {
        let i = slot as usize;
        let recast = me.ability(slot).map(|a| a.recast).filter(|r| r.has_beat());
        let beat = recast.map(|r| mftr_sim::SimTime(k.stage_from[i].0 - r.gap.0 + r.beat_to.0));
        if late >= k.stage_until[i] || beat.is_some_and(|b| now < b && b <= late) {
            return false;
        }
    }
    let u = use_of(&ab);
    let Some(t) = foes(c).min_by(|x, y| x.state.pos.distance(at).total_cmp(&y.state.pos.distance(at))) else {
        return true;
    };
    let casting = t.state.cast.is_some() || c.b.world.channels().iter().any(|b| b.owner == t.id);
    if !u.damage {
        return true;
    }
    if u.hard_cc && casting {
        return false;
    }
    let (kind, raw) = kit::raw_damage(&ab, me, kit::rank(me, slot, true));
    let finished = me.state.attack.is_some_and(|w| w.target == t.id) && kit::attack_damage(me, t) >= t.state.health;
    if kit::mitigated(kind, raw, t) >= t.state.health && !finished {
        return false;
    }
    // A good moment isn't let pass for a hit: rooted by its own swing, a cast or a stun, or close
    // by, they're surer to be found now than when ours has landed.
    let mut then = t.clone();
    then.state.pos = t.state.pos + crate::memory::velocity(t, now) * until.secs_since(now);
    if then.state.pos.distance(me.state.pos) > kit::reach(&ab) + t.gameplay_radius * 0.5 {
        return false;
    }
    kit::hit_chance(&ab, me, t, now, false) - kit::hit_chance(&ab, me, &then, until, false) <= 0.04
}

/// Attack `t`, kiting when the tier does and it pays (a ranged champion against a shorter
/// reach); `chase`: walk after it when out of reach.
pub fn attack(a: &mut Agent, c: &Ctx, t: &Unit, chase: bool) -> Option<CommandKind> {
    let me = c.me;
    let st = &me.state;
    if a.p.strategy >= 1 && humans_kill(c, t) {
        // An order given before the human's goes on shooting until it's taken back.
        let swinging = matches!(st.order, mftr_sim::Order::Attack(id) if id == t.id);
        return swinging.then_some(CommandKind::Stop);
    }
    let d = st.pos.distance(t.state.pos);
    let my_range = me.attack.map_or(150.0, |s| s.range);
    let reach = my_range + t.gameplay_radius;
    if d > reach + 30.0 && !chase {
        return None;
    }
    let their_range = t.attack.map_or(150.0, |s| s.range) + me.gameplay_radius;
    let ready_in = if st.attack_ready_at > c.now { st.attack_ready_at.secs_since(c.now) } else { 0.0 };
    let back = me.champion.is_some_and(|ch| Archetype::of(ch).back());
    if back && d > reach + 30.0 {
        // A back-liner doesn't walk past the enemy's front line for a target: where it would
        // have to stand must be out of every other enemy champion's reach.
        let stand = t.state.pos + (st.pos - t.state.pos).normalize_or_zero() * (reach - 30.0);
        let exposed = c.b.enemies.iter().any(|e| {
            e.id != t.id
                && e.state.pos.distance(stand) < e.attack.map_or(150.0, |s| s.range) + me.gameplay_radius + 120.0
        });
        if exposed {
            return None;
        }
    }
    // Spacing: a ranged champion steps back from a shorter-reach enemy closing in while its own
    // attack recharges (every tier but the lowest; the top tiers kite every attack).
    if a.p.strategy >= 1
        && my_range > 300.0
        && st.attack.is_none()
        && ready_in > 0.2
        && let Some(threat) =
            c.b.enemies.iter().filter(|e| e.attack.map_or(150.0, |s| s.range) < my_range - 100.0).find(|e| {
                e.state.pos.distance(st.pos) < e.attack.map_or(150.0, |s| s.range) + me.gameplay_radius + 90.0
            })
    {
        let away = (st.pos - threat.state.pos).normalize_or_zero();
        let to = st.pos + away * 220.0;
        if c.b.world.map().walkable(to, 40.0) && !turret_unsafe(c, to) {
            a.wake_at(c.now.plus(mftr_sim::SimDuration::from_millis((ready_in * 1000.0) as u64)));
            return Some(CommandKind::MoveTo(QPoint::from_vec2(to)));
        }
    }
    if a.p.kites
        && my_range > 300.0
        && their_range < reach - 100.0
        && st.attack.is_none()
        && ready_in > 0.15
        && d < reach
    {
        // Step back between attacks, keeping it in range.
        let away = (st.pos - t.state.pos).normalize_or_zero();
        let step = (reach - d - 20.0).clamp(80.0, 220.0);
        let to = st.pos + away * step;
        if c.b.world.map().walkable(to, 40.0) && !turret_unsafe(c, to) {
            a.wake_at(c.now.plus(mftr_sim::SimDuration::from_millis((ready_in * 1000.0) as u64)));
            return Some(CommandKind::MoveTo(QPoint::from_vec2(to)));
        }
    }
    Some(CommandKind::Attack(t.id))
}

/// Fight: pick a target, cast what's worth it, else attack. `chase`: follow targets out of
/// reach. `prefer`: a target to favor (a gank's, a ping's).
pub fn fight(a: &mut Agent, c: &Ctx, chase: bool, prefer: Option<UnitId>) -> Option<CommandKind> {
    let target = prefer
        .and_then(|id| c.b.unit(id))
        .filter(|t| t.targetable() && foes(c).any(|f| f.id == t.id))
        .filter(|t| t.seeming() != UnitKind::Champion || !dive_unsafe(c, t))
        .or_else(|| pick_target(a, c, chase))?;
    a.set_focus(mftr_sim::kit::worn_id(target), c.now);
    // Under its turret and still worth it: the dive is decided, its shots counted in.
    let dive = c.dive
        || (target.seeming() == UnitKind::Champion
            && c.b.enemy_turrets_covering(target.state.pos, 120.0).next().is_some());
    let c = &Ctx { dive, ..*c };
    if let Some(cmd) = crate::hooks::fight(a, c, target).or_else(|| crate::ground::fight(a, c, target)) {
        return Some(cmd);
    }
    if let Some(cmd) = cast_best(a, c, target, true) {
        return Some(cmd);
    }
    if target.seeming() == UnitKind::Champion
        && let Some(cmd) = close_in(a, c, target)
    {
        return Some(cmd);
    }
    attack(a, c, target, chase)
}

/// In a fight, the moves that need the target closer (CR7's leagues: bots used dashes and blinks
/// only to dodge, and novas only when the fight came to them, so kits built on them were weak
/// whatever their price): a dash or blink to bring a champion just out of reach into it, and a
/// step toward one just outside a ready nova's radius.
pub fn close_in(a: &mut Agent, c: &Ctx, t: &Unit) -> Option<CommandKind> {
    let me = c.me;
    let now = c.now;
    if dive_unsafe(c, t) || a.rng_f32() > a.p.ability_use {
        return None;
    }
    let d = me.state.pos.distance(t.state.pos);
    let reach = me.attack.map_or(150.0, |s| s.range) + t.gameplay_radius;
    let dir = (t.state.pos - me.state.pos).normalize_or_zero();
    // A ready nova with the target just outside it: step in (the next think casts it).
    for slot in 0..4u8 {
        if !c.can(slot) {
            continue;
        }
        if let Some(Effect::Area(ar)) = me.ability_now(slot, now).map(|ab| ab.effect)
            && ar.range == 0.0
            && d > ar.radius + t.gameplay_radius * 0.5
            && d < ar.radius + 260.0
        {
            let to = t.state.pos - dir * (ar.radius * 0.6);
            if c.b.world.map().walkable(to, 40.0) && !turret_unsafe(c, to) {
                return Some(CommandKind::MoveTo(QPoint::from_vec2(to)));
            }
        }
    }
    // Out of reach: a dash or blink (an ability's, not the Blink spell) to land in reach.
    if d <= reach + 30.0 {
        return None;
    }
    for slot in 0..4u8 {
        if !c.can(slot) {
            continue;
        }
        let range = match me.ability_now(slot, now).map(|ab| ab.effect) {
            Some(Effect::Dash(x)) => x.range,
            Some(Effect::Blink(x)) => x.range,
            _ => continue,
        };
        let need = d - reach + 40.0;
        if need > range || need < 60.0 {
            continue;
        }
        let at = me.state.pos + dir * need;
        if c.b.world.map().walkable(at, 40.0) && !turret_unsafe(c, at) {
            return Some(cast(slot, at));
        }
    }
    None
}

/// Heal or shield whoever needs it most in reach (17 §7.2, peel), ourselves included.
pub fn support(a: &mut Agent, c: &Ctx) -> Option<CommandKind> {
    let me = c.me;
    let now = c.now;
    for slot in 0..6u8 {
        if !c.can(slot) {
            continue;
        }
        let Some(ab) = me.ability_now(slot, now) else { continue };
        let (range, heals, shields) = match ab.effect {
            Effect::Support(s) => (s.range, s.heal > 0.0 || s.heal_missing > 0.0, s.shield > 0.0),
            Effect::Shield(_) => (0.0, false, true),
            _ => continue,
        };
        if ab.has(|r| matches!(r, mftr_sim::ability::Rider::Bind { .. })) {
            if let Some(cmd) = crate::threads::bind(c, slot, &ab, range) {
                return Some(cmd);
            }
            continue;
        }
        let mut best: Option<(f32, Vec2)> = None;
        for ally in c.b.allies.iter().filter(|x| x.state.alive()) {
            let d = ally.state.pos.distance(me.state.pos);
            if ally.id != me.id && (range <= 0.0 || d > range) {
                continue;
            }
            let share = ally.state.health / ally.stats.max_health.max(1.0);
            let hit = c.memory.damage_on(ally.id, 2.0, now) / ally.stats.max_health.max(1.0);
            let mut urgency = 0.0;
            if heals {
                urgency += (1.0 - share) * 1.2;
            }
            if shields {
                urgency += hit * 3.0 + if share < 0.5 && hit > 0.0 { 0.4 } else { 0.0 };
            }
            // Barrier-like self shields: only to live through a burst.
            if matches!(ab.effect, Effect::Shield(_)) && !(share < 0.35 && hit > 0.12) {
                continue;
            }
            if ally.id != me.id && !c.is_bot(ally) {
                urgency *= 1.2; // humans first
            }
            if urgency > 0.45 && best.is_none_or(|(u, _)| urgency > u) {
                best = Some((urgency, ally.state.pos));
            }
        }
        if let Some((_, at)) = best {
            let _ = a;
            return Some(cast(slot, at));
        }
    }
    None
}

/// Item actives by rule (18 §9): Encase about to die, Petrify and Embrace through a burst,
/// Absolve on a held or dying ally, Reaping Arc, Bloodletting and Quake with enemies in reach,
/// Plunge and Surge onto a champion worth chasing (`local`: how the fight reads), Fleet to
/// chase or flee. The persona moves the bars (17 §14): a timid one saves itself sooner, a bold
/// one goes in on a thinner edge, a selfless one shields allies for less.
pub fn actives(c: &Ctx, local: f32) -> Option<CommandKind> {
    use mftr_sim::items::{self, Active};
    let me = c.me;
    let now = c.now;
    let st = &me.state;
    if st.stunned_until > now || st.dash.is_some() || st.cast.is_some() {
        return None;
    }
    let max = me.stats.max_health.max(1.0);
    let share = st.health / max;
    let hit = c.memory.damage_on(me.id, 2.0, now) / max;
    let (nerve, greed) = (c.persona.nerve, c.persona.greed);
    let champs =
        |r: f32| foes(c).filter(move |e| e.seeming() == UnitKind::Champion && e.state.pos.distance(st.pos) <= r);
    let any_near = |r: f32| {
        foes(c)
            .chain(c.b.enemy_minions.iter().copied())
            .chain(c.b.monsters.iter().copied())
            .filter(move |e| e.targetable() && e.state.pos.distance(st.pos) <= r + e.gameplay_radius)
    };
    let at = |slot: usize, p: Vec2| CommandKind::UseItemAt { slot: slot as u8, target: QPoint::from_vec2(p) };
    let pinned = crate::mooring::pinned(c, st.pos);
    for (slot, id) in st.progress.items.iter().copied().enumerate() {
        if st.progress.gear.ready[slot] > now {
            continue;
        }
        let Some(item) = items::item(id) else { continue };
        let use_it = CommandKind::UseItem(slot as u8);
        match item.active {
            Active::Encase { .. } if share < 0.22 - 0.08 * nerve && hit > 0.1 => return Some(use_it),
            Active::Petrify { .. } if share < 0.45 - 0.1 * nerve && hit > 0.08 => return Some(use_it),
            Active::ReapingArc { radius, .. } if any_near(radius).count() >= 2 || champs(radius).next().is_some() => {
                return Some(use_it);
            }
            Active::Bloodletting { radius, .. } if champs(radius).next().is_some() => return Some(use_it),
            Active::Quake { radius, .. }
                if champs(radius).count() >= 2
                    || (share < 0.5 && champs(radius).next().is_some())
                    || (nerve > 0.5 && local > 0.0 && champs(radius).next().is_some()) =>
            {
                return Some(use_it);
            }
            Active::Embrace { radius, .. } => {
                let hurt = c
                    .b
                    .allies
                    .iter()
                    .filter(|a| a.state.alive() && a.state.pos.distance(st.pos) <= radius)
                    .filter(|a| c.memory.damage_on(a.id, 2.0, now) / a.stats.max_health.max(1.0) > 0.12 + 0.05 * greed)
                    .count();
                if hurt >= 1 && champs(1000.0).next().is_some() {
                    return Some(use_it);
                }
            }
            Active::Absolve { range, .. } => {
                // Held for a while yet (not a knock-up), or dying under fire.
                let soon = now.plus(mftr_sim::SimDuration::from_millis(500));
                let held =
                    c.b.allies.iter().filter(|a| a.state.alive() && a.state.pos.distance(st.pos) <= range).find(|a| {
                        let low = a.state.health / a.stats.max_health.max(1.0) < 0.3;
                        let stuck = (a.state.stunned_until > soon && a.state.fx.airborne_until <= now)
                            || a.state.rooted_until > soon;
                        stuck || (low && c.memory.damage_on(a.id, 1.5, now) > 0.0)
                    });
                if let Some(a) = held {
                    return Some(at(slot, a.state.pos));
                }
            }
            Active::Plunge { range, .. } if !pinned && local > 0.1 - 0.25 * nerve => {
                let prey = champs(range + 65.0)
                    .filter(|e| e.state.health / e.stats.max_health.max(1.0) < 0.45 + 0.15 * nerve.max(0.0))
                    .min_by(|a, b| a.state.health.total_cmp(&b.state.health));
                if let Some(e) = prey {
                    return Some(at(slot, e.state.pos));
                }
            }
            Active::Surge { .. } if !pinned => {
                if let Some(e) = champs(650.0).min_by(|a, b| a.state.health.total_cmp(&b.state.health))
                    && (local > -0.2 - 0.2 * nerve || share > 0.6)
                {
                    return Some(at(slot, e.state.pos));
                }
            }
            Active::Fleet { .. } => {
                let fleeing = share < 0.3 - 0.15 * nerve && champs(900.0).next().is_some();
                let chasing = local > 0.2 - 0.2 * nerve
                    && champs(1300.0).any(|e| e.state.health / e.stats.max_health.max(1.0) < 0.3);
                if fleeing || chasing {
                    return Some(use_it);
                }
            }
            _ => {}
        }
    }
    None
}

/// Drop out of sight in a veil (Shade's Veil Step, 01 §8) when the enemy is focusing us: a short
/// dash away from them, so the cloud lands just out of their reach and their attacks lose us.
/// A bold persona waits for more damage first.
pub fn veil(c: &Ctx) -> Option<CommandKind> {
    let me = c.me;
    let st = &me.state;
    if st.stunned_until > c.now || st.dash.is_some() || st.cast.is_some() || c.b.world.veiled(me) {
        return None;
    }
    let max = me.stats.max_health.max(1.0);
    let focused = c.memory.damage_on(me.id, 1.5, c.now) / max > 0.15 + 0.08 * c.persona.nerve.max(0.0);
    let near: Vec<&Unit> = c.b.enemies.iter().copied().filter(|e| e.state.pos.distance(st.pos) < 700.0).collect();
    if near.is_empty() || !(focused || st.health / max < 0.35) {
        return None;
    }
    for slot in 0..4u8 {
        let Some(ab) = me.ability_now(slot, c.now) else { continue };
        let Effect::Dash(d) = ab.effect else { continue };
        if !d.veil.some() || !c.can(slot) {
            continue;
        }
        let center = near.iter().fold(Vec2::ZERO, |s, e| s + e.state.pos) * (1.0 / near.len() as f32);
        let away = (st.pos - center).normalize_or_zero();
        let away = if away == Vec2::ZERO { (c.k.homes[c.b.team as usize] - st.pos).normalize_or_zero() } else { away };
        return Some(cast(slot, st.pos + away * d.range.min(300.0)));
    }
    None
}

/// Get away toward `safe`: crowd-control the nearest chaser, else dash or blink that way.
pub fn escape(a: &mut Agent, c: &Ctx, safe: Vec2) -> Option<CommandKind> {
    let me = c.me;
    let now = c.now;
    let chaser =
        c.b.enemies
            .iter()
            .filter(|e| e.state.pos.distance(me.state.pos) < 650.0)
            .min_by(|x, y| x.state.pos.distance(me.state.pos).total_cmp(&y.state.pos.distance(me.state.pos)))
            .copied()?;
    if let Some(cmd) = crate::ground::escape(c, safe, chaser) {
        return Some(cmd);
    }
    // Slow or stop it.
    for slot in 0..6u8 {
        if !c.can(slot) {
            continue;
        }
        let Some(ab) = me.ability_now(slot, now) else { continue };
        let u = use_of(&ab);
        if !(u.hard_cc || u.slow) || u.onto_enemy {
            continue;
        }
        if kit::hit_chance(&ab, me, chaser, now, false) < 0.45 {
            continue;
        }
        let at = if u.nova {
            me.state.pos
        } else {
            aim::aim(&ab, me.state.pos, chaser, now, a.p.lead, a.p.aim_error, a.rng())
        };
        return Some(cast(slot, at));
    }
    // Dash or blink away (the utility Blink only when it's this or dying).
    let dir = (safe - me.state.pos).normalize_or_zero();
    let desperate = me.state.health < me.stats.max_health * 0.25;
    for slot in [2u8, 0, 1, 3, 5, 4] {
        if !c.can(slot) {
            continue;
        }
        let Some(ab) = me.ability_now(slot, now) else { continue };
        let range = match ab.effect {
            Effect::Dash(d) => d.range,
            Effect::Blink(b) if slot != 4 || desperate => b.range,
            _ => continue,
        };
        let to = me.state.pos + dir * range;
        if c.b.world.map().walkable(to, 40.0) {
            return Some(cast(slot, to));
        }
    }
    None
}
