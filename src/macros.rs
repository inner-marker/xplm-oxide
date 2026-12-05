//! The logging macros: `log!`, `log_xplane!`, `log_plugin!`, `log_to!`, `dbg_xp!` and
//! `dbg_xp_msg!`.
//!
//! A plugin's entry points come from the `#[xplm_plugin(...)]` attribute (`xplm-oxide-macro`).

/// Log using the plugin's configured default destination.
///
/// By default, the default is Both. An author can change this.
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

/// X-Plane Plugin implimentation of dbg!() macro.
///
/// Logs a message to the plugin-specific log file and to X-Plane's log.txt.
///
/// This macro is only called in debug builds. In release builds, it does nothing.
///
/// # Arguements
/// - `String` or `&str` message to log. Can use format!() style formatting.
/// - variable name: can be included in the message using `{}` formatting.
///
/// # Example
/// ```ignore
/// let some_variable = 42;
/// dbg_xp!("This is a variable: {}", some_variable);
/// // Logs something like:
/// // [my_plugin][plugin.rs:Line 123] This is a variable: some_variable = 42
/// ```
#[macro_export]
macro_rules! dbg_xp {
    ($($arg:tt)*) => {
        // #[cfg(debug_assertions)]
        {
            let plugin_info = $crate::plugin_info();
            let location = format!("[{}][{}:Line {}]", plugin_info.0, file!(), line!());
            let message = format!($($arg)*);
            $crate::utils::log_to($crate::utils::LogDestination::Both, &format!("{} {}\n", location, message));
        }
    };
}

/// X-Plane Plugin implimentation of dbg!() macro, but with no variable.
///
/// Logs a message to the plugin-specific log file and to X-Plane's log.txt.
///
/// This macro is only called in debug builds. In release builds, it does nothing.
///
/// # Arguements
/// - `String` or `&str` message to log. Can use format!() style formatting.
///   - **NOTE:** The arguement must be a string literal. It __cannot__ be a `format!()`, `String`, or `&str` variable.  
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
        // #[cfg(debug_assertions)]
        {
            let plugin_info = $crate::plugin_info();
            let location = format!("[{}][{}:Line {}]", plugin_info.0, file!(), line!());
            let message = format!($($arg)*);
            $crate::utils::log_to($crate::utils::LogDestination::Both, &format!("{} {}\n", location, message));
        }
    };
}
