//! The rig standard, the clip catalogue and the caps (10 §2, §5, §7, §9), as data.
//! `tools/blender/mftr_blender` mirrors these names; this is the authoritative copy.

use mftr_sim::MinionKind;
use mftr_sim::ability::Effect;
use mftr_sim::champion::ChampionDef;
use mftr_sim::jungle::MonsterKind;

pub const FPS: u32 = 30;

// Caps (10 §2, §7.2, §9).
/// Doubled by D59 (14): room for silhouette detail, sculpted hands and heads. The top raised by
/// D76 (21 §5): the authored head (~2,500 triangles) for the face rig.
pub const TRIANGLES_TARGET: (usize, usize) = (5000, 10_000);
/// Lane minions (A5): many on screen at once, so lighter. ×1.5 by D60 (15 §2).
pub const MINION_TRIANGLES_TARGET: (usize, usize) = (900, 3900);
/// Jungle monsters (16): a camp's few on screen at once; the buff monsters at the top.
pub const MONSTER_TRIANGLES_TARGET: (usize, usize) = (1200, 7000);
pub const TRIANGLES_MAX: usize = 14_000;
/// Map props (structures, trees, rocks): static, one `root` bone, no clips. A structure is the
/// most detailed thing on screen, so its cap is higher; scenery is drawn many times over. ×1.5
/// by D60 (15 §2).
pub const PROP_TRIANGLES_TARGET: (usize, usize) = (20, 12_000);
pub const PROP_TRIANGLES_MAX: usize = 18_000;
/// A prop's bones: `root`, plus up to this many `part_<name>` bones for pieces that move.
pub const PROP_PARTS_MAX: usize = 8;
/// Bones a rig aims for, the face's and the body's sculpt bones aside (21 §1.3, §9.1: a creator
/// base carries 24 of each, which no clip keys).
pub const BONES_TARGET: usize = 64;
/// Every bone, sculpt bones included: the biped's 34, 32 extras, 24 face and 24 body bones fit.
pub const BONES_MAX: usize = 120;
pub const INFLUENCES_TARGET: usize = 2;
/// `accent` is the team color; `accent_glow` is the team color, glowing (A5: minions' eyes and
/// orbs). Neither counts toward the four other slots.
pub const MATERIAL_SLOTS: &[&str] = &["skin", "cloth", "metal", "emissive", "accent", "accent_glow"];
pub const MAX_NON_ACCENT_SLOTS: usize = 4;
/// Mesh + animations (400 KB + 600 KB, 10 §9).
pub const MODEL_BYTES_BUDGET: usize = 1000 * 1024;
/// A champion creator base (CR2): its mesh and every slider's two morph targets, shared by every
/// champion of its build and gender (20 §11.4). Raised from 2 MB for the paint UVs (CR5b), whose
/// seams split vertices and with them every morph target's deltas; then to 4 MB for the sculpted
/// creator heads (their faces in the skull, 36 sides); then to 7 MiB for the wardrobe catalog,
/// every item fitted to each base (22 §7), at the cap. A slider whose ends mirror each other
/// ships one signed target (`<id>~`), which keeps the face editor's 28 sliders inside it. Bases
/// ship with the game and never cross the network (customs send recipes, 20 §11.2).
pub const BASE_BYTES_BUDGET: usize = 7 * 1024 * 1024;
/// The clips a creature base brings (CR10): its stance and the clips Q W E R are taken from by
/// their moves' shapes (`mftr_forge::moves::own_clip_for`).
pub const REQUIRED_CREATURE_BASE: &[&str] =
    &["idle", "run", "attack_1", "death", "howl", "slam", "pounce", "dash_start", "dash_travel", "dash_land"];
/// The move clips a creature base may add, one per shape, each in the build's own way (a
/// serpent spits its bolt, a machine fires it): without one, the shape plays `howl` or `slam`.
pub const CREATURE_MOVE_CLIPS: &[&str] = &["bolt", "beam", "nova", "guard", "empower", "blink"];
pub const MAX_CLIP_FRAMES: u32 = 12 * FPS;
/// Root motion tolerance (10 §8.4): clips play in place, the sim moves the unit.
pub const ROOT_XZ_TOLERANCE_M: f32 = 0.01;
/// Seamless loops: first and last pose within these.
pub const LOOP_ROT_TOLERANCE_DEG: f32 = 1.0;
pub const LOOP_POS_TOLERANCE_M: f32 = 0.01;
/// Ground contact of the rest pose.
pub const GROUND_TOLERANCE_M: f32 = 0.03;

/// `biped` v1 (10 §7.2): deforming bones, then the rest. Jaw, fingers-as-mittens included.
pub const BIPED_DEFORM: &[&str] = &[
    "pelvis",
    "spine_01",
    "spine_02",
    "chest",
    "neck",
    "head",
    "clavicle_l",
    "upperarm_l",
    "forearm_l",
    "hand_l",
    "fingers_l",
    "thumb_l",
    "clavicle_r",
    "upperarm_r",
    "forearm_r",
    "hand_r",
    "fingers_r",
    "thumb_r",
    "thigh_l",
    "calf_l",
    "foot_l",
    "toe_l",
    "thigh_r",
    "calf_r",
    "foot_r",
    "toe_r",
];
pub const BIPED_OTHER: &[&str] = &["root", "prop_l", "prop_r"];
pub const SOCKETS: &[&str] =
    &["socket_projectile", "socket_weapon_tip", "socket_cast", "socket_chest", "socket_overhead"];
pub const BIPED_OPTIONAL: &[&str] = &[
    "jaw",
    "smear",
    // Finger joints (22 §4.7): the creator bases' hands close on what they hold.
    "fingers_02_l",
    "fingers_03_l",
    "thumb_02_l",
    "fingers_02_r",
    "fingers_03_r",
    "thumb_02_r",
];

/// Every name a `biped` skeleton may use: the standard bones, `extra_<chain>_<n>` chains.
pub fn biped_bone_allowed(name: &str) -> bool {
    BIPED_DEFORM.contains(&name)
        || BIPED_OTHER.contains(&name)
        || SOCKETS.contains(&name)
        || BIPED_OPTIONAL.contains(&name)
        || crate::face::is_face_bone(name)
        || crate::face::is_life_bone(name)
        || crate::body::is_body_bone(name)
        || is_extra_bone(name)
}

fn is_extra_bone(name: &str) -> bool {
    let Some(rest) = name.strip_prefix("extra_") else { return false };
    let Some((chain, n)) = rest.rsplit_once('_') else { return false };
    !chain.is_empty()
        && chain.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        && !n.is_empty()
        && n.bytes().all(|b| b.is_ascii_digit())
}

/// Extra bones a rig may have (capes, hair, tails: 22 §4.5 raised it from 16, for a coat, a
/// skirt and hair together).
pub const EXTRA_BONES_MAX: usize = 32;
/// A creator base carries every catalog part's spring-bone chains (22 §4.5, BW6); the forge keeps
/// the worn parts' only, within `EXTRA_BONES_MAX`. They don't count toward `BONES_MAX` there.
/// It grows with the catalog and costs a match nothing. (Past 256 joints Blender writes a mesh's
/// joints in two bytes where it must, as on the heavy masculine body; `glb` reads both.)
pub const BASE_EXTRA_BONES_MAX: usize = 192;

/// 10 §5: every champion ships these; abilities add `kit_clips`.
pub const REQUIRED_CHAMPION: &[&str] = &[
    "idle",
    "idle_fidget_1",
    "idle_fidget_2",
    "idle_ready",
    "run",
    "run_fast",
    "walk",
    "attack_1",
    "attack_2",
    "cast_utility",
    "recall",
    "death",
    "respawn",
    "select",
    "cc_stunned",
    "cc_rooted",
    "cc_airborne",
    "cc_knockback",
    "cc_suppressed",
    "cc_sleep",
    "cc_forced_move",
    "emote_taunt",
    "emote_joke",
    "emote_laugh",
    "emote_dance",
];
/// 10 §7.3: the shared library.
pub const SHARED_LIBRARY: &[&str] = &[
    "walk",
    "cast_utility",
    "attack_melee_alt",
    "cc_stunned",
    "cc_rooted",
    "cc_airborne",
    "cc_knockback",
    "cc_suppressed",
    "cc_sleep",
    "cc_forced_move",
];
/// 24 §3: a stance of its own in the shared library, with what it adds for empty hands (`_bare`).
pub const REQUIRED_STANCE: &[&str] = &["idle", "idle_ready", "walk", "run", "run_fast", "attack_1", "attack_2"];
/// A5: every lane minion pack (`art/minions/<kind>`) ships these.
pub const REQUIRED_MINION: &[&str] = &["idle", "run", "attack_1", "death", "flinch"];
pub const MINION_IDS: &[&str] = &["melee", "caster", "siege", "super"];

/// The sim's minion kind a minion pack is for.
pub fn minion_kind(id: &str) -> Option<MinionKind> {
    match id {
        "melee" => Some(MinionKind::Melee),
        "caster" => Some(MinionKind::Caster),
        "siege" => Some(MinionKind::Siege),
        "super" => Some(MinionKind::Super),
        _ => None,
    }
}

/// A minion's attack fire time in frames (its windup, 10 §4.3).
pub fn minion_fire_frame(kind: MinionKind) -> f32 {
    mftr_sim::lane::minion_attack(kind).windup().0 as f32 * FPS as f32 / 1920.0
}

/// Shopkeepers (19, D67): client-only characters at each base's stall. They never move, fight or
/// die; they perform: a looping idle, three fidgets and five reactions.
pub const REQUIRED_SHOPKEEPER: &[&str] =
    &["idle", "idle_fidget_1", "idle_fidget_2", "idle_fidget_3", "greet", "purchase", "farewell", "victory", "defeat"];
pub const SHOPKEEPER_IDS: &[&str] = &["goldwick", "rosette", "slink", "folio"];
/// A keeper is one per base, on screen beside the fountain: the minions' cap plus 15% (19 §2).
pub const SHOPKEEPER_TRIANGLES_TARGET: (usize, usize) = (3000, 4500);
pub const SHOPKEEPER_TRIANGLES_MAX: usize = 4500;

/// Jungle monsters (16): every pack (`art/monsters/<key>`) ships these. Camps spend most of a
/// match waiting, so an idle fidget is required.
pub const REQUIRED_MONSTER: &[&str] = &["idle", "idle_fidget_1", "run", "attack_1", "death", "flinch"];

/// The sim's monster a monster pack is for (its id is the monster's key).
pub fn monster_kind(id: &str) -> Option<MonsterKind> {
    MonsterKind::by_key(id)
}

/// A monster's attack fire time in frames (its windup, 10 §4.3).
pub fn monster_fire_frame(kind: MonsterKind) -> f32 {
    kind.def().attack.windup().0 as f32 * FPS as f32 / 1920.0
}

/// The `creature` archetype (16 §3): a free skeleton for beasts (four legs, wings, many legs),
/// made of these. Names are lowercase snake case, paired bones end in `_l` / `_r`.
pub const CREATURE_REQUIRED: &[&str] = &["root", "head", "socket_chest", "socket_overhead"];

pub fn creature_bone_allowed(name: &str) -> bool {
    !name.is_empty()
        && name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        && name.as_bytes()[0].is_ascii_lowercase()
}

/// Fallbacks the library also carries (A3): champions without their own play these.
pub const LIBRARY_FALLBACKS: &[&str] = &["idle", "run", "death"];
pub const LOCOMOTION: &[&str] = &["walk", "run", "run_fast"];
pub const LAYERS: &[&str] = &["full", "upper", "additive"];
const SLOTS: [&str; 4] = ["q", "w", "e", "r"];

/// Clips an ability kit needs (10 §5.3), derived from the sim's effect kinds.
pub fn kit_clips(def: &ChampionDef) -> Vec<String> {
    let mut out = Vec::new();
    for (slot, ability) in SLOTS.iter().zip(def.abilities.iter()) {
        match ability.effect {
            Effect::Dash(_) | Effect::Lunge(_) => {
                for part in ["start", "travel", "land"] {
                    out.push(format!("{slot}_{part}"));
                }
            }
            _ => out.push(slot.to_string()),
        }
    }
    if def.attack.bolt_speed > 0.0 {
        // Ranged champions need a melee strike for Close Quarters (D46).
        out.push("attack_melee_alt".into());
    }
    out
}

/// The sim's fire time for a clip, in frames at the champion's reference timing (10 §4.3).
pub fn expected_fire_frame(def: &ChampionDef, clip: &str) -> Option<f32> {
    let subticks_to_frames = |d: u64| d as f32 * FPS as f32 / 1920.0;
    if matches!(clip, "attack_1" | "attack_2" | "attack_3" | "attack_4" | "attack_crit") {
        return Some(subticks_to_frames(def.attack.windup().0));
    }
    // A recast's stages have clips of their own (`q2`, 25).
    let (slot, variant) = mftr_sim::ability::variant::of_action(clip).filter(|(s, _)| *s < 4)?;
    let effect = def.abilities[slot as usize].effects().find(|(v, _)| *v == variant)?.1;
    effect.windup().map(|w| subticks_to_frames(w.0))
}

/// Markers a clip must carry, from its name (10 §4.5).
pub fn required_markers(clip: &str, looping: bool) -> Vec<&'static str> {
    let mut out = Vec::new();
    let is_slot = |n: &str| mftr_sim::ability::variant::of_action(n).is_some_and(|(s, _)| s < 4);
    let base = clip.split('_').next().unwrap_or(clip);
    let fires = clip.starts_with("attack")
        || clip == "cast_utility"
        || ["howl", "slam", "pounce", "dash_start"].contains(&clip)
        || CREATURE_MOVE_CLIPS.contains(&clip)
        || (clip.starts_with("move_") && !clip.ends_with("_travel") && !clip.ends_with("_land"))
        || is_slot(clip)
        || (is_slot(base) && (clip.ends_with("_start") || clip[2..].bytes().all(|b| b.is_ascii_digit())));
    if fires {
        out.push("fire");
    }
    if !looping {
        out.push("end");
    }
    if LOCOMOTION.contains(&clip) {
        out.extend(["foot_l", "foot_r"]);
    }
    if clip == "cc_airborne" || clip == "recall" {
        out.extend(["loop_in", "loop_out"]);
    }
    out
}

/// Whether `name` is a known marker (fx_/sfx_ cosmetic triggers and hit_<n> included).
pub fn marker_allowed(name: &str) -> bool {
    matches!(name, "fire" | "end" | "loop_in" | "loop_out" | "foot_l" | "foot_r")
        || name.strip_prefix("hit_").is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        || name.strip_prefix("fx_").is_some_and(|n| !n.is_empty())
        || name.strip_prefix("sfx_").is_some_and(|n| !n.is_empty())
}
