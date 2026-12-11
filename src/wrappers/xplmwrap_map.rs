//! Wrapper for the `XPLMMap` C header: your own layers, with icons and labels, on X-Plane's maps.
//!
//! X-Plane has two maps a plugin can draw on: the map window ([`MapId::UserInterface`]) and the
//! instructor station ([`MapId::Ios`]). A [`MapLayer`] belongs to one of them, and draws through
//! closures X-Plane calls while it draws the map:
//!
//! - **icons** ([`MapLayerSpec::on_icons`]): cells of a PNG icon sheet, with [`MapIcons::draw_icon`];
//! - **labels** ([`MapLayerSpec::on_labels`]): text, with [`MapLabels::draw_label`];
//! - **prepare cache** ([`MapLayerSpec::on_prepare_cache`]): when the map's total area changes, to
//!   work out ahead of time anything the drawing needs.
//!
//! Each closure gets the map's projection, to turn latitude and longitude into map coordinates
//! ([`MapProjection::project`]). The projection is only valid during the call, so the types don't
//! let it (or the icon and label drawing) outlive it.
//!
//! # Layers live and die with their map
//!
//! A layer belongs to X-Plane's *map*, which isn't the same as the map *window*. Seen in X-Plane
//! 12.4.4 (the SDK doesn't say):
//!
//! - the map window's map doesn't exist until the window is **first opened**: X-Plane creates it
//!   then;
//! - after that it stays for the session: through closing and reopening the window, a new flight,
//!   a change of aircraft and a scenery reload. A layer in it keeps drawing whenever the window
//!   shows;
//! - the instructor station's map ([`MapId::Ios`]) doesn't exist until the IOS is opened (its
//!   lifetime after that hasn't been checked).
//!
//! If X-Plane does destroy a map, it deletes every layer in it; the [`MapLayer`] then reports
//! [`is_alive`](MapLayer::is_alive) `false`, and dropping it does nothing. So to have a layer from
//! a plugin's start, use [`MapLayerSpec::keep_in`]: it creates the layer now if the map exists,
//! and again each time X-Plane creates the map. ([`on_map_created`] is the SDK's hook underneath,
//! for anything else.)
//!
//! X-Plane's arbitrary OpenGL drawing callback for map layers isn't wrapped: this crate doesn't
//! do OpenGL drawing.
//!
//! Every call here is main thread only.

use std::cell::{Cell, RefCell};
use std::ffi::{CStr, CString, c_void};
use std::marker::PhantomData;
use std::ptr::NonNull;
use std::rc::{Rc, Weak};

use xplm_oxide_sys::xplm_map as xplmmap;

use crate::utils::{catch_panic, log};

// ==============================================================
// Maps and enums

/// One of X-Plane's maps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MapId {
    /// The map window (`XPLM_MAP_USER_INTERFACE`).
    UserInterface,
    /// The instructor operator station (`XPLM_MAP_IOS`).
    Ios,
}

impl MapId {
    /// The SDK's name for the map, as a C string.
    fn c_name(self) -> &'static CStr {
        let bytes: &'static [u8] = match self {
            Self::UserInterface => xplmmap::XPLM_MAP_USER_INTERFACE,
            Self::Ios => xplmmap::XPLM_MAP_IOS,
        };
        // The bindings' constants are NUL-terminated byte strings with no NUL inside.
        CStr::from_bytes_with_nul(bytes).unwrap_or(c"")
    }

    /// The map with the SDK's name `name`, if it's one of the two this crate knows.
    fn from_c_name(name: &CStr) -> Option<Self> {
        [Self::UserInterface, Self::Ios]
            .into_iter()
            .find(|map| map.c_name() == name)
    }
}

/// Whether X-Plane has created a map (`XPLMMapExists`). Only then can layers be created in it.
///
/// Not whether its window is showing: X-Plane creates the map window's map when the window is
/// first opened, then keeps it while the window is closed (see the [module docs](self)). Before
/// the user first opens the map, it's `false`.
#[must_use]
pub fn map_exists(map: MapId) -> bool {
    // SAFETY: a static NUL-terminated string.
    unsafe { xplmmap::XPLMMapExists(map.c_name().as_ptr()) != 0 }
}

raw_enum! {
    /// The map style the user picked (`XPLMMapStyle`).
    pub enum MapStyle: xplmmap::XPLMMapStyle {
        /// VFR sectional.
        VfrSectional = xplmmap::xplm_MapStyle_VFR_Sectional.cast_signed(),
        /// IFR low enroute.
        IfrLowEnroute = xplmmap::xplm_MapStyle_IFR_LowEnroute.cast_signed(),
        /// IFR high enroute.
        IfrHighEnroute = xplmmap::xplm_MapStyle_IFR_HighEnroute.cast_signed(),
    }
}

raw_enum! {
    /// Where a layer sits (`XPLMMapLayerType`): every fill layer is drawn under every markings
    /// layer.
    pub enum MapLayerType: xplmmap::XPLMMapLayerType {
        /// Covers a lot of the map, like weather or terrain.
        Fill = xplmmap::xplm_MapLayer_Fill.cast_signed(),
        /// Marks particular places, like navaids or airports.
        Markings = xplmmap::xplm_MapLayer_Markings.cast_signed(),
    }
}

raw_enum! {
    /// What an icon's or label's rotation is relative to (`XPLMMapOrientation`).
    pub enum MapLayerOrientation: xplmmap::XPLMMapOrientation {
        /// The map: 0° is the map's up, which may not be north (see
        /// [`MapProjection::north_heading`]), and turns with the map.
        Map = xplmmap::xplm_MapOrientation_Map.cast_signed(),
        /// The screen: 0° is up on the screen, whatever the map does.
        Ui = xplmmap::xplm_MapOrientation_UI.cast_signed(),
    }
}

/// What went wrong with a map layer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MapError {
    /// X-Plane hasn't created the map (see [`map_exists`]), so a layer can't be created in it.
    MapNotCreated(MapId),
    /// X-Plane didn't create the layer.
    CreateFailed,
    /// A name, label or path contains a NUL byte, so it can't be passed to X-Plane.
    ContainsNul(String),
}

impl std::fmt::Display for MapError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::MapNotCreated(map) => write!(f, "X-Plane hasn't created the {map:?} map"),
            Self::CreateFailed => f.write_str("X-Plane didn't create the map layer"),
            Self::ContainsNul(text) => write!(f, "contains a NUL byte: {text:?}"),
        }
    }
}

impl std::error::Error for MapError {}

fn c_string(text: &str) -> Result<CString, MapError> {
    CString::new(text).map_err(|_| MapError::ContainsNul(text.to_owned()))
}

// ==============================================================
// Projections and views

/// A rectangle on the map, in map units.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct MapBounds {
    /// Left edge.
    pub left: f32,
    /// Top edge.
    pub top: f32,
    /// Right edge.
    pub right: f32,
    /// Bottom edge.
    pub bottom: f32,
}

impl MapBounds {
    /// The bounds X-Plane passes, as `[left, top, right, bottom]`; all zero for a null pointer.
    ///
    /// # Safety
    ///
    /// `raw` is null or points to four readable `f32`s.
    unsafe fn from_raw(raw: *const f32) -> Self {
        if raw.is_null() {
            return Self::default();
        }
        // SAFETY: four readable floats (the caller's guarantee).
        let [left, top, right, bottom] = unsafe { raw.cast::<[f32; 4]>().read() };
        Self {
            left,
            top,
            right,
            bottom,
        }
    }
}

/// The map's projection, for the length of one layer callback: turns latitude and longitude into
/// map coordinates and back.
#[derive(Debug)]
pub struct MapProjection<'a> {
    raw: xplmmap::XPLMMapProjectionID,
    /// Ties the projection to the callback it was given in.
    _callback: PhantomData<&'a ()>,
}

impl MapProjection<'_> {
    /// Map coordinates of a latitude and longitude, in degrees (`XPLMMapProject`).
    #[must_use]
    pub fn project(&self, latitude: f64, longitude: f64) -> (f32, f32) {
        let (mut x, mut y) = (0.0, 0.0);
        // SAFETY: the projection X-Plane passed to this callback, still running; two writable
        // floats.
        unsafe { xplmmap::XPLMMapProject(self.raw, latitude, longitude, &raw mut x, &raw mut y) };
        (x, y)
    }

    /// Latitude and longitude, in degrees, of map coordinates (`XPLMMapUnproject`).
    #[must_use]
    pub fn unproject(&self, x: f32, y: f32) -> (f64, f64) {
        let (mut latitude, mut longitude) = (0.0, 0.0);
        // SAFETY: as in `project`.
        unsafe {
            xplmmap::XPLMMapUnproject(self.raw, x, y, &raw mut latitude, &raw mut longitude);
        }
        (latitude, longitude)
    }

    /// How many map units one metre is, at map coordinates `x`, `y` (`XPLMMapScaleMeter`).
    #[must_use]
    pub fn scale_meter(&self, x: f32, y: f32) -> f32 {
        // SAFETY: as in `project`.
        unsafe { xplmmap::XPLMMapScaleMeter(self.raw, x, y) }
    }

    /// The heading of true north at `x`, `y`, in degrees clockwise from the map's up
    /// (`XPLMMapGetNorthHeading`): add it to a true heading to draw it with
    /// [`MapLayerOrientation::Map`].
    #[must_use]
    pub fn north_heading(&self, x: f32, y: f32) -> f32 {
        // SAFETY: as in `project`.
        unsafe { xplmmap::XPLMMapGetNorthHeading(self.raw, x, y) }
    }
}

/// What the map is showing, given to the icon and label closures.
#[derive(Debug)]
pub struct MapLayerView<'a> {
    /// The visible part of the map, in map units.
    pub bounds: MapBounds,
    /// 0 is the whole map visible; negative is zoomed out beyond it; fully zoomed in may be over 30.
    pub zoom_ratio: f32,
    /// Map units per user interface unit (a boxel in the map window).
    pub map_units_per_ui_unit: f32,
    /// The map style; `None` for one this crate doesn't know.
    pub style: Option<MapStyle>,
    /// The projection, for this call.
    pub projection: MapProjection<'a>,
}

/// What the prepare-cache closure gets: the map's whole area and the projection, which won't
/// change until the next call.
#[derive(Debug)]
pub struct MapCache<'a> {
    /// The most the map will draw until the next prepare-cache call, in map units.
    pub total_bounds: MapBounds,
    /// The projection; the same in every draw until the next prepare-cache call.
    pub projection: MapProjection<'a>,
}

/// A PNG icon sheet: an image divided into a grid of equal cells, each an icon.
///
/// X-Plane loads it once and keeps it while it's drawn every frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IconSheet {
    /// Relative to the X-Plane folder, as `XPLMDrawMapIconFromSheet` wants.
    path: CString,
    columns: u16,
    rows: u16,
}

impl IconSheet {
    /// The PNG at `path` (relative to the X-Plane folder, e.g.
    /// `"Resources/plugins/MyPlugin/icons.png"`), divided into `columns` × `rows` cells.
    ///
    /// For a sheet in the plugin's own folder, wherever it's installed, build the path with
    /// [`plugin_folder`](crate::plugin_folder) and
    /// [`FilePathUtilities::xplane_relative_path`](crate::FilePathUtilities::xplane_relative_path).
    ///
    /// # Errors
    ///
    /// [`MapError::ContainsNul`] if `path` contains a NUL byte.
    pub fn new(path: &str, columns: u16, rows: u16) -> Result<Self, MapError> {
        Ok(Self {
            path: c_string(path)?,
            columns,
            rows,
        })
    }
}

/// Where and how to draw one icon: see [`MapIcons::draw_icon`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct IconPlacement {
    /// The cell's column, 0 on the left.
    pub column: u16,
    /// The cell's row, **0 at the bottom**.
    pub row: u16,
    /// The icon's centre, in map coordinates.
    pub at: (f32, f32),
    /// What `rotation_degrees` is relative to.
    pub orientation: MapLayerOrientation,
    /// Clockwise rotation, in degrees.
    pub rotation_degrees: f32,
    /// The icon's width, in map units; its height follows the cell's shape.
    pub width: f32,
}

/// The icon closure's view of the map, and the only place icons can be drawn.
#[derive(Debug)]
pub struct MapIcons<'a> {
    layer: xplmmap::XPLMMapLayerID,
    /// What the map is showing.
    pub view: MapLayerView<'a>,
}

impl MapIcons<'_> {
    /// Draw a cell of `sheet` (`XPLMDrawMapIconFromSheet`).
    pub fn draw_icon(&mut self, sheet: &IconSheet, placement: IconPlacement) {
        // SAFETY: this layer, inside its icon callback (the only place a `MapIcons` exists), and
        // a valid C string; the rest are numbers.
        unsafe {
            xplmmap::XPLMDrawMapIconFromSheet(
                self.layer,
                sheet.path.as_ptr(),
                i32::from(placement.column),
                i32::from(placement.row),
                i32::from(sheet.columns),
                i32::from(sheet.rows),
                placement.at.0,
                placement.at.1,
                placement.orientation.as_raw(),
                placement.rotation_degrees,
                placement.width,
            );
        }
    }
}

/// The label closure's view of the map, and the only place labels can be drawn.
#[derive(Debug)]
pub struct MapLabels<'a> {
    layer: xplmmap::XPLMMapLayerID,
    /// What the map is showing.
    pub view: MapLayerView<'a>,
}

impl MapLabels<'_> {
    /// Draw a text label centred on `at`, in map coordinates (`XPLMDrawMapLabel`).
    ///
    /// # Errors
    ///
    /// [`MapError::ContainsNul`] if `text` contains a NUL byte.
    pub fn draw_label(
        &mut self,
        text: &str,
        at: (f32, f32),
        orientation: MapLayerOrientation,
        rotation_degrees: f32,
    ) -> Result<(), MapError> {
        let text = c_string(text)?;
        // SAFETY: this layer, inside its label callback (the only place a `MapLabels` exists),
        // and a valid C string.
        unsafe {
            xplmmap::XPLMDrawMapLabel(
                self.layer,
                text.as_ptr(),
                at.0,
                at.1,
                orientation.as_raw(),
                rotation_degrees,
            );
        }
        Ok(())
    }
}

// ==============================================================
// Layers

type PrepareCacheCallback = Box<dyn FnMut(&MapCache<'_>)>;
type IconCallback = Box<dyn FnMut(&mut MapIcons<'_>)>;
type LabelCallback = Box<dyn FnMut(&mut MapLabels<'_>)>;

/// A layer to create: which map, what kind, its name, and its closures.
pub struct MapLayerSpec {
    map: MapId,
    layer_type: MapLayerType,
    name: String,
    show_ui_toggle: bool,
    on_prepare_cache: Option<PrepareCacheCallback>,
    on_icons: Option<IconCallback>,
    on_labels: Option<LabelCallback>,
}

impl std::fmt::Debug for MapLayerSpec {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MapLayerSpec")
            .field("map", &self.map)
            .field("layer_type", &self.layer_type)
            .field("name", &self.name)
            .field("show_ui_toggle", &self.show_ui_toggle)
            .finish_non_exhaustive()
    }
}

impl MapLayerSpec {
    /// The spec's shape and its closures, apart.
    fn split(self) -> (LayerShape, Rc<RefCell<LayerCallbacks>>) {
        let shape = LayerShape {
            map: self.map,
            layer_type: self.layer_type,
            name: self.name,
            show_ui_toggle: self.show_ui_toggle,
        };
        let callbacks = Rc::new(RefCell::new(LayerCallbacks {
            prepare_cache: self.on_prepare_cache,
            icons: self.on_icons,
            labels: self.on_labels,
        }));
        (shape, callbacks)
    }

    /// A layer called `name` in `map`, with no closures yet and no UI checkbox.
    #[must_use]
    pub fn new(map: MapId, layer_type: MapLayerType, name: &str) -> Self {
        Self {
            map,
            layer_type,
            name: name.to_owned(),
            show_ui_toggle: false,
            on_prepare_cache: None,
            on_icons: None,
            on_labels: None,
        }
    }

    /// Whether the map's UI shows a checkbox, labelled with the layer's name, to turn it on and
    /// off.
    #[must_use]
    pub fn show_ui_toggle(mut self, show: bool) -> Self {
        self.show_ui_toggle = show;
        self
    }

    /// Run `on_prepare_cache` each time the map's total area changes.
    #[must_use]
    pub fn on_prepare_cache(
        mut self,
        on_prepare_cache: impl FnMut(&MapCache<'_>) + 'static,
    ) -> Self {
        self.on_prepare_cache = Some(Box::new(on_prepare_cache));
        self
    }

    /// Draw icons with `on_icons`, every time the map draws.
    #[must_use]
    pub fn on_icons(mut self, on_icons: impl FnMut(&mut MapIcons<'_>) + 'static) -> Self {
        self.on_icons = Some(Box::new(on_icons));
        self
    }

    /// Draw labels with `on_labels`, every time the map draws.
    #[must_use]
    pub fn on_labels(mut self, on_labels: impl FnMut(&mut MapLabels<'_>) + 'static) -> Self {
        self.on_labels = Some(Box::new(on_labels));
        self
    }
}

/// What X-Plane holds as a layer's refcon.
///
/// The alive flag and the name sit outside the `RefCell`, so the deletion callback can always
/// clear the flag, even when X-Plane deletes the layer while one of its own callbacks is running
/// (the closures are borrowed then). For the same reason this isn't freed with
/// `utils::free_callback_state`, which takes a whole `RefCell`; `free_layer` follows the same rule.
struct LayerRefcon {
    /// Shared with the `MapLayer`; cleared when X-Plane deletes the layer.
    alive: Rc<Cell<bool>>,
    /// Kept alive while the layer exists, in case X-Plane keeps the pointer.
    name: CString,
    /// Shared: a kept layer (`keep_in`) gives the same closures to every layer it creates.
    callbacks: Rc<RefCell<LayerCallbacks>>,
}

/// Everything about a layer but its closures: enough to create it again.
#[derive(Debug, Clone)]
struct LayerShape {
    map: MapId,
    layer_type: MapLayerType,
    name: String,
    show_ui_toggle: bool,
}

/// A layer's closures.
struct LayerCallbacks {
    prepare_cache: Option<PrepareCacheCallback>,
    icons: Option<IconCallback>,
    labels: Option<LabelCallback>,
}

/// Free a layer's refcon, unless one of its callbacks is running (the layer is being deleted from
/// inside it): then it's leaked, with a log line, rather than freed from under the callback. (The
/// closures may be shared with a kept layer, but this refcon's `Rc` might be the last one.)
///
/// # Safety
///
/// `refcon` is a box from `create_unchecked`, not freed yet, that X-Plane no longer calls into.
unsafe fn free_layer(refcon: NonNull<LayerRefcon>) {
    // SAFETY: a live box (the caller's guarantee).
    if unsafe { refcon.as_ref() }
        .callbacks
        .try_borrow_mut()
        .is_err()
    {
        log(
            "[xplm-oxide] MapLayer deleted inside its own callback; its callback state was leaked\n",
        );
        return;
    }
    // SAFETY: a live box that nothing borrows, and X-Plane no longer calls into it.
    drop(unsafe { Box::from_raw(refcon.as_ptr()) });
}

/// A layer in one of X-Plane's maps (`XPLMCreateMapLayer`). Dropping it destroys the layer
/// (`XPLMDestroyMapLayer`), unless X-Plane has already destroyed its map, and the layer with it.
#[derive(Debug)]
pub struct MapLayer {
    id: NonNull<c_void>,
    map: MapId,
    alive: Rc<Cell<bool>>,
}

impl MapLayer {
    /// Create the layer `spec` describes.
    ///
    /// # Errors
    ///
    /// - [`MapError::MapNotCreated`] if `spec`'s map doesn't exist ([`map_exists`]); X-Plane isn't
    ///   asked.
    /// - [`MapError::ContainsNul`] if the name contains a NUL byte.
    /// - [`MapError::CreateFailed`] if X-Plane doesn't create it.
    pub fn create(spec: MapLayerSpec) -> Result<Self, MapError> {
        if !map_exists(spec.map) {
            return Err(MapError::MapNotCreated(spec.map));
        }
        let (shape, callbacks) = spec.split();
        Self::create_unchecked(&shape, callbacks)
    }

    /// `create` without asking whether the map exists (the creation hook knows it does).
    fn create_unchecked(
        shape: &LayerShape,
        callbacks: Rc<RefCell<LayerCallbacks>>,
    ) -> Result<Self, MapError> {
        let name = c_string(&shape.name)?;
        let alive = Rc::new(Cell::new(true));
        let has = {
            let callbacks = callbacks.borrow();
            (
                callbacks.prepare_cache.is_some(),
                callbacks.icons.is_some(),
                callbacks.labels.is_some(),
            )
        };
        let state = NonNull::from(Box::leak(Box::new(LayerRefcon {
            alive: Rc::clone(&alive),
            name,
            callbacks,
        })));
        let mut params = xplmmap::XPLMCreateMapLayer_t {
            structSize: crate::utils::struct_size::<xplmmap::XPLMCreateMapLayer_t>(),
            mapToCreateLayerIn: shape.map.c_name().as_ptr(),
            layerType: shape.layer_type.as_raw(),
            willBeDeletedCallback: Some(will_be_deleted_trampoline),
            prepCacheCallback: if has.0 {
                Some(prepare_cache_trampoline)
            } else {
                None
            },
            drawCallback: None,
            iconCallback: if has.1 { Some(icon_trampoline) } else { None },
            labelCallback: if has.2 { Some(label_trampoline) } else { None },
            showUiToggle: i32::from(shape.show_ui_toggle),
            // SAFETY: the state is a live box; the name lives in it until the layer is deleted.
            layerName: unsafe { state.as_ref() }.name.as_ptr(),
            refcon: state.as_ptr().cast::<c_void>(),
        };
        // SAFETY: `params` is fully set, with `structSize`; the strings and the refcon outlive the
        // layer (the state is freed only by the will-be-deleted callback).
        let id = unsafe { xplmmap::XPLMCreateMapLayer(&raw mut params) };
        let Some(id) = NonNull::new(id) else {
            // SAFETY: from `Box::leak` above; X-Plane refused the layer, so it holds nothing.
            unsafe { free_layer(state) };
            return Err(MapError::CreateFailed);
        };
        Ok(Self {
            id,
            map: shape.map,
            alive,
        })
    }

    /// Whether the layer still exists: `false` once X-Plane has destroyed its map (or it was
    /// destroyed).
    #[must_use]
    pub fn is_alive(&self) -> bool {
        self.alive.get()
    }

    /// The map the layer is in.
    #[must_use]
    pub fn map(&self) -> MapId {
        self.map
    }
}

impl Drop for MapLayer {
    fn drop(&mut self) {
        if !self.alive.get() {
            return; // its map already deleted it
        }
        // SAFETY: a live layer; X-Plane calls the will-be-deleted callback, which frees the state.
        let _ = unsafe { xplmmap::XPLMDestroyMapLayer(self.id.as_ptr()) };
    }
}

// ==============================================================
// Map creation, and layers kept in a map

/// A layer that's there whenever its map exists (`MapLayerSpec::keep_in`). Dropping it removes
/// the layer and stops re-creating it.
#[derive(Debug)]
pub struct KeptMapLayer {
    inner: Rc<RefCell<KeptInner>>,
}

/// A kept layer's shape, closures, and the layer while its map exists.
#[derive(Debug)]
struct KeptInner {
    shape: LayerShape,
    callbacks: Rc<RefCell<LayerCallbacks>>,
    layer: Option<MapLayer>,
}

impl std::fmt::Debug for LayerCallbacks {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LayerCallbacks").finish_non_exhaustive()
    }
}

impl KeptInner {
    /// Create the layer in its (open) map, replacing a dead one. Logs a failure.
    fn create_now(&mut self) {
        match MapLayer::create_unchecked(&self.shape, Rc::clone(&self.callbacks)) {
            Ok(layer) => self.layer = Some(layer),
            Err(err) => log(&format!(
                "[xplm-oxide] could not create map layer {:?} in the {:?} map: {err}\n",
                self.shape.name, self.shape.map
            )),
        }
    }
}

impl KeptMapLayer {
    /// Whether the layer is in its map now: `false` while X-Plane hasn't created the map.
    #[must_use]
    pub fn is_shown(&self) -> bool {
        self.inner
            .borrow()
            .layer
            .as_ref()
            .is_some_and(MapLayer::is_alive)
    }

    /// The map the layer is kept in.
    #[must_use]
    pub fn map(&self) -> MapId {
        self.inner.borrow().shape.map
    }
}

impl MapLayerSpec {
    /// Keep this layer in its map: create it now if the map exists, and again every time X-Plane
    /// creates the map. Hold on to the result; dropping it removes the layer and stops that.
    ///
    /// A failure to create the layer (e.g. a NUL in its name) is logged, not returned: it may
    /// happen later, when X-Plane creates the map.
    #[must_use]
    pub fn keep_in(self) -> KeptMapLayer {
        let (shape, callbacks) = self.split();
        let map = shape.map;
        let inner = Rc::new(RefCell::new(KeptInner {
            shape,
            callbacks,
            layer: None,
        }));
        register_map_hook();
        MAP_HOOK.with(|hook| hook.borrow_mut().kept.push(Rc::downgrade(&inner)));
        if map_exists(map) {
            inner.borrow_mut().create_now();
        }
        KeptMapLayer { inner }
    }
}

/// The closure `on_map_created` keeps.
type MapCreatedCallback = Box<dyn FnMut(MapId)>;

/// Everything the map creation hook serves. The SDK can't unregister the hook, so it's registered
/// once, with no refcon, and dispatches from here: nothing X-Plane holds can dangle.
#[derive(Default)]
struct MapHook {
    registered: bool,
    on_created: Option<MapCreatedCallback>,
    kept: Vec<Weak<RefCell<KeptInner>>>,
}

thread_local! {
    static MAP_HOOK: RefCell<MapHook> = RefCell::new(MapHook::default());
}

/// Register the creation hook with X-Plane, the first time only.
fn register_map_hook() {
    let first = MAP_HOOK.with(|hook| !std::mem::replace(&mut hook.borrow_mut().registered, true));
    if first {
        // SAFETY: a valid `XPLMMapCreatedCallback_f`, which uses no refcon.
        unsafe {
            xplmmap::XPLMRegisterMapCreationHook(
                Some(map_created_trampoline),
                std::ptr::null_mut(),
            );
        }
    }
}

/// Run `on_created` each time X-Plane creates one of its maps, with which map
/// (`XPLMRegisterMapCreationHook`). Not for maps that already exist: see [`map_exists`].
///
/// One closure at a time: calling this again replaces it. (The SDK has no way to unregister; the
/// crate keeps the closure.) To keep a layer in a map, [`MapLayerSpec::keep_in`] is simpler.
pub fn on_map_created(on_created: impl FnMut(MapId) + 'static) {
    register_map_hook();
    MAP_HOOK.with(|hook| hook.borrow_mut().on_created = Some(Box::new(on_created)));
}

/// `XPLMMapCreatedCallback_f`: re-create the kept layers for that map, then run the
/// `on_map_created` closure.
unsafe extern "C" fn map_created_trampoline(
    map_identifier: *const std::ffi::c_char,
    _refcon: *mut c_void,
) {
    catch_panic("map creation hook", (), || {
        if map_identifier.is_null() {
            return;
        }
        // SAFETY: X-Plane passes a NUL-terminated map name, valid for this call.
        let Some(map) = MapId::from_c_name(unsafe { CStr::from_ptr(map_identifier) }) else {
            return; // a map this crate doesn't know
        };
        map_created(map);
    });
}

/// What the hook does for `map`. Nothing is borrowed from `MAP_HOOK` while layers are created or
/// the closure runs, so either may call `keep_in` or `on_map_created`.
fn map_created(map: MapId) {
    let kept: Vec<Rc<RefCell<KeptInner>>> = MAP_HOOK.with(|hook| {
        let mut hook = hook.borrow_mut();
        hook.kept.retain(|kept| kept.strong_count() > 0); // forget dropped `KeptMapLayer`s
        hook.kept.iter().filter_map(Weak::upgrade).collect()
    });
    for inner in kept {
        if let Ok(mut inner) = inner.try_borrow_mut()
            && inner.shape.map == map
        {
            inner.create_now();
        }
    }
    let on_created = MAP_HOOK.with(|hook| hook.borrow_mut().on_created.take());
    if let Some(mut on_created) = on_created {
        on_created(map);
        // Put it back, unless the closure replaced itself.
        MAP_HOOK.with(|hook| {
            let mut hook = hook.borrow_mut();
            if hook.on_created.is_none() {
                hook.on_created = Some(on_created);
            }
        });
    }
}

// ==============================================================
// Trampolines

/// The state behind a refcon, if it's not null.
///
/// # Safety
///
/// `refcon` is null or a `LayerRefcon` box from `create_unchecked` that hasn't been freed.
unsafe fn layer_state<'a>(refcon: *mut c_void) -> Option<&'a RefCell<LayerCallbacks>> {
    // SAFETY: the caller's guarantee.
    unsafe { refcon.cast::<LayerRefcon>().as_ref() }.map(|refcon| &*refcon.callbacks)
}

/// The view X-Plane passes to the drawing callbacks.
///
/// # Safety
///
/// `bounds` is null or points to four floats; `projection` is valid for the callback.
unsafe fn map_view<'a>(
    bounds: *const f32,
    zoom_ratio: f32,
    map_units_per_ui_unit: f32,
    style: xplmmap::XPLMMapStyle,
    projection: xplmmap::XPLMMapProjectionID,
) -> MapLayerView<'a> {
    MapLayerView {
        // SAFETY: the caller's guarantee.
        bounds: unsafe { MapBounds::from_raw(bounds) },
        zoom_ratio,
        map_units_per_ui_unit,
        style: MapStyle::from_raw(style),
        projection: MapProjection {
            raw: projection,
            _callback: PhantomData,
        },
    }
}

unsafe extern "C" fn icon_trampoline(
    layer: xplmmap::XPLMMapLayerID,
    bounds: *const f32,
    zoom_ratio: f32,
    map_units_per_ui_unit: f32,
    style: xplmmap::XPLMMapStyle,
    projection: xplmmap::XPLMMapProjectionID,
    refcon: *mut c_void,
) {
    catch_panic("map icon callback", (), || {
        // SAFETY: the refcon is this layer's live state (freed only on deletion, after which
        // X-Plane calls nothing); the other arguments are X-Plane's for this call.
        let (Some(state), view) = (unsafe { layer_state(refcon) }, unsafe {
            map_view(bounds, zoom_ratio, map_units_per_ui_unit, style, projection)
        }) else {
            return;
        };
        let Ok(mut state) = state.try_borrow_mut() else {
            return; // re-entered from its own callback: skip this draw
        };
        if let Some(on_icons) = state.icons.as_mut() {
            on_icons(&mut MapIcons { layer, view });
        }
    });
}

unsafe extern "C" fn label_trampoline(
    layer: xplmmap::XPLMMapLayerID,
    bounds: *const f32,
    zoom_ratio: f32,
    map_units_per_ui_unit: f32,
    style: xplmmap::XPLMMapStyle,
    projection: xplmmap::XPLMMapProjectionID,
    refcon: *mut c_void,
) {
    catch_panic("map label callback", (), || {
        // SAFETY: as in `icon_trampoline`.
        let (Some(state), view) = (unsafe { layer_state(refcon) }, unsafe {
            map_view(bounds, zoom_ratio, map_units_per_ui_unit, style, projection)
        }) else {
            return;
        };
        let Ok(mut state) = state.try_borrow_mut() else {
            return;
        };
        if let Some(on_labels) = state.labels.as_mut() {
            on_labels(&mut MapLabels { layer, view });
        }
    });
}

unsafe extern "C" fn prepare_cache_trampoline(
    _layer: xplmmap::XPLMMapLayerID,
    total_bounds: *const f32,
    projection: xplmmap::XPLMMapProjectionID,
    refcon: *mut c_void,
) {
    catch_panic("map prepare-cache callback", (), || {
        // SAFETY: as in `icon_trampoline`.
        let Some(state) = (unsafe { layer_state(refcon) }) else {
            return;
        };
        let Ok(mut state) = state.try_borrow_mut() else {
            return;
        };
        let cache = MapCache {
            // SAFETY: X-Plane's four floats for this call.
            total_bounds: unsafe { MapBounds::from_raw(total_bounds) },
            projection: MapProjection {
                raw: projection,
                _callback: PhantomData,
            },
        };
        if let Some(on_prepare_cache) = state.prepare_cache.as_mut() {
            on_prepare_cache(&cache);
        }
    });
}

/// X-Plane calls this once when it deletes the layer (it destroyed the map, or `Drop` destroyed
/// the layer):
/// mark the layer dead and free its state. None of its callbacks run after this.
unsafe extern "C" fn will_be_deleted_trampoline(
    _layer: xplmmap::XPLMMapLayerID,
    refcon: *mut c_void,
) {
    catch_panic("map layer deletion", (), || {
        let Some(state) = NonNull::new(refcon.cast::<LayerRefcon>()) else {
            return;
        };
        // SAFETY: the layer's live refcon; `alive` is outside the `RefCell`, so this works even
        // while one of the layer's callbacks is running.
        unsafe { state.as_ref() }.alive.set(false);
        // SAFETY: from `Box::leak` in `create_unchecked`; X-Plane calls nothing of this layer
        // after this.
        unsafe { free_layer(state) };
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn map_ids_match_the_sdk_names() {
        assert_eq!(MapId::UserInterface.c_name(), c"XPLM_MAP_USER_INTERFACE");
        assert_eq!(MapId::Ios.c_name(), c"XPLM_MAP_IOS");
        assert_eq!(MapId::from_c_name(c"XPLM_MAP_IOS"), Some(MapId::Ios));
        assert_eq!(MapId::from_c_name(c"SOMETHING_ELSE"), None);
    }

    /// The hook as `register_map_hook` would leave it, without asking X-Plane (which a unit
    /// test can't).
    fn pretend_hook_registered() {
        MAP_HOOK.with(|hook| {
            *hook.borrow_mut() = MapHook {
                registered: true,
                ..MapHook::default()
            }
        });
    }

    #[test]
    fn map_created_runs_the_closure_with_the_map() {
        pretend_hook_registered();
        let seen = Rc::new(RefCell::new(Vec::new()));
        let record = Rc::clone(&seen);
        on_map_created(move |map| record.borrow_mut().push(map));
        // SAFETY: NUL-terminated names, as X-Plane passes.
        unsafe {
            map_created_trampoline(c"XPLM_MAP_IOS".as_ptr(), std::ptr::null_mut());
            map_created_trampoline(c"SOMETHING_ELSE".as_ptr(), std::ptr::null_mut());
            map_created_trampoline(c"XPLM_MAP_USER_INTERFACE".as_ptr(), std::ptr::null_mut());
        }
        assert_eq!(*seen.borrow(), [MapId::Ios, MapId::UserInterface]);
    }

    #[test]
    fn dropped_kept_layers_are_forgotten() {
        pretend_hook_registered();
        let inner = Rc::new(RefCell::new(KeptInner {
            shape: LayerShape {
                map: MapId::Ios,
                layer_type: MapLayerType::Markings,
                name: "test".to_owned(),
                show_ui_toggle: false,
            },
            callbacks: Rc::new(RefCell::new(LayerCallbacks {
                prepare_cache: None,
                icons: None,
                labels: None,
            })),
            layer: None,
        }));
        MAP_HOOK.with(|hook| hook.borrow_mut().kept.push(Rc::downgrade(&inner)));
        drop(KeptMapLayer { inner });
        // The hook for another map: no layer to create, but it tidies up the dropped one.
        map_created(MapId::UserInterface);
        assert_eq!(MAP_HOOK.with(|hook| hook.borrow().kept.len()), 0);
    }

    #[test]
    fn map_enums_round_trip() {
        for &style in MapStyle::ALL {
            assert_eq!(MapStyle::from_raw(style.as_raw()), Some(style));
        }
        for &kind in MapLayerType::ALL {
            assert_eq!(MapLayerType::from_raw(kind.as_raw()), Some(kind));
        }
        for &orientation in MapLayerOrientation::ALL {
            assert_eq!(
                MapLayerOrientation::from_raw(orientation.as_raw()),
                Some(orientation)
            );
        }
    }

    #[test]
    fn nul_in_icon_path_is_refused() {
        assert_eq!(
            IconSheet::new("a\0b.png", 2, 2),
            Err(MapError::ContainsNul("a\0b.png".to_owned()))
        );
    }

    #[test]
    fn bounds_are_read_left_top_right_bottom() {
        let raw = [1.0_f32, 4.0, 3.0, 2.0];
        // SAFETY: four floats.
        let bounds = unsafe { MapBounds::from_raw(raw.as_ptr()) };
        assert_eq!(
            bounds,
            MapBounds {
                left: 1.0,
                top: 4.0,
                right: 3.0,
                bottom: 2.0
            }
        );
        // SAFETY: null is allowed.
        assert_eq!(
            unsafe { MapBounds::from_raw(std::ptr::null()) },
            MapBounds::default()
        );
    }

    /// A state box as `create_unchecked` makes, with an icon closure counting its calls.
    /// A layer's state, its alive flag, and its icon closure's call count.
    type TestLayer = (NonNull<LayerRefcon>, Rc<Cell<bool>>, Rc<Cell<u32>>);

    fn state_with_counter() -> TestLayer {
        let alive = Rc::new(Cell::new(true));
        let calls = Rc::new(Cell::new(0_u32));
        let counter = Rc::clone(&calls);
        let state = NonNull::from(Box::leak(Box::new(LayerRefcon {
            alive: Rc::clone(&alive),
            name: c"test".to_owned(),
            callbacks: Rc::new(RefCell::new(LayerCallbacks {
                prepare_cache: None,
                icons: Some(Box::new(move |_: &mut MapIcons<'_>| {
                    counter.set(counter.get().saturating_add(1));
                })),
                labels: None,
            })),
        })));
        (state, alive, calls)
    }

    #[test]
    fn icon_callback_runs_the_closure() {
        let (state, _alive, calls) = state_with_counter();
        let bounds = [0.0_f32; 4];
        // SAFETY: a live state; the closure makes no X-Plane call.
        unsafe {
            icon_trampoline(
                std::ptr::null_mut(),
                bounds.as_ptr(),
                0.0,
                1.0,
                0,
                std::ptr::null_mut(),
                state.as_ptr().cast(),
            );
        }
        assert_eq!(calls.get(), 1);
        // SAFETY: a live state, given back once.
        unsafe { will_be_deleted_trampoline(std::ptr::null_mut(), state.as_ptr().cast()) };
    }

    #[test]
    fn deletion_marks_the_layer_dead_and_frees_the_state() {
        let (state, alive, calls) = state_with_counter();
        // SAFETY: a live state, given back once.
        unsafe { will_be_deleted_trampoline(std::ptr::null_mut(), state.as_ptr().cast()) };
        assert!(!alive.get());
        // The closure (and its clone of `calls`) was freed with the state.
        assert_eq!(Rc::strong_count(&calls), 1);
        assert_eq!(Rc::strong_count(&alive), 1);
    }

    #[test]
    fn dead_layer_drop_doesnt_call_x_plane() {
        // Dropping calls `XPLMDestroyMapLayer` only while alive; a dangling id proves it isn't.
        let layer = MapLayer {
            id: NonNull::dangling(),
            map: MapId::UserInterface,
            alive: Rc::new(Cell::new(false)),
        };
        assert!(!layer.is_alive());
        drop(layer);
    }
}
