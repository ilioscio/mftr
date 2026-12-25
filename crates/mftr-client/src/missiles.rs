//! Missile tracking, display timelines and the ghost-hit measurement (03a §7, 03 §1, §14).
//!
//! Display policy:
//! - **Enemy missiles** are drawn on `T_input`, where the server will judge the collision with
//!   our own (predicted) champion. A predicted hit on us shows the impact immediately; damage
//!   and CC wait for the server.
//! - **Own missiles** spawn from prediction and use Option B (D12): `T_input` at the hand,
//!   blending toward `T_interp` over the flight, so impacts line up with enemies as drawn.
//!   Hits are never predicted, only shown when confirmed.
//! - **Allied missiles** are drawn on `T_interp`, like their casters and targets.
//!
//! Ghost hits: for each enemy missile the client freezes what it *showed* (hit or dodge) when
//! the input timeline passes the resolution point, then compares with the server's verdict.

use mftr_sim::flight;
use mftr_sim::map::Map;
use mftr_sim::world::wall_turn;
use mftr_sim::{Missile, SUBTICKS, SimTime, Tick, UnitId, UnitState, Vec2};
use std::collections::BTreeMap;

/// How far past the resolution an impact flash stays visible (seconds): from when it's drawn to
/// happen, or from when the server told us of it, if that's later. On `T_input` a hit is half a
/// round trip and a tick old when we hear of it, which may be longer than the flash.
const IMPACT_SECONDS: f64 = 0.15;
/// Option B: own missiles stay on `T_input` for this distance, then blend toward `T_interp`.
const OWN_BLEND_START: f32 = 300.0;
/// Paths passing within this extra distance of a hit count as near-misses (03 §1 denominator).
const NEAR_MISS_MARGIN: f32 = 60.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Own,
    Ally,
    Enemy,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Hit,
    Miss,
    /// Shown as "unconfirmed": an interception by another unit was predicted first (03a §7).
    Uncertain,
}

#[derive(Clone, Copy, Debug)]
pub struct Tracked {
    pub m: Missile,
    pub side: Side,
    /// Server end: when, and which unit it hit (None = expired).
    pub end: Option<(SimTime, Option<UnitId>)>,
    /// Local clock time when we first learned of it.
    pub seen_local: f64,
    /// And of its end.
    pub end_local: f64,
    /// What it is drawn as. Ours keeps the key we predicted it with, so it leaves the hand once.
    key: u32,
    /// Enemy missiles only: what the client displayed, frozen at resolution.
    pub shown: Option<Outcome>,
    pub near_miss: bool,
    pub counted: bool,
    pub dodged_by_bot: bool,
    /// Whose volley it is. The server doesn't say which cast an enemy's missile is from (a
    /// double's have none), so it's told by what anyone can see: fired by the same caster at the
    /// same instant, or sent on from such a one.
    volley: (UnitId, SimTime, u8, u8, bool),
    /// The wall it meets and how it goes on from there, worked out here so that it never flies
    /// through one while the server's word is on its way.
    pub turn: Turn,
}

pub type Turn = Option<(SimTime, Option<Missile>)>;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MissileRender {
    /// Server id, or `u32::MAX - (cast_seq << 4 | shot)` for an own missile we predicted, which keeps
    /// it once confirmed.
    pub key: u32,
    pub side: Side,
    pub pos: Vec2,
    pub dir: Vec2,
    pub radius: f32,
    /// Showing the impact flash instead of the missile.
    pub impact: bool,
    /// Predicted to be intercepted by another unit: draw dimmed until the server confirms.
    pub unconfirmed: bool,
    /// Stuns or roots on hit: drawn with the shared hard-CC accent (05 §1).
    pub hard_cc: bool,
    /// The caster (for the spawn streak from its drawn hand, 03a §7).
    pub owner: UnitId,
    /// The item whose active fired it (0: an ability).
    pub item: u8,
    /// The ability that fired it, and as which of its variants.
    pub slot: u8,
    pub variant: u8,
    /// How often it has turned, split or been sent on.
    pub leg: u8,
    /// It broke on a wall (with `impact`).
    pub wall: bool,
    /// Whether the server has told us of it (always, but for ours).
    pub confirmed: bool,
}

/// An enemy missile as the player sees it, for scripted dodgers (dodge rig bot).
#[derive(Clone, Copy, Debug)]
pub struct Threat {
    pub id: u32,
    pub pos: Vec2,
    pub dir: Vec2,
    pub radius: f32,
    pub predicted_hit: Option<SimTime>,
    pub visible_for: f64,
}

#[derive(Clone, Debug, Default)]
pub struct DodgeStats {
    pub enemy_missiles: u64,
    pub near_misses: u64,
    pub server_hits: u64,
    pub shown_hits: u64,
    /// Shown as a dodge, but the server hit us (the number Pillar 1 lives by).
    pub ghost_hits: u64,
    /// Shown as a hit, but the server says miss (favorable, still a mismatch).
    pub phantom_hits: u64,
    /// Resolved while shown as unconfirmed (predicted interception); not judged either way.
    pub uncertain: u64,
    /// Resolved after the server had already killed us with something else (the missile
    /// passed a corpse); not judged either way.
    pub died_first: u64,
}

/// How own missiles are drawn (03a §7, D12; blind A/B test in M1).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OwnMissileDisplay {
    /// Option A: always on `T_input`, honest about where the missile really is.
    InputTimeline,
    /// Option B (default): leaves the hand on `T_input`, blends toward `T_interp` over the
    /// flight so impacts line up with enemies as drawn.
    #[default]
    Blend,
}

#[derive(Default)]
pub struct MissileBook {
    pub tracked: BTreeMap<u32, Tracked>,
    /// Own casts predicted locally, keyed by cast command sequence.
    /// By (cast sequence, shot): Multishot and Echo fire several missiles per cast.
    pub predicted_own: BTreeMap<(u32, u8), (Missile, Turn)>,
    pub stats: DodgeStats,
    pub own_display: OwnMissileDisplay,
}

/// Fractional sub-tick instant on a display timeline given in fractional ticks.
fn st(ticks: f64) -> f64 {
    ticks * SUBTICKS as f64
}

fn pos_at(m: &Missile, at_st: f64) -> Vec2 {
    m.origin + flight::offset(m.dir, m.lean, m.bend, flown(m, at_st))
}

/// How far along its aim it is.
fn flown(m: &Missile, at_st: f64) -> f32 {
    let secs = ((at_st - m.spawn_at.0 as f64) / (SUBTICKS as f64 * 30.0)).max(0.0) as f32;
    let f = &m.spec.flight;
    flight::travelled(m.spec.speed, f.accel, secs.min(flight::time_to(m.spec.speed, f.accel, m.spec.range)))
}

fn dir_at(m: &Missile, at_st: f64) -> Vec2 {
    flight::heading(m.dir, m.lean, m.bend, flown(m, at_st))
}

/// The key a predicted missile of ours is drawn with.
fn predicted_key(seq: u32, shot: u8) -> u32 {
    u32::MAX - (seq.wrapping_shl(4) | shot as u32)
}

impl MissileBook {
    pub fn predict_own(&mut self, m: Missile, map: &Map) {
        self.predicted_own.insert((m.cast_seq, m.shot), (m, wall_turn(&m, map)));
    }

    /// Walls came or went: missiles may meet other ones.
    pub fn retrace(&mut self, map: &Map) {
        for t in self.tracked.values_mut().filter(|t| t.end.is_none()) {
            t.turn = wall_turn(&t.m, map);
        }
    }

    pub fn on_spawn(&mut self, m: Missile, own_unit: UnitId, own_team: mftr_sim::Team, now: f64, map: &Map) {
        let mut key = m.id;
        let side = if m.owner == own_unit {
            if self.predicted_own.remove(&(m.cast_seq, m.shot)).is_some() {
                key = predicted_key(m.cast_seq, m.shot);
            }
            Side::Own
        } else if m.team == own_team {
            Side::Ally
        } else {
            self.stats.enemy_missiles += 1;
            Side::Enemy
        };
        let volley = self.volley_of(&m);
        self.tracked.insert(
            m.id,
            Tracked {
                volley,
                m,
                side,
                end: None,
                seen_local: now,
                end_local: f64::NEG_INFINITY,
                key,
                shown: None,
                near_miss: false,
                counted: false,
                dodged_by_bot: false,
                turn: wall_turn(&m, map),
            },
        );
    }

    fn volley_of(&self, m: &Missile) -> (UnitId, SimTime, u8, u8, bool) {
        let echo = m.shot >= mftr_sim::augments::ECHO_SHOT;
        let same = |o: &Tracked| {
            (o.m.owner, o.m.slot, o.m.item, o.volley.4, o.m.leg + 1) == (m.owner, m.slot, m.item, echo, m.leg)
        };
        // A later leg starts where the one before it was.
        let from = self
            .tracked
            .values()
            .filter(|o| m.leg > 0 && same(o) && o.m.spawn_at <= m.spawn_at)
            .map(|o| {
                // It may have waited there since the last one struck.
                let at = o.end.map_or(m.spawn_at, |(e, _)| e.min(m.spawn_at));
                (o.m.position_at(at).distance(m.origin), o.volley)
            })
            .min_by(|a, b| a.0.total_cmp(&b.0));
        from.filter(|(d, _)| *d < 200.0).map_or((m.owner, m.spawn_at, m.slot, m.item, echo), |(_, v)| v)
    }

    pub fn on_end(&mut self, id: u32, at: SimTime, target: Option<UnitId>, now: f64) {
        if let Some(t) = self.tracked.get_mut(&id) {
            t.end_local = now;
            t.end = Some((at, target));
        }
    }

    /// Earliest predicted contact between an enemy missile and our predicted path, using the
    /// server's exact rule (`Missile::first_hit`) over the ticks we have predicted.
    pub fn predicted_self_hit(
        m: &Missile,
        own_radius: f32,
        history: &dyn Fn(Tick) -> Option<UnitState>,
        last: Tick,
        margin: f32,
    ) -> Option<SimTime> {
        Self::predicted_self_hit_in(m, own_radius, history, last, margin).map(|(_, at)| at)
    }

    /// `predicted_self_hit`, with the tick whose step judges it.
    fn predicted_self_hit_in(
        m: &Missile,
        own_radius: f32,
        history: &dyn Fn(Tick) -> Option<UnitState>,
        last: Tick,
        margin: f32,
    ) -> Option<(Tick, SimTime)> {
        let first = Tick((m.spawn_at.0 / SUBTICKS as u64) as u32 + 1);
        let end = m.end_at();
        let mut k = first;
        while k <= last {
            let s0 = SimTime::end_of(Tick(k.0 - 1));
            let s1 = SimTime::end_of(k);
            if s0 >= end {
                break;
            }
            if let (Some(a), Some(b)) = (history(Tick(k.0 - 1)), history(k)) {
                let lo = m.spawn_at.max(s0);
                let hi = end.min(s1);
                if let Some(at) = m.first_hit(lo, hi, s0, a.pos, b.pos, own_radius + margin) {
                    return Some((k, at));
                }
            }
            k = k.next();
        }
        None
    }

    /// Predicted hits on us, one per enemy volley (Multishot): the server lets a volley hit
    /// each unit once, so the missile it steps first into us takes the hit (the earliest tick,
    /// then spawn order) and the rest of the volley passes through. A missile predicted to be
    /// intercepted by another unit first doesn't take it.
    fn self_hits(
        &self,
        own_radius: f32,
        history: &dyn Fn(Tick) -> Option<UnitState>,
        last: Tick,
        interceptions: &BTreeMap<u32, SimTime>,
    ) -> BTreeMap<u32, SimTime> {
        let mut first: BTreeMap<_, (Tick, u32, SimTime)> = BTreeMap::new();
        for (id, t) in self.tracked.iter().filter(|(_, t)| t.side == Side::Enemy) {
            if let Some((k, at)) = Self::predicted_self_hit_in(&t.m, own_radius, history, last, 0.0)
                && interceptions.get(id).is_none_or(|i| *i >= at)
            {
                let e = first.entry((t.volley, t.m.pass)).or_insert((k, *id, at));
                if (k, *id) < (e.0, e.1) {
                    *e = (k, *id, at);
                }
            }
        }
        first.into_values().map(|(_, id, at)| (id, at)).collect()
    }

    /// Freeze displayed outcomes and classify against the server (ghost-hit metric).
    /// `interceptions`: per enemy missile, the earliest predicted contact with another unit of
    /// our team (from collision proxies). If it comes before our own predicted hit, the missile
    /// is shown as unconfirmed instead of hitting us.
    pub fn update_outcomes(
        &mut self,
        t_input: f64,
        own: UnitId,
        own_radius: f32,
        history: &dyn Fn(Tick) -> Option<UnitState>,
        last: Tick,
        interceptions: &BTreeMap<u32, SimTime>,
    ) {
        let now_st = st(t_input);
        let hits = self.self_hits(own_radius, history, last, interceptions);
        for (id, t) in self.tracked.iter_mut().filter(|(_, t)| t.side == Side::Enemy) {
            if t.m.spec.flight.pierce {
                // It flies on whether it hit or not, so there is no outcome to show or compare.
                t.counted = true;
                continue;
            }
            if t.shown.is_none() {
                let hit = hits.get(id).copied();
                // The rest of a volley that already hit us passes through: not a near-miss.
                let passes = hit.is_none() && Self::predicted_self_hit(&t.m, own_radius, history, last, 0.0).is_some();
                let icpt = interceptions.get(id).copied().filter(|i| hit.is_none_or(|h| *i < h));
                let resolve_at = [hit, icpt, t.end.map(|(e, _)| e)].into_iter().flatten().min().unwrap_or(t.m.end_at());
                if now_st >= resolve_at.0 as f64 {
                    t.shown = Some(match (icpt, hit) {
                        (Some(_), _) => Outcome::Uncertain,
                        (None, Some(_)) => Outcome::Hit,
                        (None, None) => Outcome::Miss,
                    });
                    t.near_miss = !passes
                        && Self::predicted_self_hit(&t.m, own_radius, history, last, NEAR_MISS_MARGIN).is_some();
                }
            }
            if let (Some(shown), Some((_, target)), false) = (t.shown, t.end, t.counted) {
                t.counted = true;
                let server_hit = target == Some(own);
                let s = &mut self.stats;
                s.server_hits += server_hit as u64;
                if shown == Outcome::Uncertain {
                    s.uncertain += 1;
                    continue;
                }
                // Our history is authoritative up to the latest snapshot: were we already dead?
                let end_tick = Tick((t.end.map_or(t.m.end_at(), |(e, _)| e).0 / SUBTICKS as u64) as u32 + 1);
                if !server_hit && history(end_tick).is_some_and(|h| !h.alive()) {
                    s.died_first += 1;
                    continue;
                }
                s.near_misses += t.near_miss as u64;
                s.shown_hits += (shown == Outcome::Hit) as u64;
                match (shown, server_hit) {
                    (Outcome::Miss, true) => s.ghost_hits += 1,
                    (Outcome::Hit, false) => s.phantom_hits += 1,
                    _ => {}
                }
            }
        }
        // Forget missiles a second after they're gone from every timeline (enemy ones only
        // once their outcome is counted).
        self.tracked.retain(|_, t| {
            let end = t.end.map(|(e, _)| e).unwrap_or(t.m.end_at());
            now_st < end.0 as f64 + st(30.0) || (t.side == Side::Enemy && !t.counted)
        });
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &self,
        t_input: f64,
        t_interp: f64,
        now: f64,
        own_radius: f32,
        history: &dyn Fn(Tick) -> Option<UnitState>,
        last: Tick,
        interceptions: &BTreeMap<u32, SimTime>,
    ) -> Vec<MissileRender> {
        let mut out = Vec::new();
        let impact_st = st(IMPACT_SECONDS * 30.0);
        let mut push = |key: u32,
                        m: &Missile,
                        turn: &Turn,
                        side: Side,
                        at: f64,
                        end: Option<(SimTime, bool)>,
                        just_told: bool,
                        unconfirmed: bool| {
            // Past the wall it met: broken there, or on its next leg until the server's own
            // missile takes over.
            let mut wall = false;
            let (m, end) = match turn {
                Some((w, next)) if at >= w.0 as f64 && end.is_none_or(|(e, hit)| e >= *w && !hit) => match next {
                    Some(n) if end.is_none() => (n, end),
                    Some(_) => (m, end),
                    None => {
                        wall = true;
                        (m, Some((*w, true)))
                    }
                },
                _ => (m, end),
            };
            if at < m.spawn_at.0 as f64 {
                return;
            }
            let (end_at, is_hit) = end.unwrap_or((m.end_at(), false));
            if at >= end_at.0 as f64 {
                if is_hit && (at < end_at.0 as f64 + impact_st || (just_told && !wall)) {
                    out.push(MissileRender {
                        key,
                        side,
                        pos: pos_at(m, end_at.0 as f64),
                        dir: dir_at(m, end_at.0 as f64),
                        radius: m.spec.radius,
                        impact: true,
                        unconfirmed: false,
                        hard_cc: m.spec.cc.is_hard(),
                        owner: m.owner,
                        item: m.item,
                        slot: m.slot,
                        variant: m.variant,
                        leg: m.leg,
                        wall,
                        confirmed: true,
                    });
                }
                return;
            }
            let (pos, dir, radius) = (pos_at(m, at), dir_at(m, at), m.spec.radius);
            let hard_cc = m.spec.cc.is_hard();
            let (owner, item, slot, variant) = (m.owner, m.item, m.slot, m.variant);
            out.push(MissileRender {
                key,
                side,
                pos,
                dir,
                radius,
                impact: false,
                unconfirmed,
                hard_cc,
                owner,
                item,
                slot,
                variant,
                leg: m.leg,
                wall: false,
                confirmed: true,
            });
        };
        let hits = self.self_hits(own_radius, history, last, interceptions);
        let option = self.own_display;
        let own_display = |m: &Missile| {
            if option == OwnMissileDisplay::InputTimeline {
                return st(t_input);
            }
            let traveled = flown(m, st(t_input));
            let w = ((traveled - OWN_BLEND_START) / (m.spec.range - OWN_BLEND_START).max(1.0)).clamp(0.0, 1.0) as f64;
            st(t_input - w * (t_input - t_interp))
        };
        for (&(cast_seq, shot), (m, turn)) in &self.predicted_own {
            push(predicted_key(cast_seq, shot), m, turn, Side::Own, own_display(m), None, false, false);
        }
        for (id, t) in &self.tracked {
            let server_end = t.end.map(|(e, tg)| (e, tg.is_some()));
            let told = now - t.end_local < IMPACT_SECONDS;
            match t.side {
                Side::Own => push(t.key, &t.m, &t.turn, Side::Own, own_display(&t.m), server_end, told, false),
                Side::Ally => push(*id, &t.m, &t.turn, Side::Ally, st(t_interp), server_end, told, false),
                Side::Enemy => {
                    let at = st(t_input);
                    let predicted = hits.get(id).copied();
                    let icpt = interceptions.get(id).copied().filter(|i| predicted.is_none_or(|h| *i < h));
                    // A hit on us that we foresaw has been shown.
                    let told = told && predicted.is_none() && t.shown != Some(Outcome::Hit);
                    match icpt {
                        // Predicted to hit someone else first: never hide the threat on a guess.
                        // Keep it moving, dimmed, until the server says what happened.
                        Some(i) => push(*id, &t.m, &t.turn, Side::Enemy, at, server_end, told, at >= i.0 as f64),
                        // Predicted hit on us ends it on our timeline; otherwise the server's end.
                        None => {
                            let end = predicted.filter(|_| !t.m.spec.flight.pierce).map(|p| (p, true)).or(server_end);
                            push(*id, &t.m, &t.turn, Side::Enemy, at, end, told, false)
                        }
                    }
                }
            }
        }
        for &(seq, shot) in self.predicted_own.keys() {
            let key = predicted_key(seq, shot);
            out.iter_mut().filter(|r| r.side == Side::Own && r.key == key).for_each(|r| r.confirmed = false);
        }
        out
    }

    pub fn threats(
        &self,
        t_input: f64,
        now_local: f64,
        own_radius: f32,
        history: &dyn Fn(Tick) -> Option<UnitState>,
        last: Tick,
    ) -> Vec<Threat> {
        let hits = self.self_hits(own_radius, history, last, &BTreeMap::new());
        self.tracked
            .iter()
            .filter(|(_, t)| t.side == Side::Enemy && t.end.is_none() && st(t_input) < t.m.end_at().0 as f64)
            .map(|(id, t)| Threat {
                id: *id,
                pos: pos_at(&t.m, st(t_input)),
                dir: dir_at(&t.m, st(t_input)),
                radius: t.m.spec.radius,
                predicted_hit: hits.get(id).copied(),
                visible_for: now_local - t.seen_local,
            })
            .collect()
    }

    /// Keep own-cast predictions spawned up to `keep_through` (later ones are re-created by
    /// re-simulation) and not older than `stale_before` (the server never confirmed them:
    /// a rejected cast).
    pub fn prune_predicted(&mut self, keep_through: SimTime, stale_before: SimTime) {
        self.predicted_own.retain(|_, (m, _)| m.spawn_at <= keep_through && m.spawn_at >= stale_before);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mftr_sim::ability::{Cc, Damage, DamageKind, LineSkillshot};
    use mftr_sim::{Team, UnitState};

    /// Two missiles of one Multishot volley cross our hitbox one after the other (the second
    /// spawned a tick later, so both pass through us): the server lets the volley hit us once,
    /// and so does the display. An echo is a volley of its own.
    #[test]
    fn a_volley_hits_us_once() {
        let me = UnitId(1);
        let spec = LineSkillshot {
            windup: mftr_sim::SimDuration(0),
            speed: 1500.0,
            radius: 40.0,
            range: 1500.0,
            damage: Damage { kind: DamageKind::Magic, base: 50.0, ad_ratio: 0.0, ap_ratio: 0.0 },
            cc: Cc::None,
            flight: flight::Flight::NONE,
        };
        let missile = |id: u32, shot: u8, tick: u64| Missile {
            variant: 0,
            id,
            owner: UnitId(9),
            team: Team::Red,
            origin: Vec2::new(0.0, 0.0),
            dir: Vec2::new(1.0, 0.0),
            spec,
            spawn_at: SimTime(tick * SUBTICKS as u64),
            cast_seq: 7,
            power: 50.0,
            shot,
            slot: 0,
            item: 0,
            lean: 0.0,
            bend: 0.0,
            leg: 0,
            pass: 0,
        };
        let mut book = MissileBook::default();
        for (id, shot, tick) in [(10, 0, 1), (11, 1, 1), (12, mftr_sim::augments::ECHO_SHOT, 3)] {
            book.on_spawn(missile(id, shot, tick), me, Team::Blue, 0.0, &mftr_sim::map::MapId::Open.shared());
        }
        let standing = UnitState::new(Vec2::new(600.0, 0.0), 325.0);
        let history = |_: Tick| Some(standing);
        let hits = book.self_hits(65.0, &history, Tick(60), &BTreeMap::new());
        assert_eq!(hits.keys().copied().collect::<Vec<_>>(), vec![10, 12], "the first missile and the echo");
        // Predicted to hit an ally first, the first missile leaves the hit to the next one.
        let icpt = BTreeMap::from([(10, SimTime(SUBTICKS as u64))]);
        let hits = book.self_hits(65.0, &history, Tick(60), &icpt);
        assert_eq!(hits.keys().copied().collect::<Vec<_>>(), vec![11, 12]);

        // The server doesn't number an enemy's casts. The next cast is still its own volley, and
        // what a shot sends on from where it hit us stays part of the first.
        let mut book = MissileBook::default();
        let map = mftr_sim::map::MapId::Open.shared();
        let half = |id: u32, y: f32| Missile {
            leg: 1,
            origin: Vec2::new(500.0, 0.0),
            dir: Vec2::new(0.0, y),
            ..missile(id, 0, 11)
        };
        for m in [missile(20, 0, 1), half(21, 1.0), half(22, -1.0), missile(23, 0, 20)] {
            book.on_spawn(Missile { cast_seq: 0, ..m }, me, Team::Blue, 0.0, &map);
        }
        let hits = book.self_hits(65.0, &history, Tick(60), &BTreeMap::new());
        assert_eq!(hits.keys().copied().collect::<Vec<_>>(), vec![20, 23]);
    }

    /// On a slow connection a hit is older than its flash when we hear of it, and it is still shown.
    /// One on us that we foresaw was shown when it happened, and isn't again.
    #[test]
    fn a_hit_told_late_is_shown_once() {
        let me = UnitId(1);
        let spec = LineSkillshot {
            windup: mftr_sim::SimDuration(0),
            speed: 1500.0,
            radius: 40.0,
            range: 1500.0,
            damage: Damage { kind: DamageKind::Magic, base: 50.0, ad_ratio: 0.0, ap_ratio: 0.0 },
            cc: Cc::None,
            flight: flight::Flight::NONE,
        };
        let m = Missile {
            variant: 0,
            id: 5,
            owner: UnitId(9),
            team: Team::Red,
            origin: Vec2::new(0.0, 0.0),
            dir: Vec2::new(1.0, 0.0),
            spec,
            spawn_at: SimTime(SUBTICKS as u64),
            cast_seq: 0,
            power: 50.0,
            shot: 0,
            slot: 0,
            item: 0,
            lean: 0.0,
            bend: 0.0,
            leg: 0,
            pass: 0,
        };
        // It strikes at tick 4; we hear of it at tick 13 of our timeline, at local time 10.
        let hit = SimTime(4 * SUBTICKS as u64);
        let map = mftr_sim::map::MapId::Open.shared();
        let impacts = |own_at: Vec2, target: UnitId, local: f64, t_input: f64| {
            let mut book = MissileBook::default();
            book.on_spawn(m, me, Team::Blue, 10.0, &map);
            book.on_end(5, hit, Some(target), 10.0);
            let history = move |_: Tick| Some(UnitState::new(own_at, 325.0));
            book.render(t_input, t_input - 6.0, local, 65.0, &history, Tick(60), &BTreeMap::new())
                .iter()
                .filter(|r| r.impact)
                .count()
        };
        let away = Vec2::new(0.0, 5000.0);
        assert_eq!(impacts(away, UnitId(2), 10.0, 13.0), 1, "on a friend, just told");
        assert_eq!(impacts(away, UnitId(2), 10.14, 17.0), 1);
        assert_eq!(impacts(away, UnitId(2), 10.16, 18.0), 0, "for its moment");
        assert_eq!(impacts(Vec2::new(150.0, 0.0), me, 10.0, 13.0), 0, "foreseen, and long shown");
        // Foreseen on us and shown; then the server says it struck a friend, and by now we think so
        // too. It has been seen to hit once, and that's enough.
        let mut book = MissileBook::default();
        book.on_spawn(m, me, Team::Blue, 9.8, &map);
        let history = |_: Tick| Some(UnitState::new(Vec2::new(150.0, 0.0), 325.0));
        let none = BTreeMap::new();
        book.update_outcomes(5.0, me, 65.0, &history, Tick(60), &none);
        assert_eq!(book.tracked[&5].shown, Some(Outcome::Hit));
        book.on_end(5, hit, Some(UnitId(2)), 10.0);
        let friend = BTreeMap::from([(5, SimTime(SUBTICKS as u64))]);
        assert!(book.render(13.0, 7.0, 10.0, 65.0, &history, Tick(60), &friend).is_empty());
        // A shot of ours is the same one before and after the server's word on it.
        let mut book = MissileBook::default();
        let ours = Missile { owner: me, team: Team::Blue, cast_seq: 3, ..m };
        book.predict_own(ours, &map);
        let keys = |book: &MissileBook, t: f64| {
            let drawn = book.render(t, t - 6.0, 10.0, 65.0, &history, Tick(60), &none);
            drawn.iter().map(|r| (r.key, r.confirmed)).collect::<Vec<_>>()
        };
        let before = keys(&book, 4.0);
        book.on_spawn(ours, me, Team::Blue, 10.0, &map);
        assert_eq!((before.len(), before[0].1), (1, false));
        assert_eq!(keys(&book, 5.0), [(before[0].0, true)]);
    }
}
