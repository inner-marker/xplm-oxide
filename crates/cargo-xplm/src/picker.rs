//! The interactive picker: which X-Plane, and where in it.
//!
//! Each list is an `inquire` `Select`: typing filters it on every keystroke (backspace too), and
//! the arrow keys and Enter choose. Matching is fuzzy by default; `--exact` makes it a plain
//! case-insensitive substring match. Esc or Ctrl-C cancels without installing.
//!
//! The picker only runs when there's a terminal to show it in ([`is_interactive`]); without one
//! (CI, scripts) the tool installs globally.

use std::fmt;
use std::io::IsTerminal;
use std::path::{Path, PathBuf};

use inquire::{InquireError, Select};

use crate::error::Error;
use crate::scope::{Scope, aircraft_scope, find_aircraft, find_scenery, scenery_scope};

/// How many rows a list shows at once (it scrolls past that).
const PAGE_SIZE: usize = 15;

/// Whether the picker can run: both standard input and output are a terminal.
#[must_use]
pub fn is_interactive() -> bool {
    std::io::stdin().is_terminal() && std::io::stdout().is_terminal()
}

/// Asks which of several X-Plane folders to use.
///
/// # Errors
///
/// [`Error::Cancelled`] on Esc or Ctrl-C, and [`Error::Prompt`] if the terminal fails.
pub fn pick_xplane(folders: Vec<PathBuf>, exact: bool) -> Result<PathBuf, Error> {
    let choices = folders.into_iter().map(Shown).collect();
    let chosen = prompt(
        "Which X-Plane? (the installer lists several)",
        choices,
        exact,
    )?;
    Ok(chosen.0)
}

/// Asks where in the X-Plane folder `xplane` to install: one of the `recent` scopes, globally,
/// an aircraft or a scenery package (each from a second, filterable list).
///
/// A recent aircraft or scenery package is checked again, since it may have been removed.
///
/// # Errors
///
/// [`Error::Cancelled`] on Esc or Ctrl-C, [`Error::Prompt`] if the terminal fails,
/// [`Error::NothingToPick`] if there are no aircraft or scenery packages to choose from, and
/// [`Error::AircraftNotFound`] or [`Error::SceneryNotFound`] for a recent target that's gone.
pub fn pick_scope(xplane: &Path, recent: &[Scope], exact: bool) -> Result<Scope, Error> {
    let choices = scope_choices(recent);
    match prompt("Install where?", choices, exact)? {
        ScopeChoice::Recent(Scope::Global) | ScopeChoice::Global => Ok(Scope::Global),
        ScopeChoice::Recent(Scope::Aircraft(path)) => aircraft_scope(xplane, &path),
        ScopeChoice::Recent(Scope::Scenery(package)) => scenery_scope(xplane, &package),
        ScopeChoice::Aircraft => {
            let aircraft = non_empty(
                find_aircraft(xplane),
                "aircraft (folders with an .acf file)",
            )?;
            Ok(Scope::Aircraft(prompt("Which aircraft?", aircraft, exact)?))
        }
        ScopeChoice::Scenery => {
            let packages = non_empty(find_scenery(xplane), "scenery packages in Custom Scenery")?;
            Ok(Scope::Scenery(prompt(
                "Which scenery package?",
                packages,
                exact,
            )?))
        }
    }
}

/// One row of the first list.
#[derive(Debug, Clone, PartialEq, Eq)]
enum ScopeChoice {
    /// A recent target, listed first.
    Recent(Scope),
    /// `Resources/plugins/`.
    Global,
    /// Opens the list of aircraft.
    Aircraft,
    /// Opens the list of scenery packages.
    Scenery,
}

impl fmt::Display for ScopeChoice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Recent(scope) => write!(f, "Recent: {scope}"),
            Self::Global => write!(f, "Global (Resources/plugins)"),
            Self::Aircraft => write!(f, "An aircraft…"),
            Self::Scenery => write!(f, "A scenery package…"),
        }
    }
}

/// The first list's rows: the recent scopes, then the three scopes.
fn scope_choices(recent: &[Scope]) -> Vec<ScopeChoice> {
    recent
        .iter()
        .cloned()
        .map(ScopeChoice::Recent)
        .chain([
            ScopeChoice::Global,
            ScopeChoice::Aircraft,
            ScopeChoice::Scenery,
        ])
        .collect()
}

/// A path shown as text in a list.
struct Shown(PathBuf);

impl fmt::Display for Shown {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0.display())
    }
}

/// `items`, or [`Error::NothingToPick`] naming `what` if there are none.
fn non_empty(items: Vec<String>, what: &str) -> Result<Vec<String>, Error> {
    if items.is_empty() {
        Err(Error::NothingToPick(what.to_owned()))
    } else {
        Ok(items)
    }
}

/// Shows `choices` under `message` and returns the one chosen.
fn prompt<T: fmt::Display>(message: &str, choices: Vec<T>, exact: bool) -> Result<T, Error> {
    let mut select = Select::new(message, choices).with_page_size(PAGE_SIZE);
    if exact {
        select = select.with_scorer(&substring_score);
    }
    select.prompt().map_err(|error| match error {
        InquireError::OperationCanceled | InquireError::OperationInterrupted => Error::Cancelled,
        other @ (InquireError::NotTTY
        | InquireError::InvalidConfiguration(_)
        | InquireError::IO(_)
        | InquireError::Custom(_)) => Error::Prompt(other.to_string()),
    })
}

/// `--exact` matching for [`Select::with_scorer`]: a row matches if it contains what was typed,
/// ignoring case. Every match scores the same, so the list keeps its order.
fn substring_score<T>(typed: &str, _choice: &T, shown: &str, _index: usize) -> Option<i64> {
    shown
        .to_lowercase()
        .contains(&typed.to_lowercase())
        .then_some(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recent_scopes_come_first() {
        let recent = [Scope::Aircraft("A/B".to_owned()), Scope::Global];
        let shown: Vec<String> = scope_choices(&recent)
            .iter()
            .map(ToString::to_string)
            .collect();
        assert_eq!(
            shown,
            [
                "Recent: aircraft A/B",
                "Recent: global (Resources/plugins)",
                "Global (Resources/plugins)",
                "An aircraft…",
                "A scenery package…",
            ]
        );
    }

    #[test]
    fn exact_matching_is_a_case_insensitive_substring() {
        let row = "Laminar Research/Cessna 172 SP";
        assert_eq!(substring_score("cessna 172", &(), row, 0), Some(0));
        assert_eq!(substring_score("", &(), row, 0), Some(0));
        // Fuzzy matching would accept this; exact doesn't.
        assert_eq!(substring_score("lrc172", &(), row, 0), None);
    }

    #[test]
    fn empty_lists_are_reported() {
        assert!(matches!(
            non_empty(Vec::new(), "aircraft"),
            Err(Error::NothingToPick(_))
        ));
    }
}
