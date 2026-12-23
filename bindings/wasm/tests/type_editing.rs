//! Type by hand in the editor (feature vector.editor.type): what
//! `inspect()` reports of the Type tool (`typing`: the text edited, its selected characters, the caret
//! line, the Character and Paragraph panels' attributes, what new type is set in), the page's `Type:`
//! requests (an input method's marked text, a new click count, new type's size), a selection
//! tool's double-click putting the caret where it was clicked (regressions/issue-dblclick-caret), and
//! a colour given to selected characters colouring only them (regressions/issue-range-colour).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use kition_kit::KitDocument;
use kition_kit::tools::{KitTools, PointerAction, PointerButton, ToolMods, ToolPointer};
use kition_vector_kit::VectorDocument;
use serde_json::{Value, json};

fn run(doc: &mut VectorDocument, command: &str, params: Value) -> Value {
    doc.execute(command, params).unwrap_or_else(|error| panic!("{command}: {error}"))
}

fn typing(doc: &VectorDocument) -> Value {
    doc.inspect().unwrap()["typing"].clone()
}

/// A press of `action` at the drawing's point (`x`, `y`).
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

fn request(doc: &mut VectorDocument, body: Value) {
    doc.key(&format!("Type:{body}"), ToolMods::default(), 1.0).unwrap();
}

fn text_of(doc: &VectorDocument, id: &Value) -> String {
    let inspected = doc.inspect().unwrap();
    let layers = inspected["layers"].as_array().unwrap();
    let found = layers.iter().flat_map(|layer| layer["children"].as_array().unwrap()).find(|node| node["id"] == *id).unwrap();
    found["text"].as_str().unwrap().to_owned()
}

#[test]
fn inspect_reports_the_type_edited_and_its_attributes() {
    let mut doc = VectorDocument::create("type.kvector", 600, 400).unwrap();
    let id = run(&mut doc, "text.add", json!({ "x": 50, "y": 100, "text": "Hello world", "fontSize": 24 }))["id"].clone();
    // Selected, not edited: the whole object's attributes, no caret.
    let shown = typing(&doc);
    assert_eq!(shown["editing"], Value::Null);
    assert_eq!(shown["caret"], Value::Null);
    assert_eq!(shown["character"]["fontSize"], json!(24.0));
    assert_eq!(shown["paragraph"]["align"], "auto");
    // "world" at 36: the object's sizes differ (null, named in `mixed`).
    run(&mut doc, "text.setRangeStyle", json!({ "id": id, "start": 6, "end": 11, "fontSize": 36 }));
    let shown = typing(&doc);
    assert_eq!(shown["character"]["fontSize"], Value::Null, "{shown}");
    assert!(shown["character"]["mixed"].as_array().unwrap().contains(&json!("fontSize")), "{shown}");
    // Nothing selected: no attributes, and new type's defaults are the engine's (null).
    run(&mut doc, "edit.deselectAll", json!({}));
    let shown = typing(&doc);
    assert_eq!(shown["character"], Value::Null);
    assert_eq!(shown["newType"], json!({ "fontFamily": null, "fontStyle": null, "fontSize": null }));
    // New type's size, set with nothing selected, whichever tool is chosen.
    request(&mut doc, json!({ "newType": { "fontSize": 30 } }));
    assert_eq!(typing(&doc)["newType"]["fontSize"], json!(30.0));
}

#[test]
fn a_selection_tools_double_click_puts_the_caret_where_it_was_clicked() {
    let mut doc = VectorDocument::create("type.kvector", 600, 400).unwrap();
    let id = run(&mut doc, "text.add", json!({ "x": 50, "y": 100, "text": "Hello world", "fontSize": 24 }))["id"].clone();
    doc.select_tool("selection", 1.0).unwrap();
    for action in [PointerAction::Down, PointerAction::Up, PointerAction::Down, PointerAction::Up, PointerAction::DoubleClick] {
        press(&mut doc, action, 70.0, 95.0);
    }
    assert_eq!(doc.tool(), "type");
    let shown = typing(&doc);
    assert_eq!(shown["editing"], id);
    assert_eq!(shown["start"], shown["end"], "a caret, not the word: {shown}");
    let caret = shown["start"].as_u64().unwrap();
    assert!((1..5).contains(&caret), "between the letters clicked: {shown}");
    assert!(shown["caret"].as_array().is_some_and(|line| line.len() == 4), "{shown}");
    // Typing inserts there; choosing the Type tool afterwards (the page's switch) keeps editing.
    KitTools::text(&mut doc, "!", 1.0).unwrap();
    doc.select_tool("type", 1.0).unwrap();
    let text = text_of(&doc, &id);
    assert_eq!(text.len(), 12, "{text}");
    assert_eq!(text.replace('!', ""), "Hello world");
    assert_eq!(typing(&doc)["editing"], id);
}

/// Undo is offered for what is being typed (engine contract E6, E14a; regressions/issue-undo-typing):
/// in a drawing just opened, whose history is empty, the letters typed into its text are the
/// person's to take back. Before, Undo was off and refused until the typing ended.
#[test]
fn undo_is_offered_while_typing_and_takes_the_typing_back() {
    let mut made = VectorDocument::create("type.kvector", 600, 400).unwrap();
    run(&mut made, "text.add", json!({ "x": 50, "y": 100, "text": "Hello world", "fontSize": 24 }));
    let mut doc = VectorDocument::open("type.kvector", &made.save(None).unwrap()).unwrap();
    let offered = |doc: &VectorDocument| {
        let shown = doc.inspect().unwrap();
        let undo = doc.commands().into_iter().find(|command| command.id == "edit.undo").unwrap();
        (shown["canUndo"].as_bool().unwrap(), shown["canRedo"].as_bool().unwrap(), undo.enabled)
    };
    doc.select_tool("type", 1.0).unwrap();
    press(&mut doc, PointerAction::Down, 70.0, 95.0);
    press(&mut doc, PointerAction::Up, 70.0, 95.0);
    let id = typing(&doc)["editing"].clone();
    assert_eq!(text_of(&doc, &id), "Hello world");
    assert_eq!(offered(&doc), (false, false, false), "a caret changes nothing");
    KitTools::text(&mut doc, "!", 1.0).unwrap();
    assert_eq!(text_of(&doc, &id).len(), 12);
    assert_eq!(offered(&doc), (true, false, true));
    assert!(doc.undo().unwrap().0);
    assert_eq!(text_of(&doc, &id), "Hello world");
    assert_eq!(offered(&doc), (false, true, false));
    assert!(doc.redo().unwrap().0);
    assert_eq!(text_of(&doc, &id).len(), 12);
}

/// Editing the same type again (regressions/issue-dblclick-again): type edited,
/// Escape, V, and a double-click at the same place a moment later put the caret there again. Before,
/// the Type tool still counted its last clicks there, so the click the double-click hands it was its
/// second and selected the word, which the next key replaced.
#[test]
fn a_second_double_click_on_type_just_edited_puts_the_caret_again() {
    let mut doc = VectorDocument::create("type.kvector", 600, 400).unwrap();
    let id = run(&mut doc, "text.add", json!({ "x": 50, "y": 100, "text": "Hello world", "fontSize": 24 }))["id"].clone();
    for round in 0..2 {
        doc.select_tool("selection", 1.0).unwrap();
        for action in [PointerAction::Down, PointerAction::Up, PointerAction::Down, PointerAction::Up, PointerAction::DoubleClick] {
            press(&mut doc, action, 70.0, 95.0);
        }
        assert_eq!(doc.tool(), "type");
        let shown = typing(&doc);
        assert_eq!(shown["editing"], id, "round {round}");
        assert_eq!(shown["start"], shown["end"], "round {round}: a caret, not the word: {shown}");
        KitTools::text(&mut doc, "!", 1.0).unwrap();
        doc.key("Escape", ToolMods::default(), 1.0).unwrap();
    }
    let text = text_of(&doc, &id);
    assert_eq!(text.replace('!', ""), "Hello world", "{text}");
    assert_eq!(text.matches('!').count(), 2, "{text}");
}

#[test]
fn an_input_methods_marked_text_shows_in_place_and_its_commit_lands_once() {
    let mut doc = VectorDocument::create("type.kvector", 600, 400).unwrap();
    let id = run(&mut doc, "text.add", json!({ "x": 50, "y": 100, "text": "AB", "fontSize": 24 }))["id"].clone();
    doc.select_tool("type", 1.0).unwrap();
    press(&mut doc, PointerAction::Down, 52.0, 95.0);
    press(&mut doc, PointerAction::Up, 52.0, 95.0);
    assert_eq!(typing(&doc)["editing"], id);
    request(&mut doc, json!({ "preedit": { "text": "zhong" } }));
    let shown = typing(&doc);
    assert_eq!(shown["composing"], json!(true));
    assert!(text_of(&doc, &id).contains("zhong"), "{}", text_of(&doc, &id));
    KitTools::text(&mut doc, "中", 1.0).unwrap();
    let text = text_of(&doc, &id);
    assert!(text.contains('中') && !text.contains("zhong"), "{text}");
    assert_eq!(typing(&doc)["composing"], json!(false));
    // A composition given up (an empty marked text) leaves nothing behind.
    request(&mut doc, json!({ "preedit": { "text": "wen" } }));
    request(&mut doc, json!({ "preedit": { "text": "" } }));
    assert_eq!(text_of(&doc, &id), text);
    // A request that is not JSON is refused, not a crash.
    assert!(doc.key("Type:{nope", ToolMods::default(), 1.0).is_err());
}

#[test]
fn a_colour_given_to_selected_characters_colours_only_them() {
    let mut doc = VectorDocument::create("type.kvector", 600, 400).unwrap();
    let id =
        run(&mut doc, "text.add", json!({ "x": 50, "y": 100, "text": "Hello world", "fontSize": 24, "color": {"rgb": "#000000"} }))["id"].clone();
    doc.select_tool("type", 1.0).unwrap();
    press(&mut doc, PointerAction::Down, 52.0, 95.0);
    press(&mut doc, PointerAction::Up, 52.0, 95.0);
    doc.key("Home", ToolMods::default(), 1.0).unwrap();
    for _ in 0..5 {
        doc.key("ArrowRight", ToolMods::default(), 1.0).unwrap();
    }
    for _ in 0..5 {
        doc.key("ArrowRight", ToolMods { shift: true, ..ToolMods::default() }, 1.0).unwrap();
    }
    let shown = typing(&doc);
    assert_eq!((shown["start"].as_u64(), shown["end"].as_u64()), (Some(5), Some(10)), "{shown}");
    run(&mut doc, "paint.setFill", json!({ "color": {"rgb": "#e03131"} }));
    let runs = run(&mut doc, "text.getRange", json!({ "id": id }))["runs"].clone();
    let colours: Vec<(String, String)> =
        runs.as_array().unwrap().iter().map(|r| (r["text"].as_str().unwrap().to_owned(), r["style"]["fill"].to_string())).collect();
    assert_eq!(colours.len(), 3, "{colours:?}");
    assert_eq!(colours[1].0, " worl");
    assert_ne!(colours[0].1, colours[1].1, "{colours:?}");
    assert_eq!(colours[0].1, colours[2].1, "the characters outside the selection keep their colour: {colours:?}");
    // The panels read the selected characters' colour.
    assert_eq!(typing(&doc)["character"]["fill"], json!({"kind": "solid", "color": {"rgb": "#E03131"}}));
    // With the type selected but not edited, the colour is the whole object's again.
    doc.key("Escape", ToolMods::default(), 1.0).unwrap();
    run(&mut doc, "paint.setFill", json!({ "color": {"rgb": "#2266ff"} }));
    let runs = run(&mut doc, "text.getRange", json!({ "id": id }))["runs"].clone();
    let fills: Vec<String> = runs.as_array().unwrap().iter().map(|r| r["style"]["fill"].to_string()).collect();
    assert!(fills.windows(2).all(|pair| pair[0] == pair[1]), "every character takes it: {fills:?}");
    assert_eq!(typing(&doc)["character"]["fill"], json!({"kind": "solid", "color": {"rgb": "#2266FF"}}));
}
