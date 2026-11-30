//! Kition Vector test helpers.
//!
//! - [`fixtures`]: sessions and documents in known states (empty, single/multi selection, a "rich"
//!   document touching most node kinds), plus a [`fixtures::DocBuilder`] for building documents
//!   directly (render tests).
//! - [`strategies`]: proptest strategies for geometry and for engine command sequences ([`strategies::Op`]), and
//!   junk-parameter generators for fuzzing the command registry.
//! - [`invariants`]: structural checks for documents and sessions, and round-trip checks
//!   (`.kvector`, SVG, `file.inspect`).
//! - [`raster`]: rendering helpers and image comparison with a perceptual tolerance.
//! - [`geom`]: geometry assertions (approximate equality, curve sampling, Hausdorff distance).
//! - [`pdf`]: hand-written PDF files (page boxes, colour spaces, encryption) for import tests.
//! - [`ai`]: hand-written Illustrator editing data, and the EPS and `.ai` files that carry it.
//! - [`ase`]: hand-written swatch exchange (`.ase`) files for swatch library tests.
//! - [`fonts`]: font files made from the bundled fonts (a renamed family) for font tests.
//!
//! This crate may only be used as a dev-dependency (enforced by `cargo xtask layers`).
// Test support only (a dev-dependency of every crate that uses it): a failed setup or assertion
// must panic, like `assert!`, so the shipped-code ban on panicking (docs/development.md, Never crash) doesn't
// apply here.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#![forbid(unsafe_code)]

pub mod ai;
pub mod ase;
pub mod fixtures;
pub mod fonts;
pub mod geom;
pub mod invariants;
pub mod pdf;
pub mod raster;
pub mod strategies;

pub use kition_vector_engine::{Session, doc::NodeId};
pub use serde_json::{Value, json};
/// Re-exports so dependents without direct dependencies (e.g. app test crates) can use them.
pub use {kition_vector_doc as doc, kition_vector_format as format, kition_vector_render as render, kition_vector_svg as svg};

/// A per-process temporary directory for test output (created on first use).
pub fn temp_dir(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("kition-vector-testkit-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

thread_local! {
    static QUIET: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static DIAG: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

/// DIAGNOSTIC (never landed): what the current case is, printed with any quiet panic.
pub fn diag_context(s: String) {
    DIAG.with(|d| *d.borrow_mut() = s);
}

/// Run `f`, catching a panic without printing it (other threads' panics still print). Returns the
/// panic message on panic.
pub fn catch_quiet<T>(f: impl FnOnce() -> T) -> Result<T, String> {
    static HOOK: std::sync::Once = std::sync::Once::new();
    HOOK.call_once(|| {
        let prev = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            if !QUIET.with(|q| q.get()) {
                prev(info);
            } else {
                use std::io::Write;
                let ctx = DIAG.try_with(|d| d.try_borrow().map(|b| b.clone()).unwrap_or_default()).unwrap_or_default();
                let bt = std::backtrace::Backtrace::force_capture();
                let text = format!(
                    "DIAG-PANIC thread={:?} at={:?} info={info}\nDIAG-INPUT {ctx}\nDIAG-BT {bt}\nDIAG-END\n",
                    std::thread::current().name(),
                    info.location()
                );
                let _ = std::io::stderr().lock().write_all(text.as_bytes());
            }
        }));
    });
    QUIET.with(|q| q.set(true));
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f));
    QUIET.with(|q| q.set(false));
    r.map_err(|p| p.downcast_ref::<String>().cloned().or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_else(|| "panic".into()))
}
