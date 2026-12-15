# Contributing

Thanks for your interest in XPLM Oxide. The rules for code, documentation, tests and git are in [AGENTS.md](AGENTS.md): they're written for AI agents, and apply to people too. Contributions are licensed as described in the [README](README.md#contribution).

## Setting up a new computer

Do these once, before starting work on a new machine.

### 1. Tools

| Tool | Why | How |
|---|---|---|
| **Rust** (via `rustup`) | Building. The exact toolchain, with `clippy` and `rustfmt`, is pinned in `rust-toolchain.toml` and installs itself the first time you run `cargo`. | <https://rustup.rs> |
| **A C/C++ compiler and libclang** | `bindgen` (in `xplm-oxide-sys`) needs libclang to read the SDK headers; `dear-imgui-rs` compiles Dear ImGui from source. | macOS: `xcode-select --install`. Linux: `sudo apt install build-essential libclang-dev` (or your distribution's equivalent). Windows: Visual Studio Build Tools (C++) and LLVM, then set `LIBCLANG_PATH` to LLVM's `bin` folder (e.g. `C:\Program Files\LLVM\bin`). |
| **Python 3** | The scripts in `scripts/` (generating test assets, checking a plugin's exports and minimum X-Plane). Standard library only. Installing the examples is done in Rust, with `cargo xtask install`. | Usually installed already; otherwise <https://www.python.org> |
| **cargo-deny** | The licence and advisory check, when dependencies change. | `cargo install cargo-deny --locked` |
| **X-Plane 12** (12.4.4 or newer) | Running the examples and the in-sim test bench. | <https://www.x-plane.com> |

For the macOS universal build (`cargo xtask install --universal`), also run `rustup target add x86_64-apple-darwin`.

### 2. Files to copy from X-Plane

Two reference files belong to X-Plane, so they aren't in the repository (they're in `.gitignore`). Copy them into the **repository root** from your X-Plane folder, and copy them again after an X-Plane update:

| File | From | Used for |
|---|---|---|
| `DataRefs.txt` | `X-Plane 12/Resources/plugins/DataRefs.txt` | Dataref names, types, units and writability |
| `Commands.txt` | `X-Plane 12/Resources/plugins/Commands.txt` | Command names and descriptions |

```sh
cp "$HOME/X-Plane 12/Resources/plugins/DataRefs.txt" "$HOME/X-Plane 12/Resources/plugins/Commands.txt" .
```

(Change the path if X-Plane is somewhere else.)

### 3. Point the install tool at X-Plane

`cargo xtask install` (see [xtask/README.md](xtask/README.md)) looks for X-Plane in the `--xplane PATH` flag, then the `XPLANE_DIR` environment variable, then the X-Plane installer's list of installs (`x-plane_install_12.txt`), then `~/X-Plane 12` (`C:\X-Plane 12` on Windows), and prints which folder it chose. If it picks the wrong one, set `XPLANE_DIR` (for example in your shell profile), or pass `--xplane PATH` each time.

With no scope flag it asks where to install (globally, an aircraft or a scenery package); `--global` skips the question. Your recent choices are kept outside the repository, in your OS's config folder (see [Recent targets](crates/cargo-xplm-install/README.md#recent-targets)).

### 4. Git identity

Commits are public. To keep your email address private, use your GitHub noreply address (GitHub → Settings → Emails) in this repository:

```sh
git config user.email "<id>+<username>@users.noreply.github.com"
```

### 5. Check that it all works

```sh
cargo build --examples --all-features
cargo test --workspace --all-features
cargo xtask install ex0_testbench --global
```

On Linux, run the tests with `RUSTFLAGS="-C relro-level=partial" cargo test --workspace --all-features`, as CI does. Without it, the test binaries stop before any test runs (`undefined symbol: XPLMDebugString`), because rustc's default makes the loader look up every X-Plane function at startup. The comment on Linux in `build.rs` explains why.

Then start X-Plane and run **Plugins → XPLM Oxide Test Bench → Run all tests**. See [docs/testbench.md](docs/testbench.md).

## Updating the vendored SDK

After replacing the files in `crates/xplm-oxide-sys/SDK`, run `cargo clean -p xplm-oxide-sys` before building. The headers in Laminar's zip keep their release dates, which are usually older than your last build, so Cargo (which compares file times) wouldn't regenerate the bindings, and the build would quietly use the old ones.

## Releasing

Publishing to crates.io, step by step (versions, changelogs, the order to publish in, tagging, and what to do if it goes wrong): [RELEASING.md](RELEASING.md).

## Reporting security problems

See [SECURITY.md](SECURITY.md). Please don't open a public issue for a vulnerability.
