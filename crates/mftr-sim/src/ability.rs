//! Abilities (M1 slice 4, M2 slice 4): the effect shapes the six kits need, as plain data. The
//! full data-driven effect system of 04 §4 (RON, D8) grows from these.
//!
//! Every dodge-intended ability declares a [`ReactionClass`] and is checked against the D10
//! reaction budget (03a §8) in tests.

use crate::flight::Flight;
use crate::strike::Strike;
use crate::time::{SUBTICKS_PER_SECOND, SimDuration};
use crate::world::tie::Haul;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DamageKind {
    Physical,
    Magic,
    True,
}

/// Raw damage before mitigation: `base + ad_ratio × AD + ap_ratio × AP` (02 §5 step 1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Damage {
    pub kind: DamageKind,
    pub base: f32,
    pub ad_ratio: f32,
    pub ap_ratio: f32,
}

impl Damage {
    pub const NONE: Damage = Damage { kind: DamageKind::Magic, base: 0.0, ad_ratio: 0.0, ap_ratio: 0.0 };

    pub fn raw(&self, attack_damage: f32, ability_power: f32) -> f32 {
        self.base + self.ad_ratio * attack_damage + self.ap_ratio * ability_power
    }
}

/// Crowd control applied on hit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cc {
    None,
    /// No moving, casting or attacking; interrupts casts and attack windups.
    Stun(SimDuration),
    /// No moving or dashing; casting, attacking and blinking still work.
    Root(SimDuration),
    /// Airborne: like a stun (tenacity will not shorten it, 02 §9).
    Knockup(SimDuration),
    /// Pulled toward the caster until `to` units from it (center to center), stunned on the way and
    /// for `hold` after it.
    Pull {
        to: u16,
        hold: SimDuration,
    },
    /// Slower movement by `pct` percent (the strongest slow applies, 02 §9). Not hard CC.
    Slow {
        pct: u8,
        duration: SimDuration,
    },
    /// Knocked `distance` units away from the blow, airborne on the way. Stopped by a wall it's
    /// stunned `wall` longer, and `hold` longer anywhere else; with `through` it goes through walls
    /// instead (25 §4.1).
    Push {
        distance: u16,
        wall: SimDuration,
        hold: SimDuration,
        through: bool,
    },
}

impl Cc {
    pub fn is_hard(self) -> bool {
        matches!(self, Cc::Stun(_) | Cc::Root(_) | Cc::Knockup(_) | Cc::Pull { .. } | Cc::Push { .. })
    }
}

/// D10 classes: the fraction of max range at which the reaction rule must hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReactionClass {
    HardCc,
    Burst,
    Poke,
    /// Not dodge-intended (self-casts, movement).
    None,
}

impl ReactionClass {
    pub fn range_fraction(self) -> Option<f32> {
        match self {
            ReactionClass::HardCc => Some(0.8),
            ReactionClass::Burst => Some(0.9),
            ReactionClass::Poke => Some(1.0),
            ReactionClass::None => None,
        }
    }
}

/// The D10 reaction check (03a §8): time a centered target needs to react and walk out of a
/// shape of half-width `half_width`, assuming 0.25 s human reaction, 0.17 s network allowance,
/// and a 65 u / 335 u/s champion.
pub fn reaction_needed(half_width: f32) -> f32 {
    0.25 + 0.17 + (half_width + 65.0) / 335.0
}

fn secs(d: SimDuration) -> f32 {
    d.0 as f32 / SUBTICKS_PER_SECOND as f32
}

/// A linear skillshot: windup (caster rooted), then a missile that stops at the first enemy
/// unit it touches, damages it and applies its CC.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LineSkillshot {
    pub windup: SimDuration,
    /// Units per second.
    pub speed: f32,
    /// Half the ability's `width`.
    pub radius: f32,
    pub range: f32,
    pub damage: Damage,
    pub cc: Cc,
    /// How it flies, beyond straight ahead (25 §4.2).
    pub flight: Flight,
}

impl LineSkillshot {
    pub fn reaction_needed(&self) -> f32 {
        reaction_needed(self.radius)
    }

    /// Time from cast start until the missile reaches distance `d`.
    pub fn reaction_time(&self, d: f32) -> f32 {
        secs(self.windup) + crate::flight::time_to(self.speed, self.flight.accel, d)
    }
}

/// A delayed ground AoE: windup (rooted), then a circle that detonates `delay` later and hits
/// every enemy unit overlapping it at that instant. The telegraph is visible the whole time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DelayedArea {
    pub windup: SimDuration,
    /// Max distance from the caster to the circle's center (farther targets are clamped).
    pub range: f32,
    pub radius: f32,
    pub delay: SimDuration,
    pub damage: Damage,
    pub cc: Cc,
    /// After detonating, the area may linger and strike again (damage over time).
    pub pulses: Pulses,
}

/// A lingering area's further strikes: `count` more, `every` apart after the detonation, each
/// dealing `share` of the detonation's damage and applying `cc` to everyone inside then.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pulses {
    pub count: u8,
    pub every: SimDuration,
    pub share: f32,
    pub cc: Cc,
}

impl Pulses {
    pub const NONE: Pulses = Pulses { count: 0, every: SimDuration(0), share: 0.0, cc: Cc::None };

    /// Detonation to the last strike.
    pub fn span(&self) -> SimDuration {
        SimDuration(self.every.0 * self.count as u64)
    }
}

impl DelayedArea {
    /// Walking out of a centered circle takes `(radius + 65) / 335` (03a §8).
    pub fn reaction_needed(&self) -> f32 {
        reaction_needed(self.radius)
    }

    pub fn reaction_time(&self) -> f32 {
        secs(self.windup) + secs(self.delay)
    }
}

/// A channeled beam (Vel'Koz-like, but it stops on the first enemy): windup (rooted, the aim
/// shown to everyone), then for `duration` the caster holds a beam of half-width `radius` and
/// length `range` along the aim, striking the first enemy unit on it every `every`, starting at
/// the fire instant. `damage` is the whole channel's; each strike deals an equal share. Being
/// stunned, knocked up, pulled or killed ends it (roots don't); the caster can't act meanwhile.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Beam {
    pub windup: SimDuration,
    pub range: f32,
    pub radius: f32,
    pub duration: SimDuration,
    pub every: SimDuration,
    pub damage: Damage,
    pub cc: Cc,
    /// The caster flies backwards at this speed while it fires, over walls (0: stands still).
    pub recoil: f32,
}

impl Beam {
    /// Strikes in a full channel: one at fire, then one every `every` through `duration`.
    pub fn strikes(&self) -> u32 {
        (self.duration.0 / self.every.0.max(1)) as u32 + 1
    }

    pub fn reaction_needed(&self) -> f32 {
        reaction_needed(self.radius)
    }

    /// The beam is instant along its length: the windup is all the warning there is.
    pub fn reaction_time(&self) -> f32 {
        secs(self.windup)
    }
}

/// A dash toward a point at fixed speed: ignores units, slides along walls (D11). With a veil,
/// it leaves a cloud where it lands that hides its caster (`veil`, Shade's Veil Step).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dash {
    pub range: f32,
    pub speed: f32,
    pub veil: crate::veil::VeilSpec,
    /// Passes through walls, coming down on the far side when that's near enough.
    pub through: bool,
    /// On touching a wall it follows the wall's contour, up to this far in all (0: slides).
    pub skim: f32,
    /// Its recast opens only on landing beside a unit, any unit (within [`HOP_REACH`]).
    pub hop: bool,
}

impl Dash {
    pub const fn plain(range: f32, speed: f32) -> Dash {
        Dash { range, speed, veil: crate::veil::VeilSpec::NONE, through: false, skim: 0.0, hop: false }
    }
}

/// How near a landing must be to a unit's edge to earn the next hop.
pub const HOP_REACH: f32 = 110.0;

/// Raising stone (25 §4.1): a wall that stands for a while.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Raise {
    pub windup: SimDuration,
    /// Max distance to its middle; ignored when it runs `along` the aim.
    pub range: f32,
    pub length: f32,
    /// Half its thickness.
    pub radius: f32,
    /// From fire until it stands.
    pub delay: SimDuration,
    pub duration: SimDuration,
    /// Runs out from the caster along the aim, not across it.
    pub along: bool,
    /// It rises in this many sections, `stagger` apart.
    pub sections: u8,
    pub stagger: SimDuration,
    /// The caster rides its crest to the far end (any move order hops off).
    pub ride: bool,
    /// Stops the other team's missiles.
    pub stops_shots: bool,
    /// Dealt to whoever stands where a section rises, with `cc`.
    pub damage: Damage,
    pub cc: Cc,
}

/// A one-way passage through anything (25 §4.1), from the caster along the aim.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Passage {
    pub windup: SimDuration,
    pub range: f32,
    /// The mouth's size.
    pub radius: f32,
    pub delay: SimDuration,
    pub duration: SimDuration,
    /// How fast it carries whoever steps in.
    pub speed: f32,
    /// A shield for allies who take it.
    pub shield: f32,
}

/// A thing hung in the air that sends its owner's shots at the nearest enemy (25 §4.1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mirror {
    pub windup: SimDuration,
    pub range: f32,
    pub radius: f32,
    pub delay: SimDuration,
    pub duration: SimDuration,
    pub reach: f32,
    pub amp: f32,
    pub uses: u8,
}

/// Mist along the wall nearest the cursor (25 §4.1): clouds that hide their caster like a veil.
/// With no wall within `reach` of the cursor it's one cloud there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mist {
    pub range: f32,
    pub reach: f32,
    pub clouds: u8,
    pub gap: f32,
    pub radius: f32,
    pub duration: SimDuration,
}

/// Bracing: takes less damage and stores what it takes; at the end, or on a recast, it bursts out
/// around the caster.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Brace {
    pub duration: SimDuration,
    /// Percent less damage taken meanwhile.
    pub reduction: u8,
    /// Share of the damage taken that joins the burst.
    pub stored: f32,
    /// At most this much of it.
    pub cap: f32,
    pub radius: f32,
    pub damage: Damage,
    pub cc: Cc,
}

/// An instant teleport toward a point, landing short of walls.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blink {
    pub range: f32,
    /// What it leaves behind.
    pub left: crate::bonds::Left,
}

/// A self shield that absorbs damage of any kind until it expires.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shield {
    pub amount: f32,
    pub duration: SimDuration,
}

/// Heal and/or shield the allied champion closest to the cursor (within `range` of the caster and
/// [`SUPPORT_PICK`] of the cursor), else the caster. `range` 0 = always the caster.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Support {
    pub range: f32,
    pub heal: f32,
    pub heal_ap: f32,
    /// Share of the target's missing health healed on top.
    pub heal_missing: f32,
    pub shield: f32,
    pub shield_ap: f32,
    pub duration: SimDuration,
}

/// How close to the cursor an ally (support effects) or enemy (lunges) must be to be picked.
pub const SUPPORT_PICK: f32 = 250.0;
pub const LUNGE_PICK: f32 = 150.0;

/// A dash onto the enemy champion or minion closest to the cursor (within [`LUNGE_PICK`] of it,
/// in range), ending at its edge with a strike: damage and CC. No valid enemy: no cast.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lunge {
    pub range: f32,
    pub speed: f32,
    pub damage: Damage,
    pub cc: Cc,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Effect {
    Line(LineSkillshot),
    /// A delayed ground area; `range` 0 centers it on the caster.
    Area(DelayedArea),
    Dash(Dash),
    Blink(Blink),
    Shield(Shield),
    Support(Support),
    Lunge(Lunge),
    /// True damage to the monster or enemy minion nearest the cursor (Claim).
    Claim(Claim),
    /// A channeled beam along the aim.
    Beam(Beam),
    /// A shape in front of the caster, hit at one instant after a windup (25 §4.3).
    Strike(Strike),
    /// A wall raised for a while.
    Raise(Raise),
    /// A tunnel.
    Passage(Passage),
    /// A mirror for the caster's shots.
    Mirror(Mirror),
    /// Mist along a wall.
    Mist(Mist),
    /// A brace that stores damage and gives it back.
    Brace(Brace),
    /// A spell shield that answers what it blocks (25: Rook's Counter-Toll).
    Guard(Guard),
    /// Another shape for a while: reach, stats, a bank of damage, flight (25).
    Form(FormSpec),
    /// Doubles of the caster that everyone else takes for it (25: Shade's Straw Double).
    Effigy(Effigy),
    /// Trade places with one's own effigy nearest the cursor.
    Trade(Trade),
    /// Pull one's puppets to a point (25: Marrow's Strings).
    Strings(crate::bonds::Strings),
    /// Ride inside an ally.
    Ride(crate::bonds::Ride),
    /// Call an ally over, and throw them on.
    Call(crate::bonds::Call),
    Throw(crate::bonds::Throw),
    /// Take an enemy's ultimate.
    Steal(crate::bonds::Steal),
    /// An anchor, and the ground around it (`crate::anchor`).
    Moor(crate::anchor::Moor),
    HaulIn(crate::anchor::HaulIn),
    Hold(crate::anchor::Hold),
    Tide(crate::anchor::Tide),
    Turn(crate::anchor::Turn),
    /// Pull the caster's threads tight.
    Haul(Haul),
    /// A recast stage whose release is special to the ability it follows (25).
    Release,
}

impl Effect {
    /// How long the caster winds up before it fires; `None` for what happens at once.
    pub fn windup(&self) -> Option<SimDuration> {
        match self {
            Effect::Line(s) => Some(s.windup),
            Effect::Area(s) => Some(s.windup),
            Effect::Beam(s) => Some(s.windup),
            Effect::Strike(s) => Some(s.windup),
            Effect::Raise(s) => Some(s.windup),
            Effect::Passage(s) => Some(s.windup),
            Effect::Mirror(s) => Some(s.windup),
            Effect::Moor(s) => Some(s.windup),
            Effect::Haul(s) => Some(s.windup),
            _ => None,
        }
        .filter(|w| w.0 > 0)
    }

    /// The damage it deals, if it's a kind that deals any.
    pub fn damage_mut(&mut self) -> Option<&mut Damage> {
        Some(match self {
            Effect::Line(s) => &mut s.damage,
            Effect::Area(s) => &mut s.damage,
            Effect::Beam(s) => &mut s.damage,
            Effect::Lunge(l) => &mut l.damage,
            Effect::Guard(g) => &mut g.damage,
            Effect::Effigy(e) => &mut e.damage,
            Effect::Strike(s) => &mut s.damage,
            Effect::Raise(r) => &mut r.damage,
            Effect::Brace(b) => &mut b.damage,
            Effect::Strings(s) => &mut s.damage,
            Effect::Throw(t) => &mut t.damage,
            Effect::Moor(m) => &mut m.damage,
            Effect::Haul(h) => &mut h.damage,
            _ => return None,
        })
    }

    /// Its damage, healing and shielding times `k`.
    pub fn scale(&mut self, k: f32) {
        match self {
            Effect::Passage(p) => p.shield *= k,
            Effect::Ride(r) => {
                r.shield *= k;
                r.shield_ap *= k;
            }
            Effect::Blink(b) => {
                b.left.damage.base *= k;
                b.left.damage.ap_ratio *= k;
                b.left.damage.ad_ratio *= k;
            }
            Effect::Shield(s) => s.amount *= k,
            Effect::Support(s) => {
                for v in [&mut s.heal, &mut s.heal_ap, &mut s.heal_missing, &mut s.shield, &mut s.shield_ap] {
                    *v *= k;
                }
            }
            _ => {}
        }
        if let Some(d) = self.damage_mut() {
            d.base *= k;
            d.ad_ratio *= k;
            d.ap_ratio *= k;
        }
    }
}

/// Guard: until `duration` is over, the next enemy ability that would touch the caster does
/// nothing to it, and the guard answers: a ring of `radius` that strikes with `damage` and `cc`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Guard {
    pub duration: SimDuration,
    pub radius: f32,
    pub damage: Damage,
    pub cc: Cc,
}

/// A form: what changes while it lasts. Shares are in percent; 0 is no change.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FormSpec {
    pub duration: SimDuration,
    /// Added attack range.
    pub reach: f32,
    pub attack_damage_pct: u8,
    pub attack_speed_pct: u8,
    /// Armor and magic resist.
    pub resist_pct: u8,
    pub speed_pct: u8,
    /// Areas and strikes this much larger.
    pub wide_pct: u8,
    /// This much of the damage dealt to champions is banked, for a `Rider::Bank` to release.
    pub bank_pct: u8,
    /// This much less armor and magic resist.
    pub frail_pct: u8,
    /// Over walls and units.
    pub flying: bool,
}

impl FormSpec {
    pub const NONE: FormSpec = FormSpec {
        duration: SimDuration(0),
        reach: 0.0,
        attack_damage_pct: 0,
        attack_speed_pct: 0,
        resist_pct: 0,
        speed_pct: 0,
        wide_pct: 0,
        bank_pct: 0,
        frail_pct: 0,
        flying: false,
    };
}

/// Effigies: `count` doubles of the caster. One walks on along the caster's own path from where
/// it stands, or with a `range` stands still where it's thrown; more stand in a ring of
/// `scatter` around the point aimed at, the caster in one of the places itself. They fall to
/// little damage, or at `duration`, and burst when they go.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Effigy {
    /// How far from the caster the ring, or a double thrown ahead, may stand (0: where the caster
    /// is).
    pub range: f32,
    pub count: u8,
    pub scatter: f32,
    pub duration: SimDuration,
    /// The burst when one goes.
    pub radius: f32,
    pub damage: Damage,
    pub cc: Cc,
}

/// Trade places with an effigy within `range`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Trade {
    pub range: f32,
}

/// Which of an ability's effects a cast is: the base one, a recast stage or the empowered one.
/// `ON_BEAT` is a flag on top (the recast landed on the beat).
pub mod variant {
    pub const BASE: u8 = 0;
    pub const STAGE_1: u8 = 1;
    pub const STAGE_2: u8 = 2;
    pub const EMPOWERED: u8 = 3;
    pub const ON_BEAT: u8 = 4;

    /// The effect's part, without the beat.
    pub fn effect(v: u8) -> u8 {
        v & 3
    }

    /// What clips, effects and sounds call `slot`'s ability cast as `v`: `q`, a recast's `q2`
    /// and `q3`, the empowered `q4` (`d` and `f` have only themselves).
    pub fn action(slot: u8, v: u8) -> &'static str {
        const NAMES: [[&str; 4]; 6] = [
            ["q", "q2", "q3", "q4"],
            ["w", "w2", "w3", "w4"],
            ["e", "e2", "e3", "e4"],
            ["r", "r2", "r3", "r4"],
            ["d"; 4],
            ["f"; 4],
        ];
        NAMES.get(slot as usize).map_or("", |n| n[effect(v) as usize])
    }

    /// The slot and variant an action's name is for.
    pub fn of_action(name: &str) -> Option<(u8, u8)> {
        (0..6).flat_map(|s| (0..4).map(move |v| (s, v))).find(|&(s, v)| action(s, v) == name)
    }
}

/// Follow-up casts (25 §3): after the ability is cast it can be cast again, as the next of
/// `steps`, within `window` of the last cast; the cooldown runs from the first.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Recast {
    pub steps: [Option<Effect>; 2],
    pub window: SimDuration,
    /// The earliest the next step may be cast after the last one.
    pub gap: SimDuration,
    /// A step cast from `beat_from` to `beat_to` after the last one lands **on the beat**: it
    /// strikes `beat_amp` times as hard (0, 0: there's no beat).
    pub beat_from: SimDuration,
    pub beat_to: SimDuration,
    pub beat_amp: f32,
}

impl Recast {
    pub const NONE: Recast = Recast {
        steps: [None; 2],
        window: SimDuration(0),
        gap: SimDuration(0),
        beat_from: SimDuration(0),
        beat_to: SimDuration(0),
        beat_amp: 1.0,
    };

    pub fn count(&self) -> u8 {
        self.steps.iter().flatten().count() as u8
    }

    pub fn has_beat(&self) -> bool {
        self.beat_to.0 > 0
    }
}

/// A small part added to an ability (25 §3). Some happen to the caster on casting, some to
/// what the ability hits.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Rider {
    None,
    /// On cast: unseen by the enemy, except from up close, until it ends or the caster acts;
    /// `haste_pct` faster meanwhile.
    Stealth {
        duration: SimDuration,
        haste_pct: u8,
    },
    /// On cast: faster for a while.
    Haste {
        pct: u8,
        duration: SimDuration,
    },
    /// On cast: the caster's effigies (and puppets) do it too, from where they stand, for
    /// `share_pct` % of the damage.
    Mirror {
        share_pct: u8,
    },
    /// On cast: the damage banked by a form is added, and the form ends.
    Bank,
    /// Once it fires: the caster takes this form.
    Form(FormSpec),
    /// On hit: `slot`'s cooldown is `duration` shorter, once a cast, if it hit a champion.
    Refund {
        slot: u8,
        duration: SimDuration,
    },
    /// Where its area goes off, the caster's bones get up as puppets for `duration`; their blows
    /// deal `share_pct` % of the caster's ability power on top of their own.
    Wake {
        duration: SimDuration,
        share_pct: u8,
    },
    /// On hit: a champion who dies within `duration` gets up for the caster, for `rise`, with
    /// `share_pct` % of its health and blows.
    Doom {
        duration: SimDuration,
        rise: SimDuration,
        share_pct: u8,
    },
    /// On hit: a champion's soul comes out, and stands beside the caster for `duration`. Of what
    /// it suffers, the champion suffers `share_pct` %. More than `tear` away it tears: the
    /// champion is slowed.
    Soul {
        duration: SimDuration,
        share_pct: u8,
        tear: u16,
        slow_pct: u8,
        slow: SimDuration,
    },
    /// The shot heals the allied champions it passes.
    Mend {
        heal: f32,
        heal_ap: f32,
    },
    /// A line that carries a thread (`world::tie`): its end stays in the first enemy hit, or in
    /// the ground where it ends, for `duration`. The recast line ties whoever it hits to that end,
    /// or that enemy to the wall it strikes. Two tied enemies share `share_pct` % of what
    /// champions do to either, until they're `reach` apart; one tied to a spot can't get farther
    /// from it for `nail`.
    Thread {
        duration: SimDuration,
        nail: SimDuration,
        reach: u16,
        share_pct: u8,
        /// A champion who strikes somebody on it is healed by this much of the blow.
        feed_pct: u8,
    },
    /// A `Support` that ties the ally to the caster, and its recast to another ally: `share_pct` %
    /// of what either suffers the other suffers instead.
    Bind {
        duration: SimDuration,
        reach: u16,
        share_pct: u8,
    },
    /// A line that flies on to the first champion and drops a knot there: `delay` later threads
    /// run to every enemy champion within `radius`. They share `share_pct` % of their hurt, and
    /// can't walk out.
    Knot {
        delay: SimDuration,
        duration: SimDuration,
        radius: u16,
        share_pct: u8,
        feed_pct: u8,
    },
}

/// Riders an ability can carry.
pub const RIDERS: usize = 4;
pub type Riders = [Rider; RIDERS];
pub const NO_RIDERS: Riders = [Rider::None; RIDERS];

/// Claim (the jungler's utility spell, Smite-like): true damage to the monster or enemy minion
/// closest to the cursor, within `range` of the caster and [`CLAIM_PICK`] of the cursor.
/// `upgraded` once the caster has taken enough big monsters (`jungle::CLAIM_UPGRADE_CAMPS`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Claim {
    pub range: f32,
    pub damage: f32,
    pub upgraded: f32,
}

/// How far from the cursor Claim looks for its target.
pub const CLAIM_PICK: f32 = 250.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ability {
    pub name: &'static str,
    /// Cooldown at rank 1.
    pub cooldown: SimDuration,
    pub effect: Effect,
    pub reaction: ReactionClass,
    /// What each rank past the first adds (M2: ranks 1–5, ultimates 1–3).
    pub per_rank: RankScaling,
    /// Delivery transformers this ability accepts (augments, M3).
    pub transforms: Transforms,
    /// Follow-up casts (25 §3).
    pub recast: Recast,
    /// The ability as it is when the furnace is full (`Passive::Furnace`), or while the anchor is
    /// planted (`Passive::DeadWeight`: it starts from there): instead of `effect`.
    pub empowered: Option<Effect>,
    pub riders: Riders,
    /// What the numbers can't say, for the tooltip ("" for none).
    pub blurb: &'static str,
}

/// Delivery transformers an ability accepts (04 §4, 06 §3): augments that multiply, repeat or
/// widen abilities only change the ones that allow it. Not every ability makes sense tripled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Transforms(pub u8);

impl Transforms {
    pub const NONE: Transforms = Transforms(0);
    /// Fire extra projectiles in a spread.
    pub const MULTISHOT: u8 = 1;
    /// Repeat after a delay at reduced power.
    pub const ECHO: u8 = 2;
    /// Wider projectiles, larger areas.
    pub const WIDE: Transforms = Transforms(4);
    /// Most line skillshots: all three.
    pub const LINE: Transforms = Transforms(1 | 2 | 4);
    /// Ground areas: repeat and grow.
    pub const AREA: Transforms = Transforms(2 | 4);

    pub fn accepts(self, transform: u8) -> bool {
        self.0 & transform != 0
    }
}

/// Per-rank growth of an ability: more base damage, a shorter cooldown.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RankScaling {
    pub damage: f32,
    pub cooldown: SimDuration,
}

impl RankScaling {
    pub const NONE: RankScaling = RankScaling { damage: 0.0, cooldown: SimDuration(0) };
}

impl Ability {
    /// An ability with nothing on top: what most start from.
    pub const PLAIN: Ability = Ability {
        name: "",
        cooldown: SimDuration(0),
        effect: Effect::Release,
        reaction: ReactionClass::None,
        per_rank: RankScaling::NONE,
        transforms: Transforms::NONE,
        recast: Recast::NONE,
        empowered: None,
        riders: NO_RIDERS,
        blurb: "",
    };

    /// The effect cast variant `v` has (`variant`); the base one if there's no such variant.
    pub fn effect_of(&self, v: u8) -> Effect {
        match variant::effect(v) {
            variant::EMPOWERED => self.empowered,
            variant::BASE => None,
            step => self.recast.steps[step as usize - 1],
        }
        .unwrap_or(self.effect)
    }

    /// The ability as variant `v` casts it.
    pub fn at(&self, v: u8) -> Ability {
        Ability { effect: self.effect_of(v), ..*self }
    }

    /// Every effect it can have: the base, the recast stages, the empowered one.
    pub fn effects(&self) -> impl Iterator<Item = (u8, Effect)> + '_ {
        [
            Some((variant::BASE, self.effect)),
            self.recast.steps[0].map(|e| (variant::STAGE_1, e)),
            self.recast.steps[1].map(|e| (variant::STAGE_2, e)),
            self.empowered.map(|e| (variant::EMPOWERED, e)),
        ]
        .into_iter()
        .flatten()
    }

    pub fn effects_mut(&mut self) -> impl Iterator<Item = &mut Effect> {
        std::iter::once(&mut self.effect).chain(self.recast.steps.iter_mut().flatten()).chain(self.empowered.iter_mut())
    }

    pub fn has(&self, f: impl Fn(&Rider) -> bool) -> bool {
        self.riders.iter().any(f)
    }

    /// Cooldown at `rank` (1-based; rank 0 is treated as 1).
    pub fn cooldown_at(&self, rank: u8) -> SimDuration {
        let steps = rank.max(1) as u64 - 1;
        SimDuration(self.cooldown.0.saturating_sub(self.per_rank.cooldown.0 * steps))
    }

    /// Extra base damage at `rank` over rank 1.
    pub fn bonus_damage_at(&self, rank: u8) -> f32 {
        self.per_rank.damage * (rank.max(1) - 1) as f32
    }

    /// What happens after the ability fires, when cast from `slot` (10 §4.2 defaults *(start)*,
    /// by effect kind; per-ability tuning comes with the pilots).
    pub fn timing(&self, slot: u8) -> Timing {
        let ms = SimDuration::from_millis;
        if slot >= 4 {
            return Timing::NONE; // utility spells: instant, nothing to recover from
        }
        match self.effect {
            Effect::Strike(s) => {
                // The blow is held, longer after a heavy one.
                let heavy = s.windup >= ms(500);
                Timing { follow_through: ms(if heavy { 350 } else { 220 }), hard_lock: ms(80), mobile: false }
            }
            Effect::Raise(r) if r.ride => Timing::NONE,
            Effect::Line(_) | Effect::Area(_) | Effect::Raise(_) if slot == 3 => {
                Timing { follow_through: ms(350), hard_lock: ms(150), mobile: false }
            }
            Effect::Line(_)
            | Effect::Area(_)
            | Effect::Raise(_)
            | Effect::Passage(_)
            | Effect::Moor(_)
            | Effect::Haul(_) => Timing { follow_through: ms(200), ..Timing::NONE },
            Effect::Dash(_) | Effect::Lunge(_) => Timing { follow_through: ms(80), ..Timing::NONE },
            // The channel is the follow-through, all of it locked; a short recovery after.
            Effect::Beam(b) => {
                let channel = SimDuration(b.duration.0 + ms(250).0);
                Timing { follow_through: channel, hard_lock: b.duration, mobile: false }
            }
            Effect::Blink(_)
            | Effect::Shield(_)
            | Effect::Support(_)
            | Effect::Claim(_)
            | Effect::Mirror(_)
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
            | Effect::Release => Timing { mobile: true, ..Timing::NONE },
        }
    }
}

/// An action's phases after its windup (10 §4.1): `fire → follow-through → end`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timing {
    /// Fire (or a dash's landing) to the end of the action: a **soft lock**. The caster stays
    /// put; a move, attack-move, stop or new cast ends it at once with no loss, while an attack
    /// order waits for it. A caster still walking somewhere when it fires skips it.
    pub follow_through: SimDuration,
    /// The start of the follow-through that nothing ends early (casts are buffered).
    pub hard_lock: SimDuration,
    /// The caster keeps moving during the windup (upper-body casts).
    pub mobile: bool,
}

impl Timing {
    pub const NONE: Timing = Timing { follow_through: SimDuration(0), hard_lock: SimDuration(0), mobile: false };
}

/// Ability slots on the wire and in the cooldown array: Q W E R, then utility spells D F.
pub const SLOTS: usize = 6;
pub const SLOT_NAMES: [&str; SLOTS] = ["Q", "W", "E", "R", "D", "F"];

/// Utility spell: Blink (01 §10).
pub const BLINK: Ability = Ability {
    name: "Blink",
    cooldown: SimDuration::from_millis(300_000),
    effect: Effect::Blink(Blink { range: 400.0, left: crate::bonds::Left::NONE }),
    reaction: ReactionClass::None,
    per_rank: RankScaling::NONE,
    transforms: Transforms::NONE,
    ..Ability::PLAIN
};

/// Utility spell: Barrier (01 §10; R01 §5 shows it lasting ~2.2 s).
pub const BARRIER: Ability = Ability {
    name: "Barrier",
    cooldown: SimDuration::from_millis(180_000),
    effect: Effect::Shield(Shield { amount: 150.0, duration: SimDuration::from_millis(2500) }),
    reaction: ReactionClass::None,
    per_rank: RankScaling::NONE,
    transforms: Transforms::NONE,
    ..Ability::PLAIN
};

/// Claim (01 §10): the utility spell junglers take in Barrier's place.
pub const CLAIM: Ability = Ability {
    name: "Claim",
    cooldown: SimDuration::from_millis(15_000),
    effect: Effect::Claim(Claim { range: 500.0, damage: 600.0, upgraded: 900.0 }),
    reaction: ReactionClass::None,
    per_rank: RankScaling::NONE,
    transforms: Transforms::NONE,
    ..Ability::PLAIN
};

/// The F-slot utility spells a champion can take (`Progress::spell_f`).
pub const SPELL_BARRIER: u8 = 0;
pub const SPELL_CLAIM: u8 = 1;

/// The dodge-rig turret's shot (03 §14): a line missile timed like a hard-CC skillshot, on a
/// steady cadence. It neither damages nor stuns: a hit shows the impact flash and counts in
/// the playtest stats, and the tester keeps moving (chained stuns made the next shots
/// undodgeable and skewed the dodge data).
pub const TURRET_SHOT: Ability = Ability {
    name: "Turret shot",
    cooldown: SimDuration::from_millis(1200),
    effect: Effect::Line(LineSkillshot {
        windup: SimDuration::from_millis(250),
        speed: 1600.0,
        radius: 35.0,
        range: 1100.0,
        damage: Damage::NONE,
        cc: Cc::None,
        flight: Flight::NONE,
    }),
    reaction: ReactionClass::HardCc,
    per_rank: RankScaling::NONE,
    transforms: Transforms::NONE,
    ..Ability::PLAIN
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turret_shot_passes_the_d10_rule_for_hard_cc() {
        let Effect::Line(s) = TURRET_SHOT.effect else { panic!() };
        assert_eq!(s.windup.0, 480);
        assert!(s.reaction_time(0.8 * s.range) >= s.reaction_needed());
    }

    #[test]
    fn damage_ratios() {
        let d = Damage { kind: DamageKind::Physical, base: 40.0, ad_ratio: 1.1, ap_ratio: 0.5 };
        assert!((d.raw(100.0, 20.0) - 160.0).abs() < 1e-4);
    }
}
