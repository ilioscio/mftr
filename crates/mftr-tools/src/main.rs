//! mftr-tools: developer CLI.
//!
//!   mftr-tools netlab [--profile NAME|all] [--clients N] [--seconds S] [--warmup S] [--seed N] [--fps F]
//!                     [--scenario empty|minions|dodge|duel] [--no-proxies] [--reaction S]
//!   mftr-tools loadtest [--mode aram|mayhem|hyper|classic] [--matches N,N...] [--humans N] [--workers N,N...] [--seconds S] [--watch] [--runs N] [--champion-file FILE,...] [--team NAME,...]
//!   mftr-tools bot --server HOST:PORT [--queue MODE[-coop]] [--profile NAME] [--seconds S] [--seed N] [--duel] [--champion NAME]
//!
//!   mftr-tools blind-report FILE.tsv...
//!   mftr-tools pack validate FILE.glb|FILE.champion.ron|DIR...
//!   mftr-tools sfx build [sounds.ron|DIR...] [--threads N]   (default: art; doc 26)
//!   mftr-tools sfx report [--art DIR] [--filter TEXT]        (each built sound, measured)
//!   mftr-tools sfx mask [--art DIR]                          (what covers the cues that matter)
//!   mftr-tools sfx wav --out DIR [--art DIR] [--filter TEXT]
//!   mftr-tools sfx page --out FILE.html [--art DIR] [--old DIR]   (a page to listen to them all)
//!   mftr-tools sfx shorten DIR      (a packaged copy's sounds, without their repeated headers: 26 §4)
//!   mftr-tools sfx openings         (writes those headers for mftr-pack, after a new Vorbis encoder)
//!   mftr-tools map svg open|arena|bridge|crossroads|FILE.mftrmap   (an SVG of the layout, on stdout)
//!   mftr-tools release-key FILE        (a new release key: private half into FILE, public half printed)
//!   mftr-tools release-manifest DIR    (latest.json + .sig beside the client archives; key in MFTR_RELEASE_KEY)
//!
//! Profiles: perfect, lan, good, typical, mid, rough, awful.

use mftr_net::conditioner::LinkProfile;
use mftr_server::Scenario;
use mftr_tools::report::Summary;
use mftr_tools::{bot, netlab};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let get = |flag: &str| args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1)).cloned();
    let num = |flag: &str, default: f64| get(flag).map(|v| v.parse::<f64>().expect("number")).unwrap_or(default);
    let profiles = |default: &str| -> Vec<LinkProfile> {
        let name = get("--profile").unwrap_or_else(|| default.to_string());
        if name == "all" {
            LinkProfile::ALL.to_vec()
        } else {
            vec![LinkProfile::by_name(&name).unwrap_or_else(|| panic!("unknown profile {name}"))]
        }
    };

    match args.first().map(String::as_str) {
        Some("netlab") => {
            println!("{}", Summary::header());
            for profile in profiles("all") {
                let cfg = netlab::LabConfig {
                    champions: &[],
                    profile,
                    clients: num("--clients", 10.0) as usize,
                    seconds: num("--seconds", 60.0),
                    seed: num("--seed", 1.0) as u64,
                    fps: num("--fps", 144.0),
                    warmup: num("--warmup", 10.0),
                    scenario: get("--scenario")
                        .map(|s| Scenario::by_name(&s).unwrap_or_else(|| panic!("unknown scenario {s}")))
                        .unwrap_or(Scenario::Empty),
                    proxies: !args.iter().any(|a| a == "--no-proxies"),
                    reaction: num("--reaction", 0.25),
                    margin_override: get("--margin-override").map(|v| v.parse::<f64>().expect("seconds")),
                    // `--augments 24,25,26`: every champion holds these (stress runs).
                    augments: get("--augments").map(|v| {
                        let mut held = [0u8; mftr_sim::augments::SLOTS];
                        for (slot, id) in held.iter_mut().zip(v.split(',')) {
                            *slot = id.trim().parse().expect("augment id");
                        }
                        held
                    }),
                    map: None,
                };
                let r = netlab::run(&cfg);
                println!(
                    "{}   ticks {} hash {:#018x}  fog: {} withheld, {} leaked  tick {:.3} ms (max {:.3})",
                    r.summary.row(),
                    r.server_ticks,
                    r.server_hash,
                    r.fog_hidden,
                    r.fog_violations,
                    r.tick_ms_mean,
                    r.tick_ms_max
                );
                if matches!(
                    cfg.scenario,
                    Scenario::DodgeRig
                        | Scenario::Duel
                        | Scenario::Aram
                        | Scenario::Mayhem
                        | Scenario::Hyper
                        | Scenario::Classic
                ) {
                    println!("{}", r.summary.dodge_row());
                }
                if matches!(
                    cfg.scenario,
                    Scenario::Duel | Scenario::Aram | Scenario::Mayhem | Scenario::Hyper | Scenario::Classic
                ) {
                    println!("{}", r.summary.duel_row());
                }
            }
        }
        Some("items") => mftr_tools::itembalance::print(),
        Some("botmatch") => {
            // 17 §11: server bots play whole matches; the replays must re-simulate exactly.
            let scenario = if args.iter().any(|a| a == "--horde") {
                Scenario::Horde
            } else if args.iter().any(|a| a == "--classic") {
                Scenario::Classic
            } else if args.iter().any(|a| a == "--hyper") {
                Scenario::Hyper
            } else if args.iter().any(|a| a == "--mayhem") {
                Scenario::Mayhem
            } else {
                Scenario::Aram
            };
            let tier = |flag: &str| {
                get(flag).map(|t| mftr_server::Tier::by_name(&t).unwrap_or_else(|| panic!("unknown tier {t}")))
            };
            let both = tier("--tier").unwrap_or(mftr_server::Tier::Veteran);
            // CR1b: champion files join the roster before `--team` names are looked up.
            for path in get("--champion-file").iter().flat_map(|p| p.split(',')) {
                if let Err(e) = mftr_pack::champion::load_file(std::path::Path::new(path.trim())) {
                    eprintln!("{e}");
                    std::process::exit(2);
                }
            }
            let team: Vec<_> = get("--team")
                .map(|names| {
                    names
                        .split(',')
                        .map(|name| {
                            mftr_sim::ChampionId::by_name(name.trim())
                                .unwrap_or_else(|| panic!("unknown champion {name}"))
                        })
                        .collect()
                })
                .unwrap_or_default();
            let cfg = mftr_tools::botmatch::BotmatchConfig {
                scenario,
                seed: num("--seed", 1.0) as u64,
                seeds: num("--seeds", 1.0) as u64,
                minutes: num("--minutes", 40.0),
                team,
                tiers: [tier("--blue").unwrap_or(both), tier("--red").unwrap_or(both)],
                replay: get("--replay"),
                trace: get("--trace").map(|p| p.parse().expect("--trace PLAYER")),
                trace_falls: args.iter().any(|a| a == "--trace-falls"),
                items: args.iter().any(|a| a == "--items"),
                shuffle_builds: args.iter().any(|a| a == "--shuffle-builds"),
            };
            if !mftr_tools::botmatch::run(&cfg) {
                std::process::exit(1);
            }
        }
        Some("league") => {
            // CR7 (20 §9.3): random champions within the budget, in bot matches.
            let cfg = mftr_tools::league::LeagueConfig {
                champions: num("--champions", 20.0) as usize,
                matches: num("--matches", 20.0) as usize,
                minutes: num("--minutes", 25.0),
                seed: num("--seed", 1.0) as u64,
                log: get("--log"),
                match_seed: get("--match-seed").and_then(|s| s.parse().ok()),
                calibrate: num("--calibrate", 0.0) as usize,
                calibrate_matches: num("--calibrate-matches", 100.0) as usize,
            };
            mftr_tools::league::run(&cfg);
        }
        Some("loadtest") => {
            // 13 §8: many matches in one hub, in process; what a server spends per match.
            let scenario = match get("--mode").as_deref() {
                None | Some("aram") => Scenario::Aram,
                Some(name) => Scenario::by_name(name).unwrap_or_else(|| panic!("unknown mode {name}")),
            };
            let list = |name: &str, default: Vec<usize>| -> Vec<usize> {
                get(name).map_or(default, |w| w.split(',').map(|n| n.parse().expect("N[,N...]")).collect())
            };
            let champion_files: Vec<String> = get("--champion-file")
                .iter()
                .flat_map(|p| p.split(','))
                .map(|p| std::fs::read_to_string(p.trim()).unwrap_or_else(|e| panic!("{p}: {e}")))
                .collect();
            let lineup: Vec<mftr_sim::ChampionId> = get("--team")
                .iter()
                .flat_map(|t| t.split(','))
                .map(|n| mftr_sim::ChampionId::by_name(n).unwrap_or_else(|| panic!("--team: no champion {n}")))
                .collect();
            let watch = args.iter().any(|a| a == "--watch");
            if watch || get("--runs").is_some() {
                let cfg = mftr_tools::loadtest::LoadConfig {
                    matches: 1,
                    humans: num("--humans", 10.0) as usize,
                    scenario,
                    seconds: num("--seconds", 30.0),
                    workers: 1,
                    seed: num("--seed", 1.0) as u64,
                    watch,
                    champion_files,
                    lineup,
                };
                println!("{}", mftr_tools::loadtest::repeat(&cfg, num("--runs", 3.0) as usize));
                return;
            }
            println!("{}", mftr_tools::loadtest::LoadResult::header());
            for m in list("--matches", vec![1, 4, 16]) {
                for w in list("--workers", vec![1]) {
                    let r = mftr_tools::loadtest::run(&mftr_tools::loadtest::LoadConfig {
                        matches: m,
                        humans: num("--humans", 10.0) as usize,
                        scenario,
                        seconds: num("--seconds", 30.0),
                        workers: w,
                        seed: num("--seed", 1.0) as u64,
                        watch,
                        champion_files: champion_files.clone(),
                        lineup: lineup.clone(),
                    });
                    println!("{}", r.row(w));
                }
            }
        }
        Some("size-report") => {
            // M2 slice 6: sizes of what we ship against their budgets (exit 1 when over).
            let package = get("--client-package").map(std::path::PathBuf::from);
            let items = mftr_tools::size::report(std::path::Path::new("."), package.as_deref());
            print!("{}", mftr_tools::size::table(&items));
            if items.iter().any(|i| i.over()) {
                std::process::exit(1);
            }
        }
        Some("release-key") => {
            // A new release key: the private half into FILE (for the MFTR_RELEASE_KEY secret),
            // the public half printed (for mftr_client::update::RELEASE_KEY).
            let path = args.get(1).expect("release-key FILE");
            match mftr_tools::release::new_key(std::path::Path::new(path)) {
                Ok(public) => println!("{public}"),
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(1);
                }
            }
        }
        Some("release-manifest") => {
            // The release workflow: latest.json and its signature beside the client archives,
            // signed with the key in MFTR_RELEASE_KEY.
            let dir = std::path::Path::new(args.get(1).expect("release-manifest DIR"));
            let secret = std::env::var("MFTR_RELEASE_KEY").unwrap_or_default();
            if secret.trim().is_empty() {
                eprintln!(
                    "MFTR_RELEASE_KEY is not set (the release key's private half, from `mftr-tools release-key`)"
                );
                std::process::exit(1);
            }
            match mftr_tools::release::write(dir, &secret) {
                Ok(m) => {
                    println!("latest.json for {} (protocol {}):", m.version, m.protocol);
                    for a in &m.assets {
                        println!("  {}  {} bytes  sha256 {}", a.name, a.size, a.sha256);
                    }
                }
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(1);
                }
            }
        }
        Some("replay") => {
            // Re-simulate a replay file and check its hashes.
            let path = args.get(1).expect("replay FILE");
            let text = std::fs::read_to_string(path).expect("read replay");
            let replay = mftr_server::Replay::from_text(&text).unwrap_or_else(|e| panic!("{path}: {e}"));
            let check = replay.verify();
            println!(
                "{} ticks, {} hashes checked, final hash {:016x}",
                check.ticks, check.hashes_checked, check.final_hash
            );
            if let Some((t, a, b)) = check.mismatch {
                println!("MISMATCH at tick {}: recorded {a:016x}, re-simulated {b:016x}", t.0);
                std::process::exit(1);
            }
            println!("all hashes match");
        }
        Some("bot") => {
            let cfg = bot::BotConfig {
                server: get("--server").expect("--server HOST:PORT required"),
                profile: profiles("perfect")[0],
                seconds: num("--seconds", 30.0),
                seed: num("--seed", 1.0) as u64,
                fps: num("--fps", 144.0),
                duel: args.iter().any(|a| a == "--duel"),
                champion: get("--champion")
                    .map(|c| mftr_sim::ChampionId::by_name(&c).unwrap_or_else(|| panic!("unknown champion {c}"))),
                queue: get("--queue"),
            };
            match bot::run(&cfg) {
                Ok(s) => {
                    println!("{}", Summary::header());
                    println!("{}", s.row());
                }
                Err(e) => {
                    eprintln!("bot failed: {e}");
                    std::process::exit(1);
                }
            }
        }
        Some("blind-report") => {
            let mut records = Vec::new();
            for path in &args[1..] {
                let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{path}: {e}"));
                records.extend(text.lines().filter_map(mftr_client::blind::BlindRecord::from_tsv));
            }
            print!("{}", mftr_tools::report::blind_report(&records));
        }
        Some("pack") if args.get(1).map(String::as_str) == Some("validate") => {
            // A1 (10 §8.4): every `<id>.glb` given, or found under a given directory, with its
            // `<id>.anims.ron` sidecar. Exits non-zero on any error.
            let mut files = Vec::new();
            for arg in &args[2..] {
                let path = std::path::Path::new(arg);
                if path.is_dir() {
                    collect_glbs(path, &mut files);
                } else {
                    files.push(path.to_path_buf());
                }
            }
            if files.is_empty() {
                eprintln!("usage: mftr-tools pack validate FILE.glb|FILE.champion.ron|DIR...");
                std::process::exit(2);
            }
            let mut errors = 0;
            for f in &files {
                let report = if mftr_pack::champion::is_champion_file(f) {
                    mftr_pack::champion::validate_file(f)
                } else {
                    mftr_pack::validate_file(f)
                };
                println!("{}", f.display());
                for line in &report.summary {
                    println!("  {line}");
                }
                for finding in &report.findings {
                    println!("  {finding}");
                }
                println!("  {} errors, {} warnings", report.errors(), report.warnings());
                errors += report.errors();
            }
            if errors > 0 {
                std::process::exit(1);
            }
        }
        Some("wardrobe") if args.get(1).map(String::as_str) == Some("check") => {
            // The wardrobe's QA harness (22 §4.8): every item, and each layered pair, on every
            // humanoid base at neutral and at each body slider's ends. Exits non-zero when one
            // has skin poking through.
            let art = std::path::PathBuf::from(args.get(2).map(String::as_str).unwrap_or("art"));
            let c = match mftr_forge::Catalog::load(&art) {
                Ok(c) => c,
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(1);
                }
            };
            let rows = mftr_forge::wardrobe::check(&c);
            let mut failed = 0;
            println!("{:<26} {:<44} {:<22} {:>5} {:>5} {:>6}", "base", "outfit", "body", "poke", "gaps", "verts");
            for r in &rows {
                let bad = r.fit.poke > mftr_forge::wardrobe::POKE_MAX;
                failed += bad as usize;
                println!(
                    "{:<26} {:<44} {:<22} {:>5} {:>5} {:>6}{}",
                    r.base,
                    r.outfit.join(" + "),
                    r.body,
                    r.fit.poke,
                    r.fit.gaps,
                    r.fit.item_vertices,
                    if bad { "  FAIL" } else { "" }
                );
            }
            println!("{} checks, {failed} failed", rows.len());
            if failed > 0 {
                std::process::exit(1);
            }
        }
        Some("sfx") => {
            if let Err(e) = sfx(&args[1..], &get) {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
        Some("map") if args.get(1).map(String::as_str) == Some("svg") => {
            // A map's layout, for design review: `mftr-tools map svg crossroads > crossroads.svg`.
            // A built-in map by name, or a map file (`*.mftrmap`), its problems on stderr.
            let name = args.get(2).map(String::as_str).unwrap_or("crossroads");
            let map = match mftr_tools::mapsvg::by_name(name) {
                Some(id) => id.build(),
                None => {
                    let text = std::fs::read_to_string(name).unwrap_or_else(|e| panic!("{name}: {e}"));
                    let spec = mftr_sim::mapspec::MapSpec::parse(&text).unwrap_or_else(|e| panic!("{name}: {e}"));
                    for p in mftr_sim::mapspec::problems(&spec) {
                        eprintln!("problem: {p}");
                    }
                    mftr_sim::mapspec::build(&spec, mftr_sim::map::MapId::Custom)
                }
            };
            print!("{}", mftr_tools::mapsvg::render(&map));
        }
        _ => {
            eprintln!("usage: mftr-tools netlab [--profile NAME|all] [--clients N] [--seconds S] [--seed N]");
            eprintln!(
                "       mftr-tools loadtest [--mode aram|mayhem|hyper|classic] [--matches N,N...] [--humans N] [--workers N,N...] [--seconds S] [--watch] [--runs N] [--champion-file FILE,...] [--team NAME,...]
       mftr-tools bot --server HOST:PORT [--queue MODE[-coop]] [--profile NAME] [--seconds S] [--seed N] [--duel] [--champion NAME]"
            );
            eprintln!("       mftr-tools blind-report FILE.tsv...");
            eprintln!(
                "       mftr-tools botmatch [--horde|--mayhem|--hyper|--classic] [--champion-file FILE.champion.ron,...] [--team NAME,...] [--seed N] [--seeds N] [--minutes N] [--items] [--shuffle-builds] [--tier|--blue|--red recruit|veteran|elite|nightmare|legacy]"
            );
            eprintln!("       mftr-tools pack validate FILE.glb|FILE.champion.ron|DIR...");
            eprintln!(
                "       mftr-tools sfx build [sounds.ron|DIR...] | report [--filter TEXT] | mask | wav --out DIR | page --out FILE | shorten DIR | openings"
            );
            eprintln!("       mftr-tools map svg open|arena|bridge|crossroads");
            eprintln!("       mftr-tools release-key FILE");
            eprintln!("       mftr-tools release-manifest DIR");
            std::process::exit(2);
        }
    }
}

/// The sound commands (doc 26).
fn sfx(args: &[String], get: &dyn Fn(&str) -> Option<String>) -> Result<(), String> {
    use std::path::Path;
    let art = get("--art").unwrap_or_else(|| "art".into());
    let filter = get("--filter").unwrap_or_default();
    let write = |path: &str, text: &str| std::fs::write(path, text).map_err(|e| format!("{path}: {e}"));
    match args.first().map(String::as_str) {
        Some("build") => {
            let threads = get("--threads").and_then(|t| t.parse().ok()).unwrap_or(3);
            let mut roots: Vec<&str> = Vec::new();
            let mut rest = args[1..].iter();
            while let Some(a) = rest.next() {
                if a == "--threads" {
                    rest.next();
                } else {
                    roots.push(a)
                }
            }
            if roots.is_empty() {
                roots.push("art");
            }
            let mut recipes = Vec::new();
            for r in roots.into_iter().map(Path::new) {
                if r.is_dir() { mftr_tools::sfx::find_recipes(r, &mut recipes) } else { recipes.push(r.to_path_buf()) }
            }
            let (mut bytes, mut flawed) = (0, 0);
            for r in &recipes {
                let b = mftr_tools::sfx::build(r, threads)?;
                bytes += b.bytes;
                flawed += b.notes.len();
                println!(
                    "{}: {} sounds, {:.0} s, {:.0} KB",
                    b.binding.display(),
                    b.sounds,
                    b.seconds,
                    b.bytes as f32 / 1e3
                );
                b.notes.iter().for_each(|n| println!("  {n}"));
            }
            println!("{:.2} MB in all, {flawed} to look at", bytes as f32 / 1e6);
            Ok(())
        }
        Some("report") => {
            print!("{}", mftr_tools::sfx::report(Path::new(&art), &filter)?);
            Ok(())
        }
        Some("mask") => {
            let mut recipes = Vec::new();
            mftr_tools::sfx::find_recipes(Path::new(&art), &mut recipes);
            for (name, by, share) in mftr_tools::sfx::masking(&recipes)? {
                println!("{:3.0}% of {name} covered by {by}", share * 100.0);
            }
            Ok(())
        }
        Some("wav") => {
            let out = get("--out").ok_or("sfx wav needs --out DIR")?;
            println!("{} files", mftr_tools::sfx::wavs(Path::new(&art), &filter, Path::new(&out))?);
            Ok(())
        }
        Some("page") => {
            let out = get("--out").ok_or("sfx page needs --out FILE.html")?;
            let old = get("--old");
            write(&out, &mftr_tools::sfx::page(Path::new(&art), old.as_deref().map(Path::new))?)?;
            println!("{out}");
            Ok(())
        }
        Some("shorten") => {
            let dir = args.get(1).ok_or("sfx shorten needs the packaged copy's DIR")?;
            // Never the repository's own sounds: those stay files any program can open.
            if Path::new(dir).join("audio/game/sounds.ron").exists() {
                return Err(format!("{dir} has the recipes in it: shorten a packaged copy, not the sources"));
            }
            let (n, before, after) = mftr_tools::sfx::shorten(Path::new(dir))?;
            if n == 0 {
                return Err(format!("no sounds in {dir}"));
            }
            println!("{n} sounds shortened: {:.2} MB to {:.2} MB", before as f32 / 1e6, after as f32 / 1e6);
            Ok(())
        }
        Some("openings") => mftr_tools::sfx::openings(Path::new("crates/mftr-pack/src/openings")),
        _ => Err("usage: mftr-tools sfx build|report|mask|wav|page|shorten|openings (see the top of main.rs)".into()),
    }
}

/// Every `.glb` under `dir`, recursively, in name order.
fn collect_glbs(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    let mut entries: Vec<_> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            collect_glbs(&p, out);
        } else if p.extension().is_some_and(|e| e == "glb") || mftr_pack::champion::is_champion_file(&p) {
            out.push(p);
        }
    }
}
