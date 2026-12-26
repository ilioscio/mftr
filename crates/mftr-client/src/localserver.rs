//! The game's own server for playing against bots (13 §9): the client starts the `mftr-server`
//! that ships beside it, hidden, and owns it.
//!
//! The server picks its own free loopback port and key and says where it listens on one line
//! (`local 127.0.0.1:PORT#FINGERPRINT`). It ends when its standard input closes. Only this
//! process holds the other end, so the system closes it however the client ends: leaving a
//! match, quitting, a crash or a kill. What the server prints goes to a log file, the last
//! line of its errors to the player if it dies.

use std::fs::File;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

/// The server's file name on this system.
pub const EXE: &str = if cfg!(windows) { "mftr-server.exe" } else { "mftr-server" };
/// How long a server may take to end by itself when told to, before it is killed.
const PATIENCE: Duration = Duration::from_millis(1500);
/// A log keeps this many lines from one run at most.
const LOG_LINES: usize = 20_000;
const LEFT_BEHIND: Duration = Duration::from_secs(24 * 3600);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    /// Started, not listening yet.
    Starting,
    /// Listening: the address to join.
    Ready(String),
    /// It ended without being told to: why, as far as it said.
    Lost(String),
}

pub struct LocalServer {
    child: Child,
    /// Closing it ends the server.
    stdin: Option<ChildStdin>,
    out: Tail,
    err: Tail,
    /// The log and how many lines of this run it has.
    log: (Option<File>, usize),
    address: Option<String>,
    /// The match stands still, as far as it has said.
    paused: bool,
    error: String,
    /// The last line of its errors was the head of a panic: its words come next.
    panicked: bool,
    lost: Option<String>,
}

/// The server beside the game (`dir`, where the game's executable is), else the newest one built
/// in the checkout's `target`.
pub fn find(dir: &Path, checkout: Option<&Path>) -> Option<PathBuf> {
    let shipped = dir.join(EXE);
    if shipped.is_file() {
        return Some(shipped);
    }
    let target = checkout?.join("target");
    ["debug", "release", "dist"]
        .iter()
        .map(|profile| target.join(profile).join(EXE))
        .filter_map(|p| Some((std::fs::metadata(&p).ok()?.modified().ok()?, p)))
        .max()
        .map(|(_, p)| p)
}

impl LocalServer {
    /// Start `exe --local` with `args`, its output into `log` (replaced). With `--home` among
    /// them it hosts for friends on the home network instead (13 §10), and lives as long.
    pub fn start(exe: &Path, args: &[String], log: &Path) -> io::Result<LocalServer> {
        let mut command = Command::new(exe);
        if !args.iter().any(|a| a == "--home") {
            command.arg("--local");
        }
        command.args(args);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // No console window.
            command.creation_flags(0x0800_0000);
        }
        LocalServer::run(command, log)
    }

    fn run(mut command: Command, log: &Path) -> io::Result<LocalServer> {
        sweep(log);
        let (out, for_out) = Tail::new(log, "out")?;
        let (err, for_err) = Tail::new(log, "err")?;
        let mut child = command.stdin(Stdio::piped()).stdout(for_out).stderr(for_err).spawn()?;
        // Emptied, then appended to: two games at once share it line by line.
        let log = File::create(log).and_then(|_| File::options().append(true).open(log)).ok();
        let stdin = child.stdin.take();
        Ok(LocalServer {
            child,
            stdin,
            out,
            err,
            log: (log, 0),
            address: None,
            paused: false,
            error: String::new(),
            panicked: false,
            lost: None,
        })
    }

    /// Take in what it has said since the last look.
    fn listen(&mut self) {
        for line in self.out.lines() {
            if let Some(at) = line.strip_prefix("local ") {
                self.address = Some(at.trim().to_string());
            }
            match line.as_str() {
                "paused" => self.paused = true,
                "resumed" => self.paused = false,
                _ => {}
            }
            write(&mut self.log, &line);
        }
        for line in self.err.lines() {
            // The words of a panic are on the line after "thread … panicked at …".
            let head = line.contains(" panicked at ");
            if self.panicked || (self.error.is_empty() && !head && !line.trim().is_empty()) {
                self.error = line.trim().to_string();
            }
            self.panicked = head;
            write(&mut self.log, &line);
        }
    }

    /// Its process id.
    pub fn id(&self) -> u32 {
        self.child.id()
    }

    pub fn status(&mut self) -> Status {
        // An error means it's gone too: somebody else was told how it ended (on Linux and macOS
        // only the first to ask is, and Godot's own `OS.kill` asks).
        let ended = match self.child.try_wait() {
            _ if self.lost.is_some() => None,
            Ok(None) => None,
            Ok(Some(code)) => Some(code.to_string()),
            Err(_) => Some("it was ended".to_string()),
        };
        // (After asking whether it has ended: then its last words are there.)
        self.listen();
        if let Some(code) = ended {
            self.lost = Some(if self.error.is_empty() { code } else { self.error.clone() });
        }
        if let Some(why) = &self.lost {
            return Status::Lost(why.clone());
        }
        self.address.clone().map_or(Status::Starting, Status::Ready)
    }

    /// Ask it to pause the match, or to go on (13 §9): `paused` says whether it does. Only the one
    /// who started it can: it listens to its standard input for this, not to the network.
    pub fn hold(&mut self, on: bool) -> bool {
        let word: &[u8] = if on { b"pause\n" } else { b"resume\n" };
        self.stdin.as_mut().is_some_and(|i| i.write_all(word).and_then(|()| i.flush()).is_ok())
    }

    pub fn paused(&mut self) -> bool {
        self.listen();
        self.paused
    }

    /// End it, and wait until it's gone.
    pub fn stop(&mut self) {
        drop(self.stdin.take());
        let until = Instant::now() + PATIENCE;
        while matches!(self.child.try_wait(), Ok(None)) {
            if Instant::now() >= until {
                let _ = self.child.kill();
                let _ = self.child.wait();
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        self.listen();
    }
}

impl Drop for LocalServer {
    fn drop(&mut self) {
        self.stop();
    }
}

/// What one of its outputs says, from a file of its own beside the log. Not a pipe: reading one
/// takes a thread, which ends only when everybody who holds the other end has let go (a program
/// the server or the game started meanwhile can hold it for long), and a thread left behind
/// crashes the game when it unloads this library as it quits. A file is never waited for, and
/// the server never waits for us to read it.
struct Tail {
    file: File,
    path: PathBuf,
    /// The start of a line whose end isn't there yet.
    part: Vec<u8>,
}

/// Between a log's name and what a run's own files add to it.
const RUN: &str = ".run-";

impl Tail {
    /// A new one beside `log`, and the end to write to.
    fn new(log: &Path, which: &str) -> io::Result<(Tail, File)> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let mut name = log.file_name().unwrap_or_default().to_os_string();
        name.push(format!("{RUN}{}-{n}.{which}", std::process::id()));
        let path = log.with_file_name(name);
        let _ = std::fs::remove_file(&path);
        let write = File::options().create(true).append(true).open(&path)?;
        Ok((Tail { file: File::open(&path)?, path, part: Vec::new() }, write))
    }

    /// The whole lines written since the last look.
    fn lines(&mut self) -> Vec<String> {
        let _ = self.file.read_to_end(&mut self.part);
        let Some(end) = self.part.iter().rposition(|b| *b == b'\n') else { return Vec::new() };
        let rest = self.part.split_off(end + 1);
        let whole = std::mem::replace(&mut self.part, rest);
        whole[..end].split(|b| *b == b'\n').map(|l| String::from_utf8_lossy(l).trim_end().to_string()).collect()
    }
}

impl Drop for Tail {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// Remove what runs left beside `log` that nobody was there to end (the game crashed), a day on:
/// another game's may be in use.
fn sweep(log: &Path) {
    let (Some(dir), Some(name)) = (log.parent(), log.file_name().and_then(|n| n.to_str())) else { return };
    let ours = format!("{name}{RUN}");
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let old = || e.metadata().ok()?.modified().ok()?.elapsed().ok().map(|a| a > LEFT_BEHIND);
        if e.file_name().to_string_lossy().starts_with(&ours) && old() == Some(true) {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

fn write(log: &mut (Option<File>, usize), line: &str) {
    if log.1 >= LOG_LINES {
        return;
    }
    log.1 += 1;
    if let Some(f) = &mut log.0 {
        let _ = writeln!(f, "{line}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shipped_server_comes_first_then_the_newest_build() {
        let root = std::env::temp_dir().join(format!("mftr-localserver-{}", std::process::id()));
        let (game, repo) = (root.join("game"), root.join("repo"));
        std::fs::create_dir_all(&game).unwrap();
        std::fs::create_dir_all(repo.join("target/debug")).unwrap();
        assert_eq!(find(&game, Some(&repo)), None);
        let built = repo.join("target").join("debug").join(EXE);
        std::fs::write(&built, "").unwrap();
        assert_eq!(find(&game, None), None);
        assert_eq!(find(&game, Some(&repo)), Some(built));
        std::fs::write(game.join(EXE), "").unwrap();
        assert_eq!(find(&game, Some(&repo)), Some(game.join(EXE)));
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// Something the server started goes on holding its outputs: ending it doesn't wait for that,
    /// and what was said is still heard to the last line.
    #[test]
    fn outputs_held_open_hold_nobody_up() {
        let dir = std::env::temp_dir().join(format!("mftr-held-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let log = dir.join("server.log");
        let mut c;
        if cfg!(windows) {
            c = Command::new("cmd");
            c.args(["/c", "echo local 127.0.0.1:1#ab& echo out of luck 1>&2& start /b ping -n 21 127.0.0.1"]);
        } else {
            c = Command::new("sh");
            c.args(["-c", "echo 'local 127.0.0.1:1#ab'; echo out of luck >&2; sleep 20 &"]);
        }
        let mut s = LocalServer::run(c, &log).unwrap();
        let since = Instant::now();
        while !matches!(s.status(), Status::Lost(_)) {
            // (Well before the outputs are let go, and long enough for a busy computer.)
            assert!(since.elapsed() < Duration::from_secs(15), "it ended long ago");
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(s.status(), Status::Lost("out of luck".into()));
        assert_eq!(s.address.as_deref(), Some("127.0.0.1:1#ab"));
        let since = Instant::now();
        drop(s);
        assert!(since.elapsed() < Duration::from_millis(500), "{:?}", since.elapsed());
        let said = std::fs::read_to_string(&log).unwrap();
        assert!(said.contains("local 127") && said.contains("out of luck"), "{said}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_line_is_heard_once_it_is_whole() {
        let dir = std::env::temp_dir().join(format!("mftr-tail-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (mut t, mut w) = Tail::new(&dir.join("a.log"), "out").unwrap();
        write!(w, "one\r\ntw").unwrap();
        assert_eq!(t.lines(), ["one"]);
        assert!(t.lines().is_empty());
        write!(w, "o\n\nthree\n").unwrap();
        assert_eq!(t.lines(), ["two", "", "three"]);
        drop((t, w));
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0, "its file goes with it");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
