//! Key sniffers and hot keys: the `KEY SNIFFERS` and `HOT KEYS` sections of `XPLMDisplay.h`.
//!
//! - A [`KeySniffer`] sees every key press, before or after X-Plane's windows. It's low level:
//!   windows should use their own key callback (`WindowCallbacks::on_key`) instead.
//! - A [`HotKey`] runs a closure when its key combination is pressed. The user can remap it in
//!   X-Plane's keyboard settings, where its description is shown. [`all_hot_keys`] lists every
//!   plugin's hot keys, which [`HotKeyRef`] can inspect and remap.
//!
//! Both handles unregister themselves when dropped. They work on any X-Plane 12. Use them on the
//! main thread only; they aren't `Send`.
//!
//! # Example
//!
//! ```ignore
//! use xplm_oxide::prelude::*;
//!
//! // Shift+F8 toggles something; keep the handle (e.g. in the plugin struct) to keep the hot key.
//! let hot_key = HotKey::register(VirtualKey::F8, KeyFlags::SHIFT, "My plugin: toggle", || {
//!     log!("Shift+F8\n");
//! })?;
//!
//! // Log every key typed outside a focused window, without consuming any.
//! let sniffer = KeySniffer::register(SniffOrder::AfterWindows, |key| {
//!     log!("key {:?}\n", key.virtual_key);
//!     SniffResult::PassOn
//! })?;
//! ```

use core::ffi::{c_char, c_int, c_void};
use std::{cell::RefCell, ffi::CString, ops::Deref, ptr::NonNull};

use xplm_oxide_sys::xplm_display::{self, XPLMHotKeyID};

use super::c_char_to_u8;
use crate::utils::{c_buf_to_string, catch_panic, free_callback_state};
use crate::wrappers::xplmwrap_defs::{KeyFlags, VirtualKey, XPLMKeyFlags, XPLMPluginID};

/// The size of the description buffer `XPLMGetHotKeyInfo` fills in, from the header ("at least
/// 512 chars"). A description can be at most one byte shorter, for the NUL.
const HOT_KEY_DESCRIPTION_SIZE: usize = 512;

/// An error from registering or using a [`KeySniffer`] or [`HotKey`].
///
/// This enum is `#[non_exhaustive]`, so a `match` needs a `_` arm.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum KeyError {
    /// The hot key's description contains a NUL byte, so it can't be passed to X-Plane.
    DescriptionContainsNul,
    /// The hot key's description is longer than 511 bytes, which X-Plane can't report back.
    DescriptionTooLong,
    /// X-Plane refused to register the sniffer or hot key.
    RegisterFailed,
    /// The hot key is no longer registered (its plugin removed it).
    HotKeyGone,
}

impl core::fmt::Display for KeyError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::DescriptionContainsNul => f.write_str("hot key description contains a NUL byte"),
            Self::DescriptionTooLong => f.write_str("hot key description is longer than 511 bytes"),
            Self::RegisterFailed => f.write_str("X-Plane refused to register the key handler"),
            Self::HotKeyGone => f.write_str("the hot key is no longer registered"),
        }
    }
}

impl std::error::Error for KeyError {}

// ############################################################
// KEY SNIFFERS
// ############################################################

/// When a [`KeySniffer`] sees keys, relative to X-Plane's windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SniffOrder {
    /// Before any window: sees every key, even those typed into a focused text field. Use this
    /// only for keys no window should get first.
    BeforeWindows,
    /// Only keys no window consumed. The header's advice for almost every sniffer.
    AfterWindows,
}

impl SniffOrder {
    /// The SDK's `inBeforeWindows` argument.
    fn as_c_int(self) -> c_int {
        c_int::from(self == Self::BeforeWindows)
    }
}

/// What a [`KeySniffer`]'s callback does with a key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SniffResult {
    /// Let the next sniffer, the windows and X-Plane have the key.
    PassOn,
    /// Keep the key: nothing downstream sees it.
    Consume,
}

impl SniffResult {
    /// The sniffer callback's return value: the SDK's 1 passes the key on, 0 consumes it.
    fn as_c_int(self) -> c_int {
        c_int::from(self == Self::PassOn)
    }
}

/// A key press seen by a [`KeySniffer`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SniffedKey {
    /// The character typed, as a byte (ASCII or one of the `ASCII_*` control codes).
    pub key: u8,
    /// Modifiers, plus `DOWN` or `UP` for the key's phase.
    pub flags: KeyFlags,
    /// The physical key, or `None` for a code the SDK doesn't define.
    pub virtual_key: Option<VirtualKey>,
}

/// A key sniffer's closure, as stored behind its refcon.
type SnifferCallback = Box<dyn FnMut(SniffedKey) -> SniffResult>;

/// A low-level keyboard handler (`XPLMRegisterKeySniffer`). Dropping it unregisters it.
///
/// Windows should use their key callback instead; a sniffer is for keys outside any window. A
/// panic in the closure is caught and logged, and the key is passed on. So is a key that arrives
/// while the closure is already running.
///
/// Don't drop a `KeySniffer` from inside its own closure. (If that happens, it's unregistered but
/// its closure is leaked rather than freed while in use.)
#[derive(Debug)]
pub struct KeySniffer {
    order: SniffOrder,
    callback: NonNull<RefCell<SnifferCallback>>,
}

impl KeySniffer {
    /// Register a key sniffer that calls `callback` for every key, in the given `order`.
    ///
    /// # Errors
    ///
    /// [`KeyError::RegisterFailed`] if X-Plane refuses the sniffer.
    pub fn register(
        order: SniffOrder,
        callback: impl FnMut(SniffedKey) -> SniffResult + 'static,
    ) -> Result<Self, KeyError> {
        let boxed: SnifferCallback = Box::new(callback);
        let callback = NonNull::from(Box::leak(Box::new(RefCell::new(boxed))));
        // SAFETY: the trampoline matches `XPLMKeySniffer_f`; the refcon is the box just leaked,
        // which lives until `Drop` unregisters the sniffer.
        let registered = unsafe {
            xplm_display::XPLMRegisterKeySniffer(
                Some(sniffer_trampoline),
                order.as_c_int(),
                callback.as_ptr().cast::<c_void>(),
            )
        };
        if registered == 0 {
            // SAFETY: X-Plane didn't keep the refcon, so this is the only pointer to the box.
            drop(unsafe { Box::from_raw(callback.as_ptr()) });
            return Err(KeyError::RegisterFailed);
        }
        Ok(Self { order, callback })
    }
}

impl Drop for KeySniffer {
    fn drop(&mut self) {
        // The header requires the same callback, order and refcon as the registration.
        // SAFETY: these are exactly the arguments `register` passed.
        let _ = unsafe {
            xplm_display::XPLMUnregisterKeySniffer(
                Some(sniffer_trampoline),
                self.order.as_c_int(),
                self.callback.as_ptr().cast::<c_void>(),
            )
        };
        // SAFETY: the box came from `Box::leak` in `register` and is freed only here, and X-Plane
        // no longer calls the sniffer.
        let _ = unsafe { free_callback_state(self.callback, "KeySniffer") };
    }
}

unsafe extern "C" fn sniffer_trampoline(
    key: c_char,
    flags: XPLMKeyFlags,
    virtual_key: c_char,
    refcon: *mut c_void,
) -> c_int {
    let pass_on = SniffResult::PassOn.as_c_int();
    // SAFETY: the refcon is the `RefCell<SnifferCallback>` from `KeySniffer::register`, which
    // lives until the sniffer is unregistered.
    let Some(cell) = (unsafe { refcon.cast::<RefCell<SnifferCallback>>().as_ref() }) else {
        return pass_on;
    };
    let Ok(mut callback) = cell.try_borrow_mut() else {
        return pass_on;
    };
    // The header warns the virtual key arrives as a signed char: read it as a byte.
    let event = SniffedKey {
        key: c_char_to_u8(key),
        flags: KeyFlags::from(flags),
        virtual_key: VirtualKey::from_event_byte(c_char_to_u8(virtual_key)),
    };
    catch_panic("key sniffer", pass_on, || callback(event).as_c_int())
}

// ############################################################
// HOT KEYS
// ############################################################

/// A hot key's closure, as stored behind its refcon.
type HotKeyCallback = Box<dyn FnMut()>;

/// What [`HotKeyRef::info`] reports about a hot key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HotKeyInfo {
    /// The key it's mapped to now, or `None` for a code the SDK doesn't define.
    pub virtual_key: Option<VirtualKey>,
    /// The modifiers it's mapped to now.
    pub flags: KeyFlags,
    /// What it does, as its plugin described it.
    pub description: String,
    /// The plugin that registered it.
    pub plugin: XPLMPluginID,
}

/// A copyable handle to any plugin's hot key, from [`all_hot_keys`] or a [`HotKey`].
///
/// A plugin can remove its hot key at any time, so each method first checks the hot key is still
/// registered, and returns [`KeyError::HotKeyGone`] if not. Use it on the main thread only.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct HotKeyRef {
    id: XPLMHotKeyID,
}

impl HotKeyRef {
    /// The raw `XPLMHotKeyID`.
    #[must_use]
    pub fn as_raw(&self) -> XPLMHotKeyID {
        self.id
    }

    /// Whether the hot key is still registered.
    #[must_use]
    pub fn is_registered(&self) -> bool {
        all_hot_keys().contains(self)
    }

    /// The hot key's current key combination, description and plugin.
    ///
    /// # Errors
    ///
    /// [`KeyError::HotKeyGone`] if the hot key is no longer registered.
    pub fn info(&self) -> Result<HotKeyInfo, KeyError> {
        self.check_registered()?;
        let mut virtual_key: c_char = 0;
        let mut flags: XPLMKeyFlags = 0;
        let mut description: [c_char; HOT_KEY_DESCRIPTION_SIZE] = [0; HOT_KEY_DESCRIPTION_SIZE];
        let mut plugin: XPLMPluginID = 0;
        // SAFETY: `id` is a registered hot key (checked above); the virtual key, flags and plugin
        // pointers point at writable values, and the description buffer is the 512 bytes the
        // header asks for.
        unsafe {
            xplm_display::XPLMGetHotKeyInfo(
                self.id,
                &raw mut virtual_key,
                &raw mut flags,
                description.as_mut_ptr(),
                &raw mut plugin,
            );
        }
        Ok(HotKeyInfo {
            virtual_key: VirtualKey::from_event_byte(c_char_to_u8(virtual_key)),
            flags: KeyFlags::from(flags),
            description: c_buf_to_string(&description),
            plugin,
        })
    }

    /// Map the hot key to a new key combination. This works on other plugins' hot keys too.
    ///
    /// Include [`KeyFlags::DOWN`] in `flags` to fire once per press (see [`HotKey::register`]).
    ///
    /// # Errors
    ///
    /// [`KeyError::HotKeyGone`] if the hot key is no longer registered.
    pub fn set_combination(
        &self,
        virtual_key: VirtualKey,
        flags: KeyFlags,
    ) -> Result<(), KeyError> {
        self.check_registered()?;
        // SAFETY: `id` is a registered hot key (checked above); the other arguments are plain
        // values.
        unsafe {
            xplm_display::XPLMSetHotKeyCombination(
                self.id,
                virtual_key_to_c_char(virtual_key),
                flags.bits(),
            );
        }
        Ok(())
    }

    /// `Ok` if the hot key is still registered, [`KeyError::HotKeyGone`] if not.
    fn check_registered(self) -> Result<(), KeyError> {
        if self.is_registered() {
            Ok(())
        } else {
            Err(KeyError::HotKeyGone)
        }
    }
}

/// Every plugin's hot keys, in X-Plane's order.
#[must_use]
pub fn all_hot_keys() -> Vec<HotKeyRef> {
    // SAFETY: takes no arguments and returns a plain integer.
    let count = unsafe { xplm_display::XPLMCountHotKeys() };
    (0..count)
        // SAFETY: every index is below the count X-Plane just reported.
        .map(|index| unsafe { xplm_display::XPLMGetNthHotKey(index) })
        .filter(|id| !id.is_null())
        .map(|id| HotKeyRef { id })
        .collect()
}

/// A hot key this plugin registered (`XPLMRegisterHotKey`). Dropping it unregisters it.
///
/// It derefs to [`HotKeyRef`], so [`info`](HotKeyRef::info) and
/// [`set_combination`](HotKeyRef::set_combination) work on it too. The closure runs when the key
/// combination is pressed; the user can remap the combination in X-Plane's keyboard settings. A
/// panic in the closure is caught and logged.
///
/// Don't drop a `HotKey` from inside its own closure. (If that happens, it's unregistered but its
/// closure is leaked rather than freed while in use.)
#[derive(Debug)]
pub struct HotKey {
    hot_key: HotKeyRef,
    callback: NonNull<RefCell<HotKeyCallback>>,
}

impl HotKey {
    /// Register a hot key for `virtual_key` with the modifiers in `flags`.
    /// `description` says what it does, for plugins that let the user remap keys.
    ///
    /// X-Plane matches `flags` against each key event's flags, including `DOWN` and `UP`. To run
    /// the callback once per press, include [`KeyFlags::DOWN`] (e.g. `KeyFlags::SHIFT |
    /// KeyFlags::DOWN`). With modifiers only, it runs on the repeat events X-Plane sends while
    /// the key is held, not on a quick press (seen in X-Plane 12.4.4).
    ///
    /// # Errors
    ///
    /// - [`KeyError::DescriptionContainsNul`] if `description` contains a NUL byte.
    /// - [`KeyError::DescriptionTooLong`] if `description` is longer than 511 bytes.
    /// - [`KeyError::RegisterFailed`] if X-Plane returns no hot key.
    pub fn register(
        virtual_key: VirtualKey,
        flags: KeyFlags,
        description: &str,
        callback: impl FnMut() + 'static,
    ) -> Result<Self, KeyError> {
        let description = checked_description(description)?;
        let boxed: HotKeyCallback = Box::new(callback);
        let callback = NonNull::from(Box::leak(Box::new(RefCell::new(boxed))));
        // SAFETY: `description` is NUL-terminated and outlives the call (X-Plane copies it); the
        // trampoline matches `XPLMHotKey_f`; the refcon is the box just leaked, which lives until
        // `Drop` unregisters the hot key.
        let id = unsafe {
            xplm_display::XPLMRegisterHotKey(
                virtual_key_to_c_char(virtual_key),
                flags.bits(),
                description.as_ptr(),
                Some(hot_key_trampoline),
                callback.as_ptr().cast::<c_void>(),
            )
        };
        if id.is_null() {
            // SAFETY: X-Plane didn't keep the refcon, so this is the only pointer to the box.
            drop(unsafe { Box::from_raw(callback.as_ptr()) });
            return Err(KeyError::RegisterFailed);
        }
        Ok(Self {
            hot_key: HotKeyRef { id },
            callback,
        })
    }
}

impl Deref for HotKey {
    type Target = HotKeyRef;

    fn deref(&self) -> &HotKeyRef {
        &self.hot_key
    }
}

impl Drop for HotKey {
    fn drop(&mut self) {
        // SAFETY: `id` is the hot key `register` created, unregistered only here.
        unsafe { xplm_display::XPLMUnregisterHotKey(self.hot_key.id) }
        // SAFETY: the box came from `Box::leak` in `register` and is freed only here, and X-Plane
        // no longer calls the hot key.
        let _ = unsafe { free_callback_state(self.callback, "HotKey") };
    }
}

unsafe extern "C" fn hot_key_trampoline(refcon: *mut c_void) {
    // SAFETY: the refcon is the `RefCell<HotKeyCallback>` from `HotKey::register`, which lives
    // until the hot key is unregistered.
    let Some(cell) = (unsafe { refcon.cast::<RefCell<HotKeyCallback>>().as_ref() }) else {
        return;
    };
    let Ok(mut callback) = cell.try_borrow_mut() else {
        return;
    };
    catch_panic("hot key", (), &mut *callback);
}

/// The description as a C string, if X-Plane can take it and report it back whole.
fn checked_description(description: &str) -> Result<CString, KeyError> {
    if description.len() >= HOT_KEY_DESCRIPTION_SIZE {
        return Err(KeyError::DescriptionTooLong);
    }
    CString::new(description).map_err(|_| KeyError::DescriptionContainsNul)
}

/// A virtual key as the C `char` the hot key calls take.
fn virtual_key_to_c_char(virtual_key: VirtualKey) -> c_char {
    c_char::from_ne_bytes([virtual_key.as_event_byte()])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sniff_result_matches_the_sdk() {
        // The SDK's sniffer returns 1 to pass the key on and 0 to consume it.
        assert_eq!(SniffResult::PassOn.as_c_int(), 1);
        assert_eq!(SniffResult::Consume.as_c_int(), 0);
    }

    #[test]
    fn sniff_order_matches_the_sdk() {
        assert_eq!(SniffOrder::BeforeWindows.as_c_int(), 1);
        assert_eq!(SniffOrder::AfterWindows.as_c_int(), 0);
    }

    #[test]
    fn description_length_is_checked() {
        let longest = "x".repeat(HOT_KEY_DESCRIPTION_SIZE - 1);
        assert!(checked_description(&longest).is_ok());
        let too_long = "x".repeat(HOT_KEY_DESCRIPTION_SIZE);
        assert_eq!(
            checked_description(&too_long),
            Err(KeyError::DescriptionTooLong)
        );
        assert_eq!(
            checked_description("a\0b"),
            Err(KeyError::DescriptionContainsNul)
        );
    }

    #[test]
    fn virtual_keys_survive_the_c_char() {
        for &key in VirtualKey::ALL {
            let byte = c_char_to_u8(virtual_key_to_c_char(key));
            assert_eq!(VirtualKey::from_event_byte(byte), Some(key));
        }
    }
}
