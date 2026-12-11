//! Install scopes: where in X-Plane a plugin goes.
//!
//! | Scope | Plugins folder |
//! |---|---|
//! | Global | `Resources/plugins/` |
//! | Aircraft | `Aircraft/<path>/plugins/` (X-Plane loads it with that aircraft) |
//! | Scenery | `Custom Scenery/<package>/plugins/` (loaded with that scenery package) |
//!
//! An aircraft is any folder under `Aircraft/` that holds an `.acf` file. Aircraft are nested
//! (`Aircraft/Laminar Research/Cessna 172 SP/`), and folder names alone aren't unique, so an
//! aircraft is named by its path under `Aircraft/`, with `/` separators on every platform.
//!
//! A scenery package is a top-level folder of `Custom Scenery/`. Symlinks (and Windows
//! junctions) to folders count; Windows `.lnk` shortcuts and macOS Finder aliases are files, not
//! folders, so they're skipped.

use std::fmt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::Error;

/// X-Plane's aircraft folder.
pub const AIRCRAFT_FOLDER: &str = "Aircraft";

/// X-Plane's scenery packages folder.
pub const SCENERY_FOLDER: &str = "Custom Scenery";

/// How deep under `Aircraft/` to look for `.acf` files. Real layouts are two or three levels
/// deep; the limit also stops a symlink loop.
const MAX_AIRCRAFT_DEPTH: usize = 8;

/// Where in X-Plane a plugin is installed.
///
/// Serialized (for the recent targets) as `scope = "global"`, or `scope = "aircraft"` /
/// `"scenery"` with a `path`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "scope", content = "path", rename_all = "lowercase")]
pub enum Scope {
    /// `Resources/plugins/`: loaded for every flight.
    Global,
    /// An aircraft's `plugins/` folder; the aircraft's path under `Aircraft/`, `/`-separated.
    Aircraft(String),
    /// A scenery package's `plugins/` folder; the package's folder name.
    Scenery(String),
}

impl Scope {
    /// The plugins folder for this scope in the X-Plane folder `xplane`.
    #[must_use]
    pub fn plugins_dir(&self, xplane: &Path) -> PathBuf {
        match self {
            Self::Global => xplane.join("Resources").join("plugins"),
            Self::Aircraft(path) => {
                join_slash_path(&xplane.join(AIRCRAFT_FOLDER), path).join("plugins")
            }
            Self::Scenery(package) => xplane.join(SCENERY_FOLDER).join(package).join("plugins"),
        }
    }
}

impl fmt::Display for Scope {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Global => write!(f, "global (Resources/plugins)"),
            Self::Aircraft(path) => write!(f, "aircraft {path}"),
            Self::Scenery(package) => write!(f, "scenery package {package}"),
        }
    }
}

/// The aircraft in the X-Plane folder `xplane`: the paths under `Aircraft/` of the folders that
/// hold an `.acf` file, sorted. Folders that can't be read are skipped.
#[must_use]
pub fn find_aircraft(xplane: &Path) -> Vec<String> {
    let mut found = Vec::new();
    collect_aircraft(&xplane.join(AIRCRAFT_FOLDER), &[], 0, &mut found);
    found.sort_by_key(|path| path.to_lowercase());
    found
}

/// Adds the aircraft at or below `folder` (whose path under `Aircraft/` is `parts`) to `found`.
///
/// It doesn't look inside an aircraft's folder: its subfolders (`liveries/`, `objects/`,
/// `plugins/`) aren't aircraft, and skipping them keeps the search quick.
fn collect_aircraft(folder: &Path, parts: &[String], depth: usize, found: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    let mut subfolders = Vec::new();
    let mut is_aircraft = false;
    for entry in entries.flatten() {
        let path = entry.path();
        // `is_dir` / `is_file` follow symlinks.
        if path.is_dir() {
            subfolders.push(path);
        } else if path
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("acf"))
        {
            is_aircraft = true;
        }
    }
    if is_aircraft && !parts.is_empty() {
        found.push(parts.join("/"));
        return;
    }
    if depth >= MAX_AIRCRAFT_DEPTH {
        return;
    }
    for subfolder in subfolders {
        // A name that isn't UTF-8 can't be typed or shown reliably; skip it.
        let Some(name) = subfolder.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        let mut sub_parts = parts.to_vec();
        sub_parts.push(name.to_owned());
        collect_aircraft(&subfolder, &sub_parts, depth.saturating_add(1), found);
    }
}

/// The scenery packages in the X-Plane folder `xplane`: the folders (and symlinks to folders) in
/// `Custom Scenery/`, sorted. Empty if it can't be read.
#[must_use]
pub fn find_scenery(xplane: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(xplane.join(SCENERY_FOLDER)) else {
        return Vec::new();
    };
    let mut packages: Vec<String> = entries
        .flatten()
        .filter(|entry| entry.path().is_dir())
        .filter_map(|entry| entry.file_name().to_str().map(str::to_owned))
        .collect();
    packages.sort_by_key(|name| name.to_lowercase());
    packages
}

/// The aircraft scope for `path` (under `Aircraft/`, `/` or the platform's separator), checked.
///
/// # Errors
///
/// [`Error::AircraftNotFound`] if the folder doesn't exist or holds no `.acf` file.
pub fn aircraft_scope(xplane: &Path, path: &str) -> Result<Scope, Error> {
    let normalized = path.replace('\\', "/").trim_matches('/').to_owned();
    let folder = join_slash_path(&xplane.join(AIRCRAFT_FOLDER), &normalized);
    if !normalized.is_empty() && holds_acf(&folder) {
        Ok(Scope::Aircraft(normalized))
    } else {
        Err(Error::AircraftNotFound(folder))
    }
}

/// The scenery scope for the package folder `package`, checked.
///
/// # Errors
///
/// [`Error::SceneryNotFound`] if `Custom Scenery/<package>` isn't a folder.
pub fn scenery_scope(xplane: &Path, package: &str) -> Result<Scope, Error> {
    let folder = xplane.join(SCENERY_FOLDER).join(package);
    if !package.is_empty() && folder.is_dir() {
        Ok(Scope::Scenery(package.to_owned()))
    } else {
        Err(Error::SceneryNotFound(folder))
    }
}

/// `base` joined with each part of the `/`-separated `path`.
fn join_slash_path(base: &Path, path: &str) -> PathBuf {
    path.split('/')
        .filter(|part| !part.is_empty())
        .fold(base.to_path_buf(), |joined, part| joined.join(part))
}

/// Whether `folder` holds an `.acf` file.
fn holds_acf(folder: &Path) -> bool {
    std::fs::read_dir(folder).is_ok_and(|entries| {
        entries.flatten().any(|entry| {
            let path = entry.path();
            path.is_file()
                && path
                    .extension()
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("acf"))
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{TempDir, write_file};

    /// An X-Plane folder with nested aircraft and two scenery packages.
    fn xplane(dir: &TempDir) -> PathBuf {
        let root = dir.path().join("X-Plane 12");
        let aircraft = root.join(AIRCRAFT_FOLDER);
        write_file(
            &aircraft.join("Laminar Research/Cessna 172 SP/Cessna_172SP.acf"),
            "",
        );
        write_file(
            &aircraft.join("Laminar Research/Cessna 172 SP/Cessna_172SP_G1000.acf"),
            "",
        );
        // An aircraft's subfolders aren't searched, even if they hold an .acf.
        write_file(
            &aircraft.join("Laminar Research/Cessna 172 SP/liveries/x/old.acf"),
            "",
        );
        write_file(&aircraft.join("Extra Aircraft/Glider/glider.ACF"), "");
        write_file(&aircraft.join("Empty Folder/readme.txt"), "");
        write_file(&root.join(SCENERY_FOLDER).join("scenery_packs.ini"), "");
        write_file(
            &root
                .join(SCENERY_FOLDER)
                .join("KSEA Demo/Earth nav data/apt.dat"),
            "",
        );
        write_file(
            &root.join(SCENERY_FOLDER).join("Airport Lights/library.txt"),
            "",
        );
        root
    }

    #[test]
    fn aircraft_are_folders_holding_an_acf() {
        let dir = TempDir::new("aircraft");
        let root = xplane(&dir);
        assert_eq!(
            find_aircraft(&root),
            ["Extra Aircraft/Glider", "Laminar Research/Cessna 172 SP"]
        );
    }

    #[test]
    fn scenery_packages_are_top_level_folders() {
        let dir = TempDir::new("scenery");
        let root = xplane(&dir);
        assert_eq!(find_scenery(&root), ["Airport Lights", "KSEA Demo"]);
    }

    #[cfg(unix)]
    #[test]
    fn symlinked_scenery_package_counts() {
        let dir = TempDir::new("scenery-link");
        let root = xplane(&dir);
        let elsewhere = dir.path().join("big disk/Ortho4XP tiles");
        std::fs::create_dir_all(&elsewhere).unwrap();
        std::os::unix::fs::symlink(&elsewhere, root.join(SCENERY_FOLDER).join("Ortho")).unwrap();
        assert_eq!(
            find_scenery(&root),
            ["Airport Lights", "KSEA Demo", "Ortho"]
        );
    }

    #[test]
    fn named_aircraft_and_scenery_are_checked() {
        let dir = TempDir::new("named");
        let root = xplane(&dir);
        assert_eq!(
            aircraft_scope(&root, "Laminar Research\\Cessna 172 SP/").unwrap(),
            Scope::Aircraft("Laminar Research/Cessna 172 SP".to_owned())
        );
        assert!(matches!(
            aircraft_scope(&root, "Empty Folder"),
            Err(Error::AircraftNotFound(_))
        ));
        assert!(matches!(
            aircraft_scope(&root, ""),
            Err(Error::AircraftNotFound(_))
        ));
        assert_eq!(
            scenery_scope(&root, "KSEA Demo").unwrap(),
            Scope::Scenery("KSEA Demo".to_owned())
        );
        assert!(matches!(
            scenery_scope(&root, "scenery_packs.ini"),
            Err(Error::SceneryNotFound(_))
        ));
    }

    #[test]
    fn each_scope_has_its_plugins_folder() {
        let root = Path::new("/X-Plane 12");
        assert_eq!(
            Scope::Global.plugins_dir(root),
            root.join("Resources").join("plugins")
        );
        assert_eq!(
            Scope::Aircraft("Laminar Research/Cessna 172 SP".to_owned()).plugins_dir(root),
            root.join("Aircraft")
                .join("Laminar Research")
                .join("Cessna 172 SP")
                .join("plugins")
        );
        assert_eq!(
            Scope::Scenery("KSEA Demo".to_owned()).plugins_dir(root),
            root.join("Custom Scenery")
                .join("KSEA Demo")
                .join("plugins")
        );
    }
}
