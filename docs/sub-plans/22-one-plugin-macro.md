# One plugin macro: `#[xplm_plugin(name, signature, description)]`

From the task list in [TODO.md](../TODO.md) ("Merge `x_plugin_start!` into `#[xplm_plugin(…)]`"), after [04-plugin-state.md](archive/04-plugin-state.md).

**Status: decisions made 2026-12-04 (see [Decisions](#decisions-2026-12-04)); approved 2026-12-04; chunk 1 done.**

## Why

A plugin needs two macros today, and they must agree:

```rust
#[xplm_plugin]
pub struct MyPlugin { /* … */ }

impl Plugin for MyPlugin { /* … */ }

x_plugin_start!(MyPlugin::new(), "My Plugin", "com.example.myplugin", "What it does");
```

`#[xplm_plugin]` generates four of X-Plane's five entry points (`XPluginStop`, `XPluginEnable`, `XPluginDisable`, `XPluginReceiveMessage`) and the plugin's storage; `x_plugin_start!` generates the fifth (`XPluginStart`) and holds the metadata. Forget `x_plugin_start!` and the plugin builds but X-Plane won't load it; write it for a different type and it fails in confusing ways. The proposal is one attribute:

```rust
#[xplm_plugin(
    name = "My Plugin",
    signature = "com.example.myplugin",
    description = "What it does",
)]
pub struct MyPlugin { /* … */ }

impl Plugin for MyPlugin { /* … */ }
```

## Design

### The attribute

- Arguments: `name`, `signature` and `description`, each a string literal, in any order, plus how the plugin struct is built (decision 1).
- **Checked at compile time,** with a `compile_error!` pointing at the argument: a missing or repeated argument, an unknown one, a value that isn't a string literal, a string containing a NUL byte (today that's found only when X-Plane loads the plugin, which then fails to start), and an empty signature.
- Generates all five entry points, the thread-local storage and the `PluginState` impl. Parsing uses `syn` 3's attribute-argument parser (checked against the `syn` 3.0.x source in the cargo registry, not from memory).

### `XPluginStart`'s body moves into the library

`x_plugin_start!`'s body (copy the strings into X-Plane's buffers, store the metadata, start the file logger, turn on native paths, store the instance and call `plugin_start`, all inside `catch_panic`) becomes an ordinary function, `xplm_oxide::plugin::run_plugin_start_entry(out_name, out_signature, out_description, metadata, make_plugin)` (name to be settled in the code). The generated `XPluginStart` is then a few lines that call it. That keeps the logic in normal, linted, documented Rust instead of inside a macro, and lets the metadata be checked by unit tests.

`PLUGIN_METADATA` and `plugin_info()` keep working as now.

### What goes (decision 2)

`x_plugin_start!` is removed: one way to write a plugin. The other four `macro_rules!` (`x_plugin_stop!`, `x_plugin_enable!`, `x_plugin_disable!`, `x_plugin_receive_message!`) exist for a plugin that implements `PluginState` by hand, without the attribute; nothing uses them (plan 04 kept them anyway). Decision 2 is whether they go too.

**Breaking:** every plugin written against the crate changes (one attribute instead of two macros). The crate isn't published yet, so the cost is our examples and the book.

### Updates

- All 21 examples (including the test bench), the README's plugin skeleton and the "native paths" note (which names `x_plugin_start!`), the crate and macro docs, `AGENTS.md` if it mentions the macros, `PROGRESS.md` if it does.
- The book: the separate TODO item; its examples will need the new form.

## Testing

- **Unit tests (macro crate):** the argument parser on good input, and each error (missing, repeated, unknown, not a string, NUL, empty signature). Pure Rust, no X-Plane.
- **Unit tests (library):** the start function's metadata checks.
- **In-sim checklist:** install every example (`python3 scripts/install_plugin.py --all`). Expected: X-Plane loads each one, **Plugin Admin** shows each name and signature unchanged, the test bench passes in full (including `plugin::plugin_info_matches_signature`), and `Log.txt` has no start failures.

## Chunks

1. **The attribute and the start function:** argument parsing and checks, `XPluginStart` generated, the start logic moved into the library, unit tests. `x_plugin_start!` stays for now, so everything still builds.
2. **Examples and docs:** every example and doc to the new form; remove all five `macro_rules!` (decision 2); in-sim checklist.

## As built

Chunk 1:

- **Arguments** (`crates/xplm-oxide-macro/src/args.rs`): `PluginArgs` implements `syn::parse::Parse` over `key = value` pairs (`syn` 3.0.3's `Meta` / `MetaNameValue`, checked in the registry source). Compile errors, each pointing at the argument: not `key = value`; an unknown key; a repeated key; a value that isn't a string literal (or, for `new`, a path); a missing `name`, `signature` or `description` (pointing at the attribute); a NUL byte; a string over 255 bytes; an empty name; and a signature that isn't reverse-DNS (decision 4).
- **Signature check (decision 4):** at least two dot-separated parts, each non-empty and made of ASCII letters, digits, `-` and `_`. The message gives `com.example.my_plugin` as an example. Every example's signature passes.
- **Generated `XPluginStart`:** a thin call to `xplm_oxide::plugin::run_xplugin_start::<T>(out buffers, PluginMetadata { … }, make_plugin)`, where `make_plugin` is `new = …` or `<T as Default>::default`. It returns `c_int` (X-Plane's `int`); `x_plugin_start!`'s returned `bool`, which only worked because the ABI widens it.
- **Library:** `PluginMetadata { name, signature, description }` (public) and `run_xplugin_start` (`#[doc(hidden)]`, `unsafe`: the caller guarantees the buffers), in `src/plugin.rs`. It does what `x_plugin_start!` did, inside `catch_panic`, plus a run-time check that each string has no NUL and fits the buffer.
- **Transition:** `#[xplm_plugin]` with no arguments still works as before (no `XPluginStart`; `x_plugin_start!` provides it), so the other examples build until chunk 2.
- **`ex1_bare_bones`** is on the new form already, as the end-to-end check: it builds, exports all five entry points (`nm`), and passes clippy. A bad signature there gives the error at the argument.
- **Tests:** 9 parser unit tests in the macro crate (good input in any order, with `new`; missing, unknown, repeated and wrongly typed arguments; NUL and length; empty name; signatures accepted and refused), and 3 in `src/plugin.rs` for `PluginMetadata`'s run-time checks.

## Decisions (2026-12-04)

1. **Building the plugin struct:** `Default::default()`, unless the attribute names a constructor with `new = MyPlugin::new` (a function taking no arguments and returning `Self`).
2. **Old macros:** remove all five `macro_rules!` (`x_plugin_start!`, `x_plugin_stop!`, `x_plugin_enable!`, `x_plugin_disable!`, `x_plugin_receive_message!`). The attribute is the one way to write a plugin.
3. **Tests:** unit tests of the argument parser in the macro crate; no `trybuild` (no new dependency).
4. **Signature check** (asked when starting chunk 1): reverse-DNS required: at least two dot-separated parts of ASCII letters, digits, `-` and `_`, else a compile error with an example.
