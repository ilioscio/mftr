//! `mftr-client`: the engine-independent client runtime.
//!
//! Implements the own-champion prediction loop of `docs/design/03a-netcode-time-and-prediction.md`:
//! - commands are stamped on the **input timeline** (`T_input`) with sub-tick precision,
//! - the own champion is predicted with the same `mftr-sim` code the server runs,
//! - authoritative snapshots are compared bit-exactly and mismatches are re-simulated,
//! - the input margin is steered by the server's arrival-lead reports,
//! - nearby units become **collision proxies**, extrapolated to the input timeline, so minion
//!   block is predicted (03a §5),
//! - remote units are interpolated on `T_interp`; minions near the own champion are drawn
//!   blended toward `T_input` (the "minion bubble"),
//! - combat (slice 4): own casts, attacks, dashes, blinks and shields are predicted; damage,
//!   CC and deaths come from the server and are reconciled like any other state change.
//!
//! Time is passed in explicitly (`now`, local seconds), so the same code runs under the Godot
//! client, the UDP bot, and the virtual-time Netcode Lab.

use mftr_net::PROTOCOL_VERSION;
use mftr_net::clock::ClockSync;
use mftr_net::content::ContentId;
use mftr_net::delta;
use mftr_net::msg::{self, ClientMessage, CommandReport, RemoteUnit, ServerMessage, Snapshot};
use mftr_net::packet::{PacketHeader, ReceiveTracker, SendTracker, seq_greater};
use mftr_sim::ability::DamageKind;
use mftr_sim::terrain::{Fixture, FixtureKind};
use mftr_sim::time::tick_at;
use mftr_sim::world::{AimPiece, Tie, TieKind};
use mftr_sim::{
    ChampionId, Command, CommandKind, Order, PlayerId, QPoint, SUBTICKS, SimEvent, SimTime, TICK_DT_F64, Team, Tick,
    Unit, UnitId, UnitKind, UnitState, Vec2, World,
};
use std::collections::{BTreeMap, VecDeque};

pub mod blind;
pub mod cliffs;
pub mod effects;
pub mod ground;
pub mod lan;
pub mod localserver;
pub mod materials;
pub mod missiles;
pub mod recap;
pub mod selfupdate;
pub mod shade;
pub mod update;
use effects::EffectBook;
pub use effects::{AreaRender, BoltRender};
use missiles::MissileBook;
pub use missiles::{DodgeStats, MissileRender, OwnMissileDisplay, Side, Threat};

/// Packets past the welcome after which none from before it can still arrive (the receive
/// window tracks 32 behind the newest).
const STALE_WINDOW: u32 = 64;
/// Units farther than this from the own champion can't block it within a prediction horizon.
const PROXY_RANGE: f32 = 600.0;
/// Attack targets and attack-move candidates: every visible unit this close is a proxy, so
/// chasing and target acquisition are predicted too.
const TARGET_PROXY_RANGE: f32 = 1500.0;
/// Reconstructed snapshots kept as possible delta baselines (~2 s).
const RECONSTRUCTED_RING: usize = 64;
/// Interpolation never smears a jump this large in one snapshot interval (a blink): it steps.
const TELEPORT_DISTANCE: f32 = 150.0;
/// Minion bubble: fully on `T_input` inside the inner radius, fully on `T_interp` outside the outer.
const BUBBLE_INNER: f32 = 400.0;
const BUBBLE_OUTER: f32 = 900.0;

/// What we know about another unit: interpolation samples plus its latest replicated state.
struct RemoteTrack {
    samples: VecDeque<(Tick, Vec2)>,
    latest: RemoteUnit,
    latest_tick: Tick,
    /// Something moved it when it came into view, and still does.
    came_moving: bool,
}

impl RemoteTrack {
    /// Position at `at` (fractional ticks), extrapolated from the latest snapshot along the
    /// replicated heading at constant speed, stopping at the waypoint. Never before the snapshot.
    /// Best estimate of the unit's position at `at` (fractional ticks): interpolated from
    /// snapshots where we have them, extrapolated beyond the newest.
    fn pos_at(&self, at: f64) -> Vec2 {
        if at <= self.latest_tick.0 as f64 {
            interpolate(&self.samples, at).unwrap_or(self.latest.pos.to_vec2())
        } else {
            self.extrapolate(at)
        }
    }

    /// Gameplay (hitbox) radius (01 §4).
    fn gameplay_radius(&self) -> f32 {
        self.latest.gameplay_radius as f32
    }

    /// Can be hit by skillshots, as the server decides it (no structures, relics or rigs).
    fn takes_skillshots(&self) -> bool {
        !self.latest.kind.is_structure()
    }

    fn extrapolate(&self, at: f64) -> Vec2 {
        let p = self.latest.pos.to_vec2();
        let Some(target) = self.latest.target.map(QPoint::to_vec2) else { return p };
        let elapsed = (at - self.latest_tick.0 as f64).max(0.0);
        let dist = (self.latest.speed as f64 * elapsed * TICK_DT_F64) as f32;
        let to = target - p;
        let len = to.length();
        if len <= 0.0 || dist >= len { target } else { p + to * (dist / len) }
    }

    fn proxy(&self, at: f64, collide: bool) -> Unit {
        // Static during the predicted tick: the server resolves movers (and judges attack range)
        // against start-of-tick positions, which is exactly what this is.
        let pos = self.extrapolate(at);
        let collision = if collide { self.latest.collision_radius as f32 } else { 0.0 };
        let stats = mftr_sim::champion::Stats { max_health: 1.0, ..mftr_sim::champion::Stats::NONE };
        let radii = (collision, self.gameplay_radius());
        let mut u = Unit::new(self.latest.id, self.latest.kind, self.latest.team, pos, radii, stats);
        u.protected = self.latest.protected;
        // Enough for prediction to trade places with our effigies and walk through them.
        u.summon = self.latest.summon.map(|(kind, owner)| mftr_sim::kit::Summon::proxy(kind, owner));
        u
    }
}

/// How long a landed blow is remembered: longer than any follow-through, shorter than four swings
/// (when their count, which goes to four, comes round again).
const BLOW_KNOWN_FOR: mftr_sim::SimDuration = mftr_sim::SimDuration::from_millis(1200);

/// When the latest basic attack in a run of a unit's states (each with its time, oldest first) came
/// to the blow, and at whom; `None` while it's still being wound up, or if it was stopped.
fn blow_landed<'a>(states: impl DoubleEndedIterator<Item = (SimTime, &'a UnitState)>) -> Option<(SimTime, UnitId)> {
    let mut after: Option<(SimTime, &UnitState)> = None;
    for (at, s) in states.rev() {
        if let Some(w) = s.attack {
            let (end, next) = after?;
            let ran_out = w.fire_at <= end && next.attack_ready_at == s.attack_ready_at;
            return (ran_out && next.stunned_until <= w.fire_at && next.alive()).then_some((w.fire_at, w.target));
        }
        after = Some((at, s));
    }
    None
}

/// A remote unit as the client should draw it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RemoteRender {
    pub id: UnitId,
    pub kind: UnitKind,
    pub team: Team,
    pub collision_radius: f32,
    pub pos: Vec2,
    /// Cast windup in progress: `(progress 0..1, aim direction)`. Enemy windups are shown on
    /// `T_input` so they line up with their missiles (03a §7).
    pub windup: Option<(f32, Vec2)>,
    /// The ability slot of that windup (picks the cast animation).
    pub windup_slot: u8,
    /// As which of its variants (`ability::variant`).
    pub windup_variant: u8,
    pub champion: Option<ChampionId>,
    /// A minion's kind (which model to draw).
    pub minion: Option<mftr_sim::MinionKind>,
    /// A jungle monster's kind.
    pub monster: Option<mftr_sim::jungle::MonsterKind>,
    /// A ward's kind.
    pub ward: Option<mftr_sim::wards::WardKind>,
    /// Held augments (indicators above the health bar).
    pub augments: [u8; mftr_sim::augments::SLOTS],
    pub gameplay_radius: f32,
    /// Confirmed health (03a §7: never predicted for others).
    pub health: f32,
    pub max_health: f32,
    pub shield: f32,
    pub level: u8,
    pub attacking: bool,
    pub stunned: bool,
    pub rooted: bool,
    pub dashing: bool,
    /// Dashing by an ability of its own, not thrown, dragged or carried (`dash_moves`): when that
    /// dash ends, which also tells one from the next (0: it began out of our sight).
    pub own_dash: Option<SimTime>,
    /// Hauling itself in to its planted anchor: its own doing, but no dash, and not told as one.
    pub hauling: bool,
    pub slowed: bool,
    /// Item effects (18): in stasis, under Wounds, burning.
    pub encased: bool,
    pub wounded: bool,
    pub burning: bool,
    /// Hidden in its veil from the enemy (an ally we still see).
    pub veiled: bool,
    /// What its kit shows (25), and what a summoned unit is and whose.
    pub kit: mftr_net::msg::KitView,
    pub summon: Option<(mftr_sim::kit::SummonKind, UnitId)>,
    /// A structure that can't be hurt yet.
    pub protected: bool,
    /// A champion channeling a recall.
    pub recalling: bool,
    /// A turret's plates left.
    pub plates: u8,
    /// Facing in radians, counter-clockwise from +x (10 bits on the wire, 10 §3).
    pub facing: f32,
    /// Basic attacks started, modulo 4: which attack animation to play.
    pub attack_variant: u8,
    /// In an ability's follow-through (10 §4.1).
    pub recovering: bool,
    /// Its latest basic attack came to the blow (it wasn't stopped before).
    pub landed: bool,
}

/// A confirmed damage instance, for floating numbers and the combat log.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CombatText {
    pub target: UnitId,
    pub source: UnitId,
    /// Which attack, ability or effect (damage only).
    pub origin: mftr_sim::world::DamageOrigin,
    pub kind: DamageKind,
    pub amount: f32,
    pub absorbed: f32,
    /// A heal (relic) rather than damage.
    pub heal: bool,
    /// A critical strike (18 §3.1).
    pub crit: bool,
}

/// Kills and respawns of units this client knows about.
/// A fixture as drawn (`GameClient::fixtures_render`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FixtureRender {
    pub fixture: Fixture,
    /// A tide that was turned: the one that runs the other way is on its way.
    pub slack: bool,
    /// The same for our prediction of it and for the server's.
    pub key: u32,
    pub ours: bool,
    pub own: bool,
    /// Seconds until it stands (negative: it does), and until it's gone.
    pub until_up: f32,
    pub left: f32,
}

/// A thread as drawn (`GameClient::ties_render`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TieRender {
    pub tie: Tie,
    /// Our side's.
    pub ours: bool,
    /// One of its ends is on our own champion.
    pub on_us: bool,
    /// Seconds until a knot's threads run out (negative: they have), and until it's over.
    pub until_up: f32,
    pub left: f32,
    /// Seconds until it's hauled.
    pub haul_in: Option<f32>,
}

/// A strike on its way (`strikes_render`): where it will land.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StrikeRender {
    pub unit: UnitId,
    pub slot: u8,
    pub variant: u8,
    pub side: missiles::Side,
    pub at: Vec2,
    pub dir: Vec2,
    pub shape: mftr_sim::strike::Shape,
    /// The part that hits hardest.
    pub sweet: Option<mftr_sim::strike::Shape>,
    /// 0 when it begins to 1 when it lands.
    pub progress: f32,
    pub hard_cc: bool,
}

#[derive(Clone, Copy, Debug)]
struct Known {
    f: Fixture,
    predicted: Option<Tick>,
    key: u32,
}

/// Whether a predicted fixture is the one the server speaks of.
fn same_fixture(a: &Fixture, b: &Fixture) -> bool {
    a.owner == b.owner && a.cast_seq == b.cast_seq && a.slot == b.slot && a.a.distance(b.a) < 30.0
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Notice {
    /// A thread is gone: snapped, or just over.
    Untied {
        id: u32,
        snapped: bool,
    },
    Died {
        unit: UnitId,
        killer: UnitId,
    },
    Respawned {
        unit: UnitId,
    },
    /// A blink: own ones from prediction (at once), others' when the server reports them.
    Blinked {
        unit: UnitId,
        from: Vec2,
        to: Vec2,
    },
    /// A Base fell (a new match starts shortly).
    MatchEnded {
        winner: Team,
    },
    HordeWon,
    /// A kit's unit is gone (an effigy bursts, a puppet falls apart).
    Faded {
        unit: UnitId,
        kind: mftr_sim::kit::SummonKind,
    },
    /// A guard took an ability whole.
    Blocked {
        unit: UnitId,
    },
    /// Held ground kept somebody where they stand: a dash or blink of their `own` that didn't
    /// start (ours from prediction, at the press), or a push or pull. `by`: whose ground.
    Held {
        unit: UnitId,
        by: UnitId,
        own: bool,
    },
    /// Somebody was knocked into a wall.
    Slammed {
        unit: UnitId,
        by: UnitId,
        pos: Vec2,
    },
    /// We traded places with an effigy, or an ally did.
    Traded {
        unit: UnitId,
        with: UnitId,
    },
    /// Gold and experience the own champion earned.
    Reward {
        gold: f32,
        xp: u32,
    },
    /// A teammate (or a bot) pinged (17 §8).
    Ping(mftr_sim::ping::Ping),
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

const HISTORY_TICKS: usize = 128;
/// Target for the 1st-percentile arrival lead (03a §10.2).
const TARGET_MIN_LEAD: f64 = 0.002;
const LEAD_WINDOW: usize = 128;
/// Margin changes are applied by time dilation: the input timeline runs at most 10% fast
/// while growing the margin (after late commands) and 1% slow while shrinking it.
const MARGIN_GROW_PER_S: f64 = 0.10;
const MARGIN_SHRINK_PER_S: f64 = 0.01;
/// Regular send interval, and the fast re-send cadence for young unacknowledged commands
/// (so a single lost packet doesn't delay a click by a whole send interval).
const SEND_INTERVAL: f64 = 1.0 / 30.0;
const RESEND_INTERVAL: f64 = 0.010;
const RESEND_WINDOW: f64 = 0.150;
const MARGIN_MIN: f64 = 0.002;
const MARGIN_MAX: f64 = 0.250;
/// Visual correction smoothing half-life (03a §4.2).
const CORRECTION_HALF_LIFE: f64 = 0.050;
const CORRECTION_ABSORB: f32 = 2.0;
const CORRECTION_SNAP: f32 = 100.0;

#[derive(Clone, Debug, Default)]
pub struct ClientStats {
    /// Magnitude (u) of every server-driven change to the displayed own position: state
    /// mismatches and late-applied commands (before visual smoothing).
    pub corrections: Vec<f32>,
    pub reconciliations: u64,
    /// Snapshots whose own state differed bit-wise from the prediction.
    pub mismatches: u64,
    pub commands_issued: u64,
    pub commands_late: u64,
    pub leads_us: Vec<i32>,
    pub bytes_up: u64,
    pub bytes_down: u64,
    pub packets_up: u64,
    pub packets_down: u64,
    pub decode_errors: u64,
    pub hard_resets: u64,
    /// Combat: damage dealt by / taken by the own champion, kills and deaths (confirmed).
    pub damage_dealt: f64,
    pub damage_taken: f64,
    /// Champion kills (`minion_kills` counts the rest).
    pub kills: u64,
    pub minion_kills: u64,
    pub deaths: u64,
    /// Matches this client's team won and lost (lane maps).
    pub matches_won: u64,
    pub matches_lost: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Connecting,
    /// The server offered its queues (13 §1): pick one with `choose_queue`.
    Queues,
    /// In champion select (keep sending Hello as a keepalive until the Welcome).
    Lobby,
    /// Welcomed onto a custom map: downloading its text (12 §4) before joining.
    Map,
    /// Welcomed, waiting for the first snapshot that carries our own unit.
    Joining,
    Playing,
}

/// Fetching a server's champion files (CR1d): each file's content id (D83) and length in wire
/// order, the texts fetched so far, and the bytes of the one being fetched.
#[derive(Clone, Debug, Default)]
struct RosterFetch {
    files: Vec<(ContentId, u32)>,
    /// Check the files against the price budget (a host may lift it for players' own, D83).
    budget: bool,
    texts: Vec<String>,
    have: Vec<u8>,
}

/// The champion file a player brings, as champion select shows it (D83).
#[derive(Clone, Debug, PartialEq)]
pub struct BringStatus {
    /// The server takes players' champions.
    pub allowed: bool,
    /// How much of the file the server has, 0 to 1.
    pub have: f32,
    /// It checked the file and took it.
    pub taken: bool,
    /// Why it refused the file (empty: it didn't).
    pub refusal: String,
}

/// Champion files this client knows (CR2): from a server's roster, or loaded from disk (the
/// creator, `--champion-file`), by champion name in lowercase. The model is forged from a
/// file's looks (`mftr-forge`).
static FILES: std::sync::Mutex<BTreeMap<String, String>> = std::sync::Mutex::new(BTreeMap::new());

/// Check and register a champion file, and remember its text: the champion's id.
pub fn load_champion_file(text: &str) -> Result<ChampionId, String> {
    load_champion_file_with(text, true)
}

/// [`load_champion_file`], with the price budget or without it (a host lifted it, D83).
pub fn load_champion_file_with(text: &str, budget: bool) -> Result<ChampionId, String> {
    let id = mftr_sim::limits::load_champion_file_with(text, budget)?;
    FILES.lock().unwrap_or_else(|e| e.into_inner()).insert(id.def().name.to_lowercase(), text.to_string());
    Ok(id)
}

/// The champion file of the champion named `name` (any case), if this client has one.
pub fn champion_file(name: &str) -> Option<String> {
    FILES.lock().unwrap_or_else(|e| e.into_inner()).get(&name.to_lowercase()).cloned()
}

/// Champion files fetched before, by content id (D83): a client that joins the same server again
/// (or another with the same champions) doesn't fetch them twice. The id is BLAKE2s-256 of the
/// text, so one server can't plant a file here under another's id.
static FETCHED: std::sync::Mutex<BTreeMap<ContentId, String>> = std::sync::Mutex::new(BTreeMap::new());

pub struct ClientSession {
    phase: Phase,
    player: PlayerId,
    unit: UnitId,
    team: Team,
    champion: ChampionId,
    home: Vec2,
    rules: mftr_sim::world::Rules,
    /// Requested in the hello (the server picks when `None`).
    champion_request: Option<ChampionId>,
    /// A champion asked for by name that isn't known yet: a server's custom one (`Grumble`),
    /// resolved once its file has been fetched with the roster (CR1d).
    champion_name: Option<String>,
    /// Token to resume a dropped session with (0 = none), and the one from our Welcome.
    resume: u64,
    token: u64,
    /// Ask to watch, and whether we are watching.
    spectate: bool,
    spectator: bool,
    /// The match is paused (13 §9): no orders are taken.
    held: bool,
    /// The server's queues (13 §1), the one picked, and why the server last turned us away.
    queues: Vec<msg::QueueInfo>,
    queue: Option<u8>,
    rejected: Option<msg::RejectReason>,
    lobby: Option<msg::LobbyState>,
    /// What the server runs (from the welcome).
    mode: msg::GameMode,
    /// The welcome's packet sequence: champion select sent after it means the match is over.
    welcome_seq: u16,
    /// Packets accepted since the welcome (saturating). Sequences are 16 bits, so after a long
    /// match "sent after the welcome" can't be read from them; but the receive window drops
    /// anything more than 32 behind the newest, so once this passes `STALE_WINDOW` no packet
    /// from before the welcome can arrive at all.
    since_welcome: u32,
    /// The map from the welcome: prediction runs with the same walls and pathing as the server.
    map: std::sync::Arc<mftr_sim::map::Map>,
    /// A custom map being downloaded: its hash, its length, the bytes so far.
    map_download: Option<(ContentId, u32, Vec<u8>)>,
    /// The server's custom champions (CR1d): the roster loaded (its hash, 0 = none), the one
    /// being fetched, and why the last one couldn't be loaded.
    roster: u64,
    roster_fetch: Option<RosterFetch>,
    roster_error: Option<String>,
    /// The match's custom roster loaded (or being fetched): the server's own files first
    /// (`host_files` of them), then those its players brought (D83).
    roster_files: Vec<(ContentId, u32)>,
    host_files: usize,
    /// The champion file this player brings to champion select (D83), and its content id.
    bring: Option<(ContentId, std::sync::Arc<str>)>,
    /// Predicted world containing only our own unit.
    world: World,
    /// Predicted own state at the end of each tick.
    history: VecDeque<(Tick, UnitState)>,
    /// Recent commands (unconfirmed, or still needed for redundancy).
    commands: VecDeque<Command>,
    next_seq: u32,
    acked_seq: u32,
    seen_reports: BTreeMap<u32, (Tick, mftr_sim::SubTick)>,
    last_snapshot_tick: Option<Tick>,
    last_stamp: f64,
    clock: ClockSync,
    margin: f64,
    margin_target: f64,
    /// Test knob: force the input margin (fault injection in the Netcode Lab).
    margin_override: Option<f64>,
    leads: VecDeque<f64>,
    last_send: Option<f64>,
    last_command_at: Option<f64>,
    unsent_command: bool,
    remote: BTreeMap<UnitId, RemoteTrack>,
    collision_proxies: bool,
    /// Minions near the own champion drawn blended toward `T_input` (03a §5; A/B in M1).
    minion_bubble: bool,
    render_offset: Vec2,
    last_update: Option<f64>,
    send: SendTracker,
    recv: ReceiveTracker,
    pub stats: ClientStats,
    book: MissileBook,
    last_event_seq: u32,
    /// Other units as reconstructed at recent snapshot ticks (delta baselines, 03b §6).
    reconstructed: VecDeque<(Tick, BTreeMap<UnitId, RemoteUnit>)>,
    /// Newest of those, reported to the server in every input packet.
    snapshot_ack: Tick,
    /// Remote cast windups from `CastStarted` events: `(start, fire, aim)`.
    remote_casts: BTreeMap<UnitId, (SimTime, SimTime, Vec2, u8, u8)>,
    /// The latest basic attack each unit was told to have landed or let go: which of its swings
    /// (`attack_variant`), and when.
    blows: BTreeMap<UnitId, (u8, SimTime)>,
    effects: EffectBook,
    combat_text: Vec<CombatText>,
    /// Hits and crowd control on the own champion, and the recap of its latest death.
    damage_log: recap::DamageLog,
    last_recap: Option<recap::DeathRecap>,
    /// The own champion's crowd control as last seen: stunned, rooted and slowed until.
    own_cc: (SimTime, SimTime, SimTime),
    /// The latest scoreboard (the match clock and the Tab breakdown).
    scoreboard: Option<msg::Scoreboard>,
    horde: Option<msg::HordeStatus>,
    /// The latest answer about the unit the inspect window shows (01 §13).
    inspected: Option<msg::UnitInfo>,
    /// Casts with no windup (supports, shields, blinks) since the last take: `(unit, slot)`.
    /// Their animation can only start on the confirmed event (A6).
    /// The last of each: when the dash it is ends, if it is one.
    instant_casts: Vec<(UnitId, u8, u8, Option<SimTime>)>,
    /// Each unit's last movement of the dash kind: when it began and ends, and whether it's a dash
    /// the unit cast. A dash and its cast begin at the same instant (the cast is told second); a
    /// pull, a push or a ride begins at nobody's cast, and a step into a blow isn't told at all.
    dash_moves: BTreeMap<UnitId, (SimTime, SimTime, bool)>,
    /// Whose ultimate each unit casts, or cast last, instead of its own (25, Stolen Fire): what
    /// it does and leaves in the world looks and sounds like theirs.
    lenders: BTreeMap<UnitId, ChampionId>,
    /// Item actives used since the last take: `(unit, item, point)` (18 §4), confirmed.
    item_uses: Vec<(UnitId, u8, Vec2)>,
    /// Veils (Shade's clouds) on the ground: `(owner, team, center, radius, from, until)`, in
    /// ticks.
    veils: Vec<(UnitId, Team, Vec2, f32, f64, f64)>,
    notices: Vec<Notice>,
    /// Walls, tunnels and mirrors (25 §4.1), with the tick we predicted them at if the server
    /// hasn't spoken of them yet.
    fixtures: Vec<Known>,
    /// Threads the server has told of (`world::tie`).
    ties: BTreeMap<u32, Tie>,
    /// The earliest start among fixtures the last snapshot told of.
    fixtures_since: Option<SimTime>,
    /// How many of them stood at the last update.
    standing: usize,
    /// Latest own blink already announced (re-simulation replays it).
    last_own_blink: SimTime,
    last_own_held: SimTime,
}

impl Default for ClientSession {
    fn default() -> Self {
        Self::new()
    }
}

impl ClientSession {
    pub fn new() -> Self {
        Self {
            phase: Phase::Connecting,
            player: PlayerId(0),
            unit: UnitId(0),
            team: Team::Blue,
            champion: ChampionId::Ember,
            home: Vec2::ZERO,
            rules: mftr_sim::world::Rules::SANDBOX,
            champion_request: None,
            champion_name: None,
            resume: 0,
            token: 0,
            spectate: false,
            spectator: false,
            held: false,
            queues: Vec::new(),
            queue: None,
            rejected: None,
            lobby: None,
            mode: msg::GameMode::Empty,
            welcome_seq: 0,
            since_welcome: 0,
            map: mftr_sim::map::MapId::Open.shared(),
            map_download: None,
            roster: 0,
            roster_fetch: None,
            roster_files: Vec::new(),
            host_files: 0,
            bring: None,
            roster_error: None,
            world: World::from_units(Tick(0), Vec::new()),
            history: VecDeque::new(),
            commands: VecDeque::new(),
            next_seq: 1,
            acked_seq: 0,
            seen_reports: BTreeMap::new(),
            last_snapshot_tick: None,
            last_stamp: 0.0,
            clock: ClockSync::default(),
            margin: 0.030,
            margin_target: 0.030,
            margin_override: None,
            leads: VecDeque::new(),
            last_send: None,
            last_command_at: None,
            unsent_command: false,
            remote: BTreeMap::new(),
            collision_proxies: true,
            minion_bubble: true,
            render_offset: Vec2::ZERO,
            last_update: None,
            send: SendTracker::default(),
            recv: ReceiveTracker::default(),
            stats: ClientStats::default(),
            book: MissileBook::default(),
            last_event_seq: 0,
            remote_casts: BTreeMap::new(),
            blows: BTreeMap::new(),
            reconstructed: VecDeque::new(),
            snapshot_ack: Tick(0),
            effects: EffectBook::default(),
            combat_text: Vec::new(),
            damage_log: recap::DamageLog::default(),
            last_recap: None,
            own_cc: (SimTime(0), SimTime(0), SimTime(0)),
            scoreboard: None,
            horde: None,
            inspected: None,
            instant_casts: Vec::new(),
            dash_moves: BTreeMap::new(),
            lenders: BTreeMap::new(),
            item_uses: Vec::new(),
            veils: Vec::new(),
            notices: Vec::new(),
            fixtures: Vec::new(),
            ties: BTreeMap::new(),
            fixtures_since: None,
            standing: 0,
            last_own_blink: SimTime(0),
            last_own_held: SimTime(0),
        }
    }

    /// Ask for a champion in the hello (before connecting).
    /// Reconnect: present this token (from an earlier session's Welcome) in the Hello.
    pub fn set_resume(&mut self, token: u64) {
        self.resume = token;
    }

    /// The session token from the Welcome (0 before it): keep it to reconnect.
    pub fn token(&self) -> u64 {
        self.token
    }

    /// Ask to watch instead of play.
    pub fn set_spectate(&mut self, spectate: bool) {
        self.spectate = spectate;
    }

    /// The match is paused, or goes on: while it's paused, no order is taken. The caller stops the
    /// clock it hands us (`mftr_net::clock::Stopwatch`), as the server stops its own.
    pub fn hold(&mut self, on: bool) {
        self.held = on;
    }

    pub fn is_spectator(&self) -> bool {
        self.spectator
    }

    /// The queues the server offers (13 §1), once it has said.
    pub fn queues(&self) -> &[msg::QueueInfo] {
        &self.queues
    }

    /// The queue picked (or set before connecting), if any.
    pub fn queue(&self) -> Option<u8> {
        self.queue
    }

    /// Play queue `q`: the next hello asks for it. From the queue list, the server places us
    /// in one of its matches, whose packets count from 1 again.
    pub fn choose_queue(&mut self, q: u8) {
        self.queue = Some(q);
        self.rejected = None;
        if self.phase == Phase::Queues {
            self.phase = Phase::Connecting;
            self.recv = ReceiveTracker::default();
        }
    }

    /// Back to the queue list (the next hello asks for it).
    pub fn clear_queue(&mut self) {
        self.queue = None;
    }

    /// Why the server last turned us away (cleared once it lets us in).
    pub fn rejected(&self) -> Option<msg::RejectReason> {
        self.rejected
    }

    /// Champion select, while in it.
    pub fn lobby(&self) -> Option<&msg::LobbyState> {
        self.lobby.as_ref()
    }

    /// Bring this champion file to champion select (D83), or stop (`None`). The server checks
    /// it and says so in the lobby; it is brought again in each champion select after.
    pub fn bring(&mut self, text: Option<String>) {
        self.bring = text.map(|t| {
            let id = ContentId::of(&t);
            // Once the server lists it, it needn't come back from there.
            FETCHED.lock().unwrap_or_else(|e| e.into_inner()).insert(id, t.clone());
            (id, std::sync::Arc::from(t))
        });
    }

    /// The next piece of the file being brought, if the server wants one.
    fn upload_piece(&self) -> Option<ClientMessage> {
        let l = self.lobby.as_ref().filter(|l| l.bring && self.phase == Phase::Lobby)?;
        let (file, text) = self.bring.as_ref()?;
        let have = if l.upload.file == *file {
            if !l.upload.refusal.is_empty() {
                return None;
            }
            l.upload.have as usize
        } else {
            0
        };
        if have >= text.len() {
            return None;
        }
        let end = (have + msg::MAP_CHUNK_BYTES).min(text.len());
        Some(ClientMessage::Upload {
            file: *file,
            total: text.len() as u32,
            offset: have as u32,
            bytes: text.as_bytes()[have..end].to_vec(),
        })
    }

    /// Where the file being brought is (D83): `None` when nothing is; else how much of it the
    /// server has (0 to 1), whether it took it, and why it refused it.
    pub fn bring_status(&self) -> Option<BringStatus> {
        let (file, text) = self.bring.as_ref()?;
        let l = self.lobby.as_ref()?;
        let mine = l.upload.file == *file;
        let have = if mine { l.upload.have as f32 / text.len().max(1) as f32 } else { 0.0 };
        let refusal = if mine { l.upload.refusal.clone() } else { String::new() };
        let taken = mine && refusal.is_empty() && l.upload.have as usize >= text.len();
        Some(BringStatus { allowed: l.bring, have: have.min(1.0), taken, refusal })
    }

    /// The champions players brought to this champion select (D83), once loaded here.
    pub fn brought_champions(&self) -> Vec<ChampionId> {
        if self.roster_fetch.is_some() {
            return Vec::new();
        }
        mftr_net::champions::customs().into_iter().skip(self.host_files).collect()
    }

    /// Whether files are going back and forth (fetching the match's champions, bringing one):
    /// the caller sends faster meanwhile.
    pub fn transferring(&self) -> bool {
        self.roster_fetch.is_some() || self.upload_piece().is_some()
    }

    /// A champion-select action, as a packet to send.
    pub fn lobby_packet(&mut self, action: msg::LobbyAction) -> Vec<u8> {
        let h = self.header();
        let bytes = msg::encode_client(&h, &ClientMessage::Lobby(action));
        self.finish_packet(bytes)
    }

    pub fn set_champion_request(&mut self, champion: Option<ChampionId>) {
        self.champion_request = champion;
    }

    /// Ask for a champion by a name not known yet (a server's custom champion): resolved when
    /// the server's roster has been fetched, else the server picks.
    pub fn set_champion_name(&mut self, name: Option<String>) {
        self.champion_name = name;
    }

    /// The champion asked for, as this match numbers it: by its id, else by its name (the
    /// server's file of the same name, whatever ours says). `None` when nothing was asked for or
    /// the match doesn't offer it; a custom one has a number only once the roster is loaded.
    fn offered_request(&self) -> Option<ChampionId> {
        let on_wire = |&c: &ChampionId| mftr_net::champions::to_wire(c).is_some();
        if let Some(c) = self.champion_request.filter(on_wire) {
            return Some(c);
        }
        let name = self.asked_name()?;
        let customs = mftr_net::champions::customs();
        customs
            .into_iter()
            .chain(ChampionId::by_name(name))
            .filter(on_wire)
            .find(|c| c.def().name.eq_ignore_ascii_case(name))
    }

    fn asked_name(&self) -> Option<&str> {
        self.champion_request.map(|c| c.def().name).or(self.champion_name.as_deref())
    }

    /// The champion asked for when the server doesn't offer it, once that's known (from champion
    /// select or the match on): the server has picked another, which the player should be told.
    pub fn champion_not_offered(&self) -> Option<&str> {
        if self.spectate || matches!(self.phase, Phase::Connecting | Phase::Queues) || self.offered_request().is_some()
        {
            return None;
        }
        self.asked_name()
    }

    pub fn champion(&self) -> ChampionId {
        self.champion
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    pub fn player(&self) -> PlayerId {
        self.player
    }

    /// The match map (walls, brush) for rendering.
    pub fn map(&self) -> &mftr_sim::map::Map {
        &self.map
    }

    /// Whether our champion stands in brush no enemy we see stands in too: hidden there from
    /// whoever's outside, until one walks in (for the screen's tint, 01 §9).
    pub fn own_in_hidden_brush(&self, now: f64) -> bool {
        let Some(pos) = self.own_render_position(now) else { return false };
        let Some(brush) = self.map.brush_at(pos) else { return false };
        !self.remote_render_units(now).iter().any(|u| {
            u.team != self.team && u.team != Team::Neutral && u.health > 0.0 && self.map.brush_at(u.pos) == Some(brush)
        })
    }

    pub fn team(&self) -> Team {
        self.team
    }

    pub fn unit(&self) -> UnitId {
        self.unit
    }

    pub fn rtt(&self) -> f64 {
        self.clock.rtt()
    }

    pub fn margin(&self) -> f64 {
        self.margin
    }

    pub fn interp_buffer(&self) -> f64 {
        (TICK_DT_F64 + 2.0 * self.clock.jitter()).clamp(TICK_DT_F64, 6.0 * TICK_DT_F64)
    }

    // ---- outgoing ---------------------------------------------------------------------

    fn header(&mut self) -> PacketHeader {
        let (ack, ack_bits) = self.recv.ack_fields();
        PacketHeader { seq: self.send.next_seq(), ack, ack_bits }
    }

    fn finish_packet(&mut self, bytes: Vec<u8>) -> Vec<u8> {
        self.stats.bytes_up += bytes.len() as u64;
        self.stats.packets_up += 1;
        bytes
    }

    /// What to send while connecting or waiting in champion select: the hello; while
    /// fetching the match's champion files (CR1d, D83), the request for the next piece; while
    /// bringing a champion file (D83), its next piece.
    pub fn hello_packet(&mut self, now: f64) -> Vec<u8> {
        if let Some(f) = &self.roster_fetch
            && let Some(&(hash, _)) = f.files.get(f.texts.len())
        {
            let msg = ClientMessage::MapRequest { hash, have: f.have.len() as u32 };
            let h = self.header();
            let bytes = msg::encode_client(&h, &msg);
            return self.finish_packet(bytes);
        }
        if let Some(msg) = self.upload_piece() {
            let h = self.header();
            let bytes = msg::encode_client(&h, &msg);
            return self.finish_packet(bytes);
        }
        let h = self.header();
        let bytes = msg::encode_client(
            &h,
            &ClientMessage::Hello {
                protocol: PROTOCOL_VERSION,
                client_time_us: time_us(now),
                // A custom champion has a number only once the server has told its roster; the hello
                // after that names it.
                champion: self.offered_request(),
                resume: self.resume,
                spectate: self.spectate,
                queue: self.queue,
                roster: self.roster,
            },
        );
        self.finish_packet(bytes)
    }

    /// Whether an input packet should go out now: immediately after a new command, every
    /// `SEND_INTERVAL`, and every `RESEND_INTERVAL` while a recent command is unacknowledged.
    pub fn should_send(&self, now: f64) -> bool {
        if self.phase != Phase::Playing {
            return false;
        }
        let since = self.last_send.map_or(f64::INFINITY, |t| now - t);
        let young_unacked = self.last_command_at.is_some_and(|t| now - t < RESEND_WINDOW)
            && self.commands.iter().any(|c| c.seq > self.acked_seq);
        self.unsent_command || since >= SEND_INTERVAL || (young_unacked && since >= RESEND_INTERVAL)
    }

    /// Input packet carrying every command the server hasn't acknowledged yet (redundancy).
    pub fn input_packet(&mut self, now: f64) -> Vec<u8> {
        self.last_send = Some(now);
        self.unsent_command = false;
        let unacked: Vec<Command> = self.commands.iter().filter(|c| c.seq > self.acked_seq).copied().collect();
        let h = self.header();
        let input = ClientMessage::Input {
            client_time_us: time_us(now),
            event_ack: self.last_event_seq,
            snapshot_ack: self.snapshot_ack.0,
            commands: unacked,
        };
        let bytes = msg::encode_client(&h, &input);
        self.finish_packet(bytes)
    }

    pub fn bye_packet(&mut self) -> Vec<u8> {
        let h = self.header();
        let bytes = msg::encode_client(&h, &ClientMessage::Bye);
        self.finish_packet(bytes)
    }

    // ---- timelines --------------------------------------------------------------------

    /// `T_now` in fractional ticks.
    fn now_ticks(&self, now: f64) -> Option<f64> {
        self.clock.server_time(now).map(|t| t / TICK_DT_F64)
    }

    /// `T_input`: the server time at which a command sent now takes effect.
    pub fn input_time(&self, now: f64) -> Option<f64> {
        let margin = self.margin_override.unwrap_or(self.margin);
        self.now_ticks(now).map(|t| t + (self.clock.rtt() / 2.0 + margin) / TICK_DT_F64)
    }

    /// `T_interp`: the server time remote units are drawn at.
    pub fn interp_time(&self, now: f64) -> Option<f64> {
        self.now_ticks(now).map(|t| t - (self.clock.rtt() / 2.0 + self.interp_buffer()) / TICK_DT_F64)
    }

    // ---- input ------------------------------------------------------------------------

    /// Issue a move order. Applied to the prediction immediately (03a §4).
    pub fn move_to(&mut self, target: Vec2, now: f64) -> Option<Command> {
        self.issue(CommandKind::MoveTo(QPoint::from_vec2(target)), now)
    }

    /// Cast the ability in `slot` (0–5 = Q W E R D F) toward a ground point. Windups, missiles,
    /// areas, dashes, blinks and shields are predicted at once.
    pub fn cast(&mut self, slot: u8, target: Vec2, now: f64) -> Option<Command> {
        self.issue(CommandKind::Cast { slot, target: QPoint::from_vec2(target) }, now)
    }

    /// Whether the ability in `slot` is aimed with the cursor (25 §8).
    pub fn aims(&self, slot: u8) -> bool {
        self.world.aims(self.unit, slot)
    }

    /// What casting `slot` at `cursor` now would do, from where our champion is drawn. `None`:
    /// it can't be cast now.
    pub fn aim(&self, slot: u8, cursor: Vec2, now: f64) -> Option<Vec<AimPiece>> {
        self.world.aim(self.unit, slot, cursor, self.own_render_position(now))
    }

    /// Spend an ability point on slot 0–3 (Q W E R).
    pub fn level_up(&mut self, slot: u8, now: f64) -> Option<Command> {
        self.issue(CommandKind::LevelUp(slot), now)
    }

    /// Buy an item (predicted: the sim checks gold, slots and the fountain rule).
    pub fn buy(&mut self, item: u8, now: f64) -> Option<Command> {
        self.issue(CommandKind::Buy(item), now)
    }

    /// Sell the item in inventory slot 0–5.
    pub fn sell(&mut self, slot: u8, now: f64) -> Option<Command> {
        self.issue(CommandKind::Sell(slot), now)
    }

    /// Swap inventory slots `a` and `b` (dragging an item on the bar). Predicted.
    pub fn swap_items(&mut self, a: u8, b: u8, now: f64) -> Option<Command> {
        self.issue(CommandKind::SwapItems { a, b }, now)
    }

    /// Undo the last buy or sell (while the shop is still open).
    pub fn undo_trade(&mut self, now: f64) -> Option<Command> {
        self.issue(CommandKind::Undo, now)
    }

    /// Keep choice 0–2 of the open augment draft (ARAM: Mayhem). Predicted.
    pub fn pick_augment(&mut self, choice: u8, now: f64) -> Option<Command> {
        self.issue(CommandKind::PickAugment(choice), now)
    }

    /// Buy a Stat Anvil (Mayhem). Predicted.
    pub fn buy_anvil(&mut self, now: f64) -> Option<Command> {
        self.issue(CommandKind::BuyAnvil, now)
    }

    /// Keep choice 0–2 of the open anvil. Predicted.
    pub fn pick_anvil(&mut self, choice: u8, now: f64) -> Option<Command> {
        self.issue(CommandKind::PickAnvil(choice), now)
    }

    /// Use the active of the item in inventory slot 0–5 (drink a potion). Predicted.
    pub fn use_item(&mut self, slot: u8, now: f64) -> Option<Command> {
        self.issue(CommandKind::UseItem(slot), now)
    }

    /// Take utility spell `spell` in the F slot (while shopping). Predicted.
    pub fn choose_spell(&mut self, spell: u8, now: f64) -> Option<Command> {
        self.issue(CommandKind::ChooseSpell(spell), now)
    }

    /// Use the trinket at `at` (T): place a stealth ward, or sweep. Predicted.
    pub fn use_trinket(&mut self, at: Vec2, now: f64) -> Option<Command> {
        self.issue(CommandKind::UseTrinket(QPoint::from_vec2(at)), now)
    }

    /// Use the item in `slot` at `at`: place a control ward. Predicted.
    pub fn use_item_at(&mut self, slot: u8, at: Vec2, now: f64) -> Option<Command> {
        self.issue(CommandKind::UseItemAt { slot, target: QPoint::from_vec2(at) }, now)
    }

    /// Take trinket `trinket` (while shopping). Predicted.
    pub fn choose_trinket(&mut self, trinket: u8, now: f64) -> Option<Command> {
        self.issue(CommandKind::ChooseTrinket(trinket), now)
    }

    /// Channel home to the fountain (B). Predicted.
    pub fn recall(&mut self, now: f64) -> Option<Command> {
        self.issue(CommandKind::Recall, now)
    }

    /// Reroll choice 0–2 of the open augment draft (each once per draft). Predicted.
    pub fn reroll_augment(&mut self, choice: u8, now: f64) -> Option<Command> {
        self.issue(CommandKind::RerollAugment(choice), now)
    }

    /// Whether our champion is in its base, a few steps from its fountain and the shop there.
    pub fn at_home(&self) -> bool {
        const STEPS: f32 = 900.0;
        self.world.unit(self.unit).is_some_and(|u| {
            self.world.map().layout.fountains[u.team as usize]
                .is_some_and(|(c, r)| (u.state.pos - c).length() <= r + STEPS)
        })
    }

    /// Whether the shop is open for the own champion right now (predicted state).
    pub fn can_shop(&self) -> bool {
        self.world.unit(self.unit).is_some_and(|u| mftr_sim::world::can_shop(u, self.world.map(), &self.rules))
    }

    /// The match rules from the welcome.
    pub fn rules(&self) -> mftr_sim::world::Rules {
        self.rules
    }

    /// Basic-attack a visible unit (chasing it into range).
    pub fn attack(&mut self, target: UnitId, now: f64) -> Option<Command> {
        self.issue(CommandKind::Attack(target), now)
    }

    /// Walk toward a point, attacking the nearest enemy that comes into range.
    pub fn attack_move(&mut self, target: Vec2, now: f64) -> Option<Command> {
        self.issue(CommandKind::AttackMove(QPoint::from_vec2(target)), now)
    }

    pub fn stop(&mut self, now: f64) -> Option<Command> {
        self.issue(CommandKind::Stop, now)
    }

    fn issue(&mut self, kind: CommandKind, now: f64) -> Option<Command> {
        if self.phase != Phase::Playing || self.held {
            return None;
        }
        // Stamps never go backwards, so commands keep their issue order on the server.
        let t = self.input_time(now)?.max(self.last_stamp);
        self.last_stamp = t;
        let (tick, sub) = tick_at(t);
        let cmd = Command { player: self.player, seq: self.next_seq, tick, sub, kind };
        self.next_seq += 1;
        self.commands.push_back(cmd);
        self.stats.commands_issued += 1;
        self.last_command_at = Some(now);
        self.unsent_command = true;
        self.update(now);
        if self.world.tick() >= tick {
            self.resimulate_from(tick);
        }
        Some(cmd)
    }

    // ---- per-frame update -------------------------------------------------------------

    /// Advance clocks and predict up to the tick containing `T_input`.
    pub fn update(&mut self, now: f64) {
        let dt = self.last_update.map_or(0.0, |l| (now - l).max(0.0));
        self.last_update = Some(now);
        self.clock.update(dt);
        self.dilate_margin(dt);
        self.render_offset = self.render_offset * (0.5f64.powf(dt / CORRECTION_HALF_LIFE) as f32);
        if self.phase != Phase::Playing {
            return;
        }
        let Some(t) = self.input_time(now) else { return };
        let target = tick_at(t).0;
        while self.world.tick() < target {
            self.step_prediction();
        }
        // Freeze what we showed for enemy missiles and compare with the server (ghost hits);
        // forget own-cast predictions the server never confirmed within a second.
        let icpt = self.interceptions();
        let mut book = std::mem::take(&mut self.book);
        let last = self.world.tick();
        book.update_outcomes(t, self.unit, self.own_radius(), &|k| self.history_at(k), last, &icpt);
        if let Some(t_now) = self.now_ticks(now) {
            let stale = SimTime(((t_now - 30.0).max(0.0) * SUBTICKS as f64) as u64);
            book.prune_predicted(SimTime(u64::MAX), stale);
        }
        self.book = book;
        // Fixtures: gone ones, and predicted ones the server never confirmed. Our anchor stays for as
        // long as we have it planted: a late confirmation must not put it back in our hands.
        let (now_tick, old) = (self.world.tick(), self.fixtures.len());
        let planted = self.own_state_now().and_then(|s| s.kit.planted());
        self.fixtures.retain(|o| {
            let ours = o.f.kind == FixtureKind::Anchor && planted.is_some_and(|(at, _)| at.distance(o.f.a) <= 1.0);
            o.f.until.0 + 60 * SUBTICKS as u64 > SimTime::end_of(now_tick).0
                && o.predicted.is_none_or(|k| ours || now_tick.0 < k.0 + 30)
        });
        let standing = self.fixtures.iter().filter(|o| o.f.active(SimTime::end_of(now_tick))).count();
        if self.fixtures.len() != old || standing != self.standing {
            self.standing = standing;
            self.book.retrace(self.world.map());
        }
        if let Some(t_interp) = self.interp_time(now) {
            self.effects.forget_before(self.input_time(now).unwrap_or(t_interp), t_interp, now);
        }
    }

    fn step_prediction(&mut self) {
        if self.spectator {
            // Nothing to predict: the (empty) world only keeps the clock.
            self.world.step(&[]);
            self.world.take_events();
            return;
        }
        let k = self.world.tick().next();
        let cmds: Vec<Command> = self.commands.iter().filter(|c| c.tick == k).copied().collect();
        // Proxies at the start of tick k, i.e. extrapolated to the end of tick k-1: blockers
        // near us (when collision proxies are on) and anything we might attack.
        let at = (k.0 - 1) as f64;
        let own_state = self.own_state();
        let own = own_state.pos;
        let chasing = match own_state.order {
            Order::Attack(id) => Some(id),
            _ => own_state.attack.map(|w| w.target),
        };
        let collide = self.collision_proxies;
        let proxies: Vec<Unit> = self
            .remote
            .values()
            .map(|t| t.proxy(at, collide))
            .filter(|u| {
                let d = u.state.pos.distance(own);
                (u.collision_radius > 0.0 && d <= PROXY_RANGE)
                    || (u.targetable() && d <= TARGET_PROXY_RANGE)
                    || Some(u.id) == chasing
            })
            .collect();
        self.world.replace_others(self.unit, proxies);
        self.world.set_fixtures(self.fixtures.iter().map(|k| k.f).collect());
        self.world.step(&cmds);
        for e in self.world.take_events() {
            match e {
                SimEvent::MissileSpawned(m) if m.owner == self.unit => {
                    self.book.predict_own(m, self.world.map());
                }
                SimEvent::AreaSpawned(a) if a.owner == self.unit => self.effects.predict_area(a),
                // Set by our own hand: it stands for us at once.
                SimEvent::FixturePlaced(f) if !self.fixtures.iter().any(|o| same_fixture(&o.f, &f)) => {
                    let nth = self.fixtures.iter().filter(|o| o.f.cast_seq == f.cast_seq).count() as u32;
                    let key = 1 << 31 | f.cast_seq.wrapping_shl(4) | nth;
                    self.fixtures.push(Known { f, predicted: Some(k), key });
                }
                SimEvent::AttackLaunched(b) if b.owner == self.unit => self.effects.predict_bolt(b),
                SimEvent::Blinked { unit, from, to, at } if unit == self.unit && at > self.last_own_blink => {
                    self.last_own_blink = at;
                    self.notices.push(Notice::Blinked { unit, from, to });
                }
                // Refused: said at the press, once however often it's simulated again.
                SimEvent::Held { unit, by, at, own: true } if unit == self.unit && at > self.last_own_held => {
                    self.last_own_held = at;
                    self.notices.push(Notice::Held { unit, by, own: true });
                }
                _ => {}
            }
        }
        let st = self.own_state();
        self.history.push_back((k, st));
        while self.history.len() > HISTORY_TICKS {
            self.history.pop_front();
        }
    }

    fn own_state(&self) -> UnitState {
        self.world.unit(self.unit).map(|u| u.state).expect("own unit present while playing")
    }

    fn history_at(&self, k: Tick) -> Option<UnitState> {
        let first = self.history.front()?.0;
        if k < first {
            return None;
        }
        self.history.get((k.0 - first.0) as usize).filter(|(t, _)| *t == k).map(|(_, s)| *s)
    }

    /// Re-run prediction from tick `from` (inclusive) up to the current predicted tick.
    fn resimulate_from(&mut self, from: Tick) {
        let end = self.world.tick();
        let base_tick = Tick(from.0.saturating_sub(1));
        let Some(base) = self.history_at(base_tick) else { return };
        while self.history.back().is_some_and(|(t, _)| *t > base_tick) {
            self.history.pop_back();
        }
        self.world.set_tick(base_tick);
        if let Some(u) = self.world.unit_mut(self.unit) {
            u.state = base;
            // Stats follow the level and items in the state (the server already applied them).
            u.reset_stats();
        }
        // Own missiles, areas and bolts predicted after the base tick are re-created by the
        // re-simulation.
        self.book.prune_predicted(SimTime::end_of(base_tick), SimTime(0));
        self.effects.prune_predicted(SimTime::end_of(base_tick), SimTime(0));
        self.fixtures.retain(|o| o.predicted.is_none_or(|k| k <= base_tick));
        while self.world.tick() < end {
            self.step_prediction();
        }
    }

    // ---- incoming ---------------------------------------------------------------------

    pub fn handle_packet(&mut self, bytes: &[u8], now: f64) {
        self.stats.bytes_down += bytes.len() as u64;
        self.stats.packets_down += 1;
        let (header, message) = match msg::decode_server(bytes) {
            Ok(v) => v,
            Err(_) => {
                self.stats.decode_errors += 1;
                return;
            }
        };
        // The host has stopped (13 §10): said outside the match's own packet sequence.
        if matches!(message, ServerMessage::Reject { reason: msg::RejectReason::Closing }) {
            self.rejected = Some(msg::RejectReason::Closing);
            return;
        }
        if !self.recv.record(header.seq) {
            return; // duplicate
        }
        self.since_welcome = self.since_welcome.saturating_add(1);
        self.send.on_ack(header.ack, header.ack_bits);
        match message {
            ServerMessage::Welcome {
                player,
                unit,
                team,
                map,
                champion,
                home,
                rules,
                tick,
                since_tick_us,
                time_echo,
                token,
                spectator,
                mode,
                map_spec,
                ..
            } => {
                if matches!(self.phase, Phase::Connecting | Phase::Lobby) {
                    self.rejected = None;
                    self.welcome_seq = header.seq;
                    self.since_welcome = 0;
                    self.mode = mode;
                    self.token = token;
                    self.spectator = spectator;
                    self.lobby = None;
                    self.rules = rules;
                    self.player = player;
                    self.unit = unit;
                    self.team = team;
                    self.champion = champion;
                    self.home = home;
                    match map_spec {
                        // A custom map: download it first (`map_request_packet`).
                        Some((hash, len)) if map == mftr_sim::map::MapId::Custom => {
                            self.map_download = Some((hash, len, Vec::new()));
                            self.phase = Phase::Map;
                        }
                        _ => {
                            self.map = map.shared();
                            self.phase = Phase::Joining;
                        }
                    }
                    let rtt = rtt_from_echo(now, time_echo.client_time_us, time_echo.hold_us);
                    self.clock.add_sample(now, rtt, tick.end_seconds() + since_tick_us as f64 * 1e-6);
                }
            }
            ServerMessage::Snapshot(s) if self.phase != Phase::Map => self.on_snapshot(*s, now),
            ServerMessage::Snapshot(_) => {}
            ServerMessage::MapChunk { hash, total, offset, bytes } if self.roster_fetch.is_some() => {
                self.on_roster_chunk(hash, total, offset, &bytes)
            }
            ServerMessage::MapChunk { hash, total, offset, bytes } => self.on_map_chunk(hash, total, offset, &bytes),
            ServerMessage::Roster { files, host, budget } => {
                let ids: Vec<ContentId> = files.iter().map(|f| f.0).collect();
                let hash = mftr_net::champions::roster_hash(&ids);
                if matches!(self.phase, Phase::Connecting | Phase::Queues) && hash != self.roster {
                    self.host_files = host as usize;
                    self.start_roster(files, budget);
                }
            }
            ServerMessage::Inspect(info) => self.inspected = Some(*info),
            ServerMessage::Reject { reason } => {
                if matches!(self.phase, Phase::Connecting | Phase::Queues) {
                    self.rejected = Some(reason);
                }
            }
            ServerMessage::Queues(queues) => {
                if matches!(self.phase, Phase::Connecting | Phase::Queues) && self.queue.is_none() {
                    self.queues = queues;
                    self.phase = Phase::Queues;
                }
            }
            ServerMessage::Lobby(l) => {
                // The match ended and the server holds champion select again (packets from the
                // select before our welcome may still arrive late: those don't count).
                let after_welcome = self.since_welcome > STALE_WINDOW || seq_greater(header.seq, self.welcome_seq);
                if matches!(self.phase, Phase::Joining | Phase::Playing) && after_welcome {
                    self.back_to_lobby();
                }
                if matches!(self.phase, Phase::Connecting | Phase::Lobby) {
                    self.rejected = None;
                    self.phase = Phase::Lobby;
                    self.follow_brought(&l);
                    self.lobby = Some(*l);
                }
            }
        }
    }

    /// Forget the finished match and wait in champion select. The connection (packet
    /// sequences), settings and cumulative stats stay; clock sync starts over, because the
    /// server's clock stood still during champion select.
    fn back_to_lobby(&mut self) {
        let old = std::mem::take(self);
        *self = Self {
            phase: Phase::Lobby,
            champion_request: old.champion_request,
            champion_name: old.champion_name,
            spectate: old.spectate,
            queue: old.queue,
            mode: old.mode,
            next_seq: old.next_seq,
            margin: old.margin,
            margin_target: old.margin_target,
            margin_override: old.margin_override,
            collision_proxies: old.collision_proxies,
            roster: old.roster,
            roster_files: old.roster_files,
            host_files: old.host_files,
            bring: old.bring,
            minion_bubble: old.minion_bubble,
            send: old.send,
            recv: old.recv,
            stats: old.stats,
            book: MissileBook { stats: old.book.stats, own_display: old.book.own_display, ..Default::default() },
            ..Self::new()
        };
    }

    /// What the server runs (known once welcomed).
    pub fn game_mode(&self) -> msg::GameMode {
        self.mode
    }

    /// A piece of the custom map: taken in order; once it's all here and its hash checks out,
    /// the map is built (the server's own way) and joining goes on.
    /// Start fetching a server's champion files, taking the ones fetched before from the cache.
    fn start_roster(&mut self, files: Vec<(ContentId, u32)>, budget: bool) {
        self.roster_error = None;
        self.roster_files = files.clone();
        self.roster_fetch = Some(RosterFetch { files, budget, texts: Vec::new(), have: Vec::new() });
        self.take_cached();
    }

    /// Champion select lists the champions players brought (D83): fetch the ones this client
    /// lacks (and forget those of an earlier champion select).
    fn follow_brought(&mut self, l: &msg::LobbyState) {
        if self.roster_fetch.is_some() || self.roster_error.is_some() {
            return;
        }
        let host = self.host_files.min(self.roster_files.len());
        let mut want: Vec<(ContentId, u32)> = self.roster_files[..host].to_vec();
        want.extend(l.brought.iter().copied());
        let ids: Vec<ContentId> = want.iter().map(|f| f.0).collect();
        if mftr_net::champions::roster_hash(&ids) != self.roster {
            self.start_roster(want, l.budget);
        }
    }

    /// Fill the fetch from the cache as far as it goes, and load the roster once complete.
    fn take_cached(&mut self) {
        let Some(f) = &mut self.roster_fetch else { return };
        let cache = FETCHED.lock().unwrap_or_else(|e| e.into_inner());
        while let Some((hash, _)) = f.files.get(f.texts.len()) {
            match cache.get(hash) {
                Some(text) => f.texts.push(text.clone()),
                None => break,
            }
        }
        drop(cache);
        if f.texts.len() == f.files.len() {
            self.load_roster();
        }
    }

    fn on_roster_chunk(&mut self, hash: ContentId, total: u32, offset: u32, bytes: &[u8]) {
        let Some(f) = &mut self.roster_fetch else { return };
        let Some(&(want, len)) = f.files.get(f.texts.len()) else { return };
        if hash != want || total != len || offset as usize != f.have.len() || len as usize > mftr_sim::data::MAX_INPUT {
            return;
        }
        f.have.extend_from_slice(bytes);
        if f.have.len() < len as usize {
            return;
        }
        let text = String::from_utf8_lossy(&std::mem::take(&mut f.have)).into_owned();
        if ContentId::of(&text) != want {
            return; // corrupt: fetch it again
        }
        FETCHED.lock().unwrap_or_else(|e| e.into_inner()).insert(want, text);
        self.take_cached();
    }

    /// Check and register the fetched champion files, and give them their wire numbers; the
    /// next hello says the roster is loaded.
    fn load_roster(&mut self) {
        let Some(f) = self.roster_fetch.take() else { return };
        let mut ids = Vec::new();
        for text in &f.texts {
            match load_champion_file_with(text, f.budget) {
                Ok(id) => ids.push(id),
                Err(e) => {
                    // A file this client won't accept: it doesn't join (11 §4).
                    self.roster_error = Some(e);
                    return;
                }
            }
        }
        mftr_net::champions::set_customs(&ids);
        let ids: Vec<ContentId> = f.files.iter().map(|x| x.0).collect();
        self.roster = mftr_net::champions::roster_hash(&ids);
    }

    /// Why the server's champion files couldn't be loaded (the client doesn't join).
    pub fn roster_error(&self) -> Option<&str> {
        self.roster_error.as_deref()
    }

    /// How much of the server's champion files has arrived (0 to 1; 1 when there are none).
    pub fn roster_progress(&self) -> f32 {
        self.roster_fetch.as_ref().map_or(1.0, |f| f.texts.len() as f32 / f.files.len().max(1) as f32)
    }

    fn on_map_chunk(&mut self, hash: ContentId, total: u32, offset: u32, bytes: &[u8]) {
        let Some((want, len, have)) = &mut self.map_download else { return };
        if hash != *want || total != *len || offset as usize != have.len() {
            return;
        }
        have.extend_from_slice(bytes);
        if have.len() < *len as usize {
            return;
        }
        let text = String::from_utf8_lossy(have).into_owned();
        if ContentId::of(&text) != *want {
            have.clear(); // corrupt: start over
            return;
        }
        match mftr_sim::mapspec::MapSpec::parse(&text) {
            Ok(spec) => {
                let map = mftr_sim::mapspec::build(&spec, mftr_sim::map::MapId::Custom);
                let map = if self.rules.horde { mftr_sim::map::for_horde(map) } else { map };
                self.map = std::sync::Arc::new(map);
                self.map_download = None;
                self.phase = Phase::Joining;
            }
            Err(_) => have.clear(),
        }
    }

    /// While downloading a custom map: ask for its next piece.
    pub fn map_request_packet(&mut self) -> Option<Vec<u8>> {
        let (hash, _, have) = self.map_download.as_ref()?;
        let msg = ClientMessage::MapRequest { hash: *hash, have: have.len() as u32 };
        let h = self.header();
        Some(msg::encode_client(&h, &msg))
    }

    /// How much of a custom map has arrived (0 to 1; 1 when there's none to fetch).
    pub fn map_progress(&self) -> f32 {
        self.map_download.as_ref().map_or(1.0, |(_, len, have)| have.len() as f32 / (*len).max(1) as f32)
    }

    fn on_snapshot(&mut self, s: Snapshot, now: f64) {
        if self.last_snapshot_tick.is_some_and(|t| s.tick <= t) {
            return; // stale or reordered
        }
        self.last_snapshot_tick = Some(s.tick);
        self.horde = s.horde;
        if let Some(e) = s.time_echo {
            let rtt = rtt_from_echo(now, e.client_time_us, e.hold_us);
            self.clock.add_sample(now, rtt, s.tick.end_seconds() + s.since_tick_us as f64 * 1e-6);
        }
        self.acked_seq = self.acked_seq.max(s.last_cmd_seq);

        // Reliable events, strictly in order; anything after a gap is resent by the server.
        for (seq, e) in &s.events {
            if *seq != self.last_event_seq + 1 {
                if *seq > self.last_event_seq + 1 {
                    break;
                }
                continue;
            }
            self.last_event_seq = *seq;
            match *e {
                SimEvent::CastStarted { unit, at, dir, fire_at, slot, variant, .. } => {
                    if fire_at <= at {
                        let dash = self.dash_moves.get_mut(&unit).filter(|m| m.0 == at).map(|m| {
                            m.2 = true;
                            m.1
                        });
                        self.instant_casts.push((unit, slot, variant, dash));
                    }
                    if unit != self.unit && fire_at > at {
                        self.remote_casts.insert(unit, (at, fire_at, dir, slot, variant));
                    }
                }
                SimEvent::MissileSpawned(m) => self.book.on_spawn(m, self.unit, self.team, now, self.world.map()),
                SimEvent::MissileHit { id, target, at } => self.book.on_end(id, at, Some(target), now),
                SimEvent::MissileExpired { id, at } => self.book.on_end(id, at, None, now),
                SimEvent::AreaSpawned(a) => self.effects.on_area(a, self.unit, self.team, now),
                SimEvent::BeamStarted(c) => self.effects.on_beam(c, self.unit, self.team),
                SimEvent::BeamInterrupted { id, at } => self.effects.on_beam_interrupted(id, at),
                SimEvent::AttackLaunched(b) => {
                    self.note_blow(b.owner, b.launched_at);
                    self.effects.on_bolt(b, self.unit, self.team);
                }
                SimEvent::AttackLanded { id, at, .. } => self.effects.on_bolt_landed(id, at),
                SimEvent::FixturePlaced(f) => {
                    // Ours keeps the key we predicted it with, so what's drawn stays.
                    match self.fixtures.iter_mut().find(|o| o.predicted.is_some() && same_fixture(&o.f, &f)) {
                        Some(o) => (o.f, o.predicted) = (f, None),
                        None => self.fixtures.push(Known { f, predicted: None, key: f.id }),
                    }
                    self.fixtures_since = Some(f.from.min(self.fixtures_since.unwrap_or(f.from)));
                }
                SimEvent::FixtureGone { id, at } => {
                    if let Some(o) = self.fixtures.iter_mut().find(|o| o.f.id == id) {
                        o.f.until = at;
                    }
                }
                SimEvent::Held { unit, own: true, .. } if unit == self.unit => {} // we knew first
                SimEvent::Held { unit, by, own, .. } => self.notices.push(Notice::Held { unit, by, own }),
                SimEvent::Tied(t) => _ = self.ties.insert(t.id, t),
                SimEvent::Untied { id, snapped, .. } => {
                    if self.ties.remove(&id).is_some() {
                        self.notices.push(Notice::Untied { id, snapped });
                    }
                }
                SimEvent::Dashed { unit, at, end_at, .. } => {
                    self.dash_moves.insert(unit, (at, end_at, false));
                }
                SimEvent::Slammed { unit, by, pos, .. } => self.notices.push(Notice::Slammed { unit, by, pos }),
                SimEvent::Damage { source, target, origin, kind, amount, absorbed, crit, at } => {
                    if origin == mftr_sim::world::DamageOrigin::Attack {
                        self.note_blow(source, at);
                    }
                    if source == self.unit {
                        self.stats.damage_dealt += (amount + absorbed) as f64;
                    }
                    if target == self.unit {
                        self.stats.damage_taken += (amount + absorbed) as f64;
                        // Who hit us: as we see it, else (a champion out of sight) the
                        // scoreboard says which champion that unit is.
                        let from = self.remote.get(&source).map(|r| (r.latest.kind, r.latest.champion));
                        let listed = self.scoreboard.as_ref().and_then(|b| b.rows.iter().find(|r| r.unit == source));
                        let (source_kind, source_champion) = from
                            .or(listed.map(|r| (UnitKind::Champion, Some(r.champion))))
                            .unwrap_or((UnitKind::Minion, None));
                        self.damage_log.hit(recap::Hit {
                            at,
                            source,
                            source_kind,
                            source_champion,
                            origin,
                            kind,
                            amount,
                            absorbed,
                        });
                    }
                    self.combat_text.push(CombatText {
                        target,
                        source,
                        origin,
                        kind,
                        amount,
                        absorbed,
                        heal: false,
                        crit,
                    });
                }
                SimEvent::Died { unit, killer, at, .. } => {
                    if unit == self.unit {
                        self.last_recap = Some(self.damage_log.recap(killer, at));
                    }
                    let champion = self.remote.get(&unit).is_some_and(|t| t.latest.kind == UnitKind::Champion);
                    self.stats.kills += (killer == self.unit && champion) as u64;
                    self.stats.minion_kills += (killer == self.unit && !champion && unit != self.unit) as u64;
                    self.stats.deaths += (unit == self.unit) as u64;
                    self.notices.push(Notice::Died { unit, killer });
                }
                SimEvent::Respawned { unit, .. } => self.notices.push(Notice::Respawned { unit }),
                SimEvent::Faded { unit, kind, .. } => self.notices.push(Notice::Faded { unit, kind }),
                SimEvent::Blocked { unit, .. } => self.notices.push(Notice::Blocked { unit }),
                SimEvent::Traded { unit, with, .. } => self.notices.push(Notice::Traded { unit, with }),
                SimEvent::Healed { unit, amount, .. } => self.combat_text.push(CombatText {
                    target: unit,
                    source: unit,
                    origin: mftr_sim::world::DamageOrigin::Attack,
                    kind: DamageKind::True,
                    amount,
                    absorbed: 0.0,
                    heal: true,
                    crit: false,
                }),
                SimEvent::ItemUsed { unit, item, point, .. } => self.item_uses.push((unit, item, point)),
                SimEvent::Veiled { unit, team, center, radius, from, until } => {
                    // One cast's clouds per caster; drop the ones long gone.
                    self.veils.retain(|v| (v.0 != unit || v.4 == from.as_ticks()) && v.5 + 30.0 > from.as_ticks());
                    self.veils.push((unit, team, center, radius, from.as_ticks(), until.as_ticks()));
                }
                SimEvent::Reward { unit, gold, xp, .. } if unit == self.unit => {
                    self.notices.push(Notice::Reward { gold, xp })
                }
                SimEvent::MatchEnded { winner, .. } => {
                    if !self.horde.as_ref().is_some_and(|h| h.won) {
                        self.stats.matches_won += (winner == self.team) as u64;
                        self.stats.matches_lost += (winner != self.team) as u64;
                    }
                    self.notices.push(Notice::MatchEnded { winner });
                }
                SimEvent::HordeWon { .. } => {
                    self.stats.matches_won += 1;
                    self.notices.push(Notice::HordeWon);
                }
                SimEvent::Blinked { unit, from, to, .. } if unit != self.unit => {
                    self.notices.push(Notice::Blinked { unit, from, to })
                }
                SimEvent::Ping(p) => self.notices.push(Notice::Ping(p)),
                _ => {}
            }
        }
        // Bounded even if nobody drains them (headless bots).
        if self.combat_text.len() > 256 {
            self.combat_text.drain(..128);
        }
        if self.notices.len() > 64 {
            self.notices.drain(..32);
        }

        // Other units arrive as deltas against a snapshot we reconstructed earlier (03b §6).
        let base = match s.baseline {
            None => Some(BTreeMap::new()),
            Some(b) => self.reconstructed.iter().find(|(t, _)| *t == b).map(|(_, m)| m.clone()),
        };
        let (others, fresh): (Vec<RemoteUnit>, bool) = match base {
            Some(base) => {
                let ticks = s.baseline.map_or(0, |b| s.tick.0 - b.0);
                let units = delta::reconstruct(&base, &s.others, &s.removed, ticks);
                let list = units.values().copied().collect();
                self.reconstructed.push_back((s.tick, units));
                while self.reconstructed.len() > RECONSTRUCTED_RING {
                    self.reconstructed.pop_front();
                }
                self.snapshot_ack = s.tick;
                (list, true)
            }
            // We no longer have that baseline: keep the units we have; the server falls back
            // to a full snapshot once our ack is older than its ring.
            None => (self.remote.values().map(|t| t.latest).collect(), false),
        };
        for o in others.iter().filter(|_| fresh) {
            let track = self.remote.entry(o.id).or_insert_with(|| RemoteTrack {
                samples: VecDeque::new(),
                latest: *o,
                latest_tick: s.tick,
                came_moving: true,
            });
            track.came_moving &= o.dashing;
            track.samples.push_back((s.tick, o.pos.to_vec2()));
            while track.samples.len() > 32 {
                track.samples.pop_front();
            }
            track.latest = *o;
            track.latest_tick = s.tick;
            match (o.kit.loot, o.kit.spent) {
                (Some(c), true) => _ = self.lenders.insert(o.id, c),
                (Some(_), false) => _ = self.lenders.remove(&o.id), // a new one, not cast yet
                _ => {}
            }
        }
        let alive: Vec<UnitId> = others.iter().map(|o| o.id).collect();
        self.remote.retain(|id, _| alive.contains(id));

        let mut resim_from: Option<Tick> = None;
        // A wall we only learned of now changes what we predicted since it stands.
        if let Some(at) = self.fixtures_since.take()
            && self.phase == Phase::Playing
            && at <= SimTime::end_of(self.world.tick())
        {
            resim_from = Some(tick_at(at.as_ticks()).0);
        }
        // New information about nearby units changes the proxies (blockers, and targets while
        // attacking): re-predict everything after this snapshot so they are always the freshest.
        if self.phase == Phase::Playing {
            let own = self.history_at(s.tick);
            let attacking = own.is_some_and(|st| matches!(st.order, Order::Attack(_) | Order::AttackMove(_)));
            let range = if attacking {
                TARGET_PROXY_RANGE + 200.0
            } else if self.collision_proxies {
                PROXY_RANGE + 200.0
            } else {
                -1.0
            };
            let near =
                own.is_some_and(|st| self.remote.values().any(|t| t.latest.pos.to_vec2().distance(st.pos) <= range));
            if near {
                resim_from = Some(s.tick.next());
            }
        }
        for rep in &s.reports {
            if let Some(t) = self.apply_report(rep) {
                resim_from = Some(resim_from.map_or(t, |r: Tick| r.min(t)));
            }
        }

        if let Some(b) = s.scoreboard {
            self.scoreboard = Some(*b);
        }
        if self.spectator {
            // Watching: nothing to predict; just keep the (empty) world on the clock.
            if self.phase == Phase::Joining {
                self.world = World::from_units(s.tick, Vec::new());
                self.world.set_map(self.map.clone());
                self.world.set_prediction_mode(true);
                self.phase = Phase::Playing;
            }
            self.update(now);
            return;
        }
        let Some((id, server_state)) = s.own else { return };
        if id != self.unit {
            return;
        }
        // Crowd control that just landed on us (for the death recap): an "until" that moved
        // later started now, at the snapshot's tick.
        let at = SimTime::end_of(s.tick);
        let cc = (server_state.stunned_until, server_state.rooted_until, server_state.slowed_until);
        for (until, before, kind) in [
            (cc.0, self.own_cc.0, recap::CcKind::Stun),
            (cc.1, self.own_cc.1, recap::CcKind::Root),
            (cc.2, self.own_cc.2, recap::CcKind::Slow),
        ] {
            if until > before && until > at {
                self.damage_log.crowd_control(recap::CcHit { at, kind, seconds: until.secs_since(at) });
            }
        }
        self.own_cc = cc;
        match self.phase {
            Phase::Connecting | Phase::Queues | Phase::Lobby | Phase::Map => {}
            Phase::Joining => {
                self.start_playing(s.tick, server_state);
                self.update(now);
            }
            Phase::Playing => {
                // Retire commands the snapshot already covers (keeping unacked ones for redundancy).
                let acked = self.acked_seq;
                self.commands.retain(|c| c.tick > s.tick || c.seq > acked);
                if s.tick > self.world.tick() {
                    // We fell behind the server (e.g. a long stall). Restart from authority.
                    self.stats.hard_resets += 1;
                    self.start_playing(s.tick, server_state);
                    self.update(now);
                    return;
                }
                let Some(predicted) = self.history_at(s.tick) else {
                    self.stats.hard_resets += 1;
                    self.start_playing(s.tick, server_state);
                    self.update(now);
                    return;
                };
                self.stats.reconciliations += 1;
                // Every server-driven change to the prediction (a state mismatch, or a command
                // the server applied later than predicted) goes through the same smoothing.
                let before = self.own_render_position_raw(now);
                let mut changed = false;
                if !predicted.bits_eq(&server_state) {
                    self.stats.mismatches += 1;
                    let idx = (s.tick.0 - self.history.front().unwrap().0.0) as usize;
                    self.history[idx].1 = server_state;
                    let from = s.tick.next();
                    resim_from = Some(resim_from.map_or(from, |r| r.min(from)));
                    changed = true;
                }
                // Ticks up to `s.tick` are authoritative now; re-simulate only what follows.
                if let Some(r) = resim_from.map(|r| r.max(s.tick.next())).filter(|r| *r <= self.world.tick()) {
                    self.resimulate_from(r);
                    changed = true;
                }
                if changed && let (Some(b), Some(a)) = (before, self.own_render_position_raw(now)) {
                    let delta = b - a;
                    let len = delta.length();
                    if len > 0.01 {
                        self.stats.corrections.push(len);
                    }
                    if len >= CORRECTION_SNAP {
                        self.render_offset = Vec2::ZERO;
                    } else if len >= CORRECTION_ABSORB {
                        self.render_offset += delta;
                    }
                }
            }
        }
    }

    /// Record a command report. If the server applied the command somewhere other than where
    /// we predicted it (late arrival), fix our copy and return the earliest affected tick.
    fn apply_report(&mut self, rep: &CommandReport) -> Option<Tick> {
        if self.seen_reports.insert(rep.seq, (rep.applied_tick, rep.applied_sub)).is_some() {
            return None;
        }
        while self.seen_reports.len() > 256 {
            self.seen_reports.pop_first();
        }
        let lead = rep.lead_us as f64 * 1e-6;
        self.stats.leads_us.push(rep.lead_us);
        if rep.lead_us < 0 {
            self.stats.commands_late += 1;
        }
        self.leads.push_back(lead);
        while self.leads.len() > LEAD_WINDOW {
            self.leads.pop_front();
        }
        self.steer_margin();
        let cmd = self.commands.iter_mut().find(|c| c.seq == rep.seq)?;
        if cmd.tick == rep.applied_tick && cmd.sub == rep.applied_sub {
            return None;
        }
        let earliest = cmd.tick.min(rep.applied_tick);
        cmd.tick = rep.applied_tick;
        cmd.sub = rep.applied_sub;
        Some(earliest)
    }

    /// Keep the 1st-percentile arrival lead at ≥ 2 ms (03a §10.2). This sets the *target*;
    /// [`Self::dilate_margin`] moves the applied margin there smoothly.
    ///
    /// The low tail is estimated as the lower of the window minimum and `mean − 2.6σ`.
    /// A minimum over a few dozen samples is only a ~2nd percentile, and arrival jitter is
    /// roughly normal, so the σ term is what actually holds the 1% line.
    fn steer_margin(&mut self) {
        let n = self.leads.len() as f64;
        let min_lead = self.leads.iter().copied().fold(f64::INFINITY, f64::min);
        if !min_lead.is_finite() {
            return;
        }
        let mean = self.leads.iter().sum::<f64>() / n;
        let var = self.leads.iter().map(|l| (l - mean) * (l - mean)).sum::<f64>() / n;
        let low = if n >= 8.0 { min_lead.min(mean - 2.6 * var.sqrt()) } else { min_lead };
        self.margin_target = (self.margin - (low - TARGET_MIN_LEAD)).clamp(MARGIN_MIN, MARGIN_MAX);
    }

    /// Move the applied margin toward its target by time dilation, never by a jump.
    fn dilate_margin(&mut self, dt: f64) {
        let step = (self.margin_target - self.margin).clamp(-MARGIN_SHRINK_PER_S * dt, MARGIN_GROW_PER_S * dt);
        if step != 0.0 {
            // Leads in the window were measured under the old margin; shift them to what they
            // would have been under the new one, so one late report isn't counted again and again.
            for l in self.leads.iter_mut() {
                *l += step;
            }
            self.margin += step;
        }
    }

    fn start_playing(&mut self, tick: Tick, state: UnitState) {
        let stats = self.champion.def().stats;
        let mut unit = Unit::champion(self.unit, self.player, self.team, self.champion, state.pos, self.home, stats);
        unit.state = state;
        unit.reset_stats();
        self.world = World::from_units(tick, vec![unit]);
        self.world.set_rules(self.rules);
        self.world.set_prediction_mode(true);
        self.world.set_map(self.map.clone());
        self.history.clear();
        self.history.push_back((tick, state));
        self.render_offset = Vec2::ZERO;
        self.phase = Phase::Playing;
    }

    // ---- rendering --------------------------------------------------------------------

    fn own_render_position_raw(&self, now: f64) -> Option<Vec2> {
        let t = self.input_time(now)?;
        let (k, _) = tick_at(t);
        let frac = (t - t.floor()) as f32;
        let b = self.history_at(k).or_else(|| self.history.back().map(|(_, s)| *s))?;
        let a = self.history_at(Tick(k.0.saturating_sub(1))).unwrap_or(b);
        Some(a.pos.lerp(b.pos, frac))
    }

    /// Size of the correction currently being smoothed out on screen (u).
    pub fn visible_correction(&self) -> f32 {
        self.render_offset.length()
    }

    /// Own champion's display position on `T_input`, including correction smoothing.
    pub fn own_render_position(&self, now: f64) -> Option<Vec2> {
        self.own_render_position_raw(now).map(|p| p + self.render_offset)
    }

    /// `unit`'s basic attack reached the blow at `at`: the swing it is on now.
    fn note_blow(&mut self, unit: UnitId, at: SimTime) {
        if let Some(track) = self.remote.get(&unit) {
            self.blows.insert(unit, (track.latest.attack_variant, at));
        }
    }

    /// Our latest basic attack, if it comes to the blow as predicted: when, and whether what it was
    /// aimed at is still there. Its windup ran out with nothing stopping it (an order resets the
    /// attack timer, a stun just ends the windup). We foresee up to a tick, so the time may still
    /// be ahead of [`input_sim_time`](Self::input_sim_time), and an order can stop it until then.
    pub fn own_blow(&self) -> Option<(SimTime, bool)> {
        let there = |id| self.remote.get(&id).is_some_and(|r| r.latest.health > 0);
        blow_landed(self.history.iter().map(|(k, s)| (SimTime::end_of(*k), s))).map(|(at, target)| (at, there(target)))
    }

    /// Predicted own position at the end of a tick (Netcode Lab ground-truth comparisons).
    pub fn predicted_at(&self, tick: Tick) -> Option<Vec2> {
        self.history_at(tick).map(|s| s.pos)
    }

    /// Fault injection for the Netcode Lab: pin the input margin (e.g. to 0) instead of
    /// letting the control loop steer it.
    pub fn set_margin_override(&mut self, margin: Option<f64>) {
        self.margin_override = margin;
    }

    /// Draw minions near the own champion blended toward `T_input` (only with collision
    /// proxies on: the blend shows where the proxies are).
    pub fn set_minion_bubble(&mut self, enabled: bool) {
        self.minion_bubble = enabled;
    }

    /// Option A or B for own missiles (D12).
    pub fn set_own_missile_display(&mut self, display: OwnMissileDisplay) {
        self.book.own_display = display;
    }

    pub fn set_collision_proxies(&mut self, enabled: bool) {
        self.collision_proxies = enabled;
    }

    /// Remote units for drawing: interpolated on `T_interp`, except minions near the own
    /// champion, which blend toward their `T_input` extrapolation so the minion you bump
    /// into is drawn where you bump into it (03a §5, the minion bubble).
    pub fn remote_render_units(&self, now: f64) -> Vec<RemoteRender> {
        let (Some(t_interp), Some(t_input)) = (self.interp_time(now), self.input_time(now)) else {
            return Vec::new();
        };
        let own = self.own_render_position(now);
        self.remote
            .values()
            .filter_map(|track| {
                let interp = interpolate(&track.samples, t_interp)?;
                let mut pos = interp;
                if self.collision_proxies && self.minion_bubble && track.latest.kind == UnitKind::Minion {
                    let w = own.map_or(0.0, |o| smoothstep(BUBBLE_OUTER, BUBBLE_INNER, interp.distance(o)));
                    if w > 0.0 {
                        pos = interp.lerp(track.extrapolate(t_input), w);
                    }
                }
                let (windup_slot, windup_variant) =
                    self.remote_casts.get(&track.latest.id).map_or((0, 0), |c| (c.3, c.4));
                let windup = self.remote_casts.get(&track.latest.id).and_then(|&(at, fire, dir, ..)| {
                    let t = if track.latest.team == self.team { t_interp } else { t_input } * SUBTICKS as f64;
                    let p = (t - at.0 as f64) / (fire.0 - at.0).max(1) as f64;
                    (0.0..1.0).contains(&p).then_some((p as f32, dir))
                });
                let l = &track.latest;
                let own_dash = self.track_dash(track);
                let hauls = l
                    .champion
                    .and_then(|c| c.ability(windup_slot))
                    .is_some_and(|a| matches!(a.effect_of(windup_variant), mftr_sim::ability::Effect::HaulIn(_)));
                Some(RemoteRender {
                    id: l.id,
                    kind: l.kind,
                    team: l.team,
                    collision_radius: l.collision_radius as f32,
                    pos,
                    windup,
                    windup_slot,
                    windup_variant,
                    champion: l.champion,
                    minion: l.minion,
                    monster: l.monster,
                    ward: l.ward,
                    augments: l.augments,
                    gameplay_radius: track.gameplay_radius(),
                    health: l.health as f32,
                    max_health: l.max_health as f32,
                    shield: l.shield as f32,
                    level: l.level,
                    attacking: l.attacking,
                    stunned: l.stunned,
                    rooted: l.rooted,
                    dashing: l.dashing,
                    own_dash: own_dash.filter(|_| !hauls),
                    hauling: own_dash.is_some() && hauls,
                    slowed: l.slowed,
                    encased: l.encased,
                    wounded: l.wounded,
                    burning: l.burning,
                    veiled: l.veiled,
                    kit: l.kit,
                    summon: l.summon,
                    protected: l.protected,
                    recalling: l.recalling,
                    plates: l.plates,
                    facing: mftr_net::msg::facing_from_wire(l.facing),
                    attack_variant: l.attack_variant,
                    recovering: l.recovering,
                    landed: self.blows.get(&l.id).is_some_and(|&(swing, at)| {
                        swing == l.attack_variant && t_input * SUBTICKS as f64 - (at.0 as f64) < BLOW_KNOWN_FOR.0 as f64
                    }),
                })
            })
            .collect()
    }

    /// Missiles to draw this frame, each on its display timeline (03a §7).
    pub fn missiles_render(&self, now: f64) -> Vec<MissileRender> {
        let (Some(t_input), Some(t_interp)) = (self.input_time(now), self.interp_time(now)) else {
            return Vec::new();
        };
        let icpt = self.interceptions();
        self.book.render(t_input, t_interp, now, self.own_radius(), &|k| self.history_at(k), self.world.tick(), &icpt)
    }

    /// Delayed ground areas to draw this frame, each on its display timeline (03a §7).
    pub fn areas_render(&self, now: f64) -> Vec<AreaRender> {
        let (Some(t_input), Some(t_interp)) = (self.input_time(now), self.interp_time(now)) else {
            return Vec::new();
        };
        self.effects.areas(t_input, t_interp, now)
    }

    /// Channeled beams, each stopping where the first enemy on it is drawn.
    pub fn beams_render(&self, now: f64) -> Vec<effects::BeamRender> {
        let (Some(t_input), Some(t_interp)) = (self.input_time(now), self.interp_time(now)) else {
            return Vec::new();
        };
        let mut units: Vec<(UnitId, Team, f32, Vec2)> = self
            .remote_render_units(now)
            .iter()
            .filter(|r| !r.kind.is_structure() && r.kind != mftr_sim::UnitKind::Ward)
            .map(|r| (r.id, r.team, r.collision_radius, r.pos))
            .collect();
        if let Some(p) = self.own_render_position(now) {
            units.push((self.unit, self.team, self.own_radius(), p));
        }
        self.effects.beams(t_input, t_interp, &units)
    }

    /// Basic-attack bolts in flight, aimed at wherever their targets are drawn.
    pub fn bolts_render(&self, now: f64) -> Vec<BoltRender> {
        let (Some(t_input), Some(t_interp)) = (self.input_time(now), self.interp_time(now)) else {
            return Vec::new();
        };
        let remotes = self.remote_render_units(now);
        let own = self.own_render_position(now);
        let drawn = |id: UnitId| {
            if id == self.unit { own } else { remotes.iter().find(|r| r.id == id).map(|r| r.pos) }
        };
        self.effects.bolts(t_input, t_interp, &drawn)
    }

    /// Other units as last reconstructed from a snapshot: `(tick, units)` (tests, debugging).
    pub fn reconstructed(&self) -> Option<(Tick, &BTreeMap<UnitId, RemoteUnit>)> {
        self.reconstructed.back().map(|(t, m)| (*t, m))
    }

    /// Confirmed damage since the last call (floating numbers).
    /// The recap of the own champion's latest death (01 §13).
    pub fn last_recap(&self) -> Option<&recap::DeathRecap> {
        self.last_recap.as_ref()
    }

    /// Ask the server about `unit` for the inspect window (01 §13), as a packet to send.
    pub fn inspect_packet(&mut self, unit: UnitId) -> Vec<u8> {
        let h = self.header();
        let bytes = msg::encode_client(&h, &ClientMessage::Inspect { unit });
        self.finish_packet(bytes)
    }

    /// A ping for the team (17 §8): what, where, on which unit (the server says who sent it).
    pub fn ping_packet(&mut self, kind: mftr_sim::ping::PingKind, at: Vec2, target: Option<UnitId>) -> Vec<u8> {
        let h = self.header();
        let bytes = msg::encode_client(&h, &ClientMessage::Ping { kind, at, target });
        self.finish_packet(bytes)
    }

    /// The latest answer about an inspected unit (whichever was asked about last).
    pub fn inspected(&self) -> Option<&msg::UnitInfo> {
        self.inspected.as_ref()
    }

    /// The latest scoreboard: the match clock and every champion's score.
    pub fn scoreboard(&self) -> Option<&msg::Scoreboard> {
        self.scoreboard.as_ref()
    }

    pub fn horde(&self) -> Option<&msg::HordeStatus> {
        self.horde.as_ref()
    }

    pub fn take_combat_text(&mut self) -> Vec<CombatText> {
        std::mem::take(&mut self.combat_text)
    }

    /// Whose ability `unit`'s casts from `slot` are, if they aren't its own champion's.
    pub fn lender(&self, unit: UnitId, slot: u8) -> Option<ChampionId> {
        if slot != 3 {
            return None;
        }
        let own = self.own_state_now().filter(|_| unit == self.unit).and_then(|s| s.kit.stolen.filter(|_| s.kit.spent));
        own.or_else(|| self.lenders.get(&unit).copied())
    }

    /// Instant casts since the last call (see `instant_casts`).
    /// A dash too short to be seen in any snapshot is known only from this.
    pub fn take_instant_casts(&mut self) -> Vec<(UnitId, u8, u8, Option<SimTime>)> {
        std::mem::take(&mut self.instant_casts)
    }

    /// Item actives used since the last call: `(unit, item, point)`.
    pub fn take_item_uses(&mut self) -> Vec<(UnitId, u8, Vec2)> {
        std::mem::take(&mut self.item_uses)
    }

    /// Veils to draw now: `(owner, ours, center, radius, progress)`, progress from 0 when the
    /// cloud forms to 1 when it fades (drawn at the time remote units are).
    pub fn veils_render(&self, now: f64) -> Vec<(UnitId, bool, Vec2, f32, f32)> {
        let Some(t) = self.interp_time(now) else { return Vec::new() };
        self.veils
            .iter()
            .filter(|v| t >= v.4 && t < v.5)
            .map(|&(owner, team, center, radius, from, until)| {
                (owner, team == self.team, center, radius, ((t - from) / (until - from).max(1e-3)) as f32)
            })
            .collect()
    }

    /// Strikes being wound up, ours and others', where they will land. Like every other threat,
    /// an enemy's are on the input timeline: when one shows full, it lands on us.
    pub fn strikes_render(&self, now: f64) -> Vec<StrikeRender> {
        let mut out = Vec::new();
        let strike = |c: ChampionId, slot: u8, v: u8| match c.ability(slot)?.effect_of(v) {
            mftr_sim::ability::Effect::Strike(s) => Some(s),
            _ => None,
        };
        let (Some(t_input), Some(t_interp)) = (self.input_time(now), self.interp_time(now)) else { return out };
        // One from a planted anchor falls round the anchor, whoever swings it.
        let anchor = |unit: UnitId| {
            let own = (unit == self.unit).then(|| self.own_state_now()?.kit.planted()).flatten();
            let seen = self.fixtures.iter().rev().find(|k| k.f.kind == FixtureKind::Anchor && k.f.owner == unit);
            own.map(|(at, _)| at).or(seen.map(|k| k.f.a))
        };
        let mut push = |unit, side, c: ChampionId, (slot, variant), pos: Vec2, dir: Vec2, t: f64, fire: SimTime| {
            let Some(s) = strike(c, slot, variant) else { return };
            let planted = mftr_sim::ability::variant::effect(variant) == mftr_sim::ability::variant::EMPOWERED
                && matches!(c.def().passive, mftr_sim::items::Passive::DeadWeight { .. });
            let pos = if planted { anchor(unit).unwrap_or(pos) } else { pos };
            let (fire, whole) = (fire.as_ticks(), (s.windup.0 as f64 / SUBTICKS as f64).max(1e-3));
            let progress = (1.0 - (fire - t) / whole) as f32;
            if !(0.0..1.0).contains(&progress) {
                return;
            }
            out.push(StrikeRender {
                unit,
                slot,
                variant,
                side,
                // It steps into the blow: what's left of the step is still ahead.
                at: pos + dir * (s.step * (1.0 - progress)),
                dir,
                shape: s.shape,
                sweet: s.sweet.map(|w| w.shape),
                progress,
                hard_cc: s.cc.is_hard() || s.sweet.is_some_and(|w| w.cc.is_hard()),
            });
        };
        if let (Some(p), Some(st)) = (self.own_render_position(now), self.own_state_now())
            && let Some(c) = st.cast
        {
            let side = missiles::Side::Own;
            let whose = self.lender(self.unit, c.slot).unwrap_or(self.champion);
            push(self.unit, side, whose, (c.slot, c.variant), p, c.dir, t_input, c.fire_at);
        }
        for r in self.remote_render_units(now) {
            let Some(&(_, fire, dir, slot, v)) = self.remote_casts.get(&r.id) else { continue };
            let Some(c) = self.lender(r.id, slot).or(r.champion) else { continue };
            let (side, t) =
                if r.team == self.team { (missiles::Side::Ally, t_interp) } else { (missiles::Side::Enemy, t_input) };
            push(r.id, side, c, (slot, v), r.pos, dir, t, fire);
        }
        out
    }

    /// Walls, tunnels and mirrors to draw now, with how far each is in coming up (0 to 1) and
    /// in its time (0 to 1). On the input timeline: that's where they stop our own champion.
    pub fn fixtures_render(&self, now: f64) -> Vec<FixtureRender> {
        let Some(t) = self.input_time(now) else { return Vec::new() };
        // Our own anchor is in our hands as soon as we pick it up.
        let planted = self.own_state_now().and_then(|s| s.kit.planted());
        let stowed = |f: &Fixture| {
            f.kind == FixtureKind::Anchor
                && f.owner == self.unit
                && planted.is_none_or(|(at, _)| at.distance(f.a) > 1.0)
        };
        let all: Vec<Fixture> = self.fixtures.iter().map(|k| k.f).collect();
        let at = SimTime((t.max(0.0) * SUBTICKS as f64) as u64);
        self.fixtures
            .iter()
            .filter(|o| t < o.f.until.as_ticks() && !stowed(&o.f))
            .map(|&Known { f, key, .. }| {
                let from = f.from.as_ticks();
                FixtureRender {
                    fixture: f,
                    slack: mftr_sim::anchor::slack(&all, &f, at),
                    key,
                    ours: f.team == self.team,
                    own: f.owner == self.unit,
                    until_up: ((from - t) / 30.0) as f32,
                    left: ((f.until.as_ticks() - t) / 30.0) as f32,
                }
            })
            .collect()
    }

    /// Threads to draw now. One on a champion of others' appears when they're drawn where it
    /// caught them; one on our own at once.
    pub fn ties_render(&self, now: f64) -> Vec<TieRender> {
        let (Some(t), Some(seen)) = (self.input_time(now), self.interp_time(now)) else { return Vec::new() };
        let secs = |at: SimTime, t: f64| ((at.as_ticks() - t) / 30.0) as f32;
        self.ties
            .values()
            .filter_map(|&tie| {
                let on_us = tie.has(self.unit);
                let t = if on_us { t } else { seen };
                let up = tie.kind == TieKind::Knot || tie.from.as_ticks() <= t;
                (up && t < tie.until.as_ticks()).then(|| TieRender {
                    tie,
                    ours: tie.team == self.team,
                    on_us,
                    until_up: secs(tie.from, t),
                    left: secs(tie.until, t),
                    haul_in: (tie.haul_at.0 != 0).then(|| secs(tie.haul_at, t)),
                })
            })
            .collect()
    }

    /// Kills and respawns since the last call.
    pub fn take_notices(&mut self) -> Vec<Notice> {
        std::mem::take(&mut self.notices)
    }

    /// The unit under a ground point, for right-click attacks: the closest visible enemy whose
    /// drawn hitbox (plus `slack`) contains the point. Turrets are immune for now.
    pub fn pick_enemy(&self, at: Vec2, slack: f32, now: f64) -> Option<UnitId> {
        self.remote_render_units(now)
            .into_iter()
            .filter(|r| r.team != self.team && !matches!(r.kind, UnitKind::RigTurret | UnitKind::Relic))
            .map(|r| (r.pos.distance(at) - r.gameplay_radius, r.id))
            .filter(|(gap, _)| *gap <= slack)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, id)| id)
    }

    /// For each enemy missile, the earliest predicted contact with another unit of our team
    /// (allied champions and minions as proxies, 03a §7), over the ticks we have predicted.
    fn interceptions(&self) -> BTreeMap<u32, SimTime> {
        let mut out = BTreeMap::new();
        let last = self.world.tick();
        for (id, t) in self.book.tracked.iter().filter(|(_, t)| t.side == Side::Enemy) {
            let m = &t.m;
            let end = m.end_at();
            let mut k = Tick((m.spawn_at.0 / SUBTICKS as u64) as u32 + 1);
            'ticks: while k <= last {
                let s0 = SimTime::end_of(Tick(k.0 - 1));
                if s0 >= end {
                    break;
                }
                let (a, b) = (m.spawn_at.max(s0), end.min(SimTime::end_of(k)));
                let mut best: Option<SimTime> = None;
                for track in self.remote.values() {
                    if track.latest.team != self.team || !track.takes_skillshots() {
                        continue;
                    }
                    let (q0, q1) = (track.pos_at((k.0 - 1) as f64), track.pos_at(k.0 as f64));
                    if let Some(at) = m.first_hit(a, b, s0, q0, q1, track.gameplay_radius()) {
                        best = Some(best.map_or(at, |b: SimTime| b.min(at)));
                    }
                }
                if let Some(at) = best {
                    out.insert(*id, at);
                    break 'ticks;
                }
                k = k.next();
            }
        }
        out
    }

    /// Enemy missiles still in flight, as the player sees them (scripted dodgers).
    pub fn threats(&self, now: f64) -> Vec<Threat> {
        let Some(t_input) = self.input_time(now) else { return Vec::new() };
        self.book.threats(t_input, now, self.own_radius(), &|k| self.history_at(k), self.world.tick())
    }

    /// No own missile or area is still waiting for the server's confirmation.
    pub fn book_is_settled(&self) -> bool {
        self.book.predicted_own.is_empty() && self.effects.predicted_area_count() == 0
    }

    /// The own champion's hitbox (augments can grow or shrink it).
    pub fn own_radius(&self) -> f32 {
        self.world.unit(self.unit).map_or(mftr_sim::world::CHAMPION_GAMEPLAY_RADIUS, |u| u.gameplay_radius)
    }

    pub fn dodge_stats(&self) -> &DodgeStats {
        &self.book.stats
    }

    /// When the last movement told of `unit` ends, if it's a dash it cast.
    fn told_dash(&self, unit: UnitId) -> Option<SimTime> {
        self.dash_moves.get(&unit).filter(|m| m.2).map(|m| m.1)
    }

    /// The end of the dash `track`'s unit cast and is in now ([`RemoteRender::own_dash`]).
    fn track_dash(&self, track: &RemoteTrack) -> Option<SimTime> {
        let l = &track.latest;
        if !l.dashing {
            return None;
        }
        let since = SimTime::at(track.latest_tick, mftr_sim::SubTick::START);
        if self.dash_moves.get(&l.id).is_some_and(|m| m.1 >= since) {
            return self.told_dash(l.id);
        }
        // Nobody told us of it. A step into a blow never is. One that comes out of the fog already
        // moving is most likely dashing, unless it's stunned (a hook's catch).
        (track.came_moving && !l.stunned).then_some(SimTime(0))
    }

    /// When the dash our champion cast and is in now ends ([`RemoteRender::own_dash`]).
    pub fn own_dash(&self) -> Option<SimTime> {
        let s = self.own_state_now()?;
        let d = s.dash.filter(|d| d.mode != mftr_sim::world::DashMode::Haul)?;
        if self.dash_moves.get(&self.unit).is_some_and(|m| m.1 == d.end_at) {
            return self.told_dash(self.unit);
        }
        // Foreseen, not told yet: ours, unless it's the step into a blow being wound up.
        s.cast.is_none().then_some(d.end_at)
    }

    /// Whether our champion is hauling itself in to its anchor ([`RemoteRender::hauling`]).
    pub fn hauling(&self) -> bool {
        let dash = self.own_state_now().and_then(|s| s.dash);
        dash.is_some_and(|d| d.mode == mftr_sim::world::DashMode::Haul)
    }

    /// Own state on the input timeline (cooldowns, cast, stun) for HUD display.
    pub fn own_state_now(&self) -> Option<UnitState> {
        self.history.back().map(|(_, s)| *s)
    }

    /// The latest predicted own state and the tick it is at the end of.
    pub fn own_state_latest(&self) -> Option<(Tick, UnitState)> {
        self.history.back().copied()
    }

    /// The input timeline as a `SimTime` (for comparing against cooldown/stun instants).
    pub fn input_sim_time(&self, now: f64) -> Option<SimTime> {
        self.input_time(now).map(|t| SimTime((t * SUBTICKS as f64) as u64))
    }
}

/// Interpolate between buffered snapshots; hold at the newest, never extrapolate (03a §10.3).
fn interpolate(buf: &VecDeque<(Tick, Vec2)>, t: f64) -> Option<Vec2> {
    let newest = buf.back()?;
    if t >= newest.0.0 as f64 {
        return Some(newest.1);
    }
    let i = buf.iter().position(|(k, _)| k.0 as f64 > t)?;
    if i == 0 {
        return Some(buf[0].1);
    }
    let (ka, pa) = buf[i - 1];
    let (kb, pb) = buf[i];
    if pa.distance(pb) > TELEPORT_DISTANCE * (kb.0 - ka.0) as f32 {
        return Some(pb); // a blink (or a respawn): step, don't smear it across the gap
    }
    let f = ((t - ka.0 as f64) / (kb.0 - ka.0) as f64) as f32;
    Some(pa.lerp(pb, f))
}

fn time_us(now: f64) -> u32 {
    (now * 1e6) as u64 as u32
}

fn rtt_from_echo(now: f64, client_time_us: u32, hold_us: u32) -> f64 {
    let elapsed = time_us(now).wrapping_sub(client_time_us);
    elapsed.saturating_sub(hold_us) as f64 * 1e-6
}
