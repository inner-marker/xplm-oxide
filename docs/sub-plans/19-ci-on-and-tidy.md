# CI back on; tidy `xplmwrap_data_access` and `xplmwrap_graphics`

From the task list in [TODO.md](../TODO.md) ("Turn CI back on", "Tidy `xplmwrap_data_access`", "Tidy `xplmwrap_graphics`"). Widgets come after this, with their own plan.

**Status: approved 2026-11-30 (see [Decisions](#decisions-2026-11-30)). Part A (chunk 1) done, waiting for its first run. Part B (chunks 2–4) done. Waiting for CI's first run and a test bench run.**

## Part A: CI

### Where it stands

- CI was switched off on the old repository (`gh workflow disable "Rust"`) when it ran out of artifact storage. That setting belonged to that repository; the public one starts with it on.
- It ran nine machines on every push to `dev` or `master` and every PR (a merge ran it twice): checks on three platforms, five SDK-level clippy runs, packaging, `cargo deny`, and release builds of every example on three platforms.

### Decision (2026-11-30): much less, just basic checks

- **Triggers:** PRs into `master` only, plus the manual "Run workflow" button; `v*` tags for releases.
- **Platforms:** Linux only.
- **Checks:** `cargo fmt --all --check`; clippy with all features and with none (`-D warnings`); tests with all features; `cargo deny` (kept: fast, no compiling).
- **Plugin bundles:** only from the button or a `v*` tag; per-platform artifacts kept 1 day, the merged zip 7 days.

### Steps

1. **Me:** rewrite `.github/workflows/rust.yml` as above; update [02-ci.md](02-ci.md). **Done.**
2. **You:** open the PR into `master` that carries this, and check its run is green (or paste the failing job's last lines).
3. **You, once green:** make `Check` and `cargo deny` required checks in the `master` ruleset (Settings → Rules → Rulesets → `master` → Require status checks to pass).
4. **Optional, you:** press **Run workflow** once, to check the bundle jobs still work with the new action versions.

## Part B: tidy-up

Code quality and our own rules (`AGENTS.md`), with no new features. Nothing here changes what X-Plane sees, except where noted.

### `xplmwrap_data_access` (2 273 lines)

1. **`// SAFETY:` comments** on the 65 `unsafe` blocks that don't have one (8 of 73 do). If writing one shows a block is *not* safe, it's fixed and listed in the as-built notes (with a test where one is possible), not just commented.
2. **`DataRef::create(name, DataRefType::Unknown)`** returns `Ok(DataRef::Unknown)` and creates nothing. It becomes an error: a new `DataRefCreateError` variant, checked before X-Plane is called. Unit test: `creating_an_unknown_type_dataref_is_refused`.
3. **`DataRefInfo::as_xplm_raw`** leaks its name (`CString::into_raw`, never freed), takes `&mut self` for no reason, and nothing calls it. **Remove it** (breaking; see the open questions).
4. **Dead public items:** `RegisteredIntDataRef` (an alias of `DataRefInt`) and `DataRefReference` (no way to create one). **Remove them** (breaking).
5. **The commented-out `get_dataref_info`** (a dead copy; the private one in use stays): delete.
6. The two `#[allow(clippy::as_conversions, …)]`: fix the conversion if a helper fits, otherwise `#[expect]` with a reason and a comment.
7. `PROGRESS.md` and the module docs: match.

### `xplmwrap_graphics` (284 lines)

1. **`// SAFETY:` comments** on all 7 `unsafe` blocks.
2. **Module docs:** the `(TODO)` list names functions we decided not to wrap (raw OpenGL: `XPLMSetGraphicsState`, `XPLMBindTexture2d`, `XPLMGenerateTextureNumbers`, `XPLMGetTexture`). Say they're left out and why, as `PROGRESS.md` does. The `TODO: find out from where are the coordinates measured` on `draw_translucent_box` gets an answer from the header, or says plainly it's unknown.
3. **`draw_string` and `measure_string` take `&str`,** not `String` (breaking: callers add `&`). Nothing in the repository calls them; the test bench and examples use Panel Graphics' `Font`.
4. **`FontID`:** `raw_enum!` (as the other SDK enums), so it's `Copy`, `Debug`, `PartialEq`, and has `ALL`, `as_raw`, `from_raw` (breaking only if the variant names change; they won't). Unit test: the round trip, as the other enums have.
5. **`ColorRGB` and `ColorError`:** derive `Debug`, `Clone`, `Copy`, `PartialEq` (and `Display` + `Error` for `ColorError`, if it lacks them).
6. **`draw_number`'s `#[allow(clippy::too_many_arguments)]`:** the arguments follow `XPLMDrawNumber`'s. **Decided:** keep them; `#[expect]` with a reason and a comment.

### Chunks

1. CI (part A).
2. `data_access` SAFETY comments only (no behaviour change; easy to review on its own).
3. `data_access` fixes (items 2–7).
4. `graphics` (all items); `PROGRESS.md`, `TODO.md`.

Each chunk: the full checks from `AGENTS.md`.

### Testing

- Unit tests for the new error and `FontID`'s round trip.
- **No in-sim checklist:** the SAFETY comments change nothing, the removed items have no callers, and the graphics functions that change aren't used by any example or test. A plain test bench run at the end, to be sure nothing regressed.

## As built

Chunk 2 (`xplmwrap_data_access` SAFETY comments; no code changes):

- A block after the imports names the two invariants the comments rely on: **HANDLE** (a wrapper's handle is non-null, from `XPLMFindDataRef` or `XPLMRegisterDataAccessor`, never destroyed during a run, and the wrappers aren't `Send`) and **OWNED VALUE** (a created dataref's boxed value is the accessors' refcon, freed only in `Drop`, after unregistering).
- 64 new `// SAFETY:` comments; 72 of the 73 `unsafe` blocks now have one (the 73rd is in the commented-out `get_dataref_info`, deleted in chunk 3). The private `unsafe fn get_dataref_info` has a `# Safety` section.
- The header doesn't say whether `XPLMRegisterDataAccessor` copies the name, so the comments claim only that `c_name` is valid for the call.
- **Found while writing them (for chunk 3):**
  - **`DataRefInfo::from_xplm_raw` is unsound:** a safe `pub fn` that reads `raw.name` with `CStr::from_ptr`, so a caller can pass any pointer. Its SAFETY comment says so.
  - **The accessor callbacks** (`read_int_accessor` and the rest) aren't wrapped in `catch_panic`, as `AGENTS.md` requires. Nothing in them can panic today.
  - **`AGENTS.md`** names `src/main_thread.rs`, which doesn't exist.

Chunk 3 (`xplmwrap_data_access` fixes):

- **`DataRef::create(name, DataRefType::Unknown)`** returns the new `DataRefCreateError::UnknownType`, before X-Plane is called. Unit test: `creating_an_unknown_type_dataref_is_refused`.
- **Removed** (breaking): `DataRefInfo::as_xplm_raw` (leaked its name), `RegisteredIntDataRef`, `DataRefReference`, and the commented-out `get_dataref_info` (so every `unsafe` block, 72 now, has a SAFETY comment).
- **`DataRefInfo::from_xplm_raw` is `pub(crate)`** (breaking): only `DataRef::info` calls it, with the struct X-Plane filled in.
- **The 12 accessor callbacks run inside `catch_panic`**, with 0 (reads) or nothing (writes) as the fallback.
- **The two `#[allow(clippy::as_conversions, …)]`** (`DataRef::as_float`'s f64 → f32, `DataRefInt::as_float`'s i32 → f32) are `#[expect]`s with reasons; std has no lossy float conversion without `as`.
- `AGENTS.md` no longer names `src/main_thread.rs`. `PROGRESS.md` names the wrappers for `XPLMDataRefInfo_t` and `XPLMGetDataRefInfo`.
- **Lint overrides:** the two `#[allow]`s became `#[expect]`s; none new.

Chunk 4 (`xplmwrap_graphics`):

- **SAFETY comments** on all 7 `unsafe` blocks.
- **Module docs** list what's wrapped and what's left out on purpose (raw OpenGL; the deprecated texture ID and fonts), instead of `(TODO)`s. `draw_translucent_box` says the header doesn't say where its coordinates are measured from.
- **`draw_string` and `measure_string` take `&str`** (breaking).
- **`FontID` is a `raw_enum!`** (`Copy`, `Debug`, `PartialEq`, `Hash`, `ALL`, `from_raw`); same variants, so `as_raw` callers are unaffected.
- **`ColorError`** derives `Debug`, `Clone`, `Copy`, `PartialEq`, `Eq`, and implements `Display` and `Error`. `ColorRGB` already derived what it needs.
- **`draw_number`:** `#[expect(clippy::too_many_arguments)]` with a reason, replacing the `#[allow]`.
- **Bug fixed, found while writing the SAFETY comments:** `measure_string` passed X-Plane the original text's byte length, but text containing a NUL became an *empty* C string (`unwrap_or_default`), so X-Plane read past the end of the buffer. Text is now cut at its first NUL (`text_to_c`), for drawing too, and the length passed is the C string's. Unit test: `text_with_a_nul_is_measured_only_to_the_nul`. (There was no pure function to test before the fix, so the test was written with it.)
- The colour passed to `XPLMDrawString` / `XPLMDrawNumber` is now a local `[f32; 3]` rather than a temporary `Vec`.
- Unit tests (4): `font_ids_round_trip`, `text_with_a_nul_is_measured_only_to_the_nul`, `text_without_a_nul_is_passed_whole`, `colour_out_of_range_is_refused`.
- **Lint overrides:** `draw_number`'s `#[allow]` became an `#[expect]`; none new.

### Still to do before the plan is done

- **CI's first run** (part A, step 2), on the next PR into `master`.
- **A plain test bench run** (Run all tests), to check nothing regressed. Nothing in the repository calls the changed graphics functions, so there's nothing new to check by hand.

## Decisions (2026-11-30)

- **CI:** much less, just basic checks (part A).
- **Breaking changes in part B, all approved:** removing `DataRefInfo::as_xplm_raw`, `RegisteredIntDataRef` and `DataRefReference`; `&str` in `draw_string` / `measure_string`; a new `DataRefCreateError` variant.
- **`draw_number`:** keep its arguments, with `#[expect]`.
- **Retention:** the merged plugins zip 7 days, the per-platform bundles 1 day.
- **Found in chunk 2, for chunk 3:** `DataRefInfo::from_xplm_raw` becomes `pub(crate)` (it's unsound as a safe `pub fn`; breaking); the accessor callbacks get `catch_panic`; `AGENTS.md` stops naming `src/main_thread.rs`.
