//! Today's champion kits (25), in play: the shipped files, not the unit tests' classic ones.

use mftr_sim::ability::{Effect, Rider};
use mftr_sim::balance::{BUDGET, over, price};
use mftr_sim::kit::SummonKind;
use mftr_sim::mask::{Masks, seems};
use mftr_sim::world::{Order, World};
use mftr_sim::{
    ChampionId, Command, CommandKind, PlayerId, QPoint, SimEvent, SimTime, SubTick, Team, Tick, UnitId, UnitKind, Vec2,
};

const ME: PlayerId = PlayerId(1);
const FOE: PlayerId = PlayerId(2);

struct Arena {
    w: World,
    seq: u32,
    events: Vec<SimEvent>,
}

impl Arena {
    fn new(me: ChampionId, foe: ChampionId, gap: f32) -> (Arena, UnitId, UnitId) {
        let mut w = World::new(7);
        let a = w.spawn_champion(ME, Team::Blue, me, Vec2::new(2000.0, 2000.0));
        let b = w.spawn_champion(FOE, Team::Red, foe, Vec2::new(2000.0 + gap, 2000.0));
        (Arena { w, seq: 0, events: Vec::new() }, a, b)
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

    fn cast(&mut self, slot: u8, at: Vec2) {
        self.step(&[(ME, CommandKind::Cast { slot, target: QPoint::from_vec2(at) })]);
    }

    fn wait(&mut self, seconds: f32) {
        for _ in 0..(seconds * 30.0).round() as u32 {
            self.step(&[]);
        }
    }

    fn pos(&self, id: UnitId) -> Vec2 {
        self.w.unit(id).unwrap().state.pos
    }

    fn summons(&self, kind: SummonKind) -> Vec<UnitId> {
        let is = |u: &&mftr_sim::Unit| u.state.alive() && u.summon.is_some_and(|s| s.kind == kind);
        self.w.units().iter().filter(is).map(|u| u.id).collect()
    }

    fn damage_to(&self, id: UnitId) -> Vec<f32> {
        self.events
            .iter()
            .filter_map(|e| match e {
                SimEvent::Damage { target, amount, absorbed, .. } if *target == id => Some(amount + absorbed),
                _ => None,
            })
            .collect()
    }

    fn now(&self) -> SimTime {
        SimTime::end_of(self.w.tick())
    }
}

#[test]
fn every_kit_keeps_the_limits_and_the_budget() {
    for c in ChampionId::ALL {
        let d = c.def();
        assert_eq!(mftr_sim::limits::problems(d), Vec::<String>::new(), "{}", d.name);
        let p = price(d);
        println!("{:8} {:6.1}  {p:.1?}", d.name, p.total());
        assert!(over(d).is_none(), "{} costs {:.1}", d.name, p.total());
        assert!(p.total() > BUDGET * 0.75, "{} costs only {:.1}", d.name, p.total());
        let text = mftr_sim::data::write_champion(d, "");
        assert_eq!(mftr_sim::data::read_champion(&text).as_ref(), Ok(d), "{}", d.name);
    }
}

/// The double walks on in his place, under his id as enemies know it; he's gone from sight.
#[test]
fn shades_double_takes_over_his_walk_and_his_name() {
    let (mut a, me, foe) = Arena::new(ChampionId::Shade, ChampionId::Rook, 1500.0);
    let goal = Vec2::new(2000.0, 2900.0);
    a.step(&[(ME, CommandKind::MoveTo(QPoint::from_vec2(goal)))]);
    a.wait(0.5);
    let from = a.pos(me);
    a.cast(1, a.pos(foe));
    let [double] = a.summons(SummonKind::Effigy)[..] else { panic!("one double") };
    assert!(a.w.veiled(a.w.unit(me).unwrap()), "he's out of sight");
    assert!(!a.w.veiled(a.w.unit(double).unwrap()));
    // What the other side is told.
    let m = Masks::of(a.w.units());
    assert_eq!(m.id(Some(Team::Red), double), me, "the double goes by his id");
    assert_eq!(m.id(Some(Team::Red), me), double);
    assert_eq!(m.id(Some(Team::Blue), double), double, "his own side knows");
    assert_eq!(m.real(Team::Red, me), double, "a click on what looks like him");
    assert_eq!(seems(a.w.unit(double).unwrap(), Some(Team::Red)), (UnitKind::Champion, None));
    // He turns away; the double goes on to where he was going.
    a.step(&[(ME, CommandKind::MoveTo(QPoint::from_vec2(from - Vec2::new(600.0, 0.0))))]);
    a.wait(1.0);
    assert!(a.pos(double).y > from.y + 200.0 && (a.pos(double).x - from.x).abs() < 5.0, "{:?}", a.pos(double));
    assert!(a.pos(me).x < from.x - 250.0);
    // Casting it was a secret.
    for e in &a.events {
        if let SimEvent::CastStarted { unit, .. } = e
            && *unit == me
        {
            assert_eq!(m.event(Some(Team::Red), a.w.units(), e), None);
            assert!(m.event(Some(Team::Blue), a.w.units(), e).is_some());
        }
    }
}

/// Trading places: the bodies swap, the ids enemies know stay where they are, and whoever was
/// chasing one of them goes on chasing the one that stands there now.
#[test]
fn trading_places_looks_like_nothing_from_the_other_side() {
    let (mut a, me, foe) = Arena::new(ChampionId::Shade, ChampionId::Rook, 700.0);
    a.step(&[(ME, CommandKind::MoveTo(QPoint::from_vec2(Vec2::new(2000.0, 2900.0))))]);
    a.cast(1, a.pos(foe));
    let [double] = a.summons(SummonKind::Effigy)[..] else { panic!("one double") };
    a.step(&[(ME, CommandKind::MoveTo(QPoint::from_vec2(Vec2::new(1400.0, 2000.0))))]);
    // The enemy clicks on "Shade": what the server makes of it is the double.
    let clicked = Masks::of(a.w.units()).real(Team::Red, me);
    a.step(&[(FOE, CommandKind::Attack(clicked))]);
    a.wait(1.0);
    let (p, q) = (a.pos(me), a.pos(double));
    let before = Masks::of(a.w.units());
    a.cast(1, q);
    assert!((a.pos(me) - q).length() < 40.0, "he stands where it stood: {:?} {q:?}", a.pos(me));
    assert!((a.pos(double) - p).length() < 40.0);
    let after = Masks::of(a.w.units());
    assert_eq!(before.id(Some(Team::Red), double), after.id(Some(Team::Red), me), "the id stays at the place");
    assert_eq!(before.id(Some(Team::Red), me), after.id(Some(Team::Red), double));
    assert_eq!(a.w.unit(foe).unwrap().state.order, Order::Attack(me), "still after the same spot");
    // And the chaser's own client still reads the id it clicked.
    let told = after.state(Team::Red, &a.w.unit(foe).unwrap().state);
    assert_eq!(told.order, Order::Attack(me));
    for e in a.events.iter().filter(|e| matches!(e, SimEvent::Traded { .. })) {
        assert_eq!(after.event(Some(Team::Red), a.w.units(), e), None);
    }
    assert!(a.events.iter().any(|e| matches!(e, SimEvent::Traded { .. })));
}

/// Shade with a double he throws ahead on W, and trades places with.
fn thrower() -> ChampionId {
    let mut def = *ChampionId::Shade.def();
    def.name = "Straw Thrower";
    let Effect::Effigy(e) = &mut def.abilities[1].effect else { panic!("Shade's W is his double") };
    e.range = 600.0;
    ChampionId::register(def).unwrap()
}

/// A double with a range stands where it's thrown, no further than its range, and the caster goes
/// on with what he was doing. It keeps a name of its own: everybody saw it thrown.
#[test]
fn a_double_thrown_ahead_stands_there() {
    let (mut a, me, foe) = Arena::new(thrower(), ChampionId::Rook, 1500.0);
    let goal = Vec2::new(2000.0, 2900.0);
    a.step(&[(ME, CommandKind::MoveTo(QPoint::from_vec2(goal)))]);
    a.wait(0.5);
    let from = a.pos(me);
    a.cast(1, a.pos(foe));
    let [double] = a.summons(SummonKind::Effigy)[..] else { panic!("one double") };
    let there = a.pos(double);
    assert!(((there - from).length() - 600.0).abs() < 25.0, "at its range: {:?}", there - from);
    assert!((there - from).normalize_or_zero().dot((a.pos(foe) - from).normalize_or_zero()) > 0.99);
    let m = Masks::of(a.w.units());
    assert_eq!((m.id(Some(Team::Red), double), m.id(Some(Team::Red), me)), (double, me));
    a.wait(1.0);
    assert!((a.pos(double) - there).length() < 1.0, "it stands still");
    assert!(a.pos(me).y > from.y + 200.0, "he walks on");
    // He trades with it: the bodies swap, and from now on the other side has their names mixed.
    let p = a.pos(me);
    a.cast(1, there);
    assert!((a.pos(me) - there).length() < 40.0 && (a.pos(double) - p).length() < 40.0);
    let m = Masks::of(a.w.units());
    assert_eq!((m.id(Some(Team::Red), me), m.id(Some(Team::Red), double)), (double, me));
}

/// Aimed closer than its range, it stands at the point aimed at.
#[test]
fn a_double_thrown_short_stands_at_the_cursor() {
    let (mut a, me, _) = Arena::new(thrower(), ChampionId::Rook, 1500.0);
    let at = a.pos(me) + Vec2::new(0.0, 250.0);
    a.cast(1, at);
    let [double] = a.summons(SummonKind::Effigy)[..] else { panic!("one double") };
    assert!((a.pos(double) - at).length() < 5.0, "{:?}", a.pos(double));
}

/// Both blades meet at the point aimed at, the double's for half.
#[test]
fn sickles_cross() {
    let (mut a, me, foe) = Arena::new(ChampionId::Shade, ChampionId::Rook, 600.0);
    a.step(&[(ME, CommandKind::MoveTo(QPoint::from_vec2(Vec2::new(2000.0, 2900.0))))]);
    a.cast(1, a.pos(foe));
    a.step(&[(ME, CommandKind::MoveTo(QPoint::from_vec2(Vec2::new(2000.0, 1500.0))))]);
    a.wait(1.7);
    a.events.clear();
    a.cast(0, a.pos(foe));
    let starts: Vec<(UnitId, SimTime, SimTime)> = a
        .events
        .iter()
        .filter_map(|e| match e {
            SimEvent::CastStarted { unit, at, fire_at, .. } => Some((*unit, *at, *fire_at)),
            _ => None,
        })
        .collect();
    assert_eq!(starts.len(), 2, "{starts:?}");
    assert_eq!((starts[0].1, starts[0].2), (starts[1].1, starts[1].2), "the same wind-up");
    a.wait(1.2);
    let hits = a.damage_to(foe);
    assert_eq!(hits.len(), 2, "{hits:?}");
    let (big, small) = (hits[0].max(hits[1]), hits[0].min(hits[1]));
    assert!((small / big - 0.5).abs() < 0.02, "{hits:?}");
    let _ = me;
}

/// Doubles take double damage, burst into a slow, and give nobody a kill.
#[test]
fn a_double_falls_and_bursts() {
    let (mut a, me, foe) = Arena::new(ChampionId::Shade, ChampionId::Rook, 200.0);
    a.cast(1, a.pos(foe));
    let [double] = a.summons(SummonKind::Effigy)[..] else { panic!("one double") };
    a.w.unit_mut(double).unwrap().state.health = 5.0;
    a.step(&[(FOE, CommandKind::Attack(double))]);
    a.wait(1.0);
    assert!(a.summons(SummonKind::Effigy).is_empty());
    let dead = a.events.iter().find(|e| matches!(e, SimEvent::Died { unit, .. } if *unit == double)).unwrap();
    // Told as what it was, never as a champion's death.
    let told = Masks::of(a.w.units()).event(Some(Team::Red), a.w.units(), dead);
    assert!(matches!(told, Some(SimEvent::Faded { kind: SummonKind::Effigy, .. })) || a.w.unit(double).is_none());
    assert_eq!(a.w.unit(foe).unwrap().state.progress.kills, 0);
    assert!(!a.damage_to(foe).is_empty(), "the burst");
    let st = &a.w.unit(foe).unwrap().state;
    assert!(st.slow > 0 && st.slowed_until > SimTime(0));
    let _ = me;
}

/// Four in the Field: a ring of four, he in one of the places; the ids are dealt out anew.
#[test]
fn four_stand_in_the_field() {
    let mut worn = std::collections::BTreeSet::new();
    let mut places = std::collections::BTreeSet::new();
    for skip in 0..12u32 {
        let (mut a, me, foe) = Arena::new(ChampionId::Shade, ChampionId::Rook, 600.0);
        a.seq = skip;
        for _ in 0..skip {
            a.w.rng().next_u32();
        }
        let aim = Vec2::new(2300.0, 2000.0);
        a.cast(3, aim);
        let doubles = a.summons(SummonKind::Effigy);
        assert_eq!(doubles.len(), 3);
        let ring: Vec<Vec2> = doubles.iter().chain([&me]).map(|id| a.pos(*id)).collect();
        for p in &ring {
            assert!((p.distance(aim) - 250.0).abs() < 3.0, "{p:?}");
            assert_eq!(ring.iter().filter(|q| q.distance(*p) < 200.0).count(), 1, "apart: {ring:?}");
        }
        let m = Masks::of(a.w.units());
        let mut names: Vec<UnitId> = doubles.iter().chain([&me]).map(|id| m.id(Some(Team::Red), *id)).collect();
        worn.insert(names[3]);
        let d = a.pos(me) - aim;
        places.insert((d.x.round() as i32 / 100, d.y.round() as i32 / 100));
        names.sort();
        let mut ids: Vec<UnitId> = doubles.iter().chain([&me]).copied().collect();
        ids.sort();
        assert_eq!(names, ids, "a permutation");
        // What an enemy hears of it: four arrivals, in the order of the ids it knows.
        let mut heard: Vec<SimEvent> =
            a.events.iter().filter_map(|e| m.event(Some(Team::Red), a.w.units(), e)).collect();
        m.level(&mut heard);
        let arrivals: Vec<(UnitId, Vec2)> = heard
            .iter()
            .filter_map(|e| if let SimEvent::Blinked { unit, from, .. } = e { Some((*unit, *from)) } else { None })
            .collect();
        assert_eq!(arrivals.len(), 4);
        assert!(arrivals.windows(2).all(|w| w[0].0 < w[1].0 && w[0].1 == w[1].1), "{arrivals:?}");
        assert!(!heard.iter().any(|e| matches!(e, SimEvent::CastStarted { .. })));
        let _ = foe;
    }
    assert!(worn.len() >= 3, "dealt out: {worn:?}");
    assert!(places.len() >= 3, "any place: {places:?}");
}

/// Each cast an effigy mirrors is a volley of its own: a second one hits whom the first has hit.
#[test]
fn every_mirrored_cast_is_its_own_volley() {
    let (mut a, me, foe) = Arena::new(ChampionId::Shade, ChampionId::Rook, 600.0);
    a.cast(1, a.pos(foe));
    let [double] = a.summons(SummonKind::Effigy)[..] else { panic!("one double") };
    for _ in 0..2 {
        a.w.unit_mut(me).unwrap().state.cooldowns[0] = SimTime(0);
        a.cast(0, a.pos(foe));
        a.wait(0.4);
    }
    let volleys: Vec<_> = a
        .events
        .iter()
        .filter_map(
            |e| if let SimEvent::MissileSpawned(m) = e { (m.owner == double).then(|| m.volley()) } else { None },
        )
        .collect();
    assert!(volleys.len() == 2 && volleys[0] != volleys[1], "{volleys:?}");
}

/// The first hit from the dark strikes harder, once.
#[test]
fn from_the_dark() {
    let (mut a, me, foe) = Arena::new(ChampionId::Shade, ChampionId::Rook, 150.0);
    a.step(&[(ME, CommandKind::Attack(foe))]);
    a.wait(1.0);
    let plain = a.damage_to(foe)[0];
    a.cast(1, a.pos(foe));
    a.events.clear();
    a.step(&[(ME, CommandKind::Attack(foe))]);
    a.wait(3.0);
    let hits: Vec<f32> = a
        .events
        .iter()
        .filter_map(|e| match e {
            SimEvent::Damage { source, target, amount, .. } if *source == me && *target == foe => Some(*amount),
            _ => None,
        })
        .collect();
    let extra = hits.iter().filter(|h| (**h - plain).abs() > 0.5).count();
    assert_eq!(extra, 1, "one blow from the dark: {hits:?} (plain {plain})");
    assert!(a.now() > SimTime(0));
}

/// The rules hold in a replayed world: the same commands give the same state.
#[test]
fn doubles_are_deterministic() {
    let run = || {
        let (mut a, _, foe) = Arena::new(ChampionId::Shade, ChampionId::Shade, 600.0);
        a.cast(3, a.pos(foe));
        a.wait(0.6);
        a.cast(0, a.pos(foe));
        a.wait(0.3);
        a.cast(3, a.pos(foe));
        a.wait(2.0);
        a.w.state_hash()
    };
    assert_eq!(run(), run());
    assert!(ChampionId::Shade.def().abilities.iter().any(|a| matches!(a.effect, Effect::Effigy(_))));
    let _ = Tick(0);
}

fn casts(a: &Arena) -> Vec<(u8, u8)> {
    a.events
        .iter()
        .filter_map(
            |e| if let SimEvent::CastStarted { slot, variant, .. } = e { Some((*slot, *variant)) } else { None },
        )
        .collect()
}

/// Three blows on one button; one struck on the beat hits harder, and the last throws up.
#[test]
fn rook_strikes_on_the_beat() {
    let run = |wait: f32| {
        let (mut a, _, foe) = Arena::new(ChampionId::Rook, ChampionId::Bastion, 200.0);
        let at = a.pos(foe);
        a.cast(0, at);
        a.wait(0.23 + wait);
        a.cast(0, at);
        a.wait(0.3);
        let hits = a.damage_to(foe);
        assert_eq!(hits.len(), 2, "{hits:?}");
        (hits[1], casts(&a)[1], a)
    };
    let (rushed, first, _) = run(0.3);
    let (tolled, second, mut a) = run(0.7);
    assert_eq!((first, second), ((0, 1), (0, 1 | 4)));
    assert!((tolled / rushed - 1.3).abs() < 0.02, "{tolled} against {rushed}");
    // Two rings on him by now, and the third toll throws him up.
    let foe = UnitId(2);
    assert_eq!(a.w.unit(foe).unwrap().state.kit.rings, 2);
    a.wait(0.4);
    a.cast(0, a.pos(foe));
    a.wait(0.7);
    let st = &a.w.unit(foe).unwrap().state;
    assert!(st.stunned_until > a.now(), "thrown up");
    assert_eq!(st.kit.rings, 3);
    assert_eq!(a.w.unit(UnitId(1)).unwrap().state.kit.stages[0], 0, "and it's over");
    // Pressing on does nothing: the cooldown runs from the first.
    let n = casts(&a).len();
    a.cast(0, a.pos(foe));
    assert_eq!(casts(&a).len(), n);
    // A basic attack spends the rings.
    a.events.clear();
    a.step(&[(ME, CommandKind::Attack(foe))]);
    a.wait(0.9);
    assert!(a.damage_to(foe).len() >= 2, "{:?}", a.damage_to(foe));
    assert_eq!(a.w.unit(foe).unwrap().state.kit.rings, 0);
}

/// An early press waits for the stage to open; a late one is a new cast or nothing.
#[test]
fn an_early_recast_waits_its_turn() {
    let (mut a, me, foe) = Arena::new(ChampionId::Rook, ChampionId::Bastion, 200.0);
    a.cast(0, a.pos(foe));
    a.wait(0.3);
    a.cast(0, a.pos(foe));
    assert_eq!(casts(&a).len(), 1);
    a.wait(0.4);
    assert_eq!(casts(&a), [(0, 0), (0, 1)], "buffered until it may");
    a.wait(5.0);
    assert_eq!(a.w.unit(me).unwrap().state.kit.stages[0], 0, "the window closes");
}

/// Counter-Toll takes one ability whole, and answers; with nothing to block, nothing happens.
#[test]
fn counter_toll_blocks_and_answers() {
    let (mut a, me, foe) = Arena::new(ChampionId::Rook, ChampionId::Shade, 300.0);
    let at = a.pos(me);
    a.step(&[(FOE, CommandKind::Cast { slot: 0, target: QPoint::from_vec2(at) })]);
    a.wait(0.1);
    a.cast(1, at);
    a.wait(0.5);
    assert_eq!(a.damage_to(me), [], "nothing gets through");
    assert!(a.events.iter().any(|e| matches!(e, SimEvent::Blocked { unit, .. } if *unit == me)));
    assert!(a.w.unit(foe).unwrap().state.stunned_until > a.now(), "the answer");
    let (mut a, _, foe) = Arena::new(ChampionId::Rook, ChampionId::Shade, 300.0);
    a.cast(1, at);
    a.wait(1.5);
    assert_eq!(a.damage_to(foe), []);
}

/// The Great Bell banks what he deals, and Knell lets it out.
#[test]
fn the_great_bell_rings_with_all_he_dealt() {
    let knell = |fight: bool| {
        let (mut a, me, foe) = Arena::new(ChampionId::Rook, ChampionId::Bastion, 200.0);
        let range = a.w.unit(me).unwrap().attack.unwrap().range;
        a.cast(3, a.pos(foe));
        a.step(&[]);
        assert_eq!(a.w.unit(me).unwrap().attack.unwrap().range, range + 75.0);
        if fight {
            a.cast(0, a.pos(foe));
        }
        a.wait(2.0);
        let bank = a.w.unit(me).unwrap().state.kit.bank;
        assert_eq!(bank > 5.0, fight, "{bank}");
        a.events.clear();
        a.cast(3, a.pos(foe));
        a.wait(1.0);
        assert_eq!(a.w.unit(me).unwrap().attack.unwrap().range, range, "and the form is over");
        a.damage_to(foe)[0]
    };
    assert!(knell(true) > knell(false) + 5.0);
}

// --- Marrow (25 §3.8) ---------------------------------------------------------------------------

impl Arena {
    /// An enemy minion that falls dead at `at`.
    fn fallen(&mut self, at: Vec2) {
        let id = self.w.spawn_minion(mftr_sim::world::MinionKind::Caster, Team::Red, at, None);
        self.w.unit_mut(id).unwrap().state.health = 0.5;
        self.step(&[(ME, CommandKind::Attack(id))]);
        for _ in 0..90 {
            if !self.w.unit(id).is_some_and(|u| u.state.alive()) {
                return;
            }
            self.step(&[]);
        }
        panic!("it wouldn't die");
    }

    /// `n` dead minions side by side at `at`, and no cooldown on anything.
    fn graves(&mut self, at: Vec2, n: usize) {
        for i in 0..n {
            self.fallen(at + Vec2::new(0.0, 50.0 * i as f32));
        }
        self.step(&[(ME, CommandKind::Stop)]);
    }
}

/// What dies near her leaves bones; Raise gets them up; they go for the enemy, and pulling three
/// of them onto somebody roots them. One doesn't.
#[test]
fn marrows_dead_get_up_and_dance_on_her_strings() {
    for n in [1usize, 3] {
        let (mut a, me, foe) = Arena::new(ChampionId::Marrow, ChampionId::Rook, 900.0);
        let grave = Vec2::new(2420.0, 1950.0);
        a.graves(grave, n);
        assert_eq!(a.summons(SummonKind::Bones).len(), n);
        a.cast(0, grave + Vec2::new(0.0, 50.0));
        a.wait(1.4);
        assert_eq!(a.summons(SummonKind::Bones).len(), 0, "they got up");
        let puppets = a.summons(SummonKind::Puppet);
        assert_eq!(puppets.len(), n);
        for p in &puppets {
            assert_eq!(a.w.unit(*p).unwrap().team, Team::Blue);
        }
        // On her own they walk at the enemy and hit it.
        a.wait(2.0);
        assert!(!a.damage_to(foe).is_empty(), "the puppets hit her enemy");
        a.events.clear();
        a.cast(1, a.pos(foe));
        a.wait(1.2);
        let strings = a.events.iter().find_map(|e| match e {
            SimEvent::Damage { target, amount, origin: mftr_sim::world::DamageOrigin::Ability(1), .. }
                if *target == foe =>
            {
                Some(*amount)
            }
            _ => None,
        });
        assert!(strings.is_some(), "they land together");
        let st = &a.w.unit(foe).unwrap().state;
        assert_eq!(st.rooted_until > a.now(), n >= 3, "{n} puppets");
        for p in &puppets {
            assert!(a.pos(*p).distance(a.pos(foe)) < 260.0, "they leapt there");
        }
        let _ = me;
        // Eight seconds, and they fall apart.
        a.wait(6.0);
        assert_eq!(a.summons(SummonKind::Puppet).len(), 0);
    }
}

/// Without puppets there's nothing to pull: no cast, no cooldown.
#[test]
fn strings_with_nobody_on_them_stay_in_her_hand() {
    let (mut a, me, foe) = Arena::new(ChampionId::Marrow, ChampionId::Rook, 600.0);
    a.cast(1, a.pos(foe));
    a.wait(0.2);
    assert_eq!(a.w.unit(me).unwrap().state.cooldowns[1], SimTime(0));
}

/// Enemy champions crush bones underfoot; her own side walks over them.
#[test]
fn walking_over_bones_breaks_them() {
    let (mut a, me, _) = Arena::new(ChampionId::Marrow, ChampionId::Rook, 900.0);
    let grave = Vec2::new(2300.0, 2000.0);
    a.graves(grave, 1);
    a.step(&[(ME, CommandKind::MoveTo(QPoint::from_vec2(grave)))]);
    a.wait(1.5);
    assert!(a.pos(me).distance(grave) < 30.0);
    assert_eq!(a.summons(SummonKind::Bones).len(), 1);
    a.step(&[(ME, CommandKind::MoveTo(QPoint::from_vec2(Vec2::new(2000.0, 2000.0))))]);
    a.wait(0.6);
    a.step(&[(FOE, CommandKind::MoveTo(QPoint::from_vec2(grave)))]);
    a.wait(2.0);
    assert_eq!(a.summons(SummonKind::Bones).len(), 0);
}

/// The soul comes out beside her; hurting it hurts its owner; walking off tears it, and slows.
#[test]
fn a_soul_suffers_for_its_owner_until_its_torn() {
    let (mut a, me, foe) = Arena::new(ChampionId::Marrow, ChampionId::Rook, 600.0);
    a.cast(2, a.pos(foe));
    a.wait(0.9);
    let [soul] = a.summons(SummonKind::Soul)[..] else { panic!("one soul") };
    assert!(a.pos(soul).distance(a.pos(me)) < 200.0, "set down beside her");
    a.events.clear();
    a.step(&[(ME, CommandKind::Attack(soul))]);
    a.wait(1.0);
    let (soul_took, owner_took) = (a.damage_to(soul), a.damage_to(foe));
    assert!(!soul_took.is_empty());
    // Two fifths of the blow itself, before armor (it's his own armor that takes it, once).
    let ratio = owner_took[0] / soul_took[0];
    assert!((0.2..=0.41).contains(&ratio), "{ratio}");
    assert_eq!(a.w.unit(foe).unwrap().state.slow, 0);
    a.step(&[(FOE, CommandKind::MoveTo(QPoint::from_vec2(Vec2::new(3400.0, 2000.0))))]);
    a.wait(1.2);
    assert_eq!(a.summons(SummonKind::Soul).len(), 0, "torn loose");
    let st = &a.w.unit(foe).unwrap().state;
    assert!(st.slow > 0 && st.slowed_until > a.now());
}

/// Whoever dies under the mark gets up on her side, looking like themselves, and falls again.
#[test]
fn curtain_call_raises_a_champion() {
    let (mut a, me, foe) = Arena::new(ChampionId::Marrow, ChampionId::Rook, 500.0);
    let _ = me;
    a.cast(3, a.pos(foe));
    a.wait(1.7);
    assert!(a.w.unit(foe).unwrap().state.kit.doom_until > a.now());
    a.w.unit_mut(foe).unwrap().state.health = 1.0;
    a.step(&[(ME, CommandKind::Attack(foe))]);
    a.wait(1.2);
    assert!(!a.w.unit(foe).unwrap().state.alive());
    let [risen] = a.summons(SummonKind::Risen)[..] else { panic!("one risen") };
    let (r, f) = (a.w.unit(risen).unwrap(), a.w.unit(foe).unwrap());
    assert_eq!((r.team, r.champion), (Team::Blue, Some(ChampionId::Rook)));
    assert!((r.state.health / f.stats.max_health - 0.4).abs() < 0.02);
    assert_eq!(a.summons(SummonKind::Bones).len(), 0, "it's using them");
    a.wait(12.0);
    assert_eq!(a.summons(SummonKind::Risen).len(), 0);
}

const PAL: PlayerId = PlayerId(3);

/// Lumen with an ally beside her and an enemy across from them.
fn lumen(ally: Vec2, foe: Vec2) -> (Arena, UnitId, UnitId, UnitId) {
    let (mut a, me, enemy) = Arena::new(ChampionId::Lumen, ChampionId::Rook, foe.x);
    a.w.unit_mut(enemy).unwrap().state.pos = Vec2::new(2000.0, 2000.0) + foe;
    let pal = a.w.spawn_champion(PAL, Team::Blue, ChampionId::Wren, Vec2::new(2000.0, 2000.0) + ally);
    (a, me, pal, enemy)
}

#[test]
fn the_tide_mends_friends_and_hurts_enemies() {
    let (mut a, me, pal, foe) = lumen(Vec2::new(300.0, 0.0), Vec2::new(600.0, 0.0));
    a.w.unit_mut(pal).unwrap().state.health = 200.0;
    a.w.unit_mut(me).unwrap().state.health = 200.0;
    a.cast(0, a.pos(foe));
    a.wait(1.2);
    let healed: Vec<_> = a
        .events
        .iter()
        .filter_map(|e| if let SimEvent::Healed { unit, amount, .. } = e { Some((*unit, *amount)) } else { None })
        .filter(|(_, amount)| *amount > 20.0)
        .collect();
    assert_eq!(healed.len(), 1, "one friend, once, and not herself: {healed:?}");
    assert_eq!(healed[0].0, pal);
    let tide = a.w.unit(me).unwrap().ability(0).unwrap();
    let Some(Rider::Mend { heal, heal_ap }) = tide.riders.iter().find(|r| matches!(r, Rider::Mend { .. })) else {
        panic!("the Tide mends")
    };
    assert!((healed[0].1 - (heal + heal_ap * ChampionId::Lumen.def().stats.ability_power)).abs() < 0.1, "{healed:?}");
    assert_eq!(a.damage_to(foe).len(), 1, "it goes on through him");
    assert!(a.damage_to(pal).is_empty());
}

#[test]
fn she_rides_in_a_friend_and_nothing_touches_her() {
    let (mut a, me, pal, foe) = lumen(Vec2::new(400.0, 0.0), Vec2::new(650.0, 0.0));
    a.cast(1, a.pos(pal));
    a.wait(0.3);
    let u = a.w.unit(me).unwrap();
    assert!(u.state.kit.riding(a.now()) && !u.targetable(), "light can't be aimed at");
    let Effect::Ride(ride) = u.ability(1).unwrap().effect else { panic!("she rides") };
    assert!(a.w.unit(pal).unwrap().state.shield > ride.shield, "her friend is shielded");
    // Carried along, whatever she orders.
    let to = Vec2::new(2400.0, 2500.0);
    let go = |p: Vec2| CommandKind::MoveTo(QPoint::from_vec2(p));
    a.step(&[(PAL, go(to)), (ME, go(Vec2::new(1000.0, 2000.0)))]);
    a.wait(1.0);
    assert!(a.pos(me).distance(a.pos(pal)) < 5.0, "{:?} {:?}", a.pos(me), a.pos(pal));
    assert!(a.pos(pal).y > 2250.0);
    // High Water comes from where they are.
    a.w.unit_mut(foe).unwrap().state.pos = a.pos(pal) + Vec2::new(200.0, 0.0);
    a.cast(2, Vec2::ZERO);
    a.wait(0.7);
    assert_eq!(a.damage_to(foe).len(), 1, "the ring burst from her friend");
    // Out again, toward the cursor.
    let inside = a.pos(pal);
    a.cast(1, inside + Vec2::new(0.0, -600.0));
    a.wait(0.1);
    let u = a.w.unit(me).unwrap();
    assert!(!u.state.kit.riding(a.now()) && u.targetable());
    assert!(a.pos(me).y < inside.y - 180.0, "she steps out: {:?} from {inside:?}", a.pos(me));
    assert!(a.w.unit(me).unwrap().state.cooldowns[1] > a.now());
}

#[test]
fn a_ride_ends_by_itself_or_when_its_host_falls() {
    let (mut a, me, pal, _) = lumen(Vec2::new(300.0, 0.0), Vec2::new(5000.0, 0.0));
    a.cast(1, a.pos(pal));
    a.wait(3.8);
    assert!(a.w.unit(me).unwrap().state.kit.riding(a.now()));
    a.wait(0.4);
    assert!(a.w.unit(me).unwrap().targetable(), "four seconds and no more");
    let apart = a.pos(me).distance(a.pos(pal));
    assert!((90.0..160.0).contains(&apart), "beside her friend, not on top: {apart}");

    let (mut a, me, pal, _) = lumen(Vec2::new(300.0, 0.0), Vec2::new(5000.0, 0.0));
    a.cast(1, a.pos(pal));
    a.wait(0.5);
    a.w.unit_mut(pal).unwrap().state.respawn_at = Some(SimTime(u64::MAX));
    a.wait(0.1);
    assert!(a.w.unit(me).unwrap().targetable(), "she stands where they fell");
}

#[test]
fn nobody_rides_in_light_or_in_nobody() {
    let (mut a, me, pal, _) = lumen(Vec2::new(1500.0, 0.0), Vec2::new(5000.0, 0.0));
    a.cast(1, a.pos(pal));
    a.wait(0.1);
    let st = &a.w.unit(me).unwrap().state;
    assert!(!st.kit.riding(a.now()) && st.cooldowns[1] <= a.now(), "too far: no cast, no cooldown");
    // Two Lumens: she can't ride in somebody who's riding in her, or both would be nowhere.
    let (mut a, me, _, _) = lumen(Vec2::new(4000.0, 0.0), Vec2::new(5000.0, 0.0));
    let two = a.w.spawn_champion(PlayerId(4), Team::Blue, ChampionId::Lumen, a.pos(me) + Vec2::new(300.0, 0.0));
    let ride = |at: Vec2| CommandKind::Cast { slot: 1, target: QPoint::from_vec2(at) };
    a.step(&[(ME, ride(a.pos(two)))]);
    a.step(&[(PlayerId(4), ride(a.pos(me)))]);
    a.wait(0.2);
    assert!(a.w.unit(me).unwrap().state.kit.riding(a.now()));
    assert!(!a.w.unit(two).unwrap().state.kit.riding(a.now()), "somebody has to have feet");
}

#[test]
fn homecoming_brings_a_friend_and_throws_them_on() {
    let (mut a, me, pal, foe) = lumen(Vec2::new(-1500.0, 0.0), Vec2::new(600.0, 0.0));
    a.w.unit_mut(me).unwrap().state.progress.ranks[3] = 1;
    a.cast(3, a.pos(pal));
    a.wait(0.3);
    assert!(!a.w.unit(pal).unwrap().targetable(), "light on its way");
    a.wait(1.0);
    assert!(a.pos(pal).distance(a.pos(me)) < 5.0, "she holds them");
    let mark = a.pos(foe);
    a.cast(3, mark);
    a.wait(0.5);
    assert!(a.damage_to(foe).is_empty(), "in the air: there's time to leave the mark");
    a.wait(0.8);
    assert!(a.pos(pal).distance(mark) < 60.0, "landed: {:?}", a.pos(pal));
    assert_eq!(a.damage_to(foe).len(), 1);
    assert!((a.damage_to(foe)[0]) > 80.0);
    assert!(a.w.unit(foe).unwrap().state.stunned_until > a.now(), "thrown up");
    let p = a.w.unit(pal).unwrap();
    assert!(p.targetable() && p.state.can_move(a.now()), "they fight on");
    a.cast(3, mark);
    assert!(!a.w.unit(pal).unwrap().state.kit.riding(a.now()), "once");
}

#[test]
fn a_friend_who_was_called_can_say_no() {
    let (mut a, me, pal, _) = lumen(Vec2::new(-800.0, 0.0), Vec2::new(5000.0, 0.0));
    a.w.unit_mut(me).unwrap().state.progress.ranks[3] = 1;
    a.cast(3, a.pos(pal));
    a.wait(0.6);
    a.step(&[(PAL, CommandKind::Stop)]);
    a.wait(0.1);
    let p = a.w.unit(pal).unwrap();
    assert!(p.targetable() && p.state.can_move(a.now()));
    // Nothing in her hands: the throw throws nobody.
    a.cast(3, Vec2::new(2600.0, 2000.0));
    a.wait(1.5);
    assert!(a.pos(pal).distance(a.pos(me)) < 200.0);
}

#[test]
fn motes_heal_a_friend_and_make_her_stronger() {
    let (mut a, me, pal, _) = lumen(Vec2::new(200.0, 0.0), Vec2::new(5000.0, 0.0));
    a.wait(10.5);
    let motes = a.summons(SummonKind::Mote);
    assert_eq!(motes.len(), 1);
    let mftr_sim::items::Passive::Motes { heal, .. } = ChampionId::Lumen.def().passive else { panic!("motes") };
    let before = a.w.unit(me).unwrap().stats.ability_power;
    a.w.unit_mut(pal).unwrap().state.health = 200.0;
    let at = a.pos(motes[0]);
    a.step(&[(PAL, CommandKind::MoveTo(QPoint::from_vec2(at)))]);
    a.wait(1.5);
    assert!(a.summons(SummonKind::Mote).is_empty(), "taken");
    assert!(a.w.unit(pal).unwrap().state.health >= 200.0 + heal - 1.0);
    assert_eq!(a.w.unit(me).unwrap().stats.ability_power, before + 1.0);
}

/// Magpie's Due among enemies `spots` from the first: who it struck, for how much, and when.
fn due(spots: &[Vec2], walk: Option<Vec2>) -> Vec<(UnitId, f32, SimTime)> {
    let (mut a, _, foe) = Arena::new(ChampionId::Wren, ChampionId::Rook, 500.0);
    let at = a.pos(foe);
    let mut walkers = vec![FOE];
    for (i, s) in spots.iter().enumerate() {
        let p = PlayerId(3 + i as u8);
        a.w.spawn_champion(p, Team::Red, ChampionId::Rook, at + *s);
        walkers.push(p);
    }
    for u in a.w.units().iter().map(|u| u.id).collect::<Vec<_>>() {
        let u = a.w.unit_mut(u).unwrap();
        u.stats.max_health = 10_000.0;
        u.state.health = 10_000.0;
    }
    a.cast(3, at);
    a.wait(0.4);
    if let Some(w) = walk {
        let to: Vec<_> = walkers
            .iter()
            .enumerate()
            .map(|(i, p)| (*p, CommandKind::MoveTo(QPoint::from_vec2(at + w * if i % 2 == 0 { 1.0 } else { -1.0 }))))
            .collect();
        a.step(&to);
    }
    a.wait(3.0);
    a.events
        .iter()
        .filter_map(|e| match e {
            SimEvent::Damage { target, amount, absorbed, at, .. } => Some((*target, amount + absorbed, *at)),
            _ => None,
        })
        .collect()
}

/// However close they stand, its jumps can be told apart, and it still strikes seven times, each
/// for 85% of the one before.
#[test]
fn magpies_due_takes_its_time() {
    let v = Vec2::new;
    for (spots, walk) in [
        (vec![v(60.0, 130.0)], None),
        (vec![v(60.0, 130.0), v(120.0, -90.0)], None),
        (vec![v(0.0, 135.0), v(135.0, 0.0), v(135.0, 135.0), v(270.0, 0.0)], None),
        (vec![v(100.0, 400.0), v(300.0, 0.0)], None),
        (vec![v(60.0, 130.0), v(120.0, -90.0)], Some(v(0.0, 900.0))),
    ] {
        let hits = due(&spots, walk);
        println!("{:?}", hits.iter().map(|(u, d, t)| (u.0, *d as i32, t.0)).collect::<Vec<_>>());
        assert_eq!(hits.len(), 7, "{spots:?} {walk:?}");
        for w in hits.windows(2) {
            assert_ne!(w[0].0, w[1].0, "not twice in a row");
            assert!((w[1].1 / w[0].1 - 0.85).abs() < 0.01, "{spots:?}: {} then {}", w[0].1, w[1].1);
            assert!(w[1].2.secs_since(w[0].2) >= 0.115 || walk.is_some(), "{spots:?}: jumps run together");
        }
    }
}

/// Ember, a friend (a Rook, 300 u behind him) and `foe`, `gap` ahead of him.
fn ember(foe: ChampionId, gap: f32) -> (Arena, UnitId, UnitId, UnitId) {
    let (mut a, me, them) = Arena::new(ChampionId::Ember, foe, gap);
    let pal = a.w.spawn_champion(PlayerId(3), Team::Blue, ChampionId::Rook, Vec2::new(1700.0, 2000.0));
    a.wait(0.1);
    (a, me, them, pal)
}

/// Three spells that go nowhere near anybody.
fn stoke(a: &mut Arena, me: UnitId) {
    for slot in [0, 1, 2] {
        a.cast(slot, a.pos(me) - Vec2::new(0.0, 300.0));
        a.wait(0.8);
    }
    let u = a.w.unit(me).unwrap();
    assert_eq!(u.state.kit.heat, 3);
    assert!(u.state.kit.empowers(ChampionId::Ember.def().passive, a.now()), "three stokes");
}

#[test]
fn every_fourth_spell_is_white_hot() {
    let (mut a, me, foe, _) = ember(ChampionId::Quill, 900.0);
    let behind = a.w.spawn_champion(PlayerId(4), Team::Red, ChampionId::Wren, Vec2::new(2950.0, 2000.0));
    // Cold, the jab doesn't reach.
    a.cast(0, a.pos(foe));
    a.wait(4.0);
    assert!(a.damage_to(foe).is_empty());
    stoke(&mut a, me);
    a.wait(4.0);
    a.step(&[(ME, CommandKind::MoveTo(QPoint::from_vec2(Vec2::new(2000.0, 2000.0))))]);
    a.wait(1.2);
    assert_eq!(casts(&a).last(), Some(&(2, 0)));
    a.cast(0, a.pos(foe));
    assert_eq!(casts(&a).last(), Some(&(0, 3)), "the empowered one");
    a.wait(0.9);
    for id in [foe, behind] {
        assert_eq!(a.damage_to(id).len(), 1, "through the whole line");
        assert!(a.w.unit(id).unwrap().state.stunned_until > a.now());
    }
    assert_eq!(a.w.unit(me).unwrap().state.kit.heat, 0, "and he's cold");
}

#[test]
fn the_furnace_cools() {
    let (mut a, me, ..) = ember(ChampionId::Quill, 1500.0);
    stoke(&mut a, me);
    a.wait(10.5);
    assert_eq!(a.w.unit(me).unwrap().state.kit.heat, 0);
    a.cast(1, a.pos(me));
    assert_eq!(casts(&a).last(), Some(&(1, 0)));
}

#[test]
fn white_hot_ground_burns_on_and_a_white_hot_blink_explodes() {
    let (mut a, me, foe, _) = ember(ChampionId::Quill, 500.0);
    stoke(&mut a, me);
    a.wait(9.0 - 0.8);
    a.cast(1, a.pos(foe));
    a.wait(6.0);
    let burns = a.damage_to(foe);
    assert_eq!(burns.len(), 9, "the burst and eight burns: {burns:?}");
    assert!(burns[1] < burns[0] * 0.25);

    let (mut a, me, foe, _) = ember(ChampionId::Quill, 500.0);
    for slot in [0, 1] {
        a.cast(slot, a.pos(me) + Vec2::new(0.0, 300.0));
        a.wait(1.0);
    }
    a.wait(4.0);
    a.cast(0, a.pos(me) + Vec2::new(0.0, 300.0));
    a.wait(1.0);
    a.step(&[(ME, CommandKind::MoveTo(QPoint::from_vec2(a.pos(foe) - Vec2::new(140.0, 0.0))))]);
    a.wait(1.5);
    let from = a.pos(me);
    a.cast(2, from - Vec2::new(350.0, 0.0));
    assert!(a.pos(me).x < from.x - 300.0);
    a.wait(1.0);
    assert_eq!(a.damage_to(foe).len(), 1, "what he left explodes");
}

/// He takes a copy, casts it once, and it's gone; the same champion can't be robbed again soon.
#[test]
fn a_stolen_ultimate_is_cast_once() {
    let (mut a, me, foe, _) = ember(ChampionId::Quill, 600.0);
    a.cast(3, a.pos(foe));
    let k = a.w.unit(me).unwrap().state.kit;
    assert_eq!((k.stolen, k.loaded(a.now())), (Some(ChampionId::Quill), true));
    assert_eq!(a.w.unit(me).unwrap().ability(3).unwrap().name, "Starfall Lance");
    assert_eq!(a.w.unit(foe).unwrap().ability(3).unwrap().name, "Starfall Lance", "a copy: she keeps hers");
    a.cast(3, a.pos(foe));
    a.wait(3.0);
    let n = a.damage_to(foe).len();
    assert!(n > 0);
    // Not a second time, and nothing to steal until it's forgotten.
    a.cast(3, a.pos(foe));
    a.wait(3.0);
    assert_eq!(a.damage_to(foe).len(), n);
    a.wait(10.0);
    assert_eq!(a.w.unit(me).unwrap().ability(3).unwrap().name, "Stolen Fire");
    a.w.unit_mut(me).unwrap().state.cooldowns[3] = SimTime(0);
    a.cast(3, a.pos(foe));
    assert_eq!(a.w.unit(me).unwrap().state.kit.stolen, None, "she was robbed less than a minute ago");
    a.wait(45.0);
    a.w.unit_mut(me).unwrap().state.pos = Vec2::new(2000.0, 2000.0); // (the recoil)
    a.cast(3, a.pos(foe));
    assert_eq!(a.w.unit(me).unwrap().state.kit.stolen, Some(ChampionId::Quill));
    // Unused, it burns out.
    a.wait(25.5);
    assert_eq!(a.w.unit(me).unwrap().state.kit.stolen, None);
}

#[test]
fn an_ember_steals_nothing_from_an_ember() {
    let (mut a, me, foe, _) = ember(ChampionId::Ember, 500.0);
    a.cast(3, a.pos(foe));
    let st = &a.w.unit(me).unwrap().state;
    assert_eq!(st.kit.stolen, None);
    assert!(st.can_cast(a.now(), 3), "and it costs nothing");
}

/// Every other champion's ultimate, in his hands, does what it does in theirs.
#[test]
fn he_can_use_all_nine() {
    use ChampionId as C;
    for c in ChampionId::ALL.into_iter().filter(|c| *c != C::Ember) {
        let name = c.def().name;
        let (mut a, me, foe, pal) = ember(c, 300.0);
        a.cast(3, a.pos(foe));
        a.wait(0.2);
        assert!(a.w.unit(me).unwrap().state.kit.loaded(a.now()), "{name}");
        // Whatever it does with attack damage, it does with his ability power.
        let mine = a.w.unit(me).unwrap().ability(3).unwrap();
        for (_, mut e) in mine.effects() {
            assert!(e.damage_mut().is_none_or(|d| d.ad_ratio == 0.0), "{name}");
        }
        if c == C::Wren {
            a.w.spawn_champion(PlayerId(4), Team::Red, C::Quill, Vec2::new(2500.0, 2200.0));
        }
        let (from, them) = (a.pos(me), a.pos(foe));
        a.cast(3, if c == C::Lumen { a.pos(pal) } else { them });
        assert!(a.w.unit(me).unwrap().state.kit.spent, "{name}: it was cast");
        let kit = |a: &Arena| a.w.unit(me).unwrap().state.kit;
        match c {
            C::Bastion => {
                a.wait(1.0);
                assert!(!a.damage_to(foe).is_empty(), "{name}: the punch lands");
                assert!(a.pos(foe).x > them.x + 200.0, "{name}: and drives them back");
                assert!(a.pos(me).x > from.x + 100.0, "{name}: he follows");
                assert!(kit(&a).formed(a.now()), "{name}: Unbound");
            }
            C::Cairn => {
                a.wait(2.2);
                assert!(!a.damage_to(foe).is_empty(), "{name}: the wall throws them up");
                assert!(a.pos(me).x > from.x + 300.0, "{name}: he rides its crest: {:?}", a.pos(me));
            }
            C::Quill => {
                a.wait(3.0);
                assert!(a.damage_to(foe).len() >= 5, "{name}: {:?}", a.damage_to(foe));
                assert!(a.pos(me).x < from.x - 200.0, "{name}: the recoil");
            }
            C::Vesper => {
                assert!(kit(&a).flying(a.now()));
                a.wait(6.5);
                assert!(!kit(&a).flying(a.now()));
            }
            C::Wren => {
                a.wait(3.0);
                assert!(a.damage_to(foe).len() >= 2, "{name}: it comes back for more");
            }
            C::Rook => {
                assert!(kit(&a).formed(a.now()));
                a.wait(1.6);
                assert_eq!(kit(&a).stage_at(3, a.now()), 1, "{name}: the wave waits");
                a.step(&[(ME, CommandKind::Attack(foe))]);
                a.wait(3.0);
                let hits = a.damage_to(foe).len();
                assert!(hits > 0 && kit(&a).bank > 0.0, "{name}: it banks what he deals");
                a.cast(3, a.pos(foe));
                a.wait(1.2);
                let wave = a.damage_to(foe)[hits..].iter().copied().fold(0.0, f32::max);
                assert!(wave > 50.0, "{name}: and lets it out: {wave}");
                assert_eq!(kit(&a).bank, 0.0);
            }
            C::Shade => {
                a.wait(0.6);
                let doubles = a.summons(SummonKind::Effigy);
                assert_eq!(doubles.len(), 3, "{name}: four Embers in the field");
                let to = a.pos(doubles[0]);
                let d = a.w.unit(doubles[0]).unwrap();
                assert_eq!(seems(d, Some(Team::Red)).0, UnitKind::Champion);
                assert_eq!(d.champion, Some(C::Ember));
                a.cast(3, to);
                a.wait(0.1);
                assert!(a.pos(me).distance(to) < 60.0, "{name}: he trades places");
            }
            C::Marrow => {
                a.wait(1.8);
                assert!(!a.damage_to(foe).is_empty(), "{name}");
                assert_eq!(a.w.unit(foe).unwrap().state.kit.doom_by, me, "{name}: marked for him");
                a.w.unit_mut(foe).unwrap().state.health = 1.0;
                a.step(&[(ME, CommandKind::Attack(foe))]);
                a.wait(2.0);
                let [up] = a.summons(SummonKind::Risen)[..] else { panic!("{name}: they get up for him") };
                assert_eq!(a.w.unit(up).unwrap().team, Team::Blue);
            }
            C::Lumen => {
                a.wait(0.8);
                assert_eq!(a.w.unit(pal).unwrap().state.kit.ride, me, "{name}: the friend comes");
                a.cast(3, a.pos(foe));
                a.wait(1.2);
                assert!(!a.damage_to(foe).is_empty(), "{name}: and lands on them");
            }
            C::Kedge => {
                a.wait(0.6);
                let tide = a.w.fixtures().iter().any(|f| {
                    f.owner == me && matches!(f.kind, mftr_sim::terrain::FixtureKind::Tide { out: false, .. })
                });
                assert!(tide, "{name}: water runs to where he stands");
            }
            C::Troth => {
                a.wait(1.8);
                assert!(!a.damage_to(foe).is_empty(), "{name}");
                assert!(a.w.ties().iter().any(|t| t.owner == me && t.has(foe)), "{name}: the threads are his");
            }
            C::Ember => unreachable!(),
            _ => panic!("{name}'s ultimate hasn't been tried in Ember's hands"),
        }
        // Once: whatever it left open closes in the end, and his own is back.
        a.wait(15.0);
        let u = a.w.unit(me).unwrap();
        if u.state.alive() {
            assert_eq!((u.state.kit.stolen, u.state.kit.stage_at(3, a.now())), (None, 0), "{name}");
            assert_eq!(u.ability(3).unwrap().name, "Stolen Fire", "{name}");
        }
    }
}
