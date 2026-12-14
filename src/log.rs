// Plain-text log in %LOCALAPPDATA%\ds3-autochecklist\log.txt, for bug reports.
// Logging never fails loudly: if the file cannot be written, lines are dropped.

use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use crate::win;

const MAX_SIZE: u64 = 256 * 1024;

static FILE: Mutex<Option<File>> = Mutex::new(None);
static PATH: OnceLock<PathBuf> = OnceLock::new();

pub fn init(dir: &Path) {
    let path = dir.join("log.txt");
    let _ = fs::create_dir_all(dir);
    if fs::metadata(&path).is_ok_and(|m| m.len() > MAX_SIZE) {
        let _ = fs::remove_file(&path);
    }
    if let Ok(f) = OpenOptions::new().create(true).append(true).open(&path) {
        *FILE.lock().unwrap_or_else(|e| e.into_inner()) = Some(f);
        let _ = PATH.set(path);
    }
}

pub fn path() -> Option<&'static Path> {
    PATH.get().map(PathBuf::as_path)
}

pub fn write(msg: &str) {
    let mut guard = FILE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(f) = guard.as_mut() {
        let _ = writeln!(f, "{} [{}] {msg}", win::local_time_precise(), std::process::id());
    }
}
