//! An agent working through the person's open editor meets the same face as through the headless
//! kit (one way per thing, 2026-12-11): the page's engine never turns the process-wide agent face
//! on, so each call says whose it is. `agent_inspect` and `agent_commands` (the editor's
//! `ai/inspect` and `ai/commands`) answer the agent's read and the offered commands in their one
//! form; a step with an agent origin (`executeAs`, on the document and on a draft alike) runs in
//! the agent's form and is refused a person's command; a premise read (`ai/premise`), only ever
//! asked for an agent's write, reads the agent's form. The person's own reads and commands stay
//! the editor's. A test binary of its own: the agent face is the process's.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::collections::BTreeSet;

use kition_kit::KitDocument;
use kition_vector_engine::Origin;
use kition_vector_kit::VectorDocument;
use serde_json::{Value, json};

/// Every object id a read names, as written.
fn ids(value: &Value, out: &mut Vec<Value>) {
    match value {
        Value::Object(map) => {
            for (key, item) in map {
                if key == "id" {
                    out.push(item.clone());
                }
                ids(item, out);
            }
        }
        Value::Array(items) => items.iter().for_each(|item| ids(item, out)),
        _ => {}
    }
}

#[test]
fn an_agent_through_the_editor_reads_and_runs_the_agents_face_and_the_person_keeps_the_editors() {
    assert!(!kition_vector_kit::hosting::agent_face(), "the page's engine serves the person");
    let mut doc = VectorDocument::create("Editor.kvector", 400, 300).unwrap();
    let agent = Origin::agent("agent:editor");

    // An agent's step in the agent's form: a typed `as`-free create, its answer a typed id.
    let made = doc
        .execute_as("shape.rectangle", json!({"frame": {"x": 20, "y": 20, "width": 80, "height": 50}, "name": "Box"}), &agent)
        .unwrap_or_else(|error| panic!("the agent's form runs through the editor: {error}"));
    let id = made["id"].as_str().unwrap_or_else(|| panic!("a typed id: {made}")).to_owned();
    assert!(id.starts_with("shape:"), "{made}");
    doc.execute_as("object.setProps", json!({"ids": [id], "opacity": 0.5}), &agent)
        .unwrap_or_else(|error| panic!("object.setProps by its typed id: {error}"));

    // A person's command is not run for the agent, naming where the agent's commands are.
    let refused = doc.execute_as("layer.newSublayer", json!({}), &agent).unwrap_err();
    assert!(refused.starts_with("unknown-command:") && refused.contains("vector_commands"), "{refused}");

    // The agent's read: typed ids, the object as the agent wrote it.
    let read = doc.agent_inspect().unwrap();
    let mut named = Vec::new();
    ids(&read, &mut named);
    assert!(!named.is_empty(), "{read}");
    assert!(named.iter().all(|id| id.as_str().is_some_and(|id| id.contains(':'))), "every id typed: {named:?}");
    assert!(named.contains(&json!(id)), "{read}");

    // The person's read stays the editor's: the engine's numbers.
    let mut person = Vec::new();
    ids(&doc.inspect().unwrap(), &mut person);
    assert!(person.iter().any(Value::is_u64), "{person:?}");

    // The offered commands in their one form; the person's list is the editor's.
    let offered = doc.agent_commands();
    for kept in kition_vector_engine::agent::catalog::kept().into_iter().filter(|kept| !matches!(kept.id, "edit.undo" | "edit.redo")) {
        let command = offered.iter().find(|command| command.id == kept.id).unwrap_or_else(|| panic!("{} offered", kept.id));
        let members = |schema: &Value| schema.as_object().map(|m| m.keys().cloned().collect::<BTreeSet<_>>()).unwrap_or_default();
        assert_eq!(members(command.schema.as_ref().unwrap()), members(&kept.schema), "{}", kept.id);
    }
    let editor: BTreeSet<String> = doc.commands().into_iter().map(|command| command.id).collect();
    let rectangle = doc.commands().into_iter().find(|command| command.id == "shape.rectangle").unwrap();
    assert_ne!(rectangle.schema, offered.iter().find(|command| command.id == "shape.rectangle").unwrap().schema, "the editor keeps its own form");
    assert!(editor.contains("layer.newSublayer"), "the person's commands stay listed for the editor");

    // A premise read is the agent's: its write's premises name the object by its typed id.
    let step = kition_kit::PremiseStep::default();
    let under = doc.under_step("object.setProps", &json!({"ids": [id], "opacity": 0.25}), &step).unwrap().expect("premises of a kept write");
    let text = serde_json::to_string(&under).unwrap();
    assert!(text.contains(&id), "{text}");

    // The person's own edit, with no origin, runs in the editor's form as before.
    let person_made = doc.execute("shape.rectangle", json!({"x": 150, "y": 40, "width": 30, "height": 30})).unwrap();
    assert!(person_made["id"].is_u64(), "{person_made}");
}
