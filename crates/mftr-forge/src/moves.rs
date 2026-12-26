//! The moveset (CR6, 20 §8): the humanoid move library. A **move** is an official champion's
//! basic attack or ability (`rook.attack`, `ember.q`): its animation clips, its effects and
//! sounds, the shape and numbers of its ability, and the weapon class it is animated with. A
//! recipe picks one move for its attack and one for each of Q W E R (`looks.moves`); the forge
//! takes the clips, effects and sounds from the move's champion pack, renamed for the slot it
//! fills, and paints the effects in the recipe's signature hue.
//!
//! The attack's move also sets the **stance**: idle, run, walk, death, recall, emotes and fidgets
//! come from its champion, so a bow is held like a bow between shots.

use mftr_pack::glb::{Animation, Model};
use mftr_pack::{Loaded, sfx, vfx};
use mftr_sim::ChampionId;

/// The slots a recipe fills: the attack, then Q W E R.
pub const SLOTS: [&str; 5] = ["attack", "q", "w", "e", "r"];

/// A recipe's moves, one per slot (`champion.slot` ids).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Moves {
    pub ids: [String; 5],
}

impl Moves {
    /// One champion's own moves, or those it plays with until it has some.
    pub fn of(champion: ChampionId) -> Moves {
        if let Some((_, ids)) = BORROWERS.iter().find(|(c, _)| *c == champion) {
            return Moves { ids: ids.map(str::to_string) };
        }
        let n = champion.def().name.to_lowercase();
        Moves { ids: SLOTS.map(|s| format!("{n}.{s}")) }
    }

    pub fn get(&self, slot: &str) -> &str {
        SLOTS.iter().position(|s| *s == slot).map_or("", |i| self.ids[i].as_str())
    }

    pub fn set(&mut self, slot: &str, id: &str) {
        if let Some(i) = SLOTS.iter().position(|s| *s == slot) {
            self.ids[i] = id.to_string();
        }
    }
}

/// Official champions without a pack of their own: the moves their recipes play with. The creator
/// has nothing of theirs to offer.
const BORROWERS: [(ChampionId, [&str; 5]); 1] =
    [(ChampionId::Kedge, ["lib.docker", "rook.q", "lib.runaway_boulder", "lib.frost_nova", "lib.meteor_call"])];

/// Whether this champion's abilities have clips of their own, for others to take.
pub fn has_own(champion: ChampionId) -> bool {
    BORROWERS.iter().all(|(c, _)| *c != champion)
}

/// A move id's champion and slot, if it names one: `ember.q` → (Ember, "q").
pub fn parse(id: &str) -> Option<(ChampionId, &'static str)> {
    let (who, slot) = id.split_once('.')?;
    let c = ChampionId::ALL.into_iter().find(|c| has_own(*c) && c.def().name.eq_ignore_ascii_case(who))?;
    let slot = SLOTS.into_iter().find(|s| *s == slot)?;
    Some((c, slot))
}

/// A way to stand, walk and strike that no official champion has (24 §3): its clips in a library pack
/// of its own (`art/library/<id>`, kind `stance`), taken as the attack `lib.<id>`. The creator doesn't
/// offer it: it carries something only its own kit has.
#[derive(Debug)]
pub struct Stance {
    pub id: &'static str,
    /// Who lends what it hasn't of its own: death, recall and emotes, effects and sounds.
    pub like: ChampionId,
}

/// Every one there is.
pub const STANCES: [Stance; 1] = [Stance { id: "docker", like: ChampionId::Rook }];

/// The stance an attack's id names, if it's one of [`STANCES`].
pub fn stance(id: &str) -> Option<&'static Stance> {
    STANCES.iter().find(|s| id.strip_prefix("lib.") == Some(s.id))
}

/// Whether a clip is for empty hands: what is carried is somewhere else just then (`Drive::bare`).
pub fn bare(clip: &str) -> bool {
    clip.ends_with(mftr_pack::animator::BARE)
}

/// The ability a move id brings: an official champion's (by its slot) or a library move's.
pub fn ability_of(id: &str) -> Option<mftr_sim::ability::Ability> {
    if let Some(m) = crate::libmoves::get(id) {
        return Some(m.ability);
    }
    let (c, from) = parse(id)?;
    let j = ["q", "w", "e", "r"].iter().position(|s| *s == from)?;
    Some(c.def().abilities[j])
}

/// A library move that shows `effect`, if there's one: what a file saved with an official move
/// plays once that champion's ability became something else (25).
fn stand_in(effect: &mftr_sim::ability::Effect, ultimate: bool) -> Option<&'static str> {
    use mftr_sim::ability::{DamageKind::Physical, Effect};
    Some(match (effect, ultimate) {
        (Effect::Line(_), true) => "lib.earthsplitter",
        (Effect::Area(_), true) => "lib.meteor_call",
        (Effect::Beam(_), true) => "lib.lance_of_light",
        (Effect::Raise(_), true) => "lib.ridgeback",
        (Effect::Form(_), true) => "lib.skyborne",
        (_, true) => return None,
        (Effect::Area(a), _) if a.range > 0.0 => "lib.storm_call",
        (Effect::Area(a), _) => {
            if a.damage.kind == Physical {
                "lib.whirlwind"
            } else {
                "lib.frost_nova"
            }
        }
        (Effect::Line(l), _) => {
            if l.damage.kind == Physical {
                "lib.knife_fan"
            } else {
                "lib.arcane_bolt"
            }
        }
        (Effect::Support(s), _) => {
            if s.range > 0.0 {
                "lib.benediction"
            } else {
                "lib.battle_cry"
            }
        }
        (Effect::Shield(_), _) => "lib.riposte",
        (Effect::Lunge(_), _) => "lib.shoulder_charge",
        (Effect::Dash(_), _) => "lib.leap_strike",
        (Effect::Blink(_), _) => "lib.shadow_step",
        (Effect::Raise(_), _) => "lib.rampart",
        (Effect::Passage(_), _) => "lib.undermine",
        (Effect::Strike(_), _) => "lib.wall_slam",
        (Effect::Mist(_), _) => "lib.creeping_fog",
        (Effect::Brace(_), _) => "lib.iron_hide",
        _ => return None,
    })
}

impl Moves {
    /// The moves of a file as they should be played today: where an official champion's ability has
    /// become another shape since (its clip a guard now, the file's ability still a heal), a library
    /// move of the file's shape stands in. Its numbers are the file's own either way.
    pub fn kept_up(&mut self, kit: &mftr_sim::champion::ChampionDef) {
        for (i, slot) in ["q", "w", "e", "r"].into_iter().enumerate() {
            let id = self.get(slot).to_string();
            if crate::libmoves::get(&id).is_some() {
                continue;
            }
            let (effect, Some(now)) = (&kit.abilities[i].effect, ability_of(&id)) else { continue };
            if std::mem::discriminant(effect) != std::mem::discriminant(&now.effect)
                && let Some(lib) = stand_in(effect, slot == "r")
            {
                self.set(slot, lib);
            }
        }
    }
}

/// What a move is for: the filters of the creator's move browser (20 §8.2), each move's main use
/// first (`uses`).
pub const USES: [&str; 6] = ["damage", "control", "movement", "protection", "summons", "ultimate"];

/// What an ability is for, out of [`USES`], its main use first: what it does in any stage, its
/// white-hot version aside. Small extras of a move that's for something else (the burst of a
/// guard) don't count as damage.
pub fn uses(a: &mftr_sim::ability::Ability, ultimate: bool) -> Vec<&'static str> {
    use mftr_sim::ability::{Cc, Damage, Effect, Rider};
    let mut out: Vec<&'static str> = Vec::new();
    let add = |out: &mut Vec<&'static str>, u: &'static str| {
        if !out.contains(&u) {
            out.push(u);
        }
    };
    let hurts = |d: &Damage| d.base > 0.0 || d.ad_ratio > 0.0 || d.ap_ratio > 0.0;
    let holds = |c: Cc| c != Cc::None;
    let stages = || std::iter::once(a.effect).chain(a.recast.steps.into_iter().flatten());
    // Bones that get up are what a move is about, whatever else it does.
    if a.has(|r| matches!(r, Rider::Wake { .. } | Rider::Doom { .. })) {
        add(&mut out, "summons");
    }
    for e in stages() {
        let (main, cc): (&[&'static str], Cc) = match &e {
            Effect::Line(l) => (if hurts(&l.damage) { &["damage"] } else { &["control"] }, l.cc),
            Effect::Area(r) => {
                let cc = if r.cc == Cc::None { r.pulses.cc } else { r.cc };
                (if hurts(&r.damage) { &["damage"] } else { &["control"] }, cc)
            }
            Effect::Beam(b) => (&["damage"], b.cc),
            Effect::Strike(s) => (if s.kick > 0.0 { &["damage", "movement"] } else { &["damage"] }, s.cc),
            Effect::Lunge(l) => (&["movement", "damage"], l.cc),
            Effect::Throw(t) => (&["damage"], t.cc),
            Effect::Strings(s) => (&["summons", "damage"], s.cc),
            Effect::Steal(_) | Effect::Claim(_) | Effect::Mirror(_) => (&["damage"], Cc::None),
            Effect::Dash(d) if d.veil.radius > 0.0 => (&["movement", "protection"], Cc::None),
            Effect::Dash(_) | Effect::Blink(_) | Effect::Trade(_) | Effect::Passage(_) => (&["movement"], Cc::None),
            Effect::Call(_) => (&["movement", "protection"], Cc::None),
            Effect::Shield(_) | Effect::Support(_) | Effect::Ride(_) | Effect::Mist(_) => (&["protection"], Cc::None),
            Effect::Guard(g) => (&["protection"], g.cc),
            Effect::Brace(b) => (&["protection"], b.cc),
            Effect::Effigy(e) => (&["summons"], e.cc),
            Effect::Raise(r) if hurts(&r.damage) => (&["control", "damage"], r.cc),
            Effect::Raise(_) => (&["control"], Cc::None),
            Effect::Form(f) if f.flying => (&["movement", "damage"], Cc::None),
            Effect::Form(_) => (&["damage"], Cc::None),
            Effect::Haul(h) => (if hurts(&h.damage) { &["control", "damage"] } else { &["control"] }, Cc::None),
            Effect::Moor(m) => (&["damage"], m.cc),
            Effect::HaulIn(_) => (&["movement"], Cc::None),
            Effect::Hold(_) | Effect::Tide(_) => (&["control"], Cc::None),
            Effect::Release | Effect::Turn(_) => (&[], Cc::None),
        };
        // A hook, a net or a stun is for holding, whatever it also deals.
        if cc.is_hard() && out.is_empty() && main[0] == "damage" {
            add(&mut out, "control");
        }
        for u in main {
            add(&mut out, u);
        }
        if holds(cc) {
            add(&mut out, "control");
        }
        if let Effect::Line(l) = &e
            && holds(l.flight.burst.cc)
        {
            add(&mut out, "control");
        }
    }
    for r in &a.riders {
        match r {
            Rider::Stealth { .. } | Rider::Mend { .. } | Rider::Bind { .. } => add(&mut out, "protection"),
            Rider::Haste { .. } => add(&mut out, "movement"),
            Rider::Soul { .. } | Rider::Thread { .. } | Rider::Knot { .. } => add(&mut out, "control"),
            _ => {}
        }
    }
    if ultimate {
        out.push("ultimate");
    }
    out
}

/// What a move that only works with another needs of the kit, if it needs anything: "puppets"
/// (something in the kit has to raise them) or "effigies" (doubles to trade places with).
pub fn needs(a: &mftr_sim::ability::Ability) -> Option<&'static str> {
    use mftr_sim::ability::Effect;
    match a.effect {
        Effect::Strings(_) => Some("puppets"),
        Effect::Trade(_) => Some("effigies"),
        _ => None,
    }
}

/// Whether a kit's abilities bring what [`needs`] names.
pub fn brings(abilities: &[mftr_sim::ability::Ability], what: &str) -> bool {
    use mftr_sim::ability::{Effect, Rider};
    abilities.iter().any(|a| match what {
        "puppets" => a.has(|r| matches!(r, Rider::Wake { .. })),
        "effigies" => a.effects().any(|(_, e)| matches!(e, Effect::Effigy(_))),
        _ => false,
    })
}

/// What a move does, in a sentence or two, for the browser: a library move's own line, else what
/// its ability says of itself, else what its shape does.
pub fn about(id: &str) -> String {
    use mftr_sim::ability::Effect;
    if let Some(m) = crate::libmoves::get(id) {
        return m.about.clone();
    }
    let Some(a) = ability_of(id) else { return String::new() };
    if !a.blurb.is_empty() {
        return a.blurb.to_string();
    }
    match a.effect {
        Effect::Lunge(_) => "Rushes the enemy nearest the cursor and lands a blow on it.",
        Effect::Dash(d) if d.veil.radius > 0.0 => "A quick dash that leaves a cloud to hide in where it lands.",
        Effect::Dash(_) => "A quick dash.",
        Effect::Blink(_) => "Gone from here, and there at once.",
        Effect::Shield(_) => "A shield that soaks up damage for a while.",
        Effect::Support(s) if s.shield > 0.0 => "Shields an ally, or yourself.",
        Effect::Support(_) => "Heals an ally, or yourself.",
        Effect::Area(r) if r.range > 0.0 => "Strikes a spot on the ground, a moment after you point at it.",
        Effect::Area(_) => "Strikes everyone close by.",
        Effect::Beam(_) => "A beam held along your aim.",
        Effect::Line(_) => "A shot straight along your aim.",
        _ => "",
    }
    .to_string()
}

/// Whether a move may go in `slot`: the attack's moves are attacks; abilities go in any of
/// Q W E R, but ultimates only in R and R only takes ultimates (their numbers are an ultimate's).
/// Library moves (`lib.*`, `libmoves`) are abilities, ultimates or not.
pub fn fits(id: &str, slot: &str) -> bool {
    if let Some(m) = crate::libmoves::get(id) {
        return slot != "attack" && SLOTS.contains(&slot) && m.ultimate == (slot == "r");
    }
    if stance(id).is_some() {
        return slot == "attack";
    }
    let Some((_, from)) = parse(id) else { return false };
    match (from, slot) {
        ("attack", "attack") => true,
        ("attack", _) | (_, "attack") => false,
        ("r", s) | (s, "r") => s == "r" && from == "r",
        _ => true,
    }
}

/// Every move, in roster order: (id, the champion's name and the ability's).
pub fn library() -> Vec<(String, String)> {
    let mut out = Vec::new();
    for c in ChampionId::ALL.into_iter().filter(|c| has_own(*c)) {
        let d = c.def();
        let n = d.name.to_lowercase();
        let kind = if d.attack.bolt_speed == 0.0 { "melee attack" } else { "ranged attack" };
        out.push((format!("{n}.attack"), format!("{}: {kind}", d.name)));
        for (i, s) in ["q", "w", "e", "r"].iter().enumerate() {
            out.push((format!("{n}.{s}"), format!("{}: {}", d.name, d.abilities[i].name)));
        }
    }
    for m in crate::libmoves::all() {
        out.push((m.id.clone(), format!("Library: {}", m.ability.name)));
    }
    out
}

/// The weapon class a champion's moves are animated with (20 §7.3), and the catalog parts that
/// carry it (none: fists, or a crossbow the catalog lacks yet; two: a blade in each hand).
pub fn weapon(champion: ChampionId) -> (&'static str, &'static [&'static str]) {
    match champion {
        ChampionId::Vesper => ("bow", &["offhand.ranger_bow"]),
        ChampionId::Rook => ("heavy", &["weapon.maul"]),
        ChampionId::Shade => ("blades", &["weapon.shadow_blade", "offhand.shadow_blade"]),
        ChampionId::Lumen => ("staff", &["weapon.lantern_staff"]),
        ChampionId::Cairn => ("staff", &["weapon.warden_staff"]),
        ChampionId::Quill | ChampionId::Marrow => ("staff", &["weapon.staff"]),
        ChampionId::Wren => ("crossbow", &[]),
        ChampionId::Troth => ("spindle", &["weapon.spindle", "offhand.distaff"]),
        _ => ("unarmed", &[]),
    }
}

/// The official champion packs, by champion (loaded with the catalog when present), the library
/// moves' sounds, and the stances' packs by their id.
pub struct Packs(pub Vec<(ChampionId, Loaded)>, pub Vec<sfx::Sound>, pub Vec<(&'static str, Loaded)>);

impl Packs {
    pub fn get(&self, c: ChampionId) -> Option<&Loaded> {
        self.0.iter().find(|(k, _)| *k == c).map(|(_, p)| p)
    }

    /// The pack of the stance that attack `id` names.
    pub fn stance(&self, id: &str) -> Option<&Loaded> {
        let s = stance(id)?;
        self.2.iter().find(|(k, _)| *k == s.id).map(|(_, p)| p)
    }
}

/// The clips a build with its own move library (CR10: a beast's) plays for an ability, by its
/// shape, best first: a bolt for skillshots, a beam, a nova for areas round the caster and a slam
/// for areas thrown out, a guard for shields, an empower for buffs and heals, a blink, a pounce
/// for lunges; dashes the dash set (`dash_start`, `dash_travel`, `dash_land`). A base without the
/// specific clip plays the general one (`howl`, `slam`), which every creature base has
/// (`rules::REQUIRED_CREATURE_BASE`).
pub fn own_clip_for(effect: &mftr_sim::ability::Effect) -> &'static [&'static str] {
    use mftr_sim::ability::Effect;
    match effect {
        Effect::Area(a) if a.range == 0.0 => &["nova", "slam"],
        Effect::Area(_) | Effect::Strike(_) | Effect::Raise(_) => &["slam"],
        Effect::Lunge(_) => &["pounce"],
        Effect::Dash(_) => &["dash"],
        Effect::Line(_) => &["bolt", "howl"],
        Effect::Beam(_) => &["beam", "howl"],
        Effect::Shield(_) => &["guard", "howl"],
        Effect::Support(_) => &["empower", "howl"],
        Effect::Blink(_) => &["blink", "howl"],
        Effect::Passage(_) | Effect::Mirror(_) | Effect::Mist(_) => &["empower", "howl"],
        Effect::Brace(_) => &["guard", "howl"],
        Effect::Guard(_) => &["guard", "howl"],
        Effect::Form(_) => &["empower", "howl"],
        Effect::Effigy(_) | Effect::Trade(_) => &["blink", "howl"],
        Effect::Strings(_) | Effect::Throw(_) => &["slam"],
        Effect::Ride(_) | Effect::Call(_) => &["empower", "howl"],
        Effect::Steal(_) => &["beam", "howl"],
        Effect::Haul(_) => &["empower", "howl"],
        Effect::Moor(_) => &["slam"],
        Effect::HaulIn(_) => &["dash"],
        Effect::Hold(_) => &["guard", "howl"],
        Effect::Tide(_) => &["nova", "slam"],
        Effect::Claim(_) | Effect::Turn(_) | Effect::Release => &["howl"],
    }
}

/// The clips of a base with its own (CR10): the stance as authored, and Q W E R from the
/// clips their moves' shapes call for, renamed for the slot. Translations scale with the body.
pub fn own_clips(
    moves: &Moves,
    base: &Loaded,
    translation_scale: f32,
) -> Result<(Vec<Animation>, Vec<mftr_pack::sidecar::Clip>), String> {
    let scaled = |a: &Animation, name: &str| {
        let mut a = a.clone();
        a.name = name.to_string();
        for c in a.channels.iter_mut().filter(|c| c.path == "translation") {
            for v in &mut c.values {
                for x in v.iter_mut() {
                    *x *= translation_scale;
                }
            }
        }
        a
    };
    let mut anims: Vec<Animation> = base.model.animations.iter().map(|a| scaled(a, &a.name)).collect();
    let mut side: Vec<mftr_pack::sidecar::Clip> = base.library.clips.iter().map(|c| sidecar_clip(c, &c.name)).collect();
    let mut take = |from: &str, to: &str| -> Result<(), String> {
        let a =
            base.model.animations.iter().find(|a| a.name == from).ok_or(format!("the base has no `{from}` clip"))?;
        anims.push(scaled(a, to));
        if let Some(c) = base.library.clip(from).map(|i| &base.library.clips[i]) {
            side.push(sidecar_clip(c, to));
        }
        Ok(())
    };
    for slot in ["q", "w", "e", "r"] {
        let id = moves.get(slot);
        let ability = ability_of(id).ok_or(format!("`{id}` isn't a move"))?;
        for (v, effect) in ability.effects() {
            let wanted = own_clip_for(&effect);
            let ends = crate::libmoves::ends(v, &effect);
            if wanted == ["dash"] {
                for (part, end) in ["start", "travel", "land"].iter().zip(ends) {
                    take(&format!("dash_{part}"), &format!("{slot}{end}"))?;
                }
            } else {
                let has = |n: &str| base.model.animations.iter().any(|a| a.name == n);
                let clip = wanted.iter().find(|n| has(n)).unwrap_or(&wanted[wanted.len() - 1]);
                take(clip, &format!("{slot}{}", ends[0]))?;
            }
        }
    }
    Ok((anims, side))
}

fn is_ability_clip(name: &str) -> bool {
    ["q", "w", "e", "r"].iter().any(|s| of_slot(name, s).is_some())
}

/// What follows `slot` in the name of one of its clips or actions: its later stage (`2`–`4`,
/// `variant::action`), a dash's part (`_start`), both, or nothing.
fn of_slot<'a>(name: &'a str, slot: &str) -> Option<&'a str> {
    let rest = name.strip_prefix(slot)?;
    let part = rest.strip_prefix(['2', '3', '4']).unwrap_or(rest);
    (part.is_empty() || part.starts_with('_')).then_some(rest)
}

/// Whether clip `name` is one a look at the move on `slot` needs: the idle it stands in, and the
/// slot's own.
pub fn shows(slot: &str, name: &str) -> bool {
    name == "idle" || if slot == "attack" { name.starts_with("attack") } else { of_slot(name, slot).is_some() }
}

/// The clip names (and their sidecar entries) that `moves` gives the model: the stance from the
/// attack's champion, each ability slot from its move's champion. Returns the animations and the
/// sidecar clips, renamed.
pub fn clips(
    moves: &Moves,
    packs: &Packs,
    library: &Loaded,
    model: &Model,
    translation_scale: f32,
) -> Result<(Vec<Animation>, Vec<mftr_pack::sidecar::Clip>), String> {
    let mut anims = Vec::new();
    let mut side = Vec::new();
    let mut take = |pack: &Loaded, from_name: &str, to_name: &str| {
        if let Some(a) = pack.model.animations.iter().find(|a| a.name == from_name) {
            anims.push(crate::Retarget::new(&pack.model, model).clip(a, to_name, translation_scale));
            if let Some(c) = pack.library.clip(from_name).map(|i| &pack.library.clips[i]) {
                side.push(sidecar_clip(c, to_name));
            }
        }
    };
    let attack = moves.get("attack");
    let own = stance(attack);
    let who = own.map(|s| s.like).or_else(|| parse(attack).map(|(c, _)| c));
    let who = who.ok_or(format!("`{attack}` isn't an attack move"))?;
    if own.is_some() {
        let pack = packs.stance(attack).ok_or(format!("`{attack}`'s pack isn't in the catalog, or has errors"))?;
        for a in &pack.model.animations {
            take(pack, &a.name, &a.name);
        }
    }
    let stance_pack = packs.get(who).ok_or(format!("{}'s pack isn't in the catalog, or has errors", who.def().name))?;
    for a in &stance_pack.model.animations {
        // Whoever has a stance of their own stands, walks and strikes in nobody else's.
        let theirs = ["idle", "walk", "run", "attack"].iter().any(|f| a.name.starts_with(f));
        if !is_ability_clip(&a.name) && !(own.is_some() && theirs) {
            take(stance_pack, &a.name, &a.name);
        }
    }
    for slot in ["q", "w", "e", "r"] {
        let id = moves.get(slot);
        if !fits(id, slot) {
            return Err(format!("`{id}` can't go on {}", slot.to_uppercase()));
        }
        if let Some(m) = crate::libmoves::get(id) {
            let has = |n: &str| library.model.animations.iter().any(|a| a.name == n);
            for (from, end) in m.clips(has) {
                if !has(&from) {
                    return Err(format!("the library has no `{from}` clip for `{id}`"));
                }
                take(library, &from, &format!("{slot}{end}"));
            }
            continue;
        }
        let (c, from) = parse(id).ok_or(format!("`{id}` isn't a move"))?;
        let pack = packs.get(c).ok_or(format!("{}'s pack isn't in the catalog, or has errors", c.def().name))?;
        for a in &pack.model.animations {
            if let Some(rest) = of_slot(&a.name, from) {
                take(pack, &a.name.clone(), &format!("{slot}{rest}"));
            }
        }
    }
    Ok((anims, side))
}

fn sidecar_clip(c: &mftr_pack::pose::Clip, name: &str) -> mftr_pack::sidecar::Clip {
    mftr_pack::sidecar::Clip {
        name: name.to_string(),
        frames: (c.length * 30.0).round() as u32,
        looping: c.looping,
        layer: match c.layer {
            mftr_pack::pose::Layer::Full => "full",
            mftr_pack::pose::Layer::Upper => "upper",
            mftr_pack::pose::Layer::Additive => "additive",
        }
        .to_string(),
        stride_speed: c.stride_speed,
        markers: c
            .markers
            .iter()
            .map(|(n, t)| mftr_pack::sidecar::Marker { name: n.clone(), frame: (t * 30.0).round() as u32 })
            .collect(),
    }
}

/// Rename an event's action: `q.release` from `w` → `w.release`.
fn rename(event: &str, from: &str, to: &str) -> Option<String> {
    let (action, phase) = event.split_once('.')?;
    if from == "attack" || to == "attack" {
        return (action == from).then(|| format!("{to}.{phase}"));
    }
    of_slot(action, from).map(|stage| format!("{to}{stage}.{phase}"))
}

/// A color in the signature hue: colored ramps (not whites, greys or blacks) turn to `hue`,
/// keeping their saturation and brightness.
fn rehue(c: (f32, f32, f32), hue: u16) -> (f32, f32, f32) {
    let (r, g, b) = c;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let s = if max > 0.0 { (max - min) / max } else { 0.0 };
    if s < 0.2 {
        return c;
    }
    let h = hue as f32 % 360.0;
    let k = |n: f32| {
        let k = (n + h / 60.0) % 6.0;
        max - max * s * k.min(4.0 - k).clamp(0.0, 1.0)
    };
    (k(5.0), k(3.0), k(1.0))
}

/// The official move `id` borrows from where it has nothing of its own: itself, if it is one.
pub fn official(id: &str) -> String {
    match (stance(id), crate::libmoves::get(id)) {
        (Some(s), _) => format!("{}.attack", s.like.def().name.to_lowercase()),
        (_, Some(m)) => m.sounds_like.clone(),
        _ => id.to_string(),
    }
}

/// The effects the moves bring, renamed for their slots, in the signature hue.
pub fn effects(moves: &Moves, packs: &Packs, hue: u16) -> vfx::VfxFile {
    let mut out = Vec::new();
    for slot in SLOTS {
        // A stance's own effects, in their own colors; without any, those of the one it's like.
        let own = packs.stance(moves.get(slot)).and_then(|p| p.vfx.as_ref());
        out.extend(own.into_iter().flat_map(|f| f.effects.iter().cloned()));
        if let Some(m) = crate::libmoves::get(moves.get(slot)) {
            for e in &m.effects {
                let mut e = e.clone();
                e.event = format!("{slot}{}", e.event);
                e.ramp = e.ramp.iter().map(|c| rehue(*c, hue)).collect();
                out.push(e);
            }
            continue;
        }
        if own.is_some() {
            continue;
        }
        let Some((c, from)) = parse(&official(moves.get(slot))) else { continue };
        let Some(file) = packs.get(c).and_then(|p| p.vfx.as_ref()) else { continue };
        for e in &file.effects {
            let event = if slot == "attack" && (e.event.starts_with("*.") || e.event.starts_with("passive.")) {
                Some(e.event.clone())
            } else {
                rename(&e.event, from, slot)
            };
            if let Some(event) = event {
                let mut e = e.clone();
                e.event = event;
                e.ramp = e.ramp.iter().map(|c| rehue(*c, hue)).collect();
                out.push(e);
            }
        }
    }
    vfx::VfxFile { effects: out }
}

/// A bank sound of library move `id` (`<id>.<phase>`, a later stage's `<id>2.<phase>`), on `slot`.
fn of_move(s: &sfx::Sound, id: &str, slot: &str) -> Option<sfx::Sound> {
    let phase = |e: &String| {
        let rest = e.strip_prefix(id.trim_start_matches("lib."))?;
        matches!(rest.split_once('.')?.0, "" | "2" | "3" | "4").then(|| format!("{slot}{rest}"))
    };
    let events: Vec<String> = s.spec.events.iter().filter_map(phase).collect();
    (!events.is_empty()).then(|| {
        let mut s = s.clone();
        s.spec.events = events;
        s
    })
}

/// The sounds the moves bring, their events renamed for their slots; the stance's unit sounds
/// (footsteps, death, recall, emotes) and its passive's too.
pub fn sounds(moves: &Moves, packs: &Packs) -> Vec<sfx::Sound> {
    let mut out = Vec::new();
    for slot in SLOTS {
        // A library move's own sounds (26 §4); without any, it sounds like the official move it
        // names. The stance's unit sounds come only with an official attack.
        if let Some(m) = crate::libmoves::get(moves.get(slot)) {
            let own: Vec<_> = packs.1.iter().filter_map(|s| of_move(s, &m.id, slot)).collect();
            if !own.is_empty() {
                out.extend(own);
                continue;
            }
        }
        let Some((c, from)) = parse(&official(moves.get(slot))) else { continue };
        let Some(pack) = packs.get(c) else { continue };
        for s in &pack.sounds {
            let mut events: Vec<String> = s.spec.events.iter().filter_map(|e| rename(e, from, slot)).collect();
            if slot == "attack" {
                let whose = ["unit.", "cc.", "passive."]; // no slot's own: they come with the stance
                events.extend(s.spec.events.iter().filter(|e| whose.iter().any(|w| e.starts_with(w))).cloned());
            }
            if !events.is_empty() {
                let mut s = s.clone();
                s.spec.events = events;
                out.push(s);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn move_ids_and_slots() {
        assert_eq!(parse("ember.q"), Some((ChampionId::Ember, "q")));
        assert_eq!(parse("ember.z"), None);
        assert!(fits("ember.q", "w"));
        assert!(!fits("ember.r", "q"));
        assert!(!fits("ember.q", "r"));
        assert!(fits("rook.r", "r"));
        assert!(!fits("rook.attack", "q"));
        assert_eq!(library().len(), (ChampionId::ALL.len() - BORROWERS.len()) * 5 + crate::libmoves::all().len());
        assert!(fits("lib.whirlwind", "q") && !fits("lib.whirlwind", "r") && !fits("lib.whirlwind", "attack"));
        assert!(fits("lib.meteor_call", "r") && !fits("lib.meteor_call", "w"));
        assert!(fits("lib.docker", "attack") && !fits("lib.docker", "q") && !fits("lib.dock", "attack"));
        assert_eq!(official("lib.docker"), "rook.attack");
        assert_eq!(rename("q.release", "q", "w").as_deref(), Some("w.release"));
        assert_eq!(rename("w.release", "q", "w"), None);
        assert_eq!(rename("q3.fire", "q", "e").as_deref(), Some("e3.fire"));
        assert!(is_ability_clip("q2") && is_ability_clip("e2_land") && !is_ability_clip("recall"));
        let red = rehue((0.2, 0.9, 0.8), 0);
        assert!(red.0 > red.1 && red.0 > red.2, "{red:?}");
        assert_eq!(rehue((1.0, 1.0, 1.0), 120), (1.0, 1.0, 1.0));
    }

    /// Champions made before the redesign (25) keep their abilities and play clips that fit them.
    #[test]
    fn old_champions_play_moves_of_their_own_shape() {
        let read = |name: &str| {
            let path = format!("{}/../../art/champions/examples/{name}.champion.ron", env!("CARGO_MANIFEST_DIR"));
            crate::recipe::Recipe::from_text(&std::fs::read_to_string(path).unwrap()).unwrap()
        };
        let grumble = read("grumble");
        for (i, slot) in ["q", "w", "e"].into_iter().enumerate() {
            let shown = ability_of(grumble.moves().get(slot)).unwrap().effect;
            assert_eq!(
                std::mem::discriminant(&shown),
                std::mem::discriminant(&grumble.kit.abilities[i].effect),
                "{slot}: {}",
                grumble.moves().get(slot)
            );
        }
        for name in ["gearback", "hollow_warden", "stormwarden", "thornmaw", "venomcoil"] {
            println!("{name}: {:?}", read(name).moves().ids);
        }
    }

    /// Kedge has the kit the sim's tests are about, and plays with the moves `Moves::of` says.
    #[test]
    fn kedge_has_her_kit_and_her_borrowed_moves() {
        let kit = |path: &str| {
            let path = format!("{}/../../{path}", env!("CARGO_MANIFEST_DIR"));
            mftr_sim::data::read_champion_and_looks(&std::fs::read_to_string(path).unwrap()).unwrap().0
        };
        assert_eq!(kit("crates/mftr-sim/champions/kedge.ron"), kit("crates/mftr-sim/tests/kedge.ron"));
        let art = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../art");
        let r = crate::recipe::Recipe::from_text(&crate::official_recipe(&art, "Kedge").unwrap()).unwrap();
        assert_eq!(r.moves(), Moves::of(ChampionId::Kedge));
        assert!(parse("kedge.q").is_none() && parse("troth.q").is_some());
    }

    /// Every ability in the library can be found by what it's for, and says what it does.
    #[test]
    fn every_move_has_a_use_and_a_line() {
        let mut found = std::collections::HashMap::new();
        for (id, label) in library() {
            let Some(a) = ability_of(&id) else {
                assert!(fits(&id, "attack"), "{id}");
                continue;
            };
            let u = uses(&a, fits(&id, "r"));
            println!("{label}: {u:?}");
            assert!(u.iter().any(|u| *u != "ultimate"), "{id} is for nothing");
            assert!(u.iter().all(|u| USES.contains(u)), "{id}: {u:?}");
            assert_eq!(u.contains(&"ultimate"), fits(&id, "r"), "{id}");
            assert!(!about(&id).is_empty(), "{id} says nothing");
            for u in u {
                *found.entry(u).or_insert(0) += 1;
            }
        }
        for u in USES {
            assert!(found.get(u).is_some_and(|n| *n >= 3), "{u}: {found:?}");
        }
        println!("{found:?}");
    }
}
