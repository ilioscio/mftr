//! `mftr-server`: dedicated UDP match server, encrypted with the secure transport (D40). One
//! process on one port plays whatever its players ask for (13): they pick a queue, and the
//! server runs match instances of it, creating and stopping them as players come and go.
//!
//! Usage: mftr-server [--bind 0.0.0.0:7777] [--key FILE] [--seed N] [--modes aram,mayhem-coop,hyper,classic-versus,...]
//!                    [--map FILE.mftrmap]... [--max-matches N] [--workers N] [--replay DIR]
//!                    [--bot-tier recruit|veteran|elite|nightmare]
//!                    [--champion-file FILE.champion.ron]... [--champion-dir DIR] [--champions official|customs|both] [--player-champions on|off] [--champion-budget on|off]
//!        mftr-server --scenario NAME [--bots N] [--lobby] [--max-players N] [--map FILE.mftrmap] [...]
//!        mftr-server --local --modes MODE [--map FILE.mftrmap] [--bot-tier TIER] [--pick] [...]
//!        mftr-server --home --modes MODE [--bind ADDR] [--key FILE] [...]
//!        mftr-server [--key FILE] --fingerprint
//!
//! `--seed N` seeds everything random, each match drawing its own seed from it, so a run can be
//! played again; without it every start picks a fresh seed (and prints it), so no two runs play
//! the same matches.
//!
//! `--key FILE` (default `server.key`) holds the server's key; it is created on first start.
//! Clients pin it, so keep the file: a new key makes every client that met the server refuse
//! it. `--fingerprint` prints the key's fingerprint (creating the key if needed) and exits.
//!
//! By default the server offers ARAM, Mayhem, Hyper and Classic Versus/Co-op, plus five-seat
//! Mayhem: Horde co-op, with champion select and bots in every seat a human doesn't take;
//! `--modes` narrows the list (`aram` offers both sides, `aram-versus` or `aram-coop` one).
//! Each `--map FILE` (from the map editor) adds its modes on that map: Classic on a Classic
//! map, the ARAM modes on an ARAM map. `--max-matches N` caps the instances running at once;
//! `--workers N` threads step them (default: one per core). `--replay DIR` records every match
//! into DIR (rewritten every minute and when a match ends); check one with
//! `mftr-tools replay FILE`. `--bot-tier` (default veteran) is how well bots play (17 §3): the
//! starting choice of co-op champion select's vote, and the tier of Versus fill-ins.
//!
//! `--scenario NAME` (duel, aram, mayhem, hyper, classic, horde, minions, dodge, empty) offers that
//! scenario alone, for development: `--bots N` adds server bots (they count toward
//! `--max-players`), `--lobby` holds champion select first. Spectators can watch bots alone
//! there: a match starts for them, and runs while anyone watches.
//!
//! `--champion-file FILE` (up to 21) adds a custom champion (20, CR1d): checked like a pack and
//! sent to players before they join. `--champions` says which champions matches draw from:
//! `official`, `customs` or `both` (the default once any file is given).
//!
//! `--player-champions on` lets players bring their own champion files to champion select
//! (D83: checked the same way, then sent to everyone in the match). `--champion-budget off`
//! lifts the price budget for them, for sandbox play; the limits always apply.
//!
//! `--local` is the game's own server for playing against bots (13 §9): the client starts it and
//! owns it. It listens on 127.0.0.1 alone, on a free port the system picks, with a key made for
//! this run; it says where on one line (`local 127.0.0.1:PORT#FINGERPRINT`), and it ends as soon
//! as its standard input closes, which happens however the client ends, crashes included. With
//! `--map` it offers its modes on those maps only. `--pick`: players pick their champion in the
//! all-random modes too.
//!
//! `--home` is the same, for a match with friends on the home network (13 §10). It listens on
//! every address of this computer (port 7777 unless `--bind` says otherwise) but hears only the
//! home network: what comes from any other address is dropped unread. It keeps its key
//! (`--key`), as friends' games remember it; champion select waits for the player on this
//! computer, whose game started it; and it tells everyone when it ends.

use mftr_net::clock::Stopwatch;
use mftr_net::lan;
use mftr_net::msg::{self, RejectReason, ServerMessage};
use mftr_net::packet::PacketHeader;
use mftr_net::secure::{Fingerprint, Identity, Received, SecureServer};
use mftr_server::hub::{self, HOSTED_MODES, ModeOffer};
use mftr_server::{ClientKey, Hub, HubConfig, QueueSpec, Scenario, ServerConfig};
use std::collections::HashMap;
use std::io::BufRead;
use std::net::{SocketAddr, UdpSocket};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// `on` or `off` for `flag`.
fn on_off(v: Option<String>, flag: &str) -> bool {
    match v.as_deref() {
        Some("on") => true,
        Some("off") => false,
        _ => panic!(
            "{flag} needs on or off
{USAGE}"
        ),
    }
}

const USAGE: &str = "mftr-server [--bind ADDR] [--key FILE] [--fingerprint] [--seed N] [--modes aram,mayhem-coop,hyper,classic-versus,horde,...] [--map FILE.mftrmap]... [--max-matches N] [--workers N] [--replay DIR] [--bot-tier recruit|veteran|elite|nightmare] [--champion-file FILE.champion.ron]... [--champion-dir DIR] [--champions official|customs|both] [--pick]\n       mftr-server --local [...]\n       mftr-server --home [--bind ADDR] [...]\n       mftr-server --scenario duel|aram|mayhem|hyper|classic|horde|minions|dodge|empty [--bots N] [--lineup NAME,...] [--lobby] [--max-players N] [...]\n       mftr-server --version";
/// Told to end while hosting for friends: they're told, then it does.
static CLOSING: AtomicBool = AtomicBool::new(false);
/// The player asks for their own match to be paused (`--local`, 13 §9).
static PAUSE: AtomicBool = AtomicBool::new(false);
/// How long that may take, in milliseconds.
const GOODBYE_MS: u64 = 400;
/// Instances running at once, by default.
const MAX_MATCHES: usize = 32;

/// Client sessions: which core connection each address is, and back.
#[derive(Default)]
struct Peers {
    keys: HashMap<SocketAddr, ClientKey>,
    addrs: HashMap<ClientKey, SocketAddr>,
    next: ClientKey,
}

impl Peers {
    /// A fresh connection for `addr` (a new session replaces the old one).
    fn connect(&mut self, addr: SocketAddr) {
        self.next += 1;
        if let Some(old) = self.keys.insert(addr, self.next) {
            self.addrs.remove(&old);
        }
        self.addrs.insert(self.next, addr);
    }

    fn close(&mut self, addr: SocketAddr) {
        if let Some(k) = self.keys.remove(&addr) {
            self.addrs.remove(&k);
        }
    }
}

fn send_all(socket: &UdpSocket, secure: &mut SecureServer, peers: &Peers, packets: Vec<(ClientKey, Vec<u8>)>) {
    for (to, bytes) in packets {
        if let Some(addr) = peers.addrs.get(&to)
            && let Some(datagram) = secure.seal(*addr, &bytes)
        {
            let _ = socket.send_to(&datagram, addr);
        }
    }
}

/// A map file from the map editor: checked now (the server refuses one that breaks a rule).
fn read_map(path: &str) -> hub::HostedMap {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{path}: {e}"));
    if text.len() > mftr_sim::mapspec::MAX_TEXT_BYTES {
        panic!("{path}: a map file holds at most {} bytes", mftr_sim::mapspec::MAX_TEXT_BYTES);
    }
    let spec = mftr_sim::mapspec::MapSpec::parse(&text).unwrap_or_else(|e| panic!("{path}: {e}"));
    let problems = mftr_sim::mapspec::problems(&spec);
    if !problems.is_empty() {
        panic!("{path} can't be played yet:\n  {}", problems.join("\n  "));
    }
    println!("map: {} ({}, {path})", spec.name, spec.kind.key());
    hub::HostedMap { name: spec.name.clone(), kind: spec.kind, text: Arc::from(text.as_str()) }
}

/// A seed no other run has: from the standard library's per-process random keys, the clock and
/// the process id.
fn fresh_seed() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos()));
    h.write_u32(std::process::id());
    h.finish()
}

/// Where an instance's replay goes: `DIR/<started>-<queue>-<instance>.replay`.
fn replay_file(dir: &str, inst: &hub::Instance, queue: &QueueSpec) -> PathBuf {
    PathBuf::from(dir).join(format!("{}-{}-{}.replay", inst.created_unix, queue.slug(), inst.id))
}

/// `--local`: end with the client that started us. Its end of our standard input closes when it
/// says so, when it quits and when it's killed; nothing else needs to work for that, so a busy
/// or stuck server ends too.
fn end_with_the_client(say_goodbye: bool) {
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines() {
            match line.as_deref() {
                Ok("pause") => PAUSE.store(true, Ordering::Relaxed),
                Ok("resume") => PAUSE.store(false, Ordering::Relaxed),
                Ok(_) => {}
                Err(_) => break,
            }
        }
        if say_goodbye {
            CLOSING.store(true, Ordering::Relaxed);
            std::thread::sleep(Duration::from_millis(GOODBYE_MS));
        }
        std::process::exit(0);
    });
}

/// What a datagram is to a server that hosts for friends.
#[derive(Debug, PartialEq, Eq)]
enum Heard {
    /// From outside the home network: dropped unread.
    Outsider,
    /// A Join page asks what's hosted here, with this token.
    Asked(u32),
    /// For the match.
    Packet,
}

fn hear(home: bool, from: SocketAddr, datagram: &[u8]) -> Heard {
    if !home {
        return Heard::Packet;
    }
    if !lan::at_home(from.ip()) {
        return Heard::Outsider;
    }
    lan::asked(datagram).map_or(Heard::Packet, Heard::Asked)
}

/// Everyone hears that the host has stopped: twice, as a packet can be lost.
fn say_goodbye(socket: &UdpSocket, secure: &mut SecureServer, peers: &Peers) {
    let bye = msg::encode_server(&PacketHeader::default(), &ServerMessage::Reject { reason: RejectReason::Closing });
    for _ in 0..2 {
        send_all(socket, secure, peers, peers.addrs.keys().map(|k| (*k, bye.clone())).collect());
        std::thread::sleep(Duration::from_millis(15));
    }
}

/// Why the address a player wants to host on can't be had, in words for them.
fn cant_listen(bind: &str, e: &std::io::Error) -> String {
    let port = bind.rsplit(':').next().unwrap_or(bind);
    match e.kind() {
        // On Windows a port held for something else is "permission denied".
        std::io::ErrorKind::AddrInUse | std::io::ErrorKind::PermissionDenied => {
            format!("port {port} is taken by another program")
        }
        _ => format!("port {port} can't be used: {e}"),
    }
}

fn main() -> std::io::Result<()> {
    let mut bind: Option<String> = None;
    let mut local = false;
    let mut home = false;
    let mut replay_dir: Option<String> = None;
    let mut key_path = PathBuf::from("server.key");
    let mut fingerprint_only = false;
    let mut base = ServerConfig::default();
    let mut seed: Option<u64> = None;
    let mut scenario: Option<Scenario> = None;
    let mut modes: Option<Vec<ModeOffer>> = None;
    let mut maps: Vec<hub::HostedMap> = Vec::new();
    let mut champion_files: Vec<String> = Vec::new();
    let mut max_matches = MAX_MATCHES;
    let mut workers: Option<usize> = None;
    let (mut bots, mut lobby, mut max_players) = (None, false, None);
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--bind" => bind = Some(args.next().expect("--bind needs an address")),
            "--seed" => seed = Some(args.next().and_then(|v| v.parse().ok()).expect("--seed needs a number")),
            "--max-players" => {
                max_players = Some(args.next().and_then(|v| v.parse().ok()).expect("--max-players needs a number"))
            }
            "--bots" => bots = Some(args.next().and_then(|v| v.parse().ok()).expect("--bots needs a number")),
            "--lobby" => lobby = true,
            "--local" => local = true,
            "--home" => home = true,
            "--pick" => base.pick = true,
            "--bot-tier" => {
                let name = args.next().expect("--bot-tier needs a tier");
                base.bot_tier = mftr_server::Tier::by_name(&name)
                    .filter(|t| *t != mftr_server::Tier::Legacy)
                    .unwrap_or_else(|| panic!("unknown tier {name}: recruit, veteran, elite or nightmare\n{USAGE}"));
            }
            "--key" => key_path = args.next().expect("--key needs a file").into(),
            "--fingerprint" => fingerprint_only = true,
            "--replay" => {
                replay_dir = Some(args.next().expect("--replay needs a directory"));
                base.record = true;
            }
            "--max-matches" => {
                max_matches = args.next().and_then(|v| v.parse().ok()).expect("--max-matches needs a number")
            }
            "--workers" => workers = Some(args.next().and_then(|v| v.parse().ok()).expect("--workers needs a number")),
            "--scenario" => {
                let name = args.next().expect("--scenario needs a name");
                scenario = Some(Scenario::by_name(&name).unwrap_or_else(|| panic!("unknown scenario {name}\n{USAGE}")));
            }
            "--modes" => {
                let list = args.next().expect("--modes needs a list, like aram,classic-coop");
                modes = Some(
                    list.split(',')
                        .map(|name| ModeOffer::parse(name).unwrap_or_else(|e| panic!("{e}\n{USAGE}")))
                        .collect(),
                );
            }
            "--map" => maps.push(read_map(&args.next().expect("--map needs a file"))),
            "--champion-file" => {
                let path = args.next().expect("--champion-file needs a file");
                champion_files.push(std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}")));
            }
            "--champion-dir" => {
                // Every `*.champion.ron` in a folder (e.g. art/champions/examples).
                let dir = args.next().expect("--champion-dir needs a folder");
                let mut paths: Vec<std::path::PathBuf> = std::fs::read_dir(&dir)
                    .unwrap_or_else(|e| panic!("{dir}: {e}"))
                    .filter_map(|e| e.ok().map(|e| e.path()))
                    .filter(|p| p.to_string_lossy().ends_with(".champion.ron"))
                    .collect();
                paths.sort();
                for p in paths {
                    champion_files.push(std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display())));
                }
            }
            "--champions" => {
                let name = args.next().expect("--champions needs official, customs or both");
                base.champions = mftr_server::customs::ChampionPolicy::by_name(&name)
                    .unwrap_or_else(|| panic!("--champions {name}: official, customs or both\n{USAGE}"));
            }
            "--lineup" => {
                let names = args.next().expect("--lineup needs NAME,NAME,...");
                let of =
                    |n: &str| mftr_sim::ChampionId::by_name(n).unwrap_or_else(|| panic!("--lineup: no champion {n}"));
                base.lineup = names.split(',').map(of).collect();
            }
            "--player-champions" => {
                base.player_champions = on_off(args.next(), "--player-champions");
            }
            "--champion-budget" => {
                base.champion_budget = on_off(args.next(), "--champion-budget");
            }
            "-h" | "--help" => {
                println!("{USAGE}");
                return Ok(());
            }
            "-V" | "--version" => {
                println!("mftr-server {} (protocol {})", mftr_net::RELEASE, mftr_net::PROTOCOL_VERSION);
                return Ok(());
            }
            other => panic!("unknown argument {other}\n{USAGE}"),
        }
    }

    if local {
        if bind.is_some() || scenario.is_some() || fingerprint_only {
            panic!("--local picks its own address and key, and plays --modes\n{USAGE}");
        }
        end_with_the_client(false);
        // One player, who chose everything already: nobody to wait for.
        base.ready_seconds = 0.0;
    }
    if home {
        if local || scenario.is_some() || fingerprint_only {
            panic!("--home hosts --modes for friends: no --local, --scenario or --fingerprint\n{USAGE}");
        }
        end_with_the_client(true);
        base.waits_for_host = true;
    }
    let bind = bind.unwrap_or_else(|| if local { "127.0.0.1:0" } else { "0.0.0.0:7777" }.to_string());

    let mut queues = match scenario {
        // One scenario, for development: as configured.
        Some(scenario) => {
            if modes.is_some() || maps.len() > 1 {
                panic!("--scenario offers one scenario: no --modes, and at most one --map\n{USAGE}");
            }
            base.bots = bots.unwrap_or(0);
            base.lobby = lobby;
            base.max_players = max_players.unwrap_or(base.max_players);
            if scenario == Scenario::Horde {
                base.max_players = mftr_sim::horde::PLAYERS;
                base.bots = mftr_sim::horde::PLAYERS;
                base.lobby = true;
                base.coop = true;
            }
            let map = maps.pop();
            if let Some(m) = &map
                && hub::map_kind(scenario) != Some(m.kind)
            {
                panic!("{} is a {} map: --scenario {} can't be played on it", m.name, m.kind.key(), scenario.name());
            }
            let name = map.as_ref().map_or(hub::map_name(scenario).to_string(), |m| m.name.clone());
            vec![QueueSpec { scenario, coop: scenario == Scenario::Horde, map_name: name, map: map.map(|m| m.text) }]
        }
        // Hosted: every full-match queue, with champion select and bots in every free seat.
        None => {
            if bots.is_some() || lobby || max_players.is_some() {
                panic!("--bots, --lobby and --max-players go with --scenario\n{USAGE}");
            }
            base.max_players = 10;
            base.bots = 10;
            base.lobby = true;
            let modes = modes.unwrap_or_else(|| HOSTED_MODES.map(ModeOffer::both).to_vec());
            hub::hosted_queues(&modes, &maps)
        }
    };
    if (local || home) && !maps.is_empty() {
        queues.retain(|q| q.map.is_some());
        if queues.is_empty() {
            panic!("the map can't be played in this mode");
        }
    }
    if let Some(dir) = &replay_dir {
        std::fs::create_dir_all(dir)?;
    }
    // Custom champions (CR1d): checked like packs, offered by `--champions`.
    base.customs = mftr_server::customs::Customs::load(champion_files).unwrap_or_else(|e| panic!("{e}"));
    if !base.customs.is_empty() && base.champions == mftr_server::customs::ChampionPolicy::Official {
        base.champions = mftr_server::customs::ChampionPolicy::Both;
    }

    let (identity, created) =
        if local { (Identity::generate(), false) } else { Identity::load_or_create(&key_path, "server key")? };
    if fingerprint_only {
        println!("{}", identity.fingerprint());
        return Ok(());
    }
    if created {
        println!("created a new server key in {}", key_path.display());
    }

    base.seed = seed.unwrap_or_else(fresh_seed);
    let socket = match UdpSocket::bind(&bind) {
        Err(e) if home => {
            eprintln!("{}", cant_listen(&bind, &e));
            std::process::exit(1);
        }
        other => other?,
    };
    socket.set_nonblocking(true)?;
    let address = socket.local_addr()?;
    if local {
        println!("local {address}#{}", identity.fingerprint());
    } else if home {
        // Where the host's own game joins.
        println!("local 127.0.0.1:{}#{}", address.port(), identity.fingerprint());
    }
    println!("mftr-server {} listening on {address} (protocol {})", mftr_net::RELEASE, mftr_net::PROTOCOL_VERSION);
    println!(
        "key fingerprint {}: players can pin it with HOST:{}#{}",
        identity.fingerprint(),
        address.port(),
        identity.fingerprint()
    );
    println!("seed {} (play these matches again with --seed {0})", base.seed);
    println!("{} queues, up to {max_matches} matches at once:", queues.len());
    for q in &queues {
        println!("  {}", q.slug());
    }

    // What bots know of each hosted map, built on a thread of its own before players come.
    let maps: Vec<std::sync::Arc<mftr_sim::map::Map>> = queues
        .iter()
        .map(|q| match &q.map {
            Some(text) => {
                let spec = mftr_sim::mapspec::MapSpec::parse(text).expect("the map file reads");
                let map = mftr_sim::mapspec::build(&spec, mftr_sim::map::MapId::Custom);
                let map = if q.scenario == Scenario::Horde { mftr_sim::map::for_horde(map) } else { map };
                std::sync::Arc::new(map)
            }
            None => q.scenario.map().shared(),
        })
        .collect();
    std::thread::spawn(move || {
        for map in &maps {
            mftr_bots::warm_up(map);
        }
    });

    let clock = Instant::now();
    let now = || clock.elapsed().as_secs_f64();
    // The matches' own time, which a pause stops. Connections live by `now`.
    let mut pause = Stopwatch::default();
    let workers = workers.unwrap_or_else(|| std::thread::available_parallelism().map_or(1, |n| n.get()));
    let development = scenario.is_some();
    let mut hub = Hub::new(HubConfig { queues, base, max_matches, workers, development });
    let mut secure = SecureServer::new(identity);
    let mut peers = Peers::default();
    let mut buf = [0u8; 2048];
    let mut last_expire = now();
    let mut last_report = now();
    // Time spent stepping the matches each tick (all of them, on every worker), against the
    // tick's 33 ms.
    let (mut busy, mut steps, mut step_max) = (0.0f64, 0u32, 0.0f64);
    // Per instance: when its replay was last written, and whether its match had a winner.
    let mut saves: HashMap<u32, (f64, bool)> = HashMap::new();
    let mut seen: HashMap<u32, f64> = HashMap::new();

    let mut outsiders = false;
    loop {
        if CLOSING.load(Ordering::Relaxed) {
            say_goodbye(&socket, &mut secure, &peers);
            println!("the host stopped hosting");
            return Ok(());
        }
        loop {
            match socket.recv_from(&mut buf) {
                // Hosting for friends, nothing but the home network is heard: not even through a
                // port the router forwards.
                Ok((n, from)) => match hear(home, from, &buf[..n]) {
                    Heard::Outsider => {
                        if !std::mem::replace(&mut outsiders, true) {
                            println!("dropping what comes from outside the home network ({from})");
                        }
                    }
                    Heard::Asked(token) => {
                        let _ = socket.send_to(&hub.game().answer(token), from);
                    }
                    Heard::Packet => match secure.receive(from, &buf[..n], now()) {
                        Received::Reply(reply) => {
                            let _ = socket.send_to(&reply, from);
                        }
                        Received::Replies(replies) => {
                            for reply in replies {
                                let _ = socket.send_to(&reply, from);
                            }
                        }
                        Received::Connected { client } => {
                            println!("player {} connected from {from}", Fingerprint::of(&client));
                            peers.connect(from);
                            if home && from.ip().is_loopback() {
                                hub.set_host(peers.next);
                            }
                        }
                        Received::Data(packet) => {
                            // (While paused nothing is taken in: an order would wait for the match.)
                            if let Some(&key) = peers.keys.get(&from).filter(|_| !pause.held()) {
                                let out = hub.handle_packet(key, &packet, pause.at(now()));
                                send_all(&socket, &mut secure, &peers, out);
                            }
                        }
                        Received::Nothing => {}
                    },
                },
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == std::io::ErrorKind::ConnectionReset => continue, // Windows ICMP noise
                // Windows: a datagram longer than ours ever are (10040), or one of ours that a
                // router gave up on (10052). Neither is a reason to end everybody's match.
                Err(e) if cfg!(windows) && matches!(e.raw_os_error(), Some(10040 | 10052)) => continue,
                Err(e) => return Err(e),
            }
        }

        if local && PAUSE.load(Ordering::Relaxed) != pause.held() {
            // Only for somebody alone in their match.
            let alone = peers.addrs.len() == 1
                && matches!(hub.instances(), [m] if !m.core.in_champion_select()
                    && m.core.connected_humans() == 1 && m.core.spectators() == 0);
            if pause.held() {
                pause.hold(false, now());
                println!("resumed");
            } else if alone {
                pause.hold(true, now());
                println!("paused");
            } else {
                PAUSE.store(false, Ordering::Relaxed);
                println!("not paused: only a player alone in their match can");
            }
        }

        let t = now();
        if !pause.held() && hub.next_tick_due().is_some_and(|due| pause.at(t) >= due) {
            let started = Instant::now();
            let out = hub.step(pause.at(t));
            send_all(&socket, &mut secure, &peers, out);
            let cost = started.elapsed().as_secs_f64();
            busy += cost;
            steps += 1;
            step_max = step_max.max(cost);
        }

        // Matches that started and stopped; replays.
        for inst in hub.instances() {
            if let std::collections::hash_map::Entry::Vacant(e) = seen.entry(inst.id) {
                e.insert(t);
                println!("match {} started: {}", inst.id, hub.queues()[inst.queue].slug());
            }
            if let Some(dir) = &replay_dir {
                let winner = inst.core.world().game().winner.is_some();
                let (last, had) = saves.entry(inst.id).or_insert((t, false));
                if (winner && !*had) || t - *last >= 60.0 {
                    let path = replay_file(dir, inst, &hub.queues()[inst.queue]);
                    if let Err(e) = std::fs::write(&path, inst.core.game().replay().to_text()) {
                        eprintln!("could not write replay {}: {e}", path.display());
                    }
                    *last = t;
                }
                *had = winner;
            }
        }
        for inst in hub.take_stopped() {
            let ran = t - seen.remove(&inst.id).unwrap_or(t);
            println!("match {} stopped after {}:{:02}: nobody left", inst.id, ran as u32 / 60, ran as u32 % 60);
            saves.remove(&inst.id);
            if let Some(dir) = &replay_dir {
                let path = replay_file(dir, &inst, &hub.queues()[inst.queue]);
                if let Err(e) = std::fs::write(&path, inst.core.game().replay().to_text()) {
                    eprintln!("could not write replay {}: {e}", path.display());
                }
            }
        }

        if t - last_expire >= 1.0 {
            for addr in secure.expire(t) {
                peers.close(addr);
            }
            last_expire = t;
        }

        if t - last_report >= 5.0 {
            let span = t - last_report;
            if !hub.instances().is_empty() || busy > 0.0 {
                let humans: usize = hub.instances().iter().map(|i| i.core.connected_humans()).sum();
                let bots: usize = hub.instances().iter().map(|i| i.core.bot_count()).sum();
                let s = hub.stats(true);
                println!(
                    "matches {}  players {humans} (+{bots} bots)  cmds {} (late {}, dropped {})  in {:.1} KB/s  out {:.1} KB/s  tick {:.2} ms (max {:.2}) of {:.0}",
                    hub.instances().len(),
                    s.commands,
                    s.commands_late,
                    s.commands_dropped,
                    s.bytes_in as f64 / 1024.0 / span,
                    s.bytes_out as f64 / 1024.0 / span,
                    busy * 1e3 / steps.max(1) as f64,
                    step_max * 1e3,
                    mftr_sim::TICK_DT_F64 * 1e3,
                );
            }
            (busy, steps, step_max) = (0.0, 0, 0.0);
            last_report = t;
        }

        let wait = hub.next_tick_due().map_or(0.001, |due| (due - pause.at(now())).clamp(0.0, 0.001));
        std::thread::sleep(Duration::from_secs_f64(wait));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A server for friends hears the home network and nothing else, whatever is sent: a hello,
    /// a question or noise. A dedicated server hears everyone.
    #[test]
    fn hosting_for_friends_outsiders_arent_heard() {
        let packets: [&[u8]; 4] = [&lan::ask(7), &[1; 200], &[5; 40], &[]];
        for p in packets {
            for ip in ["203.0.113.7:7777", "100.64.0.1:1", "[2001:db8::1]:5", "[::ffff:203.0.113.7]:5"] {
                assert_eq!(hear(true, ip.parse().unwrap(), p), Heard::Outsider, "{ip}");
                assert_eq!(hear(false, ip.parse().unwrap(), p), Heard::Packet, "{ip}");
            }
            for ip in ["192.168.1.7:7777", "10.0.0.2:1", "127.0.0.1:5", "[fe80::1]:5"] {
                assert_ne!(hear(true, ip.parse().unwrap(), p), Heard::Outsider, "{ip}");
            }
        }
        assert_eq!(hear(true, "192.168.1.7:7777".parse().unwrap(), &lan::ask(7)), Heard::Asked(7));
    }

    #[test]
    fn a_taken_port_is_said_plainly() {
        let held = UdpSocket::bind("127.0.0.1:0").unwrap();
        let at = held.local_addr().unwrap().to_string();
        let why = cant_listen(&at, &UdpSocket::bind(&at).unwrap_err());
        assert_eq!(why, format!("port {} is taken by another program", held.local_addr().unwrap().port()));
    }
}
