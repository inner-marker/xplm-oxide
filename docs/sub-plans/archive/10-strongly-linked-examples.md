# Examples linked like real plugins (not weak-linked)

From the Bugs list in [TODO.md](../../TODO.md): "The examples are weak-linked to XPLM, so on an older X-Plane they load and then crash."

**Status: done 2026-11-27: option C, documented, not changed.** See [Decision](#decision).

## The bug

The root `build.rs` makes the X-Plane libraries optional at load time, so `cargo test` binaries start outside X-Plane:

- macOS: `-Wl,-weak_framework,XPLM` (and `XPWidgets`): the load command becomes `LC_LOAD_WEAK_DYLIB`, and every XPLM symbol a weak import.
- Windows (MSVC): `/DELAYLOAD:XPLM_64.dll` (and `XPWidgets_64.dll`).
- Linux: `--unresolved-symbols=ignore-all` and `-z lazy`.

It uses `cargo:rustc-link-arg`, which applies to **every target of the root package**, the examples included (`otool -L` shows `XPLM.framework ... weak`). So an example that calls a function the running X-Plane doesn't have loads, then crashes X-Plane on that call, instead of X-Plane refusing to load it. Plugins in their own crates aren't affected: link arguments don't cross packages.

(Linux is barely affected: a shared library may have undefined symbols anyway, and lazy binding is the usual default. macOS and Windows are.)

## What doesn't work (tried 2026-11-27)

- **`cargo:rustc-link-arg-tests`:** only for integration tests in `tests/`. Cargo rejects it here ("does not have a test target"), and it wouldn't reach the lib's unit tests, which are the ones that need it.
- **Adding a strong link back for examples** (`cargo:rustc-link-arg-examples=-Wl,-framework,XPLM`): `otool -l` still shows `LC_LOAD_WEAK_DYLIB`; the weak flag wins.
- Cargo has no "every target except examples", and a build script can't tell which target it's building for.

## Options

- **A. Move the examples into their own workspace package** (recommended). A new package, `xplm-oxide-examples` (`publish = false`), with its `Cargo.toml` in `examples/`. The example files stay where they are; only the `[[example]]` entries move. The root package gets `autoexamples = false`. The root `build.rs` then doesn't reach the examples, which link exactly like a user's plugin. A side benefit: the examples can only use the public API, as a user's plugin can.
- **B. Patch the built plugin on install.** `install_plugin.py` rewrites the macOS load command to strong, and on Windows… there's no equivalent: a delay-load can't be undone after linking. Mac-only and fragile; not recommended.
- **C. Document it, change nothing.** The examples are development tools, built against the newest X-Plane; the README and the bug say an example may crash on an older X-Plane.

## Plan for option A

**Package** (`examples/Cargo.toml`):

```toml
[package]
name = "xplm-oxide-examples"
publish = false
edition = …            # same as the root
autolib = false        # no lib target; only examples

[dependencies]
xplm-oxide = { path = "..", default-features = false }

[features]
# The same names as xplm-oxide's, passed through, so `--features imgui`,
# `--no-default-features` and `required-features` work as now.
default = ["xplm440"]
xplm410 = ["xplm-oxide/xplm410"]
…
imgui = ["xplm-oxide/imgui"]

[[example]]
name = "ex0_testbench"
path = "ex0_testbench/main.rs"
crate-type = ["cdylib"]
required-features = ["imgui"]
…                       # every [[example]] entry, moved from the root Cargo.toml

[lints]
workspace = true        # if the root's clippy lints become workspace lints; see question 2
```

**Root `Cargo.toml`:** add `examples` to the workspace members and `autoexamples = false`; remove the `[[example]]` entries. Nothing else changes (no dependency, version or lint changes without asking; see question 2).

**Commands:** `cargo build --examples` at the root would build no examples. Two ways (question 1): add the examples package to `default-members` so the commands keep working unchanged, or change them to `-p xplm-oxide-examples`. Either way `--workspace` commands (clippy, test, doc) cover it.

**Also updated:**

- `scripts/install_plugin.py` (and anything else that runs `cargo build --example`): build from the new package.
- `scripts/check_xplane_version.py`, `scripts/check_exports.py`: check where they find built examples (the target directory stays the workspace's, so probably nothing).
- `build.rs`'s comment: the examples are in their own package, so these arguments don't reach them.
- `AGENTS.md` (commands, the SDK levels rule's `required-features` line), the README (examples and workspace layout), `docs/testbench.md`, the CI workflow (off, but kept correct).
- `cargo package -p xplm-oxide`: check the nested package's files aren't packaged (Cargo leaves out nested packages by default).

**Checks:**

- `otool -L` on every built example: `XPLM.framework` **without** `weak`. Before: `weak`.
- `cargo test --workspace` still runs the unit tests outside X-Plane (the root package keeps its weak link).
- Every example builds, `check_xplane_version.py` reports the same levels as before, and the full "before saying done" list passes.
- In-sim: install and load a few examples (the test bench, `ex7`, `ex14`), run all tests. On X-Plane 12.4.4 nothing should change. The bug itself (refusing to load on an older X-Plane) can't be checked without an older X-Plane; the `otool` check stands in for it. Windows: check the DLL's imports have no delay-load entry when a Windows machine is available.

## Chunks

1. The new package, the root `Cargo.toml` and `build.rs` comment; every example builds; `otool` check.
2. Scripts, docs, CI file; full checks.
3. In-sim checklist.

## Decision

Answered 2026-11-27: **option C, document it.** Option A's plan above is kept for reference, in case it's wanted later.

Done:

- README, Examples section: run the examples on the newest X-Plane; why they're weak-linked; a user's plugin in its own crate isn't affected (it fails to load, or with `Plugin::MINIMUM_SDK` refuses to start).
- `build.rs`'s module comment: the examples are this package's targets, so they get the weak link too; why Cargo can't leave them out.
- `docs/TODO.md`: the bug ticked as documented. **New task:** turn on the workspace lints. While checking how the examples would get the lints, it turned out `[workspace.lints.rust]` and `[workspace.lints.rustdoc]` aren't used by any package, and most of `[workspace.lints.rust]` are Clippy lints, so `missing_docs`, `unused_results`, `broken_intra_doc_links` and the readability lints are off today. Recorded for later, not changed.
- No code or `Cargo.toml` changes. The experiments' `build.rs` edits were reverted.
