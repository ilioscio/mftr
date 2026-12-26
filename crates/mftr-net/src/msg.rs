//! Messages and their encoding (M0 subset of 03b §5–§8).
//!
//! Every packet: magic byte, packet header, 2-bit message kind, payload. M0 uses absolute
//! 32-bit ticks and sequence numbers for simplicity. Delta-coding (03b) comes once the
//! formats settle.

use crate::bits::{BitReader, BitWriter, DecodeError};
use crate::content::ContentId;
use crate::delta::{self, UnitUpdate};
use crate::packet::PacketHeader;
use mftr_sim::ability::{Beam, Cc, Damage, DamageKind, LineSkillshot, Pulses, SLOTS};
use mftr_sim::flight::{Burst, Chain, Flight, Split, WallRule};
use mftr_sim::gear::{Fx, Gear};
use mftr_sim::items::INVENTORY;
use mftr_sim::kit::{Kit, SummonKind};
use mftr_sim::map::MapId;
use mftr_sim::ping::{Ping, PingKind};
use mftr_sim::terrain::{Fixture, FixtureKind};
use mftr_sim::world::{
    BufferedCast, DamageOrigin, DashMode, EchoCast, Leash, MAX_PATH, Path, Progress, Recovery, Rules, Tie, TieEnd,
    TieKind, Trade, UNDO,
};
use mftr_sim::{
    Area, AttackWindup, Bolt, Cast, ChampionId, Channel, Command, CommandKind, DashMove, MinionKind, Missile, Order,
    PlayerId, QPoint, SimDuration, SimEvent, SimTime, SubTick, Team, Tick, UnitId, UnitKind, UnitState, Vec2,
};

const MAGIC: u8 = 0x4D; // 'M'

/// Max commands carried per input packet (redundancy window, 03b §4).
pub const MAX_COMMANDS_PER_PACKET: usize = 8;
/// Champion select lists at most this many players (and bench champions).
pub const MAX_LOBBY_SLOTS: usize = 31;
/// Max command reports repeated per snapshot.
pub const MAX_REPORTS_PER_SNAPSHOT: usize = 8;
/// Max reliable events carried per snapshot; the rest wait for the next one (03b §7).
pub const MAX_EVENTS_PER_SNAPSHOT: usize = 32;
/// Bound on units (updates or removals) per snapshot (strict decoding, 03b §11).
pub const MAX_UNITS_PER_SNAPSHOT: usize = 1024;
/// A custom map's text travels in pieces of at most this many bytes (12 §4).
pub const MAP_CHUNK_BYTES: usize = 900;
/// Bound on the queues a server offers (13 §1).
pub const MAX_QUEUES: usize = 64;
/// Bound on a queue's map name, in bytes.
pub const MAX_QUEUE_NAME: usize = 48;
/// Bound on why the server refused a brought champion file (D83), in bytes.
pub const MAX_REFUSAL: usize = 160;

#[derive(Clone, Debug, PartialEq)]
pub enum ClientMessage {
    Hello {
        protocol: u16,
        client_time_us: u32,
        /// Preferred champion (the server may assign another when none is asked for).
        champion: Option<ChampionId>,
        /// A session token from an earlier Welcome: take that champion back (reconnect).
        /// 0 = a new player.
        resume: u64,
        /// Watch instead of play: full vision, no unit.
        spectate: bool,
        /// The queue to play (13 §2), an index into the server's `Queues`; `None` asks for
        /// them (a server with a single queue places the player in it).
        queue: Option<u8>,
        /// The custom roster this client has loaded (`champions::roster_hash`; 0 = none). A
        /// server with customs answers any other with its `Roster` first (CR1d).
        roster: u64,
    },
    /// The `player` field of each command is ignored by the server (taken from the connection).
    Input {
        client_time_us: u32,
        /// Highest event sequence received in order (cumulative ack for the events channel).
        event_ack: u32,
        /// Tick of the newest snapshot the client fully reconstructed (its delta baseline,
        /// 03b §6); 0 = none yet.
        snapshot_ack: u32,
        commands: Vec<Command>,
    },
    Bye,
    /// Champion select (M2 slice 5).
    Lobby(LobbyAction),
    /// A custom map's text, or one of the server's champion files (`Roster`), by its hash, from
    /// byte `have` on (the client has the bytes before it).
    MapRequest {
        hash: ContentId,
        have: u32,
    },
    /// A ping for the team (17 §8): what, where, on which unit.
    Ping {
        kind: PingKind,
        at: Vec2,
        target: Option<UnitId>,
    },
    /// A piece of the champion file this player brings to champion select (D83): `total`
    /// bytes in all, this piece from byte `offset`. The server says in `LobbyState::upload`
    /// how much it has, and the client sends on from there.
    Upload {
        /// The whole file's content id: a new id starts a new upload.
        file: ContentId,
        total: u32,
        offset: u32,
        bytes: Vec<u8>,
    },
    /// The details of a unit for the inspect window (01 §13), asked a few times a second while
    /// it's open; the server answers with `Inspect` if the unit is visible to the asker.
    Inspect {
        unit: UnitId,
    },
}

/// What a player can do in champion select (ARAM all-random, 06 §2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LobbyAction {
    /// Trade the current champion for a random unused one; it goes to the team bench.
    Reroll,
    /// Swap with a champion on the team bench.
    Take(ChampionId),
    Ready(bool),
    /// Vote for how well the bots play (co-op, 17 §9): a tier, 0–3 (Recruit to Nightmare).
    Bots(u8),
}

/// The bots' tier in a co-op champion select (17 §9): the most-voted (a tie goes to the easier),
/// the votes for each tier, and our own vote.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BotsChoice {
    pub tier: u8,
    pub votes: [u8; 4],
    pub mine: Option<u8>,
}

/// One player in champion select.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LobbySlot {
    pub player: PlayerId,
    pub team: Team,
    /// `None`: a champion a player brought that this client hasn't loaded yet (D83).
    pub champion: Option<ChampionId>,
    pub rerolls: u8,
    pub ready: bool,
    pub bot: bool,
    /// The player brought this champion (D83).
    pub brought: bool,
}

/// The champion file this player is bringing (D83): how many bytes the server has, and why
/// it refused the file (empty when it didn't).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UploadState {
    /// The file it's about (all zero: none yet).
    pub file: ContentId,
    pub have: u32,
    pub refusal: String,
}

/// Champion select as the receiving player sees it.
#[derive(Clone, Debug, PartialEq)]
pub struct LobbyState {
    pub you: PlayerId,
    pub slots: Vec<LobbySlot>,
    /// Each team's bench of rerolled champions (only the own team's is sent).
    pub bench: Vec<ChampionId>,
    /// Milliseconds until the match starts (`midgame`: until we join it).
    pub starts_in_ms: u32,
    /// What's being played, and on which map (by name).
    pub mode: GameMode,
    pub map: String,
    /// A pick (Classic, 13 §3): `LobbyAction::Take` takes any champion the team doesn't have.
    /// Else all random: rerolls, and `Take` swaps with the bench.
    pub pick: bool,
    /// Joining a match in progress (13 §3): only our own slot is ours to change; the match
    /// goes on meanwhile.
    pub midgame: bool,
    /// Co-op: how well the bots will play, and the votes (17 §9). `None` in Versus.
    pub bots: Option<BotsChoice>,
    /// Players may bring their own champions here (D83).
    pub bring: bool,
    /// The price budget applies to them (a host may lift it: `--champion-budget off`).
    pub budget: bool,
    /// The champion files players brought (content id and length), after the server's own in
    /// wire order: a client fetches the ones it lacks with `MapRequest`.
    pub brought: Vec<(ContentId, u32)>,
    pub upload: UploadState,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimeEcho {
    pub client_time_us: u32,
    /// How long the server held the client's packet before replying.
    pub hold_us: u32,
}

/// Where and when the server actually applied a command, and how early it arrived (03a §10.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CommandReport {
    pub seq: u32,
    pub applied_tick: Tick,
    pub applied_sub: SubTick,
    /// Arrival lead in microseconds, quantized to 0.5 ms on the wire. Negative = late.
    pub lead_us: i32,
}

/// Another unit, quantized. Carries what the client needs to interpolate it and to use it as
/// a collision proxy on the input timeline (03a §5): where it's heading and how fast.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RemoteUnit {
    pub id: UnitId,
    pub kind: UnitKind,
    pub team: Team,
    pub pos: QPoint,
    /// Current heading (detour waypoint first), if moving.
    pub target: Option<QPoint>,
    /// Units per second (10 bits on the wire).
    pub speed: u16,
    /// Collision radius in whole units (8 bits).
    pub collision_radius: u8,
    /// Hitbox radius in whole units (8 bits): targeting and skillshot hits.
    pub gameplay_radius: u8,
    /// A structure that can't be hurt yet (an earlier one in its lane still stands).
    pub protected: bool,
    /// A champion channeling a recall home.
    pub recalling: bool,
    /// A turret's plates left (3 bits).
    pub plates: u8,
    pub champion: Option<ChampionId>,
    /// A minion's kind (2 bits, minions only): which model the client draws (A5).
    pub minion: Option<MinionKind>,
    /// A jungle monster's kind (4 bits, monsters only).
    pub monster: Option<mftr_sim::jungle::MonsterKind>,
    /// A ward's kind (1 bit, wards only).
    pub ward: Option<mftr_sim::wards::WardKind>,
    /// Held augments (ARAM: Mayhem): shown as indicators above the health bar (06 §3).
    pub augments: [u8; mftr_sim::augments::SLOTS],
    /// Whole health points (16 bits each): confirmed values only (03a §7).
    pub health: u16,
    pub max_health: u16,
    pub shield: u16,
    /// Champion level (1–18; 0 for other units).
    pub level: u8,
    /// Status flags for display (windup animations, CC indicators).
    pub casting: bool,
    pub attacking: bool,
    pub stunned: bool,
    pub rooted: bool,
    pub dashing: bool,
    pub slowed: bool,
    /// In an ability's follow-through (10 §4.1).
    pub recovering: bool,
    /// Item effects shown over the unit (18): in stasis, under Wounds, burning.
    pub encased: bool,
    pub wounded: bool,
    pub burning: bool,
    /// Hidden in its veil from the enemy (sent to its own team, which still sees it).
    pub veiled: bool,
    /// What its kit shows to everyone (25).
    pub kit: KitView,
    /// A kit's unit: its kind and its owner (an enemy's effigy is sent as the champion it plays,
    /// so for enemies this is `None` and `kind` is `Champion`).
    pub summon: Option<(SummonKind, UnitId)>,
    /// Basic attacks started, modulo 4: picks the attack animation (10 §5.2).
    pub attack_variant: u8,
    /// Facing angle, 10 bits (see [`facing_to_wire`]).
    pub facing: u16,
}

/// What anyone who sees a unit sees of its kit (25).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct KitView {
    /// A guard is up: abilities thrown at it are answered.
    pub guarding: bool,
    /// In its ultimate's form.
    pub formed: bool,
    /// Over walls and units.
    pub flying: bool,
    /// Inside an ally.
    pub riding: bool,
    /// Its next Q, W or E is white-hot.
    pub hot: bool,
    /// It rises for the enemy if it dies now.
    pub doomed: bool,
    /// Braced: it takes less, and stores it.
    pub bracing: bool,
    /// Rings on it (`Passive::Resonance`, up to 7).
    pub rings: u8,
    /// Whose ultimate it holds instead of its own; `spent` once that was cast.
    pub loot: Option<ChampionId>,
    pub spent: bool,
}

impl KitView {
    pub fn of(u: &mftr_sim::Unit, now: SimTime) -> KitView {
        let k = &u.state.kit;
        let passive = u.champion.map_or(mftr_sim::items::Passive::None, |c| c.def().passive);
        KitView {
            guarding: k.guarding(now),
            formed: k.formed(now),
            flying: k.flying(now),
            riding: k.riding(now),
            bracing: k.bracing(now),
            hot: k.empowers(passive, now),
            doomed: k.doom_until > now,
            rings: if k.rings_until > now { k.rings.min(7) } else { 0 },
            loot: k.stolen,
            spent: k.spent,
        }
    }

    /// `u`'s as others see it: a double's hands glow as its owner's do.
    pub fn seen(u: &mftr_sim::Unit, units: &[mftr_sim::Unit], now: SimTime) -> KitView {
        let own = KitView::of(u, now);
        let Some(s) = u.summon.filter(|s| s.kind == SummonKind::Effigy) else { return own };
        let Some(o) = units.iter().find(|o| o.id == s.owner) else { return own };
        let o = KitView::of(o, now);
        KitView { hot: o.hot, loot: o.loot, spent: o.spent, ..own }
    }
}

/// Facing for display, quantized to 1024 steps (0.35°) for other units (10 §3). Server only:
/// the quantization uses `atan2`, which is fine because nothing simulates with the result.
pub fn facing_to_wire(facing: Vec2) -> u16 {
    let turns = facing.y.atan2(facing.x) / std::f32::consts::TAU;
    ((turns.rem_euclid(1.0) * 1024.0).round() as u16) & 1023
}

/// The facing angle in radians (counter-clockwise from +x, in game coordinates).
pub fn facing_from_wire(q: u16) -> f32 {
    (q & 1023) as f32 / 1024.0 * std::f32::consts::TAU
}

/// One champion on the scoreboard (the Tab breakdown, 01 §13).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScoreRow {
    pub unit: UnitId,
    pub champion: ChampionId,
    pub team: Team,
    pub bot: bool,
    pub level: u8,
    pub kills: u16,
    pub deaths: u16,
    pub assists: u16,
    /// Minions killed (last hits).
    pub cs: u16,
    /// Damage dealt to enemy champions this match (in Horde to every enemy), their shields'
    /// share included.
    pub damage: u32,
    pub items: [u8; INVENTORY],
    pub augments: [u8; mftr_sim::augments::SLOTS],
    /// Tenths of a second until it respawns; 0 while alive.
    pub respawn_ds: u16,
    /// The F utility spell (`ability::SPELL_*`, 2 bits).
    pub spell_f: u8,
}

/// The match as a whole: when it began (the clock) and every champion's score. Sent with a
/// snapshot about once a second, to players and spectators alike.
#[derive(Clone, Debug, PartialEq)]
pub struct Scoreboard {
    pub started_at: SimTime,
    /// Turrets each team has destroyed (blue's, red's).
    pub towers: [u8; 2],
    pub rows: Vec<ScoreRow>,
}

/// Most rows a scoreboard carries.
pub const MAX_SCORE_ROWS: usize = 16;

/// Compact authoritative Horde progress. Repeated even when crowded packets defer the
/// scoreboard or distant units, so a reconnect or lost packet can't hide a wave transition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HordeStatus {
    pub wave: u32,
    pub cleared: u32,
    pub enemies: u16,
    pub incoming: u16,
    pub next_wave_at: Option<SimTime>,
    pub boss: Option<(UnitId, u16, u16)>,
    pub base: (u16, u16),
    pub won: bool,
    pub ended: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot {
    pub tick: Tick,
    /// Server time elapsed since the end of `tick` when this snapshot was sent.
    pub since_tick_us: u32,
    pub time_echo: Option<TimeEcho>,
    /// Highest command sequence received from this client.
    pub last_cmd_seq: u32,
    pub reports: Vec<CommandReport>,
    /// The receiving client's own unit, lossless (03b §6).
    pub own: Option<(UnitId, UnitState)>,
    /// The snapshot `others` is relative to (a tick the client reported); `None` = full.
    pub baseline: Option<Tick>,
    /// Other units that changed since the baseline (all of them without one).
    pub others: Vec<UnitUpdate>,
    /// Units in the baseline that are no longer visible (or gone).
    pub removed: Vec<UnitId>,
    /// Reliable ordered events `(seq, event)`, repeated until acknowledged (03b §7).
    pub events: Vec<(u32, SimEvent)>,
    /// The scoreboard, about once a second.
    pub scoreboard: Option<Box<Scoreboard>>,
    pub horde: Option<HordeStatus>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ServerMessage {
    Welcome {
        player: PlayerId,
        unit: UnitId,
        /// Own team: missile sides (own/ally/enemy) and ally/enemy display.
        team: Team,
        /// The map both sides simulate on (walls, brush, pathing).
        map: MapId,
        /// Own champion and respawn point (prediction rebuilds the unit from these).
        champion: ChampionId,
        home: Vec2,
        /// Match rules prediction applies too (passive gold, ranks).
        rules: Rules,
        tick: Tick,
        tick_hz: u8,
        since_tick_us: u32,
        time_echo: TimeEcho,
        /// Present this token in a later Hello to take the champion back (reconnect).
        token: u64,
        /// Watching: no own unit, full vision.
        spectator: bool,
        /// What the server runs (shown in the client's server list).
        mode: GameMode,
        /// A custom map (`map` is `MapId::Custom`): its text's hash and length, to download
        /// with `MapRequest` (12 §4).
        map_spec: Option<(ContentId, u32)>,
    },
    Snapshot(Box<Snapshot>),
    Reject {
        reason: RejectReason,
    },
    /// Champion select, sent a few times a second until the match starts.
    Lobby(Box<LobbyState>),
    /// A piece of a custom map's text (`total` bytes in all), answering a `MapRequest`.
    MapChunk {
        hash: ContentId,
        total: u32,
        offset: u32,
        bytes: Vec<u8>,
    },
    /// What the server offers (13 §1), answering a Hello without a queue.
    Queues(Vec<QueueInfo>),
    /// A unit's details, answering `ClientMessage::Inspect`.
    Inspect(Box<UnitInfo>),
    /// The match's custom champions (CR1d, D83), answering a Hello whose `roster` isn't
    /// theirs: each champion file's content id and length, in wire order (wire numbers 10 and
    /// up: the server's own, then those its players brought). The client fetches them with
    /// `MapRequest`, loads them, and says hello again. `budget`: whether the price budget
    /// applies to them (a host may lift it for players' own, D83).
    Roster {
        files: Vec<(ContentId, u32)>,
        host: u8,
        budget: bool,
    },
}

/// One unit's details for the inspect window (01 §13): its live stats, inventory, augments and
/// what's on it right now. Whole numbers, as shown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnitInfo {
    pub unit: UnitId,
    pub attack_damage: u16,
    pub ability_power: u16,
    pub armor: u16,
    pub magic_resist: u16,
    /// Attacks per second × 1000 (0: no basic attack).
    pub attack_speed_milli: u16,
    pub attack_range: u16,
    pub move_speed: u16,
    pub ability_haste: u16,
    /// Health per second × 10.
    pub health_regen_tenths: u16,
    /// Percent of basic-attack damage returned as health.
    pub life_steal_pct: u8,
    pub items: [u8; INVENTORY],
    pub augments: [u8; mftr_sim::augments::SLOTS],
    /// Stat Anvil steps kept, per `anvils::STATS`.
    pub anvils: [u16; 8],
    pub effects: Vec<InfoEffect>,
}

/// Most effects an `UnitInfo` carries.
pub const MAX_INFO_EFFECTS: usize = 16;

/// Something on a unit right now: what, for how long (tenths of a second left; 0 = while it
/// lasts) and how much (a slow's percent, a shield's points, stacks, plates…).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InfoEffect {
    pub kind: InfoEffectKind,
    pub tenths: u16,
    pub value: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InfoEffectKind {
    Stunned = 0,
    Rooted = 1,
    /// `value`: percent slower.
    Slowed = 2,
    /// `value`: points absorbed.
    Shield = 3,
    /// Drinking a potion: `value` health a second.
    Potion = 4,
    Recalling = 5,
    /// The next basic attack is empowered (Sheen's kind).
    Spellblade = 6,
    /// The jungle buffs (Azure Warden, Ember Brute).
    Insight = 7,
    Cinder = 8,
    /// A structure that can't be hurt while an earlier one in its lane stands.
    Protected = 9,
    /// A turret's plates left (`value`).
    Plates = 10,
    /// A structure that takes `value` percent of champions' damage (less: fortified; more:
    /// backdoored).
    ChampionDamage = 11,
    /// Spellhunger's ability power stacks (`value`).
    Stacks = 12,
    /// Dead: `tenths` until it respawns.
    Dead = 13,
    /// A Horde wave's boss.
    Boss = 14,
    /// What a one-lane mode makes of a champion's attacks and abilities: `value` percent dealt.
    ModeDealt = 15,
    /// The same for what champions' attacks and abilities deal to it.
    ModeTaken = 16,
}

impl InfoEffectKind {
    pub const ALL: [InfoEffectKind; 17] = [
        InfoEffectKind::Stunned,
        InfoEffectKind::Rooted,
        InfoEffectKind::Slowed,
        InfoEffectKind::Shield,
        InfoEffectKind::Potion,
        InfoEffectKind::Recalling,
        InfoEffectKind::Spellblade,
        InfoEffectKind::Insight,
        InfoEffectKind::Cinder,
        InfoEffectKind::Protected,
        InfoEffectKind::Plates,
        InfoEffectKind::ChampionDamage,
        InfoEffectKind::Stacks,
        InfoEffectKind::Dead,
        InfoEffectKind::Boss,
        InfoEffectKind::ModeDealt,
        InfoEffectKind::ModeTaken,
    ];

    pub fn from_u8(v: u8) -> Option<Self> {
        Self::ALL.get(v as usize).copied()
    }
}

/// One queue a server offers: a mode on a map, Versus or Co-op vs bots, and how busy it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueueInfo {
    pub mode: GameMode,
    /// Humans on blue against bots on red (else Versus: humans on both teams).
    pub coop: bool,
    /// The map's name (at most `MAX_QUEUE_NAME` bytes).
    pub map: String,
    /// Humans playing it, and the matches they're in.
    pub humans: u16,
    pub matches: u16,
}

/// The kind of game a server runs (its scenario).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GameMode {
    #[default]
    Empty = 0,
    Minions = 1,
    Dodge = 2,
    Duel = 3,
    Aram = 4,
    Mayhem = 5,
    Hyper = 6,
    /// M4: Classic 5v5 on Crossroads.
    Classic = 7,
    Horde = 8,
}

impl GameMode {
    pub fn from_u8(v: u8) -> Option<Self> {
        Some(match v {
            0 => GameMode::Empty,
            1 => GameMode::Minions,
            2 => GameMode::Dodge,
            3 => GameMode::Duel,
            4 => GameMode::Aram,
            5 => GameMode::Mayhem,
            6 => GameMode::Hyper,
            7 => GameMode::Classic,
            8 => GameMode::Horde,
            _ => return None,
        })
    }

    /// For players: "ARAM", "Duel Sandbox", ...
    pub fn label(self) -> &'static str {
        match self {
            GameMode::Empty => "Open sandbox",
            GameMode::Minions => "Minion sandbox",
            GameMode::Dodge => "Dodge rig",
            GameMode::Duel => "Duel Sandbox",
            GameMode::Aram => "ARAM",
            GameMode::Mayhem => "ARAM: Mayhem",
            GameMode::Hyper => "ARAM: Mayhem (Hyper)",
            GameMode::Classic => "Classic 5v5",
            GameMode::Horde => "Mayhem: Horde",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RejectReason {
    ProtocolMismatch = 0,
    ServerFull = 1,
    /// Every match of the queue is full and the server runs as many as it may (13 §2).
    ServerBusy = 2,
    /// A spectator asked to watch a queue nobody is playing.
    NothingToWatch = 3,
    /// Whoever hosts this server has stopped (13 §10). The only one sent to players already in.
    Closing = 4,
}

// ---- encoding helpers -------------------------------------------------------------------

fn write_qpoint(w: &mut BitWriter, q: QPoint) {
    w.write_u16(q.x);
    w.write_u16(q.y);
}

fn read_qpoint(r: &mut BitReader) -> Result<QPoint, DecodeError> {
    Ok(QPoint { x: r.read_u16()?, y: r.read_u16()? })
}

fn write_command(w: &mut BitWriter, c: &Command) {
    w.write_u32(c.seq);
    w.write_u32(c.tick.0);
    w.write(c.sub.get() as u64, 6);
    match c.kind {
        CommandKind::MoveTo(q) => {
            w.write(0, 4);
            write_qpoint(w, q);
        }
        CommandKind::Stop => w.write(1, 4),
        CommandKind::Cast { slot, target } => {
            w.write(2, 4);
            w.write(slot as u64, 3);
            write_qpoint(w, target);
        }
        CommandKind::Attack(id) => {
            w.write(3, 4);
            w.write_u32(id.0);
        }
        CommandKind::AttackMove(q) => {
            w.write(4, 4);
            write_qpoint(w, q);
        }
        CommandKind::LevelUp(slot) => {
            w.write(5, 4);
            w.write(slot as u64, 2);
        }
        CommandKind::Buy(item) => {
            w.write(6, 4);
            w.write_u8(item);
        }
        CommandKind::Sell(slot) => {
            w.write(7, 4);
            w.write(slot as u64, 3);
        }
        CommandKind::Undo => w.write(8, 4),
        CommandKind::PickAugment(choice) => {
            w.write(9, 4);
            w.write(choice as u64, 2);
        }
        CommandKind::RerollAugment(choice) => {
            w.write(10, 4);
            w.write(choice as u64, 2);
        }
        CommandKind::UseItem(slot) => {
            w.write(11, 4);
            w.write(slot as u64, 3);
        }
        CommandKind::BuyAnvil => w.write(12, 4),
        CommandKind::PickAnvil(choice) => {
            w.write(13, 4);
            w.write(choice as u64, 2);
        }
        CommandKind::Recall => w.write(14, 4),
        // 15: the extended commands (a 4-bit sub-kind follows).
        CommandKind::ChooseSpell(spell) => {
            w.write(15, 4);
            w.write(0, 4);
            w.write(spell as u64, 2);
        }
        CommandKind::UseTrinket(q) => {
            w.write(15, 4);
            w.write(1, 4);
            write_qpoint(w, q);
        }
        CommandKind::UseItemAt { slot, target } => {
            w.write(15, 4);
            w.write(2, 4);
            w.write(slot as u64, 3);
            write_qpoint(w, target);
        }
        CommandKind::ChooseTrinket(k) => {
            w.write(15, 4);
            w.write(3, 4);
            w.write(k as u64, 2);
        }
        CommandKind::SwapItems { a, b } => {
            w.write(15, 4);
            w.write(4, 4);
            w.write(a as u64, 3);
            w.write(b as u64, 3);
        }
    }
}

fn read_command(r: &mut BitReader) -> Result<Command, DecodeError> {
    let seq = r.read_u32()?;
    let tick = Tick(r.read_u32()?);
    let sub = SubTick::new(r.read(6)? as u8);
    let kind = match r.read(4)? {
        0 => CommandKind::MoveTo(read_qpoint(r)?),
        1 => CommandKind::Stop,
        2 => {
            let slot = r.read(3)? as u8;
            if slot as usize >= SLOTS {
                return Err(DecodeError::Invalid("ability slot"));
            }
            CommandKind::Cast { slot, target: read_qpoint(r)? }
        }
        3 => CommandKind::Attack(UnitId(r.read_u32()?)),
        4 => CommandKind::AttackMove(read_qpoint(r)?),
        5 => CommandKind::LevelUp(r.read(2)? as u8),
        6 => CommandKind::Buy(r.read_u8()?),
        7 => CommandKind::Sell(r.read(3)? as u8),
        8 => CommandKind::Undo,
        9 => CommandKind::PickAugment(r.read(2)? as u8),
        10 => CommandKind::RerollAugment(r.read(2)? as u8),
        11 => CommandKind::UseItem(r.read(3)? as u8),
        12 => CommandKind::BuyAnvil,
        13 => CommandKind::PickAnvil(r.read(2)? as u8),
        14 => CommandKind::Recall,
        15 => match r.read(4)? {
            0 => CommandKind::ChooseSpell(r.read(2)? as u8),
            1 => CommandKind::UseTrinket(read_qpoint(r)?),
            2 => CommandKind::UseItemAt { slot: r.read(3)? as u8, target: read_qpoint(r)? },
            3 => CommandKind::ChooseTrinket(r.read(2)? as u8),
            4 => CommandKind::SwapItems { a: r.read(3)? as u8, b: r.read(3)? as u8 },
            _ => return Err(DecodeError::Invalid("command kind")),
        },
        _ => return Err(DecodeError::Invalid("command kind")),
    };
    Ok(Command { player: PlayerId(0), seq, tick, sub, kind })
}

fn write_time(w: &mut BitWriter, t: SimTime) {
    let (ticks, sub) = t.split();
    w.write_u32(ticks);
    w.write(sub as u64, 6);
}

fn read_time(r: &mut BitReader) -> Result<SimTime, DecodeError> {
    let ticks = r.read_u32()?;
    Ok(SimTime::join(ticks, r.read(6)? as u8))
}

fn write_opt_time(w: &mut BitWriter, t: Option<SimTime>) {
    w.write_bool(t.is_some());
    if let Some(t) = t {
        write_time(w, t);
    }
}

fn read_opt_time(r: &mut BitReader) -> Result<Option<SimTime>, DecodeError> {
    Ok(if r.read_bool()? { Some(read_time(r)?) } else { None })
}

fn write_duration(w: &mut BitWriter, d: SimDuration) {
    w.write_u32(d.0.min(u32::MAX as u64) as u32);
}

fn read_duration(r: &mut BitReader) -> Result<SimDuration, DecodeError> {
    Ok(SimDuration(r.read_u32()? as u64))
}

/// A finite f32 (untrusted input never yields NaN or infinities in the sim).
fn read_finite(r: &mut BitReader) -> Result<f32, DecodeError> {
    let v = r.read_f32()?;
    if v.is_finite() { Ok(v) } else { Err(DecodeError::Invalid("non-finite number")) }
}

fn write_vec2(w: &mut BitWriter, v: Vec2) {
    w.write_f32(v.x);
    w.write_f32(v.y);
}

fn read_vec2(r: &mut BitReader) -> Result<Vec2, DecodeError> {
    let v = Vec2::new(r.read_f32()?, r.read_f32()?);
    if v.x.is_finite() && v.y.is_finite() { Ok(v) } else { Err(DecodeError::Invalid("vector")) }
}

fn write_team(w: &mut BitWriter, t: Team) {
    w.write(t as u64, 2);
}

fn read_team(r: &mut BitReader) -> Result<Team, DecodeError> {
    Ok(match r.read(2)? {
        0 => Team::Blue,
        1 => Team::Red,
        2 => Team::Neutral,
        _ => return Err(DecodeError::Invalid("team")),
    })
}

fn write_damage_kind(w: &mut BitWriter, k: DamageKind) {
    w.write(k as u64, 2);
}

fn read_damage_kind(r: &mut BitReader) -> Result<DamageKind, DecodeError> {
    Ok(match r.read(2)? {
        0 => DamageKind::Physical,
        1 => DamageKind::Magic,
        2 => DamageKind::True,
        _ => return Err(DecodeError::Invalid("damage kind")),
    })
}

fn write_cc(w: &mut BitWriter, cc: Cc) {
    match cc {
        Cc::None => w.write(0, 3),
        Cc::Stun(d) => {
            w.write(1, 3);
            write_duration(w, d);
        }
        Cc::Root(d) => {
            w.write(2, 3);
            write_duration(w, d);
        }
        Cc::Knockup(d) => {
            w.write(3, 3);
            write_duration(w, d);
        }
        Cc::Pull { to, hold } => {
            w.write(4, 3);
            w.write_u16(to);
            write_duration(w, hold);
        }
        Cc::Slow { pct, duration } => {
            w.write(5, 3);
            w.write(pct as u64, 7);
            write_duration(w, duration);
        }
        Cc::Push { distance, wall, hold, through } => {
            w.write(6, 3);
            w.write_u16(distance);
            write_duration(w, wall);
            write_duration(w, hold);
            w.write_bool(through);
        }
    }
}

fn read_cc(r: &mut BitReader) -> Result<Cc, DecodeError> {
    Ok(match r.read(3)? {
        0 => Cc::None,
        1 => Cc::Stun(read_duration(r)?),
        2 => Cc::Root(read_duration(r)?),
        3 => Cc::Knockup(read_duration(r)?),
        4 => Cc::Pull { to: r.read_u16()?, hold: read_duration(r)? },
        5 => Cc::Slow { pct: r.read(7)? as u8, duration: read_duration(r)? },
        6 => Cc::Push {
            distance: r.read_u16()?,
            wall: read_duration(r)?,
            hold: read_duration(r)?,
            through: r.read_bool()?,
        },
        _ => return Err(DecodeError::Invalid("cc kind")),
    })
}

fn write_line_spec(w: &mut BitWriter, s: &LineSkillshot) {
    write_duration(w, s.windup);
    w.write_f32(s.speed);
    w.write_f32(s.radius);
    w.write_f32(s.range);
    write_damage_kind(w, s.damage.kind);
    w.write_f32(s.damage.base);
    w.write_f32(s.damage.ad_ratio);
    w.write_f32(s.damage.ap_ratio);
    write_cc(w, s.cc);
    write_flight(w, &s.flight);
}

/// How a missile flies (25 §4.2): one bit when it's straight and ends at its first hit.
fn write_flight(w: &mut BitWriter, f: &Flight) {
    w.write_bool(!f.is_none());
    if f.is_none() {
        return;
    }
    for b in [f.pierce, f.to_point, f.returns, f.grapple] {
        w.write_bool(b);
    }
    write_f32_0(w, f.bow);
    write_f32_0(w, f.accel);
    match f.walls {
        WallRule::Ignore => w.write(0, 2),
        WallRule::Stop => w.write(1, 2),
        WallRule::Bank { times, refill, amp } => {
            w.write(2, 2);
            w.write_u8(times);
            w.write_f32(refill);
            w.write_f32(amp);
        }
        WallRule::Soar { cost } => {
            w.write(3, 2);
            w.write_f32(cost);
        }
    }
    write_f32_0(w, f.split.range);
    write_f32_0(w, f.split.share);
    w.write_bool(f.chain.count > 0);
    if f.chain.count > 0 {
        w.write_u8(f.chain.count);
        w.write_f32(f.chain.reach);
        w.write_f32(f.chain.share);
        w.write_bool(f.chain.again);
    }
    w.write_bool(f.burst != Burst::NONE);
    if f.burst != Burst::NONE {
        w.write_f32(f.burst.radius);
        w.write_f32(f.burst.share);
        write_cc(w, f.burst.cc);
        write_cc(w, f.burst.wall_cc);
    }
}

fn read_flight(r: &mut BitReader) -> Result<Flight, DecodeError> {
    let mut f = Flight::NONE;
    if !r.read_bool()? {
        return Ok(f);
    }
    for b in [&mut f.pierce, &mut f.to_point, &mut f.returns, &mut f.grapple] {
        *b = r.read_bool()?;
    }
    f.bow = read_f32_0(r)?;
    f.accel = read_f32_0(r)?;
    f.walls = match r.read(2)? {
        0 => WallRule::Ignore,
        1 => WallRule::Stop,
        2 => WallRule::Bank { times: r.read_u8()?, refill: read_finite(r)?, amp: read_finite(r)? },
        _ => WallRule::Soar { cost: read_finite(r)? },
    };
    f.split = Split { range: read_f32_0(r)?, share: read_f32_0(r)? };
    if r.read_bool()? {
        f.chain = Chain { count: r.read_u8()?, reach: read_finite(r)?, share: read_finite(r)?, again: r.read_bool()? };
    }
    if r.read_bool()? {
        f.burst = Burst { radius: read_finite(r)?, share: read_finite(r)?, cc: read_cc(r)?, wall_cc: read_cc(r)? };
    }
    if f.accel < 0.0 {
        return Err(DecodeError::Invalid("missile flight"));
    }
    Ok(f)
}

fn write_fixture(w: &mut BitWriter, f: &Fixture) {
    w.write_u32(f.id);
    w.write_u32(f.owner.0);
    write_team(w, f.team);
    write_vec2(w, f.a);
    write_vec2(w, f.b);
    w.write_f32(f.radius);
    write_time(w, f.from);
    write_time(w, f.until);
    w.write(f.slot as u64, 3);
    w.write_u32(f.cast_seq);
    match f.kind {
        FixtureKind::Wall { stops_shots } => {
            w.write(0, 3);
            w.write_bool(stops_shots);
        }
        FixtureKind::Tunnel { speed, shield } => {
            w.write(1, 3);
            w.write_f32(speed);
            w.write_f32(shield);
        }
        FixtureKind::Mirror { reach, amp, uses } => {
            w.write(2, 3);
            w.write_f32(reach);
            w.write_f32(amp);
            w.write_u8(uses);
        }
        FixtureKind::Anchor => w.write(3, 3),
        FixtureKind::Hold => w.write(4, 3),
        FixtureKind::Tide { with_pct, against_pct, out, turned } => {
            w.write(5, 3);
            w.write(with_pct as u64, 7);
            w.write(against_pct as u64, 7);
            w.write_bool(out);
            write_time0(w, turned);
        }
    }
}

fn read_fixture(r: &mut BitReader) -> Result<Fixture, DecodeError> {
    Ok(Fixture {
        id: r.read_u32()?,
        owner: UnitId(r.read_u32()?),
        team: read_team(r)?,
        a: read_vec2(r)?,
        b: read_vec2(r)?,
        radius: read_finite(r)?,
        from: read_time(r)?,
        until: read_time(r)?,
        slot: r.read(3)? as u8,
        cast_seq: r.read_u32()?,
        kind: match r.read(3)? {
            0 => FixtureKind::Wall { stops_shots: r.read_bool()? },
            1 => FixtureKind::Tunnel { speed: read_finite(r)?, shield: read_finite(r)? },
            2 => FixtureKind::Mirror { reach: read_finite(r)?, amp: read_finite(r)?, uses: r.read_u8()? },
            3 => FixtureKind::Anchor,
            4 => FixtureKind::Hold,
            5 => {
                let (with_pct, against_pct) = (r.read(7)?.min(100) as u8, r.read(7)?.min(100) as u8);
                FixtureKind::Tide { with_pct, against_pct, out: r.read_bool()?, turned: read_time0(r)? }
            }
            _ => return Err(DecodeError::Invalid("fixture kind")),
        },
    })
}

fn write_tie(w: &mut BitWriter, t: &Tie) {
    w.write_u32(t.id);
    w.write_u32(t.owner.0);
    write_team(w, t.team);
    w.write(t.slot as u64, 3);
    w.write(t.kind as u64, 2);
    for e in [t.a, t.b] {
        match e {
            TieEnd::Loose => w.write(0, 2),
            TieEnd::Unit(u) => {
                w.write(1, 2);
                w.write_u32(u.0);
            }
            TieEnd::At(p) => {
                w.write(2, 2);
                write_vec2(w, p);
            }
        }
    }
    write_time(w, t.from);
    write_time(w, t.until);
    write_time0(w, t.haul_at);
    w.write_f32(t.len);
    w.write_u8(t.share_pct);
    w.write_bool(t.knot != 0);
    if t.knot != 0 {
        w.write_u32(t.knot);
    }
}

fn read_tie(r: &mut BitReader) -> Result<Tie, DecodeError> {
    let (id, owner, team, slot) = (r.read_u32()?, UnitId(r.read_u32()?), read_team(r)?, r.read(3)? as u8);
    let kind = match r.read(2)? {
        0 => TieKind::Thread,
        1 => TieKind::Friend,
        2 => TieKind::Knot,
        _ => TieKind::Spoke,
    };
    let mut end = || {
        Ok(match r.read(2)? {
            0 => TieEnd::Loose,
            1 => TieEnd::Unit(UnitId(r.read_u32()?)),
            2 => TieEnd::At(read_vec2(r)?),
            _ => return Err(DecodeError::Invalid("thread's end")),
        })
    };
    let (a, b) = (end()?, end()?);
    let (from, until, haul_at) = (read_time(r)?, read_time(r)?, read_time0(r)?);
    let (len, share_pct) = (read_finite(r)?, r.read_u8()?);
    // Its ends as the sim makes them, so nobody has to ask again: somebody at one end at least,
    // or a spot that's waiting.
    let whole = match kind {
        TieKind::Thread => a != TieEnd::Loose || matches!(b, TieEnd::At(_)),
        TieKind::Friend => matches!((a, b), (TieEnd::Unit(_), TieEnd::Unit(_))),
        TieKind::Knot => matches!((a, b), (TieEnd::Loose, TieEnd::At(_))),
        TieKind::Spoke => matches!((a, b), (TieEnd::Unit(_), TieEnd::At(_))),
    };
    if !whole || matches!(a, TieEnd::At(_)) || !(0.0..=MAX_TIE).contains(&len) || share_pct > 100 || until < from {
        return Err(DecodeError::Invalid("thread"));
    }
    let knot = if r.read_bool()? { r.read_u32()? } else { 0 };
    // (What it feeds is the server's to reckon: the client sees the healing.)
    Ok(Tie { id, owner, team, slot, kind, a, b, from, until, haul_at, len, share_pct, feed_pct: 0, knot })
}

/// The longest thread or widest knot a client believes in (`limits` allows 1500).
const MAX_TIE: f32 = 5000.0;

fn read_line_spec(r: &mut BitReader) -> Result<LineSkillshot, DecodeError> {
    let windup = read_duration(r)?;
    let (speed, radius, range) = (read_finite(r)?, read_finite(r)?, read_finite(r)?);
    if speed <= 0.0 {
        return Err(DecodeError::Invalid("missile spec"));
    }
    let kind = read_damage_kind(r)?;
    let damage = Damage { kind, base: read_finite(r)?, ad_ratio: read_finite(r)?, ap_ratio: read_finite(r)? };
    let cc = read_cc(r)?;
    Ok(LineSkillshot { windup, speed, radius, range, damage, cc, flight: read_flight(r)? })
}

fn write_damage(w: &mut BitWriter, d: &Damage) {
    write_damage_kind(w, d.kind);
    w.write_f32(d.base);
    w.write_f32(d.ad_ratio);
    w.write_f32(d.ap_ratio);
}

fn read_damage(r: &mut BitReader) -> Result<Damage, DecodeError> {
    let kind = read_damage_kind(r)?;
    Ok(Damage { kind, base: read_finite(r)?, ad_ratio: read_finite(r)?, ap_ratio: read_finite(r)? })
}

fn write_pulses(w: &mut BitWriter, p: &Pulses) {
    w.write_u8(p.count);
    write_duration(w, p.every);
    w.write_f32(p.share);
    write_cc(w, p.cc);
}

fn read_pulses(r: &mut BitReader) -> Result<Pulses, DecodeError> {
    Ok(Pulses { count: r.read_u8()?, every: read_duration(r)?, share: read_finite(r)?, cc: read_cc(r)? })
}

fn write_channel(w: &mut BitWriter, c: &Channel) {
    w.write_u32(c.id);
    w.write_u32(c.owner.0);
    write_team(w, c.team);
    write_vec2(w, c.origin);
    write_vec2(w, c.dir);
    write_duration(w, c.spec.windup);
    w.write_f32(c.spec.range);
    w.write_f32(c.spec.radius);
    write_duration(w, c.spec.duration);
    write_duration(w, c.spec.every);
    write_damage(w, &c.spec.damage);
    write_cc(w, c.spec.cc);
    write_f32_0(w, c.spec.recoil);
    write_time(w, c.moved);
    write_time(w, c.spawn_at);
    write_time(w, c.end_at);
    w.write_f32(c.power);
    w.write_u32(c.cast_seq);
    w.write(c.slot as u64, 3);
    w.write_u8(c.strikes);
    w.write(c.variant as u64, 3);
}

fn read_channel(r: &mut BitReader) -> Result<Channel, DecodeError> {
    let (id, owner, team) = (r.read_u32()?, UnitId(r.read_u32()?), read_team(r)?);
    let (origin, dir) = (read_vec2(r)?, read_vec2(r)?);
    let windup = read_duration(r)?;
    let (range, radius) = (read_finite(r)?, read_finite(r)?);
    let (duration, every) = (read_duration(r)?, read_duration(r)?);
    if every.0 == 0 {
        return Err(DecodeError::Invalid("beam spec"));
    }
    let (damage, cc) = (read_damage(r)?, read_cc(r)?);
    let spec = Beam { windup, range, radius, duration, every, damage, cc, recoil: read_f32_0(r)? };
    let moved = read_time(r)?;
    Ok(Channel {
        id,
        owner,
        team,
        origin,
        dir,
        spec,
        spawn_at: read_time(r)?,
        end_at: read_time(r)?,
        power: read_finite(r)?,
        cast_seq: r.read_u32()?,
        slot: r.read(3)? as u8,
        strikes: r.read_u8()?,
        variant: r.read(3)? as u8,
        moved,
    })
}

fn write_missile(w: &mut BitWriter, m: &Missile) {
    w.write_u32(m.id);
    w.write_u32(m.owner.0);
    write_team(w, m.team);
    write_vec2(w, m.origin);
    write_vec2(w, m.dir);
    write_line_spec(w, &m.spec);
    write_time(w, m.spawn_at);
    w.write_u32(m.cast_seq);
    w.write_f32(m.power);
    w.write(m.shot as u64, 4);
    w.write(m.slot as u64, 3);
    w.write_u8(m.item);
    w.write(m.variant as u64, 3);
    let turned = m.lean != 0.0 || m.bend != 0.0 || m.leg > 0 || m.pass > 0;
    w.write_bool(turned);
    if turned {
        w.write_f32(m.lean);
        w.write_f32(m.bend);
        w.write_u8(m.leg);
        w.write_u8(m.pass);
    }
}

fn read_missile(r: &mut BitReader) -> Result<Missile, DecodeError> {
    let mut m = Missile {
        id: r.read_u32()?,
        owner: UnitId(r.read_u32()?),
        team: read_team(r)?,
        origin: read_vec2(r)?,
        dir: read_vec2(r)?,
        spec: read_line_spec(r)?,
        spawn_at: read_time(r)?,
        cast_seq: r.read_u32()?,
        power: read_finite(r)?,
        shot: r.read(4)? as u8,
        slot: r.read(3)? as u8,
        item: r.read_u8()?,
        variant: r.read(3)? as u8,
        lean: 0.0,
        bend: 0.0,
        leg: 0,
        pass: 0,
    };
    if r.read_bool()? {
        (m.lean, m.bend, m.leg, m.pass) = (read_finite(r)?, read_finite(r)?, r.read_u8()?, r.read_u8()?);
    }
    Ok(m)
}

/// Event-list record kind for a volley: several missiles from one cast (Multishot) share all
/// fields but the direction and shot index, so one record carries them (06 §3).
const VOLLEY: u64 = 17;
/// Most missiles in one volley record.
const MAX_VOLLEY: usize = 8;

/// How many events from `i` on form one volley: consecutive missile spawns from the same cast,
/// instant, origin and spec, with consecutive ids and event sequences.
fn volley_len(events: &[(u32, SimEvent)], i: usize) -> usize {
    let (seq, SimEvent::MissileSpawned(first)) = events[i] else { return 1 };
    let mut n = 1;
    while n < MAX_VOLLEY
        && let Some((s, SimEvent::MissileSpawned(m))) = events.get(i + n)
        && *s == seq.wrapping_add(n as u32)
        && m.id == first.id.wrapping_add(n as u32)
        && (Missile { dir: first.dir, shot: first.shot, id: first.id, ..*m }) == first
    {
        n += 1;
    }
    n
}

/// What dealt a hit: 3 bits of kind, then a slot (3 bits) or an item or augment id (8).
fn write_origin(w: &mut BitWriter, o: DamageOrigin) {
    match o {
        DamageOrigin::Attack => w.write(0, 3),
        DamageOrigin::Ability(slot) => {
            w.write(1, 3);
            w.write(slot as u64, 3);
        }
        DamageOrigin::Item(id) => {
            w.write(2, 3);
            w.write_u8(id);
        }
        DamageOrigin::Augment(id) => {
            w.write(3, 3);
            w.write_u8(id);
        }
        DamageOrigin::Fountain => w.write(4, 3),
        DamageOrigin::Passive => w.write(5, 3),
        DamageOrigin::Tie => w.write(6, 3),
    }
}

fn read_origin(r: &mut BitReader) -> Result<DamageOrigin, DecodeError> {
    Ok(match r.read(3)? {
        0 => DamageOrigin::Attack,
        1 => DamageOrigin::Ability(r.read(3)? as u8),
        2 => DamageOrigin::Item(r.read_u8()?),
        3 => DamageOrigin::Augment(r.read_u8()?),
        4 => DamageOrigin::Fountain,
        5 => DamageOrigin::Passive,
        6 => DamageOrigin::Tie,
        _ => return Err(DecodeError::Invalid("damage origin")),
    })
}

/// An event's kind on the wire.
const EVENT_BITS: u32 = 6;

fn write_event(w: &mut BitWriter, e: &SimEvent) {
    match e {
        SimEvent::CastStarted { unit, slot, at, dir, point, fire_at, seq, variant } => {
            w.write(0, EVENT_BITS);
            w.write_u32(unit.0);
            w.write(*slot as u64, 3);
            write_time(w, *at);
            write_vec2(w, *dir);
            write_vec2(w, *point);
            write_time(w, *fire_at);
            w.write_u32(*seq);
            w.write(*variant as u64, 3);
        }
        SimEvent::Blocked { unit, at } => {
            w.write(24, EVENT_BITS);
            w.write_u32(unit.0);
            write_time(w, *at);
        }
        SimEvent::Traded { unit, with, at } => {
            w.write(40, EVENT_BITS);
            w.write_u32(unit.0);
            w.write_u32(with.0);
            write_time(w, *at);
        }
        SimEvent::Faded { unit, kind, at } => {
            w.write(41, EVENT_BITS);
            w.write_u32(unit.0);
            w.write(*kind as u64, 3);
            write_time(w, *at);
        }
        SimEvent::MissileSpawned(m) => {
            w.write(1, EVENT_BITS);
            write_missile(w, m);
        }
        SimEvent::MissileHit { id, target, at } => {
            w.write(2, EVENT_BITS);
            w.write_u32(*id);
            w.write_u32(target.0);
            write_time(w, *at);
        }
        SimEvent::MissileExpired { id, at } => {
            w.write(3, EVENT_BITS);
            w.write_u32(*id);
            write_time(w, *at);
        }
        SimEvent::AreaSpawned(a) => {
            w.write(4, EVENT_BITS);
            w.write_u32(a.id);
            w.write_u32(a.owner.0);
            write_team(w, a.team);
            write_vec2(w, a.center);
            w.write_f32(a.radius);
            write_time(w, a.spawn_at);
            write_time(w, a.detonate_at);
            write_damage_kind(w, a.kind);
            w.write_f32(a.power);
            w.write_u32(a.cast_seq);
            write_cc(w, a.cc);
            w.write(a.shot as u64, 4);
            w.write(a.slot as u64, 3);
            write_pulses(w, &a.pulses);
            w.write_bool(a.lingering);
            w.write(a.variant as u64, 3);
        }
        SimEvent::AreaDetonated { id, at } => {
            w.write(5, EVENT_BITS);
            w.write_u32(*id);
            write_time(w, *at);
        }
        SimEvent::AttackLaunched(b) => {
            w.write(6, EVENT_BITS);
            w.write_u32(b.id);
            w.write_u32(b.owner.0);
            write_team(w, b.team);
            w.write_u32(b.target.0);
            write_vec2(w, b.origin);
            write_vec2(w, b.pos);
            w.write_f32(b.speed);
            write_time(w, b.launched_at);
            w.write_f32(b.power);
            write_damage_kind(w, b.kind);
            w.write(b.leg as u64, 3);
        }
        SimEvent::AttackLanded { id, target, at, hit } => {
            w.write(7, EVENT_BITS);
            w.write_u32(*id);
            w.write_u32(target.0);
            write_time(w, *at);
            w.write_bool(*hit);
        }
        SimEvent::Damage { source, target, origin, kind, amount, absorbed, crit, at } => {
            w.write(8, EVENT_BITS);
            w.write_u32(source.0);
            w.write_u32(target.0);
            write_origin(w, *origin);
            write_damage_kind(w, *kind);
            w.write_f32(*amount);
            w.write_f32(*absorbed);
            w.write_bool(*crit);
            write_time(w, *at);
        }
        SimEvent::Died { unit, killer, at, respawn_at } => {
            w.write(9, EVENT_BITS);
            w.write_u32(unit.0);
            w.write_u32(killer.0);
            write_time(w, *at);
            write_time(w, *respawn_at);
        }
        SimEvent::Respawned { unit, pos, at } => {
            w.write(10, EVENT_BITS);
            w.write_u32(unit.0);
            write_vec2(w, *pos);
            write_time(w, *at);
        }
        SimEvent::Blinked { unit, from, to, at } => {
            w.write(11, EVENT_BITS);
            w.write_u32(unit.0);
            write_vec2(w, *from);
            write_vec2(w, *to);
            write_time(w, *at);
        }
        SimEvent::Dashed { unit, from, to, at, end_at } => {
            w.write(12, EVENT_BITS);
            w.write_u32(unit.0);
            write_vec2(w, *from);
            write_vec2(w, *to);
            write_time(w, *at);
            write_time(w, *end_at);
        }
        SimEvent::Shielded { unit, amount, at, until } => {
            w.write(13, EVENT_BITS);
            w.write_u32(unit.0);
            w.write_f32(*amount);
            write_time(w, *at);
            write_time(w, *until);
        }
        SimEvent::Healed { unit, amount, at } => {
            w.write(14, EVENT_BITS);
            w.write_u32(unit.0);
            w.write_f32(*amount);
            write_time(w, *at);
        }
        SimEvent::MatchEnded { winner, at } => {
            w.write(15, EVENT_BITS);
            write_team(w, *winner);
            write_time(w, *at);
        }
        SimEvent::HordeWon { at } => {
            w.write(18, EVENT_BITS);
            write_time(w, *at);
        }
        SimEvent::BeamStarted(c) => {
            w.write(19, EVENT_BITS);
            write_channel(w, c);
        }
        SimEvent::BeamInterrupted { id, at } => {
            w.write(20, EVENT_BITS);
            w.write_u32(*id);
            write_time(w, *at);
        }
        SimEvent::Reward { unit, gold, xp, at } => {
            w.write(16, EVENT_BITS);
            w.write_u32(unit.0);
            w.write_f32(*gold);
            w.write_u32(*xp);
            write_time(w, *at);
        }
        SimEvent::Ping(p) => {
            w.write(21, EVENT_BITS);
            w.write(p.kind.wire() as u64, 3);
            write_vec2(w, p.at);
            for id in [p.target, p.from] {
                w.write_bool(id.is_some());
                if let Some(id) = id {
                    w.write_u32(id.0);
                }
            }
        }
        SimEvent::ItemUsed { unit, item, at, point, seq } => {
            w.write(22, EVENT_BITS);
            w.write_u32(unit.0);
            w.write_u8(*item);
            write_time(w, *at);
            write_vec2(w, *point);
            w.write_u32(*seq);
        }
        SimEvent::PlatesBroken { unit, count, at } => {
            w.write(17, EVENT_BITS);
            w.write_u32(unit.0);
            w.write(*count as u64, 3);
            write_time(w, *at);
        }
        SimEvent::Veiled { unit, team, center, radius, from, until } => {
            w.write(23, EVENT_BITS);
            w.write_u32(unit.0);
            write_team(w, *team);
            write_vec2(w, *center);
            w.write(radius.round().clamp(0.0, 1023.0) as u64, 10);
            write_time(w, *from);
            write_time(w, *until);
        }
        SimEvent::FixturePlaced(f) => {
            w.write(25, EVENT_BITS);
            write_fixture(w, f);
        }
        SimEvent::FixtureGone { id, at } => {
            w.write(26, EVENT_BITS);
            w.write_u32(*id);
            write_time(w, *at);
        }
        SimEvent::Held { unit, by, at, own } => {
            w.write(30, EVENT_BITS);
            w.write_u32(unit.0);
            w.write_u32(by.0);
            write_time(w, *at);
            w.write_bool(*own);
        }
        SimEvent::Slammed { unit, by, pos, at } => {
            w.write(27, EVENT_BITS);
            w.write_u32(unit.0);
            w.write_u32(by.0);
            write_vec2(w, *pos);
            write_time(w, *at);
        }
        SimEvent::Tied(t) => {
            w.write(28, EVENT_BITS);
            write_tie(w, t);
        }
        SimEvent::Untied { id, at, snapped } => {
            w.write(29, EVENT_BITS);
            w.write_u32(*id);
            write_time(w, *at);
            w.write_bool(*snapped);
        }
    }
}

fn read_event_of(kind: u64, r: &mut BitReader) -> Result<SimEvent, DecodeError> {
    let unit = |r: &mut BitReader| -> Result<UnitId, DecodeError> { Ok(UnitId(r.read_u32()?)) };
    Ok(match kind {
        0 => SimEvent::CastStarted {
            unit: unit(r)?,
            slot: r.read(3)? as u8,
            at: read_time(r)?,
            dir: read_vec2(r)?,
            point: read_vec2(r)?,
            fire_at: read_time(r)?,
            seq: r.read_u32()?,
            variant: r.read(3)? as u8,
        },
        40 => SimEvent::Traded { unit: unit(r)?, with: unit(r)?, at: read_time(r)? },
        41 => SimEvent::Faded {
            unit: unit(r)?,
            kind: SummonKind::from_wire(r.read(3)? as u8).ok_or(DecodeError::Invalid("summon"))?,
            at: read_time(r)?,
        },
        24 => SimEvent::Blocked { unit: unit(r)?, at: read_time(r)? },
        1 => SimEvent::MissileSpawned(read_missile(r)?),
        2 => SimEvent::MissileHit { id: r.read_u32()?, target: unit(r)?, at: read_time(r)? },
        3 => SimEvent::MissileExpired { id: r.read_u32()?, at: read_time(r)? },
        4 => SimEvent::AreaSpawned(Area {
            id: r.read_u32()?,
            owner: unit(r)?,
            team: read_team(r)?,
            center: read_vec2(r)?,
            radius: read_finite(r)?,
            spawn_at: read_time(r)?,
            detonate_at: read_time(r)?,
            kind: read_damage_kind(r)?,
            power: read_finite(r)?,
            cast_seq: r.read_u32()?,
            cc: read_cc(r)?,
            shot: r.read(4)? as u8,
            slot: r.read(3)? as u8,
            pulses: read_pulses(r)?,
            lingering: r.read_bool()?,
            variant: r.read(3)? as u8,
        }),
        5 => SimEvent::AreaDetonated { id: r.read_u32()?, at: read_time(r)? },
        6 => SimEvent::AttackLaunched(Bolt {
            id: r.read_u32()?,
            owner: unit(r)?,
            team: read_team(r)?,
            target: unit(r)?,
            origin: read_vec2(r)?,
            pos: read_vec2(r)?,
            speed: read_finite(r)?,
            launched_at: read_time(r)?,
            power: read_finite(r)?,
            kind: read_damage_kind(r)?,
            leg: r.read(3)? as u8,
        }),
        7 => SimEvent::AttackLanded { id: r.read_u32()?, target: unit(r)?, at: read_time(r)?, hit: r.read_bool()? },
        8 => SimEvent::Damage {
            source: unit(r)?,
            target: unit(r)?,
            origin: read_origin(r)?,
            kind: read_damage_kind(r)?,
            amount: read_finite(r)?,
            absorbed: read_finite(r)?,
            crit: r.read_bool()?,
            at: read_time(r)?,
        },
        9 => SimEvent::Died { unit: unit(r)?, killer: unit(r)?, at: read_time(r)?, respawn_at: read_time(r)? },
        10 => SimEvent::Respawned { unit: unit(r)?, pos: read_vec2(r)?, at: read_time(r)? },
        11 => SimEvent::Blinked { unit: unit(r)?, from: read_vec2(r)?, to: read_vec2(r)?, at: read_time(r)? },
        12 => SimEvent::Dashed {
            unit: unit(r)?,
            from: read_vec2(r)?,
            to: read_vec2(r)?,
            at: read_time(r)?,
            end_at: read_time(r)?,
        },
        13 => SimEvent::Shielded { unit: unit(r)?, amount: read_finite(r)?, at: read_time(r)?, until: read_time(r)? },
        14 => SimEvent::Healed { unit: unit(r)?, amount: read_finite(r)?, at: read_time(r)? },
        15 => SimEvent::MatchEnded { winner: read_team(r)?, at: read_time(r)? },
        16 => SimEvent::Reward { unit: unit(r)?, gold: read_finite(r)?, xp: r.read_u32()?, at: read_time(r)? },
        21 => {
            let kind = PingKind::from_wire(r.read(3)? as u8).ok_or(DecodeError::Invalid("ping kind"))?;
            let at = read_vec2(r)?;
            let target = if r.read_bool()? { Some(unit(r)?) } else { None };
            let from = if r.read_bool()? { Some(unit(r)?) } else { None };
            SimEvent::Ping(Ping { kind, at, target, from })
        }
        17 => SimEvent::PlatesBroken { unit: unit(r)?, count: r.read(3)? as u8, at: read_time(r)? },
        18 => SimEvent::HordeWon { at: read_time(r)? },
        19 => SimEvent::BeamStarted(read_channel(r)?),
        20 => SimEvent::BeamInterrupted { id: r.read_u32()?, at: read_time(r)? },
        22 => SimEvent::ItemUsed {
            unit: unit(r)?,
            item: r.read_u8()?,
            at: read_time(r)?,
            point: read_vec2(r)?,
            seq: r.read_u32()?,
        },
        23 => SimEvent::Veiled {
            unit: unit(r)?,
            team: read_team(r)?,
            center: read_vec2(r)?,
            radius: r.read(10)? as f32,
            from: read_time(r)?,
            until: read_time(r)?,
        },
        25 => SimEvent::FixturePlaced(read_fixture(r)?),
        26 => SimEvent::FixtureGone { id: r.read_u32()?, at: read_time(r)? },
        28 => SimEvent::Tied(read_tie(r)?),
        29 => SimEvent::Untied { id: r.read_u32()?, at: read_time(r)?, snapped: r.read_bool()? },
        27 => SimEvent::Slammed { unit: unit(r)?, by: unit(r)?, pos: read_vec2(r)?, at: read_time(r)? },
        30 => SimEvent::Held { unit: unit(r)?, by: unit(r)?, at: read_time(r)?, own: r.read_bool()? },
        _ => return Err(DecodeError::Invalid("event kind")),
    })
}

fn write_order(w: &mut BitWriter, o: Order) {
    match o {
        Order::Idle => w.write(0, 2),
        Order::MoveTo(q) => {
            w.write(1, 2);
            write_qpoint(w, q);
        }
        Order::Attack(id) => {
            w.write(2, 2);
            w.write_u32(id.0);
        }
        Order::AttackMove(q) => {
            w.write(3, 2);
            write_qpoint(w, q);
        }
    }
}

fn read_order(r: &mut BitReader) -> Result<Order, DecodeError> {
    Ok(match r.read(2)? {
        0 => Order::Idle,
        1 => Order::MoveTo(read_qpoint(r)?),
        2 => Order::Attack(UnitId(r.read_u32()?)),
        _ => Order::AttackMove(read_qpoint(r)?),
    })
}

fn write_unit_state(w: &mut BitWriter, s: &UnitState) {
    write_vec2(w, s.pos);
    w.write_f32(s.move_speed);
    write_order(w, s.order);
    w.write(s.path.len as u64, 4);
    w.write(s.path.next as u64, 4);
    w.write_bool(s.path.complete);
    for p in &s.path.points[..s.path.len as usize] {
        write_vec2(w, *p);
    }
    w.write_bool(s.detour.is_some());
    if let Some(d) = s.detour {
        write_vec2(w, d);
    }
    w.write_u8(s.stuck);
    w.write_bool(s.cast.is_some());
    if let Some(c) = s.cast {
        w.write(c.slot as u64, 3);
        write_vec2(w, c.dir);
        write_vec2(w, c.point);
        write_time(w, c.fire_at);
        w.write_u32(c.seq);
        w.write_bool(c.mobile);
        w.write(c.variant as u64, 3);
    }
    w.write_bool(s.attack.is_some());
    if let Some(a) = s.attack {
        w.write_u32(a.target.0);
        write_time(w, a.fire_at);
    }
    write_time(w, s.attack_ready_at);
    w.write_bool(s.dash.is_some());
    if let Some(d) = s.dash {
        write_vec2(w, d.dir);
        write_vec2(w, d.to);
        w.write_f32(d.speed);
        write_time(w, d.end_at);
        w.write_bool(d.strike.is_some());
        if let Some((id, slot)) = d.strike {
            w.write_u32(id.0);
            w.write(slot as u64, 4);
        }
        w.write_u32(d.recover.0 as u32);
        w.write(d.variant as u64, 3);
        w.write(d.mode as u64, 3);
    }
    write_time(w, s.stunned_until);
    write_time(w, s.rooted_until);
    w.write(s.slow as u64, 7);
    write_time(w, s.slowed_until);
    for c in s.cooldowns {
        write_time(w, c);
    }
    w.write_f32(s.health);
    w.write_f32(s.shield);
    write_time(w, s.shield_until);
    write_opt_time(w, s.respawn_at);
    match s.echo {
        None => w.write_bool(false),
        Some(e) => {
            w.write_bool(true);
            w.write(e.slot as u64, 3);
            write_vec2(w, e.dir);
            write_vec2(w, e.point);
            write_time(w, e.at);
            w.write_u32(e.seq);
            w.write(e.variant as u64, 3);
        }
    }
    let p = &s.progress;
    w.write(p.level as u64, 5);
    w.write_u32(p.xp);
    w.write_f32(p.gold);
    for r in p.ranks {
        w.write(r as u64, 3);
    }
    w.write(p.points as u64, 5);
    w.write_u8(p.streak as u8);
    for i in p.items {
        w.write_u8(i);
    }
    for c in p.charges {
        w.write(c as u64, 4);
    }
    w.write(p.undo_len as u64, 3);
    for t in &p.undo[..p.undo_len as usize] {
        for i in t.items {
            w.write_u8(i);
        }
        for c in t.charges {
            w.write(c as u64, 4);
        }
        w.write_f32(t.gold);
    }
    for a in p.augments.iter().chain(&p.offer) {
        w.write_u8(*a);
    }
    w.write(p.drafted as u64, 3);
    w.write(p.rerolled as u64, 3);
    w.write(p.golden as u64, 2);
    w.write_u32(p.augment_seed);
    w.write_bool(p.unstable_tiny);
    w.write(p.stacks as u64, 16);
    w.write_u8(p.takedowns);
    for n in p.anvil {
        w.write(n as u64, 12);
    }
    for c in p.anvil_offer {
        w.write_u8(c);
    }
    w.write_u8(p.anvils);
    w.write_u8(p.light);
    for n in [p.kills, p.deaths, p.assists, p.cs] {
        w.write(n as u64, 16);
    }
    w.write(p.spell_f as u64, 2);
    w.write_u8(p.camps);
    write_time(w, p.insight_until);
    write_time(w, p.cinder_until);
    w.write(p.trinket as u64, 2);
    w.write(p.trinket_charges as u64, 2);
    write_time(w, p.trinket_ready);
    write_time(w, p.sweep_until);
    w.write_bool(p.hyper);
    write_time(w, s.spellblade_until);
    // A2 (D52): facing, the follow-through, the input buffer, the attack counter.
    write_vec2(w, s.facing);
    w.write_bool(s.recovery.is_some());
    if let Some(r) = s.recovery {
        write_time(w, r.hard_until);
        write_time(w, r.until);
    }
    w.write_bool(s.buffered.is_some());
    if let Some(b) = s.buffered {
        w.write(b.slot as u64, 3);
        write_qpoint(w, b.target);
        w.write_u32(b.seq);
    }
    w.write_u8(s.attacks);
    w.write_f32(s.potion_rate);
    write_time(w, s.potion_until);
    write_time(w, s.recall_until);
    write_gear(w, &s.progress.gear);
    write_fx(w, &s.fx);
    // The resource (01 §9): one bit when there's none spent or built.
    w.write_bool(s.resource != 0.0);
    if s.resource != 0.0 {
        w.write_f32(s.resource);
    }
    write_kit(w, &s.kit);
}

/// Values that are usually 0: one bit then.
fn write_f32_0(w: &mut BitWriter, v: f32) {
    w.write_bool(v != 0.0);
    if v != 0.0 {
        w.write_f32(v);
    }
}

fn read_f32_0(r: &mut BitReader) -> Result<f32, DecodeError> {
    if r.read_bool()? { read_finite(r) } else { Ok(0.0) }
}

fn write_id0(w: &mut BitWriter, id: UnitId) {
    w.write_bool(id.0 != 0);
    if id.0 != 0 {
        w.write_u32(id.0);
    }
}

fn read_id0(r: &mut BitReader) -> Result<UnitId, DecodeError> {
    Ok(UnitId(if r.read_bool()? { r.read_u32()? } else { 0 }))
}

/// What the kit is in the middle of (25): one bit when it's nothing. `worn` stays with the
/// server.
fn write_kit(w: &mut BitWriter, k: &Kit) {
    w.write_bool(!k.is_default());
    if k.is_default() {
        return;
    }
    for i in 0..4 {
        w.write_bool(k.stages[i] != 0);
        if k.stages[i] != 0 {
            w.write(k.stages[i] as u64, 2);
            write_time(w, k.stage_from[i]);
            write_time(w, k.stage_until[i]);
        }
    }
    w.write(k.heat as u64, 4);
    write_time0(w, k.heat_until);
    write_time0(w, k.stealth_until);
    w.write_u8(k.stealth_haste);
    write_time0(w, k.dark_until);
    write_time0(w, k.guard_until);
    w.write(k.guard_slot as u64, 3);
    w.write(k.guard_variant as u64, 3);
    w.write_bool(k.form_until.0 != 0);
    if k.form_until.0 != 0 {
        write_time(w, k.form_until);
        write_duration(w, k.form.duration);
        w.write_f32(k.form.reach);
        let f = &k.form;
        for b in
            [f.attack_damage_pct, f.attack_speed_pct, f.resist_pct, f.speed_pct, f.wide_pct, f.bank_pct, f.frail_pct]
        {
            w.write_u8(b);
        }
        w.write_bool(f.flying);
    }
    write_f32_0(w, k.bank);
    write_time0(w, k.brace_until);
    w.write(k.brace_slot as u64, 3);
    write_f32_0(w, k.stored);
    write_time0(w, k.flying_until);
    write_id0(w, k.ride);
    write_time0(w, k.ride_until);
    w.write_bool(k.held);
    write_champion(w, k.stolen);
    write_time0(w, k.stolen_until);
    w.write_bool(k.spent);
    write_id0(w, k.robbed);
    write_time0(w, k.robbed_until);
    w.write(k.rings as u64, 3);
    write_id0(w, k.rings_by);
    write_time0(w, k.rings_until);
    write_id0(w, k.doom_by);
    write_time0(w, k.doom_until);
    write_time0(w, k.anchor_from);
    if k.anchor_from.0 != 0 {
        write_vec2(w, k.anchor);
    }
    write_time0(w, k.anchor_shield);
    for l in &k.leashes {
        w.write_bool(l.some());
        if l.some() {
            write_vec2(w, l.at);
            w.write_f32(l.len);
            write_time(w, l.until);
        }
    }
    write_time0(w, k.strung_until);
}

fn read_kit(r: &mut BitReader) -> Result<Kit, DecodeError> {
    let mut k = Kit::NONE;
    if !r.read_bool()? {
        return Ok(k);
    }
    for i in 0..4 {
        if r.read_bool()? {
            k.stages[i] = r.read(2)? as u8;
            k.stage_from[i] = read_time(r)?;
            k.stage_until[i] = read_time(r)?;
        }
    }
    k.heat = r.read(4)? as u8;
    k.heat_until = read_time0(r)?;
    k.stealth_until = read_time0(r)?;
    k.stealth_haste = r.read_u8()?;
    k.dark_until = read_time0(r)?;
    k.guard_until = read_time0(r)?;
    k.guard_slot = r.read(3)? as u8;
    k.guard_variant = r.read(3)? as u8;
    if r.read_bool()? {
        k.form_until = read_time(r)?;
        k.form.duration = read_duration(r)?;
        k.form.reach = read_finite(r)?;
        let f = &mut k.form;
        for b in [
            &mut f.attack_damage_pct,
            &mut f.attack_speed_pct,
            &mut f.resist_pct,
            &mut f.speed_pct,
            &mut f.wide_pct,
            &mut f.bank_pct,
            &mut f.frail_pct,
        ] {
            *b = r.read_u8()?;
        }
        f.flying = r.read_bool()?;
    }
    k.bank = read_f32_0(r)?;
    k.brace_until = read_time0(r)?;
    k.brace_slot = r.read(3)? as u8;
    k.stored = read_f32_0(r)?;
    k.flying_until = read_time0(r)?;
    k.ride = read_id0(r)?;
    k.ride_until = read_time0(r)?;
    k.held = r.read_bool()?;
    k.stolen = read_champion(r)?;
    k.stolen_until = read_time0(r)?;
    k.spent = r.read_bool()?;
    k.robbed = read_id0(r)?;
    k.robbed_until = read_time0(r)?;
    k.rings = r.read(3)? as u8;
    k.rings_by = read_id0(r)?;
    k.rings_until = read_time0(r)?;
    k.doom_by = read_id0(r)?;
    k.doom_until = read_time0(r)?;
    k.anchor_from = read_time0(r)?;
    if k.anchor_from.0 != 0 {
        k.anchor = read_vec2(r)?;
    }
    k.anchor_shield = read_time0(r)?;
    for l in &mut k.leashes {
        if r.read_bool()? {
            *l = Leash { at: read_vec2(r)?, len: read_finite(r)?, until: read_time(r)? };
            if !(0.0..=MAX_TIE).contains(&l.len) {
                return Err(DecodeError::Invalid("leash"));
            }
        }
    }
    k.strung_until = read_time0(r)?;
    Ok(k)
}

/// A time that is usually unset (0): one bit then.
fn write_time0(w: &mut BitWriter, t: SimTime) {
    w.write_bool(t.0 != 0);
    if t.0 != 0 {
        write_time(w, t);
    }
}

fn read_time0(r: &mut BitReader) -> Result<SimTime, DecodeError> {
    Ok(if r.read_bool()? { read_time(r)? } else { SimTime(0) })
}

/// Item state (18 §10): one bit when there is none.
fn write_gear(w: &mut BitWriter, g: &Gear) {
    w.write_bool(!g.is_default());
    if g.is_default() {
        return;
    }
    for t in g.ready.iter().chain(&g.passive_ready) {
        write_time0(w, *t);
    }
    w.write_u8(g.tally);
    w.write_u16(g.quest);
    w.write(g.tithe_spent as u64, 2);
    write_time0(w, g.tithe_at);
    w.write(g.spoils_spent as u64, 2);
    write_time0(w, g.spoils_at);
    w.write_u8(g.food);
}

fn read_gear(r: &mut BitReader) -> Result<Gear, DecodeError> {
    let mut g = Gear::NONE;
    if !r.read_bool()? {
        return Ok(g);
    }
    for t in g.ready.iter_mut().chain(g.passive_ready.iter_mut()) {
        *t = read_time0(r)?;
    }
    g.tally = r.read_u8()?;
    g.quest = r.read_u16()?;
    g.tithe_spent = r.read(2)? as u8;
    g.tithe_at = read_time0(r)?;
    g.spoils_spent = r.read(2)? as u8;
    g.spoils_at = read_time0(r)?;
    g.food = r.read_u8()?;
    Ok(g)
}

/// Timed item effects: one bit when there are none.
fn write_fx(w: &mut BitWriter, f: &Fx) {
    w.write_bool(!f.is_default());
    if f.is_default() {
        return;
    }
    w.write(f.wounds as u64, 7);
    write_time0(w, f.wounds_until);
    w.write_f32(f.burn);
    w.write_u32(f.burn_by.0);
    w.write_u8(f.burn_item);
    write_time0(w, f.burn_next);
    write_time0(w, f.burn_until);
    w.write(f.sunder as u64, 4);
    w.write(f.sunder_pct as u64, 7);
    write_time0(w, f.sunder_until);
    w.write(f.expose as u64, 7);
    write_time0(w, f.expose_until);
    w.write_u8(f.haste);
    write_time0(w, f.haste_until);
    w.write_u16(f.haste_fade);
    w.write_u8(f.quick);
    write_time0(w, f.quick_until);
    w.write_u8(f.light);
    write_time0(w, f.stasis_until);
    w.write(f.petrify_cut as u64, 7);
    write_time0(w, f.petrify_until);
    write_time0(w, f.airborne_until);
    write_time0(w, f.combat_at);
    write_time0(w, f.hurt_at);
    write_time0(w, f.dealt_at);
    w.write_u32(f.combo.0);
    write_time0(w, f.combo_at);
    w.write_u32(f.mark_by.0);
    w.write(f.mark_amp as u64, 7);
    write_time0(w, f.mark_until);
    w.write_u8(f.kindle);
    write_time0(w, f.kindle_until);
    write_time0(w, f.smolder_at);
}

fn read_fx(r: &mut BitReader) -> Result<Fx, DecodeError> {
    if !r.read_bool()? {
        return Ok(Fx::NONE);
    }
    Ok(Fx {
        wounds: r.read(7)? as u8,
        wounds_until: read_time0(r)?,
        burn: read_finite(r)?,
        burn_by: UnitId(r.read_u32()?),
        burn_item: r.read_u8()?,
        burn_next: read_time0(r)?,
        burn_until: read_time0(r)?,
        sunder: r.read(4)? as u8,
        sunder_pct: r.read(7)? as u8,
        sunder_until: read_time0(r)?,
        expose: r.read(7)? as u8,
        expose_until: read_time0(r)?,
        haste: r.read_u8()?,
        haste_until: read_time0(r)?,
        haste_fade: r.read_u16()?,
        quick: r.read_u8()?,
        quick_until: read_time0(r)?,
        light: r.read_u8()?,
        stasis_until: read_time0(r)?,
        petrify_cut: r.read(7)? as u8,
        petrify_until: read_time0(r)?,
        airborne_until: read_time0(r)?,
        combat_at: read_time0(r)?,
        hurt_at: read_time0(r)?,
        dealt_at: read_time0(r)?,
        combo: UnitId(r.read_u32()?),
        combo_at: read_time0(r)?,
        mark_by: UnitId(r.read_u32()?),
        mark_amp: r.read(7)? as u8,
        mark_until: read_time0(r)?,
        kindle: r.read_u8()?,
        kindle_until: read_time0(r)?,
        smolder_at: read_time0(r)?,
    })
}

fn read_unit_state(r: &mut BitReader) -> Result<UnitState, DecodeError> {
    let pos = read_vec2(r)?;
    let move_speed = read_finite(r)?;
    let order = read_order(r)?;
    let mut path = Path::EMPTY;
    path.len = r.read(4)? as u8;
    path.next = r.read(4)? as u8;
    path.complete = r.read_bool()?;
    if path.len as usize > MAX_PATH || path.next > path.len {
        return Err(DecodeError::Invalid("path"));
    }
    for i in 0..path.len as usize {
        path.points[i] = read_vec2(r)?;
    }
    let detour = if r.read_bool()? { Some(read_vec2(r)?) } else { None };
    let stuck = r.read_u8()?;
    let cast = if r.read_bool()? {
        Some(Cast {
            slot: r.read(3)? as u8,
            dir: read_vec2(r)?,
            point: read_vec2(r)?,
            fire_at: read_time(r)?,
            seq: r.read_u32()?,
            mobile: r.read_bool()?,
            variant: r.read(3)? as u8,
        })
    } else {
        None
    };
    let attack = if r.read_bool()? {
        Some(AttackWindup { target: UnitId(r.read_u32()?), fire_at: read_time(r)? })
    } else {
        None
    };
    let attack_ready_at = read_time(r)?;
    let dash = if r.read_bool()? {
        let (dir, to, speed, end_at) = (read_vec2(r)?, read_vec2(r)?, read_finite(r)?, read_time(r)?);
        let strike = if r.read_bool()? { Some((UnitId(r.read_u32()?), r.read(4)? as u8)) } else { None };
        let recover = SimDuration(r.read_u32()? as u64);
        let variant = r.read(3)? as u8;
        let mode = *DashMode::ALL.get(r.read(3)? as usize).ok_or(DecodeError::Invalid("dash mode"))?;
        Some(DashMove { dir, to, speed, end_at, strike, recover, variant, mode })
    } else {
        None
    };
    let stunned_until = read_time(r)?;
    let rooted_until = read_time(r)?;
    let slow = r.read(7)? as u8;
    let slowed_until = read_time(r)?;
    let mut cooldowns = [SimTime(0); SLOTS];
    for c in cooldowns.iter_mut() {
        *c = read_time(r)?;
    }
    let health = read_finite(r)?;
    let shield = read_finite(r)?;
    let shield_until = read_time(r)?;
    let respawn_at = read_opt_time(r)?;
    let echo = if r.read_bool()? {
        Some(EchoCast {
            slot: r.read(3)? as u8,
            dir: read_vec2(r)?,
            point: read_vec2(r)?,
            at: read_time(r)?,
            seq: r.read_u32()?,
            variant: r.read(3)? as u8,
        })
    } else {
        None
    };
    let level = r.read(5)? as u8;
    let xp = r.read_u32()?;
    let gold = read_finite(r)?;
    let mut ranks = [0u8; 4];
    for x in ranks.iter_mut() {
        *x = r.read(3)? as u8;
    }
    let points = r.read(5)? as u8;
    let streak = r.read_u8()? as i8;
    let mut items = [0u8; INVENTORY];
    for i in items.iter_mut() {
        *i = r.read_u8()?;
    }
    let mut charges = [0u8; INVENTORY];
    for c in charges.iter_mut() {
        *c = r.read(4)? as u8;
    }
    let undo_len = r.read(3)? as u8;
    if undo_len as usize > UNDO {
        return Err(DecodeError::Invalid("undo"));
    }
    let mut undo = [Trade { items: [0; INVENTORY], charges: [0; INVENTORY], gold: 0.0 }; UNDO];
    for t in undo.iter_mut().take(undo_len as usize) {
        for i in t.items.iter_mut() {
            *i = r.read_u8()?;
        }
        for c in t.charges.iter_mut() {
            *c = r.read(4)? as u8;
        }
        t.gold = read_finite(r)?;
    }
    let mut augments = [0u8; mftr_sim::augments::SLOTS];
    for a in augments.iter_mut() {
        *a = r.read_u8()?;
    }
    let mut offer = [0u8; mftr_sim::augments::CHOICES];
    for a in offer.iter_mut() {
        *a = r.read_u8()?;
    }
    let drafted = r.read(3)? as u8;
    let rerolled = r.read(3)? as u8;
    let golden = r.read(2)? as u8;
    let augment_seed = r.read_u32()?;
    let unstable_tiny = r.read_bool()?;
    let stacks = r.read(16)? as u16;
    let takedowns = r.read_u8()?;
    let mut anvil = [0u16; 8];
    for n in anvil.iter_mut() {
        *n = r.read(12)? as u16;
    }
    let mut anvil_offer = [0u8; mftr_sim::anvils::CHOICES];
    for c in anvil_offer.iter_mut() {
        *c = r.read_u8()?;
    }
    let anvils = r.read_u8()?;
    let light = r.read_u8()?;
    let (kills, deaths, assists, cs) = (r.read(16)? as u16, r.read(16)? as u16, r.read(16)? as u16, r.read(16)? as u16);
    let (spell_f, camps) = (r.read(2)? as u8, r.read_u8()?);
    let (insight_until, cinder_until) = (read_time(r)?, read_time(r)?);
    let (trinket, trinket_charges) = (r.read(2)? as u8, r.read(2)? as u8);
    let (trinket_ready, sweep_until) = (read_time(r)?, read_time(r)?);
    let hyper = r.read_bool()?;
    let spellblade_until = read_time(r)?;
    let facing = read_vec2(r)?;
    let recovery =
        if r.read_bool()? { Some(Recovery { hard_until: read_time(r)?, until: read_time(r)? }) } else { None };
    let buffered = if r.read_bool()? {
        Some(BufferedCast { slot: r.read(3)? as u8, target: read_qpoint(r)?, seq: r.read_u32()? })
    } else {
        None
    };
    let attacks = r.read_u8()?;
    let (potion_rate, potion_until) = (read_finite(r)?, read_time(r)?);
    let recall_until = read_time(r)?;
    let gear = read_gear(r)?;
    let fx = read_fx(r)?;
    let resource = if r.read_bool()? { read_finite(r)? } else { 0.0 };
    let progress = Progress {
        level,
        xp,
        gold,
        ranks,
        points,
        streak,
        items,
        charges,
        gear,
        undo,
        undo_len,
        augments,
        offer,
        drafted,
        rerolled,
        golden,
        augment_seed,
        unstable_tiny,
        stacks,
        takedowns,
        hyper,
        anvil,
        anvil_offer,
        anvils,
        light,
        kills,
        deaths,
        assists,
        cs,
        spell_f,
        camps,
        insight_until,
        cinder_until,
        trinket,
        trinket_charges,
        trinket_ready,
        sweep_until,
    };
    Ok(UnitState {
        pos,
        order,
        move_speed,
        path,
        detour,
        stuck,
        cast,
        attack,
        attack_ready_at,
        dash,
        stunned_until,
        rooted_until,
        slow,
        slowed_until,
        cooldowns,
        health,
        shield,
        shield_until,
        respawn_at,
        progress,
        echo,
        spellblade_until,
        facing,
        recovery,
        buffered,
        attacks,
        potion_rate,
        potion_until,
        recall_until,
        fx,
        resource,
        kit: read_kit(r)?,
    })
}

fn minion_to_wire(k: MinionKind) -> u64 {
    match k {
        MinionKind::Melee => 0,
        MinionKind::Caster => 1,
        MinionKind::Siege => 2,
        MinionKind::Super => 3,
    }
}

fn minion_from_wire(v: u64) -> MinionKind {
    match v {
        0 => MinionKind::Melee,
        1 => MinionKind::Caster,
        2 => MinionKind::Siege,
        _ => MinionKind::Super,
    }
}

/// Six bits: the official champions come first, then the match's customs, to 62 (`champions`), 63 none.
fn write_champion(w: &mut BitWriter, c: Option<ChampionId>) {
    let v = c.and_then(crate::champions::to_wire);
    debug_assert!(c.is_none() || v.is_some(), "{c:?} isn't on this match's roster");
    w.write(v.map_or(crate::champions::NONE as u64, u64::from), 6);
}

fn read_champion(r: &mut BitReader) -> Result<Option<ChampionId>, DecodeError> {
    match r.read(6)? as u8 {
        crate::champions::NONE => Ok(None),
        v => crate::champions::from_wire(v).map(Some).ok_or(DecodeError::Invalid("champion")),
    }
}

/// Champion select's champions (D83): one a player has just brought may not be loaded here
/// yet, which is `None` until it is, not a broken packet.
fn read_lobby_champion(r: &mut BitReader) -> Result<Option<ChampionId>, DecodeError> {
    match r.read(6)? as u8 {
        crate::champions::NONE => Err(DecodeError::Invalid("champion")),
        v => Ok(crate::champions::from_wire(v)),
    }
}

fn write_update(w: &mut BitWriter, u: &UnitUpdate) {
    let o = &u.unit;
    w.write_u32(o.id.0);
    w.write(u.mask as u64, 6);
    if u.mask & delta::STATIC != 0 {
        w.write(o.kind.wire() as u64, 4);
        write_team(w, o.team);
        w.write_u8(o.collision_radius);
        w.write_u8(o.gameplay_radius);
        write_champion(w, o.champion);
        if o.kind == UnitKind::Minion {
            w.write(minion_to_wire(o.minion.unwrap_or(MinionKind::Melee)), 2);
        }
        if o.kind == UnitKind::Monster {
            w.write(o.monster.map_or(0, |m| m as u64), 4);
        }
        if o.kind == UnitKind::Ward {
            w.write(o.ward.map_or(0, |k| k as u64), 1);
        }
        if o.kind == UnitKind::Summon {
            let (kind, owner) = o.summon.unwrap_or((SummonKind::Bones, UnitId(0)));
            w.write(kind as u64, 3);
            w.write_u32(owner.0);
        }
        if o.champion.is_some() {
            let held = o.augments != [0; mftr_sim::augments::SLOTS];
            w.write_bool(held);
            if held {
                for a in o.augments {
                    w.write_u8(a);
                }
            }
        }
    }
    if u.mask & delta::POS != 0 {
        write_qpoint(w, o.pos);
    }
    if u.mask & delta::MOTION != 0 {
        w.write_bool(o.target.is_some());
        if let Some(t) = o.target {
            write_qpoint(w, t);
        }
        w.write(o.speed.min(1023) as u64, 10);
        w.write((o.facing & 1023) as u64, 10);
    }
    if u.mask & delta::VITALS != 0 {
        w.write_u16(o.health);
        w.write_u16(o.max_health);
        w.write_u16(o.shield);
        w.write(o.level as u64, 5);
        w.write(o.plates.min(7) as u64, 3);
    }
    if u.mask & delta::FLAGS != 0 {
        for f in [
            o.casting,
            o.attacking,
            o.stunned,
            o.rooted,
            o.dashing,
            o.protected,
            o.slowed,
            o.recovering,
            o.recalling,
            o.encased,
            o.wounded,
            o.burning,
            o.veiled,
        ] {
            w.write_bool(f);
        }
        w.write((o.attack_variant & 3) as u64, 2);
    }
    if u.mask & delta::KIT != 0 {
        let k = &o.kit;
        for f in [k.guarding, k.formed, k.flying, k.riding, k.hot, k.doomed, k.bracing] {
            w.write_bool(f);
        }
        w.write(k.rings.min(7) as u64, 3);
        w.write_bool(k.loot.is_some());
        if k.loot.is_some() {
            write_champion(w, k.loot);
            w.write_bool(k.spent);
        }
    }
}

/// An update; groups not in the mask are left at defaults (the client takes them from its
/// baseline, `delta::apply`).
fn read_update(r: &mut BitReader) -> Result<UnitUpdate, DecodeError> {
    let id = UnitId(r.read_u32()?);
    let mask = r.read(6)? as u8;
    let mut o = RemoteUnit {
        id,
        kind: UnitKind::Minion,
        team: Team::Blue,
        pos: QPoint::default(),
        target: None,
        speed: 0,
        collision_radius: 0,
        gameplay_radius: 0,
        protected: false,
        recalling: false,
        plates: 0,
        champion: None,
        minion: None,
        monster: None,
        ward: None,
        augments: [0; mftr_sim::augments::SLOTS],
        health: 0,
        max_health: 0,
        shield: 0,
        level: 0,
        casting: false,
        attacking: false,
        stunned: false,
        rooted: false,
        dashing: false,
        slowed: false,
        recovering: false,
        encased: false,
        wounded: false,
        burning: false,
        veiled: false,
        kit: KitView::default(),
        summon: None,
        attack_variant: 0,
        facing: 0,
    };
    if mask & delta::STATIC != 0 {
        o.kind = UnitKind::from_wire(r.read(4)? as u8).ok_or(DecodeError::Invalid("unit kind"))?;
        o.team = read_team(r)?;
        o.collision_radius = r.read_u8()?;
        o.gameplay_radius = r.read_u8()?;
        o.champion = read_champion(r)?;
        if o.kind == UnitKind::Minion {
            o.minion = Some(minion_from_wire(r.read(2)?));
        }
        if o.kind == UnitKind::Ward {
            o.ward = mftr_sim::wards::WardKind::from_wire(r.read(1)? as u8);
        }
        if o.kind == UnitKind::Summon {
            let kind = SummonKind::from_wire(r.read(3)? as u8).ok_or(DecodeError::Invalid("summon"))?;
            o.summon = Some((kind, UnitId(r.read_u32()?)));
        }
        if o.kind == UnitKind::Monster {
            o.monster = Some(
                mftr_sim::jungle::MonsterKind::from_wire(r.read(4)? as u8).ok_or(DecodeError::Invalid("monster"))?,
            );
        }
        if o.champion.is_some() && r.read_bool()? {
            for a in o.augments.iter_mut() {
                *a = r.read_u8()?;
            }
        }
    }
    if mask & delta::POS != 0 {
        o.pos = read_qpoint(r)?;
    }
    if mask & delta::MOTION != 0 {
        o.target = if r.read_bool()? { Some(read_qpoint(r)?) } else { None };
        o.speed = r.read(10)? as u16;
        o.facing = r.read(10)? as u16;
    }
    if mask & delta::VITALS != 0 {
        (o.health, o.max_health, o.shield) = (r.read_u16()?, r.read_u16()?, r.read_u16()?);
        o.level = r.read(5)? as u8;
        o.plates = r.read(3)? as u8;
    }
    if mask & delta::FLAGS != 0 {
        let mut f = [false; 13];
        for b in f.iter_mut() {
            *b = r.read_bool()?;
        }
        [
            o.casting,
            o.attacking,
            o.stunned,
            o.rooted,
            o.dashing,
            o.protected,
            o.slowed,
            o.recovering,
            o.recalling,
            o.encased,
            o.wounded,
            o.burning,
            o.veiled,
        ] = f;
        o.attack_variant = r.read(2)? as u8;
    }
    if mask & delta::KIT != 0 {
        let k = &mut o.kit;
        let flags =
            [&mut k.guarding, &mut k.formed, &mut k.flying, &mut k.riding, &mut k.hot, &mut k.doomed, &mut k.bracing];
        for f in flags {
            *f = r.read_bool()?;
        }
        k.rings = r.read(3)? as u8;
        if r.read_bool()? {
            k.loot = read_champion(r)?;
            k.spent = r.read_bool()?;
        }
    }
    Ok(UnitUpdate { mask, unit: o })
}

fn write_echo(w: &mut BitWriter, e: &TimeEcho) {
    w.write_u32(e.client_time_us);
    w.write_u32(e.hold_us);
}

fn read_echo(r: &mut BitReader) -> Result<TimeEcho, DecodeError> {
    Ok(TimeEcho { client_time_us: r.read_u32()?, hold_us: r.read_u32()? })
}

/// The longest prefix of `s` of at most `max` bytes that ends on a character boundary.
fn truncate_utf8(s: &str, max: usize) -> &str {
    let mut end = s.len().min(max);
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

fn begin(header: &PacketHeader, kind: u64) -> BitWriter {
    let mut w = BitWriter::new();
    w.write_u8(MAGIC);
    header.write(&mut w);
    w.write(kind, 3);
    w
}

fn open(bytes: &[u8]) -> Result<(BitReader<'_>, PacketHeader, u64), DecodeError> {
    let mut r = BitReader::new(bytes);
    if r.read_u8()? != MAGIC {
        return Err(DecodeError::Invalid("magic"));
    }
    let header = PacketHeader::read(&mut r)?;
    let kind = r.read(3)?;
    Ok((r, header, kind))
}

// ---- client → server --------------------------------------------------------------------

pub fn encode_client(header: &PacketHeader, msg: &ClientMessage) -> Vec<u8> {
    match msg {
        ClientMessage::Hello { protocol, client_time_us, champion, resume, spectate, queue, roster } => {
            let mut w = begin(header, 0);
            w.write_u16(*protocol);
            w.write_u32(*client_time_us);
            write_champion(&mut w, *champion);
            w.write_u64(*resume);
            w.write_bool(*spectate);
            w.write_bool(queue.is_some());
            if let Some(q) = queue {
                w.write_u8(*q);
            }
            w.write_u64(*roster);
            w.finish()
        }
        ClientMessage::Input { client_time_us, event_ack, snapshot_ack, commands } => {
            let mut w = begin(header, 1);
            w.write_u32(*client_time_us);
            w.write_u32(*event_ack);
            w.write_u32(*snapshot_ack);
            let n = commands.len().min(MAX_COMMANDS_PER_PACKET);
            w.write(n as u64, 4);
            for c in &commands[commands.len() - n..] {
                write_command(&mut w, c);
            }
            w.finish()
        }
        ClientMessage::Bye => begin(header, 2).finish(),
        ClientMessage::Lobby(a) => {
            let mut w = begin(header, 3);
            match a {
                LobbyAction::Reroll => w.write(0, 2),
                LobbyAction::Take(c) => {
                    w.write(1, 2);
                    write_champion(&mut w, Some(*c));
                }
                LobbyAction::Ready(r) => {
                    w.write(2, 2);
                    w.write_bool(*r);
                }
                LobbyAction::Bots(t) => {
                    w.write(3, 2);
                    w.write(*t as u64 & 3, 2);
                }
            }
            w.finish()
        }
        ClientMessage::MapRequest { hash, have } => {
            let mut w = begin(header, 4);
            hash.write(&mut w);
            w.write_u32(*have);
            w.finish()
        }
        ClientMessage::Inspect { unit } => {
            let mut w = begin(header, 5);
            w.write_u32(unit.0);
            w.finish()
        }
        ClientMessage::Ping { kind, at, target } => {
            let mut w = begin(header, 6);
            w.write(kind.wire() as u64, 3);
            write_vec2(&mut w, *at);
            w.write_bool(target.is_some());
            if let Some(t) = target {
                w.write_u32(t.0);
            }
            w.finish()
        }
        ClientMessage::Upload { file, total, offset, bytes } => {
            let mut w = begin(header, 7);
            file.write(&mut w);
            w.write_u32(*total);
            w.write_u32(*offset);
            let n = bytes.len().min(MAP_CHUNK_BYTES);
            w.write_u16(n as u16);
            for b in &bytes[..n] {
                w.write_u8(*b);
            }
            w.finish()
        }
    }
}

pub fn decode_client(bytes: &[u8]) -> Result<(PacketHeader, ClientMessage), DecodeError> {
    let (mut r, header, kind) = open(bytes)?;
    let msg = match kind {
        0 => {
            let protocol = r.read_u16()?;
            let client_time_us = r.read_u32()?;
            // An older client stops after the clock: nothing more to read (it gets a reject).
            let current = protocol == crate::PROTOCOL_VERSION;
            let champion = if current { read_champion(&mut r)? } else { None };
            let resume = if current { r.read_u64()? } else { 0 };
            let spectate = current && r.read_bool()?;
            let queue = if current && r.read_bool()? { Some(r.read_u8()?) } else { None };
            let roster = if current { r.read_u64()? } else { 0 };
            ClientMessage::Hello { protocol, client_time_us, champion, resume, spectate, queue, roster }
        }
        1 => {
            let client_time_us = r.read_u32()?;
            let event_ack = r.read_u32()?;
            let snapshot_ack = r.read_u32()?;
            let n = r.read(4)? as usize;
            if n > MAX_COMMANDS_PER_PACKET {
                return Err(DecodeError::Invalid("command count"));
            }
            let commands = (0..n).map(|_| read_command(&mut r)).collect::<Result<_, _>>()?;
            ClientMessage::Input { client_time_us, event_ack, snapshot_ack, commands }
        }
        2 => ClientMessage::Bye,
        3 => ClientMessage::Lobby(match r.read(2)? {
            0 => LobbyAction::Reroll,
            1 => LobbyAction::Take(read_champion(&mut r)?.ok_or(DecodeError::Invalid("champion"))?),
            2 => LobbyAction::Ready(r.read_bool()?),
            3 => LobbyAction::Bots(r.read(2)? as u8),
            _ => return Err(DecodeError::Invalid("lobby action")),
        }),
        4 => ClientMessage::MapRequest { hash: ContentId::read(&mut r)?, have: r.read_u32()? },
        5 => ClientMessage::Inspect { unit: UnitId(r.read_u32()?) },
        6 => {
            let kind = PingKind::from_wire(r.read(3)? as u8).ok_or(DecodeError::Invalid("ping kind"))?;
            let at = read_vec2(&mut r)?;
            let target = if r.read_bool()? { Some(UnitId(r.read_u32()?)) } else { None };
            ClientMessage::Ping { kind, at, target }
        }
        7 => {
            let file = ContentId::read(&mut r)?;
            let (total, offset, n) = (r.read_u32()?, r.read_u32()?, r.read_u16()? as usize);
            if n > MAP_CHUNK_BYTES || total as usize > mftr_sim::data::MAX_INPUT {
                return Err(DecodeError::Invalid("upload"));
            }
            let bytes = (0..n).map(|_| r.read_u8()).collect::<Result<Vec<u8>, _>>()?;
            ClientMessage::Upload { file, total, offset, bytes }
        }
        _ => return Err(DecodeError::Invalid("message kind")),
    };
    Ok((header, msg))
}

fn write_scoreboard(w: &mut BitWriter, b: &Scoreboard) {
    write_time(w, b.started_at);
    w.write(b.towers[0] as u64, 5);
    w.write(b.towers[1] as u64, 5);
    w.write(b.rows.len().min(MAX_SCORE_ROWS) as u64, 5);
    for row in b.rows.iter().take(MAX_SCORE_ROWS) {
        w.write_u32(row.unit.0);
        write_champion(w, Some(row.champion));
        write_team(w, row.team);
        w.write_bool(row.bot);
        w.write(row.level as u64, 5);
        for (n, bits) in [(row.kills, 10), (row.deaths, 10), (row.assists, 10), (row.cs, 13)] {
            w.write(n.min((1 << bits) - 1) as u64, bits);
        }
        w.write(row.damage.min(MAX_DAMAGE) as u64, 24);
        for i in row.items {
            w.write_u8(i);
        }
        for a in row.augments {
            w.write_u8(a);
        }
        w.write(row.respawn_ds.min((1 << 12) - 1) as u64, 12);
        w.write(row.spell_f as u64, 2);
    }
}

/// The most a score row's 24 bits hold.
const MAX_DAMAGE: u32 = (1 << 24) - 1;

fn read_scoreboard(r: &mut BitReader) -> Result<Scoreboard, DecodeError> {
    let started_at = read_time(r)?;
    let towers = [r.read(5)? as u8, r.read(5)? as u8];
    let n = r.read(5)? as usize;
    if n > MAX_SCORE_ROWS {
        return Err(DecodeError::Invalid("score rows"));
    }
    let mut rows = Vec::with_capacity(n);
    for _ in 0..n {
        let unit = UnitId(r.read_u32()?);
        let champion = read_champion(r)?.ok_or(DecodeError::Invalid("champion"))?;
        let team = read_team(r)?;
        let bot = r.read_bool()?;
        let level = r.read(5)? as u8;
        let (kills, deaths, assists, cs) =
            (r.read(10)? as u16, r.read(10)? as u16, r.read(10)? as u16, r.read(13)? as u16);
        let damage = r.read(24)? as u32;
        let mut items = [0u8; INVENTORY];
        for i in items.iter_mut() {
            *i = r.read_u8()?;
        }
        let mut augments = [0u8; mftr_sim::augments::SLOTS];
        for a in augments.iter_mut() {
            *a = r.read_u8()?;
        }
        let respawn_ds = r.read(12)? as u16;
        let spell_f = r.read(2)? as u8;
        rows.push(ScoreRow {
            unit,
            champion,
            team,
            bot,
            level,
            kills,
            deaths,
            assists,
            cs,
            damage,
            items,
            augments,
            respawn_ds,
            spell_f,
        });
    }
    Ok(Scoreboard { started_at, towers, rows })
}

fn write_unit_info(w: &mut BitWriter, i: &UnitInfo) {
    w.write_u32(i.unit.0);
    for v in [
        i.attack_damage,
        i.ability_power,
        i.armor,
        i.magic_resist,
        i.attack_speed_milli,
        i.attack_range,
        i.move_speed,
        i.ability_haste,
        i.health_regen_tenths,
    ] {
        w.write_u16(v);
    }
    w.write_u8(i.life_steal_pct);
    for v in i.items {
        w.write_u8(v);
    }
    for v in i.augments {
        w.write_u8(v);
    }
    for v in i.anvils {
        w.write_u16(v);
    }
    let n = i.effects.len().min(MAX_INFO_EFFECTS);
    w.write(n as u64, 5);
    for e in &i.effects[..n] {
        w.write(e.kind as u64, 5);
        w.write_u16(e.tenths);
        w.write_u16(e.value);
    }
}

fn read_unit_info(r: &mut BitReader) -> Result<UnitInfo, DecodeError> {
    let unit = UnitId(r.read_u32()?);
    let mut v = [0u16; 9];
    for x in v.iter_mut() {
        *x = r.read_u16()?;
    }
    let life_steal_pct = r.read_u8()?;
    let mut items = [0u8; INVENTORY];
    for x in items.iter_mut() {
        *x = r.read_u8()?;
    }
    let mut augments = [0u8; mftr_sim::augments::SLOTS];
    for x in augments.iter_mut() {
        *x = r.read_u8()?;
    }
    let mut anvils = [0u16; 8];
    for x in anvils.iter_mut() {
        *x = r.read_u16()?;
    }
    let n = r.read(5)? as usize;
    if n > MAX_INFO_EFFECTS {
        return Err(DecodeError::Invalid("effect count"));
    }
    let mut effects = Vec::with_capacity(n);
    for _ in 0..n {
        let kind = InfoEffectKind::from_u8(r.read(5)? as u8).ok_or(DecodeError::Invalid("effect kind"))?;
        effects.push(InfoEffect { kind, tenths: r.read_u16()?, value: r.read_u16()? });
    }
    Ok(UnitInfo {
        unit,
        attack_damage: v[0],
        ability_power: v[1],
        armor: v[2],
        magic_resist: v[3],
        attack_speed_milli: v[4],
        attack_range: v[5],
        move_speed: v[6],
        ability_haste: v[7],
        health_regen_tenths: v[8],
        life_steal_pct,
        items,
        augments,
        anvils,
        effects,
    })
}

// ---- server → client --------------------------------------------------------------------

pub fn encode_server(header: &PacketHeader, msg: &ServerMessage) -> Vec<u8> {
    match msg {
        ServerMessage::Welcome {
            player,
            unit,
            team,
            map,
            champion,
            home,
            rules,
            tick,
            tick_hz,
            since_tick_us,
            time_echo,
            token,
            spectator,
            mode,
            map_spec,
        } => {
            let mut w = begin(header, 0);
            w.write_u8(player.0);
            w.write_u32(unit.0);
            w.write_bool(*team == Team::Red);
            w.write_u8(*map as u8);
            write_champion(&mut w, Some(*champion));
            write_vec2(&mut w, *home);
            w.write(rules.start_level as u64, 5);
            w.write_f32(rules.start_gold);
            w.write_f32(rules.passive_gold);
            w.write_bool(rules.ranked);
            w.write_bool(rules.augments);
            w.write_bool(rules.hyper);
            w.write_bool(rules.horde);
            w.write_u32(tick.0);
            w.write_u8(*tick_hz);
            w.write_u32(*since_tick_us);
            write_echo(&mut w, time_echo);
            w.write_u64(*token);
            w.write_bool(*spectator);
            w.write(*mode as u64, 4);
            w.write_bool(map_spec.is_some());
            if let Some((hash, len)) = map_spec {
                hash.write(&mut w);
                w.write_u32(*len);
            }
            w.finish()
        }
        ServerMessage::MapChunk { hash, total, offset, bytes } => {
            let mut w = begin(header, 4);
            hash.write(&mut w);
            w.write_u32(*total);
            w.write_u32(*offset);
            let n = bytes.len().min(MAP_CHUNK_BYTES);
            w.write_u16(n as u16);
            for b in &bytes[..n] {
                w.write_u8(*b);
            }
            w.finish()
        }
        ServerMessage::Inspect(info) => {
            let mut w = begin(header, 6);
            write_unit_info(&mut w, info);
            w.finish()
        }
        ServerMessage::Roster { files, host, budget } => {
            let mut w = begin(header, 7);
            w.write_bool(*budget);
            w.write_u8(*host);
            let n = files.len().min(crate::champions::MAX_ROSTER);
            w.write_u8(n as u8);
            for (hash, len) in &files[..n] {
                hash.write(&mut w);
                w.write_u32(*len);
            }
            w.finish()
        }
        ServerMessage::Queues(queues) => {
            let mut w = begin(header, 5);
            let n = queues.len().min(MAX_QUEUES);
            w.write_u8(n as u8);
            for q in &queues[..n] {
                w.write(q.mode as u64, 4);
                w.write_bool(q.coop);
                let name = truncate_utf8(&q.map, MAX_QUEUE_NAME);
                w.write_u8(name.len() as u8);
                for b in name.bytes() {
                    w.write_u8(b);
                }
                w.write_u16(q.humans);
                w.write_u16(q.matches);
            }
            w.finish()
        }
        ServerMessage::Snapshot(s) => {
            let mut w = begin(header, 1);
            w.write_u32(s.tick.0);
            w.write_u32(s.since_tick_us);
            w.write_bool(s.time_echo.is_some());
            if let Some(e) = &s.time_echo {
                write_echo(&mut w, e);
            }
            w.write_u32(s.last_cmd_seq);
            let n = s.reports.len().min(MAX_REPORTS_PER_SNAPSHOT);
            w.write(n as u64, 4);
            for rep in &s.reports[s.reports.len() - n..] {
                w.write_u32(rep.seq);
                w.write_u32(rep.applied_tick.0);
                w.write(rep.applied_sub.get() as u64, 6);
                let half_ms = (rep.lead_us as f64 / 500.0).round().clamp(i16::MIN as f64, i16::MAX as f64) as i16;
                w.write_i16(half_ms);
            }
            w.write_bool(s.own.is_some());
            if let Some((id, st)) = &s.own {
                w.write_u32(id.0);
                write_unit_state(&mut w, st);
            }
            w.write_bool(s.baseline.is_some());
            if let Some(b) = s.baseline {
                w.write_u32(b.0);
            }
            let n = s.others.len().min(MAX_UNITS_PER_SNAPSHOT);
            w.write_u16(n as u16);
            for o in &s.others[..n] {
                write_update(&mut w, o);
            }
            let n = s.removed.len().min(MAX_UNITS_PER_SNAPSHOT);
            w.write_u16(n as u16);
            for id in &s.removed[..n] {
                w.write_u32(id.0);
            }
            let n = s.events.len().min(MAX_EVENTS_PER_SNAPSHOT);
            let events = &s.events[..n];
            let mut records = Vec::new();
            let mut i = 0;
            while i < n {
                let len = volley_len(events, i);
                records.push((i, len));
                i += len;
            }
            w.write(records.len() as u64, 6);
            for (i, len) in records {
                let (seq, e) = &events[i];
                w.write_u32(*seq);
                match e {
                    SimEvent::MissileSpawned(first) if len > 1 => {
                        w.write(VOLLEY, EVENT_BITS);
                        write_missile(&mut w, first);
                        w.write((len - 1) as u64, 3);
                        for (_, extra) in &events[i + 1..i + len] {
                            if let SimEvent::MissileSpawned(m) = extra {
                                write_vec2(&mut w, m.dir);
                                w.write(m.shot as u64, 4);
                            }
                        }
                    }
                    _ => write_event(&mut w, e),
                }
            }
            w.write_bool(s.scoreboard.is_some());
            if let Some(b) = &s.scoreboard {
                write_scoreboard(&mut w, b);
            }
            w.write_bool(s.horde.is_some());
            if let Some(h) = &s.horde {
                w.write_u32(h.wave);
                w.write_u32(h.cleared);
                w.write_u16(h.enemies);
                w.write_u16(h.incoming);
                write_opt_time(&mut w, h.next_wave_at);
                w.write_bool(h.boss.is_some());
                if let Some((id, health, max_health)) = h.boss {
                    w.write_u32(id.0);
                    w.write_u16(health);
                    w.write_u16(max_health);
                }
                w.write_u16(h.base.0);
                w.write_u16(h.base.1);
                w.write_bool(h.won);
                w.write_bool(h.ended);
            }
            w.finish()
        }
        ServerMessage::Reject { reason } => {
            let mut w = begin(header, 2);
            w.write_u8(*reason as u8);
            w.finish()
        }
        ServerMessage::Lobby(l) => {
            let mut w = begin(header, 3);
            w.write_u8(l.you.0);
            w.write(l.slots.len().min(MAX_LOBBY_SLOTS) as u64, 5);
            for s in l.slots.iter().take(MAX_LOBBY_SLOTS) {
                w.write_u8(s.player.0);
                w.write_bool(s.team == Team::Red);
                write_champion(&mut w, s.champion);
                w.write(s.rerolls as u64, 3);
                w.write_bool(s.ready);
                w.write_bool(s.bot);
                w.write_bool(s.brought);
            }
            w.write(l.bench.len().min(MAX_LOBBY_SLOTS) as u64, 5);
            for c in l.bench.iter().take(MAX_LOBBY_SLOTS) {
                write_champion(&mut w, Some(*c));
            }
            w.write_u32(l.starts_in_ms);
            w.write(l.mode as u64, 4);
            w.write_bool(l.pick);
            w.write_bool(l.midgame);
            let map = truncate_utf8(&l.map, MAX_QUEUE_NAME);
            w.write_u8(map.len() as u8);
            for b in map.bytes() {
                w.write_u8(b);
            }
            w.write_bool(l.bots.is_some());
            if let Some(b) = l.bots {
                w.write(b.tier as u64 & 3, 2);
                for v in b.votes {
                    w.write(v.min(15) as u64, 4);
                }
                w.write_bool(b.mine.is_some());
                w.write(b.mine.unwrap_or(0) as u64 & 3, 2);
            }
            w.write_bool(l.bring);
            w.write_bool(l.budget);
            let n = l.brought.len().min(crate::champions::MAX_BROUGHT);
            w.write(n as u64, 4);
            for (id, len) in &l.brought[..n] {
                id.write(&mut w);
                w.write_u32(*len);
            }
            l.upload.file.write(&mut w);
            w.write_u32(l.upload.have);
            let why = truncate_utf8(&l.upload.refusal, MAX_REFUSAL);
            w.write_u8(why.len() as u8);
            for b in why.bytes() {
                w.write_u8(b);
            }
            w.finish()
        }
    }
}

pub fn decode_server(bytes: &[u8]) -> Result<(PacketHeader, ServerMessage), DecodeError> {
    let (mut r, header, kind) = open(bytes)?;
    let msg = match kind {
        0 => ServerMessage::Welcome {
            player: PlayerId(r.read_u8()?),
            unit: UnitId(r.read_u32()?),
            team: if r.read_bool()? { Team::Red } else { Team::Blue },
            map: MapId::from_u8(r.read_u8()?).ok_or(DecodeError::Invalid("map id"))?,
            champion: read_champion(&mut r)?.ok_or(DecodeError::Invalid("champion"))?,
            home: read_vec2(&mut r)?,
            rules: Rules {
                start_level: r.read(5)? as u8,
                start_gold: read_finite(&mut r)?,
                passive_gold: read_finite(&mut r)?,
                ranked: r.read_bool()?,
                augments: r.read_bool()?,
                hyper: r.read_bool()?,
                horde: r.read_bool()?,
            },
            tick: Tick(r.read_u32()?),
            tick_hz: r.read_u8()?,
            since_tick_us: r.read_u32()?,
            time_echo: read_echo(&mut r)?,
            token: r.read_u64()?,
            spectator: r.read_bool()?,
            mode: GameMode::from_u8(r.read(4)? as u8).ok_or(DecodeError::Invalid("game mode"))?,
            map_spec: if r.read_bool()? { Some((ContentId::read(&mut r)?, r.read_u32()?)) } else { None },
        },
        4 => {
            let (hash, total, offset) = (ContentId::read(&mut r)?, r.read_u32()?, r.read_u32()?);
            let n = r.read_u16()? as usize;
            if n > MAP_CHUNK_BYTES || total as usize > mftr_sim::mapspec::MAX_TEXT_BYTES {
                return Err(DecodeError::Invalid("map chunk"));
            }
            let bytes = (0..n).map(|_| r.read_u8()).collect::<Result<Vec<u8>, _>>()?;
            ServerMessage::MapChunk { hash, total, offset, bytes }
        }
        5 => {
            let n = r.read_u8()? as usize;
            if n > MAX_QUEUES {
                return Err(DecodeError::Invalid("queue count"));
            }
            let mut queues = Vec::with_capacity(n);
            for _ in 0..n {
                let mode = GameMode::from_u8(r.read(4)? as u8).ok_or(DecodeError::Invalid("game mode"))?;
                let coop = r.read_bool()?;
                let len = r.read_u8()? as usize;
                if len > MAX_QUEUE_NAME {
                    return Err(DecodeError::Invalid("queue name"));
                }
                let bytes = (0..len).map(|_| r.read_u8()).collect::<Result<Vec<u8>, _>>()?;
                let map = String::from_utf8(bytes).map_err(|_| DecodeError::Invalid("queue name"))?;
                queues.push(QueueInfo { mode, coop, map, humans: r.read_u16()?, matches: r.read_u16()? });
            }
            ServerMessage::Queues(queues)
        }
        6 => ServerMessage::Inspect(Box::new(read_unit_info(&mut r)?)),
        7 => {
            let budget = r.read_bool()?;
            let host = r.read_u8()?;
            let n = r.read_u8()? as usize;
            if n > crate::champions::MAX_ROSTER {
                return Err(DecodeError::Invalid("roster size"));
            }
            let files = (0..n)
                .map(|_| Ok((ContentId::read(&mut r)?, r.read_u32()?)))
                .collect::<Result<Vec<_>, DecodeError>>()?;
            if host as usize > files.len() {
                return Err(DecodeError::Invalid("roster size"));
            }
            ServerMessage::Roster { files, host, budget }
        }
        1 => {
            let tick = Tick(r.read_u32()?);
            let since_tick_us = r.read_u32()?;
            let time_echo = if r.read_bool()? { Some(read_echo(&mut r)?) } else { None };
            let last_cmd_seq = r.read_u32()?;
            let n = r.read(4)? as usize;
            if n > MAX_REPORTS_PER_SNAPSHOT {
                return Err(DecodeError::Invalid("report count"));
            }
            let mut reports = Vec::with_capacity(n);
            for _ in 0..n {
                let seq = r.read_u32()?;
                let applied_tick = Tick(r.read_u32()?);
                let applied_sub = SubTick::new(r.read(6)? as u8);
                let lead_us = r.read_i16()? as i32 * 500;
                reports.push(CommandReport { seq, applied_tick, applied_sub, lead_us });
            }
            let own = if r.read_bool()? { Some((UnitId(r.read_u32()?), read_unit_state(&mut r)?)) } else { None };
            let baseline = if r.read_bool()? { Some(Tick(r.read_u32()?)) } else { None };
            let count = r.read_u16()? as usize;
            if count > MAX_UNITS_PER_SNAPSHOT {
                return Err(DecodeError::Invalid("unit count"));
            }
            let mut others = Vec::with_capacity(count);
            for _ in 0..count {
                others.push(read_update(&mut r)?);
            }
            let count = r.read_u16()? as usize;
            if count > MAX_UNITS_PER_SNAPSHOT {
                return Err(DecodeError::Invalid("removed count"));
            }
            let mut removed = Vec::with_capacity(count);
            for _ in 0..count {
                removed.push(UnitId(r.read_u32()?));
            }
            let n = r.read(6)? as usize;
            if n > MAX_EVENTS_PER_SNAPSHOT {
                return Err(DecodeError::Invalid("event count"));
            }
            let mut events = Vec::with_capacity(n);
            for _ in 0..n {
                let seq = r.read_u32()?;
                let kind = r.read(EVENT_BITS)?;
                if kind != VOLLEY {
                    events.push((seq, read_event_of(kind, &mut r)?));
                    continue;
                }
                let first = read_missile(&mut r)?;
                events.push((seq, SimEvent::MissileSpawned(first)));
                for k in 1..=r.read(3)? as u32 {
                    let (dir, shot) = (read_vec2(&mut r)?, r.read(4)? as u8);
                    let m = Missile { id: first.id.wrapping_add(k), dir, shot, ..first };
                    events.push((seq.wrapping_add(k), SimEvent::MissileSpawned(m)));
                }
                if events.len() > MAX_EVENTS_PER_SNAPSHOT {
                    return Err(DecodeError::Invalid("event count"));
                }
            }
            let scoreboard = if r.read_bool()? { Some(Box::new(read_scoreboard(&mut r)?)) } else { None };
            let horde = if r.read_bool()? {
                Some(HordeStatus {
                    wave: r.read_u32()?,
                    cleared: r.read_u32()?,
                    enemies: r.read_u16()?,
                    incoming: r.read_u16()?,
                    next_wave_at: read_opt_time(&mut r)?,
                    boss: if r.read_bool()? {
                        Some((UnitId(r.read_u32()?), r.read_u16()?, r.read_u16()?))
                    } else {
                        None
                    },
                    base: (r.read_u16()?, r.read_u16()?),
                    won: r.read_bool()?,
                    ended: r.read_bool()?,
                })
            } else {
                None
            };
            ServerMessage::Snapshot(Box::new(Snapshot {
                tick,
                since_tick_us,
                time_echo,
                last_cmd_seq,
                reports,
                own,
                baseline,
                others,
                removed,
                events,
                scoreboard,
                horde,
            }))
        }
        2 => ServerMessage::Reject {
            reason: match r.read_u8()? {
                0 => RejectReason::ProtocolMismatch,
                1 => RejectReason::ServerFull,
                2 => RejectReason::ServerBusy,
                3 => RejectReason::NothingToWatch,
                4 => RejectReason::Closing,
                _ => return Err(DecodeError::Invalid("reject reason")),
            },
        },
        3 => {
            let you = PlayerId(r.read_u8()?);
            let n = r.read(5)? as usize;
            let mut slots = Vec::with_capacity(n);
            for _ in 0..n {
                slots.push(LobbySlot {
                    player: PlayerId(r.read_u8()?),
                    team: if r.read_bool()? { Team::Red } else { Team::Blue },
                    champion: read_lobby_champion(&mut r)?,
                    rerolls: r.read(3)? as u8,
                    ready: r.read_bool()?,
                    bot: r.read_bool()?,
                    brought: r.read_bool()?,
                });
            }
            let n = r.read(5)? as usize;
            // A bench champion not loaded here yet is left off until it is.
            let bench = (0..n)
                .map(|_| read_lobby_champion(&mut r))
                .collect::<Result<Vec<_>, _>>()?
                .into_iter()
                .flatten()
                .collect();
            let starts_in_ms = r.read_u32()?;
            let mode = GameMode::from_u8(r.read(4)? as u8).ok_or(DecodeError::Invalid("game mode"))?;
            let (pick, midgame) = (r.read_bool()?, r.read_bool()?);
            let len = r.read_u8()? as usize;
            if len > MAX_QUEUE_NAME {
                return Err(DecodeError::Invalid("map name"));
            }
            let bytes = (0..len).map(|_| r.read_u8()).collect::<Result<Vec<u8>, _>>()?;
            let map = String::from_utf8(bytes).map_err(|_| DecodeError::Invalid("map name"))?;
            let bots = if r.read_bool()? {
                let tier = r.read(2)? as u8;
                let mut votes = [0u8; 4];
                for v in votes.iter_mut() {
                    *v = r.read(4)? as u8;
                }
                let has = r.read_bool()?;
                let mine = r.read(2)? as u8;
                Some(BotsChoice { tier, votes, mine: has.then_some(mine) })
            } else {
                None
            };
            let (bring, budget) = (r.read_bool()?, r.read_bool()?);
            let n = r.read(4)? as usize;
            if n > crate::champions::MAX_BROUGHT {
                return Err(DecodeError::Invalid("brought champions"));
            }
            let brought =
                (0..n).map(|_| Ok((ContentId::read(&mut r)?, r.read_u32()?))).collect::<Result<_, DecodeError>>()?;
            let file = ContentId::read(&mut r)?;
            let have = r.read_u32()?;
            let len = r.read_u8()? as usize;
            if len > MAX_REFUSAL {
                return Err(DecodeError::Invalid("refusal"));
            }
            let bytes = (0..len).map(|_| r.read_u8()).collect::<Result<Vec<u8>, _>>()?;
            let refusal = String::from_utf8(bytes).map_err(|_| DecodeError::Invalid("refusal"))?;
            ServerMessage::Lobby(Box::new(LobbyState {
                you,
                slots,
                bench,
                starts_in_ms,
                mode,
                map,
                pick,
                midgame,
                bots,
                bring,
                budget,
                brought,
                upload: UploadState { file, have, refusal },
            }))
        }
        _ => return Err(DecodeError::Invalid("message kind")),
    };
    Ok((header, msg))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hdr() -> PacketHeader {
        PacketHeader { seq: 7, ack: 3, ack_bits: 0b1011 }
    }

    #[test]
    fn input_round_trip() {
        let c =
            |seq: u32, kind| Command { player: PlayerId(0), seq, tick: Tick(1234 + seq), sub: SubTick::new(17), kind };
        let commands = vec![
            c(41, CommandKind::MoveTo(QPoint { x: 4000, y: 60000 })),
            c(42, CommandKind::Stop),
            c(43, CommandKind::Cast { slot: 5, target: QPoint { x: 7, y: 9 } }),
            c(44, CommandKind::Attack(UnitId(812))),
            c(45, CommandKind::AttackMove(QPoint { x: 1, y: 65535 })),
            c(46, CommandKind::LevelUp(3)),
            c(47, CommandKind::Buy(25)),
            c(48, CommandKind::Sell(5)),
            c(49, CommandKind::Undo),
            c(50, CommandKind::PickAugment(2)),
            c(51, CommandKind::RerollAugment(2)),
            c(52, CommandKind::SwapItems { a: 5, b: 0 }),
        ];
        // At most 8 commands per packet: two packets cover every kind.
        for commands in [commands[..8].to_vec(), commands[8..].to_vec()] {
            let msg = ClientMessage::Input { client_time_us: 0xABCD_1234, event_ack: 99, snapshot_ack: 1230, commands };
            let bytes = encode_client(&hdr(), &msg);
            assert_eq!(decode_client(&bytes).unwrap(), (hdr(), msg));
        }
        let hello = ClientMessage::Hello {
            protocol: crate::PROTOCOL_VERSION,
            client_time_us: 5,
            champion: Some(ChampionId::Vesper),
            resume: 0xdead_beef_0123_4567,
            spectate: true,
            queue: Some(7),
            roster: 0,
        };
        assert_eq!(decode_client(&encode_client(&hdr(), &hello)).unwrap().1, hello);
        let hello = ClientMessage::Hello {
            protocol: crate::PROTOCOL_VERSION,
            client_time_us: 5,
            champion: None,
            resume: 0,
            spectate: false,
            queue: None,
            roster: 0,
        };
        assert_eq!(decode_client(&encode_client(&hdr(), &hello)).unwrap().1, hello);
        for a in [LobbyAction::Reroll, LobbyAction::Take(ChampionId::Shade), LobbyAction::Ready(true)] {
            let msg = ClientMessage::Lobby(a);
            assert_eq!(decode_client(&encode_client(&hdr(), &msg)).unwrap().1, msg);
        }
    }

    #[test]
    fn lobby_round_trip() {
        let slot = |p: u8, c: ChampionId| LobbySlot {
            player: PlayerId(p),
            team: if p.is_multiple_of(2) { Team::Blue } else { Team::Red },
            champion: Some(c),
            rerolls: p % 3,
            ready: p % 2 == 1,
            bot: p > 6,
            brought: p == 3,
        };
        let msg = ServerMessage::Lobby(Box::new(LobbyState {
            you: PlayerId(4),
            slots: ChampionId::ALL.iter().enumerate().map(|(i, c)| slot(i as u8 + 2, *c)).collect(),
            bench: vec![ChampionId::Lumen, ChampionId::Ember],
            starts_in_ms: 42_000,
            mode: GameMode::Classic,
            map: "Crossroads".into(),
            pick: true,
            midgame: true,
            bots: Some(BotsChoice { tier: 2, votes: [0, 1, 2, 0], mine: Some(2) }),
            bring: true,
            budget: false,
            brought: vec![(ContentId::of("a"), 2400), (ContentId::of("b"), 64_000)],
            upload: UploadState { file: ContentId::of("c"), have: 1800, refusal: "x".repeat(MAX_REFUSAL) },
        }));
        let bytes = encode_server(&hdr(), &msg);
        assert!(bytes.len() <= crate::MAX_PAYLOAD_BYTES, "{} bytes", bytes.len());
        assert_eq!(decode_server(&bytes).unwrap().1, msg);
        let up = ClientMessage::Upload {
            file: ContentId::of("x"),
            total: 5000,
            offset: 900,
            bytes: vec![b'x'; MAP_CHUNK_BYTES],
        };
        let bytes = encode_client(&hdr(), &up);
        assert!(bytes.len() <= crate::MAX_PAYLOAD_BYTES, "{} bytes", bytes.len());
        assert_eq!(decode_client(&bytes).unwrap().1, up);
        // A whole roster, the server's own and every brought champion, fits one packet.
        let files = (0..crate::champions::MAX_ROSTER).map(|i| (ContentId::of(&i.to_string()), 64_000)).collect();
        let roster = ServerMessage::Roster { files, host: 21, budget: false };
        let bytes = encode_server(&hdr(), &roster);
        assert!(bytes.len() <= crate::MAX_PAYLOAD_BYTES, "{} bytes", bytes.len());
        assert_eq!(decode_server(&bytes).unwrap().1, roster);
        let vote = ClientMessage::Lobby(LobbyAction::Bots(3));
        assert_eq!(decode_client(&encode_client(&hdr(), &vote)).unwrap().1, vote);
    }

    /// 17 §8: a ping, every kind, with and without a target.
    #[test]
    fn pings_round_trip() {
        for (i, kind) in PingKind::ALL.into_iter().enumerate() {
            let target = (i % 2 == 0).then_some(UnitId(77 + i as u32));
            let msg = ClientMessage::Ping { kind, at: Vec2::new(100.0 * i as f32, 4321.75), target };
            assert_eq!(decode_client(&encode_client(&hdr(), &msg)).unwrap().1, msg);
        }
    }

    /// Facing travels in 10 bits: every direction comes back within half a step (0.18°).
    #[test]
    fn facing_round_trips_within_half_a_step() {
        for i in 0..3600 {
            let a = i as f32 / 3600.0 * std::f32::consts::TAU;
            let q = facing_to_wire(Vec2::new(a.cos(), a.sin()));
            assert!(q < 1024);
            let back = facing_from_wire(q);
            let err = (back - a).rem_euclid(std::f32::consts::TAU);
            let err = err.min(std::f32::consts::TAU - err);
            assert!(err.to_degrees() <= 360.0 / 1024.0 / 2.0 + 1e-3, "{a} -> {q} -> {back}");
        }
        assert_eq!(facing_to_wire(Vec2::new(1.0, 0.0)), 0);
        assert_eq!(facing_to_wire(Vec2::new(0.0, -1.0)), 768);
    }

    fn sample_state() -> UnitState {
        UnitState {
            pos: Vec2::new(1_234.567_9, 9_876.543),
            order: Order::Attack(UnitId(17)),
            move_speed: 325.0,
            detour: Some(Vec2::new(1_300.125, 9_800.5)),
            stuck: 2,
            path: {
                let mut p = Path::EMPTY;
                p.points[..3].copy_from_slice(&[Vec2::new(5.5, 6.25), Vec2::new(7.0, 8.0), Vec2::new(9.5, 1.0)]);
                p.len = 3;
                p.next = 1;
                p.complete = false;
                p
            },
            cast: Some(Cast {
                slot: 3,
                dir: Vec2::new(0.6, -0.8),
                point: Vec2::new(10.1, 20.2),
                fire_at: SimTime(123_457),
                seq: 41,
                mobile: true,
                variant: 5,
            }),
            attack: Some(AttackWindup { target: UnitId(17), fire_at: SimTime(123_460) }),
            attack_ready_at: SimTime(124_000),
            dash: Some(DashMove {
                dir: Vec2::new(0.0, 1.0),
                to: Vec2::new(5.0, 330.0),
                speed: 1000.0,
                end_at: SimTime(124_100),
                strike: Some((UnitId(23), 11)),
                recover: SimDuration(154),
                variant: 2,
                mode: DashMode::Recoil,
            }),
            stunned_until: SimTime(99_999),
            rooted_until: SimTime(99_998),
            slow: 40,
            slowed_until: SimTime(99_997),
            cooldowns: [1, 2, 3, 4, 5, 600_000].map(SimTime),
            health: 412.333_3,
            shield: 77.7,
            shield_until: SimTime(130_000),
            respawn_at: Some(SimTime(140_000)),
            echo: Some(EchoCast {
                slot: 2,
                dir: Vec2::new(0.6, 0.8),
                point: Vec2::new(5.5, 6.25),
                at: SimTime(77_777),
                seq: 4242,
                variant: 3,
            }),
            progress: Progress {
                level: 17,
                xp: 1234,
                gold: 2875.25,
                ranks: [5, 3, 1, 2],
                points: 2,
                streak: -3,
                items: [19, 0, 7, 26, 0, 3],
                charges: [0, 0, 2, 0, 0, 5],
                gear: Gear {
                    ready: [0, 0, 0, 77_000, 0, 0].map(SimTime),
                    passive_ready: [0, 0, 98_765, 0].map(SimTime),
                    tally: 7,
                    ..Gear::NONE
                },
                undo: [
                    Trade { items: [10, 0, 7, 26, 0, 3], charges: [0, 0, 0, 0, 0, 0], gold: -2750.0 },
                    Trade { items: [10, 0, 7, 26, 0, 27], charges: [0, 0, 0, 0, 0, 4], gold: 280.0 },
                    Trade { items: [0; INVENTORY], charges: [0; INVENTORY], gold: 0.0 },
                    Trade { items: [0; INVENTORY], charges: [0; INVENTORY], gold: 0.0 },
                ],
                undo_len: 2,
                augments: [17, 2, 0, 0],
                offer: [11, 13, 16],
                drafted: 3,
                rerolled: 0b101,
                golden: 2,
                augment_seed: 0xdead_beef,
                unstable_tiny: true,
                stacks: 37,
                takedowns: 5,
                hyper: true,
                anvil: [5, 0, 15, 0, 9, 0, 0, 0],
                anvil_offer: [17, 21, 24],
                anvils: 3,
                light: 9,
                kills: 12,
                deaths: 3,
                assists: 9,
                cs: 140,
                spell_f: 1,
                camps: 6,
                insight_until: SimTime(91_000),
                cinder_until: SimTime(92_000),
                trinket: 1,
                trinket_charges: 2,
                trinket_ready: SimTime(93_000),
                sweep_until: SimTime(94_000),
            },
            spellblade_until: SimTime(88_888),
            facing: Vec2::new(0.6, -0.8),
            recovery: Some(Recovery { hard_until: SimTime(123_500), until: SimTime(123_800) }),
            buffered: Some(BufferedCast { slot: 4, target: QPoint { x: 1234, y: 5678 }, seq: 77 }),
            attacks: 201,
            potion_rate: 8.0,
            potion_until: SimTime(77_000),
            // Mana spent (01 §9): rides the wire behind one bit.
            resource: 42.5,
            recall_until: SimTime(90_000),
            fx: Fx {
                wounds: 40,
                wounds_until: SimTime(91_000),
                haste: 20,
                haste_until: SimTime(92_000),
                combat_at: SimTime(88_000),
                ..Fx::NONE
            },
            kit: Kit::NONE,
        }
    }

    /// Everything a kit can be in the middle of, at once: it survives the wire.
    #[test]
    fn full_kit_state_round_trips() {
        let state = UnitState {
            kit: Kit {
                stages: [2, 0, 1, 0],
                stage_from: [5, 0, 6, 0].map(SimTime),
                stage_until: [50, 0, 60, 0].map(SimTime),
                heat: 3,
                heat_until: SimTime(70),
                stealth_until: SimTime(71),
                stealth_haste: 20,
                dark_until: SimTime(72),
                guard_until: SimTime(73),
                guard_slot: 1,
                guard_variant: 0,
                form: mftr_sim::ability::FormSpec {
                    duration: SimDuration::from_millis(9000),
                    reach: 75.5,
                    attack_damage_pct: 1,
                    attack_speed_pct: 2,
                    resist_pct: 3,
                    speed_pct: 4,
                    wide_pct: 5,
                    bank_pct: 6,
                    frail_pct: 7,
                    flying: true,
                },
                form_until: SimTime(74),
                bank: 123.5,
                brace_until: SimTime(79),
                brace_slot: 1,
                stored: 8.25,
                flying_until: SimTime(75),
                ride: UnitId(9),
                ride_until: SimTime(76),
                stolen: Some(ChampionId::ALL[4]),
                stolen_until: SimTime(77),
                held: true,
                spent: true,
                robbed: UnitId(13),
                robbed_until: SimTime(81),
                rings: 3,
                rings_by: UnitId(10),
                rings_until: SimTime(78),
                doom_by: UnitId(11),
                doom_until: SimTime(79),
                anchor: Vec2::new(1234.5, 987.0),
                anchor_from: SimTime(83),
                anchor_shield: SimTime(84),
                leashes: [
                    Leash { at: Vec2::new(1.5, 2.5), len: 300.0, until: SimTime(80) },
                    Leash { at: Vec2::new(3.5, 4.5), len: 500.0, until: SimTime(81) },
                ],
                strung_until: SimTime(82),
                worn: UnitId(0),
            },
            ..sample_state()
        };
        let mut w = BitWriter::new();
        write_unit_state(&mut w, &state);
        let bytes = w.finish();
        let back = read_unit_state(&mut BitReader::new(&bytes)).unwrap();
        assert!(back.bits_eq(&state));
        assert_eq!(back.kit, state.kit);
    }

    /// Every item effect at once (stasis, burns, marks...): the own state survives the wire.
    #[test]
    fn full_item_state_round_trips() {
        let mut st = sample_state();
        st.progress.gear = Gear {
            ready: [0, 5, 0, 77, 0, 9].map(SimTime),
            passive_ready: [1, 98_765, 3, 0].map(SimTime),
            tally: 7,
            quest: 1234,
            tithe_spent: 2,
            tithe_at: SimTime(4444),
            spoils_spent: 1,
            spoils_at: SimTime(5555),
            food: 19,
        };
        st.fx = Fx {
            wounds: 40,
            wounds_until: SimTime(1),
            burn: 12.5,
            burn_by: UnitId(9),
            burn_item: 18,
            burn_next: SimTime(2),
            burn_until: SimTime(3),
            sunder: 6,
            sunder_pct: 5,
            sunder_until: SimTime(4),
            expose: 12,
            expose_until: SimTime(5),
            haste: 40,
            haste_until: SimTime(6),
            haste_fade: 2000,
            quick: 20,
            quick_until: SimTime(7),
            light: 20,
            stasis_until: SimTime(8),
            petrify_cut: 60,
            petrify_until: SimTime(9),
            airborne_until: SimTime(10),
            combat_at: SimTime(11),
            hurt_at: SimTime(12),
            dealt_at: SimTime(13),
            combo: UnitId(14),
            combo_at: SimTime(15),
            mark_by: UnitId(16),
            mark_amp: 15,
            mark_until: SimTime(17),
            kindle: 20,
            kindle_until: SimTime(18),
            smolder_at: SimTime(19),
        };
        let mut w = BitWriter::new();
        write_unit_state(&mut w, &st);
        let bytes = w.finish();
        let back = read_unit_state(&mut BitReader::new(&bytes)).unwrap();
        assert!(back.bits_eq(&st));
        assert_eq!(back.fx, st.fx);
        assert_eq!(back.progress.gear, st.progress.gear);
    }

    /// Beams (start, interruption), a lingering area's pulses, item actives, match ends and
    /// pings survive the wire exactly.
    #[test]
    fn beam_events_and_area_pulses_round_trip() {
        use mftr_sim::ability::Effect;
        let beam = Channel {
            variant: 0,
            id: 13,
            owner: UnitId(3),
            team: Team::Red,
            origin: Vec2::new(5.0, 6.0),
            dir: Vec2::new(1.0, 0.0),
            spec: Beam {
                windup: SimDuration::from_millis(850),
                range: 1800.0,
                radius: 70.0,
                duration: SimDuration::from_millis(1500),
                every: SimDuration::from_millis(250),
                damage: Damage { kind: DamageKind::Magic, base: 280.0, ad_ratio: 0.0, ap_ratio: 1.1 },
                cc: Cc::None,
                recoil: 270.5,
            },
            moved: SimTime(8_000),
            spawn_at: SimTime(8_000),
            end_at: SimTime(12_500),
            power: 40.0,
            cast_seq: 43,
            slot: 3,
            strikes: 0,
        };
        let Effect::Area(hail) = ChampionId::Ember.def().abilities[1].effect else { panic!() };
        let fixture = |id, kind| Fixture {
            id,
            owner: UnitId(3),
            team: Team::Blue,
            a: Vec2::new(1.0, 2.5),
            b: Vec2::new(400.0, 2.5),
            radius: 45.0,
            from: SimTime(9_000),
            until: SimTime(12_000),
            slot: 1,
            cast_seq: 5,
            kind,
        };
        let events = [
            SimEvent::FixturePlaced(fixture(1, FixtureKind::Wall { stops_shots: true })),
            SimEvent::FixturePlaced(fixture(2, FixtureKind::Tunnel { speed: 1100.0, shield: 60.0 })),
            SimEvent::FixturePlaced(fixture(3, FixtureKind::Mirror { reach: 800.0, amp: 1.25, uses: 3 })),
            SimEvent::FixtureGone { id: 3, at: SimTime(10_000) },
            SimEvent::FixturePlaced(Fixture { until: mftr_sim::anchor::NEVER, ..fixture(4, FixtureKind::Anchor) }),
            SimEvent::FixturePlaced(fixture(5, FixtureKind::Hold)),
            SimEvent::FixturePlaced(fixture(
                6,
                FixtureKind::Tide { with_pct: 25, against_pct: 35, out: true, turned: SimTime(9_000) },
            )),
            SimEvent::Held { unit: UnitId(3), by: UnitId(4), at: SimTime(10_002), own: true },
            SimEvent::Slammed { unit: UnitId(3), by: UnitId(4), pos: Vec2::new(1.5, 2.0), at: SimTime(10_001) },
            SimEvent::Tied(TIE),
            SimEvent::Tied(Tie { b: TieEnd::At(Vec2::new(5.5, -3.0)), haul_at: SimTime(9_100), knot: 0, ..TIE }),
            SimEvent::Tied(Tie { a: TieEnd::Loose, b: TieEnd::At(Vec2::new(5.5, 3.0)), kind: TieKind::Knot, ..TIE }),
            SimEvent::Tied(Tie { b: TieEnd::Unit(UnitId(3)), kind: TieKind::Friend, ..TIE }),
            SimEvent::Untied { id: 77, at: SimTime(10_002), snapped: true },
            SimEvent::BeamStarted(beam),
            SimEvent::BeamInterrupted { id: 13, at: SimTime(9_000) },
            SimEvent::AreaSpawned(Area {
                variant: 0,
                id: 14,
                owner: UnitId(5),
                team: Team::Blue,
                center: Vec2::new(1.0, 2.0),
                radius: hail.radius,
                spawn_at: SimTime(100),
                detonate_at: SimTime(2_500),
                kind: hail.damage.kind,
                power: 90.0,
                cast_seq: 7,
                cc: hail.cc,
                shot: 0,
                slot: 3,
                pulses: hail.pulses,
                lingering: true,
            }),
            // And the rarer events (a full snapshot carries one of each of the rest).
            SimEvent::ItemUsed { unit: UnitId(3), item: 65, at: SimTime(6_400), point: Vec2::new(1.5, -2.25), seq: 77 },
            SimEvent::Veiled {
                unit: UnitId(4),
                team: Team::Blue,
                center: Vec2::new(2500.0, 3250.5),
                radius: 300.0,
                from: SimTime(7_000),
                until: SimTime(12_760),
            },
            SimEvent::MatchEnded { winner: Team::Red, at: SimTime(99_000) },
            SimEvent::HordeWon { at: SimTime(99_002) },
            SimEvent::Ping(Ping {
                kind: PingKind::OnMyWay,
                at: Vec2::new(1234.5, 6789.25),
                target: Some(UnitId(12)),
                from: Some(UnitId(3)),
            }),
            SimEvent::Ping(Ping { kind: PingKind::Group, at: Vec2::new(10.0, 20.0), target: None, from: None }),
        ];
        let mut w = BitWriter::new();
        for e in &events {
            write_event(&mut w, e);
        }
        let bytes = w.finish();
        let mut r = BitReader::new(&bytes);
        for e in &events {
            let kind = r.read(EVENT_BITS).unwrap();
            assert_eq!(read_event_of(kind, &mut r).unwrap(), *e);
        }
    }

    const TIE: Tie = Tie {
        id: 77,
        owner: UnitId(3),
        team: Team::Red,
        slot: 3,
        kind: TieKind::Thread,
        a: TieEnd::Unit(UnitId(9)),
        b: TieEnd::Loose,
        from: SimTime(9_000),
        until: SimTime(16_680),
        haul_at: SimTime(0),
        len: 900.0,
        share_pct: 25,
        feed_pct: 0,
        knot: 78,
    };

    /// A thread, or a leash, that the sim would never make is refused, whatever it's made of.
    #[test]
    fn a_thread_that_cannot_be_is_refused() {
        let read = |t: Tie| {
            let mut w = BitWriter::new();
            write_tie(&mut w, &t);
            let bytes = w.finish();
            read_tie(&mut BitReader::new(&bytes))
        };
        assert_eq!(read(TIE), Ok(TIE));
        let at = |x| TieEnd::At(Vec2::new(x, 1.0));
        for bad in [
            Tie { len: f32::NAN, ..TIE },
            Tie { len: -1.0, ..TIE },
            Tie { len: 1e9, ..TIE },
            Tie { share_pct: 101, ..TIE },
            Tie { until: SimTime(8_999), ..TIE },
            Tie { b: at(f32::INFINITY), ..TIE },
            Tie { a: at(1.0), ..TIE },
            Tie { a: TieEnd::Loose, ..TIE },
            Tie { kind: TieKind::Friend, ..TIE },
            Tie { kind: TieKind::Knot, ..TIE },
            Tie { kind: TieKind::Spoke, ..TIE },
        ] {
            assert!(read(bad).is_err(), "{bad:?}");
        }
        let kit = |l: Leash| {
            let k = Kit { leashes: [Leash::NONE, l], strung_until: SimTime(5), ..Kit::NONE };
            let mut w = BitWriter::new();
            write_kit(&mut w, &k);
            let bytes = w.finish();
            read_kit(&mut BitReader::new(&bytes)).map(|got| assert_eq!(got, k))
        };
        let l = Leash { at: Vec2::new(10.0, 20.5), len: 500.0, until: SimTime(9_000) };
        assert!(kit(l).is_ok());
        assert!(kit(Leash { len: f32::NAN, ..l }).is_err() && kit(Leash { len: -5.0, ..l }).is_err());
        assert!(kit(Leash { at: Vec2::new(f32::NAN, 0.0), ..l }).is_err());
        // Cut short anywhere, it's an error and not a panic.
        let mut w = BitWriter::new();
        write_tie(&mut w, &TIE);
        let bytes = w.finish();
        for n in 0..bytes.len() {
            assert!(read_tie(&mut BitReader::new(&bytes[..n])).is_err());
        }
    }

    /// Every skillshot spec and CC kind of the six kits survives the wire exactly.
    #[test]
    fn every_kit_spec_and_cc_round_trips() {
        use mftr_sim::ability::Effect;
        let mut ccs = vec![
            Cc::None,
            Cc::Pull { to: 150, hold: SimDuration::from_millis(400) },
            Cc::Slow { pct: 100, duration: SimDuration::from_millis(1) },
        ];
        let mut w = BitWriter::new();
        let mut specs = Vec::new();
        for c in ChampionId::ALL {
            for a in c.def().abilities {
                match a.effect {
                    Effect::Line(s) => {
                        write_line_spec(&mut w, &s);
                        specs.push(s);
                    }
                    Effect::Area(s) => ccs.push(s.cc),
                    Effect::Lunge(l) => ccs.push(l.cc),
                    Effect::Strike(s) => ccs.push(s.cc),
                    _ => {}
                }
            }
        }
        for cc in &ccs {
            write_cc(&mut w, *cc);
        }
        let bytes = w.finish();
        let mut r = BitReader::new(&bytes);
        for s in &specs {
            assert_eq!(read_line_spec(&mut r).unwrap(), *s);
        }
        for cc in &ccs {
            assert_eq!(read_cc(&mut r).unwrap(), *cc);
        }
        assert!(specs.len() >= 7 && ccs.len() >= 10);
        // Part way through an arc, on its second leg.
        let m = Missile {
            id: 9,
            owner: UnitId(3),
            team: Team::Red,
            origin: Vec2::new(10.5, 20.25),
            dir: Vec2::new(0.0, 1.0),
            spec: specs[0],
            spawn_at: SimTime(5_000),
            cast_seq: 41,
            power: 140.0,
            shot: 2,
            slot: 1,
            item: 0,
            variant: 1,
            lean: 0.5,
            bend: -0.25,
            leg: 2,
            pass: 1,
        };
        let mut w = BitWriter::new();
        write_missile(&mut w, &m);
        assert_eq!(read_missile(&mut BitReader::new(&w.finish())).unwrap(), m);
    }

    #[test]
    fn snapshot_round_trip_is_lossless_for_own_state_and_events() {
        let own_state = sample_state();
        let spec = match mftr_sim::ChampionId::Ember.def().abilities[0].effect {
            mftr_sim::ability::Effect::Line(s) => s,
            _ => unreachable!(),
        };
        let missile = Missile {
            variant: 0,
            id: 9,
            owner: UnitId(3),
            team: Team::Red,
            origin: Vec2::new(10.5, 20.25),
            dir: Vec2::new(0.0, 1.0),
            spec,
            spawn_at: SimTime(5_000),
            cast_seq: 41,
            power: 140.0,
            shot: 2,
            slot: 5,
            item: 67,
            lean: 0.0,
            bend: 0.0,
            leg: 0,
            pass: 0,
        };
        let area = Area {
            variant: 0,
            id: 11,
            owner: UnitId(3),
            team: Team::Blue,
            center: Vec2::new(1.5, 2.5),
            radius: 160.0,
            spawn_at: SimTime(6_000),
            detonate_at: SimTime(7_632),
            kind: DamageKind::Magic,
            power: 146.0,
            cast_seq: 42,
            cc: Cc::Knockup(SimDuration::from_millis(1000)),
            shot: 4,
            slot: 1,
            pulses: Pulses {
                count: 5,
                every: SimDuration::from_millis(500),
                share: 0.25,
                cc: Cc::Slow { pct: 30, duration: SimDuration::from_millis(600) },
            },
            lingering: false,
        };
        let bolt = Bolt {
            id: 12,
            owner: UnitId(4),
            team: Team::Red,
            target: UnitId(3),
            origin: Vec2::new(3.0, 4.0),
            pos: Vec2::new(3.0, 4.0),
            speed: 2200.0,
            launched_at: SimTime(6_100),
            power: 66.0,
            kind: DamageKind::True,
            leg: 2,
        };
        let remote = |id, kind, team, champion| RemoteUnit {
            kit: Default::default(),
            summon: None,
            id: UnitId(id),
            kind,
            team,
            pos: QPoint { x: 10, y: 20 },
            target: Some(QPoint { x: 50, y: 60 }),
            speed: 325,
            collision_radius: 35,
            gameplay_radius: 220,
            protected: true,
            recalling: true,
            plates: 3,
            champion,
            minion: (kind == UnitKind::Minion).then_some(MinionKind::Super),
            monster: (kind == UnitKind::Monster).then_some(mftr_sim::jungle::MonsterKind::RavenAlpha),
            ward: (kind == UnitKind::Ward).then_some(mftr_sim::wards::WardKind::Control),
            augments: if champion.is_some() { [24, 52, 0, 0] } else { [0; 4] },
            health: 512,
            max_health: 620,
            shield: 150,
            level: 12,
            casting: true,
            attacking: false,
            stunned: true,
            rooted: false,
            dashing: true,
            slowed: true,
            recovering: true,
            encased: true,
            wounded: false,
            burning: true,
            veiled: true,
            attack_variant: 3,
            facing: 1001,
        };
        let events = vec![
            SimEvent::CastStarted {
                variant: 0,
                unit: UnitId(3),
                slot: 1,
                at: SimTime(4_520),
                dir: Vec2::new(0.0, 1.0),
                point: Vec2::new(8.0, 9.0),
                fire_at: SimTime(5_000),
                seq: 41,
            },
            SimEvent::MissileSpawned(missile),
            SimEvent::MissileHit { id: 9, target: UnitId(4), at: SimTime(5_500) },
            SimEvent::MissileExpired { id: 10, at: SimTime(6_000) },
            SimEvent::AreaSpawned(area),
            SimEvent::AreaDetonated { id: 11, at: SimTime(7_632) },
            SimEvent::AttackLaunched(bolt),
            SimEvent::AttackLanded { id: 12, target: UnitId(3), at: SimTime(6_300), hit: true },
            SimEvent::Damage {
                source: UnitId(4),
                target: UnitId(3),
                kind: DamageKind::Physical,
                amount: 40.25,
                absorbed: 11.0,
                crit: true,
                origin: mftr_sim::world::DamageOrigin::Ability(2),
                at: SimTime(6_300),
            },
            SimEvent::Died { unit: UnitId(3), killer: UnitId(4), at: SimTime(6_300), respawn_at: SimTime(17_820) },
            SimEvent::Respawned { unit: UnitId(3), pos: Vec2::new(600.0, 2000.0), at: SimTime(17_856) },
            SimEvent::Blinked { unit: UnitId(4), from: Vec2::new(1.0, 2.0), to: Vec2::new(3.0, 4.0), at: SimTime(1) },
            SimEvent::Dashed {
                unit: UnitId(4),
                from: Vec2::new(1.0, 2.0),
                to: Vec2::new(3.0, 4.0),
                at: SimTime(1),
                end_at: SimTime(625),
            },
            SimEvent::Shielded { unit: UnitId(4), amount: 150.0, at: SimTime(2), until: SimTime(4_802) },
            SimEvent::Healed { unit: UnitId(4), amount: 150.0, at: SimTime(3) },
            SimEvent::Reward { unit: UnitId(3), gold: 21.5, xp: 60, at: SimTime(99_001) },
        ];
        let snap = Snapshot {
            horde: Some(HordeStatus {
                wave: 20,
                cleared: 19,
                enemies: 74,
                incoming: 0,
                next_wave_at: None,
                boss: Some((UnitId(99), 25_000, 32_000)),
                base: (3200, 4000),
                won: false,
                ended: false,
            }),
            tick: Tick(99),
            since_tick_us: 1500,
            time_echo: Some(TimeEcho { client_time_us: 5, hold_us: 1200 }),
            last_cmd_seq: 77,
            reports: vec![CommandReport {
                seq: 77,
                applied_tick: Tick(98),
                applied_sub: SubTick::new(3),
                lead_us: -2500,
            }],
            own: Some((UnitId(3), own_state)),
            baseline: Some(Tick(96)),
            others: vec![
                UnitUpdate {
                    mask: delta::ALL,
                    unit: remote(4, UnitKind::Champion, Team::Blue, Some(ChampionId::Vesper)),
                },
                UnitUpdate { mask: delta::ALL, unit: remote(5, UnitKind::Minion, Team::Red, None) },
                UnitUpdate { mask: delta::ALL, unit: remote(6, UnitKind::Relic, Team::Blue, None) },
                UnitUpdate { mask: delta::ALL, unit: remote(8, UnitKind::Monster, Team::Neutral, None) },
                UnitUpdate { mask: delta::ALL, unit: remote(9, UnitKind::Ward, Team::Red, None) },
            ],
            removed: vec![UnitId(11), UnitId(12)],
            events: events.into_iter().enumerate().map(|(i, e)| (i as u32 + 1, e)).collect(),
            scoreboard: Some(Box::new(Scoreboard {
                started_at: SimTime(48_000),
                towers: [2, 3],
                rows: vec![ScoreRow {
                    unit: UnitId(4),
                    champion: ChampionId::Vesper,
                    team: Team::Red,
                    bot: true,
                    level: 14,
                    kills: 9,
                    deaths: 2,
                    assists: 11,
                    cs: 87,
                    damage: 34_567,
                    items: [18, 0, 7, 0, 0, 3],
                    augments: [46, 0, 12, 0],
                    respawn_ds: 215,
                    spell_f: 1,
                }],
            })),
        };
        let msg = ServerMessage::Snapshot(Box::new(snap));
        let bytes = encode_server(&hdr(), &msg);
        assert!(bytes.len() <= crate::MAX_PAYLOAD_BYTES, "{} bytes", bytes.len());
        let (_, back) = decode_server(&bytes).unwrap();
        assert_eq!(back, msg);
        if let ServerMessage::Snapshot(s) = back {
            assert!(s.own.unwrap().1.bits_eq(&own_state));
        }
    }

    /// A Multishot volley (consecutive spawns from one cast) travels as one record and decodes
    /// back to the same events; anything that differs breaks the volley.
    #[test]
    fn volleys_are_batched_losslessly() {
        let spec = match mftr_sim::ChampionId::Ember.def().abilities[0].effect {
            mftr_sim::ability::Effect::Line(s) => s,
            _ => unreachable!(),
        };
        let m = |id: u32, dir: Vec2, shot: u8| Missile {
            variant: 0,
            id,
            owner: UnitId(3),
            team: Team::Red,
            origin: Vec2::new(10.5, 20.25),
            dir,
            spec,
            spawn_at: SimTime(5_000),
            cast_seq: 41,
            power: 140.0,
            shot,
            slot: 0,
            item: 0,
            lean: 0.0,
            bend: 0.0,
            leg: 0,
            pass: 0,
        };
        let volley = [
            m(20, Vec2::new(1.0, 0.0), 0),
            m(21, Vec2::new(0.965_925_8, 0.258_819_04), 1),
            m(22, Vec2::new(0.965_925_8, -0.258_819_04), 2),
        ];
        let other = Missile { power: 99.0, ..m(23, Vec2::new(0.0, 1.0), 0) };
        let events: Vec<(u32, SimEvent)> = volley
            .iter()
            .chain([other].iter())
            .enumerate()
            .map(|(i, m)| (100 + i as u32, SimEvent::MissileSpawned(*m)))
            .chain([(104, SimEvent::MissileExpired { id: 20, at: SimTime(9) })])
            .collect();
        let snap = |events: Vec<(u32, SimEvent)>| Snapshot {
            horde: None,
            tick: Tick(7),
            since_tick_us: 0,
            time_echo: None,
            last_cmd_seq: 0,
            reports: Vec::new(),
            own: None,
            baseline: None,
            others: Vec::new(),
            removed: Vec::new(),
            events,
            scoreboard: None,
        };
        let bytes = encode_server(&hdr(), &ServerMessage::Snapshot(Box::new(snap(events.clone()))));
        let ServerMessage::Snapshot(back) = decode_server(&bytes).unwrap().1 else { panic!() };
        assert_eq!(back.events, events);
        // Batched, the two extra missiles cost a direction each instead of a whole event.
        let single = encode_server(&hdr(), &ServerMessage::Snapshot(Box::new(snap(events[..1].to_vec())))).len();
        let three = encode_server(&hdr(), &ServerMessage::Snapshot(Box::new(snap(events[..3].to_vec())))).len();
        assert!(three - single <= 20, "{single} bytes for one missile, {three} for the volley");
    }

    #[test]
    fn welcome_round_trip() {
        let msg = ServerMessage::Welcome {
            player: PlayerId(3),
            unit: UnitId(40),
            team: Team::Red,
            map: MapId::Arena,
            champion: ChampionId::Wren,
            home: Vec2::new(3400.0, 2000.0),
            rules: Rules::HYPER,
            tick: Tick(77),
            tick_hz: 30,
            since_tick_us: 12,
            time_echo: TimeEcho { client_time_us: 1, hold_us: 2 },
            token: u64::MAX - 5,
            spectator: false,
            mode: GameMode::Aram,
            map_spec: Some((ContentId::of("a map"), 4321)),
        };
        assert_eq!(decode_server(&encode_server(&hdr(), &msg)).unwrap().1, msg);
    }

    /// 12 §4: a custom map's pieces and the requests for them.
    #[test]
    fn map_transfer_round_trips() {
        let chunk = ServerMessage::MapChunk {
            hash: ContentId::of("a file"),
            total: 2000,
            offset: 900,
            bytes: b"lane 1000 1,2 3,4
"
            .to_vec(),
        };
        assert_eq!(decode_server(&encode_server(&hdr(), &chunk)).unwrap().1, chunk);
        let req = ClientMessage::MapRequest { hash: ContentId::of("a file"), have: 1800 };
        assert_eq!(decode_client(&encode_client(&hdr(), &req)).unwrap().1, req);
    }

    /// 01 §13: the inspect window's request and its answer.
    #[test]
    fn inspect_round_trips() {
        let req = ClientMessage::Inspect { unit: UnitId(4242) };
        assert_eq!(decode_client(&encode_client(&hdr(), &req)).unwrap().1, req);
        let info = UnitInfo {
            unit: UnitId(4242),
            attack_damage: 139,
            ability_power: 0,
            armor: 53,
            magic_resist: 38,
            attack_speed_milli: 1302,
            attack_range: 550,
            move_speed: 375,
            ability_haste: 20,
            health_regen_tenths: 52,
            life_steal_pct: 12,
            items: [3, 0, 17, 0, 0, 9],
            augments: [5, 0, 0, 0],
            anvils: [0, 2, 0, 0, 1, 0, 0, 0],
            effects: vec![
                InfoEffect { kind: InfoEffectKind::Slowed, tenths: 14, value: 30 },
                InfoEffect { kind: InfoEffectKind::Shield, tenths: 20, value: 180 },
                InfoEffect { kind: InfoEffectKind::Boss, tenths: 0, value: 0 },
            ],
        };
        let msg = ServerMessage::Inspect(Box::new(info));
        assert_eq!(decode_server(&encode_server(&hdr(), &msg)).unwrap().1, msg);
    }

    /// 13 §1: the queues a server offers.
    #[test]
    fn queues_round_trip() {
        let msg = ServerMessage::Queues(vec![
            QueueInfo { mode: GameMode::Aram, coop: false, map: "The Bridge".into(), humans: 12, matches: 2 },
            QueueInfo {
                mode: GameMode::Classic,
                coop: true,
                map: "Twin Rivers \u{26f0}".into(),
                humans: 0,
                matches: 0,
            },
        ]);
        assert_eq!(decode_server(&encode_server(&hdr(), &msg)).unwrap().1, msg);
        for reason in [RejectReason::ServerBusy, RejectReason::NothingToWatch, RejectReason::Closing] {
            let msg = ServerMessage::Reject { reason };
            assert_eq!(decode_server(&encode_server(&hdr(), &msg)).unwrap().1, msg);
        }
    }

    #[test]
    fn garbage_is_rejected_not_panicking() {
        assert!(decode_client(&[]).is_err());
        assert!(decode_client(&[0x00, 1, 2, 3]).is_err());
        assert!(decode_server(&[MAGIC, 0, 0, 0, 0, 0, 0, 0, 0, 0xFF]).is_err());
        // A truncated snapshot.
        let bytes = encode_server(&hdr(), &ServerMessage::Reject { reason: RejectReason::ServerFull });
        assert!(decode_server(&bytes[..bytes.len() - 1]).is_err());
    }
}
