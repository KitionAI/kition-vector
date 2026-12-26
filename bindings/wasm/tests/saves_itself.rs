//! When a drawing may be written over its own file with nobody asking for it (`canAutosave`, what
//! the page's autosave goes by): a new drawing, and one whose file was read as what the save
//! writes, a `.kvector` or an SVG whose editing data gave the drawing. The name of a file decides
//! nothing (regressions/issue-autosave-own-files). A drawing whose pattern is being edited waits, and
//! stays unsaved (regressions/issue-pattern-stays-unsaved). A save a person asks for goes by the same
//! rule (`ownFormat`): a new `.kvector`, never over the file (regressions/issue-wrong-name-save). What reading the file could not use is
//! said to the person and to an agent (regressions/issue-editing-data-unused-told).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use kition_kit::KitDocument;
use kition_vector_kit::VectorDocument;
use serde_json::{Value, json};

const PLAIN: &[u8] =
    br##"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="100"><rect x="10" y="10" width="80" height="60" fill="#1e3a5f"/></svg>"##;

fn run(doc: &mut VectorDocument, command: &str, params: Value) -> Value {
    doc.execute(command, params).unwrap_or_else(|error| panic!("{command}: {error}"))
}

fn saves_itself(doc: &VectorDocument) -> bool {
    doc.inspect().unwrap()["canAutosave"].as_bool().expect("canAutosave")
}

/// The drawing named `name` with one square, and its file.
fn made(name: &str) -> (VectorDocument, Vec<u8>) {
    let mut doc = VectorDocument::create(name, 400, 300).unwrap();
    run(&mut doc, "shape.rectangle", json!({ "x": 20, "y": 20, "width": 80, "height": 60 }));
    let file = doc.save(None).unwrap();
    doc.mark_saved();
    (doc, file)
}

fn exported(doc: &mut VectorDocument, params: Value) -> Vec<u8> {
    kition_vector_format::base64_decode(run(doc, "file.export", params)["dataBase64"].as_str().unwrap()).unwrap()
}

#[test]
fn a_new_drawing_and_its_own_file_save_themselves() {
    for name in ["Poster.kvector", "Badge.svg"] {
        let (mut doc, file) = made(name);
        assert!(saves_itself(&doc), "{name}, new");
        assert!(saves_itself(&VectorDocument::open(name, &file).unwrap()), "{name}, opened again");
        let (snapshot, blobs) = (doc.snapshot().unwrap(), doc.blobs().unwrap());
        assert!(saves_itself(&VectorDocument::open_with_kdm_state(name, &file, &snapshot, &blobs).unwrap()), "{name}, with its stored state");
    }
}

/// A PDF, another program's SVG or a picture that somebody named `.kvector` is not a drawing's file: a
/// save writes another format over it, which only a person may ask for.
#[test]
fn a_file_of_another_format_waits_for_a_person_whatever_its_name() {
    let (mut doc, native) = made("Poster.kvector");
    let pdf = exported(&mut doc, json!({ "format": "pdf" }));
    let png = exported(&mut doc, json!({ "format": "png" }));
    for (what, bytes) in [("a PDF", pdf.as_slice()), ("a PNG", png.as_slice()), ("another program's SVG", PLAIN)] {
        for name in ["Wrong.kvector", "Wrong.svg"] {
            let mut doc = VectorDocument::open(name, bytes).unwrap();
            assert!(!saves_itself(&doc), "{what} named {name}");
            run(&mut doc, "layer.new", json!({ "name": "Notes" }));
            assert!(!saves_itself(&doc), "{what} named {name}, edited");
        }
    }
    // A `.kvector` file under an SVG's name saves as `.kvector`, which is not that file either.
    assert!(!saves_itself(&VectorDocument::open("Wrong.svg", &native).unwrap()));
}

/// A save under the file's own name, asked for by the editor or by a host, is refused with what to do
/// instead; under another name the drawing is a `.kvector` of its own.
#[test]
fn a_save_by_hand_is_not_written_over_a_file_of_another_format() {
    let (mut doc, native) = made("Poster.kvector");
    let pdf = exported(&mut doc, json!({ "format": "pdf" }));
    let png = exported(&mut doc, json!({ "format": "png" }));
    for (what, bytes) in [("a PDF", pdf.as_slice()), ("a PNG", png.as_slice()), ("another program's SVG", PLAIN)] {
        let mut doc = VectorDocument::open("Wrong.kvector", bytes).unwrap();
        run(&mut doc, "layer.new", json!({ "name": "Notes" }));
        assert_eq!(doc.inspect().unwrap()["ownFormat"], Value::Null, "{what}");
        for name in [None, Some("Wrong.kvector")] {
            let refused = doc.save(name).expect_err(what);
            assert!(refused.contains("another format") && refused.contains("new .kvector"), "{what}: {refused}");
        }
        assert!(doc.dirty(), "{what}: the edit is still to be saved");
        let beside = doc.save(Some("Wrong 2.kvector")).unwrap();
        let mut again = VectorDocument::open("Wrong 2.kvector", &beside).unwrap();
        assert_eq!(again.inspect().unwrap()["layers"].as_array().unwrap().len(), 2, "{what}: the new file holds the edit");
        assert_eq!(again.inspect().unwrap()["ownFormat"], "kvector");
        run(&mut again, "layer.new", json!({}));
        again.save(None).unwrap();
    }
    // The controls: a drawing's own files, a new one's among them.
    let (svg, file) = made("Badge.svg");
    assert_eq!(svg.inspect().unwrap()["ownFormat"], "svg");
    assert_eq!(doc.inspect().unwrap()["ownFormat"], "kvector");
    for (name, bytes) in [("Badge.svg", &file), ("Poster.kvector", &native)] {
        VectorDocument::open(name, bytes).unwrap().save(None).unwrap();
    }
}

/// An SVG whose editing data a newer Kition Vector wrote opens as the art it shows, also when the
/// host stored the drawing's KDM state: its save would replace the data with that art.
#[test]
fn an_svg_whose_editing_data_did_not_read_waits_for_a_person() {
    let (mut doc, file) = made("Badge.svg");
    let drawing = kdm_model::file::load(&doc.save_package().unwrap()).unwrap();
    let mut parts = kition_vector_format::read(&doc.save_package().unwrap()).unwrap();
    let content = String::from_utf8(parts.content.clone()).unwrap();
    let version = format!("\"schemaVersion\":{}", parts.meta.schema_version);
    assert!(content.contains(&version), "{}", &content[..200.min(content.len())]);
    parts.content = content.replacen(&version, "\"schemaVersion\":99", 1).into_bytes();
    parts.meta.schema_version = 99;
    let newer = kition_vector_format::write(&parts).unwrap();
    let svg = kition_vector_engine::cmd::fileio::svg_with_editing_data(&drawing, &newer).unwrap();
    let (snapshot, blobs) = (doc.snapshot().unwrap(), doc.blobs().unwrap());
    let opened = [
        VectorDocument::open("Badge.svg", &svg).unwrap(),
        VectorDocument::open_with_kdm_state("Badge.svg", &svg, &snapshot, &blobs).unwrap(),
        VectorDocument::open_with_kdm_state_keeping("Badge.svg", &svg, &snapshot, &blobs, true).unwrap(),
    ];
    for (how, mut doc) in opened.into_iter().enumerate() {
        assert!(!saves_itself(&doc), "opened way {how}");
        assert_eq!(doc.inspect().unwrap()["editingDataUnused"], "unreadable", "opened way {how}");
        assert_eq!(run(&mut doc, "file.formatOptions", json!({}))["id"], "kvector", "its save writes a .kvector beside it, way {how}");
    }
    // The control: the same drawing with editing data that reads.
    assert!(saves_itself(&VectorDocument::open("Badge.svg", &file).unwrap()));
}

/// The markup was changed by another program after the drawing was saved: the art it shows opens,
/// and both the person's editor and an agent's read say that the editing data was not used.
#[test]
fn editing_data_that_no_longer_fits_the_markup_is_told() {
    let (_, file) = made("Badge.svg");
    let text = String::from_utf8(file.clone()).unwrap();
    let changed = text.replacen("</svg>", "<rect x=\"200\" y=\"10\" width=\"20\" height=\"20\"/></svg>", 1);
    assert_ne!(changed, text);
    let doc = VectorDocument::open("Badge.svg", changed.as_bytes()).unwrap();
    assert!(!saves_itself(&doc));
    assert_eq!(doc.inspect().unwrap()["editingDataUnused"], "changed");
    let warnings = doc.agent_inspect().unwrap()["warnings"].clone();
    assert_eq!(warnings.as_array().unwrap().len(), 1, "{warnings}");
    assert!(warnings[0].as_str().unwrap().contains("changed in another app"), "{warnings}");
    // A file with nothing left unused says nothing: its own, and one that never had editing data.
    for bytes in [file.as_slice(), PLAIN] {
        let doc = VectorDocument::open("Badge.svg", bytes).unwrap();
        assert_eq!(doc.inspect().unwrap().get("editingDataUnused"), None);
        assert_eq!(doc.agent_inspect().unwrap().get("warnings"), None);
    }
}

/// A space another program changed in a text of the SVG is such a change too: the text opens as the
/// file has it, and no save puts the old one back (regressions/issue-svg-text-spaces).
#[test]
fn a_space_changed_in_a_text_of_the_svg_is_not_saved_over() {
    let (mut doc, _) = made("Badge.svg");
    run(&mut doc, "text.add", json!({ "x": 30, "y": 150, "text": "Open daily" }));
    let file = String::from_utf8(doc.save(None).unwrap()).unwrap();
    assert!(saves_itself(&VectorDocument::open("Badge.svg", file.as_bytes()).unwrap()), "the control: as it was saved");
    let changed = file.replacen("Open daily", "Open  daily", 1);
    assert_ne!(changed, file, "{file}");
    let doc = VectorDocument::open("Badge.svg", changed.as_bytes()).unwrap();
    let read = doc.inspect().unwrap();
    assert_eq!((&read["editingDataUnused"], &read["ownFormat"]), (&json!("changed"), &Value::Null));
    assert!(read["layers"].to_string().contains("Open  daily"), "the text as the file has it: {}", read["layers"]);
    assert!(!saves_itself(&doc));
}

/// While a pattern is edited its tile is in no file: nothing is written without a person asking, and
/// the drawing stays unsaved after a Save too, until Done and the save after it.
#[test]
fn a_drawing_whose_pattern_is_edited_waits_and_stays_unsaved_until_done() {
    let (mut doc, _) = made("Poster.kvector");
    let square = doc.inspect().unwrap()["layers"][0]["children"][0]["id"].clone();
    run(&mut doc, "select.set", json!({ "ids": [square] }));
    assert!(!doc.dirty() && saves_itself(&doc));
    run(&mut doc, "object.pattern.make", json!({ "name": "Dots", "width": 100, "height": 100 }));
    run(&mut doc, "shape.rectangle", json!({ "x": 30, "y": 30, "width": 10, "height": 10 }));
    assert!(!saves_itself(&doc), "the tile being drawn would be left out");
    let tile = |file: &[u8]| kdm_model::file::load(file).unwrap().pattern("Dots").map_or(0, |pattern| pattern.art.len());
    let during = doc.save(None).unwrap();
    doc.mark_saved();
    assert!(tile(&during) < 2, "the control: the file has not the square just drawn");
    assert!(doc.dirty(), "so the drawing is not saved");
    run(&mut doc, "object.pattern.done", json!({}));
    assert!(doc.dirty() && saves_itself(&doc));
    let after = doc.save(None).unwrap();
    doc.mark_saved();
    assert_eq!(tile(&after), 2);
    assert!(!doc.dirty());
}
