//! Bots' behavior in small scenes (17): what they do with pings, and what they call.

use mftr_bots::{Bots, Tier};
use mftr_sim::map::MapId;
use mftr_sim::ping::{Ping, PingKind};
use mftr_sim::vision::Vision;
use mftr_sim::world::{PlayerId, Rules, World};
use mftr_sim::{ChampionId, SimEvent, Team, Tick, UnitId, Vec2};

/// One tick, as the server runs it: bots think, the world steps, fog updates, bots observe.
fn step(w: &mut World, bots: &mut Bots, pings: &mut Vec<(Team, Ping)>) -> Vec<SimEvent> {
    let k = Tick(w.tick().0 + 1);
    let cmds = bots.think(w, k);
    w.step(&cmds);
    let events = w.take_events();
    let visions = [Vision::of(w, Team::Blue), Vision::of(w, Team::Red)];
    let map = w.map().clone();
    for (i, team) in [Team::Blue, Team::Red].into_iter().enumerate() {
        let hidden: Vec<_> =
            w.units().iter().filter(|u| u.team != team && !visions[i].sees_unit(&map, u)).map(|u| u.id).collect();
        w.set_hidden(team, hidden);
    }
    bots.observe(w, &events, &visions);
    pings.extend(bots.take_pings());
    events
}

/// A Classic match: player 0 (blue) is a human who stands still; everyone else is a bot.
fn classic(tier: Tier) -> (World, Bots, UnitId) {
    let mut w = World::new(11);
    w.set_map(MapId::Crossroads.shared());
    w.set_rules(Rules::CLASSIC);
    w.start_match();
    let mut bots = Bots::new(5);
    let mut human = UnitId(0);
    for (i, c) in ChampionId::ALL.iter().enumerate() {
        let team = if i % 2 == 0 { Team::Blue } else { Team::Red };
        let id = w.spawn_champion(PlayerId(i as u8), team, *c, w.map().layout.champion_spawn[team as usize]);
        if i == 0 {
            human = id;
        } else {
            bots.add(PlayerId(i as u8), tier);
        }
    }
    (w, bots, human)
}

/// 17 §8: a human's "group" ping draws the team's bots there, and they answer it.
#[test]
fn bots_answer_a_group_ping() {
    let (mut w, mut bots, human) = classic(Tier::Veteran);
    let mut pings = Vec::new();
    for _ in 0..(100 * 30) {
        step(&mut w, &mut bots, &mut pings);
    }
    // Mid lane's river crossing.
    let at = w.map().size * 0.5;
    // When it's quiet there: in a fight, the call would be for as many as the fight needs.
    let foe = |u: &&mftr_sim::Unit| u.team == Team::Red && u.kind == mftr_sim::UnitKind::Champion && u.state.alive();
    let quiet = |w: &World| w.units().iter().filter(foe).all(|u| u.state.pos.distance(at) > 2000.0);
    let mut waited = 0;
    while !quiet(&w) {
        step(&mut w, &mut bots, &mut pings);
        waited += 1;
        assert!(waited < 60 * 30, "mid is never quiet");
    }
    if std::env::var("TRACE").is_ok() {
        println!("quiet after {waited}");
    }
    let dist = |w: &World| -> Vec<(UnitId, f32)> {
        w.units()
            .iter()
            .filter(|u| u.team == Team::Blue && u.id != human && u.kind == mftr_sim::UnitKind::Champion)
            .map(|u| (u.id, u.state.pos.distance(at)))
            .collect()
    };
    let before = dist(&w);
    pings.clear();
    bots.hear(Team::Blue, Ping { kind: PingKind::Group, at, target: None, from: Some(human) }, &w);
    // The nearest each came: a fight in its lane may hold one up for a while, and one who came may
    // have gone home hurt since.
    let mut nearest = before.clone();
    let mut mean_to = 0;
    for i in 0..(35 * 30) {
        step(&mut w, &mut bots, &mut pings);
        for (n, d) in nearest.iter_mut().zip(dist(&w)) {
            n.1 = n.1.min(d.1);
        }
        // One of them may be too hurt to come, or held up by a fight in its lane: but all mean to,
        // for as long as the call lasts.
        if i == 20 * 30 {
            mean_to = [2u8, 4, 6, 8].iter().filter(|p| bots.describe(PlayerId(**p)).unwrap().contains("Join")).count();
        }
        if std::env::var("TRACE").is_ok() && i % 60 == 0 {
            for u in w
                .units()
                .iter()
                .filter(|u| u.team == Team::Blue && u.id != human && u.kind == mftr_sim::UnitKind::Champion)
            {
                let p = u.owner.unwrap();
                println!(
                    "{i}: {:?} {:.0} away, hp {:.0}, order {:?}: {}",
                    u.champion,
                    u.state.pos.distance(at),
                    u.state.health,
                    u.state.order,
                    bots.describe(p).unwrap()
                );
            }
        }
    }
    // Came, or (from across the map, fighting what's on it on the way) well on its way.
    let came = before.iter().zip(&nearest).filter(|((_, b), (_, a))| *a < 1600.0 || b - a > 2000.0).count();
    assert!(came >= 2 && mean_to >= 3, "bots came ({mean_to} mean to): {before:?} -> {nearest:?}");
    let answers = pings.iter().filter(|(t, p)| *t == Team::Blue && p.kind == PingKind::OnMyWay).count();
    assert!(answers >= 1, "they said they were coming: {pings:?}");
}

/// 17 §8: over a match, bots call what their coach decides: ganks, sieges, defenses, missing
/// enemies.
#[test]
fn bots_call_their_plans() {
    let (mut w, mut bots, _) = classic(Tier::Elite);
    let mut pings = Vec::new();
    for _ in 0..(16 * 60 * 30) {
        step(&mut w, &mut bots, &mut pings);
        if w.game().winner.is_some() {
            break;
        }
    }
    let kinds: Vec<PingKind> = pings.iter().map(|(_, p)| p.kind).collect();
    let count = |k: PingKind| kinds.iter().filter(|x| **x == k).count();
    assert!(!kinds.is_empty(), "no pings at all");
    assert!(count(PingKind::Attack) + count(PingKind::Defend) + count(PingKind::OnMyWay) > 0, "{kinds:?}");
    // Not spam: a few a minute per team at most.
    assert!(kinds.len() < 16 * 2 * 8, "{} pings", kinds.len());
    // Every bot ping names its champion and a point on the map.
    for (_, p) in &pings {
        assert!(p.from.is_some());
        assert!(p.at.x >= 0.0 && p.at.y >= 0.0 && p.at.x <= w.map().size.x && p.at.y <= w.map().size.y);
    }
    let _ = Vec2::ZERO;
}

/// 17 §8: a bot ally leaves a kill to the human finishing it.
#[test]
fn bots_leave_the_last_hit_on_a_champion_to_a_human() {
    let mut w = World::new(3);
    w.set_map(MapId::Open.shared());
    w.set_rules(Rules::ARAM);
    let human = w.spawn_champion(PlayerId(0), Team::Blue, ChampionId::Vesper, Vec2::new(2000.0, 2000.0));
    let enemy = w.spawn_champion(PlayerId(1), Team::Red, ChampionId::Bastion, Vec2::new(2350.0, 2000.0));
    w.spawn_champion(PlayerId(2), Team::Blue, ChampionId::Ember, Vec2::new(2000.0, 2250.0));
    let mut bots = Bots::new(1);
    bots.add(PlayerId(2), Tier::Elite);
    let mut pings = Vec::new();
    step(&mut w, &mut bots, &mut pings);
    let max = w.unit(enemy).unwrap().stats.max_health;
    w.unit_mut(enemy).unwrap().state.health = max * 0.12;
    let attack = mftr_sim::Command {
        player: PlayerId(0),
        seq: 1,
        tick: Tick(w.tick().0 + 1),
        sub: mftr_sim::SubTick::START,
        kind: mftr_sim::CommandKind::Attack(enemy),
    };
    let mut killer = None;
    for i in 0..(10 * 30) {
        let k = Tick(w.tick().0 + 1);
        let mut cmds = bots.think(&w, k);
        if i == 0 {
            cmds.push(mftr_sim::Command { tick: k, ..attack });
        }
        w.step(&cmds);
        let events = w.take_events();
        let visions = [Vision::of(&w, Team::Blue), Vision::of(&w, Team::Red)];
        bots.observe(&w, &events, &visions);
        for e in &events {
            if let SimEvent::Died { unit, killer: by, .. } = e
                && *unit == enemy
            {
                killer = Some(*by);
            }
        }
        if killer.is_some() {
            break;
        }
    }
    assert_eq!(killer, Some(human), "the human's kill");
}

/// A Crossroads scene past the first waves: blue's human and two bots by mid, `red` enemies
/// (bots) beside the human, by the dice of `seed`. Returns the world, the bots, the human, blue's bots, red's.
fn call_scene(red: usize, red_health: f32, seed: u64) -> (World, Bots, UnitId, Vec<UnitId>, Vec<UnitId>) {
    let mut w = World::new(21 + seed);
    w.set_map(MapId::Crossroads.shared());
    w.set_rules(Rules::CLASSIC);
    w.start_match();
    let mut bots = Bots::new(9 + seed);
    let mid = w.map().size * 0.5;
    let human = w.spawn_champion(PlayerId(0), Team::Blue, ChampionId::Rook, mid);
    let mut ours = Vec::new();
    // 6–8 s away, back toward blue's base.
    let home = w.map().layout.champion_spawn[0];
    let back = (home - mid).normalize_or_zero();
    for (i, c) in [ChampionId::Ember, ChampionId::Wren].into_iter().enumerate() {
        let p = PlayerId(2 + 2 * i as u8);
        ours.push(w.spawn_champion(p, Team::Blue, c, mid + back * (2100.0 + 350.0 * i as f32)));
        bots.add(p, Tier::Elite);
    }
    let mut theirs = Vec::new();
    for i in 0..red {
        let p = PlayerId(1 + 2 * i as u8);
        let c = [ChampionId::Shade, ChampionId::Quill, ChampionId::Vesper, ChampionId::Bastion, ChampionId::Marrow][i];
        let id = w.spawn_champion(p, Team::Red, c, mid - back * 420.0 + Vec2::new(90.0 * i as f32, 0.0));
        let u = w.unit_mut(id).unwrap();
        u.state.health = u.stats.max_health * red_health;
        theirs.push(id);
        bots.add(p, Tier::Veteran);
    }
    (w, bots, human, ours, theirs)
}

/// 17 §17: a call for help brings bots into the fight, and when it's over they go back to their
/// own business instead of standing where it was, whatever the dice say.
///
/// "Over" is what a bot can know: no blow for 8 s and the enemy gone from the caller's side for 4.
/// Going by blows alone, 4 seeds in 40 failed for the test's own fault: in three the enemy still
/// stood by the caller, unharmed, when the bots were expected home, and they left 2–3 s after it
/// did; in one it ran as they arrived, so nobody had to hit it.
#[test]
fn bots_come_help_and_then_leave() {
    for seed in 0..40 {
        let (mut w, mut bots, human, ours, theirs) = call_scene(1, 0.8, seed);
        let mut pings = Vec::new();
        step(&mut w, &mut bots, &mut pings);
        let at = w.unit(human).unwrap().state.pos;
        bots.hear(Team::Blue, Ping { kind: PingKind::Assist, at, target: None, from: Some(human) }, &w);
        let (mut hit, mut came) = (false, false);
        let (mut last_blow, mut last_near, mut over, mut lingering) = (0, 0, 0, 0);
        for i in 0..(40 * 30) {
            // It goes home after a while: how long they'd trade blows otherwise is up to the dice.
            if i == 24 * 30 {
                let home = w.map().layout.champion_spawn[1];
                w.unit_mut(theirs[0]).unwrap().state.pos = home;
            }
            for e in step(&mut w, &mut bots, &mut pings) {
                if let SimEvent::Damage { source, target, .. } = e {
                    let theirs_in = theirs.contains(&source) || theirs.contains(&target);
                    let ours_in = |id: UnitId| id == human || ours.contains(&id);
                    hit |= ours.contains(&source) && theirs.contains(&target);
                    if theirs_in && (ours_in(source) || ours_in(target)) {
                        last_blow = i;
                    }
                }
            }
            let near = |id: UnitId, d: f32| w.unit(id).is_some_and(|u| u.state.alive() && u.state.pos.distance(at) < d);
            came |= ours.iter().any(|id| near(*id, 900.0));
            if near(theirs[0], 1500.0) {
                last_near = i;
            }
            if i - last_blow > 8 * 30 && i - last_near > 4 * 30 {
                over += 1;
                let joined = [2u8, 4].iter().any(|p| bots.describe(PlayerId(*p)).unwrap().contains("Join"));
                lingering += joined as u32;
            }
        }
        let saved = came && w.unit(human).unwrap().state.alive();
        assert!(hit || saved, "seed {seed}: nobody helped");
        assert!(
            pings.iter().any(|(t, p)| *t == Team::Blue && p.kind == PingKind::OnMyWay),
            "seed {seed}: they say they're coming"
        );
        assert!(over > 0, "seed {seed}: the fight never ended");
        assert_eq!(lingering, 0, "seed {seed}: ticks spent answering a fight that was over (of {over})");
    }
}

/// 17 §17: a call follows its caller, and a call about nothing lets everyone go within seconds.
#[test]
fn a_call_moves_with_its_caller_and_ends() {
    let (mut w, mut bots, human, ours, _) = call_scene(0, 1.0, 0);
    let mut pings = Vec::new();
    step(&mut w, &mut bots, &mut pings);
    let start = w.unit(human).unwrap().state.pos;
    bots.hear(Team::Blue, Ping { kind: PingKind::Assist, at: start, target: None, from: Some(human) }, &w);
    let to = start + Vec2::new(1200.0, 1200.0);
    let mut closest = f32::MAX;
    let mut free_at = None;
    for i in 0..(30 * 30) {
        if i == 0 {
            let k = Tick(w.tick().0 + 1);
            let walk = mftr_sim::CommandKind::MoveTo(mftr_sim::QPoint::from_vec2(to));
            let mut cmds = bots.think(&w, k);
            cmds.push(mftr_sim::Command {
                player: PlayerId(0),
                seq: 1,
                tick: k,
                sub: mftr_sim::SubTick::START,
                kind: walk,
            });
            w.step(&cmds);
            w.take_events();
            continue;
        }
        step(&mut w, &mut bots, &mut pings);
        let h = w.unit(human).unwrap().state.pos;
        for id in &ours {
            closest = closest.min(w.unit(*id).unwrap().state.pos.distance(h));
        }
        let joined = [2u8, 4].iter().any(|p| bots.describe(PlayerId(*p)).unwrap().contains("Join"));
        if i > 60 && !joined && free_at.is_none() {
            free_at = Some(i as f32 / 30.0);
        }
    }
    assert!(closest < 950.0, "they came to where the caller is, not where it was: {closest}");
    assert!(free_at.is_some_and(|t| t < 25.0), "and left when there was nothing to do: {free_at:?}");
}

/// 17 §17: a fight nobody can win is turned down, out loud.
#[test]
fn bots_refuse_a_hopeless_call() {
    let (mut w, mut bots, human, ours, _) = call_scene(5, 1.0, 0);
    w.unit_mut(human).unwrap().state.health *= 0.4;
    let mut pings = Vec::new();
    step(&mut w, &mut bots, &mut pings);
    let at = w.unit(human).unwrap().state.pos;
    bots.hear(Team::Blue, Ping { kind: PingKind::Assist, at, target: None, from: Some(human) }, &w);
    for _ in 0..(5 * 30) {
        step(&mut w, &mut bots, &mut pings);
    }
    assert!(pings.iter().any(|(t, p)| *t == Team::Blue && p.kind == PingKind::Danger), "{pings:?}");
    for id in &ours {
        assert!(w.unit(*id).unwrap().state.alive(), "nobody fed it");
    }
}

/// A human's champion (blue) and an Elite Rook (red) facing each other on an open map, all learned.
fn face_off(human: ChampionId, gap: f32) -> (World, Bots, UnitId, UnitId) {
    let mut w = World::new(3);
    w.set_map(MapId::Open.shared());
    let mut bots = Bots::new(5);
    let at = Vec2::new(5000.0, 5000.0);
    let me = w.spawn_champion(PlayerId(0), Team::Blue, human, at);
    let rook = w.spawn_champion(PlayerId(1), Team::Red, ChampionId::Rook, at + Vec2::new(gap, 0.0));
    bots.add(PlayerId(1), Tier::Elite);
    for id in [me, rook] {
        let u = w.unit_mut(id).unwrap();
        u.state.progress.level = 11;
        u.state.progress.ranks = [4, 3, 2, 2];
    }
    (w, bots, me, rook)
}

/// 25 §4.7: a double is a champion to a bot, as it is to a person, until it's seen through.
#[test]
fn a_bot_goes_after_a_double() {
    let (mut w, mut bots, shade, rook) = face_off(ChampionId::Shade, 420.0);
    let mut pings = Vec::new();
    w.step(&[]);
    let cast = mftr_sim::CommandKind::Cast { slot: 1, target: mftr_sim::QPoint::from_vec2(Vec2::new(5000.0, 5000.0)) };
    let k = Tick(w.tick().0 + 1);
    let cmd = mftr_sim::Command { player: PlayerId(0), seq: 1, tick: k, sub: mftr_sim::SubTick::START, kind: cast };
    w.step(&[cmd]);
    let double = w.units().iter().find(|u| u.summon.is_some()).expect("a double").id;
    let mut went = false;
    for _ in 0..60 {
        step(&mut w, &mut bots, &mut pings);
        let r = w.unit(rook).unwrap();
        went |= r.state.order == mftr_sim::Order::Attack(double);
    }
    assert!(went, "the bot never took the double for {shade:?}");
}

/// 25 §3.7: a bot with a guard holds it up for a blow it sees coming.
#[test]
fn a_bot_holds_its_guard_up() {
    let (mut w, mut bots, me, _) = face_off(ChampionId::Rook, 200.0);
    let mut blocked = false;
    for i in 0..600u32 {
        // Three tolls, over and over.
        if i % 90 == 0 {
            w.unit_mut(me).unwrap().state.cooldowns = Default::default();
        }
        w.unit_mut(me).unwrap().state.health = 1500.0;
        let k = Tick(w.tick().0 + 1);
        let mut cmds = bots.think(&w, k);
        if i % 22 == 0 {
            let foe = w.units().iter().find(|u| u.team == Team::Red).unwrap().state.pos;
            w.unit_mut(me).unwrap().state.pos = foe - Vec2::new(190.0, 0.0);
            let kind = mftr_sim::CommandKind::Cast { slot: 0, target: mftr_sim::QPoint::from_vec2(foe) };
            cmds.push(mftr_sim::Command {
                player: PlayerId(0),
                seq: i + 1,
                tick: k,
                sub: mftr_sim::SubTick::START,
                kind,
            });
        }
        w.step(&cmds);
        let events = w.take_events();
        blocked |= events.iter().any(|e| matches!(e, SimEvent::Blocked { .. }));
        let visions = [Vision::of(&w, Team::Blue), Vision::of(&w, Team::Red)];
        bots.observe(&w, &events, &visions);
    }
    assert!(blocked, "never blocked one");
}

/// 25 §3.9: a Lumen (blue, bot) beside a friend, with an enemy near one of them. Runs four
/// seconds with `friend` kept at its share of health and hurt a little all the while; every
/// ability of hers that was cast.
fn beside_a_friend(friend: Vec2, share: f32, foe: Vec2, ranks: [u8; 4]) -> (World, UnitId, UnitId, Vec<u8>) {
    let mut w = World::new(3);
    w.set_map(MapId::Open.shared());
    let mut bots = Bots::new(5);
    let at = Vec2::new(5000.0, 5000.0);
    let lumen = w.spawn_champion(PlayerId(0), Team::Blue, ChampionId::Lumen, at);
    let pal = w.spawn_champion(PlayerId(2), Team::Blue, ChampionId::Rook, at + friend);
    let ember = w.spawn_champion(PlayerId(1), Team::Red, ChampionId::Ember, at + foe);
    bots.add(PlayerId(0), Tier::Elite);
    for (id, r) in [(lumen, ranks), (pal, [4, 3, 2, 2]), (ember, [0; 4])] {
        let u = w.unit_mut(id).unwrap();
        u.state.progress.level = 11;
        u.state.progress.ranks = r;
    }
    let mut cast = Vec::new();
    for i in 0..120u32 {
        let k = Tick(w.tick().0 + 1);
        let most = w.unit(pal).unwrap().stats.max_health;
        if i % 30 == 0 && w.unit(pal).unwrap().targetable() {
            w.unit_mut(pal).unwrap().state.health = most * share;
        }
        let mut cmds = bots.think(&w, k);
        cast.extend(cmds.iter().filter_map(|c| match c.kind {
            mftr_sim::CommandKind::Cast { slot, .. } => Some(slot),
            _ => None,
        }));
        let kind = mftr_sim::CommandKind::Attack(pal);
        cmds.push(mftr_sim::Command { player: PlayerId(1), seq: i + 1, tick: k, sub: mftr_sim::SubTick::START, kind });
        w.step(&cmds);
        let events = w.take_events();
        let visions = [Vision::of(&w, Team::Blue), Vision::of(&w, Team::Red)];
        bots.observe(&w, &events, &visions);
    }
    (w, lumen, pal, cast)
}

#[test]
fn a_lumen_goes_into_a_friend_in_a_fight() {
    let (_, _, _, cast) = beside_a_friend(Vec2::new(400.0, 0.0), 0.6, Vec2::new(620.0, 0.0), [1, 5, 1, 0]);
    let ride = cast.iter().position(|s| *s == 1).expect("never rode");
    assert!(cast[ride..].contains(&2), "never raised the water inside: {cast:?}");
}

#[test]
fn a_lumen_mends_a_friend() {
    let (_, _, _, cast) = beside_a_friend(Vec2::new(500.0, 0.0), 0.35, Vec2::new(3000.0, 0.0), [5, 0, 0, 0]);
    assert!(cast.contains(&0), "{cast:?}");
}

#[test]
fn a_lumen_calls_a_friend_out() {
    let (w, lumen, pal, cast) = beside_a_friend(Vec2::new(1700.0, 0.0), 0.3, Vec2::new(2050.0, 0.0), [0, 0, 0, 2]);
    assert!(cast.contains(&3), "{cast:?}");
    let d = |id: UnitId| w.unit(id).unwrap().state.pos;
    assert!(d(lumen).distance(d(pal)) < 900.0, "it's still there");
}

/// 25 §3.10: an Ember (blue, bot) against `foe`, both kept healthy; what he cast: (slot, variant).
fn ember_against(foe: ChampionId, seconds: u32) -> (World, UnitId, Vec<(u8, u8)>) {
    let mut w = World::new(3);
    w.set_map(MapId::Open.shared());
    let mut bots = Bots::new(5);
    let at = Vec2::new(5000.0, 5000.0);
    let ember = w.spawn_champion(PlayerId(0), Team::Blue, ChampionId::Ember, at);
    let them = w.spawn_champion(PlayerId(1), Team::Red, foe, at + Vec2::new(550.0, 0.0));
    bots.add(PlayerId(0), Tier::Elite);
    for id in [ember, them] {
        let u = w.unit_mut(id).unwrap();
        u.state.progress.level = 11;
        u.state.progress.ranks = [4, 3, 2, 2];
    }
    let mut cast = Vec::new();
    for _ in 0..seconds * 30 {
        for id in [ember, them] {
            let u = w.unit_mut(id).unwrap();
            u.state.health = u.stats.max_health * if id == ember { 1.0 } else { 0.8 };
        }
        let k = Tick(w.tick().0 + 1);
        let cmds = bots.think(&w, k);
        w.step(&cmds);
        let events = w.take_events();
        cast.extend(events.iter().filter_map(|e| match e {
            SimEvent::CastStarted { unit, slot, variant, .. } if *unit == ember => Some((*slot, *variant)),
            _ => None,
        }));
        let visions = [Vision::of(&w, Team::Blue), Vision::of(&w, Team::Red)];
        bots.observe(&w, &events, &visions);
    }
    (w, ember, cast)
}

#[test]
fn an_ember_heats_up_and_spends_it() {
    let (_, _, cast) = ember_against(ChampionId::Rook, 26);
    let hot = cast.iter().filter(|c| c.1 == 3).count();
    assert!(hot >= 2, "white-hot {hot} times: {cast:?}");
}

#[test]
fn an_ember_steals_and_uses_what_he_stole() {
    for foe in [ChampionId::Wren, ChampionId::Bastion, ChampionId::Rook, ChampionId::Marrow] {
        let (_, _, cast) = ember_against(foe, 27);
        let r = cast.iter().filter(|c| c.0 == 3).count();
        assert!(r >= 2, "{}: {cast:?}", foe.def().name);
    }
}

/// A wall a kit raises makes the world's map another; the bots' minds outlive it (17 §2): who's
/// dead, where enemies were seen, the coach's calls.
#[test]
fn a_raised_wall_wipes_no_minds() {
    use mftr_sim::terrain::{Fixture, FixtureKind};
    let (mut w, mut bots, _) = classic(Tier::Veteran);
    let mut pings = Vec::new();
    for _ in 0..90 {
        step(&mut w, &mut bots, &mut pings);
    }
    let tasks = |bots: &Bots| (1..10).filter(|p| bots.describe(PlayerId(*p)).unwrap().contains("Some(Lane")).count();
    let before = tasks(&bots);
    assert!(before >= 6, "{before} lane");
    let now = mftr_sim::SimTime::end_of(w.tick());
    let mid = w.map().size * 0.5;
    let base = w.map().clone();
    w.set_fixtures(vec![Fixture {
        id: 1,
        owner: UnitId(1),
        team: Team::Blue,
        a: mid,
        b: mid + Vec2::new(300.0, 0.0),
        radius: 45.0,
        from: now,
        until: now.plus(mftr_sim::SimDuration::from_millis(500)),
        slot: 1,
        cast_seq: 1,
        kind: FixtureKind::Wall { stops_shots: false },
    }]);
    let mut raised = false;
    for _ in 0..30 {
        step(&mut w, &mut bots, &mut pings);
        raised |= !std::sync::Arc::ptr_eq(w.map(), &base);
        assert_eq!(tasks(&bots), before, "they forgot what they were doing");
    }
    assert!(raised, "the wall stood");
}

/// 17 §7.1: a bot that thinks again in the middle of a swing at a minion lets it land. Melee wind
/// up slowest: before this they walked off from most of their last hits.
#[test]
fn bots_see_their_swings_through() {
    let (mut w, mut bots, human) = classic(Tier::Veteran);
    let mut pings = Vec::new();
    let mut under_way: Vec<(UnitId, UnitId, mftr_sim::SimTime)> = Vec::new();
    let (mut swings, mut dropped) = (0, 0);
    for _ in 0..(170 * 30) {
        step(&mut w, &mut bots, &mut pings);
        let now = mftr_sim::SimTime::end_of(w.tick());
        under_way.retain(|&(id, target, fire_at)| {
            let me = w.unit(id).unwrap();
            if me.state.attack.is_some_and(|a| a.fire_at == fire_at) {
                return true;
            }
            // Walked off (or stopped) with the minion still standing there.
            let left = matches!(me.state.order, mftr_sim::Order::MoveTo(_) | mftr_sim::Order::Idle);
            let stands = w.unit(target).is_some_and(|m| m.state.alive());
            dropped += (fire_at > now && left && stands && me.state.alive()) as u32;
            false
        });
        for u in w.units().iter().filter(|u| u.kind == mftr_sim::UnitKind::Champion && u.id != human) {
            let melee = u.attack.is_some_and(|s| s.range < 300.0);
            if let Some(a) = u.state.attack.filter(|_| melee)
                && w.unit(a.target).is_some_and(|m| m.kind == mftr_sim::UnitKind::Minion)
                && !under_way.iter().any(|x| x.0 == u.id && x.2 == a.fire_at)
            {
                under_way.push((u.id, a.target, a.fire_at));
                swings += 1;
            }
        }
    }
    assert!(swings >= 15, "too few swings to tell: {swings}");
    assert!(dropped * 10 <= swings, "walked off from {dropped} of {swings} swings at minions");
}

/// 17 §19: a spell that gains nothing by going now waits for the swing it would break off. Rook's
/// kit tempts him most: his blows come on one button, one after the other.
#[test]
fn spells_wait_for_the_swing_they_would_break_off() {
    use mftr_sim::{SimTime, UnitKind};
    let mut w = World::new(3);
    w.set_map(MapId::Bridge.shared());
    w.set_rules(Rules::ARAM);
    w.start_match();
    let mut bots = Bots::new(3);
    let mut ids = Vec::new();
    for (i, c) in [ChampionId::Rook, ChampionId::Bastion, ChampionId::Ember, ChampionId::Marrow].iter().enumerate() {
        for team in [Team::Blue, Team::Red] {
            let player = PlayerId(ids.len() as u8);
            ids.push((w.spawn_champion(player, team, *c, w.map().layout.champion_spawn[team as usize]), i == 0));
            bots.add(player, Tier::Veteran);
        }
    }
    let mut pings = Vec::new();
    let mut winding: Vec<Option<SimTime>> = vec![None; ids.len()];
    // Everybody's, and Rook's: swings begun at champions, and those a spell broke off.
    let (mut swings, mut broken) = ([0u32; 2], [0u32; 2]);
    for _ in 0..(9 * 60 * 30) {
        let events = step(&mut w, &mut bots, &mut pings);
        for (i, (id, rook)) in ids.iter().enumerate() {
            let me = w.unit(*id).unwrap();
            let at_champion = |t: UnitId| w.unit(t).is_some_and(|t| t.kind == UnitKind::Champion);
            let now = me.state.attack.filter(|a| at_champion(a.target)).map(|a| a.fire_at);
            if let Some(fire_at) = winding[i].filter(|f| now != Some(*f)) {
                let cast = events
                    .iter()
                    .any(|e| matches!(e, SimEvent::CastStarted { unit, at, .. } if unit == id && *at < fire_at));
                broken[0] += cast as u32;
                broken[1] += (cast && *rook) as u32;
            }
            if now.is_some() && now != winding[i] {
                swings[0] += 1;
                swings[1] += *rook as u32;
            }
            winding[i] = now;
        }
    }
    assert!(swings[0] > 200 && swings[1] > 40, "too few swings to tell: {swings:?}");
    assert!(broken[0] * 100 <= swings[0] * 7, "spells broke off {} of {} swings", broken[0], swings[0]);
    assert!(broken[1] * 100 <= swings[1] * 15, "Rook's spells broke off {} of his {} swings", broken[1], swings[1]);
}
