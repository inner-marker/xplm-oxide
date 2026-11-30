//! [`ImguiConfig`]: how an [`ImguiWindow`](super::ImguiWindow) sets up Dear `ImGui`.

use std::path::{Path, PathBuf};

use dear_imgui_rs::{Context, FontSource, StbTrueTypeFontData};

use crate::wrappers::xplmwrap_panel_graphics::Color;

use super::ImguiError;
use crate::wrappers::xplmwrap_utilities::FilePathUtilities;

/// A font to load into Dear `ImGui`'s atlas.
#[derive(Debug, Clone, PartialEq)]
struct FontFile {
    path: PathBuf,
    size_pixels: f32,
}

/// When an [`ImguiWindow`](super::ImguiWindow) takes X-Plane's keyboard focus.
///
/// Keys only reach a window with keyboard focus; while it has it, X-Plane's own key commands don't
/// work. In both modes, moving the mouse out of the window gives the keyboard back to X-Plane (and
/// ends any text edit), and the window shows its focus outline while it has the keyboard (see
/// [`ImguiConfig::focus_outline`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum KeyboardFocus {
    /// Whenever the mouse is over the window (the default). The usual convention for X-Plane
    /// plugin windows: the window has the keyboard while you point at it.
    #[default]
    WhileHovered,
    /// Only while the mouse is over the window and a text field is being edited, for windows that
    /// should take X-Plane's keys as little as possible.
    WhileTyping,
}

/// A setup closure, run once with the window's Dear `ImGui` context.
type SetupCallback = Box<dyn FnOnce(&mut Context)>;

/// How an [`ImguiWindow`](super::ImguiWindow) sets up Dear `ImGui`, for
/// [`ImguiWindow::create_with`](super::ImguiWindow::create_with).
///
/// The defaults suit most windows: the UI fills the X-Plane window, and Dear `ImGui`'s built-in
/// font is used.
///
/// ```ignore
/// let config = ImguiConfig::new()
///     .xplane_font(16.0) // X-Plane's DejaVu Sans, 16 px
///     .setup(|context| {
///         context.style_mut().set_window_rounding(0.0);
///     });
/// let window = ImguiWindow::create_with(&options, config, |ui| ui.text("Hello"))?;
/// ```
pub struct ImguiConfig {
    fill_window: bool,
    keyboard_focus: KeyboardFocus,
    focus_outline: Option<Color>,
    fonts: Vec<FontFile>,
    setup: Option<SetupCallback>,
}

impl Default for ImguiConfig {
    fn default() -> Self {
        Self {
            fill_window: true,
            keyboard_focus: KeyboardFocus::WhileHovered,
            focus_outline: Some(Self::FOCUS_BLUE),
            fonts: Vec::new(),
            setup: None,
        }
    }
}

impl core::fmt::Debug for ImguiConfig {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("ImguiConfig")
            .field("fill_window", &self.fill_window)
            .field("keyboard_focus", &self.keyboard_focus)
            .field("focus_outline", &self.focus_outline)
            .field("fonts", &self.fonts)
            .field("setup", &self.setup.is_some())
            .finish()
    }
}

impl ImguiConfig {
    /// The default keyboard-focus outline colour: a clear blue.
    pub const FOCUS_BLUE: Color = Color::from_rgba8(60, 140, 255, 255);

    /// The defaults: fill the window, take the keyboard while hovered, blue focus outline, built-in
    /// font, no setup.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether the UI fills the X-Plane window (the default).
    ///
    /// When `true`, the UI closure runs inside a full-size, undecorated Dear `ImGui` window that
    /// matches the X-Plane window, so its widgets simply fill the window. When `false`, the closure
    /// runs at the top level: create Dear `ImGui` windows yourself (`ui.window(..)`), which can then
    /// be moved and resized inside the X-Plane window. Widgets drawn outside any window land in
    /// Dear `ImGui`'s implicit "Debug" window.
    #[must_use]
    pub fn fill_window(mut self, fill: bool) -> Self {
        self.fill_window = fill;
        self
    }

    /// When the window takes X-Plane's keyboard focus ([`KeyboardFocus::WhileHovered`] by default).
    #[must_use]
    pub fn keyboard_focus(mut self, mode: KeyboardFocus) -> Self {
        self.keyboard_focus = mode;
        self
    }

    /// The outline drawn around the window while it has the keyboard, so the user can see where
    /// their typing goes (a convention in X-Plane plugins). Blue by default
    /// ([`FOCUS_BLUE`](Self::FOCUS_BLUE)); `None` draws no outline.
    #[must_use]
    pub fn focus_outline(mut self, color: Option<Color>) -> Self {
        self.focus_outline = color;
        self
    }

    /// Load a `.ttf` (or `.otf`) font at `size_pixels`. The first font added becomes the default;
    /// later ones can be selected with `ui.push_font(..)`.
    #[must_use]
    pub fn font(mut self, path: impl Into<PathBuf>, size_pixels: f32) -> Self {
        self.fonts.push(FontFile {
            path: path.into(),
            size_pixels,
        });
        self
    }

    /// Load X-Plane's own `DejaVuSans.ttf` (from `Resources/fonts`) at `size_pixels`. A good default
    /// when the built-in font looks too small or too pixelated.
    ///
    /// On macOS this needs the `XPLM_USE_NATIVE_PATHS` feature, which `x_plugin_start!` enables by
    /// default: without it, X-Plane reports its folder as an old-style `Disk:Folder:` path the font
    /// loader can't open.
    #[must_use]
    pub fn xplane_font(self, size_pixels: f32) -> Self {
        let path = Path::new(&FilePathUtilities::new().get_system_path())
            .join("Resources")
            .join("fonts")
            .join("DejaVuSans.ttf");
        self.font(path, size_pixels)
    }

    /// Run `setup` once with the window's Dear `ImGui` context before the first frame: style,
    /// colours, extra fonts, IO flags, or an ini file (none is written by default).
    #[must_use]
    pub fn setup(mut self, setup: impl FnOnce(&mut Context) + 'static) -> Self {
        self.setup = Some(Box::new(setup));
        self
    }

    /// Whether the UI fills the window.
    pub(crate) fn fills_window(&self) -> bool {
        self.fill_window
    }

    /// When the window takes the keyboard.
    pub(crate) fn keyboard_focus_mode(&self) -> KeyboardFocus {
        self.keyboard_focus
    }

    /// The focus outline colour, if any.
    pub(crate) fn focus_outline_color(&self) -> Option<Color> {
        self.focus_outline
    }

    /// Load the fonts and run the setup closure. `context` must be the active context.
    pub(crate) fn apply(&mut self, context: &mut Context) -> Result<(), ImguiError> {
        for font in &self.fonts {
            let data = StbTrueTypeFontData::from_file(&font.path).map_err(|err| {
                // A relative path here is usually X-Plane's old-style macOS path.
                let hint = if font.path.is_absolute() {
                    ""
                } else {
                    " (not an absolute path: on macOS, keep the XPLM_USE_NATIVE_PATHS feature enabled)"
                };
                ImguiError::Setup(format!("could not load font {}: {err}{hint}", font.path.display()))
            })?;
            let source = FontSource::stb_truetype_with_size(data, font.size_pixels);
            // `add_font` panics on invalid input (e.g. a bad size). Catch it here, so a bad font
            // is an error from `create_with` rather than a panic in the caller.
            // The atlas keeps the font. Its `FontId` isn't kept: Dear ImGui uses the first font
            // added as the default.
            let _font_id = crate::utils::catch_panic("Dear ImGui font loading", None, || {
                Some(context.font_atlas().add_font(&[source]))
            })
            .ok_or_else(|| {
                ImguiError::Setup(format!("Dear ImGui refused font {}", font.path.display()))
            })?;
        }
        if let Some(setup) = self.setup.take() {
            crate::utils::catch_panic("Dear ImGui setup", None, || {
                setup(context);
                Some(())
            })
            .ok_or_else(|| {
                ImguiError::Setup("the setup closure panicked (see Log.txt)".to_owned())
            })?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_fill_the_window() {
        let config = ImguiConfig::new();
        assert!(config.fills_window());
        assert_eq!(config.focus_outline_color(), Some(ImguiConfig::FOCUS_BLUE));
        assert_eq!(config.keyboard_focus_mode(), KeyboardFocus::WhileHovered);
        assert!(config.fonts.is_empty() && config.setup.is_none());
    }

    #[test]
    fn builder_records_settings() {
        let config = ImguiConfig::new()
            .fill_window(false)
            .keyboard_focus(KeyboardFocus::WhileTyping)
            .focus_outline(None)
            .font("/fonts/a.ttf", 14.0)
            .setup(|_| {});
        assert_eq!(config.keyboard_focus_mode(), KeyboardFocus::WhileTyping);
        assert!(!config.fills_window());
        assert_eq!(config.focus_outline_color(), None);
        assert_eq!(
            config.fonts,
            vec![FontFile {
                path: PathBuf::from("/fonts/a.ttf"),
                size_pixels: 14.0
            }]
        );
        assert!(config.setup.is_some());
    }
}
