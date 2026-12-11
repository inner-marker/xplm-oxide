//! Helpers shared by the unit tests.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// A fresh, empty folder under the system's temporary folder, deleted when dropped.
///
/// Each one has its own name (process ID, label, counter), so tests running in parallel never
/// share a folder.
pub struct TempDir(PathBuf);

impl TempDir {
    /// Creates the folder. `label` makes its name easy to recognise if a test leaves it behind.
    pub fn new(label: &str) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "xplm-install-test-{}-{label}-{number}",
            std::process::id()
        ));
        // A folder left over from an earlier, crashed run with the same process ID.
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    /// The folder's path.
    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Writes `contents` to `path`, creating its parent folders first.
pub fn write_file(path: &Path, contents: &str) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(path, contents).unwrap();
}

/// Makes `path` look like an X-Plane folder (it has `Resources/plugins/`).
pub fn make_xplane_folder(path: &Path) {
    std::fs::create_dir_all(path.join("Resources").join("plugins")).unwrap();
}
