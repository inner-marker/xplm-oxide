# One plugin macro: `#[xplm_plugin(name, signature, description)]`

From the task list in [TODO.md](../TODO.md) ("Merge `x_plugin_start!` into `#[xplm_plugin(…)]`"), after [04-plugin-state.md](archive/04-plugin-state.md).

**Status: decisions made 2026-12-04 (see [Decisions](#decisions-2026-12-04)); waiting for approval to start.**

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

## Decisions (2026-12-04)

1. **Building the plugin struct:** `Default::default()`, unless the attribute names a constructor with `new = MyPlugin::new` (a function taking no arguments and returning `Self`).
2. **Old macros:** remove all five `macro_rules!` (`x_plugin_start!`, `x_plugin_stop!`, `x_plugin_enable!`, `x_plugin_disable!`, `x_plugin_receive_message!`). The attribute is the one way to write a plugin.
3. **Tests:** unit tests of the argument parser in the macro crate; no `trybuild` (no new dependency).
