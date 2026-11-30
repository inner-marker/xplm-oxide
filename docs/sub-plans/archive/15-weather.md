# `xplmwrap_weather`: reading and setting the weather

From the task list in [TODO.md](../../TODO.md) ("Do `xplmwrap_weather` API").

**Status: done.** Approved 2026-11-27 (see [Decisions](#decisions)); in-sim checklist passed 2026-11-28 (every step, all tests).

## What `XPLMWeather.h` has

Nothing is wrapped yet. A new module, `src/wrappers/xplmwrap_weather.rs`, re-exported at the crate root and in `prelude`. The header calls everything that *sets* weather **experimental, for evaluation**; the docs will say so.

| SDK | Level | What |
| --- | --- | --- |
| `XPLMGetMETARForAirport`, `XPLMFixedString150_t` | 4.0 | The last downloaded METAR for an airport (empty unless real weather is on). Not the current weather. |
| `XPLMGetWeatherAtLocation` | 4.0 | The simulated weather at a point; also says whether an airport METAR was near ("detailed"). Only works within the surrounding region. |
| `XPLMWeatherInfo_t`, `…Winds_t`, `…Clouds_t`, layer counts | 4.0 (V1) | Temperature, dewpoint, pressure, visibility, precipitation, thermals, waves; 13 wind layers, 3 cloud layers |
| `XPLMWeatherInfo_t` V2 fields | 4.2 | 13 temperature and dewpoint layers, troposphere, report age, radius, vertical limit |
| `XPLMWeatherInfo_t.snow_coverage_pct`, `XPLM_TEMP_UNDEFINED_LAYER` | 4.4 | Snow coverage; "no temperature" marker (−274) |
| `XPLMBeginWeatherUpdate`, `XPLMEndWeatherUpdate` | 4.2 | Batch several sets; incremental or replace; now or at the next recalculation |
| `XPLMSetWeatherAtLocation`, `XPLMEraseWeatherAtLocation` | 4.2 | Add (or remove) a weather report at a point; erasing needs the exact same coordinates |
| `XPLMSetWeatherAtAirport`, `XPLMEraseWeatherAtAirport` | 4.2 | Replace an airport's weather (overrides downloaded METARs), or remove ours |
| `XPLM_WIND_UNDEFINED_LAYER`, `XPLM_DEFAULT_WXR_RADIUS_NM` (30), `XPLM_DEFAULT_WXR_LIMIT_MSL_FT` (10 000) | 4.2 | Markers and defaults |

## Rules from the header

- **Every call** (reading too) "should be called only during the pre-flight loop callback" (a before-flight-model flight loop), and not every frame. The wrapper can't check this; the docs say it prominently, and the test bench and example follow it.
- `Begin` and `End` must be in the **same callback**. If `End` isn't called before the callback returns, the batch is discarded.
- **Reads return the simulation's output**, not what you set: never expect to read back the numbers you wrote.
- **Setting** ignores some fields (`wind_dir_alt`, `wind_spd_alt`, `turbulence_alt`, `wave_speed`, `wave_length`, `precip_rate_alt`) and has special values: a negative wind speed or `XPLM_WIND_UNDEFINED_LAYER` for "no layer", a temperature at or below −273.15 (`XPLM_TEMP_UNDEFINED_LAYER`) for "no value", `pressure_alt` 0 to use `pressure_sl`, `troposphere_alt` ≤ 0 to derive it.
- **Struct versions:** `structSize` says which fields the caller knows: V1 (4.0) ends at the cloud layers; V2 (4.2) adds the temperature layers to `max_altitude_msl_ft`; 4.4 adds `snow_coverage_pct`. The bindings always have every field (they're generated with 4.4).

## Design

**Types** (plain numbers with the unit in the name, as the header and the rest of the crate do; question 1):

```rust
pub struct WeatherInfo {                       // XPLMWeatherInfo_t, as Rust
    pub temperature_c: f32, pub dewpoint_c: f32,
    pub pressure_pa: f32,                       // at the altitude (QNH when setting; 0 = use pressure_sea_level_pa)
    pub precipitation_rate: f32, pub wind_direction_true: f32, pub wind_speed_m_per_s: f32,
    pub turbulence: f32,                        // read-only (ignored when setting); documented as such
    pub wave_height_m: f32, pub wave_length_m: f32, pub wave_direction_true: i32, pub wave_speed_m_per_s: f32,
    pub visibility_m: f32, pub precipitation_ratio: f32, pub thermal_climb_m_per_s: f32,
    pub pressure_sea_level_pa: f32,
    pub wind_layers: [Option<WindLayer>; 13],   // None = undefined (negative speed / −1)
    pub cloud_layers: [CloudLayer; 3],
    // V2, feature xplm420:
    pub temperature_layers_c: [Option<f32>; 13], pub dewpoint_layers_c: [Option<f32>; 13],  // None = undefined
    pub troposphere_altitude_m: Option<f32>, pub troposphere_temperature_c: f32,
    pub age_s: f32, pub radius_nm: f32, pub max_altitude_msl_ft: f32,
    // feature xplm440:
    pub snow_coverage: f32,                     // ratio 0–1 (the header says "percent (0-1)")
}
pub struct WindLayer { pub altitude_msl_m, pub speed_m_per_s, pub direction_true, pub gust_speed_m_per_s, pub shear_degrees, pub turbulence }
pub struct CloudLayer { pub cloud_type: f32 /* "float enum"; the header doesn't list values */, pub coverage, pub top_msl_m, pub base_msl_m }
```

- `WeatherInfo::default()` is "nothing set": every layer `None`, temperatures undefined, troposphere derived, radius and limit at the SDK defaults (30 nm, 10 000 ft). So a plugin setting weather only fills in what it means.
- The "undefined" markers become `Option`s both ways, so no magic numbers in user code.
- **Struct size** (question 2): the wrapper sets `structSize` itself.

**Functions:**

```rust
pub fn metar_for_airport(airport_id: &str) -> Result<Option<String>, WeatherError>;  // None: no METAR (not real weather)
pub struct WeatherAtLocation { pub info: WeatherInfo, pub detailed: bool }
pub fn weather_at_location(latitude: f64, longitude: f64, altitude_m: f64) -> WeatherAtLocation;

// xplm420: setting, in a batch (question 3)
pub fn update_weather(mode: WeatherUpdateMode, f: impl FnOnce(&mut WeatherBatch)) ;
impl WeatherBatch {
    pub fn set_at_location(&mut self, latitude: f64, longitude: f64, ground_altitude_msl_m: f64, info: &WeatherInfo);
    pub fn erase_at_location(&mut self, latitude: f64, longitude: f64);
    pub fn set_at_airport(&mut self, airport_id: &str, info: &WeatherInfo) -> Result<(), WeatherError>;
    pub fn erase_at_airport(&mut self, airport_id: &str) -> Result<(), WeatherError>;
}
pub struct WeatherUpdateMode { pub incremental: bool, pub immediately: bool }
```

- `update_weather` calls `Begin`, runs the closure, then always calls `End`, even if the closure panics (a drop guard inside), so the "same callback" rule holds by construction.
- `WeatherError`: a NUL in an airport ID.

## Tests

- **Unit:** `WeatherInfo` ↔ `XPLMWeatherInfo_t` both ways (undefined markers ↔ `None`, defaults, the fields ignored when setting); struct size per level; METAR buffer reading; `update_weather` calls `End` after a panicking closure (with the X-Plane calls behind a seam so the test doesn't call XPLM).
- **Test bench** (`tests/weather.rs`; every read and write from its own before-flight-model flight loop, as in plan 14): weather at the aircraft is plausible (pressure 50–110 kPa, visibility > 0, temperature −90–60 °C); METAR for the nearest airport is `Some` in real-weather mode and `None` otherwise (the test logs which); question 4 for setting.
- **By hand:** question 4.

## As built

Chunk 1 (`src/wrappers/xplmwrap_weather.rs`, new; in `wrappers/mod.rs` and so the prelude):

- **Module docs:** where to call (a before-flight-model flight loop, not every frame), reads aren't echoes, and the unit suffixes.
- **Types:** `WindLayer`, `CloudLayer`, `WeatherInfo` (V2 fields behind `xplm420`, `snow_coverage` behind `xplm440`), `WeatherAtLocation`, `WeatherError`; constants `WIND_LAYERS`, `CLOUD_LAYERS`, and (`xplm420`) `TEMPERATURE_LAYERS`, `DEFAULT_REPORT_RADIUS_NM`, `DEFAULT_REPORT_LIMIT_MSL_FT`.
  - "Not given" is `None` both ways: temperatures (sent as −274; read as none at or below −273.15), wind layers (sent with speed −1; read as none when the speed is negative), `pressure_pa` (sent as 0), `troposphere_altitude_msl_m` (sent as 0).
  - `WeatherInfo::default()` gives nothing, and the SDK's 30 nm radius and 10 000 ft limit.
- **Struct size:** `info_struct_size(enabled, running_xplm)` picks V1 (`offset_of!(…, temp_layers)`), V2 (`offset_of!(…, snow_coverage_pct)`) or the whole struct, the newest both this build's features and the running X-Plane know (`SdkVersion::is_supported_by`, now `pub(crate)`, so X-Plane 12.4.0's misreported version is handled). Worked out once per run (thread-local).
- **Reading:** `metar_for_airport(id) -> Result<Option<String>, WeatherError>` (`None` for an empty METAR); `weather_at_location(lat, lon, alt_m) -> WeatherAtLocation`.
- Every `unsafe` block has a `// SAFETY:` comment.
- Unit tests: `default_info_sends_nothing`, `info_round_trips_through_the_sdk_struct`, `undefined_markers_read_as_none`, `struct_size_is_the_newest_both_sides_know`, `metar_is_read_from_the_buffer`, `nul_in_airport_id_is_refused_before_x_plane_is_called`. All pass with all features, none, and `xplm420` alone.
- `PROGRESS.md`: the reading rows, types and constants ✅.
- No new lint overrides.

Chunk 2 (all behind `xplm420`):

- **`update_weather(mode, |batch| …)`**: `XPLMBeginWeatherUpdate`, the closure, then `XPLMEndWeatherUpdate` from a drop guard, so the batch ends after the closure returns *or* while a panic in it unwinds (the panic then carries on to the callback's `catch_panic`).
- **`WeatherUpdateMode { incremental, immediately }`** (`Default`: replace this plugin's reports, from the next recalculation).
- **`WeatherBatch`**: `set_at_location(lat, lon, ground_altitude_msl_m, &info)`, `erase_at_location(lat, lon)`, `set_at_airport(id, &info)`, `erase_at_airport(id)` (the airport ones return `WeatherError` for a NUL). Each sends the struct size for the running X-Plane. A `no_run` example on `update_weather`.
- **A seam for tests:** a private `WeatherBackend` trait. `XPlaneWeather` makes the SDK calls (with `// SAFETY:` comments); the unit tests use a recorder. The struct goes by `&mut` (the C calls take a `*mut`, and it's 552 bytes).
- Unit tests: `batch_begins_runs_and_ends_in_order` (also: a NUL airport ID never reaches the backend), `batch_ends_even_if_the_closure_panics`.
- `PROGRESS.md`: the batch and set/erase rows ✅ (every XPLMWeather symbol now is).
- No new lint overrides (`clippy.toml` already allows `panic!` in tests).

Chunk 3:

- **Test bench harness:** `OnceBeforeFlightModel<T>` runs a closure once in a before-flight-model flight loop on the next frame and keeps the result for an async test. The planes test (`flight_at_unknown_airport_is_refused`) now uses it too, instead of its own copy.
- **Test bench** (`tests/weather.rs`, group `weather`): `weather_at_aircraft_is_plausible` (pressure 50–110 kPa, temperature −90–60 °C, visibility > 0; logs the numbers), `nearest_metar_matches_weather_source` (`sim/weather/region/weather_source` from `DataRefs.txt`, 1 = real weather: no METAR without real weather; a METAR that's there names the airport; a small airport with none is fine). Read only.
- **`examples/ex16_weather.rs`** (`required-features = ["xplm420"]`; `check_xplane_version.py` reports XPLM 4.2): **Plugins → Weather Example** with one item per action (log weather here; log nearest METAR; fog at nearest airport; erase it; storm here; erase it). The menu handler records the action and schedules a before-flight-model flight loop (`create_plugin_fn`) for the next frame, which does it, as the SDK asks. It remembers where it set weather, so it erases at exactly the same coordinates.
- **Docs:** README examples table and the `xplm420` feature row (also in the crate docs); `docs/testbench.md` row (and "weather not wrapped yet" removed).
- **Lint overrides (new, 2):** `#[expect(clippy::as_conversions, clippy::cast_possible_truncation, reason = …)]` on `to_f32` in the weather tests and in `ex16` (the navaid search and wind layers take `f32`), the same narrowing as `ex9` and `ex15`.

## In-sim checklist

Run once, after chunk 3. **Passed 2026-11-28.** Steps 3 onward change the weather; erase what you set.

1. **Intended behaviour:**
   - Every test passes, including the 2 `weather` tests; they don't change the weather.
   - `ex16` reads plausible weather; fog and the storm visibly change the weather, and erasing gives it back.
2. **Setup:**
   ```sh
   python3 scripts/install_plugin.py ex0_testbench
   python3 scripts/install_plugin.py ex14_shared_data
   python3 scripts/install_plugin.py ex16_weather
   ```
   Start a flight at an airport with a METAR (a big one, e.g. KSEA). Run the test bench **twice**: once with real weather on, once with a preset (Weather settings), so both cases of the METAR test run.
3. **Steps** (expected result after each; `Log.txt` lines start `weather:`):
   1. Test bench → **Run all tests** (real weather on). Expected: 0 failed, 0 panics. `[testbench] weather here: …` and `[testbench] METAR for … (real weather: true): Some("…")` in `Log.txt`.
   2. Switch to a preset weather; run the tests again. Expected: all pass; the METAR line says `real weather: false` and `None`.
   3. Weather Example → **Log weather here**, then **Log nearest METAR**. Expected: plausible numbers; a METAR with real weather on, otherwise `no METAR`.
   4. **Fog at nearest airport**. Expected: `fog set at <id>`; within a few seconds visibility drops (look outside); **Log weather here** shows low visibility.
   5. **Erase nearest airport**. Expected: `erased <id>`; the fog clears (possibly over the next recalculation).
   6. **Storm here**, then **Log weather here**. Expected: rain and wind; the log shows precipitation and a wind layer.
   7. **Erase storm**. Expected: `storm erased at …`; the weather returns.
4. **If a step fails, capture:** `Log.txt` (search for `weather:` and `[testbench]`), the test bench's `results.json`, and a screenshot.

## Chunks

1. Module, types and conversions, reading (`metar_for_airport`, `weather_at_location`); unit tests.
2. Setting (`update_weather`, `WeatherBatch`); unit tests.
3. Test bench tests, the example (question 4), `PROGRESS.md`, `docs/testbench.md`, in-sim checklist.

## Decisions

Answered 2026-11-27:

1. **Units:** plain `f32` / `f64` with the unit in the field name.
2. **Struct size:** the largest version both the build's features and the running X-Plane know (X-Plane's version asked once).
3. **Batches:** a closure, `update_weather(mode, |batch| …)`; `End` always runs, even after a panic.
4. **Testing:** `ex16_weather` with a menu item per action (log the weather here, the nearest METAR, fog at the nearest airport, erase it, a storm here, erase it); test bench tests only read, so they never change the weather.
