# Finish `xplmwrap_scenery`: terrain probes, struct sizes, tidy

From the task list in [TODO.md](../../TODO.md) ("Complete `xplmwrap_scenery` API").

**Status: done.** Approved 2026-11-27 (see [Decisions](#decisions)); in-sim checklist passed 2026-11-27 (every step, all tests).

## Today

Every function in `XPLMScenery.h` is wrapped (`PROGRESS.md`), except `XPLMDrawObjects`, which is deprecated and not planned. Object loading and library lookup were redone in plan 05 and are in good shape. The **terrain probe** and **magnetic variation** parts are older, and have these problems:

**Probes**

- `create_probe` never checks for null: `ProbeRef` can hold a null handle, and `Drop` would pass it to `XPLMDestroyProbe`. There's no `// SAFETY:` comment on its `unsafe` blocks.
- `ProbeType` and `ProbeResult` are hand-written enums with `#[allow(unused_variables)]`:
  - `ProbeType::from_raw` ignores its input and always returns `ProbeY`;
  - `ProbeResult::from_raw` turns an unknown value into `ProbeError` silently.

  `raw_enum!` does this properly (`from_raw` returns `Option`, `ALL` for tests).
- `probe_terrain` returns `Err(ProbeResult)`, and `ProbeResult` includes `ProbeHitTerrain`, which can't be an error.
- `ProbeInfo` is only ever an output, but has a public `size` field, `recalc_size()`, and a 10-argument `new` (with `#[allow(clippy::too_many_arguments)]`). Field names are abbreviated (`loc_x`, `norm_vec_x`).
- `ProbeRef` has a `Display` that prints the raw pointer, and its docs mention `from_raw` / `into_raw` methods users don't have.

**Object positions** (`ObjectDrawInfo`, `ObjectDrawInfoDouble`, used by the instance API)

- Both have a public `struct_size` field and `recalc_size()`. The instance wrapper builds the SDK structs itself and sets the size there, so these are never used. They're a leftover that invites users to set a meaningless value.

**Magnetic variation**

- Works and has test bench tests. Missing `// SAFETY:` comments; typos in the docs.

**Module docs:** typos ("guarentee", "implimentation", "Arguements", "equivelant").

## Plan

1. **`ProbeType`, `ProbeResult` with `raw_enum!`** (breaking: `from_raw` returns `Option`). Unit tests: round trip; unknown values are `None`.
2. **Probe creation and queries** per questions 1 and 2: a probe that can't hold a null handle (`NonNull`), creation that reports failure, and an error type with only the failure cases.
3. **`ProbeInfo`** per question 3.
4. **`ObjectDrawInfo`, `ObjectDrawInfoDouble`:** remove `struct_size` and `recalc_size` (breaking; question 3 covers it too).
5. **Tidy:** `// SAFETY:` comment on every `unsafe` block; drop `ProbeRef`'s `Display` and the stale docs; fix the typos; `#[expect]` in place of any remaining `#[allow]`.
6. **Callers:** `ex13_instances` and the test bench's scenery tests follow the new names.

**Tests:**

- Unit: the two enums; `ProbeInfo` from a raw `XPLMProbeInfo_t` (a pure conversion function, so it's testable without X-Plane).
- Test bench: the existing probe tests (hit below the aircraft; reuse) on the new API. Add `probe_far_below_terrain_still_hits` or similar only if it shows something new; a "missed" case is hard to produce (X-Plane says "perhaps off the side of the planet").
- In-sim: `ex13_instances` still stands its giants on the ground (it probes the terrain for their height).

## As built

Chunk 1 (`src/wrappers/xplmwrap_scenery.rs`, probe section rewritten):

- **`ProbeType`, `ProbeResult`** use `raw_enum!` (raw types `XPLMProbeType` / `XPLMProbeResult`): `from_raw` returns `Option` (breaking), `ALL` lists the variants. The `#[allow(unused_variables)]` overrides are gone. `Display` kept.
- **`ProbeError { Missed, Failed }`** (new): `probe_terrain`'s error (breaking). An unknown result from X-Plane is `Failed`, never a hit.
- **`ProbeCreateError::CreateFailed`** (new); **`create_probe` returns `Result<ProbeRef, ProbeCreateError>`** (breaking).
- **`ProbeRef`** holds a `NonNull` handle, so `Drop` never destroys a null probe. Its `Display` (which printed the raw pointer) and the docs about `from_raw` / `into_raw` are gone.
- **`ProbeInfo`:** `size`, `new` and `recalc_size` removed (breaking); `Default` and `Display` kept (`Display` now reads `location: (x, y, z), normal: …`). The conversion from `XPLMProbeInfo_t` (`ProbeInfo::from_raw`) and the result handling (`probe_outcome`) are plain functions, so they're unit tested.
- Every `unsafe` block in the probe section has a `// SAFETY:` comment.
- **Callers:** `ex13_instances` logs and carries on without a probe if `create_probe` fails (the giants then stand at the aircraft's height); the test bench's `probe_hits_terrain_below_aircraft` uses `check_ok!(create_probe(…))` and the new error.
- Unit tests: `probe_enums_round_trip`, `probe_hit_copies_every_field`, `probe_misses_and_failures_are_errors`.
- No new lint overrides.

Chunk 2:

- **`ObjectDrawInfo`, `ObjectDrawInfoDouble`:** `struct_size` and `recalc_size` removed (breaking); `Default` is derived (the origin, unrotated). Docs name the SDK structs and say the instance API uses them. The instance wrapper already sets the SDK struct sizes itself, so nothing else changes.
- **Magnetic variation:** `// SAFETY:` comments; docs rewritten (the typos are gone). Every `unsafe` block in the file now has a `// SAFETY:` comment (16 of 16).
- **Module docs** rewritten: what the module has, probe reuse and cost, objects and the instance API.
- The test bench's `#[allow(clippy::as_conversions, clippy::cast_possible_truncation)]` in `probe_hits_terrain_below_aircraft` is now an `#[expect]` with a reason. (Not a new override: the same one, tightened.)
- `PROGRESS.md`: the probe rows name the new types.

## In-sim checklist

Run once, after chunk 2. **Passed 2026-11-27.**

1. **Intended behaviour:** every test passes; probing works through the new API; `ex13`'s giants still stand on the ground.
2. **Setup:**
   ```sh
   python3 scripts/install_plugin.py ex0_testbench
   python3 scripts/install_plugin.py ex14_shared_data
   python3 scripts/install_plugin.py ex13_instances
   ```
   Start a flight on a runway (any airport).
3. **Steps** (expected result after each):
   1. Plugins → XPLM Oxide Test Bench → **Run all tests**. Expected: 0 failed and 0 panics; the `scenery` tests pass.
   2. Look at the giants `ex13` places near the aircraft (external view). Expected: they stand on the ground, not floating or sunk; no `no terrain probe` line in `Log.txt`.
   3. Plugins → Instances Example → **Place giants here** after taxiing somewhere else (or on sloping ground). Expected: they stand on the ground there too.
4. **If a step fails, capture:** `Log.txt` (search for `[testbench]` and `ex13_instances`), the test bench's `results.json`, and a screenshot.

## Chunks

1. Enums, probe creation, the error type, `ProbeInfo`, unit tests.
2. `ObjectDrawInfo*`, the tidy, callers, `PROGRESS.md`, test bench, in-sim checklist.

## Decisions

Answered 2026-11-27:

1. **Probe API:** keep the functions. `create_probe(ProbeType) -> Result<ProbeRef, …>` (breaking in the return type only); `probe_terrain(&probe, x, y, z)` as now.
2. **Probe error:** a new `ProbeError { Missed, Failed }` for `probe_terrain`'s `Err` (breaking). `ProbeResult` stays for the raw values.
3. **Structs:** remove `ProbeInfo::size`, `ObjectDrawInfo::struct_size`, `ObjectDrawInfoDouble::struct_size`, the three `recalc_size` methods and `ProbeInfo::new` (breaking). Field names stay.
