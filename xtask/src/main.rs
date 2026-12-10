//! Repository tasks, run as `cargo xtask <task>` (the alias is in `.cargo/config.toml`).
//!
//! ```text
//! cargo xtask install                                      # list the examples
//! cargo xtask install ex1_bare_bones                       # debug build, installed into X-Plane
//! cargo xtask install ex1_bare_bones --release             # optimized build
//! cargo xtask install --all --release --out-dir dist       # every example, bundled (CI)
//! ```
//!
//! The work is done by the `cargo-xplm-install` library, the same code as `cargo xplm-install`
//! for users' plugins. This adds the examples' conventions: they are examples of the root
//! package, and an example's assets are in `examples/<name>_assets/`.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use cargo_xplm_install::{
    BuildOptions, Destination, Error, Platform, PluginTarget, build, install, plugin_examples,
};
use clap::{Args, Parser};

/// The package the examples belong to.
const EXAMPLES_PACKAGE: &str = "xplm-oxide";

/// The tasks.
#[derive(Parser)]
#[command(name = "cargo xtask", bin_name = "cargo xtask")]
enum Task {
    /// Build example plugins and install them into X-Plane (or an output folder).
    Install(InstallArgs),
}

/// The options of `cargo xtask install`.
#[derive(Args)]
struct InstallArgs {
    /// The example to build (omit it to list the examples).
    example: Option<String>,

    /// Build every example.
    #[arg(long, conflicts_with = "example")]
    all: bool,

    /// Build with the optimized release profile.
    #[arg(long)]
    release: bool,

    // `help` rather than doc comments here and below: the text is shown as is in `--help`, so
    // it has no backticks (which Clippy's `doc_markdown` wants around names) and uses `<name>`
    // (which rustdoc reads as an HTML tag).
    #[arg(long, help = "macOS only: build an arm64 + x86_64 universal plugin")]
    universal: bool,

    #[arg(
        long,
        value_name = "PATH",
        conflicts_with = "out_dir",
        help = "The X-Plane folder (default: $XPLANE_DIR, the X-Plane installer's list, then \
                ~/X-Plane 12)"
    )]
    xplane: Option<PathBuf>,

    #[arg(
        long,
        value_name = "PATH",
        help = "Write <name>/<platform>/<name>.xpl under PATH instead of installing into X-Plane"
    )]
    out_dir: Option<PathBuf>,
}

fn main() -> ExitCode {
    let Task::Install(args) = Task::parse();
    match install_examples(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}

/// Lists the examples, or builds and installs the ones asked for.
fn install_examples(args: &InstallArgs) -> Result<(), Error> {
    let manifest = workspace_manifest();
    let available = plugin_examples(Some(&manifest), Some(EXAMPLES_PACKAGE))?;

    let names = if args.all {
        available
    } else if let Some(example) = &args.example {
        let name = example_name(example);
        if !available.iter().any(|known| known == name) {
            print_examples(&available);
            return Err(Error::ExampleNotFound {
                package: EXAMPLES_PACKAGE.to_owned(),
                example: name.to_owned(),
            });
        }
        vec![name.to_owned()]
    } else {
        print_examples(&available);
        return Ok(());
    };

    let platform = Platform::current().ok_or(Error::UnsupportedPlatform)?;
    let destination = Destination::choose(args.xplane.clone(), args.out_dir.clone())?;
    println!("{destination}");

    for name in names {
        let options = build_options(&manifest, &name, args);
        let mut plugin = build(&options, platform)?;
        plugin.assets = example_assets(&manifest, &name);
        let installed = install(&plugin, &destination.plugins_dir(), platform)?;
        println!("\n{installed}\n");
    }
    if let Some(note) = destination.after_install_note() {
        println!("{note}");
    }
    Ok(())
}

/// The workspace's `Cargo.toml`: the folder above this crate's.
fn workspace_manifest() -> PathBuf {
    let xtask_folder = Path::new(env!("CARGO_MANIFEST_DIR"));
    xtask_folder
        .parent()
        .unwrap_or(xtask_folder)
        .join("Cargo.toml")
}

/// The example's name, accepting the file name too (`ex7_menus.rs`, as tab completion gives it).
fn example_name(argument: &str) -> &str {
    argument.strip_suffix(".rs").unwrap_or(argument)
}

/// How to build one example. Its `required-features` are added by the library.
fn build_options(manifest: &Path, name: &str, args: &InstallArgs) -> BuildOptions {
    BuildOptions {
        manifest_path: Some(manifest.to_path_buf()),
        package: Some(EXAMPLES_PACKAGE.to_owned()),
        target: PluginTarget::Example(name.to_owned()),
        release: args.release,
        features: Vec::new(),
        no_default_features: false,
        universal: args.universal,
    }
}

/// The example's assets folder, `examples/<name>_assets/`, if it has one.
fn example_assets(manifest: &Path, name: &str) -> Option<PathBuf> {
    let folder = manifest
        .parent()?
        .join("examples")
        .join(format!("{name}_assets"));
    folder.is_dir().then_some(folder)
}

/// Prints the examples that can be installed.
fn print_examples(names: &[String]) {
    println!("Available examples:");
    for name in names {
        println!("  {name}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn example_name_accepts_the_file_name() {
        assert_eq!(example_name("ex7_menus.rs"), "ex7_menus");
        assert_eq!(example_name("ex7_menus"), "ex7_menus");
    }

    #[test]
    fn examples_with_an_assets_folder_get_it() {
        let manifest = workspace_manifest();
        let assets = example_assets(&manifest, "ex13_instances");
        assert_eq!(
            assets,
            Some(
                manifest
                    .with_file_name("examples")
                    .join("ex13_instances_assets")
            )
        );
        assert_eq!(example_assets(&manifest, "ex1_bare_bones"), None);
    }
}
