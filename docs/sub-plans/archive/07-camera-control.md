# Camera control

Fix `CameraControlHandle` so a plugin can actually control the camera, and release it safely. From the bug in [TODO.md](../../TODO.md#bugs) ("Camera control never runs its callback"). Tested by hand with `ex9_camera_control`, at the user's request.

**Status: done.** Approved 2026-11-25; in-sim checklist passed 2026-11-25 (every step; all tests pass).

## Status

| Chunk | Status |
| --- | --- |
| 1. Reproduce with `ex9` (it can't control the camera today) | Skipped (decision 3): the cause is clear from the code |
| 2. Fix the wrapper | Done (6 unit tests) |
| 3. `ex9`: take and release the camera from a menu | Done; passed in-sim 2026-11-25 |
| 4. Test bench test, docs, `PROGRESS.md`, in-sim checklist | Done (3 new test bench tests); in-sim checklist passed 2026-11-25 |

## What's wrong today (`src/wrappers/xplmwrap_camera.rs`)

1. **The callback is never stored.** `CameraControlHandle::create` ignores its `callback` argument (`#[allow(unused_variables)]`). `create_plugin_fn` passes `None` as the refcon, so the trampoline gets a null refcon, returns 0, and X-Plane takes the camera back on the first frame. `ex9` can't work.
2. **`control_camera` passes the wrong pointer.** It boxes a *reference* to the caller's `Option<Box<T>>` (`Box::new(b)` where `b: &Box<T>`), leaks that box, and the trampoline casts it to a `CameraControlCallbackBox`, a different type. If a refcon were ever passed, this would be undefined behaviour. `control_camera` is a safe public function taking a raw callback, so callers can hit it.
3. **`Drop` doesn't release the camera.** It only frees the refcon. If the callback were stored, X-Plane would keep calling it after the drop: a use-after-free.
4. **No `// SAFETY:` comments** on the `unsafe` blocks.
5. **Smaller things:**
   - The type is spelt `CameraControlDurration`, and its doc comments have typos.
   - `CameraControlCallbackBox` and the `CameraCallback` type are public, though plugins can't use them.
   - `dont_control_camera` calls `XPLMDontControlCamera` whenever *any* plugin controls the camera, not only this one.
   - `PROGRESS.md` marks `XPLMReadCameraPosition` ✅, but it isn't wrapped.

The test bench has one camera test (`camera_is_not_controlled_at_rest`), which can't see any of this.

## What the SDK says (`XPLMCamera.h`)

- `XPLMControlCamera(howLong, func, refcon)`: "repositions the camera on the next drawing cycle". `func` must be non-null. Calling it again replaces the callback and refcon.
- The callback fills in the position and returns 1 to keep control, or 0 to give it up; "the contents of the structure as you are called are undefined".
- When X-Plane takes control away (e.g. the user picks another view, with `UntilViewChanges`), the callback is called once with `inIsLosingControl` set and a **null** position.
- `XPLMDontControlCamera`: the callback is *not* called with the losing-control flag. "You should not use this routine unless you are in possession of the camera."
- There's no call to ask *which* plugin controls the camera.

## Design

```rust
/// Controls the camera while it exists. Dropping it gives the camera back to X-Plane.
pub struct CameraControlHandle {
    state: NonNull<RefCell<CameraState>>, // the refcon X-Plane passes back
}

struct CameraState {
    callback: Box<dyn FnMut(&mut CameraPosition, bool) -> bool>,
    id: u64,           // which `create` call this is (see below)
    in_control: bool,  // false once the callback gave the camera up or X-Plane took it
}
```

- **`create(duration, callback) -> Self`** boxes the callback into a `CameraState`, passes it as the refcon with the trampoline, and keeps the pointer. `create_plugin_fn` keeps its signature and behaviour (the `Busy` and `NotLoaded` handling from plan 04).
- **The trampoline** reaches the state through the `RefCell`. It sets `in_control = false` when the callback returns `false`, when X-Plane says it's losing control (null position), or when the callback panics. A `// SAFETY:` comment on every `unsafe` block.
- **Who controls the camera.** A plugin can create a second handle while the first exists. X-Plane then calls only the new callback, and the old one is never told. If the old handle's `Drop` then called `XPLMDontControlCamera`, it would stop the *new* one. So a thread-local remembers the `id` of the newest handle (the same pattern as the plugin state in `src/plugin.rs`). `Drop` releases the camera only if its handle is the newest and still `in_control`.
- **`Drop`**: releases the camera as above, then frees the state. X-Plane won't call the callback after `XPLMDontControlCamera`, or after it has been replaced. As with `Window`: if a handle is dropped from inside its own callback (the `RefCell` is borrowed), it releases the camera but leaks the state and logs it, instead of freeing the closure while it's running.
- **`dont_control_camera()`** (kept) clears the thread-local too, so a handle's later `Drop` doesn't release a camera it no longer owns.
- **`read_camera_position()`** (new; `XPLMReadCameraPosition`), so `ex9` can log where the camera is. Pure read; non-breaking.
- **Pure parts are unit tested**, without calling X-Plane: the trampoline with a test state (callback called, position written, `in_control` cleared on `false`, on losing control and on a panic, null refcon), and the "is this handle the newest" check.

### `ex9_camera_control` (the test, at the user's request)

Today it takes the camera `Forever` five seconds after start, with no way to give it back. Changed to:

- A **Plugins → Camera Control Example** menu: **Take camera (until view changes)**, **Take camera (forever)**, **Release camera**.
- The callback places the camera 0.001° north of the aircraft, looking south (as now).
- Log lines: when control is taken, the first time the callback runs, when X-Plane takes control away (`is_losing_control`), when the callback gives it up, and when it's released, with `is_camera_being_controlled()` after each.

The in-sim checklist then covers: taking control (both durations), the camera following the aircraft, X-Plane taking it back on a view change (until-view-changes only), releasing from the menu, taking it twice in a row (the second replaces the first, and releasing works), and Reload plugins / quit while in control.

## As built

Chunk 2:

- `src/wrappers/xplmwrap_camera.rs` rewritten as designed. Also added: `CameraControlHandle::is_in_control()` (this handle is the newest and hasn't lost the camera), `impl Default for CameraPosition` (replacing a private `default()`), doc comments on every public item, and a module example.
- `dont_control_camera()` keeps its "only if some plugin controls the camera" check, and now also forgets the newest handle, so a later `Drop` doesn't release again.
- Unit tests (no X-Plane calls): `trampoline_runs_the_callback_and_writes_the_position`, `returning_false_gives_the_camera_up`, `losing_control_tells_the_callback_and_clears_in_control`, `null_refcon_gives_the_camera_up`, `only_the_newest_handle_releases_the_camera`, `durations_round_trip`.
- **The panic case moved to the test bench** (`camera::panicking_camera_callback_is_caught`, chunk 4): `catch_panic` logs through `XPLMDebugString`, which hangs outside X-Plane, so it can't be a unit test.
- `ex9` only got the rename in chunk 2.

Chunk 3:

- `ex9_camera_control` rewritten: no flight loop any more; a **Plugins → Camera Control Example** menu with **Take camera (until view changes)**, **Take camera (forever)**, **Release camera** and **Log camera status**. Log lines (prefix `camera_control:`) when the camera is taken, when the callback first runs, when X-Plane takes it back, when it's released (and whether the handle still had it), and a status line after each: `is_camera_being_controlled()`, `is_in_control()`, and `read_camera_position()`.
- One lint override: `#[expect(clippy::as_conversions, clippy::cast_possible_truncation)]` on a small `to_f32` helper (local coordinates are `f64`, the SDK struct is `f32`; there's no lossy float conversion without `as`). It replaces an `#[allow]` block on the same conversion.
- README's examples table updated.

Chunk 4:

- Test bench (`examples/ex0_testbench/tests/camera.rs`), three new async tests. Each needs the camera free at the start, and holds the camera where it was, so the view doesn't move:
  - `control_runs_callback_and_drop_releases`: the callback runs, X-Plane and the handle report control (`Forever`); after the drop, the camera is free and the callback stops.
  - `second_handle_replaces_first`: only the second callback runs; the first handle doesn't report control, and dropping it leaves the second in control; dropping the second frees the camera.
  - `panicking_camera_callback_is_caught`: called once, then the camera is given up (one panic line in `Log.txt` is expected).
- One lint override: `#[expect(clippy::panic, clippy::panic_in_result_fn)]` on `panicking_camera_callback_is_caught`, as on the matching flight loop test.
- `PROGRESS.md` camera table filled in; `docs/testbench.md` has a `camera` row.

## Breaking changes

All in `xplmwrap_camera`, all on API that can't work today:

- `CameraControlHandle::create(duration, callback, refcon)` loses the `refcon` parameter.
- `control_camera`, `CameraControlCallbackBox` and `CameraCallback` stop being public.
- `CameraControlDurration` is renamed to `CameraControlDuration`, with no alias for the old name.

## In-sim checklist

Run once, after chunk 4. **Passed 2026-11-25:** every step, and every test bench test.

1. **Intended behaviour:**
   - Taking the camera moves the view next to the aircraft, and it follows the aircraft every frame.
   - With **until view changes**, picking another view gives the camera back to X-Plane, and the plugin logs it. With **forever**, it doesn't.
   - **Release** gives the camera back at once. Releasing when the plugin no longer has the camera does nothing to the camera.
   - Taking it a second time replaces the first; release still works.
   - The test bench's camera tests pass and the view doesn't move during them.
   - Reload plugins and quit, with the plugin in control, don't crash, and the camera comes back.
2. **Setup:**
   ```sh
   python3 scripts/install_plugin.py ex0_testbench
   python3 scripts/install_plugin.py ex9_camera_control
   ```
   Start a flight with the default Cessna 172, on a runway, in the default cockpit view.
3. **Steps** (expected result after each):
   1. Plugins → XPLM Oxide Test Bench → **Run all tests**. Expected: 0 failed and 0 panics. The four `camera` tests pass; the view doesn't jump during them. Exactly one `panic in camera control callback` line in `Log.txt` (expected, from `panicking_camera_callback_is_caught`).
   2. Plugins → Camera Control Example → **Log camera status**. Expected in `Log.txt`: `any plugin controls the camera: None; this plugin: false`.
   3. **Take camera (until view changes)**. Expected: the view jumps to about 110 m ahead (north) of the aircraft, at its altitude, looking back at it. `Log.txt`: `took the camera (UntilViewChanges)`, `camera callback is running`, and a status line with `Some(UntilViewChanges); this plugin: true`.
   4. Press a view key (e.g. the external view). Expected: X-Plane shows that view; `Log.txt`: `X-Plane took the camera back`. Then **Log camera status**: `None; this plugin: false`.
   5. **Release camera**. Expected: `released the handle (it had the camera: false)`; the view doesn't change.
   6. **Take camera (forever)**, then press a view key. Expected: the view stays next to the aircraft (forever ignores view changes); no `took the camera back` line.
   7. Take off and fly for a minute. Expected: the camera keeps the aircraft in view, about 110 m north of it.
   8. **Take camera (forever)** again (replacing the first). Expected: the view stays; `Log.txt`: `took the camera (Forever)`, status `Some(Forever); this plugin: true`.
   9. **Release camera**. Expected: the view goes back to the one X-Plane had; `released the handle (it had the camera: true)`; status `None; this plugin: false`.
   10. **Take camera (forever)**, then Developer → **Reload plugins**. Expected: no crash; the view goes back to X-Plane's. Then quit with the camera taken again. Expected: no crash.
4. **If a step fails, capture:** `Log.txt` (search for `camera_control:` and `[testbench]`), the test bench's `results.json`, and a screenshot of the view.

## Chunks

1. **Reproduce.** Skipped: the callback is visibly never stored, and the fixed `ex9`'s checklist shows the fix works.
2. **Fix the wrapper** as designed, with the unit tests.
3. **`ex9`** with the menu and log lines.
4. **Test bench test, docs and checklist:**
   - A test bench test, `camera::control_runs_callback_and_drop_releases` (async, a few frames): take the camera `Forever`; check the callback ran and `is_camera_being_controlled()` is `Some(Forever)`; drop the handle; next frame, check it's `None` and the callback stopped. The camera jumps for those frames during a run.
   - Doc comments (`# Examples` for the handle), `PROGRESS.md` (`XPLMReadCameraPosition`, `XPLMCameraControl_f`), the in-sim checklist. Tick the TODO bug after the run.

## Decisions

Answered 2026-11-25:

1. **Private:** `control_camera`, `CameraControlCallbackBox` and `CameraCallback` become private.
2. **Rename:** `CameraControlDurration` → `CameraControlDuration`, no deprecated alias.
3. **Reproduce first:** skipped; the cause is clear from the code.
4. **Tests:** `ex9` by hand (as asked) **and** a test bench test.
