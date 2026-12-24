//! The home network (13 §10): this computer's address on it, and the games friends host there.

use godot::prelude::*;
use mftr_client::lan::{Finder, main_address};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::Instant;

#[derive(GodotClass)]
#[class(base = RefCounted, no_init)]
pub struct MftrLan {
    base: Base<RefCounted>,
    finder: Option<Finder>,
    clock: Instant,
}

#[godot_api]
impl MftrLan {
    /// Looks for games from this computer's `addresses`, until it's let go.
    #[func]
    fn finder(addresses: PackedStringArray) -> Gd<MftrLan> {
        let mine: Vec<Ipv4Addr> = addresses.as_slice().iter().filter_map(|a| a.to_string().parse().ok()).collect();
        Gd::from_init_fn(|base| MftrLan { base, finder: Finder::new(&mine).ok(), clock: Instant::now() })
    }

    /// The games there are: `[{ address, mode, map, coop, playing, humans, seats, release, same }]`,
    /// `same` when our versions can play together.
    #[func]
    fn games(&mut self) -> VarArray {
        let mut out = VarArray::new();
        let now = self.clock.elapsed().as_secs_f64();
        let Some(finder) = &mut self.finder else { return out };
        finder.poll(now);
        for (at, g) in finder.games() {
            let mut d = VarDictionary::new();
            d.set("address", at.to_string().as_str());
            d.set("mode", g.mode.as_str());
            d.set("map", g.map.as_str());
            d.set("coop", g.coop);
            d.set("playing", g.playing);
            d.set("humans", g.humans as i64);
            d.set("seats", g.seats as i64);
            d.set("release", g.release.as_str());
            d.set("same", g.protocol == mftr_net::PROTOCOL_VERSION);
            out.push(&d.to_variant());
        }
        out
    }

    /// This computer's address towards the rest of its network, or "" (none, or not a home's).
    #[func]
    fn main_address() -> GString {
        main_address().map_or_else(GString::new, |ip| GString::from(&ip.to_string()))
    }

    /// Whether friends on the home network could use this address of ours.
    #[func]
    fn worth_giving(ip: GString) -> bool {
        ip.to_string().parse().is_ok_and(mftr_net::lan::worth_giving)
    }

    /// Whether `address` (`host`, `host:port`, with or without a key) is on a home network. A
    /// name isn't looked up: it's no.
    #[func]
    fn is_home(address: GString) -> bool {
        let address = address.to_string();
        let host = address.split('#').next().unwrap_or("");
        let ip = host.parse::<SocketAddr>().map(|a| a.ip()).or_else(|_| host.parse::<IpAddr>());
        ip.is_ok_and(mftr_net::lan::at_home)
    }

    /// The port games are hosted on, and how many from there on a Join page asks.
    #[func]
    fn port() -> i64 {
        mftr_net::lan::PORT as i64
    }

    #[func]
    fn ports() -> i64 {
        mftr_net::lan::PORTS as i64
    }
}
