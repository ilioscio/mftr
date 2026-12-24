//! The champion creator's Test (CR3, 20 §10): a practice server in this process, a duel against
//! a bot with the champion just made. `MftrPractice.start(file)` loads the champion file and
//! returns the address to join; dropping it (or `stop`) ends the server.

use godot::prelude::*;
use mftr_server::customs::{ChampionPolicy, Customs};
use mftr_server::demo::{Director, Showing};
use mftr_server::local::LocalServer;
use mftr_server::{Scenario, ServerConfig};
use mftr_sim::ChampionId;
use std::sync::{Arc, Mutex};

#[derive(GodotClass)]
#[class(base = RefCounted, no_init)]
pub struct MftrPractice {
    base: Base<RefCounted>,
    server: Option<LocalServer>,
    error: String,
    showing: Arc<Mutex<Showing>>,
}

fn lock(s: &Mutex<Showing>) -> std::sync::MutexGuard<'_, Showing> {
    s.lock().unwrap_or_else(|e| e.into_inner())
}

#[godot_api]
impl MftrPractice {
    #[func]
    fn create() -> Gd<MftrPractice> {
        Gd::from_init_fn(|base| MftrPractice { base, server: None, error: String::new(), showing: Default::default() })
    }

    /// Start a practice duel for the champion in `path` (a champion file): the address to join,
    /// or "" (see `error`).
    #[func]
    fn start(&mut self, path: GString) -> GString {
        self.server = None;
        let text = match std::fs::read_to_string(path.to_string()) {
            Ok(t) => t,
            Err(e) => {
                self.error = e.to_string();
                return GString::new();
            }
        };
        let customs = match Customs::load(vec![text]) {
            Ok(c) => c,
            Err(e) => {
                self.error = e;
                return GString::new();
            }
        };
        // The Duel Sandbox with one bot to fight (20 §10's first practice room).
        let cfg = ServerConfig {
            scenario: Scenario::Duel,
            bots: 1,
            max_players: 2,
            customs,
            champions: ChampionPolicy::Both,
            ..ServerConfig::default()
        };
        match LocalServer::start(cfg) {
            Ok(s) => {
                let address = GString::from(s.address());
                self.server = Some(s);
                address
            }
            Err(e) => {
                self.error = e.to_string();
                GString::new()
            }
        }
    }

    /// Start showing what `champion` can do (28 §3), itself or in the champion file `path` ("" for
    /// one of ours): the address to watch, or "" (see `error`).
    #[func]
    fn show(&mut self, champion: GString, path: GString, slot: i64) -> GString {
        self.server = None;
        let customs = match path.to_string().as_str() {
            "" => Ok(Customs::default()),
            p => std::fs::read_to_string(p).map_err(|e| e.to_string()).and_then(|t| Customs::load(vec![t])),
        };
        let customs = match customs {
            Ok(c) => c,
            Err(e) => {
                self.error = e;
                return GString::new();
            }
        };
        let Some(id) = customs.ids.first().copied().or_else(|| ChampionId::by_name(&champion.to_string())) else {
            self.error = format!("no champion called {champion}");
            return GString::new();
        };
        *lock(&self.showing) = Showing { ask: Some(slot.max(0) as usize), ..Showing::default() };
        let director = Director::new(id, self.showing.clone());
        let cfg = ServerConfig {
            scenario: Scenario::Duel,
            bots: 0,
            customs,
            champions: ChampionPolicy::Both,
            ..ServerConfig::default()
        };
        match LocalServer::start_directed(cfg, Some(director)) {
            Ok(s) => {
                let address = GString::from(s.address());
                self.server = Some(s);
                address
            }
            Err(e) => {
                self.error = e.to_string();
                GString::new()
            }
        }
    }

    /// Show another of the champion's demonstrations, from its start: 0 the passive, 1 to 4
    /// Q W E R.
    #[func]
    fn show_slot(&mut self, slot: i64) {
        lock(&self.showing).ask = Some(slot.max(0) as usize);
    }

    /// The demonstration on: `{ slot, t, seconds, say, look, reach }`, in seconds and game units;
    /// `slot` is -1 until the one asked for is on.
    #[func]
    fn showing(&self) -> VarDictionary {
        let s = lock(&self.showing).clone();
        let mut d = VarDictionary::new();
        d.set("slot", if s.ask.is_some() { -1 } else { s.slot as i64 });
        d.set("t", s.t);
        d.set("seconds", s.seconds);
        d.set("say", s.say.as_str());
        d.set("look", Vector2::new(s.look.x, s.look.y));
        d.set("reach", s.reach);
        d
    }

    /// Why the last `start` failed.
    #[func]
    fn error(&self) -> GString {
        GString::from(self.error.as_str())
    }

    #[func]
    fn stop(&mut self) {
        self.server = None;
    }

    #[func]
    fn running(&self) -> bool {
        self.server.is_some()
    }
}
