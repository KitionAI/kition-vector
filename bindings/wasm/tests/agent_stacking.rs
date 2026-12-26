//! An agent's `before` puts what it moves right below the named one, wherever it came from: from
//! above, from below, from another layer, several together (regressions/issue-move-behind); and what
//! a guarded run holds the move to is the place below that one as it was before the run
//! (regressions/issue-move-premises).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use kition_kit::{KitDocument, PremiseStep};
use kition_vector_doc::{Document, NodeId};
use kition_vector_engine::Origin;
use kition_vector_kit::VectorDocument;
use serde_json::{Value, json};

const FILE: &str = "Stack.kvector";

fn agent(doc: &mut VectorDocument, command: &str, params: Value) -> Value {
    doc.execute_as(command, params.clone(), &Origin::agent("agent:test")).unwrap_or_else(|error| panic!("{command} {params}: {error}"))
}

fn drawing(doc: &VectorDocument) -> Document {
    kdm_model::file::load(&doc.save_package().unwrap()).unwrap()
}

/// The names of what `parent` holds (without one, the layers), bottom to top.
fn stack(doc: &Document, parent: Option<NodeId>) -> String {
    doc.children(parent).unwrap().iter().filter_map(|node| node.name.clone()).collect::<Vec<_>>().join("")
}

/// Four layers A, B, C, D (bottom to top), and in A four squares named the same; ids by name.
fn made() -> (VectorDocument, Vec<String>, Vec<String>) {
    let mut doc = VectorDocument::create(FILE, 400, 300).unwrap();
    let (mut layers, mut shapes) = (Vec::new(), Vec::new());
    agent(&mut doc, "layer.setProps", json!({ "ids": ["layer:1"], "name": "A" }));
    layers.push("layer:1".to_owned());
    for name in ["B", "C", "D"] {
        layers.push(agent(&mut doc, "layer.new", json!({ "name": name }))["id"].as_str().unwrap().to_owned());
    }
    for (x, name) in ["A", "B", "C", "D"].into_iter().enumerate() {
        let frame = json!({ "x": x * 40, "y": 10, "width": 20, "height": 20 });
        let made = agent(&mut doc, "shape.rectangle", json!({ "frame": frame, "name": name, "parent": "layer:1" }));
        shapes.push(made["id"].as_str().unwrap().to_owned());
    }
    (doc, layers, shapes)
}

/// What is moved (as positions in `ABCD`), the one named, and the stack after.
const MOVES: [(&[usize], usize, &str); 7] =
    [(&[0], 2, "BACD"), (&[3], 1, "ADBC"), (&[0], 1, "ABCD"), (&[0, 1], 3, "CABD"), (&[0, 3], 2, "BADC"), (&[3, 0], 1, "DABC"), (&[1], 1, "ABCD")];

#[test]
fn a_layer_goes_right_below_the_one_named() {
    for (moved, before, expected) in MOVES {
        let (mut doc, layers, _) = made();
        let ids: Vec<&String> = moved.iter().map(|at| &layers[*at]).collect();
        agent(&mut doc, "layer.move", json!({ "ids": ids, "before": layers[before] }));
        assert_eq!(stack(&drawing(&doc), None), expected, "{moved:?} below {before}");
    }
}

#[test]
fn an_object_goes_right_below_the_one_named() {
    for (moved, before, expected) in MOVES {
        let (mut doc, layers, shapes) = made();
        let ids: Vec<&String> = moved.iter().map(|at| &shapes[*at]).collect();
        agent(&mut doc, "object.reparent", json!({ "ids": ids, "parent": layers[0], "before": shapes[before] }));
        assert_eq!(stack(&drawing(&doc), Some(NodeId(1))), expected, "{moved:?} below {before}");
    }
    // Into a layer that did not hold them.
    let (mut doc, layers, shapes) = made();
    agent(&mut doc, "object.reparent", json!({ "ids": [shapes[0], shapes[1]], "parent": layers[1] }));
    agent(&mut doc, "object.reparent", json!({ "ids": [shapes[3]], "parent": layers[1], "before": shapes[1] }));
    let layer = NodeId(layers[1].trim_start_matches("layer:").parse().unwrap());
    assert_eq!(stack(&drawing(&doc), Some(layer)), "ADB");
}

/// What a guarded run holds a move to: the place right below the named layer in the stack as it is
/// before the run, for every layer of the move. The places counted while the layers move, one after
/// another, are of a stack nobody has seen; held against them, a colleague's change right below the
/// named layer went unnoticed.
#[test]
fn a_layers_move_rests_on_the_place_below_the_one_named() {
    for (moved, before, _) in MOVES {
        let (doc, layers, _) = made();
        let ids: Vec<&String> = moved.iter().map(|at| &layers[*at]).collect();
        let params = json!({ "ids": ids, "before": layers[before] });
        let under = doc.under_step("layer.move", &params, &PremiseStep::default()).unwrap().expect("what the move rests on");
        let places: Vec<usize> =
            under.within.iter().filter(|window| window.parent == "drawing" && window.from == window.to).map(|window| window.from).collect();
        assert!(!places.is_empty() && places.iter().all(|place| *place == before), "{moved:?} below {before}: {places:?}");
    }
}

/// An object's move names no place in the stack: every object it names, the one it goes below among
/// them, is held whole, its position with it, so there is no place to count.
#[test]
fn an_objects_move_rests_on_the_objects_it_names() {
    let (doc, layers, shapes) = made();
    let params = json!({ "ids": [shapes[0], shapes[3]], "parent": layers[0], "before": shapes[2] });
    assert_eq!(doc.under_step("object.reparent", &params, &PremiseStep::default()), Ok(None));
}
