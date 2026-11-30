//! Safe wrappers around X-Plane flight loop processing APIs.
//!
//! This module provides safe Rust wrappers for:
//! - `XPLMFlightLoopPhaseType`
//! - `XPLMFlightLoopID`
//! - `XPLMFlightLoop_f`
//! - `XPLMCreateFlightLoop_t`
//! - `XPLMCreateFlightLoop`
//! - `XPLMDestroyFlightLoop`
//! - `XPLMScheduleFlightLoop`
//!
//! The following legacy APIs are not wrapped:
//! - `XPLMRegisterFlightLoopCallback`
//! - `XPLMUnregisterFlightLoopCallback`
//! - `XPLMSetFlightLoopCallbackInterval`
//! - `XPLMGetCycleNumber`
//! - `XPLMGetElapsedTime`
//!
//! # Examples
//!
//! See the `examples/ex2_flight_loop.rs` example for a complete demonstration of flight loop usage.
//!
//! Also, see the xplm-oxide-book (work-in-progress) for a more detailed explanation of flight loops and their usage in X-Plane plugins.

use core::ffi::c_void;

use xplm_oxide_sys::xplm_processing as xplmprocessing;

type FlightLoopCallback = dyn FnMut(f32, f32, i32) -> f32 + 'static;
type FlightLoopCallbackBox = Box<FlightLoopCallback>;

/// Specifies whether a flight loop callback runs before or after the flight model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlightLoopPhase {
    /// Run callback before X-Plane integrates the flight model.
    BeforeFlightModel,
    /// Run callback after X-Plane integrates the flight model.
    AfterFlightModel,
}

impl FlightLoopPhase {
    fn as_raw(self) -> xplmprocessing::XPLMFlightLoopPhaseType {
        match self {
            Self::BeforeFlightModel => {
                xplmprocessing::xplm_FlightLoop_Phase_BeforeFlightModel.cast_signed()
            }
            Self::AfterFlightModel => {
                xplmprocessing::xplm_FlightLoop_Phase_AfterFlightModel.cast_signed()
            }
        }
    }
}

/// Error returned when a flight loop cannot be created.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlightLoopCreateError {
    /// X-Plane returned a null flight loop identifier.
    CreateFailed,
}

impl core::fmt::Display for FlightLoopCreateError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::CreateFailed => f.write_str("XPLMCreateFlightLoop returned null"),
        }
    }
}

impl std::error::Error for FlightLoopCreateError {}

/// Owned handle to a flight loop callback registered with X-Plane.
///
/// Dropping this handle destroys the underlying X-Plane callback and frees
/// callback state.
///
/// `FlightLoop` callbacks return a `f32` that controls when X-Plane calls them again:
/// - `0.0`: deactivate callback.
/// - `> 0.0` (positive): run again after this many seconds.
/// - `< 0.0` (negative): run again after this many flight loops.
#[derive(Debug)]
pub struct FlightLoop {
    id: xplmprocessing::XPLMFlightLoopID,
    callback_refcon: *mut c_void,
}

impl FlightLoop {
    /// Create a new flight loop callback from a closure.
    ///
    /// The callback return value controls when X-Plane runs it again:
    /// - `0.0`: deactivate callback.
    /// - `> 0.0`: run again after this many seconds.
    /// - `< 0.0`: run again after this many flight loops.
    ///
    /// If the callback panics, the panic is caught and logged, and the flight loop is deactivated
    /// (as if it returned `0.0`). Schedule it again to restart it.
    ///
    /// # Example
    ///
    /// ```ignore
    /// let flight_loop = FlightLoop::create(
    ///     FlightLoopPhase::AfterFlightModel,
    ///     |elapsed_since_last_call, elapsed_since_any_loop, counter| {
    ///         log_msg(&format!("Flight loop callback called, counter: {}\n", counter));
    ///         5.0 // next call in 5 seconds
    ///     },
    /// ).expect("Failed to create flight loop callback");
    /// ```
    ///
    /// # Errors
    ///
    /// Returns [`FlightLoopCreateError::CreateFailed`] if X-Plane does not return a flight loop ID.
    pub fn create<F>(phase: FlightLoopPhase, callback: F) -> Result<Self, FlightLoopCreateError>
    where
        F: FnMut(f32, f32, i32) -> f32 + 'static,
    {
        let callback_box: FlightLoopCallbackBox = Box::new(callback);
        let callback_refcon = Box::into_raw(Box::new(callback_box)).cast::<c_void>();

        let mut params = xplmprocessing::XPLMCreateFlightLoop_t {
            structSize: crate::utils::struct_size::<xplmprocessing::XPLMCreateFlightLoop_t>(),
            phase: phase.as_raw(),
            callbackFunc: Some(flight_loop_trampoline),
            refcon: callback_refcon,
        };

        let id = unsafe { xplmprocessing::XPLMCreateFlightLoop(&raw mut params) };
        if id.is_null() {
            unsafe {
                drop(Box::from_raw(
                    callback_refcon.cast::<FlightLoopCallbackBox>(),
                ));
            }
            return Err(FlightLoopCreateError::CreateFailed);
        }

        Ok(Self {
            id,
            callback_refcon,
        })
    }

    /// Create a new flight loop callback from a named function.
    ///
    /// Note that this function will not have access to the plugin's state.
    ///
    /// # Example
    /// ```ignore
    /// fn my_flight_loop_callback(elapsed_since_last_call: f32, elapsed_since_any_loop: f32, counter: i32) -> f32 {
    ///     log_msg(&format!("Flight loop callback called, counter: {}\n", counter));
    ///     5.0 // next call in 5 seconds
    /// }
    ///
    /// let flight_loop = FlightLoop::create_fn(
    ///     FlightLoopPhase::AfterFlightModel,
    ///     my_flight_loop_callback,
    /// ).expect("Failed to create flight loop callback");
    /// ```
    ///
    /// # Errors
    ///
    /// Returns [`FlightLoopCreateError::CreateFailed`] if X-Plane does not return a flight loop ID.
    pub fn create_fn(
        phase: FlightLoopPhase,
        handler: fn(f32, f32, i32) -> f32,
    ) -> Result<Self, FlightLoopCreateError> {
        Self::create(
            phase,
            move |elapsed_since_last_call, elapsed_since_any_loop, counter| {
                handler(elapsed_since_last_call, elapsed_since_any_loop, counter)
            },
        )
    }

    /// Create a new flight loop callback that accesses plugin state via a method-style handler.
    ///
    /// # Arguments
    /// - `T`: the plugin struct (marked `#[xplm_plugin]`), e.g. `create_plugin_fn::<MyPlugin>(…)`
    /// - `phase`: When the callback should run relative to the flight model
    /// - `handler`: A method-style callback function `fn(&mut T, f32, f32, i32) -> f32`
    ///
    /// # Handler
    /// The handler must have the signature:
    /// `fn(&mut T, f32, f32, i32) -> f32`, where `T` is the plugin struct type.
    /// The parameters are:
    /// - `&mut T`: mutable reference to the plugin instance
    /// - `f32`: seconds since the last callback invocation
    /// - `f32`: seconds since any flight loop callback was invoked
    /// - `i32`: flight loop callback invocation count
    ///
    /// # Behavior
    /// The plugin is reached with [`PluginState::with_state`](crate::plugin::PluginState::with_state).
    /// - If no plugin is loaded, the callback returns 0.0 to deactivate itself.
    /// - If the plugin is already in use further up the call stack (a re-entrant call), it logs
    ///   that and returns -1.0, to try again next frame.
    ///
    /// # Example
    /// ```ignore
    /// // Function within the `impl` block of your plugin struct
    /// fn on_flight_loop(&mut self, elapsed_since_last_call: f32, elapsed_since_any_loop: f32, counter: i32) -> f32 {
    ///     log_msg(&format!("Flight loop callback called, counter: {}\n", counter));
    ///     log_msg(&format!("Value of one of our plugin's fields: {}\n", self.some_field));
    ///     5.0 // next call in 5 seconds
    /// }
    ///
    /// let flight_loop = FlightLoop::create_plugin_fn::<MyPlugin>(
    ///     FlightLoopPhase::AfterFlightModel,
    ///     MyPlugin::on_flight_loop,
    /// )?;
    /// ```
    ///
    /// # Errors
    ///
    /// Returns [`FlightLoopCreateError::CreateFailed`] if X-Plane does not return a flight loop ID.
    pub fn create_plugin_fn<T: crate::plugin::PluginState>(
        phase: FlightLoopPhase,
        handler: fn(&mut T, f32, f32, i32) -> f32,
    ) -> Result<Self, FlightLoopCreateError> {
        Self::create(
            phase,
            move |elapsed_since_last_call, elapsed_since_any_loop, counter| {
                let result = T::with_state(|plugin| {
                    handler(
                        plugin,
                        elapsed_since_last_call,
                        elapsed_since_any_loop,
                        counter,
                    )
                });
                match result {
                    Ok(next) => next,
                    Err(crate::plugin::StateError::NotLoaded) => 0.0, // deactivate
                    Err(err @ crate::plugin::StateError::Busy) => {
                        crate::plugin::log_state_error("flight loop", err);
                        -1.0 // try again next frame
                    }
                }
            },
        )
    }

    /// Schedule this callback using a raw X-Plane interval.
    ///
    /// Use positive values for seconds, negative values for flight-loop count,
    /// and `0.0` to deactivate.
    ///
    /// For the `interval` parameter:
    /// - `0.0`: deactivate callback.
    /// - `> 0.0`: run after this many seconds.
    /// - `< 0.0`: run after this many flight loops.
    pub fn schedule(&self, interval: f32, relative_to_now: bool) {
        unsafe {
            xplmprocessing::XPLMScheduleFlightLoop(
                self.id,
                interval,
                bool_to_c_int(relative_to_now),
            );
        }
    }

    /// Schedule this callback to run after a number of seconds.
    ///
    /// # Note:
    /// if `seconds` is `0.0`, this deactivates the callback.
    pub fn schedule_seconds(&self, seconds: f32, relative_to_now: bool) {
        self.schedule(seconds, relative_to_now);
    }

    /// Schedule this callback to run after a number of flight loops.
    ///
    /// # Note:
    /// if `loops` is `0`, this deactivates the callback.
    pub fn schedule_loops(&self, loops: u32, relative_to_now: bool) {
        if loops == 0 {
            self.deactivate();
            return;
        }

        // X-Plane takes the loop count as a negative f32 interval. Counts above 2^24 (hours of
        // frames) round, which is harmless; std has no non-`as` u32-to-f32 conversion.
        #[allow(clippy::as_conversions, clippy::cast_precision_loss)]
        let interval = -(loops as f32);
        self.schedule(interval, relative_to_now);
    }

    /// Schedule this callback for every frame/flight loop.
    pub fn schedule_every_frame(&self) {
        self.schedule_loops(1, true);
    }

    /// Deactivate this callback without destroying it.
    pub fn deactivate(&self) {
        self.schedule(0.0, true);
    }
}

impl Drop for FlightLoop {
    fn drop(&mut self) {
        if !self.id.is_null() {
            unsafe {
                xplmprocessing::XPLMDestroyFlightLoop(self.id);
            }
            self.id = core::ptr::null_mut();
        }

        if !self.callback_refcon.is_null() {
            unsafe {
                drop(Box::from_raw(
                    self.callback_refcon.cast::<FlightLoopCallbackBox>(),
                ));
            }
            self.callback_refcon = core::ptr::null_mut();
        }
    }
}

/// Trampoline function that converts the raw C callback into a call to the Rust closure.
///
/// Safety: This function is called by X-Plane with a pointer to the callback state.
/// We must ensure that the pointer is valid and properly aligned, and that we do not
/// violate any Rust safety rules when calling the closure.
unsafe extern "C" fn flight_loop_trampoline(
    in_elapsed_since_last_call: f32,
    in_elapsed_since_last_flight_loop: f32,
    in_counter: i32,
    in_refcon: *mut c_void,
) -> f32 {
    // if the refcon (callback state pointer) is null, return 0.0 to deactivate the callback
    if in_refcon.is_null() {
        return 0.0;
    }

    // declare a mutable reference to the callback closure from the raw pointer
    let callback: &mut FlightLoopCallbackBox =
        unsafe { &mut *in_refcon.cast::<FlightLoopCallbackBox>() };

    // Call the callback and return its result. A panic is caught here (it must never unwind into
    // X-Plane) and deactivates the flight loop, so a failing callback isn't called again every frame.
    crate::utils::catch_panic("flight loop", 0.0, || {
        callback(
            in_elapsed_since_last_call,
            in_elapsed_since_last_flight_loop,
            in_counter,
        )
    })
}

/// Convert a Rust bool value to a `C_int`
fn bool_to_c_int(value: bool) -> i32 {
    i32::from(value)
}
