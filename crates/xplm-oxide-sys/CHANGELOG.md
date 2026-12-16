# xplm-oxide-sys changelog

## Unreleased

## 0.1.0 - 2026-12-15

The first release under the name `xplm-oxide-sys`. It continues xplm-sys 0.5.1 (below); the version starts again with the new name.

* Updated X-Plane SDK to version 4.4.0-r2, the final 4.4.0 (adds `XPLMPanelGraphics`)
* Updated X-Plane SDK to version 4.3.0
* Removed bindings for the C++ wrapper headers in `SDK/CHeaders/Wrappers` (`xpc_*` modules). They required compiling the SDK's C++ sources and broke bindgen on Linux.
* Export each header and its bindings as a separate module, instead of putting all bindings in a single module. This allows users to only import the modules they need, which can reduce compile times and binary size.
* Added documentation comments to all bindings, generated from the comments in the SDK headers. Accessible via the command `cargo doc`.

---

## xplm-sys (before the fork)

Published as `xplm-sys`. Changes before this point were the work of other contributors.

## 0.5.1 - 2024-11-13

* Updated X-Plane SDK to version 4.1.1

## 0.5.0 - 2024-03-11

* Updated X-Plane SDK to Version 4.0.1
* Re-added build-time dependency on bindgen.

## 0.4.0 - 2020-05-31

* Removed build-time dependency on bindgen. All definitions are now pre-generated.
* Updated to X-Plane SDK 3.0.3
