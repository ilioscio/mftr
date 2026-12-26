//! Play vs bots (13 §9): the server process this client starts, hidden, for its own match.

use godot::prelude::*;
use mftr_client::localserver::{LocalServer, Status, find};
use std::path::Path;

#[derive(GodotClass)]
#[class(base = RefCounted, no_init)]
pub struct MftrLocal {
    base: Base<RefCounted>,
    server: Option<LocalServer>,
    error: String,
}

#[godot_api]
impl MftrLocal {
    #[func]
    fn create() -> Gd<MftrLocal> {
        Gd::from_init_fn(|base| MftrLocal { base, server: None, error: String::new() })
    }

    /// The server to start: the one in `dir`, beside the game, or in development the newest
    /// build in `checkout` (or ""). "" when there's none.
    #[func]
    fn find(dir: GString, checkout: GString) -> GString {
        let (dir, checkout) = (dir.to_string(), checkout.to_string());
        let checkout = (!checkout.is_empty()).then_some(Path::new(&checkout));
        find(Path::new(&dir), checkout).map_or_else(GString::new, |p| GString::from(&*p.to_string_lossy()))
    }

    /// Start `exe --local` with `args`, logging to `log`; any server started before ends.
    #[func]
    fn start(&mut self, exe: GString, args: PackedStringArray, log: GString) -> bool {
        self.stop();
        let args: Vec<String> = args.as_slice().iter().map(|a| a.to_string()).collect();
        match LocalServer::start(Path::new(&exe.to_string()), &args, Path::new(&log.to_string())) {
            Ok(s) => {
                self.server = Some(s);
                self.error.clear();
                true
            }
            Err(e) => {
                self.error = e.to_string();
                false
            }
        }
    }

    /// "" (none), "starting", "ready" (`address`) or "lost" (`error`: it ended by itself).
    #[func]
    fn status(&mut self) -> GString {
        match self.server.as_mut().map(|s| s.status()) {
            None => "",
            Some(Status::Starting) => "starting",
            Some(Status::Ready(_)) => "ready",
            Some(Status::Lost(why)) => {
                self.error = why;
                "lost"
            }
        }
        .into()
    }

    /// Where to join it: `127.0.0.1:port#fingerprint`.
    #[func]
    fn address(&mut self) -> GString {
        match self.server.as_mut().map(|s| s.status()) {
            Some(Status::Ready(a)) => GString::from(&a),
            _ => GString::new(),
        }
    }

    #[func]
    fn error(&self) -> GString {
        GString::from(&self.error)
    }

    /// Ask it to pause the match, or to go on; `paused` says whether it stands still. Not for a
    /// server that hosts for friends, or with anyone else in it: it says no.
    #[func]
    fn hold(&mut self, on: bool) -> bool {
        self.server.as_mut().is_some_and(|s| s.hold(on))
    }

    #[func]
    fn paused(&mut self) -> bool {
        self.server.as_mut().is_some_and(|s| s.paused())
    }

    /// Its process id, or 0.
    #[func]
    fn pid(&self) -> i64 {
        self.server.as_ref().map_or(0, |s| s.id() as i64)
    }

    #[func]
    fn stop(&mut self) {
        self.server = None;
    }
}
