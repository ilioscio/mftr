//! Threads (`world::tie`), in play, with the kit they're made for.

use mftr_sim::ability::{Effect, Rider};
use mftr_sim::balance::{BUDGET, over, price};
use mftr_sim::mask::Masks;
use mftr_sim::world::{DamageOrigin, Tie, TieEnd, TieKind, World};
use mftr_sim::{
    ChampionId, Command, CommandKind, MinionKind, PlayerId, QPoint, SimEvent, SimTime, SubTick, Team, UnitId, Vec2,
};

const TROTH: &str = include_str!("troth.ron");
const ME: PlayerId = PlayerId(1);
const A: PlayerId = PlayerId(2);
const B: PlayerId = PlayerId(3);
const PAL: PlayerId = PlayerId(4);

fn troth() -> ChampionId {
    mftr_sim::limits::load_champion_file(TROTH).unwrap()
}

/// Somebody big who does nothing by themselves.
const FOE: ChampionId = ChampionId::Rook;

struct Field {
    w: World,
    seq: u32,
    events: Vec<SimEvent>,
    me: UnitId,
    a: UnitId,
    b: UnitId,
    pal: UnitId,
}

impl Field {
    /// Her at (2000, 2000), two enemies, and a friend behind her.
    fn new(a: Vec2, b: Vec2) -> Field {
        let mut w = World::new(7);
        let me = w.spawn_champion(ME, Team::Blue, troth(), Vec2::new(2000.0, 2000.0));
        let a = w.spawn_champion(A, Team::Red, FOE, a);
        let b = w.spawn_champion(B, Team::Red, FOE, b);
        let pal = w.spawn_champion(PAL, Team::Blue, ChampionId::Wren, Vec2::new(1500.0, 2000.0));
        Field { w, seq: 0, events: Vec::new(), me, a, b, pal }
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

    fn until(&mut self, seconds: f32, f: impl Fn(&Field) -> bool) {
        for _ in 0..(seconds * 30.0) as u32 {
            if f(self) {
                return;
            }
            self.step(&[]);
        }
        panic!("didn't happen within {seconds} s; ties: {:?}", self.w.ties());
    }

    fn pos(&self, id: UnitId) -> Vec2 {
        self.w.unit(id).unwrap().state.pos
    }

    fn health(&self, id: UnitId) -> f32 {
        self.w.unit(id).unwrap().state.health
    }

    fn put(&mut self, id: UnitId, at: Vec2) {
        self.w.unit_mut(id).unwrap().state.pos = at;
    }

    fn tie(&self) -> Tie {
        let [t] = self.w.ties() else { panic!("one thread, not {:?}", self.w.ties()) };
        *t
    }

    fn tied(&self) -> bool {
        self.w.ties().iter().any(|t| t.a.unit().is_some() && t.b.unit().is_some())
    }

    /// Q at `a`, Q again at `b`.
    fn tie_two(&mut self) {
        self.cast(ME, 0, self.pos(self.a));
        self.until(1.5, |f| !f.w.ties().is_empty());
        self.wait(0.4);
        self.cast(ME, 0, self.pos(self.b));
        self.until(1.5, Field::tied);
    }

    fn passed(&self) -> Vec<(UnitId, UnitId, f32)> {
        self.events
            .iter()
            .filter_map(|e| match *e {
                SimEvent::Damage { source, target, origin: DamageOrigin::Tie, amount, absorbed, .. } => {
                    Some((source, target, amount + absorbed))
                }
                _ => None,
            })
            .collect()
    }

    fn snapped(&self) -> usize {
        self.events.iter().filter(|e| matches!(e, SimEvent::Untied { snapped: true, .. })).count()
    }
}

fn v(x: f32, y: f32) -> Vec2 {
    Vec2::new(x, y)
}

#[test]
fn her_kit_keeps_the_limits_and_the_budget() {
    let d = troth().def();
    assert_eq!(mftr_sim::limits::problems(d), Vec::<String>::new());
    let p = price(d);
    println!("{:.1} {p:.1?}", p.total());
    assert!(over(d).is_none() && p.total() > BUDGET * 0.85, "{:.1}", p.total());
    let text = mftr_sim::data::write_champion(d, "");
    assert_eq!(mftr_sim::data::read_champion(&text).as_ref(), Ok(d));
}

#[test]
fn a_thread_that_breaks_the_rules_is_refused() {
    let with = |a: &str, b: &str| {
        assert!(TROTH.contains(a), "{a}");
        mftr_sim::limits::read_champion_file(&TROTH.replace(a, b)).unwrap_err()
    };
    for (a, b, says) in [
        ("windup_ms: 500, distance", "windup_ms: 100, distance", "windup"),
        ("reach: 900, share_pct: 25", "reach: 900, share_pct: 90", "thread %"),
        ("flight: (walls: Stop)", "flight: (walls: Stop, pierce: true)", "Thread needs a line"),
        ("radius: 500, share_pct: 15", "radius: 2500, share_pct: 15", "knot.radius"),
        ("reach: 1000, share_pct: 30", "reach: 1000, share_pct: 80", "bind %"),
        ("riders: [Bind(duration_ms: 4000, reach: 1000, share_pct: 30)]", "riders: [Mend(heal: 5)]", "Mend"),
    ] {
        let e = with(a, b);
        assert!(e.contains(says), "{b}: {e}");
    }
}

/// The hurt of one reaches the other once: it doesn't come back, sets nothing off, and draws no
/// turret on whoever struck.
#[test]
fn what_passes_along_a_thread_is_finished() {
    let mut f = Field::new(v(2600.0, 2000.0), v(2600.0, 2400.0));
    f.tie_two();
    let t = f.tie();
    assert_eq!((t.kind, t.a, t.b), (TieKind::Thread, TieEnd::Unit(f.a), TieEnd::Unit(f.b)));
    assert!(f.passed().is_empty(), "the throws themselves aren't shared");
    f.events.clear();
    let (a, b) = (f.a, f.b);
    f.put(f.pal, v(2500.0, 2000.0));
    f.step(&[(PAL, CommandKind::Attack(a))]);
    f.until(2.0, |f| !f.passed().is_empty());
    let hit = f.events.iter().find_map(|e| match *e {
        SimEvent::Damage { target, origin: DamageOrigin::Attack, amount, absorbed, .. } if target == a => {
            Some(amount + absorbed)
        }
        _ => None,
    });
    let [(source, target, felt)] = f.passed()[..] else { panic!("one: {:?}", f.passed()) };
    assert_eq!((source, target), (f.pal, b), "the blow is still its striker's");
    let mr = f.w.unit(b).unwrap().stats.magic_resist;
    let due = hit.unwrap() * 0.25 * 100.0 / (100.0 + mr);
    assert!((felt - due).abs() < 0.01, "{felt} of {due}");
    let struck = |v: UnitId| f.w.game().aggression.iter().any(|x| x.0 == f.pal && x.1 == v);
    assert!(struck(a) && !struck(b), "no turret answers for what the thread did");
    assert!(f.w.game().helped.contains(&(f.me, b, f.w.game().helped[0].2)), "she helped");
}

/// On-hit effects, omnivamp and burns come from the blow, never from what the thread passes on.
#[test]
fn a_thread_sets_off_nothing() {
    let mut f = Field::new(v(2600.0, 2000.0), v(2600.0, 2400.0));
    f.tie_two();
    let burning = |f: &Field, id: UnitId| f.w.unit(id).unwrap().state.fx;
    let clean = burning(&f, f.b);
    f.w.unit_mut(f.pal).unwrap().stats.omnivamp = 0.5;
    f.w.unit_mut(f.pal).unwrap().state.health = 100.0;
    f.put(f.pal, v(2500.0, 2000.0));
    let a = f.a;
    f.step(&[(PAL, CommandKind::Attack(a))]);
    f.until(2.0, |f| !f.passed().is_empty());
    let after = burning(&f, f.b);
    assert_eq!((clean.mark_by, clean.sunder, clean.combo), (after.mark_by, after.sunder, after.combo));
    assert_eq!(f.passed().len(), 1);
}

/// Whoever strikes a champion on her thread is healed by a part of the blow, with one end enough;
/// her enemies aren't, and neither is anybody once the thread is gone.
#[test]
fn a_thread_feeds_whoever_strikes() {
    let fed = TROTH.replace("reach: 900, share_pct: 25", "reach: 900, share_pct: 25, feed_pct: 20");
    let healed = |kit: &str, wait: f32| {
        let mut w = World::new(7);
        let id = mftr_sim::limits::load_champion_file(kit).unwrap();
        let me = w.spawn_champion(ME, Team::Blue, id, v(2000.0, 2000.0));
        let a = w.spawn_champion(A, Team::Red, FOE, v(2600.0, 2000.0));
        let b = w.spawn_champion(B, Team::Red, FOE, v(2600.0, 3400.0));
        let pal = w.spawn_champion(PAL, Team::Blue, ChampionId::Wren, v(2450.0, 2000.0));
        let mut f = Field { w, seq: 0, events: Vec::new(), me, a, b, pal };
        f.w.unit_mut(pal).unwrap().stats.health_regen = 0.0;
        f.w.unit_mut(pal).unwrap().state.health = 100.0;
        f.cast(ME, 0, v(2600.0, 2000.0));
        f.until(1.5, |f| !f.w.ties().is_empty());
        f.wait(wait);
        f.events.clear();
        f.step(&[(PAL, CommandKind::Attack(a))]);
        let struck = |f: &Field| {
            f.events.iter().find_map(|e| match *e {
                SimEvent::Damage { target, origin: DamageOrigin::Attack, amount, absorbed, .. } if target == a => {
                    Some(amount + absorbed)
                }
                _ => None,
            })
        };
        f.until(2.0, |f| struck(f).is_some());
        (struck(&f).unwrap(), f.health(pal) - 100.0)
    };
    let (blow, back) = healed(&fed, 0.0);
    assert!((back - blow * 0.2).abs() < 0.05, "{back} of {blow}");
    assert_eq!(healed(TROTH, 0.0).1, 0.0, "a thread that feeds nobody");
    assert_eq!(healed(&fed, 4.2).1, 0.0, "the thread is gone");
}

/// Somebody who dies of it was killed by whoever struck, and she has the assist.
#[test]
fn a_death_through_the_thread_is_the_strikers() {
    let mut f = Field::new(v(2600.0, 2000.0), v(2600.0, 2400.0));
    f.w.set_rules(mftr_sim::world::Rules { ranked: true, ..f.w.rules() });
    f.tie_two();
    f.w.unit_mut(f.b).unwrap().state.health = 1.0;
    f.w.unit_mut(f.b).unwrap().stats.health_regen = 0.0;
    f.put(f.pal, v(2500.0, 2000.0));
    let (a, b) = (f.a, f.b);
    f.step(&[(PAL, CommandKind::Attack(a))]);
    f.until(2.0, |f| !f.w.unit(b).unwrap().state.alive());
    let killer = f.events.iter().find_map(|e| match *e {
        SimEvent::Died { unit, killer, .. } if unit == b => Some(killer),
        _ => None,
    });
    assert_eq!(killer, Some(f.pal));
    let p = |id: UnitId| f.w.unit(id).unwrap().state.progress;
    assert_eq!((p(f.pal).kills, p(f.me).kills, p(f.me).assists), (1, 0, 1));
    f.step(&[]);
    assert!(f.w.ties().is_empty(), "and the thread with it");
}

#[test]
fn a_thread_snaps_when_an_end_dashes_or_goes_too_far() {
    let far = || {
        let mut f = Field::new(v(2600.0, 2000.0), v(2600.0, 2400.0));
        f.tie_two();
        assert_eq!(f.snapped(), 0);
        f
    };
    let mut f = Field::new(v(9000.0, 9000.0), v(2600.0, 2400.0));
    f.a = f.w.spawn_champion(PlayerId(5), Team::Red, ChampionId::Shade, v(2600.0, 2000.0));
    f.tie_two();
    let dash = |a: &mftr_sim::ability::Ability| matches!(a.effect, Effect::Dash(_));
    let slot = ChampionId::Shade.def().abilities.iter().position(dash).expect("he has a dash") as u8;
    f.cast(PlayerId(5), slot, v(2900.0, 1800.0));
    assert!(f.events.iter().any(|e| matches!(e, SimEvent::Dashed { unit, .. } if *unit == f.a)));
    assert_eq!((f.w.ties().len(), f.snapped()), (0, 1), "in the tick of the dash, for both ends to see");
    let mut f = far();
    let b = f.b;
    f.put(b, v(3500.0, 2400.0));
    f.step(&[]);
    assert_eq!((f.w.ties().len(), f.snapped()), (0, 1));
    // Time alone ends it quietly.
    let mut f = far();
    f.wait(4.1);
    assert_eq!((f.w.ties().len(), f.snapped()), (0, 0));
}

/// The second throw goes by whoever holds the loose end, to the friend behind them.
#[test]
fn the_second_throw_passes_the_one_who_is_caught() {
    let mut f = Field::new(v(2400.0, 2000.0), v(2800.0, 2000.0));
    f.tie_two();
    let t = f.tie();
    assert_eq!((t.a.unit(), t.b.unit()), (Some(f.a), Some(f.b)));
}

/// A spindle that hits nobody stands where it fell: alone, she throws them to it or hauls it back
/// through them.
#[test]
fn a_miss_is_a_nail() {
    let mut f = Field::new(v(2700.0, 2300.0), v(9000.0, 9000.0));
    f.cast(ME, 0, v(3000.0, 2000.0));
    f.until(1.5, |f| !f.w.ties().is_empty());
    let t = f.tie();
    let TieEnd::At(spot) = t.b else { panic!("{t:?}") };
    assert!(t.a == TieEnd::Loose && spot.distance(v(3000.0, 2000.0)) < 5.0, "{t:?}");
    f.wait(0.2);
    let a = f.a;
    f.cast(ME, 0, f.pos(a));
    f.until(1.5, |f| f.tie().nail().is_some());
    let t = f.tie();
    assert_eq!((t.a, t.nail()), (TieEnd::Unit(a), Some(spot)));
    // He can't get farther from it than he was, but round it he can go.
    f.walk(A, v(1800.0, 1900.0));
    let mut most: f32 = 0.0;
    let start = f.pos(a);
    while f.w.ties().len() == 1 {
        f.step(&[]);
        if f.w.ties().len() == 1 {
            most = most.max(f.pos(a).distance(spot));
        }
    }
    assert!(most <= t.len + 0.5, "{most} of {}", t.len);
    assert!(f.pos(a).distance(start) > 60.0, "he slid along the circle: {}", f.pos(a).distance(start));
    f.wait(1.0);
    assert!(f.pos(a).distance(spot) > t.len + 50.0, "free again");

    // Hauled back instead, through him.
    let mut f = Field::new(v(2600.0, 2500.0), v(9000.0, 9000.0));
    f.cast(ME, 0, v(2990.0, 1950.0));
    f.until(1.5, |f| !f.w.ties().is_empty());
    assert!(f.tie().a == TieEnd::Loose);
    let (a, before) = (f.a, f.health(f.a));
    f.put(a, v(2600.0, 1970.0));
    f.cast(ME, 2, v(0.0, 0.0));
    assert!(f.tie().haul_at.0 != 0, "it shows on the thread");
    f.wait(0.45);
    assert_eq!(f.health(a), before);
    f.until(1.0, |f| f.health(a) < before);
    assert!(f.w.ties().is_empty());
}

#[test]
fn a_haul_brings_two_together_and_stuns_them() {
    let mut f = Field::new(v(2600.0, 2000.0), v(2600.0, 2400.0));
    f.tie_two();
    let (a, b) = (f.a, f.b);
    f.cast(ME, 2, v(0.0, 0.0));
    assert!(f.tie().haul_at.0 != 0);
    f.wait(0.4);
    assert!(f.pos(a).distance(f.pos(b)) > 300.0, "half a second of warning");
    f.wait(0.4);
    assert!(f.pos(a).distance(f.pos(b)) < 120.0, "{}", f.pos(a).distance(f.pos(b)));
    let now = SimTime::end_of(f.w.tick());
    for id in [a, b] {
        assert!(f.w.unit(id).unwrap().state.stunned_until > now);
    }
    assert!(f.w.ties().is_empty() && f.snapped() == 0, "spent, not snapped");
    // Too far apart to meet: nearer, but on their feet.
    let mut f = Field::new(v(2500.0, 1700.0), v(2500.0, 2500.0));
    f.tie_two();
    f.cast(ME, 2, v(0.0, 0.0));
    f.wait(0.9);
    let d = f.pos(f.a).distance(f.pos(f.b));
    assert!((250.0..340.0).contains(&d), "{d}");
    let now = SimTime::end_of(f.w.tick());
    assert!(f.w.unit(f.a).unwrap().state.stunned_until <= now);
}

/// The thread cuts whoever it lies across when it's pulled tight, once, and nobody of hers.
#[test]
fn a_haul_cuts_whoever_the_thread_lies_across() {
    let third = PlayerId(6);
    let mut f = Field::new(v(2600.0, 1700.0), v(2600.0, 2300.0));
    f.tie_two();
    let between = f.w.spawn_champion(third, Team::Red, FOE, v(2630.0, 2000.0));
    let beside = f.w.spawn_champion(PlayerId(7), Team::Red, FOE, v(2900.0, 2000.0));
    let before = [between, beside].map(|id| f.health(id));
    f.cast(ME, 2, v(0.0, 0.0));
    f.wait(0.7);
    assert!(f.health(between) < before[0] - 30.0 && f.health(beside) >= before[1]);
    let cuts = f.events.iter().filter(|e| matches!(e, SimEvent::Damage { target, .. } if *target == between)).count();
    assert_eq!(cuts, 1);
    let st = f.w.unit(between).unwrap().state;
    assert!(st.stunned_until.0 == 0 && st.dash.is_none(), "cut, not dragged");
    // A braid between friends does it too.
    let mut f = Field::new(v(1750.0, 2000.0), v(9000.0, 9000.0));
    let (a, pal) = (f.a, f.pal);
    f.cast(ME, 1, f.pos(pal));
    let (before, pals) = (f.health(a), f.health(pal));
    f.cast(ME, 2, v(0.0, 0.0));
    f.wait(0.7);
    assert!(f.health(a) < before - 30.0 && f.health(pal) >= pals);
}

#[test]
fn a_stun_on_her_stops_the_haul_and_no_thread_means_no_haul() {
    let mut f = Field::new(v(2600.0, 2000.0), v(2600.0, 2400.0));
    f.cast(ME, 2, v(0.0, 0.0));
    let me = f.me;
    let cooling = |f: &Field| f.w.unit(me).unwrap().state.cooldowns[2].0 != 0;
    assert!(!cooling(&f), "nothing to pull on: nothing happens, and nothing is spent");
    f.tie_two();
    f.cast(ME, 2, v(0.0, 0.0));
    assert!(cooling(&f) && f.tie().haul_at.0 != 0);
    let now = SimTime::end_of(f.w.tick());
    let st = &mut f.w.unit_mut(me).unwrap().state;
    (st.stunned_until, st.cast) = (SimTime(now.0 + 400), None);
    f.step(&[]);
    assert_eq!(f.tie().haul_at.0, 0, "the thread goes slack");
    f.wait(0.8);
    assert!(f.pos(f.a).distance(f.pos(f.b)) > 380.0);
}

/// Hurt moves from one friend to the other, and never kills there.
#[test]
fn a_friend_takes_a_part() {
    let mut f = Field::new(v(2300.0, 2000.0), v(9000.0, 9000.0));
    let (me, pal) = (f.me, f.pal);
    f.put(pal, v(2200.0, 2100.0));
    f.cast(ME, 1, f.pos(pal));
    let t = f.tie();
    assert_eq!((t.kind, t.a, t.b), (TieKind::Friend, TieEnd::Unit(pal), TieEnd::Unit(me)));
    for id in [me, pal] {
        let u = f.w.unit_mut(id).unwrap();
        assert!(u.state.shield > 0.0, "both are shielded");
        (u.state.shield, u.stats.health_regen) = (0.0, 0.0);
    }
    let (h, p) = (f.health(me), f.health(pal));
    f.step(&[(A, CommandKind::Attack(pal))]);
    f.until(2.0, |f| f.health(pal) < p);
    let (kept, moved) = (p - f.health(pal), h - f.health(me));
    // 30% kept off the one, and half of that borne by the other.
    assert!((moved / kept - 0.15 / 0.7).abs() < 0.001, "{moved} and {kept}");
    // Nearly spent, she takes no more than she has.
    f.w.unit_mut(me).unwrap().state.health = 2.0;
    let p = f.health(pal);
    f.until(3.0, |f| f.health(pal) < p);
    assert_eq!(f.health(me), 1.0);
}

/// Again: her end goes to another friend; and a haul draws a friend in without stopping them.
#[test]
fn friends_are_given_to_each_other_and_drawn_in() {
    let mut f = Field::new(v(9000.0, 9000.0), v(9000.0, 8000.0));
    let (me, pal) = (f.me, f.pal);
    let other = f.w.spawn_champion(PlayerId(5), Team::Blue, ChampionId::Quill, v(2000.0, 2600.0));
    f.cast(ME, 1, f.pos(pal));
    f.wait(0.5);
    f.cast(ME, 1, f.pos(other));
    let t = f.tie();
    assert!(t.has(pal) && t.has(other) && !t.has(me), "{t:?}");
    let mut f = Field::new(v(9000.0, 9000.0), v(9000.0, 8000.0));
    let pal = f.pal;
    f.cast(ME, 1, f.pos(pal));
    f.cast(ME, 2, v(0.0, 0.0));
    f.wait(1.0);
    assert!(f.pos(pal).distance(f.pos(f.me)) < 120.0, "{}", f.pos(pal).distance(f.pos(f.me)));
    assert_eq!(f.pos(f.me), v(2000.0, 2000.0), "she stands her ground");
}

/// The knot passes minions, takes everyone near, holds them in, and shares what each suffers.
#[test]
fn the_banns_take_everyone_near() {
    let mut f = Field::new(v(2700.0, 2000.0), v(2700.0, 2300.0));
    f.w.spawn_minion(MinionKind::Melee, Team::Red, v(2400.0, 2000.0), None);
    let far = f.w.spawn_champion(PlayerId(5), Team::Red, FOE, v(3500.0, 2000.0));
    let (a, b) = (f.a, f.b);
    f.cast(ME, 3, f.pos(a));
    f.until(1.5, |f| !f.w.ties().is_empty());
    let k = f.tie();
    assert!(k.kind == TieKind::Knot && k.nail().is_none() && k.from > SimTime::end_of(f.w.tick()), "{k:?}");
    f.until(1.0, |f| f.w.ties().len() > 1);
    let spokes: Vec<Tie> = f.w.ties().iter().filter(|t| t.kind == TieKind::Spoke).copied().collect();
    assert_eq!(spokes.len(), 2);
    assert!(spokes.iter().any(|t| t.has(a)) && spokes.iter().any(|t| t.has(b)) && !spokes.iter().any(|t| t.has(far)));
    f.walk(A, v(5000.0, 2000.0));
    f.wait(2.5);
    let TieEnd::At(knot) = k.b else { panic!() };
    let d = f.pos(a).distance(knot);
    assert!((490.0..500.5).contains(&d), "at the ring: {d}");
    f.events.clear();
    f.put(f.pal, v(2600.0, 2300.0));
    f.step(&[(PAL, CommandKind::Attack(b))]);
    f.until(2.0, |f| !f.passed().is_empty());
    assert!(f.passed().iter().all(|p| p.1 == a && p.0 == f.pal), "{:?}", f.passed());
    f.wait(2.5);
    assert!(f.w.ties().is_empty());
}

/// The spindle is for people: it flies past a whole wave, hurts nobody in it, and stands in the
/// ground where it ends.
#[test]
fn a_spindle_flies_past_minions() {
    let mut f = Field::new(v(2800.0, 2000.0), v(9000.0, 9000.0));
    let m = f.w.spawn_minion(MinionKind::Siege, Team::Red, v(2400.0, 2000.0), None);
    let whole = f.health(m);
    f.cast(ME, 0, v(2800.0, 2000.0));
    f.until(1.5, |f| !f.w.ties().is_empty());
    assert_eq!((f.tie().a, f.health(m)), (TieEnd::Unit(f.a), whole));

    let mut f = Field::new(v(9000.0, 8000.0), v(9000.0, 9000.0));
    let m = f.w.spawn_minion(MinionKind::Siege, Team::Red, v(2400.0, 2000.0), None);
    let whole = f.health(m);
    f.cast(ME, 0, v(2800.0, 2000.0));
    f.until(1.5, |f| !f.w.ties().is_empty());
    assert_eq!((f.tie().a, f.health(m)), (TieEnd::Loose, whole));
    let TieEnd::At(end) = f.tie().b else { panic!("it stands in the ground: {:?}", f.tie()) };
    assert!(end.x > 2900.0, "well past the wave: {end:?}");
}

/// The nailed player's own client, which knows nothing of threads, walks exactly as the server says,
/// and on a dash knows by itself that it's free.
#[test]
fn a_nailed_walk_is_predicted_exactly() {
    let mut f = Field::new(v(2700.0, 2300.0), v(9000.0, 9000.0));
    f.cast(ME, 0, v(3000.0, 2000.0));
    f.until(1.5, |f| !f.w.ties().is_empty());
    f.wait(0.2);
    let a = f.a;
    f.cast(ME, 0, f.pos(a));
    f.until(1.5, |f| f.tie().nail().is_some());
    let mut client = f.w.clone();
    client.set_prediction_mode(true);
    client.replace_others(a, []);
    let go = CommandKind::MoveTo(QPoint::from_vec2(v(1500.0, 3500.0)));
    for i in 0..40 {
        let tick = f.w.tick().next();
        f.seq += 1;
        let cmds = [Command { player: A, seq: f.seq, tick, sub: SubTick::START, kind: go }];
        let cmds = if i == 0 { &cmds[..] } else { &[] };
        f.w.step(cmds);
        client.step(cmds);
        f.w.take_events();
        let (s, c) = (f.w.unit(a).unwrap().state, client.unit(a).unwrap().state);
        // (Regeneration, fx and the rest are the server's as before; the walk is what's at stake.)
        assert_eq!((s.pos, s.kit.leashes), (c.pos, c.kit.leashes), "tick {i}");
    }
}

/// Enemies hear of a thread on a double as of one on its champion.
#[test]
fn a_thread_doesnt_tell_a_double_from_its_champion() {
    let mut f = Field::new(v(9000.0, 9000.0), v(9000.0, 8000.0));
    let shade = f.w.spawn_champion(PlayerId(5), Team::Red, ChampionId::Shade, v(2600.0, 2000.0));
    f.cast(PlayerId(5), 1, v(2600.0, 2600.0));
    f.wait(0.1);
    let masks = Masks::of(f.w.units());
    let double = f.w.units().iter().find(|u| u.summon.is_some_and(|s| s.owner == shade)).unwrap().id;
    let t = Tie {
        id: 9,
        owner: f.me,
        team: Team::Blue,
        slot: 0,
        kind: TieKind::Thread,
        a: TieEnd::Unit(double),
        b: TieEnd::Loose,
        from: SimTime(1),
        until: SimTime(2),
        haul_at: SimTime(0),
        len: 900.0,
        share_pct: 25,
        feed_pct: 0,
        knot: 0,
    };
    let told = masks.event(Some(Team::Blue), f.w.units(), &SimEvent::Tied(t));
    assert_eq!(told, Some(SimEvent::Tied(Tie { a: TieEnd::Unit(masks.id(Some(Team::Blue), double)), ..t })));
    assert_ne!(masks.id(Some(Team::Blue), double), double);
}

/// Nothing about any of it depends on chance or order: twice the same is the same.
#[test]
fn threads_are_deterministic() {
    let run = || {
        let mut f = Field::new(v(2600.0, 2000.0), v(2600.0, 2400.0));
        f.tie_two();
        f.cast(ME, 3, f.pos(f.a));
        f.wait(1.2);
        f.cast(ME, 2, v(0.0, 0.0));
        f.wait(1.0);
        f.w.state_hash()
    };
    assert_eq!(run(), run());
    assert!(troth().def().abilities[0].has(|r| matches!(r, Rider::Thread { .. })));
}
