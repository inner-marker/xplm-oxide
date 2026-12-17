//! An aircraft's liveries, for flight descriptions: a livery by name or by number, the list of an
//! aircraft's liveries in X-Plane's order, and the check that a livery number still exists.
//!
//! X-Plane numbers an aircraft's liveries 0 for the default, then 1 onwards for the folders in
//! its `liveries` folder. It reads the number (`livery_index`, a key Laminar's format page
//! doesn't list; plan 36) without checking it: a number past the end quietly gives the default
//! livery. So [`init_flight`](super::init_flight) and [`update_flight`](super::update_flight)
//! read the folders again when the flight is sent, and refuse a number that no longer exists
//! (e.g. a livery folder deleted after the plugin listed them).

use std::path::{Path, PathBuf};

use crate::wrappers::xplmwrap_utilities::FilePathUtilities;

use super::flight::{AircraftSpec, FlightError};

/// Which livery an aircraft wears.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Livery {
    /// A folder name in the aircraft's `liveries` folder, e.g. `"waves"`.
    Name(String),
    /// A livery by number: 0 is the default livery, 1 onwards the folders in the order
    /// [`liveries`] lists them. Checked against the folders when the flight is sent.
    Index(u32),
}

/// Why an aircraft's liveries couldn't be listed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiveryError {
    /// The `liveries` folder that couldn't be read.
    pub folder: PathBuf,
    /// The reason, from the operating system.
    pub reason: String,
}

impl std::fmt::Display for LiveryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "could not read the livery folder {}: {}",
            self.folder.display(),
            self.reason
        )
    }
}

impl std::error::Error for LiveryError {}

/// The aircraft's livery folder names, in X-Plane's order: entry 0 is [`Livery::Index`] 1.
///
/// `aircraft_path` is the `.acf` file relative to the X-Plane folder, as in [`AircraftSpec`].
/// An aircraft without a `liveries` folder has none (only the default, index 0).
///
/// The order is the folder names sorted by byte value: digits, then capitals, then lower case.
/// X-Plane 12.4.4 matched it for lower-case names, a name starting with a digit (before the
/// letters), and an empty folder (which counts). Names with capitals haven't been checked yet: if
/// X-Plane ignores case when it sorts, their indexes would differ (plan 36).
///
/// # Errors
///
/// [`LiveryError`] if the `liveries` folder exists but can't be read.
///
/// # Examples
///
/// ```no_run
/// # use xplm_oxide::prelude::*;
/// # fn main() -> Result<(), LiveryError> {
/// let names = liveries("Aircraft/Laminar Research/Cessna 172 SP/Cessna_172SP.acf")?;
/// for (number, name) in (1..).zip(&names) {
///     log!("livery {number}: {name}\n");
/// }
/// # Ok(())
/// # }
/// ```
pub fn liveries(aircraft_path: &str) -> Result<Vec<String>, LiveryError> {
    let system_path = FilePathUtilities::new().get_system_path();
    read_liveries(&liveries_folder(Path::new(&system_path), aircraft_path))
}

/// Check every [`Livery::Index`] in `aircraft` against the aircraft's livery folders as they are
/// now, so a missing livery is an error rather than X-Plane's silent fallback to the default.
pub(crate) fn check_livery_indexes<'a>(
    aircraft: impl IntoIterator<Item = &'a AircraftSpec>,
) -> Result<(), FlightError> {
    for spec in aircraft {
        if let Some(Livery::Index(index)) = spec.livery {
            // Index 0, the default livery, always exists; don't touch the disk for it.
            if index == 0 {
                continue;
            }
            let count = liveries(&spec.path).map_err(FlightError::Liveries)?.len();
            check_index(index, count)?;
        }
    }
    Ok(())
}

/// `index` against an aircraft with `count` livery folders: 0 (the default) to `count`.
fn check_index(index: u32, count: usize) -> Result<(), FlightError> {
    // A count too big for u32 can't be exceeded by a u32 index.
    let in_range = u32::try_from(count).map_or(true, |count| index <= count);
    if in_range {
        Ok(())
    } else {
        Err(FlightError::LiveryIndex { index, count })
    }
}

/// The `liveries` folder next to the `.acf` at `aircraft_path` (relative to `system_path`, with
/// `/` separators).
fn liveries_folder(system_path: &Path, aircraft_path: &str) -> PathBuf {
    let mut folder = system_path.to_path_buf();
    // Every component but the last (the .acf file itself) is a folder.
    let components: Vec<&str> = aircraft_path.split('/').collect();
    if let Some((_acf, folders)) = components.split_last() {
        folder.extend(folders.iter().filter(|name| !name.is_empty()));
    }
    folder.join("liveries")
}

/// The livery names in `folder`, sorted; none if the folder doesn't exist.
fn read_liveries(folder: &Path) -> Result<Vec<String>, LiveryError> {
    let error = |err: std::io::Error| LiveryError {
        folder: folder.to_path_buf(),
        reason: err.to_string(),
    };
    let entries = match std::fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => return Err(error(err)),
    };
    let mut folders = Vec::new();
    for entry in entries {
        let entry = entry.map_err(error)?;
        let is_folder = entry.file_type().map_err(error)?.is_dir();
        folders.push((entry.file_name().to_string_lossy().into_owned(), is_folder));
    }
    Ok(livery_names(folders))
}

/// The livery names from a folder's entries (`(name, is_folder)`), in X-Plane's order: folders
/// only, hidden ones (`.` first, e.g. macOS's own) left out, sorted alphabetically.
fn livery_names(entries: Vec<(String, bool)>) -> Vec<String> {
    let mut names: Vec<String> = entries
        .into_iter()
        .filter(|(name, is_folder)| *is_folder && !name.starts_with('.'))
        .map(|(name, _)| name)
        .collect();
    names.sort();
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, is_folder: bool) -> (String, bool) {
        (name.to_owned(), is_folder)
    }

    #[test]
    fn livery_names_are_folders_sorted_alphabetically() {
        let names = livery_names(vec![
            entry("waves", true),
            entry("full_white", true),
            entry("readme.txt", false),
            entry("old_style", true),
            entry(".DS_Store", false),
            entry(".hidden", true),
        ]);
        assert_eq!(names, ["full_white", "old_style", "waves"]);
    }

    #[test]
    fn liveries_folder_is_next_to_the_acf() {
        let folder = liveries_folder(
            Path::new("/X-Plane 12"),
            "Aircraft/Laminar Research/Cessna 172 SP/Cessna_172SP.acf",
        );
        assert_eq!(
            folder,
            Path::new("/X-Plane 12/Aircraft/Laminar Research/Cessna 172 SP/liveries")
        );
    }

    #[test]
    fn liveries_folder_ignores_empty_components() {
        let folder = liveries_folder(Path::new("/X-Plane 12"), "/Aircraft//C172/C172.acf");
        assert_eq!(folder, Path::new("/X-Plane 12/Aircraft/C172/liveries"));
    }

    #[test]
    fn missing_liveries_folder_means_no_liveries() {
        let folder = Path::new("/no such X-Plane folder/Aircraft/C172/liveries");
        assert_eq!(read_liveries(folder), Ok(Vec::new()));
    }

    #[test]
    fn livery_index_up_to_the_folder_count_is_accepted() {
        assert_eq!(check_index(0, 0), Ok(()));
        assert_eq!(check_index(4, 4), Ok(()));
    }

    #[test]
    fn livery_index_past_the_folder_count_is_refused() {
        assert_eq!(
            check_index(5, 4),
            Err(FlightError::LiveryIndex { index: 5, count: 4 })
        );
        assert_eq!(
            check_index(1, 0),
            Err(FlightError::LiveryIndex { index: 1, count: 0 })
        );
    }
}
