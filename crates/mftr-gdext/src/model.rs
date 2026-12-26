//! Champion models from content packs (10 §6, 11 §4), on the Godot side.
//!
//! `MftrModel.load(path)` reads a pack through `mftr-pack` only: it is validated first, and
//! its bytes never reach Godot's `ResourceLoader` (11 §1). The mesh, skeleton and skin are
//! built here from the validated arrays. `MftrAnimator` then writes the poses `mftr-pack`'s
//! animator computes into the skeleton every frame. Sounds arrive the same way: `mftr-pack`
//! decodes the pack's Ogg files and Godot only ever sees the PCM (A4c).

use std::sync::Arc;

use godot::classes::audio_stream_wav::{Format, LoopMode};
use godot::classes::image::Format as ImageFormat;
use godot::classes::mesh::{ArrayCustomFormat, ArrayFormat, ArrayType, PrimitiveType};
use godot::classes::{
    ArrayMesh, AudioStreamWav, Image, ImageTexture, MeshInstance3D, Node3D, RefCounted, Skeleton3D, Skin,
};
use godot::prelude::*;
use mftr_pack::animator::{Action, ActionKind, AnimEvent, Animator, BARE_BLOW, Drive, Phase};
use mftr_pack::pose::Trs;
use mftr_sim::ability::variant;

#[derive(GodotClass)]
#[class(base = RefCounted, no_init)]
pub struct MftrModel {
    base: Base<RefCounted>,
    pack: Arc<mftr_pack::Loaded>,
    /// The creator's preview: each vertex carries its face region in UV2 (21 §3.2), which the
    /// shader lights under the cursor. Game models don't.
    regions: bool,
}

/// The game's sound banks being decoded: each sound as it's done, and in the end what was wrong.
struct Banks {
    sounds: std::sync::mpsc::Receiver<mftr_pack::sfx::Sound>,
    worker: std::thread::JoinHandle<Vec<String>>,
}
static BANKS: std::sync::Mutex<Option<Banks>> = std::sync::Mutex::new(None);
/// Banks still being decoded for a scene that's gone, kept so that `stop_banks` can wait for them.
static LEFT_BANKS: std::sync::Mutex<Vec<std::thread::JoinHandle<Vec<String>>>> = std::sync::Mutex::new(Vec::new());

/// What of the banks is decoded first: what's heard first. The menu's clicks and a match's opening,
/// then the wind and the places (long, and slow to swell), then the rest, and last what the
/// weather and the leaves do now and then.
fn heard_first(s: &mftr_pack::sfx::SoundSpec) -> u8 {
    let any = |starts: &[&str]| s.events.iter().any(|e| starts.iter().any(|p| e.starts_with(p)));
    match () {
        () if any(&["ui.", "match.begin"]) => 0,
        () if any(&["air.", "place."]) => 1,
        () if any(&["weather.", "detail."]) => 3,
        () => 2,
    }
}

/// Decoded sounds as `{name, events, volume, pitch, stream, loops}`.
fn sounds_for_godot(sounds: &[mftr_pack::sfx::Sound]) -> VarArray {
    let mut out = VarArray::new();
    for s in sounds {
        let mut stream = AudioStreamWav::new_gd();
        stream.set_format(Format::FORMAT_16_BITS);
        stream.set_mix_rate(s.rate as i32);
        stream.set_stereo(s.channels == 2);
        stream.set_data(&PackedByteArray::from(s.pcm.as_slice()));
        if s.spec.looped {
            stream.set_loop_mode(LoopMode::FORWARD);
            stream.set_loop_end((s.pcm.len() / 2 / s.channels.max(1) as usize) as i32);
        }
        let mut d = VarDictionary::new();
        d.set("name", s.spec.name.as_str());
        let events: PackedStringArray = s.spec.events.iter().map(|e| GString::from(e.as_str())).collect();
        d.set("events", &events);
        d.set("volume", s.spec.volume);
        d.set("pitch", s.spec.pitch);
        d.set("loops", s.spec.looped);
        d.set("stream", &stream);
        out.push(&d.to_variant());
    }
    out
}

/// The champion creator's catalog (CR2), loaded once from the art folder.
static CATALOG: std::sync::Mutex<Option<Arc<mftr_forge::Catalog>>> = std::sync::Mutex::new(None);

pub(crate) fn catalog(art: &str) -> Option<Arc<mftr_forge::Catalog>> {
    let mut c = CATALOG.lock().unwrap_or_else(|e| e.into_inner());
    if c.is_none() {
        match mftr_forge::Catalog::load(std::path::Path::new(art)) {
            Ok(cat) => {
                note_problems(&cat);
                *c = Some(Arc::new(cat));
            }
            Err(e) => {
                godot_error!("MFTR creator catalog: {e}");
                return None;
            }
        }
    }
    drop(c);
    tell_problems();
    CATALOG.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Champion packs with mistakes in them, noted as the catalog loads (often on a worker thread)
/// and told once from the main one.
static PROBLEMS: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

fn note_problems(cat: &mftr_forge::Catalog) {
    PROBLEMS.lock().unwrap_or_else(|e| e.into_inner()).extend(cat.problems().map(String::from));
}

fn tell_problems() {
    for e in std::mem::take(&mut *PROBLEMS.lock().unwrap_or_else(|e| e.into_inner())) {
        godot_error!("MFTR champion pack: {e}");
    }
}

/// A forge's result once done: the pack, `None` for a file without looks, or the error.
type Forged = Result<Option<Arc<mftr_pack::Loaded>>, String>;

/// One champion's forge: its state (`FORGE_*`) and, once done, its result.
pub(crate) struct ForgeSlot {
    state: std::sync::atomic::AtomicU8,
    result: std::sync::Mutex<Option<Forged>>,
    done: std::sync::Condvar,
}

/// Looking for it in the cache on disk.
const FORGE_CHECKING: u8 = 1;
/// Not in the cache (or stale): forging it, seconds.
const FORGE_BUILDING: u8 = 2;
const FORGE_DONE: u8 = 3;
/// Not in the cache, and waiting for a thread to forge it.
const FORGE_WAITING: u8 = 4;

/// A forge to do: first a look in the cache, then, if it isn't there, the forge itself.
struct ForgeJob {
    art: String,
    champion: String,
    text: String,
    cache: Option<std::path::PathBuf>,
    slot: Arc<ForgeSlot>,
    looked: bool,
}

/// What's still to do, and who does it. The menu and matches run meanwhile, so only so many
/// threads forge at once (`forge_budget`).
struct ForgeQueue {
    jobs: Vec<ForgeJob>,
    /// Champions wanted sooner than the rest, the soonest first.
    first: Vec<String>,
    /// Threads alive, and those of them forging.
    alive: usize,
    forging: usize,
}

static QUEUE: std::sync::Mutex<ForgeQueue> =
    std::sync::Mutex::new(ForgeQueue { jobs: Vec::new(), first: Vec::new(), alive: 0, forging: 0 });

fn queue() -> std::sync::MutexGuard<'static, ForgeQueue> {
    QUEUE.lock().unwrap_or_else(|e| e.into_inner())
}

impl ForgeQueue {
    /// The next to do: looks in the cache before any forge (they're quick), then whoever is
    /// wanted first, then in the order they were asked for.
    fn next(&mut self) -> Option<ForgeJob> {
        let rank = |j: &ForgeJob| {
            let wanted = self.first.iter().position(|c| *c == j.champion).unwrap_or(usize::MAX);
            (j.looked, wanted)
        };
        let i = (0..self.jobs.len()).min_by_key(|&i| (rank(&self.jobs[i]), i))?;
        Some(self.jobs.remove(i))
    }

    /// Threads for what there is to do.
    fn staff(&mut self) {
        while self.alive < forges_at_once(forge_budget()).min(self.jobs.len()) {
            self.alive += 1;
            // Kept even once finished: only joining says a thread is out of our code.
            WORKERS.lock().unwrap_or_else(|e| e.into_inner()).push(std::thread::spawn(forge_worker));
        }
    }

    /// One forge's own threads: its share of the budget.
    fn share_threads(&self) {
        mftr_forge::threads::use_threads(forge_budget() / self.forging.max(1));
    }
}

/// How many threads forge at once: enough of the computer's are left for the game, which is in
/// use meanwhile.
fn forge_budget() -> usize {
    static BUDGET: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *BUDGET.get_or_init(|| budget_of(processors()))
}

fn budget_of(processors: usize) -> usize {
    processors.saturating_sub(2).max(1)
}

/// How many champions are forged at once. A few, with several threads each: whoever is wanted
/// first is then done long before the rest.
fn forges_at_once(budget: usize) -> usize {
    budget.div_ceil(6)
}

/// The processors this game may use.
fn processors() -> usize {
    let n = std::thread::available_parallelism().map_or(1, |n| n.get());
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetCurrentProcess() -> isize;
            fn GetProcessAffinityMask(process: isize, ours: *mut usize, all: *mut usize) -> i32;
        }
        let (mut ours, mut all) = (0usize, 0usize);
        // SAFETY: a pseudo-handle to this process, and two masks of ours to fill.
        let ok = unsafe { GetProcessAffinityMask(GetCurrentProcess(), &mut ours, &mut all) };
        // 0 on computers with several groups of processors: then nothing holds us to a few.
        if ok != 0 && ours != 0 {
            return n.min(ours.count_ones() as usize);
        }
    }
    n
}

/// Forges started, by champion and champion file (a custom champion's file can differ from one
/// server to the next).
type Forges = std::collections::HashMap<(String, String), Arc<ForgeSlot>>;
static FORGES: std::sync::Mutex<Option<Forges>> = std::sync::Mutex::new(None);

/// Where forged models are kept between launches (`MftrModel.set_forge_cache`); none: not kept.
static FORGE_CACHE: std::sync::Mutex<Option<std::path::PathBuf>> = std::sync::Mutex::new(None);

/// Set as the game quits: running forges give up, and no more start.
static QUITTING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Move `champions` to the head of the line, the first of them first.
fn put_first(mut champions: Vec<String>) {
    let mut q = queue();
    let rest = std::mem::take(&mut q.first);
    champions.extend(rest.into_iter().filter(|c| !champions.contains(c)).collect::<Vec<_>>());
    q.first = champions;
}

/// The forges' threads, for `stop_forges` to wait on.
static WORKERS: std::sync::Mutex<Vec<std::thread::JoinHandle<()>>> = std::sync::Mutex::new(Vec::new());

/// Stop the running forges and wait for their threads to end. Godot unloads this library as it
/// quits, and a thread still running its code then crashes the process. Joined, not only
/// waited on through their slots: a thread runs our code a little past its result.
pub(crate) fn stop_forges() {
    QUITTING.store(true, std::sync::atomic::Ordering::Relaxed);
    let left = std::mem::take(&mut queue().jobs);
    for job in left {
        finish_forge(&job.slot, Err(mftr_forge::STOPPED.to_string()));
    }
    let workers = std::mem::take(&mut *WORKERS.lock().unwrap_or_else(|e| e.into_inner()));
    for w in workers {
        let _ = w.join();
    }
}

/// Wait for sound banks nobody took, for the same reason (a second's work at most).
pub(crate) fn stop_banks() {
    let last = BANKS.lock().unwrap_or_else(|e| e.into_inner()).take();
    let left = std::mem::take(&mut *LEFT_BANKS.lock().unwrap_or_else(|e| e.into_inner()));
    for worker in left.into_iter().chain(last.map(|b| b.worker)) {
        let _ = worker.join();
    }
}

/// The art a forge reads, fingerprinted once per run (see `art_fingerprint`).
static ART_PRINT: std::sync::OnceLock<String> = std::sync::OnceLock::new();

/// The slot `champion`'s forge fills, starting it on a worker thread the first time; `None`
/// with no champion file to forge from, or as the game quits.
fn start_forge(art: &str, champion: &str) -> Option<Arc<ForgeSlot>> {
    if QUITTING.load(std::sync::atomic::Ordering::Relaxed) {
        return None;
    }
    let text = mftr_client::champion_file(champion).or_else(|| official_recipe(art, champion))?;
    let mut all = FORGES.lock().unwrap_or_else(|e| e.into_inner());
    let key = (champion.to_string(), text.clone());
    if let Some(slot) = all.get_or_insert_with(Default::default).get(&key) {
        return Some(slot.clone());
    }
    let slot = Arc::new(ForgeSlot {
        state: std::sync::atomic::AtomicU8::new(FORGE_CHECKING),
        result: std::sync::Mutex::new(None),
        done: std::sync::Condvar::new(),
    });
    all.as_mut().expect("made above").insert(key, slot.clone());
    let cache = FORGE_CACHE.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let job = ForgeJob {
        art: art.to_string(),
        champion: champion.to_string(),
        text,
        cache,
        slot: slot.clone(),
        looked: false,
    };
    let mut q = queue();
    q.jobs.push(job);
    q.staff();
    Some(slot)
}

/// An official champion's recipe, read once: `forge_state` is asked for every frame.
fn official_recipe(art: &str, champion: &str) -> Option<String> {
    type Read = std::collections::HashMap<(String, String), Option<String>>;
    static READ: std::sync::Mutex<Option<Read>> = std::sync::Mutex::new(None);
    let mut read = READ.lock().unwrap_or_else(|e| e.into_inner());
    read.get_or_insert_with(Default::default)
        .entry((art.to_string(), champion.to_string()))
        .or_insert_with(|| mftr_forge::official_recipe(std::path::Path::new(art), champion))
        .clone()
}

/// A forge's thread: one job after another, until there are none.
fn forge_worker() {
    loop {
        let mut job = {
            let mut q = queue();
            let Some(job) = q.next() else {
                q.alive -= 1;
                return;
            };
            if job.looked {
                q.forging += 1;
                q.share_threads();
            }
            job
        };
        if !job.looked {
            job.looked = true;
            // A kept file is read with care, but a panic must not leave anyone waiting.
            let kept = std::panic::catch_unwind(|| kept_model(&job)).unwrap_or(None);
            if let Some(pack) = kept {
                finish_forge(&job.slot, Ok(Some(pack)));
                continue;
            }
            let mut q = queue();
            if QUITTING.load(std::sync::atomic::Ordering::Relaxed) {
                finish_forge(&job.slot, Err(mftr_forge::STOPPED.to_string()));
            } else {
                job.slot.state.store(FORGE_WAITING, std::sync::atomic::Ordering::Release);
                q.jobs.push(job);
            }
            continue;
        }
        job.slot.state.store(FORGE_BUILDING, std::sync::atomic::Ordering::Release);
        let r = forge_now(&job.art, &job.champion, &job.text);
        // One that lacks effects or sounds for a mistake in a pack isn't kept: it would go on lacking
        // them without a word.
        if let Ok(Some(pack)) = &r
            && !lacks_something(&job.art, &job.text)
        {
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| keep_model(&job, pack)));
        }
        finish_forge(&job.slot, r);
        let mut q = queue();
        q.forging -= 1;
        q.share_threads();
    }
}

fn finish_forge(slot: &ForgeSlot, r: Forged) {
    *slot.result.lock().unwrap_or_else(|e| e.into_inner()) = Some(r);
    slot.state.store(FORGE_DONE, std::sync::atomic::Ordering::Release);
    slot.done.notify_all();
}

/// Where a job's model is kept between launches, and the key it must have there.
fn kept_at(job: &ForgeJob) -> Option<(std::path::PathBuf, String)> {
    let dir = job.cache.as_deref()?;
    let print = ART_PRINT.get_or_init(|| art_fingerprint(std::path::Path::new(&job.art)));
    // The recipe by content id (D83): a crafted file can't share another's kept model.
    let recipe = mftr_net::content::ContentId::of(&job.text);
    let key = format!("{}|{print}|{recipe}", env!("MFTR_FORGE_BUILD"));
    // Named by the recipe's content id alone, never by anything in the file (11 §6): a
    // champion's name comes from whoever made it, and one like `../x` or `C:/x` would put
    // the file outside the cache.
    Some((dir.join(format!("{recipe}.forged")), key))
}

/// The model kept from an earlier forge with the same code, art and recipe.
fn kept_model(job: &ForgeJob) -> Option<Arc<mftr_pack::Loaded>> {
    let (path, key) = kept_at(job)?;
    let pack = mftr_pack::cache::read(&std::fs::read(&path).ok()?, &key).ok()?;
    // Used now: the quota removes the least recently used first.
    let _ = std::fs::File::options().write(true).open(&path).and_then(|f| f.set_modified(std::time::SystemTime::now()));
    Some(Arc::new(pack))
}

/// Keep a forged model for next time.
fn keep_model(job: &ForgeJob, pack: &mftr_pack::Loaded) {
    let Some((path, key)) = kept_at(job) else { return };
    // Written aside, then moved over: a half-written file is never read as a whole one.
    let tmp = path.with_extension("forged.tmp");
    let _ = std::fs::create_dir_all(path.parent().expect("a file in the cache's folder"))
        .and_then(|_| std::fs::write(&tmp, mftr_pack::cache::write(pack, &key)))
        .and_then(|_| std::fs::rename(&tmp, &path));
}

/// How much the kept models may take on disk (11 §6): about 250 champions. Every custom
/// champion a player meets is kept, so without a cap the folder only grows.
const FORGE_CACHE_QUOTA: u64 = 1 << 30;

/// Whether `name` is a kept model's file name: its recipe's content id in hex, `.forged`.
fn kept_name(name: &str) -> bool {
    name.strip_suffix(".forged").is_some_and(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// Remove from `dir` the forge's files that aren't kept models now (older versions named them
/// by champion; a `.tmp` is half-written), then the least recently used kept models past
/// `quota` bytes. A model's time is when it was last written or read (`forge_kept` touches
/// it). Only the forge's own files (`.forged`, `.forged.tmp`) are ever removed.
fn prune_forge_cache(dir: &std::path::Path, quota: u64) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut kept = Vec::new();
    for e in rd.flatten() {
        let Ok(m) = e.metadata() else { continue };
        let name = e.file_name().to_string_lossy().into_owned();
        if !m.is_file() || !(name.ends_with(".forged") || name.ends_with(".forged.tmp")) {
            continue;
        }
        if !kept_name(&name) {
            let _ = std::fs::remove_file(e.path());
            continue;
        }
        let t = m.modified().unwrap_or(std::time::UNIX_EPOCH);
        kept.push((t, m.len(), e.path()));
    }
    kept.sort_by_key(|k| std::cmp::Reverse(k.0));
    let mut total = 0u64;
    for (_, len, path) in kept {
        total += len;
        if total > quota {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// The art the forge reads (the biped library, the creator bases and their parts, the
/// champions' move packs): every file's path, size and time, hashed. A self-update replaces
/// the art folder, so it changes this and the champions are rebuilt once.
fn art_fingerprint(art: &std::path::Path) -> String {
    fn walk(dir: &std::path::Path, out: &mut Vec<(String, u64, u128)>, art: &std::path::Path) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, out, art);
                continue;
            }
            // Sources (Blender files, build scripts, notes) aren't what the game reads.
            let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("");
            if matches!(ext, "blend" | "blend1" | "py" | "md") {
                continue;
            }
            let Ok(m) = e.metadata() else { continue };
            let t = m
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_nanos());
            let rel = p.strip_prefix(art).unwrap_or(&p).to_string_lossy().replace('\\', "/");
            out.push((rel, m.len(), t));
        }
    }
    let mut all = Vec::new();
    for d in ["library", "creator", "wardrobe", "champions", "audio/moves"] {
        walk(&art.join(d), &mut all, art);
    }
    all.sort();
    let mut bytes = Vec::new();
    for (p, len, t) in &all {
        bytes.extend_from_slice(p.as_bytes());
        bytes.extend_from_slice(&len.to_le_bytes());
        bytes.extend_from_slice(&t.to_le_bytes());
    }
    format!("{:016x}", mftr_pack::cache::fnv1a64(&bytes))
}

/// Forge a champion file's looks. The file may come from any server or player (D83), so a panic
/// in the reader or the forge is an error (the champion gets the stand-in model), not a crash
/// and not a worker that never finishes.
fn forge_now(art: &str, champion: &str, text: &str) -> Forged {
    std::panic::catch_unwind(|| forge_unguarded(art, champion, text))
        .unwrap_or_else(|_| Err("the forge failed on this champion file (a bug: please report it)".to_string()))
}

fn lacks_something(art: &str, text: &str) -> bool {
    match (mftr_forge::looks::of_champion_file(text), catalog_quiet(art)) {
        (Ok(Some(looks)), Ok(cat)) => cat.lacks_something(&looks),
        _ => false,
    }
}

fn forge_unguarded(art: &str, champion: &str, text: &str) -> Forged {
    let Some(looks) = mftr_forge::looks::of_champion_file(text).map_err(|e| format!("its looks: {e}"))? else {
        return Ok(None);
    };
    let cat = catalog_quiet(art)?;
    cat.forge_unless(champion, &looks, &QUITTING).map(|p| Some(Arc::new(p)))
}

/// `catalog` for a worker thread: the error comes back instead of going to Godot's log.
fn catalog_quiet(art: &str) -> Result<Arc<mftr_forge::Catalog>, String> {
    let mut c = CATALOG.lock().unwrap_or_else(|e| e.into_inner());
    if c.is_none() {
        let cat = mftr_forge::Catalog::load_unless(std::path::Path::new(art), &QUITTING)
            .map_err(|e| format!("catalog: {e}"))?;
        note_problems(&cat);
        *c = Some(Arc::new(cat));
    }
    Ok(c.clone().expect("loaded above"))
}

impl MftrModel {
    /// A model of a pack built here (the creator's preview, CR3).
    pub(crate) fn from_pack(pack: Arc<mftr_pack::Loaded>) -> Gd<MftrModel> {
        Gd::from_init_fn(|base| MftrModel { base, pack, regions: true })
    }
}

#[godot_api]
impl MftrModel {
    /// Check and register a champion file from disk (`--champion-file`, the creator): its
    /// champion's name, or "" if it was refused (the reason goes to the error log).
    #[func]
    fn load_champion_file(path: GString) -> GString {
        let path = path.to_string();
        match std::fs::read_to_string(&path)
            .map_err(|e| e.to_string())
            .and_then(|t| mftr_client::load_champion_file(&t))
        {
            Ok(id) => GString::from(id.def().name),
            Err(e) => {
                godot_error!("MFTR champion file {path} refused: {e}");
                GString::new()
            }
        }
    }

    /// Forge the model of `champion` from its champion file's looks and the catalog under `art`
    /// (CR2, `mftr-forge`): a server's custom champion's file, else an official champion's recipe
    /// (`art/champions/<id>/<id>.champion.ron`, the redesigns); `null` with no file or no looks.
    /// Forging takes seconds, so it runs on a worker thread and is kept: one already started
    /// (`forge_start`) is waited for here, only for what's left of it.
    #[func]
    fn forge(art: GString, champion: GString) -> Option<Gd<MftrModel>> {
        let slot = start_forge(&art.to_string(), &champion.to_string())?;
        put_first(vec![champion.to_string()]);
        let mut r = slot.result.lock().unwrap_or_else(|e| e.into_inner());
        while r.is_none() {
            r = slot.done.wait(r).unwrap_or_else(|e| e.into_inner());
        }
        tell_problems();
        match r.as_ref().expect("waited for") {
            Ok(Some(pack)) => {
                let pack = pack.clone();
                Some(Gd::from_init_fn(|base| MftrModel { base, pack, regions: false }))
            }
            Ok(None) => None,
            Err(e) => {
                godot_error!("MFTR {champion} couldn't be forged: {e}");
                None
            }
        }
    }

    /// Which champion file `champion` (a name) is drawn from here: a short content id, or ""
    /// with none. A champion brought again with new looks keeps its name (D83), so caches of
    /// its model and portrait are keyed by this too.
    #[func]
    fn champion_file_key(champion: GString) -> GString {
        mftr_client::champion_file(&champion.to_string()).map_or_else(GString::new, |t| {
            GString::from(format!("{:016x}", mftr_net::content::ContentId::of(&t).short()).as_str())
        })
    }

    /// Start forging `champion` on a worker thread (see `forge`), if it has looks to forge
    /// and isn't started yet: the client does this for the whole roster as it opens.
    #[func]
    fn forge_start(art: GString, champion: GString) {
        start_forge(&art.to_string(), &champion.to_string());
    }

    /// Forge these champions before any other still waiting, the first of them first: they're
    /// about to be played or looked at.
    #[func]
    fn forge_first(champions: PackedStringArray) {
        put_first(champions.as_slice().iter().map(|c| c.to_string()).collect());
    }

    /// Whether `forge` would return at once: the forge is done, or there's nothing to forge.
    #[func]
    fn forge_ready(art: GString, champion: GString) -> bool {
        matches!(Self::forge_state(art, champion), 0 | 3)
    }

    /// Where `champion`'s forge is: 0 nothing to forge, 1 looking in the cache, 2 forging
    /// (not kept, or kept from other code, art or recipe), 3 done, 4 waiting to be forged.
    #[func]
    fn forge_state(art: GString, champion: GString) -> i64 {
        match start_forge(&art.to_string(), &champion.to_string()) {
            None => 0,
            Some(slot) => slot.state.load(std::sync::atomic::Ordering::Acquire) as i64,
        }
    }

    /// Keep forged models in `dir` between launches (the player's data folder), from now on.
    /// The folder is pruned first: what isn't a kept model goes, then the least recently used
    /// past [`FORGE_CACHE_QUOTA`].
    #[func]
    fn set_forge_cache(dir: GString) {
        let dir = std::path::PathBuf::from(dir.to_string());
        prune_forge_cache(&dir, FORGE_CACHE_QUOTA);
        *FORGE_CACHE.lock().unwrap_or_else(|e| e.into_inner()) = Some(dir);
    }

    /// Loads and validates `<id>.glb` and its `<id>.anims.ron` (an absolute path). `null` if it
    /// fails validation or can't be read (the reason goes to the error log).
    #[func]
    fn load(path: GString) -> Option<Gd<MftrModel>> {
        match mftr_pack::load_what_works(std::path::Path::new(&path.to_string())) {
            Ok((pack, lost)) => {
                for e in lost {
                    godot_error!("MFTR model: {e}");
                }
                Some(Gd::from_init_fn(|base| MftrModel { base, pack: Arc::new(pack), regions: false }))
            }
            Err(e) => {
                godot_error!("MFTR model refused: {e}");
                None
            }
        }
    }

    /// Triangles drawn (the creator's budget meter, 20 §7.2).
    #[func]
    fn triangles(&self) -> i64 {
        self.pack.model.triangles() as i64
    }

    /// The material slot of each surface of the mesh `instantiate` builds, in order.
    #[func]
    fn surface_slots(&self) -> PackedStringArray {
        let m = &self.pack.model;
        m.meshes
            .iter()
            .flatten()
            .map(|p| GString::from(p.material.and_then(|i| m.materials.get(i)).map_or("cloth", |s| s.as_str())))
            .collect()
    }

    /// The paint image of surface `i` (CR5b, D70: a forged champion's brush strokes and
    /// decals), for the shader's `paint`; `null` for surfaces without one.
    #[func]
    fn surface_paint(&self, i: i64) -> Option<Gd<ImageTexture>> {
        let prim = self.pack.model.meshes.iter().flatten().nth(usize::try_from(i).ok()?)?;
        let p = prim.paint.as_ref()?;
        let data = PackedByteArray::from(p.rgba.as_slice());
        let img = Image::create_from_data(p.size as i32, p.size as i32, false, ImageFormat::RGBA8, &data)?;
        ImageTexture::create_from_image(&img)
    }

    /// A new `Node3D` with a `Skeleton3D` ("Skeleton", in the rest pose) and the skinned mesh
    /// under it ("Mesh"). Materials are left to the caller (`surface_slots`).
    #[func]
    fn instantiate(&self) -> Gd<Node3D> {
        let lib = &self.pack.library;
        let mut skeleton = Skeleton3D::new_alloc();
        skeleton.set_name("Skeleton");
        for (i, name) in lib.rig.names.iter().enumerate() {
            skeleton.add_bone(name.as_str());
            let rest = transform(&lib.rig.rest[i]);
            skeleton.set_bone_rest(i as i32, rest);
        }
        for (i, parent) in lib.rig.parents.iter().enumerate() {
            if let Some(p) = parent {
                skeleton.set_bone_parent(i as i32, *p as i32);
            }
        }
        skeleton.reset_bone_poses();
        // The skin binds each bone where the mesh was built around it: its rest, except a face
        // bone whose rest carries a sculpted face (21 §2.3), which binds where it was before.
        // So the face shows at rest and in every pose, with no mesh rebuilt.
        let mut global: Vec<Transform3D> = Vec::with_capacity(lib.rig.bind.len());
        for (i, b) in lib.rig.bind.iter().enumerate() {
            let local = transform(b);
            let g = match lib.rig.parents[i] {
                Some(p) => global[p] * local,
                None => local,
            };
            global.push(g);
        }
        let mut skin = Skin::new_gd();
        for (i, g) in global.iter().enumerate() {
            skin.add_bind(i as i32, g.affine_inverse());
        }
        let skin = Some(skin);

        let mesh = self.build_mesh(true);
        let mut mesh_node = MeshInstance3D::new_alloc();
        mesh_node.set_name("Mesh");
        mesh_node.set_mesh(&mesh);
        if let Some(skin) = skin {
            mesh_node.set_skin(&skin);
        }
        mesh_node.set_skeleton_path("..");
        skeleton.add_child(&mesh_node);

        let mut root = Node3D::new_alloc();
        root.set_name("Model");
        root.add_child(&skeleton);
        root
    }

    /// A static copy of the mesh, without bone weights (map props: drawn in batches with
    /// `MultiMeshInstance3D`, they have nothing to animate).
    #[func]
    fn static_mesh(&self) -> Gd<ArrayMesh> {
        self.build_mesh(false)
    }

    /// The spring-bone chains (22 §4.5, BW6): a champion's `extra_<chain>_<n>` chains that no
    /// clip keys (a forged champion's hair and cloth; an official champion's cape is baked into
    /// its clips, and a siege cart's barrel is no cloth), as `[chain, root bone, end bone]`.
    #[func]
    fn spring_chains(&self) -> VarArray {
        if self.pack.kind != "champion" {
            return VarArray::new();
        }
        let m = &self.pack.model;
        let keyed: std::collections::HashSet<&str> = m
            .animations
            .iter()
            .flat_map(|a| a.channels.iter())
            .filter_map(|c| m.nodes.get(c.node).map(|n| n.name.as_str()))
            .collect();
        let mut chains: std::collections::BTreeMap<&str, (u32, u32, bool)> = Default::default();
        for name in &self.pack.library.rig.names {
            let Some((chain, n)) = name.strip_prefix("extra_").and_then(|r| r.rsplit_once('_')) else { continue };
            let Ok(n) = n.parse::<u32>() else { continue };
            let e = chains.entry(chain).or_insert((u32::MAX, 0, false));
            e.0 = e.0.min(n);
            e.1 = e.1.max(n);
            e.2 |= keyed.contains(name.as_str());
        }
        // A chain is a line, each bone under the one before: a bow's limbs (`extra_bow_1..4`, two
        // limbs off the hand) and its string aren't, and swing only with the clips that draw them.
        let line = |chain: &str, first: u32, last: u32| {
            (first + 1..=last).all(|n| {
                m.node_by_name(&format!("extra_{chain}_{n}"))
                    .and_then(|i| m.nodes[i].parent)
                    .is_some_and(|p| m.nodes[p].name == format!("extra_{chain}_{}", n - 1))
            })
        };
        let mut out = VarArray::new();
        for (chain, (first, last, keyed)) in chains {
            if keyed || first == u32::MAX || !line(chain, first, last) {
                continue;
            }
            let mut row = VarArray::new();
            row.push(&GString::from(chain).to_variant());
            row.push(&GString::from(format!("extra_{chain}_{first}").as_str()).to_variant());
            row.push(&GString::from(format!("extra_{chain}_{last}").as_str()).to_variant());
            out.push(&row.to_variant());
        }
        out
    }

    /// The sidecar's kind: `champion`, `library`, `minion`, `rig` or `prop`.
    #[func]
    fn kind(&self) -> GString {
        GString::from(self.pack.kind.as_str())
    }

    /// The pack's VFX (A4b, `<id>.vfx.ron`): `[{ event, kit, ramp: PackedColorArray, count, size,
    /// speed, lifetime }]`, with -1 for knobs the pack leaves to the kit's defaults.
    #[func]
    fn vfx(&self) -> VarArray {
        let mut out = VarArray::new();
        for e in self.pack.vfx.iter().flat_map(|f| &f.effects) {
            let mut d = VarDictionary::new();
            d.set("event", e.event.as_str());
            d.set("kit", e.kit.as_str());
            let ramp: PackedColorArray = e.ramp.iter().map(|&(r, g, b)| Color::from_rgb(r, g, b)).collect();
            d.set("ramp", &ramp);
            d.set("count", e.count.map_or(-1, |c| c as i64));
            d.set("size", e.size.unwrap_or(-1.0));
            d.set("speed", e.speed.unwrap_or(-1.0));
            d.set("lifetime", e.lifetime.unwrap_or(-1.0));
            d.set("arc", e.arc.unwrap_or(140.0));
            d.set("tilt", e.tilt.unwrap_or(0.0));
            out.push(&d.to_variant());
        }
        out
    }

    /// The pack's sounds (A4c, `<id>.sfx.ron` and `sfx/*.ogg`, decoded by `mftr-pack`):
    /// `[{ name, events: PackedStringArray, volume, pitch, stream: AudioStreamWAV }]`.
    #[func]
    fn sounds(&self) -> VarArray {
        sounds_for_godot(&self.pack.sounds)
    }

    /// The sounds of a champion whose own model isn't there yet, as `sounds()` gives them: `glb` is
    /// where it will be. Nothing once it is.
    #[func]
    fn sounds_ahead(glb: GString) -> VarArray {
        let glb = std::path::PathBuf::from(glb.to_string());
        if glb.exists() || !mftr_pack::sfx_path(&glb).exists() {
            return VarArray::new();
        }
        let (sounds, problems) = mftr_pack::sounds_ahead(&glb);
        for p in problems {
            godot_error!("MFTR: {}: {p}", glb.display());
        }
        sounds_for_godot(&sounds)
    }

    /// Starts decoding the game's own sound banks, `<art>/audio/<id>/export` for each of `ids`
    /// (26 §5), on a thread of their own. `bank_take` collects them.
    #[func]
    fn bank_start(art: GString, ids: PackedStringArray) {
        let art = std::path::PathBuf::from(art.to_string());
        let ids: Vec<String> = ids.as_slice().iter().map(|s| s.to_string()).collect();
        let (done, sounds) = std::sync::mpsc::channel();
        let worker = std::thread::spawn(move || {
            // Nobody left to take them: it stops.
            mftr_pack::sfx::stream_banks(&art.join("audio"), &ids, heard_first, |s| done.send(s).is_ok())
        });
        // One a scene started and left before taking it: never dropped while it runs, or it could
        // still be running as the library is unloaded.
        let before = BANKS.lock().unwrap_or_else(|e| e.into_inner()).replace(Banks { sounds, worker });
        let mut left = LEFT_BANKS.lock().unwrap_or_else(|e| e.into_inner());
        for done in left.extract_if(.., |w| w.is_finished()) {
            let _ = done.join();
        }
        left.extend(before.map(|b| b.worker));
    }

    /// The banks' sounds decoded since, as `sounds()` gives a champion's: as many as fit in `ms`
    /// of this frame. Call it every frame until `bank_done`.
    #[func]
    fn bank_take(ms: f64) -> VarArray {
        let began = std::time::Instant::now();
        let mut out = VarArray::new();
        let mut banks = BANKS.lock().unwrap_or_else(|e| e.into_inner());
        let Some(b) = banks.as_ref() else { return out };
        loop {
            match b.sounds.try_recv() {
                Ok(s) => out.extend_array(&sounds_for_godot(&[s])),
                Err(std::sync::mpsc::TryRecvError::Empty) => return out,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => break,
            }
            if began.elapsed().as_secs_f64() * 1000.0 >= ms {
                return out;
            }
        }
        // All of them are taken.
        match banks.take().map(|b| b.worker.join()) {
            Some(Ok(problems)) => {
                for p in problems {
                    godot_error!("MFTR sound bank: {p}");
                }
            }
            _ => {
                godot_error!("MFTR: the sound banks couldn't be read");
            }
        }
        out
    }

    /// Whether every sound of the banks has been taken (or could not be read).
    #[func]
    fn bank_done() -> bool {
        BANKS.lock().unwrap_or_else(|e| e.into_inner()).is_none()
    }

    /// A new animator for one instance of this model.
    #[func]
    fn new_animator(&self) -> Gd<MftrAnimator> {
        let mut animator = Animator::new(&self.pack.library);
        // Minions' and monsters' attacks have no timing on the wire: they play out whole.
        animator.finish_attacks = matches!(self.pack.kind.as_str(), "minion" | "monster");
        Gd::from_init_fn(|base| MftrAnimator { base, pack: self.pack.clone(), animator, written: (None, Vec::new()) })
    }
}

/// A bone's position and scale.
type Placed = ([f32; 3], [f32; 3]);

/// Drives one model's skeleton from simulation state (10 §6).
#[derive(GodotClass)]
#[class(base = RefCounted, no_init)]
pub struct MftrAnimator {
    base: Base<RefCounted>,
    pack: Arc<mftr_pack::Loaded>,
    animator: Animator,
    /// The skeleton `drive` posed last, and each bone's position and scale there.
    written: (Option<InstanceId>, Vec<Placed>),
}

#[godot_api]
impl MftrAnimator {
    /// An instant cast in `slot` (0 = q … 5 = f) or `-1` for an attack: play its clip from `fire`
    /// (A6; the drive never shows casts without a windup).
    #[func]
    fn pulse(&mut self, slot: i64, stage: i64) {
        let kind = if slot < 0 {
            ActionKind::Attack { variant: 1 }
        } else {
            ActionKind::Cast { slot: slot as u8, variant: stage as u8 }
        };
        self.animator.pulse(&self.pack.library, kind);
    }

    /// Pose `skeleton` as clip `name` is at `time` seconds (reviews and lineups); false if the
    /// pack has no such clip.
    #[func]
    fn pose_clip(&mut self, mut skeleton: Gd<Skeleton3D>, name: GString, time: f32) -> bool {
        let lib = &self.pack.library;
        let Some(clip) = lib.clip(&name.to_string()) else { return false };
        self.written.0 = None;
        for (i, p) in lib.sample(clip, time).iter().enumerate() {
            let i = i as i32;
            skeleton.set_bone_pose_position(i, Vector3::new(p.t[0], p.t[1], p.t[2]));
            skeleton.set_bone_pose_rotation(i, Quaternion::new(p.r[0], p.r[1], p.r[2], p.r[3]));
            skeleton.set_bone_pose_scale(i, Vector3::new(p.s[0], p.s[1], p.s[2]));
        }
        true
    }

    /// Pose `skeleton` as clip `a` at `time_a` crossfading into clip `b` at `time_b` by `w`
    /// (0 = all `a`, 1 = all `b`): characters the client drives itself, like the shopkeepers
    /// (19 §4), moving from one clip into the next. False if either clip is missing.
    #[func]
    fn pose_mix(
        &mut self,
        mut skeleton: Gd<Skeleton3D>,
        a: GString,
        time_a: f32,
        b: GString,
        time_b: f32,
        w: f32,
    ) -> bool {
        let lib = &self.pack.library;
        let (Some(ca), Some(cb)) = (lib.clip(&a.to_string()), lib.clip(&b.to_string())) else { return false };
        self.written.0 = None;
        let mut pose = lib.sample(ca, time_a);
        mftr_pack::pose::blend(&mut pose, &lib.sample(cb, time_b), w.clamp(0.0, 1.0), None);
        for (i, p) in pose.iter().enumerate() {
            let i = i as i32;
            skeleton.set_bone_pose_position(i, Vector3::new(p.t[0], p.t[1], p.t[2]));
            skeleton.set_bone_pose_rotation(i, Quaternion::new(p.r[0], p.r[1], p.r[2], p.r[3]));
            skeleton.set_bone_pose_scale(i, Vector3::new(p.s[0], p.s[1], p.s[2]));
        }
        true
    }

    /// Clip `name`'s length in seconds (-1 if the pack lacks it).
    #[func]
    fn clip_length(&self, name: GString) -> f32 {
        let lib = &self.pack.library;
        lib.clip(&name.to_string()).map_or(-1.0, |c| lib.clips[c].length)
    }

    /// Whether an attack or cast is being shown, its follow-through included.
    #[func]
    fn acting(&self) -> bool {
        self.animator.action_time().is_some()
    }

    /// When marker `marker` of clip `name` is, in seconds (-1 without one).
    #[func]
    fn clip_marker(&self, name: GString, marker: GString) -> f32 {
        let lib = &self.pack.library;
        lib.clip(&name.to_string()).and_then(|c| lib.clips[c].marker(&marker.to_string())).unwrap_or(-1.0)
    }

    /// Advance `dt` seconds and pose `skeleton`. `unit` is an `own_status()` or
    /// `remote_units()` entry (`dead`, `stunned`, `rooted`, `dashing` and the `anim_*` keys);
    /// `speed` is the displayed ground speed in u/s. Returns what happened, for sounds (A4c):
    /// `"foot"` for a footstep, `"attack"` or a slot's action (`"q"` … `"f"`) for a windup's start,
    /// `"fire:<action>"` when that action passes its `fire` marker, and `"beat:<action>"` with it
    /// when it was cast on the beat (25). A blow with empty hands (`bare`) is `"attack4"`.
    #[func]
    fn drive(&mut self, mut skeleton: Gd<Skeleton3D>, unit: VarDictionary, speed: f32, dt: f32) -> PackedStringArray {
        let flag = |k: &str| unit.get(k).and_then(|v| v.try_to::<bool>().ok()).unwrap_or(false);
        let int = |k: &str| unit.get(k).and_then(|v| v.try_to::<i64>().ok()).unwrap_or(0);
        let text =
            |k: &str| unit.get(k).and_then(|v| v.try_to::<GString>().ok()).map(|s| s.to_string()).unwrap_or_default();
        let kind = match text("anim_action").as_str() {
            "attack" => {
                let bare = if flag("bare") { BARE_BLOW } else { 0 };
                Some(ActionKind::Attack { variant: int("anim_variant") as u8 | bare })
            }
            "cast" => Some(ActionKind::Cast { slot: int("anim_slot") as u8, variant: int("anim_stage") as u8 }),
            "continue" => Some(ActionKind::Continue),
            _ => None,
        };
        let progress = unit.get("anim_progress").and_then(|v| v.try_to::<f64>().ok()).filter(|p| *p >= 0.0);
        let phase = if text("anim_phase") == "follow" { Phase::FollowThrough } else { Phase::Windup };
        let drive = Drive {
            dt,
            speed,
            turn: unit.get("turn").and_then(|v| v.try_to::<f64>().ok()).unwrap_or(0.0) as f32,
            dashing: flag("dashing"),
            dash_slot: (int("dash_slot") >= 0 && unit.contains_key("dash_slot")).then(|| int("dash_slot") as u8),
            stunned: flag("stunned"),
            rooted: flag("rooted"),
            dead: flag("dead"),
            hit: flag("hit"),
            landed: flag("landed"),
            ready: flag("formed"),
            bare: flag("bare"),
            flying: unit
                .get("flying")
                .is_some_and(|v| v.try_to::<bool>().unwrap_or_else(|_| v.try_to::<f64>().is_ok_and(|left| left > 0.0))),
            action: kind.map(|kind| Action { kind, phase, progress: progress.map(|p| p as f32) }),
        };
        let pose = self.animator.advance(&self.pack.library, &drive);
        // Few bones move or scale from frame to frame: write those that did (D84). Rotations
        // always, since the face's gaze and blinks turn bones between two drives.
        let id = skeleton.instance_id();
        if self.written.0 != Some(id) || self.written.1.len() != pose.len() {
            self.written = (Some(id), Vec::new());
        }
        let last = &mut self.written.1;
        let all = last.is_empty();
        // Out of the camera's view (`unseen`): time goes on and its events play, but nobody
        // sees the pose, and leaving the skeleton alone spares the engine posing and skinning it.
        let unseen = flag("unseen") && !all;
        for (i, p) in pose.iter().enumerate().filter(|_| !unseen) {
            let b = i as i32;
            skeleton.set_bone_pose_rotation(b, Quaternion::new(p.r[0], p.r[1], p.r[2], p.r[3]));
            if all || last[i].0 != p.t {
                skeleton.set_bone_pose_position(b, Vector3::new(p.t[0], p.t[1], p.t[2]));
            }
            if all || last[i].1 != p.s {
                skeleton.set_bone_pose_scale(b, Vector3::new(p.s[0], p.s[1], p.s[2]));
            }
        }
        if !unseen {
            last.clear();
            last.extend(pose.iter().map(|p| (p.t, p.s)));
        }
        let action = |k: &ActionKind| match k {
            ActionKind::Attack { variant } if variant & BARE_BLOW != 0 => Some("attack4"),
            ActionKind::Attack { .. } => Some("attack"),
            ActionKind::Cast { slot, variant } => Some(variant::action(*slot, *variant)).filter(|a| !a.is_empty()),
            ActionKind::Continue => None,
        };
        self.animator
            .events
            .iter()
            .flat_map(|e| {
                // A blow struck on the beat says so too (25).
                let beat = match e {
                    AnimEvent::Fire(k @ ActionKind::Cast { variant: v, .. }) if v & variant::ON_BEAT != 0 => {
                        action(k).map(|a| format!("beat:{a}"))
                    }
                    _ => None,
                };
                let name = match e {
                    AnimEvent::Foot => Some("foot".to_string()),
                    AnimEvent::Start(k) => action(k).map(str::to_string),
                    AnimEvent::Fire(k) => action(k).map(|a| format!("fire:{a}")),
                };
                name.into_iter().chain(beat)
            })
            .map(|s| GString::from(s.as_str()))
            .collect()
    }
}

impl MftrModel {
    /// The mesh with its vertex colors and one surface per material slot (`surface_slots`);
    /// `skinned` adds the bone weights for the skeleton `instantiate` builds.
    fn build_mesh(&self, skinned: bool) -> Gd<ArrayMesh> {
        let lib = &self.pack.library;
        let mut mesh = ArrayMesh::new_gd();
        // Region k (face bone k - 1, 0 = none) as UV2.x = k / 256: the shader reads it back.
        let regions = if self.regions { mftr_forge::face::vertex_regions(&self.pack.model) } else { Vec::new() };
        let region_of = regions.iter().flatten();
        for (prim, reg) in
            self.pack.model.meshes.iter().flatten().zip(region_of.map(Some).chain(std::iter::repeat(None)))
        {
            let n = prim.positions.len();
            // Shading normals smooth across gentle bends and crisp at creases (D80): a vertex
            // on a crease is split, one copy per side. `src` is each new vertex's original.
            let sm = auto_smooth(&prim.positions, &prim.indices, CREASE_COS);
            let src = &sm.source;
            let mut arrays = VarArray::new();
            arrays.resize(ArrayType::MAX.ord() as usize, &Variant::nil());
            let verts: PackedVector3Array = src
                .iter()
                .map(|&v| {
                    let p = prim.positions[v as usize];
                    Vector3::new(p[0], p[1], p[2])
                })
                .collect();
            let norms: PackedVector3Array = sm.normals.iter().map(|p| Vector3::new(p[0], p[1], p[2])).collect();
            // The outline hull grows along the welded smooth normal, carried as the tangent so it
            // skins with the mesh: grown along the split normals, the hull would crack at creases.
            let hull: PackedFloat32Array = sm.hull.iter().flat_map(|h| [h[0], h[1], h[2], 1.0]).collect();
            arrays.set(ArrayType::VERTEX.ord() as usize, &verts.to_variant());
            arrays.set(ArrayType::NORMAL.ord() as usize, &norms.to_variant());
            arrays.set(ArrayType::TANGENT.ord() as usize, &hull.to_variant());
            if prim.colors.len() == n {
                let colors: PackedColorArray = src
                    .iter()
                    .map(|&v| {
                        let c = prim.colors[v as usize];
                        Color::from_rgba(c[0], c[1], c[2], c[3])
                    })
                    .collect();
                arrays.set(ArrayType::COLOR.ord() as usize, &colors.to_variant());
            }
            if prim.uvs.len() == n {
                let uvs: PackedVector2Array = src
                    .iter()
                    .map(|&v| {
                        let u = prim.uvs[v as usize];
                        Vector2::new(u[0], u[1])
                    })
                    .collect();
                arrays.set(ArrayType::TEX_UV.ord() as usize, &uvs.to_variant());
            }
            if let Some(r) = reg.filter(|r| r.len() == n && r.iter().any(|&x| x > 0)) {
                let uv2: PackedVector2Array =
                    src.iter().map(|&v| Vector2::new(r[v as usize] as f32 / 256.0, 0.0)).collect();
                arrays.set(ArrayType::TEX_UV2.ord() as usize, &uv2.to_variant());
            }
            if skinned && prim.joints.len() == n && prim.weights.len() == n {
                let map = &lib.joint_to_bone;
                let bones: PackedInt32Array = src
                    .iter()
                    .flat_map(|&v| prim.joints[v as usize].map(|x| map.get(x as usize).copied().unwrap_or(0) as i32))
                    .collect();
                let weights: PackedFloat32Array = src.iter().flat_map(|&v| prim.weights[v as usize]).collect();
                arrays.set(ArrayType::BONES.ord() as usize, &bones.to_variant());
                arrays.set(ArrayType::WEIGHTS.ord() as usize, &weights.to_variant());
            }
            // glTF fronts are counter-clockwise; Godot's are clockwise.
            let index: PackedInt32Array =
                sm.indices.chunks(3).flat_map(|t| [t[0] as i32, t[2] as i32, t[1] as i32]).collect();
            arrays.set(ArrayType::INDEX.ord() as usize, &index.to_variant());
            // A skinned mesh carries where each vertex rests (CUSTOM0), so what's painted on it by
            // place (cloth's folds, 29 §4.8) moves with the body instead of swimming over it.
            let mut flags = 0u64;
            if skinned {
                let rest: PackedFloat32Array = src.iter().flat_map(|&v| prim.positions[v as usize]).collect();
                arrays.set(ArrayType::CUSTOM0.ord() as usize, &rest.to_variant());
                flags = (ArrayCustomFormat::RGB_FLOAT.ord() as u64) << ArrayFormat::CUSTOM0_SHIFT.ord();
            }
            mesh.add_surface_from_arrays_ex(PrimitiveType::TRIANGLES, &arrays)
                .flags(ArrayFormat::from_ord(flags))
                .done();
        }
        mesh
    }
}

fn transform(t: &Trs) -> Transform3D {
    let basis = Basis::from_quaternion(Quaternion::new(t.r[0], t.r[1], t.r[2], t.r[3]))
        .scaled(Vector3::new(t.s[0], t.s[1], t.s[2]));
    Transform3D::new(basis, Vector3::new(t.t[0], t.t[1], t.t[2]))
}

/// The angle past which two faces meet at a crease rather than a bend (D80): 60°. A limb's
/// eight-sided ring (45° a side) shades round; a plate's edge, a blade's or a rock's stays sharp.
const CREASE_COS: f32 = 0.5;

/// A mesh's shading normals, smooth where faces bend and split at creases.
struct Smoothed {
    /// Per new vertex: the original vertex it copies.
    source: Vec<u32>,
    /// Per new vertex: its shading normal.
    normals: Vec<[f32; 3]>,
    /// Per new vertex: the smooth normal of every face round its position, creases and seams
    /// alike (the outline hull's).
    hull: Vec<[f32; 3]>,
    /// The triangles over the new vertices.
    indices: Vec<u32>,
}

fn normalized(v: [f32; 3]) -> [f32; 3] {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if l > 1e-12 { [v[0] / l, v[1] / l, v[2] / l] } else { [0.0, 1.0, 0.0] }
}

/// Each corner's normal is the angle-weighted sum of the faces round its *position* (so a color
/// or UV seam, where the mesh splits vertices, doesn't show in the light) that meet its own face
/// within the crease angle. Corners of one vertex that come out the same share it; the rest
/// split it.
fn auto_smooth(pos: &[[f32; 3]], idx: &[u32], crease_cos: f32) -> Smoothed {
    use std::collections::HashMap;
    // Weld by position (0.1 mm).
    let mut weld_of: HashMap<[i32; 3], u32> = HashMap::new();
    let weld: Vec<u32> = pos
        .iter()
        .map(|p| {
            let k = [(p[0] * 1e4).round() as i32, (p[1] * 1e4).round() as i32, (p[2] * 1e4).round() as i32];
            let next = weld_of.len() as u32;
            *weld_of.entry(k).or_insert(next)
        })
        .collect();
    // Each face's unit normal, and its angle at each corner: a face counts toward a corner's
    // normal by the angle it spans there, so how a quad happens to be split into triangles
    // doesn't lean the normal toward one side.
    let mut unit = Vec::with_capacity(idx.len() / 3);
    let mut angles = Vec::with_capacity(idx.len() / 3);
    for t in idx.chunks(3) {
        let p = [pos[t[0] as usize], pos[t[1] as usize], pos[t[2] as usize]];
        let sub = |a: [f32; 3], b: [f32; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
        let (u, v) = (sub(p[1], p[0]), sub(p[2], p[0]));
        let f = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
        let degenerate = f[0] * f[0] + f[1] * f[1] + f[2] * f[2] < 1e-18;
        unit.push(normalized(f));
        let corner = |k: usize| {
            if degenerate {
                return 0.0;
            }
            let (e1, e2) = (normalized(sub(p[(k + 1) % 3], p[k])), normalized(sub(p[(k + 2) % 3], p[k])));
            (e1[0] * e2[0] + e1[1] * e2[1] + e1[2] * e2[2]).clamp(-1.0, 1.0).acos()
        };
        angles.push([corner(0), corner(1), corner(2)]);
    }
    // The faces round each welded position, with their angle there.
    let mut round: Vec<Vec<(u32, f32)>> = vec![Vec::new(); weld_of.len()];
    for (f, t) in idx.chunks(3).enumerate() {
        for (k, &i) in t.iter().enumerate() {
            let w = &mut round[weld[i as usize] as usize];
            if !w.iter().any(|&(g, _)| g == f as u32) {
                w.push((f as u32, angles[f][k]));
            }
        }
    }
    let sum = |faces: &mut dyn Iterator<Item = (u32, f32)>| {
        let mut s = [0.0f32; 3];
        for (g, a) in faces {
            let n = unit[g as usize];
            s = [s[0] + n[0] * a, s[1] + n[1] * a, s[2] + n[2] * a];
        }
        s
    };
    let hull_of: Vec<[f32; 3]> = round.iter().map(|fs| normalized(sum(&mut fs.iter().copied()))).collect();
    let mut out =
        Smoothed { source: Vec::new(), normals: Vec::new(), hull: Vec::new(), indices: Vec::with_capacity(idx.len()) };
    let mut made: HashMap<(u32, [i16; 3]), u32> = HashMap::new();
    for (f, t) in idx.chunks(3).enumerate() {
        let nf = unit[f];
        for &i in t {
            let w = weld[i as usize] as usize;
            let near = |&(g, _): &(u32, f32)| {
                let ng = unit[g as usize];
                nf[0] * ng[0] + nf[1] * ng[1] + nf[2] * ng[2] >= crease_cos
            };
            let s = sum(&mut round[w].iter().copied().filter(near));
            let n = if s == [0.0; 3] { nf } else { normalized(s) };
            let key = (i, [(n[0] * 4096.0) as i16, (n[1] * 4096.0) as i16, (n[2] * 4096.0) as i16]);
            let next = out.source.len() as u32;
            let v = *made.entry(key).or_insert_with(|| {
                out.source.push(i);
                out.normals.push(n);
                out.hull.push(hull_of[w]);
                next
            });
            out.indices.push(v);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    /// The game quits while a champion is being forged (this crashed it: the thread outlived
    /// the library). The only test here that forges: quitting is for good.
    #[test]
    fn quitting_stops_a_running_forge() {
        let art = concat!(env!("CARGO_MANIFEST_DIR"), "/../../art");
        let slot = start_forge(art, "Rook").expect("Rook has a recipe");
        // Well into it: the catalog is loaded, the forge itself under way.
        while CATALOG.try_lock().map_or(true, |c| c.is_none()) {
            assert_ne!(slot.state.load(std::sync::atomic::Ordering::Acquire), FORGE_DONE, "forged too soon to test");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        std::thread::sleep(std::time::Duration::from_millis(300));
        let t = std::time::Instant::now();
        stop_forges();
        println!("stopped in {:?}", t.elapsed());
        assert_eq!(slot.state.load(std::sync::atomic::Ordering::Acquire), FORGE_DONE, "the thread has ended");
        let r = slot.result.lock().unwrap();
        assert!(matches!(&*r, Some(Err(e)) if e == mftr_forge::STOPPED), "given up, not finished");
        assert!(start_forge(art, "Vesper").is_none(), "no forge starts while quitting");
    }

    #[test]
    fn who_is_wanted_is_forged_first() {
        let job = |name: &str, looked| ForgeJob {
            art: String::new(),
            champion: name.to_string(),
            text: String::new(),
            cache: None,
            slot: Arc::new(ForgeSlot {
                state: std::sync::atomic::AtomicU8::new(FORGE_CHECKING),
                result: std::sync::Mutex::new(None),
                done: std::sync::Condvar::new(),
            }),
            looked,
        };
        let mut q = ForgeQueue {
            jobs: vec![job("Ember", true), job("Rook", true), job("Vesper", true), job("Lumen", false)],
            first: vec!["Vesper".to_string(), "Rook".to_string()],
            alive: 0,
            forging: 0,
        };
        let order: Vec<String> = std::iter::from_fn(|| q.next()).map(|j| j.champion).collect();
        assert_eq!(order, ["Lumen", "Vesper", "Rook", "Ember"], "the cache, then who's wanted, then the rest");
        assert_eq!([1, 2, 3, 4, 8, 16].map(budget_of), [1, 1, 1, 2, 6, 14], "threads left for the game");
        assert_eq!([1, 2, 6, 14].map(forges_at_once), [1, 1, 1, 3]);
    }

    #[test]
    fn the_forge_cache_keeps_only_its_models_within_the_quota() {
        let dir = std::env::temp_dir().join(format!("mftr-forge-prune-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let id = |n: u8| format!("{}.forged", mftr_net::content::ContentId::of(&n.to_string()));
        let at = |s: u64| std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000 + s);
        for (i, name) in [id(1), id(2), id(3)].iter().enumerate() {
            let f = std::fs::File::create(dir.join(name)).unwrap();
            f.set_len(100).unwrap();
            f.set_modified(at(i as u64)).unwrap();
        }
        // An older version's name, a half-written file, and someone else's file.
        for name in ["rook-0123456789abcdef.forged", "x.forged.tmp", "notes.txt"] {
            std::fs::write(dir.join(name), b"x").unwrap();
        }
        prune_forge_cache(&dir, 250);
        let mut left: Vec<String> =
            std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        left.sort();
        let mut want = vec![id(2), id(3), "notes.txt".to_string()];
        want.sort();
        assert_eq!(left, want, "the oldest model past the quota and the stale files go");
        let _ = std::fs::remove_dir_all(&dir);
    }

    use super::*;

    /// A cube with its 8 corners shared: every edge is a 90° crease, so each corner splits in
    /// three, one per face, each normal its face's.
    #[test]
    fn a_cube_keeps_its_edges() {
        let pos: Vec<[f32; 3]> =
            (0..8).map(|i| [(i & 1) as f32, ((i >> 1) & 1) as f32, ((i >> 2) & 1) as f32]).collect();
        let quads = [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]];
        let idx: Vec<u32> = quads.iter().flat_map(|q| [q[0], q[1], q[2], q[0], q[2], q[3]]).collect();
        let s = auto_smooth(&pos, &idx, CREASE_COS);
        assert_eq!(s.source.len(), 24);
        for n in &s.normals {
            assert!(n.iter().filter(|c| c.abs() > 0.999).count() == 1, "{n:?} isn't a face's normal");
        }
        // The hull's normal is the corner's diagonal, the same for all three copies.
        for (v, h) in s.source.iter().zip(&s.hull) {
            let p = pos[*v as usize];
            for k in 0..3 {
                assert_eq!(h[k].signum(), p[k] * 2.0 - 1.0);
            }
        }
    }

    /// A tube of eight sides (45° between neighbours) shades round: no vertex splits, and a
    /// side's corners point outward along the ring, not along the side's face.
    #[test]
    fn an_octagonal_tube_shades_round() {
        let ring = |y: f32| -> Vec<[f32; 3]> {
            (0..8)
                .map(|i| {
                    let a = i as f32 * std::f32::consts::TAU / 8.0;
                    [a.cos(), y, a.sin()]
                })
                .collect()
        };
        let pos: Vec<[f32; 3]> = ring(0.0).into_iter().chain(ring(1.0)).collect();
        let mut idx = Vec::new();
        for i in 0..8u32 {
            let j = (i + 1) % 8;
            idx.extend([i, i + 8, j + 8, i, j + 8, j]);
        }
        let s = auto_smooth(&pos, &idx, CREASE_COS);
        assert_eq!(s.source.len(), 16);
        for (v, n) in s.source.iter().zip(&s.normals) {
            let p = pos[*v as usize];
            assert!((n[0] - p[0]).abs() < 1e-4 && n[1].abs() < 1e-4 && (n[2] - p[2]).abs() < 1e-4, "{n:?} at {p:?}");
        }
    }

    /// A color seam (the same position split into two vertices) doesn't show in the light: both
    /// copies get the normal of every face round the position.
    #[test]
    fn a_seam_is_smooth() {
        // Two triangles folded 30° along x, the fold's vertices doubled.
        let (c, s30) = (30f32.to_radians().cos(), 30f32.to_radians().sin());
        let pos =
            vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.5, 0.0, 1.0], [0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.5, -s30, -c]];
        let idx = vec![0, 2, 1, 3, 4, 5];
        let s = auto_smooth(&pos, &idx, CREASE_COS);
        let at = |v: u32| s.normals[s.source.iter().position(|&x| x == v).unwrap()];
        assert_eq!(at(0), at(3));
        assert_eq!(at(1), at(4));
    }
}
