//! An artboard command edits the artboard its `id` names (`"artboard:<n>"`, as inspect reads it).
//! `artboard.setProps` without one, or with one written another way, is refused (it edited
//! artboard 1), and so is the `index` it took before, with an error that names `id`;
//! Fit to Artwork Bounds and Fit to Selected Art keep artboard 1 as their default for a person's
//! menu, and an agent names the artboard (issue-artboard-index).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use kition_kit::KitDocument;
use kition_vector_engine::Origin;
use kition_vector_kit::VectorDocument;
use serde_json::json;

fn drawing() -> VectorDocument {
    let mut doc = VectorDocument::create("Boards.kvector", 320, 200).unwrap();
    let rect = doc.execute("shape.rectangle", json!({"x":10,"y":10,"width":20,"height":20})).unwrap()["id"].clone();
    doc.execute("select.set", json!({"ids":[rect]})).unwrap();
    doc
}

#[test]
fn set_props_needs_the_id_of_an_artboard() {
    let mut doc = drawing();
    let before = doc.save(None).unwrap();
    let id = doc.inspect().unwrap()["artboards"][0]["id"].clone();
    for params in
        [json!({"width": 50}), json!({"id": 1, "width": 50}), json!({"id": "artboard:0.5", "width": 50}), json!({"id": "artboard:-1", "width": 50})]
    {
        let error = doc.execute("artboard.setProps", params.clone()).unwrap_err();
        assert!(error.contains("id"), "{params}: {error}");
    }
    // The index it took before is refused with the name to write.
    let error = doc.execute("artboard.setProps", json!({"index": 0, "frame": {"width": 50}})).unwrap_err();
    assert!(error.contains("`index`") && error.contains("`id`"), "{error}");
    assert_eq!(doc.save(None).unwrap(), before);
    doc.execute("artboard.setProps", json!({"id": id, "frame": {"width": 50}})).unwrap();
}

#[test]
fn an_agent_names_the_artboard_it_fits() {
    for command in ["artboard.fitToArt", "artboard.fitToSelection"] {
        let mut doc = drawing();
        let before = doc.save(None).unwrap();
        let error = doc.execute_as(command, json!({}), &Origin::agent("agent:test")).unwrap_err();
        assert!(error.contains("id"), "{command}: {error}");
        assert!(doc.execute_as(command, json!({"id": "x"}), &Origin::person("user:test")).is_err(), "{command}");
        assert_eq!(doc.save(None).unwrap(), before, "{command}");
        let id = doc.inspect().unwrap()["artboards"][0]["id"].clone();
        doc.execute_as(command, json!({"id": id}), &Origin::agent("agent:test")).unwrap();
    }
}

#[test]
fn a_persons_menu_fits_the_first_artboard() {
    for command in ["artboard.fitToArt", "artboard.fitToSelection"] {
        let mut doc = drawing();
        doc.execute_as(command, json!({}), &Origin::person("user:test")).unwrap();
        let board = doc.inspect().unwrap()["artboards"][0].clone();
        assert_eq!(
            (board["frame"]["x"].as_f64(), board["frame"]["width"].as_f64()),
            (Some(9.5), Some(21.0)),
            "{command}: the first artboard fits the art: {board}"
        );
    }
}
