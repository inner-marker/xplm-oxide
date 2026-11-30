# Instances and object loading

Redo `xplmwrap_instance` and the object-loading part of `xplmwrap_scenery`, then complete both, including the XPLM 4.4 additions (multi-object instances, coordinate spaces).

**Status: done.** Approved 2026-11-23; in-sim checklist passed 2026-11-24 (every step; no failures). See [Decisions](#decisions).

## Status

| Chunk | Status |
| --- | --- |
| 1. Object loading: `load_object` returns `Result`; `ObjectRef` fixes | Done (`ObjectRef` holds a `NonNull`; 2 unit tests) |
| 2. Library lookup and async loading | Done (3 unit tests: the two callbacks and the NUL check) |
| 3. `Instance`: create, position, auto-shift, drop | Done (4 unit tests; not `Clone`/`Send` doc tests) |
| 4. 4.4 additions: multi-object instances, coordinate spaces | Done (3 unit tests) |
| 5. Test object: an animated, textured giant (OBJ8) | Done (`scripts/make_giant.py`; assets copied by `install_plugin.py`); passed in-sim 2026-11-24 |
| 6. Example `ex13_instances` | Done; passed in-sim 2026-11-24. One lint override: `to_f32` (`probe_terrain` takes `f32`) |
| 7. Docs, `PROGRESS.md`, in-sim tests and checklist | Done (7 `scenery` and 7 `instance` tests; checklist below); in-sim checklist passed 2026-11-24 |

## What's wrong today

`PROGRESS.md` marks parts of the instance wrapper ✅, but `src/wrappers/xplmwrap_instance.rs` is unsound:

- `create_instance_ref` passes each dataref name as a Rust `&str` pointer. Those aren't NUL-terminated, and the list isn't NULL-terminated either, though the SDK requires both ("a NULL-terminated list of dataref identifiers"). X-Plane reads past the end.
- Creation failure (a null handle) isn't checked, and `Drop` then destroys a null instance.
- It stores the instance's datarefs as `DataRef` handles, but the SDK takes dataref *names* and per-frame `float` values. The handles are never used.
- `set_position` is commented out, so an instance can't be moved, and it can't be animated through its datarefs either.
- None of the `unsafe` blocks has a `// SAFETY:` comment.

And in `xplmwrap_scenery`:

- `load_object` returns an `ObjectRef` even when X-Plane returns null (file missing or malformed). A path containing a NUL silently becomes an empty path. Dropping that `ObjectRef` calls `XPLMUnloadObject(null)`.
- `ObjectRef::from_raw` is public and safe, so any code can build an `ObjectRef` from an arbitrary pointer, and dropping it unloads that pointer.
- `XPLMLoadObjectAsync` and `XPLMLookupObjects` aren't wrapped.

Fixed already (2026-11-23): `ObjectRef` was `Clone` (so a copy unloaded the object twice), and `as_raw` consumed it.

## What the SDK says (4.4.0 headers)

- **Paths** passed to `XPLMLoadObject` are relative to the X-Plane folder, so the `XPLM_USE_NATIVE_PATHS` default doesn't affect them. `XPLMLookupObjects` returns paths in the same form.
- **Reference counting:** every successful `XPLMLoadObject` needs one `XPLMUnloadObject`. An instance keeps its own reference to its objects, so an `ObjectRef` may be dropped as soon as the instance exists.
- **Order:** custom datarefs an object uses must be registered *before* the object is loaded, even if the instance provides their values.
- **`XPLMCreateInstance`:** the object must be fully loaded; the dataref list must be a valid, NULL-terminated array (a one-element `{ NULL }` array for none).
- **`XPLMInstanceSetPosition` / `…Double`:** take a position and exactly one `float` per registered dataref, in registration order. Call them from a flight loop or UI callback, **never from a drawing callback**.
- **4.4 (`XPLMCreateInstanceEx`):** several objects, each at a fixed offset, move together as one instance, with one shared dataref list. The coordinate space is world (default), aircraft interior, aircraft exterior (both relative to an aircraft's CG and body axes, with an aircraft index, 0 = user), or camera. Auto-shift only has an effect in world space. `XPLMInstanceSetCoordinateSpace` changes the space later without the object jumping.
- **`XPLMLoadObjectAsync`:** the callback gets the object or null, once. It can't be cancelled. If the plugin is unloaded first, X-Plane releases the object itself.

## Laminar's article and XPPython3

Read 2026-11-23, after the plan was approved.

**[XPLMInstance: Two Tricks](https://developer.x-plane.com/2020/04/xplminstance-two-tricks/)** (Ben Supnik, 2020, and his replies in the comments):

- A custom dataref an object animates with must be **registered before the object is loaded** ("the animations are disabled as 'unresolved to any DataRef'"), **and listed on the instance**.
- Each instance keeps its own copy of each listed dataref, which `XPLMInstanceSetPosition` pushes in: "The instances never look at the DataRef itself." So the dataref's accessors are never called and "can just return zero", and DataRefTool can't show instance values.
- An empty dataref list is `{ NULL }`, never a null pointer and never a dummy `""` name ("DO NOT DO THIS").
- With no datarefs, `XPLMInstanceSetPosition` still needs a non-null data pointer: null crashed animated objects ("a known bug").
- Instanced objects can't have manipulators ("Only the cockpit object can have manipulators") or `ATTR_hard`, nor anything else that needs a DSF or aircraft: solid walls, cockpit textures, draped geometry.
- Not covered: whether X-Plane copies the dataref names, and how often to call `SetPosition`.

**[XPPython3](https://github.com/pbuckner/x-plane_plugins)** (`XPython/instance.cpp`, `scenery.cpp`), a mature Python binding:

- `createInstance` copies the names into a NULL-terminated array, and **frees them right after the call**. That strongly suggests X-Plane copies the names, though no SDK document says so.
- `instanceSetPosition` **doesn't check** the number of values against the number of datarefs. A short list makes X-Plane read past the buffer. This plan checks the count.
- It doesn't check for a null instance, or for a failed async load (null object). This plan returns errors for both.
- Instances and objects are only freed by explicit calls (plus a global reset). This plan uses `Drop` instead; since plan 04, the plugin struct, with everything in it, is dropped in `XPluginStop`.
- It wraps every 4.x call (`createInstanceEx` with `(object, x, y, z, pitch, heading, roll)` tuples, coordinate spaces, auto-shift), looking each symbol up **at run time**, so a plugin still loads on an older X-Plane and only that call fails. xplm-oxide links them directly; see the note under [Design](#design).
- Async loads use an integer key into a map as the refcon, which lets it drop pending callbacks on cleanup.

## Design

**Minimum X-Plane version:** `XPLMCreateInstanceEx` and `XPLMInstanceSetCoordinateSpace` are XPLM 4.4 (X-Plane 12.4); `XPLMInstanceSetAutoShift` and `…SetPositionDouble` are 4.2. xplm-oxide links SDK symbols directly, so a plugin that *calls* one of them probably won't load on an older X-Plane. This plan doesn't change that; it's a crate-wide question (see `docs/TODO.md`).

### Object loading (`xplmwrap_scenery`)

```rust
/// Load an OBJ (path relative to the X-Plane folder).
pub fn load_object(path: &str) -> Result<ObjectRef, LoadObjectError>;

pub enum LoadObjectError {
    PathContainsNul,
    /// X-Plane couldn't load it: not found, or not a valid OBJ.
    LoadFailed,
}

/// Look a library path up (e.g. "lib/airport/Ramp_Equipment/Chocks_1.obj") at a location.
/// Returns the matching file paths, relative to the X-Plane folder.
pub fn lookup_objects(virtual_path: &str, latitude: f32, longitude: f32)
    -> Result<Vec<String>, LookupObjectsError>;

/// Load an OBJ without stopping the sim; `on_loaded` runs once, on the main thread.
pub fn load_object_async(
    path: &str,
    on_loaded: impl FnOnce(Result<ObjectRef, LoadObjectError>) + 'static,
) -> Result<(), LoadObjectError>;
```

- `ObjectRef` only exists for a successfully loaded object, so its `Drop` (`XPLMUnloadObject`) never sees null.
- `ObjectRef::from_raw` becomes crate-private.
- **Async:** the closure is boxed and passed as the refcon. The trampoline turns the box back into the closure, calls it inside `catch_panic`, and frees it. A null object (failed load) reaches the closure as `Err(LoadFailed)`. If the plugin is unloaded before the load finishes, X-Plane never calls back, so the box is leaked (a few bytes, once), and X-Plane releases the object. (XPPython3 instead keys pending callbacks by an integer in a map, so it can drop them on cleanup; that's more code for little gain here.)
- **Lookup:** the enumerator callback pushes each path into a `Vec<String>` passed as the refcon. It's synchronous, so the `Vec` lives on the caller's stack.

### Instances (`xplmwrap_instance`)

```rust
/// An object instance. Dropping it destroys the instance.
pub struct Instance { /* raw handle, dataref count, the dataref names (CStrings) */ }

impl Instance {
    /// One object, optional datarefs (names, in the order `set_position` takes their values).
    pub fn create(object: &ObjectRef, datarefs: &[&str]) -> Result<Self, InstanceError>;
    pub fn builder() -> InstanceBuilder;               // 4.4, below

    pub fn set_position(&self, at: &ObjectDrawInfo, values: &[f32]) -> Result<(), InstanceError>;
    pub fn set_position_double(&self, at: &ObjectDrawInfoDouble, values: &[f32]) -> Result<(), InstanceError>;
    pub fn set_auto_shift(&self);
    pub fn set_coordinate_space(&self, space: CoordinateSpace) -> Result<(), InstanceError>; // 4.4
    pub fn dataref_count(&self) -> usize;
}

/// 4.4: several objects at fixed offsets, moving together.
pub struct InstanceBuilder<'a> { /* objects with offsets, datarefs, space, auto-shift */ }
impl<'a> InstanceBuilder<'a> {
    pub fn object(self, object: &'a ObjectRef, offset: ObjectDrawInfo) -> Self;
    pub fn datarefs(self, names: &[&str]) -> Self;
    pub fn coordinate_space(self, space: CoordinateSpace) -> Self;
    pub fn auto_shift(self, on: bool) -> Self;
    pub fn build(self) -> Result<Instance, InstanceError>;
}

pub enum CoordinateSpace {
    World,
    AircraftInterior { aircraft: usize },   // 0 = user's aircraft
    AircraftExterior { aircraft: usize },
    Camera,
}

pub enum InstanceError {
    NoObjects,
    TooManyObjects,
    DatarefNameContainsNul { index: usize },
    /// X-Plane returned no instance.
    CreateFailed,
    /// `set_position` got the wrong number of dataref values.
    WrongValueCount { expected: usize, got: usize },
    /// The aircraft index in a `CoordinateSpace` doesn't fit a C `int` (added in chunk 4).
    AircraftIndexOutOfRange,
}
```

- **The instance borrows its objects only while it's created.** X-Plane keeps its own reference, so `Instance` doesn't hold the `ObjectRef`, and the plugin may drop it straight away.
- **Dataref names are copied into `CString`s**, NULL-terminated (`{ NULL }` for none, never a null pointer), and kept for the instance's lifetime. XPPython3 frees them straight after the call, which suggests X-Plane copies them, but no SDK document says so; keeping them costs a few bytes per instance and removes the risk.
- **`set_position` checks `values.len()`** against the number of datarefs before calling X-Plane, because a short slice would make X-Plane read past its end. It always passes a valid pointer, even with no datarefs: a null pointer crashed animated objects (the header's pre-11.50 bug note; Laminar's article comments).
- **Drawing callbacks:** the docs say never to call `set_position` from one. The wrapper can't detect that, so it's documented on the methods.
- **Documented on `Instance`** (from Laminar's article): register custom datarefs before loading the object and list them on the instance; their accessors are never called (they can return 0), and DataRefTool won't show instance values; instanced objects can't have manipulators or `ATTR_hard`.
- `ObjectDrawInfo` / `ObjectDrawInfoDouble` (existing) are the position types. `CoordinateSpace` folds the aircraft index into the two aircraft variants, so an index can't be given for world or camera space.
- `Instance` isn't `Send` (it holds a raw pointer) or `Clone`, like the other handles. `compile_fail` tests in `src/doctests.rs`.

## Breaking changes

- `load_object` returns `Result<ObjectRef, LoadObjectError>`.
- `ObjectRef::from_raw` is no longer public.
- `InstanceRef` and `create_instance_ref` are replaced by `Instance`, `Instance::create` and `Instance::builder`.

Nothing in the repo uses the instance wrapper today, and only the docs call `load_object`.

## Chunks

1. **Object loading:** `load_object` returns `Result`; `LoadObjectError`; `from_raw` crate-private; `// SAFETY:` comments on the object code.
2. **Lookup and async:** `lookup_objects`, `load_object_async` (refcon box, `catch_panic` trampoline).
3. **`Instance`:** `create`, `set_position`, `set_position_double`, `set_auto_shift`, `Drop`; `InstanceError`; `compile_fail` tests (not `Clone`, not `Send`). Unit tests for the pure parts: building the NULL-terminated name list, and the value-count check.
4. **4.4 additions:** `InstanceBuilder` (`XPLMCreateInstanceEx`), `CoordinateSpace`, `set_coordinate_space`.
5. **Test object** (requested 2026-11-23): an animated, textured OBJ8 giant for testing instances by eye. See [Test object](#test-object-the-giant).
6. **Example `ex13_instances`:** registers the giant's four custom datarefs before loading it (Laminar's first trick), then places giants near the user's aircraft as described in [Test object](#test-object-the-giant): world-space instances with different values, a multi-object instance and one in aircraft-exterior space. A flight loop pushes each instance's values every frame. (The automated in-sim tests keep using stock objects, which every install has.)
7. **Docs and tests:** module docs, `PROGRESS.md` (every symbol), `docs/testbench.md`, in-sim tests, the checklist.

## Test object: the giant

A large, textured, animated object for checking instances by eye, written to the [OBJ8 spec](https://developer.x-plane.com/article/obj8-file-format-specification/). The stock windsock (`Resources/default scenery/sim objects/landscape/windsock.obj`) is the working reference for the parts the spec leaves open.

### What it is

A blocky giant, about **30 m tall**, standing on the ground at its origin. All parts are boxes, so the geometry is simple to generate and check.

| Part | Size | Animation | Driven by |
| --- | --- | --- | --- |
| Legs | 2 × (2.5 × 12 × 2.5 m) | none | |
| Torso | 9 × 10 × 4 m | none | |
| Head | 4 × 4 × 4 m | turns left and right (±60°) | **custom** `xplm_oxide/giant/head_turn` (−1 to 1), per instance |
| Left arm | upper arm and forearm, 1.5 m thick, 5 m each | waves forever: shoulder −20° to 160°, elbow bend | **default** `sim/time/total_running_time_sec`, looped with `ANIM_keyframe_loop` |
| Right arm | same | raises and waves | **custom** `xplm_oxide/giant/wave` (0 to 1), per instance |
| Antenna on the head | 0.3 × 3 × 0.3 m | shown or hidden | **custom** `xplm_oxide/giant/antenna` (0 or 1), hidden by `ANIM_hide 0 0.5` |

- **Lights** (`LIGHT_NAMED`, chosen from X-Plane's `lights.txt`):
  - `obs_red_day` on top of the antenna: the stock red obstruction light (flashing at 0.5 Hz, 3,000 cd), which suits a 30 m structure. The `_day` variant shows by day and night; `obs_red_night` only shows at night (its `DAY` column is 0). It sits on the antenna, so hiding the antenna should hide the light too (the spec says hidden geometry suspends its lights).
  - `airplane_beacon` on the right hand, inside the arm's animation. It's driven by the sim dataref `sim/graphics/animation/lights/airplane_beacon_light_rotate`, so it flashes when the **user's aircraft's beacon switch** is on. That checks a light follows an animated part, and gives a light driven by a shared sim dataref on a limb driven by a per-instance one.
- **Glow:** the eyes and a chest panel glow at night through a `TEXTURE_LIT` texture. Their brightness is set by `ATTR_light_level` on a fourth **custom** dataref, `xplm_oxide/giant/glow` (0 to 1), per instance.

The custom datarefs are the instance's datarefs, in a fixed order (`head_turn`, `wave`, `antenna`, `glow`), so each instance can wave, turn, glow and show its antenna on its own. The left arm uses a default sim dataref, so it waves even with no plugin pushing values. That shows the difference between the two kinds of dataref. Following Laminar's article, the plugin registers the four custom datarefs *before* loading the object (their accessors just return 0).

### How it's made

- **Generated by a script**, `scripts/make_giant.py` (standard library only, no new dependencies). It writes the `.obj` and the two PNGs. Hundreds of hand-written `VT` lines would be error-prone; generating them guarantees correct counts, clockwise front faces, outward normals and UVs. The output is checked in too, so building doesn't need Python.
- **Texture:** a 512 × 512 PNG atlas with flat-coloured, lightly patterned areas: body panels, a face with eyes, arm stripes, the antenna. The matching `TEXTURE_LIT` PNG is black except the eyes and chest panel.
- **Files:** `examples/ex13_instances_assets/giant.obj`, `giant.png`, `giant_LIT.png`. `scripts/install_plugin.py` learns to copy an example's `<example>_assets/` folder next to its `.xpl`. The plugin then loads the object by its path relative to the X-Plane folder: `Resources/plugins/ex13_instances/assets/giant.obj`.
- **No `ATTR_hard` and no manipulators** (not allowed on instanced objects).

### What it checks by eye (`ex13` and the checklist)

- One instance in **world space** near the aircraft, its right arm waving from the instance's `wave` value. That checks `set_position` values reach the object.
- Several instances side by side with **different** values (one turns its head, one hides its antenna, one glows), so each instance animates independently.
- A **multi-object instance** (4.4): two giants as one rigid group.
- One instance in **aircraft-exterior space** (4.4), riding along beside the aircraft.
- The left arm waves on every giant at once (default dataref); the right arms don't (custom, per instance).
- The red light on the antenna flashes, and disappears with the antenna on the instance that hides it.
- With the aircraft's beacon switch on, every giant's right hand flashes, and the light follows the waving hand.
- At night: the eye and chest glow, brighter on the instance with a higher `glow` value.

### As built

- 264 vertices, 132 triangles; `giant.obj` 15 KB, the PNGs 3 KB and 1 KB.
- The generator refuses to write output unless every triangle is clockwise seen from outside (the same check passes for all 2,600 triangles of the stock windsock) and the `ANIM` blocks balance.
- Unused texture cells are the same dark grey as the "top" region, so nothing bright bleeds into neighbouring cells at a distance (mipmaps).
- `scripts/install_plugin.py` copies `examples/<name>_assets/` to `Resources/plugins/<name>/assets/` (also for `--out-dir` bundles).

### Things only an in-sim run can confirm

All four confirmed by the in-sim checklist on 2026-11-24 (steps 2 and 4 to 6 passed).


- That `ATTR_light_level` uses an instance's own `glow` value. Laminar documents per-instance values for animation; brightness isn't mentioned.
- That a named light inside an `ANIM` block follows the animation. Stock aircraft do this, but the spec doesn't say so.
- That `airplane_beacon` on an instanced scenery object follows the user aircraft's beacon dataref (it's normally used on aircraft).
- The UV orientation of the PNG. The spec says `t = 0` is the bottom of the texture; the script follows that, and a wrongly flipped face would be obvious.

## In-sim tests (`scenery` and new `instance` groups)

The stock objects used are in every X-Plane 12 install: the library path `lib/airport/Ramp_Equipment/Chocks_1.obj` and the file `Resources/default scenery/900 roads/ramp_pylon.obj`.

- `scenery::object_loads`, `scenery::missing_object_is_an_error`, `scenery::path_with_nul_is_an_error`
- `scenery::library_lookup_finds_stock_object` (near the user's aircraft)
- `scenery::async_load_delivers_object` (async; also a missing file delivers an error)
- `instance::instance_is_created_and_destroyed`
- `instance::set_position_checks_value_count`
- `instance::instance_with_datarefs_takes_values`
- `instance::multi_object_instance_is_created` (4.4)
- `instance::coordinate_space_can_change` (4.4)

What the tests can't see is whether the object is *drawn* in the right place. The checklist covers that by eye, with `ex13`.

## In-sim checklist

Run once, after chunk 7. **Passed 2026-11-24:** every step passed, with 0 failed tests and no crashes.

1. **Intended behaviour:**
   - objects load from files, the library and in the background; failures are errors, not crashes;
   - instances appear where they're put, animate from their own dataref values, and disappear when dropped;
   - multi-object and aircraft-space instances (XPLM 4.4) work;
   - nothing crashes on Reload plugins or quit.
2. **Setup:**
   ```sh
   python3 scripts/install_plugin.py ex0_testbench
   python3 scripts/install_plugin.py ex13_instances
   ```
   Check that `Resources/plugins/ex13_instances/assets/` has `giant.obj`, `giant.png` and `giant_LIT.png`. Start a flight with the default Cessna 172 on a runway, in daylight, with the beacon switch off.
3. **Steps** (expected result after each):
   1. Plugins → XPLM Oxide Test Bench → **Run all tests**. Expected: 0 failed and 0 panics. The new `scenery` object tests and the `instance` group pass.
   2. Look ahead of the aircraft. Expected:
      - a row of three giants 150 m ahead, facing you, standing on the ground (not floating or sunk), right way up, with the face texture the right way up;
      - two more giants side by side, 250 m ahead;
      - one giant off your right wing.
   3. Watch the row. Expected:
      - every giant's **left arm** (on your right as you face them) waves in step with the others;
      - the left-hand giant of the row waves its right arm quickly and turns its head;
      - the middle one stands still, with no antenna;
      - the right-hand one waves slowly and turns its head the other way;
      - the two giants 250 m ahead move identically (one instance).
   4. The red light on top of each antenna flashes. Expected: on every giant except the middle one (its antenna, and the light with it, is hidden).
   5. Turn the aircraft's beacon on. Expected: every giant's right hand flashes, and the light follows the waving hand. Turn it off again.
   6. Set the time to night (Settings → Date & Time). Expected: the eyes and chest panels glow, brightest on the left-hand giant, dim on the middle one, half on the right-hand one.
   7. Take off and fly a circuit. Expected: the giant off your right wing flies along with you, and the other giants stay where they were placed.
   8. Fly about 50 km away and back, to make X-Plane shift its local coordinate origin. Expected: the giants are still in the same place.
   9. Plugins → Instances Example → **Place giants here**. Expected: the old giants disappear, and new ones appear ahead of where you are now.
   10. Developer → Reload plugins, twice; then quit. Expected: no crash; the giants reappear after each reload.
4. **If a step fails, capture:** `Log.txt` (look for `ex13_instances:` and `[testbench]` lines), the test bench's `results.json`, and a screenshot of what you see.

Steps 4 to 6 answer the open questions listed under [Things only an in-sim run can confirm](#things-only-an-in-sim-run-can-confirm).

## Decisions

Answered 2026-11-23:

- **Names:** `InstanceRef` is renamed `Instance`; `create_instance_ref` becomes `Instance::create`. `ObjectRef` keeps its name.
- **`ObjectRef::from_raw`:** crate-private.
- **Scope:** all chunks, including library lookup and async loading (chunk 2) and the `ex13_instances` example (chunk 5).
- **Test object** (added 2026-11-23 at the user's request): the giant, as designed in [Test object](#test-object-the-giant), built as chunk 5, after the instance API.
