//! The game's own server for playing against bots (13 §9): the client starts the `mftr-server`
//! that ships beside it, hidden, and owns it.
//!
//! The server picks its own free loopback port and key and says where it listens on one line
//! (`local 127.0.0.1:PORT#FINGERPRINT`). It ends when its standard input closes. Only this
//! process holds the other end, so the system closes it however the client ends: leaving a
//! match, quitting, a crash or a kill. What the server prints goes to a log file, the last
//! line of its errors to the player if it dies.

use std::fs::File;
use std::io::{self, BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// The server's file name on this system.
pub const EXE: &str = if cfg!(windows) { "mftr-server.exe" } else { "mftr-server" };
/// How long a server may take to end by itself when told to, before it is killed.
const PATIENCE: Duration = Duration::from_millis(1500);
/// A log keeps this many lines from one run at most.
const LOG_LINES: usize = 20_000;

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
    address: Arc<Mutex<Option<String>>>,
    error: Arc<Mutex<String>>,
    lost: Option<String>,
    /// Reading its output. They end with it, and we wait for that: the game unloads this library
    /// as it quits, and a thread still in its code then crashes the process.
    readers: Vec<JoinHandle<()>>,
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
        command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // No console window.
            command.creation_flags(0x0800_0000);
        }
        let mut child = command.spawn()?;
        // Emptied, then appended to: two games at once share it line by line.
        let log = File::create(log).and_then(|_| File::options().append(true).open(log)).ok();
        let log = Arc::new(Mutex::new((log, 0usize)));
        let address = Arc::new(Mutex::new(None));
        let error = Arc::new(Mutex::new(String::new()));
        // Both pipes are read to their end, or the server would block writing to them.
        let mut readers = Vec::new();
        if let Some(out) = child.stdout.take() {
            let (log, address) = (log.clone(), address.clone());
            readers.push(std::thread::spawn(move || {
                for line in lines(out) {
                    if let Some(at) = line.strip_prefix("local ") {
                        *address.lock().unwrap() = Some(at.trim().to_string());
                    }
                    write(&log, &line);
                }
            }));
        }
        if let Some(err) = child.stderr.take() {
            let error = error.clone();
            readers.push(std::thread::spawn(move || {
                let mut panicked = false;
                for line in lines(err) {
                    // The words of a panic are on the line after "thread … panicked at …".
                    let head = line.contains(" panicked at ");
                    if panicked || (error.lock().unwrap().is_empty() && !head && !line.trim().is_empty()) {
                        *error.lock().unwrap() = line.trim().to_string();
                    }
                    panicked = head;
                    write(&log, &line);
                }
            }));
        }
        let stdin = child.stdin.take();
        Ok(LocalServer { child, stdin, address, error, lost: None, readers })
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
        if let Some(code) = ended {
            // Give its last words a moment to arrive.
            std::thread::sleep(Duration::from_millis(30));
            let said = self.error.lock().unwrap().clone();
            self.lost = Some(if said.is_empty() { code } else { said });
        }
        if let Some(why) = &self.lost {
            return Status::Lost(why.clone());
        }
        self.address.lock().unwrap().clone().map_or(Status::Starting, Status::Ready)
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
        // Its pipes closed with it. (Not for ever: something it started could hold them open.)
        let until = Instant::now() + PATIENCE;
        while self.readers.iter().any(|r| !r.is_finished()) && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(1));
        }
        for r in self.readers.drain(..).filter(|r| r.is_finished()) {
            let _ = r.join();
        }
    }
}

impl Drop for LocalServer {
    fn drop(&mut self) {
        self.stop();
    }
}

fn lines(pipe: impl io::Read) -> impl Iterator<Item = String> {
    BufReader::new(pipe).split(b'\n').map_while(Result::ok).map(|l| String::from_utf8_lossy(&l).trim_end().to_string())
}

fn write(log: &Mutex<(Option<File>, usize)>, line: &str) {
    let mut log = log.lock().unwrap();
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
}
