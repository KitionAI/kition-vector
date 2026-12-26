//! What a save writes and what counts as saved while the person is in the middle of something: a
//! drag held, a text being typed. What the file does not hold yet stays unsaved, alone and in a
//! shared session, where a save writes the KDM state (regressions/issue-save-during-drag); and what
//! comes between a save's bytes and the mark that they were written stays unsaved
//! (regressions/issue-saved-is-what-was-written).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use kition_kit::KitDocument;
use kition_kit::kdm::live_port::LiveRequest;
use kition_kit::tools::{KitTools, PointerAction, PointerButton, ToolMods, ToolPointer};
use kition_vector_kit::VectorDocument;
use serde_json::{Value, json};

const NAME: &str = "Drawing.kvector";

fn run(doc: &mut VectorDocument, command: &str, params: Value) -> Value {
    doc.execute(command, params).unwrap_or_else(|error| panic!("{command}: {error}"))
}

/// Saves as the editor does: the file's bytes, then the mark that they were written.
fn save(doc: &mut VectorDocument) -> VectorDocument {
    let bytes = doc.save(None).unwrap();
    doc.mark_saved();
    VectorDocument::open(NAME, &bytes).unwrap()
}

/// `action` at the drawing's point (`x`, `y`).
fn press(doc: &mut VectorDocument, action: PointerAction, x: f64, y: f64) {
    let origin = doc.inspect().unwrap()["origin"].clone();
    let (ox, oy) = (origin[0].as_f64().unwrap(), origin[1].as_f64().unwrap());
    doc.pointer(&ToolPointer {
        action,
        x: x - ox,
        y: y - oy,
        mods: ToolMods::default(),
        pressure: 1.0,
        zoom: 1.0,
        button: PointerButton::default(),
        clicks: 1,
    })
    .unwrap();
}

/// The first object of the drawing as the engine reads it.
fn first(doc: &VectorDocument) -> Value {
    doc.inspect().unwrap()["layers"][0]["children"][0].clone()
}

fn left(doc: &VectorDocument) -> f64 {
    first(doc)["frame"]["x"].as_f64().unwrap()
}

/// The drawing of a shared session, as a host starts one.
fn shared(mut doc: VectorDocument) -> VectorDocument {
    LiveRequest::Start(1).through(|key| doc.import_changes(key), str::to_owned).unwrap();
    doc
}

/// A rectangle dragged by the Selection tool and held still while the drawing is saved, then let
/// go where it was held.
fn dragged_over_a_save(mut doc: VectorDocument) {
    run(&mut doc, "shape.rectangle", json!({ "x": 100, "y": 100, "width": 80, "height": 60 }));
    assert_eq!(left(&save(&mut doc)), 100.0);
    assert!(!doc.dirty());
    doc.select_tool("selection", 1.0).unwrap();
    press(&mut doc, PointerAction::Down, 140.0, 130.0);
    for x in [150.0, 180.0, 200.0] {
        press(&mut doc, PointerAction::Drag, x, 130.0);
    }
    let shown = left(&doc);
    assert!(shown > 140.0, "the drag moved it: {shown}");
    let during = left(&save(&mut doc));
    assert_eq!(doc.dirty(), (during - shown).abs() > 1e-6, "unsaved exactly while the file ({during}) differs from the drawing ({shown})");
    press(&mut doc, PointerAction::Up, 200.0, 130.0);
    let placed = left(&doc);
    assert_eq!(doc.dirty(), (during - placed).abs() > 1e-6, "the file has {during}, the drawing {placed}");
    assert_eq!(left(&save(&mut doc)), placed, "the next save holds where it was put");
    assert!(!doc.dirty());
}

#[test]
fn a_drag_held_during_a_save_is_unsaved_until_it_is_written() {
    dragged_over_a_save(VectorDocument::create(NAME, 600, 400).unwrap());
}

#[test]
fn a_drag_held_during_a_save_of_a_shared_drawing_is_unsaved_until_it_is_written() {
    dragged_over_a_save(shared(VectorDocument::create(NAME, 600, 400).unwrap()));
}

/// Letters typed, then marked text an input method has not committed, over a save.
fn typed_over_a_save(mut doc: VectorDocument) {
    run(&mut doc, "text.add", json!({ "x": 50, "y": 100, "text": "one", "fontSize": 24 }));
    save(&mut doc);
    doc.select_tool("selection", 1.0).unwrap();
    for action in [PointerAction::Down, PointerAction::Up, PointerAction::Down, PointerAction::Up, PointerAction::DoubleClick] {
        press(&mut doc, action, 70.0, 95.0);
    }
    assert_eq!(doc.tool(), "type");
    KitTools::text(&mut doc, "X", 1.0).unwrap();
    let text = |doc: &VectorDocument| first(doc)["text"].as_str().unwrap().to_owned();
    assert_eq!(text(&doc).len(), 4);
    let during = text(&save(&mut doc));
    assert_eq!(doc.dirty(), during != text(&doc), "the file has {during:?}, the drawing {:?}", text(&doc));
    doc.key("Type:{\"preedit\":{\"text\":\"ni\"}}", ToolMods::default(), 1.0).unwrap();
    let during = text(&save(&mut doc));
    assert_eq!(doc.dirty(), during != text(&doc), "the file has {during:?}, the drawing {:?}", text(&doc));
    doc.select_tool("selection", 1.0).unwrap();
    let after = text(&doc);
    assert_eq!(doc.dirty(), during != after, "the file has {during:?}, the drawing {after:?}");
    assert_eq!(text(&save(&mut doc)), after);
    assert!(!doc.dirty());
}

#[test]
fn text_typed_over_a_save_is_unsaved_until_it_is_written() {
    typed_over_a_save(VectorDocument::create(NAME, 600, 400).unwrap());
}

#[test]
fn text_typed_over_a_save_of_a_shared_drawing_is_unsaved_until_it_is_written() {
    typed_over_a_save(shared(VectorDocument::create(NAME, 600, 400).unwrap()));
}

/// How many objects the drawing's first layer holds.
fn objects(doc: &VectorDocument) -> usize {
    doc.inspect().unwrap()["layers"][0]["children"].as_array().map_or(0, Vec::len)
}

/// A rectangle being drawn is in the bytes a save takes; the drawing is shared before the host has
/// written them, and the rectangle is then given up. What counts as saved is what the file holds,
/// kept with the save, and not what the drawing was when the host answered
/// (regressions/issue-saved-is-what-was-written).
#[test]
fn a_drag_given_up_after_a_save_took_it_is_unsaved() {
    let mut doc = VectorDocument::create(NAME, 600, 400).unwrap();
    save(&mut doc);
    doc.select_tool("rectangle", 1.0).unwrap();
    press(&mut doc, PointerAction::Down, 100.0, 100.0);
    press(&mut doc, PointerAction::Drag, 180.0, 160.0);
    let bytes = doc.save(None).unwrap();
    assert_eq!(objects(&VectorDocument::open(NAME, &bytes).unwrap()), 1, "the file holds the rectangle being drawn");
    let mut doc = shared(doc);
    doc.mark_saved();
    doc.key("Escape", ToolMods::default(), 1.0).unwrap();
    assert_eq!(objects(&doc), 0, "it was given up");
    assert!(doc.dirty(), "the file still holds it");
    assert_eq!(objects(&save(&mut doc)), 0);
    assert!(!doc.dirty());
}

/// What is drawn or written into the discussion between the bytes and the mark is not in the file.
#[test]
fn what_comes_between_a_save_and_its_mark_is_unsaved() {
    let steps = [
        ("shape.rectangle", json!({ "x": 100, "y": 100, "width": 80, "height": 60 })),
        ("comment.add", json!({ "anchor": { "page": "artboard:1", "point": { "x": 30, "y": 25 } }, "body": "Which blue?" })),
    ];
    for (command, params) in steps {
        let mut doc = VectorDocument::create(NAME, 600, 400).unwrap();
        doc.save(None).unwrap();
        run(&mut doc, command, params);
        doc.mark_saved();
        assert!(doc.dirty(), "{command} came after the bytes");
        save(&mut doc);
        assert!(!doc.dirty(), "{command} is saved now");
    }
}
