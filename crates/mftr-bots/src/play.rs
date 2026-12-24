//! Plays (17 §16): what makes a bot worth playing against. A player with health, spells and a
//! way out takes risks with them, and once in, sees it through; one without gives ground.
//!
//! - **Drive** is how much a bot can afford to risk now, from what it has to spend.
//! - A **stake** is what going for one enemy is worth: the chance it dies against the chance we
//!   do, each weighed by the gold on it.
//! - A **play** is a decision kept: an all-in runs until it's won, lost or clearly turned; a
//!   trade steps up, spends what's ready and steps back.

use crate::agent::{Agent, Ctx};
use crate::aim;
use crate::fight;
use crate::kit;
use crate::micro;
use mftr_sim::ability::Effect;
use mftr_sim::{CommandKind, SimDuration, SimTime, Unit, UnitId, UnitKind, Vec2};

/// A play under way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Play {
    pub kind: PlayKind,
    pub target: UnitId,
    pub since: SimTime,
    pub until: SimTime,
    /// What it looked worth when it started.
    pub stake: Stake,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayKind {
    /// Kill it, turret or no turret, while the stake holds.
    AllIn,
    /// Step up, spend what's ready, step back.
    Trade,
    /// Stepping back after a trade.
    Reset,
}

fn ms(s: f32) -> SimDuration {
    SimDuration::from_millis((s.max(0.0) * 1000.0) as u64)
}

pub fn share(u: &Unit) -> f32 {
    u.state.health / u.stats.max_health.max(1.0)
}

/// How much we can afford to risk now, −1 to 1: health, the spells that win fights, the ones
/// that get us out, levels on whoever's here, how the match is going, the persona's nerve, and
/// (for tiers that read the map) enemies who could be about to show up.
pub fn drive(c: &Ctx) -> f32 {
    let me = c.me;
    let st = &me.state;
    let ready = |slot: u8| me.can_cast(c.now, slot) as u8 as f32;
    let spells = 0.14 * (ready(0) + ready(1) + ready(2)) + 0.3 * ready(3) + 0.16 * ready(4) + 0.08 * ready(5);
    let near = c.b.enemies.iter().filter(|e| e.state.pos.distance(st.pos) < 1500.0);
    let level = near.map(|e| e.state.progress.level).max().unwrap_or(st.progress.level);
    let lead = (st.progress.level as f32 - level as f32).clamp(-2.0, 2.0);
    let momentum = (st.progress.streak as f32).clamp(-2.0, 3.0);
    let mut d = 1.1 * (spells - 0.5) + 0.9 * (share(me) - 0.6) + 0.14 * lead + 0.05 * momentum + 0.5 * c.persona.nerve;
    if c.strategy >= 1 {
        d -= 0.25 * unseen(c, st.pos).min(2.0);
    }
    d.clamp(-1.0, 1.0)
}

/// Enemies out of sight who could plausibly be near `p`: fresh sightings count, old ones fade
/// (they could be anywhere, which is no reason to do nothing).
fn unseen(c: &Ctx, p: Vec2) -> f32 {
    c.memory
        .missing(c.now)
        .map(|(s, reach)| {
            let d = s.pos.distance(p);
            if s.seen_at.0 == 0 || d > reach + 1100.0 {
                return 0.0;
            }
            let since = c.now.secs_since(s.seen_at);
            if d < 1500.0 && since < 4.0 { 0.9 } else { (1500.0 / reach.max(1500.0)).powi(2).max(0.06) }
        })
        .sum()
}

/// What going for one enemy is worth.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stake {
    pub kill: f32,
    pub die: f32,
    /// What it's worth, in kills: what we win, less what we lose.
    pub ev: f32,
}

/// The chance that `damage` over a few seconds gets through `health`.
fn chance(damage: f32, health: f32) -> f32 {
    let r = damage / health.max(1.0);
    1.0 / (1.0 + (-4.0 * (r - 1.0)).exp())
}

/// What `u` deals `t` in `secs` of being in reach: what's ready (at its usual hit rate) and its
/// attacks and spells after. `ready` and `known` as in `fight::power`.
fn output(p: &fight::Power, t: &Unit, secs: f32) -> f32 {
    if secs <= 0.0 {
        return 0.0;
    }
    let (armor, mr) = (t.stats.armor, t.stats.magic_resist);
    // Spells take time to throw: half of what's ready lands in the first second.
    p.burst.against(armor, mr) * (0.25 + 0.25 * secs).min(0.8) + p.dps.against(armor, mr) * secs * 0.7
}

/// Weigh going for `t` now, everyone near counted, from where we stand (`blinked`: as if we had
/// just blinked into reach).
pub fn stake(a: &Agent, c: &Ctx, t: &Unit, blinked: bool) -> Stake {
    let me = c.me;
    let now = c.now;
    let at = t.state.pos;
    let speed = |u: &Unit| u.state.speed_at(now).max(200.0);
    // How long we get to hit it: it runs for its turret, or away.
    let safe =
        c.b.enemy_structures
            .iter()
            .filter(|s| s.kind == UnitKind::Turret)
            .map(|s| s.state.pos.distance(at) - 500.0)
            .fold(f32::MAX, f32::min);
    let under = safe < 0.0;
    let mut window = if under { 4.0 } else { (safe / speed(t)).clamp(1.6, 5.0) };
    window += kit::locked_for(t, now).min(1.5);
    if !micro::escapes_down(a, c, t) {
        window -= 0.7;
    }
    let cc =
        (0..4u8).filter(|s| me.can_cast(now, *s)).filter_map(|s| me.ability_now(s, now)).map(|x| kit::cc_seconds(&x));
    let held = cc.sum::<f32>().min(1.5) * 0.35;
    window += held;
    // Someone losing walks away (measured: with everyone standing to fight assumed, all-ins
    // called at 82% killed 40%). It's in our reach for as long as it takes to leave it, stopping
    // to hit it as we go; one hurt or walking already leaves at once.
    let gone = {
        let toward = (at - me.state.pos).normalize_or_zero();
        let leaving = crate::memory::velocity(t, now).dot(toward) > 80.0;
        if leaving || share(t) < 0.3 { 0.0 } else { 1.0 }
    };
    let mut ours = 0.0;
    let mut mates = 0.0;
    for x in c.b.allies.iter().copied().filter(|x| x.state.alive()) {
        let d = x.state.pos.distance(at);
        let mine = x.id == me.id;
        if !mine && d > 1100.0 {
            continue;
        }
        let p = fight::power(x, now, true, |s| x.can_cast(now, s));
        let reach = x.attack.map_or(150.0, |s| s.range) + t.gameplay_radius;
        // Closing on someone who's leaving takes longer than the distance says; spells and
        // dashes reach farther than attacks do.
        let gap = if mine && blinked { 0.0 } else { (d - reach.max(p.range * 0.75)).max(0.0) };
        let lead = (reach.max(p.range * 0.75) - d).max(0.0);
        let stays = 0.7 + gone + held + lead / (speed(t) * 0.8) + (speed(x) - speed(t)).max(0.0) / 60.0;
        let secs = (window - gap / (speed(x) * 0.75)).min(stays).max(0.0);
        let weight = if mine { 1.0 } else { 0.7 };
        ours += output(&p, t, secs) * weight;
        if !mine && secs > 0.5 {
            mates += 1.0;
        }
    }
    let shield = if t.state.shield_until > now { t.state.shield } else { 0.0 };
    let hp = t.state.health + shield;
    let read = 1.0 + a.read();
    let kill = chance(ours * read, hp);
    // It stops hurting us when it dies.
    let takes = (window * hp / ours.max(1.0)).min(window);
    let mut theirs = 0.0;
    for e in c.b.enemies.iter().copied() {
        let d = e.state.pos.distance(at);
        if e.id != t.id && d > 1000.0 {
            continue;
        }
        let Some(p) = c.b.enemy_power(e.id) else { continue };
        let secs = if e.id == t.id { takes } else { (window - (d - p.range).max(0.0) / speed(e)).max(0.0) };
        theirs += output(p, me, secs);
    }
    for (s, _) in c.memory.missing(now).filter(|(s, _)| s.seen_at.0 != 0) {
        let since = now.secs_since(s.seen_at);
        if s.pos.distance(at) < 1500.0 && since < 5.0 {
            theirs += output(&s.power, me, window * 0.5) * 0.6;
        }
    }
    // Their minions turn on us, and so does a turret.
    let minions: f32 =
        c.b.enemy_minions
            .iter()
            .filter(|m| m.state.pos.distance(at) < 700.0)
            .map(|m| kit::attack_damage(m, me) * m.attack.map_or(0.0, |s| s.attack_speed))
            .sum();
    theirs += minions * takes * 0.7;
    theirs /= 1.0 + 0.6 * mates;
    if let Some(turret) = c.b.enemy_turrets_covering(at, 0.0).next() {
        // Someone has to take its shots, and we have to walk back out.
        theirs += micro::turret_shots(turret, me, takes + 1.2) / (1.0 + 0.8 * mates);
    }
    let barrier = if me.can_cast(now, 5) && matches!(me.ability(5).map(|x| x.effect), Some(Effect::Shield(_))) {
        120.0
    } else {
        0.0
    };
    let my_hp = me.state.health + if me.state.shield_until > now { me.state.shield } else { 0.0 } + barrier;
    let die = chance(theirs / read.max(0.5), my_hp);
    let gold = |u: &Unit| (mftr_sim::lane::bounty(u.state.progress.streak) / 300.0).clamp(0.6, 1.8);
    // Someone with a lot to spend minds dying less.
    let ev = kill * gold(t) - die * gold(me) * (1.0 - 0.35 * a.drive);
    Stake { kill, die, ev }
}

/// Whether a bot may go for `t` at all: in sight, a champion, close enough to matter.
fn candidate(c: &Ctx, t: &Unit, reach: f32) -> bool {
    t.seeming() == UnitKind::Champion && t.targetable() && t.state.pos.distance(c.me.state.pos) < reach
}

/// Look for an all-in: the best stake in reach, if it clears the bar.
pub fn look(a: &mut Agent, c: &Ctx) -> Option<Play> {
    if crate::tier::off("plays") || c.me.champion.is_none() {
        return None;
    }
    let me = c.me;
    let reach = me.attack.map_or(150.0, |s| s.range).max(500.0) + 350.0;
    let blink = me.can_cast(c.now, 4) && a.p.strategy >= 1;
    let mut best: Option<(Stake, UnitId)> = None;
    for t in c.b.enemies.iter().copied().filter(|t| candidate(c, t, reach + 250.0)) {
        if a.p.strategy >= 1 && micro::humans_kill(c, t) {
            continue;
        }
        let dive = c.b.enemy_turrets_covering(t.state.pos, 0.0).next().is_some();
        // A learner doesn't dive; the rest do when it's worth more than it looks.
        if dive && (a.p.strategy == 0 || c.b.secs < 150.0) {
            continue;
        }
        let far = t.state.pos.distance(me.state.pos) > reach;
        let s = stake(a, c, t, far && blink);
        // A teammate already on it is half the decision.
        let joined = c.b.allies.iter().any(|x| x.id != me.id && c.memory.hit(x.id, t.id, 1.2, c.now));
        let d = a.drive;
        let bar = 0.12 - 0.22 * d + if dive { 0.12 } else { 0.0 } - if joined { 0.1 } else { 0.0 };
        let sure = 0.46 - 0.2 * d - if joined { 0.08 } else { 0.0 } + if dive { 0.08 } else { 0.0 };
        if s.ev > bar && s.kill > sure && best.is_none_or(|(v, _)| s.ev > v.ev) {
            best = Some((s, t.id));
        }
    }
    let (stake, target) = best?;
    a.stats.all_ins += 1;
    Some(Play { kind: PlayKind::AllIn, target, since: c.now, until: c.now.plus(ms(7.0)), stake })
}

/// How far to step up (or back) from the usual spot by the wave, along the lane: the one with
/// more to spend takes the space, and makes the other pay for every last hit (17 §16).
pub fn ground(a: &Agent, c: &Ctx, cautious: bool) -> f32 {
    if a.p.strategy < 1 || crate::tier::off("ground") {
        return 0.0;
    }
    let me = c.me;
    let nearest =
        c.b.enemies
            .iter()
            .min_by(|x, y| x.state.pos.distance(me.state.pos).total_cmp(&y.state.pos.distance(me.state.pos)));
    let Some(e) = nearest.filter(|e| e.state.pos.distance(me.state.pos) < 1800.0) else { return 0.0 };
    let edge = a.drive + 0.8 * (share(me) - share(e)) + a.local.clamp(-0.5, 0.5);
    let up = if cautious { 0.0 } else { 380.0 };
    (edge * 450.0).clamp(-250.0, up)
}

/// Whether to step up on the lane's enemy for a short trade. Its openings: it's busy with a
/// last hit, its spells are down, our wave is bigger, it's more hurt than we are, and we've got
/// plenty to spend.
pub fn look_trade(a: &mut Agent, c: &Ctx) -> Option<Play> {
    let me = c.me;
    if a.p.strategy < 1 || c.now < a.next_trade || crate::tier::off("trades") {
        return None;
    }
    let range = me.attack.map_or(150.0, |s| s.range);
    let e =
        c.b.enemies
            .iter()
            .copied()
            .filter(|e| candidate(c, e, range.max(500.0) + 550.0))
            .min_by(|x, y| x.state.pos.distance(me.state.pos).total_cmp(&y.state.pos.distance(me.state.pos)));
    let e = e?;
    if micro::dive_unsafe(c, e) {
        return None;
    }
    if share(me) < 0.42 {
        return None;
    }
    let spells = (0..3u8).filter(|s| me.can_cast(c.now, *s)).count();
    if spells == 0 {
        return None;
    }
    let busy = matches!(e.state.order, mftr_sim::Order::Attack(id) if c.b.unit(id).is_some_and(|u| u.kind == UnitKind::Minion))
        || e.state.cast.is_some();
    let down = (0..3u8).filter(|s| !c.memory.ready(e, *s, c.now, a.p.tracking)).count() as f32;
    let numbers = {
        let n = |v: &[&Unit]| {
            v.iter().filter(|x| x.state.alive() && x.state.pos.distance(e.state.pos) < 1100.0).count() as f32
        };
        n(&c.b.allies) - n(&c.b.enemies)
    };
    // What it gives and takes, each as a share of the health there is to lose: our spells on it
    // against its answer, and its minions, which all turn on whoever hits their champion.
    let minions: f32 =
        c.b.enemy_minions
            .iter()
            .filter(|m| m.state.pos.distance(e.state.pos) < 600.0)
            .map(|m| kit::attack_damage(m, me) * m.attack.map_or(0.0, |s| s.attack_speed))
            .sum();
    let ours = fight::power(me, c.now, true, |s| me.can_cast(c.now, s));
    let gives = output(&ours, e, 1.5) / e.state.health.max(1.0);
    let answer = c.b.enemy_power(e.id).map_or(0.0, |p| output(p, me, if busy { 1.0 } else { 1.5 }));
    let takes = (answer + minions * 2.2) / me.state.health.max(1.0);
    let opening = 1.2 * (gives - takes)
        + 0.06 * busy as u8 as f32
        + 0.04 * down
        + 0.18 * a.drive
        + 0.15 * numbers.clamp(-2.0, 2.0);
    if opening < -0.05 {
        return None;
    }
    // Next one: sooner for the bold, never on a beat.
    let gap = 1.8 + 4.0 * a.rng_f32() - 1.5 * c.persona.nerve;
    a.next_trade = c.now.plus(ms(gap));
    a.stats.trades += 1;
    Some(Play {
        kind: PlayKind::Trade,
        target: e.id,
        since: c.now,
        until: c.now.plus(ms(2.6)),
        stake: Stake::default(),
    })
}

fn is_ult(cmd: &CommandKind) -> bool {
    matches!(cmd, CommandKind::Cast { slot: 3, .. })
}

/// Carry on with the play under way. `None` ends it.
pub fn run(a: &mut Agent, c: &Ctx, p: Play) -> Option<CommandKind> {
    let me = c.me;
    let now = c.now;
    if now >= p.until && p.kind != PlayKind::Trade {
        a.play = None;
        return None;
    }
    if p.kind == PlayKind::Reset {
        // Out of its reach, facing it, ready for the last hit.
        let e = c.b.enemies.iter().copied().find(|e| e.id == p.target);
        let their = e.and_then(|e| e.attack).map_or(150.0, |s| s.range) + 180.0;
        let Some(e) = e else {
            a.play = None;
            return None;
        };
        if e.state.pos.distance(me.state.pos) > their.max(420.0) {
            a.play = None;
            return None;
        }
        let back = (c.k.homes[c.b.team as usize] - me.state.pos).normalize_or_zero();
        let away = (me.state.pos - e.state.pos).normalize_or_zero();
        return a.go(c, me.state.pos + (away + back).normalize_or_zero() * 300.0);
    }
    let Some(t) = c.b.enemies.iter().copied().find(|e| e.id == p.target) else {
        // Out of sight: after it for a moment, if it's alive and we were winning.
        let s = c.memory.enemy(p.target).filter(|s| s.alive);
        if let Some(s) = s
            && p.kind == PlayKind::AllIn
            && now.secs_since(s.seen_at) < 1.6
            && s.pos.distance(me.state.pos) < 900.0
            && share(me) > 0.3
            && c.b.enemy_turrets_covering(s.pos, 0.0).next().is_none()
        {
            return a.go(c, s.pos + s.vel * 1.0);
        }
        a.play = None;
        return None;
    };
    let d = t.state.pos.distance(me.state.pos);
    let range = me.attack.map_or(150.0, |s| s.range) + t.gameplay_radius;
    if p.kind == PlayKind::Trade {
        // Spent, out of time or being out-traded: step back.
        let spent = (0..3u8).all(|s| !me.can_cast(now, s)) && now.secs_since(p.since) > 0.8;
        let hurt = c.memory.damage_on(me.id, 2.5, now) / me.stats.max_health;
        let dealt = c.memory.damage_on(t.id, 2.5, now) / t.stats.max_health;
        // Winning it with something left: stay on them.
        let late = now >= p.until;
        if late && dealt > hurt + 0.04 && now.secs_since(p.since) < 5.5 && share(me) > 0.4 {
            a.play = Some(Play { until: now.plus(ms(1.0)), ..p });
        } else if late || spent || hurt > dealt + 0.1 || micro::dive_unsafe(c, t) {
            a.play = Some(Play { kind: PlayKind::Reset, until: now.plus(ms(1.3)), since: now, ..p });
            return run(a, c, a.play?);
        }
        if share(t) > 0.5
            && let Some(cmd) = crate::hooks::fight(a, c, t).filter(|cmd| !is_ult(cmd) || crate::hooks::thief(c))
        {
            return Some(cmd);
        }
        if let Some(cmd) = micro::cast_best(a, c, t, d < range + 250.0) {
            return Some(cmd);
        }
        return micro::attack(a, c, t, d < range + 450.0).or(Some(CommandKind::Attack(t.id)));
    }
    // All in: until the stake turns. The bar to stay is lower than the bar to go.
    let s = stake(a, c, t, false);
    if s.ev < -0.12 - 0.12 * a.drive.max(0.0) || (s.kill < 0.18 && d > range) {
        a.play = None;
        return None;
    }
    let dive = Ctx { dive: true, ..*c };
    if let Some(cmd) = crate::hooks::fight(a, &dive, t) {
        return Some(cmd);
    }
    if let Some(cmd) = micro::cast_best(a, &dive, t, true) {
        return Some(cmd);
    }
    if let Some(cmd) = micro::close_in(a, &dive, t) {
        return Some(cmd);
    }
    // The Blink spell to land a kill that would get away.
    if d > range + 90.0
        && d < range + 380.0
        && a.p.strategy >= 1
        && me.can_cast(now, 4)
        && let Some(Effect::Blink(b)) = me.ability(4).map(|x| x.effect)
    {
        let sure = stake(a, c, t, true);
        let leaving = {
            let v = crate::memory::velocity(t, now);
            v.dot((t.state.pos - me.state.pos).normalize_or_zero()) > 60.0
        };
        if leaving && sure.kill > 0.78 - 0.12 * a.drive && sure.ev > s.ev + 0.15 {
            let to = aim::predict(t, now, 0.25, 1.0);
            let dir = (to - me.state.pos).normalize_or_zero();
            let at = me.state.pos + dir * (d - range * 0.6).clamp(120.0, b.range);
            if c.b.world.map().walkable(at, 40.0) {
                a.stats.blink_ins += 1;
                return Some(micro::cast(4, at));
            }
        }
    }
    micro::attack(a, &dive, t, true).or(Some(CommandKind::Attack(t.id)))
}
