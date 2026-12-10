//! Wrapper for the `XPLMDefs` C header: plugin IDs, key flags, virtual key codes, ASCII control
//! codes, and the cursor and mouse states windows use.
//!
//! # Reading a key event
//!
//! ```no_run
//! use xplm_oxide::prelude::*;
//!
//! // Window key callbacks (and `KeyEvent`) need X-Plane 12.4.4, feature `xplm440`.
//! # #[cfg(feature = "xplm440")]
//! fn on_key(event: KeyEvent) {
//!     if !event.flags.contains(KeyFlags::DOWN) {
//!         return; // only presses, not releases or repeats
//!     }
//!     // A physical key, whatever it types:
//!     if event.virtual_key == Some(VirtualKey::F1) {
//!         log!("F1 pressed\n");
//!     }
//!     // A character, including the control codes:
//!     if event.key == ASCII_RETURN && event.flags.contains(KeyFlags::SHIFT) {
//!         log!("Shift+Return\n");
//!     }
//! }
//! ```

use bitflags::bitflags;
use xplm_oxide_sys::xplm_defs;

/// XPLM Plugin ID
///
/// Each plug-in is identified by a unique integer ID. -1 indicates no plug-in.
pub type XPLMPluginID = xplm_defs::XPLMPluginID;

/// XPLM No Plugin ID
///
/// Represents the absence of a plug-in. Typically -1.
pub const XPLM_NO_PLUGIN_ID: XPLMPluginID = xplm_defs::XPLM_NO_PLUGIN_ID;

/// X-Plane Itself
///
/// Represents the X-Plane application itself as a plug-in.
pub const XPLM_PLUGIN_XPLANE: XPLMPluginID = xplm_defs::XPLM_PLUGIN_XPLANE.cast_signed();

/// XPLM Version
///
/// Represents the version of the X-Plane Plugin SDK.
pub const XPLM_VERSION: i32 = xplm_defs::kXPLM_Version.cast_signed();

/// XPLM Key Flags
///
/// Enum representing key flags used in X-Plane plugin development.
pub type XPLMKeyFlags = xplm_defs::XPLMKeyFlags;

bitflags! {
    /// Modifier keys, and a key event's phase (`XPLMKeyFlags`).
    ///
    /// On a key event, exactly one of `DOWN` and `UP` is set; while a key is held, events have
    /// neither. Unknown bits from a newer X-Plane are kept.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub struct KeyFlags: XPLMKeyFlags {
        /// Shift is down.
        const SHIFT   = xplm_defs::xplm_ShiftFlag.cast_signed();
        /// Option (macOS) or Alt is down.
        const OPTION  = xplm_defs::xplm_OptionAltFlag.cast_signed();
        /// Control is down (also on macOS, where X-Plane uses Control rather than Command).
        const CONTROL = xplm_defs::xplm_ControlFlag.cast_signed();
        /// The key is being released.
        const UP      = xplm_defs::xplm_UpFlag.cast_signed();
        /// The key is being pressed.
        const DOWN    = xplm_defs::xplm_DownFlag.cast_signed();
        /// Caps lock is on. Only reported by `get_modifier_keys()`, never on a key event.
        /// Requires X-Plane 12.4.4 (XPLM 4.4, feature `xplm440`).
        #[cfg(feature = "xplm440")]
        const CAPS_LOCK = xplm_defs::xplm_CapsLockFlag.cast_signed();
    }
}

impl From<KeyFlags> for XPLMKeyFlags {
    fn from(flags: KeyFlags) -> Self {
        flags.bits()
    }
}

impl From<XPLMKeyFlags> for KeyFlags {
    fn from(raw: XPLMKeyFlags) -> Self {
        // retain unknown future bits instead of dropping them
        KeyFlags::from_bits_retain(raw)
    }
}

// ==============================================================
// MOUSE AND CURSOR

raw_enum! {
    /// What a mouse click callback is reporting (`XPLMMouseStatus`).
    pub enum MouseStatus: xplm_defs::XPLMMouseStatus {
        /// The button was pressed.
        Down = xplm_defs::xplm_MouseDown.cast_signed(),
        /// The mouse moved while the button was held.
        Drag = xplm_defs::xplm_MouseDrag.cast_signed(),
        /// The button was released.
        Up = xplm_defs::xplm_MouseUp.cast_signed(),
    }
}

raw_enum! {
    /// The cursor a window's cursor callback asks for (`XPLMCursorStatus`).
    ///
    /// Every cursor after [`Custom`](Self::Custom) requires X-Plane 12.3.0 (XPLM 4.2, feature
    /// `xplm420`).
    pub enum CursorStatus: xplm_defs::XPLMCursorStatus {
        /// X-Plane decides: the cursor of whatever is under the mouse.
        Default = xplm_defs::xplm_CursorDefault.cast_signed(),
        /// No cursor.
        Hidden = xplm_defs::xplm_CursorHidden.cast_signed(),
        /// The default arrow.
        Arrow = xplm_defs::xplm_CursorArrow.cast_signed(),
        /// The plugin draws its own cursor.
        Custom = xplm_defs::xplm_CursorCustom.cast_signed(),
        /// Small rotation arrow.
        #[cfg(feature = "xplm420")]
        RotateSmall = xplm_defs::xplm_CursorRotateSmall.cast_signed(),
        /// Small rotation arrow, to the left.
        #[cfg(feature = "xplm420")]
        RotateSmallLeft = xplm_defs::xplm_CursorRotateSmallLeft.cast_signed(),
        /// Small rotation arrow, to the right.
        #[cfg(feature = "xplm420")]
        RotateSmallRight = xplm_defs::xplm_CursorRotateSmallRight.cast_signed(),
        /// Medium rotation arrow.
        #[cfg(feature = "xplm420")]
        RotateMedium = xplm_defs::xplm_CursorRotateMedium.cast_signed(),
        /// Medium rotation arrow, to the left.
        #[cfg(feature = "xplm420")]
        RotateMediumLeft = xplm_defs::xplm_CursorRotateMediumLeft.cast_signed(),
        /// Medium rotation arrow, to the right.
        #[cfg(feature = "xplm420")]
        RotateMediumRight = xplm_defs::xplm_CursorRotateMediumRight.cast_signed(),
        /// Large rotation arrow.
        #[cfg(feature = "xplm420")]
        RotateLarge = xplm_defs::xplm_CursorRotateLarge.cast_signed(),
        /// Large rotation arrow, to the left.
        #[cfg(feature = "xplm420")]
        RotateLargeLeft = xplm_defs::xplm_CursorRotateLargeLeft.cast_signed(),
        /// Large rotation arrow, to the right.
        #[cfg(feature = "xplm420")]
        RotateLargeRight = xplm_defs::xplm_CursorRotateLargeRight.cast_signed(),
        /// Up-and-down arrow.
        #[cfg(feature = "xplm420")]
        UpDown = xplm_defs::xplm_CursorUpDown.cast_signed(),
        /// Down arrow.
        #[cfg(feature = "xplm420")]
        Down = xplm_defs::xplm_CursorDown.cast_signed(),
        /// Up arrow.
        #[cfg(feature = "xplm420")]
        Up = xplm_defs::xplm_CursorUp.cast_signed(),
        /// Left-and-right arrow.
        #[cfg(feature = "xplm420")]
        LeftRight = xplm_defs::xplm_CursorLeftRight.cast_signed(),
        /// Left arrow.
        #[cfg(feature = "xplm420")]
        Left = xplm_defs::xplm_CursorLeft.cast_signed(),
        /// Right arrow.
        #[cfg(feature = "xplm420")]
        Right = xplm_defs::xplm_CursorRight.cast_signed(),
        /// Pointing hand, for buttons.
        #[cfg(feature = "xplm420")]
        Button = xplm_defs::xplm_CursorButton.cast_signed(),
        /// Grabbing hand, for handles.
        #[cfg(feature = "xplm420")]
        Handle = xplm_defs::xplm_CursorHandle.cast_signed(),
        /// Four-way move arrows.
        #[cfg(feature = "xplm420")]
        FourArrows = xplm_defs::xplm_CursorFourArrows.cast_signed(),
        /// Horizontal splitter.
        #[cfg(feature = "xplm420")]
        SplitterH = xplm_defs::xplm_CursorSplitterH.cast_signed(),
        /// Vertical splitter.
        #[cfg(feature = "xplm420")]
        SplitterV = xplm_defs::xplm_CursorSplitterV.cast_signed(),
        /// Text insertion beam.
        #[cfg(feature = "xplm420")]
        Text = xplm_defs::xplm_CursorText.cast_signed(),
    }
}

// ==============================================================
// VIRTUAL KEY CODES

raw_enum! {
    /// A physical key on the keyboard (`XPLM_VK_*`), whatever character it types.
    ///
    /// Every physical key has its own code: the `2` on the top row and the `2` on the numeric
    /// keypad differ, while `w` and `W` are the same key. Use it for keys with no character (arrows,
    /// function keys), to tell the keypad apart, and for Control combinations. Modifier keys
    /// (Shift, Control, Option/Alt) have no code; they're in [`KeyFlags`].
    ///
    /// The codes started from Microsoft's virtual keys but aren't interchangeable with them.
    pub enum VirtualKey: u32 {
        /// Backspace (`XPLM_VK_BACK`, 0x08).
        Backspace = xplm_defs::XPLM_VK_BACK,
        /// Tab (`XPLM_VK_TAB`, 0x09).
        Tab = xplm_defs::XPLM_VK_TAB,
        /// Clear (`XPLM_VK_CLEAR`, 0x0C).
        Clear = xplm_defs::XPLM_VK_CLEAR,
        /// Return (the main keyboard's Return/Enter key) (`XPLM_VK_RETURN`, 0x0D).
        Return = xplm_defs::XPLM_VK_RETURN,
        /// Escape (`XPLM_VK_ESCAPE`, 0x1B).
        Escape = xplm_defs::XPLM_VK_ESCAPE,
        /// Space bar (`XPLM_VK_SPACE`, 0x20).
        Space = xplm_defs::XPLM_VK_SPACE,
        /// Page Up (`XPLM_VK_PRIOR`, 0x21).
        PageUp = xplm_defs::XPLM_VK_PRIOR,
        /// Page Down (`XPLM_VK_NEXT`, 0x22).
        PageDown = xplm_defs::XPLM_VK_NEXT,
        /// End (`XPLM_VK_END`, 0x23).
        End = xplm_defs::XPLM_VK_END,
        /// Home (`XPLM_VK_HOME`, 0x24).
        Home = xplm_defs::XPLM_VK_HOME,
        /// Left arrow (`XPLM_VK_LEFT`, 0x25).
        Left = xplm_defs::XPLM_VK_LEFT,
        /// Up arrow (`XPLM_VK_UP`, 0x26).
        Up = xplm_defs::XPLM_VK_UP,
        /// Right arrow (`XPLM_VK_RIGHT`, 0x27).
        Right = xplm_defs::XPLM_VK_RIGHT,
        /// Down arrow (`XPLM_VK_DOWN`, 0x28).
        Down = xplm_defs::XPLM_VK_DOWN,
        /// Select (`XPLM_VK_SELECT`, 0x29).
        Select = xplm_defs::XPLM_VK_SELECT,
        /// Print (`XPLM_VK_PRINT`, 0x2A).
        Print = xplm_defs::XPLM_VK_PRINT,
        /// Execute (`XPLM_VK_EXECUTE`, 0x2B).
        Execute = xplm_defs::XPLM_VK_EXECUTE,
        /// Print Screen (`XPLM_VK_SNAPSHOT`, 0x2C).
        PrintScreen = xplm_defs::XPLM_VK_SNAPSHOT,
        /// Insert (`XPLM_VK_INSERT`, 0x2D).
        Insert = xplm_defs::XPLM_VK_INSERT,
        /// Delete (forward delete) (`XPLM_VK_DELETE`, 0x2E).
        Delete = xplm_defs::XPLM_VK_DELETE,
        /// Help (`XPLM_VK_HELP`, 0x2F).
        Help = xplm_defs::XPLM_VK_HELP,
        /// `0` on the main keyboard (`XPLM_VK_0`, 0x30).
        Digit0 = xplm_defs::XPLM_VK_0,
        /// `1` on the main keyboard (`XPLM_VK_1`, 0x31).
        Digit1 = xplm_defs::XPLM_VK_1,
        /// `2` on the main keyboard (`XPLM_VK_2`, 0x32).
        Digit2 = xplm_defs::XPLM_VK_2,
        /// `3` on the main keyboard (`XPLM_VK_3`, 0x33).
        Digit3 = xplm_defs::XPLM_VK_3,
        /// `4` on the main keyboard (`XPLM_VK_4`, 0x34).
        Digit4 = xplm_defs::XPLM_VK_4,
        /// `5` on the main keyboard (`XPLM_VK_5`, 0x35).
        Digit5 = xplm_defs::XPLM_VK_5,
        /// `6` on the main keyboard (`XPLM_VK_6`, 0x36).
        Digit6 = xplm_defs::XPLM_VK_6,
        /// `7` on the main keyboard (`XPLM_VK_7`, 0x37).
        Digit7 = xplm_defs::XPLM_VK_7,
        /// `8` on the main keyboard (`XPLM_VK_8`, 0x38).
        Digit8 = xplm_defs::XPLM_VK_8,
        /// `9` on the main keyboard (`XPLM_VK_9`, 0x39).
        Digit9 = xplm_defs::XPLM_VK_9,
        /// `A` (`XPLM_VK_A`, 0x41).
        A = xplm_defs::XPLM_VK_A,
        /// `B` (`XPLM_VK_B`, 0x42).
        B = xplm_defs::XPLM_VK_B,
        /// `C` (`XPLM_VK_C`, 0x43).
        C = xplm_defs::XPLM_VK_C,
        /// `D` (`XPLM_VK_D`, 0x44).
        D = xplm_defs::XPLM_VK_D,
        /// `E` (`XPLM_VK_E`, 0x45).
        E = xplm_defs::XPLM_VK_E,
        /// `F` (`XPLM_VK_F`, 0x46).
        F = xplm_defs::XPLM_VK_F,
        /// `G` (`XPLM_VK_G`, 0x47).
        G = xplm_defs::XPLM_VK_G,
        /// `H` (`XPLM_VK_H`, 0x48).
        H = xplm_defs::XPLM_VK_H,
        /// `I` (`XPLM_VK_I`, 0x49).
        I = xplm_defs::XPLM_VK_I,
        /// `J` (`XPLM_VK_J`, 0x4A).
        J = xplm_defs::XPLM_VK_J,
        /// `K` (`XPLM_VK_K`, 0x4B).
        K = xplm_defs::XPLM_VK_K,
        /// `L` (`XPLM_VK_L`, 0x4C).
        L = xplm_defs::XPLM_VK_L,
        /// `M` (`XPLM_VK_M`, 0x4D).
        M = xplm_defs::XPLM_VK_M,
        /// `N` (`XPLM_VK_N`, 0x4E).
        N = xplm_defs::XPLM_VK_N,
        /// `O` (`XPLM_VK_O`, 0x4F).
        O = xplm_defs::XPLM_VK_O,
        /// `P` (`XPLM_VK_P`, 0x50).
        P = xplm_defs::XPLM_VK_P,
        /// `Q` (`XPLM_VK_Q`, 0x51).
        Q = xplm_defs::XPLM_VK_Q,
        /// `R` (`XPLM_VK_R`, 0x52).
        R = xplm_defs::XPLM_VK_R,
        /// `S` (`XPLM_VK_S`, 0x53).
        S = xplm_defs::XPLM_VK_S,
        /// `T` (`XPLM_VK_T`, 0x54).
        T = xplm_defs::XPLM_VK_T,
        /// `U` (`XPLM_VK_U`, 0x55).
        U = xplm_defs::XPLM_VK_U,
        /// `V` (`XPLM_VK_V`, 0x56).
        V = xplm_defs::XPLM_VK_V,
        /// `W` (`XPLM_VK_W`, 0x57).
        W = xplm_defs::XPLM_VK_W,
        /// `X` (`XPLM_VK_X`, 0x58).
        X = xplm_defs::XPLM_VK_X,
        /// `Y` (`XPLM_VK_Y`, 0x59).
        Y = xplm_defs::XPLM_VK_Y,
        /// `Z` (`XPLM_VK_Z`, 0x5A).
        Z = xplm_defs::XPLM_VK_Z,
        /// Numeric keypad `0` (`XPLM_VK_NUMPAD0`, 0x60).
        Numpad0 = xplm_defs::XPLM_VK_NUMPAD0,
        /// Numeric keypad `1` (`XPLM_VK_NUMPAD1`, 0x61).
        Numpad1 = xplm_defs::XPLM_VK_NUMPAD1,
        /// Numeric keypad `2` (`XPLM_VK_NUMPAD2`, 0x62).
        Numpad2 = xplm_defs::XPLM_VK_NUMPAD2,
        /// Numeric keypad `3` (`XPLM_VK_NUMPAD3`, 0x63).
        Numpad3 = xplm_defs::XPLM_VK_NUMPAD3,
        /// Numeric keypad `4` (`XPLM_VK_NUMPAD4`, 0x64).
        Numpad4 = xplm_defs::XPLM_VK_NUMPAD4,
        /// Numeric keypad `5` (`XPLM_VK_NUMPAD5`, 0x65).
        Numpad5 = xplm_defs::XPLM_VK_NUMPAD5,
        /// Numeric keypad `6` (`XPLM_VK_NUMPAD6`, 0x66).
        Numpad6 = xplm_defs::XPLM_VK_NUMPAD6,
        /// Numeric keypad `7` (`XPLM_VK_NUMPAD7`, 0x67).
        Numpad7 = xplm_defs::XPLM_VK_NUMPAD7,
        /// Numeric keypad `8` (`XPLM_VK_NUMPAD8`, 0x68).
        Numpad8 = xplm_defs::XPLM_VK_NUMPAD8,
        /// Numeric keypad `9` (`XPLM_VK_NUMPAD9`, 0x69).
        Numpad9 = xplm_defs::XPLM_VK_NUMPAD9,
        /// Numeric keypad `*` (`XPLM_VK_MULTIPLY`, 0x6A).
        NumpadMultiply = xplm_defs::XPLM_VK_MULTIPLY,
        /// Numeric keypad `+` (`XPLM_VK_ADD`, 0x6B).
        NumpadAdd = xplm_defs::XPLM_VK_ADD,
        /// Numeric keypad separator (`XPLM_VK_SEPARATOR`, 0x6C).
        NumpadSeparator = xplm_defs::XPLM_VK_SEPARATOR,
        /// Numeric keypad `-` (`XPLM_VK_SUBTRACT`, 0x6D).
        NumpadSubtract = xplm_defs::XPLM_VK_SUBTRACT,
        /// Numeric keypad `.` (`XPLM_VK_DECIMAL`, 0x6E).
        NumpadDecimal = xplm_defs::XPLM_VK_DECIMAL,
        /// Numeric keypad `/` (`XPLM_VK_DIVIDE`, 0x6F).
        NumpadDivide = xplm_defs::XPLM_VK_DIVIDE,
        /// F1 (`XPLM_VK_F1`, 0x70).
        F1 = xplm_defs::XPLM_VK_F1,
        /// F2 (`XPLM_VK_F2`, 0x71).
        F2 = xplm_defs::XPLM_VK_F2,
        /// F3 (`XPLM_VK_F3`, 0x72).
        F3 = xplm_defs::XPLM_VK_F3,
        /// F4 (`XPLM_VK_F4`, 0x73).
        F4 = xplm_defs::XPLM_VK_F4,
        /// F5 (`XPLM_VK_F5`, 0x74).
        F5 = xplm_defs::XPLM_VK_F5,
        /// F6 (`XPLM_VK_F6`, 0x75).
        F6 = xplm_defs::XPLM_VK_F6,
        /// F7 (`XPLM_VK_F7`, 0x76).
        F7 = xplm_defs::XPLM_VK_F7,
        /// F8 (`XPLM_VK_F8`, 0x77).
        F8 = xplm_defs::XPLM_VK_F8,
        /// F9 (`XPLM_VK_F9`, 0x78).
        F9 = xplm_defs::XPLM_VK_F9,
        /// F10 (`XPLM_VK_F10`, 0x79).
        F10 = xplm_defs::XPLM_VK_F10,
        /// F11 (`XPLM_VK_F11`, 0x7A).
        F11 = xplm_defs::XPLM_VK_F11,
        /// F12 (`XPLM_VK_F12`, 0x7B).
        F12 = xplm_defs::XPLM_VK_F12,
        /// F13 (`XPLM_VK_F13`, 0x7C).
        F13 = xplm_defs::XPLM_VK_F13,
        /// F14 (`XPLM_VK_F14`, 0x7D).
        F14 = xplm_defs::XPLM_VK_F14,
        /// F15 (`XPLM_VK_F15`, 0x7E).
        F15 = xplm_defs::XPLM_VK_F15,
        /// F16 (`XPLM_VK_F16`, 0x7F).
        F16 = xplm_defs::XPLM_VK_F16,
        /// F17 (`XPLM_VK_F17`, 0x80).
        F17 = xplm_defs::XPLM_VK_F17,
        /// F18 (`XPLM_VK_F18`, 0x81).
        F18 = xplm_defs::XPLM_VK_F18,
        /// F19 (`XPLM_VK_F19`, 0x82).
        F19 = xplm_defs::XPLM_VK_F19,
        /// F20 (`XPLM_VK_F20`, 0x83).
        F20 = xplm_defs::XPLM_VK_F20,
        /// F21 (`XPLM_VK_F21`, 0x84).
        F21 = xplm_defs::XPLM_VK_F21,
        /// F22 (`XPLM_VK_F22`, 0x85).
        F22 = xplm_defs::XPLM_VK_F22,
        /// F23 (`XPLM_VK_F23`, 0x86).
        F23 = xplm_defs::XPLM_VK_F23,
        /// F24 (`XPLM_VK_F24`, 0x87).
        F24 = xplm_defs::XPLM_VK_F24,
        /// `=` (`XPLM_VK_EQUAL`, 0xB0).
        Equal = xplm_defs::XPLM_VK_EQUAL,
        /// `-` (`XPLM_VK_MINUS`, 0xB1).
        Minus = xplm_defs::XPLM_VK_MINUS,
        /// `]` (`XPLM_VK_RBRACE`, 0xB2).
        RightBracket = xplm_defs::XPLM_VK_RBRACE,
        /// `[` (`XPLM_VK_LBRACE`, 0xB3).
        LeftBracket = xplm_defs::XPLM_VK_LBRACE,
        /// `'` (`XPLM_VK_QUOTE`, 0xB4).
        Quote = xplm_defs::XPLM_VK_QUOTE,
        /// `;` (`XPLM_VK_SEMICOLON`, 0xB5).
        Semicolon = xplm_defs::XPLM_VK_SEMICOLON,
        /// `\` (`XPLM_VK_BACKSLASH`, 0xB6).
        Backslash = xplm_defs::XPLM_VK_BACKSLASH,
        /// `,` (`XPLM_VK_COMMA`, 0xB7).
        Comma = xplm_defs::XPLM_VK_COMMA,
        /// `/` (`XPLM_VK_SLASH`, 0xB8).
        Slash = xplm_defs::XPLM_VK_SLASH,
        /// `.` (`XPLM_VK_PERIOD`, 0xB9).
        Period = xplm_defs::XPLM_VK_PERIOD,
        /// `` ` `` (`XPLM_VK_BACKQUOTE`, 0xBA).
        Backquote = xplm_defs::XPLM_VK_BACKQUOTE,
        /// Enter (a separate Enter key, where the keyboard has one) (`XPLM_VK_ENTER`, 0xBB).
        Enter = xplm_defs::XPLM_VK_ENTER,
        /// Numeric keypad Enter (`XPLM_VK_NUMPAD_ENT`, 0xBC).
        NumpadEnter = xplm_defs::XPLM_VK_NUMPAD_ENT,
        /// Numeric keypad `=` (`XPLM_VK_NUMPAD_EQ`, 0xBD).
        NumpadEqual = xplm_defs::XPLM_VK_NUMPAD_EQ,
    }
}

impl VirtualKey {
    /// The key for a virtual key code as a key event delivers it (a byte), or `None` if the SDK
    /// defines no key with that code.
    #[must_use]
    pub fn from_event_byte(code: u8) -> Option<Self> {
        Self::from_raw(u32::from(code))
    }

    /// The key's virtual key code as a byte, the reverse of
    /// [`from_event_byte`](Self::from_event_byte). Used for calls that take a key as a C `char`
    /// (e.g. hot keys).
    #[must_use]
    pub fn as_event_byte(self) -> u8 {
        // Every SDK key code is at most 0xFF (a unit test checks them all), so this never falls
        // back.
        u8::try_from(self.as_raw()).unwrap_or_default()
    }
}

// ==============================================================
// ASCII CONTROL KEY CODES
//
// The bytes X-Plane puts in `KeyEvent::key` for keys that type no printable character. (The
// SDK's digit and decimal-point codes are just `b'0'` … `b'9'` and `b'.'`, so they aren't
// repeated here.) The arrow codes, 28 to 31, are X-Plane's own, not standard ASCII. Written as
// literals, since the bindings' `u32` can't become a `u8` in a `const` without `as`; a unit test
// checks each against the SDK.

/// Return (`XPLM_KEY_RETURN`).
pub const ASCII_RETURN: u8 = 13;
/// Escape (`XPLM_KEY_ESCAPE`).
pub const ASCII_ESCAPE: u8 = 27;
/// Tab (`XPLM_KEY_TAB`).
pub const ASCII_TAB: u8 = 9;
/// Backspace (`XPLM_KEY_DELETE`, despite its name).
pub const ASCII_BACKSPACE: u8 = 8;
/// Left arrow (`XPLM_KEY_LEFT`).
pub const ASCII_LEFT: u8 = 28;
/// Right arrow (`XPLM_KEY_RIGHT`).
pub const ASCII_RIGHT: u8 = 29;
/// Up arrow (`XPLM_KEY_UP`).
pub const ASCII_UP: u8 = 30;
/// Down arrow (`XPLM_KEY_DOWN`).
pub const ASCII_DOWN: u8 = 31;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mouse_status_round_trips() {
        for &status in MouseStatus::ALL {
            assert_eq!(MouseStatus::from_raw(status.as_raw()), Some(status));
        }
        assert_eq!(MouseStatus::from_raw(0), None);
    }

    #[test]
    fn cursor_status_round_trips() {
        // 4 cursors in XPLM 4.0, and 21 more in 4.2.
        let expected = if cfg!(feature = "xplm420") { 25 } else { 4 };
        assert_eq!(CursorStatus::ALL.len(), expected);
        for &status in CursorStatus::ALL {
            assert_eq!(CursorStatus::from_raw(status.as_raw()), Some(status));
        }
        assert_eq!(CursorStatus::from_raw(-1), None);
    }

    // `raw_enum!` must drop a gated variant from `from_raw` too, not only from the enum.
    #[cfg(not(feature = "xplm420"))]
    #[test]
    fn newer_cursors_are_unknown_without_their_feature() {
        assert_eq!(
            CursorStatus::from_raw(xplm_defs::xplm_CursorRotateSmall.cast_signed()),
            None
        );
    }

    #[test]
    fn ascii_codes_match_the_sdk_values() {
        let codes = [
            (ASCII_RETURN, xplm_defs::XPLM_KEY_RETURN),
            (ASCII_ESCAPE, xplm_defs::XPLM_KEY_ESCAPE),
            (ASCII_TAB, xplm_defs::XPLM_KEY_TAB),
            (ASCII_BACKSPACE, xplm_defs::XPLM_KEY_DELETE),
            (ASCII_LEFT, xplm_defs::XPLM_KEY_LEFT),
            (ASCII_RIGHT, xplm_defs::XPLM_KEY_RIGHT),
            (ASCII_UP, xplm_defs::XPLM_KEY_UP),
            (ASCII_DOWN, xplm_defs::XPLM_KEY_DOWN),
        ];
        for (ours, sdk) in codes {
            assert_eq!(u32::from(ours), sdk);
        }
    }

    #[test]
    fn virtual_keys_round_trip() {
        // 111 codes in XPLMDefs.h.
        assert_eq!(VirtualKey::ALL.len(), 111);
        for &key in VirtualKey::ALL {
            assert_eq!(VirtualKey::from_raw(key.as_raw()), Some(key));
        }
    }

    #[test]
    fn every_virtual_key_fits_in_an_event_byte() {
        // `as_event_byte` falls back to 0 for a code above 0xFF; no SDK key has one.
        for &key in VirtualKey::ALL {
            assert_eq!(u32::from(key.as_event_byte()), key.as_raw());
            assert_eq!(VirtualKey::from_event_byte(key.as_event_byte()), Some(key));
        }
    }

    #[test]
    fn virtual_keys_match_the_sdk_values() {
        assert_eq!(VirtualKey::Tab.as_raw(), 0x09);
        assert_eq!(VirtualKey::PageUp.as_raw(), 0x21);
        assert_eq!(VirtualKey::Digit0.as_raw(), 0x30);
        assert_eq!(VirtualKey::A.as_raw(), 0x41);
        assert_eq!(VirtualKey::NumpadEnter.as_raw(), 0xBC);
        assert_eq!(VirtualKey::from_event_byte(0x0D), Some(VirtualKey::Return));
        // 0x3A to 0x40 are gaps in the SDK's list.
        assert_eq!(VirtualKey::from_event_byte(0x3A), None);
        assert_eq!(VirtualKey::from_event_byte(0xFF), None);
    }

    #[cfg(feature = "xplm440")]
    #[test]
    fn caps_lock_flag_is_separate() {
        let flags = KeyFlags::from(
            xplm_defs::xplm_CapsLockFlag.cast_signed() | xplm_defs::xplm_ShiftFlag.cast_signed(),
        );
        assert!(flags.contains(KeyFlags::CAPS_LOCK | KeyFlags::SHIFT));
        assert!(!flags.intersects(KeyFlags::UP | KeyFlags::DOWN));
    }
}
