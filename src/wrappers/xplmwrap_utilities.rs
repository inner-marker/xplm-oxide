//! This module provides wrappers around some of the functionality in
//! `XPLMUtilities`.
//!
//! Specifically, this module provides functionality for:
//! - [x] Commands
//! - [x] File Path Utilities
//!   - [x] `XPLMDataFileType` (Enum)
//!   - [x] `XPLMGetSystemPath` (Function/Method)
//!   - [x] `XPLMGetPrefsPath` (Function/Method)
//!   - [x] `XPLMGetDirectorySeparator` (Function/Method)
//!   - [x] `XPLMExtractFileAndPath` (Function/Method)
//!   - [x] `XPLMGetDirectoryContents` (Function/Method)
//!   - [x] `XPLMLoadDataFile` (Function/Method)
//!   - [x] `XPLMSaveDataFile` (Function/Method)
//! - [ ] X-Plane Misc Utilities
//!   - [x] `XPLMHostApplicationID`
//!   - [x] `XPLMLanguageCode`
//!   - [x] `XPLMError_f`
//!   - `XPLMInitialized` (deprecated function, not implemented)
//!   - [x] `XPLMGetVersions`
//!   - [x] `XPLMGetLanguage`
//!   - [x] `XPLMProLicenseStatus`, `XPLMGetProLicenseStatus` (XPLM 4.4)
//!   - [ ] `XPLMFindSymbol`
//!   - [x] `XPLMSetErrorCallback`
//!   - [x] `XPLMDebugString`
//!   - [x] `XPLMSpeakString`
//!   - [ ] `XPLMGetVirtualKeyDescription`
//!   - [x] `XPLMReloadScenery`

use core::ffi::{CStr, c_char, c_void};
use core::ptr::NonNull;
use std::cell::RefCell;
use std::ffi::{CString, NulError};
use std::sync::{Arc, Mutex, OnceLock};

use xplm_oxide_sys::xplm_utilities as xplmutilities;

use crate::utils::{c_buf_to_string, len_to_c_int};
use crate::{LogDestination, log_to};

// ==================================
// Functionality for XPLMGetSystemPath
// ==================================

/// Enum for type of data file
///
/// These enums define types of data files you can load or unload using the SDK.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataFileType {
    /// A situation (.sit) file, which starts off a flight in a given configuration.
    Situation,
    /// A replay (situation movie) file, which replays a past flight.
    ///
    /// X-Plane 12 saves these as `.rep` files; the SDK header still calls them `.smo`.
    ReplayMovie,
}

impl DataFileType {
    /// Convert to the raw C int value expected by X-Plane.
    #[allow(dead_code)]
    fn as_c_int(self) -> i32 {
        match self {
            Self::Situation => 1,
            Self::ReplayMovie => 2,
        }
    }

    /// Convert from the raw C int value returned by X-Plane.
    #[allow(dead_code)]
    fn from_c_int(raw: i32) -> Option<Self> {
        match raw {
            1 => Some(Self::Situation),
            2 => Some(Self::ReplayMovie),
            _ => None,
        }
    }
}

/// Enum for specifying the action to take when loading a data file.
///
/// Note that for file paths, the path is relative to the X-Plane root directory. Normally, replays are stored in `output/replays/[file name].rep`, and situation files are stored
/// in `output/situations/[file name].sit`.
///
/// # Variants
/// - `LoadSituation(&str)`: Load a situation file (.sit) at the specified path.
/// - `LoadReplayMovie(&str)`: Load a replay movie file (.rep) at the specified path.
/// - `ClearReplayMovie`: Clear the currently loaded replay movie.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataFileAction<'a> {
    /// Load a situation at the path specified in the `&str` argument.
    LoadSituation(&'a str),
    /// Load a replay movie at the path specified in the `&str` argument.
    LoadReplayMovie(&'a str),
    /// Clear the currently loaded replay movie.
    ClearReplayMovie,
}

/// Load a Data File
///
/// There are three possible actions for this function:
///
/// - Load a situation file (.sit) by providing a path to the file.
/// - Load a replay movie file (.rep) by providing a path to the file.
/// - Clear the currently loaded replay movie by providing the `ClearReplayMovie` action.
///
/// You must use the `DataFileAction` enum to specify the action you want to take. The function will return a `Result<(), NulError>` indicating success or failure.
/// If the path contains an interior NUL byte, it will return an error.
///
/// # Arguments
/// - `action`: a `DataFileAction` enum specifying the action to take.
///
/// # Returns
/// - `Ok(())` if the action was successful.
/// - `Err(NulError)` if the path contains an interior NUL byte.
///
/// # Example
///
/// ```ignore
/// let path = "Output/replays/Cessna Skyhawk (G1000) Replay.rep";
/// if let Err(err) = load_data_file(DataFileAction::LoadReplayMovie(path)) {
///     log!("could not load the replay: {err}\n");
/// }
///
/// // ... later, when the replay is no longer wanted:
/// if let Err(err) = load_data_file(DataFileAction::ClearReplayMovie) {
///     log!("could not clear the replay: {err}\n");
/// }
/// ```
///
/// # Errors
///
/// Returns a [`NulError`] if the path contains a NUL byte.
///
/// X-Plane's own result is not checked yet, so a file that fails to load is not reported as an error.
///
/// Loading a situation or a replay changes the flight, so don't do it from a flight loop in the
/// after-flight-model phase (the SDK says so); a menu or command handler is fine.
pub fn load_data_file(action: DataFileAction) -> Result<(), NulError> {
    match action {
        DataFileAction::LoadSituation(path) => {
            let file_type = DataFileType::Situation;
            let c_path = CString::new(path)?;
            // SAFETY: `c_path` is NUL-terminated and outlives the call.
            let _ =
                unsafe { xplmutilities::XPLMLoadDataFile(file_type.as_c_int(), c_path.as_ptr()) };
            // TODO: figure out what the int returned by XPLMLoadDataFile means, and return an appropriate Result
            Ok(())
        }
        DataFileAction::LoadReplayMovie(path) => {
            let file_type = DataFileType::ReplayMovie;
            let c_path = CString::new(path)?;
            // SAFETY: `c_path` is NUL-terminated and outlives the call.
            let _ =
                unsafe { xplmutilities::XPLMLoadDataFile(file_type.as_c_int(), c_path.as_ptr()) };
            // TODO: figure out what the int returned by XPLMLoadDataFile means, and return an appropriate Result
            Ok(())
        }
        DataFileAction::ClearReplayMovie => {
            let file_type = DataFileType::ReplayMovie;
            // SAFETY: a null path is how the header says to clear a replay (valid only with the
            // replay type, which this is).
            let _ =
                unsafe { xplmutilities::XPLMLoadDataFile(file_type.as_c_int(), std::ptr::null()) };
            // TODO: figure out what the int returned by XPLMLoadDataFile means, and return an appropriate Result
            Ok(())
        }
    }
}

/// Save a Data File
///
/// Saves either a situation (.sit) or replay movie (.rep) file to the specified path. The path is relative to the X-Plane root directory. Normally,
/// replays are stored in `output/replays/[file name].rep`, and situation files are stored in `output/situations/[file name].sit`.
///
/// # Arguments
/// - `file_type`: a `DataFileType` enum specifying the type of file to save.
/// - `path`: a string slice specifying the path to save the file to.
///
/// # Returns
/// - `Ok(())` if the file was saved successfully.
/// - `Err(NulError)` if the path contains an interior `NUL` byte.
///
/// # Example
/// ```ignore
/// let path = "Output/replays/Cessna Skyhawk (G1000) Replay.rep";
/// if let Err(err) = save_data_file(DataFileType::ReplayMovie, path) {
///     log!("could not save the replay: {err}\n");
/// }
/// ```
///
/// # Errors
///
/// Returns a [`NulError`] if `path` contains a NUL byte.
pub fn save_data_file(file_type: DataFileType, path: &str) -> Result<(), NulError> {
    let c_path = CString::new(path)?;
    // SAFETY: `c_path` is NUL-terminated and outlives the call.
    let _ = unsafe { xplmutilities::XPLMSaveDataFile(file_type.as_c_int(), c_path.as_ptr()) };
    Ok(())
}

/// Struct with methods for the various XPLM file path utilities.
///
/// TODO: no need for this to be a struct; could be implemented as standalone functions instead.
pub struct FilePathUtilities;

/// Errors returned by file path utility wrappers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilePathUtilitiesError {
    /// The path contains a NUL byte, so it can't be passed to X-Plane.
    PathContainsNul,
    /// The directory has more entries than fit in the name buffer.
    BufferTruncated {
        /// How many entries the directory has.
        total_files: i32,
        /// How many were returned.
        returned_files: i32,
    },
    /// `XPLMGetDirectoryContents` returned an undocumented result code.
    UnexpectedReturnValue(i32),
    /// The names X-Plane returned aren't NUL-terminated.
    MalformedDirectoryBuffer,
    /// An entry's name isn't valid UTF-8.
    InvalidUtf8Entry,
}

impl core::fmt::Display for FilePathUtilitiesError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::PathContainsNul => f.write_str("path contains an interior NUL byte"),
            Self::BufferTruncated {
                total_files,
                returned_files,
            } => write!(
                f,
                "directory listing truncated (returned {returned_files} of {total_files})"
            ),
            Self::UnexpectedReturnValue(value) => {
                write!(
                    f,
                    "unexpected return value from XPLMGetDirectoryContents: {value}"
                )
            }
            Self::MalformedDirectoryBuffer => f.write_str("directory listing buffer is malformed"),
            Self::InvalidUtf8Entry => f.write_str("directory entry contained invalid UTF-8"),
        }
    }
}

impl std::error::Error for FilePathUtilitiesError {}

impl FilePathUtilities {
    /// Create a new instance of the `FilePathUtilities` struct.
    #[must_use]
    pub fn new() -> Self {
        Self
    }

    /// Get the X-Plane system path as a Rust `String`
    ///
    /// This function returns an empty String if the value for the field is None.
    ///
    /// From the X-Plane SDK:
    /// > This function returns the full path to the X-System folder.
    /// > Note that this is a directory path, so it ends in a trailing : or / .
    #[must_use]
    pub fn get_system_path(&self) -> String {
        // Create an empty raw buffer for XPLM to fill in
        let mut raw: [c_char; 1024] = [0; 1024];

        // XPLM fills the raw buffer that we passed to it as a pointer
        // SAFETY: `raw` holds 1024 bytes, more than the 512 the header says X-Plane writes.
        unsafe {
            xplmutilities::XPLMGetSystemPath(raw.as_mut_ptr());
        }

        // The buffer is NUL-padded after the path; read up to the first NUL.
        c_buf_to_string(&raw)
    }

    /// Get the X-Plane preferences path as a Rust `String`
    ///
    /// Wrapper around `XPLMGetPrefsPath`
    #[must_use]
    pub fn get_prefs_path(&self) -> String {
        // Create an empty raw buffer for XPLM to fill in
        let mut raw: [c_char; 1024] = [0; 1024];

        // XPLM fills the raw buffer that we passed to it as a pointer
        // SAFETY: `raw` holds 1024 bytes, more than the 512 the header says X-Plane writes.
        unsafe {
            xplmutilities::XPLMGetPrefsPath(raw.as_mut_ptr());
        }

        // The buffer is NUL-padded after the path; read up to the first NUL.
        c_buf_to_string(&raw)
    }

    /// `path` relative to the X-Plane folder, the form `load_object` and `IconSheet::new` need.
    /// `None` if `path` isn't inside the X-Plane folder (or isn't valid UTF-8).
    ///
    /// The parts are joined with `/` on every platform, the form X-Plane's own relative paths
    /// use (e.g. `Resources/plugins/demo/assets/giant.obj`).
    ///
    /// It needs native paths (`XPLM_USE_NATIVE_PATHS`, which `#[xplm_plugin]` turns on): with
    /// them off, the X-Plane folder is an old-style `Macintosh HD:…` path on macOS, which a
    /// [`Path`](std::path::Path) can't match, so the result is `None`.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use xplm_oxide::prelude::*;
    ///
    /// // An object installed in the plugin's `assets/` folder, wherever the plugin is.
    /// let giant = plugin_folder()
    ///     .map(|folder| folder.join("assets").join("giant.obj"))
    ///     .and_then(|path| FilePathUtilities::new().xplane_relative_path(&path));
    /// ```
    #[must_use]
    pub fn xplane_relative_path(&self, path: &std::path::Path) -> Option<String> {
        relative_to(path, std::path::Path::new(&self.get_system_path()))
    }

    /// Get the directory separator used by the current platform as a Rust `String`
    ///
    /// X-Plane returns a C string with one character followed by a null terminator. This implementation removes
    /// the null terminator and returns the separator as a 1-character-long Rust String.
    #[must_use]
    pub fn get_directory_separator(&self) -> String {
        // XPLM returns a raw pointer to a static, NUL-terminated C string
        // SAFETY: takes no arguments; returns a static string (checked for null below).
        let raw: *const c_char = unsafe { xplmutilities::XPLMGetDirectorySeparator() };

        if raw.is_null() {
            return String::new();
        }

        // SAFETY: not null, so the static one-character, NUL-terminated string the header
        // describes.
        unsafe { CStr::from_ptr(raw) }
            .to_string_lossy()
            .into_owned()
    }

    /// Extract the file name and directory from a full path.
    ///
    /// Wrapper around `XPLMExtractFileAndPath`
    ///
    /// Given a full path to a file, this routine separates the path from
    /// the file. If the path is a partial directory (e.g. ends in : or / )
    /// the trailing directory separator is removed. This routine works
    /// in-place; a pointer to the file part of the buffer is returned; the
    /// original buffer still starts with the path and is null terminated
    /// with no trailing separator.
    ///
    /// # Returns
    /// - `(path, file)` tuple, where `path` is the directory path (without trailing separator) and `file` is the file name.
    #[must_use]
    pub fn extract_file_and_path(&self, full_path: &str) -> (String, String) {
        // Return empty strings if the input contains an interior NUL byte.
        let Ok(c_full_path) = CString::new(full_path) else {
            return (String::new(), String::new());
        };

        // Create a mutable buffer for XPLM to modify in-place
        let mut buffer = c_full_path.into_bytes_with_nul();
        buffer.resize(1024, 0); // Ensure buffer is large enough for XPLM to write into

        // Call the XPLM function with the raw pointer to our buffer
        // SAFETY: `buffer` is a NUL-terminated copy of the path, padded to 1024 bytes, which
        // X-Plane changes in place (only shortening it) and which outlives the call.
        let file_ptr =
            unsafe { xplmutilities::XPLMExtractFileAndPath(buffer.as_mut_ptr().cast::<i8>()) };

        if file_ptr.is_null() {
            return (String::new(), String::new()); // Return empty strings if XPLM returns null
        }

        // XPLM terminated the path in place (where the separator was); read up to that NUL.
        let path_string = CStr::from_bytes_until_nul(&buffer)
            .map(|c_path| c_path.to_string_lossy().into_owned())
            .unwrap_or_default();

        // Convert the file pointer to a Rust String for the file name
        // SAFETY: not null, so a pointer into `buffer` (still alive) at the file part, which ends
        // at the path's original NUL.
        let c_file = unsafe { CStr::from_ptr(file_ptr) };
        let file_string = match c_file.to_str() {
            Ok(s) => s.to_owned(),
            Err(_) => String::new(), // Return empty string if conversion fails
        };

        (path_string, file_string)
    }

    /// Get directory contents
    ///
    /// Wrapper for `XPLMGetDirectoryContents`
    ///
    /// Given a path, this routine returns a list of the files and directories in that path.
    ///
    /// # Errors
    ///
    /// - [`FilePathUtilitiesError::PathContainsNul`] if `path` contains a NUL byte.
    /// - [`FilePathUtilitiesError::BufferTruncated`] if the directory has more entries than fit in the 16 KB name buffer.
    /// - [`FilePathUtilitiesError::UnexpectedReturnValue`] if X-Plane returns an undocumented result code.
    /// - [`FilePathUtilitiesError::MalformedDirectoryBuffer`] if the names X-Plane returns are not NUL-terminated.
    /// - [`FilePathUtilitiesError::InvalidUtf8Entry`] if a name is not valid UTF-8.
    pub fn get_directory_contents(
        &self,
        path: &str,
    ) -> Result<Vec<String>, FilePathUtilitiesError> {
        // 16 KB buffer for file names, as recommended by XPLMGetDirectoryContents documentation
        const FILE_NAME_BUFFER_SIZE: usize = 16 * 1024;

        // convert file path to CString
        let c_path = to_cstring(path).map_err(|_| FilePathUtilitiesError::PathContainsNul)?;

        // Buffers for XPLM to write into
        let mut file_names = vec![0_i8; FILE_NAME_BUFFER_SIZE];
        let mut total_files: i32 = 0;
        let mut returned_files: i32 = 0;

        // We do not request index pointers in this API, so outIndices is null and inIndexCount is zero.
        // SAFETY: `c_path` is NUL-terminated; `file_names` is writable for the length passed; no
        // indices are asked for (null, count 0); both counts point to live locals. All outlive the
        // call.
        let result_int = unsafe {
            xplmutilities::XPLMGetDirectoryContents(
                c_path.as_ptr(),
                0,
                file_names.as_mut_ptr(),
                len_to_c_int(file_names.len()),
                core::ptr::null_mut(),
                0,
                &raw mut total_files,
                &raw mut returned_files,
            )
        };

        match result_int {
            1 => log_to!(
                LogDestination::Both,
                "Successfully retrieved directory contents for path: {} (returned {} entries)",
                path,
                returned_files
            ),
            0 => {
                log_to!(
                    LogDestination::Both,
                    "Directory contents truncated for path: {} (returned {} of {} entries)",
                    path,
                    returned_files,
                    total_files
                );
                return Err(FilePathUtilitiesError::BufferTruncated {
                    total_files,
                    returned_files,
                });
            }
            _ => {
                log_to!(
                    LogDestination::Both,
                    "Unexpected return value from XPLMGetDirectoryContents: {}",
                    result_int
                );
                return Err(FilePathUtilitiesError::UnexpectedReturnValue(result_int));
            }
        }

        // handle a probably impossible case and return an empty vec
        if returned_files <= 0 {
            return Ok(Vec::new());
        }

        // XPLM returns a buffer of null-terminated C strings, one after another.
        // We need to parse this buffer to extract the individual file names.
        // SAFETY: the whole of `file_names`, alive and initialised; `c_char` and `u8` have the same
        // size and alignment.
        let names_bytes = unsafe {
            std::slice::from_raw_parts(file_names.as_ptr().cast::<u8>(), file_names.len())
        };

        // `returned_files` is positive here (checked above).
        let count = usize::try_from(returned_files).unwrap_or(0);
        let mut result = Vec::with_capacity(count);

        // Walk the buffer by shrinking a slice past each NUL, rather than tracking an index,
        // so there is no arithmetic or indexing that could panic.
        let mut remaining = names_bytes;

        for _ in 0..count {
            // No NUL left (including an empty `remaining`) means the buffer is malformed.
            let nul_pos = remaining
                .iter()
                .position(|&byte| byte == 0)
                .ok_or(FilePathUtilitiesError::MalformedDirectoryBuffer)?;

            // `rest` starts with the NUL that terminated `name`.
            let (name, rest) = remaining.split_at(nul_pos);
            if name.is_empty() {
                break;
            }

            let name =
                std::str::from_utf8(name).map_err(|_| FilePathUtilitiesError::InvalidUtf8Entry)?;
            result.push(name.to_owned());

            // Skip the NUL. `get` returns `None` rather than panicking at the end of the buffer.
            remaining = rest.get(1..).unwrap_or_default();
        }

        Ok(result)
    }
}

impl Default for FilePathUtilities {
    fn default() -> Self {
        Self::new()
    }
}

// ==================================
// Functionality for Commands
// ==================================

type CommandCallback = dyn FnMut(CommandPhase) -> CommandHandlerResult + 'static;
type CommandCallbackBox = Box<CommandCallback>;
/// The callback state X-Plane gets as the refcon. The `RefCell` refuses a second, re-entrant call
/// (the handler running its own command), and tells `Drop` whether the handler is running.
type CommandCallbackState = RefCell<CommandCallbackBox>;

/// The execution phase for a command callback.
///
/// # Explanation of the Phases
/// - `Begin`: The command has just been initiated (e.g. button down).
/// - `Continue`: The command is being held (e.g. button held down).
/// - `End`: The command has just been ended (e.g. button up).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandPhase {
    /// The command has just been initiated (e.g. button was just pushed).
    Begin,
    /// The command is being held (e.g. button is being held down).
    Continue,
    /// The command has just been ended (e.g. button was just released).
    End,
}

impl CommandPhase {
    /// Convert from the raw `XPLMCommandPhase` value.
    fn from_raw(raw: xplmutilities::XPLMCommandPhase) -> Self {
        match raw.cast_unsigned() {
            x if x == xplmutilities::xplm_CommandBegin => Self::Begin,
            x if x == xplmutilities::xplm_CommandContinue => Self::Continue,
            x if x == xplmutilities::xplm_CommandEnd => Self::End,
            _ => Self::End, // Default to End for unrecognized values
        }
    }
}

/// What to do after this callback executes.
///
/// # Values
/// - `Continue`: Allow remaining handlers and X-Plane to process the command.
/// - `Consume`: Stop command processing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandHandlerResult {
    /// Allow remaining handlers and X-Plane to process the command.
    Continue,
    /// Stop command processing.
    Consume,
}

impl CommandHandlerResult {
    /// Convert to the raw C int value expected by X-Plane.
    fn as_c_int(self) -> i32 {
        match self {
            Self::Continue => 1,
            Self::Consume => 0,
        }
    }
}

/// Error returned when command lookup fails.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommandFindError {
    /// The name contains a NUL byte, so it can't be passed to X-Plane.
    NameContainsNul,
    /// No command has this name.
    NotFound {
        /// The name looked up.
        name: String,
    },
}

impl core::fmt::Display for CommandFindError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::NameContainsNul => f.write_str("command name contains an interior NUL byte"),
            Self::NotFound { name } => write!(f, "command not found: {name}"),
        }
    }
}

impl std::error::Error for CommandFindError {}

/// Error returned when command creation fails.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandCreateError {
    /// The name contains a NUL byte, so it can't be passed to X-Plane.
    NameContainsNul,
    /// The description contains a NUL byte, so it can't be passed to X-Plane.
    DescriptionContainsNul,
    /// X-Plane didn't create the command.
    CreateFailed,
}

impl core::fmt::Display for CommandCreateError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::NameContainsNul => f.write_str("command name contains an interior NUL byte"),
            Self::DescriptionContainsNul => {
                f.write_str("command description contains an interior NUL byte")
            }
            Self::CreateFailed => f.write_str("XPLMCreateCommand returned null"),
        }
    }
}

impl std::error::Error for CommandCreateError {}

/// An X-Plane command handle.
#[derive(Debug, Clone)]
pub struct Command {
    /// Path-like name used for creation or lookup (e.g. "`sim/operation/pause_toggle`").
    name: String,
    /// The raw X-Plane command ref.
    command_ref: xplmutilities::XPLMCommandRef,
}

impl Command {
    /// Find an existing command by name.
    ///
    /// # Errors
    /// - `CommandFindError::NameContainsNul`: The command name contains an interior NUL byte.
    /// - `CommandFindError::NotFound`: The command was not found in X-Plane.
    pub fn find(name: &str) -> Result<Self, CommandFindError> {
        let c_name = to_cstring(name).map_err(|_| CommandFindError::NameContainsNul)?;
        // SAFETY: `c_name` is NUL-terminated and outlives the call.
        let command_ref = unsafe { xplmutilities::XPLMFindCommand(c_name.as_ptr()) };
        if command_ref.is_null() {
            return Err(CommandFindError::NotFound {
                name: name.to_owned(),
            });
        }

        Ok(Self {
            name: name.to_owned(),
            command_ref,
        })
    }

    /// Create (or retrieve) a command by name with a UI-facing description.
    ///
    /// # Errors
    /// - `CommandCreateError::NameContainsNul`: The command name contains an interior NUL byte.
    /// - `CommandCreateError::DescriptionContainsNul`: The command description contains an interior NUL byte.
    /// - `CommandCreateError::CreateFailed`: The underlying `XPLMCreateCommand` call returned null, indicating failure.
    pub fn create(name: &str, description: &str) -> Result<Self, CommandCreateError> {
        let c_name = to_cstring(name).map_err(|_| CommandCreateError::NameContainsNul)?;
        let c_description =
            to_cstring(description).map_err(|_| CommandCreateError::DescriptionContainsNul)?;

        // SAFETY: both strings are NUL-terminated and outlive the call.
        let command_ref =
            unsafe { xplmutilities::XPLMCreateCommand(c_name.as_ptr(), c_description.as_ptr()) };
        if command_ref.is_null() {
            return Err(CommandCreateError::CreateFailed);
        }

        Ok(Self {
            name: name.to_owned(),
            command_ref,
        })
    }

    /// Command name used for creation or lookup.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The raw X-Plane command ref.
    #[must_use]
    pub fn command_ref_ptr(&self) -> xplmutilities::XPLMCommandRef {
        self.command_ref
    }

    /// Start executing this command (button down).
    pub fn begin(&self) {
        // SAFETY: `command_ref` came from X-Plane (find or create), and commands are never
        // destroyed.
        unsafe { xplmutilities::XPLMCommandBegin(self.command_ref) }
    }

    /// Run this command momentarily: it begins and ends straight away.
    ///
    /// The SDK calls it the same as [`begin`](Self::begin) then [`end`](Self::end) back to back.
    /// Handlers are called three times, before this returns: [`CommandPhase::Begin`], one
    /// [`CommandPhase::Continue`], then [`CommandPhase::End`] (seen in X-Plane 12.4.4).
    pub fn once(&self) {
        // SAFETY: `command_ref` came from X-Plane (find or create), and commands are never
        // destroyed.
        unsafe { xplmutilities::XPLMCommandOnce(self.command_ref) }
    }

    /// End execution of this command (button up).
    pub fn end(&self) {
        // SAFETY: `command_ref` came from X-Plane (find or create), and commands are never
        // destroyed.
        unsafe { xplmutilities::XPLMCommandEnd(self.command_ref) }
    }

    /// Register a command callback handler.
    ///
    /// Keep the returned handle alive for as long as you want the callback active.
    ///
    /// If the handler runs its own command (e.g. with [`Command::once`]), X-Plane calls it again
    /// while it's running. Those inner calls don't reach the closure: they're logged and the
    /// command is passed on (`Continue`).
    pub fn register_handler<F>(&self, before_xplane: bool, callback: F) -> CommandHandler
    where
        F: FnMut(CommandPhase) -> CommandHandlerResult + 'static,
    {
        let callback_box: CommandCallbackBox = Box::new(callback);
        let callback = NonNull::from(Box::leak(Box::new(RefCell::new(callback_box))));

        // SAFETY: `command_ref` came from X-Plane (`XPLMFindCommand` or `XPLMCreateCommand`), and
        // commands are never destroyed. The refcon stays valid until `CommandHandler::drop` has
        // unregistered the handler.
        unsafe {
            xplmutilities::XPLMRegisterCommandHandler(
                self.command_ref,
                Some(command_handler_trampoline),
                before_xplane.into(),
                callback.as_ptr().cast::<c_void>(),
            );
        }

        CommandHandler {
            command_ref: self.command_ref,
            before_xplane,
            callback,
        }
    }

    /// Register a callback using a named function.
    pub fn register_handler_fn(
        &self,
        before_xplane: bool,
        handler: fn(CommandPhase) -> CommandHandlerResult,
    ) -> CommandHandler {
        self.register_handler(before_xplane, handler)
    }

    /// Register a callback that has access to plugin state.
    ///
    /// Prefer this in plugin-owned command handlers that need mutable plugin data. `T` is the
    /// plugin struct (marked `#[xplm_plugin]`), e.g. `register_plugin_handler::<MyPlugin>(…)`.
    /// The plugin is borrowed for the duration of each callback invocation.
    ///
    /// If no plugin is loaded, the command is passed on (`Continue`). If the plugin is already in
    /// use further up the call stack (a re-entrant call, e.g. plugin code ran
    /// [`Command::once`] on this command), that's logged and the command is passed on.
    pub fn register_plugin_handler<T: crate::plugin::PluginState>(
        &self,
        before_xplane: bool,
        handler: fn(&mut T, CommandPhase) -> CommandHandlerResult,
    ) -> CommandHandler {
        self.register_handler(before_xplane, move |phase| {
            match T::with_state(|plugin| handler(plugin, phase)) {
                Ok(result) => result,
                Err(err) => {
                    if err == crate::plugin::StateError::Busy {
                        crate::plugin::log_state_error("command handler", err);
                    }
                    CommandHandlerResult::Continue
                }
            }
        })
    }
}

/// Registered command callback handle.
///
/// Dropping this handle unregisters the callback and frees callback state. Dropping it from
/// inside its own callback is safe: the handler is unregistered, but the closure (and whatever it
/// captured) is leaked, with a line in the log.
#[derive(Debug)]
pub struct CommandHandler {
    /// The raw X-Plane command ref this handler is registered to.
    command_ref: xplmutilities::XPLMCommandRef,
    /// Whether this callback should be called before or after X-Plane's internal handlers for the same command.
    before_xplane: bool,
    /// The boxed callback, passed to X-Plane as the refcon. Freed (or leaked) in `Drop`.
    callback: NonNull<CommandCallbackState>,
}

impl Drop for CommandHandler {
    /// Unregister the command handler and free callback state when this handle is dropped.
    fn drop(&mut self) {
        // SAFETY: the same command, callback, order and refcon as the registration, which the
        // header requires; commands are never destroyed.
        unsafe {
            xplmutilities::XPLMUnregisterCommandHandler(
                self.command_ref,
                Some(command_handler_trampoline),
                self.before_xplane.into(),
                self.callback.as_ptr().cast::<c_void>(),
            );
        }
        // SAFETY: `callback` is the box leaked in `register_handler`, freed only here, and
        // X-Plane no longer calls the unregistered handler. If the handler is running (dropped
        // from inside it), it's leaked instead.
        let _ = unsafe { crate::utils::free_callback_state(self.callback, "CommandHandler") };
    }
}

unsafe extern "C" fn command_handler_trampoline(
    _in_command: xplmutilities::XPLMCommandRef,
    in_phase: xplmutilities::XPLMCommandPhase,
    in_refcon: *mut c_void,
) -> i32 {
    let pass_on = CommandHandlerResult::Continue.as_c_int();
    // SAFETY: the refcon is the `RefCell` from `Command::register_handler`, which lives until the
    // handle's `Drop` has unregistered the handler (or forever, if leaked).
    let Some(cell) = (unsafe { in_refcon.cast::<CommandCallbackState>().as_ref() }) else {
        return pass_on;
    };
    // Borrowed already: the handler ran its own command, and X-Plane called it again from inside.
    // A second `&mut` to the closure would be undefined behaviour, so pass this call on.
    let Ok(mut callback) = cell.try_borrow_mut() else {
        crate::utils::log(
            "[xplm-oxide] command handler called while it's already running (it ran its own \
             command); passed on\n",
        );
        return pass_on;
    };
    // A panic must never unwind into X-Plane. It is caught and logged, and the command is passed on
    // to the other handlers, as if the handler returned `Continue`.
    crate::utils::catch_panic("command handler", pass_on, || {
        callback(CommandPhase::from_raw(in_phase)).as_c_int()
    })
}

/// Convert a Rust `&str` to a `CString`
///
/// # Errors
/// Err(NulError): the string contains an interior NUL byte.
fn to_cstring(input: &str) -> Result<CString, NulError> {
    CString::new(input)
}

// --------------------------------
// Error Callbacks
// --------------------------------
type ErrorCallback = dyn FnMut(String) + Send + 'static;
type ErrorCallbackBox = Box<ErrorCallback>;
type ErrorCallbackHandle = Arc<Mutex<ErrorCallbackBox>>;

static ERROR_CALLBACK_STATE: OnceLock<Mutex<Option<ErrorCallbackHandle>>> = OnceLock::new();

fn error_callback_state() -> &'static Mutex<Option<ErrorCallbackHandle>> {
    ERROR_CALLBACK_STATE.get_or_init(|| Mutex::new(None))
}

/// Register a error callback that receives an owned `String` message.
///
/// The callback is stored globally because the XPLM API does not provide a
/// user-data pointer for this registration point. Registering a new callback
/// replaces any previously registered callback.
///
/// Use [`clear_error_callback`] to remove the callback.
pub fn set_error_callback<F>(callback: F)
where
    F: FnMut(String) + Send + 'static,
{
    let callback_handle: ErrorCallbackHandle = Arc::new(Mutex::new(Box::new(callback)));
    let state = error_callback_state().lock();
    if let Ok(mut state) = state {
        *state = Some(callback_handle);
    }

    // SAFETY: the trampoline is a valid `extern "C"` function for the whole plugin lifetime.
    unsafe {
        xplmutilities::XPLMSetErrorCallback(Some(error_callback_trampoline));
    }
}

/// Remove the active error callback, if one has been installed.
pub fn clear_error_callback() {
    // SAFETY: `None` (null) unregisters the callback, as the header allows.
    unsafe {
        xplmutilities::XPLMSetErrorCallback(None);
    }
}

unsafe extern "C" fn error_callback_trampoline(message: *const i8) {
    if message.is_null() {
        return;
    }

    // SAFETY: not null (checked above); X-Plane passes a NUL-terminated message valid during this
    // call, and it's copied before returning.
    let message = unsafe { CStr::from_ptr(message) }
        .to_string_lossy()
        .into_owned();

    let callback = {
        let state = error_callback_state().lock();
        state.ok().and_then(|s| s.as_ref().cloned())
    };

    if let Some(callback_handle) = callback
        && let Ok(mut callback) = callback_handle.lock()
    {
        // A panic must never unwind into X-Plane; it is caught and logged.
        crate::utils::catch_panic("error", (), || callback.as_mut()(message));
    }
}

// --------------------------------
// Other Utilities
// --------------------------------

/// Enum for the host application ID.
///
/// This enum represents the host application that is running the plugin.
/// Currently, it can be either `Unknown` or `XPlane`.
///
/// # Deprecated Values
/// These values are not implemented as they are deprecated in the X-Plane SDK.
/// - `xplm_Host_PlaneMaker`
/// - `xplm_Host_WorldMaker`
/// - `xplm_Host_Briefer`
/// - `xplm_Host_PartMaker`
/// - `xplm_Host_YoungsMod`
/// - `xplm_Host_XAuto`
/// - `xplm_Host_Xavion`
/// - `xplm_Host_Control_Pad`
/// - `xplm_Host_PFD_Map`
/// - `xplm_Host_RADAR`
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostApplicationID {
    /// Unknown host application.
    Unknown,
    /// X-Plane host application.
    XPlane,
}

impl HostApplicationID {
    /// Convert from the raw C int value returned by X-Plane.
    ///
    /// Returns `None` for negative or unrecognized values (including the deprecated hosts).
    #[must_use]
    pub fn from_c_int(raw: i32) -> Option<Self> {
        match u32::try_from(raw).ok()? {
            xplmutilities::xplm_Host_Unknown => Some(Self::Unknown),
            xplmutilities::xplm_Host_XPlane => Some(Self::XPlane),
            _ => None,
        }
    }

    /// Convert to the raw C int value expected by X-Plane.
    #[must_use]
    pub fn as_c_int(self) -> u32 {
        match self {
            Self::Unknown => xplmutilities::xplm_Host_Unknown,
            Self::XPlane => xplmutilities::xplm_Host_XPlane,
        }
    }
}

// Implement the Display trait for HostApplicationID to provide a human-readable string representation.
impl core::fmt::Display for HostApplicationID {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Unknown => "Host Application: Unknown",
            Self::XPlane => "Host Application: X-Plane",
        })
    }
}

/// Enum for language codes used by X-Plane.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LanguageCode {
    /// Unknown language code.
    Unknown,
    /// English language code.
    English,
    /// French language code.
    French,
    /// German language code.
    German,
    /// Italian language code.
    Italian,
    /// Spanish language code.
    Spanish,
    /// Korean language code.
    Korean,
    /// Russian language code. Since XPLM200
    Russian,
    /// Greek language code. Since XPLM200
    Greek,
    /// Japanese language code. Since XPLM200
    Japanese,
    /// Chinese language code. Since XPLM300
    Chinese,
    /// Ukrainian language code. Since XPLM400
    Ukrainian,
}

impl LanguageCode {
    /// Convert from the raw C int value returned by X-Plane.
    ///
    /// Returns `None` for negative or unrecognized values.
    #[must_use]
    pub fn from_c_int(raw: i32) -> Option<Self> {
        match u32::try_from(raw).ok()? {
            xplmutilities::xplm_Language_Unknown => Some(Self::Unknown),
            xplmutilities::xplm_Language_English => Some(Self::English),
            xplmutilities::xplm_Language_French => Some(Self::French),
            xplmutilities::xplm_Language_German => Some(Self::German),
            xplmutilities::xplm_Language_Italian => Some(Self::Italian),
            xplmutilities::xplm_Language_Spanish => Some(Self::Spanish),
            xplmutilities::xplm_Language_Korean => Some(Self::Korean),
            xplmutilities::xplm_Language_Russian => Some(Self::Russian),
            xplmutilities::xplm_Language_Greek => Some(Self::Greek),
            xplmutilities::xplm_Language_Japanese => Some(Self::Japanese),
            xplmutilities::xplm_Language_Chinese => Some(Self::Chinese),
            xplmutilities::xplm_Language_Ukrainian => Some(Self::Ukrainian),
            _ => None,
        }
    }

    /// Convert to the raw C int value expected by X-Plane.
    #[must_use]
    pub fn as_c_int(self) -> u32 {
        match self {
            Self::Unknown => xplmutilities::xplm_Language_Unknown,
            Self::English => xplmutilities::xplm_Language_English,
            Self::French => xplmutilities::xplm_Language_French,
            Self::German => xplmutilities::xplm_Language_German,
            Self::Italian => xplmutilities::xplm_Language_Italian,
            Self::Spanish => xplmutilities::xplm_Language_Spanish,
            Self::Korean => xplmutilities::xplm_Language_Korean,
            Self::Russian => xplmutilities::xplm_Language_Russian,
            Self::Greek => xplmutilities::xplm_Language_Greek,
            Self::Japanese => xplmutilities::xplm_Language_Japanese,
            Self::Chinese => xplmutilities::xplm_Language_Chinese,
            Self::Ukrainian => xplmutilities::xplm_Language_Ukrainian,
        }
    }

    // /// Return a String representation of the language code.
    // pub fn to_string(self) -> String {
    // 	let strout = match self {
    // 		Self::Unknown => &"Unknown",
    // 		Self::English => "English",
    // 		Self::French => "French",
    // 		Self::German => "German",
    // 		Self::Italian => "Italian",
    // 		Self::Spanish => "Spanish",
    // 		Self::Korean => "Korean",
    // 		Self::Russian => "Russian",
    // 		Self::Greek => "Greek",
    // 		Self::Japanese => "Japanese",
    // 		Self::Chinese => "Chinese",
    // 		Self::Ukrainian => "Ukrainian",
    // 	};
    // 	strout.to_string()
    // }
}

impl core::fmt::Display for LanguageCode {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let str = match self {
            Self::Unknown => "Unknown",
            Self::English => "English",
            Self::French => "French",
            Self::German => "German",
            Self::Italian => "Italian",
            Self::Spanish => "Spanish",
            Self::Korean => "Korean",
            Self::Russian => "Russian",
            Self::Greek => "Greek",
            Self::Japanese => "Japanese",
            Self::Chinese => "Chinese",
            Self::Ukrainian => "Ukrainian",
        };
        write!(f, "{str}")
    }
}

/// Get the versions of X-Plane and the XPLM.
///
/// # Example
/// Assume X-Plane is version 12.4.3, XPLM version is 4.3.0.
/// ```ignore
/// let (xplane_version, xplm_version, host_app_id) = get_versions();
///
/// assert_eq!(xplane_version, 12441); // X-Plane 12.4.4 reports 12441 (observed in the sim)
/// assert_eq!(xplm_version, 440); // 4.4.0 -> 440
/// assert_eq!(host_app_id, Some(HostApplicationID::XPlane)); // Host application is X-Plane
/// ```
#[must_use]
pub fn get_versions() -> (i32, i32, Option<HostApplicationID>) {
    let mut xplane_version: i32 = 0;
    let mut xplm_version: i32 = 0;
    let mut host_app_id_raw: i32 = 0;

    // SAFETY: three live `i32` locals for X-Plane to write to.
    unsafe {
        xplmutilities::XPLMGetVersions(
            &raw mut xplane_version,
            &raw mut xplm_version,
            &raw mut host_app_id_raw,
        );
    }

    (
        xplane_version,
        xplm_version,
        HostApplicationID::from_c_int(host_app_id_raw),
    )
}

/// An XPLM SDK level, and the X-Plane version that first has it.
///
/// Used to check the running X-Plane is new enough for a plugin: see [`require_sdk_version`] and
/// `Plugin::MINIMUM_SDK`. Levels compare in release order (`V400 < V440`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SdkVersion {
    /// XPLM 4.0, X-Plane 12.04: the oldest level xplm-oxide supports.
    V400,
    /// XPLM 4.1, X-Plane 12.1.0 (feature `xplm410`).
    V410,
    /// XPLM 4.2, X-Plane 12.3.0 (feature `xplm420`).
    V420,
    /// XPLM 4.3, X-Plane 12.4.0 (feature `xplm430`).
    V430,
    /// XPLM 4.4, X-Plane 12.4.4 (feature `xplm440`).
    V440,
}

impl SdkVersion {
    /// The newest level this build's features turn on (`V400` with none). With the default
    /// features this is `V440`.
    pub const ENABLED: Self = if cfg!(feature = "xplm440") {
        Self::V440
    } else if cfg!(feature = "xplm430") {
        Self::V430
    } else if cfg!(feature = "xplm420") {
        Self::V420
    } else if cfg!(feature = "xplm410") {
        Self::V410
    } else {
        Self::V400
    };

    /// The level as `XPLMGetVersions` reports it, e.g. 420 for XPLM 4.2.0.
    #[must_use]
    pub const fn xplm_version(self) -> i32 {
        match self {
            Self::V400 => 400,
            Self::V410 => 410,
            Self::V420 => 420,
            Self::V430 => 430,
            Self::V440 => 440,
        }
    }

    /// The first X-Plane version with this level, from the SDK's release notes, e.g. "12.3.0".
    #[must_use]
    pub const fn xplane_version(self) -> &'static str {
        match self {
            Self::V400 => "12.04",
            Self::V410 => "12.1.0",
            Self::V420 => "12.3.0",
            Self::V430 => "12.4.0",
            Self::V440 => "12.4.4",
        }
    }

    /// Whether an X-Plane reporting `running_xplm` (from `XPLMGetVersions`) has this level.
    pub(crate) const fn is_supported_by(self, running_xplm: i32) -> bool {
        // SDK erratum: X-Plane 12.4.0 reports 421, though it has every XPLM 4.3 function (12.4.1
        // and later report 430). There was never an SDK 4.2.1, so 421 can only mean 12.4.0.
        let running = if running_xplm == XPLM_VERSION_REPORTED_BY_12_4_0 {
            430
        } else {
            running_xplm
        };
        running >= self.xplm_version()
    }
}

/// The XPLM version X-Plane 12.4.0 wrongly reports (see `SdkVersion::is_supported_by`).
const XPLM_VERSION_REPORTED_BY_12_4_0: i32 = 421;

impl core::fmt::Display for SdkVersion {
    /// Writes e.g. "X-Plane 12.3.0 (XPLM 4.2)".
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let version = self.xplm_version();
        write!(
            f,
            "X-Plane {} (XPLM {}.{})",
            self.xplane_version(),
            version / 100,
            version / 10 % 10
        )
    }
}

/// The running X-Plane is older than a plugin needs. Returned by [`require_sdk_version`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SdkVersionError {
    /// The level the plugin needs.
    pub required: SdkVersion,
    /// The XPLM version X-Plane reports, e.g. 412 for XPLM 4.1.2.
    pub running_xplm: i32,
    /// The X-Plane version X-Plane reports, e.g. 12441 for X-Plane 12.4.4.
    pub running_xplane: i32,
}

impl core::fmt::Display for SdkVersionError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(
            f,
            "needs {}; this X-Plane reports version {} (XPLM {}.{}.{})",
            self.required,
            self.running_xplane,
            self.running_xplm / 100,
            self.running_xplm / 10 % 10,
            self.running_xplm % 10,
        )
    }
}

impl std::error::Error for SdkVersionError {}

/// Check that the running X-Plane has at least the `minimum` SDK level.
///
/// A plugin built with a lower feature level (e.g. `default-features = false, features =
/// ["xplm420"]`) loads on older X-Plane versions; this tells it whether the one it's running in
/// is new enough. To refuse to start, set `Plugin::MINIMUM_SDK` instead: the plugin's
/// `XPluginStart` then checks it before `plugin_start`.
///
/// It can't help a plugin that calls a function the running X-Plane doesn't have: that plugin
/// fails to load before any of its code runs.
///
/// # Errors
///
/// [`SdkVersionError`] if X-Plane reports an older XPLM version than `minimum`.
/// `SdkVersion::V400` always succeeds, without asking X-Plane.
///
/// # Examples
///
/// ```no_run
/// use xplm_oxide::prelude::*;
///
/// if let Err(err) = require_sdk_version(SdkVersion::V420) {
///     log!("double-precision instances unavailable: {err}\n");
/// }
/// ```
pub fn require_sdk_version(minimum: SdkVersion) -> Result<(), SdkVersionError> {
    // Every X-Plane xplm-oxide runs in has XPLM 4.0, so the default minimum needs no call into
    // X-Plane. (This also keeps `run_plugin_start` callable from unit tests, outside X-Plane.)
    if minimum == SdkVersion::V400 {
        return Ok(());
    }
    let (running_xplane, running_xplm, _) = get_versions();
    if minimum.is_supported_by(running_xplm) {
        Ok(())
    } else {
        Err(SdkVersionError {
            required: minimum,
            running_xplm,
            running_xplane,
        })
    }
}

/// Get the current language code used by X-Plane.
///
/// # Example
///
/// ```ignore
/// match get_language() {
///     Some(lang) => log!("X-Plane's language is set to: {lang}\n"),
///     None => log!("X-Plane's language is set to an unknown value.\n"),
/// }
/// ```
#[must_use]
pub fn get_language() -> Option<LanguageCode> {
    // SAFETY: takes no arguments.
    let language_code_raw = unsafe { xplmutilities::XPLMGetLanguage() };

    LanguageCode::from_c_int(language_code_raw)
}

// The Pro licence status is new in XPLM 4.4.
#[cfg(feature = "xplm440")]
raw_enum! {
    /// Whether X-Plane is running under a Professional-use licence (`XPLMProLicenseStatus`): a
    /// HASP Pro USB key or a valid Pro digital-download product key. Demo and Home installs both
    /// report [`NotLicensed`](Self::NotLicensed).
    ///
    /// `#[non_exhaustive]`, in case later SDKs add states.
    ///
    /// Requires X-Plane 12.4.4 (XPLM 4.4, feature `xplm440`).
    #[non_exhaustive]
    pub enum ProLicenseStatus: xplmutilities::XPLMProLicenseStatus {
        /// X-Plane hasn't finished its licence check yet. Wait for
        /// `XPLMMessage::ProLicenseChanged` (`xplm_ProLicense_Unknown`).
        Unknown = xplmutilities::xplm_ProLicense_Unknown.cast_signed(),
        /// No Pro licence is active (`xplm_ProLicense_NotLicensed`).
        NotLicensed = xplmutilities::xplm_ProLicense_NotLicensed.cast_signed(),
        /// A Pro licence is active (`xplm_ProLicense_Licensed`).
        Licensed = xplmutilities::xplm_ProLicense_Licensed.cast_signed(),
    }
}

/// Whether X-Plane is running under a Professional-use licence (`XPLMGetProLicenseStatus`), or
/// `None` for a value this SDK doesn't define.
///
/// X-Plane finishes its licence check **after** global plugins get `plugin_start` and
/// `plugin_enable`, so a global plugin sees [`ProLicenseStatus::Unknown`] there. Handle
/// `XPLMMessage::ProLicenseChanged` in `plugin_receive_message`: X-Plane sends it when the check
/// finishes, and again whenever the status changes (a product key entered, or a key expiring).
/// Aircraft plugins load after the check and see a settled value at once; if `plugin_start`
/// already sees one, the first message was sent before the plugin loaded, so don't wait for it.
///
/// Main thread only.
///
/// Requires X-Plane 12.4.4 (XPLM 4.4, feature `xplm440`).
///
/// # Examples
///
/// ```no_run
/// use xplm_oxide::prelude::*;
///
/// match get_pro_license_status() {
///     Some(ProLicenseStatus::Licensed) => log!("Pro licence active\n"),
///     Some(ProLicenseStatus::Unknown) => log!("licence check not finished; wait for the message\n"),
///     Some(status) => log!("no Pro licence ({status:?})\n"),
///     None => log!("unknown licence status\n"),
/// }
/// ```
#[cfg(feature = "xplm440")]
#[must_use]
pub fn get_pro_license_status() -> Option<ProLicenseStatus> {
    // SAFETY: takes no arguments; main thread (documented).
    let raw = unsafe { xplmutilities::XPLMGetProLicenseStatus() };
    ProLicenseStatus::from_raw(raw)
}

/// Speak the given String using X-Plane's text-to-speech engine.
///
/// In X-Plane 12, the string is spoken, and the text is displayed in the ATC window, in the transmittion log.
pub fn speak_string(text: String) {
    let text_c_string = CString::new(text);

    if let Ok(t) = text_c_string {
        // SAFETY: `t` is NUL-terminated and outlives the call.
        unsafe {
            xplmutilities::XPLMSpeakString(t.as_ptr());
        }
    }
}

impl crate::wrappers::xplmwrap_defs::VirtualKey {
    /// The key's name as X-Plane shows it to users (`XPLMGetVirtualKeyDescription`), e.g. for
    /// showing a key mapping. `None` if X-Plane has no name for it (it may return an empty
    /// string, or "unknown", which is passed on as is).
    ///
    /// Main thread only.
    #[must_use]
    pub fn description(self) -> Option<String> {
        // Every virtual key code fits in a byte (the largest is 0xBD); the SDK takes a C `char`.
        let byte = u8::try_from(self.as_raw()).ok()?;
        let code = c_char::from_ne_bytes(byte.to_ne_bytes());
        // SAFETY: plain call with a key code; X-Plane returns null or a C string it owns.
        let description = unsafe { xplmutilities::XPLMGetVirtualKeyDescription(code) };
        if description.is_null() {
            return None;
        }
        // SAFETY: non-null, so a NUL-terminated string owned by X-Plane, valid for this call.
        // It's copied before returning.
        let text = unsafe { CStr::from_ptr(description) }
            .to_string_lossy()
            .into_owned();
        (!text.is_empty()).then_some(text)
    }
}

/// Reload the scenery.
///
/// **From the XPLM API Documentation:**
/// > XPLMReloadScenery reloads the current set of scenery.
///
/// > You can use this function in two typical ways:
/// > 1. simply call it to reload the scenery, picking up any new installed scenery, .env files, etc. from disk.
/// > 2. Or, change the lat/ref and lon/ref datarefs and then call this function to shift the scenery environment.
///
/// > This routine is equivalent to picking “reload scenery” from the developer menu.
pub fn reload_scenery() {
    // SAFETY: takes no arguments.
    unsafe {
        xplm_oxide_sys::xplm_utilities::XPLMReloadScenery();
    }
}

/// Debug String
///
/// This function adds a line to the X-Plane `Log.txt` file. It also prints the line to the developer consile in the sim.
pub fn debug_string(text: &str) {
    let text_c_string = CString::new(text);

    if let Ok(t) = text_c_string {
        // SAFETY: `t` is NUL-terminated and outlives the call.
        unsafe {
            xplmutilities::XPLMDebugString(t.as_ptr());
        }
    }
}

/// `path` relative to `root`, its parts joined with `/`; `None` if `root` is empty, `path` isn't
/// inside it, or a part isn't valid UTF-8.
fn relative_to(path: &std::path::Path, root: &std::path::Path) -> Option<String> {
    if root.as_os_str().is_empty() {
        return None;
    }
    let parts = path
        .strip_prefix(root)
        .ok()?
        .components()
        .map(|part| part.as_os_str().to_str())
        .collect::<Option<Vec<_>>>()?;
    Some(parts.join("/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relative_to_strips_the_xplane_folder() {
        use std::path::Path;
        // X-Plane's system path ends with a separator; that doesn't matter to `Path`.
        let root = Path::new("/home/pilot/X-Plane 12/");
        let giant =
            root.join("Aircraft/Laminar Research/Cessna 172 SP/plugins/demo/assets/giant.obj");
        assert_eq!(
            relative_to(&giant, root).as_deref(),
            Some("Aircraft/Laminar Research/Cessna 172 SP/plugins/demo/assets/giant.obj")
        );
        assert_eq!(relative_to(Path::new("/elsewhere/giant.obj"), root), None);
        assert_eq!(relative_to(&giant, Path::new("")), None);
    }

    #[test]
    fn sdk_levels_are_supported_by_their_own_and_newer_versions() {
        assert!(SdkVersion::V420.is_supported_by(420));
        assert!(SdkVersion::V420.is_supported_by(440));
        assert!(SdkVersion::V410.is_supported_by(412)); // SDK 4.1.2
        assert!(!SdkVersion::V420.is_supported_by(412));
        assert!(!SdkVersion::V440.is_supported_by(430));
        assert!(SdkVersion::V400.is_supported_by(400));
    }

    #[test]
    fn xplane_12_4_0_reporting_421_counts_as_xplm_4_3() {
        assert!(SdkVersion::V430.is_supported_by(421));
        assert!(!SdkVersion::V440.is_supported_by(421));
    }

    #[test]
    fn version_error_names_both_versions() {
        let err = SdkVersionError {
            required: SdkVersion::V420,
            running_xplm: 412,
            running_xplane: 12102,
        };
        assert_eq!(
            err.to_string(),
            "needs X-Plane 12.3.0 (XPLM 4.2); this X-Plane reports version 12102 (XPLM 4.1.2)"
        );
    }
}
