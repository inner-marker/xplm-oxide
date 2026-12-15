//! Wrappers for the XPLMPlugin.h API.

use core::ffi::{CStr, c_char, c_void};
use std::ffi::CString;

use crate::utils::c_buf_to_string;
use crate::wrappers::xplmwrap_defs::XPLMPluginID;
// Only the Pro licence message (XPLM 4.4) decodes a status.
#[cfg(feature = "xplm440")]
use crate::wrappers::xplmwrap_utilities::ProLicenseStatus;
#[cfg(feature = "xplm440")]
use core::ffi::c_int;

/// Get the `XPLMPluginID` of the current plugin.
#[must_use]
pub fn get_plugin_id() -> XPLMPluginID {
    // SAFETY: takes no arguments.
    unsafe { xplm_oxide_sys::xplm_plugin::XPLMGetMyID() }
}

/// Count the number of currently loaded plugins.
///
/// This function counts the total number of plugins, both enabled and disabled.
#[must_use]
pub fn count_plugins() -> i32 {
    // SAFETY: takes no arguments.
    unsafe { xplm_oxide_sys::xplm_plugin::XPLMCountPlugins() }
}

/// Get the n'th plugin by index.
///
/// This function returns the `XPLMPluginID` of the plugin at the specified index.
/// Index 0 corresponds to the first plugin, 1 to the second, and so on. The range of valid indices is from 0 to `count_plugins() - 1`.
/// Plugins are returned in an arbitrary order.
#[must_use]
pub fn get_plugin_by_index(index: i32) -> XPLMPluginID {
    // SAFETY: only an integer argument, so there's no pointer to keep valid.
    unsafe { xplm_oxide_sys::xplm_plugin::XPLMGetNthPlugin(index) }
}

/// Get the `XPLMPluginID` of a plugin by its absolute path.
///
/// Given an absolute file path as a Rust `&str`, this function returns the `XPLMPluginID` of the plugin located at that path.
///
/// If there is no plugin at the specified path, the function returns `XPLM_NO_PLUGIN_ID`.
///
/// # Errors
///
/// This function returns `XPLM_NO_PLUGIN_ID` if the provided path contains a null byte. Also, if there is any other error
/// converting the Rust `&str` to a C string, the function will return `XPLM_NO_PLUGIN_ID`.
#[must_use]
pub fn find_plugin_by_path(path: &str) -> XPLMPluginID {
    let Ok(c_path) = CString::new(path) else {
        return xplm_oxide_sys::xplm_plugin::XPLM_NO_PLUGIN_ID;
    };

    // SAFETY: `c_path` is NUL-terminated and outlives the call.
    unsafe { xplm_oxide_sys::xplm_plugin::XPLMFindPluginByPath(c_path.as_ptr()) }
}

/// Get the `XPLMPluginID` of a plugin by its signature.
///
/// Given a plugin signature (e.g. "com.example.plugin") as a Rust `&str`, this function returns the `XPLMPluginID` of the plugin with that signature.
///
/// If there is no plugin with the specified signature, the function returns `XPLM_NO_PLUGIN_ID`.
///
/// # Errors
///
/// This function returns `XPLM_NO_PLUGIN_ID` if the provided signature contains a null byte. Also, if there is any other error
/// converting the Rust `&str` to a C string, the function will return `XPLM_NO_PLUGIN_ID`.
#[must_use]
pub fn find_plugin_by_signature(signature: &str) -> XPLMPluginID {
    let Ok(c_signature) = CString::new(signature) else {
        return xplm_oxide_sys::xplm_plugin::XPLM_NO_PLUGIN_ID;
    };

    // SAFETY: `c_signature` is NUL-terminated and outlives the call.
    unsafe { xplm_oxide_sys::xplm_plugin::XPLMFindPluginBySignature(c_signature.as_ptr()) }
}

/// A struct to hold information about a plugin.
///
/// # Fields
///
/// * `name: String` - Name of the Plugin
/// * `path: String` - File path of the Plugin
/// * `signature: String` - Signature of the Plugin (e.g. "com.example.plugin")
/// * `description: String` - Description of the Plugin
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PluginInfo {
    /// Name of the Plugin
    pub name: String,

    /// File path of the Plugin
    pub path: String,

    /// Signature of the Plugin (e.g. "com.example.plugin")
    pub signature: String,

    /// Description of the Plugin
    pub description: String,
}

impl PluginInfo {
    /// Create a new `PluginInfo` instance.
    #[must_use]
    pub fn new(name: String, path: String, signature: String, description: String) -> Self {
        Self {
            name,
            path,
            signature,
            description,
        }
    }
}

// Impl Default
impl core::default::Default for PluginInfo {
    /// Default with empty fields.
    fn default() -> Self {
        Self {
            name: String::new(),
            path: String::new(),
            signature: String::new(),
            description: String::new(),
        }
    }
}

// implementing Display
impl std::fmt::Display for PluginInfo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "PluginInfo {{ name: {}, path: {}, signature: {}, description: {} }}",
            self.name, self.path, self.signature, self.description
        )
    }
}

/// Errors that might arise when retrieving plugin information.
#[derive(Debug)]
pub enum PluginError {
    /// The plugin information is unavailable.
    PluginInfoUnavailable(&'static str),

    /// Feature enumeration failed.
    FeatureEnumerationError(&'static str),
}

/// The buffer size for a plugin's path. The header asks for at least 256 bytes; a full path can
/// be longer, so this allows more.
const PLUGIN_PATH_LEN: usize = 1024;

/// The full path to a plugin's file (the `.xpl`), from `XPLMGetPluginInfo`, asking for the path
/// only. `None` if X-Plane has no path for that plugin ID.
///
/// Use it to find a plugin's own files, e.g. an `assets/` folder next to its platform folder:
/// `plugin_path(get_plugin_id())`. Unlike [`get_plugin_info`], it doesn't need the plugin's name,
/// signature and description, which X-Plane only has once `XPluginStart` has returned.
#[must_use]
pub fn plugin_path(plugin_id: XPLMPluginID) -> Option<std::path::PathBuf> {
    let mut path: [core::ffi::c_char; PLUGIN_PATH_LEN] = [0; PLUGIN_PATH_LEN];
    // SAFETY: one writable buffer of `PLUGIN_PATH_LEN` bytes (more than the 256 the header asks
    // for); the other fields are null, which the header allows ("Can be NULL").
    unsafe {
        xplm_oxide_sys::xplm_plugin::XPLMGetPluginInfo(
            plugin_id,
            core::ptr::null_mut(),
            path.as_mut_ptr(),
            core::ptr::null_mut(),
            core::ptr::null_mut(),
        );
    }
    let path = crate::utils::c_buf_to_string(&path);
    (!path.is_empty()).then(|| std::path::PathBuf::from(path))
}

/// This plugin's folder: the one that holds its platform folder (`mac_x64/`, `win_x64/`,
/// `lin_x64/`) and, if it has one, its `assets/` folder. `None` if X-Plane has no path for this
/// plugin.
///
/// It's [`plugin_path`] two levels up, so it assumes X-Plane's plugin layout,
/// `<folder>/<platform>/<name>.xpl` (what `cargo xtask install` and `cargo xplm-install` write).
/// The folder is wherever the plugin was installed: `Resources/plugins/`, an aircraft's
/// `plugins/` or a scenery package's `plugins/`.
///
/// It works during `plugin_start` (checked in-sim, plan 25), unlike [`get_plugin_info`] for the
/// plugin itself.
///
/// For a file X-Plane loads by a path relative to its own folder (`load_object`,
/// `IconSheet::new`), pass the result through [`FilePathUtilities::xplane_relative_path`].
///
/// [`FilePathUtilities::xplane_relative_path`]: crate::FilePathUtilities::xplane_relative_path
///
/// # Examples
///
/// ```no_run
/// use xplm_oxide::prelude::*;
///
/// // A sound, read by the plugin itself: a full path is fine.
/// let wav = plugin_folder().map(|folder| folder.join("assets").join("thud.wav"));
/// ```
#[must_use]
pub fn plugin_folder() -> Option<std::path::PathBuf> {
    plugin_path(get_plugin_id())
        .as_deref()
        .and_then(folder_of_plugin_file)
}

/// The plugin folder for the plugin file `xpl`: `<folder>/<platform>/<name>.xpl` → `<folder>`.
fn folder_of_plugin_file(xpl: &std::path::Path) -> Option<std::path::PathBuf> {
    xpl.parent()?.parent().map(std::path::Path::to_path_buf)
}

/// Get the `PluginInfo` of a plugin given its `XPLMPluginID`.
///
/// **During `plugin_start`, this fails for the plugin itself:** X-Plane only has its name,
/// signature and description once `XPluginStart` has returned. To find the plugin's own files
/// then, use [`plugin_path`].
///
/// This function returns an `Result<PluginInfo, PluginInfoError>` struct containing the name, path, signature, and description of the plugin.
///
/// # Errors
///
/// This function returns `PluginInfoError::PluginInfoUnavailable` if the plugin information is unavailable.
pub fn get_plugin_info(plugin_id: XPLMPluginID) -> Result<PluginInfo, PluginError> {
    // The header asks for at least 256 bytes each; larger zeroed buffers leave room to spare.
    let mut name: [c_char; 512] = [0; 512];
    let mut path: [c_char; 1024] = [0; 1024];
    let mut signature: [c_char; 512] = [0; 512];
    let mut description: [c_char; 2048] = [0; 2048];

    // SAFETY: each buffer is larger than the 256 bytes the header says X-Plane writes, and lives
    // for the call.
    unsafe {
        xplm_oxide_sys::xplm_plugin::XPLMGetPluginInfo(
            plugin_id,
            name.as_mut_ptr(),
            path.as_mut_ptr(),
            signature.as_mut_ptr(),
            description.as_mut_ptr(),
        );
    };

    // check each variable to see if it is still all zeros
    if name.iter().all(|&c| c == 0)
        || path.iter().all(|&c| c == 0)
        || signature.iter().all(|&c| c == 0)
        || description.iter().all(|&c| c == 0)
    {
        return Err(PluginError::PluginInfoUnavailable(
            "information for at least one field is unavailable",
        ));
    }

    // Read up to each buffer's first NUL (or its end), without trusting X-Plane to terminate it.
    let name = c_buf_to_string(&name);
    let path = c_buf_to_string(&path);
    let signature = c_buf_to_string(&signature);
    let description = c_buf_to_string(&description);

    Ok(PluginInfo {
        name,
        path,
        signature,
        description,
    })
}

/// Is the plugin currently enabled?
///
/// # Arguments
///
/// * `plugin_id` - The ID of the plugin to check.
///
/// # Returns
///
/// `true` if the plugin is enabled, `false` otherwise.
#[must_use]
pub fn is_plugin_enabled(plugin_id: XPLMPluginID) -> bool {
    // SAFETY: only an integer argument, so there's no pointer to keep valid.
    unsafe { xplm_oxide_sys::xplm_plugin::XPLMIsPluginEnabled(plugin_id) != 0 }
}

/// Enable a plugin.
///
/// Enable a plugin given its `XPLMPluginID`, but only if it is not already enabled.
///
/// # Return
///
/// * `Ok(())` if the plugin was successfully enabled.
/// * `Err(PluginError::PluginInfoUnavailable)` if the plugin could not be enabled.
///
/// Note that a plugin may not be able to be enabled for a variety of reasons including that the plugin retuned
/// a `0` value in its `XPluginEnable` callback. One reason that might occur is that the plugin could not acquire
/// necessary resources or encountered an internal error.
///
/// # Errors
///
/// Returns [`PluginError::PluginInfoUnavailable`] if X-Plane could not enable the plugin, e.g. because its `XPluginEnable` callback returned false.
pub fn enable_plugin(plugin_id: XPLMPluginID) -> Result<(), PluginError> {
    // SAFETY: only an integer argument, so there's no pointer to keep valid.
    let result = unsafe { xplm_oxide_sys::xplm_plugin::XPLMEnablePlugin(plugin_id) };

    match result {
        0 => Err(PluginError::PluginInfoUnavailable(
            "failed to enable plugin",
        )),
        _ => Ok(()),
    }
}

/// Disables a plugin.
///
/// Disable a plugin given its `XPLMPluginID`.
///
/// There is no return value or error handling for this function because the underlying
/// X-Plane API does not provide a way to determine if the plugin was successfully disabled.
pub fn disable_plugin(plugin_id: XPLMPluginID) {
    // SAFETY: only an integer argument, so there's no pointer to keep valid.
    unsafe { xplm_oxide_sys::xplm_plugin::XPLMDisablePlugin(plugin_id) };
}

/// Reload all plugins.
///
/// Once this function is called and the callback from which the function was called completes, X-Plane will call
/// the `XPluginDisable` (`plugin_disable()`) and `XPluginStop` (`plugin_stop()`) callbacks for each plugin. Then, X-Plane will reload, and call the
/// `XPluginStart` (`plugin_start()`) and `XPluginEnable` (`plugin_enable()`) callbacks for each plugin as if the sim were just starting up.
pub fn reload_all_plugins() {
    // SAFETY: takes no arguments; the reload happens after the current callback returns.
    unsafe { xplm_oxide_sys::xplm_plugin::XPLMReloadPlugins() };
}

/// Reload only this plugin.
///
/// Once this function is called and the callback from which it was called returns, X-Plane calls this
/// plugin's `XPluginDisable` (`plugin_disable()`) and `XPluginStop` (`plugin_stop()`) callbacks and unloads it.
/// It is then loaded again and started as if the sim were starting up: `XPluginStart` (`plugin_start()`),
/// then `XPluginEnable` (`plugin_enable()`). Other plugins are not affected.
///
/// If `for_replacement` is `true`, X-Plane shows a dialog after the plugin has been unloaded, so you can
/// replace the `.xpl` file with a newer build before it is loaded again.
///
/// Requires X-Plane 12.4.4 or newer (XPLM SDK 4.4.0).
///
/// Must be called from the main thread, inside a callback (e.g. a menu or command handler).
///
/// Requires X-Plane 12.4.4 (XPLM 4.4, feature `xplm440`).
#[cfg(feature = "xplm440")]
pub fn reload_this_plugin(for_replacement: bool) {
    // SAFETY: an integer argument; the reload happens after the current callback returns.
    unsafe { xplm_oxide_sys::xplm_plugin::XPLMReloadThisPlugin(i32::from(for_replacement)) };
}

// ====================================================================================================
// Features

struct FeatureEnumerationState {
    features: Vec<String>,
    error: Option<&'static str>,
}

/// Enumerate all features supported by the running X-Plane version.
///
/// The feature order is defined by X-Plane and should be treated as unspecified.
///
/// Note: this function should only be called in `plugin_start()`, `plugin_enable()`, or only one time during the plugin's lifecycle.
///
/// # Returns
///
/// Returns a Result containing a vector of feature names supported by the running X-Plane version.
///
/// # Errors
///
/// Returns `PluginError::FeatureEnumerationError` if any callback-reported
/// feature pointer is null, or any feature string is not valid UTF-8.
///
/// # Example
///
/// ```ignore
/// // Logs e.g. ["XPLM_WANTS_REFLECTIONS", "XPLM_USE_NATIVE_PATHS", ...]
/// match enumerate_features() {
///     Ok(features) => log!("X-Plane's features: {features:?}\n"),
///     Err(err) => log!("could not list X-Plane's features: {err}\n"),
/// }
/// ```
pub fn enumerate_features() -> Result<Vec<String>, PluginError> {
    let mut state = FeatureEnumerationState {
        features: Vec::new(),
        error: None,
    };

    // SAFETY: `state` outlives the call, and X-Plane calls the enumerator only during it
    // (synchronously), so the refcon is valid whenever the trampoline sees it.
    unsafe {
        xplm_oxide_sys::xplm_plugin::XPLMEnumerateFeatures(
            Some(feature_enumerator_trampoline),
            (&raw mut state).cast::<c_void>(),
        );
    }

    if let Some(error) = state.error {
        return Err(PluginError::FeatureEnumerationError(error));
    }

    Ok(state.features)
}

/// Trampoline function for the `XPLMEnumerateFeatures` callback.
///
/// # Arguments
///
/// * `in_feature` - A pointer to a C string representing the feature name.
/// * `in_ref` - A pointer to the user-defined reference data (in this case, a `FeatureEnumerationState`). We will use this to track the enumeration state and any errors that occur.
unsafe extern "C" fn feature_enumerator_trampoline(in_feature: *const i8, in_ref: *mut c_void) {
    // SAFETY: the refcon is `enumerate_features`'s `state`, alive and not otherwise borrowed for
    // the whole enumeration (the only time X-Plane calls this). Null is refused.
    let Some(state) = (unsafe { in_ref.cast::<FeatureEnumerationState>().as_mut() }) else {
        return;
    };

    // if an error has already been recorded, we should not proceed
    if state.error.is_some() {
        return;
    }

    // if the feature pointer is null, record an error
    if in_feature.is_null() {
        state.error = Some("XPLMEnumerateFeatures callback returned a null feature pointer");
        return;
    }

    // SAFETY: not null (checked above); X-Plane passes a NUL-terminated feature name, valid
    // during this call, and it's copied before returning.
    let feature = unsafe { CStr::from_ptr(in_feature) };

    // try to convert the C string to a Rust String. If it fails, record an error
    match feature.to_str() {
        Ok(value) => state.features.push(value.to_owned()),
        Err(_) => {
            state.error = Some("XPLMEnumerateFeatures returned a feature name with invalid UTF-8");
        }
    }
}

// ====================================================================================================
// Inter-plugin Messaging

// pub use xplm_oxide_sys::xplm_plugin::XPLM_MSG_PLANE_CRASHED;
// pub use xplm_oxide_sys::xplm_plugin::XPLM_MSG_PLANE_LOADED;
// pub use xplm_oxide_sys::xplm_plugin::XPLM_MSG_AIRPORT_LOADED;
// pub use xplm_oxide_sys::xplm_plugin::XPLM_MSG_SCENERY_LOADED;
// pub use xplm_oxide_sys::xplm_plugin::XPLM_MSG_AIRPLANE_COUNT_CHANGED;
// pub use xplm_oxide_sys::xplm_plugin::XPLM_MSG_PLANE_UNLOADED;
// pub use xplm_oxide_sys::xplm_plugin::XPLM_MSG_WILL_WRITE_PREFS;
// pub use xplm_oxide_sys::xplm_plugin::XPLM_MSG_LIVERY_LOADED;
// pub use xplm_oxide_sys::xplm_plugin::XPLM_MSG_ENTERED_VR;
// pub use xplm_oxide_sys::xplm_plugin::XPLM_MSG_EXITING_VR;
// pub use xplm_oxide_sys::xplm_plugin::XPLM_MSG_RELEASE_PLANES;
// pub use xplm_oxide_sys::xplm_plugin::XPLM_MSG_FMOD_BANK_LOADED;
// pub use xplm_oxide_sys::xplm_plugin::XPLM_MSG_FMOD_BANK_UNLOADING;
// pub use xplm_oxide_sys::xplm_plugin::XPLM_MSG_DATAREFS_ADDED;

/// Enum of the pre-programmed messages that the XPLM API provides.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum XPLMMessage {
    /// The user's plane crashed.
    PlaneCrashed = xplm_oxide_sys::xplm_plugin::XPLM_MSG_PLANE_CRASHED,

    /// A plane has loaded. The index of the airplane is provided as the associated u32 value.
    ///
    /// A `0` value indicates the user's airplane.
    PlaneLoaded(u32) = xplm_oxide_sys::xplm_plugin::XPLM_MSG_PLANE_LOADED,

    /// The user's plane was placed at a new airport.
    AirportLoaded = xplm_oxide_sys::xplm_plugin::XPLM_MSG_AIRPORT_LOADED,
    /// New scenery was loaded. Use datarefs to find which files.
    SceneryLoaded = xplm_oxide_sys::xplm_plugin::XPLM_MSG_SCENERY_LOADED,
    /// The user changed the number of aircraft. Use `count_aircraft` for the new count.
    AirplaneCountChanged = xplm_oxide_sys::xplm_plugin::XPLM_MSG_AIRPLANE_COUNT_CHANGED,

    /// An airplane was unloaded. The index of the airplane is provided as the associated u32 value.
    PlaneUnloaded(u32) = xplm_oxide_sys::xplm_plugin::XPLM_MSG_PLANE_UNLOADED,

    /// X-Plane is about to write its preferences file: write your own, or put temporarily changed
    /// datarefs back so the change isn't saved.
    WillWritePrefs = xplm_oxide_sys::xplm_plugin::XPLM_MSG_WILL_WRITE_PREFS,

    /// A livery was loaded. The index of the airplane whose livery changed is provided as the associated u32 value.
    LiveryLoaded(u32) = xplm_oxide_sys::xplm_plugin::XPLM_MSG_LIVERY_LOADED,

    /// X-Plane is about to enter VR. Windows not positioned for VR won't be visible.
    EnteredVR = xplm_oxide_sys::xplm_plugin::XPLM_MSG_ENTERED_VR,
    /// X-Plane is about to leave VR.
    ExitingVR = xplm_oxide_sys::xplm_plugin::XPLM_MSG_EXITING_VR,
    /// Another plugin wants to control the AI planes (`XPLMAcquirePlanes`). Synthetic traffic
    /// should yield; the sender is the plugin asking.
    ReleasePlanes = xplm_oxide_sys::xplm_plugin::XPLM_MSG_RELEASE_PLANES,
    /// FMOD sound banks were loaded.
    FmodBankLoaded = xplm_oxide_sys::xplm_plugin::XPLM_MSG_FMOD_BANK_LOADED,
    /// FMOD sound banks are about to be unloaded: release anything that uses them.
    FmodBankUnloading = xplm_oxide_sys::xplm_plugin::XPLM_MSG_FMOD_BANK_UNLOADING,

    /// Datarefs were added (at most once a frame). Call [`count_datarefs`] for the new count.
    ///
    /// X-Plane passes a pointer to the count, valid only during the call (confirmed in-sim, plan
    /// 24), which a decoded message can't safely keep; `count_datarefs` returns the same number.
    ///
    /// Only sent when the `XPLM_WANTS_DATAREF_NOTIFICATIONS` feature is enabled.
    ///
    /// [`count_datarefs`]: crate::wrappers::xplmwrap_data_access::count_datarefs
    DatarefsAdded = xplm_oxide_sys::xplm_plugin::XPLM_MSG_DATAREFS_ADDED,

    /// A new weather moment has been delivered for display. `sync` is `true` for a synchronous
    /// update, `false` for the normal asynchronous one.
    ///
    /// Requires X-Plane 12.4.0 (XPLM 4.3, feature `xplm430`).
    #[cfg(feature = "xplm430")]
    WeatherDelivered {
        /// Whether it was a synchronous update (the parameter is 1) rather than the normal
        /// asynchronous one (0).
        sync: bool,
    } = xplm_oxide_sys::xplm_plugin::XPLM_MSG_WEATHER_DELIVERED,

    /// The Pro licence status changed: the new [`get_pro_license_status`] value. X-Plane sends it
    /// when its licence check finishes after start-up (the first change away from
    /// [`ProLicenseStatus::Unknown`]), and whenever the status changes later.
    ///
    /// A status this SDK doesn't define makes [`from_raw`](Self::from_raw) return `None`.
    ///
    /// Requires X-Plane 12.4.4 (XPLM 4.4, feature `xplm440`).
    ///
    /// [`get_pro_license_status`]: crate::wrappers::xplmwrap_utilities::get_pro_license_status
    /// [`ProLicenseStatus::Unknown`]: crate::wrappers::xplmwrap_utilities::ProLicenseStatus::Unknown
    #[cfg(feature = "xplm440")]
    ProLicenseChanged(ProLicenseStatus) = xplm_oxide_sys::xplm_plugin::XPLM_MSG_PRO_LICENSE_CHANGED,
}

impl XPLMMessage {
    /// Turn a raw u32 message value into an `XPLMMessage` enum variant, if it matches a known message.
    ///
    /// Returns `None` if the message does not match any known pre-programmed message.
    pub fn from_raw(message: u32, parameter: *mut ::core::ffi::c_void) -> Option<Self> {
        // For these messages X-Plane stores a small number (a plane index or a count) in the
        // pointer value itself, rather than pointing at data.
        let number = u32::try_from(parameter.addr()).unwrap_or(u32::MAX);

        match message {
            xplm_oxide_sys::xplm_plugin::XPLM_MSG_PLANE_CRASHED => Some(Self::PlaneCrashed),
            xplm_oxide_sys::xplm_plugin::XPLM_MSG_PLANE_LOADED => Some(Self::PlaneLoaded(number)),
            xplm_oxide_sys::xplm_plugin::XPLM_MSG_AIRPORT_LOADED => Some(Self::AirportLoaded),
            xplm_oxide_sys::xplm_plugin::XPLM_MSG_SCENERY_LOADED => Some(Self::SceneryLoaded),
            xplm_oxide_sys::xplm_plugin::XPLM_MSG_AIRPLANE_COUNT_CHANGED => {
                Some(Self::AirplaneCountChanged)
            }
            xplm_oxide_sys::xplm_plugin::XPLM_MSG_PLANE_UNLOADED => {
                Some(Self::PlaneUnloaded(number))
            }
            xplm_oxide_sys::xplm_plugin::XPLM_MSG_WILL_WRITE_PREFS => Some(Self::WillWritePrefs),
            xplm_oxide_sys::xplm_plugin::XPLM_MSG_LIVERY_LOADED => Some(Self::LiveryLoaded(number)),
            xplm_oxide_sys::xplm_plugin::XPLM_MSG_ENTERED_VR => Some(Self::EnteredVR),
            xplm_oxide_sys::xplm_plugin::XPLM_MSG_EXITING_VR => Some(Self::ExitingVR),
            xplm_oxide_sys::xplm_plugin::XPLM_MSG_RELEASE_PLANES => Some(Self::ReleasePlanes),
            xplm_oxide_sys::xplm_plugin::XPLM_MSG_FMOD_BANK_LOADED => Some(Self::FmodBankLoaded),
            xplm_oxide_sys::xplm_plugin::XPLM_MSG_FMOD_BANK_UNLOADING => {
                Some(Self::FmodBankUnloading)
            }
            xplm_oxide_sys::xplm_plugin::XPLM_MSG_DATAREFS_ADDED => Some(Self::DatarefsAdded),
            #[cfg(feature = "xplm430")]
            xplm_oxide_sys::xplm_plugin::XPLM_MSG_WEATHER_DELIVERED => {
                Some(Self::WeatherDelivered { sync: number == 1 })
            }
            // The new status, bit-cast into the parameter.
            #[cfg(feature = "xplm440")]
            xplm_oxide_sys::xplm_plugin::XPLM_MSG_PRO_LICENSE_CHANGED => c_int::try_from(number)
                .ok()
                .and_then(ProLicenseStatus::from_raw)
                .map(Self::ProLicenseChanged),
            _ => None,
        }
    }

    /// Get the u32 value of the message, ignoring the parameter if applicable.
    #[must_use]
    pub fn as_raw(&self) -> u32 {
        match self {
            Self::PlaneCrashed => xplm_oxide_sys::xplm_plugin::XPLM_MSG_PLANE_CRASHED,
            Self::PlaneLoaded(_) => xplm_oxide_sys::xplm_plugin::XPLM_MSG_PLANE_LOADED,
            Self::AirportLoaded => xplm_oxide_sys::xplm_plugin::XPLM_MSG_AIRPORT_LOADED,
            Self::SceneryLoaded => xplm_oxide_sys::xplm_plugin::XPLM_MSG_SCENERY_LOADED,
            Self::AirplaneCountChanged => {
                xplm_oxide_sys::xplm_plugin::XPLM_MSG_AIRPLANE_COUNT_CHANGED
            }
            Self::PlaneUnloaded(_) => xplm_oxide_sys::xplm_plugin::XPLM_MSG_PLANE_UNLOADED,
            Self::WillWritePrefs => xplm_oxide_sys::xplm_plugin::XPLM_MSG_WILL_WRITE_PREFS,
            Self::LiveryLoaded(_) => xplm_oxide_sys::xplm_plugin::XPLM_MSG_LIVERY_LOADED,
            Self::EnteredVR => xplm_oxide_sys::xplm_plugin::XPLM_MSG_ENTERED_VR,
            Self::ExitingVR => xplm_oxide_sys::xplm_plugin::XPLM_MSG_EXITING_VR,
            Self::ReleasePlanes => xplm_oxide_sys::xplm_plugin::XPLM_MSG_RELEASE_PLANES,
            Self::FmodBankLoaded => xplm_oxide_sys::xplm_plugin::XPLM_MSG_FMOD_BANK_LOADED,
            Self::FmodBankUnloading => xplm_oxide_sys::xplm_plugin::XPLM_MSG_FMOD_BANK_UNLOADING,
            Self::DatarefsAdded => xplm_oxide_sys::xplm_plugin::XPLM_MSG_DATAREFS_ADDED,
            #[cfg(feature = "xplm430")]
            Self::WeatherDelivered { .. } => {
                xplm_oxide_sys::xplm_plugin::XPLM_MSG_WEATHER_DELIVERED
            }
            #[cfg(feature = "xplm440")]
            Self::ProLicenseChanged(_) => xplm_oxide_sys::xplm_plugin::XPLM_MSG_PRO_LICENSE_CHANGED,
        }
    }
}

/// Send a message to another plugin, or to every plugin.
///
/// X-Plane passes `message` and `parameter` to the receiver's `XPluginReceiveMessage`
/// (`Plugin::plugin_receive_message`, as [`PluginMessage`](crate::plugin::PluginMessage)).
///
/// - `plugin_id`: the receiver, or `XPLM_NO_PLUGIN_ID` to send to every enabled plugin with a
///   message handler.
/// - `message`: plugin-defined messages must be above `0x00FF_FFFF`; lower values are reserved
///   for X-Plane's own messages.
/// - `parameter`: lent to the receivers for the call. They get a pointer to the caller's `T` (or
///   null for `None`) and must cast it back to the type the two plugins agreed on. Delivery is
///   synchronous: every receiver has run before this returns (checked by the test bench), so the
///   pointer is valid while they run, and only then. Nothing is copied or allocated.
///
/// Sending to this plugin from inside one of its own callbacks reaches `plugin_receive_message`
/// while the plugin struct is in use, so that message is logged and dropped
/// (`StateError::Busy`).
///
/// Main thread only.
///
/// # Examples
///
/// ```no_run
/// use xplm_oxide::prelude::*;
///
/// // A message the two plugins agreed on: "add your count to this".
/// const ADD_YOUR_COUNT: u32 = 0x0100_0001;
///
/// let receiver = find_plugin_by_signature("com.example.counter");
/// let mut total: i32 = 0;
/// send_plugin_message(receiver, ADD_YOUR_COUNT, Some(&mut total));
/// // The receiver has run, and may have changed `total`.
/// ```
pub fn send_plugin_message<T>(plugin_id: XPLMPluginID, message: u32, parameter: Option<&mut T>) {
    let param = parameter.map_or(::core::ptr::null_mut(), |value| {
        ::core::ptr::from_mut(value).cast::<::core::ffi::c_void>()
    });

    // SAFETY: `param` is null or points to the caller's `T`, borrowed mutably for this call, so
    // it stays valid while X-Plane delivers the message (synchronously, before returning).
    unsafe {
        // Message IDs are bit patterns (the SDK reserves ranges by high bits), so reinterpret
        // rather than range-check them.
        xplm_oxide_sys::xplm_plugin::XPLMSendMessageToPlugin(
            plugin_id,
            message.cast_signed(),
            param,
        );
    };
}

// ====================================================================================================
// Features API

/// Feature Flags for the X-Plane Plugin System
///
/// See [XPLMPlugin API Reference](https://developer.x-plane.com/sdk/XPLMPlugin/) for more
/// details on the exact behavior and usage of each feature flag.
pub enum XPLMFeature {
    /// `XPLM_WANTS_REFLECTIONS`: draw callbacks are also called for the reflection and shadow
    /// passes.
    WantsReflections,
    /// `XPLM_USE_NATIVE_PATHS`: file paths use the OS's native format (on by default, see
    /// `#[xplm_plugin]`).
    UseNativePaths,
    /// `XPLM_USE_NATIVE_WIDGET_WINDOWS`: widget trees use modern X-Plane windows (UI scaling,
    /// VR) instead of legacy ones.
    UseNativeWidgetWindows,
    /// `XPLM_WANTS_DATAREF_NOTIFICATIONS`: receive `DatarefsAdded` messages.
    WantsDatarefNotifications,
}

impl XPLMFeature {
    /// Returns the `&str` representation of the feature flag.
    #[must_use]
    pub fn as_str(&self) -> &str {
        match self {
            XPLMFeature::WantsReflections => "XPLM_WANTS_REFLECTIONS",
            XPLMFeature::UseNativePaths => "XPLM_USE_NATIVE_PATHS",
            XPLMFeature::UseNativeWidgetWindows => "XPLM_USE_NATIVE_WIDGET_WINDOWS",
            XPLMFeature::WantsDatarefNotifications => "XPLM_WANTS_DATAREF_NOTIFICATIONS",
        }
    }

    /// The feature's name as a C string, for the SDK calls. (`'static`, so nothing is
    /// allocated or leaked per call.)
    fn c_name(&self) -> &'static CStr {
        match self {
            XPLMFeature::WantsReflections => c"XPLM_WANTS_REFLECTIONS",
            XPLMFeature::UseNativePaths => c"XPLM_USE_NATIVE_PATHS",
            XPLMFeature::UseNativeWidgetWindows => c"XPLM_USE_NATIVE_WIDGET_WINDOWS",
            XPLMFeature::WantsDatarefNotifications => c"XPLM_WANTS_DATAREF_NOTIFICATIONS",
        }
    }

    /// Does this version of X-Plane's XPLM support a given feature flag.
    ///
    /// # Return
    /// `true` if the feature is supported, `false` otherwise.
    #[must_use]
    pub fn is_supported(&self) -> bool {
        // SAFETY: a `'static` NUL-terminated name.
        let is_supported =
            unsafe { xplm_oxide_sys::xplm_plugin::XPLMHasFeature(self.c_name().as_ptr()) };
        is_supported != 0
    }

    /// Checks if a feature is enabled.
    ///
    /// # Return
    /// `Ok(true)` if the feature is enabled, `Ok(false)` otherwise.
    /// `Err("Feature not supported")` if the feature is not supported.
    ///
    /// # Note
    /// It is an error to call this on a feature that is not supported. Therefore, this function calls `is_supported()`
    /// internally to ensure the feature is supported before checking if it is enabled.
    ///
    /// # Errors
    ///
    /// Returns an error if the running X-Plane does not support this feature (see [`XPLMFeature::is_supported`]).
    pub fn is_enabled(&self) -> Result<bool, &'static str> {
        if !self.is_supported() {
            return Err("Feature not supported");
        }
        // SAFETY: a `'static` NUL-terminated name, of a feature this X-Plane supports (checked
        // above, as the header requires).
        let is_enabled =
            unsafe { xplm_oxide_sys::xplm_plugin::XPLMIsFeatureEnabled(self.c_name().as_ptr()) };
        Ok(is_enabled != 0)
    }

    /// Enable or disable a feature.
    ///
    /// # Arguments
    /// * `enable` - `true` to enable the feature, `false` to disable it.
    ///
    /// # Return
    /// `Ok(())` if the operation was successful.
    /// `Err("Feature not supported")` if the feature is not supported.
    ///
    /// # Note
    /// It is an error to call this on a feature that is not supported. Therefore, this function calls `is_supported()`
    /// internally to ensure the feature is supported before attempting to enable or disable it.
    ///
    /// # Errors
    ///
    /// Returns an error if the running X-Plane does not support this feature (see [`XPLMFeature::is_supported`]).
    pub fn set_enabled(&self, enable: bool) -> Result<(), &'static str> {
        if !self.is_supported() {
            return Err("Feature not supported");
        }
        // SAFETY: a `'static` NUL-terminated name, of a feature this X-Plane supports (checked
        // above, as the header requires).
        unsafe {
            xplm_oxide_sys::xplm_plugin::XPLMEnableFeature(
                self.c_name().as_ptr(),
                i32::from(enable),
            );
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plugin_folder_is_two_levels_above_the_xpl() {
        use std::path::{Path, PathBuf};
        let xpl = Path::new("/home/pilot/X-Plane 12/Resources/plugins/demo/lin_x64/demo.xpl");
        assert_eq!(
            folder_of_plugin_file(xpl),
            Some(PathBuf::from(
                "/home/pilot/X-Plane 12/Resources/plugins/demo"
            ))
        );
        assert_eq!(folder_of_plugin_file(Path::new("demo.xpl")), None);
    }

    /// X-Plane's numeric parameter, bit-cast to a pointer as X-Plane passes it.
    fn parameter(number: usize) -> *mut ::core::ffi::c_void {
        std::ptr::without_provenance_mut(number)
    }

    #[test]
    fn plane_messages_carry_the_plane_index() {
        let loaded = XPLMMessage::from_raw(
            xplm_oxide_sys::xplm_plugin::XPLM_MSG_PLANE_LOADED,
            parameter(2),
        );
        assert_eq!(loaded, Some(XPLMMessage::PlaneLoaded(2)));
        assert_eq!(
            loaded.map(|message| message.as_raw()),
            Some(xplm_oxide_sys::xplm_plugin::XPLM_MSG_PLANE_LOADED)
        );
    }

    #[test]
    fn datarefs_added_ignores_its_pointer() {
        // The parameter points to X-Plane's count; decoding never reads it.
        let message = xplm_oxide_sys::xplm_plugin::XPLM_MSG_DATAREFS_ADDED;
        assert_eq!(
            XPLMMessage::from_raw(message, parameter(0x1_6B4A_1F00)),
            Some(XPLMMessage::DatarefsAdded)
        );
        assert_eq!(XPLMMessage::DatarefsAdded.as_raw(), message);
    }

    #[test]
    fn plugin_defined_messages_are_not_xplanes() {
        assert_eq!(XPLMMessage::from_raw(0x0100_0000, parameter(0)), None);
    }

    #[cfg(feature = "xplm430")]
    #[test]
    fn weather_delivered_says_whether_it_was_sync() {
        let message = xplm_oxide_sys::xplm_plugin::XPLM_MSG_WEATHER_DELIVERED;
        assert_eq!(
            XPLMMessage::from_raw(message, parameter(0)),
            Some(XPLMMessage::WeatherDelivered { sync: false })
        );
        assert_eq!(
            XPLMMessage::from_raw(message, parameter(1)),
            Some(XPLMMessage::WeatherDelivered { sync: true })
        );
        assert_eq!(
            XPLMMessage::WeatherDelivered { sync: true }.as_raw(),
            message
        );
    }

    #[cfg(feature = "xplm440")]
    #[test]
    fn pro_license_changed_carries_the_new_status() {
        let message = xplm_oxide_sys::xplm_plugin::XPLM_MSG_PRO_LICENSE_CHANGED;
        // X-Plane bit-casts the status into the parameter: 0 Unknown, 1 NotLicensed, 2 Licensed.
        let decoded = [0, 1, 2].map(|raw| XPLMMessage::from_raw(message, parameter(raw)));
        assert_eq!(
            decoded,
            [
                Some(XPLMMessage::ProLicenseChanged(ProLicenseStatus::Unknown)),
                Some(XPLMMessage::ProLicenseChanged(
                    ProLicenseStatus::NotLicensed
                )),
                Some(XPLMMessage::ProLicenseChanged(ProLicenseStatus::Licensed)),
            ]
        );
        assert_eq!(
            XPLMMessage::ProLicenseChanged(ProLicenseStatus::Licensed).as_raw(),
            message
        );
    }

    #[cfg(feature = "xplm440")]
    #[test]
    fn pro_license_changed_with_an_unknown_status_is_not_decoded() {
        let message = xplm_oxide_sys::xplm_plugin::XPLM_MSG_PRO_LICENSE_CHANGED;
        assert_eq!(XPLMMessage::from_raw(message, parameter(3)), None);
    }
}
