//! Finding the X-Plane folder to install into.
//!
//! The places are checked in order, and the first that applies wins:
//!
//! 1. the `--xplane` flag;
//! 2. the `XPLANE_DIR` environment variable;
//! 3. the X-Plane installer's list of installs, `x-plane_install_12.txt` (first valid entry);
//! 4. the default location, `~/X-Plane 12` (`C:\X-Plane 12` on Windows).
//!
//! A folder given explicitly (1 or 2) must be an X-Plane folder, or it's an error: a typo
//! shouldn't silently install somewhere else. Entries from 3 and 4 that aren't are skipped.
//!
//! Only X-Plane 12's list is read: the crate's SDK (XPLM 4.x) needs X-Plane 12.

use std::fmt;
use std::path::{Path, PathBuf};

use directories::BaseDirs;

use crate::error::Error;

/// The environment variable that names the X-Plane folder.
pub const XPLANE_DIR_VAR: &str = "XPLANE_DIR";

/// The X-Plane 12 installer's list of installs: one folder per line.
pub const INSTALLER_FILE: &str = "x-plane_install_12.txt";

/// Where the chosen X-Plane folder came from, so the tool can say why it chose it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum XPlaneSource {
    /// The `--xplane` flag.
    Flag,
    /// The `XPLANE_DIR` environment variable.
    EnvVar,
    /// The installer's list, at this path.
    InstallerFile(PathBuf),
    /// The default location.
    Default,
}

impl fmt::Display for XPlaneSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Flag => write!(f, "--xplane"),
            Self::EnvVar => write!(f, "{XPLANE_DIR_VAR}"),
            Self::InstallerFile(path) => write!(f, "the X-Plane installer's {}", path.display()),
            Self::Default => write!(f, "the default location"),
        }
    }
}

/// An X-Plane folder, and where it was found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XPlaneFolder {
    /// The X-Plane folder (the one that contains `Resources/`).
    pub path: PathBuf,
    /// Where it came from.
    pub source: XPlaneSource,
}

impl XPlaneFolder {
    /// The folder global plugins are installed into, `Resources/plugins/`.
    #[must_use]
    pub fn plugins_dir(&self) -> PathBuf {
        self.path.join("Resources").join("plugins")
    }
}

/// The places to look for X-Plane, in the order they're checked.
///
/// [`SearchPlaces::from_system`] fills them in from the flag, the environment and the OS; tests
/// build one by hand.
#[derive(Debug, Clone, Default)]
pub struct SearchPlaces {
    /// The `--xplane` flag.
    pub flag: Option<PathBuf>,
    /// The `XPLANE_DIR` environment variable.
    pub env_var: Option<PathBuf>,
    /// Where the installer's list is on this OS.
    pub installer_file: Option<PathBuf>,
    /// The default X-Plane location on this OS.
    pub default: Option<PathBuf>,
}

impl SearchPlaces {
    /// The places for this computer: `flag`, then `XPLANE_DIR`, the installer's list and the
    /// default location.
    ///
    /// A leading `~` in the flag or the variable is expanded to the home folder (a shell does it
    /// for a flag, but not inside a variable's value).
    #[must_use]
    pub fn from_system(flag: Option<PathBuf>) -> Self {
        let base = BaseDirs::new();
        let home = base.as_ref().map(BaseDirs::home_dir);
        let env_var = std::env::var_os(XPLANE_DIR_VAR)
            .filter(|value| !value.is_empty())
            .map(PathBuf::from);
        Self {
            flag: flag.map(|path| expand_tilde(&path, home)),
            env_var: env_var.map(|path| expand_tilde(&path, home)),
            installer_file: base.as_ref().map(installer_file_path),
            default: default_location(home),
        }
    }
}

/// Finds the X-Plane folder to use (see the module docs for the order).
///
/// # Errors
///
/// - [`Error::NotXPlaneFolder`] if the flag or `XPLANE_DIR` names a folder without
///   `Resources/plugins/`.
/// - [`Error::XPlaneNotFound`] if nothing is set and neither the installer's list nor the
///   default location has an X-Plane folder.
pub fn find_xplane(places: &SearchPlaces) -> Result<XPlaneFolder, Error> {
    if let Some(path) = &places.flag {
        return explicit_folder(path, XPlaneSource::Flag);
    }
    if let Some(path) = &places.env_var {
        return explicit_folder(path, XPlaneSource::EnvVar);
    }

    let mut tried = Vec::new();
    if let Some(list) = &places.installer_file {
        for entry in installer_entries(list) {
            if is_xplane_folder(&entry) {
                return Ok(XPlaneFolder {
                    path: entry,
                    source: XPlaneSource::InstallerFile(list.clone()),
                });
            }
            tried.push(entry);
        }
    }
    if let Some(path) = &places.default {
        if is_xplane_folder(path) {
            return Ok(XPlaneFolder {
                path: path.clone(),
                source: XPlaneSource::Default,
            });
        }
        tried.push(path.clone());
    }
    Err(Error::XPlaneNotFound { tried })
}

/// The folders in the installer's list `list` that are X-Plane folders, in order. Empty if the
/// list is missing or can't be read.
#[must_use]
pub fn valid_installer_entries(list: &Path) -> Vec<PathBuf> {
    installer_entries(list)
        .into_iter()
        .filter(|entry| is_xplane_folder(entry))
        .collect()
}

/// Every folder in the installer's list `list`. A missing or unreadable list just means the
/// installer hasn't run here, so it gives none.
fn installer_entries(list: &Path) -> Vec<PathBuf> {
    std::fs::read_to_string(list)
        .map(|text| parse_installer_file(&text))
        .unwrap_or_default()
}

/// The folders listed in the installer's `x-plane_install_12.txt`, in order.
///
/// One path per line; blank lines and surrounding whitespace (including a Windows `\r`) are
/// ignored. A trailing separator is harmless, so it's left as it is.
#[must_use]
pub fn parse_installer_file(text: &str) -> Vec<PathBuf> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(PathBuf::from)
        .collect()
}

/// Whether `path` looks like an X-Plane folder: it contains `Resources/plugins/`.
#[must_use]
pub fn is_xplane_folder(path: &Path) -> bool {
    path.join("Resources").join("plugins").is_dir()
}

/// A folder given explicitly, which must be an X-Plane folder.
fn explicit_folder(path: &Path, source: XPlaneSource) -> Result<XPlaneFolder, Error> {
    if is_xplane_folder(path) {
        Ok(XPlaneFolder {
            path: path.to_path_buf(),
            source,
        })
    } else {
        Err(Error::NotXPlaneFolder {
            path: path.to_path_buf(),
            from: source.to_string(),
        })
    }
}

/// `path` with a leading `~` replaced by the home folder (unchanged without a home folder).
fn expand_tilde(path: &Path, home: Option<&Path>) -> PathBuf {
    match (path.strip_prefix("~"), home) {
        (Ok(rest), Some(home)) => home.join(rest),
        _ => path.to_path_buf(),
    }
}

/// Where the X-Plane 12 installer writes its list of installs on this OS.
fn installer_file_path(base: &BaseDirs) -> PathBuf {
    let folder = if cfg!(target_os = "macos") {
        // ~/Library/Preferences
        base.preference_dir().to_path_buf()
    } else if cfg!(target_os = "windows") {
        // %LOCALAPPDATA%
        base.data_local_dir().to_path_buf()
    } else {
        base.home_dir().join(".x-plane")
    };
    folder.join(INSTALLER_FILE)
}

/// X-Plane's default install folder on this OS (as the Python script used).
fn default_location(home: Option<&Path>) -> Option<PathBuf> {
    if cfg!(target_os = "windows") {
        Some(PathBuf::from(r"C:\X-Plane 12"))
    } else {
        home.map(|home| home.join("X-Plane 12"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{TempDir, make_xplane_folder, write_file};

    #[test]
    fn installer_file_lines_are_trimmed_and_blank_lines_skipped() {
        let text = "/Volumes/Sim/X-Plane 12/\r\n\r\n  /home/pilot/X-Plane 12  \n";
        assert_eq!(
            parse_installer_file(text),
            [
                PathBuf::from("/Volumes/Sim/X-Plane 12/"),
                PathBuf::from("/home/pilot/X-Plane 12")
            ]
        );
    }

    #[test]
    fn flag_wins_over_everything_else() {
        let dir = TempDir::new("flag-wins");
        let (flag, env) = (dir.path().join("flag"), dir.path().join("env"));
        make_xplane_folder(&flag);
        make_xplane_folder(&env);
        let places = SearchPlaces {
            flag: Some(flag.clone()),
            env_var: Some(env),
            ..SearchPlaces::default()
        };
        let found = find_xplane(&places).unwrap();
        assert_eq!((found.path, found.source), (flag, XPlaneSource::Flag));
    }

    #[test]
    fn invalid_flag_is_an_error_not_a_fallthrough() {
        let dir = TempDir::new("invalid-flag");
        let default = dir.path().join("default");
        make_xplane_folder(&default);
        let places = SearchPlaces {
            flag: Some(dir.path().join("typo")),
            default: Some(default),
            ..SearchPlaces::default()
        };
        assert!(matches!(
            find_xplane(&places),
            Err(Error::NotXPlaneFolder { .. })
        ));
    }

    #[test]
    fn env_var_is_used_without_a_flag() {
        let dir = TempDir::new("env-var");
        let env = dir.path().join("env");
        make_xplane_folder(&env);
        let places = SearchPlaces {
            env_var: Some(env),
            ..SearchPlaces::default()
        };
        assert_eq!(find_xplane(&places).unwrap().source, XPlaneSource::EnvVar);
    }

    #[test]
    fn installer_list_gives_its_first_valid_entry() {
        let dir = TempDir::new("installer-list");
        let (gone, second, third) = (
            dir.path().join("deleted"),
            dir.path().join("second"),
            dir.path().join("third"),
        );
        make_xplane_folder(&second);
        make_xplane_folder(&third);
        let list = dir.path().join(INSTALLER_FILE);
        let lines = [&gone, &second, &third].map(|path| path.display().to_string());
        write_file(&list, &lines.join("\n"));

        let places = SearchPlaces {
            installer_file: Some(list.clone()),
            ..SearchPlaces::default()
        };
        let found = find_xplane(&places).unwrap();
        assert_eq!(found.path, second);
        assert_eq!(found.source, XPlaneSource::InstallerFile(list));
    }

    #[test]
    fn valid_installer_entries_skip_missing_folders() {
        let dir = TempDir::new("valid-entries");
        let (gone, kept) = (dir.path().join("deleted"), dir.path().join("kept"));
        make_xplane_folder(&kept);
        let list = dir.path().join(INSTALLER_FILE);
        write_file(&list, &format!("{}\n{}", gone.display(), kept.display()));
        assert_eq!(valid_installer_entries(&list), [kept]);
        assert_eq!(
            valid_installer_entries(&dir.path().join("none.txt")),
            Vec::<PathBuf>::new()
        );
    }

    #[test]
    fn default_location_is_the_last_resort() {
        let dir = TempDir::new("default");
        let default = dir.path().join("X-Plane 12");
        make_xplane_folder(&default);
        let places = SearchPlaces {
            installer_file: Some(dir.path().join("missing.txt")),
            default: Some(default.clone()),
            ..SearchPlaces::default()
        };
        let found = find_xplane(&places).unwrap();
        assert_eq!((found.path, found.source), (default, XPlaneSource::Default));
    }

    #[test]
    fn nothing_found_lists_every_folder_tried() {
        let dir = TempDir::new("nothing");
        let (listed, default) = (dir.path().join("listed"), dir.path().join("default"));
        let list = dir.path().join(INSTALLER_FILE);
        write_file(&list, &listed.display().to_string());
        let places = SearchPlaces {
            installer_file: Some(list),
            default: Some(default.clone()),
            ..SearchPlaces::default()
        };
        match find_xplane(&places) {
            Err(Error::XPlaneNotFound { tried }) => assert_eq!(tried, [listed, default]),
            other => panic!("expected XPlaneNotFound, got {other:?}"),
        }
    }

    #[test]
    fn leading_tilde_becomes_the_home_folder() {
        let home = Path::new("/home/pilot");
        assert_eq!(
            expand_tilde(Path::new("~/X-Plane 12"), Some(home)),
            PathBuf::from("/home/pilot/X-Plane 12")
        );
        assert_eq!(
            expand_tilde(Path::new("/opt/~x"), Some(home)),
            PathBuf::from("/opt/~x")
        );
    }
}
