//! Bots with threads (docs/design/new-champion-troth.md) and on the end of one.

use mftr_bots::{Bots, Tier};
use mftr_sim::map::MapId;
use mftr_sim::vision::Vision;
use mftr_sim::world::{PlayerId, Rules, TieEnd, TieKind, World};
use mftr_sim::{ChampionId, Command, CommandKind, QPoint, SimEvent, SubTick, Team, Tick, UnitId, Vec2};

fn troth() -> ChampionId {
    mftr_sim::limits::load_champion_file(include_str!("../../mftr-sim/tests/troth.ron")).unwrap()
}

struct Scene {
    w: World,
    bots: Bots,
    ids: Vec<UnitId>,
    seq: u32,
}

impl Scene {
    /// Everyone at level 6; those marked are bots.
    fn new(seed: u64, who: &[(ChampionId, Team, Vec2, bool)]) -> Scene {
        let mut w = World::new(seed);
        w.set_map(MapId::Arena.shared());
        w.set_rules(Rules::ARAM);
        let mut bots = Bots::new(seed);
        let mut ids = Vec::new();
        for (i, (c, team, at, bot)) in who.iter().enumerate() {
            let id = w.spawn_champion(PlayerId(i as u8), *team, *c, *at);
            let p = &mut w.unit_mut(id).unwrap().state.progress;
            (p.level, p.ranks) = (6, [2, 2, 1, 1]);
            ids.push(id);
            if *bot {
                bots.add(PlayerId(i as u8), Tier::Elite);
            }
        }
        Scene { w, bots, ids, seq: 0 }
    }

    fn step(&mut self, orders: &[(u8, CommandKind)]) -> Vec<SimEvent> {
        let k = Tick(self.w.tick().0 + 1);
        let mut cmds = self.bots.think(&self.w, k);
        for (player, kind) in orders {
            self.seq += 1;
            let (player, sub) = (PlayerId(*player), SubTick::START);
            cmds.push(Command { player, seq: self.seq, tick: k, sub, kind: *kind });
        }
        self.w.step(&cmds);
        let events = self.w.take_events();
        let visions = [Vision::of(&self.w, Team::Blue), Vision::of(&self.w, Team::Red)];
        self.bots.observe(&self.w, &events, &visions);
        events
    }
}

fn share(s: &Scene, i: usize) -> f32 {
    let u = s.w.unit(s.ids[i]).unwrap();
    u.state.health / u.stats.max_health
}

const MID: Vec2 = Vec2::new(1700.0, 2000.0);

/// Two who stand together are tied to each other and pulled together, more often than not.
#[test]
fn a_bot_ties_two_and_hauls() {
    let (mut tied, mut hauled, mut knots) = (0, 0, 0);
    for seed in 0..8 {
        let foe = ChampionId::Bastion;
        let mut s = Scene::new(
            seed,
            &[
                (troth(), Team::Blue, MID, true),
                (foe, Team::Red, MID + Vec2::new(620.0, -120.0), false),
                (foe, Team::Red, MID + Vec2::new(640.0, 200.0), false),
                (ChampionId::Wren, Team::Blue, MID - Vec2::new(200.0, 0.0), true),
            ],
        );
        let (mut t, mut h, mut k) = (false, false, false);
        for _ in 0..(12 * 30) {
            for e in s.step(&[]) {
                if let SimEvent::Tied(x) = e {
                    t |= x.kind == TieKind::Thread && (x.b != TieEnd::Loose && x.a != TieEnd::Loose);
                    h |= x.haul_at.0 != 0;
                    k |= x.kind == TieKind::Knot;
                }
            }
        }
        (tied, hauled, knots) = (tied + t as u32, hauled + h as u32, knots + k as u32);
    }
    println!("of 8: {tied} tied, {hauled} hauled, {knots} knots");
    assert!(tied >= 6 && hauled >= 5 && knots >= 6, "{tied} tied, {hauled} hauled, {knots} knots");
}

/// A friend who's being hit is bound to her; not when she's nearly dead herself.
#[test]
fn a_bot_binds_whoever_is_hit() {
    let mut bound = [0, 0];
    for (i, health) in [0.9, 0.25].into_iter().enumerate() {
        for seed in 0..6 {
            let mut s = Scene::new(
                seed,
                &[
                    (troth(), Team::Blue, MID, true),
                    (ChampionId::Bastion, Team::Red, MID + Vec2::new(450.0, 0.0), false),
                    (ChampionId::Wren, Team::Blue, MID + Vec2::new(300.0, 0.0), false),
                ],
            );
            let me = s.w.unit_mut(s.ids[0]).unwrap();
            me.state.health = me.stats.max_health * health;
            let pal = s.ids[2];
            let mut any = false;
            for _ in 0..(4 * 30) {
                let low = share(&s, 0) < 0.35;
                let now = s
                    .step(&[(1, CommandKind::Attack(pal))])
                    .iter()
                    .any(|e| matches!(e, SimEvent::Tied(t) if t.kind == TieKind::Friend));
                assert!(!(now && low), "she can't bear it");
                any |= now;
            }
            bound[i] += any as u32;
        }
    }
    assert!(bound[0] >= 5, "{bound:?}");
}

/// Her thread turns white: a bot on it is off it before the pull, with a dash, more often than not.
#[test]
fn a_bot_gets_off_a_thread_that_is_about_to_pull() {
    let (mut hauls, mut away) = (0, 0);
    for seed in 0..24 {
        let mut s = Scene::new(
            seed,
            &[
                (troth(), Team::Blue, MID, false),
                (ChampionId::Shade, Team::Red, MID + Vec2::new(600.0, -100.0), false),
                (ChampionId::Bastion, Team::Red, MID + Vec2::new(600.0, 250.0), false),
            ],
        );
        let shade = s.ids[1];
        let mut throw = |s: &mut Scene, slot: u8, i: usize, ticks: u32| {
            let target = QPoint::from_vec2(s.w.unit(s.ids[i]).unwrap().state.pos);
            let mut events = s.step(&[(0, CommandKind::Cast { slot, target })]);
            for _ in 0..ticks {
                events.extend(s.step(&[]));
            }
            events
        };
        throw(&mut s, 0, 1, 30);
        throw(&mut s, 0, 2, 25);
        assert!(s.w.ties().iter().any(|t| t.has(shade) && t.has(s.ids[2])), "{:?}", s.w.ties());
        // Now somebody plays him.
        s.bots.add(PlayerId(1), Tier::Elite);
        s.step(&[]);
        if !s.w.ties().iter().any(|t| t.has(shade)) {
            continue; // off it at once: no haul to see
        }
        let events = throw(&mut s, 2, 0, 16);
        hauls += 1;
        away += events.iter().any(|e| matches!(e, SimEvent::Untied { snapped: true, .. })) as u32;
    }
    println!("{away} of {hauls} got away");
    assert!(hauls >= 12 && away * 2 >= hauls, "{away} of {hauls} got away");
}
