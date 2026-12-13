//! The save folder: the files that the game writes stay there between
//! runs.

use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
};

use pocketale_runtime::state::State;

/// The default save folder of this computer: the data folder of the user,
/// then `pocketale`.
pub fn default_dir() -> Option<PathBuf> {
    let env = |k: &str| {
        std::env::var_os(k)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    let base = if cfg!(target_os = "windows") {
        env("APPDATA")
    } else if cfg!(target_os = "macos") {
        env("HOME").map(|h| h.join("Library/Application Support"))
    } else {
        env("XDG_DATA_HOME").or_else(|| env("HOME").map(|h| h.join(".local/share")))
    };
    base.map(|b| b.join("pocketale"))
}

/// A file name that the game gives, as a path in the save folder. A name
/// with a folder part or `..` is refused.
fn file_path(dir: &Path, name: &str) -> Option<PathBuf> {
    let ok = !name.is_empty() && !name.contains(['/', '\\', ':']) && name != "." && name != "..";
    ok.then(|| dir.join(name))
}

/// Reads all files of the save folder. A folder that does not exist gives
/// no files.
pub fn load(dir: &Path) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let Ok(list) = fs::read_dir(dir) else {
        return out;
    };
    for e in list.flatten() {
        let p = e.path();
        if !p.is_file() {
            continue;
        }
        if let (Some(name), Ok(bytes)) = (p.file_name().and_then(|n| n.to_str()), fs::read(&p)) {
            out.insert(
                name.to_string(),
                String::from_utf8_lossy(&bytes).into_owned(),
            );
        }
    }
    out
}

/// Writes the files that changed, and removes the files that the game
/// deleted. Clears the list of changes.
pub fn store(dir: &Path, st: &mut State) -> io::Result<()> {
    if st.files_changed.is_empty() {
        return Ok(());
    }
    fs::create_dir_all(dir)?;
    for name in std::mem::take(&mut st.files_changed) {
        let Some(p) = file_path(dir, &name) else {
            continue;
        };
        match st.files.get(&name) {
            Some(text) => fs::write(&p, text)?,
            None => match fs::remove_file(&p) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
                _ => {}
            },
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("pocketale-saves-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn changed_files_go_to_the_folder_and_come_back() {
        let dir = temp("round");
        let mut st = State::new();
        st.write_file("file0".into(), "a\r\nb".into());
        st.write_file("../escape".into(), "no".into());
        store(&dir, &mut st).unwrap();
        assert!(st.files_changed.is_empty());
        let back = load(&dir);
        assert_eq!(back.get("file0").map(String::as_str), Some("a\r\nb"));
        assert_eq!(back.len(), 1, "a name with a folder part is not written");
        st.remove_file("file0");
        store(&dir, &mut st).unwrap();
        assert!(load(&dir).is_empty());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_missing_folder_has_no_files() {
        assert!(load(&temp("missing")).is_empty());
    }
}
