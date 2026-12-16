//! Comment threads on a drawing (case vector.review.comments/threads): the shared comment commands
//! with the drawing's anchor (objects by `shape:…`, or a point of an artboard), kept in the file
//! beside the drawing, never an undo step, written by a person who may only comment, and orphaned
//! when their objects are gone.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use kition_kit::KitDocument;
use kition_vector_engine::Origin;
use kition_vector_kit::VectorDocument;
use serde_json::{Value, json};

fn drawing() -> (VectorDocument, u64, u64) {
    let mut doc = VectorDocument::create("Notes.kvector", 400, 300).unwrap();
    let rect = doc.execute("shape.rectangle", json!({"x": 20, "y": 20, "width": 80, "height": 50})).unwrap()["id"].as_u64().unwrap();
    let text = doc.execute("text.add", json!({"x": 20, "y": 200, "text": "Launch the beta in March"})).unwrap()["id"].as_u64().unwrap();
    (doc, rect, text)
}

fn threads(doc: &mut VectorDocument) -> Vec<Value> {
    doc.execute("comment.list", json!({})).unwrap()["threads"].as_array().unwrap().clone()
}

fn artboard(doc: &VectorDocument) -> String {
    doc.inspect().unwrap()["artboards"][0]["id"].as_str().map(str::to_owned).unwrap_or_else(|| "artboard:1".to_owned())
}

#[test]
fn a_thread_on_type_carries_the_quote_and_one_on_an_artboard_its_point() {
    let (mut doc, _, text) = drawing();
    let on_type = doc
        .execute("comment.add", json!({"anchor": {"ids": [format!("shape:{text}")], "quote": "beta", "label": "Launch"}, "body": "Which beta?"}))
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(on_type.starts_with("thread:"), "{on_type}");
    let board = artboard(&doc);
    doc.execute("comment.add", json!({"anchor": {"page": board, "point": {"x": 300, "y": 250}}, "body": "Keep this corner empty."})).unwrap();
    let listed = threads(&mut doc);
    assert_eq!(listed.len(), 2);
    let first = listed.iter().find(|t| t["id"] == on_type.as_str()).unwrap();
    assert_eq!(first["anchor"], json!({"ids": [format!("shape:{text}")], "quote": "beta", "label": "Launch"}));
    assert_eq!(first["comments"][0]["body"], "Which beta?");
    assert!(first.get("orphaned").is_none());
    let second = listed.iter().find(|t| t["id"] != on_type.as_str()).unwrap();
    assert_eq!((second["anchor"]["point"]["x"].as_f64(), second["anchor"]["point"]["y"].as_f64()), (Some(300.0), Some(250.0)));
    // The forms a drawing does not take are refused.
    for anchor in [
        json!({"ids": ["layer:1"]}),
        json!({"page": board, "quote": "beta", "point": {"x": 1, "y": 1}}),
        json!({"page": board}),
        json!({"ids": ["shape:999"]}),
    ] {
        assert!(doc.execute("comment.add", json!({"anchor": anchor, "body": "No."})).is_err(), "{anchor}");
    }
}

#[test]
fn threads_are_kept_by_the_file_and_are_no_undo_step() {
    let (mut doc, rect, _) = drawing();
    let steps = doc.inspect().unwrap()["history"].as_array().map_or(0, Vec::len);
    let id = doc.execute("comment.add", json!({"anchor": {"ids": [format!("shape:{rect}")]}, "body": "Softer corners."})).unwrap()["id"].clone();
    assert_eq!(doc.inspect().unwrap()["history"].as_array().map_or(0, Vec::len), steps, "a comment is no undo step");
    assert!(doc.dirty(), "the file has a thread to save");
    doc.execute("comment.reply", json!({"id": id, "body": "Agreed."})).unwrap();
    doc.execute("edit.undo", json!({})).unwrap();
    assert_eq!(threads(&mut doc).len(), 1, "undo keeps the thread");
    let saved = doc.save(None).unwrap();
    doc.mark_saved();
    assert!(!doc.dirty());
    let mut again = VectorDocument::open("Notes.kvector", &saved).unwrap();
    let back = threads(&mut again);
    assert_eq!(back.len(), 1);
    assert_eq!(back[0]["id"], id, "the thread keeps its id");
    assert_eq!(back[0]["comments"].as_array().unwrap().len(), 2);
    // Saved unchanged, the file is the same bytes.
    assert_eq!(again.save(None).unwrap(), saved);
}

#[test]
fn a_deleted_object_orphans_its_thread_and_undo_gives_it_back() {
    let (mut doc, rect, _) = drawing();
    doc.execute("comment.add", json!({"anchor": {"ids": [format!("shape:{rect}")]}, "body": "Too wide."})).unwrap();
    doc.execute("select.set", json!({"ids": [rect]})).unwrap();
    doc.execute("edit.delete", json!({})).unwrap();
    assert_eq!(threads(&mut doc)[0]["orphaned"], true);
    doc.execute("edit.undo", json!({})).unwrap();
    assert!(threads(&mut doc)[0].get("orphaned").is_none());
}

#[test]
fn a_person_who_may_only_comment_writes_threads_on_a_read_only_drawing() {
    let (doc, rect, _) = drawing();
    let saved = doc.save(None).unwrap();
    let mut viewer = VectorDocument::open("Notes.kvector", &saved).unwrap();
    viewer.set_read_only(true);
    let person = Origin::person("user:reader");
    viewer.execute_as("comment.add", json!({"anchor": {"ids": [format!("shape:{rect}")]}, "body": "Looks good."}), &person).unwrap();
    assert!(viewer.execute_as("edit.selectAll", json!({}), &person).is_ok());
    assert!(viewer.execute_as("shape.rectangle", json!({"x": 1, "y": 1, "width": 2, "height": 2}), &person).is_err(), "the drawing stays read-only");
    let listed = threads(&mut viewer);
    assert_eq!(listed[0]["comments"][0]["author"], "user:reader");
}

#[test]
fn goto_answers_the_thread_and_its_anchor() {
    let (mut doc, rect, _) = drawing();
    let id = doc.execute("comment.add", json!({"anchor": {"ids": [format!("shape:{rect}")]}, "body": "Here."})).unwrap()["id"].clone();
    let went = doc.execute("comment.goto", json!({"id": id})).unwrap();
    assert_eq!(went["id"], id);
    assert_eq!(went["anchor"]["ids"], json!([format!("shape:{rect}")]));
    assert_eq!(doc.execute("comment.next", json!({})).unwrap()["id"], id);
}
