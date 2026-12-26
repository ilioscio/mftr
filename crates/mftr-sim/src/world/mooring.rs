//! A kit with an anchor in the simulation step (`crate::anchor`): throwing it, hauling to it,
//! taking it up, and what the ground it holds refuses. A child of `world` so it can share the
//! step's private parts.

use super::*;
use crate::anchor::{HaulIn, Moor, NEVER, TAKE_UP, held};
use crate::terrain::{Fixture, FixtureKind, nearest_open};

impl Unit {
    /// Where a cast of `variant` starts: from the planted anchor for the abilities that change
    /// with it, else from the caster.
    pub fn cast_from(&self, v: u8) -> Vec2 {
        match self.state.kit.planted() {
            Some((at, _)) if self.anchored() && variant::effect(v) == variant::EMPOWERED => at,
            _ => self.state.pos,
        }
    }

    /// Whether this is a kit with an anchor.
    pub fn anchored(&self) -> bool {
        self.champion.is_some_and(|c| matches!(c.def().passive, Passive::DeadWeight { .. }))
    }

    /// When a press of `slot` at `at` that comes too early can be cast: a recast's stage, or a
    /// haul to an anchor still in the air.
    pub(super) fn opens(&self, slot: u8, at: SimTime) -> Option<SimTime> {
        self.state.kit.stage_opens(slot, at).or_else(|| {
            let (_, lands) = self.state.kit.planted().filter(|(_, lands)| *lands > at)?;
            let e = self.ability_at(slot, self.variant_at(slot, at))?.effect;
            matches!(e, Effect::HaulIn(_)).then_some(lands)
        })
    }
}

impl World {
    /// Whether the ground `u` stands on would refuse it `e` now.
    pub fn holds(&self, u: &Unit, e: &Effect, at: SimTime) -> bool {
        carries(e) && held(&self.fixtures, u.state.pos, at).is_some()
    }
}

/// Where an anchor thrown at `point` stands: on the nearest ground its owner can stand on.
fn berth(unit: &Unit, point: Vec2, map: &Map) -> Vec2 {
    nearest_open(map, point, unit.collision_radius)
}

/// The anchor leaves her hands at `t`: the blow where it lands, and the thing itself.
pub(super) fn moor(unit: &Unit, m: &Moor, c: &EchoCast, power: f32, t: SimTime, map: &Map, fired: &mut Vec<Fired>) {
    let (at, lands) = (berth(unit, c.point, map), t.plus(m.delay));
    fired.push(Fired::Area(Area {
        id: 0,
        owner: unit.id,
        team: unit.team,
        center: at,
        radius: m.radius,
        spawn_at: t,
        detonate_at: lands,
        kind: m.damage.kind,
        power,
        cast_seq: c.seq,
        cc: m.cc,
        shot: 0,
        slot: c.slot,
        pulses: Pulses::NONE,
        lingering: false,
        variant: c.variant,
    }));
    fired.push(Fired::Fixture(ground(
        (unit.id, unit.team),
        c.slot,
        c.seq,
        at,
        TAKE_UP,
        (lands, NEVER),
        FixtureKind::Anchor,
    )));
}

/// Something of `owner`'s that lies on the ground around `at`.
pub(super) fn ground(
    (owner, team): (UnitId, Team),
    slot: u8,
    seq: u32,
    at: Vec2,
    radius: f32,
    (from, until): (SimTime, SimTime),
    kind: FixtureKind,
) -> Fixture {
    Fixture { id: 0, owner, team, a: at, b: at, radius, from, until, slot, cast_seq: seq, kind }
}

/// Her hands are empty from `t` on. The throw's cooldown waits until she has it again.
pub(super) fn let_go(unit: &mut Unit, m: &Moor, slot: u8, point: Vec2, t: SimTime, map: &Map) {
    let at = berth(unit, point, map);
    let st = &mut unit.state;
    (st.kit.anchor, st.kit.anchor_from) = (at, t.plus(m.delay));
    st.cooldowns[slot as usize] = SimTime(0);
}

/// The way to the anchor, if she can go now.
pub(super) fn plan_haul(
    st: &UnitState,
    radius: f32,
    h: &HaulIn,
    slot: u8,
    v: u8,
    t: SimTime,
    map: &Map,
) -> Option<DashMove> {
    let (at, lands) = st.kit.planted()?;
    let here = st.pos;
    if lands > t || here.distance(at) > h.range || st.rooted_until > t {
        return None;
    }
    // Something may have risen where it stands.
    let to = nearest_open(map, at, radius);
    let end_at = t.plus(geo::travel(here.distance(to), h.speed));
    let dir = (to - here).normalize_or_zero();
    let strike = Some((UnitId(0), slot));
    Some(DashMove { mode: DashMode::Haul, strike, variant: v, ..DashMove::to(dir, to, h.speed, end_at) })
}

/// She stands at her anchor at `t`: it's in her hands again.
pub(super) fn pass_anchor(unit: &mut Unit, t: SimTime, events: &mut Vec<SimEvent>) {
    let Some((at, lands)) = unit.state.kit.planted() else { return };
    let st = &unit.state;
    if st.alive() && t >= lands && st.dash.is_none() && st.pos.distance(at) <= TAKE_UP {
        take_up(unit, t, events);
    }
}

/// The anchor is in her hands from `t`: a shield, and the throw's cooldown starts.
pub(super) fn take_up(unit: &mut Unit, t: SimTime, events: &mut Vec<SimEvent>) {
    unit.state.kit.stow();
    for slot in 0..3u8 {
        if let Some(a) = unit.ability(slot)
            && matches!(a.effect, Effect::Moor(_))
        {
            unit.state.cooldowns[slot as usize] = t.plus(cooldown_of(unit, &a, slot));
        }
    }
    let Some(Passive::DeadWeight { shield, shield_ms, every_ms, .. }) = unit.champion.map(|c| c.def().passive) else {
        return;
    };
    let (id, stats, st) = (unit.id, unit.stats, &mut unit.state);
    if shield > 0.0 && st.kit.anchor_shield <= t {
        st.kit.anchor_shield = t.plus(SimDuration::from_millis(every_ms));
        let until = t.plus(SimDuration::from_millis(shield_ms));
        gear::shield_state(st, &stats, id, shield * stats.max_health, until, t, events);
    }
}

/// Anchors whose owner has them in hand (or fell, or went home) are off the ground (server).
pub(super) fn weigh(units: &[Unit], fixtures: &mut [Fixture], s1: SimTime, events: &mut Vec<SimEvent>) {
    for f in fixtures.iter_mut().filter(|f| f.kind == FixtureKind::Anchor && f.until > s1) {
        let stands = units
            .iter()
            .any(|u| u.id == f.owner && u.state.alive() && u.state.kit.planted().is_some_and(|(at, _)| at == f.a));
        if !stands {
            f.until = s1;
            events.push(SimEvent::FixtureGone { id: f.id, at: s1 });
        }
    }
}

/// Whether the ground at `pos` refuses `unit` what it's about to do at `t`; it's told if so.
pub(super) fn refuses(fixtures: &[Fixture], unit: UnitId, pos: Vec2, t: SimTime, events: &mut Vec<SimEvent>) -> bool {
    let f = held(fixtures, pos, t);
    if let Some(f) = f {
        events.push(SimEvent::Held { unit, by: f.owner, at: t, own: true });
    }
    f.is_some()
}

/// Whether casting `e` starts by moving its caster in a way held ground refuses. What moves it
/// besides (a strike's step or kick, a beam's recoil, riding one's own wall) is left out of the
/// cast instead.
pub(super) fn carries(e: &Effect) -> bool {
    match e {
        Effect::Dash(_)
        | Effect::Lunge(_)
        | Effect::Blink(_)
        | Effect::Trade(_)
        | Effect::Ride(_)
        | Effect::Throw(_)
        | Effect::HaulIn(_) => true,
        Effect::Effigy(e) => e.scatter > 0.0,
        _ => false,
    }
}

/// Who stands on held ground now: nothing pushes or pulls them this tick (server).
pub(super) fn mark_held(units: &mut [Unit], fixtures: &[Fixture], t: SimTime) {
    let any = fixtures.iter().any(|f| f.kind == FixtureKind::Hold);
    for u in units.iter_mut() {
        u.held_by = if any { held(fixtures, u.state.pos, t).map(|f| f.owner) } else { None };
    }
}

/// What an anchored kit's hands do to its stats: bare ones are quick, and leave it open.
pub(super) fn bare_hands(c: ChampionId, stats: &mut Stats, attack: &mut AttackSpec) {
    if let Passive::DeadWeight { attack_speed, speed, frail, .. } = c.def().passive {
        attack.attack_speed *= 1.0 + attack_speed;
        stats.move_speed += speed;
        stats.armor *= 1.0 - frail;
        stats.magic_resist *= 1.0 - frail;
    }
}

/// What the anchor in her hands adds to a basic attack.
pub(super) fn dead_weight(unit: &Unit, target: UnitKind) -> f32 {
    match unit.champion.map(|c| c.def().passive) {
        Some(Passive::DeadWeight { max_hp, .. }) if unit.state.kit.planted().is_none() && !target.is_structure() => {
            max_hp * unit.stats.max_health
        }
        _ => 0.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::time::Tick;

    /// Half-way over a wall when a root or a stun takes her: down on the nearest ground, the anchor
    /// where it was. A slow only slows.
    #[test]
    fn a_root_ends_a_haul() {
        let kedge = crate::limits::load_champion_file(include_str!("../../tests/kedge.ron")).unwrap();
        for (cc, stops) in [
            (Cc::Root(SimDuration::from_millis(1000)), true),
            (Cc::Stun(SimDuration::from_millis(1000)), true),
            (Cc::Slow { pct: 30, duration: SimDuration::from_millis(1000) }, false),
        ] {
            let mut w = World::new(1);
            let wall = [(2300.0, 1000.0), (2400.0, 1000.0), (2400.0, 3000.0), (2300.0, 3000.0)];
            let wall = wall.map(|(x, y)| Vec2::new(x, y)).to_vec();
            w.set_map(Arc::new(Map::new(MapId::Custom, vec![wall], Vec::new(), Some(Vec2::new(4500.0, 4500.0)))));
            let me = w.spawn_champion(PlayerId(0), Team::Blue, kedge, Vec2::new(2100.0, 2000.0));
            w.step(&[]);
            let anchor = Vec2::new(2600.0, 2000.0);
            let u = w.unit_mut(me).unwrap();
            u.state.progress.ranks = [1; 4];
            (u.state.kit.anchor, u.state.kit.anchor_from) = (anchor, SimTime(1));
            let cast = |tick: Tick, at: Vec2| Command {
                player: PlayerId(0),
                seq: 1,
                tick,
                sub: SubTick::START,
                kind: CommandKind::Cast { slot: 1, target: QPoint::from_vec2(at) },
            };
            w.step(&[cast(w.tick().next(), anchor)]);
            for _ in 0..8 {
                w.step(&[]);
            }
            let (t, map) = (SimTime::end_of(w.tick()), w.map.clone());
            let u = w.unit_mut(me).unwrap();
            assert!(u.state.pos.x > 2300.0 && u.state.pos.x < 2400.0, "over the wall: {:?}", u.state.pos);
            apply_cc(u, cc, UnitId(9), t, Vec2::ZERO, t, &map, &mut Vec::new());
            for _ in 0..12 {
                w.step(&[]);
            }
            let st = w.unit(me).unwrap().state;
            assert_eq!(st.kit.planted().is_some(), stops, "{cc:?}");
            assert!(map.walkable(st.pos, 30.0) && (st.pos == anchor) != stops, "{cc:?}: {:?}", st.pos);
        }
    }
}
