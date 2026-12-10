//! Build script for `xplm-oxide`.
//!
//! `xplm-sys` links the `XPLM` and `XPWidgets` libraries normally. That is fine inside X-Plane, but any
//! executable built from this crate (unit tests, doc tests, integration tests) cannot start outside
//! the sim, because the OS loader fails to find the X-Plane libraries before `main` runs.
//!
//! The link arguments below make the X-Plane libraries optional at load time, so tests that don't
//! call into XPLM can run with plain `cargo test`. Inside X-Plane the libraries are always present,
//! so plugins behave exactly as before. A test that *does* call an XPLM function outside the sim
//! will crash, which is the intended signal that it belongs in an in-sim test bench instead.
//!
//! Note: `cargo:rustc-link-arg` only applies to this package's own targets, so plugins built by
//! downstream crates are unaffected. The examples, though, are this package's targets, so they're
//! weak-linked (or delay-loaded) too: on an X-Plane older than an example needs, it loads and then
//! crashes on the missing call, instead of failing to load. Cargo has no "every target but the
//! examples" (`rustc-link-arg-tests` only reaches `tests/`, and a strong `-framework` added for
//! examples doesn't undo `-weak_framework`), so this is documented in the README instead
//! (decided in `docs/sub-plans/archive/10-strongly-linked-examples.md`).

use std::env;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");

    let target = env::var("TARGET").unwrap_or_default();

    if target.contains("-apple-") {
        // Mark the frameworks as weak imports (LC_LOAD_WEAK_DYLIB). dyld then launches the
        // executable even when the framework is missing, and leaves its symbols null.
        println!("cargo:rustc-link-arg=-Wl,-weak_framework,XPLM");
        println!("cargo:rustc-link-arg=-Wl,-weak_framework,XPWidgets");
    } else if target.contains("-windows-msvc") {
        // Delay-load the DLLs: they are only loaded on the first call into them, so the
        // executable can start without them. Requires the MSVC delay-load helper library.
        // Library names mirror the selection in crates/xplm-sys/build.rs.
        let (xplm, widgets) = if target.contains("x86_64") {
            ("XPLM_64.dll", "XPWidgets_64.dll")
        } else {
            ("XPLM.dll", "XPWidgets.dll")
        };
        println!("cargo:rustc-link-arg=/DELAYLOAD:{xplm}");
        println!("cargo:rustc-link-arg=/DELAYLOAD:{widgets}");
        println!("cargo:rustc-link-lib=delayimp");
    } else if target.contains("-windows-gnu") {
        // The GNU toolchain has no delay-loading equivalent; tests on this target still need
        // the X-Plane DLLs on PATH.
        println!(
            "cargo:warning=xplm-oxide: delay-loading is not supported on {target}; \
             tests require XPLM DLLs on PATH"
        );
    } else if target.contains("-linux-") {
        // On Linux nothing links against XPLM: X-Plane provides the symbols when it loads the
        // plugin. Shared libraries allow that by default, but executables (test binaries) fail
        // to link with undefined symbols. Leave them unresolved, and bind lazily so the loader
        // only resolves an XPLM function if it is actually called.
        //
        // `-z lazy` alone isn't enough: with rustc's default full RELRO, XPLM calls go through
        // the GOT, which the loader fills at startup, so a test binary still stops before `main`.
        // Build tests with `RUSTFLAGS="-C relro-level=partial"` (as CI does) to make them lazily
        // bound PLT calls. That can't be set from here: link arguments come too late. Plugins
        // keep the default, so X-Plane refuses one that uses a function it lacks at load time.
        println!("cargo:rustc-link-arg=-Wl,--unresolved-symbols=ignore-all");
        println!("cargo:rustc-link-arg=-Wl,-z,lazy");
    }
}
