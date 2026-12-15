//! Wrappers for the `XPLMGraphics.h` header file: coordinate conversion, and X-Plane's legacy
//! text and box drawing.
//!
//! # Coverage
//!
//! Wrapped:
//!
//! - `XPLMWorldToLocal`, `XPLMLocalToWorld`: [`world_to_local_coordinates`],
//!   [`local_to_world_coordinates`].
//! - `XPLMDrawTranslucentDarkBox`: [`draw_translucent_box`].
//!
//! The legacy drawing calls ([`draw_translucent_box`], [`draw_string`], [`draw_number`]) are
//! OpenGL: they only work in OpenGL drawing. In this crate that should be a widget's `Draw`
//! message handler (widgets are drawn the legacy way; not yet checked in the sim).
//! In a Panel Graphics callback (any `Window` or avionics device made by this crate) X-Plane logs
//! an error and draws nothing; use `Font::draw_string` from the Panel Graphics module there.
//!
//! - `XPLMFontID`, `XPLMDrawString`, `XPLMDrawNumber`, `XPLMGetFontDimensions`,
//!   `XPLMMeasureString`: [`FontID`], [`draw_string`], [`draw_number`], [`get_font_dimensions`],
//!   [`measure_string`].
//!
//! Left out on purpose (see "Notes on Drawing" in `PROGRESS.md`):
//!
//! - `XPLMSetGraphicsState`, `XPLMBindTexture2d`, `XPLMGenerateTextureNumbers`, `XPLMGetTexture`:
//!   raw OpenGL, which this crate doesn't wrap. Draw with Panel Graphics (`xplmwrap_panel_graphics`)
//!   instead.
//! - `XPLMTextureID` and the fonts other than `Basic` and `Proportional`: deprecated in the SDK.

use std::ffi::{CString, c_int};
use std::fmt;

use xplm_oxide_sys::xplm_graphics::{
    XPLMDrawNumber, XPLMDrawString, XPLMFontID, XPLMGetFontDimensions, XPLMMeasureString,
    xplmFont_Basic, xplmFont_Proportional,
};

use crate::utils::len_to_c_int;

/// Converts Local OpenGL Coordinates to Global Lat-Lon-Elevation Coordinates
///
/// # Arguments
/// - `x: f64` - Local OpenGL X in meters
/// - `y: f64` - Local OpenGL Y in meters
/// - `z: f64` - Local OpenGL Z in meters
///
/// # Returns
/// (f64, f64, f64) - `tuple` representing the global latitude (decimal degrees),
/// longitude (decimal degrees), and altitude (meters)
///
/// # Note
/// From the XPLM API Documentaiton:
/// > **NOTE**: world coordinates are less precise than local coordinates; you should try to avoid round tripping from local to world and back.
#[must_use]
pub fn local_to_world_coordinates(x: f64, y: f64, z: f64) -> (f64, f64, f64) {
    let mut lat: f64 = 0.0;
    let mut lon: f64 = 0.0;
    let mut alt: f64 = 0.0;

    // SAFETY: the three out-pointers point at live locals that X-Plane writes once each.
    unsafe {
        xplm_oxide_sys::xplm_graphics::XPLMLocalToWorld(
            x,
            y,
            z,
            &raw mut lat,
            &raw mut lon,
            &raw mut alt,
        );
    }

    (lat, lon, alt)
}

/// Converts world to local OpenGL Coordinates
///
/// Converts Lattitude, Longitude (both in decimal degrees), and altitude (meters MSL) to
/// local OpenGL coordinates.
///
/// # Arguments
/// -`lat_dd: f64` - Global Lattitude (decimal degrees)
/// -`lon_dd: f64` - Global Longitude (decimal degrees)
/// -`alt_m: f64` - Altitude (meters MSL)
///
/// # Returns
/// `(f64, f64, f64)` - `tuple` of the local OpenGL X, Y, and Z coordinates (meters)
#[must_use]
pub fn world_to_local_coordinates(lat_dd: f64, lon_dd: f64, alt_m: f64) -> (f64, f64, f64) {
    let mut x: f64 = 0.0;
    let mut y: f64 = 0.0;
    let mut z: f64 = 0.0;

    // SAFETY: the three out-pointers point at live locals that X-Plane writes once each.
    unsafe {
        xplm_oxide_sys::xplm_graphics::XPLMWorldToLocal(
            lat_dd, lon_dd, alt_m, &raw mut x, &raw mut y, &raw mut z,
        );
    }

    (x, y, z)
}

/// Draw a translucent dark box.
///
/// From the XPLM API Documentation:
/// > "This routine draws a translucent dark box, partially obscuring parts of the screen but making text easy to read. This is the same graphics primitive used by X-Plane to show text files."
///
/// The boundaries are in pixels. The SDK header doesn't say where they're measured from.
///
/// OpenGL drawing only: in a Panel Graphics callback X-Plane logs an error and draws nothing (see
/// the [module docs](self)).
///
/// # Arguments
/// - `left: i32` - Left boundary of the box
/// - `top: i32` - Top boundary of the box
/// - `right: i32` - Right boundary of the box
/// - `bottom: i32` - Bottom boundary of the box
pub fn draw_translucent_box(left: i32, top: i32, right: i32, bottom: i32) {
    // SAFETY: plain integer arguments; nothing is passed by pointer.
    unsafe {
        xplm_oxide_sys::xplm_graphics::XPLMDrawTranslucentDarkBox(left, top, right, bottom);
    }
}

raw_enum! {
    /// Fonts available for text drawing (`XPLMFontID`). The SDK's other fonts are deprecated.
    pub enum FontID: XPLMFontID {
        /// X-Plane's fixed-width font.
        Basic = xplmFont_Basic.cast_signed(),
        /// X-Plane's proportional font.
        Proportional = xplmFont_Proportional.cast_signed(),
    }
}

/// Errors relating to [`ColorRGB`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorError {
    /// The value given was out of bounds (0.0 to 1.0)
    OutOfBounds,
}

impl fmt::Display for ColorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OutOfBounds => f.write_str("colour component outside 0.0..=1.0"),
        }
    }
}

impl std::error::Error for ColorError {}

/// An RGB Color
///
/// **Note** You must ensure that you only enter values between 0.0 ant 1.0.
///
/// # Example
///
/// Creating a new instance of `ColorRGB` must be done with the `new()` function so that the input values can be checked.
///
/// ```ignore
/// let red_color = ColorRGB::new(1.0, 0.0, 0.0);
/// ```
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ColorRGB {
    r: f32,
    g: f32,
    b: f32,
}

impl ColorRGB {
    /// Create a color from red, green and blue components, each in `0.0..=1.0`.
    ///
    /// # Errors
    ///
    /// Returns [`ColorError::OutOfBounds`] if any component is outside `0.0..=1.0`.
    pub fn new(r: f32, g: f32, b: f32) -> Result<Self, ColorError> {
        if (0.0..=1.0).contains(&r) && (0.0..=1.0).contains(&g) && (0.0..=1.0).contains(&b) {
            Ok(Self { r, g, b })
        } else {
            Err(ColorError::OutOfBounds)
        }
    }

    /// Return the r, g, and b field values as a `Vec<f32>`
    #[must_use]
    pub fn as_vec(&self) -> Vec<f32> {
        vec![self.r, self.g, self.b]
    }

    /// The three components as the `float[3]` the SDK's drawing functions take.
    fn as_array(self) -> [f32; 3] {
        [self.r, self.g, self.b]
    }
}

/// `text` as a C string, cut at its first NUL byte (C strings can't hold one), with its length
/// in bytes.
fn text_to_c(text: &str) -> (CString, c_int) {
    let bytes = text.as_bytes();
    let end = bytes
        .iter()
        .position(|&byte| byte == 0)
        .unwrap_or(bytes.len());
    // There's no NUL left in `bytes[..end]`, so this can't fail.
    let c_text = CString::new(bytes.get(..end).unwrap_or_default()).unwrap_or_default();
    let len = len_to_c_int(c_text.as_bytes().len());
    (c_text, len)
}

/// Draw text on screen.
///
/// Text after a NUL byte isn't drawn: C strings end at the first one.
///
/// OpenGL drawing only: in a Panel Graphics callback X-Plane logs an error and draws nothing; use
/// `Font::draw_string` there (see the [module docs](self)).
///
/// # Arguments
/// - `color: ColorRGB` - RGB vlaues for the color of the text
/// - `x: i32` - lower left corner to start
/// - `y: i32` - lower left corner to start
/// - `text: &str` - the text to draw
/// - `wrap_width: i32` - width to wrap from line to line
/// - `font: FontID` - font to draw
pub fn draw_string(color: ColorRGB, x: i32, y: i32, text: &str, wrap_width: i32, font: FontID) {
    let (c_text, _) = text_to_c(text);
    let mut rgb = color.as_array();
    let mut wrap = wrap_width;

    // SAFETY: `rgb` is a live `float[3]`, `c_text` a NUL-terminated C string, and `wrap` a live
    // int; all outlive the call, which only reads them.
    unsafe {
        XPLMDrawString(
            rgb.as_mut_ptr(),
            x,
            y,
            c_text.as_ptr(),
            &raw mut wrap,
            font.as_raw(),
        );
    }
}

/// Draw a number on screen.
///
/// OpenGL drawing only: in a Panel Graphics callback X-Plane logs an error and draws nothing (see
/// the [module docs](self)).
///
/// # Arguments
/// - `color: ColorRGB`
/// - `x: i32` - x coordinate of the lower left corner
/// - `y: i32` - y coordinate of the lower left corner
/// - `value: f64`
/// - `digits: usize` - digits to the left of the decimal point to display
/// - `decimals: usize` - digits to the right of the decimal point to display
/// - `show_sign: bool` - whether to show the nevative sign
/// - `font: FontID` - the font
// The arguments mirror `XPLMDrawNumber`'s, one for one; grouping them would only rename them.
#[expect(
    clippy::too_many_arguments,
    reason = "mirrors XPLMDrawNumber's arguments (plan 19 decision)"
)]
pub fn draw_number(
    color: ColorRGB,
    x: i32,
    y: i32,
    value: f64,
    digits: usize,
    decimals: usize,
    show_sign: bool,
    font: FontID,
) {
    let mut rgb = color.as_array();

    // SAFETY: `rgb` is a live `float[3]` that outlives the call, which only reads it; the other
    // arguments are plain values.
    unsafe {
        XPLMDrawNumber(
            rgb.as_mut_ptr(),
            x,
            y,
            value,
            len_to_c_int(digits),
            len_to_c_int(decimals),
            i32::from(show_sign),
            font.as_raw(),
        );
    }
}

/// Get the dimensions of an average charecter in a font
///
/// From the XPLM API Documentation:
/// > "This routine returns the width and height of a character in a given font. It also tells you if the font only supports numeric digits. Pass NULL if you don’t need a given field. Note that for a proportional font the width will be an arbitrary, hopefully average width."
///
/// # Arguments
/// - `font: FontID` - the font you want to measure
///
/// # Returns
/// - `(width: i32, height: i32, digits_only: bool)`
#[must_use]
pub fn get_font_dimensions(font: FontID) -> (i32, i32, bool) {
    let mut width: i32 = 0;
    let mut height: i32 = 0;
    let mut digs_only_int: i32 = 0;

    // SAFETY: the three out-pointers point at live locals that X-Plane writes once each.
    unsafe {
        XPLMGetFontDimensions(
            font.as_raw(),
            &raw mut width,
            &raw mut height,
            &raw mut digs_only_int,
        );
    }

    let digs_only_out: bool = matches!(digs_only_int, 1);

    (width, height, digs_only_out)
}

/// Measure the width, in pixels, that drawing `text` takes.
///
/// Like [`draw_string`], text after a NUL byte isn't measured.
#[must_use]
pub fn measure_string(text: &str, font: FontID) -> f32 {
    // X-Plane measures exactly `len` bytes, so `len` must be the C string's length, not the
    // original text's: they differ when the text holds a NUL.
    let (c_text, len) = text_to_c(text);

    // SAFETY: `c_text` holds `len` bytes (plus its NUL) and outlives the call, which only reads it.
    unsafe { XPLMMeasureString(font.as_raw(), c_text.as_ptr(), len) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn font_ids_round_trip() {
        for &font in FontID::ALL {
            assert_eq!(FontID::from_raw(font.as_raw()), Some(font));
        }
        // 1 is a deprecated font (`xplmFont_Menus`), which isn't wrapped.
        assert_eq!(FontID::from_raw(1), None);
    }

    #[test]
    fn text_with_a_nul_is_measured_only_to_the_nul() {
        // Before the fix, `measure_string` passed the whole text's length (3) with an empty C
        // string, so X-Plane read past the end of the buffer.
        let (c_text, len) = text_to_c("a\0b");
        assert_eq!(c_text.as_bytes(), b"a");
        assert_eq!(len, 1);
    }

    #[test]
    fn text_without_a_nul_is_passed_whole() {
        let (c_text, len) = text_to_c("héllo");
        assert_eq!(c_text.as_bytes(), "héllo".as_bytes());
        assert_eq!(len, 6);
    }

    #[test]
    fn colour_out_of_range_is_refused() {
        assert_eq!(ColorRGB::new(1.5, 0.0, 0.0), Err(ColorError::OutOfBounds));
        assert_eq!(
            ColorRGB::new(0.25, 0.5, 1.0).map(ColorRGB::as_array),
            Ok([0.25, 0.5, 1.0])
        );
    }
}
