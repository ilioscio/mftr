//! Bots and the ground (25 §4.1): walls, tunnels, throws and braces used where they pay.

use mftr_bots::{Bots, Tier};
use mftr_sim::map::MapId;
use mftr_sim::terrain::FixtureKind;
use mftr_sim::vision::Vision;
use mftr_sim::world::{PlayerId, Rules, World};
use mftr_sim::{ChampionId, Command, CommandKind, SimEvent, SubTick, Team, Tick, UnitId, Vec2};

/// A bot (player 0, blue) and a foe who does as it's told (player 1, red), at level 6.
struct Scene {
    w: World,
    bots: Bots,
    me: UnitId,
    foe: UnitId,
    seq: u32,
}

impl Scene {
    fn new(seed: u64, bot: (ChampionId, Vec2), foe: (ChampionId, Vec2)) -> Scene {
        let mut w = World::new(seed);
        w.set_map(MapId::Arena.shared());
        w.set_rules(Rules::ARAM);
        let me = w.spawn_champion(PlayerId(0), Team::Blue, bot.0, bot.1);
        let foe = w.spawn_champion(PlayerId(1), Team::Red, foe.0, foe.1);
        for id in [me, foe] {
            let p = &mut w.unit_mut(id).unwrap().state.progress;
            (p.level, p.ranks) = (6, [2, 2, 1, 1]);
        }
        let mut bots = Bots::new(seed);
        bots.add(PlayerId(0), Tier::Elite);
        Scene { w, bots, me, foe, seq: 0 }
    }

    fn health(&mut self, id: UnitId, share: f32) {
        let u = self.w.unit_mut(id).unwrap();
        u.state.health = u.stats.max_health * share;
    }

    fn step(&mut self, order: Option<CommandKind>) -> Vec<SimEvent> {
        let k = Tick(self.w.tick().0 + 1);
        let mut cmds = self.bots.think(&self.w, k);
        if let Some(kind) = order {
            self.seq += 1;
            cmds.push(Command { player: PlayerId(1), seq: self.seq, tick: k, sub: SubTick::START, kind });
        }
        self.w.step(&cmds);
        let events = self.w.take_events();
        let visions = [Vision::of(&self.w, Team::Blue), Vision::of(&self.w, Team::Red)];
        self.bots.observe(&self.w, &events, &visions);
        events
    }
}

/// The Arena's wall runs from (2380, 650) to (2460, 1750). With somebody standing before it,
/// Bastion's haymaker is thrown so that it ends there.
#[test]
fn a_haymaker_goes_for_the_wall() {
    let mut slams = 0;
    for seed in 0..6 {
        // From an angle: the straight way in would throw them along the wall.
        let mut s = Scene::new(
            seed,
            (ChampionId::Bastion, Vec2::new(1900.0, 1200.0)),
            (ChampionId::Cairn, Vec2::new(2250.0, 1200.0)),
        );
        let foe = s.foe;
        for _ in 0..(8 * 30) {
            let hit = s.step(None).iter().any(|e| matches!(e, SimEvent::Slammed { unit, .. } if *unit == foe));
            if hit {
                slams += 1;
                break;
            }
        }
    }
    assert!(slams >= 5, "{slams} of 6 slammed");
}

/// Chased and nearly dead, Cairn puts ground between them: a wall, or a way out toward home.
#[test]
fn cairn_leaves_by_the_ground() {
    let (mut used, mut home_ward, mut digs) = (0, 0, 0);
    for seed in 0..6 {
        let mut s = Scene::new(
            seed,
            (ChampionId::Cairn, Vec2::new(1900.0, 1900.0)),
            (ChampionId::Bastion, Vec2::new(2250.0, 1900.0)),
        );
        let (me, foe) = (s.me, s.foe);
        s.health(me, 0.18);
        let home = s.w.map().layout.champion_spawn[0];
        let mut seen = None;
        for _ in 0..(4 * 30) {
            s.step(Some(CommandKind::Attack(me)));
            if !s.w.unit(me).unwrap().state.alive() {
                break;
            }
            if let Some(f) = s.w.fixtures().iter().find(|f| f.owner == me) {
                seen = Some(*f);
                break;
            }
        }
        let Some(f) = seen else { continue };
        used += 1;
        match f.kind {
            FixtureKind::Tunnel { .. } => {
                digs += 1;
                home_ward += (f.b.distance(home) < f.a.distance(home)) as u32;
            }
            _ => {
                let (a, b) = (s.w.unit(me).unwrap().state.pos, s.w.unit(foe).unwrap().state.pos);
                let mid = f.nearest(a.lerp(b, 0.5));
                assert!(mid.distance(a) < a.distance(b) + 100.0, "the wall isn't between them");
            }
        }
    }
    assert!(used >= 5, "{used} of 6 used the ground");
    assert_eq!(home_ward, digs, "tunnels lead home");
}

/// A brace is let go while somebody stands in it.
#[test]
fn a_brace_bursts_on_somebody() {
    let (mut pressed, mut caught) = (0, 0);
    for seed in 0..6 {
        let mut s = Scene::new(
            seed,
            (ChampionId::Bastion, Vec2::new(1700.0, 2000.0)),
            (ChampionId::Ember, Vec2::new(1950.0, 2000.0)),
        );
        let (me, foe) = (s.me, s.foe);
        for _ in 0..(15 * 30) {
            let mut let_go = false;
            for e in s.step(Some(CommandKind::Attack(me))) {
                let_go |= matches!(e, SimEvent::CastStarted { unit, slot: 1, variant: 1, .. } if unit == me);
            }
            if let_go {
                pressed += 1;
                let gap = s.w.unit(me).unwrap().state.pos.distance(s.w.unit(foe).unwrap().state.pos);
                caught += (gap < 420.0) as u32;
            }
            if !s.w.unit(foe).unwrap().state.alive() {
                break;
            }
        }
    }
    assert!(pressed >= 4, "{pressed} releases");
    assert!(caught * 10 >= pressed * 9, "{caught} of {pressed} caught somebody");
}

/// Shots that bend or gather speed are dodged by where they'll be, not along a straight line.
#[test]
fn a_rolling_stone_is_stepped_out_of() {
    let count = |dodge: bool| {
        let mut hits = 0;
        for seed in 0..20 {
            let mut s = Scene::new(
                seed,
                (ChampionId::Quill, Vec2::new(1500.0, 2000.0)),
                (ChampionId::Cairn, Vec2::new(2250.0, 2000.0)),
            );
            if !dodge {
                s.bots = Bots::new(seed);
            }
            let me = s.me;
            for i in 0..60 {
                let at = s.w.unit(me).unwrap().state.pos;
                let order = (i == 10).then(|| CommandKind::Cast { slot: 0, target: mftr_sim::QPoint::from_vec2(at) });
                hits += s.step(order).iter().any(|e| {
                    matches!(e, SimEvent::Damage { target, origin: mftr_sim::world::DamageOrigin::Ability(0), .. }
                            if *target == me)
                }) as u32;
            }
        }
        hits
    };
    let (moving, still) = (count(true), count(false));
    assert!(still >= 15, "standing still: {still} of 20 hit");
    assert!(moving * 2 <= still, "dodging: {moving} hit against {still}");
}
