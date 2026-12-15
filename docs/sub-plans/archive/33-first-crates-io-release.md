# First crates.io release

Get `xplm-oxide-sys`, `xplm-oxide-macro` and `xplm-oxide` ready for crates.io, and write down how to publish them. The user publishes; agents only prepare. A published version can't be deleted, only yanked, so nothing is published until every check below passes.

**Status: done 2026-12-15. `xplm-oxide-sys`, `xplm-oxide-macro` and `xplm-oxide` 0.1.0 are on crates.io (published by the user from `master`, tag `v0.1.0`).**

| Chunk | Status |
|---|---|
| 1. Manifests and packaging | Done 2026-12-15: `description`, `repository`, `documentation`, `readme`, `keywords`, `categories` and `rust-version = "1.95"` on all three; `xplm-oxide-sys` is 0.1.0 (and the root crate's requirement on it); an `include` list for `xplm-oxide` (`src/`, `build.rs`, README, CHANGELOG, licences: 48 files, 1.2 MiB); `README.md` and licence files for `xplm-oxide-macro`; docs.rs builds with all features (root) and for Linux only (root and sys); the root `[lib]` is `rlib` only (nothing used the `cdylib`: the install tool and `cargo xtask` only build examples, which set their own). `cargo package --workspace --exclude cargo-xplm-install --exclude xtask` packages and builds all three; it warns once per example that the example isn't packaged, which is expected. All AGENTS.md checks and `cargo deny check` pass. `doc_cfg` feature labels left out (nightly only). |
| 2. READMEs and changelogs | Done 2026-12-15: the root README and the install tool's README depend on `xplm-oxide = "0.1"` (the `imgui` and `default-features = false` snippets too), with a line on using the git version for unreleased changes; crates.io and docs.rs badges and an API reference link; the Status section links the CHANGELOG and `RELEASING.md` (written in chunk 3). The sys README is titled `xplm-oxide-sys`, says it's a fork whose versions start again, and that its docs come from the headers. The sys CHANGELOG is headed `xplm-oxide-sys`, its 0.6.0 entry is now `0.1.0 - Unreleased` (SDK 4.4.0-r2), and the old history sits under "xplm-sys (before the fork)". New root `CHANGELOG.md` with a 0.1.0 entry, covering `xplm-oxide` and `xplm-oxide-macro`. The crate docs (`src/lib.rs`) already used `version = "0.1"`. All checks pass; packaging includes the new CHANGELOG. |
| 3. `RELEASING.md` | Done 2026-12-15: `RELEASING.md` at the root, for every release: what's published and how the versions relate (`xplm-oxide` and the macro share a version and the root CHANGELOG; the sys crate has its own); first-time crates.io setup; choosing versions; preparing (changelog dates, the in-sim checklist, the checks, `cargo package --workspace …`, merging into `master`); publishing in order with a dry run first; tagging (`vX.Y.Z`, or `xplm-oxide-sys-vX.Y.Z` for a sys-only release); after the release (docs.rs, the crates.io page and its links, a fresh project, new `Unreleased` headings, the book); and what to do if it goes wrong. Linked from `CONTRIBUTING.md` (new "Releasing" section) and `AGENTS.md` (Scope: the user runs `cargo publish`, `yank` and `login`). |
| 4. jiff 1.1.1 | Done 2026-12-15 (added at the user's request): `jiff = "1.1.1"` (was 1.0.3), and `cargo update -p jiff` locked 1.1.1 (`jiff-core` and `jiff-static` too). The update also re-resolved bindgen's `syn` from 2.0.119 to 3.0.10 while `prettyplease` stayed at 0.2.37 (`syn` 2), the mix [plan 26](26-ci-green.md) found doesn't compile (`syn::File: ParseQuote`). `cargo update -p prettyplease --precise 0.3.0` put everything on `syn` 3; a clean build works. A fresh project with no lock file resolves the same way (`syn` 3 throughout) and builds, so dependents aren't affected. All checks and `cargo deny check` pass. The fix is in `RELEASING.md`'s "If something goes wrong". |

## Decisions (2026-12-15)

1. **Crates:** the three library crates only. `cargo-xplm-install` stays `publish = false` until its name is settled and it has been tried with X-Plane on Windows and Linux (TODO "Name and publish the install tool").
2. **`xplm-oxide-sys` restarts at 0.1.0.** It was 0.6.0, carried over from `xplm-sys`. It has a new name, so it gets a fresh start. Its CHANGELOG keeps the old history under a heading for `xplm-sys` before the fork.
3. **When:** after plan 32's in-sim checklist passes (it did, 2026-12-15). The preparation can happen before that.
4. **Release instructions** go in a new `RELEASING.md` at the root, written for every future release, not just 0.1.0 (decided at approval, 2026-12-15).

## What was found (2026-12-15)

- **Names:** `xplm-oxide`, `xplm-oxide-sys`, `xplm-oxide-macro` and `cargo-xplm-install` are all free on crates.io. (`xplm` and `xplm-sys` are someone else's.)
- **`xplm-oxide-sys`:** `cargo package` builds from the packaged copy. The `include` list keeps it under the 10 MB limit, and `SDK/license.txt` is included, as the SDK licence requires.
- **`xplm-oxide` and `xplm-oxide-macro`:** cargo warns "manifest has no description, documentation, homepage or repository". crates.io refuses a crate with no `description`.
- **`xplm-oxide` packages too much:** `docs/`, `.github/`, `scripts/`, all the examples, `PROGRESS.md`, `CONTRIBUTING.md` and the lint and toolchain configs.
- **`xplm-oxide-macro`** has no README and no licence files.
- **`xplm-oxide`** has no CHANGELOG. The sys crate's CHANGELOG is headed "xplm-sys changelog", and its README is titled `xplm-sys`.
- **The root library builds `["cdylib", "rlib"]`.** No reason is recorded; it has been like that since the first public commit. Users' plugins set `cdylib` themselves, as the README and every example do. As it stands, every build of the library also links a shared library nobody uses.
- **The READMEs** (the root one and `crates/cargo-xplm-install`) tell users to depend on `xplm-oxide = { git = … }`.
- **docs.rs** builds with the default features unless told otherwise, so the `imgui` module would be missing. It builds on Linux, where the sys crate links nothing, so the build itself should work there.
- **CI:** the `v*` tag trigger (plugin bundles on a release) is switched off in `.github/workflows/rust.yml`. This plan doesn't change CI.

## Chunk 1: manifests and packaging

- **Metadata** for all three crates: `description`, `repository`, `readme`, `keywords`, `categories`, `documentation` (docs.rs), and `rust-version = "1.95"` (the pinned toolchain, the only version that has been tested). The sys crate already has some of these.
- **Versions:** `xplm-oxide-sys` becomes `0.1.0`, and the root crate's dependency on it becomes `version = "0.1.0"`. The other two stay at `0.1.0`.
- **An `include` list for `xplm-oxide`:** `src/`, `build.rs`, `README.md`, `CHANGELOG.md` and the two licence files. The examples are left out; cargo drops their `[[example]]` targets from the packaged manifest with a warning, which is expected.
- **`xplm-oxide-macro`:** add `README.md` (short: what the macro does, with a link to the root crate) and copies of `LICENSE-MIT` and `LICENSE-APACHE`, as the sys crate has.
- **docs.rs:** add `[package.metadata.docs.rs]` with `all-features = true` to the root crate. Labelling which feature each item needs (`doc_cfg`) is nightly-only; it's left out unless it can be checked locally.
- **`cdylib`:** remove it from the root `[lib]` so the library is `rlib` only. Then check that the examples, the test bench and `cargo xtask install` still build, since each example sets its own `crate-type`. If anything turns out to depend on it, stop and ask.
- **Check:** `cargo package --workspace --exclude cargo-xplm-install --exclude xtask` builds all three from their packaged copies. (It packages unpublished path dependencies together.) List the root package's files and check nothing unexpected is in it. Then run all the AGENTS.md checks.

## Chunk 2: READMEs and changelogs

- **Root README and `crates/cargo-xplm-install/README.md`:** depend on `xplm-oxide = "0.1"` instead of `git = …`, including the `imgui` and `default-features = false` snippets. Add crates.io and docs.rs badges. Say how to use the git version for unreleased changes.
- **`crates/xplm-oxide-sys/README.md`:** title it `xplm-oxide-sys`, say it's a fork of `xplm-sys`, and keep the credit to the original authors.
- **`crates/xplm-oxide-sys/CHANGELOG.md`:** head it "xplm-oxide-sys changelog". Make the 0.6.0 entries the 0.1.0 entry, with the date left for release day. Keep the old history under "xplm-sys (before the fork)".
- **New `CHANGELOG.md` for `xplm-oxide`:** one 0.1.0 entry summarising what's wrapped (pointing to `PROGRESS.md`), the features, `#[xplm_plugin]` and the `imgui` module. The macro crate's changes go in the same file, under the same version.
- **The crate-level docs (`src/lib.rs`):** check that the links to the book and the repository still work from docs.rs.

## Chunk 3: `RELEASING.md`

A new `RELEASING.md` at the repository root, for every release, not just 0.1.0. `CONTRIBUTING.md` and `AGENTS.md` link to it. It is a list of commands for the user, each with what it does, whether it can be undone, and what to check afterwards:

1. **First time only:** a crates.io account, an API token scoped to `publish-new` and `publish-update`, and `cargo login`.
2. **Choose the versions:** which crates changed since the last release, and what semver bump each needs (0.x: a breaking change bumps the minor version). A crate that didn't change isn't republished, but a dependent's version requirement is raised if it needs the new one. Bumping `xplm-oxide-sys` means updating the root crate's dependency on it, and the same for the macro crate.
3. **Before:** the latest plan's in-sim checklist has passed; `git status` is clean on `master`; the CHANGELOGs have their versions and dates in place of `Unreleased`; all the AGENTS.md checks pass; `cargo package` for the crates being released (as in chunk 1) passes.
4. **Publish in dependency order,** waiting for each to show up on crates.io: `xplm-oxide-sys`, then `xplm-oxide-macro`, then `xplm-oxide`. Do `--dry-run` first each time. A published version can't be removed: `cargo yank` only stops new projects from picking it up.
5. **Tag:** `git tag vX.Y.Z` (the `xplm-oxide` version) and `git push origin vX.Y.Z`.
6. **After:** check the docs.rs build for each crate released, including the `imgui` module. Make a new empty `## Unreleased` heading in each CHANGELOG. Tell the book's agent about anything it needs to change.
7. **If it goes wrong:** a broken release is yanked (`cargo yank --version X.Y.Z <crate>`) and fixed with a new patch version; what to do if publishing stops halfway through the order.

## Release results (2026-12-15)

- **Published:** `dev` merged into `master` (pull request #12, merge commit); all three crates published from `master` at 0.1.0; tag `v0.1.0`.
- **Problem on the way:** `cargo publish -p xplm-oxide` refused to run, because `include = ["/src/**"]` matched Finder's `src/.DS_Store` files. `include` overrides `.gitignore`, so cargo packaged them and saw them as uncommitted. For 0.1.0, the user deleted them and published straight away; the published package has only the files checked in chunk 1. Fixed afterwards on `dev`: `include` now lists `/src/**/*.rs`.
- **docs.rs:** all three built, and `xplm-oxide` documents the `imgui` module (`ImguiWindow`).
- **crates.io:** the README renders, and crates.io rewrote every relative link to `https://github.com/inner-marker/xplm-oxide/blob/HEAD/…`. Each one points at a file that exists on `master`.
- **A fresh project** with `xplm-oxide = "0.1"` from crates.io builds the README's quick start into a `cdylib` (macOS).
- **After the release:** new empty `## Unreleased` headings in both changelogs; `dev` fast-forwarded to `master`.

## Not in this plan

- Publishing the install tool (decision 1).
- Turning the CI tag trigger back on.
- The book. See the notes below.

## Notes for the book

- **Released 2026-12-15:** `xplm-oxide` 0.1.0, `xplm-oxide-macro` 0.1.0 and `xplm-oxide-sys` 0.1.0 are on crates.io.
- Change the setup chapter to depend on `xplm-oxide = "0.1"`, not `git = …`. The `imgui` and `default-features = false` snippets change the same way.
- Link to the docs.rs API reference: <https://docs.rs/xplm-oxide>.
- The install tool is still installed from git: `cargo install --git https://github.com/inner-marker/xplm-oxide cargo-xplm-install`, as now.
