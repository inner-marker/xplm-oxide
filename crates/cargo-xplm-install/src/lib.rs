//! Build an X-Plane plugin written with `xplm-oxide` and install it into X-Plane.
//!
//! This library is the shared implementation behind the `cargo xplm-install` command (users'
//! plugins) and this repository's `cargo xtask` (its examples). The steps are separate so each
//! caller can fill in its own conventions:
//!
//! 1. [`find_xplane`]: which X-Plane folder to install into ([`xplane`] has the search order);
//! 2. [`build`]: run `cargo build` and find the built library ([`builder`]);
//! 3. [`install()`]: copy it into a plugins folder in X-Plane's layout, with its assets
//!    ([`install`](mod@install) has the layout).
//!
//! The tool builds for the platform it runs on; there's no cross-compiling.
//!
//! Working name (plan 25): the published name is still to be decided.

pub mod builder;
pub mod error;
pub mod install;
pub mod platform;
pub mod xplane;

#[cfg(test)]
mod test_support;

pub use builder::{BuildOptions, BuiltPlugin, PluginTarget, build, plugin_examples};
pub use error::Error;
pub use install::{Destination, Installed, install};
pub use platform::Platform;
pub use xplane::{SearchPlaces, XPlaneFolder, XPlaneSource, find_xplane};
