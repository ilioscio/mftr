//! One server, many matches (13, D57): the hub offers queues, places each player in a match
//! instance of the queue they pick (an instance is a whole `ServerCore`), creates instances as
//! they fill and stops them once their humans are gone.

use crate::{ClientKey, Scenario, ServerConfig, ServerCore, ServerStats};
use mftr_net::PROTOCOL_VERSION;
use mftr_net::msg::{self, ClientMessage, QueueInfo, RejectReason, ServerMessage};
use mftr_net::packet::{PacketHeader, SendTracker};
use mftr_sim::TICK_DT_F64;
use mftr_sim::mapspec::MapKind;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};

/// The modes a hosted server offers (13 §1): full matches only.
pub const HOSTED_MODES: [Scenario; 5] =
    [Scenario::Aram, Scenario::Mayhem, Scenario::Hyper, Scenario::Classic, Scenario::Horde];
/// A connection that picked no queue is forgotten after this long without a word.
const FRONT_TIMEOUT: f64 = 30.0;

/// One queue: a scenario on a map, Versus or Co-op vs bots.
#[derive(Clone, Debug)]
pub struct QueueSpec {
    pub scenario: Scenario,
    pub coop: bool,
    /// The map's name, shown to players.
    pub map_name: String,
    /// A custom map's text (`*.mftrmap`), played instead of the scenario's map.
    pub map: Option<Arc<str>>,
}

impl QueueSpec {
    /// A short name for logs and replay files, like `classic-coop-crossroads`.
    pub fn slug(&self) -> String {
        let map: String = self
            .map_name
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' })
            .collect();
        let map = map.split('-').filter(|w| !w.is_empty()).collect::<Vec<_>>().join("-");
        format!("{}-{}-{map}", self.scenario.name(), if self.coop { "coop" } else { "versus" })
    }
}

/// The name of a built-in scenario's map.
pub fn map_name(scenario: Scenario) -> &'static str {
    match scenario.map() {
        mftr_sim::map::MapId::Open => "Open ground",
        mftr_sim::map::MapId::Arena => "The Arena",
        mftr_sim::map::MapId::Bridge => "The Bridge",
        mftr_sim::map::MapId::HordeBridge => "The Bridge",
        mftr_sim::map::MapId::Crossroads | mftr_sim::map::MapId::Custom => "Crossroads",
    }
}

/// A mode a hosted server offers, and on which sides (13 §1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ModeOffer {
    pub scenario: Scenario,
    pub versus: bool,
    pub coop: bool,
}

impl ModeOffer {
    /// Versus and Co-op.
    pub fn both(scenario: Scenario) -> Self {
        Self { scenario, versus: scenario != Scenario::Horde, coop: true }
    }

    /// `aram` (both sides), `aram-versus` or `aram-coop`; full matches only.
    pub fn parse(name: &str) -> Result<Self, String> {
        let name = name.trim();
        let (mode, versus, coop) = match (name.strip_suffix("-versus"), name.strip_suffix("-coop")) {
            (Some(m), _) => (m, true, false),
            (_, Some(m)) => (m, false, true),
            _ => (name, true, true),
        };
        let scenario = Scenario::by_name(mode).ok_or(format!("unknown mode {name}"))?;
        if !HOSTED_MODES.contains(&scenario) {
            return Err(format!("{mode} isn't a full match: run it alone with --scenario {mode}"));
        }
        if scenario == Scenario::Horde {
            if name.ends_with("-versus") {
                return Err("Horde is a five-champion co-op mode; use horde or horde-coop".into());
            }
            return Ok(Self { scenario, versus: false, coop: true });
        }
        Ok(Self { scenario, versus, coop })
    }

    /// `offers`, a mode's sides merged into one entry, in order of first mention.
    pub fn merge(offers: &[ModeOffer]) -> Vec<ModeOffer> {
        let mut out: Vec<ModeOffer> = Vec::new();
        for o in offers {
            match out.iter_mut().find(|m| m.scenario == o.scenario) {
                Some(m) => {
                    m.versus |= o.versus;
                    m.coop |= o.coop;
                }
                None => out.push(*o),
            }
        }
        out
    }
}

/// A map file a server hosts (from the map editor, 12 §4).
#[derive(Clone, Debug)]
pub struct HostedMap {
    pub name: String,
    pub kind: MapKind,
    pub text: Arc<str>,
}

/// The kind of map a scenario is played on, if it can be played on a map file: Classic on
/// Classic maps, the ARAM modes on ARAM maps.
pub fn map_kind(scenario: Scenario) -> Option<MapKind> {
    match scenario {
        Scenario::Classic => Some(MapKind::Classic),
        Scenario::Aram | Scenario::Mayhem | Scenario::Hyper | Scenario::Horde => Some(MapKind::Aram),
        _ => None,
    }
}

/// A hosted server's queues: each mode on its sides (Versus, Co-op), on its built-in map
/// (Crossroads, The Bridge) and on each of `maps` of its kind.
pub fn hosted_queues(modes: &[ModeOffer], maps: &[HostedMap]) -> Vec<QueueSpec> {
    let mut queues = Vec::new();
    for offer in ModeOffer::merge(modes) {
        let scenario = offer.scenario;
        let mut boards = vec![(map_name(scenario).to_string(), None)];
        boards.extend(
            maps.iter().filter(|m| map_kind(scenario) == Some(m.kind)).map(|m| (m.name.clone(), Some(m.text.clone()))),
        );
        for (map_name, map) in boards {
            for coop in [false, true] {
                if (coop && offer.coop) || (!coop && offer.versus && scenario != Scenario::Horde) {
                    queues.push(QueueSpec { scenario, coop, map_name: map_name.clone(), map: map.clone() });
                }
            }
        }
    }
    queues
}

#[derive(Clone, Debug)]
pub struct HubConfig {
    pub queues: Vec<QueueSpec>,
    /// Each instance's settings, apart from its scenario, map, side and seed.
    pub base: ServerConfig,
    /// Instances running at once, at most (13 §2: past it, players are told the server is
    /// busy).
    pub max_matches: usize,
    /// Threads that step instances (13 §5); 1 steps them in turn.
    pub workers: usize,
    /// A development server (`--scenario`): spectators may watch bots alone (a match is
    /// started for them if none runs), and a match keeps running while anyone watches it.
    pub development: bool,
}

/// One match instance.
pub struct Instance {
    pub id: u32,
    /// Index into the hub's queues.
    pub queue: usize,
    pub core: ServerCore,
    /// When it was created: server clock, and Unix seconds (replay file names).
    pub created: f64,
    pub created_unix: u64,
}

type Packets = Vec<(ClientKey, Vec<u8>)>;

/// Threads that step matches (13 §5). They live as long as the hub, so what a thread keeps
/// between ticks (pathfinding's scratch grid, megabytes) is built once, not every tick. Each
/// tick the due matches are handed over and come back stepped.
struct Pool {
    jobs: Vec<Sender<(Vec<Instance>, f64)>>,
    done: Receiver<(Vec<Instance>, Packets)>,
}

impl Pool {
    fn new(workers: usize) -> Self {
        let (done_tx, done) = channel();
        let jobs = (0..workers)
            .map(|n| {
                let (tx, rx) = channel::<(Vec<Instance>, f64)>();
                let done_tx = done_tx.clone();
                std::thread::Builder::new()
                    .name(format!("mftr-matches-{n}"))
                    .spawn(move || {
                        for (mut batch, now) in rx {
                            let out: Packets = batch.iter_mut().flat_map(|i| i.core.step(now)).collect();
                            if done_tx.send((batch, out)).is_err() {
                                break;
                            }
                        }
                    })
                    .expect("a worker thread");
                tx
            })
            .collect();
        Self { jobs, done }
    }

    /// Step `due` (all at `now`), spread over the workers; returns them and their packets.
    fn step(&self, due: Vec<Instance>, now: f64) -> (Vec<Instance>, Packets) {
        let n = self.jobs.len().min(due.len());
        let mut batches: Vec<Vec<Instance>> = (0..n).map(|_| Vec::new()).collect();
        for (i, inst) in due.into_iter().enumerate() {
            batches[i % n].push(inst);
        }
        for (job, batch) in self.jobs.iter().zip(batches) {
            job.send((batch, now)).expect("a worker stopped");
        }
        let (mut back, mut out) = (Vec::new(), Vec::new());
        for _ in 0..n {
            let (batch, packets) = self.done.recv().expect("a match's step panicked");
            back.extend(batch);
            out.extend(packets);
        }
        (back, out)
    }
}

/// A connection that hasn't picked a queue yet.
struct Front {
    send: SendTracker,
    last_heard: f64,
}

pub struct Hub {
    cfg: HubConfig,
    /// Hosting for friends (13 §10): the connection of the player who hosts.
    host: Option<ClientKey>,
    instances: Vec<Instance>,
    /// Which instance each placed connection talks to.
    routes: BTreeMap<ClientKey, u32>,
    front: BTreeMap<ClientKey, Front>,
    next_id: u32,
    /// Instances that stopped since `take_stopped` (their replays).
    stopped: Vec<Instance>,
    /// With more than one worker.
    pool: Option<Pool>,
    /// Packets handled before a connection was placed.
    pub stats: ServerStats,
}

impl Hub {
    pub fn new(cfg: HubConfig) -> Self {
        assert!(!cfg.queues.is_empty(), "a server offers at least one queue");
        assert!(cfg.queues.len() <= msg::MAX_QUEUES, "at most {} queues", msg::MAX_QUEUES);
        Self {
            host: None,
            instances: Vec::new(),
            routes: BTreeMap::new(),
            front: BTreeMap::new(),
            next_id: 1,
            stopped: Vec::new(),
            pool: (cfg.workers > 1).then(|| Pool::new(cfg.workers)),
            stats: ServerStats::default(),
            cfg,
        }
    }

    pub fn queues(&self) -> &[QueueSpec] {
        &self.cfg.queues
    }

    /// `key` is the player who hosts: champion select waits for them.
    pub fn set_host(&mut self, key: ClientKey) {
        self.host = Some(key);
    }

    /// Hosting for friends: what the Join page of a friend's game shows of it (13 §10).
    pub fn game(&self) -> mftr_net::lan::Game {
        let q = &self.cfg.queues[0];
        let inst = self.instances.iter().max_by_key(|i| i.core.connected_humans());
        let seats = if q.scenario == Scenario::Horde { mftr_sim::horde::PLAYERS } else { self.cfg.base.max_players };
        mftr_net::lan::Game {
            protocol: PROTOCOL_VERSION,
            release: mftr_net::RELEASE.to_string(),
            mode: q.scenario.mode().label().to_string(),
            map: q.map_name.clone(),
            coop: q.coop,
            playing: inst.is_some_and(|i| !i.core.in_champion_select()),
            humans: inst.map_or(0, |i| i.core.connected_humans().min(255) as u8),
            // Humans' seats: in co-op the other team is bots.
            seats: if q.coop && q.scenario != Scenario::Horde { seats.div_ceil(2) } else { seats },
        }
    }

    pub fn instances(&self) -> &[Instance] {
        &self.instances
    }

    /// The instance connection `key` was placed in.
    pub fn instance_of(&self, key: ClientKey) -> Option<&Instance> {
        let id = self.routes.get(&key)?;
        self.instances.iter().find(|i| i.id == *id)
    }

    /// Instances stopped since the last call.
    pub fn take_stopped(&mut self) -> Vec<Instance> {
        std::mem::take(&mut self.stopped)
    }

    /// Handle one incoming datagram: placed connections talk to their instance; anyone else
    /// may only say hello (and pick a queue).
    pub fn handle_packet(&mut self, from: ClientKey, bytes: &[u8], now: f64) -> Vec<(ClientKey, Vec<u8>)> {
        if let Some(&id) = self.routes.get(&from) {
            if let Some(inst) = self.instances.iter_mut().find(|i| i.id == id) {
                let out = inst.core.handle_packet(from, bytes, now);
                if !inst.core.knows(from) {
                    // Said goodbye (or was turned away): back to the front desk.
                    self.routes.remove(&from);
                }
                return out;
            }
            self.routes.remove(&from);
        }
        self.stats.bytes_in += bytes.len() as u64;
        let message = match msg::decode_client(bytes) {
            Ok((_, m @ (ClientMessage::Hello { .. } | ClientMessage::MapRequest { .. }))) => m,
            _ => {
                self.stats.decode_errors += 1;
                return Vec::new();
            }
        };
        let customs = &self.cfg.base.customs;
        let (protocol, resume, spectate, queue, roster) = match message {
            ClientMessage::Hello { protocol, resume, spectate, queue, roster, .. } => {
                (protocol, resume, spectate, queue, roster)
            }
            // Before joining: a piece of one of the server's champion files (CR1d).
            ClientMessage::MapRequest { hash, have } => {
                let Some(text) = customs.file(hash).cloned() else { return Vec::new() };
                let header = self.front_header(from, now);
                let Some(bytes) = crate::file_chunk(&text, hash, have, &header) else { return Vec::new() };
                self.stats.bytes_out += bytes.len() as u64;
                return vec![(from, bytes)];
            }
            _ => return Vec::new(),
        };
        if protocol != PROTOCOL_VERSION {
            return vec![(from, self.reject(RejectReason::ProtocolMismatch))];
        }
        // The client loads the server's champion files before anything else (CR1d).
        if !customs.is_empty() && roster != customs.hash() {
            let roster =
                ServerMessage::Roster { files: customs.roster(), host: customs.files.len() as u8, budget: true };
            let header = self.front_header(from, now);
            let bytes = msg::encode_server(&header, &roster);
            self.stats.bytes_out += bytes.len() as u64;
            return vec![(from, bytes)];
        }
        // A returning player goes back to the instance holding their seat.
        if let Some(i) = self.instances.iter().position(|i| i.core.holds_token(resume)) {
            let id = self.instances[i].id;
            return self.place(from, id, bytes, now);
        }
        let queue = match queue {
            Some(q) if (q as usize) < self.cfg.queues.len() => q as usize,
            None if self.cfg.queues.len() == 1 => 0,
            _ => return self.queues_packet(from, now).into_iter().collect(),
        };
        let target = match spectate {
            true if self.cfg.development => {
                self.busiest(queue).or_else(|| self.instances.iter().find(|i| i.queue == queue).map(|i| i.id))
            }
            true => self.busiest(queue),
            false => self.with_room(queue),
        };
        let id = match target {
            Some(id) => id,
            None if spectate && !self.cfg.development => {
                return vec![(from, self.reject(RejectReason::NothingToWatch))];
            }
            None if self.instances.len() >= self.cfg.max_matches => {
                return vec![(from, self.reject(RejectReason::ServerBusy))];
            }
            None => {
                let inst = self.create(queue, now);
                if !spectate && !inst.core.has_room() {
                    // Its bots take every seat (`--bots` counts toward `--max-players`): a
                    // match started for the newcomer would turn them away and stop at once.
                    return vec![(from, self.reject(RejectReason::ServerFull))];
                }
                let id = inst.id;
                self.instances.push(inst);
                id
            }
        };
        self.place(from, id, bytes, now)
    }

    /// Route `from` to instance `id` and hand it the hello.
    fn place(&mut self, from: ClientKey, id: u32, hello: &[u8], now: f64) -> Vec<(ClientKey, Vec<u8>)> {
        self.front.remove(&from);
        let Some(inst) = self.instances.iter_mut().find(|i| i.id == id) else { return Vec::new() };
        inst.core.host = self.host;
        let out = inst.core.handle_packet(from, hello, now);
        if inst.core.knows(from) {
            self.routes.insert(from, id);
        }
        out
    }

    /// The queue's instance a new player joins (13 §2): of those with room, the one with the
    /// most humans; on a tie, one in champion select, then the oldest.
    fn with_room(&self, queue: usize) -> Option<u32> {
        self.instances
            .iter()
            .filter(|i| i.queue == queue && i.core.has_room())
            .max_by_key(|i| (i.core.humans(), i.core.in_champion_select(), std::cmp::Reverse(i.id)))
            .map(|i| i.id)
    }

    /// The queue's instance with the most humans (for a spectator).
    fn busiest(&self, queue: usize) -> Option<u32> {
        self.instances
            .iter()
            .filter(|i| i.queue == queue && i.core.connected_humans() > 0)
            .max_by_key(|i| (i.core.connected_humans(), std::cmp::Reverse(i.id)))
            .map(|i| i.id)
    }

    /// A new instance of `queue` (the caller adds it to the hub).
    fn create(&mut self, queue: usize, now: f64) -> Instance {
        let id = self.next_id;
        self.next_id += 1;
        let q = &self.cfg.queues[queue];
        let cfg = ServerConfig {
            scenario: q.scenario,
            map: q.map.clone(),
            coop: q.coop,
            max_players: if q.scenario == Scenario::Horde {
                mftr_sim::horde::PLAYERS
            } else {
                self.cfg.base.max_players
            },
            bots: if q.scenario == Scenario::Horde { mftr_sim::horde::PLAYERS } else { self.cfg.base.bots },
            // Each instance plays its own matches.
            seed: self.cfg.base.seed.wrapping_add((id as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15)),
            ..self.cfg.base.clone()
        };
        let created_unix =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        // Every instance ticks on the same grid, so they're due together and step in parallel.
        let start = (now / TICK_DT_F64).ceil() * TICK_DT_F64;
        Instance { id, queue, core: ServerCore::new(cfg, start), created: now, created_unix }
    }

    /// The next packet header for a connection at the front desk.
    fn front_header(&mut self, to: ClientKey, now: f64) -> PacketHeader {
        let front = self.front.entry(to).or_insert(Front { send: SendTracker::default(), last_heard: now });
        front.last_heard = now;
        PacketHeader { seq: front.send.next_seq(), ack: 0, ack_bits: 0 }
    }

    fn queues_packet(&mut self, to: ClientKey, now: f64) -> Option<(ClientKey, Vec<u8>)> {
        let infos: Vec<QueueInfo> = self
            .cfg
            .queues
            .iter()
            .enumerate()
            .map(|(i, q)| {
                let mine = self.instances.iter().filter(|x| x.queue == i);
                let humans: usize = mine.clone().map(|x| x.core.connected_humans()).sum();
                QueueInfo {
                    mode: q.scenario.mode(),
                    coop: q.coop,
                    map: q.map_name.clone(),
                    humans: humans.min(u16::MAX as usize) as u16,
                    matches: mine.count().min(u16::MAX as usize) as u16,
                }
            })
            .collect();
        let front = self.front.entry(to).or_insert(Front { send: SendTracker::default(), last_heard: now });
        front.last_heard = now;
        let header = PacketHeader { seq: front.send.next_seq(), ack: 0, ack_bits: 0 };
        let bytes = msg::encode_server(&header, &ServerMessage::Queues(infos));
        self.stats.bytes_out += bytes.len() as u64;
        Some((to, bytes))
    }

    fn reject(&mut self, reason: RejectReason) -> Vec<u8> {
        let bytes = msg::encode_server(&PacketHeader::default(), &ServerMessage::Reject { reason });
        self.stats.bytes_out += bytes.len() as u64;
        bytes
    }

    /// When the next instance's tick is due (server clock); `None` with no instances.
    pub fn next_tick_due(&self) -> Option<f64> {
        self.instances.iter().map(|i| i.core.next_tick_due()).min_by(f64::total_cmp)
    }

    /// The first match's core, for a director (`demo`).
    pub fn first_core(&mut self) -> Option<&mut ServerCore> {
        self.instances.first_mut().map(|i| &mut i.core)
    }

    /// Step every instance whose tick is due (spread over the workers), then stop those
    /// nobody plays for any more (13 §5).
    pub fn step(&mut self, now: f64) -> Vec<(ClientKey, Vec<u8>)> {
        let mut out = Vec::new();
        let (due, waiting): (Vec<Instance>, Vec<Instance>) =
            std::mem::take(&mut self.instances).into_iter().partition(|i| now >= i.core.next_tick_due());
        self.instances = waiting;
        match &self.pool {
            // Handing a match over costs a few microseconds: worth it from two on.
            Some(pool) if due.len() >= 2 => {
                let (back, packets) = pool.step(due, now);
                self.instances.extend(back);
                out = packets;
            }
            _ => {
                for mut inst in due {
                    out.extend(inst.core.step(now));
                    self.instances.push(inst);
                }
            }
        }
        // Oldest first, whichever thread stepped them.
        self.instances.sort_by_key(|i| i.id);
        let watched = |i: &Instance| self.cfg.development && i.core.spectators() > 0;
        let (gone, kept): (Vec<Instance>, Vec<Instance>) =
            std::mem::take(&mut self.instances).into_iter().partition(|i| i.core.abandoned(now) && !watched(i));
        self.instances = kept;
        self.stopped.extend(gone);
        let instances = &self.instances;
        self.routes.retain(|key, id| instances.iter().any(|i| i.id == *id && i.core.knows(*key)));
        self.front.retain(|_, f| now - f.last_heard < FRONT_TIMEOUT);
        out
    }

    /// Statistics summed over the front desk and every instance; `reset` zeroes the byte
    /// counts (for per-interval rates).
    pub fn stats(&mut self, reset: bool) -> ServerStats {
        let mut sum = self.stats.clone();
        for inst in &mut self.instances {
            sum.add(&inst.core.stats);
            if reset {
                inst.core.stats.bytes_in = 0;
                inst.core.stats.bytes_out = 0;
            }
        }
        if reset {
            self.stats.bytes_in = 0;
            self.stats.bytes_out = 0;
        }
        sum
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mftr_net::msg::{decode_server, encode_client};

    fn hub(max_matches: usize) -> Hub {
        hub_with(max_matches, 2)
    }

    fn hub_with(max_matches: usize, workers: usize) -> Hub {
        Hub::new(HubConfig {
            queues: hosted_queues(&HOSTED_MODES.map(ModeOffer::both), &[]),
            base: ServerConfig { max_players: 10, bots: 10, lobby: true, ..Default::default() },
            max_matches,
            workers,
            development: false,
        })
    }

    fn hello(queue: Option<u8>, resume: u64, spectate: bool) -> Vec<u8> {
        encode_client(
            &PacketHeader::default(),
            &ClientMessage::Hello {
                protocol: PROTOCOL_VERSION,
                client_time_us: 0,
                champion: None,
                resume,
                spectate,
                queue,
                roster: 0,
            },
        )
    }

    fn replies(out: Vec<(ClientKey, Vec<u8>)>, key: ClientKey) -> Vec<ServerMessage> {
        out.into_iter().filter(|(to, _)| *to == key).map(|(_, b)| decode_server(&b).unwrap().1).collect()
    }

    fn queue_index(hub: &Hub, scenario: Scenario, coop: bool) -> u8 {
        hub.queues().iter().position(|q| q.scenario == scenario && q.coop == coop).unwrap() as u8
    }

    /// 13 §2: a hello without a queue gets the list; picking one places the player in a new
    /// instance's champion select; others fill it before a second instance opens.
    #[test]
    fn players_pick_a_queue_and_fill_instances() {
        let mut hub = hub(8);
        let msgs = replies(hub.handle_packet(1, &hello(None, 0, false), 0.0), 1);
        let Some(ServerMessage::Queues(qs)) = msgs.first() else { panic!("{msgs:?}") };
        assert_eq!(qs.len(), 9, "four Versus/Co-op modes and Horde co-op");
        assert!(qs.iter().any(|q| q.mode == msg::GameMode::Classic && q.coop && q.map == "Crossroads"));
        assert!(hub.instances().is_empty(), "asking costs nothing");

        let aram = queue_index(&hub, Scenario::Aram, false);
        for key in 1..=10 {
            let msgs = replies(hub.handle_packet(key, &hello(Some(aram), 0, false), 0.0), key);
            assert!(matches!(msgs.first(), Some(ServerMessage::Lobby(_))), "{key}: {msgs:?}");
        }
        assert_eq!(hub.instances().len(), 1, "ten humans fit one match");
        assert_eq!(hub.instances()[0].core.humans(), 10);
        let msgs = replies(hub.handle_packet(11, &hello(Some(aram), 0, false), 0.0), 11);
        assert!(matches!(msgs.first(), Some(ServerMessage::Lobby(_))));
        assert_eq!(hub.instances().len(), 2, "the eleventh opens a second");
        assert_eq!(hub.instance_of(11).unwrap().id, hub.instances()[1].id);

        // The queue list counts them.
        let msgs = replies(hub.handle_packet(50, &hello(None, 0, false), 0.0), 50);
        let Some(ServerMessage::Queues(qs)) = msgs.first() else { panic!() };
        assert_eq!((qs[aram as usize].humans, qs[aram as usize].matches), (11, 2));
    }

    /// 13 §2–3: a match in progress with a bot's seat takes a newcomer (into a champion
    /// select of their own) before a new match opens.
    #[test]
    fn newcomers_join_a_match_in_progress() {
        let mut hub = hub(8);
        let aram = queue_index(&hub, Scenario::Aram, false);
        hub.handle_packet(1, &hello(Some(aram), 0, false), 0.0);
        let ready = encode_client(&PacketHeader::default(), &ClientMessage::Lobby(msg::LobbyAction::Ready(true)));
        hub.handle_packet(1, &ready, 0.0);
        let mut t = 0.0;
        while t < 5.0 {
            t += 1.0 / 30.0;
            hub.step(t);
        }
        assert!(!hub.instances()[0].core.in_champion_select());
        let msgs = replies(hub.handle_packet(2, &hello(Some(aram), 0, false), t), 2);
        let Some(ServerMessage::Lobby(l)) = msgs.first() else { panic!("{msgs:?}") };
        assert!(l.midgame);
        assert_eq!(hub.instances().len(), 1);
    }

    /// 13 §5: matches share one tick grid and step on worker threads, with exactly the same
    /// results as stepping them in turn.
    #[test]
    fn workers_step_matches_identically() {
        let run = |workers: usize| {
            let mut hub = hub_with(8, workers);
            assert_eq!(hub.pool.is_some(), workers > 1);
            let aram = queue_index(&hub, Scenario::Aram, false);
            let ready = encode_client(&PacketHeader::default(), &ClientMessage::Lobby(msg::LobbyAction::Ready(true)));
            for key in 1..=40 {
                hub.handle_packet(key, &hello(Some(aram), 0, false), key as f64 * 0.013);
                hub.handle_packet(key, &ready, key as f64 * 0.013);
            }
            assert_eq!(hub.instances().len(), 4);
            let mut t = 0.6;
            let mut fanned_out = false;
            while t < 8.0 {
                t += 1.0 / 30.0;
                let due = hub.instances().iter().filter(|i| t >= i.core.next_tick_due()).count();
                fanned_out |= due == 4;
                hub.step(t);
                for key in 1..=40 {
                    if (t * 30.0) as u32 % 30 == key as u32 % 30 {
                        hub.handle_packet(key, &hello(Some(aram), 0, false), t);
                    }
                }
            }
            assert!(fanned_out, "the matches tick together");
            hub.instances().iter().map(|i| (i.core.world().tick(), i.core.world().state_hash())).collect::<Vec<_>>()
        };
        let one = run(1);
        assert!(one.iter().all(|(tick, _)| tick.0 > 60), "{one:?}");
        assert_eq!(one, run(4));
    }

    /// 12 §4: a Classic map file adds Classic on it; an ARAM one adds each ARAM mode on it.
    #[test]
    fn map_files_add_queues_of_their_kind() {
        let text = |t: &str| Arc::from(t);
        let maps = [
            HostedMap { name: "Twin Rivers".into(), kind: MapKind::Classic, text: text("c") },
            HostedMap { name: "Long Bridge".into(), kind: MapKind::Aram, text: text("a") },
        ];
        let offers = [
            ModeOffer::both(Scenario::Aram),
            ModeOffer::parse("hyper-coop").unwrap(),
            ModeOffer::parse("classic-versus").unwrap(),
        ];
        let names: Vec<String> = hosted_queues(&offers, &maps).iter().map(|q| q.slug()).collect();
        assert_eq!(
            names,
            [
                "aram-versus-the-bridge",
                "aram-coop-the-bridge",
                "aram-versus-long-bridge",
                "aram-coop-long-bridge",
                "hyper-coop-the-bridge",
                "hyper-coop-long-bridge",
                "classic-versus-crossroads",
                "classic-versus-twin-rivers"
            ]
        );
    }

    /// `--modes`: a mode alone offers both sides; `-versus` or `-coop` one of them.
    #[test]
    fn modes_choose_their_sides() {
        let offers: Vec<ModeOffer> = ["aram-coop", "classic", "aram-versus", "mayhem-coop"]
            .iter()
            .map(|n| ModeOffer::parse(n).unwrap())
            .collect();
        let queues = hosted_queues(&offers, &[]);
        let names: Vec<String> = queues.iter().map(|q| q.slug()).collect();
        assert_eq!(
            names,
            [
                "aram-versus-the-bridge",
                "aram-coop-the-bridge",
                "classic-versus-crossroads",
                "classic-coop-crossroads",
                "mayhem-coop-the-bridge"
            ]
        );
        assert!(ModeOffer::parse("duel").is_err());
        assert!(ModeOffer::parse("duel-coop").is_err());
        assert!(ModeOffer::parse("nonsense").is_err());
        assert!(ModeOffer::parse("horde-versus").is_err());
        assert_eq!(hosted_queues(&[ModeOffer::parse("horde").unwrap()], &[]).len(), 1);
    }

    #[test]
    fn horde_queues_five_blue_champions_and_a_sixth_starts_another_match() {
        let mut hub = hub(8);
        let q = queue_index(&hub, Scenario::Horde, true);
        for key in 1..=6 {
            let messages = replies(hub.handle_packet(key, &hello(Some(q), 0, false), 0.0), key);
            let Some(ServerMessage::Lobby(l)) = messages.first() else { panic!("no Horde lobby") };
            assert!(l.pick);
            assert_eq!(l.mode, msg::GameMode::Horde);
            assert_eq!(l.slots.len(), 5);
            assert!(l.slots.iter().all(|s| s.team == mftr_sim::Team::Blue));
        }
        assert_eq!(hub.instances().len(), 2);
        assert_eq!(hub.instances()[0].core.humans(), 5);
        assert_eq!(hub.instances()[1].core.humans(), 1);
        assert_eq!(hub.instances()[0].core.cfg().max_players, 5);
        let ready = encode_client(&PacketHeader::default(), &ClientMessage::Lobby(msg::LobbyAction::Ready(true)));
        for key in 1..=5 {
            hub.handle_packet(key, &ready, 0.0);
        }
        for k in 1..=105 {
            hub.step(k as f64 * TICK_DT_F64);
        }
        let world = hub.instances()[0].core.world();
        assert_eq!(world.units().iter().filter(|u| u.kind == mftr_sim::UnitKind::Champion).count(), 5);
        assert!(
            world
                .units()
                .iter()
                .filter(|u| u.kind == mftr_sim::UnitKind::Champion)
                .all(|u| u.team == mftr_sim::Team::Blue)
        );
        assert!(world.game().horde.is_some());
    }

    /// In Horde nobody fights champions: the damage column counts what's dealt to the waves.
    #[test]
    fn hordes_damage_is_what_the_waves_took() {
        let mut hub = hub(8);
        let horde = queue_index(&hub, Scenario::Horde, true);
        hub.handle_packet(1, &hello(Some(horde), 0, false), 0.0);
        let ready = encode_client(&PacketHeader::default(), &ClientMessage::Lobby(msg::LobbyAction::Ready(true)));
        hub.handle_packet(1, &ready, 0.0);
        let mut k = 0;
        let dealt = |hub: &Hub| {
            let core = &hub.instances()[0].core;
            core.scoreboard(mftr_sim::SimTime::ZERO).rows.iter().filter(|r| r.damage > 0).count()
        };
        while k < 90 * 30 && dealt(&hub) < 3 {
            k += 1;
            hub.step(k as f64 * TICK_DT_F64);
        }
        assert!(dealt(&hub) >= 3, "after {} s", k / 30);
    }

    /// 13 §2: in co-op, five humans fill blue and the sixth opens another instance; in
    /// Versus, the newcomer goes to the team with fewer humans.
    #[test]
    fn coop_keeps_humans_on_blue() {
        let mut hub = hub(8);
        let coop = queue_index(&hub, Scenario::Classic, true);
        for key in 1..=6 {
            hub.handle_packet(key, &hello(Some(coop), 0, false), 0.0);
        }
        assert_eq!(hub.instances().len(), 2);
        assert_eq!(hub.instances()[0].core.humans(), 5);
        let lobby = |hub: &mut Hub, key| {
            replies(hub.handle_packet(key, &hello(Some(coop), 0, false), 0.1), key)
                .into_iter()
                .find_map(|m| if let ServerMessage::Lobby(l) = m { Some(l) } else { None })
                .unwrap()
        };
        let l = lobby(&mut hub, 1);
        assert!(l.slots.iter().filter(|s| !s.bot).all(|s| s.team == mftr_sim::Team::Blue));
    }

    /// 13 §2 and §5: past the limit, players are told the server is busy; an instance whose
    /// humans leave stops, making room again. Spectators watch the busiest instance and
    /// can't keep one running.
    #[test]
    fn busy_servers_and_instances_that_stop() {
        let mut hub = hub(1);
        let aram = queue_index(&hub, Scenario::Aram, false);
        let hyper = queue_index(&hub, Scenario::Hyper, false);
        hub.handle_packet(1, &hello(Some(aram), 0, false), 0.0);
        let msgs = replies(hub.handle_packet(2, &hello(Some(hyper), 0, false), 0.0), 2);
        assert_eq!(msgs, vec![ServerMessage::Reject { reason: RejectReason::ServerBusy }]);
        let msgs = replies(hub.handle_packet(3, &hello(Some(hyper), 0, true), 0.0), 3);
        assert_eq!(msgs, vec![ServerMessage::Reject { reason: RejectReason::NothingToWatch }]);
        let msgs = replies(hub.handle_packet(3, &hello(Some(aram), 0, true), 0.0), 3);
        assert!(msgs.iter().any(|m| matches!(m, ServerMessage::Welcome { spectator: true, .. })), "{msgs:?}");

        // The player leaves champion select: the instance stops with only a spectator left.
        let bye = encode_client(&PacketHeader::default(), &ClientMessage::Bye);
        hub.handle_packet(1, &bye, 0.5);
        hub.step(1.0);
        assert!(hub.instances().is_empty());
        assert_eq!(hub.take_stopped().len(), 1);
        assert!(hub.instance_of(3).is_none(), "the spectator is back at the front desk");
        let msgs = replies(hub.handle_packet(2, &hello(Some(hyper), 0, false), 1.0), 2);
        assert!(matches!(msgs.first(), Some(ServerMessage::Lobby(_))));
    }

    /// A development server (`--scenario classic --bots 10`): its bots take every seat, so a
    /// player is turned away without a match started and stopped for them; a spectator gets a
    /// match of bots to watch, which runs until they leave.
    #[test]
    fn development_servers_show_bots_to_spectators() {
        let mut hub = Hub::new(HubConfig {
            queues: vec![QueueSpec {
                scenario: Scenario::Classic,
                coop: false,
                map_name: map_name(Scenario::Classic).into(),
                map: None,
            }],
            base: ServerConfig { scenario: Scenario::Classic, max_players: 10, bots: 10, ..Default::default() },
            max_matches: 4,
            workers: 1,
            development: true,
        });
        for t in [0.0, 2.0, 4.0] {
            let msgs = replies(hub.handle_packet(1, &hello(None, 0, false), t), 1);
            assert_eq!(msgs, vec![ServerMessage::Reject { reason: RejectReason::ServerFull }]);
            hub.step(t + 0.1);
        }
        assert!(hub.instances().is_empty() && hub.take_stopped().is_empty(), "no match started for nobody");

        let msgs = replies(hub.handle_packet(2, &hello(None, 0, true), 5.0), 2);
        assert!(msgs.iter().any(|m| matches!(m, ServerMessage::Welcome { spectator: true, .. })), "{msgs:?}");
        let msgs = replies(hub.handle_packet(3, &hello(None, 0, true), 5.0), 3);
        assert!(msgs.iter().any(|m| matches!(m, ServerMessage::Welcome { spectator: true, .. })), "{msgs:?}");
        assert_eq!(hub.instances().len(), 1, "both watch the same match");
        for k in 0..30 {
            hub.step(5.0 + k as f64 / 30.0);
        }
        assert_eq!(hub.instances().len(), 1, "a watched match keeps running");
        assert!(hub.instances()[0].core.world().tick().0 > 20, "and plays");

        let bye = encode_client(&PacketHeader::default(), &ClientMessage::Bye);
        hub.handle_packet(2, &bye, 6.0);
        hub.handle_packet(3, &bye, 6.0);
        hub.step(6.1);
        assert!(hub.instances().is_empty());
        assert_eq!(hub.take_stopped().len(), 1);
    }
}
