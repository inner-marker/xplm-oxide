//! Camera control: take the camera from a menu, move it every frame, and give it back.
//!
//! **Plugins → Camera Control Example** has four items:
//!
//! 1. **Take camera (until view changes)**: X-Plane takes the camera back when you pick another
//!    view (e.g. press a view key).
//! 2. **Take camera (forever)**: the plugin keeps the camera until it gives it back.
//! 3. **Release camera**: drops the handle, which gives the camera back.
//! 4. **Log camera status**: logs who controls the camera and where it is.
//!
//! While the plugin has the camera, it's placed 0.001° (about 110 m) north of the aircraft, at
//! the aircraft's altitude, looking south at it. Every step is logged to `Log.txt` with the prefix
//! `camera_control:`.
//!
//! # How it works
//!
//! A [`CameraControlHandle`] controls the camera while it exists. It's kept in the plugin struct,
//! and its callback (`on_camera_control`) reaches the plugin through `create_plugin_fn`. Taking
//! the camera again replaces the old handle; dropping it (here, setting the field to `None`)
//! releases the camera.

use xplm_oxide::prelude::*;

/// The plugin's state: the camera handle, the menu and the aircraft's position datarefs.
#[xplm_plugin(
    name = "Camera Control Example",
    signature = "com.innermarker.camera_control",
    description = "A camera control example in Rust, demonstrating the use of the xplm-oxide crate.",
    new = CameraControlPlugin::new,
)]
pub struct CameraControlPlugin {
    /// Controls the camera while `Some`. Dropping it gives the camera back.
    camera_control: Option<CameraControlHandle>,
    /// How many times the camera callback ran since the camera was last taken.
    callback_calls: u32,

    /// The plugin's menu, and its items' indexes.
    menu: Option<Menu>,
    take_until_view_changes_item: Option<MenuItemIndex>,
    take_forever_item: Option<MenuItemIndex>,
    release_item: Option<MenuItemIndex>,
    status_item: Option<MenuItemIndex>,

    /// The aircraft's latitude, longitude and elevation.
    plane_lat: Option<DataRefDouble>,
    plane_lon: Option<DataRefDouble>,
    plane_alt: Option<DataRefDouble>,
}

impl CameraControlPlugin {
    fn new() -> Self {
        Self {
            camera_control: None,
            callback_calls: 0,
            menu: None,
            take_until_view_changes_item: None,
            take_forever_item: None,
            release_item: None,
            status_item: None,
            plane_lat: None,
            plane_lon: None,
            plane_alt: None,
        }
    }

    /// The camera callback: X-Plane calls it every frame while the plugin has the camera.
    /// Returns `true` to keep the camera, `false` to give it back.
    fn on_camera_control(
        &mut self,
        position: &mut CameraPosition,
        is_losing_control: bool,
    ) -> bool {
        if is_losing_control {
            // X-Plane is taking the camera back (e.g. the user picked another view). The return
            // value is ignored.
            log_msg("camera_control: X-Plane took the camera back\n");
            return false;
        }

        self.callback_calls = self.callback_calls.saturating_add(1);
        if self.callback_calls == 1 {
            log_msg("camera_control: camera callback is running\n");
        }

        if let Some(new_position) = self.camera_position_near_plane() {
            *position = new_position;
            true
        } else {
            log_msg("camera_control: aircraft position unavailable; giving the camera back\n");
            false
        }
    }

    /// 0.001° north of the aircraft, at its altitude, looking south. `None` if a dataref is
    /// missing.
    fn camera_position_near_plane(&self) -> Option<CameraPosition> {
        let lat = self.plane_lat.as_ref()?.get();
        let lon = self.plane_lon.as_ref()?.get();
        let alt = self.plane_alt.as_ref()?.get();

        let (x, y, z) = world_to_local_coordinates(lat + 0.001, lon, alt);
        Some(CameraPosition {
            x: to_f32(x),
            y: to_f32(y),
            z: to_f32(z),
            pitch: 0.0,
            heading: 180.0, // looking south, back at the aircraft
            roll: 0.0,
            zoom: 1.0,
        })
    }

    /// Take the camera. Replacing an existing handle is fine: the new one takes over, and
    /// dropping the old one leaves the camera alone.
    fn take_camera(&mut self, duration: CameraControlDuration) {
        self.callback_calls = 0;
        self.camera_control = Some(CameraControlHandle::create_plugin_fn(
            duration,
            Self::on_camera_control,
        ));
        log_msg(&format!("camera_control: took the camera ({duration:?})\n"));
        Self::log_status(self.camera_control.as_ref());
    }

    /// Give the camera back by dropping the handle.
    fn release_camera(&mut self) {
        match self.camera_control.take() {
            Some(handle) => {
                let had_camera = handle.is_in_control();
                drop(handle);
                log_msg(&format!(
                    "camera_control: released the handle (it had the camera: {had_camera})\n"
                ));
            }
            None => log_msg("camera_control: nothing to release\n"),
        }
        Self::log_status(self.camera_control.as_ref());
    }

    /// Log who controls the camera and where it is.
    fn log_status(handle: Option<&CameraControlHandle>) {
        let mine = handle.is_some_and(CameraControlHandle::is_in_control);
        let position = read_camera_position();
        log_msg(&format!(
            "camera_control: status: any plugin controls the camera: {:?}; this plugin: {mine}; \
             camera at x {:.0}, y {:.0}, z {:.0}, heading {:.0}\n",
            is_camera_being_controlled(),
            position.x,
            position.y,
            position.z,
            position.heading,
        ));
    }

    /// The menu handler: dispatch on the chosen item.
    fn on_menu_item(&mut self, item: Option<MenuItemIndex>) {
        let Some(item) = item else {
            return;
        };
        if Some(item) == self.take_until_view_changes_item {
            self.take_camera(CameraControlDuration::UntilViewChanges);
        } else if Some(item) == self.take_forever_item {
            self.take_camera(CameraControlDuration::Forever);
        } else if Some(item) == self.release_item {
            self.release_camera();
        } else if Some(item) == self.status_item {
            log_msg(&format!(
                "camera_control: callback ran {} times since the camera was taken\n",
                self.callback_calls
            ));
            Self::log_status(self.camera_control.as_ref());
        }
    }

    /// Build Plugins → Camera Control Example. Logs and gives up on any failure.
    fn create_menu(&mut self) {
        let Some(plugins_menu) = get_plugin_menu_id() else {
            log_msg("camera_control: plugins menu unavailable\n");
            return;
        };
        let parent_item = match append_item_to(plugins_menu, "Camera Control Example") {
            Ok(item) => item,
            Err(err) => {
                log_msg(&format!("camera_control: could not add the menu: {err}\n"));
                return;
            }
        };
        let mut menu = match Menu::create_with_plugin_handler(
            "Camera Control Example",
            Some(plugins_menu),
            parent_item.as_raw(),
            Self::on_menu_item,
        ) {
            Ok(menu) => menu,
            Err(err) => {
                log_msg(&format!(
                    "camera_control: could not create the menu: {err}\n"
                ));
                return;
            }
        };
        self.take_until_view_changes_item =
            menu.append_item("Take camera (until view changes)").ok();
        self.take_forever_item = menu.append_item("Take camera (forever)").ok();
        self.release_item = menu.append_item("Release camera").ok();
        self.status_item = menu.append_item("Log camera status").ok();
        self.menu = Some(menu);
    }
}

/// Narrow a local coordinate to the `f32` X-Plane's camera struct holds.
///
/// Local coordinates are within a few hundred kilometres of the origin, so `f32` keeps them to
/// well under a metre.
// Rust has no lossy float conversion without `as`, and `f32::from` only widens.
#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "deliberately narrowing f64 to f32 for the SDK struct"
)]
fn to_f32(value: f64) -> f32 {
    value as f32
}

/// Find an `f64` dataref by name, logging the error and returning `None` if it can't be found.
///
/// `DataRefDouble::find` returns a `Result`, because the dataref might not exist (a typo in the
/// name, or an X-Plane version without it). Matching on the result lets the plugin carry on
/// without that dataref instead of crashing X-Plane.
fn find_dataref(name: &str) -> Option<DataRefDouble> {
    match DataRefDouble::find(name) {
        Ok(dataref) => Some(dataref),
        Err(err) => {
            log_msg(&format!(
                "camera_control: failed to find dataref {name}: {err}\n"
            ));
            None
        }
    }
}

impl Plugin for CameraControlPlugin {
    fn plugin_start(&mut self) {
        // If a lookup fails, `find_dataref` logs it and stores `None`; the camera callback then
        // gives the camera back instead of panicking.
        self.plane_lat = find_dataref("sim/flightmodel/position/latitude");
        self.plane_lon = find_dataref("sim/flightmodel/position/longitude");
        self.plane_alt = find_dataref("sim/flightmodel/position/elevation");
        self.create_menu();
    }

    fn plugin_stop(&mut self) {
        // Dropping the handle gives the camera back while X-Plane is still running.
        self.camera_control = None;
        self.menu = None;
    }

    fn plugin_enable(&mut self) {}
    fn plugin_disable(&mut self) {}
    fn plugin_receive_message(&mut self, _msg: PluginMessage) {}
}
