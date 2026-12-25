//! The game's own server (13 §9), started and ended as the client does it.

use mftr_client::localserver::{LocalServer, Status};
use mftr_net::lan;
use mftr_net::msg::{self, ClientMessage, RejectReason, ServerMessage};
use mftr_net::packet::PacketHeader;
use mftr_net::secure::{self, Identity, SecureClient};
use std::io::ErrorKind;
use std::net::UdpSocket;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

fn log(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("mftr-local-{name}-{}.log", std::process::id()))
}

fn start(name: &str, args: &[&str]) -> LocalServer {
    let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    LocalServer::start(Path::new(env!("CARGO_BIN_EXE_mftr-server")), &args, &log(name)).unwrap()
}

/// Its status once it has one.
fn settled(s: &mut LocalServer) -> Status {
    let until = Instant::now() + Duration::from_secs(20);
    loop {
        match s.status() {
            Status::Starting if Instant::now() < until => std::thread::sleep(Duration::from_millis(5)),
            other => return other,
        }
    }
}

fn address(s: &mut LocalServer) -> String {
    match settled(s) {
        Status::Ready(a) => a,
        other => panic!("{other:?}"),
    }
}

#[test]
fn each_listens_on_a_loopback_port_and_key_of_its_own() {
    let mut a = start("a", &["--modes", "aram-coop", "--pick"]);
    let mut b = start("b", &["--modes", "classic-coop", "--bot-tier", "recruit"]);
    let (at_a, at_b) = (address(&mut a), address(&mut b));
    let parts = |s: &str| s.split_once('#').map(|(h, k)| (h.to_string(), k.to_string())).unwrap();
    let ((host_a, key_a), (host_b, key_b)) = (parts(&at_a), parts(&at_b));
    assert!(host_a.starts_with("127.0.0.1:") && host_b.starts_with("127.0.0.1:"));
    assert!(host_a != host_b && key_a != key_b && !key_a.is_empty());
    // Told to stop, it's gone at once, and its port is free again.
    let started = Instant::now();
    a.stop();
    assert!(started.elapsed() < Duration::from_millis(1000), "{:?}", started.elapsed());
    std::net::UdpSocket::bind(&host_a).unwrap();
    assert!(matches!(b.status(), Status::Ready(_)), "the other plays on");
    drop(b);
    std::net::UdpSocket::bind(&host_b).unwrap();
    for name in ["a", "b"] {
        assert!(std::fs::read_to_string(log(name)).unwrap().contains("listening on 127.0.0.1:"));
        let _ = std::fs::remove_file(log(name));
    }
}

#[test]
fn a_server_that_cant_start_says_why() {
    let mut s = start("bad", &["--modes", "aram-coop", "--map", "nowhere.mftrmap"]);
    match settled(&mut s) {
        Status::Lost(why) => assert!(why.contains("nowhere.mftrmap"), "{why}"),
        other => panic!("{other:?}"),
    }
    let _ = std::fs::remove_file(log("bad"));
}

/// A custom map alone is on offer, and only to modes of its kind.
#[test]
fn a_map_is_played_in_modes_of_its_kind() {
    let map = Path::new(env!("CARGO_MANIFEST_DIR")).join("../mftr-sim/maps/bridge.mftrmap");
    let map = map.to_str().unwrap();
    let mut fits = start("fits", &["--modes", "mayhem-coop", "--map", map]);
    address(&mut fits);
    let mut wrong = start("wrong", &["--modes", "classic-coop", "--map", map]);
    assert_eq!(settled(&mut wrong), Status::Lost("the map can't be played in this mode".into()));
    for name in ["fits", "wrong"] {
        let _ = std::fs::remove_file(log(name));
    }
}

/// A player's game, as far as a server sees it: the secure transport and hellos.
struct Player {
    socket: UdpSocket,
    secure: SecureClient,
}

impl Player {
    fn join(at: &str) -> Player {
        let (at, key) = secure::parse_address(at).unwrap();
        let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
        socket.connect(at).unwrap();
        socket.set_read_timeout(Some(Duration::from_millis(20))).unwrap();
        Player { socket, secure: SecureClient::new(&Identity::generate(), key) }
    }

    fn say(&mut self, message: &ClientMessage) {
        for d in self.secure.seal(&msg::encode_client(&PacketHeader::default(), message)) {
            let _ = self.socket.send(&d);
        }
    }

    /// Keep saying `message` until `wanted` finds what it looks for in an answer.
    fn until<T>(&mut self, message: &ClientMessage, wanted: impl Fn(&ServerMessage) -> Option<T>) -> T {
        let end = Instant::now() + Duration::from_secs(20);
        let mut buf = [0u8; 2048];
        while Instant::now() < end {
            self.say(message);
            // As the game does: a refusal comes before what was sent earlier, so read on.
            let mut refused = 0;
            loop {
                let n = match self.socket.recv(&mut buf) {
                    Ok(n) => n,
                    Err(e)
                        if matches!(e.kind(), ErrorKind::ConnectionRefused | ErrorKind::ConnectionReset)
                            && refused < 8 =>
                    {
                        refused += 1;
                        continue;
                    }
                    Err(_) => break,
                };
                if let Some(p) = self.secure.receive(&buf[..n])
                    && let Ok((_, m)) = msg::decode_server(&p)
                    && let Some(found) = wanted(&m)
                {
                    return found;
                }
                for d in self.secure.take_outgoing() {
                    let _ = self.socket.send(&d);
                }
            }
        }
        panic!("never came");
    }
}

fn hello() -> ClientMessage {
    ClientMessage::Hello {
        protocol: mftr_net::PROTOCOL_VERSION,
        client_time_us: 0,
        champion: None,
        resume: 0,
        spectate: false,
        queue: None,
        roster: 0,
    }
}

/// Hosting for friends (13 §10), on loopback alone here: the host's game and a friend's meet in
/// champion select, which waits for the host; the Join page's question is answered; the port and
/// key are what was asked for; and when it ends everyone is told, and nothing is left.
#[test]
fn a_match_for_friends_waits_for_the_host_and_says_goodbye() {
    let key = std::env::temp_dir().join(format!("mftr-home-{}.key", std::process::id()));
    let args = ["--home", "--bind", "127.0.0.1:0", "--key", key.to_str().unwrap(), "--modes", "aram-coop", "--pick"];
    let mut s = start("home", &args);
    let at = address(&mut s);
    let host_port = at.split('#').next().unwrap().to_string();
    let mut host = Player::join(&at);
    let lobby = |m: &ServerMessage| match m {
        ServerMessage::Lobby(l) => Some((l.starts_in_ms, l.slots.iter().filter(|s| !s.bot).count())),
        _ => None,
    };
    assert_eq!(host.until(&hello(), lobby), (u32::MAX, 1), "no countdown before the host is ready");
    let mut friend = Player::join(&at);
    assert_eq!(friend.until(&hello(), lobby), (u32::MAX, 2));

    let asker = UdpSocket::bind("127.0.0.1:0").unwrap();
    asker.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    // Longer than anything we send: ignored, and no harm done (Windows calls it an error).
    asker.send_to(&[1; 4000], &host_port).unwrap();
    asker.send_to(&lan::ask(5), &host_port).unwrap();
    let mut buf = [0u8; 512];
    let n = asker.recv(&mut buf).unwrap();
    let game = lan::Game::read(&buf[..n], 5).unwrap();
    assert_eq!((game.mode.as_str(), game.humans, game.seats, game.playing), ("ARAM", 2, 5, false));

    // The port is taken now: another says so.
    let mut second =
        start("home2", &["--home", "--bind", &host_port, "--key", key.to_str().unwrap(), "--modes", "aram"]);
    let port = host_port.rsplit(':').next().unwrap();
    assert_eq!(settled(&mut second), Status::Lost(format!("port {port} is taken by another program")));

    // The host's game stops it: the friend hears so, and it's gone with its port.
    let started = Instant::now();
    s.stop();
    assert!(started.elapsed() < Duration::from_millis(1000), "{:?}", started.elapsed());
    let bye = |m: &ServerMessage| matches!(m, ServerMessage::Reject { reason: RejectReason::Closing }).then_some(());
    friend.until(&hello(), bye);
    UdpSocket::bind(&host_port).unwrap();

    // The next time it has the same key, which friends' games remember.
    let mut again = start("home", &args);
    assert_eq!(address(&mut again).split('#').nth(1), at.split('#').nth(1));
    drop(again);
    for name in ["home", "home2"] {
        let _ = std::fs::remove_file(log(name));
    }
    let _ = std::fs::remove_file(key);
}
