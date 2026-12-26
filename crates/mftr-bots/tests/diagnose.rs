//! Diagnostics for tuning (run with `--ignored --nocapture`): small scenes with bots, measured.

use mftr_bots::{Bots, Tier};
use mftr_sim::map::MapId;
use mftr_sim::vision::Vision;
use mftr_sim::world::{PlayerId, Rules, World};
use mftr_sim::{ChampionId, SimEvent, Team, Tick, UnitId, UnitKind};

fn step(w: &mut World, bots: &mut Bots) -> Vec<SimEvent> {
    let k = Tick(w.tick().0 + 1);
    let cmds = bots.think(w, k);
    w.step(&cmds);
    let events = w.take_events();
    let visions = [Vision::of(w, Team::Blue), Vision::of(w, Team::Red)];
    for (i, team) in [Team::Blue, Team::Red].into_iter().enumerate() {
        let map = w.map().clone();
        let hidden: Vec<_> =
            w.units().iter().filter(|u| u.team != team && !visions[i].sees_unit(&map, u)).map(|u| u.id).collect();
        w.set_hidden(team, hidden);
    }
    bots.observe(w, &events, &visions);
    bots.take_pings();
    events
}

/// Per champion: last hits, and enemy minions that died within 900 u of it.
fn lane(champions: &[(ChampionId, Team, Tier)], minutes: u32, trace: Option<usize>) {
    let mut w = World::new(5);
    w.set_map(MapId::Crossroads.shared());
    w.set_rules(Rules::CLASSIC);
    w.start_match();
    let mut bots = Bots::new(3);
    let mut ids = Vec::new();
    for (i, (c, team, tier)) in champions.iter().enumerate() {
        let home = w.map().layout.champion_spawn[*team as usize];
        ids.push(w.spawn_champion(PlayerId(i as u8), *team, *c, home));
        bots.add(PlayerId(i as u8), *tier);
    }
    let mut near = vec![0u32; ids.len()];
    for _ in 0..(minutes * 60 * 30) {
        let events = step(&mut w, &mut bots);
        for e in &events {
            let SimEvent::Died { unit, killer, .. } = e else { continue };
            let Some(u) = w.unit(*unit) else { continue };
            if u.kind != UnitKind::Minion {
                continue;
            }
            for (i, id) in ids.iter().enumerate() {
                let me = w.unit(*id).unwrap();
                if me.team == u.team || !me.state.alive() || me.state.pos.distance(u.state.pos) > 900.0 {
                    continue;
                }
                near[i] += 1;
                if trace == Some(i) && *killer != *id {
                    let k = w.unit(*killer).map(|k| (k.kind, k.attack.map(|a| a.range)));
                    println!(
                        "{:>5} missed: killed by {k:?}; {:.0} away, order {:?}, winding up {:?}, ready in {:.2}s, hp {:.0}, {}",
                        w.tick().0,
                        me.state.pos.distance(u.state.pos),
                        me.state.order,
                        me.state.attack.map(|a| a.target == *unit),
                        me.state.attack_ready_at.secs_since(mftr_sim::SimTime::end_of(w.tick())),
                        me.state.health,
                        bots.describe(PlayerId(i as u8)).unwrap_or_default()
                    );
                }
            }
        }
    }
    let stats = bots.stats();
    for (i, id) in ids.iter().enumerate() {
        let u = w.unit(*id).unwrap();
        let s = stats.iter().find(|(p, _)| p.0 as usize == i).map(|(_, s)| *s).unwrap_or_default();
        println!(
            "{:?} {:?} ({}): {} CS of {} near, level {}, {}/{}/{} K/D/A, {} orders, modes {:?}",
            u.champion.unwrap(),
            u.team,
            champions[i].2.name(),
            u.state.progress.cs,
            near[i],
            u.state.progress.level,
            u.state.progress.kills,
            u.state.progress.deaths,
            u.state.progress.assists,
            s.orders,
            s.mode_ticks
        );
    }
    let _: Vec<UnitId> = ids;
}

/// One bot alone in its lane.
#[test]
#[ignore]
fn last_hits_alone_in_lane() {
    for (champion, tier) in
        [(ChampionId::Vesper, Tier::Veteran), (ChampionId::Ember, Tier::Elite), (ChampionId::Rook, Tier::Nightmare)]
    {
        lane(&[(champion, Team::Blue, tier)], 8, None);
    }
}

/// Two mid laners against each other.
#[test]
#[ignore]
fn mid_duel() {
    let trace = std::env::var("TRACE").ok().map(|v| v.parse().unwrap_or(0));
    for tier in std::env::var("TIERS").map_or(vec![Tier::Recruit, Tier::Veteran, Tier::Elite, Tier::Nightmare], |t| {
        t.split(",").map(|n| Tier::by_name(n).unwrap()).collect()
    }) {
        lane(&[(ChampionId::Ember, Team::Blue, tier), (ChampionId::Quill, Team::Red, tier)], 8, trace);
    }
}

/// Teamfights in the open: what the fight model predicts against what happens.
#[test]
#[ignore]
fn teamfight_calibration() {
    use mftr_bots::fight::{self, Side};
    let comps: [[ChampionId; 5]; 2] = [
        [ChampionId::Ember, ChampionId::Bastion, ChampionId::Lumen, ChampionId::Quill, ChampionId::Marrow],
        [ChampionId::Vesper, ChampionId::Rook, ChampionId::Shade, ChampionId::Cairn, ChampionId::Wren],
    ];
    for level in [3u8, 9, 15] {
        for tier in [Tier::Legacy, Tier::Nightmare] {
            for swap in [false, true] {
                let mut w = World::new(9);
                w.set_map(MapId::Open.shared());
                w.set_rules(Rules::ARAM);
                let mut bots = Bots::new(1);
                let mut ids = Vec::new();
                for i in 0..10u8 {
                    let team = if i % 2 == 0 { Team::Blue } else { Team::Red };
                    let side = (i % 2 == 0) == !swap;
                    let c = comps[if side { 0 } else { 1 }][i as usize / 2];
                    let x = if team == Team::Blue { 1400.0 } else { 2600.0 };
                    let pos = mftr_sim::Vec2::new(x, 1200.0 + (i / 2) as f32 * 400.0);
                    let id = w.spawn_champion(PlayerId(i), team, c, pos);
                    let u = w.unit_mut(id).unwrap();
                    let p = &mut u.state.progress;
                    p.level = level;
                    p.points = 0;
                    p.ranks = [
                        mftr_sim::champion::max_rank(0, level),
                        mftr_sim::champion::max_rank(1, level)
                            .min(level.saturating_sub(mftr_sim::champion::max_rank(0, level))),
                        1,
                        mftr_sim::champion::max_rank(3, level),
                    ];
                    // Items worth what a champion has by then.
                    let budget = (level as f32 - 3.0) * 900.0;
                    let mut spent = 0.0;
                    let mut slot = 0;
                    for &it in mftr_sim::items::build_path(c) {
                        let cost = mftr_sim::items::item(it).unwrap().cost;
                        if spent + cost > budget || slot >= 6 {
                            break;
                        }
                        if mftr_sim::items::item(it).unwrap().recipe.is_empty() {
                            p.items[slot] = it;
                            slot += 1;
                            spent += cost;
                        }
                    }
                    u.refresh_stats();
                    u.state.health = u.stats.max_health;
                    ids.push(id);
                    bots.add(PlayerId(i), tier);
                }
                let now = mftr_sim::SimTime::end_of(w.tick());
                let (mut a, mut b) = (Side::default(), Side::default());
                for id in &ids {
                    let u = w.unit(*id).unwrap();
                    let side = if u.team == Team::Blue { &mut a } else { &mut b };
                    side.add(&fight::power(u, now, true, |_| true), 1.0);
                }
                let predicted = fight::outcome(&a, &b);
                for _ in 0..(40 * 30) {
                    step(&mut w, &mut bots);
                    let alive = |t: Team| {
                        ids.iter().filter(|id| w.unit(**id).is_some_and(|u| u.team == t && u.state.alive())).count()
                    };
                    if alive(Team::Blue) == 0 || alive(Team::Red) == 0 {
                        break;
                    }
                }
                let hp = |t: Team| -> f32 {
                    ids.iter()
                        .filter_map(|id| w.unit(*id))
                        .filter(|u| u.team == t && u.state.alive())
                        .map(|u| u.state.health / u.stats.max_health)
                        .sum()
                };
                let alive = |t: Team| {
                    ids.iter().filter(|id| w.unit(**id).is_some_and(|u| u.team == t && u.state.alive())).count()
                };
                println!(
                    "level {level:>2} {:<9} blue={}: predicted {predicted:+.2}; after {:>4.1} s blue {} alive ({:.1} hp), red {} alive ({:.1} hp)",
                    tier.name(),
                    if swap { "melee" } else { "mages" },
                    w.tick().0 as f32 / 30.0,
                    alive(Team::Blue),
                    hp(Team::Blue),
                    alive(Team::Red),
                    hp(Team::Red)
                );
            }
        }
    }
}

/// What building a map's knowledge costs, and each travel field.
#[test]
#[ignore]
fn knowledge_cost() {
    for id in [MapId::Crossroads, MapId::Bridge, MapId::HordeBridge] {
        let map = id.shared();
        let t = std::time::Instant::now();
        let k = mftr_bots::knowledge::Knowledge::of(&map);
        let built = t.elapsed();
        let t = std::time::Instant::now();
        k.prepare();
        println!("{id:?}: built in {built:?}, all fields in {:?} ({} keys)", t.elapsed(), k.key_count());
    }
}

/// A jungler alone on the map: how its clear goes.
#[test]
#[ignore]
fn jungler_alone() {
    for (c, tier) in
        [(ChampionId::Shade, Tier::Elite), (ChampionId::Rook, Tier::Veteran), (ChampionId::Marrow, Tier::Elite)]
    {
        let mut w = World::new(5);
        w.set_map(MapId::Crossroads.shared());
        w.set_rules(Rules::CLASSIC);
        w.start_match();
        let home = w.map().layout.champion_spawn[0];
        let me = w.spawn_champion(PlayerId(0), Team::Blue, c, home);
        let mut bots = Bots::new(3);
        bots.add(PlayerId(0), tier);
        let mut monsters = 0;
        let mut deaths = 0;
        let mut first_clear = None;
        for t in 0..(10 * 60 * 30) {
            let events = step(&mut w, &mut bots);
            for e in &events {
                if let SimEvent::Died { unit, killer, .. } = e {
                    if *killer == me && w.unit(*unit).is_some_and(|u| u.kind == UnitKind::Monster) {
                        monsters += 1;
                        if monsters == 1 {
                            first_clear = Some(t / 30);
                        }
                    }
                    if *unit == me {
                        deaths += 1;
                    }
                }
            }
            if std::env::var("TRACE").is_ok() && t % (15 * 30) == 0 {
                let u = w.unit(me).unwrap();
                println!(
                    "  {:>3} s: lvl {} hp {:.0}/{:.0} gold {:.0} at ({:.0},{:.0}) {}",
                    t / 30,
                    u.state.progress.level,
                    u.state.health,
                    u.stats.max_health,
                    u.state.progress.gold,
                    u.state.pos.x,
                    u.state.pos.y,
                    bots.describe(PlayerId(0)).unwrap_or_default()
                );
            }
        }
        let u = w.unit(me).unwrap();
        println!(
            "{c:?} ({}): 10 min: level {}, {monsters} monsters (first at {first_clear:?} s), {deaths} deaths, gold+items {:.0}, modes {:?}",
            tier.name(),
            u.state.progress.level,
            u.state.progress.gold,
            bots.stats()[0].1.mode_ticks
        );
    }
}

/// How often each tier dodges a line skillshot (Ember's Lance from 1,050 u, aimed where the bot
/// stands) and a delayed area (her Bloom, from 850 u), with nothing else going on.
#[test]
#[ignore]
fn dodging_by_tier() {
    use mftr_sim::{Command, CommandKind, QPoint, SubTick};
    for tier in [Tier::Recruit, Tier::Veteran, Tier::Elite, Tier::Nightmare] {
        for slot in [0u8, 1] {
            let mut w = World::new(9);
            w.set_map(MapId::Open.shared());
            w.set_rules(Rules::ARAM);
            let shooter =
                w.spawn_champion(PlayerId(1), Team::Red, ChampionId::Ember, mftr_sim::Vec2::new(1000.0, 2000.0));
            let range = if slot == 0 { 1050.0 } else { 850.0 };
            let target = w.spawn_champion(
                PlayerId(0),
                Team::Blue,
                ChampionId::Vesper,
                mftr_sim::Vec2::new(1000.0 + range, 2000.0),
            );
            w.unit_mut(shooter).unwrap().state.progress.ranks = [1, 1, 1, 0];
            let mut bots = Bots::new(4);
            bots.add(PlayerId(0), tier);
            let (mut casts, mut hits, mut seq) = (0, 0, 0u32);
            // A shot every 10 s: off cooldown for both (Lance 4 s, Bloom 9 s).
            let period = 300;
            for t in 0..(180 * 30u32) {
                let k = Tick(w.tick().0 + 1);
                let mut cmds = bots.think(&w, k);
                // Keep the scene still: both whole, the target put back in place before each shot.
                for (id, pos) in [
                    (shooter, mftr_sim::Vec2::new(1000.0, 2000.0)),
                    (target, mftr_sim::Vec2::new(1000.0 + range, 2000.0)),
                ] {
                    let u = w.unit_mut(id).unwrap();
                    u.state.health = u.stats.max_health;
                    if t % period == 0 {
                        u.state.pos = pos;
                    }
                }
                if t % period == 10 {
                    let at = w.unit(target).unwrap().state.pos;
                    if std::env::var("TRACE").is_ok() && t < 400 {
                        println!(
                            "  shot at t={t}: target {:.0} away, mode {}",
                            at.distance(w.unit(shooter).unwrap().state.pos),
                            bots.describe(PlayerId(0)).unwrap_or_default()
                        );
                    }
                    seq += 1;
                    cmds.push(Command {
                        player: PlayerId(1),
                        seq,
                        tick: k,
                        sub: SubTick::START,
                        kind: CommandKind::Cast { slot, target: QPoint::from_vec2(at) },
                    });
                    casts += 1;
                }
                // The bot only moves and attacks here (an attack order holds, as in a game, so
                // it doesn't spend the bot's order budget again and again): drop its casts.
                cmds.retain(|c| {
                    c.player != PlayerId(0) || matches!(c.kind, CommandKind::MoveTo(_) | CommandKind::Attack(_))
                });
                w.step(&cmds);
                let events = w.take_events();
                for e in &events {
                    if let SimEvent::Damage { source, target: hit, .. } = e
                        && *source == shooter
                        && *hit == target
                    {
                        hits += 1;
                    }
                }
                let visions = [Vision::of(&w, Team::Blue), Vision::of(&w, Team::Red)];
                bots.observe(&w, &events, &visions);
            }
            println!(
                "{:<9} {}: {hits} hits of {casts} ({:.0}% dodged)",
                tier.name(),
                if slot == 0 { "Lance (line)" } else { "Bloom (area)" },
                100.0 * (1.0 - hits as f32 / casts.max(1) as f32)
            );
        }
    }
}

/// Where a champion's time near enemy champions goes in five against five on The Bridge, and what
/// comes of it: how long it has one in its reach, how long it's held, and its swings.
#[test]
#[ignore]
fn time_in_a_fight() {
    use mftr_sim::{Order, SimTime};
    use std::collections::BTreeMap;
    let mut sum: BTreeMap<String, [f64; 16]> = BTreeMap::new();
    let games: u64 = std::env::var("GAMES").ok().and_then(|v| v.parse().ok()).unwrap_or(10);
    for seed in 0..games {
        let mut all = ChampionId::ALL.to_vec();
        let mut rng = mftr_sim::rng::Pcg32::new(seed ^ 0x51, 1);
        for i in (1..all.len()).rev() {
            all.swap(i, rng.next_u32() as usize % (i + 1));
        }
        let mut w = World::new(seed);
        w.set_map(MapId::Bridge.shared());
        w.set_rules(Rules::ARAM);
        w.start_match();
        let mut bots = Bots::new(seed);
        let mut ids = Vec::new();
        for (i, c) in all.iter().enumerate() {
            let team = if i % 2 == 0 { Team::Blue } else { Team::Red };
            ids.push(w.spawn_champion(PlayerId(i as u8), team, *c, w.map().layout.champion_spawn[team as usize]));
            bots.add(PlayerId(i as u8), Tier::Veteran);
        }
        let mut swinging = vec![false; ids.len()];
        for _ in 0..(14 * 60 * 30) {
            let events = step(&mut w, &mut bots);
            let now = SimTime::end_of(w.tick());
            for (i, id) in ids.iter().enumerate() {
                let me = w.unit(*id).unwrap();
                let s = sum.entry(format!("{:?}", me.champion.unwrap())).or_default();
                let st = &me.state;
                if !st.alive() {
                    s[0] += 1.0;
                    continue;
                }
                let foes: Vec<_> = w
                    .units()
                    .iter()
                    .filter(|e| e.kind == UnitKind::Champion && e.team != me.team && e.state.alive())
                    .map(|e| (e.state.pos.distance(st.pos) - e.gameplay_radius, e.id))
                    .collect();
                let nearest = foes.iter().map(|f| f.0).fold(9999.0, f32::min);
                if nearest > 900.0 {
                    continue;
                }
                s[1] += 1.0;
                let in_reach = nearest <= me.attack.unwrap().range;
                s[2] += in_reach as u8 as f64;
                s[3] += (st.stunned_until > now) as u8 as f64;
                s[4] += (st.slowed_until > now) as u8 as f64;
                let chasing = matches!(st.order, Order::Attack(t) if foes.iter().any(|f| f.1 == t));
                s[5] += (chasing && !in_reach) as u8 as f64;
                s[6] += (in_reach && !chasing) as u8 as f64;
                let on_champion = st.attack.is_some_and(|a| foes.iter().any(|f| f.1 == a.target));
                s[7] += (on_champion && !swinging[i]) as u8 as f64;
                swinging[i] = on_champion;
            }
            for e in &events {
                let SimEvent::Damage { source, target, amount, .. } = e else { continue };
                let Some(t) = w.unit(*target).filter(|t| t.kind == UnitKind::Champion) else { continue };
                let name = format!("{:?}", t.champion.unwrap());
                let from = w.unit(*source).map(|u| u.kind);
                let k = match from {
                    Some(UnitKind::Champion) => 8,
                    Some(UnitKind::Turret) => 9,
                    _ => 10,
                };
                sum.entry(name).or_default()[k] += *amount as f64;
                if k == 8 {
                    // Who was there: allies and enemies about them, weighted by the damage.
                    let about = |same: bool| {
                        w.units()
                            .iter()
                            .filter(|u| u.kind == UnitKind::Champion && u.id != t.id && (u.team == t.team) == same)
                            .filter(|u| u.state.alive() && u.state.pos.distance(t.state.pos) < 800.0)
                            .count() as f64
                    };
                    let s = sum.entry(format!("{:?}", t.champion.unwrap())).or_default();
                    s[12] += about(true) * *amount as f64;
                    s[13] += about(false) * *amount as f64;
                    let name = format!("{:?}", w.unit(*source).unwrap().champion.unwrap());
                    sum.entry(name).or_default()[11] += *amount as f64;
                }
            }
        }
    }
    println!("near = seconds with an enemy champion within 900 u; shares of that time; a minute near:");
    for (c, s) in &sum {
        let m = s[1] / 1800.0;
        println!(
            "{c:8} dead {:4.0} s  near {:4.0} s | in reach {:2.0}%  stunned {:2.0}%  slowed {:2.0}%  chasing {:2.0}%  in reach, not attacking {:2.0}% | swings {:4.1}  deals {:5.0}  takes: champions {:5.0} turrets {:4.0} minions {:4.0} | hurt with {:.1} allies and {:.1} enemies about",
            s[0] / 30.0 / games as f64,
            s[1] / 30.0 / games as f64,
            100.0 * s[2] / s[1],
            100.0 * s[3] / s[1],
            100.0 * s[4] / s[1],
            100.0 * s[5] / s[1],
            100.0 * s[6] / s[1],
            s[7] / m,
            s[11] / m,
            s[8] / m,
            s[9] / m,
            s[10] / m,
            s[12] / s[8],
            s[13] / s[8]
        );
    }
}

/// What becomes of the swings bots begin at champions (17 §19), and how their spells land:
/// `GAMES=20 [MFTR_BOTS_OFF=swing_casts] cargo test --release -p mftr-bots --test diagnose swings_and_casts -- --ignored --nocapture`.
#[test]
#[ignore]
fn swings_and_casts() {
    use mftr_bots::kit;
    use mftr_sim::SimTime;
    use mftr_sim::world::DamageOrigin;
    use std::collections::BTreeMap;
    const WHY: [&str; 6] = ["getting out", "interrupts", "kills", "recast", "support", "nothing"];
    #[derive(Default, Clone)]
    struct Row {
        near: f64,
        swings: f64,
        landed: f64,
        walked: f64,
        cast: [f64; 6],
        spells: f64,
        spells_hit: f64,
        cc: f64,
        cc_hit: f64,
        beats: f64,
        beats_kept: f64,
        by_attack: f64,
        by_spell: f64,
        kills: f64,
        deaths: f64,
    }
    let games: u64 = std::env::var("GAMES").ok().and_then(|v| v.parse().ok()).unwrap_or(10);
    let from: u64 = std::env::var("SEED").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
    let classic = std::env::var("CLASSIC").is_ok();
    let tier = std::env::var("TIER").ok().and_then(|t| Tier::by_name(&t)).unwrap_or(Tier::Veteran);
    let mut rows: BTreeMap<String, Row> = BTreeMap::new();
    // Spells that broke a swing off, that came right after one, and the rest: cast, hit.
    let mut by = [(0.0f64, 0.0f64); 3];
    for seed in from..from + games {
        let mut all = ChampionId::ALL.to_vec();
        let mut rng = mftr_sim::rng::Pcg32::new(seed ^ 0x51, 1);
        for i in (1..all.len()).rev() {
            all.swap(i, rng.next_u32() as usize % (i + 1));
        }
        let mut w = World::new(seed);
        w.set_map(if classic { MapId::Crossroads } else { MapId::Bridge }.shared());
        w.set_rules(if classic { Rules::CLASSIC } else { Rules::ARAM });
        w.start_match();
        let mut bots = Bots::new(seed);
        let mut ids = Vec::new();
        for (i, c) in all.iter().take(10).enumerate() {
            let team = if i % 2 == 0 { Team::Blue } else { Team::Red };
            ids.push(w.spawn_champion(PlayerId(i as u8), team, *c, w.map().layout.champion_spawn[team as usize]));
            bots.add(PlayerId(i as u8), tier);
        }
        let champion = |w: &World, id: UnitId| w.unit(id).is_some_and(|u| u.kind == UnitKind::Champion);
        let mut swing: Vec<Option<(UnitId, SimTime)>> = vec![None; ids.len()];
        // Spells on their way: who, which, when, whether it holds.
        let mut flying: Vec<(usize, u8, SimTime, bool, usize)> = Vec::new();
        let mut landed_at = vec![SimTime(0); ids.len()];
        for _ in 0..(14 * 60 * 30) {
            // As they stood when the casts were ordered.
            let before: Vec<_> = ids.iter().map(|id| w.unit(*id).unwrap().clone()).collect();
            let modes: Vec<_> = (0..ids.len()).map(|i| bots.describe(PlayerId(i as u8)).unwrap_or_default()).collect();
            let events = step(&mut w, &mut bots);
            let now = SimTime::end_of(w.tick());
            let name = |i: usize| format!("{:?}", all[i]);
            for (i, me) in before.iter().enumerate() {
                let near = before
                    .iter()
                    .any(|e| e.team != me.team && e.state.alive() && e.state.pos.distance(me.state.pos) < 900.0);
                rows.entry(name(i)).or_default().near += (near && me.state.alive()) as u8 as f64;
            }
            let mut threw = vec![false; ids.len()];
            for e in &events {
                match *e {
                    SimEvent::CastStarted { unit, slot, at, variant, .. } => {
                        let Some(i) = ids.iter().position(|id| *id == unit) else { continue };
                        let me = &before[i];
                        let Some(ab) = me.ability_at(slot, variant) else { continue };
                        let u = kit::use_of(&ab);
                        let row = rows.entry(name(i)).or_default();
                        let k = &me.state.kit;
                        if let Some(r) = me.ability(slot).map(|a| a.recast).filter(|r| r.has_beat())
                            && k.stage_at(slot, at) > 0
                        {
                            let last = k.stage_from[slot as usize].0 - r.gap.0;
                            row.beats += 1.0;
                            let on = last + r.beat_from.0 <= at.0 && at.0 <= last + r.beat_to.0;
                            row.beats_kept += on as u8 as f64;
                        }
                        let reach = kit::reach(&ab) + 100.0;
                        let close = before
                            .iter()
                            .any(|e| e.team != me.team && e.targetable() && e.state.pos.distance(me.state.pos) < reach);
                        if u.damage && slot < 4 && close {
                            row.spells += 1.0;
                            row.cc += u.hard_cc as u8 as f64;
                            let how = if swing[i].is_some_and(|s| s.1 > at) {
                                0
                            } else if at.0 >= landed_at[i].0 && at.0 < landed_at[i].0 + 400 {
                                1
                            } else {
                                2
                            };
                            by[how].0 += 1.0;
                            flying.push((i, slot, at, u.hard_cc, how));
                        }
                        let Some((target, fire_at)) = swing[i] else { continue };
                        if fire_at <= at || w.unit(ids[i]).unwrap().state.attack.is_some_and(|a| a.fire_at == fire_at) {
                            continue;
                        }
                        threw[i] = true;
                        let t = w.unit(target);
                        let (kind, raw) = kit::raw_damage(&ab, me, kit::rank(me, slot, true));
                        let why = if modes[i].contains("Retreat") {
                            0
                        } else if u.hard_cc && t.is_some_and(|t| t.state.cast.is_some()) {
                            1
                        } else if t.is_some_and(|t| u.damage && kit::mitigated(kind, raw, t) >= t.state.health) {
                            2
                        } else if me.state.kit.stage_at(slot, at) > 0 {
                            3
                        } else if !u.damage {
                            4
                        } else {
                            5
                        };
                        row.cast[why] += 1.0;
                    }
                    SimEvent::Damage { source, target, origin, amount, at, .. } if champion(&w, target) => {
                        let Some(i) = ids.iter().position(|id| *id == source) else { continue };
                        let row = rows.entry(name(i)).or_default();
                        match origin {
                            DamageOrigin::Attack => row.by_attack += amount as f64,
                            DamageOrigin::Ability(s) => {
                                row.by_spell += amount as f64;
                                if let Some(k) = flying
                                    .iter()
                                    .position(|f| f.0 == i && f.1 == s && f.2 <= at && at.secs_since(f.2) < 3.0)
                                {
                                    row.spells_hit += 1.0;
                                    row.cc_hit += flying[k].3 as u8 as f64;
                                    by[flying[k].4].1 += 1.0;
                                    flying.remove(k);
                                }
                            }
                            _ => {}
                        }
                    }
                    SimEvent::Died { unit, killer, .. } => {
                        if let Some(i) = ids.iter().position(|id| *id == unit) {
                            rows.entry(name(i)).or_default().deaths += 1.0;
                            if let Some(k) = ids.iter().position(|id| *id == killer) {
                                rows.entry(name(k)).or_default().kills += 1.0;
                            }
                        }
                    }
                    _ => {}
                }
            }
            flying.retain(|f| now.secs_since(f.2) < 3.0);
            for (i, id) in ids.iter().enumerate() {
                let me = w.unit(*id).unwrap();
                let is = me.state.attack.filter(|a| champion(&w, a.target)).map(|a| (a.target, a.fire_at));
                if let Some((_, fire_at)) = swing[i].filter(|s| is.is_none_or(|x| x.1 != s.1)) {
                    let row = rows.entry(name(i)).or_default();
                    if fire_at <= now && me.state.alive() && !threw[i] {
                        row.landed += 1.0;
                        landed_at[i] = fire_at;
                    } else if !threw[i] && matches!(me.state.order, mftr_sim::Order::MoveTo(_)) {
                        row.walked += 1.0;
                    }
                }
                if let Some(s) = is.filter(|s| swing[i].is_none_or(|x| x.1 != s.1)) {
                    rows.entry(name(i)).or_default().swings += 1.0;
                    let _ = s;
                }
                swing[i] = is;
            }
        }
    }
    for (what, (cast, hit)) in ["broke a swing off", "right after a swing", "others"].iter().zip(by) {
        println!("spells: {what:20} {cast:6.0}, hit {:.1}%", 100.0 * hit / cast);
    }
    let mut total = Row::default();
    for r in rows.values() {
        total.near += r.near;
        total.swings += r.swings;
        total.landed += r.landed;
        total.walked += r.walked;
        total.cast.iter_mut().zip(r.cast).for_each(|(t, x)| *t += x);
        total.spells += r.spells;
        total.spells_hit += r.spells_hit;
        total.cc += r.cc;
        total.cc_hit += r.cc_hit;
        total.beats += r.beats;
        total.beats_kept += r.beats_kept;
        total.by_attack += r.by_attack;
        total.by_spell += r.by_spell;
        total.kills += r.kills;
        total.deaths += r.deaths;
    }
    rows.insert("~all".into(), total);
    println!("shares of the swings begun at champions; then casts with one in reach; then a minute near champions");
    for (c, r) in &rows {
        let m = r.near / 1800.0;
        let p = |x: f64| 100.0 * x / r.swings;
        let why: Vec<_> = WHY.iter().zip(r.cast).map(|(w, x)| format!("{w} {:.1}", p(x))).collect();
        println!(
            "{c:8} {:6.0} swings: landed {:4.1}%  walked {:4.1}%  thrown away by a cast {:4.1}% ({}) | {:6.0} spells: hit {:4.1}%, hard cc {:4.1}% of {:.0}, on the beat {:.0}% of {:.0} | swings {:4.1}  spells {:4.1}  deals {:5.0} + {:5.0} | {:.0}/{:.0}",
            r.swings,
            p(r.landed),
            p(r.walked),
            p(r.cast.iter().sum()),
            why.join(", "),
            r.spells,
            100.0 * r.spells_hit / r.spells,
            100.0 * r.cc_hit / r.cc.max(1.0),
            r.cc,
            100.0 * r.beats_kept / r.beats.max(1.0),
            r.beats,
            r.landed / m,
            r.spells / m,
            r.by_attack / m,
            r.by_spell / m,
            r.kills,
            r.deaths,
        );
    }
}
