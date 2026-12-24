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
    /// The champions on the stage from files.
    shown: Vec<ChampionId>,
}

fn lock(s: &Mutex<Showing>) -> std::sync::MutexGuard<'_, Showing> {
    s.lock().unwrap_or_else(|e| e.into_inner())
}

#[godot_api]
impl MftrPractice {
    #[func]
    fn create() -> Gd<MftrPractice> {
        Gd::from_init_fn(|base| MftrPractice {
            base,
            server: None,
            error: String::new(),
            showing: Default::default(),
            shown: Vec::new(),
        })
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

    /// Start the stage for demonstrations (28 §3), of our champions and those in the champion
    /// files `files` (one that can't be played is left out): the address to watch, or "" (see
    /// `error`).
    #[func]
    fn show(&mut self, files: PackedStringArray) -> GString {
        self.server = None;
        let mut texts = Vec::new();
        for f in files.as_slice() {
            let Ok(text) = std::fs::read_to_string(f.to_string()) else { continue };
            texts.push(text);
            if Customs::load(texts.clone()).is_err() {
                texts.pop();
            }
        }
        let first = ChampionId::ALL[0];
        let started = Customs::load(texts).and_then(|customs| {
            *lock(&self.showing) = Showing::default();
            self.shown = customs.ids.to_vec();
            let cfg = ServerConfig {
                scenario: Scenario::Duel,
                bots: 0,
                customs,
                champions: ChampionPolicy::Both,
                ..ServerConfig::default()
            };
            let director = Director::new(first, self.showing.clone());
            LocalServer::start_directed(cfg, Some(director)).map_err(|e| e.to_string())
        });
        match started {
            Ok(s) => {
                let address = GString::from(s.address());
                self.server = Some(s);
                address
            }
            Err(e) => {
                self.error = e;
                GString::new()
            }
        }
    }

    /// Show what `champion` can do, from the start: `slot` 0 the passive, 1 to 4 Q W E R. False if
    /// nobody here is called that.
    #[func]
    fn show_ability(&mut self, champion: GString, slot: i64) -> bool {
        let name = champion.to_string();
        let own = self.shown.iter().copied().find(|c| c.def().name == name);
        let Some(c) = own.or_else(|| ChampionId::by_name(&name).filter(|c| c.is_official())) else { return false };
        let mut showing = lock(&self.showing);
        showing.ask = Some((c, slot.max(0) as usize));
        showing.t = 0.0;
        drop(showing);
        true
    }

    /// The demonstration on: `{ slot, t, seconds, say, area }`, in seconds and game units;
    /// `slot` is -1 until the one asked for is on.
    #[func]
    fn showing(&self) -> VarDictionary {
        let s = lock(&self.showing).clone();
        let mut d = VarDictionary::new();
        d.set("slot", if s.ask.is_some() { -1 } else { s.slot as i64 });
        d.set("t", s.t);
        d.set("seconds", s.seconds);
        d.set("say", s.say.as_str());
        d.set("area", Rect2::new(Vector2::new(s.from.x, s.from.y), Vector2::new(s.to.x - s.from.x, s.to.y - s.from.y)));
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
