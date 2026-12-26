//! What a tooltip says about an ability (`ability_info`, `champion_about`), straight from the
//! sim's data, so tooltips can't drift from the game.

use godot::prelude::*;
use mftr_sim::ChampionId;
use mftr_sim::ability::{Ability, Cc, DamageKind, Effect, FormSpec, Rider};
use mftr_sim::flight::WallRule;
use mftr_sim::strike::Shape;

/// Who casts it: what ranks and totals are worked out for.
pub struct Caster {
    pub rank: u8,
    pub max_rank: u8,
    pub ranked: bool,
    pub attack_damage: f32,
    pub ability_power: f32,
    pub haste: f32,
    pub camps: u8,
    /// Its empowered abilities come from a planted anchor (Dead Weight), not from heat.
    pub planted: bool,
}

fn secs(t: mftr_sim::SimDuration) -> f32 {
    t.0 as f32 / mftr_sim::time::SUBTICKS_PER_SECOND as f32
}

/// Everything about `a` (see `MatchClient::ability_info`).
pub fn info(a: &Ability, who: &Caster) -> VarDictionary {
    let mut d = VarDictionary::new();
    d.set("name", a.name);
    d.set("text", a.blurb);
    d.set("rank", who.rank as i64);
    d.set("max_rank", who.max_rank as i64);
    d.set("ranked", who.ranked);
    d.set("haste", who.haste);
    let cooldowns: PackedFloat32Array =
        (1..=who.max_rank).map(|r| secs(a.cooldown_at(r)) * 100.0 / (100.0 + who.haste)).collect();
    d.set("cooldowns", &cooldowns);
    effect(&mut d, a, a.effect, who);
    if a.recast.count() > 0 {
        let r = &a.recast;
        let mut steps = VarArray::new();
        for e in r.steps.iter().flatten() {
            let mut s = VarDictionary::new();
            effect(&mut s, a, *e, who);
            steps.push(&s.to_variant());
        }
        d.set("steps", &steps);
        let mut m = VarDictionary::new();
        m.set("window", secs(r.window));
        m.set("gap", secs(r.gap));
        if r.has_beat() {
            m.set("beat_from", secs(r.beat_from));
            m.set("beat_to", secs(r.beat_to));
            m.set("beat_amp", r.beat_amp);
        }
        d.set("recast", &m);
    }
    if let Some(e) = a.empowered {
        let mut m = VarDictionary::new();
        effect(&mut m, a, e, who);
        d.set("hot", &m);
        d.set("hot_name", if who.planted { "Planted" } else { "White-hot" });
    }
    let mut riders = VarArray::new();
    for r in a.riders {
        let mut m = VarDictionary::new();
        match r {
            Rider::None => continue,
            Rider::Stealth { duration, haste_pct } => {
                m.set("kind", "stealth");
                m.set("seconds", secs(duration));
                m.set("haste_pct", haste_pct as i64);
            }
            Rider::Haste { pct, duration } => {
                m.set("kind", "haste");
                m.set("seconds", secs(duration));
                m.set("haste_pct", pct as i64);
            }
            Rider::Mirror { share_pct } => {
                m.set("kind", "mirror");
                m.set("share_pct", share_pct as i64);
            }
            Rider::Bank => m.set("kind", "bank"),
            Rider::Wake { duration, share_pct } => {
                m.set("kind", "wake");
                m.set("seconds", secs(duration));
                m.set("share_pct", share_pct as i64);
            }
            Rider::Doom { duration, rise, share_pct } => {
                m.set("kind", "doom");
                m.set("seconds", secs(duration));
                m.set("rise", secs(rise));
                m.set("share_pct", share_pct as i64);
            }
            Rider::Soul { duration, share_pct, tear, slow_pct, slow } => {
                m.set("kind", "soul");
                m.set("seconds", secs(duration));
                m.set("share_pct", share_pct as i64);
                m.set("tear", tear as i64);
                m.set("slow_pct", slow_pct as i64);
                m.set("slow", secs(slow));
            }
            Rider::Thread { duration, nail, reach, share_pct, feed_pct } => {
                m.set("feed_pct", feed_pct as i64);
                m.set("kind", "thread");
                m.set("seconds", secs(duration));
                m.set("nail", secs(nail));
                m.set("reach", reach as i64);
                m.set("share_pct", share_pct as i64);
            }
            Rider::Bind { duration, reach, share_pct } => {
                m.set("kind", "bind");
                m.set("seconds", secs(duration));
                m.set("reach", reach as i64);
                m.set("share_pct", share_pct as i64);
            }
            Rider::Knot { delay, duration, radius, share_pct, feed_pct } => {
                m.set("feed_pct", feed_pct as i64);
                m.set("kind", "knot");
                m.set("delay", secs(delay));
                m.set("seconds", secs(duration));
                m.set("reach", radius as i64);
                m.set("share_pct", share_pct as i64);
            }
            Rider::Mend { heal, heal_ap } => {
                m.set("kind", "mend");
                let raw = |r: u8| heal + a.bonus_damage_at(r) * 0.6;
                let base: PackedFloat32Array = (1..=who.max_rank).map(raw).collect();
                m.set("base", &base);
                m.set("ap", heal_ap);
                m.set("total", raw(who.rank.max(1)) + heal_ap * who.ability_power);
            }
            Rider::Form(f) => form(&mut m, &f),
            Rider::Refund { slot, duration } => {
                m.set("kind", "refund");
                m.set("slot", slot as i64);
                m.set("seconds", secs(duration));
            }
        }
        riders.push(&m.to_variant());
    }
    if !riders.is_empty() {
        d.set("riders", &riders);
    }
    d
}

/// What one-lane modes make of a champion (25 §7), in a sentence for its player; "" for one they
/// leave alone.
pub fn one_lane(c: ChampionId) -> String {
    let (dealt, taken) = mftr_sim::champion::one_lane(c);
    let pct = |v: f32| ((v - 1.0).abs() * 100.0).round() as i32;
    let more = |v: f32| if v > 1.0 { "more" } else { "less" };
    let mut parts = Vec::new();
    if dealt != 1.0 {
        parts.push(format!("deal {}% {} damage, except to minions", pct(dealt), more(dealt)));
    }
    if taken != 1.0 {
        parts.push(format!("take {}% {} from champions", pct(taken), more(taken)));
    }
    if parts.is_empty() {
        return String::new();
    }
    format!("Your attacks and abilities {}.", parts.join(", and you "))
}

/// What a champion is called while in the form ability `name` gives, for the HUD: the word its
/// description uses, else the ability's own name.
pub fn form_name(name: &'static str) -> &'static str {
    if name == "Breakthrough" { "Unbound" } else { name }
}

/// A form's facts: an ability's own, or one taken along with it.
fn form(d: &mut VarDictionary, f: &FormSpec) {
    d.set("kind", "form");
    d.set("duration", secs(f.duration));
    d.set("reach", f.reach);
    for (name, v) in [
        ("attack_damage_pct", f.attack_damage_pct),
        ("attack_speed_pct", f.attack_speed_pct),
        ("resist_pct", f.resist_pct),
        ("speed_pct", f.speed_pct),
        ("wide_pct", f.wide_pct),
        ("bank_pct", f.bank_pct),
        ("frail_pct", f.frail_pct),
    ] {
        if v > 0 {
            d.set(name, v as i64);
        }
    }
    d.set("flying", f.flying);
}

/// One effect's parts: the ability's own, a recast stage's or the white-hot one's.
fn effect(d: &mut VarDictionary, a: &Ability, effect: Effect, who: &Caster) {
    let max_rank = who.max_rank;
    let per_rank = |f: &dyn Fn(u8) -> f32| -> PackedFloat32Array { (1..=max_rank).map(f).collect() };
    let now_rank = who.rank.max(1);
    let damage = |dmg: mftr_sim::ability::Damage| -> VarDictionary {
        let mut m = VarDictionary::new();
        m.set(
            "kind",
            match dmg.kind {
                DamageKind::Physical => "physical",
                DamageKind::Magic => "magic",
                DamageKind::True => "true",
            },
        );
        m.set("base", &per_rank(&|r| dmg.base + a.bonus_damage_at(r)));
        m.set("ad", dmg.ad_ratio);
        m.set("ap", dmg.ap_ratio);
        m.set("total", dmg.raw(who.attack_damage, who.ability_power) + a.bonus_damage_at(now_rank));
        m
    };
    let cc = |c: Cc| -> Option<VarDictionary> {
        let mut m = VarDictionary::new();
        let (kind, t, pct) = match c {
            Cc::None => return None,
            Cc::Stun(t) => ("stun", secs(t), 0),
            Cc::Root(t) => ("root", secs(t), 0),
            Cc::Knockup(t) => ("knockup", secs(t), 0),
            Cc::Pull { hold, .. } => ("pull", secs(hold), 0),
            Cc::Slow { pct, duration } => ("slow", secs(duration), pct),
            // `seconds`: the stun for whoever meets a wall; `hold`: for anybody else.
            Cc::Push { distance, wall, hold, through } => {
                m.set("hold", secs(hold));
                m.set("distance", distance as i64);
                m.set("through", through);
                ("push", secs(wall), 0)
            }
        };
        m.set("kind", kind);
        m.set("seconds", t);
        m.set("pct", pct as i64);
        Some(m)
    };
    let set_cc = |d: &mut VarDictionary, c: Cc| {
        if let Some(m) = cc(c) {
            d.set("cc", &m);
        }
    };
    match effect {
        Effect::Line(l) => {
            d.set("kind", "line");
            d.set("range", l.range);
            d.set("radius", l.radius);
            d.set("speed", l.speed);
            d.set("windup", secs(l.windup));
            if l.damage.base > 0.0 || l.damage.ad_ratio > 0.0 || l.damage.ap_ratio > 0.0 {
                d.set("damage", &damage(l.damage));
            }
            set_cc(d, l.cc);
            if !l.flight.is_none() {
                let f = l.flight;
                let mut m = VarDictionary::new();
                m.set("pierce", f.pierce);
                m.set("bow", f.bow);
                m.set("to_point", f.to_point);
                m.set("accel", f.accel);
                m.set("returns", f.returns);
                m.set("grapple", f.grapple);
                match f.walls {
                    WallRule::Ignore => {}
                    WallRule::Stop => m.set("walls", "stop"),
                    WallRule::Bank { times, refill, amp } => {
                        m.set("walls", "bank");
                        m.set("banks", times as i64);
                        m.set("refill", refill);
                        m.set("amp", amp);
                    }
                    WallRule::Soar { cost } => {
                        m.set("walls", "soar");
                        m.set("cost", cost);
                    }
                }
                if f.split.range > 0.0 {
                    m.set("split_range", f.split.range);
                    m.set("split_share", f.split.share);
                }
                if f.chain.count > 0 {
                    m.set("jumps", f.chain.count as i64);
                    m.set("jump_reach", f.chain.reach);
                    m.set("jump_share", f.chain.share);
                    m.set("jump_again", f.chain.again);
                }
                if f.burst.radius > 0.0 {
                    m.set("burst_radius", f.burst.radius);
                    m.set("burst_share", f.burst.share);
                    if let Some(c) = cc(f.burst.cc) {
                        m.set("burst_cc", &c);
                    }
                    if let Some(c) = cc(f.burst.wall_cc) {
                        m.set("wall_cc", &c);
                    }
                }
                d.set("flight", &m);
            }
        }
        Effect::Strike(s) => {
            d.set("kind", "strike");
            d.set("range", s.reach());
            d.set("radius", s.shape.half_width());
            d.set("cone", matches!(s.shape, Shape::Cone { .. }));
            d.set("windup", secs(s.windup));
            d.set("step", s.step);
            d.set("kick", s.kick);
            d.set("first", s.first);
            d.set("follow", s.follow);
            d.set("damage", &damage(s.damage));
            if let Some(w) = s.sweet {
                let mut m = VarDictionary::new();
                m.set("amp", w.amp);
                if let Some(c) = cc(w.cc) {
                    m.set("cc", &c);
                }
                d.set("sweet", &m);
            }
            set_cc(d, s.cc);
        }
        Effect::Raise(r) => {
            d.set("kind", "wall");
            d.set("range", if r.along { r.length } else { r.range });
            d.set("length", r.length);
            d.set("radius", r.radius);
            d.set("windup", secs(r.windup));
            d.set("delay", secs(r.delay));
            d.set("duration", secs(r.duration));
            d.set("stops_shots", r.stops_shots);
            d.set("along", r.along);
            d.set("ride", r.ride);
            if r.damage.base > 0.0 {
                d.set("damage", &damage(r.damage));
            }
            set_cc(d, r.cc);
        }
        Effect::Passage(p) => {
            d.set("kind", "tunnel");
            d.set("range", p.range);
            d.set("radius", p.radius);
            d.set("windup", secs(p.windup));
            d.set("duration", secs(p.duration));
            if p.shield > 0.0 {
                let mut m = VarDictionary::new();
                m.set("base", &per_rank(&|r| p.shield + a.bonus_damage_at(r)));
                m.set("ap", 0.0f32);
                m.set("total", p.shield + a.bonus_damage_at(now_rank));
                m.set("seconds", secs(mftr_sim::terrain::TUNNEL_SHIELD));
                d.set("shield", &m);
            }
        }
        Effect::Mirror(x) => {
            d.set("kind", "mirror");
            d.set("range", x.range);
            d.set("radius", x.radius);
            d.set("duration", secs(x.duration));
            d.set("reach", x.reach);
            d.set("amp", x.amp);
            d.set("uses", x.uses as i64);
        }
        Effect::Moor(m) => {
            d.set("kind", "moor");
            d.set("range", m.range);
            d.set("radius", m.radius);
            d.set("windup", secs(m.windup));
            d.set("delay", secs(m.delay));
            d.set("damage", &damage(m.damage));
            set_cc(d, m.cc);
        }
        Effect::HaulIn(h) => {
            d.set("kind", "haul_in");
            d.set("range", h.range);
            d.set("speed", h.speed);
        }
        Effect::Hold(h) => {
            d.set("kind", "hold");
            d.set("radius", h.radius);
            d.set("delay", secs(h.delay));
            d.set("duration", secs(h.duration));
        }
        Effect::Tide(t) => {
            d.set("kind", "tide");
            d.set("radius", t.radius);
            d.set("delay", secs(t.delay));
            d.set("duration", secs(t.duration));
            d.set("with_pct", t.with_pct as i64);
            d.set("against_pct", t.against_pct as i64);
        }
        Effect::Turn(t) => {
            d.set("kind", "turn");
            d.set("delay", secs(t.delay));
        }
        Effect::Mist(m) => {
            d.set("kind", "mist");
            d.set("range", m.range);
            d.set("radius", m.radius);
            d.set("clouds", m.clouds as i64);
            d.set("duration", secs(m.duration));
        }
        Effect::Brace(b) => {
            d.set("kind", "brace");
            d.set("duration", secs(b.duration));
            d.set("reduction_pct", b.reduction as i64);
            d.set("stored_pct", (b.stored * 100.0).round() as i64);
            d.set("cap", b.cap);
            d.set("radius", b.radius);
            d.set("damage", &damage(b.damage));
            set_cc(d, b.cc);
        }
        Effect::Area(r) => {
            d.set("kind", if r.range == 0.0 { "nova" } else { "area" });
            d.set("range", r.range);
            d.set("radius", r.radius);
            d.set("windup", secs(r.windup));
            d.set("delay", secs(r.delay));
            d.set("damage", &damage(r.damage));
            set_cc(d, r.cc);
            if r.pulses.count > 0 {
                // A lingering area: `{ count, every (s), share, cc }` strikes after landing.
                let mut p = VarDictionary::new();
                p.set("count", r.pulses.count as i64);
                p.set("every", secs(r.pulses.every));
                p.set("share", r.pulses.share);
                if let Some(m) = cc(r.pulses.cc) {
                    p.set("cc", &m);
                }
                d.set("pulses", &p);
            }
        }
        Effect::Beam(b) => {
            // A channel: the tooltip's damage is the whole channel's, `strikes` its hits.
            d.set("kind", "beam");
            d.set("range", b.range);
            d.set("radius", b.radius);
            d.set("windup", secs(b.windup));
            d.set("channel", secs(b.duration));
            d.set("strikes", b.strikes() as i64);
            d.set("recoil", b.recoil * secs(b.duration));
            d.set("damage", &damage(b.damage));
            set_cc(d, b.cc);
        }
        Effect::Lunge(l) => {
            d.set("kind", "lunge");
            d.set("range", l.range);
            d.set("speed", l.speed);
            d.set("damage", &damage(l.damage));
            set_cc(d, l.cc);
        }
        Effect::Dash(x) => {
            d.set("kind", "dash");
            d.set("range", x.range);
            d.set("speed", x.speed);
            d.set("through", x.through);
            d.set("skim", x.skim);
            d.set("hop", x.hop);
            if x.veil.some() {
                d.set("veil_radius", x.veil.radius);
                d.set("veil_seconds", x.veil.duration.0 as f32 / 1920.0);
            }
        }
        Effect::Blink(b) => {
            d.set("kind", "blink");
            d.set("range", b.range);
            if b.left.some() {
                d.set("left_radius", b.left.radius);
                d.set("left_delay", secs(b.left.delay));
                d.set("damage", &damage(b.left.damage));
                set_cc(d, b.left.cc);
            }
        }
        Effect::Strings(s) => {
            d.set("kind", "strings");
            d.set("range", s.range);
            d.set("reach", s.reach);
            d.set("radius", s.radius);
            d.set("delay", secs(s.delay));
            d.set("damage", &damage(s.damage));
            d.set("each_pct", s.each * 100.0);
            d.set("need", s.need as i64);
            set_cc(d, s.cc);
        }
        Effect::Ride(r) => {
            d.set("kind", "ride");
            d.set("range", r.range);
            d.set("duration", secs(r.duration));
            d.set("step", r.step);
            if r.shield > 0.0 {
                let mut m = VarDictionary::new();
                m.set("base", &per_rank(&|k| r.shield + a.bonus_damage_at(k)));
                m.set("ap", r.shield_ap);
                m.set("total", r.shield + r.shield_ap * who.ability_power + a.bonus_damage_at(now_rank));
                m.set("seconds", secs(r.duration));
                d.set("shield", &m);
            }
        }
        Effect::Call(c) => {
            d.set("kind", "call");
            d.set("range", c.range);
            d.set("duration", secs(c.hold));
        }
        Effect::Throw(t) => {
            d.set("kind", "throw");
            d.set("range", t.range);
            d.set("radius", t.radius);
            d.set("damage", &damage(t.damage));
            set_cc(d, t.cc);
        }
        Effect::Haul(h) => {
            d.set("kind", "haul");
            d.set("delay", secs(h.windup));
            d.set("distance", h.distance);
            d.set("friend", h.friend);
            d.set("damage", &damage(h.damage));
            d.set("stun", secs(h.stun));
        }
        Effect::Steal(s) => {
            d.set("kind", "steal");
            d.set("range", s.range);
            d.set("duration", secs(s.keep));
            d.set("again", secs(s.again));
        }
        Effect::Claim(c) => {
            d.set("kind", "claim");
            d.set("range", c.range);
            let mut m = VarDictionary::new();
            m.set("kind", "true");
            let camps = who.camps;
            let now = if camps >= mftr_sim::jungle::CLAIM_UPGRADE_CAMPS { c.upgraded } else { c.damage };
            m.set("base", &per_rank(&|_| now));
            m.set("ad", 0.0f32);
            m.set("ap", 0.0f32);
            m.set("total", now);
            d.set("damage", &m);
            d.set("claim_upgraded", c.upgraded);
            d.set("claim_camps", camps as i64);
            d.set("claim_upgrade_at", mftr_sim::jungle::CLAIM_UPGRADE_CAMPS as i64);
        }
        Effect::Shield(sh) => {
            d.set("kind", "barrier");
            let mut m = VarDictionary::new();
            m.set("base", &per_rank(&|_| sh.amount));
            m.set("ap", 0.0f32);
            m.set("total", sh.amount);
            m.set("seconds", secs(sh.duration));
            d.set("shield", &m);
        }
        Effect::Support(sup) => {
            d.set("kind", "support");
            d.set("range", sup.range);
            if sup.heal > 0.0 || sup.heal_missing > 0.0 {
                let extra = |r: u8| if sup.shield > 0.0 { 0.0 } else { a.bonus_damage_at(r) };
                let mut m = VarDictionary::new();
                m.set("base", &per_rank(&|r| sup.heal + extra(r)));
                m.set("ap", sup.heal_ap);
                m.set("missing_pct", sup.heal_missing * 100.0);
                m.set("total", sup.heal + sup.heal_ap * who.ability_power + extra(now_rank));
                d.set("heal", &m);
            }
            if sup.shield > 0.0 {
                let mut m = VarDictionary::new();
                m.set("base", &per_rank(&|r| sup.shield + a.bonus_damage_at(r)));
                m.set("ap", sup.shield_ap);
                m.set("total", sup.shield + sup.shield_ap * who.ability_power + a.bonus_damage_at(now_rank));
                m.set("seconds", secs(sup.duration));
                d.set("shield", &m);
            }
        }
        Effect::Guard(g) => {
            d.set("kind", "guard");
            d.set("duration", secs(g.duration));
            d.set("radius", g.radius);
            if g.damage.base > 0.0 {
                d.set("damage", &damage(g.damage));
            }
            set_cc(d, g.cc);
        }
        Effect::Form(f) => form(d, &f),
        Effect::Effigy(e) => {
            d.set("kind", "effigy");
            d.set("range", e.range);
            d.set("count", e.count as i64);
            d.set("scatter", e.scatter);
            d.set("duration", secs(e.duration));
            d.set("radius", e.radius);
            if e.damage.base > 0.0 {
                d.set("damage", &damage(e.damage));
            }
            set_cc(d, e.cc);
        }
        Effect::Trade(t) => {
            d.set("kind", "trade");
            d.set("range", t.range);
        }
        Effect::Release => d.set("kind", "release"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_modes_factors_are_said_for_those_who_have_them() {
        assert_eq!(
            one_lane(ChampionId::Bastion),
            "Your attacks and abilities deal 29% more damage, except to minions, and you take 23% less from champions."
        );
        for c in ChampionId::ALL {
            assert_eq!(one_lane(c).is_empty(), mftr_sim::champion::one_lane(c) == (1.0, 1.0), "{}", c.def().name);
        }
    }

    /// The HUD's word for a form is one its ability's text uses.
    #[test]
    fn bastions_form_has_the_name_his_text_gives_it() {
        let r = ChampionId::Bastion.ability(3).unwrap();
        assert!(r.blurb.contains(form_name(r.name)), "{}", r.blurb);
    }
}
