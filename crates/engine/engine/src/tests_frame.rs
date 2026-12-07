//! An object's `frame` as `file.inspect` and `file.node {summary: true}` read it, and the
//! selection's `selectionFrame`, go back to `object.setFrame` unchanged and change nothing; a frame
//! written reads back as written, turned boxes included.

use serde_json::{Value, json};

use super::*;

fn session() -> Session {
    let mut s = Session::new();
    s.execute("file.new", &json!({"width": 800, "height": 600})).unwrap();
    s
}

fn rect(s: &mut Session, x: f64, y: f64, w: f64, h: f64) -> u64 {
    s.execute("shape.rectangle", &json!({"x": x, "y": y, "width": w, "height": h})).unwrap()["id"].as_u64().unwrap()
}

fn frame(s: &mut Session, id: u64) -> Value {
    s.execute("file.node", &json!({"id": id, "summary": true})).unwrap()["frame"].clone()
}

fn object(s: &mut Session, id: u64) -> Value {
    s.execute("file.node", &json!({"id": id})).unwrap()
}

fn undo_len(s: &Session) -> usize {
    s.doc().unwrap().history.undo.len()
}

fn near(a: &Value, b: &Value) -> bool {
    ["x", "y", "width", "height", "rotation"].iter().all(|k| match (a.get(*k).and_then(Value::as_f64), b.get(*k).and_then(Value::as_f64)) {
        (Some(p), Some(q)) => (p - q).abs() < 1e-6,
        (None, None) => true,
        // An absent rotation is 0.
        (p, q) => *k == "rotation" && p.unwrap_or(0.0).abs() < 1e-6 && q.unwrap_or(0.0).abs() < 1e-6,
    })
}

/// A 100 × 50 rectangle at (150, 175), turned 30° clockwise about its centre.
fn turned(s: &mut Session) -> u64 {
    let id = rect(s, 150.0, 175.0, 100.0, 50.0);
    s.execute("select.set", &json!({"ids": [id]})).unwrap();
    s.execute("object.rotate", &json!({"angle": 30, "absolute": true})).unwrap();
    s.execute("select.set", &json!({"ids": []})).unwrap();
    id
}

#[test]
fn a_turned_objects_frame_is_its_own_box_and_angle() {
    let mut s = session();
    let id = turned(&mut s);
    let f = frame(&mut s, id);
    // The unturned box keeps its size and centre; the angle is inside the frame, not beside it.
    assert!(near(&f, &json!({"x": 150.0, "y": 175.0, "width": 100.0, "height": 50.0, "rotation": 30.0})), "{f}");
    let summary = s.execute("file.node", &json!({"id": id, "summary": true})).unwrap();
    assert!(summary.get("rotation").is_none(), "{summary}");
    // Layers have no frame of their own to set.
    let layer = &s.execute("file.inspect", &json!({})).unwrap()["layers"][0];
    assert!(layer.get("frame").is_none(), "{layer}");
}

#[test]
fn a_frame_read_goes_back_unchanged() {
    let mut s = session();
    let plain = rect(&mut s, 10.0, 20.0, 30.0, 40.0);
    let id = turned(&mut s);
    for id in [plain, id] {
        let f = frame(&mut s, id);
        let before = object(&mut s, id);
        let undo = undo_len(&s);
        let out = s.execute("object.setFrame", &json!({"id": id, "frame": f})).unwrap();
        assert_eq!(out, json!({"ids": [id]}));
        assert_eq!(object(&mut s, id), before, "the object is as it was");
        assert_eq!(undo_len(&s), undo, "no undo step");
        assert_eq!(frame(&mut s, id), f);
    }
}

#[test]
fn a_frame_written_reads_back_as_written() {
    let mut s = session();
    let plain = rect(&mut s, 10.0, 20.0, 30.0, 40.0);
    let id = turned(&mut s);
    for (id, want) in [
        (plain, json!({"x": 100.0, "y": 50.0, "width": 60.0, "height": 20.0, "rotation": 45.0})),
        (id, json!({"x": 200.0, "y": 100.0, "width": 80.0, "height": 40.0, "rotation": 0.0})),
        (id, json!({"x": 0.0, "y": 0.0, "width": 80.0, "height": 40.0, "rotation": -90.0})),
    ] {
        s.execute("object.setFrame", &json!({"id": id, "frame": want})).unwrap();
        let got = frame(&mut s, id);
        assert!(near(&got, &want), "{got} vs {want}");
    }
    // A member left out keeps its value.
    let before = frame(&mut s, plain);
    s.execute("object.setFrame", &json!({"id": plain, "frame": {"y": 7}})).unwrap();
    let after = frame(&mut s, plain);
    let mut want = before.clone();
    want["y"] = json!(7.0);
    assert!(near(&after, &want), "{after} vs {want}");
}

#[test]
fn the_selection_frame_goes_back_through_ids() {
    let mut s = session();
    let a = rect(&mut s, 10.0, 20.0, 30.0, 40.0);
    let b = rect(&mut s, 100.0, 120.0, 30.0, 40.0);
    s.execute("select.set", &json!({"ids": [a, b]})).unwrap();
    let f = s.execute("file.inspect", &json!({})).unwrap()["selectionFrame"].clone();
    assert!(near(&f, &json!({"x": 10.0, "y": 20.0, "width": 120.0, "height": 140.0})), "{f}");
    let undo = undo_len(&s);
    s.execute("object.setFrame", &json!({"ids": [a, b], "frame": f})).unwrap();
    assert_eq!(undo_len(&s), undo);
    let mut moved = f.clone();
    moved["x"] = json!(50.0);
    s.execute("object.setFrame", &json!({"ids": [a, b], "frame": moved})).unwrap();
    let got = s.execute("file.inspect", &json!({})).unwrap()["selectionFrame"].clone();
    assert!(near(&got, &moved), "{got}");
    assert!(near(&frame(&mut s, a), &json!({"x": 50.0, "y": 20.0, "width": 30.0, "height": 40.0})));
}

#[test]
fn set_frame_errors_say_how_to_write_it() {
    let mut s = session();
    let id = rect(&mut s, 10.0, 20.0, 30.0, 40.0);
    s.execute("select.set", &json!({"ids": [id]})).unwrap();
    let err = |s: &mut Session, p: Value| s.execute("object.setFrame", &p).unwrap_err().to_string();
    // The objects come from the parameters, never from the selection.
    assert!(err(&mut s, json!({"frame": {"x": 1}})).contains("`id`"));
    assert!(err(&mut s, json!({"id": id})).contains("missing `frame`"));
    let e = err(&mut s, json!({"id": id, "frame": {"w": 5}}));
    assert!(e.contains("`w`") && e.contains("width"), "{e}");
    let e = err(&mut s, json!({"id": id, "frame": [0, 0, 1, 1]}));
    assert!(e.contains("{x?, y?, width?, height?, rotation?}"), "{e}");
    let e = err(&mut s, json!({"id": id, "frame": {"width": "wide"}}));
    assert!(e.contains("`frame.width` must be a number"), "{e}");
    let e = err(&mut s, json!({"id": id, "frame": {"height": -3}}));
    assert!(e.contains("more than 0"), "{e}");
}
