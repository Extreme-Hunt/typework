//! Keeps the settings on disk. A save writes a new file and then swaps it in, so that a crash or a
//! full disk can't damage the old one.

use crate::model::Settings;
use std::{
    env, fs, io,
    io::Write,
    path::{Path, PathBuf},
};

const FILE: &str = "settings.json";

/// `TYPEWORK_DIR` if set, for tests, or `%APPDATA%\Typework`.
pub fn folder() -> PathBuf {
    match env::var_os("TYPEWORK_DIR") {
        Some(folder) => folder.into(),
        None => PathBuf::from(env::var_os("APPDATA").unwrap_or_default()).join("Typework"),
    }
}

/// The settings, and whether the file was damaged. That file is then kept under another name. An
/// error means that the file is there but can't be read, so it must not be overwritten.
pub fn load(folder: &Path) -> io::Result<(Settings, bool)> {
    let path = folder.join(FILE);
    let bytes = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Default::default()),
        Err(error) => return Err(error),
    };
    if let Ok(settings) = serde_json::from_slice::<Settings>(&bytes) {
        return Ok((settings.within_limits(), false));
    }
    fs::rename(&path, free_name(folder))?;
    Ok((Settings::default(), true))
}

/// For a damaged file. Earlier ones stay, because they can have other texts in them.
fn free_name(folder: &Path) -> PathBuf {
    let name = |number: u32| folder.join(format!("settings.damaged-{number}.json"));
    (1..).map(name).find(|path| !path.exists()).unwrap_or_else(|| name(0))
}

pub fn save(folder: &Path, settings: &Settings) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    let new = folder.join("settings.new.json");
    let mut file = fs::File::create(&new)?;
    file.write_all(&serde_json::to_vec_pretty(settings)?)?;
    file.sync_all()?;
    drop(file);
    fs::rename(new, folder.join(FILE))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn empty(name: &str) -> PathBuf {
        let folder = env::temp_dir().join(format!("typework-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        folder
    }

    #[test]
    fn what_is_saved_comes_back() {
        let folder = empty("saved");
        assert_eq!(load(&folder).unwrap(), (Settings::default(), false));
        let settings = Settings {
            texts: vec!["Één 😀 \"text\"".into()],
            countdown: 0,
            key: 0x77,
            ..Settings::default()
        };
        save(&folder, &settings).unwrap();
        save(&folder, &settings).unwrap();
        assert_eq!(load(&folder).unwrap(), (settings, false));
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn every_damaged_file_is_kept() {
        let folder = empty("damaged");
        fs::create_dir_all(&folder).unwrap();
        for damaged in ["{\"texts\": [\"mine", "{\"texts\": [\"other"] {
            fs::write(folder.join(FILE), damaged).unwrap();
            assert_eq!(load(&folder).unwrap(), (Settings::default(), true));
        }
        for (number, damaged) in [(1, "{\"texts\": [\"mine"), (2, "{\"texts\": [\"other")] {
            let file = folder.join(format!("settings.damaged-{number}.json"));
            assert_eq!(fs::read_to_string(file).unwrap(), damaged);
        }
        assert_eq!(load(&folder).unwrap(), (Settings::default(), false));
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_file_without_newer_settings_works() {
        let folder = empty("older");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join(FILE), "{\"texts\": [\"mine\"]}").unwrap();
        let expected = Settings { texts: vec!["mine".into()], ..Settings::default() };
        assert_eq!(load(&folder).unwrap(), (expected, false));
        fs::remove_dir_all(folder).unwrap();
    }
}
