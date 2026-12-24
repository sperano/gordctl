//! What gordctl remembers between runs: the board's last project, in a
//! file of the user's state directory.

use std::io;
use std::path::{Path, PathBuf};

/// The file holding the board's last project, under the state directory:
/// the project's name, or nothing for every project.
pub const PROJECT_FILE: &str = "gordctl/project";

/// The user's state directory: `$XDG_STATE_HOME`, else
/// `$HOME/.local/state`. A relative `$XDG_STATE_HOME` is ignored, as the
/// XDG base directory specification says.
pub fn state_dir(xdg: Option<&str>, home: Option<&str>) -> Option<PathBuf> {
    match (
        xdg.filter(|x| Path::new(x).is_absolute()),
        home.filter(|h| !h.is_empty()),
    ) {
        (Some(x), _) => Some(PathBuf::from(x)),
        (None, Some(h)) => Some(Path::new(h).join(".local/state")),
        (None, None) => None,
    }
}

/// The project remembered in path; None (every project) when the file
/// is missing or empty.
pub fn load_project(path: &Path) -> io::Result<Option<String>> {
    match std::fs::read_to_string(path) {
        Ok(raw) => Ok(Some(raw.trim().to_owned()).filter(|p| !p.is_empty())),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// Writes project (None: every project) to path, creating its directory.
/// The body goes to a file beside it first, renamed over path: a write
/// that fails leaves the project remembered before.
pub fn save_project(path: &Path, project: Option<&str>) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let body = project.map_or_else(String::new, |p| format!("{p}\n"));
    let tmp = temp_path(path);
    let written = std::fs::write(&tmp, body).and_then(|()| std::fs::rename(&tmp, path));
    if written.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    written
}

/// The file beside path that a save writes before renaming it over path.
pub fn temp_path(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".tmp");
    path.with_file_name(name)
}

#[cfg(test)]
#[path = "state_test.rs"]
mod tests;
