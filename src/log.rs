//! A small file with errors and when runs start and stop. Never a text or a key, so that it can be shown
//! to someone else. Based on Clickwork.

use crate::windows::local_time;
use std::{
    fs::{self, File},
    io::Write,
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
};

const FILE: &str = "typework.log";
const OLD: &str = "typework.old.log";
/// In bytes. Then it becomes the old one, and a new one is started.
const LARGEST: u64 = 200_000;

static FOLDER: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Before this, nothing is written.
pub fn start(folder: &Path) {
    let _ = fs::create_dir_all(folder);
    *FOLDER.lock().unwrap_or_else(PoisonError::into_inner) = Some(folder.into());
    let usual = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        // Only the place, because the message can have a part of a text in it.
        let place = panic.location().map_or("an unknown place".into(), ToString::to_string);
        write(&format!("Crash at {place}"));
        usual(panic);
    }));
}

/// Adds a line. A log that can't be written is no reason to bother anyone.
pub fn write(line: &str) {
    let folder = FOLDER.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(folder) = &*folder {
        let _ = add(folder, &format!("{}  {}\n", local_time(), line.replace('\n', " ")));
    }
}

fn add(folder: &Path, line: &str) -> std::io::Result<()> {
    let path = folder.join(FILE);
    if fs::metadata(&path).is_ok_and(|file| file.len() > LARGEST) {
        fs::rename(&path, folder.join(OLD))?;
    }
    File::options().append(true).create(true).open(path)?.write_all(line.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_log_stays_small() {
        let folder = std::env::temp_dir().join(format!("typework-log-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        let line = "x".repeat(1000);
        for _ in 0..500 {
            add(&folder, &line).unwrap();
        }
        for name in [FILE, OLD] {
            assert!(fs::metadata(folder.join(name)).unwrap().len() <= LARGEST + 1000, "{name}");
        }
        fs::remove_dir_all(folder).unwrap();
    }
}
