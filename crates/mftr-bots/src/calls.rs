//! Calls (17 §17): what a human's ping *means*, worked out from what's going on where it points,
//! read again every second, and over when what it was about is over.
//!
//! A ping is a point and a word. "Assist" next to a duel means *this fight*, and a fight moves;
//! next to a turret with a wave at it, it means *this turret*. So a call keeps a goal, not a
//! place: it follows the fight, the target or the pinger, brings as many as the goal needs and
//! can get there in time, and lets them go as soon as there's nothing left to do.

use crate::board::Board;
use crate::coach::{Member, Task};
use crate::fight;
use crate::knowledge::Knowledge;
use crate::memory::{CampState, Memory};
use mftr_sim::ping::{Ping, PingKind};
use mftr_sim::{PlayerId, SimDuration, SimTime, Team, Unit, UnitId, UnitKind, Vec2};

/// Walking speed assumed for arrival times (u/s).
const WALK: f32 = 345.0;
/// A call nobody finished is dropped after this long (s).
const LONGEST: f32 = 45.0;

/// What a call is about.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Goal {
    /// A fight: the enemies around it, one of them in particular if named.
    Fight { target: Option<UnitId> },
    /// Take a structure.
    Siege { lane: usize, structure: UnitId },
    /// Hold a structure while it's under threat.
    Defend { lane: usize },
    /// Take a camp.
    Camp { camp: usize },
    /// Be with the pinger (or at the point), ready.
    Gather,
    /// Get out of there.
    Avoid,
}

/// A bot answering a call.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Responder {
    player: PlayerId,
    arrived: bool,
}

/// A human's ping, being acted on.
#[derive(Clone, Debug, PartialEq)]
pub struct Call {
    pub ping: Ping,
    pub heard: SimTime,
    pub goal: Goal,
    /// Where it is now (it moves with what it's about).
    pub at: Vec2,
    responders: Vec<Responder>,
    /// Bots answer by this instant or not at all (later, it's an old ping).
    enlist_until: SimTime,
    /// Since when nothing has been going on there.
    quiet: Option<SimTime>,
    refused: bool,
    over: bool,
}

/// What a call wants said on the team's channel.
pub enum Say {
    /// This bot is coming.
    Coming(PlayerId, Vec2),
    /// Not worth it: too many of them, or nobody can make it.
    No(Vec2),
}

pub fn seconds(s: f32) -> SimDuration {
    SimDuration::from_millis((s.max(0.0) * 1000.0) as u64)
}

/// Someone of ours and an enemy champion are fighting near `p`, going by the last few seconds.
pub fn fighting_near(b: &Board, memory: &Memory, p: Vec2, r: f32) -> bool {
    let champion = |id: UnitId| b.unit(id).filter(|u| u.kind == UnitKind::Champion);
    memory.damage.iter().any(|(src, dst, _, at)| {
        b.now.secs_since(*at) < 2.0
            && match (champion(*src), champion(*dst)) {
                (Some(x), Some(y)) => x.team != y.team && (x.state.pos.distance(p) < r || y.state.pos.distance(p) < r),
                _ => false,
            }
    })
}

/// The middle of the enemy champions in sight within `r` of `p`.
pub fn enemies_center(b: &Board, p: Vec2, r: f32) -> Option<Vec2> {
    let near: Vec<Vec2> = b.enemies.iter().map(|e| e.state.pos).filter(|x| x.distance(p) < r).collect();
    (!near.is_empty()).then(|| near.iter().fold(Vec2::ZERO, |s, x| s + *x) * (1.0 / near.len() as f32))
}

impl Call {
    pub fn new(ping: Ping, now: SimTime) -> Call {
        Call {
            ping,
            heard: now,
            goal: if ping.kind == PingKind::Danger { Goal::Avoid } else { Goal::Gather },
            at: ping.at,
            responders: Vec::new(),
            enlist_until: now.plus(seconds(6.0)),
            quiet: None,
            refused: false,
            over: false,
        }
    }

    pub fn over(&self) -> bool {
        self.over
    }

    /// The pinger's champion, if it's alive.
    fn caller<'w>(&self, b: &Board<'w>) -> Option<&'w Unit> {
        self.ping.from.and_then(|id| b.unit(id)).filter(|u| u.state.alive())
    }

    /// What the call is about, now.
    fn read(&mut self, b: &Board, memory: &Memory, k: &Knowledge, team: Team) {
        let caller = self.caller(b);
        // It moves with the pinger if they called from where they stand (or are on their way).
        let with_caller = matches!(self.ping.kind, PingKind::Assist | PingKind::Group | PingKind::OnMyWay);
        if with_caller
            && let Some(u) = caller
            && (u.state.pos.distance(self.at) < 1600.0 || self.ping.kind == PingKind::Assist)
        {
            self.at = u.state.pos;
        }
        let lane = |p: Vec2| k.nearest_lane(p).map_or(0, |(l, _)| l);
        // Named: a unit it's on.
        let named = self.ping.target.and_then(|id| b.unit(id));
        if let Some(t) = named {
            if t.kind == UnitKind::Champion && t.team != team {
                let seen = b.enemies.iter().any(|e| e.id == t.id);
                if seen {
                    self.at = t.state.pos;
                }
                self.goal = Goal::Fight { target: Some(t.id) };
                return;
            }
            if t.kind.is_structure() {
                self.at = t.state.pos;
                self.goal = if t.team == team {
                    Goal::Defend { lane: lane(t.state.pos) }
                } else {
                    Goal::Siege { lane: lane(t.state.pos), structure: t.id }
                };
                return;
            }
        }
        if self.ping.kind == PingKind::Danger {
            self.goal = Goal::Avoid;
            return;
        }
        if self.ping.kind == PingKind::Defend {
            self.goal = Goal::Defend { lane: lane(self.at) };
            return;
        }
        // A fight there, or enemies where we're told to attack or help.
        let hot = fighting_near(b, memory, self.at, 1500.0);
        let center = enemies_center(b, self.at, 1700.0);
        if hot || (center.is_some() && matches!(self.ping.kind, PingKind::Attack | PingKind::Assist)) {
            if !with_caller && let Some(c) = center {
                self.at = c;
            }
            self.goal = Goal::Fight { target: None };
            return;
        }
        // Nobody to fight: a structure to hit, a camp to take, else be there.
        if self.ping.kind != PingKind::OnMyWay {
            let structure = b
                .enemy_structures
                .iter()
                .filter(|t| t.targetable() && t.kind != UnitKind::Relic && t.state.pos.distance(self.at) < 1000.0)
                .min_by(|x, y| x.state.pos.distance(self.at).total_cmp(&y.state.pos.distance(self.at)));
            if let Some(t) = structure {
                self.goal = Goal::Siege { lane: lane(t.state.pos), structure: t.id };
                return;
            }
            let camp = k.camps.iter().position(|c| c.pos.distance(self.at) < 700.0);
            if let Some(camp) = camp
                && !matches!(memory.camps.get(camp).map(|c| c.0), Some(CampState::DownUntil(_) | CampState::DownBy(_)))
            {
                self.goal = Goal::Camp { camp };
                return;
            }
        }
        self.goal = Goal::Gather;
    }

    /// Whether there's something to do there now.
    fn live(&self, b: &Board, memory: &Memory) -> bool {
        match self.goal {
            Goal::Fight { target } => match target {
                Some(id) => {
                    b.enemies.iter().any(|e| e.id == id)
                        || memory.enemy(id).is_some_and(|s| s.alive && b.now.secs_since(s.seen_at) < 3.0)
                }
                // Blows traded, or one of them on top of us: an enemy waiting at its turret
                // isn't a fight.
                None => fighting_near(b, memory, self.at, 1500.0) || enemies_center(b, self.at, 800.0).is_some(),
            },
            Goal::Siege { structure, .. } => b.unit(structure).is_some_and(|t| t.state.alive()),
            Goal::Defend { .. } => {
                enemies_center(b, self.at, 2200.0).is_some()
                    || b.enemy_minions.iter().filter(|m| m.state.pos.distance(self.at) < 1400.0).count() >= 2
            }
            Goal::Camp { camp } => matches!(memory.camps.get(camp).map(|c| c.0), Some(CampState::Up)),
            Goal::Gather | Goal::Avoid => false,
        }
    }

    /// How long bots stay once there and nothing's going on (s).
    fn patience(&self) -> f32 {
        match self.goal {
            Goal::Gather if self.ping.kind == PingKind::Group => 7.0,
            Goal::Gather => 3.5,
            Goal::Defend { .. } => 3.0,
            _ => 2.0,
        }
    }

    /// Think about the call again: what it's about, who comes, whether it's over.
    pub fn update(
        &mut self,
        b: &Board,
        memory: &Memory,
        k: &Knowledge,
        members: &[Member],
        taken: &[PlayerId],
        out: &mut Vec<(PlayerId, Task)>,
    ) -> Vec<Say> {
        let now = b.now;
        let mut say = Vec::new();
        let age = now.secs_since(self.heard);
        if age > LONGEST || (self.goal == Goal::Avoid && age > 4.0) {
            self.over = true;
            return say;
        }
        let named_dead =
            matches!(self.goal, Goal::Fight { target: Some(id) } if b.unit(id).is_none_or(|u| !u.state.alive()));
        let named_fell =
            matches!(self.goal, Goal::Siege { structure, .. } if b.unit(structure).is_none_or(|u| !u.state.alive()));
        if named_dead || named_fell {
            self.over = true;
            return say;
        }
        self.read(b, memory, k, b.team);
        if self.goal == Goal::Avoid {
            for m in members.iter().filter(|m| m.bot) {
                if b.unit(m.unit).is_some_and(|u| u.state.alive() && u.state.pos.distance(self.at) < 1800.0) {
                    out.push((m.player, Task::Avoid { at: self.at }));
                }
            }
            return say;
        }
        let live = self.live(b, memory);
        // Who's there, and whether it's gone quiet.
        self.responders.retain_mut(|r| {
            let Some(u) =
                members.iter().find(|m| m.player == r.player).and_then(|m| b.unit(m.unit)).filter(|u| u.state.alive())
            else {
                return false;
            };
            r.arrived |= u.state.pos.distance(self.at) < 900.0;
            true
        });
        let arrived = self.responders.iter().filter(|r| r.arrived).count();
        let everyone = arrived == self.responders.len();
        if live || arrived == 0 || (matches!(self.goal, Goal::Gather) && !everyone && age < 18.0) {
            self.quiet = None;
        } else if self.quiet.is_none() {
            self.quiet = Some(now);
        }
        if self.quiet.is_some_and(|q| now.secs_since(q) > self.patience()) {
            self.over = true;
            return say;
        }
        // A fight that ended before anyone got there isn't worth the walk.
        if arrived == 0 && !live && matches!(self.goal, Goal::Fight { .. } | Goal::Defend { .. }) && age > 5.0 {
            self.over = true;
            return say;
        }
        self.enlist(b, memory, k, members, taken, &mut say);
        if self.responders.is_empty() && now > self.enlist_until {
            self.over = true;
            return say;
        }
        for r in &self.responders {
            let task = match self.goal {
                Goal::Siege { lane, .. } => Task::Siege { lane },
                Goal::Defend { lane } => Task::Defend { lane, at: self.at },
                Goal::Camp { camp } => Task::Objective { camp },
                _ => Task::Join {
                    at: self.at,
                    ally: self.ping.from,
                    target: match self.goal {
                        Goal::Fight { target } => target,
                        _ => None,
                    },
                },
            };
            out.push((r.player, task));
        }
        say
    }

    /// Bring as many as the goal needs, the soonest there first: enough to win a fight and no
    /// more, nobody who'd arrive after it's over or is busy with a fight of their own.
    fn enlist(
        &mut self,
        b: &Board,
        memory: &Memory,
        k: &Knowledge,
        members: &[Member],
        taken: &[PlayerId],
        say: &mut Vec<Say>,
    ) {
        let now = b.now;
        let fight = matches!(self.goal, Goal::Fight { .. });
        let (longest, most) = match (self.goal, self.ping.kind) {
            (Goal::Fight { .. }, PingKind::Assist) => (11.0, 3),
            (Goal::Fight { .. }, _) => (14.0, 4),
            (Goal::Siege { .. }, _) => (18.0, 3),
            (Goal::Defend { .. }, _) => (20.0, 4),
            (Goal::Camp { .. }, _) => (14.0, 2),
            (_, PingKind::Group) => (30.0, 5),
            _ => (12.0, 2),
        };
        let (mut us, them) = b.engagement(self.at, 1500.0, Some(memory));
        let enemies = b.enemies.iter().filter(|e| e.state.pos.distance(self.at) < 1700.0).count();
        for r in self.responders.iter().filter(|r| !r.arrived) {
            if let Some(u) = members.iter().find(|m| m.player == r.player).and_then(|m| b.unit(m.unit))
                && u.state.pos.distance(self.at) > 1500.0
            {
                us.add(&fight::power(u, now, true, |s| u.can_cast(now, s)), 1.0);
            }
        }
        if now > self.enlist_until {
            // Those on their way turn around when it's hopeless.
            if fight && fight::outcome(&us, &them) < -0.6 {
                self.responders.retain(|r| r.arrived);
            }
            return;
        }
        let mut near: Vec<(f32, &Member, &Unit)> = members
            .iter()
            .filter(|m| m.bot && m.strategy >= 1 && Some(m.unit) != self.ping.from)
            .filter(|m| !taken.contains(&m.player) && !self.responders.iter().any(|r| r.player == m.player))
            .filter_map(|m| {
                let u = b.unit(m.unit).filter(|u| u.state.alive())?;
                let eta = k.travel(u.state.pos, self.at) / WALK;
                let healthy = u.state.health > u.stats.max_health * 0.35;
                let busy = eta > 4.0 && fighting_near(b, memory, u.state.pos, 700.0);
                (eta < longest && healthy && !busy).then_some((eta, m, u))
            })
            .collect();
        near.sort_by(|x, y| x.0.total_cmp(&y.0).then(x.1.player.cmp(&y.1.player)));
        let enough = |us: &fight::Side, n: usize| match self.goal {
            Goal::Fight { .. } => n >= 1 && fight::outcome(us, &them) > 0.4,
            Goal::Defend { .. } => n > enemies,
            Goal::Siege { .. } => n >= 2,
            Goal::Camp { .. } => n >= 1,
            _ => false,
        };
        let mut coming: Vec<PlayerId> = Vec::new();
        for (_, m, u) in &near {
            let n = self.responders.len() + coming.len();
            if n >= most || enough(&us, n) {
                break;
            }
            if u.state.pos.distance(self.at) > 1500.0 {
                us.add(&fight::power(u, now, true, |s| u.can_cast(now, s)), 1.0);
            }
            coming.push(m.player);
        }
        if fight && fight::outcome(&us, &them) < -0.4 {
            // Hopeless with everyone who could come: say so, rather than feed or ignore it.
            if !self.refused && self.responders.is_empty() {
                self.refused = true;
                say.push(Say::No(self.at));
            }
            return;
        }
        for player in coming {
            if self.responders.len() < 2 {
                say.push(Say::Coming(player, self.at));
            }
            self.responders.push(Responder { player, arrived: false });
        }
    }

    /// The bots answering it.
    pub fn players(&self) -> impl Iterator<Item = PlayerId> + '_ {
        self.responders.iter().map(|r| r.player)
    }
}

/// Fights to join without being asked (17 §17): a teammate trading blows with an enemy champion,
/// and bots who'd get there in time to change it. One entry a bot.
pub fn collapses(
    b: &Board,
    memory: &Memory,
    k: &Knowledge,
    members: &[Member],
    taken: &[PlayerId],
    laning: bool,
) -> Vec<(PlayerId, Task)> {
    let now = b.now;
    let mut out: Vec<(PlayerId, Task)> = Vec::new();
    // Each teammate in a fight; fights close together are one.
    let mut fights: Vec<(Vec2, UnitId)> = Vec::new();
    for a in b.allies.iter().filter(|a| a.state.alive()) {
        let enemy = b.enemies.iter().find(|e| memory.hit(e.id, a.id, 1.8, now) || memory.hit(a.id, e.id, 1.8, now));
        if let Some(e) = enemy
            && !fights.iter().any(|(p, _)| p.distance(e.state.pos) < 1500.0)
        {
            fights.push((e.state.pos, a.id));
        }
    }
    for (at, ally) in fights {
        let (mut us, them) = b.engagement(at, 1300.0, Some(memory));
        let before = fight::outcome(&us, &them);
        let mut near: Vec<(f32, &Member, &Unit)> = members
            .iter()
            .filter(|m| m.bot && m.strategy >= 1 && !taken.contains(&m.player))
            .filter(|m| !out.iter().any(|(p, _)| *p == m.player))
            .filter_map(|m| {
                let u = b.unit(m.unit).filter(|u| u.state.alive())?;
                if u.state.pos.distance(at) < 1300.0 {
                    return None; // in it already
                }
                let eta = k.travel(u.state.pos, at) / WALK;
                let longest = if laning { 5.0 } else { 7.0 } + m.strategy as f32 + 1.5 * m.nerve;
                let fit = u.state.health > u.stats.max_health * 0.45 && !fighting_near(b, memory, u.state.pos, 700.0);
                (eta < longest && fit).then_some((eta, m, u))
            })
            .collect();
        near.sort_by(|x, y| x.0.total_cmp(&y.0).then(x.1.player.cmp(&y.1.player)));
        let mut joining = Vec::new();
        for (_, m, u) in near {
            if fight::outcome(&us, &them) > 0.45 {
                break;
            }
            us.add(&fight::power(u, now, true, |s| u.can_cast(now, s)), 0.85);
            joining.push(m.player);
        }
        let after = fight::outcome(&us, &them);
        if after > -0.05 && after > before + 0.08 {
            out.extend(joining.into_iter().map(|p| (p, Task::Join { at, ally: Some(ally), target: None })));
        }
    }
    out
}
