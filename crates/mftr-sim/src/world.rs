//! The simulation world: units, commands and the fixed-tick step.
//!
//! Tick phases (04 §3):
//! 0. Respawns that are due.
//! 1. AI decisions for server-driven units (patrols, turrets).
//! 2. A per-unit timeline on the exact [`SimTime`] axis: movement with unit collision against
//!    start-of-tick positions (`collision.rs`), sub-tick commands, cast and attack windups
//!    (rooted), dashes, blinks, stuns and roots, each taking effect at its exact instant.
//!    Attack targets are judged against start-of-tick positions too, so the outcome is
//!    order-independent and client prediction reproduces it from proxies.
//! 3. Effects: missiles spawn at their fire instant and resolve with exact swept hits
//!    (`projectile::first_contact`), delayed areas detonate, homing attack bolts fly. Damage goes
//!    through the 02 §5 pipeline (resistances, shields, health, death).
//! 4. Regeneration and shield expiry.
//!
//! In **prediction mode** (the client's world: own unit plus proxies) phase 3 doesn't run:
//! hits on others are never predicted (03a §7). Own missiles, areas and bolts are still
//! announced (id 0) so the client can draw them at once.

use crate::ability::{
    Ability, Beam, Cc, DamageKind, Effect, LUNGE_PICK, LineSkillshot, Pulses, Rider, SLOTS, SUPPORT_PICK, TURRET_SHOT,
    Timing, Transforms, variant,
};
use crate::augments;
use crate::champion::{AttackSpec, ChampionId, Stats};
use crate::collision::{Obstacle, choose_detour, constrained_move};
use crate::gear::{self, Hitter};
use crate::hash::{StateHasher, StateSink};
use crate::items::{self, Active, INVENTORY, Passive};
use crate::kit::{Kit, Summon, SummonKind};
use crate::lane::{self, MatchState, Seen};
use crate::map::{Map, MapId};
use crate::math::{QPoint, Vec2};
use crate::projectile::first_contact;
use crate::rng::Pcg32;
use crate::terrain::FixtureKind;
use crate::time::{SUBTICKS, SUBTICKS_PER_SECOND, SimDuration, SimTime, SubTick, TICK_DT, Tick};
use std::sync::Arc;

mod aim;
mod geo;
mod mooring;
pub mod tie;
pub use aim::{AimPiece, AimRole, AimShape};
pub use geo::{DashMode, Impact, Sweep, wall_turn};
pub use tie::{Leash, Tie, TieEnd, TieKind};

#[cfg(test)]
#[path = "world_horde_tests.rs"]
mod horde_tests;
#[cfg(test)]
#[path = "world_item_tests.rs"]
mod item_tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PlayerId(pub u8);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct UnitId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Team {
    Blue,
    Red,
    /// Jungle monsters: hostile to both teams.
    Neutral,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum UnitKind {
    Champion,
    Minion,
    /// The dodge rig's skillshot shooter (M1). Immune to everything.
    RigTurret,
    /// Lane turret (01 §3): attacks with turret priorities, destroyed in lane order.
    Turret,
    /// Gatehouse: respawns; while it's down the other team's waves bring a super minion.
    Gatehouse,
    /// Destroying it wins the match.
    Base,
    /// Health relic: walk over it to heal; respawns on a timer.
    Relic,
    /// A jungle monster (team Neutral, 01 §7).
    Monster,
    /// A ward (01 §8): vision for its team.
    Ward,
    /// A unit a champion's kit made (`kit::Summon`): an effigy, a puppet, a soul.
    Summon,
}

impl UnitKind {
    /// Map structures and pickups: always visible, never move.
    pub fn is_structure(self) -> bool {
        matches!(self, UnitKind::RigTurret | UnitKind::Turret | UnitKind::Gatehouse | UnitKind::Base | UnitKind::Relic)
    }

    pub fn wire(self) -> u8 {
        self as u8
    }

    pub fn from_wire(v: u8) -> Option<Self> {
        Some(match v {
            0 => UnitKind::Champion,
            1 => UnitKind::Minion,
            2 => UnitKind::RigTurret,
            3 => UnitKind::Turret,
            4 => UnitKind::Gatehouse,
            5 => UnitKind::Base,
            6 => UnitKind::Relic,
            7 => UnitKind::Monster,
            8 => UnitKind::Ward,
            9 => UnitKind::Summon,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MinionKind {
    Melee,
    Caster,
    Siege,
    /// Joins its team's waves while an enemy Gatehouse is down (01 §3): tanky, hits hard.
    Super,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Order {
    Idle,
    MoveTo(QPoint),
    /// Chase a unit until in attack range, then attack it on every attack timer.
    Attack(UnitId),
    /// Walk toward a point, attacking the nearest enemy that comes into range on the way.
    AttackMove(QPoint),
}

/// Ticks of poor progress before a blocked unit looks for a detour (03a §5).
const STUCK_TICKS: u8 = 3;
const STUCK_PROGRESS: f32 = 0.2;
/// Only units this close can matter for one tick of movement or a detour probe.
const BROADPHASE: f32 = 300.0;
/// A blocked unit this close to its goal counts as arrived.
const GIVE_UP_DISTANCE: f32 = 80.0;
/// Float slack for "in attack range" after halting at the range circle.
const RANGE_SLACK: f32 = 0.5;
/// An attack target that moved this far from the chase path's end gets a new path.
const REPATH_DISTANCE: f32 = 25.0;

/// A cast in progress: the caster is rooted until it fires.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cast {
    pub slot: u8,
    pub dir: Vec2,
    /// Target point (areas: already clamped to the ability's range).
    pub point: Vec2,
    pub fire_at: SimTime,
    /// Sequence number of the command that started it (0 for AI casts).
    pub seq: u32,
    /// The caster keeps moving while it winds up (`Timing::mobile`).
    pub mobile: bool,
    /// Which of the ability's effects this is (`ability::variant`).
    pub variant: u8,
}

/// After an ability fires (10 §4.1): rooted until `until`; nothing ends it before `hard_until`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Recovery {
    pub hard_until: SimTime,
    pub until: SimTime,
}

/// A cast ordered while another action was still busy (a windup, a dash, a hard lock): it
/// starts the moment that ends (10 §4.1, the input buffer). One slot; the latest wins.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BufferedCast {
    pub slot: u8,
    pub target: QPoint,
    pub seq: u32,
}

/// A basic attack winding up: the attacker is rooted; the bolt launches at `fire_at`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AttackWindup {
    pub target: UnitId,
    pub fire_at: SimTime,
}

/// A dash in progress: constant speed toward `to`, ignoring units, sliding on walls.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DashMove {
    pub dir: Vec2,
    pub to: Vec2,
    pub speed: f32,
    pub end_at: SimTime,
    /// Lunges: the enemy struck on arrival, and the ability slot that strikes.
    pub strike: Option<(UnitId, u8)>,
    /// The landing's follow-through (10 §4.2; 0 for forced movement such as pulls).
    pub recover: SimDuration,
    /// The strike's `ability::variant`.
    pub variant: u8,
    /// What it does about walls (25 §4.1).
    pub mode: DashMode,
}

/// A champion's progression (M2): survives death and respawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Progress {
    /// 1–18.
    pub level: u8,
    /// Experience into the current level.
    pub xp: u32,
    pub gold: f32,
    /// Ranks of Q W E R (0 = not learned).
    pub ranks: [u8; 4],
    /// Unspent ability points.
    pub points: u8,
    /// Kill streak (> 0) or death streak (< 0), for bounties.
    pub streak: i8,
    /// Inventory (item ids, 0 = empty).
    pub items: [u8; INVENTORY],
    /// Charges of each slot's consumable (stacked potions, a flask's charges); 0 otherwise.
    pub charges: [u8; INVENTORY],
    /// Item cooldowns, stacks and the support quest (18; they survive death).
    pub gear: crate::gear::Gear,
    /// Trades that can still be undone, oldest first (`undo_len` valid). Cleared when the
    /// shop closes (01 §11: undo until you leave the fountain).
    pub undo: [Trade; UNDO],
    pub undo_len: u8,
    /// Augments held (ids, 0 = empty slot; ARAM: Mayhem, 06 §3).
    pub augments: [u8; augments::SLOTS],
    /// The open draft's choices (all 0 when none is open).
    pub offer: [u8; augments::CHOICES],
    /// Drafts opened so far (the open one included).
    pub drafted: u8,
    /// Which choices of the open draft were rerolled (bit per choice: each once).
    pub rerolled: u8,
    /// The choice (1–3) whose reroll is golden (one tier up) this draft; 0 for none.
    pub golden: u8,
    /// Seeds this champion's offers, so picks and rerolls are predicted exactly.
    pub augment_seed: u32,
    /// Unstable Experiment's current roll: tiny (else huge).
    pub unstable_tiny: bool,
    /// Spellhunger's ability power stacks.
    pub stacks: u16,
    /// Champion takedowns (kills and assists) this match: Champion of Chaos counts them.
    pub takedowns: u8,
    /// Plays under Hyper rules (set from the rules at spawn).
    pub hyper: bool,
    /// Stat Anvils (Mayhem): steps of each stat kept, the open anvil's choices (packed,
    /// `anvils::pack`; all 0 when none is open), and how many were bought.
    pub anvil: [u16; 8],
    pub anvil_offer: [u8; crate::anvils::CHOICES],
    pub anvils: u8,
    /// This match's score (the scoreboard): champion kills, deaths, assists, and minions
    /// killed (last hits).
    pub kills: u16,
    pub deaths: u16,
    pub assists: u16,
    pub cs: u16,
    /// The F utility spell (`ability::SPELL_BARRIER` or `SPELL_CLAIM`).
    pub spell_f: u8,
    /// Big jungle monsters taken (Claim's upgrade).
    pub camps: u8,
    /// Jungle buffs: Insight and Cinder until these instants (0 = none).
    pub insight_until: SimTime,
    pub cinder_until: SimTime,
    /// The trinket (`wards::TRINKET_*`), its charges (the totem), when it's next ready (the
    /// totem's next charge, the lens's cooldown; 0 = nothing pending), and an active sweep.
    pub trinket: u8,
    pub trinket_charges: u8,
    pub trinket_ready: SimTime,
    pub sweep_until: SimTime,
    /// Ability power gathered from motes of light (`Passive::Motes`).
    pub light: u8,
}

/// One buy or sell: the inventory before it and the gold it changed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Trade {
    pub items: [u8; INVENTORY],
    pub charges: [u8; INVENTORY],
    pub gold: f32,
}

/// How many trades can be undone.
pub const UNDO: usize = 4;

/// Level, items, augments and what augments have built up: what a champion's stats (and size)
/// are computed from.
pub type StatsKey = (u8, [u8; INVENTORY], [u8; augments::SLOTS], augments::Growth);

impl Progress {
    /// Sandbox default: level 1, every ability at rank 1, nothing to spend.
    pub const SANDBOX: Progress = Progress {
        level: 1,
        xp: 0,
        gold: 0.0,
        ranks: [1; 4],
        points: 0,
        streak: 0,
        items: [0; INVENTORY],
        charges: [0; INVENTORY],
        gear: crate::gear::Gear::NONE,
        undo: [Trade { items: [0; INVENTORY], charges: [0; INVENTORY], gold: 0.0 }; UNDO],
        undo_len: 0,
        augments: [0; augments::SLOTS],
        offer: [0; augments::CHOICES],
        drafted: 0,
        rerolled: 0,
        golden: 0,
        augment_seed: 0,
        unstable_tiny: false,
        stacks: 0,
        takedowns: 0,
        hyper: false,
        anvil: [0; 8],
        anvil_offer: [0; crate::anvils::CHOICES],
        anvils: 0,
        kills: 0,
        deaths: 0,
        assists: 0,
        cs: 0,
        spell_f: 0,
        camps: 0,
        insight_until: SimTime(0),
        cinder_until: SimTime(0),
        trinket: 0,
        trinket_charges: 0,
        trinket_ready: SimTime(0),
        sweep_until: SimTime(0),
        light: 0,
    };

    pub fn hash_into(&self, h: &mut impl StateSink) {
        h.write_u8(self.level);
        h.write_u32(self.xp);
        h.write_f32(self.gold);
        for r in self.ranks {
            h.write_u8(r);
        }
        h.write_u8(self.points);
        h.write_u8(self.streak as u8);
        for i in self.items {
            h.write_u8(i);
        }
        for c in self.charges {
            h.write_u8(c);
        }
        h.write_u64(self.gear.passive_ready[crate::gear::RALLY].0);
        h.write_u8(self.undo_len);
        for t in &self.undo[..self.undo_len as usize] {
            for i in t.items {
                h.write_u8(i);
            }
            for c in t.charges {
                h.write_u8(c);
            }
            h.write_f32(t.gold);
        }
        for a in self.augments {
            h.write_u8(a);
        }
        for a in self.offer {
            h.write_u8(a);
        }
        h.write_u8(self.drafted);
        h.write_u8(self.rerolled);
        h.write_u8(self.golden);
        h.write_u32(self.augment_seed);
        h.write_u8(self.unstable_tiny as u8);
        h.write_u32(self.stacks as u32);
        h.write_u8(self.takedowns);
        h.write_u8(self.hyper as u8);
        for n in self.anvil {
            h.write_u32(n as u32);
        }
        for c in self.anvil_offer {
            h.write_u8(c);
        }
        h.write_u8(self.anvils);
        if self.light > 0 {
            h.write_u8(self.light);
        }
        for n in [self.kills, self.deaths, self.assists, self.cs] {
            h.write_u32(n as u32);
        }
        // Without jungle state, the hash is what it was before the jungle.
        if self.spell_f != 0 || self.camps != 0 || self.insight_until.0 != 0 || self.cinder_until.0 != 0 {
            h.write_u8(self.spell_f);
            h.write_u8(self.camps);
            h.write_u64(self.insight_until.0);
            h.write_u64(self.cinder_until.0);
        }
        self.gear.hash_into(h);
        // Without a trinket (maps without wards), the hash is what it was before them.
        if self.trinket != 0 || self.trinket_charges != 0 || self.trinket_ready.0 != 0 || self.sweep_until.0 != 0 {
            h.write_u8(self.trinket);
            h.write_u8(self.trinket_charges);
            h.write_u64(self.trinket_ready.0);
            h.write_u64(self.sweep_until.0);
        }
    }

    /// The F slot's spell when it isn't the champion's own (Barrier): an augment's spell
    /// (Mayhem), else Claim if taken.
    pub fn f_spell(&self) -> Option<Ability> {
        augments::spell(&self.augments)
            .or((self.spell_f == crate::ability::SPELL_CLAIM).then_some(crate::ability::CLAIM))
    }

    /// What a champion's stats are computed from.
    pub fn stats_key(&self) -> StatsKey {
        let growth = augments::Growth {
            unstable_tiny: self.unstable_tiny,
            stacks: self.stacks,
            chaos_done: self.takedowns >= augments::CHAOS_TAKEDOWNS,
            hyper: self.hyper,
            anvil: self.anvil,
            insight: self.insight_until.0 != 0,
            tally: self.gear.tally,
            light: self.light,
        };
        (self.level, self.items, self.augments, growth)
    }

    /// Swap two inventory slots and their charges. The undo history swaps them too, so undoing
    /// a trade afterwards keeps the new arrangement.
    pub fn swap_items(&mut self, a: usize, b: usize) {
        if a >= INVENTORY || b >= INVENTORY || a == b {
            return;
        }
        self.items.swap(a, b);
        self.charges.swap(a, b);
        self.gear.ready.swap(a, b);
        for t in &mut self.undo[..self.undo_len as usize] {
            t.items.swap(a, b);
            t.charges.swap(a, b);
        }
    }

    fn push_trade(&mut self, t: Trade) {
        if self.undo_len as usize == UNDO {
            self.undo.copy_within(1.., 0);
            self.undo_len -= 1;
        }
        self.undo[self.undo_len as usize] = t;
        self.undo_len += 1;
    }
}

pub const MAX_LEVEL: u8 = 18;

/// Experience from `level` to the next (02/01 §6 *(start)*): 280 at level 1, +100 per level.
pub fn xp_to_next(level: u8) -> u32 {
    180 + 100 * level as u32
}

/// Match rules that prediction must know too (sent in the welcome).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rules {
    pub start_level: u8,
    pub start_gold: f32,
    /// Gold per second for every champion.
    pub passive_gold: f32,
    /// Ability ranks are learned with points (else every ability is rank 1).
    pub ranked: bool,
    /// Augment drafts (ARAM: Mayhem, 06 §3).
    pub augments: bool,
    /// Hyper (06 §2): basic abilities and attacks much faster.
    pub hyper: bool,
    /// Mayhem: Horde: shared PvE rewards and drafts at wave milestones.
    pub horde: bool,
}

impl Rules {
    /// Sandboxes: level 1, every ability at rank 1, no economy.
    pub const SANDBOX: Rules = Rules {
        start_level: 1,
        start_gold: 0.0,
        passive_gold: 0.0,
        ranked: false,
        augments: false,
        hyper: false,
        horde: false,
    };
    /// ARAM (06 §2): a quick start and faster gold *(start values)*.
    pub const ARAM: Rules = Rules {
        start_level: 3,
        start_gold: 1400.0,
        passive_gold: 4.0,
        ranked: true,
        augments: false,
        hyper: false,
        horde: false,
    };
    /// ARAM: Mayhem (06 §2): ARAM with augment drafts.
    pub const MAYHEM: Rules = Rules { augments: true, ..Rules::ARAM };
    /// ARAM: Mayhem under Hyper rules: the stress mode (M3 exit).
    pub const HYPER: Rules = Rules { hyper: true, ..Rules::MAYHEM };
    pub const HORDE: Rules = Rules { horde: true, ..Rules::MAYHEM };
    /// Classic 5v5 on Crossroads (M4): level 1, a starting purse for a first item and potion,
    /// and the reference 5v5's passive income (20.4 gold per 10 s).
    pub const CLASSIC: Rules = Rules {
        start_level: 1,
        start_gold: 500.0,
        passive_gold: 2.04,
        ranked: true,
        augments: false,
        hyper: false,
        horde: false,
    };

    pub fn progress(&self) -> Progress {
        if !self.ranked {
            return Progress { gold: self.start_gold, ..Progress::SANDBOX };
        }
        Progress {
            level: self.start_level,
            gold: self.start_gold,
            ranks: [0; 4],
            points: self.start_level,
            hyper: self.hyper,
            ..Progress::SANDBOX
        }
    }
}

/// Hyper (06 §2) *(start values)*: ability haste for Q, W and E, and bonus attack speed.
pub const HYPER_HASTE: f32 = 300.0;
pub const HYPER_ATTACK_SPEED: f32 = 0.5;

/// Most waypoints a path keeps; longer paths are re-planned when they run out.
pub const MAX_PATH: usize = 12;

/// An any-angle path toward the current move goal (from [`Map::find_path`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Path {
    pub points: [Vec2; MAX_PATH],
    pub len: u8,
    pub next: u8,
    /// The last point is the final destination (else the path was truncated).
    pub complete: bool,
}

impl Path {
    pub const EMPTY: Path = Path { points: [Vec2::ZERO; MAX_PATH], len: 0, next: 0, complete: true };

    fn from_points(points: &[Vec2]) -> Path {
        let mut p = Path::EMPTY;
        let n = points.len().min(MAX_PATH);
        p.points[..n].copy_from_slice(&points[..n]);
        p.len = n as u8;
        p.complete = points.len() <= MAX_PATH;
        p
    }

    pub fn waypoints(&self) -> &[Vec2] {
        &self.points[self.next as usize..self.len as usize]
    }

    pub(crate) fn goal(&self) -> Option<Vec2> {
        (self.len > 0).then(|| self.points[self.len as usize - 1])
    }
}

/// Everything client prediction needs to reproduce a unit bit-exactly (sent lossless for the
/// own champion, 03b §6).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UnitState {
    pub pos: Vec2,
    pub order: Order,
    pub move_speed: f32,
    /// Waypoints toward the order's goal, around walls.
    pub path: Path,
    /// Temporary waypoint around blocking units, taken before resuming the path.
    pub detour: Option<Vec2>,
    /// Consecutive ticks of poor progress while moving.
    pub stuck: u8,
    pub cast: Option<Cast>,
    pub attack: Option<AttackWindup>,
    /// When the next basic attack may start (the attack timer, 02 §7).
    pub attack_ready_at: SimTime,
    pub dash: Option<DashMove>,
    pub stunned_until: SimTime,
    pub rooted_until: SimTime,
    /// Movement slow in percent, active until `slowed_until`.
    pub slow: u8,
    pub slowed_until: SimTime,
    /// When each slot (Q W E R D F) is off cooldown.
    pub cooldowns: [SimTime; SLOTS],
    pub health: f32,
    /// Shield points (Barrier), valid until `shield_until`.
    pub shield: f32,
    pub shield_until: SimTime,
    /// Dead until this instant (then respawns at home).
    pub respawn_at: Option<SimTime>,
    pub progress: Progress,
    /// A cast that repeats at `at` (the Echo augment, M3).
    pub echo: Option<EchoCast>,
    /// Spellblade is armed until this instant.
    pub spellblade_until: SimTime,
    /// Unit vector the unit faces (10 §3): snaps to its path, its attack target and its aim.
    pub facing: Vec2,
    /// An ability's follow-through in progress.
    pub recovery: Option<Recovery>,
    /// The input buffer: a cast waiting for the current action to end.
    pub buffered: Option<BufferedCast>,
    /// Basic attacks started (wrapping): picks the attack animation, the same on every client.
    pub attacks: u8,
    /// A consumable healing over time: this much health a second until `potion_until`.
    pub potion_rate: f32,
    pub potion_until: SimTime,
    /// Recalling (01 §12): home to the fountain at this instant, unless something cancels it
    /// first. 0 when not recalling.
    pub recall_until: SimTime,
    /// Timed item effects (18): Wounds, burns, Sunder, speed buffs, stasis.
    pub fx: crate::gear::Fx,
    /// The resource (01 §9): mana or energy spent (0 is a full pool), or rage built up
    /// (`champion::Resource`). Always 0 for a costless kit.
    pub resource: f32,
    /// What the champion's kit is in the middle of (25): recasts, stealth, forms, rings.
    pub kit: Kit,
}

/// A cast waiting to repeat (Echo): lines fly again from the caster's position then, areas land
/// on the same point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EchoCast {
    pub slot: u8,
    pub dir: Vec2,
    pub point: Vec2,
    pub at: SimTime,
    pub seq: u32,
    pub variant: u8,
}

impl UnitState {
    pub fn new(pos: Vec2, move_speed: f32) -> Self {
        Self {
            pos,
            order: Order::Idle,
            move_speed,
            path: Path::EMPTY,
            detour: None,
            stuck: 0,
            cast: None,
            attack: None,
            attack_ready_at: SimTime(0),
            dash: None,
            stunned_until: SimTime(0),
            rooted_until: SimTime(0),
            slow: 0,
            slowed_until: SimTime(0),
            cooldowns: [SimTime(0); SLOTS],
            health: 0.0,
            shield: 0.0,
            shield_until: SimTime(0),
            respawn_at: None,
            progress: Progress::SANDBOX,
            echo: None,
            spellblade_until: SimTime(0),
            facing: Vec2::new(1.0, 0.0),
            recovery: None,
            buffered: None,
            attacks: 0,
            potion_rate: 0.0,
            potion_until: SimTime(0),
            recall_until: SimTime(0),
            fx: crate::gear::Fx::NONE,
            resource: 0.0,
            kit: Kit::NONE,
        }
    }

    /// Over walls and units right now (its end lands it, so the flag is exact).
    pub fn flying(&self) -> bool {
        self.kit.flying_until.0 != 0
    }

    /// Recalling right now.
    pub fn recalling(&self) -> bool {
        self.recall_until != SimTime(0)
    }

    pub fn alive(&self) -> bool {
        self.respawn_at.is_none()
    }

    /// Where the unit is currently heading (detour first, then the path), if anywhere.
    pub fn heading(&self) -> Option<Vec2> {
        if let Some(d) = self.detour {
            return Some(d);
        }
        match self.order {
            Order::Idle => None,
            _ => self.path.waypoints().first().copied(),
        }
    }

    /// Replace the order (a command or AI decision) and plan the route on `map`.
    pub fn set_order(&mut self, order: Order, map: &Map) {
        self.order = order;
        self.detour = None;
        self.stuck = 0;
        self.route(map);
    }

    /// (Re)plan the path from the current position toward the order's goal. Attack orders
    /// plan toward their target's position when the timeline next looks at it.
    fn route(&mut self, map: &Map) {
        self.path = match self.order {
            // As the crow flies.
            Order::MoveTo(q) | Order::AttackMove(q) if self.flying() => Path::from_points(&[q.to_vec2()]),
            Order::MoveTo(q) | Order::AttackMove(q) => Path::from_points(&map.find_path(self.pos, q.to_vec2())),
            Order::Idle | Order::Attack(_) => Path::EMPTY,
        };
        if matches!(self.order, Order::MoveTo(_) | Order::AttackMove(_)) && self.path.len == 0 {
            self.order = Order::Idle; // unreachable
        }
    }

    /// Movement speed at `at`, after item speed buffs and any slow (then the soft caps and
    /// floor, 02 §9).
    pub fn speed_at(&self, at: SimTime) -> f32 {
        let (mut mul, flat) = self.fx.speed(at);
        if self.kit.stealthed(at) {
            mul += self.kit.stealth_haste as f32 / 100.0;
        }
        if self.kit.formed(at) {
            mul += self.kit.form.speed_pct as f32 / 100.0;
        }
        let slowed = self.slow > 0 && self.slowed_until > at;
        if !slowed && mul == 1.0 && flat == 0.0 {
            return self.move_speed;
        }
        let slow = if slowed { 1.0 - self.slow as f32 / 100.0 } else { 1.0 };
        crate::combat::soft_capped_move_speed((self.move_speed + flat) * mul * slow)
    }

    /// Apply a slow: the strongest one applies; an equal one extends it (02 §9).
    pub fn apply_slow(&mut self, pct: u8, until: SimTime, at: SimTime) {
        if self.slowed_until <= at || pct > self.slow {
            (self.slow, self.slowed_until) = (pct, until);
        } else if pct == self.slow {
            self.slowed_until = self.slowed_until.max(until);
        }
    }

    pub fn can_move(&self, at: SimTime) -> bool {
        self.alive()
            && self.cast.is_none_or(|c| c.mobile)
            && self.recovery.is_none_or(|r| r.until <= at)
            && self.attack.is_none()
            && self.dash.is_none()
            && self.stunned_until <= at
            && self.rooted_until <= at
            && self.kit.ride == UnitId(0)
    }

    /// Whether `slot` could be cast at `at` (alive, not stunned, not busy, off cooldown).
    pub fn can_cast(&self, at: SimTime, slot: u8) -> bool {
        let learned = self.progress.ranks.get(slot as usize).is_none_or(|r| *r > 0);
        learned
            && self.alive()
            && self.cast.is_none()
            && self.dash.is_none()
            && self.stunned_until <= at
            && !self.kit.held
            && match (slot, self.kit.stolen) {
                // A stolen ultimate: once, whatever R's own cooldown.
                (3, Some(_)) => self.kit.loaded(at) || self.kit.stage_at(3, at) > 0,
                _ => self.cooldowns.get(slot as usize).is_some_and(|c| *c <= at) || self.kit.stage_at(slot, at) > 0,
            }
    }

    /// An attack windup cancelled by a new order resets the attack timer, with no damage (02 §7).
    pub(crate) fn cancel_attack(&mut self, at: SimTime) {
        if self.attack.take().is_some() {
            self.attack_ready_at = at;
        }
    }

    /// A move or stop ends the soft part of a follow-through (the hard lock holds).
    fn end_soft_recovery(&mut self, at: SimTime) {
        if !self.hard_locked(at) {
            self.recovery = None;
        }
    }

    /// Inside a follow-through's hard lock at `at`.
    pub fn hard_locked(&self, at: SimTime) -> bool {
        self.recovery.is_some_and(|r| r.hard_until > at)
    }

    /// Inside a follow-through at `at` (soft or hard).
    pub fn recovering(&self, at: SimTime) -> bool {
        self.recovery.is_some_and(|r| r.until > at)
    }

    /// Enter an action's follow-through at `t` (skipped at once by a unit that's walking on).
    fn start_recovery(&mut self, timing: Timing, t: SimTime) {
        if timing.follow_through.0 == 0 {
            return;
        }
        self.recovery = Some(Recovery { hard_until: t.plus(timing.hard_lock), until: t.plus(timing.follow_through) });
        self.settle_recovery(t);
    }

    /// Face along `dir` (ignored when zero).
    pub(crate) fn face(&mut self, dir: Vec2) {
        let n = dir.normalize_or_zero();
        if n != Vec2::ZERO {
            self.facing = n;
        }
    }

    /// The soft part of a follow-through ends when the unit has somewhere to go (a move or
    /// attack-move order with a heading): an active player never waits for it (10 §4.1).
    fn settle_recovery(&mut self, at: SimTime) {
        if let Some(r) = self.recovery
            && (r.until <= at
                || (r.hard_until <= at
                    && matches!(self.order, Order::MoveTo(_) | Order::AttackMove(_))
                    && self.heading().is_some()))
        {
            self.recovery = None;
        }
    }

    /// Advance by `dt` seconds toward the current heading at constant speed (instant turns,
    /// R01 §2), blocked by `obstacles` and the map's walls. A `halt` circle (attack range
    /// around a target) stops the move where it enters the circle. Returns
    /// `(desired, achieved, fraction of dt used)`.
    #[allow(clippy::too_many_arguments)]
    pub fn advance(
        &mut self,
        dt: f32,
        radius: f32,
        obstacles: &[Obstacle],
        map: &Map,
        halt: Option<(Vec2, f32)>,
        fixtures: &[crate::terrain::Fixture],
        team: Team,
        at: SimTime,
    ) -> (f32, f32, f32) {
        if dt <= 0.0 {
            return (0.0, 0.0, 1.0);
        }
        let Some(target) = self.heading() else { return (0.0, 0.0, 1.0) };
        if let Some((c, reach)) = halt
            && (self.pos - c).length_sq() <= reach * reach
        {
            return (0.0, 0.0, 1.0);
        }
        let to = target - self.pos;
        let dist = to.length();
        self.face(to);
        // A tide on the ground carries it, or holds it up.
        let drift = crate::anchor::current(fixtures, team, self.pos, to.normalize_or_zero(), at);
        let step = self.speed_at(at) * drift * dt;
        let (mut delta, mut arrives) = if step >= dist { (to, true) } else { (to * (step / dist), false) };
        let mut used = 1.0;
        if let Some((c, reach)) = halt
            && let Some(tau) = first_contact(self.pos, self.pos + delta, c, c, reach)
            && tau < 1.0
        {
            delta = delta * tau;
            arrives = false;
            used = tau;
        }
        let new_pos = if self.flying() {
            if map.in_bounds(self.pos + delta, radius) { self.pos + delta } else { self.pos }
        } else {
            let near = map.edges_within(self.pos, delta.length() + radius + 2.0);
            constrained_move(self.pos, delta, radius, obstacles, &near)
        };
        let new_pos =
            self.kit.leashes.iter().fold(new_pos, |to, l| {
                l.hold(self.pos, to, at, |p| map.walkable(p, radius) && map.in_bounds(p, radius))
            });
        let achieved = (new_pos - self.pos).length();
        self.pos = new_pos;
        if arrives && new_pos == target {
            self.stuck = 0;
            if self.detour.is_some() {
                // Off the planned path now: re-plan from here.
                self.detour = None;
                self.route(map);
            } else {
                self.path.next += 1;
                if self.path.next >= self.path.len {
                    if matches!(self.order, Order::Attack(_)) {
                        self.path = Path::EMPTY; // the target moved on: re-plan toward it
                    } else if self.path.complete {
                        self.order = Order::Idle;
                        self.path = Path::EMPTY;
                    } else {
                        self.route(map);
                    }
                }
            }
        }
        (delta.length(), achieved, used)
    }

    /// One dash segment of `dt` seconds.
    fn dash_advance(&mut self, dt: f32, radius: f32, map: &Map) {
        let Some(d) = self.dash else { return };
        if d.mode != DashMode::Slide {
            return self.dash_through(d, dt, radius, map);
        }
        let rest = d.to - self.pos;
        let len = rest.length();
        let step = d.speed * dt;
        let delta = if step >= len { rest } else { d.dir * step };
        let near = map.edges_within(self.pos, delta.length() + radius + 2.0);
        self.pos = constrained_move(self.pos, delta, radius, &[], &near);
    }

    /// Bit-exact equality: what prediction reconciliation compares.
    pub fn bits_eq(&self, other: &Self) -> bool {
        let (mut a, mut b) = (Vec::with_capacity(256), Vec::with_capacity(256));
        self.hash_into(&mut a);
        other.hash_into(&mut b);
        a == b
    }

    /// Serialize every field (state hash and [`Self::bits_eq`]).
    pub fn hash_into(&self, h: &mut impl StateSink) {
        h.write_f32(self.pos.x);
        h.write_f32(self.pos.y);
        h.write_f32(self.move_speed);
        match self.order {
            Order::Idle => h.write_u8(0),
            Order::MoveTo(q) => {
                h.write_u8(1);
                h.write_u16(q.x);
                h.write_u16(q.y);
            }
            Order::Attack(id) => {
                h.write_u8(2);
                h.write_u32(id.0);
            }
            Order::AttackMove(q) => {
                h.write_u8(3);
                h.write_u16(q.x);
                h.write_u16(q.y);
            }
        }
        h.write_u8(self.path.len);
        h.write_u8(self.path.next);
        h.write_u8(self.path.complete as u8);
        for p in &self.path.points[..self.path.len as usize] {
            h.write_f32(p.x);
            h.write_f32(p.y);
        }
        match self.detour {
            None => h.write_u8(0),
            Some(d) => {
                h.write_u8(1);
                h.write_f32(d.x);
                h.write_f32(d.y);
            }
        }
        h.write_u8(self.stuck);
        match self.cast {
            None => h.write_u8(0),
            Some(c) => {
                h.write_u8(1);
                h.write_u8(c.slot);
                h.write_f32(c.dir.x);
                h.write_f32(c.dir.y);
                h.write_f32(c.point.x);
                h.write_f32(c.point.y);
                h.write_u64(c.fire_at.0);
                h.write_u32(c.seq);
                h.write_u8(c.mobile as u8 | c.variant << 1);
            }
        }
        match self.attack {
            None => h.write_u8(0),
            Some(a) => {
                h.write_u8(1);
                h.write_u32(a.target.0);
                h.write_u64(a.fire_at.0);
            }
        }
        h.write_u64(self.attack_ready_at.0);
        match self.dash {
            None => h.write_u8(0),
            Some(d) => {
                h.write_u8(1);
                h.write_f32(d.dir.x);
                h.write_f32(d.dir.y);
                h.write_f32(d.to.x);
                h.write_f32(d.to.y);
                h.write_f32(d.speed);
                h.write_u64(d.end_at.0);
                h.write_u64(d.recover.0);
                match d.strike {
                    None => h.write_u8(0),
                    Some((id, slot)) => {
                        h.write_u8(1);
                        h.write_u32(id.0);
                        h.write_u8(slot | d.variant << 4);
                    }
                }
                if d.mode != DashMode::Slide {
                    h.write_u8(0xD0 | d.mode as u8);
                }
            }
        }
        h.write_u64(self.stunned_until.0);
        h.write_u64(self.rooted_until.0);
        h.write_u8(self.slow);
        h.write_u64(self.slowed_until.0);
        for c in self.cooldowns {
            h.write_u64(c.0);
        }
        h.write_f32(self.health);
        h.write_f32(self.shield);
        h.write_u64(self.shield_until.0);
        match self.respawn_at {
            None => h.write_u8(0),
            Some(t) => {
                h.write_u8(1);
                h.write_u64(t.0);
            }
        }
        self.progress.hash_into(h);
        match self.echo {
            None => h.write_u8(0),
            Some(e) => {
                h.write_u8(1);
                h.write_u8(e.slot | e.variant << 4);
                h.write_f32(e.dir.x);
                h.write_f32(e.dir.y);
                h.write_f32(e.point.x);
                h.write_f32(e.point.y);
                h.write_u64(e.at.0);
                h.write_u32(e.seq);
            }
        }
        h.write_u64(self.spellblade_until.0);
        h.write_f32(self.facing.x);
        h.write_f32(self.facing.y);
        match self.recovery {
            None => h.write_u8(0),
            Some(r) => {
                h.write_u8(1);
                h.write_u64(r.hard_until.0);
                h.write_u64(r.until.0);
            }
        }
        match self.buffered {
            None => h.write_u8(0),
            Some(b) => {
                h.write_u8(1);
                h.write_u8(b.slot);
                h.write_u16(b.target.x);
                h.write_u16(b.target.y);
                h.write_u32(b.seq);
            }
        }
        h.write_u8(self.attacks);
        h.write_f32(self.potion_rate);
        h.write_u64(self.potion_until.0);
        // Not recalling hashes as before recall existed.
        if self.recalling() {
            h.write_u64(self.recall_until.0);
        }
        self.fx.hash_into(h);
        // A full pool (or a costless kit) hashes as before resources existed.
        if self.resource != 0.0 {
            h.write_f32(self.resource);
        }
        self.kit.hash_into(h);
    }
}

/// Server-side decision making for units without a player.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Brain {
    /// Walk back and forth between two points (minion-dummy waves, M1 sandbox).
    Patrol { a: QPoint, b: QPoint, toward_b: bool },
    /// Fire the turret shot at the nearest enemy champion in range (the dodge rig, 03 §14).
    /// Half the shots aim at the target's position, half lead its movement.
    RigTurret { range: u16 },
    /// Lane minion: walk the team's lane, fight what it meets (01 §4).
    Laner { lane: u8, next: u8 },
    /// Lane turret (01 §3): keeps its target while valid; `heat` counts consecutive shots at
    /// champions (each one hits harder) until it cools at `cools_at`.
    Tower { heat: u8, cools_at: SimTime },
    /// Jungle monster: stands at `home` until its camp (`Layout::camps` index) is attacked
    /// (`jungle::monster_think`).
    Monster { camp: u8, home: QPoint },
    /// A ward: gone at `expires` (0: never).
    Ward { expires: SimTime },
    /// A summon (`kit::summon_think`): fights near its owner or where it was sent.
    Summon,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Unit {
    pub id: UnitId,
    pub kind: UnitKind,
    pub owner: Option<PlayerId>,
    pub team: Team,
    pub state: UnitState,
    /// Unit-vs-unit movement blocking (D11). Zero = doesn't collide.
    pub collision_radius: f32,
    /// Hitbox for abilities and targeting.
    pub gameplay_radius: f32,
    pub brain: Option<Brain>,
    pub champion: Option<ChampionId>,
    pub stats: Stats,
    /// Respawn point.
    pub home: Vec2,
    /// Basic attack (champions, lane minions, turrets).
    pub attack: Option<AttackSpec>,
    /// Structures: destruction order within the team (01 §3); 0 for everything else.
    pub tier: u8,
    /// A structure behind one that still stands: can't be hurt. Recomputed every tick.
    pub protected: bool,
    /// The lane a lane structure stands in (`Placement::lane`).
    pub lane: u8,
    /// Turret plates left (`lane::PLATES`; outer turrets on maps with plating, until 14:00).
    pub plates: u8,
    /// A jungle monster's kind.
    pub monster: Option<crate::jungle::MonsterKind>,
    /// A ward's kind, and the champion who placed it.
    pub ward: Option<crate::wards::WardKind>,
    pub placed_by: Option<UnitId>,
    /// Damage from champions is multiplied by this (structures, late in a match: D55).
    /// Recomputed every tick; 1 for everything else.
    pub champion_damage_taken: f32,
    /// What the mode makes of this champion's damage, dealt and taken (`champion::one_lane`).
    pub mode_amp: (f32, f32),
    /// The level, items and augments `stats` and `attack` were computed for (champions:
    /// recomputed when any of them changes).
    pub stats_for: StatsKey,
    /// In stasis (Encase, 18 §4) or riding inside an ally (25): untargetable. Recomputed every
    /// tick from `state`.
    pub encased: bool,
    /// A wall is within the reach its passive asks for (Bedrock, Vantage). Recomputed every tick.
    pub by_wall: bool,
    /// This much (%) of what it suffers goes to the friend at the other end of its thread
    /// (`tie::mark`). Recomputed every tick.
    pub bear: u8,
    /// What a kit's unit is (`UnitKind::Summon`).
    pub summon: Option<Summon>,
    /// The form `stats` and `attack` were computed for, and whether with bare hands (the anchor
    /// out of them).
    formed: bool,
    bare: bool,
    /// Whose ground holds it where it stands (`anchor::held`): nothing pushes or pulls it.
    /// Recomputed every tick, on the server.
    pub held_by: Option<UnitId>,
}

impl Unit {
    /// Whether `slot` could be cast at `at`: `UnitState::can_cast`, and its cost affordable
    /// (01 §9, D75). What bots and the HUD should ask; a costless kit's answer is the state's.
    pub fn can_cast(&self, at: SimTime, slot: u8) -> bool {
        let st = &self.state;
        if !st.can_cast(at, slot) {
            return false;
        }
        if st.kit.stage_at(slot, at) > 0 {
            return true; // a recast is paid for
        }
        if st.kit.strung_until <= at && matches!(self.ability(slot).map(|a| a.effect), Some(Effect::Haul(_))) {
            return false; // no thread to pull on
        }
        let Some(r) = self.champion.map(|c| c.def().resource) else { return true };
        let cost = r.cost(slot);
        cost <= 0.0 || r.available(st.resource, st.health, st.progress.level) >= cost
    }

    /// A unit with no brain, owner or champion, at full health.
    pub fn new(id: UnitId, kind: UnitKind, team: Team, pos: Vec2, radii: (f32, f32), stats: Stats) -> Unit {
        let mut state = UnitState::new(pos, stats.move_speed);
        state.health = stats.max_health;
        Unit {
            id,
            kind,
            owner: None,
            team,
            state,
            collision_radius: radii.0,
            gameplay_radius: radii.1,
            brain: None,
            champion: None,
            stats,
            home: pos,
            attack: None,
            tier: 0,
            protected: false,
            lane: 0,
            plates: 0,
            monster: None,
            ward: None,
            placed_by: None,
            champion_damage_taken: 1.0,
            mode_amp: (1.0, 1.0),
            stats_for: (1, [0; INVENTORY], [0; augments::SLOTS], augments::Growth::NONE),
            encased: false,
            by_wall: false,
            bear: 0,
            summon: None,
            formed: false,
            bare: false,
            held_by: None,
        }
    }

    /// The ability in `slot`: a champion's kit and utility spells, or the turret's shot.
    pub fn ability(&self, slot: u8) -> Option<Ability> {
        if slot == 5
            && self.champion.is_some()
            && let Some(spell) = self.state.progress.f_spell()
        {
            return Some(spell);
        }
        if slot == 3
            && let Some(from) = self.state.kit.stolen
        {
            return from.ability(3).map(crate::bonds::stolen);
        }
        match (self.champion, self.kind) {
            (Some(c), _) => c.ability(slot),
            (None, UnitKind::RigTurret) if slot == 0 => Some(TURRET_SHOT),
            _ => None,
        }
    }

    /// Which of `slot`'s effects a cast at `at` would be (`ability::variant`): the open recast
    /// stage, on the beat or not, or the white-hot one when the furnace is full (the planted one
    /// while the anchor stands).
    pub fn variant_at(&self, slot: u8, at: SimTime) -> u8 {
        let kit = &self.state.kit;
        let Some(a) = self.ability(slot) else { return variant::BASE };
        let stage = kit.stage_at(slot, at);
        if stage > 0 {
            // `stage_from` is `gap` after the last cast.
            let last = kit.stage_from[slot as usize].0.saturating_sub(a.recast.gap.0);
            let since = at.0.saturating_sub(last);
            let on_beat = a.recast.has_beat() && (a.recast.beat_from.0..=a.recast.beat_to.0).contains(&since);
            return stage | if on_beat { variant::ON_BEAT } else { 0 };
        }
        let passive = self.champion.map_or(Passive::None, |c| c.def().passive);
        // A furnace heats Q, W and E; an anchor carries R too.
        let slots = if matches!(passive, Passive::DeadWeight { .. }) { 4 } else { 3 };
        let other = slot < slots && a.empowered.is_some() && kit.empowers(passive, at);
        if other { variant::EMPOWERED } else { variant::BASE }
    }

    /// The ability in `slot` as a cast at `at` would be: what aiming, bots and tooltips ask.
    pub fn ability_now(&self, slot: u8, at: SimTime) -> Option<Ability> {
        self.ability(slot).map(|a| a.at(self.variant_at(slot, at)))
    }

    /// The ability in `slot` as `variant` casts it.
    pub fn ability_at(&self, slot: u8, variant: u8) -> Option<Ability> {
        self.ability(slot).map(|a| a.at(variant))
    }

    /// What everything that picks targets takes it for: a double for a champion.
    pub fn seeming(&self) -> UnitKind {
        match self.summon {
            Some(s) if s.kind == SummonKind::Effigy => UnitKind::Champion,
            _ => self.kind,
        }
    }

    pub fn attack_spec(&self) -> Option<AttackSpec> {
        let mut a = self.attack?;
        if self.by_wall
            && let Some((Passive::Vantage { bonus, .. }, _)) =
                gear::of(self).find(|p| matches!(p, Passive::Vantage { .. }))
        {
            a.range += bonus;
        }
        Some(a)
    }

    /// Champions: recompute stats and attack from the level and items in the progression
    /// state (02 §10 stat stack), if they changed. Current health rises with max health and
    /// is capped by it. Returns whether anything was recomputed.
    pub fn refresh_stats(&mut self) -> bool {
        let Some(c) = self.champion else { return false };
        let key = self.state.progress.stats_key();
        let formed = self.state.kit.form_until.0 != 0;
        let bare = self.state.kit.planted().is_some();
        if key == self.stats_for && formed == self.formed && bare == self.bare {
            return false;
        }
        let (mut stats, mut attack) = items::champion_stats(c.def(), &key);
        if formed {
            shape(&self.state.kit.form, &mut stats, &mut attack);
        }
        if bare {
            mooring::bare_hands(c, &mut stats, &mut attack);
        }
        self.gameplay_radius = CHAMPION_GAMEPLAY_RADIUS * augments::scale(augments::form(&key.2, key.3.unstable_tiny));
        if self.state.alive() {
            self.state.health =
                (self.state.health + (stats.max_health - self.stats.max_health).max(0.0)).min(stats.max_health);
        }
        self.stats = stats;
        self.attack = Some(attack);
        self.state.move_speed = stats.move_speed;
        self.stats_for = key;
        self.formed = formed;
        self.bare = bare;
        true
    }

    /// Recompute stats for the progression state now, without touching health (prediction
    /// re-syncs, spawns).
    pub fn reset_stats(&mut self) {
        let Some(c) = self.champion else { return };
        let key = self.state.progress.stats_key();
        let formed = self.state.kit.form_until.0 != 0;
        let bare = self.state.kit.planted().is_some();
        let (mut stats, mut attack) = items::champion_stats(c.def(), &key);
        if formed {
            shape(&self.state.kit.form, &mut stats, &mut attack);
        }
        if bare {
            mooring::bare_hands(c, &mut stats, &mut attack);
        }
        self.formed = formed;
        self.bare = bare;
        self.gameplay_radius = CHAMPION_GAMEPLAY_RADIUS * augments::scale(augments::form(&key.2, key.3.unstable_tiny));
        self.stats = stats;
        self.attack = Some(attack);
        self.stats_for = key;
    }

    /// Can be hit by skillshots, areas and attacks: alive, not a protected structure, not the
    /// dodge rig's shooter or a relic.
    pub fn targetable(&self) -> bool {
        !matches!(self.kind, UnitKind::RigTurret | UnitKind::Relic)
            && self.state.alive()
            && !self.protected
            && !self.encased
            && self.summon.is_none_or(|s| s.kind.solid())
    }
}

/// A form's changes to stats and the basic attack.
fn shape(f: &crate::ability::FormSpec, stats: &mut Stats, attack: &mut AttackSpec) {
    let up = |pct: u8| 1.0 + pct as f32 / 100.0;
    stats.attack_damage *= up(f.attack_damage_pct);
    let hide = up(f.resist_pct) - f.frail_pct as f32 / 100.0;
    stats.armor *= hide;
    stats.magic_resist *= hide;
    attack.attack_speed *= up(f.attack_speed_pct);
    attack.range += f.reach;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CommandKind {
    MoveTo(QPoint),
    Stop,
    /// Cast the ability in `slot` (0–5 = Q W E R D F) toward a ground point.
    Cast {
        slot: u8,
        target: QPoint,
    },
    /// Basic-attack a unit (chasing it into range).
    Attack(UnitId),
    AttackMove(QPoint),
    /// Spend an ability point on slot 0–3 (Q W E R).
    LevelUp(u8),
    /// Buy an item by id (recipes consume their components).
    Buy(u8),
    /// Sell the item in an inventory slot (0–5).
    Sell(u8),
    /// Undo the last buy or sell while the shop is still open.
    Undo,
    /// Keep choice 0–2 of the open augment draft.
    PickAugment(u8),
    /// Replace choice 0–2 of the open draft (each once per draft).
    RerollAugment(u8),
    /// Use the active of the item in an inventory slot (0–5): drink a potion.
    UseItem(u8),
    /// Buy a Stat Anvil (Mayhem, level 9+, 750 gold, while shopping): it offers three stats.
    BuyAnvil,
    /// Keep choice 0–2 of the open anvil.
    PickAnvil(u8),
    /// Channel home to the fountain (01 §12): `RECALL`, cancelled by moving, attacking,
    /// casting, using an item, stopping, crowd control or damage.
    Recall,
    /// Take utility spell `ability::SPELL_*` in the F slot (while shopping). The spell starts
    /// on at least `SPELL_SWAP_COOLDOWN`, so swapping never resets a cooldown.
    ChooseSpell(u8),
    /// Use the trinket at a point: place a stealth ward (the totem) or sweep (the lens).
    UseTrinket(QPoint),
    /// Use the item in an inventory slot at a point: place a control ward.
    UseItemAt {
        slot: u8,
        target: QPoint,
    },
    /// Take trinket `wards::TRINKET_*` (while shopping).
    ChooseTrinket(u8),
    /// Swap inventory slots `a` and `b` (0–5), charges with them: rearranging the item bar,
    /// anywhere and any time.
    SwapItems {
        a: u8,
        b: u8,
    },
}

/// Swapping the F spell puts it on at least this cooldown.
pub const SPELL_SWAP_COOLDOWN: SimDuration = SimDuration::from_millis(15_000);

/// A player command, applied at `tick` at sub-tick position `sub` (03a §3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Command {
    pub player: PlayerId,
    pub seq: u32,
    pub tick: Tick,
    pub sub: SubTick,
    pub kind: CommandKind,
}

/// An analytic line missile (03a §6): position is a closed-form function of these fields.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Missile {
    pub id: u32,
    pub owner: UnitId,
    pub team: Team,
    pub origin: Vec2,
    pub dir: Vec2,
    pub spec: LineSkillshot,
    pub spawn_at: SimTime,
    /// Sequence number of the cast command (lets the caster's client match its prediction).
    pub cast_seq: u32,
    /// Raw damage, from the caster's stats at fire time.
    pub power: f32,
    /// Index within the cast's volley (Multishot), plus `augments::ECHO_SHOT` for an echo.
    pub shot: u8,
    /// The ability slot that fired it (0–5).
    pub slot: u8,
    /// The item whose active fired it (0: an ability).
    pub item: u8,
    /// Which of the ability's effects it is (`ability::variant`).
    pub variant: u8,
    /// Its arc (`flight::arc`): how far left it leans, and how that bends back (0: straight).
    pub lean: f32,
    pub bend: f32,
    /// How many times this shot was sent on (off a wall, to the next enemy, split).
    pub leg: u8,
    /// Which time around: units hit on one pass can be hit again on the next.
    pub pass: u8,
}

impl Missile {
    fn life(&self) -> f32 {
        crate::flight::time_to(self.spec.speed, self.spec.flight.accel, self.spec.range)
    }

    pub fn end_at(&self) -> SimTime {
        SimTime(self.spawn_at.0 + (self.life() * SUBTICKS_PER_SECOND as f32) as u64)
    }

    /// How far along its aim it has come at `t`.
    pub fn travelled_at(&self, t: SimTime) -> f32 {
        let s = t.secs_since(self.spawn_at).min(self.life());
        crate::flight::travelled(self.spec.speed, self.spec.flight.accel, s)
    }

    /// Its speed once it has come `x` along.
    pub fn speed_at(&self, x: f32) -> f32 {
        let a = self.spec.flight.accel;
        if a == 0.0 { self.spec.speed } else { (self.spec.speed * self.spec.speed + 2.0 * a * x).sqrt() }
    }

    /// Center position at `t`, clamped to the missile's lifetime.
    pub fn position_at(&self, t: SimTime) -> Vec2 {
        self.origin + crate::flight::offset(self.dir, self.lean, self.bend, self.travelled_at(t))
    }

    /// Which way it flies at `t`.
    pub fn heading_at(&self, t: SimTime) -> Vec2 {
        crate::flight::heading(self.dir, self.lean, self.bend, self.travelled_at(t))
    }

    /// Earliest contact in `[a, b]` with a target moving linearly from `q0` (at `s0`) to `q1`
    /// (at `s0 + 1 tick`). The exact rule the server uses, shared with client display code.
    pub fn first_hit(&self, a: SimTime, b: SimTime, s0: SimTime, q0: Vec2, q1: Vec2, radius: f32) -> Option<SimTime> {
        if a > b {
            return None;
        }
        let at = |t: SimTime| q0.lerp(q1, (t.0 - s0.0) as f32 / SUBTICKS as f32);
        let tau = first_contact(self.position_at(a), self.position_at(b), at(a), at(b), self.spec.radius + radius)?;
        Some(SimTime(a.0 + (tau * (b.0 - a.0) as f32) as u64))
    }
}

/// A delayed ground AoE on its way to detonation (telegraphed from `spawn_at`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub id: u32,
    pub owner: UnitId,
    pub team: Team,
    pub center: Vec2,
    pub radius: f32,
    pub spawn_at: SimTime,
    pub detonate_at: SimTime,
    pub kind: DamageKind,
    pub power: f32,
    pub cast_seq: u32,
    pub cc: Cc,
    /// 0, or `augments::ECHO_SHOT` for an echo.
    pub shot: u8,
    /// The ability slot that cast it (0–5).
    pub slot: u8,
    /// Strikes still to come after the detonation (a lingering area; `count` 0: none).
    pub pulses: Pulses,
    /// Detonated and now lingering: `detonate_at` is the next strike, `power` a strike's.
    pub lingering: bool,
    /// Which of the ability's effects it is (`ability::variant`).
    pub variant: u8,
}

impl Area {
    /// When the area is gone: its detonation, or its last strike when it lingers.
    pub fn end_at(&self) -> SimTime {
        self.detonate_at.plus(self.pulses.span())
    }
}

/// A channeled beam in progress (`ability::Beam`): from the caster's position along `dir`,
/// striking the first enemy unit on it at `spawn_at` and every `spec.every` until `end_at`,
/// unless the caster is interrupted first.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Channel {
    pub id: u32,
    pub owner: UnitId,
    pub team: Team,
    pub origin: Vec2,
    pub dir: Vec2,
    pub spec: Beam,
    pub spawn_at: SimTime,
    pub end_at: SimTime,
    /// Raw damage of one strike.
    pub power: f32,
    pub cast_seq: u32,
    pub slot: u8,
    /// Strikes made so far.
    pub strikes: u8,
    pub variant: u8,
    /// When `origin` is from: a recoiling caster flies backwards.
    pub moved: SimTime,
}

impl Channel {
    /// Where the beam comes from at `t`: its caster, flying backwards if it recoils.
    pub fn origin_at(&self, t: SimTime) -> Vec2 {
        if self.spec.recoil == 0.0 {
            return self.origin;
        }
        self.origin - self.dir * (self.spec.recoil * t.min(self.end_at).secs_since(self.moved.min(t)))
    }

    pub fn strike_at(&self, i: u8) -> SimTime {
        self.spawn_at.plus(SimDuration(self.spec.every.0 * i as u64))
    }

    /// The first enemy on the beam, given each candidate's `(id, team, radius, position)`:
    /// the one nearest the caster along it (ties: lowest id). Also used by clients to draw
    /// where the beam stops.
    pub fn first_on_beam(&self, units: impl Iterator<Item = (UnitId, Team, f32, Vec2)>) -> Option<(UnitId, f32)> {
        let mut best: Option<(f32, UnitId)> = None;
        for (id, team, r, p) in units {
            if team == self.team || id == self.owner {
                continue;
            }
            let rel = p - self.origin;
            let along = rel.dot(self.dir);
            let across = (rel - self.dir * along).length();
            if along < -r || along > self.spec.range + r || across > self.spec.radius + r {
                continue;
            }
            if best.is_none_or(|(a, b)| (along, id) < (a, b)) {
                best = Some((along, id));
            }
        }
        best.map(|(a, id)| (id, a.max(0.0)))
    }
}

/// A homing basic-attack bolt: not dodgeable, flies at the target until it lands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bolt {
    pub id: u32,
    pub owner: UnitId,
    pub team: Team,
    pub target: UnitId,
    pub origin: Vec2,
    pub pos: Vec2,
    pub speed: f32,
    pub launched_at: SimTime,
    pub power: f32,
    /// Physical for attacks; true for a turret's share-of-health shot at a minion.
    pub kind: DamageKind,
    /// Bounces so far (`Passive::Ricochet`).
    pub leg: u8,
}

/// A target a volley (owner, cast, echo or not) already hit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VolleyHit {
    pub owner: UnitId,
    pub cast_seq: u32,
    pub echo: bool,
    pub target: UnitId,
    pub pass: u8,
}

impl Missile {
    /// Which volley the missile belongs to: a volley hits each unit once.
    pub fn volley(&self) -> (UnitId, u32, bool, u8) {
        (self.owner, self.cast_seq, self.shot >= augments::ECHO_SHOT, self.pass)
    }
}

/// What dealt a hit: death recaps and stats say exactly which attack, ability or effect.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DamageOrigin {
    /// A basic attack (a champion's, a minion's or a structure's: the source unit says).
    Attack,
    /// An ability by slot (0–5 = Q W E R D F).
    Ability(u8),
    /// An item's effect (on-hit damage), by item id.
    Item(u8),
    /// An augment's effect (Thorns), by augment id.
    Augment(u8),
    /// An enemy fountain.
    Fountain,
    /// The source champion's own passive.
    Passive,
    /// What a thread passed on (`tie`): nothing answers to it.
    Tie,
}

/// Things that happened during a step, for the network layer and the client display.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SimEvent {
    CastStarted {
        unit: UnitId,
        slot: u8,
        at: SimTime,
        dir: Vec2,
        point: Vec2,
        fire_at: SimTime,
        seq: u32,
        /// Which of the ability's effects (`ability::variant`), so it looks and sounds its part.
        variant: u8,
    },
    /// A guard blocked an ability whole (25): it answers from `unit`.
    Blocked {
        unit: UnitId,
        at: SimTime,
    },
    /// `unit` and its effigy `with` traded places (told to their own side only).
    Traded {
        unit: UnitId,
        with: UnitId,
        at: SimTime,
    },
    /// A kit's unit is gone. The simulation says `Died`; viewers hear this instead
    /// (`mask::Masks::event`), so nobody takes a double's end for a champion's.
    Faded {
        unit: UnitId,
        kind: SummonKind,
        at: SimTime,
    },
    /// In a world in prediction mode the id is 0.
    MissileSpawned(Missile),
    MissileHit {
        id: u32,
        target: UnitId,
        at: SimTime,
    },
    MissileExpired {
        id: u32,
        at: SimTime,
    },
    AreaSpawned(Area),
    /// An area's detonation (once; a lingering area's later strikes have no event).
    AreaDetonated {
        id: u32,
        at: SimTime,
    },
    /// A channeled beam starts (at its first strike). In a world in prediction mode the id is 0.
    BeamStarted(Channel),
    /// A beam ended before its `end_at`: its caster was stunned, knocked up, pulled or killed.
    BeamInterrupted {
        id: u32,
        at: SimTime,
    },
    AttackLaunched(Bolt),
    /// `hit` is false when the target died or vanished first.
    AttackLanded {
        id: u32,
        target: UnitId,
        at: SimTime,
        hit: bool,
    },
    /// Post-mitigation damage: `amount` reached health, `absorbed` was taken by shields.
    Damage {
        source: UnitId,
        target: UnitId,
        /// What hit: an attack, which ability, an item or augment effect.
        origin: DamageOrigin,
        kind: DamageKind,
        amount: f32,
        absorbed: f32,
        /// A critical strike (18 §3.1).
        crit: bool,
        at: SimTime,
    },
    Died {
        unit: UnitId,
        killer: UnitId,
        at: SimTime,
        respawn_at: SimTime,
    },
    Respawned {
        unit: UnitId,
        pos: Vec2,
        at: SimTime,
    },
    Blinked {
        unit: UnitId,
        from: Vec2,
        to: Vec2,
        at: SimTime,
    },
    Dashed {
        unit: UnitId,
        from: Vec2,
        to: Vec2,
        at: SimTime,
        end_at: SimTime,
    },
    Shielded {
        unit: UnitId,
        amount: f32,
        at: SimTime,
        until: SimTime,
    },
    /// Health restored by a relic or the fountain (relics only: the fountain is continuous).
    Healed {
        unit: UnitId,
        amount: f32,
        at: SimTime,
    },
    /// Gold and experience earned (sent to the earner only).
    /// A team ping (17 §8). Never simulated: the server relays players' and bots' pings to
    /// their team on the events channel.
    Ping(crate::ping::Ping),
    Reward {
        unit: UnitId,
        gold: f32,
        xp: u32,
        at: SimTime,
    },
    /// A Base fell: the match is over.
    MatchEnded {
        winner: Team,
        at: SimTime,
    },
    /// The Horde campaign was won; the same champions continue into endless survival.
    HordeWon {
        at: SimTime,
    },
    /// An item's active was used (18 §4): its effect plays for everyone. `point` is where it
    /// was aimed (the user's position for self actives); `seq` the command's.
    ItemUsed {
        unit: UnitId,
        item: u8,
        at: SimTime,
        point: Vec2,
        seq: u32,
    },
    /// A turret lost `count` plates (`lane::PLATES`).
    PlatesBroken {
        unit: UnitId,
        count: u8,
        at: SimTime,
    },
    /// A dash with a veil (Veil Step) leaves a cloud where it lands, from `from` to `until`.
    Veiled {
        unit: UnitId,
        team: Team,
        center: Vec2,
        radius: f32,
        from: SimTime,
        until: SimTime,
    },
    /// A wall, tunnel or mirror was set in the world (25 §4.1); it works from its `from`. In a
    /// world in prediction mode the id is 0.
    FixturePlaced(crate::terrain::Fixture),
    /// Held ground (`anchor::held`) kept `unit` where it stands: a dash or blink of its `own`
    /// that didn't start and wasn't spent, or a push or pull. `by`: whose ground.
    Held {
        unit: UnitId,
        by: UnitId,
        at: SimTime,
        own: bool,
    },
    /// A fixture ended before its time.
    FixtureGone {
        id: u32,
        at: SimTime,
    },
    /// A thread, new or changed: its other end found, a haul on its way (`tie`).
    Tied(Tie),
    /// A thread is gone: snapped, or just over.
    Untied {
        id: u32,
        at: SimTime,
        snapped: bool,
    },
    /// `unit`, pushed by `by`, meets a wall at `at`.
    Slammed {
        unit: UnitId,
        by: UnitId,
        pos: Vec2,
        at: SimTime,
    },
}

pub const CHAMPION_MOVE_SPEED: f32 = 325.0;
pub const CHAMPION_COLLISION_RADIUS: f32 = 35.0;
pub const CHAMPION_GAMEPLAY_RADIUS: f32 = 65.0;
pub const MINION_MOVE_SPEED: f32 = 325.0;
pub const TURRET_COLLISION_RADIUS: f32 = 60.0;
pub const TURRET_GAMEPLAY_RADIUS: f32 = 80.0;
/// Champion respawn at level 1 (the Duel Sandbox, where champions stay level 1): 6 s.
pub const CHAMPION_RESPAWN: SimDuration = SimDuration::from_millis(6000);
/// Respawn by level from 2 (D55, the reference ARAM's timers): 13 s at level 2 up to 40 s at
/// 16, then 2 s more per level.
const RESPAWN_S: [u8; 16] = [11, 13, 15, 17, 19, 21, 22, 24, 26, 28, 30, 32, 34, 36, 38, 40];

pub fn respawn_time(level: u8) -> SimDuration {
    if level <= 1 {
        return CHAMPION_RESPAWN;
    }
    let i = level as usize - 1;
    let s = RESPAWN_S.get(i).copied().map_or_else(|| 40 + 2 * (i as u64 + 1 - RESPAWN_S.len() as u64), u64::from);
    SimDuration::from_millis(s * 1000)
}
pub const MINION_RESPAWN: SimDuration = SimDuration::from_millis(12_000);
/// Recall (01 §12): the channel home.
pub const RECALL: SimDuration = SimDuration::from_millis(8000);

impl MinionKind {
    pub fn from_attack_range(range: f32) -> MinionKind {
        if range >= 500.0 {
            MinionKind::Caster
        } else if range >= 200.0 {
            MinionKind::Siege
        } else if range >= 150.0 {
            MinionKind::Super
        } else {
            MinionKind::Melee
        }
    }

    /// (collision radius, gameplay radius), 01 §4 *(start)* values.
    pub fn radii(self) -> (f32, f32) {
        match self {
            MinionKind::Melee | MinionKind::Caster => (25.0, 48.0),
            MinionKind::Siege => (35.0, 65.0),
            MinionKind::Super => (45.0, 80.0),
        }
    }

    pub fn stats(self) -> Stats {
        let (max_health, armor) = match self {
            MinionKind::Melee => (480.0, 0.0),
            MinionKind::Caster => (300.0, 0.0),
            MinionKind::Siege => (900.0, 15.0),
            MinionKind::Super => (1500.0, 100.0),
        };
        Stats {
            max_health,
            armor,
            move_speed: MINION_MOVE_SPEED,
            attack_damage: lane::minion_damage(self),
            ..Stats::NONE
        }
    }
}

/// A unit as seen by attackers and acquisition during phase 2: its start-of-tick state.
#[derive(Clone, Copy, Debug)]
struct Target {
    id: UnitId,
    team: Team,
    pos: Vec2,
    radius: f32,
    kind: UnitKind,
    /// Attack range (tells minion types apart for turret shots).
    range: f32,
    max_health: f32,
    /// A summon's kind and owner.
    summon: Option<(SummonKind, UnitId)>,
    champion: Option<ChampionId>,
}

impl Target {
    fn of(u: &Unit) -> Target {
        Target {
            id: u.id,
            team: u.team,
            pos: u.state.pos,
            radius: u.gameplay_radius,
            kind: u.seeming(),
            range: u.attack.map_or(0.0, |a| a.range),
            max_health: u.stats.max_health,
            summon: u.summon.map(|s| (s.kind, s.owner)),
            champion: u.champion,
        }
    }
}

/// Something that fired during phase 2, created in phase 3.
#[derive(Clone)]
enum Fired {
    Fixture(crate::terrain::Fixture),
    Sweep(Sweep),
    /// The owner's missiles of this slot split where they are (`flight::Split`).
    Split {
        owner: UnitId,
        slot: u8,
        at: SimTime,
    },
    Missile(Missile),
    Area(Area),
    Channel(Channel),
    Bolt(Bolt),
    /// A melee hit, landing at the end of the windup.
    Melee {
        owner: UnitId,
        target: UnitId,
        power: f32,
        at: SimTime,
    },
    /// A lunge arriving at its target (or an item's dash: `item` not 0).
    Strike {
        owner: UnitId,
        slot: u8,
        target: UnitId,
        power: f32,
        kind: DamageKind,
        cc: Cc,
        at: SimTime,
        item: u8,
    },
    /// The part of a self-centered item active that reaches others (18 §4).
    ItemNova {
        owner: UnitId,
        item: u8,
        at: SimTime,
    },
    /// An item active on an ally (Absolve).
    ItemSupport {
        owner: UnitId,
        target: UnitId,
        item: u8,
        at: SimTime,
    },
    /// A ward to place (server: spawned after this tick's movement).
    Ward {
        owner: UnitId,
        team: Team,
        kind: crate::wards::WardKind,
        pos: Vec2,
        expires: SimTime,
    },
    /// A summon's blow, dealt in its owner's name.
    Nip {
        owner: UnitId,
        slot: u8,
        target: UnitId,
        power: f32,
        at: SimTime,
    },
    /// Effigies of the owner to set up (server).
    Effigy {
        owner: UnitId,
        slot: u8,
        spec: crate::ability::Effigy,
        seq: u32,
        from: Vec2,
        center: Vec2,
        dir: Vec2,
        at: SimTime,
    },
    /// The owner's effigies cast along with it.
    Mirror {
        owner: UnitId,
        slot: u8,
        variant: u8,
        point: Vec2,
        fire_at: SimTime,
        mobile: bool,
        at: SimTime,
    },
    /// The owner's puppets leap to a point (server).
    Strings {
        owner: UnitId,
        slot: u8,
        variant: u8,
        spec: crate::bonds::Strings,
        point: Vec2,
        at: SimTime,
    },
    /// An ally is called to the owner, or thrown on (server).
    Call {
        owner: UnitId,
        target: UnitId,
        hold: SimDuration,
        at: SimTime,
    },
    Throw {
        owner: UnitId,
        slot: u8,
        variant: u8,
        spec: crate::bonds::Throw,
        point: Vec2,
        at: SimTime,
    },
    /// The owner took an effigy's place: the effigy goes to where the owner was.
    Traded {
        owner: UnitId,
        with: UnitId,
        to: Vec2,
        at: SimTime,
    },
    /// The owner's threads are pulled tight (server).
    Haul(tie::Hauled),
    /// A friend is tied (server).
    Bind(tie::Bound),
    /// Claim's true damage on its target.
    Claim {
        owner: UnitId,
        target: UnitId,
        power: f32,
        at: SimTime,
    },
    /// A heal and/or shield on an ally (on the caster itself it applies at once, predicted).
    Support {
        owner: UnitId,
        target: UnitId,
        heal: f32,
        heal_missing: f32,
        shield: f32,
        until: SimTime,
        at: SimTime,
    },
}

#[derive(Clone, Debug)]
pub struct World {
    tick: Tick,
    units: Vec<Unit>,
    next_unit: u32,
    rng: Pcg32,
    missiles: Vec<Missile>,
    areas: Vec<Area>,
    channels: Vec<Channel>,
    bolts: Vec<Bolt>,
    map: Arc<Map>,
    /// Id counter shared by missiles, areas and bolts.
    next_missile: u32,
    /// Targets each live Multishot volley has hit (one hit per volley and target).
    struck: Vec<VolleyHit>,
    prediction: bool,
    events: Vec<SimEvent>,
    /// Per team (blue, red): enemy units it can't see, which its units can't target with
    /// attack orders or attack-move. Set by the server from its vision every tick; client
    /// prediction only knows visible units anyway.
    /// Per team (Blue, Red, Neutral: always empty), the enemy units it can't see.
    hidden: [Vec<UnitId>; 3],
    /// The match on a lane map (waves, aggression, winner); idle on sandbox maps.
    game: MatchState,
    rules: Rules,
    /// Clouds that hide their casters (`veil`).
    veils: Vec<crate::veil::Veil>,
    /// Walls, tunnels and mirrors, and the map with the walls that stand (25 §4.1).
    fixtures: Vec<crate::terrain::Fixture>,
    terrain: crate::terrain::Terrain,
    /// Strikes on their way, whom one cast's strikes hit, and pushes into walls.
    sweeps: Vec<Sweep>,
    swept: Vec<(UnitId, u32, UnitId)>,
    impacts: Vec<Impact>,
    ties: Vec<Tie>,
}

impl World {
    pub fn new(seed: u64) -> Self {
        Self {
            tick: Tick(0),
            units: Vec::new(),
            next_unit: 1,
            rng: Pcg32::new(seed, 0x4d46_5452),
            missiles: Vec::new(),
            areas: Vec::new(),
            channels: Vec::new(),
            bolts: Vec::new(),
            next_missile: 1,
            struck: Vec::new(),
            prediction: false,
            events: Vec::new(),
            hidden: [Vec::new(), Vec::new(), Vec::new()],
            game: MatchState::default(),
            rules: Rules::SANDBOX,
            map: MapId::Open.shared(),
            veils: Vec::new(),
            fixtures: Vec::new(),
            terrain: Default::default(),
            sweeps: Vec::new(),
            swept: Vec::new(),
            impacts: Vec::new(),
            ties: Vec::new(),
        }
    }

    /// The last simulated tick.
    pub fn tick(&self) -> Tick {
        self.tick
    }

    pub fn rng(&mut self) -> &mut Pcg32 {
        &mut self.rng
    }

    pub fn units(&self) -> &[Unit] {
        &self.units
    }

    pub fn unit(&self, id: UnitId) -> Option<&Unit> {
        self.units.iter().find(|u| u.id == id)
    }

    pub fn unit_mut(&mut self, id: UnitId) -> Option<&mut Unit> {
        self.units.iter_mut().find(|u| u.id == id)
    }

    pub fn missiles(&self) -> &[Missile] {
        &self.missiles
    }

    pub fn areas(&self) -> &[Area] {
        &self.areas
    }

    pub fn channels(&self) -> &[Channel] {
        &self.channels
    }

    pub fn ties(&self) -> &[Tie] {
        &self.ties
    }

    pub fn bolts(&self) -> &[Bolt] {
        &self.bolts
    }

    /// Client prediction mode: no effects on others are simulated (03a §7), but own casts
    /// still emit `MissileSpawned` / `AreaSpawned` / `AttackLaunched` (id 0) for drawing.
    pub fn set_prediction_mode(&mut self, prediction: bool) {
        self.prediction = prediction;
        if prediction {
            self.missiles.clear();
            self.areas.clear();
            self.channels.clear();
            self.bolts.clear();
        }
    }

    /// Events produced since the last call.
    pub fn take_events(&mut self) -> Vec<SimEvent> {
        std::mem::take(&mut self.events)
    }

    fn next_id(&mut self) -> UnitId {
        let id = UnitId(self.next_unit);
        self.next_unit += 1;
        id
    }

    pub fn spawn_champion(&mut self, owner: PlayerId, team: Team, champion: ChampionId, pos: Vec2) -> UnitId {
        let id = self.next_id();
        let mut progress = self.rules.progress();
        progress.augment_seed = self.rng.next_u32();
        if self.map.layout.wards {
            // The Warding Totem, one charge ready and the next on its way.
            progress.trinket_charges = 1;
            progress.trinket_ready = SimTime::end_of(self.tick).plus(crate::wards::TOTEM_RECHARGE);
        }
        let stats = champion.def().stats_at(progress.level);
        let mut u = Unit::champion(id, owner, team, champion, pos, pos, stats);
        u.state.progress = progress;
        u.reset_stats();
        if self.map.layout.lanes.len() == 1 && !self.rules.horde {
            u.mode_amp = crate::champion::one_lane(champion);
        }
        self.units.push(u);
        id
    }

    pub fn spawn_minion(&mut self, kind: MinionKind, team: Team, pos: Vec2, brain: Option<Brain>) -> UnitId {
        let id = self.next_id();
        let mut u = Unit::new(id, UnitKind::Minion, team, pos, kind.radii(), kind.stats());
        u.brain = brain;
        u.attack = Some(lane::minion_attack(kind));
        self.units.push(u);
        id
    }

    /// Light one of `owner`'s motes at `pos` now (demonstrations: a passive's own come when they come).
    pub fn light_mote(&mut self, owner: UnitId, pos: Vec2) {
        let Some(team) = self.unit(owner).map(|u| u.team) else { return };
        let (id, now) = (self.next_id(), SimTime::end_of(self.tick));
        self.units.push(crate::bonds::mote(id, team, pos, owner, now));
    }

    /// Heat `id`'s furnace all the way (demonstrations: three casts take a while).
    pub fn stoke(&mut self, id: UnitId) {
        let now = SimTime::end_of(self.tick);
        let Some(u) = self.unit_mut(id) else { return };
        if let Some(items::Passive::Furnace { stacks, ms }) = u.champion.map(|c| c.def().passive) {
            (u.state.kit.heat, u.state.kit.heat_until) = (stacks, now.plus(SimDuration::from_millis(ms)));
        }
    }

    /// The map's jungle camps (server): each spawns `jungle::FIRST_SPAWN` into the match and
    /// comes back its respawn time after its last monster dies.
    fn update_camps(&mut self, now: SimTime) {
        let camps = self.map.layout.camps.clone();
        if camps.is_empty() || self.game.camps.len() != camps.len() {
            return;
        }
        for (i, camp) in camps.iter().enumerate() {
            let next = self.game.camps[i];
            if next.0 == 0 {
                let standing = self.units.iter().any(|u| {
                    u.state.alive() && matches!(u.brain, Some(Brain::Monster { camp, .. }) if camp as usize == i)
                });
                if !standing {
                    self.game.camps[i] = crate::jungle::respawn_at(camp.kind, now);
                }
            } else if next <= now {
                for (kind, pos) in camp.spots() {
                    let id = self.next_id();
                    let u = crate::jungle::monster_unit(id, kind, i as u8, pos);
                    self.units.push(u);
                }
                self.game.camps[i] = SimTime(0);
            }
        }
    }

    pub fn spawn_rig_turret(&mut self, team: Team, pos: Vec2, range: u16) -> UnitId {
        let id = self.next_id();
        let mut u = Unit::new(
            id,
            UnitKind::RigTurret,
            team,
            pos,
            (TURRET_COLLISION_RADIUS, TURRET_GAMEPLAY_RADIUS),
            Stats::NONE,
        );
        u.brain = Some(Brain::RigTurret { range });
        self.units.push(u);
        id
    }

    /// A structure or relic from a map layout (01 §3).
    pub fn spawn_placement(&mut self, p: crate::map::Placement) -> UnitId {
        let id = self.next_id();
        let (radii, stats) = match p.kind {
            UnitKind::Turret => ((TURRET_COLLISION_RADIUS, TURRET_GAMEPLAY_RADIUS), lane::TURRET_STATS),
            UnitKind::Gatehouse => ((120.0, 140.0), lane::GATEHOUSE_STATS),
            UnitKind::Base => ((200.0, 220.0), lane::BASE_STATS),
            _ => ((0.0, 50.0), Stats { max_health: 1.0, ..Stats::NONE }),
        };
        let mut u = Unit::new(id, p.kind, p.team, p.pos, radii, stats);
        u.tier = p.tier;
        u.lane = p.lane;
        if p.kind == UnitKind::Turret && p.tier == 1 && self.map.layout.plating {
            u.plates = lane::PLATES;
        }
        if p.kind == UnitKind::Turret {
            u.attack = Some(lane::TURRET_ATTACK);
            u.brain = Some(Brain::Tower { heat: 0, cools_at: SimTime(0) });
        }
        self.units.push(u);
        id
    }

    /// Start a match on the current map's layout: its structures and relics, and the first
    /// wave timer. A no-op on maps without a layout.
    pub fn start_match(&mut self) {
        let placements = self.map.layout.placements.clone();
        for p in placements {
            self.spawn_placement(p);
        }
        let started_at = SimTime::end_of(self.tick);
        let camps = vec![started_at.plus(crate::jungle::FIRST_SPAWN); self.map.layout.camps.len()];
        self.game = MatchState { started_at, camps, ..MatchState::default() };
        if !self.map.layout.lanes.is_empty() {
            let first = if self.rules.horde { crate::horde::PREPARE } else { self.map.layout.pacing.first_wave() };
            self.game.next_wave_at = Some(started_at.plus(first));
            if self.rules.horde {
                self.game.horde = Some(crate::horde::HordeState::default());
            }
        }
    }

    /// Take everything off the map: units, and all that's in the air or on the ground.
    pub fn clear_field(&mut self) {
        let now = SimTime::end_of(self.tick);
        self.units.clear();
        self.events.extend(self.missiles.drain(..).map(|m| SimEvent::MissileExpired { id: m.id, at: now }));
        self.struck.clear();
        self.areas.clear();
        self.channels.clear();
        self.bolts.clear();
        self.veils.clear();
        self.sweeps.clear();
        self.swept.clear();
        self.impacts.clear();
        self.events.extend(self.ties.drain(..).map(|t| SimEvent::Untied { id: t.id, at: now, snapped: false }));
        // Walls end now, so that the map without them is put back in the next step.
        for f in self.fixtures.iter_mut().filter(|f| f.until > now) {
            f.until = now;
            self.events.push(SimEvent::FixtureGone { id: f.id, at: now });
        }
    }

    /// Reset for a new match after one ended: structures, relics and minions are replaced,
    /// champions return to their spawn at full health (tick and unit ids keep counting).
    pub fn restart_match(&mut self) {
        let champions: Vec<Unit> = self.units.iter().filter(|u| u.kind == UnitKind::Champion).cloned().collect();
        self.clear_field();
        self.units = champions;
        for u in self.units.iter_mut() {
            let mut progress = self.rules.progress();
            progress.augment_seed = self.rng.next_u32();
            u.state.progress = progress;
            u.reset_stats();
            u.state = UnitState::new(u.home, u.stats.move_speed);
            u.state.health = u.stats.max_health;
            u.state.progress = progress;
        }
        self.start_match();
    }

    /// Seconds since the match began, at `t`.
    pub fn match_secs(&self, t: SimTime) -> f32 {
        t.secs_since(self.game.started_at).max(0.0)
    }

    /// The match on a lane map: waves, recent aggression, winner.
    pub fn game(&self) -> &MatchState {
        &self.game
    }

    pub fn rules(&self) -> Rules {
        self.rules
    }

    /// Set before spawning champions (they start with the rules' level, gold and points).
    pub fn set_rules(&mut self, rules: Rules) {
        self.rules = rules;
    }

    /// One wave per team at its spawn point, in a column along the lane (melee in front).
    fn spawn_wave(&mut self) {
        let n = self.game.waves_spawned;
        let layout = self.map.layout.clone();
        // Minions grow stronger and faster as the match goes on (D55).
        let secs = self.match_secs(SimTime::end_of(self.tick));
        let pacing = layout.pacing;
        let (upgrades, speed) = (pacing.upgrades(secs) as f32, lane::minion_speed(secs));
        let siege = pacing.siege(n, secs);
        for (li, lane) in layout.lanes.iter().enumerate() {
            for team in [Team::Blue, Team::Red] {
                // That lane's enemy Gatehouse down (until it respawns): the wave brings a super
                // minion.
                let empowered = self.units.iter().any(|u| {
                    u.kind == UnitKind::Gatehouse && u.team != team && u.lane as usize == li && !u.state.alive()
                });
                let spawn = layout.wave_spawn[li][team as usize];
                let ahead =
                    lane[team as usize].first().map_or(Vec2::new(1.0, 0.0), |&p| (p - spawn).normalize_or_zero());
                self.spawn_lane_wave(siege, empowered, team, li as u8, spawn, ahead, upgrades, speed);
            }
        }
        self.game.waves_spawned += 1;
        self.game.next_wave_at = self.game.next_wave_at.map(|t| t.plus(pacing.interval(secs)));
        // Turrets hit harder as the match goes on.
        let damage = lane::turret_damage(self.game.waves_spawned);
        for u in self.units.iter_mut().filter(|u| u.kind == UnitKind::Turret) {
            u.stats.attack_damage = damage;
        }
    }

    /// Horde waves are paced by clears, not elapsed time. All progress is authoritative,
    /// hashed and replayed; clients only predict their champion's commands and purchases.
    fn update_horde(&mut self, now: SimTime) {
        use crate::horde::{GOAL, PACK_INTERVAL, PACK_SIZE, Wave};
        if self.game.winner.is_some() {
            return;
        }
        let Some(mut horde) = self.game.horde.take() else { return };
        if self.game.next_wave_at.is_some_and(|at| at <= now) {
            horde.wave = horde.wave.saturating_add(1);
            horde.spawned = 0;
            horde.next_pack_at = now;
            horde.boss = None;
            self.game.next_wave_at = None;
            self.game.waves_spawned = horde.wave;
            let wave = Wave::new(horde.wave);
            if let Some(kind) = wave.boss() {
                let pos = self.map.layout.wave_spawn[0][Team::Red as usize];
                let id = self.next_id();
                let mut boss = crate::jungle::monster_unit(id, kind, 0, pos);
                boss.team = Team::Red;
                boss.brain = Some(Brain::Laner { lane: 0, next: 0 });
                boss.stats = wave.boss_stats();
                boss.state.health = boss.stats.max_health;
                boss.state.move_speed = boss.stats.move_speed;
                if let Some(attack) = &mut boss.attack {
                    attack.attack_speed = if kind == crate::jungle::MonsterKind::Brute { 0.75 } else { 0.7 };
                }
                if kind == crate::jungle::MonsterKind::Brute {
                    boss.collision_radius *= 1.5;
                    boss.gameplay_radius *= 1.5;
                }
                self.units.push(boss);
                horde.boss = Some(id);
            }
        }
        let wave = Wave::new(horde.wave);
        let active = self.game.next_wave_at.is_none() && horde.wave > horde.cleared;
        if active && horde.spawned < wave.count() && horde.next_pack_at <= now {
            let spawn = self.map.layout.wave_spawn[0][Team::Red as usize];
            let ahead = (self.map.layout.lanes[0][Team::Red as usize][0] - spawn).normalize_or_zero();
            let side = Vec2::new(-ahead.y, ahead.x);
            let count = PACK_SIZE.min(wave.count() - horde.spawned);
            for i in 0..count {
                let pos = spawn - ahead * (i / 3) as f32 * 100.0 + side * (i % 3) as f32 * 110.0 - side * 110.0;
                let kind = wave.kind(horde.spawned + i);
                let id = self.spawn_minion(kind, Team::Red, pos, Some(Brain::Laner { lane: 0, next: 0 }));
                let u = self.unit_mut(id).expect("spawned minion");
                u.stats = wave.stats(kind);
                u.state.health = u.stats.max_health;
                u.state.move_speed = u.stats.move_speed;
            }
            horde.spawned += count;
            horde.next_pack_at = now.plus(PACK_INTERVAL);
        }
        let enemies = self
            .units
            .iter()
            .any(|u| u.team == Team::Red && u.state.alive() && matches!(u.kind, UnitKind::Minion | UnitKind::Monster));
        if active && horde.spawned == wave.count() && !enemies {
            horde.cleared = horde.wave;
            self.game.next_wave_at = Some(now.plus(wave.break_after()));
            for u in self.units.iter_mut().filter(|u| u.kind == UnitKind::Champion && u.team == Team::Blue) {
                u.state.progress.gold += wave.clear_gold();
                gain_xp(&mut u.state.progress, wave.clear_xp());
                self.events.push(SimEvent::Reward {
                    unit: u.id,
                    gold: wave.clear_gold(),
                    xp: wave.clear_xp(),
                    at: now,
                });
            }
            if horde.cleared == GOAL && horde.won_at.is_none() {
                horde.won_at = Some(now);
                self.events.push(SimEvent::HordeWon { at: now });
            }
        }
        for u in self.units.iter_mut().filter(|u| u.kind == UnitKind::Champion) {
            augments::update_draft_at(&mut u.state.progress, horde.drafts(), true);
        }
        self.game.horde = Some(horde);
    }

    /// One team's wave in one lane, in a column along the lane (melee in front).
    #[allow(clippy::too_many_arguments)]
    fn spawn_lane_wave(
        &mut self,
        siege: bool,
        empowered: bool,
        team: Team,
        lane: u8,
        spawn: Vec2,
        ahead: Vec2,
        upgrades: f32,
        speed: f32,
    ) {
        {
            let side = Vec2::new(-ahead.y, ahead.x);
            for (i, kind) in MatchState::wave_of(siege, empowered).into_iter().enumerate() {
                let (row, col) = ((i / 3) as f32, (i % 3) as f32 - 1.0);
                let pos = spawn - ahead * (row * 80.0) + side * (col * 70.0);
                let id = self.spawn_minion(kind, team, pos, Some(Brain::Laner { lane, next: 0 }));
                let (health, damage) = lane::minion_upgrade(kind);
                if let Some(u) = self.units.iter_mut().find(|u| u.id == id) {
                    u.stats.max_health += health * upgrades;
                    u.stats.attack_damage += damage * upgrades;
                    u.stats.move_speed = speed;
                    u.state.health = u.stats.max_health;
                    u.state.move_speed = speed;
                }
            }
        }
    }

    pub fn despawn(&mut self, id: UnitId) {
        self.units.retain(|u| u.id != id);
    }

    /// Build a partial world, as client prediction does (own unit plus collision proxies).
    pub fn from_units(tick: Tick, units: Vec<Unit>) -> Self {
        let next_unit = units.iter().map(|u| u.id.0 + 1).max().unwrap_or(1);
        Self { tick, units, next_unit, ..World::new(0) }
    }

    /// Replace every unit except `keep` (client prediction refreshes its collision proxies).
    pub fn replace_others(&mut self, keep: UnitId, others: impl IntoIterator<Item = Unit>) {
        self.units.retain(|u| u.id == keep);
        self.units.extend(others.into_iter().filter(|u| u.id != keep));
        self.units.sort_by_key(|u| u.id);
    }

    pub fn map(&self) -> &Arc<Map> {
        &self.map
    }

    /// The map as it was loaded, whatever kits have raised on it since. What's learned of a map
    /// goes by this one: [`World::map`] is another whenever a wall comes or goes.
    pub fn ground(&self) -> &Arc<Map> {
        self.terrain.ground(&self.map)
    }

    /// Use a map (server: at match start; client: from the welcome). Walls and paths then
    /// apply to every unit.
    pub fn set_map(&mut self, map: Arc<Map>) {
        self.map = map;
        self.terrain.reset();
    }

    /// Units `team` can't see (and so can't attack) from the next tick on.
    /// Enemy units `team` can't see this tick (sorted).
    pub fn hidden(&self, team: Team) -> &[UnitId] {
        &self.hidden[team as usize]
    }

    /// The clouds on the ground (`veil`).
    pub fn veils(&self) -> &[crate::veil::Veil] {
        &self.veils
    }

    /// Whether `unit` is hidden in its own veil now.
    pub fn veiled(&self, unit: &Unit) -> bool {
        let now = SimTime::end_of(self.tick);
        unit.state.kit.stealthed(now) || crate::veil::veiled(&self.veils, unit, now)
    }

    pub fn set_hidden(&mut self, team: Team, mut ids: Vec<UnitId>) {
        ids.sort();
        self.hidden[team as usize] = ids;
    }

    /// Rewind or fast-forward the tick counter (prediction reconciliation only).
    pub fn set_tick(&mut self, tick: Tick) {
        self.tick = tick;
    }

    /// Simulate the next tick. Only commands whose `tick` equals the new tick are applied, in
    /// `(sub, player, seq)` order, each at its exact sub-tick instant.
    pub fn step(&mut self, commands: &[Command]) {
        let k = self.tick.next();
        let s0 = SimTime::end_of(self.tick);
        let s1 = SimTime::end_of(k);
        let mut cmds: Vec<&Command> = commands.iter().filter(|c| c.tick == k).collect();
        cmds.sort_by_key(|c| (c.sub, c.player, c.seq));
        let prediction = self.prediction;

        self.raise_terrain(s0);

        // Phase 0: lane minions that died are gone; respawns; structure protection; waves.
        self.units.retain(|u| {
            let expired = matches!(u.brain, Some(Brain::Ward { expires }) if expires.0 != 0 && expires <= s0);
            !expired
                && (u.state.alive()
                    || !matches!(
                        u.brain,
                        Some(Brain::Laner { .. } | Brain::Monster { .. } | Brain::Ward { .. } | Brain::Summon)
                    ))
        });
        for u in self.units.iter_mut() {
            if u.state.respawn_at.is_some_and(|r| r <= s0) {
                let mut progress = u.state.progress;
                // Unstable Experiment: huge or tiny again, at random, at every respawn.
                progress.unstable_tiny = augments::unstable_roll(progress.augment_seed, s0.0);
                u.state = UnitState::new(u.home, u.stats.move_speed);
                u.state.health = u.stats.max_health;
                u.state.progress = progress;
                match u.brain {
                    Some(Brain::Patrol { a, b, .. }) => u.brain = Some(Brain::Patrol { a, b, toward_b: true }),
                    Some(Brain::Tower { .. }) => u.brain = Some(Brain::Tower { heat: 0, cools_at: SimTime(0) }),
                    _ => {}
                }
                self.events.push(SimEvent::Respawned { unit: u.id, pos: u.home, at: s0 });
            }
        }
        for u in self.units.iter_mut() {
            if self.rules.augments && !self.rules.horde && u.kind == UnitKind::Champion {
                augments::update_draft(&mut u.state.progress);
            }
            u.refresh_stats(); // level-ups, purchases and augments
            u.encased = u.state.fx.encased(s0) || u.state.kit.riding(s0);
            if u.state.progress.undo_len > 0 && !can_shop(u, &self.map, &self.rules) {
                u.state.progress.undo_len = 0; // left the fountain: trades are final
            }
        }
        self.mark_walls();
        lane::update_protection(&mut self.units);
        let secs = self.match_secs(SimTime::end_of(self.tick));
        lane::update_structure_amp(
            &mut self.units,
            secs,
            self.map.layout.backdoor,
            self.map.layout.lanes.len() == 1 && !self.rules.horde,
        );
        lane::update_plating(&mut self.units, secs);
        if !prediction && self.game.winner.is_none() {
            if self.rules.horde {
                self.update_horde(s0);
            } else if self.game.next_wave_at.is_some_and(|w| w <= s0) {
                self.spawn_wave();
            }
        }
        if !prediction && self.game.winner.is_none() {
            self.update_camps(s0);
        }

        let World {
            units,
            rng,
            missiles,
            areas,
            channels,
            bolts,
            next_missile,
            next_unit,
            struck,
            events,
            map,
            hidden,
            game,
            rules,
            veils,
            fixtures,
            sweeps,
            swept,
            impacts,
            ties,
            ..
        } = self;
        let tick_event = events.len();
        let first_event = tick_event;
        if !prediction {
            tie::mark(units, ties, s0);
        }
        let rules = *rules;
        let map: &Map = map;

        // Phase 1: AI.
        let champions: Vec<(Team, Vec2, Option<Vec2>, f32)> = units
            .iter()
            .filter(|u| u.kind == UnitKind::Champion && u.state.alive())
            .map(|u| (u.team, u.state.pos, u.state.heading(), u.state.move_speed))
            .collect();
        for unit in units.iter_mut() {
            match unit.brain {
                Some(Brain::Patrol { a, b, toward_b }) if unit.state.order == Order::Idle && unit.state.alive() => {
                    unit.state.set_order(Order::MoveTo(if toward_b { b } else { a }), map);
                    unit.brain = Some(Brain::Patrol { a, b, toward_b: !toward_b });
                }
                Some(Brain::RigTurret { range }) if unit.state.can_cast(s0, 0) => {
                    let me = unit.state.pos;
                    let mut best: Option<(f32, Vec2, Option<Vec2>, f32)> = None;
                    for &(team, pos, heading, speed) in &champions {
                        let d = pos.distance(me);
                        if team != unit.team && d <= range as f32 && best.is_none_or(|(bd, ..)| d < bd) {
                            best = Some((d, pos, heading, speed));
                        }
                    }
                    let Some((d, pos, heading, speed)) = best else { continue };
                    let Effect::Line(spec) = TURRET_SHOT.effect else { continue };
                    let mut aim = pos;
                    if rng.next_u32() % 2 == 1
                        && let Some(h) = heading
                    {
                        // Lead the target: where it will be when the missile arrives.
                        let t = spec.windup.0 as f32 / SUBTICKS_PER_SECOND as f32 + d / spec.speed;
                        let to = h - pos;
                        let len = to.length();
                        let travel = (speed * t).min(len);
                        if len > 0.0 {
                            aim = pos + to * (travel / len);
                        }
                    }
                    let ctx = CastContext { roster: &[], hidden: &[], fixtures: &[], fired: &mut Vec::new() };
                    try_cast(unit, 0, aim, s0, 0, map, ctx, events);
                }
                _ => {}
            }
        }
        if !prediction {
            crate::kit::think(units, hidden, map);
            crate::bonds::heel(units, hidden, map);
        }
        if !prediction && !map.layout.lanes.is_empty() {
            let seen: Vec<Seen> = units.iter().filter(|u| u.state.alive()).map(Seen::of).collect();
            let since = SimTime(s0.0.saturating_sub(lane::AGGRESSION_MEMORY.0));
            let recent: Vec<(UnitId, UnitId, SimTime)> =
                game.aggression.iter().filter(|(_, _, t)| *t >= since).copied().collect();
            for unit in units.iter_mut() {
                let hide = &hidden[unit.team as usize];
                match unit.brain {
                    Some(Brain::Laner { lane, .. }) => {
                        let start = map.layout.wave_spawn[lane as usize][unit.team as usize];
                        let lane = &map.layout.lanes[lane as usize][unit.team as usize];
                        lane::laner_think(unit, &seen, start, lane, &recent, hide, map);
                    }
                    Some(Brain::Tower { .. }) => lane::tower_think(unit, &seen, &recent, hide, map),
                    Some(Brain::Monster { .. }) if unit.state.alive() => {
                        crate::jungle::monster_think(unit, &seen, TICK_DT, map)
                    }
                    _ => {}
                }
            }
        }

        // Phase 2: per-unit timelines against start-of-tick positions (order-independent).
        let kin = |u: &Unit| u.summon.map_or(u.id, |s| s.owner);
        let starts: Vec<(UnitId, UnitKind, Team, Obstacle)> = units
            .iter()
            .filter(|u| u.collision_radius > 0.0 && u.state.alive() && u.state.dash.is_none() && !u.state.flying())
            .map(|u| (kin(u), u.kind, u.team, Obstacle { pos: u.state.pos, radius: u.collision_radius }))
            .collect();
        let roster: Vec<Target> = units.iter().filter(|u| u.targetable()).map(Target::of).collect();
        let start_pos: Vec<(UnitId, Vec2)> = units.iter().map(|u| (u.id, u.state.pos)).collect();
        let mut fired: Vec<Fired> = Vec::new();
        for unit in units.iter_mut() {
            let mine: Vec<&Command> = match unit.owner {
                Some(owner) => cmds.iter().copied().filter(|c| c.player == owner).collect(),
                None => Vec::new(),
            };
            if !unit.state.alive() {
                // Commands while dead are dropped, except the ones that don't act in the world:
                // ranking up, shopping, drafts, and setting up spells and items (as in LoL).
                for c in mine.iter().filter(|c| works_while_dead(c.kind)) {
                    let ctx = CastContext {
                        roster: &roster,
                        hidden: &hidden[unit.team as usize],
                        fixtures,
                        fired: &mut fired,
                    };
                    apply_command(unit, c, SimTime::at(k, c.sub), map, &rules, ctx, events);
                }
                continue;
            }
            geo::enter_tunnels(unit, fixtures, s0, false, map, events);
            let here = unit.state.pos;
            // Summons and their owner walk through each other.
            let (kind, team, own) = (unit.kind, unit.team, kin(unit));
            let obstacles: Vec<Obstacle> = starts
                .iter()
                .filter(|(id, k, t, o)| {
                    *id != own && blocks(kind, team, *k, *t) && (o.pos - here).length_sq() < BROADPHASE * BROADPHASE
                })
                .map(|(_, _, _, o)| *o)
                .collect();
            let radius = unit.collision_radius;
            let own_events = events.len();
            let (mut desired, mut achieved) = (0.0f32, 0.0f32);
            let mut t = s0;
            let mut next_cmd = 0;
            loop {
                // Instants at `t`: windups and dashes ending, then commands.
                if t > s0 {
                    fire_due(unit, t, &roster, fixtures, &mut fired, map, events);
                    unit.state.settle_recovery(t);
                    // The input buffer: a cast ordered while busy starts once the action ends.
                    let st = &unit.state;
                    if let Some(b) = st.buffered
                        && st.cast.is_none()
                        && st.dash.is_none()
                        && !st.hard_locked(t)
                        && unit.opens(b.slot, t).is_none()
                    {
                        unit.state.buffered = None;
                        let ctx = CastContext {
                            roster: &roster,
                            hidden: &hidden[unit.team as usize],
                            fixtures,
                            fired: &mut fired,
                        };
                        try_cast(unit, b.slot, b.target.to_vec2(), t, b.seq, map, ctx, events);
                    }
                }
                while let Some(c) = mine.get(next_cmd)
                    && SimTime::at(k, c.sub) == t
                {
                    let ctx = CastContext {
                        roster: &roster,
                        hidden: &hidden[unit.team as usize],
                        fixtures,
                        fired: &mut fired,
                    };
                    apply_command(unit, c, t, map, &rules, ctx, events);
                    next_cmd += 1;
                }
                if t >= s1 {
                    break;
                }
                let halt = think(unit, &roster, &hidden[unit.team as usize], t, map);
                let cmd_at = mine.get(next_cmd).map(|c| SimTime::at(k, c.sub));
                let st = &unit.state;
                let waits = [
                    cmd_at,
                    st.cast.map(|c| c.fire_at),
                    st.echo.map(|e| e.at),
                    st.attack.map(|a| a.fire_at),
                    st.dash.map(|d| d.end_at),
                    st.recovery.map(|r| r.hard_until),
                    st.recovery.map(|r| r.until),
                    Some(st.stunned_until),
                    Some(st.rooted_until),
                    Some(st.slowed_until),
                    halt.map(|_| st.attack_ready_at),
                    st.buffered.and_then(|b| unit.opens(b.slot, t)),
                    Some(st.kit.stealth_until),
                    Some(st.kit.form_until),
                    Some(st.kit.flying_until),
                    Some(st.kit.brace_until),
                ];
                let mut next = waits.into_iter().flatten().filter(|w| *w > t && *w <= s1).min().unwrap_or(s1);
                let span = next.0 - t.0;
                let dt = span as f32 / SUBTICKS_PER_SECOND as f32;
                if unit.state.dash.is_some() {
                    unit.state.dash_advance(dt, radius, map);
                } else if unit.state.can_move(t) {
                    let (d, a, used) = unit.state.advance(dt, radius, &obstacles, map, halt, fixtures, team, t);
                    desired += d;
                    achieved += a;
                    if used < 1.0 {
                        // Reached attack range part-way: look again from there.
                        let part = ((used * span as f32).ceil() as u64).clamp(1, span);
                        next = SimTime(t.0 + part);
                    }
                }
                t = next;
            }
            update_stuck(&mut unit.state, desired, achieved, radius, &obstacles, map);
            // A dash or a blink snaps what held it (`tie`): its own client knows that at once.
            if unit.state.kit.leashes.iter().any(Leash::some)
                && events[own_events..].iter().any(|e| {
                    matches!(e, SimEvent::Dashed { unit: u, .. } | SimEvent::Blinked { unit: u, .. } if *u == unit.id)
                })
            {
                unit.state.kit.leashes = [Leash::NONE; 2];
            }
            mooring::pass_anchor(unit, s1, events);
        }
        if !prediction {
            mooring::mark_held(units, fixtures, s1);
        }

        crate::bonds::carry(units, s1, map);

        // Phase 3: effects.
        let mut melee: Vec<(UnitId, UnitId, f32, SimTime)> = Vec::new();
        let mut direct: Vec<Fired> = Vec::new();
        // Missiles from bodies that could be each other get their ids in the order of the ids
        // enemies know them by: which came first tells nobody who's real (25 §4.7).
        if units.iter().any(|u| u.state.kit.worn != UnitId(0)) {
            let worn = |id: UnitId| units.iter().find(|u| u.id == id).map_or(id, crate::kit::worn_id);
            let at: Vec<usize> = (0..fired.len()).filter(|&i| matches!(fired[i], Fired::Missile(_))).collect();
            let mut shots: Vec<Fired> = at.iter().map(|&i| fired[i].clone()).collect();
            shots.sort_by_key(|f| if let Fired::Missile(m) = f { worn(m.owner) } else { UnitId(0) });
            for (i, f) in at.into_iter().zip(shots) {
                fired[i] = f;
            }
        }
        let mut splits: Vec<(UnitId, u8, SimTime)> = Vec::new();
        let (mut hauls, mut bound): (Vec<tie::Hauled>, Vec<tie::Bound>) = (Vec::new(), Vec::new());
        for f in fired {
            if let Fired::Haul(h) = f {
                hauls.push(h);
                continue;
            }
            if let Fired::Bind(b) = f {
                bound.push(b);
                continue;
            }
            if let Fired::Melee { owner, target, power, at } = f {
                melee.push((owner, target, power, at));
                continue;
            }
            if let Fired::Ward { owner, team, kind, pos, expires } = f {
                if !prediction {
                    place_ward(units, next_unit, owner, team, kind, pos, expires);
                }
                continue;
            }
            if let Fired::Sweep(s) = f {
                if !prediction {
                    sweeps.push(s);
                }
                continue;
            }
            if let Fired::Split { owner, slot, at } = f {
                splits.push((owner, slot, at));
                continue;
            }
            if let Fired::Effigy { owner, slot, spec, seq, from, center, dir, at } = f {
                if !prediction {
                    crate::kit::raise_effigies(
                        units,
                        next_unit,
                        bolts,
                        map,
                        rng,
                        owner,
                        slot,
                        &spec,
                        seq,
                        (from, center, dir),
                        at,
                        events,
                    );
                }
                continue;
            }
            if let Fired::Mirror { owner, slot, variant, point, fire_at, mobile, at } = f {
                if !prediction {
                    let cast = Cast { slot, dir: Vec2::ZERO, point, fire_at, seq: 0, mobile, variant };
                    crate::kit::mirror(units, owner, cast, at, s1, events);
                }
                continue;
            }
            if let Fired::Call { owner, target, hold, at } = f {
                if !prediction {
                    crate::bonds::call(units, owner, target, hold, at, map);
                }
                continue;
            }
            // What lands together lands as an area.
            let f = match f {
                Fired::Strings { owner, slot, variant, spec, point, at } => {
                    let area = (!prediction)
                        .then(|| crate::bonds::pull(units, owner, slot, variant, &spec, point, at, s1, map, events));
                    let Some(a) = area.flatten() else { continue };
                    Fired::Area(a)
                }
                Fired::Throw { owner, slot, variant, spec, point, at } => {
                    let area = (!prediction)
                        .then(|| crate::bonds::throw(units, owner, slot, variant, &spec, point, at, map, events));
                    let Some(a) = area.flatten() else { continue };
                    Fired::Area(a)
                }
                f => f,
            };
            if let Fired::Traded { owner, with, to, at } = f {
                if !prediction {
                    crate::kit::traded(units, bolts, owner, with, to, at, events);
                }
                continue;
            }
            if matches!(
                f,
                Fired::Strike { .. }
                    | Fired::Nip { .. }
                    | Fired::Support { .. }
                    | Fired::Claim { .. }
                    | Fired::ItemNova { .. }
                    | Fired::ItemSupport { .. }
            ) {
                direct.push(f);
                continue;
            }
            let id = if prediction {
                0
            } else {
                *next_missile += 1;
                *next_missile - 1
            };
            match f {
                Fired::Missile(m) => {
                    let m = Missile { id, ..m };
                    events.push(SimEvent::MissileSpawned(m));
                    if !prediction {
                        missiles.push(m);
                    }
                }
                Fired::Area(a) => {
                    let a = Area { id, ..a };
                    events.push(SimEvent::AreaSpawned(a));
                    if !prediction {
                        areas.push(a);
                    }
                }
                Fired::Channel(c) => {
                    let c = Channel { id, ..c };
                    events.push(SimEvent::BeamStarted(c));
                    if !prediction {
                        channels.push(c);
                    }
                }
                Fired::Bolt(b) => {
                    let b = Bolt { id, ..b };
                    events.push(SimEvent::AttackLaunched(b));
                    if !prediction {
                        bolts.push(b);
                    }
                }
                Fired::Fixture(x) => {
                    let x = crate::terrain::Fixture { id, ..x };
                    events.push(SimEvent::FixturePlaced(x));
                    if !prediction {
                        fixtures.push(x);
                    }
                }
                Fired::Sweep(_)
                | Fired::Split { .. }
                | Fired::Melee { .. }
                | Fired::Nip { .. }
                | Fired::Strike { .. }
                | Fired::Support { .. }
                | Fired::Claim { .. }
                | Fired::ItemNova { .. }
                | Fired::ItemSupport { .. }
                | Fired::Ward { .. }
                | Fired::Effigy { .. }
                | Fired::Mirror { .. }
                | Fired::Strings { .. }
                | Fired::Call { .. }
                | Fired::Throw { .. }
                | Fired::Haul(_)
                | Fired::Bind(_)
                | Fired::Traded { .. } => {}
            }
        }
        if !prediction {
            let first_event = events.len();
            melee.sort_by_key(|m| (m.3, m.0));
            let mut landed = Vec::new();
            for (owner, target, power, at) in melee {
                if let Some(dealt) = land_attack(units, owner, target, power, DamageKind::Physical, at, rng, events) {
                    landed.push((owner, target, dealt, at));
                }
            }
            on_hit(units, &landed, events);
            let mut held = resolve_direct(units, &mut direct, rng, s1, map, events);
            let mut blasts: Vec<Area> = Vec::new();
            let mut caught: Vec<tie::Caught> = Vec::new();
            held.extend(resolve_effects(
                units,
                missiles,
                areas,
                channels,
                bolts,
                struck,
                rng,
                &start_pos,
                s0,
                s1,
                Ground {
                    map,
                    fixtures,
                    hidden,
                    sweeps,
                    swept,
                    next_missile,
                    splits,
                    blasts: &mut blasts,
                    ties,
                    caught: &mut caught,
                },
                events,
            ));
            held.extend(tie::pull(units, ties, missiles, next_missile, &hauls, rng, map, events, tick_event, s1));
            geo::resolve_impacts(units, impacts, first_event, s1, events);
            bulwark(units, &held, events);
            gear::after_damage(units, events, first_event);
            crate::kit::after_damage(units, events, first_event);
            tie::settle(units, ties, next_missile, &mut game.helped, &caught, &bound, events, tick_event, s1);
            crate::kit::unmask(units, hidden);
            crate::kit::settle(units, areas, next_missile, events, first_event, s1);
            crate::bonds::settle(units, next_unit, map, rng, &blasts, events, first_event, s0, s1);
            let had_winner = game.winner.is_some();
            crate::jungle::aggro(units, &events[first_event..], map);
            note_outcomes(units, game, &events[first_event..], s1);
            if rules.ranked {
                let tick_events: Vec<SimEvent> = events[first_event..].to_vec();
                rewards(units, game, &tick_events, events);
            }
            if let (false, Some((winner, at))) = (had_winner, game.winner) {
                events.push(SimEvent::MatchEnded { winner, at });
            }
        }

        // Phase 4: fountains, relics, passive gold, regeneration and shield expiry.
        fountains_and_relics(units, map, prediction, s1, events);
        for u in units.iter_mut().filter(|u| u.kind == UnitKind::Champion) {
            let st = &mut u.state;
            let p = &mut st.progress;
            if p.sweep_until.0 != 0 && p.sweep_until <= s1 {
                p.sweep_until = SimTime(0);
            }
            if p.trinket == crate::wards::TRINKET_TOTEM && p.trinket_ready.0 != 0 && p.trinket_ready <= s1 {
                // The totem regains a charge, and starts on the next while short of full.
                let at = p.trinket_ready;
                p.trinket_charges = (p.trinket_charges + 1).min(crate::wards::TOTEM_CHARGES);
                p.trinket_ready = if p.trinket_charges < crate::wards::TOTEM_CHARGES {
                    at.plus(crate::wards::TOTEM_RECHARGE)
                } else {
                    SimTime(0)
                };
            }
            for until in [&mut p.insight_until, &mut p.cinder_until] {
                if until.0 != 0 && *until <= s1 {
                    *until = SimTime(0);
                }
            }
            if st.recalling() && st.recall_until <= s1 {
                // Home: to the fountain's spawn point.
                let at = st.recall_until;
                st.recall_until = SimTime(0);
                if st.alive() {
                    let from = st.pos;
                    st.pos = map.layout.champion_spawn[u.team as usize];
                    st.kit.stow(); // an anchor goes home with its owner
                    st.detour = None;
                    st.stuck = 0;
                    st.set_order(Order::Idle, map);
                    events.push(SimEvent::Blinked { unit: u.id, from, to: st.pos, at });
                }
            }
            if st.alive() && st.potion_until > s0 {
                let secs = (st.potion_until.min(s1).0 - s0.0) as f32 / SUBTICKS_PER_SECOND as f32;
                let gain = st.potion_rate * secs * gear::heal_factor(u, s1);
                let st = &mut u.state;
                st.health = (st.health + gain).min(u.stats.max_health);
            }
            let st = &mut u.state;
            if st.potion_until <= s1 {
                st.potion_rate = 0.0;
            }
            if can_shop(u, map, &rules) {
                let p = &mut u.state.progress;
                for s in 0..INVENTORY {
                    if let Some((most, true)) = items::stackable(p.items[s]) {
                        p.charges[s] = most;
                    }
                }
            }
        }
        if rules.passive_gold > 0.0 {
            for u in units.iter_mut().filter(|u| u.kind == UnitKind::Champion) {
                u.state.progress.gold += rules.passive_gold * TICK_DT;
            }
        }
        gear::tick(units, prediction, s0, s1, events);
        crate::veil::update(veils, &events[first_event..], s1);
        for u in units.iter_mut() {
            u.state.kit.expire(s1);
        }
        if !prediction {
            mooring::weigh(units, fixtures, s1, events);
        }
        for u in units.iter_mut().filter(|u| u.state.alive()) {
            let max = u.stats.max_health;
            if u.state.health < max && u.stats.health_regen > 0.0 {
                let gain = u.stats.health_regen * TICK_DT * gear::heal_factor(u, s1);
                u.state.health = (u.state.health + gain).min(max);
            }
            if u.state.shield > 0.0 && u.state.shield_until <= s1 {
                u.state.shield = 0.0;
            }
            if u.state.resource > 0.0
                && let Some(r) = u.champion.map(|c| c.def().resource)
            {
                use crate::champion::ResourceKind;
                let back = match r.kind {
                    ResourceKind::Mana | ResourceKind::Energy => r.regen * TICK_DT,
                    ResourceKind::Rage => crate::champion::RAGE_DECAY * TICK_DT,
                    _ => u.state.resource,
                };
                u.state.resource = (u.state.resource - back).max(0.0);
            }
        }
        self.tick = k;
    }

    pub fn state_hash(&self) -> u64 {
        let mut h = StateHasher::new();
        h.write_u32(self.tick.0);
        let (s, i) = self.rng.state_parts();
        h.write_u64(s);
        h.write_u64(i);
        for u in &self.units {
            h.write_u32(u.id.0);
            h.write_u8(u.owner.map_or(0xff, |p| p.0));
            h.write_u8(u.team as u8);
            u.state.hash_into(&mut h);
            match u.brain {
                None => h.write_u8(0),
                Some(Brain::Patrol { toward_b, .. }) => h.write_u8(1 + toward_b as u8),
                Some(Brain::RigTurret { range }) => {
                    h.write_u8(3);
                    h.write_u16(range);
                }
                Some(Brain::Laner { lane, next }) => {
                    h.write_u8(4);
                    h.write_u8(next);
                    // Lane 0 (single-lane maps) hashes as before.
                    if lane > 0 {
                        h.write_u8(lane);
                    }
                }
                Some(Brain::Tower { heat, cools_at }) => {
                    h.write_u8(5);
                    h.write_u8(heat);
                    h.write_u64(cools_at.0);
                }
                Some(Brain::Monster { camp, home }) => {
                    h.write_u8(6);
                    h.write_u8(camp);
                    h.write_u16(home.x);
                    h.write_u16(home.y);
                }
                Some(Brain::Ward { expires }) => {
                    h.write_u8(7);
                    h.write_u64(expires.0);
                }
                Some(Brain::Summon) => h.write_u8(8),
            }
            if let Some(s) = u.summon {
                s.hash_into(&mut h);
            }
            // Plateless turrets (every one before plating existed) hash as before.
            if u.plates > 0 {
                h.write_u8(0xA0 | u.plates);
            }
        }
        for ids in &self.hidden[..2] {
            h.write_u32(ids.len() as u32);
            for id in ids {
                h.write_u32(id.0);
            }
        }
        self.game.hash_into(&mut h);
        crate::veil::hash_into(&self.veils, &mut h);
        geo::hash_world(self, &mut h);
        h.write_u32(self.next_missile);
        for m in &self.missiles {
            h.write_u32(m.id);
            h.write_f32(m.origin.x);
            h.write_f32(m.origin.y);
            h.write_f32(m.dir.x);
            h.write_f32(m.dir.y);
            h.write_u64(m.spawn_at.0);
            h.write_f32(m.power);
            h.write_f32(m.spec.radius);
            h.write_u8(m.shot);
            // Straight, first-leg missiles hash as before.
            if m.leg > 0 || !m.spec.flight.is_none() {
                h.write_u8(m.leg);
                h.write_u8(m.pass);
                h.write_f32(m.lean);
                h.write_f32(m.bend);
                h.write_f32(m.spec.range);
            }
        }
        for a in &self.areas {
            h.write_u32(a.id);
            h.write_f32(a.center.x);
            h.write_f32(a.center.y);
            h.write_u64(a.detonate_at.0);
            h.write_f32(a.power);
            h.write_f32(a.radius);
            h.write_u8(a.shot);
            // Areas that don't linger hash as before.
            if a.pulses.count > 0 || a.lingering {
                h.write_u8(0xB0 | a.pulses.count);
                h.write_u8(a.lingering as u8);
            }
        }
        for c in &self.channels {
            h.write_u32(c.id);
            h.write_f32(c.origin.x);
            h.write_f32(c.origin.y);
            h.write_f32(c.dir.x);
            h.write_f32(c.dir.y);
            h.write_u64(c.spawn_at.0);
            h.write_f32(c.power);
            h.write_u8(c.strikes);
        }
        for v in &self.struck {
            h.write_u32(v.owner.0);
            h.write_u32(v.cast_seq);
            h.write_u8(v.echo as u8);
            h.write_u32(v.target.0);
        }
        for b in &self.bolts {
            h.write_u32(b.id);
            h.write_u32(b.target.0);
            h.write_f32(b.pos.x);
            h.write_f32(b.pos.y);
            h.write_f32(b.power);
        }
        h.finish()
    }
}

impl Unit {
    /// A champion at full health (also used by client prediction for its own unit).
    pub fn champion(
        id: UnitId,
        owner: PlayerId,
        team: Team,
        champion: ChampionId,
        pos: Vec2,
        home: Vec2,
        stats: Stats,
    ) -> Unit {
        let radii = (CHAMPION_COLLISION_RADIUS, CHAMPION_GAMEPLAY_RADIUS);
        let mut u = Unit::new(id, UnitKind::Champion, team, pos, radii, stats);
        u.owner = Some(owner);
        u.champion = Some(champion);
        u.home = home;
        u.attack = Some(champion.def().attack);
        u
    }
}

/// Attack logic at instant `t` (Attack and AttackMove orders): start a windup when a valid
/// target is in range and the attack timer allows, chase otherwise. Returns the range circle
/// the unit's movement must halt at, if it has a target.
fn think(unit: &mut Unit, roster: &[Target], hidden: &[UnitId], t: SimTime, map: &Map) -> Option<(Vec2, f32)> {
    let atk = unit.attack_spec()?;
    let (me, my_team) = (unit.id, unit.team);
    let st = &mut unit.state;
    if st.kit.ride != UnitId(0) {
        return None; // light has no hands
    }
    if let Some(w) = st.attack {
        // Winding up: rooted; keep facing the committed target.
        let target = roster.iter().find(|r| r.id == w.target)?;
        st.face(target.pos - st.pos);
        return Some((target.pos, atk.range + target.radius));
    }
    let enemy = |r: &&Target| r.team != my_team && r.id != me && hidden.binary_search(&r.id).is_err();
    let target = match st.order {
        Order::Attack(id) => match roster.iter().filter(enemy).find(|r| r.id == id) {
            Some(r) => *r,
            None => {
                st.set_order(Order::Idle, map); // dead or gone
                return None;
            }
        },
        Order::AttackMove(_) => {
            let mut best: Option<(f32, Target)> = None;
            for r in roster.iter().filter(enemy) {
                let gap = r.pos.distance(st.pos) - (atk.range + r.radius);
                if gap <= RANGE_SLACK && best.is_none_or(|(g, b)| (gap, r.id) < (g, b.id)) {
                    best = Some((gap, *r));
                }
            }
            best?.1
        }
        Order::Idle | Order::MoveTo(_) => return None,
    };
    let reach = atk.range + target.radius;
    if target.pos.distance(st.pos) <= reach + RANGE_SLACK {
        // An attack order waits for a follow-through (10 §4.1): only moves and casts cut it.
        if st.cast.is_none()
            && st.dash.is_none()
            && st.stunned_until <= t
            && st.attack_ready_at <= t
            && !st.recovering(t)
        {
            st.attack = Some(AttackWindup { target: target.id, fire_at: t.plus(atk.windup()) });
            st.attack_ready_at = t.plus(atk.period());
            st.attacks = st.attacks.wrapping_add(1);
            st.face(target.pos - st.pos);
        }
    } else if matches!(st.order, Order::Attack(_))
        && st.detour.is_none()
        && st.path.goal().is_none_or(|g| g.distance(target.pos) > REPATH_DISTANCE)
    {
        let straight = [target.pos];
        st.path = if st.flying() {
            Path::from_points(&straight)
        } else {
            Path::from_points(&map.find_path(st.pos, target.pos))
        };
    }
    Some((target.pos, reach))
}

/// Fire the line or area of the cast `c` at `t`, transformed by the caster's augments (06 §3:
/// Multishot, Echo, Broadside, where the ability accepts them). An echo fires once more at
/// reduced power. Returns whether the cast should echo.
fn deliver(
    unit: &Unit,
    c: EchoCast,
    t: SimTime,
    echo: bool,
    map: &Map,
    fixtures: &[crate::terrain::Fixture],
    fired: &mut Vec<Fired>,
) -> bool {
    let Some(ability) = unit.ability_at(c.slot, c.variant) else { return false };
    let (id, team, stats) = (unit.id, unit.team, unit.stats);
    let bonus = ability.bonus_damage_at(unit.state.progress.ranks.get(c.slot as usize).copied().unwrap_or(1));
    let d = augments::delivery(&unit.state.progress.augments);
    let tf = ability.transforms;
    let wide = d.wide && tf.accepts(Transforms::WIDE.0);
    let fundamentals = c.slot < 3 && augments::mods(&unit.state.progress.augments).fundamentals;
    // An effigy throws along with its owner, for a share.
    let mirrored = if unit.summon.is_some() { crate::kit::mirror_share(&ability) } else { 1.0 };
    let scale = mirrored
        * if echo { augments::ECHO_POWER } else { 1.0 }
        * if fundamentals { augments::FUNDAMENTALS_AMP } else { 1.0 }
        * crate::kit::beat_amp(&ability, c.variant);
    // A form's bank goes out with the ability that releases it.
    let bank = if !echo && ability.has(|r| *r == Rider::Bank) { unit.state.kit.bank } else { 0.0 };
    let grown = if unit.formed { 1.0 + unit.state.kit.form.wide_pct as f32 / 100.0 } else { 1.0 };
    let first_shot = if echo { augments::ECHO_SHOT } else { 0 };
    match ability.effect {
        Effect::Line(mut spec) => {
            if wide {
                spec.radius *= augments::WIDE_LINE;
            }
            let power = (spec.damage.raw(stats.attack_damage, stats.ability_power) + bonus) * scale + bank;
            let mut base = Missile {
                id: 0,
                owner: id,
                team,
                origin: unit.state.pos,
                dir: c.dir,
                spec,
                spawn_at: t,
                cast_seq: c.seq,
                power,
                shot: first_shot,
                slot: c.slot,
                item: 0,
                variant: c.variant,
                lean: 0.0,
                bend: 0.0,
                leg: 0,
                pass: 0,
            };
            geo::launch(&mut base, c.point, map);
            fired.push(Fired::Missile(base));
            if d.multishot && tf.accepts(Transforms::MULTISHOT) {
                // One to each side of the aim, 15° apart.
                let (cs, sn) = (augments::SPREAD_COS, augments::SPREAD_SIN);
                let left = Vec2::new(c.dir.x * cs - c.dir.y * sn, c.dir.x * sn + c.dir.y * cs);
                let right = Vec2::new(c.dir.x * cs + c.dir.y * sn, -c.dir.x * sn + c.dir.y * cs);
                fired.push(Fired::Missile(Missile { dir: left, shot: first_shot + 1, ..base }));
                fired.push(Fired::Missile(Missile { dir: right, shot: first_shot + 2, ..base }));
            }
        }
        Effect::Area(a) => {
            let radius = if wide { a.radius * augments::WIDE_AREA } else { a.radius } * grown;
            fired.push(Fired::Area(Area {
                id: 0,
                owner: id,
                team,
                center: c.point,
                radius,
                spawn_at: t,
                detonate_at: t.plus(a.delay),
                kind: a.damage.kind,
                power: (a.damage.raw(stats.attack_damage, stats.ability_power) + bonus) * scale + bank,
                cast_seq: c.seq,
                cc: a.cc,
                shot: first_shot,
                slot: c.slot,
                pulses: a.pulses,
                lingering: false,
                variant: c.variant,
            }));
        }
        Effect::Beam(mut b) => {
            if echo {
                return false;
            }
            // Its recoil's true speed: over a wall the flight is as long as it needs to be. None on
            // held ground.
            if b.recoil > 0.0 && crate::anchor::held(fixtures, unit.state.pos, t).is_some() {
                b.recoil = 0.0;
            } else if b.recoil > 0.0 {
                let dist = b.recoil * secs(b.duration);
                b.recoil =
                    geo::plan_kick(map, unit.state.pos, c.dir, dist, Some(b.duration), unit.collision_radius, t).speed;
            }
            let total = (b.damage.raw(stats.attack_damage, stats.ability_power) + bonus) * scale;
            fired.push(Fired::Channel(Channel {
                id: 0,
                owner: id,
                team,
                origin: unit.state.pos,
                dir: c.dir,
                spec: b,
                spawn_at: t,
                end_at: t.plus(b.duration),
                power: total / b.strikes() as f32,
                cast_seq: c.seq,
                slot: c.slot,
                strikes: 0,
                variant: c.variant,
                moved: t,
            }));
            return false;
        }
        Effect::Haul(h) => {
            let power = (h.damage.raw(stats.attack_damage, stats.ability_power) + bonus) * scale;
            fired.push(Fired::Haul((id, c.slot, h, power, t)));
            return false;
        }
        ref e => {
            if !echo {
                geo::deliver_geo(unit, e, &c, bonus, scale, grown, t, map, fired);
            }
            return false;
        }
    }
    !echo && d.echo && tf.accepts(Transforms::ECHO)
}

/// When a cast started at `t` fires: after its windup, and never at `t` itself. Instants fire
/// before that instant's commands, so a cast due at the instant it was ordered would never fire
/// and hold its caster forever (Stormcall has no windup).
fn windup_end(t: SimTime, windup: SimDuration) -> SimTime {
    SimTime(t.0 + windup.0.max(1))
}

fn secs(d: SimDuration) -> f32 {
    d.0 as f32 / SUBTICKS_PER_SECOND as f32
}

/// Windups, casts and dashes whose instant is `t`.
fn fire_due(
    unit: &mut Unit,
    t: SimTime,
    roster: &[Target],
    fixtures: &[crate::terrain::Fixture],
    fired: &mut Vec<Fired>,
    map: &Map,
    events: &mut Vec<SimEvent>,
) {
    let (id, team, stats) = (unit.id, unit.team, unit.stats);
    if unit.state.kit.brace_until == t {
        geo::unbrace(unit, t, fired);
    }
    if unit.state.kit.flying_until == t {
        // Down on the nearest ground.
        unit.state.kit.flying_until = SimTime(0);
        if unit.state.dash.is_none() {
            unit.state.settle_on(map, unit.collision_radius);
        }
        unit.state.detour = None;
        unit.state.route(map);
    }
    if let Some(c) = unit.state.cast
        && c.fire_at == t
    {
        unit.state.cast = None;
        let echo = EchoCast {
            slot: c.slot,
            dir: c.dir,
            point: c.point,
            at: t.plus(SimDuration::from_millis(augments::ECHO_DELAY_MS)),
            seq: c.seq,
            variant: c.variant,
        };
        if deliver(unit, echo, t, false, map, fixtures, fired) {
            unit.state.echo = Some(echo);
        }
        if unit.kind == UnitKind::Champion
            && let Some(a) = unit.ability_at(c.slot, c.variant)
        {
            if a.has(|r| *r == Rider::Bank) {
                unit.state.kit.end_form();
            }
            for r in a.riders {
                if let Rider::Form(f) = r {
                    unit.state.kit.take_form(f, t);
                }
            }
            unit.state.start_recovery(a.timing(c.slot), t);
            geo::after_fire(unit, &a.effect, c.dir, t, map, fixtures, events);
            if let Effect::Moor(m) = a.effect {
                mooring::let_go(unit, &m, c.slot, c.point, t, map);
            }
        }
    }
    if let Some(e) = unit.state.echo
        && e.at == t
    {
        unit.state.echo = None;
        if unit.state.alive() {
            deliver(unit, e, t, true, map, fixtures, fired);
        }
    }
    if let Some(w) = unit.state.attack
        && w.fire_at == t
    {
        unit.state.attack = None;
        let own = unit.champion.map_or(Passive::None, |c| c.def().passive);
        unit.state.kit.show(own, t);
        if let Some(atk) = unit.attack_spec()
            && let Some(target) = roster.iter().find(|r| r.id == w.target)
        {
            let (mut power, share) = lane::turret_shot(
                &mut unit.brain,
                stats.attack_damage,
                t,
                target.kind,
                target.range,
                target.max_health,
            );
            // A summon's blow is its owner's, for a share, with nothing on top.
            if let Some(s) = unit.summon {
                fired.push(Fired::Nip {
                    owner: id,
                    slot: s.slot,
                    target: w.target,
                    power: power * s.share_pct as f32 / 100.0,
                    at: t,
                });
                return;
            }
            let passives = gear::of(unit);
            // Spellblade (the augment's or an item's): an armed attack adds a share of the base
            // attack damage, and disarms.
            if unit.state.spellblade_until > t
                && let Some(c) = unit.champion
            {
                let base = c.def().stats_at(unit.state.progress.level).attack_damage;
                let augment: f32 = if augments::mods(&unit.state.progress.augments).spellblade { 1.0 } else { 0.0 };
                let item = match passives.find(|p| matches!(p, Passive::Spellblade { .. })) {
                    Some((Passive::Spellblade { base_ad }, _)) => base_ad,
                    _ => 0.0,
                };
                power += base * augment.max(item);
                unit.state.spellblade_until = SimTime(0);
                if item > 0.0 {
                    unit.state.progress.gear.passive_ready[gear::SPELLBLADE] = t.plus(gear::SPELLBLADE_COOLDOWN);
                }
            }
            power += mooring::dead_weight(unit, target.kind);
            // Every third attack (Gale Saber).
            if let Some((Passive::ThirdHit { base, bonus_ad }, _)) =
                passives.find(|p| matches!(p, Passive::ThirdHit { .. }))
                && unit.state.attacks.is_multiple_of(3)
            {
                power += base + bonus_ad * gear::bonus_ad(unit);
            }
            // Quicken: attacking grants speed.
            if let Some((Passive::Quicken { speed, ms }, _)) = passives.find(|p| matches!(p, Passive::Quicken { .. })) {
                unit.state.fx.quick = speed as u8;
                unit.state.fx.quick_until = t.plus(SimDuration::from_millis(ms));
            }
            if atk.bolt_speed <= 0.0 {
                fired.push(Fired::Melee { owner: id, target: w.target, power, at: t });
            } else {
                let bolt = Bolt {
                    id: 0,
                    owner: id,
                    team,
                    target: w.target,
                    origin: unit.state.pos,
                    pos: unit.state.pos,
                    speed: atk.bolt_speed,
                    launched_at: t,
                    power,
                    kind: if share { DamageKind::True } else { DamageKind::Physical },
                    leg: 0,
                };
                fired.push(Fired::Bolt(bolt));
                // Fanfire: more bolts at the enemies nearest the target, for a share.
                if let Some((Passive::Fanfire { targets, share, radius }, _)) =
                    passives.find(|p| matches!(p, Passive::Fanfire { .. }))
                {
                    let mut near: Vec<&Target> = roster
                        .iter()
                        .filter(|r| r.team != team && r.id != w.target && r.id != id)
                        .filter(|r| matches!(r.kind, UnitKind::Champion | UnitKind::Minion | UnitKind::Monster))
                        .filter(|r| (r.pos - target.pos).length() <= radius + r.radius)
                        .collect();
                    near.sort_by(|a, b| {
                        (a.pos - target.pos)
                            .length_sq()
                            .total_cmp(&(b.pos - target.pos).length_sq())
                            .then(a.id.cmp(&b.id))
                    });
                    for r in near.into_iter().take(targets as usize) {
                        fired.push(Fired::Bolt(Bolt { target: r.id, power: power * share, ..bolt }));
                    }
                }
            }
        }
    }
    if let Some(d) = unit.state.dash
        && d.end_at == t
    {
        if let Some((target, slot)) = d.strike
            && slot >= ITEM_STRIKE
        {
            // An item's dash (Plunge): its strike.
            let item = unit.state.progress.items.get((slot - ITEM_STRIKE) as usize).copied().unwrap_or(0);
            if let Some(Active::Plunge { base, bonus_ad, .. }) = items::item(item).map(|i| i.active) {
                let power = base + bonus_ad * gear::bonus_ad(unit);
                let kind = DamageKind::Physical;
                fired.push(Fired::Strike { owner: id, slot, target, power, kind, cc: Cc::None, at: t, item });
            }
        } else if let Some((target, slot)) = d.strike
            && let Some(a) = unit.ability_at(slot, d.variant)
            && let Effect::Lunge(l) = a.effect
        {
            let rank = unit.state.progress.ranks.get(slot as usize).copied().unwrap_or(1);
            let mut power = l.damage.raw(stats.attack_damage, stats.ability_power) + a.bonus_damage_at(rank);
            power *= crate::kit::beat_amp(&a, d.variant);
            if slot < 3 && augments::mods(&unit.state.progress.augments).fundamentals {
                power *= augments::FUNDAMENTALS_AMP;
            }
            fired.push(Fired::Strike { owner: id, slot, target, power, kind: l.damage.kind, cc: l.cc, at: t, item: 0 });
        }
        unit.state.dash = None;
        if d.mode != DashMode::Slide && !unit.state.flying() {
            unit.state.settle_on(map, unit.collision_radius);
        }
        if d.mode == DashMode::Haul {
            mooring::take_up(unit, t, events);
        } else if let Some((UnitId(0), slot)) = d.strike {
            geo::hop_on(unit, slot, d.variant, t, roster);
        }
        unit.state.detour = None;
        unit.state.route(map);
        let landing = Timing { follow_through: d.recover, ..Timing::NONE };
        unit.state.start_recovery(landing, t);
    }
}

/// What a cast may look at and create besides the caster: start-of-tick units (targets of
/// lunges and ally effects), what the caster's team can't see, and effects on others.
struct CastContext<'a> {
    roster: &'a [Target],
    hidden: &'a [UnitId],
    fixtures: &'a [crate::terrain::Fixture],
    fired: &'a mut Vec<Fired>,
}

fn apply_command(
    unit: &mut Unit,
    c: &Command,
    t: SimTime,
    map: &Map,
    rules: &Rules,
    ctx: CastContext,
    events: &mut Vec<SimEvent>,
) {
    let may_shop = can_shop(unit, map, rules);
    let st = &mut unit.state;
    // Acting cancels a recall.
    if matches!(
        c.kind,
        CommandKind::MoveTo(_)
            | CommandKind::AttackMove(_)
            | CommandKind::Attack(_)
            | CommandKind::Stop
            | CommandKind::Cast { .. }
            | CommandKind::UseItem(_)
            | CommandKind::UseTrinket(_)
            | CommandKind::UseItemAt { .. }
    ) {
        st.recall_until = SimTime(0);
    }
    match c.kind {
        // A newer order replaces a buffered cast (one slot, the latest wins: 10 §4.1).
        CommandKind::MoveTo(q) => {
            st.cancel_attack(t);
            st.end_soft_recovery(t);
            st.buffered = None;
            st.hop_off(q.to_vec2(), unit.collision_radius, map);
            st.set_order(Order::MoveTo(q), map);
            geo::enter_tunnels(unit, ctx.fixtures, t, true, map, events);
        }
        CommandKind::AttackMove(q) => {
            st.cancel_attack(t);
            st.end_soft_recovery(t);
            st.buffered = None;
            st.set_order(Order::AttackMove(q), map);
        }
        CommandKind::Attack(target) => {
            if target == unit.id {
                return;
            }
            st.buffered = None;
            if st.attack.is_some_and(|w| w.target != target) {
                st.cancel_attack(t);
            }
            // An attack order doesn't cut a follow-through: it waits for it (the cancel tech
            // needs a move or a cast).
            if st.order != Order::Attack(target) {
                st.set_order(Order::Attack(target), map);
            }
        }
        CommandKind::Stop => {
            st.cancel_attack(t);
            st.end_soft_recovery(t);
            st.buffered = None;
            st.set_order(Order::Idle, map);
            if st.kit.held {
                st.kit.end_ride(); // nobody is carried against their will
            }
        }
        CommandKind::UseTrinket(q) if map.layout.wards && st.alive() && unit.kind == UnitKind::Champion => {
            use crate::wards::*;
            let p = &mut st.progress;
            if p.trinket == TRINKET_LENS {
                if p.trinket_ready <= t {
                    p.sweep_until = t.plus(SWEEP_FOR);
                    p.trinket_ready = t.plus(LENS_COOLDOWN);
                }
            } else if p.trinket_charges > 0 {
                let pos = placement(st.pos, q.to_vec2());
                if map.walkable(pos, 1.0) {
                    p.trinket_charges -= 1;
                    if p.trinket_ready.0 == 0 {
                        p.trinket_ready = t.plus(TOTEM_RECHARGE);
                    }
                    let expires = t.plus(stealth_life(p.level));
                    let (id, team) = (unit.id, unit.team);
                    ctx.fired.push(Fired::Ward { owner: id, team, kind: WardKind::Stealth, pos, expires });
                }
            }
        }
        CommandKind::UseItemAt { slot, target } => {
            use_item(unit, slot, Some(target.to_vec2()), t, c.seq, map, ctx, events)
        }
        // Not on this map, dead, or not a champion.
        CommandKind::UseTrinket(_) => {}
        CommandKind::ChooseTrinket(k) => {
            let p = &mut st.progress;
            if may_shop && map.layout.wards && k <= crate::wards::TRINKET_LENS && p.trinket != k {
                p.trinket = k;
                p.trinket_charges = 0;
                p.trinket_ready = t.plus(crate::wards::TRINKET_SWAP);
            }
        }
        CommandKind::ChooseSpell(spell) => {
            let p = &mut st.progress;
            if may_shop && spell <= crate::ability::SPELL_CLAIM && p.spell_f != spell {
                p.spell_f = spell;
                st.cooldowns[5] = st.cooldowns[5].max(t.plus(SPELL_SWAP_COOLDOWN));
            }
        }
        CommandKind::Recall => {
            // Champions on maps with a fountain, free to act (not casting, dashing or held).
            let home = map.layout.fountains[unit.team as usize].is_some();
            if unit.kind == UnitKind::Champion
                && home
                && st.alive()
                && !st.recalling()
                && st.cast.is_none()
                && st.dash.is_none()
                && !st.hard_locked(t)
            {
                st.cancel_attack(t);
                st.end_soft_recovery(t);
                st.buffered = None;
                st.set_order(Order::Idle, map);
                st.recall_until = t.plus(RECALL);
            }
        }
        CommandKind::Cast { slot, target } => {
            // Abilities buffer (10 §4.2): a cast ordered during a windup, a dash or a hard
            // lock waits for it to end instead of being dropped.
            // A recast pressed a moment early waits for its stage the same way.
            let early = unit.opens(slot, t).is_some();
            let st = &mut unit.state;
            if st.alive() && (st.cast.is_some() || st.dash.is_some() || st.hard_locked(t) || early) {
                st.buffered = Some(BufferedCast { slot, target, seq: c.seq });
            } else {
                try_cast(unit, slot, target.to_vec2(), t, c.seq, map, ctx, events);
            }
        }
        CommandKind::LevelUp(slot) => {
            let p = &mut st.progress;
            if p.points > 0
                && let Some(rank) = p.ranks.get_mut(slot as usize)
                && *rank < crate::champion::max_rank(slot, p.level)
            {
                *rank += 1;
                p.points -= 1;
            }
        }
        CommandKind::Buy(_) | CommandKind::Sell(_) | CommandKind::Undo => shop(unit, c.kind, map, rules),
        CommandKind::SwapItems { a, b } => st.progress.swap_items(a as usize, b as usize),
        CommandKind::UseItem(slot) => use_item(unit, slot, None, t, c.seq, map, ctx, events),
        CommandKind::BuyAnvil if rules.augments && may_shop => {
            let p = &mut st.progress;
            if p.level >= crate::anvils::MIN_LEVEL && p.gold >= crate::anvils::COST && p.anvil_offer[0] == 0 {
                let lucky = augments::mods(&p.augments).anvil_luck;
                p.anvil_offer = crate::anvils::roll(p.augment_seed, p.anvils, lucky);
                p.anvils = p.anvils.saturating_add(1);
                p.gold -= crate::anvils::COST;
            }
        }
        CommandKind::PickAnvil(choice) => {
            let p = &mut st.progress;
            if let Some(&c) = p.anvil_offer.get(choice as usize)
                && let Some((tier, stat)) = crate::anvils::unpack(c)
            {
                let i = crate::anvils::STATS.iter().position(|s| *s == stat).unwrap_or(0);
                p.anvil[i] = p.anvil[i].saturating_add(crate::anvils::TIER_UNITS[tier.min(2) as usize]);
                p.anvil_offer = [0; crate::anvils::CHOICES];
            }
        }
        CommandKind::BuyAnvil => {}
        CommandKind::PickAugment(choice) if rules.augments => augments::pick(&mut st.progress, choice),
        CommandKind::RerollAugment(choice) if rules.augments => {
            augments::reroll_for(&mut st.progress, choice, rules.horde)
        }
        CommandKind::PickAugment(_) | CommandKind::RerollAugment(_) => {}
    }
}

/// Whether a dead champion's command still applies: it changes the champion's build, not the
/// world (LoL lets the dead rank up, shop and draft).
fn works_while_dead(kind: CommandKind) -> bool {
    matches!(
        kind,
        CommandKind::LevelUp(_)
            | CommandKind::Buy(_)
            | CommandKind::Sell(_)
            | CommandKind::Undo
            | CommandKind::PickAugment(_)
            | CommandKind::RerollAugment(_)
            | CommandKind::BuyAnvil
            | CommandKind::PickAnvil(_)
            | CommandKind::ChooseSpell(_)
            | CommandKind::ChooseTrinket(_)
            | CommandKind::SwapItems { .. }
    )
}

/// How close to the middle of its own shop a champion can buy (D101): at the counter, or a few
/// steps from it (the shop's foot is 380 u wide each way).
pub const SHOP_REACH: f32 = 700.0;
/// Where the simulation doesn't know the shop's place (maps from the editor), buying works this
/// far around the fountain, on whose rim the shop stands.
pub const SHOP_MARGIN: f32 = 350.0;

/// Whether `unit` may shop now (01 §11, ARAM rule 06 §2): ranked matches only, while dead, inside
/// its own fountain or at its own shop.
pub fn can_shop(unit: &Unit, map: &Map, rules: &Rules) -> bool {
    rules.ranked
        && unit.kind == UnitKind::Champion
        && (!unit.state.alive()
            || map.layout.fountains[unit.team as usize].is_some_and(|(c, r)| {
                let near = |p: Vec2, reach: f32| (unit.state.pos - p).length() <= reach;
                match map.layout.shops[unit.team as usize] {
                    Some(shop) => near(c, r) || near(shop, SHOP_REACH),
                    None => near(c, r + SHOP_MARGIN),
                }
            }))
}

/// Buy or sell (stats follow at the next tick's recompute). Invalid requests do nothing.
fn shop(unit: &mut Unit, kind: CommandKind, map: &Map, rules: &Rules) {
    if !matches!(kind, CommandKind::Buy(_) | CommandKind::Sell(_) | CommandKind::Undo) || !can_shop(unit, map, rules) {
        return;
    }
    let p = &mut unit.state.progress;
    let shopper = items::Shopper {
        wards: map.layout.wards,
        claim: p.spell_f == crate::ability::SPELL_CLAIM,
        quest: p.gear.quest,
    };
    match kind {
        CommandKind::Buy(id) if items::sold_by_charge(id) => {
            // Potions and control wards stack in a slot (up to its charges); a flask is one per
            // champion, full. Control wards only where wards are allowed.
            let (Some(item), Some((most, refills))) = (items::item(id), items::stackable(id)) else { return };
            if item.cost > p.gold || (items::placeable(id) && !map.layout.wards) {
                return;
            }
            let held = p.items.iter().position(|i| *i == id);
            let before = Trade { items: p.items, charges: p.charges, gold: -item.cost };
            match held {
                Some(_) if refills => return,
                Some(s) if p.charges[s] < most => p.charges[s] += 1,
                _ => {
                    let Some(s) = p.items.iter().position(|i| *i == 0) else { return };
                    p.items[s] = id;
                    p.charges[s] = if refills { most } else { 1 };
                }
            }
            p.push_trade(before);
            p.gold -= item.cost;
        }
        CommandKind::Buy(id) => {
            let Some((cost, used)) = items::price(id, &p.items) else { return };
            let mut inv = p.items;
            for s in used {
                inv[s] = 0;
            }
            // 18 §2: one starter, boots, support item and hatchling; one of each legendary.
            if !items::may_buy(id, &inv, shopper) {
                return;
            }
            let Some(slot) = inv.iter().position(|i| *i == 0) else { return };
            if cost > p.gold {
                return;
            }
            inv[slot] = id;
            p.push_trade(Trade { items: p.items, charges: p.charges, gold: -cost });
            // Slots whose item changed hold no charges; an item with charges (a lantern's
            // wards) comes full.
            for ((c, new), old) in p.charges.iter_mut().zip(inv).zip(p.items) {
                if new != old {
                    *c = 0;
                }
            }
            if let Some((most, _)) = items::stackable(id) {
                p.charges[slot] = most;
            }
            p.items = inv;
            p.gold -= cost;
        }
        CommandKind::Sell(slot) => {
            let (before, charges) = (p.items, p.charges);
            let s = slot as usize;
            if let Some(i) = p.items.get_mut(s)
                && let Some(item) = items::item(*i)
            {
                // A stack of potions sells by the potion; anything else whole.
                let n = match items::stackable(item.id) {
                    Some((_, false)) if items::sold_by_charge(item.id) => charges[s].max(1) as f32,
                    _ => 1.0,
                };
                let refund = item.cost * n * items::SELL_REFUND;
                *i = 0;
                p.charges[s] = 0;
                p.gold += refund;
                p.push_trade(Trade { items: before, charges, gold: refund });
            }
        }
        CommandKind::Undo if p.undo_len > 0 => {
            p.undo_len -= 1;
            let t = p.undo[p.undo_len as usize];
            p.items = t.items;
            p.charges = t.charges;
            p.gold -= t.gold;
        }
        _ => {}
    }
}

/// Place a ward (server): a champion keeps `wards::MAX_STEALTH` stealth wards and
/// `MAX_CONTROL` control wards out; a new one removes its oldest past that.
fn place_ward(
    units: &mut Vec<Unit>,
    next_unit: &mut u32,
    owner: UnitId,
    team: Team,
    kind: crate::wards::WardKind,
    pos: Vec2,
    expires: SimTime,
) {
    use crate::wards::*;
    let most = if kind == WardKind::Stealth { MAX_STEALTH } else { MAX_CONTROL };
    let mine: Vec<UnitId> = units
        .iter()
        .filter(|u| u.placed_by == Some(owner) && u.ward == Some(kind) && u.state.alive())
        .map(|u| u.id)
        .collect();
    // Ids grow with time: the first ones are the oldest.
    for old in mine.iter().take((mine.len() + 1).saturating_sub(most)) {
        if let Some(u) = units.iter_mut().find(|u| u.id == *old) {
            u.state = UnitState { respawn_at: Some(SimTime(u64::MAX)), ..UnitState::new(u.state.pos, 0.0) };
        }
    }
    let id = UnitId(*next_unit);
    *next_unit += 1;
    units.push(ward_unit(id, kind, team, pos, owner, expires));
}

/// Windstride Belt's bolts (Surge, 18 §4): a fan of these.
pub const SURGE_BOLT: LineSkillshot = LineSkillshot {
    windup: SimDuration(0),
    speed: 1500.0,
    radius: 40.0,
    range: 750.0,
    damage: crate::ability::Damage::NONE,
    cc: Cc::None,
    flight: crate::flight::Flight::NONE,
};
/// (cos, sin) of −40° to 40° in 10° steps: Surge's fan (no trigonometry in the sim).
const FAN: [(f32, f32); 9] = [
    (0.766_044_4, -0.642_787_6),
    (0.866_025_4, -0.5),
    (0.939_692_6, -0.342_020_15),
    (0.984_807_8, -0.173_648_18),
    (1.0, 0.0),
    (0.984_807_8, 0.173_648_18),
    (0.939_692_6, 0.342_020_15),
    (0.866_025_4, 0.5),
    (0.766_044_4, 0.642_787_6),
];
/// Item dashes' speeds (Plunge, Surge).
pub const PLUNGE_SPEED: f32 = 1500.0;
pub const SURGE_SPEED: f32 = 1200.0;
/// A dash strike's slot for the item in inventory slot `s` (`DashMove::strike`).
pub const ITEM_STRIKE: u8 = 8;

/// Use the item in `slot` at `t` (18 §4), aimed at `point` (the cursor) when it's aimed:
/// drink a potion, place a ward, or use an active. Actives with a cooldown need a champion
/// free of stuns, stasis and dashes; they start their cooldown and tell everyone
/// (`SimEvent::ItemUsed`). What touches the user happens now (predicted); what touches others
/// is fired for phase 3.
#[allow(clippy::too_many_arguments)]
fn use_item(
    unit: &mut Unit,
    slot: u8,
    point: Option<Vec2>,
    t: SimTime,
    seq: u32,
    map: &Map,
    ctx: CastContext,
    events: &mut Vec<SimEvent>,
) {
    let s = slot as usize;
    if s >= INVENTORY || !unit.state.alive() || unit.kind != UnitKind::Champion {
        return;
    }
    let id = unit.state.progress.items[s];
    let Some(item) = items::item(id) else { return };
    let (uid, team, level) = (unit.id, unit.team, unit.state.progress.level);
    match item.active {
        Active::None => return,
        Active::Consumable { heal, duration_ms, refills, .. } => {
            // Drink: it heals over time from now (a second one while one runs adds its time).
            // A potion stack shrinks by one and is gone at zero; a flask keeps its slot.
            let st = &mut unit.state;
            if st.progress.charges[s] == 0 {
                return;
            }
            st.progress.charges[s] -= 1;
            if st.progress.charges[s] == 0 && !refills {
                st.progress.items[s] = 0;
            }
            let duration = SimDuration::from_millis(duration_ms);
            let rate = heal / duration.0 as f32 * SUBTICKS_PER_SECOND as f32;
            st.potion_until = if st.potion_until > t { st.potion_until.plus(duration) } else { t.plus(duration) };
            st.potion_rate = st.potion_rate.max(rate);
            return;
        }
        Active::ControlWard { .. } | Active::StealthWard { .. } => {
            // A ward at the cursor (maps with wards); control wards are used up.
            let control = matches!(item.active, Active::ControlWard { .. });
            let st = &mut unit.state;
            let Some(q) = point else { return };
            if !map.layout.wards || st.progress.charges[s] == 0 {
                return;
            }
            let pos = crate::wards::placement(st.pos, q);
            if !map.walkable(pos, 1.0) {
                return;
            }
            st.progress.charges[s] -= 1;
            if control && st.progress.charges[s] == 0 {
                st.progress.items[s] = 0;
            }
            let (kind, expires) = if control {
                (crate::wards::WardKind::Control, SimTime(0))
            } else {
                (crate::wards::WardKind::Stealth, t.plus(crate::wards::stealth_life(level)))
            };
            ctx.fired.push(Fired::Ward { owner: uid, team, kind, pos, expires });
            return;
        }
        _ => {}
    }
    let Some(cooldown) = item.active.cooldown() else { return };
    let st = &unit.state;
    if st.progress.gear.ready[s] > t || st.stunned_until > t || st.dash.is_some() {
        return;
    }
    let here = st.pos;
    let aim = point.unwrap_or(here);
    if matches!(item.active, Active::Plunge { .. } | Active::Surge { .. })
        && mooring::refuses(ctx.fixtures, uid, here, t, events)
    {
        return;
    }
    match item.active {
        Active::ReapingArc { .. } => {
            // The attack timer resets: the next attack can start at once.
            unit.state.attack_ready_at = unit.state.attack_ready_at.min(t);
            ctx.fired.push(Fired::ItemNova { owner: uid, item: id, at: t });
        }
        Active::Bloodletting { .. } | Active::Quake { .. } => {
            ctx.fired.push(Fired::ItemNova { owner: uid, item: id, at: t });
        }
        Active::Fleet { pct, ms, .. } => unit.state.fx.hasten(pct, t.plus(SimDuration::from_millis(ms)), 0, t),
        Active::Plunge { range, .. } => {
            let st = &unit.state;
            if st.rooted_until > t || st.cast.is_some() {
                return;
            }
            // The visible enemy champion nearest the cursor, in range.
            let pick = ctx
                .roster
                .iter()
                .filter(|r| {
                    r.team != team
                        && r.kind == UnitKind::Champion
                        && !ctx.hidden.contains(&r.id)
                        && (r.pos - here).length() <= range + r.radius
                        && (r.pos - aim).length() <= SUPPORT_PICK + r.radius
                })
                .min_by(|a, b| (a.pos - aim).length_sq().total_cmp(&(b.pos - aim).length_sq()).then(a.id.cmp(&b.id)));
            let Some(victim) = pick else { return };
            let gameplay_radius = unit.gameplay_radius;
            let st = &mut unit.state;
            st.cancel_attack(t);
            let to_victim = victim.pos - st.pos;
            let dir = to_victim.normalize_or_zero();
            let dist = (to_victim.length() - victim.radius - gameplay_radius * 0.5).max(0.0);
            let to = st.pos + dir * dist;
            let end_at = SimTime(t.0 + ((dist / PLUNGE_SPEED * SUBTICKS_PER_SECOND as f32).ceil() as u64).max(1));
            let strike = Some((victim.id, ITEM_STRIKE + slot));
            let recover = SimDuration(0);
            st.dash = Some(DashMove {
                dir,
                to,
                speed: PLUNGE_SPEED,
                end_at,
                strike,
                recover,
                variant: 0,
                mode: DashMode::Slide,
            });
            st.face(dir);
            st.detour = None;
            events.push(SimEvent::Dashed { unit: uid, from: st.pos, to, at: t, end_at });
        }
        Active::Encase { ms, .. } => {
            // Stasis: untargetable and unable to act until it ends.
            let until = t.plus(SimDuration::from_millis(ms));
            let st = &mut unit.state;
            st.fx.stasis_until = until;
            st.stunned_until = st.stunned_until.max(until);
            st.cancel_attack(t);
            st.cast = None;
            st.recovery = None;
            st.buffered = None;
            st.set_order(Order::Idle, map);
            unit.encased = true;
        }
        Active::Surge { dash, bolts, base, ap_ratio, .. } => {
            let st = &unit.state;
            let dir = (aim - here).normalize_or_zero();
            if st.rooted_until > t || st.cast.is_some() || dir == Vec2::ZERO {
                return;
            }
            // The fan, 10° apart and centered on the aim, from where the dash starts.
            let power = base + ap_ratio * unit.stats.ability_power;
            let n = bolts.min(FAN.len() as u8) as usize;
            for (i, (cs, sn)) in FAN[(FAN.len() - n) / 2..][..n].iter().copied().enumerate() {
                let i = i as u8;
                let d = Vec2::new(dir.x * cs - dir.y * sn, dir.x * sn + dir.y * cs);
                ctx.fired.push(Fired::Missile(Missile {
                    id: 0,
                    owner: uid,
                    team,
                    origin: here,
                    dir: d,
                    spec: SURGE_BOLT,
                    spawn_at: t,
                    cast_seq: seq,
                    power,
                    shot: i,
                    slot: 0,
                    item: id,
                    variant: 0,
                    lean: 0.0,
                    bend: 0.0,
                    leg: 0,
                    pass: 0,
                }));
            }
            let radius = unit.collision_radius;
            let st = &mut unit.state;
            st.cancel_attack(t);
            let to = blink_landing(map, here, dir, dash, radius);
            let dist = (to - here).length();
            let end_at = SimTime(t.0 + ((dist / SURGE_SPEED * SUBTICKS_PER_SECOND as f32).ceil() as u64).max(1));
            st.dash = Some(DashMove {
                dir,
                to,
                speed: SURGE_SPEED,
                end_at,
                strike: None,
                recover: SimDuration(0),
                variant: 0,
                mode: DashMode::Slide,
            });
            st.face(dir);
            st.detour = None;
            events.push(SimEvent::Dashed { unit: uid, from: here, to, at: t, end_at });
        }
        Active::Petrify { base, bonus_hp, ms, cut, .. } => {
            let until = t.plus(SimDuration::from_millis(ms));
            let amount = base + bonus_hp * gear::bonus_health(unit);
            gear::shield(unit, amount, until, t, events);
            unit.state.fx.petrify_cut = (cut * 100.0).round() as u8;
            unit.state.fx.petrify_until = until;
        }
        Active::Embrace { base, per_level, ms, .. } => {
            let amount = base + per_level * level as f32;
            gear::shield(unit, amount, t.plus(SimDuration::from_millis(ms)), t, events);
            ctx.fired.push(Fired::ItemNova { owner: uid, item: id, at: t });
        }
        Active::Absolve { range, heal, heal_missing, speed, ms, .. } => {
            // The allied champion nearest the cursor, in range; else the user.
            let ally = ctx
                .roster
                .iter()
                .filter(|r| {
                    r.team == team
                        && r.id != uid
                        && r.kind == UnitKind::Champion
                        && r.summon.is_none()
                        && (r.pos - here).length() <= range + r.radius
                        && (r.pos - aim).length() <= SUPPORT_PICK + r.radius
                })
                .min_by(|a, b| (a.pos - aim).length_sq().total_cmp(&(b.pos - aim).length_sq()).then(a.id.cmp(&b.id)));
            match ally {
                Some(a) => ctx.fired.push(Fired::ItemSupport { owner: uid, target: a.id, item: id, at: t }),
                None => absolve(unit, heal, heal_missing, speed, ms, t, events),
            }
        }
        _ => return,
    }
    unit.state.progress.gear.ready[s] = t.plus(cooldown);
    events.push(SimEvent::ItemUsed { unit: uid, item: id, at: t, point: aim, seq });
}

/// Validate and start a cast at `t` (03 §5: the sim validates everything). Skillshots and
/// areas wind up (rooted); dashes, blinks and shields take effect at once.
#[allow(clippy::too_many_arguments)]
fn try_cast(
    unit: &mut Unit,
    slot: u8,
    target: Vec2,
    t: SimTime,
    seq: u32,
    map: &Map,
    ctx: CastContext,
    events: &mut Vec<SimEvent>,
) {
    let variant = unit.variant_at(slot, t);
    let Some(ability) = unit.ability_at(slot, variant) else { return };
    let stage = unit.state.kit.stage_at(slot, t);
    // What a release releases: the ability it follows.
    let base = unit.ability(slot).map(|a| a.effect);
    let mut release = false;
    let thieved = slot == 3 && unit.state.kit.stolen.is_some();
    let own = unit.champion.map_or(Passive::None, |c| c.def().passive);
    let mods = augments::mods(&unit.state.progress.augments);
    let passives = gear::of(unit);
    let grown = match passives.find(|p| matches!(p, Passive::Hatchling(_))) {
        Some((Passive::Hatchling(kind), _)) if unit.state.progress.gear.grown() => Some(kind),
        _ => None,
    };
    if slot == 3 && mods.fundamentals {
        return; // Fundamentals: no ultimate
    }
    let (id, team, radius) = (unit.id, unit.team, unit.collision_radius);
    let (stats, gameplay_radius) = (unit.stats, unit.gameplay_radius);
    let timing = if unit.kind == UnitKind::Champion { ability.timing(slot) } else { Timing::NONE };
    let resource = unit.champion.map_or(crate::champion::Resource::NONE, |c| c.def().resource);
    let st = &mut unit.state;
    if !st.can_cast(t, slot) {
        return;
    }
    let haul = matches!(ability.effect, Effect::HaulIn(_));
    let cost = if stage > 0 || haul { 0.0 } else { resource.cost(slot) }; // a recast is paid for
    if cost > 0.0 && resource.available(st.resource, st.health, st.progress.level) < cost {
        return;
    }
    if mooring::carries(&ability.effect) && mooring::refuses(ctx.fixtures, id, st.pos, t, events) {
        return; // held where it stands: nothing starts, nothing is spent
    }
    if st.kit.ride != UnitId(0)
        && matches!(
            ability.effect,
            Effect::Dash(_) | Effect::Lunge(_) | Effect::Blink(_) | Effect::Trade(_) | Effect::Effigy(_)
        )
    {
        st.kit.end_ride(); // going somewhere on one's own feet
    }
    let to = target - st.pos;
    let dir = to.normalize_or_zero();
    let len = to.length();
    // When the cast's effect happens: recast windows and beats count from then.
    let mut done_at = t;
    match ability.effect {
        Effect::Line(spec) => {
            if dir == Vec2::ZERO {
                return;
            }
            st.cancel_attack(t);
            st.face(dir);
            let fire_at = windup_end(t, spec.windup);
            done_at = fire_at;
            st.cast = Some(Cast { slot, dir, point: target, fire_at, seq, mobile: timing.mobile, variant });
            events.push(SimEvent::CastStarted { unit: id, slot, at: t, dir, point: target, fire_at, seq, variant });
        }
        Effect::Beam(b) => {
            if dir == Vec2::ZERO {
                return;
            }
            st.cancel_attack(t);
            st.face(dir);
            let fire_at = windup_end(t, b.windup);
            done_at = fire_at;
            st.cast = Some(Cast { slot, dir, point: target, fire_at, seq, mobile: timing.mobile, variant });
            events.push(SimEvent::CastStarted { unit: id, slot, at: t, dir, point: target, fire_at, seq, variant });
        }
        Effect::Area(a) => {
            st.cancel_attack(t);
            let point = if len > a.range { st.pos + dir * a.range } else { target };
            st.face(dir);
            let fire_at = windup_end(t, a.windup);
            done_at = fire_at;
            st.cast = Some(Cast { slot, dir, point, fire_at, seq, mobile: timing.mobile, variant });
            events.push(SimEvent::CastStarted { unit: id, slot, at: t, dir, point, fire_at, seq, variant });
        }
        Effect::Dash(d) => {
            if dir == Vec2::ZERO || st.rooted_until > t {
                return;
            }
            st.cancel_attack(t);
            let mv = geo::plan_dash(map, st.pos, dir, len, &d, radius, t);
            let (to, end_at) = (mv.to, mv.end_at);
            done_at = end_at;
            // A hop remembers what it is: what it lands beside opens the next (`fire_due`).
            let strike = d.hop.then_some((UnitId(0), slot));
            st.dash = Some(DashMove { recover: timing.follow_through, strike, variant, ..mv });
            st.face(dir);
            st.detour = None;
            events.push(SimEvent::Dashed { unit: id, from: st.pos, to, at: t, end_at });
            if d.veil.some() {
                events.push(SimEvent::Veiled {
                    unit: id,
                    team,
                    center: to,
                    radius: d.veil.radius,
                    from: end_at,
                    until: end_at.plus(d.veil.duration),
                });
            }
        }
        Effect::Haul(h) => {
            if st.kit.strung_until <= t {
                return; // nothing to pull on
            }
            st.cancel_attack(t);
            let fire_at = windup_end(t, h.windup);
            done_at = fire_at;
            st.cast = Some(Cast { slot, dir, point: target, fire_at, seq, mobile: timing.mobile, variant });
            events.push(SimEvent::CastStarted { unit: id, slot, at: t, dir, point: target, fire_at, seq, variant });
        }
        Effect::Strike(s) => {
            // From the anchor, once it has landed; else from the caster.
            let planted = st.kit.planted().filter(|_| variant::effect(variant) == variant::EMPOWERED);
            if dir == Vec2::ZERO && planted.is_none() {
                return;
            }
            st.cancel_attack(t);
            st.face(dir);
            let fire_at = windup_end(t, s.windup).max(planted.map_or(SimTime(0), |(_, lands)| lands));
            done_at = fire_at;
            st.cast = Some(Cast { slot, dir, point: target, fire_at, seq, mobile: timing.mobile, variant });
            events.push(SimEvent::CastStarted { unit: id, slot, at: t, dir, point: target, fire_at, seq, variant });
            let held = crate::anchor::held(ctx.fixtures, st.pos, t).is_some();
            if s.step > 0.0 && s.windup.0 > 1 && st.rooted_until <= t && !held {
                // Into the blow: there just before it falls.
                let end_at = SimTime(fire_at.0 - 1);
                let speed = s.step / secs(SimDuration(end_at.0 - t.0));
                st.dash = Some(DashMove::to(dir, st.pos + dir * s.step, speed, end_at));
                st.detour = None;
            }
        }
        Effect::Raise(_) | Effect::Passage(_) | Effect::Mirror(_) | Effect::Moor(_) => {
            if dir == Vec2::ZERO {
                return;
            }
            let (windup, range) = match ability.effect {
                Effect::Raise(r) if r.along => (r.windup, f32::MAX),
                Effect::Raise(r) => (r.windup, r.range),
                Effect::Passage(p) => (p.windup, p.range),
                Effect::Mirror(m) => (m.windup, m.range),
                Effect::Moor(m) => (m.windup, m.range),
                _ => return,
            };
            st.cancel_attack(t);
            st.face(dir);
            let point = if len > range { st.pos + dir * range } else { target };
            let fire_at = windup_end(t, windup);
            done_at = fire_at;
            st.cast = Some(Cast { slot, dir, point, fire_at, seq, mobile: timing.mobile, variant });
            events.push(SimEvent::CastStarted { unit: id, slot, at: t, dir, point, fire_at, seq, variant });
        }
        Effect::Mist(m) => {
            let point = if len > m.range { st.pos + dir * m.range } else { target };
            let mut clouds =
                crate::terrain::contour(map, point, m.reach, m.clouds as usize, m.gap, radius.max(m.radius * 0.4));
            if clouds.is_empty() {
                clouds.push(point);
            }
            for center in clouds {
                let until = t.plus(m.duration);
                events.push(SimEvent::Veiled { unit: id, team, center, radius: m.radius, from: t, until });
            }
        }
        Effect::Brace(b) => {
            let k = &mut st.kit;
            (k.brace_until, k.brace_slot, k.stored) = (t.plus(b.duration), slot, 0.0);
        }
        Effect::Lunge(l) => {
            if st.rooted_until > t {
                return;
            }
            // The visible enemy champion or minion closest to the cursor, in range.
            let pick = ctx
                .roster
                .iter()
                .filter(|r| {
                    r.team != team
                        && matches!(r.kind, UnitKind::Champion | UnitKind::Minion | UnitKind::Summon)
                        && !ctx.hidden.contains(&r.id)
                        && (r.pos - st.pos).length() <= l.range + r.radius
                        && (r.pos - target).length() <= LUNGE_PICK + r.radius
                })
                .min_by(|a, b| {
                    (a.pos - target).length_sq().total_cmp(&(b.pos - target).length_sq()).then(a.id.cmp(&b.id))
                });
            let Some(victim) = pick else { return };
            st.cancel_attack(t);
            let to_victim = victim.pos - st.pos;
            let dir = to_victim.normalize_or_zero();
            let dist = (to_victim.length() - victim.radius - gameplay_radius * 0.5).max(0.0);
            let to = st.pos + dir * dist;
            let end_at = SimTime(t.0 + ((dist / l.speed * SUBTICKS_PER_SECOND as f32).ceil() as u64).max(1));
            done_at = end_at;
            st.dash = Some(DashMove {
                dir,
                to,
                speed: l.speed,
                end_at,
                strike: Some((victim.id, slot)),
                recover: timing.follow_through,
                variant,
                mode: DashMode::Slide,
            });
            st.face(dir);
            st.detour = None;
            events.push(SimEvent::Dashed { unit: id, from: st.pos, to, at: t, end_at });
        }
        Effect::Support(sup) => {
            let rank = st.progress.ranks.get(slot as usize).copied().unwrap_or(1);
            let bonus = ability.bonus_damage_at(rank);
            let ally = if sup.range > 0.0 {
                ctx.roster
                    .iter()
                    .filter(|r| {
                        r.team == team
                            && r.id != id
                            && r.kind == UnitKind::Champion
                            && r.summon.is_none()
                            && (r.pos - st.pos).length() <= sup.range + r.radius
                            && (r.pos - target).length() <= SUPPORT_PICK + r.radius
                    })
                    .min_by(|a, b| {
                        (a.pos - target).length_sq().total_cmp(&(b.pos - target).length_sq()).then(a.id.cmp(&b.id))
                    })
            } else {
                None
            };
            // Heal and shield power (18 §3) makes them stronger.
            let power = 1.0 + stats.heal_power;
            let heal = if sup.heal > 0.0 || sup.heal_missing > 0.0 {
                (sup.heal + sup.heal_ap * stats.ability_power + if sup.shield > 0.0 { 0.0 } else { bonus }) * power
            } else {
                0.0
            };
            let shield =
                if sup.shield > 0.0 { (sup.shield + sup.shield_ap * stats.ability_power + bonus) * power } else { 0.0 };
            let heal_missing = sup.heal_missing * power;
            let until = t.plus(sup.duration);
            match ally {
                Some(a) => {
                    let (owner, target) = (id, a.id);
                    ctx.fired.push(Fired::Support { owner, target, heal, heal_missing, shield, until, at: t });
                    if ability.has(|r| matches!(r, Rider::Bind { .. })) {
                        ctx.fired.push(Fired::Bind((id, slot, variant, a.id, t)));
                        // Tied to her: she has her part of the shield.
                        if stage == 0 {
                            gear::shield_state(st, &stats, id, shield, until, t, events);
                        }
                    }
                }
                None => {
                    // On the caster itself: at once, so prediction shows it.
                    let missing = stats.max_health - st.health;
                    gear::heal_state(st, &stats, id, heal + heal_missing * missing, t, events);
                    gear::shield_state(st, &stats, id, shield, until, t, events);
                }
            }
        }
        Effect::Blink(b) => {
            if dir == Vec2::ZERO {
                return;
            }
            st.cancel_attack(t);
            st.face(dir);
            let from = st.pos;
            st.pos = blink_landing(map, from, dir, len.min(b.range), radius);
            st.detour = None;
            st.stuck = 0;
            st.route(map);
            events.push(SimEvent::Blinked { unit: id, from, to: st.pos, at: t });
            if b.left.some() {
                let rank = st.progress.ranks.get(slot as usize).copied().unwrap_or(1);
                let l = b.left;
                ctx.fired.push(Fired::Area(Area {
                    id: 0,
                    owner: id,
                    team,
                    center: from,
                    radius: l.radius,
                    spawn_at: t,
                    detonate_at: windup_end(t, l.delay),
                    kind: l.damage.kind,
                    power: l.damage.raw(stats.attack_damage, stats.ability_power) + ability.bonus_damage_at(rank),
                    cast_seq: seq,
                    cc: l.cc,
                    shot: 0,
                    slot,
                    pulses: Pulses::NONE,
                    lingering: false,
                    variant,
                }));
            }
        }
        Effect::Strings(s) => {
            let point = if len > s.range { st.pos + dir * s.range } else { target };
            let any = ctx.roster.iter().any(|r| {
                matches!(r.summon, Some((SummonKind::Puppet | SummonKind::Risen, o)) if o == id)
                    && r.pos.distance(point) <= s.reach
            });
            if !any {
                return;
            }
            st.face(dir);
            done_at = t.plus(s.delay);
            ctx.fired.push(Fired::Strings { owner: id, slot, variant, spec: s, point, at: t });
        }
        Effect::Ride(r) => {
            let near = |a: &&Target| (a.pos - target).length() <= crate::bonds::PICK + a.radius;
            let Some(a) = ally_near(ctx.roster, id, team, st.pos, target, r.range).filter(near) else { return };
            st.cancel_attack(t);
            st.set_order(Order::Idle, map);
            (st.kit.ride, st.kit.ride_until, st.kit.held) = (a.id, t.plus(r.duration), false);
            if r.shield > 0.0 {
                let rank = st.progress.ranks.get(slot as usize).copied().unwrap_or(1);
                let raw = r.shield + r.shield_ap * stats.ability_power + ability.bonus_damage_at(rank);
                ctx.fired.push(Fired::Support {
                    owner: id,
                    target: a.id,
                    heal: 0.0,
                    heal_missing: 0.0,
                    shield: raw * (1.0 + stats.heal_power),
                    until: t.plus(r.duration),
                    at: t,
                });
            }
        }
        Effect::Call(c) => {
            let Some(a) = ally_near(ctx.roster, id, team, st.pos, target, c.range) else { return };
            if mooring::refuses(ctx.fixtures, id, a.pos, t, events) {
                return; // they can't leave
            }
            let flight = a.pos.distance(st.pos) / crate::bonds::CARRY_SPEED;
            done_at = t.plus(SimDuration((flight * SUBTICKS_PER_SECOND as f32) as u64));
            ctx.fired.push(Fired::Call { owner: id, target: a.id, hold: c.hold, at: t });
        }
        Effect::Throw(s) => {
            st.face(dir);
            ctx.fired.push(Fired::Throw { owner: id, slot, variant, spec: s, point: target, at: t });
        }
        Effect::Steal(s) => {
            // The visible enemy champion nearest the cursor who has something to take.
            let (robbed, until) = (st.kit.robbed, st.kit.robbed_until);
            let pick = ctx
                .roster
                .iter()
                .filter(|r| {
                    r.team != team
                        && r.kind == UnitKind::Champion
                        && !ctx.hidden.contains(&r.id)
                        && !(r.id == robbed && until > t)
                        && (r.pos - st.pos).length() <= s.range + r.radius
                        && (r.pos - target).length() <= crate::bonds::PICK + r.radius
                        && r.champion.and_then(|c| c.ability(3)).is_some_and(|a| !matches!(a.effect, Effect::Steal(_)))
                })
                .min_by(|a, b| {
                    (a.pos - target).length_sq().total_cmp(&(b.pos - target).length_sq()).then(a.id.cmp(&b.id))
                });
            let Some(v) = pick else { return };
            st.face((v.pos - st.pos).normalize_or_zero());
            let k = &mut st.kit;
            (k.stolen, k.stolen_until, k.spent) = (v.champion, t.plus(s.keep), false);
            (k.robbed, k.robbed_until) = (v.id, t.plus(s.again));
        }
        Effect::HaulIn(h) => {
            let Some(dash) = mooring::plan_haul(st, radius, &h, slot, variant, t, map) else { return };
            st.cancel_attack(t);
            st.face(dash.dir);
            st.detour = None;
            st.dash = Some(dash);
            done_at = dash.end_at;
            events.push(SimEvent::Dashed { unit: id, from: st.pos, to: dash.to, at: t, end_at: dash.end_at });
        }
        Effect::Hold(_) | Effect::Tide(_) => {
            let (radius, delay, duration, kind) = match ability.effect {
                Effect::Hold(h) => (h.radius, h.delay, h.duration, FixtureKind::Hold),
                Effect::Tide(w) => {
                    let (with_pct, against_pct) = (w.with_pct, w.against_pct);
                    let kind = FixtureKind::Tide { with_pct, against_pct, out: false, turned: SimTime(0) };
                    (w.radius, w.delay, w.duration, kind)
                }
                _ => return,
            };
            // Where the anchor stands, or will; else where the caster stands, and there it stays.
            let planted = st.kit.planted().filter(|_| variant::effect(variant) == variant::EMPOWERED);
            let (at, lands) = planted.unwrap_or((st.pos, SimTime(0)));
            let from = t.plus(delay).max(lands);
            let ground = mooring::ground((id, team), slot, seq, at, radius, (from, from.plus(duration)), kind);
            ctx.fired.push(Fired::Fixture(ground));
        }
        Effect::Turn(n) => {
            let mine = |f: &&crate::terrain::Fixture| {
                f.owner == id && matches!(f.kind, FixtureKind::Tide { out: false, .. }) && f.until > t.plus(n.delay)
            };
            let Some(old) = ctx.fixtures.iter().filter(mine).max_by_key(|f| f.from) else { return };
            let FixtureKind::Tide { with_pct, against_pct, .. } = old.kind else { return };
            let kind = FixtureKind::Tide { with_pct, against_pct, out: true, turned: t };
            let time = (t.plus(n.delay), old.until);
            let ground = mooring::ground((id, team), slot, seq, old.a, old.radius, time, kind);
            ctx.fired.push(Fired::Fixture(ground));
        }
        Effect::Shield(s) => {
            st.shield = s.amount;
            st.shield_until = t.plus(s.duration);
            events.push(SimEvent::Shielded { unit: id, amount: s.amount, at: t, until: st.shield_until });
        }
        Effect::Guard(g) => {
            let k = &mut st.kit;
            (k.guard_until, k.guard_slot, k.guard_variant) = (t.plus(g.duration), slot, variant);
        }
        Effect::Form(f) => {
            st.kit.take_form(f, t);
            if f.flying {
                st.route(map); // straight there now
            }
        }
        Effect::Effigy(e) => {
            let from = st.pos;
            let mut center = from;
            let dir = if dir == Vec2::ZERO { st.facing } else { dir };
            if e.scatter > 0.0 {
                // A ring of them, the caster somewhere in it: only its own client knows where.
                st.cancel_attack(t);
                center = crate::kit::ring_center(map, from, target, e.range, radius);
                let n = e.count + 1;
                st.pos = crate::kit::ring_place(map, center, dir, e.scatter, n, crate::kit::own_place(seq, n), radius);
                st.detour = None;
                st.stuck = 0;
                st.set_order(Order::Idle, map);
                events.push(SimEvent::Blinked { unit: id, from, to: st.pos, at: t });
            } else if e.range > 0.0 {
                // Thrown ahead: the caster goes on with what it was doing.
                center = crate::kit::ring_center(map, from, target, e.range, radius);
            }
            ctx.fired.push(Fired::Effigy { owner: id, slot, spec: e, seq, from, center, dir, at: t });
        }
        Effect::Trade(tr) => {
            // One's own effigy nearest the cursor.
            let pick = ctx
                .roster
                .iter()
                .filter(|r| r.summon == Some((SummonKind::Effigy, id)) && (r.pos - st.pos).length() <= tr.range)
                .min_by(|a, b| {
                    (a.pos - target).length_sq().total_cmp(&(b.pos - target).length_sq()).then(a.id.cmp(&b.id))
                });
            let Some(e) = pick else { return };
            st.cancel_attack(t);
            let from = st.pos;
            st.pos = e.pos;
            st.detour = None;
            st.stuck = 0;
            st.set_order(Order::Idle, map);
            st.kit.from_the_dark(own, t);
            ctx.fired.push(Fired::Traded { owner: id, with: e.id, to: from, at: t });
            events.push(SimEvent::Blinked { unit: id, from, to: st.pos, at: t });
        }
        Effect::Release => match base {
            Some(Effect::Brace(_)) => release = true,
            Some(Effect::Ride(r)) => {
                let from = st.pos;
                st.kit.end_ride();
                // On held ground only to the friend's side.
                let held = crate::anchor::held(ctx.fixtures, from, t).is_some();
                let step = if held { r.step.min(2.0 * radius) } else { r.step };
                st.pos = blink_landing(map, from, dir, len.min(step), radius);
                st.detour = None;
                st.stuck = 0;
                events.push(SimEvent::Blinked { unit: id, from, to: st.pos, at: t });
            }
            Some(Effect::Line(s)) if s.flight.split.range > 0.0 => {
                ctx.fired.push(Fired::Split { owner: id, slot, at: t });
            }
            _ => {}
        },
        Effect::Claim(c) => {
            // The visible monster or enemy minion closest to the cursor, in range; none, no cast.
            let pick = ctx
                .roster
                .iter()
                .filter(|r| {
                    let flint = grown == Some(items::Hatchling::Flintling) && r.kind == UnitKind::Champion;
                    (r.kind == UnitKind::Monster || (matches!(r.kind, UnitKind::Minion) || flint) && r.team != team)
                        && !ctx.hidden.contains(&r.id)
                        && (r.pos - st.pos).length() <= c.range + r.radius
                        && (r.pos - target).length() <= crate::ability::CLAIM_PICK + r.radius
                })
                .min_by(|a, b| {
                    (a.pos - target).length_sq().total_cmp(&(b.pos - target).length_sq()).then(a.id.cmp(&b.id))
                });
            let Some(victim) = pick else { return };
            let power = if st.progress.camps >= crate::jungle::CLAIM_UPGRADE_CAMPS { c.upgraded } else { c.damage };
            st.face((victim.pos - st.pos).normalize_or_zero());
            ctx.fired.push(Fired::Claim { owner: id, target: victim.id, power, at: t });
            if grown == Some(items::Hatchling::Windling) {
                use crate::items::hatchling::*;
                st.fx.hasten(WIND_SPEED, t.plus(SimDuration::from_millis(WIND_MS)), WIND_MS as u16, t);
            }
        }
    }
    // Instant casts (supports, shields, blinks, dashes, lunges) still tell clients a cast
    // happened, so they can animate it (and tell one dash from another, A10); `fire_at == at`
    // marks it instant.
    if matches!(
        ability.effect,
        Effect::Support(_)
            | Effect::Shield(_)
            | Effect::Blink(_)
            | Effect::Dash(_)
            | Effect::Lunge(_)
            | Effect::Claim(_)
            | Effect::Mist(_)
            | Effect::Brace(_)
            | Effect::Guard(_)
            | Effect::Form(_)
            | Effect::Effigy(_)
            | Effect::Trade(_)
            | Effect::Strings(_)
            | Effect::Ride(_)
            | Effect::Call(_)
            | Effect::Throw(_)
            | Effect::Steal(_)
            | Effect::HaulIn(_)
            | Effect::Hold(_)
            | Effect::Tide(_)
            | Effect::Turn(_)
            | Effect::Release
    ) {
        events.push(SimEvent::CastStarted { unit: id, slot, at: t, dir, point: target, fire_at: t, seq, variant });
    }
    // A new cast ends any follow-through still running (10 §4.1).
    st.recovery = None;
    // Casting shows an unseen caster, unless it's trading places with its double.
    if !matches!(ability.effect, Effect::Trade(_)) {
        st.kit.show(own, t);
    }
    for r in ability.riders {
        // Riders on casting belong to the cast itself, not to its recasts.
        match r {
            Rider::Stealth { duration, haste_pct } if stage == 0 => {
                (st.kit.stealth_until, st.kit.stealth_haste) = (t.plus(duration), haste_pct);
            }
            Rider::Haste { pct, duration } if stage == 0 => {
                st.fx.hasten(pct, t.plus(duration), 0, t);
            }
            Rider::Mirror { .. } => {
                let mobile = timing.mobile;
                ctx.fired.push(Fired::Mirror {
                    owner: id,
                    slot,
                    variant,
                    point: target,
                    fire_at: done_at,
                    mobile,
                    at: t,
                });
            }
            _ => {}
        }
    }
    // Follow-up casts: the next stage opens, or the last one closes the ability.
    let hops = matches!(ability.effect, Effect::Dash(d) if d.hop);
    if hops {
        st.kit.close_recast(slot); // the landing opens the next (`geo::hop_on`)
    } else if slot < 4 && ability.recast.count() > 0 {
        let next = stage + 1;
        let white_hot = variant::effect(variant) == variant::EMPOWERED && !matches!(own, Passive::DeadWeight { .. });
        if next <= ability.recast.count() && !white_hot {
            st.kit.open_recast(slot, next, done_at.plus(ability.recast.gap), done_at.plus(ability.recast.window));
        } else {
            st.kit.close_recast(slot);
        }
    }
    // The furnace: a white-hot cast empties it, any other Q, W or E stokes it.
    if let Passive::Furnace { stacks, ms } = own
        && slot < 3
        && stage == 0
    {
        let hot = variant::effect(variant) == variant::EMPOWERED;
        st.kit.heat = if hot { 0 } else { (st.kit.heat + 1).min(stacks) };
        st.kit.heat_until = if hot { SimTime(0) } else { t.plus(SimDuration::from_millis(ms)) };
    }
    if stage > 0 || haul {
        if release {
            geo::unbrace(unit, t, ctx.fired);
        }
        return; // paid for, and the cooldown already runs
    }
    if thieved {
        // Cast once; what it still does (recasts, a form, what's in the air) remembers whose it is.
        st.kit.spent = true;
        st.kit.stolen_until = t.plus(crate::bonds::SPENT_FOR);
        return;
    }
    let cooldown = cooldown_of(unit, &ability, slot);
    let st = &mut unit.state;
    st.cooldowns[slot as usize] = t.plus(cooldown);
    // The cost, once the cast is sure to happen (01 §9).
    if cost > 0.0 {
        use crate::champion::ResourceKind;
        match resource.kind {
            ResourceKind::Mana | ResourceKind::Energy => st.resource += cost,
            ResourceKind::Rage => st.resource = (st.resource - cost).max(0.0),
            ResourceKind::Health => st.health = (st.health - cost).max(1.0),
            ResourceKind::None => {}
        }
    }
    if mods.spellblade && slot < 4 {
        st.spellblade_until = t.plus(SimDuration::from_millis(augments::SPELLBLADE_MS));
    }
    // An item's Spellblade arms for longer, off its cooldown (18 §4).
    if slot < 4
        && passives.find(|p| matches!(p, Passive::Spellblade { .. })).is_some()
        && st.progress.gear.passive_ready[gear::SPELLBLADE] <= t
    {
        st.spellblade_until = st.spellblade_until.max(t.plus(gear::SPELLBLADE_WINDOW));
    }
}

/// `slot`'s cooldown for `unit` now, `a` cast from it. Ability haste (02 §8) shortens Q W E R, not
/// utility spells; whole sub-ticks.
fn cooldown_of(unit: &Unit, a: &Ability, slot: u8) -> SimDuration {
    let hyper = if slot < 3 && unit.state.progress.hyper { HYPER_HASTE } else { 0.0 };
    let haste = unit.stats.ability_haste + hyper;
    let rank = unit.state.progress.ranks.get(slot as usize).copied().unwrap_or(1);
    let cooldown = a.cooldown_at(rank);
    if slot < 4 && haste > 0.0 {
        return SimDuration((cooldown.0 as f64 * 100.0 / (100.0 + haste as f64)).round() as u64);
    }
    cooldown
}

/// The allied champion nearest `target` within `range` of `from`.
fn ally_near(roster: &[Target], me: UnitId, team: Team, from: Vec2, target: Vec2, range: f32) -> Option<&Target> {
    roster
        .iter()
        .filter(|r| r.team == team && r.id != me && r.kind == UnitKind::Champion && r.summon.is_none())
        .filter(|r| (r.pos - from).length() <= range + r.radius)
        .min_by(|a, b| (a.pos - target).length_sq().total_cmp(&(b.pos - target).length_sq()).then(a.id.cmp(&b.id)))
}

/// Where a blink toward `dir` lands: the farthest walkable, in-bounds point on the line, so a
/// blink can cross a thin wall but never ends inside one.
pub(crate) fn blink_landing(map: &Map, from: Vec2, dir: Vec2, dist: f32, radius: f32) -> Vec2 {
    let mut d = dist;
    loop {
        let p = from + dir * d;
        if map.walkable(p, radius) && map.in_bounds(p, radius) {
            return p;
        }
        if d <= 0.0 {
            return from;
        }
        d = (d - 10.0).max(0.0);
    }
}

/// The ground effects play out on, and what they add to it.
struct Ground<'a> {
    map: &'a Map,
    fixtures: &'a mut Vec<crate::terrain::Fixture>,
    hidden: &'a [Vec<UnitId>; 3],
    sweeps: &'a mut Vec<Sweep>,
    swept: &'a mut Vec<(UnitId, u32, UnitId)>,
    next_missile: &'a mut u32,
    /// Splits asked for: whose missiles of which slot, and when.
    splits: Vec<(UnitId, u8, SimTime)>,
    /// Areas that went off this tick, for what they wake (`bonds::settle`).
    blasts: &'a mut Vec<Area>,
    ties: &'a [Tie],
    /// Where threads' missiles ended (`tie::settle`).
    caught: &'a mut Vec<tie::Caught>,
}

impl Ground<'_> {
    fn id(&mut self) -> u32 {
        *self.next_missile += 1;
        *self.next_missile - 1
    }
}

/// Phase 3 on the server: missiles, areas and bolts against the units' motion this tick.
/// Returns who immobilized a champion, and when (Bulwark, 18 §6).
#[allow(clippy::too_many_arguments)]
fn resolve_effects(
    units: &mut [Unit],
    missiles: &mut Vec<Missile>,
    areas: &mut Vec<Area>,
    channels: &mut Vec<Channel>,
    bolts: &mut Vec<Bolt>,
    struck: &mut Vec<VolleyHit>,
    rng: &mut Pcg32,
    start_pos: &[(UnitId, Vec2)],
    s0: SimTime,
    s1: SimTime,
    mut ground: Ground,
    events: &mut Vec<SimEvent>,
) -> Vec<(UnitId, SimTime)> {
    let map = ground.map;
    let mut held: Vec<(UnitId, SimTime)> = Vec::new();
    // Skillshots and areas hit units, not structures (those take attacks only).
    let motion: Vec<(UnitId, Team, f32, Vec2, Vec2)> = units
        .iter()
        .filter(|u| u.targetable() && !u.kind.is_structure() && u.kind != UnitKind::Ward)
        .map(|u| {
            let start = start_pos.iter().find(|(id, _)| *id == u.id).map_or(u.state.pos, |(_, p)| *p);
            (u.id, u.team, u.gameplay_radius, start, u.state.pos)
        })
        .collect();
    let positions: Vec<(UnitId, Vec2)> = units.iter().map(|u| (u.id, u.state.pos)).collect();
    let pos_of = |id: UnitId| positions.iter().find(|(i, _)| *i == id).map(|(_, p)| *p);
    // In order; what a missile turns into (25 §4.2) flies on at once, in the same tick.
    let mut queue: Vec<Missile> = std::mem::take(missiles);
    queue.reverse();
    while let Some(m) = queue.pop() {
        if m.spawn_at >= s1 {
            missiles.push(m); // waiting for its next jump
            continue;
        }
        let a = m.spawn_at.max(s0);
        let mut b = m.end_at().min(s1);
        let volley = m.volley();
        let flight = m.spec.flight;
        let thread = tie::carries(units, ground.ties, &m);
        let mut snag = geo::snag(&m, a, b, map, ground.fixtures);
        if flight.split.range > 0.0
            && let Some(&(.., at)) =
                ground.splits.iter().find(|&&(o, slot, at)| o == m.owner && slot == m.slot && at >= a && at <= b)
            && snag.is_none_or(|(t, _)| at < t)
        {
            snag = Some((at, geo::Snag::Asked));
        }
        if let Some((at, _)) = snag {
            b = at;
        }
        let mut hits: Vec<(SimTime, UnitId)> = motion
            .iter()
            .filter(|&&(id, team, ..)| team != m.team && id != m.owner)
            .filter(|&&(id, ..)| match thread {
                Some(tie::Passes::LesserAnd(held)) => {
                    id != held && units.iter().any(|u| u.id == id && u.seeming() == UnitKind::Champion)
                }
                Some(tie::Passes::Lesser) => units.iter().any(|u| u.id == id && u.seeming() == UnitKind::Champion),
                _ => true,
            })
            .filter(|&&(id, ..)| {
                !struck.iter().any(|h| (h.owner, h.cast_seq, h.echo, h.pass) == volley && h.target == id)
            })
            .filter_map(|&(id, _, r, q0, q1)| m.first_hit(a, b, s0, q0, q1, r).map(|at| (at, id)))
            .collect();
        hits.sort();
        if let Some(heal) = crate::bonds::mend(units, m.owner, m.slot, m.variant) {
            for u in units.iter_mut() {
                let ally = u.kind == UnitKind::Champion && u.team == m.team && u.id != m.owner && u.targetable();
                if !ally || struck.iter().any(|h| (h.owner, h.cast_seq, h.echo, h.pass) == volley && h.target == u.id) {
                    continue;
                }
                let q0 = start_pos.iter().find(|(id, _)| *id == u.id).map_or(u.state.pos, |(_, p)| *p);
                if let Some(at) = m.first_hit(a, b, s0, q0, u.state.pos, u.gameplay_radius) {
                    struck.push(VolleyHit {
                        owner: volley.0,
                        cast_seq: volley.1,
                        echo: volley.2,
                        target: u.id,
                        pass: volley.3,
                    });
                    gear::heal(u, heal, at, events);
                }
            }
        }
        let mut end: Option<(SimTime, geo::End)> = None;
        for (at, target) in hits {
            // Still alive (an earlier effect this tick may have killed it).
            if !units.iter().any(|u| u.id == target && u.targetable()) {
                continue;
            }
            struck.push(VolleyHit { owner: volley.0, cast_seq: volley.1, echo: volley.2, target, pass: volley.3 });
            if !flight.pierce {
                events.push(SimEvent::MissileHit { id: m.id, target, at });
                end = Some((at, geo::End::Hit(target)));
            }
            // One that bursts on a hit deals its damage in the burst.
            if flight.pierce || flight.burst.radius <= 0.0 {
                let from = if matches!(m.spec.cc, Cc::Push { .. }) {
                    m.position_at(at) - m.heading_at(at) * 200.0
                } else {
                    pos_of(m.owner).unwrap_or(m.origin)
                };
                let amp = damage_amp(units, m.owner, target, true, rng);
                let by = Hitter::find(units, m.owner, at);
                let origin = if m.item != 0 { DamageOrigin::Item(m.item) } else { DamageOrigin::Ability(m.slot) };
                if let Some(u) = units.iter_mut().find(|u| u.id == target)
                    && !guarded(u, at, events)
                {
                    if thread.is_some() && end.is_some() {
                        let pos = u.state.pos;
                        let (owner, slot, variant) = (m.owner, m.slot, m.variant);
                        ground.caught.push(tie::Caught {
                            owner,
                            slot,
                            variant,
                            target: Some(target),
                            pos,
                            wall: false,
                            at,
                        });
                    }
                    if apply_cc(u, m.spec.cc, m.owner, at, from, s1, map, events) {
                        held.push((m.owner, at));
                    }
                    let dealt = deal_damage(u, &by, origin, m.power * amp, m.spec.damage.kind, at, events);
                    if m.item == 0 {
                        after_ability_hit(units, m.owner, target, dealt, at, events);
                    }
                }
            }
            if end.is_some() {
                break;
            }
        }
        if end.is_none() {
            if let Some((at, what)) = snag {
                events.push(SimEvent::MissileExpired { id: m.id, at });
                end = Some((at, geo::End::Snag(what)));
            } else if m.end_at() <= s1 {
                events.push(SimEvent::MissileExpired { id: m.id, at: m.end_at() });
                end = Some((m.end_at(), geo::End::Spent));
            }
        }
        let Some((at, end)) = end else {
            missiles.push(m);
            continue;
        };
        if thread.is_some() && !matches!(end, geo::End::Hit(_)) {
            let (owner, slot, variant, pos) = (m.owner, m.slot, m.variant, m.position_at(at));
            let wall = matches!(end, geo::End::Snag(_));
            ground.caught.push(tie::Caught { owner, slot, variant, target: None, pos, wall, at });
        }
        if flight.is_none() && !matches!(end, geo::End::Snag(_)) {
            continue;
        }
        let p = m.position_at(at);
        let (born, burst) =
            geo::aftermath(&m, p, at, end, units, ground.fixtures, ground.hidden, struck, map, s1, events);
        let born: Vec<Missile> = born.into_iter().map(|n| Missile { id: ground.id(), ..n }).collect();
        events.extend(born.iter().map(|n| SimEvent::MissileSpawned(*n)));
        queue.extend(born.into_iter().rev());
        if let Some(a) = burst {
            let a = Area { id: ground.id(), ..a };
            events.push(SimEvent::AreaSpawned(a));
            areas.push(a);
        }
    }
    held.extend(geo::resolve_sweeps(units, ground.sweeps, ground.swept, &motion, rng, s0, s1, map, events));
    // A volley's hits matter only while some of its missiles still fly.
    struck.retain(|h| missiles.iter().any(|m| m.volley() == (h.owner, h.cast_seq, h.echo, h.pass)));
    areas.retain_mut(|a| {
        if a.detonate_at > s1 {
            return true;
        }
        let frac = (a.detonate_at.0.saturating_sub(s0.0)) as f32 / SUBTICKS as f32;
        if !a.lingering {
            events.push(SimEvent::AreaDetonated { id: a.id, at: a.detonate_at });
            ground.blasts.push(*a);
        }
        for &(id, team, r, q0, q1) in &motion {
            let reach = a.radius + r;
            if team != a.team && (q0.lerp(q1, frac) - a.center).length_sq() <= reach * reach {
                let amp = damage_amp(units, a.owner, id, true, rng);
                let by = Hitter::find(units, a.owner, a.detonate_at);
                let Some(u) = units.iter_mut().find(|u| u.id == id) else { continue };
                if guarded(u, a.detonate_at, events) {
                    continue;
                }
                if apply_cc(u, a.cc, a.owner, a.detonate_at, a.center, s1, map, events) {
                    held.push((a.owner, a.detonate_at));
                }
                let dealt =
                    deal_damage(u, &by, DamageOrigin::Ability(a.slot), a.power * amp, a.kind, a.detonate_at, events);
                after_ability_hit(units, a.owner, id, dealt, a.detonate_at, events);
            }
        }
        // A lingering area strikes again (damage over time): weaker, with its own CC.
        if a.pulses.count > 0 {
            if !a.lingering {
                a.power *= a.pulses.share;
                a.cc = a.pulses.cc;
                a.lingering = true;
            }
            a.pulses.count -= 1;
            a.detonate_at = a.detonate_at.plus(a.pulses.every);
            return true;
        }
        false
    });
    channels.retain_mut(|c| {
        loop {
            let at = c.strike_at(c.strikes);
            if at > s1 || at > c.end_at {
                return at <= c.end_at;
            }
            // Interrupted: dead, or hard CC took the channel's lock (`apply_cc`).
            let still =
                units.iter().find(|u| u.id == c.owner).is_some_and(|u| u.state.alive() && u.state.recovery.is_some());
            if !still {
                events.push(SimEvent::BeamInterrupted { id: c.id, at });
                return false;
            }
            let frac = (at.0.saturating_sub(s0.0)) as f32 / SUBTICKS as f32;
            c.origin = c.origin_at(at);
            c.moved = at;
            let candidates = motion.iter().map(|&(id, team, r, q0, q1)| (id, team, r, q0.lerp(q1, frac)));
            if let Some((target, _)) = c.first_on_beam(candidates) {
                let amp = damage_amp(units, c.owner, target, true, rng);
                let by = Hitter::find(units, c.owner, at);
                if let Some(u) = units.iter_mut().find(|u| u.id == target)
                    && !guarded(u, at, events)
                {
                    if apply_cc(u, c.spec.cc, c.owner, at, c.origin, s1, map, events) {
                        held.push((c.owner, at));
                    }
                    let dealt = deal_damage(
                        u,
                        &by,
                        DamageOrigin::Ability(c.slot),
                        c.power * amp,
                        c.spec.damage.kind,
                        at,
                        events,
                    );
                    after_ability_hit(units, c.owner, target, dealt, at, events);
                }
            }
            c.strikes += 1;
        }
    });
    let mut landed: Vec<(UnitId, UnitId, f32, SimTime)> = Vec::new();
    let mut bounced: Vec<Bolt> = Vec::new();
    bolts.retain_mut(|b| {
        if !units.iter().any(|u| u.id == b.target && u.targetable()) {
            events.push(SimEvent::AttackLanded { id: b.id, target: b.target, at: s1, hit: false });
            return false;
        }
        let Some(target) = units.iter().find(|u| u.id == b.target) else { return false };
        let from = b.launched_at.max(s0);
        let dt = (s1.0 - from.0) as f32 / SUBTICKS_PER_SECOND as f32;
        let to = target.state.pos - b.pos;
        let gap = (to.length() - target.gameplay_radius).max(0.0);
        let step = b.speed * dt;
        if gap <= step {
            let at = SimTime(from.0 + (gap / b.speed * SUBTICKS_PER_SECOND as f32) as u64).min(s1);
            events.push(SimEvent::AttackLanded { id: b.id, target: b.target, at, hit: true });
            bounced.extend(geo::ricochet(units, b, at, ground.hidden));
            // A bounce is damage only: on-hit effects belong to the shot itself.
            if let Some(dealt) = land_attack(units, b.owner, b.target, b.power, b.kind, at, rng, events)
                && b.leg == 0
            {
                landed.push((b.owner, b.target, dealt, at));
            }
            return false;
        }
        b.pos += to.normalize_or_zero() * step;
        true
    });
    for b in bounced {
        let b = Bolt { id: ground.id(), ..b };
        events.push(SimEvent::AttackLaunched(b));
        bolts.push(b);
    }
    on_hit(units, &landed, events);
    held
}

/// A basic attack landing (server): its owner's damage modifiers, a crit roll for champions
/// (18 §3.1: the server rolls when the attack lands), mitigation. Returns the damage dealt.
#[allow(clippy::too_many_arguments)]
fn land_attack(
    units: &mut [Unit],
    owner: UnitId,
    target: UnitId,
    power: f32,
    kind: DamageKind,
    at: SimTime,
    rng: &mut Pcg32,
    events: &mut Vec<SimEvent>,
) -> Option<f32> {
    let amp = damage_amp(units, owner, target, false, rng);
    let by = Hitter::find(units, owner, at);
    let (chance, bonus) = units
        .iter()
        .find(|u| u.id == owner && u.kind == UnitKind::Champion)
        .map_or((0.0, 0.0), |o| (o.stats.crit_chance, o.stats.crit_damage));
    let crit = chance > 0.0 && kind != DamageKind::True && (rng.next_u32() >> 8) as f32 / 16_777_216.0 < chance;
    let u = units.iter_mut().find(|u| u.id == target && u.targetable())?;
    let mut raw = power * amp;
    if crit {
        raw *= gear::crit_multiplier(bonus, u);
    }
    let amount = if u.kind == UnitKind::Ward { raw } else { gear::mitigate(u, &by, raw, kind, true, at) };
    Some(damage_with(u, owner, DamageOrigin::Attack, amount, kind, crit, at, events))
}

/// Item and buff effects of landed basic attacks (02 §10 order): Cinder, on-hit damage,
/// Kindle, Cleave, Spoils, then life steal on the attack's damage (with Overflow), then what
/// the target returns (Thorns).
fn on_hit(units: &mut [Unit], landed: &[(UnitId, UnitId, f32, SimTime)], events: &mut Vec<SimEvent>) {
    for &(owner, _, _, _) in landed {
        // Rage builds on basic attacks that land (01 §9).
        if let Some(o) = units.iter_mut().find(|u| u.id == owner && u.kind == UnitKind::Champion)
            && let Some(r) = o.champion.map(|c| c.def().resource)
            && r.kind == crate::champion::ResourceKind::Rage
        {
            o.state.resource = (o.state.resource + r.regen).min(r.max_at(o.state.progress.level));
        }
    }
    for &(owner, target, dealt, at) in landed {
        let Some(o) = units.iter().find(|u| u.id == owner && u.kind == UnitKind::Champion) else { continue };
        let (passives, stats, team, level) = (gear::of(o), o.stats, o.team, o.state.progress.level);
        let ranged = o.attack.is_some_and(|a| a.bolt_speed > 0.0);
        let kindle = (o.state.fx.kindle_until > at).then_some(o.state.fx.kindle as f32);
        let by = Hitter::of(o, at);
        let cinder = (o.state.progress.cinder_until > at).then(|| crate::jungle::cinder_burn(level));
        if let Some(burn) = cinder
            && let Some(t) = units.iter_mut().find(|u| u.id == target)
        {
            // Cinder: the hit burns (true damage) and slows.
            deal_damage(t, &by, DamageOrigin::Attack, burn, DamageKind::True, at, events);
            let st = &mut t.state;
            if st.alive() {
                st.slow = st.slow.max(crate::jungle::CINDER_SLOW);
                st.slowed_until = st.slowed_until.max(at.plus(crate::jungle::CINDER_SLOW_FOR));
            }
        }
        if let Some((Passive::OnHitMagic { base, ap_ratio }, item)) =
            passives.find(|p| matches!(p, Passive::OnHitMagic { .. }))
            && let Some(t) = units.iter_mut().find(|u| u.id == target)
        {
            let raw = base + ap_ratio * stats.ability_power;
            deal_damage(t, &by, DamageOrigin::Item(item), raw, DamageKind::Magic, at, events);
        }
        if let Some(magic) = kindle
            && let Some(t) = units.iter_mut().find(|u| u.id == target)
        {
            deal_damage(t, &by, DamageOrigin::Item(items::SUNWARD_LANTERN), magic, DamageKind::Magic, at, events);
        }
        // Cleave: enemies around the target take a share of the attack damage.
        if let Some((Passive::Cleave { melee, ranged: far, radius }, item)) =
            passives.find(|p| matches!(p, Passive::Cleave { .. }))
            && let Some(center) = units.iter().find(|u| u.id == target).map(|u| u.state.pos)
        {
            let share = if ranged { far } else { melee };
            let near: Vec<UnitId> = units
                .iter()
                .filter(|u| u.id != target && u.team != team && u.targetable())
                .filter(|u| !u.kind.is_structure() && u.kind != UnitKind::Ward)
                .filter(|u| (u.state.pos - center).length() <= radius + u.gameplay_radius)
                .map(|u| u.id)
                .collect();
            for id in near {
                if let Some(u) = units.iter_mut().find(|u| u.id == id) {
                    let raw = share * stats.attack_damage;
                    deal_damage(u, &by, DamageOrigin::Item(item), raw, DamageKind::Physical, at, events);
                }
            }
        }
        spoils(units, owner, target, at, events);
        if stats.life_steal > 0.0
            && dealt > 0.0
            && let Some(o) = units.iter_mut().find(|u| u.id == owner && u.state.alive())
        {
            let want = stats.life_steal * dealt;
            let healed = gear::heal(o, want, at, events);
            // Overflow: life steal past full health becomes a shield, up to a cap.
            if let Some((Passive::Overflow { base, per_level, ms }, _)) =
                passives.find(|p| matches!(p, Passive::Overflow { .. }))
                && healed < want * gear::heal_factor(o, at) - 0.01
            {
                let excess = want * gear::heal_factor(o, at) - healed;
                let cap = base + per_level * level as f32;
                let st = &mut o.state;
                let now = if st.shield_until > at { st.shield } else { 0.0 };
                st.shield = (now + excess).min(cap.max(now));
                st.shield_until = st.shield_until.max(at.plus(SimDuration::from_millis(ms)));
            }
        }
        // Thorns (the augment, and the item): the attacked champion strikes back.
        let Some(t) = units.iter().find(|u| u.id == target && u.kind == UnitKind::Champion && u.state.alive()) else {
            continue;
        };
        let thorns_augment = augments::mods(&t.state.progress.augments).thorns;
        let thorns_item = match gear::of(t).find(|p| matches!(p, Passive::Thorns { .. })) {
            Some((Passive::Thorns { base, bonus_armor, wounds }, item)) => {
                Some((base + bonus_armor * gear::bonus_armor(t), wounds, item))
            }
            _ => None,
        };
        let back = Hitter::of(t, at);
        if thorns_augment
            && dealt > 0.0
            && let Some(o) = units.iter_mut().find(|u| u.id == owner)
        {
            let thorns = DamageOrigin::Augment(augments::THORNS_ID);
            deal_damage(o, &back, thorns, augments::THORNS * dealt, DamageKind::Magic, at, events);
        }
        if let Some((raw, wounds, item)) = thorns_item
            && let Some(o) = units.iter_mut().find(|u| u.id == owner)
        {
            deal_damage(o, &back, DamageOrigin::Item(item), raw, DamageKind::Magic, at, events);
            o.state.fx.wound(wounds, at);
        }
    }
}

/// Spoils (the support quest, 18 §6): the holder's attack on an enemy minion low on health,
/// with an allied champion near, kills it; the ally gets the minion's gold too.
fn spoils(units: &mut [Unit], owner: UnitId, target: UnitId, at: SimTime, events: &mut Vec<SimEvent>) {
    use crate::items::quest;
    let Some(o) = units.iter().find(|u| u.id == owner) else { return };
    let questing =
        o.state.progress.items.iter().any(|i| matches!(*i, items::PILGRIMS_LEDGER | items::PILGRIMS_ASTROLABE));
    if !questing || o.state.progress.gear.spoils_spent >= quest::SPOILS_CHARGES {
        return;
    }
    let (team, pos) = (o.team, o.state.pos);
    let below =
        if o.attack.is_some_and(|a| a.bolt_speed > 0.0) { quest::SPOILS_BELOW } else { quest::SPOILS_BELOW_MELEE };
    let Some(m) =
        units.iter().find(|u| u.id == target && u.kind == UnitKind::Minion && u.team != team && u.state.alive())
    else {
        return;
    };
    if m.state.health > below * m.stats.max_health {
        return;
    }
    let gold = lane::minion_reward(m.attack.map_or(0.0, |a| a.range)).0;
    let ally = units
        .iter()
        .filter(|u| u.kind == UnitKind::Champion && u.team == team && u.id != owner && u.state.alive())
        .filter(|u| (u.state.pos - pos).length() <= quest::SPOILS_RANGE)
        .min_by(|a, b| {
            (a.state.pos - pos).length_sq().total_cmp(&(b.state.pos - pos).length_sq()).then(a.id.cmp(&b.id))
        })
        .map(|u| u.id);
    let Some(ally) = ally else { return };
    if let Some(m) = units.iter_mut().find(|u| u.id == target) {
        let rest = m.state.health;
        damage_with(m, owner, DamageOrigin::Item(items::PILGRIMS_LEDGER), rest, DamageKind::True, false, at, events);
    }
    if let Some(a) = units.iter_mut().find(|u| u.id == ally) {
        a.state.progress.gold += gold;
        events.push(SimEvent::Reward { unit: ally, gold, xp: 0, at });
    }
    if let Some(o) = units.iter_mut().find(|u| u.id == owner) {
        let g = &mut o.state.progress.gear;
        g.spoils_spent += 1;
        if g.spoils_at.0 == 0 {
            g.spoils_at = at.plus(quest::SPOILS_EVERY);
        }
        g.quest = g.quest.saturating_add(gold as u16);
    }
}

/// Augment effects of an ability's damage (server only): Spellhunger stacks on champion hits,
/// then Spell Vamp heals.
fn after_ability_hit(
    units: &mut [Unit],
    owner: UnitId,
    target: UnitId,
    dealt: f32,
    at: SimTime,
    events: &mut Vec<SimEvent>,
) {
    if dealt <= 0.0 {
        return;
    }
    let on_champion = units.iter().any(|u| u.id == target && u.kind == UnitKind::Champion);
    let Some(o) = units.iter_mut().find(|u| u.id == owner && u.kind == UnitKind::Champion && u.state.alive()) else {
        return;
    };
    let m = augments::mods(&o.state.progress.augments);
    let p = &mut o.state.progress;
    if m.spellhunger && on_champion {
        p.stacks = (p.stacks + 1).min(augments::SPELLHUNGER_CAP);
    }
    if m.spell_vamp {
        gear::heal(o, augments::SPELL_VAMP * dealt, at, events);
    }
}

/// `d` shortened by tenacity `t` (02 §9), in whole sub-ticks.
fn tenacious(d: SimDuration, t: f32) -> SimDuration {
    SimDuration((d.0 as f32 * (1.0 - t.clamp(0.0, 1.0))).round() as u64)
}

/// Crowd control on `u` at `at` (`from`: where a pull drags it toward). Forced movement starts
/// with the next tick (`s1`): units only move during phase 2. Tenacity shortens stuns, roots and
/// slows, slow resistance weakens slows (02 §9). Returns whether it immobilized a champion.
#[allow(clippy::too_many_arguments)]
fn apply_cc(
    u: &mut Unit,
    cc: Cc,
    by: UnitId,
    at: SimTime,
    from: Vec2,
    s1: SimTime,
    map: &Map,
    events: &mut Vec<SimEvent>,
) -> bool {
    if !u.targetable() {
        return false;
    }
    let (tenacity, slow_resist) = (u.stats.tenacity, u.stats.slow_resist);
    let champion = u.kind == UnitKind::Champion;
    let radius = u.collision_radius;
    if let (Cc::Pull { .. } | Cc::Push { .. }, Some(holder)) = (cc, u.held_by) {
        // Nothing moves it: the blow lands, and that's all.
        u.state.recall_until = SimTime(0);
        events.push(SimEvent::Held { unit: u.id, by: holder, at, own: false });
        return false;
    }
    let st = &mut u.state;
    st.recall_until = SimTime(0);
    if cc.is_hard()
        && st.dash.is_some_and(|d| match d.mode {
            DashMode::Recoil | DashMode::Ride => !matches!(cc, Cc::Root(_)),
            DashMode::Haul => true,
            _ => false,
        })
    {
        // Knocked out of it, onto the nearest ground.
        st.dash = None;
        st.settle_on(map, radius);
    }
    let hard_stop = |st: &mut UnitState, until: SimTime| {
        st.stunned_until = st.stunned_until.max(until);
        st.cast = None; // hard CC interrupts casts, attacks, follow-throughs and the buffer
        st.attack = None;
        st.recovery = None;
        st.buffered = None;
    };
    match cc {
        Cc::None => {}
        Cc::Stun(d) => hard_stop(st, at.plus(tenacious(d, tenacity))),
        Cc::Knockup(d) => {
            hard_stop(st, at.plus(d));
            st.fx.airborne_until = st.fx.airborne_until.max(at.plus(d));
        }
        Cc::Root(d) => st.rooted_until = st.rooted_until.max(at.plus(tenacious(d, tenacity))),
        Cc::Slow { pct, duration } => {
            let pct = (pct as f32 * (1.0 - slow_resist)).round() as u8;
            st.apply_slow(pct, at.plus(tenacious(duration, tenacity)), at)
        }
        Cc::Pull { to: stop, hold } => {
            // Dragged (a forced dash, ignoring units) to `stop` units from the puller, and held there.
            let hold = tenacious(hold, tenacity);
            let away = st.pos - from;
            let len = away.length();
            if u.kind.is_structure() {
                return false;
            }
            if len <= stop as f32 {
                // Near enough already: only held.
                if hold.0 > 0 {
                    hard_stop(st, at.plus(hold));
                }
                return champion && hold.0 > 0;
            }
            let dir = away * (1.0 / len);
            let to = from + dir * stop as f32;
            let dist = len - stop as f32;
            let end_at = SimTime(s1.0 + ((dist / PULL_SPEED * SUBTICKS_PER_SECOND as f32).ceil() as u64).max(1));
            let mode = DashMode::over(map, st.pos, radius);
            st.dash = Some(DashMove { mode, ..DashMove::to(-dir, to, PULL_SPEED, end_at) });
            st.detour = None;
            hard_stop(st, end_at.plus(hold));
            st.fx.airborne_until = st.fx.airborne_until.max(end_at);
            events.push(SimEvent::Dashed { unit: u.id, from: st.pos, to, at, end_at });
        }
        Cc::Push { distance, wall, hold, through } => {
            if u.kind.is_structure() {
                return false;
            }
            let (dash, slammed) = geo::plan_push(st, radius, from, distance as f32, through, s1, map);
            let end_at = dash.end_at;
            st.dash = Some(dash);
            st.detour = None;
            let still = if slammed { SimDuration(wall.0.max(hold.0)) } else { hold };
            hard_stop(st, end_at.plus(tenacious(still, tenacity)));
            st.fx.airborne_until = st.fx.airborne_until.max(end_at);
            events.push(SimEvent::Dashed { unit: u.id, from: st.pos, to: dash.to, at, end_at });
            if slammed {
                events.push(SimEvent::Slammed { unit: u.id, by, pos: dash.to + dash.dir * radius, at: end_at });
            }
        }
    }
    champion && cc.is_hard()
}

/// Bulwark (Bulwark Lantern): each holder who immobilized an enemy champion shields allied
/// champions near it.
fn bulwark(units: &mut [Unit], held: &[(UnitId, SimTime)], events: &mut Vec<SimEvent>) {
    for &(owner, at) in held {
        let Some(o) = units.iter().find(|u| u.id == owner && u.kind == UnitKind::Champion && u.state.alive()) else {
            continue;
        };
        let Some((Passive::Bulwark { shield, bonus_hp, radius, cooldown_ms }, _)) =
            gear::of(o).find(|p| matches!(p, Passive::Bulwark { .. }))
        else {
            continue;
        };
        if o.state.progress.gear.passive_ready[gear::BULWARK] > at {
            continue;
        }
        let (team, pos, amount) = (o.team, o.state.pos, shield + bonus_hp * gear::bonus_health(o));
        let allies: Vec<UnitId> = units
            .iter()
            .filter(|u| u.kind == UnitKind::Champion && u.team == team && u.state.alive())
            .filter(|u| (u.state.pos - pos).length() <= radius)
            .map(|u| u.id)
            .collect();
        for id in allies {
            if let Some(u) = units.iter_mut().find(|u| u.id == id) {
                gear::shield(u, amount, at.plus(SimDuration::from_millis(2500)), at, events);
            }
        }
        if let Some(o) = units.iter_mut().find(|u| u.id == owner) {
            o.state.progress.gear.passive_ready[gear::BULWARK] = at.plus(SimDuration::from_millis(cooldown_ms));
        }
    }
}

/// Augment damage modifiers of `owner`'s hit on `target` (06 §3), multiplied: Pebble against
/// larger hitboxes, Executioner, First Strike, Last Stand, and Spellcrit on abilities (server
/// only: the crit draws from the world rng).
fn damage_amp(units: &[Unit], owner: UnitId, target: UnitId, ability: bool, rng: &mut Pcg32) -> f32 {
    let find = |id: UnitId| units.iter().find(|u| u.id == id);
    let (Some(o), Some(t)) = (find(owner), find(target)) else { return 1.0 };
    if o.kind != UnitKind::Champion {
        return 1.0;
    }
    // Structures take more from champions late in a match (D55).
    // A mode's factor on the damage dealt spares minions: whoever has one would clear waves faster
    // too, and one defender would hold a push for good (25 §7).
    let dealt = if t.kind == UnitKind::Minion { 1.0 } else { o.mode_amp.0 };
    let mut amp = t.champion_damage_taken * dealt * t.mode_amp.1;
    if ability {
        amp *= geo::distance_amp(o, t);
    }
    if o.gameplay_radius < CHAMPION_GAMEPLAY_RADIUS && t.gameplay_radius > o.gameplay_radius {
        amp *= augments::PEBBLE_AMP;
    }
    let m = augments::mods(&o.state.progress.augments);
    let share = |u: &Unit| u.state.health / u.stats.max_health.max(1.0);
    if m.executioner && share(t) < augments::EXECUTE_BELOW {
        amp *= augments::EXECUTE_AMP;
    }
    if m.first_strike && share(t) >= 1.0 {
        amp *= augments::FIRST_STRIKE_AMP;
    }
    if m.last_stand {
        let low = ((augments::LAST_STAND_BELOW - share(o)) / augments::LAST_STAND_BELOW).clamp(0.0, 1.0);
        amp *= 1.0 + augments::LAST_STAND_MAX * low;
    }
    if m.spellcrit && ability && rng.next_u32().is_multiple_of(augments::SPELLCRIT_ONE_IN) {
        amp *= augments::SPELLCRIT_AMP;
    }
    amp
}

/// A guard (25) takes the ability that would touch `u` whole, and is spent; what it answers
/// comes at the end of the tick (`kit::settle`).
fn guarded(u: &mut Unit, at: SimTime, events: &mut Vec<SimEvent>) -> bool {
    if !u.state.kit.guarding(at) || !u.targetable() {
        return false;
    }
    u.state.kit.guard_until = SimTime(0);
    events.push(SimEvent::Blocked { unit: u.id, at });
    true
}

/// How fast a pull drags its target.
pub const PULL_SPEED: f32 = 1800.0;

/// Lunge strikes, ally heals and shields, Claims and item actives' effects on others, in time
/// order (server only). Returns who immobilized a champion, and when.
fn resolve_direct(
    units: &mut [Unit],
    direct: &mut [Fired],
    rng: &mut Pcg32,
    s1: SimTime,
    map: &Map,
    events: &mut Vec<SimEvent>,
) -> Vec<(UnitId, SimTime)> {
    let mut held = Vec::new();
    let at_of = |f: &Fired| match f {
        Fired::Strike { at, owner, .. }
        | Fired::Nip { at, owner, .. }
        | Fired::Support { at, owner, .. }
        | Fired::Claim { at, owner, .. }
        | Fired::ItemNova { at, owner, .. }
        | Fired::ItemSupport { at, owner, .. } => (*at, *owner),
        _ => (SimTime(0), UnitId(0)),
    };
    direct.sort_by_key(at_of);
    for f in direct.iter() {
        match *f {
            Fired::Nip { owner, slot, target, power, at } => {
                let by = Hitter { id: owner, ..Hitter::find(units, crate::kit::credit(units, owner), at) };
                if let Some(u) = units.iter_mut().find(|u| u.id == target) {
                    deal_damage(u, &by, DamageOrigin::Ability(slot), power, DamageKind::Physical, at, events);
                }
            }
            Fired::Strike { owner, slot, target, power, kind, cc, at, item } => {
                let power = power * damage_amp(units, owner, target, true, rng);
                let by = Hitter::find(units, owner, at);
                let from = units.iter().find(|u| u.id == owner).map(|u| (u.state.pos, u.gameplay_radius));
                let mark = match items::item(item).map(|i| i.active) {
                    Some(Active::Plunge { amp, amp_ms, .. }) => Some((amp, amp_ms)),
                    _ => None,
                };
                if let (Some((p, r)), Some(u)) = (from, units.iter_mut().find(|u| u.id == target)) {
                    // Still within reach on arrival (it may have dashed or blinked away).
                    if (u.state.pos - p).length() <= r + u.gameplay_radius + STRIKE_SLACK && !guarded(u, at, events) {
                        if apply_cc(u, cc, owner, at, p, s1, map, events) {
                            held.push((owner, at));
                        }
                        let origin = if item != 0 { DamageOrigin::Item(item) } else { DamageOrigin::Ability(slot) };
                        let dealt = deal_damage(u, &by, origin, power, kind, at, events);
                        if let Some((amp, ms)) = mark {
                            // Plunge: more of the owner's damage on this target for a while.
                            let fx = &mut u.state.fx;
                            (fx.mark_by, fx.mark_amp) = (owner, (amp * 100.0).round() as u8);
                            fx.mark_until = at.plus(SimDuration::from_millis(ms));
                        } else {
                            after_ability_hit(units, owner, target, dealt, at, events);
                        }
                    }
                }
            }
            Fired::Claim { owner, target, power, at } => {
                let by = Hitter::find(units, owner, at);
                let grown = units.iter().find(|u| u.id == owner).and_then(|o| {
                    let h = gear::of(o).find(|p| matches!(p, Passive::Hatchling(_)));
                    match h {
                        Some((Passive::Hatchling(kind), _)) if o.state.progress.gear.grown() => Some(kind),
                        _ => None,
                    }
                });
                let Some(u) = units.iter_mut().find(|u| u.id == target) else { continue };
                let (monster, champion) = (u.kind == UnitKind::Monster, u.kind == UnitKind::Champion);
                if champion {
                    // A grown Flintling's Claim on a champion: true damage and a slow (18 §7).
                    use crate::items::hatchling::*;
                    let raw = FLINT_BASE + FLINT_MAX_HP * u.stats.max_health;
                    deal_damage(u, &by, DamageOrigin::Ability(5), raw, DamageKind::True, at, events);
                    let slow = Cc::Slow { pct: FLINT_SLOW, duration: SimDuration::from_millis(FLINT_SLOW_MS) };
                    apply_cc(u, slow, owner, at, Vec2::ZERO, s1, map, events);
                    continue;
                }
                deal_damage(u, &by, DamageOrigin::Ability(5), power, DamageKind::True, at, events);
                // Claiming a monster heals the caster.
                if monster && let Some(o) = units.iter_mut().find(|u| u.id == owner && u.state.alive()) {
                    gear::heal(o, crate::jungle::CLAIM_HEAL, at, events);
                    if grown == Some(items::Hatchling::Barkling) {
                        use crate::items::hatchling::*;
                        let amount = BARK_SHIELD + BARK_BONUS_HP * gear::bonus_health(o);
                        gear::shield(o, amount, at.plus(SimDuration::from_millis(BARK_MS)), at, events);
                    }
                }
            }
            Fired::Support { owner, target, heal, heal_missing, shield, until, at } => {
                let kindle = units.iter().find(|u| u.id == owner).and_then(|o| {
                    match gear::of(o).find(|p| matches!(p, Passive::Kindle { .. })) {
                        Some((Passive::Kindle { magic, ms }, _)) => Some((magic, ms)),
                        _ => None,
                    }
                });
                let Some(u) = units.iter_mut().find(|u| u.id == target && u.state.alive()) else { continue };
                let missing = u.stats.max_health - u.state.health;
                let healed = gear::heal(u, heal + heal_missing * missing, at, events);
                gear::shield(u, shield, until, at, events);
                if let Some((magic, ms)) = kindle {
                    u.state.fx.kindle = magic as u8;
                    u.state.fx.kindle_until = at.plus(SimDuration::from_millis(ms));
                }
                // Supporting an ally pays the support quest's Tithe.
                if (healed > 0.0 || shield > 0.0)
                    && u.kind == UnitKind::Champion
                    && let Some(o) = units.iter_mut().find(|u| u.id == owner)
                {
                    gear::tithe(o, at, events);
                }
            }
            Fired::ItemNova { owner, item, at } => item_nova(units, owner, item, at, s1, map, events),
            Fired::ItemSupport { owner, target, item, at } => {
                let Some(Active::Absolve { heal, heal_missing, speed, ms, .. }) = items::item(item).map(|i| i.active)
                else {
                    continue;
                };
                if owner == target {
                    continue; // on the user: applied when used
                }
                if let Some(u) = units.iter_mut().find(|u| u.id == target && u.state.alive()) {
                    absolve(u, heal, heal_missing, speed, ms, at, events);
                    if let Some(o) = units.iter_mut().find(|u| u.id == owner) {
                        gear::tithe(o, at, events);
                    }
                }
            }
            _ => {}
        }
    }
    held
}

/// Absolve on `u`: stuns, roots and slows end (not knock-ups or pulls, 02 §9), a heal, and a
/// burst of speed that fades.
fn absolve(u: &mut Unit, heal: f32, heal_missing: f32, speed: u8, ms: u64, at: SimTime, events: &mut Vec<SimEvent>) {
    let st = &mut u.state;
    let keep = st.fx.airborne_until.max(st.fx.stasis_until);
    st.stunned_until = st.stunned_until.min(keep.max(at));
    st.rooted_until = st.rooted_until.min(at);
    st.slowed_until = st.slowed_until.min(at);
    st.slow = 0;
    st.fx.hasten(speed, at.plus(SimDuration::from_millis(ms)), ms as u16, at);
    let missing = u.stats.max_health - u.state.health;
    gear::heal(u, heal + heal_missing * missing, at, events);
}

/// The part of a self-centered item active that touches others (server): Reaping Arc's and
/// Bloodletting's damage (and Bloodletting's heal), Quake's slow, Embrace's shields on allies.
fn item_nova(
    units: &mut [Unit],
    owner: UnitId,
    item: u8,
    at: SimTime,
    s1: SimTime,
    map: &Map,
    events: &mut Vec<SimEvent>,
) {
    let Some(active) = items::item(item).map(|i| i.active) else { return };
    let Some(o) = units.iter().find(|u| u.id == owner && u.state.alive()) else { return };
    let (team, pos, ad, level, by) =
        (o.team, o.state.pos, o.stats.attack_damage, o.state.progress.level, Hitter::of(o, at));
    let around = |radius: f32, allies: bool| -> Vec<UnitId> {
        units
            .iter()
            .filter(|u| (u.team == team) == allies && u.targetable() && u.kind != UnitKind::Ward)
            .filter(|u| !u.kind.is_structure() && (!allies || u.kind == UnitKind::Champion))
            .filter(|u| (u.state.pos - pos).length() <= radius + u.gameplay_radius)
            .map(|u| u.id)
            .collect()
    };
    match active {
        Active::ReapingArc { ad: ratio, radius, .. } | Active::Bloodletting { ad: ratio, radius, .. } => {
            let mut champions = 0;
            for id in around(radius, false) {
                let Some(u) = units.iter_mut().find(|u| u.id == id) else { continue };
                champions += (u.kind == UnitKind::Champion) as u32;
                deal_damage(u, &by, DamageOrigin::Item(item), ratio * ad, DamageKind::Physical, at, events);
            }
            if let Active::Bloodletting { heal_missing, .. } = active
                && champions > 0
                && let Some(o) = units.iter_mut().find(|u| u.id == owner)
            {
                let missing = o.stats.max_health - o.state.health;
                gear::heal(o, heal_missing * missing * champions as f32, at, events);
            }
        }
        Active::Quake { radius, slow, ms, .. } => {
            for id in around(radius, false) {
                if let Some(u) = units.iter_mut().find(|u| u.id == id) {
                    apply_cc(
                        u,
                        Cc::Slow { pct: slow, duration: SimDuration::from_millis(ms) },
                        owner,
                        at,
                        pos,
                        s1,
                        map,
                        events,
                    );
                }
            }
        }
        Active::Embrace { base, per_level, radius, ms, .. } => {
            let amount = base + per_level * level as f32;
            let allies: Vec<UnitId> = around(radius, true).into_iter().filter(|id| *id != owner).collect();
            for id in &allies {
                if let Some(u) = units.iter_mut().find(|u| u.id == *id) {
                    gear::shield(u, amount, at.plus(SimDuration::from_millis(ms)), at, events);
                }
            }
            if !allies.is_empty()
                && let Some(o) = units.iter_mut().find(|u| u.id == owner)
            {
                gear::tithe(o, at, events);
            }
        }
        _ => {}
    }
}

/// A lunge still connects if its target moved up to this far away during the dash.
pub const STRIKE_SLACK: f32 = 100.0;

/// The damage pipeline (02 §5): mitigation for `by` (`gear::mitigate`), then shields, health,
/// death. Returns the damage dealt (shields included).
fn deal_damage(
    u: &mut Unit,
    by: &Hitter,
    origin: DamageOrigin,
    raw: f32,
    kind: DamageKind,
    at: SimTime,
    events: &mut Vec<SimEvent>,
) -> f32 {
    if raw <= 0.0 || !u.targetable() {
        return 0.0;
    }
    let amount = if u.kind == UnitKind::Ward {
        raw
    } else {
        gear::mitigate(u, by, raw, kind, origin == DamageOrigin::Attack, at)
    };
    damage_with(u, by.id, origin, amount, kind, false, at, events)
}

/// Damage already mitigated (`gear::mitigate`) from `source`: shields, health, death.
pub(crate) fn damage(
    u: &mut Unit,
    source: UnitId,
    origin: DamageOrigin,
    amount: f32,
    kind: DamageKind,
    at: SimTime,
    events: &mut Vec<SimEvent>,
) -> f32 {
    damage_with(u, source, origin, amount, kind, false, at, events)
}

/// The rest of the pipeline (02 §5 steps 7–9), `crit` marking a critical strike. Returns the
/// damage dealt (shields included).
#[allow(clippy::too_many_arguments)]
fn damage_with(
    u: &mut Unit,
    source: UnitId,
    origin: DamageOrigin,
    mut amount: f32,
    kind: DamageKind,
    crit: bool,
    at: SimTime,
    events: &mut Vec<SimEvent>,
) -> f32 {
    if amount <= 0.0 || !u.targetable() {
        return 0.0;
    }
    // Wards count basic attacks: one point each, nothing else hurts them.
    if u.kind == UnitKind::Ward {
        if origin != DamageOrigin::Attack {
            return 0.0;
        }
        let st = &mut u.state;
        st.health -= 1.0;
        events.push(SimEvent::Damage { source, target: u.id, origin, kind, amount: 1.0, absorbed: 0.0, crit, at });
        if st.health <= 0.0 {
            *st = UnitState { respawn_at: Some(SimTime(u64::MAX)), ..UnitState::new(st.pos, 0.0) };
            events.push(SimEvent::Died { unit: u.id, killer: source, at, respawn_at: SimTime(u64::MAX) });
        }
        return 1.0;
    }
    if let Some(s) = u.summon {
        amount *= s.frail_pct as f32 / 100.0;
    }
    if u.bear > 0 && origin != DamageOrigin::Tie {
        amount *= 1.0 - u.bear as f32 / 100.0; // the friend's part (`tie::settle`)
    }
    let rally = if u.kind == UnitKind::Champion {
        match gear::of(u).find(|p| matches!(p, Passive::Rally { .. })) {
            Some((Passive::Rally { shield, bonus_hp, threshold, duration_ms, cooldown_ms }, _)) => {
                Some((shield + bonus_hp * gear::bonus_health(u), threshold, duration_ms, cooldown_ms))
            }
            _ => None,
        }
    } else {
        None
    };
    let braced = u.state.kit.bracing(at).then(|| u.ability(u.state.kit.brace_slot).map(|a| a.effect)).flatten();
    let st = &mut u.state;
    let mut absorbed = 0.0;
    if st.shield > 0.0 && st.shield_until > at {
        absorbed = st.shield.min(amount);
        st.shield -= absorbed;
        amount -= absorbed;
    }
    st.health -= amount;
    events.push(SimEvent::Damage { source, target: u.id, origin, kind, amount, absorbed, crit, at });
    let dealt = amount + absorbed;
    if let Some(crate::ability::Effect::Brace(b)) = braced {
        st.kit.stored = (st.kit.stored + dealt * b.stored).min(b.cap);
    }
    if dealt > 0.0 {
        st.recall_until = SimTime(0);
    }
    if u.plates > 0 {
        let left = lane::plates_left(st.health, u.stats.max_health);
        if left < u.plates {
            events.push(SimEvent::PlatesBroken { unit: u.id, count: u.plates - left, at });
            u.plates = left;
        }
    }
    if st.health > 0.0
        && let Some((shield, threshold, duration_ms, cooldown_ms)) = rally
        && st.health < threshold * u.stats.max_health
        && st.progress.gear.passive_ready[gear::RALLY] <= at
    {
        // Rally (item passive): a shield when dropping low, on a long cooldown.
        st.progress.gear.passive_ready[gear::RALLY] = at.plus(SimDuration::from_millis(cooldown_ms));
        gear::shield(u, shield, at.plus(SimDuration::from_millis(duration_ms)), at, events);
    }
    let st = &mut u.state;
    if st.health <= 0.0 {
        let respawn_at = match u.kind {
            UnitKind::Champion => at.plus(respawn_time(st.progress.level)),
            UnitKind::Gatehouse => at.plus(lane::GATEHOUSE_RESPAWN),
            // Destroyed, or gone, for good.
            UnitKind::Turret | UnitKind::Base | UnitKind::Summon => SimTime(u64::MAX),
            _ => at.plus(MINION_RESPAWN),
        };
        // Enemies go on knowing the body by the id they knew; a doom outlives it (`bonds::settle`).
        let kit = Kit { worn: st.kit.worn, doom_by: st.kit.doom_by, doom_until: st.kit.doom_until, ..Kit::NONE };
        *st = UnitState {
            respawn_at: Some(respawn_at),
            progress: st.progress,
            kit,
            ..UnitState::new(st.pos, st.move_speed)
        };
        events.push(SimEvent::Died { unit: u.id, killer: source, at, respawn_at });
    }
    dealt
}

/// After this tick's effects: remember champion-on-champion attacks (turrets and minions answer
/// them, 01 §3–§4) and end the match when a Base falls.
fn note_outcomes(units: &[Unit], game: &mut MatchState, events: &[SimEvent], s1: SimTime) {
    let kind = |id: UnitId| units.iter().find(|u| u.id == id).map(|u| (u.kind, u.team));
    for e in events {
        match *e {
            // (What a thread passed on is no attack: no turret answers it.)
            SimEvent::Damage { source, target, at, origin, .. } if origin != DamageOrigin::Tie => {
                let source = crate::kit::credit(units, source);
                if let (Some((UnitKind::Champion, a)), Some((UnitKind::Champion, v))) = (kind(source), kind(target))
                    && a != v
                {
                    game.aggression.push((source, target, at));
                }
            }
            SimEvent::Died { unit, at, .. } => {
                if let Some((UnitKind::Base, team)) = kind(unit)
                    && game.winner.is_none()
                {
                    let winner = if team == Team::Blue { Team::Red } else { Team::Blue };
                    game.winner = Some((winner, at));
                    game.next_wave_at = None;
                }
            }
            _ => {}
        }
    }
    let horizon = SimTime(s1.0.saturating_sub(lane::ASSIST_MEMORY.0));
    game.aggression.retain(|(_, _, t)| *t >= horizon);
    game.helped.retain(|(_, _, t)| *t >= horizon);
}

/// Gold and experience for this tick's deaths (01 §5–§6; ranked matches only): last hits,
/// shared experience, kill bounties and assists, turret gold.
fn rewards(units: &mut [Unit], game: &MatchState, tick_events: &[SimEvent], events: &mut Vec<SimEvent>) {
    let mut pay: Vec<(UnitId, f32, u32, SimTime)> = Vec::new();
    for e in tick_events {
        let SimEvent::Died { unit, killer, at, .. } = *e else { continue };
        let killer = crate::kit::credit(units, killer);
        let Some(victim) = units.iter().find(|u| u.id == unit) else { continue };
        let (vteam, vpos) = (victim.team, victim.state.pos);
        let enemy_champ = |id: UnitId| {
            units.iter().find(|u| u.id == id).filter(|u| u.kind == UnitKind::Champion && u.team != vteam).map(|u| u.id)
        };
        let nearby: Vec<UnitId> = units
            .iter()
            .filter(|u| u.kind == UnitKind::Champion && u.team != vteam && u.state.alive())
            .filter(|u| (u.state.pos - vpos).length() <= lane::XP_RANGE)
            .map(|u| u.id)
            .collect();
        if game.horde.is_some() && vteam == Team::Red && matches!(victim.kind, UnitKind::Minion | UnitKind::Monster) {
            let (gold, xp) = match victim.monster {
                Some(kind) => (kind.def().gold, kind.def().xp),
                None => lane::minion_reward(victim.attack.map_or(0.0, |a| a.range)),
            };
            let buff = victim.monster;
            let team: Vec<UnitId> =
                units.iter().filter(|u| u.kind == UnitKind::Champion && u.team == Team::Blue).map(|u| u.id).collect();
            let share = lane::shared_xp(xp, team.len());
            let each = gold / team.len().max(1) as f32;
            pay.extend(team.iter().map(|id| (*id, each, share, at)));
            for u in units.iter_mut().filter(|u| team.contains(&u.id)) {
                if u.id == killer && u.kind == UnitKind::Champion {
                    u.state.progress.cs = u.state.progress.cs.saturating_add(1);
                }
                let until = at.plus(crate::jungle::BUFF_DURATION);
                match buff {
                    Some(crate::jungle::MonsterKind::Warden) => u.state.progress.insight_until = until,
                    Some(crate::jungle::MonsterKind::Brute) => u.state.progress.cinder_until = until,
                    _ => {}
                }
            }
            continue;
        }
        match victim.kind {
            UnitKind::Minion => {
                let (gold, xp) = lane::minion_reward(victim.attack.map_or(0.0, |a| a.range));
                if let Some(k) = enemy_champ(killer) {
                    // The support quest pays its holder less for farming (18 §6).
                    let questing = units.iter().find(|u| u.id == k).is_some_and(|u| {
                        u.state
                            .progress
                            .items
                            .iter()
                            .any(|i| matches!(*i, items::PILGRIMS_LEDGER | items::PILGRIMS_ASTROLABE))
                    });
                    let gold = if questing { gold * items::quest::OWN_MINION_SHARE } else { gold };
                    pay.push((k, gold, 0, at));
                    if let Some(u) = units.iter_mut().find(|u| u.id == k) {
                        u.state.progress.cs = u.state.progress.cs.saturating_add(1);
                    }
                }
                let share = lane::shared_xp(xp, nearby.len());
                pay.extend(nearby.iter().map(|id| (*id, 0.0, share, at)));
            }
            UnitKind::Champion => {
                // Credit: the killer if it's a champion, else the latest champion to hurt them.
                let hurt: Vec<UnitId> =
                    game.aggression.iter().rev().filter(|(_, v, _)| *v == unit).map(|(a, ..)| *a).collect();
                let credit = enemy_champ(killer).or_else(|| hurt.iter().find_map(|a| enemy_champ(*a)));
                let (vstreak, vlevel) = (victim.state.progress.streak, victim.state.progress.level);
                let mut assists: Vec<UnitId> = Vec::new();
                let helped = game.helped.iter().filter(|(_, v, _)| *v == unit).map(|(a, ..)| a);
                for a in hurt.iter().chain(helped).filter_map(|a| enemy_champ(*a)) {
                    if Some(a) != credit && !assists.contains(&a) {
                        assists.push(a);
                    }
                }
                let gold = lane::bounty(vstreak);
                // The jungle buffs go to the killer, with what time they had left.
                let (insight, cinder) = (victim.state.progress.insight_until, victim.state.progress.cinder_until);
                if let Some(u) = credit.and_then(|k| units.iter_mut().find(|u| u.id == k)) {
                    let p = &mut u.state.progress;
                    if insight > at {
                        p.insight_until = p.insight_until.max(insight);
                    }
                    if cinder > at {
                        p.cinder_until = p.cinder_until.max(cinder);
                    }
                }
                if let Some(k) = credit {
                    pay.push((k, gold, 0, at));
                    if let Some(u) = units.iter_mut().find(|u| u.id == k) {
                        u.state.progress.streak = u.state.progress.streak.max(0).saturating_add(1);
                        u.state.progress.kills = u.state.progress.kills.saturating_add(1);
                    }
                }
                for a in &assists {
                    if let Some(u) = units.iter_mut().find(|u| u.id == *a) {
                        u.state.progress.assists = u.state.progress.assists.saturating_add(1);
                    }
                }
                // Tally: stacks for takedowns, some lost on death.
                for (id, kill) in credit.iter().map(|k| (*k, true)).chain(assists.iter().map(|a| (*a, false))) {
                    let Some(u) = units.iter_mut().find(|u| u.id == id) else { continue };
                    if let Some((Passive::Tally { most, kill: k, assist, .. }, _)) =
                        gear::of(u).find(|p| matches!(p, Passive::Tally { .. }))
                    {
                        let g = &mut u.state.progress.gear;
                        g.tally = (g.tally + if kill { k } else { assist }).min(most);
                    }
                }
                if let Some(v) = units.iter_mut().find(|u| u.id == unit)
                    && let Some((Passive::Tally { death, .. }, _)) =
                        gear::of(v).find(|p| matches!(p, Passive::Tally { .. }))
                {
                    v.state.progress.gear.tally = v.state.progress.gear.tally.saturating_sub(death);
                }
                // Takedowns: Champion of Chaos counts them, Reset refreshes Q, W and E.
                for id in credit.iter().chain(&assists) {
                    let Some(u) = units.iter_mut().find(|u| u.id == *id) else { continue };
                    u.state.progress.takedowns = u.state.progress.takedowns.saturating_add(1);
                    if augments::mods(&u.state.progress.augments).reset {
                        for c in &mut u.state.cooldowns[..3] {
                            *c = (*c).min(at);
                        }
                    }
                }
                if !assists.is_empty() {
                    let each = gold * 0.5 / assists.len() as f32;
                    pay.extend(assists.iter().map(|a| (*a, each, 0, at)));
                }
                if let Some(v) = units.iter_mut().find(|u| u.id == unit) {
                    v.state.progress.streak = v.state.progress.streak.min(0).saturating_sub(1);
                    v.state.progress.deaths = v.state.progress.deaths.saturating_add(1);
                }
                let share = lane::shared_xp(140 + 30 * vlevel as u32, nearby.len());
                pay.extend(nearby.iter().map(|id| (*id, 0.0, share, at)));
            }
            UnitKind::Ward => {
                if let (Some(kind), Some(k)) = (victim.ward, enemy_champ(killer)) {
                    pay.push((k, kind.gold(), 0, at));
                }
            }
            UnitKind::Monster => {
                // The champion with the killing blow takes it all (and a buff camp's buff).
                let Some(kind) = victim.monster else { continue };
                let Some(k) = enemy_champ(killer) else { continue };
                let def = kind.def();
                pay.push((k, def.gold, def.xp, at));
                if let Some(u) = units.iter_mut().find(|u| u.id == k) {
                    let hatchling = gear::of(u).find(|p| matches!(p, Passive::Hatchling(_))).is_some();
                    let p = &mut u.state.progress;
                    if def.big {
                        p.camps = p.camps.saturating_add(1);
                    }
                    if hatchling {
                        p.gear.food = p.gear.food.saturating_add(if def.big { 2 } else { 1 });
                    }
                    let until = at.plus(crate::jungle::BUFF_DURATION);
                    match kind {
                        crate::jungle::MonsterKind::Warden => p.insight_until = until,
                        crate::jungle::MonsterKind::Brute => p.cinder_until = until,
                        _ => {}
                    }
                }
            }
            UnitKind::Turret => {
                let team: Vec<UnitId> =
                    units.iter().filter(|u| u.kind == UnitKind::Champion && u.team != vteam).map(|u| u.id).collect();
                pay.extend(team.into_iter().map(|id| (id, lane::TURRET_GOLD, 0, at)));
            }
            _ => {}
        }
    }
    // Plates: split among the enemy champions near the turret.
    for e in tick_events {
        let SimEvent::PlatesBroken { unit, count, at } = *e else { continue };
        let Some(turret) = units.iter().find(|u| u.id == unit) else { continue };
        let (team, pos) = (turret.team, turret.state.pos);
        let near: Vec<UnitId> = units
            .iter()
            .filter(|u| u.kind == UnitKind::Champion && u.team != team && u.state.alive())
            .filter(|u| (u.state.pos - pos).length() <= lane::XP_RANGE)
            .map(|u| u.id)
            .collect();
        let each = lane::PLATE_GOLD * count as f32 / near.len().max(1) as f32;
        pay.extend(near.into_iter().map(|id| (id, each, 0, at)));
    }
    // One reward event per earner per tick.
    let mut earners: Vec<UnitId> = pay.iter().map(|p| p.0).collect();
    earners.sort();
    earners.dedup();
    for id in earners {
        let (gold, xp, at) =
            pay.iter().filter(|p| p.0 == id).fold((0.0, 0, SimTime(0)), |(g, x, t), p| (g + p.1, x + p.2, t.max(p.3)));
        if let Some(u) = units.iter_mut().find(|u| u.id == id) {
            let p = &mut u.state.progress;
            p.gold += gold;
            gain_xp(p, xp);
            events.push(SimEvent::Reward { unit: id, gold, xp, at });
        }
    }
}

/// Add experience, leveling up (with an ability point each level) as thresholds pass.
pub fn gain_xp(p: &mut Progress, xp: u32) {
    p.xp += xp;
    while p.level < MAX_LEVEL && p.xp >= xp_to_next(p.level) {
        p.xp -= xp_to_next(p.level);
        p.level += 1;
        p.points += 1;
    }
    if p.level == MAX_LEVEL {
        p.xp = 0;
    }
}

/// Phase 4 on lane maps: fountains heal their team's champions where the map says so (predicted
/// too: it's map data) and burn enemies (server only); a champion touching a relic takes it.
fn fountains_and_relics(units: &mut [Unit], map: &Map, prediction: bool, s1: SimTime, events: &mut Vec<SimEvent>) {
    let layout = &map.layout;
    if layout.fountains.iter().all(Option::is_none) {
        return;
    }
    for u in units.iter_mut().filter(|u| u.kind == UnitKind::Champion && u.state.alive()) {
        for (i, f) in layout.fountains.iter().enumerate() {
            let Some((c, r)) = *f else { continue };
            if (u.state.pos - c).length_sq() > r * r {
                continue;
            }
            if u.team as usize == i {
                if !layout.fountain_heals {
                    continue;
                }
                let max = u.stats.max_health;
                u.state.health = (u.state.health + max * lane::FOUNTAIN_HEAL * TICK_DT).min(max);
                if let Some(r) = u.champion.map(|c| c.def().resource)
                    && matches!(r.kind, crate::champion::ResourceKind::Mana | crate::champion::ResourceKind::Energy)
                {
                    let refill = r.max_at(u.state.progress.level) * lane::FOUNTAIN_HEAL * TICK_DT;
                    u.state.resource = (u.state.resource - refill).max(0.0);
                }
            } else if !prediction {
                let by = Hitter::plain(UnitId(0), UnitKind::Turret);
                deal_damage(u, &by, DamageOrigin::Fountain, lane::FOUNTAIN_DPS * TICK_DT, DamageKind::True, s1, events);
            }
        }
    }
    if prediction {
        return;
    }
    let relics: Vec<(UnitId, Vec2, f32)> = units
        .iter()
        .filter(|u| u.kind == UnitKind::Relic && u.state.alive())
        .map(|u| (u.id, u.state.pos, u.gameplay_radius))
        .collect();
    for (relic, pos, r) in relics {
        let taker = units.iter_mut().find(|u| {
            u.kind == UnitKind::Champion && u.state.alive() && (u.state.pos - pos).length() <= r + u.gameplay_radius
        });
        let Some(c) = taker else { continue };
        let max = c.stats.max_health;
        gear::heal(c, max * lane::RELIC_HEAL, s1, events);
        if let Some(rel) = units.iter_mut().find(|u| u.id == relic) {
            rel.state.respawn_at = Some(s1.plus(lane::RELIC_RESPAWN));
        }
    }
}

/// Whether a unit of `other_kind`/`other_team` blocks a mover of `kind`/`team` (D11, D23).
/// Every unit with a collision radius blocks every other: allied and enemy champions, all
/// minions, turrets. Measured in the reference game (R03: a champion stops at contact with a
/// standing ally and paths around it). Kept as a function so ghosting effects can opt out.
pub fn blocks(_kind: UnitKind, _team: Team, _other_kind: UnitKind, _other_team: Team) -> bool {
    true
}

/// Stuck detection and detours (03a §5): poor progress for a few ticks → take a short detour
/// around the blockers. If the goal itself is occupied (clicked into a clump) or already
/// within reach, stop where we are, like the reference game does. A chase never gives up
/// this way: its goal is the (occupied) target itself.
fn update_stuck(state: &mut UnitState, desired: f32, achieved: f32, radius: f32, obstacles: &[Obstacle], map: &Map) {
    if desired <= 0.5 || achieved >= desired * STUCK_PROGRESS {
        state.stuck = 0;
        return;
    }
    state.stuck = state.stuck.saturating_add(1);
    if state.stuck < STUCK_TICKS {
        return;
    }
    state.stuck = 0;
    let goal = match state.order {
        Order::MoveTo(q) | Order::AttackMove(q) => q.to_vec2(),
        Order::Attack(_) => match state.path.goal() {
            Some(g) => g,
            None => return,
        },
        Order::Idle => return,
    };
    let chasing = matches!(state.order, Order::Attack(_));
    let occupied = obstacles.iter().any(|o| (goal - o.pos).length_sq() < (radius + o.radius) * (radius + o.radius));
    if !chasing && (occupied || (goal - state.pos).length() < GIVE_UP_DISTANCE) {
        state.set_order(Order::Idle, map);
        return;
    }
    let reach = 2.0 * (radius + 35.0);
    let near = map.edges_within(state.pos, reach + radius + 2.0);
    state.detour = choose_detour(state.pos, goal, radius, reach, obstacles, &near);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ability::Cc;
    use crate::classic;
    use crate::lane;
    use crate::map::bridge_point;
    use crate::time::SUBTICKS;

    fn cmd(player: u8, seq: u32, tick: u32, sub: u8, target: (f32, f32)) -> Command {
        Command {
            player: PlayerId(player),
            seq,
            tick: Tick(tick),
            sub: SubTick::new(sub),
            kind: CommandKind::MoveTo(QPoint::from_vec2(Vec2::new(target.0, target.1))),
        }
    }

    /// A tight hex clump of minions around `center` (adjacent minions touch).
    fn clump(w: &mut World, center: Vec2, rings: i32) {
        let s = 50.0;
        for q in -rings..=rings {
            for r in -rings..=rings {
                if (q + r).abs() > rings {
                    continue;
                }
                let x = center.x + s * (q as f32 + r as f32 * 0.5);
                let y = center.y + s * 0.866_025_4 * r as f32;
                w.spawn_minion(MinionKind::Melee, Team::Red, Vec2::new(x, y), None);
            }
        }
    }

    #[test]
    fn moves_at_constant_speed_and_stops_at_target() {
        let mut w = World::new(1);
        let id = w.spawn_champion(PlayerId(0), Team::Blue, classic::ember(), Vec2::new(1000.0, 1000.0));
        w.step(&[cmd(0, 1, 1, 0, (2000.0, 1000.0))]);
        let x = w.unit(id).unwrap().state.pos.x;
        assert!((x - (1000.0 + 325.0 / 30.0)).abs() < 1e-3, "{x}");
        for _ in 0..200 {
            w.step(&[]);
        }
        let s = w.unit(id).unwrap().state;
        assert_eq!(s.pos, Vec2::new(2000.0, 1000.0));
        assert_eq!(s.order, Order::Idle);
    }

    /// LoL minion behavior: a minion leaves a champion for an enemy minion (higher priority),
    /// never the other way, and lets a fleeing champion go instead of chasing it off the lane.
    #[test]
    fn minions_switch_only_up_the_priority_ladder_and_do_not_chase_off_lane() {
        use crate::lane::{Seen, laner_think};
        let mut w = World::new(1);
        let lane = [Vec2::new(0.0, 1000.0), Vec2::new(4000.0, 1000.0)];
        let me = w.spawn_minion(
            MinionKind::Melee,
            Team::Blue,
            Vec2::new(1000.0, 1000.0),
            Some(Brain::Laner { lane: 0, next: 0 }),
        );
        let champ = w.spawn_champion(PlayerId(1), Team::Red, classic::ember(), Vec2::new(1300.0, 1000.0));
        let foe = w.spawn_minion(MinionKind::Melee, Team::Red, Vec2::new(1400.0, 1000.0), None);
        let map = w.map().clone();
        let seen = |w: &World| w.units().iter().map(Seen::of).collect::<Vec<_>>();
        let mut unit = w.unit(me).unwrap().clone();
        // The champion is the only target: take it.
        let only_champ: Vec<Seen> = seen(&w).into_iter().filter(|s| s.id != foe).collect();
        laner_think(&mut unit, &only_champ, lane[0], &lane, &[], &[], &map);
        assert_eq!(unit.state.order, Order::Attack(champ));
        // An enemy minion shows up: it outranks the champion.
        laner_think(&mut unit, &seen(&w), lane[0], &lane, &[], &[], &map);
        assert_eq!(unit.state.order, Order::Attack(foe));
        // The champion never outranks the minion back.
        laner_think(&mut unit, &seen(&w), lane[0], &lane, &[], &[], &map);
        assert_eq!(unit.state.order, Order::Attack(foe));
        // A champion target pulled far off the lane is let go: back to walking the lane.
        unit.state.set_order(Order::Attack(champ), &map);
        unit.state.pos = Vec2::new(1300.0, 2000.0);
        w.unit_mut(champ).unwrap().state.pos = Vec2::new(1300.0, 2100.0);
        let far: Vec<Seen> = seen(&w).into_iter().filter(|s| s.id != foe).collect();
        laner_think(&mut unit, &far, lane[0], &lane, &[], &[], &map);
        assert!(matches!(unit.state.order, Order::MoveTo(_)), "{:?}", unit.state.order);
    }

    /// A lane's waypoints leave out its spawn: on Crossroads, a lane's first waypoint is the far
    /// corner (or mid's center), so the whole of a team's half lies between its spawn and that
    /// point. Minions there are on their lane and fight what they meet, rather than walking past
    /// an enemy wave as if they'd been dragged off the lane.
    #[test]
    fn minions_fight_between_their_spawn_and_the_first_waypoint() {
        use crate::lane::{Seen, laner_think};
        for lane in 0..3 {
            let mut w = World::new(1);
            w.set_map(MapId::Crossroads.shared());
            let start = w.map().layout.wave_spawn[lane][Team::Blue as usize];
            let path = w.map().layout.lanes[lane][Team::Blue as usize].clone();
            let at = start.lerp(path[0], 0.25);
            let brain = Some(Brain::Laner { lane: lane as u8, next: 0 });
            let me = w.spawn_minion(MinionKind::Melee, Team::Blue, at, brain);
            let foe =
                w.spawn_minion(MinionKind::Melee, Team::Red, at + (path[0] - at).normalize_or_zero() * 300.0, None);
            let map = w.map().clone();
            let seen: Vec<Seen> = w.units().iter().map(Seen::of).collect();
            let mut unit = w.unit(me).unwrap().clone();
            laner_think(&mut unit, &seen, start, &path, &[], &[], &map);
            assert_eq!(unit.state.order, Order::Attack(foe), "lane {lane}");
        }
    }

    #[test]
    fn subtick_command_moves_only_for_the_rest_of_the_tick() {
        let mut w = World::new(1);
        let id = w.spawn_champion(PlayerId(0), Team::Blue, classic::ember(), Vec2::new(1000.0, 1000.0));
        w.step(&[cmd(0, 1, 1, SUBTICKS / 2, (2000.0, 1000.0))]);
        let x = w.unit(id).unwrap().state.pos.x;
        assert!((x - (1000.0 + 325.0 / 60.0)).abs() < 1e-3, "{x}");
    }

    #[test]
    fn commands_for_other_ticks_are_ignored() {
        let mut w = World::new(1);
        let id = w.spawn_champion(PlayerId(0), Team::Blue, classic::ember(), Vec2::new(1000.0, 1000.0));
        w.step(&[cmd(0, 1, 5, 0, (2000.0, 1000.0))]);
        assert_eq!(w.unit(id).unwrap().state.order, Order::Idle);
    }

    #[test]
    fn champion_walks_around_a_minion_clump() {
        let mut w = World::new(1);
        clump(&mut w, Vec2::new(1500.0, 1000.0), 2);
        let id = w.spawn_champion(PlayerId(0), Team::Blue, classic::ember(), Vec2::new(1000.0, 1000.0));
        w.step(&[cmd(0, 1, 1, 0, (2000.0, 1000.0))]);
        let mut min_gap = f32::INFINITY;
        for _ in 0..300 {
            w.step(&[]);
            let me = w.unit(id).unwrap().state.pos;
            for u in w.units().iter().filter(|u| u.id != id) {
                min_gap = min_gap.min(me.distance(u.state.pos) - 60.0);
            }
        }
        let s = w.unit(id).unwrap().state;
        assert!(min_gap > -0.05, "penetrated a minion by {}", -min_gap);
        assert_eq!(s.order, Order::Idle, "never arrived: {s:?}");
        assert!(s.pos.distance(Vec2::new(2000.0, 1000.0)) < 1.0, "{s:?}");
    }

    #[test]
    fn clicking_into_a_clump_stops_at_its_edge() {
        let mut w = World::new(1);
        clump(&mut w, Vec2::new(1500.0, 1000.0), 2);
        let id = w.spawn_champion(PlayerId(0), Team::Blue, classic::ember(), Vec2::new(1000.0, 1000.0));
        w.step(&[cmd(0, 1, 1, 0, (1500.0, 1000.0))]); // the clump's center
        for _ in 0..200 {
            w.step(&[]);
        }
        let s = w.unit(id).unwrap().state;
        assert_eq!(s.order, Order::Idle, "{s:?}");
        assert!(s.pos.x < 1400.0, "{s:?}");
    }

    #[test]
    fn patrol_minions_walk_back_and_forth() {
        let mut w = World::new(1);
        let a = QPoint::from_vec2(Vec2::new(1000.0, 1000.0));
        let b = QPoint::from_vec2(Vec2::new(1300.0, 1000.0));
        let id =
            w.spawn_minion(MinionKind::Caster, Team::Blue, a.to_vec2(), Some(Brain::Patrol { a, b, toward_b: true }));
        let mut max_x: f32 = 0.0;
        for _ in 0..90 {
            w.step(&[]);
            max_x = max_x.max(w.unit(id).unwrap().state.pos.x);
        }
        assert_eq!(max_x, 1300.0);
        assert!(w.unit(id).unwrap().state.pos.x < 1300.0, "should be heading back");
    }

    /// R03: walking at a standing champion, ally or enemy, stops at contact and then paths
    /// around it to the far side.
    /// One lane has its own factors for a champion's damage (`champion::one_lane`); Classic none.
    #[test]
    fn one_lane_modes_tune_a_champions_damage() {
        let amps = |map: MapId, rules: Rules| {
            let mut w = World::new(1);
            w.set_map(map.shared());
            w.set_rules(rules);
            let at = w.map().layout.champion_spawn[0];
            let b = w.spawn_champion(PlayerId(0), Team::Blue, ChampionId::Bastion, at);
            let v = w.spawn_champion(PlayerId(1), Team::Red, ChampionId::Vesper, at);
            let mut rng = Pcg32::new(1, 1);
            (damage_amp(&w.units, b, v, true, &mut rng), damage_amp(&w.units, v, b, false, &mut rng))
        };
        assert_eq!(amps(MapId::Bridge, Rules::ARAM), crate::champion::one_lane(ChampionId::Bastion));
        // Not to minions: he clears a wave as fast as in Classic.
        let mut w = World::new(1);
        w.set_map(MapId::Bridge.shared());
        w.set_rules(Rules::ARAM);
        let at = w.map().layout.champion_spawn[0];
        let b = w.spawn_champion(PlayerId(0), Team::Blue, ChampionId::Bastion, at);
        let m = w.spawn_minion(MinionKind::Melee, Team::Red, at, None);
        assert_eq!(damage_amp(&w.units, b, m, false, &mut Pcg32::new(1, 1)), 1.0);
        assert_eq!(amps(MapId::Crossroads, Rules::CLASSIC), (1.0, 1.0));
    }

    #[test]
    fn champions_path_around_allied_and_enemy_champions() {
        for other_team in [Team::Blue, Team::Red] {
            let mut w = World::new(1);
            let me = w.spawn_champion(PlayerId(0), Team::Blue, classic::ember(), Vec2::new(1000.0, 1000.0));
            let other = w.spawn_champion(PlayerId(1), other_team, classic::ember(), Vec2::new(1200.0, 1000.0)); // in the way
            w.step(&[cmd(0, 1, 1, 0, (1400.0, 1000.0))]);
            let (mut max_dev, mut min_gap) = (0.0f32, f32::INFINITY);
            for _ in 0..90 {
                w.step(&[]);
                let p = w.unit(me).unwrap().state.pos;
                max_dev = max_dev.max((p.y - 1000.0).abs());
                min_gap = min_gap.min(p.distance(w.unit(other).unwrap().state.pos));
            }
            let end = w.unit(me).unwrap().state.pos;
            assert!(min_gap >= 70.0 - 0.05, "{other_team:?}: walked through (gap {min_gap})");
            assert!(max_dev > 30.0, "{other_team:?}: should path around: {end:?}");
            assert!(end.distance(Vec2::new(1400.0, 1000.0)) < 1.0, "{other_team:?}: should arrive: {end:?}");
        }
    }

    /// Re-simulating the same commands from a snapshot must be bit-identical:
    /// this is what client prediction relies on. Players stay in separate halves of the map so
    /// the partial world (own unit only) sees the same obstacles as the full one.
    #[test]
    fn partial_world_replay_is_bit_exact() {
        let mut full = World::new(7);
        let a = full.spawn_champion(PlayerId(0), Team::Blue, classic::ember(), Vec2::new(500.0, 500.0));
        full.spawn_champion(PlayerId(1), Team::Red, classic::ember(), Vec2::new(7000.0, 7000.0));
        let mut rng = Pcg32::new(99, 1);
        let mut cmds = Vec::new();
        for i in 0..300u32 {
            if rng.next_u32().is_multiple_of(5) {
                let p = (rng.next_u32() % 2) as u8;
                let sub = (rng.next_u32() % SUBTICKS as u32) as u8;
                let base = if p == 0 { 0.0 } else { 6000.0 };
                let t = (base + rng.range_f32(0.0, 3000.0), base + rng.range_f32(0.0, 3000.0));
                cmds.push(cmd(p, i, i + 1, sub, t));
            }
        }
        for k in 1..=100 {
            full.step(&cmds.iter().copied().filter(|c| c.tick == Tick(k)).collect::<Vec<_>>());
        }
        let mut partial = World::from_units(full.tick(), vec![full.unit(a).unwrap().clone()]);
        for k in 101..=300 {
            let tick_cmds: Vec<Command> = cmds.iter().copied().filter(|c| c.tick == Tick(k)).collect();
            full.step(&tick_cmds);
            partial.step(&tick_cmds);
            assert!(partial.unit(a).unwrap().state.bits_eq(&full.unit(a).unwrap().state), "diverged at {k}");
        }
    }

    /// Prediction with *exact* proxies (the other units' true start-of-tick positions) must
    /// reproduce the server bit-exactly, even while colliding: the property 03a §5 builds on.
    #[test]
    fn prediction_with_exact_proxies_matches_through_collisions() {
        let mut full = World::new(3);
        clump(&mut full, Vec2::new(1500.0, 1000.0), 2);
        let a = QPoint::from_vec2(Vec2::new(1200.0, 700.0));
        let b = QPoint::from_vec2(Vec2::new(1200.0, 1300.0));
        full.spawn_minion(MinionKind::Siege, Team::Blue, a.to_vec2(), Some(Brain::Patrol { a, b, toward_b: true }));
        let me = full.spawn_champion(PlayerId(0), Team::Blue, classic::ember(), Vec2::new(1000.0, 1000.0));
        let mut rng = Pcg32::new(5, 5);
        for k in 1..=600u32 {
            let tick_cmds: Vec<Command> = if rng.next_u32().is_multiple_of(9) {
                let t = (rng.range_f32(900.0, 2100.0), rng.range_f32(600.0, 1400.0));
                vec![cmd(0, k, k, (rng.next_u32() % 64) as u8, t)]
            } else {
                Vec::new()
            };
            // Client-style prediction: own unit + every other unit as a static proxy.
            let own = full.unit(me).unwrap().clone();
            let proxies = full.units().iter().filter(|u| u.id != me).map(|u| Unit {
                state: UnitState::new(u.state.pos, 0.0),
                brain: None,
                ..u.clone()
            });
            let mut predicted = World::from_units(full.tick(), vec![own]);
            predicted.replace_others(me, proxies);
            predicted.step(&tick_cmds);
            full.step(&tick_cmds);
            assert!(predicted.unit(me).unwrap().state.bits_eq(&full.unit(me).unwrap().state), "diverged at tick {k}");
        }
    }

    fn cast(player: u8, seq: u32, tick: u32, sub: u8, target: (f32, f32)) -> Command {
        cast_slot(player, seq, tick, sub, 0, target)
    }

    fn cast_slot(player: u8, seq: u32, tick: u32, sub: u8, slot: u8, target: (f32, f32)) -> Command {
        Command {
            player: PlayerId(player),
            seq,
            tick: Tick(tick),
            sub: SubTick::new(sub),
            kind: CommandKind::Cast { slot, target: QPoint::from_vec2(Vec2::new(target.0, target.1)) },
        }
    }

    fn run_until_quiet(w: &mut World, ticks: u32) -> Vec<SimEvent> {
        let mut ev = Vec::new();
        for _ in 0..ticks {
            w.step(&[]);
            ev.extend(w.take_events());
        }
        ev
    }

    #[test]
    fn cast_roots_for_the_windup_then_resumes_the_move() {
        let mut w = World::new(1);
        let me = w.spawn_champion(PlayerId(0), Team::Blue, classic::ember(), Vec2::new(1000.0, 1000.0));
        w.step(&[cmd(0, 1, 1, 0, (3000.0, 1000.0)), cast(0, 2, 1, 32, (1000.0, 3000.0))]);
        let ev = w.take_events();
        let fire_at = match ev[0] {
            SimEvent::CastStarted { at, fire_at, .. } => {
                assert_eq!(at, SimTime(32));
                fire_at
            }
            e => panic!("{e:?}"),
        };
        assert_eq!(fire_at, SimTime(32 + 480), "0.25 s windup = 480 sub-ticks");
        // Moved for half a tick, then rooted.
        let x_after_first = w.unit(me).unwrap().state.pos.x;
        assert!((x_after_first - (1000.0 + 325.0 / 60.0)).abs() < 1e-3);
        for _ in 0..6 {
            w.step(&[]);
        }
        assert_eq!(w.unit(me).unwrap().state.pos.x, x_after_first, "rooted during windup");
        let ev = run_until_quiet(&mut w, 3);
        assert!(
            ev.iter().any(|e| matches!(e, SimEvent::MissileSpawned(m) if m.spawn_at == fire_at && m.cast_seq == 2))
        );
        assert!(w.unit(me).unwrap().state.pos.x > x_after_first, "resumes the queued move after firing");
    }

    #[test]
    fn missile_hits_and_stuns_a_stationary_enemy() {
        let mut w = World::new(1);
        w.spawn_champion(PlayerId(0), Team::Blue, classic::ember(), Vec2::new(1000.0, 1000.0));
        let enemy = w.spawn_champion(PlayerId(1), Team::Red, classic::ember(), Vec2::new(1800.0, 1000.0));
        w.step(&[cast_slot(0, 1, 1, 0, 3, (1800.0, 1000.0))]); // Binding Sigil
        let ev = run_until_quiet(&mut w, 40);
        let hit = ev.iter().find_map(|e| match e {
            SimEvent::MissileHit { target, at, .. } => Some((*target, *at)),
            _ => None,
        });
        let (target, at) = hit.expect("should hit");
        assert_eq!(target, enemy);
        // Contact when the gap is 60 + 65 = 125 u: 675 u at 1300 u/s after the 0.3 s windup.
        let expected = 576.0 + 675.0 / 1300.0 * 1920.0;
        assert!((at.0 as f32 - expected).abs() <= 1.0, "{} vs {expected}", at.0);
        let Effect::Line(sigil) = classic::ember().def().abilities[3].effect else { panic!() };
        let Cc::Stun(stun) = sigil.cc else { panic!() };
        let e = w.unit(enemy).unwrap().state;
        assert_eq!(e.stunned_until, at.plus(stun));
        // 100 + 0.5 × 80 AP = 140 magic damage into 30 MR.
        let dealt = ev.iter().find_map(|e| match e {
            SimEvent::Damage { target, amount, .. } if *target == enemy => Some(*amount),
            _ => None,
        });
        assert!((dealt.unwrap() - 140.0 * 100.0 / 130.0).abs() < 1e-3, "{dealt:?}");
        assert!((e.health - (600.0 - 140.0 * 100.0 / 130.0)).abs() < 1.5, "{} (plus regen)", e.health);
    }

    /// M2 slice 4: a pull drags its target to the puller, stunned until it arrives.
    #[test]
    fn grapple_pulls_its_target_in() {
        let mut w = World::new(1);
        let me = w.spawn_champion(PlayerId(0), Team::Blue, classic::bastion(), Vec2::new(1000.0, 1000.0));
        let enemy = w.spawn_champion(PlayerId(1), Team::Red, classic::vesper(), Vec2::new(1700.0, 1000.0));
        w.step(&[cast_slot(0, 1, 1, 0, 0, (1700.0, 1000.0))]);
        let ev = run_until_quiet(&mut w, 60);
        assert!(ev.iter().any(|e| matches!(e, SimEvent::MissileHit { target, .. } if *target == enemy)));
        let (e, b) = (w.unit(enemy).unwrap().state, w.unit(me).unwrap().state);
        assert!((e.pos.distance(b.pos) - 150.0).abs() < 1.0, "pulled to 150 u: {:?} {:?}", e.pos, b.pos);
        let dashed = ev.iter().find_map(|e| match e {
            SimEvent::Dashed { unit, end_at, .. } if *unit == enemy => Some(*end_at),
            _ => None,
        });
        assert_eq!(e.stunned_until, dashed.expect("a forced dash"), "stunned for the trip");
    }

    /// Delayed knock-up area: everyone inside at detonation is airborne (stunned) for 1 s.
    #[test]
    fn upheaval_knocks_up_everyone_inside() {
        let mut w = World::new(1);
        w.spawn_champion(PlayerId(0), Team::Blue, classic::bastion(), Vec2::new(1000.0, 1000.0));
        let a = w.spawn_champion(PlayerId(1), Team::Red, classic::ember(), Vec2::new(1500.0, 1000.0));
        let b = w.spawn_champion(PlayerId(2), Team::Red, classic::ember(), Vec2::new(1500.0, 1200.0));
        let out = w.spawn_champion(PlayerId(3), Team::Red, classic::ember(), Vec2::new(1500.0, 1700.0));
        w.step(&[cast_slot(0, 1, 1, 0, 3, (1500.0, 1100.0))]);
        let ev = run_until_quiet(&mut w, 50);
        let at = ev
            .iter()
            .find_map(|e| match e {
                SimEvent::AreaDetonated { at, .. } => Some(*at),
                _ => None,
            })
            .unwrap();
        for id in [a, b] {
            assert_eq!(w.unit(id).unwrap().state.stunned_until, at.plus(SimDuration::from_millis(1000)));
        }
        assert_eq!(w.unit(out).unwrap().state.stunned_until, SimTime(0));
    }

    /// Slows: the target walks 40% slower until the slow ends, then at full speed again.
    #[test]
    fn lull_slows_its_target() {
        let mut w = World::new(1);
        w.spawn_champion(PlayerId(0), Team::Blue, classic::lumen(), Vec2::new(1000.0, 1000.0));
        let enemy = w.spawn_champion(PlayerId(1), Team::Red, classic::ember(), Vec2::new(1600.0, 1000.0));
        w.step(&[cast_slot(0, 1, 1, 0, 2, (1600.0, 1000.0))]);
        run_until_quiet(&mut w, 20);
        let st = w.unit(enemy).unwrap().state;
        assert_eq!(st.slow, 40);
        let now = SimTime::end_of(w.tick());
        assert!(st.slowed_until > now);
        // 325 × 0.6 = 195, under the 220 soft cap: 195 × 0.5 + 110 (02 §9).
        assert_eq!(st.speed_at(now), 207.5);
        // Walk while slowed, then after it ends.
        let x0 = st.pos.x;
        w.step(&[cmd(1, 1, w.tick().0 + 1, 0, (1600.0, 3000.0))]);
        run_until_quiet(&mut w, 29);
        let moved = w.unit(enemy).unwrap().state.pos.y - 1000.0;
        assert!((moved - 207.5).abs() < 2.0, "one second at 207.5 u/s: {moved}");
        assert_eq!(w.unit(enemy).unwrap().state.pos.x, x0);
        assert_eq!(w.unit(enemy).unwrap().state.speed_at(st.slowed_until), 325.0);
    }

    /// Ally effects pick the allied champion closest to the cursor, else the caster.
    #[test]
    fn support_heals_and_shields_the_ally_near_the_cursor() {
        let mut w = World::new(1);
        let me = w.spawn_champion(PlayerId(0), Team::Blue, classic::lumen(), Vec2::new(1000.0, 1000.0));
        let ally = w.spawn_champion(PlayerId(1), Team::Blue, classic::vesper(), Vec2::new(1500.0, 1000.0));
        w.unit_mut(ally).unwrap().state.health = 300.0;
        w.unit_mut(me).unwrap().state.health = 300.0;
        w.step(&[cast_slot(0, 1, 1, 0, 0, (1520.0, 1050.0)), cast_slot(0, 2, 1, 1, 1, (1500.0, 1000.0))]);
        let ev = w.take_events();
        // 70 + 0.35 × 60 AP = 91 heal; 80 + 0.4 × 60 = 104 shield.
        assert!(ev.iter().any(
            |e| matches!(e, SimEvent::Healed { unit, amount, .. } if *unit == ally && (*amount - 91.0).abs() < 1e-3)
        ));
        assert!(ev.iter().any(
            |e| matches!(e, SimEvent::Shielded { unit, amount, .. } if *unit == ally && (*amount - 104.0).abs() < 1e-3)
        ));
        // Cursor far from any ally: the caster.
        let mut w = World::new(1);
        let me = w.spawn_champion(PlayerId(0), Team::Blue, classic::rook(), Vec2::new(1000.0, 1000.0));
        w.unit_mut(me).unwrap().state.health = 250.0;
        w.step(&[cast_slot(0, 1, 1, 0, 1, (3000.0, 3000.0))]);
        // Second Wind: 40 + 12% of the 400 missing.
        let ev = w.take_events();
        let healed = ev.iter().find_map(|e| match e {
            SimEvent::Healed { unit, amount, .. } if *unit == me => Some(*amount),
            _ => None,
        });
        assert!((healed.unwrap() - 88.0).abs() < 1e-3, "{healed:?}");
        // A6: an instant cast still announces itself (fire_at == at) so clients can animate it.
        assert!(ev.iter().any(
            |e| matches!(e, SimEvent::CastStarted { unit, slot: 1, at, fire_at, .. } if *unit == me && at == fire_at)
        ));
    }

    /// Lunges dash to the enemy nearest the cursor and strike on arrival; with no enemy there
    /// the cast does nothing (no cooldown).
    #[test]
    fn lunges_strike_on_arrival_and_need_a_target() {
        let mut w = World::new(1);
        let me = w.spawn_champion(PlayerId(0), Team::Blue, classic::shade(), Vec2::new(1000.0, 1000.0));
        let enemy = w.spawn_champion(PlayerId(1), Team::Red, classic::ember(), Vec2::new(1500.0, 1000.0));
        w.step(&[cast_slot(0, 1, 1, 0, 0, (1200.0, 1500.0))]);
        assert_eq!(w.unit(me).unwrap().state.cooldowns[0], SimTime(0), "no enemy near the cursor");
        w.step(&[cast_slot(0, 2, 2, 0, 0, (1550.0, 1050.0))]);
        assert!(w.unit(me).unwrap().state.dash.is_some_and(|d| d.strike == Some((enemy, 0))));
        let ev = run_until_quiet(&mut w, 15);
        // 60 + 0.8 × 70 AD = 116 physical into 22 armor.
        let hit = damage_to(&ev, enemy);
        assert_eq!(hit.len(), 1, "{hit:?}");
        assert!((hit[0].1 - 116.0 * 100.0 / 122.0).abs() < 1e-3, "{hit:?}");
        let gap = w.unit(me).unwrap().state.pos.distance(Vec2::new(1500.0, 1000.0));
        assert!(gap < 65.0 + 65.0, "ends at the target's edge: {gap}");
    }

    /// Melee champions hit at the end of their windup; novas hit everything around them.
    #[test]
    fn melee_attacks_and_novas() {
        let mut w = World::new(1);
        let me = w.spawn_champion(PlayerId(0), Team::Blue, classic::rook(), Vec2::new(1000.0, 1000.0));
        let a = w.spawn_champion(PlayerId(1), Team::Red, classic::ember(), Vec2::new(1200.0, 1000.0));
        let b = w.spawn_champion(PlayerId(2), Team::Red, classic::ember(), Vec2::new(1000.0, 1250.0));
        w.step(&[attack(0, 1, 1, a)]);
        let ev = run_until_quiet(&mut w, 30);
        let hits = damage_to(&ev, a);
        assert!(!hits.is_empty() && hits.iter().all(|(_, d)| (d - 68.0 * 100.0 / 122.0).abs() < 1e-3), "{hits:?}");
        assert!(w.bolts.is_empty(), "melee: no bolts");
        let k = w.tick().0 + 1;
        w.step(&[cast_slot(0, 2, k, 0, 0, (1000.0, 1000.0))]);
        let ev = run_until_quiet(&mut w, 10);
        // Cleave: 40 + 1.0 × 68 AD = 108 to both, around Rook.
        for id in [a, b] {
            assert!(damage_to(&ev, id).iter().any(|(_, d)| (d - 108.0 * 100.0 / 122.0).abs() < 1e-3), "{id:?}");
        }
        assert!(w.unit(me).unwrap().state.alive());
    }

    #[test]
    fn walking_out_in_time_dodges_and_too_late_is_hit() {
        for (react_tick, expect_hit) in [(6u32, false), (20u32, true)] {
            let mut w = World::new(1);
            w.spawn_champion(PlayerId(0), Team::Blue, classic::ember(), Vec2::new(1000.0, 1000.0));
            w.spawn_champion(PlayerId(1), Team::Red, classic::ember(), Vec2::new(1800.0, 1000.0));
            let mut ev = Vec::new();
            for k in 1..=45u32 {
                let mut c = Vec::new();
                if k == 1 {
                    c.push(cast(0, 1, 1, 0, (1800.0, 1000.0)));
                }
                if k == react_tick {
                    c.push(cmd(1, 2, k, 0, (1800.0, 1400.0)));
                }
                w.step(&c);
                ev.extend(w.take_events());
            }
            let hit = ev.iter().any(|e| matches!(e, SimEvent::MissileHit { .. }));
            assert_eq!(hit, expect_hit, "reacting at tick {react_tick}");
        }
    }

    #[test]
    fn an_enemy_minion_in_the_way_takes_the_skillshot() {
        let mut w = World::new(1);
        w.spawn_champion(PlayerId(0), Team::Blue, classic::ember(), Vec2::new(1000.0, 1000.0));
        let minion = w.spawn_minion(MinionKind::Caster, Team::Red, Vec2::new(1400.0, 1010.0), None);
        w.spawn_minion(MinionKind::Caster, Team::Blue, Vec2::new(1200.0, 1000.0), None); // allied: ignored
        w.spawn_champion(PlayerId(1), Team::Red, classic::ember(), Vec2::new(1800.0, 1000.0));
        w.step(&[cast(0, 1, 1, 0, (1800.0, 1000.0))]);
        let ev = run_until_quiet(&mut w, 40);
        let targets: Vec<UnitId> = ev
            .iter()
            .filter_map(|e| match e {
                SimEvent::MissileHit { target, .. } => Some(*target),
                _ => None,
            })
            .collect();
        assert_eq!(targets, vec![minion]);
    }

    #[test]
    fn cooldown_blocks_recast_and_expired_missiles_report() {
        let mut w = World::new(1);
        w.spawn_champion(PlayerId(0), Team::Blue, classic::ember(), Vec2::new(1000.0, 1000.0));
        w.step(&[cast(0, 1, 1, 0, (2000.0, 1000.0))]);
        w.step(&[cast(0, 2, 2, 0, (2000.0, 1000.0))]); // on cooldown (and still casting)
        let ev = run_until_quiet(&mut w, 60);
        let mut all = w.take_events();
        all.extend(ev);
        let spawned = all.iter().filter(|e| matches!(e, SimEvent::MissileSpawned(_))).count();
        assert_eq!(spawned, 1);
        assert!(all.iter().any(|e| matches!(e, SimEvent::MissileExpired { .. })));
    }

    #[test]
    fn turret_shoots_the_nearest_enemy_champion() {
        let mut w = World::new(1);
        w.spawn_rig_turret(Team::Red, Vec2::new(1000.0, 1000.0), 1100);
        let target = w.spawn_champion(PlayerId(0), Team::Blue, classic::ember(), Vec2::new(1600.0, 1000.0));
        w.spawn_champion(PlayerId(1), Team::Red, classic::ember(), Vec2::new(1300.0, 1000.0)); // ally of the turret
        let ev = run_until_quiet(&mut w, 40);
        assert!(ev.iter().any(|e| matches!(e, SimEvent::MissileHit { target: t, .. } if *t == target)));
    }

    /// Client-style prediction (missiles disabled) must still reproduce the caster exactly.
    #[test]
    fn prediction_without_missiles_matches_the_caster() {
        let mut full = World::new(9);
        let me = full.spawn_champion(PlayerId(0), Team::Blue, classic::ember(), Vec2::new(1000.0, 1000.0));
        full.spawn_rig_turret(Team::Red, Vec2::new(5000.0, 5000.0), 1100); // out of range
        let mut predicted = World::from_units(full.tick(), vec![full.unit(me).unwrap().clone()]);
        predicted.set_prediction_mode(true);
        let mut rng = Pcg32::new(3, 3);
        for k in 1..=900u32 {
            let mut c = Vec::new();
            if rng.next_u32().is_multiple_of(7) {
                let t = (rng.range_f32(500.0, 2500.0), rng.range_f32(500.0, 2500.0));
                let sub = (rng.next_u32() % 64) as u8;
                c.push(if rng.next_u32().is_multiple_of(3) {
                    cast_slot(0, k, k, sub, (rng.next_u32() % 6) as u8, t)
                } else {
                    cmd(0, k, k, sub, t)
                });
            }
            full.step(&c);
            predicted.step(&c);
            assert!(predicted.unit(me).unwrap().state.bits_eq(&full.unit(me).unwrap().state), "tick {k}");
        }
    }

    fn attack(player: u8, seq: u32, tick: u32, target: UnitId) -> Command {
        Command {
            player: PlayerId(player),
            seq,
            tick: Tick(tick),
            sub: SubTick::START,
            kind: CommandKind::Attack(target),
        }
    }

    fn damage_to(ev: &[SimEvent], who: UnitId) -> Vec<(SimTime, f32)> {
        ev.iter()
            .filter_map(|e| match e {
                SimEvent::Damage { target, amount, absorbed, at, .. } if *target == who => {
                    Some((*at, amount + absorbed))
                }
                _ => None,
            })
            .collect()
    }

    /// 02 §7: chase into range, wind up (rooted), launch a homing bolt, repeat on the timer.
    #[test]
    fn basic_attacks_chase_wind_up_and_hit_on_the_timer() {
        let mut w = World::new(1);
        let me = w.spawn_champion(PlayerId(0), Team::Blue, classic::vesper(), Vec2::new(1000.0, 1000.0));
        let enemy = w.spawn_champion(PlayerId(1), Team::Red, classic::ember(), Vec2::new(1900.0, 1000.0));
        w.step(&[attack(0, 1, 1, enemy)]);
        let mut ev = w.take_events();
        ev.extend(run_until_quiet(&mut w, 150)); // 5 s
        let reach = 525.0 + 65.0;
        let p = w.unit(me).unwrap().state.pos;
        assert!((p.distance(Vec2::new(1900.0, 1000.0)) - reach).abs() < 1.0, "stops at range: {p:?}");
        let hits = damage_to(&ev, enemy);
        // Walk 310 u (0.95 s), wind up 0.225 s, fly 525 u at 2200 u/s: first hit at ~1.42 s,
        // then one every 1.25 s.
        assert_eq!(hits.len(), 3, "{hits:?}");
        assert!(
            (hits[0].0.0 as f32 - (310.0 / 325.0 * 1920.0 + 432.0 + 525.0 / 2200.0 * 1920.0)).abs() < 2.0,
            "{hits:?}"
        );
        let per_hit = 61.0 * 100.0 / 122.0;
        assert!(hits.iter().all(|(_, a)| (a - per_hit).abs() < 1e-3), "{hits:?}");
        let gaps: Vec<u64> = hits.windows(2).map(|h| h[1].0.0 - h[0].0.0).collect();
        assert!(gaps.iter().all(|g| *g == 2400), "attack period 1.25 s: {gaps:?}");
    }

    /// Orb-walk cancel: a move order during the windup cancels the attack, with no damage.
    #[test]
    fn moving_during_the_windup_cancels_the_attack() {
        let mut w = World::new(1);
        w.spawn_champion(PlayerId(0), Team::Blue, classic::vesper(), Vec2::new(1000.0, 1000.0));
        let enemy = w.spawn_champion(PlayerId(1), Team::Red, classic::ember(), Vec2::new(1500.0, 1000.0));
        w.step(&[attack(0, 1, 1, enemy)]);
        assert!(w.unit(UnitId(1)).unwrap().state.attack.is_some(), "in range: winds up at once");
        w.step(&[cmd(0, 2, 2, 0, (900.0, 1000.0))]); // windup is 0.225 s: still winding up
        let ev = run_until_quiet(&mut w, 60);
        assert!(damage_to(&ev, enemy).is_empty());
        assert!(!ev.iter().any(|e| matches!(e, SimEvent::AttackLaunched(_))));
    }

    // A2 (D52): facing, follow-throughs, the input buffer and the attack counter.

    fn state(w: &World, id: UnitId) -> UnitState {
        w.unit(id).unwrap().state
    }

    fn step_events(w: &mut World, cmds: &[Command]) -> Vec<SimEvent> {
        w.step(cmds);
        w.take_events()
    }

    /// Steps until `stop` holds for the unit (at most `ticks`), returning the events.
    fn run_while(w: &mut World, id: UnitId, ticks: u32, keep: impl Fn(&UnitState) -> bool) -> Vec<SimEvent> {
        let mut ev = Vec::new();
        for _ in 0..ticks {
            if !keep(&state(w, id)) {
                break;
            }
            ev.extend(step_events(w, &[]));
        }
        ev
    }

    fn cast_started(ev: &[SimEvent], slot: u8) -> Option<(SimTime, SimTime)> {
        ev.iter().find_map(|e| match *e {
            SimEvent::CastStarted { slot: s, at, fire_at, .. } if s == slot => Some((at, fire_at)),
            _ => None,
        })
    }

    #[test]
    fn facing_follows_the_path_the_attack_target_and_the_aim() {
        let mut w = World::new(1);
        let me = w.spawn_champion(PlayerId(0), Team::Blue, classic::vesper(), Vec2::new(1000.0, 1000.0));
        w.step(&[cmd(0, 1, 1, 0, (1000.0, 2000.0))]);
        assert_eq!(state(&w, me).facing, Vec2::new(0.0, 1.0), "walking: faces the path");

        let enemy = w.spawn_champion(PlayerId(1), Team::Red, classic::ember(), Vec2::new(1400.0, 1033.0));
        w.step(&[attack(0, 2, 2, enemy)]);
        let st = state(&w, me);
        assert!(st.attack.is_some());
        let to_enemy = (Vec2::new(1400.0, 1033.0) - st.pos).normalize_or_zero();
        assert!(st.facing.distance(to_enemy) < 1e-6, "attacking: faces the target");

        w.step(&[cast_slot(0, 3, 3, 0, 0, (st.pos.x, 0.0))]);
        assert_eq!(state(&w, me).facing, Vec2::new(0.0, -1.0), "casting: faces the aim");
    }

    #[test]
    fn an_idle_caster_holds_the_follow_through_and_a_move_cuts_it() {
        for cut in [false, true] {
            let mut w = World::new(1);
            let me = w.spawn_champion(PlayerId(0), Team::Blue, classic::vesper(), Vec2::new(1000.0, 1000.0));
            let ev = step_events(&mut w, &[cast_slot(0, 1, 1, 0, 0, (2000.0, 1000.0))]);
            let (_, fire_at) = cast_started(&ev, 0).unwrap();
            run_while(&mut w, me, 30, |s| s.cast.is_some());
            let r = state(&w, me).recovery.expect("Longshot's follow-through");
            assert_eq!(r.until, fire_at.plus(SimDuration::from_millis(200)));
            assert_eq!(r.hard_until, fire_at, "no hard lock on a basic ability");
            let before = state(&w, me).pos;
            if cut {
                let k = w.tick().next().0;
                w.step(&[cmd(0, 2, k, 0, (1000.0, 1500.0))]);
                assert!(state(&w, me).recovery.is_none(), "a move ends it");
                assert!(state(&w, me).pos.distance(before) > 5.0, "and the caster walks at once");
            } else {
                // Without orders the caster waits it out in place, then is free.
                run_while(&mut w, me, 30, |s| s.recovery.is_some());
                assert!(SimTime::end_of(w.tick()) >= r.until);
                assert_eq!(state(&w, me).pos, before);
            }
            assert!(state(&w, me).recovery.is_none());
        }
    }

    #[test]
    fn a_caster_walking_on_skips_the_follow_through() {
        let mut w = World::new(1);
        let me = w.spawn_champion(PlayerId(0), Team::Blue, classic::vesper(), Vec2::new(1000.0, 1000.0));
        w.step(&[cmd(0, 1, 1, 0, (3000.0, 1000.0))]);
        w.step(&[cast_slot(0, 2, 2, 0, 0, (1000.0, 2000.0))]);
        run_while(&mut w, me, 30, |s| s.cast.is_some());
        assert!(state(&w, me).recovery.is_none(), "still walking somewhere: no follow-through");
        let x = state(&w, me).pos.x;
        w.step(&[]);
        assert!(state(&w, me).pos.x > x, "walks on toward the old destination");
    }

    #[test]
    fn an_attack_order_waits_for_the_follow_through_and_a_move_first_is_faster() {
        // When does the first attack start after a cast, with and without the move-cancel?
        let first_attack = |cancel: bool| {
            let mut w = World::new(1);
            let me = w.spawn_champion(PlayerId(0), Team::Blue, classic::vesper(), Vec2::new(1000.0, 1000.0));
            let enemy = w.spawn_champion(PlayerId(1), Team::Red, classic::ember(), Vec2::new(1450.0, 1000.0));
            w.step(&[cast_slot(0, 1, 1, 0, 0, (2000.0, 1000.0))]);
            w.step(&[attack(0, 2, 2, enemy)]); // during the windup: the attack order waits
            run_while(&mut w, me, 30, |s| s.cast.is_some());
            let until = state(&w, me).recovery.map(|r| r.until);
            if cancel {
                // The tech: a move (on the spot) cuts the follow-through, then attack again.
                let k = w.tick().next().0;
                let here = state(&w, me).pos;
                w.step(&[cmd(0, 3, k, 0, (here.x, here.y)), attack(0, 4, k, enemy)]);
            }
            for _ in 0..30 {
                if state(&w, me).attack.is_some() {
                    break;
                }
                w.step(&[]);
            }
            (w.tick(), until.unwrap())
        };
        let (waited, until) = first_attack(false);
        let (cut, _) = first_attack(true);
        assert!(SimTime::end_of(waited) >= until, "the attack started only after the follow-through");
        assert!(cut < waited, "cancelling is faster: {cut:?} vs {waited:?}");
    }

    #[test]
    fn casts_during_a_windup_or_a_dash_are_buffered() {
        // Q during W's windup starts the moment W fires.
        let mut w = World::new(1);
        let me = w.spawn_champion(PlayerId(0), Team::Blue, classic::vesper(), Vec2::new(1000.0, 1000.0));
        let ev = step_events(&mut w, &[cast_slot(0, 1, 1, 0, 1, (1500.0, 1000.0))]);
        let (_, w_fires) = cast_started(&ev, 1).unwrap();
        let ev = step_events(&mut w, &[cast_slot(0, 2, 2, 0, 0, (2000.0, 1000.0))]);
        assert!(cast_started(&ev, 0).is_none(), "busy: buffered, not started");
        assert_eq!(state(&w, me).buffered.map(|b| b.slot), Some(0));
        let ev = run_until_quiet(&mut w, 15);
        assert_eq!(cast_started(&ev, 0).map(|c| c.0), Some(w_fires), "Q starts as W fires");
        assert!(state(&w, me).buffered.is_none());

        // Q during Tumble (the dash) starts on landing.
        let mut w = World::new(1);
        let me = w.spawn_champion(PlayerId(0), Team::Blue, classic::vesper(), Vec2::new(1000.0, 1000.0));
        let ev = step_events(&mut w, &[cast_slot(0, 1, 1, 0, 2, (1300.0, 1000.0))]);
        let lands = ev.iter().find_map(|e| match *e {
            SimEvent::Dashed { end_at, .. } => Some(end_at),
            _ => None,
        });
        w.step(&[cast_slot(0, 2, 2, 0, 0, (2000.0, 1000.0))]);
        let ev = run_until_quiet(&mut w, 15);
        assert_eq!(cast_started(&ev, 0).map(|c| c.0), lands, "Q starts as Tumble lands");
        assert!(state(&w, me).buffered.is_none());

        // A newer order replaces the buffered cast (one slot, the latest wins).
        let mut w = World::new(1);
        w.spawn_champion(PlayerId(0), Team::Blue, classic::vesper(), Vec2::new(1000.0, 1000.0));
        w.step(&[cast_slot(0, 1, 1, 0, 1, (1500.0, 1000.0))]);
        w.step(&[cast_slot(0, 2, 2, 0, 0, (2000.0, 1000.0)), cmd(0, 3, 2, 10, (1000.0, 1500.0))]);
        let ev = run_until_quiet(&mut w, 15);
        assert!(cast_started(&ev, 0).is_none(), "the move replaced the buffered Q");
    }

    #[test]
    fn an_ultimate_hard_locks_then_releases_to_buffered_orders() {
        let mut w = World::new(1);
        let me = w.spawn_champion(PlayerId(0), Team::Blue, classic::vesper(), Vec2::new(1000.0, 1000.0));
        let ev = step_events(&mut w, &[cast_slot(0, 1, 1, 0, 3, (2000.0, 1000.0))]);
        let (_, fires) = cast_started(&ev, 3).unwrap();
        run_while(&mut w, me, 30, |s| s.cast.is_some());
        let r = state(&w, me).recovery.unwrap();
        assert_eq!(r.hard_until, fires.plus(SimDuration::from_millis(150)));
        assert_eq!(r.until, fires.plus(SimDuration::from_millis(350)));
        // During the hard lock: a move doesn't free the caster, a cast waits in the buffer.
        let k = w.tick().next().0;
        let here = state(&w, me).pos;
        let ev = step_events(&mut w, &[cmd(0, 2, k, 0, (1000.0, 2000.0)), cast_slot(0, 3, k, 1, 0, (2000.0, 1000.0))]);
        assert!(cast_started(&ev, 0).is_none());
        assert!(state(&w, me).hard_locked(SimTime::end_of(w.tick())));
        assert_eq!(state(&w, me).pos, here, "rooted in the hard lock");
        let ev = run_until_quiet(&mut w, 10);
        assert_eq!(cast_started(&ev, 0).map(|c| c.0), Some(r.hard_until), "the buffered cast goes as it ends");
    }

    #[test]
    fn stuns_clear_the_buffer_and_the_follow_through() {
        let mut w = World::new(1);
        let me = w.spawn_champion(PlayerId(0), Team::Blue, classic::vesper(), Vec2::new(1000.0, 1000.0));
        w.step(&[cast_slot(0, 1, 1, 0, 1, (1500.0, 1000.0))]);
        w.step(&[cast_slot(0, 2, 2, 0, 0, (2000.0, 1000.0))]);
        let s1 = SimTime::end_of(w.tick());
        let u = w.unit_mut(me).unwrap();
        apply_cc(
            u,
            Cc::Stun(SimDuration::from_millis(500)),
            UnitId(0),
            s1,
            Vec2::ZERO,
            s1,
            &MapId::Open.shared(),
            &mut Vec::new(),
        );
        assert!(u.state.buffered.is_none() && u.state.recovery.is_none() && u.state.cast.is_none());
    }

    #[test]
    fn attacks_are_counted_for_their_animation() {
        let mut w = World::new(1);
        let me = w.spawn_champion(PlayerId(0), Team::Blue, classic::vesper(), Vec2::new(1000.0, 1000.0));
        let enemy = w.spawn_champion(PlayerId(1), Team::Red, classic::ember(), Vec2::new(1450.0, 1000.0));
        w.step(&[attack(0, 1, 1, enemy)]);
        assert_eq!(state(&w, me).attacks, 1);
        run_until_quiet(&mut w, 80); // every 1.25 s (0.8 per second): two more in 2.67 s
        assert_eq!(state(&w, me).attacks, 3);
    }

    #[test]
    fn attack_move_attacks_the_nearest_enemy_in_range() {
        let mut w = World::new(1);
        w.spawn_champion(PlayerId(0), Team::Blue, classic::vesper(), Vec2::new(1000.0, 1000.0));
        let near = w.spawn_minion(MinionKind::Caster, Team::Red, Vec2::new(1700.0, 1100.0), None);
        let far = w.spawn_minion(MinionKind::Caster, Team::Red, Vec2::new(1900.0, 900.0), None);
        w.spawn_minion(MinionKind::Caster, Team::Blue, Vec2::new(1400.0, 1000.0), None); // ally: ignored
        let q = QPoint::from_vec2(Vec2::new(3000.0, 1000.0));
        w.step(&[Command {
            player: PlayerId(0),
            seq: 1,
            tick: Tick(1),
            sub: SubTick::START,
            kind: CommandKind::AttackMove(q),
        }]);
        let ev = run_until_quiet(&mut w, 90);
        assert!(!damage_to(&ev, near).is_empty());
        assert!(damage_to(&ev, far).is_empty(), "the nearer one first");
        assert!(w.unit(UnitId(1)).unwrap().state.pos.x < 1500.0, "stopped to attack");
    }

    #[test]
    fn delayed_area_hits_who_stays_and_misses_who_walks_out() {
        for (walk, expect_hit) in [(false, true), (true, false)] {
            let mut w = World::new(1);
            w.spawn_champion(PlayerId(0), Team::Blue, classic::ember(), Vec2::new(1000.0, 1000.0));
            let enemy = w.spawn_champion(PlayerId(1), Team::Red, classic::ember(), Vec2::new(1700.0, 1000.0));
            w.step(&[cast_slot(0, 1, 1, 0, 1, (1700.0, 1000.0))]); // Cinder Bloom on the target
            let mut ev = w.take_events();
            for k in 2..=60 {
                // React after 0.4 s and walk straight out (needs (160 + 65) / 325 ≈ 0.69 s).
                let c = if walk && k == 13 { vec![cmd(1, 2, k, 0, (1700.0, 1400.0))] } else { vec![] };
                w.step(&c);
                ev.extend(w.take_events());
            }
            let det = ev.iter().find_map(|e| match e {
                SimEvent::AreaDetonated { at, .. } => Some(*at),
                _ => None,
            });
            assert_eq!(det, Some(SimTime(480 + 1632)), "0.25 s windup + 0.85 s delay");
            assert_eq!(!damage_to(&ev, enemy).is_empty(), expect_hit, "walk={walk}");
        }
    }

    #[test]
    fn dash_ignores_units_and_blink_crosses_a_thin_wall() {
        let mut w = World::new(1);
        let v = w.spawn_champion(PlayerId(0), Team::Blue, classic::vesper(), Vec2::new(1000.0, 1000.0));
        clump(&mut w, Vec2::new(1160.0, 1000.0), 1); // right in the dash path
        w.step(&[cast_slot(0, 1, 1, 0, 2, (2000.0, 1000.0))]); // Tumble: 325 u at 1000 u/s
        // A10: a dash announces its slot as an instant cast, so clients pick its clips.
        assert!(w.take_events().iter().any(
            |ev| matches!(ev, SimEvent::CastStarted { unit, slot: 2, at, fire_at, .. } if *unit == v && at == fire_at)
        ));
        for _ in 0..12 {
            w.step(&[]);
        }
        let s = w.unit(v).unwrap().state;
        assert!(s.dash.is_none() && (s.pos.x - 1325.0).abs() < 0.01 && s.pos.y == 1000.0, "{:?}", s.pos);

        let mut w = arena_world(1);
        let e = w.spawn_champion(PlayerId(0), Team::Blue, classic::ember(), Vec2::new(2300.0, 1200.0));
        w.step(&[cast_slot(0, 1, 1, 0, 4, (2900.0, 1200.0))]); // Blink 400 u over the 80 u wall
        let s = w.unit(e).unwrap().state;
        assert_eq!(s.pos, Vec2::new(2700.0, 1200.0));
        // A7: blinks are instant casts and announce themselves (fire_at == at) for the animation.
        assert!(w.take_events().iter().any(
            |ev| matches!(ev, SimEvent::CastStarted { unit, slot: 4, at, fire_at, .. } if *unit == e && at == fire_at)
        ));
        assert!(s.cooldowns[4] > SimTime(0));
        // Into the wall: lands short of it, never inside.
        let e2 = w.spawn_champion(PlayerId(1), Team::Blue, classic::ember(), Vec2::new(2100.0, 1000.0));
        w.step(&[cast_slot(1, 2, 2, 0, 4, (2420.0, 1000.0))]);
        let p = w.unit(e2).unwrap().state.pos;
        assert!(w.map().walkable(p, CHAMPION_COLLISION_RADIUS) && p.x < 2380.0 && p.x > 2300.0, "{p:?}");
    }

    #[test]
    fn barrier_absorbs_damage_then_expires() {
        let mut w = World::new(1);
        w.spawn_champion(PlayerId(0), Team::Blue, classic::ember(), Vec2::new(1000.0, 1000.0));
        let enemy = w.spawn_champion(PlayerId(1), Team::Red, classic::ember(), Vec2::new(1800.0, 1000.0));
        w.step(&[cast(0, 1, 1, 0, (1800.0, 1000.0)), cast_slot(1, 2, 1, 0, 5, (1800.0, 1000.0))]);
        let ev = run_until_quiet(&mut w, 30);
        let lance = 118.0 * 100.0 / 130.0;
        let hit = ev.iter().find_map(|e| match e {
            SimEvent::Damage { amount, absorbed, .. } => Some((*amount, *absorbed)),
            _ => None,
        });
        assert_eq!(hit.map(|h| h.0), Some(0.0));
        assert!((hit.unwrap().1 - lance).abs() < 1e-3);
        let s = w.unit(enemy).unwrap().state;
        assert!((s.shield - (150.0 - lance)).abs() < 1e-3 && s.health == 600.0, "{s:?}");
        run_until_quiet(&mut w, 60);
        assert_eq!(w.unit(enemy).unwrap().state.shield, 0.0, "expired after 2.5 s");
    }

    /// 01 §9: Veil Step leaves a cloud where Shade lands. The enemy loses sight of it there (the
    /// server hides it, and an attack order on it ends), its own team still sees it, acting from
    /// inside shows it for a moment, and when the cloud fades it's seen again.
    #[test]
    fn veil_step_hides_its_caster() {
        let mut w = World::new(1);
        let shade = w.spawn_champion(PlayerId(0), Team::Blue, classic::shade(), Vec2::new(1000.0, 1000.0));
        let enemy = w.spawn_champion(PlayerId(1), Team::Red, classic::vesper(), Vec2::new(1500.0, 1000.0));
        w.step(&[attack(1, 1, 1, shade)]);
        w.step(&[cast_slot(0, 1, 2, 0, 2, (600.0, 1000.0))]); // Veil Step
        let ev = w.take_events();
        assert!(
            ev.iter().any(|e| matches!(e, SimEvent::Veiled { unit, radius, .. } if *unit == shade && *radius == 300.0))
        );
        run_until_quiet(&mut w, 15);
        let seen = |w: &World, team| crate::vision::Vision::of(w, team).sees_unit(w.map(), w.unit(shade).unwrap());
        assert!(!seen(&w, Team::Red), "hidden in its veil");
        assert!(seen(&w, Team::Blue), "its team still sees it");
        assert!(w.veiled(w.unit(shade).unwrap()));
        // The server hides it from the enemy: the attack order on it ends.
        w.set_hidden(Team::Red, vec![shade]);
        run_until_quiet(&mut w, 2);
        assert_eq!(w.unit(enemy).unwrap().state.order, Order::Idle, "aggro dropped");
        // Casting from inside shows it, for a moment.
        let k = w.tick().0 + 1;
        w.step(&[cast_slot(0, 2, k, 0, 1, (700.0, 1000.0))]); // Fan of Blades
        w.take_events();
        assert!(seen(&w, Team::Red), "acting shows it");
        run_until_quiet(&mut w, 30);
        assert!(!seen(&w, Team::Red), "hidden again");
        // The cloud fades (5 s after landing).
        run_until_quiet(&mut w, 90);
        assert!(!w.veils().is_empty(), "still up");
        run_until_quiet(&mut w, 45);
        assert!(w.veils().is_empty());
        assert!(seen(&w, Team::Red), "seen once the cloud is gone");
    }

    #[test]
    fn root_stops_movement_but_not_attacks() {
        let mut w = World::new(1);
        w.spawn_champion(PlayerId(0), Team::Blue, classic::vesper(), Vec2::new(1000.0, 1000.0));
        let enemy = w.spawn_champion(PlayerId(1), Team::Red, classic::vesper(), Vec2::new(1580.0, 1000.0));
        let me = UnitId(1);
        w.step(&[cast_slot(0, 1, 1, 0, 3, (1580.0, 1000.0))]); // Snare Net
        let ev = run_until_quiet(&mut w, 30);
        assert!(ev.iter().any(|e| matches!(e, SimEvent::MissileHit { target, .. } if *target == enemy)));
        let rooted = w.unit(enemy).unwrap().state;
        assert!(rooted.rooted_until > SimTime::end_of(w.tick()));
        let k = w.tick().0 + 1;
        w.step(&[cmd(1, 2, k, 0, (1700.0, 2000.0)), attack(1, 3, k, me)]);
        let ev = run_until_quiet(&mut w, 15);
        assert_eq!(w.unit(enemy).unwrap().state.pos, rooted.pos, "rooted: can't walk");
        assert!(!damage_to(&ev, me).is_empty(), "rooted: can still attack");
    }

    #[test]
    fn units_die_and_respawn_at_home_with_full_health() {
        let mut w = World::new(1);
        w.spawn_champion(PlayerId(0), Team::Blue, classic::vesper(), Vec2::new(1000.0, 1000.0));
        let minion = w.spawn_minion(MinionKind::Caster, Team::Red, Vec2::new(1500.0, 1000.0), None);
        w.step(&[attack(0, 1, 1, minion)]);
        let ev = run_until_quiet(&mut w, 200);
        let died = ev.iter().find_map(|e| match e {
            SimEvent::Died { unit, respawn_at, .. } if *unit == minion => Some(*respawn_at),
            _ => None,
        });
        // 300 HP, 66 damage per attack: the 5th attack kills it.
        assert_eq!(damage_to(&ev, minion).len(), 5);
        let respawn_at = died.expect("minion should die");
        assert_eq!(w.unit(UnitId(1)).unwrap().state.order, Order::Idle, "target gone: stop attacking");
        assert!(!w.unit(minion).unwrap().state.alive());
        let ev = run_until_quiet(&mut w, 400);
        assert!(ev.iter().any(|e| matches!(e, SimEvent::Respawned { unit, .. } if *unit == minion)));
        let m = w.unit(minion).unwrap();
        assert!(m.state.alive() && m.state.health == 300.0 && m.state.pos == m.home);
        assert!(SimTime::end_of(w.tick()) >= respawn_at);
    }

    /// Prediction stays bit-exact for every champion using its whole kit (skillshots, areas,
    /// novas, dashes, lunges, blinks, heals and shields on itself or an ally) and attacking units
    /// it only knows as proxies.
    #[test]
    fn prediction_matches_through_the_whole_kit_and_attacks() {
        for champ in classic::all().into_iter().chain(ChampionId::ALL) {
            let mut full = arena_world(12);
            let me = full.spawn_champion(PlayerId(0), Team::Blue, champ, Vec2::new(1000.0, 3300.0));
            for i in 0..4 {
                full.spawn_minion(MinionKind::Siege, Team::Red, Vec2::new(1300.0 + 350.0 * i as f32, 3100.0), None);
            }
            // An ally for heals and shields to pick (M2 slice 4).
            full.spawn_champion(PlayerId(1), Team::Blue, classic::vesper(), Vec2::new(1500.0, 3450.0));
            let mut rng = Pcg32::new(4, 4);
            for k in 1..=2400u32 {
                let mut c = Vec::new();
                if rng.next_u32().is_multiple_of(9) {
                    let t = (rng.range_f32(600.0, 2600.0), rng.range_f32(2800.0, 3700.0));
                    let sub = (rng.next_u32() % 64) as u8;
                    let r = rng.next_u32() % 10;
                    c.push(match r {
                        0..=3 => cmd(0, k, k, sub, t),
                        4 | 5 => {
                            let targets: Vec<UnitId> = full
                                .units()
                                .iter()
                                .filter(|u| u.team == Team::Red && u.state.alive())
                                .map(|u| u.id)
                                .collect();
                            let mut a = attack(0, k, k, targets[(rng.next_u32() as usize) % targets.len()]);
                            a.sub = SubTick::new(sub);
                            a
                        }
                        6 => Command {
                            kind: CommandKind::AttackMove(QPoint::from_vec2(Vec2::new(t.0, t.1))),
                            ..cmd(0, k, k, sub, t)
                        },
                        _ => cast_slot(0, k, k, sub, (rng.next_u32() % 6) as u8, t),
                    });
                }
                let own = full.unit(me).unwrap().clone();
                let proxies = full.units().iter().filter(|u| u.id != me && u.state.alive()).map(|u| Unit {
                    state: UnitState::new(u.state.pos, 0.0),
                    brain: None,
                    ..u.clone()
                });
                let mut predicted = World::from_units(full.tick(), vec![own]);
                predicted.set_map(MapId::Arena.shared());
                predicted.set_prediction_mode(true);
                predicted.set_fixtures(full.fixtures().to_vec());
                predicted.replace_others(me, proxies);
                predicted.step(&c);
                // A mote walked over is the server's to give, like damage is.
                let motes = |w: &World| {
                    let is = |u: &&Unit| u.state.alive() && u.summon.is_some_and(|s| s.kind == SummonKind::Mote);
                    w.units().iter().filter(is).count()
                };
                let lit = motes(&full);
                full.step(&c);
                full.take_events();
                if motes(&full) < lit {
                    let given = full.unit(me).unwrap().state;
                    let st = &mut predicted.unit_mut(me).unwrap().state;
                    (st.fx, st.health) = (given.fx, given.health);
                }
                // So is whether her spindle caught anybody, and the thread she then has to pull.
                let strung = full.unit(me).unwrap().state.kit.strung_until;
                predicted.unit_mut(me).unwrap().state.kit.strung_until = strung;
                assert!(
                    predicted.unit(me).unwrap().state.bits_eq(&full.unit(me).unwrap().state),
                    "{champ:?} tick {k}\n{:?}\n{:?}",
                    predicted.unit(me).unwrap().state,
                    full.unit(me).unwrap().state
                );
            }
        }
    }

    fn bridge_world() -> World {
        let mut w = World::new(5);
        w.set_map(MapId::Bridge.shared());
        w.start_match();
        w
    }

    fn deaths(ev: &[SimEvent], w: &World) -> Vec<(UnitKind, Team, u8)> {
        ev.iter()
            .filter_map(|e| match e {
                SimEvent::Died { unit, .. } => w.unit(*unit).map(|u| (u.kind, u.team, u.tier)),
                _ => None,
            })
            .collect()
    }

    /// M2 slice 1: waves meet mid-lane and fight; turrets defend; with no champions around,
    /// no structure falls and nothing gets stuck.
    #[test]
    fn bridge_waves_meet_fight_and_turrets_defend() {
        let mut w = bridge_world();
        let mut ev = Vec::new();
        for _ in 0..(30 * 150) {
            w.step(&[]);
            ev.extend(w.take_events());
        }
        // Dead lane minions are removed the next tick, so anything that died and is gone was one.
        let died = ev.iter().filter(|e| matches!(e, SimEvent::Died { .. })).count();
        let d = deaths(&ev, &w);
        assert!(died - d.len() > 30, "waves should fight: {} minion deaths", died - d.len());
        assert!(d.iter().all(|(k, ..)| *k == UnitKind::Minion), "only minions die: {d:?}");
        assert!(w.game().winner.is_none());
        assert_eq!(w.game().waves_spawned, 4, "0:50, 1:15, 1:40, 2:05");
        // Lane minions stay on the lane (nobody wandered off into a corner).
        for u in w.units().iter().filter(|u| u.kind == UnitKind::Minion) {
            let across = crate::map::bridge_lane_point(u.state.pos).y;
            assert!(across > 600.0 && across < 2400.0, "{:?}", u.state.pos);
        }
    }

    #[test]
    fn turrets_answer_a_champion_attacking_an_allied_champion() {
        let mut w = bridge_world();
        let ally = w.spawn_champion(PlayerId(0), Team::Blue, classic::ember(), bridge_point(Vec2::new(4700.0, 1500.0)));
        let enemy =
            w.spawn_champion(PlayerId(1), Team::Red, classic::vesper(), bridge_point(Vec2::new(5300.0, 1500.0)));
        w.step(&[attack(1, 1, 1, ally)]);
        let mut ev = w.take_events();
        ev.extend(run_until_quiet(&mut w, 90));
        let shots_at_enemy = ev
            .iter()
            .filter(|e| matches!(e, SimEvent::AttackLaunched(b) if b.target == enemy && w.unit(b.owner).is_some_and(|u| u.kind == UnitKind::Turret)))
            .count();
        assert!(shots_at_enemy >= 2, "the blue outer turret should shoot the aggressor");
        // Consecutive shots ramp up.
        let dmg: Vec<f32> = damage_to(&ev, enemy).into_iter().map(|(_, a)| a).filter(|a| *a > 60.0).collect();
        assert!(dmg.windows(2).any(|p| p[1] > p[0]), "{dmg:?}");
    }

    /// D53: +50% per consecutive champion shot up to +150%; the heat survives a switch of target
    /// and minion shots, and cools 5 s after the last champion shot. Damage grows per wave.
    #[test]
    fn turret_heat_ramps_to_two_and_a_half_times_and_cools_after_five_seconds() {
        let mut brain = Some(Brain::Tower { heat: 0, cools_at: SimTime(0) });
        let at = |ms: u64| SimTime(ms * crate::time::SUBTICKS_PER_SECOND / 1000);
        let mut shot = |ms: u64, kind: UnitKind| lane::turret_shot(&mut brain, 100.0, at(ms), kind, 550.0, 1000.0).0;
        let ramp: Vec<f32> =
            [1_000, 2_200, 3_400, 4_600, 5_800].iter().map(|&ms| shot(ms, UnitKind::Champion)).collect();
        assert_eq!(ramp, vec![100.0, 150.0, 200.0, 250.0, 250.0]);
        // A minion shot in between leaves the heat alone.
        assert_eq!(shot(7_000, UnitKind::Minion), 700.0, "70% of a caster");
        assert_eq!(shot(8_000, UnitKind::Champion), 250.0);
        // Five seconds without a champion shot: cold again.
        assert_eq!(shot(13_000, UnitKind::Champion), 100.0);
        assert_eq!(lane::turret_damage(0), 185.0);
        assert_eq!(lane::turret_damage(10), 230.0);
        assert_eq!(lane::turret_damage(40), 293.0);
    }

    /// A strong champion pushing alone takes every red structure strictly in lane order, and
    /// the Base falling ends the match.
    #[test]
    fn a_push_destroys_structures_in_order_and_ends_the_match() {
        let mut w = bridge_world();
        let me = w.spawn_champion(PlayerId(0), Team::Blue, classic::vesper(), bridge_point(Vec2::new(450.0, 1500.0)));
        {
            let u = w.unit_mut(me).unwrap();
            u.stats.attack_damage = 900.0;
            u.stats.max_health = 1.0e7;
            u.stats.health_regen = 1.0e5;
            u.state.health = 1.0e7;
        }
        let goal = QPoint::from_vec2(bridge_point(Vec2::new(10_750.0, 1500.0)));
        let mut ev = Vec::new();
        let mut seq = 0;
        for k in 1..=(30 * 600u32) {
            let mut c = Vec::new();
            if k % 60 == 1 {
                seq += 1;
                c.push(Command {
                    player: PlayerId(0),
                    seq,
                    tick: Tick(k),
                    sub: SubTick::START,
                    kind: CommandKind::AttackMove(goal),
                });
            }
            w.step(&c);
            ev.extend(w.take_events());
            if w.game().winner.is_some() {
                break;
            }
        }
        let tiers: Vec<u8> = deaths(&ev, &w)
            .into_iter()
            .filter(|(k, t, _)| *t == Team::Red && *k != UnitKind::Minion)
            .map(|(.., tier)| tier)
            .collect();
        assert_eq!(tiers, vec![1, 2, 3, 4, 5, 5, 6], "structures fall in lane order");
        assert!(matches!(w.game().winner, Some((Team::Blue, _))));
        assert!(ev.iter().any(|e| matches!(e, SimEvent::MatchEnded { winner: Team::Blue, .. })));
    }

    /// While a red Gatehouse is down, blue waves bring a super minion; red's don't.
    #[test]
    fn a_fallen_gatehouse_empowers_the_other_teams_waves() {
        let mut w = bridge_world();
        let gate = w.units().iter().find(|u| u.kind == UnitKind::Gatehouse && u.team == Team::Red).unwrap().id;
        w.unit_mut(gate).unwrap().state.respawn_at = Some(SimTime(u64::MAX));
        let supers = |w: &World, team: Team| {
            w.units()
                .iter()
                .filter(|u| {
                    u.kind == UnitKind::Minion
                        && u.team == team
                        && u.attack.is_some_and(|a| MinionKind::from_attack_range(a.range) == MinionKind::Super)
                })
                .count()
        };
        while w.game().waves_spawned == 0 {
            w.step(&[]);
        }
        assert_eq!(supers(&w, Team::Blue), 1);
        assert_eq!(supers(&w, Team::Red), 0);
        let s = w.units().iter().find(|u| u.attack.is_some_and(|a| a.range == 170.0)).unwrap();
        assert_eq!(
            (s.stats.max_health, s.stats.armor, s.collision_radius, s.gameplay_radius),
            // The first wave comes at 0:50, after one upgrade (+100 health for a super).
            (1600.0, 100.0, 45.0, 80.0)
        );
    }

    #[test]
    fn relics_heal_and_respawn_and_the_bridge_fountain_does_not_heal() {
        let mut w = bridge_world();
        let relic = w.units().iter().find(|u| u.kind == UnitKind::Relic).unwrap().clone();
        let me = w.spawn_champion(PlayerId(0), Team::Blue, classic::ember(), relic.state.pos + Vec2::new(-200.0, 0.0));
        w.unit_mut(me).unwrap().state.health = 100.0;
        w.step(&[cmd(0, 1, 1, 0, (relic.state.pos.x + 200.0, relic.state.pos.y))]);
        let ev = run_until_quiet(&mut w, 30);
        assert!(
            ev.iter().any(|e| matches!(e, SimEvent::Healed { unit, amount, .. } if *unit == me && *amount == 150.0))
        );
        assert!(!w.unit(relic.id).unwrap().state.alive(), "taken");
        run_until_quiet(&mut w, 30 * 41);
        assert!(w.unit(relic.id).unwrap().state.alive(), "back after 40 s");
        // The Bridge is ARAM's: back in the fountain, only regeneration.
        let u = w.unit_mut(me).unwrap();
        u.state = UnitState { health: 100.0, ..UnitState::new(bridge_point(Vec2::new(400.0, 1500.0)), 325.0) };
        run_until_quiet(&mut w, 30);
        let hp = w.unit(me).unwrap().state.health;
        assert!((hp - (100.0 + 1.5)).abs() < 1.0, "{hp}");
    }

    /// On a map whose fountains heal: 15% of max health per second.
    #[test]
    fn a_healing_fountain_heals_its_own_team() {
        let mut map = (*MapId::Bridge.shared()).clone();
        map.layout.fountain_heals = true;
        let mut w = World::new(5);
        w.set_map(Arc::new(map));
        w.start_match();
        let me = w.spawn_champion(PlayerId(0), Team::Blue, classic::ember(), bridge_point(Vec2::new(400.0, 1500.0)));
        w.unit_mut(me).unwrap().state.health = 100.0;
        run_until_quiet(&mut w, 30);
        let hp = w.unit(me).unwrap().state.health;
        assert!((hp - (100.0 + 90.0 + 1.5)).abs() < 1.0, "{hp}");
    }

    fn ranked_world() -> World {
        let mut w = World::new(2);
        w.set_rules(Rules::ARAM);
        w
    }

    fn level_up(player: u8, seq: u32, tick: u32, slot: u8) -> Command {
        Command {
            player: PlayerId(player),
            seq,
            tick: Tick(tick),
            sub: SubTick::START,
            kind: CommandKind::LevelUp(slot),
        }
    }

    /// The dead rank up (LoL), but don't move.
    #[test]
    fn the_dead_rank_up_but_stay_put() {
        let mut w = ranked_world();
        let me = w.spawn_champion(PlayerId(0), Team::Blue, classic::vesper(), Vec2::new(400.0, 1500.0));
        let points = w.unit(me).unwrap().state.progress.points;
        assert!(points > 0);
        w.unit_mut(me).unwrap().state.respawn_at = Some(SimTime::end_of(Tick(200)));
        let at = w.unit(me).unwrap().state.pos;
        let k = w.tick().0 + 1;
        w.step(&[
            level_up(0, 1, k, 0),
            Command { kind: CommandKind::MoveTo(QPoint::from_vec2(Vec2::new(900.0, 1500.0))), ..level_up(0, 2, k, 0) },
        ]);
        let u = w.unit(me).unwrap();
        assert_eq!((u.state.progress.ranks[0], u.state.progress.points), (1, points - 1));
        assert_eq!(u.state.pos, at);
    }

    /// M3 slice 1: in ARAM: Mayhem a champion is offered three Silver augments at once (it
    /// starts at level 3), keeps one with a command, and its stats include it from the next
    /// tick. Without Mayhem rules nothing is offered and the commands do nothing.
    #[test]
    fn mayhem_drafts_augments_into_the_stat_stack() {
        let mut w = World::new(2);
        w.set_rules(Rules::MAYHEM);
        let me = w.spawn_champion(PlayerId(0), Team::Blue, classic::bastion(), Vec2::new(1000.0, 1000.0));
        let before = w.unit(me).unwrap().stats;
        w.step(&[]);
        let offer = w.unit(me).unwrap().state.progress.offer;
        assert!(offer.iter().all(|id| augments::augment(*id).is_some_and(|a| a.tier == augments::Tier::Silver)));
        let pick = |seq, tick, kind| Command { player: PlayerId(0), seq, tick: Tick(tick), sub: SubTick::START, kind };
        w.step(&[pick(1, 2, CommandKind::PickAugment(2))]);
        w.step(&[]);
        let u = w.unit(me).unwrap();
        assert_eq!(u.state.progress.augments, [offer[2], 0, 0, 0]);
        assert_eq!(u.state.progress.offer, [0; augments::CHOICES]);
        let expected = items::champion_stats(
            classic::bastion().def(),
            &(3, [0; INVENTORY], [offer[2], 0, 0, 0], augments::Growth::NONE),
        )
        .0;
        assert_eq!(u.stats, expected);
        assert_ne!(u.stats, before, "every Silver augment changes some stat");

        let mut plain = ranked_world();
        let other = plain.spawn_champion(PlayerId(0), Team::Blue, classic::bastion(), Vec2::new(1000.0, 1000.0));
        plain.step(&[]);
        plain.step(&[pick(1, 2, CommandKind::PickAugment(0)), pick(2, 2, CommandKind::RerollAugment(0))]);
        let p = plain.unit(other).unwrap().state.progress;
        assert_eq!((p.offer, p.augments, p.drafted), ([0; 3], [0; 4], 0), "ARAM without Mayhem has no drafts");
    }

    /// A Mayhem champion holding `augments`, all abilities learned, and an enemy dummy.
    fn augmented(augments: [u8; augments::SLOTS], champion: ChampionId, enemy_at: Vec2) -> (World, UnitId, UnitId) {
        let mut w = World::new(5);
        w.set_rules(Rules::MAYHEM);
        let me = w.spawn_champion(PlayerId(0), Team::Blue, champion, Vec2::new(1000.0, 1000.0));
        let them = w.spawn_champion(PlayerId(1), Team::Red, classic::bastion(), enemy_at);
        for id in [me, them] {
            let p = &mut w.unit_mut(id).unwrap().state.progress;
            p.augments = augments;
            p.ranks = [1; 4];
            p.drafted = augments::SLOTS as u8; // no more drafts
            p.level = 11;
        }
        (w, me, them)
    }

    /// M3 slice 2: Multishot fires three projectiles 15° apart; at point-blank range all three
    /// cross the target, but a volley hits each enemy once.
    #[test]
    fn multishot_fires_a_spread_that_hits_each_enemy_once() {
        let (mut w, _, them) = augmented([24, 0, 0, 0], classic::ember(), Vec2::new(1150.0, 1000.0));
        w.step(&[cast(0, 1, 1, 0, (2000.0, 1000.0))]);
        let ev = run_until_quiet(&mut w, 60);
        let spawned: Vec<Missile> = ev
            .iter()
            .filter_map(|e| match e {
                SimEvent::MissileSpawned(m) => Some(*m),
                _ => None,
            })
            .collect();
        assert_eq!(spawned.len(), 3);
        assert_eq!(spawned.iter().map(|m| m.shot).collect::<Vec<_>>(), vec![0, 1, 2]);
        assert_eq!(spawned[1].dir, Vec2::new(augments::SPREAD_COS, augments::SPREAD_SIN));
        assert_eq!(spawned[2].dir, Vec2::new(augments::SPREAD_COS, -augments::SPREAD_SIN));
        let hits = ev.iter().filter(|e| matches!(e, SimEvent::MissileHit { target, .. } if *target == them)).count();
        assert_eq!(hits, 1, "one hit per volley and target");
        assert!(w.struck.is_empty(), "forgotten once the volley is gone");
    }

    /// Echo repeats a skillshot 0.75 s later from where the caster stands, at 40% power; a
    /// Broadside line is 50% wider. Bastion's pull accepts Broadside but not Multishot or Echo.
    #[test]
    fn echo_repeats_and_broadside_widens() {
        let (mut w, _, _) = augmented([25, 26, 0, 0], classic::ember(), Vec2::new(4000.0, 4000.0));
        w.step(&[cast(0, 1, 1, 0, (2000.0, 1000.0))]);
        let ev = run_until_quiet(&mut w, 60);
        let spawned: Vec<Missile> = ev
            .iter()
            .filter_map(|e| match e {
                SimEvent::MissileSpawned(m) => Some(*m),
                _ => None,
            })
            .collect();
        assert_eq!(spawned.len(), 2);
        let (first, echo) = (spawned[0], spawned[1]);
        assert_eq!(echo.shot, augments::ECHO_SHOT);
        assert_eq!(echo.spawn_at.0 - first.spawn_at.0, 750 * SUBTICKS_PER_SECOND / 1000);
        assert!((echo.power - first.power * augments::ECHO_POWER).abs() < 1e-3);
        let Effect::Line(lance) = classic::ember().def().abilities[0].effect else { panic!() };
        assert_eq!(first.spec.radius, lance.radius * augments::WIDE_LINE);

        let (mut w, _, _) = augmented([24, 25, 26, 0], classic::bastion(), Vec2::new(4000.0, 4000.0));
        let pull = classic::bastion().def().abilities.iter().position(|a| matches!(a.effect, Effect::Line(_))).unwrap();
        w.step(&[cast_slot(0, 1, 1, 0, pull as u8, (2000.0, 1000.0))]);
        let ev = run_until_quiet(&mut w, 60);
        let spawned: Vec<Missile> = ev
            .iter()
            .filter_map(|e| match e {
                SimEvent::MissileSpawned(m) => Some(*m),
                _ => None,
            })
            .collect();
        assert_eq!(spawned.len(), 1, "the pull fires once");
        let Effect::Line(hook) = classic::bastion().def().abilities[pull].effect else { panic!() };
        assert_eq!(spawned[0].spec.radius, hook.radius * augments::WIDE_LINE);
    }

    /// An Ember (red) firing its Q along y = 1000 + `offset`, past a blue Bastion at (2000,
    /// 1000) that holds `target_augments`; the Ember holds `shooter_augments`. Returns the
    /// damage the Bastion took (0 for a miss).
    fn lance_past(offset: f32, target_augments: [u8; 4], shooter_augments: [u8; 4]) -> f32 {
        lance_with(offset, target_augments, shooter_augments, |_, _, _| {})
    }

    /// `lance_past` with `setup(world, target, shooter)` run just before the cast.
    fn lance_with(
        offset: f32,
        target_augments: [u8; 4],
        shooter_augments: [u8; 4],
        setup: impl FnOnce(&mut World, UnitId, UnitId),
    ) -> f32 {
        let mut w = World::new(9);
        w.set_rules(Rules::MAYHEM);
        let target = w.spawn_champion(PlayerId(0), Team::Blue, classic::bastion(), Vec2::new(2000.0, 1000.0));
        let shooter = w.spawn_champion(PlayerId(1), Team::Red, classic::ember(), Vec2::new(1000.0, 1000.0 + offset));
        for (id, augments) in [(target, target_augments), (shooter, shooter_augments)] {
            let p = &mut w.unit_mut(id).unwrap().state.progress;
            p.augments = augments;
            p.ranks = [1; 4];
            p.drafted = augments::SLOTS as u8;
        }
        w.step(&[]);
        setup(&mut w, target, shooter);
        w.step(&[cast(1, 1, 2, 0, (3000.0, 1000.0 + offset))]);
        run_until_quiet(&mut w, 60)
            .iter()
            .map(|e| match e {
                SimEvent::Damage { target: t, amount, absorbed, .. } if *t == target => amount + absorbed,
                _ => 0.0,
            })
            .sum()
    }

    /// Damage `source` dealt `target`, one entry per hit.
    fn hits(ev: &[SimEvent], source: UnitId, target: UnitId) -> Vec<f32> {
        ev.iter()
            .filter_map(|e| match e {
                SimEvent::Damage { source: s, target: t, amount, absorbed, .. } if *s == source && *t == target => {
                    Some(amount + absorbed)
                }
                _ => None,
            })
            .collect()
    }

    /// A red Quill at (1000, 1000) with every ability at rank 1, and blue `targets`.
    fn quill_and(targets: &[(ChampionId, Vec2)]) -> (World, UnitId, Vec<UnitId>) {
        let mut w = World::new(9);
        let quill = w.spawn_champion(PlayerId(1), Team::Red, classic::quill(), Vec2::new(1000.0, 1000.0));
        let ids = targets
            .iter()
            .enumerate()
            .map(|(i, &(c, p))| w.spawn_champion(PlayerId(2 + i as u8), Team::Blue, c, p))
            .collect();
        w.unit_mut(quill).unwrap().state.progress.ranks = [1; 4];
        w.step(&[]);
        (w, quill, ids)
    }

    /// Starfall Lance: after its windup the beam strikes the first enemy on it seven times over
    /// the channel, and nothing behind it; the caster stays put meanwhile.
    #[test]
    fn quills_beam_strikes_only_the_first_enemy_through_the_channel() {
        let (mut w, quill, ids) = quill_and(&[
            (classic::bastion(), Vec2::new(1600.0, 1000.0)),
            (classic::ember(), Vec2::new(2000.0, 1020.0)),
        ]);
        w.step(&[cast_slot(1, 1, 2, 0, 3, (3000.0, 1000.0))]);
        let ev = run_until_quiet(&mut w, 30 * 4);
        let Effect::Beam(b) = classic::quill().def().abilities[3].effect else { panic!() };
        let first = hits(&ev, quill, ids[0]);
        assert_eq!(first.len(), b.strikes() as usize, "{first:?}");
        assert!(first.windows(2).all(|p| (p[0] - p[1]).abs() < 1e-3), "equal strikes: {first:?}");
        assert!(hits(&ev, quill, ids[1]).is_empty(), "the beam stops on the first enemy");
        let started = ev.iter().find_map(|e| match e {
            SimEvent::BeamStarted(c) => Some(*c),
            _ => None,
        });
        let c = started.expect("a beam");
        assert_eq!(c.end_at.0 - c.spawn_at.0, b.duration.0);
        assert!(!ev.iter().any(|e| matches!(e, SimEvent::BeamInterrupted { .. })));
        assert_eq!(w.unit(quill).unwrap().state.pos, Vec2::new(1000.0, 1000.0));
        assert!(w.channels().is_empty());
    }

    /// Hard CC on the caster ends the beam (roots don't), with an event saying when.
    #[test]
    fn a_stun_interrupts_the_beam_and_a_root_does_not() {
        let strikes = |cc: Cc| {
            let (mut w, quill, ids) = quill_and(&[(classic::bastion(), Vec2::new(1600.0, 1000.0))]);
            w.step(&[cast_slot(1, 1, 2, 0, 3, (3000.0, 1000.0))]);
            let mut ev = Vec::new();
            while w.channels().is_empty() {
                w.step(&[]);
                ev.extend(w.take_events());
            }
            // Two more strikes, then the CC.
            for _ in 0..16 {
                w.step(&[]);
                ev.extend(w.take_events());
            }
            let now = SimTime::end_of(w.tick());
            let mut sink = Vec::new();
            apply_cc(w.unit_mut(quill).unwrap(), cc, UnitId(0), now, Vec2::ZERO, now, &MapId::Open.shared(), &mut sink);
            ev.extend(run_until_quiet(&mut w, 30 * 3));
            let interrupted = ev.iter().any(|e| matches!(e, SimEvent::BeamInterrupted { .. }));
            (hits(&ev, quill, ids[0]).len(), interrupted)
        };
        let (stunned, cut) = strikes(Cc::Stun(SimDuration::from_millis(500)));
        assert!(cut && stunned == 3, "{stunned}");
        let (rooted, cut) = strikes(Cc::Root(SimDuration::from_millis(500)));
        assert!(!cut && rooted == 7, "{rooted}");
    }

    /// Hail of Arrows lands once, then keeps striking whoever stays inside: five more times, a
    /// quarter of the landing each, with a single detonation event.
    #[test]
    fn wrens_hail_lingers_and_strikes_again() {
        let mut w = World::new(9);
        let wren = w.spawn_champion(PlayerId(1), Team::Red, classic::wren(), Vec2::new(1000.0, 1000.0));
        let target = w.spawn_champion(PlayerId(2), Team::Blue, classic::bastion(), Vec2::new(1600.0, 1000.0));
        w.unit_mut(wren).unwrap().state.progress.ranks = [1; 4];
        w.step(&[]);
        w.step(&[cast_slot(1, 1, 2, 0, 3, (1600.0, 1000.0))]);
        let ev = run_until_quiet(&mut w, 30 * 5);
        let got = hits(&ev, wren, target);
        assert_eq!(got.len(), 6, "{got:?}");
        assert!(got[1..].iter().all(|h| (h / got[0] - 0.25).abs() < 0.02), "{got:?}");
        assert_eq!(ev.iter().filter(|e| matches!(e, SimEvent::AreaDetonated { .. })).count(), 1);
        let area = ev.iter().find_map(|e| match e {
            SimEvent::AreaSpawned(a) => Some(*a),
            _ => None,
        });
        let a = area.unwrap();
        assert_eq!(a.end_at().0 - a.detonate_at.0, SimDuration::from_millis(2500).0);
        assert!(w.areas().is_empty());
    }

    /// M3 slice 6: Hyper rules give Q, W and E 300 ability haste (a quarter of the cooldown)
    /// and attacks 50% more speed; the ultimate keeps its cooldown.
    #[test]
    fn hyper_rules_speed_up_basic_abilities_and_attacks() {
        let cooldowns = |rules: Rules| {
            let mut w = World::new(5);
            w.set_rules(rules);
            let me = w.spawn_champion(PlayerId(0), Team::Blue, classic::ember(), Vec2::new(1000.0, 1000.0));
            {
                let p = &mut w.unit_mut(me).unwrap().state.progress;
                (p.level, p.ranks) = (11, [1; 4]);
            }
            w.step(&[]);
            w.step(&[cast_slot(0, 1, 2, 0, 0, (2000.0, 1000.0))]);
            run_until_quiet(&mut w, 30);
            let r_tick = w.tick().0 + 1;
            w.step(&[cast_slot(0, 2, r_tick, 0, 3, (2000.0, 1000.0))]);
            let u = w.unit(me).unwrap();
            let (q_at, r_at) = (SimTime::end_of(Tick(1)).0, SimTime::end_of(Tick(r_tick - 1)).0);
            let (q, r) = (u.state.cooldowns[0].0 - q_at, u.state.cooldowns[3].0.saturating_sub(r_at));
            (q, r, u.attack.unwrap().attack_speed, u.state.progress.hyper)
        };
        let (aram, hyper) = (cooldowns(Rules::ARAM), cooldowns(Rules::HYPER));
        assert!(hyper.3 && !aram.3);
        assert!(hyper.0.abs_diff(aram.0 / 4) <= 1, "Q: {} → {} sub-ticks", aram.0, hyper.0);
        assert!(aram.1 > 0, "R was cast");
        assert_eq!(aram.1, hyper.1, "R keeps its cooldown");
        assert!((hyper.2 / aram.2 - (1.0 + HYPER_ATTACK_SPEED)).abs() < 1e-4, "{} → {}", aram.2, hyper.2);
    }

    /// M3 slice 4: conditional damage augments multiply onto the hit (server side).
    #[test]
    fn conditional_augments_amp_damage() {
        let normal = lance_past(0.0, [0; 4], [0; 4]);
        let ratio = |d: f32| d / normal;
        // First Strike: the Bastion is at full health.
        assert!((ratio(lance_past(0.0, [0; 4], [39, 0, 0, 0])) - augments::FIRST_STRIKE_AMP).abs() < 1e-4);
        // Executioner: below 35% health, and only then.
        let low = |w: &mut World, t: UnitId, _: UnitId| {
            let u = w.unit_mut(t).unwrap();
            u.state.health = u.stats.max_health * 0.3;
        };
        let (plain_low, exec_low) = (lance_with(0.0, [0; 4], [0; 4], low), lance_with(0.0, [0; 4], [38, 0, 0, 0], low));
        assert!((exec_low / plain_low - augments::EXECUTE_AMP).abs() < 1e-4);
        assert!((ratio(lance_past(0.0, [0; 4], [38, 0, 0, 0])) - 1.0).abs() < 1e-4);
        // Last Stand: at 30% health, halfway below 60%.
        let hurt = |w: &mut World, _: UnitId, s: UnitId| {
            let u = w.unit_mut(s).unwrap();
            u.state.health = u.stats.max_health * 0.3;
        };
        let stand = lance_with(0.0, [0; 4], [43, 0, 0, 0], hurt);
        assert!((ratio(stand) - (1.0 + augments::LAST_STAND_MAX * 0.5)).abs() < 1e-3, "{}", ratio(stand));
        // Fundamentals: Q, W and E hit harder.
        assert!((ratio(lance_past(0.0, [0; 4], [54, 0, 0, 0])) - augments::FUNDAMENTALS_AMP).abs() < 1e-4);
    }

    /// Spellcrit crits about one ability hit in four, and never a basic attack.
    #[test]
    fn spellcrit_crits_abilities_only() {
        let (w, me, them) = augmented([52, 0, 0, 0], classic::ember(), Vec2::new(1400.0, 1000.0));
        let mut rng = Pcg32::new(1, 2);
        let amps: Vec<f32> = (0..400).map(|_| damage_amp(&w.units, me, them, true, &mut rng)).collect();
        assert!(amps.iter().all(|a| *a == 1.0 || *a == augments::SPELLCRIT_AMP));
        let crits = amps.iter().filter(|a| **a > 1.0).count();
        assert!((60..140).contains(&crits), "{crits}");
        assert!((0..100).all(|_| damage_amp(&w.units, me, them, false, &mut rng) == 1.0));
    }

    /// Fundamentals has no ultimate; an augment spell replaces F.
    #[test]
    fn fundamentals_refuses_r_and_spells_replace_f() {
        let (mut w, me, _) = augmented([54, 0, 0, 0], classic::ember(), Vec2::new(4000.0, 4000.0));
        w.step(&[cast_slot(0, 1, 1, 0, 3, (1500.0, 1000.0))]);
        let u = w.unit(me).unwrap();
        assert!(u.state.cast.is_none() && u.state.cooldowns[3] == SimTime(0), "R is refused");

        let (mut w, me, _) = augmented([48, 0, 0, 0], classic::ember(), Vec2::new(4000.0, 4000.0));
        assert_eq!(w.unit(me).unwrap().ability(5), Some(augments::VAULT));
        w.step(&[cast_slot(0, 1, 1, 0, 5, (1500.0, 1000.0))]);
        let ev = run_until_quiet(&mut w, 30);
        assert!(ev.iter().any(|e| matches!(e, SimEvent::Dashed { unit, .. } if *unit == me)), "Vault dashes");
    }

    /// Stormcall (a nova on F) knocks up enemies around you, and you keep moving after it.
    #[test]
    fn stormcall_leaves_you_in_control() {
        for champ in [classic::shade(), classic::ember()] {
            let (mut w, me, them) = augmented([56, 0, 0, 0], champ, Vec2::new(1200.0, 1000.0));
            w.step(&[cast_slot(0, 1, 1, 0, 5, (1500.0, 1000.0))]);
            let ev = run_until_quiet(&mut w, 30);
            assert!(ev.iter().any(|e| matches!(e, SimEvent::AreaSpawned(a) if a.owner == me)), "{champ:?}: a nova");
            let st = &w.unit(me).unwrap().state;
            assert!(st.cast.is_none(), "{champ:?}: the cast is over");
            let hit = w.unit(them).unwrap();
            assert!(hit.state.health < hit.stats.max_health, "{champ:?}: the nova lands");
            let before = st.pos;
            let tick = w.tick().0 + 1;
            w.step(&[cmd(0, 2, tick, 0, (1000.0, 3000.0))]);
            run_until_quiet(&mut w, 15);
            let after = w.unit(me).unwrap().state.pos;
            assert!(after.distance(before) > 100.0, "{champ:?} moves after Stormcall: {before:?} → {after:?}");
        }
    }

    /// The power of the first bolt `champion` (holding `augments`) attacks with, after its Q.
    fn bolt_after_q(augments: [u8; 4]) -> f32 {
        let (mut w, _, them) = augmented(augments, classic::ember(), Vec2::new(1400.0, 1000.0));
        w.step(&[cast(0, 1, 1, 0, (1000.0, 2000.0))]);
        run_until_quiet(&mut w, 20);
        let tick = w.tick().0 + 1;
        w.step(&[attack(0, 2, tick, them)]);
        run_until_quiet(&mut w, 40)
            .iter()
            .find_map(|e| match e {
                SimEvent::AttackLaunched(b) => Some(b.power),
                _ => None,
            })
            .expect("an attack")
    }

    /// Spellblade: the attack after an ability adds the base attack damage.
    #[test]
    fn spellblade_charges_the_next_attack() {
        let (plain, blade) = (bolt_after_q([0; 4]), bolt_after_q([42, 0, 0, 0]));
        let base = classic::ember().def().stats_at(11).attack_damage;
        assert!((blade - plain - base).abs() < 1e-3, "{plain} → {blade} (base {base})");
    }

    /// Close Quarters turns a ranged attack into a melee strike; Sharpshooter adds range.
    #[test]
    fn close_quarters_and_sharpshooter_change_the_attack() {
        let ranged = classic::ember().def().attack;
        let (mut w, me, _) = augmented([53, 0, 0, 0], classic::ember(), Vec2::new(4000.0, 4000.0));
        w.step(&[]);
        let a = w.unit(me).unwrap().attack.unwrap();
        assert_eq!((a.range, a.bolt_speed), (augments::CLOSE_QUARTERS_RANGE, 0.0));
        let (mut w, me, _) = augmented([47, 0, 0, 0], classic::ember(), Vec2::new(4000.0, 4000.0));
        w.step(&[]);
        assert_eq!(w.unit(me).unwrap().attack.unwrap().range, ranged.range + augments::SHARPSHOOTER_RANGE);

        let (mut w, me, them) = augmented([53, 0, 0, 0], classic::ember(), Vec2::new(1150.0, 1000.0));
        w.step(&[]);
        w.step(&[attack(0, 1, 2, them)]);
        let ev = run_until_quiet(&mut w, 40);
        assert!(!ev.iter().any(|e| matches!(e, SimEvent::AttackLaunched(_))), "no bolt");
        assert!(
            ev.iter().any(|e| matches!(e, SimEvent::Damage { source, target, .. } if (*source, *target) == (me, them)))
        );
    }

    /// Spellhunger stacks ability power on champion hits; Spell Vamp heals from ability damage.
    #[test]
    fn spellhunger_and_spell_vamp_feed_on_ability_hits() {
        let (mut w, me, them) = augmented([41, 44, 0, 0], classic::ember(), Vec2::new(1400.0, 1000.0));
        let ap = w.unit(me).unwrap().stats.ability_power;
        let half = w.unit(me).unwrap().stats.max_health * 0.5;
        w.unit_mut(me).unwrap().state.health = half;
        w.step(&[cast(0, 1, 1, 0, (2000.0, 1000.0))]);
        let ev = run_until_quiet(&mut w, 40);
        let dealt: f32 = ev
            .iter()
            .map(|e| match e {
                SimEvent::Damage { source, target, amount, absorbed, .. } if (*source, *target) == (me, them) => {
                    amount + absorbed
                }
                _ => 0.0,
            })
            .sum();
        let healed: f32 = ev
            .iter()
            .map(|e| match e {
                SimEvent::Healed { unit, amount, .. } if *unit == me => *amount,
                _ => 0.0,
            })
            .sum();
        assert!(dealt > 0.0);
        assert!((healed - augments::SPELL_VAMP * dealt).abs() < 1e-2, "{healed} of {dealt}");
        let u = w.unit(me).unwrap();
        assert_eq!(u.state.progress.stacks, 1);
        assert!((u.stats.ability_power - ap - 1.0).abs() < 1e-3, "{ap} → {}", u.stats.ability_power);
    }

    /// Thorns returns a share of a champion's attack damage as magic damage.
    #[test]
    fn thorns_reflect_attacks() {
        let (mut w, me, them) = augmented([0; 4], classic::ember(), Vec2::new(1400.0, 1000.0));
        w.unit_mut(them).unwrap().state.progress.augments = [46, 0, 0, 0];
        w.step(&[attack(0, 1, 1, them)]);
        let ev = run_until_quiet(&mut w, 60);
        let hit = ev
            .iter()
            .find_map(|e| match e {
                SimEvent::Damage { source, target, amount, absorbed, .. } if (*source, *target) == (me, them) => {
                    Some(amount + absorbed)
                }
                _ => None,
            })
            .expect("the attack lands");
        let back = ev
            .iter()
            .find_map(|e| match e {
                SimEvent::Damage { source, target, kind: DamageKind::Magic, amount, .. }
                    if (*source, *target) == (them, me) =>
                {
                    Some(*amount)
                }
                _ => None,
            })
            .expect("thorns");
        let mr = w.unit(me).unwrap().stats.magic_resist;
        assert!((back - augments::THORNS * hit * crate::combat::resist_multiplier(mr)).abs() < 1e-2, "{back} of {hit}");
    }

    /// Takedowns count toward Champion of Chaos (its reward lands at eight) and Reset refreshes
    /// Q, W and E.
    #[test]
    fn takedowns_reset_cooldowns_and_complete_chaos() {
        let (mut w, me, them) = augmented([45, 55, 0, 0], classic::ember(), Vec2::new(1400.0, 1000.0));
        w.step(&[]);
        let before = w.unit(me).unwrap().stats;
        {
            let u = w.unit_mut(me).unwrap();
            u.state.cooldowns = [SimTime(u64::MAX / 4); SLOTS];
            u.state.progress.takedowns = augments::CHAOS_TAKEDOWNS - 1;
        }
        w.unit_mut(them).unwrap().state.health = 1.0;
        w.step(&[attack(0, 1, 2, them)]);
        let ev = run_until_quiet(&mut w, 60);
        assert!(ev.iter().any(|e| matches!(e, SimEvent::Died { unit, .. } if *unit == them)));
        w.step(&[]);
        let u = w.unit(me).unwrap();
        assert_eq!(u.state.progress.takedowns, augments::CHAOS_TAKEDOWNS);
        assert!(u.state.cooldowns[..3].iter().all(|c| *c <= SimTime::end_of(w.tick())), "Q, W and E are ready");
        assert_eq!(u.state.cooldowns[3], SimTime(u64::MAX / 4), "R is not");
        assert!((u.stats.attack_damage - before.attack_damage - augments::CHAOS_REWARD.attack_damage).abs() < 1e-2);
        assert!((u.stats.max_health - before.max_health - augments::CHAOS_REWARD.health).abs() < 1.0);
    }

    /// M3 slice 3: Titan and Pebble change the hitbox the sim judges hits against, along with
    /// the stats; collision with walls and units keeps the champion size.
    #[test]
    fn titan_and_pebble_change_hitboxes_honestly() {
        let (mut w, titan, pebble) = augmented([27, 0, 0, 0], classic::bastion(), Vec2::new(3000.0, 3000.0));
        w.unit_mut(pebble).unwrap().state.progress.augments = [28, 0, 0, 0];
        let plain =
            items::champion_stats(classic::bastion().def(), &(11, [0; INVENTORY], [0; 4], augments::Growth::NONE)).0;
        w.step(&[]);
        let (t, p) = (w.unit(titan).unwrap(), w.unit(pebble).unwrap());
        assert_eq!(t.gameplay_radius, CHAMPION_GAMEPLAY_RADIUS * augments::TITAN_SCALE);
        assert_eq!(p.gameplay_radius, CHAMPION_GAMEPLAY_RADIUS * augments::PEBBLE_SCALE);
        assert_eq!((t.collision_radius, p.collision_radius), (CHAMPION_COLLISION_RADIUS, CHAMPION_COLLISION_RADIUS));
        assert!((t.stats.max_health - plain.max_health * 1.3).abs() < 1e-2);
        assert!(p.stats.move_speed > plain.move_speed);

        // 110 u beside the center: past a normal hitbox (65 + 35), into a Titan's (97.5 + 35).
        assert_eq!(lance_past(110.0, [0; 4], [0; 4]), 0.0);
        assert!(lance_past(110.0, [27, 0, 0, 0], [0; 4]) > 0.0);
        // 80 u beside: into a normal hitbox, past a Pebble's (39 + 35).
        assert!(lance_past(80.0, [0; 4], [0; 4]) > 0.0);
        assert_eq!(lance_past(80.0, [28, 0, 0, 0], [0; 4]), 0.0);
        // A Pebble hits larger targets 20% harder.
        let (normal, pebble) = (lance_past(0.0, [0; 4], [0; 4]), lance_past(0.0, [0; 4], [28, 0, 0, 0]));
        assert!((pebble / normal - augments::PEBBLE_AMP).abs() < 1e-4, "{normal} → {pebble}");
    }

    /// Unstable Experiment rolls huge or tiny when picked and again at every respawn, from the
    /// champion's seed and the respawn instant (so prediction rolls the same).
    #[test]
    fn unstable_experiment_rerolls_at_each_respawn() {
        let (mut w, me, _) = augmented([0; 4], classic::rook(), Vec2::new(3000.0, 3000.0));
        {
            let p = &mut w.unit_mut(me).unwrap().state.progress;
            p.drafted = 1;
            p.offer = [29, 0, 0];
        }
        w.step(&[Command {
            player: PlayerId(0),
            seq: 1,
            tick: Tick(1),
            sub: SubTick::START,
            kind: CommandKind::PickAugment(0),
        }]);
        w.step(&[]);
        let mut forms = std::collections::BTreeSet::new();
        for _ in 0..12 {
            let u = w.unit(me).unwrap();
            let expected = if u.state.progress.unstable_tiny { augments::PEBBLE_SCALE } else { augments::TITAN_SCALE };
            assert_eq!(u.gameplay_radius, CHAMPION_GAMEPLAY_RADIUS * expected);
            forms.insert(u.state.progress.unstable_tiny);
            // Die and come back at the start of the next tick.
            let at = SimTime::end_of(w.tick());
            let u = w.unit_mut(me).unwrap();
            u.state.respawn_at = Some(at);
            let seed = u.state.progress.augment_seed;
            w.step(&[]);
            assert_eq!(w.unit(me).unwrap().state.progress.unstable_tiny, augments::unstable_roll(seed, at.0));
        }
        assert_eq!(forms.len(), 2, "both forms come up");
    }

    /// M2 slice 2: abilities must be learned; ranks are gated by level (R at 6 / 11 / 16) and
    /// raise damage and cut cooldowns.
    #[test]
    fn abilities_are_learned_with_points_and_gated_by_level() {
        let mut w = ranked_world();
        let me = w.spawn_champion(PlayerId(0), Team::Blue, classic::ember(), Vec2::new(1000.0, 1000.0));
        assert_eq!(w.unit(me).unwrap().state.progress.points, 3, "ARAM starts at level 3");
        w.step(&[cast(0, 1, 1, 0, (2000.0, 1000.0))]);
        assert!(w.take_events().is_empty(), "Q not learned yet");
        w.step(&[level_up(0, 2, 2, 3)]); // R at level 3: refused
        w.step(&[level_up(0, 3, 3, 0), level_up(0, 4, 3, 0)]); // Q to 2 (level 3 allows 2)
        w.step(&[level_up(0, 5, 4, 0)]); // Q to 3: refused at level 3
        let p = w.unit(me).unwrap().state.progress;
        assert_eq!((p.ranks, p.points), ([2, 0, 0, 0], 1));
        w.step(&[cast(0, 6, 5, 0, (2000.0, 1000.0))]);
        let ev = w.take_events();
        assert!(matches!(ev[0], SimEvent::CastStarted { slot: 0, .. }));
        let q = classic::ember().def().abilities[0];
        assert_eq!(w.unit(me).unwrap().state.cooldowns[0], SimTime::at(Tick(5), SubTick::START).plus(q.cooldown_at(2)));
    }

    fn shop(player: u8, seq: u32, tick: u32, kind: CommandKind) -> Command {
        Command { player: PlayerId(player), seq, tick: Tick(tick), sub: SubTick::START, kind }
    }

    /// Stat Anvils (Mayhem): from level 9, 750 gold in the fountain buys three stat choices of
    /// a rolled tier; the kept one adds to the champion's stats for the match. Plain ARAM has
    /// none.
    #[test]
    fn stat_anvils_buy_stats_late_in_mayhem() {
        let fountain = bridge_point(Vec2::new(400.0, 1500.0));
        let mut aram = ranked_world();
        aram.set_map(MapId::Bridge.shared());
        let plain = aram.spawn_champion(PlayerId(0), Team::Blue, classic::vesper(), fountain);
        aram.unit_mut(plain).unwrap().state.progress.level = 12;
        aram.step(&[shop(0, 1, 1, CommandKind::BuyAnvil)]);
        assert_eq!(aram.unit(plain).unwrap().state.progress.anvils, 0, "no anvils in plain ARAM");

        let mut w = World::new(9);
        w.set_rules(Rules::MAYHEM);
        w.set_map(MapId::Bridge.shared());
        let me = w.spawn_champion(PlayerId(0), Team::Blue, classic::vesper(), fountain);
        w.unit_mut(me).unwrap().state.progress.drafted = augments::SLOTS as u8; // no drafts
        w.step(&[shop(0, 1, 1, CommandKind::BuyAnvil)]);
        assert_eq!(w.unit(me).unwrap().state.progress.anvils, 0, "not before level 9");
        w.unit_mut(me).unwrap().state.progress.level = 9;
        let gold = w.unit(me).unwrap().state.progress.gold;
        w.step(&[shop(0, 2, 2, CommandKind::BuyAnvil)]);
        let p = w.unit(me).unwrap().state.progress;
        assert_eq!(p.anvils, 1);
        assert!(p.gold < gold - crate::anvils::COST + 1.0);
        let (tier, stat) = crate::anvils::unpack(p.anvil_offer[1]).unwrap();
        let before = w.unit(me).unwrap().stats;
        w.step(&[shop(0, 3, 3, CommandKind::PickAnvil(1))]);
        w.step(&[]);
        let u = w.unit(me).unwrap();
        assert_eq!(u.state.progress.anvil_offer, [0; crate::anvils::CHOICES]);
        let units = crate::anvils::TIER_UNITS[tier as usize];
        let i = crate::anvils::STATS.iter().position(|s| *s == stat).unwrap();
        assert_eq!(u.state.progress.anvil[i], units);
        assert_ne!(u.stats, before, "the kept stat counts");
    }

    /// Consumables (keys 1–6): potions stack in one slot and heal 120 over 15 s each, used up;
    /// the flask heals 100 over 12 s, twice, keeps its slot and refills at the fountain. Undo
    /// gives a stack back whole.
    #[test]
    fn potions_stack_heal_over_time_and_the_flask_refills() {
        use crate::items::*;
        let mut w = ranked_world();
        w.set_map(MapId::Bridge.shared());
        let fountain = bridge_point(Vec2::new(400.0, 1500.0));
        let me = w.spawn_champion(PlayerId(0), Team::Blue, classic::vesper(), fountain);
        w.step(&[shop(0, 1, 1, CommandKind::Buy(HEALTH_POTION)), shop(0, 2, 1, CommandKind::Buy(HEALTH_POTION))]);
        w.step(&[shop(0, 3, 2, CommandKind::Buy(REFILLABLE_FLASK)), shop(0, 4, 2, CommandKind::Buy(REFILLABLE_FLASK))]);
        let p = w.unit(me).unwrap().state.progress;
        assert_eq!((p.items[0], p.charges[0]), (HEALTH_POTION, 2), "two potions, one slot");
        assert_eq!((p.items[1], p.charges[1]), (REFILLABLE_FLASK, 2), "one flask, full");
        assert_eq!(p.items[2], 0, "a second flask isn't sold");
        // Out in the lane and hurt: drink a potion. A twin who doesn't drink shows what the
        // potion added on top of health regeneration.
        let lane = bridge_point(Vec2::new(4000.0, 1500.0));
        let twin =
            w.spawn_champion(PlayerId(1), Team::Blue, classic::vesper(), bridge_point(Vec2::new(4000.0, 1700.0)));
        for (id, pos) in [(me, lane), (twin, bridge_point(Vec2::new(4000.0, 1700.0)))] {
            let u = w.unit_mut(id).unwrap();
            u.state.pos = pos;
            u.state.health = 200.0;
        }
        let k = w.tick().0 + 1;
        w.step(&[shop(0, 5, k, CommandKind::UseItem(0))]);
        for _ in 0..(crate::time::TICK_HZ * 16) {
            w.step(&[]);
        }
        let u = w.unit(me).unwrap();
        let healed = u.state.health - w.unit(twin).unwrap().state.health;
        assert!((healed - 120.0).abs() < 0.01, "120 over 15 s: {healed}");
        assert_eq!((u.state.progress.items[0], u.state.progress.charges[0]), (HEALTH_POTION, 1));
        // The flask twice, then empty, then refilled at the fountain.
        let k = w.tick().0 + 1;
        w.step(&[shop(0, 6, k, CommandKind::UseItem(1)), shop(0, 7, k, CommandKind::UseItem(1))]);
        let p = w.unit(me).unwrap().state.progress;
        assert_eq!((p.items[1], p.charges[1]), (REFILLABLE_FLASK, 0), "an empty flask keeps its slot");
        w.unit_mut(me).unwrap().state.pos = fountain;
        w.step(&[]);
        assert_eq!(w.unit(me).unwrap().state.progress.charges[1], 2);
        // The last potion: used up, the slot frees.
        let k = w.tick().0 + 1;
        w.step(&[shop(0, 8, k, CommandKind::UseItem(0))]);
        assert_eq!(w.unit(me).unwrap().state.progress.items[0], 0);
    }

    /// The shop's one-click purchase of an item whose parts we hold deeper down (18 §2.1): the
    /// steps, sent together, take exactly the price it showed, and undoing them all gives
    /// everything back.
    #[test]
    fn a_purchase_through_a_part_costs_what_the_shop_showed() {
        use crate::items::*;
        let mut w = ranked_world();
        w.set_map(MapId::Bridge.shared());
        let me = w.spawn_champion(PlayerId(0), Team::Blue, ChampionId::Vesper, bridge_point(Vec2::new(400.0, 1500.0)));
        w.unit_mut(me).unwrap().state.progress.gold = 5000.0;
        w.step(&[shop(0, 1, 1, CommandKind::Buy(LONG_KNIFE))]);
        let before = w.unit(me).unwrap().state.progress;
        let price = crate::shopping::remaining(DUSKFANG, &before.items);
        let steps = crate::shopping::purchases(DUSKFANG, &before.items);
        assert_eq!(steps, [WHETTED_KRIS, DUSKFANG]);
        w.step(&[shop(0, 2, 2, CommandKind::Buy(steps[0])), shop(0, 3, 2, CommandKind::Buy(steps[1]))]);
        let p = w.unit(me).unwrap().state.progress;
        assert_eq!(p.items, [DUSKFANG, 0, 0, 0, 0, 0]);
        assert!((p.gold - (before.gold + 4.0 * TICK_DT - price)).abs() < 1e-2, "{} for {price}", before.gold - p.gold);
        w.step(&[shop(0, 4, 3, CommandKind::Undo), shop(0, 5, 3, CommandKind::Undo)]);
        let q = w.unit(me).unwrap().state.progress;
        assert_eq!(q.items, before.items);
        assert!((q.gold - (before.gold + 2.0 * 4.0 * TICK_DT)).abs() < 1e-2);
    }

    /// M2 slice 3: buying only in the own fountain or while dead; recipes consume components
    /// and cost the difference; selling refunds 70%; stats follow the next tick.
    #[test]
    fn shopping_follows_the_fountain_rule_and_recipes() {
        use crate::items::*;
        let mut w = ranked_world();
        w.set_map(MapId::Bridge.shared());
        let me = w.spawn_champion(PlayerId(0), Team::Blue, classic::vesper(), bridge_point(Vec2::new(400.0, 1500.0)));
        let ad = w.unit(me).unwrap().stats.attack_damage;
        w.step(&[shop(0, 1, 1, CommandKind::Buy(LONG_KNIFE))]);
        w.step(&[]);
        let u = w.unit(me).unwrap();
        assert_eq!(u.stats.attack_damage, ad + 10.0);
        assert!((u.state.progress.gold - (1400.0 + 2.0 * 4.0 * TICK_DT - 350.0)).abs() < 1e-3);
        let gold = u.state.progress.gold;
        w.step(&[shop(0, 2, 3, CommandKind::Buy(LEECH_FANG)), shop(0, 3, 3, CommandKind::Buy(GRAND_GRIMOIRE))]);
        let p = w.unit(me).unwrap().state.progress;
        assert_eq!(p.items, [LEECH_FANG, 0, 0, 0, 0, 0], "the knife went into the fang; no gold for the grimoire");
        assert!((p.gold - (gold + 4.0 * TICK_DT - 550.0)).abs() < 1e-3);
        // Out of the fountain: no shopping. Dead: shopping again.
        w.unit_mut(me).unwrap().state.pos = bridge_point(Vec2::new(3000.0, 1500.0));
        w.step(&[shop(0, 4, 4, CommandKind::Sell(0)), shop(0, 5, 4, CommandKind::Buy(BOOTS))]);
        assert_eq!(w.unit(me).unwrap().state.progress.items, [LEECH_FANG, 0, 0, 0, 0, 0]);
        w.unit_mut(me).unwrap().state.respawn_at = Some(SimTime::end_of(Tick(200)));
        let gold = w.unit(me).unwrap().state.progress.gold;
        w.step(&[shop(0, 6, 5, CommandKind::Sell(0)), shop(0, 7, 5, CommandKind::Buy(BOOTS))]);
        w.step(&[shop(0, 8, 6, CommandKind::Buy(SAGE_BOOTS)), shop(0, 9, 6, CommandKind::Buy(BOOTS))]);
        let p = w.unit(me).unwrap().state.progress;
        assert_eq!(p.items, [SAGE_BOOTS, 0, 0, 0, 0, 0], "boots upgrade; a second pair is refused");
        let expect = gold + 2.0 * 4.0 * TICK_DT + 900.0 * SELL_REFUND - 300.0 - 650.0;
        assert!((p.gold - expect).abs() < 1e-3, "{} vs {expect}", p.gold);
        // Undo walks the trades back (boots upgrade, boots, the sale), not the refused ones.
        assert_eq!(p.undo_len, 3);
        w.step(&[shop(0, 10, 7, CommandKind::Undo), shop(0, 11, 7, CommandKind::Undo)]);
        let q = w.unit(me).unwrap().state.progress;
        assert_eq!(q.items, [0; INVENTORY]);
        assert!((q.gold - (p.gold + 4.0 * TICK_DT + 950.0)).abs() < 1e-3);
        w.step(&[shop(0, 12, 8, CommandKind::Undo), shop(0, 13, 8, CommandKind::Undo)]);
        let q = w.unit(me).unwrap().state.progress;
        assert_eq!((q.items, q.undo_len), ([LEECH_FANG, 0, 0, 0, 0, 0], 0), "the sale undone; nothing more");
        // Beside the shop, off the fountain, trading works too; a few steps on, it doesn't. Only at
        // our own.
        let shop_at = w.map.layout.shops[0].unwrap();
        let (fountain, r) = w.map.layout.fountains[0].unwrap();
        let away = (shop_at - fountain) * (1.0 / shop_at.distance(fountain));
        let side = Vec2::new(-away.y, away.x);
        let beside = shop_at + side * (SHOP_REACH - 5.0);
        assert!(beside.distance(fountain) > r, "off the fountain");
        let can = |w: &World| can_shop(w.unit(me).unwrap(), &w.map, &w.rules);
        let back = w.unit(me).unwrap().state;
        w.unit_mut(me).unwrap().state.respawn_at = None;
        w.unit_mut(me).unwrap().state.pos = beside;
        assert!(can(&w));
        w.unit_mut(me).unwrap().state.pos = shop_at + side * (SHOP_REACH + 5.0);
        assert!(!can(&w));
        w.unit_mut(me).unwrap().state.pos = w.map.layout.shops[1].unwrap();
        assert!(!can(&w), "the enemy's shop sells us nothing");
        w.unit_mut(me).unwrap().state = back;
        // Trades are final once the shop closes.
        w.step(&[shop(0, 14, 9, CommandKind::Sell(0))]);
        assert_eq!(w.unit(me).unwrap().state.progress.undo_len, 1);
        w.unit_mut(me).unwrap().state.respawn_at = None;
        w.step(&[]);
        w.step(&[shop(0, 15, 11, CommandKind::Undo)]);
        let q = w.unit(me).unwrap().state.progress;
        assert_eq!((q.items, q.undo_len), ([0; INVENTORY], 0));
        // Not ranked: no shop at all.
        let mut sandbox = World::new(3);
        let me = sandbox.spawn_champion(PlayerId(0), Team::Blue, classic::vesper(), Vec2::new(400.0, 1500.0));
        sandbox.unit_mut(me).unwrap().state.progress.gold = 5000.0;
        sandbox.step(&[shop(0, 1, 1, CommandKind::Buy(LONG_KNIFE))]);
        assert_eq!(sandbox.unit(me).unwrap().state.progress.items, [0; INVENTORY]);
    }

    /// Items rearrange anywhere (out of the fountain too), charges with them, and a later undo
    /// keeps the new arrangement.
    #[test]
    fn items_swap_slots_and_undo_keeps_the_order() {
        use crate::items::*;
        let mut w = ranked_world();
        w.set_map(MapId::Bridge.shared());
        let me = w.spawn_champion(PlayerId(0), Team::Blue, classic::vesper(), bridge_point(Vec2::new(400.0, 1500.0)));
        w.step(&[shop(0, 1, 1, CommandKind::Buy(LONG_KNIFE)), shop(0, 2, 1, CommandKind::Buy(HEALTH_POTION))]);
        let p = w.unit(me).unwrap().state.progress;
        assert_eq!((p.items, p.charges), ([LONG_KNIFE, HEALTH_POTION, 0, 0, 0, 0], [0, 1, 0, 0, 0, 0]));
        w.step(&[shop(0, 3, 2, CommandKind::SwapItems { a: 1, b: 4 })]);
        let p = w.unit(me).unwrap().state.progress;
        assert_eq!((p.items, p.charges), ([LONG_KNIFE, 0, 0, 0, HEALTH_POTION, 0], [0, 0, 0, 0, 1, 0]));
        // Undoing the potion takes it from its new slot; the knife stays put.
        w.step(&[shop(0, 4, 3, CommandKind::Undo)]);
        assert_eq!(w.unit(me).unwrap().state.progress.items, [LONG_KNIFE, 0, 0, 0, 0, 0]);
        // Out of the fountain too; bad slots do nothing.
        w.unit_mut(me).unwrap().state.pos = bridge_point(Vec2::new(3000.0, 1500.0));
        w.step(&[
            shop(0, 5, 4, CommandKind::SwapItems { a: 0, b: 5 }),
            shop(0, 6, 4, CommandKind::SwapItems { a: 5, b: 9 }),
        ]);
        assert_eq!(w.unit(me).unwrap().state.progress.items, [0, 0, 0, 0, 0, LONG_KNIFE]);
    }

    /// Item stats and passives change combat numbers exactly (02 §5, §7, §8, §10): flat AD,
    /// attack speed into the attack period, life steal, on-hit magic, ability haste, Rally.
    #[test]
    fn items_change_combat_numbers_exactly() {
        use crate::items::*;
        let mut w = World::new(1);
        let me = w.spawn_champion(PlayerId(0), Team::Blue, classic::vesper(), Vec2::new(1000.0, 1000.0));
        let enemy = w.spawn_champion(PlayerId(1), Team::Red, classic::ember(), Vec2::new(1500.0, 1000.0));
        {
            let u = w.unit_mut(me).unwrap();
            u.state.progress.items = [LEECH_FANG, QUICK_DAGGER, ARC_TEMPEST, 0, 0, 0];
            u.state.health = 300.0;
        }
        w.step(&[]);
        let u = w.unit(me).unwrap();
        assert_eq!(u.stats.attack_damage, 61.0 + 15.0);
        assert_eq!(u.stats.ability_power, 70.0);
        let spec = u.attack.unwrap();
        assert!((spec.attack_speed - 0.8 * (1.0 + 0.12 + 0.40)).abs() < 1e-6);
        assert_eq!(spec.period(), SimDuration((1920.0f32 / spec.attack_speed).round() as u64));
        w.step(&[attack(0, 1, 2, enemy)]);
        let ev = run_until_quiet(&mut w, 120);
        let hits: Vec<(DamageKind, f32)> = ev
            .iter()
            .filter_map(|e| match e {
                SimEvent::Damage { target, kind, amount, .. } if *target == enemy => Some((*kind, *amount)),
                _ => None,
            })
            .collect();
        let physical = 76.0 * 100.0 / 122.0;
        let magic = (20.0 + 0.25 * 70.0) * 100.0 / 130.0;
        assert!(hits.len() >= 6, "{hits:?}");
        for pair in hits.chunks(2) {
            assert_eq!(pair[0].0, DamageKind::Physical);
            assert!((pair[0].1 - physical).abs() < 1e-3, "{pair:?}");
            assert_eq!(pair[1].0, DamageKind::Magic);
            assert!((pair[1].1 - magic).abs() < 1e-3, "{pair:?}");
        }
        let heals: Vec<f32> = ev
            .iter()
            .filter_map(|e| match e {
                SimEvent::Healed { unit, amount, .. } if *unit == me => Some(*amount),
                _ => None,
            })
            .collect();
        assert_eq!(heals.len(), hits.len() / 2);
        assert!(heals.iter().all(|h| (h - 0.07 * physical).abs() < 1e-3), "life steal on the attack: {heals:?}");

        // Haste: Ember's Q with a Focus Charm (10 haste) recharges in 100/110 of the time.
        let mut w = World::new(1);
        let ember = w.spawn_champion(PlayerId(0), Team::Blue, classic::ember(), Vec2::new(1000.0, 1000.0));
        w.unit_mut(ember).unwrap().state.progress.items[0] = FOCUS_CHARM;
        w.step(&[]);
        w.step(&[cast(0, 1, 2, 0, (2000.0, 1000.0))]);
        let q = classic::ember().def().abilities[0].cooldown_at(1);
        let expect = SimDuration((q.0 as f64 * 100.0 / 110.0).round() as u64);
        assert_eq!(w.unit(ember).unwrap().state.cooldowns[0], SimTime::at(Tick(2), SubTick::START).plus(expect));

        // Rally: dropping under 30% grants 150 + 60% of the 400 bonus health as a shield once,
        // then it is on cooldown.
        let mut w = World::new(1);
        let me = w.spawn_champion(PlayerId(0), Team::Blue, classic::vesper(), Vec2::new(1000.0, 1000.0));
        w.spawn_champion(PlayerId(1), Team::Red, classic::vesper(), Vec2::new(1500.0, 1000.0));
        w.unit_mut(me).unwrap().state.progress.items[0] = LIONHEART_TALISMAN;
        w.step(&[]);
        let max = w.unit(me).unwrap().stats.max_health;
        assert_eq!(max, 620.0 + 400.0);
        w.unit_mut(me).unwrap().state.health = 0.3 * max + 20.0;
        w.step(&[attack(1, 1, 2, me)]);
        let ev = run_until_quiet(&mut w, 150);
        let shields: Vec<&SimEvent> = ev.iter().filter(|e| matches!(e, SimEvent::Shielded { .. })).collect();
        assert_eq!(shields.len(), 1, "{shields:?}");
        assert!(matches!(shields[0], SimEvent::Shielded { unit, amount, .. } if *unit == me && *amount == 390.0));
    }

    #[test]
    fn last_hits_pay_gold_and_nearby_champions_share_experience() {
        let mut w = ranked_world();
        let a = w.spawn_champion(PlayerId(0), Team::Blue, classic::vesper(), Vec2::new(1000.0, 1000.0));
        let b = w.spawn_champion(PlayerId(1), Team::Blue, classic::ember(), Vec2::new(1000.0, 1300.0));
        let far = w.spawn_champion(PlayerId(2), Team::Blue, classic::ember(), Vec2::new(5000.0, 5000.0));
        let minion = w.spawn_minion(MinionKind::Caster, Team::Red, Vec2::new(1500.0, 1000.0), None);
        w.step(&[attack(0, 1, 1, minion)]);
        let ev = run_until_quiet(&mut w, 200);
        let reward = |id| {
            ev.iter()
                .filter_map(|e| match e {
                    SimEvent::Reward { unit, gold, xp, .. } if *unit == id => Some((*gold, *xp)),
                    _ => None,
                })
                .fold((0.0, 0), |(g, x), (dg, dx)| (g + dg, x + dx))
        };
        assert_eq!(reward(a), (14.0, lane::shared_xp(30, 2)), "last hit: 14 gold, half of 30 xp +15%");
        assert_eq!(reward(b), (0.0, lane::shared_xp(30, 2)));
        assert_eq!(reward(far), (0.0, 0), "too far to share");
        let gold = w.unit(a).unwrap().state.progress.gold;
        assert!((gold - (1400.0 + 14.0 + 4.0 * 201.0 / 30.0)).abs() < 0.05, "start + last hit + passive: {gold}");
    }

    #[test]
    fn experience_levels_champions_up_and_stats_grow() {
        let mut p = Rules::ARAM.progress();
        gain_xp(&mut p, xp_to_next(3) + 10);
        assert_eq!((p.level, p.xp, p.points), (4, 10, 4));
        let mut w = ranked_world();
        let me = w.spawn_champion(PlayerId(0), Team::Blue, classic::vesper(), Vec2::new(1000.0, 1000.0));
        let before = w.unit(me).unwrap().clone();
        w.unit_mut(me).unwrap().state.progress.level = 10;
        w.step(&[]);
        let after = w.unit(me).unwrap();
        assert_eq!(after.stats, VESPER_STATS_AT_10());
        assert!(
            (after.state.health - before.state.health - (after.stats.max_health - before.stats.max_health)).abs() < 1.0
        );
    }

    #[allow(non_snake_case)]
    fn VESPER_STATS_AT_10() -> crate::champion::Stats {
        classic::vesper().def().stats_at(10)
    }

    #[test]
    fn champion_kills_pay_bounty_and_assists() {
        let mut w = ranked_world();
        let a = w.spawn_champion(PlayerId(0), Team::Blue, classic::vesper(), Vec2::new(1000.0, 1000.0));
        let b = w.spawn_champion(PlayerId(1), Team::Blue, classic::vesper(), Vec2::new(1000.0, 1300.0));
        let victim = w.spawn_champion(PlayerId(2), Team::Red, classic::ember(), Vec2::new(1500.0, 1150.0));
        w.unit_mut(victim).unwrap().state.health = 150.0;
        w.step(&[attack(0, 1, 1, victim), attack(1, 2, 1, victim)]);
        let ev = run_until_quiet(&mut w, 90);
        let died = ev.iter().find_map(|e| match e {
            SimEvent::Died { unit, killer, .. } if *unit == victim => Some(*killer),
            _ => None,
        });
        let killer = died.expect("victim dies");
        let assister = if killer == a { b } else { a };
        let gold_of = |id| {
            ev.iter()
                .filter_map(|e| match e {
                    SimEvent::Reward { unit, gold, .. } if *unit == id => Some(*gold),
                    _ => None,
                })
                .sum::<f32>()
        };
        assert_eq!(gold_of(killer), lane::KILL_GOLD);
        assert_eq!(gold_of(assister), lane::KILL_GOLD * 0.5);
        assert_eq!(w.unit(killer).unwrap().state.progress.streak, 1);
        assert_eq!(w.unit(victim).unwrap().state.progress.streak, -1);
        // The scoreboard: a kill, an assist, a death.
        let score = |id: UnitId| {
            let p = w.unit(id).unwrap().state.progress;
            (p.kills, p.deaths, p.assists)
        };
        assert_eq!(score(killer), (1, 0, 0));
        assert_eq!(score(assister), (0, 0, 1));
        assert_eq!(score(victim), (0, 1, 0));
        assert_eq!(lane::bounty(4), 450.0);
        assert_eq!(lane::bounty(-3), 220.0);
    }

    fn crossroads_world() -> World {
        let mut w = World::new(5);
        w.set_map(MapId::Crossroads.shared());
        w.set_rules(Rules::CLASSIC);
        w
    }

    /// Recall (01 §12): 8 s and the champion is in its fountain; moving or being hit first
    /// cancels it.
    #[test]
    fn recall_channels_home_unless_cancelled() {
        let mut w = crossroads_world();
        let mid = crate::map::crossroads_point(7000.0, 7000.0);
        let home = w.map().layout.champion_spawn[Team::Blue as usize];
        let a = w.spawn_champion(PlayerId(0), Team::Blue, classic::vesper(), mid);
        let b = w.spawn_champion(PlayerId(2), Team::Blue, classic::vesper(), mid + Vec2::new(0.0, 300.0));
        let c = w.spawn_champion(PlayerId(4), Team::Blue, classic::vesper(), mid + Vec2::new(300.0, 0.0));
        w.step(&[
            shop(0, 1, 1, CommandKind::Recall),
            shop(2, 1, 1, CommandKind::Recall),
            shop(4, 1, 1, CommandKind::Recall),
        ]);
        assert!(w.unit(a).unwrap().state.recalling());
        // B walks off after 2 s; C is shot by an enemy that shows up.
        let enemy = w.spawn_champion(PlayerId(1), Team::Red, classic::vesper(), mid + Vec2::new(600.0, 0.0));
        let k = w.tick().0 + 60;
        let mut blinked = false;
        for _ in 0..(crate::time::TICK_HZ * 9) {
            let t = w.tick().0 + 1;
            let cmds =
                if t == k { vec![cmd(2, 2, t, 0, (mid.x, mid.y + 900.0)), attack(1, 1, t, c)] } else { Vec::new() };
            w.step(&cmds);
            blinked |= w
                .take_events()
                .iter()
                .any(|e| matches!(e, SimEvent::Blinked { unit, to, .. } if *unit == a && *to == home));
        }
        assert!(blinked && w.unit(a).unwrap().state.pos == home, "A recalled home");
        for id in [b, c] {
            let st = w.unit(id).unwrap().state;
            assert!(!st.recalling() && st.pos.distance(home) > 3000.0, "{id:?} was cancelled");
        }
        assert!(w.unit(enemy).is_some());
    }

    /// Plating (01 §3): Crossroads' outer turrets start with 5 plates; each 20% of health lost
    /// breaks one and pays 125 gold to the enemy champions near it; they fall at 14:00. Backdoor
    /// protection: a third of champions' damage while none of their minions are near.
    #[test]
    fn outer_turrets_shed_plates_for_gold_and_have_backdoor_protection() {
        let mut w = crossroads_world();
        w.start_match();
        let outer = |w: &World| {
            w.units()
                .iter()
                .find(|u| u.kind == UnitKind::Turret && u.team == Team::Blue && u.tier == 1 && u.lane == 0)
                .map(|u| (u.id, u.state.pos))
                .unwrap()
        };
        let (turret, pos) = outer(&w);
        let plated: Vec<u8> = w.units().iter().filter(|u| u.kind == UnitKind::Turret).map(|u| u.plates).collect();
        assert_eq!(plated.iter().filter(|&&p| p == lane::PLATES).count(), 6, "the six outer turrets: {plated:?}");
        assert_eq!(plated.iter().filter(|&&p| p == 0).count(), plated.len() - 6);
        // A red champion hits it, just above 80% health, with no minions around.
        let red = w.spawn_champion(PlayerId(1), Team::Red, classic::vesper(), pos + Vec2::new(0.0, -450.0));
        {
            let t = w.unit_mut(turret).unwrap();
            t.attack = None;
            t.state.health = t.stats.max_health * 0.8 + 5.0;
        }
        let k = w.tick().0 + 1;
        w.step(&[attack(1, 1, k, turret)]);
        assert!((w.unit(turret).unwrap().champion_damage_taken - lane::BACKDOOR_DAMAGE).abs() < 1e-6, "backdoor");
        let ev = run_until_quiet(&mut w, 45);
        let broken: u8 = ev
            .iter()
            .filter_map(|e| match e {
                SimEvent::PlatesBroken { unit, count, .. } if *unit == turret => Some(*count),
                _ => None,
            })
            .sum();
        let gold: f32 = ev
            .iter()
            .filter_map(|e| match e {
                SimEvent::Reward { unit, gold, .. } if *unit == red => Some(*gold),
                _ => None,
            })
            .sum();
        assert_eq!((broken, w.unit(turret).unwrap().plates, gold), (1, 4, lane::PLATE_GOLD));
        // A red minion near the turret lifts the protection.
        w.spawn_minion(MinionKind::Melee, Team::Red, pos + Vec2::new(300.0, 0.0), None);
        w.step(&[]);
        assert_eq!(w.unit(turret).unwrap().champion_damage_taken, 1.0);
        // 14:00: the plates fall off, health unchanged.
        let health = w.unit(turret).unwrap().state.health;
        lane::update_plating(&mut w.units, lane::PLATING_FALLS_S);
        assert_eq!((w.unit(turret).unwrap().plates, w.unit(turret).unwrap().state.health), (0, health));
        assert_eq!(lane::plates_left(1.0, 5000.0), 1, "the last plate goes with the turret");
        assert_eq!(lane::plates_left(0.0, 5000.0), 0);
    }

    /// The jungle (01 §7): camps spawn at 1:30; hitting one monster turns its whole camp on
    /// the attacker; Claim (in F) finishes a monster with true damage; the killer takes the gold,
    /// experience and a buff camp's buff (Insight: +20 ability haste); the camp comes back later.
    #[test]
    fn jungle_camps_fight_back_pay_and_respawn() {
        use crate::ability::SPELL_CLAIM;
        use crate::jungle::{CampKind, MonsterKind};
        let mut w = crossroads_world();
        w.start_match();
        assert!(w.game.camps.iter().all(|&t| t == w.game.started_at.plus(crate::jungle::FIRST_SPAWN)));
        w.game.camps.iter_mut().for_each(|t| *t = SimTime(1));
        w.step(&[]);
        w.step(&[]);
        let monsters = |w: &World| w.units().iter().filter(|u| u.kind == UnitKind::Monster && u.state.alive()).count();
        assert_eq!(monsters(&w), 24, "every camp's monsters");
        let layout = w.map().layout.clone();
        let warden = layout.camps.iter().position(|c| c.kind == CampKind::Warden).unwrap();
        let camp = layout.camps[warden];
        let me = w.spawn_champion(PlayerId(0), Team::Blue, classic::vesper(), camp.pos + camp.facing * 450.0);
        w.unit_mut(me).unwrap().state.progress.spell_f = SPELL_CLAIM;
        let boss =
            w.units().iter().find(|u| u.monster == Some(MonsterKind::Warden) && u.state.pos == camp.pos).unwrap().id;
        let k = w.tick().0 + 1;
        w.step(&[attack(0, 1, k, boss)]);
        run_until_quiet(&mut w, 30);
        assert_eq!(w.unit(boss).unwrap().state.order, Order::Attack(me), "it fights back");
        // Low enough to claim: 600 true damage.
        w.unit_mut(boss).unwrap().state.health = 400.0;
        let k = w.tick().0 + 1;
        let at = QPoint::from_vec2(camp.pos);
        w.step(&[shop(0, 2, k, CommandKind::Cast { slot: 5, target: at })]);
        let ev = run_until_quiet(&mut w, 5);
        assert!(ev.iter().any(|e| matches!(e, SimEvent::Died { unit, killer, .. } if *unit == boss && *killer == me)));
        let gold: f32 = ev
            .iter()
            .filter_map(|e| match e {
                SimEvent::Reward { unit, gold, .. } if *unit == me => Some(*gold),
                _ => None,
            })
            .sum();
        assert_eq!(gold, MonsterKind::Warden.def().gold);
        let u = w.unit(me).unwrap();
        assert!(u.state.progress.insight_until > w.game.started_at && u.state.progress.camps == 1);
        assert_eq!(u.stats.ability_haste, crate::jungle::INSIGHT_HASTE);
        // Its comeback is scheduled 5 minutes after the kill (a few ticks ago).
        let soon = SimTime::end_of(w.tick()).0 + crate::jungle::BUFF_RESPAWN.0;
        let next = w.game.camps[warden].0;
        assert!(next <= soon && next + crate::time::SUBTICKS_PER_SECOND >= soon, "{next} vs {soon}");
        // Leash: hit a pack and walk away; it gives up, goes home and heals.
        let hounds = layout.camps.iter().position(|c| c.kind == CampKind::Hounds).unwrap();
        let pack = layout.camps[hounds];
        let alpha = w
            .units()
            .iter()
            .find(|u| u.monster == Some(MonsterKind::HoundAlpha) && u.state.pos == pack.pos)
            .unwrap()
            .id;
        {
            let u = w.unit_mut(me).unwrap();
            u.state.pos = pack.pos + pack.facing * 500.0;
        }
        let k = w.tick().0 + 1;
        w.step(&[attack(0, 3, k, alpha)]);
        run_until_quiet(&mut w, 40);
        let hurt = w.unit(alpha).unwrap().state.health;
        assert!(hurt < MonsterKind::HoundAlpha.def().health, "hit");
        let away = layout.champion_spawn[0];
        let k = w.tick().0 + 1;
        w.step(&[cmd(0, 4, k, 0, (away.x, away.y))]);
        run_until_quiet(&mut w, crate::time::TICK_HZ * 12);
        let a = w.unit(alpha).unwrap();
        assert!(
            a.state.pos.distance(pack.pos) < 60.0 && a.state.health == a.stats.max_health,
            "reset: {:?}",
            a.state.pos
        );
    }

    /// Wards (01 §8): the totem places a stealth ward that gives its team vision and stays
    /// hidden from the enemy until a control ward reveals it, which also disables it; three
    /// attacks destroy it for gold; a champion keeps three out; they expire; the totem recharges;
    /// the lens sweeps.
    #[test]
    fn wards_watch_hide_reveal_and_fall() {
        use crate::vision::Vision;
        use crate::wards::*;
        let mut w = crossroads_world();
        let spot = |dx: f32, dy: f32| crate::map::crossroads_point(dx, dy);
        let (here, far) = (spot(950.0, 7000.0), spot(950.0, 6400.0));
        let blue = w.spawn_champion(PlayerId(0), Team::Blue, classic::vesper(), here);
        assert_eq!(w.unit(blue).unwrap().state.progress.trinket_charges, 1);
        let k = w.tick().0 + 1;
        w.step(&[shop(0, 1, k, CommandKind::UseTrinket(QPoint::from_vec2(far)))]);
        w.step(&[]);
        let ward = w.units().iter().find(|u| u.kind == UnitKind::Ward).map(|u| (u.id, u.state.pos)).expect("a ward");
        assert!(ward.1.distance(far) < 1.0 && w.unit(blue).unwrap().state.progress.trinket_charges == 0);
        // It watches past the champion's own sight; the enemy can't see it.
        w.unit_mut(blue).unwrap().state.pos = spot(950.0, 9500.0);
        let beyond = spot(950.0, 5700.0);
        assert!(Vision::of(&w, Team::Blue).sees(w.map(), beyond));
        let red = w.spawn_champion(PlayerId(1), Team::Red, classic::vesper(), spot(1300.0, 6200.0));
        let seen_by_red = |w: &World| Vision::of(w, Team::Red).sees_unit(w.map(), w.unit(ward.0).unwrap());
        assert!(!seen_by_red(&w), "stealthed");
        // A red control ward reveals it and blinds it.
        {
            let p = &mut w.unit_mut(red).unwrap().state.progress;
            p.items[0] = crate::items::CONTROL_WARD;
            p.charges[0] = 2;
        }
        let k = w.tick().0 + 1;
        let at = QPoint::from_vec2(spot(1300.0, 6000.0));
        w.step(&[shop(1, 1, k, CommandKind::UseItemAt { slot: 0, target: at })]);
        w.step(&[]);
        assert!(seen_by_red(&w), "revealed");
        assert!(!Vision::of(&w, Team::Blue).sees(w.map(), beyond), "disabled");
        assert_eq!(w.unit(red).unwrap().state.progress.charges[0], 1);
        // Three attacks.
        let k = w.tick().0 + 1;
        w.step(&[attack(1, 2, k, ward.0)]);
        let ev = run_until_quiet(&mut w, crate::time::TICK_HZ * 6);
        assert!(ev.iter().any(|e| matches!(e, SimEvent::Died { unit, .. } if *unit == ward.0)));
        let gold: f32 = ev
            .iter()
            .filter_map(|e| match e {
                SimEvent::Reward { unit, gold, .. } if *unit == red => Some(*gold),
                _ => None,
            })
            .sum();
        assert_eq!(gold, WardKind::Stealth.gold());
        // Three out at most; the oldest goes. They expire.
        for (seq, dy) in (2..).zip([8000.0, 8400.0, 8800.0, 9200.0]) {
            w.unit_mut(blue).unwrap().state.progress.trinket_charges = 1;
            let k = w.tick().0 + 1;
            w.step(&[shop(0, seq, k, CommandKind::UseTrinket(QPoint::from_vec2(spot(950.0, dy))))]);
            w.step(&[]);
        }
        let mine = |w: &World| {
            w.units()
                .iter()
                .filter(|u| u.placed_by == Some(blue) && u.state.alive())
                .map(|u| u.state.pos)
                .collect::<Vec<_>>()
        };
        assert_eq!(mine(&w).len(), MAX_STEALTH);
        assert!(!mine(&w).contains(&spot(950.0, 8000.0)), "the oldest is gone");
        let life = stealth_life(1).0 / crate::time::SUBTICKS_PER_SECOND + 1;
        run_until_quiet(&mut w, crate::time::TICK_HZ * life as u32);
        assert!(mine(&w).is_empty(), "expired");
        assert!(w.units().iter().any(|u| u.ward == Some(WardKind::Control)), "control wards stay");
        // The totem recharges (2:00 after the match's first charge); the lens sweeps.
        run_until_quiet(&mut w, crate::time::TICK_HZ * 30);
        assert!(w.unit(blue).unwrap().state.progress.trinket_charges >= 1);
        {
            let p = &mut w.unit_mut(red).unwrap().state.progress;
            p.trinket = TRINKET_LENS;
            p.trinket_ready = SimTime(0);
        }
        let k = w.tick().0 + 1;
        w.step(&[shop(1, 3, k, CommandKind::UseTrinket(at))]);
        assert!(w.unit(red).unwrap().state.progress.sweep_until > SimTime::end_of(w.tick()));
    }

    /// The F spell is chosen in the fountain; a swap never shortens its cooldown.
    #[test]
    fn the_f_spell_is_chosen_while_shopping() {
        use crate::ability::{SPELL_BARRIER, SPELL_CLAIM};
        let mut w = crossroads_world();
        let home = w.map().layout.champion_spawn[0];
        let me = w.spawn_champion(PlayerId(0), Team::Blue, classic::vesper(), home);
        w.step(&[shop(0, 1, 1, CommandKind::ChooseSpell(SPELL_CLAIM))]);
        let u = w.unit(me).unwrap();
        assert_eq!((u.state.progress.spell_f, u.ability(5).map(|a| a.name)), (SPELL_CLAIM, Some("Claim")));
        assert!(u.state.cooldowns[5] >= SimTime::end_of(Tick(0)).plus(SPELL_SWAP_COOLDOWN));
        w.unit_mut(me).unwrap().state.pos = crate::map::crossroads_point(7000.0, 7000.0);
        w.step(&[shop(0, 2, 2, CommandKind::ChooseSpell(SPELL_BARRIER))]);
        assert_eq!(w.unit(me).unwrap().state.progress.spell_f, SPELL_CLAIM, "not out in the map");
    }

    fn arena_world(seed: u64) -> World {
        let mut w = World::new(seed);
        w.set_map(MapId::Arena.shared());
        w
    }

    #[test]
    fn champion_paths_around_a_wall_and_never_enters_one() {
        let mut w = arena_world(1);
        let me = w.spawn_champion(PlayerId(0), Team::Blue, classic::ember(), Vec2::new(2200.0, 1200.0));
        w.step(&[cmd(0, 1, 1, 0, (2700.0, 1200.0))]); // straight line crosses the long wall
        let map = w.map().clone();
        for _ in 0..600 {
            w.step(&[]);
            let p = w.unit(me).unwrap().state.pos;
            assert!(map.walkable(p, CHAMPION_COLLISION_RADIUS - 0.05), "inside a wall at {p:?}");
        }
        let s = w.unit(me).unwrap().state;
        assert_eq!(s.order, Order::Idle);
        assert!(s.pos.distance(Vec2::new(2700.0, 1200.0)) < 1.0, "{s:?}");
    }

    /// Prediction with the shared map and exact proxies stays bit-exact through walls, paths,
    /// re-plans and unit collision.
    #[test]
    fn prediction_with_map_matches_the_server() {
        let mut full = arena_world(4);
        clump(&mut full, Vec2::new(1200.0, 1200.0), 1);
        let me = full.spawn_champion(PlayerId(0), Team::Blue, classic::ember(), Vec2::new(2000.0, 2000.0));
        full.spawn_champion(PlayerId(1), Team::Red, classic::ember(), Vec2::new(2200.0, 2100.0));
        let mut rng = Pcg32::new(8, 8);
        for k in 1..=1500u32 {
            let mut c = Vec::new();
            if rng.next_u32().is_multiple_of(11) {
                let t = (rng.range_f32(300.0, 3700.0), rng.range_f32(300.0, 3700.0));
                c.push(cmd(0, k, k, (rng.next_u32() % 64) as u8, t));
            }
            if rng.next_u32().is_multiple_of(13) {
                let t = (rng.range_f32(300.0, 3700.0), rng.range_f32(300.0, 3700.0));
                c.push(cmd(1, k, k, 0, t));
            }
            let own = full.unit(me).unwrap().clone();
            let proxies = full.units().iter().filter(|u| u.id != me).map(|u| Unit {
                state: UnitState::new(u.state.pos, 0.0),
                brain: None,
                ..u.clone()
            });
            let mut predicted = World::from_units(full.tick(), vec![own]);
            predicted.set_map(MapId::Arena.shared());
            predicted.replace_others(me, proxies);
            predicted.step(&c);
            full.step(&c);
            assert!(predicted.unit(me).unwrap().state.bits_eq(&full.unit(me).unwrap().state), "tick {k}");
        }
    }

    /// Determinism canary for pathfinding and wall collision (arena map).
    #[test]
    fn golden_state_hash_arena() {
        let mut w = arena_world(0xA4E7A);
        for p in 0..6u8 {
            let team = if p % 2 == 0 { Team::Blue } else { Team::Red };
            w.spawn_champion(PlayerId(p), team, classic::ember(), Vec2::new(600.0 + p as f32 * 500.0, 3300.0));
        }
        clump(&mut w, Vec2::new(1200.0, 1200.0), 1);
        let mut rng = Pcg32::new(77, 7);
        let mut seq = 0;
        for k in 1..=6000u32 {
            let mut cmds = Vec::new();
            for p in 0..6u8 {
                if rng.next_u32().is_multiple_of(23) {
                    seq += 1;
                    let t = (rng.range_f32(0.0, 4000.0), rng.range_f32(0.0, 4000.0));
                    cmds.push(cmd(p, seq, k, (rng.next_u32() % SUBTICKS as u32) as u8, t));
                }
            }
            w.step(&cmds);
            w.take_events();
        }
        assert_eq!(w.state_hash(), GOLDEN_HASH_ARENA, "hash = {:#018x}", w.state_hash());
    }

    const GOLDEN_HASH_ARENA: u64 = 0xc506_0738_4f81_b84f;

    /// Determinism canary for the lane match loop: waves, minion and turret AI, relics and
    /// fountains on The Bridge, with four champions fighting through it.
    #[test]
    fn golden_state_hash_bridge() {
        let mut w = bridge_world();
        w.set_rules(Rules::ARAM);
        // 3v3 with all six champions: every effect shape is part of the canary.
        for p in 0..6u8 {
            let team = if p % 2 == 0 { Team::Blue } else { Team::Red };
            let home = w.map().layout.champion_spawn[team as usize];
            w.spawn_champion(
                PlayerId(p),
                team,
                classic::all()[p as usize],
                home + Vec2::new(0.0, 60.0 * p as f32 - 150.0),
            );
        }
        let mut rng = Pcg32::new(31, 3);
        let mut seq = 0;
        let mut died = 0;
        for k in 1..=9000u32 {
            let mut cmds = Vec::new();
            for p in 0..6u8 {
                if rng.next_u32().is_multiple_of(29) {
                    seq += 1;
                    let t = bridge_point(Vec2::new(rng.range_f32(3000.0, 9000.0), rng.range_f32(900.0, 2100.0)));
                    let t = (t.x, t.y);
                    let sub = (rng.next_u32() % SUBTICKS as u32) as u8;
                    cmds.push(match rng.next_u32() % 7 {
                        0 => cast_slot(p, seq, k, sub, (rng.next_u32() % 4) as u8, t),
                        4 => level_up(p, seq, k, (rng.next_u32() % 4) as u8),
                        // Shopping works while dead (and in the fountain): items, recipes and
                        // their stats and passives are part of the canary.
                        5 => shop(p, seq, k, CommandKind::Buy(1 + (rng.next_u32() % 26) as u8)),
                        6 => shop(p, seq, k, CommandKind::Undo),
                        1 => Command {
                            kind: CommandKind::AttackMove(QPoint::from_vec2(Vec2::new(t.0, t.1))),
                            ..cmd(p, seq, k, sub, t)
                        },
                        _ => cmd(p, seq, k, sub, t),
                    });
                }
            }
            w.step(&cmds);
            died += w.take_events().iter().filter(|e| matches!(e, SimEvent::Died { .. })).count();
        }
        assert!(died > 50, "waves and champions should be fighting: {died}");
        let levels: Vec<u8> =
            w.units().iter().filter(|u| u.kind == UnitKind::Champion).map(|u| u.state.progress.level).collect();
        assert!(levels.iter().all(|l| *l > 3), "experience should level everyone: {levels:?}");
        let owned: usize = w.units().iter().map(|u| u.state.progress.items.iter().filter(|i| **i != 0).count()).sum();
        assert!(owned >= 4, "champions should have bought items: {owned}");
        assert_eq!(w.state_hash(), GOLDEN_HASH_BRIDGE, "hash = {:#018x}", w.state_hash());
    }

    /// The Bridge built from its spec (12 §1, E6): its walls are traced, so they differ a little
    /// from the hand-built polygons it replaced. Minions count the stretch from their spawn to
    /// the first waypoint as their lane. Re-laid after the reference ARAM (17 §13): turrets
    /// farther apart, relics in front of and behind the outer turrets, brush along the walls.
    /// The item overhaul (18) changed what the canary's random purchases do; the balance pass
    /// after persona builds (17 §14) changed Vesper and two items. The dead now rank up, and
    /// Shade's veil lasts 5 s.
    const GOLDEN_HASH_BRIDGE: u64 = 0x123b_ee06_38f8_5270;

    /// Cross-platform determinism canary: a scripted match must hash to the same value on
    /// every OS and CPU. If this fails on one platform, the sim used non-deterministic math.
    #[test]
    fn golden_state_hash() {
        let mut w = World::new(0xC0FFEE);
        for p in 0..10u8 {
            let team = if p < 5 { Team::Blue } else { Team::Red };
            let x = 500.0 + p as f32 * 1300.0;
            w.spawn_champion(PlayerId(p), team, classic::all()[p as usize % 2], Vec2::new(x, 7000.0));
        }
        for i in 0..4 {
            clump(&mut w, Vec2::new(2000.0 + 3000.0 * i as f32, 5000.0), 2);
            let a = QPoint::from_vec2(Vec2::new(1000.0 + 3000.0 * i as f32, 9000.0));
            let b = QPoint::from_vec2(Vec2::new(3000.0 + 3000.0 * i as f32, 9000.0));
            for j in 0..6 {
                let start = a.to_vec2() + Vec2::new(0.0, 55.0 * j as f32);
                w.spawn_minion(MinionKind::Caster, Team::Blue, start, Some(Brain::Patrol { a, b, toward_b: true }));
            }
            w.spawn_rig_turret(Team::Red, Vec2::new(1500.0 + 3500.0 * i as f32, 7600.0), 1100);
        }
        // A duelling pair that only attacks each other: deaths and respawns in the hash.
        let duel_a = w.spawn_champion(PlayerId(10), Team::Blue, classic::vesper(), Vec2::new(7000.0, 12_000.0));
        let duel_b = w.spawn_champion(PlayerId(11), Team::Red, classic::ember(), Vec2::new(7400.0, 12_000.0));
        let mut rng = Pcg32::new(2024, 7);
        let mut seen = [0u32; 6];
        let mut seq = 0;
        for k in 1..=9000u32 {
            let mut cmds = Vec::new();
            if k % 150 == 1 {
                seq += 2;
                cmds.push(attack(10, seq - 1, k, duel_b));
                cmds.push(attack(11, seq, k, duel_a));
            }
            for p in 0..10u8 {
                if rng.next_u32().is_multiple_of(17) {
                    seq += 1;
                    let sub = (rng.next_u32() % SUBTICKS as u32) as u8;
                    let t = (rng.range_f32(0.0, 14_800.0), rng.range_f32(0.0, 14_800.0));
                    // Mostly moves, some casts of every slot and some attacks (missiles, areas,
                    // bolts, dashes, blinks, shields, damage, deaths and respawns in the hash).
                    let r = rng.next_u32() % 8;
                    cmds.push(match r {
                        0 | 1 => cast_slot(p, seq, k, sub, (rng.next_u32() % 6) as u8, t),
                        2 => attack(p, seq, k, UnitId(1 + rng.next_u32() % 70)),
                        _ => cmd(p, seq, k, sub, t),
                    });
                }
            }
            w.step(&cmds);
            for e in w.take_events() {
                let i = match e {
                    SimEvent::Damage { .. } => 0,
                    SimEvent::Died { .. } => 1,
                    SimEvent::AreaDetonated { .. } => 2,
                    SimEvent::AttackLanded { hit: true, .. } => 3,
                    SimEvent::Dashed { .. } | SimEvent::Blinked { .. } => 4,
                    SimEvent::Respawned { .. } => 5,
                    _ => continue,
                };
                seen[i] += 1;
            }
        }
        assert!(seen.iter().all(|n| *n > 0), "damage, deaths, areas, bolts, dashes, respawns: {seen:?}");
        assert_eq!(w.tick(), Tick(9000));
        assert_eq!(w.state_hash(), GOLDEN_HASH, "hash = {:#018x}", w.state_hash());
    }

    /// Recorded on x86_64-pc-windows-msvc when facing, follow-throughs and the input buffer
    /// joined the state (A2). CI checks Linux, macOS (aarch64) and Windows. Vesper changed in
    /// the balance pass after persona builds (17 §14).
    const GOLDEN_HASH: u64 = 0xe259_02e2_01ed_091f;
}
