//! What one unit's animation costs per frame: `cargo run --release -p mftr-pack --example animator_cost`.

use std::{hint::black_box, path::PathBuf, time::Instant};

use mftr_pack::animator::{Action, ActionKind, Animator, Drive, Phase};

fn main() {
    let art = PathBuf::from(std::env::var("MFTR_ART").unwrap_or("art".into()));
    let lib = mftr_pack::load_file(&art.join("champions/old/rook/export/rook.glb")).expect("Rook's pack").library;
    let run = Drive { dt: 1.0 / 60.0, speed: 330.0, ..Default::default() };
    let idle = Drive { speed: 0.0, ..run };
    // Two seconds of a fight, over and over: run, two attacks, one cut short, a stun.
    let state = |f: usize| {
        let attack = |phase, p| {
            let kind = ActionKind::Attack { variant: (f / 48) as u8 };
            Drive { action: Some(Action { kind, phase, progress: Some(p) }), ..idle }
        };
        match f % 120 {
            0..36 => run,
            f @ 36..60 => attack(Phase::Windup, (f - 36) as f32 / 24.0),
            f @ 60..72 => attack(Phase::FollowThrough, (f - 60) as f32 / 24.0),
            72..90 => run,
            90..108 => Drive { stunned: true, ..idle },
            _ => idle,
        }
    };
    for name in ["run", "fight"] {
        let mut best = f64::MAX;
        for _ in 0..7 {
            let mut anim = Animator::new(&lib);
            const N: usize = 60_000;
            let start = Instant::now();
            for f in 0..N {
                let d = if name == "run" { run } else { state(f) };
                black_box(anim.advance(&lib, &d));
            }
            best = best.min(start.elapsed().as_secs_f64() / N as f64);
        }
        println!("{name}: {:.2} us per unit per frame ({} bones)", best * 1e6, lib.rig.names.len());
    }
}
