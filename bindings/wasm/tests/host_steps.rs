//! A host's steps through the tools (`origin: "system"`) are in the form `vector_commands` lists, as
//! an agent's are, on a closed drawing and on an open one (agent-interface R16), and the drawing is
//! summed up by what is in it.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use kition_kit::KitDocument;
use kition_kit::testing::check_host_steps;
use kition_vector_engine::Origin;
use kition_vector_kit::VectorDocument;
use serde_json::{Value, json};

fn drawing() -> VectorDocument {
    VectorDocument::create("Badge.svg", 480, 320).unwrap()
}

fn step(doc: &mut VectorDocument, step: &Value, origin: &Origin) -> Result<Value, String> {
    doc.execute_as(step["command"].as_str().unwrap(), step["params"].clone(), origin)
}

/// The steps of the guide's first `vector_run`.
fn guide() -> Value {
    let guide = include_str!("../../../agent/guide.md").split("\nvector_run ").nth(1).unwrap();
    serde_json::Deserializer::from_str(guide).into_iter::<Value>().next().unwrap().unwrap()["steps"].clone()
}

// regressions/issue-host-steps-refused
#[test]
fn a_hosts_steps_run_as_an_agents_do() {
    let doc = check_host_steps(&guide(), drawing, step).unwrap();
    assert_eq!(doc.summary(), "1 artboard, 480 × 320 px, 4 objects", "a group of three");
}

// regressions/issue-summary-is-a-size
#[test]
fn a_drawing_is_summed_up_by_what_is_in_it() {
    let mut doc = drawing();
    assert_eq!(doc.summary(), "1 artboard, 480 × 320 px, empty");
    let card = json!({ "frame": { "x": 40, "y": 40, "width": 400, "height": 240 } });
    doc.execute_as("shape.rectangle", card.clone(), &Origin::agent("a1")).unwrap();
    assert_eq!(doc.summary(), "1 artboard, 480 × 320 px, 1 object");
    doc.execute_as("shape.rectangle", card, &Origin::agent("a1")).unwrap();
    assert_eq!(doc.summary(), "1 artboard, 480 × 320 px, 2 objects");
}
