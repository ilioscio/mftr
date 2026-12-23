//! The team's coach (17 §6): once a second it reads the map (the phase, each lane, who's where,
//! who's dead, what humans asked for) and gives each of its bots a task. The bots then weigh
//! that task against what's in front of them.

use crate::board::Board;
use crate::calls::{self, Call, Say};
use crate::fight;
use crate::kit::{Archetype, Role, assign_roles};
use crate::knowledge::Knowledge;
use crate::memory::{CampState, Memory};
use mftr_sim::jungle::CampKind;
use mftr_sim::ping::{Ping, PingKind};
use mftr_sim::rng::Pcg32;
use mftr_sim::{ChampionId, PlayerId, SimDuration, SimTime, Team, Tick, Unit, UnitId, UnitKind, Vec2};

/// What the coach wants a bot to do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Task {
    /// Farm and hold a lane.
    Lane(usize),
    /// Clear our camps.
    Jungle,
    /// Catch an enemy laner with this lane's ally.
    Gank { lane: usize, target: UnitId },
    /// Push this lane's next structure with the team.
    Siege { lane: usize },
    /// Protect a structure under threat.
    Defend { lane: usize, at: Vec2 },
    /// Gather and fight around a point.
    Group { at: Vec2 },
    /// The team goes in together: fight around this point (the enemies' center), chasing.
    Engage { at: Vec2 },
    /// Take a camp (buffs, contested camps).
    Objective { camp: usize },
    /// Stand at a point until something comes (Horde's line, a regroup).
    Hold { at: Vec2 },
    /// Be in the fight around `at`, where `ally` is, with `target` in mind (17 §17): a human's
    /// call, or a teammate's fight close enough to turn.
    Join { at: Vec2, ally: Option<UnitId>, target: Option<UnitId> },
    /// Get away from a point (a human's danger call).
    Avoid { at: Vec2 },
}

/// What kind of match the coach is running.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Several lanes and a jungle (Crossroads).
    Classic,
    /// One lane, no jungle (The Bridge).
    Aram,
    /// Defend against the horde.
    Horde,
    /// No lanes (sandboxes): fight what's near.
    Open,
}

/// A team member as the coach sees it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Member {
    pub player: PlayerId,
    pub unit: UnitId,
    pub champion: ChampionId,
    /// Played by a bot (else a human).
    pub bot: bool,
    /// The bot's strategic reach (`Params::strategy`) and ping habit.
    pub strategy: u8,
    pub pings: f32,
    /// The bot's persona's risk appetite (17 §13; 0 for humans).
    pub nerve: f32,
}

pub struct Coach {
    pub team: Team,
    pub mode: Mode,
    roles: Vec<(PlayerId, Role)>,
    human_roles: Vec<(PlayerId, Role)>,
    tasks: Vec<(PlayerId, Task)>,
    next_at: u32,
    /// Ward spots that matter now.
    pub wards: Vec<Vec2>,
    /// Places to play safe around (an "enemy missing" call), until when.
    pub cautions: Vec<(Vec2, SimTime)>,
    /// Humans' pings being acted on (17 §17).
    calls: Vec<Call>,
    /// Pings the team's bots send (taken by the server each tick).
    pub out: Vec<Ping>,
    last_ping: SimTime,
    bot_pinged: Vec<(PlayerId, SimTime)>,
    announced: Vec<(PlayerId, Task)>,
    rng: Pcg32,
    /// The lane the team pushes together in the mid game, and since when.
    focus: Option<(usize, SimTime)>,
    /// The team's last call to go in, and when.
    engaged: Option<(Vec2, SimTime)>,
    /// Recent bot calls (kind, where, when), so none repeats.
    recent: Vec<(PingKind, Vec2, SimTime)>,
    /// Bots on their way to a teammate's fight, until when (17 §17).
    joining: Vec<(PlayerId, Task, SimTime)>,
    /// The gank under way, seen through until it's off (17 §17), and when the next may start.
    gank: Option<Gank>,
    next_gank: SimTime,
    /// Tasks held for a while once given (defenses), until when.
    sticky: Vec<(PlayerId, Task, SimTime)>,
}

/// One of our structures under threat, and how many should come.
struct Threatened {
    lane: usize,
    at: Vec2,
    tier: u8,
    threat: usize,
    needed: usize,
    urgency: f32,
}

/// A gank being carried out.
#[derive(Clone, Copy)]
struct Gank {
    lead: PlayerId,
    lane: usize,
    target: UnitId,
    until: SimTime,
}

/// How often the coach thinks (ticks).
const EVERY: u32 = 30;

impl Coach {
    pub fn new(team: Team, mode: Mode, seed: u64) -> Self {
        Coach {
            team,
            mode,
            roles: Vec::new(),
            human_roles: Vec::new(),
            tasks: Vec::new(),
            next_at: 0,
            wards: Vec::new(),
            cautions: Vec::new(),
            calls: Vec::new(),
            out: Vec::new(),
            last_ping: SimTime(0),
            bot_pinged: Vec::new(),
            announced: Vec::new(),
            rng: Pcg32::new(seed ^ 0x0063_6f61_6368, team as u64),
            focus: None,
            engaged: None,
            recent: Vec::new(),
            joining: Vec::new(),
            gank: None,
            next_gank: SimTime(0),
            sticky: Vec::new(),
        }
    }

    /// The task for `player` (Hold at home before the coach has thought).
    pub fn task(&self, player: PlayerId) -> Option<Task> {
        self.tasks.iter().find(|(p, _)| *p == player).map(|(_, t)| *t)
    }

    pub fn role(&self, player: PlayerId) -> Option<Role> {
        self.roles.iter().find(|(p, _)| *p == player).map(|(_, r)| *r)
    }

    /// A human teammate pinged.
    pub fn hear(&mut self, ping: Ping, now: SimTime) {
        // Another ping from the same person about the same thing replaces the last one.
        self.calls
            .retain(|c| c.ping.from != ping.from || (c.at.distance(ping.at) > 2500.0 && c.ping.kind != ping.kind));
        if !matches!(ping.kind, PingKind::Missing | PingKind::Alert) {
            self.calls.push(Call::new(ping, now));
            // Bots that hear a call answer it, not up to a second later.
            self.next_at = 0;
        }
        if ping.kind == PingKind::Missing || ping.kind == PingKind::Danger {
            self.cautions.push((ping.at, now.plus(mftr_sim::SimDuration::from_millis(10_000))));
        }
    }

    /// Whether it's time to think (staggered between teams).
    pub fn due(&self, k: Tick) -> bool {
        k.0 >= self.next_at
    }

    /// Think: reassign every bot's task.
    pub fn update(&mut self, b: &Board, memory: &Memory, knowledge: &Knowledge, members: &[Member], k: Tick) {
        self.next_at = k.0 + EVERY;
        let now = b.now;
        self.cautions.retain(|(_, until)| *until > now);
        let strategy = members.iter().filter(|m| m.bot).map(|m| m.strategy).max().unwrap_or(0);
        let mut tasks: Vec<(PlayerId, Task)> = match self.mode {
            Mode::Classic => self.classic(b, memory, knowledge, members, strategy),
            Mode::Aram => self.aram(b, memory, knowledge, members, strategy),
            Mode::Horde => self.horde(b, knowledge, members),
            Mode::Open => members.iter().map(|m| (m.player, Task::Group { at: b.world.map().size * 0.5 })).collect(),
        };
        // A defense, once given, holds a few seconds over a bot's ordinary task (no flapping
        // between the camp and the turret every second).
        for (player, task) in tasks.iter_mut() {
            if let Some((_, held, until)) = self.sticky.iter().find(|(p, ..)| p == player)
                && *until > now
                && matches!(task, Task::Lane(_) | Task::Jungle | Task::Group { .. })
            {
                *task = *held;
            }
        }
        self.sticky.retain(|(_, _, until)| *until > now);
        for (player, task) in &tasks {
            if matches!(task, Task::Defend { .. }) && !self.sticky.iter().any(|(p, ..)| p == player) {
                self.sticky.push((*player, *task, now.plus(mftr_sim::SimDuration::from_millis(8000))));
            }
        }
        let called = self.answer_pings(b, memory, knowledge, members, &mut tasks);
        if self.mode == Mode::Classic {
            self.collapse(b, memory, knowledge, members, &called, &mut tasks);
        }
        self.announce(b, memory, knowledge, members, &tasks);
        self.wards = self.ward_spots(b, knowledge, members);
        self.tasks = tasks;
    }

    fn unit<'w>(b: &Board<'w>, m: &Member) -> Option<&'w Unit> {
        b.unit(m.unit)
    }

    /// Roles (Classic): humans keep the lane they went to; bots take the best fit of the rest.
    fn assign(&mut self, b: &Board, knowledge: &Knowledge, members: &[Member]) {
        // Humans' roles, from where they play once the lanes have settled.
        if b.secs > 75.0 {
            for m in members.iter().filter(|m| !m.bot) {
                let Some(u) = Self::unit(b, m).filter(|u| u.state.alive()) else { continue };
                let role = match knowledge.nearest_lane(u.state.pos) {
                    Some((lane, d)) if d < 1400.0 => match lane {
                        0 => Role::Top,
                        1 => Role::Mid,
                        _ => {
                            let carry = !Archetype::of(m.champion).support();
                            if carry { Role::Bottom } else { Role::Support }
                        }
                    },
                    _ => Role::Jungle,
                };
                match self.human_roles.iter_mut().find(|(p, _)| *p == m.player) {
                    Some(r) => r.1 = role,
                    None => self.human_roles.push((m.player, role)),
                }
            }
        }
        let champions: Vec<ChampionId> = members.iter().map(|m| m.champion).collect();
        let mut fixed: Vec<Option<Role>> =
            members.iter().map(|m| self.human_roles.iter().find(|(p, _)| *p == m.player).map(|(_, r)| *r)).collect();
        // Two humans claiming one role: the second floats.
        for i in 0..fixed.len() {
            if fixed[i].is_some() && fixed[..i].contains(&fixed[i]) {
                fixed[i] = None;
            }
        }
        // Keep bots' roles stable once given, unless a human took one.
        for (i, m) in members.iter().enumerate() {
            if m.bot
                && let Some(r) = self.role(m.player)
                && !fixed.contains(&Some(r))
            {
                fixed[i] = Some(r);
            }
        }
        let roles = assign_roles(&champions, &fixed);
        self.roles = members.iter().zip(roles).map(|(m, r)| (m.player, r)).collect();
    }

    fn classic(
        &mut self,
        b: &Board,
        memory: &Memory,
        knowledge: &Knowledge,
        members: &[Member],
        strategy: u8,
    ) -> Vec<(PlayerId, Task)> {
        self.assign(b, knowledge, members);
        let now = b.now;
        let lanes = knowledge.lanes.len();
        let lane_of = |r: Role| r.lane().map(|l| l.min(lanes.saturating_sub(1)));
        let mut tasks: Vec<(PlayerId, Task)> = members
            .iter()
            .filter(|m| m.bot)
            .map(|m| {
                let role = self.role(m.player).unwrap_or(Role::Mid);
                (m.player, lane_of(role).map_or(Task::Jungle, Task::Lane))
            })
            .collect();
        let alive = |m: &Member| Self::unit(b, m).is_some_and(|u| u.state.alive());
        let home = knowledge.homes[self.team as usize];
        let pos = |m: &Member| Self::unit(b, m).map_or(home, |u| u.state.pos);
        let hp = |m: &Member| Self::unit(b, m).map_or(0.0, |u| u.state.health / u.stats.max_health.max(1.0));
        let set = |tasks: &mut Vec<(PlayerId, Task)>, p: PlayerId, t: Task| {
            if let Some(e) = tasks.iter_mut().find(|(q, _)| *q == p) {
                e.1 = t;
            }
        };
        let roles = self.roles.clone();
        let role_of = |p: PlayerId| roles.iter().find(|(q, _)| *q == p).map(|(_, r)| *r);
        let is_jungler = |p: PlayerId| role_of(p) == Some(Role::Jungle);
        let outer_down =
            b.world.units().iter().filter(|u| u.kind == UnitKind::Turret && u.tier == 1 && !u.state.alive()).count();
        let mid_game = b.secs > 14.0 * 60.0 || outer_down >= 2;
        let late = b.secs > 26.0 * 60.0;

        // Mid game: the team groups in one lane and pushes with its wave; a split pusher may
        // take another.
        if mid_game && strategy >= 1 {
            let focus = self.focus_lane(b, knowledge, now);
            let mut splitter = None;
            if strategy >= 2 && !late {
                splitter = members
                    .iter()
                    .filter(|m| m.bot && alive(m) && hp(m) > 0.6 && !is_jungler(m.player))
                    .filter(|m| matches!(Archetype::of(m.champion), Archetype::Bruiser | Archetype::Assassin))
                    // A split pays while no two of them can fall on the one doing it.
                    .filter(|m| memory.danger(pos(m), 2200.0, now) < 1.3)
                    .map(|m| m.player)
                    .next();
            }
            let front = self.lane_front(b, knowledge, focus);
            let engage = self
                .engage_call(b, memory, members, front, strategy)
                .map(|at| (at, 3600.0))
                .or_else(|| self.pick_call(b, memory, knowledge, members, strategy).map(|at| (at, 2300.0)));
            // Whoever's in reach goes in, a split pusher too.
            let joins = |m: &Member| engage.filter(|(at, r)| alive(m) && pos(m).distance(*at) < *r).map(|(at, _)| at);
            // Side waves nobody's catching: whoever's nearest and least needed takes one, so the
            // team doesn't stand in one lane while the others push in.
            let catcher = (strategy >= 1 && !crate::tier::off("catch") && engage.is_none())
                .then(|| self.catch_wave(b, memory, knowledge, members, focus, splitter))
                .flatten();
            let at = front;
            for m in members.iter().filter(|m| m.bot) {
                if Some(m.player) == splitter && joins(m).is_none() {
                    let side = (0..lanes).filter(|l| *l != focus).max_by(|a, c| {
                        let w = |l: usize| b.lanes[l].our_count as f32 - b.lanes[l].their_count as f32;
                        w(*a).total_cmp(&w(*c))
                    });
                    if let Some(l) = side {
                        set(&mut tasks, m.player, Task::Siege { lane: l });
                    }
                    continue;
                }
                if let Some((who, lane)) = catcher
                    && who == m.player
                {
                    set(&mut tasks, m.player, Task::Lane(lane));
                    continue;
                }
                if is_jungler(m.player) && !late && joins(m).is_none() {
                    continue;
                }
                let near_structure = b.lanes[focus]
                    .their_target
                    .and_then(|id| b.unit(id))
                    .is_some_and(|t| b.lanes[focus].ours.is_some_and(|(_, p)| p.distance(t.state.pos) < 1500.0));
                let t = match joins(m) {
                    Some(at) => Task::Engage { at },
                    None if near_structure => Task::Siege { lane: focus },
                    None => Task::Group { at },
                };
                set(&mut tasks, m.player, t);
            }
        }

        // A numbers advantage: enemies dead long enough to push a structure.
        let dead: Vec<f32> = memory
            .enemies
            .iter()
            .filter(|s| !s.alive)
            .filter_map(|s| s.respawn_at.map(|t| t.secs_since(now)))
            .filter(|left| *left > 12.0)
            .collect();
        // One kill is worth a structure too, where our wave is already at it (Elite and up).
        let one = strategy >= 2 && dead.len() == 1 && !late;
        if strategy >= 1 && (dead.len() >= 2 || (late && !dead.is_empty()) || one) {
            let window = dead.iter().copied().fold(f32::MAX, f32::min);
            // The lane whose next structure our living bots reach soonest.
            let best = (0..lanes)
                .filter_map(|l| {
                    let t = b.lanes[l].their_target.and_then(|id| b.unit(id))?;
                    if one
                        && (b.lanes[l].our_count < 3
                            || b.lanes[l].ours.is_none_or(|(_, p)| p.distance(t.state.pos) > 1600.0)
                            || b.enemies.iter().filter(|e| e.state.pos.distance(t.state.pos) < 1800.0).count() > 1)
                    {
                        return None;
                    }
                    let reach: f32 = members
                        .iter()
                        .filter(|m| m.bot && alive(m))
                        .map(|m| knowledge.travel(pos(m), t.state.pos))
                        .fold(0.0, f32::max);
                    Some((l, t.id, reach))
                })
                .min_by(|a, c| a.2.total_cmp(&c.2));
            if let Some((lane, _, _)) = best {
                for m in members.iter().filter(|m| m.bot && alive(m)) {
                    let target = b.lanes[lane].their_target.and_then(|id| b.unit(id));
                    let walk = target.map_or(0.0, |t| knowledge.travel(pos(m), t.state.pos) / 340.0);
                    let far = walk > window - 4.0 || (one && walk > 9.0);
                    if !far {
                        set(&mut tasks, m.player, Task::Siege { lane });
                    }
                }
            }
        }

        // Defend structures under threat: the most urgent first, each bot defending one at most
        // (a laner isn't pulled off its own turret to another lane's). Every structure that can
        // be hurt counts: once a Gatehouse is down, the base turrets can be hurt alongside the
        // lanes' own.
        if strategy >= 1 {
            let mut threatened: Vec<Threatened> = Vec::new();
            for structure in
                b.ally_structures.iter().filter(|s| s.kind != UnitKind::Relic && s.tier >= 1 && s.targetable())
            {
                let at = structure.state.pos;
                let inner = structure.tier >= 3;
                // A siege spreads out around an inner structure.
                let around = if inner { 2400.0 } else { 1600.0 };
                let threat = b.enemies.iter().filter(|e| e.state.pos.distance(at) < around).count();
                let health = structure.state.health / structure.stats.max_health.max(1.0);
                let hurt = health < 0.85;
                // A wave crashing into it with nobody there: someone catches it.
                let wave = b.enemy_minions.iter().filter(|m| m.state.pos.distance(at) < 1500.0).count();
                let needed = if threat >= 2 || (threat >= 1 && (hurt || inner)) {
                    threat + 1 + (strategy >= 2) as usize
                } else if wave >= 3 && (hurt || wave >= 5 || mid_game || inner) {
                    1
                } else {
                    0
                };
                if needed > 0 {
                    let urgency = threat as f32 + (1.0 - health) * 2.0 + structure.tier as f32 * 0.5;
                    let lane = (structure.lane as usize).min(lanes.saturating_sub(1));
                    threatened.push(Threatened { lane, at, tier: structure.tier, threat, needed, urgency });
                }
            }
            threatened.sort_by(|a, c| c.urgency.total_cmp(&a.urgency));
            let mut defending: Vec<PlayerId> = Vec::new();
            for d in &threatened {
                let at = d.at;
                // A wave alone isn't worth the jungler's time while the lanes are being played.
                let minions_only = d.threat == 0;
                // The base (gatehouse and in) with champions at it: the top tier brings everyone
                // but a bot about to finish theirs (17 §6).
                let base = d.tier >= 4 && d.threat >= 1 && strategy >= 3 && !crate::tier::off("base");
                // Inner structures are worth crossing the map for.
                let reach = 340.0
                    * if d.tier >= 3 && !minions_only {
                        f32::MAX
                    } else if minions_only {
                        14.0
                    } else {
                        22.0
                    };
                let mut helpers: Vec<&Member> = members
                    .iter()
                    .filter(|m| m.bot && alive(m) && pos(m).distance(at) >= 1800.0 && !defending.contains(&m.player))
                    .filter(|m| knowledge.travel(pos(m), at) < reach)
                    .filter(|m| !(minions_only && !mid_game && is_jungler(m.player)))
                    // A bot nearly through the enemy's base finishes it: the race is won there.
                    .filter(|m| !(base && self.finishing(b, m)))
                    .collect();
                // The top tier doesn't feed a defense it can't win of a turret it can spare: it
                // takes something elsewhere instead (17 §6: objective trades).
                if strategy >= 3 && d.tier <= 2 && d.threat >= 2 && !crate::tier::off("trade") {
                    let (mut us, them) = b.engagement(at, 1600.0, Some(memory));
                    for m in &helpers {
                        if let Some(u) = Self::unit(b, m) {
                            us.add(&fight::power(u, now, true, |s| u.can_cast(now, s)), 1.0);
                        }
                    }
                    if fight::outcome(&us, &them) < -0.3
                        && let Some(lane) = self.trade_lane(b, memory, d.lane)
                    {
                        for m in helpers.iter().filter(|m| !is_jungler(m.player) || mid_game) {
                            set(&mut tasks, m.player, Task::Siege { lane });
                            defending.push(m.player);
                        }
                        continue;
                    }
                }
                let sent: Vec<PlayerId> = members
                    .iter()
                    .filter(|m| Self::unit(b, m).is_some_and(|u| u.state.alive() && u.state.pos.distance(at) < 1800.0))
                    .map(|m| m.player)
                    .collect();
                defending.extend(sent.iter().copied().filter(|p| members.iter().any(|m| m.bot && m.player == *p)));
                let needed = if base { usize::MAX } else { d.needed };
                // The lane's own laner first, then by distance.
                let own =
                    |m: &Member| role_of(m.player).and_then(|r| r.lane()).map(|l| l.min(lanes - 1)) == Some(d.lane);
                helpers.sort_by(|a, c| {
                    (!own(a), knowledge.travel(pos(a), at) as u32).cmp(&(!own(c), knowledge.travel(pos(c), at) as u32))
                });
                for m in helpers.into_iter().take(needed.saturating_sub(sent.len())) {
                    set(&mut tasks, m.player, Task::Defend { lane: d.lane, at });
                    defending.push(m.player);
                }
            }
        }

        // Ganks and roams: the jungler, and any laner (a support first) whose wave is at their
        // turret, or whose carry has the lane in hand (17 §17).
        let mut ganked: Option<usize> = None;
        if let Some(g) = self.gank
            && (mid_game || !self.gank_holds(b, memory, members, &g))
        {
            self.gank = None;
            self.next_gank = b.now.plus(SimDuration::from_millis(5000));
        }
        if strategy >= 1 && !mid_game {
            for m in members.iter().filter(|m| m.bot && alive(m)) {
                let jungler = is_jungler(m.player);
                let own = self.role(m.player).and_then(|r| r.lane()).map(|l| l.min(lanes - 1));
                let roamer = m.strategy >= 1
                    && !crate::tier::off("roam")
                    && own.and_then(|l| b.lanes.get(l)).is_some_and(|v| {
                        let shoved = v.their_count <= 1 && v.our_count >= 3;
                        let quiet = v.their_count <= v.our_count + 1;
                        shoved || (quiet && self.role(m.player) == Some(Role::Support) && m.strategy >= 2)
                    });
                if !jungler && !roamer {
                    continue;
                }
                if hp(m) < 0.55 {
                    continue;
                }
                let g = match self.gank {
                    Some(g) if g.lead == m.player => Some(g),
                    Some(_) => None,
                    None if b.now < self.next_gank => None,
                    None => self.gank_target(b, memory, knowledge, members, m).map(|(lane, target, walk)| {
                        let secs = walk / 340.0 + 8.0;
                        let until = b.now.plus(SimDuration::from_millis((secs * 1000.0) as u64));
                        Gank { lead: m.player, lane, target, until }
                    }),
                };
                if let Some(Gank { lane, target, .. }) = g {
                    self.gank = g;
                    set(&mut tasks, m.player, Task::Gank { lane, target });
                    // The lane's ally commits with it.
                    ganked = Some(lane);
                    for ally in members.iter().filter(|a| a.bot && a.player != m.player) {
                        if self.role(ally.player).and_then(|r| r.lane()).map(|l| l.min(lanes - 1)) == Some(lane)
                            && hp(ally) > 0.4
                        {
                            set(&mut tasks, ally.player, Task::Gank { lane, target });
                        }
                    }
                    break;
                }
            }
            // A lane whose laner has just lost its opponent: the jungler comes for the turret
            // (its plates, then the rest) instead of the next camp.
            if ganked.is_none()
                && strategy >= 2
                && let Some(j) = members.iter().find(|m| m.bot && alive(m) && is_jungler(m.player))
                && hp(j) > 0.5
            {
                let open = (0..lanes).find(|l| {
                    let Some(t) = b.lanes[*l].their_target.and_then(|id| b.unit(id)) else { return false };
                    let at = t.state.pos;
                    b.lanes[*l].ours.is_some_and(|(_, p)| p.distance(at) < 1300.0)
                        && b.lanes[*l].our_count >= 3
                        && b.allies
                            .iter()
                            .any(|a| a.state.alive() && a.id != j.unit && a.state.pos.distance(at) < 1800.0)
                        && !b.enemies.iter().any(|e| e.state.pos.distance(at) < 2200.0)
                        && memory.enemies.iter().any(|s| !s.alive)
                        && knowledge.travel(pos(j), at) < 340.0 * 11.0
                });
                if let Some(lane) = open {
                    set(&mut tasks, j.player, Task::Siege { lane });
                }
            }
        }

        // Buffs: the jungler takes its own; when the enemy jungler is seen at ours, the
        // nearest help.
        for (i, camp) in knowledge.camps.iter().enumerate() {
            if !matches!(camp.kind, CampKind::Warden | CampKind::Brute)
                || knowledge.side_of(camp.pos) != Some(self.team)
            {
                continue;
            }
            let contested = b.enemies.iter().any(|e| e.state.pos.distance(camp.pos) < 1200.0)
                && matches!(memory.camps.get(i).map(|c| c.0), Some(CampState::Up));
            if contested && strategy >= 1 {
                let mut helpers: Vec<&Member> = members.iter().filter(|m| m.bot && alive(m)).collect();
                helpers
                    .sort_by(|a, c| knowledge.travel(pos(a), camp.pos).total_cmp(&knowledge.travel(pos(c), camp.pos)));
                for m in helpers.into_iter().take(2) {
                    if knowledge.travel(pos(m), camp.pos) < 340.0 * 12.0 {
                        set(&mut tasks, m.player, Task::Objective { camp: i });
                    }
                }
            }
        }
        tasks
    }

    /// Whether `m` is at the enemy's base structures and nearly through one (it stays rather
    /// than going home: the race is won there).
    fn finishing(&self, b: &Board, m: &Member) -> bool {
        let Some(u) = Self::unit(b, m) else { return false };
        b.lanes.iter().filter_map(|v| v.their_target.and_then(|id| b.unit(id))).any(|t| {
            t.tier >= 5 && t.state.pos.distance(u.state.pos) < 1200.0 && t.state.health < t.stats.max_health * 0.4
        })
    }

    /// Where to trade for a turret we can't hold in lane `lost`: another lane whose next enemy
    /// structure has no enemy seen or likely near, our wave there farthest along.
    fn trade_lane(&self, b: &Board, memory: &Memory, lost: usize) -> Option<usize> {
        (0..b.lanes.len())
            .filter(|l| *l != lost)
            .filter_map(|l| {
                let t = b.lanes[l].their_target.and_then(|id| b.unit(id))?;
                let seen = b.enemies.iter().any(|e| e.state.pos.distance(t.state.pos) < 2000.0);
                if seen || memory.danger(t.state.pos, 2000.0, b.now) > 0.5 {
                    return None;
                }
                let wave = b.lanes[l].ours.map_or(0.0, |(d, _)| d);
                Some((l, wave - t.state.health * 0.5))
            })
            .max_by(|a, c| a.1.total_cmp(&c.1))
            .map(|(l, _)| l)
    }

    /// The lane the team pushes together: where our wave is farthest along and their next
    /// structure is weakest; kept for a while once chosen.
    fn focus_lane(&mut self, b: &Board, knowledge: &Knowledge, now: SimTime) -> usize {
        if let Some((l, since)) = self.focus
            && now.secs_since(since) < 45.0
            && b.lanes.get(l).is_some_and(|v| v.their_target.is_some())
        {
            return l;
        }
        let score = |l: usize| -> f32 {
            let v = &b.lanes[l];
            let wave = v.ours.map_or(0.0, |(d, _)| d / knowledge.lane_length(l, self.team).max(1.0));
            let structure = v
                .their_target
                .and_then(|id| b.unit(id))
                .map_or(0.0, |t| 1.0 - t.state.health / t.stats.max_health.max(1.0));
            // Mid is shortest to rotate from.
            wave + structure * 0.6 + if l == 1 { 0.15 } else { 0.0 } + if v.their_target.is_some() { 0.0 } else { -2.0 }
        };
        let best = (0..b.lanes.len()).max_by(|a, c| score(*a).total_cmp(&score(*c))).unwrap_or(0);
        self.focus = Some((best, now));
        best
    }

    /// Where our wave is in `lane`, or our frontmost turret there.
    fn lane_front(&self, b: &Board, knowledge: &Knowledge, lane: usize) -> Vec2 {
        let v = &b.lanes[lane];
        let d = match (v.ours, v.our_turret) {
            (Some((d, _)), _) => d - 300.0,
            (None, Some((d, _))) => d + 400.0,
            _ => knowledge.lane_length(lane, self.team) * 0.4,
        };
        knowledge.lane_point(lane, self.team, d.max(0.0))
    }

    /// The best gank for `m`: an enemy laner overextended or hurt, our laner there and healthy,
    /// the fight favorable, and `m` close enough to get there in time.
    fn gank_target(
        &self,
        b: &Board,
        memory: &Memory,
        knowledge: &Knowledge,
        members: &[Member],
        m: &Member,
    ) -> Option<(usize, UnitId, f32)> {
        let me = b.unit(m.unit)?;
        let mut best: Option<(f32, usize, UnitId, f32)> = None;
        // A gank with everything up and a bold hand behind it needs less of an opening
        // (17 §16).
        let ready = (0..4u8).filter(|s| me.can_cast(b.now, *s)).count() as f32 / 4.0;
        let bold = 0.5 * m.nerve + 0.6 * (ready - 0.5);
        for e in &b.enemies {
            let Some((lane, off)) = knowledge.nearest_lane(e.state.pos) else { continue };
            if off > 1300.0 {
                continue;
            }
            let travel = knowledge.travel(me.state.pos, e.state.pos);
            if travel > 340.0 * 14.0 || travel < 300.0 {
                continue;
            }
            // How far it stands from its own nearest turret.
            let safety = b
                .enemy_structures
                .iter()
                .filter(|t| t.kind == UnitKind::Turret)
                .map(|t| t.state.pos.distance(e.state.pos))
                .fold(f32::MAX, f32::min);
            let hurt = 1.0 - e.state.health / e.stats.max_health.max(1.0);
            // Under its turret: a dive, for the bots there to weigh, not a gank to walk to.
            if safety < 850.0 && hurt < 0.6 {
                continue;
            }
            let exposed = ((safety - 1200.0) / 2500.0).clamp(0.0, 1.0) + hurt * 0.8;
            if exposed < 0.26 - 0.1 * bold {
                continue;
            }
            // Our side: the ganker plus allies in the lane; theirs: who's seen near, plus missing.
            let (mut us, mut them) = b.engagement(e.state.pos, 1300.0, Some(memory));
            us.add(&fight::power(me, b.now, true, |s| me.can_cast(b.now, s)), 1.0);
            let ally_there = members.iter().any(|a| {
                a.player != m.player
                    && b.unit(a.unit).is_some_and(|u| u.state.alive() && u.state.pos.distance(e.state.pos) < 1500.0)
            });
            if !ally_there {
                // A lone gank only for the top tier, on a target already half dead.
                if m.strategy < 3 || hurt < 0.6 || crate::tier::off("lone-gank") {
                    continue;
                }
                them.hp *= 1.3;
            }
            let o = fight::outcome(&us, &them);
            if o < 0.1 - 0.15 * bold {
                continue;
            }
            let score = exposed + o - travel / 6000.0;
            if best.is_none_or(|(s, ..)| score > s) {
                best = Some((score, lane, e.id, travel));
            }
        }
        best.map(|(_, l, id, walk)| (l, id, walk))
    }

    /// Whether a gank under way is still on: its target alive and seen lately, not back under
    /// its turret, the ganker fit, and the fight there not turned against us.
    fn gank_holds(&self, b: &Board, memory: &Memory, members: &[Member], g: &Gank) -> bool {
        let Some(lead) = members.iter().find(|m| m.player == g.lead).and_then(|m| b.unit(m.unit)) else { return false };
        let Some(s) = memory.enemy(g.target).filter(|s| s.alive) else { return false };
        if b.now >= g.until || !lead.state.alive() || lead.state.health < lead.stats.max_health * 0.35 {
            return false;
        }
        if b.now.secs_since(s.seen_at) > 4.0 {
            return false;
        }
        let covered = b.enemy_turrets_covering(s.pos, 0.0).next().is_some();
        if covered && s.health > s.max_health * 0.4 {
            return false;
        }
        let (mut us, them) = b.engagement(s.pos, 1300.0, Some(memory));
        if lead.state.pos.distance(s.pos) > 1300.0 {
            us.add(&fight::power(lead, b.now, true, |x| lead.can_cast(b.now, x)), 1.0);
        }
        fight::outcome(&us, &them) > -0.25
    }

    /// A pick (17 §17): an enemy on its own, in sight, with two or more of us close enough to
    /// catch it before its team is there.
    fn pick_call(
        &self,
        b: &Board,
        memory: &Memory,
        knowledge: &Knowledge,
        members: &[Member],
        strategy: u8,
    ) -> Option<Vec2> {
        if strategy < 2 || crate::tier::off("pick") {
            return None;
        }
        let mut best: Option<(f32, Vec2)> = None;
        for e in &b.enemies {
            let at = e.state.pos;
            let covered = b.enemies.iter().any(|x| x.id != e.id && x.state.pos.distance(at) < 1500.0)
                || b.enemy_turrets_covering(at, 250.0).next().is_some();
            if covered || memory.danger(at, 1500.0, b.now) > 1.5 {
                continue;
            }
            let close = members
                .iter()
                .filter_map(|m| b.unit(m.unit).filter(|u| u.state.alive()))
                .filter(|u| knowledge.travel(u.state.pos, at) < 1700.0)
                .count();
            if close < 2 {
                continue;
            }
            let score = close as f32 - e.state.health / e.stats.max_health.max(1.0);
            if best.is_none_or(|(s, _)| score > s) {
                best = Some((score, at));
            }
        }
        best.map(|(_, at)| at)
    }

    /// A side wave coming at us with nobody on it, safe to catch, and who should: (bot, lane).
    fn catch_wave(
        &self,
        b: &Board,
        memory: &Memory,
        knowledge: &Knowledge,
        members: &[Member],
        focus: usize,
        splitter: Option<PlayerId>,
    ) -> Option<(PlayerId, usize)> {
        let before = |p: PlayerId, l: usize| self.task(p) == Some(Task::Lane(l));
        let mut best: Option<(f32, PlayerId, usize)> = None;
        for l in (0..b.lanes.len()).filter(|l| *l != focus) {
            let v = &b.lanes[l];
            let Some((d, p)) = v.theirs else { continue };
            if v.their_count < 3 || d > knowledge.lane_length(l, self.team) * 0.55 {
                continue;
            }
            if memory.danger(p, 1800.0, b.now) > 0.8 {
                continue;
            }
            for m in members.iter().filter(|m| m.bot && Some(m.player) != splitter) {
                if Archetype::of(m.champion).support() || self.role(m.player) == Some(Role::Jungle) {
                    continue;
                }
                let Some(u) = b.unit(m.unit).filter(|u| u.state.alive()) else { continue };
                let t = knowledge.travel(u.state.pos, p) / 340.0 - if before(m.player, l) { 8.0 } else { 0.0 };
                if t < 16.0 && best.is_none_or(|(x, ..)| t < x) {
                    best = Some((t, m.player, l));
                }
            }
        }
        best.map(|(_, p, l)| (p, l))
    }

    /// Whether the team should go in now, and where (the center of the enemies it sees near
    /// `around`): the fight there, with everyone of ours who can join, is ours by a margin; a
    /// call stands while the fight stays even. Lower tiers need a bigger margin (17 §3).
    fn engage_call(
        &mut self,
        b: &Board,
        memory: &Memory,
        members: &[Member],
        around: Vec2,
        strategy: u8,
    ) -> Option<Vec2> {
        let now = b.now;
        let enemies: Vec<&Unit> = b.enemies.iter().copied().filter(|e| e.state.pos.distance(around) < 2600.0).collect();
        if enemies.is_empty() {
            self.engaged = None;
            return None;
        }
        let center = enemies.iter().fold(Vec2::ZERO, |s, e| s + e.state.pos) * (1.0 / enemies.len() as f32);
        let (mut us, them) = b.engagement(center, 1600.0, Some(memory));
        // Allies close enough to join count too.
        for m in members {
            if let Some(u) = b.unit(m.unit).filter(|u| u.state.alive()) {
                let d = u.state.pos.distance(center);
                if (1600.0..2800.0).contains(&d) {
                    us.add(&fight::power(u, now, true, |s| u.can_cast(now, s)), 0.8);
                }
            }
        }
        let o = fight::outcome(&us, &them);
        // A clear edge to start a fight; kept briefly while it stays ours. A team of bold
        // personas starts fights on a thinner edge, a timid one waits for more (17 §13).
        let holding = self.engaged.is_some_and(|(_, at)| now.secs_since(at) < 3.0);
        let bots: Vec<f32> = members.iter().filter(|m| m.bot).map(|m| m.nerve).collect();
        let nerve = bots.iter().sum::<f32>() / bots.len().max(1) as f32;
        let bar = if holding {
            0.05
        } else if strategy >= 2 && self.mode == Mode::Classic && !crate::tier::off("thin") {
            0.14
        } else if strategy >= 1 {
            0.25
        } else {
            0.35
        } - if holding { 0.0 } else { 0.12 * nerve };
        if o > bar {
            if !holding {
                self.engaged = Some((center, now));
            }
            Some(center)
        } else {
            self.engaged = None;
            None
        }
    }

    fn aram(
        &mut self,
        b: &Board,
        memory: &Memory,
        knowledge: &Knowledge,
        members: &[Member],
        strategy: u8,
    ) -> Vec<(PlayerId, Task)> {
        // The team moves as one around its wave: in together when the fight is ours, out of
        // their poke when it isn't, pushing the next structure with numbers up.
        let front = self.lane_front(b, knowledge, 0);
        let dead = memory
            .enemies
            .iter()
            .filter(|s| !s.alive && s.respawn_at.is_some_and(|t| t.secs_since(b.now) > 8.0))
            .count();
        // A bold team pushes on one kill (17 §13).
        let bots: Vec<f32> = members.iter().filter(|m| m.bot).map(|m| m.nerve).collect();
        let nerve = bots.iter().sum::<f32>() / bots.len().max(1) as f32;
        let push = strategy >= 1
            && (dead >= 2 || (dead >= 1 && (b.lanes[0].our_count >= 3 || nerve > 0.35)))
            && !crate::tier::off("siege");
        let engage =
            if crate::tier::off("engage") { None } else { self.engage_call(b, memory, members, front, strategy) };
        // Hold the wave: a team that gives it up loses its towers to it. Between waves, wait in
        // the open short of the center, as players do, rather than back at the turret (17 §13).
        let v = &b.lanes[0];
        let wait = if v.ours.is_none() && v.theirs.is_none() {
            let mid = knowledge.lane_length(0, self.team) * 0.5 - 450.0;
            let turret = v.our_turret.map_or(0.0, |(d, _)| d + 400.0);
            knowledge.lane_point(0, self.team, mid.max(turret))
        } else {
            front
        };
        members
            .iter()
            .filter(|m| m.bot)
            .map(|m| {
                let t = match engage {
                    _ if push => Task::Siege { lane: 0 },
                    Some(at) => Task::Engage { at },
                    None => Task::Group { at: wait },
                };
                (m.player, t)
            })
            .collect()
    }

    fn horde(&mut self, b: &Board, knowledge: &Knowledge, members: &[Member]) -> Vec<(PlayerId, Task)> {
        let team = self.team;
        let home = knowledge.homes[team as usize];
        // Our frontmost standing turret, and where the horde comes from.
        let turret = b
            .ally_structures
            .iter()
            .filter(|s| s.kind == UnitKind::Turret)
            .max_by(|a, c| a.state.pos.distance(home).total_cmp(&c.state.pos.distance(home)))
            .map(|s| s.state.pos);
        let spawn = b.world.map().layout.wave_spawn.first().map(|s| s[1 - team as usize]);
        let anchor = turret.unwrap_or(home);
        let toward = spawn.map_or(Vec2::new(1.0, 0.0), |s| (s - anchor).normalize_or_zero());
        let between = b.world.game().next_wave_at.is_some();
        // The horde's front: its unit nearest home.
        let front = b
            .enemy_minions
            .iter()
            .min_by(|a, c| a.state.pos.distance(home).total_cmp(&c.state.pos.distance(home)))
            .map(|u| u.state.pos);
        let at = match (between, front) {
            (true, _) | (false, None) => {
                // Before a wave, wait a little in front of the turret; when it's out but unseen,
                // go halfway to meet it.
                let out = if between { 300.0 } else { spawn.map_or(300.0, |s| s.distance(anchor) * 0.5) };
                anchor + toward * out
            }
            (false, Some(f)) => {
                // Meet it where the fight's ours; fall back toward the turret where it isn't.
                let (us, them) = b.engagement(f, 1200.0, None);
                let o = fight::outcome(&us, &them);
                if o > -0.1 || f.distance(home) > anchor.distance(home) + 2500.0 {
                    f - toward * 250.0
                } else {
                    anchor + toward * 150.0
                }
            }
        };
        members.iter().filter(|m| m.bot).map(|m| (m.player, Task::Group { at })).collect()
    }

    /// Bots near a teammate's fight that they can turn go and turn it (17 §17). Once going, a
    /// bot keeps going for a moment after the last blow.
    fn collapse(
        &mut self,
        b: &Board,
        memory: &Memory,
        knowledge: &Knowledge,
        members: &[Member],
        called: &[PlayerId],
        tasks: &mut [(PlayerId, Task)],
    ) {
        if crate::tier::off("collapse") {
            return;
        }
        let now = b.now;
        let laning = b.secs < 14.0 * 60.0;
        for (player, task) in calls::collapses(b, memory, knowledge, members, called, laning) {
            self.joining.retain(|(p, ..)| *p != player);
            self.joining.push((player, task, now.plus(calls::seconds(2.5))));
        }
        self.joining.retain(|(_, _, until)| *until > now);
        for (player, task, _) in &self.joining {
            if called.contains(player) {
                continue;
            }
            if let Some(e) = tasks.iter_mut().find(|(q, _)| q == player)
                && !matches!(e.1, Task::Engage { .. } | Task::Gank { .. })
            {
                e.1 = *task;
            }
        }
    }

    /// Humans' pings become tasks for the bots they need (17 §17), the newest first: a bot
    /// answers one call at a time.
    fn answer_pings(
        &mut self,
        b: &Board,
        memory: &Memory,
        knowledge: &Knowledge,
        members: &[Member],
        tasks: &mut [(PlayerId, Task)],
    ) -> Vec<PlayerId> {
        let now = b.now;
        let mut calls = std::mem::take(&mut self.calls);
        let mut taken: Vec<PlayerId> = Vec::new();
        let mut given: Vec<(PlayerId, Task)> = Vec::new();
        for call in calls.iter_mut().rev() {
            for say in call.update(b, memory, knowledge, members, &taken, &mut given) {
                let (m, ping) = match say {
                    Say::Coming(p, at) => (members.iter().find(|m| m.player == p), (PingKind::OnMyWay, at)),
                    Say::No(at) => {
                        // The nearest bot turns it down.
                        let near = members.iter().filter(|m| m.bot).filter_map(|m| {
                            Some((m, b.unit(m.unit).filter(|u| u.state.alive())?.state.pos.distance(at)))
                        });
                        (near.min_by(|x, y| x.1.total_cmp(&y.1)).map(|x| x.0), (PingKind::Danger, at))
                    }
                };
                if let Some(m) = m {
                    self.send(m, Ping { kind: ping.0, at: ping.1, target: None, from: Some(m.unit) }, now, true);
                }
            }
            taken.extend(call.players());
        }
        calls.retain(|c| !c.over());
        self.calls = calls;
        for (player, task) in given {
            if let Some(e) = tasks.iter_mut().find(|(q, _)| *q == player) {
                e.1 = task;
                taken.push(player);
            }
        }
        taken
    }

    /// Bots announce what the coach decided (17 §8): once per new decision, rate-limited.
    fn announce(
        &mut self,
        b: &Board,
        memory: &Memory,
        knowledge: &Knowledge,
        members: &[Member],
        tasks: &[(PlayerId, Task)],
    ) {
        let now = b.now;
        for (player, task) in tasks {
            let Some(m) = members.iter().find(|m| m.player == *player) else { continue };
            let before = self.announced.iter().find(|(p, _)| p == player).map(|(_, t)| *t);
            let same_kind = |a: Option<Task>, t: &Task| match (a, t) {
                (Some(Task::Gank { target: x, .. }), Task::Gank { target: y, .. }) => x == *y,
                (Some(Task::Siege { lane: x }), Task::Siege { lane: y }) => x == *y,
                (Some(Task::Defend { lane: x, .. }), Task::Defend { lane: y, .. }) => x == *y,
                (Some(Task::Objective { camp: x }), Task::Objective { camp: y }) => x == *y,
                (Some(a), t) => std::mem::discriminant(&a) == std::mem::discriminant(t),
                (None, _) => false,
            };
            if same_kind(before, task) {
                continue;
            }
            match self.announced.iter_mut().find(|(p, _)| p == player) {
                Some(e) => e.1 = *task,
                None => self.announced.push((*player, *task)),
            }
            let ping = match *task {
                Task::Gank { target, .. } if self.role(*player) == Some(Role::Jungle) => b.unit(target).map(|t| Ping {
                    kind: PingKind::OnMyWay,
                    at: t.state.pos,
                    target: Some(target),
                    from: Some(m.unit),
                }),
                Task::Siege { lane } => b.lanes[lane].their_target.and_then(|id| b.unit(id)).map(|t| Ping {
                    kind: PingKind::Attack,
                    at: t.state.pos,
                    target: Some(t.id),
                    from: Some(m.unit),
                }),
                Task::Defend { at, .. } => Some(Ping { kind: PingKind::Defend, at, target: None, from: Some(m.unit) }),
                Task::Engage { at } => Some(Ping { kind: PingKind::Attack, at, target: None, from: Some(m.unit) }),
                Task::Objective { camp } => knowledge.camps.get(camp).map(|c| Ping {
                    kind: PingKind::Group,
                    at: c.pos,
                    target: None,
                    from: Some(m.unit),
                }),
                _ => None,
            };
            if let Some(p) = ping {
                self.send(m, p, now, false);
            }
        }
        // A laner whose opponent just vanished calls it.
        for m in members.iter().filter(|m| m.bot && m.strategy >= 1) {
            let Some(lane) = self.role(m.player).and_then(|r| r.lane()) else { continue };
            let Some(u) = b.unit(m.unit).filter(|u| u.state.alive()) else { continue };
            for (id, l, at) in memory.vanished.iter().copied() {
                // Gone a few seconds (not a step into brush), and still gone.
                let gone = now.secs_since(at);
                if l == Some(lane.min(knowledge.lanes.len().saturating_sub(1)))
                    && (3.0..4.2).contains(&gone)
                    && let Some(s) = memory.enemy(id)
                    && s.alive
                    && !s.visible
                    && s.pos.distance(u.state.pos) < 2200.0
                {
                    let p = Ping { kind: PingKind::Missing, at: s.pos, target: None, from: Some(m.unit) };
                    self.send(m, p, now, false);
                }
            }
        }
    }

    /// Queue a bot's ping, within the team's and the bot's limits (`ack`: an answer to a human,
    /// which always goes out if the bot may ping at all).
    fn send(&mut self, m: &Member, p: Ping, now: SimTime, ack: bool) {
        if !ack && now.secs_since(self.last_ping) < 6.0 && self.last_ping.0 != 0 {
            return;
        }
        // The same call about the same place isn't repeated for a while.
        self.recent.retain(|(_, _, t)| now.secs_since(*t) < 30.0);
        if !ack && self.recent.iter().any(|(k, at, _)| *k == p.kind && at.distance(p.at) < 1500.0) {
            return;
        }
        if let Some((_, at)) = self.bot_pinged.iter().find(|(q, _)| *q == m.player)
            && now.secs_since(*at) < if ack { 2.0 } else { 8.0 }
        {
            return;
        }
        if self.rng.next_f32() >= m.pings {
            return;
        }
        self.last_ping = now;
        self.recent.push((p.kind, p.at, now));
        match self.bot_pinged.iter_mut().find(|(q, _)| *q == m.player) {
            Some(e) => e.1 = now,
            None => self.bot_pinged.push((m.player, now)),
        }
        self.out.push(p);
    }

    /// Ward spots that matter now: by each lane our bots play, the river spots and brush
    /// nearest it on our half or the middle; later, around the focus lane.
    fn ward_spots(&self, b: &Board, knowledge: &Knowledge, members: &[Member]) -> Vec<Vec2> {
        if knowledge.ward_spots.is_empty() {
            return Vec::new();
        }
        let mut out = Vec::new();
        let lanes: Vec<usize> = members
            .iter()
            .filter_map(|m| self.role(m.player).and_then(|r| r.lane()))
            .map(|l| l.min(knowledge.lanes.len().saturating_sub(1)))
            .collect();
        for lane in lanes {
            let front = self.lane_front(b, knowledge, lane);
            let mut spots: Vec<Vec2> = knowledge
                .ward_spots
                .iter()
                .filter(|s| s.lane == Some(lane) && s.side != Some(crate::other(self.team)))
                .map(|s| s.pos)
                .collect();
            spots.sort_by(|a, c| a.distance(front).total_cmp(&c.distance(front)));
            out.extend(spots.into_iter().take(2));
        }
        out.sort_by(|a, c| a.x.total_cmp(&c.x).then(a.y.total_cmp(&c.y)));
        out.dedup_by(|a, c| a.distance(*c) < 300.0);
        out
    }
}
