//! Load test (13 §8): many matches in one hub, in process, with simulated players clicking
//! around the map (server bots fill the other seats and fight). Clients and links run on a
//! virtual clock with perfect links; only the hub's own work is timed, so the result is what
//! a server spends per match, without encryption or sockets.

use crate::report::ClickBot;
use mftr_client::{ClientSession, Phase};
use mftr_server::hub::{self, Hub, HubConfig};
use mftr_server::{Scenario, ServerConfig};
use std::time::Instant;

pub struct LoadConfig {
    pub matches: usize,
    /// Simulated players per match (bots take the other seats).
    pub humans: usize,
    pub scenario: Scenario,
    /// Seconds measured, after every match has started.
    pub seconds: f64,
    pub workers: usize,
    pub seed: u64,
    /// The players only watch: bots fight in every seat, with spells and items, and as many
    /// people (at most 8) are sent it all. One match (a development server's).
    pub watch: bool,
    /// A host's own champion files; the bots play them too.
    pub champion_files: Vec<String>,
    /// Who the bots play while the players watch, seat by seat (else in turn).
    pub lineup: Vec<mftr_sim::ChampionId>,
}

#[derive(Debug)]
pub struct LoadResult {
    pub matches: usize,
    pub clients: usize,
    pub ticks: u64,
    /// Hub time per tick (all matches): mean and worst, in milliseconds of wall time.
    pub step_ms: f64,
    pub step_ms_max: f64,
    /// Packets handled from clients, total milliseconds over the measured span.
    pub handle_ms: f64,
    /// Share of one core the hub kept busy (step + packets, over the measured span).
    pub busy: f64,
    /// Bytes per second to and from each client.
    pub down_per_client: f64,
    pub up_per_client: f64,
    /// Every tick measured, in milliseconds, from the same moment of the match on.
    pub every_ms: Vec<f32>,
}

/// The same load played `runs` times. The clock is virtual, so a tick has the same work in each,
/// and its least time is the game's own cost: what the others took on top is the machine being
/// busy with something else.
pub fn repeat(cfg: &LoadConfig, runs: usize) -> String {
    // (The first of all fetches the champion files and makes ready what's kept: it doesn't count.)
    run(&LoadConfig { seconds: 1.0, champion_files: cfg.champion_files.clone(), lineup: cfg.lineup.clone(), ..*cfg });
    let all: Vec<LoadResult> = (0..runs.max(1)).map(|_| run(cfg)).collect();
    let n = all.iter().map(|r| r.every_ms.len()).min().unwrap_or(0);
    let mut least: Vec<(f32, usize)> =
        (0..n).map(|i| (all.iter().map(|r| r.every_ms[i]).fold(f32::MAX, f32::min), i)).collect();
    let mean = least.iter().map(|(ms, _)| ms).sum::<f32>() / n.max(1) as f32;
    least.sort_by(|a, b| b.0.total_cmp(&a.0));
    let at = |q: f32| least.get((n as f32 * q) as usize).map_or(0.0, |l| l.0);
    let same = all.iter().all(|r| (r.down_per_client - all[0].down_per_client).abs() < 1e-6);
    let worst: Vec<String> = all.iter().map(|r| format!("{:.2}", r.step_ms_max)).collect();
    let top: Vec<String> = least.iter().take(5).map(|(ms, i)| format!("{ms:.2} (tick {i})")).collect();
    format!(
        "{n} ticks, {} runs{}\n  own cost: mean {mean:.3} ms, 99% under {:.3}, 99.9% under {:.3}, most {}\n  worst seen in each run: {} ms",
        all.len(),
        if same { ", each sending the same bytes" } else { ", which DIFFER: their ticks can't be compared" },
        at(0.01),
        at(0.001),
        top.join(", "),
        worst.join(", ")
    )
}

impl LoadResult {
    pub fn header() -> &'static str {
        "matches clients workers  tick avg  tick max   busy/core  per match   down/client  up/client"
    }

    pub fn row(&self, workers: usize) -> String {
        format!(
            "{:>7} {:>7} {:>7}  {:>6.2}ms  {:>6.2}ms  {:>8.1}%  {:>8.2}%  {:>8.1}KB/s {:>6.2}KB/s",
            self.matches,
            self.clients,
            workers,
            self.step_ms,
            self.step_ms_max,
            self.busy * 100.0,
            self.busy * 100.0 / self.matches.max(1) as f64,
            self.down_per_client / 1024.0,
            self.up_per_client / 1024.0,
        )
    }
}

struct Client {
    session: ClientSession,
    bot: ClickBot,
    joins_at: f64,
    next_hello: f64,
    readied: bool,
}

pub fn run(cfg: &LoadConfig) -> LoadResult {
    let queues = if cfg.watch {
        let map_name = hub::map_name(cfg.scenario).to_string();
        vec![hub::QueueSpec { scenario: cfg.scenario, coop: false, map_name, map: None }]
    } else {
        hub::hosted_queues(&[hub::ModeOffer::both(cfg.scenario)], &[])
    };
    let customs = mftr_server::customs::Customs::load(cfg.champion_files.clone()).expect("champion files");
    let champions = if customs.is_empty() {
        mftr_server::customs::ChampionPolicy::Official
    } else {
        mftr_server::customs::ChampionPolicy::Both
    };
    let queue = queues.iter().position(|q| !q.coop).expect("a Versus queue") as u8;
    let mut hub = Hub::new(HubConfig {
        queues,
        base: ServerConfig {
            seed: cfg.seed,
            max_players: 10,
            bots: 10,
            lobby: !cfg.watch,
            lineup: cfg.lineup.clone(),
            customs,
            champions,
            ..Default::default()
        },
        max_matches: cfg.matches,
        workers: cfg.workers,
        development: cfg.watch,
    });
    let size = mftr_sim::map::MapId::shared(cfg.scenario.map()).size;
    let n = cfg.matches * cfg.humans;
    let mut clients: Vec<Client> = (0..n)
        .map(|i| {
            let mut session = ClientSession::new();
            session.choose_queue(queue);
            session.set_spectate(cfg.watch);
            let mut bot = ClickBot::new(cfg.seed.wrapping_mul(1000) + i as u64);
            (bot.arena_min, bot.arena_max) = (0.0, size.x.min(size.y));
            // One match fills before the next opens: humans arrive a match at a time.
            Client { session, bot, joins_at: i as f64 * 0.02, next_hello: 0.0, readied: false }
        })
        .collect();

    let dt = 1.0 / 30.0;
    let mut t = 0.0;
    let mut measuring_from: Option<f64> = None;
    let (mut step_s, mut step_max, mut handle_s, mut ticks) = (0.0f64, 0.0f64, 0.0f64, 0u64);
    let (mut down, mut up) = (0u64, 0u64);
    let mut every_ms = Vec::new();
    let end_by = 120.0 + cfg.seconds;
    while t < end_by {
        t += dt;
        let measuring = measuring_from.is_some();
        // Clients act; their packets reach the hub at once, and its replies them.
        let mut replies: Vec<(u64, Vec<u8>)> = Vec::new();
        for (i, c) in clients.iter_mut().enumerate() {
            if t < c.joins_at {
                continue;
            }
            let key = i as u64 + 1;
            c.session.update(t);
            let mut packets = Vec::new();
            match c.session.phase() {
                Phase::Connecting | Phase::Lobby if t >= c.next_hello => {
                    packets.push(c.session.hello_packet(t));
                    if c.session.phase() == Phase::Lobby && !c.readied {
                        packets.push(c.session.lobby_packet(mftr_net::msg::LobbyAction::Ready(true)));
                        c.readied = true;
                    }
                    c.next_hello = t + 0.25;
                }
                // The host's champion files, piece by piece.
                Phase::Map if t >= c.next_hello => packets.extend(c.session.map_request_packet()),
                Phase::Playing => {
                    if !cfg.watch {
                        c.bot.act(&mut c.session, t, t);
                    }
                    if c.session.should_send(t) {
                        packets.push(c.session.input_packet(t));
                    }
                }
                _ => {}
            }
            for p in packets {
                if measuring {
                    up += p.len() as u64;
                }
                let started = Instant::now();
                let out = hub.handle_packet(key, &p, t);
                if measuring {
                    handle_s += started.elapsed().as_secs_f64();
                }
                replies.extend(out);
            }
        }
        for (to, bytes) in replies {
            if measuring {
                down += bytes.len() as u64;
            }
            if let Some(c) = clients.get_mut(to as usize - 1) {
                c.session.handle_packet(&bytes, t);
            }
        }
        // The hub ticks.
        while hub.next_tick_due().is_some_and(|due| t >= due) {
            let started = Instant::now();
            let out = hub.step(t);
            let cost = started.elapsed().as_secs_f64();
            if measuring {
                step_s += cost;
                step_max = step_max.max(cost);
                every_ms.push((cost * 1e3) as f32);
                ticks += 1;
            }
            for (to, bytes) in out {
                if measuring {
                    down += bytes.len() as u64;
                }
                if let Some(c) = clients.get_mut(to as usize - 1) {
                    c.session.handle_packet(&bytes, t);
                }
            }
            if hub.next_tick_due().is_some_and(|due| due <= t - 1.0) {
                break; // far behind: catch up next frame
            }
        }
        if measuring_from.is_none()
            && clients.iter().all(|c| c.session.phase() == Phase::Playing)
            && hub.instances().len() == cfg.matches
        {
            measuring_from = Some(t);
        }
        if measuring_from.is_some_and(|from| t - from >= cfg.seconds) {
            break;
        }
    }
    if measuring_from.is_none() {
        let phases: Vec<_> = clients.iter().map(|c| c.session.phase()).collect();
        eprintln!("never started: {phases:?}, {} instances", hub.instances().len());
    }
    let span = measuring_from.map_or(0.0, |from| t - from).max(1e-9);
    // Steps happen once per tick for all matches together (they share the tick grid).
    let tick_count = ticks.max(1) as f64;
    LoadResult {
        matches: hub.instances().len(),
        clients: n,
        ticks,
        step_ms: step_s * 1e3 / tick_count,
        step_ms_max: step_max * 1e3,
        handle_ms: handle_s * 1e3,
        busy: (step_s + handle_s) / span,
        down_per_client: down as f64 / span / n.max(1) as f64,
        up_per_client: up as f64 / span / n.max(1) as f64,
        every_ms,
    }
}
