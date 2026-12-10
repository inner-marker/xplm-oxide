//! Copying a built plugin (and its assets) into a plugins folder, in X-Plane's layout.
//!
//! ```text
//! <plugins folder>/<name>/<platform folder>/<name>.xpl   e.g. mac_x64/ex1_bare_bones.xpl
//! <plugins folder>/<name>/assets/                        if the plugin has assets
//! ```
//!
//! The plugins folder is `Resources/plugins/` for a global install, or `--out-dir` for a bundle
//! (see [`Destination`]).

use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::builder::BuiltPlugin;
use crate::error::{Error, io_error};
use crate::platform::Platform;
use crate::xplane::{SearchPlaces, XPlaneFolder, find_xplane};

/// The name of the assets folder inside the plugin's folder.
pub const ASSETS_FOLDER: &str = "assets";

/// Where plugins are installed: an X-Plane folder, or an output folder for a bundle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Destination {
    /// The X-Plane folder's `Resources/plugins/`.
    XPlane(XPlaneFolder),
    /// An output folder (`--out-dir`), written in the same layout. No X-Plane folder is needed.
    OutDir(PathBuf),
}

impl Destination {
    /// `out_dir` if it's given; otherwise the X-Plane folder found from `xplane` (`--xplane`) and
    /// the other usual places (see [`find_xplane`]).
    ///
    /// Call it before building, so a wrong folder is reported before a long build.
    ///
    /// # Errors
    ///
    /// The errors of [`find_xplane`], when there's no `out_dir`.
    pub fn choose(xplane: Option<PathBuf>, out_dir: Option<PathBuf>) -> Result<Self, Error> {
        match out_dir {
            Some(out_dir) => Ok(Self::OutDir(out_dir)),
            None => find_xplane(&SearchPlaces::from_system(xplane)).map(Self::XPlane),
        }
    }

    /// The plugins folder to install into.
    #[must_use]
    pub fn plugins_dir(&self) -> PathBuf {
        match self {
            Self::XPlane(xplane) => xplane.plugins_dir(),
            Self::OutDir(out_dir) => out_dir.clone(),
        }
    }

    /// What to tell the user once the plugins are installed, if anything.
    #[must_use]
    pub fn after_install_note(&self) -> Option<&'static str> {
        match self {
            Self::XPlane(_) => Some(
                "Restart X-Plane to load it (or reload plugins in a running X-Plane, e.g. with \
                 reload_this_plugin).",
            ),
            Self::OutDir(_) => None,
        }
    }
}

impl fmt::Display for Destination {
    /// One line for the user: which X-Plane folder and why, or the output folder.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::XPlane(XPlaneFolder { path, source }) => {
                write!(f, "X-Plane: {} (from {source})", path.display())
            }
            Self::OutDir(out_dir) => write!(f, "Output folder: {}", out_dir.display()),
        }
    }
}

/// What [`install`] wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installed {
    /// The plugin's name.
    pub name: String,
    /// The installed `.xpl` file.
    pub xpl: PathBuf,
    /// The installed assets folder, if the plugin has one.
    pub assets: Option<PathBuf>,
}

/// Where the plugin's `.xpl` goes: `<plugins_dir>/<name>/<platform folder>/<name>.xpl`.
#[must_use]
pub fn xpl_path(plugins_dir: &Path, name: &str, platform: Platform) -> PathBuf {
    plugins_dir
        .join(name)
        .join(platform.folder())
        .join(format!("{name}.xpl"))
}

/// Installs `plugin` into `plugins_dir`: its library as the `.xpl`, and its assets folder (if it
/// has one) as `<name>/assets/`.
///
/// The `.xpl` is replaced atomically (see [`replace_atomically`]). Asset files are overwritten;
/// files removed from the source folder are left in place.
///
/// # Errors
///
/// [`Error::InUse`] if the old `.xpl` can't be replaced because it's open (Windows, while
/// X-Plane runs), and [`Error::Io`] if a folder can't be created or a file copied.
pub fn install(
    plugin: &BuiltPlugin,
    plugins_dir: &Path,
    platform: Platform,
) -> Result<Installed, Error> {
    let xpl = xpl_path(plugins_dir, &plugin.name, platform);
    replace_atomically(&plugin.library, &xpl)?;

    let assets = match &plugin.assets {
        Some(source) => {
            let destination = plugins_dir.join(&plugin.name).join(ASSETS_FOLDER);
            copy_folder(source, &destination)?;
            Some(destination)
        }
        None => None,
    };
    Ok(Installed {
        name: plugin.name.clone(),
        xpl,
        assets,
    })
}

impl fmt::Display for Installed {
    /// A few lines for the user: where the `.xpl` and the assets went.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Installed {} as:\n  {}", self.name, self.xpl.display())?;
        if let Some(assets) = &self.assets {
            write!(f, "\nCopied its assets to:\n  {}", assets.display())?;
        }
        Ok(())
    }
}

/// Copies `source` to `destination`, replacing any file there in one step.
///
/// The copy is written to a temporary file next to `destination`, then renamed over it. The
/// rename gives `destination` a new inode, so on macOS a running X-Plane that has the old plugin
/// loaded isn't killed for a code-signature mismatch (overwriting the file in place would change
/// the pages it has mapped). On Windows a loaded `.xpl` can't be replaced at all; that's
/// [`Error::InUse`].
///
/// # Errors
///
/// [`Error::Io`] if the folder can't be created or the file can't be copied, and
/// [`Error::InUse`] if the rename is refused. The temporary file is removed on failure.
pub fn replace_atomically(source: &Path, destination: &Path) -> Result<(), Error> {
    let folder = destination.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(folder).map_err(io_error("create the folder", folder))?;

    let temporary = folder.join(temporary_name());
    let copied =
        std::fs::copy(source, &temporary).map_err(io_error("copy the plugin to", &temporary));
    let result = copied.and_then(|_| {
        std::fs::rename(&temporary, destination).map_err(|error| {
            if error.kind() == io::ErrorKind::PermissionDenied {
                Error::InUse(destination.to_path_buf())
            } else {
                io_error("replace", destination)(error)
            }
        })
    });
    if result.is_err() {
        // Best effort: the error being returned matters more than a failed clean-up.
        let _ = std::fs::remove_file(&temporary);
    }
    result
}

/// A file name for [`replace_atomically`]'s temporary copy, unique within this process and
/// hidden on macOS and Linux (leading dot), so X-Plane never tries to load it.
fn temporary_name() -> String {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let number = NEXT.fetch_add(1, Ordering::Relaxed);
    format!(".install-{}-{number}.tmp", std::process::id())
}

/// Copies the folder `source` into `destination`, recursively, creating folders as needed and
/// overwriting files that are already there. Symlinks are followed.
///
/// # Errors
///
/// [`Error::Io`] if a folder can't be read or created, or a file can't be copied.
pub fn copy_folder(source: &Path, destination: &Path) -> Result<(), Error> {
    std::fs::create_dir_all(destination).map_err(io_error("create the folder", destination))?;
    let entries = std::fs::read_dir(source).map_err(io_error("read the folder", source))?;
    for entry in entries {
        let from = entry.map_err(io_error("read the folder", source))?.path();
        let Some(file_name) = from.file_name() else {
            continue;
        };
        let to = destination.join(file_name);
        // `metadata` (not the entry's file type) follows symlinks.
        let metadata = std::fs::metadata(&from).map_err(io_error("read", &from))?;
        if metadata.is_dir() {
            copy_folder(&from, &to)?;
        } else {
            let _bytes = std::fs::copy(&from, &to).map_err(io_error("copy an asset to", &to))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{TempDir, write_file};

    fn read(path: &Path) -> String {
        std::fs::read_to_string(path).unwrap()
    }

    #[test]
    fn xpl_path_uses_the_platform_folder() {
        let plugins = Path::new("/X-Plane 12/Resources/plugins");
        assert_eq!(
            xpl_path(plugins, "ex1_bare_bones", Platform::Mac),
            plugins.join("ex1_bare_bones/mac_x64/ex1_bare_bones.xpl")
        );
        assert_eq!(
            xpl_path(plugins, "p", Platform::Windows),
            plugins.join("p/win_x64/p.xpl")
        );
        assert_eq!(
            xpl_path(plugins, "p", Platform::Linux),
            plugins.join("p/lin_x64/p.xpl")
        );
    }

    #[test]
    fn replace_atomically_replaces_and_leaves_no_temporary_file() {
        let dir = TempDir::new("replace");
        let (source, destination) = (
            dir.path().join("new.dylib"),
            dir.path().join("p/mac_x64/p.xpl"),
        );
        write_file(&source, "new");
        write_file(&destination, "old");

        replace_atomically(&source, &destination).unwrap();

        assert_eq!(read(&destination), "new");
        let names: Vec<_> = std::fs::read_dir(destination.parent().unwrap())
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(names, ["p.xpl"]);
    }

    #[test]
    fn failed_copy_leaves_the_old_plugin_and_no_temporary_file() {
        let dir = TempDir::new("failed-copy");
        let destination = dir.path().join("p.xpl");
        write_file(&destination, "old");

        let result = replace_atomically(&dir.path().join("missing.dylib"), &destination);

        assert!(matches!(result, Err(Error::Io { .. })));
        assert_eq!(read(&destination), "old");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn copy_folder_copies_nested_files_overwrites_and_keeps_extras() {
        let dir = TempDir::new("copy-folder");
        let (source, destination) = (dir.path().join("src"), dir.path().join("dst"));
        write_file(&source.join("giant.obj"), "new object");
        write_file(&source.join("textures/skin.png"), "png");
        write_file(&destination.join("giant.obj"), "old object");
        write_file(&destination.join("removed.wav"), "kept");

        copy_folder(&source, &destination).unwrap();

        assert_eq!(read(&destination.join("giant.obj")), "new object");
        assert_eq!(read(&destination.join("textures/skin.png")), "png");
        assert_eq!(read(&destination.join("removed.wav")), "kept");
    }

    #[test]
    fn install_writes_the_xpl_and_the_assets() {
        let dir = TempDir::new("install");
        let library = dir.path().join("build/libp.dylib");
        let assets = dir.path().join("assets-src");
        write_file(&library, "library");
        write_file(&assets.join("thud.wav"), "wav");
        let plugins = dir.path().join("plugins");
        let plugin = BuiltPlugin {
            name: "p".to_owned(),
            library,
            assets: Some(assets),
        };

        let installed = install(&plugin, &plugins, Platform::Linux).unwrap();

        assert_eq!(installed.xpl, plugins.join("p/lin_x64/p.xpl"));
        assert_eq!(read(&installed.xpl), "library");
        assert_eq!(installed.assets, Some(plugins.join("p/assets")));
        assert_eq!(read(&plugins.join("p/assets/thud.wav")), "wav");
    }
}
