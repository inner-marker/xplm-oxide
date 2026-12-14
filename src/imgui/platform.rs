//! Converts X-Plane input into Dear `ImGui` input: positions, mouse buttons, wheel, keys and
//! typed characters. Pure functions, unit-tested without X-Plane.

use dear_imgui_rs::Key;

use crate::wrappers::xplmwrap_defs::{KeyFlags, MouseStatus, VirtualKey};
use crate::wrappers::xplmwrap_display::{KeyEvent, Rect};
use crate::wrappers::xplmwrap_panel_graphics::boxels_to_f32;

/// Where `ImGui` is told the mouse is when it isn't over the window ("no mouse").
pub(crate) const NO_MOUSE: [f32; 2] = [-f32::MAX, -f32::MAX];

/// An X-Plane position (global desktop boxels, Y up) as `ImGui`'s window-local top-left position.
pub(crate) fn to_local(geometry: Rect, x: i32, y: i32) -> [f32; 2] {
    [
        boxels_to_f32(x.saturating_sub(geometry.left)),
        boxels_to_f32(geometry.top.saturating_sub(y)),
    ]
}

/// The mouse position for `ImGui`: window-local if `(x, y)` is over the window, otherwise
/// [`NO_MOUSE`].
pub(crate) fn mouse_position(geometry: Rect, x: i32, y: i32) -> [f32; 2] {
    if geometry.contains(x, y) {
        to_local(geometry, x, y)
    } else {
        NO_MOUSE
    }
}

/// Whether a click event presses (`Some(true)`) or releases (`Some(false)`) the button. A drag only
/// moves the mouse (`None`).
pub(crate) const fn button_down(status: MouseStatus) -> Option<bool> {
    match status {
        MouseStatus::Down => Some(true),
        MouseStatus::Up => Some(false),
        MouseStatus::Drag => None,
    }
}

/// An X-Plane wheel event as `ImGui`'s `[horizontal, vertical]` wheel delta.
///
/// Wheel 0 is vertical: positive clicks scroll up, as in `ImGui`. With Shift held it scrolls
/// horizontally instead, a common convention, because X-Plane doesn't pass sideways scrolling to
/// plugin windows: scrolling down (negative clicks) scrolls right, and `ImGui`'s positive
/// horizontal delta scrolls left, so the sign carries over unchanged.
///
/// That doesn't help on macOS: the system turns Shift + wheel into a sideways scroll, which
/// X-Plane 12.4.4 passes on as wheel 0 with 0 clicks (plan 30, `docs/sdk-discrepancies.md` entry
/// 12). The mapping is kept for Windows and Linux, where it's untested.
///
/// Wheel 1 is a real horizontal wheel, if X-Plane ever sends one: its positive clicks are taken as
/// "right", so the sign is flipped. (Unconfirmed: X-Plane 12.4.4 sent none.)
pub(crate) fn wheel_delta(wheel: i32, clicks: i32, shift: bool) -> [f32; 2] {
    let amount = boxels_to_f32(clicks);
    match (wheel, shift) {
        (0, false) => [0.0, amount],
        (0, true) => [amount, 0.0],
        _ => [-amount, 0.0],
    }
}

/// The X-Plane keys the `ImGui` backend passes on, and their `ImGui` keys: the ones text
/// editing and navigation need, plus letters for shortcuts (Ctrl+A, C, V, X, Y, Z). A table rather
/// than a `match`, so the 90-odd other keys need no catch-all arm.
const IMGUI_KEYS: &[(VirtualKey, Key)] = &[
    (VirtualKey::Tab, Key::Tab),
    (VirtualKey::Left, Key::LeftArrow),
    (VirtualKey::Right, Key::RightArrow),
    (VirtualKey::Up, Key::UpArrow),
    (VirtualKey::Down, Key::DownArrow),
    (VirtualKey::PageUp, Key::PageUp),
    (VirtualKey::PageDown, Key::PageDown),
    (VirtualKey::Home, Key::Home),
    (VirtualKey::End, Key::End),
    (VirtualKey::Insert, Key::Insert),
    (VirtualKey::Delete, Key::Delete),
    (VirtualKey::Backspace, Key::Backspace),
    (VirtualKey::Space, Key::Space),
    (VirtualKey::Return, Key::Enter),
    (VirtualKey::Enter, Key::Enter),
    (VirtualKey::NumpadEnter, Key::KeypadEnter),
    (VirtualKey::Escape, Key::Escape),
    (VirtualKey::A, Key::A),
    (VirtualKey::C, Key::C),
    (VirtualKey::V, Key::V),
    (VirtualKey::X, Key::X),
    (VirtualKey::Y, Key::Y),
    (VirtualKey::Z, Key::Z),
];

/// The `ImGui` key for an X-Plane virtual key, if the backend passes that key on.
pub(crate) fn imgui_key(virtual_key: VirtualKey) -> Option<Key> {
    IMGUI_KEYS
        .iter()
        .find(|(xplane, _)| *xplane == virtual_key)
        .map(|&(_, imgui)| imgui)
}

/// The modifier keys held during `flags`, as `ImGui` modifier keys and whether each is down.
///
/// X-Plane has one control flag. With `mac_behaviors` (`io.ConfigMacOSXBehaviors`, on by default
/// on macOS), `ImGui` swaps Ctrl and Super in every key event it receives, and its shortcuts
/// (Ctrl+C, …) check Ctrl after the swap. So the flag is sent as Super there, which `ImGui` turns
/// into its shortcut key; elsewhere as Ctrl.
pub(crate) fn modifiers(flags: KeyFlags, mac_behaviors: bool) -> [(Key, bool); 3] {
    let shortcut_modifier = if mac_behaviors {
        Key::ModSuper
    } else {
        Key::ModCtrl
    };
    [
        (shortcut_modifier, flags.contains(KeyFlags::CONTROL)),
        (Key::ModShift, flags.contains(KeyFlags::SHIFT)),
        (Key::ModAlt, flags.contains(KeyFlags::OPTION)),
    ]
}

/// The character a key press typed, if it should go to `ImGui`'s text input: printable ASCII on a
/// key-down without Control (Control combinations are shortcuts, not text).
pub(crate) fn typed_char(event: KeyEvent) -> Option<char> {
    let printable = (0x20..0x7F).contains(&event.key);
    let typed = event.flags.contains(KeyFlags::DOWN)
        && !event.flags.contains(KeyFlags::CONTROL)
        && !event.losing_focus;
    (printable && typed).then(|| char::from(event.key))
}

// The expected positions are small whole numbers, which `f32` represents exactly.
#[allow(clippy::float_cmp)]
#[cfg(test)]
mod tests {
    use super::*;

    const WINDOW: Rect = Rect::new(100, 500, 400, 200);

    #[test]
    fn positions_become_top_left_local() {
        assert_eq!(to_local(WINDOW, 100, 500), [0.0, 0.0]);
        assert_eq!(to_local(WINDOW, 150, 450), [50.0, 50.0]);
        assert_eq!(to_local(WINDOW, 400, 200), [300.0, 300.0]);
        assert_eq!(mouse_position(WINDOW, 150, 450), [50.0, 50.0]);
        assert_eq!(mouse_position(WINDOW, 50, 450), NO_MOUSE);
    }

    #[test]
    fn mouse_status_maps_to_buttons() {
        assert_eq!(button_down(MouseStatus::Down), Some(true));
        assert_eq!(button_down(MouseStatus::Up), Some(false));
        assert_eq!(button_down(MouseStatus::Drag), None);
    }

    #[test]
    fn wheel_axes() {
        assert_eq!(wheel_delta(0, 2, false), [0.0, 2.0]);
        assert_eq!(wheel_delta(0, -1, false), [0.0, -1.0]);
        assert_eq!(wheel_delta(0, -1, true), [-1.0, 0.0]);
        assert_eq!(wheel_delta(1, 1, false), [-1.0, 0.0]);
    }

    #[test]
    fn virtual_keys_map() {
        assert_eq!(imgui_key(VirtualKey::Tab), Some(Key::Tab));
        assert_eq!(imgui_key(VirtualKey::Backspace), Some(Key::Backspace));
        assert_eq!(imgui_key(VirtualKey::NumpadEnter), Some(Key::KeypadEnter));
        assert_eq!(imgui_key(VirtualKey::C), Some(Key::C));
        assert_eq!(imgui_key(VirtualKey::B), None);
    }

    #[test]
    fn control_is_the_shortcut_key_with_mac_behaviors() {
        // With macOS behaviours, ImGui swaps Ctrl and Super in every key event, and its
        // shortcuts (Ctrl+C, …) check Ctrl after the swap. X-Plane's one control flag must reach
        // ImGui as its shortcut key, so it's sent as Super, which ImGui swaps to Ctrl.
        let held = modifiers(KeyFlags::CONTROL | KeyFlags::DOWN, true);
        assert_eq!(
            held,
            [
                (Key::ModSuper, true),
                (Key::ModShift, false),
                (Key::ModAlt, false)
            ]
        );
    }

    #[test]
    fn modifiers_follow_flags() {
        let held = modifiers(KeyFlags::SHIFT | KeyFlags::DOWN, false);
        assert_eq!(
            held,
            [
                (Key::ModCtrl, false),
                (Key::ModShift, true),
                (Key::ModAlt, false)
            ]
        );
    }

    #[test]
    fn only_printable_key_downs_are_typed() {
        let event = |key: u8, flags: KeyFlags| KeyEvent {
            key,
            flags,
            virtual_key: None,
            losing_focus: false,
        };
        assert_eq!(typed_char(event(b'a', KeyFlags::DOWN)), Some('a'));
        assert_eq!(
            typed_char(event(b'A', KeyFlags::DOWN | KeyFlags::SHIFT)),
            Some('A')
        );
        assert_eq!(typed_char(event(b'a', KeyFlags::UP)), None);
        assert_eq!(
            typed_char(event(b'c', KeyFlags::DOWN | KeyFlags::CONTROL)),
            None
        );
        assert_eq!(typed_char(event(8, KeyFlags::DOWN)), None); // backspace is a key, not text
        assert_eq!(typed_char(event(200, KeyFlags::DOWN)), None);
    }
}
