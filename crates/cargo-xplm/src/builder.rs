//! Building the plugin with cargo, and finding the library it built.
//!
//! The build runs `cargo build --message-format=json-render-diagnostics`: cargo still shows its
//! own diagnostics on stderr, and its JSON messages on stdout give the exact path of the built
//! library, wherever the target folder is (`CARGO_TARGET_DIR`, `.cargo/config.toml`, a
//! `--target` subfolder).

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use cargo_metadata::{CrateType, Message, Metadata, MetadataCommand, Package, Target, TargetKind};

use crate::error::{Error, io_error};
use crate::platform::Platform;

/// The table in a plugin's `Cargo.toml` that configures this tool: `[package.metadata.xplm]`.
pub const METADATA_TABLE: &str = "xplm";

/// The table's name before the tool was renamed `cargo-xplm` (it was `cargo-xplm-install`).
/// Still read, with a warning, so plugins that use it keep working.
pub const OLD_METADATA_TABLE: &str = "xplm-install";

/// The two slices of a macOS universal plugin: Apple Silicon and Intel.
pub const UNIVERSAL_TARGETS: [&str; 2] = ["aarch64-apple-darwin", "x86_64-apple-darwin"];

/// Which of the package's targets is the plugin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PluginTarget {
    /// The package's `cdylib` library (a user's plugin).
    Lib,
    /// An example built as a `cdylib` (this repository's examples).
    Example(String),
}

/// What to build, and how.
#[derive(Debug, Clone)]
pub struct BuildOptions {
    /// `--manifest-path`: the `Cargo.toml` to use, instead of the current folder's package.
    pub manifest_path: Option<PathBuf>,
    /// `--package`: the package to build, in a workspace.
    pub package: Option<String>,
    /// The library or an example.
    pub target: PluginTarget,
    /// `--release`.
    pub release: bool,
    /// `--features`. An example's `required-features` are added to these.
    pub features: Vec<String>,
    /// `--no-default-features`.
    pub no_default_features: bool,
    /// Build an arm64 + `x86_64` universal plugin (macOS only).
    pub universal: bool,
}

/// A built plugin, ready to install.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuiltPlugin {
    /// The plugin's name: the cargo target's name, used for its folder and `.xpl`.
    pub name: String,
    /// The built shared library.
    pub library: PathBuf,
    /// The folder to install as the plugin's `assets/`, if it has one.
    pub assets: Option<PathBuf>,
}

/// Builds the plugin described by `options` for `platform`.
///
/// The plugin's assets folder comes from `[package.metadata.xplm] assets`, relative to the
/// package's `Cargo.toml` (or from the old `[package.metadata.xplm-install]` table, with a
/// warning). Callers with another convention (the examples) replace
/// [`BuiltPlugin::assets`] afterwards.
///
/// # Errors
///
/// - [`Error::Metadata`] if `cargo metadata` fails, and [`Error::NoPackage`],
///   [`Error::PackageNotFound`], [`Error::NoCdylib`] or [`Error::ExampleNotFound`] if there's no
///   plugin target to build.
/// - [`Error::BadAssetsSetting`] or [`Error::AssetsNotFound`] for a wrong assets setting.
/// - [`Error::UniversalNeedsMac`] for `universal` on another platform.
/// - [`Error::Spawn`], [`Error::CommandFailed`] or [`Error::CargoOutput`] if cargo (or `lipo`)
///   can't run or fails, and [`Error::ArtifactNotFound`] if cargo reports no library.
pub fn build(options: &BuildOptions, platform: Platform) -> Result<BuiltPlugin, Error> {
    if options.universal && platform != Platform::Mac {
        return Err(Error::UniversalNeedsMac);
    }
    let metadata = metadata_command(options.manifest_path.as_deref()).exec()?;
    let package = select_package(
        &metadata,
        options.manifest_path.as_deref(),
        options.package.as_deref(),
    )?;
    let target = select_target(package, &options.target)?;
    let assets = assets_folder(package)?;

    let library = if options.universal {
        let output_folder = metadata
            .target_directory
            .as_std_path()
            .join("cargo-xplm")
            .join(profile_folder(options.release));
        build_universal(options, package, target, platform, &output_folder)?
    } else {
        build_once(options, package, target, platform, None)?
    };

    Ok(BuiltPlugin {
        name: target.name.clone(),
        library,
        assets,
    })
}

/// The names of the package's examples that are plugins (`cdylib`s), in natural order (`ex2`
/// before `ex10`).
///
/// `manifest_path` and `package` choose the package as in [`BuildOptions`].
///
/// # Errors
///
/// [`Error::Metadata`] if `cargo metadata` fails, and [`Error::NoPackage`] or
/// [`Error::PackageNotFound`] if the package can't be found.
pub fn plugin_examples(
    manifest_path: Option<&Path>,
    package: Option<&str>,
) -> Result<Vec<String>, Error> {
    let metadata = metadata_command(manifest_path).exec()?;
    let package = select_package(&metadata, manifest_path, package)?;
    let mut names: Vec<String> = package
        .targets
        .iter()
        .filter(|target| {
            target.kind.contains(&TargetKind::Example)
                && target.crate_types.contains(&CrateType::CDyLib)
        })
        .map(|target| target.name.clone())
        .collect();
    names.sort_by_cached_key(|name| natural_key(name));
    Ok(names)
}

/// One run of a name split for natural sorting: digits compare as numbers, the rest as text.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
enum NamePart {
    /// A run of non-digits.
    Text(String),
    /// A run of digits (as text if it doesn't fit a `u64`).
    Number(u64),
}

/// `name` split into runs of digits and non-digits, so `ex2` sorts before `ex10`.
fn natural_key(name: &str) -> Vec<NamePart> {
    let mut parts = Vec::new();
    let mut run = String::new();
    for character in name.chars() {
        // A run ends where the character switches between digit and non-digit.
        let switches = run
            .chars()
            .last()
            .is_some_and(|last| last.is_ascii_digit() != character.is_ascii_digit());
        if switches {
            parts.push(name_part(std::mem::take(&mut run)));
        }
        run.push(character);
    }
    if !run.is_empty() {
        parts.push(name_part(run));
    }
    parts
}

/// A run from [`natural_key`]: a number if it's all digits (and fits), otherwise text.
fn name_part(run: String) -> NamePart {
    if run.chars().all(|character| character.is_ascii_digit()) {
        run.parse().map_or(NamePart::Text(run), NamePart::Number)
    } else {
        NamePart::Text(run)
    }
}

/// `cargo metadata --no-deps` (workspace members only: quick, and no network).
fn metadata_command(manifest_path: Option<&Path>) -> MetadataCommand {
    let mut command = MetadataCommand::new();
    let _ = command.no_deps();
    if let Some(path) = manifest_path {
        let _ = command.manifest_path(path);
    }
    command
}

/// The package to build: the one `package` (`--package`) names; otherwise the package of
/// `manifest_path`, or the one whose folder contains the current folder (the innermost, as
/// cargo does).
fn select_package<'m>(
    metadata: &'m Metadata,
    manifest_path: Option<&Path>,
    package: Option<&str>,
) -> Result<&'m Package, Error> {
    if let Some(name) = package {
        return metadata
            .packages
            .iter()
            .find(|candidate| candidate.name.as_str() == name)
            .ok_or_else(|| Error::PackageNotFound(name.to_owned()));
    }
    let folder = match manifest_path {
        Some(manifest) => manifest.parent().map(Path::to_path_buf).unwrap_or_default(),
        None => std::env::current_dir().map_err(io_error("read the current folder", "."))?,
    };
    package_containing(metadata, &folder).ok_or(Error::NoPackage)
}

/// The innermost package whose folder contains `folder`.
fn package_containing<'m>(metadata: &'m Metadata, folder: &Path) -> Option<&'m Package> {
    // Paths are compared canonicalized: cargo reports resolved paths (e.g. macOS's
    // `/private/var` for `/var`), and the current folder may not be.
    let folder = canonical(folder);
    metadata
        .packages
        .iter()
        .filter_map(|package| {
            let package_folder = canonical(package.manifest_path.parent()?.as_std_path());
            folder
                .starts_with(&package_folder)
                .then(|| (package_folder.components().count(), package))
        })
        .max_by_key(|(depth, _)| *depth)
        .map(|(_, package)| package)
}

/// `path` resolved, or as it is if it can't be (it doesn't exist).
fn canonical(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// The package's target that is the plugin: its `cdylib` library, or the named example (which
/// must be a `cdylib` too).
fn select_target<'p>(package: &'p Package, wanted: &PluginTarget) -> Result<&'p Target, Error> {
    let is_cdylib = |target: &Target| target.crate_types.contains(&CrateType::CDyLib);
    match wanted {
        PluginTarget::Lib => package
            .targets
            .iter()
            .find(|target| target.kind.contains(&TargetKind::CDyLib))
            .ok_or_else(|| Error::NoCdylib {
                package: package.name.to_string(),
                target: "its library".to_owned(),
            }),
        PluginTarget::Example(name) => {
            let example = package
                .targets
                .iter()
                .find(|target| target.kind.contains(&TargetKind::Example) && &target.name == name)
                .ok_or_else(|| Error::ExampleNotFound {
                    package: package.name.to_string(),
                    example: name.clone(),
                })?;
            if is_cdylib(example) {
                Ok(example)
            } else {
                Err(Error::NoCdylib {
                    package: package.name.to_string(),
                    target: format!("example `{name}`"),
                })
            }
        }
    }
}

/// The folder in `[package.metadata.xplm] assets`, relative to the package's `Cargo.toml`, or
/// `None` if it isn't set. A warning is printed if the package still uses the old table.
fn assets_folder(package: &Package) -> Result<Option<PathBuf>, Error> {
    let (setting, warning) = assets_setting(package)?;
    if let Some(warning) = warning {
        eprintln!("warning: {warning}");
    }
    let Some(relative) = setting else {
        return Ok(None);
    };
    let package_folder = package
        .manifest_path
        .parent()
        .map(|folder| folder.as_std_path().to_path_buf())
        .unwrap_or_default();
    let folder = package_folder.join(relative);
    if folder.is_dir() {
        Ok(Some(folder))
    } else {
        Err(Error::AssetsNotFound(folder))
    }
}

/// The `assets` setting, as written in the package's metadata, and a warning if the package
/// still has the old `[package.metadata.xplm-install]` table.
///
/// The new table wins when both have the setting. The old one is read only when the new one has
/// no `assets`, so plugins written for `cargo-xplm-install` keep working until they rename it.
fn assets_setting(package: &Package) -> Result<(Option<&str>, Option<String>), Error> {
    let assets_in = |table: &str| {
        package
            .metadata
            .get(table)
            .and_then(|table| table.get("assets"))
    };
    let new = assets_in(METADATA_TABLE);
    let has_old_table = package.metadata.get(OLD_METADATA_TABLE).is_some();
    let setting = new.or_else(|| assets_in(OLD_METADATA_TABLE));

    let warning = has_old_table.then(|| {
        let what_happens = if new.is_some() {
            "it's ignored, since `[package.metadata.xplm]` sets `assets`; delete it"
        } else {
            "rename it to `[package.metadata.xplm]`; the old name will stop working in a later \
             release"
        };
        format!(
            "package `{}` has `[package.metadata.{OLD_METADATA_TABLE}]`: {what_happens}",
            package.name
        )
    });

    let relative = setting
        .map(|value| {
            value
                .as_str()
                .ok_or_else(|| Error::BadAssetsSetting(package.name.to_string()))
        })
        .transpose()?;
    Ok((relative, warning))
}

/// The name of cargo's output folder for the profile.
fn profile_folder(release: bool) -> &'static str {
    if release { "release" } else { "debug" }
}

/// Builds both slices of a universal plugin and joins them with `lipo` into `output_folder`.
fn build_universal(
    options: &BuildOptions,
    package: &Package,
    target: &Target,
    platform: Platform,
    output_folder: &Path,
) -> Result<PathBuf, Error> {
    let slices = UNIVERSAL_TARGETS
        .iter()
        .map(|rust_target| build_once(options, package, target, platform, Some(rust_target)))
        .collect::<Result<Vec<_>, _>>()?;
    let file_name = slices
        .first()
        .and_then(|slice| slice.file_name())
        .ok_or_else(|| Error::ArtifactNotFound(target.name.clone()))?;
    let output = output_folder.join(file_name);
    std::fs::create_dir_all(output_folder).map_err(io_error("create the folder", output_folder))?;

    let mut lipo = Command::new("lipo");
    let _ = lipo
        .arg("-create")
        .arg("-output")
        .arg(&output)
        .args(&slices);
    println!(
        "$ lipo -create (arm64 + x86_64) -output {}",
        output.display()
    );
    run(&mut lipo, "lipo", None)?;
    Ok(output)
}

/// Runs one `cargo build` (for `rust_target`, if given) and returns the library it built.
fn build_once(
    options: &BuildOptions,
    package: &Package,
    target: &Target,
    platform: Platform,
    rust_target: Option<&str>,
) -> Result<PathBuf, Error> {
    let args = cargo_build_args(options, package.name.as_str(), target, rust_target);
    println!("$ cargo {}", args.join(" "));

    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let mut child = Command::new(&cargo)
        .args(&args)
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|source| Error::Spawn {
            program: "cargo".to_owned(),
            source,
        })?;
    // Read all of stdout before waiting, so cargo never blocks on a full pipe.
    let library = match child.stdout.take() {
        Some(stdout) => find_library(BufReader::new(stdout), &target.name, platform),
        None => Ok(None),
    };
    let status = child.wait().map_err(Error::CargoOutput)?;
    if !status.success() {
        return Err(Error::CommandFailed {
            command: format!("cargo {}", args.join(" ")),
            status,
            hint: rust_target
                .map(|t| format!("if the target is missing, run: rustup target add {t}")),
        });
    }
    library
        .map_err(Error::CargoOutput)?
        .ok_or_else(|| Error::ArtifactNotFound(target.name.clone()))
}

/// The arguments for `cargo build` (after `cargo`).
fn cargo_build_args(
    options: &BuildOptions,
    package: &str,
    target: &Target,
    rust_target: Option<&str>,
) -> Vec<String> {
    let mut args: Vec<String> = vec![
        "build".into(),
        "--message-format=json-render-diagnostics".into(),
    ];
    if let Some(manifest) = &options.manifest_path {
        args.extend(["--manifest-path".into(), manifest.display().to_string()]);
    }
    args.extend(["--package".into(), package.to_owned()]);
    match &options.target {
        PluginTarget::Lib => args.push("--lib".into()),
        PluginTarget::Example(name) => args.extend(["--example".into(), name.clone()]),
    }
    if options.release {
        args.push("--release".into());
    }
    // The user's features plus the example's `required-features` (without them cargo skips the
    // example), without repeats.
    let mut features = options.features.clone();
    for feature in &target.required_features {
        if !features.contains(feature) {
            features.push(feature.clone());
        }
    }
    if !features.is_empty() {
        args.extend(["--features".into(), features.join(",")]);
    }
    if options.no_default_features {
        args.push("--no-default-features".into());
    }
    if let Some(rust_target) = rust_target {
        args.extend(["--target".into(), rust_target.to_owned()]);
    }
    args
}

/// Reads cargo's JSON messages and returns the shared library built for the target `name`.
///
/// Reads to the end (the last matching artifact wins), so cargo's output is never left unread.
fn find_library(
    messages: impl BufRead,
    name: &str,
    platform: Platform,
) -> std::io::Result<Option<PathBuf>> {
    let mut library = None;
    for message in Message::parse_stream(messages) {
        if let Message::CompilerArtifact(artifact) = message?
            && artifact.target.name == name
            && artifact.target.crate_types.contains(&CrateType::CDyLib)
        {
            // A cdylib has several files on some platforms (e.g. a `.dll.lib` import library and
            // a `.pdb` on Windows); the plugin is the one with the platform's extension.
            let shared_library = artifact
                .filenames
                .into_iter()
                .find(|file| file.extension() == Some(platform.library_extension()));
            if let Some(file) = shared_library {
                library = Some(file.into_std_path_buf());
            }
        }
    }
    Ok(library)
}

/// Runs `command` to completion, with its output shown to the user.
fn run(command: &mut Command, program: &str, hint: Option<String>) -> Result<(), Error> {
    let status = command.status().map_err(|source| Error::Spawn {
        program: program.to_owned(),
        source,
    })?;
    if status.success() {
        Ok(())
    } else {
        Err(Error::CommandFailed {
            command: program.to_owned(),
            status,
            hint,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{TempDir, write_file};

    /// A workspace with a plugin package (`plugin`, with an assets folder and an example) and a
    /// library package nested inside it (`plugin/helper`).
    fn workspace(dir: &TempDir) -> PathBuf {
        let root = dir.path().join("plugin");
        write_file(
            &root.join("Cargo.toml"),
            r#"
[package]
name = "my-plugin"
version = "0.1.0"
edition = "2024"

[lib]
crate-type = ["cdylib"]

[[example]]
name = "demo"
crate-type = ["cdylib"]
required-features = ["extra"]

[[example]]
name = "not_a_plugin"

[features]
extra = []

[package.metadata.xplm]
assets = "art"

[workspace]
members = ["helper"]
"#,
        );
        write_file(&root.join("src/lib.rs"), "");
        write_file(&root.join("examples/demo.rs"), "");
        write_file(&root.join("examples/not_a_plugin.rs"), "fn main() {}");
        write_file(&root.join("art/icon.png"), "png");
        write_file(
            &root.join("helper/Cargo.toml"),
            "[package]\nname = \"helper\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        );
        write_file(&root.join("helper/src/lib.rs"), "");
        root
    }

    fn metadata(root: &Path) -> Metadata {
        metadata_command(Some(&root.join("Cargo.toml")))
            .exec()
            .unwrap()
    }

    fn options(target: PluginTarget) -> BuildOptions {
        BuildOptions {
            manifest_path: None,
            package: None,
            target,
            release: false,
            features: Vec::new(),
            no_default_features: false,
            universal: false,
        }
    }

    fn package<'m>(metadata: &'m Metadata, name: &str) -> &'m Package {
        metadata
            .packages
            .iter()
            .find(|p| p.name.as_str() == name)
            .unwrap()
    }

    #[test]
    fn innermost_package_containing_the_folder_is_chosen() {
        let dir = TempDir::new("innermost");
        let root = workspace(&dir);
        let metadata = metadata(&root);
        let name =
            |folder: &Path| package_containing(&metadata, folder).map(|p| p.name.to_string());

        assert_eq!(name(&root.join("helper/src")).as_deref(), Some("helper"));
        assert_eq!(name(&root.join("examples")).as_deref(), Some("my-plugin"));
        assert_eq!(name(dir.path()), None);
    }

    #[test]
    fn package_flag_must_name_a_workspace_package() {
        let dir = TempDir::new("package-flag");
        let root = workspace(&dir);
        let metadata = metadata(&root);
        assert_eq!(
            select_package(&metadata, None, Some("helper"))
                .unwrap()
                .name
                .as_str(),
            "helper"
        );
        assert!(matches!(
            select_package(&metadata, None, Some("nope")),
            Err(Error::PackageNotFound(_))
        ));
    }

    #[test]
    fn plugin_target_must_be_a_cdylib() {
        let dir = TempDir::new("targets");
        let root = workspace(&dir);
        let metadata = metadata(&root);
        let plugin = package(&metadata, "my-plugin");

        assert_eq!(
            select_target(plugin, &PluginTarget::Lib).unwrap().name,
            "my_plugin"
        );
        let demo = PluginTarget::Example("demo".to_owned());
        assert_eq!(select_target(plugin, &demo).unwrap().name, "demo");
        let not_cdylib = PluginTarget::Example("not_a_plugin".to_owned());
        assert!(matches!(
            select_target(plugin, &not_cdylib),
            Err(Error::NoCdylib { .. })
        ));
        let missing = PluginTarget::Example("missing".to_owned());
        assert!(matches!(
            select_target(plugin, &missing),
            Err(Error::ExampleNotFound { .. })
        ));
        let helper = package(&metadata, "helper");
        assert!(matches!(
            select_target(helper, &PluginTarget::Lib),
            Err(Error::NoCdylib { .. })
        ));
    }

    #[test]
    fn assets_folder_comes_from_package_metadata() {
        let dir = TempDir::new("assets");
        let root = workspace(&dir);
        let metadata = metadata(&root);
        assert_eq!(
            assets_folder(package(&metadata, "my-plugin"))
                .unwrap()
                .map(|f| canonical(&f)),
            Some(canonical(&root.join("art")))
        );
        assert_eq!(assets_folder(package(&metadata, "helper")).unwrap(), None);
    }

    /// A package `old-tables` with these metadata tables, loaded with `cargo metadata`.
    fn package_with_tables(dir: &TempDir, tables: &str) -> Metadata {
        let root = dir.path().join("old-tables");
        write_file(
            &root.join("Cargo.toml"),
            &format!(
                "[package]\nname = \"old-tables\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n\
                 {tables}\n[workspace]\n"
            ),
        );
        write_file(&root.join("src/lib.rs"), "");
        metadata(&root)
    }

    #[test]
    fn assets_are_read_from_the_xplm_table() {
        let dir = TempDir::new("assets-new");
        let metadata = package_with_tables(&dir, "[package.metadata.xplm]\nassets = \"art\"\n");
        let (setting, warning) = assets_setting(package(&metadata, "old-tables")).unwrap();
        assert_eq!(setting, Some("art"));
        assert_eq!(warning, None);
    }

    #[test]
    fn old_xplm_install_table_still_works_with_a_warning() {
        let dir = TempDir::new("assets-old");
        let metadata =
            package_with_tables(&dir, "[package.metadata.xplm-install]\nassets = \"old\"\n");
        let (setting, warning) = assets_setting(package(&metadata, "old-tables")).unwrap();
        assert_eq!(setting, Some("old"));
        let warning = warning.unwrap();
        assert!(
            warning.contains("rename it to `[package.metadata.xplm]`"),
            "{warning}"
        );
    }

    #[test]
    fn xplm_table_wins_over_the_old_one() {
        let dir = TempDir::new("assets-both");
        let metadata = package_with_tables(
            &dir,
            "[package.metadata.xplm]\nassets = \"new\"\n\n\
             [package.metadata.xplm-install]\nassets = \"old\"\n",
        );
        let (setting, warning) = assets_setting(package(&metadata, "old-tables")).unwrap();
        assert_eq!(setting, Some("new"));
        let warning = warning.unwrap();
        assert!(warning.contains("it's ignored"), "{warning}");
    }

    #[test]
    fn missing_assets_folder_is_an_error() {
        let dir = TempDir::new("assets-missing");
        let root = workspace(&dir);
        std::fs::remove_dir_all(root.join("art")).unwrap();
        let metadata = metadata(&root);
        assert!(matches!(
            assets_folder(package(&metadata, "my-plugin")),
            Err(Error::AssetsNotFound(_))
        ));
    }

    #[test]
    fn build_args_add_required_features_once() {
        let dir = TempDir::new("args");
        let root = workspace(&dir);
        let metadata = metadata(&root);
        let plugin = package(&metadata, "my-plugin");
        let mut wanted = options(PluginTarget::Example("demo".to_owned()));
        wanted.release = true;
        wanted.features = vec!["extra".to_owned(), "more".to_owned()];
        let target = select_target(plugin, &wanted.target).unwrap();

        let args = cargo_build_args(&wanted, "my-plugin", target, Some("x86_64-apple-darwin"));

        assert_eq!(
            args.join(" "),
            "build --message-format=json-render-diagnostics --package my-plugin --example demo \
             --release --features extra,more --target x86_64-apple-darwin"
        );
    }

    #[test]
    fn build_args_for_a_library() {
        let dir = TempDir::new("args-lib");
        let root = workspace(&dir);
        let metadata = metadata(&root);
        let plugin = package(&metadata, "my-plugin");
        let mut wanted = options(PluginTarget::Lib);
        wanted.no_default_features = true;
        let target = select_target(plugin, &wanted.target).unwrap();

        assert_eq!(
            cargo_build_args(&wanted, "my-plugin", target, None).join(" "),
            "build --message-format=json-render-diagnostics --package my-plugin --lib \
             --no-default-features"
        );
    }

    /// One `compiler-artifact` message, as cargo 1.95 prints it, for a cdylib with these files.
    fn artifact_line(name: &str, files: &[&str]) -> String {
        let files = files
            .iter()
            .map(|f| format!("\"{f}\""))
            .collect::<Vec<_>>()
            .join(",");
        format!(
            r#"{{"reason":"compiler-artifact","package_id":"path+file:///p#0.1.0","manifest_path":"/p/Cargo.toml","target":{{"kind":["cdylib"],"crate_types":["cdylib"],"name":"{name}","src_path":"/p/src/lib.rs","edition":"2024","doc":true,"doctest":false,"test":true}},"profile":{{"opt_level":"0","debuginfo":2,"debug_assertions":true,"overflow_checks":true,"test":false}},"features":[],"filenames":[{files}],"executable":null,"fresh":false}}"#
        )
    }

    #[test]
    fn library_with_the_platform_extension_is_found() {
        let output = [
            "not json: a stray line".to_owned(),
            artifact_line("other", &["/t/libother.dylib"]),
            artifact_line("p", &["/t/p.dll.lib", "/t/p.dll", "/t/p.pdb"]),
            r#"{"reason":"build-finished","success":true}"#.to_owned(),
        ]
        .join("\n");

        let found = find_library(output.as_bytes(), "p", Platform::Windows).unwrap();
        assert_eq!(found, Some(PathBuf::from("/t/p.dll")));
        assert_eq!(
            find_library(output.as_bytes(), "p", Platform::Mac).unwrap(),
            None
        );
    }

    #[test]
    fn plugin_examples_are_the_cdylib_examples() {
        let dir = TempDir::new("examples");
        let root = workspace(&dir);
        let manifest = root.join("Cargo.toml");
        assert_eq!(plugin_examples(Some(&manifest), None).unwrap(), ["demo"]);
    }

    #[test]
    fn natural_order_puts_ex2_before_ex10() {
        let mut names = ["ex10_b", "ex2_a", "ex0_testbench", "ex1_c", "ex19", "ex1"];
        names.sort_by_key(|name| natural_key(name));
        assert_eq!(
            names,
            ["ex0_testbench", "ex1", "ex1_c", "ex2_a", "ex10_b", "ex19"]
        );
    }
}
