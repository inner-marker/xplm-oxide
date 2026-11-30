# `xplmwrap_map`: layers, icons and labels on X-Plane's maps

From the task list in [TODO.md](../../TODO.md) ("Do `xplmwrap_map` API").

**Status: done** (2026-11-28). Approved 2026-11-28 (see [Decisions](#decisions)). In-sim: the first run passed except one map test, which was reworked; the second run passed (see [In-sim run](#in-sim-run-2026-11-28)).

## What `XPLMMap.h` has (all XPLM 3.0, so no feature gate)

Nothing is wrapped yet. A new module, `src/wrappers/xplmwrap_map.rs`, re-exported at the crate root and in `prelude`.

- **Maps:** two, by name: `XPLM_MAP_USER_INTERFACE` (the map window) and `XPLM_MAP_IOS` (the instructor station). `XPLMMapExists`; `XPLMRegisterMapCreationHook` (called each time a map is created; **there's no way to unregister it**).
- **Layers:** `XPLMCreateMapLayer(XPLMCreateMapLayer_t)` → a layer in one map, `XPLMDestroyMapLayer`. A layer is *fill* (drawn under) or *markings* (over), can show a checkbox in the map's UI, and has a name. **A layer lives only as long as its map:** closing the map deletes it, and X-Plane calls its "will be deleted" callback, once, after which none of its callbacks run.
- **Callbacks:** prepare-cache (when the map's total bounds change, e.g. new scenery loaded), icons, labels, will-be-deleted, and an OpenGL drawing callback (**not wrapped**: it's OpenGL, ❌ in `PROGRESS.md` already).
- **Drawing (only inside the icon or label callback):** `XPLMDrawMapIconFromSheet` (a cell of a PNG icon sheet, by X-Plane-relative path; X-Plane loads and caches the PNG), `XPLMDrawMapLabel`. Each takes an orientation (`Map` or `UI`) and a rotation.
- **Projection (only inside a callback):** `XPLMMapProject` (latitude/longitude → map units), `XPLMMapUnproject`, `XPLMMapScaleMeter` (map units per metre at a point), `XPLMMapGetNorthHeading`. The projection doesn't change between prepare-cache calls.
- Enums: `XPLMMapStyle` (VFR sectional, IFR low enroute, IFR high enroute), `XPLMMapLayerType`, `XPLMMapOrientation`.

## Design

```rust
pub enum MapId { UserInterface, Ios }                      // the two maps, not free strings
raw_enum! { MapStyle, MapLayerType, MapOrientation }

pub fn map_exists(map: MapId) -> bool;

/// What to create: built with `MapLayerSpec::new(map, layer_type, name)` and closures.
pub struct MapLayerSpec { … }
impl MapLayerSpec {
    pub fn new(map: MapId, layer_type: MapLayerType, name: &str) -> Self;
    pub fn show_ui_toggle(self, show: bool) -> Self;
    pub fn on_prepare_cache(self, f: impl FnMut(&MapCache<'_>) + 'static) -> Self;
    pub fn on_icons(self, f: impl FnMut(&mut MapIcons<'_>) + 'static) -> Self;
    pub fn on_labels(self, f: impl FnMut(&mut MapLabels<'_>) + 'static) -> Self;
}

/// A layer in one map. Dropping it destroys the layer, if the map hasn't already.
pub struct MapLayer { … }
impl MapLayer {
    pub fn create(spec: MapLayerSpec) -> Result<Self, MapError>;   // MapError::MapNotOpen if the map doesn't exist
    pub fn is_alive(&self) -> bool;                                 // false once its map has closed
}

/// What every callback gets: the visible bounds, zoom, style, and the projection, valid only
/// for the callback (a lifetime ties it there, so it can't be kept).
pub struct MapView<'a> { bounds, zoom_ratio, map_units_per_ui_unit, style, projection: … }
impl MapView<'_> {
    pub fn project(&self, latitude: f64, longitude: f64) -> (f32, f32);
    pub fn unproject(&self, x: f32, y: f32) -> (f64, f64);
    pub fn scale_meter(&self, x: f32, y: f32) -> f32;
    pub fn north_heading(&self, x: f32, y: f32) -> f32;
}
/// In the icon callback only: the view, plus `draw_icon`.
pub struct MapIcons<'a> { view: MapView<'a>, … }   // draw_icon(&IconSheetCell, x, y, orientation, rotation, width)
/// In the label callback only: the view, plus `draw_label`.
pub struct MapLabels<'a> { … }                      // draw_label(text, x, y, orientation, rotation)
```

- **The SDK's "only inside this callback" rules become types:** you can only draw icons with the `MapIcons` you're handed in the icon callback, labels with the `MapLabels` in the label callback, and project with a view you're given; none outlives the callback.
- **Lifetime:** the layer's state (the closures) is the refcon; the will-be-deleted trampoline marks the layer dead and frees the state, whether X-Plane closed the map or `Drop` destroyed it. Dropping it from inside one of its own callbacks leaks the state with a log line (`utils::free_callback_state`). Every callback is in `catch_panic`.
- **Map creation hook:** can't be unregistered, so as with the planes "available" callback its closure lives in a crate thread-local slot and the C callback gets no refcon (question 1 for how it's offered).
- Strings (layer names, label text, icon paths) refuse a NUL before X-Plane is called.

## The example: `ex18_map_trail` (decision 2)

- Every 30 s, the aircraft's latitude and longitude are added to a trail (capped, e.g. the last 120 points: an hour).
- A **markings** layer, kept in both the map window and the IOS (`keep_in`), with a UI checkbox ("Breadcrumb trail"):
  - **icons:** a small dot at each trail point, and an arrow at the newest, turned to the aircraft's track with `north_heading` (so it points right on a rotated map);
  - **labels, sparingly:** only a few, as asked: the time on the newest point and on the first one (e.g. "start 14:05", "now 14:42"), so the map isn't cluttered.
- Menu: **Clear trail**, **Drop a point now**.
- **Icons** (decision 4): `scripts/make_map_icons.py` (standard library, like `make_giant.py`) writes `examples/ex18_map_trail_assets/trail_icons.png`, a small sheet of cells: a dot, an arrow pointing up, and a spare. The icon path is X-Plane-relative (`Resources/plugins/ex18_map_trail/assets/trail_icons.png`), as `XPLMDrawMapIconFromSheet` wants.

## Tests

- **Unit:** the enums; `MapId` ↔ the SDK's strings; NUL refusals; the will-be-deleted trampoline marks the layer dead, frees the state once, and a later `Drop` doesn't call X-Plane. (A panicking icon closure, and a layer deleted inside its own callback, log through X-Plane, so they're test bench tests.)
- **Test bench** (`tests/map.rs`), decision 3:
  - `layer_in_closed_map_is_refused`: with the map window closed (if it's open, the test closes it first and reopens it after), `MapLayer::create` is `MapNotOpen`;
  - `layer_draws_when_the_map_opens` (async): `keep_in(UserInterface)` with icon and label closures that count their calls; opens the map with `sim/map/show_current`, waits until both have run (the map flashes up for a moment), checks the layer is alive and the projection round-trips (`project` then `unproject` gives back the aircraft's position), then closes the map and checks the layer died (its will-be-deleted ran) and that a later drop doesn't call X-Plane. It restores the map window's open or closed state.
- **By hand:** the example's icons and labels appear in the map window and the IOS, move with the map, stay the right size when zooming, and the UI checkbox hides them.

## As built

Chunk 1 (`src/wrappers/xplmwrap_map.rs`, new; in `wrappers/mod.rs` and so the prelude):

- **Renamed from the design:** `MapView` → **`MapLayerView`** and `MapOrientation` → **`MapLayerOrientation`**: Panel Graphics' map display already has a `MapView` and a `MapOrientation`, and both modules are glob re-exported.
- **`MapId`** (`UserInterface`, `Ios`; the SDK names come from the bindings' constants), **`map_exists`**, **`MapStyle`**, **`MapLayerType`**, **`MapLayerOrientation`** (`raw_enum!`), **`MapError`** (`MapNotOpen(MapId)`, renamed `MapNotCreated` after the in-sim run; `CreateFailed`, `ContainsNul`), **`MapBounds`**.
- **`MapProjection<'a>`** (`project`, `unproject`, `scale_meter`, `north_heading`), only ever built inside a callback and tied to it by a lifetime. **`MapLayerView`** (bounds, zoom ratio, map units per UI unit, style, projection), **`MapCache`** (total bounds, projection).
- **Drawing:** `MapIcons::draw_icon(&IconSheet, IconPlacement)` (an `IconSheet` is the PNG path, relative to the X-Plane folder, and its grid; `IconPlacement` the cell, centre, orientation, rotation and width: a struct rather than seven arguments), `MapLabels::draw_label(text, at, orientation, rotation)`. A `MapIcons` / `MapLabels` exists only inside its callback, so drawing elsewhere can't be written.
- **`MapLayerSpec`** (`new`, `show_ui_toggle`, `on_prepare_cache`, `on_icons`, `on_labels`) and **`MapLayer`** (`create`, `is_alive`, `map`; `Drop` destroys the layer only if it's still alive). `create` returns `MapNotOpen` without asking X-Plane when the map is closed.
- **Lifetime:** the refcon (`LayerRefcon`) holds the alive flag and the layer's name *outside* a `RefCell`, and the closures inside it. The will-be-deleted trampoline always clears the flag, then frees the refcon, or leaks it with a log line if one of the layer's callbacks is running. **Found while reviewing the first version:** it read the flag through the `RefCell`, so a layer deleted during its own callback would have stayed "alive" and been destroyed a second time on drop; the flag now sits outside. (It can't use `utils::free_callback_state`, which takes a whole `RefCell`; `free_layer` follows the same rule.) Each trampoline skips a re-entrant call and runs in `catch_panic`. The OpenGL draw callback is never registered.
- Every `unsafe` block has a `// SAFETY:` comment.
- Unit tests (7): `map_ids_match_the_sdk_names`, `map_enums_round_trip`, `nul_in_icon_path_is_refused`, `bounds_are_read_left_top_right_bottom`, `icon_callback_runs_the_closure`, `deletion_marks_the_layer_dead_and_frees_the_state` (the closure's captures are freed), `dead_layer_drop_doesnt_call_x_plane`.
- **Moved to the test bench (chunk 3):** a panicking icon closure, and deleting a layer from inside its own callback. Both log through X-Plane, which hangs a unit test.
- `PROGRESS.md`: every XPLMMap row (the OpenGL draw callback stays ❌).
- No new lint overrides.

Chunk 2:

- **The closures are shared now** (`Rc<RefCell<LayerCallbacks>>`): each layer's refcon holds a clone, so a kept layer gives the same closures to every layer it creates as the map opens and closes. `MapLayerSpec` splits into a `LayerShape` (map, type, name, UI toggle: enough to create the layer again) and the closures.
- **`MapLayerSpec::keep_in(self) -> KeptMapLayer`**: registers the hook, creates the layer now if its map is open, and again every time the map opens; `KeptMapLayer::is_shown`, `map`. Dropping it drops the current layer (destroying it if alive) and it's forgotten by the hook. A failure to create (e.g. a NUL in the name) is logged, not returned, as it can happen later.
- **`on_map_created(closure)`**: one closure at a time (a second call replaces it), run with the `MapId` each time a map is created.
- **The hook:** `XPLMRegisterMapCreationHook` is called once (it can't be unregistered), with no refcon; the trampoline (in `catch_panic`) turns the name into a `MapId` (unknown maps ignored), re-creates the kept layers for that map, then runs the `on_map_created` closure. Nothing in the hook's thread-local is borrowed while layers are created or the closure runs, so either may call `keep_in` or `on_map_created`; the closure is put back afterwards unless it replaced itself. Dropped kept layers are tidied away on the next map creation.
- Unit tests (2 more, 9 in all): `map_created_runs_the_closure_with_the_map` (the Ios and user-interface names; an unknown name ignored), `dropped_kept_layers_are_forgotten`. They mark the hook as registered without asking X-Plane, which a unit test can't. Creating a kept layer needs X-Plane: the test bench (chunk 3).
- `PROGRESS.md`: the hook rows.
- No new lint overrides.

Chunk 3 (`examples/ex0_testbench/tests/map.rs`, group `map`):

- `layer_in_closed_map_is_refused`: uses the **IOS** (normally closed), rather than closing and reopening the map window: `MapLayer::create` is `MapNotOpen`. If the IOS is open, the test says to close it.
- `layer_draws_when_the_map_opens` (async, 10 s): needs the map window closed (it says so if not). One opening of the map does everything, so it flashes up once:
  1. `keep_in(UserInterface)` (not shown yet), then `sim/map/show_current` opens the map;
  2. waits for the icon closure to run twice (its **first call panics**: caught, and the layer keeps drawing) and the label closure once; checks the layer is shown and `project` then `unproject` returns the aircraft's position within 1e-4° (map units are `f32`);
  3. creates a second, plain layer whose label closure **drops the layer itself**, and waits for it to be gone;
  4. toggles the map closed and waits for the kept layer to die; drops it (no X-Plane call on a dead layer).
  - `Drop` closes the map window if the test ended with it open (e.g. a timeout).
  - Expected in `Log.txt`: one `panic in map icon callback`, one `MapLayer deleted inside its own callback`.
- **One override, test bench:** `#[expect(clippy::panic, reason = "the test checks a panicking map closure is caught")]` on `kept_layer`, as in the camera test.
- `docs/testbench.md`: the `map` row.
- **Unknown until the run:** whether closing the map window really deletes the map (and its layers) or X-Plane keeps it hidden; the test fails with "layer shown true" in its progress if it keeps it.

Chunk 4:

- **`scripts/make_map_icons.py`** (standard library; its own RGBA PNG writer, as `make_giant.py`'s is RGB only): `examples/ex18_map_trail_assets/trail_icons.png`, 192 × 64, three 64-pixel cells: a dot, an arrow pointing up, a ring (spare); magenta with a dark outline, transparent background, anti-aliased (4 × 4 samples per pixel). Byte-identical on every run; looked at, and the shapes are right.
- **`examples/ex18_map_trail.rs`** (no feature needed: XPLM 4.0, per `check_xplane_version.py`):
  - a point every 30 s (the first a second after start), the last 120 kept (an hour), in an `Rc<RefCell<Trail>>` shared by the flight loop and the map closures;
  - a **"Breadcrumb trail"** markings layer with a UI checkbox, **kept** in both the map window and the IOS;
  - icons: a dot per point and an arrow at the aircraft, rotated by its true track (`sim/flightmodel/position/hpath`) plus `north_heading`; widths in UI units × `map_units_per_ui_unit`, so they stay the same size on screen as the map zooms;
  - **two labels only**, as asked: `start HH:MMZ` at the first point and `now HH:MMZ` at the aircraft (`sim/time/zulu_time_sec`), offset from their icons;
  - menu: **Clear trail**, **Drop a point now**.
- **Unconfirmed:** which way map y points; the labels are offset by −y, which is below the icon if y points up. The checklist looks.
- **Docs:** README examples table.
- **Lint overrides:** none new.

## In-sim checklist

Run once, after chunk 4.

1. **Intended behaviour:**
   - Every test passes, including the 2 `map` tests; the map window flashes up once.
   - The trail shows in the map window and the IOS, follows the aircraft, the arrow points the way it's flying (also with the map rotated), icons keep their size as the map zooms, and there are only two labels.
2. **Setup:**
   ```sh
   python3 scripts/install_plugin.py ex0_testbench
   python3 scripts/install_plugin.py ex14_shared_data
   python3 scripts/install_plugin.py ex18_map_trail
   ```
   Start a flight; the map window and the IOS **closed**.
3. **Steps** (expected result after each; `Log.txt` lines start `map_trail:`):
   1. Test bench → **Run all tests**, once with the map window closed and once with it open. Expected: 0 failed, 0 panics both times; with it closed, the map window may flash up and close (only if the layer doesn't draw within a second); with it open, it stays open. `Log.txt` has exactly one `panic in map icon callback` and one `MapLayer deleted inside its own callback`.
   2. Fly (or slew) for a few minutes; **Drop a point now** a couple of times too. Open the map window. Expected: magenta dots along your path, an arrow at the aircraft pointing along your track, a `start …Z` label at the first dot and a `now …Z` label at the aircraft, each just **below** its icon (if above, map y points down: tell me). No other labels.
   3. Zoom in and out. Expected: the icons stay the same size on screen; the dots stay on your path.
   4. Turn the map to track-up (or any rotation). Expected: the arrow still points along your track.
   5. Untick **Breadcrumb trail** in the map's layers. Expected: the trail disappears; tick it: it's back.
   6. Close the map, fly a bit, reopen. Expected: the trail is there again, with the new points (the layer was re-created).
   7. Open the IOS map. Expected: the same trail there.
   8. **Clear trail**. Expected: the dots and the start label go; the arrow and the `now` label stay.
4. **If a step fails, capture:** `Log.txt` (search for `map_trail:`, `[testbench]`, `[xplm-oxide]`), the test bench's `results.json`, and a screenshot of the map.

## In-sim run (2026-11-28)

The first run: every manual step passed, and the labels sit below their icons (so map y points up). One test failed:

- **`layer_draws_when_the_map_opens`** refused to run: "the map window is open; close it and run again", with the window closed. It used `map_exists(UserInterface)` to tell whether the window was open, but **the map window's map exists while the window is closed**. The header implies maps come and go with their window; it doesn't define their lifetime. Recorded as entry 8 in [sdk-discrepancies.md](../../sdk-discrepancies.md).
- **Decision (asked):** adapt the test to either state, and make the docs say what we know.
- **Test rework:** `keep_in` creates the layer at once (the map exists). If nothing draws within `OPEN_AFTER` (1 s), the window must be closed, so the test opens it and remembers it did; `Drop` closes it only then. Stages: `Drawing` (the panicking first icon call, the projection round trip), `SelfDrop` (a plain layer drops itself from its label closure), `Dropped` (the kept layer is dropped; no icon calls for `SETTLE`, 300 ms). It no longer checks that closing the window deletes the layer: X-Plane may keep the map.
- **Rename:** `MapError::MapNotOpen` → **`MapNotCreated`** ("X-Plane hasn't created the {map:?} map"), as "open" was wrong.
- **Docs:** the module docs, `map_exists` ("not whether its window is showing"), `keep_in` and `ex18` now say a map exists from when X-Plane creates it, not while its window shows. When X-Plane destroys a map is still unknown (a TODO).
- **Second run (2026-11-28):** all tests pass, with the map window closed and with it open.

## Chunks

1. Module, enums, `MapId`, `MapLayerSpec`, `MapLayer`, the views and drawing, the trampolines; unit tests.
2. The creation hook, `on_map_created`, `keep_in`; unit tests.
3. Test bench tests.
4. `make_map_icons.py` and the icon sheet; `ex18_map_trail`; `PROGRESS.md`, README, `docs/testbench.md`; in-sim checklist.

## Decisions

Answered 2026-11-28:

1. **Map creation:** the SDK pieces (`map_exists`, `on_map_created`, `MapLayer::create`) and a helper, `MapLayerSpec::keep_in(map)`, that creates the layer now if the map is open and again every time it reopens.
2. **Example:** a breadcrumb trail of the aircraft's path, with only a few labels (don't clutter the map).
3. **Test bench:** opens and closes the map window itself to test drawing, as well as the closed-map check.
4. **Icons:** a generated PNG icon sheet, written by a script and checked in.
