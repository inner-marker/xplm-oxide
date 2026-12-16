//! Build an X-Plane plugin written with `xplm-oxide` and install it into X-Plane.
//!
//! This library is the shared implementation behind the `cargo xplm install` command (users'
//! plugins) and this repository's `cargo xtask` (its examples). The steps are separate so each
//! caller can fill in its own conventions:
//!
//! 1. [`Destination::choose`]: which X-Plane folder ([`xplane`] has the search order) and where
//!    in it ([`scope`]: globally, an aircraft or a scenery package), asking with the
//!    [`picker`] when the command line doesn't say and there's a terminal;
//! 2. [`build`]: run `cargo build` and find the built library ([`builder`]);
//! 3. [`install()`]: copy it into a plugins folder in X-Plane's layout, with its assets
//!    ([`install`](mod@install) has the layout);
//! 4. [`Destination::remember`]: add the target to the [`recent`] ones the picker shows first.
//!
//! The tool builds for the platform it runs on; there's no cross-compiling.
//!
//! **This library is meant for the `cargo-xplm` binary and the `xplm-oxide` repository's
//! `xtask`, and may change in any release.** Semver covers the command line and the
//! `[package.metadata.xplm]` settings, not this API.

pub mod builder;
pub mod destination;
pub mod error;
pub mod install;
pub mod picker;
pub mod platform;
pub mod recent;
pub mod scope;
pub mod xplane;

#[cfg(test)]
mod test_support;

pub use builder::{BuildOptions, BuiltPlugin, PluginTarget, build, plugin_examples};
pub use destination::{Destination, DestinationArgs};
pub use error::Error;
pub use install::{Installed, install};
pub use platform::Platform;
pub use scope::Scope;
pub use xplane::{SearchPlaces, XPlaneFolder, XPlaneSource, find_xplane};
