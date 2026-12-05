//! Tiny file logger: appends to albion-gobbler.log and keeps the last lines in memory for the UI.
//! All functions are no-ops until `init` was called (keeps unit tests quiet).

use chrono::Local;
use std::collections::VecDeque;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

const KEEP: usize = 200;
const MAX_FILE_BYTES: u64 = 1_000_000;

pub struct Logger {
    path: PathBuf,
    lines: VecDeque<String>,
}

impl Logger {
    pub fn new(path: &Path) -> Self {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        // rotate big logs, then preload the tail of the existing one
        if std::fs::metadata(path).map(|m| m.len() > MAX_FILE_BYTES).unwrap_or(false) {
            let _ = std::fs::rename(path, path.with_extension("log.old"));
        }
        // old versions logged "Game server detected" on every packet; show each distinct line once
        let mut seen = std::collections::HashSet::new();
        let mut lines: VecDeque<String> = std::fs::read_to_string(path)
            .map(|t| {
                t.lines()
                    .filter(|l| !l.contains("Game server detected") || seen.insert(l.split_once("INFO").map(|x| x.1).unwrap_or(l).to_string()))
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        while lines.len() > KEEP {
            lines.pop_front();
        }
        Self { path: path.to_path_buf(), lines }
    }

    pub fn push(&mut self, level: &str, msg: &str) {
        let line = format!("{} {:<5} {}", Local::now().format("%Y-%m-%d %H:%M:%S"), level, msg.replace('\n', " "));
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&self.path) {
            let _ = writeln!(f, "{line}");
        }
        self.lines.push_back(line);
        while self.lines.len() > KEEP {
            self.lines.pop_front();
        }
    }

    pub fn recent(&self, n: usize) -> Vec<String> {
        self.lines.iter().rev().take(n).rev().cloned().collect()
    }
}

static LOGGER: OnceLock<Mutex<Logger>> = OnceLock::new();

pub fn init(path: &Path) {
    let _ = LOGGER.set(Mutex::new(Logger::new(path)));
}

fn write(level: &str, msg: &str) {
    if let Some(l) = LOGGER.get()
        && let Ok(mut l) = l.lock() {
            l.push(level, msg);
        }
}

pub fn info(msg: impl AsRef<str>) {
    write("INFO", msg.as_ref());
}
pub fn warn(msg: impl AsRef<str>) {
    write("WARN", msg.as_ref());
}
pub fn error(msg: impl AsRef<str>) {
    write("ERROR", msg.as_ref());
}

pub fn recent(n: usize) -> Vec<String> {
    LOGGER.get().and_then(|l| l.lock().ok().map(|l| l.recent(n))).unwrap_or_default()
}

pub fn path() -> Option<PathBuf> {
    LOGGER.get().and_then(|l| l.lock().ok().map(|l| l.path.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_file_keeps_tail_and_reloads() {
        let path = std::env::temp_dir().join("silver-gobbler-log-test").join("t.log");
        let _ = std::fs::remove_file(&path);
        let mut l = Logger::new(&path);
        for i in 0..250 {
            l.push("INFO", &format!("line {i}"));
        }
        assert_eq!(l.recent(1)[0].ends_with("line 249"), true);
        assert_eq!(l.lines.len(), KEEP);
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(text.lines().count(), 250);
        let again = Logger::new(&path);
        assert_eq!(again.recent(2).len(), 2);
        assert!(again.recent(1)[0].contains("INFO"));
    }
}
