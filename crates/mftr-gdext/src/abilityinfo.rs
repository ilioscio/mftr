//! What a tooltip says about an ability (`ability_info`, `champion_about`), straight from the
//! sim's data, so tooltips can't drift from the game.

use godot::prelude::*;
use mftr_sim::ability::{Ability, Cc, DamageKind, Effect, Rider};

/// Who casts it: what ranks and totals are worked out for.
pub struct Caster {
    pub rank: u8,
    pub max_rank: u8,
    pub ranked: bool,
    pub attack_damage: f32,
    pub ability_power: f32,
    pub haste: f32,
    pub camps: u8,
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
            Cc::Pull(_) => ("pull", 0.0, 0),
            Cc::Slow { pct, duration } => ("slow", secs(duration), pct),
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
        }
        Effect::Blink(b) => {
            d.set("kind", "blink");
            d.set("range", b.range);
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
        Effect::Form(f) => {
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
            ] {
                if v > 0 {
                    d.set(name, v as i64);
                }
            }
            d.set("flying", f.flying);
        }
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
