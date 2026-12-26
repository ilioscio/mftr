//! `mftr-gdext`: the Godot side of the MFTR client.
//!
//! Godot never decides gameplay outcomes (04 §1). This extension owns the UDP socket, the
//! secure transport (D40) and the [`ClientSession`] (clock sync, prediction, interpolation) and
//! exposes render state plus command entry points to GDScript.
//!
//! The player's identity key lives in `user://identity.key`, and the servers it trusts in
//! `user://known_servers.txt`: a server's key is pinned the first time the client meets it (or
//! up front with `host:port#fingerprint`), and a server whose key changed is refused.

use godot::classes::ProjectSettings;
use godot::prelude::*;
use mftr_bots::{guide, shop::physical_share};
use mftr_client::blind::{BlindPlan, BlindRating, BlindRecord, RoundStats, TSV_HEADER};
use mftr_client::{ClientSession, Notice, OwnMissileDisplay, Phase, Side};
use mftr_net::clock::Stopwatch;
use mftr_net::conditioner::{LinkProfile, SimLink};
use mftr_net::secure::{Fingerprint, Identity, KnownServers, SecureClient, SecureError, parse_address};
use mftr_sim::ability::{DamageKind, SLOTS, variant};
use mftr_sim::augments;
use mftr_sim::items::{self, INVENTORY};
use mftr_sim::shopping;
use mftr_sim::world::AimShape;
use mftr_sim::{ChampionId, Team, UnitId, UnitKind, Vec2};
use std::net::UdpSocket;
use std::time::Instant;

mod abilityinfo;
mod creator;
mod itemtext;
mod lan;
mod local;
mod maps;
mod model;
mod paint;
mod particles;
mod practice;
mod release;

struct MftrExtension;

#[gdextension]
unsafe impl ExtensionLibrary for MftrExtension {
    /// The library is unloaded after the last stage: no thread of ours may outlive the first.
    fn on_stage_deinit(_stage: godot::init::InitStage) {
        model::stop_forges();
        model::stop_banks();
        paint::stop_painting();
    }
}

/// Connection to an `mftr-server`. Add it to the scene, call `connect_to_server`, then read
/// positions every frame. All positions are in game units (1 u = 0.01 m in the client scene).
#[derive(GodotClass)]
#[class(base = Node)]
pub struct MatchClient {
    base: Base<Node>,
    session: ClientSession,
    /// The shop's tests and captures: gold and items to show instead of ours.
    pretend: Option<mftr_sim::world::Progress>,
    socket: Option<UdpSocket>,
    /// The encrypted session on that socket.
    secure: Option<SecureClient>,
    identity: Option<Identity>,
    /// The server's address ("host:port"), and whether its key is saved as trusted.
    server: String,
    trusted: bool,
    /// The pinned key and the key the server showed instead, when they differ.
    key_conflict: Option<(Fingerprint, Fingerprint)>,
    clock: Instant,
    /// Stops the match's time while it's paused, and when we last told the server we're here.
    pause: Stopwatch,
    nudged: f64,
    next_hello: f64,
    /// Seconds without a packet from the server, and when `pump` last looked.
    silent: f64,
    pumped: f64,
    last_error: GString,
    /// Something has come from the server since we last connected.
    heard: bool,
    champion_request: Option<ChampionId>,
    /// A requested champion's name not known yet (a server's custom one).
    champion_name: Option<String>,
    /// Reconnect token and spectate wish for the next connection.
    resume: u64,
    spectate: bool,
    /// Added latency on top of the real network (blind playtests): (up, down) links.
    links: Option<(SimLink, SimLink)>,
    blind: Option<BlindSession>,
}

/// The blind playtest in progress (03 §14): the plan, the current round, and the stats at
/// the round's start (each round records only its own deltas).
struct BlindSession {
    plan: BlindPlan,
    round: usize,
    started_at: f64,
    base: RoundStats,
}

impl MatchClient {
    /// Our gold and inventory as the shop sees them: the latest predicted ones, or pretended
    /// ones (`shop_pretend`).
    fn purse(&self) -> Option<mftr_sim::world::Progress> {
        self.pretend.or_else(|| self.session.own_state_now().map(|s| s.progress))
    }

    /// What decides whether the shop sells us an item, besides gold and slots.
    fn shopper(&self) -> items::Shopper {
        let p = self.purse();
        items::Shopper {
            wards: self.session.map().layout.wards,
            claim: p.is_some_and(|p| p.spell_f == mftr_sim::ability::SPELL_CLAIM),
            quest: p.map_or(0, |p| p.gear.quest),
        }
    }

    /// The name of the champion whose ability `unit` casts from `slot`: its own, or whoever it
    /// stole the ultimate from (25). Effects, sounds and marks are made by that name.
    fn whose(
        &self,
        champions: &std::collections::BTreeMap<UnitId, ChampionId>,
        unit: UnitId,
        slot: u8,
    ) -> &'static str {
        self.session.lender(unit, slot).or_else(|| champions.get(&unit).copied()).map_or("", |c| c.def().name)
    }

    /// Every champion this client knows about, by unit: its own and the remote ones.
    fn champions_by_unit(&self) -> std::collections::BTreeMap<UnitId, ChampionId> {
        let mut out: std::collections::BTreeMap<UnitId, ChampionId> = self
            .session
            .remote_render_units(self.now())
            .into_iter()
            .filter_map(|u| u.champion.map(|c| (u.id, c)))
            .collect();
        if !self.session.is_spectator() {
            out.insert(self.session.unit(), self.session.champion());
        }
        out
    }
}

const ACTIONS: [&str; SLOTS] = ["q", "w", "e", "r", "d", "f"];

fn side_name(side: Side) -> &'static str {
    match side {
        Side::Own => "own",
        Side::Ally => "ally",
        Side::Enemy => "enemy",
    }
}

#[godot_api]
impl INode for MatchClient {
    fn init(base: Base<Node>) -> Self {
        Self {
            base,
            session: ClientSession::new(),
            pretend: None,
            socket: None,
            secure: None,
            identity: None,
            server: String::new(),
            trusted: false,
            key_conflict: None,
            clock: Instant::now(),
            pause: Stopwatch::default(),
            nudged: 0.0,
            next_hello: 0.0,
            silent: 0.0,
            pumped: 0.0,
            last_error: GString::new(),
            heard: false,
            champion_request: None,
            champion_name: None,
            resume: 0,
            spectate: false,
            links: None,
            blind: None,
        }
    }

    fn process(&mut self, _delta: f64) {
        self.pump();
    }

    fn exit_tree(&mut self) {
        self.disconnect_from_server();
    }
}

#[godot_api]
impl MatchClient {
    /// Pause our side of a match on our own server (`MftrLocal.hold`), or go on: the match's time
    /// stands still and no order is taken.
    #[func]
    fn hold(&mut self, on: bool) {
        self.pause.hold(on, self.clock.elapsed().as_secs_f64());
        self.session.hold(on);
    }

    #[func]
    fn is_held(&self) -> bool {
        self.pause.held()
    }

    /// Send and receive everything as over a connection like this one (03 §14: `typical`, `mid`,
    /// `rough`…, or a round trip in ms), for trying what the network does to a match. False if
    /// there's none by that name.
    #[func]
    fn simulate_link(&mut self, name: GString) -> bool {
        let name = name.to_string();
        let ms = name.parse().ok().filter(|ms| (0.0..=2000.0).contains(ms));
        let Some(profile) = LinkProfile::by_name(&name).or(ms.map(|ms| LinkProfile::rtt("custom", ms, ms * 0.05, 0.0)))
        else {
            return false;
        };
        self.set_link_profile(profile);
        true
    }

    /// Open a UDP socket to `address` ("host:port", or "host:port#fingerprint" to pin the
    /// server's key) and start the handshake.
    #[func]
    fn connect_to_server(&mut self, address: GString) -> bool {
        self.disconnect_from_server();
        let address = address.to_string();
        let (host, pin) = match parse_address(&address) {
            Ok(v) => v,
            Err(e) => {
                self.last_error = GString::from(&e);
                return false;
            }
        };
        let pin = pin.or_else(|| known_servers().get(host));
        let identity = match self.identity() {
            Ok(i) => i,
            Err(e) => {
                self.last_error = GString::from(&format!("could not read or create the identity key: {e}"));
                return false;
            }
        };
        let result = UdpSocket::bind("0.0.0.0:0").and_then(|s| {
            s.connect(host)?;
            s.set_nonblocking(true)?;
            Ok(s)
        });
        match result {
            Ok(s) => {
                self.socket = Some(s);
                self.secure = Some(SecureClient::new(&identity, pin));
                self.server = host.to_string();
                self.trusted = false;
                self.key_conflict = None;
                self.session = ClientSession::new();
                self.session.set_champion_request(self.champion_request);
                self.session.set_champion_name(self.champion_name.clone());
                self.session.set_resume(self.resume);
                self.session.set_spectate(self.spectate);
                self.next_hello = 0.0;
                self.silent = 0.0;
                self.last_error = GString::new();
                self.heard = false;
                true
            }
            Err(e) => {
                self.last_error = GString::from(&e.to_string());
                false
            }
        }
    }

    #[func]
    fn disconnect_from_server(&mut self) {
        let bye = self.session.bye_packet();
        if let (Some(s), Some(secure)) = (self.socket.take(), self.secure.as_mut()) {
            for d in secure.seal(&bye) {
                let _ = s.send(&d);
            }
        }
        self.secure = None;
    }

    /// Forget the connection without a goodbye, which would give up our seat in the match: to
    /// connect again with `session_token`.
    #[func]
    fn drop_connection(&mut self) {
        self.socket = None;
        self.secure = None;
    }

    /// For how many seconds nothing has come from the server. Only time in which we were
    /// listening counts: not a freeze of our own, whose packets wait in the socket.
    #[func]
    fn silent_for(&self) -> f64 {
        self.silent
    }

    /// What the server runs, for the server list: "ARAM", "Duel Sandbox", ... (empty until
    /// champion select or the welcome; champion select only exists in ARAM).
    /// When an augment choice comes: the levels, or in Horde the waves it comes before.
    #[func]
    fn draft_points(&self, horde: bool) -> PackedInt32Array {
        if horde {
            mftr_sim::horde::DRAFT_WAVES.iter().map(|w| *w as i32).collect()
        } else {
            mftr_sim::augments::DRAFT_LEVELS.iter().map(|l| *l as i32).collect()
        }
    }

    #[func]
    fn game_type(&self) -> GString {
        if self.socket.is_none() {
            return GString::new();
        }
        let mode = self.session.game_mode();
        GString::from(match self.session.phase() {
            Phase::Connecting | Phase::Queues => "",
            Phase::Lobby if mode == mftr_net::msg::GameMode::Empty => {
                self.session.lobby().map_or(mftr_net::msg::GameMode::Aram, |l| l.mode).label()
            }
            _ => mode.label(),
        })
    }

    /// Every champion's name, for pickers.
    #[func]
    fn champion_names(&self) -> PackedStringArray {
        ChampionId::registered().iter().map(|c| GString::from(c.def().name)).collect()
    }

    /// The server's key fingerprint (empty until its handshake reply arrives).
    #[func]
    fn server_fingerprint(&self) -> GString {
        let fp = self.secure.as_ref().and_then(|s| s.server_fingerprint());
        fp.map_or_else(GString::new, |f| GString::from(&f.to_string()))
    }

    /// "connecting", "queues" (pick one: `queues`, `choose_queue`), "lobby", "joining" or
    /// "playing" (empty when disconnected).
    #[func]
    fn phase(&self) -> GString {
        if self.socket.is_none() {
            return GString::new();
        }
        GString::from(match self.session.phase() {
            Phase::Connecting => "connecting",
            Phase::Queues => "queues",
            Phase::Lobby => "lobby",
            Phase::Map | Phase::Joining => "joining",
            Phase::Playing => "playing",
        })
    }

    // ---- blind playtests (03 §14) --------------------------------------------------------

    /// Start a blind session of `rounds` hidden conditions from `seed` and apply round 1.
    #[func]
    fn blind_begin(&mut self, seed: i64, rounds: i64) {
        let plan = BlindPlan::new(seed as u64, rounds.clamp(1, 100) as usize);
        self.blind = Some(BlindSession { plan, round: 0, started_at: 0.0, base: RoundStats::default() });
        self.blind_apply();
    }

    /// Current round (0-based), or -1 when no blind session is running or it is finished.
    #[func]
    fn blind_round(&self) -> i64 {
        self.blind.as_ref().filter(|b| b.round < b.plan.conditions.len()).map_or(-1, |b| b.round as i64)
    }

    #[func]
    fn blind_rounds(&self) -> i64 {
        self.blind.as_ref().map_or(0, |b| b.plan.conditions.len() as i64)
    }

    /// Restart the current round's clock and stats (call when the tester starts playing it).
    #[func]
    fn blind_start_round(&mut self) {
        let (now, base) = (self.now(), self.round_stats());
        if let Some(b) = self.blind.as_mut() {
            b.started_at = now;
            b.base = base;
        }
    }

    /// Seconds into the current round.
    #[func]
    fn blind_elapsed(&self) -> f64 {
        self.blind.as_ref().map_or(0.0, |b| self.now() - b.started_at)
    }

    /// Record the tester's rating of the current round (appending one line to the TSV file at
    /// `path`, header first if it's new), then apply the next round's hidden condition.
    /// Returns false if the file couldn't be written.
    #[func]
    fn blind_rate(&mut self, fair: bool, responsiveness: i64, notes: GString, path: GString) -> bool {
        let now = self.now();
        let stats = self.round_stats();
        let Some(b) = self.blind.as_mut() else { return false };
        if b.round >= b.plan.conditions.len() {
            return false;
        }
        let delta = RoundStats {
            seconds: now - b.started_at,
            rtt_ms: stats.rtt_ms,
            near_misses: stats.near_misses - b.base.near_misses,
            ghost_hits: stats.ghost_hits - b.base.ghost_hits,
            phantom_hits: stats.phantom_hits - b.base.phantom_hits,
            corrections_over_15: stats.corrections_over_15 - b.base.corrections_over_15,
        };
        let rating = BlindRating {
            dodge_fair: fair,
            responsiveness: responsiveness.clamp(1, 5) as u8,
            notes: notes.to_string(),
        };
        let line = BlindRecord::new(&b.plan, b.round, rating, delta).to_tsv();
        b.round += 1;
        let path = path.to_string();
        let ok = append_line(&path, &line).is_ok();
        if !ok {
            self.last_error = GString::from(&format!("could not write {path}"));
        }
        self.blind_apply();
        ok
    }

    /// When the server's key differs from the one saved for it: `{ server, saved, now }`
    /// (fingerprints in hex); empty otherwise.
    #[func]
    fn key_conflict(&self) -> VarDictionary {
        let mut d = VarDictionary::new();
        if let Some((saved, now)) = self.key_conflict {
            d.set("server", self.server.as_str());
            d.set("saved", saved.to_string().as_str());
            d.set("now", now.to_string().as_str());
        }
        d
    }

    /// The server runs another version of the game (another protocol), so it turned us away.
    #[func]
    fn version_mismatch(&self) -> bool {
        matches!(self.secure.as_ref().and_then(|s| s.error()), Some(SecureError::Version { .. }))
    }

    /// The release of a server that runs another version ("0.17.0"), when it said (servers from
    /// 0.17 on do); empty otherwise.
    #[func]
    fn server_release(&self) -> GString {
        match self.secure.as_ref().and_then(|s| s.error()) {
            Some(SecureError::Version { release: Some(r), .. }) => r.as_str().into(),
            _ => GString::new(),
        }
    }

    /// Replace the saved key for the server in conflict with the one it showed, so the next
    /// connection trusts it. Returns false when there's no conflict or the file can't be written.
    #[func]
    fn trust_new_key(&mut self) -> bool {
        let Some((_, now)) = self.key_conflict else { return false };
        let mut known = known_servers();
        known.set(&self.server, now);
        if std::fs::write(user_path(KNOWN_FILE), known.to_text()).is_err() {
            self.last_error = GString::from(&format!("could not write {}", user_path(KNOWN_FILE)));
            return false;
        }
        self.key_conflict = None;
        true
    }

    /// What went wrong connecting: the transport's error, or why the server turned us away.
    #[func]
    fn last_error(&self) -> GString {
        use mftr_net::msg::RejectReason;
        match self.session.rejected() {
            Some(RejectReason::ProtocolMismatch) => {
                "This server runs a different version of the game: update the game (or the server).".into()
            }
            Some(RejectReason::ServerFull) => "The server is full.".into(),
            Some(RejectReason::ServerBusy) => {
                "Every match of this kind is full and the server runs as many as it can. Waiting for room…".into()
            }
            Some(RejectReason::NothingToWatch) => "Nobody is playing this yet. Waiting for a match to watch…".into(),
            Some(RejectReason::Closing) => "The match is over: its host stopped hosting.".into(),
            None => self.last_error.clone(),
        }
    }

    /// Whether nothing at all has come from the server yet: not even a refusal.
    #[func]
    fn unheard(&self) -> bool {
        !self.heard
    }

    /// Whether the host stopped the server we're on (13 §10): it said so before it went.
    #[func]
    fn server_closed(&self) -> bool {
        self.session.rejected() == Some(mftr_net::msg::RejectReason::Closing)
    }

    /// The server's queues (13 §1): `[{ mode, coop, map, humans, matches }]`, `mode` being
    /// its label ("ARAM", "Classic 5v5", ...). Empty until the server sends them.
    #[func]
    fn queues(&self) -> VarArray {
        let mut list = VarArray::new();
        for q in self.session.queues() {
            let mut d = VarDictionary::new();
            d.set("mode", q.mode.label());
            d.set("coop", q.coop);
            d.set("map", q.map.as_str());
            d.set("humans", q.humans as i64);
            d.set("matches", q.matches as i64);
            list.push(&d.to_variant());
        }
        list
    }

    /// Play queue `index` (from `queues`); before connecting, it picks the queue directly.
    #[func]
    fn choose_queue(&mut self, index: i64) {
        if (0..=u8::MAX as i64).contains(&index) {
            self.session.choose_queue(index as u8);
            self.next_hello = 0.0;
        }
    }

    /// Right-click move to a ground point, in game units. Predicted immediately.
    #[func]
    fn move_to(&mut self, target: Vector2) {
        let now = self.now();
        if self.session.move_to(Vec2::new(target.x, target.y), now).is_some() {
            self.send_input(now);
        }
    }

    /// Champion to ask for when connecting ("ember", "vesper"; empty = the server picks).
    /// Returns false for an unknown name.
    #[func]
    fn set_champion(&mut self, name: GString) -> bool {
        let name = name.to_string();
        self.champion_request = ChampionId::by_name(&name);
        // Not known here: perhaps one of the server's custom champions, known once its files
        // are fetched (`Grumble`). Kept, and the server picks if it never turns up.
        self.champion_name = (self.champion_request.is_none() && !name.is_empty()).then_some(name);
        true
    }

    /// The champion asked for, when this server turned out not to offer it (it picked another);
    /// empty otherwise.
    #[func]
    fn champion_not_offered(&self) -> GString {
        self.session.champion_not_offered().map_or_else(GString::new, GString::from)
    }

    /// Reconnect: the token (hex, from `session_token` of an earlier session) to present when
    /// connecting. Empty = a new player.
    #[func]
    fn set_resume_token(&mut self, token: GString) {
        self.resume = u64::from_str_radix(&token.to_string(), 16).unwrap_or(0);
    }

    /// This session's token (hex; empty before the Welcome): save it to reconnect later.
    #[func]
    fn session_token(&self) -> GString {
        match self.session.token() {
            0 => GString::new(),
            t => GString::from(&format!("{t:016x}")),
        }
    }

    /// Watch instead of play (set before connecting).
    #[func]
    fn set_spectate(&mut self, spectate: bool) {
        self.spectate = spectate;
    }

    #[func]
    fn is_spectator(&self) -> bool {
        self.session.is_spectator()
    }

    /// Champion select: `{ you, starts_in, mode, map, pick, midgame, bench: [names], slots:
    /// [{ player, team, ally, you, champion, rerolls, ready, bot }] }`, or an empty dictionary
    /// outside it. `pick`: take any champion the team doesn't have (Classic) instead of all
    /// random; `midgame`: joining a match in progress (13 §3).
    #[func]
    fn lobby_state(&self) -> VarDictionary {
        let mut d = VarDictionary::new();
        let Some(l) = self.session.lobby() else { return d };
        let my_team = l.slots.iter().find(|s| s.player == l.you).map(|s| s.team);
        d.set("you", l.you.0 as i64);
        d.set("starts_in", l.starts_in_ms as f64 / 1000.0);
        d.set("mode", l.mode.label());
        d.set("map", l.map.as_str());
        d.set("pick", l.pick);
        d.set("midgame", l.midgame);
        let mut bench = VarArray::new();
        for c in &l.bench {
            bench.push(&c.def().name.to_variant());
        }
        d.set("bench", &bench);
        let mut slots = VarArray::new();
        for s in &l.slots {
            let mut e = VarDictionary::new();
            e.set("player", s.player.0 as i64);
            e.set("team", if s.team == Team::Blue { "blue" } else { "red" });
            e.set("ally", Some(s.team) == my_team);
            e.set("you", s.player == l.you);
            // A champion someone brought that isn't loaded yet (D83): no name until it is.
            e.set("champion", s.champion.map_or("", |c| c.def().name));
            e.set("brought", s.brought);
            e.set("rerolls", s.rerolls as i64);
            e.set("ready", s.ready);
            e.set("bot", s.bot);
            slots.push(&e.to_variant());
        }
        d.set("slots", &slots);
        // Players' own champions (D83): whether this server takes them, and ours.
        d.set("bring_allowed", l.bring);
        if let Some(b) = self.session.bring_status() {
            let mut st = VarDictionary::new();
            st.set("have", b.have);
            st.set("taken", b.taken);
            st.set("refusal", b.refusal.as_str());
            d.set("bring", &st);
        }
        d.set("loading", self.session.transferring());
        let brought: PackedStringArray =
            self.session.brought_champions().iter().map(|c| GString::from(c.def().name)).collect();
        d.set("brought_names", &brought);
        if let Some(e) = self.session.roster_error() {
            d.set("roster_error", e);
        }
        if let Some(b) = l.bots {
            let mut bots = VarDictionary::new();
            bots.set("tier", b.tier as i64);
            let votes: PackedInt32Array = b.votes.iter().map(|v| *v as i32).collect();
            bots.set("votes", &votes);
            bots.set("mine", b.mine.map_or(-1, |m| m as i64));
            d.set("bots", &bots);
        }
        d
    }

    /// Vote for how well the bots play (co-op champion select, 17 §9): 0 Recruit, 1 Veteran,
    /// 2 Elite, 3 Nightmare.
    #[func]
    fn lobby_bots(&mut self, tier: i64) {
        self.lobby_action(mftr_net::msg::LobbyAction::Bots(tier.clamp(0, 3) as u8));
    }

    /// Ping for the team (17 §8): `kind` "alert", "danger", "on_my_way", "assist", "missing",
    /// "attack", "defend" or "group"; at a ground point, on unit `target` (or -1).
    #[func]
    fn ping(&mut self, kind: GString, at: Vector2, target: i64) {
        let Some(kind) = ping_from_key(&kind.to_string()) else { return };
        if self.session.phase() != Phase::Playing {
            return;
        }
        let now = self.now();
        let target = (target >= 0).then_some(mftr_sim::world::UnitId(target as u32));
        let p = self.session.ping_packet(kind, mftr_sim::Vec2::new(at.x, at.y), target);
        self.transmit(p, now);
    }

    /// Bring a champion file to champion select (D83): an absolute path, or "" to stop. The
    /// server checks it and champion select shows what it said. Returns why it couldn't be
    /// read here ("" when it could).
    #[func]
    fn lobby_bring(&mut self, path: GString) -> GString {
        let path = path.to_string();
        if path.is_empty() {
            self.session.bring(None);
            return GString::new();
        }
        match std::fs::metadata(&path) {
            Ok(m) if m.len() as usize > mftr_sim::data::MAX_INPUT => {
                return GString::from(format!("longer than {} KB", mftr_sim::data::MAX_INPUT / 1024).as_str());
            }
            Err(e) => return GString::from(e.to_string().as_str()),
            Ok(_) => {}
        }
        match std::fs::read_to_string(&path) {
            Ok(text) => {
                self.session.bring(Some(text));
                GString::new()
            }
            Err(e) => GString::from(e.to_string().as_str()),
        }
    }

    #[func]
    fn lobby_reroll(&mut self) {
        self.lobby_action(mftr_net::msg::LobbyAction::Reroll);
    }

    /// Take a champion from the team bench (by name).
    #[func]
    fn lobby_take(&mut self, name: GString) {
        if let Some(c) = ChampionId::by_name(&name.to_string()) {
            self.lobby_action(mftr_net::msg::LobbyAction::Take(c));
        }
    }

    #[func]
    fn lobby_ready(&mut self, ready: bool) {
        self.lobby_action(mftr_net::msg::LobbyAction::Ready(ready));
    }

    /// Cast the ability in `slot` (0–5 = Q W E R D F) toward a ground point (game units).
    /// Windups, missiles, areas, dashes, blinks and shields are predicted at once.
    #[func]
    fn cast(&mut self, slot: i64, target: Vector2) {
        let now = self.now();
        if (0..SLOTS as i64).contains(&slot)
            && self.session.cast(slot as u8, Vec2::new(target.x, target.y), now).is_some()
        {
            self.send_input(now);
        }
    }

    /// Whether the ability in `slot` is aimed with the cursor; the rest is cast on the press in
    /// every cast mode.
    #[func]
    fn aims(&self, slot: i64) -> bool {
        (0..SLOTS as i64).contains(&slot) && self.session.aims(slot as u8)
    }

    /// What casting `slot` at `cursor` now would do (25 §8), empty if it can't be cast now:
    /// `[{ role: "hit"|"then"|"sweet"|"place"|"way"|"land"|"target"|"reach", points:
    /// PackedVector2Array, radius, kind }]` in game units: everything within `radius` of the "line"
    /// through `points` or of any of them ("discs"), or the inside of that corner list ("area").
    #[func]
    fn aim_preview(&self, slot: i64, cursor: Vector2) -> VarArray {
        let mut out = VarArray::new();
        if !(0..SLOTS as i64).contains(&slot) {
            return out;
        }
        let pieces = self.session.aim(slot as u8, Vec2::new(cursor.x, cursor.y), self.now());
        for p in pieces.unwrap_or_default() {
            let (points, radius, kind) = match p.shape {
                AimShape::Path { points, radius } => (points, radius, "line"),
                AimShape::Circle { center, radius } => (vec![center], radius, "line"),
                AimShape::Discs { centers, radius } => (centers, radius, "discs"),
                AimShape::Area { corners } => (corners, 0.0, "area"),
            };
            let points: PackedVector2Array = points.iter().map(|p| Vector2::new(p.x, p.y)).collect();
            let mut d = VarDictionary::new();
            d.set("role", p.role.key());
            d.set("points", &points);
            d.set("radius", radius);
            d.set("kind", kind);
            out.push(&d.to_variant());
        }
        out
    }

    /// Spend an ability point on slot 0–3 (Q W E R).
    #[func]
    fn level_up(&mut self, slot: i64) {
        let now = self.now();
        if (0..4).contains(&slot) && self.session.level_up(slot as u8, now).is_some() {
            self.send_input(now);
        }
    }

    /// Keep choice 0–2 of the open augment draft (ARAM: Mayhem).
    #[func]
    fn pick_augment(&mut self, choice: i64) {
        let now = self.now();
        if (0..augments::CHOICES as i64).contains(&choice) && self.session.pick_augment(choice as u8, now).is_some() {
            self.send_input(now);
        }
    }

    /// Buy a Stat Anvil (Mayhem, level 9+, while shopping).
    #[func]
    fn buy_anvil(&mut self) {
        let now = self.now();
        if self.session.buy_anvil(now).is_some() {
            self.send_input(now);
        }
    }

    /// Keep choice 0–2 of the open anvil.
    #[func]
    fn pick_anvil(&mut self, choice: i64) {
        let now = self.now();
        if (0..mftr_sim::anvils::CHOICES as i64).contains(&choice)
            && self.session.pick_anvil(choice as u8, now).is_some()
        {
            self.send_input(now);
        }
    }

    /// Use the item in inventory slot 0–5 (keys 1–6): drink a potion.
    #[func]
    fn use_item(&mut self, slot: i64) {
        let now = self.now();
        if (0..INVENTORY as i64).contains(&slot) && self.session.use_item(slot as u8, now).is_some() {
            self.send_input(now);
        }
    }

    /// Use the trinket at a ground point (T): a stealth ward there, or a sweep.
    #[func]
    fn use_trinket(&mut self, at: Vector2) {
        let now = self.now();
        if self.session.use_trinket(Vec2::new(at.x, at.y), now).is_some() {
            self.send_input(now);
        }
    }

    /// Use the item in slot 0–5 at a ground point: place a control ward.
    #[func]
    fn use_item_at(&mut self, slot: i64, at: Vector2) {
        let now = self.now();
        if (0..INVENTORY as i64).contains(&slot)
            && self.session.use_item_at(slot as u8, Vec2::new(at.x, at.y), now).is_some()
        {
            self.send_input(now);
        }
    }

    /// Take trinket 0 (Warding Totem) or 1 (Sweeping Lens), while shopping.
    #[func]
    fn choose_trinket(&mut self, trinket: i64) {
        let now = self.now();
        if (0..=1).contains(&trinket) && self.session.choose_trinket(trinket as u8, now).is_some() {
            self.send_input(now);
        }
    }

    /// Take utility spell `spell` (0 Barrier, 1 Claim) in the F slot, while shopping.
    #[func]
    fn choose_spell(&mut self, spell: i64) {
        let now = self.now();
        if (0..=1).contains(&spell) && self.session.choose_spell(spell as u8, now).is_some() {
            self.send_input(now);
        }
    }

    /// Recall (B): an 8 s channel home, cancelled by acting or being hit.
    #[func]
    fn recall(&mut self) {
        let now = self.now();
        if self.session.recall(now).is_some() {
            self.send_input(now);
        }
    }

    /// Reroll choice 0–2 of the open augment draft (each once per draft).
    #[func]
    fn reroll_augment(&mut self, choice: i64) {
        let now = self.now();
        if (0..augments::CHOICES as i64).contains(&choice) && self.session.reroll_augment(choice as u8, now).is_some() {
            self.send_input(now);
        }
    }

    /// Buy an item by id (see `shop_catalog`) for its `price` in `shop_prices`: parts that hold
    /// something we own deeper in the recipe are bought on the way. Returns how many trades it
    /// took, for undoing it as one.
    #[func]
    fn buy(&mut self, item: i64) -> i64 {
        let now = self.now();
        let Some(p) = self.purse() else { return 0 };
        if !(1..256).contains(&item) {
            return 0;
        }
        let mut trades = 0;
        for step in shopping::purchases(item as u8, &p.items) {
            if self.session.buy(step, now).is_none() {
                break;
            }
            self.send_input(now);
            trades += 1;
        }
        trades
    }

    /// Sell the item in inventory slot 0–5.
    #[func]
    fn sell(&mut self, slot: i64) {
        let now = self.now();
        if (0..INVENTORY as i64).contains(&slot) && self.session.sell(slot as u8, now).is_some() {
            self.send_input(now);
        }
    }

    /// For the shop's tests and captures: show it with these items (ids) and this gold instead of
    /// ours. Nothing is sent to the server.
    #[func]
    fn shop_pretend(&mut self, items: PackedInt32Array, gold: i64) {
        let mut p = self.session.rules().progress();
        for (slot, id) in p.items.iter_mut().zip(items.as_slice()) {
            *slot = (*id).clamp(0, 255) as u8;
        }
        p.gold = gold as f32;
        self.pretend = Some(p);
    }

    /// The gold selling inventory slot 0–5 gives now.
    #[func]
    fn sell_value(&self, slot: i64) -> i64 {
        let Some(p) = self.purse() else { return 0 };
        let Some(it) = p.items.get(slot.max(0) as usize).and_then(|id| items::item(*id)) else { return 0 };
        let n = if items::sold_by_charge(it.id) && items::stackable(it.id).is_some_and(|(_, refills)| !refills) {
            p.charges[slot as usize].max(1) as f32
        } else {
            1.0
        };
        (it.cost * n * items::SELL_REFUND) as i64
    }

    /// Swap inventory slots `a` and `b` (0–5): an item dragged on the bar.
    #[func]
    fn swap_items(&mut self, a: i64, b: i64) {
        let now = self.now();
        let slots = 0..INVENTORY as i64;
        if slots.contains(&a)
            && slots.contains(&b)
            && a != b
            && self.session.swap_items(a as u8, b as u8, now).is_some()
        {
            self.send_input(now);
        }
    }

    /// Every item sold on this map, in catalog order: `{ id, name, cost, tier, group, class
    /// (legendaries), stats (text), lines, tags (the shop's filters), recipe (ids), into (ids),
    /// buyable, consumable, placeable, active… }`. Fixed for the match; what changes with our
    /// gold and inventory is in `shop_prices` and `build_tree`.
    #[func]
    fn shop_catalog(&self) -> VarArray {
        let mut out = VarArray::new();
        let shopper = self.shopper();
        let jungle = !self.session.map().layout.camps.is_empty();
        // Control wards and the support quest only where wards are allowed; hatchlings where
        // there's a jungle.
        let sold = |it: &items::Item| {
            !((items::placeable(it.id) || it.tier == items::Tier::Support) && !shopper.wards
                || it.tier == items::Tier::Jungle && !jungle)
        };
        for it in items::CATALOG.iter().filter(|it| sold(it)) {
            let mut d = VarDictionary::new();
            d.set("id", it.id as i64);
            d.set("name", it.name);
            d.set("cost", it.cost as i64);
            // The shop's column (18 §2): 0 starter, 1 component, 2 epic, 3 legendary, 4 boots,
            // 5 consumable, 6 support, 7 jungle.
            d.set("tier", it.tier.index() as i64);
            d.set("group", it.tier.name());
            d.set("class", items::class_of(it.id).unwrap_or(""));
            d.set("stats", item_text(it).as_str());
            d.set("buyable", it.id != items::PILGRIMS_ASTROLABE);
            // The active: its name, whether it's aimed at the cursor, its cooldown.
            if let Some((name, _)) = itemtext::active(&it.active) {
                d.set("active", name);
                d.set("aimed", it.active.aimed());
                d.set("active_cooldown", it.active.cooldown().map_or(0.0, |c| c.0 as f64 / 1920.0));
            }
            let ids = |ids: &mut dyn Iterator<Item = u8>| ids.map(|i| i as i32).collect::<PackedInt32Array>();
            d.set("recipe", &ids(&mut it.recipe.iter().copied()));
            d.set(
                "into",
                &ids(&mut items::CATALOG.iter().filter(|o| sold(o) && o.recipe.contains(&it.id)).map(|o| o.id)),
            );
            d.set("tags", &itemtext::tags(it).into_iter().map(GString::from).collect::<PackedStringArray>());
            d.set("consumable", items::stackable(it.id).is_some());
            // Used at the cursor (wards, aimed actives).
            d.set("placeable", items::aimed(it.id));
            d.set("lines", &item_lines(it));
            out.push(&d.to_variant());
        }
        out
    }

    /// What each item costs us now: item id → `[price, blocked]`. The price is what's still to
    /// pay with every part we hold, at any depth; `blocked` says why it can't be bought, gold
    /// aside ("" when it can).
    #[func]
    fn shop_prices(&self) -> VarDictionary {
        let mut out = VarDictionary::new();
        let p = self.purse();
        let shopper = self.shopper();
        for it in items::CATALOG.iter() {
            let (price, blocked) = p.map_or((it.cost, ""), |p| {
                (
                    shopping::remaining(it.id, &p.items),
                    shopping::blocked(it.id, &p.items, &p.charges, shopper).unwrap_or(""),
                )
            });
            let mut row = VarArray::new();
            row.push(&(price as i64).to_variant());
            row.push(&blocked.to_variant());
            out.set(it.id as i64, &row);
        }
        out
    }

    /// Item `id`'s recipe tree against our inventory, breadth first: `{ id, parent (index, -1),
    /// depth, owned, covered (under an owned part: not needed), price (still to pay) }`.
    #[func]
    fn build_tree(&self, id: i64) -> VarArray {
        let mut out = VarArray::new();
        let inv = self.purse().map_or([0; INVENTORY], |p| p.items);
        for n in shopping::tree(id.clamp(0, 255) as u8, &inv) {
            let mut d = VarDictionary::new();
            d.set("id", n.id as i64);
            d.set("parent", n.parent.map_or(-1, |p| p as i64));
            d.set("depth", n.depth as i64);
            d.set("owned", n.owned);
            d.set("covered", n.covered);
            d.set("price", shopping::remaining(n.id, &inv) as i64);
            out.push(&d.to_variant());
        }
        out
    }

    /// The dearest step toward item `goal` that our gold pays for right now: `{ id, price }`,
    /// empty when there's none.
    #[func]
    fn next_part(&self, goal: i64) -> VarDictionary {
        let mut d = VarDictionary::new();
        if let Some(p) = self.purse()
            && let Some((id, price)) =
                shopping::next_part(goal.clamp(0, 255) as u8, &p.items, &p.charges, p.gold, self.shopper())
        {
            d.set("id", id as i64);
            d.set("price", price as i64);
        }
        d
    }

    /// The play styles builds are recommended for: `{ name, about }`, the balanced one first.
    #[func]
    fn build_styles(&self) -> VarArray {
        let mut out = VarArray::new();
        for (_, name, about) in guide::STYLES {
            let mut d = VarDictionary::new();
            d.set("name", name);
            d.set("about", about);
            out.push(&d.to_variant());
        }
        out
    }

    /// The build recommended to our champion for play style `style` (an index in
    /// `build_styles`), the one the bots buy (18 §9.1), against the enemies on the scoreboard:
    /// `{ champion, class, starters, core, finish, situational }`, each a list of
    /// `{ id, why }`. Only items sold on this map. Empty before we have a champion.
    #[func]
    fn recommended_build(&self, style: i64) -> VarDictionary {
        let mut d = VarDictionary::new();
        if self.purse().is_none() {
            return d;
        }
        let champion = self.session.champion();
        let mine = self.session.team();
        let enemies: Vec<ChampionId> = self
            .session
            .scoreboard()
            .map(|b| b.rows.iter().filter(|r| r.team != mine).map(|r| r.champion).collect())
            .unwrap_or_default();
        let (kind, ..) = guide::STYLES[style.clamp(0, guide::STYLES.len() as i64 - 1) as usize];
        let g = guide::guide(champion, kind, physical_share(enemies.into_iter()), None);
        let wards = self.session.map().layout.wards;
        let jungle = !self.session.map().layout.camps.is_empty();
        let list = |ids: &[(u8, &str)]| {
            let mut out = VarArray::new();
            for (id, why) in ids {
                let tier = items::item(*id).map(|i| i.tier);
                if tier == Some(items::Tier::Support) && !wards || tier == Some(items::Tier::Jungle) && !jungle {
                    continue;
                }
                let mut d = VarDictionary::new();
                d.set("id", *id as i64);
                d.set("why", *why);
                out.push(&d.to_variant());
            }
            out
        };
        let whole = |ids: &[u8]| ids.iter().map(|id| (*id, guide::when(*id))).collect::<Vec<_>>();
        d.set("champion", champion.def().name);
        d.set("class", champion.def().class.name());
        d.set("starters", &list(&g.starters));
        d.set("core", &list(&whole(&g.core)));
        d.set("finish", &list(&whole(&g.finish)));
        d.set("situational", &list(&g.situational));
        d
    }

    /// Every item, whatever the map (icon sheets, the item list): `{ id, name, tier, group,
    /// stats }`, in catalog order.
    #[func]
    fn item_list(&self) -> VarArray {
        let mut out = VarArray::new();
        for it in items::CATALOG.iter() {
            let mut d = VarDictionary::new();
            d.set("id", it.id as i64);
            d.set("name", it.name);
            d.set("tier", it.tier.index() as i64);
            d.set("group", it.tier.name());
            d.set("stats", item_text(it).as_str());
            out.push(&d.to_variant());
        }
        out
    }

    /// Undo the last buy or sell while the shop is open.
    #[func]
    fn undo_trade(&mut self) {
        let now = self.now();
        if self.session.undo_trade(now).is_some() {
            self.send_input(now);
        }
    }

    /// Whether our champion is in its base, a few steps from its fountain.
    #[func]
    fn at_home(&self) -> bool {
        self.session.at_home()
    }

    /// Whether buying and selling works right now (dead or in the own fountain, ranked).
    #[func]
    fn can_shop(&self) -> bool {
        self.session.can_shop()
    }

    /// Basic-attack a unit by id (chases it into range).
    #[func]
    fn attack_unit(&mut self, id: i64) {
        let now = self.now();
        if self.session.attack(UnitId(id as u32), now).is_some() {
            self.send_input(now);
        }
    }

    /// Attack-move toward a ground point.
    #[func]
    fn attack_move(&mut self, target: Vector2) {
        let now = self.now();
        if self.session.attack_move(Vec2::new(target.x, target.y), now).is_some() {
            self.send_input(now);
        }
    }

    /// The enemy whose drawn hitbox contains a ground point (plus `slack` u), or -1.
    #[func]
    fn pick_enemy(&self, at: Vector2, slack: f32) -> i64 {
        self.session.pick_enemy(Vec2::new(at.x, at.y), slack, self.now()).map_or(-1, |id| id.0 as i64)
    }

    /// Ground areas: `{ key, center, radius, side, progress (0..1 to detonation), detonated }`.
    #[func]
    fn areas(&self) -> VarArray {
        let mut out = VarArray::new();
        let champions = self.champions_by_unit();
        for a in self.session.areas_render(self.now()) {
            let mut d = VarDictionary::new();
            d.set("owner", a.owner.0 as i64);
            d.set("champion", self.whose(&champions, a.owner, a.slot));
            d.set("action", variant::action(a.slot, a.variant));
            d.set("key", a.key as i64);
            d.set("center", Vector2::new(a.center.x, a.center.y));
            d.set("radius", a.radius);
            d.set("side", side_name(a.side));
            d.set("progress", a.progress);
            d.set("detonated", a.detonated);
            d.set("pulses", a.pulses as i64);
            d.set("hard_cc", a.hard_cc);
            out.push(&d.to_variant());
        }
        out
    }

    /// Strikes being wound up (25 §4.3), where they will land: `[{ unit, champion, action, side,
    /// at, dir, shape: "rect"|"cone"|"circle", from, to, half_width, radius, angle (radians, edge
    /// to edge), ahead, sweet (the same shape keys, if it has one), progress (0..1), hard_cc }]`,
    /// lengths in units.
    #[func]
    fn strikes(&self) -> VarArray {
        let mut out = VarArray::new();
        let champions = self.champions_by_unit();
        for s in self.session.strikes_render(self.now()) {
            let mut d = VarDictionary::new();
            d.set("unit", s.unit.0 as i64);
            d.set("champion", self.whose(&champions, s.unit, s.slot));
            d.set("action", variant::action(s.slot, s.variant));
            d.set("side", side_name(s.side));
            d.set("at", Vector2::new(s.at.x, s.at.y));
            d.set("dir", Vector2::new(s.dir.x, s.dir.y));
            strike_shape(&mut d, s.shape);
            if let Some(w) = s.sweet {
                let mut m = VarDictionary::new();
                strike_shape(&mut m, w);
                d.set("sweet", &m);
            }
            d.set("progress", s.progress);
            d.set("hard_cc", s.hard_cc);
            out.push(&d.to_variant());
        }
        out
    }

    /// Walls, tunnels and mirrors (25 §4.1), standing or on their way: `[{ key, owner, champion,
    /// action, ours, own, kind:
    /// "wall"|"tunnel"|"mirror"|"anchor"|"hold"|"tide", a, b, radius, stops_shots, reach, out and slack
    /// (tides: running outward; turned, so still until the next one runs), until_up (seconds, negative
    /// once it stands), left (seconds; an anchor's never runs out) }]`.
    #[func]
    fn fixtures(&self) -> VarArray {
        use mftr_sim::terrain::FixtureKind;
        let mut out = VarArray::new();
        let champions = self.champions_by_unit();
        for r in self.session.fixtures_render(self.now()) {
            let f = r.fixture;
            let mut d = VarDictionary::new();
            d.set("key", r.key as i64);
            d.set("owner", f.owner.0 as i64);
            d.set("champion", self.whose(&champions, f.owner, f.slot));
            d.set("action", variant::action(f.slot, 0));
            d.set("ours", r.ours);
            d.set("own", r.own);
            d.set("a", Vector2::new(f.a.x, f.a.y));
            d.set("b", Vector2::new(f.b.x, f.b.y));
            d.set("radius", f.radius);
            d.set("until_up", r.until_up);
            d.set("left", r.left);
            match f.kind {
                FixtureKind::Wall { stops_shots } => {
                    d.set("kind", "wall");
                    d.set("stops_shots", stops_shots);
                }
                FixtureKind::Tunnel { .. } => d.set("kind", "tunnel"),
                FixtureKind::Anchor => d.set("kind", "anchor"),
                FixtureKind::Hold => d.set("kind", "hold"),
                FixtureKind::Tide { out, turned, .. } => {
                    d.set("kind", "tide");
                    d.set("out", out);
                    d.set("slack", r.slack);
                    d.set("turned", turned.0 != 0);
                }
                FixtureKind::Mirror { reach, .. } => {
                    d.set("kind", "mirror");
                    d.set("reach", reach);
                }
            }
            out.push(&d.to_variant());
        }
        out
    }

    /// Threads between people (`mftr_sim::world::tie`): `[{ id, owner, champion, action, ours, on_us,
    /// kind: "thread"|"friend"|"knot"|"spoke", a, b (unit ids, 0 none), at (the spot at its other
    /// end, if it has one), len, knot, until_up, left, haul_in (seconds, -1: no haul) }]`. How one
    /// ended comes as the notice "untied".
    #[func]
    fn ties(&self) -> VarArray {
        use mftr_sim::world::{TieEnd, TieKind};
        let mut out = VarArray::new();
        let champions = self.champions_by_unit();
        for r in self.session.ties_render(self.now()) {
            let t = r.tie;
            let mut d = VarDictionary::new();
            d.set("id", t.id as i64);
            d.set("owner", t.owner.0 as i64);
            d.set("champion", self.whose(&champions, t.owner, t.slot));
            d.set("action", variant::action(t.slot, 0));
            d.set("ours", r.ours);
            d.set("on_us", r.on_us);
            d.set(
                "kind",
                match t.kind {
                    TieKind::Thread => "thread",
                    TieKind::Friend => "friend",
                    TieKind::Knot => "knot",
                    TieKind::Spoke => "spoke",
                },
            );
            d.set("a", t.a.unit().map_or(0, |u| u.0) as i64);
            d.set("b", t.b.unit().map_or(0, |u| u.0) as i64);
            if let TieEnd::At(p) = t.b {
                d.set("at", Vector2::new(p.x, p.y));
            }
            d.set("len", t.len);
            d.set("knot", t.knot as i64);
            d.set("until_up", r.until_up);
            d.set("left", r.left);
            d.set("haul_in", r.haul_in.unwrap_or(-1.0));
            out.push(&d.to_variant());
        }
        out
    }

    /// Channeled beams: `{ key, owner, champion, action, origin, dir, length, radius, side,
    /// strikes }`, `length` to where the first enemy on it is drawn, `strikes` so far.
    #[func]
    fn beams(&self) -> VarArray {
        let mut out = VarArray::new();
        let champions = self.champions_by_unit();
        for b in self.session.beams_render(self.now()) {
            let mut d = VarDictionary::new();
            d.set("owner", b.owner.0 as i64);
            d.set("champion", self.whose(&champions, b.owner, b.slot));
            d.set("action", variant::action(b.slot, b.variant));
            d.set("key", b.key as i64);
            d.set("origin", Vector2::new(b.origin.x, b.origin.y));
            d.set("dir", Vector2::new(b.dir.x, b.dir.y));
            d.set("length", b.length);
            d.set("radius", b.radius);
            d.set("side", side_name(b.side));
            d.set("strikes", b.strikes as i64);
            out.push(&d.to_variant());
        }
        out
    }

    /// Basic-attack bolts in flight: `{ key, pos, dir, side }`.
    #[func]
    fn bolts(&self) -> VarArray {
        let mut out = VarArray::new();
        let champions = self.champions_by_unit();
        for b in self.session.bolts_render(self.now()) {
            let mut d = VarDictionary::new();
            d.set("owner", b.owner.0 as i64);
            d.set("champion", champions.get(&b.owner).map_or("", |c| c.def().name));
            d.set("key", b.key as i64);
            d.set("leg", b.leg as i64);
            d.set("pos", Vector2::new(b.pos.x, b.pos.y));
            d.set("dir", Vector2::new(b.dir.x, b.dir.y));
            d.set("side", side_name(b.side));
            out.push(&d.to_variant());
        }
        out
    }

    /// Confirmed damage since the last call: `{ target, source, amount, absorbed, kind }`
    /// (`kind`: "physical" | "magic" | "true"). Call once per frame.
    #[func]
    fn take_combat_text(&mut self) -> VarArray {
        let mut out = VarArray::new();
        for c in self.session.take_combat_text() {
            let mut d = VarDictionary::new();
            d.set("target", c.target.0 as i64);
            d.set("source", c.source.0 as i64);
            d.set("amount", c.amount);
            // The ability that dealt it (0 to 5), or -1.
            let slot = match c.origin {
                mftr_sim::world::DamageOrigin::Ability(s) if !c.heal => s as i64,
                _ => -1,
            };
            d.set("slot", slot);
            // A champion's own passive spent on a blow (25: From the Dark, Resonance).
            d.set("passive", c.origin == mftr_sim::world::DamageOrigin::Passive);
            // It came along a thread, from whoever is at the other end.
            d.set("tied", c.origin == mftr_sim::world::DamageOrigin::Tie);
            d.set("absorbed", c.absorbed);
            d.set("heal", c.heal);
            d.set("crit", c.crit);
            d.set(
                "kind",
                match c.kind {
                    DamageKind::Physical => "physical",
                    DamageKind::Magic => "magic",
                    DamageKind::True => "true",
                },
            );
            out.push(&d.to_variant());
        }
        out
    }

    /// Kills, respawns and blinks since the last call: `{ kind: "died"|"respawned"|"blinked",
    /// unit, killer?, from?, to? }`.
    #[func]
    fn take_notices(&mut self) -> VarArray {
        let mut out = VarArray::new();
        for n in self.session.take_notices() {
            let mut d = VarDictionary::new();
            match n {
                Notice::Died { unit, killer } => {
                    d.set("kind", "died");
                    d.set("unit", unit.0 as i64);
                    d.set("killer", killer.0 as i64);
                }
                Notice::Faded { unit, kind } => {
                    d.set("kind", "faded");
                    d.set("unit", unit.0 as i64);
                    d.set("summon", summon_key(kind));
                }
                Notice::Blocked { unit } => {
                    d.set("kind", "blocked");
                    d.set("unit", unit.0 as i64);
                }
                Notice::Held { unit, by, own } => {
                    d.set("kind", "held");
                    d.set("unit", unit.0 as i64);
                    d.set("by", by.0 as i64);
                    d.set("own", own);
                }
                Notice::Untied { id, snapped } => {
                    d.set("kind", "untied");
                    d.set("tie", id as i64);
                    d.set("snapped", snapped);
                }
                Notice::Slammed { unit, by, pos } => {
                    d.set("kind", "slammed");
                    d.set("unit", unit.0 as i64);
                    d.set("by", by.0 as i64);
                    d.set("at", Vector2::new(pos.x, pos.y));
                }
                Notice::Traded { unit, with } => {
                    d.set("kind", "traded");
                    d.set("unit", unit.0 as i64);
                    d.set("with", with.0 as i64);
                }
                Notice::Respawned { unit } => {
                    d.set("kind", "respawned");
                    d.set("unit", unit.0 as i64);
                }
                Notice::Reward { gold, xp } => {
                    d.set("kind", "reward");
                    d.set("gold", gold);
                    d.set("xp", xp as i64);
                }
                Notice::MatchEnded { winner } => {
                    d.set("kind", "match_ended");
                    d.set("won", winner == self.session.team());
                }
                Notice::HordeWon => {
                    d.set("kind", "horde_won");
                }
                Notice::Blinked { unit, from, to } => {
                    d.set("kind", "blinked");
                    d.set("unit", unit.0 as i64);
                    d.set("from", Vector2::new(from.x, from.y));
                    d.set("to", Vector2::new(to.x, to.y));
                }
                Notice::Ping(p) => {
                    d.set("kind", "ping");
                    d.set("ping", ping_key(p.kind));
                    d.set("text", p.kind.text());
                    d.set("at", Vector2::new(p.at.x, p.at.y));
                    d.set("target", p.target.map_or(-1, |t| t.0 as i64));
                    d.set("from", p.from.map_or(-1, |t| t.0 as i64));
                }
            }
            out.push(&d.to_variant());
        }
        out
    }

    /// Missiles to draw: `{ key, pos, dir, radius, side: "own"|"ally"|"enemy", impact,
    /// unconfirmed, hard_cc, owner }`.
    #[func]
    fn missiles(&self) -> VarArray {
        let mut out = VarArray::new();
        let champions = self.champions_by_unit();
        for m in self.session.missiles_render(self.now()) {
            let mut d = VarDictionary::new();
            d.set("champion", self.whose(&champions, m.owner, m.slot));
            d.set("action", if m.item == 0 { variant::action(m.slot, m.variant) } else { "" });
            d.set("key", m.key as i64);
            d.set("pos", Vector2::new(m.pos.x, m.pos.y));
            d.set("dir", Vector2::new(m.dir.x, m.dir.y));
            d.set("radius", m.radius);
            d.set("side", side_name(m.side));
            d.set("impact", m.impact);
            d.set("unconfirmed", m.unconfirmed);
            d.set("hard_cc", m.hard_cc);
            d.set("owner", m.owner.0 as i64);
            d.set("leg", m.leg as i64);
            d.set("wall", m.wall);
            out.push(&d.to_variant());
        }
        out
    }

    /// Where each structure stands at a match's start: `{pos, kind, ally}`. What's missing of them
    /// in a match joined late has fallen.
    #[func]
    fn structures_at_first(&self) -> VarArray {
        let layout = &self.session.map().layout;
        let mut out = VarArray::new();
        for p in layout.placements.iter().filter(|p| p.kind != UnitKind::Relic) {
            let kind = match p.kind {
                UnitKind::Gatehouse => "gatehouse",
                UnitKind::Base => "base",
                _ => "turret",
            };
            let mut s = VarDictionary::new();
            s.set("pos", Vector2::new(p.pos.x, p.pos.y));
            s.set("kind", kind);
            s.set("ally", p.team == self.session.team());
            out.push(&s.to_variant());
        }
        out
    }

    /// The match map for drawing: `{ walls: [PackedVector2Array], brush: [PackedVector2Array],
    /// size: Vector2, fountains: [{ center, radius, ally }], roads: [PackedVector2Array],
    /// river: PackedVector2Array }` in game units. Roads run blue to red, one per lane: on a
    /// one-lane map from fountain to fountain and on past both (the old straight road), else
    /// from blue's Base out its lane to red's. Valid once the phase is "playing".
    #[func]
    fn map_geometry(&self) -> VarDictionary {
        let to_arrays = |polys: &[Vec<Vec2>]| {
            let mut arr = VarArray::new();
            for p in polys {
                let pts: PackedVector2Array = p.iter().map(|v| Vector2::new(v.x, v.y)).collect();
                arr.push(&pts.to_variant());
            }
            arr
        };
        let map = self.session.map();
        let mut d = VarDictionary::new();
        d.set("walls", &to_arrays(&map.walls).to_variant());
        d.set("brush", &to_arrays(&map.brush).to_variant());
        d.set("size", Vector2::new(map.size.x, map.size.y));
        let mut fountains = VarArray::new();
        for (i, f) in map.layout.fountains.iter().enumerate() {
            if let Some((c, r)) = f {
                let mut fd = VarDictionary::new();
                fd.set("center", Vector2::new(c.x, c.y));
                fd.set("radius", *r);
                fd.set("ally", i == self.session.team() as usize);
                fountains.push(&fd.to_variant());
            }
        }
        d.set("fountains", &fountains);
        // Where the structures stand (both teams'; not the relics): what the shops keep clear of.
        let structures: PackedVector2Array = map
            .layout
            .placements
            .iter()
            .filter(|p| p.kind != mftr_sim::UnitKind::Relic)
            .map(|p| Vector2::new(p.pos.x, p.pos.y))
            .collect();
        d.set("structures", &structures);
        let layout = &map.layout;
        let mut roads: Vec<Vec<Vec2>> = Vec::new();
        if let ([_], [Some((a, _)), Some((b, _))]) = (layout.lanes.as_slice(), layout.fountains) {
            let dir = (b - a).normalize_or_zero();
            roads.push(vec![a - dir * 4000.0, b + dir * 4000.0]);
        } else {
            let base =
                layout.placements.iter().find(|p| p.kind == UnitKind::Base && p.team == Team::Blue).map(|p| p.pos);
            for (lane, spawns) in layout.lanes.iter().zip(&layout.wave_spawn) {
                roads.push(base.into_iter().chain([spawns[0]]).chain(lane[0].iter().copied()).collect());
            }
        }
        d.set("roads", &to_arrays(&roads).to_variant());
        let river: PackedVector2Array = layout.river.iter().map(|v| Vector2::new(v.x, v.y)).collect();
        d.set("river", &river);
        d.set("season", layout.season.key());
        d
    }

    /// Whether `at` (units) is inside a wall.
    #[func]
    fn in_wall(&self, at: Vector2) -> bool {
        !self.session.map().walkable(Vec2::new(at.x, at.y), 1.0)
    }

    /// The cliffs' meshes and which walls are outcrops (15 §4; `maps::cliffs`). Built on each
    /// call: call once per map.
    #[func]
    fn map_cliffs(&self) -> VarDictionary {
        maps::cliffs(self.session.map(), maps::CLIFF_M)
    }

    /// The pieces the cliffs are built from: the map's walls, then the frame past its edges
    /// (units). The client cuts the shops' alcoves out of them (19 §4).
    #[func]
    fn map_cliff_pieces(&self) -> VarArray {
        maps::cliff_pieces(self.session.map())
    }

    /// The cliffs built from `pieces` (as `map_cliff_pieces` gives them, cut): the same
    /// `{ groups, outcrops }` as `map_cliffs`.
    #[func]
    fn map_cliffs_from(&self, pieces: VarArray) -> VarDictionary {
        maps::cliffs_from(&pieces, self.session.map().walls.len(), maps::CLIFF_M)
    }

    /// What the ground is made of where (15 §3): the map's ground control map, an RGBA8 Image.
    /// Baked on each call: call once per map (`map_geometry` is cheap and called often).
    #[func]
    fn map_ground(&self) -> Gd<godot::classes::Image> {
        maps::ground_image(self.session.map())
    }

    /// Everything a tooltip says about our champion's ability in `slot` (0–3 Q W E R, 4–5 D F;
    /// F may be an augment's spell), straight from the sim's data, so tooltips can't drift
    /// from the game: `{ name, kind, rank, max_rank, cooldowns: [s per rank], range, radius,
    /// speed, windup, delay, channel, strikes, pulses: { count, every, share, cc }, damage: {
    /// kind, base: [per rank], ad, ap, total }, heal: {…}, shield: {…}, cc: { kind, seconds,
    /// pct } }`, with absent parts left out; plus what 25 added: `text` (what the numbers don't
    /// say), `steps` (recast stages) and `hot` (the white-hot effect) with the same parts,
    /// `recast: { window, gap, beat_from?, beat_to?, beat_amp? }`, `riders: [{ kind, … }]`, and
    /// for the new kinds `guard`, `form`, `effigy`, `trade` their own numbers. `total`s use the
    /// champion's current attack damage and ability power at its current rank (rank 1 if
    /// unlearned). `one_lane`: what this mode makes of the champion's damage, said, if anything.
    #[func]
    fn ability_info(&self, slot: i64) -> VarDictionary {
        let d = VarDictionary::new();
        let Some(st) = self.session.own_state_now() else { return d };
        let champ = self.session.champion();
        let slot = slot.clamp(0, 5) as u8;
        let spell = if slot == 5 { st.progress.f_spell() } else { None };
        let Some(a) = spell.or_else(|| own_ability(&st, champ, slot)) else { return d };
        let (stats, _) = items::champion_stats(champ.def(), &st.progress.stats_key());
        let ranked = slot < 4 && self.session.rules().ranked;
        let max_rank: u8 = if !ranked {
            1
        } else if slot == 3 {
            3
        } else {
            5
        };
        let rank = if slot < 4 { st.progress.ranks[slot as usize] } else { 1 };
        // Ability haste (items, augments, Hyper) shortens Q W E R as the sim does when casting.
        let hyper = if slot < 3 && st.progress.hyper { mftr_sim::world::HYPER_HASTE } else { 0.0 };
        let haste = if slot < 4 { stats.ability_haste + hyper } else { 0.0 };
        let mut d = abilityinfo::info(
            &a,
            &abilityinfo::Caster {
                rank,
                max_rank,
                ranked,
                attack_damage: stats.attack_damage,
                ability_power: stats.ability_power,
                haste,
                camps: st.progress.camps,
                planted: matches!(champ.def().passive, mftr_sim::items::Passive::DeadWeight { .. }),
            },
        );
        let one_lane = self.session.map().layout.lanes.len() == 1 && !self.session.rules().horde;
        if slot < 4 && one_lane {
            d.set("one_lane", abilityinfo::one_lane(champ).as_str());
        }
        d
    }

    /// A champion's catalog entry, by name, with no match running (25): `{ name, class, hook,
    /// difficulty, playing: [tips], against: [tips], passive: { name, text }, abilities: [Q W E
    /// R as `ability_info` gives them, at rank 1 with level 1 stats] }`; empty for an unknown
    /// name. `hook` is "" until it's written. `one_lane`: what ARAM and its kin make of this
    /// champion's damage, "" for nothing.
    #[func]
    fn champion_about(&self, champion: GString) -> VarDictionary {
        let mut d = VarDictionary::new();
        let Some(c) = ChampionId::by_name(&champion.to_string()) else { return d };
        let def = c.def();
        d.set("name", def.name);
        d.set("class", format!("{:?}", def.class).to_lowercase().as_str());
        d.set("hook", def.about.hook);
        d.set("difficulty", def.about.difficulty as i64);
        let tips = |t: &[&'static str]| -> PackedStringArray {
            t.iter().filter(|t| !t.is_empty()).map(|t| GString::from(*t)).collect()
        };
        d.set("one_lane", abilityinfo::one_lane(c).as_str());
        d.set("playing", &tips(&def.about.playing));
        d.set("against", &tips(&def.about.against));
        let mut p = VarDictionary::new();
        let auto = itemtext::passive(&def.passive);
        let own = |own: &'static str, auto: String| if own.is_empty() { auto } else { own.to_string() };
        let (name, text) = auto.map_or((String::new(), String::new()), |(n, t)| (n.to_string(), t));
        p.set("name", own(def.about.passive, name).as_str());
        p.set("text", own(def.about.passive_text, text).as_str());
        d.set("passive", &p);
        let mut list = VarArray::new();
        for (slot, a) in def.abilities.iter().enumerate() {
            let caster = abilityinfo::Caster {
                rank: 1,
                max_rank: if slot == 3 { 3 } else { 5 },
                ranked: true,
                attack_damage: def.stats.attack_damage,
                ability_power: def.stats.ability_power,
                haste: 0.0,
                camps: 0,
                planted: matches!(def.passive, mftr_sim::items::Passive::DeadWeight { .. }),
            };
            list.push(&abilityinfo::info(a, &caster).to_variant());
        }
        d.set("abilities", &list);
        d
    }

    /// What our team sees, for the minimap and the fog drawn over the world: `{ cols, rows,
    /// cell, data }`, one byte per `cell`-unit square of the map (row-major from the map's
    /// origin), 255 seen and 0 not. The sim's rules (03 §10): each allied unit sees its radius,
    /// walls block sight, brush hides from outside it. A spectator sees everything.
    #[func]
    fn fog_grid(&self, cell: f32) -> VarDictionary {
        use mftr_sim::vision::vision_radius;
        let map = self.session.map();
        let cell = cell.max(25.0);
        let (cols, rows) = ((map.size.x / cell).ceil().max(1.0) as usize, (map.size.y / cell).ceil().max(1.0) as usize);
        let mut data = vec![0u8; cols * rows];
        let now = self.now();
        let team = self.session.team();
        let mut sources: Vec<(Vec2, f32)> = self
            .session
            .remote_render_units(now)
            .iter()
            .filter(|u| u.team == team && u.health > 0.0)
            .map(|u| (u.pos, vision_radius(u.kind)))
            .collect();
        if self.session.own_state_now().is_some_and(|s| s.alive())
            && let Some(own) = self.session.own_render_position(now)
        {
            sources.push((own, mftr_sim::vision::VISION_CHAMPION));
        }
        if self.session.is_spectator() {
            data.fill(255);
        } else {
            for (s, r) in sources.into_iter().filter(|(_, r)| *r > 0.0) {
                let brush = map.brush_at(s);
                let (c0, c1) =
                    (((s.x - r) / cell).floor().max(0.0) as usize, (((s.x + r) / cell).ceil() as usize).min(cols));
                let (r0, r1) =
                    (((s.y - r) / cell).floor().max(0.0) as usize, (((s.y + r) / cell).ceil() as usize).min(rows));
                for row in r0..r1 {
                    for col in c0..c1 {
                        let i = row * cols + col;
                        if data[i] == 255 {
                            continue;
                        }
                        // How far inside the vision circle the cell is, over about one cell:
                        // the client's linear filtering then draws a smooth circle edge
                        // instead of the cells' stair steps.
                        let p = Vec2::new((col as f32 + 0.5) * cell, (row as f32 + 0.5) * cell);
                        let inside = ((r - (p - s).length()) / cell + 0.5).clamp(0.0, 1.0);
                        let v = (inside * 255.0).round() as u8;
                        if v > data[i] && map.brush_at(p).is_none_or(|b| Some(b) == brush) && map.line_of_sight(s, p) {
                            data[i] = v;
                        }
                    }
                }
            }
        }
        let mut d = VarDictionary::new();
        d.set("cols", cols as i64);
        d.set("rows", rows as i64);
        d.set("cell", cell);
        d.set("data", &PackedByteArray::from(data.as_slice()));
        d
    }

    /// The action (`q`…`f`) a champion's dash or lunge sits on, or "" (A4b: dash VFX).
    /// The action (`w`, `r2`) by which `champion` makes `what`: one of a kit's own units
    /// (`effigy`, `puppet`, `soul`, `risen`), or a cast of a kind (`guard`, `trade`, `ride`, `release`,
    /// `call`, `throw`, `moor`); "" if it doesn't. A creator's champion has them on any slot.
    #[func]
    fn action_of(&self, champion: GString, what: GString) -> GString {
        use mftr_sim::ability::{Effect, Rider};
        let what = what.to_string();
        let is = |a: &mftr_sim::ability::Ability, e: &Effect| match what.as_str() {
            "effigy" => matches!(e, Effect::Effigy(_)),
            "trade" => matches!(e, Effect::Trade(_)),
            "guard" => matches!(e, Effect::Guard(_)),
            "ride" => matches!(e, Effect::Ride(_)),
            "release" => matches!(e, Effect::Release) && matches!(a.effect, Effect::Ride(_)),
            "call" => matches!(e, Effect::Call(_)),
            "throw" => matches!(e, Effect::Throw(_)),
            "moor" => matches!(e, Effect::Moor(_)),
            "puppet" => *e == a.effect && a.has(|r| matches!(r, Rider::Wake { .. })),
            "soul" => *e == a.effect && a.has(|r| matches!(r, Rider::Soul { .. })),
            "risen" => *e == a.effect && a.has(|r| matches!(r, Rider::Doom { .. })),
            _ => false,
        };
        let Some(c) = ChampionId::by_name(&champion.to_string()) else { return GString::new() };
        for (slot, a) in c.def().abilities.iter().enumerate() {
            if let Some((v, _)) = a.effects().find(|(_, e)| is(a, e)) {
                return GString::from(variant::action(slot as u8, v));
            }
        }
        GString::new()
    }

    #[func]
    fn action_info(&self, champion: GString, action: GString) -> VarDictionary {
        // A6: where `<action>.fire` effects play: `shape` (`nova`, `line`, `beam`, `area`,
        // `dash`, `haul`, `strike`, `wall`, `tunnel`, `mirror`, `support`, `melee`, `ranged`), `radius`
        // and `reach` in meters from the kit; `pierce`, `split`: a line's own ways.
        use mftr_sim::ability::Effect;
        let mut d = VarDictionary::new();
        let Some(c) = ChampionId::by_name(&champion.to_string()) else { return d };
        let def = c.def();
        let (shape, radius, reach) = match action.to_string().as_str() {
            "attack" if def.attack.bolt_speed > 0.0 => ("ranged", 0.0, def.attack.range),
            "attack" => ("melee", 0.0, def.attack.range),
            a => match variant::of_action(a).and_then(|(s, v)| c.ability(s).map(|ab| ab.effect_of(v))) {
                Some(Effect::Line(l)) => ("line", l.radius, l.range),
                Some(Effect::Beam(b)) => ("beam", b.radius, b.range),
                Some(Effect::Area(r)) if r.range == 0.0 => ("nova", r.radius, 0.0),
                Some(Effect::Area(r)) => ("area", r.radius, r.range),
                Some(Effect::Dash(_) | Effect::Lunge(_)) => ("dash", 0.0, 0.0),
                Some(Effect::Effigy(e)) => ("effigy", e.radius, e.range),
                Some(Effect::Guard(g)) => ("nova", g.radius, 0.0),
                Some(Effect::Strike(s)) => ("strike", s.shape.half_width(), s.reach()),
                Some(Effect::Raise(r)) => ("wall", r.radius, if r.along { r.length } else { r.range }),
                Some(Effect::Passage(p)) => ("tunnel", p.radius, p.range),
                Some(Effect::Mirror(m)) => ("mirror", m.radius, m.range),
                Some(Effect::Moor(m)) => ("area", m.radius, m.range),
                Some(Effect::HaulIn(_)) => ("haul", 0.0, 0.0),
                Some(Effect::Hold(h)) => ("nova", h.radius, 0.0),
                Some(Effect::Tide(t)) => ("nova", t.radius, 0.0),
                Some(Effect::Brace(b)) => ("nova", b.radius, 0.0),
                Some(Effect::Mist(m)) => ("mist", m.radius, m.range),
                Some(Effect::Strings(s)) => ("area", s.radius, s.range),
                Some(Effect::Throw(t)) => ("area", t.radius, t.range),
                Some(Effect::Ride(r)) => ("ride", 0.0, r.range),
                Some(Effect::Call(k)) => ("call", 0.0, k.range),
                Some(_) => ("support", 0.0, 0.0),
                None => ("", 0.0, 0.0),
            },
        };
        // Lines that pass through people, and those that part in two.
        let line = |f: &dyn Fn(mftr_sim::flight::Flight) -> bool| {
            variant::of_action(&action.to_string())
                .and_then(|(s, v)| c.ability(s).map(|ab| ab.effect_of(v)))
                .is_some_and(|e| matches!(e, Effect::Line(l) if f(l.flight)))
        };
        d.set("pierce", line(&|f| f.pierce));
        d.set("split", line(&|f| f.split.range > 0.0));
        // Strikes that drive whoever they hit through walls.
        let through = variant::of_action(&action.to_string())
            .and_then(|(s, v)| c.ability(s).map(|ab| ab.effect_of(v)))
            .is_some_and(
                |e| matches!(e, Effect::Strike(s) if matches!(s.cc, mftr_sim::ability::Cc::Push { through: true, .. })),
            );
        d.set("through", through);
        // A strike whose kick throws its owner back, and how wide a cone opens.
        let strike = variant::of_action(&action.to_string())
            .and_then(|(s, v)| c.ability(s).map(|ab| ab.effect_of(v)))
            .and_then(|e| if let Effect::Strike(s) = e { Some(s) } else { None });
        d.set("kick", strike.is_some_and(|s| s.kick > 0.0));
        if let Some(mftr_sim::strike::Shape::Cone { angle, .. }) = strike.map(|s| s.shape) {
            d.set("angle", angle);
        }
        let dash = variant::of_action(&action.to_string()).and_then(|(s, v)| c.ability(s).map(|ab| ab.effect_of(v)));
        d.set("skim", matches!(dash, Some(Effect::Dash(x)) if x.skim > 0.0));
        d.set("shape", shape);
        d.set("radius", radius * 0.01);
        d.set("reach", reach * 0.01);
        d
    }

    /// Casts with no windup since the last call (A6): `[{ unit, slot, variant, action, lender }]`,
    /// own included; `lender`: whose ultimate it is, if stolen.
    #[func]
    fn take_instant_casts(&mut self) -> VarArray {
        let mut out = VarArray::new();
        for (unit, slot, v, dash) in self.session.take_instant_casts() {
            let mut d = VarDictionary::new();
            d.set("lender", self.session.lender(unit, slot).map_or("", |c| c.def().name));
            d.set("unit", unit.0 as i64);
            d.set("slot", slot as i64);
            d.set("variant", v as i64);
            d.set("action", variant::action(slot, v));
            d.set("dash_ends", dash.map_or(0, |t| t.0 as i64));
            out.push(&d.to_variant());
        }
        out
    }

    /// Item actives used since the last call (18 §4), confirmed: `[{ unit, item, name, point }]`.
    #[func]
    fn take_item_uses(&mut self) -> VarArray {
        let mut out = VarArray::new();
        for (unit, item, point) in self.session.take_item_uses() {
            let mut d = VarDictionary::new();
            d.set("unit", unit.0 as i64);
            d.set("item", item as i64);
            d.set("name", items::item(item).and_then(|i| itemtext::active(&i.active)).map_or("", |(n, _)| n));
            d.set("point", Vector2::new(point.x, point.y));
            out.push(&d.to_variant());
        }
        out
    }

    /// Veils (Shade's clouds, 01 §9) to draw now: `[{ owner, ours, center, radius, progress }]`,
    /// progress 0 when the cloud forms to 1 when it fades.
    #[func]
    fn veils(&self) -> VarArray {
        let mut out = VarArray::new();
        for (owner, ours, center, radius, progress) in self.session.veils_render(self.now()) {
            let mut d = VarDictionary::new();
            d.set("owner", owner.0 as i64);
            d.set("ours", ours);
            d.set("center", Vector2::new(center.x, center.y));
            d.set("radius", radius);
            d.set("progress", progress);
            out.push(&d.to_variant());
        }
        out
    }

    #[func]
    fn dash_action(&self, champion: GString) -> GString {
        let Some(c) = ChampionId::by_name(&champion.to_string()) else { return GString::new() };
        let slot = (0..SLOTS as u8).find(|s| {
            matches!(
                c.ability(*s).map(|a| a.effect),
                Some(mftr_sim::ability::Effect::Dash(_) | mftr_sim::ability::Effect::Lunge(_))
            )
        });
        GString::from(slot.map_or("", |s| ACTIONS[s as usize]))
    }

    /// Own champion on the input timeline: `{ champion, health, max_health, shield, dead,
    /// respawn_in, stunned, rooted, casting, attacking, dashing, facing (radians), attack_variant,
    /// recovering, buffered_slot (-1 = none), cooldowns: [6 × seconds], abilities: [6 × name] }`.
    /// Health and shield are predicted; damage arrives from the server.
    #[func]
    fn own_status(&self) -> VarDictionary {
        let mut d = VarDictionary::new();
        let now = self.now();
        let champ = self.session.champion();
        d.set("champion", champ.def().name);
        let mut names = VarArray::new();
        // F may be an augment's spell in its place.
        let spell = self.session.own_state_now().and_then(|s| s.progress.f_spell());
        for slot in 0..SLOTS as u8 {
            let own = self.session.own_state_now().map_or(champ.ability(slot), |s| own_ability(&s, champ, slot));
            let a = if slot == 5 { spell.or(own) } else { own };
            names.push(&a.map_or("", |a| a.name).to_variant());
        }
        d.set("abilities", &names);
        if let (Some(s), Some(t)) = (self.session.own_state_now(), self.session.input_sim_time(now)) {
            d.set("health", s.health);
            // The resource (01 §9): its kind ("" costless), what there is now, the pool, Q W E R's costs.
            let r = champ.def().resource;
            let kind = match r.kind {
                mftr_sim::champion::ResourceKind::None => "",
                mftr_sim::champion::ResourceKind::Mana => "mana",
                mftr_sim::champion::ResourceKind::Energy => "energy",
                mftr_sim::champion::ResourceKind::Rage => "rage",
                mftr_sim::champion::ResourceKind::Health => "health",
            };
            d.set("resource_kind", kind);
            if !kind.is_empty() {
                let level = s.progress.level;
                let have = r.available(s.resource, s.health, level);
                d.set("resource", if have.is_finite() { have } else { 0.0 });
                d.set("resource_max", r.max_at(level));
                let costs: PackedFloat32Array = r.costs.iter().copied().collect();
                d.set("resource_costs", &costs);
            }
            let (stats, attack) = items::champion_stats(champ.def(), &s.progress.stats_key());
            d.set("max_health", stats.max_health);
            d.set("attack_damage", stats.attack_damage);
            d.set("ability_power", stats.ability_power);
            d.set("armor", stats.armor);
            d.set("magic_resist", stats.magic_resist);
            d.set("attack_speed", attack.attack_speed);
            d.set("move_speed", stats.move_speed);
            d.set("ability_haste", stats.ability_haste);
            let mut inv = VarArray::new();
            for i in s.progress.items {
                inv.push(&(i as i64).to_variant());
            }
            d.set("items", &inv);
            let charges: PackedInt32Array = s.progress.charges.iter().map(|c| *c as i32).collect();
            d.set("charges", &charges);
            // Item actives' cooldowns (seconds left per slot) and what items have built up:
            // Tally stacks, quest gold, hatchling food (18 §5–§7).
            let g = &s.progress.gear;
            let ready: PackedFloat32Array =
                g.ready.iter().map(|r| if *r > t { r.secs_since(t) } else { 0.0 }).collect();
            d.set("item_cooldowns", &ready);
            d.set("tally", g.tally as i64);
            d.set("quest", g.quest as i64);
            d.set("quest_stage", items::quest::STAGE as i64);
            d.set("quest_done", items::quest::DONE as i64);
            d.set("food", g.food as i64);
            d.set("grown_at", items::hatchling::GROWN as i64);
            // Item effects on us.
            d.set("encased", s.fx.encased(t));
            d.set("wounded", s.fx.wounds_until > t);
            d.set("burning", s.fx.burn_until > t);
            d.set("hasted", s.fx.haste_until > t);
            d.set("potion", if s.potion_until > t { s.potion_until.secs_since(t) } else { 0.0 });
            // The F spell, big monsters taken (Claim's upgrade) and the jungle buffs' seconds left.
            d.set("spell_f", s.progress.spell_f as i64);
            d.set("camps", s.progress.camps as i64);
            let left = |until: mftr_sim::SimTime| if until > t { until.secs_since(t) } else { 0.0 };
            d.set("insight", left(s.progress.insight_until));
            d.set("cinder", left(s.progress.cinder_until));
            // Recalling: seconds left of the channel (0 when not), and its full length.
            d.set("recall", if s.recalling() { s.recall_until.secs_since(t).max(0.0) } else { 0.0 });
            d.set("recall_total", mftr_sim::world::RECALL.0 as f64 / mftr_sim::time::SUBTICKS_PER_SECOND as f64);
            d.set("can_undo", s.progress.undo_len > 0);
            d.set("hitbox", self.session.own_radius());
            // ARAM: Mayhem: held augments and the open draft.
            let card = augment_card;
            let mut held = VarArray::new();
            for id in s.progress.augments.iter().filter(|id| **id != 0) {
                let mut c = card(*id);
                // Built-up augments show how far along they are.
                let p = &s.progress;
                match augments::augment(*id).map(|a| a.effect) {
                    Some(augments::Effect::Spellhunger) => {
                        c.set("progress", format!("{}/{}", p.stacks, augments::SPELLHUNGER_CAP));
                    }
                    Some(augments::Effect::ChampionOfChaos) => {
                        let done = p.takedowns >= augments::CHAOS_TAKEDOWNS;
                        let n = p.takedowns.min(augments::CHAOS_TAKEDOWNS);
                        c.set(
                            "progress",
                            if done { "done".to_string() } else { format!("{n}/{}", augments::CHAOS_TAKEDOWNS) },
                        );
                    }
                    _ => {}
                }
                held.push(&c.to_variant());
            }
            d.set("augments", &held);
            let mut offer = VarArray::new();
            for id in s.progress.offer.iter().filter(|id| **id != 0) {
                offer.push(&card(*id).to_variant());
            }
            d.set("offer", &offer);
            // Per choice: can it still be rerolled, and is its reroll golden (one tier up)?
            let open = s.progress.offer[0] != 0;
            let can: Vec<bool> = (0..augments::CHOICES).map(|c| open && s.progress.rerolled & (1 << c) == 0).collect();
            let mut rerolls = VarArray::new();
            for c in can {
                rerolls.push(&c.to_variant());
            }
            d.set("can_reroll", &rerolls);
            // Stat Anvils (Mayhem): the open one's choices, and what's been kept so far.
            let tiers = ["Silver", "Gold", "Prismatic"];
            let mut anvil = VarArray::new();
            for c in s.progress.anvil_offer {
                if let Some((tier, stat)) = mftr_sim::anvils::unpack(c) {
                    let mut m = VarDictionary::new();
                    m.set("tier", tiers[tier.min(2) as usize]);
                    m.set("stat", stat.name());
                    m.set("text", anvil_text(stat, mftr_sim::anvils::TIER_UNITS[tier.min(2) as usize]).as_str());
                    anvil.push(&m.to_variant());
                }
            }
            d.set("anvil_offer", &anvil);
            let mut kept = VarArray::new();
            for (stat, n) in mftr_sim::anvils::STATS.iter().zip(s.progress.anvil) {
                if n > 0 {
                    kept.push(&anvil_text(*stat, n).to_variant());
                }
            }
            d.set("anvils_kept", &kept);
            d.set("anvil_cost", mftr_sim::anvils::COST);
            d.set("anvil_level", mftr_sim::anvils::MIN_LEVEL as i64);
            d.set("mayhem", self.session.rules().augments);
            // A map with a jungle: Claim can be taken in F.
            d.set("jungle", !self.session.map().layout.camps.is_empty());
            // Wards: the trinket (0 totem, 1 lens), its charges, seconds until it's next
            // ready (a charge, or the lens), and an active sweep's seconds left.
            d.set("wards", self.session.map().layout.wards);
            d.set("trinket", s.progress.trinket as i64);
            d.set("trinket_charges", s.progress.trinket_charges as i64);
            d.set(
                "trinket_ready",
                if s.progress.trinket_ready > t { s.progress.trinket_ready.secs_since(t) } else { 0.0 },
            );
            d.set("sweep", if s.progress.sweep_until > t { s.progress.sweep_until.secs_since(t) } else { 0.0 });
            d.set("golden", s.progress.golden as i64 - 1);
            d.set("shield", if s.shield_until > t { s.shield } else { 0.0 });
            d.set("dead", !s.alive());
            d.set("in_brush", s.alive() && self.session.own_in_hidden_brush(now));
            d.set("respawn_in", s.respawn_at.map_or(0.0, |r| r.secs_since(t)));
            let p = s.progress;
            d.set("level", p.level as i64);
            d.set("xp", p.xp as i64);
            d.set("xp_next", mftr_sim::world::xp_to_next(p.level) as i64);
            d.set("gold", p.gold.floor() as i64);
            d.set("points", p.points as i64);
            d.set("ranked", self.session.rules().ranked);
            let mut ranks = VarArray::new();
            let mut can_rank = VarArray::new();
            for slot in 0..4u8 {
                let r = p.ranks[slot as usize];
                ranks.push(&(r as i64).to_variant());
                let ok = p.points > 0 && r < mftr_sim::champion::max_rank(slot, p.level);
                can_rank.push(&ok.to_variant());
            }
            d.set("ranks", &ranks);
            d.set("can_rank", &can_rank);
            d.set("stunned", s.stunned_until > t);
            d.set("rooted", s.rooted_until > t);
            d.set("casting", s.cast.is_some());
            d.set("attacking", s.attack.is_some());
            d.set("dashing", s.dash.is_some());
            let dash = self.session.own_dash();
            d.set("own_dash", dash.is_some());
            d.set("dash_ends", dash.map_or(0, |t| t.0 as i64));
            d.set("hauling", self.session.hauling());
            // A2 (10 §3–4): facing (radians), attack animation variant, follow-through, buffer.
            d.set("facing", s.facing.y.atan2(s.facing.x));
            d.set("attack_variant", (s.attacks & 3) as i64);
            d.set("recovering", s.recovering(t));
            d.set("buffered_slot", s.buffered.map_or(-1, |b| b.slot as i64));
            // A3: what the animator shows, retimed to the predicted sim times (10 §4.3).
            let windup_of = |slot: u8, v: u8| {
                own_ability(&s, champ, slot).and_then(|a| a.effect_of(v).windup()).unwrap_or(mftr_sim::SimDuration(0))
            };
            let progress = |end: mftr_sim::SimTime, len: mftr_sim::SimDuration| {
                if len.0 == 0 { 1.0 } else { (1.0 - end.secs_since(t) / (len.0 as f32 / 1920.0)).clamp(0.0, 1.0) }
            };
            let blow = self.session.own_blow();
            let (action, phase, prog) = if let Some(c) = s.cast {
                d.set("anim_slot", c.slot as i64);
                d.set("anim_stage", c.variant as i64);
                d.set("windup_action", variant::action(c.slot, c.variant));
                ("cast", "windup", progress(c.fire_at, windup_of(c.slot, c.variant)))
            } else if let Some(w) = s.attack {
                ("attack", "windup", progress(w.fire_at, attack.windup()))
            } else if let Some((at, _)) = blow.filter(|(at, _)| *at > t) {
                ("attack", "windup", progress(at, attack.windup()))
            } else if s.recovering(t) {
                ("continue", "follow", -1.0)
            } else {
                ("", "", -1.0)
            };
            d.set("anim_action", action);
            d.set("anim_phase", phase);
            d.set("anim_progress", prog);
            d.set("anim_variant", s.attacks as i64);
            d.set("landed", blow.is_some_and(|(at, there)| there && at <= t));
            d.set("slowed", s.slow > 0 && s.slowed_until > t);
            self.own_kit(&mut d, &s, champ, t);
            let mut cds = VarArray::new();
            for (slot, c) in s.cooldowns.iter().enumerate() {
                // A stolen ultimate is there to cast whatever the theft's own cooldown.
                let ready = slot == 3 && s.kit.loaded(t);
                cds.push(&if ready { 0.0 } else { c.secs_since(t) }.to_variant());
            }
            d.set("cooldowns", &cds);
        }
        d
    }

    #[func]
    fn stop(&mut self) {
        let now = self.now();
        if self.session.stop(now).is_some() {
            self.send_input(now);
        }
    }

    #[func]
    fn own_unit_id(&self) -> i64 {
        self.session.unit().0 as i64
    }

    /// Own champion on the input timeline (03a §3), including correction smoothing.
    #[func]
    fn own_position(&self) -> Vector2 {
        let p = self.session.own_render_position(self.now()).unwrap_or(Vec2::ZERO);
        Vector2::new(p.x, p.y)
    }

    /// Remote units to draw. Each entry: `{ id, pos: Vector2, minion, turret, champion (name or
    /// ""), red, ally, radius (collision), gameplay_radius, augments ([{ name, tier }]),
    /// health, max_health, shield, stunned, rooted, attacking, attack_variant, recovering, facing
    /// (radians), dashing, windup?, windup_dir? }`.
    /// Champions are on `T_interp`; minions near us blend toward `T_input` (03a §5).
    #[func]
    fn remote_units(&self) -> VarArray {
        let mut out = VarArray::new();
        for u in self.session.remote_render_units(self.now()) {
            let mut d = VarDictionary::new();
            d.set("id", u.id.0 as i64);
            d.set("pos", Vector2::new(u.pos.x, u.pos.y));
            d.set("minion", u.kind == UnitKind::Minion);
            // A5: which minion model to draw ("" for anything else).
            d.set(
                "minion_kind",
                match u.minion {
                    Some(mftr_sim::MinionKind::Melee) => "melee",
                    Some(mftr_sim::MinionKind::Caster) => "caster",
                    Some(mftr_sim::MinionKind::Siege) => "siege",
                    Some(mftr_sim::MinionKind::Super) => "super",
                    None => "",
                },
            );
            d.set("turret", matches!(u.kind, UnitKind::RigTurret | UnitKind::Turret));
            d.set(
                "kind",
                match u.kind {
                    UnitKind::Champion => "champion",
                    UnitKind::Minion => "minion",
                    UnitKind::RigTurret | UnitKind::Turret => "turret",
                    UnitKind::Gatehouse => "gatehouse",
                    UnitKind::Base => "base",
                    UnitKind::Relic => "relic",
                    UnitKind::Monster => "monster",
                    UnitKind::Ward => "ward",
                    UnitKind::Summon => "summon",
                },
            );
            // A jungle monster: its kind ("warden", "hound_alpha", …), name and size class.
            if let Some(m) = u.monster {
                d.set("monster", monster_key(m));
                d.set("monster_name", m.def().name);
                d.set("big", m.def().big);
            }
            d.set("boss", self.session.horde().and_then(|h| h.boss).is_some_and(|b| b.0 == u.id));
            d.set("neutral", u.team == Team::Neutral);
            if let Some(k) = u.ward {
                d.set("ward", if k == mftr_sim::wards::WardKind::Control { "control" } else { "stealth" });
            }
            d.set("protected", u.protected);
            d.set("recalling", u.recalling);
            d.set("plates", u.plates as i64);
            d.set("champion", u.champion.map_or("", |c| c.def().name));
            d.set("health", u.health);
            d.set("max_health", u.max_health);
            d.set("shield", u.shield);
            d.set("level", u.level as i64);
            d.set("gameplay_radius", u.gameplay_radius);
            let mut held = VarArray::new();
            for a in u.augments.iter().filter_map(|id| augments::augment(*id)) {
                let mut c = VarDictionary::new();
                c.set("name", a.name);
                c.set("tier", a.tier.name());
                held.push(&c.to_variant());
            }
            d.set("augments", &held);
            d.set("attacking", u.attacking);
            d.set("attack_variant", u.attack_variant as i64);
            d.set("recovering", u.recovering);
            // A3: the animator's inputs (10 §6). Remote attacks have no timing on the wire:
            // they play at the clip's own rate.
            let (action, phase, prog) = if let Some((p, _)) = u.windup {
                d.set("anim_slot", u.windup_slot as i64);
                d.set("anim_stage", u.windup_variant as i64);
                ("cast", "windup", p)
            } else if u.attacking {
                ("attack", "windup", -1.0)
            } else if u.recovering {
                ("continue", "follow", -1.0)
            } else {
                ("", "", -1.0)
            };
            d.set("anim_action", action);
            d.set("anim_phase", phase);
            d.set("anim_progress", prog);
            d.set("anim_variant", u.attack_variant as i64);
            d.set("landed", u.landed);
            d.set("facing", u.facing);
            d.set("rooted", u.rooted);
            d.set("dashing", u.dashing);
            d.set("own_dash", u.own_dash.is_some());
            d.set("dash_ends", u.own_dash.map_or(0, |t| t.0 as i64));
            d.set("hauling", u.hauling);
            d.set("slowed", u.slowed);
            d.set("stunned", u.stunned);
            d.set("encased", u.encased);
            d.set("wounded", u.wounded);
            d.set("burning", u.burning);
            d.set("veiled", u.veiled);
            // What its kit shows (25), and a kit's own units: "effigy", "puppet", "soul"…
            if let Some((kind, owner)) = u.summon {
                d.set("summon", summon_key(kind));
                d.set("summoner", owner.0 as i64);
            }
            for (name, on) in [
                ("guarding", u.kit.guarding),
                ("formed", u.kit.formed),
                ("flying", u.kit.flying),
                ("riding", u.kit.riding),
                ("hot", u.kit.hot),
                ("doomed", u.kit.doomed),
                ("bracing", u.kit.bracing),
            ] {
                d.set(name, on);
            }
            d.set("rings", u.kit.rings as i64);
            d.set("loot", u.kit.loot.map_or("", |c| c.def().name));
            d.set("lent", u.kit.spent);
            if let Some((p, dir)) = u.windup {
                d.set("windup", p);
                d.set("windup_dir", Vector2::new(dir.x, dir.y));
                d.set("windup_slot", u.windup_slot as i64);
                d.set("windup_action", variant::action(u.windup_slot, u.windup_variant));
            }
            d.set("red", u.team == Team::Red);
            d.set("ally", u.team == self.session.team());
            d.set("radius", u.collision_radius);
            out.push(&d.to_variant());
        }
        out
    }

    /// Turn client collision proxies and the minion bubble on or off (A/B testing, 03a §12).
    #[func]
    fn set_collision_proxies(&mut self, enabled: bool) {
        self.session.set_collision_proxies(enabled);
    }

    /// Seconds since the match began (the sim's clock, predicted), for the HUD's game timer.
    #[func]
    fn match_seconds(&self) -> f64 {
        let started = self.session.scoreboard().map_or(mftr_sim::SimTime(0), |b| b.started_at);
        self.session.input_sim_time(self.now()).map_or(0.0, |t| t.secs_since(started).max(0.0) as f64)
    }

    /// Horde objective and wave progress (empty in other modes), for players and spectators.
    #[func]
    fn horde_status(&self) -> VarDictionary {
        let mut d = VarDictionary::new();
        let Some(h) = self.session.horde() else { return d };
        d.set("wave", h.wave as i64);
        d.set("cleared", h.cleared as i64);
        d.set("goal", mftr_sim::horde::GOAL as i64);
        d.set("enemies", h.enemies as i64);
        d.set("incoming", h.incoming as i64);
        d.set("preparing", h.next_wave_at.is_some());
        let now = self.session.input_sim_time(self.now());
        let next = h.next_wave_at.and_then(|at| now.map(|now| at.secs_since(now).max(0.0))).unwrap_or(0.0);
        d.set("next_in", next);
        d.set("won", h.won);
        d.set("ended", h.ended);
        d.set("base_health", h.base.0 as i64);
        d.set("base_max_health", h.base.1 as i64);
        if let Some((id, health, max)) = h.boss {
            d.set("boss_id", id.0 as i64);
            d.set("boss_health", health as i64);
            d.set("boss_max_health", max as i64);
            d.set("boss_name", if h.wave.is_multiple_of(20) { "Ember Brute" } else { "Azure Warden" });
        }
        d
    }

    /// Every champion's score (the Tab breakdown): `[{ unit, champion, team, ally, you, bot,
    /// level, kills, deaths, assists, cs, items: [ids], augments: [{ id, name, tier, text }],
    /// respawn }]`, our team first.
    #[func]
    fn scoreboard(&self) -> VarArray {
        let mut out = VarArray::new();
        let Some(b) = self.session.scoreboard() else { return out };
        let mine = self.session.team();
        let mut rows: Vec<_> = b.rows.iter().collect();
        rows.sort_by_key(|r| (r.team != mine, r.unit.0));
        for r in rows {
            let mut d = VarDictionary::new();
            d.set("unit", r.unit.0 as i64);
            d.set("champion", r.champion.def().name);
            d.set("team", if r.team == Team::Blue { "blue" } else { "red" });
            d.set("ally", r.team == mine);
            d.set("you", r.unit == self.session.unit());
            d.set("bot", r.bot);
            d.set("level", r.level as i64);
            d.set("kills", r.kills as i64);
            d.set("deaths", r.deaths as i64);
            d.set("assists", r.assists as i64);
            d.set("cs", r.cs as i64);
            d.set("damage", r.damage as i64);
            let items: PackedInt32Array = r.items.iter().map(|i| *i as i32).collect();
            d.set("items", &items);
            let mut augs = VarArray::new();
            for id in r.augments.iter().filter(|id| **id != 0) {
                if augments::augment(*id).is_some() {
                    augs.push(&augment_card(*id).to_variant());
                }
            }
            d.set("augments", &augs);
            d.set("respawn", r.respawn_ds as f64 / 10.0);
            // The F spell's icon: Barrier, or an augment's spell in its place.
            let f = augments::spell(&r.augments).or_else(|| {
                if r.spell_f == mftr_sim::ability::SPELL_CLAIM {
                    Some(mftr_sim::ability::CLAIM)
                } else {
                    r.champion.ability(5)
                }
            });
            d.set("spell_f", f.map_or("barrier", |a| icon_kind(&a)));
            out.push(&d.to_variant());
        }
        out
    }

    /// Ask the server about unit `id` for the inspect window (01 §13); call a few times a
    /// second while it's open. The answer arrives as `inspect_info`.
    #[func]
    fn inspect(&mut self, id: i64) {
        if id < 0 || self.session.phase() != Phase::Playing {
            return;
        }
        let now = self.now();
        let p = self.session.inspect_packet(mftr_sim::world::UnitId(id as u32));
        self.transmit(p, now);
    }

    /// The latest answer about unit `id` (empty until one arrives): `{ attack_damage,
    /// ability_power, armor, magic_resist, attack_speed, attack_range, move_speed, ability_haste,
    /// health_regen, life_steal, items: [ids], augments: [cards], anvils: [texts], effects:
    /// [{ key, name, text, seconds, value, mood }] }`, `mood` "good", "bad" or "" (neutral).
    #[func]
    fn inspect_info(&self, id: i64) -> VarDictionary {
        let mut d = VarDictionary::new();
        let Some(i) = self.session.inspected().filter(|i| i.unit.0 as i64 == id) else { return d };
        d.set("attack_damage", i.attack_damage as i64);
        d.set("ability_power", i.ability_power as i64);
        d.set("armor", i.armor as i64);
        d.set("magic_resist", i.magic_resist as i64);
        d.set("attack_speed", i.attack_speed_milli as f64 / 1000.0);
        d.set("attack_range", i.attack_range as i64);
        d.set("move_speed", i.move_speed as i64);
        d.set("ability_haste", i.ability_haste as i64);
        d.set("health_regen", i.health_regen_tenths as f64 / 10.0);
        d.set("life_steal", i.life_steal_pct as i64);
        let items: PackedInt32Array = i.items.iter().map(|v| *v as i32).collect();
        d.set("items", &items);
        let mut augs = VarArray::new();
        for id in i.augments.iter().filter(|id| **id != 0) {
            if augments::augment(*id).is_some() {
                augs.push(&augment_card(*id).to_variant());
            }
        }
        d.set("augments", &augs);
        let mut anvils = VarArray::new();
        for (stat, n) in mftr_sim::anvils::STATS.iter().zip(i.anvils) {
            if n > 0 {
                anvils.push(&anvil_text(*stat, n).to_variant());
            }
        }
        d.set("anvils", &anvils);
        let mut effects = VarArray::new();
        for e in &i.effects {
            let (key, name, text, mood) = effect_text(e);
            let mut m = VarDictionary::new();
            m.set("key", key);
            m.set("name", name.as_str());
            m.set("text", text.as_str());
            m.set("seconds", e.tenths as f64 / 10.0);
            m.set("value", e.value as i64);
            m.set("mood", mood);
            effects.push(&m.to_variant());
        }
        d.set("effects", &effects);
        d
    }

    /// Turrets destroyed: `[ours, theirs]` (the Tab breakdown's header).
    #[func]
    fn towers(&self) -> PackedInt32Array {
        let Some(b) = self.session.scoreboard() else { return PackedInt32Array::new() };
        let t = if self.session.team() == Team::Blue { b.towers } else { [b.towers[1], b.towers[0]] };
        t.iter().map(|n| *n as i32).collect()
    }

    /// The recap of our latest death (01 §13), every hit of the fight accounted for: `{ killer,
    /// total, seconds, physical, magic, true, absorbed, stunned, rooted, slowed, sources: [{
    /// name, champion, kind, total, lines: [{ what, key, kind, total, hits }] }] }`, or empty.
    #[func]
    fn death_recap(&self) -> VarDictionary {
        use mftr_sim::world::DamageOrigin;
        let mut d = VarDictionary::new();
        let Some(r) = self.session.last_recap() else { return d };
        let kind_name = |k: DamageKind| match k {
            DamageKind::Physical => "physical",
            DamageKind::Magic => "magic",
            DamageKind::True => "true",
        };
        let unit_name = |kind: UnitKind, champion: Option<ChampionId>| -> String {
            match (kind, champion) {
                (_, Some(c)) => c.def().name.to_string(),
                (UnitKind::Minion, _) => "Minion".into(),
                (UnitKind::Turret, _) => "Turret".into(),
                (UnitKind::Gatehouse, _) => "Gatehouse".into(),
                (UnitKind::Base, _) => "Base".into(),
                _ => "Unknown".into(),
            }
        };
        let killer = r.sources.iter().find(|s| s.source == r.killer);
        d.set("killer", killer.map_or("the fountain".to_string(), |s| unit_name(s.kind, s.champion)).as_str());
        for (k, v) in [
            ("total", r.total),
            ("seconds", r.seconds),
            ("physical", r.physical),
            ("magic", r.magic),
            ("true", r.true_damage),
            ("absorbed", r.absorbed),
            ("stunned", r.stunned),
            ("rooted", r.rooted),
            ("slowed", r.slowed),
        ] {
            d.set(k, v);
        }
        let mut sources = VarArray::new();
        for s in &r.sources {
            let mut m = VarDictionary::new();
            m.set("name", unit_name(s.kind, s.champion).as_str());
            m.set("champion", s.champion.map_or("", |c| c.def().name));
            m.set("killer", s.source == r.killer);
            m.set("total", s.total);
            let mut lines = VarArray::new();
            for l in &s.lines {
                let mut x = VarDictionary::new();
                let (what, key) = match l.origin {
                    DamageOrigin::Attack => ("Basic attacks".to_string(), ""),
                    DamageOrigin::Ability(slot) => (
                        s.champion.and_then(|c| c.ability(slot)).map_or("Ability".to_string(), |a| a.name.to_string()),
                        ["Q", "W", "E", "R", "D", "F"].get(slot as usize).copied().unwrap_or(""),
                    ),
                    // A champion's own passive (20 §8.1) has no item.
                    DamageOrigin::Item(items::INNATE) | DamageOrigin::Passive => {
                        let name = s.champion.map_or("", |c| c.def().about.passive);
                        (if name.is_empty() { "Passive" } else { name }.to_string(), "")
                    }
                    DamageOrigin::Item(id) => (items::item(id).map_or("Item".to_string(), |i| i.name.to_string()), ""),
                    DamageOrigin::Augment(id) => {
                        (augments::augment(id).map_or("Augment".to_string(), |a| a.name.to_string()), "")
                    }
                    DamageOrigin::Fountain => ("Fountain".to_string(), ""),
                    DamageOrigin::Tie => ("Shared along a thread".to_string(), ""),
                };
                x.set("what", what.as_str());
                x.set("key", key);
                x.set("kind", kind_name(l.kind));
                x.set("total", l.total);
                x.set("hits", l.hits as i64);
                lines.push(&x.to_variant());
            }
            m.set("lines", &lines);
            sources.push(&m.to_variant());
        }
        d.set("sources", &sources);
        d
    }

    /// Net graph data (03 §14).
    #[func]
    fn net_stats(&self) -> VarDictionary {
        let s = &self.session;
        let st = &s.stats;
        let mut d = VarDictionary::new();
        d.set("rtt_ms", s.rtt() * 1e3);
        d.set("margin_ms", s.margin() * 1e3);
        d.set("interp_ms", s.interp_buffer() * 1e3);
        d.set("commands", st.commands_issued as i64);
        d.set("late", st.commands_late as i64);
        d.set("mismatches", st.mismatches as i64);
        d.set("corrections", st.corrections.len() as i64);
        d.set("last_correction", st.corrections.last().copied().unwrap_or(0.0));
        d.set("visible_correction", s.visible_correction());
        d.set("kb_up", st.bytes_up as f64 / 1024.0);
        d.set("kb_down", st.bytes_down as f64 / 1024.0);
        let dodge = s.dodge_stats();
        d.set("enemy_missiles", dodge.enemy_missiles as i64);
        d.set("near_misses", dodge.near_misses as i64);
        d.set("ghost_hits", dodge.ghost_hits as i64);
        d.set("phantom_hits", dodge.phantom_hits as i64);
        d.set("kills", st.kills as i64);
        d.set("deaths", st.deaths as i64);
        d
    }
}

fn append_line(path: &str, line: &str) -> std::io::Result<()> {
    use std::io::Write;
    let new = std::fs::metadata(path).map_or(true, |m| m.len() == 0);
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(path)?;
    if new {
        writeln!(f, "{TSV_HEADER}")?;
    }
    writeln!(f, "{line}")
}

impl MatchClient {
    fn now(&self) -> f64 {
        self.pause.at(self.clock.elapsed().as_secs_f64())
    }

    /// Apply the current blind round's hidden condition (or clear it when the session is over).
    fn blind_apply(&mut self) {
        let condition = self.blind.as_ref().and_then(|b| b.plan.conditions.get(b.round).copied());
        let (profile, own, bubble) = match condition {
            Some(c) => (c.profile, c.own_missiles, c.minion_bubble),
            None => (LinkProfile::PERFECT, OwnMissileDisplay::default(), true),
        };
        self.set_link_profile(profile);
        self.session.set_own_missile_display(own);
        self.session.set_minion_bubble(bubble);
    }

    /// Route packets through simulated links with this profile (none for `perfect`). Packets
    /// in flight on the old links are dropped, like a short loss burst.
    fn set_link_profile(&mut self, profile: LinkProfile) {
        let seed = (self.now() * 1e6) as u64;
        self.links = (profile != LinkProfile::PERFECT)
            .then(|| (SimLink::new(profile, seed * 2 + 1), SimLink::new(profile, seed * 2 + 2)));
    }

    fn round_stats(&self) -> RoundStats {
        let d = self.session.dodge_stats();
        RoundStats {
            seconds: 0.0,
            rtt_ms: self.session.rtt() * 1e3,
            near_misses: d.near_misses,
            ghost_hits: d.ghost_hits,
            phantom_hits: d.phantom_hits,
            corrections_over_15: self.session.stats.corrections.iter().filter(|c| **c > 15.0).count() as u64,
        }
    }

    /// Send a packet now, or into the simulated uplink.
    fn lobby_action(&mut self, action: mftr_net::msg::LobbyAction) {
        let now = self.now();
        let p = self.session.lobby_packet(action);
        self.transmit(p, now);
    }

    /// Seal a game packet and send it.
    fn transmit(&mut self, packet: Vec<u8>, now: f64) {
        let datagrams = self.secure.as_mut().map(|s| s.seal(&packet)).unwrap_or_default();
        for d in datagrams {
            self.send_datagram(d, now);
        }
    }

    /// Send a datagram now, or into the simulated uplink.
    fn send_datagram(&mut self, datagram: Vec<u8>, now: f64) {
        match (&mut self.links, &self.socket) {
            (Some((up, _)), _) => up.send(datagram, now),
            (None, Some(s)) => {
                let _ = s.send(&datagram);
            }
            _ => {}
        }
    }

    /// The player's identity key, created on first use.
    fn identity(&mut self) -> std::io::Result<Identity> {
        if self.identity.is_none() {
            let path = user_path(IDENTITY_FILE);
            self.identity = Some(Identity::load_or_create(path.as_ref(), "player identity key")?.0);
        }
        Ok(self.identity.clone().expect("loaded"))
    }

    /// Transport state after receiving: report a refused connection, and trust a server's key
    /// once the handshake with it is done.
    fn check_transport(&mut self) {
        let Some(secure) = &self.secure else { return };
        if let Some(e) = secure.error() {
            let (ours, protocol) = (mftr_net::RELEASE, mftr_net::PROTOCOL_VERSION);
            let text = match e {
                // Servers from 0.17 on say which release they run.
                SecureError::Version { release: Some(theirs), .. } if mftr_client::update::is_newer(theirs, ours) => {
                    if mftr_client::update::offers_download(mftr_client::update::platform()) {
                        format!("This server runs MFTR {theirs}, and you have {ours}: get {theirs} to play here.")
                    } else {
                        format!(
                            "This server runs MFTR {theirs}, and you have {ours}: update to {theirs} (through your                              package manager or the flake) to play here."
                        )
                    }
                }
                SecureError::Version { release: Some(theirs), .. } if mftr_client::update::is_newer(ours, theirs) => {
                    format!(
                        "This server runs MFTR {theirs}, older than yours ({ours}): it has to update before you can play here."
                    )
                }
                SecureError::Version { server, .. } => format!(
                    "This server runs another version of MFTR (protocol {server}; you have {ours}, protocol {protocol}). \
                     Update the game, or ask the server's host to update it."
                ),
                SecureError::KeyChanged { expected, got } => {
                    self.key_conflict = Some((*expected, *got));
                    format!(
                        "This server's identity key changed since you last played on it (saved {expected}, now {got}). \
                         That happens when its host replaces the key or reinstalls the server; it can also mean \
                         something is pretending to be this server. Trust the new key only if you expected the change."
                    )
                }
            };
            self.last_error = GString::from(&text);
        } else if !self.trusted
            && secure.is_open()
            && let Some(fp) = secure.server_fingerprint()
        {
            let mut known = known_servers();
            if known.get(&self.server) != Some(fp) {
                known.set(&self.server, fp);
                if std::fs::write(user_path(KNOWN_FILE), known.to_text()).is_err() {
                    self.last_error = GString::from(&format!("could not write {}", user_path(KNOWN_FILE)));
                }
            }
            self.trusted = true;
        }
    }

    fn send_input(&mut self, now: f64) {
        let packet = self.session.input_packet(now);
        self.transmit(packet, now);
    }

    /// Drain the socket, advance the session, and send whatever is due.
    fn pump(&mut self) {
        let Some(socket) = self.socket.as_ref() else { return };
        let mut buf = [0u8; 2048];
        let mut packets = Vec::new();
        let mut refused = 0;
        loop {
            match socket.recv(&mut buf) {
                Ok(n) => {
                    packets.push(buf[..n].to_vec());
                    self.heard = true;
                    if self.last_error == NO_ANSWER {
                        self.last_error = GString::new();
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                // ICMP "port unreachable" (a reset on Windows): the server may just not be up
                // yet, so keep trying.
                Err(e)
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::ConnectionReset | std::io::ErrorKind::ConnectionRefused
                    ) =>
                {
                    self.last_error = GString::from(NO_ANSWER);
                    // Linux and macOS say so before what the server sent earlier, its goodbye
                    // among it: read on. (Not for ever, should it be said again and again.)
                    refused += 1;
                    if refused > 8 {
                        break;
                    }
                }
                Err(e) => {
                    self.last_error = GString::from(&e.to_string());
                    break;
                }
            }
        }
        let now = self.now();
        self.silent += (now - self.pumped).clamp(0.0, 0.25);
        self.pumped = now;
        if let Some((up, down)) = self.links.as_mut() {
            // Added latency (blind playtests): deliver what is due in both directions. Timing
            // granularity is one frame.
            for p in packets.drain(..) {
                down.send(p, now);
            }
            while let Some(p) = down.recv(now) {
                packets.push(p);
            }
            while let Some(p) = up.recv(now) {
                let _ = socket.send(&p);
            }
        }
        for p in packets {
            let Some(secure) = self.secure.as_mut() else { break };
            let packet = secure.receive(&p);
            let replies = secure.take_outgoing();
            if let Some(packet) = packet {
                self.silent = 0.0;
                self.session.handle_packet(&packet, now);
            }
            for d in replies {
                self.send_datagram(d, now);
            }
        }
        self.check_transport();
        self.session.update(now);
        match self.session.phase() {
            Phase::Connecting | Phase::Lobby if now >= self.next_hello => {
                let hello = self.session.hello_packet(now);
                self.transmit(hello, now);
                // Turned away (a busy server): ask again now and then. Files going back and
                // forth (the match's champions, one we bring: D83) go about 30 pieces a second.
                self.next_hello = now
                    + if self.session.rejected().is_some() {
                        2.0
                    } else if self.session.transferring() {
                        0.033
                    } else {
                        0.25
                    };
            }
            // The queue list: refreshed every few seconds (how many play each).
            Phase::Queues if now >= self.next_hello => {
                let hello = self.session.hello_packet(now);
                self.transmit(hello, now);
                self.next_hello = now + 3.0;
            }
            // A custom map: about 30 requests a second, each answered with the next piece.
            Phase::Map if now >= self.next_hello => {
                if let Some(p) = self.session.map_request_packet() {
                    self.transmit(p, now);
                }
                self.next_hello = now + 0.033;
            }
            // Paused: the connection is kept up. (What's in these packets the server lets lie.)
            Phase::Playing if self.pause.held() => {
                let wall = self.clock.elapsed().as_secs_f64();
                if wall - self.nudged >= 1.0 {
                    self.nudged = wall;
                    self.send_input(now);
                }
            }
            Phase::Playing if self.session.should_send(now) => self.send_input(now),
            _ => {}
        }
    }
}

const IDENTITY_FILE: &str = "identity.key";
const NO_ANSWER: &str = "No server is answering at this address yet (is it running, and is its UDP port open?)";
const KNOWN_FILE: &str = "known_servers.txt";

/// The OS path of a file in Godot's user data folder.
fn user_path(name: &str) -> String {
    ProjectSettings::singleton().globalize_path(&format!("user://{name}")).to_string()
}

fn known_servers() -> KnownServers {
    KnownServers::from_text(&std::fs::read_to_string(user_path(KNOWN_FILE)).unwrap_or_default())
}

/// One short line for an item: its stats, abbreviated, then its passives' and active's names
/// (the shop's list; the tooltip has the full text, `item_lines`).
fn item_text(it: &items::Item) -> String {
    let b = &it.bonus;
    let mut parts: Vec<String> = Vec::new();
    let mut flat = |v: f32, name: &str| {
        if v != 0.0 {
            parts.push(format!("+{v} {name}"));
        }
    };
    flat(b.attack_damage, "AD");
    flat(b.ability_power, "AP");
    flat(b.health, "HP");
    flat(b.armor, "armor");
    flat(b.magic_resist, "MR");
    flat(b.ability_haste, "haste");
    flat(b.lethality, "lethality");
    flat(b.magic_pen, "magic pen");
    flat(b.move_speed, "MS");
    flat(b.health_regen, "HP/s");
    let mut pct = |v: f32, name: &str| {
        if v != 0.0 {
            parts.push(format!("+{}% {name}", (v * 100.0).round()));
        }
    };
    pct(b.attack_speed, "AS");
    pct(b.crit_chance, "crit");
    pct(b.armor_pen, "armor pen");
    pct(b.magic_pen_pct, "magic pen");
    pct(b.life_steal, "life steal");
    pct(b.omnivamp, "omnivamp");
    pct(b.tenacity, "tenacity");
    pct(b.move_speed_pct, "MS");
    pct(b.ability_power_pct, "AP");
    for p in &it.passives {
        if let Some((name, _)) = itemtext::passive(p) {
            parts.push(name.to_string());
        }
    }
    if let Some((name, _)) = itemtext::active(&it.active) {
        parts.push(format!("Active: {name}"));
    }
    parts.join(", ")
}

/// An item's tooltip lines, each with what it is (a stat's key, "passive" or "active") so the
/// client colors them by stat.
fn item_lines(it: &items::Item) -> VarArray {
    let mut out = VarArray::new();
    for l in itemtext::lines(it) {
        let mut d = VarDictionary::new();
        d.set("text", l.text.as_str());
        d.set("kind", l.kind);
        out.push(&d.to_variant());
    }
    out
}

/// The ability in a champion's `slot` as its state has it: R may hold somebody else's (25).
fn own_ability(s: &mftr_sim::UnitState, champ: ChampionId, slot: u8) -> Option<mftr_sim::ability::Ability> {
    match s.kit.stolen {
        Some(from) if slot == 3 => from.ability(3).map(mftr_sim::bonds::stolen),
        _ => champ.ability(slot),
    }
}

/// A monster kind's key for the client ("warden", "hound_alpha", …).
fn monster_key(m: mftr_sim::jungle::MonsterKind) -> &'static str {
    m.key()
}

impl MatchClient {
    /// The HUD's state of our kit (25): `stages: [Q W E R: 0, or the recast stage open]`,
    /// `stage_opens`/`stage_left: [seconds]`, `beats: [{ from, to } seconds from now, or {}]`,
    /// `heat`, `heat_max`, `heat_left`, `hot`, `stealth`, `dark`, `guard`, `form` (seconds left),
    /// `form_len`, `bank`, `stored`, `flying`, `riding` (seconds), `stolen` (the ultimate's name),
    /// `loot` (its champion), `loaded` (seconds it can still be cast), `lent` (it was cast),
    /// `rings` on us, `doomed` (seconds).
    fn own_kit(&self, d: &mut VarDictionary, s: &mftr_sim::UnitState, champ: ChampionId, t: mftr_sim::SimTime) {
        let k = &s.kit;
        let left = |until: mftr_sim::SimTime| if until > t { until.secs_since(t) } else { 0.0 };
        let (mut stages, mut opens, mut lefts, mut beats) =
            (VarArray::new(), VarArray::new(), VarArray::new(), VarArray::new());
        for i in 0..4usize {
            let open = k.stages[i] > 0 && k.stage_until[i] >= t;
            stages.push(&(if open { k.stages[i] as i64 } else { 0 }).to_variant());
            opens.push(&(if open { left(k.stage_from[i]) } else { 0.0 }).to_variant());
            lefts.push(&(if open { left(k.stage_until[i]) } else { 0.0 }).to_variant());
            let mut b = VarDictionary::new();
            if open
                && let Some(a) = own_ability(s, champ, i as u8)
                && a.recast.has_beat()
            {
                let last = k.stage_from[i].0.saturating_sub(a.recast.gap.0);
                let at = |d: mftr_sim::SimDuration| (last + d.0) as f32 / 1920.0 - t.0 as f32 / 1920.0;
                b.set("from", at(a.recast.beat_from));
                b.set("to", at(a.recast.beat_to));
            }
            beats.push(&b.to_variant());
        }
        d.set("stages", &stages);
        d.set("stage_opens", &opens);
        d.set("stage_left", &lefts);
        d.set("beats", &beats);
        let passive = champ.def().passive;
        let max = if let items::Passive::Furnace { stacks, .. } = passive { stacks } else { 0 };
        d.set("heat", if k.heat_until > t { k.heat as i64 } else { 0 });
        d.set("heat_max", max as i64);
        d.set("heat_left", left(k.heat_until));
        d.set("hot", k.empowers(passive, t));
        for (name, until) in [
            ("stealth", k.stealth_until),
            ("dark", k.dark_until),
            ("guard", k.guard_until),
            ("form", k.form_until),
            ("flying", k.flying_until),
            ("riding", k.ride_until),
            ("doomed", k.doom_until),
            ("brace", k.brace_until),
        ] {
            d.set(name, left(until));
        }
        d.set("held", k.held);
        d.set("passive_name", champ.def().about.passive);
        let form = (0..4).filter_map(|i| own_ability(s, champ, i));
        let form = form
            .filter(|a| {
                matches!(a.effect, mftr_sim::ability::Effect::Form(_))
                    || a.riders.iter().any(|r| matches!(r, mftr_sim::ability::Rider::Form(_)))
            })
            .map(|a| abilityinfo::form_name(a.name))
            .next();
        d.set("form_name", form.unwrap_or("Form"));
        d.set("formed", k.formed(t));
        d.set("form_len", k.form.duration.0 as f32 / 1920.0);
        d.set("bank", k.bank);
        d.set("stored", k.stored);
        let stolen = k.stolen.filter(|_| k.stolen_until > t).and_then(|c| c.ability(3));
        d.set("stolen", stolen.map_or("", |a| a.name));
        // Whose it is; `lent` once it was cast, and how long it can still be.
        let lent = k.spent && k.stolen.is_some();
        d.set("loot", k.stolen.filter(|_| k.stolen_until > t).map_or("", |c| c.def().name));
        d.set("lent", lent);
        d.set("loaded", if k.loaded(t) { left(k.stolen_until) } else { 0.0 });
        let strings = (0..4u8)
            .find(|i| champ.ability(*i).is_some_and(|a| matches!(a.effect, mftr_sim::ability::Effect::Strings(_))));
        d.set("needs_puppets", strings.map_or(-1, |i| i as i64));
        d.set("light", s.progress.light as i64);
        d.set("rings", if k.rings_until > t { k.rings as i64 } else { 0 });
    }
}

/// The icon kind of an ability (the HUD's glyphs): what its effect does.
pub(crate) fn icon_kind(a: &mftr_sim::ability::Ability) -> &'static str {
    use mftr_sim::ability::Effect;
    match a.effect {
        Effect::Line(_) | Effect::Beam(_) => "line",
        Effect::Area(r) if r.range == 0.0 => "nova",
        Effect::Area(_) => "area",
        Effect::Lunge(_) => "lunge",
        Effect::Dash(_) => "dash",
        Effect::Blink(_) => "blink",
        Effect::Shield(_) => "barrier",
        Effect::Claim(_) => "claim",
        Effect::Support(s) if s.shield > 0.0 => "shield_ally",
        Effect::Support(_) => "heal",
        Effect::Guard(_) => "guard",
        Effect::Form(_) => "form",
        Effect::Effigy(_) => "effigy",
        Effect::Trade(_) => "trade",
        Effect::Strings(_) => "strings",
        Effect::Ride(_) => "ride",
        Effect::Call(_) => "call",
        Effect::Throw(_) => "throw",
        Effect::Steal(_) => "steal",
        Effect::Haul(_) => "haul",
        Effect::Release => "nova",
        Effect::Strike(_) => "strike",
        Effect::Raise(_) => "wall",
        Effect::Passage(_) => "tunnel",
        Effect::Mirror(_) => "mirror",
        Effect::Mist(_) => "mist",
        Effect::Brace(_) => "guard",
        Effect::Moor(_) => "moor",
        Effect::HaulIn(_) => "haul_in",
        Effect::Hold(_) => "hold",
        Effect::Tide(_) | Effect::Turn(_) => "tide",
    }
}

/// A strike's shape on the ground (`strikes`).
fn strike_shape(d: &mut VarDictionary, s: mftr_sim::strike::Shape) {
    use mftr_sim::strike::Shape;
    match s {
        Shape::Rect { from, to, half_width } => {
            d.set("shape", "rect");
            d.set("from", from);
            d.set("to", to);
            d.set("half_width", half_width);
        }
        Shape::Cone { radius, angle } => {
            d.set("shape", "cone");
            d.set("radius", radius);
            d.set("angle", angle.to_radians());
        }
        Shape::Arc { from, radius, angle } => {
            d.set("shape", "arc");
            d.set("from", from);
            d.set("radius", radius);
            d.set("angle", angle.to_radians());
        }
        Shape::Circle { ahead, radius } => {
            d.set("shape", "circle");
            d.set("ahead", ahead);
            d.set("radius", radius);
        }
    }
}

/// A summon kind's key for the client.
fn summon_key(k: mftr_sim::kit::SummonKind) -> &'static str {
    use mftr_sim::kit::SummonKind as K;
    match k {
        K::Effigy => "effigy",
        K::Bones => "bones",
        K::Puppet => "puppet",
        K::Risen => "risen",
        K::Soul => "soul",
        K::Mote => "mote",
    }
}

/// An augment for the client: `{ id, name, tier, text, glyph }`, the glyph naming its icon (its
/// mechanic, or for a stat augment its main stat).
/// A ping kind's key for GDScript (icons, colors, sounds).
fn ping_key(k: mftr_sim::ping::PingKind) -> &'static str {
    use mftr_sim::ping::PingKind as P;
    match k {
        P::Alert => "alert",
        P::Danger => "danger",
        P::OnMyWay => "on_my_way",
        P::Assist => "assist",
        P::Missing => "missing",
        P::Attack => "attack",
        P::Defend => "defend",
        P::Group => "group",
    }
}

fn ping_from_key(key: &str) -> Option<mftr_sim::ping::PingKind> {
    mftr_sim::ping::PingKind::ALL.into_iter().find(|k| ping_key(*k) == key)
}

/// An inspected unit's effect, worded: `(key, name, text, mood)`.
fn effect_text(e: &mftr_net::msg::InfoEffect) -> (&'static str, String, String, &'static str) {
    use mftr_net::msg::InfoEffectKind as K;
    let v = e.value;
    match e.kind {
        K::Stunned => ("stunned", "Stunned".into(), "Can't move, attack or cast.".into(), "bad"),
        K::Rooted => ("rooted", "Rooted".into(), "Can't move; can still attack and cast.".into(), "bad"),
        K::Slowed => ("slowed", "Slowed".into(), format!("Moving {v}% slower."), "bad"),
        K::Shield => ("shield", "Shield".into(), format!("Absorbs the next {v} damage."), "good"),
        K::Potion => ("potion", "Potion".into(), format!("Restoring {v} health a second."), "good"),
        K::Recalling => {
            ("recall", "Recalling".into(), "Channeling home: moving or taking damage cancels it.".into(), "")
        }
        K::Spellblade => {
            ("spellblade", "Spellblade".into(), "The next basic attack deals bonus damage.".into(), "good")
        }
        K::Insight => (
            "insight",
            "Insight".into(),
            format!("The Azure Warden's buff: +{} ability haste.", mftr_sim::jungle::INSIGHT_HASTE as i32),
            "good",
        ),
        K::Cinder => (
            "cinder",
            "Cinder".into(),
            format!(
                "The Ember Brute's buff: basic attacks burn for true damage and slow by {}%.",
                mftr_sim::jungle::CINDER_SLOW
            ),
            "good",
        ),
        K::Protected => (
            "protected",
            "Protected".into(),
            "Can't be damaged while the structure before it in its lane stands.".into(),
            "",
        ),
        K::Plates => (
            "plates",
            format!("Plating ×{v}"),
            format!("Each plate broken pays {} gold. They fall off at 14:00.", mftr_sim::lane::PLATE_GOLD as i32),
            "",
        ),
        K::ChampionDamage if v < 100 => (
            "backdoor",
            "Backdoor protection".into(),
            format!("No enemy minions near: takes only {v}% of champions' damage."),
            "good",
        ),
        K::ChampionDamage => {
            ("exposed", "Weathered".into(), format!("Late in the match, takes {v}% of champions' damage."), "bad")
        }
        K::Stacks => ("stacks", format!("Spellhunger ×{v}"), format!("+{v} ability power from stacks."), "good"),
        K::Dead => ("dead", "Dead".into(), "Respawns when the timer runs out.".into(), "bad"),
        K::ModeDealt => (
            "mode_dealt",
            "One lane".into(),
            format!("In this mode this champion's attacks and abilities deal {v}% damage, except to minions."),
            if v < 100 { "bad" } else { "good" },
        ),
        K::ModeTaken => (
            "mode_taken",
            "One lane".into(),
            format!("In this mode this champion takes {v}% damage from champions' attacks and abilities."),
            if v > 100 { "bad" } else { "good" },
        ),
        K::Boss => ("boss", "Horde boss".into(), "This wave's boss: defeat it to clear the wave.".into(), ""),
    }
}

fn augment_card(id: u8) -> VarDictionary {
    let mut c = VarDictionary::new();
    if let Some(a) = augments::augment(id) {
        c.set("id", id as i64);
        c.set("name", a.name);
        c.set("tier", a.tier.name());
        c.set("text", a.text);
        c.set("glyph", augment_glyph(a));
    }
    c
}

fn augment_glyph(a: &augments::Augment) -> &'static str {
    use augments::Effect;
    match a.effect {
        Effect::None => {
            // The stat it gives most of, roughly normalized.
            let b = &a.bonus;
            let weights = [
                (b.health / 10.0 + b.health_pct * 100.0, "hp"),
                (b.attack_damage + b.attack_damage_pct * 100.0, "ad"),
                (b.ability_power / 1.6 + b.ability_power_pct * 60.0, "ap"),
                (b.armor * 1.2 + b.resist_pct * 60.0, "armor"),
                (b.magic_resist * 1.2, "mr"),
                (b.attack_speed * 200.0, "as"),
                (b.ability_haste * 2.0, "haste"),
                (b.move_speed + b.move_speed_pct * 300.0, "ms"),
            ];
            weights.iter().fold((0.0, "ad"), |best, w| if w.0 > best.0 { *w } else { best }).1
        }
        Effect::AdToAp(_) | Effect::ApToAd(_) => "convert",
        Effect::Multishot => "multishot",
        Effect::Echo => "echo",
        Effect::Wide => "wide",
        Effect::Titan => "titan",
        Effect::Pebble => "pebble",
        Effect::Unstable => "unstable",
        Effect::Executioner => "execute",
        Effect::FirstStrike => "first_strike",
        Effect::LastStand => "last_stand",
        Effect::Spellcrit => "spellcrit",
        Effect::Spellhunger => "hunger",
        Effect::SpellVamp => "vamp",
        Effect::Thorns => "thorns",
        Effect::Spellblade => "spellblade",
        Effect::Reset => "reset",
        Effect::AnvilLuck => "anvil",
        Effect::ChampionOfChaos => "chaos",
        Effect::Fundamentals => "fundamentals",
        Effect::CloseQuarters => "close",
        Effect::Sharpshooter => "sharpshooter",
        Effect::Spell(_) => "spell",
    }
}

/// A Stat Anvil's bonus as text: "+10 attack damage", "+6% move speed".
fn anvil_text(stat: mftr_sim::anvils::Stat, units: u16) -> String {
    use mftr_sim::anvils::Stat;
    let b = stat.bonus(units);
    let v = match stat {
        Stat::AttackDamage => b.attack_damage,
        Stat::AbilityPower => b.ability_power,
        Stat::Health => b.health,
        Stat::Armor => b.armor,
        Stat::MagicResist => b.magic_resist,
        Stat::AttackSpeed => b.attack_speed * 100.0,
        Stat::AbilityHaste => b.ability_haste,
        Stat::MoveSpeed => b.move_speed_pct * 100.0,
    };
    let pct = matches!(stat, Stat::AttackSpeed | Stat::MoveSpeed);
    format!("+{}{} {}", (v * 10.0).round() / 10.0, if pct { "%" } else { "" }, stat.name())
}
