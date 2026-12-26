//! The pose runtime (10 §6) on the committed shared library.
//! (Rotations compare within 0.1°: `acos` of an f32 dot product near 1 reads ~0.04° for equal
//! quaternions.)

use std::path::PathBuf;

use mftr_pack::animator::{Action, ActionKind, AnimEvent, Animator, BARE_BLOW, Drive, Phase};
use mftr_pack::glb::quat_angle_deg;
use mftr_pack::pose::{Library, Pose, add};

fn library() -> Library {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../art/library/biped/export/biped_library.glb");
    mftr_pack::load_file(&path).expect("the committed library loads").library
}

fn rot_diff(a: &Pose, b: &Pose, bone: usize) -> f32 {
    quat_angle_deg(&a[bone].r, &b[bone].r)
}

fn same(a: &Pose, b: &Pose) -> bool {
    (0..a.len()).all(|i| rot_diff(a, b, i) < 0.1 && (0..3).all(|k| (a[i].t[k] - b[i].t[k]).abs() < 1e-4))
}

#[test]
fn the_rig_is_ordered_parents_first() {
    let lib = library();
    assert_eq!(lib.rig.names.len(), 34);
    for (i, p) in lib.rig.parents.iter().enumerate() {
        assert!(p.is_none_or(|p| p < i), "{} before its parent", lib.rig.names[i]);
    }
    assert_eq!(lib.rig.parents.iter().filter(|p| p.is_none()).count(), 1, "one root");
    let upper = lib.rig.subtree("spine_01");
    assert!(upper[lib.rig.bone("hand_r").unwrap()] && !upper[lib.rig.bone("thigh_l").unwrap()]);
}

#[test]
fn sampling_hits_the_authored_keys_and_loops() {
    let lib = library();
    let walk = lib.clip("walk").unwrap();
    let len = lib.clips[walk].length;
    assert!((len - 32.0 / 30.0).abs() < 1e-6);
    let thigh = lib.rig.bone("thigh_l").unwrap();
    // Left contact (frame 0) and right contact (frame 16) swing the left thigh opposite ways.
    let (a, b) = (lib.sample(walk, 0.0), lib.sample(walk, 16.0 / 30.0));
    assert!(rot_diff(&a, &b, thigh) > 30.0);
    assert!(same(&lib.sample(walk, 0.0), &lib.sample(walk, len)), "a loop's end is its start");
    assert!(same(&lib.sample(walk, 0.1), &lib.sample(walk, 0.1 + len)), "and it wraps");
}

#[test]
fn the_release_lands_on_fire_whatever_the_windup() {
    let lib = library();
    let clip = Animator::action_clip(&lib, ActionKind::Attack { variant: 1 }).unwrap();
    assert_eq!(lib.clips[clip].name, "attack_melee_alt", "the fallback for a champion without attacks");
    let fire = lib.clips[clip].fire();
    for steps in [3, 7, 20] {
        let mut anim = Animator::new(&lib);
        for i in 0..=steps {
            let action = Action {
                kind: ActionKind::Attack { variant: 1 },
                phase: Phase::Windup,
                progress: Some(i as f32 / steps as f32),
            };
            anim.update(&lib, &Drive { dt: 1.0 / 60.0, action: Some(action), ..Default::default() });
        }
        let (c, t) = anim.action_time().unwrap();
        assert_eq!(c, clip);
        assert!((t - fire).abs() < 1e-6, "{steps} frames of windup end on fire: {t} vs {fire}");
    }
    // The follow-through spans fire → end.
    let mut anim = Animator::new(&lib);
    let follow = |p| Action { kind: ActionKind::Attack { variant: 1 }, phase: Phase::FollowThrough, progress: Some(p) };
    anim.update(&lib, &Drive { dt: 0.016, action: Some(follow(0.5)), ..Default::default() });
    let mid = (fire + lib.clips[clip].end()) / 2.0;
    assert!((anim.action_time().unwrap().1 - mid).abs() < 1e-6);
}

#[test]
fn champion_speed_runs_at_the_authored_rate_and_standing_still_idles() {
    let lib = library();
    let mut anim = Animator::new(&lib);
    let run = lib.clip("run").unwrap();
    let len = lib.clips[run].length;
    // At 330 u/s (the run's stride speed) one cycle takes exactly the clip's length.
    let mut pose = Pose::new();
    // (Three cycles: the lean of setting off is gone by then.)
    for _ in 0..1800 {
        pose = anim.update(&lib, &Drive { dt: len / 600.0, speed: 330.0, ..Default::default() });
    }
    assert!((anim.moving_weight() - 1.0).abs() < 1e-6);
    assert!(same(&pose, &lib.sample(run, 0.0)) || same(&pose, &lib.sample(run, len)), "a full cycle later");
    // Stopping blends to idle within 80 ms.
    for _ in 0..6 {
        anim.update(&lib, &Drive { dt: 0.016, ..Default::default() });
    }
    assert_eq!(anim.moving_weight(), 0.0);
}

#[test]
fn upper_body_casts_leave_the_legs_to_locomotion() {
    let lib = library();
    let mut walking = Animator::new(&lib);
    let mut casting = Animator::new(&lib);
    let cast = Action { kind: ActionKind::Cast { slot: 0, variant: 0 }, phase: Phase::Windup, progress: Some(0.9) };
    let (mut a, mut b) = (Pose::new(), Pose::new());
    for _ in 0..30 {
        a = walking.update(&lib, &Drive { dt: 0.016, speed: 330.0, ..Default::default() });
        b = casting.update(&lib, &Drive { dt: 0.016, speed: 330.0, action: Some(cast), ..Default::default() });
    }
    let (thigh, arm) = (lib.rig.bone("thigh_r").unwrap(), lib.rig.bone("upperarm_r").unwrap());
    assert!(rot_diff(&a, &b, thigh) < 0.1, "the legs keep running");
    assert!(rot_diff(&a, &b, arm) > 10.0, "the arm casts (cast_utility is an upper-body clip)");
}

#[test]
fn a_cut_action_frees_the_legs_first_and_death_holds() {
    let lib = library();
    let mut anim = Animator::new(&lib);
    let cast = Action { kind: ActionKind::Cast { slot: 4, variant: 0 }, phase: Phase::FollowThrough, progress: None };
    anim.update(&lib, &Drive { dt: 0.016, action: Some(cast), ..Default::default() });
    assert!(anim.action_time().is_some());
    for _ in 0..11 {
        anim.update(&lib, &Drive { dt: 0.016, ..Default::default() });
    }
    assert!(anim.action_time().is_none(), "gone after 176 ms");

    let death = lib.clip("death").unwrap();
    let mut pose = Pose::new();
    for _ in 0..300 {
        pose = anim.update(&lib, &Drive { dt: 0.016, dead: true, ..Default::default() });
    }
    assert!(same(&pose, &lib.sample(death, lib.clips[death].length)), "lies where it fell");
}

#[test]
fn walking_out_of_a_swing_the_arms_settle_after_the_legs_run() {
    // Walking out of a full-body swing (Rook's): 64 ms on, the legs run and the arms still settle.
    let lib = rook();
    let swing = Action { kind: ActionKind::Attack { variant: 1 }, phase: Phase::FollowThrough, progress: Some(0.1) };
    let run = Drive { dt: 0.016, speed: 330.0, ..Default::default() };
    let mut cut = Animator::new(&lib);
    for _ in 0..40 {
        cut.update(&lib, &Drive { action: Some(swing), ..run });
    }
    let mut a = Pose::new();
    for _ in 0..4 {
        a = cut.update(&lib, &run);
    }
    let cycle = lib.sample(lib.clip("run").unwrap(), 0.0);
    assert!(cut.action_time().is_some(), "the upper body isn't done");
    let (spine, thigh) = (lib.rig.bone("spine_01").unwrap(), lib.rig.bone("thigh_l").unwrap());
    let held = cut.action_time().map(|(c, t)| lib.sample(c, t)).unwrap();
    assert!(rot_diff(&a, &held, spine) < rot_diff(&cycle, &held, spine), "the torso still follows through");
    assert!(rot_diff(&a, &held, thigh) > 1.0, "the legs don't");
}

#[test]
fn an_additive_layer_at_rest_changes_nothing() {
    let lib = library();
    let walk = lib.clip("walk").unwrap();
    let mut pose = lib.sample(walk, 0.3);
    let before = pose.clone();
    add(&mut pose, &lib.rig.rest.clone(), &lib.rig.rest, 1.0);
    assert!(same(&pose, &before));
}

#[test]
fn continue_keeps_the_action_showing_and_is_nothing_alone() {
    let lib = library();
    let mut anim = Animator::new(&lib);
    let cont = Action { kind: ActionKind::Continue, phase: Phase::FollowThrough, progress: Some(0.5) };
    anim.update(&lib, &Drive { dt: 0.016, action: Some(cont), ..Default::default() });
    assert!(anim.action_time().is_none(), "nothing to continue");
    let cast = Action { kind: ActionKind::Cast { slot: 0, variant: 0 }, phase: Phase::Windup, progress: Some(1.0) };
    anim.update(&lib, &Drive { dt: 0.016, action: Some(cast), ..Default::default() });
    anim.update(&lib, &Drive { dt: 0.016, action: Some(cont), ..Default::default() });
    let (clip, t) = anim.action_time().unwrap();
    let c = &lib.clips[clip];
    assert!((t - (c.fire() + 0.5 * (c.end() - c.fire()))).abs() < 1e-6, "the cast's follow-through, halfway");
}

fn vesper() -> Library {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../art/champions/old/vesper/export/vesper.glb");
    mftr_pack::load_file(&path).expect("Vesper's pack loads").library
}

#[test]
fn a_dash_plays_start_travel_and_land() {
    let lib = vesper();
    let (start, travel, land) =
        (lib.clip("e_start").unwrap(), lib.clip("e_travel").unwrap(), lib.clip("e_land").unwrap());
    let mut anim = Animator::new(&lib);
    let mut seen = Vec::new();
    for i in 0..60 {
        let dashing = (5..25).contains(&i);
        anim.update(&lib, &Drive { dt: 1.0 / 60.0, dashing, ..Default::default() });
        if let Some(c) = anim.flourish_clip()
            && seen.last() != Some(&c)
        {
            seen.push(c);
        }
    }
    assert_eq!(seen, [start, travel, land], "{:?}", seen.iter().map(|c| &lib.clips[*c].name).collect::<Vec<_>>());
    assert!(anim.flourish_clip().is_none(), "the landing finished and faded");
}

#[test]
fn haste_runs_fast_and_standing_still_fidgets() {
    let lib = vesper();
    let mut a = Animator::new(&lib);
    let mut b = Animator::new(&lib);
    let (mut pa, mut pb) = (Pose::new(), Pose::new());
    for _ in 0..40 {
        pa = a.update(&lib, &Drive { dt: 0.016, speed: 450.0, ..Default::default() });
        pb = b.update(&lib, &Drive { dt: 0.016, speed: 330.0, ..Default::default() });
    }
    assert!(!same(&pa, &pb), "450 u/s isn't the 330 u/s cycle");

    let mut anim = Animator::new(&lib);
    let fidgets = [lib.clip("idle_fidget_1").unwrap(), lib.clip("idle_fidget_2").unwrap()];
    for _ in 0..(8.2 / 0.02) as usize {
        anim.update(&lib, &Drive { dt: 0.02, ..Default::default() });
    }
    assert!(anim.flourish_clip().is_some_and(|c| fidgets.contains(&c)), "a fidget after 8 s still");
    for _ in 0..5 {
        anim.update(&lib, &Drive { dt: 0.02, speed: 330.0, ..Default::default() });
    }
    assert!(anim.flourish_clip().is_none(), "moving cuts it");
}

#[test]
fn vespers_own_clips_win_over_the_shared_ones() {
    let lib = vesper();
    let c = Animator::action_clip(&lib, ActionKind::Attack { variant: 2 }).unwrap();
    assert_eq!(lib.clips[c].name, "attack_2");
    let c = Animator::action_clip(&lib, ActionKind::Cast { slot: 3, variant: 0 }).unwrap();
    assert_eq!(lib.clips[c].name, "r");
    let c = Animator::action_clip(&lib, ActionKind::Cast { slot: 4, variant: 0 }).unwrap();
    assert_eq!(lib.clips[c].name, "cast_utility", "utility spells use the shared clip");
}

#[test]
fn running_steps_twice_a_cycle_and_actions_announce_their_start() {
    // A4c: footsteps on the run's foot markers, none while dashing; one start per windup.
    let lib = vesper();
    let run = lib.clip("run").unwrap();
    let len = lib.clips[run].length;
    let mut anim = Animator::new(&lib);
    let mut steps = 0;
    for _ in 0..400 {
        anim.update(&lib, &Drive { dt: len / 100.0, speed: 330.0, ..Default::default() });
        steps += anim.events.iter().filter(|e| **e == AnimEvent::Foot).count();
    }
    assert!((7..=8).contains(&steps), "{steps} steps in 4 cycles");
    let mut dashing = 0;
    for _ in 0..200 {
        anim.update(&lib, &Drive { dt: 0.01, dashing: true, speed: 1000.0, ..Default::default() });
        dashing += anim.events.len();
    }
    assert_eq!(dashing, 0);
    let cast = Action { kind: ActionKind::Cast { slot: 0, variant: 0 }, phase: Phase::Windup, progress: Some(0.1) };
    anim.update(&lib, &Drive { dt: 0.016, action: Some(cast), ..Default::default() });
    assert_eq!(anim.events, vec![AnimEvent::Start(ActionKind::Cast { slot: 0, variant: 0 })]);
    anim.update(&lib, &Drive { dt: 0.016, action: Some(Action { progress: Some(0.3), ..cast }), ..Default::default() });
    assert!(anim.events.is_empty());
}

#[test]
fn minions_flinch_when_hit_and_finish_their_swings() {
    // A5: a hit plays the additive `flinch`; an attack whose windup ended plays on to its end
    // while the minion stands (with `finish_attacks`), instead of being cut.
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../art/minions/melee/export/melee.glb");
    let pack = mftr_pack::load_file(&path).unwrap();
    assert_eq!(pack.kind, "minion");
    let lib = pack.library;
    let mut calm = Animator::new(&lib);
    let mut hit = Animator::new(&lib);
    calm.update(&lib, &Drive { dt: 0.016, ..Default::default() });
    hit.update(&lib, &Drive { dt: 0.016, hit: true, ..Default::default() });
    let (mut a, mut b) = (Pose::new(), Pose::new());
    for _ in 0..4 {
        a = calm.update(&lib, &Drive { dt: 0.016, ..Default::default() });
        b = hit.update(&lib, &Drive { dt: 0.016, ..Default::default() });
    }
    let head = lib.rig.bone("head").unwrap();
    assert!(rot_diff(&a, &b, head) > 2.0, "the flinch tips the head back");

    let clip = lib.clip("attack_1").unwrap();
    let end = lib.clips[clip].end();
    let attack = Action { kind: ActionKind::Attack { variant: 1 }, phase: Phase::Windup, progress: None };
    for finish in [false, true] {
        let mut anim = Animator::new(&lib);
        anim.finish_attacks = finish;
        for _ in 0..10 {
            anim.update(&lib, &Drive { dt: 0.016, action: Some(attack), ..Default::default() });
        }
        let mut t = 0.0;
        while anim.action_time().is_some() && t < 2.0 {
            anim.update(&lib, &Drive { dt: 0.016, ..Default::default() });
            t += 0.016;
        }
        if finish {
            assert!(t > end - lib.clips[clip].fire() - 0.05, "the swing played out ({t:.2} s)");
        } else {
            assert!(t < 0.2, "cut within the 160 ms the upper body takes ({t:.2} s)");
        }
    }
}

#[test]
fn a_champion_standing_there_ends_the_blow_that_landed_and_walking_cuts_it_and_a_stopped_one_never_was() {
    let lib = rook();
    let clip = lib.clip("attack_1").unwrap();
    let rest = lib.clips[clip].end() - lib.clips[clip].fire();
    let kind = ActionKind::Attack { variant: 1 };
    // How far its windup was last drawn, whether it landed, how many frames later we hear of it.
    for (upto, landed, late, speed, plays_on) in [
        (0.99, true, 0, 0.0, true),
        (0.95, true, 0, 0.0, true),
        (0.4, true, 0, 0.0, true),  // another's, quicker than its clip
        (0.95, true, 3, 0.0, true), // another's, over a bad line
        (0.95, true, 0, 330.0, false),
        (0.95, true, 3, 330.0, false),
        (0.5, false, 0, 0.0, false),
        (0.95, false, 0, 0.0, false),
        (0.99, false, 0, 0.0, false),
        (0.99, false, 0, 330.0, false),
    ] {
        let mut anim = Animator::new(&lib);
        let mut hits = 0;
        for i in 0..=10 {
            // One's own swing has its progress told, another's plays at the clip's own rate.
            let progress = (late == 0).then_some(upto * i as f32 / 10.0);
            let action = Some(Action { kind, phase: Phase::Windup, progress });
            anim.update(&lib, &Drive { dt: 0.016, action, ..Default::default() });
            hits += anim.events.iter().filter(|e| **e == AnimEvent::Fire(kind)).count();
        }
        let mut t = 0.0;
        let mut frame = 0;
        while anim.action_time().is_some() && t < 3.0 {
            anim.update(&lib, &Drive { dt: 0.016, speed, landed: landed && frame >= late, ..Default::default() });
            frame += 1;
            hits += anim.events.iter().filter(|e| **e == AnimEvent::Fire(kind)).count();
            t += 0.016;
        }
        let which = format!("{upto} {landed} {late} {speed}");
        assert_eq!(hits, usize::from(landed), "{which}: a hit is told once, and only if it landed");
        assert_eq!(t > rest - 0.05, plays_on, "{which}: {t:.2} s of {rest:.2}");
        assert!(plays_on || t < 0.25, "{which}: walking or stopping takes over at once ({t:.2} s)");
    }
}

#[test]
fn a_swing_of_ones_own_that_was_stopped_stays_stopped() {
    // The order that stopped it reached the server late: the prediction thinks for a moment, after
    // the swing is gone, that it landed.
    let lib = rook();
    let kind = ActionKind::Attack { variant: 1 };
    let mut anim = Animator::new(&lib);
    for i in 0..=10 {
        let action = Some(Action { kind, phase: Phase::Windup, progress: Some(0.095 * i as f32) });
        anim.update(&lib, &Drive { dt: 0.016, action, ..Default::default() });
    }
    for i in 0..30 {
        anim.update(&lib, &Drive { dt: 0.016, landed: i > 2, ..Default::default() });
        assert!(anim.events.is_empty());
    }
    assert!(anim.action_time().is_none());
}

#[test]
fn anothers_quick_blows_keep_up_and_a_slow_one_waits_for_its_end() {
    // Nobody is told how fast another champion attacks: the animator sees it from its swings.
    let lib = rook();
    let clip = |v: u8| &lib.clips[lib.clip(&format!("attack_{v}")).unwrap()];
    for (windup, every) in [(8, 28), (60, 150)] {
        let mut anim = Animator::new(&lib);
        for swing in 0..5u8 {
            let variant = swing % 4 + 1;
            let kind = ActionKind::Attack { variant };
            for i in 0..every {
                let action = (i < windup).then_some(Action { kind, phase: Phase::Windup, progress: None });
                let before = anim.action_time();
                anim.update(&lib, &Drive { dt: 0.016, action, landed: i >= windup, ..Default::default() });
                let told: Vec<_> = anim.events.iter().filter(|e| matches!(e, AnimEvent::Fire(_))).collect();
                assert_eq!(told.len(), usize::from(i == windup), "swing {swing}, frame {i}: the blow falls when told");
                if i == windup && swing > 0 {
                    let short = clip(variant).fire() - before.unwrap().1;
                    assert!(short < 0.1, "swing {swing} was wound up when it fell ({short:.2} s short)");
                }
            }
            if let Some((_, t)) = anim.action_time().filter(|_| swing > 1) {
                assert!(clip(variant).end() - t < 0.1, "swing {swing} was over when the next began");
            }
        }
    }
}

fn rook() -> Library {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../art/champions/old/rook/export/rook.glb");
    mftr_pack::load_file(&path).expect("Rook's pack loads").library
}

#[test]
fn actions_announce_their_fire_once_even_when_cut_at_the_windup_or_instant() {
    // A6: `Fire` when an action passes its `fire` marker: the moment a melee blow lands.
    let lib = rook();
    let fires = |anim: &Animator| anim.events.iter().filter(|e| matches!(e, AnimEvent::Fire(_))).count();
    let attack = ActionKind::Attack { variant: 1 };
    let mut anim = Animator::new(&lib);
    let mut n = 0;
    for i in 0..=10 {
        let action = Action { kind: attack, phase: Phase::Windup, progress: Some(i as f32 / 10.0) };
        anim.update(&lib, &Drive { dt: 0.04, action: Some(action), ..Default::default() });
        n += fires(&anim);
    }
    for _ in 0..10 {
        let action = Action { kind: attack, phase: Phase::FollowThrough, progress: Some(0.5) };
        anim.update(&lib, &Drive { dt: 0.04, action: Some(action), ..Default::default() });
        n += fires(&anim);
    }
    assert_eq!(n, 1, "one blow, one fire");

    // A cast whose follow-through is skipped (the caster walks on) still fired at its windup's end.
    let cleave = ActionKind::Cast { slot: 0, variant: 0 };
    let mut anim = Animator::new(&lib);
    for i in 0..10 {
        let action = Action { kind: cleave, phase: Phase::Windup, progress: Some(i as f32 / 10.0 + 0.05) };
        anim.update(&lib, &Drive { dt: 0.02, action: Some(action), ..Default::default() });
    }
    anim.update(&lib, &Drive { dt: 0.02, speed: 340.0, ..Default::default() });
    assert_eq!(anim.events, vec![AnimEvent::Fire(cleave)]);

    // An instant cast (Counter-Toll) pulses: its clip plays from `fire` and fires in the next update.
    let wind = ActionKind::Cast { slot: 1, variant: 0 };
    let mut anim = Animator::new(&lib);
    anim.pulse(&lib, wind);
    anim.update(&lib, &Drive { dt: 0.016, ..Default::default() });
    assert_eq!(anim.events, vec![AnimEvent::Fire(wind)]);
    let clip = lib.clip("w").unwrap();
    assert!(anim.action_time().is_some_and(|(c, t)| c == clip && t >= lib.clips[clip].fire()));
    for _ in 0..120 {
        anim.update(&lib, &Drive { dt: 0.016, ..Default::default() });
    }
    assert!(anim.action_time().is_none(), "the pulse played out and blended away");
}

#[test]
fn a_kit_with_several_dashes_plays_each_ones_clips() {
    // A10: a kit may have a dash on every key; the drive's slot picks the set. (No official one has
    // two today: Shade's Veil Step stands in for the others under their names.)
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../art/champions/old/shade/export/shade.glb");
    let mut lib = mftr_pack::load_file(&path).unwrap().library;
    for slot in ["q", "r"] {
        for part in ["start", "travel", "land"] {
            let mut clip = lib.clips[lib.clip(&format!("e_{part}")).unwrap()].clone();
            clip.name = format!("{slot}_{part}");
            lib.clips.push(clip);
        }
    }
    for (slot, name) in [(0u8, "q_start"), (2, "e_start"), (3, "r_start")] {
        let mut anim = Animator::new(&lib);
        anim.update(&lib, &Drive { dt: 0.016, ..Default::default() });
        anim.update(&lib, &Drive { dt: 0.016, dashing: true, dash_slot: Some(slot), ..Default::default() });
        let playing = anim.flourish_clip().map(|c| lib.clips[c].name.clone());
        assert_eq!(playing.as_deref(), Some(name), "slot {slot}");
    }
}

#[test]
fn a_new_clip_takes_over_without_a_pop() {
    // D84: from a run into a full-body swing, no bone jumps, and the swing is its own by `fire`.
    let lib = rook();
    let mut anim = Animator::new(&lib);
    let run = Drive { dt: 1.0 / 60.0, speed: 330.0, ..Default::default() };
    let mut last = Pose::new();
    for _ in 0..60 {
        last = anim.update(&lib, &run);
    }
    let swing = |p| Action { kind: ActionKind::Attack { variant: 1 }, phase: Phase::Windup, progress: Some(p) };
    let clip = lib.clip("attack_1").unwrap();
    let bones = ["thigh_l", "thigh_r", "spine_01", "upperarm_l", "upperarm_r"].map(|n| lib.rig.bone(n).unwrap());
    let raw = bones.iter().map(|&b| rot_diff(&last, &lib.sample(clip, 0.0), b)).fold(0.0, f32::max);
    let first = anim.update(&lib, &Drive { action: Some(swing(0.0)), ..run });
    let shown = bones.iter().map(|&b| rot_diff(&last, &first, b)).fold(0.0, f32::max);
    assert!(raw > 25.0 && shown < 0.35 * raw, "a cut would jump {raw:.0} degrees, this moved {shown:.0}");
    // Even a windup of 5 frames strikes with its own pose.
    let mut pose = Pose::new();
    for i in 1..=5 {
        pose = anim.update(&lib, &Drive { action: Some(swing(i as f32 / 5.0)), ..run });
    }
    let fire = lib.sample(clip, lib.clips[clip].fire());
    assert!(bones.iter().all(|&b| rot_diff(&pose, &fire, b) < 0.1), "the blow lands as authored");
}

#[test]
fn a_runner_leans_into_a_turn_and_straightens() {
    let lib = library();
    let mut anim = Animator::new(&lib);
    let run = Drive { dt: 1.0 / 60.0, speed: 330.0, ..Default::default() };
    for _ in 0..120 {
        anim.update(&lib, &run);
    }
    let straight = anim.update(&lib, &run);
    assert!(rot_diff(&straight, &lib.rig.rest, 0) < 0.1, "upright on a straight run");
    // A quarter turn to the left in two frames.
    for _ in 0..2 {
        anim.update(&lib, &Drive { turn: 47.0, ..run });
    }
    let mut most = 0.0f32;
    for _ in 0..12 {
        most = most.max(rot_diff(&anim.update(&lib, &run), &lib.rig.rest, 0));
    }
    assert!((2.0..8.1).contains(&most), "leaned {most:.1} degrees");
    for _ in 0..120 {
        anim.update(&lib, &run);
    }
    assert!(rot_diff(&anim.update(&lib, &run), &lib.rig.rest, 0) < 0.1, "and came back up");
}

#[test]
fn four_attacks_chain_only_where_a_pack_has_them() {
    let name = |lib: &Library, v| {
        let c = Animator::action_clip(lib, ActionKind::Attack { variant: v }).unwrap();
        lib.clips[c].name.clone()
    };
    // The counter's low two bits: 1, 2, 3, 0, …
    assert_eq!([1, 2, 3, 0].map(|v| name(&rook(), v)), ["attack_1", "attack_2", "attack_3", "attack_4"]);
    assert_eq!([1, 2, 3, 0].map(|v| name(&vesper(), v)), ["attack_1", "attack_2", "attack_1", "attack_2"]);
}

/// An instant cast in the middle of an attack's follow-through (Counter-Toll after a swing) plays
/// out, and the swing doesn't land a second time.
#[test]
fn a_pulse_during_a_follow_through_plays_out_and_fires_nothing_twice() {
    let lib = library();
    let mut anim = Animator::new(&lib);
    let attack = ActionKind::Attack { variant: 1 };
    let cast = ActionKind::Cast { slot: 4, variant: 0 };
    let drive = |phase, progress| Drive {
        dt: 1.0 / 60.0,
        action: Some(Action { kind: attack, phase, progress: Some(progress) }),
        ..Default::default()
    };
    for i in 0..=20 {
        anim.update(&lib, &drive(Phase::Windup, i as f32 / 20.0));
    }
    anim.update(&lib, &drive(Phase::FollowThrough, 0.1));
    anim.pulse(&lib, cast);
    let mut fired = Vec::new();
    for i in 0..60 {
        anim.update(&lib, &drive(Phase::FollowThrough, 0.1 + i as f32 / 70.0));
        if i == 3 {
            let clip = anim.action_time().unwrap().0;
            assert_ne!(Some(clip), lib.clip("attack_1"), "the cast isn't cut off");
        }
        fired.extend(anim.events.iter().copied().filter(|e| matches!(e, AnimEvent::Fire(_))));
    }
    assert_eq!(fired, vec![AnimEvent::Fire(cast)]);
}

fn docker() -> Library {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../art/library/docker/export/docker.glb");
    mftr_pack::load_file(&path).expect("the docker's pack loads").library
}

#[test]
fn empty_hands_have_a_stance_of_their_own_and_no_snap_into_it() {
    let lib = docker();
    for speed in [0.0, 330.0] {
        let mut anim = Animator::new(&lib);
        let own = |bare: bool| if bare { ["idle_bare", "run_bare"] } else { ["idle", "run"] };
        let mut was: Option<Pose> = None;
        for i in 0..180 {
            let bare = (60..120).contains(&i);
            let pose = anim.update(&lib, &Drive { dt: 1.0 / 60.0, speed, bare, ..Default::default() });
            if let Some(w) = &was {
                let most = (0..pose.len()).map(|b| rot_diff(w, &pose, b)).fold(0.0f32, f32::max);
                assert!(most < 40.0, "{speed} u/s, frame {i}: a bone jumps {most} degrees");
            }
            was = Some(pose);
        }
        for bare in [false, true] {
            for name in own(bare) {
                assert!(lib.clip(name).is_some(), "{name}");
            }
        }
    }
    // Standing at length with them empty, she doesn't toss an anchor she hasn't got.
    let mut anim = Animator::new(&lib);
    for _ in 0..600 {
        anim.update(&lib, &Drive { dt: 0.02, bare: true, ..Default::default() });
        assert!(anim.flourish_clip().is_none());
    }
    // A pack without such clips is never the wiser.
    let lib = vesper();
    let (mut a, mut b) = (Animator::new(&lib), Animator::new(&lib));
    for _ in 0..40 {
        let held = a.update(&lib, &Drive { dt: 0.016, ..Default::default() });
        assert!(same(&held, &b.update(&lib, &Drive { dt: 0.016, bare: true, ..Default::default() })));
    }
}

#[test]
fn a_blow_ends_with_the_hands_it_began_with() {
    let lib = docker();
    let name = |variant| lib.clips[Animator::action_clip(&lib, ActionKind::Attack { variant }).unwrap()].name.as_str();
    assert_eq!([1, 2, 3, 4].map(name), ["attack_1", "attack_2", "attack_3", "attack_4"]);
    assert_eq!(
        [1, 2, 3, 4].map(|v| name(v | BARE_BLOW)),
        ["attack_1_bare", "attack_2_bare", "attack_3_bare", "attack_4_bare"]
    );
    // The anchor leaves her hands in the middle of a blow: she finishes it, with one start and one hit.
    let mut anim = Animator::new(&lib);
    let mut told = Vec::new();
    for i in 0..60 {
        let bare = i >= 20;
        let variant = 1 | if bare { BARE_BLOW } else { 0 };
        let (phase, p) =
            if i < 32 { (Phase::Windup, i as f32 / 32.0) } else { (Phase::FollowThrough, (i - 32) as f32 / 76.0) };
        let action = Some(Action { kind: ActionKind::Attack { variant }, phase, progress: Some(p) });
        anim.update(&lib, &Drive { dt: 1.0 / 60.0, bare, action, ..Default::default() });
        told.extend(anim.events.iter().copied());
        assert_eq!(lib.clips[anim.action_time().unwrap().0].name, "attack_1", "frame {i}");
    }
    let armed = ActionKind::Attack { variant: 1 };
    assert_eq!(told.iter().filter(|e| **e == AnimEvent::Start(armed)).count(), 1, "{told:?}");
    assert_eq!(told.iter().filter(|e| **e == AnimEvent::Fire(armed)).count(), 1, "{told:?}");
}
