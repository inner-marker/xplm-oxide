# Progress

This is a listing of all of the symbols (functions, enums, types, etc.) from the XPLM SDK, version **4.4.0** (X-Plane 12.4.4 or newer). Symbols added in 4.4.0 are marked 🆕.

Wrappers for symbols newer than XPLM 4.0 are behind the Cargo feature for their SDK level, all on by default: `xplm410` (X-Plane 12.1.0), `xplm420` (12.3.0), `xplm430` (12.4.0) and `xplm440` (12.4.4). The level comes from the header's `#if defined(XPLM4N0)` guard, and each wrapper's documentation names its feature. Without any of them, the crate needs X-Plane 12.04 (XPLM 4.0). See [X-Plane versions and Cargo features](README.md#x-plane-versions-and-cargo-features).

## What's new in SDK 4.4.0

From the SDK release notes:

- New panel graphics API - native drawing for avionics and windows. Also supports native rendering of IMGUI.
- CEF support - browser-based contents for avionics and windows.
- Binding avionics displays to 3-d objects for EFBs and other live displays.
- Extending instancing support: aircraft/camera attachment and precision fixes.
- The new `XPLMReloadThisPlugin` API in XPLMPlugin reloads only the calling plugin.
- Modifier key access.
- Snow levels in weather.

## Priorities

- [x] [XPLMDataAccess](https://developer.x-plane.com/sdk/XPLMDataAccess/)
	- [x] Sharing data between plugins
- [x] [XPLMProcessing](https://developer.x-plane.com/sdk/XPLMProcessing/)
- [x] [XPLMCamera](https://developer.x-plane.com/sdk/XPLMCamera/)
	- [x] Example
- [x] [XPLMMenus](https://developer.x-plane.com/sdk/XPLMMenus/)
	- [x] additional menu functions
- [x] [XPLMPlugin](https://developer.x-plane.com/sdk/XPLMPlugin/)
	- [x] FINDING PLUGINS
	- [x] ENABLING/DISABLING PLUG-INS
	- [x] INTERPLUGIN MESSAGING
	- [x] `XPLMReloadThisPlugin` 🆕
- [x] [XPLMUtilities](https://developer.x-plane.com/sdk/XPLMUtilities/)
	- [x] File path utils
	- [x] Misc utils
	- [x] Commands
	- User Interaction (deprecated)
- [x] [XPLMScenery](https://developer.x-plane.com/sdk/XPLMScenery/)
	- [x] Library access (`lookup_objects`) and async loading (`load_object_async`)
- [x] [XPLMNavigation](https://developer.x-plane.com/sdk/XPLMNavigation/)
	- [x] Example
- [x] [XPLMInstance](https://developer.x-plane.com/sdk/XPLMInstance/) (see `examples/ex13_instances.rs`)
	- [x] Setting position
	- [x] Coordinate spaces and `XPLMCreateInstanceEx` 🆕
	- [x] Dataref and array dataref handling for instances
- [x] [XPLMPanelGraphics](https://developer.x-plane.com/sdk/XPLMPanelGraphics/) 🆕 (see `examples/ex12_panel_graphics.rs`)
	- The native drawing API for avionics and windows. See [Notes on Drawing](#notes-on-drawing).
	- [x] Primitives
	- [x] Fonts
	- [x] Texture atlas
	- [x] Radar texture
	- [x] Transform / scissors / masks
	- [x] Hot (touch) zones (the avionics touch handler is `BuiltInCallbacks::on_touch`)
	- [x] Retained drawing
	- [x] Synthetic vision
	- [x] Map display
	- [x] IMGUI helpers
- [ ] [XPLMDisplay](https://developer.x-plane.com/sdk/XPLMDisplay/)
	- [x] Avionics API (drawn with Panel Graphics)
	- [x] Window API (drawn with Panel Graphics)
	- [ ] Browser (CEF) content 🆕
	- [x] Avionics bound to objects, avionics in VR 🆕 (VR not yet tested with a headset)
	- [x] Key sniffers and hot keys
	- 3-D OpenGL drawing callbacks are not planned
- [x] [XPLMPlanes](https://developer.x-plane.com/sdk/XPLMPlanes/)
- [x] [XPLMWeather](https://developer.x-plane.com/sdk/XPLMWeather/)
- [x] [XPLMDefs](https://developer.x-plane.com/sdk/XPLMDefs/)
	- `VirtualKey`, `KeyFlags`, ASCII control codes; see the Defs section
- [x] [XPLMGraphics](https://developer.x-plane.com/sdk/XPLMGraphics/)
	- everything but raw OpenGL
	- [x] Local to world to local
	- [x] Drawing Text
	- [x] Drawing translucent dark box
	- no example (coordinates are shown in `ex9` and `ex13`)
	- OpenGL state and texture functions are not planned
- [x] [XPLMSound](https://developer.x-plane.com/sdk/XPLMSound/)
- [x] [XPLMMap](https://developer.x-plane.com/sdk/XPLMMap/)
	- map layers, icons and labels; the OpenGL layer drawing callback is not planned
- [x] [XPLMHost](https://developer.x-plane.com/sdk/XPLMHost/)
	- [x] Empty API
- [x] [XPStandardWidgets](https://developer.x-plane.com/sdk/XPStandardWidgets/)
	- every class but general graphics: builders, class operations and typed events ([plan 20](docs/sub-plans/archive/20-widgets.md)); checked in-sim 2026-12-04
- [ ] [XPUIGraphics](https://developer.x-plane.com/sdk/XPUIGraphics/)
	- not planned for now: only useful for custom widgets (plan 20)
- [x] [XPWidgetDefs](https://developer.x-plane.com/sdk/XPWidgetDefs/)
	- messages, dispatch modes and core properties; the mouse, key and geometry-change structs are not wrapped
- [x] [XPWidgets](https://developer.x-plane.com/sdk/XPWidgets/)
	- everything but custom widget classes and `XPGetWidgetForLocation` ([plan 20](docs/sub-plans/archive/20-widgets.md)); checked in-sim 2026-12-04
- [x] [XPWidgetUtils](https://developer.x-plane.com/sdk/XPWidgetUtils/)
	- `XPUFixedLayout`, `XPUMoveWidgetBy`, `XPUDefocusKeyboard`; the others are not planned for now (plan 20)

## Progress

This is a table of all of the functions, structs, and other symbols from the C headers and their status.

### Legend

- ✅ Implemented Directly
- ✳️ Implemented Indirectly
- ⚠️ Partially Implemented
- ❌ Not Implemented (see notes)
- 🆕 New in SDK 4.4.0

New struct fields are listed as `Struct.field`, since an existing wrapper has to be updated for each one.

---

### XPLMCamera

| Status | Function/Symbol Name | Notes |
| --- | --- | --- |
| ✅ | XPLMCameraControlDuration | `CameraControlDuration` |
| ✅ | XPLMCameraPosition_t | `CameraPosition` |
| ✳️ | XPLMCameraControl_f | a closure given to `CameraControlHandle::create` (or a plugin method, `create_plugin_fn`) |
| ✅ | XPLMControlCamera | `CameraControlHandle::create` |
| ✅ | XPLMDontControlCamera | `Drop` for `CameraControlHandle` (only if it still has the camera); `dont_control_camera` |
| ✅ | XPLMIsCameraBeingControlled | `is_camera_being_controlled` (any plugin); `CameraControlHandle::is_in_control` (this handle) |
| ✅ | XPLMReadCameraPosition | `read_camera_position` |

---

### XPLMDataAccess

#### READING AND WRITING DATA

| Status | Function/Symbol Name | Notes |
| --- | --- | --- |
| ✳️ | XPLMDataRef | |
| ✳️ | XPLMDataTypeID | |
| ✅| XPLMCountDataRefs | |
| ✅ | XPLMGetDataRefsByIndex | |
| ✅ | XPLMDataRefInfo_t | `DataRefInfo` (read only; filled in by `DataRef::info`) |
| ✅ | XPLMGetDataRefInfo | `DataRef::info` |
| ✳️ | XPLMFindDataRef | method of `DataRef` struct |
| ✅ | XPLMCanWriteDataRef | |
| ✅ | XPLMIsDataRefGood | |
| ✅ | XPLMGetDataRefTypes | |

#### DATA ACCESSORS

| Status | Function/Symbol Name | Notes |
| --- | --- | --- |
| ✳️ | XPLMGetDatai | method of respective type struct |
| ✳️ | XPLMSetDatai | method of respective type struct |
| ✳️ | XPLMGetDataf | method of respective type struct |
| ✳️ | XPLMSetDataf | method of respective type struct |
| ✳️ | XPLMGetDatad | method of respective type struct |
| ✳️ | XPLMSetDatad | method of respective type struct |
| ✳️ | XPLMGetDatavi | method of respective type struct |
| ✳️ | XPLMSetDatavi | method of respective type struct |
| ✳️ | XPLMGetDatavf | method of respective type struct |
| ✳️ | XPLMSetDatavf | method of respective type struct |
| ✳️ | XPLMGetDatab | method of respective type struct |
| ✳️ | XPLMSetDatab | method of respective type struct |

#### PUBLISHING YOUR PLUGIN'S DATA

| Status | Function/Symbol Name | Notes |
| --- | --- | --- |
| ✅ | XPLMGetDatai_f | the value-backed `create` accessors, and `PublishedDataRef`'s closures ([plan 21](docs/sub-plans/archive/21-closure-datarefs.md)) |
| ✅ | XPLMSetDatai_f | the value-backed `create` accessors, and `PublishedDataRef`'s closures ([plan 21](docs/sub-plans/archive/21-closure-datarefs.md)) |
| ✅ | XPLMGetDataf_f | the value-backed `create` accessors, and `PublishedDataRef`'s closures ([plan 21](docs/sub-plans/archive/21-closure-datarefs.md)) |
| ✅ | XPLMSetDataf_f | the value-backed `create` accessors, and `PublishedDataRef`'s closures ([plan 21](docs/sub-plans/archive/21-closure-datarefs.md)) |
| ✅ | XPLMGetDatad_f | the value-backed `create` accessors, and `PublishedDataRef`'s closures ([plan 21](docs/sub-plans/archive/21-closure-datarefs.md)) |
| ✅ | XPLMSetDatad_f | the value-backed `create` accessors, and `PublishedDataRef`'s closures ([plan 21](docs/sub-plans/archive/21-closure-datarefs.md)) |
| ✅ | XPLMGetDatavi_f | the value-backed `create` accessors, and `PublishedDataRef`'s array closures ([plan 21](docs/sub-plans/archive/21-closure-datarefs.md)) |
| ✅ | XPLMSetDatavi_f | the value-backed `create` accessors, and `PublishedDataRef`'s array closures ([plan 21](docs/sub-plans/archive/21-closure-datarefs.md)) |
| ✅ | XPLMGetDatavf_f | the value-backed `create` accessors, and `PublishedDataRef`'s array closures ([plan 21](docs/sub-plans/archive/21-closure-datarefs.md)) |
| ✅ | XPLMSetDatavf_f | the value-backed `create` accessors, and `PublishedDataRef`'s array closures ([plan 21](docs/sub-plans/archive/21-closure-datarefs.md)) |
| ✅ | XPLMGetDatab_f | the value-backed `create` accessors, and `PublishedDataRef`'s array closures ([plan 21](docs/sub-plans/archive/21-closure-datarefs.md)) |
| ✅ | XPLMSetDatab_f | the value-backed `create` accessors, and `PublishedDataRef`'s array closures ([plan 21](docs/sub-plans/archive/21-closure-datarefs.md)) |
| ✅ | XPLMRegisterDataAccessor | the value-backed `create` on each type, and `PublishedDataRefBuilder::register` (closures for every type; read-only and several types) |
| ✅ | XPLMUnregisterDataAccessor | on drop of a created dataref or a `PublishedDataRef` |

#### SHARING DATA BETWEEN MULTIPLE PLUGINS

| Status | Function/Symbol Name | Notes |
| --- | --- | --- |
| ✅ | XPLMDataChanged_f | the callback passed to `SharedData::share_with_callback` / `share_plugin_fn` |
| ✅ | XPLMShareData | `SharedData::share`, `share_with_callback`, `share_plugin_fn` |
| ✅ | XPLMUnshareData | `SharedData`'s `Drop` |

---

### XPLMDefs

Plan [12-defs.md](docs/sub-plans/12-defs.md) decided what's wrapped: plugin IDs, `KeyFlags`, `VirtualKey`, the ASCII control codes, `CursorStatus` and `MouseStatus`. The DLL macros are C-only, and `XPLMFixedString150_t` belongs to the weather wrapper.

For simplicity, only the section headers will be listed here rather than listing each individual constant or defined value.

| Status | Section Header | Notes |
| --- | --- | --- |
| ✅ | GLOBAL DEFINITIONS | plugin ID constants, the `KeyFlags` bitflags (including `CAPS_LOCK`), `MouseStatus`, `CursorStatus` |
| ✅ | ASCII Control Key Codes | `ASCII_*` as `u8` (Return, Escape, Tab, Backspace, arrows); digits and decimal point are `b'0'`…`b'9'`, `b'.'` |
| ✅ | Virtual Keys | `VirtualKey` enum (all 111 `XPLM_VK_*`); `KeyEvent::virtual_key` |

The following are a few individual items form the Defs header.

| Status | Function/Symbol Name | Notes |
| --- | --- | --- |
| | XPLMFixedString150_t | |
| ✅ | XPLMCursorStatus | `CursorStatus` enum |
| ✅ | XPLMMouseStatus | `MouseStatus` enum |
| ✅ | xplm_CapsLockFlag | 🆕 `KeyFlags::CAPS_LOCK`. Only reported by `XPLMGetModifierKeys`, never on a key event |

---

### XPLMDisplay

See [Notes on Drawing](#notes-on-drawing).

#### DRAWING CALLBACKS

These draw 3-D or full-screen OpenGL into the X-Plane world. Panel Graphics cannot draw here; use the Instance API for 3-D objects.

| Status | Function/Symbol Name | Notes |
| --- | --- | --- |
| ❌ | XPLMDrawingPhase | OpenGL drawing. Not planned. |
| ❌ | XPLMDrawCallback_f | OpenGL drawing. Not planned. |
| ❌ | XPLMRegisterDrawCallback | OpenGL drawing. Not planned. |
| ❌ | XPLMUnregisterDrawCallback | OpenGL drawing. Not planned. |

#### CONTENT TYPES

| Status | Function/Symbol Name | Notes |
| --- | --- | --- |
| ✅ | XPLMWindowContentType | 🆕 `WindowContentType` (`#[non_exhaustive]`), set in `WindowOptions::content_type` |
| ❌ | xplm_WindowContentTypeOpenGL | 🆕 legacy OpenGL bridge. Not planned; use Panel Graphics |
| ✅ | xplm_WindowContentTypePanelGraphics | 🆕 `WindowContentType::PanelGraphics`, the default |
| | xplm_WindowContentTypeBrowser | 🆕 CEF web view. Not valid when customizing built-in avionics |

#### AVIONICS API

| Status | Function/Symbol Name | Notes |
| --- | --- | --- |
| ✅ | XPLMDeviceID | `DeviceId` enum (`Mcdu3` behind `xplm430`) |
| ✳️ | XPLMAvionicsCallback_f | `BuiltInCallbacks::draw_before` (returns `BuiltInDrawing`) and `draw_after`; draw with Panel Graphics |
| ✳️ | XPLMAvionicsMouse_f | `on_screen_click`, `on_screen_right_click`, `on_bezel_click`, `on_bezel_right_click` on `BuiltInCallbacks` and `DeviceCallbacks` |
| ✳️ | XPLMAvionicsMouseWheel_f | `on_screen_wheel`, `on_bezel_wheel` (`MouseWheel`) on both callback builders |
| ✳️ | XPLMAvionicsCursor_f | `on_screen_cursor`, `on_bezel_cursor` on both callback builders |
| ✳️ | XPLMAvionicsKeyboard_f | `on_key` (`KeyEvent`) on both callback builders |
| ✅ | XPLMAvionicsID | `AvionicsRef` (copyable handle); `CustomizedAvionics` derefs to it |
| ✳️ | XPLMCustomizeAvionics_t | filled in by `CustomizedAvionics::register` from `BuiltInCallbacks` |
| ✳️ | XPLMCustomizeAvionics_t.contentType | 🆕 always Panel Graphics (browser content isn't valid here; OpenGL not planned) |
| ✅ | XPLMRegisterAvionicsCallbacksEx | `CustomizedAvionics::register`; fails if this plugin already customized the device (SDK 4.4.0-r2) |
| ✅ | XPLMGetAvionicsHandle | `AvionicsRef::built_in`; the same handle every time, this plugin's only (SDK 4.4.0-r2) |
| ✳️ | XPLMUnregisterAvionicsCallbacks | `Drop` for `CustomizedAvionics` |
| ✳️ | XPLMAvionicsScreenCallback_f | `DeviceCallbacks::new`; draw with Panel Graphics |
| ✳️ | XPLMAvionicsBezelCallback_f | `DeviceCallbacks::draw_bezel` (`BezelLight`); draw with Panel Graphics |
| ✳️ | XPLMAvionicsBrightness_f | `DeviceCallbacks::brightness` (`BrightnessInputs`; result clamped) |
| | XPLMAvionicsBrowserLoadFinished_f | 🆕 |
| | XPLMAvionicsBrowserLoadError_f | 🆕 |
| ✳️ | XPLMCreateAvionics_t | filled in by `AvionicsDevice::create` from `DeviceOptions` and `DeviceCallbacks` |
| ✳️ | XPLMCreateAvionics_t.contentType | 🆕 `DeviceOptions::content_type` (Panel Graphics only for now) |
| ✅ | XPLMCreateAvionics_t.windowWithChrome | 🆕 `DeviceOptions::window_with_chrome` |
| | XPLMCreateAvionics_t.browserLoadFinishedFunc | 🆕 new struct field; waits for browser (CEF) content (always null for now) |
| | XPLMCreateAvionics_t.browserLoadErrorFunc | 🆕 new struct field; waits for browser (CEF) content (always null for now) |
| ✅ | XPLMCreateAvionicsEx | `AvionicsDevice::create` |
| ✳️ | XPLMDestroyAvionics | `Drop` for `AvionicsDevice` |
| | XPLMAvionicsSetURL | 🆕 |
| | XPLMAvionicsRefresh | 🆕 |
| | XPLMAvionicsInjectScript | 🆕 |
| | XPLMAvionicsBrowserCallback_f | 🆕 Not wrapped. SDK 4.4.0-r2 contract: return the JSON through `XPLMReturnString` (NULL, any other pointer, or invalid JSON is a plugin error and the Promise resolves to null; return `"null"` for null) |
| | XPLMAvionicsAddBrowserFunction | 🆕 Not wrapped. SDK 4.4.0-r2: a name registers once per device; registering it again is reported and ignored (the first stays) |
| ✅ | XPLMSetObjectAvionics | 🆕 `AvionicsDevice::bind_object` (the device keeps the `ObjectRef` loaded while bound; clicks need `ATTR_manip_device` in the OBJ, see `ex22_avionics`) |
| ✅ | XPLMClearObjectAvionics | 🆕 `AvionicsDevice::unbind_object` (gives the `ObjectRef` back) |
| ✅ | XPLMIsAvionicsBound | `AvionicsRef::is_bound` |
| ✅ | XPLMSetAvionicsBrightnessRheo | `AvionicsRef::set_brightness_rheo` (clamped; NaN refused) |
| ✅ | XPLMGetAvionicsBrightnessRheo | `AvionicsRef::brightness_rheo` |
| ✅ | XPLMGetAvionicsBusVoltsRatio | `AvionicsRef::bus_volts_ratio` (`None` when not bound) |
| ✅ | XPLMIsCursorOverAvionics | `AvionicsRef::cursor_position` |
| ✅ | XPLMAvionicsNeedsDrawing | `AvionicsRef::needs_drawing` |
| ✅ | XPLMSetAvionicsPopupVisible | `AvionicsRef::set_popup_visible` |
| ✅ | XPLMIsAvionicsPopupVisible | `AvionicsRef::is_popup_visible` |
| ✅ | XPLMPopOutAvionics | `AvionicsRef::pop_out` |
| ✅ | XPLMIsAvionicsPoppedOut | `AvionicsRef::is_popped_out` |
| ✅ | XPLMSetAvionicsMappedToVR | 🆕 `AvionicsDevice::set_mapped_to_vr` (not tested in VR) |
| ✅ | XPLMIsAvionicsMappedToVR | 🆕 `AvionicsDevice::is_mapped_to_vr` |
| ✅ | XPLMTakeAvionicsKeyboardFocus | `AvionicsRef::take_keyboard_focus`; with NULL, `release_avionics_keyboard_focus()` (`xplm440`: NULL documented from SDK 4.4.0-r2) |
| ✅ | XPLMHasAvionicsKeyboardFocus | `AvionicsRef::has_keyboard_focus` |
| ✅ | XPLMGetAvionicsGeometry | `AvionicsRef::geometry` |
| ✅ | XPLMSetAvionicsGeometry | `AvionicsRef::set_geometry` |
| ✅ | XPLMGetAvionicsGeometryOS | `AvionicsRef::geometry_os` (`None` unless popped out) |
| ✅ | XPLMSetAvionicsGeometryOS | `AvionicsRef::set_geometry_os` (refused unless popped out) |

#### WINDOW API

| Status | Function/Symbol Name | Notes |
| --- | --- | --- |
| ✅ | XPLMWindowID | `WindowRef::as_raw()` |
| ✅ | XPLMDrawWindow_f | `WindowCallbacks::new(draw)`; draw with Panel Graphics |
| ✅ | XPLMHandleKey_f | `WindowCallbacks::on_key`, `KeyEvent` |
| ✅ | XPLMHandleMouseClick_f | `WindowCallbacks::on_mouse_click` / `on_right_click` |
| ✅ | XPLMHandleCursor_f | `WindowCallbacks::on_cursor` |
| ✅ | XPLMHandleMouseWheel_f | `WindowCallbacks::on_mouse_wheel`, `MouseWheel` |
| | XPLMBrowserLoadFinished_f | 🆕 |
| | XPLMBrowserLoadError_f | 🆕 |
| ✅ | XPLMWindowLayer | `WindowLayer` enum |
| ✅ | XPLMWindowDecoration | `WindowDecoration` enum |
| ✅ | XPLMCreateWindow_t | `WindowOptions` + `WindowCallbacks` |
| ✅ | XPLMCreateWindow_t.contentType | 🆕 from `WindowOptions::content_type` (Panel Graphics by default) |
| | XPLMCreateWindow_t.browserLoadFinishedFunc | 🆕 new struct field |
| | XPLMCreateWindow_t.browserLoadErrorFunc | 🆕 new struct field |
| ✅ | XPLMCreateWindowEx | `Window::create` |
| ❌ | XPLMCreateWindow | legacy (pre-XPLM300 windows); use `Window::create` (`XPLMCreateWindowEx`) |
| ✅ | XPLMDestroyWindow | `Drop` for `Window` |
| | XPLMWindowSetURL | 🆕 |
| | XPLMWindowRefresh | 🆕 |
| | XPLMWindowInjectScript | 🆕 |
| | XPLMBrowserCallback_f | 🆕 Not wrapped. SDK 4.4.0-r2 contract: return the JSON through `XPLMReturnString` (NULL, any other pointer, or invalid JSON is a plugin error and the Promise resolves to null; return `"null"` for null) |
| | XPLMWindowAddBrowserFunction | 🆕 Not wrapped. SDK 4.4.0-r2: a name registers once per window; registering it again is reported and ignored (the first stays) |
| ✅ | XPLMGetScreenSize | `get_screen_size() -> (i32, i32)`, the main window in pixels |
| ✅ | XPLMGetScreenBoundsGlobal | `get_screen_bounds_global() -> Rect` |
| ✅ | XPLMReceiveMonitorBoundsGlobal_f | internal; collected into `monitors_global()` |
| ✅ | XPLMGetAllMonitorBoundsGlobal | `monitors_global() -> Vec<Monitor>` (boxels; full-screen monitors only) |
| ✅ | XPLMReceiveMonitorBoundsOS_f | internal; collected into `monitors_os()` |
| ✅ | XPLMGetAllMonitorBoundsOS | `monitors_os() -> Vec<Monitor>` (OS pixels; every monitor) |
| ❌ | XPLMGetMouseLocation | deprecated in XPLM300; use `get_mouse_location_global()` |
| ✅ | XPLMGetMouseLocationGlobal | `get_mouse_location_global()` |
| ✅ | XPLMGetModifierKeys | 🆕 `get_modifier_keys() -> KeyFlags`, the live modifier state |
| ✅ | XPLMGetWindowGeometry | `WindowRef::geometry` |
| ✅ | XPLMSetWindowGeometry | `WindowRef::set_geometry` |
| ✅ | XPLMGetWindowGeometryOS | `WindowRef::geometry_os` (OS pixels; `None` unless popped out) |
| ✅ | XPLMSetWindowGeometryOS | `WindowRef::set_geometry_os` (`WindowError::NotPoppedOut` unless popped out) |
| ✅ | XPLMGetWindowGeometryVR | `WindowRef::vr_size` (`None` unless in VR; untested in VR) |
| ✅ | XPLMSetWindowGeometryVR | `WindowRef::set_vr_size` (`WindowError::NotInVr` unless in VR; untested in VR) |
| ✅ | XPLMGetWindowIsVisible | `WindowRef::is_visible` |
| ✅ | XPLMSetWindowIsVisible | `WindowRef::set_visible` |
| ✅ | XPLMWindowIsPoppedOut | `WindowRef::is_popped_out` |
| ✅ | XPLMWindowIsInVR | `WindowRef::is_in_vr` (untested in VR) |
| ✅ | XPLMSetWindowGravity | `WindowRef::set_gravity`, `WindowGravity` (clamped to 0–1; NaN refused) |
| ✅ | XPLMSetWindowResizingLimits | `WindowRef::set_resizing_limits` (negative or min > max refused) |
| ✅ | XPLMWindowPositioningMode | `WindowPositioningMode` enum |
| ✅ | XPLMSetWindowPositioningMode | `WindowRef::set_positioning_mode` |
| ✅ | XPLMSetWindowTitle | `WindowRef::set_title` |
| ❌ | XPLMGetWindowRefCon | the crate uses the refcon for a window's callbacks; closures capture what they need |
| ❌ | XPLMSetWindowRefCon | as `XPLMGetWindowRefCon`: setting it would break the window's callbacks |
| ✅ | XPLMTakeKeyboardFocus | `WindowRef::take_keyboard_focus`, `release_keyboard_focus()` |
| ✅ | XPLMHasKeyboardFocus | `WindowRef::has_keyboard_focus` |
| ✅ | XPLMBringWindowToFront | `WindowRef::bring_to_front` (own windows only, SDK 4.4.0-r2) |
| ✅ | XPLMIsWindowInFront | `WindowRef::is_in_front` |

#### KEY SNIFFERS

| Status | Function/Symbol Name | Notes |
| --- | --- | --- |
| ✅ | XPLMKeySniffer_f | `KeySniffer::register` closure: `FnMut(SniffedKey) -> SniffResult` |
| ✅ | XPLMRegisterKeySniffer | `KeySniffer::register(SniffOrder, …)` |
| ✅ | XPLMUnregisterKeySniffer | `Drop` for `KeySniffer` |

#### HOT KEYS

| Status | Function/Symbol Name | Notes |
| --- | --- | --- |
| ✅ | XPLMHotKey_f | `HotKey::register` closure |
| ✅ | XPLMHotKeyID | `HotKeyRef::as_raw()` |
| ✅ | XPLMRegisterHotKey | `HotKey::register` (description checked: no NUL, at most 511 bytes) |
| ✅ | XPLMUnregisterHotKey | `Drop` for `HotKey` |
| ✅ | XPLMCountHotKeys | `all_hot_keys()` |
| ✅ | XPLMGetNthHotKey | `all_hot_keys()` |
| ✅ | XPLMGetHotKeyInfo | `HotKeyRef::info() -> HotKeyInfo` (any plugin's; checked still registered) |
| ✅ | XPLMSetHotKeyCombination | `HotKeyRef::set_combination` (any plugin's; checked still registered) |

---

### XPLMGraphics

| Status | Function/Symbol Name | Notes |
| --- | --- | --- |
| ❌ | XPLMTextureID | raw OpenGL. Panel Graphics manages its own textures; see [Notes on Drawing](#notes-on-drawing) |
| ❌ | XPLMSetGraphicsState | raw OpenGL. See [Notes on Drawing](#notes-on-drawing) |
| ❌ | XPLMBindTexture2d | raw OpenGL. See [Notes on Drawing](#notes-on-drawing) |
| ❌ | XPLMGenerateTextureNumbers | raw OpenGL. See [Notes on Drawing](#notes-on-drawing) |
| ❌ | XPLMGetTexture | raw OpenGL. See [Notes on Drawing](#notes-on-drawing) |
| ✅ | XPLMWorldToLocal | |
| ✅ | XPLMLocalToWorld | |
| ✅ | XPLMDrawTranslucentDarkBox | `draw_translucent_box` |
| ✅ | XPLMFontID | `FontID` (`Basic`, `Proportional`; the rest are deprecated) |
| ✅ | XPLMDrawString | `draw_string` |
| ✅ | XPLMDrawNumber | `draw_number` |
| ✅ | XPLMGetFontDimensions | `get_font_dimensions` |
| ✅ | XPLMMeasureString | `measure_string` |

---

### XPLMHost

This is an empty header.

---

### XPLMInstance

| Status | Function/Symbol Name          | Notes                 |
| ------ | ----------------------------- | --------------------- |
| ✅      | XPLMInstanceRef               | `Instance` (never null; not `Clone` or `Send`) |
| ✅      | XPLMCreateInstance            | `Instance::create(&object, &datarefs)` |
| ✅      | XPLMInstanceSetAutoShift      | `Instance::set_auto_shift` |
| ✳️     | XPLMDestroyInstance           | `Drop` for `Instance` |
| ✅      | XPLMInstanceSetPosition       | `Instance::set_position` (checks the value count) |
| ✅      | XPLMInstanceSetPositionDouble | `Instance::set_position_double` |
| ✅      | XPLMCoordinateSpace_t         | 🆕 enum `CoordinateSpace` (aircraft index in the aircraft variants) |
| ✅      | xplm_CoordSpace_World         | 🆕 `CoordinateSpace::World` |
| ✅      | xplm_CoordSpace_AircraftInterior | 🆕 `CoordinateSpace::AircraftInterior { aircraft }` |
| ✅      | xplm_CoordSpace_AircraftExterior | 🆕 `CoordinateSpace::AircraftExterior { aircraft }` |
| ✅      | xplm_CoordSpace_Camera        | 🆕 `CoordinateSpace::Camera` |
| ✳️     | XPLMInstanceObject_t          | 🆕 built by `InstanceBuilder::object(&object, offset)` |
| ✳️     | XPLMCreateInstance_t          | 🆕 built by `InstanceBuilder` |
| ✅      | XPLMCreateInstanceEx          | 🆕 `Instance::builder()…build()` |
| ✅      | XPLMInstanceSetCoordinateSpace | 🆕 `Instance::set_coordinate_space` |

---

### XPLMMap

See [Notes on Drawing](#notes-on-drawing).

#### 1 DRAWING CALLBACKS

| Status | Function/Symbol Name | Notes |
| --- | --- | --- |
| ✳️ | XPLMMapLayerID | inside `MapLayer` |
| ✳️ | XPLMMapProjectionID | inside `MapProjection`, valid only for the callback it's given in |
| ✅ | XPLMMapStyle | `MapStyle` |
| ❌ | XPLMMapDrawingCallback_f | arbitrary OpenGL on a map layer; Panel Graphics cannot draw here. Not planned. |
| ✳️ | XPLMMapIconDrawingCallback_f | `MapLayerSpec::on_icons`; the closure gets `MapIcons` |
| ✳️ | XPLMMapLabelDrawingCallback_f | `MapLayerSpec::on_labels`; the closure gets `MapLabels` |

#### 2 LAYER MANAGEMENT CALLBACKS

| Status | Function/Symbol Name | Notes |
| --- | --- | --- |
| ✳️ | XPLMMapPrepareCacheCallback_f | `MapLayerSpec::on_prepare_cache`; the closure gets `MapCache` |
| ✳️ | XPLMMapWillBeDeletedCallback_f | internal: marks the `MapLayer` dead and frees its state |

#### 3 MAP LAYER CREATION AND DESTRUCTION

| Status | Function/Symbol Name | Notes |
| --- | --- | --- |
| ✅ | XPLMMapLayerType | `MapLayerType` |
| ✅ | XPLM_MAP_USER_INTERFACE | `MapId::UserInterface` |
| ✅ | XPLM_MAP_IOS | `MapId::Ios` |
| ✳️ | XPLMCreateMapLayer_t | `MapLayerSpec` |
| ✅ | XPLMCreateMapLayer | `MapLayer::create` (`MapNotCreated` without asking X-Plane if X-Plane hasn't created the map) |
| ✳️ | XPLMDestroyMapLayer | `Drop` for `MapLayer`, unless its map already deleted it |
| ✳️ | XPLMMapCreatedCallback_f | internal trampoline; serves `on_map_created` and `keep_in` (registered once, no refcon) |
| ✅ | XPLMRegisterMapCreationHook | `on_map_created(closure)` (one at a time); `MapLayerSpec::keep_in` uses it too |
| ✅ | XPLMMapExists | `map_exists` |

#### 4 MAP DRAWING

| Status | Function/Symbol Name | Notes |
| --- | --- | --- |
| ✅ | XPLMMapOrientation | `MapLayerOrientation` (not `MapOrientation`: Panel Graphics' map display has one) |
| ✅ | XPLMDrawMapIconFromSheet | `MapIcons::draw_icon` with an `IconSheet` and `IconPlacement` |
| ✅ | XPLMDrawMapLabel | `MapLabels::draw_label` |

#### 5 MAP PROJECTIONS

| Status | Function/Symbol Name | Notes |
| --- | --- | --- |
| ✅ | XPLMMapProject | `MapProjection::project` |
| ✅ | XPLMMapUnproject | `MapProjection::unproject` |
| ✅ | XPLMMapScaleMeter | `MapProjection::scale_meter` |
| ✅ | XPLMMapGetNorthHeading | `MapProjection::north_heading` |

---

### XPLMMenus

| Status | Function/Symbol Name | Notes |
| --- | --- | --- |
| ✳️ | XPLMMenuCheck | |
| ✳️ | XPLMMenuID | |
| ✳️ | XPLMMenuHandler_f | "trampoline" provided |
| ✅ | XPLMFindPluginsMenu | |
| ✅ | XPLMFindAircraftMenu | |
| ✳️ | XPLMCreateMenu | |
| ✳️ | XPLMDestroyMenu | implements `Drop` trait |
| ✳️ | XPLMClearAllMenuItems | method of `Menu` struct |
| ✳️ | XPLMAppendMenuItem | method of `Menu` struct |
| ✳️ | XPLMAppendMenuItemWithCommand | method of `Menu` struct |
| ✳️ | XPLMAppendMenuSeparator | method of `Menu` struct |
| ✳️ | XPLMSetMenuItemName | method of `Menu` struct |
| ✳️ | XPLMCheckMenuItem | method of `Menu` struct |
| ✳️ | XPLMCheckMenuItemState | method of `Menu` struct |
| ✳️ | XPLMEnableMenuItem | method of `Menu` struct |
| ✳️ | XPLMRemoveMenuItem | method of `Menu` struct; `remove_item_from` for menus you don't own |

---

### XPLMNavigation

#### NAVIGATION DATABASE ACCESS

| Status | Function/Symbol Name | Notes |
| --- | --- | --- |
| ✳️ | XPLMNavType | via bitflags `NavType` |
| ✳️ | XPLMNavRef | via struct `NavRef` |
| ✳️ | XPLM_NAV_NOT_FOUND | via error `NavRefError` |
| ✅ | XPLMGetFirstNavAid | |
| ✅ | XPLMGetNextNavAid | |
| ✅ | XPLMFindFirstNavAidOfType | |
| ✅ | XPLMFindLastNavAidOfType | |
| ✳️ | XPLMFindNavAid | via method of `NavRefCriteria` struct |
| ✳️ | XPLMGetNavAidInfo | via method `NavRef::get_info()` → `NavaidInfo` |

#### FLIGHT MANAGEMENT COMPUTER

| Status | Function/Symbol Name | Notes |
| --- | --- | --- |
| ✅ | XPLMCountFMSEntries | |
| ✅ | XPLMGetDisplayedFMSEntry | |
| ✅ | XPLMGetDestinationFMSEntry | |
| ✅ | XPLMSetDisplayedFMSEntry | |
| ✅ | XPLMSetDestinationFMSEntry | |
| ✳️ | XPLMGetFMSEntryInfo | `get_fms_entry_info()` → `FmsEntry` |
| ✅ | XPLMSetFMSEntryInfo | |
| ✅ | XPLMSetFMSEntryLatLon | |
| ✅ | XPLMClearFMSEntry | |
| ✳️ | XPLMNavFlightPlan | via enum `FlightPlan` |
| ✅ | XPLMCountFMSFlightPlanEntries | |
| ✅ | XPLMGetDisplayedFMSFlightPlanEntry | |
| ✅ | XPLMGetDestinationFMSFlightPlanEntry | |
| ✅ | XPLMSetDisplayedFMSFlightPlanEntry | |
| ✅ | XPLMSetDestinationFMSFlightPlanEntry | |
| ✅ | XPLMSetDirectToFMSFlightPlanEntry | |
| ✳️ | XPLMGetFMSFlightPlanEntryInfo | `get_fms_flight_plan_entry_info()` → `FmsEntry` |
| ✅ | XPLMSetFMSFlightPlanEntryInfo | |
| ✅ | XPLMSetFMSFlightPlanEntryLatLon | |
| ✅ | XPLMSetFMSFlightPlanEntryLatLonWithId | |
| ✅ | XPLMClearFMSFlightPlanEntry | |
| ✳️ | XPLMLoadFMSFlightPlan | `load_fms_flight_plan()`, device via enum `Side` |
| ✳️ | XPLMSaveFMSFlightPlan | `get_fms_flight_plan()`, device via enum `Side` |

#### GPS RECEIVER

| Status | Function/Symbol Name | Notes |
| --- | --- | --- |
| ✅ | XPLMGetGPSDestinationType | |
| ✅ | XPLMGetGPSDestination | |

---

### XPLMPanelGraphics

🆕 This entire header is new in SDK 4.4.0. It is X-Plane's native 2-D drawing API for avionics screens and windows, and is how this crate will support drawing. See [Notes on Drawing](#notes-on-drawing).

#### PANEL GRAPHICS primitives

| Status | Function/Symbol Name | Notes |
| --- | --- | --- |
| ✅ | XPLMVertex_t | `Vertex` (same layout, passed without copying) |
| ✅ | XPLMVertexColor_t | `ColorVertex` (same layout, passed without copying) |
| ✅ | XPLMLineCap_t | `LineCap` |
| ✅ | xplm_LineCapButt | `LineCap::Butt` |
| ✅ | xplm_LineCapRound | `LineCap::Round` |
| ✅ | xplm_LineCapSquare | `LineCap::Square` |
| ✅ | XPLMMakeColor | `Color::make`; `Color::rgba` packs the same ABGR in Rust |
| ✅ | XPLMSetLineCap | `set_line_cap` |
| ✅ | XPLMLines | `lines(LineShape::Segments, .., None, ..)` |
| ✅ | XPLMLinesWithWidth | `lines(LineShape::Segments, .., Some(width), ..)`; also `lines_with_width` |
| ✅ | XPLMLinesc | `lines_colored(LineShape::Segments, None, ..)` |
| ✅ | XPLMLinescWithWidth | `lines_colored(LineShape::Segments, Some(width), ..)` |
| ✅ | XPLMLinesStipple | `lines_stipple(LineShape::Segments, ..)` |
| ✅ | XPLMLineStrip | `lines(LineShape::Strip, .., None, ..)` |
| ✅ | XPLMLineStripWithWidth | `lines(LineShape::Strip, .., Some(width), ..)` |
| ✅ | XPLMLineStripc | `lines_colored(LineShape::Strip, None, ..)` |
| ✅ | XPLMLineStripcWithWidth | `lines_colored(LineShape::Strip, Some(width), ..)` |
| ✅ | XPLMLineStripStipple | `lines_stipple(LineShape::Strip, ..)` |
| ✅ | XPLMLineLoop | `lines(LineShape::Loop, .., None, ..)` |
| ✅ | XPLMLineLoopWithWidth | `lines(LineShape::Loop, .., Some(width), ..)` |
| ✅ | XPLMLineLoopc | `lines_colored(LineShape::Loop, None, ..)` |
| ✅ | XPLMLineLoopcWithWidth | `lines_colored(LineShape::Loop, Some(width), ..)` |
| ✅ | XPLMLineLoopStipple | `lines_stipple(LineShape::Loop, ..)` |
| ✅ | XPLMPolygon | `polygon` |
| ✅ | XPLMPolygonc | `polygon_colored` |
| ✅ | XPLMQuadstrip | `quadstrip` |
| ✅ | XPLMQuadstripc | `quadstrip_colored` |

#### PANEL GRAPHICS fonts

| Status | Function/Symbol Name | Notes |
| --- | --- | --- |
| ✅ | XPLMCharSet_t | `CharSet` enum |
| ✅ | xplm_CharSetDigits | `CharSet::Digits` |
| ✅ | xplm_CharSetASCII | `CharSet::Ascii` |
| ✅ | xplm_CharSetUnicode | `CharSet::Unicode` |
| ✅ | XPLMJustification_t | `Justification` enum |
| ✅ | xplm_JustLeft | `Justification::Left` |
| ✅ | xplm_JustCenter | `Justification::Center` |
| ✅ | xplm_JustRight | `Justification::Right` |
| ✅ | XPLMFontMetrics_t | `FontMetrics` |
| ✅ | XPLMFontHandle | owned by `Font` |
| ✅ | XPLMCreateFont | `Font::new` |
| ✅ | XPLMDestroyFont | `Drop` for `Font`, or for the last `RetainedDrawing` recorded with it |
| ✅ | XPLMFontAddFace | `Font::add_face` |
| ✅ | XPLMFontGetMetrics | `Font::metrics` |
| ✅ | XPLMFontMeasureString | `Font::measure` |
| ✅ | XPLMFontGetLineCount | `Font::line_count` |
| ✅ | XPLMFontFitForward | `Font::fit_forward` |
| ✅ | XPLMFontFitReverse | `Font::fit_reverse` |
| ✅ | XPLMFontDrawString | `Font::draw_string` |
| ✅ | XPLMFontDrawStringFixedSpacing | `Font::draw_text` with `TextLayout::FixedSpacing` |
| ✅ | XPLMFontDrawStringWordWrapped | `Font::draw_text` with `TextLayout::WordWrapped` |
| ✅ | XPLMFontDrawStringRotated | `Font::draw_text` with `TextLayout::Rotated` |

#### PANEL GRAPHICS Texture atlas

| Status | Function/Symbol Name | Notes |
| --- | --- | --- |
| ✅ | XPLMTextureAtlasRef | `AtlasBuilder` (filling) and `TextureAtlas` (baked) |
| ✅ | XPLMTextureVertex_t | `TextureVertex` |
| ✅ | XPLMCreateTextureAtlas | `AtlasBuilder::new` |
| ✅ | XPLMDestroyTextureAtlas | `Drop` for both (a baked atlas: or for the last `RetainedDrawing` recorded with it) |
| ✅ | XPLMTextureAtlasAddImageFile | `AtlasBuilder::add_file` |
| ✅ | XPLMTextureAtlasAddImageFileSet | `AtlasBuilder::add_file_set` |
| ✅ | XPLMTextureAtlasAddImage | `AtlasBuilder::add_pixels` |
| ✅ | XPLMTextureAtlasAddImageSet | `AtlasBuilder::add_pixel_set` |
| ✅ | XPLMTextureAtlasBake | `AtlasBuilder::bake` |
| ✅ | XPLMTextureAtlasGetImageWidth | `image_width` on both |
| ✅ | XPLMTextureAtlasGetImageHeight | `image_height` on both |
| ✅ | XPLMTextureAtlasDrawAt | `TextureAtlas::draw` with `ImageDraw::At` |
| ✅ | XPLMTextureAtlasDrawIn | `ImageDraw::In` |
| ✅ | XPLMTextureAtlasDrawStretched | `ImageDraw::Stretched` |
| ✅ | XPLMTextureAtlasDrawScaled | `ImageDraw::Scaled` |
| ✅ | XPLMTextureAtlasDrawMesh | `ImageDraw::Mesh` |

#### PANEL GRAPHICS radar texture

| Status | Function/Symbol Name | Notes |
| --- | --- | --- |
| ✅ | XPLMTextureSource | `TextureSource` |
| ✅ | xplm_Texture_WeatherRadar1 | `TextureSource::WeatherRadar1` |
| ✅ | xplm_Texture_WeatherRadar2 | `TextureSource::WeatherRadar2` |
| ✅ | XPLMTextureSourceDrawIn | `TextureSource::draw_in` |
| ✅ | XPLMTextureSourceDrawMesh | `TextureSource::draw_mesh` |

#### PANEL GRAPHICS transform/scissors/masks

| Status | Function/Symbol Name | Notes |
| --- | --- | --- |
| ✅ | XPLMTransformPush | `TransformScope::push` |
| ✅ | XPLMTransformPop | `Drop` for `TransformScope` |
| ✅ | XPLMTransformTranslate | `TransformScope::translate`; `TransformScope::window_local` translates to a window's corner |
| ✅ | XPLMTransformRotate | `TransformScope::rotate`; blocks `ScissorScope` until the scope ends |
| ✅ | XPLMTransformScale | `TransformScope::scale`; zero is refused. `TransformScope::window_top_left` flips Y for draw calls |
| ✅ | XPLMScissorPush | `ScissorScope::push` |
| ✅ | XPLMScissorPop | `Drop` for `ScissorScope` |
| ✅ | XPLMScissorSet | `ScissorScope::push(rect)` |
| ✅ | XPLMScissorIntersect | `ScissorScope::push_intersect` |
| ✅ | XPLMBeginSetupStencilMask | `StencilRecorder::begin` |
| ✅ | XPLMEndSetupStencilMask | `Drop` for `StencilRecorder` |
| ✅ | XPLMUseStencilMask | `Stencil::use_mask`, `Stencil::stop` |
| ✅ | XPLMClearStencilMask | `Stencil::clear` |

#### PANEL GRAPHICS Hot Zones

| Status | Function/Symbol Name | Notes |
| --- | --- | --- |
| ✅ | XPLMTouchZone | `TouchAction` |
| ✅ | xplm_TouchZone_Nothing | `TouchAction::Nothing` |
| ✅ | xplm_TouchZone_Command | `TouchAction::Command` |
| ✅ | xplm_TouchZone_Identifier | `TouchAction::Identifier` |
| ✅ | XPLMTouchEvent_f | `WindowCallbacks::on_touch` (closure takes a `TouchEvent`) |
| ✅ | XPLMTouchZoneSpec_t | `TouchZone` |
| ✅ | XPLMAccumulateTouchZone | `TouchZone::accumulate` |
| ✅ | XPLMAvionicsSetTouchEventHandler | `on_touch` on `BuiltInCallbacks` and `DeviceCallbacks` |
| ✅ | XPLMWindowSetTouchEventHandler | `WindowCallbacks::on_touch`, registered by `Window::create` |

#### PANEL GRAPHICS Retained Drawing

| Status | Function/Symbol Name | Notes |
| --- | --- | --- |
| ✅ | XPLMRetainedDrawing_t | `RetainedDrawing`; keeps alive the fonts, atlases, textures and retained drawings it was recorded with (the SDK says replaying after destroying one is undefined behaviour) |
| ✅ | XPLMBeginRetainedDrawing | `RetainedRecorder::begin`; inside or outside a draw callback (SDK 4.4.0-r2) |
| ✅ | XPLMEndRetainedDrawing | `RetainedRecorder::finish`; `Drop` discards |
| ✅ | XPLMDrawRetained | `RetainedDrawing::draw` |
| ✅ | XPLMDestroyRetainedDrawing | `Drop` for the last `RetainedDrawing` owner (a drawing replayed into another lives as long as that one) |

#### PANEL GRAPHICS synthetic vision

| Status | Function/Symbol Name | Notes |
| --- | --- | --- |
| ✅ | XPLMSVTFeatures | `SvtFeatures` (bitflags) |
| ✅ | xplm_SVT_Terrain | `SvtFeatures::TERRAIN` |
| ✅ | xplm_SVT_Runways | `RUNWAYS` |
| ✅ | xplm_SVT_Obstacles | `OBSTACLES` |
| ✅ | xplm_SVT_FlightPath | `FLIGHT_PATH` |
| ✅ | xplm_SVT_Traffic | `TRAFFIC` |
| ✅ | xplm_SVT_AirportSigns | `AIRPORT_SIGNS` |
| ✅ | xplm_SVT_ILSHoops | `ILS_HOOPS` |
| ✅ | xplm_SVT_HorizonHeading | `HORIZON_HEADING` |
| ✅ | xplm_SVT_All | `SvtFeatures::ALL_LAYERS` |
| ✅ | XPLMCreateSVT_t | `SvtDisplay::new(SvtSide, pixels_per_degree)` |
| ✅ | XPLMSVTDisplayRef | `SvtDisplay` |
| ✅ | XPLMCreateSVTDisplay | `SvtDisplay::new` |
| ✅ | XPLMDestroySVTDisplay | `Drop` for `SvtDisplay` |
| ✅ | XPLMSVTCustomData_t | `SvtOverrides` (`structSize` added in 4.4.0-r2, filled in by `SvtDisplay::draw_in`) |
| ✅ | XPLMSVTDisplayDrawIn | `SvtDisplay::draw_in` |

#### PANEL GRAPHICS map display

| Status | Function/Symbol Name | Notes |
| --- | --- | --- |
| ✅ | XPLMMapLayers | `MapDisplayLayers` (bitflags) |
| ✅ | xplm_Map_Nexrad | `NEXRAD` |
| ✅ | xplm_Map_clouds | `CLOUDS` (new in 4.4.0-r2) |
| ✅ | xplm_Map_color_IR | `COLOR_IR` (replaces `xplm_Map_IR` / `IR` from 4.4.0-b1; the later layers' values doubled) |
| ✅ | xplm_Map_Topo | `TOPO` |
| ✅ | xplm_Map_Terrain | `TERRAIN` |
| ✅ | xplm_Map_Water | `WATER` |
| ✅ | xplm_Map_EGPWS | `EGPWS` |
| ✅ | xplm_Map_raw_elev | `RAW_ELEVATION` |
| ✅ | xplm_Map_safe_taxi | `SAFE_TAXI` |
| ✅ | XPLMEGPWSStyle | `EgpwsStyle` |
| ✅ | xplm_EGPWS_Style_Blocky | `EgpwsStyle::Blocky` |
| ✅ | xplm_EGPWS_Style_Smooth | `EgpwsStyle::Smooth` |
| ✅ | XPLMMapCustomData_t | `MapOverrides` (orientation and true rotation merged into `MapOrientation`) |
| ✅ | XPLMCreateMap_t | `MapDisplay::new(SvtSide)` |
| ✅ | XPLMMapDisplayRef | `MapDisplay` |
| ✅ | XPLMMapDrawInfo_t | `MapView` |
| ✅ | XPLMCreateMapDisplay | `MapDisplay::new` |
| ✅ | XPLMDestroyMapDisplay | `Drop` for `MapDisplay` |
| ✅ | XPLMMapDisplayDrawIn | `MapDisplay::draw_in` |
| ✅ | XPLMMapDisplayProject | `MapDisplay::project` |
| ✅ | XPLMMapDisplayUnproject | `MapDisplay::unproject` |
| ✅ | XPLMMapDisplayScaleMeter | `MapDisplay::pixels_per_meter` |
| ✅ | XPLMMapDisplayGetNorthHeading | `MapDisplay::north_heading` |
| ✅ | XPLMMapDisplayGetTerrainAltitudes | `MapDisplay::terrain_altitudes` |

#### IMGUI HELPERS

| Status | Function/Symbol Name | Notes |
| --- | --- | --- |
| ✅ | XPLMDrawCall_t | `DrawCall` (borrows its `Texture`) + `ClipRect` |
| ✅ | XPLMMesh_t | `Mesh` of `MeshVertex` (20-byte layout) and `u16` indices |
| ✅ | XPLMCreateTexture | `Texture::from_rgba` |
| ✅ | XPLMDestroyTexture | `Drop` for `Texture`, or for the last `RetainedDrawing` recorded with it |
| ✅ | XPLMDrawCalls | `draw_calls`, validated first; refused while rotated |

---

### XPLMPlanes

#### USER AIRCRAFT ACCESS

| Status | Function/Symbol Name | Notes |
| --- | --- | --- |
| ✅ | XPLMInitResult | `InitResult` (`raw_enum!`); `InitFlightError` |
| ✅ | XPLMInitFlight | `init_flight(&Flight)`: typed description of every section of Laminar's format but the formation aircraft (X-Plane 12.4.4 ignores it), plus the undocumented keys that work (`Livery::Index`, `RealAt`, the payload total and CG offset, the slung weight, `start_with_running_engines`), checked, serialized to the JSON X-Plane reads; a livery index is checked against the aircraft's livery folders (`liveries`) when the flight is sent; `init_flight_json(&str)` passes JSON as it is |
| ✅ | XPLMUpdateFlight | `update_flight(&FlightUpdate)`; `update_flight_json(&str)` |
| ✅ | XPLMSetUsersAircraft | `set_users_aircraft(&Path)` (full path) |
| ✅ | XPLMPlaceUserAtAirport | `place_user_at_airport` |
| ✅ | XPLMPlaceUserAtLocation | `place_user_at_location` |

#### GLOBAL AIRCRAFT ACCESS

| Status | Function/Symbol Name | Notes |
| --- | --- | --- |
| ✅ | XPLM_USER_AIRCRAFT | `USER_AIRCRAFT` |
| ❌ | XPLMPlaneDrawState_t | deprecated; only used by `XPLMDrawAircraft` |
| ✅ | XPLMCountAircraft | `count_aircraft` → `AircraftCount` |
| ✅ | XPLMGetNthAircraftModel | `aircraft_model(index)` → `Option<AircraftModel>` |

#### EXCLUSIVE AIRCRAFT ACCESS

| Status | Function/Symbol Name | Notes |
| --- | --- | --- |
| ✳️ | XPLMPlanesAvailable_f | internal trampoline; the closure is kept by the crate (the SDK can't cancel the callback) |
| ✅ | XPLMAcquirePlanes | `PlanesAccess::acquire` / `acquire_or_wait` |
| ✳️ | XPLMReleasePlanes | `Drop` for `PlanesAccess` |
| ✅ | XPLMSetActiveAircraftCount | `PlanesAccess::set_active_aircraft_count` |
| ✅ | XPLMSetAircraftModel | `PlanesAccess::set_aircraft_model` (slot 0 refused) |
| ✅ | XPLMDisableAIForPlane | `PlanesAccess::disable_ai` |
| ❌ | XPLMDrawAircraft | deprecated 3-D OpenGL drawing; Panel Graphics cannot draw here. Use the Instance API |
| | XPLMReinitUsersPlane | deprecated |

---

### XPLMProcessing

| Status | Function/Symbol Name | Notes |
| --- | --- | --- |
| ✅ | XPLMFlightLoopPhaseType | |
| ✅ | XPLMFlightLoopID | |
| ✳️ | XPLMFlightLoop_f | |
| ✳️ | XPLMCreateFlightLoop_t | method of `FlightLoop` struct |
| ✳️ | XPLMCreateFlightLoop | method of `FlightLoop` struct |
| ✳️ | XPLMDestroyFlightLoop | method of `FlightLoop` struct |
| ✳️ | XPLMScheduleFlightLoop | method of `FlightLoop` struct |
| ❌ | XPLMGetElapsedTime | depreicated API, use `FlightLoop` struct methods |
| ❌ | XPLMGetCycleNumber | depreicated API, use `FlightLoop` struct methods |
| ❌ | XPLMRegisterFlightLoopCallback | depreicated API, use `FlightLoop` struct methods |
| ❌ | XPLMUnregisterFlightLoopCallback | depreicated API, use `FlightLoop` struct methods |
| ❌ | XPLMSetFlightLoopCallbackInterval | depreicated API, use `FlightLoop` struct methods |

---

### XPLMPlugin

#### FINDING PLUGINS

| Status | Function/Symbol Name      | Notes                         |
| ------ | ------------------------- | ----------------------------- |
| ✅      | XPLMGetMyID               |                               |
| ✅      | XPLMCountPlugins          |                               |
| ✅      | XPLMGetNthPlugin          |                               |
| ✅      | XPLMFindPluginByPath      |                               |
| ✅      | XPLMFindPluginBySignature |                               |
| ✅ | XPLMGetPluginInfo | `get_plugin_info` (fails for the plugin itself during `plugin_start`); `plugin_path` (the path only); `plugin_folder` (this plugin's folder, two levels above its `.xpl`) |

#### ENABLING/DISABLING PLUG-INS

| Status | Function/Symbol Name | Notes |
| ------ | -------------------- | ----- |
| ✅      | XPLMIsPluginEnabled  |       |
| ✅      | XPLMEnablePlugin     |       |
| ✅      | XPLMDisablePlugin    |       |
| ✅      | XPLMReloadPlugins    |       |
| ✅      | XPLMReloadThisPlugin | 🆕 reloads only the calling plugin |

#### INTERPLUGIN MESSAGING

| Status | Function/Symbol Name            | Notes |
| ------ | ------------------------------- | ----- |
| ✅      | XPLM_MSG_PLANE_CRASHED          |       |
| ✅      | XPLM_MSG_PLANE_LOADED           |       |
| ✅      | XPLM_MSG_AIRPORT_LOADED         |       |
| ✅      | XPLM_MSG_SCENERY_LOADED         |       |
| ✅      | XPLM_MSG_AIRPLANE_COUNT_CHANGED |       |
| ✅      | XPLM_MSG_PLANE_UNLOADED         |       |
| ✅      | XPLM_MSG_WILL_WRITE_PREFS       |       |
| ✅      | XPLM_MSG_LIVERY_LOADED          |       |
| ✅      | XPLM_MSG_ENTERED_VR             |       |
| ✅      | XPLM_MSG_EXITING_VR             |       |
| ✅      | XPLM_MSG_RELEASE_PLANES         |       |
| ✅      | XPLM_MSG_FMOD_BANK_LOADED       |       |
| ✅      | XPLM_MSG_FMOD_BANK_UNLOADING    |       |
| ✅      | XPLM_MSG_DATAREFS_ADDED         |       |
| ✅      | XPLM_MSG_WEATHER_DELIVERED      | 🆕 `XPLMMessage::WeatherDelivered { sync }` (XPLM 4.3) |
| ✅      | XPLM_MSG_PRO_LICENSE_CHANGED    | 🆕 `XPLMMessage::ProLicenseChanged(ProLicenseStatus)` (XPLM 4.4, SDK 4.4.0-r2) |
| ✅      | XPLMSendMessageToPlugin         | `send_plugin_message`; the parameter is lent (`Option<&mut T>`) for the synchronous call |

#### Features

Here are the features, represented as Strings.

| Status | Function/Symbol Name             | Notes          |
| ------ | -------------------------------- | -------------- |
| ✳️     | XPLM_WANTS_REFLECTIONS           | within an enum |
| ✳️     | XPLM_USE_NATIVE_PATHS            | within an enum |
| ✳️     | XPLM_USE_NATIVE_WIDGET_WINDOWS   | within an enum |
| ✳️     | XPLM_WANTS_DATAREF_NOTIFICATIONS | within an enum |

Here is the API for working with features.

| Status | Function/Symbol Name    | Notes                            |
| ------ | ----------------------- | -------------------------------- |
| ✳️     | XPLMFeatureEnumerator_f | called by `enumerate_features()` |
| ✳️     | XPLMHasFeature          | method of `XPLMFeature` enum     |
| ✳️     | XPLMIsFeatureEnabled    | method of `XPLMFeature` enum     |
| ✳️     | XPLMEnableFeature       | method of `XPLMFeature` enum     |
| ✅      | XPLMEnumerateFeatures   |                                  |

---

### XPLMScenery

| Status | Function/Symbol Name | Notes                                  |
| ------ | -------------------- | -------------------------------------- |
| ✅      | XPLMProbeType        | `ProbeType` (`raw_enum!`)              |
| ✅      | XPLMProbeResult      | `ProbeResult` (`raw_enum!`); `probe_terrain` returns `ProbeError` for misses and failures |
| ✅      | XPLMProbeRef         | `ProbeRef` (never null)                |
| ✅      | XPLMProbeInfo_t      | via Rust struct                        |
| ✅      | XPLMCreateProbe      | `create_probe` → `Result<ProbeRef, ProbeCreateError>` |
| ✳️     | XPLMDestroyProbe     | `XPLMProbeRef` implements `Drop` trait |
| ✅      | XPLMProbeTerrainXYZ  |                                        |

#### Magnetic Variation

| Status | Function/Symbol Name     | Notes |
| ------ | ------------------------ | ----- |
| ✅      | XPLMGetMagneticVariation |       |
| ✅      | XPLMDegTrueToDegMagnetic |       |
| ✅      | XPLMDegMagneticToDegTrue |       |

#### Object Drawing

| Status | Function/Symbol Name | Notes                                     |
| ------ | -------------------- | ----------------------------------------- |
| ✅      | XPLMObjectRef        | `ObjectRef` (never null; not `Clone`)     |
| ✅      | XPLMDrawInfo_t       | struct `ObjectDrawInfo`                   |
| ✅      | XPLMDrawInfoDouble_t | struct `ObjectDrawInfoDouble`             |
| ✳️     | XPLMObjectLoaded_f   | internal trampoline; the plugin passes a closure to `load_object_async` |
| ✅      | XPLMLoadObject       | `load_object` → `Result<ObjectRef, LoadObjectError>` |
| ✅      | XPLMLoadObjectAsync  | `load_object_async(path, on_loaded)`      |
| ❌      | XPLMDrawObjects      | deprecated 3-D drawing; Panel Graphics cannot draw here. Use the Instance API instead. |
| ✳️     | XPLMUnloadObject     | `Drop` for `ObjectRef` (one unload per load) |

#### Library Access

| Status | Function/Symbol Name | Notes |
| --- | --- | --- |
| ✳️ | XPLMLibraryEnumerator_f | internal; `lookup_objects` collects the paths |
| ✅ | XPLMLookupObjects | `lookup_objects` → `Result<Vec<String>, LookupObjectsError>` |

---

### XPLMSound

| Status | Function/Symbol Name | Notes |
| --- | --- | --- |
| ✅ | XPLMAudioBus | `AudioBus` |
| ✳️ | XPLMBankID | the `FmodBankLoaded` / `FmodBankUnloading` messages; not used elsewhere |
| ❌ | XPLMGetFMODStudio | needs FMOD's own headers and SDK (not in the X-Plane SDK), so not in the bindings |
| ❌ | XPLMGetFMODChannelGroup | as `XPLMGetFMODStudio` |
| ✳️ | XPLMPCMComplete_f | internal trampoline; `PcmSound::play_then`'s closure; frees the play's state |
| ✅ | XPLMPlayPCMOnBus | `PcmSound::play` / `play_then` → `PlayingSound`; samples kept alive until the sound ends |
| ✅ | XPLMStopAudio | `PlayingSound::stop` |
| ✅ | XPLMSetAudioPosition | `PlayingSound::set_position` |
| ✅ | XPLMSetAudioFadeDistance | `PlayingSound::set_fade_distance`, `make_2d` |
| ✅ | XPLMSetAudioVolume | `PlayingSound::set_volume` |
| ✅ | XPLMSetAudioPitch | `PlayingSound::set_pitch` |
| ✅ | XPLMSetAudioCone | `PlayingSound::set_cone` |

Sound files, not SDK symbols: `PcmSound::from_wav` (always), and `from_mp3`, `from_ogg` and `from_flac` behind the `mp3`, `ogg` and `flac` features ([plan 35](docs/sub-plans/archive/35-compressed-audio.md)).

---

### XPLMUtilities

#### Full and Relative Paths

| Status | Function/Symbol Name | Notes |
| --- | --- | --- |
| ✳️ | XPLMDataFileType | via enum `DataFileType` |
| ✅ | XPLMGetSystemPath | `get_system_path`; `xplane_relative_path` (a path relative to the X-Plane folder, for `load_object` and `IconSheet::new`) |
| ✅ | XPLMGetPrefsPath | |
| ✅ | XPLMGetDirectorySeparator | |
| ✅ | XPLMExtractFileAndPath | |
| ✅ | XPLMGetDirectoryContents | |
| ✅ | XPLMLoadDataFile | |
| ✅ | XPLMSaveDataFile | |
| | XPLMReturnString | 🆕 Not wrapped: only browser callbacks (not wrapped) return strings. Once per callback; NULL is an error; calling it outside a string-returning callback is a fatal plugin error |

#### X-PLANE MISC

| Status | Function/Symbol Name | Notes |
| --- | --- | --- |
| ✅ | XPLMHostApplicationID | |
| ✅ | XPLMLanguageCode | |
| ✅ | XPLMError_f | |
| ❌ | XPLMInitialized | deprecated in the XPLM API |
| ✅ | XPLMGetVersions | |
| ✅ | XPLMGetLanguage | |
| ✅ | XPLMProLicenseStatus | 🆕 `ProLicenseStatus` (`#[non_exhaustive]`; SDK 4.4.0-r2) |
| ✅ | XPLMGetProLicenseStatus | 🆕 `get_pro_license_status()` (SDK 4.4.0-r2) |
| ❌ | XPLMFindSymbol | not planned. Breaks the Rust theory of versioning |
| ✅ | XPLMSetErrorCallback | |
| ✅ | XPLMDebugString | |
| ✅ | XPLMSpeakString | |
| ✅ | XPLMGetVirtualKeyDescription | `VirtualKey::description` |
| ✅ | XPLMReloadScenery | |

#### Commands

| Status | Function/Symbol Name | Notes |
| --- | --- | --- |
| ✅ | XPLMCommandPhase | |
| ✅ | XPLMCommandRef | |
| ✅ | XPLMCommandCallback_f | |
| ✅ | XPLMFindCommand | |
| ✅ | XPLMCommandBegin | |
| ✅ | XPLMCommandEnd | |
| ✅ | XPLMCommandOnce | |
| ✅ | XPLMCreateCommand | |
| ✅ | XPLMRegisterCommandHandler | |
| ✳️ | XPLMUnregisterCommandHandler | included when implementing `Drop` trait |

#### X-PLANE USER INTERACTION

| Status | Function/Symbol Name | Notes |
| --- | --- | --- |
| ❌ | XPLMCommandKeyID | legacy API, already deprecated |
| ❌ | XPLMCommandButtonID | legacy API, already deprecated |
| ❌ | XPLMSimulateKeyPress | legacy API, already deprecated |
| ❌ | XPLMCommandKeyStroke | legacy API, already deprecated |
| ❌ | XPLMCommandButtonPress | legacy API, already deprecated |
| ❌ | XPLMCommandButtonRelease | legacy API, already deprecated |

---

### XPLMWeather

| Status | Function/Symbol Name | Notes |
| --- | --- | --- |
| ✅ | XPLMWeatherInfoWinds_t | `WindLayer` (`None` for an undefined layer) |
| ✅ | XPLMWeatherInfoClouds_t | `CloudLayer` |
| ✅ | XPLM_NUM_WIND_LAYERS | `WIND_LAYERS` |
| ✅ | XPLM_NUM_CLOUD_LAYERS | `CLOUD_LAYERS` |
| ✅ | XPLM_NUM_TEMPERATURE_LAYERS | `TEMPERATURE_LAYERS` |
| ✅ | XPLM_WIND_UNDEFINED_LAYER | `None` in `WeatherInfo::wind_layers` |
| ✅ | XPLM_TEMP_UNDEFINED_LAYER | 🆕 `-274`; `None` for a temperature in `WeatherInfo` |
| ✅ | XPLM_DEFAULT_WXR_RADIUS_NM | `DEFAULT_REPORT_RADIUS_NM` |
| ✅ | XPLM_DEFAULT_WXR_LIMIT_MSL_FT | `DEFAULT_REPORT_LIMIT_MSL_FT` |
| ✅ | XPLMWeatherInfo_t | `WeatherInfo`; `structSize` is the newest version both the build and the running X-Plane know |
| ✅ | XPLMWeatherInfo_t.snow_coverage_pct | 🆕 `WeatherInfo::snow_coverage` (ratio 0–1), feature `xplm440` |
| ✅ | XPLMGetMETARForAirport | `metar_for_airport` → `Option<String>` |
| ✅ | XPLMGetWeatherAtLocation | `weather_at_location` → `WeatherAtLocation { info, detailed }` |
| ✅ | XPLMBeginWeatherUpdate | `update_weather(mode, |batch| …)` begins the batch |
| ✅ | XPLMEndWeatherUpdate | `update_weather` always ends it, even if the closure panics (`WeatherUpdateMode`) |
| ✅ | XPLMSetWeatherAtLocation | `WeatherBatch::set_at_location` |
| ✅ | XPLMEraseWeatherAtLocation | `WeatherBatch::erase_at_location` |
| ✅ | XPLMSetWeatherAtAirport | `WeatherBatch::set_at_airport` |
| ✅ | XPLMEraseWeatherAtAirport | `WeatherBatch::erase_at_airport` |

---

### XPStandardWidgets

| Status | Function/Symbol Name | Notes |
| --- | --- | --- |
| ✅ | xpWidgetClass_* | `WidgetClass` (all but general graphics) |
| ✅ | xpWidgetClass_MainWindow, xpMainWindowStyle_*, xpProperty_MainWindowType, xpProperty_MainWindowHasCloseBoxes | `MainWindow` builder, `MainWindowStyle` |
| ✅ | xpMessage_CloseButtonPushed | `WidgetEvent::CloseButtonPushed` |
| ✅ | xpWidgetClass_SubWindow, xpSubWindowStyle_*, xpProperty_SubWindowType | `SubWindow` builder, `SubWindowStyle` |
| ✅ | xpWidgetClass_Button, xpPushButton …, xpButtonBehavior*, xpProperty_ButtonType, xpProperty_ButtonBehavior | `Button` builder (`push`, `check_box`, `radio`, `new`), `ButtonType`, `ButtonBehavior` |
| ✅ | xpProperty_ButtonState | `WidgetRef::is_checked`, `set_checked`; `Button::checked` |
| ✅ | xpMsg_PushButtonPressed | `WidgetEvent::PushButtonPressed` |
| ✅ | xpMsg_ButtonStateChanged | `WidgetEvent::ButtonStateChanged` |
| ✅ | xpWidgetClass_TextField, xpTextEntryField …, xpProperty_TextFieldType, xpProperty_PasswordMode, xpProperty_MaxCharacters | `TextField` builder, `TextFieldStyle`; the text is the descriptor |
| ✅ | xpProperty_EditFieldSelStart, xpProperty_EditFieldSelEnd | `WidgetRef::text_selection`, `set_text_selection` |
| ❌ | xpProperty_EditFieldSelDragStart, xpProperty_ScrollPosition, xpProperty_Font, xpProperty_ActiveEditSide | internal or rarely needed; `property_raw` reaches them |
| ✅ | xpMsg_TextFieldChanged | `WidgetEvent::TextFieldChanged` |
| ✅ | xpWidgetClass_ScrollBar, xpScrollBarType*, xpProperty_ScrollBarType, xpProperty_ScrollBarPageAmount | `ScrollBar` builder (`slider`, `page_amount`), `ScrollBarStyle` |
| ✅ | xpProperty_ScrollBarSliderPosition, xpProperty_ScrollBarMin, xpProperty_ScrollBarMax | `WidgetRef::scroll_position`, `set_scroll_position`, `scroll_range`, `set_scroll_range` |
| ❌ | xpProperty_ScrollBarSlop | internal to X-Plane |
| ✅ | xpMsg_ScrollBarSliderPositionChanged | `WidgetEvent::ScrollBarMoved` |
| ✅ | xpWidgetClass_Caption, xpProperty_CaptionLit | `Caption` builder (`lit`) |
| ❌ | xpWidgetClass_GeneralGraphics, xpShip …, xpProperty_GeneralGraphicsType | not planned for now (plan 20): a fixed set of icons |
| ✅ | xpWidgetClass_Progress, xpProperty_ProgressPosition, xpProperty_ProgressMin, xpProperty_ProgressMax | `ProgressBar` builder; `WidgetRef::progress_position`, `set_progress_position`, `progress_range`, `set_progress_range` |

### XPWidgetUtils

| Status | Function/Symbol Name | Notes |
| --- | --- | --- |
| ❌ | XPWidgetCreate_t, XPUCreateWidgets | not planned: the builders in `xplmwrap_standard_widgets` do its job |
| ✅ | XPUMoveWidgetBy | `WidgetRef::move_by` |
| ✅ | XPUFixedLayout | `WidgetRef::keep_children_in_place` |
| ❌ | XPUSelectIfNeeded | not planned for now (plan 20) |
| ✅ | XPUDefocusKeyboard | `WidgetRef::defocus_keyboard_on_click` (called from the crate's widget callback, as the SDK requires); `give_keyboard_focus_to_xplane` does the same at once |
| ❌ | XPUDragWidget | not planned for now (plan 20) |

### XPWidgetDefs

| Status | Function/Symbol Name | Notes |
| --- | --- | --- |
| ✅ | XPWidgetMessage (`xpMsg_*`) | `WidgetMessage` (the core messages); any number in `RawWidgetMessage` |
| ✅ | xpMsg_UserStart | `WIDGET_MESSAGE_USER_START` |
| ✅ | XPDispatchMode | `DispatchMode` |
| ✅ | XPWidgetPropertyID (`xpProperty_*`) | `WidgetProperty` (the core properties); any number with `property_raw` |
| ✅ | xpProperty_UserStart | `WIDGET_PROPERTY_USER_START` |
| ✳️ | XPWidgetFunc_t | a closure given to `WidgetRef::on_message`; returns `MessageHandled` |
| ✳️ | XPWidgetID | `Widget` (owns a root) and `WidgetRef` (a checked handle) |
| ❌ | XPMouseState_t, XPKeyState_t, XPWidgetGeometryChange_t | not wrapped: a raw message passes its parameters on as numbers |

### XPWidgets

| Status | Function/Symbol Name | Notes |
| --- | --- | --- |
| ✅ | XPCreateWidget | `Widget::create_root`, `WidgetRef::create_child` |
| ❌ | XPCreateCustomWidget | custom widget classes are not planned for now (plan 20) |
| ✅ | XPDestroyWidget | `Drop` for `Widget` (with its children) |
| ✅ | XPSendMessageToWidget | `WidgetRef::send_message` |
| ✅ | XPPlaceWidgetWithin | `WidgetRef::place_within` (refuses a root widget, which the SDK forbids) |
| ✅ | XPCountChildWidgets | `WidgetRef::children` |
| ✅ | XPGetNthChildWidget | `WidgetRef::children` |
| ✅ | XPGetParentWidget | `WidgetRef::parent` |
| ✅ | XPShowWidget | `WidgetRef::show` |
| ✅ | XPHideWidget | `WidgetRef::hide` |
| ✅ | XPIsWidgetVisible | `WidgetRef::is_visible` |
| ✅ | XPFindRootWidget | `WidgetRef::root` |
| ✅ | XPBringRootWidgetToFront | `WidgetRef::bring_to_front` |
| ✅ | XPIsWidgetInFront | `WidgetRef::is_in_front` |
| ✅ | XPGetWidgetGeometry | `WidgetRef::geometry` |
| ✅ | XPSetWidgetGeometry | `WidgetRef::set_geometry` |
| ❌ | XPGetWidgetForLocation | not planned for now (plan 20) |
| ✅ | XPGetWidgetExposedGeometry | `WidgetRef::exposed_geometry` |
| ✅ | XPSetWidgetDescriptor | `WidgetRef::set_descriptor` |
| ✅ | XPGetWidgetDescriptor | `WidgetRef::descriptor` |
| ✅ | XPGetWidgetUnderlyingWindow | `WidgetRef::underlying_window` → `WindowRef` (feature `xplm440`, for `WindowRef`) |
| ✅ | XPSetWidgetProperty | `WidgetRef::set_property`, `set_property_raw`, `set_enabled` |
| ✅ | XPGetWidgetProperty | `WidgetRef::property`, `property_raw`, `is_enabled` |
| ✅ | XPSetKeyboardFocus | `WidgetRef::take_keyboard_focus` |
| ✅ | XPLoseKeyboardFocus | `WidgetRef::lose_keyboard_focus` |
| ✅ | XPGetWidgetWithFocus | `widget_with_keyboard_focus`, `WidgetRef::has_keyboard_focus` |
| ✳️ | XPAddWidgetCallback | added to every widget the crate creates (destruction tracking and `on_message`) |
| ❌ | XPGetWidgetClassFunc | custom widget classes are not planned for now (plan 20) |

---

## Notes on Drawing

SDK 4.4.0 adds [XPLMPanelGraphics](#xplmpanelgraphics), X-Plane's native 2-D drawing API. It draws inside **avionics** drawing callbacks and **window** drawing callbacks, once the device or window is created with `contentType = xplm_WindowContentTypePanelGraphics`. X-Plane buffers the drawing commands and renders them itself, so plugins never touch OpenGL state. X-Plane is moving away from OpenGL, and this crate will support drawing through Panel Graphics rather than wrapping OpenGL.

In the tables above, that means:

- **Not done yet (blank):** drawing that Panel Graphics can do. This covers the avionics screen, bezel and customization callbacks, the window drawing callback, and the whole XPLMPanelGraphics API.
- **❌ Not planned:** drawing that Panel Graphics cannot do:
	- 3-D/world drawing callbacks (`XPLMRegisterDrawCallback` and friends);
	- OpenGL state and texture management in XPLMGraphics;
	- the OpenGL map-layer callback (`XPLMMapDrawingCallback_f`);
	- the legacy OpenGL content type;
	- deprecated aircraft and object drawing (`XPLMDrawAircraft`, `XPLMDrawObjects`).

  For 3-D objects, use the Instance API.
- Browser (CEF) content (`xplm_WindowContentTypeBrowser`) is a third option for avionics and windows; it involves no drawing calls at all.
- **Dear ImGui:** with the `imgui` cargo feature, `xplm_oxide::imgui::ImguiWindow` runs a Dear ImGui UI in a Panel Graphics window. It's built on the IMGUI helpers (`XPLMCreateTexture`, `XPLMDestroyTexture`, `XPLMDrawCalls`) and handles textures, drawing, input and keyboard focus itself. See `examples/ex11_imgui.rs`.
