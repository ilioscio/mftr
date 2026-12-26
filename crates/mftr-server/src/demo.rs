//! Demonstrations (28 §3): what each of a champion's abilities does, played by the real game on a
//! practice server for the champion catalog to watch. A script says who stands where and who
//! does what when; everything after that is the simulation's.
//!
//! `demos/<champion>.demo` holds a champion's scripts, one per ability:
//!
//! ```text
//! [q] Chainhook                 the ability it's for, by name: a kit that changed gets the
//!                               automatic one until its script is written
//! say Against a wall it drags him instead.
//! wall 700                      a wall this far ahead (none: open ground)
//! foe 650,40 Rook               who's there: foe, foe2, ally, ally2, or minion / minion2…
//! for 5                         seconds until it starts over
//! 0.6 q foe                     at 0.6 s he casts Q at the foe
//! 1.4 foe go 300,0              the foe walks
//! ```
//!
//! Points are game units from where the champion starts, `x` ahead of them (right on the screen)
//! and `y` toward the camera; a name is where that unit is by then. Who acts comes first, the
//! champion if nobody's named. What they do: `q w e r d f` (cast at), `go`, `hit` (attack), `stop`,
//! `hurt` (leave them this share of their health), `mote` (their passive lights one there),
//! `stoke` (their furnace is as hot as it gets). `foe 400,0 @0.2` starts at that share.

use std::sync::{Arc, Mutex};

use mftr_sim::ability::{Ability, Effect};
use mftr_sim::strike::Shape;
use mftr_sim::{
    ChampionId, Command, CommandKind, MinionKind, PlayerId, QPoint, SubTick, TICK_HZ, Team, Tick, UnitId, UnitState,
    Vec2, World,
};

use crate::ServerCore;

/// The open ground along the arena's south, below all its walls; and the middle of the long
/// wall's west face, for a scene with a wall.
const OPEN: Vec2 = Vec2::new(1000.0, 3150.0);
const WALL: Vec2 = Vec2::new(2380.0, 1050.0);
/// How long a demonstration is unless it says.
pub const SECONDS: f32 = 4.5;

#[derive(Clone, Debug, PartialEq)]
pub enum At {
    Point(Vec2),
    Unit(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    Cast(u8, At),
    Go(At),
    Hit(String),
    Stop,
    Hurt(String, f32),
    Mote(Vec2),
    Stoke,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub at: f32,
    pub who: String,
    pub act: Act,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Actor {
    pub name: String,
    pub pos: Vec2,
    pub champion: Option<String>,
    /// The share of their health they start with.
    pub health: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Demo {
    /// The ability it was written for.
    pub ability: String,
    pub say: String,
    /// How far ahead a wall stands.
    pub wall: Option<f32>,
    pub actors: Vec<Actor>,
    pub steps: Vec<Step>,
    pub seconds: f32,
}

/// The scripts by slot letter: `p q w e r`.
pub const SLOTS: [char; 5] = ['p', 'q', 'w', 'e', 'r'];

fn point(s: &str) -> Option<Vec2> {
    let (x, y) = s.split_once(',')?;
    Some(Vec2::new(x.parse().ok()?, y.parse().ok()?))
}

fn is_name(s: &str) -> bool {
    s == "me" || s.starts_with("foe") || s.starts_with("ally") || s.starts_with("minion")
}

fn step(line: &str) -> Option<Step> {
    let mut w = line.split_whitespace().peekable();
    let at = w.next()?.parse().ok()?;
    let who = w.next_if(|s| is_name(s)).unwrap_or("me").to_string();
    let verb = w.next()?;
    let arg = w.next().unwrap_or("");
    let place = |s: &str| match point(s) {
        Some(p) => Some(At::Point(p)),
        None => is_name(s).then(|| At::Unit(s.to_string())),
    };
    let act = match verb {
        "go" => Act::Go(place(arg)?),
        "hit" => Act::Hit(is_name(arg).then(|| arg.to_string())?),
        "stop" => Act::Stop,
        "stoke" => Act::Stoke,
        "mote" => Act::Mote(point(arg)?),
        "hurt" => Act::Hurt(who.clone(), arg.parse().ok()?),
        _ if verb.len() == 1 => Act::Cast("qwerdf".find(verb)? as u8, place(arg)?),
        _ => return None,
    };
    Some(Step { at, who, act })
}

/// Every script in a champion's file, by slot.
pub fn parse(text: &str) -> Result<[Option<Demo>; 5], String> {
    let mut out: [Option<Demo>; 5] = Default::default();
    let mut slot = None;
    for (n, line) in text.lines().enumerate() {
        let line = line.trim();
        let bad = || format!("line {}: `{line}`", n + 1);
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(head) = line.strip_prefix('[') {
            let (letter, name) = head.split_once(']').ok_or_else(bad)?;
            let i = SLOTS.iter().position(|c| letter == c.to_string()).ok_or_else(bad)?;
            out[i] = Some(Demo { ability: name.trim().to_string(), seconds: SECONDS, ..Demo::default() });
            slot = Some(i);
            continue;
        }
        let demo = slot.and_then(|i: usize| out[i].as_mut()).ok_or_else(bad)?;
        let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
        match word {
            "say" => demo.say = rest.to_string(),
            "wall" => demo.wall = Some(rest.parse().map_err(|_| bad())?),
            "for" => demo.seconds = rest.parse().map_err(|_| bad())?,
            _ if is_name(word) => {
                let mut parts = rest.split_whitespace();
                let pos = parts.next().and_then(point).ok_or_else(bad)?;
                let mut actor = Actor { name: word.to_string(), pos, champion: None, health: 1.0 };
                for p in parts {
                    match p.strip_prefix('@') {
                        Some(h) => actor.health = h.parse().map_err(|_| bad())?,
                        None => actor.champion = Some(p.to_string()),
                    }
                }
                demo.actors.push(actor);
            }
            _ => demo.steps.push(step(line).ok_or_else(bad)?),
        }
    }
    for d in out.iter_mut().flatten() {
        d.steps.sort_by(|a, b| a.at.total_cmp(&b.at));
        let known = |n: &str| n == "me" || d.actors.iter().any(|a| a.name == n);
        for s in &d.steps {
            let to = match &s.act {
                Act::Cast(_, At::Unit(n)) | Act::Go(At::Unit(n)) | Act::Hit(n) => n.as_str(),
                _ => "me",
            };
            if !known(&s.who) || !known(to) {
                return Err(format!("{}: nobody is called `{}` or `{to}`", d.ability, s.who));
            }
        }
    }
    Ok(out)
}

/// The scripts we wrote.
fn written(champion: &str) -> &'static str {
    match champion {
        "Bastion" => include_str!("../demos/bastion.demo"),
        "Cairn" => include_str!("../demos/cairn.demo"),
        "Ember" => include_str!("../demos/ember.demo"),
        "Kedge" => include_str!("../demos/kedge.demo"),
        "Lumen" => include_str!("../demos/lumen.demo"),
        "Marrow" => include_str!("../demos/marrow.demo"),
        "Quill" => include_str!("../demos/quill.demo"),
        "Rook" => include_str!("../demos/rook.demo"),
        "Shade" => include_str!("../demos/shade.demo"),
        "Troth" => include_str!("../demos/troth.demo"),
        "Vesper" => include_str!("../demos/vesper.demo"),
        "Wren" => include_str!("../demos/wren.demo"),
        _ => "",
    }
}

/// How far ahead an effect is worth showing, and whether it's for a friend.
fn stage_for(e: &Effect) -> (f32, bool) {
    let near = |range: f32, share: f32| (range * share).clamp(180.0, 800.0);
    match e {
        Effect::Line(l) => (near(l.range, 0.6).min(620.0), false),
        Effect::Area(a) if a.range == 0.0 => (a.radius * 0.6, false),
        Effect::Area(a) => (near(a.range, 0.7), false),
        Effect::Beam(b) => (near(b.range, 0.5), false),
        Effect::Lunge(l) => (near(l.range, 0.85), false),
        Effect::Strike(s) => match s.shape {
            Shape::Rect { to, .. } => (to * 0.6, false),
            Shape::Cone { radius, .. } | Shape::Arc { radius, .. } => (radius * 0.6, false),
            Shape::Circle { ahead, .. } => (ahead.max(120.0), false),
        },
        Effect::Support(_) => (330.0, true),
        Effect::Raise(r) => (near(r.range.max(400.0), 0.7), false),
        Effect::Dash(_) | Effect::Blink(_) => (600.0, false),
        _ => (420.0, false),
    }
}

/// A demonstration for an ability nobody has written one for, from its own data: somebody to use it
/// on at a sensible distance, the cast, its recasts in their windows, and a blow after it.
pub fn automatic(slot: usize, ability: &Ability) -> Demo {
    let (ahead, friend) = stage_for(&ability.effect);
    let mut steps = Vec::new();
    let mut actors = vec![Actor { name: "foe".into(), pos: Vec2::new(ahead, 0.0), champion: None, health: 1.0 }];
    let me = |at: f32, act: Act| Step { at, who: "me".into(), act };
    let mut target = "foe";
    if friend {
        actors[0] = Actor { name: "ally".into(), pos: Vec2::new(ahead, 0.0), champion: None, health: 0.4 };
        target = "ally";
    }
    if matches!(ability.effect, Effect::Brace(_) | Effect::Guard(_) | Effect::Shield(_)) {
        // Something to take: the foe walks up and swings.
        steps.push(Step { at: 0.0, who: "foe".into(), act: Act::Hit("me".into()) });
    }
    let mut t = 0.9;
    steps.push(me(t, Act::Cast(slot as u8, At::Unit(target.into()))));
    let secs = |d: mftr_sim::SimDuration| d.0 as f32 / mftr_sim::SimDuration::from_millis(1000).0 as f32;
    let windup = ability.effect.windup().map_or(0.0, secs);
    let recast = ability.recast;
    for _ in 0..recast.count() {
        let gap = if recast.beat_to.0 > 0 {
            (secs(recast.beat_from) + secs(recast.beat_to)) / 2.0
        } else {
            (secs(recast.gap) + 0.5).min(secs(recast.window) * 0.8)
        };
        t += gap + windup;
        steps.push(me(t, Act::Cast(slot as u8, At::Unit(target.into()))));
    }
    if matches!(ability.effect, Effect::Form(_) | Effect::Dash(_) | Effect::Blink(_)) {
        steps.push(me(t + 0.6, Act::Hit("foe".into())));
    }
    let seconds = (t + windup + 2.6).max(SECONDS);
    Demo { ability: ability.name.to_string(), say: String::new(), wall: None, actors, steps, seconds }
}

/// The passive's, when nobody has written one: some blows.
fn plain_passive() -> Demo {
    Demo {
        actors: vec![Actor { name: "foe".into(), pos: Vec2::new(420.0, 0.0), champion: None, health: 1.0 }],
        steps: vec![Step { at: 0.5, who: "me".into(), act: Act::Hit("foe".into()) }],
        seconds: 5.0,
        ..Demo::default()
    }
}

/// A champion's five demonstrations: written where the script is for the ability it has now.
pub fn demos(champion: ChampionId) -> [Demo; 5] {
    let def = champion.def();
    let mut written = parse(written(def.name)).unwrap_or_default();
    std::array::from_fn(|i| {
        let name = if i == 0 { def.about.passive } else { def.abilities[i - 1].name };
        match written[i].take() {
            Some(d) if d.ability == name => d,
            _ if i == 0 => plain_passive(),
            _ => automatic(i - 1, &def.abilities[i - 1]),
        }
    })
}

/// What the catalog asks for and is told, shared with the server's thread.
#[derive(Clone, Debug, Default)]
pub struct Showing {
    /// Whom to show and which of `SLOTS`, from the start, the next time the director looks.
    pub ask: Option<(ChampionId, usize)>,
    pub slot: usize,
    /// How far into it we are, and how long it is, in seconds.
    pub t: f32,
    pub seconds: f32,
    pub say: String,
    /// Where on the map it plays: the corners around everyone's places and aims.
    pub from: Vec2,
    pub to: Vec2,
}

/// Plays a champion's demonstrations into a server's world, over and over, until it's asked for
/// another's.
pub struct Director {
    demos: [Demo; 5],
    champion: ChampionId,
    showing: Arc<Mutex<Showing>>,
    slot: usize,
    began: Option<Tick>,
    next: usize,
    seq: u32,
    cast: Vec<(String, UnitId, PlayerId)>,
}

fn quantized(p: Vec2) -> QPoint {
    QPoint::from_vec2(p)
}

impl Director {
    pub fn new(champion: ChampionId, showing: Arc<Mutex<Showing>>) -> Director {
        Director { demos: demos(champion), champion, showing, slot: 1, began: None, next: 0, seq: 0, cast: Vec::new() }
    }

    pub fn demo(&self) -> &Demo {
        &self.demos[self.slot]
    }

    /// Who else is there: nobody's double, and the same every time.
    fn other(&self, n: usize) -> ChampionId {
        let mut others = ["Bastion", "Rook", "Vesper", "Quill"].iter().filter_map(|n| ChampionId::by_name(n));
        others.by_ref().filter(|c| *c != self.champion).nth(n % 3).unwrap_or(self.champion)
    }

    fn origin(&self) -> Vec2 {
        match self.demo().wall {
            Some(d) => Vec2::new(WALL.x - d, WALL.y),
            None => OPEN,
        }
    }

    /// Where `who` is now.
    fn position(&self, world: &World, who: &str) -> Option<Vec2> {
        let id = self.cast.iter().find(|c| c.0 == who)?.1;
        world.unit(id).map(|u| u.state.pos)
    }

    fn place(&self, world: &World, at: &At) -> Option<Vec2> {
        match at {
            At::Point(p) => Some(self.origin() + *p),
            At::Unit(n) => self.position(world, n),
        }
    }

    /// Clear the ground and put everyone in their places.
    fn set_scene(&mut self, world: &mut World) {
        world.clear_field();
        self.cast.clear();
        let demo = self.demo().clone();
        let origin = self.origin();
        let me = Actor { name: "me".into(), pos: Vec2::ZERO, champion: None, health: 1.0 };
        let (mut foes, mut allies) = (0u8, 0u8);
        for a in std::iter::once(&me).chain(&demo.actors) {
            let pos = quantized(origin + a.pos).to_vec2();
            let blue = a.name == "me" || a.name.starts_with("ally");
            let team = if blue { Team::Blue } else { Team::Red };
            // Blue players have even numbers, red odd ones, as in a match.
            let (id, player) = if a.name.starts_with("minion") {
                let kind = if a.name.len().is_multiple_of(2) { MinionKind::Melee } else { MinionKind::Caster };
                (world.spawn_minion(kind, team, pos, None), PlayerId(u8::MAX))
            } else {
                let player = if a.name == "me" {
                    0
                } else if blue {
                    allies += 1;
                    2 * allies
                } else {
                    foes += 1;
                    2 * foes - 1
                };
                let n = (foes + 2 * allies) as usize;
                let champion = if a.name == "me" {
                    self.champion
                } else {
                    let named = a.champion.as_deref().and_then(ChampionId::by_name);
                    named.unwrap_or(self.other(n))
                };
                (world.spawn_champion(PlayerId(player), team, champion, pos), PlayerId(player))
            };
            if let Some(u) = world.unit_mut(id) {
                u.state = UnitState { progress: u.state.progress, ..UnitState::new(pos, u.stats.move_speed) };
                u.state.facing = Vec2::new(if blue { 1.0 } else { -1.0 }, 0.0);
                u.state.health = u.stats.max_health * a.health;
            }
            self.cast.push((a.name.clone(), id, player));
        }
    }

    /// Before each tick: start, or start over, and hand in what everyone does in it.
    pub fn drive(&mut self, core: &mut ServerCore) {
        let tick = core.world().tick();
        let due = self.act(core.world_mut(), tick);
        core.hand_in(due);
    }

    /// `drive` on a bare world (tests).
    pub fn act(&mut self, world: &mut World, tick: Tick) -> Vec<Command> {
        let ask = self.showing.lock().unwrap_or_else(|e| e.into_inner()).ask.take();
        if let Some((champion, slot)) = ask {
            if champion != self.champion {
                self.champion = champion;
                self.demos = demos(champion);
            }
            self.slot = slot.min(SLOTS.len() - 1);
            self.began = None;
        }
        let since = |b: Tick| (tick.0 - b.0) as f32 / TICK_HZ as f32;
        if self.began.is_none_or(|b| since(b) >= self.demo().seconds) {
            self.set_scene(world);
            self.began = Some(tick);
            self.next = 0;
        }
        let t = self.began.map_or(0.0, since);
        self.tell(t);
        let demo = self.demo().clone();
        let mut out = Vec::new();
        while let Some(s) = demo.steps.get(self.next).filter(|s| s.at <= t) {
            self.next += 1;
            if let Act::Hurt(who, share) = &s.act {
                let id = self.cast.iter().find(|c| c.0 == *who).map(|c| c.1);
                if let Some(u) = id.and_then(|id| world.unit_mut(id)) {
                    u.state.health = u.stats.max_health * share;
                }
                continue;
            }
            if let Act::Mote(p) = s.act {
                if let Some(id) = self.cast.iter().find(|c| c.0 == s.who).map(|c| c.1) {
                    world.light_mote(id, self.origin() + p);
                }
                continue;
            }
            if s.act == Act::Stoke {
                if let Some(id) = self.cast.iter().find(|c| c.0 == s.who).map(|c| c.1) {
                    world.stoke(id);
                }
                continue;
            }
            let Some(&(_, _, player)) = self.cast.iter().find(|c| c.0 == s.who) else { continue };
            let kind = match &s.act {
                Act::Cast(slot, at) => {
                    self.place(world, at).map(|p| CommandKind::Cast { slot: *slot, target: quantized(p) })
                }
                Act::Go(at) => self.place(world, at).map(|p| CommandKind::MoveTo(quantized(p))),
                Act::Hit(who) => self.cast.iter().find(|c| c.0 == *who).map(|c| CommandKind::Attack(c.1)),
                Act::Stop => Some(CommandKind::Stop),
                Act::Hurt(..) | Act::Mote(_) | Act::Stoke => None,
            };
            let Some(kind) = kind else { continue };
            self.seq += 1;
            out.push(Command { player, seq: self.seq, tick: tick.next(), sub: SubTick::new(0), kind });
        }
        out
    }

    fn tell(&self, t: f32) {
        let demo = self.demo();
        let mut lo = Vec2::ZERO;
        let mut hi = Vec2::ZERO;
        let mut hold = |p: Vec2| {
            lo = Vec2::new(lo.x.min(p.x), lo.y.min(p.y));
            hi = Vec2::new(hi.x.max(p.x), hi.y.max(p.y));
        };
        demo.actors.iter().for_each(|a| hold(a.pos));
        for s in &demo.steps {
            if let Act::Cast(_, At::Point(p)) | Act::Go(At::Point(p)) | Act::Mote(p) = s.act {
                hold(p);
            }
        }
        if let Some(d) = demo.wall {
            hold(Vec2::new(d, 0.0));
        }
        let mut s = self.showing.lock().unwrap_or_else(|e| e.into_inner());
        s.slot = self.slot;
        s.t = t;
        s.seconds = demo.seconds;
        s.say.clone_from(&demo.say);
        s.from = self.origin() + lo;
        s.to = self.origin() + hi;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mftr_sim::SimTime;
    use mftr_sim::map::MapId;

    /// Play `slot`'s demonstration once; what everyone lost, by name, and the world after each tick.
    fn play(champion: ChampionId, slot: usize, mut each: impl FnMut(&World)) -> Vec<(String, f32)> {
        let showing = Arc::new(Mutex::new(Showing { ask: Some((champion, slot)), ..Showing::default() }));
        let mut d = Director::new(champion, showing);
        let mut world = World::new(1);
        world.set_map(MapId::Arena.shared());
        let mut lost: Vec<(String, f32)> = Vec::new();
        let mut before: Vec<f32> = Vec::new();
        let mut k = 0;
        loop {
            let tick = world.tick();
            let due = d.act(&mut world, tick);
            if k == 0 {
                lost = d.cast.iter().map(|c| (c.0.clone(), 0.0)).collect();
                before = d.cast.iter().map(|c| world.unit(c.1).unwrap().state.health).collect();
            }
            world.step(&due);
            k += 1;
            for (i, c) in d.cast.iter().enumerate() {
                let h = world.unit(c.1).map_or(0.0, |u| u.state.health);
                lost[i].1 += (before[i] - h).max(0.0);
                before[i] = h;
            }
            each(&world);
            if k as f32 >= d.demo().seconds * TICK_HZ as f32 {
                return lost;
            }
        }
    }

    #[test]
    fn a_script_reads() {
        let d =
            parse("[q] X\nsay Hello.\nwall 700\nfoe 300,-20 Rook @0.5\nminion 1,2\n1 foe go me\n0.5 q foe\n").unwrap();
        let q = d[1].as_ref().unwrap();
        assert_eq!((q.ability.as_str(), q.say.as_str(), q.wall), ("X", "Hello.", Some(700.0)));
        assert_eq!(q.actors[0].champion.as_deref(), Some("Rook"));
        assert_eq!(q.steps[0].act, Act::Cast(0, At::Unit("foe".into())), "in order of time");
        assert!(parse("[q] X\n1 q foe\n").is_err(), "nobody by that name");
        assert!(parse("[q] X\n1 dance\n").is_err());
        assert!(parse("[z] X\n").is_err());
    }

    /// Every ability of every champion gets cast in its demonstration, and so does every recast.
    #[test]
    fn every_demonstration_shows_its_ability() {
        for c in ChampionId::ALL {
            let def = c.def();
            parse(written(def.name)).unwrap_or_else(|e| panic!("{}: {e}", def.name));
            for slot in 1..5 {
                let ability = &def.abilities[slot - 1];
                let mut cast = false;
                let lost = play(c, slot, |w| {
                    if let Some(u) = w.units().iter().find(|u| u.owner == Some(PlayerId(0)) && u.champion.is_some()) {
                        cast |= u.state.cooldowns[slot - 1] > SimTime::end_of(w.tick());
                    }
                });
                assert!(cast, "{} never casts {}", def.name, ability.name);
                let hurts = matches!(
                    ability.effect,
                    Effect::Line(_) | Effect::Area(_) | Effect::Strike(_) | Effect::Beam(_) | Effect::Lunge(_)
                );
                let hit: f32 = lost.iter().filter(|l| !l.0.starts_with("ally") && l.0 != "me").map(|l| l.1).sum();
                // `cargo test demo -- --nocapture` says who lost what.
                println!("{:8} {:18} {lost:?}", def.name, ability.name);
                assert!(!hurts || hit > 0.0, "{}'s {} hits nobody", def.name, ability.name);
            }
        }
    }
}
