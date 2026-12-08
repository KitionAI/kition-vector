//! The committed drawings the kit makes itself, natively (no WebAssembly build):
//!
//! - the editor's sample (`web/public/sample/Sample.kvector`, [`file`]): a few coloured shapes on
//!   two layers, made with the kit's commands. `web/scripts/sample.mjs` makes the same drawing
//!   through a WebAssembly build; change the script and [`drawing`] together.
//!   `cargo run -p kition-vector-kit --example sample -- web/public/sample/Sample.kvector`
//! - the dusk poster example (`examples/dusk-poster.kvector`, [`dusk_poster`]): its SVG,
//!   `examples/dusk-poster.svg`, read by the kit's own importer, with what an SVG cannot say given
//!   back: the shapes that are rectangles, rounded rectangles and ellipses are live shapes again, the
//!   layer is the drawing's first object (id 1), and names have their spaces.
//!   `cargo run -p kition-vector-kit --example dusk_poster -- examples/dusk-poster.kvector`
//!
//! Each file is written in the settled form a save, an open and a save again give, so the drawing
//! opened and saved unchanged is the same bytes, and with the File Info dates fixed at
//! [`GENERATED_AT`] (a new drawing would take the clock's), so every run writes the same bytes.

use std::sync::Arc;

use kition_kit::KitDocument;
use kition_vector_doc::{Document, LiveShape, NodeId, NodeKind};
use kition_vector_geom::shapes::CornerKind;
use kition_vector_geom::{Affine, PathData};
use serde_json::{Value, json};

use crate::VectorDocument;

/// The File Info date (2026-11-09, Unix seconds) every committed drawing records as its creation.
pub const GENERATED_AT: i64 = 1_794_182_400;

/// Fixes `doc`'s File Info dates at [`GENERATED_AT`] (created; no modified date).
pub(crate) fn pin_dates(doc: &mut Document) {
    doc.metadata.created = Some(GENERATED_AT);
    doc.metadata.modified = None;
}

/// [`pin_dates`] on the open drawing of `doc`.
pub(crate) fn pin_drawing_dates(doc: &mut VectorDocument) {
    if let Some(state) = doc.session.active_mut() {
        pin_dates(Arc::make_mut(&mut state.doc));
    }
}

/// The sample drawing.
pub fn drawing() -> Result<VectorDocument, String> {
    let mut doc = VectorDocument::create("Sample.kvector", 800, 600)?;
    pin_drawing_dates(&mut doc);
    let mut run = |command: &str, params: Value| doc.execute(command, params).map(drop).map_err(|error| format!("{command}: {error}"));
    run("shape.rectangle", json!({ "x": 80, "y": 120, "width": 260, "height": 180, "radius": 24 }))?;
    run("paint.setFill", json!({ "color": {"rgb": "#5645d4"} }))?;
    run("paint.toggleActive", json!({}))?;
    run("paint.none", json!({}))?;
    run("paint.toggleActive", json!({}))?;
    run("shape.ellipse", json!({ "x": 400, "y": 140, "width": 180, "height": 180 }))?;
    run("paint.setFill", json!({ "color": {"rgb": "#f2a93b"} }))?;
    run("layer.new", json!({ "name": "Details" }))?;
    run("shape.star", json!({ "cx": 640, "cy": 420, "radius1": 70, "radius2": 32 }))?;
    run("paint.setFill", json!({ "color": {"rgb": "#2e9e6b"} }))?;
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
    let imported = VectorDocument::open("dusk-poster.svg", svg)?;
    let mut doc = (*imported.active()?.doc).clone();
    pin_dates(&mut doc);
    let spaced = |name: &mut Option<String>| {
        if let Some(name) = name {
            *name = name.replace('_', " ");
        }
    };
    let Some(layer) = doc.layers.first_mut() else { return Err("the SVG has no layer".into()) };
    let layer = Arc::make_mut(layer);
    layer.id = NodeId(1);
    spaced(&mut layer.name);
    if let NodeKind::Layer { children, .. } = &mut layer.kind {
        for child in children {
            let child = Arc::make_mut(child);
            spaced(&mut child.name);
            if let NodeKind::Path { path, live, .. } = &mut child.kind
                && live.is_none()
                && let Some(shape) = live_shape(path)
            {
                *path = shape.to_path();
                *live = Some(shape);
            }
        }
    }
    doc.fix_next_id();
    let first = kdm_model::file::save(&doc);
    VectorDocument::open("dusk-poster.kvector", &first)?.save(None)
}

/// The absolute area a path encloses.
fn area(path: &PathData) -> f64 {
    path.subpaths.iter().map(|subpath| subpath.area()).sum::<f64>().abs()
}

/// The live shape an imported path draws, when it is one: an upright rectangle (with four equal
/// round corners) or an ellipse filling its box, found by its box and the area it encloses.
fn live_shape(path: &PathData) -> Option<LiveShape> {
    if path.subpaths.len() != 1 || !path.is_closed() {
        return None;
    }
    let bounds = path.bounds()?;
    let (w, h) = (bounds.width(), bounds.height());
    if w <= 0.0 || h <= 0.0 {
        return None;
    }
    let xf = Affine::translate((bounds.x0, bounds.y0));
    let held = area(path);
    let full = w * h;
    let fits = |shape: LiveShape, tolerance: f64| -> Option<LiveShape> {
        let drawn = shape.to_path();
        let same_box = drawn.bounds().is_some_and(|b| {
            (b.x0 - bounds.x0).abs() < 1e-6 && (b.y0 - bounds.y0).abs() < 1e-6 && (b.x1 - bounds.x1).abs() < 1e-6 && (b.y1 - bounds.y1).abs() < 1e-6
        });
        (same_box && (area(&drawn) - held).abs() <= tolerance).then_some(shape)
    };
    let rectangle = |radius: f64| LiveShape::Rectangle { w, h, radii: [radius; 4], kinds: [CornerKind::Round; 4], xf };
    if (held - full).abs() <= 1e-9 * full {
        return fits(rectangle(0.0), 1e-9 * full);
    }
    // A rounded rectangle lacks (4 - pi) r^2 of its box.
    let corners = full - held;
    let radius = (corners / (4.0 - std::f64::consts::PI)).max(0.0).sqrt();
    if radius > 1e-6
        && radius <= w.min(h) / 2.0 * 1.01
        && let Some(shape) = fits(rectangle(radius.min(w.min(h) / 2.0)), 0.02 * corners)
    {
        return Some(shape);
    }
    fits(LiveShape::Ellipse { w, h, pie: (0.0, 360.0), xf }, 1e-3 * full)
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
