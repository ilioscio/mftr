//! The builds the shop recommends (18 §9.1). They are the bots' own: a play style is a persona
//! (17 §14), its build that persona's path for the champion against the enemy's damage, and
//! the situational items are what the champion's other personas build, each with the reason to
//! take it, read from what the item does. New items and champions need nothing here.

use crate::builds;
use crate::kit::Role;
use crate::persona::Kind;
use crate::shop;
use mftr_sim::ChampionId;
use mftr_sim::items::{self, *};

/// The styles the shop offers, the balanced one first, in a player's words.
pub const STYLES: [(Kind, &str, &str); 6] = [
    (Kind::Steady, "Balanced", "The all-round build"),
    (Kind::Carry, "Damage", "As much damage as this champion can reach"),
    (Kind::Daredevil, "Aggressive", "Get in, stay in, keep fighting"),
    (Kind::Guardian, "Team", "Protect allies and weaken enemies for them"),
    (Kind::Cautious, "Safe", "Survive first, win later"),
    (Kind::Trickster, "Mobile", "Burst and speed from odd angles"),
];

/// How many legendaries make the core; the path's others finish the build.
const CORE: usize = 3;
/// Situational items shown.
const SITUATIONAL: usize = 6;

pub struct Guide {
    /// Openers with who they're for; the first is the style's own.
    pub starters: Vec<(u8, &'static str)>,
    /// The boots upgrade and the first three legendaries, in the order to finish them.
    pub core: Vec<u8>,
    /// The rest of the build, in order.
    pub finish: Vec<u8>,
    /// Swaps, each with when to take it.
    pub situational: Vec<(u8, &'static str)>,
}

fn tier(id: u8) -> Option<Tier> {
    items::item(id).map(|i| i.tier)
}

/// A build's milestones: its legendaries and its boots upgrade, in order.
fn milestones(path: &[u8]) -> Vec<u8> {
    let done = |id: &u8| tier(*id) == Some(Tier::Legendary) || (tier(*id) == Some(Tier::Boots) && *id != BOOTS);
    path.iter().copied().filter(done).collect()
}

/// `c`'s guide as `kind` plays it. `physical`: the enemy's physical share of damage
/// (`shop::physical_share`; 0.5 when unknown). `role`: Classic's, when known.
pub fn guide(c: ChampionId, kind: Kind, physical: f32, role: Option<Role>) -> Guide {
    let path = shop::path(c, physical, role, kind);
    let build = milestones(&path);
    let nth = build.iter().enumerate().filter(|(_, id)| tier(**id) == Some(Tier::Legendary)).nth(CORE - 1);
    let cut = nth.map_or(build.len(), |(i, _)| i + 1);
    let (core, finish) = build.split_at(cut);

    let mut starters: Vec<(u8, &'static str)> = Vec::new();
    let mut open = |id: u8, why: &'static str| {
        if !starters.iter().any(|(s, _)| *s == id) {
            starters.push((id, why));
        }
    };
    if let Some(first) = path.first() {
        open(*first, "Your opener");
    }
    open(PILGRIMS_LEDGER, "If you support");
    open(builds::hatchling(c, kind), "If you jungle");
    open(REFILLABLE_FLASK, "To stay in lane");

    // What the other styles build here, against either kind of damage, nearest the enemy's first.
    let mut pool: Vec<u8> = Vec::new();
    for p in [physical, 0.8, 0.2] {
        for (k, ..) in STYLES {
            for id in milestones(&shop::path(c, p, role, k)) {
                if !build.contains(&id) && !pool.contains(&id) {
                    pool.push(id);
                }
            }
        }
    }
    // Boots that answer the damage you meet are always worth knowing.
    pool.extend(
        [IRONSHOD_BOOTS, STALWART_SABATONS]
            .iter()
            .filter(|id| !build.contains(id) && !pool.contains(id))
            .collect::<Vec<_>>(),
    );
    // One item for each reason first, then more of the same.
    let mut situational: Vec<(u8, &'static str)> = Vec::new();
    let reasons: Vec<(u8, &'static str)> = pool.iter().map(|id| (*id, when(*id))).collect();
    for (id, why) in &reasons {
        if !situational.iter().any(|(_, w)| w == why) {
            situational.push((*id, why));
        }
    }
    for r in &reasons {
        if !situational.contains(r) {
            situational.push(*r);
        }
    }
    situational.truncate(SITUATIONAL);
    Guide { starters, core: core.to_vec(), finish: finish.to_vec(), situational }
}

/// When to take `id`, read from what it does.
pub fn when(id: u8) -> &'static str {
    let Some(it) = items::item(id) else { return "" };
    let b = &it.bonus;
    let has = |f: &dyn Fn(&Passive) -> bool| it.passives.iter().any(f);
    if has(&|p| matches!(p, Passive::Wounds { .. } | Passive::Thorns { .. })) {
        "Against healing"
    } else if has(&|p| matches!(p, Passive::CritCut(_))) {
        "Against crits"
    } else if has(&|p| matches!(p, Passive::Topple { .. } | Passive::Sunder { .. })) || b.armor_pen > 0.0 {
        "Against tanks"
    } else if b.magic_pen_pct > 0.0 {
        "Against magic resist"
    } else if matches!(it.active, Active::Encase { .. }) {
        "Against divers"
    } else if has(&|p| matches!(p, Passive::Rally { .. })) {
        "Against burst"
    } else if b.tenacity > 0.0 {
        "Against stuns, magic"
    } else if matches!(it.active, Active::Embrace { .. } | Active::Absolve { .. }) {
        "To protect your team"
    } else if b.armor > 0.0 && b.magic_resist > 0.0 {
        "Against both kinds"
    } else if b.armor > 0.0 {
        "Against physical"
    } else if b.magic_resist > 0.0 {
        "Against magic"
    } else if matches!(it.active, Active::Plunge { .. } | Active::Surge { .. } | Active::Fleet { .. }) {
        "To reach or escape"
    } else if b.life_steal > 0.0 || matches!(it.active, Active::Bloodletting { .. }) {
        "To outlast fights"
    } else if has(&|p| matches!(p, Passive::Cleave { .. } | Passive::Fanfire { .. })) {
        "Against groups"
    } else if has(&|p| matches!(p, Passive::Searing { .. })) {
        "Against high health"
    } else if it.tier == Tier::Boots {
        if b.magic_pen > 0.0 {
            "For more magic damage"
        } else if b.attack_speed > 0.0 {
            "For faster attacks"
        } else if b.ability_haste > 0.0 {
            "For more casts"
        } else {
            "To move faster"
        }
    } else if b.health >= 500.0 {
        "To take more hits"
    } else if has(&|p| matches!(p, Passive::Ambush { .. })) {
        "To burst one target"
    } else {
        "For more damage"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every champion and style has a whole guide, and it is what that persona's bots build.
    #[test]
    fn the_shop_recommends_what_the_bots_build() {
        for c in ChampionId::ALL {
            for (kind, ..) in STYLES {
                for physical in [0.2, 0.5, 0.8] {
                    let g = guide(c, kind, physical, None);
                    let path = shop::path(c, physical, None, kind);
                    assert_eq!(g.starters[0].0, path[0], "{c:?} {kind:?}");
                    let whole: Vec<u8> = g.core.iter().chain(&g.finish).copied().collect();
                    assert_eq!(whole, milestones(&path), "{c:?} {kind:?}");
                    let n = |t| g.core.iter().filter(|id| tier(**id) == Some(t)).count();
                    assert_eq!((n(Tier::Legendary), n(Tier::Boots)), (CORE, 1), "{c:?} {kind:?}");
                    assert!(g.situational.len() >= 3, "{c:?} {kind:?}: {}", g.situational.len());
                    for (id, why) in &g.situational {
                        assert!(!whole.contains(id) && !why.is_empty(), "{c:?} {kind:?}: {id}");
                    }
                }
            }
        }
        assert_eq!(STYLES.len(), Kind::ALL.len());
    }

    #[test]
    fn reasons_come_from_what_items_do() {
        assert_eq!(when(BLIGHTCALLER_TOME), "Against healing");
        assert_eq!(when(TITANBANE_BOW), "Against tanks");
        assert_eq!(when(AMBER_RELIQUARY), "Against divers");
        assert_eq!(when(STONEWALL_AEGIS), "Against crits");
        assert_eq!(when(IRONSHOD_BOOTS), "Against physical");
    }
}
