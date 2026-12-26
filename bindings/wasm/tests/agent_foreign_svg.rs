//! One rule for every call an agent makes, whoever carries it: Vector does not write over an SVG
//! another program made, so an agent's step that changes one is refused before it runs, through the
//! person's editor as in the headless kit, Undo and Redo among them. A person's own steps are never
//! refused (regressions/issue-foreign-svg-agent-anywhere).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use kition_kit::KitDocument;
use kition_vector_engine::Origin;
use kition_vector_kit::VectorDocument;
use serde_json::{Value, json};

const FOREIGN: &[u8] =
    br##"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="100"><rect x="10" y="10" width="80" height="60" fill="#1e3a5f"/></svg>"##;

fn agent(doc: &mut VectorDocument, command: &str, params: Value) -> Result<Value, String> {
    doc.execute_as(command, params, &Origin::agent("agent:test"))
}

fn square(x: f64) -> Value {
    json!({ "frame": { "x": x, "y": 5, "width": 10, "height": 10 } })
}

/// How many objects the drawing's first layer holds.
fn objects(doc: &VectorDocument) -> usize {
    doc.inspect().unwrap()["layers"][0]["children"].as_array().unwrap().len()
}

#[test]
fn an_agents_step_on_another_programs_svg_is_refused_in_the_persons_editor_too() {
    let mut doc = VectorDocument::open("Logo.svg", FOREIGN).unwrap();
    let error = agent(&mut doc, "shape.rectangle", square(5.0)).expect_err("Vector does not write over it");
    assert!(error.contains("another program") && error.contains(".kvector"), "{error}");
    assert!(!doc.dirty(), "nothing ran");
    assert!(agent(&mut doc, "file.properties", json!({})).is_ok(), "what only reads goes on");
    // The person draws in it, and saves it as a .kvector; an agent does not undo what the person did.
    doc.execute("shape.rectangle", json!({ "x": 5, "y": 5, "width": 10, "height": 10 })).unwrap();
    assert_eq!(objects(&doc), 2);
    assert!(agent(&mut doc, "edit.undo", json!({})).is_err());
    doc.execute("edit.undo", json!({})).unwrap();
    assert_eq!(objects(&doc), 1, "the person's own undo runs");
    // The same drawing as a .kvector takes an agent's steps.
    let mut doc = VectorDocument::open("Logo.kvector", &doc.save(Some("Logo.kvector")).unwrap()).unwrap();
    agent(&mut doc, "shape.rectangle", square(5.0)).unwrap();
}

/// Another program's SVG that somebody named `.kvector` is not written over either: the agent is told
/// before its step runs, as for the same file under its own name (regressions/issue-wrong-name-save).
#[test]
fn an_agents_step_on_a_file_of_another_format_named_kvector_is_refused() {
    let mut doc = VectorDocument::open("Logo.kvector", FOREIGN).unwrap();
    let error = agent(&mut doc, "shape.rectangle", square(5.0)).expect_err("Vector does not write over it");
    assert!(error.contains("another format") && error.contains("new .kvector"), "{error}");
    assert!(!doc.dirty(), "nothing ran");
    assert!(agent(&mut doc, "file.properties", json!({})).is_ok(), "what only reads goes on");
    doc.execute("shape.rectangle", json!({ "x": 5, "y": 5, "width": 10, "height": 10 })).unwrap();
    assert_eq!(objects(&doc), 2, "the person draws");
}

/// An SVG Vector saved, drawn in by an agent, then changed by another program: from then on it is
/// that program's file, and the agent's Undo would change the drawing with nowhere to write it.
#[test]
fn an_agents_undo_is_refused_once_another_program_changed_the_svg() {
    let mut live = VectorDocument::create("Badge.svg", 200, 100).unwrap();
    agent(&mut live, "shape.rectangle", square(5.0)).unwrap();
    let file = String::from_utf8(live.save(None).unwrap()).unwrap();
    live.mark_saved();
    let changed = file.replacen("</svg>", "<rect x=\"100\" y=\"10\" width=\"20\" height=\"20\"/></svg>", 1);
    assert_ne!(changed, file);
    let fresh = VectorDocument::open("Badge.svg", changed.as_bytes()).unwrap();
    assert_eq!(live.reconcile_reread(&fresh), Ok(true));
    let before = objects(&live);
    for command in ["edit.undo", "edit.redo"] {
        let error = agent(&mut live, command, json!({})).expect_err("a change with nowhere to write it");
        assert!(error.contains("another program"), "{command}: {error}");
    }
    assert_eq!((objects(&live), live.dirty()), (before, false), "nothing ran");
    live.execute("layer.new", json!({ "name": "Notes" })).unwrap();
    assert!(live.dirty(), "the person goes on drawing");
}
