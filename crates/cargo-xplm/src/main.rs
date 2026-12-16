//! `cargo xplm`: tools for X-Plane plugins written with `xplm-oxide`.
//!
//! `cargo xplm install` builds the plugin in the current package and installs it into X-Plane:
//!
//! ```text
//! cargo xplm install                       # debug build; the picker asks where to install
//! cargo xplm install --release --global    # optimized build, into Resources/plugins/
//! cargo xplm install --aircraft "Laminar Research/Cessna 172 SP"
//! cargo xplm install --scenery "KSEA Demo"
//! cargo xplm install --example demo        # an example built as a cdylib
//! cargo xplm install --out-dir dist        # write the plugin folder under dist/ instead
//! ```
//!
//! Without a scope flag and without a terminal (CI, scripts), it installs globally. `cargo xplm`
//! on its own prints help; it never installs.
//!
//! Cargo runs a subcommand `cargo-<name>` as `cargo-<name> <name> <args>`, so the first argument
//! is the subcommand's own name; the `Cargo` enum below accepts it.

use std::path::PathBuf;
use std::process::ExitCode;

use cargo_xplm::{
    BuildOptions, Destination, DestinationArgs, Error, Platform, PluginTarget, build, install,
};
use clap::{Args, Parser, Subcommand};

/// The command line as cargo passes it: `cargo-xplm xplm <subcommand> <args>`.
#[derive(Parser)]
#[command(
    name = "cargo",
    bin_name = "cargo",
    about = "Cargo subcommand: run it as `cargo xplm`"
)]
enum Cargo {
    /// Tools for X-Plane plugins written with xplm-oxide.
    #[command(name = "xplm", version, arg_required_else_help = true)]
    Xplm(XplmArgs),
}

/// `cargo xplm`: one subcommand is required, so a bare `cargo xplm` prints help.
#[derive(Args)]
struct XplmArgs {
    /// What to do.
    #[command(subcommand)]
    command: XplmCommand,
}

/// The subcommands of `cargo xplm`.
#[derive(Subcommand)]
enum XplmCommand {
    /// Build an X-Plane plugin and install it into X-Plane.
    Install(InstallArgs),
}

/// The options of `cargo xplm install`.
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
    // backticks (which Clippy's `doc_markdown` wants around names).
    #[arg(long, help = "macOS only: build an arm64 + x86_64 universal plugin")]
    universal: bool,

    /// Where to install (`--xplane`, `--out-dir`, the scope flags, `--exact`).
    #[command(flatten)]
    destination: DestinationArgs,
}

fn main() -> ExitCode {
    let Cargo::Xplm(XplmArgs {
        command: XplmCommand::Install(args),
    }) = Cargo::parse();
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

    // Chosen before building, so a wrong X-Plane folder is reported before a long build.
    let destination = Destination::choose(&args.destination)?;
    println!("{destination}");

    let plugin = build(&build_options(args), platform)?;
    let installed = install(&plugin, &destination.plugins_dir(), platform)?;
    destination.remember();

    println!("\n{installed}");
    if let Some(note) = destination.after_install_note() {
        println!("{note}");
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

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;
    use clap::error::ErrorKind;

    #[test]
    fn command_line_is_well_formed() {
        Cargo::command().debug_assert();
    }

    #[test]
    fn bare_cargo_xplm_prints_help() {
        let error = Cargo::try_parse_from(["cargo", "xplm"]).err().unwrap();
        assert_eq!(
            error.kind(),
            ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand
        );
    }

    #[test]
    fn install_takes_the_old_options() {
        let parsed =
            Cargo::try_parse_from(["cargo", "xplm", "install", "--release", "--global"]).unwrap();
        let Cargo::Xplm(XplmArgs {
            command: XplmCommand::Install(args),
        }) = parsed;
        assert!(args.release);
        assert!(args.destination.global);
    }
}
