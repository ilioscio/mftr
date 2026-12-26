//! Doc 25's first five kits in play, on an open plane with walls where a test wants them.

use super::*;
use crate::champion::ChampionId;
use crate::math::QPoint;

fn block(x0: f32, y0: f32, x1: f32, y1: f32) -> Vec<Vec2> {
    vec![Vec2::new(x0, y0), Vec2::new(x1, y0), Vec2::new(x1, y1), Vec2::new(x0, y1)]
}

struct Scene {
    w: World,
    me: UnitId,
    ev: Vec<SimEvent>,
    seq: u32,
}

impl Scene {
    fn new(who: ChampionId, walls: Vec<Vec<Vec2>>) -> Scene {
        let mut w = World::new(7);
        w.set_map(Arc::new(Map::new(MapId::Arena, walls, vec![], Some(Vec2::new(6000.0, 6000.0)))));
        let me = w.spawn_champion(PlayerId(0), Team::Blue, who, Vec2::new(2000.0, 2000.0));
        w.unit_mut(me).unwrap().state.progress.ranks = [1; 4];
        w.step(&[]);
        Scene { w, me, ev: Vec::new(), seq: 0 }
    }

    fn foe(&mut self, x: f32, y: f32) -> UnitId {
        let n = self.w.units().len() as u8;
        self.w.spawn_champion(PlayerId(n), Team::Red, ChampionId::Ember, Vec2::new(x, y))
    }

    fn order(&mut self, kind: CommandKind) {
        self.seq += 1;
        let c = Command { player: PlayerId(0), seq: self.seq, tick: self.w.tick().next(), sub: SubTick::new(0), kind };
        self.w.step(&[c]);
        self.ev.extend(self.w.take_events());
    }

    fn cast(&mut self, slot: u8, x: f32, y: f32) {
        self.order(CommandKind::Cast { slot, target: QPoint::from_vec2(Vec2::new(x, y)) });
    }

    fn go(&mut self, x: f32, y: f32) {
        self.order(CommandKind::MoveTo(QPoint::from_vec2(Vec2::new(x, y))));
    }

    fn run(&mut self, ms: u64) {
        for _ in 0..ms * 30 / 1000 {
            self.w.step(&[]);
            self.ev.extend(self.w.take_events());
        }
    }

    fn st(&self, u: UnitId) -> UnitState {
        self.w.unit(u).unwrap().state
    }

    fn pos(&self) -> Vec2 {
        self.st(self.me).pos
    }

    fn hits(&self, who: UnitId) -> Vec<f32> {
        self.ev
            .iter()
            .filter_map(|e| match *e {
                SimEvent::Damage { target, amount, absorbed, .. } if target == who => Some(amount + absorbed),
                _ => None,
            })
            .collect()
    }

    fn slams(&self) -> usize {
        self.ev.iter().filter(|e| matches!(e, SimEvent::Slammed { .. })).count()
    }

    fn missiles(&self) -> Vec<Missile> {
        self.ev.iter().filter_map(|e| if let SimEvent::MissileSpawned(m) = e { Some(*m) } else { None }).collect()
    }
}

#[test]
fn a_boulder_rolls_faster_and_bursts_against_a_wall() {
    let mut s = Scene::new(ChampionId::Cairn, vec![block(3000.0, 1500.0, 3100.0, 2500.0)]);
    let beside = s.foe(2950.0, 2130.0);
    s.cast(0, 4000.0, 2000.0);
    s.run(3000);
    let m = s.missiles()[0];
    assert!(m.speed_at(900.0) > 2.0 * m.spec.speed);
    assert_eq!(s.hits(beside).len(), 1, "the burst reaches past the path");
    let st = s.st(beside);
    assert!(st.stunned_until > SimTime(0) && st.slowed_until == SimTime(0), "a wall throws them up instead");
}

#[test]
fn a_standing_stone_blocks_the_way_and_enemy_shots_then_goes() {
    let mut s = Scene::new(ChampionId::Cairn, vec![]);
    let foe = s.foe(3200.0, 2000.0);
    s.cast(1, 2600.0, 2000.0);
    s.run(900);
    assert!(!s.w.map().segment_clear(Vec2::new(2300.0, 2000.0), Vec2::new(2900.0, 2000.0), 30.0));
    // A rival's shot ends on it; Cairn's own rolls... into the wall as well.
    let k = s.w.tick().next();
    s.w.step(&[Command {
        player: PlayerId(1),
        seq: 1,
        tick: k,
        sub: SubTick::new(0),
        kind: CommandKind::Cast { slot: 0, target: QPoint::from_vec2(Vec2::new(2000.0, 2000.0)) },
    }]);
    s.run(1500);
    assert!(s.hits(s.me).is_empty(), "the stone took it");
    s.run(4000);
    assert!(s.w.fixtures().is_empty());
    assert!(s.w.map().segment_clear(Vec2::new(2300.0, 2000.0), Vec2::new(2900.0, 2000.0), 30.0));
    let _ = foe;
}

#[test]
fn the_hollow_way_carries_anyone_one_way_and_shields_friends() {
    let mut s = Scene::new(ChampionId::Cairn, vec![block(2300.0, 1000.0, 2500.0, 3000.0)]);
    s.cast(2, 2900.0, 2000.0);
    s.run(700);
    let mouth = s.w.fixtures()[0].a;
    s.go(mouth.x, mouth.y);
    s.run(1800);
    assert!(s.pos().x > 2600.0, "through the wall: {:?}", s.pos());
    assert!(s.st(s.me).shield > 0.0);
    // Its far end takes nobody back.
    let end = s.w.fixtures()[0].b;
    s.go(end.x, end.y);
    s.run(1000);
    assert!(s.pos().x > 2600.0);
    // An enemy walks into the mouth: through as well, without a shield.
    let foe = s.foe(mouth.x, mouth.y);
    let kind = CommandKind::MoveTo(QPoint::from_vec2(mouth));
    let tick = s.w.tick().next();
    s.w.step(&[Command { player: PlayerId(1), seq: 1, tick, sub: SubTick::new(0), kind }]);
    s.run(1500);
    assert!(s.st(foe).pos.x > 2600.0 && s.st(foe).shield == 0.0);
}

#[test]
fn the_long_wall_is_ridden_until_a_move_order() {
    let mut s = Scene::new(ChampionId::Cairn, vec![]);
    let foe = s.foe(2700.0, 2000.0);
    s.cast(3, 4000.0, 2000.0);
    s.run(1400);
    assert_eq!(s.hits(foe).len(), 1, "thrown up once");
    assert!(s.pos().x > 2300.0, "riding: {:?}", s.pos());
    s.go(2600.0, 2800.0);
    s.run(200);
    let p = s.pos();
    assert!(s.st(s.me).dash.is_none() && s.w.map().walkable(p, 34.0), "hopped off onto open ground: {p:?}");
    // Left alone it carries him to its end.
    let mut s = Scene::new(ChampionId::Cairn, vec![]);
    s.cast(3, 4000.0, 2000.0);
    s.run(2500);
    assert!(s.pos().x > 3250.0, "{:?}", s.pos());
}

#[test]
fn haymaker_into_a_wall_stuns_and_shatters() {
    let hit = |walls: Vec<Vec<Vec2>>| {
        let mut s = Scene::new(ChampionId::Bastion, walls);
        let foe = s.foe(2200.0, 2000.0);
        s.cast(2, 2200.0, 2000.0);
        s.run(900);
        (s.st(foe), s.hits(foe).len(), s.slams(), s.st(s.me).shield, SimTime::end_of(s.w.tick()))
    };
    let (st, hits, slams, shield, now) = hit(vec![]);
    assert!((st.pos.x - 2525.0).abs() < 5.0, "{:?}", st.pos);
    assert!(hits == 1 && slams == 0 && shield == 0.0 && st.stunned_until <= now, "held only a moment in the open");
    let (st, hits, slams, shield, now) = hit(vec![block(2400.0, 1500.0, 2500.0, 2500.0)]);
    assert!(st.pos.x < 2370.0 && st.stunned_until > now);
    assert!(hits == 2 && slams == 1 && shield > 0.0, "{hits} {slams} {shield}");
}

#[test]
fn breakthrough_goes_through_the_wall_with_him_and_unbinds_him() {
    let mut s = Scene::new(ChampionId::Bastion, vec![block(2500.0, 1000.0, 2700.0, 3000.0)]);
    let foe = s.foe(2250.0, 2000.0);
    let armor = s.w.unit(s.me).unwrap().stats.armor;
    s.cast(3, 2300.0, 2000.0);
    s.run(1800);
    assert!(s.st(foe).pos.x > 2760.0, "through: {:?}", s.st(foe).pos);
    assert!(s.pos().x > 2760.0, "and he follows: {:?}", s.pos());
    let me = s.w.unit(s.me).unwrap();
    assert!(me.state.kit.formed(SimTime::end_of(s.w.tick())) && me.stats.armor < armor * 0.7);
    s.run(8000);
    assert!((s.w.unit(s.me).unwrap().stats.armor - armor).abs() < 0.01);
}

#[test]
fn the_chain_pulls_people_or_him() {
    let mut s = Scene::new(ChampionId::Bastion, vec![block(2700.0, 1500.0, 2800.0, 2500.0)]);
    s.cast(0, 3000.0, 2000.0);
    s.run(1500);
    assert!((s.pos().x - 2660.0).abs() < 10.0, "to the wall: {:?}", s.pos());
    let mut s = Scene::new(ChampionId::Bastion, vec![block(2700.0, 1500.0, 2800.0, 2500.0)]);
    let foe = s.foe(2500.0, 2000.0);
    s.cast(0, 3000.0, 2000.0);
    s.run(1500);
    assert!(s.st(foe).pos.x < 2200.0 && s.pos().x == 2000.0);
}

#[test]
fn rimeguard_gives_back_what_it_took() {
    let burst = |strikes: u32, release: bool| {
        let mut s = Scene::new(ChampionId::Bastion, vec![]);
        let foe = s.foe(2150.0, 2000.0);
        s.cast(1, 2100.0, 2000.0);
        let me = s.me;
        for _ in 0..strikes {
            let by = Hitter::find(s.w.units(), foe, SimTime(0));
            let at = SimTime::end_of(s.w.tick());
            let u = s.w.unit_mut(me).unwrap();
            deal_damage(u, &by, DamageOrigin::Attack, 100.0, DamageKind::True, at, &mut Vec::new());
        }
        s.run(400);
        if release {
            s.cast(1, 2100.0, 2000.0);
            s.run(100);
        } else {
            s.run(1800);
        }
        s.hits(foe)
    };
    let (empty, full, early) = (burst(0, false), burst(3, false), burst(3, true));
    assert_eq!((empty.len(), full.len(), early.len()), (1, 1, 1));
    assert!(full[0] > empty[0] + 60.0, "{empty:?} {full:?}");
    assert!((early[0] - full[0]).abs() < 0.01);
}

#[test]
fn the_star_forks_on_a_hit_and_on_request() {
    let mut s = Scene::new(ChampionId::Quill, vec![]);
    let front = s.foe(2600.0, 2000.0);
    let side = s.foe(2500.0, 2400.0);
    s.cast(0, 3000.0, 2000.0);
    s.run(1500);
    assert_eq!((s.missiles().len(), s.hits(front).len(), s.hits(side).len()), (3, 1, 1));
    // Asked: level with somebody the star itself passes by.
    let mut s = Scene::new(ChampionId::Quill, vec![]);
    let side = s.foe(2800.0, 1600.0);
    s.cast(0, 3000.0, 2000.0);
    while !s.w.missiles().iter().any(|m| m.position_at(SimTime::end_of(s.w.tick())).x > 2770.0) {
        s.run(34);
    }
    s.cast(0, 3000.0, 2000.0);
    s.run(1000);
    assert_eq!((s.missiles().len(), s.hits(side).len()), (3, 1));
}

#[test]
fn the_crescent_bows_left_and_bursts_where_it_was_aimed() {
    let mut s = Scene::new(ChampionId::Quill, vec![]);
    let (path, end) = (s.foe(2400.0, 2000.0), s.foe(2800.0, 2100.0));
    s.cast(1, 2800.0, 2000.0);
    s.run(2000);
    assert!(s.hits(path).is_empty(), "swung around");
    assert!(!s.hits(end).is_empty() && s.st(end).slowed_until > SimTime(0));
}

#[test]
fn recoil_kicks_her_over_a_wall() {
    let mut s = Scene::new(ChampionId::Quill, vec![block(1750.0, 1500.0, 1850.0, 2500.0)]);
    let foe = s.foe(2200.0, 2000.0);
    s.cast(2, 2200.0, 2000.0);
    s.run(800);
    assert_eq!(s.hits(foe).len(), 1);
    assert!(s.pos().x < 1690.0, "{:?}", s.pos());
    assert!(s.w.map().walkable(s.pos(), 34.0));
}

#[test]
fn the_lance_flies_her_backwards_and_a_stun_drops_her() {
    let mut s = Scene::new(ChampionId::Quill, vec![]);
    let foe = s.foe(2500.0, 2000.0);
    s.cast(3, 3000.0, 2000.0);
    s.run(3000);
    let hits = s.hits(foe);
    assert_eq!(hits.len(), 7);
    assert!(hits.windows(2).all(|h| h[1] > h[0] - 0.01), "farther and farther: {hits:?}");
    assert!((s.pos().x - 1580.0).abs() < 5.0, "{:?}", s.pos());
}

#[test]
fn a_banked_shot_hits_harder() {
    let mut s = Scene::new(ChampionId::Wren, vec![block(2400.0, 2300.0, 3400.0, 2400.0)]);
    let foe = s.foe(3100.0, 1950.0);
    s.cast(0, 2600.0, 2300.0);
    s.run(1500);
    let all = s.missiles();
    assert!(all.len() >= 2 && all[1].dir.y < 0.0 && all[1].power > all[0].power * 1.3, "{all:?}");
    assert_eq!(s.hits(foe).len(), 1);
}

#[test]
fn a_bolt_through_the_trinket_finds_somebody() {
    let mut s = Scene::new(ChampionId::Wren, vec![]);
    let foe = s.foe(2500.0, 2600.0);
    s.cast(1, 2500.0, 2000.0);
    s.run(600);
    s.cast(0, 3000.0, 2000.0);
    s.run(1200);
    assert_eq!(s.hits(foe).len(), 1);
}

#[test]
fn skip_goes_on_only_beside_somebody() {
    let mut s = Scene::new(ChampionId::Wren, vec![]);
    s.cast(2, 2300.0, 2000.0);
    s.run(500);
    s.cast(2, 2600.0, 2000.0);
    s.run(500);
    assert!((s.pos().x - 2300.0).abs() < 1.0, "alone: one hop: {:?}", s.pos());
    let mut s = Scene::new(ChampionId::Wren, vec![]);
    s.foe(2300.0, 2100.0);
    s.foe(2600.0, 2100.0);
    s.foe(2900.0, 2100.0);
    for i in 1..=4 {
        s.cast(2, 2000.0 + 300.0 * i as f32, 2000.0);
        s.run(500);
    }
    assert!((s.pos().x - 2900.0).abs() < 15.0, "three hops and no fourth: {:?}", s.pos());
}

#[test]
fn attacks_and_the_due_jump_between_enemies() {
    let mut s = Scene::new(ChampionId::Wren, vec![]);
    let (a, b) = (s.foe(2400.0, 2000.0), s.foe(2600.0, 2200.0));
    s.order(CommandKind::Attack(a));
    s.run(700);
    let (x, y) = (s.hits(a), s.hits(b));
    assert!((y[0] / x[0] - 0.45).abs() < 0.01, "{x:?} {y:?}");
    let mut s = Scene::new(ChampionId::Wren, vec![]);
    let (a, b) = (s.foe(2400.0, 2000.0), s.foe(2600.0, 2200.0));
    s.cast(3, 3000.0, 2000.0);
    s.run(3000);
    assert_eq!(s.hits(a).len() + s.hits(b).len(), 7, "back and forth");
}

#[test]
fn thermal_pierces_and_soars() {
    let mut s = Scene::new(ChampionId::Vesper, vec![block(2300.0, 1000.0, 2900.0, 3000.0)]);
    let (a, b) = (s.foe(3100.0, 2000.0), s.foe(3350.0, 2000.0));
    s.cast(0, 4000.0, 2000.0);
    s.run(1500);
    assert_eq!((s.hits(a).len(), s.hits(b).len()), (1, 1), "past its plain range of 1,000");
}

#[test]
fn a_dash_into_a_wall_skims_around_its_corner() {
    let mut s = Scene::new(ChampionId::Vesper, vec![block(2100.0, 1500.0, 2300.0, 2300.0)]);
    s.cast(2, 2200.0, 2200.0);
    s.run(1500);
    assert!(s.pos().x > 2300.0, "{:?}", s.pos());
    assert!(s.w.map().walkable(s.pos(), 34.0));
}

#[test]
fn on_the_wing_she_crosses_walls_and_lands_beside_them() {
    let mut s = Scene::new(ChampionId::Vesper, vec![block(2500.0, 1000.0, 3200.0, 3000.0)]);
    s.cast(3, 0.0, 0.0);
    s.go(2850.0, 2000.0);
    s.run(4000);
    assert!(s.pos().distance(Vec2::new(2850.0, 2000.0)) < 5.0, "over the wall: {:?}", s.pos());
    s.run(3000);
    assert!(s.w.map().walkable(s.pos(), 34.0) && !s.st(s.me).flying(), "down again: {:?}", s.pos());
}

#[test]
fn the_duskline_hides_her_along_the_wall() {
    let mut s = Scene::new(ChampionId::Vesper, vec![block(2100.0, 1000.0, 2300.0, 3000.0)]);
    s.foe(1500.0, 2000.0);
    let seen = |s: &Scene| crate::vision::Vision::of(&s.w, Team::Red).sees_unit(s.w.map(), s.w.unit(s.me).unwrap());
    s.run(200);
    assert!(seen(&s));
    s.cast(1, 2100.0, 2000.0);
    s.run(1500);
    assert!(!seen(&s) && s.w.veils().len() == 5, "{}", s.w.veils().len());
}
