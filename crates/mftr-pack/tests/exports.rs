//! The committed exports pass, and the validator catches each class of broken pack.

use std::path::PathBuf;

use mftr_pack::{Level, Report, validate, validate_file};

fn art(rel: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../art").join(rel)
}

fn library() -> (Vec<u8>, String) {
    let glb = std::fs::read(art("library/biped/export/biped_library.glb")).unwrap();
    let side = std::fs::read_to_string(art("library/biped/export/biped_library.anims.ron")).unwrap();
    (glb, side)
}

/// Rewrites the GLB's JSON chunk with `f` and repacks the container.
fn edit_json(glb: &[u8], f: impl Fn(String) -> String) -> Vec<u8> {
    let u32_at = |o: usize| u32::from_le_bytes(glb[o..o + 4].try_into().unwrap()) as usize;
    let jlen = u32_at(12);
    let json = String::from_utf8(glb[20..20 + jlen].to_vec()).unwrap();
    let mut new_json = f(json).into_bytes();
    while !new_json.len().is_multiple_of(4) {
        new_json.push(b' ');
    }
    let bin = &glb[20 + jlen..];
    let mut out = Vec::new();
    out.extend_from_slice(&0x4654_6C67u32.to_le_bytes());
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&((12 + 8 + new_json.len() + bin.len()) as u32).to_le_bytes());
    out.extend_from_slice(&(new_json.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x4E4F_534Au32.to_le_bytes());
    out.extend_from_slice(&new_json);
    out.extend_from_slice(bin);
    out
}

/// A named edit of the GLB's JSON text.
type JsonEdit = (&'static str, fn(String) -> String);

fn errors(r: &Report) -> Vec<String> {
    r.findings.iter().filter(|f| f.level == Level::Error).map(|f| f.msg.clone()).collect()
}

fn assert_error(r: &Report, needle: &str) {
    let errs = errors(r);
    assert!(errs.iter().any(|e| e.contains(needle)), "expected an error containing {needle:?}, got {errs:#?}");
}

#[test]
fn committed_exports_are_clean() {
    let mut files: Vec<String> = [
        "rigs/export/biped_v1.glb",
        "library/biped/export/biped_library.glb",
        "library/docker/export/docker.glb",
        "champions/old/vesper/export/vesper.glb",
        "champions/old/rook/export/rook.glb",
        "champions/old/ember/export/ember.glb",
        "champions/bastion/export/bastion.glb",
        "champions/old/lumen/export/lumen.glb",
        "champions/old/shade/export/shade.glb",
        "champions/old/quill/export/quill.glb",
        "champions/old/cairn/export/cairn.glb",
        "champions/old/marrow/export/marrow.glb",
        "champions/old/wren/export/wren.glb",
    ]
    .map(String::from)
    .to_vec();
    files.extend(["melee", "caster", "siege", "super"].map(|k| format!("minions/{k}/export/{k}.glb")));
    files.extend(MAP_PROPS.map(|k| format!("props/{k}/export/{k}.glb")));
    for f in &files {
        let r = validate_file(&art(f));
        assert!(r.findings.is_empty(), "{f}: {:#?}", r.findings);
    }
}

/// The maps' dressing and structures (art/props), the seasons' variants among them.
const MAP_PROPS: [&str; 27] = [
    "turret",
    "gatehouse",
    "base",
    "pine_1",
    "pine_2",
    "tree_1",
    "tree_1_autumn",
    "rock_1",
    "rock_2",
    "rock_3",
    "rock_4",
    "stones_1",
    "grass_1",
    "bush_1",
    "bush_1_autumn",
    "flowers_1",
    "flowers_2",
    "lily_1",
    "frog_1",
    "fountain",
    "relic_pad",
    "rubble",
    "pine_1_snow",
    "pine_2_snow",
    "tree_bare_1",
    "grass_winter",
    "bush_winter",
];

/// The shopkeepers (19, D67): each keeper's pack (`art/shopkeepers/<key>`, the nine clips, in the
/// keepers' budget) and its stall's props (`stall_<key>` and a dressing per season) are clean;
/// a keeper missing a reaction, or one the rules don't know, is refused.
#[test]
fn every_shopkeeper_has_its_pack_and_stall() {
    for key in mftr_pack::rules::SHOPKEEPER_IDS {
        let f = format!("shopkeepers/{key}/export/{key}.glb");
        let r = validate_file(&art(&f));
        assert!(r.findings.is_empty(), "{f}: {:#?}", r.findings);
        let loaded = mftr_pack::load_file(&art(&f)).unwrap();
        assert_eq!(loaded.kind, "shopkeeper", "{f}");
        let tris = loaded.model.triangles();
        let (lo, hi) = mftr_pack::rules::SHOPKEEPER_TRIANGLES_TARGET;
        assert!((lo..=hi).contains(&tris), "{f}: {tris} triangles");
        for stall in [
            format!("stall_{key}"),
            format!("stall_{key}_summer"),
            format!("stall_{key}_autumn"),
            format!("stall_{key}_winter"),
        ] {
            let f = format!("props/{stall}/export/{stall}.glb");
            let r = validate_file(&art(&f));
            assert!(r.findings.is_empty(), "{f}: {:#?}", r.findings);
        }
    }
    let glb = std::fs::read(art("shopkeepers/goldwick/export/goldwick.glb")).unwrap();
    let side = std::fs::read_to_string(art("shopkeepers/goldwick/export/goldwick.anims.ron")).unwrap();
    let renamed = edit_json(&glb, |j| j.replace("\"name\":\"defeat\"", "\"name\":\"defeated\""));
    assert_ne!(renamed, glb, "the clip `defeat` is in the model");
    let r = validate(&renamed, &side.replace("(name: \"defeat\"", "(name: \"defeated\""));
    assert_error(&r, "missing clips: defeat");
    let r = validate(&glb, &side.replace("id: \"goldwick\"", "id: \"tinkerbell\""));
    assert_error(&r, "shopkeeper `tinkerbell` must be one of");
}

/// Every item in the catalog has its model (18 §8): a prop pack at `art/items/<key>`, the key
/// its name in snake case, valid and in the item budget.
#[test]
fn every_item_has_a_model() {
    for it in mftr_sim::items::CATALOG.iter() {
        let key: String = it.name.to_lowercase().replace('\'', "").replace(' ', "_");
        let f = format!("items/{key}/export/{key}.glb");
        let r = validate_file(&art(&f));
        assert!(r.findings.is_empty(), "{f}: {:#?}", r.findings);
        let loaded = mftr_pack::load_file(&art(&f)).unwrap();
        assert_eq!(loaded.kind, "prop", "{f}");
        let tris = loaded.model.triangles();
        assert!((100..=1500).contains(&tris), "{f}: {tris} triangles");
    }
}

/// A prop is static: its model loads (one `root` bone, no clips), and the same model claiming to
/// be a prop while carrying a biped skeleton and clips is refused.
#[test]
fn props_are_static_models_on_a_root_bone() {
    let rock = mftr_pack::load_file(&art("props/rock_1/export/rock_1.glb")).unwrap();
    assert_eq!(rock.kind, "prop");
    assert_eq!(rock.library.rig.names, vec!["root".to_string()]);
    assert!(rock.library.clips.is_empty());
    // A structure adds the part bones its collapse moves (15 §5), and still no clips.
    let loaded = mftr_pack::load_file(&art("props/turret/export/turret.glb")).unwrap();
    let names = &loaded.library.rig.names;
    assert_eq!(names[0], "root");
    assert!(names.len() > 1 && names[1..].iter().all(|n| n.starts_with("part_")), "{names:?}");
    assert!(loaded.library.clips.is_empty());
    let glb = std::fs::read(art("minions/melee/export/melee.glb")).unwrap();
    let side = std::fs::read_to_string(art("minions/melee/export/melee.anims.ron")).unwrap();
    let side =
        side.replace("kind: \"minion\"", "kind: \"prop\"").replace("archetype: \"biped\"", "archetype: \"prop\"");
    let r = mftr_pack::validate(&glb, &side);
    let errors: Vec<&str> =
        r.findings.iter().filter(|f| f.level == mftr_pack::Level::Error).map(|f| f.msg.as_str()).collect();
    assert!(errors.iter().any(|e| e.contains("only `root` and `part_")), "{errors:?}");
    assert!(errors.iter().any(|e| e.contains("no clips")), "{errors:?}");
}

#[test]
fn library_round_trip_has_every_shared_clip_with_markers() {
    let (_, side) = library();
    let s = mftr_pack::sidecar::parse(&side).unwrap();
    for name in mftr_pack::rules::SHARED_LIBRARY {
        assert!(s.clips.iter().any(|c| c.name == *name), "{name}");
    }
    let walk = s.clips.iter().find(|c| c.name == "walk").unwrap();
    assert!(walk.looping && walk.stride_speed == Some(140.0));
    assert_eq!(walk.marker("foot_r"), Some(16));
}

#[test]
fn forbidden_gltf_content_is_rejected() {
    let (glb, side) = library();
    let cases: [JsonEdit; 4] = [
        ("no images", |j| j.replacen("{\"asset\"", "{\"images\":[{\"uri\":\"x.png\"}],\"asset\"", 1)),
        ("extensions are not allowed", |j| j.replacen("{\"asset\"", "{\"extensionsUsed\":[\"KHR_x\"],\"asset\"", 1)),
        ("external URIs", |j| j.replacen("\"buffers\":[{", "\"buffers\":[{\"uri\":\"http://evil/x.bin\",", 1)),
        ("unknown top-level key", |j| j.replacen("{\"asset\"", "{\"scripts\":[],\"asset\"", 1)),
    ];
    for (needle, f) in cases {
        assert_error(&validate(&edit_json(&glb, f), &side), needle);
    }
}

#[test]
fn malformed_containers_are_rejected() {
    let (glb, side) = library();
    assert_error(&validate(&glb[..glb.len() - 4], &side), "length");
    assert_error(&validate(b"not a glb at all", &side), "glTF 2.0 binary");
    let mut huge = glb.clone();
    huge.resize(mftr_pack::glb::MAX_GLB_BYTES + 1, 0);
    assert_error(&validate(&huge, &side), "cap");
    // An accessor pointing past its buffer view.
    let bad = edit_json(&glb, |j| j.replacen("\"byteOffset\":0,", "\"byteOffset\":99999999,", 1));
    assert!(validate(&bad, &side).errors() > 0);
}

#[test]
fn rig_standard_is_enforced() {
    let (glb, side) = library();
    let renamed = edit_json(&glb, |j| j.replace("\"name\":\"socket_chest\"", "\"name\":\"socket_chesX\""));
    let r = validate(&renamed, &side);
    assert_error(&r, "bone `socket_chesX` is not part of the biped standard");
    assert_error(&r, "required bone `socket_chest` is missing");
    let extra = edit_json(&glb, |j| j.replace("\"name\":\"socket_chest\"", "\"name\":\"extra_cape_1\""));
    assert!(!errors(&validate(&extra, &side)).iter().any(|e| e.contains("extra_cape_1")));
    let mats = edit_json(&glb, |j| j.replace("\"name\":\"metal\"", "\"name\":\"chrome\""));
    assert_error(&validate(&mats, &side), "material `chrome`");
}

#[test]
fn markers_and_clip_metadata_are_checked() {
    let (glb, side) = library();
    let cases: [(&str, String); 7] = [
        ("needs a `fire` marker", side.replace("(name: \"fire\", frame: 9), ", "")),
        ("unknown marker `boom`", side.replace("(name: \"fire\", frame: 9)", "(name: \"boom\", frame: 9)")),
        ("authored at 30 fps", side.replace("fps: 30", "fps: 24")),
        (
            "`loop_in` must come before `loop_out`",
            side.replace("(name: \"loop_in\", frame: 6)", "(name: \"loop_in\", frame: 30)"),
        ),
        ("past the end", side.replace("(name: \"foot_r\", frame: 16)", "(name: \"foot_r\", frame: 99)")),
        (
            "frames in the sidecar but",
            side.replace("(name: \"cc_sleep\", frames: 60", "(name: \"cc_sleep\", frames: 45"),
        ),
        ("positive stride_speed", side.replace("stride_speed: 140.0", "stride_speed: None")),
    ];
    for (needle, s) in cases {
        assert_ne!(s, side, "{needle}: the edit didn't apply");
        assert_error(&validate(&glb, &s), needle);
    }
    let unlisted = side.replace("        (name: \"walk\"", "        (name: \"walk_old\"");
    let r = validate(&glb, &unlisted);
    assert_error(&r, "clip `walk` has no sidecar entry");
    assert_error(&r, "sidecar lists clip `walk_old`");
}

#[test]
fn champion_packs_need_the_full_set_and_their_kit() {
    let (glb, side) = library();
    let s = side.replace("id: \"biped_library\"", "id: \"vesper\"").replace("kind: \"library\"", "kind: \"champion\"");
    let r = validate(&glb, &s);
    let missing = errors(&r).into_iter().find(|e| e.starts_with("missing clips")).expect("missing clips");
    for clip in
        ["idle_ready", "run_fast", "attack_1", "recall", "emote_dance", "q", "w", "e_start", "e_travel", "e_land", "r"]
    {
        assert!(missing.split(", ").any(|c| c.ends_with(clip)), "{clip} not required: {missing}");
    }
}

#[test]
fn fire_frames_follow_the_sim_data() {
    use mftr_sim::ChampionId;
    let vesper = ChampionId::Vesper.def();
    // 15.3% of 1/0.68 s = 225 ms = 6.75 frames; Longshot winds up 250 ms = 7.5 frames.
    assert!((mftr_pack::rules::expected_fire_frame(vesper, "attack_1").unwrap() - 6.75).abs() < 1e-3);
    assert!((mftr_pack::rules::expected_fire_frame(vesper, "q").unwrap() - 7.5).abs() < 1e-3);
    assert_eq!(mftr_pack::rules::expected_fire_frame(vesper, "e_start"), None);
    assert_eq!(mftr_pack::rules::kit_clips(ChampionId::Rook.def()), ["q", "w", "e_start", "e_travel", "e_land", "r"]);
}

fn parsed_library() -> (mftr_pack::glb::Model, mftr_pack::sidecar::Sidecar, usize) {
    let (glb, side) = library();
    (mftr_pack::glb::parse(&glb).unwrap(), mftr_pack::sidecar::parse(&side).unwrap(), glb.len())
}

#[test]
fn root_motion_is_rejected() {
    let (mut m, s, len) = parsed_library();
    let root = m.node_by_name("root").unwrap();
    let walk = m.animations.iter_mut().find(|a| a.name == "walk").unwrap();
    // Root walks 1.4 m forward over the cycle instead of playing in place.
    walk.channels.push(mftr_pack::glb::Channel {
        node: root,
        path: "translation".into(),
        step: false,
        times: vec![0.0, 32.0 / 30.0],
        values: vec![vec![0.0, 0.0, 0.0], vec![0.0, 0.0, 1.4]],
    });
    assert_error(&mftr_pack::validate_model(&m, len, &s), "root moves 1.400 m");
}

#[test]
fn loop_seams_are_checked() {
    let (mut m, s, len) = parsed_library();
    let walk = m.animations.iter_mut().find(|a| a.name == "walk").unwrap();
    let ch = walk.channels.iter_mut().find(|c| c.path == "rotation" && c.values.len() > 2).unwrap();
    // A 30° pop on the last frame.
    let half = (15.0f32).to_radians();
    *ch.values.last_mut().unwrap() = vec![half.sin(), 0.0, 0.0, half.cos()];
    assert_error(&mftr_pack::validate_model(&m, len, &s), "differs between its first and last frame");
}

#[test]
fn facing_and_sides_are_checked() {
    let (mut m, s, len) = parsed_library();
    // Turn the whole model around (180° about +Y): it now faces -Z and its sides swap.
    for n in m.nodes.iter_mut().filter(|n| n.parent.is_none()) {
        n.rotation = mftr_pack::glb::qmul([0.0, 1.0, 0.0, 0.0], n.rotation);
    }
    let r = mftr_pack::validate_model(&m, len, &s);
    assert_error(&r, "does not face +Z");
    assert_error(&r, "left and right are swapped");
}

#[test]
fn influences_and_weights_are_checked() {
    let (mut m, s, len) = parsed_library();
    let p = &mut m.meshes[0][0];
    p.weights[0] = [0.4, 0.3, 0.3, 0.0];
    p.weights[1] = [0.5, 0.2, 0.0, 0.0];
    let r = mftr_pack::validate_model(&m, len, &s);
    assert!(
        r.findings.iter().any(|f| f.level == Level::Warning && f.msg.contains("more than 2 bone influences")),
        "{:#?}",
        r.findings
    );
    assert_error(&r, "weights sum to 0.700");
}

#[test]
fn committed_vfx_load_and_cover_the_kit() {
    // The library defaults every particle phase; Vesper styles all of her actions.
    let lib = validate_file(&art("library/biped/export/biped_library.glb"));
    assert!(lib.summary.iter().any(|s| s.starts_with("vfx: ")), "{:?}", lib.summary);
    let events = |rel: &str| -> Vec<String> {
        let loaded = mftr_pack::load_file(&art(rel)).unwrap();
        loaded.vfx.expect("a vfx file").effects.into_iter().map(|e| e.event).collect()
    };
    let lib = events("library/biped/export/biped_library.glb");
    for phase in ["release", "impact", "detonate", "start", "land"] {
        assert!(lib.contains(&format!("*.{phase}")), "library lacks *.{phase}");
    }
    let vesper = events("champions/old/vesper/export/vesper.glb");
    for event in ["attack.projectile", "q.projectile", "w.rise", "e.start", "e.wall", "r.empower"] {
        assert!(vesper.iter().any(|e| e == event), "vesper lacks {event}");
    }
    // The rig is not a pack and has no effects.
    assert!(!mftr_pack::vfx_path(&art("rigs/export/biped_v1.glb")).exists());
}

#[test]
fn too_many_effects_on_one_event_are_rejected() {
    let one = r#"(event: "q.impact", kit: "burst", ramp: [(1.0, 1.0, 1.0), (0.0, 0.0, 0.0)])"#;
    let text = format!("(effects: [{}])", [one; 5].join(", "));
    let errs = mftr_pack::vfx::check(&mftr_pack::vfx::parse(&text).unwrap());
    assert!(errs.iter().any(|e| e.contains("q.impact")), "{errs:?}");
}

#[test]
fn committed_sounds_decode_and_cover_the_kit() {
    // The game's bank has what every champion falls back on; Vesper voices her kit.
    let events = |rel: &str| -> Vec<String> {
        let loaded = mftr_pack::load_file(&art(rel)).unwrap();
        assert!(loaded.sounds.iter().all(|s| s.rate >= 22_050 && !s.pcm.is_empty()));
        loaded.sounds.into_iter().flat_map(|s| s.spec.events).collect()
    };
    let mut lib = Vec::new();
    for id in ["game", "ambience", "moves"] {
        let (sounds, _, problems) = mftr_pack::sfx::load_bank(&art(&format!("audio/{id}/export")), id);
        assert!(problems.is_empty(), "{id}: {problems:?}");
        assert!(sounds.iter().all(|s| s.rate == 44_100 && !s.pcm.is_empty()));
        lib.extend(sounds.into_iter().flat_map(|s| s.spec.events));
    }
    assert!(lib.iter().filter(|e| *e == "unit.foot").count() >= 2, "footstep variants");
    for event in ["cc.hard", "unit.death", "unit.respawn", "structure.fall", "air.day", "weather.rain", "match.defeat"]
    {
        assert!(lib.iter().any(|e| e == event), "the banks lack {event}");
    }
    // Not `fire`: an animation passes that marker as something else already sounds.
    // Nor for `settle`: most blows end in silence.
    for phase in mftr_pack::sfx::PHASES.iter().filter(|p| !["fire", "settle"].contains(p)) {
        assert!(lib.contains(&format!("*.{phase}")), "no fallback for {phase}");
    }
    for ping in mftr_pack::sfx::PING_EVENTS {
        assert!(lib.contains(&format!("ping.{ping}")), "no sound for the ping {ping}");
    }
    let vesper = events("champions/old/vesper/export/vesper.glb");
    for event in [
        "attack.cast",
        "attack.release",
        "attack.impact",
        "q.cast",
        "q.release",
        "q.impact",
        "w.rise",
        "w.expire",
        "e.start",
        "e.wall",
        "e.land",
        "r.empower",
        "r.expire",
    ] {
        assert!(vesper.iter().any(|e| e == event), "vesper lacks {event}");
    }
    // Troth's threads. Each of her moves brings only what is bound to its own slot, so an event of
    // every slot's (`*.snap`) would never reach the champion forged from them.
    let troth = events("champions/old/troth/export/troth.glb");
    assert!(!troth.iter().any(|e| e.starts_with("*.")), "{troth:?}");
    for slot in ["q", "w", "r"] {
        for phase in ["tie", "taut", "strain", "pull", "snap"] {
            let event = format!("{slot}.{phase}");
            assert!(troth.contains(&event), "troth lacks {event}");
        }
    }
    for event in ["q.nail", "r.nail", "e.haul", "e.release", "e.impact"] {
        assert!(troth.iter().any(|e| e == event), "troth lacks {event}");
    }
}

/// Kedge's sounds are there before her model: what the client tells of her anchor, ground and tide
/// (`kedge_fx.gd`), each on its own slot, for her moves will bring no other.
#[test]
fn kedges_sounds_are_ready_for_her_model() {
    let (sounds, problems) = mftr_pack::sounds_ahead(&art("champions/old/kedge/export/kedge.glb"));
    assert!(problems.is_empty(), "{problems:?}");
    let events: Vec<_> = sounds.iter().flat_map(|s| &s.spec.events).collect();
    assert!(!events.iter().any(|e| e.starts_with("*.")), "{events:?}");
    for event in [
        "q.cast",
        "w.cast",
        "w.detonate",
        "q.start",
        "q4.start",
        "q.impact",
        "q4.impact",
        "w.start",
        "w.rise",
        "w.impact",
        "w4.start",
        "w.expire",
        "e.start",
        "e.rise",
        "e.held",
        "e.expire",
        "r.start",
        "r.rise",
        "r.slack",
        "r.turn",
        "r.expire",
        "attack.cast",
        "attack.fire",
        "attack.settle",
        "attack4.cast",
        "attack4.fire",
    ] {
        assert!(events.iter().any(|e| *e == event), "kedge lacks {event}");
    }
}

#[test]
fn generated_sounds_are_built_from_the_current_recipe() {
    // Edit a `sounds.ron` and forget `mftr-tools sfx build`, and this fails.
    for (recipe, binding) in [
        ("audio/game/sounds.ron", "audio/game/export/game.sfx.ron"),
        ("audio/ambience/sounds.ron", "audio/ambience/export/ambience.sfx.ron"),
        ("champions/old/vesper/sounds.ron", "champions/old/vesper/export/vesper.sfx.ron"),
        ("champions/old/rook/sounds.ron", "champions/old/rook/export/rook.sfx.ron"),
        ("champions/old/ember/sounds.ron", "champions/old/ember/export/ember.sfx.ron"),
        ("champions/bastion/sounds.ron", "champions/bastion/export/bastion.sfx.ron"),
        ("champions/old/lumen/sounds.ron", "champions/old/lumen/export/lumen.sfx.ron"),
        ("champions/old/shade/sounds.ron", "champions/old/shade/export/shade.sfx.ron"),
        ("champions/old/quill/sounds.ron", "champions/old/quill/export/quill.sfx.ron"),
        ("champions/old/cairn/sounds.ron", "champions/old/cairn/export/cairn.sfx.ron"),
        ("champions/old/marrow/sounds.ron", "champions/old/marrow/export/marrow.sfx.ron"),
        ("champions/old/wren/sounds.ron", "champions/old/wren/export/wren.sfx.ron"),
        ("champions/old/kedge/sounds.ron", "champions/old/kedge/export/kedge.sfx.ron"),
        ("champions/old/troth/sounds.ron", "champions/old/troth/export/troth.sfx.ron"),
    ] {
        let text = std::fs::read_to_string(art(recipe)).unwrap();
        let file = mftr_pack::sfx::parse_binding(&std::fs::read_to_string(art(binding)).unwrap()).unwrap();
        assert_eq!(
            file.source.as_deref(),
            Some(mftr_pack::sfx::source_hash(&text).as_str()),
            "{binding} is stale: run `mftr-tools sfx build`"
        );
    }
}

#[test]
fn stray_or_broken_sounds_fail_the_pack() {
    let f = mftr_pack::sfx::parse(r#"(sounds: [(name: "a", events: ["q.cast"], volume: 0.5)])"#).unwrap();
    let (_, _, errs) = mftr_pack::sfx::load(&f, |_| Ok(b"OggS not really".to_vec()), &["a".into(), "b".into()]);
    assert!(errs.iter().any(|e| e.starts_with("sfx/a.ogg")), "{errs:?}");
    assert!(errs.iter().any(|e| e.contains("sfx/b.ogg is not bound")), "{errs:?}");
}

#[test]
fn minion_packs_are_checked_against_their_kind() {
    // A5: the id must be a sim minion kind, and `attack_1` fires on that kind's windup.
    let glb = std::fs::read(art("minions/melee/export/melee.glb")).unwrap();
    let side = std::fs::read_to_string(art("minions/melee/export/melee.anims.ron")).unwrap();
    assert!(errors(&validate(&glb, &side)).is_empty());
    let late = side.replace(
        r#"(name: "fire", frame: 7), (name: "end", frame: 24)"#,
        r#"(name: "fire", frame: 12), (name: "end", frame: 24)"#,
    );
    assert_ne!(late, side);
    assert_error(&validate(&glb, &late), "the minion fires at 7.2");
    let goblin = side.replace(r#"id: "melee""#, r#"id: "goblin""#);
    assert_error(&validate(&glb, &goblin), "minion `goblin` must be one of");
    // The siege cart's extra bones are allowed; its wheels loop seamlessly.
    let siege = validate_file(&art("minions/siege/export/siege.glb"));
    assert!(siege.summary[0].contains("38 bones"), "{:?}", siege.summary);
}

#[test]
fn every_monster_has_a_pack_checked_against_its_kind() {
    // 16: one pack per sim monster, `creature` or `biped`, `fire` on the monster's windup.
    for m in mftr_sim::jungle::MonsterKind::ALL {
        let key = m.key();
        let r = validate_file(&art(&format!("monsters/{key}/export/{key}.glb")));
        assert!(errors(&r).is_empty(), "{key}: {:?}", errors(&r));
    }
    let glb = std::fs::read(art("monsters/hound/export/hound.glb")).unwrap();
    let side = std::fs::read_to_string(art("monsters/hound/export/hound.anims.ron")).unwrap();
    let late = side.replace(r#"(name: "fire", frame: 15)"#, r#"(name: "fire", frame: 20)"#);
    assert_ne!(late, side);
    assert_error(&validate(&glb, &late), "the monster fires at 15.0");
    let wolf = side.replace(r#"id: "hound""#, r#"id: "wolf""#);
    assert_error(&validate(&glb, &wolf), "monster `wolf` must be one of");
    // A creature skeleton is only for monsters.
    let champ = side.replace(r#"kind: "monster""#, r#"kind: "champion""#);
    assert_error(&validate(&glb, &champ), "`creature` for a monster");
}

/// The packaged game's sounds leave out the headers they all share (26 §4): every one of ours
/// comes back byte for byte, and a folder of them loads as the ordinary files do.
#[test]
fn every_sound_shortens_and_comes_back_the_same() {
    use mftr_pack::{oggshort, sfx};
    fn oggs(dir: &std::path::Path, out: &mut Vec<PathBuf>) {
        for p in std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()) {
            if p.is_dir() {
                oggs(&p, out);
            } else if p.extension().is_some_and(|e| e == "ogg") {
                out.push(p);
            }
        }
    }
    let mut all = Vec::new();
    oggs(&art(""), &mut all);
    assert!(all.len() > 700, "{}", all.len());
    let (mut before, mut after) = (0, 0);
    for p in &all {
        let ogg = std::fs::read(p).unwrap();
        let short = oggshort::shorten(&ogg)
            .unwrap_or_else(|| panic!("{}: a new opening: run `mftr-tools sfx openings`", p.display()));
        assert_eq!(oggshort::restore(&short).unwrap(), ogg, "{}", p.display());
        before += ogg.len();
        after += short.len();
    }
    println!("{} sounds: {before} bytes in the repository, {after} shipped", all.len());
    // 26 §4: what's shipped, and what's in the repository.
    assert!(after <= 8_000_000, "{after} bytes of sound shipped");
    assert!(before <= 9_000_000, "{before} bytes of sound in the repository");

    let dir = std::env::temp_dir().join(format!("mftr-oggshort-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("sfx")).unwrap();
    let from = art("audio/ambience/export");
    std::fs::copy(from.join("ambience.sfx.ron"), dir.join("ambience.sfx.ron")).unwrap();
    for p in std::fs::read_dir(from.join("sfx")).unwrap().map(|e| e.unwrap().path()) {
        let to = dir.join("sfx").join(p.file_name().unwrap()).with_extension(oggshort::EXTENSION);
        std::fs::write(to, oggshort::shorten(&std::fs::read(&p).unwrap()).unwrap()).unwrap();
    }
    let (plain, size, _) = sfx::load_bank(&from, "ambience");
    let (short, short_size, problems) = sfx::load_bank(&dir, "ambience");
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(size, short_size, "the caps count the whole files");
    assert_eq!(plain.len(), short.len());
    assert!(plain.iter().zip(&short).all(|(a, b)| a.spec.name == b.spec.name && a.pcm == b.pcm));

    // One of them broken, and one there twice: each named, and the rest still play.
    let name = &plain[0].spec.name;
    std::fs::write(dir.join(format!("sfx/{name}.oggshort")), b"MFTRogg1\0\0\0\0\0\0\0\0OggS").unwrap();
    let twice = &plain[1].spec.name;
    std::fs::copy(from.join(format!("sfx/{twice}.ogg")), dir.join(format!("sfx/{twice}.ogg"))).unwrap();
    let (left, _, problems) = sfx::load_bank(&dir, "ambience");
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(left.len(), plain.len() - 1);
    assert!(problems.iter().any(|p| p.contains(&format!("{name}.oggshort: shortened with"))), "{problems:?}");
    assert!(problems.iter().any(|p| p.contains(&format!("{twice}.ogg is there twice"))), "{problems:?}");
}

/// The banks one sound at a time, as the client takes them in: the same sounds, whoever is wanted
/// first in front whichever bank they're in, and it stops when nobody takes them.
#[test]
fn banks_come_one_sound_at_a_time_the_first_heard_in_front() {
    let ids = ["game".to_string(), "ambience".to_string()];
    let first = |s: &mftr_pack::sfx::SoundSpec| u8::from(!s.events.iter().any(|e| e.starts_with("place.")));
    let mut got = Vec::new();
    let problems = mftr_pack::sfx::stream_banks(&art("audio"), &ids, first, |s| {
        got.push(s);
        true
    });
    assert!(problems.is_empty(), "{problems:?}");
    let places = got.iter().take_while(|s| first(&s.spec) == 0).count();
    assert!(places > 0 && got[places..].iter().all(|s| first(&s.spec) == 1));
    let whole: Vec<_> =
        ids.iter().flat_map(|id| mftr_pack::sfx::load_bank(&art(&format!("audio/{id}/export")), id).0).collect();
    assert_eq!(got.len(), whole.len());
    for s in &whole {
        assert!(got.iter().any(|g| g.spec.name == s.spec.name && g.pcm == s.pcm), "{}", s.spec.name);
    }
    let mut n = 0;
    mftr_pack::sfx::stream_banks(&art("audio"), &ids, first, |_| {
        n += 1;
        n < 3
    });
    assert_eq!(n, 3);
}
