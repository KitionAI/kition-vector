//! The committed drawings the kit makes itself, natively (no WebAssembly build):
//!
//! - the editor's sample (`web/public/sample/Sample.kvector`, [`file`]): a few coloured shapes on
//!   two layers, made with the kit's commands. `web/scripts/sample.mjs` makes the same drawing
//!   through a WebAssembly build; change the script and [`drawing`] together.
//!   `cargo run -p kition-vector-kit --example sample -- web/public/sample/Sample.kvector`
//! - the dusk poster example (`examples/dusk-poster.kvector`, [`dusk_poster`]): its SVG,
//!   `examples/dusk-poster.svg`, read by the kit's own importer.
//!   `cargo run -p kition-vector-kit --example dusk_poster -- examples/dusk-poster.kvector`
//!
//! Each file is written in the settled form a save, an open and a save again give, so the drawing
//! opened and saved unchanged is the same bytes.

use kition_kit::KitDocument;
use serde_json::{Value, json};

use crate::VectorDocument;

/// The sample drawing.
pub fn drawing() -> Result<VectorDocument, String> {
    let mut doc = VectorDocument::create("Sample.kvector", 800, 600)?;
    let mut run = |command: &str, params: Value| doc.execute(command, params).map(drop).map_err(|error| format!("{command}: {error}"));
    run("shape.rectangle", json!({ "x": 80, "y": 120, "width": 260, "height": 180, "radius": 24 }))?;
    run("paint.setFill", json!({ "color": "#5645d4" }))?;
    run("paint.toggleActive", json!({}))?;
    run("paint.none", json!({}))?;
    run("paint.toggleActive", json!({}))?;
    run("shape.ellipse", json!({ "x": 400, "y": 140, "width": 180, "height": 180 }))?;
    run("paint.setFill", json!({ "color": "#f2a93b" }))?;
    run("layer.new", json!({ "name": "Details" }))?;
    run("shape.star", json!({ "cx": 640, "cy": 420, "radius1": 70, "radius2": 32 }))?;
    run("paint.setFill", json!({ "color": "#2e9e6b" }))?;
    run("edit.deselectAll", json!({}))?;
    Ok(doc)
}

/// The sample's file: [`drawing`] saved, opened and saved again.
pub fn file() -> Result<Vec<u8>, String> {
    let first = drawing()?.save(None)?;
    VectorDocument::open("Sample.kvector", &first)?.save(None)
}

/// The dusk poster example: `svg` (the bytes of `examples/dusk-poster.svg`) read by the kit's SVG
/// importer, saved as a package (it carries the bytes of any image it names), opened and saved
/// again.
pub fn dusk_poster(svg: &[u8]) -> Result<Vec<u8>, String> {
    let first = VectorDocument::open("dusk-poster.svg", svg)?.save_package()?;
    VectorDocument::open("dusk-poster.kvector", &first)?.save(None)
}

#[cfg(test)]
mod tests {
    /// The committed sample is what [`super::file`] writes.
    #[test]
    fn the_committed_sample_is_what_the_generator_writes() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../web/public/sample/Sample.kvector");
        let committed = std::fs::read(path).unwrap_or_default();
        let made = super::file().unwrap_or_default();
        assert!(!made.is_empty());
        assert!(
            committed == made,
            "{path} is not what the sample generator writes (cargo run -p kition-vector-kit --example sample -- web/public/sample/Sample.kvector)"
        );
    }

    /// The committed dusk poster is what [`super::dusk_poster`] writes from its SVG.
    #[test]
    fn the_committed_dusk_poster_is_what_the_generator_writes() {
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples");
        let svg = std::fs::read(format!("{root}/dusk-poster.svg")).unwrap_or_default();
        let committed = std::fs::read(format!("{root}/dusk-poster.kvector")).unwrap_or_default();
        let made = super::dusk_poster(&svg).unwrap_or_default();
        assert!(!made.is_empty());
        assert!(
            committed == made,
            "examples/dusk-poster.kvector is not what the generator writes (cargo run -p kition-vector-kit --example dusk_poster -- examples/dusk-poster.kvector)"
        );
    }
}
