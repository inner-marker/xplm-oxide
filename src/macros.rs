//! The logging macros: `log!`, `log_xplane!`, `log_plugin!`, `log_to!`, `dbg_xp!` and
//! `dbg_xp_msg!`.
//!
//! A plugin's entry points come from the `#[xplm_plugin(...)]` attribute (`xplm-oxide-macro`).

/// Log using the plugin's configured default destination.
///
/// The default is both X-Plane's `Log.txt` and the plugin's own log file,
/// `<signature>_plugin_log.txt` in the X-Plane folder (see
/// [`LoggerConfig::for_plugin_signature`](crate::utils::LoggerConfig::for_plugin_signature)).
/// An author can change it.
#[macro_export]
macro_rules! log {
    ($($arg:tt)*) => {
        $crate::utils::log(&format!($($arg)*));
    };
}

/// Log only to X-Plane's log.txt.
#[macro_export]
macro_rules! log_xplane {
    ($($arg:tt)*) => {
        $crate::utils::xplane_log(&format!($($arg)*));
    };
}

/// Log only to the plugin-specific file.
#[macro_export]
macro_rules! log_plugin {
    ($($arg:tt)*) => {
        $crate::utils::plugin_file_log(&format!($($arg)*));
    };
}

/// Log to a specific destination.
#[macro_export]
macro_rules! log_to {
    ($destination:expr, $msg:expr) => {
        $crate::utils::log_to($destination, &$msg.to_string())
    };
    ($destination:expr, $fmt:expr, $($arg:tt)*) => {
        $crate::utils::log_to($destination, &format!($fmt, $($arg)*))
    };
}

/// X-Plane's version of `dbg!()`: logs a formatted message with the plugin's name, file and line.
///
/// Logs to the plugin's own log file and to X-Plane's `Log.txt`.
///
/// Only in debug builds: in release builds (without `debug_assertions`) it does nothing, and its
/// arguments aren't evaluated.
///
/// # Arguments
/// - A format string and its arguments, as for `format!()`.
///
/// # Example
/// ```ignore
/// let some_variable = 42;
/// dbg_xp!("This is a variable: {}", some_variable);
/// // Logs something like:
/// // [my_plugin][plugin.rs:Line 123] This is a variable: 42
/// ```
#[macro_export]
macro_rules! dbg_xp {
    ($($arg:tt)*) => {
        // A constant condition: release builds compile the block away, without warnings about
        // values used only here.
        if cfg!(debug_assertions) {
            let plugin_info = $crate::plugin_info();
            let location = format!("[{}][{}:Line {}]", plugin_info.0, file!(), line!());
            let message = format!($($arg)*);
            $crate::utils::log_to($crate::utils::LogDestination::Both, &format!("{} {}\n", location, message));
        }
    };
}

/// X-Plane's version of `dbg!()` for a plain message: logs it with the plugin's name, file and
/// line.
///
/// Logs to the plugin's own log file and to X-Plane's `Log.txt`.
///
/// Only in debug builds: in release builds (without `debug_assertions`) it does nothing.
///
/// # Arguments
/// - A string literal (it's used as a format string, so it can't be a `String` or `&str`
///   variable).
///
/// # Example
/// ```ignore
/// dbg_xp_msg!("This is a message");
/// // Logs something like:
/// // [my_plugin][plugin.rs:Line 123] This is a message
/// ```
#[macro_export]
macro_rules! dbg_xp_msg {
    ($($arg:tt)*) => {
        // A constant condition: release builds compile the block away, without warnings about
        // values used only here.
        if cfg!(debug_assertions) {
            let plugin_info = $crate::plugin_info();
            let location = format!("[{}][{}:Line {}]", plugin_info.0, file!(), line!());
            let message = format!($($arg)*);
            $crate::utils::log_to($crate::utils::LogDestination::Both, &format!("{} {}\n", location, message));
        }
    };
}
