//! [`ImguiWindow`]: an X-Plane window that runs a Dear `ImGui` UI.

use std::cell::RefCell;
use std::ops::Deref;
use std::rc::Rc;
use std::time::Instant;

use dear_imgui_rs::{
    Condition, FramePrepareOptions, Io, MouseButton, ScopedActivationError, SuspendedContext, Ui,
    WindowFlags,
};

use super::platform;
use super::renderer::Renderer;
use super::{ImguiConfig, ImguiError, KeyboardFocus};
use crate::wrappers::xplmwrap_defs::{KeyFlags, MouseStatus};
use crate::wrappers::xplmwrap_display::{
    KeyEvent, MouseWheel, Window, WindowCallbacks, WindowOptions, WindowRef, get_modifier_keys,
    get_mouse_location_global, release_keyboard_focus,
};
use crate::wrappers::xplmwrap_panel_graphics::{
    Color, TransformScope, Vertex, boxels_to_f32, lines_with_width,
};

/// Turn a context-activation error into an [`ImguiError`]: the closure's own error as it is, any
/// activation problem wrapped with `wrap`.
fn activation_error(
    err: ScopedActivationError<ImguiError>,
    wrap: fn(String) -> ImguiError,
) -> ImguiError {
    match err {
        ScopedActivationError::Closure(err) => err,
        ScopedActivationError::Scope(err) => wrap(err.to_string()),
        // `ScopedActivationError` is non-exhaustive.
        _ => wrap("the Dear ImGui context could not be activated".to_owned()),
    }
}

/// The UI closure: called once per frame with the frame's [`Ui`].
type UiCallback = Box<dyn FnMut(&Ui)>;

/// Everything an [`ImguiWindow`]'s callbacks share.
struct State {
    /// The window's own Dear `ImGui` context. Only one context can be active at a time, so it is
    /// kept suspended and activated just for each frame; that lets several windows coexist.
    context: SuspendedContext,
    renderer: Renderer,
    ui: UiCallback,
    /// Whether the UI runs inside a full-size `ImGui` window (see [`ImguiConfig::fill_window`]).
    fill_window: bool,
    /// When the window takes the keyboard (see [`ImguiConfig::keyboard_focus`]).
    keyboard_focus: KeyboardFocus,
    /// The colour of the outline drawn while the window has keyboard focus, if any (see
    /// [`ImguiConfig::focus_outline`]).
    focus_outline: Option<Color>,
    /// When the last frame started, for `ImGui`'s delta time.
    last_frame: Option<Instant>,
    /// The first frame error, kept for [`ImguiWindow::frame_error`] and logged once; later ones
    /// are not logged, to avoid one per frame.
    first_error: Option<ImguiError>,
}

impl State {
    /// Run `f` on this window's `ImGui` input, or return `None` if the context can't be activated
    /// right now (e.g. another window's frame is running).
    fn with_io<R>(&mut self, f: impl FnOnce(&mut Io) -> R) -> Option<R> {
        self.context
            .try_with_active(|context| Ok::<R, ImguiError>(f(context.io_mut())))
            .ok()
    }

    /// Run one Dear `ImGui` frame: build the UI, draw it in `window`, and take or release keyboard
    /// focus as `ImGui`'s text input needs.
    fn frame(&mut self, window: WindowRef) -> Result<(), ImguiError> {
        let geometry = window.geometry();
        let (Some(width), Some(height)) = (geometry.width(), geometry.height()) else {
            return Ok(());
        };
        let now = Instant::now();
        // Dear ImGui requires a positive delta time.
        let delta = self
            .last_frame
            .map_or(1.0 / 60.0, |last| now.duration_since(last).as_secs_f32())
            .max(1.0e-4);
        self.last_frame = Some(now);

        // X-Plane only reports the mouse to a window while clicking or scrolling, so poll it: hover
        // highlights then work, and clear when the mouse leaves the window.
        let (mouse_x, mouse_y) = get_mouse_location_global();
        let mouse = platform::mouse_position(geometry, mouse_x, mouse_y);
        let mouse_inside = geometry.contains(mouse_x, mouse_y);
        // X-Plane only reports modifiers with key events, which need keyboard focus; poll them so
        // Shift-click, Ctrl-click etc. work whenever the mouse is over the window.
        let modifier_flags = get_modifier_keys();

        let fill_window = self.fill_window;
        let size = [boxels_to_f32(width), boxels_to_f32(height)];
        let Self {
            context,
            renderer,
            ui,
            ..
        } = self;
        let wants_text = context
            .try_with_active(|context| -> Result<bool, ImguiError> {
                let io = context.io_mut();
                io.add_mouse_pos_event(mouse);
                let mac_behaviors = io.config_macosx_behaviors();
                for (modifier, down) in platform::modifiers(modifier_flags, mac_behaviors) {
                    io.add_key_event(modifier, down);
                }
                context.prepare_frame(FramePrepareOptions::new(size, delta));
                let frame = context.begin_frame();
                let frame_ui = frame.ui();
                // The mouse left while we hold the keyboard: unfocus the UI, which ends any text
                // edit, so the keyboard goes back to X-Plane below. (X-Plane doesn't tell a window
                // about clicks elsewhere, so leaving the window stands for "clicking away".)
                if !mouse_inside && window.has_keyboard_focus() {
                    frame_ui.set_window_focus(None);
                }
                if fill_window {
                    // A borderless ImGui window exactly covering the X-Plane window, so the UI
                    // fills it. It isn't saved or brought to the front, so the plugin's own ImGui
                    // windows (if any) stay on top of it.
                    let flags = WindowFlags::NO_DECORATION
                        | WindowFlags::NO_MOVE
                        | WindowFlags::NO_SAVED_SETTINGS
                        | WindowFlags::NO_BRING_TO_FRONT_ON_FOCUS;
                    let _ = frame_ui
                        .window("##xplm-oxide-window")
                        .position([0.0, 0.0], Condition::Always)
                        .size(size, Condition::Always)
                        .flags(flags)
                        .build(|| ui(frame_ui));
                } else {
                    ui(frame_ui);
                }
                let pending = frame
                    .try_render(renderer.consumer()?)
                    .map_err(|err| ImguiError::Frame(err.to_string()))?;
                renderer.render(window, pending)?;
                Ok(context.io().want_text_input())
            })
            .map_err(|err| activation_error(err, ImguiError::Frame))?;

        // Keys only reach a window with keyboard focus. Hold it while the mouse is over the window
        // (and, in `WhileTyping` mode, a text field is active); give it back to X-Plane otherwise,
        // so its key commands work.
        let want_focus = mouse_inside
            && match self.keyboard_focus {
                KeyboardFocus::WhileHovered => true,
                KeyboardFocus::WhileTyping => wants_text,
            };
        let has_focus = window.has_keyboard_focus();
        if want_focus && !has_focus {
            window.take_keyboard_focus();
            let _ = self.with_io(|io| io.add_focus_event(true));
        } else if has_focus && !want_focus {
            release_keyboard_focus();
            // X-Plane's "losing focus" key event arrives while this frame is running, so it can't
            // reach `ImGui`; report the loss here instead, so no keys stay held down.
            let _ = self.with_io(|io| io.add_focus_event(false));
        }

        // Show the user which window has the keyboard.
        if let Some(color) = self.focus_outline
            && window.has_keyboard_focus()
        {
            draw_focus_outline(window, color, width, height);
        }
        Ok(())
    }

    /// A left or right click: move the mouse there and press or release the button. Returns whether
    /// to consume the click: a press only when `ImGui` wants the mouse (otherwise it reaches
    /// whatever is under the window), and always the drags and releases that follow a consumed
    /// press.
    fn click(
        &mut self,
        window: WindowRef,
        x: i32,
        y: i32,
        status: MouseStatus,
        button: MouseButton,
    ) -> bool {
        let position = platform::to_local(window.geometry(), x, y);
        self.with_io(|io| {
            io.add_mouse_pos_event(position);
            if let Some(down) = platform::button_down(status) {
                io.add_mouse_button_event(button, down);
            }
            status != MouseStatus::Down || io.want_capture_mouse()
        })
        .unwrap_or(false)
    }

    /// A mouse wheel event. Returns whether `ImGui` wants the mouse, i.e. whether to consume it.
    fn wheel(&mut self, window: WindowRef, wheel: MouseWheel) -> bool {
        let position = platform::to_local(window.geometry(), wheel.x, wheel.y);
        self.with_io(|io| {
            io.add_mouse_pos_event(position);
            let shift = get_modifier_keys().contains(KeyFlags::SHIFT);
            io.add_mouse_wheel_event(platform::wheel_delta(wheel.wheel, wheel.clicks, shift));
            io.want_capture_mouse()
        })
        .unwrap_or(false)
    }

    /// A key press or release, or the window losing keyboard focus.
    fn key(&mut self, event: KeyEvent) {
        let _ = self.with_io(|io| {
            if event.losing_focus {
                io.add_focus_event(false);
                return;
            }
            for (modifier, down) in platform::modifiers(event.flags, io.config_macosx_behaviors()) {
                io.add_key_event(modifier, down);
            }
            if let Some(key) = event.virtual_key.and_then(platform::imgui_key) {
                io.add_key_event(key, event.flags.contains(KeyFlags::DOWN));
            }
            if let Some(character) = platform::typed_char(event) {
                io.add_input_character(character);
            }
        });
    }
}

/// Width of the keyboard-focus outline, in pixels.
const FOCUS_OUTLINE_WIDTH: f32 = 3.0;

/// Draw a `color` outline just inside the window's edges.
fn draw_focus_outline(window: WindowRef, color: Color, width: i32, height: i32) {
    let _local = TransformScope::window_local(window);
    let inset = FOCUS_OUTLINE_WIDTH / 2.0;
    let (left, bottom) = (inset, inset);
    let (right, top) = (boxels_to_f32(width) - inset, boxels_to_f32(height) - inset);
    let corners = [
        Vertex::new(left, bottom),
        Vertex::new(right, bottom),
        Vertex::new(right, top),
        Vertex::new(left, top),
    ];
    let [a, b, c, d] = corners;
    let _ = lines_with_width(color, FOCUS_OUTLINE_WIDTH, &[a, b, b, c, c, d, d, a]);
}

impl Drop for State {
    fn drop(&mut self) {
        let Self {
            context, renderer, ..
        } = self;
        let shutdown = context.try_with_active(|context| -> Result<(), ImguiError> {
            renderer.shutdown(context);
            Ok(())
        });
        if let Err(err) = shutdown {
            let err = activation_error(err, ImguiError::Frame);
            crate::utils::log(&format!("[xplm-oxide] Dear ImGui window shutdown: {err}\n"));
        }
    }
}

/// An X-Plane window that runs a Dear `ImGui` UI. Dropping it destroys the window and releases
/// Dear `ImGui`'s textures.
///
/// The UI closure is called once per frame while the window is visible, with the frame's
/// [`Ui`](dear_imgui_rs::Ui); build the UI there (see the [`dear_imgui`](super::dear_imgui)
/// re-export for the API). Everything else (textures, drawing) is handled here. Each window has its
/// own Dear `ImGui` context, so several can be open at once.
///
/// Like [`Window`], create it on the main thread (e.g. in `plugin_start`) and keep it alive, for
/// example in the plugin struct. A panic in the UI closure is caught and logged; it never reaches
/// X-Plane.
///
/// Mouse and keyboard input go to Dear `ImGui`:
/// - the mouse position is tracked while it's over the window;
/// - a click or wheel event is consumed only when Dear `ImGui` wants the mouse (e.g. over a widget),
///   so other clicks reach what's under the window (for an undecorated window; a decorated
///   window's frame keeps its clicks);
/// - the window takes X-Plane's keyboard focus while the mouse is over it (see
///   [`ImguiConfig::keyboard_focus`]). Moving the mouse away ends any text edit and gives the
///   keyboard back to X-Plane. While the window has the keyboard, a blue outline is drawn around it
///   (see [`ImguiConfig::focus_outline`]); mark an active text field with [`focus_ring`](super::focus_ring);
/// - horizontal scrolling doesn't work on macOS: X-Plane 12.4.4 passes sideways scrolling (a
///   trackpad swipe, or Shift + wheel, which macOS turns into one) to plugin windows with 0 clicks,
///   so drag the horizontal scrollbar instead. Shift + wheel is mapped to horizontal for Windows and
///   Linux, untested there.
///
/// Keys: the text editing and navigation keys, and the shortcuts (Cmd+A/C/V/X/Y/Z on macOS,
/// Ctrl elsewhere). **Tab** moves between text fields, sliders and drags only: that's Dear
/// `ImGui`'s rule unless keyboard navigation is on. To tab through buttons and checkboxes too
/// (and drive the UI with the arrows, Space and Enter while the window has the keyboard), turn
/// it on in [`ImguiConfig::setup`]:
///
/// ```ignore
/// let config = ImguiConfig::new().setup(|context| {
///     let io = context.io_mut();
///     io.set_config_flags(io.config_flags() | ConfigFlags::NAV_ENABLE_KEYBOARD);
/// });
/// ```
pub struct ImguiWindow {
    // Field order matters: the window (and its callbacks) is dropped before the shared state, whose
    // `Drop` then releases Dear ImGui's textures.
    window: Window,
    state: Rc<RefCell<State>>,
}

impl ImguiWindow {
    /// Create a window that runs `ui` every frame, with the default [`ImguiConfig`]: the UI fills
    /// the window, using Dear `ImGui`'s built-in font.
    ///
    /// # Errors
    ///
    /// - [`ImguiError::Setup`] if Dear `ImGui` can't be set up (e.g. a Dear `ImGui` context of
    ///   your own is active while this is called).
    /// - [`ImguiError::Window`] if the X-Plane window can't be created.
    pub fn create(
        options: &WindowOptions,
        ui: impl FnMut(&Ui) + 'static,
    ) -> Result<Self, ImguiError> {
        Self::create_with(options, ImguiConfig::new(), ui)
    }

    /// Create a window that runs `ui` every frame, set up by `config`: fonts, a setup closure for
    /// style and other context settings, and whether the UI fills the window.
    ///
    /// # Errors
    ///
    /// - [`ImguiError::Setup`] if Dear `ImGui` can't be set up: a font can't be loaded, the setup
    ///   closure panics, or a Dear `ImGui` context of your own is active while this is called.
    /// - [`ImguiError::Window`] if the X-Plane window can't be created.
    pub fn create_with(
        options: &WindowOptions,
        mut config: ImguiConfig,
        ui: impl FnMut(&Ui) + 'static,
    ) -> Result<Self, ImguiError> {
        let mut context =
            SuspendedContext::try_create().map_err(|err| ImguiError::Setup(err.to_string()))?;
        let renderer = context
            .try_with_active(|context| -> Result<Renderer, ImguiError> {
                // Never write imgui.ini into the X-Plane folder.
                context
                    .set_ini_filename(None::<String>)
                    .map_err(|err| ImguiError::Setup(err.to_string()))?;
                config.apply(context)?;
                Renderer::new(context)
            })
            .map_err(|err| activation_error(err, ImguiError::Setup))?;

        // Shared between the window's callbacks and the `ImguiWindow` itself.
        let draw_state = Rc::new(RefCell::new(State {
            context,
            renderer,
            ui: Box::new(ui),
            fill_window: config.fills_window(),
            keyboard_focus: config.keyboard_focus_mode(),
            focus_outline: config.focus_outline_color(),
            last_frame: None,
            first_error: None,
        }));
        let state = Rc::clone(&draw_state);
        let (click_state, right_click_state, wheel_state, key_state) = (
            Rc::clone(&state),
            Rc::clone(&state),
            Rc::clone(&state),
            Rc::clone(&state),
        );
        let callbacks = WindowCallbacks::new(move |window| {
            let Ok(mut state) = draw_state.try_borrow_mut() else {
                return;
            };
            if let Err(err) = state.frame(window)
                && state.first_error.is_none()
            {
                crate::utils::log(&format!(
                    "[xplm-oxide] Dear ImGui frame failed (further errors not logged): {err}\n"
                ));
                state.first_error = Some(err);
            }
        })
        .on_mouse_click(move |window, x, y, status| {
            click_state
                .try_borrow_mut()
                .is_ok_and(|mut state| state.click(window, x, y, status, MouseButton::Left))
        })
        .on_right_click(move |window, x, y, status| {
            right_click_state
                .try_borrow_mut()
                .is_ok_and(|mut state| state.click(window, x, y, status, MouseButton::Right))
        })
        .on_mouse_wheel(move |window, wheel| {
            wheel_state
                .try_borrow_mut()
                .is_ok_and(|mut state| state.wheel(window, wheel))
        })
        .on_key(move |_window, event| {
            if let Ok(mut state) = key_state.try_borrow_mut() {
                state.key(event);
            }
        });
        let window = Window::create(options, callbacks).map_err(ImguiError::Window)?;
        Ok(Self { window, state })
    }

    /// The first error a frame hit, if any. Frames keep running after an error (it is also logged
    /// once), so this is for diagnosing a window that draws wrongly or not at all.
    #[must_use]
    pub fn frame_error(&self) -> Option<ImguiError> {
        self.state
            .try_borrow()
            .ok()
            .and_then(|state| state.first_error.clone())
    }
}

impl Deref for ImguiWindow {
    type Target = WindowRef;

    fn deref(&self) -> &WindowRef {
        &self.window
    }
}
