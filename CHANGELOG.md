# Changelog

Changes to `xplm-oxide` and `xplm-oxide-macro`, which are released together with the same version. `xplm-oxide-sys` has its own [CHANGELOG](crates/xplm-oxide-sys/CHANGELOG.md).

The crates are pre-1.0: a breaking change raises the minor version (0.1 → 0.2), and anything else raises the patch version. How a release is made: [RELEASING.md](RELEASING.md).

## Unreleased

### Added

- **Compressed sounds:** `PcmSound::from_mp3`, `from_ogg` (Ogg Vorbis) and `from_flac`, behind the new `mp3`, `ogg` and `flac` features (off by default). They decode with [symphonia](https://crates.io/crates/symphonia) 0.6, pure Rust under MPL-2.0, and each feature builds only its own decoder. Each function reads one format only, mono or stereo; anything else is `SoundError::BadFormat`. MP3 and Ogg encoder padding is trimmed, so sounds start on time.

## 0.1.0 - 2026-12-15

The first release on crates.io. It wraps the X-Plane 12 plugin SDK, XPLM 4.4.0 (SDK 4.4.0-r2). [PROGRESS.md](PROGRESS.md) lists every SDK symbol and whether it's wrapped.

- **Plugins:** the `#[xplm_plugin(...)]` attribute (from `xplm-oxide-macro`) generates the five entry points X-Plane calls from a struct that implements `Plugin`, and checks the name, signature and description at compile time. Callbacks reach the plugin struct with `with_state`. A panic in a callback is caught at the X-Plane boundary and logged, and doesn't crash X-Plane. Native paths are on by default.
- **SDK levels as Cargo features:** `xplm410`, `xplm420`, `xplm430` and `xplm440` (all on by default) gate everything newer than XPLM 4.0. With them off, a plugin runs on X-Plane 12.04. `Plugin::MINIMUM_SDK` and `require_sdk_version` check the running X-Plane.
- **Wrappers, one module per SDK header:**
  - **Core:** data access, including datarefs backed by closures (`PublishedDataRef`); processing (flight loops); utilities (commands, paths, the Pro licence status); menus; plugin messages; camera; navigation and FMS flight plans.
  - **World:** scenery and objects, instances, planes and flights (typed `Flight` descriptions, XPLM 4.3), weather, sound, and the map.
  - **Windows:** windows, key sniffers and hot keys; Panel Graphics drawing (fonts, texture atlases, textures, retained drawings, map and synthetic vision displays, draw calls); cockpit avionics devices; X-Plane's widgets.
- **`imgui` feature:** Dear ImGui windows (`ImguiWindow`), drawn with Panel Graphics.
- **Logging:** `log!`, `log_xplane!`, `log_plugin!` and `log_to!`, to `Log.txt` and the plugin's own log file.

Deliberately not wrapped: legacy and deprecated calls, OpenGL drawing, and browser (CEF) windows, which are planned. See [PROGRESS.md](PROGRESS.md).
