# Releasing

How to publish a new version of the crates to [crates.io](https://crates.io). A person runs these steps; agents only prepare them (see [AGENTS.md](AGENTS.md)).

**A published version can't be deleted or replaced.** `cargo yank` only stops new projects from choosing it, and the code stays downloadable. So every check below comes before the first `cargo publish`.

## What gets published

| Crate | Path | Depends on | Changelog |
|---|---|---|---|
| `xplm-oxide-sys` | `crates/xplm-oxide-sys` | — | [its own](crates/xplm-oxide-sys/CHANGELOG.md) |
| `xplm-oxide-macro` | `crates/xplm-oxide-macro` | — | [the root one](CHANGELOG.md) |
| `xplm-oxide` | the root | both of the above | [the root one](CHANGELOG.md) |
| `cargo-xplm` | `crates/cargo-xplm` | — (not the other three) | [its own](crates/cargo-xplm/CHANGELOG.md) |

- `xplm-oxide` and `xplm-oxide-macro` are released together, with the same version, and share the root changelog.
- `xplm-oxide-sys` has its own version. It's only released when it has changed (usually a new SDK).
- `cargo-xplm` (the `cargo xplm` subcommand) has its own version, and is released when it has changed. It doesn't depend on the other crates, so it can be published on its own, at any point. Semver covers its command line and `[package.metadata.xplm]` settings, not its library API.
- `xtask` isn't published (`publish = false`).

## First time only

1. Log in to crates.io with your GitHub account.
2. Under **Account Settings → API Tokens**, create a token with the scopes `publish-new` and `publish-update`. If you limit it to some crates, list the patterns `xplm-oxide*` and `cargo-xplm` (a token's scopes can't be changed later; make a new one). Give it an expiry date.
3. Store it on this computer:

   ```sh
   cargo login
   ```

   Paste the token when asked. It's saved in `~/.cargo/credentials.toml`. To remove it, run `cargo logout`, and revoke the token on crates.io.

## 1. Choose the versions

The crates are pre-1.0, so:

- **A breaking change** (anything that can stop a user's plugin from compiling: a renamed or removed item, a changed signature, a new required feature) raises the **minor** version: 0.1.3 → 0.2.0.
- **Anything else** (new API, fixes, docs) raises the **patch** version: 0.1.3 → 0.1.4.

For each crate, read its changelog's `Unreleased` section and `git log` since its last tag (`git log v0.1.0..HEAD --oneline -- crates/xplm-oxide-sys`, and the same for the others; `cargo-xplm`'s tags are `cargo-xplm-vX.Y.Z`).

- **Bumping `xplm-oxide-sys`:** set its `version` in `crates/xplm-oxide-sys/Cargo.toml`, and the `version` of the `xplm-oxide-sys` dependency in the root `Cargo.toml`.
- **Bumping `xplm-oxide` and the macro:** set `version` in the root `Cargo.toml` and `crates/xplm-oxide-macro/Cargo.toml`, and the `version` of the `xplm-oxide-macro` dependency in the root `Cargo.toml`.
- **Bumping `cargo-xplm`:** set `version` in `crates/cargo-xplm/Cargo.toml`. Nothing else refers to its version (`xtask` uses it by path).
- A crate that hasn't changed keeps its version and isn't published again.

## 2. Prepare the release

On `dev`:

1. **Changelogs:** rename `## Unreleased` (or `## X.Y.Z - Unreleased`) to `## X.Y.Z - YYYY-MM-DD` with today's date, in each changelog being released.
2. **Versions:** as chosen in step 1. Run `cargo build` once, so `Cargo.lock` picks up the new versions.
3. **The latest plan's in-sim checklist has passed** (see [docs/TODO.md](docs/TODO.md)). Plans that are still open don't block a release, as long as what they changed has been checked in X-Plane.
4. **All the checks pass** (the list in [AGENTS.md](AGENTS.md#before-saying-a-task-is-done)), plus `cargo deny check`.
5. **Commit, push, and merge into `master`:** commit the version and changelog changes on `dev`, push, then open a pull request from `dev` into `master` and merge it. Then switch to `master` and update it:

   ```sh
   git switch master
   git pull origin master
   git status            # should say "nothing to commit, working tree clean"
   ```

   `git switch` changes the files in your working folder to `master`'s, and `git pull` downloads the merge. Neither changes anything on GitHub. Go back with `git switch dev`.

6. **The packages build on their own,** on `master`:

   ```sh
   cargo package --workspace --exclude xtask
   ```

   This builds each crate from the files that would be uploaded, using the local copies of the others, so it works before anything is published. It prints one "ignoring example" warning per example. That's expected: the examples stay in the repository. It changes nothing but `target/package/`. It comes after the commit because cargo refuses uncommitted changes (don't get around that with `--allow-dirty`). If it fails, fix the problem on `dev` and go through step 5 again.

## 3. Publish

Publish in dependency order: `xplm-oxide-sys`, then `xplm-oxide-macro`, then `xplm-oxide`. Skip a crate whose version didn't change. Do a dry run of each before publishing it:

```sh
cargo publish -p xplm-oxide-sys --dry-run
cargo publish -p xplm-oxide-sys
```

- `--dry-run` builds the package as crates.io would, and uploads nothing.
- Without it, the crate is uploaded to crates.io. **This can't be undone.**
- Check that the new version shows up on `https://crates.io/crates/xplm-oxide-sys` (cargo waits for it, which can take a minute) before you publish the next crate.

Then the same for the other two:

```sh
cargo publish -p xplm-oxide-macro --dry-run
cargo publish -p xplm-oxide-macro
cargo publish -p xplm-oxide --dry-run
cargo publish -p xplm-oxide
```

The dry run of `xplm-oxide` only works once the versions it depends on are on crates.io. That's why it comes last.

`cargo-xplm` depends on none of them, so it can go before, after or on its own:

```sh
cargo publish -p cargo-xplm --dry-run
cargo publish -p cargo-xplm
```

## 4. Tag the release

Tag the commit on `master` you published from, named after the `xplm-oxide` version:

```sh
git tag v0.1.0
git push origin v0.1.0
```

- The first command creates the tag on your computer.
- The second uploads it to GitHub.
- A tag that hasn't been pushed is removed with `git tag -d v0.1.0`.
- Don't move or delete a pushed tag; tag the next release instead.

If only `xplm-oxide-sys` was released, tag it as `xplm-oxide-sys-v0.1.1` instead. `cargo-xplm` always gets its own tag, `cargo-xplm-v0.1.0`, also when it's released with the others.

**CI is off** (manual runs only, since 2026-12-05; see `.github/workflows/rust.yml`), so the tag doesn't build anything yet. To attach plugin bundles to a GitHub release, run the workflow from the Actions tab once CI's tag trigger is back on.

## 5. After the release

1. **docs.rs:** within an hour or so, `https://docs.rs/crate/<crate>/<version>` shows whether the docs built. Check `xplm-oxide` has the `imgui` module. If a build failed, its log is on that page. Fix the problem in the next patch release.
2. **The crates.io page:** check that the README renders, and that its links to files in the repository (`PROGRESS.md`, `docs/…`) work.
3. **A fresh project:** in a new crate outside the repository, depend on the new version (`xplm-oxide = "0.1"`) and run `cargo build`. Use the README's Quick start. For `cargo-xplm`: `cargo install cargo-xplm`, then `cargo xplm --version` and a `cargo xplm install --out-dir dist` in that project.
4. **Changelogs:** add a new empty `## Unreleased` heading at the top of each changelog. Commit on `dev`.
5. **The book:** tell the XPLM Oxide Book's agent the new version and anything that changed for readers (the changelog entry is a good start).

## If something goes wrong

- **Publishing stopped partway** (e.g. `xplm-oxide-sys` is published but `xplm-oxide` failed): fix the problem and publish the rest. The published crates stay as they are. If the fix changes a crate that's already published, give it a new patch version and publish that.
- **"files in the working directory contain changes that were not yet committed":** cargo would upload a file that isn't committed. Commit it on `dev` if it belongs in the crate. If it's junk (Finder's `.DS_Store`, an editor backup), delete it, and make sure the crate's `include` list doesn't match it: `include` overrides `.gitignore`. Never pass `--allow-dirty`, which would publish the file.
- **A dry run fails:** nothing was uploaded. Fix it, run the checks again, and restart this step.
- **A published version is broken:** publish a fixed patch version, then yank the broken one:

  ```sh
  cargo yank --version 0.1.0 xplm-oxide
  ```

  Projects whose `Cargo.lock` already uses it keep working, and new projects skip it. Undo with `cargo yank --version 0.1.0 --undo xplm-oxide`.
- **`bindgen` doesn't compile** after a `cargo update -p …`, with `the trait bound syn::File: ParseQuote is not satisfied` in bindgen's `lib.rs`: bindgen accepts `syn` 2 or 3 and `prettyplease` 0.2 or 0.3, but `prettyplease` must use the same `syn` as bindgen, and a partial update can leave them mismatched. Check with `cargo tree -i syn -e build`, then line them up: `cargo update -p prettyplease --precise 0.3.0` if bindgen is on `syn` 3, or `--precise 0.2.37` if it's on `syn` 2. This only changes `Cargo.lock`. A fresh project resolves both to `syn` 3, so it doesn't affect people who depend on the crates.
- **A secret was published:** yanking doesn't remove it. Revoke the secret straight away, and follow [SECURITY.md](SECURITY.md).
