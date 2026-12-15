//! Utility functionality outside of the X-Plane SDK.

use core::ffi::{c_char, c_int};
use std::cell::RefCell;
use std::ffi::{CStr, CString};
use std::fs::OpenOptions;
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::ptr::NonNull;
use std::sync::mpsc::{self, Receiver, SyncSender, sync_channel};
use std::sync::{Mutex, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::Duration;

// ==================================
// Functionality for Message Logging
// ==================================

/// Choose which log file(s) should receive a log message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogDestination {
    /// Send only to X-Plane's log.txt using `XPLMDebugString`.
    XPlane,
    /// Send only to the plugin-specific log file.
    PluginFile,
    /// Send to both X-Plane log.txt and the plugin log file.
    Both,
}

/// Runtime configuration for the plugin logger.
#[derive(Debug, Clone)]
pub struct LoggerConfig {
    /// Where the plugin's own log file goes; `None` logs only to X-Plane's `Log.txt`.
    ///
    /// A relative path is relative to X-Plane's working folder, the X-Plane folder itself (next
    /// to `Log.txt`).
    pub plugin_log_path: Option<PathBuf>,
    /// How many log lines can wait for the file-writing thread. When it's full, further lines
    /// are dropped from the file (never blocking the sim); they still reach `Log.txt` if sent
    /// there. Must be more than 0.
    pub queue_capacity: usize,
}

impl LoggerConfig {
    /// The default `queue_capacity`.
    pub const DEFAULT_QUEUE_CAPACITY: usize = 2048;

    /// Build a default config with a plugin-specific filename based on signature.
    ///
    /// The file is `<signature>_plugin_log.txt` in the X-Plane folder (next to `Log.txt`), with
    /// every character other than letters, digits, `-`, `_` and `.` changed to `_`.
    /// `#[xplm_plugin]` sets this up before `plugin_start`, so it's where `log!` and
    /// `log_plugin!` write.
    #[must_use]
    pub fn for_plugin_signature(plugin_signature: &str) -> Self {
        let sanitized = sanitize_for_filename(plugin_signature);
        let filename = format!("{sanitized}_plugin_log.txt");

        Self {
            plugin_log_path: Some(PathBuf::from(filename)),
            queue_capacity: Self::DEFAULT_QUEUE_CAPACITY,
        }
    }

    /// Build a config that only logs to X-Plane log.txt.
    #[must_use]
    pub fn xplane_only() -> Self {
        Self {
            plugin_log_path: None,
            queue_capacity: Self::DEFAULT_QUEUE_CAPACITY,
        }
    }
}

impl Default for LoggerConfig {
    fn default() -> Self {
        Self {
            plugin_log_path: Some(PathBuf::from("plugin_log.txt")),
            queue_capacity: Self::DEFAULT_QUEUE_CAPACITY,
        }
    }
}

struct FileLogger {
    tx: SyncSender<WorkerMsg>,
    worker: JoinHandle<()>,
}

struct LoggerState {
    file_logger: Option<FileLogger>,
}

enum WorkerMsg {
    Log(String),
    Flush(mpsc::Sender<()>),
    Shutdown(mpsc::Sender<()>),
}

static LOGGER_STATE: OnceLock<Mutex<LoggerState>> = OnceLock::new();

fn logger_state() -> &'static Mutex<LoggerState> {
    LOGGER_STATE.get_or_init(|| Mutex::new(LoggerState { file_logger: None }))
}

/// Convert a length, count or index the plugin owns to a C `int` for X-Plane, saturating at
/// `c_int::MAX` instead of wrapping.
///
/// Saturating is safe for these values because it can only ever *under*-report: X-Plane is told
/// about fewer elements (or a smaller buffer) than really exist, never more. In practice nothing
/// the plugin owns gets near `c_int::MAX` anyway.
pub(crate) fn len_to_c_int(len: usize) -> c_int {
    c_int::try_from(len).unwrap_or(c_int::MAX)
}

/// The size of `T` as a C `int`, for the `structSize` fields of XPLM structs.
pub(crate) fn struct_size<T>() -> c_int {
    len_to_c_int(core::mem::size_of::<T>())
}

// ==================================
// Panic safety at the FFI boundary
// ==================================

/// Run `callback`, catching any panic so it can never unwind into X-Plane, and return its result.
///
/// A panic is logged (naming `context`, e.g. `"flight loop"`) and `fallback` is returned instead.
/// Every `extern "C"` function the crate gives X-Plane goes through this: since Rust 1.81 a panic
/// that reaches an `extern "C"` boundary aborts the process, which would take X-Plane down.
///
/// Public only so the plugin macros can call it from the plugin's crate.
#[doc(hidden)]
pub fn catch_panic<R>(context: &str, fallback: R, callback: impl FnOnce() -> R) -> R {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(callback)) {
        Ok(result) => result,
        Err(payload) => {
            let message = payload
                .downcast_ref::<&str>()
                .map(|message| (*message).to_owned())
                .or_else(|| payload.downcast_ref::<String>().cloned())
                .unwrap_or_default();
            log(&format!(
                "[xplm-oxide] panic in {context} callback, caught at the X-Plane boundary: {message}\n"
            ));
            fallback
        }
    }
}

/// Free callback state that was given to X-Plane as a refcon, unless one of its callbacks is
/// running right now.
///
/// Call it at the end of a handle's `Drop`, once X-Plane has been told to stop calling the
/// callbacks (window destroyed, camera released, data unshared). If the state is borrowed, the
/// handle is being dropped from inside one of its own callbacks: freeing the state would pull the
/// closure out from under itself, so it's leaked instead, and a log line names `owner` (e.g.
/// `"Window"`).
///
/// Returns whether the state was freed.
///
/// # Safety
///
/// `state` must come from `Box::into_raw` or `Box::leak` of a `Box<RefCell<T>>`, must not have
/// been freed already, and X-Plane must no longer call the callbacks that use it.
pub(crate) unsafe fn free_callback_state<T>(state: NonNull<RefCell<T>>, owner: &str) -> bool {
    // SAFETY: passed on from the caller, whose guarantees are the same.
    unsafe { free_unless_in_use(state, |cell| cell.try_borrow_mut().is_err(), owner) }
}

/// [`free_callback_state`] for state that isn't a single `RefCell`: `in_use` says whether one of
/// its callbacks is running right now (e.g. a `RefCell` field is borrowed). Frees the box if not;
/// leaks it with a log line naming `owner` if so.
///
/// Returns whether the state was freed.
///
/// # Safety
///
/// `state` must come from `Box::into_raw` or `Box::leak`, must not have been freed already, and
/// X-Plane must no longer call the callbacks that use it.
pub(crate) unsafe fn free_unless_in_use<T>(
    state: NonNull<T>,
    in_use: impl FnOnce(&T) -> bool,
    owner: &str,
) -> bool {
    // SAFETY: the caller guarantees `state` is a live box.
    if in_use(unsafe { state.as_ref() }) {
        log(&format!(
            "[xplm-oxide] {owner} dropped inside its own callback; its callback state was leaked\n"
        ));
        false
    } else {
        // SAFETY: a live box (caller's guarantee) that no callback is using, and X-Plane no longer
        // calls into it.
        drop(unsafe { Box::from_raw(state.as_ptr()) });
        true
    }
}

/// Read a NUL-terminated C string out of a fixed buffer, lossily converting it to UTF-8.
///
/// Reads up to the first NUL, or the whole buffer if it is not terminated. Use this for buffers
/// X-Plane fills in, which are padded with NULs after the string.
pub(crate) fn c_buf_to_string(buf: &[c_char]) -> String {
    let bytes: Vec<u8> = buf
        .iter()
        .map(|c| {
            let [b] = c.to_ne_bytes();
            b
        })
        .take_while(|&b| b != 0)
        .collect();
    String::from_utf8_lossy(&bytes).into_owned()
}

/// Writes a `CStr` into a C-style buffer expected by X-Plane.
///
/// This function is used to write any `CStr` into the output buffers
/// provided by X-Plane in the `XPluginStart` function. It
/// ensures that the string is properly null-terminated and
/// does not exceed the buffer size expected by X-Plane (256 bytes): longer text is cut to
/// 255 bytes and a NUL.
///
/// # Safety
///
/// The caller must ensure that `dst` points to a valid, writable buffer of at least 256 bytes.
///
/// # Example
///
/// ```no_run
/// use std::os::raw::c_char;
/// use xplm_oxide::write_c_buffer;
///
/// let text = c"Hello, X-Plane!";
/// let mut buffer: [c_char; 256] = [0; 256];
/// // SAFETY: `buffer` holds 256 bytes, more than the text and its NUL.
/// unsafe {
///     write_c_buffer(buffer.as_mut_ptr(), text);
/// }
/// ```
pub unsafe fn write_c_buffer(dst: *mut c_char, text: &CStr) {
    /// The longest text that fits X-Plane's 256-byte buffers, leaving a byte for the NUL.
    const MAX_TEXT_LEN: usize = 255;
    let bytes = text.to_bytes();
    let len = bytes.len().min(MAX_TEXT_LEN);
    // SAFETY: `dst` has at least 256 writable bytes (the caller's guarantee), and at most 255
    // are copied, then one NUL written at `len` (≤ 255); `text` is a different allocation.
    unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr().cast::<c_char>(), dst, len);
        dst.add(len).write(0);
    }
}

/// Initialize or reinitialize the plugin logger.
///
/// If a file logger is already running, it is shut down and replaced.
///
/// # Errors
///
/// - [`io::ErrorKind::InvalidInput`] if `config.queue_capacity` is 0.
/// - Any I/O error from opening the plugin log file at `config.plugin_log_path`.
/// - An [`io::ErrorKind::Other`] error if the logger's internal lock is poisoned.
pub fn init_logger(config: &LoggerConfig) -> io::Result<()> {
    if config.queue_capacity == 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "queue_capacity must be greater than 0",
        ));
    }

    let file_logger = if let Some(path) = &config.plugin_log_path {
        Some(spawn_file_logger(path, config.queue_capacity)?)
    } else {
        None
    };

    // Acquire the logger state lock before modifying the file logger.
    // Error handling is done using map_err to convert the poisoned lock error into an io::Error.
    let mut state = logger_state()
        .lock()
        .map_err(|e| io::Error::other(format!("failed to acquire logger state lock: {e}")))?;

    if let Some(existing) = state.file_logger.take() {
        drop(state);
        shutdown_file_logger(existing, Duration::from_millis(500));
        state = logger_state()
            .lock()
            .map_err(|e| io::Error::other(format!("failed to acquire logger state lock: {e}")))?;
    }

    state.file_logger = file_logger;
    Ok(())
}

/// Convenience initializer that derives the plugin file path from plugin signature.
///
/// # Errors
///
/// Returns the same errors as [`init_logger`], most likely an I/O error opening the plugin log file.
pub fn init_default_plugin_logger(plugin_signature: &str) -> io::Result<()> {
    init_logger(&LoggerConfig::for_plugin_signature(plugin_signature))
}

/// Log to a message to both the X-Plane log.txt and the plugin log file.
pub fn log(msg: &str) {
    log_to(LogDestination::Both, msg);
}

/// Log to a specific destination
///
/// Logs a message to either:
/// - X-Plane log.txt only
/// - Plugin-specific log file
/// - Both log files
pub fn log_to(destination: LogDestination, msg: &str) {
    use jiff::ZonedDateTime;

    let msg = format!(
        "{} {}",
        ZonedDateTime::now().strftime("%Y-%m-%d %H:%M:%S"),
        msg
    );

    if matches!(destination, LogDestination::XPlane | LogDestination::Both) {
        xplane_log(&msg);
    }

    if matches!(
        destination,
        LogDestination::PluginFile | LogDestination::Both
    ) {
        enqueue_plugin_file_log(&msg);
    }
}

/// Explicit log helper for X-Plane log.txt only.
pub fn xplane_log(msg: &str) {
    let sanitized = sanitize_for_c_string(msg);
    let c_msg = CString::new(sanitized).unwrap_or_default();
    // SAFETY: `c_msg` is NUL-terminated and outlives the call.
    unsafe {
        xplm_oxide_sys::xplm_utilities::XPLMDebugString(c_msg.as_ptr());
    }
}

/// Explicit log helper for plugin file only.
pub fn plugin_file_log(msg: &str) {
    enqueue_plugin_file_log(msg);
}

/// Flush pending plugin-file logs and stop the file logger thread.
pub fn shutdown_plugin_logger(flush_timeout: Duration) {
    let _ = flush_plugin_logger(flush_timeout);

    let file_logger = {
        let mut state = logger_state().lock();
        match state {
            Ok(ref mut state) => state.file_logger.take(),
            Err(_) => None,
        }
    };

    if let Some(file_logger) = file_logger {
        shutdown_file_logger(file_logger, flush_timeout);
    }
}

/// Request a bounded flush of the plugin file queue.
///
/// Returns true if the worker acknowledged the flush before timeout.
#[must_use]
pub fn flush_plugin_logger(timeout: Duration) -> bool {
    let tx = {
        let state = logger_state().lock();
        match state {
            Ok(state) => state.file_logger.as_ref().map(|fl| fl.tx.clone()),
            Err(_) => None,
        }
    };

    let Some(tx) = tx else {
        return true;
    };

    let (ack_tx, ack_rx) = mpsc::channel();
    if tx.send(WorkerMsg::Flush(ack_tx)).is_err() {
        return false;
    }

    ack_rx.recv_timeout(timeout).is_ok()
}

/// Backward-compatible log entry point.
///
/// This now logs to the configured default destination.
pub fn log_msg(msg: &str) {
    log(msg);
}

fn enqueue_plugin_file_log(msg: &str) {
    let line = ensure_trailing_newline(msg);

    let tx = {
        let state = logger_state().lock();
        match state {
            Ok(state) => state.file_logger.as_ref().map(|fl| fl.tx.clone()),
            Err(_) => None,
        }
    };

    let Some(tx) = tx else {
        return;
    };

    // Ignore failures: when the queue is full the line is dropped, to keep producer-side calls
    // non-blocking; when the worker has gone away there is nowhere to write it.
    let _ = tx.try_send(WorkerMsg::Log(line));
}

fn shutdown_file_logger(file_logger: FileLogger, flush_timeout: Duration) {
    let (ack_tx, ack_rx) = mpsc::channel();

    let _ = file_logger.tx.send(WorkerMsg::Shutdown(ack_tx));
    let _ = ack_rx.recv_timeout(flush_timeout);
    let _ = file_logger.worker.join();
}

fn spawn_file_logger(path: &Path, queue_capacity: usize) -> io::Result<FileLogger> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)?;
    }

    let file = OpenOptions::new().create(true).append(true).open(path)?;
    let (tx, rx) = sync_channel(queue_capacity);

    let worker = thread::spawn(move || file_logger_worker(file, &rx));
    Ok(FileLogger { tx, worker })
}

fn file_logger_worker(file: std::fs::File, rx: &Receiver<WorkerMsg>) {
    let mut writer = BufWriter::new(file);

    loop {
        match rx.recv() {
            Ok(WorkerMsg::Log(line)) => {
                let _ = writer.write_all(line.as_bytes());

                while let Ok(msg) = rx.try_recv() {
                    match msg {
                        WorkerMsg::Log(next_line) => {
                            let _ = writer.write_all(next_line.as_bytes());
                        }
                        WorkerMsg::Flush(ack) => {
                            let _ = writer.flush();
                            let _ = ack.send(());
                        }
                        WorkerMsg::Shutdown(ack) => {
                            let _ = writer.flush();
                            let _ = ack.send(());
                            return;
                        }
                    }
                }

                // Keep plugin log file up to date even if the plugin never shuts down.
                let _ = writer.flush();
            }
            Ok(WorkerMsg::Flush(ack)) => {
                let _ = writer.flush();
                let _ = ack.send(());
            }
            Ok(WorkerMsg::Shutdown(ack)) => {
                let _ = writer.flush();
                let _ = ack.send(());
                return;
            }
            Err(_) => {
                let _ = writer.flush();
                return;
            }
        }
    }
}

/// Sanitize a string for use in a C string context.
///
/// Specifically, this function removes any null characters from the string, as they would
/// prematurely terminate a C string. Aditionally, it appends a newline character to the end
/// of the string if one is not already present.
fn sanitize_for_c_string(s: &str) -> String {
    format!("{}\n", s.replace('\0', ""))
}

fn ensure_trailing_newline(s: &str) -> String {
    if s.ends_with('\n') {
        s.to_owned()
    } else {
        format!("{s}\n")
    }
}

fn sanitize_for_filename(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' || ch == '.' {
            out.push(ch);
        } else {
            out.push('_');
        }
    }

    if out.is_empty() {
        "plugin".to_owned()
    } else {
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catch_panic_returns_the_callback_result() {
        // The panic path logs through X-Plane, so it is tested in the sim (test bench).
        assert_eq!(catch_panic("test", 0, || 42), 42);
    }

    #[test]
    fn long_text_is_cut_to_fit_the_256_byte_buffer() {
        // A 256-byte buffer followed by bytes that must stay untouched.
        const GUARD: c_char = 0x55;
        let mut memory: [c_char; 300] = [GUARD; 300];
        let text = CString::new("x".repeat(299)).unwrap_or_default();

        // SAFETY: `memory` has the 256 bytes the function may write to.
        unsafe { write_c_buffer(memory.as_mut_ptr(), &text) };

        let (buffer, beyond) = memory.split_at(256);
        assert_eq!(c_buf_to_string(buffer), "x".repeat(255));
        assert_eq!(buffer.last(), Some(&0));
        assert!(beyond.iter().all(|&byte| byte == GUARD));
    }
}
