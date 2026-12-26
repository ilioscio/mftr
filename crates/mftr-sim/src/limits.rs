//! What any champion's kit must respect, whoever made it (CR1b, 20 §9.4): the rules no balance
//! budget buys out, and sane bounds on every number. The official ten pass them (a test), and
//! `mftr-pack` refuses a champion file that doesn't.
//!
//! - **D10:** every dodge-intended ability gives a centered target time to react and walk out.
//! - **D36:** hard CC only on skillshots and telegraphed areas, never point-and-click; a hard-CC
//!   skillshot is classed `HardCc` (its reaction distance is 80% of its range).
//! - **D44:** delivery transformers only where they make sense (lines: all three; areas: echo
//!   and wide; nothing else).
//! - **Bounds** *(start)*: wide enough for any kit the genre knows, narrow enough that nothing
//!   breaks the sim or the screen. They are not balance: the balance budget (CR7) prices
//!   everything inside them.

use crate::ability::{Ability, Cc, Damage, Effect, FormSpec, ReactionClass, Rider, Transforms};
use crate::champion::{AttackSpec, ChampionDef, Stats};
use crate::flight::{Flight, WallRule};
use crate::strike::Shape;
use crate::time::{SUBTICKS_PER_SECOND, SimDuration};

fn ms(d: SimDuration) -> f32 {
    d.0 as f32 * 1000.0 / SUBTICKS_PER_SECOND as f32
}

struct Check<'a> {
    out: &'a mut Vec<String>,
    at: String,
}

impl Check<'_> {
    fn range(&mut self, what: &str, v: f32, lo: f32, hi: f32) {
        if !(lo..=hi).contains(&v) {
            self.out.push(format!("{}{what}: {v} is outside {lo}–{hi}", self.at));
        }
    }

    fn time(&mut self, what: &str, d: SimDuration, lo_ms: f32, hi_ms: f32) {
        self.range(&format!("{what} (ms)"), ms(d), lo_ms, hi_ms);
    }

    fn fail(&mut self, msg: impl std::fmt::Display) {
        self.out.push(format!("{}{msg}", self.at));
    }

    fn damage(&mut self, d: &Damage) {
        self.range("damage.base", d.base, 0.0, 400.0);
        self.range("damage.ad_ratio", d.ad_ratio, 0.0, 2.0);
        self.range("damage.ap_ratio", d.ap_ratio, 0.0, 2.0);
    }

    fn cc(&mut self, c: Cc) {
        match c {
            Cc::None => {}
            Cc::Stun(d) | Cc::Root(d) | Cc::Knockup(d) => self.time("cc", d, 250.0, 2500.0),
            Cc::Pull { to, hold } => {
                self.range("cc pull distance", to as f32, 100.0, 400.0);
                self.time("cc held after a pull", hold, 0.0, 1500.0);
            }
            Cc::Slow { pct, duration } => {
                self.range("cc slow %", pct as f32, 5.0, 80.0);
                self.time("cc slow", duration, 250.0, 4000.0);
            }
            Cc::Push { distance, wall, hold, .. } => {
                self.range("cc push distance", distance as f32, 50.0, 1000.0);
                self.time("cc push into a wall", wall, 0.0, 1500.0);
                self.time("cc held after a push", hold, 0.0, 1500.0);
            }
        }
    }
}

/// A value's `(lowest, highest)`.
type Bounds = (f32, f32);

fn stats(c: &mut Check, s: &Stats, growth: bool) {
    // Level 1 values, then per-level growth.
    let bounds: [(&str, f32, Bounds, Bounds); 7] = [
        ("max_health", s.max_health, (400.0, 900.0), (0.0, 130.0)),
        ("health_regen", s.health_regen, (0.0, 4.0), (0.0, 0.3)),
        ("armor", s.armor, (0.0, 60.0), (0.0, 6.0)),
        ("magic_resist", s.magic_resist, (0.0, 60.0), (0.0, 3.0)),
        ("attack_damage", s.attack_damage, (0.0, 90.0), (0.0, 5.0)),
        ("ability_power", s.ability_power, (0.0, 120.0), (0.0, 0.0)),
        ("move_speed", s.move_speed, (300.0, 360.0), (0.0, 0.0)),
    ];
    for (name, v, base, grow) in bounds {
        let (lo, hi) = if growth { grow } else { base };
        c.range(name, v, lo, hi);
    }
}

fn attack(c: &mut Check, a: &AttackSpec) {
    c.range("attack_speed", a.attack_speed, 0.5, 1.0);
    c.range("windup_fraction", a.windup_fraction, 0.1, 0.4);
    if a.bolt_speed == 0.0 {
        c.range("melee range", a.range, 100.0, 200.0);
    } else {
        c.range("range", a.range, 300.0, 650.0);
        c.range("bolt_speed", a.bolt_speed, 1000.0, 3000.0);
    }
}

fn secs(d: SimDuration) -> f32 {
    d.0 as f32 / SUBTICKS_PER_SECOND as f32
}

/// The first hard CC among them, else the first of any kind.
fn hardest(ccs: [Cc; 3]) -> Cc {
    ccs.into_iter().find(|c| c.is_hard()).or(ccs.into_iter().find(|c| *c != Cc::None)).unwrap_or(Cc::None)
}

/// A form, an ability's own or taken along with one.
fn form(c: &mut Check, f: &FormSpec, slot: usize) {
    c.time("duration", f.duration, 3000.0, 20_000.0);
    c.range("reach", f.reach, 0.0, 400.0);
    c.range("attack_damage %", f.attack_damage_pct as f32, 0.0, 40.0);
    c.range("attack_speed %", f.attack_speed_pct as f32, 0.0, 60.0);
    c.range("resist %", f.resist_pct as f32, 0.0, 60.0);
    c.range("speed %", f.speed_pct as f32, 0.0, 40.0);
    c.range("wide %", f.wide_pct as f32, 0.0, 60.0);
    c.range("bank %", f.bank_pct as f32, 0.0, 50.0);
    if slot != 3 {
        c.fail("a form is an ultimate's");
    }
    c.range("frail %", f.frail_pct as f32, 0.0, 60.0);
}

/// A skillshot's flight (25 §4.2).
fn flight(c: &mut Check, f: &Flight) {
    c.range("flight.bow", f.bow, 0.0, 500.0);
    c.range("flight.accel", f.accel, 0.0, 2000.0);
    match f.walls {
        WallRule::Ignore | WallRule::Stop => {}
        WallRule::Bank { times, refill, amp } => {
            c.range("flight.walls.times", times as f32, 1.0, 4.0);
            c.range("flight.walls.refill", refill, 0.0, 1.0);
            c.range("flight.walls.amp", amp, 0.5, 1.6);
        }
        WallRule::Soar { cost } => c.range("flight.walls.cost", cost, 0.1, 1.0),
    }
    if f.split.range > 0.0 {
        c.range("flight.split.range", f.split.range, 100.0, 1500.0);
        c.range("flight.split.share", f.split.share, 0.0, 1.5);
    }
    if f.chain.count > 0 {
        c.range("flight.chain.count", f.chain.count as f32, 1.0, 8.0);
        c.range("flight.chain.reach", f.chain.reach, 100.0, 800.0);
        c.range("flight.chain.share", f.chain.share, 0.0, 1.0);
    }
    if f.burst.radius > 0.0 {
        c.range("flight.burst.radius", f.burst.radius, 50.0, 400.0);
        c.range("flight.burst.share", f.burst.share, 0.0, 1.5);
        c.cc(f.burst.cc);
        c.cc(f.burst.wall_cc);
    }
    if f.bow > 0.0 && (f.accel > 0.0 || f.minds_walls()) {
        c.fail("flight: an arc can't also gather speed or mind walls");
    }
}

fn shape(c: &mut Check, s: Shape) {
    match s {
        Shape::Rect { from, to, half_width } => {
            c.range("shape.from", from, 0.0, 500.0);
            c.range("shape.to", to, 80.0, 700.0);
            c.range("shape.half_width", half_width, 25.0, 250.0);
            if to <= from {
                c.fail("shape: ends before it starts");
            }
        }
        Shape::Cone { radius, angle } => {
            c.range("shape.radius", radius, 80.0, 700.0);
            c.range("shape.angle", angle, 10.0, 180.0);
        }
        Shape::Arc { from, radius, angle } => {
            c.range("shape.from", from, 40.0, radius - 20.0);
            c.range("shape.radius", radius, 80.0, 700.0);
            c.range("shape.angle", angle, 10.0, 180.0);
        }
        Shape::Circle { ahead, radius } => {
            c.range("shape.ahead", ahead, 0.0, 600.0);
            c.range("shape.radius", radius, 40.0, 400.0);
        }
    }
}

fn ability(c: &mut Check, a: &Ability, slot: usize) {
    let ult = slot == 3;
    c.time("cooldown", a.cooldown, 1000.0, if ult { 180_000.0 } else { 60_000.0 });
    c.range("per_rank.damage", a.per_rank.damage, 0.0, 150.0);
    let ranks = if ult { 2 } else { 4 };
    if a.per_rank.cooldown.0 * ranks >= a.cooldown.0 {
        c.fail("per_rank.cooldown: the top rank's cooldown must stay above zero");
    }
    // D44: transformers where they make sense.
    let allowed = match a.effect {
        Effect::Line(_) => Transforms::LINE,
        Effect::Area(_) => Transforms::AREA,
        _ => Transforms::NONE,
    };
    if a.transforms.0 & !allowed.0 != 0 {
        c.fail("transforms: this effect doesn't take them (D44)");
    }
    for r in a.riders {
        match r {
            Rider::None | Rider::Bank => {}
            Rider::Form(f) => form(c, &f, slot),
            Rider::Stealth { duration, haste_pct } => {
                c.time("stealth", duration, 500.0, 3000.0);
                c.range("stealth haste %", haste_pct as f32, 0.0, 50.0);
            }
            Rider::Haste { pct, duration } => {
                c.range("haste %", pct as f32, 5.0, 60.0);
                c.time("haste", duration, 250.0, 4000.0);
            }
            Rider::Wake { duration, share_pct } => {
                c.time("wake", duration, 2000.0, 12_000.0);
                c.range("wake %", share_pct as f32, 0.0, 40.0);
                if !a.effects().any(|(_, e)| matches!(e, Effect::Area(_))) {
                    c.fail("riders: Wake needs an area to raise the dead in");
                }
            }
            Rider::Doom { duration, rise, share_pct } => {
                c.time("doom", duration, 1000.0, 10_000.0);
                c.time("doom.rise", rise, 3000.0, 15_000.0);
                c.range("doom %", share_pct as f32, 10.0, 60.0);
                if slot != 3 {
                    c.fail("riders: only an ultimate can doom");
                }
            }
            Rider::Soul { duration, share_pct, tear, slow_pct, slow } => {
                c.time("soul", duration, 1500.0, 8000.0);
                c.range("soul %", share_pct as f32, 10.0, 60.0);
                c.range("soul.tear", tear as f32, 400.0, 1500.0);
                c.range("soul.slow %", slow_pct as f32, 0.0, 70.0);
                c.time("soul.slow", slow, 0.0, 3000.0);
            }
            Rider::Mend { heal, heal_ap } => {
                c.range("mend", heal, 0.0, 200.0);
                c.range("mend ap", heal_ap, 0.0, 1.0);
                if !matches!(a.effect, Effect::Line(l) if l.flight.pierce) {
                    c.fail("riders: Mend needs a line that passes through");
                }
            }
            Rider::Thread { duration, nail, reach, share_pct, feed_pct } => {
                c.range("thread.feed %", feed_pct as f32, 0.0, 40.0);
                c.time("thread", duration, 1500.0, 6000.0);
                c.time("thread.nail", nail, 500.0, 3000.0);
                c.range("thread.reach", reach as f32, 300.0, 1500.0);
                c.range("thread %", share_pct as f32, 0.0, 40.0);
                let plain = |e: Effect| matches!(e, Effect::Line(l) if threads(&l));
                if !plain(a.effect) || a.recast.count() != 1 || !a.recast.steps[0].is_some_and(plain) {
                    c.fail("riders: Thread needs a line and one recast line, that end at the first hit and at walls");
                }
                if a.transforms.0 != 0 {
                    c.fail("riders: one thread at a time (no transforms)");
                }
            }
            Rider::Bind { duration, reach, share_pct } => {
                c.time("bind", duration, 1000.0, 6000.0);
                c.range("bind.reach", reach as f32, 300.0, 1500.0);
                c.range("bind %", share_pct as f32, 10.0, 50.0);
                let ally = |e: Effect| matches!(e, Effect::Support(s) if s.range > 0.0);
                if !a.effects().all(|(_, e)| ally(e)) || a.recast.count() > 1 {
                    c.fail("riders: Bind needs a support that reaches an ally, and at most one more");
                }
            }
            Rider::Knot { delay, duration, radius, share_pct, feed_pct } => {
                c.range("knot.feed %", feed_pct as f32, 0.0, 30.0);
                c.time("knot.delay", delay, 300.0, 1500.0);
                c.time("knot", duration, 1000.0, 5000.0);
                c.range("knot.radius", radius as f32, 250.0, 700.0);
                c.range("knot %", share_pct as f32, 0.0, 30.0);
                if slot != 3 {
                    c.fail("riders: only an ultimate can drop a knot");
                }
                if !matches!(a.effect, Effect::Line(l) if !l.flight.pierce) || a.recast.count() > 0 {
                    c.fail("riders: Knot needs one line that ends at its hit");
                }
                if a.transforms.0 != 0 {
                    c.fail("riders: one knot at a time (no transforms)");
                }
            }
            Rider::Mirror { share_pct } => c.range("mirror %", share_pct as f32, 10.0, 100.0),
            Rider::Refund { slot, duration } => {
                c.range("refund slot", slot as f32, 0.0, 2.0);
                c.time("refund", duration, 250.0, 4000.0);
            }
        }
    }
    let r = &a.recast;
    if r.count() > 0 {
        c.time("recast.window", r.window, 1000.0, 12_000.0);
        c.time("recast.gap", r.gap, 100.0, 2000.0);
        if r.steps[0].is_none() {
            c.fail("recast.steps: the first is missing");
        }
        if r.gap.0 >= r.window.0 {
            c.fail("recast.gap: must be shorter than the window");
        }
        if r.has_beat() {
            c.range("recast.beat amp", r.beat_amp, 1.0, 1.6);
            if !(r.gap.0 <= r.beat_from.0 && r.beat_from.0 < r.beat_to.0 && r.beat_to.0 <= r.window.0) {
                c.fail("recast.beat: must lie between the gap and the window's end");
            }
        }
    }
    // Each of its effects must respect the rules on its own.
    for (_, effect) in a.effects() {
        self::effect(c, a, effect, slot);
    }
}

/// Whether a line can carry a thread: it ends at its first hit, and at walls.
fn threads(l: &crate::ability::LineSkillshot) -> bool {
    let f = l.flight;
    f.walls == WallRule::Stop && crate::flight::Flight { walls: WallRule::Ignore, ..f }.is_none()
}

/// One effect of an ability: the base, a recast stage or the empowered one.
fn effect(c: &mut Check, a: &Ability, effect: Effect, slot: usize) {
    match effect {
        Effect::Line(s) => {
            c.time("windup", s.windup, 0.0, 1500.0);
            c.range("speed", s.speed, 400.0, 3000.0);
            c.range("radius", s.radius, 20.0, 150.0);
            c.range("range", s.range, 300.0, if s.flight.walls == WallRule::Stop { 3000.0 } else { 2000.0 });
            c.damage(&s.damage);
            c.cc(s.cc);
            flight(c, &s.flight);
        }
        Effect::Area(s) => {
            c.time("windup", s.windup, 0.0, 1500.0);
            c.range("range", s.range, 0.0, 2000.0);
            c.range("radius", s.radius, 50.0, 500.0);
            c.time("delay", s.delay, 0.0, 3000.0);
            c.damage(&s.damage);
            c.cc(s.cc);
            if s.pulses.count > 0 {
                c.range("pulses.count", s.pulses.count as f32, 1.0, 10.0);
                c.time("pulses.every", s.pulses.every, 250.0, 2000.0);
                c.range("pulses.share", s.pulses.share, 0.0, 1.0);
                if s.pulses.cc.is_hard() {
                    c.fail("pulses.cc: lingering areas can't hard-CC (D36)");
                }
                c.cc(s.pulses.cc);
            }
        }
        Effect::Dash(d) => {
            c.range("range", d.range, 100.0, 800.0);
            c.range("speed", d.speed, 600.0, 3000.0);
            if d.veil.some() {
                c.range("veil.radius", d.veil.radius, 100.0, 400.0);
                c.time("veil", d.veil.duration, 500.0, 6000.0);
            }
            if d.skim > 0.0 {
                c.range("skim", d.skim, d.range, 1500.0);
            }
            if d.hop && a.recast.count() == 0 && effect == a.effect {
                c.fail("hop: a hop needs a recast to hop on with");
            }
        }
        Effect::Blink(b) => {
            c.range("range", b.range, 100.0, 600.0);
            if b.left.some() {
                c.range("left.radius", b.left.radius, 50.0, 400.0);
                c.time("left.delay", b.left.delay, 0.0, 2000.0);
                c.damage(&b.left.damage);
                c.cc(b.left.cc);
            }
        }
        Effect::Strings(s) => {
            c.range("range", s.range, 200.0, 1200.0);
            c.range("reach", s.reach, 200.0, 1500.0);
            c.range("radius", s.radius, 50.0, 300.0);
            c.time("delay", s.delay, 300.0, 2000.0);
            c.damage(&s.damage);
            c.range("each", s.each, 0.0, 1.0);
            c.range("need", s.need as f32, 1.0, 9.0);
            c.cc(s.cc);
        }
        Effect::Ride(r) => {
            c.range("range", r.range, 100.0, 1000.0);
            c.time("duration", r.duration, 1000.0, 5000.0);
            c.range("shield", r.shield, 0.0, 300.0);
            c.range("shield_ap", r.shield_ap, 0.0, 1.0);
            c.range("step", r.step, 0.0, 500.0);
        }
        Effect::Call(s) => {
            c.range("range", s.range, 300.0, 2500.0);
            c.time("hold", s.hold, 500.0, 4000.0);
            if slot != 3 {
                c.fail("Call: only an ultimate can call an ally over");
            }
        }
        Effect::Throw(s) => {
            c.range("range", s.range, 200.0, 1000.0);
            c.range("speed", s.speed, 400.0, 2000.0);
            c.range("radius", s.radius, 50.0, 350.0);
            c.damage(&s.damage);
            c.cc(s.cc);
            if !matches!(a.effect, Effect::Call(_)) {
                c.fail("Throw: there must be somebody to throw (it follows Call)");
            }
        }
        Effect::Steal(s) => {
            c.range("range", s.range, 300.0, 1200.0);
            c.time("keep", s.keep, 5000.0, 45_000.0);
            c.time("again", s.again, 0.0, 180_000.0);
            if slot != 3 || a.recast.count() > 0 {
                c.fail("Steal: only an ultimate, with no recast, can hold a stolen one");
            }
        }
        Effect::Shield(s) => {
            c.range("amount", s.amount, 0.0, 400.0);
            c.time("duration", s.duration, 500.0, 6000.0);
        }
        Effect::Support(s) => {
            c.range("range", s.range, 0.0, 1000.0);
            c.range("heal", s.heal, 0.0, 300.0);
            c.range("heal_ap", s.heal_ap, 0.0, 1.5);
            c.range("heal_missing", s.heal_missing, 0.0, 0.3);
            c.range("shield", s.shield, 0.0, 400.0);
            c.range("shield_ap", s.shield_ap, 0.0, 1.5);
            if s.shield > 0.0 || s.shield_ap > 0.0 {
                c.time("duration", s.duration, 500.0, 6000.0);
            }
            if s.heal + s.heal_ap + s.heal_missing + s.shield + s.shield_ap == 0.0 {
                c.fail("support: heals and shields nothing");
            }
        }
        Effect::Lunge(l) => {
            c.range("range", l.range, 100.0, 800.0);
            c.range("speed", l.speed, 600.0, 3000.0);
            c.damage(&l.damage);
            c.cc(l.cc);
        }
        Effect::Beam(b) => {
            c.time("windup", b.windup, 0.0, 1500.0);
            c.range("range", b.range, 300.0, 2000.0);
            c.range("radius", b.radius, 20.0, 150.0);
            c.time("duration", b.duration, 250.0, 3000.0);
            c.time("every", b.every, 100.0, 1000.0);
            c.damage(&b.damage);
            c.cc(b.cc);
            c.range("recoil", b.recoil, 0.0, 600.0);
        }
        Effect::Strike(s) => {
            c.time("windup", s.windup, 0.0, 1500.0);
            shape(c, s.shape);
            c.damage(&s.damage);
            c.cc(s.cc);
            if let Some(w) = s.sweet {
                shape(c, w.shape);
                c.range("sweet.amp", w.amp, 1.0, 2.5);
                c.cc(w.cc);
            }
            c.range("step", s.step, 0.0, 400.0);
            c.range("kick", s.kick, 0.0, 600.0);
        }
        Effect::Raise(r) => {
            c.time("windup", r.windup, 0.0, 1500.0);
            c.range("range", r.range, 0.0, 1200.0);
            c.range("length", r.length, 150.0, 2000.0);
            c.range("radius", r.radius, 25.0, 100.0);
            // Clients learn of a wall this long before it stands (25 §4.1).
            c.time("delay", r.delay, 250.0, 2000.0);
            c.time("duration", r.duration, 500.0, 8000.0);
            c.range("sections", r.sections as f32, 1.0, 8.0);
            c.time("stagger", r.stagger, 0.0, 500.0);
            if r.ride && (!r.along || r.sections < 2 || r.stagger.0 == 0) {
                c.fail("ride: only a wall that runs along the aim in sections can be ridden");
            }
            c.damage(&r.damage);
            c.cc(r.cc);
        }
        Effect::Passage(p) => {
            c.time("windup", p.windup, 0.0, 1500.0);
            c.range("range", p.range, 300.0, 1500.0);
            c.range("radius", p.radius, 60.0, 200.0);
            c.time("delay", p.delay, 250.0, 2000.0);
            c.time("duration", p.duration, 1000.0, 15_000.0);
            c.range("speed", p.speed, 500.0, 2500.0);
            c.range("shield", p.shield, 0.0, 250.0);
        }
        Effect::Mirror(m) => {
            c.time("windup", m.windup, 0.0, 1000.0);
            c.range("range", m.range, 0.0, 1200.0);
            c.range("radius", m.radius, 40.0, 200.0);
            c.time("delay", m.delay, 250.0, 2000.0);
            c.time("duration", m.duration, 500.0, 10_000.0);
            c.range("reach", m.reach, 200.0, 1200.0);
            c.range("amp", m.amp, 0.5, 2.0);
            c.range("uses", m.uses as f32, 1.0, 10.0);
        }
        Effect::Mist(m) => {
            c.range("range", m.range, 0.0, 1200.0);
            c.range("reach", m.reach, 0.0, 600.0);
            c.range("clouds", m.clouds as f32, 1.0, 7.0);
            c.range("gap", m.gap, 80.0, 400.0);
            c.range("radius", m.radius, 80.0, 400.0);
            c.time("duration", m.duration, 500.0, 6000.0);
        }
        Effect::Brace(b) => {
            c.time("duration", b.duration, 500.0, 4000.0);
            c.range("reduction", b.reduction as f32, 0.0, 60.0);
            c.range("stored", b.stored, 0.0, 1.0);
            c.range("cap", b.cap, 0.0, 600.0);
            c.range("radius", b.radius, 50.0, 500.0);
            c.damage(&b.damage);
            c.cc(b.cc);
        }
        Effect::Guard(g) => {
            c.time("duration", g.duration, 300.0, 2500.0);
            c.range("radius", g.radius, 100.0, 500.0);
            c.damage(&g.damage);
            c.cc(g.cc);
        }
        Effect::Form(f) => form(c, &f, slot),
        Effect::Effigy(e) => {
            c.range("range", e.range, 0.0, 800.0);
            c.range("count", e.count as f32, 1.0, 4.0);
            c.range("scatter", e.scatter, 0.0, 400.0);
            if e.count > 1 && e.scatter < 100.0 {
                c.fail("scatter: more than one effigy needs room");
            }
            c.time("duration", e.duration, 1000.0, 10_000.0);
            c.range("radius", e.radius, 50.0, 400.0);
            c.damage(&e.damage);
            c.cc(e.cc);
        }
        Effect::Trade(t) => c.range("range", t.range, 200.0, 1500.0),
        Effect::Moor(m) => {
            c.time("windup", m.windup, 0.0, 1500.0);
            c.range("range", m.range, 200.0, 1200.0);
            c.range("radius", m.radius, 60.0, 300.0);
            c.time("delay", m.delay, 250.0, 2000.0);
            c.damage(&m.damage);
            c.cc(m.cc);
            if slot > 2 || !matches!(a.empowered, Some(Effect::HaulIn(_))) {
                c.fail("Moor: a Q, W or E whose planted self (`empowered`) hauls to the anchor");
            }
        }
        Effect::HaulIn(h) => {
            c.range("range", h.range, 300.0, 1500.0);
            c.range("speed", h.speed, 400.0, 2000.0);
            if !matches!(a.effect, Effect::Moor(_)) {
                c.fail("HaulIn: only to an anchor the same ability threw");
            }
        }
        Effect::Hold(h) => {
            c.range("radius", h.radius, 150.0, 500.0);
            c.time("delay", h.delay, 250.0, 1500.0);
            c.time("duration", h.duration, 500.0, 4000.0);
        }
        Effect::Tide(t) => {
            c.range("radius", t.radius, 300.0, 1000.0);
            c.time("delay", t.delay, 250.0, 1500.0);
            c.time("duration", t.duration, 2000.0, 10_000.0);
            c.range("with %", t.with_pct as f32, 0.0, 50.0);
            c.range("against %", t.against_pct as f32, 0.0, 50.0);
            if slot != 3 {
                c.fail("a tide is an ultimate's");
            }
        }
        Effect::Turn(t) => {
            c.time("delay", t.delay, 250.0, 1500.0);
            if !matches!(a.effect, Effect::Tide(_)) {
                c.fail("Turn: only a tide turns");
            }
        }
        Effect::Haul(h) => {
            // Everyone on a thread sees it coming this long, and any dash is a way out (D36).
            c.time("windup", h.windup, 400.0, 1500.0);
            c.range("distance", h.distance, 50.0, 400.0);
            c.range("friend", h.friend, 0.0, 600.0);
            c.damage(&h.damage);
            c.time("stun", h.stun, 0.0, 1500.0);
            c.range("speed", h.speed, 400.0, 3000.0);
            c.range("radius", h.radius, 20.0, 150.0);
            if a.recast.count() > 0 {
                c.fail("Haul: spends its threads, so there's nothing to recast");
            }
        }
        Effect::Release => {}
        Effect::Claim(_) => c.fail("Claim is a utility spell, not a champion ability"),
    }
    // D36 and D10: hard CC must be dodgeable, and dodge-intended shapes must be.
    let (cc, dodgeable) = match effect {
        Effect::Line(s) => (hardest([s.cc, s.flight.burst.cc, s.flight.burst.wall_cc]), true),
        // A strike's shape is shown for its windup.
        Effect::Strike(s) => (hardest([s.cc, s.sweet.map_or(Cc::None, |w| w.cc), Cc::None]), s.windup.0 > 0),
        Effect::Raise(r) => (r.cc, true),
        Effect::Brace(b) => (b.cc, false),
        Effect::Area(s) => (s.cc, s.range > 0.0 || s.delay.0 > 0),
        Effect::Beam(s) => (s.cc, true),
        Effect::Lunge(l) => (l.cc, false),
        // Whoever used an ability on the guard chose to; a burst's answer must leave them be.
        Effect::Guard(_) => (Cc::None, true),
        Effect::Effigy(e) => (e.cc, false),
        // Marked on the ground while they're in the air.
        Effect::Strings(s) => (s.cc, true),
        Effect::Throw(t) => (t.cc, true),
        Effect::Moor(m) => (m.cc, true),
        Effect::Blink(b) => (b.left.cc, b.left.delay.0 > 0),
        _ => (Cc::None, false),
    };
    if cc.is_hard() && !dodgeable {
        c.fail("hard CC on an effect you can't dodge (D36)");
    }
    let skillshot =
        matches!(effect, Effect::Line(_) | Effect::Beam(_) | Effect::Strike(_) | Effect::Raise(_) | Effect::Strings(_))
            || matches!(effect, Effect::Area(s) if s.range > 0.0);
    // With several effects the class is the hardest one's, and each is checked by its own CC.
    let several = a.effects().count() > 1;
    let hard = a.reaction == ReactionClass::HardCc;
    if skillshot && (cc.is_hard() && !hard || !cc.is_hard() && hard && !several) {
        c.fail("reaction: hard-CC skillshots are classed HardCc, and only they are");
    }
    // In an ability of several effects, the one the class is for must be dodgeable; a short blow
    // on the way to it needn't be.
    if several && hard && !cc.is_hard() {
        return;
    }
    if let Some(frac) = a.reaction.range_fraction() {
        let (have, need) = match effect {
            Effect::Line(s) => (s.reaction_time(frac * s.range), s.reaction_needed()),
            Effect::Area(s) => (s.reaction_time(), s.reaction_needed()),
            Effect::Beam(s) => (s.reaction_time(), s.reaction_needed()),
            // At the edge of its reach: an arm's length out (from behind it there's no time).
            Effect::Strike(s) => (s.reaction_time() + 0.35, s.reaction_needed()),
            Effect::Raise(r) => (secs(r.windup) + secs(r.delay), crate::ability::reaction_needed(r.radius)),
            Effect::Strings(s) => (secs(s.delay), crate::ability::reaction_needed(s.radius)),
            Effect::Moor(m) => (secs(m.windup) + secs(m.delay), crate::ability::reaction_needed(m.radius)),
            _ if several => return,
            _ => {
                c.fail("reaction: only skillshots and areas are dodge-intended");
                return;
            }
        };
        if have < need {
            c.fail(format!("too fast to dodge (D10): {have:.3} s to react, {need:.3} s needed"));
        }
    }
}

/// Every way `def` breaks the limits, as readable lines; empty if it passes.
pub fn problems(def: &ChampionDef) -> Vec<String> {
    let mut out = Vec::new();
    stats(&mut Check { out: &mut out, at: "stats.".into() }, &def.stats, false);
    stats(&mut Check { out: &mut out, at: "growth.".into() }, &def.growth, true);
    attack(&mut Check { out: &mut out, at: "attack.".into() }, &def.attack);
    for (i, a) in def.abilities.iter().enumerate() {
        let slot = ["Q", "W", "E", "R"][i];
        ability(&mut Check { out: &mut out, at: format!("{slot} {}: ", a.name) }, a, i);
    }
    let ties = |r: &Rider| matches!(r, Rider::Thread { .. } | Rider::Bind { .. } | Rider::Knot { .. });
    for a in &def.abilities {
        if a.riders.iter().filter(|r| ties(r)).count() > 1 {
            out.push(format!("{}: an ability throws one kind of thread", a.name));
        }
    }
    let hauls = def.abilities.iter().any(|a| a.effects().any(|(_, e)| matches!(e, Effect::Haul(_))));
    if hauls && !def.abilities.iter().any(|a| a.has(ties)) {
        out.push("Haul: no ability throws a thread to pull on".into());
    }
    passive(&mut Check { out: &mut out, at: "passive: ".into() }, &def.passive);
    resource(&mut Check { out: &mut out, at: "resource: ".into() }, &def.resource);
    let mut names: Vec<&str> = def.abilities.iter().map(|a| a.name).collect();
    names.sort_unstable();
    names.dedup();
    if names.len() < 4 {
        out.push("abilities: each needs its own name".into());
    }
    out
}

/// A kit's resource (01 §9): pools and costs within reason, and every cost payable from a full
/// pool.
fn resource(c: &mut Check, r: &crate::champion::Resource) {
    use crate::champion::ResourceKind;
    match r.kind {
        ResourceKind::None => {}
        ResourceKind::Mana | ResourceKind::Energy | ResourceKind::Rage => {
            c.range("max", r.max, 50.0, 1000.0);
            let hi = match r.kind {
                ResourceKind::Mana => 30.0,
                ResourceKind::Energy => 80.0,
                _ => 40.0,
            };
            c.range("regen", r.regen, 0.5, hi);
            for (i, cost) in r.costs.iter().enumerate() {
                c.range(&format!("costs[{i}]"), *cost, 0.0, r.max);
            }
        }
        ResourceKind::Health => {
            for (i, cost) in r.costs.iter().enumerate() {
                c.range(&format!("costs[{i}]"), *cost, 0.0, 300.0);
            }
        }
    }
}

/// A champion's own passive (20 §8.1): about an item's strength at most, so no passive
/// outweighs a kit.
fn passive(c: &mut Check, p: &crate::items::Passive) {
    use crate::items::Passive;
    let ms = |v: u64| v as f32;
    match *p {
        Passive::None => {}
        Passive::OnHitMagic { base, ap_ratio } => {
            c.range("base", base, 0.0, 60.0);
            c.range("ap_ratio", ap_ratio, 0.0, 0.6);
        }
        Passive::ThirdHit { base, bonus_ad } => {
            c.range("base", base, 0.0, 150.0);
            c.range("bonus_ad", bonus_ad, 0.0, 1.0);
        }
        Passive::Spellblade { base_ad } => c.range("base_ad", base_ad, 0.0, 2.0),
        Passive::Cleave { melee, ranged, radius } => {
            c.range("melee", melee, 0.0, 0.6);
            c.range("ranged", ranged, 0.0, 0.3);
            c.range("radius", radius, 100.0, 400.0);
        }
        Passive::Quicken { speed, ms: d } => {
            c.range("speed", speed, 0.0, 60.0);
            c.range("ms", ms(d), 500.0, 4000.0);
        }
        Passive::Sunder { per_stack, stacks, ms: d } => {
            c.range("per_stack × stacks", per_stack * stacks as f32, 0.0, 0.3);
            c.range("stacks", stacks as f32, 1.0, 10.0);
            c.range("ms", ms(d), 1000.0, 8000.0);
        }
        Passive::Thorns { base, bonus_armor, wounds } => {
            c.range("base", base, 0.0, 40.0);
            c.range("bonus_armor", bonus_armor, 0.0, 0.5);
            c.range("wounds", wounds, 0.0, 0.5);
        }
        Passive::Rally { shield, bonus_hp, threshold, duration_ms, cooldown_ms } => {
            c.range("shield", shield, 0.0, 400.0);
            c.range("bonus_hp", bonus_hp, 0.0, 1.0);
            c.range("threshold", threshold, 0.1, 0.5);
            c.range("duration_ms", ms(duration_ms), 1000.0, 6000.0);
            c.range("cooldown_ms", ms(cooldown_ms), 20_000.0, 180_000.0);
        }
        Passive::Warmth { max_hp, after_ms } => {
            c.range("max_hp", max_hp, 0.0, 0.05);
            c.range("after_ms", ms(after_ms), 3000.0, 15_000.0);
        }
        Passive::Bedrock { reach, cut } => {
            c.range("passive.reach", reach, 100.0, 500.0);
            c.range("passive.cut", cut, 0.02, 0.2);
        }
        Passive::Shatter { base, per_level, shield } => {
            c.range("passive.base", base, 10.0, 80.0);
            c.range("passive.per_level", per_level, 0.0, 12.0);
            c.range("passive.shield", shield, 0.0, 2.0);
        }
        Passive::Trajectory { near, far, amp } => {
            c.range("passive.near", near, 200.0, 1000.0);
            c.range("passive.far", far, near + 100.0, 2000.0);
            c.range("passive.amp", amp, 0.05, 0.4);
        }
        Passive::Ricochet { reach, share, .. } => {
            c.range("passive.reach", reach, 200.0, 600.0);
            c.range("passive.share", share, 0.1, 0.6);
        }
        Passive::Vantage { reach, bonus } => {
            c.range("passive.reach", reach, 100.0, 400.0);
            c.range("passive.bonus", bonus, 25.0, 150.0);
        }
        Passive::FromTheDark { base, bonus_ad, ms: d } => {
            c.range("base", base, 0.0, 120.0);
            c.range("bonus_ad", bonus_ad, 0.0, 1.0);
            c.range("ms", ms(d), 500.0, 4000.0);
        }
        Passive::Resonance { base, bonus_ad, stacks, ms: d } => {
            c.range("base", base, 0.0, 60.0);
            c.range("bonus_ad", bonus_ad, 0.0, 0.6);
            c.range("stacks", stacks as f32, 1.0, 5.0);
            c.range("ms", ms(d), 1000.0, 8000.0);
        }
        Passive::Remains { radius, most, ms: d } => {
            c.range("radius", radius, 300.0, 1500.0);
            c.range("most", most as f32, 1.0, 12.0);
            c.range("ms", ms(d), 3000.0, 60_000.0);
        }
        Passive::Motes { every_ms, heal, ability_power, most } => {
            c.range("every_ms", ms(every_ms), 4000.0, 60_000.0);
            c.range("heal", heal, 0.0, 80.0);
            c.range("ability_power", ability_power, 0.0, 3.0);
            c.range("most", most as f32, 0.0, 100.0);
        }
        Passive::DeadWeight { max_hp, attack_speed, speed, frail, shield, shield_ms, every_ms } => {
            c.range("max_hp", max_hp, 0.0, 0.05);
            c.range("attack_speed", attack_speed, 0.0, 1.0);
            c.range("speed", speed, 0.0, 60.0);
            c.range("frail", frail, 0.0, 0.5);
            c.range("shield", shield, 0.0, 0.15);
            c.range("shield_ms", ms(shield_ms), 500.0, 5000.0);
            c.range("every_ms", ms(every_ms), 4000.0, 60_000.0);
        }
        Passive::Furnace { stacks, ms: d } => {
            c.range("stacks", stacks as f32, 2.0, 5.0);
            c.range("ms", ms(d), 3000.0, 20_000.0);
        }
        other => c.fail(format!("{other:?} isn't a champion passive")),
    }
}

/// Read a champion file and check it, its price included (D71): the definition, or every
/// problem on one line. The file may come from anyone (a server's push, a player's upload:
/// D83), so a panic in the reader or the checks is a refusal, never a crash.
pub fn read_champion_file(text: &str) -> Result<ChampionDef, String> {
    read_champion_file_with(text, true)
}

/// [`read_champion_file`], with the price budget or without it (`budget: false`: a host
/// lifted it for sandbox play, D83). The limits always apply.
pub fn read_champion_file_with(text: &str, budget: bool) -> Result<ChampionDef, String> {
    std::panic::catch_unwind(|| read_and_check(text, budget))
        .unwrap_or_else(|_| Err("the champion file broke the reader (a bug: please report it)".to_string()))
}

/// Whether [`read_champion_file_with`] would accept `text`, without adding anything that lasts
/// (no names interned, nothing registered): a server checks a file a player brings this way
/// first, so a stream of refused files can't fill the process's tables (D83).
/// Returns the champion's name.
pub fn check_champion_file(text: &str, budget: bool) -> Result<String, String> {
    let (r, names) = crate::data::without_interning(|| read_champion_file_with(text, budget).map(|d| d.name));
    r.map(|n| crate::data::restore_names(n, &names)).map_err(|e| crate::data::restore_names(&e, &names))
}

fn read_and_check(text: &str, budget: bool) -> Result<ChampionDef, String> {
    let def = crate::data::read_champion(text).map_err(|e| e.to_string())?;
    let mut problems = problems(&def);
    // The balance budget (D71): a champion that costs more than it may isn't played.
    if budget && let Some(over) = crate::balance::over(&def) {
        problems.push(format!(
            "costs {:.0} points, over the {:.0}-point budget by {over:.0} (20 §9)",
            crate::balance::price(&def).total(),
            crate::balance::BUDGET
        ));
    }
    if problems.is_empty() { Ok(def) } else { Err(format!("`{}`: {}", def.name, problems.join("; "))) }
}

/// [`read_champion_file`], then register it: its id (the same one if it's registered already).
pub fn load_champion_file(text: &str) -> Result<crate::champion::ChampionId, String> {
    load_champion_file_with(text, true)
}

/// [`read_champion_file_with`], then register it.
pub fn load_champion_file_with(text: &str, budget: bool) -> Result<crate::champion::ChampionId, String> {
    let def = read_champion_file_with(text, budget)?;
    crate::champion::ChampionId::register(def).map_err(|_| "too many champions registered".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::champion::ChampionId;
    use crate::data::{read_champion, write_champion};

    /// D83: checking a file adds no names to the process's table, whether it passes or not,
    /// and a refusal names the champion as written.
    #[test]
    fn checking_a_file_leaves_no_names_behind() {
        let text = write_champion(ChampionId::Ember.def(), "")
            .replace("name: \"Ember\"", "name: \"Dry Check Zq\"")
            .replace(&format!("\"{}\"", ChampionId::Ember.def().abilities[0].name), "\"Dry Bolt Zq\"");
        assert!(text.contains("Dry Check Zq") && text.contains("Dry Bolt Zq"));
        assert_eq!(check_champion_file(&text, true).as_deref(), Ok("Dry Check Zq"));
        assert!(!crate::data::is_interned("Dry Check Zq") && !crate::data::is_interned("Dry Bolt Zq"));
        let slow = text.replace("move_speed: 325", "move_speed: 9999");
        assert_ne!(slow, text, "Ember's move speed is in the file");
        let e = check_champion_file(&slow, true).unwrap_err();
        assert!(e.starts_with("`Dry Check Zq`"), "{e}");
        assert!(!crate::data::is_interned("Dry Check Zq"));
        // Reading it for real interns, as before.
        read_champion_file(&text).unwrap();
        assert!(crate::data::is_interned("Dry Check Zq"));
    }

    #[test]
    fn the_official_ten_pass() {
        for c in ChampionId::ALL {
            assert_eq!(problems(c.def()), Vec::<String>::new(), "{}", c.def().name);
        }
    }

    fn with(edit: &str, to: &str) -> Vec<String> {
        let text = write_champion(crate::classic::ember().def(), "").replace(edit, to);
        assert!(text.contains(to), "{edit} not found");
        problems(&read_champion(&text).unwrap())
    }

    fn has(problems: &[String], what: &str) {
        assert!(problems.iter().any(|p| p.contains(what)), "{what} not in {problems:?}");
    }

    #[test]
    fn breaking_a_rule_is_reported() {
        // Bounds.
        has(&with("move_speed: 325", "move_speed: 500"), "stats.move_speed: 500 is outside");
        has(&with("radius: 35, range: 1100", "radius: 35, range: 9000"), "Q Ember Lance: range");
        // D10: a stun that lands before anyone can react.
        has(&with("windup_ms: 300, speed: 1300", "windup_ms: 0, speed: 3000"), "too fast to dodge (D10)");
        // D36: a hard-CC skillshot not classed as one, and hard CC on a point-and-click lunge.
        has(&with("reaction: HardCc", "reaction: Burst"), "classed HardCc");
        let lunge = "effect: Lunge(range: 500, speed: 1500, damage: (kind: Magic, base: 50), cc: Stun(ms: 1000))";
        has(&with("effect: Blink(range: 350)", lunge), "can't dodge (D36)");
        // D44: a blink that multishots.
        has(
            &with(
                "effect: Blink(range: 350),\n            reaction: None,",
                "effect: Blink(range: 350),\n            reaction: None,\n            transforms: [Multishot],",
            ),
            "D44",
        );
        has(&with("\"Flicker\"", "\"Ember Lance\""), "its own name");
    }
}
