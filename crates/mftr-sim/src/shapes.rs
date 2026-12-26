//! Reading and writing doc 25's terrain and geometry effects in champion files ([`crate::data`]):
//! `Line(..., flight: (...))`, `Strike(...)`, `Raise(...)`, `Passage(...)`, `Mirror(...)`,
//! `Mist(...)` and `Brace(...)`. Everything optional defaults to "doesn't".

use crate::ability::{Brace, Effect, Mirror, Mist, Passage, Raise};
use crate::data::{
    DataError, Fields, Line, Value, cc_field, cc_or, damage, err, int, ms_of, num, unit, variant, write_cc,
    write_damage,
};
use crate::flight::{Burst, Chain, Flight, Split, WallRule};
use crate::strike::{Shape, Strike, Sweet};

fn flag(f: &mut Fields, key: &str) -> Result<bool, DataError> {
    match f.take(key) {
        None => Ok(false),
        Some((v, at)) => match unit(v, &at)?.as_str() {
            "true" => Ok(true),
            "false" => Ok(false),
            _ => err(&at, "expected true or false"),
        },
    }
}

fn count(f: &mut Fields, key: &str, default: u8, max: u64) -> Result<u8, DataError> {
    match f.take(key) {
        None => Ok(default),
        Some((v, at)) => Ok(int(v, &at, max)? as u8),
    }
}

fn dmg(f: &mut Fields) -> Result<crate::ability::Damage, DataError> {
    let (v, a) = f.req("damage")?;
    damage(v, &a)
}

/// Damage that may be left out.
fn dmg_or(f: &mut Fields) -> Result<crate::ability::Damage, DataError> {
    match f.take("damage") {
        Some((v, a)) => damage(v, &a),
        None => Ok(crate::ability::Damage::NONE),
    }
}

/// A line's `flight: (...)`.
pub(crate) fn flight(f: &mut Fields) -> Result<Flight, DataError> {
    let Some((v, at)) = f.take("flight") else { return Ok(Flight::NONE) };
    let mut f = Fields::of(v, &at, None)?;
    let walls = match f.take("walls") {
        None => WallRule::Ignore,
        Some((v, at)) => {
            let (name, fields) = variant(v, &at)?;
            match (name.as_str(), fields) {
                ("Stop", None) => WallRule::Stop,
                ("Bank", Some(mut b)) => {
                    let out = WallRule::Bank {
                        times: count(&mut b, "times", 1, 5)?,
                        refill: b.f32_or("refill", 0.0)?,
                        amp: b.f32_or("amp", 1.0)?,
                    };
                    b.done()?;
                    out
                }
                ("Soar", Some(mut b)) => {
                    let out = WallRule::Soar { cost: b.f32("cost")? };
                    b.done()?;
                    out
                }
                _ => return err(&at, "expected Stop, Bank(times, refill, amp) or Soar(cost)"),
            }
        }
    };
    let split = match f.take("split") {
        None => Split::default(),
        Some((v, at)) => {
            let mut s = Fields::of(v, &at, None)?;
            let out = Split { range: s.f32("range")?, share: s.f32("share")? };
            s.done()?;
            out
        }
    };
    let chain = match f.take("chain") {
        None => Chain::default(),
        Some((v, at)) => {
            let mut s = Fields::of(v, &at, None)?;
            let out = Chain {
                count: count(&mut s, "count", 1, 10)?,
                reach: s.f32("reach")?,
                share: s.f32("share")?,
                again: flag(&mut s, "again")?,
            };
            s.done()?;
            out
        }
    };
    let burst = match f.take("burst") {
        None => Burst::NONE,
        Some((v, at)) => {
            let mut s = Fields::of(v, &at, None)?;
            let out = Burst {
                radius: s.f32("radius")?,
                share: s.f32_or("share", 1.0)?,
                cc: cc_or(&mut s)?,
                wall_cc: match s.take("wall_cc") {
                    Some((v, a)) => crate::data::cc(v, &a)?,
                    None => crate::ability::Cc::None,
                },
            };
            s.done()?;
            out
        }
    };
    let out = Flight {
        pierce: flag(&mut f, "pierce")?,
        bow: f.f32_or("bow", 0.0)?,
        to_point: flag(&mut f, "to_point")?,
        accel: f.f32_or("accel", 0.0)?,
        walls,
        split,
        chain,
        returns: flag(&mut f, "returns")?,
        grapple: flag(&mut f, "grapple")?,
        burst,
    };
    f.done()?;
    Ok(out)
}

pub(crate) fn write_flight(l: &mut Line, f: &Flight) {
    if f.is_none() {
        return;
    }
    let mut w = Line::new();
    w.yes("pierce", f.pierce).opt("bow", f.bow).yes("to_point", f.to_point).opt("accel", f.accel);
    match f.walls {
        WallRule::Ignore => {}
        WallRule::Stop => {
            w.put("walls", "Stop");
        }
        WallRule::Bank { times, refill, amp } => {
            w.put("walls", Line::new().put("times", times).put("refill", refill).put("amp", amp).wrap("Bank"));
        }
        WallRule::Soar { cost } => {
            w.put("walls", Line::new().put("cost", cost).wrap("Soar"));
        }
    }
    if f.split != Split::default() {
        w.put("split", Line::new().put("range", f.split.range).put("share", f.split.share).wrap(""));
    }
    if f.chain != Chain::default() {
        let c = f.chain;
        let mut cl = Line::new();
        cl.put("count", c.count).put("reach", c.reach).put("share", c.share).yes("again", c.again);
        w.put("chain", cl.wrap(""));
    }
    w.yes("returns", f.returns).yes("grapple", f.grapple);
    if f.burst != Burst::NONE {
        let b = f.burst;
        let mut bl = Line::new();
        bl.put("radius", b.radius).put("share", b.share);
        cc_field(&mut bl, b.cc);
        if b.wall_cc != crate::ability::Cc::None {
            bl.put("wall_cc", write_cc(b.wall_cc));
        }
        w.put("burst", bl.wrap(""));
    }
    l.put("flight", w.wrap(""));
}

fn shape(v: Value, at: &str) -> Result<Shape, DataError> {
    let (name, fields) = variant(v, at)?;
    let Some(mut f) = fields else { return err(at, "expected Rect(...), Cone(...) or Circle(...)") };
    let out = match name.as_str() {
        "Rect" => Shape::Rect { from: f.f32_or("from", 0.0)?, to: f.f32("to")?, half_width: f.f32("half_width")? },
        "Cone" => Shape::Cone { radius: f.f32("radius")?, angle: f.f32("angle")? },
        "Arc" => Shape::Arc { from: f.f32("from")?, radius: f.f32("radius")?, angle: f.f32("angle")? },
        "Circle" => Shape::Circle { ahead: f.f32_or("ahead", 0.0)?, radius: f.f32("radius")? },
        other => return err(at, format!("`{other}`: expected Rect, Cone or Circle")),
    };
    f.done()?;
    Ok(out)
}

fn write_shape(s: Shape) -> String {
    match s {
        Shape::Rect { from, to, half_width } => {
            Line::new().opt("from", from).put("to", to).put("half_width", half_width).wrap("Rect")
        }
        Shape::Arc { from, radius, angle } => {
            Line::new().put("from", from).put("radius", radius).put("angle", angle).wrap("Arc")
        }
        Shape::Cone { radius, angle } => Line::new().put("radius", radius).put("angle", angle).wrap("Cone"),
        Shape::Circle { ahead, radius } => Line::new().opt("ahead", ahead).put("radius", radius).wrap("Circle"),
    }
}

/// The effects of this module by name; `None` if `kind` isn't one.
pub(crate) fn effect(kind: &str, f: &mut Fields) -> Result<Option<Effect>, DataError> {
    Ok(Some(match kind {
        "Strike" => {
            let (v, at) = f.req("shape")?;
            Effect::Strike(Strike {
                windup: f.ms("windup_ms")?,
                shape: shape(v, &at)?,
                damage: dmg(f)?,
                cc: cc_or(f)?,
                sweet: match f.take("sweet") {
                    None => None,
                    Some((v, at)) => {
                        let mut s = Fields::of(v, &at, None)?;
                        let (v, a) = s.req("shape")?;
                        let out = Sweet { shape: shape(v, &a)?, amp: s.f32_or("amp", 1.0)?, cc: cc_or(&mut s)? };
                        s.done()?;
                        Some(out)
                    }
                },
                step: f.f32_or("step", 0.0)?,
                kick: f.f32_or("kick", 0.0)?,
                first: flag(f, "first")?,
                follow: flag(f, "follow")?,
            })
        }
        "Raise" => Effect::Raise(Raise {
            windup: f.ms("windup_ms")?,
            range: f.f32_or("range", 0.0)?,
            length: f.f32("length")?,
            radius: f.f32("radius")?,
            delay: f.ms("delay_ms")?,
            duration: f.ms("duration_ms")?,
            along: flag(f, "along")?,
            sections: count(f, "sections", 1, 8)?.max(1),
            stagger: f.ms_or("stagger_ms")?,
            ride: flag(f, "ride")?,
            stops_shots: flag(f, "stops_shots")?,
            damage: dmg_or(f)?,
            cc: cc_or(f)?,
        }),
        "Passage" => Effect::Passage(Passage {
            windup: f.ms("windup_ms")?,
            range: f.f32("range")?,
            radius: f.f32("radius")?,
            delay: f.ms("delay_ms")?,
            duration: f.ms("duration_ms")?,
            speed: f.f32("speed")?,
            shield: f.f32_or("shield", 0.0)?,
        }),
        "Mirror" => Effect::Mirror(Mirror {
            windup: f.ms_or("windup_ms")?,
            range: f.f32("range")?,
            radius: f.f32("radius")?,
            delay: f.ms("delay_ms")?,
            duration: f.ms("duration_ms")?,
            reach: f.f32("reach")?,
            amp: f.f32_or("amp", 1.0)?,
            uses: count(f, "uses", 1, 20)?,
        }),
        "Mist" => Effect::Mist(Mist {
            range: f.f32("range")?,
            reach: f.f32("reach")?,
            clouds: count(f, "clouds", 1, 9)?.max(1),
            gap: f.f32("gap")?,
            radius: f.f32("radius")?,
            duration: f.ms("duration_ms")?,
        }),
        "Brace" => {
            let (v, at) = f.req("reduction")?;
            Effect::Brace(Brace {
                duration: f.ms("duration_ms")?,
                reduction: int(v, &at, 90)? as u8,
                stored: f.f32_or("stored", 0.0)?,
                cap: f.f32_or("cap", 0.0)?,
                radius: f.f32("radius")?,
                damage: dmg(f)?,
                cc: cc_or(f)?,
            })
        }
        _ => return Ok(None),
    }))
}

/// The names [`effect`] takes.
pub const EFFECTS: [&str; 6] = ["Strike", "Raise", "Passage", "Mirror", "Mist", "Brace"];

pub(crate) fn write_effect(e: &Effect) -> Option<String> {
    let mut l = Line::new();
    Some(match *e {
        Effect::Strike(s) => {
            l.put("windup_ms", ms_of(s.windup)).put("shape", write_shape(s.shape));
            l.put("damage", write_damage(&s.damage));
            cc_field(&mut l, s.cc);
            if let Some(w) = s.sweet {
                let mut wl = Line::new();
                wl.put("shape", write_shape(w.shape)).put("amp", w.amp);
                cc_field(&mut wl, w.cc);
                l.put("sweet", wl.wrap(""));
            }
            l.opt("step", s.step).opt("kick", s.kick).yes("first", s.first).yes("follow", s.follow);
            l.wrap("Strike")
        }
        Effect::Raise(r) => {
            l.put("windup_ms", ms_of(r.windup)).opt("range", r.range).put("length", r.length).put("radius", r.radius);
            l.put("delay_ms", ms_of(r.delay)).put("duration_ms", ms_of(r.duration)).yes("along", r.along);
            if r.sections != 1 {
                l.put("sections", r.sections);
            }
            l.opt_ms("stagger_ms", r.stagger).yes("ride", r.ride).yes("stops_shots", r.stops_shots);
            if r.damage != crate::ability::Damage::NONE {
                l.put("damage", write_damage(&r.damage));
            }
            cc_field(&mut l, r.cc);
            l.wrap("Raise")
        }
        Effect::Passage(p) => l
            .put("windup_ms", ms_of(p.windup))
            .put("range", p.range)
            .put("radius", p.radius)
            .put("delay_ms", ms_of(p.delay))
            .put("duration_ms", ms_of(p.duration))
            .put("speed", p.speed)
            .opt("shield", p.shield)
            .wrap("Passage"),
        Effect::Mirror(m) => l
            .opt_ms("windup_ms", m.windup)
            .put("range", m.range)
            .put("radius", m.radius)
            .put("delay_ms", ms_of(m.delay))
            .put("duration_ms", ms_of(m.duration))
            .put("reach", m.reach)
            .put("amp", m.amp)
            .put("uses", m.uses)
            .wrap("Mirror"),
        Effect::Mist(m) => l
            .put("range", m.range)
            .put("reach", m.reach)
            .put("clouds", m.clouds)
            .put("gap", m.gap)
            .put("radius", m.radius)
            .put("duration_ms", ms_of(m.duration))
            .wrap("Mist"),
        Effect::Brace(b) => {
            l.put("duration_ms", ms_of(b.duration)).put("reduction", b.reduction).opt("stored", b.stored);
            l.opt("cap", b.cap).put("radius", b.radius).put("damage", write_damage(&b.damage));
            cc_field(&mut l, b.cc);
            l.wrap("Brace")
        }
        _ => return None,
    })
}

/// `Push(distance, wall_ms, hold_ms, through)`.
pub(crate) fn push(f: &mut Fields) -> Result<crate::ability::Cc, DataError> {
    let (v, a) = f.req("distance")?;
    let distance = num(v, &a)?.round().min(2000.0) as u16;
    let (wall, hold) = (f.ms_or("wall_ms")?, f.ms_or("hold_ms")?);
    Ok(crate::ability::Cc::Push { distance, wall, hold, through: flag(f, "through")? })
}

pub(crate) fn dash_extras(f: &mut Fields, d: &mut crate::ability::Dash) -> Result<(), DataError> {
    d.through = flag(f, "through")?;
    d.skim = f.f32_or("skim", 0.0)?;
    d.hop = flag(f, "hop")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::data::{parse, read_ability};

    #[test]
    fn every_new_shape_round_trips() {
        for text in [
            "Line(windup_ms: 250, speed: 500, radius: 60, range: 2400, damage: (kind: Magic, base: 70, ap_ratio: 0.5), \
             flight: (accel: 700, walls: Stop, burst: (radius: 170, share: 1, cc: Slow(pct: 40, ms: 1500), wall_cc: \
             Knockup(ms: 750))))",
            "Line(windup_ms: 250, speed: 500, radius: 60, range: 900, damage: (kind: Magic, base: 70), flight: \
             (pierce: true, bow: 260, to_point: true, walls: Bank(times: 2, refill: 0.5, amp: 1.35), split: (range: \
             900, share: 0.8), chain: (count: 6, reach: 550, share: 0.85, again: true), returns: true, grapple: true))",
            "Line(windup_ms: 250, speed: 2000, radius: 30, range: 900, damage: (kind: Physical, base: 50), flight: \
             (walls: Soar(cost: 0.2)))",
            "Strike(windup_ms: 400, shape: Rect(to: 260, half_width: 110), damage: (kind: Magic, base: 60), cc: \
             Push(distance: 350, wall_ms: 1000), sweet: (shape: Circle(ahead: 200, radius: 60), amp: 1.5), step: 100, \
             kick: 50, first: true, follow: true)",
            "Strike(windup_ms: 400, shape: Cone(radius: 300, angle: 90), damage: (kind: Magic, base: 60), cc: \
             Push(distance: 800, through: true))",
            "Raise(windup_ms: 250, range: 700, length: 420, radius: 45, delay_ms: 500, duration_ms: 4000, stops_shots: true)",
            "Raise(windup_ms: 500, length: 1400, radius: 60, delay_ms: 450, duration_ms: 5000, along: true, sections: 5, \
             stagger_ms: 200, ride: true, damage: (kind: Magic, base: 140), cc: Knockup(ms: 750))",
            "Passage(windup_ms: 250, range: 900, radius: 110, delay_ms: 300, duration_ms: 6000, speed: 1100, shield: 60)",
            "Mirror(range: 750, radius: 90, delay_ms: 250, duration_ms: 5000, reach: 800, amp: 1.25, uses: 3)",
            "Mist(range: 700, reach: 300, clouds: 5, gap: 200, radius: 170, duration_ms: 5000)",
            "Brace(duration_ms: 2000, reduction: 35, stored: 0.6, cap: 300, radius: 300, damage: (kind: Magic, base: 50))",
            "Dash(range: 300, speed: 900, through: true, skim: 900, hop: true)",
            "Strike(windup_ms: 450, shape: Cone(radius: 300, angle: 170), damage: (kind: Physical, base: 70), sweet: \
             (shape: Arc(from: 210, radius: 300, angle: 170), amp: 1.4))",
            "Moor(windup_ms: 250, range: 600, radius: 150, delay_ms: 600, damage: (kind: Physical, base: 60), cc: \
             Slow(pct: 30, ms: 1500))",
            "HaulIn(range: 1000, speed: 800)",
            "Hold(radius: 350, delay_ms: 400, duration_ms: 2500)",
            "Tide(radius: 800, delay_ms: 400, duration_ms: 8000, with_pct: 25, against_pct: 35)",
            "Turn(delay_ms: 400)",
        ] {
            let file = |e: &str| format!("(name: \"T\", cooldown_ms: 5000, effect: {e}, reaction: None)");
            let a = read_ability(parse(&file(text)).unwrap(), "t").unwrap_or_else(|e| panic!("{e}: {text}"));
            let back = crate::data::write_effect(&a.effect);
            assert_eq!(back, text);
        }
    }
}
