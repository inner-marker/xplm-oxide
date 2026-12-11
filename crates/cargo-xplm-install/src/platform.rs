//! The platforms X-Plane runs on, and the file names and folders each uses for a plugin.

use std::fmt;

/// A platform X-Plane runs on.
///
/// The tool builds for the platform it's running on (no cross-compiling), so this is usually
/// [`Platform::current`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    /// macOS.
    Mac,
    /// Windows.
    Windows,
    /// Linux.
    Linux,
}

impl Platform {
    /// The platform this tool is running on, or `None` if X-Plane doesn't run there.
    #[must_use]
    pub fn current() -> Option<Self> {
        if cfg!(target_os = "macos") {
            Some(Self::Mac)
        } else if cfg!(target_os = "windows") {
            Some(Self::Windows)
        } else if cfg!(target_os = "linux") {
            Some(Self::Linux)
        } else {
            None
        }
    }

    /// The plugin's platform subfolder in X-Plane's layout, e.g. `mac_x64`.
    ///
    /// The `_x64` names are X-Plane's, kept for Apple Silicon and universal plugins too.
    #[must_use]
    pub fn folder(self) -> &'static str {
        match self {
            Self::Mac => "mac_x64",
            Self::Windows => "win_x64",
            Self::Linux => "lin_x64",
        }
    }

    /// The extension of the shared library cargo builds for a `cdylib` here.
    #[must_use]
    pub fn library_extension(self) -> &'static str {
        match self {
            Self::Mac => "dylib",
            Self::Windows => "dll",
            Self::Linux => "so",
        }
    }
}

impl fmt::Display for Platform {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Mac => "macOS",
            Self::Windows => "Windows",
            Self::Linux => "Linux",
        })
    }
}
