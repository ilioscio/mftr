//! The balance budget (CR7, 20 §9, D71): every champion spends the same budget of power points,
//! and every number that changes a fight has a price.
//!
//! A kit is priced by **what it's expected to do**, not by its raw numbers: each ability's
//! damage, crowd control, mobility and protection per second of cooldown, times the chance it
//! lands (a deterministic version of the bots' hit-probability model, D62: a skillshot fired at
//! 70% of its range at an average champion who reacts in 0.25 s), at a mid-game reference (level
//! 9, basic abilities rank 3, ultimates rank 2, typical item stats). Base stats are priced as
//! durability (effective health) and sustained damage (the basic attack), plus move speed.
//!
//! The weights are **anchored** on the official ten (D71): their prices average [`BUDGET`]. They
//! are a first fit; the random league (`mftr-tools league`) measures how well prices predict
//! bot-match win rates, and refits them.

use crate::ability::{Ability, Cc, Effect, FormSpec, Rider, variant};
use crate::champion::{ChampionDef, ChampionId, max_rank};
use crate::flight::WallRule;

/// Points every champion may spend *(start)*.
pub const BUDGET: f32 = 100.0;
/// How far over the budget a champion may go before it's refused (the official ten's spread).
pub const TOLERANCE: f32 = 0.10;

/// The mid-game reference the prices are taken at.
const LEVEL: u8 = 9;
const BONUS_AD: f32 = 35.0;
const BONUS_AP: f32 = 70.0;
const REACTION: f32 = 0.25;
const TARGET_SPEED: f32 = 335.0;
const TARGET_RADIUS: f32 = 65.0;

/// The price's parts, each in points.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Price {
    pub durability: f32,
    pub attack: f32,
    pub speed: f32,
    pub damage: f32,
    pub control: f32,
    pub mobility: f32,
    pub protection: f32,
}

impl Price {
    pub fn total(&self) -> f32 {
        self.durability + self.attack + self.speed + self.damage + self.control + self.mobility + self.protection
    }

    pub fn parts(&self) -> [(&'static str, f32); 7] {
        [
            ("durability", self.durability),
            ("attack", self.attack),
            ("speed", self.speed),
            ("damage", self.damage),
            ("control", self.control),
            ("mobility", self.mobility),
            ("protection", self.protection),
        ]
    }
}

/// The raw features before weighting (per second, or plain stats).
#[derive(Clone, Copy, Debug, Default)]
pub struct Features {
    pub ehp: f32,
    pub dps: f32,
    pub speed: f32,
    pub damage: f32,
    pub control: f32,
    pub mobility: f32,
    pub protection: f32,
}

/// Points per unit of each feature *(start)*: first a least-squares fit pulling the official ten toward
/// [`BUDGET`], regularized toward hand-set weights (they land at 80–108; Quill, an artillery mage
/// whose beam is hard to price, lowest). Mobility then down and protection up by about a sixth:
/// the first random leagues (08 CR7) found both signs in each run.
/// Then two rounds of logistic regression on fair, logged leagues (tools/league_fit.py), each
/// re-anchored so the official ten average the budget (08 CR7: the spread from 17 to 13 points).
/// Control then down a quarter by decision, not by a fit: tanks are meant to hold people longer
/// (25 §7), and at the old price Bastion's longer holds went over the cap. Refit it with the next league.
const W_EHP: f32 = 0.01853;
const W_DPS: f32 = 0.1613;
const W_SPEED: f32 = 0.3584;
const W_DAMAGE: f32 = 0.292;
const W_CONTROL: f32 = 91.65;
const W_MOBILITY: f32 = 0.05946;
const W_PROTECTION: f32 = 0.4059;

/// The chance an ability lands (see the module notes).
pub fn hit_chance(a: &Ability) -> f32 {
    let skillshot = |t: f32, half_width: f32| {
        let free = (t - REACTION).max(0.0);
        let cover = TARGET_SPEED * free;
        let need = half_width + TARGET_RADIUS;
        if cover < need * 0.9 { 0.95 } else { (need / cover).clamp(0.08, 0.85) }
    };
    match a.effect {
        Effect::Line(s) => {
            let f = s.flight;
            // It's aimed at people, not at the end of a very long roll.
            let at = (0.7 * s.range).min(1000.0);
            let p = skillshot(secs(s.windup) + crate::flight::time_to(s.speed.max(1.0), f.accel, at), s.radius);
            // Second chances: past the first unit, from the sides, off a wall, at the next enemy.
            let past = a.has(|r| matches!(r, Rider::Thread { .. } | Rider::Knot { .. }));
            let more = if f.pierce || past { 0.1 } else { 0.0 }
                + if f.split.range > 0.0 { 0.12 } else { 0.0 }
                + if matches!(f.walls, WallRule::Bank { .. }) { 0.06 } else { 0.0 }
                + if f.chain.count > 0 { 0.1 } else { 0.0 }
                + if f.burst.radius > 0.0 { f.burst.radius / 1500.0 } else { 0.0 };
            (p + more).min(0.95)
        }
        Effect::Strike(s) => skillshot(secs(s.windup) + 0.15, s.shape.half_width()) * 0.8,
        Effect::Raise(r) => skillshot(secs(r.windup) + secs(r.delay), r.radius),
        Effect::Brace(_) => 0.45,
        Effect::Passage(_) | Effect::Mirror(_) | Effect::Mist(_) => 1.0,
        Effect::Area(s) if s.range == 0.0 => {
            // A nova: the target must be close, and a delayed one can be walked out of.
            if s.delay.0 == 0 { 0.6 } else { skillshot(secs(s.windup) + secs(s.delay), s.radius) * 0.7 }
        }
        Effect::Area(s) => skillshot(secs(s.windup) + secs(s.delay), s.radius),
        Effect::Beam(s) => skillshot(secs(s.windup), s.radius),
        // Point and click.
        Effect::Lunge(_) | Effect::Support(_) | Effect::Shield(_) | Effect::Claim(_) => 1.0,
        Effect::Dash(_) | Effect::Blink(_) => 1.0,
        // The answer to a blocked ability finds whoever stands close: about half the time.
        Effect::Guard(_) | Effect::Effigy(_) => 0.5,
        Effect::Form(_) | Effect::Trade(_) | Effect::Release => 1.0,
        Effect::Strings(s) => skillshot(secs(s.delay), s.radius),
        Effect::Throw(s) => skillshot(s.airtime(0.0), s.radius),
        Effect::Ride(_) | Effect::Call(_) | Effect::Steal(_) => 1.0,
        Effect::Moor(m) => skillshot(secs(m.windup) + secs(m.delay), m.radius),
        Effect::HaulIn(_) | Effect::Hold(_) | Effect::Tide(_) | Effect::Turn(_) => 1.0,
        // Two people stay on the thread for its half second about every other time.
        Effect::Haul(_) => 0.5,
    }
}

fn cc_value(c: Cc) -> f32 {
    let s = |d: crate::time::SimDuration| d.0 as f32 / crate::time::SUBTICKS_PER_SECOND as f32;
    match c {
        Cc::None => 0.0,
        Cc::Stun(d) | Cc::Knockup(d) => s(d) * 1.0,
        Cc::Root(d) => s(d) * 0.7,
        Cc::Pull { hold, .. } => 0.9 + s(hold),
        Cc::Slow { pct, duration } => s(duration) * pct as f32 / 100.0 * 0.5,
        // A wall is there to be pushed into about a third of the time.
        Cc::Push { distance, wall, hold, through } => {
            distance as f32 / 1200.0 + s(wall) * 0.35 + s(hold) * 0.65 + if through { 0.5 } else { 0.0 }
        }
    }
}

fn secs(d: crate::time::SimDuration) -> f32 {
    d.0 as f32 / crate::time::SUBTICKS_PER_SECOND as f32
}

/// What a form is worth, once every `cd` seconds.
fn form(def: &ChampionDef, f: &mut Features, g: &FormSpec, st: &crate::champion::Stats, ad: f32, cd: f32) {
    let up = (secs(g.duration) / cd).min(1.0);
    let pct = |x: u8| x as f32 / 100.0;
    f.dps += ad * def.attack.attack_speed * (pct(g.attack_damage_pct) + pct(g.attack_speed_pct) + g.reach / 600.0) * up;
    f.ehp += st.max_health * (st.armor + st.magic_resist) / 200.0 * (pct(g.resist_pct) - pct(g.frail_pct)) * up;
    f.speed += st.move_speed * pct(g.speed_pct) * up;
    f.damage += pct(g.bank_pct) * 500.0 * up / secs(g.duration).max(1.0);
    f.mobility += if g.flying { 600.0 / cd } else { 0.0 };
}

/// The raw features of `def` at the reference.
pub fn features(def: &ChampionDef) -> Features {
    let st = def.stats_at(LEVEL);
    let ad = st.attack_damage + BONUS_AD;
    let ap = st.ability_power + BONUS_AP;
    let mut f = Features {
        ehp: st.max_health * (1.0 + (st.armor + st.magic_resist) / 200.0),
        dps: ad
            * def.attack.attack_speed
            * if def.attack.bolt_speed > 0.0 { 1.0 + def.attack.range / 1500.0 } else { 1.0 },
        speed: (st.move_speed - 300.0).max(0.0),
        ..Features::default()
    };
    let secs = |d: crate::time::SimDuration| d.0 as f32 / crate::time::SUBTICKS_PER_SECOND as f32;
    for (slot, a) in def.abilities.iter().enumerate() {
        let rank = max_rank(slot as u8, LEVEL).max(1);
        let cd = a.cooldown_at(rank).0 as f32 / crate::time::SUBTICKS_PER_SECOND as f32;
        let cd = cd.max(0.5);
        for (v, effect) in a.effects() {
            // A recast stage comes with most casts; a white-hot cast takes the place of one in
            // `stacks` + 1.
            let hot = match def.passive {
                crate::items::Passive::Furnace { stacks, .. } => 1.0 / (stacks as f32 + 1.0),
                // *(start)* The anchor lies on the ground two fifths of a fight.
                crate::items::Passive::DeadWeight { .. } => 0.4,
                _ => 0.0,
            };
            let often = match v {
                variant::EMPOWERED => hot,
                variant::BASE if a.empowered.is_some() => 1.0 - hot,
                variant::BASE => 1.0,
                // As measured in bot games: a thread's second end finds somebody less than every
                // other time, and her own end is seldom given away.
                _ if a.has(|r| matches!(r, Rider::Thread { .. })) => 0.45,
                _ if a.has(|r| matches!(r, Rider::Bind { .. })) => 0.1,
                _ if a.recast.has_beat() => 0.8 * (1.0 + (a.recast.beat_amp - 1.0) * 0.5),
                _ => 0.8,
            };
            let cd = cd / often.max(0.01);
            let p = hit_chance(&a.at(v));
            let bonus = a.bonus_damage_at(rank);
            let dmg = |d: crate::ability::Damage| d.base + bonus + d.ad_ratio * ad + d.ap_ratio * ap;
            match effect {
                Effect::Line(s) => {
                    let fl = s.flight;
                    // What one good shot does in all: the halves, the jumps and the way back find a
                    // target of their own some of the time.
                    let mut each = 0.3;
                    let jumps: f32 = (0..fl.chain.count)
                        .map(|_| {
                            each *= fl.chain.share;
                            each
                        })
                        .sum();
                    let share = if fl.burst.radius > 0.0 && !fl.pierce { fl.burst.share } else { 1.0 }
                        + if fl.burst.radius > 0.0 && fl.pierce { fl.burst.share * 0.6 } else { 0.0 }
                        + if fl.split.range > 0.0 { fl.split.share * 0.35 } else { 0.0 }
                        + if fl.returns { 0.5 } else { 0.0 }
                        + jumps;
                    let cc = cc_value(s.cc) + cc_value(fl.burst.cc).max(cc_value(fl.burst.wall_cc) * 0.4);
                    f.damage += dmg(s.damage) * share * p / cd;
                    f.control += cc * p / cd;
                    if fl.grapple {
                        f.mobility += s.range * 0.3 / cd;
                    }
                }
                Effect::Strike(s) => {
                    let sweet = s.sweet.map_or(0.0, |w| (w.amp - 1.0) * 0.4);
                    f.damage += dmg(s.damage) * (1.0 + sweet) * p / cd;
                    f.control += cc_value(s.cc).max(s.sweet.map_or(0.0, |w| cc_value(w.cc)) * 0.6) * p / cd;
                    f.mobility += (s.step + s.kick + if s.follow { 300.0 } else { 0.0 }) / cd;
                }
                Effect::Raise(r) => {
                    if r.damage != crate::ability::Damage::NONE {
                        f.damage += dmg(r.damage) * p / cd;
                    }
                    // A wall holds people up for part of the time it stands.
                    let hold = (r.length / 1000.0) * secs(r.duration) * 0.25;
                    f.control += (cc_value(r.cc) * p + hold) / cd;
                    f.protection += if r.stops_shots { secs(r.duration) * 20.0 } else { 0.0 } / cd;
                    if r.ride {
                        f.mobility += r.length * 0.7 / cd;
                    }
                }
                Effect::Passage(q) => {
                    f.mobility += q.range * 1.2 / cd;
                    f.protection += q.shield * 1.4 / cd;
                }
                // Worth what its owner's shots gain: about two more hits' worth in its time.
                Effect::Mirror(m) => f.damage += 70.0 * m.amp * (m.uses as f32).min(2.0) / cd,
                Effect::Mist(m) => {
                    f.mobility += 120.0 * secs(m.duration) / cd;
                }
                Effect::Brace(b) => {
                    // Estimated from bot games: at the damage he takes in fights a brace keeps about
                    // 60 off, and a cast deals about 60, half of what its base promises.
                    f.protection += (b.reduction as f32 * 0.75 * secs(b.duration)) / cd;
                    f.damage += (dmg(b.damage) + b.cap * 0.1) * p / cd;
                    f.control += cc_value(b.cc) * p / cd;
                }
                Effect::Area(s) => {
                    let pulses = 1.0 + s.pulses.share * s.pulses.count as f32;
                    f.damage += dmg(s.damage) * pulses * p / cd;
                    f.control += (cc_value(s.cc) + cc_value(s.pulses.cc) * s.pulses.count as f32 * 0.5) * p / cd;
                }
                Effect::Beam(s) => {
                    f.damage += dmg(s.damage) * p / cd;
                    f.control += cc_value(s.cc) * p / cd;
                    f.mobility += s.recoil * secs(s.duration) * 0.6 / cd;
                }
                Effect::Lunge(l) => {
                    f.damage += dmg(l.damage) / cd;
                    f.control += cc_value(l.cc) / cd;
                    f.mobility += l.range / cd;
                }
                Effect::Dash(d) => {
                    let veil = if d.veil.some() { 1.6 } else { 1.0 };
                    let way = if d.through { 1.25 } else { 1.0 };
                    f.mobility += (d.range + (d.skim - d.range).max(0.0) * 0.35) * way * veil / cd;
                }
                Effect::Blink(b) => {
                    f.mobility += b.range * 1.3 / cd;
                    if b.left.some() {
                        f.damage += dmg(b.left.damage) * 0.4 / cd;
                        f.control += cc_value(b.left.cc) * 0.4 / cd;
                    }
                }
                // Two or three puppets have to be there.
                Effect::Strings(s) => {
                    f.damage += dmg(s.damage) * (1.0 + s.each * 1.5) * p * 0.7 / cd;
                    f.control += cc_value(s.cc) * p * 0.4 / cd;
                    f.mobility += 40.0 / cd;
                }
                // Untouchable for as long as she likes, and half of what she'd do goes undone.
                Effect::Ride(r) => {
                    f.protection += ((r.shield + r.shield_ap * ap + bonus) * 1.4 + 45.0 * secs(r.duration)) / cd;
                    f.mobility += (r.range + r.step) * 0.6 / cd;
                }
                Effect::Call(c) => {
                    f.protection += 260.0 / cd;
                    f.mobility += c.range * 0.25 / cd;
                }
                Effect::Throw(t) => {
                    f.damage += dmg(t.damage) * p / cd;
                    f.control += cc_value(t.cc) * p * 1.5 / cd;
                    f.mobility += t.range * 0.6 / cd;
                }
                // Somebody's ultimate, about as good as one's own would be: a good shot with a
                // second and a half of control.
                Effect::Steal(_) => {
                    f.damage += (330.0 + bonus + 0.7 * ap) * 0.6 / cd;
                    f.control += 0.7 / cd;
                    f.mobility += 200.0 / cd;
                }
                Effect::Shield(s) => f.protection += s.amount / cd,
                Effect::Support(s) => {
                    let ally = if s.range > 0.0 { 1.4 } else { 1.0 };
                    let amount =
                        s.heal + bonus * 0.5 + s.heal_ap * ap + s.heal_missing * 300.0 + s.shield + s.shield_ap * ap;
                    f.protection += amount * ally / cd;
                }
                Effect::Haul(h) => {
                    // (On both ends, and whoever the thread lies across.)
                    f.damage += dmg(h.damage) * p * 1.6 / cd;
                    f.control += (h.distance / 400.0 + cc_value(Cc::Stun(h.stun)) * 0.6) * p / cd;
                    f.protection += h.friend * 0.15 / cd;
                }
                Effect::Claim(_) | Effect::Release => {}
                Effect::Guard(g) => {
                    // It blocks an ability every other time, worth a good shield.
                    f.protection += 110.0 / cd;
                    f.damage += dmg(g.damage) * p * 0.5 / cd;
                    f.control += cc_value(g.cc) * p * 0.5 / cd;
                }
                Effect::Form(g) => form(def, &mut f, &g, &st, ad, cd),
                Effect::Effigy(e) => {
                    f.damage += dmg(e.damage) * p * e.count as f32 * 0.6 / cd;
                    f.control += cc_value(e.cc) * p / cd;
                    // Abilities wasted on the wrong one.
                    f.protection += 60.0 * e.count as f32 / cd;
                }
                Effect::Trade(t) => f.mobility += t.range * 0.5 / cd,
                // *(start)* values for the anchor: no bot has played it yet.
                Effect::Moor(m) => {
                    f.damage += dmg(m.damage) * p / cd;
                    f.control += cc_value(m.cc) * p / cd;
                }
                // Only to where everybody saw it land, and not on every throw.
                Effect::HaulIn(h) => f.mobility += h.range * 0.5 / cd,
                // One dash, push or pull in four that would have happened doesn't.
                Effect::Hold(h) => {
                    f.control += secs(h.duration) * 0.15 * h.radius / 350.0 / cd;
                    f.protection += 60.0 / cd;
                }
                // A slow for whoever runs the wrong way, about half the time; and legs for a side.
                Effect::Tide(t) => {
                    f.control += secs(t.duration) * t.against_pct as f32 / 100.0 * 0.5 * t.radius / 800.0 / cd;
                    f.mobility += secs(t.duration) * 3.5 * t.with_pct as f32 * 0.5 / cd;
                }
                Effect::Turn(_) => f.control += 0.3 / cd,
            }
        }
        for r in a.riders {
            match r {
                Rider::Stealth { duration, haste_pct } => {
                    f.mobility += (secs(duration) * (150.0 + 3.5 * haste_pct as f32)) / cd;
                }
                Rider::Haste { pct, duration } => f.mobility += secs(duration) * 3.5 * pct as f32 / cd,
                Rider::Refund { duration, .. } => f.damage += secs(duration) * 4.0 / cd,
                Rider::Form(g) => form(def, &mut f, &g, &st, ad, cd),
                // Two puppets when there are bones, on somebody a quarter of the time.
                Rider::Wake { duration, share_pct } => {
                    let blow = 10.0 + 2.0 * LEVEL as f32 + ap * share_pct as f32 / 100.0;
                    f.damage += blow * 0.8 * secs(duration) * 0.5 / cd;
                    f.protection += 90.0 / cd;
                }
                Rider::Doom { rise, share_pct, .. } => {
                    f.damage += 90.0 * share_pct as f32 / 100.0 * secs(rise) * 0.35 / cd;
                }
                Rider::Soul { duration, share_pct, slow_pct, slow, .. } => {
                    let p = hit_chance(a);
                    f.damage += 45.0 * share_pct as f32 / 100.0 * secs(duration) * p / cd;
                    f.control += secs(slow) * slow_pct as f32 / 100.0 * 0.25 * p / cd;
                }
                Rider::Mend { heal, heal_ap } => {
                    f.protection += (heal + heal_ap * ap) * 1.3 / cd;
                }
                // A second end is found about half the time, and somebody strikes one of the two for
                // about 60 a second meanwhile.
                Rider::Thread { duration, nail, share_pct, feed_pct, .. } => {
                    // (One end is enough for whoever strikes it.)
                    f.protection += 60.0 * feed_pct as f32 / 100.0 * secs(duration) * hit_chance(a) / cd;
                    let both = hit_chance(a) * 0.5;
                    f.damage += 60.0 * share_pct as f32 / 100.0 * secs(duration) * both / cd;
                    f.control += secs(nail) * 0.2 * both / cd;
                }
                // What one is spared, less the half of it that reaches the other (`tie::BORNE`).
                Rider::Bind { duration, share_pct, .. } => {
                    f.protection += 60.0 * share_pct as f32 / 100.0 * secs(duration) * 0.5 / cd;
                }
                // Two or three of them, in a fight where everybody strikes.
                Rider::Knot { duration, share_pct, feed_pct, .. } => {
                    let p = hit_chance(a);
                    f.protection += 250.0 * feed_pct as f32 / 100.0 * secs(duration) * p / cd;
                    f.damage += 250.0 * 1.5 * share_pct as f32 / 100.0 * secs(duration) * p / cd;
                    f.control += secs(duration) * 0.35 * p / cd;
                }
                Rider::None | Rider::Mirror { .. } | Rider::Bank => {}
            }
        }
    }
    resource(def, &mut f);
    passive(def, &mut f, ad, ap);
    f
}

/// A resource (01 §9) gates the abilities: what they're worth is scaled by how much of the time
/// the champion can afford them at the reference (spend at full rotation against income: regen,
/// and a full pool spread over a minute's fighting), down to 70% for a kit that can't keep up.
/// Health costs come out of durability instead (a 30 s fight's worth).
fn resource(def: &ChampionDef, f: &mut Features) {
    use crate::champion::ResourceKind;
    let r = def.resource;
    if r.kind == ResourceKind::None {
        return;
    }
    let spend: f32 = (0..4)
        .map(|slot| {
            let rank = max_rank(slot as u8, LEVEL).max(1);
            let cd =
                (def.abilities[slot].cooldown_at(rank).0 as f32 / crate::time::SUBTICKS_PER_SECOND as f32).max(0.5);
            r.cost(slot as u8) / cd
        })
        .sum();
    if spend <= 0.0 {
        return;
    }
    let income = match r.kind {
        ResourceKind::Mana | ResourceKind::Energy => r.regen + r.max_at(LEVEL) / 60.0,
        ResourceKind::Rage => r.regen * def.attack.attack_speed * 0.6,
        ResourceKind::Health => {
            f.ehp = (f.ehp - spend * 30.0).max(0.0);
            return;
        }
        ResourceKind::None => return,
    };
    let k = 0.7 + 0.3 * (income / spend).min(1.0);
    f.damage *= k;
    f.control *= k;
    f.mobility *= k;
    f.protection *= k;
}

/// A champion's own passive (20 §8.1), priced like the rest: what it adds a second at the
/// reference, in the part it adds to. *(start)* shares: a cleave finds a second target half the
/// time, a speed burst is in a fight half the time, a low-health shield is worth three times its
/// average rate (it comes when it matters).
fn passive(def: &ChampionDef, f: &mut Features, ad: f32, ap: f32) {
    use crate::items::Passive;
    let st = def.stats_at(LEVEL);
    let rate = def.attack.attack_speed;
    let ranged = def.attack.bolt_speed > 0.0;
    let attack_dps = f.dps;
    // Abilities cast a second (Q W E), for what follows them.
    let casts: f32 = def.abilities[..3]
        .iter()
        .enumerate()
        .map(|(slot, a)| {
            let rank = max_rank(slot as u8, LEVEL).max(1);
            1.0 / (a.cooldown_at(rank).0 as f32 / crate::time::SUBTICKS_PER_SECOND as f32).max(0.5)
        })
        .sum();
    match def.passive {
        Passive::OnHitMagic { base, ap_ratio } => f.dps += (base + ap_ratio * ap) * rate,
        Passive::ThirdHit { base, bonus_ad } => f.dps += (base + bonus_ad * (ad - st.attack_damage)) * rate / 3.0,
        // Half the casts are followed by an attack in time.
        Passive::Spellblade { base_ad } => f.damage += base_ad * st.attack_damage * casts.min(rate) * 0.5,
        Passive::Cleave { melee, ranged: far, .. } => f.dps += attack_dps * if ranged { far } else { melee } * 0.5,
        Passive::Quicken { speed, ms } => f.speed += speed * (rate * ms as f32 / 1000.0).min(1.0) * 0.5,
        Passive::Sunder { per_stack, stacks, .. } => f.dps += attack_dps * per_stack * stacks as f32 * 0.4,
        Passive::Thorns { base, wounds, .. } => {
            f.damage += base * 0.5;
            f.protection += wounds * 10.0;
        }
        Passive::Rally { shield, cooldown_ms, .. } => {
            f.protection += shield * 3.0 / (cooldown_ms as f32 / 1000.0).max(1.0)
        }
        Passive::Warmth { max_hp, .. } => f.protection += max_hp * st.max_health * 0.3,
        // About one such blow for every other cast.
        // Near a wall about half the time.
        Passive::Bedrock { cut, .. } => f.ehp *= 1.0 + cut * 0.55,
        Passive::Shatter { base, per_level, shield } => {
            let hit = base + per_level * (LEVEL as f32 - 1.0);
            f.damage += hit / 14.0;
            f.protection += hit * shield / 14.0;
        }
        Passive::Trajectory { amp, .. } => f.damage *= 1.0 + amp * 0.5,
        // Somebody else stands close enough half the time, a champion now and then.
        Passive::Ricochet { share, more_at, .. } => {
            f.dps *= 1.0 + share * if more_at > 0 { 0.4 } else { 0.3 };
        }
        Passive::Vantage { bonus, .. } => f.dps *= 1.0 + bonus / 600.0 * 0.5,
        Passive::FromTheDark { base, bonus_ad, .. } => {
            f.damage += (base + bonus_ad * (ad - st.attack_damage)) * casts.min(rate) * 0.3
        }
        Passive::Resonance { base, bonus_ad, .. } => {
            f.dps += (base + bonus_ad * (ad - st.attack_damage)) * casts.min(rate) * 0.7
        }
        Passive::Remains { .. } => f.damage += 6.0,
        Passive::Motes { every_ms, heal, ability_power, most } => {
            let s = (every_ms as f32 / 1000.0).max(1.0);
            f.protection += heal / s;
            f.protection += ability_power * most as f32 * 0.1;
        }
        // *(start)* In hand three fifths of a fight, bare-handed the rest.
        Passive::DeadWeight { max_hp, attack_speed, speed, frail, shield, every_ms, .. } => {
            f.dps += max_hp * st.max_health * rate * 0.6 + attack_dps * attack_speed * 0.4;
            f.speed += speed * 0.4;
            f.ehp -= st.max_health * (st.armor + st.magic_resist) / 200.0 * frail * 0.4;
            f.protection += shield * st.max_health * 0.7 / (every_ms as f32 / 1000.0).max(1.0);
        }
        // Its worth is in the white-hot effects.
        Passive::Furnace { .. } => {}
        _ => {}
    }
}

/// What `def` costs.
pub fn price(def: &ChampionDef) -> Price {
    let f = features(def);
    Price {
        durability: f.ehp * W_EHP,
        attack: f.dps * W_DPS,
        speed: f.speed * W_SPEED,
        damage: f.damage * W_DAMAGE,
        control: f.control * W_CONTROL,
        mobility: f.mobility * W_MOBILITY,
        protection: f.protection * W_PROTECTION,
    }
}

/// The most a champion may cost.
pub fn cap() -> f32 {
    BUDGET * (1.0 + TOLERANCE)
}

/// Over the budget: the points over, else `None`.
pub fn over(def: &ChampionDef) -> Option<f32> {
    let t = price(def).total();
    (t > cap()).then_some(t - BUDGET)
}

/// The official ten's prices (the anchors).
pub fn anchors() -> Vec<(ChampionId, f32)> {
    ChampionId::ALL.iter().map(|c| (*c, price(c.def()).total())).collect()
}

/// Scale the kit's damage, healing and shielding (bases, ratios, rank steps) down by one factor,
/// its cooldowns up by that factor's square root and its health and resistances down a little,
/// until it fits the budget (20 §9.3's Auto-fit): the gentlest step that does, to 1%.
pub fn auto_fit(def: &ChampionDef) -> ChampionDef {
    let mut out = *def;
    if over(def).is_none() {
        return out;
    }
    let mut k = 1.0;
    while k > 0.3 {
        k -= 0.01;
        out = scaled(def, k);
        if over(&out).is_none() {
            break;
        }
    }
    out
}

/// Scale power up or down until `def` costs about `target` points (within one), staying inside
/// the limits every kit keeps (`limits::problems`): the random league's champions all spend the
/// same budget, so what wins among them is what the price misses.
pub fn fit_to(def: &ChampionDef, target: f32) -> ChampionDef {
    let ok = |d: &ChampionDef| crate::limits::problems(d).is_empty();
    let (mut lo, mut hi) = (0.3f32, 1.8f32);
    let mut best = *def;
    for _ in 0..24 {
        let k = (lo + hi) / 2.0;
        let d = scaled(def, k);
        if price(&d).total() > target || !ok(&d) {
            hi = k;
        } else {
            lo = k;
            best = d;
        }
        if hi - lo < 0.002 {
            break;
        }
    }
    best
}

/// `def` with its power scaled by `k` (damage, healing and shields; cooldowns by `1/√k`; the body
/// a little), as Auto-fit scales it: calibration by simulation's step (20 §9.3).
pub fn rescale(def: &ChampionDef, k: f32) -> ChampionDef {
    scaled(def, k)
}

fn scaled(def: &ChampionDef, k: f32) -> ChampionDef {
    let mut out = *def;
    for a in &mut out.abilities {
        a.per_rank.damage *= k;
        for e in a.effects_mut() {
            e.scale(k);
        }
    }
    // Cooldowns lengthen and the body eases a little as power comes down.
    let slower = 1.0 / k.sqrt();
    for a in &mut out.abilities {
        a.cooldown = a.cooldown.scaled_ms(slower);
        a.per_rank.cooldown = a.per_rank.cooldown.scaled_ms(slower);
    }
    let ease = 0.7 + 0.3 * k; // no powf in the sim (03 §17: platform math differs)
    out.stats.attack_damage *= k.sqrt();
    out.stats.max_health *= ease;
    out.stats.armor *= ease;
    out.stats.magic_resist *= ease;
    out.growth.max_health *= ease;
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fit_to_reaches_the_target_from_either_side() {
        // Down to it from above.
        let d = fit_to(crate::classic::wren().def(), 100.0);
        assert!((98.5..=100.0).contains(&price(&d).total()), "{}", price(&d).total());
        // Up toward it from below, as far as the limits allow (Quill's ultimate hits its bounds).
        let before = price(crate::classic::quill().def()).total();
        let d = fit_to(crate::classic::quill().def(), 100.0);
        assert!(price(&d).total() > before + 2.0 && price(&d).total() <= 100.0);
        assert!(crate::limits::problems(&d).is_empty());
    }

    #[test]
    fn a_costly_resource_makes_a_kit_cheaper() {
        use crate::champion::{Resource, ResourceKind};
        let base = *ChampionId::Ember.def();
        let free = price(&base).total();
        let thirsty = Resource { kind: ResourceKind::Mana, max: 200.0, regen: 2.0, costs: [80.0, 90.0, 100.0, 150.0] };
        let easy = Resource { kind: ResourceKind::Mana, max: 600.0, regen: 20.0, costs: [10.0, 10.0, 10.0, 20.0] };
        let p_thirsty = price(&ChampionDef { resource: thirsty, ..base }).total();
        let p_easy = price(&ChampionDef { resource: easy, ..base }).total();
        assert!(p_thirsty < p_easy && p_easy <= free + 1e-3, "{p_thirsty} {p_easy} {free}");
        assert!(p_thirsty > free * 0.7);
    }

    #[test]
    fn a_passive_costs_a_few_points() {
        use crate::items::Passive;
        let base = ChampionDef { passive: Passive::None, ..*ChampionId::Rook.def() };
        let plain = price(&base).total();
        for p in [
            Passive::OnHitMagic { base: 18.0, ap_ratio: 0.2 },
            Passive::ThirdHit { base: 45.0, bonus_ad: 0.4 },
            Passive::Spellblade { base_ad: 0.8 },
            Passive::Cleave { melee: 0.35, ranged: 0.15, radius: 300.0 },
            Passive::Quicken { speed: 25.0, ms: 2000 },
            Passive::Sunder { per_stack: 0.04, stacks: 5, ms: 5000 },
            Passive::Thorns { base: 12.0, bonus_armor: 0.15, wounds: 0.3 },
            Passive::Rally { shield: 120.0, bonus_hp: 0.3, threshold: 0.3, duration_ms: 3000, cooldown_ms: 60_000 },
            Passive::Warmth { max_hp: 0.02, after_ms: 6000 },
        ] {
            let with = price(&ChampionDef { passive: p, ..base }).total();
            assert!((1.0..8.0).contains(&(with - plain)), "{p:?}: {:.1} points", with - plain);
        }
    }

    #[test]
    fn the_official_ten_fit_the_budget() {
        let prices = anchors();
        let mean = prices.iter().map(|p| p.1).sum::<f32>() / prices.len() as f32;
        assert!((mean - BUDGET).abs() < 5.0, "{prices:?}");
        for (c, p) in &prices {
            assert!(*p <= cap(), "{} costs {p:.1}", c.def().name);
            assert!(over(c.def()).is_none());
        }
    }

    #[test]
    fn more_power_costs_more_and_auto_fit_brings_it_back() {
        let mut d = *crate::classic::ember().def();
        let base = price(&d).total();
        if let Effect::Line(s) = &mut d.abilities[0].effect {
            s.damage.base *= 3.0;
            s.radius = 120.0;
        }
        d.abilities[3].cooldown = crate::time::SimDuration(d.abilities[3].cooldown.0 / 2);
        assert!(price(&d).total() > base + 10.0);
        assert!(over(&d).is_some(), "{}", price(&d).total());
        let fitted = auto_fit(&d);
        assert!(over(&fitted).is_none());
        // A wider, slower skillshot lands more often.
        let mut wide = *crate::classic::ember().def();
        if let Effect::Line(s) = &mut wide.abilities[0].effect {
            s.radius = 100.0;
        }
        assert!(hit_chance(&wide.abilities[0]) > hit_chance(&crate::classic::ember().def().abilities[0]));
    }

    #[test]
    #[ignore]
    fn print_the_anchors() {
        for c in ChampionId::ALL {
            let f = features(c.def());
            let p = price(c.def());
            println!(
                "{:8} ehp {:6.0} dps {:5.0} spd {:3.0} dmg {:5.1} cc {:.3} mob {:5.1} prot {:5.1} | dur {:5.1} att {:5.1} spd {:4.1} dmg {:5.1} cc {:5.1} mob {:5.1} prot {:5.1} = {:6.1}",
                c.def().name,
                f.ehp,
                f.dps,
                f.speed,
                f.damage,
                f.control,
                f.mobility,
                f.protection,
                p.durability,
                p.attack,
                p.speed,
                p.damage,
                p.control,
                p.mobility,
                p.protection,
                p.total()
            );
        }
    }
}

/// The class a kit plays as (20 §8.1): bots read it to know where to stand and when to commit
/// (D62), so it should follow the whole kit, not only where its basic attack came from (08 CR7:
/// a tank's kit on a marksman's attack played from the back line). From the price's parts and
/// the attack's reach: protecting kits support (from range an enchanter, close a warden); melee
/// kits hold the front (control and toughness a tank, mobility an assassin or skirmisher, else a
/// bruiser); ranged ones carry from behind (the attack a marksman, long reach artillery, control
/// a battlemage, else a mage).
pub fn infer_class(def: &ChampionDef) -> crate::champion::Class {
    use crate::champion::Class;
    let p = price(def);
    let skills = (p.damage + p.control + p.mobility + p.protection).max(1.0);
    let ranged = def.attack.range > 300.0;
    let reach = def
        .abilities
        .iter()
        .map(|a| match a.effect {
            Effect::Line(s) => s.range,
            Effect::Area(s) => s.range,
            Effect::Beam(s) => s.range,
            _ => 0.0,
        })
        .fold(0.0, f32::max);
    // Heals or shields that reach allies make a support.
    let for_allies = def.abilities.iter().any(|a| match a.effect {
        Effect::Support(s) => s.range > 0.0,
        // Cover from shots, and a way out with a shield at its end.
        Effect::Raise(r) => r.stops_shots,
        Effect::Passage(p) => p.shield > 0.0,
        Effect::Ride(r) => r.shield > 0.0,
        _ => a.has(|r| matches!(r, Rider::Mend { .. })),
    });
    if for_allies && p.protection / skills > 0.2 {
        return if ranged { Class::Enchanter } else { Class::Warden };
    }
    if !ranged {
        if p.control / skills > 0.3 && p.durability > p.damage + p.attack {
            return Class::Tank;
        }
        if p.mobility / skills > 0.2 {
            return if p.damage > p.attack { Class::Assassin } else { Class::Skirmisher };
        }
        return Class::Bruiser;
    }
    if reach >= 1300.0 {
        return Class::Artillery;
    }
    // Whoever raises the fallen stays where they fall.
    if p.control / skills > 0.2 || matches!(def.passive, crate::items::Passive::Remains { .. }) {
        return Class::Battlemage;
    }
    // Hopping from unit to unit happens in the thick of it.
    if def.abilities.iter().any(|a| matches!(a.effect, Effect::Dash(d) if d.hop)) {
        return Class::Skirmisher;
    }
    if p.attack * 1.5 > p.damage {
        return Class::Marksman;
    }
    if p.mobility / skills > 0.08 { Class::Skirmisher } else { Class::Mage }
}

#[cfg(test)]
mod class_tests {
    use super::*;

    #[test]
    fn the_official_ten_are_classed_as_they_are() {
        for c in ChampionId::ALL {
            assert_eq!(infer_class(c.def()), c.def().class, "{c:?}");
        }
    }
}
