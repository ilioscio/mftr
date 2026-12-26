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

/// With one of them held, the second throw goes to whoever it's surest to find: somebody close who
/// stands still, not somebody far off and walking who's nearer the first.
#[test]
fn a_second_throw_goes_to_the_surest() {
    let foe = ChampionId::Bastion;
    let (mut at_near, mut thrown) = (0, 0);
    for seed in 0..12 {
        let at = [Vec2::new(480.0, 0.0), Vec2::new(830.0, -60.0), Vec2::new(240.0, -400.0)].map(|v| MID + v);
        let mut who = vec![(troth(), Team::Blue, MID, false)];
        who.extend(at.map(|p| (foe, Team::Red, p, false)));
        let mut s = Scene::new(seed, &who);
        let mut order = vec![(0, CommandKind::Cast { slot: 0, target: QPoint::from_vec2(at[0]) })];
        // (She's a bot from when the first throw has caught.)
        'scene: for _ in 0..(3 * 30) {
            order.push((2, CommandKind::MoveTo(QPoint::from_vec2(at[1] + Vec2::new(0.0, 900.0)))));
            for e in s.step(&std::mem::take(&mut order)) {
                match e {
                    SimEvent::Tied(t) if t.a == TieEnd::Unit(s.ids[1]) && t.b == TieEnd::Loose => {
                        s.bots.add(PlayerId(0), Tier::Elite);
                    }
                    SimEvent::CastStarted { unit, slot: 0, point, variant, .. }
                        if unit == s.ids[0] && mftr_sim::ability::variant::effect(variant) != 0 =>
                    {
                        thrown += 1;
                        let way = |p: Vec2| (p - MID).normalize_or_zero();
                        at_near += (way(point).dot(way(at[2])) > 0.9) as u32;
                        break 'scene;
                    }
                    _ => {}
                }
            }
        }
    }
    println!("{thrown} thrown, {at_near} at the near one");
    assert!(thrown >= 10 && at_near * 10 >= thrown * 9, "{thrown} thrown, {at_near} at the near one");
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
        let throw = |s: &mut Scene, slot: u8, i: usize, ticks: u32| {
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

/// What bots make of the spindle in whole matches (17 §20), for tuning:
/// `GAMES=60 cargo test -p mftr-bots --test threads second_throws -- --ignored --nocapture`.
#[test]
#[ignore]
fn second_throws() {
    use mftr_sim::{SimTime, UnitKind};
    let games: u64 = std::env::var("GAMES").ok().and_then(|v| v.parse().ok()).unwrap_or(10);
    let from: u64 = std::env::var("SEED").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
    let tier = std::env::var("TIER").ok().and_then(|t| Tier::by_name(&t)).unwrap_or(Tier::Veteran);
    let trace = std::env::var("TRACE").is_ok();
    // First throws, in somebody, in the ground; of each: a second thrown, and what it made.
    #[derive(Default, Debug)]
    struct Count {
        first: u32,
        held: u32,
        ground: u32,
        held_again: u32,
        held_open: u32,
        ground_again: u32,
        pairs: u32,
        nails: u32,
        ground_nails: u32,
        /// Second throws at a person (the first holding somebody), and those that found one.
        person: u32,
        person_hit: u32,
        waits: f32,
        hauls: u32,
        met: u32,
        wins: u32,
        over: u32,
        minutes: f32,
    }
    let mut n = Count::default();
    for seed in from..from + games {
        let mut all: Vec<_> = ChampionId::ALL.into_iter().filter(|c| *c != ChampionId::Troth).collect();
        let mut rng = mftr_sim::rng::Pcg32::new(seed ^ 0x51, 1);
        for i in (1..all.len()).rev() {
            all.swap(i, rng.next_u32() as usize % (i + 1));
        }
        all[(seed % 2) as usize] = ChampionId::Troth;
        let mut w = World::new(seed);
        w.set_map(MapId::Bridge.shared());
        w.set_rules(Rules::ARAM);
        w.start_match();
        let mut bots = Bots::new(seed);
        let mut me = UnitId(0);
        for (i, c) in all.iter().take(10).enumerate() {
            let team = if i % 2 == 0 { Team::Blue } else { Team::Red };
            let id = w.spawn_champion(PlayerId(i as u8), team, *c, w.map().layout.champion_spawn[team as usize]);
            if *c == ChampionId::Troth {
                me = id;
            }
            bots.add(PlayerId(i as u8), tier);
        }
        let my_team = w.unit(me).unwrap().team;
        // The thread that waits: its id, since when, in whom, whether anybody could have been
        // tied to them, and whether she threw again.
        let mut open: Option<(u32, SimTime, Option<UnitId>, bool, bool)> = None;
        let mut at_person = false;
        let mut hauled: Option<(UnitId, UnitId, SimTime)> = None;
        for _ in 0..(30 * 60 * 30) {
            let k = Tick(w.tick().0 + 1);
            let cmds = bots.think(&w, k);
            w.step(&cmds);
            let events = w.take_events();
            let visions = [Vision::of(&w, Team::Blue), Vision::of(&w, Team::Red)];
            for (i, team) in [Team::Blue, Team::Red].into_iter().enumerate() {
                let map = w.map().clone();
                let unseen = |u: &&mftr_sim::Unit| u.team != team && !visions[i].sees_unit(&map, u);
                let hidden: Vec<_> = w.units().iter().filter(unseen).map(|u| u.id).collect();
                w.set_hidden(team, hidden);
            }
            bots.observe(&w, &events, &visions);
            let now = SimTime::end_of(w.tick());
            let mut over = false;
            for e in &events {
                match *e {
                    SimEvent::CastStarted { unit, slot: 0, at, point, .. } if unit == me => match &mut open {
                        Some(o) => {
                            o.4 = true;
                            n.waits += at.secs_since(o.1);
                            // (A throw at a wall goes on past them, to the end of its range.)
                            at_person = o.2.is_some()
                                && w.units().iter().any(|x| {
                                    let foe = x.kind == UnitKind::Champion && x.team != my_team && Some(x.id) != o.2;
                                    foe && x.state.alive() && x.state.pos.distance(point) < 260.0
                                });
                            n.person += at_person as u32;
                            if o.2.is_some() { n.held_again += 1 } else { n.ground_again += 1 }
                        }
                        None => n.first += 1,
                    },
                    SimEvent::Tied(t) if t.owner == me && t.kind == TieKind::Thread => match (t.a, t.b) {
                        // (Told again when it burns.)
                        (_, TieEnd::Loose) | (TieEnd::Loose, _) if t.haul_at.0 != 0 => {}
                        (TieEnd::Unit(u), TieEnd::Loose) => {
                            n.held += 1;
                            open = Some((t.id, now, Some(u), false, false));
                        }
                        (TieEnd::Loose, TieEnd::At(_)) => {
                            n.ground += 1;
                            open = Some((t.id, now, None, false, false));
                        }
                        (TieEnd::Unit(a), TieEnd::Unit(b)) if t.haul_at.0 == 0 => {
                            n.pairs += 1;
                            n.person_hit += at_person as u32;
                            hauled = Some((a, b, SimTime(0)));
                        }
                        (TieEnd::Unit(_), TieEnd::At(_)) if t.haul_at.0 == 0 => {
                            n.nails += 1;
                            let ground = open.is_some_and(|o| o.2.is_none());
                            n.ground_nails += ground as u32;
                        }
                        (TieEnd::Unit(_), TieEnd::Unit(_)) => {
                            n.hauls += 1;
                            hauled = hauled.map(|h| (h.0, h.1, t.haul_at));
                        }
                        _ => {}
                    },
                    SimEvent::Untied { id, .. } if open.is_some_and(|o| o.0 == id) => {
                        let o = open.take().unwrap();
                        n.held_open += (o.2.is_some() && o.3 && !o.4) as u32;
                        if trace && o.2.is_some() && !o.4 {
                            println!("{:.0}: none thrown, somebody near: {}", now.secs_since(SimTime(0)), o.3);
                        }
                    }
                    SimEvent::MatchEnded { winner, .. } => {
                        n.wins += (winner == my_team) as u32;
                        n.over += 1;
                        over = true;
                    }
                    _ => {}
                }
            }
            if let Some(o) = &mut open
                && let Some(u) = o.2.and_then(|u| w.unit(u))
            {
                let from = w.unit(me).unwrap().state.pos;
                o.3 |= w.units().iter().any(|x| {
                    let there = x.kind == UnitKind::Champion && x.team == u.team && x.id != u.id && x.targetable();
                    there && x.state.pos.distance(from) < 920.0 && x.state.pos.distance(u.state.pos) < 765.0
                });
            }
            if let Some((a, b, at)) = hauled
                && at.0 != 0
                && now.secs_since(at) > 0.4
            {
                n.met += [a, b].iter().all(|u| w.unit(*u).is_some_and(|u| u.state.stunned_until > now)) as u32;
                hauled = None;
            }
            if over {
                break;
            }
        }
        n.minutes += SimTime::end_of(w.tick()).secs_since(SimTime(0)) / 60.0;
    }
    let of = |a: u32, b: u32| 100.0 * a as f32 / b.max(1) as f32;
    println!("{n:?}");
    println!(
        "first throws {:.1} a match: in somebody {:.0}%, in the ground {:.0}%\nin somebody: thrown again {:.0}%, not though somebody was near {:.0}%, after {:.2} s\nat a person {:.0}% of those, and {:.0}% of them hit\nties a match: two people {:.2}, to a wall {:.2}, to a spindle {:.2}; hauled together {:.2}, stunned {:.2}\nsecond throws that tie: {:.0}%; won {} of {}",
        n.first as f32 / games as f32,
        of(n.held, n.first),
        of(n.ground, n.first),
        of(n.held_again, n.held),
        of(n.held_open, n.held),
        n.waits / (n.held_again + n.ground_again).max(1) as f32,
        of(n.person, n.held_again),
        of(n.person_hit, n.person),
        n.pairs as f32 / games as f32,
        (n.nails - n.ground_nails) as f32 / games as f32,
        n.ground_nails as f32 / games as f32,
        n.hauls as f32 / games as f32,
        n.met as f32 / games as f32,
        of(n.pairs + n.nails, n.held_again + n.ground_again),
        n.wins,
        n.over,
    );
}
