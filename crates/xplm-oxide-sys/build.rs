use std::{
    env, fs,
    path::{Path, PathBuf},
};

/// Start here
fn main() {
    // Instruct Cargo to rerun this build script if build.rs changes
    //
    // Here, `println!(...)` does not actually print to the console, but instead communicates with Cargo.
    println!("cargo:rerun-if-changed=build.rs");
    let crate_path = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap());

    // Collect all header files from the SDK/CHeaders directory
    let headers = collect_headers(&crate_path.join("SDK/CHeaders"));

    // for each header file ...
    for header in &headers {
        // Instruct Cargo to rerun the build script if this header file changes
        println!("cargo:rerun-if-changed={}", header.display());
    }

    // Link the required libraries and generate Rust bindings for the headers
    link_libraries();

    // Generate Rust bindings for the collected header files
    use_bindgen(&crate_path, &headers);
}

/// This function is responsible for linking the required libraries
///
/// The function determines the target operating system and adds the necessary
/// search paths and library names to the build configuration using the `cargo` command.
fn link_libraries() {
    // path to the crate's root directory
    let crate_path = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap());
    // target operating system triple (e.g., x86_64-apple-darwin)
    let target = env::var("TARGET").unwrap();

    // depending on the target operating system, link the appropriate libraries
    if target.contains("-apple-") {
        let library_path = crate_path.join("SDK/Libraries/Mac");
        println!(
            "cargo:rustc-link-search=framework={}",
            library_path.to_str().unwrap()
        );
        println!("cargo:rustc-link-lib=framework=XPLM");
        println!("cargo:rustc-link-lib=framework=XPWidgets");
    } else if target.contains("-linux-") {
        // Do nothing special for Linux
    } else if target.contains("-windows-") {
        let library_path = crate_path.join("SDK/Libraries/Win");
        println!("cargo:rustc-link-search={}", library_path.to_str().unwrap());
        if target.contains("x86_64") {
            println!("cargo:rustc-link-lib=XPLM_64");
            println!("cargo:rustc-link-lib=XPWidgets_64");
        } else {
            println!("cargo:rustc-link-lib=XPLM");
            println!("cargo:rustc-link-lib=XPWidgets");
        }
    } else {
        panic!("Target operating system not Mac OS, Linux, or Windows")
    }
}

/// Recursively collects all C/C++ header files from the specified root directory.
///
/// Calls sister function `collect_headers_recursive(...)` to perform the actual recursive search.
///
/// # Arguments
///
/// * `root` - The root directory to start searching for header files.
///
/// # Returns
///
/// A sorted vector of `PathBuf` containing the paths to all found header files.
fn collect_headers(root: &Path) -> Vec<PathBuf> {
    let mut headers = Vec::new();
    collect_headers_recursive(root, &mut headers);
    headers.sort();
    headers
}

/// Recursively collects all C/C++ header files from the specified root directory.
///
/// # Arguments
///
/// * `root` - The root directory to start searching for header files.
///
/// * `headers` - A mutable reference to a vector where the found header file paths will be stored.
fn collect_headers_recursive(root: &Path, headers: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(root).expect("Unable to read SDK/CHeaders") {
        let entry = entry.expect("Unable to read header directory entry");
        let path = entry.path();

        if path.is_dir() {
            // The C++ wrapper classes (XPC*) ship as source to be compiled into C++ plugins.
            // They can't be linked from Rust, and their STL includes break bindgen on libstdc++.
            if path.file_name().is_some_and(|name| name == "Wrappers") {
                continue;
            }
            collect_headers_recursive(&path, headers);
        } else if path.extension().and_then(|extension| extension.to_str()) == Some("h") {
            headers.push(path);
        }
    }
}

/// Generates Rust bindings for each C/C++ header file using bindgen.
///
/// # Panics
///
/// This function will panic if it fails to generate the bindings.
fn use_bindgen(crate_path: &Path, headers: &[PathBuf]) {
    // set some paths for output
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let index_path = out_dir.join("bindings.rs");

    // On Windows-MSVC, clang is told to parse the headers as Windows-GNU (see `bindgen_target_args`).
    let target = env::var("TARGET").unwrap_or_default();
    let target_args = bindgen_target_args(&target);

    // Initialize a string to keep track of all generated Rust modules.
    let mut generated_modules = String::new();

    // Generate Rust bindings for each header file.
    for header in headers {
        let module_name = header_module_name(header);
        let module_path = out_dir.join(format!("{module_name}.rs"));

        // Make a new bindgen builder for this header file.
        // The builder will be configured with various clang arguments
        //and options for generating the bindings.
        let builder = bindgen::Builder::default()
            .header(header.to_string_lossy().into_owned())
            .clang_args(&target_args)
            .layout_tests(false)
            .clang_arg(format!("-I{}", crate_path.join("SDK/CHeaders").display()))
            .clang_arg(format!(
                "-I{}",
                crate_path.join("SDK/CHeaders/Widgets").display()
            ))
            .clang_arg(format!(
                "-I{}",
                crate_path.join("SDK/CHeaders/XPLM").display()
            ))
            .clang_arg("-DLIN=1")
            .clang_arg("-DXPLM200")
            .clang_arg("-DXPLM210")
            .clang_arg("-DXPLM300")
            .clang_arg("-DXPLM301")
            .clang_arg("-DXPLM302")
            .clang_arg("-DXPLM303")
            .clang_arg("-DXPLM400")
            .clang_arg("-DXPLM410")
            .clang_arg("-DXPLM411")
            .clang_arg("-DXPLM420")
            .clang_arg("-DXPLM430")
            .clang_arg("-DXPLM440")
            .parse_callbacks(Box::new(bindgen::CargoCallbacks::new()))
            .clang_arg("-fretain-comments-from-system-headers")
            .clang_arg("-fparse-all-comments")
            .generate_comments(true);

        // Generate the bindings using the configured builder.
        let bindings = builder.generate().expect("Unable to generate bindings");

        // Write the generated bindings to the appropriate file.
        bindings
            .write_to_file(&module_path)
            .expect("Couldn't write bindings!");

        // Add the generated module to the list of modules.
        generated_modules.push_str(&format!(
            "pub mod {module_name} {{\n    include!(concat!(env!(\"OUT_DIR\"), \"/{module_name}.rs\"));\n}}\n"
        ));
    }

    // Write the module index file containing all generated modules.
    fs::write(index_path, generated_modules).expect("Couldn't write module index!");
}

/// Returns the clang target arguments that keep the bindings the same on every platform.
///
/// The SDK declares most of its constants in anonymous C enums, and bindgen gives each constant
/// the enum's underlying type. clang makes an enum with no negative values `unsigned int` on macOS,
/// Linux and Windows-GNU, but `int` on Windows-MSVC (Microsoft's ABI rule). The wrappers are
/// written for `u32` constants, so on `*-windows-msvc` the headers are parsed as the matching
/// `*-windows-gnu` target instead. The bindings for the two targets differ only in those enum
/// types (checked in docs/sub-plans/archive/26-ci-green.md): structs, functions and other types are
/// identical, so the real MSVC build links and calls exactly as before. The headers only include
/// `<stdint.h>` (with `LIN` defined), which clang provides itself when MinGW isn't installed.
///
/// Every other target returns no arguments, and bindgen passes it to clang as usual.
fn bindgen_target_args(target: &str) -> Vec<String> {
    match target.strip_suffix("-windows-msvc") {
        // "x86_64-pc" + "-windows-gnu"
        Some(arch_and_vendor) => vec![format!("--target={arch_and_vendor}-windows-gnu")],
        None => Vec::new(),
    }
}

/// Returns the Rust module name corresponding to a given header file.
///
/// Converts the header file name to a snake_case Rust module name.
///
/// # Arguments
///
/// * `header` - A reference to the path of the header file.
///
/// # Returns
///
/// A `String` containing the snake_case Rust module name corresponding to the header file.
///
/// # Example
///
/// ```
/// use std::path::Path;
/// let header = Path::new("XPLMExampleHeader.h");
/// let module_name = header_module_name(header);
/// assert_eq!(module_name, "xplm_example_header");
/// ```
fn header_module_name(header: &Path) -> String {
    let stem = header
        .file_stem()
        .and_then(|stem| stem.to_str())
        .expect("Header file name must be valid UTF-8");
    camel_to_snake(stem)
}

/// Converts a CamelCase string to snake_case.
fn camel_to_snake(input: &str) -> String {
    let mut output = String::new();
    let mut previous_is_lower_or_digit = false;
    let mut chars = input.chars().peekable();

    while let Some(character) = chars.next() {
        let next_is_lower = chars
            .peek()
            .map(|next| next.is_ascii_lowercase())
            .unwrap_or(false);

        if character.is_ascii_uppercase()
            && !output.is_empty()
            && (previous_is_lower_or_digit || next_is_lower)
        {
            output.push('_');
        }

        output.push(character.to_ascii_lowercase());
        previous_is_lower_or_digit = character.is_ascii_lowercase() || character.is_ascii_digit();
    }

    output
}
