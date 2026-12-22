//! A value a read gives goes back unchanged to the command that writes it: the document does not
//! change and the value reads the same again. Fill and stroke colours, stroke options, opacity, a
//! type object's character style, a layer's colour, the preferences, an artboard's frame and an
//! object's frame with each `origin`.

use kition_vector_doc::{Document, NodeId, NodeKind};
use serde_json::{Value, json};

use super::*;

/// The nine points of a box, as `origin` names them, row-major from the top-left.
const ORIGINS: [&str; 9] = ["topLeft", "top", "topRight", "left", "center", "right", "bottomLeft", "bottom", "bottomRight"];

fn near(a: Option<f64>, b: f64) -> bool {
    a.is_some_and(|a| (a - b).abs() < 1e-9)
}

fn session() -> Session {
    let mut s = Session::new();
    s.execute("file.new", &json!({"width": 800, "height": 600})).unwrap();
    s
}

fn rect(s: &mut Session) -> u64 {
    s.execute("shape.rectangle", &json!({"x": 40, "y": 30, "width": 120, "height": 80})).unwrap()["id"].as_u64().unwrap()
}

fn doc(s: &Session) -> Document {
    (*s.doc().unwrap().doc).clone()
}

/// The object as `file.node {summary: true}` reads it.
fn summary(s: &mut Session, id: u64) -> Value {
    s.execute("file.node", &json!({"id": id, "summary": true})).unwrap()
}

/// Runs `command` with `params` and checks the drawing is what it was and `read` reads the same.
fn unchanged(s: &mut Session, command: &str, params: Value, read: impl Fn(&mut Session) -> Value) {
    let (before, was) = (doc(s), read(s));
    s.execute(command, &params).unwrap_or_else(|e| panic!("{command} {params}: {e}"));
    assert!(doc(s) == before, "{command} {params} changed the drawing");
    assert_eq!(read(s), was, "{command} {params} reads differently");
}

#[test]
fn fill_and_stroke_colours_read_go_back_unchanged() {
    let mut s = session();
    let id = rect(&mut s);
    s.execute("paint.setFill", &json!({"ids": [id], "color": {"gray": 0.25}})).unwrap();
    s.execute("paint.setStroke", &json!({"ids": [id], "color": {"rgb": "#1f6f54"}})).unwrap();
    let fill = summary(&mut s, id)["fill"]["color"].clone();
    assert!(fill.is_object(), "{fill}");
    unchanged(&mut s, "paint.setFill", json!({"ids": [id], "color": fill}), |s| summary(s, id)["fill"].clone());
    let stroke = summary(&mut s, id)["stroke"]["color"].clone();
    assert!(stroke.is_object(), "{stroke}");
    unchanged(&mut s, "paint.setStroke", json!({"ids": [id], "color": stroke}), |s| summary(s, id)["stroke"].clone());
}

#[test]
fn stroke_options_read_go_back_unchanged() {
    let mut s = session();
    let id = rect(&mut s);
    s.execute("stroke.set", &json!({"ids": [id], "strokeWidth": 6, "cap": "round", "join": "bevel", "dash": [12, 6], "align": "inside"})).unwrap();
    let read = |s: &mut Session| {
        let v = summary(s, id);
        json!({"strokeWidth": v["strokeWidth"], "strokeOptions": v["strokeOptions"]})
    };
    let v = summary(&mut s, id);
    let o = &v["strokeOptions"];
    let mut params = json!({"ids": [id], "strokeWidth": v["strokeWidth"]});
    for k in ["cap", "join", "miterLimit", "align", "dash", "dashOffset", "alignDashes", "startArrow", "endArrow", "arrowAlign", "profile"] {
        params[k] = o[k].clone();
    }
    unchanged(&mut s, "stroke.set", params, read);
}

#[test]
fn opacity_read_goes_back_unchanged() {
    let mut s = session();
    let id = rect(&mut s);
    s.execute("object.setProps", &json!({"ids": [id], "opacity": 0.4})).unwrap();
    let opacity = summary(&mut s, id)["opacity"].clone();
    assert_eq!(opacity, json!(0.4));
    unchanged(&mut s, "object.setProps", json!({"ids": [id], "opacity": opacity}), |s| summary(s, id)["opacity"].clone());
}

#[test]
fn a_character_style_read_goes_back_unchanged() {
    let mut s = session();
    let id = s.execute("text.add", &json!({"x": 100, "y": 100, "text": "Round trip", "fontSize": 20})).unwrap()["id"].as_u64().unwrap();
    s.execute("text.setStyle", &json!({"ids": [id], "tracking": 50, "leading": 30})).unwrap();
    let style = |s: &mut Session| -> Value {
        let d = &s.doc().unwrap().doc;
        let Some(NodeKind::Text(t)) = d.node(NodeId(id)).map(|n| &n.kind) else { panic!("{id} is no type object") };
        serde_json::to_value(&t.runs[0].style).unwrap()
    };
    let st = style(&mut s);
    // The stored names are the parameters' names.
    let mut params = json!({"ids": [id]});
    for k in ["fontFamily", "fontStyle", "fontSize", "leading", "tracking"] {
        assert!(st.get(k).is_some(), "the stored style has no `{k}`: {st}");
        params[k] = st[k].clone();
    }
    assert_eq!((params["fontSize"].as_f64(), params["tracking"].as_f64()), (Some(20.0), Some(50.0)));
    unchanged(&mut s, "text.setStyle", params, style);
}

#[test]
fn a_layers_colour_read_goes_back_unchanged() {
    let mut s = session();
    let layer = |s: &mut Session| s.execute("file.inspect", &json!({})).unwrap()["layers"][0].clone();
    let id = layer(&mut s)["id"].as_u64().unwrap();
    for color in [json!({"rgb": "#ff4f4f"}), json!({"rgb": "#123456"})] {
        s.execute("layer.setProps", &json!({"id": id, "color": color})).unwrap();
        let read = layer(&mut s)["color"].clone();
        assert!(read.get("rgb").is_some(), "{read}");
        unchanged(&mut s, "layer.setProps", json!({"id": id, "color": read}), |s| layer(s)["color"].clone());
    }
}

#[test]
fn the_preferences_read_go_back_unchanged() {
    let mut s = session();
    s.execute("prefs.set", &json!({"values": {"usePreviewBounds": true}})).unwrap();
    let prefs = |s: &mut Session| s.execute("prefs.get", &json!({})).unwrap()["prefs"].clone();
    let all = prefs(&mut s);
    assert!(all.as_object().is_some_and(|m| !m.is_empty()), "{all}");
    unchanged(&mut s, "prefs.set", json!({"values": all}), prefs);
}

#[test]
fn an_artboards_frame_read_goes_back_unchanged() {
    let mut s = session();
    s.execute("artboard.new", &json!({"frame": {"x": 900, "y": 10, "width": 300.5, "height": 200}})).unwrap();
    let boards = |s: &mut Session| s.execute("file.inspect", &json!({})).unwrap()["artboards"].clone();
    for index in 0..2 {
        let board = boards(&mut s)[index].clone();
        unchanged(&mut s, "artboard.setProps", json!({"id": board["id"], "frame": board["frame"]}), boards);
    }
    assert_eq!(boards(&mut s)[1]["frame"], json!({"x": 900.0, "y": 10.0, "width": 300.5, "height": 200.0}));
    // The old spelling is refused with the one to write.
    let e = s.execute("artboard.setProps", &json!({"id": "artboard:1", "width": 10})).unwrap_err().to_string();
    assert!(e.contains("`width` goes inside `frame`"), "{e}");
}

#[test]
fn artboard_new_answers_the_new_artboards_id() {
    let mut s = session();
    let r = s.execute("artboard.new", &json!({"name": "Back"})).unwrap();
    let id = s.doc().unwrap().doc.artboards[1].id;
    assert_eq!(r, json!({"id": format!("artboard:{id}")}));
}

#[test]
fn a_frame_read_with_any_origin_goes_back_unchanged() {
    let mut s = session();
    let id = rect(&mut s);
    s.execute("select.set", &json!({"ids": [id]})).unwrap();
    s.execute("object.rotate", &json!({"angle": 30, "absolute": true})).unwrap();
    let f = summary(&mut s, id)["frame"].clone();
    let num = |k: &str| f[k].as_f64().unwrap_or(0.0);
    for (i, origin) in ORIGINS.iter().enumerate() {
        // The origin point of the unturned box.
        let (fx, fy) = ((i % 3) as f64 / 2.0, (i / 3) as f64 / 2.0);
        let frame = json!({"x": num("x") + num("width") * fx, "y": num("y") + num("height") * fy, "width": num("width"), "height": num("height"), "rotation": num("rotation")});
        unchanged(&mut s, "object.setFrame", json!({"id": id, "frame": frame, "origin": origin}), |s| summary(s, id)["frame"].clone());
    }
    // A wrong word gets the nine to choose from.
    let e = s.execute("object.setFrame", &json!({"id": id, "frame": {}, "origin": "middle"})).unwrap_err().to_string();
    assert!(e.contains("\"topLeft\"") && e.contains("\"bottomRight\""), "{e}");
}

#[test]
fn a_new_width_grows_away_from_the_origin() {
    let mut s = session();
    let id = rect(&mut s);
    s.execute("object.setFrame", &json!({"id": id, "frame": {"width": 200}, "origin": "right"})).unwrap();
    let f = summary(&mut s, id)["frame"].clone();
    // The right edge stays at 160: the box grows to the left.
    assert!(near(f["x"].as_f64(), -40.0) && near(f["width"].as_f64(), 200.0) && near(f["y"].as_f64(), 30.0), "{f}");
    s.execute("object.setFrame", &json!({"id": id, "frame": {"x": 100, "y": 100}, "origin": "center"})).unwrap();
    let f = summary(&mut s, id)["frame"].clone();
    assert!(near(f["x"].as_f64(), 0.0) && near(f["y"].as_f64(), 60.0), "{f}");
}

#[test]
fn a_whole_paint_read_goes_back_unchanged() {
    let mut s = session();
    let id = rect(&mut s);
    let gradient = json!({"kind": "radial", "stops": [{"position": 0, "color": {"rgb": "#ff0000"}}, {"position": 0.6, "color": {"cmyk": [0, 0.5, 1, 0]}, "opacity": 0.5}, {"position": 1, "color": {"gray": 0.2}}], "aspect": 0.5});
    s.execute("paint.setFill", &json!({"ids": [id], "gradient": gradient})).unwrap();
    s.execute("paint.setStroke", &json!({"ids": [id], "gradient": {"kind": "linear", "angle": 30}})).unwrap();
    let fill = summary(&mut s, id)["fill"].clone();
    assert_eq!(fill["kind"], "gradient", "{fill}");
    unchanged(&mut s, "paint.setFill", json!({"ids": [id], "paint": fill}), |s| summary(s, id)["fill"].clone());
    let stroke = summary(&mut s, id)["stroke"].clone();
    assert_eq!(stroke["kind"], "gradient", "{stroke}");
    unchanged(&mut s, "paint.setStroke", json!({"ids": [id], "paint": stroke}), |s| summary(s, id)["stroke"].clone());
    // A solid paint and none go back the same way, and one paint goes to another object as read.
    let other = s.execute("shape.ellipse", &json!({"x": 300, "y": 30, "width": 60, "height": 60})).unwrap()["id"].as_u64().unwrap();
    for paint in [json!({"kind": "solid", "color": {"lab": [50.0, 20.0, -10.0]}}), json!({"kind": "none"})] {
        s.execute("paint.setFill", &json!({"ids": [other], "paint": paint})).unwrap();
        let read = summary(&mut s, other)["fill"].clone();
        assert_eq!(read, paint, "a paint written reads back as written");
        unchanged(&mut s, "paint.setFill", json!({"ids": [other], "paint": read}), |s| summary(s, other)["fill"].clone());
    }
    // A type object's characters: their paint is read and written in the type's own space.
    let t = s.execute("text.add", &json!({"x": 100, "y": 300, "text": "Paint", "fontSize": 40})).unwrap()["id"].as_u64().unwrap();
    s.execute("object.rotate", &json!({"ids": [t], "angle": 20})).unwrap();
    s.execute("paint.setFill", &json!({"ids": [t], "gradient": {"kind": "linear", "start": [100, 300], "end": [200, 300]}})).unwrap();
    let fill = summary(&mut s, t)["fill"].clone();
    unchanged(&mut s, "paint.setFill", json!({"ids": [t], "paint": fill}), |s| summary(s, t)["fill"].clone());
    // A paint that names a swatch the drawing lacks is refused, naming it.
    let e = s
        .execute("paint.setFill", &json!({"ids": [id], "paint": {"kind": "solid", "color": {"rgb": "#000000"}, "swatch": "Nowhere"}}))
        .unwrap_err()
        .to_string();
    assert!(e.contains("Nowhere"), "{e}");
    let e = s.execute("paint.setFill", &json!({"ids": [id], "paint": "#000000"})).unwrap_err().to_string();
    assert!(e.contains("kind"), "{e}");
}

#[test]
fn the_stroke_width_read_goes_back_under_its_own_name() {
    let mut s = session();
    let id = rect(&mut s);
    s.execute("stroke.set", &json!({"ids": [id], "strokeWidth": 3.5})).unwrap();
    let width = summary(&mut s, id)["strokeWidth"].clone();
    assert_eq!(width, json!(3.5));
    unchanged(&mut s, "stroke.set", json!({"ids": [id], "strokeWidth": width}), |s| summary(s, id)["strokeWidth"].clone());
    let e = s.execute("stroke.set", &json!({"ids": [id], "weight": 2})).unwrap_err().to_string();
    assert!(e.contains("`strokeWidth`"), "{e}");
    let e = s.execute("appearance.setItem", &json!({"ids": [id], "index": 1, "weight": 2})).unwrap_err().to_string();
    assert!(e.contains("`width`"), "{e}");
}

#[test]
fn an_unnamed_object_reads_no_name() {
    let mut s = session();
    let id = rect(&mut s);
    let v = summary(&mut s, id);
    assert!(v.get("name").is_none(), "{v}");
    s.execute("layer.setProps", &json!({"id": id, "name": "Badge"})).unwrap();
    assert_eq!(summary(&mut s, id)["name"], "Badge");
    // A layer has the name it was given.
    let layer = s.execute("file.inspect", &json!({})).unwrap()["layers"][0].clone();
    assert!(layer["name"].is_string(), "{layer}");
}

#[test]
fn commands_take_their_objects_from_ids() {
    let mut s = session();
    let a = rect(&mut s);
    let b = s.execute("shape.ellipse", &json!({"x": 300, "y": 30, "width": 60, "height": 60})).unwrap()["id"].as_u64().unwrap();
    s.execute("select.set", &json!({"ids": []})).unwrap();
    let copies = s.execute("edit.duplicate", &json!({"ids": [a], "dx": 10})).unwrap()["ids"].clone();
    let copy = copies[0].as_u64().unwrap();
    assert_eq!(copies.as_array().map(Vec::len), Some(1), "{copies}");
    assert!(near(summary(&mut s, copy)["frame"]["x"].as_f64(), 50.0));
    s.execute("select.set", &json!({"ids": [b]})).unwrap();
    let compound = s.execute("object.compoundPath.make", &json!({"ids": [a, copy]})).unwrap()["id"].as_u64().unwrap();
    let c = summary(&mut s, compound);
    assert_eq!((c["kind"].as_str(), c["children"].as_array().map(Vec::len)), (Some("compound"), Some(2)), "{c}");
    assert!(s.doc().unwrap().doc.node(NodeId(b)).is_some(), "the selected ellipse is left alone");
}

#[test]
fn artboard_duplicate_answers_the_new_artboards_id() {
    let mut s = session();
    let r = s.execute("artboard.duplicate", &json!({"id": "artboard:1", "art": false})).unwrap();
    let id = s.doc().unwrap().doc.artboards[1].id;
    assert_eq!(r, json!({"id": format!("artboard:{id}"), "ids": []}));
}

#[test]
fn transform_each_turns_about_the_origin_named() {
    let mut s = session();
    let id = rect(&mut s);
    s.execute("select.set", &json!({"ids": [id]})).unwrap();
    s.execute("object.transformEach", &json!({"scaleH": 0.5, "scaleV": 0.5, "origin": "bottomRight"})).unwrap();
    let f = summary(&mut s, id)["frame"].clone();
    // The bottom-right corner (160, 110) stays.
    assert!(near(f["x"].as_f64(), 100.0) && near(f["y"].as_f64(), 70.0) && near(f["width"].as_f64(), 60.0), "{f}");
    let e = s.execute("object.transformEach", &json!({"reference": 4})).unwrap_err().to_string();
    assert!(e.contains("`origin`") && e.contains("\"center\""), "{e}");
    let e = s.execute("object.transformEach", &json!({"origin": 4})).unwrap_err().to_string();
    assert!(e.contains("\"topLeft\""), "{e}");
}

#[test]
fn a_wrong_value_is_refused_with_the_values_to_write() {
    let mut s = session();
    let id = rect(&mut s);
    let err = |s: &mut Session, command: &str, params: Value| s.execute(command, &params).unwrap_err().to_string();
    let e = err(&mut s, "object.setProps", json!({"ids": [id], "blend": "add"}));
    assert!(e.contains("multiply") && e.contains("luminosity"), "{e}");
    let e = err(&mut s, "object.setProps", json!({"ids": [id], "opacity": 50}));
    assert!(e.contains("write 0.5"), "{e}");
    let e = err(&mut s, "appearance.setItem", json!({"ids": [id], "index": 0, "opacity": 40}));
    assert!(e.contains("write 0.4"), "{e}");
    let e = err(&mut s, "paint.setFill", json!({"ids": [id], "color": {"r": 1, "g": 0, "b": 0}}));
    assert!(e.contains("{\"rgb\": \"#FF0000\"}"), "{e}");
    let e = err(&mut s, "stroke.set", json!({"ids": [id], "endArrow": "pointy"}));
    assert!(e.contains("arrowOpen") && e.contains("`endArrow`"), "{e}");
    let e = err(&mut s, "file.new", json!({"units": "furlongs"}));
    assert!(e.contains("millimeters"), "{e}");
}

#[test]
fn single_precision_values_read_as_written() {
    let mut s = session();
    let id = rect(&mut s);
    s.execute("swatch.new", &json!({"name": "Spot", "color": {"cmyk": [0, 0.6, 1, 0]}, "global": true})).unwrap();
    s.execute("paint.setFill", &json!({"ids": [id], "swatch": "Spot", "tint": 0.4})).unwrap();
    let fill = summary(&mut s, id)["fill"].clone();
    assert_eq!(fill["tint"], json!(0.4), "{fill}");
    unchanged(&mut s, "paint.setFill", json!({"ids": [id], "paint": fill}), |s| summary(s, id)["fill"].clone());
    let stops = json!([{"position": 0.1, "color": {"rgb": "#ff0000"}, "opacity": 0.3, "midpoint": 0.35}, {"position": 0.7, "color": {"gray": 0.2}, "opacity": 0.9}]);
    s.execute("paint.setFill", &json!({"ids": [id], "gradient": {"kind": "linear", "stops": stops}})).unwrap();
    let fill = summary(&mut s, id)["fill"].clone();
    let read = &fill["gradient"]["stops"];
    assert_eq!(
        (&read[0]["position"], &read[0]["opacity"], &read[1]["opacity"], &read[0]["midpoint"]),
        (&json!(0.1), &json!(0.3), &json!(0.9), &json!(0.35)),
        "{fill}"
    );
    unchanged(&mut s, "paint.setFill", json!({"ids": [id], "paint": fill}), |s| summary(s, id)["fill"].clone());
    s.execute("object.setProps", &json!({"ids": [id], "opacity": 0.7})).unwrap();
    assert_eq!(summary(&mut s, id)["opacity"], json!(0.7));
}

#[test]
fn every_transform_takes_a_box_point_or_a_page_point_as_origin() {
    let mut s = session();
    let id = rect(&mut s);
    s.execute("select.set", &json!({"ids": [id]})).unwrap();
    // The box is x 40..160, y 30..110.
    s.execute("object.scale", &json!({"sx": 0.5, "origin": "bottomRight"})).unwrap();
    let f = summary(&mut s, id)["frame"].clone();
    assert!(near(f["x"].as_f64(), 100.0) && near(f["y"].as_f64(), 70.0), "{f}");
    s.execute("object.scale", &json!({"sx": 2, "origin": [160, 110]})).unwrap();
    let f = summary(&mut s, id)["frame"].clone();
    assert!(near(f["x"].as_f64(), 40.0) && near(f["width"].as_f64(), 120.0), "{f}");
    s.execute("object.rotate", &json!({"angle": 180, "origin": "left"})).unwrap();
    let f = summary(&mut s, id)["frame"].clone();
    assert!(near(f["x"].as_f64(), -80.0), "{f}");
    s.execute("object.rotate", &json!({"angle": 180, "origin": [40, 70]})).unwrap();
    // setFrame: a page point is the point of the box that stays and that x, y place.
    s.execute("object.setFrame", &json!({"id": id, "frame": {"width": 60}, "origin": [160, 70]})).unwrap();
    let f = summary(&mut s, id)["frame"].clone();
    assert!(near(f["x"].as_f64(), 100.0) && near(f["width"].as_f64(), 60.0), "{f}");
    s.execute("object.transformEach", &json!({"scaleH": 2, "scaleV": 2, "origin": [100, 30]})).unwrap();
    let f = summary(&mut s, id)["frame"].clone();
    assert!(near(f["x"].as_f64(), 100.0) && near(f["y"].as_f64(), 30.0) && near(f["width"].as_f64(), 120.0), "{f}");
    for command in ["object.rotate", "object.scale", "object.reflect", "object.shear", "object.transformEach"] {
        let e = s.execute(command, &json!({"angle": 10, "sx": 2, "origin": "middle"})).unwrap_err().to_string();
        assert!(e.contains("\"topLeft\"") && e.contains("[x, y]"), "{command}: {e}");
    }
    let e = s.execute("object.setFrame", &json!({"id": id, "frame": {}, "origin": [1]})).unwrap_err().to_string();
    assert!(e.contains("[x, y]"), "{e}");
}

#[test]
fn inspect_reads_each_artboards_id() {
    let mut s = session();
    let id = s.execute("artboard.new", &json!({"name": "Back"})).unwrap()["id"].clone();
    let copy = s.execute("artboard.duplicate", &json!({"id": id, "art": false})).unwrap()["id"].clone();
    let boards = s.execute("file.inspect", &json!({})).unwrap()["artboards"].clone();
    assert_eq!((&boards[1]["id"], &boards[2]["id"]), (&id, &copy), "{boards}");
    assert!(boards[0]["id"].as_str().is_some_and(|b| b.starts_with("artboard:")), "{boards}");
}
