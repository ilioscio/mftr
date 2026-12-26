//! What a champion's kit is in the middle of ([25](../../docs/design/25-champion-kits.md)):
//! recast stages, the furnace's heat, stealth, a guard, a form, rings on a victim. All of it is
//! [`Kit`], part of `UnitState`, so the owner's client predicts it and the server corrects it.
//! And the units a kit makes ([`Summon`]): effigies, puppets, souls.
//!
//! Everything here is general: numbers come from the champion file (`Ability::recast`,
//! `riders`, `empowered`, `Passive`), never from who the champion is.

use crate::ability::{Ability, DamageKind, FormSpec, Rider, variant};
use crate::champion::ChampionId;
use crate::gear::{self, Hitter};
use crate::hash::StateSink;
use crate::items::Passive;
use crate::time::{SimDuration, SimTime};
use crate::world::{DamageOrigin, Leash, SimEvent, Unit, UnitId, UnitKind};

/// What a unit's kit is in the middle of; all of it ends with death.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Kit {
    /// Q W E R: the recast stage that's open (1, 2; 0 none), from when and until when.
    pub stages: [u8; 4],
    pub stage_from: [SimTime; 4],
    pub stage_until: [SimTime; 4],
    /// The furnace (`Passive::Furnace`): stokes, gone at `heat_until`.
    pub heat: u8,
    pub heat_until: SimTime,
    /// Unseen by the enemy until then, and this much faster.
    pub stealth_until: SimTime,
    pub stealth_haste: u8,
    /// Until then, the first blow on a champion comes from the dark (`Passive::FromTheDark`).
    pub dark_until: SimTime,
    /// A guard is up until then: the ability slot and variant it came from.
    pub guard_until: SimTime,
    pub guard_slot: u8,
    pub guard_variant: u8,
    /// The form it's in until then, and the damage it has banked.
    pub form: FormSpec,
    pub form_until: SimTime,
    pub bank: f32,
    /// Bracing (`Effect::Brace`) until then, from this slot, with this much stored.
    pub brace_until: SimTime,
    pub brace_slot: u8,
    pub stored: f32,
    /// Over walls and units until then.
    pub flying_until: SimTime,
    /// Riding inside this ally until then: untargetable, carried along.
    pub ride: UnitId,
    pub ride_until: SimTime,
    /// Called, not gone in by itself: it can't act until it's let go (or stops).
    pub held: bool,
    /// Whose ultimate sits in R instead of the unit's own, until then; `spent` once it was cast.
    pub stolen: Option<ChampionId>,
    pub stolen_until: SimTime,
    pub spent: bool,
    /// Who was robbed last, and until when they can't be again.
    pub robbed: UnitId,
    pub robbed_until: SimTime,
    /// Rings left on this unit (`Passive::Resonance`), whose, until when.
    pub rings: u8,
    pub rings_by: UnitId,
    pub rings_until: SimTime,
    /// If it dies before then, it rises as this champion's puppet.
    pub doom_by: UnitId,
    pub doom_until: SimTime,
    /// Where its anchor stands (`crate::anchor`), and since when, or from when: it may still be in
    /// the air. Never (0): it's in hand. The shield for taking it up is ready at `anchor_shield`.
    pub anchor: Vec2,
    pub anchor_from: SimTime,
    pub anchor_shield: SimTime,
    /// Held to a spot by an enemy's thread: nailed, and tied to a knot (`world::tie`).
    pub leashes: [Leash; 2],
    /// It has a thread out until then, to haul.
    pub strung_until: SimTime,
    /// The id enemies know this unit by (0: its own): kits that trade places with a double
    /// trade these, so that nothing on the wire says which is which.
    pub worn: UnitId,
}

impl Kit {
    pub const NONE: Kit = Kit {
        stages: [0; 4],
        stage_from: [SimTime(0); 4],
        stage_until: [SimTime(0); 4],
        heat: 0,
        heat_until: SimTime(0),
        stealth_until: SimTime(0),
        stealth_haste: 0,
        dark_until: SimTime(0),
        guard_until: SimTime(0),
        guard_slot: 0,
        guard_variant: 0,
        form: FormSpec::NONE,
        form_until: SimTime(0),
        bank: 0.0,
        brace_until: SimTime(0),
        brace_slot: 0,
        stored: 0.0,
        flying_until: SimTime(0),
        ride: UnitId(0),
        ride_until: SimTime(0),
        held: false,
        stolen: None,
        stolen_until: SimTime(0),
        spent: false,
        robbed: UnitId(0),
        robbed_until: SimTime(0),
        rings: 0,
        rings_by: UnitId(0),
        rings_until: SimTime(0),
        doom_by: UnitId(0),
        doom_until: SimTime(0),
        anchor: Vec2::ZERO,
        anchor_from: SimTime(0),
        anchor_shield: SimTime(0),
        leashes: [Leash::NONE; 2],
        strung_until: SimTime(0),
        worn: UnitId(0),
    };

    /// Nothing going on (`worn` aside: that's the server's business, and in no hash).
    pub fn is_default(&self) -> bool {
        Kit { worn: UnitId(0), ..*self } == Kit::NONE
    }

    /// Open recast `stage` of `slot`: castable from `from` until `until`, whatever the cooldown.
    pub fn open_recast(&mut self, slot: u8, stage: u8, from: SimTime, until: SimTime) {
        let Some(s) = self.stages.get_mut(slot as usize) else { return };
        *s = stage;
        self.stage_from[slot as usize] = from;
        self.stage_until[slot as usize] = until;
    }

    pub fn close_recast(&mut self, slot: u8) {
        self.open_recast(slot, 0, SimTime(0), SimTime(0));
    }

    /// The recast stage of `slot` that a cast at `at` would be: 0 for the ability itself.
    pub fn stage_at(&self, slot: u8, at: SimTime) -> u8 {
        match self.stages.get(slot as usize) {
            Some(&s) if s > 0 && self.stage_from[slot as usize] <= at && at <= self.stage_until[slot as usize] => s,
            _ => 0,
        }
    }

    /// A stage of `slot` that isn't castable yet but will be: when.
    pub fn stage_opens(&self, slot: u8, at: SimTime) -> Option<SimTime> {
        let i = slot as usize;
        (*self.stages.get(i)? > 0 && self.stage_from[i] > at && self.stage_until[i] > at).then(|| self.stage_from[i])
    }

    pub fn stealthed(&self, at: SimTime) -> bool {
        self.stealth_until > at
    }

    pub fn guarding(&self, at: SimTime) -> bool {
        self.guard_until > at
    }

    pub fn bracing(&self, at: SimTime) -> bool {
        self.brace_until > at
    }

    pub fn end_brace(&mut self) {
        (self.brace_until, self.brace_slot, self.stored) = (SimTime(0), 0, 0.0);
    }

    pub fn formed(&self, at: SimTime) -> bool {
        self.form_until > at
    }

    pub fn riding(&self, at: SimTime) -> bool {
        self.ride != UnitId(0) && self.ride_until > at
    }

    pub fn end_ride(&mut self) {
        (self.ride, self.ride_until, self.held) = (UnitId(0), SimTime(0), false);
    }

    /// A stolen ultimate waits in R: castable whatever R's own cooldown.
    pub fn loaded(&self, at: SimTime) -> bool {
        self.stolen.is_some() && !self.spent && self.stolen_until > at
    }

    pub fn flying(&self, at: SimTime) -> bool {
        self.flying_until > at
    }

    /// Its abilities are their `empowered` selves now: the furnace is full (the next Q, W or E is
    /// white-hot), or the anchor is out of its hands.
    pub fn empowers(&self, passive: Passive, at: SimTime) -> bool {
        match passive {
            Passive::Furnace { stacks, .. } => self.heat >= stacks && self.heat_until > at,
            Passive::DeadWeight { .. } => self.planted().is_some(),
            _ => false,
        }
    }

    /// The anchor is out of hand: where it stands, and since when (maybe not yet).
    pub fn planted(&self) -> Option<(Vec2, SimTime)> {
        (self.anchor_from.0 != 0).then_some((self.anchor, self.anchor_from))
    }

    /// The anchor is in hand.
    pub fn stow(&mut self) {
        (self.anchor, self.anchor_from) = (Vec2::ZERO, SimTime(0));
    }

    /// Acting (an attack, a cast) ends stealth; what comes next comes from the dark.
    pub fn show(&mut self, passive: Passive, at: SimTime) {
        if self.stealthed(at) {
            (self.stealth_until, self.stealth_haste) = (SimTime(0), 0);
            self.from_the_dark(passive, at);
        }
    }

    /// The next blow comes from the dark, for a moment.
    pub fn from_the_dark(&mut self, passive: Passive, at: SimTime) {
        if let Passive::FromTheDark { ms, .. } = passive {
            self.dark_until = at.plus(SimDuration::from_millis(ms));
        }
    }

    /// Forget what's over at the end of a tick, so the state is the same as if it never was.
    pub fn expire(&mut self, s1: SimTime) {
        for slot in 0..4u8 {
            if self.stages[slot as usize] > 0 && self.stage_until[slot as usize] <= s1 {
                self.close_recast(slot);
            }
        }
        if self.heat > 0 && self.heat_until <= s1 {
            (self.heat, self.heat_until) = (0, SimTime(0));
        }
        if self.stealth_until.0 != 0 && self.stealth_until <= s1 {
            (self.stealth_until, self.stealth_haste) = (SimTime(0), 0);
        }
        if self.guard_until.0 != 0 && self.guard_until <= s1 {
            (self.guard_until, self.guard_slot, self.guard_variant) = (SimTime(0), 0, 0);
        }
        if self.brace_until.0 != 0 && self.brace_until <= s1 {
            self.end_brace();
        }
        if self.form_until.0 != 0 && self.form_until <= s1 {
            self.end_form();
        }
        if self.ride.0 != 0 && self.ride_until <= s1 {
            self.end_ride();
        }
        if self.stolen.is_some() && self.stolen_until <= s1 {
            (self.stolen, self.stolen_until, self.spent) = (None, SimTime(0), false);
            self.close_recast(3);
        }
        if self.robbed.0 != 0 && self.robbed_until <= s1 {
            (self.robbed, self.robbed_until) = (UnitId(0), SimTime(0));
        }
        if self.rings > 0 && self.rings_until <= s1 {
            (self.rings, self.rings_by, self.rings_until) = (0, UnitId(0), SimTime(0));
        }
        if self.doom_by.0 != 0 && self.doom_until <= s1 {
            (self.doom_by, self.doom_until) = (UnitId(0), SimTime(0));
        }
        for l in &mut self.leashes {
            if l.some() && l.until <= s1 {
                *l = Leash::NONE;
            }
        }
        for t in [&mut self.dark_until, &mut self.flying_until, &mut self.anchor_shield, &mut self.strung_until] {
            if t.0 != 0 && *t <= s1 {
                *t = SimTime(0);
            }
        }
    }

    pub fn take_form(&mut self, f: FormSpec, at: SimTime) {
        (self.form, self.form_until, self.bank) = (f, at.plus(f.duration), 0.0);
        if f.flying {
            self.flying_until = self.form_until;
        }
    }

    pub fn end_form(&mut self) {
        (self.form, self.form_until, self.bank) = (FormSpec::NONE, SimTime(0), 0.0);
    }

    pub fn hash_into(&self, h: &mut impl StateSink) {
        // A kit in the middle of nothing: the hash is what it was before kits had any state.
        if self.is_default() {
            return;
        }
        h.write_u32(0x4b49_5420);
        for i in 0..4 {
            h.write_u8(self.stages[i]);
            h.write_u64(self.stage_from[i].0);
            h.write_u64(self.stage_until[i].0);
        }
        h.write_u8(self.heat);
        h.write_u64(self.heat_until.0);
        h.write_u64(self.stealth_until.0);
        h.write_u8(self.stealth_haste);
        h.write_u64(self.dark_until.0);
        h.write_u64(self.guard_until.0);
        h.write_u8(self.guard_slot);
        h.write_u8(self.guard_variant);
        h.write_u64(self.form_until.0);
        h.write_f32(self.form.reach);
        let f = &self.form;
        for b in
            [f.attack_damage_pct, f.attack_speed_pct, f.resist_pct, f.speed_pct, f.wide_pct, f.bank_pct, f.frail_pct]
        {
            h.write_u8(b);
        }
        h.write_u8(f.flying as u8);
        h.write_f32(self.bank);
        h.write_u64(self.brace_until.0);
        h.write_u8(self.brace_slot);
        h.write_f32(self.stored);
        h.write_u64(self.flying_until.0);
        h.write_u32(self.ride.0);
        h.write_u64(self.ride_until.0);
        h.write_u8(self.held as u8 | (self.spent as u8) << 1);
        h.write_u32(self.robbed.0);
        h.write_u64(self.robbed_until.0);
        // By name: a custom champion's number differs from process to process.
        for b in self.stolen.map_or("", |c| c.def().name).bytes() {
            h.write_u8(b);
        }
        h.write_u64(self.stolen_until.0);
        h.write_u8(self.rings);
        h.write_u32(self.rings_by.0);
        h.write_u64(self.rings_until.0);
        h.write_u32(self.doom_by.0);
        h.write_u64(self.doom_until.0);
        if self.anchor_from.0 != 0 || self.anchor_shield.0 != 0 {
            h.write_f32(self.anchor.x);
            h.write_f32(self.anchor.y);
            h.write_u64(self.anchor_from.0);
            h.write_u64(self.anchor_shield.0);
        }
        // Nobody tied to anything hashes as before threads existed.
        for (i, l) in self.leashes.iter().enumerate().filter(|(_, l)| l.some()) {
            h.write_u8(0x71 + i as u8);
            h.write_f32(l.at.x);
            h.write_f32(l.at.y);
            h.write_f32(l.len);
            h.write_u64(l.until.0);
        }
        if self.strung_until.0 != 0 {
            h.write_u8(0x70);
            h.write_u64(self.strung_until.0);
        }
    }
}

/// What a summoned unit is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SummonKind {
    /// A double of its owner that enemies take for the real one.
    Effigy,
    /// Bones on the ground, waiting to be raised.
    Bones,
    /// A risen minion, fighting for its owner.
    Puppet,
    /// A fallen champion, fighting for its owner.
    Risen,
    /// A champion's soul, pulled out: hurting it hurts them.
    Soul,
    /// A mote of light to walk over.
    Mote,
}

impl SummonKind {
    pub const ALL: [SummonKind; 6] = [
        SummonKind::Effigy,
        SummonKind::Bones,
        SummonKind::Puppet,
        SummonKind::Risen,
        SummonKind::Soul,
        SummonKind::Mote,
    ];

    pub fn from_wire(v: u8) -> Option<SummonKind> {
        Self::ALL.get(v as usize).copied()
    }

    /// Can be attacked and hit (bones and motes just lie there).
    pub fn solid(self) -> bool {
        !matches!(self, SummonKind::Bones | SummonKind::Mote)
    }
}

/// A unit a kit made (`UnitKind::Summon`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Summon {
    pub kind: SummonKind,
    pub owner: UnitId,
    /// The ability slot it came from (for damage credit).
    pub slot: u8,
    /// Gone then.
    pub until: SimTime,
    /// The champion a soul belongs to (0 otherwise).
    pub tied: UnitId,
    /// A soul: this much of its damage reaches the one it's tied to. Others: this much of its
    /// owner's attack damage its blows deal. In percent.
    pub share_pct: u8,
    /// Damage it takes × this, in percent.
    pub frail_pct: u16,
    /// The id enemies know it by (0: its own).
    pub worn: UnitId,
    /// What happens where it falls: raw damage already worked out, its kind, radius and CC.
    pub burst: Option<Burst>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Burst {
    pub radius: f32,
    pub power: f32,
    pub kind: DamageKind,
    pub cc: crate::ability::Cc,
}

impl Summon {
    /// What a client knows of one, for its prediction.
    pub fn proxy(kind: SummonKind, owner: UnitId) -> Summon {
        Summon {
            kind,
            owner,
            slot: 0,
            until: SimTime(u64::MAX),
            tied: UnitId(0),
            share_pct: 0,
            frail_pct: 100,
            worn: UnitId(0),
            burst: None,
        }
    }

    pub fn hash_into(&self, h: &mut impl StateSink) {
        h.write_u8(0xC0 | self.kind as u8);
        h.write_u32(self.owner.0);
        h.write_u64(self.until.0);
        h.write_u32(self.tied.0);
        h.write_u32(self.worn.0);
    }
}

/// What kits add to a tick's damage (server, after `gear::after_damage`): blows from the dark,
/// rings left and spent, damage banked by a form, cooldowns shortened by a hit.
pub fn after_damage(units: &mut [Unit], events: &mut Vec<SimEvent>, from: usize) {
    let hits: Vec<(UnitId, UnitId, DamageOrigin, f32, SimTime)> = events[from..]
        .iter()
        .filter_map(|e| match *e {
            SimEvent::Damage { source, target, origin, amount, absorbed, at, .. } => {
                Some((source, target, origin, amount + absorbed, at))
            }
            _ => None,
        })
        .collect();
    // A cast refunds once, however many it hits.
    let mut refunded: Vec<(UnitId, u8, SimTime)> = Vec::new();
    for (source, target, origin, dealt, at) in hits {
        let slot = match origin {
            DamageOrigin::Ability(slot) => Some(slot),
            DamageOrigin::Attack => None,
            _ => continue,
        };
        // Doubles count: striking one spends the dark like striking the champion.
        let victim = units.iter().find(|u| u.id == target).map(|u| (u.kind, u.champion.is_some()));
        if dealt <= 0.0 || !victim.is_some_and(|(k, c)| k == UnitKind::Champion || c) {
            continue;
        }
        let champion = matches!(victim, Some((UnitKind::Champion, _)));
        let Some(o) = units.iter_mut().find(|u| u.id == source && u.kind == UnitKind::Champion) else { continue };
        let Some(passive) = o.champion.map(|c| c.def().passive) else { continue };
        let extra = gear::bonus_ad(o);
        let mut blow = 0.0;
        if o.state.kit.dark_until > at
            && let Passive::FromTheDark { base, bonus_ad, .. } = passive
        {
            o.state.kit.dark_until = SimTime(0);
            blow += base + bonus_ad * extra;
        }
        if champion && o.state.kit.formed(at) {
            o.state.kit.bank += dealt * o.state.kit.form.bank_pct as f32 / 100.0;
        }
        if champion
            && let Some(cast) = slot.map(|s| (source, s, at))
            && !refunded.contains(&cast)
            && let Some(ability) = o.ability(cast.1)
        {
            refunded.push(cast);
            for r in ability.riders {
                if let Rider::Refund { slot, duration } = r
                    && let Some(c) = o.state.cooldowns.get_mut(slot as usize)
                {
                    *c = SimTime(c.0.saturating_sub(duration.0));
                }
            }
        }
        let by = Hitter::of(o, at);
        let Some(t) = units.iter_mut().find(|u| u.id == target) else { continue };
        if let Passive::Resonance { base, bonus_ad, stacks, ms } = passive {
            let k = &mut t.state.kit;
            let now = if k.rings_by == source && k.rings_until > at { k.rings } else { 0 };
            if slot.is_some() {
                (k.rings, k.rings_by, k.rings_until) =
                    ((now + 1).min(stacks), source, at.plus(SimDuration::from_millis(ms)));
            } else if now > 0 {
                (k.rings, k.rings_by, k.rings_until) = (0, UnitId(0), SimTime(0));
                blow += (base + bonus_ad * extra) * now as f32;
            }
        }
        if blow > 0.0 && t.targetable() {
            let amount = gear::mitigate(t, &by, blow, DamageKind::Physical, false, at);
            // Reported as the passive's own, so the recap can name it.
            crate::world::damage(t, source, DamageOrigin::Passive, amount, DamageKind::Physical, at, events);
        }
    }
}

/// How hard a cast of variant `v` strikes against the ability's numbers.
pub fn beat_amp(a: &Ability, v: u8) -> f32 {
    if v & variant::ON_BEAT != 0 { a.recast.beat_amp } else { 1.0 }
}

// --- Effigies and other summons (server) ------------------------------------------------------

use crate::ability::Effigy;
use crate::map::Map;
use crate::math::Vec2;
use crate::rng::Pcg32;
use crate::world::{Area, Bolt, Brain, Cast, Order, Path, Team, UnitState};

/// Cosine and sine of a full turn over `n` places (written out: no platform-dependent math in
/// the sim).
const TURN: [(f32, f32); 6] = [
    (-1.0, 0.0),
    (-0.5, 0.866_025_4),
    (0.0, 1.0),
    (0.309_017, 0.951_056_5),
    (0.5, 0.866_025_4),
    (0.623_489_8, 0.781_831_5),
];

/// The `i`th of `n` places (2–7) on a ring of `radius` around `center`, the first along `dir`;
/// drawn in toward the center where the map doesn't allow it.
pub fn ring_place(map: &Map, center: Vec2, dir: Vec2, radius: f32, n: u8, i: u8, body: f32) -> Vec2 {
    let (c, s) = TURN[(n.clamp(2, 7) - 2) as usize];
    let mut d = dir;
    for _ in 0..i {
        d = Vec2::new(d.x * c - d.y * s, d.x * s + d.y * c);
    }
    crate::world::blink_landing(map, center, d, radius, body)
}

/// Which place of the ring the caster takes itself: known to its own client from the command,
/// and to nobody else (the server keeps an enemy's command numbers to itself).
pub fn own_place(seq: u32, n: u8) -> u8 {
    let mut x = seq.wrapping_mul(0x9E37_79B9) ^ 0x5bd1_e995;
    x ^= x >> 15;
    x = x.wrapping_mul(0x85eb_ca6b);
    ((x >> 13) % n.max(1) as u32) as u8
}

/// Where an effigy cast that scatters is centered.
pub fn ring_center(map: &Map, from: Vec2, aim: Vec2, range: f32, body: f32) -> Vec2 {
    let to = aim - from;
    crate::world::blink_landing(map, from, to.normalize_or_zero(), to.length().min(range), body)
}

/// Whose own a unit's id on the enemy's wire is.
pub fn worn_id(u: &Unit) -> UnitId {
    let w = u.summon.map_or(u.state.kit.worn, |s| s.worn);
    if w == UnitId(0) { u.id } else { w }
}

fn wear(u: &mut Unit, id: UnitId) {
    let id = if id == u.id { UnitId(0) } else { id };
    match &mut u.summon {
        Some(s) => s.worn = id,
        None => u.state.kit.worn = id,
    }
}

/// Set up `owner`'s effigies. The owner is already in its own place (`try_cast` moved it).
#[allow(clippy::too_many_arguments)]
pub(crate) fn raise_effigies(
    units: &mut Vec<Unit>,
    next_unit: &mut u32,
    bolts: &mut [Bolt],
    map: &Map,
    rng: &mut Pcg32,
    owner: UnitId,
    slot: u8,
    e: &Effigy,
    seq: u32,
    (from, center, dir): (Vec2, Vec2, Vec2),
    at: SimTime,
    events: &mut Vec<SimEvent>,
) {
    let Some(o) = units.iter().find(|u| u.id == owner && u.state.alive()).cloned() else { return };
    let ability = o.ability(slot);
    let rank = o.state.progress.ranks.get(slot as usize).copied().unwrap_or(1);
    let bonus = ability.map_or(0.0, |a| a.bonus_damage_at(rank));
    let raw = e.damage.raw(o.stats.attack_damage, o.stats.ability_power);
    let burst =
        Burst { radius: e.radius, power: if raw > 0.0 { raw + bonus } else { 0.0 }, kind: e.damage.kind, cc: e.cc };
    let places = e.count + 1;
    let mine = own_place(seq, places);
    // One thrown ahead stands there, facing on; everybody saw where it came from.
    let thrown = e.scatter <= 0.0 && e.range > 0.0;
    let mut new = Vec::new();
    for i in 0..places {
        if e.scatter > 0.0 && i == mine || e.scatter <= 0.0 && i == 0 {
            continue;
        }
        let pos = if e.scatter > 0.0 {
            ring_place(map, center, dir, e.scatter, places, i, o.collision_radius)
        } else if thrown {
            center
        } else {
            o.state.pos
        };
        let id = UnitId(*next_unit);
        *next_unit += 1;
        let mut u = o.clone();
        u.id = id;
        u.kind = UnitKind::Summon;
        u.owner = None;
        u.brain = Some(Brain::Summon);
        u.state = UnitState {
            health: o.state.health,
            shield: o.state.shield,
            shield_until: o.state.shield_until,
            progress: o.state.progress,
            facing: if thrown { dir } else { o.state.facing },
            attacks: o.state.attacks,
            resource: o.state.resource,
            ..UnitState::new(pos, o.stats.move_speed)
        };
        if e.scatter <= 0.0 && !thrown {
            // It walks on as its owner was walking: nothing seems to have happened.
            u.state.order = match o.state.order {
                Order::Attack(_) => Order::Idle,
                order => order,
            };
            u.state.path = if u.state.order == Order::Idle { Path::EMPTY } else { o.state.path };
            u.state.detour = o.state.detour;
        }
        u.summon = Some(Summon {
            kind: SummonKind::Effigy,
            owner,
            slot,
            until: at.plus(e.duration),
            tied: UnitId(0),
            share_pct: 15,
            frail_pct: 200,
            worn: UnitId(0),
            burst: Some(burst),
        });
        new.push(id);
        if e.scatter > 0.0 {
            // As its owner did a moment ago, so that all of them arrive the same way.
            events.push(SimEvent::Blinked { unit: id, from, to: pos, at });
        }
        units.push(u);
    }
    if thrown {
        return;
    }
    // Who enemies take for whom: a single double steps into its owner's shoes; a ring of them
    // is dealt out blind, any older effigies included.
    if e.scatter <= 0.0 {
        if let Some(&id) = new.first() {
            trade_names(units, bolts, owner, id);
        }
        return;
    }
    let bodies: Vec<usize> = units
        .iter()
        .enumerate()
        .filter(|(_, u)| u.id == owner || is_effigy_of(u, owner) && u.state.alive())
        .map(|(i, _)| i)
        .collect();
    let mut names: Vec<UnitId> = bodies.iter().map(|&i| worn_id(&units[i])).collect();
    for i in (1..names.len()).rev() {
        names.swap(i, (rng.next_u32() % (i as u32 + 1)) as usize);
    }
    // Whoever was after a body goes on after the one that has its id now.
    let was: Vec<(UnitId, UnitId)> = bodies.iter().map(|&i| (worn_id(&units[i]), units[i].id)).collect();
    let mut moved = Vec::new();
    for (&i, id) in bodies.iter().zip(names) {
        wear(&mut units[i], id);
        if let Some((_, before)) = was.iter().find(|(n, _)| *n == id) {
            moved.push((*before, units[i].id));
        }
    }
    retarget(units, bolts, &moved);
}

/// Enemies chasing or shooting at one body now have the other.
fn retarget(units: &mut [Unit], bolts: &mut [Bolt], moved: &[(UnitId, UnitId)]) {
    let now = |id: &mut UnitId| {
        if let Some((_, to)) = moved.iter().find(|(from, _)| from == id) {
            *id = *to;
        }
    };
    let Some(team) = moved.first().and_then(|(id, _)| units.iter().find(|u| u.id == *id)).map(|u| u.team) else {
        return;
    };
    for u in units.iter_mut().filter(|u| u.team != team) {
        if let Order::Attack(id) = &mut u.state.order {
            now(id);
        }
        if let Some(a) = &mut u.state.attack {
            now(&mut a.target);
        }
        if let Some((id, _)) = u.state.dash.as_mut().and_then(|d| d.strike.as_mut()) {
            now(id);
        }
    }
    for b in bolts.iter_mut().filter(|b| b.team != team) {
        now(&mut b.target);
    }
}

/// Who gets the credit for what `id` did: a summon's owner.
pub fn credit(units: &[Unit], id: UnitId) -> UnitId {
    units.iter().find(|u| u.id == id).and_then(|u| u.summon).map_or(id, |s| s.owner)
}

/// How much of its owner's damage an effigy's mirrored cast deals.
pub fn mirror_share(a: &Ability) -> f32 {
    a.riders
        .iter()
        .find_map(|r| if let Rider::Mirror { share_pct } = r { Some(*share_pct as f32 / 100.0) } else { None })
        .unwrap_or(1.0)
}

/// `owner`'s effigies start the same cast at the same point, each from where it stands. Nobody
/// commanded it, so its number is its own: the moment it fires, which tells one volley from the
/// next (each hits a unit once) and stays from the enemy like any other.
pub(crate) fn mirror(
    units: &mut [Unit],
    owner: UnitId,
    cast: Cast,
    at: SimTime,
    s1: SimTime,
    events: &mut Vec<SimEvent>,
) {
    for u in units.iter_mut().filter(|u| is_effigy_of(u, owner) && u.state.alive()) {
        let st = &mut u.state;
        if st.cast.is_some() || st.hard_locked(at) {
            continue;
        }
        let dir = (cast.point - st.pos).normalize_or_zero();
        let dir = if dir == Vec2::ZERO { st.facing } else { dir };
        // Its own timeline for this tick is over: it can fire from the next on.
        let fire_at = cast.fire_at.max(SimTime(s1.0 + 1));
        st.cancel_attack(at);
        st.face(dir);
        let seq = fire_at.0 as u32;
        st.cast = Some(Cast { dir, fire_at, seq, ..cast });
        events.push(SimEvent::CastStarted {
            unit: u.id,
            slot: cast.slot,
            at,
            dir,
            point: cast.point,
            fire_at,
            seq,
            variant: cast.variant,
        });
    }
}

pub fn is_effigy_of(u: &Unit, owner: UnitId) -> bool {
    u.summon.is_some_and(|s| s.kind == SummonKind::Effigy && s.owner == owner)
}

fn trade_names(units: &mut [Unit], bolts: &mut [Bolt], a: UnitId, b: UnitId) {
    let name = |units: &[Unit], id: UnitId| units.iter().find(|u| u.id == id).map(worn_id);
    let (Some(na), Some(nb)) = (name(units, a), name(units, b)) else { return };
    for (id, n) in [(a, nb), (b, na)] {
        if let Some(u) = units.iter_mut().find(|u| u.id == id) {
            wear(u, n);
        }
    }
    retarget(units, bolts, &[(a, b), (b, a)]);
}

/// `owner` took the place of its effigy `with`, which stands at `to` now. On the enemy's wire
/// each body keeps its place and its id: nothing happened.
pub(crate) fn traded(
    units: &mut [Unit],
    bolts: &mut [Bolt],
    owner: UnitId,
    with: UnitId,
    to: Vec2,
    at: SimTime,
    events: &mut Vec<SimEvent>,
) {
    let Some(o) = units.iter().find(|u| u.id == owner) else { return };
    let facing = o.state.facing;
    let Some(e) = units.iter_mut().find(|u| u.id == with) else { return };
    e.state.pos = to;
    e.state.order = Order::Idle;
    e.state.path = Path::EMPTY;
    e.state.detour = None;
    e.state.attack = None;
    e.state.facing = facing;
    trade_names(units, bolts, owner, with);
    events.push(SimEvent::Traded { unit: owner, with, at });
}

/// An effigy turns on an enemy this close; a puppet looks this far for one, and stays this
/// close to its owner.
const EFFIGY_NOTICE: f32 = 500.0;

/// What summons do each tick (server, phase 1).
pub(crate) fn think(units: &mut [Unit], hidden: &[Vec<UnitId>; 3], map: &Map) {
    if !units.iter().any(|u| u.summon.is_some()) {
        return;
    }
    let seen: Vec<(UnitId, Team, Vec2, bool)> = units
        .iter()
        .filter(|u| u.targetable())
        .map(|u| (u.id, u.team, u.state.pos, u.kind == UnitKind::Champion))
        .collect();
    for u in units.iter_mut().filter(|u| u.brain == Some(Brain::Summon) && u.state.alive()) {
        let Some(s) = u.summon else { continue };
        let hide = &hidden[u.team as usize];
        let nearest = |champions: bool, reach: f32| {
            seen.iter()
                .filter(|(id, team, _, champ)| {
                    *team != u.team && (*champ || !champions) && hide.binary_search(id).is_err()
                })
                .map(|(id, _, p, _)| (p.distance(u.state.pos), *id))
                .filter(|(d, _)| *d <= reach)
                .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))
                .map(|(_, id)| id)
        };
        if s.kind == SummonKind::Effigy
            && u.state.order == Order::Idle
            && let Some(id) = nearest(true, EFFIGY_NOTICE)
        {
            u.state.set_order(Order::Attack(id), map);
        }
    }
}

/// After a tick's effects (server): guards that blocked answer, souls pass their hurt on,
/// summons whose time is up fall, and those that fell burst.
pub(crate) fn settle(
    units: &mut [Unit],
    areas: &mut Vec<Area>,
    next_id: &mut u32,
    events: &mut Vec<SimEvent>,
    from: usize,
    s1: SimTime,
) {
    // Summons don't outlive their owner.
    let living: Vec<UnitId> = units.iter().filter(|u| u.summon.is_none() && u.state.alive()).map(|u| u.id).collect();
    for u in units.iter_mut().filter(|u| u.state.alive()) {
        if let Some(s) = u.summon
            && (s.until <= s1 || !living.contains(&s.owner))
        {
            u.state.respawn_at = Some(SimTime(u64::MAX));
            events.push(SimEvent::Died { unit: u.id, killer: u.id, at: s1, respawn_at: SimTime(u64::MAX) });
        }
    }
    let mut bursts: Vec<Area> = Vec::new();
    let plain = |u: &Unit, at: SimTime, b: Burst, slot: u8, v: u8, owner: UnitId| Area {
        id: 0,
        owner,
        team: u.team,
        center: u.state.pos,
        radius: b.radius,
        spawn_at: at,
        detonate_at: at.max(s1),
        kind: b.kind,
        power: b.power,
        cast_seq: 0,
        cc: b.cc,
        shot: 0,
        slot,
        pulses: crate::ability::Pulses::NONE,
        lingering: false,
        variant: v,
    };
    for e in &events[from..] {
        match *e {
            SimEvent::Blocked { unit, at } => {
                let Some(u) = units.iter_mut().find(|u| u.id == unit) else { continue };
                let (slot, v) = (u.state.kit.guard_slot, u.state.kit.guard_variant);
                (u.state.kit.guard_slot, u.state.kit.guard_variant) = (0, 0);
                let Some(a) = u.ability_at(slot, v) else { continue };
                let crate::ability::Effect::Guard(g) = a.effect else { continue };
                let rank = u.state.progress.ranks.get(slot as usize).copied().unwrap_or(1);
                let power = g.damage.raw(u.stats.attack_damage, u.stats.ability_power) + a.bonus_damage_at(rank);
                let b = Burst { radius: g.radius, power, kind: g.damage.kind, cc: g.cc };
                bursts.push(plain(u, at, b, slot, v, u.id));
            }
            SimEvent::Died { unit, at, .. } => {
                let Some(u) = units.iter().find(|u| u.id == unit) else { continue };
                if let Some(Summon { burst: Some(b), owner, slot, .. }) = u.summon {
                    bursts.push(plain(u, at, b, slot, variant::STAGE_1, owner));
                }
            }
            _ => {}
        }
    }
    for a in bursts {
        let a = Area { id: *next_id, ..a };
        *next_id += 1;
        events.push(SimEvent::AreaSpawned(a));
        areas.push(a);
    }
}

/// Back to one's own id once the last effigy is gone and no enemy is looking. The dead keep it:
/// the news of the death goes by it, and a respawn starts afresh.
pub(crate) fn unmask(units: &mut [Unit], hidden: &[Vec<UnitId>; 3]) {
    for i in 0..units.len() {
        let u = &units[i];
        if u.state.kit.worn == UnitId(0)
            || !u.state.alive()
            || units.iter().any(|e| is_effigy_of(e, u.id) && e.state.alive())
        {
            continue;
        }
        let foe = if u.team == Team::Blue { Team::Red } else { Team::Blue };
        if hidden[foe as usize].binary_search(&u.id).is_ok() {
            units[i].state.kit.worn = UnitId(0);
        }
    }
}
