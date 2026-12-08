//! Kition creates a vector drawing as an SVG that carries its editing data (`kit.json`'s first
//! `creates`), and a drawing whose own file is such an SVG saves as one again: New and the default
//! save write an SVG with the drawing's `.kvector` file in `<metadata>`, which opens as the same
//! drawing. `.kvector` stays a choice, and a drawing read from a `.kvector`, a plain SVG or an SVG
//! another app changed since saves as `.kvector`, never over that SVG.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use kition_kit::{KitDocument, document_content};
use kition_vector_kit::VectorDocument;
use serde_json::{Value, json};

const VOLATILE: &[&str] = kition_vector_kit::EDITOR_STATE;

fn manifest() -> Value {
    serde_json::from_str(include_str!("../../../kit.json")).unwrap()
}

/// The format the drawing's own save writes, as the engine says it (`file.formatOptions`).
fn own_format(doc: &mut VectorDocument) -> String {
    doc.execute("file.formatOptions", json!({})).unwrap()["id"].as_str().unwrap().to_owned()
}

/// `bytes` are SVG markup carrying the drawing's editing data, intact.
fn carries_editing_data(bytes: &[u8]) -> bool {
    let text = String::from_utf8(bytes.to_vec()).unwrap();
    text.contains("<svg") && kition_vector_svg::editing(&text).is_some_and(|editing| editing.intact)
}

fn content(doc: &VectorDocument) -> Value {
    document_content(doc.inspect().unwrap(), VOLATILE)
}

/// A drawing of several families: shapes, type, a swatch, a graphic style, a symbol, a second artboard.
fn draw(doc: &mut VectorDocument) {
    let box_id = doc.execute("shape.rectangle", json!({"x":40,"y":40,"width":120,"height":80})).unwrap()["id"].clone();
    doc.execute("shape.ellipse", json!({"x":200,"y":60,"width":60,"height":60})).unwrap();
    doc.execute("text.add", json!({"x":300,"y":200,"text":"Kition"})).unwrap();
    doc.execute("swatch.new", json!({"name":"Brand","color":{"rgb":"#123456"}})).unwrap();
    doc.execute("graphicStyle.new", json!({"name":"Style","id":box_id})).unwrap();
    doc.execute("symbol.new", json!({"name":"Mark","ids":[box_id]})).unwrap();
    doc.execute("artboard.new", json!({"name":"Back","frame":{"width":400,"height":300}})).unwrap();
    doc.execute("edit.deselectAll", json!({})).unwrap();
}

#[test]
fn kition_creates_an_svg_the_kit_edits_in_place_and_keeps_kvector() {
    let manifest = manifest();
    let creates = manifest["creates"].as_array().unwrap();
    assert_eq!(creates[0]["extension"], "svg", "Kition's New makes the first entry");
    assert_eq!(creates[0]["baseName"], "Untitled vector");
    assert!(creates.iter().any(|entry| entry["extension"] == "kvector"), ".kvector stays a choice");
    let edits = |extension: &str| {
        manifest["formats"]
            .as_array()
            .unwrap()
            .iter()
            .any(|format| format["role"] == "edit" && format["extensions"].as_array().unwrap().iter().any(|listed| listed == extension))
    };
    assert!(edits("svg") && edits("kvector"));
    assert_eq!(manifest["formats"][0]["extensions"][0], "kvector", "the native format stays the first");
}

#[test]
fn a_new_drawing_saves_as_an_svg_with_its_editing_data_that_reopens_as_the_same_drawing() {
    let mut doc = VectorDocument::create("Untitled vector.svg", 1920, 1080).unwrap();
    assert_eq!(own_format(&mut doc), "svg");
    draw(&mut doc);
    let saved = doc.save(None).unwrap();
    assert!(carries_editing_data(&saved), "{}", String::from_utf8_lossy(&saved[..saved.len().min(400)]));
    assert_eq!(doc.save(Some("Untitled vector.svg")).unwrap(), saved, "its own name is the default");

    let mut reopened = VectorDocument::open("Untitled vector.svg", &saved).unwrap();
    assert!(!reopened.dirty());
    assert_eq!(content(&reopened), content(&doc), "the SVG opens as the drawing that was saved");
    assert_eq!(own_format(&mut reopened), "svg");
    assert_eq!(reopened.save(None).unwrap(), saved, "saved again unchanged, it writes the same bytes");

    // The same drawing as .kvector (Save As), and back: nothing the SVG held is lost either way.
    let native = reopened.save(Some("Untitled vector.kvector")).unwrap();
    let mut from_native = VectorDocument::open("Untitled vector.kvector", &native).unwrap();
    assert_eq!(content(&from_native), content(&doc));
    assert_eq!(own_format(&mut from_native), "kvector");
    assert!(from_native.save(Some("Untitled vector.svg")).is_err(), "a .kvector drawing's SVG is an export");
}

#[test]
fn a_new_drawing_made_in_the_editor_saves_as_an_svg_with_its_editing_data() {
    // File › New… in the editor: an engine of its own named as the new file, `file.new` with the
    // chosen size, then its save.
    let mut doc = VectorDocument::create("Card.svg", 1, 1).unwrap();
    doc.execute("file.new", json!({"name":"Card","width":400,"height":300,"artboards":2})).unwrap();
    draw(&mut doc);
    let saved = doc.save(None).unwrap();
    assert!(carries_editing_data(&saved));
    let reopened = VectorDocument::open("Card.svg", &saved).unwrap();
    assert_eq!(content(&reopened), content(&doc));
}

#[test]
fn a_drawing_read_from_another_svg_saves_as_kvector_never_over_that_svg() {
    // A plain SVG: its artwork opens; the kit's save writes .kvector only.
    let plain = br#"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="80"><rect width="40" height="30" fill="red"/></svg>"#;
    let mut doc = VectorDocument::open("Badge.svg", plain).unwrap();
    assert_eq!(own_format(&mut doc), "kvector");
    let refused = doc.save(None).unwrap_err();
    assert!(refused.contains("saving as .svg is an export"), "{refused}");
    let native = doc.save(Some("Badge.kvector")).unwrap();
    VectorDocument::open("Badge.kvector", &native).unwrap();

    // An SVG Kition wrote, changed in another app since: its editing data no longer stands for it.
    let mut made = VectorDocument::create("Logo.svg", 200, 100).unwrap();
    made.execute("shape.rectangle", json!({"x":10,"y":10,"width":50,"height":30})).unwrap();
    let svg = String::from_utf8(made.save(None).unwrap()).unwrap();
    let end = svg.rfind("</svg>").unwrap();
    let edited = format!(r#"{}<circle cx="150" cy="50" r="20"/>{}"#, &svg[..end], &svg[end..]);
    assert!(!carries_editing_data(edited.as_bytes()));
    let mut changed = VectorDocument::open("Logo.svg", edited.as_bytes()).unwrap();
    assert_eq!(own_format(&mut changed), "kvector");
    assert!(changed.save(None).unwrap_err().contains("saving as .svg is an export"));
}
