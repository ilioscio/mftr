//! Somebody tied to a point (docs/design/new-champion-troth.md) over the network: a real server,
//! Troth on a perfect link and the one she nails on a rough one (120 ms there and back, jitter,
//! lost packets). Their client keeps to the thread by itself, so once it knows of it their own
//! walk isn't corrected; and a dash frees them on their screen at once.

use mftr_client::{ClientSession, Phase};
use mftr_net::conditioner::{LinkProfile, SimLink};
use mftr_server::customs::{ChampionPolicy, Customs};
use mftr_server::{Scenario, ServerConfig, ServerCore};
use mftr_sim::ability::Effect;

use mftr_sim::world::TieEnd;
use mftr_sim::world::tie::Leash;
use mftr_sim::{ChampionId, UnitId, Vec2};

struct Player {
    session: ClientSession,
    up: SimLink,
    down: SimLink,
    next_hello: f64,
}

struct Net {
    server: ServerCore,
    players: Vec<Player>,
    t: f64,
}

impl Net {
    fn new(champions: [ChampionId; 2], links: [LinkProfile; 2], customs: Customs, seed: u64) -> Net {
        let cfg = ServerConfig {
            seed,
            scenario: Scenario::Duel,
            customs,
            champions: ChampionPolicy::Both,
            ..Default::default()
        };
        let players = (0..2)
            .map(|i| {
                let mut session = ClientSession::new();
                session.set_champion_request(Some(champions[i]));
                let link = |n| SimLink::new(links[i], seed * 100 + i as u64 * 2 + n);
                Player { session, up: link(0), down: link(1), next_hello: 0.0 }
            })
            .collect();
        Net { server: ServerCore::new(cfg, 0.0), players, t: 0.0 }
    }

    fn step(&mut self) {
        self.t += 0.001;
        let t = self.t;
        for (i, p) in self.players.iter_mut().enumerate() {
            while let Some(bytes) = p.up.recv(t) {
                for (_, out) in self.server.handle_packet(i as u64, &bytes, t) {
                    p.down.send(out, t);
                }
            }
        }
        if t >= self.server.next_tick_due() {
            for (to, bytes) in self.server.step(t) {
                self.players[to as usize].down.send(bytes, t);
            }
        }
        for p in &mut self.players {
            while let Some(bytes) = p.down.recv(t) {
                p.session.handle_packet(&bytes, t);
            }
            p.session.update(t);
            match p.session.phase() {
                Phase::Playing => {
                    if p.session.should_send(t) {
                        let bytes = p.session.input_packet(t);
                        p.up.send(bytes, t);
                    }
                }
                _ if t >= p.next_hello => {
                    let bytes = p.session.map_request_packet().unwrap_or_else(|| p.session.hello_packet(t));
                    p.up.send(bytes, t);
                    p.next_hello = t + 0.1;
                }
                _ => {}
            }
        }
    }

    fn run(&mut self, seconds: f64) {
        let end = self.t + seconds;
        while self.t < end {
            self.step();
        }
    }

    fn until(&mut self, seconds: f64, what: &str, f: impl Fn(&Net) -> bool) {
        let end = self.t + seconds;
        while !f(self) {
            assert!(self.t < end, "never: {what}");
            self.step();
        }
    }

    fn unit(&self, i: usize) -> UnitId {
        self.players[i].session.unit()
    }

    fn at(&self, i: usize) -> Vec2 {
        self.server.world().unit(self.unit(i)).unwrap().state.pos
    }

    fn nailed(&self) -> bool {
        self.server.world().ties().iter().any(|t| t.nail().is_some() && t.has(self.unit(1)))
    }

    /// Whether the victim's own client has them on a thread, now, on their own screen.
    fn held_on_screen(&self) -> bool {
        self.players[1].session.own_state_now().is_some_and(|s| s.kit.leashes.iter().any(Leash::some))
    }

    fn most_corrected(&self) -> f32 {
        self.players[1].session.stats.corrections.iter().copied().fold(0.0, f32::max)
    }
}

/// Troth's spindle in the ground, the victim nailed to it, and their client told.
fn nailed(victim: ChampionId, link: LinkProfile, seed: u64) -> (Net, Vec2) {
    let text = include_str!("../../mftr-sim/tests/troth.ron").to_string();
    let customs = Customs::load(vec![text]).unwrap();
    let troth = customs.ids[0];
    let mut n = Net::new([troth, victim], [LinkProfile::PERFECT, link], customs, seed);
    n.until(20.0, "both play", |n| n.players.iter().all(|p| p.session.phase() == Phase::Playing));
    let mid = n.server.world().map().size * 0.5;
    let (her, them) = (n.unit(0), n.unit(1));
    for (id, at) in [(her, mid), (them, mid + Vec2::new(450.0, 250.0))] {
        n.server.world_mut().unit_mut(id).unwrap().state.pos = at;
    }
    n.run(2.0);
    let t = n.t;
    n.players[0].session.cast(0, mid + Vec2::new(900.0, 0.0), t);
    n.until(2.0, "the spindle stands", |n| n.server.world().ties().iter().any(|t| matches!(t.b, TieEnd::At(_))));
    n.run(0.35);
    let (t, at) = (n.t, n.at(1));
    n.players[0].session.cast(0, at, t);
    n.until(2.0, "nailed", Net::nailed);
    let nail = n.server.world().ties().iter().find_map(|t| t.nail()).unwrap();
    n.until(0.5, "the victim's client knows", Net::held_on_screen);
    n.run(0.1);
    (n, nail)
}

/// They pull at the thread for a second, all the way round, and what they see is what the server
/// has. Only an order that reached the server late (lost or held up on the way) is corrected, as on
/// any walk: the thread itself never is.
#[test]
fn a_nailed_walk_on_a_rough_link_is_not_corrected() {
    let (mut in_time, mut late) = (0, 0);
    for seed in 1..=40 {
        let (mut n, nail) = nailed(ChampionId::Rook, LinkProfile::ROUGH, seed);
        n.players[1].session.stats.corrections.clear();
        let before = n.server.stats.commands_late;
        for i in 0..5 {
            let way = n.at(1) - nail;
            let turn = Vec2::new(-way.y, way.x) * if i % 2 == 0 { 1.0 } else { -0.6 };
            let t = n.t;
            n.players[1].session.move_to(nail + (way + turn) * 4.0, t);
            n.run(0.2);
        }
        assert!(n.nailed(), "seed {seed}: still held after a second of it");
        n.run(0.2);
        if n.server.stats.commands_late > before {
            late += 1;
        } else {
            in_time += 1;
            assert!(n.most_corrected() < 1.0, "seed {seed}: {} u", n.most_corrected());
        }
    }
    println!("{in_time} walks with every order in time, none corrected; {late} with a late one");
    assert!(in_time >= 25, "{in_time}");
}

/// A dash is off the thread on their own screen in the moment they press it, not a round trip
/// later, the server agrees, and nothing pulls them back.
#[test]
fn a_dash_out_of_a_nail_is_free_at_once_on_a_rough_link() {
    let shade = ChampionId::Shade;
    let slot = shade.def().abilities.iter().position(|a| matches!(a.effect, Effect::Dash(_))).unwrap() as u8;
    for seed in 1..=8 {
        let (mut n, nail) = nailed(shade, LinkProfile::ROUGH, seed);
        n.players[1].session.stats.corrections.clear();
        let (t, from) = (n.t, n.at(1));
        let away = from + (from - nail) * 2.0;
        assert!(n.players[1].session.cast(slot, away, t).is_some());
        n.run(0.08);
        assert!(!n.held_on_screen(), "seed {seed}: free on their own screen before the server can have answered");
        n.run(0.5);
        assert!(!n.nailed(), "seed {seed}: and on the server");
        println!("seed {seed}: most corrected {:.1} u", n.most_corrected());
        assert!(n.most_corrected() < 25.0, "seed {seed}");
    }
}
