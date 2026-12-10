//! `cargo xplm-install`: build the plugin in the current package and install it into X-Plane.
//!
//! ```text
//! cargo xplm-install                       # debug build, installed into Resources/plugins/
//! cargo xplm-install --release             # optimized build
//! cargo xplm-install --example demo        # an example built as a cdylib
//! cargo xplm-install --out-dir dist        # write the plugin folder under dist/ instead
//! ```
//!
//! Cargo runs a subcommand `cargo-<name>` as `cargo-<name> <name> <args>`, so the first argument
//! is the subcommand's own name; the `Cargo` enum below accepts it.

use std::path::PathBuf;
use std::process::ExitCode;

use cargo_xplm_install::{
    BuildOptions, Error, Platform, PluginTarget, SearchPlaces, XPlaneFolder, build, find_xplane,
    install,
};
use clap::{Args, Parser};

/// The command line as cargo passes it: `cargo-xplm-install xplm-install <args>`.
#[derive(Parser)]
#[command(name = "cargo", bin_name = "cargo")]
enum Cargo {
    /// Build an X-Plane plugin and install it into X-Plane.
    #[command(name = "xplm-install", version)]
    XplmInstall(InstallArgs),
}

/// The options of `cargo xplm-install`.
#[derive(Args)]
struct InstallArgs {
    /// The package to build, in a workspace (default: the one in the current folder).
    #[arg(short, long, value_name = "NAME")]
    package: Option<String>,

    /// Path to the package's Cargo.toml.
    #[arg(long, value_name = "PATH")]
    manifest_path: Option<PathBuf>,

    /// Build this example (a cdylib) instead of the package's library.
    #[arg(long, value_name = "NAME")]
    example: Option<String>,

    /// Build with the optimized release profile.
    #[arg(long)]
    release: bool,

    /// Features to turn on (comma-separated, or the flag repeated).
    #[arg(short = 'F', long, value_name = "FEATURES", value_delimiter = ',')]
    features: Vec<String>,

    /// Don't turn on the package's default features.
    #[arg(long)]
    no_default_features: bool,

    // `help` rather than a doc comment: the text is shown as is in `--help`, so it has no
    // backticks (which Clippy's `doc_markdown` would want around the names).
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

    /// Write <name>/<platform>/<name>.xpl under PATH instead of installing into X-Plane.
    #[arg(long, value_name = "PATH")]
    out_dir: Option<PathBuf>,
}

fn main() -> ExitCode {
    let Cargo::XplmInstall(args) = Cargo::parse();
    match run(args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}

/// Finds the destination, builds the plugin and installs it.
fn run(args: InstallArgs) -> Result<(), Error> {
    let platform = Platform::current().ok_or(Error::UnsupportedPlatform)?;

    // Find X-Plane before building, so a wrong folder is reported before a long build.
    let xplane = match &args.out_dir {
        Some(_) => None,
        None => Some(find_xplane(&SearchPlaces::from_system(
            args.xplane.clone(),
        ))?),
    };
    if let Some(XPlaneFolder { path, source }) = &xplane {
        println!("X-Plane: {} (from {source})", path.display());
    }
    let plugins_dir = match (&xplane, &args.out_dir) {
        (Some(xplane), _) => xplane.plugins_dir(),
        (None, Some(out_dir)) => out_dir.clone(),
        (None, None) => return Err(Error::XPlaneNotFound { tried: Vec::new() }),
    };

    let plugin = build(&build_options(args), platform)?;
    let installed = install(&plugin, &plugins_dir, platform)?;

    println!(
        "\nInstalled {} as:\n  {}",
        plugin.name,
        installed.xpl.display()
    );
    if let Some(assets) = &installed.assets {
        println!("Copied its assets to:\n  {}", assets.display());
    }
    if xplane.is_some() {
        println!(
            "Restart X-Plane to load it (or reload plugins in a running X-Plane, e.g. with \
             reload_this_plugin)."
        );
    }
    Ok(())
}

/// The build part of the command line.
fn build_options(args: InstallArgs) -> BuildOptions {
    BuildOptions {
        manifest_path: args.manifest_path,
        package: args.package,
        target: args
            .example
            .map_or(PluginTarget::Lib, PluginTarget::Example),
        release: args.release,
        features: args.features,
        no_default_features: args.no_default_features,
        universal: args.universal,
    }
}
