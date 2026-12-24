//! The home network, from the client (13 §10): this computer's address on it, and the games
//! friends host there.

use mftr_net::lan::{self, Game};
use std::io::ErrorKind;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};

/// Asked again this often while somebody looks.
const EVERY: f64 = 1.5;
/// A game that hasn't answered for this long is gone.
const GONE: f64 = 5.0;
/// More than anyone's friends host; a flood of answers doesn't become a flood of rows.
const MOST: usize = 16;

/// The address this computer uses towards the rest of the network: of several adapters (virtual
/// ones too), the one that friends' computers are most likely behind. Nothing is sent to find out.
pub fn main_address() -> Option<Ipv4Addr> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    // An address reserved for documentation: only the choice of adapter matters.
    socket.connect((Ipv4Addr::new(192, 0, 2, 1), 9)).ok()?;
    match socket.local_addr().ok()?.ip() {
        IpAddr::V4(ip) if lan::worth_giving(ip) => Some(ip),
        _ => None,
    }
}

/// Looks for games on the home network, by broadcast. It exists only while the Join page is open.
pub struct Finder {
    socket: UdpSocket,
    to: Vec<SocketAddr>,
    token: u32,
    next: f64,
    found: Vec<(SocketAddr, Game, f64)>,
}

impl Finder {
    /// Ask from every adapter with one of `addresses` (this computer's own).
    pub fn new(addresses: &[Ipv4Addr]) -> std::io::Result<Finder> {
        let mut to = vec![Ipv4Addr::BROADCAST];
        for ip in addresses.iter().filter(|ip| lan::worth_giving(**ip)) {
            // Home networks are /24 nearly without exception; the first covers the main adapter
            // of one that isn't.
            let [a, b, c, _] = ip.octets();
            to.push(Ipv4Addr::new(a, b, c, 255));
        }
        to.dedup();
        Self::asking(to.iter().flat_map(|ip| (0..lan::PORTS).map(|i| SocketAddr::from((*ip, lan::PORT + i)))).collect())
    }

    fn asking(to: Vec<SocketAddr>) -> std::io::Result<Finder> {
        let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))?;
        socket.set_nonblocking(true)?;
        socket.set_broadcast(true)?;
        use std::hash::{BuildHasher, Hasher};
        let token = std::collections::hash_map::RandomState::new().build_hasher().finish() as u32;
        Ok(Finder { socket, to, token, next: 0.0, found: Vec::new() })
    }

    /// Ask when it's time, and take the answers.
    pub fn poll(&mut self, now: f64) {
        if now >= self.next {
            self.next = now + EVERY;
            for to in &self.to {
                let _ = self.socket.send_to(&lan::ask(self.token), to);
            }
        }
        let mut buf = [0u8; 512];
        for _ in 0..64 {
            let (n, from) = match self.socket.recv_from(&mut buf) {
                Ok(got) => got,
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(_) => continue, // somebody without a server, or a datagram that isn't ours
            };
            if !lan::at_home(from.ip()) {
                continue;
            }
            let Some(game) = Game::read(&buf[..n], self.token) else { continue };
            let full = self.found.len() >= MOST;
            match self.found.iter_mut().find(|f| f.0 == from) {
                Some(f) => (f.1, f.2) = (game, now),
                None if !full => self.found.push((from, game, now)),
                None => {}
            }
        }
        self.found.retain(|f| now - f.2 < GONE);
    }

    /// The games found: where, and what's played.
    pub fn games(&self) -> impl Iterator<Item = (SocketAddr, &Game)> {
        self.found.iter().map(|f| (f.0, &f.1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn games_come_and_go() {
        let host = UdpSocket::bind("127.0.0.1:0").unwrap();
        host.set_read_timeout(Some(std::time::Duration::from_secs(5))).unwrap();
        let mut f = Finder::asking(vec![host.local_addr().unwrap()]).unwrap();
        f.poll(0.0);
        let mut buf = [0u8; 512];
        let (n, from) = host.recv_from(&mut buf).unwrap();
        let token = lan::asked(&buf[..n]).expect("a question");
        let game = Game {
            protocol: 1,
            release: "1.0".into(),
            mode: "ARAM".into(),
            map: "The Bridge".into(),
            coop: false,
            playing: true,
            humans: 2,
            seats: 10,
        };
        host.send_to(&game.answer(token ^ 1), from).unwrap(); // not an answer to us
        host.send_to(&game.answer(token), from).unwrap();
        let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while f.games().count() == 0 && std::time::Instant::now() < until {
            f.poll(0.1);
        }
        assert_eq!(f.games().collect::<Vec<_>>(), vec![(host.local_addr().unwrap(), &game)]);
        f.poll(4.0);
        assert_eq!(f.games().count(), 1);
        f.poll(9.0);
        assert_eq!(f.games().count(), 0, "gone when it stops answering");
    }
}
