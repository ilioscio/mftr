//! An anchor and the ground it holds (`mftr_sim::anchor`), in play, with the kit they're made for.

use mftr_sim::ability::{Cc, Effect, variant};
use mftr_sim::balance::{BUDGET, over, price};
use mftr_sim::map::{Map, MapId};
use mftr_sim::terrain::FixtureKind;
use mftr_sim::world::{AimRole, AimShape, World};
use mftr_sim::{
    ChampionId, Command, CommandKind, PlayerId, QPoint, SimDuration, SimEvent, SimTime, SubTick, Team, UnitId, Vec2,
};

const KEDGE: &str = include_str!("kedge.ron");
const ME: PlayerId = PlayerId(1);
const FOE: PlayerId = PlayerId(2);
const PAL: PlayerId = PlayerId(3);
const HOME: Vec2 = Vec2::new(2000.0, 2000.0);
const Q: u8 = 0;
const W: u8 = 1;
const E: u8 = 2;
const R: u8 = 3;

fn v(x: f32, y: f32) -> Vec2 {
    Vec2::new(x, y)
}

fn kedge() -> ChampionId {
    mftr_sim::limits::load_champion_file(KEDGE).unwrap()
}

struct Quay {
    w: World,
    seq: u32,
    events: Vec<SimEvent>,
    me: UnitId,
    foe: UnitId,
    pal: UnitId,
}

impl Quay {
    fn new(foe: ChampionId, at: Vec2) -> Quay {
        let mut w = World::new(11);
        let me = w.spawn_champion(ME, Team::Blue, kedge(), HOME);
        let foe = w.spawn_champion(FOE, Team::Red, foe, at);
        let pal = w.spawn_champion(PAL, Team::Blue, ChampionId::Wren, v(1000.0, 3000.0));
        let mut q = Quay { w, seq: 0, events: Vec::new(), me, foe, pal };
        q.step(&[]);
        q
    }

    /// A wall from x 2300 to 2400.
    fn walled(mut self) -> Quay {
        let wall = vec![v(2300.0, 1000.0), v(2400.0, 1000.0), v(2400.0, 3000.0), v(2300.0, 3000.0)];
        let map = Map::new(MapId::Custom, vec![wall], Vec::new(), Some(v(4500.0, 4500.0)));
        self.w.set_map(std::sync::Arc::new(map));
        self
    }

    fn step(&mut self, cmds: &[(PlayerId, CommandKind)]) {
        let tick = self.w.tick().next();
        let cmds: Vec<Command> = cmds
            .iter()
            .map(|(player, kind)| {
                self.seq += 1;
                Command { player: *player, seq: self.seq, tick, sub: SubTick::START, kind: *kind }
            })
            .collect();
        self.w.step(&cmds);
        self.events.extend(self.w.take_events());
    }

    fn cast(&mut self, who: PlayerId, slot: u8, at: Vec2) {
        self.step(&[(who, CommandKind::Cast { slot, target: QPoint::from_vec2(at) })]);
    }

    fn walk(&mut self, who: PlayerId, to: Vec2) {
        self.step(&[(who, CommandKind::MoveTo(QPoint::from_vec2(to)))]);
    }

    fn wait(&mut self, seconds: f32) {
        for _ in 0..(seconds * 30.0).round() as u32 {
            self.step(&[]);
        }
    }

    /// Throw the anchor to `at`, and wait until it stands there.
    fn plant(&mut self, at: Vec2) {
        self.cast(ME, W, at);
        self.wait(1.0);
        assert!(self.anchor().is_some_and(|a| a.distance(at) < 1.0), "planted: {:?}", self.anchor());
        self.events.clear();
    }

    fn now(&self) -> SimTime {
        SimTime::end_of(self.w.tick())
    }

    fn anchor(&self) -> Option<Vec2> {
        self.w.fixtures().iter().find(|f| f.kind == FixtureKind::Anchor && f.active(self.now())).map(|f| f.a)
    }

    fn pos(&self, id: UnitId) -> Vec2 {
        self.w.unit(id).unwrap().state.pos
    }

    fn hurts(&self, id: UnitId) -> Vec<f32> {
        let of = |e: &SimEvent| match *e {
            SimEvent::Damage { target, amount, absorbed, .. } if target == id => Some(amount + absorbed),
            _ => None,
        };
        self.events.iter().filter_map(of).collect()
    }

    fn held(&self) -> Vec<(UnitId, bool)> {
        let of = |e: &SimEvent| if let SimEvent::Held { unit, own, .. } = *e { Some((unit, own)) } else { None };
        self.events.iter().filter_map(of).collect()
    }

    fn ready(&self, id: UnitId, slot: u8) -> bool {
        self.w.unit(id).unwrap().can_cast(self.now(), slot)
    }

    /// Forget every cooldown and level up.
    fn grown(&mut self) {
        for id in [self.me, self.foe, self.pal] {
            let u = self.w.unit_mut(id).unwrap();
            u.state.progress.ranks = [1; 4];
            u.state.cooldowns = Default::default();
        }
    }
}

#[test]
fn she_is_within_the_limits_and_the_budget() {
    let def = kedge().def();
    let p = price(def);
    println!("{p:?}: {:.1} of {BUDGET}", p.total());
    assert!(over(def).is_none(), "{:?}", over(def));
}

#[test]
fn her_file_reads_back_as_it_was_written() {
    let def = *kedge().def();
    let text = mftr_sim::data::write_champion(&def, "");
    assert_eq!(mftr_sim::data::read_champion(&text).unwrap(), def);
}

#[test]
fn every_ability_starts_where_the_anchor_stands() {
    let mut q = Quay::new(ChampionId::Rook, v(2560.0, 2000.0));
    q.grown();
    // In hand Slew doesn't reach him.
    q.cast(ME, Q, v(2560.0, 2000.0));
    q.wait(0.6);
    assert!(q.hurts(q.foe).is_empty());
    q.grown();
    q.plant(v(2560.0, 2100.0));
    q.cast(ME, Q, v(1000.0, 1000.0)); // it goes round: where she points is nothing
    q.wait(0.6);
    assert_eq!(q.hurts(q.foe).len(), 1, "from the anchor");
    q.cast(ME, E, v(0.0, 0.0));
    let f = *q.w.fixtures().iter().find(|f| f.kind == FixtureKind::Hold).unwrap();
    assert_eq!((f.a, f.radius), (v(2560.0, 2100.0), 350.0));
    assert_eq!(f.until.0 - f.from.0, SimDuration::from_millis(2500).0, "start and end are both known");
    assert!(f.from > q.now(), "and it's shown before it holds");
}

#[test]
fn the_flukes_hit_hardest() {
    let blow = |x: f32| {
        let mut q = Quay::new(ChampionId::Rook, v(2000.0 + x, 2000.0));
        q.grown();
        q.cast(ME, Q, v(3000.0, 2000.0));
        q.wait(0.6);
        q.hurts(q.foe)[0]
    };
    let (near, far) = (blow(135.0), blow(290.0));
    assert!((far / near - 1.4).abs() < 0.01, "{near} {far}");
}

#[test]
fn it_lands_where_everyone_saw_it_go_and_slows() {
    let mut q = Quay::new(ChampionId::Rook, v(2500.0, 2000.0));
    q.grown();
    q.cast(ME, W, v(2500.0, 2000.0));
    q.wait(0.5);
    assert!(q.anchor().is_none() && q.hurts(q.foe).is_empty(), "still in the air");
    q.wait(0.5);
    assert_eq!(q.anchor(), Some(v(2500.0, 2000.0)));
    assert_eq!(q.hurts(q.foe).len(), 1);
    assert_eq!(q.w.unit(q.foe).unwrap().state.slow, 30);
    // Farther than she can throw: as far as she can.
    let mut q = Quay::new(ChampionId::Rook, v(4000.0, 2000.0));
    q.grown();
    q.cast(ME, W, v(4000.0, 2000.0));
    q.wait(1.0);
    assert_eq!(q.anchor(), Some(v(2600.0, 2000.0)));
}

#[test]
fn bare_hands_are_quick_and_soft() {
    let mut q = Quay::new(ChampionId::Rook, v(4000.0, 4000.0));
    q.grown();
    let before = q.w.unit(q.me).unwrap().clone();
    q.plant(v(2500.0, 2000.0));
    let bare = q.w.unit(q.me).unwrap().clone();
    assert!((bare.stats.armor - before.stats.armor * 0.8).abs() < 0.01);
    assert!((bare.stats.magic_resist - before.stats.magic_resist * 0.8).abs() < 0.01);
    assert_eq!(bare.stats.move_speed, before.stats.move_speed + 30.0);
    let speed = |u: &mftr_sim::Unit| u.attack.unwrap().attack_speed;
    assert!((speed(&bare) - speed(&before) * 1.5).abs() < 1e-4);
    // She walks to it: hers again, with a shield, and only now does the throw cool down.
    q.walk(ME, v(2500.0, 2000.0));
    assert!(q.ready(q.me, W), "she could haul");
    q.wait(1.6);
    let u = q.w.unit(q.me).unwrap();
    assert!(q.anchor().is_none() && u.state.kit.planted().is_none(), "in hand at {:?}", u.state.pos);
    assert!((u.state.shield - 0.08 * u.stats.max_health).abs() < 0.01, "{}", u.state.shield);
    assert_eq!(u.stats, before.stats);
    let left = (u.state.cooldowns[1].0 - q.now().0) as f32 / 1920.0;
    assert!(left > 13.0 && left <= 14.0, "{left}");
    // Not so soon again.
    q.grown();
    q.w.unit_mut(q.me).unwrap().state.shield = 0.0;
    let here = q.pos(q.me);
    q.cast(ME, W, here);
    q.wait(1.0);
    assert!(q.anchor().is_none() && q.w.unit(q.me).unwrap().state.shield == 0.0);
}

#[test]
fn the_weight_is_in_the_first_blow_only_with_it_in_hand() {
    let blow = |planted: bool| {
        let mut q = Quay::new(ChampionId::Rook, v(2150.0, 2000.0));
        q.grown();
        if planted {
            q.plant(v(1450.0, 2000.0));
        }
        q.step(&[(ME, CommandKind::Attack(q.foe))]);
        while q.hurts(q.foe).is_empty() {
            q.step(&[]);
        }
        q.hurts(q.foe)[0]
    };
    let u = Quay::new(ChampionId::Rook, v(2150.0, 2000.0));
    let (me, foe) = (u.w.unit(u.me).unwrap(), u.w.unit(u.foe).unwrap());
    let more = (blow(false) - blow(true)) * (1.0 + foe.stats.armor / 100.0);
    assert!((more - 0.03 * me.stats.max_health).abs() < 0.1, "{more}");
}

#[test]
fn she_hauls_over_a_wall() {
    let mut q = Quay::new(ChampionId::Rook, v(4000.0, 4000.0)).walled();
    q.grown();
    q.plant(v(2580.0, 2000.0));
    q.cast(ME, W, v(0.0, 0.0));
    q.wait(0.9);
    assert!(q.pos(q.me).distance(v(2580.0, 2000.0)) < 1.0, "{:?}", q.pos(q.me));
    assert!(q.anchor().is_none() && !q.ready(q.me, W), "in hand, and on cooldown");
}

#[test]
fn a_haul_pressed_while_it_flies_waits_for_it_to_bite() {
    let mut q = Quay::new(ChampionId::Rook, v(4000.0, 4000.0));
    q.grown();
    q.cast(ME, W, v(2500.0, 2000.0));
    q.wait(0.4);
    q.cast(ME, W, v(0.0, 0.0));
    assert_eq!(q.pos(q.me), HOME);
    q.wait(1.2);
    assert!(q.pos(q.me).distance(v(2500.0, 2000.0)) < 1.0 && q.anchor().is_none());
}

#[test]
fn it_goes_with_her_when_she_falls_and_out_of_reach_she_cant_haul() {
    let mut q = Quay::new(ChampionId::Rook, v(4000.0, 4000.0));
    q.grown();
    q.plant(v(2500.0, 2000.0));
    q.w.unit_mut(q.me).unwrap().state.pos = v(1400.0, 2000.0);
    q.cast(ME, W, v(2500.0, 2000.0));
    q.wait(0.2);
    assert_eq!(q.pos(q.me), v(1400.0, 2000.0), "1,100 is too far");
    q.w.unit_mut(q.me).unwrap().state.health = 1.0;
    q.w.unit_mut(q.foe).unwrap().state.pos = v(1530.0, 2000.0);
    q.step(&[(FOE, CommandKind::Attack(q.me))]);
    q.wait(1.0);
    assert!(!q.w.unit(q.me).unwrap().state.alive());
    assert!(q.anchor().is_none());
    assert!(q.events.iter().any(|e| matches!(e, SimEvent::FixtureGone { .. })), "everyone is told");
}

impl Quay {
    /// Hold the ground where she stands.
    fn hold(&mut self) {
        self.cast(ME, E, HOME);
        self.wait(0.5);
        self.events.clear();
    }
}

#[test]
fn nobody_dashes_or_blinks_off_held_ground_and_it_costs_them_nothing() {
    // Vesper's hop, Wren's, a lunge and a flash; from within, and from just outside.
    for (c, slot) in [(ChampionId::Vesper, E), (ChampionId::Wren, E), (ChampionId::Quill, 4)] {
        let mut q = Quay::new(c, v(2200.0, 2000.0));
        q.grown();
        q.hold();
        let at = q.pos(q.foe);
        q.cast(FOE, slot, v(2900.0, 2000.0));
        q.wait(0.3);
        assert_eq!(q.pos(q.foe), at, "{c:?} {slot}");
        assert!(q.ready(q.foe, slot), "{c:?} {slot}: not spent");
        assert_eq!(q.held(), [(q.foe, true)], "{c:?} {slot}: told once");
        q.wait(2.6);
        q.cast(FOE, slot, v(2900.0, 2000.0));
        q.wait(0.3);
        assert!(q.pos(q.foe).x > at.x + 100.0, "{c:?} {slot}: over");
    }
    let mut q = Quay::new(ChampionId::Quill, v(2360.0, 2000.0));
    q.grown();
    q.hold();
    q.cast(FOE, 4, v(2900.0, 2000.0));
    assert!(q.pos(q.foe).x > 2500.0, "ten units outside");
}

#[test]
fn a_blow_that_would_push_only_lands() {
    // Bastion's hook and his punch.
    for slot in [Q, E] {
        let hit = |hold: bool| {
            let mut q = Quay::new(ChampionId::Bastion, v(2260.0, 2000.0));
            q.grown();
            if hold {
                q.hold();
            }
            q.cast(FOE, slot, HOME);
            q.wait(1.2);
            (q.hurts(q.me), q.pos(q.me), q.held())
        };
        let (free, held) = (hit(false), hit(true));
        assert!(free.1.distance(HOME) > 50.0, "{slot}: it does move her: {:?}", free.1);
        assert_eq!(held.1, HOME, "{slot}");
        assert_eq!(held.0[0], free.0[0], "{slot}: as hard");
        assert!(held.2.iter().any(|h| !h.1), "{slot}: {:?}", held.2);
    }
}

#[test]
fn her_own_haul_is_refused_too() {
    let mut q = Quay::new(ChampionId::Rook, v(4000.0, 4000.0));
    q.grown();
    q.hold();
    q.w.unit_mut(q.me).unwrap().state.cooldowns = Default::default();
    q.cast(ME, W, v(2300.0, 2000.0));
    q.wait(0.9);
    q.cast(ME, W, v(2300.0, 2000.0));
    q.wait(0.2);
    assert_eq!((q.pos(q.me), q.held()), (HOME, vec![(q.me, true)]));
    q.wait(1.5);
    q.cast(ME, W, v(2300.0, 2000.0));
    q.wait(0.6);
    assert!(q.pos(q.me).x > 2299.0);
}

#[test]
fn the_tide_helps_friends_in_hinders_enemies_out_and_turns() {
    // How far each walks in half a second, `toward` the middle or away, with the tide running in,
    // slack, or out.
    let walks = |who: PlayerId, toward: bool, turn: bool| {
        let mut q = Quay::new(ChampionId::Wren, v(2400.0, 2000.0));
        q.grown();
        let pal = q.pal;
        q.w.unit_mut(pal).unwrap().state.pos = v(1600.0, 2000.0);
        q.cast(ME, R, HOME);
        q.wait(1.0);
        if turn {
            q.cast(ME, R, HOME);
            q.wait(0.5);
        }
        let id = if who == FOE { q.foe } else { q.pal };
        let from = q.pos(id);
        let out = (from - HOME).normalize_or_zero();
        q.walk(who, from + out * if toward { -300.0 } else { 300.0 });
        q.wait(0.5);
        q.pos(id).distance(from) / 0.5333
    };
    let base = Quay::new(ChampionId::Wren, v(2400.0, 2000.0));
    let base = base.w.unit(base.pal).unwrap().stats.move_speed;
    for (who, toward, turn, k) in [
        (PAL, true, false, 1.25),
        (PAL, false, false, 1.0),
        (FOE, true, false, 1.0),
        (FOE, false, false, 0.65),
        (PAL, true, true, 1.0),
        (PAL, false, true, 1.25),
        (FOE, true, true, 0.65),
        (FOE, false, true, 1.0),
    ] {
        let got = walks(who, toward, turn) / base;
        assert!((got - k).abs() < 0.02, "{who:?} toward {toward} turned {turn}: {got} not {k}");
    }
}

#[test]
fn across_the_tide_and_while_its_slack_nothing_happens() {
    use mftr_sim::anchor::{current, slack};
    let mut q = Quay::new(ChampionId::Wren, v(2400.0, 2000.0));
    q.grown();
    q.cast(ME, R, HOME);
    q.wait(1.0);
    let (f, t) = (q.w.fixtures().to_vec(), q.now());
    let k = |dir: Vec2, t: SimTime, f: &[mftr_sim::terrain::Fixture]| current(f, Team::Red, v(2400.0, 2000.0), dir, t);
    assert_eq!(k(v(0.0, 1.0), t, &f), 1.0, "across");
    assert_eq!(k(v(1.0, 0.0), t, &f), 0.65);
    q.cast(ME, R, HOME);
    let (f, t) = (q.w.fixtures().to_vec(), q.now());
    assert_eq!(f.len(), 2);
    assert!(slack(&f, &f[0], t) && !slack(&f, &f[1], t));
    assert_eq!((k(v(1.0, 0.0), t, &f), k(v(-1.0, 0.0), t, &f)), (1.0, 1.0), "slack");
    assert_eq!(f[0].until, f[1].until, "it doesn't last longer for turning");
    q.wait(1.0);
    assert!(!q.ready(q.me, R), "it turns once");
}

#[test]
fn the_preview_comes_from_the_anchor() {
    let mut q = Quay::new(ChampionId::Rook, v(4000.0, 4000.0));
    q.grown();
    q.plant(v(2500.0, 2000.0));
    let hit = |p: &[mftr_sim::world::AimPiece]| p.iter().find(|p| p.role == AimRole::Hit).map(|p| p.shape.clone());
    let p = q.w.aim(q.me, Q, HOME, None).unwrap();
    assert_eq!(hit(&p), Some(AimShape::Circle { center: v(2500.0, 2000.0), radius: 275.0 }));
    assert!(!q.w.aims(q.me, Q), "nothing to aim");
    let p = q.w.aim(q.me, W, HOME, None).unwrap();
    let land = p.iter().find(|p| p.role == AimRole::Land).unwrap();
    assert!(matches!(land.shape, AimShape::Circle { center, .. } if center.distance(v(2500.0, 2000.0)) < 1.0));
    let u = q.w.unit(q.me).unwrap();
    assert_eq!(variant::action(Q, u.variant_at(Q, q.now())), "q4");
}

/// Her own client, with nothing but her and the ground it was told of, sees what the server does.
#[test]
fn her_client_predicts_all_of_it() {
    let mut q = Quay::new(ChampionId::Rook, v(4000.0, 4000.0));
    q.grown();
    let mut p = World::new(1);
    p.set_prediction_mode(true);
    let me = q.w.unit(q.me).unwrap().clone();
    p.set_tick(q.w.tick());
    p.replace_others(UnitId(0), vec![me]);
    let to = |x: f32| QPoint::from_vec2(v(x, 2000.0));
    let script = [
        (5, CommandKind::Cast { slot: W, target: to(2500.0) }),
        (20, CommandKind::Cast { slot: W, target: to(2500.0) }), // early
        (22, CommandKind::MoveTo(to(1800.0))),
        (45, CommandKind::Cast { slot: E, target: to(0.0) }),
        (50, CommandKind::Cast { slot: R, target: to(0.0) }),
        (70, CommandKind::Cast { slot: Q, target: to(0.0) }),
        (90, CommandKind::MoveTo(to(2300.0))),
        (100, CommandKind::Cast { slot: W, target: to(0.0) }), // held once she's near
        (110, CommandKind::Cast { slot: R, target: to(0.0) }),
        (118, CommandKind::Cast { slot: 4, target: to(3000.0) }),
        (160, CommandKind::Cast { slot: W, target: to(0.0) }),
        (200, CommandKind::MoveTo(to(3000.0))),
    ];
    let mut told = Vec::new();
    for k in 0..300u32 {
        let tick = q.w.tick().next();
        let cmds: Vec<Command> = script
            .iter()
            .filter(|(at, _)| *at == k)
            .map(|(_, kind)| Command { player: ME, seq: 1000 + k, tick, sub: SubTick::START, kind: *kind })
            .collect();
        p.set_fixtures(q.w.fixtures().to_vec());
        q.w.step(&cmds);
        p.step(&cmds);
        q.events.extend(q.w.take_events());
        told.extend(p.take_events());
        let (a, b) = (&q.w.unit(q.me).unwrap().state, &p.unit(q.me).unwrap().state);
        assert_eq!((a.pos, a.kit, a.cooldowns, a.dash), (b.pos, b.kit, b.cooldowns, b.dash), "tick {k}");
    }
    let held = |e: &[SimEvent]| e.iter().filter(|e| matches!(e, SimEvent::Held { .. })).count();
    assert!(held(&told) >= 1, "refused on the spot");
    assert_eq!(held(&told), held(&q.events));
}

/// Troth's haul moves nobody off held ground, friend or foe; and with one end standing there the
/// other has to come all the way for the two to meet.
#[test]
fn threads_dont_draw_anybody_off_held_ground() {
    let troth = || mftr_sim::limits::load_champion_file(include_str!("troth.ron")).unwrap();
    let stunned = |q: &Quay, id| q.w.unit(id).unwrap().state.stunned_until > SimTime::end_of(q.w.tick());
    // A friend's thread.
    let friend = |hold: bool| {
        let mut q = Quay::new(ChampionId::Quill, v(4000.0, 4000.0));
        let t = PlayerId(4);
        let her = q.w.spawn_champion(t, Team::Blue, troth(), v(2000.0, 2450.0));
        q.w.unit_mut(her).unwrap().state.progress.ranks = [1; 4];
        q.grown();
        if hold {
            q.hold();
        }
        q.cast(t, 1, HOME);
        q.cast(t, 2, HOME);
        q.wait(0.9);
        q.pos(q.me)
    };
    assert!(friend(false).distance(HOME) > 50.0, "it does draw her");
    assert_eq!(friend(true), HOME);
    // An enemy's thread between her and her friend.
    let foes = |hold: bool| {
        let mut q = Quay::new(troth(), v(2500.0, 2000.0));
        let pal = q.pal;
        q.w.unit_mut(pal).unwrap().state.pos = v(2000.0, 2430.0);
        q.grown();
        if hold {
            q.hold();
        }
        q.cast(FOE, 0, HOME);
        q.wait(0.9);
        q.cast(FOE, 0, q.pos(pal));
        q.wait(0.8);
        assert!(q.w.ties().iter().any(|t| t.has(q.me) && t.has(pal)), "{:?}", q.w.ties());
        q.cast(FOE, 2, HOME);
        q.wait(0.85);
        (q.pos(q.me), stunned(&q, q.me), stunned(&q, pal))
    };
    let (free, held) = (foes(false), foes(true));
    assert!(free.0.distance(HOME) > 50.0 && free.1 && free.2, "they meet: {free:?}");
    assert_eq!(held, (HOME, false, false), "she stays, and they don't meet");
}

/// Bastion holds whom he hooked or knocked back a while longer than the way takes.
#[test]
fn a_hook_and_a_punch_hold_on_after_the_way() {
    for (slot, at) in [(Q, 2700.0), (E, 2230.0)] {
        let mut q = Quay::new(ChampionId::Bastion, v(at, 2000.0));
        q.grown();
        q.cast(FOE, slot, HOME);
        let mut after = 0;
        for _ in 0..60 {
            let st = &q.w.unit(q.me).unwrap().state;
            if st.dash.is_none() && st.stunned_until > SimTime::end_of(q.w.tick()) {
                after += 1;
            }
            q.step(&[]);
        }
        let (Cc::Pull { hold, .. } | Cc::Push { hold, .. }) = cc_of(ChampionId::Bastion, slot) else { panic!() };
        let want = hold.0 as f32 / mftr_sim::time::SUBTICKS_PER_SECOND as f32 * 30.0;
        assert!((after as f32 - want).abs() <= 1.5, "{slot}: {after} ticks, not {want}");
    }
}

fn cc_of(c: ChampionId, slot: u8) -> Cc {
    match c.def().abilities[slot as usize].effect {
        Effect::Line(l) => l.cc,
        Effect::Strike(s) => s.cc,
        _ => Cc::None,
    }
}
