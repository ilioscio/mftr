//! Delayed ground areas, channeled beams and basic-attack bolts: tracking and display
//! timelines (03a §7).
//!
//! - **Areas:** enemy telegraphs are drawn on `T_input` from the first event, so the
//!   detonation you see is when the server judges it against your own (predicted) position.
//!   Own areas appear at once from prediction (also on `T_input`); allied ones on `T_interp`.
//! - **Lingering areas** (damage over time) stay drawn, detonated, until their last strike.
//! - **Beams** are drawn from their caster along the aim, to where the first enemy stands as
//!   drawn (the server's own hits say what was struck). Own beams on `T_input`, others on
//!   `T_interp`; an interrupted beam stops where the server says.
//! - **Bolts** are homing and not dodgeable, so they only need to look right: own bolts leave
//!   the hand on `T_input` (predicted), everyone else's fly on `T_interp`. All of them aim at
//!   wherever the target is drawn.
//!
//! What the server decides by itself (a guard's answer, a double's burst) goes off at once, and is
//! over on `T_input` by the time its event is here: half the round trip and a tick at least. So a
//! detonation is shown for `FLASH_SECONDS` from when we're told of it, if that's later.
//!
//! Damage is never predicted: health changes and numbers come from the server.

use crate::missiles::Side;
use mftr_sim::{Area, Bolt, Channel, SUBTICKS, SimTime, Team, UnitId, Vec2};
use std::collections::BTreeMap;

/// How long a detonation flash stays visible (seconds).
const FLASH_SECONDS: f64 = 0.2;
/// Own predictions the server never confirms (a rejected cast) are dropped after this.
const STALE_SECONDS: f64 = 1.0;

fn st(ticks: f64) -> f64 {
    ticks * SUBTICKS as f64
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AreaRender {
    /// Server id, or `u32::MAX - (cast_seq << 4 | shot)` for an own area not yet confirmed.
    pub key: u32,
    pub side: Side,
    pub center: Vec2,
    pub radius: f32,
    /// 0 at the telegraph's start, 1 at detonation (the inside fills toward it, 05 §1).
    pub progress: f32,
    /// Showing the detonation flash.
    pub detonated: bool,
    /// How often it has struck again since, if it goes on (`Pulses`): white-hot Flashover burns.
    pub pulses: u32,
    /// Stuns, roots, knocks up or pulls (drawn with the hard-CC accent).
    pub hard_cc: bool,
    /// The caster (its champion's VFX, A4b).
    pub owner: UnitId,
    pub slot: u8,
    pub variant: u8,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BeamRender {
    pub key: u32,
    pub side: Side,
    pub origin: Vec2,
    pub dir: Vec2,
    /// From the origin to where it stops: the first enemy on it, else its full range.
    pub length: f32,
    pub radius: f32,
    pub owner: UnitId,
    pub slot: u8,
    pub variant: u8,
    /// Strikes so far, counting the first (a new one starts a pulse of light).
    pub strikes: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoltRender {
    pub key: u32,
    pub side: Side,
    pub pos: Vec2,
    pub dir: Vec2,
    /// The attacker (its champion's VFX, A4b).
    pub owner: UnitId,
    /// How often it has bounced on.
    pub leg: u8,
}

#[derive(Clone, Copy, Debug)]
struct TrackedBolt {
    b: Bolt,
    side: Side,
    landed: Option<SimTime>,
}

#[derive(Default)]
pub struct EffectBook {
    /// With the local time we were told of each; -infinity if we had already shown it, predicted.
    areas: BTreeMap<u32, (Area, Side, f64)>,
    /// Own areas predicted locally, by cast sequence.
    predicted_areas: BTreeMap<(u32, u8), Area>,
    bolts: BTreeMap<u32, TrackedBolt>,
    /// Beams, with the instant they were interrupted, if they were.
    beams: BTreeMap<u32, (Channel, Side, Option<SimTime>)>,
    /// Own bolts predicted locally, by launch instant.
    predicted_bolts: BTreeMap<SimTime, Bolt>,
}

fn side_of(owner: UnitId, team: Team, own_unit: UnitId, own_team: Team) -> Side {
    if owner == own_unit {
        Side::Own
    } else if team == own_team {
        Side::Ally
    } else {
        Side::Enemy
    }
}

impl EffectBook {
    pub fn predict_area(&mut self, a: Area) {
        self.predicted_areas.insert((a.cast_seq, a.shot), a);
    }

    pub fn predicted_area_count(&self) -> usize {
        self.predicted_areas.len()
    }

    pub fn predict_bolt(&mut self, b: Bolt) {
        self.predicted_bolts.insert(b.launched_at, b);
    }

    pub fn on_area(&mut self, a: Area, own_unit: UnitId, own_team: Team, now: f64) {
        let side = side_of(a.owner, a.team, own_unit, own_team);
        let shown = side == Side::Own && self.predicted_areas.remove(&(a.cast_seq, a.shot)).is_some();
        self.areas.insert(a.id, (a, side, if shown { f64::NEG_INFINITY } else { now }));
    }

    pub fn on_beam(&mut self, c: Channel, own_unit: UnitId, own_team: Team) {
        let side = side_of(c.owner, c.team, own_unit, own_team);
        self.beams.insert(c.id, (c, side, None));
    }

    pub fn on_beam_interrupted(&mut self, id: u32, at: SimTime) {
        if let Some(b) = self.beams.get_mut(&id) {
            b.2 = Some(at);
        }
    }

    pub fn on_bolt(&mut self, b: Bolt, own_unit: UnitId, own_team: Team) {
        let side = side_of(b.owner, b.team, own_unit, own_team);
        if side == Side::Own {
            self.predicted_bolts.remove(&b.launched_at);
        }
        self.bolts.insert(b.id, TrackedBolt { b, side, landed: None });
    }

    pub fn on_bolt_landed(&mut self, id: u32, at: SimTime) {
        if let Some(t) = self.bolts.get_mut(&id) {
            t.landed = Some(at);
        }
    }

    /// Keep own predictions made up to `keep_through` (later ones are re-created by
    /// re-simulation) and not older than `stale_before`.
    pub fn prune_predicted(&mut self, keep_through: SimTime, stale_before: SimTime) {
        self.predicted_areas.retain(|_, a| a.spawn_at <= keep_through && a.spawn_at >= stale_before);
        self.predicted_bolts.retain(|_, b| b.launched_at <= keep_through && b.launched_at >= stale_before);
    }

    /// Forget what has ended on every timeline (`t_interp`, in fractional ticks, is the latest).
    /// `local` is now, on the clock `on_area` was told.
    pub fn forget_before(&mut self, t_interp: f64, local: f64) {
        let now = st(t_interp);
        let flash = st(FLASH_SECONDS * 30.0);
        self.areas.retain(|_, (a, _, told)| now < a.end_at().0 as f64 + flash || local - *told < FLASH_SECONDS);
        self.beams.retain(|_, (c, ..)| now < c.end_at.0 as f64 + st(30.0));
        self.bolts.retain(|_, t| t.landed.is_none_or(|l| now < l.0 as f64 + st(1.0)));
        let stale = SimTime(st(t_interp - STALE_SECONDS * 30.0).max(0.0) as u64);
        self.prune_predicted(SimTime(u64::MAX), stale);
    }

    pub fn areas(&self, t_input: f64, t_interp: f64, local: f64) -> Vec<AreaRender> {
        let mut out = Vec::new();
        let mut push = |key: u32, a: &Area, side: Side, told: f64| {
            let at = st(if side == Side::Ally { t_interp } else { t_input });
            let (s, d) = (a.spawn_at.0 as f64, a.detonate_at.0 as f64);
            let over = at >= a.end_at().0 as f64 + st(FLASH_SECONDS * 30.0);
            if at < s || (over && local - told >= FLASH_SECONDS) {
                return;
            }
            let progress = ((at - s) / (d - s).max(1.0)).min(1.0) as f32;
            out.push(AreaRender {
                key,
                side,
                center: a.center,
                radius: a.radius,
                progress,
                detonated: at >= d,
                pulses: if a.pulses.count > 0 && at >= d {
                    (((at - d) / a.pulses.every.0.max(1) as f64) as u32).min(a.pulses.count as u32)
                } else {
                    0
                },
                hard_cc: a.cc.is_hard(),
                owner: a.owner,
                slot: a.slot,
                variant: a.variant,
            });
        };
        for (&(seq, shot), a) in &self.predicted_areas {
            push(u32::MAX - (seq.wrapping_shl(4) | shot as u32), a, Side::Own, f64::NEG_INFINITY);
        }
        for (id, (a, side, told)) in &self.areas {
            push(*id, a, *side, *told);
        }
        out
    }

    /// Beams being channeled. `units` are the units as drawn this frame: `(id, team, radius,
    /// position)`, for where each beam stops.
    pub fn beams(&self, t_input: f64, t_interp: f64, units: &[(UnitId, Team, f32, Vec2)]) -> Vec<BeamRender> {
        let mut out = Vec::new();
        for (id, (c, side, cut)) in &self.beams {
            let at = st(if *side == Side::Own { t_input } else { t_interp });
            let end = cut.unwrap_or(c.end_at).min(c.end_at);
            if at < c.spawn_at.0 as f64 || at >= end.0 as f64 {
                continue;
            }
            // It comes from its caster, who may be flying backwards (25 §3.3).
            let c = Channel { origin: c.origin_at(SimTime(at as u64)), ..*c };
            let length = c.first_on_beam(units.iter().copied()).map_or(c.spec.range, |(_, along)| along);
            let strikes = ((at - c.spawn_at.0 as f64) / c.spec.every.0.max(1) as f64) as u32 + 1;
            out.push(BeamRender {
                key: *id,
                side: *side,
                origin: c.origin,
                dir: c.dir,
                length,
                radius: c.spec.radius,
                owner: c.owner,
                slot: c.slot,
                variant: c.variant,
                strikes,
            });
        }
        out
    }

    /// Bolts in flight. `drawn` gives where a unit is drawn this frame (the bolt's target).
    pub fn bolts(&self, t_input: f64, t_interp: f64, drawn: &dyn Fn(UnitId) -> Option<Vec2>) -> Vec<BoltRender> {
        let mut out = Vec::new();
        let mut push = |key: u32, b: &Bolt, side: Side, landed: Option<SimTime>| {
            let at = st(if side == Side::Own { t_input } else { t_interp });
            if at < b.launched_at.0 as f64 || landed.is_some_and(|l| at >= l.0 as f64) {
                return;
            }
            let Some(target) = drawn(b.target) else { return };
            let to = target - b.origin;
            let flown = (at - b.launched_at.0 as f64) as f32 / (SUBTICKS as f32 * 30.0) * b.speed;
            let dist = to.length();
            if flown >= dist {
                return; // arrived where the target is drawn; damage shows when confirmed
            }
            let dir = to.normalize_or_zero();
            out.push(BoltRender { key, side, pos: b.origin + dir * flown, dir, owner: b.owner, leg: b.leg });
        };
        for (at, b) in &self.predicted_bolts {
            push(u32::MAX - (at.0 as u32), b, Side::Own, None);
        }
        for (id, t) in &self.bolts {
            push(*id, &t.b, t.side, t.landed);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mftr_sim::ability::{Cc, DamageKind, Pulses};

    /// A guard's answer goes off as the server decides it. Its event is a round trip old when it's
    /// here, by `T_input`; it is shown and heard all the same, once.
    #[test]
    fn a_burst_told_late_is_still_shown() {
        let me = UnitId(1);
        let tick = |k: u64| SimTime(k * SUBTICKS as u64);
        let burst = Area {
            id: 7,
            owner: me,
            team: Team::Blue,
            center: Vec2::new(0.0, 0.0),
            radius: 300.0,
            spawn_at: tick(100),
            detonate_at: tick(100),
            kind: DamageKind::Physical,
            power: 40.0,
            cast_seq: 3,
            cc: Cc::None,
            shot: 0,
            slot: 1,
            pulses: Pulses::NONE,
            lingering: false,
            variant: 0,
        };
        // 0.4 s behind, told at local time 5.
        let mut book = EffectBook::default();
        book.on_area(burst, me, Team::Blue, 5.0);
        assert!(book.areas(112.0, 100.0, 5.0)[0].detonated);
        book.forget_before(110.0, 5.1);
        assert_eq!(book.areas(115.0, 110.0, 5.1).len(), 1);
        assert_eq!(book.areas(118.5, 110.0, 5.21).len(), 0, "for its moment");
        // One we predicted was shown when it was cast.
        let mut book = EffectBook::default();
        book.predict_area(burst);
        assert_eq!(book.areas(101.0, 90.0, 4.6).len(), 1);
        book.on_area(burst, me, Team::Blue, 5.0);
        assert_eq!(book.areas(112.0, 100.0, 5.0).len(), 0);
    }
}
