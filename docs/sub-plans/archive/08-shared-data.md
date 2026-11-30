# Sharing data between plugins

Wrap the SDK's shared data API (`XPLMShareData`, `XPLMUnshareData`, `XPLMDataChanged_f`) in `xplmwrap_data_access`. From the task list in [TODO.md](../../TODO.md) ("Complete `xplmwrap_data_access` API: inter-plugin data sharing").

**Status: done.** Approved 2026-11-25; in-sim checklist passed 2026-11-26 (every step, with XPLM 4.4 / X-Plane 12.4.4; Reload plugins with XJet removed, see below). See [Decisions](#decisions).

## Status

| Chunk | Status |
| --- | --- |
| 1. Shared "free unless in use" helper (used by `Window` and the camera too); `SharedData`, with unit tests | Done (5 unit tests) |
| 2. Example `ex14_shared_data` | Done; passed in-sim 2026-11-26 |
| 3. Test bench tests, docs, `PROGRESS.md`, in-sim checklist | Done (6 new test bench tests); in-sim checklist passed 2026-11-26 |

## What the SDK says (`XPLMDataAccess.h`, "Sharing data between multiple plugins")

- **Shared data has no owner.** X-Plane allocates the memory when the first plugin shares a name; any plugin can create it. Plugins read and write it with the normal `XPLMFindDataRef` / `XPLMGet…` / `XPLMSet…` calls; nobody gets the memory itself.
- **`XPLMShareData(name, type, notify, refcon)`** connects to the data, creating it if needed. Returns false if it exists **with a different type**. `notify` (may be null) is called with `refcon` when the data changes.
- **When is `notify` called?** The overview says "every plugin that is sharing the data is notified when the data is changed"; the callback's own comment says "whenever any **other** plug-in modifies shared data". So whether a plugin is notified of its own writes is unclear; the in-sim tests find out and the docs then say. **Answer (X-Plane 12.4.4, 2026-11-26):** it is, synchronously, inside the write.
- **`XPLMUnshareData(name, type, notify, refcon)`** removes that notification. The arguments must match the `XPLMShareData` call exactly. The memory isn't necessarily freed: other plugins may still share it.
- Both: main thread only.

## Today

Nothing is wrapped. `PROGRESS.md` lists `XPLMShareData` as not done, and "Sharing data between plugins" as an open item under XPLMDataAccess.

## Design

```rust
/// This plugin's share of a piece of shared data. Dropping it unshares (`XPLMUnshareData`).
pub struct SharedData {
    name: CString,
    data_type: DataRefType,
    /// The notification closure, passed to X-Plane as the refcon; `None` without one.
    on_change: Option<NonNull<RefCell<Box<dyn FnMut()>>>>,
}

impl SharedData {
    /// Share `name` as `data_type`, without change notifications.
    pub fn share(name: &str, data_type: DataRefType) -> Result<Self, ShareError>;
    /// Share it, and call `on_change` when the data changes.
    pub fn share_with_callback(name: &str, data_type: DataRefType,
                               on_change: impl FnMut() + 'static) -> Result<Self, ShareError>;
    /// Share it, calling a method on the plugin struct when it changes (as `create_plugin_fn`
    /// elsewhere: a `Busy` plugin is logged and the notification dropped).
    pub fn share_plugin_fn<T: PluginState>(name: &str, data_type: DataRefType,
                                           handler: fn(&mut T)) -> Result<Self, ShareError>;
    pub fn name(&self) -> &str;
    pub fn data_type(&self) -> DataRefType;
}

pub enum ShareError {
    NameContainsNul,
    UnsupportedType,              // `DataRefType::Unknown`; refused before calling X-Plane
    TypeMismatch { name: String }, // already shared with another type
}
```

- **Reading and writing** goes through the existing typed handles: `DataRefInt::find(shared.name())`, then `get` / `set` (decision 1).
- **`Drop`** calls `XPLMUnshareData` with the same name, type, function and refcon, then frees the closure. If it's dropped from inside its own notification, the closure is leaked and logged, as `Window` and `CameraControlHandle` do (decision 3).
- **The notification trampoline** wraps the closure in `catch_panic`, and reaches it through a `RefCell` (a re-entrant notification is logged and skipped). Every `unsafe` block gets a `// SAFETY:` comment.
- Not `Clone` (it would unshare twice) and not `Send` (main thread only).
- **Unit tests** (no X-Plane calls): the trampoline runs the closure; a null refcon is ignored; `DataRefType::Unknown` is refused before X-Plane is called; a name with a NUL is refused.

## As built

Chunk 1:

- `utils::free_callback_state(state, owner)` (crate-private, `unsafe`): frees a `NonNull<RefCell<T>>` refcon, or leaks it with a log line if it's borrowed (the handle is being dropped inside its own callback). `Window` and `CameraControlHandle` now use it, with no change in behaviour (the log line's wording is now the same for all three). Row added to `AGENTS.md`'s helper table.
- `SharedData` (`share`, `share_with_callback`, `share_plugin_fn`, `name`, `data_type`) and `ShareError` in `xplmwrap_data_access`, as designed. `share_plugin_fn` logs both `StateError`s and skips that notification (as `log_state_error`'s docs ask: never skipped silently). A failed `XPLMUnshareData` is logged.
- Unit tests: `data_changed_trampoline_runs_the_callback` (also checks the helper frees the closure), `data_changed_trampoline_ignores_a_null_refcon`, `sharing_without_a_callback_passes_nulls`, `unknown_type_is_refused_before_x_plane_is_called`, `shared_data_name_with_nul_is_refused`. The helper's leak path logs through X-Plane, so it can't be unit tested.

Chunk 2:

- `examples/ex14_shared_data.rs`: shares `xplm_oxide/example/shared_counter` (int) with a change callback that logs the value; **Plugins → Shared Data Example → Increment counter / Log counter**; increments when another plugin sends `INCREMENT_MESSAGE` (`0x0100_1401`; messages below `0x00FF_FFFF` are reserved for X-Plane). Signature `com.innermarker.xplm-oxide.ex14_shared_data`. Log prefix `shared_data:`.
- Its change callback is a plain closure, not `share_plugin_fn`: the plugin changes the counter from its own menu and message handlers, and a synchronous notification would then find the plugin struct `Busy`. The example's comments say so.
- Needs only XPLM 4.0 (`check_xplane_version.py`). README examples table updated.
- **Found:** `send_plugin_message` leaks the box it makes for `Some(data)`, and has a `# Safety` section though it's safe. Not affected here (the test bench sends `None`); recorded as a bug in `docs/TODO.md`.

Chunk 3:

- Six test bench tests in `examples/ex0_testbench/tests/data_access.rs`:
  - `shared_int_round_trips`, `sharing_with_another_type_is_refused`, `shared_float_array_round_trips` (also logs how many values the array holds before and after a write: `[testbench] observed: a shared float array …`);
  - `own_write_notification_is_recorded`: logs whether the plugin's own write ran its callback (`[testbench] observed: writing shared data this plugin watches …`) and passes either way. Once the run shows the answer, the test checks it and `SharedData`'s docs say it (done after the first run, below);
  - `other_plugins_write_notifies` and `dropped_shared_data_stops_notifications`: message `ex14` (same message ID and signature constants as the example) and fail with install instructions if it isn't loaded. The second keeps a callback-less share open so the counter stays shared after the watched one is dropped.
- No new lint overrides. `PROGRESS.md` (the three symbols, and the XPLMDataAccess item) and `docs/testbench.md` updated. The README examples table was done in chunk 2.

After the first in-sim run (2026-11-26; all tests passed):

- **Observed:** a plugin's own write runs its callback once, inside the write. A shared float array held 1 value when first shared and 3 after writing 3. `SharedData`'s docs now say both (and that callbacks run inside the write), and `share_plugin_fn`'s docs warn that a plugin writing its own shared data from its callbacks gets `Busy`.
- `own_write_notification_is_recorded` became the sync test `own_write_notifies_at_once` (checks one call, during the write). `shared_float_array_round_trips` checks the array isn't empty and holds 3 values after the write, instead of logging.
- **Fixed:** every unshare *without* a callback logged `XPLMUnshareData failed` (4 times in the run); the 3 with callbacks didn't. X-Plane returns false when there's no callback to remove, so `Drop` now only logs a failure when there was one.
- **Added:** Plugins → XPLM Oxide Test Bench → **Reload plugins**, and the same button in the ImGui window (X-Plane 12 has no Developer menu item for it).
- **Reload plugins hung X-Plane** (step 6). See [the analysis below](#reload-plugins-hang).

## In-sim checklist

Run once, after chunk 3. **First run 2026-11-26:** steps 1–5 passed; step 6 hung (below). **Second run, XJet removed:** every step passed.

1. **Intended behaviour:**
   - Two plugins sharing a name see the same value; a write by one runs the other's callback, which reads the new value.
   - Sharing a name with a second type is refused; dropping a share stops its callback; neither crashes.
   - The run answers two questions the SDK leaves open (logged, not checked): is a plugin told about its own writes, and how big is a shared array?
   - Reload plugins and quit, with both plugins sharing the counter, don't crash.
2. **Setup:**
   ```sh
   python3 scripts/install_plugin.py ex0_testbench
   python3 scripts/install_plugin.py ex14_shared_data
   ```
   Start any flight (e.g. the default Cessna 172 on a runway).
3. **Steps** (expected result after each):
   1. In `Log.txt`, after loading: `shared_data: sharing xplm_oxide/example/shared_counter`, and no `could not` line.
   2. Plugins → XPLM Oxide Test Bench → **Run all tests**. Expected: 0 failed and 0 panics; the six new `data_access` tests pass. `Log.txt` has `shared_data: plugin … asked for an increment` twice, each followed by `counter changed to N` and `set the counter to N`, and no `XPLMUnshareData failed` line.
   3. Plugins → Shared Data Example → **Log counter**. Expected: `shared_data: counter is N`, the value after the test bench's two increments.
   4. **Increment counter**. Expected: `set the counter to N+1`. `shared_data: counter changed to N+1` comes just before it (ex14 is told about its own write, inside it).
   5. Run the test bench tests again. Expected: all pass again (the shared data survived the first run, and the tests don't assume a starting value).
   6. Plugins → XPLM Oxide Test Bench → **Reload plugins** (or the button in the Test Bench window; X-Plane 12 has no Developer menu item for it). Expected: no crash; `sharing …` logged again; **Log counter** works. Then quit X-Plane. Expected: no crash, no `XPLMUnshareData failed` line.
4. **If a step fails, capture:** `Log.txt` (search for `shared_data:`, `[testbench]` and `[xplm-oxide]`), and the test bench's `results.json`.

## Reload plugins hang

From `Log.txt` of the first run:

1. `[testbench] reloading all plugins`, then every plugin is disabled and unloaded cleanly, the test bench and `ex14` included. No `XPLMUnshareData failed` or other error from either.
2. X-Plane 12.4.4 then shows a dialog, "Please place your new plugin in the plugins folder. I will then reload all plugins." (`XPLMReloadPlugins` shows it; the SDK header doesn't say so.)
3. After it, the plugins load again: the test bench, `ex14` (`sharing …` logged) and `ex9` all load.
4. XJet (Airfoil Labs, a Java plugin) starts its JVM and the log stops there, after two lines: `[xjet/64/mac.xpl]: XPLMWindowCallbackRecord … is being deleted by a different plugin`, created by the test bench at 99.47 s (just after the dialog, i.e. the reloaded test bench's windows), then an `XPLMTextureResource … used incorrectly` violation by XJet.

So the hang is inside XJet's start. **Confirmed 2026-11-26:** with XJet moved out of `Resources/plugins`, Reload plugins works and every test passes. Reload-plugins steps in future checklists need XJet (or any other Java plugin) removed first. A JVM can't, in general, be created a second time in the same process, which would explain a hang on any reload, whatever else is loaded. The two "deleted by a different plugin" lines are X-Plane blaming XJet for deleting the test bench's window records; why is unknown. **Next:** repeat the reload with XJet moved out of `Resources/plugins`. If that passes, the hang is XJet's; if the window lines appear without XJet, they're ours to investigate.

## Testing

A plugin may not be notified of its own writes (see above), so a real test needs **two plugins**: a new example, `ex14_shared_data`, and the test bench.

- **`ex14_shared_data`** shares `xplm_oxide/example/shared_counter` (int) with a notification that logs the new value, and has a **Plugins → Shared Data Example → Increment** menu item.
- **Cross-plugin test (decision 2):** the test bench shares the same name with a notification, then sends `ex14` a message (its signature, found with `find_plugin_by_signature`; the message ID is a constant both use) asking it to increment. The test passes when the test bench's notification runs and it reads the new value. If `ex14` isn't installed, the test fails with a message saying to install it.
- **Test bench tests, one plugin:**
  - sharing an int, then `DataRefInt::find`, `set` and `get` round-trip;
  - sharing the same name as a float is `ShareError::TypeMismatch`;
  - whether a plugin's own write notifies it (the test records what happens, and checks it matches what the docs then say);
  - dropping the `SharedData` stops notifications.
- **Array types** are accepted, but the SDK doesn't say how big a shared array is. One test bench test writes and reads back a shared float array, and the docs say what X-Plane does.

## Chunks

1. **`SharedData`, `ShareError` and the trampoline**, with unit tests.
2. **`ex14_shared_data`** and the message it answers.
3. **Test bench tests**, doc comments (`# Errors`, an example), `PROGRESS.md`, `docs/testbench.md`, the README examples table, the in-sim checklist.

## Decisions

Answered 2026-11-25:

1. **API:** a `SharedData` handle; read and write with the existing `DataRef*` handles.
2. **Cross-plugin test:** `ex14_shared_data` plus an automated test bench test that messages it.
3. **Helper:** the "dropped inside its own callback" code moves into one helper in `src/utils.rs`, used by `Window`, `CameraControlHandle` and `SharedData` (no change in behaviour), with a row in `AGENTS.md`'s helper table.
