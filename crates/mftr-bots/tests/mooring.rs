//! Bots and an anchor (docs/design/new-champion-kedge.md): playing the one who has it, and
//! knowing what its ground does.

use mftr_bots::{Bots, Tier};
use mftr_sim::ability::{Effect, variant};
use mftr_sim::map::MapId;
use mftr_sim::vision::Vision;
use mftr_sim::world::{PlayerId, Rules, World};
use mftr_sim::{ChampionId, Command, CommandKind, QPoint, SimEvent, SimTime, SubTick, Team, Tick, UnitId, Vec2};

fn kedge() -> ChampionId {
    static K: std::sync::OnceLock<ChampionId> = std::sync::OnceLock::new();
    *K.get_or_init(|| {
        mftr_sim::limits::load_champion_file(include_str!("../../mftr-sim/tests/kedge.ron")).expect("kedge.ron")
    })
}

#[test]
fn somebody_else_takes_the_jungle() {
    use mftr_bots::kit::{Role, assign_roles};
    // Even a tank goes before her.
    let team = [kedge(), ChampionId::Bastion, ChampionId::Ember, ChampionId::Quill, ChampionId::Lumen];
    assert_eq!(assign_roles(&team, &[None; 5])[0], Role::Top);
}

const MID: Vec2 = Vec2::new(5000.0, 5000.0);

/// Champions on an open map at level 11, each at an offset from the middle: bots, or not.
struct Scene {
    w: World,
    bots: Bots,
    ids: Vec<UnitId>,
    seq: u32,
}

/// What was cast in a scene: when, by whom, from which slot, and the effect it was.
type Casts = Vec<(u32, UnitId, u8, Effect)>;

impl Scene {
    fn new(seed: u64, who: &[(Team, ChampionId, Vec2, bool)]) -> Scene {
        Scene::at(Tier::Elite, seed, who)
    }

    fn at(tier: Tier, seed: u64, who: &[(Team, ChampionId, Vec2, bool)]) -> Scene {
        let mut w = World::new(seed);
        w.set_map(MapId::Open.shared());
        let mut bots = Bots::new(seed);
        let mut ids = Vec::new();
        for (i, (team, c, at, bot)) in who.iter().enumerate() {
            let id = w.spawn_champion(PlayerId(i as u8), *team, *c, MID + *at);
            let p = &mut w.unit_mut(id).unwrap().state.progress;
            (p.level, p.ranks) = (11, [4, 3, 2, 2]);
            if *bot {
                bots.add(PlayerId(i as u8), tier);
            }
            ids.push(id);
        }
        Scene { w, bots, ids, seq: 0 }
    }

    fn health(&mut self, i: usize, share: f32) {
        let u = self.w.unit_mut(self.ids[i]).unwrap();
        u.state.health = u.stats.max_health * share;
    }

    /// Her anchor stands at `at` already.
    fn plant(&mut self, i: usize, at: Vec2) {
        let k = &mut self.w.unit_mut(self.ids[i]).unwrap().state.kit;
        (k.anchor, k.anchor_from) = (MID + at, SimTime(1));
    }

    fn step(&mut self, orders: &[(u8, CommandKind)], casts: &mut Casts) -> Vec<SimEvent> {
        let k = Tick(self.w.tick().0 + 1);
        let mut cmds = self.bots.think(&self.w, k);
        for (p, kind) in orders {
            self.seq += 1;
            cmds.push(Command { player: PlayerId(*p), seq: self.seq, tick: k, sub: SubTick::START, kind: *kind });
        }
        let now = SimTime::end_of(self.w.tick());
        for c in &cmds {
            if let CommandKind::Cast { slot, .. } = c.kind {
                let u = self.w.unit(self.ids[c.player.0 as usize]).unwrap();
                casts.push((k.0, u.id, slot, u.ability_now(slot, now).unwrap().effect));
            }
        }
        self.w.step(&cmds);
        let events = self.w.take_events();
        let visions = [Vision::of(&self.w, Team::Blue), Vision::of(&self.w, Team::Red)];
        self.bots.observe(&self.w, &events, &visions);
        events
    }

    /// Everything cast in `secs` seconds.
    fn play(&mut self, secs: u32) -> Casts {
        let mut casts = Vec::new();
        for _ in 0..secs * 30 {
            self.step(&[], &mut casts);
        }
        casts
    }
}

/// Her anchor stands beside whoever she's after, and she doesn't: she swings it there, and hauls.
#[test]
fn she_hauls_to_an_anchor_beside_them() {
    let (mut hauls, mut swings) = (0, 0);
    for seed in 0..6 {
        let foe = Vec2::new(650.0, 0.0);
        let mut s =
            Scene::new(seed, &[(Team::Blue, kedge(), Vec2::ZERO, true), (Team::Red, ChampionId::Vesper, foe, false)]);
        s.plant(0, foe - Vec2::new(150.0, 0.0));
        s.health(1, 0.5);
        let casts = s.play(4);
        hauls += casts.iter().any(|c| matches!(c.3, Effect::HaulIn(_))) as u32;
        swings += casts.iter().any(|c| c.2 == 0) as u32;
    }
    assert!(hauls >= 5 && swings >= 5, "{hauls} hauled, {swings} swung, of 6");
}

/// Four of them stand round it, and she's alone: she doesn't.
#[test]
fn she_doesnt_haul_into_a_crowd() {
    for seed in 0..4 {
        let mut who = vec![(Team::Blue, kedge(), Vec2::ZERO, true)];
        for (i, c) in [ChampionId::Rook, ChampionId::Vesper, ChampionId::Marrow, ChampionId::Shade].iter().enumerate() {
            who.push((Team::Red, *c, Vec2::new(800.0, 120.0 * i as f32 - 180.0), false));
        }
        let mut s = Scene::new(seed, &who);
        s.plant(0, Vec2::new(700.0, 0.0));
        let casts = s.play(3);
        assert!(!casts.iter().any(|c| matches!(c.3, Effect::HaulIn(_))), "seed {seed}: {casts:?}");
    }
}

/// Somebody hurt with a dash ready stands by her: she holds the ground, and lets them walk.
#[test]
fn she_pins_whoever_could_dash_off() {
    let used = |foe: ChampionId| -> usize {
        (0..6)
            .filter(|seed| {
                let mut s = Scene::new(
                    *seed,
                    &[(Team::Blue, kedge(), Vec2::ZERO, true), (Team::Red, foe, Vec2::new(200.0, 0.0), false)],
                );
                s.health(1, 0.5);
                s.play(3).iter().any(|c| matches!(c.3, Effect::Hold(_)))
            })
            .count()
    };
    let (wren, marrow) = (used(ChampionId::Wren), used(ChampionId::Marrow));
    assert!(wren >= 5, "{wren} of 6 on Wren");
    assert_eq!(marrow, 0, "on Marrow, who only walks");
}

/// A fight two against two that's hers: the water runs in. Turned when it no longer is.
#[test]
fn she_brings_the_tide_in_and_turns_it() {
    let (mut inward, mut turned) = (0, 0);
    for seed in 0..6 {
        let mut s = Scene::new(
            seed,
            &[
                (Team::Blue, kedge(), Vec2::ZERO, true),
                (Team::Red, ChampionId::Vesper, Vec2::new(300.0, 100.0), false),
                (Team::Blue, ChampionId::Rook, Vec2::new(0.0, 150.0), false),
                (Team::Red, ChampionId::Quill, Vec2::new(300.0, -100.0), false),
            ],
        );
        s.health(1, 0.4);
        s.health(3, 0.4);
        let casts = s.play(2);
        if !casts.iter().any(|c| matches!(c.3, Effect::Tide(_))) {
            continue;
        }
        inward += 1;
        // Now she's nearly done and they're whole.
        for (i, share) in [(0, 0.12), (2, 0.12), (1, 1.0), (3, 1.0)] {
            s.health(i, share);
        }
        turned += s.play(3).iter().any(|c| matches!(c.3, Effect::Turn(_))) as u32;
    }
    assert!(inward >= 5 && turned >= inward - 1, "{inward} in, {turned} turned, of 6");
}

/// Nobody about and the anchor left lying: she goes and gets it.
#[test]
fn she_fetches_it_when_its_quiet() {
    for at in [Vec2::new(250.0, 0.0), Vec2::new(800.0, 300.0)] {
        let mut s = Scene::new(1, &[(Team::Blue, kedge(), Vec2::ZERO, true)]);
        s.plant(0, at);
        s.play(3);
        assert!(s.w.unit(s.ids[0]).unwrap().state.kit.planted().is_none(), "still at {at:?}");
    }
}

/// On held ground nobody presses what the ground refuses, whatever they'd do otherwise: a Wren
/// who hops about in a fight stands in it and shoots.
#[test]
fn nobody_dashes_on_held_ground() {
    // Dashes she pressed, and how many the ground refused, in the time it holds.
    let hops = |held: bool| -> (usize, usize) {
        let (mut pressed, mut refused) = (0, 0);
        for seed in 0..8 {
            let mut s = Scene::new(
                seed,
                &[
                    (Team::Red, ChampionId::Wren, Vec2::ZERO, true),
                    (Team::Blue, ChampionId::Rook, Vec2::new(420.0, 0.0), false),
                    (Team::Blue, kedge(), Vec2::new(0.0, 90.0), false),
                ],
            );
            let mut casts = Vec::new();
            for i in 0..85 {
                // The ground holds from the 14th tick; then she's hurt, and wants out.
                let mut orders = if i < 16 { Vec::new() } else { vec![(1, CommandKind::Attack(s.ids[0]))] };
                if i < 16 {
                    casts.clear();
                    let ready = &mut s.w.unit_mut(s.ids[0]).unwrap().state;
                    ready.cooldowns = Default::default();
                } else if i == 16 {
                    s.health(0, 0.12);
                }
                if held && i == 0 {
                    orders.push((2, CommandKind::Cast { slot: 2, target: QPoint::from_vec2(MID) }));
                }
                let events = s.step(&orders, &mut casts);
                refused += events.iter().filter(|e| matches!(e, SimEvent::Held { own: true, .. })).count();
            }
            let me = s.ids[0];
            let moves = |e: Effect| matches!(e, Effect::Dash(_) | Effect::Blink(_) | Effect::Lunge(_));
            pressed += casts.iter().filter(|c| c.1 == me && moves(c.3)).count();
        }
        (pressed, refused)
    };
    let (free, held) = (hops(false), hops(true));
    assert!(free.0 >= 6, "she hops when she can: {free:?}");
    assert_eq!(held.1, 0, "refused; pressed {}", held.0);
}

/// Dodging the swing of an anchor starts from the anchor, not from her.
#[test]
fn a_planted_swing_is_stepped_out_of() {
    let mut hit = [0, 0];
    for bot in [false, true] {
        for seed in 0..12 {
            // At the ring's edge, where there's time.
            let mut s = Scene::at(
                Tier::Nightmare,
                seed,
                &[
                    (Team::Blue, kedge(), Vec2::new(318.0, 520.0), false),
                    (Team::Red, ChampionId::Vesper, Vec2::new(318.0, 0.0), bot),
                ],
            );
            s.plant(0, Vec2::ZERO);
            let mut casts = Vec::new();
            for i in 0..45 {
                let go = CommandKind::Cast { slot: 0, target: QPoint::from_vec2(MID) };
                let now = [(0, go)];
                let events = s.step(if i == 5 { &now } else { &[] }, &mut casts);
                let foe = s.ids[1];
                hit[bot as usize] +=
                    events.iter().filter(|e| matches!(e, SimEvent::Damage { target, .. } if *target == foe)).count();
            }
        }
    }
    assert_eq!(hit[0], 12, "it lands on whoever stands there");
    assert!(hit[1] <= 6, "{} of 12 on a bot", hit[1]);
}

/// How she's played in whole matches (`-- --ignored --nocapture`): casts, and what became of them.
#[test]
#[ignore = "a measurement"]
fn kedge_in_matches() {
    let games = std::env::var("GAMES").ok().and_then(|v| v.parse().ok()).unwrap_or(4u64);
    let classic = std::env::var("CLASSIC").is_ok();
    let mut n = std::collections::BTreeMap::<String, u32>::new();
    let mut secs = 0.0;
    for seed in 0..games {
        let mut w = World::new(100 + seed);
        w.set_map(if classic { MapId::Crossroads } else { MapId::Arena }.shared());
        w.set_rules(if classic { Rules::CLASSIC } else { Rules::ARAM });
        w.start_match();
        let mut bots = Bots::new(seed);
        let mut all: Vec<ChampionId> = ChampionId::ALL.to_vec();
        all.rotate_left(seed as usize * 3 % 10);
        let mut me = UnitId(0);
        for i in 0..10u8 {
            let team = if i % 2 == 0 { Team::Blue } else { Team::Red };
            let c = if i == 0 { kedge() } else { all[i as usize] };
            let id = w.spawn_champion(PlayerId(i), team, c, w.map().layout.champion_spawn[team as usize]);
            bots.add(PlayerId(i), Tier::Veteran);
            if i == 0 {
                me = id;
            }
        }
        for _ in 0..(if classic { 40 } else { 25 } * 60 * 30u32) {
            if w.game().winner.is_some() {
                break;
            }
            let k = Tick(w.tick().0 + 1);
            let cmds = bots.think(&w, k);
            w.step(&cmds);
            let events = w.take_events();
            for e in &events {
                let mut count = |s: String| *n.entry(s).or_default() += 1;
                match e {
                    SimEvent::CastStarted { unit, slot, variant: v, .. } if *unit == me => {
                        let planted = if variant::effect(*v) == variant::EMPOWERED { " planted" } else { "" };
                        count(format!("cast {}{planted} {v}", ["Q", "W", "E", "R", "D", "F"][*slot as usize]));
                    }
                    SimEvent::Held { unit, own, .. } => {
                        let who = if *unit == me { "her" } else { "others" };
                        count(format!("held: {who}, {}", if *own { "a dash refused" } else { "a push or pull" }));
                    }
                    SimEvent::Died { unit, killer, .. } if *unit == me => {
                        let _ = killer;
                        count("her deaths".into());
                    }
                    _ => {}
                }
            }
            let u = w.unit(me).unwrap();
            if w.tick().0.is_multiple_of(30) && u.state.alive() {
                *n.entry("seconds alive".into()).or_default() += 1;
                if u.state.kit.planted().is_some() {
                    *n.entry("seconds bare-handed".into()).or_default() += 1;
                }
            }
            let visions = [Vision::of(&w, Team::Blue), Vision::of(&w, Team::Red)];
            let map = w.map().clone();
            for (i, team) in [Team::Blue, Team::Red].into_iter().enumerate() {
                let hidden: Vec<_> = w
                    .units()
                    .iter()
                    .filter(|u| u.team != team && !visions[i].sees_unit(&map, u))
                    .map(|u| u.id)
                    .collect();
                w.set_hidden(team, hidden);
            }
            bots.observe(&w, &events, &visions);
        }
        secs += w.tick().0 as f32 / 30.0;
        let p = &w.unit(me).unwrap().state.progress;
        println!(
            "seed {seed}: {:.0} min, her K/D/A {}/{}/{} cs {}",
            w.tick().0 as f32 / 1800.0,
            p.kills,
            p.deaths,
            p.assists,
            p.cs
        );
    }
    println!("over {:.0} minutes:", secs / 60.0);
    for (k, v) in n {
        println!("  {k:28} {v:5}  {:.2} a minute", v as f32 * 60.0 / secs);
    }
}
