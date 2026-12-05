//! The arguments of `#[xplm_plugin(...)]`, parsed and checked at compile time.
//!
//! `name`, `signature` and `description` are string literals; `new` optionally names the
//! constructor. Every mistake becomes a compile error pointing at the argument, rather than a
//! plugin that X-Plane refuses to load.

use syn::parse::{Parse, ParseStream};
use syn::punctuated::Punctuated;
use syn::{Error, Expr, ExprLit, Lit, LitStr, Meta, MetaNameValue, Path, Token};

/// The size of each buffer X-Plane passes to `XPluginStart`, including the terminating NUL; the
/// strings must fit with one byte to spare.
const XPLANE_BUFFER: usize = 256;

/// An example of a good signature, for error messages.
const SIGNATURE_EXAMPLE: &str = "com.example.my_plugin";

/// The parsed arguments.
pub struct PluginArgs {
    pub name: LitStr,
    pub signature: LitStr,
    pub description: LitStr,
    /// The constructor, from `new = path`; `None` means `Default::default`.
    pub new: Option<Path>,
}

/// The arguments as they're found, before checking that the required ones are there.
#[derive(Default)]
struct Found {
    name: Option<LitStr>,
    signature: Option<LitStr>,
    description: Option<LitStr>,
    new: Option<Path>,
}

impl Parse for PluginArgs {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        // Errors about a missing argument point at the attribute's arguments as a whole.
        let span = input.span();
        let metas = Punctuated::<Meta, Token![,]>::parse_terminated(input)?;
        let mut found = Found::default();
        for meta in metas {
            found.add(meta)?;
        }
        found.finish(|message| Error::new(span, message))
    }
}

impl Found {
    /// Record one `key = value` argument, refusing unknown keys, repeats and wrong value types.
    fn add(&mut self, meta: Meta) -> syn::Result<()> {
        let Meta::NameValue(pair) = meta else {
            return Err(Error::new_spanned(
                meta,
                "expected `key = value`, e.g. `name = \"My Plugin\"`",
            ));
        };
        let key = pair.path.get_ident().map(ToString::to_string);
        match key.as_deref() {
            Some("name") => set_once(&mut self.name, string_value(&pair)?, &pair),
            Some("signature") => set_once(&mut self.signature, string_value(&pair)?, &pair),
            Some("description") => set_once(&mut self.description, string_value(&pair)?, &pair),
            Some("new") => set_once(&mut self.new, path_value(&pair)?, &pair),
            _ => Err(Error::new_spanned(
                &pair.path,
                "unknown argument; expected `name`, `signature`, `description` or `new`",
            )),
        }
    }

    /// Check the required arguments are there, and their values are acceptable.
    /// `missing` makes the error for a missing argument.
    fn finish(self, missing: impl Fn(String) -> Error) -> syn::Result<PluginArgs> {
        let name = required(self.name, "name = \"My Plugin\"", &missing)?;
        let signature = required(
            self.signature,
            "signature = \"com.example.my_plugin\"",
            &missing,
        )?;
        let description = required(self.description, "description = \"What it does\"", &missing)?;
        check_text("name", &name)?;
        check_text("signature", &signature)?;
        check_text("description", &description)?;
        if name.value().trim().is_empty() {
            return Err(Error::new(name.span(), "the plugin name is empty"));
        }
        check_signature(&signature.value()).map_err(|msg| Error::new(signature.span(), msg))?;
        Ok(PluginArgs {
            name,
            signature,
            description,
            new: self.new,
        })
    }
}

/// Store `value` in `slot`, unless the argument was already given.
fn set_once<T>(slot: &mut Option<T>, value: T, pair: &MetaNameValue) -> syn::Result<()> {
    if slot.is_some() {
        return Err(Error::new_spanned(
            &pair.path,
            "this argument is given twice",
        ));
    }
    *slot = Some(value);
    Ok(())
}

/// The string literal on the right of `key = "…"`.
fn string_value(pair: &MetaNameValue) -> syn::Result<LitStr> {
    // Any other expression is the mistake; `if let` rather than a `match` with a catch-all arm.
    if let Expr::Lit(ExprLit {
        lit: Lit::Str(text),
        ..
    }) = &pair.value
    {
        return Ok(text.clone());
    }
    Err(Error::new_spanned(
        &pair.value,
        "expected a string literal, e.g. \"My Plugin\"",
    ))
}

/// The path on the right of `new = MyPlugin::new`.
fn path_value(pair: &MetaNameValue) -> syn::Result<Path> {
    if let Expr::Path(path) = &pair.value
        && path.qself.is_none()
    {
        return Ok(path.path.clone());
    }
    Err(Error::new_spanned(
        &pair.value,
        "expected the path of a function taking no arguments and returning the plugin, e.g. \
         `new = MyPlugin::new`",
    ))
}

/// A required argument, or an error naming it (made by `missing`).
fn required<T>(
    value: Option<T>,
    example: &str,
    missing: impl Fn(String) -> Error,
) -> syn::Result<T> {
    value.ok_or_else(|| {
        missing(format!(
            "missing argument `{example}`; `#[xplm_plugin]` needs `name`, `signature` and \
             `description`"
        ))
    })
}

/// A string X-Plane copies into one of its 256-byte buffers: no NUL byte (C strings end at the
/// first), and short enough to fit with the terminating NUL.
fn check_text(field: &str, text: &LitStr) -> syn::Result<()> {
    let value = text.value();
    if value.contains('\0') {
        return Err(Error::new(
            text.span(),
            format!("the plugin {field} contains a NUL byte, which X-Plane can't take"),
        ));
    }
    let limit = XPLANE_BUFFER.saturating_sub(1);
    if value.len() > limit {
        return Err(Error::new(
            text.span(),
            format!(
                "the plugin {field} is {} bytes; X-Plane takes at most {limit}",
                value.len()
            ),
        ));
    }
    Ok(())
}

/// Whether `signature` is a plausible plugin signature: reverse-DNS style, at least two
/// dot-separated parts, each non-empty and made of ASCII letters, digits, `-` and `_`.
///
/// The SDK only says signatures "should be unique for all plug-ins"; reverse-DNS (a domain you
/// control, reversed, then the plugin) is Laminar's convention for keeping them unique.
fn check_signature(signature: &str) -> Result<(), String> {
    let parts: Vec<&str> = signature.split('.').collect();
    let valid_part = |part: &&str| {
        !part.is_empty()
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    };
    if parts.len() >= 2 && parts.iter().all(valid_part) {
        Ok(())
    } else {
        Err(format!(
            "`{signature}` isn't a reverse-DNS plugin signature: use at least two dot-separated \
             parts of letters, digits, `-` and `_`, e.g. `{SIGNATURE_EXAMPLE}`"
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use quote::quote;

    /// Parse attribute arguments, giving the error message on failure.
    macro_rules! parse {
        ($($tokens:tt)*) => {
            syn::parse2::<PluginArgs>(quote! { $($tokens)* }).map_err(|err| err.to_string())
        };
    }

    /// The error message from parsing the arguments ("" if they parse).
    macro_rules! error {
        ($($tokens:tt)*) => {
            parse!($($tokens)*).err().unwrap_or_default()
        };
    }

    #[test]
    fn good_arguments_parse() {
        let args = parse! {
            name = "My Plugin",
            signature = "com.example.my_plugin",
            description = "What it does",
        };
        assert!(args.is_ok(), "{:?}", args.as_ref().err());
        if let Ok(args) = args {
            assert_eq!(args.name.value(), "My Plugin");
            assert_eq!(args.signature.value(), "com.example.my_plugin");
            assert_eq!(args.description.value(), "What it does");
            assert!(args.new.is_none());
        }
    }

    #[test]
    fn arguments_can_come_in_any_order_with_a_constructor() {
        let args = parse! {
            new = MyPlugin::new,
            description = "",
            signature = "org.example.x-y",
            name = "N",
        };
        assert!(args.is_ok_and(|args| args.new.is_some()));
    }

    #[test]
    fn missing_arguments_are_named() {
        assert!(error!().contains("missing argument `name"));
        assert!(error!(name = "N", description = "D").contains("missing argument `signature"));
    }

    #[test]
    fn unknown_and_repeated_arguments_are_refused() {
        assert!(error!(colour = "red").contains("unknown argument"));
        assert!(error!(name = "A", name = "B").contains("given twice"));
        assert!(error!(name).contains("expected `key = value`"));
    }

    #[test]
    fn values_must_be_the_right_kind() {
        assert!(error!(name = 3).contains("expected a string literal"));
        assert!(error!(new = "MyPlugin::new").contains("expected the path"));
    }

    #[test]
    fn nul_bytes_and_long_strings_are_refused() {
        assert!(error!(name = "a\0b", signature = "a.b", description = "").contains("NUL byte"));
        let long = "x".repeat(256);
        assert!(
            error!(name = "N", signature = "a.b", description = #long)
                .contains("is 256 bytes; X-Plane takes at most 255")
        );
    }

    #[test]
    fn an_empty_name_is_refused() {
        assert!(error!(name = "  ", signature = "a.b", description = "").contains("name is empty"));
    }

    #[test]
    fn reverse_dns_signatures_are_accepted() {
        for good in [
            "com.example.my_plugin",
            "com.innermarker.xplm-oxide.ex20_closure_datarefs",
            "xppython3.main",
            "A1.b2",
        ] {
            assert_eq!(check_signature(good), Ok(()), "{good}");
        }
    }

    #[test]
    fn other_signatures_are_refused() {
        for bad in [
            "",
            "myplugin",
            "com..example",
            ".com.example",
            "com.example.",
            "com.example.my plugin",
            "com.exämple.plugin",
            "com/example/plugin",
        ] {
            assert!(check_signature(bad).is_err(), "{bad:?}");
        }
    }
}
