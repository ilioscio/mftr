//! The runtime layer stack of 10 §6, driven by simulation state each frame:
//!
//! ```text
//! locomotion (idle / idle_ready / walk / run / run_fast by speed)  →  action (attack or cast;
//!   upper body or full)  →  additive (rooted struggle)  →  flourish (dash start / travel / land,
//!   idle fidgets)  →  flinch (minions, additive)  →  override (stunned, dead)
//! ```
//!
//! Actions are **retimed** to the sim (10 §4.3): a windup's progress maps to `[0, fire]` of
//! the clip and a follow-through's to `[fire, end]`, so the release lands on the sim's fire time
//! at any attack speed. Without a progress (remote attacks) the clip plays at its own rate.
//!
//! Nothing pops (D84): when a layer starts a new clip, the difference between the pose last shown
//! and the new one is kept as an offset that dies away over `EASE_IN`, always gone well before
//! an action's `fire`. An action cut short gives the legs back at once and the upper body a
//! moment later, and a runner leans into turns, starts and stops.

use crate::glb::qmul;
use crate::pose::{Layer, Library, Pose, Trs, add, blend, conj, normalize, slerp};

/// Moving slower than this (u/s) counts as standing.
const MOVING: f32 = 20.0;
/// Below this ground speed walk, at or above it run (u/s).
const RUN_FROM: f32 = 230.0;
/// The locomotion cycle stretches this far before looking wrong (10 §5.1 *(start)*).
const RATE_RANGE: (f32, f32) = (0.6, 1.6);
/// Dashes play the run cycle this fast.
const DASH_RATE: f32 = 1.8;
/// Blends (10 §6 *(start)*): idle ↔ run, an action cut short, leaving a CC pose.
const LOCO_BLEND: f32 = 0.08;
const ACTION_OUT: f32 = 0.05;
/// An action cut short: the legs are free after `ACTION_OUT`, the upper body follows through and
/// settles this long (D84).
const UPPER_OUT: f32 = 0.16;
/// How long the pose shown before a new clip takes to die away (D84), and the share of a windup it
/// may take at most, so a fast attack still strikes with its own pose.
const EASE_IN: f32 = 0.12;
const EASE_WINDUP: f32 = 0.6;
/// Leaning (D84). The sim turns and stops a unit in a frame or three, so the body carries the
/// momentum instead: each radian turned (at running speed) and each u/s gained adds this much
/// bank, up to a most; it bleeds off over `BANK_TIME` and the body follows it in `LEAN_TIME`.
const BANK_TURN: f32 = 0.10;
const BANK_ACCEL: f32 = 0.000_35;
const LEAN_MAX: f32 = 0.14;
const BANK_TIME: f32 = 0.2;
const LEAN_TIME: f32 = 0.06;
const CC_OUT: f32 = 0.1;
/// After an action, the combat-ready idle shows this long (10 §5.1).
const READY_FOR: f32 = 3.0;
/// What a stance's clips for empty hands end in (`Drive::bare`): `idle_bare`, `attack_1_bare`.
pub const BARE: &str = "_bare";
/// An attack's variant with empty hands, beside the counter's bits.
pub const BARE_BLOW: u8 = 0x80;
/// Standing still this long plays an idle fidget (10 §5.1: 6–10 s *(start)*).
const FIDGET_AFTER: f32 = 8.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActionKind {
    /// Basic attacks started (the sim's counter): picks `attack_1` … `attack_4`, or alternates
    /// `attack_1` / `attack_2` for a pack with only those; with `BARE_BLOW`, their `_bare` ones.
    Attack { variant: u8 },
    /// Ability slot 0–5, cast as `variant` (`ability::variant`: a recast's stages, the empowered
    /// one), whose clip is `q2`, `q3` or `q4`; without one it plays the slot's.
    Cast { slot: u8, variant: u8 },
    /// Keep playing whatever action is showing (a follow-through whose action the drive no
    /// longer knows, e.g. after a cast fired). Nothing if none is.
    Continue,
}

/// What happened during one update, for sounds (A4c).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnimEvent {
    /// The locomotion cycle crossed a `foot_l` / `foot_r` marker (not while dashing).
    Foot,
    /// An attack or cast started its windup.
    Start(ActionKind),
    /// An attack or cast passed its `fire` marker: the moment a melee blow lands, a nova sweeps,
    /// a heal pulses (A6: effects without a projectile hang off this).
    Fire(ActionKind),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Windup,
    FollowThrough,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Action {
    pub kind: ActionKind,
    pub phase: Phase,
    /// 0..1 through the phase, from sim time; `None` = unknown (play at the clip's rate).
    pub progress: Option<f32>,
}

/// What the simulation says about a unit this frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Drive {
    pub dt: f32,
    /// Ground speed in u/s (as displayed).
    pub speed: f32,
    /// How fast the unit turns, rad/s, positive to its left (as displayed).
    pub turn: f32,
    pub dashing: bool,
    /// Which ability slot the dash is (0 = q … 3 = r), when known: picks that slot's dash clips
    /// for kits with several (A10). `None` plays the first.
    pub dash_slot: Option<u8>,
    pub stunned: bool,
    pub rooted: bool,
    pub dead: bool,
    /// Took a hit this frame: units with a `flinch` clip (minions, 10 §5.4) play it.
    pub hit: bool,
    /// The basic attack that just ended came to the blow. Without it a swing that ends was stopped:
    /// nothing hit, so nothing is told, and it isn't played on.
    pub landed: bool,
    /// Stands ready while idle, as just after a fight: a form is on (25).
    pub ready: bool,
    /// In the air over walls and units (25).
    pub flying: bool,
    /// Empty hands: what the stance carries is somewhere else. Its `_bare` clips play, where it has
    /// them.
    pub bare: bool,
    pub action: Option<Action>,
}

#[derive(Clone, Copy, Debug)]
struct Playing {
    clip: usize,
    kind: Option<ActionKind>,
    time: f32,
    weight: f32,
    /// The upper body's share of `weight`: it lets go later.
    upper_w: f32,
    /// Fading out: the drive no longer asks for it.
    leaving: bool,
    /// Passed its `fire` marker (its `Fire` event is out).
    fired: bool,
    /// An instant cast's `pulse`: plays to its end on its own.
    pulse: bool,
    /// Its windup's timing is known exactly (one's own, predicted), so its end is too.
    timed: bool,
}

/// How fast a unit's basic attacks follow each other, as seen: nobody is told it of others.
#[derive(Clone, Copy, Debug, Default)]
struct Swings {
    /// Seconds since the latest swing began.
    since: f32,
    /// How long the latest one that landed was wound up, and from its beginning to the next one's.
    windup: Option<f32>,
    every: Option<f32>,
}

/// A clip is hurried to keep up with quick attacks at most this much.
const HURRY: f32 = 4.0;

impl Swings {
    fn begin(&mut self) {
        self.every = self.windup.and(Some(self.since));
        self.since = 0.0;
    }

    /// How much faster than its own time a wind-up of `len` seconds plays.
    fn windup_rate(&self, len: f32) -> f32 {
        self.windup.map_or(1.0, |w| (len / w.max(0.01)).clamp(1.0, HURRY))
    }

    /// The same of a follow-through, to be over when the next swing begins.
    fn follow_rate(&self, len: f32) -> f32 {
        match (self.every, self.windup) {
            (Some(every), Some(w)) => (len / (every - w).max(0.01)).clamp(1.0, HURRY),
            _ => 1.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Flourish {
    DashStart,
    DashTravel,
    DashLand,
    Fidget,
}

/// The clips a unit stands and goes with.
#[derive(Clone, Debug, Default)]
struct Gait {
    idle: Option<usize>,
    idle_ready: Option<usize>,
    fidgets: Vec<usize>,
    walk: Option<usize>,
    run: Option<usize>,
    run_fast: Option<usize>,
}

#[derive(Clone, Debug)]
pub struct Animator {
    /// With what it carries, and with empty hands (the same, for a pack without `_bare` clips).
    gaits: [Gait; 2],
    bare: usize,
    /// Held in the air, moving or not (25: a form that flies); a pack without it runs on air.
    fly: Option<usize>,
    /// The kit's dash clips per slot: `(slot, <slot>_start, <slot>_travel, <slot>_land)`.
    dashes: Vec<(u8, Option<usize>, usize, Option<usize>)>,
    /// The dash playing (chosen when it starts, so its landing matches).
    dash: Option<(Option<usize>, usize, Option<usize>)>,
    stunned: Option<usize>,
    rooted: Option<usize>,
    death: Option<usize>,
    flinch: Option<usize>,
    /// Seconds into the flinch playing, if one is.
    flinch_t: Option<f32>,
    /// Minions (A5): an attack whose windup ended plays its follow-through to the end while the
    /// unit stands still, instead of being cut, wherever in it that was. Everybody else's does
    /// once the blow has landed (`Drive::landed`).
    pub finish_attacks: bool,
    swings: Swings,
    upper: Vec<bool>,
    /// The rest: root, pelvis and legs.
    lower: Vec<bool>,
    idle_time: f32,
    /// 0..1 through the locomotion cycle, shared by walk and run so switching keeps the step.
    loco_phase: f32,
    move_w: f32,
    rooted_w: f32,
    action: Option<Playing>,
    over: Option<Playing>,
    flourish: Option<(Flourish, Playing)>,
    was_dashing: bool,
    /// Seconds of the combat-ready idle left.
    ready_left: f32,
    /// Seconds standing still with nothing going on (fidgets).
    still: f32,
    next_fidget: usize,
    /// This update's events.
    pub events: Vec<AnimEvent>,
    /// Events raised between updates (a pulse), released by the next one.
    pending: Vec<AnimEvent>,
    /// The action last seen fired, while its follow-through lasts: a pulse in the middle of it is
    /// neither cut off by the rest of it nor followed by a second `Fire`.
    followed: Option<ActionKind>,
    /// The pose shown last, and a buffer for the layers going into it.
    shown: Pose,
    layer: Pose,
    /// What's left of the pose shown before a new clip: per bone, on top of the new one.
    ease: Vec<([f32; 3], [f32; 4])>,
    /// Seconds since the ease began; `None` when none runs.
    ease_t: Option<f32>,
    /// The locomotion clip showing, to tell a new one.
    loco: (Option<usize>, Option<usize>),
    speed: f32,
    /// Leaning forward and to the left, radians.
    lean: [f32; 2],
    /// The momentum it follows.
    bank: [f32; 2],
}

/// What locomotion shows: the idle and the moving cycle (clip, seconds).
type Loco = (Option<usize>, Option<(usize, f32)>);

impl Animator {
    pub fn new(lib: &Library) -> Animator {
        let dashes: Vec<(u8, Option<usize>, usize, Option<usize>)> = ["q", "w", "e", "r"]
            .iter()
            .enumerate()
            .filter_map(|(i, s)| {
                let travel = lib.clip(&format!("{s}_travel"))?;
                Some((i as u8, lib.clip(&format!("{s}_start")), travel, lib.clip(&format!("{s}_land"))))
            })
            .collect();
        let dash = dashes.first().map(|&(_, s, t, l)| (s, t, l));
        let gait = |end: &str| {
            let clip = |n: &str| lib.clip(&format!("{n}{end}"));
            Gait {
                idle: clip("idle"),
                idle_ready: clip("idle_ready"),
                fidgets: ["idle_fidget_1", "idle_fidget_2"].iter().filter_map(|n| clip(n)).collect(),
                walk: clip("walk"),
                run: clip("run"),
                run_fast: clip("run_fast"),
            }
        };
        let (held, bare) = (gait(""), gait(BARE));
        let bare = if bare.idle.is_some() && bare.run.is_some() { bare } else { held.clone() };
        Animator {
            gaits: [held, bare],
            bare: 0,
            fly: lib.clip("fly"),
            dashes,
            dash,
            stunned: lib.clip("cc_stunned"),
            rooted: lib.clip("cc_rooted"),
            death: lib.clip("death"),
            flinch: lib.clip("flinch"),
            flinch_t: None,
            finish_attacks: false,
            swings: Swings::default(),
            lower: lib.rig.subtree("spine_01").iter().map(|u| !u).collect(),
            upper: lib.rig.subtree("spine_01"),
            idle_time: 0.0,
            loco_phase: 0.0,
            move_w: 0.0,
            rooted_w: 0.0,
            action: None,
            over: None,
            flourish: None,
            was_dashing: false,
            ready_left: 0.0,
            still: 0.0,
            next_fidget: 0,
            events: Vec::new(),
            pending: Vec::new(),
            followed: None,
            shown: Pose::new(),
            layer: Pose::new(),
            ease: Vec::new(),
            ease_t: None,
            loco: (None, None),
            speed: 0.0,
            lean: [0.0; 2],
            bank: [0.0; 2],
        }
    }

    /// The clip an action plays: the champion's own, else the shared fallback.
    pub fn action_clip(lib: &Library, kind: ActionKind) -> Option<usize> {
        match kind {
            ActionKind::Attack { variant } => {
                if variant & BARE_BLOW != 0 {
                    let own = ["attack_4", "attack_1", "attack_2", "attack_3"][variant as usize % 4];
                    if let Some(c) = lib.clip(&format!("{own}{BARE}")) {
                        return Some(c);
                    }
                }
                let variant = variant & !BARE_BLOW;
                let chain = lib.clip("attack_3").is_some() && lib.clip("attack_4").is_some();
                let own = match variant % if chain { 4 } else { 2 } {
                    1 => "attack_1",
                    2 => "attack_2",
                    3 => "attack_3",
                    _ if chain => "attack_4",
                    _ => "attack_2",
                };
                lib.clip(own).or(lib.clip("attack_1")).or(lib.clip("attack_melee_alt"))
            }
            ActionKind::Cast { slot, variant } => {
                let own = |v: u8| lib.clip(mftr_sim::ability::variant::action(slot, v));
                own(variant).or_else(|| own(0)).or(lib.clip("cast_utility"))
            }
            ActionKind::Continue => None,
        }
    }

    /// An instant cast (no windup, so the drive never shows it): play its clip from `fire` to the
    /// end, with its `Fire` event in the next update (A6).
    pub fn pulse(&mut self, lib: &Library, kind: ActionKind) {
        if let Some(clip) = Self::action_clip(lib, kind) {
            let fire = lib.clips[clip].fire().min(lib.clips[clip].end());
            self.action = Some(Playing {
                clip,
                kind: Some(kind),
                time: fire,
                weight: 1.0,
                upper_w: 1.0,
                leaving: false,
                fired: true,
                pulse: true,
                timed: false,
            });
            self.pending.push(AnimEvent::Fire(kind));
        }
    }

    /// `advance`, with the pose to keep.
    pub fn update(&mut self, lib: &Library, d: &Drive) -> Pose {
        self.advance(lib, d).clone()
    }

    /// The clips on top of locomotion, to notice a new one starting.
    fn tops(&self) -> [Option<usize>; 3] {
        let clip = |p: Option<Playing>| p.filter(|p| !p.leaving).map(|p| p.clip);
        [clip(self.action), clip(self.flourish.map(|(_, p)| p)), clip(self.over)]
    }

    /// Advance by `d.dt` and return the pose to show.
    pub fn advance(&mut self, lib: &Library, d: &Drive) -> &Pose {
        let dt = d.dt.max(0.0);
        self.events.clear();
        self.events.append(&mut self.pending);
        self.idle_time += dt;
        self.bare = usize::from(d.bare);

        // Where every layer stands.
        let (tops, before) = (self.tops(), self.action.map(|a| a.time));
        let (loco_before, still) = (self.loco, self.move_w);
        let (idle, cycle) = self.locomotion(lib, d, dt);
        self.update_action(lib, d, dt);
        self.rooted_w = approach(self.rooted_w, if d.rooted && !d.dead { 1.0 } else { 0.0 }, dt / CC_OUT);
        self.update_flourish(lib, d, dt);
        self.update_override(d, dt);

        // The pose, from the topmost layer hiding all under it.
        let mut pose = std::mem::take(&mut self.shown);
        let mut layer = std::mem::take(&mut self.layer);
        let had = !pose.is_empty();
        // Only a new clip needs the pose it replaces.
        let now = self.tops();
        let fresh = |i: usize| now[i].is_some() && now[i] != tops[i];
        // The same clip from its start again (one attack after another), or a pulse.
        let again = match (self.action, before) {
            (Some(a), Some(t)) => !a.leaving && a.time + 0.02 < t,
            _ => false,
        };
        let loco_new = (loco_before.0 != self.loco.0 && still < 1.0) || (loco_before.1 != self.loco.1 && still > 0.0);
        let restart = had && dt > 0.0 && (fresh(0) || fresh(1) || fresh(2) || again || loco_new);
        if restart {
            self.ease.clear();
            self.ease.extend(pose.iter().map(|b| (b.t, b.r)));
        }

        let full = |p: Playing| p.weight >= 1.0 && p.upper_w >= 1.0;
        let over = self.over.filter(|&o| full(o));
        let flourish = self.flourish.map(|(_, f)| f).filter(|&f| full(f));
        let action = self.action.filter(|&a| full(a) && lib.clips[a.clip].layer == Layer::Full);
        if over.is_none() {
            if flourish.is_none() {
                if action.is_none() {
                    match (idle, cycle) {
                        (_, Some((c, t))) if self.move_w >= 1.0 => lib.sample_into(c, t, &mut pose),
                        (Some(i), _) => lib.sample_into(i, self.idle_time, &mut pose),
                        (None, _) => pose.clone_from(&lib.rig.rest),
                    }
                    if let Some((c, t)) = cycle.filter(|_| self.move_w > 0.0 && self.move_w < 1.0) {
                        lib.sample_into(c, t, &mut layer);
                        blend(&mut pose, &layer, self.move_w, None);
                    }
                }
                if let Some(a) = self.action {
                    if action.is_some() {
                        lib.sample_into(a.clip, a.time, &mut pose);
                    } else {
                        lib.sample_into(a.clip, a.time, &mut layer);
                        match lib.clips[a.clip].layer {
                            Layer::Additive => add(&mut pose, &layer, &lib.rig.rest, a.upper_w),
                            kind => {
                                blend(&mut pose, &layer, a.upper_w, Some(&self.upper));
                                if kind == Layer::Full {
                                    blend(&mut pose, &layer, a.weight, Some(&self.lower));
                                }
                            }
                        }
                    }
                }
                if let Some(c) = self.rooted.filter(|_| self.rooted_w > 0.0) {
                    lib.sample_into(c, self.idle_time, &mut layer);
                    add(&mut pose, &layer, &lib.rig.rest, self.rooted_w);
                }
            }
            if let Some((_, f)) = self.flourish {
                if flourish.is_some() {
                    lib.sample_into(f.clip, f.time, &mut pose);
                } else {
                    lib.sample_into(f.clip, f.time, &mut layer);
                    blend(&mut pose, &layer, f.weight, None);
                }
            }
        }
        if let Some(c) = self.flinch {
            if d.hit && !d.dead {
                self.flinch_t = Some(0.0);
            }
            if let Some(t) = self.flinch_t {
                if over.is_none() {
                    lib.sample_into(c, t, &mut layer);
                    add(&mut pose, &layer, &lib.rig.rest, 1.0);
                }
                let t = t + dt;
                self.flinch_t = (t < lib.clips[c].length).then_some(t);
            }
        }
        if let Some(o) = self.over {
            if over.is_some() {
                lib.sample_into(o.clip, o.time, &mut pose);
            } else {
                lib.sample_into(o.clip, o.time, &mut layer);
                blend(&mut pose, &layer, o.weight, None);
            }
        }
        self.lean(d, dt, &mut pose);
        self.ease(lib, dt, restart, &mut pose);
        self.shown = pose;
        self.layer = layer;
        &self.shown
    }

    /// Carry the pose a new clip replaced into it: `ease` holds that pose when `restart`, and from
    /// then on what's left of its difference.
    fn ease(&mut self, lib: &Library, dt: f32, restart: bool, pose: &mut Pose) {
        if restart {
            for (e, p) in self.ease.iter_mut().zip(pose.iter()) {
                e.0 = [e.0[0] - p.t[0], e.0[1] - p.t[1], e.0[2] - p.t[2]];
                e.1 = qmul(conj(p.r), e.1);
            }
            self.ease_t = Some(0.0);
        }
        let Some(t) = self.ease_t.map(|t| t + dt) else { return };
        let mut u = t / EASE_IN;
        if let Some(a) = self.action.filter(|a| !a.leaving && a.kind.is_some()) {
            let c = &lib.clips[a.clip];
            u = u.max(a.time / (c.fire() * EASE_WINDUP).max(1e-3));
        }
        if u >= 1.0 {
            self.ease_t = None;
            return;
        }
        self.ease_t = Some(t);
        let w = 1.0 - u * u * (3.0 - 2.0 * u);
        const NONE: [f32; 4] = [0.0, 0.0, 0.0, 1.0];
        for (e, p) in self.ease.iter().zip(pose.iter_mut()) {
            for k in 0..3 {
                p.t[k] += e.0[k] * w;
            }
            // (Most bones of a hand or a face didn't differ.)
            if e.1[3].abs() < 0.999_999 {
                p.r = normalize(qmul(p.r, slerp(NONE, e.1, w)));
            }
        }
    }

    /// Lean the whole body about its feet: into a turn, and against speeding up and stopping.
    fn lean(&mut self, d: &Drive, dt: f32, pose: &mut Pose) {
        let gained = d.speed - self.speed;
        self.speed = d.speed;
        let free = !(d.dead || d.stunned || d.dashing) && self.over.is_none() && self.flourish.is_none();
        let add = [gained * BANK_ACCEL, d.turn * dt * (d.speed / 330.0).min(1.5) * BANK_TURN];
        let (bleed, follow) = ((-dt / BANK_TIME).exp(), 1.0 - (-dt / LEAN_TIME).exp());
        for ((bank, lean), add) in self.bank.iter_mut().zip(&mut self.lean).zip(add) {
            *bank = if free { (*bank + add).clamp(-LEAN_MAX, LEAN_MAX) * bleed } else { 0.0 };
            *lean += (*bank - *lean) * follow;
        }
        let [ahead, left] = self.lean;
        if ahead.abs() + left.abs() < 1e-3 {
            return;
        }
        // The skeleton's space: +Y up, +Z ahead, +X left.
        let q = normalize([ahead / 2.0, 0.0, -left / 2.0, 1.0]);
        if let Some(root) = pose.first_mut() {
            *root = Trs { t: turned(q, root.t), r: normalize(qmul(q, root.r)), s: root.s };
        }
    }

    fn locomotion(&mut self, lib: &Library, d: &Drive, dt: f32) -> Loco {
        if d.flying
            && !d.dashing
            && let Some(c) = self.fly
        {
            self.move_w = approach(self.move_w, 1.0, dt / LOCO_BLEND);
            self.loco_phase = (self.loco_phase + dt / lib.clips[c].length.max(1e-3)).fract();
            self.loco = (Some(c), Some(c));
            return (Some(c), Some((c, self.loco_phase * lib.clips[c].length)));
        }
        let Gait { idle, idle_ready, walk, run, run_fast, .. } = &self.gaits[self.bare];
        let (idle, idle_ready, walk, run, run_fast) = (*idle, *idle_ready, *walk, *run, *run_fast);
        let moving = d.dashing || d.speed >= MOVING;
        self.move_w = approach(self.move_w, if moving { 1.0 } else { 0.0 }, dt / LOCO_BLEND);
        // run_fast above the midpoint between the two cycles' stride speeds (haste, 10 §5.1).
        let stride = |c: Option<usize>| c.and_then(|c| lib.clips[c].stride_speed);
        let fast = match (stride(run), stride(run_fast)) {
            (Some(a), Some(b)) if d.speed >= (a + b) / 2.0 && !d.dashing => run_fast,
            _ => None,
        };
        let cycle = if fast.is_some() {
            fast
        } else if d.dashing || d.speed >= RUN_FROM {
            run.or(walk)
        } else {
            walk.or(run)
        };
        if let Some(c) = cycle {
            let clip = &lib.clips[c];
            let rate = if d.dashing {
                DASH_RATE
            } else {
                (d.speed / clip.stride_speed.unwrap_or(d.speed.max(1.0))).clamp(RATE_RANGE.0, RATE_RANGE.1)
            };
            if moving {
                let before = self.loco_phase;
                self.loco_phase = (self.loco_phase + dt * rate / clip.length.max(1e-3)).fract();
                let after = self.loco_phase;
                let crossed =
                    |m: f32| if after >= before { before < m && m <= after } else { m > before || m <= after };
                let feet = ["foot_l", "foot_r"].iter().filter_map(|n| clip.marker(n));
                if !d.dashing && self.move_w > 0.5 && feet.map(|t| t / clip.length.max(1e-3)).any(crossed) {
                    self.events.push(AnimEvent::Foot);
                }
            }
        }
        if d.action.is_some() || d.ready {
            self.ready_left = READY_FOR;
        } else {
            self.ready_left = (self.ready_left - dt).max(0.0);
        }
        let idle = if self.ready_left > 0.0 { idle_ready.or(idle) } else { idle };
        self.loco = (idle, cycle);
        (idle, cycle.map(|c| (c, self.loco_phase * lib.clips[c].length)))
    }

    fn update_action(&mut self, lib: &Library, d: &Drive, dt: f32) {
        self.swings.since += dt;
        let mut want = if d.dead || d.stunned { None } else { d.action };
        if let Some(a) = want
            && a.kind == ActionKind::Continue
        {
            want = match self.action {
                Some(p) if !p.leaving => p.kind.map(|kind| Action { kind, ..a }),
                _ => None,
            };
        }
        // A blow begun with full hands ends so, though they're empty by then (and the other way round).
        if let (Some(a), Some(p)) = (&mut want, self.action.filter(|p| !p.leaving))
            && let (ActionKind::Attack { variant: v }, Some(ActionKind::Attack { variant: was })) = (a.kind, p.kind)
            && v ^ was == BARE_BLOW
            && (a.phase == Phase::FollowThrough || !p.fired)
        {
            a.kind = ActionKind::Attack { variant: was };
        }
        if want.is_none_or(|a| a.phase == Phase::Windup || Some(a.kind) != self.followed) {
            self.followed = None;
        }
        let over = self.followed;
        // A pulse plays to its end unless a new action, a stun or death takes over.
        if let Some(p) = &mut self.action
            && p.pulse
            && !p.leaving
            && !d.dead
            && !d.stunned
            && want.is_none_or(|a| Some(a.kind) == p.kind || Some(a.kind) == over)
        {
            let end = lib.clips[p.clip].end();
            p.time = (p.time + dt).min(end);
            p.leaving = p.time >= end;
            return;
        }
        match want {
            Some(a) => {
                let Some(clip) = Self::action_clip(lib, a.kind) else {
                    self.action = None;
                    return;
                };
                let c = &lib.clips[clip];
                let fresh = self.action.is_none_or(|p| {
                    p.leaving || p.kind != Some(a.kind) || (a.phase == Phase::Windup && p.time > c.fire())
                });
                let start = if a.phase == Phase::Windup { 0.0 } else { c.fire() };
                let attack = matches!(a.kind, ActionKind::Attack { .. });
                if fresh && a.phase == Phase::Windup {
                    self.events.push(AnimEvent::Start(a.kind));
                    if attack {
                        self.swings.begin();
                    }
                }
                // Another champion's swing: how it ends is told when it has. Until then its clip
                // waits just short of the blow.
                let (rate, ready) = if attack && !self.finish_attacks {
                    (self.swings.windup_rate(c.fire()), c.fire() - 0.001)
                } else {
                    (1.0, c.fire())
                };
                let mut p = if fresh {
                    Playing {
                        clip,
                        kind: Some(a.kind),
                        time: start,
                        weight: 1.0,
                        upper_w: 1.0,
                        leaving: false,
                        fired: false,
                        pulse: false,
                        timed: false,
                    }
                } else {
                    self.action.unwrap_or(Playing {
                        clip,
                        kind: Some(a.kind),
                        time: start,
                        weight: 1.0,
                        upper_w: 1.0,
                        leaving: false,
                        fired: false,
                        pulse: false,
                        timed: false,
                    })
                };
                let before = if fresh { -1.0 } else { p.time };
                p.time = match (a.phase, a.progress) {
                    (Phase::Windup, Some(x)) => x.clamp(0.0, 1.0) * c.fire(),
                    (Phase::FollowThrough, Some(x)) => c.fire() + x.clamp(0.0, 1.0) * (c.end() - c.fire()),
                    (Phase::Windup, None) => (p.time + dt * rate).min(ready),
                    (Phase::FollowThrough, None) => (p.time.max(c.fire()) + dt).min(c.end()),
                };
                if !p.fired && before < c.fire() && p.time >= c.fire() {
                    p.fired = true;
                    if self.followed == Some(a.kind) {
                        self.action = Some(p);
                        return;
                    }
                    self.events.push(AnimEvent::Fire(a.kind));
                }
                p.timed = a.progress.is_some();
                p.weight = 1.0;
                if p.fired && a.phase == Phase::FollowThrough {
                    self.followed = Some(a.kind);
                }
                self.action = Some(p);
            }
            None => {
                if let Some(p) = &mut self.action {
                    let end = lib.clips[p.clip].end();
                    let attack = matches!(p.kind, Some(ActionKind::Attack { .. }));
                    // The word that it landed may come a little after the windup's end (another's,
                    // over a bad line): a swing on its way out comes back for it. One's own was
                    // either over in time or stopped, whatever a correction thinks later.
                    let landed = attack && (p.fired || d.landed && !(p.leaving && p.timed));
                    if landed && !p.fired && p.leaving {
                        p.leaving = d.speed >= MOVING;
                    }
                    let follow = attack
                        && (self.finish_attacks || landed)
                        && !p.leaving
                        && d.speed < MOVING
                        && !d.dead
                        && !d.stunned;
                    if landed && !p.fired {
                        self.swings.windup = Some(self.swings.since);
                    }
                    if follow && p.time < end {
                        if landed
                            && !p.fired
                            && let Some(kind) = p.kind
                        {
                            p.fired = true;
                            self.events.push(AnimEvent::Fire(kind));
                        }
                        let fire = lib.clips[p.clip].fire();
                        let rate = if landed { self.swings.follow_rate(end - fire) } else { 1.0 };
                        p.time = (p.time.max(fire) + dt * rate).min(end);
                        p.weight = (p.weight + dt / ACTION_OUT).min(1.0);
                        p.upper_w = (p.upper_w + dt / ACTION_OUT).min(1.0);
                        return;
                    }
                    // A blow landed, or a cast ended at the very end of its windup: it fired, though
                    // no follow-through showed it (who walks on skips it, 10 §4.1).
                    let cast = !attack && !p.leaving && p.time >= 0.85 * lib.clips[p.clip].fire();
                    if !p.fired
                        && (landed || cast)
                        && !d.dead
                        && !d.stunned
                        && let Some(kind) = p.kind
                    {
                        p.fired = true;
                        self.events.push(AnimEvent::Fire(kind));
                    }
                    // Cut short (a move, a stun) or finished: blend back out quickly.
                    p.leaving = true;
                    p.time = (p.time + dt).min(lib.clips[p.clip].end());
                    p.weight = (p.weight - dt / ACTION_OUT).max(0.0);
                    p.upper_w -= dt / UPPER_OUT;
                    if p.upper_w <= 0.0 {
                        self.action = None;
                    }
                }
            }
        }
    }

    /// Dashes play the kit's start → travel (looping) → land clips; standing still long enough
    /// plays a fidget. Anything else happening cuts a fidget short.
    fn update_flourish(&mut self, lib: &Library, d: &Drive, dt: f32) {
        let play = |clip: usize| Playing {
            clip,
            kind: None,
            time: 0.0,
            weight: 1.0,
            upper_w: 1.0,
            leaving: false,
            fired: false,
            pulse: false,
            timed: false,
        };
        let blocked = d.dead || d.stunned;
        if d.dashing && !self.was_dashing {
            // A new dash: that slot's clips (or the kit's first set).
            let pick = self.dashes.iter().find(|(s, ..)| Some(*s) == d.dash_slot).or(self.dashes.first());
            self.dash = pick.map(|&(_, s, t, l)| (s, t, l));
        }
        if let Some((start, travel, land)) = self.dash.filter(|_| !blocked) {
            if d.dashing && !self.was_dashing {
                self.flourish = Some(match start {
                    Some(s) => (Flourish::DashStart, play(s)),
                    None => (Flourish::DashTravel, play(travel)),
                });
            } else if !d.dashing && self.was_dashing {
                self.flourish = land.map(|l| (Flourish::DashLand, play(l)));
            }
            if d.dashing
                && let Some((Flourish::DashStart, p)) = self.flourish
                && p.time >= lib.clips[p.clip].length
            {
                self.flourish = Some((Flourish::DashTravel, play(travel)));
            }
        }
        self.was_dashing = d.dashing;

        let busy = blocked || d.dashing || d.action.is_some() || d.speed >= MOVING || self.action.is_some();
        if busy {
            self.still = 0.0;
        } else if self.flourish.is_none() {
            self.still += dt;
            let fidgets = &self.gaits[self.bare].fidgets;
            if self.still >= FIDGET_AFTER && !fidgets.is_empty() {
                let clip = fidgets[self.next_fidget % fidgets.len()];
                self.next_fidget += 1;
                self.still = 0.0;
                self.flourish = Some((Flourish::Fidget, play(clip)));
            }
        }

        if let Some((kind, p)) = &mut self.flourish {
            let len = lib.clips[p.clip].length;
            p.time += dt;
            let interrupted = blocked
                || (*kind == Flourish::Fidget && busy)
                || (*kind != Flourish::Fidget && !d.dashing && *kind != Flourish::DashLand);
            let finished = *kind != Flourish::DashTravel && p.time >= len;
            if interrupted || finished || p.leaving {
                p.leaving = true;
                p.weight -= dt / ACTION_OUT;
                if p.weight <= 0.0 {
                    self.flourish = None;
                }
            }
        }
    }

    /// The flourish clip showing (dash parts, fidgets), if any.
    pub fn flourish_clip(&self) -> Option<usize> {
        self.flourish.map(|(_, p)| p.clip)
    }

    fn update_override(&mut self, d: &Drive, dt: f32) {
        let want = if d.dead {
            self.death
        } else if d.stunned {
            self.stunned
        } else {
            None
        };
        match (want, &mut self.over) {
            (Some(c), Some(p)) if p.clip == c && !p.leaving => p.time += dt,
            (Some(c), _) => {
                self.over = Some(Playing {
                    clip: c,
                    kind: None,
                    time: 0.0,
                    weight: 1.0,
                    upper_w: 1.0,
                    leaving: false,
                    fired: false,
                    pulse: false,
                    timed: false,
                })
            }
            (None, Some(p)) => {
                p.leaving = true;
                p.time += dt;
                p.weight -= dt / CC_OUT;
                if p.weight <= 0.0 {
                    self.over = None;
                }
            }
            (None, None) => {}
        }
    }

    /// The clip and time of the action showing, if any (for tests and debugging).
    pub fn action_time(&self) -> Option<(usize, f32)> {
        self.action.map(|a| (a.clip, a.time))
    }

    /// Blend weight of the moving cycle (0 standing, 1 moving).
    pub fn moving_weight(&self) -> f32 {
        self.move_w
    }
}

fn approach(x: f32, target: f32, step: f32) -> f32 {
    if x < target { (x + step).min(target) } else { (x - step).max(target) }
}

/// `v` turned by the unit quaternion `q`.
fn turned(q: [f32; 4], v: [f32; 3]) -> [f32; 3] {
    let r = qmul(qmul(q, [v[0], v[1], v[2], 0.0]), conj(q));
    [r[0], r[1], r[2]]
}
