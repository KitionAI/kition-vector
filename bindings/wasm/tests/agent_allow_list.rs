//! The kit's own check is an allow-list (agent-interface standard, section 4): every engine command
//! is in exactly one of three lists, the commands an agent is offered (`agent::catalog`), the
//! commands every kit shares with the host (`file.inspect`, `file.render`, `file.export`, which
//! Kition's own tools run), and `kit.json`'s `agent.editorOnly`; and the kit itself, served to
//! agents, refuses an agent's call of every command that is not offered, whatever `kit.json` says,
//! so a command added to the engine later is closed to agents until it is offered.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::collections::BTreeSet;

use kition_kit::KitDocument;
use kition_vector_engine::Origin;
use kition_vector_kit::VectorDocument;
use serde_json::{Value, json};

/// The commands Kition's own tools run for every kit (`vector_inspect`, `vector_preview`,
/// `vector_export`), listed by name.
const SHARED: &[&str] = &["file.inspect", "file.render", "file.export"];

fn offered() -> BTreeSet<String> {
    let mut all: BTreeSet<String> = kition_vector_engine::agent::catalog::kept().into_iter().map(|k| k.id.to_owned()).collect();
    all.extend(kition_vector_engine::agent::catalog::PASSTHROUGH.iter().map(|id| (*id).to_owned()));
    all
}

fn editor_only() -> BTreeSet<String> {
    let manifest: Value = serde_json::from_str(include_str!("../../../kit.json")).unwrap();
    manifest["agent"]["editorOnly"].as_object().unwrap().keys().filter(|key| !key.contains('#')).cloned().collect()
}

#[test]
fn every_engine_command_is_in_exactly_one_list_and_the_kit_refuses_an_agent_all_it_does_not_offer() {
    // The engine's commands, as the person's editor lists them.
    let engine: Vec<String> = VectorDocument::create("Plan.kvector", 400, 300).unwrap().commands().into_iter().map(|c| c.id).collect();
    assert!(engine.len() > 600, "{}", engine.len());
    let (offered, closed) = (offered(), editor_only());
    for id in &engine {
        let lists = [offered.contains(id), SHARED.contains(&id.as_str()), closed.contains(id)];
        assert_eq!(lists.iter().filter(|listed| **listed).count(), 1, "{id}: offered, shared, editorOnly = {lists:?}");
    }
    for id in &offered {
        assert!(!closed.contains(id), "{id} is offered and kept for a person");
    }
    // Served to agents, the kit runs an agent's call only of what it offers.
    kition_vector_kit::hosting::serve_agents();
    let mut doc = VectorDocument::create("Plan.kvector", 400, 300).unwrap();
    let before = doc.save(None).unwrap();
    let agent = Origin::agent("agent:allow-list");
    for id in engine.iter().filter(|id| !offered.contains(*id)) {
        let refused = doc.execute_as(id, json!({}), &agent).map(|answer| format!("ran: {answer}")).unwrap_or_else(|error| error);
        assert!(refused.starts_with("unknown-command:") && refused.contains("vector_commands"), "{id}: {refused}");
    }
    // A command the engine may get later, unknown to both lists.
    let refused = doc.execute_as("object.newEngineCommand", json!({}), &agent).unwrap_err();
    assert!(refused.starts_with("unknown-command:"), "{refused}");
    assert_eq!(doc.save(None).unwrap(), before, "nothing ran");
}
