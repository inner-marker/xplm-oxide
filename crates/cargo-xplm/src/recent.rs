//! The last few install targets, shown first in the picker.
//!
//! They're kept in `recent.toml` in the OS's config folder (for example
//! `~/Library/Application Support/cargo-xplm/` on macOS), newest first:
//!
//! ```toml
//! [[recent]]
//! xplane = "/home/pilot/X-Plane 12"
//! scope = "aircraft"
//! path = "Laminar Research/Cessna 172 SP"
//! ```
//!
//! Before the tool was renamed `cargo-xplm`, the folder was named `xplm-install`. While the new
//! file doesn't exist yet, the targets are read from the old one, and the next save writes them
//! to the new folder. The old folder is left alone.
//!
//! A missing file means no recent targets. A file that can't be read is reported as a warning by
//! the caller and never stops an install.

use std::path::{Path, PathBuf};

use directories::ProjectDirs;
use serde::{Deserialize, Serialize};

use crate::error::{Error, io_error};
use crate::scope::Scope;

/// How many targets are kept.
pub const MAX_RECENT: usize = 5;

/// The file's name in the config folder.
const RECENT_FILE: &str = "recent.toml";

/// The config folder's name (the tool's name).
const CONFIG_FOLDER: &str = "cargo-xplm";

/// The config folder's name before the tool was renamed (it was `cargo-xplm-install`).
const OLD_CONFIG_FOLDER: &str = "xplm-install";

/// One install target: an X-Plane folder and a scope in it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecentTarget {
    /// The X-Plane folder.
    pub xplane: PathBuf,
    /// Where in it.
    #[serde(flatten)]
    pub scope: Scope,
}

/// The file's layout: a `[[recent]]` table per target.
#[derive(Debug, Default, Serialize, Deserialize)]
struct RecentFile {
    #[serde(default)]
    recent: Vec<RecentTarget>,
}

/// The recent targets, and the file they're kept in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recents {
    file: PathBuf,
    targets: Vec<RecentTarget>,
}

impl Recents {
    /// No recent targets, to be saved to `file`.
    #[must_use]
    pub fn empty(file: PathBuf) -> Self {
        Self {
            file,
            targets: Vec::new(),
        }
    }

    /// The recent targets in `file`; none if it doesn't exist yet.
    ///
    /// # Errors
    ///
    /// [`Error::Io`] if the file exists but can't be read, and [`Error::RecentFile`] if it isn't
    /// valid.
    pub fn load(file: PathBuf) -> Result<Self, Error> {
        let text = match std::fs::read_to_string(&file) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Self::empty(file));
            }
            Err(error) => return Err(io_error("read", &file)(error)),
        };
        let parsed: RecentFile = toml::from_str(&text).map_err(|error| Error::RecentFile {
            path: file.clone(),
            message: error.to_string(),
        })?;
        let mut recents = Self::empty(file);
        // Oldest first, so the newest ends up in front and the limit applies.
        for target in parsed.recent.into_iter().rev() {
            recents.add(target);
        }
        Ok(recents)
    }

    /// The recent targets in `file`, or in `old_file` while `file` doesn't exist yet. They're
    /// saved to `file` either way, so the old file is read until the first save.
    ///
    /// # Errors
    ///
    /// As [`Recents::load`], for whichever file is read.
    pub fn load_or_take_over(file: PathBuf, old_file: Option<&Path>) -> Result<Self, Error> {
        match old_file {
            Some(old_file) if !file.exists() && old_file.exists() => {
                let mut recents = Self::load(old_file.to_path_buf())?;
                recents.file = file;
                Ok(recents)
            }
            _ => Self::load(file),
        }
    }

    /// The scopes used with the X-Plane folder `xplane`, newest first.
    #[must_use]
    pub fn scopes_for(&self, xplane: &Path) -> Vec<Scope> {
        self.targets
            .iter()
            .filter(|target| target.xplane == xplane)
            .map(|target| target.scope.clone())
            .collect()
    }

    /// Puts `target` first, removing an older copy of it and the oldest target past
    /// [`MAX_RECENT`].
    pub fn add(&mut self, target: RecentTarget) {
        self.targets.retain(|existing| *existing != target);
        self.targets.insert(0, target);
        self.targets.truncate(MAX_RECENT);
    }

    /// Writes the targets to the file, creating its folder if needed.
    ///
    /// # Errors
    ///
    /// [`Error::Io`] if the folder or file can't be written, and [`Error::RecentFile`] if the
    /// targets can't be written as TOML (a path that isn't valid UTF-8).
    pub fn save(&self) -> Result<(), Error> {
        let contents = RecentFile {
            recent: self.targets.clone(),
        };
        let text = toml::to_string(&contents).map_err(|error| Error::RecentFile {
            path: self.file.clone(),
            message: error.to_string(),
        })?;
        if let Some(folder) = self.file.parent() {
            std::fs::create_dir_all(folder).map_err(io_error("create the folder", folder))?;
        }
        std::fs::write(&self.file, text).map_err(io_error("write", &self.file))
    }
}

/// Where the recent targets are kept on this computer, or `None` if the OS has no config folder
/// for the user.
#[must_use]
pub fn default_recent_file() -> Option<PathBuf> {
    recent_file_in(CONFIG_FOLDER)
}

/// Where the recent targets were kept before the tool was renamed, or `None` if the OS has no
/// config folder for the user.
#[must_use]
pub fn old_recent_file() -> Option<PathBuf> {
    recent_file_in(OLD_CONFIG_FOLDER)
}

/// `recent.toml` in the OS's config folder for an application named `name`.
fn recent_file_in(name: &str) -> Option<PathBuf> {
    ProjectDirs::from("", "", name).map(|dirs| dirs.config_dir().join(RECENT_FILE))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{TempDir, write_file};

    fn target(xplane: &str, scope: Scope) -> RecentTarget {
        RecentTarget {
            xplane: PathBuf::from(xplane),
            scope,
        }
    }

    fn aircraft(path: &str) -> Scope {
        Scope::Aircraft(path.to_owned())
    }

    #[test]
    fn newest_first_without_repeats_and_limited() {
        let mut recents = Recents::empty(PathBuf::from("unused.toml"));
        for name in ["a", "b", "c", "d", "e", "f"] {
            recents.add(target("/xp", aircraft(name)));
        }
        recents.add(target("/xp", aircraft("d")));
        let scopes = recents.scopes_for(Path::new("/xp"));
        assert_eq!(scopes, ["d", "f", "e", "c", "b"].map(aircraft));
    }

    #[test]
    fn scopes_are_listed_for_their_own_xplane_folder() {
        let mut recents = Recents::empty(PathBuf::from("unused.toml"));
        recents.add(target("/xp12", Scope::Global));
        recents.add(target("/beta", aircraft("Test/Plane")));
        assert_eq!(recents.scopes_for(Path::new("/xp12")), [Scope::Global]);
        assert_eq!(recents.scopes_for(Path::new("/other")), []);
    }

    #[test]
    fn saved_targets_load_back_in_order() {
        let dir = TempDir::new("recent-roundtrip");
        let file = dir.path().join("config/recent.toml");
        let mut recents = Recents::empty(file.clone());
        recents.add(target("/xp", Scope::Global));
        recents.add(target("/xp", Scope::Scenery("KSEA Demo".to_owned())));
        recents.add(target("/xp", aircraft("Laminar Research/Cessna 172 SP")));
        recents.save().unwrap();

        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.contains("scope = \"aircraft\""), "{text}");
        assert_eq!(Recents::load(file).unwrap(), recents);
    }

    #[test]
    fn missing_file_means_no_recents() {
        let dir = TempDir::new("recent-missing");
        let recents = Recents::load(dir.path().join("recent.toml")).unwrap();
        assert_eq!(recents.scopes_for(Path::new("/xp")), []);
    }

    #[test]
    fn recent_targets_fall_back_to_the_old_folder() {
        let dir = TempDir::new("recent-old");
        let old_file = dir.path().join("xplm-install/recent.toml");
        let mut old = Recents::empty(old_file.clone());
        old.add(target("/xp", aircraft("Laminar Research/Cessna 172 SP")));
        old.save().unwrap();

        let new_file = dir.path().join("cargo-xplm/recent.toml");
        let recents = Recents::load_or_take_over(new_file, Some(&old_file)).unwrap();
        assert_eq!(
            recents.scopes_for(Path::new("/xp")),
            [aircraft("Laminar Research/Cessna 172 SP")]
        );
    }

    #[test]
    fn recent_targets_are_saved_to_the_new_folder() {
        let dir = TempDir::new("recent-move");
        let old_file = dir.path().join("xplm-install/recent.toml");
        let mut old = Recents::empty(old_file.clone());
        old.add(target("/xp", Scope::Global));
        old.save().unwrap();
        let new_file = dir.path().join("cargo-xplm/recent.toml");

        let mut recents = Recents::load_or_take_over(new_file.clone(), Some(&old_file)).unwrap();
        recents.add(target("/xp", aircraft("Test/Plane")));
        recents.save().unwrap();

        // The new file has both targets; the old one is untouched, and no longer read.
        let reloaded = Recents::load_or_take_over(new_file, Some(&old_file)).unwrap();
        assert_eq!(
            reloaded.scopes_for(Path::new("/xp")),
            [aircraft("Test/Plane"), Scope::Global]
        );
        assert_eq!(Recents::load(old_file).unwrap(), old);
    }

    #[test]
    fn invalid_file_is_an_error() {
        let dir = TempDir::new("recent-invalid");
        let file = dir.path().join("recent.toml");
        write_file(&file, "[[recent]]\nscope = \"moon\"\n");
        assert!(matches!(Recents::load(file), Err(Error::RecentFile { .. })));
    }
}
