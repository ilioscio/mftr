//! Headless Netcode Lab (03 §14): one server and N scripted clients over link-conditioned
//! links, in deterministic virtual time. Same seed → same result, so it's usable in CI.

use crate::report::{ClickBot, DodgeBot, DuelBot, JumpMeter, KitBot, Summary};
use mftr_client::{ClientSession, Phase};
use mftr_net::conditioner::{LinkProfile, SimLink};
use mftr_net::msg::{ServerMessage, decode_server};
use mftr_server::{Scenario, ServerConfig, ServerCore};
use mftr_sim::Team;
use mftr_sim::world::CHAMPION_MOVE_SPEED;

#[derive(Clone, Debug)]
pub struct LabConfig {
    pub profile: LinkProfile,
    pub clients: usize,
    pub seconds: f64,
    pub seed: u64,
    pub fps: f64,
    /// Seconds of play before measuring, so control loops settle (a real match starts with
    /// time in the fountain). Measurement then runs for `seconds`.
    pub warmup: f64,
    pub scenario: Scenario,
    /// Client collision proxies and the minion bubble (03a §5); off = naive prediction.
    pub proxies: bool,
    /// Dodge-rig reaction time in seconds (scenario `dodge`).
    pub reaction: f64,
    /// Fault injection: force every client's input margin (validates the ghost-hit detector).
    pub margin_override: Option<f64>,
    /// Stress tests: every champion holds these augments (granted on the server, so the
    /// recording no longer re-simulates).
    pub augments: Option<[u8; mftr_sim::augments::SLOTS]>,
    /// The clients' champions in turn, each played by a `KitBot` (empty: the scenario's own).
    pub champions: &'static [mftr_sim::ChampionId],
    /// A custom map's text for the server to host (12 §4): clients download it.
    pub map: Option<std::sync::Arc<str>>,
}

enum Bot {
    Click(ClickBot),
    Dodge(DodgeBot),
    Duel(DuelBot),
    Kit(KitBot),
}

struct LabClient {
    session: ClientSession,
    up: SimLink,
    down: SimLink,
    bot: Bot,
    jumps: JumpMeter,
    /// Client clocks are deliberately offset from the server's, to exercise clock sync.
    clock_offset: f64,
    next_frame: f64,
    next_hello: f64,
}

pub struct LabResult {
    pub summary: Summary,
    pub server_hash: u64,
    pub server_ticks: u64,
    /// Fog audit (03 §10, slice 3 exit): units sent to a client its team could not see.
    pub fog_violations: u64,
    /// Unit-snapshots withheld by fog (sanity check that culling actually happens).
    pub fog_hidden: u64,
    /// Wall-clock cost of one server tick (simulation + snapshots), mean and max, in ms.
    pub tick_ms_mean: f64,
    pub tick_ms_max: f64,
    /// The largest snapshot packet, in bytes, and the most units kits had made at once.
    pub snapshot_max: usize,
    pub summons_max: usize,
    /// Champion-seconds spent as light inside a friend or in their hands.
    pub ridden: f64,
    /// Ultimates cast by somebody who stole them (25 §3.10).
    pub borrowed: u32,
    /// The server's recording of the session (M2 slice 5).
    pub replay: mftr_server::Replay,
    /// Wall polygons of each client's map and of the server's (a custom map downloaded and
    /// built the same).
    pub client_walls: Vec<usize>,
    pub server_walls: usize,
}

pub fn run(cfg: &LabConfig) -> LabResult {
    const STEP: f64 = 0.0005;
    let mut server = ServerCore::new(
        ServerConfig {
            seed: cfg.seed,
            scenario: cfg.scenario,
            record: true,
            map: cfg.map.clone(),
            ..Default::default()
        },
        0.0,
    );
    let mut clients: Vec<LabClient> = (0..cfg.clients)
        .map(|i| {
            let s = cfg.seed.wrapping_mul(1000) + i as u64;
            LabClient {
                session: {
                    let mut s = ClientSession::new();
                    s.set_collision_proxies(cfg.proxies);
                    s.set_margin_override(cfg.margin_override);
                    if !cfg.champions.is_empty() {
                        s.set_champion_request(Some(cfg.champions[i % cfg.champions.len()]));
                    }
                    s
                },
                up: SimLink::new(cfg.profile, s * 2 + 1),
                down: SimLink::new(cfg.profile, s * 2 + 2),
                bot: match cfg.scenario {
                    _ if !cfg.champions.is_empty() => Bot::Kit(KitBot::new(s)),
                    Scenario::DodgeRig => Bot::Dodge(DodgeBot::new(s, cfg.reaction)),
                    Scenario::Duel | Scenario::Aram | Scenario::Mayhem | Scenario::Hyper | Scenario::Classic => {
                        Bot::Duel(DuelBot::new(s, cfg.reaction))
                    }
                    _ => Bot::Click(ClickBot::new(s)),
                },
                jumps: JumpMeter::default(),
                clock_offset: 1000.0 + 37.0 * i as f64,
                next_frame: 0.001 * i as f64,
                next_hello: 0.0,
            }
        })
        .collect();

    let frame_dt = 1.0 / cfg.fps;
    let mut t = 0.0;
    let (mut fog_violations, mut fog_hidden) = (0u64, 0u64);
    let (mut tick_cost, mut tick_max, mut ticks_timed) = (0.0f64, 0.0f64, 0u64);
    let (mut snapshot_max, mut summons_max) = (0usize, 0usize);
    let mut ridden = 0u64;
    let (mut borrowed, mut spent) = (0u32, 0usize);
    let mut measuring = cfg.warmup <= 0.0;
    while t < cfg.warmup + cfg.seconds {
        if !measuring && t >= cfg.warmup {
            measuring = true;
            for c in clients.iter_mut() {
                c.session.stats = Default::default();
                c.jumps = JumpMeter::default();
            }
        }
        // Client → server.
        for (i, c) in clients.iter_mut().enumerate() {
            while let Some(p) = c.up.recv(t) {
                for (to, bytes) in server.handle_packet(i as u64, &p, t) {
                    debug_assert_eq!(to, i as u64);
                    c.down.send(bytes, t);
                }
            }
        }
        // Server tick.
        if t >= server.next_tick_due() {
            if let Some(held) = cfg.augments {
                let champions: Vec<_> =
                    server.world().units().iter().filter(|u| u.champion.is_some()).map(|u| u.id).collect();
                for id in champions {
                    let p = &mut server.world_mut().unit_mut(id).unwrap().state.progress;
                    (p.augments, p.drafted, p.offer) = (held, mftr_sim::augments::SLOTS as u8, [0; 3]);
                }
            }
            let started = std::time::Instant::now();
            let packets = server.step(t);
            let cost = started.elapsed().as_secs_f64() * 1e3;
            if measuring {
                tick_cost += cost;
                tick_max = tick_max.max(cost);
                ticks_timed += 1;
            }
            summons_max = summons_max.max(server.world().units().iter().filter(|u| u.summon.is_some()).count());
            let now = mftr_sim::SimTime::end_of(server.world().tick());
            ridden += server.world().units().iter().filter(|u| u.state.kit.riding(now)).count() as u64;
            let lent = server.world().units().iter().filter(|u| u.summon.is_none() && u.state.kit.spent).count();
            borrowed += lent.saturating_sub(spent) as u32;
            spent = lent;
            let mut allowed: [Option<std::collections::BTreeSet<mftr_sim::UnitId>>; 2] = [None, None];
            for (to, bytes) in &packets {
                let (Some(team), Ok((_, ServerMessage::Snapshot(_)))) = (server.team_of(*to), decode_server(bytes))
                else {
                    continue;
                };
                snapshot_max = snapshot_max.max(bytes.len());
                // Everything the client now knows about (deltas and coasting included) must be
                // visible to its team.
                let set = allowed[(team == Team::Red) as usize].get_or_insert_with(|| server.visible_to(team));
                let known = server.last_sent(*to);
                // (Behind a double's name stands another, 25 §4.7.)
                let masks = mftr_sim::mask::Masks::of(server.world().units());
                fog_violations += known.iter().filter(|id| !set.contains(&masks.real(team, **id))).count() as u64;
                fog_hidden += (server.world().units().len() - 1).saturating_sub(known.len()) as u64;
            }
            for (to, bytes) in packets {
                clients[to as usize].down.send(bytes, t);
            }
        }
        // Server → client, then client frames.
        for c in clients.iter_mut() {
            let local = t + c.clock_offset;
            while let Some(p) = c.down.recv(t) {
                c.session.handle_packet(&p, local);
            }
            if t < c.next_frame {
                continue;
            }
            c.next_frame += frame_dt;
            c.session.update(local);
            match c.session.phase() {
                Phase::Connecting | Phase::Lobby => {
                    if t >= c.next_hello {
                        let p = c.session.hello_packet(local);
                        c.up.send(p, t);
                        c.next_hello = t + 0.25;
                    }
                }
                Phase::Map => {
                    if t >= c.next_hello
                        && let Some(p) = c.session.map_request_packet()
                    {
                        c.up.send(p, t);
                        c.next_hello = t + 0.033;
                    }
                }
                Phase::Queues | Phase::Joining => {}
                Phase::Playing => {
                    match &mut c.bot {
                        Bot::Click(b) => b.act(&mut c.session, local, t),
                        Bot::Dodge(b) => b.act(&mut c.session, local, t),
                        Bot::Duel(b) => b.act(&mut c.session, local, t),
                        Bot::Kit(b) => b.act(&mut c.session, local, t),
                    };
                    if c.session.should_send(local) {
                        let p = c.session.input_packet(local);
                        c.up.send(p, t);
                    }
                    // Dashes, lunges, pulls and death legitimately move faster than walking.
                    let walking = c.session.own_state_now().is_some_and(|s| s.alive() && s.dash.is_none());
                    match c.session.own_render_position(local) {
                        Some(pos) if walking => {
                            c.jumps.observe(pos, c.session.visible_correction(), frame_dt, CHAMPION_MOVE_SPEED)
                        }
                        _ => c.jumps.skip(),
                    }
                }
            }
        }
        t += STEP;
    }

    let refs: Vec<(&ClientSession, &JumpMeter)> = clients.iter().map(|c| (&c.session, &c.jumps)).collect();
    LabResult {
        summary: Summary::from_sessions(cfg.profile.name, cfg.profile.latency * 2.0, cfg.seconds, &refs),
        server_hash: server.world().state_hash(),
        server_ticks: server.stats.ticks,
        fog_violations,
        fog_hidden,
        tick_ms_mean: tick_cost / ticks_timed.max(1) as f64,
        tick_ms_max: tick_max,
        snapshot_max,
        summons_max,
        ridden: ridden as f64 / mftr_sim::TICK_HZ as f64,
        borrowed,
        replay: server.game().replay(),
        client_walls: clients.iter().map(|c| c.session.map().walls.len()).collect(),
        server_walls: server.world().map().walls.len(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lab(profile: LinkProfile, seconds: f64) -> LabResult {
        lab_in(profile, seconds, Scenario::Empty, true)
    }

    fn lab_in(profile: LinkProfile, seconds: f64, scenario: Scenario, proxies: bool) -> LabResult {
        run(&LabConfig {
            champions: &[],
            profile,
            clients: 6,
            seconds,
            seed: 42,
            fps: 144.0,
            warmup: 10.0,
            scenario,
            proxies,
            reaction: 0.25,
            margin_override: None,
            augments: None,
            map: None,
        })
    }

    /// The wire numbers of custom champions belong to the process, which is one game or one server
    /// outside of tests: tests that bring rosters take turns.
    static ROSTER: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// Alone on a perfect link, prediction is exact with nothing to collide with. Among minions
    /// it can't be bit-exact: proxies come from 0.25 u-quantized positions and straight-line
    /// extrapolation, while minions slide and detour. Corrections must stay tiny, though.
    /// (With several champions, they can bump each other with a re-click inside the predicted tick.)
    #[test]
    fn perfect_link_predicts_exactly_or_nearly_when_alone() {
        let solo_perfect = |scenario| {
            run(&LabConfig {
                champions: &[],
                profile: LinkProfile::PERFECT,
                clients: 1,
                seconds: 60.0,
                seed: 42,
                fps: 144.0,
                warmup: 10.0,
                scenario,
                proxies: true,
                reaction: 0.25,
                margin_override: None,
                augments: None,
                map: None,
            })
            .summary
        };
        let empty = solo_perfect(Scenario::Empty);
        assert!(empty.commands > 100);
        assert_eq!(empty.mismatch_pct, 0.0, "{}", empty.row());
        let minions = solo_perfect(Scenario::MinionSandbox);
        assert!(minions.corr_max < 5.0 && minions.visible_mean < 0.05, "{}", minions.row());
    }

    #[test]
    fn deterministic_for_a_given_seed() {
        let a = lab(LinkProfile::ROUGH, 10.0);
        let b = lab(LinkProfile::ROUGH, 10.0);
        assert_eq!(a.server_hash, b.server_hash);
    }

    /// 03 §1 targets: mean visible own-champion correction < 5 u at 60 ms RTT and < 15 u at
    /// 120 ms / 20 ms jitter / 2% loss (the M0 exit profile), with ~99% of commands on time.
    #[test]
    fn typical_profile_meets_correction_target() {
        let r = lab(LinkProfile::TYPICAL, 120.0);
        assert!(r.summary.visible_mean < 5.0, "{}", r.summary.row());
        assert!(r.summary.late_pct < 1.0, "{}", r.summary.row());
        assert_eq!(r.summary.hard_resets, 0, "{}", r.summary.row());
    }

    #[test]
    fn rough_profile_meets_m0_correction_target() {
        let r = lab(LinkProfile::ROUGH, 120.0);
        assert!(r.summary.visible_mean < 15.0, "{}", r.summary.row());
        assert!(r.summary.late_pct < 1.5, "{}", r.summary.row());
        assert_eq!(r.summary.hard_resets, 0, "{}", r.summary.row());
    }

    fn solo(scenario: Scenario, proxies: bool) -> LabResult {
        run(&LabConfig {
            champions: &[],
            profile: LinkProfile::MID,
            clients: 1,
            seconds: 900.0,
            seed: 7,
            fps: 144.0,
            warmup: 10.0,
            scenario,
            proxies,
            reaction: 0.25,
            margin_override: None,
            augments: None,
            map: None,
        })
    }

    /// M1 slice 1 (08 roadmap): with collision proxies, minion block adds well under one
    /// > 15 u correction per player-minute at 80 ms, and clearly beats naive prediction.
    #[test]
    fn minion_block_is_predicted_with_proxies() {
        let baseline = solo(Scenario::Empty, true).summary;
        let naive = solo(Scenario::MinionSandbox, false).summary;
        let proxied = solo(Scenario::MinionSandbox, true).summary;
        let caused = proxied.corr_per_min_over_15 - baseline.corr_per_min_over_15;
        assert!(caused < 1.0, "minion-caused corrections {caused:.2}/min\n{}", proxied.row());
        assert!(proxied.visible_mean < 0.2, "{}", proxied.row());
        assert!(proxied.visible_mean < naive.visible_mean / 3.0, "proxies {} vs naive {}", proxied.row(), naive.row());
        assert!(proxied.jumps_per_min < naive.jumps_per_min, "proxies {} vs naive {}", proxied.row(), naive.row());
    }

    fn dodge_rig(profile: LinkProfile, reaction: f64, margin_override: Option<f64>) -> Summary {
        run(&LabConfig {
            champions: &[],
            profile,
            clients: 6,
            seconds: 600.0,
            seed: 11,
            fps: 144.0,
            warmup: 10.0,
            scenario: Scenario::DodgeRig,
            proxies: true,
            reaction,
            margin_override,
            augments: None,
            map: None,
        })
        .summary
    }

    /// M1 slice 2 exit (03 §1): ghost hits (shown as a dodge, hit on the server) stay below
    /// 0.5% of near-misses at 60 ms and 2% at 120 ms / 20 ms jitter / 2% loss.
    #[test]
    fn dodge_rig_meets_ghost_hit_targets() {
        for (profile, limit) in [(LinkProfile::TYPICAL, 0.005), (LinkProfile::ROUGH, 0.02)] {
            let s = dodge_rig(profile, 0.30, None);
            assert!(s.dodge.near_misses > 50, "too few near-misses to judge: {}", s.dodge_row());
            assert!(s.ghost_rate() < limit, "{}", s.dodge_row());
            // Phantom hits (shown hit, server miss) stay rare once interceptions by allies are
            // predicted and drawn as unconfirmed (03a §7).
            assert!((s.dodge.phantom_hits as f64) < 0.02 * s.dodge.near_misses as f64, "{}", s.dodge_row());
        }
    }

    /// M1 slice 3 exit: over a long run with walls, brush, minions and 10 wandering players,
    /// no client is ever sent a unit its team can't see, while plenty are withheld.
    #[test]
    fn fog_audit_never_leaks_hidden_units() {
        let r = run(&LabConfig {
            champions: &[],
            profile: LinkProfile::TYPICAL,
            clients: 10,
            seconds: 300.0,
            seed: 5,
            fps: 60.0,
            warmup: 5.0,
            scenario: Scenario::MinionSandbox,
            proxies: true,
            reaction: 0.25,
            margin_override: None,
            augments: None,
            map: None,
        });
        assert_eq!(r.fog_violations, 0);
        assert!(r.fog_hidden > 10_000, "fog should be hiding things: {}", r.fog_hidden);
    }

    /// The detector itself must work: with the input margin forced negative (nearly every
    /// command late), ghost hits must show up.
    #[test]
    fn ghost_hit_detector_fires_under_fault_injection() {
        let s = dodge_rig(LinkProfile::AWFUL, 0.40, Some(-0.06));
        assert!(s.dodge.ghost_hits > 0, "{}", s.dodge_row());
    }

    /// M1 slice 4 exit, "duel playable end to end": mage vs. marksman bots fight with their
    /// whole kits at 80 ms. Both sides deal damage, kill and die, respawn and keep fighting,
    /// while prediction stays within the 03 §1 correction target and skillshot dodges stay
    /// honest (ghost hits).
    #[test]
    fn duel_is_playable_end_to_end() {
        let r = run(&LabConfig {
            champions: &[],
            profile: LinkProfile::MID,
            clients: 2,
            // (Ember throws short jabs now: long enough for a fair count of near-misses.)
            seconds: 600.0,
            seed: 3,
            fps: 144.0,
            warmup: 5.0,
            scenario: Scenario::Duel,
            proxies: true,
            reaction: 0.25,
            margin_override: None,
            augments: None,
            map: None,
        });
        let s = &r.summary;
        assert_eq!(s.hard_resets, 0, "{}", s.row());
        assert!(s.visible_mean < 15.0, "{}", s.row());
        assert!(s.kills.iter().all(|k| *k >= 2), "both sides score kills: {:?}", s.kills);
        assert!(s.deaths.iter().all(|d| *d >= 2), "both sides die and respawn: {:?}", s.deaths);
        assert!(s.damage_dealt.iter().all(|d| *d > 2000.0), "{:?}", s.damage_dealt);
        assert_eq!(r.fog_violations, 0);
        assert!(s.dodge.near_misses >= 20, "the bots should be dodging skillshots: {}", s.dodge_row());
        assert!(s.ghost_rate() < 0.02, "{}", s.dodge_row());
        assert!((s.dodge.phantom_hits as f64) <= 0.03 * s.dodge.near_misses as f64, "{}", s.dodge_row());
    }

    /// Today's kits (25) at 80 ms: hammering on every ability, recasts, trades, forms and all,
    /// prediction stays within the same limits as walking about.
    #[test]
    fn todays_kits_are_predicted_at_80_ms() {
        use mftr_sim::ChampionId as C;
        const PAIRS: [[C; 2]; 5] = [
            [C::Shade, C::Rook],
            [C::Marrow, C::Ember],
            [C::Lumen, C::Wren],
            [C::Vesper, C::Quill],
            [C::Bastion, C::Cairn],
        ];
        for champions in &PAIRS {
            let r = run(&LabConfig {
                champions,
                profile: LinkProfile::MID,
                clients: 2,
                seconds: 180.0,
                seed: 9,
                fps: 60.0,
                warmup: 5.0,
                scenario: Scenario::Duel,
                proxies: true,
                reaction: 0.25,
                margin_override: None,
                augments: None,
                map: None,
            });
            let s = &r.summary;
            println!("{champions:?}\n{}", s.row());
            assert_eq!(s.hard_resets, 0, "{}", s.row());
            assert!(s.visible_mean < 1.0, "{}", s.row());
            assert!(s.corr_per_min_over_15 < 12.0, "{}", s.row());
            assert_eq!(r.fog_violations, 0);
        }
    }

    /// An anchor's kit at 80 ms, against those who dash, blink and pull the most: ground that holds
    /// and water that runs, set by the other side, reach a client before they matter to it.
    #[test]
    fn ground_somebody_else_holds_is_predicted_at_80_ms() {
        use mftr_sim::ChampionId as C;
        let _turn = ROSTER.lock().unwrap_or_else(|e| e.into_inner());
        let kedge = mftr_sim::limits::load_champion_file(include_str!("../../mftr-sim/tests/kedge.ron")).unwrap();
        for foe in [C::Vesper, C::Wren, C::Bastion, C::Rook] {
            let r = run(&LabConfig {
                champions: vec![kedge, foe].leak(),
                profile: LinkProfile::MID,
                clients: 2,
                seconds: 180.0,
                seed: 13,
                fps: 60.0,
                warmup: 5.0,
                scenario: Scenario::Duel,
                proxies: true,
                reaction: 0.25,
                margin_override: None,
                augments: None,
                map: None,
            });
            let s = &r.summary;
            println!("{foe:?}\n{}", s.row());
            assert_eq!(s.hard_resets, 0, "{foe:?} {}", s.row());
            assert!(s.visible_mean < 1.0, "{foe:?} {}", s.row());
            assert!(s.corr_per_min_over_15 < 12.0, "{foe:?} {}", s.row());
            assert_eq!(r.fog_violations, 0);
        }
    }

    /// Stolen Fire (25 §3.10) at 80 ms: Ember casts the ultimate of everyone there is, as his own.
    #[test]
    fn a_stolen_ultimate_is_predicted_at_80_ms() {
        use mftr_sim::ChampionId as C;
        const E: C = C::Ember;
        const PAIRS: [[C; 2]; 9] = [
            [E, C::Bastion],
            [E, C::Cairn],
            [E, C::Lumen],
            [E, C::Marrow],
            [E, C::Quill],
            [E, C::Rook],
            [E, C::Shade],
            [E, C::Vesper],
            [E, C::Wren],
        ];
        for champions in &PAIRS {
            let foe = champions[1];
            let r = run(&LabConfig {
                champions,
                profile: LinkProfile::MID,
                clients: 2,
                seconds: 150.0,
                seed: 5,
                fps: 60.0,
                warmup: 5.0,
                scenario: Scenario::Duel,
                proxies: true,
                reaction: 0.25,
                margin_override: None,
                augments: None,
                map: None,
            });
            let s = &r.summary;
            println!("{foe:?}: {} borrowed\n{}", r.borrowed, s.row());
            // (Nobody to call home in a duel.)
            assert!(r.borrowed > 0 || foe == C::Lumen, "never cast {foe:?}'s");
            assert_eq!(s.hard_resets, 0, "{foe:?} {}", s.row());
            assert!(s.visible_mean < 1.0, "{foe:?} {}", s.row());
            assert!(s.corr_per_min_over_15 < 12.0, "{foe:?} {}", s.row());
            assert_eq!(r.fog_violations, 0);
        }
    }

    /// Riding a friend, being called and being thrown (25 §3.9) at 80 ms: two a side, both ends
    /// of it are clients who predict themselves.
    #[test]
    fn riding_a_friend_is_predicted_at_80_ms() {
        use mftr_sim::ChampionId as C;
        let r = run(&LabConfig {
            champions: &[C::Lumen, C::Lumen, C::Rook, C::Ember],
            profile: LinkProfile::MID,
            clients: 4,
            seconds: 180.0,
            seed: 11,
            fps: 60.0,
            warmup: 5.0,
            scenario: Scenario::Duel,
            proxies: true,
            reaction: 0.25,
            margin_override: None,
            augments: None,
            map: None,
        });
        let s = &r.summary;
        println!("{}\nridden {:.0} s", s.row(), r.ridden);
        assert!(r.ridden > 30.0, "they hardly rode: {:.0} s", r.ridden);
        assert_eq!(s.hard_resets, 0, "{}", s.row());
        assert!(s.visible_mean < 2.0, "{}", s.row());
        assert_eq!(r.fog_violations, 0);
    }

    /// M3 slice 1: ARAM: Mayhem over a lossy link. Every client drafts augments with predicted
    /// picks, prediction stays stable, and the server's recording re-simulates exactly.
    #[test]
    fn mayhem_drafts_are_predicted_and_replayed() {
        let r = run(&LabConfig {
            champions: &[],
            profile: LinkProfile::MID,
            clients: 4,
            seconds: 90.0,
            seed: 4,
            fps: 60.0,
            warmup: 5.0,
            scenario: Scenario::Mayhem,
            proxies: true,
            reaction: 0.25,
            margin_override: None,
            augments: None,
            map: None,
        });
        let s = &r.summary;
        assert_eq!(s.hard_resets, 0, "{}", s.row());
        assert!(s.visible_mean < 15.0, "{}", s.row());
        let drafted: std::collections::BTreeSet<u8> = r
            .replay
            .entries
            .iter()
            .flat_map(|e| match e {
                mftr_server::ReplayEntry::Commands { commands, .. } => commands.clone(),
                _ => Vec::new(),
            })
            .filter(|c| matches!(c.kind, mftr_sim::CommandKind::PickAugment(_)))
            .map(|c| c.player.0)
            .collect();
        assert_eq!(drafted.len(), 4, "every client drafted: {drafted:?}");
        let check = r.replay.verify();
        assert_eq!(check.mismatch, None);
        assert_eq!(check.final_hash, r.server_hash);
    }

    /// M3 exit: ARAM: Mayhem under Hyper rules, every champion with Multishot, Echo and
    /// Broadside, ten clients over the MID link. Downstream stays within the 32 KB/s per client
    /// target and the server within its 3 ms tick budget, with no hard resets, no fog leaks,
    /// and dodges judged as the server judges them (a volley hits each champion once).
    #[test]
    fn hyper_multishot_stress_stays_within_budgets() {
        let r = run(&LabConfig {
            champions: &[],
            profile: LinkProfile::MID,
            clients: 10,
            seconds: 60.0,
            seed: 1,
            fps: 60.0,
            warmup: 5.0,
            scenario: Scenario::Hyper,
            proxies: true,
            reaction: 0.25,
            margin_override: None,
            augments: Some([24, 25, 26, 0]),
            map: None,
        });
        let s = &r.summary;
        assert_eq!(s.hard_resets, 0, "{}", s.row());
        assert_eq!(r.fog_violations, 0);
        assert!(s.dodge.enemy_missiles >= 600, "the stress happened: {}", s.dodge_row());
        assert!(s.down_kbps < 32.0, "{}", s.row());
        assert!(r.tick_ms_mean < 3.0, "tick {:.3} ms (max {:.3})", r.tick_ms_mean, r.tick_ms_max);
        assert!(s.ghost_rate() < 0.02, "{}", s.dodge_row());
        // Phantom hits (shown, not dealt) run near 4% here against 2% without Multishot: three
        // missiles per cast triple the chances that a proxy misses an interception.
        assert!((s.dodge.phantom_hits as f64) <= 0.06 * s.dodge.near_misses as f64, "{}", s.dodge_row());
    }

    /// The most units kits can make (25 §4.6): ten Marrows in waves on The Bridge, raising
    /// everything that dies. Traffic and tick time keep their budgets.
    #[test]
    fn ten_puppeteers_stay_within_budgets() {
        let lab = |champions| {
            run(&LabConfig {
                champions,
                profile: LinkProfile::MID,
                clients: 10,
                seconds: 150.0,
                seed: 3,
                fps: 60.0,
                warmup: 5.0,
                scenario: Scenario::Aram,
                proxies: true,
                reaction: 0.25,
                margin_override: None,
                augments: None,
                map: None,
            })
        };
        let r = lab(&[mftr_sim::ChampionId::Marrow]);
        let plain = lab(&[mftr_sim::ChampionId::Wren]);
        for r in [&r, &plain] {
            println!(
                "{}\nsummons {}  largest snapshot {} B  tick {:.3} ms (max {:.2})",
                r.summary.row(),
                r.summons_max,
                r.snapshot_max,
                r.tick_ms_mean,
                r.tick_ms_max
            );
        }
        assert!(r.summons_max >= 15, "the stage was full: {}", r.summons_max);
        assert_eq!(r.fog_violations, 0);
        assert!(r.summary.down_kbps < 32.0, "{}", r.summary.row());
        assert!(r.tick_ms_mean < 3.0, "tick {:.3} ms (max {:.3})", r.tick_ms_mean, r.tick_ms_max);
    }

    /// M2 slice 1: ARAM on The Bridge with 3v3 bots (waves, turrets, relics, fountains): stable
    /// prediction, nothing leaked through fog, and every bot both kills and dies.
    /// 12 §4: a server hosting a custom map: every client downloads its text over a lossy link,
    /// builds the same walls, and plays (no hard resets); the replay carries the map and
    /// re-simulates.
    #[test]
    fn a_custom_map_downloads_and_plays() {
        let text = mftr_sim::map::CROSSROADS_SPEC.replace("name Crossroads", "name Downloaded");
        let r = run(&LabConfig {
            champions: &[],
            profile: LinkProfile::MID,
            clients: 4,
            seconds: 20.0,
            seed: 4,
            fps: 60.0,
            warmup: 3.0,
            scenario: Scenario::Classic,
            proxies: true,
            reaction: 0.25,
            margin_override: None,
            augments: None,
            map: Some(std::sync::Arc::from(text.as_str())),
        });
        assert!(r.server_walls > 100, "a traced map");
        assert_eq!(r.client_walls, vec![r.server_walls; 4], "every client built the server's map");
        assert_eq!(r.summary.hard_resets, 0, "{}", r.summary.row());
        let replay = mftr_server::Replay::from_text(&r.replay.to_text()).expect("the replay reads");
        assert!(replay.cfg.map.is_some(), "the map travels with the replay");
        let check = replay.verify();
        assert_eq!(check.mismatch, None);
        assert_eq!(check.final_hash, r.server_hash);
    }

    #[test]
    fn aram_bridge_runs_cleanly() {
        let r = run(&LabConfig {
            champions: &[],
            profile: LinkProfile::MID,
            clients: 6,
            seconds: 240.0,
            seed: 3,
            fps: 60.0,
            warmup: 5.0,
            scenario: Scenario::Aram,
            proxies: true,
            reaction: 0.25,
            margin_override: None,
            augments: None,
            map: None,
        });
        let s = &r.summary;
        assert_eq!(s.hard_resets, 0, "{}", s.row());
        assert!(s.visible_mean < 15.0, "{}", s.row());
        assert_eq!(r.fog_violations, 0);
        assert!(s.deaths.iter().all(|d| *d >= 1), "{}", s.duel_row());
        assert!(s.ghost_rate() < 0.02, "{}", s.dodge_row());
        // M2 slice 2: everyone earns experience and gold (ARAM starts at level 3, 1,400 gold).
        // One player of six often ends at 4 after a bad run of deaths (3 seeds in 8 before D58),
        // so the bar is the average.
        assert!(s.levels.iter().all(|l| *l >= 4), "{}", s.duel_row());
        assert!(s.levels.iter().map(|l| *l as u32).sum::<u32>() >= 5 * s.levels.len() as u32, "{}", s.duel_row());
        // M2 slice 3: bots follow their build paths whenever they respawn.
        assert!(s.items.iter().all(|n| *n >= 2), "{}", s.duel_row());
        // M2 slice 5: the server's recording of this networked session re-simulates exactly.
        let check = r.replay.verify();
        assert!(check.hashes_checked >= 20, "{check:?}");
        assert_eq!(check.mismatch, None);
        assert_eq!(check.final_hash, r.server_hash);
    }

    /// M2 slice 5: a real client session goes through champion select over a lossy link
    /// (rerolls, readies up), gets its Welcome when the match starts, and plays the champion
    /// it ended up with. A spectator joins too and sees both teams.
    #[test]
    fn champion_select_to_playing_end_to_end() {
        let cfg = ServerConfig { seed: 2, bots: 10, lobby: true, scenario: Scenario::Aram, ..Default::default() };
        let mut server = ServerCore::new(cfg, 0.0);
        let mut session = ClientSession::new();
        let mut watcher = ClientSession::new();
        watcher.set_spectate(true);
        let links = |a, b| (SimLink::new(LinkProfile::TYPICAL, a), SimLink::new(LinkProfile::TYPICAL, b));
        let ((mut up, mut down), (mut wup, mut wdown)) = (links(1, 2), links(3, 4));
        let (mut t, mut next_hello) = (0.0, 0.0);
        let (mut rerolled, mut readied, mut picked) = (false, false, None);
        while t < 12.0 {
            for (key, link) in [(1, &mut up), (2, &mut wup)] {
                while let Some(p) = link.recv(t) {
                    for (to, bytes) in server.handle_packet(key, &p, t) {
                        if to == 1 { down.send(bytes, t) } else { wdown.send(bytes, t) }
                    }
                }
            }
            if t >= server.next_tick_due() {
                for (to, bytes) in server.step(t) {
                    if to == 1 { down.send(bytes, t) } else { wdown.send(bytes, t) }
                }
            }
            while let Some(p) = down.recv(t) {
                session.handle_packet(&p, t);
            }
            while let Some(p) = wdown.recv(t) {
                watcher.handle_packet(&p, t);
            }
            session.update(t);
            watcher.update(t);
            if session.phase() == Phase::Lobby && t >= next_hello {
                let l = session.lobby().unwrap().clone();
                let me = *l.slots.iter().find(|s| s.player == l.you).unwrap();
                if !rerolled {
                    up.send(session.lobby_packet(mftr_net::msg::LobbyAction::Reroll), t);
                    rerolled = true;
                } else if me.rerolls < mftr_server::lobby::REROLLS && !readied {
                    picked = me.champion;
                    up.send(session.lobby_packet(mftr_net::msg::LobbyAction::Ready(true)), t);
                    readied = true;
                }
            }
            if matches!(session.phase(), Phase::Connecting | Phase::Lobby) && t >= next_hello {
                up.send(session.hello_packet(t), t);
                wup.send(watcher.hello_packet(t), t);
                next_hello = t + 0.25;
            }
            if session.phase() == Phase::Playing && session.should_send(t) {
                up.send(session.input_packet(t), t);
            }
            if watcher.phase() == Phase::Playing && watcher.should_send(t) {
                wup.send(watcher.input_packet(t), t);
            }
            if matches!(watcher.phase(), Phase::Connecting | Phase::Joining) && t >= next_hello {
                wup.send(watcher.hello_packet(t), t);
            }
            t += 0.001;
        }
        assert_eq!(session.phase(), Phase::Playing, "the match started");
        assert!(readied && t > 4.0);
        assert_eq!(Some(session.champion()), picked, "the rerolled champion");
        assert!(session.token() != 0);
        assert_eq!(server.game().player_count(), 10);
        assert!(watcher.is_spectator() && watcher.phase() == Phase::Playing);
        let teams: std::collections::BTreeSet<_> = watcher
            .remote_render_units(t)
            .iter()
            .filter(|u| u.kind == mftr_sim::UnitKind::Champion)
            .map(|u| u.team as u8)
            .collect();
        assert_eq!(teams.len(), 2, "the spectator sees both teams' champions");
    }

    /// CR1d: a server started with a champion file. A real client session is told the server's
    /// roster before it may join, fetches the file over a lossy link, checks and registers it,
    /// says hello again, goes through champion select and plays the custom champion (predicted
    /// like any other). The server's recording carries the file and re-simulates exactly.
    #[test]
    fn custom_champion_end_to_end() {
        let _turn = ROSTER.lock().unwrap_or_else(|e| e.into_inner());
        // A file of its own, so an earlier test's fetch isn't still in the cache.
        let grumble = include_str!("../../../art/champions/examples/grumble.champion.ron").to_string() + "// lab\n";
        let customs = mftr_server::customs::Customs::load(vec![grumble]).unwrap();
        let cfg = ServerConfig {
            seed: 4,
            bots: 10,
            lobby: true,
            record: true,
            scenario: Scenario::Aram,
            customs,
            champions: mftr_server::customs::ChampionPolicy::Customs,
            ..Default::default()
        };
        let mut server = ServerCore::new(cfg, 0.0);
        let mut session = ClientSession::new();
        let (mut up, mut down) = (SimLink::new(LinkProfile::TYPICAL, 7), SimLink::new(LinkProfile::TYPICAL, 8));
        let (mut t, mut next_hello, mut readied, mut fetching) = (0.0, 0.0, false, false);
        while t < 14.0 {
            while let Some(p) = up.recv(t) {
                for (_, bytes) in server.handle_packet(1, &p, t) {
                    down.send(bytes, t);
                }
            }
            if t >= server.next_tick_due() {
                for (_, bytes) in server.step(t) {
                    down.send(bytes, t);
                }
            }
            while let Some(p) = down.recv(t) {
                session.handle_packet(&p, t);
            }
            session.update(t);
            fetching |= session.roster_progress() < 1.0;
            if session.phase() == Phase::Lobby && !readied {
                up.send(session.lobby_packet(mftr_net::msg::LobbyAction::Ready(true)), t);
                readied = true;
            }
            if matches!(session.phase(), Phase::Connecting | Phase::Lobby) && t >= next_hello {
                up.send(session.hello_packet(t), t);
                next_hello = t + 0.05;
            }
            if session.phase() == Phase::Playing && session.should_send(t) {
                up.send(session.input_packet(t), t);
            }
            t += 0.001;
        }
        assert!(fetching, "the client fetched the roster");
        assert_eq!(session.roster_error(), None);
        assert_eq!(session.phase(), Phase::Playing, "the match started");
        assert_eq!(session.champion().def().name, "Grumble");
        assert!(!session.champion().is_official());
        let text = server.game().replay().to_text();
        assert!(text.contains("champion-begin") && text.contains("Grumble"));
        let replay = mftr_server::game::Replay::from_text(&text).unwrap();
        let check = replay.verify();
        assert!(check.hashes_checked >= 1, "{check:?}");
        assert_eq!(check.mismatch, None);
    }

    /// D83: players bring their own champions. On a server with a champion file of its own
    /// and `player_champions` on, over lossy links: two players bring the same champion
    /// (Grumble), a third brings a broken file and is told why, and every client fetches what
    /// the others brought before the match starts. A spectator arriving mid-match gets the
    /// whole roster first. Everyone plays, predicted as usual, and the server's recording
    /// carries both files and re-simulates exactly.
    #[test]
    fn players_bring_their_own_champions_end_to_end() {
        let _turn = ROSTER.lock().unwrap_or_else(|e| e.into_inner());
        let stormwarden = include_str!("../../../art/champions/examples/stormwarden.champion.ron").to_string();
        let grumble = include_str!("../../../art/champions/examples/grumble.champion.ron").to_string();
        let broken = grumble.replace("Champion(", "Champion((");
        let cfg = ServerConfig {
            seed: 9,
            bots: 10,
            lobby: true,
            record: true,
            scenario: Scenario::Aram,
            customs: mftr_server::customs::Customs::load(vec![stormwarden]).unwrap(),
            champions: mftr_server::customs::ChampionPolicy::Both,
            player_champions: true,
            ..Default::default()
        };
        let mut server = ServerCore::new(cfg, 0.0);
        let brings = [Some(grumble.clone()), Some(grumble), Some(broken), None];
        let mut sessions: Vec<ClientSession> = (0..4).map(|_| ClientSession::new()).collect();
        sessions[3].set_spectate(true);
        for (s, b) in sessions.iter_mut().zip(brings) {
            s.bring(b);
        }
        let mut links: Vec<(SimLink, SimLink)> = (0..4)
            .map(|i| (SimLink::new(LinkProfile::TYPICAL, 20 + i), SimLink::new(LinkProfile::TYPICAL, 40 + i)))
            .collect();
        let (mut t, mut next_hello, mut readied) = (0.0, [0.0; 4], [false; 4]);
        let (mut started_at, mut status) = (None, vec![None; 4]);
        while t < 30.0 {
            for i in 0..links.len() {
                let mut incoming = Vec::new();
                while let Some(p) = links[i].0.recv(t) {
                    incoming.push(p);
                }
                for p in incoming {
                    for (to, bytes) in server.handle_packet(i as u64 + 1, &p, t) {
                        links[to as usize - 1].1.send(bytes, t);
                    }
                }
            }
            if t >= server.next_tick_due() {
                for (to, bytes) in server.step(t) {
                    links[to as usize - 1].1.send(bytes, t);
                }
            }
            for (i, s) in sessions.iter_mut().enumerate() {
                while let Some(p) = links[i].1.recv(t) {
                    s.handle_packet(&p, t);
                }
                s.update(t);
                if s.phase() == Phase::Lobby {
                    status[i] = s.bring_status();
                }
                // Ready once the server has said what it makes of the file brought.
                let settled = s.bring_status().is_none_or(|b| b.taken || !b.refusal.is_empty());
                if s.phase() == Phase::Lobby && !readied[i] && settled && i < 3 {
                    links[i].0.send(s.lobby_packet(mftr_net::msg::LobbyAction::Ready(true)), t);
                    readied[i] = true;
                }
                let spectator_waits = i == 3 && started_at.is_none_or(|s| t < s + 2.0);
                if matches!(s.phase(), Phase::Connecting | Phase::Lobby | Phase::Joining)
                    && t >= next_hello[i]
                    && !spectator_waits
                {
                    links[i].0.send(s.hello_packet(t), t);
                    next_hello[i] = t + if s.transferring() { 0.033 } else { 0.05 };
                }
                if s.phase() == Phase::Playing && s.should_send(t) {
                    links[i].0.send(s.input_packet(t), t);
                }
            }
            if started_at.is_none() && sessions[0].phase() == Phase::Playing {
                started_at = Some(t);
            }
            t += 0.001;
        }
        for (i, s) in sessions.iter().enumerate() {
            assert_eq!(s.roster_error(), None, "session {i}");
            assert_eq!(s.phase(), Phase::Playing, "session {i} plays");
        }
        assert_eq!(sessions[0].champion().def().name, "Grumble");
        assert_eq!(sessions[1].champion(), sessions[0].champion(), "the same recipe twice is one champion");
        assert!(status[0].as_ref().is_some_and(|b| b.taken), "{:?}", status[0]);
        let refused = status[2].clone().unwrap();
        assert!(!refused.taken && !refused.refusal.is_empty(), "{refused:?}");
        assert_ne!(sessions[2].champion().def().name, "Grumble");
        // The roster the clients loaded: the server's champion, then the one brought.
        let names: Vec<&str> = mftr_net::champions::customs().iter().map(|c| c.def().name).collect();
        assert_eq!(names, ["Stormwarden", "Grumble"]);
        let text = server.game().replay().to_text();
        assert!(text.contains("Stormwarden") && text.contains("Grumble"));
        let replay = mftr_server::game::Replay::from_text(&text).unwrap();
        let check = replay.verify();
        assert!(check.hashes_checked >= 1, "{check:?}");
        assert_eq!(check.mismatch, None);
    }

    /// After a Base falls, the same client session goes back to champion select (no
    /// reconnect), rerolls, and plays the next match with its new champion. A spectator stays
    /// connected through it all.
    #[test]
    fn champion_select_after_each_match_end_to_end() {
        champion_select_after_a_match(0.0);
    }

    /// The same after a 20-minute match: the server has sent more than 32,768 packets since
    /// the Welcome, so 16-bit packet sequences no longer tell whether champion select is news.
    #[test]
    fn champion_select_after_a_long_match_end_to_end() {
        champion_select_after_a_match(20.0 * 60.0);
    }

    /// A watcher gets the scoreboard about once a second however full its packets are, and starts
    /// afresh with the next match. A player gets the same public table, and still no unit its
    /// team can't see.
    #[test]
    fn a_watcher_gets_the_scoreboard_and_a_player_nothing_more() {
        use mftr_net::msg::ScoreRow;
        use mftr_sim::{UnitId, UnitKind};
        let cfg = ServerConfig { seed: 6, bots: 9, scenario: Scenario::Aram, ..Default::default() };
        let mut server = ServerCore::new(cfg, 0.0);
        let mut player = ClientSession::new();
        let mut watcher = ClientSession::new();
        watcher.set_spectate(true);
        let (mut t, mut next_hello, mut won_at) = (0.0, 0.0, None);
        // When each last got a table, the longest wait, how many, and the last one sent to both.
        let (mut last, mut gap, mut boards) = ([None; 2], [0.0f64; 2], [0; 2]);
        let (mut hidden, mut before) = (0, None);
        let (mut again, mut target, mut next_attack) = (f64::INFINITY, None, 0.0);
        while t < 240.0 && t < again + 5.0 {
            t += 1.0 / 60.0;
            for (key, s) in [(1, &mut player), (2, &mut watcher)] {
                let packet = match s.phase() {
                    Phase::Playing => s.should_send(t).then(|| s.input_packet(t)),
                    _ if t >= next_hello => Some(s.hello_packet(t)),
                    _ => None,
                };
                if let Some(p) = packet {
                    for (to, bytes) in server.handle_packet(key, &p, t) {
                        assert_eq!(to, key);
                        s.handle_packet(&bytes, t);
                    }
                }
            }
            if t >= next_hello {
                next_hello = t + 0.25;
            }
            if t >= server.next_tick_due() {
                let packets = server.step(t);
                let mut tables = Vec::new();
                for (to, bytes) in &packets {
                    if let Ok((_, ServerMessage::Snapshot(s))) = decode_server(bytes)
                        && let Some(b) = s.scoreboard
                    {
                        let i = *to as usize - 1;
                        gap[i] = gap[i].max(last[i].map_or(0.0, |l| t - l));
                        last[i] = Some(t);
                        boards[i] += 1;
                        tables.push(*b);
                    }
                    if *to == 1 {
                        player.handle_packet(bytes, t);
                    } else {
                        watcher.handle_packet(bytes, t);
                    }
                }
                if let [a, b] = &tables[..] {
                    assert_eq!(a, b, "one public table for everyone");
                    // What the table tells of an enemy. A new field has to be thought about here:
                    // it must not say where a champion is, its health or its gold.
                    for row in &a.rows {
                        let ScoreRow {
                            unit: _,
                            champion: _,
                            team: _,
                            bot: _,
                            level: _,
                            kills: _,
                            deaths: _,
                            assists: _,
                            cs: _,
                            damage: _,
                            items: _,
                            augments: _,
                            respawn_ds: _,
                            spell_f: _,
                        } = row;
                    }
                }
                if let Some(team) = server.team_of(1) {
                    let seen = server.visible_to(team);
                    let masks = mftr_sim::mask::Masks::of(server.world().units());
                    let known = server.last_sent(1);
                    assert!(known.iter().all(|id| seen.contains(&masks.real(team, *id))), "a hidden unit at {t:.1} s");
                    hidden += server.world().units().len() - 1 - known.len();
                }
            }
            // The player goes for the enemy Base once it's about to fall.
            if let Some((base, at)) = target
                && again.is_infinite()
                && server.world().unit(base).is_some()
                && t >= next_attack
            {
                next_attack = t + 0.5;
                if let Some(me) = server.world_mut().unit_mut(player.unit()) {
                    me.state.pos = at + mftr_sim::Vec2::new(-300.0, 0.0);
                }
                player.attack(base, t);
            }
            player.update(t);
            watcher.update(t);
            if again.is_infinite()
                && let (Some(b), Some(old)) = (watcher.scoreboard(), before)
                && b.started_at > old
            {
                again = t;
            }
            // After a minute and a half the match ends; the next one begins by itself.
            if t > 90.0 && won_at.is_none() {
                let b = watcher.scoreboard().expect("the watcher has the scoreboard");
                assert_eq!(b.rows.len(), 10);
                assert!(b.rows.iter().any(|r| r.kills > 0 || r.cs > 0), "something happened: {:?}", b.rows);
                before = Some(b.started_at);
                won_at = Some(t);
                // Only the enemy Base is left, about to fall (the draw may seat the player on either side).
                let foe = mftr_sim::wards::enemy_of(server.team_of(1).expect("the player is seated"));
                let w = server.world_mut();
                let (base, at) = w
                    .units()
                    .iter()
                    .find(|u| u.kind == UnitKind::Base && u.team == foe)
                    .map(|u| (u.id, u.state.pos))
                    .unwrap();
                let guard = |u: &mftr_sim::Unit| u.team == foe && u.kind.is_structure() && u.id != base;
                let guards: Vec<UnitId> = w.units().iter().filter(|u| guard(u)).map(|u| u.id).collect();
                for id in guards {
                    w.despawn(id);
                }
                w.unit_mut(base).unwrap().state.health = 1.0;
                target = Some((base, at));
            }
        }
        assert!(watcher.is_spectator() && !player.is_spectator());
        for (who, i) in [("player", 0), ("watcher", 1)] {
            assert!(boards[i] >= 40, "{who}: {} tables", boards[i]);
            assert!(gap[i] < 5.0, "{who}: {:.1} s without a table", gap[i]);
        }
        assert!(hidden > 1000, "fog hides things from the player: {hidden}");
        let b = watcher.scoreboard().unwrap();
        assert!(b.started_at > before.unwrap(), "the watcher's clock starts again");
        assert_eq!(b.started_at, server.world().game().started_at);
        let kills: u32 = b.rows.iter().map(|r| r.kills as u32).sum();
        let now: u32 = server.world().units().iter().map(|u| u.state.progress.kills as u32).sum();
        assert!(kills <= now, "the new match's kills only: {kills}, {now}");
    }

    /// Plays a first match for `linger` seconds (its structures held whole, so nobody wins),
    /// then wins it at once.
    fn champion_select_after_a_match(linger: f64) {
        use mftr_net::msg::LobbyAction;
        use mftr_sim::{UnitId, UnitKind, Vec2};
        // The baseline bots: today's would come home and defend the Base this test hands us.
        let cfg = ServerConfig {
            seed: 5,
            bots: 10,
            lobby: true,
            scenario: Scenario::Aram,
            bot_tier: mftr_server::Tier::Legacy,
            ..Default::default()
        };
        let mut server = ServerCore::new(cfg, 0.0);
        let mut session = ClientSession::new();
        let mut watcher = ClientSession::new();
        watcher.set_spectate(true);
        let links = |a, b| (SimLink::new(LinkProfile::TYPICAL, a), SimLink::new(LinkProfile::TYPICAL, b));
        let ((mut up, mut down), (mut wup, mut wdown)) = (links(5, 6), links(7, 8));
        let (mut t, mut next_hello, mut next_attack) = (0.0, 0.0, 0.0);
        // Matches played, the champion of each, and the reroll in the second champion select.
        let (mut matches, mut champions, mut rerolled) = (0, Vec::new(), None);
        let (mut base, mut was_playing, mut rig_at) = (None, false, f64::INFINITY);
        while t < 60.0 + linger && champions.len() < 2 {
            for (key, link) in [(1, &mut up), (2, &mut wup)] {
                while let Some(p) = link.recv(t) {
                    for (to, bytes) in server.handle_packet(key, &p, t) {
                        if to == 1 { down.send(bytes, t) } else { wdown.send(bytes, t) }
                    }
                }
            }
            if t >= server.next_tick_due() {
                for (to, bytes) in server.step(t) {
                    if to == 1 { down.send(bytes, t) } else { wdown.send(bytes, t) }
                }
            }
            while let Some(p) = down.recv(t) {
                session.handle_packet(&p, t);
            }
            while let Some(p) = wdown.recv(t) {
                watcher.handle_packet(&p, t);
            }
            session.update(t);
            watcher.update(t);
            let entered = session.phase() == Phase::Playing && !was_playing;
            was_playing = session.phase() == Phase::Playing;
            match session.phase() {
                Phase::Lobby if t >= next_hello => {
                    let l = session.lobby().unwrap().clone();
                    let me = *l.slots.iter().find(|s| s.player == l.you).unwrap();
                    if matches == 1 && rerolled.is_none() && me.rerolls == mftr_server::lobby::REROLLS {
                        up.send(session.lobby_packet(LobbyAction::Reroll), t);
                    } else {
                        if matches == 1 && me.rerolls < mftr_server::lobby::REROLLS {
                            rerolled = me.champion;
                        }
                        up.send(session.lobby_packet(LobbyAction::Ready(true)), t);
                    }
                }
                Phase::Playing if entered => {
                    champions.push(session.champion());
                    matches += 1;
                    if matches == 1 {
                        rig_at = t + linger;
                    }
                }
                Phase::Playing if matches == 1 && base.is_none() && t < rig_at => {
                    let w = server.world_mut();
                    let ids: Vec<UnitId> = w.units().iter().filter(|u| u.kind.is_structure()).map(|u| u.id).collect();
                    for id in ids {
                        let u = w.unit_mut(id).unwrap();
                        u.state.health = u.stats.max_health;
                    }
                }
                Phase::Playing if matches == 1 && base.is_none() => {
                    {
                        // End this match quickly: only the enemy Base is left, and we stand by it.
                        let team = session.team();
                        let w = server.world_mut();
                        let b = w.units().iter().find(|u| u.kind == UnitKind::Base && u.team != team).unwrap();
                        let (id, pos, tier) = (b.id, b.state.pos, b.tier);
                        let guards: Vec<UnitId> = w
                            .units()
                            .iter()
                            .filter(|u| u.team != team && u.kind.is_structure() && u.tier > 0 && u.tier < tier)
                            .map(|u| u.id)
                            .collect();
                        for g in guards {
                            w.despawn(g);
                        }
                        w.unit_mut(id).unwrap().state.health = 1.0;
                        let me = w.unit_mut(session.unit()).unwrap();
                        me.state.pos = pos + Vec2::new(if team == Team::Blue { -300.0 } else { 300.0 }, 0.0);
                        base = Some(id);
                    }
                }
                Phase::Playing if matches == 1 && t >= next_attack => {
                    if let Some(id) = base
                        && server.world().unit(id).is_some()
                    {
                        session.attack(id, t);
                    }
                    next_attack = t + 0.5;
                }
                _ => {}
            }
            if matches!(session.phase(), Phase::Connecting | Phase::Lobby) && t >= next_hello {
                up.send(session.hello_packet(t), t);
                next_hello = t + 0.25;
            }
            if session.phase() == Phase::Playing && session.should_send(t) {
                up.send(session.input_packet(t), t);
            }
            if matches!(watcher.phase(), Phase::Connecting | Phase::Joining) && t >= next_hello {
                wup.send(watcher.hello_packet(t), t);
            }
            if watcher.phase() == Phase::Playing && watcher.should_send(t) {
                wup.send(watcher.input_packet(t), t);
            }
            t += if matches == 1 && t < rig_at { 1.0 / 60.0 } else { 0.001 };
        }
        assert_eq!(champions.len(), 2, "two matches by {t:.1} s");
        assert!(rerolled.is_some(), "a second champion select, with rerolls");
        assert_eq!(champions[1], rerolled.unwrap(), "the next match is played with the new champion");
        assert_eq!(server.game().player_count(), 10);
        assert!(server.world().game().winner.is_none());
        assert_eq!(session.game_mode(), mftr_net::msg::GameMode::Aram);
        // Prediction works in the new match: our champion is where the server has it.
        for _ in 0..300 {
            t += 1.0 / 30.0;
            if t >= server.next_tick_due() {
                for (to, bytes) in server.step(t) {
                    if to == 1 {
                        down.send(bytes, t);
                    }
                }
            }
            while let Some(p) = down.recv(t) {
                session.handle_packet(&p, t);
            }
            session.update(t);
            if session.should_send(t) {
                up.send(session.input_packet(t), t);
            }
            while let Some(p) = up.recv(t) {
                for (to, bytes) in server.handle_packet(1, &p, t) {
                    if to == 1 {
                        down.send(bytes, t);
                    }
                }
            }
        }
        assert_eq!(session.phase(), Phase::Playing);
        let server_pos = server.world().unit(session.unit()).unwrap().state.pos;
        let drawn = session.own_render_position(t).unwrap();
        assert!(drawn.distance(server_pos) < 50.0, "drawn {drawn:?}, server {server_pos:?}");
        assert!(watcher.is_spectator(), "the spectator is still watching");
    }

    /// Nothing blocks where a destroyed structure stood, on the server or in prediction (dead
    /// units aren't sent, so they never become collision proxies): walking straight through
    /// its spot needs no correction.
    #[test]
    fn walking_through_a_destroyed_turret_is_predicted() {
        use mftr_sim::{SimTime, UnitKind, Vec2};
        let cfg = ServerConfig { seed: 3, scenario: Scenario::Aram, ..Default::default() };
        let mut server = ServerCore::new(cfg, 0.0);
        let mut session = ClientSession::new();
        let (mut up, mut down) = (SimLink::new(LinkProfile::GOOD, 9), SimLink::new(LinkProfile::GOOD, 10));
        let (mut t, mut next_hello) = (0.0, 0.0);
        let mut plan: Option<(Vec2, Vec2)> = None;
        let mut ordered = false;
        while t < 20.0 {
            while let Some(p) = up.recv(t) {
                for (to, bytes) in server.handle_packet(1, &p, t) {
                    if to == 1 {
                        down.send(bytes, t);
                    }
                }
            }
            if t >= server.next_tick_due() {
                for (to, bytes) in server.step(t) {
                    if to == 1 {
                        down.send(bytes, t);
                    }
                }
            }
            while let Some(p) = down.recv(t) {
                session.handle_packet(&p, t);
            }
            session.update(t);
            if matches!(session.phase(), Phase::Connecting) && t >= next_hello {
                up.send(session.hello_packet(t), t);
                next_hello = t + 0.25;
            }
            if session.phase() == Phase::Playing {
                if plan.is_none() {
                    // Our own outer turret falls, and we stand just behind where it stood.
                    let team = session.team();
                    let w = server.world_mut();
                    let turret =
                        w.units().iter().find(|u| u.kind == UnitKind::Turret && u.team == team && u.tier == 1).unwrap();
                    let (id, pos) = (turret.id, turret.state.pos);
                    let u = w.unit_mut(id).unwrap();
                    u.state.health = 0.0;
                    u.state.respawn_at = Some(SimTime(u64::MAX));
                    let ahead = if team == Team::Blue { 1.0 } else { -1.0 };
                    w.unit_mut(session.unit()).unwrap().state.pos = pos - Vec2::new(500.0 * ahead, 0.0);
                    plan = Some((pos, pos + Vec2::new(500.0 * ahead, 0.0)));
                    session.stats.corrections.clear();
                } else if let Some((_, goal)) = plan
                    && !ordered
                    && t > 3.0
                {
                    // Straight through the turret's spot, once the teleport has been absorbed.
                    session.stats.corrections.clear();
                    session.move_to(goal, t);
                    ordered = true;
                }
                if session.should_send(t) {
                    up.send(session.input_packet(t), t);
                }
            }
            t += 0.001;
        }
        let (spot, goal) = plan.expect("playing");
        let server_pos = server.world().unit(session.unit()).unwrap().state.pos;
        assert!(server_pos.distance(goal) < 5.0, "the server walked us through {spot:?}: at {server_pos:?}");
        let big: Vec<f32> = session.stats.corrections.iter().copied().filter(|c| *c > 1.0).collect();
        assert!(big.is_empty(), "prediction detoured around the dead turret: {big:?}");
    }

    /// The ultimate levels like any ability once it unlocks (level 6): the client's level-up
    /// order for R reaches the server and ranks it up, predicted and confirmed.
    #[test]
    fn the_ultimate_levels_up_at_six_end_to_end() {
        let cfg = ServerConfig { seed: 3, scenario: Scenario::Aram, ..Default::default() };
        let mut server = ServerCore::new(cfg, 0.0);
        let mut session = ClientSession::new();
        let (mut up, mut down) = (SimLink::new(LinkProfile::GOOD, 11), SimLink::new(LinkProfile::GOOD, 12));
        let (mut t, mut next_hello, mut leveled_at) = (0.0, 0.0, None);
        while t < 8.0 {
            while let Some(p) = up.recv(t) {
                for (_, bytes) in server.handle_packet(1, &p, t) {
                    down.send(bytes, t);
                }
            }
            if t >= server.next_tick_due() {
                for (_, bytes) in server.step(t) {
                    down.send(bytes, t);
                }
            }
            while let Some(p) = down.recv(t) {
                session.handle_packet(&p, t);
            }
            session.update(t);
            if matches!(session.phase(), Phase::Connecting) && t >= next_hello {
                up.send(session.hello_packet(t), t);
                next_hello = t + 0.25;
            }
            if session.phase() == Phase::Playing {
                if leveled_at.is_none() && t > 2.0 {
                    // Level 6 with one point to spend, as if it had just been reached.
                    let me = server.world_mut().unit_mut(session.unit()).unwrap();
                    me.state.progress.level = 6;
                    me.state.progress.points = 1;
                    leveled_at = Some(t);
                } else if let Some(at) = leveled_at
                    && t > at + 1.0
                    && t - 0.001 <= at + 1.0
                {
                    session.level_up(3, t);
                }
                if session.should_send(t) {
                    up.send(session.input_packet(t), t);
                }
            }
            t += 0.001;
        }
        let rank = server.world().unit(session.unit()).unwrap().state.progress.ranks[3];
        assert_eq!(rank, 1, "the server ranked R up");
        assert_eq!(session.own_state_now().unwrap().progress.ranks[3], 1, "and the client shows it");
    }

    /// M3 slices 2 and 3: a Titan with Multishot, Echo and Broadside casts over a jittery link.
    /// The client predicts the whole volley and the echo (keyed by cast and shot), each one is
    /// confirmed by the server's own, its hitbox grows with the server's, and prediction never
    /// corrects.
    #[test]
    fn transformed_casts_are_predicted() {
        use mftr_client::missiles::Side;
        let cfg = ServerConfig { seed: 3, scenario: Scenario::Mayhem, ..Default::default() };
        let mut server = ServerCore::new(cfg, 0.0);
        let mut session = ClientSession::new();
        session.set_champion_request(Some(mftr_sim::ChampionId::Ember));
        let (mut up, mut down) = (SimLink::new(LinkProfile::MID, 11), SimLink::new(LinkProfile::MID, 12));
        let (mut t, mut next_hello, mut augmented) = (0.0, 0.0, false);
        let (mut casts, mut most_predicted, mut most_confirmed) = (0, 0, 0);
        let mut next_cast = 0.0;
        while t < 30.0 {
            while let Some(p) = up.recv(t) {
                for (_, bytes) in server.handle_packet(1, &p, t) {
                    down.send(bytes, t);
                }
            }
            if t >= server.next_tick_due() {
                for (_, bytes) in server.step(t) {
                    down.send(bytes, t);
                }
            }
            while let Some(p) = down.recv(t) {
                session.handle_packet(&p, t);
            }
            session.update(t);
            match session.phase() {
                Phase::Connecting if t >= next_hello => {
                    up.send(session.hello_packet(t), t);
                    next_hello = t + 0.25;
                }
                Phase::Playing => {
                    if !augmented {
                        // Grant the augments on the server; the client learns them from its state.
                        let u = server.world_mut().unit_mut(session.unit()).unwrap();
                        u.state.progress.augments = [24, 25, 26, 27];
                        u.state.progress.drafted = 4;
                        u.state.progress.offer = [0; 3];
                        u.state.progress.ranks = [1; 4];
                        augmented = true;
                        next_cast = t + 2.0;
                    }
                    if t >= next_cast && session.own_state_now().is_some_and(|s| s.progress.augments[0] == 24) {
                        let own = session.own_render_position(t).unwrap();
                        if session.cast(0, own + mftr_sim::Vec2::new(0.0, 600.0), t).is_some() {
                            casts += 1;
                        }
                        next_cast = t + 5.0;
                    }
                    let own: Vec<_> = session.missiles_render(t).into_iter().filter(|m| m.side == Side::Own).collect();
                    let predicted = own.iter().filter(|m| !m.confirmed).count();
                    most_predicted = most_predicted.max(predicted);
                    most_confirmed = most_confirmed.max(own.len() - predicted);
                    if session.should_send(t) {
                        up.send(session.input_packet(t), t);
                    }
                }
                _ => {}
            }
            t += 0.002;
        }
        assert!(casts >= 4, "{casts} casts");
        assert_eq!(most_predicted, 3, "the volley is predicted at once");
        assert!(most_confirmed >= 3, "and confirmed by the server: {most_confirmed}");
        assert_eq!(session.stats.hard_resets, 0);
        assert!(session.stats.corrections.iter().all(|c| *c < 1.0), "{:?}", session.stats.corrections);
        assert!(session.book_is_settled(), "every predicted missile was confirmed");
        let titan = mftr_sim::world::CHAMPION_GAMEPLAY_RADIUS * mftr_sim::augments::TITAN_SCALE;
        assert_eq!(session.own_radius(), titan);
        assert_eq!(server.world().unit(session.unit()).unwrap().gameplay_radius, titan);
    }

    /// A2 (D52): buffered casts, cut follow-throughs and hard locks are predicted exactly over a
    /// jittery link, and the server confirms the buffered casts. A scripted Quill repeats, every
    /// 14.5 s (so every cast is off cooldown): W then Q at once (Q waits in the buffer for W's windup), Recoil, Q then a move right
    /// after it fires (the cancel), and the ultimate with a cast and a move inside its hard lock.
    #[test]
    fn timing_contract_is_predicted() {
        use mftr_client::missiles::Side;
        use mftr_sim::Vec2;
        let cfg = ServerConfig { seed: 5, scenario: Scenario::Empty, ..Default::default() };
        let mut server = ServerCore::new(cfg, 0.0);
        let mut session = ClientSession::new();
        session.set_champion_request(Some(mftr_sim::ChampionId::Quill));
        let (mut up, mut down) = (SimLink::new(LinkProfile::MID, 21), SimLink::new(LinkProfile::MID, 22));
        let (mut t, mut next_hello, mut start) = (0.0, 0.0, None);
        let (mut buffered_seen, mut recovering_seen, mut hard_seen) = (0, 0, 0);
        let mut confirmed: std::collections::BTreeSet<u32> = Default::default();
        let mut done: std::collections::BTreeSet<u32> = Default::default();
        while t < 60.0 {
            while let Some(p) = up.recv(t) {
                for (_, bytes) in server.handle_packet(1, &p, t) {
                    down.send(bytes, t);
                }
            }
            if t >= server.next_tick_due() {
                for (_, bytes) in server.step(t) {
                    down.send(bytes, t);
                }
            }
            while let Some(p) = down.recv(t) {
                session.handle_packet(&p, t);
            }
            session.update(t);
            match session.phase() {
                Phase::Connecting if t >= next_hello => {
                    up.send(session.hello_packet(t), t);
                    next_hello = t + 0.25;
                }
                Phase::Playing => {
                    let t0 = *start.get_or_insert(t + 1.0);
                    let own = session.own_render_position(t).unwrap();
                    let east = own + Vec2::new(600.0, 0.0);
                    // (offset in the 14.5 s cycle, step id): each step once per cycle.
                    let cycle = ((t - t0) / 14.5).floor();
                    let at = t - t0 - cycle * 14.5;
                    let id = |step: u32| cycle.max(0.0) as u32 * 16 + step;
                    let mut once = |step: u32, when: f64| t >= t0 && at >= when && done.insert(id(step));
                    if once(0, 0.0) {
                        session.cast(1, own + Vec2::new(500.0, 0.0), t); // W: Crescent
                    }
                    if once(1, 0.05) {
                        session.cast(0, east, t); // Q during W's windup: buffered
                    }
                    if once(2, 2.0) {
                        session.cast(2, own + Vec2::new(0.0, 300.0), t); // E: Recoil
                    }
                    if once(3, 7.0) {
                        session.cast(0, east, t);
                    }
                    if once(4, 7.4) {
                        session.move_to(own + Vec2::new(0.0, -200.0), t); // cut Q's follow-through
                    }
                    if once(5, 9.5) {
                        session.cast(3, east, t); // R: hard lock after it fires
                    }
                    if once(6, 10.45) {
                        session.cast(4, own + Vec2::new(-300.0, 0.0), t); // Blink, buffered in the lock
                        session.move_to(own + Vec2::new(0.0, 200.0), t);
                    }
                    if let Some((tick, s)) = session.own_state_latest() {
                        let now = mftr_sim::SimTime::end_of(tick);
                        buffered_seen += s.buffered.is_some() as u32;
                        recovering_seen += s.recovering(now) as u32;
                        hard_seen += s.hard_locked(now) as u32;
                    }
                    for m in session.missiles_render(t).into_iter().filter(|m| m.side == Side::Own) {
                        if m.confirmed {
                            confirmed.insert(m.key);
                        }
                    }
                    if session.should_send(t) {
                        up.send(session.input_packet(t), t);
                    }
                }
                _ => {}
            }
            t += 0.002;
        }
        // Four cycles: Crescent, the buffered Q and the cancelled Q each fire a confirmed missile.
        assert!(confirmed.len() >= 10, "{} confirmed own missiles", confirmed.len());
        assert!(
            buffered_seen > 0 && recovering_seen > 0 && hard_seen > 0,
            "{buffered_seen} {recovering_seen} {hard_seen}"
        );
        assert_eq!(session.stats.hard_resets, 0);
        assert!(session.stats.corrections.iter().all(|c| *c < 1.0), "{:?}", session.stats.corrections);
        let me = server.world().unit(session.unit()).unwrap().state;
        assert!(me.buffered.is_none(), "nothing left waiting");
    }

    /// 25 §5: a double thrown ahead while walking, and trading places with it, are predicted
    /// exactly over a jittery link: the walk goes on through the throw, and the caster is where the
    /// double stood at once. (Jackstraw, a champion file made of library moves.)
    #[test]
    fn a_thrown_double_and_the_trade_are_predicted() {
        let _turn = ROSTER.lock().unwrap_or_else(|e| e.into_inner());
        use mftr_sim::Vec2;
        let file = include_str!("../../../art/champions/examples/jackstraw.champion.ron").to_string();
        let customs = mftr_server::customs::Customs::load(vec![file]).unwrap();
        let cfg = ServerConfig { seed: 5, scenario: Scenario::Empty, customs, ..Default::default() };
        let mut server = ServerCore::new(cfg, 0.0);
        let mut session = ClientSession::new();
        session.set_champion_name(Some("Jackstraw".into()));
        let (mut up, mut down) = (SimLink::new(LinkProfile::MID, 31), SimLink::new(LinkProfile::MID, 32));
        let (mut t, mut next_hello, mut start) = (0.0, 0.0, None);
        let (mut before, mut trades) = (Vec2::ZERO, 0);
        let mut done: std::collections::BTreeSet<u32> = Default::default();
        while t < 60.0 {
            while let Some(p) = up.recv(t) {
                for (_, bytes) in server.handle_packet(1, &p, t) {
                    down.send(bytes, t);
                }
            }
            if t >= server.next_tick_due() {
                for (_, bytes) in server.step(t) {
                    down.send(bytes, t);
                }
            }
            while let Some(p) = down.recv(t) {
                session.handle_packet(&p, t);
            }
            session.update(t);
            match session.phase() {
                Phase::Connecting if t >= next_hello => {
                    up.send(session.hello_packet(t), t);
                    next_hello = t + 0.05;
                }
                Phase::Playing => {
                    let t0 = *start.get_or_insert(t + 1.0);
                    let own = session.own_render_position(t).unwrap();
                    let cycle = ((t - t0) / 19.0).floor();
                    let at = t - t0 - cycle * 19.0;
                    let id = |step: u32| cycle.max(0.0) as u32 * 16 + step;
                    let mut once = |step: u32, when: f64| t >= t0 && at >= when && done.insert(id(step));
                    if once(0, 0.0) {
                        session.move_to(own + Vec2::new(0.0, 700.0), t);
                    }
                    if once(1, 0.5) {
                        session.cast(1, own + Vec2::new(500.0, 0.0), t); // the throw, on the way
                    }
                    if once(2, 1.5) {
                        before = own;
                        session.cast(1, own + Vec2::new(500.0, 0.0), t); // the trade
                    }
                    if once(3, 2.0) {
                        // Half a second is well over the round trip: the server agrees.
                        let me = server.world().unit(session.unit()).unwrap().state.pos;
                        trades += (me.distance(before) > 300.0) as u32;
                        session.move_to(own + Vec2::new(-500.0, -500.0), t);
                    }
                    if session.should_send(t) {
                        up.send(session.input_packet(t), t);
                    }
                }
                _ => {}
            }
            t += 0.002;
        }
        assert_eq!(session.champion().def().name, "Jackstraw");
        assert!(trades >= 3, "{trades} trades");
        assert_eq!(session.stats.hard_resets, 0);
        assert!(session.stats.corrections.iter().all(|c| *c < 1.0), "{:?}", session.stats.corrections);
    }

    /// An anchor over a jittery link: throwing it, the haul pressed while it's in the air, casts from
    /// where it stands, the tide and its turn are predicted exactly; a blink on held ground is
    /// refused at the press, once, and isn't spent.
    #[test]
    fn an_anchor_and_the_ground_it_holds_are_predicted() {
        let _turn = ROSTER.lock().unwrap_or_else(|e| e.into_inner());
        use mftr_client::Notice;
        use mftr_sim::terrain::FixtureKind;
        let cfg = ServerConfig { seed: 5, scenario: Scenario::Empty, ..Default::default() };
        let mut server = ServerCore::new(cfg, 0.0);
        let mut session = ClientSession::new();
        session.set_champion_name(Some("Kedge".into()));
        let (mut up, mut down) = (SimLink::new(LinkProfile::MID, 43), SimLink::new(LinkProfile::MID, 42));
        let (mut t, mut next_hello, mut start) = (0.0, 0.0, None);
        let mut home = mftr_sim::Vec2::ZERO;
        let (mut done, mut told, mut seen) = (0, Vec::new(), std::collections::BTreeSet::new());
        let mut drawn_in_hand = None;
        let (mut hauled, mut dashed, mut lost) = (0, 0, 0);
        while t < 40.0 {
            while let Some(p) = up.recv(t) {
                for (_, bytes) in server.handle_packet(1, &p, t) {
                    down.send(bytes, t);
                }
            }
            if t >= server.next_tick_due() {
                for (_, bytes) in server.step(t) {
                    down.send(bytes, t);
                }
            }
            // Nothing comes down for a while after the second throw: the anchor stays where it stands.
            let cut = start.is_some_and(|s: f64| (18.1..19.7).contains(&(t - s)));
            while let Some(p) = down.recv(t) {
                if !cut {
                    session.handle_packet(&p, t);
                }
            }
            session.update(t);
            for n in session.take_notices() {
                if let Notice::Held { unit, own, .. } = n {
                    told.push((t, unit == session.unit() && own));
                }
            }
            hauled += session.hauling() as u32;
            dashed += session.own_dash().is_some() as u32;
            let planted = session.own_state_now().is_some_and(|s| s.kit.planted().is_some());
            let drawn = session.fixtures_render(t).iter().any(|f| f.own && f.fixture.kind == FixtureKind::Anchor);
            lost += (planted && !drawn) as u32;
            for f in session.fixtures_render(t) {
                seen.insert(match f.fixture.kind {
                    FixtureKind::Anchor => "anchor",
                    FixtureKind::Hold => "hold",
                    FixtureKind::Tide { out: true, .. } => "out",
                    FixtureKind::Tide { .. } if f.slack => "slack",
                    FixtureKind::Tide { .. } => "in",
                    _ => "?",
                });
            }
            match session.phase() {
                Phase::Connecting if t >= next_hello => {
                    up.send(session.hello_packet(t), t);
                    next_hello = t + 0.05;
                }
                Phase::Playing => {
                    let t0 = *start.get_or_insert(t + 1.0);
                    let own = session.own_render_position(t).unwrap();
                    if done == 0 {
                        home = own;
                    }
                    let at = |x: f32, y: f32| home + mftr_sim::Vec2::new(x, y);
                    // (when, slot, x, y); slot 9: walk.
                    let script = [
                        (0.0, 1, 450.0, 0.0),  // let go
                        (0.5, 1, 450.0, 0.0),  // hauls once it bites
                        (3.0, 9, 0.0, 0.0),    // back
                        (6.0, 2, 0.0, 0.0),    // hold the ground
                        (6.7, 4, 600.0, 0.0),  // a blink: refused
                        (10.0, 4, 0.0, 300.0), // and still there
                        (11.0, 3, 0.0, 0.0),   // the tide
                        (12.0, 9, 0.0, -700.0),
                        (13.0, 3, 0.0, 0.0), // turned, on the way
                        (18.0, 1, 400.0, -700.0),
                        (19.2, 0, 0.0, 0.0), // round the anchor
                        (20.5, 9, 400.0, -700.0),
                        (23.0, 9, 0.0, 0.0),
                    ];
                    if let Some(&(when, slot, x, y)) = script.get(done)
                        && t >= t0 + when
                    {
                        done += 1;
                        match slot {
                            9 => _ = session.move_to(at(x, y), t),
                            _ => _ = session.cast(slot, at(x, y), t),
                        }
                    }
                    if done == script.len() && drawn_in_hand.is_none() {
                        let anchors =
                            session.fixtures_render(t).iter().filter(|f| f.fixture.kind == FixtureKind::Anchor).count();
                        drawn_in_hand = Some(anchors == 0);
                    }
                    if session.should_send(t) {
                        up.send(session.input_packet(t), t);
                    }
                }
                _ => {}
            }
            t += 0.002;
        }
        let me = server.world().unit(session.unit()).unwrap();
        assert_eq!(session.champion().def().name, "Kedge");
        assert_eq!(told.len(), 1, "{told:?}");
        assert!(told[0].1 && told[0].0 < start.unwrap() + 6.7 + 0.06, "at the press: {told:?} from {start:?}");
        assert!(me.state.cooldowns[4].0 > 0, "the blink was still there");
        assert_eq!(seen.into_iter().collect::<Vec<_>>(), ["anchor", "hold", "in", "out", "slack"]);
        assert_eq!(drawn_in_hand, Some(true));
        assert_eq!(lost, 0, "frames with the anchor planted and drawn nowhere");
        assert!(hauled > 100 && dashed == 0, "hauled {hauled} frames, told as a dash for {dashed}");
        assert!(me.state.kit.planted().is_none());
        assert_eq!(session.stats.hard_resets, 0);
        // (A walk or a blink that reaches the server a tick late is put right, whoever's it is: this
        // link brings everything in time.)
        assert_eq!(server.stats.commands_late, 0, "another seed for the link, then");
        assert!(session.stats.corrections.iter().all(|c| *c < 1.0), "{:?}", session.stats.corrections);
    }

    /// A dash is told as the dasher's own, being hooked isn't, though both move them the same way:
    /// to the one it happens to (who foresees the dash) and to the one watching, over a jittery
    /// link. Shade dashes and is dragged in by Bastion in turn.
    #[test]
    fn a_dash_of_ones_own_is_told_from_being_dragged() {
        use mftr_sim::{ChampionId, Vec2};
        let cfg = ServerConfig { seed: 5, scenario: Scenario::Duel, ..Default::default() };
        let mut server = ServerCore::new(cfg, 0.0);
        // [Bastion, Shade]
        let mut sessions = [ClientSession::new(), ClientSession::new()];
        sessions[0].set_champion_request(Some(ChampionId::Bastion));
        sessions[1].set_champion_request(Some(ChampionId::Shade));
        let mut up = [41, 42].map(|s| SimLink::new(LinkProfile::MID, s));
        let mut down = [43, 44].map(|s| SimLink::new(LinkProfile::MID, s));
        let (mut t, mut next_hello, mut start) = (0.0, 0.0, None);
        let mut done: std::collections::BTreeSet<u32> = Default::default();
        // Shade's movements as each of them saw it: (began in the hook's half, frames, own frames).
        let mut seen: [Vec<(bool, u32, u32)>; 2] = Default::default();
        let mut was = [false; 2];
        // The casts of it, and those told as a dash: every other one is too short for any snapshot.
        let mut casts = [(0, 0); 2];
        while t < 170.0 {
            for (i, up) in up.iter_mut().enumerate() {
                while let Some(p) = up.recv(t) {
                    for (to, bytes) in server.handle_packet(i as u64 + 1, &p, t) {
                        down[to as usize - 1].send(bytes, t);
                    }
                }
            }
            if t >= server.next_tick_due() {
                for (to, bytes) in server.step(t) {
                    down[to as usize - 1].send(bytes, t);
                }
            }
            for i in 0..2 {
                while let Some(p) = down[i].recv(t) {
                    sessions[i].handle_packet(&p, t);
                }
                sessions[i].update(t);
            }
            if sessions.iter().any(|s| s.phase() == Phase::Connecting) && t >= next_hello {
                for i in 0..2 {
                    if sessions[i].phase() == Phase::Connecting {
                        up[i].send(sessions[i].hello_packet(t), t);
                    }
                }
                next_hello = t + 0.25;
            }
            if sessions.iter().all(|s| s.phase() == Phase::Playing) {
                let t0 = *start.get_or_insert(t + 1.0);
                let cycle = ((t - t0) / 16.0).floor();
                let at = t - t0 - cycle * 16.0;
                let id = |step: u32| cycle.max(0.0) as u32 * 16 + step;
                let mut once = |step: u32, when: f64| t >= t0 && at >= when && done.insert(id(step));
                let ids = [sessions[0].unit(), sessions[1].unit()];
                let mid = Vec2::new(500.0, 2000.0);
                let spots = [mid, mid + Vec2::new(600.0, 0.0)];
                if once(0, 0.0) || once(1, 7.0) {
                    for (unit, spot) in ids.iter().zip(spots) {
                        let st = &mut server.world_mut().unit_mut(*unit).unwrap().state;
                        st.pos = spot;
                        st.health = 5000.0;
                        st.order = mftr_sim::Order::Idle;
                    }
                }
                if once(2, 1.0) {
                    let far = if (cycle as u32).is_multiple_of(2) { 300.0 } else { 8.0 };
                    sessions[1].cast(2, spots[1] + Vec2::new(0.0, far), t);
                }
                if once(3, 8.0) {
                    sessions[0].cast(0, spots[1], t);
                }
                for (casts, session) in casts.iter_mut().zip(&mut sessions) {
                    for (_, _, _, dash) in session.take_instant_casts().iter().filter(|c| c.0 == ids[1] && c.1 == 2) {
                        casts.0 += 1;
                        casts.1 += dash.is_some() as u32;
                    }
                }
                let views = [
                    sessions[0]
                        .remote_render_units(t)
                        .iter()
                        .find(|u| u.id == ids[1])
                        .map(|u| (u.dashing, u.own_dash.is_some())),
                    sessions[1].own_state_now().map(|s| (s.dash.is_some(), sessions[1].own_dash().is_some())),
                ];
                for (i, view) in views.into_iter().enumerate() {
                    let (dashing, own) = view.unwrap_or_default();
                    if dashing && !was[i] {
                        seen[i].push((at > 7.5, 0, 0));
                    }
                    if dashing {
                        let last = seen[i].last_mut().unwrap();
                        last.1 += 1;
                        last.2 += own as u32;
                    }
                    was[i] = dashing;
                }
                for i in 0..2 {
                    if sessions[i].should_send(t) {
                        up[i].send(sessions[i].input_packet(t), t);
                    }
                }
            }
            t += 0.002;
        }
        assert!(casts.iter().all(|c| c.1 == c.0), "casts told as dashes: {casts:?}");
        // (A short one ends in the cloud it makes, where Bastion can't see her.)
        assert!(casts[0].0 >= 6 && casts[1].0 >= 10, "casts: {casts:?}");
        for (who, seen) in ["Bastion", "Shade"].iter().zip(&seen) {
            type Seen<'a> = Vec<&'a (bool, u32, u32)>;
            let (hooks, dashes): (Seen, Seen) = seen.iter().partition(|m| m.0);
            assert!(hooks.len() >= 4 && dashes.len() >= 4, "{who} saw {seen:?}");
            assert!(hooks.iter().all(|m| m.2 == 0), "{who} took a hook for a dash: {seen:?}");
            assert!(dashes.iter().all(|m| m.2 == m.1), "{who} took a dash for a hook: {seen:?}");
        }
    }

    /// Whether a basic attack came to the blow is known to the one who swings and to the one who
    /// watches, over a jittery link: also when it's stopped, or walked out of, just before.
    #[test]
    fn a_blow_that_landed_is_told_from_a_swing_that_was_stopped() {
        use mftr_sim::{ChampionId, Vec2};
        // A melee champion's blow, and a shot being let go.
        for (who, away) in [(ChampionId::Rook, 150.0), (ChampionId::Wren, 450.0)] {
            let cfg = ServerConfig { seed: 5, scenario: Scenario::Duel, ..Default::default() };
            let mut server = ServerCore::new(cfg, 0.0);
            // [who swings, who watches]
            let mut sessions = [ClientSession::new(), ClientSession::new()];
            sessions[0].set_champion_request(Some(who));
            sessions[1].set_champion_request(Some(ChampionId::Bastion));
            let mut up = [41, 42].map(|s| SimLink::new(LinkProfile::MID, s));
            let mut down = [43, 44].map(|s| SimLink::new(LinkProfile::MID, s));
            let (mut t, mut next_hello, mut start) = (0.0, 0.0, None);
            // By round: the blow truly struck, and then for each of the two: it saw a swing, it was
            // told it landed.
            let mut rounds: Vec<(bool, [(bool, bool); 2])> = Vec::new();
            let (mut step, mut asked) = (0, false);
            while t < 75.0 {
                for (i, up) in up.iter_mut().enumerate() {
                    while let Some(p) = up.recv(t) {
                        for (to, bytes) in server.handle_packet(i as u64 + 1, &p, t) {
                            down[to as usize - 1].send(bytes, t);
                        }
                    }
                }
                if t >= server.next_tick_due() {
                    for (to, bytes) in server.step(t) {
                        down[to as usize - 1].send(bytes, t);
                    }
                }
                for i in 0..2 {
                    while let Some(p) = down[i].recv(t) {
                        sessions[i].handle_packet(&p, t);
                    }
                    sessions[i].update(t);
                }
                if sessions.iter().any(|s| s.phase() == Phase::Connecting) && t >= next_hello {
                    for i in 0..2 {
                        if sessions[i].phase() == Phase::Connecting {
                            up[i].send(sessions[i].hello_packet(t), t);
                        }
                    }
                    next_hello = t + 0.25;
                }
                if sessions.iter().all(|s| s.phase() == Phase::Playing) {
                    let t0 = *start.get_or_insert(t + 1.0);
                    let round = ((t - t0) / 3.0).floor();
                    let at = t - t0 - round * 3.0;
                    let ids = [sessions[0].unit(), sessions[1].unit()];
                    let mid = Vec2::new(500.0, 2000.0);
                    if t >= t0 && rounds.len() as f64 <= round {
                        for (unit, x) in ids.iter().zip([0.0, away]) {
                            let st = &mut server.world_mut().unit_mut(*unit).unwrap().state;
                            st.pos = mid + Vec2::new(x, 0.0);
                            st.health = 5000.0;
                            st.order = mftr_sim::Order::Idle;
                        }
                        rounds.push((false, [(false, false); 2]));
                        (step, asked) = (0, false);
                    }
                    if let Some(now) = rounds.last_mut() {
                        if step == 0 && at > 1.0 {
                            sessions[0].attack(ids[1], t);
                            step = 1;
                        }
                        let own = sessions[0].own_state_now().unwrap();
                        if step == 1
                            && let (Some(w), Some(now)) = (own.attack, sessions[0].input_sim_time(t))
                        {
                            // Let it land, stop, or walk on, with less than a tenth of it to go.
                            let left = w.fire_at.secs_since(now);
                            match round as u32 % 3 {
                                1 if left < 0.03 => sessions[0].stop(t),
                                2 if left < 0.03 => sessions[0].move_to(mid - Vec2::new(300.0, 0.0), t),
                                _ => None,
                            }
                            .inspect(|_| step = 2);
                        } else if step == 1 && now.1[0].1 {
                            sessions[0].stop(t);
                            step = 2;
                        }
                        now.0 |= server.world().unit(ids[1]).unwrap().state.health < 4990.0;
                        let watched = sessions[1].remote_render_units(t).into_iter().find(|u| u.id == ids[0]);
                        // One's own is asked the moment the swing is over, and never again.
                        let clock = sessions[0].input_sim_time(t).unwrap();
                        let ahead = sessions[0].own_blow().filter(|(at, _)| *at > clock);
                        let own_swings = own.attack.is_some() || ahead.is_some();
                        if own_swings && at > 1.0 {
                            now.1[0].0 = true;
                        } else if now.1[0].0 && !asked {
                            asked = true;
                            now.1[0].1 = sessions[0].own_blow().is_some_and(|(_, there)| there);
                        }
                        // Another's is listened for a while longer.
                        if let Some(u) = watched {
                            now.1[1].0 |= u.attacking && at > 1.0;
                            now.1[1].1 |= u.landed && !u.attacking && now.1[1].0;
                        }
                    }
                    for i in 0..2 {
                        if sessions[i].should_send(t) {
                            up[i].send(sessions[i].input_packet(t), t);
                        }
                    }
                }
                t += 0.002;
            }
            rounds.pop();
            let struck = rounds.iter().filter(|r| r.0).count();
            assert!(struck >= 6 && rounds.len() - struck >= 12, "{who:?}: {rounds:?}");
            let mut late = 0;
            for (i, (struck, [own, watched])) in rounds.iter().enumerate() {
                assert_eq!(*watched, (true, *struck), "{who:?}, round {i} (of {rounds:?})");
                assert!(own.0 && (*struck || !own.1), "{who:?} saw a blow that never was in round {i} ({rounds:?})");
                late += (*struck && !own.1) as u32;
            }
            // A stop that reached the server too late: the blow falls all the same, and nobody could
            // know when it had to be drawn.
            assert!(late <= 1, "{who:?}: {rounds:?}");
        }
    }

    /// Asking for a champion the server doesn't offer (`--champion` with a file only the client
    /// has): the server picks one, and the client can say which one was refused. One the server
    /// offers in a file of its own is found by name.
    #[test]
    fn a_champion_the_server_lacks_is_said_so() {
        let _turn = ROSTER.lock().unwrap_or_else(|e| e.into_inner());
        let file = include_str!("../../../art/champions/examples/jackstraw.champion.ron").to_string();
        let ours = mftr_sim::ChampionId::by_name("Jackstraw").or_else(|| {
            mftr_server::customs::Customs::load(vec![file.clone()]).unwrap();
            mftr_sim::ChampionId::by_name("Jackstraw")
        });
        assert!(ours.is_some());
        for offered in [false, true] {
            let customs =
                mftr_server::customs::Customs::load(if offered { vec![file.clone()] } else { vec![] }).unwrap();
            let mut server =
                ServerCore::new(ServerConfig { scenario: Scenario::Empty, customs, ..Default::default() }, 0.0);
            let mut session = ClientSession::new();
            session.set_champion_request(ours);
            let mut t = 0.0;
            while session.phase() != Phase::Playing && t < 10.0 {
                let packet = match session.phase() {
                    Phase::Connecting => session.hello_packet(t),
                    _ => session.input_packet(t),
                };
                let mut replies = server.handle_packet(1, &packet, t);
                if t >= server.next_tick_due() {
                    replies.extend(server.step(t));
                }
                for (_, bytes) in replies {
                    session.handle_packet(&bytes, t);
                }
                session.update(t);
                t += 0.02;
            }
            assert_eq!(session.phase(), Phase::Playing);
            assert_eq!(session.champion() == ours.unwrap(), offered);
            assert_eq!(session.champion_not_offered(), (!offered).then_some("Jackstraw"));
        }
    }

    /// Q13: over a lossy, jittery link with moving minions, every snapshot the client
    /// reconstructs from deltas equals, bit for bit, what the server recorded for it.
    #[test]
    fn delta_snapshots_reconstruct_exactly() {
        let mut server = ServerCore::new(ServerConfig { scenario: Scenario::MinionSandbox, ..Default::default() }, 0.0);
        let mut session = ClientSession::new();
        let (mut up, mut down) = (SimLink::new(LinkProfile::ROUGH, 1), SimLink::new(LinkProfile::ROUGH, 2));
        let mut bot = ClickBot::new(9);
        let (mut t, mut next_hello, mut checked) = (0.0, 0.0, 0u32);
        while t < 40.0 {
            while let Some(p) = up.recv(t) {
                for (_, bytes) in server.handle_packet(1, &p, t) {
                    down.send(bytes, t);
                }
            }
            if t >= server.next_tick_due() {
                for (_, bytes) in server.step(t) {
                    down.send(bytes, t);
                }
            }
            while let Some(p) = down.recv(t) {
                session.handle_packet(&p, t);
                if let Some((tick, units)) = session.reconstructed()
                    && let Some(sent) = server.sent_records(1, tick)
                {
                    assert_eq!(units, &sent, "tick {}", tick.0);
                    checked += 1;
                }
            }
            session.update(t);
            match session.phase() {
                Phase::Connecting | Phase::Lobby if t >= next_hello => {
                    up.send(session.hello_packet(t), t);
                    next_hello = t + 0.25;
                }
                Phase::Playing => {
                    bot.act(&mut session, t, t);
                    if session.should_send(t) {
                        up.send(session.input_packet(t), t);
                    }
                }
                _ => {}
            }
            t += 0.001;
        }
        assert!(checked > 800, "only {checked} snapshots checked");
    }
}
