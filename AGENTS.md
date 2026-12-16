# AGENTS.md

Instructions for AI coding agents working in this repository. Humans should follow them too.

The code must stay **human-readable and human-maintainable**, even though agents write much of it.

## Project

xplm-oxide provides safe Rust wrappers for the X-Plane 12 plugin SDK (XPLM 4.4.0), plus the `#[xplm_plugin]` macro. The workspace has four crates: the root crate (`xplm-oxide`), `crates/xplm-oxide-macro` (the procedural macro), `crates/xplm-oxide-sys` (bindgen bindings and the vendored SDK), and `crates/cargo-xplm` (`cargo xplm install`, the build and install tool; see its README). The `xtask/` package runs repository tasks (`cargo xtask install` for the examples). See [Workspace layout](README.md#workspace-layout) in the README for details.

Setting up a new computer (tools, the X-Plane files to copy in, git identity): [CONTRIBUTING.md](CONTRIBUTING.md#setting-up-a-new-computer).

## Planning: read first

- [docs/TODO.md](docs/TODO.md) is the ordered task list. Plans live in `docs/sub-plans/` and are linked from it.
- **Sub-plan naming:** `NN-topic.md`, where `NN` is the next two-digit number in the order plans are added (`01-testbench.md`, `02-ci.md`, …), so they sort oldest first. A number is never reused or changed, and there's no `-plan` suffix.
- For any task larger than a small fix, **write a short plan and wait for approval** before writing code.
- **Don't answer open questions by picking a default.** If a decision is the user's (an API choice, a breaking change, anything listed as "decide" or "consider" in `docs/TODO.md`), ask. If it blocks only part of a task, say which part and continue with the rest.
- Tick items off and keep plan status tables current when work lands.
- **Finished plans move to `docs/sub-plans/archive/`,** keeping their number. When you move one, update every link to it (`rg` for the file name across the repo, including links inside the moved file that point elsewhere).

## Pinned versions

Your training data may describe older APIs. **Don't write code from memory** for these:

- **The X-Plane SDK:** the headers in `crates/xplm-oxide-sys/SDK/CHeaders/` (XPLM 4.4.0) are the source of truth, not memory or the developer website, which may describe other versions. Symbols new in 4.x are marked 🆕 in [PROGRESS.md](PROGRESS.md).
- **`dear-imgui-rs`** (pinned `=0.23.0`; pre-1.0, with frequent breaking changes) and **`bindgen`**: check the version in `Cargo.toml` / `Cargo.lock` and use that version's documentation.

## Git: the user runs it

- You may run `git status`, `git diff`, `git log` and `git show`.
- You may run **read-only `gh` commands**, which only look things up on GitHub: for example `gh run list`, `gh run view` (including `--log` and `--log-failed`), `gh pr view`, `gh pr checks`, `gh pr diff`, `gh issue view`, `gh workflow list`, `gh release view`, and `gh api` GET requests.
- Never run git commands that change anything: `add`, `commit`, `push`, `pull`, `fetch`, `checkout`, `switch`, `restore`, `reset`, `stash`, `merge`, `rebase`, `cherry-pick`, `tag`, `branch` (create or delete), `rm`, `mv`, `clean`.
- Never run `gh` commands that change anything on GitHub or locally: creating, editing, commenting on, reviewing, merging or closing pull requests and issues; `gh workflow run`, `enable` or `disable`; `gh run rerun`, `cancel` or `delete`; releases, labels, secrets, variables, caches and repository settings; `gh repo clone`, `fork` or `sync`; `gh auth`; and `gh api` with any method but GET (`-X POST` and the others, or `-f` / `-F` fields, which make it a POST). When one is needed, hand it over like a git command (below).
- When one is needed, give the exact command in a code block and explain in plain words:
  - what it does;
  - what it changes (files, history, remote);
  - whether it can be undone, and how.
- For several steps, list them in order and say what to check after each one.
- **End every commit block with `git push`** (the current branch, e.g. `git push origin dev`), so the commit reaches GitHub in the same step. Say in the explanation that the push uploads the commit, and that undoing a pushed commit means a new commit (`git revert`), not `git reset`.

## Commands

Use `rg`, not `grep`, for searching.

- `cargo build --examples --all-features` (the test bench needs the `imgui` feature; without it, `--examples` skips it)
- `cargo test --workspace --all-features` (`--all-features` runs optional features' tests, e.g. `imgui`; don't add `--all-targets` or `--doc`, see the Tests section of [docs/sub-plans/02-ci.md](docs/sub-plans/02-ci.md))
- `cargo fmt --all` (and `cargo fmt --all --check` to check without changing anything)
- `cargo clippy --workspace --all-targets --all-features`, and again with `--no-default-features` (the SDK level features are on by default; this checks the crate with them off)
- `cargo test --workspace --no-default-features` (the same, for tests)
- `cargo doc --workspace --no-deps --all-features` (and once with neither flag and once with `--no-default-features`, to catch doc links to feature-gated items)
- `cargo package -p xplm-oxide-sys`
- `cargo deny check` (when dependencies change)
- `cargo xtask install <example> --global` (builds an example and installs it into X-Plane's `Resources/plugins/`; without `--global` it asks where, and `cargo xtask install` lists the examples). See [xtask/README.md](xtask/README.md); users' plugins use `cargo xplm install` ([crates/cargo-xplm/README.md](crates/cargo-xplm/README.md)).
- `python3 scripts/check_xplane_version.py <plugin or folder>` (the oldest X-Plane a built plugin loads in, from the SDK functions it imports)

## Code rules

- No panics: no `unwrap`, `expect`, `panic!`, unchecked indexing or `as` conversions. Clippy pedantic is set to deny. A panic that unwinds across the FFI boundary crashes X-Plane, so return `Result` or `Option`.
- Every `unsafe` block gets a `// SAFETY:` comment.
- **Wrapper layout:** one module per SDK header, `src/wrappers/xplmwrap_<header>.rs`, re-exported at the crate root and in `prelude`.
  - Don't wrap legacy or deprecated APIs (see [PROGRESS.md](PROGRESS.md)).
  - Update `PROGRESS.md` for every symbol you wrap.
- **SDK levels:** anything newer than XPLM 4.0 is behind the feature matching the header's guard (`#if defined(XPLM420)` → `#[cfg(feature = "xplm420")]`): functions, methods, types, constants and enum variants that call or carry something from that level. See [X-Plane versions and Cargo features](README.md#x-plane-versions-and-cargo-features).
  - Add a line to the item's doc comment: "Requires X-Plane 12.3.0 (XPLM 4.2, feature `xplm420`)." (12.1.0 for 4.1, 12.4.0 for 4.3, 12.4.4 for 4.4.)
  - In `raw_enum!`, put the `#[cfg(...)]` after the variant's doc comment; the macro applies it to `ALL`, `as_raw` and `from_raw` too.
  - Give imports used only by gated code their own gated `use`, and don't link to a gated item from documentation that's always built (rustdoc can't resolve it with the feature off). Name it in backticks instead.
  - An example that uses a gated item gets `required-features` in `Cargo.toml`.
- **Callbacks:**
  - Never let a panic escape an `extern "C"` callback. Wrap the body in `utils::catch_panic`.
  - Callbacks reach the plugin struct with `MyPlugin::with_state` (or the `*_plugin_*` helpers). It isn't re-entrant: a callback X-Plane runs synchronously while plugin code is already inside `with_state` (e.g. from `Command::once`) gets `StateError::Busy`. Handle that, and keep state such callbacks need outside the plugin struct (see the design rules in [docs/testbench.md](docs/testbench.md#design-rules)).
- **Logging:** use the crate's logger (`log!`, `log_to!`, or the functions in `utils`), never `println!`, `eprintln!` or `dbg!`: X-Plane doesn't show standard output.
- Small, single-purpose functions. Treat Clippy's `too_many_lines` and `cognitive_complexity` warnings as a signal to split.
- **Formatting:** rustfmt, always. Run `cargo fmt --all` before finishing; settings are in `rustfmt.toml` (four spaces, 100 columns). The local checks (below) fail on unformatted code. Use `#[rustfmt::skip]` only where hand layout really reads better (e.g. a lookup table), with a comment saying why.

### Lint overrides

`#[expect(...)]` and `#[allow(...)]` are a last resort. Fix the code first. Override only when the lint can't be fixed (e.g. a signature fixed by an API, a false positive, macro or generated code).

- **Prefer `#[expect]` over `#[allow]`:** `expect` errors once the lint stops firing, so stale overrides don't linger. Use `#[allow]` only when `expect` doesn't fit, e.g. a lint that fires on some platforms or feature combinations only.
- Give it a `reason = "..."`, and a comment directly above explaining why the lint is wrong here or why fixing it is worse.
- Apply it to the **smallest possible item** (one statement or function, never a whole module or crate).
- List every override you add in your final summary, so the user can review it.

```rust
// X-Plane is the only caller of this function and always passes valid
// 256-byte buffers, so the raw pointer arguments are safe to write to.
#[expect(clippy::not_unsafe_ptr_arg_deref, reason = "signature fixed by the XPLM entry point")]
#[unsafe(no_mangle)]
pub extern "C" fn XPluginStart(
```

## Reuse before you write

**Before writing a helper, search the codebase for an existing one.** A duplicated function is a bug.

Shared helpers live in `src/utils.rs`. Add new general helpers there, not in the file that first needs them; if one doesn't fit, propose a new module in your plan.

| Helper | Use it for |
|---|---|
| `utils::len_to_c_int` | A `usize` length or count as a C `int`, without `as` |
| `utils::struct_size::<T>()` | The `structSize` field of XPLM structs |
| `utils::c_buf_to_string` | Reading a NUL-padded C string out of a buffer X-Plane filled in |
| `utils::catch_panic` | Wrapping every `extern "C"` callback body |
| `utils::free_callback_state` | Freeing a handle's callback state (a `RefCell` passed to X-Plane as the refcon) in `Drop`, leaking it with a log line if the handle is dropped inside its own callback |
| `utils::free_unless_in_use` | The same, for callback state that isn't a single `RefCell` (you say how to tell it's in use) |
| `log!`, `log_to!`, `utils::log_to`, `utils::xplane_log`, `utils::plugin_file_log` | Logging to `Log.txt` and/or the plugin's log file |
| `MyPlugin::with_state`, `PluginState` (`src/plugin.rs`) | Reaching the plugin struct from a callback (handle `StateError::Busy`) |

Add a row when you add a shared helper.

## Documentation and comments

**Doc comments**

- Every module starts with a `//!` doc comment explaining its purpose.
- Every public item gets a `///` doc comment whose first line is a one-sentence summary.
- Include sections where they apply:
  - `# Errors`: on functions that return `Result`, saying when and why.
  - `# Safety`: on `unsafe fn`, saying what the caller must guarantee.
  - `# Examples`: for non-obvious public APIs. Mark them `no_run`: doc tests build outside X-Plane and can't call XPLM.

**In-code comments**

- Comments explain **intent and reasons**, not what the syntax already says.
- **Iterator chains and other intricate code** (nested combinators, closures with captured state): a comment above says **what it produces and why**, plus a comment on any step that isn't obvious. If it takes a paragraph to explain, split it into named intermediate variables or a well-named helper.
- Explain every magic number (SDK enum values, buffer sizes, offsets) with a named constant or a comment.

## Examples (`examples/`)

- Examples are teaching code: explain the why in comments, handle errors gracefully, never `.expect()`, and import with `use xplm_oxide::prelude::*;`.
- Lints apply to examples too.

## Testing

**Automated tests**

- `cargo test` runs outside X-Plane, so it only covers pure-Rust logic. Anything that calls XPLM needs the in-sim test bench (`examples/ex0_testbench`, see [docs/testbench.md](docs/testbench.md)).
- **Name tests after the behaviour** they check (e.g. `panicking_flight_loop_is_caught`).
- **Bug fixes start with a failing test** that reproduces the bug: a unit test if it's pure Rust, otherwise a test bench test.
- Don't write filler tests to raise coverage.
- No network access and no shared state between unit tests. Test bench tests restore any sim state they change.

**In-sim runs**

- Agents can't run X-Plane. Give the user the install command and the menu steps, and ask them for the `Log.txt` output.
- Anything only a person can verify goes into the current phase's in-sim checklist, run at the end of the phase. Each item has:
  1. **Intended behaviour:** what should happen, including edge cases and what should be refused.
  2. **Setup:** aircraft, sim state and plugins needed first.
  3. **Steps:** a table with the columns **Done**, **Step**, **Action** and **Expected result**, one row per action, so each is clearly pass or fail. **Done** starts as `[ ]` for the user to change to `[x]` as they work through it (markdown doesn't render task-list boxes inside tables). When a run's results come in, tick the rows that passed.
  4. **If it fails, capture:** which log (`Log.txt`, the plugin log file, the test bench result file) and any screenshots.
- When the user reports a failure, **read and analyse the log before proposing a fix;** don't guess.
- When a test fails, check the test's assumption as carefully as the wrapper. `DataRefs.txt` and `Commands.txt` (in the repository root, copied from X-Plane's `Resources/plugins/` and not checked in; see [CONTRIBUTING.md](CONTRIBUTING.md#2-files-to-copy-from-x-plane)) are the reference for dataref names, types and writability. If they're missing, ask the user to copy them in.
- Add useful log messages on new code paths, so a failed in-sim run explains what happened.

## Personal information

**No personal information in tracked files:** not the user's name, username, email, home directory, machine names, or any real person's details. This covers code, examples, tests, fixtures, comments and docs.

- Use made-up values instead: e.g. `Macintosh HD:Users:pilot:X-Plane 12:` or `/home/pilot/X-Plane 12/`.
- The only exception is git's own commit metadata (author name and email), which git needs to work.

## Scope

- **One focused task per change.** Don't refactor or rename unrelated code. (`cargo fmt --all` is fine: the code is already formatted, so it only touches what you changed.)
- Don't edit `Cargo.lock` or the generated bindings (`bindings.rs`, written by `build.rs`) by hand.
- Don't change crate versions or the changelogs (`CHANGELOG.md`, `crates/xplm-oxide-sys/CHANGELOG.md`, `crates/cargo-xplm/CHANGELOG.md`) unless the task is release preparation. Releases follow [RELEASING.md](RELEASING.md); the user runs `cargo publish`, `cargo yank` and `cargo login`, like changing git commands.

## Don't change without asking

- Vendored SDK files in `crates/xplm-oxide-sys/SDK/`.
- New dependencies (propose them in your plan, with a reason).
- `[lints]` in `Cargo.toml`.
- Public API renames or removals.
- Files outside the repo.

## Before saying a task is done

Run and pass:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --all-features
cargo clippy --workspace --all-targets --no-default-features
cargo test --workspace --all-features
cargo test --workspace --no-default-features
cargo doc --workspace --no-deps --all-features
cargo doc --workspace --no-deps
cargo doc --workspace --no-deps --no-default-features
cargo deny check   # when dependencies change
```

Then confirm:

- [ ] Every new public item has a doc comment (with `# Errors` / `# Safety` where they apply).
- [ ] Intricate code has intent comments; magic numbers are named or explained.
- [ ] I searched for and reused existing helpers; no duplicated functions. New shared helpers are in the table above.
- [ ] Every new lint override is `#[expect]` (or justified `#[allow]`) with a reason, and listed in my summary.
- [ ] Tests cover the change; anything that needs X-Plane is in the phase's in-sim checklist.
- [ ] `PROGRESS.md` and `docs/TODO.md` are updated where relevant.
- [ ] No personal information in tracked files.
- [ ] No unrelated changes, and no new dependencies without approval.
- [ ] I've reported what I couldn't verify, e.g. "needs an in-sim run".
