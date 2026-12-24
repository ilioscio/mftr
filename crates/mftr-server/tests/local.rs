//! The game's own server (13 §9), started and ended as the client does it.

use mftr_client::localserver::{LocalServer, Status};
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
