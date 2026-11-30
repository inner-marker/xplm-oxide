# Turn on the workspace lints

From the task list in [TODO.md](../../TODO.md) ("Turn on the workspace lints").

**Status: done 2026-11-27.** No in-sim run needed: the changes are lint configuration, doc comments, and `let _ =` on results already ignored.

## Today

- The root package has its own `[lints.clippy]` table: `pedantic` (deny) and the no-panic lints. Only the root package uses it.
- `[workspace.lints.rust]` and `[workspace.lints.rustdoc]` exist, but **no package uses them** (none has `[lints] workspace = true`; the root can't while it has `[lints.clippy]`).
- Most of `[workspace.lints.rust]` are Clippy lints filed under `rust`. Several are in `pedantic` already, which the root denies: `missing_errors_doc`, `missing_panics_doc`, `doc_markdown`, `too_many_lines`. Listing them as `warn` in the shared table would *lower* them from deny to warn.
- `xplm-oxide-macro` and `xplm-oxide-sys` have no lints at all.

## Measured (2026-11-27)

With the tables sorted as below, and the root and `xplm-oxide-macro` opted in, `cargo clippy --workspace --all-targets --all-features` reports (each place once):

| Lint | Count | Where |
| --- | --- | --- |
| `missing_docs` (deny) | ~100 | `xplmwrap_data_access` 42, `xplmwrap_plugin` 14, `xplmwrap_utilities` 12, `xplmwrap_navigation` 8, `xplmwrap_defs` 7 (and 2 inside the `KeyFlags` `bitflags!`), `xplmwrap_menus` 5, `xplmwrap_scenery` 4, `utils` 3, `xplmwrap_graphics` 2, `lib.rs` 1. Mostly enum variants (63) and struct fields (11). |
| `clippy::wildcard_enum_match_arm` (warn) | 6 | `xplmwrap_data_access` |
| `clippy::str_to_string` (warn) | 2 | `utils` |
| `unused_results` (deny) | 1 | `imgui/config.rs` |
| `unused_crate_dependencies` (warn) | 1 | `xplm-oxide-macro`: `proc-macro2` is never used |

`cargo doc` fails until the `missing_docs` errors are fixed. `broken_intra_doc_links` reported nothing.

## Plan

**`Cargo.toml` (root):**

```toml
[lints]
workspace = true

[workspace.lints.clippy]
# Today's [lints.clippy], unchanged: pedantic (deny), and the no-panic lints.
pedantic = { level = "deny", priority = -1 }
unwrap_used = "deny"
…
# Moved from [workspace.lints.rust], where they never took effect. Those already in pedantic
# (missing_errors_doc, missing_panics_doc, doc_markdown, too_many_lines) are left out, so they
# stay deny.
cognitive_complexity = "warn"       # threshold in clippy.toml
redundant_clone = "warn"
clone_on_ref_ptr = "warn"
str_to_string = "warn"
large_enum_variant = "warn"
wildcard_enum_match_arm = "warn"

[workspace.lints.rust]
missing_docs = "deny"
unused_crate_dependencies = "warn"
unused_results = "deny"

[workspace.lints.rustdoc]
broken_intra_doc_links = "deny"
```

**Packages:**

- Root (`xplm-oxide`) and the examples (they're root targets): `[lints] workspace = true`.
- `xplm-oxide-macro`: `[lints] workspace = true` too (it's clean apart from `proc-macro2`; question 2).
- `xplm-oxide-sys`: question 1. Its bindings are generated, so `missing_docs` and pedantic would fire on code nobody writes by hand.

**Fixes:**

- Doc comments for every missing item. Enum variants and struct fields get one line each, from the SDK header's wording where it has one. No API changes.
- The 6 `wildcard_enum_match_arm` matches in `xplmwrap_data_access` list the variants instead of `_ =>`.
- The 2 `str_to_string` calls become `to_owned()`.
- The `unused_results` in `imgui/config.rs`: `let _ = …` with a comment, or use the result.
- `AGENTS.md`: nothing in the rules changes (they already ask for docs on every public item); the [Lint overrides] section and commands stay. `README.md`'s "Lint policy" section: check it matches.

**Checks:** the full "before saying a task is done" list. No lint overrides expected; any that turn out to be needed are listed.

## Chunks

1. `Cargo.toml` tables and package opt-ins; the small fixes (wildcard matches, `to_owned`, `unused_results`, `proc-macro2` per question 2).
2. `missing_docs`, module by module. `cargo doc` passes again at the end.

(Chunk 1 alone would leave the crate failing `missing_docs`, so the two land together; they're split only to keep each step reviewable.)

## Decisions

Answered 2026-11-27:

1. **`xplm-oxide-sys`:** left out; no `[lints]` (generated bindings).
2. **`proc-macro2`:** removed from `xplm-oxide-macro`'s dependencies (`syn` and `quote` still use it indirectly).
3. **`unused_crate_dependencies`:** dropped (asked during chunk 1). Each example is a crate that gets every dependency of the root package but uses only `xplm_oxide`, so it warned 4–6 times per example, and Cargo can't set lints per target. A comment in `Cargo.toml` says why.

## As built

- **`Cargo.toml`:** `[lints] workspace = true`; `[lints.clippy]` moved unchanged to `[workspace.lints.clippy]`, plus the six Clippy lints that sat under `rust` (`cognitive_complexity`, `redundant_clone`, `clone_on_ref_ptr`, `str_to_string`, `large_enum_variant`, `wildcard_enum_match_arm`, all warn). The four already in `pedantic` were left out, so they stay deny. `[workspace.lints.rust]`: `missing_docs` and `unused_results` (deny). `[workspace.lints.rustdoc]` unchanged.
- **`xplm-oxide-macro`:** `[lints] workspace = true`; `proc-macro2` removed (`Cargo.lock` updated by Cargo).
- **Library fixes:**
  - about 100 doc comments (enum variants, struct fields, error types, `KeyFlags` and `NavType` flags, `DataRefInfo` methods, `LoggerConfig`), from the SDK headers' wording where they have it;
  - the six `DataRef::try_into_*` methods use `if let` instead of a match with a catch-all arm;
  - two `to_string()` → `to_owned()` in `utils`;
  - `imgui/config.rs` names the unused `FontId`.
- **Macro-generated items now have doc comments:** `XPluginStart` (`x_plugin_start!`) and `XPluginStop` / `XPluginEnable` / `XPluginDisable` / `XPluginReceiveMessage` (`#[xplm_plugin]`). A user's plugin crate with `missing_docs` on no longer fails on them.
- **Examples:** a doc comment on each plugin struct (and `ex8`'s `new`); `let _ =` on results that were silently dropped (`ex7`, `ex11`, and six `check_ok!` calls in the test bench), with a comment where the reason isn't obvious; `ex8` uses `clone_into`.
- **README**, Lint policy: the table's new name, and what's now enforced.
- No lint overrides added.

**Checked:** the full "before saying a task is done" list (Clippy with all features and with none: no warnings; tests; docs three ways; fmt; `cargo deny`), and every example builds.
