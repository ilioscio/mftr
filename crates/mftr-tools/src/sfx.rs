//! The SFX build (26, D89): renders every `sounds.ron` recipe with [`mftr_synth`], encodes the
//! takes as Ogg Vorbis and writes a pack's `export/<id>.sfx.ron` and `export/sfx/*.ogg`. The same
//! recipe gives the same bytes on the same machine, so a diff in `export/` means a real change.
//!
//! Also what stands in for ears: [`report`] measures built sounds (`sfx report`), [`page`] writes
//! one HTML file to audition them by name, old next to new (`sfx page`), and [`wavs`] exports them
//! for a sound editor (`sfx wav`).

use std::num::{NonZeroU8, NonZeroU32};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use mftr_pack::oggshort;
use mftr_pack::sfx::{SfxFile, decode_trusted, parse, source_hash};
use mftr_synth::RATE;
use mftr_synth::dsp::{Buf, db, limit, loudness};
use mftr_synth::measure;
use mftr_synth::recipe::{PEAK, Recipe, Sound, render};
use nanoserde::DeRon;

/// Vorbis quality: about 70 kbit/s mono and 110 stereo. Noise-like sounds fall apart below it.
const QUALITY: f32 = 0.35;
/// The ambience's loops: long, and heard 15 dB and more under everything else.
const LOOP_QUALITY: f32 = 0.0;

/// Encodes a sound as Ogg Vorbis with a fixed stream serial (deterministic).
pub fn encode(b: &Buf, stereo: bool, quality: f32, serial: i32) -> Result<Vec<u8>, String> {
    let rate = NonZeroU32::new(RATE).ok_or("rate")?;
    let channels = NonZeroU8::new(if stereo { 2 } else { 1 }).ok_or("channels")?;
    let mut builder = vorbis_rs::VorbisEncoderBuilder::new_with_serial(rate, channels, Vec::new(), serial);
    builder.bitrate_management_strategy(vorbis_rs::VorbisBitrateManagementStrategy::QualityVbr {
        target_quality: quality,
    });
    let mut enc = builder.build().map_err(|e| e.to_string())?;
    for i in (0..b.len()).step_by(4096) {
        let r = i..(i + 4096).min(b.len());
        if stereo {
            enc.encode_audio_block([&b.l[r.clone()], &b.r[r]]).map_err(|e| e.to_string())?;
        } else {
            enc.encode_audio_block([&b.l[r]]).map_err(|e| e.to_string())?;
        }
    }
    enc.finish().map_err(|e| e.to_string())
}

/// What one recipe produced.
pub struct Built {
    pub binding: PathBuf,
    pub sounds: usize,
    pub bytes: usize,
    pub seconds: f32,
    /// Sounds that whistle without a stated reason, and ones that can't reach their level.
    pub notes: Vec<String>,
}

struct Take {
    name: String,
    volume: f32,
    ogg: Vec<u8>,
    seconds: f32,
    note: Option<String>,
}

/// The names a sound's takes go by.
fn take_names(s: &Sound) -> Vec<String> {
    if s.takes <= 1 { vec![s.name.clone()] } else { (1..=s.takes).map(|k| format!("{}_{k}", s.name)).collect() }
}

fn make(s: &Sound, take: u32, name: String) -> Result<Take, String> {
    let mut b = render(s, take)?;
    let mut has = loudness(&b);
    // The binding's volume only turns down. A short, spiky sound asked to be louder than its peak
    // allows is pushed into the limiter, up to 8 dB.
    let push = (s.level - has).clamp(0.0, 8.0);
    if push > 0.0 {
        b.scale(db(push));
        limit(&mut b, PEAK);
        has = loudness(&b);
    }
    let volume = db(s.level - has);
    let mut note = None;
    if volume > 1.12 {
        note = Some(format!("{name}: {:.1} dB short of its level", s.level - has));
    }
    let m = measure::report(&b);
    if s.sings.is_none() && (m.whistles() || m.beeps()) {
        note = Some(format!("{name} whistles or beeps: {}", m.line()));
    }
    let serial = name.bytes().fold(0x4d46_i32, |h, c| h.wrapping_mul(31).wrapping_add(i32::from(c)));
    let ogg = encode(&b, s.stereo, if s.looped.is_some() { LOOP_QUALITY } else { QUALITY }, serial)?;
    Ok(Take { name, volume: volume.min(1.0), ogg, seconds: b.len() as f32 / RATE as f32, note })
}

/// Builds the recipe at `recipe` (a `sounds.ron`) into `<dir>/export/`, on `threads` threads.
pub fn build(recipe: &Path, threads: usize) -> Result<Built, String> {
    let text = std::fs::read_to_string(recipe).map_err(|e| format!("{}: {e}", recipe.display()))?;
    let r = Recipe::deserialize_ron(&text).map_err(|e| format!("{}: {e}", recipe.display()))?;
    let export = recipe.parent().unwrap_or(Path::new(".")).join("export");
    let out_dir = export.join("sfx");
    std::fs::create_dir_all(&out_dir).map_err(|e| e.to_string())?;
    let jobs: Vec<(usize, u32, String)> = r
        .sounds
        .iter()
        .enumerate()
        .flat_map(|(i, s)| take_names(s).into_iter().enumerate().map(move |(k, n)| (i, k as u32, n)))
        .collect();
    let next = AtomicUsize::new(0);
    let mut takes: Vec<(usize, Result<Take, String>)> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads.max(1))
            .map(|_| {
                scope.spawn(|| {
                    let mut out = Vec::new();
                    loop {
                        let j = next.fetch_add(1, Ordering::Relaxed);
                        let Some((i, take, name)) = jobs.get(j) else { break out };
                        out.push((j, make(&r.sounds[*i], *take, name.clone())));
                    }
                })
            })
            .collect();
        workers.into_iter().flat_map(|w| w.join().unwrap_or_default()).collect()
    });
    takes.sort_by_key(|(j, _)| *j);
    if takes.len() != jobs.len() {
        return Err(format!("{}: a render crashed", recipe.display()));
    }
    let mut binding = format!(
        "// Generated by `mftr-tools sfx build` from ../sounds.ron. Don't edit: change the recipe.\n(\n    source: \"{}\",\n    sounds: [\n",
        source_hash(&text)
    );
    let (mut bytes, mut seconds, mut notes) = (0, 0.0, Vec::new());
    let mut kept = Vec::new();
    for (j, t) in takes {
        let t = t.map_err(|e| format!("{}: {e}", recipe.display()))?;
        let s = &r.sounds[jobs[j].0];
        bytes += t.ogg.len();
        seconds += t.seconds;
        notes.extend(t.note);
        let path = out_dir.join(format!("{}.ogg", t.name));
        // Unchanged files keep their dates, and with them the forge's cache.
        if std::fs::read(&path).ok().as_deref() != Some(&t.ogg) {
            std::fs::write(&path, &t.ogg).map_err(|e| e.to_string())?;
        }
        let events: Vec<String> = s.events.iter().map(|e| format!("\"{e}\"")).collect();
        binding.push_str(&format!(
            "        (name: \"{}\", events: [{}], volume: {:.3}, pitch: {:.3}{}),\n",
            t.name,
            events.join(", "),
            t.volume,
            s.pitch,
            if s.looped.is_some() { ", looped: true" } else { "" }
        ));
        kept.push(t.name);
    }
    binding.push_str("    ],\n)\n");
    // Sounds the recipe no longer has.
    for e in std::fs::read_dir(&out_dir).map_err(|e| e.to_string())?.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if !name.strip_suffix(".ogg").is_some_and(|stem| kept.iter().any(|k| k == stem)) {
            std::fs::remove_file(e.path()).map_err(|e| e.to_string())?;
        }
    }
    let path = export.join(format!("{}.sfx.ron", r.pack));
    if std::fs::read_to_string(&path).ok().as_deref() != Some(&binding) {
        std::fs::write(&path, binding).map_err(|e| e.to_string())?;
    }
    Ok(Built { binding: path, sounds: kept.len(), bytes, seconds, notes })
}

/// Every `sounds.ron` under `dir`, in name order.
pub fn find_recipes(dir: &Path, out: &mut Vec<PathBuf>) {
    find(dir, &|n| n == "sounds.ron", out);
    // Recipes for the first synthesizer (`wave:` layers) keep the sounds they shipped until
    // they're rewritten (26 §8).
    out.retain(|p| !std::fs::read_to_string(p).is_ok_and(|t| t.contains("(wave: ")));
}

fn find(dir: &Path, wanted: &dyn Fn(&str) -> bool, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    for p in paths {
        if p.is_dir() {
            find(&p, wanted, out);
        } else if p.file_name().and_then(|n| n.to_str()).is_some_and(wanted) {
            out.push(p);
        }
    }
}

/// A built pack's sounds: each binding with its Ogg bytes.
pub struct Pack {
    pub id: String,
    pub sounds: Vec<(mftr_pack::sfx::SoundSpec, Vec<u8>)>,
}

/// Every built sound under `dir`.
pub fn packs(dir: &Path) -> Result<Vec<Pack>, String> {
    let mut files = Vec::new();
    find(dir, &|n| n.ends_with(".sfx.ron"), &mut files);
    files
        .iter()
        .map(|p| {
            let file: SfxFile = parse(&std::fs::read_to_string(p).map_err(|e| e.to_string())?)?;
            let sfx = p.with_file_name("sfx");
            let sounds = file
                .sounds
                .into_iter()
                .map(|s| {
                    let f = sfx.join(format!("{}.ogg", s.name));
                    std::fs::read(&f).map(|b| (s, b)).map_err(|e| format!("{}: {e}", f.display()))
                })
                .collect::<Result<_, _>>()?;
            let name = p.file_name().unwrap_or_default().to_string_lossy();
            Ok(Pack { id: name.trim_end_matches(".sfx.ron").to_string(), sounds })
        })
        .collect()
}

/// A built sound at the synthesizer's rate (older ones were half of it).
pub fn decoded(ogg: &[u8]) -> Result<Buf, String> {
    let (rate, channels, pcm) = decode_trusted(ogg)?;
    let c = channels as usize;
    let side = |k: usize| -> Vec<f32> {
        let v: Vec<f32> = pcm.iter().skip(k).step_by(c).map(|s| f32::from(*s) / 32768.0).collect();
        if rate == RATE {
            return v;
        }
        let step = rate as f32 / RATE as f32;
        (0..(v.len() as f32 / step) as usize)
            .map(|i| {
                let x = i as f32 * step;
                let (j, f) = (x as usize, x.fract());
                v[j] * (1.0 - f) + v.get(j + 1).copied().unwrap_or(0.0) * f
            })
            .collect()
    };
    Ok(Buf { l: side(0), r: side(c - 1) })
}

/// A line for each built sound under `dir` whose `pack/name` contains `filter`.
pub fn report(dir: &Path, filter: &str) -> Result<String, String> {
    let mut out = String::new();
    let (mut n, mut whistles, mut beeps, mut bytes, mut shipped, mut seconds) = (0, 0, 0, 0, 0, 0.0);
    for p in packs(dir)? {
        for (s, ogg) in &p.sounds {
            let name = format!("{}/{}", p.id, s.name);
            if !name.contains(filter) {
                continue;
            }
            let b = decoded(ogg)?;
            let m = measure::report(&b);
            n += 1;
            whistles += usize::from(m.whistles());
            beeps += usize::from(m.beeps());
            bytes += ogg.len();
            shipped += oggshort::shorten(ogg).map_or(ogg.len(), |s| s.len());
            seconds += m.seconds;
            let level = m.loudness + 20.0 * s.volume.max(1e-4).log10();
            out += &format!("{name:32} plays {level:6.1}  {}\n", m.line());
        }
    }
    out += &format!(
        "{n} sounds, {seconds:.0} s, {:.2} MB ({:.2} MB shipped), {whistles} whistle, {beeps} beep\n",
        bytes as f32 / 1e6,
        shipped as f32 / 1e6
    );
    Ok(out)
}

/// Every `.ogg` under `dir`, in name order.
pub fn oggs(dir: &Path) -> Vec<PathBuf> {
    let mut paths: Vec<_> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).collect();
    paths.sort();
    let of = |p: PathBuf| match p {
        p if p.is_dir() => oggs(&p),
        p if p.extension().is_some_and(|e| e == "ogg") => vec![p],
        _ => Vec::new(),
    };
    paths.into_iter().flat_map(of).collect()
}

/// Shortens every sound under `dir`, a packaged copy of the packs (26 §4): `.ogg` files become
/// `.oggshort`. Returns how many, and their bytes before and after. One it can't shorten is an
/// error: the openings in `mftr-pack` are then out of date (`sfx openings`).
pub fn shorten(dir: &Path) -> Result<(usize, usize, usize), String> {
    let (mut n, mut before, mut after) = (0, 0, 0);
    for p in oggs(dir) {
        let at = |e: std::io::Error| format!("{}: {e}", p.display());
        let ogg = std::fs::read(&p).map_err(at)?;
        let short = oggshort::shorten(&ogg)
            .ok_or_else(|| format!("{}: an opening we don't have; run `mftr-tools sfx openings`", p.display()))?;
        std::fs::write(p.with_extension(oggshort::EXTENSION), &short).map_err(at)?;
        std::fs::remove_file(&p).map_err(at)?;
        (n, before, after) = (n + 1, before + ogg.len(), after + short.len());
    }
    Ok((n, before, after))
}

/// Writes the openings of the files [`encode`] makes into `out`, for `mftr-pack` to carry.
pub fn openings(out: &Path) -> Result<(), String> {
    let silence = Buf::silent(RATE as usize / 10);
    for (name, stereo, quality) in [
        ("mono", false, QUALITY),
        ("stereo", true, QUALITY),
        ("mono_loop", false, LOOP_QUALITY),
        ("stereo_loop", true, LOOP_QUALITY),
    ] {
        let ogg = encode(&silence, stereo, quality, 1)?;
        let bytes = oggshort::opening(&ogg).ok_or_else(|| format!("{name}: no opening"))?;
        let p = out.join(format!("{name}.bin"));
        std::fs::write(&p, bytes).map_err(|e| format!("{}: {e}", p.display()))?;
    }
    Ok(())
}

/// Every built sound as `<out>/<pack>/<name>.wav`, 16 bit.
pub fn wavs(dir: &Path, filter: &str, out: &Path) -> Result<usize, String> {
    let mut n = 0;
    for p in packs(dir)? {
        for (s, ogg) in &p.sounds {
            if !format!("{}/{}", p.id, s.name).contains(filter) {
                continue;
            }
            let (rate, channels, pcm) = decode_trusted(ogg)?;
            let folder = out.join(&p.id);
            std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
            let size = pcm.len() as u32 * 2;
            let mut w = Vec::with_capacity(size as usize + 44);
            w.extend_from_slice(b"RIFF");
            w.extend_from_slice(&(size + 36).to_le_bytes());
            w.extend_from_slice(b"WAVEfmt \x10\0\0\0\x01\0");
            w.extend_from_slice(&u16::from(channels).to_le_bytes());
            w.extend_from_slice(&rate.to_le_bytes());
            w.extend_from_slice(&(rate * u32::from(channels) * 2).to_le_bytes());
            w.extend_from_slice(&(u16::from(channels) * 2).to_le_bytes());
            w.extend_from_slice(b"\x10\0data");
            w.extend_from_slice(&size.to_le_bytes());
            pcm.iter().for_each(|v| w.extend_from_slice(&v.to_le_bytes()));
            std::fs::write(folder.join(format!("{}.wav", s.name)), w).map_err(|e| e.to_string())?;
            n += 1;
        }
    }
    Ok(n)
}

fn base64(b: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(b.len() * 4 / 3 + 4);
    for c in b.chunks(3) {
        let v = u32::from(c[0]) << 16 | u32::from(*c.get(1).unwrap_or(&0)) << 8 | u32::from(*c.get(2).unwrap_or(&0));
        for k in 0..4 {
            s.push(if k <= c.len() { A[(v >> (18 - 6 * k)) as usize & 63] as char } else { '=' });
        }
    }
    s
}

/// One HTML file to audition every sound: by pack and event, new next to the `old` art folder's
/// sound for the same event, with whole abilities played in their timing.
pub fn page(new: &Path, old: Option<&Path>) -> Result<String, String> {
    let mut data = String::from("[");
    // What a pack ships unchanged isn't new.
    let before: std::collections::HashSet<Vec<u8>> = match old {
        Some(dir) => packs(dir)?.into_iter().flat_map(|p| p.sounds.into_iter().map(|(_, ogg)| ogg)).collect(),
        None => Default::default(),
    };
    for (which, dir) in [("new", Some(new)), ("old", old)] {
        let Some(dir) = dir else { continue };
        for p in packs(dir)? {
            for (s, ogg) in &p.sounds {
                if which == "new" && before.contains(ogg) {
                    continue;
                }
                let m = measure::report(&decoded(ogg)?);
                let events: Vec<String> = s.events.iter().map(|e| format!("\"{e}\"")).collect();
                data += &format!(
                    "{{which:\"{which}\",pack:\"{}\",name:\"{}\",events:[{}],volume:{:.3},pitch:{:.3},loop:{},secs:{:.2},whistle:{},ogg:\"{}\"}},\n",
                    p.id,
                    s.name,
                    events.join(","),
                    s.volume,
                    s.pitch,
                    s.looped,
                    m.seconds,
                    m.whistles(),
                    base64(ogg)
                );
            }
        }
    }
    data.push(']');
    Ok(include_str!("sfx_page.html").replace("/*SOUNDS*/[]", &data))
}

/// All but the pings play on the bus the others duck under (26 §7): about this much, dB.
const DUCK: f32 = 5.0;
/// Sounds a player must never miss, by event.
const VITAL: &[&str] = &[
    "cc.hard",
    "turret.warn",
    "hit.own",
    "ping.danger",
    "ping.alert",
    "death.own",
    "kill.own",
    "level.up",
    "gold.gain",
];

/// How much of each vital sound the loud ones cover when both play at their level in the game:
/// the worst first, over the packs of these recipes. Each row is a vital sound, what covers it most, and the share covered.
pub fn masking(recipes: &[PathBuf]) -> Result<Vec<(String, String, f32)>, String> {
    let mut vital = Vec::new();
    let mut loud = Vec::new();
    let mut built = Vec::new();
    for r in recipes {
        built.extend(packs(&r.with_file_name("export"))?);
    }
    for p in built {
        for (s, ogg) in &p.sounds {
            let is_vital = s.events.iter().any(|e| VITAL.contains(&e.as_str()));
            let shared = p.id == "game" || p.id == "ambience";
            let fight = !shared
                || s.events.iter().any(|e| ["*", "turret", "hit", "structure"].contains(&e.split('.').next().unwrap()));
            if !is_vital && !fight {
                continue;
            }
            let b = decoded(ogg)?;
            let gain = 20.0 * s.volume.max(1e-4).log10();
            let level = measure::report(&b).loudness + gain;
            let name = format!("{}/{}", p.id, s.name);
            if is_vital {
                let duck = if s.events[0].starts_with("ping") { 0.0 } else { DUCK };
                vital.push((name, b, gain + duck));
            } else if level > -23.0 {
                loud.push((name, b, gain));
            }
        }
    }
    let mut out: Vec<(String, String, f32)> = vital
        .iter()
        .map(|(n, a, ga)| {
            let (by, share) = loud
                .iter()
                .map(|(m, b, gb)| (m, measure::masked(a, *ga, b, *gb)))
                .fold((n, 0.0), |x, y| if y.1 > x.1 { y } else { x });
            (n.clone(), by.clone(), share)
        })
        .collect();
    out.sort_by(|a, b| b.2.total_cmp(&a.2));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn knock(takes: u32) -> Sound {
        Sound::deserialize_ron(&format!(
            r#"(name: "knock", events: ["q.cast"], level: -24, takes: {takes}, room: (of: "field", wet: -14), layers: [
                (strike: (of: "wood", size: 1.5)),
                (gain: -6, thump: (from: 160, to: 60, t60: 0.15)),
                (at: 0.02, gain: -14, grains: (of: "wood", count: 8, size: (0.1, 0.4), over: 0.2)),
            ])"#
        ))
        .unwrap()
    }

    #[test]
    fn takes_are_deterministic_decodable_and_at_their_level() {
        let s = knock(2);
        let a = make(&s, 0, "knock_1".into()).unwrap();
        assert_eq!(a.ogg, make(&s, 0, "knock_1".into()).unwrap().ogg);
        assert_ne!(a.ogg, make(&s, 1, "knock_2".into()).unwrap().ogg);
        let b = decoded(&a.ogg).unwrap();
        let plays = loudness(&b) + 20.0 * a.volume.log10();
        assert!((plays + 24.0).abs() < 0.7, "{plays}");
        assert!(b.peak() <= 1.0);
        assert!(a.note.is_none(), "{:?}", a.note);
    }

    #[test]
    fn mistakes_are_named() {
        let mut s = knock(1);
        s.layers[0].strike.as_mut().unwrap().of = "cheese".into();
        assert!(make(&s, 0, "knock".into()).err().unwrap().contains("knock: layer 1: material `cheese`"));
        s.layers[0].strike = None;
        assert!(make(&s, 0, "knock".into()).err().unwrap().contains("exactly one source"));
    }

    /// What's committed keeps the promises of 26 §3: nothing whistles or beeps without a reason
    /// (`sings`), and no big sound buries one a player must hear.
    #[test]
    fn committed_sounds_neither_whistle_nor_bury_what_matters() {
        let art = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../art");
        let mut recipes = Vec::new();
        find_recipes(&art, &mut recipes);
        assert!(recipes.len() >= 4, "{recipes:?}");
        for path in &recipes {
            let recipe = Recipe::deserialize_ron(&std::fs::read_to_string(path).unwrap()).unwrap();
            for p in packs(&path.with_file_name("export")).unwrap() {
                for (s, ogg) in &p.sounds {
                    let from = recipe.sounds.iter().find(|r| {
                        s.name == r.name
                            || s.name
                                .rsplit_once('_')
                                .is_some_and(|(base, n)| base == r.name && n.parse::<u32>().is_ok())
                    });
                    let from = from.unwrap_or_else(|| panic!("{}/{} isn't in its recipe", p.id, s.name));
                    let m = measure::report(&decoded(ogg).unwrap());
                    assert!(from.sings.is_some() || !(m.whistles() || m.beeps()), "{}/{}: {}", p.id, s.name, m.line());
                }
            }
        }
        for (name, by, share) in masking(&recipes).unwrap() {
            assert!(share < 0.6, "{name} is {:.0}% covered by {by}", share * 100.0);
        }
    }

    #[test]
    fn base64_is_right() {
        assert_eq!(base64(b"Man"), "TWFu");
        assert_eq!(base64(b"Ma"), "TWE=");
        assert_eq!(base64(b"M"), "TQ==");
    }
}
