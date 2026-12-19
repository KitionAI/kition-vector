//! The stored members are whole words (vocabulary S6, S7): a drawing's paragraph styles are
//! `paragraphStyles`, a guide's place is `position`, a paragraph's marks are `paragraph…` with Auto
//! alignment stored as `paragraphAlign: "auto"` (no second member), and a gradient mesh's, a mesh
//! envelope's and a grid repeat's columns are `columns` (`flipColumns`). Each is made with the
//! command parameter of the same name, written to a KDM state, and read back the same.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::collections::BTreeSet;

use common::{SharedBlobs, canonical, new_kdm_state};
use kition_kit::kdm::ObjectId;
use kition_vector_doc::{Document, NodeId};
use kition_vector_testkit::fixtures::{exec, id_of, rect, select, session};
use serde_json::{Value, json};

/// Every member name inside `v`, at any depth.
fn members(v: &Value, out: &mut BTreeSet<String>) {
    match v {
        Value::Object(map) => {
            for (key, item) in map {
                out.insert(key.clone());
                members(item, out);
            }
        }
        Value::Array(items) => items.iter().for_each(|item| members(item, out)),
        _ => {}
    }
}

/// The value of the first member `name` inside `v`, at any depth.
fn member<'a>(v: &'a Value, name: &str) -> Option<&'a Value> {
    match v {
        Value::Object(map) => map.get(name).or_else(|| map.values().find_map(|item| member(item, name))),
        Value::Array(items) => items.iter().find_map(|item| member(item, name)),
        _ => None,
    }
}

/// A drawing with a gradient mesh, a mesh envelope, a grid repeat with flipped columns, a guide,
/// a paragraph style and auto-aligned type, each made with its command; and the ids of the mesh,
/// the envelope, the repeat and the type.
fn drawing() -> (Document, [NodeId; 4]) {
    let mut s = session();
    let a = rect(&mut s, 10.0, 10.0, 60.0, 40.0);
    select(&mut s, &[a]);
    let mesh = exec(&mut s, "object.mesh.add", json!({"rows": 2, "columns": 3}));
    let mesh = NodeId(mesh["ids"][0].as_u64().unwrap_or_else(|| panic!("no mesh id in {mesh}")));
    let b = rect(&mut s, 100.0, 10.0, 60.0, 40.0);
    let envelope = id_of(&exec(&mut s, "object.envelope.makeWithMesh", json!({"ids": [b.0], "rows": 2, "columns": 3})));
    let c = rect(&mut s, 200.0, 10.0, 20.0, 20.0);
    select(&mut s, &[c]);
    let repeat = id_of(&exec(&mut s, "object.repeat.grid", json!({"rows": 2, "columns": 4})));
    select(&mut s, &[repeat]);
    exec(&mut s, "object.repeat.options", json!({"flipColumns": true}));
    exec(&mut s, "guide.add", json!({"vertical": true, "position": 120}));
    exec(&mut s, "paraStyle.new", json!({"name": "Lead", "attrs": {"align": "center"}}));
    let text = id_of(&exec(&mut s, "text.add", json!({"x": 10, "y": 200, "text": "Hi"})));
    exec(&mut s, "text.setStyle", json!({"id": text.0, "align": "auto"}));
    ((*s.doc().unwrap().doc).clone(), [mesh, envelope, repeat, text])
}

#[test]
fn stored_members_are_whole_words_and_read_back_the_same() {
    let blobs = SharedBlobs::default();
    let (d, [mesh, envelope, repeat, text]) = drawing();
    let (kdm_state, ids) = new_kdm_state(&d, &blobs);
    let root = ObjectId::from_string("drawing");

    // The drawing's paragraph styles.
    assert_eq!(kdm_state.list(&root, "paragraphStyles").unwrap().len(), 1, "one paragraph style");
    assert!(kdm_state.list(&root, "paraStyles").unwrap_or_default().is_empty(), "no list paraStyles");

    // A guide's place.
    let guide = kdm_state.list(&root, "guides").unwrap()[0].clone();
    assert_eq!(kdm_state.get(&guide, "position").unwrap().as_f64(), Some(120.0));
    assert!(kdm_state.get(&guide, "pos").map_or(true, |v| v.is_null()), "no member pos");

    // A paragraph's marks: `paragraph…`, Auto alignment as `paragraphAlign: "auto"` alone.
    let object = ids.node(text).cloned().unwrap();
    let delta = kdm_state.text_delta(&object, "text").unwrap();
    let brk = delta.last().unwrap();
    assert_eq!(brk.attributes.get("paragraphAlign"), Some(&json!("auto")), "{brk:?}");
    for key in delta.iter().flat_map(|run| run.attributes.keys()) {
        assert!(!key.starts_with("para") || key.starts_with("paragraph"), "mark {key}");
        assert!(key != "paragraphAlignAuto" && key != "alignAuto", "mark {key}");
    }

    // Columns of a gradient mesh, a mesh envelope and a grid repeat.
    for (node, want) in [(mesh, 3.0), (envelope, 3.0), (repeat, 4.0)] {
        let data = kdm_state.get(ids.node(node).unwrap(), "data").unwrap();
        let mut names = BTreeSet::new();
        members(&data, &mut names);
        assert_eq!(member(&data, "columns").and_then(Value::as_f64), Some(want), "{data}");
        assert!(!names.contains("cols") && !names.contains("flipCols"), "{names:?}");
    }
    let data = kdm_state.get(ids.node(repeat).unwrap(), "data").unwrap();
    assert_eq!(member(&data, "flipColumns"), Some(&json!(true)), "{data}");

    // Read back, the drawing is the same.
    let (back, _) = kdm_model::read_document(&kdm_state, &blobs).unwrap();
    let (x, y) = (canonical(&back), canonical(&d));
    assert!(x == y, "read back the same:\n{:#?}", common::differences(&x, &y));
}

/// What the commands read back carries the stored names: a guide's `position`, a mesh envelope's
/// `columns`, a paragraph style's `align: "auto"`.
#[test]
fn readouts_carry_the_stored_names() {
    let mut s = session();
    exec(&mut s, "guide.add", json!({"vertical": false, "position": 40}));
    let guides = exec(&mut s, "guide.list", json!({}));
    assert_eq!(guides[0]["position"].as_f64(), Some(40.0), "{guides}");
    assert!(guides[0].get("pos").is_none(), "{guides}");
    exec(&mut s, "guide.move", json!({"index": 0, "position": 60}));
    assert_eq!(exec(&mut s, "guide.list", json!({}))[0]["position"].as_f64(), Some(60.0));
    assert!(s.execute("guide.add", &json!({"vertical": true, "pos": 10})).is_err(), "a guide's place is `position`");

    let b = rect(&mut s, 100.0, 10.0, 60.0, 40.0);
    let envelope = id_of(&exec(&mut s, "object.envelope.makeWithMesh", json!({"ids": [b.0], "rows": 1, "columns": 2})));
    select(&mut s, &[envelope]);
    let info = exec(&mut s, "object.envelope.info", json!({}));
    assert_eq!((info["rows"].as_f64(), info["columns"].as_f64()), (Some(1.0), Some(2.0)), "{info}");
    assert!(info.get("cols").is_none(), "{info}");
}
