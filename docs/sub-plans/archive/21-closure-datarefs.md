# Datarefs backed by closures (custom accessors)

From the task list in [TODO.md](../../TODO.md) ("Datarefs backed by closures").

**Status: decisions made 2026-12-04 (see [Decisions](#decisions-2026-12-04)); done.** Approved 2026-12-04; chunks 1–4 built; in-sim checklist passed 2026-12-04.

## Why

A plugin can publish a dataref today only as a stored value: `DataRefInt::create(name, value)` and the other types box a value, and X-Plane reads and writes that box. That can't:

- **compute a value when it's read,** e.g. one built from plugin state or from other datarefs;
- **react to a write or check it,** e.g. clamp a setting, refuse a bad value, start something when a switch is flipped;
- **be read-only:** today every created dataref is writable;
- **have several types,** e.g. a value readable as both int and float, as many of X-Plane's own are.

`XPLMRegisterDataAccessor` allows all four. This plan adds a safe way to publish a dataref whose reads and writes call Rust closures.

## What the SDK has

`XPLMRegisterDataAccessor(name, types, is_writable, 12 accessor functions, read refcon, write refcon)` and `XPLMUnregisterDataAccessor` (`XPLMDataAccess.h`, XPLM 1.x, so no feature gate). For each type, pass a read accessor, plus a write accessor if writable, or NULL. Arrays and byte data get `(buffer, offset, max)` and must cope with a NULL buffer (asking for the length), offsets and short buffers: "you are responsible for avoiding overruns".

The existing value-backed `create` functions already use it, with one fixed set of accessors per type. That part doesn't change.

## Design

### The handle

A new owning handle, **`PublishedDataRef`** (name to be decided; see decision 1). It's created by a builder and unregisters the dataref when dropped:

```rust
let published = PublishedDataRef::builder("myteam/myplugin/fuel_percent")
    .read_float(move || percent(fuel.get(), capacity))         // computed on every read
    .read_int(move || percent_rounded(fuel.get(), capacity))   // and readable as int
    .write_float(move |percent| target.set(percent.clamp(0.0, 100.0)))  // checked write
    .register()?;
```

- **The types come from the closures given.** Each `read_*` adds a type. Writable if any `write_*` is given; there's no write without a read of the same type. No read closures at all is an error.
- **Read-only:** give no write closures. X-Plane then refuses writes (`can_write_dataref` is false).
- **Writes have no return value** (the SDK's accessors return nothing). To refuse a value, the write closure ignores it.
- **Drop** unregisters first, then frees the closures with `utils::free_callback_state`. If the handle is dropped inside one of its own accessors, the closures are leaked with a log line, as for windows and flight loops.
- **The closures live in one `RefCell`**, passed to X-Plane as the refcon. One extern "C" trampoline per accessor type, each in `catch_panic`. A panic returns 0 (or does nothing, for a write).
- **Re-entrancy:** if a closure reads its own dataref through X-Plane, the `RefCell` is already borrowed. The trampoline returns 0 (or the last value; decision 3) and logs once, rather than panicking.
- `name()`, `data_types()` and `is_writable()` on the handle. Main thread only; not `Send`.

### Reaching the plugin struct

Closures are `'static`, so state is captured, as in `ex19` (`Rc<Cell<…>>` and the like). For code that keeps its state in the plugin struct there are `*_plugin_fn` variants, as for `SharedData`, commands and flight loops:

```rust
.read_float_plugin_fn::<MyPlugin>(|plugin| plugin.fuel_percent())
.write_float_plugin_fn::<MyPlugin>(|plugin, value| plugin.set_target(value))
```

They use `with_state`. When it fails (`Busy`: the plugin is reading its own dataref from inside its own callback; `NotLoaded`), a read returns a fallback (decision 3) and logs once per dataref, not every frame.

### Arrays and byte data (decision 4)

X-Plane asks for the length (NULL buffer), then for a slice (`offset`, `max`). The crate handles all of that; the closure only provides the values. The proposal:

- **Read:** `read_float_array(|out: &mut Vec<f32>| …)`. The closure fills a buffer the crate owns and reuses, so there's no allocation per read after the first. The crate then copies `offset..offset+max` into X-Plane's buffer, clamped, never past either end.
- **Write:** `write_float_array(|offset: usize, values: &[f32]| …)`, with the slice X-Plane passed.
- The same for int arrays and byte data (`&[u8]`; bytes are often a string).

The catch: X-Plane asks for the length and the slice in two separate calls, so the closure runs twice per read, and fills the whole array even when one element is wanted. That's fine for small arrays (tens to hundreds of elements). For large ones, a later lower-level option could take `(offset, out: &mut [f32])` directly. Not in this plan unless you want it.

### What doesn't change

`DataRefInt::create` and the other value-backed constructors stay as they are: they're the simple case and need no closures. No breaking changes. (A later tidy could rebuild them on top of this; not in this plan.)

`DataRefTool` and `DataRefEditor` need nothing extra: X-Plane 12 announces new datarefs to plugins (`XPLM_MSG_DATAREFS_ADDED`), and `DataRefTool` picks them up.

## Performance, and closures running outside the flight loop

### When the closures run

**Whenever anyone reads or writes the dataref, not at a time the plugin picks.** X-Plane calls the accessor synchronously, inside the reader's `XPLMGetData*` call. Readers include:
- other plugins' flight loops and draw callbacks;
- X-Plane itself: OBJ animations, cockpit generic instruments and manipulators, instances, and the dataref tools;
- this plugin's own code.

What that means:

- **Order:** a read can come before or after this plugin's flight loop in the same frame. The value is whatever the closure computes at that moment. A closure that returns state the flight loop updates gives last frame's value for readers that run first. That's normal for X-Plane datarefs, but worth stating in the docs.
- **Frequency:** a dataref used by an OBJ animation is read for **every object that uses it, every frame**. Other plugins may read in a loop. 1 to 1000 reads per frame is realistic, and more is possible.
- **Inside other code:** a closure can run while X-Plane is drawing, or inside another plugin's callback. It must not take long, block, or do things that are unsafe mid-draw (e.g. create windows). It can run inside this plugin's own callbacks too (decision 3, the `Busy` case).
- **Writes:** a write closure runs when another plugin writes, at that plugin's moment, possibly several times per frame. Commands and switches often write once per click.
- **Threads:** the SDK says these calls are main-thread only, and the crate's state (the `RefCell`, `with_state`) assumes it. The test bench will check that every accessor call is on the plugin's main thread (it records the thread at start and counts mismatches). If X-Plane ever calls from another thread, the trampoline refuses: it returns 0, does nothing and logs once. The cost is one thread-local compare.

### Estimated cost per call

The crate's overhead per read, from experience with similar FFI trampolines on a modern CPU (Apple Silicon), still to be measured:

| Step | Estimate |
|---|---|
| X-Plane's own dispatch into the accessor (same as for any plugin dataref) | ~20–50 ns |
| `extern "C"` trampoline, `catch_panic` (free unless it panics) | ~1–2 ns |
| Main-thread check (thread-local compare) | ~1–2 ns |
| `RefCell` borrow and a boxed `dyn FnMut` call | ~2–5 ns |
| `*_plugin_fn` only: `with_state` (thread-local, borrow) | +2–5 ns |
| **Crate overhead in total** | **~5–15 ns** |

So **1000 reads a frame cost about 10–15 µs** of overhead: under 0.1% of a 60 fps frame (16.7 ms). The value-backed datarefs we have now cost almost the same (trampoline and pointer read). **The crate's overhead isn't the issue; what the closure does is.**
- A closure that reads three sim datarefs costs ~100–200 ns a call.
- One that allocates, formats a string, logs, or searches for a dataref by name (`find`) costs microseconds. Times 1000 reads a frame, that's milliseconds: noticeable stutter.
- Arrays fill the whole buffer twice per read (see above).

**Guidance for the docs and the example:** do the work in the flight loop and keep the result, then have the read closure return the stored value (a `Cell` copy, nanoseconds). Compute in the closure only when the value is cheap, or when it must be exactly current. Never log or allocate per read.

### Measured, not guessed

The test bench measures it and logs the numbers; there's no hard pass/fail limit, since times vary by machine. It times 100 000 `XPLMGetDataf` reads each of:
- a sim dataref;
- a value-backed dataref;
- a closure dataref;
- a `plugin_fn` closure dataref;
- a float array dataref.

The results go in this plan, and the docs' cost note uses the measured numbers. It also counts accessor calls per frame for a dataref an object animation reads, if that's easy to set up (otherwise `ex20` logs reads per second while `DataRefTool` watches it).

## Example: `ex20_closure_datarefs`

It publishes, under `xplm-oxide/ex20/`:
- `flight_time` (read-only float, computed from a start time kept in the plugin);
- `airspeed_kt` (read-only, int **and** float: the sim's m/s airspeed converted when read);
- `brightness` (writable float, clamped to 0–1 by the write closure, logged when it changes);
- `last_altitudes` (read-only float array, filled by the flight loop, returned by the closure);
- `status` (read-only bytes: a short text).

It logs reads per second for `airspeed_kt` once a second, to show how often a dataref is read when `DataRefTool` (or an OBJ) watches it. You watch it all in `DataRefTool`, and edit `brightness` there.

## Testing

**Unit tests** (pure Rust):
- the builder's checks (no reads; a write without a read of the same type);
- the array slicing (offset past the end, `max` larger than what's left, negative values);
- the type mask from the closures given.

**Test bench group `published_datarefs`** (all synchronous, reading through X-Plane with `DataRefFloat::find` and the others):
- a read reaches the closure, and each new read sees a new value;
- a write reaches the write closure;
- a read-only dataref refuses writes (`can_write_dataref` false, `set` returns `NotWritable`);
- an int-and-float dataref is readable as both, and its type mask has both;
- arrays: length (NULL buffer), an offset read, an over-long read clamped, an offset write;
- byte data round trip;
- drop unregisters: the closure isn't called again, and the dataref reads 0, "orphaned" per the SDK;
- a panicking read closure returns 0 and is logged once;
- a closure that reads its own dataref doesn't panic (re-entrancy);
- `read_float_plugin_fn` reaches the plugin struct, and gets the fallback with a log when read from inside `with_state` (`Busy`);
- every accessor call was on the main thread;
- the timing test above.

An in-sim checklist for `ex20`, at the end of the plan.

## Chunks

1. **Scalar types:** the builder, `PublishedDataRef`, the int, float and double trampolines, read-only and multi-type, the `*_plugin_fn` variants, the main-thread check, unit tests, docs (including the cost note), `PROGRESS.md`.
2. **Arrays and byte data:** the reused buffer, slicing, trampolines, unit tests.
3. **Test bench group,** including the timing test.
4. **`ex20_closure_datarefs`,** README row, in-sim checklist.

No new dependencies. Nothing behind a feature (XPLM 1.x).

## As built

Chunk 1 (int, float and double):

- **Module:** `src/wrappers/xplmwrap_data_access/published.rs`, a child of `xplmwrap_data_access` (still one module per header; the parent file is 2400 lines already). `PublishedDataRef`, `PublishedDataRefBuilder` and `PublishError` are re-exported with the rest of the module.
- **Builder:** `PublishedDataRef::builder(name)`, then `read_int` / `write_int`, `read_float` / `write_float`, `read_double` / `write_double`, and the `*_plugin_fn::<T>` form of each (a `fn(&mut T) -> V` / `fn(&mut T, V)`), then `register()`. A second closure for the same type replaces the first.
- **`PublishError`** (new, rather than new variants on `DataRefCreateError`, which isn't `#[non_exhaustive]`): `NameContainsNul`, `NoReadClosure`, `WriteWithoutRead(type)`, `RegisterFailed`. The closure checks run before anything is sent to X-Plane.
- **`PublishedDataRef`:** `name()`, `data_types()`, `is_writable()`. `Drop` unregisters, then frees the closures, or leaks them with a log line if dropped inside one of them.
- **Trampolines:** one generic `read_trampoline::<V>` / `write_trampoline::<V>` for `i32`, `f32` and `f64`, each in `catch_panic`. The refcon is a `Shared` holding the closures (in a `RefCell`), the last value of each type (atomics; floats as bits), the registering thread, and the log-once flags.
- **Fallback (decision 3):** a re-entrant call, an unreachable plugin struct (`Busy`, `NotLoaded`) or a panic gives the reader the last value (0 before the first read) and drops a write. The first fallback is logged once per dataref (a panic is logged by `catch_panic` every time, as for every callback).
- **Main-thread check:** a call on a thread other than the registering one is refused (last value; nothing else touched but atomics) and logged once, by the next call on the main thread (logging isn't safe off it).
- **Helper:** `utils::free_unless_in_use`, a generalised `free_callback_state` (which now calls it) for state that isn't one `RefCell`; added to the helper table in `AGENTS.md`.
- **Docs:** `PublishedDataRef`'s doc comment says when the closures run, the cost guidance, and the fallbacks, with an example.
- **Unit tests (11):** the builder's checks; a read runs its closure and keeps the last value; re-entrant and `Busy` reads fall back; a write reaches its closure; the last values round-trip exactly; the owner thread.
- **`PROGRESS.md`:** the accessor rows name `PublishedDataRef`.

Chunk 2 (int arrays, float arrays, byte data):

- **Builder:** `read_int_array` / `write_int_array`, `read_float_array` / `write_float_array`, `read_byte_array` / `write_byte_array`, and the `*_plugin_fn::<T>` form of each. A read closure fills a `&mut Vec<V>` (given empty); a write closure gets `(offset, &[V])`.
- **Buffers (decision 4):** one per array type in `Shared`, kept between reads (no allocation once grown). The trampoline answers X-Plane's length request (NULL buffer) and its `(offset, max)` request from the buffer, clamped with the existing `array_window`. The closure runs on every request, so usually twice per read.
- **Fallback:** an array read whose closure can't run answers from what the last read filled in (a `*_plugin_fn` closure clears the buffer only once the plugin is reached). A re-entrant read of the same array type gets 0 elements, as does any call off the main thread (the buffers aren't atomics). Negative offsets and counts are ignored.
- **Byte data:** `read_bytes_trampoline` / `write_bytes_trampoline` pass X-Plane's `void *` on to the `u8` array trampolines. The docs note that text should end with a NUL for readers.
- **Unit tests (9 more, 20 in all):** the length request, an offset read, a read clamped at the end, past the end and negative, the buffer cleared between reads, an offset write (and a negative one ignored), byte data through `void *`, a `Busy` read keeping the last array, and the array types' checks.
- **`PROGRESS.md`:** all the accessor rows, `XPLMRegisterDataAccessor` and `XPLMUnregisterDataAccessor` are ✅.

Chunk 3 (test bench group `published_datarefs`, `examples/ex0_testbench/tests/published_datarefs.rs`; 14 tests, all synchronous):

- `read_reaches_the_closure`, `write_reaches_the_closure` (a clamping write), `read_only_refuses_writes`, `int_and_float_reads_as_both`, `float_array_reads_and_writes`, `byte_array_round_trips`, `dropped_dataref_stops_calling`, `panicking_read_is_caught`, `closure_reading_its_own_dataref_gets_its_last_value`, `closures_run_on_the_main_thread`, `plugin_fn_read_reaches_the_plugin`, `plugin_fn_read_while_busy_gets_the_last_value`, `plugin_fn_write_reaches_the_plugin`, `read_timing_is_logged`.
- The `*_plugin_fn` tests use a new `published_value` field in the test bench's `StateProbe`.
- **Main thread:** the test checks a closure runs on the test's (main) thread. A call X-Plane makes from another thread is refused before any closure runs, so it can't be counted from a test; it would show as the "called it from another thread" log line, which the in-sim checklist looks for (with `DataRefTool` reading `ex20`'s datarefs).
- **Timing:** `read_timing_is_logged` times 100 000 reads of each kind and logs ns per read; no pass limit. The test bench's default install is a debug build (`opt-level = 1`), so the checklist asks for a `--release` run too.
- `docs/testbench.md` has the `published_datarefs` row.

Chunk 4 (`examples/ex20_closure_datarefs.rs`):

- Publishes five datarefs under `xplm_oxide/ex20/`: `flight_time` (float, read-only, computed from the sim clock), `airspeed_kt` (int **and** float, read-only, true airspeed converted on each read; the float read counts reads), `brightness` (float, writable, in the plugin struct via `read_float_plugin_fn` / `write_float_plugin_fn`, clamped to 0–1 and logged on change), `last_altitudes_ft` (float array, read-only, the last 10 altitudes) and `status` (bytes, read-only, "climbing" / "descending" / "level" plus a NUL).
- A closure flight loop (once a second) stores the altitude history and status in an `Rc<Readings>` the closures share, and every 10 s logs how many times `airspeed_kt` was read.
- No feature needed (`Cargo.toml` entry without `required-features`); README row.
- Lint overrides: `#[expect(as_conversions, cast_possible_truncation)]` on two small helpers, `rounded` (f32 → nearest i32, for the int read) and `to_f32` (the f64 altitude into the float array), as in `ex17`.

## In-sim checklist

1. **Intended behaviour:** published datarefs read and write through X-Plane as the test bench and `ex20` expect; the closures only ever run on the main thread; the costs are as estimated (a few to a few tens of ns of crate overhead per read).
2. **Setup:** `DataRefTool` installed. Install both plugins:
   ```sh
   python3 scripts/install_plugin.py ex0_testbench
   python3 scripts/install_plugin.py ex20_closure_datarefs
   ```
   Start a flight in any aircraft (in the air is best, for the climb and descent steps).
3. **Steps** (`Log.txt` lines start `[testbench]` or `ex20:`):
   1. Test bench → **Run all tests**. Expected: 0 failed, including the 14 `published_datarefs` tests. In `Log.txt`: one `panic in published dataref read`; two `published dataref ... (logged once)` lines (`reads_itself`: "used from inside one of its own closures"; `plugin_busy`: "the plugin couldn't be reached"); five `published_datarefs timing:` lines. **Copy the timing lines** into the report.
   2. Reinstall the test bench as a release build (`python3 scripts/install_plugin.py ex0_testbench --release`), reload plugins (or restart X-Plane), and **Run all tests** again. Expected: 0 failed. **Copy the five timing lines** again: these are the numbers the docs will quote.
   3. `ex20` on load. Expected: `ex20: published 5 datarefs under xplm_oxide/ex20`.
   4. In `DataRefTool`, search `xplm_oxide/ex20`. Expected: the five datarefs. `flight_time` counts up in seconds. `airspeed_kt` matches the true airspeed in knots (near 0 on the ground), and `DataRefTool` shows it as int and float.
   5. Edit `brightness` to `0.3`. Expected: it shows `0.3`, and `ex20: brightness 0.5 -> 0.3`. Edit it to `5`. Expected: it shows `1`, and a log line saying `(written: 5)`. Try to edit `flight_time`. Expected: `DataRefTool` doesn't allow it (read-only).
   6. Watch `last_altitudes_ft` and `status`. Expected: 10 values, the newest last, changing once a second; `status` says `climbing`, `descending` or `level`, matching the aircraft.
   7. Wait for the `ex20: airspeed_kt read N times in the last 10 s` lines, with `airspeed_kt` visible in `DataRefTool`, then with `DataRefTool` closed. Note both counts (how often a watched dataref is read).
   8. Search `Log.txt` for `from another thread`. Expected: no match (X-Plane and `DataRefTool` called the closures on the main thread only). Also expected: no `ex20` `logged once` lines.
   9. Disable and re-enable `ex20` in **Plugin Admin**, then **Reload plugins** from the test bench. Expected: no crash; afterwards the datarefs work again (`flight_time` restarts from 0 after the reload).
4. **If a step fails, capture:** `Log.txt` (search `ex20:`, `[testbench]`, `[xplm-oxide]`), the test bench's `results.json`, and a screenshot of `DataRefTool`.

## In-sim run (2026-12-04)

Everything passed: the test bench (180 tests, 0 failed, twice) and every `ex20` step.

- **Log lines as expected:** one `panic in published dataref read`; one `reads_itself` "used from inside one of its own closures" line and one `plugin_busy` "the plugin couldn't be reached (… re-entrant call)" line, each logged once; no `from another thread` line anywhere (the test bench, `ex20` and `DataRefTool` reading it); no `ex20` fallback lines.
- **Timing** (ns per read, the same in both runs to within 1 ns; Apple Silicon Mac, X-Plane 12.4.4):

  | Dataref | ns per read |
  |---|---|
  | sim dataref | 12 |
  | value-backed dataref | 15 |
  | closure dataref | 19 |
  | `plugin_fn` closure dataref | 20–21 |
  | closure float array, 8 values (`get` asks for the length, then the values, and allocates) | 62 |

  So X-Plane's own dispatch is cheaper than estimated (12 ns all in, against 20–50 ns), and the closure adds 4–6 ns over a value-backed dataref (`plugin_fn` 1–2 ns more), inside the 5–15 ns estimate. 1000 closure reads a frame cost about 19 µs, 0.1% of a 60 fps frame. The two runs gave the same numbers, so whether the second was the `--release` build or not, the debug build's `opt-level = 1` makes no visible difference here: X-Plane's side and the call boundary dominate.
- **How often a watched dataref is read:** `airspeed_kt` was read 0 times per 10 s with nothing watching it, and about 570–590 per 10 s with `DataRefTool` showing it: about once a frame. Readers like `DataRefTool` poll once a frame; object animations would read once per object per frame.
- **`brightness`:** 0.3 kept; 5 clamped to 1; -20 clamped to 0; each change logged. `flight_time` couldn't be edited.
- **Disable / enable and Reload plugins:** no crash; the datarefs worked again afterwards.
- The doc comment on `PublishedDataRef` now quotes the measured numbers.

## Decisions (2026-12-04)

1. **API shape:** a builder returning a new `PublishedDataRef` (one handle, several types possible).
2. **`*_plugin_fn` variants:** included.
3. **When a read closure can't run** (re-entrant, `Busy`, wrong thread): the reader gets the **last value** the closure returned (0 before the first), logged once per dataref.
4. **Arrays and byte data:** the closure fills a crate-owned, reused buffer; no lower-level slice form for now.
5. **Example:** a new `ex20_closure_datarefs`.
