//! Compiles in the fonts the headless kit draws Chinese, Japanese and Korean type with: the two
//! files the editor gives its engine for them (`web/src/lazyFonts.ts`), from the kition-fonts
//! checkout, so an agent's pictures show such type as the person's editor does. No host gives this
//! process fonts.
//!
//! The checkout is the folder `KITION_FONTS_DIR` names, else `kition-fonts` beside this repository.
//! Without one the kit builds with a warning and draws those characters as missing-glyph boxes;
//! with `KITION_FONTS_REQUIRED` set that is a build error. Nothing is downloaded.
//!
//! Only this executable carries them: compiled into the text crate they would be in the editor's
//! engine too, and in every test's list of fonts.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// The editor's lazy fonts, in its order: Chinese, then Korean, so what the Chinese face draws
/// stays in it.
const FONTS: [&str; 2] = ["droid-sans-fallback/DroidSansFallbackFull.ttf", "nanum-gothic/NanumGothic-Regular.ttf"];

fn main() {
    println!("cargo::rerun-if-env-changed=KITION_FONTS_DIR");
    println!("cargo::rerun-if-env-changed=KITION_FONTS_REQUIRED");
    let repository = Path::new(&std::env::var_os("CARGO_MANIFEST_DIR").unwrap_or_default()).join("../..");
    // A relative KITION_FONTS_DIR is taken from the repository, as crates/support/text/build.rs does.
    let given = std::env::var_os("KITION_FONTS_DIR").filter(|dir| !dir.is_empty()).map(PathBuf::from);
    let checkout = repository.join(given.unwrap_or_else(|| "../kition-fonts".into()));
    let mut entries = String::new();
    for font in FONTS {
        match checkout.join("fonts").join(font).canonicalize() {
            Ok(path) => {
                // Only a file that is there is watched: cargo rebuilds each time for one that is not.
                println!("cargo::rerun-if-changed={}", path.display());
                let _ = writeln!(entries, "    include_bytes!({:?}),", path.display().to_string());
            }
            Err(error) => {
                let kind = if std::env::var_os("KITION_FONTS_REQUIRED").is_some() { "error" } else { "warning" };
                println!("cargo::{kind}=the headless kit draws the characters of {font} as boxes: {}: {error}", checkout.display());
            }
        }
    }
    let out = PathBuf::from(std::env::var_os("OUT_DIR").unwrap_or_default()).join("fonts.rs");
    if let Err(error) = std::fs::write(&out, format!("static FONTS: &[&[u8]] = &[\n{entries}];\n")) {
        println!("cargo::error=writing {}: {error}", out.display());
    }
}
