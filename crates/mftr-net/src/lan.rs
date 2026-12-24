//! Hosting for friends on the home network (13 §10): which addresses are at home, and how the
//! Join page finds the games hosted there.
//!
//! A client asks by broadcast ([`ask`]); a server hosting for friends answers with what it
//! plays ([`Game`]). Neither is encrypted: nothing in it is secret, and joining goes through the
//! secure transport as always. The question is padded so that an answer is never longer, and the
//! answer carries the asker's token, so only somebody on the network who saw it can answer.

use std::net::{IpAddr, Ipv4Addr};

/// The port a game is hosted on, if it's free.
pub const PORT: u16 = 7777;
/// The Join page asks on this many ports from [`PORT`] on.
pub const PORTS: u16 = 4;

const ASK: u8 = 0x70;
const GAME: u8 = 0x71;
const MAGIC: [u8; 4] = *b"MFTR";
/// Bytes of a question; an answer has at most as many.
pub const ASK_LEN: usize = 128;
const RELEASE_MAX: usize = 16;
const MODE_MAX: usize = 28;
const MAP_MAX: usize = 40;

/// Whether `ip` is on the home network, or this computer itself: loopback, the private IPv4
/// ranges (RFC 1918), and the link-local and unique local ranges.
pub fn at_home(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => v4.is_loopback() || v4.is_private() || v4.is_link_local(),
        IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
            Some(v4) => at_home(IpAddr::V4(v4)),
            None => v6.is_loopback() || v6.is_unique_local() || v6.is_unicast_link_local(),
        },
    }
}

/// An address to give to friends: at home, and not this computer's own name for itself.
pub fn worth_giving(ip: Ipv4Addr) -> bool {
    !ip.is_loopback() && at_home(IpAddr::V4(ip))
}

/// The question: is anybody hosting here?
pub fn ask(token: u32) -> Vec<u8> {
    let mut p = vec![ASK];
    p.extend_from_slice(&MAGIC);
    p.extend_from_slice(&token.to_le_bytes());
    p.resize(ASK_LEN, 0);
    p
}

/// The token of a question, if `datagram` is one.
pub fn asked(datagram: &[u8]) -> Option<u32> {
    if datagram.len() != ASK_LEN || datagram[0] != ASK || datagram[1..5] != MAGIC {
        return None;
    }
    Some(u32::from_le_bytes(datagram[5..9].try_into().ok()?))
}

/// A game hosted on the home network, as its server describes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Game {
    pub protocol: u16,
    pub release: String,
    pub mode: String,
    pub map: String,
    pub coop: bool,
    pub playing: bool,
    pub humans: u8,
    pub seats: u8,
}

impl Game {
    pub fn answer(&self, token: u32) -> Vec<u8> {
        let mut p = vec![GAME];
        p.extend_from_slice(&MAGIC);
        p.extend_from_slice(&token.to_le_bytes());
        p.extend_from_slice(&self.protocol.to_le_bytes());
        p.push(self.coop as u8 | (self.playing as u8) << 1);
        p.push(self.humans);
        p.push(self.seats);
        for (text, max) in [(&self.release, RELEASE_MAX), (&self.mode, MODE_MAX), (&self.map, MAP_MAX)] {
            let mut n = text.len().min(max);
            while !text.is_char_boundary(n) {
                n -= 1;
            }
            p.push(n as u8);
            p.extend_from_slice(&text.as_bytes()[..n]);
        }
        p
    }

    /// The game in an answer to our question `token`. Anybody on the network can send one, so
    /// it is read with care: control characters go, and what's too long isn't an answer.
    pub fn read(datagram: &[u8], token: u32) -> Option<Game> {
        if datagram.len() > ASK_LEN || datagram.len() < 14 || datagram[0] != GAME || datagram[1..5] != MAGIC {
            return None;
        }
        if datagram[5..9] != token.to_le_bytes() {
            return None;
        }
        let protocol = u16::from_le_bytes([datagram[9], datagram[10]]);
        let (flags, humans, seats) = (datagram[11], datagram[12], datagram[13]);
        let mut rest = &datagram[14..];
        let mut text = |max: usize| -> Option<String> {
            let (&n, body) = rest.split_first()?;
            let n = n as usize;
            if n > max || body.len() < n {
                return None;
            }
            rest = &body[n..];
            Some(std::str::from_utf8(&body[..n]).ok()?.chars().filter(|c| !c.is_control()).collect())
        };
        let (release, mode, map) = (text(RELEASE_MAX)?, text(MODE_MAX)?, text(MAP_MAX)?);
        Some(Game { protocol, release, mode, map, coop: flags & 1 != 0, playing: flags & 2 != 0, humans, seats })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn home_is_the_private_and_local_ranges_and_nothing_else() {
        for ip in [
            "127.0.0.1",
            "127.8.9.1",
            "10.0.0.1",
            "10.255.255.254",
            "172.16.0.1",
            "172.31.255.254",
            "192.168.0.1",
            "192.168.255.254",
            "169.254.7.7",
            "::1",
            "fe80::1",
            "febf::1",
            "fc00::1",
            "fdff::1",
            "::ffff:192.168.1.5",
        ] {
            assert!(at_home(ip.parse().unwrap()), "{ip} is at home");
        }
        for ip in [
            "0.0.0.0",
            "1.1.1.1",
            "9.255.255.255",
            "11.0.0.0",
            "100.64.0.1",
            "172.15.255.255",
            "172.32.0.0",
            "192.167.255.255",
            "192.169.0.0",
            "169.253.0.1",
            "203.0.113.7",
            "224.0.0.1",
            "255.255.255.255",
            "::",
            "2001:db8::1",
            "2606:4700::1111",
            "fec0::1",
            "ff02::1",
            "::ffff:203.0.113.7",
            // The deprecated "compatible" form isn't a private address in disguise.
            "::192.168.1.5",
        ] {
            assert!(!at_home(ip.parse().unwrap()), "{ip} isn't");
        }
        assert!(worth_giving(Ipv4Addr::new(192, 168, 1, 2)) && !worth_giving(Ipv4Addr::LOCALHOST));
    }

    #[test]
    fn a_game_is_found_by_whoever_asked_and_answers_are_no_longer_than_questions() {
        let game = Game {
            protocol: 35,
            release: "0.20.0-a-very-long-release".into(),
            mode: "ARAM: Mayhem".into(),
            map: "ö".repeat(60),
            coop: true,
            playing: false,
            humans: 3,
            seats: 10,
        };
        assert_eq!(asked(&ask(77)), Some(77));
        let answer = game.answer(77);
        assert!(answer.len() <= ASK_LEN, "{}", answer.len());
        let read = Game::read(&answer, 77).unwrap();
        assert_eq!(
            (read.mode.as_str(), read.humans, read.seats, read.coop, read.playing),
            ("ARAM: Mayhem", 3, 10, true, false)
        );
        assert_eq!(read.map, "ö".repeat(20));
        assert_eq!(Game::read(&answer, 78), None, "an answer to somebody else's question");
        // Broken ones, cut anywhere or with other bytes in it, are nothing.
        for n in 0..answer.len() {
            assert_eq!(Game::read(&answer[..n], 77), None);
        }
        assert_eq!(asked(&ask(1)[..100]), None);
        assert_eq!(asked(&answer), None);
        let mut sly = game.clone();
        sly.map = "a\nb\u{1b}[0m".into();
        assert_eq!(Game::read(&sly.answer(1), 1).unwrap().map, "ab[0m");
    }
}
