//! Who enemies are told a unit is (25 §4.7). A double takes over its champion's id on the enemy's
//! wire, and trading places trades bodies, not ids: whoever stood there still stands there. So
//! an enemy's client, changed or not, holds nothing that says which one is real. Used by the
//! server for snapshots, events and commands, and by bots, who get the same.

use crate::ability::{Effect, variant};
use crate::kit::{Kit, SummonKind};
use crate::world::{Order, SimEvent, Team, TieEnd, Unit, UnitId, UnitKind, UnitState};

#[derive(Clone, Copy, Debug)]
struct Mask {
    id: UnitId,
    worn: UnitId,
    team: Team,
    /// A summon's owner, else itself.
    owner: UnitId,
}

/// The masks worn at one moment (`Masks::of`); empty in most matches, and then all of it is free.
#[derive(Clone, Debug, Default)]
pub struct Masks(Vec<Mask>);

impl Masks {
    pub fn of(units: &[Unit]) -> Masks {
        let owners: Vec<UnitId> = units.iter().filter_map(|u| u.summon.map(|s| s.owner)).collect();
        Masks(
            units
                .iter()
                .filter(|u| u.summon.is_some() || u.state.kit.worn != UnitId(0) || owners.contains(&u.id))
                .map(|u| Mask {
                    id: u.id,
                    worn: crate::kit::worn_id(u),
                    team: u.team,
                    owner: u.summon.map_or(u.id, |s| s.owner),
                })
                .collect(),
        )
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The id a viewer on `team` knows `id` by (`None`: a spectator, who's told everything).
    pub fn id(&self, team: Option<Team>, id: UnitId) -> UnitId {
        match self.0.iter().find(|m| m.id == id) {
            Some(m) if team.is_some_and(|t| t != m.team) => m.worn,
            _ => id,
        }
    }

    /// The unit a player on `team` means by `id`.
    pub fn real(&self, team: Team, id: UnitId) -> UnitId {
        self.0.iter().find(|m| m.team != team && m.worn == id).map_or(id, |m| m.id)
    }

    fn foe(&self, team: Option<Team>, id: UnitId) -> bool {
        self.0.iter().any(|m| m.id == id && team.is_some_and(|t| t != m.team))
    }

    /// Its owner, for whoever gets the credit on its own side's screens.
    fn owner(&self, id: UnitId) -> UnitId {
        self.0.iter().find(|m| m.id == id).map_or(id, |m| m.owner)
    }

    fn kind(&self, units: &[Unit], id: UnitId) -> Option<SummonKind> {
        units.iter().find(|u| u.id == id).and_then(|u| u.summon).map(|s| s.kind)
    }

    /// The order things are told in says nothing either: in what `team` hears of one tick, casts
    /// and arrivals of bodies that could be each other come sorted by the ids it knows.
    pub fn level(&self, list: &mut [SimEvent]) {
        if self.0.is_empty() {
            return;
        }
        let key = |e: &SimEvent| match *e {
            SimEvent::CastStarted { unit, .. } => Some((0, unit)),
            SimEvent::Blinked { unit, .. } => Some((1, unit)),
            _ => None,
        };
        let worn = |id: UnitId| self.0.iter().any(|m| m.worn == id);
        for kind in 0..2 {
            let at: Vec<usize> =
                (0..list.len()).filter(|&i| key(&list[i]).is_some_and(|(k, id)| k == kind && worn(id))).collect();
            let mut events: Vec<SimEvent> = at.iter().map(|&i| list[i]).collect();
            events.sort_by_key(|e| key(e).map(|(_, id)| id));
            for (i, e) in at.into_iter().zip(events) {
                list[i] = e;
            }
        }
    }

    /// A player's own state as it may know it: what it's chasing goes by the id it sees.
    pub fn state(&self, team: Team, s: &UnitState) -> UnitState {
        let mut s = *s;
        s.kit.worn = UnitId(0);
        if self.0.is_empty() {
            return s;
        }
        let id = |id: UnitId| self.id(Some(team), id);
        if let Order::Attack(t) = s.order {
            s.order = Order::Attack(id(t));
        }
        if let Some(a) = &mut s.attack {
            a.target = id(a.target);
        }
        if let Some((t, _)) = s.dash.as_mut().and_then(|d| d.strike.as_mut()) {
            *t = id(*t);
        }
        let k: &mut Kit = &mut s.kit;
        k.rings_by = id(k.rings_by);
        k.doom_by = id(k.doom_by);
        k.robbed = id(k.robbed);
        s
    }

    /// `e` as a viewer on `team` hears it, or `None` if it mustn't.
    pub fn event(&self, team: Option<Team>, units: &[Unit], e: &SimEvent) -> Option<SimEvent> {
        if self.0.is_empty() {
            return Some(self.blur(team, *e));
        }
        let id = |x: UnitId| self.id(team, x);
        let foe = |x: UnitId| self.foe(team, x);
        Some(match *e {
            // Setting up or trading places with doubles is known to one's own side only.
            SimEvent::CastStarted { unit, slot, variant: v, .. } if foe(unit) && secret(units, unit, slot, v) => {
                return None;
            }
            SimEvent::Traded { unit, .. } if foe(unit) => return None,
            // What a double does to its enemies it does itself, on its own side its owner does.
            SimEvent::Damage { source, target, origin, kind, amount, absorbed, crit, at } => {
                let source = if foe(source) || team.is_none() { id(source) } else { self.owner(source) };
                SimEvent::Damage { source, target: id(target), origin, kind, amount, absorbed, crit, at }
            }
            SimEvent::Died { unit, at, .. } if self.kind(units, unit).is_some() => {
                SimEvent::Faded { unit: id(unit), kind: self.kind(units, unit).unwrap_or(SummonKind::Effigy), at }
            }
            SimEvent::Died { unit, killer, at, respawn_at } => {
                let killer = if foe(killer) { id(killer) } else { self.owner(killer) };
                SimEvent::Died { unit: id(unit), killer, at, respawn_at }
            }
            SimEvent::CastStarted { unit, slot, at, dir, point, fire_at, seq, variant } => {
                // A double's casts have no command behind them: its enemies aren't told of one.
                let seq = if foe(unit) { 0 } else { seq };
                SimEvent::CastStarted { unit: id(unit), slot, at, dir, point, fire_at, seq, variant }
            }
            SimEvent::Blocked { unit, at } => SimEvent::Blocked { unit: id(unit), at },
            SimEvent::MissileSpawned(mut m) => {
                m.owner = id(m.owner);
                return Some(self.blur(team, SimEvent::MissileSpawned(m)));
            }
            SimEvent::AreaSpawned(mut a) => {
                a.owner = id(a.owner);
                return Some(self.blur(team, SimEvent::AreaSpawned(a)));
            }
            SimEvent::BeamStarted(mut c) => {
                c.owner = id(c.owner);
                return Some(self.blur(team, SimEvent::BeamStarted(c)));
            }
            SimEvent::MissileHit { id: m, target, at } => SimEvent::MissileHit { id: m, target: id(target), at },
            SimEvent::AttackLaunched(mut b) => {
                (b.owner, b.target) = (id(b.owner), id(b.target));
                return Some(self.blur(team, SimEvent::AttackLaunched(b)));
            }
            SimEvent::AttackLanded { id: b, target, at, hit } => {
                SimEvent::AttackLanded { id: b, target: id(target), at, hit }
            }
            SimEvent::Respawned { unit, pos, at } => SimEvent::Respawned { unit: id(unit), pos, at },
            SimEvent::Blinked { unit, from, to, at } => SimEvent::Blinked { unit: id(unit), from, to, at },
            SimEvent::Dashed { unit, from, to, at, end_at } => {
                SimEvent::Dashed { unit: id(unit), from, to, at, end_at }
            }
            SimEvent::Shielded { unit, amount, at, until } => SimEvent::Shielded { unit: id(unit), amount, at, until },
            SimEvent::Healed { unit, amount, at } => SimEvent::Healed { unit: id(unit), amount, at },
            SimEvent::ItemUsed { unit, item, at, point, seq } => {
                let seq = if foe(unit) { 0 } else { seq };
                SimEvent::ItemUsed { unit: id(unit), item, at, point, seq }
            }
            SimEvent::Veiled { unit, team: t, center, radius, from, until } => {
                SimEvent::Veiled { unit: id(unit), team: t, center, radius, from, until }
            }
            SimEvent::Slammed { unit, by, pos, at } => SimEvent::Slammed { unit: id(unit), by: id(by), pos, at },
            SimEvent::Held { unit, by, at, own } => SimEvent::Held { unit: id(unit), by: id(by), at, own },
            SimEvent::Tied(mut t) => {
                t.owner = id(t.owner);
                for end in [&mut t.a, &mut t.b] {
                    if let TieEnd::Unit(u) = end {
                        *u = id(*u);
                    }
                }
                SimEvent::Tied(t)
            }
            SimEvent::FixturePlaced(mut f) => {
                f.owner = id(f.owner);
                return Some(self.blur(team, SimEvent::FixturePlaced(f)));
            }
            other => other,
        })
    }

    /// Numbers an enemy has no use for: how hard it will hit (a double's hits less) and the
    /// caster's own count of commands.
    fn blur(&self, team: Option<Team>, e: SimEvent) -> SimEvent {
        let foe = |t: Team| team.is_some_and(|v| v != t);
        match e {
            SimEvent::MissileSpawned(mut m) if foe(m.team) => {
                (m.power, m.cast_seq) = (0.0, 0);
                SimEvent::MissileSpawned(m)
            }
            SimEvent::AreaSpawned(mut a) if foe(a.team) => {
                (a.power, a.cast_seq) = (0.0, 0);
                SimEvent::AreaSpawned(a)
            }
            SimEvent::BeamStarted(mut c) if foe(c.team) => {
                (c.power, c.cast_seq) = (0.0, 0);
                SimEvent::BeamStarted(c)
            }
            SimEvent::AttackLaunched(mut b) if foe(b.team) => {
                b.power = 0.0;
                SimEvent::AttackLaunched(b)
            }
            SimEvent::FixturePlaced(mut f) if foe(f.team) => {
                f.cast_seq = 0;
                SimEvent::FixturePlaced(f)
            }
            e => e,
        }
    }
}

/// A cast that would tell an enemy about doubles.
fn secret(units: &[Unit], unit: UnitId, slot: u8, v: u8) -> bool {
    let effect = units.iter().find(|u| u.id == unit).and_then(|u| u.ability_at(slot, variant::effect(v)));
    matches!(effect.map(|a| a.effect), Some(Effect::Effigy(_) | Effect::Trade(_)))
}

/// What a viewer on `team` takes `u` for: its kind, and for its own side what it really is.
pub fn seems(u: &Unit, team: Option<Team>) -> (UnitKind, Option<(SummonKind, UnitId)>) {
    match u.summon {
        Some(s) if s.kind == SummonKind::Effigy && team.is_some_and(|t| t != u.team) => (UnitKind::Champion, None),
        Some(s) => (u.kind, Some((s.kind, s.owner))),
        None => (u.kind, None),
    }
}
