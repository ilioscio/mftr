//! A pack's sounds (A4c, 11 §3.2, 26): `<id>.sfx.ron` next to the model binds events to Ogg
//! Vorbis files in `sfx/`. First-party packs generate both with `mftr-tools sfx build` from a
//! hand-written recipe; a community pack may ship recorded sounds instead.
//!
//! Events are those of the VFX (`<action>.<phase>`, including `fire`, with the extra phase `cast`
//! for a windup's start), plus `unit.<what>` (`foot`, `death`, `respawn`, `recall`, `emote`), the shared
//! hard-CC accent `cc.hard` (05 §7: hard CC has a learnable signature) and the match's end,
//! `match.victory` and `match.defeat` (played flat, not in the world). Several sounds on one
//! event are variants: the client picks one, never the same twice in a row.
//!
//! The game's own sounds (minions, structures, the interface, the weather) are a **bank**: the
//! same files without a model, in `art/audio/<id>/export/`, with event names of their own and
//! looser caps ([`load_bank`]).
//!
//! Ogg is decoded by `lewton` (memory-safe Rust, 11 §4) with every cap checked before the samples
//! are allocated: file size, channels, rate and the stream's length from its last page.

use std::io::Cursor;
use std::path::Path;
use std::sync::Arc;

use nanoserde::DeRon;

use crate::oggshort;

/// The binding file itself.
pub const MAX_SFX_BYTES: usize = 16 * 1024;
pub const MAX_SOUNDS: usize = 48;
pub const MAX_VARIANTS: usize = 4;
/// 10 §9: SFX ≤ 550 KB per champion.
pub const MAX_TOTAL_BYTES: usize = 550 * 1000;
pub const MAX_FILE_BYTES: usize = 128 * 1024;
pub const MAX_SECONDS: f32 = 3.0;
pub const RATES: (u32, u32) = (8_000, 48_000);

/// What a set of sounds may take.
#[derive(Clone, Copy, Debug)]
pub struct Caps {
    pub binding: usize,
    pub sounds: usize,
    pub file: usize,
    pub total: usize,
    pub seconds: f32,
}

/// A champion's (or any model's), from anyone.
pub const PACK: Caps = Caps {
    binding: MAX_SFX_BYTES,
    sounds: MAX_SOUNDS,
    file: MAX_FILE_BYTES,
    total: MAX_TOTAL_BYTES,
    seconds: MAX_SECONDS,
};
/// The game's own banks (26 §5): long loops, many events.
pub const BANK: Caps = Caps { binding: 64 * 1024, sounds: 400, file: 640 * 1024, total: 4_000_000, seconds: 40.0 };

pub const ACTIONS: &[&str] = &["attack", "attack4", "q", "w", "e", "r", "d", "f", "passive", "*"];
/// What can happen in an ability (26 §6). The first seven every shape has; the rest belong to the
/// mechanics of the redesigned kits (25 §4).
pub const PHASES: &[&str] = &[
    "cast", "release", "impact", "detonate", "start", "land", "fire",   // every ability
    "settle", // the second half of a basic attack, once it has hit: only for those who have one
    "ready", "recast", "empower", "expire", "beat", // charges, recasts, empowered states
    "rise", "enter", "exit", "wall", "slam", "bounce", "split", // terrain and geometry
    "swap", "hatch", // doubles and puppets
    "held", "slack", "turn", // held ground refuses somebody; a tide goes slack and turns
    "tie", "nail", "taut", "strain", "haul", "pull", "snap", // threads between people
];
pub const UNIT_EVENTS: &[&str] = &["foot", "death", "respawn", "recall", "emote"];
pub const MATCH_EVENTS: &[&str] = &["victory", "defeat"];
/// Pings (17 §8): `ping.<kind>`.
pub const PING_EVENTS: &[&str] = &["alert", "danger", "on_my_way", "assist", "missing", "attack", "defend", "group"];

#[derive(Clone, Debug, DeRon)]
pub struct SfxFile {
    /// `fnv1a64:<hex>` of the recipe the file was built from, when generated (a staleness check
    /// for first-party packs; ignored by the game).
    #[nserde(default)]
    pub source: Option<String>,
    pub sounds: Vec<SoundSpec>,
}

#[derive(Clone, Debug, DeRon)]
pub struct SoundSpec {
    /// `sfx/<name>.ogg`.
    pub name: String,
    pub events: Vec<String>,
    /// Linear gain, 0–1.
    pub volume: f32,
    /// Random pitch variation per play, ± this fraction (0–0.25).
    #[nserde(default)]
    pub pitch: f32,
    /// Ambience: plays around and around, without a seam.
    #[nserde(default)]
    pub looped: bool,
}

/// A decoded sound, ready for the client.
#[derive(Clone, Debug)]
pub struct Sound {
    pub spec: SoundSpec,
    pub rate: u32,
    pub channels: u8,
    /// Interleaved 16-bit samples, shared: champions borrow each other's sounds.
    /// 16-bit little-endian, as the engine takes it: nothing left to do where it's played.
    pub pcm: Arc<Vec<u8>>,
}

pub fn parse(text: &str) -> Result<SfxFile, String> {
    parse_under(text, &PACK)
}

/// A binding of the game's own, a champion's or a bank's.
pub fn parse_binding(text: &str) -> Result<SfxFile, String> {
    parse_under(text, &BANK)
}

fn parse_under(text: &str, caps: &Caps) -> Result<SfxFile, String> {
    if text.len() > caps.binding {
        return Err(format!("sfx file is {} bytes, over the {} byte cap", text.len(), caps.binding));
    }
    SfxFile::deserialize_ron(text).map_err(|e| format!("sfx: {e}"))
}

fn event_ok(event: &str) -> Result<(), String> {
    if event == "cc.hard" {
        return Ok(());
    }
    match event.split_once('.') {
        Some(("unit", what)) if UNIT_EVENTS.contains(&what) => Ok(()),
        Some(("unit", what)) => Err(format!("unknown unit event `{what}` (allowed: {})", UNIT_EVENTS.join(", "))),
        Some(("match", what)) if MATCH_EVENTS.contains(&what) => Ok(()),
        Some(("match", what)) => Err(format!("unknown match event `{what}` (allowed: {})", MATCH_EVENTS.join(", "))),
        Some(("ping", what)) if PING_EVENTS.contains(&what) => Ok(()),
        Some(("ping", what)) => Err(format!("unknown ping `{what}` (allowed: {})", PING_EVENTS.join(", "))),
        Some((action, phase)) => {
            if !ACTIONS.contains(&action) && mftr_sim::ability::variant::of_action(action).is_none() {
                Err(format!("unknown action `{action}`"))
            } else if !PHASES.contains(&phase) {
                Err(format!("unknown phase `{phase}`"))
            } else {
                Ok(())
            }
        }
        None => Err("events are `<action>.<phase>`, `unit.<what>`, `match.<what>`, `ping.<kind>` or `cc.hard`".into()),
    }
}

/// A bank's events are the client's own names: two to four dotted words (`minion.melee.swing`).
fn bank_event_ok(event: &str) -> Result<(), String> {
    let words: Vec<&str> = event.split('.').collect();
    let ok = (2..=4).contains(&words.len())
        && words.iter().all(|w| {
            *w == "*" || (!w.is_empty() && w.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_'))
        });
    if ok { Ok(()) } else { Err("bank events are two to four dotted words of a–z, 0–9 and _".into()) }
}

/// Checks the binding file alone (names, events, knobs, caps).
pub fn check(f: &SfxFile) -> Vec<String> {
    check_under(f, &PACK, &event_ok)
}

fn check_under(f: &SfxFile, caps: &Caps, event_ok: &dyn Fn(&str) -> Result<(), String>) -> Vec<String> {
    let mut out = Vec::new();
    if f.sounds.len() > caps.sounds {
        out.push(format!("{} sounds, at most {}", f.sounds.len(), caps.sounds));
    }
    let mut names: Vec<&str> = Vec::new();
    let mut events: Vec<&str> = Vec::new();
    for s in &f.sounds {
        let at = |msg: String| format!("sfx `{}`: {msg}", s.name);
        let name_ok = !s.name.is_empty()
            && s.name.len() <= 32
            && s.name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
        if !name_ok {
            out.push(at("names are 1–32 of a–z, 0–9 and _".into()));
        }
        if names.contains(&s.name.as_str()) {
            out.push(at("duplicate name".into()));
        }
        names.push(&s.name);
        if s.events.is_empty() {
            out.push(at("no events".into()));
        }
        for e in &s.events {
            if let Err(msg) = event_ok(e) {
                out.push(at(format!("`{e}`: {msg}")));
            }
            events.push(e);
        }
        if !(0.0..=1.0).contains(&s.volume) {
            out.push(at("volume 0–1".into()));
        }
        if !(0.0..=0.25).contains(&s.pitch) {
            out.push(at("pitch variation 0–0.25".into()));
        }
    }
    events.sort();
    for w in events.chunk_by(|a, b| a == b) {
        if w.len() > MAX_VARIANTS {
            out.push(format!("sfx event `{}` has {} sounds, at most {MAX_VARIANTS} variants", w[0], w.len()));
        }
    }
    out
}

/// The granule position (samples per channel) of a stream's last page, read before decoding.
fn last_granule(bytes: &[u8]) -> Option<u64> {
    let at = bytes.windows(4).rposition(|w| w == b"OggS")?;
    let g = bytes.get(at + 6..at + 14)?;
    Some(u64::from_le_bytes(g.try_into().ok()?))
}

/// Decodes one Ogg Vorbis file under a pack's caps.
pub fn decode(bytes: &[u8]) -> Result<(u32, u8, Vec<i16>), String> {
    decode_under(bytes, &PACK)
}

/// Decodes one of our own files, under a bank's caps.
pub fn decode_trusted(bytes: &[u8]) -> Result<(u32, u8, Vec<i16>), String> {
    decode_under(bytes, &BANK)
}

fn decode_under(bytes: &[u8], caps: &Caps) -> Result<(u32, u8, Vec<i16>), String> {
    if bytes.len() > caps.file {
        return Err(format!("{} bytes, over the {} byte cap", bytes.len(), caps.file));
    }
    if !bytes.starts_with(b"OggS") {
        return Err("not an Ogg stream".into());
    }
    let mut reader = lewton::inside_ogg::OggStreamReader::new(Cursor::new(bytes)).map_err(|e| format!("ogg: {e}"))?;
    let channels = reader.ident_hdr.audio_channels;
    let rate = reader.ident_hdr.audio_sample_rate;
    if !(1..=2).contains(&channels) {
        return Err(format!("{channels} channels (mono or stereo)"));
    }
    if !(RATES.0..=RATES.1).contains(&rate) {
        return Err(format!("{rate} Hz ({}–{} Hz)", RATES.0, RATES.1));
    }
    let cap = (caps.seconds * rate as f32) as u64;
    let frames = last_granule(bytes).ok_or("no Ogg pages")?;
    if frames > cap {
        return Err(format!("{:.2} s, over the {} s cap", frames as f32 / rate as f32, caps.seconds));
    }
    let limit = (cap as usize + 4096) * channels as usize;
    let mut pcm = Vec::with_capacity(frames as usize * channels as usize);
    while let Some(packet) = reader.read_dec_packet_itl().map_err(|e| format!("vorbis: {e}"))? {
        if pcm.len() + packet.len() > limit {
            return Err("decodes longer than its pages say".into());
        }
        pcm.extend_from_slice(&packet);
    }
    // The last page's granule is where the stream really ends; lewton doesn't trim to it.
    pcm.truncate(frames as usize * channels as usize);
    if pcm.is_empty() {
        return Err("no audio".into());
    }
    Ok((rate, channels, pcm))
}

/// Checks and decodes a pack's sounds: `files(name)` returns `sfx/<name>.ogg`'s bytes, and
/// `present` lists the `.ogg` files actually there (unreferenced ones are errors, 11 §4).
pub fn load(
    f: &SfxFile,
    files: impl Fn(&str) -> Result<Vec<u8>, String>,
    present: &[String],
) -> (Vec<Sound>, usize, Vec<String>) {
    load_under(f, files, present, &PACK, check(f))
}

fn load_under(
    f: &SfxFile,
    files: impl Fn(&str) -> Result<Vec<u8>, String>,
    present: &[String],
    caps: &Caps,
    mut out: Vec<String>,
) -> (Vec<Sound>, usize, Vec<String>) {
    let mut sounds = Vec::new();
    let mut total = 0;
    for s in &f.sounds {
        match load_one(s, &files, caps, &mut total) {
            Ok(sound) => sounds.push(sound),
            Err(e) => out.push(e),
        }
    }
    check_files(f, present, caps, total, &mut out);
    (sounds, total, out)
}

fn load_one(
    s: &SoundSpec,
    files: impl Fn(&str) -> Result<Vec<u8>, String>,
    caps: &Caps,
    total: &mut usize,
) -> Result<Sound, String> {
    let (rate, channels, pcm) = files(&s.name)
        .and_then(|b| {
            *total += b.len();
            decode_under(&b, caps)
        })
        .map_err(|e| format!("sfx/{}.ogg: {e}", s.name))?;
    let pcm = Arc::new(pcm.iter().flat_map(|v| v.to_le_bytes()).collect());
    Ok(Sound { spec: s.clone(), rate, channels, pcm })
}

/// What's wrong with the files as a whole: twice there, bound to nothing, too many bytes.
fn check_files(f: &SfxFile, present: &[String], caps: &Caps, total: usize, out: &mut Vec<String>) {
    for p in present.iter().enumerate().filter(|(i, p)| present[..*i].contains(p)).map(|(_, p)| p) {
        out.push(format!("sfx/{p}.ogg is there twice, once shortened"));
    }
    for p in present {
        if !f.sounds.iter().any(|s| &s.name == p) {
            out.push(format!("sfx/{p}.ogg is not bound to any event"));
        }
    }
    if total > caps.total {
        out.push(format!("sounds total {total} bytes, over the {} byte budget (10 §9, 26 §5)", caps.total));
    }
}

/// The sound a file in `sfx/` holds: `<name>.ogg`, or `<name>.oggshort` in a packaged game.
pub fn sound_name(file: &str) -> Option<&str> {
    let (name, ext) = file.rsplit_once('.')?;
    (ext == "ogg" || ext == oggshort::EXTENSION).then_some(name)
}

/// The Ogg Vorbis bytes of `<sfx>/<name>.ogg`, or of its shortened file given back its opening.
pub fn read_file(sfx: &Path, name: &str, cap: usize) -> Result<Vec<u8>, String> {
    let plain = sfx.join(format!("{name}.ogg"));
    let short = sfx.join(format!("{name}.{}", oggshort::EXTENSION));
    let shortened = !plain.exists() && short.exists();
    let p = if shortened { short } else { plain };
    let len = std::fs::metadata(&p).map_err(|e| e.to_string())?.len();
    if len > cap as u64 {
        return Err(format!("{len} bytes, over the {cap} byte cap"));
    }
    let bytes = std::fs::read(&p).map_err(|e| e.to_string())?;
    if shortened {
        oggshort::restore(&bytes).map_err(|e| format!("{name}.{}: {e}", oggshort::EXTENSION))
    } else {
        Ok(bytes)
    }
}

/// A bank of the game's own sounds: `<dir>/<id>.sfx.ron` and `<dir>/sfx/*.ogg`. Returns what
/// decoded, its size, and every problem found.
pub fn load_bank(dir: &Path, id: &str) -> (Vec<Sound>, usize, Vec<String>) {
    let (file, present, problems) = match open_bank(dir, id) {
        Ok(b) => b,
        Err(e) => return (Vec::new(), 0, vec![e]),
    };
    let read = |name: &str| read_file(&dir.join("sfx"), name, BANK.file);
    load_under(&file, read, &present, &BANK, problems)
}

/// Decodes the banks in `<audio>/<id>/export` one sound at a time, those with the lowest `order`
/// first whichever bank they're in, and gives each to `each` as soon as it's there. `each` says
/// whether to go on. Returns every problem found.
pub fn stream_banks(
    audio: &Path,
    ids: &[String],
    order: impl Fn(&SoundSpec) -> u8,
    mut each: impl FnMut(Sound) -> bool,
) -> Vec<String> {
    let mut out = Vec::new();
    let mut banks = Vec::new();
    for id in ids {
        let dir = audio.join(id).join("export");
        match open_bank(&dir, id) {
            Ok((file, present, problems)) => {
                out.extend(problems);
                banks.push((dir.join("sfx"), file, present, 0));
            }
            Err(e) => out.push(e),
        }
    }
    let mut all: Vec<(usize, SoundSpec)> =
        banks.iter().enumerate().flat_map(|(i, b)| b.1.sounds.iter().map(move |s| (i, s.clone()))).collect();
    all.sort_by_key(|(_, s)| order(s)); // stable: otherwise as the files have them
    for (i, s) in &all {
        let (sfx, _, _, total) = &mut banks[*i];
        match load_one(s, |name| read_file(sfx, name, BANK.file), &BANK, total) {
            Ok(sound) => {
                if !each(sound) {
                    return out;
                }
            }
            Err(e) => out.push(e),
        }
    }
    for (_, file, present, total) in &banks {
        check_files(file, present, &BANK, *total, &mut out);
    }
    out
}

/// A bank's binding, the sounds in its folder, and what's wrong with the binding.
fn open_bank(dir: &Path, id: &str) -> Result<(SfxFile, Vec<String>, Vec<String>), String> {
    let bind = dir.join(format!("{id}.sfx.ron"));
    let file = match std::fs::read_to_string(&bind).map_err(|e| e.to_string()).and_then(|t| parse_under(&t, &BANK)) {
        Ok(f) => f,
        Err(e) => return Err(format!("{}: {e}", bind.display())),
    };
    let sfx = dir.join("sfx");
    let mut present: Vec<String> = std::fs::read_dir(&sfx)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| sound_name(&e.file_name().to_string_lossy()).map(String::from))
        .collect();
    present.sort();
    let problems = check_under(&file, &BANK, &bank_event_ok);
    Ok((file, present, problems))
}

/// The recipe hash recorded in a generated file's `source` (FNV-1a 64 over the text without
/// carriage returns, so a Windows checkout hashes the same).
pub fn source_hash(text: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in text.bytes().filter(|&b| b != b'\r') {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("fnv1a64:{h:016x}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bindings_pass_and_mistakes_are_named() {
        let ok = r#"(sounds: [
            (name: "bow_draw", events: ["attack.cast", "q.cast"], volume: 0.6, pitch: 0.05),
            (name: "step_1", events: ["unit.foot"], volume: 0.3),
            (name: "snare", events: ["cc.hard"], volume: 0.9),
            (name: "fanfare", events: ["match.victory"], volume: 0.8),
        ])"#;
        assert!(check(&parse(ok).unwrap()).is_empty());
        for (bad, needle) in [
            (r#"(sounds: [(name: "Bad Name", events: ["q.cast"], volume: 0.5)])"#, "names are"),
            (r#"(sounds: [(name: "a", events: ["q.explode"], volume: 0.5)])"#, "unknown phase"),
            (r#"(sounds: [(name: "a", events: ["unit.dance"], volume: 0.5)])"#, "unknown unit event"),
            (r#"(sounds: [(name: "a", events: ["match.draw"], volume: 0.5)])"#, "unknown match event"),
            (r#"(sounds: [(name: "a", events: ["q.cast"], volume: 2.0)])"#, "volume"),
            (r#"(sounds: [(name: "a", events: ["q.cast"], volume: 0.5, pitch: 0.9)])"#, "pitch"),
            (r#"(sounds: [(name: "a", events: [], volume: 0.5)])"#, "no events"),
            (
                r#"(sounds: [(name: "a", events: ["q.cast"], volume: 0.5), (name: "a", events: ["w.cast"], volume: 0.5)])"#,
                "duplicate",
            ),
        ] {
            let errs = check(&parse(bad).unwrap());
            assert!(errs.iter().any(|e| e.contains(needle)), "{needle}: {errs:?}");
        }
    }

    #[test]
    fn bank_events_are_dotted_words() {
        for ok in ["ui.click", "minion.melee.swing", "*.cast", "hit.stone"] {
            assert!(bank_event_ok(ok).is_ok(), "{ok}");
        }
        for bad in ["click", "ui..click", "Ui.Click", "a.b.c.d.e", "ui.click!"] {
            assert!(bank_event_ok(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn garbage_is_not_decoded() {
        assert!(decode(b"RIFF....WAVE").unwrap_err().contains("not an Ogg"));
        assert!(decode(&vec![0u8; MAX_FILE_BYTES + 1]).unwrap_err().contains("cap"));
        assert!(decode(b"OggS\0\x02garbage").is_err());
    }

    #[test]
    fn the_source_hash_ignores_line_endings() {
        assert_eq!(source_hash("a\r\nb\r\n"), source_hash("a\nb\n"));
        assert_ne!(source_hash("a"), source_hash("b"));
    }
}
