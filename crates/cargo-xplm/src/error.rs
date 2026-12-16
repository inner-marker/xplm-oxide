//! The one error type for building and installing a plugin.

use std::fmt;
use std::io;
use std::path::PathBuf;
use std::process::ExitStatus;

/// Everything that can stop a build or an install.
#[derive(Debug)]
#[non_exhaustive]
pub enum Error {
    /// A file or folder operation failed.
    Io {
        /// What was being done, e.g. "copy the plugin to".
        action: &'static str,
        /// The file or folder it was done to.
        path: PathBuf,
        /// The underlying error.
        source: io::Error,
    },
    /// A program (`cargo`, `lipo`) couldn't be started.
    Spawn {
        /// The program.
        program: String,
        /// The underlying error.
        source: io::Error,
    },
    /// A program ran and failed.
    CommandFailed {
        /// The command line, for the message.
        command: String,
        /// How it ended.
        status: ExitStatus,
        /// A suggestion for the user, if there is one.
        hint: Option<String>,
    },
    /// Cargo's JSON output couldn't be read.
    CargoOutput(io::Error),
    /// `cargo metadata` failed.
    Metadata(cargo_metadata::Error),
    /// `--package` named a package that isn't in the workspace.
    PackageNotFound(String),
    /// No `--package` was given, and the current folder isn't inside a package.
    NoPackage,
    /// The plugin's target isn't a `cdylib`, so there's no plugin to build.
    NoCdylib {
        /// The package.
        package: String,
        /// Which target: "its library" or "example `name`".
        target: String,
    },
    /// `--example` named an example the package doesn't have.
    ExampleNotFound {
        /// The package.
        package: String,
        /// The example asked for.
        example: String,
    },
    /// The build finished but cargo reported no library for the plugin.
    ArtifactNotFound(String),
    /// `[package.metadata.xplm] assets` (or the old `xplm-install` table's) isn't a string.
    BadAssetsSetting(String),
    /// The assets folder named in `Cargo.toml` doesn't exist.
    AssetsNotFound(PathBuf),
    /// `--universal` was asked for on a platform other than macOS.
    UniversalNeedsMac,
    /// The tool is running on a platform X-Plane doesn't support.
    UnsupportedPlatform,
    /// A folder given explicitly (`--xplane`, `XPLANE_DIR`) isn't an X-Plane folder.
    NotXPlaneFolder {
        /// The folder.
        path: PathBuf,
        /// Where it came from, for the message.
        from: String,
    },
    /// No X-Plane folder was found in any of the usual places.
    XPlaneNotFound {
        /// The folders that were checked, in order.
        tried: Vec<PathBuf>,
    },
    /// The installed plugin couldn't be replaced because something has it open.
    InUse(PathBuf),
    /// `--aircraft` (or a recent target) names a folder that doesn't hold an `.acf` file.
    AircraftNotFound(PathBuf),
    /// `--scenery` (or a recent target) names a scenery package folder that doesn't exist.
    SceneryNotFound(PathBuf),
    /// The picker has nothing to offer, e.g. no aircraft were found.
    NothingToPick(String),
    /// The user cancelled the picker (Esc or Ctrl-C).
    Cancelled,
    /// The picker couldn't run (a terminal error).
    Prompt(String),
    /// The recent targets file isn't valid, or the targets can't be written to it.
    RecentFile {
        /// The file.
        path: PathBuf,
        /// What's wrong.
        message: String,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io {
                action,
                path,
                source,
            } => write!(f, "can't {action} {}: {source}", path.display()),
            Self::Spawn { program, source } => write!(f, "can't run `{program}`: {source}"),
            Self::CommandFailed {
                command,
                status,
                hint,
            } => {
                write!(f, "`{command}` failed ({status})")?;
                if let Some(hint) = hint {
                    write!(f, "\nhint: {hint}")?;
                }
                Ok(())
            }
            Self::CargoOutput(source) => write!(f, "can't read cargo's output: {source}"),
            Self::Metadata(source) => write!(f, "`cargo metadata` failed: {source}"),
            Self::PackageNotFound(name) => write!(f, "no package named `{name}` in the workspace"),
            Self::NoPackage => write!(
                f,
                "this folder isn't inside a package; run it in your plugin's folder or pass \
                 --package"
            ),
            Self::NoCdylib { package, target } => write!(
                f,
                "{target} in package `{package}` isn't a `cdylib`; set `crate-type = \
                 [\"cdylib\"]` for it in Cargo.toml"
            ),
            Self::ExampleNotFound { package, example } => {
                write!(f, "package `{package}` has no example named `{example}`")
            }
            Self::ArtifactNotFound(name) => {
                write!(
                    f,
                    "the build succeeded but cargo reported no library for `{name}`"
                )
            }
            Self::BadAssetsSetting(package) => write!(
                f,
                "`assets` in package `{package}`'s `[package.metadata.xplm]` must be a folder \
                 path (a string)"
            ),
            Self::AssetsNotFound(path) => {
                write!(f, "the assets folder {} doesn't exist", path.display())
            }
            Self::UniversalNeedsMac => write!(f, "--universal is only supported on macOS"),
            Self::UnsupportedPlatform => {
                write!(
                    f,
                    "X-Plane plugins can only be built on macOS, Windows or Linux"
                )
            }
            Self::NotXPlaneFolder { path, from } => write!(
                f,
                "{} (from {from}) doesn't look like an X-Plane folder (no Resources/plugins \
                 inside)",
                path.display()
            ),
            Self::XPlaneNotFound { tried } => {
                write!(f, "no X-Plane folder found. Checked:")?;
                for path in tried {
                    write!(f, "\n  {}", path.display())?;
                }
                write!(
                    f,
                    "\nPass --xplane PATH or set the XPLANE_DIR environment variable."
                )
            }
            Self::AircraftNotFound(folder) => write!(
                f,
                "no aircraft at {} (a folder under Aircraft/ that holds an .acf file)",
                folder.display()
            ),
            Self::SceneryNotFound(folder) => {
                write!(f, "no scenery package at {}", folder.display())
            }
            Self::NothingToPick(what) => write!(f, "found no {what} to choose from"),
            Self::Cancelled => write!(f, "cancelled; nothing was installed"),
            Self::Prompt(message) => write!(f, "the picker failed: {message}"),
            Self::RecentFile { path, message } => write!(f, "{}: {message}", path.display()),
            Self::InUse(path) => write!(
                f,
                "can't replace {}: it's in use. Quit X-Plane (or disable the plugin) and retry.",
                path.display()
            ),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } | Self::Spawn { source, .. } | Self::CargoOutput(source) => {
                Some(source)
            }
            Self::Metadata(source) => Some(source),
            Self::CommandFailed { .. }
            | Self::PackageNotFound(_)
            | Self::NoPackage
            | Self::NoCdylib { .. }
            | Self::ExampleNotFound { .. }
            | Self::ArtifactNotFound(_)
            | Self::BadAssetsSetting(_)
            | Self::AssetsNotFound(_)
            | Self::UniversalNeedsMac
            | Self::UnsupportedPlatform
            | Self::NotXPlaneFolder { .. }
            | Self::XPlaneNotFound { .. }
            | Self::InUse(_)
            | Self::AircraftNotFound(_)
            | Self::SceneryNotFound(_)
            | Self::NothingToPick(_)
            | Self::Cancelled
            | Self::Prompt(_)
            | Self::RecentFile { .. } => None,
        }
    }
}

impl From<cargo_metadata::Error> for Error {
    fn from(source: cargo_metadata::Error) -> Self {
        Self::Metadata(source)
    }
}

/// A closure for `map_err` that wraps an I/O error with what was being done and to which path.
pub(crate) fn io_error(
    action: &'static str,
    path: impl Into<PathBuf>,
) -> impl FnOnce(io::Error) -> Error {
    let path = path.into();
    move |source| Error::Io {
        action,
        path,
        source,
    }
}
