//! Choosing where to install: an X-Plane folder and a scope in it, or an output folder.
//!
//! 1. `--out-dir` wins: no X-Plane folder is needed.
//! 2. The X-Plane folder is found as [`find_xplane`] says. If the X-Plane installer lists several
//!    and there's a terminal, the user picks one.
//! 3. The scope comes from `--global`, `--aircraft` or `--scenery`. Without one, the picker asks
//!    (recent targets first) if there's a terminal; otherwise it's global.
//!
//! After a successful install, [`Destination::remember`] adds the target to the recent ones.

use std::fmt;
use std::path::PathBuf;

use clap::Args;

use crate::error::Error;
use crate::picker::{is_interactive, pick_scope, pick_xplane};
use crate::recent::{RecentTarget, Recents, default_recent_file, old_recent_file};
use crate::scope::{Scope, aircraft_scope, scenery_scope};
use crate::xplane::{
    SearchPlaces, XPlaneFolder, XPlaneSource, find_xplane, valid_installer_entries,
};

/// The command-line options that choose the destination, shared by `cargo xplm install` and the
/// repository's `cargo xtask install` (flatten them into a `clap` parser).
//
// `help = "…"` rather than doc comments for the help text: it's shown as is in `--help`, so it
// has no backticks (which Clippy's `doc_markdown` wants around names in doc comments) and may
// contain `<name>` (which rustdoc reads as an HTML tag).
#[derive(Debug, Clone, Default, Args)]
pub struct DestinationArgs {
    /// The X-Plane folder (`--xplane`).
    #[arg(
        long,
        value_name = "PATH",
        conflicts_with = "out_dir",
        help = "The X-Plane folder (default: $XPLANE_DIR, the X-Plane installer's list, then \
                ~/X-Plane 12)"
    )]
    pub xplane: Option<PathBuf>,

    /// An output folder instead of X-Plane (`--out-dir`).
    #[arg(
        long,
        value_name = "PATH",
        help = "Write <name>/<platform>/<name>.xpl under PATH instead of installing into X-Plane"
    )]
    pub out_dir: Option<PathBuf>,

    /// Install globally (`--global`).
    #[arg(
        long,
        group = "scope",
        conflicts_with = "out_dir",
        help = "Install into Resources/plugins (the default when there's no terminal for the \
                picker)"
    )]
    pub global: bool,

    /// Install into this aircraft (`--aircraft`): its folder under `Aircraft/`.
    #[arg(
        long,
        value_name = "PATH",
        group = "scope",
        conflicts_with = "out_dir",
        help = "Install into an aircraft: its folder under Aircraft/, e.g. \
                \"Laminar Research/Cessna 172 SP\""
    )]
    pub aircraft: Option<String>,

    /// Install into this scenery package (`--scenery`): its folder in `Custom Scenery/`.
    #[arg(
        long,
        value_name = "PACKAGE",
        group = "scope",
        conflicts_with = "out_dir",
        help = "Install into a scenery package: its folder name in Custom Scenery/"
    )]
    pub scenery: Option<String>,

    /// Picker: plain substring matching instead of fuzzy (`--exact`).
    #[arg(
        long,
        help = "In the picker, match what's typed as a plain substring instead of fuzzily"
    )]
    pub exact: bool,
}

/// Where plugins are installed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Destination {
    /// A scope in an X-Plane folder.
    XPlane {
        /// The X-Plane folder, and where it was found.
        xplane: XPlaneFolder,
        /// Where in it.
        scope: Scope,
    },
    /// An output folder (`--out-dir`), written in the same layout as `Resources/plugins/`.
    OutDir(PathBuf),
}

impl Destination {
    /// Chooses the destination from the command line, asking with the picker where it's
    /// missing and there's a terminal (see the module docs).
    ///
    /// Call it before building, so a wrong folder is reported before a long build.
    ///
    /// # Errors
    ///
    /// - The errors of [`find_xplane`].
    /// - [`Error::AircraftNotFound`] or [`Error::SceneryNotFound`] for a scope that doesn't
    ///   exist.
    /// - The picker's errors ([`pick_scope`]), including [`Error::Cancelled`].
    pub fn choose(args: &DestinationArgs) -> Result<Self, Error> {
        if let Some(out_dir) = &args.out_dir {
            return Ok(Self::OutDir(out_dir.clone()));
        }
        let interactive = is_interactive();
        let xplane = choose_xplane(args, interactive)?;
        let scope = match requested_scope(args, &xplane)? {
            Some(scope) => scope,
            None if interactive => {
                let recent = load_recents().map(|recents| recents.scopes_for(&xplane.path));
                pick_scope(&xplane.path, &recent.unwrap_or_default(), args.exact)?
            }
            None => Scope::Global,
        };
        Ok(Self::XPlane { xplane, scope })
    }

    /// The plugins folder to install into.
    #[must_use]
    pub fn plugins_dir(&self) -> PathBuf {
        match self {
            Self::XPlane { xplane, scope } => scope.plugins_dir(&xplane.path),
            Self::OutDir(out_dir) => out_dir.clone(),
        }
    }

    /// Adds this destination to the recent targets (nothing for an output folder).
    ///
    /// Call it after a successful install. A recent list that can't be read or saved is a
    /// warning on stderr, never an error: the install has already happened.
    pub fn remember(&self) {
        let Self::XPlane { xplane, scope } = self else {
            return;
        };
        let Some(mut recents) = load_recents() else {
            return;
        };
        recents.add(RecentTarget {
            xplane: xplane.path.clone(),
            scope: scope.clone(),
        });
        if let Err(error) = recents.save() {
            eprintln!("warning: couldn't save the recent targets: {error}");
        }
    }

    /// What to tell the user once the plugins are installed, if anything.
    #[must_use]
    pub fn after_install_note(&self) -> Option<&'static str> {
        match self {
            Self::XPlane { .. } => Some(
                "Restart X-Plane to load it (or reload plugins in a running X-Plane, e.g. with \
                 reload_this_plugin).",
            ),
            Self::OutDir(_) => None,
        }
    }
}

impl fmt::Display for Destination {
    /// For the user: which X-Plane folder and why, and where in it; or the output folder.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::XPlane { xplane, scope } => write!(
                f,
                "X-Plane: {} (from {})\nInstalling: {scope}",
                xplane.path.display(),
                xplane.source
            ),
            Self::OutDir(out_dir) => write!(f, "Output folder: {}", out_dir.display()),
        }
    }
}

/// The X-Plane folder. If nothing names one and the installer lists several valid ones, the
/// user picks (with a terminal) or the first is used (without).
fn choose_xplane(args: &DestinationArgs, interactive: bool) -> Result<XPlaneFolder, Error> {
    let places = SearchPlaces::from_system(args.xplane.clone());
    let named = places.flag.is_some() || places.env_var.is_some();
    if interactive
        && !named
        && let Some(list) = &places.installer_file
    {
        let entries = valid_installer_entries(list);
        if entries.len() > 1 {
            return Ok(XPlaneFolder {
                path: pick_xplane(entries, args.exact)?,
                source: XPlaneSource::InstallerFile(list.clone()),
            });
        }
    }
    find_xplane(&places)
}

/// The scope the flags ask for, checked; `None` if no scope flag was given.
fn requested_scope(args: &DestinationArgs, xplane: &XPlaneFolder) -> Result<Option<Scope>, Error> {
    if let Some(path) = &args.aircraft {
        return aircraft_scope(&xplane.path, path).map(Some);
    }
    if let Some(package) = &args.scenery {
        return scenery_scope(&xplane.path, package).map(Some);
    }
    Ok(args.global.then_some(Scope::Global))
}

/// The recent targets, or `None` (with a warning) if there's no config folder or the file can't
/// be read.
fn load_recents() -> Option<Recents> {
    let Some(file) = default_recent_file() else {
        eprintln!("warning: no config folder for the recent targets");
        return None;
    };
    match Recents::load_or_take_over(file, old_recent_file().as_deref()) {
        Ok(recents) => Some(recents),
        Err(error) => {
            eprintln!(
                "warning: ignoring the recent targets ({error}); delete the file to start a new list"
            );
            None
        }
    }
}
