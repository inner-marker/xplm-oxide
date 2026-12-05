//! This example dmonstrates the file path utilities under the
//! `XPLMUtilities` API, including:

use xplm_oxide::prelude::*;

#[xplm_plugin(
    name = "File Utilities Plugin Example",
    signature = "com.innermarker.xplm-oxide.file_utilities_example",
    description = "An example plugin demonstrating file path utilities in xplm-oxide.",
    new = FileUtilitiesPlugin::new,
)]
struct FileUtilitiesPlugin;

impl FileUtilitiesPlugin {
    pub fn new() -> Self {
        Self
    }
}

impl Plugin for FileUtilitiesPlugin {
    fn plugin_start(&mut self) {
        // get system date and time, formatted as a string
        let datetime = jiff::ZonedDateTime::now().strftime("%Y-%m-%d %H:%M:%S");
        log_to!(
            LogDestination::Both,
            format!("[ex6_file_utilities] starting system time: {}\n", datetime)
        );

        log_to!(
            LogDestination::Both,
            "[ex6_file_utilities] File Utilities Plugin started.\n"
        );
        let utils = FilePathUtilities::new();

        // XPLMGetSystemPath
        let sys_path = utils.get_system_path();
        log_to!(
            LogDestination::Both,
            format!("get_system_path() -> {}\n", sys_path)
        );

        // XPLMGetPrefsPath
        let prefs_path = utils.get_prefs_path();
        log_to!(
            LogDestination::Both,
            format!("get_prefs_path() -> {}\n", prefs_path)
        );

        // XPLMGetDirectorySeparator
        let sep = utils.get_directory_separator();
        log_to!(
            LogDestination::Both,
            format!("get_directory_separator() -> '{}'\n", sep)
        );

        // Build the paths below from the system path, so they work on any machine. The system
        // path ends with a separator. `#[xplm_plugin]` enables native paths, so these are
        // native paths (POSIX on macOS), not old-style `Disk:Folder:` ones.

        // XPLMExtractFileAndPath
        let full_path = format!("{sys_path}Log.txt");
        let (path, file) = utils.extract_file_and_path(&full_path);
        log_to!(
            LogDestination::Both,
            format!(
                "extract_file_and_path('{}') -> ('{}', '{}')\n",
                full_path, path, file
            )
        );

        // XPLMGetDirectoryContents
        let dir_path = format!("{sys_path}Resources{sep}plugins");
        match utils.get_directory_contents(&dir_path) {
            Ok(contents) => {
                log_to!(
                    LogDestination::Both,
                    format!("get_directory_contents('{}') -> {:?}\n", dir_path, contents)
                );
            }
            Err(err) => {
                log_to!(
                    LogDestination::Both,
                    format!("get_directory_contents('{}') failed: {}\n", dir_path, err)
                );
            }
        }
    }

    fn plugin_stop(&mut self) {}
    fn plugin_enable(&mut self) {}
    fn plugin_disable(&mut self) {}
    fn plugin_receive_message(&mut self, _msg: xplm_oxide::PluginMessage) {}
}
