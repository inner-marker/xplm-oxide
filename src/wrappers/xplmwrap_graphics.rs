//! Wrappers for the `XPLMGraphics.h` header file.
//!
//! # Progress
//!
//! X-PLANE GRAPHICS
//!
//! - [ ] ~`XPLMTextureID`~ (depricated)
//! - [ ] `XPLMSetGraphicsState`(…) (TODO)
//! - [ ] `XPLMBindTexture2d`(…) (TODO)
//! - [ ] `XPLMGenerateTextureNumbers`(…)  (TODO)
//! - [ ] `XPLMGetTexture`(…) (TODO)
//! - [x] `XPLMWorldToLocal`(…)
//! - [x] `XPLMLocalToWorld`(…)
//! - [x] `XPLMDrawTranslucentDarkBox`
//!
//! X-PLANE TEXT
//!
//! - [x] `XPLMFontID` (enum)
//! - [x] `XPLMDrawString`(..)
//! - [x] `XPLMDrawNumber`(…)
//! - [x] `XPLMGetFontDimensions`(…)
//! - [x] `XPLMMeasureString`(…)

use xplm_oxide_sys::xplm_graphics::{
    XPLMDrawNumber, XPLMDrawString, XPLMFontID, XPLMGetFontDimensions, XPLMMeasureString,
    xplmFont_Basic, xplmFont_Proportional,
};

use std::ffi::CString;

use crate::utils::len_to_c_int;

/// Converts Local OpenGL Coordinates to Global Lat-Lon-Elevation Coordinates
///
/// # Arguements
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

    (lat, lon, alt) // catch-all placeholder
}

/// Converts world to local OpenGL Coordinates
///
/// Converts Lattitude, Longitude (both in decimal degrees), and altitude (meters MSL) to
/// local OpenGL coordinates.
///
/// # Arguements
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

    unsafe {
        xplm_oxide_sys::xplm_graphics::XPLMWorldToLocal(
            lat_dd, lon_dd, alt_m, &raw mut x, &raw mut y, &raw mut z,
        );
    }

    (x, y, z) // placeholder
}

/// Draw a translucent box
///
/// From the XPLM API Documentation:
/// > "This routine draws a translucent dark box, partially obscuring parts of the screen but making text easy to read. This is the same graphics primitive used by X-Plane to show text files.""
///
/// The boundries are in pixles.
///
/// TODO: find out from where are the coordinates measured.
///
/// # Arguements
/// - `left: i32` - Left boundry of the box
/// - `top: i32` - Top boundry of the box
/// - `right: i32` - Right boundry of the box
/// - `bottom: i32` - Bottom boundry of the box
pub fn draw_translucent_box(left: i32, top: i32, right: i32, bottom: i32) {
    unsafe {
        xplm_oxide_sys::xplm_graphics::XPLMDrawTranslucentDarkBox(left, top, right, bottom);
    }
}

/// Fonts available for text drawing.
pub enum FontID {
    /// X-Plane's fixed-width font.
    Basic,
    /// X-Plane's proportional font.
    Proportional,
}

impl FontID {
    /// Convert from Rust `FontID` to C API type
    #[must_use]
    pub fn as_raw(self) -> XPLMFontID {
        match self {
            Self::Basic => xplmFont_Basic.cast_signed(),
            Self::Proportional => xplmFont_Proportional.cast_signed(),
        }
    }
}

/// Errors relating to `ColorRGB` enums
pub enum ColorError {
    /// The value given was out of bounds (0.0 to 1.0)
    OutOfBounds,
}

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
}

/// Draw a `String` on screen
///
/// # Arguements
/// - `color: ColorRGB` - RGB vlaues for the color of the text
/// - `x: i32` - lower left corner to start
/// - `y: i32` - lower left corner to start
/// - `text: String` - Stirng to draw
/// - `wrap_width: i32` - width to wrap from line to line
/// - `font: FontID` - font to draw
pub fn draw_string(color: ColorRGB, x: i32, y: i32, text: String, wrap_width: i32, font: FontID) {
    // convert test to CString for passing through the FFI
    let text_cstring = CString::new(text).unwrap_or_default();

    let mut wrap = wrap_width;

    unsafe {
        XPLMDrawString(
            color.as_vec().as_mut_ptr(),
            x,
            y,
            text_cstring.as_ptr(),
            &raw mut wrap,
            font.as_raw(),
        );
    }
}

/// Draw a number on screen
///
/// # Arguements
/// - `color: ColorRGB`
/// - `x: i32` - x coordinate of the lower left corner
/// - `y: i32` - y coordinate of the lower left corner
/// - `value: f64`
/// - `digits: usize` - digits to the left of the decimal point to display
/// - `decimals: usize` - digits to the right of the decimal point to display
/// - `show_sign: bool` - whether to show the nevative sign
/// - `font: FontID` - the font
#[allow(clippy::too_many_arguments)]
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
    unsafe {
        XPLMDrawNumber(
            color.as_vec().as_mut_ptr(),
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
/// # Arguements
/// - `font: FontID` - the font you want to measure
///
/// # Returns
/// - `(width: i32, height: i32, digits_only: bool)`
#[must_use]
pub fn get_font_dimensions(font: FontID) -> (i32, i32, bool) {
    let mut width: i32 = 0;
    let mut height: i32 = 0;
    let mut digs_only_int: i32 = 0;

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

/// Measure the width it takes to draw a `String` in pixles
///
/// Takes a `String` and measures the width in pixles needed to draw the `String`.
#[must_use]
pub fn measure_string(text: String, font: FontID) -> f32 {
    // get the length. We will not impliment the substring functionality of the XPLM API.
    let len = &text.len();

    // convert text to CString
    let t_cstring = CString::new(text).unwrap_or_default();

    // get the length
    unsafe { XPLMMeasureString(font.as_raw(), t_cstring.as_ptr(), len_to_c_int(*len)) }
}
