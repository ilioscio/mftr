//! Checks an exported model and its sidecar against the rig standard, the caps, the clip
//! catalogue and the timing markers (10 §8.4, 11 §4).

use std::fmt;

use mftr_sim::ChampionId;

use crate::glb::{self, Model, quat_angle_deg};
use crate::rules;
use crate::sidecar::{self, Sidecar};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Warning,
    Error,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    pub level: Level,
    pub msg: String,
}

impl fmt::Display for Finding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let tag = match self.level {
            Level::Error => "error",
            Level::Warning => "warning",
        };
        write!(f, "{tag}: {}", self.msg)
    }
}

#[derive(Debug, Default)]
pub struct Report {
    pub findings: Vec<Finding>,
    /// Facts worth printing even when everything passes.
    pub summary: Vec<String>,
}

impl Report {
    fn err(&mut self, msg: impl Into<String>) {
        self.findings.push(Finding { level: Level::Error, msg: msg.into() });
    }

    fn warn(&mut self, msg: impl Into<String>) {
        self.findings.push(Finding { level: Level::Warning, msg: msg.into() });
    }

    pub fn errors(&self) -> usize {
        self.findings.iter().filter(|f| f.level == Level::Error).count()
    }

    pub fn warnings(&self) -> usize {
        self.findings.iter().filter(|f| f.level == Level::Warning).count()
    }
}

/// Validates the bytes of `<id>.glb` and the text of `<id>.anims.ron`.
pub fn validate(glb_bytes: &[u8], sidecar_text: &str) -> Report {
    let mut r = Report::default();
    let model = match glb::parse(glb_bytes) {
        Ok(m) => m,
        Err(e) => {
            r.err(format!("model: {e}"));
            return r;
        }
    };
    let side = match sidecar::parse(sidecar_text) {
        Ok(s) => s,
        Err(e) => {
            r.err(e);
            return r;
        }
    };
    validate_model(&model, glb_bytes.len(), &side)
}

/// The checks after parsing: `glb_len` is the file size, for the budget.
pub fn validate_model(model: &Model, glb_len: usize, side: &Sidecar) -> Report {
    let mut r = Report::default();
    r.summary.push(format!(
        "{} `{}`: {} triangles, {} bones, {} clips, {} bytes",
        side.kind,
        side.id,
        model.triangles(),
        model.skins.first().map_or(0, Vec::len),
        model.animations.len(),
        glb_len
    ));
    check_header(&mut r, side);
    check_mesh(&mut r, model, glb_len, &side.kind);
    check_targets(&mut r, model, &side.kind);
    // The face rig (21 §6), on a creator base that has one.
    for p in crate::face::problems(model) {
        r.err(p);
    }
    // The body's helper bones (21 §9), likewise.
    for p in crate::body::problems(model) {
        r.err(p);
    }
    if side.kind == "prop" {
        check_prop(&mut r, model);
        return r;
    }
    let joints = if side.archetype == "creature" {
        check_creature_skeleton(&mut r, model)
    } else {
        check_skeleton(&mut r, model, side.kind == "base")
    };
    check_clips(&mut r, model, side, &joints);
    r
}

/// Morph targets (CR2): only a champion creator base has them, as slider pairs `<id>+` and
/// `<id>-`, one signed target `<id>~` for a slider whose ends mirror each other, or a lone
/// `<id>+` for a one-sided slider (an epicanthic fold: below 0 does nothing); ids made of `a–z`,
/// `0–9` and `_`.
fn check_targets(r: &mut Report, m: &Model, kind: &str) {
    let names: Vec<&String> = m.target_names.iter().flatten().collect();
    if kind != "base" {
        if m.meshes.iter().flatten().any(|p| !p.targets.is_empty()) {
            r.err("morph targets are for champion creator bases only");
        }
        // Textureless outside the creator's paint images (D70, 05 §2).
        if m.meshes.iter().flatten().any(|p| !p.uvs.is_empty()) {
            r.err("UVs (TEXCOORD_0) are for champion creator bases only");
        }
        return;
    }
    if names.is_empty() {
        r.err("a creator base needs its sliders as morph targets");
    }
    for n in &names {
        let Some(id) = n.strip_suffix('+').or_else(|| n.strip_suffix('-')).or_else(|| n.strip_suffix('~')) else {
            r.err(format!("morph target `{n}`: a slider's `+`, `-` or `~`"));
            continue;
        };
        if id.is_empty()
            || id.len() > 32
            || !id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        {
            r.err(format!("morph target `{n}`: slider ids are a–z, 0–9 and _"));
        }
        if n.ends_with('~') {
            if names.iter().any(|x| **x == format!("{id}+") || **x == format!("{id}-")) {
                r.err(format!("slider `{id}` is both signed (`~`) and a pair"));
            }
            continue;
        }
        // A `-` needs its `+`; a lone `+` is one-sided.
        if n.ends_with('-') && !names.iter().any(|x| **x == format!("{id}+")) {
            r.err(format!("slider `{id}` has no `{id}+`"));
        }
    }
    let mut ids: Vec<&str> = names.iter().map(|n| n.trim_end_matches(['+', '-', '~'])).collect();
    ids.sort_unstable();
    ids.dedup();
    let parts = m.nodes.iter().filter(|n| is_part_node(&n.name) && n.mesh.is_some()).count();
    r.summary.push(format!("{} sliders, {parts} catalog parts", ids.len()));
}

/// A map prop (structures, trees, rocks): one skinned mesh on a `root` bone (and optional
/// `part_*` bones), no clips.
fn check_prop(r: &mut Report, m: &Model) {
    let skinned = m.nodes.iter().filter(|n| n.skin.is_some() && n.mesh.is_some()).count();
    if m.skins.len() != 1 || skinned != 1 {
        r.err(format!("expected one skinned mesh and one skin, found {skinned} and {}", m.skins.len()));
        return;
    }
    let names: Vec<&str> = m.skins[0].iter().map(|&j| m.nodes[j].name.as_str()).collect();
    if !names.contains(&"root") {
        r.err("a prop needs a `root` bone");
    }
    for n in &names {
        if *n != "root" && !n.starts_with("part_") {
            r.err(format!("prop bone `{n}`: only `root` and `part_<name>`"));
        }
    }
    if names.len() > 1 + rules::PROP_PARTS_MAX {
        r.err(format!("{} bones, a prop has at most {}", names.len(), 1 + rules::PROP_PARTS_MAX));
    }
    if !m.animations.is_empty() {
        r.err("a prop carries no clips");
    }
}

fn check_header(r: &mut Report, side: &Sidecar) {
    if !matches!(
        side.kind.as_str(),
        "champion" | "library" | "stance" | "minion" | "monster" | "shopkeeper" | "rig" | "prop" | "base"
    ) {
        r.err(format!(
            "sidecar kind `{}` must be champion, library, stance, minion, monster, shopkeeper, rig, prop or base",
            side.kind
        ));
    }
    if side.kind == "prop" {
        if side.archetype != "prop" {
            r.err(format!("a prop's archetype is `prop`, not `{}`", side.archetype));
        }
        if side.fps != rules::FPS {
            r.err(format!("clips must be authored at {} fps, not {}", rules::FPS, side.fps));
        }
        return;
    }
    if side.kind == "minion" && rules::minion_kind(&side.id).is_none() {
        r.err(format!("minion `{}` must be one of {}", side.id, rules::MINION_IDS.join(", ")));
    }
    if side.kind == "shopkeeper" && !rules::SHOPKEEPER_IDS.contains(&side.id.as_str()) {
        r.err(format!("shopkeeper `{}` must be one of {}", side.id, rules::SHOPKEEPER_IDS.join(", ")));
    }
    if side.kind == "monster" && rules::monster_kind(&side.id).is_none() {
        let keys: Vec<&str> = mftr_sim::jungle::MonsterKind::ALL.iter().map(|m| m.key()).collect();
        r.err(format!("monster `{}` must be one of {}", side.id, keys.join(", ")));
    }
    // `creature` (16 §3): monsters, and the creator's beast build (CR10).
    let creature_ok = side.archetype == "creature" && (side.kind == "monster" || side.kind == "base");
    if side.archetype != "biped" && !creature_ok {
        r.err(format!(
            "archetype `{}`: `biped`, or `creature` for a monster or a creator base (10 §7.1, 16 §3)",
            side.archetype
        ));
    }
    if side.rig_version != 1 {
        r.err(format!("{} rig version {} is unknown (expected 1)", side.archetype, side.rig_version));
    }
    if side.fps != rules::FPS {
        r.err(format!("clips must be authored at {} fps, not {}", rules::FPS, side.fps));
    }
}

/// A creator base's catalog parts (CR4): meshes on nodes named `part.<slot>.<id>`.
pub fn is_part_node(name: &str) -> bool {
    name.starts_with("part.")
}

/// Triangles outside a base's catalog parts (the body the forge always keeps).
fn body_triangles(m: &Model) -> usize {
    m.nodes
        .iter()
        .filter(|n| !is_part_node(&n.name))
        .filter_map(|n| n.mesh)
        .map(|mi| m.meshes[mi].iter().map(|p| p.triangles).sum::<usize>())
        .sum()
}

fn check_mesh(r: &mut Report, m: &Model, bytes: usize, kind: &str) {
    // A base's parts are a catalog to pick from, not worn at once: the budget is the body's.
    let tris = if kind == "base" { body_triangles(m) } else { m.triangles() };
    let prop = kind == "prop";
    let target = match kind {
        "minion" => rules::MINION_TRIANGLES_TARGET,
        "monster" => rules::MONSTER_TRIANGLES_TARGET,
        "shopkeeper" => rules::SHOPKEEPER_TRIANGLES_TARGET,
        "prop" => rules::PROP_TRIANGLES_TARGET,
        // The shared library's and the rig's mannequins only preview clips: no lower bound.
        "library" | "stance" | "rig" => (0, rules::TRIANGLES_TARGET.1),
        _ => rules::TRIANGLES_TARGET,
    };
    let max = match kind {
        "prop" => rules::PROP_TRIANGLES_MAX,
        "shopkeeper" => rules::SHOPKEEPER_TRIANGLES_MAX,
        _ => rules::TRIANGLES_MAX,
    };
    if tris > max {
        r.err(format!("{tris} triangles, over the {max} cap"));
    } else if tris < target.0 || tris > target.1 {
        r.warn(format!("{tris} triangles, outside the {}–{} target", target.0, target.1));
    }
    let budget = if kind == "base" { rules::BASE_BYTES_BUDGET } else { rules::MODEL_BYTES_BUDGET };
    if bytes > budget {
        r.warn(format!("{bytes} bytes, over the {budget} byte mesh + animation budget"));
    }

    // Material slots (10 §2).
    let mut non_accent = 0;
    for name in &m.materials {
        if !rules::MATERIAL_SLOTS.contains(&name.as_str()) {
            r.err(format!("material `{name}` is not one of the slots {:?}", rules::MATERIAL_SLOTS));
        } else if name != "accent" && name != "accent_glow" {
            non_accent += 1;
        }
    }
    if non_accent > rules::MAX_NON_ACCENT_SLOTS {
        r.err(format!("{non_accent} material slots besides `accent`, at most {}", rules::MAX_NON_ACCENT_SLOTS));
    }
    let accent = m.materials.iter().position(|n| n == "accent");
    let accent_used =
        m.meshes.iter().flatten().any(|p| p.material.is_some() && p.material == accent && p.triangles > 0);
    if !accent_used && !prop {
        r.err("no triangles use the `accent` (team color) slot (05 §1.3)");
    }

    let mut over_target = 0usize;
    // A face vertex may blend its head with up to three face bones (21 §1.4), and a body
    // vertex its bone with up to three helpers (21 §9.2), and cloth on spring-bone chains its
    // body's bones with the chains either side (22 §4.5): not counted.
    let sculpt_bone = |n: &str| crate::face::is_face_bone(n) || crate::body::is_body_bone(n) || n.starts_with("extra_");
    let face_joint: Vec<bool> =
        m.skins.first().map_or(Vec::new(), |j| j.iter().map(|&n| sculpt_bone(&m.nodes[n].name)).collect());
    for (mi, prims) in m.meshes.iter().enumerate() {
        for p in prims {
            if !p.has_color {
                r.err(format!("mesh {mi}: a primitive has no COLOR_0 (vertex colors carry the albedo)"));
            }
            if p.material.is_none() {
                r.err(format!("mesh {mi}: a primitive has no material slot"));
            }
            for (vi, w) in p.weights.iter().enumerate() {
                let used = w.iter().filter(|&&x| x > 1e-3).count();
                let face = p.joints.get(vi).is_some_and(|j| {
                    (0..4).any(|k| w[k] > 1e-3 && face_joint.get(j[k] as usize).copied().unwrap_or(false))
                });
                if used > rules::INFLUENCES_TARGET && !face {
                    over_target += 1;
                }
                let sum: f32 = w.iter().sum();
                if (sum - 1.0).abs() > 0.01 {
                    r.err(format!("mesh {mi}: vertex weights sum to {sum:.3}, not 1"));
                    break;
                }
            }
        }
    }
    if over_target > 0 {
        r.warn(format!("{over_target} vertices use more than {} bone influences", rules::INFLUENCES_TARGET));
    }

    // Ground contact in the rest pose: what the body stands on. Arms and what the hands hold
    // don't count: a two-handed weapon hangs below the feet in the A-pose (14 §3.3).
    let held = |p: &crate::glb::Primitive, i: usize| -> bool {
        let (Some(j), Some(w)) = (p.joints.get(i), p.weights.get(i)) else { return false };
        let k = (0..4).max_by(|&a, &b| w[a].total_cmp(&w[b])).unwrap_or(0);
        let node = m.skins.first().and_then(|s| s.get(j[k] as usize)).and_then(|&n| m.nodes.get(n));
        node.is_some_and(|n| {
            let base = n.name.strip_suffix("_l").or_else(|| n.name.strip_suffix("_r")).unwrap_or(&n.name);
            matches!(base, "upperarm" | "forearm" | "hand" | "fingers" | "thumb" | "prop")
        })
    };
    let min_y = m
        .meshes
        .iter()
        .flatten()
        .flat_map(|p| p.positions.iter().enumerate().filter(|&(i, _)| !held(p, i)).map(|(_, v)| v[1]))
        .fold(f32::INFINITY, f32::min);
    if min_y.is_finite() && min_y.abs() > rules::GROUND_TOLERANCE_M {
        r.err(format!("the model's lowest point is at {min_y:.3} m; it should stand on y = 0"));
    }
}

/// Returns the skin's joint node indices (empty if the skin is unusable). A creator `base`
/// carries its catalog parts' chains besides (`rules::BASE_EXTRA_BONES_MAX`).
fn check_skeleton(r: &mut Report, m: &Model, base: bool) -> Vec<usize> {
    // A creator base's catalog parts are skinned meshes of their own on the same skin.
    let skinned: Vec<_> =
        m.nodes.iter().filter(|n| n.skin.is_some() && n.mesh.is_some() && !is_part_node(&n.name)).collect();
    if m.skins.len() != 1 || skinned.len() != 1 {
        r.err(format!("expected one skinned mesh and one skin, found {} and {}", skinned.len(), m.skins.len()));
        return Vec::new();
    }
    let joints = m.skins[0].clone();
    let names: Vec<&str> = joints.iter().map(|&j| m.nodes[j].name.as_str()).collect();
    let extras = names.iter().filter(|n| n.starts_with("extra_")).count();
    let counted = if base { names.len() - extras } else { names.len() };
    let animated = names
        .iter()
        .filter(|n| !crate::face::is_face_bone(n) && !crate::body::is_body_bone(n))
        .filter(|n| !base || !n.starts_with("extra_"))
        .count();
    if counted > rules::BONES_MAX {
        r.err(format!("{counted} bones, over the {} cap", rules::BONES_MAX));
    } else if animated > rules::BONES_TARGET {
        r.warn(format!("{animated} bones, over the {} target", rules::BONES_TARGET));
    }
    for n in &names {
        if !rules::biped_bone_allowed(n) {
            r.err(format!("bone `{n}` is not part of the biped standard (extras are `extra_<chain>_<n>`)"));
        }
    }
    for need in rules::BIPED_DEFORM.iter().chain(rules::BIPED_OTHER).chain(rules::SOCKETS) {
        if !names.contains(need) {
            r.err(format!("required bone `{need}` is missing"));
        }
    }
    let cap = if base { rules::BASE_EXTRA_BONES_MAX } else { rules::EXTRA_BONES_MAX };
    if extras > cap {
        r.err(format!("{extras} extra bones, at most {cap}"));
    }
    let max_joint = joints.len() as u32;
    if m.meshes.iter().flatten().flat_map(|p| p.joints.iter()).any(|j| j.iter().any(|&i| i >= max_joint)) {
        r.err("a vertex references a joint outside the skin");
    }

    // Facing (10 §7.2): toes ahead of the ankles along +Z means the model faces glTF +Z.
    let world = m.world_positions();
    let pos = |name: &str| m.node_by_name(name).map(|i| world[i]);
    if let (Some(foot), Some(toe)) = (pos("foot_l"), pos("toe_l"))
        && toe[2] <= foot[2]
    {
        r.err("the model does not face +Z (glTF): author it facing -Y in Blender");
    }
    if let (Some(l), Some(rr)) = (pos("hand_l"), pos("hand_r"))
        && l[0] <= rr[0]
    {
        r.err("left and right are swapped: `_l` bones must be on the character's left (+X)");
    }
    joints
}

/// A `creature` skeleton (16 §3): free names (lowercase snake case), `root`, a `head` and the
/// chest and overhead sockets; facing +Z (the head ahead of the root) and left on +X.
fn check_creature_skeleton(r: &mut Report, m: &Model) -> Vec<usize> {
    // A creator base's catalog parts are skinned meshes of their own on the same skin.
    let skinned = m.nodes.iter().filter(|n| n.skin.is_some() && n.mesh.is_some() && !is_part_node(&n.name)).count();
    if m.skins.len() != 1 || skinned != 1 {
        r.err(format!("expected one skinned mesh and one skin, found {skinned} and {}", m.skins.len()));
        return Vec::new();
    }
    let joints = m.skins[0].clone();
    let names: Vec<&str> = joints.iter().map(|&j| m.nodes[j].name.as_str()).collect();
    if names.len() > rules::BONES_MAX {
        r.err(format!("{} bones, over the {} cap", names.len(), rules::BONES_MAX));
    } else if names.len() > rules::BONES_TARGET {
        r.warn(format!("{} bones, over the {} target", names.len(), rules::BONES_TARGET));
    }
    for n in &names {
        if !rules::creature_bone_allowed(n) {
            r.err(format!("bone `{n}`: creature bones are lowercase snake case"));
        }
    }
    for need in rules::CREATURE_REQUIRED {
        if !names.contains(need) {
            r.err(format!("required bone `{need}` is missing"));
        }
    }
    let max_joint = joints.len() as u32;
    if m.meshes.iter().flatten().flat_map(|p| p.joints.iter()).any(|j| j.iter().any(|&i| i >= max_joint)) {
        r.err("a vertex references a joint outside the skin");
    }
    let world = m.world_positions();
    let pos = |name: &str| m.node_by_name(name).map(|i| world[i]);
    if let (Some(root), Some(head)) = (pos("root"), pos("head"))
        && head[2] <= root[2]
    {
        r.err("the model does not face +Z (glTF): author it facing -Y in Blender, its head ahead");
    }
    for n in names.iter().filter(|n| n.ends_with("_l")) {
        let other = format!("{}_r", &n[..n.len() - 2]);
        if let (Some(l), Some(rr)) = (pos(n), pos(&other))
            && l[0] < rr[0] - 1e-3
        {
            r.err(format!("`{n}` is right of `{other}`: `_l` bones are on the creature's left (+X)"));
        }
    }
    joints
}

fn check_clips(r: &mut Report, m: &Model, side: &Sidecar, joints: &[usize]) {
    // Clip catalogue.
    let names: Vec<&str> = m.animations.iter().map(|a| a.name.as_str()).collect();
    let mut required: Vec<String> = Vec::new();
    match side.kind.as_str() {
        "library" => {
            required.extend(rules::SHARED_LIBRARY.iter().chain(rules::LIBRARY_FALLBACKS).map(|s| s.to_string()))
        }
        // A set for empty hands is whole or not there at all: half of one would swap mid-step.
        "stance" => {
            let sets = [true, names.iter().any(|n| n.ends_with(crate::animator::BARE))];
            for (end, _) in ["", crate::animator::BARE].iter().zip(sets).filter(|s| s.1) {
                required.extend(rules::REQUIRED_STANCE.iter().map(|s| format!("{s}{end}")));
            }
        }
        "minion" => required.extend(rules::REQUIRED_MINION.iter().map(|s| s.to_string())),
        "monster" => required.extend(rules::REQUIRED_MONSTER.iter().map(|s| s.to_string())),
        "shopkeeper" => required.extend(rules::REQUIRED_SHOPKEEPER.iter().map(|s| s.to_string())),
        "champion" => {
            required.extend(rules::REQUIRED_CHAMPION.iter().map(|s| s.to_string()));
            match ChampionId::by_name(&side.id) {
                Some(id) => required.extend(rules::kit_clips(id.def())),
                None => {
                    r.warn(format!("`{}` is not a champion in mftr-sim: kit clips and fire times not checked", side.id))
                }
            }
        }
        // A build with its own move library (CR10: a beast) carries its clips on its base.
        "base" if side.archetype == "creature" => {
            required.extend(rules::REQUIRED_CREATURE_BASE.iter().map(|s| s.to_string()))
        }
        _ => {
            if !names.is_empty() {
                r.warn("a rig export should carry no clips");
            }
        }
    }
    let missing: Vec<&String> = required.iter().filter(|c| !names.contains(&c.as_str())).collect();
    if !missing.is_empty() {
        r.err(format!("missing clips: {}", missing.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ")));
    }

    let champion = (side.kind == "champion").then(|| ChampionId::by_name(&side.id)).flatten();
    let minion = (side.kind == "minion").then(|| rules::minion_kind(&side.id)).flatten();
    let monster = (side.kind == "monster").then(|| rules::monster_kind(&side.id)).flatten();
    let root = m.node_by_name("root");
    for a in &m.animations {
        let Some(clip) = side.clips.iter().find(|c| c.name == a.name) else {
            r.err(format!("clip `{}` has no sidecar entry (re-export)", a.name));
            continue;
        };
        let ctx = |msg: String| format!("clip `{}`: {msg}", a.name);
        if !rules::LAYERS.contains(&clip.layer.as_str()) {
            r.err(ctx(format!("layer `{}` must be full, upper or additive", clip.layer)));
        }
        if clip.frames == 0 || clip.frames > rules::MAX_CLIP_FRAMES {
            r.err(ctx(format!("{} frames (1–{})", clip.frames, rules::MAX_CLIP_FRAMES)));
        }
        let last = a.channels.iter().filter_map(|c| c.times.last()).fold(0.0f32, |x, &t| x.max(t));
        let frames_in_glb = (last * rules::FPS as f32).round() as u32;
        if a.channels.iter().any(|c| c.times.len() > 2) && frames_in_glb.abs_diff(clip.frames) > 1 {
            r.err(ctx(format!("{} frames in the sidecar but {} in the model", clip.frames, frames_in_glb)));
        }
        if a.channels.iter().any(|c| !joints.contains(&c.node)) {
            r.err(ctx("animates a node that is not a joint of the skin".into()));
        }

        // Markers.
        let mut seen: Vec<&str> = Vec::new();
        for mk in &clip.markers {
            if !rules::marker_allowed(&mk.name) {
                r.err(ctx(format!("unknown marker `{}`", mk.name)));
            }
            if seen.contains(&mk.name.as_str()) {
                r.err(ctx(format!("marker `{}` appears twice", mk.name)));
            }
            seen.push(&mk.name);
            if mk.frame > clip.frames {
                r.err(ctx(format!("marker `{}` at frame {} is past the end ({})", mk.name, mk.frame, clip.frames)));
            }
        }
        for need in rules::required_markers(&clip.name, clip.looping) {
            if clip.marker(need).is_none() {
                r.err(ctx(format!("needs a `{need}` marker")));
            }
        }
        if let (Some(fire), Some(end)) = (clip.marker("fire"), clip.marker("end"))
            && fire >= end
        {
            r.err(ctx("`fire` must come before `end`".into()));
        }
        if let (Some(a_in), Some(a_out)) = (clip.marker("loop_in"), clip.marker("loop_out"))
            && a_in >= a_out
        {
            r.err(ctx("`loop_in` must come before `loop_out`".into()));
        }
        let hits: Vec<u32> = clip.markers.iter().filter_map(|m| m.name.strip_prefix("hit_")?.parse().ok()).collect();
        if !hits.is_empty() && (1..=hits.len() as u32).any(|n| !hits.contains(&n)) {
            r.err(ctx("`hit_<n>` markers must be numbered 1, 2, 3… without gaps".into()));
        }
        if rules::LOCOMOTION.contains(&clip.name.trim_end_matches(crate::animator::BARE))
            && clip.stride_speed.is_none_or(|s| s <= 0.0)
        {
            r.err(ctx("locomotion needs a positive stride_speed".into()));
        }

        // Fire time against the sim data (10 §4.3, §8.4).
        if let Some(def) = champion.map(|c| c.def())
            && let (Some(want), Some(fire)) = (rules::expected_fire_frame(def, &clip.name), clip.marker("fire"))
            && (fire as f32 - want).abs() > 1.0
        {
            r.err(ctx(format!("`fire` at frame {fire}, but the sim fires at {want:.1} (±1 frame)")));
        }
        if let Some(kind) = minion
            && clip.name == "attack_1"
            && let Some(fire) = clip.marker("fire")
            && (fire as f32 - rules::minion_fire_frame(kind)).abs() > 1.0
        {
            let want = rules::minion_fire_frame(kind);
            r.err(ctx(format!("`fire` at frame {fire}, but the minion fires at {want:.1} (±1 frame)")));
        }

        if let Some(kind) = monster
            && clip.name.starts_with("attack_")
            && let Some(fire) = clip.marker("fire")
            && (fire as f32 - rules::monster_fire_frame(kind)).abs() > 1.0
        {
            let want = rules::monster_fire_frame(kind);
            r.err(ctx(format!("`fire` at frame {fire}, but the monster fires at {want:.1} (±1 frame)")));
        }

        // No root motion: the sim moves the unit.
        if let Some(root) = root {
            let rest = m.nodes[root].translation;
            for c in a.channels.iter().filter(|c| c.node == root && c.path == "translation") {
                let drift = c
                    .values
                    .iter()
                    .map(|v| ((v[0] - rest[0]).powi(2) + (v[2] - rest[2]).powi(2)).sqrt())
                    .fold(0.0, f32::max);
                if drift > rules::ROOT_XZ_TOLERANCE_M {
                    r.err(ctx(format!("root moves {drift:.3} m along the ground; clips play in place")));
                }
            }
        }

        // Seamless loops: the last pose equals the first.
        if clip.looping {
            for c in &a.channels {
                let (Some(first), Some(last)) = (c.values.first(), c.values.last()) else { continue };
                let off = match c.path.as_str() {
                    "rotation" => quat_angle_deg(first, last) > rules::LOOP_ROT_TOLERANCE_DEG,
                    _ => {
                        first.iter().zip(last).map(|(a, b)| (a - b).powi(2)).sum::<f32>().sqrt()
                            > rules::LOOP_POS_TOLERANCE_M
                    }
                };
                if off {
                    r.err(ctx(format!(
                        "loops, but `{}` {} differs between its first and last frame",
                        m.nodes[c.node].name, c.path
                    )));
                    break;
                }
            }
        }
    }
    for c in &side.clips {
        if !names.contains(&c.name.as_str()) {
            r.err(format!("sidecar lists clip `{}`, which the model lacks", c.name));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn targets(names: &[&str]) -> Vec<String> {
        let m = Model { target_names: vec![names.iter().map(|s| s.to_string()).collect()], ..Default::default() };
        let mut r = Report::default();
        check_targets(&mut r, &m, "base");
        r.findings.into_iter().map(|f| f.msg).collect()
    }

    #[test]
    fn sliders_are_pairs_one_signed_target_or_one_sided() {
        assert!(targets(&["jaw_width+", "jaw_width-", "eyes_tilt~", "lids_fold+"]).is_empty());
        assert!(targets(&["jaw_width-"]).iter().any(|m| m.contains("has no `jaw_width+`")));
        assert!(targets(&["eyes_tilt~", "eyes_tilt+", "eyes_tilt-"]).iter().any(|m| m.contains("both signed")));
        assert!(targets(&["eyes_tilt"]).iter().any(|m| m.contains("`+`, `-` or `~`")));
    }
}
