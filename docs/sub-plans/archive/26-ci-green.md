# Make the CI run pass on all three platforms

From the task list in [TODO.md](../../TODO.md) ("Make the CI run pass"). Plan 25's chunk 5 (removing `scripts/install_plugin.py`) waits for a CI bundle run that passes on all three platforms, and CI has failed on every run since 2026-11-30.

**Status: done** (2026-12-10). Decisions made 2026-12-10 (see [Decisions](#decisions-2026-12-10)). CI run 48628460657 (`dev` at `e201291`) passed every job: Check (Linux tests ran), cargo deny, and the bundles for all three platforms. Plan 25's chunk 5 can go ahead.

## What failed (run 48622940041, 2026-12-10, `dev` at `d37a65e`)

| Job | Result | Cause |
|---|---|---|
| cargo deny | failed | Three advisories on `serde_json 1.0.154`. **Fixed** (see below). |
| Check → Tests | failed | The library's unit-test binary won't start on Linux: `symbol lookup error: undefined symbol: XPLMDebugString`. Failing the same way since 2026-11-30. |
| Bundle (win_x64) | failed | 258 compile errors: the SDK's enum constants are `i32` on Windows, `u32` elsewhere. |
| Bundle (mac_x64), Bundle (lin_x64) | passed | `cargo xtask install --all --release --out-dir dist`, the export check and the version report all ran. |

### Already fixed: `serde_json` and the lockfile

- `cargo update -p serde_json` (run by the user) took `serde_json` to 1.0.157, and `cargo deny check` passes.
- The same update also moved bindgen's `syn` from 3.0.10 to 2.0.119, while `prettyplease` stayed at 0.3.0 (which uses `syn` 3). bindgen accepts both (`syn >=2, <4`, `prettyplease >=0.2.7, <0.4`), but the mix doesn't compile: a clean build fails in bindgen's `lib.rs` (`syn::File: ParseQuote` not satisfied). Builds that already had bindgen compiled didn't notice. `cargo update -p prettyplease --precise 0.2.37` put both on `syn` 2 again; a clean build works.
- **If a future `cargo update` breaks bindgen the same way,** the fix is the same command. CI builds from clean, so it would catch it.

## 1. Linux: the unit-test binary won't start

**Cause (checked on the Mac by compiling the library for `x86_64-unknown-linux-gnu` and reading the relocations):**

- `build.rs` already links Linux test binaries with `--unresolved-symbols=ignore-all` and `-z lazy`, meaning "look XPLM functions up at their first call".
- But rustc's default on x86-64 Linux is full RELRO, and with full RELRO it calls external functions through the GOT instead of the PLT. The loader fills GOT entries when the program starts, whatever `-z lazy` says. So any undefined XPLM function stops the program before `main`. In the library, all 348 relocations against XPLM functions are `R_X86_64_GOTPCREL`.
- With `-C relro-level=partial` (a stable rustc flag), the same 351 calls become `R_X86_64_PLT32`, which `-z lazy` binds at the first call. Tests that don't call XPLM then run, as on macOS and Windows.
- This can't be fixed from `build.rs`: it can only add link arguments, and the GOT-or-PLT choice is made at compile time.

**This also answers part of an open TODO item** ("Check SDK imports on Windows and Linux": does a missing function stop a user's Linux plugin at load or at its first call?). Built with the defaults, a user's plugin binds every XPLM function it uses when X-Plane loads it. So a plugin that uses a function the installed X-Plane lacks is refused at load. That's the safer outcome, and the README rule (pick the features for the oldest X-Plane you support) already covers it. Still to confirm on a real Linux X-Plane.

**Fix:** build the Linux unit tests with `-C relro-level=partial`. Where to set it is decision 2.

## 2. Windows: the SDK's enum constants have a different type

**Cause (reproduced on the Mac):**

- The SDK declares most constants in anonymous C enums, with an `int` typedef next to them (`enum { xplmType_Int = 1, … }; typedef int XPLMDataTypeID;`).
- bindgen gives each constant the enum's underlying type. clang makes an enum with no negative values `unsigned int` on macOS, Linux and Windows-GNU, but `int` on Windows-MSVC (Microsoft's ABI rule). So the constants are `u32` everywhere except Windows, where they're `i32`.
- The wrappers assume `u32` (`.cast_signed()` into the `int` typedefs, `match` arms on `u32`), which gives 230 × "no method `cast_signed` on `i32`", 25 × mismatched types, 3 × `u32` vs `i32` comparisons.
- **Reproduce on a Mac:** `BINDGEN_EXTRA_CLANG_ARGS="--target=x86_64-pc-windows-msvc" CARGO_TARGET_DIR=/tmp/xt-msvc cargo build --lib --all-features` gives the same errors as CI.

**Fix options** (decision 1):

- **A. Generate the Windows bindings as Windows-GNU** (recommended). In `crates/xplm-oxide-sys/build.rs`, when the target is `*-windows-msvc`, give bindgen the matching `*-windows-gnu` target. Checked on the Mac: the bindings generated for the two targets differ only in the 182 enum type aliases (`c_int` vs `c_uint`). Every struct, function and other type is identical, so nothing about the real MSVC build's layout or calls changes. The library compiles with them. The SDK headers include only `<stdint.h>` (with `-DLIN=1`, `<windows.h>` is skipped), which clang supplies itself when no MinGW is installed. One small change, and the wrappers stay as they are.
- **B. Make the wrappers accept either type:** a helper in `utils` that converts an enum constant of either signedness, used at all ~258 sites, and `match` arms rewritten as comparisons or `const` items. Doesn't touch bindgen, but changes about 20 wrapper files and makes them harder to read.

## Decisions (2026-12-10)

1. **Windows enum types:** option A, bindgen parses the headers as Windows-GNU on Windows-MSVC.
2. **`-C relro-level=partial` for Linux tests: CI only.** The options were:
   - **CI only** (recommended): `RUSTFLAGS` on the Tests step of the Check job. Plugins and the Linux bundle keep the defaults, so they behave like a user's plugin (refused at load if a function is missing). A developer on Linux would set the same variable to run `cargo test` (documented in CONTRIBUTING.md).
   - **The repository's `.cargo/config.toml`**, for `x86_64-unknown-linux-gnu`: `cargo test` works on Linux with no setup. But the examples in the Linux bundle are then lazily bound too, so they would no longer show how a user's plugin loads.

## Chunks

| # | Chunk | Status |
|---|---|---|
| 1 | Linux tests: `RUSTFLAGS="-C relro-level=partial"` on the Check job (the whole job, so Clippy and Tests share one build); the `build.rs` comment says why `-z lazy` alone isn't enough | Done |
| 2 | Windows enum types: `bindgen_target_args` in `crates/xplm-oxide-sys/build.rs` | Done |
| 3 | Docs: TODO item on Linux imports, CONTRIBUTING.md (the Linux test command), 02-ci.md's Tests section | Done |
| 4 | A manual CI run on `dev`: run 48628460657 passed every job. The import report also shows every example imports the same SDK functions on all three platforms | Done |

- **Tests:** these are build and CI fixes, so the failing CI jobs are the failing tests, and chunk 4 is the check that they pass. Chunk 2 can also be checked on the Mac with the reproduce command above: the MSVC-style bindings must still fail and the GNU-style ones must compile. I'll run the AGENTS.md checks on the Mac after each chunk.
- **Can't check here:** a real Windows or Linux build except through CI; whether plugins built this way load in X-Plane on Windows or Linux (no machine; see the TODO item).
- Once chunk 4 passes on all three platforms, plan 25's chunk 5 can go ahead.
