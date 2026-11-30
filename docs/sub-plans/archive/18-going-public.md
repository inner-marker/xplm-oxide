# Going public

From the task list in [TODO.md](../../TODO.md) ("Make the repository public").

**Status: done** (2026-11-30). The public repository has one commit; this repository's history is kept privately as `xplm-oxide-archive`. CI stays off until the billing page confirms it's free (a TODO).

## Why

The repository is private. Making it public opens it to users and contributors, and (we believe) lets CI run again: GitHub Actions minutes and artifact storage are free for public repositories, and CI is off at the moment because of the artifact storage limit. Check the current GitHub billing page before relying on that.

## What a check of the tree and the whole history found (2026-11-30)

- **No secrets** (keys, tokens, passwords) in any commit.
- **Licences are in order:**
  - The vendored SDK (`crates/xplm-oxide-sys/SDK/`: headers, libraries for all three platforms, Delphi files, documentation) all comes from Laminar's SDK zip. `SDK/license.txt` allows redistribution, keeping the notice, which we do.
  - The `xplm-sys` fork keeps its original copyright line, and the README credits its authors.
  - The generated assets (the giant, the sounds, the icons) are ours, and `cargo deny` passes for the dependencies.
- **Not ours to publish:** `DataRefs.txt` and `Commands.txt`, at the root, are X-Plane's own files (from `Resources/plugins/`), and the SDK licence doesn't cover them.
- **The SDK licence forbids** using the names X-Plane or Laminar Research to endorse the project. The README doesn't yet say the project isn't affiliated with Laminar.
- **The history has personal information:** a macOS username in old paths, a full name in old `authors` and copyright lines, and a personal email as the author of most commits. `DataRefs.txt` and `Commands.txt` are in the history too.

## Decisions (2026-11-30)

1. **A fresh public repository**, made from the cleaned tree in one initial commit with a GitHub noreply email. This private repository stays as the full-history archive.
2. **The SDK's Linux libraries and documentation stay:** they come from Laminar's SDK zip, so the SDK licence covers them.
3. **`DataRefs.txt` and `Commands.txt` are untracked and ignored**, kept locally as a reference.
4. **The new repository is called `xplm-oxide`**; this one is renamed `xplm-oxide-archive` first, so the `repository` URLs in the manifests stay the same.
5. **Old Releases, PRs, issues and Actions history stay with the archive.**
6. **Added at approval:** instructions for setting up a new computer, including which files to copy in from X-Plane (`CONTRIBUTING.md`).

## Steps

### On `dev` (me), then merged into `master`

1. `.gitignore`: add `DataRefs.txt` and `Commands.txt`. (Untracking them needs `git rm --cached`, which you run.)
2. `AGENTS.md`: say where those two files come from (X-Plane's `Resources/plugins/` folder) and that they're ignored, not checked in.
3. README:
   - add a notice: not affiliated with or endorsed by Laminar Research, and X-Plane is their trademark;
   - add a link to `SECURITY.md`.
4. `SECURITY.md` (new): report vulnerabilities through GitHub's private vulnerability reporting, not in public issues.
5. `crates/xplm-oxide-sys/Cargo.toml`: `license = "MIT/Apache-2.0"` becomes `"MIT OR Apache-2.0"` (the old slash form is deprecated).
6. Check the tree again for personal information, secrets and unlicensed files, and run the full checks.

### The new repository (you, on GitHub and in the terminal; I'll give each command with an explanation)

7. Rename this repository (e.g. `xplm-oxide-archive`), keeping it private.
8. Create a new, empty, public `xplm-oxide`: no README, licence or `.gitignore` from GitHub, so the first push is clean.
9. Export `master` to a new folder (`git archive`, so no history comes with it), start a new repository there, and make one commit using your noreply email. Push `master`, then create `dev` from it and push that too.
10. Point your working folder at the new repository, or clone it fresh.

### GitHub settings on the new repository (you)

11. Rulesets: `master` requires a PR, with no force pushes or deletion; `dev` has no force pushes or deletion.
12. Security: secret scanning with push protection, Dependabot alerts, and private vulnerability reporting.
13. Actions: require approval for workflows on PRs from outside contributors; workflow permissions read-only by default. Re-enable CI once the billing page confirms storage is free.
14. Account: "Keep my email private" and "Block command line pushes that expose my email". Set `git config user.email` to the noreply address in the new repository.

## As built (steps 1–6)

- `.gitignore`: `DataRefs.txt` and `Commands.txt`, with a comment saying why.
- **`CONTRIBUTING.md`** (new): setting up a new computer:
  - the tools (rustup, a C/C++ compiler and libclang per platform, Python 3, cargo-deny, X-Plane 12.4.4+);
  - the two files to copy in from X-Plane, with a `cp` line;
  - `XPLANE_DIR`;
  - a noreply git email;
  - a first build, test and test bench run.
- **`SECURITY.md`** (new): private vulnerability reporting; X-Plane's own bugs go to Laminar.
- README: the non-affiliation and trademark notice in the licence section; links to `CONTRIBUTING.md` and `SECURITY.md`.
- `AGENTS.md`: links to the setup section; says where `DataRefs.txt` and `Commands.txt` come from, and to ask the user if they're missing.
- `xplm-oxide-sys`: `license = "MIT OR Apache-2.0"`.
- **Scan of everything that would be published** (tracked files plus the new ones, minus the two X-Plane files): no username, name, email or home path, and no secrets.
- Checks: fmt, clippy, docs, `cargo deny` and `cargo package -p xplm-oxide-sys` pass.

## In-sim checklist

None: nothing here changes the code.

## The new repository (2026-11-30)

- Steps 7–14 done.
- **Slip, fixed:** `master` was exported before the plan 18 commit had reached it, so the first public commit included `DataRefs.txt` and `Commands.txt` and lacked steps 1–6. The commit was amended (the two files untracked, the plan 18 files added) and force-pushed to both branches, with the rulesets disabled for the push and then re-enabled. The replaced commit isn't on any branch.
- **Lesson:** check that `origin/master` has every commit you mean to publish (`git log origin/master`) before `git archive`.
