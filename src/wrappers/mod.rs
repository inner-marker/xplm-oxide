//! Wrappers for XPLM C Headers.
//!
//! This module contains Rust wrappers for the XPLM C headers, organized into submodules based on
//! the organizatin of the X-Plane SDK.
//!
//! Note that not all functionality of all C Headers will be implimented by this crate. Many legacy (deprecated)
//! functions and types will be left out.

/// Defines a Rust enum for a C enum, with `as_raw`, `from_raw` and an `ALL` list of variants.
///
/// Each variant is written `Name = raw_value`, where `raw_value` is a const expression of the raw
/// type (usually the bindgen constant with `.cast_signed()`).
///
/// A variant from a newer SDK level is gated with `#[cfg(feature = "xplm4N0")]`, written after
/// its doc comment. The macro repeats that `cfg` on the variant's entries in `ALL`, `as_raw` and
/// `from_raw`, so they disappear together. Only doc comments and `cfg` are accepted on variants.
macro_rules! raw_enum {
    (
        $(#[$meta:meta])*
        $vis:vis enum $name:ident: $raw_ty:ty {
            $(
                $(#[doc = $doc:literal])*
                $(#[cfg($cfg:meta)])*
                $variant:ident = $raw:expr
            ),+ $(,)?
        }
    ) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        $vis enum $name {
            $( $(#[doc = $doc])* $(#[cfg($cfg)])* $variant ),+
        }

        impl $name {
            /// Every variant, in declaration order.
            pub const ALL: &'static [Self] = &[$( $(#[cfg($cfg)])* Self::$variant ),+];

            /// The raw XPLM value.
            #[must_use]
            pub const fn as_raw(self) -> $raw_ty {
                match self {
                    $( $(#[cfg($cfg)])* Self::$variant => $raw ),+
                }
            }

            /// The variant for a raw XPLM value, or `None` if this SDK version doesn't define it
            /// (or this build's features leave it out).
            #[must_use]
            pub const fn from_raw(raw: $raw_ty) -> Option<Self> {
                $(
                    $(#[cfg($cfg)])*
                    if raw == $raw {
                        return Some(Self::$variant);
                    }
                )+
                None
            }
        }
    };
}

pub mod xplmwrap_camera;
pub mod xplmwrap_data_access;
pub mod xplmwrap_defs;
pub mod xplmwrap_display;
pub mod xplmwrap_graphics;
pub mod xplmwrap_instance;
pub mod xplmwrap_map;
pub mod xplmwrap_menus;
pub mod xplmwrap_navigation;
// Panel Graphics is new in XPLM 4.4.
#[cfg(feature = "xplm440")]
pub mod xplmwrap_panel_graphics;
pub mod xplmwrap_planes;
pub mod xplmwrap_plugin;
pub mod xplmwrap_processing;
pub mod xplmwrap_scenery;
pub mod xplmwrap_sound;
pub mod xplmwrap_standard_widgets;
pub mod xplmwrap_utilities;
pub mod xplmwrap_weather;
pub mod xplmwrap_widget_defs;
pub mod xplmwrap_widget_utils;
pub mod xplmwrap_widgets;

pub use xplmwrap_camera::*;
pub use xplmwrap_data_access::*;
pub use xplmwrap_defs::*;
pub use xplmwrap_display::*;
pub use xplmwrap_graphics::*;
pub use xplmwrap_instance::*;
pub use xplmwrap_map::*;
pub use xplmwrap_menus::*;
pub use xplmwrap_navigation::*;
#[cfg(feature = "xplm440")]
pub use xplmwrap_panel_graphics::*;
pub use xplmwrap_planes::*;
pub use xplmwrap_plugin::*;
pub use xplmwrap_processing::*;
pub use xplmwrap_scenery::*;
pub use xplmwrap_sound::*;
pub use xplmwrap_standard_widgets::*;
pub use xplmwrap_utilities::*;
pub use xplmwrap_weather::*;
pub use xplmwrap_widget_defs::*;
pub use xplmwrap_widgets::*;
