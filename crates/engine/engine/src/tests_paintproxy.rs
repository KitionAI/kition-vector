//! Fill/Stroke proxy commands: invert, complement, last colour/gradient, swap/default on type and
//! the Session's recent colours.

use kition_vector_color::{Color, Paint};
use kition_vector_doc::NodeKind;
use serde_json::{Value, json};

use super::*;

fn session() -> Session {
    let mut s = Session::new();
    s.execute("file.new", &json!({"width": 400, "height": 300})).unwrap();
    s
}

fn rect(s: &mut Session) -> NodeId {
    let r = s.execute("shape.rectangle", &json!({"x": 10, "y": 10, "width": 100, "height": 50})).unwrap();
    NodeId(r["id"].as_u64().unwrap())
}

fn node(s: &Session, id: NodeId) -> kition_vector_doc::Node {
    s.doc().unwrap().doc.node(id).unwrap().clone()
}

fn hexes(s: &Session) -> Vec<String> {
    s.recent_colors.iter().map(Color::to_hex).collect()
}

#[test]
fn complement_of_red_on_the_fill_only_gives_cyan() {
    let mut s = session();
    let id = rect(&mut s);
    s.execute("paint.setStroke", &json!({"color": {"rgb": "#ff0000"}})).unwrap();
    s.execute("paint.setFill", &json!({"color": {"rgb": "#ff0000"}})).unwrap();
    let r = s.execute("paint.complement", &json!({})).unwrap();
    assert_eq!(r["changed"], 1);
    let n = node(&s, id);
    assert_eq!(n.appearance.fill_paint().color().unwrap().to_hex(), "#00ffff");
    assert_eq!(n.appearance.stroke_paint().color().unwrap().to_hex(), "#ff0000");
    // One undo step, and the new colour is remembered.
    assert_eq!(s.last_solid.to_hex(), "#00ffff");
    s.execute("edit.undo", &json!({})).unwrap();
    assert_eq!(node(&s, id).appearance.fill_paint().color().unwrap().to_hex(), "#ff0000");
    // `stroke: true` picks the stroke whatever proxy is in front.
    s.execute("paint.complement", &json!({"stroke": true})).unwrap();
    assert_eq!(node(&s, id).appearance.stroke_paint().color().unwrap().to_hex(), "#00ffff");
}

#[test]
fn invert_keeps_cmyk_and_acts_on_defaults_without_selection() {
    let mut s = session();
    let id = rect(&mut s);
    s.execute("paint.setFill", &json!({"color": {"cmyk": [0.0, 1.0, 1.0, 0.0]}})).unwrap();
    s.execute("paint.invert", &json!({})).unwrap();
    let c = node(&s, id).appearance.fill_paint().color().unwrap();
    assert!(matches!(c, Color::Cmyk { .. }), "{c:?}");
    assert_ne!(c, Color::cmyk(0.0, 1.0, 1.0, 0.0));
    // A CMYK complement stays CMYK too (K kept).
    s.execute("paint.setFill", &json!({"color": {"cmyk": [0.0, 1.0, 1.0, 0.25]}})).unwrap();
    s.execute("paint.complement", &json!({})).unwrap();
    assert_eq!(node(&s, id).appearance.fill_paint().color(), Some(Color::cmyk(1.0, 0.0, 0.0, 0.25)));
    // Nothing selected: the default fill changes and the document doesn't.
    s.execute("edit.deselectAll", &json!({})).unwrap();
    let before = s.doc().unwrap().doc.clone();
    s.paint.fill = Paint::solid(Color::rgb(1.0, 1.0, 0.0));
    s.execute("paint.invert", &json!({})).unwrap();
    assert_eq!(s.paint.fill.color().unwrap().to_hex(), "#0000ff");
    assert_eq!(s.doc().unwrap().doc, before);
}

#[test]
fn last_color_and_gradient_are_reapplied() {
    let mut s = session();
    let id = rect(&mut s);
    s.execute(
        "paint.setFill",
        &json!({"gradient": {"kind": "radial", "stops": [{"position": 0, "color": {"rgb": "#ff0000"}}, {"position": 1, "color": {"rgb": "#0000ff"}}]}}),
    )
    .unwrap();
    s.execute("paint.setFill", &json!({"color": {"rgb": "#336699"}})).unwrap();
    assert_eq!(node(&s, id).appearance.fill_paint().color().unwrap().to_hex(), "#336699");
    // `.` brings back the gradient after a solid colour, `,` the colour after the gradient.
    s.execute("paint.lastGradient", &json!({})).unwrap();
    let Paint::Gradient(g) = node(&s, id).appearance.fill_paint() else { panic!("not a gradient") };
    assert_eq!(g.gradient.stops[0].color.to_hex(), "#ff0000");
    assert!(g.geom.is_none(), "fitted to the object");
    s.execute("paint.lastColor", &json!({})).unwrap();
    assert_eq!(node(&s, id).appearance.fill_paint().color().unwrap().to_hex(), "#336699");
    // On the stroke proxy they paint the stroke and focus it.
    s.execute("paint.lastColor", &json!({"stroke": true})).unwrap();
    assert_eq!(node(&s, id).appearance.stroke_paint().color().unwrap().to_hex(), "#336699");
    assert!(!s.fill_active);
    let r = s.execute("paint.recent", &json!({})).unwrap();
    assert_eq!(r["lastColor"]["hex"], "#336699");
    assert_eq!(r["lastGradient"]["gradient"]["kind"], "radial");
}

#[test]
fn swap_and_default_work_on_type() {
    let mut s = session();
    let r = s.execute("text.add", &json!({"x": 10, "y": 50, "text": "Hi"})).unwrap();
    let id = NodeId(r["id"].as_u64().unwrap());
    s.execute("select.set", &json!({"ids": [id.0]})).unwrap();
    s.execute("paint.setFill", &json!({"color": {"rgb": "#ff0000"}})).unwrap();
    s.execute("paint.setStroke", &json!({"none": true})).unwrap();
    let style = |s: &Session| match &node(s, id).kind {
        NodeKind::Text(t) => t.first_style(),
        _ => panic!("not text"),
    };
    s.execute("paint.swap", &json!({})).unwrap();
    let st = style(&s);
    assert_eq!(st.fill, Paint::None);
    assert_eq!(st.stroke.color().unwrap().to_hex(), "#ff0000");
    assert!(st.stroke_width > 0.0, "a painted stroke is visible");
    s.execute("paint.default", &json!({})).unwrap();
    let st = style(&s);
    assert_eq!(st.fill, Paint::solid(Color::BLACK));
    assert_eq!(st.stroke, Paint::None);
}

#[test]
fn recent_colors_are_fed_by_every_paint_command() {
    let mut s = session();
    let id = rect(&mut s);
    s.execute("paint.setFill", &json!({"color": {"rgb": "#ff0000"}})).unwrap();
    s.execute("paint.setStroke", &json!({"color": {"rgb": "#00ff00"}})).unwrap();
    s.execute("paint.setFill", &json!({"color": {"rgb": "#ff0000"}})).unwrap();
    assert_eq!(hexes(&s)[..2], ["#ff0000", "#00ff00"]);
    // The eyedropper's colour sample goes through the same path.
    s.execute("paint.sampleColor", &json!({"color": {"rgb": "#0000ff"}, "stroke": false})).unwrap();
    assert_eq!(hexes(&s)[0], "#0000ff");
    // None and gradients don't add colours.
    s.execute("paint.none", &json!({})).unwrap();
    s.execute("paint.setFill", &json!({"gradient": {"kind": "linear"}})).unwrap();
    assert_eq!(hexes(&s).len(), 3);
    // The list holds the newest `RECENT_MAX` colours.
    for i in 0..20u8 {
        s.execute("paint.setFill", &json!({"color": {"rgb": Color::rgb8(i, 0, 0).to_hex()}})).unwrap();
    }
    assert_eq!(s.recent_colors.len(), Session::RECENT_MAX);
    assert_eq!(s.recent_colors[0].to_hex(), "#130000");
    let r = s.execute("paint.recent", &json!({})).unwrap();
    assert_eq!(r["colors"][0]["hex"], "#130000");
    let _ = id;
}

#[test]
fn live_previews_remember_only_the_committed_colour() {
    let mut s = session();
    rect(&mut s);
    s.begin_interaction("Color").unwrap();
    for hex in ["#100000", "#200000", "#300000"] {
        s.preview("paint.setFill", &json!({"color": {"rgb": hex}})).unwrap();
    }
    assert!(s.recent_colors.is_empty(), "nothing is remembered while dragging");
    s.commit_interaction().unwrap();
    assert_eq!(hexes(&s), ["#300000"]);
    s.begin_interaction("Color").unwrap();
    s.preview("paint.setFill", &json!({"color": {"rgb": "#400000"}})).unwrap();
    s.cancel_interaction().unwrap();
    assert_eq!(hexes(&s), ["#300000"], "a cancelled preview is forgotten");
}

#[test]
fn focus_false_keeps_the_active_proxy() {
    let mut s = session();
    let id = rect(&mut s);
    assert!(s.fill_active);
    s.execute("paint.setStroke", &json!({"color": {"rgb": "#ff0000"}, "focus": false})).unwrap();
    assert!(s.fill_active);
    assert_eq!(node(&s, id).appearance.stroke_paint().color().unwrap().to_hex(), "#ff0000");
}

#[test]
fn a_mixed_selection_shows_a_question_mark_proxy() {
    let mut s = session();
    let a = rect(&mut s);
    let b = rect(&mut s);
    let q = |s: &mut Session| s.execute("paint.proxies", &json!({})).unwrap();
    s.execute("select.set", &json!({"ids": [a.0, b.0]})).unwrap();
    s.execute("paint.setFill", &json!({"color": {"rgb": "#ff0000"}})).unwrap();
    let r = q(&mut s);
    assert_eq!((r["fillMixed"].as_bool(), r["strokeMixed"].as_bool()), (Some(false), Some(false)));
    assert_eq!(r["fillActive"], true);
    s.execute("paint.setFill", &json!({"color": {"rgb": "#00ff00"}, "ids": [b.0]})).unwrap();
    let r = q(&mut s);
    assert_eq!((r["fillMixed"].as_bool(), r["strokeMixed"].as_bool()), (Some(true), Some(false)));
    assert_eq!(r["fill"]["color"], json!(Color::rgb(1.0, 0.0, 0.0)), "the first selected object's fill");
    // One selected object, or the same gradient fitted to different objects, is never mixed.
    s.execute("select.set", &json!({"ids": [b.0]})).unwrap();
    assert_eq!(q(&mut s)["fillMixed"], false);
    s.execute("select.set", &json!({"ids": [a.0, b.0]})).unwrap();
    s.execute(
        "paint.setFill",
        &json!({"gradient": {"stops": [{"position": 0, "color": {"rgb": "#000000"}}, {"position": 1, "color": {"rgb": "#ffffff"}}]}}),
    )
    .unwrap();
    assert_eq!(s.proxy_mixed(), (false, false));
    s.execute("edit.deselectAll", &json!({})).unwrap();
    assert_eq!(q(&mut s)["fillMixed"], false);
}

#[test]
fn every_selection_change_bumps_the_revision() {
    // The "?" proxy is cached per revision, so selecting by Magic Wand or font must bump it.
    let mut s = session();
    let a = rect(&mut s);
    s.execute("paint.setFill", &json!({"color": {"rgb": "#ff0000"}})).unwrap();
    let b = rect(&mut s);
    s.execute("paint.setFill", &json!({"color": {"rgb": "#fa0000"}})).unwrap();
    s.execute("edit.deselectAll", &json!({})).unwrap();
    let rev = s.doc().unwrap().revision;
    s.execute("select.magicWand", &json!({"id": a.0})).unwrap();
    assert_eq!(s.doc().unwrap().selection.len(), 2, "{a:?} and {b:?} are within the tolerance");
    assert!(s.doc().unwrap().revision > rev);
    assert_eq!(s.proxy_mixed(), (true, false));
    let r = s.execute("text.add", &json!({"x": 10, "y": 150, "text": "Hi"})).unwrap();
    let family = match &node(&s, NodeId(r["id"].as_u64().unwrap())).kind {
        NodeKind::Text(t) => t.first_style().font_family,
        _ => panic!("not text"),
    };
    let rev = s.doc().unwrap().revision;
    s.execute("select.font", &json!({"fontFamily": family})).unwrap();
    assert!(s.doc().unwrap().revision > rev);
}

#[test]
fn proxies_show_the_first_selected_object_or_the_defaults() {
    let mut s = session();
    let id = rect(&mut s);
    s.execute("paint.setFill", &json!({"color": {"rgb": "#123456"}})).unwrap();
    assert_eq!(s.proxy_paints().0.color().unwrap().to_hex(), "#123456");
    s.execute("edit.deselectAll", &json!({})).unwrap();
    s.paint.fill = Paint::solid(Color::WHITE);
    assert_eq!(s.proxy_paints().0, Paint::solid(Color::WHITE));
    // Type shows its first run's paints.
    let r = s.execute("text.add", &json!({"x": 10, "y": 50, "text": "Hi"})).unwrap();
    s.execute("select.set", &json!({"ids": [r["id"]]})).unwrap();
    s.execute("paint.setFill", &json!({"color": {"rgb": "#654321"}})).unwrap();
    assert_eq!(s.proxy_paints().0.color().unwrap().to_hex(), "#654321");
    assert_eq!(s.execute("paint.proxies", &json!({})).unwrap()["fill"], json!(s.proxy_paints().0));
    let _ = id;
}

#[test]
fn region_paint_and_appearance_items_feed_recent_colours() {
    let mut s = session();
    let id = rect(&mut s);
    s.execute("appearance.setItem", &json!({"index": 0, "color": {"rgb": "#0a0b0c"}})).unwrap();
    assert_eq!(hexes(&s)[0], "#0a0b0c");
    // Opacity alone doesn't change the recent colours.
    s.execute("appearance.setItem", &json!({"index": 0, "opacity": 0.5})).unwrap();
    assert_eq!(hexes(&s).len(), 1);
    s.execute("livePaint.make", &json!({"ids": [id.0]})).unwrap();
    let g = s.doc().unwrap().selection.objects[0];
    s.execute("livePaint.fill", &json!({"group": g.0, "point": [50, 30], "color": {"rgb": "#00ff00"}})).unwrap();
    assert_eq!(hexes(&s)[0], "#00ff00");
}

#[test]
fn a_group_shows_its_contents_in_the_proxies() {
    let mut s = session();
    let a = rect(&mut s);
    s.execute("paint.setFill", &json!({"color": {"rgb": "#ff0000"}})).unwrap();
    let b = rect(&mut s);
    s.execute("paint.setFill", &json!({"color": {"rgb": "#ff0000"}})).unwrap();
    s.execute("select.set", &json!({"ids": [a.0, b.0]})).unwrap();
    s.execute("arrange.group", &json!({})).unwrap();
    // The group shows what the paint commands change: its contents' red fill, not mixed.
    assert_eq!(s.doc().unwrap().selection.len(), 1);
    assert_eq!(s.proxy_paints().0.color().unwrap().to_hex(), "#ff0000");
    assert_eq!(s.proxy_mixed(), (false, false));
    // Contents that differ make even a single selected group a "?" proxy.
    s.execute("paint.setFill", &json!({"color": {"rgb": "#00ff00"}, "ids": [b.0]})).unwrap();
    assert_eq!(s.execute("paint.proxies", &json!({})).unwrap()["fillMixed"], true);
    // An empty selection shows the defaults.
    s.execute("edit.deselectAll", &json!({})).unwrap();
    assert_eq!(s.proxy_paints().0, s.paint.fill);
}

#[test]
fn paint_and_effect_colours_are_kdm_colors_not_strings() {
    let mut s = session();
    let id = rect(&mut s);
    for cmd in ["paint.setFill", "paint.setStroke"] {
        let e = s.execute(cmd, &json!({"ids": [id.0], "color": "#ff0000"})).unwrap_err().to_string();
        assert!(e.contains("color") && e.contains(r##"{"rgb": "#ff0000"}"##), "{cmd}: {e}");
        s.execute(cmd, &json!({"ids": [id.0], "color": {"rgb": "#ff0000"}})).unwrap();
    }
    assert_eq!(node(&s, id).appearance.fill_paint(), Paint::solid(Color::rgb8(255, 0, 0)));
    let e =
        s.execute("effect.apply", &json!({"ids": [id.0], "effect": "stylize.dropShadow", "params": {"color": "#00ff00"}})).unwrap_err().to_string();
    assert!(e.contains("color") && e.contains(r##"{"rgb": "#00ff00"}"##), "{e}");
    s.execute("effect.apply", &json!({"ids": [id.0], "effect": "stylize.dropShadow", "params": {"color": {"rgb": "#00ff00"}}})).unwrap();
    let e = s.execute("effect.setParams", &json!({"ids": [id.0], "index": 0, "params": {"color": "#0000ff"}})).unwrap_err().to_string();
    assert!(e.contains(r##"{"rgb": "#0000ff"}"##), "{e}");
}

#[test]
fn stop_swatch_and_item_colours_are_kdm_colors_not_strings() {
    let mut s = session();
    let id = rect(&mut s);
    let refused = |s: &mut Session, cmd: &str, p: Value| {
        let e = s.execute(cmd, &p).unwrap_err().to_string();
        assert!(e.contains(r##"{"rgb": "#123456"}"##) && e.contains("not the string"), "{cmd} {p}: {e}");
    };
    let stops = |c: Value| json!([{"position": 0, "color": c}, {"position": 1, "color": {"rgb": "#ffffff"}}]);
    refused(&mut s, "paint.setFill", json!({"ids": [id.0], "gradient": {"stops": stops(json!("#123456"))}}));
    s.execute("paint.setFill", &json!({"ids": [id.0], "gradient": {"stops": stops(json!({"rgb": "#123456"}))}})).unwrap();
    refused(&mut s, "paint.editGradient", json!({"ids": [id.0], "stops": stops(json!("#123456"))}));
    refused(&mut s, "paint.sampleColor", json!({"ids": [id.0], "color": "#123456", "stop": 0}));
    s.execute("paint.sampleColor", &json!({"ids": [id.0], "color": {"rgb": "#123456"}, "stop": 0})).unwrap();
    refused(&mut s, "appearance.setItem", json!({"ids": [id.0], "index": 0, "color": "#123456"}));
    refused(&mut s, "swatch.new", json!({"name": "Mine", "color": "#123456"}));
    refused(&mut s, "swatch.new", json!({"colors": [{"rgb": "#ffffff"}, "#123456"]}));
    refused(&mut s, "swatch.newGroup", json!({"name": "Mine", "colors": ["#123456"]}));
    s.execute("swatch.new", &json!({"name": "Mine", "color": {"rgb": "#123456"}})).unwrap();
    refused(&mut s, "swatch.edit", json!({"name": "Mine", "color": "#123456"}));
    refused(&mut s, "swatch.edit", json!({"name": "Mine", "paint": {"color": "#123456"}}));
    s.execute("swatch.newGroup", &json!({"name": "Group", "colors": [{"rgb": "#123456"}]})).unwrap();
    refused(&mut s, "swatch.editGroup", json!({"group": "Group", "colors": ["#123456"]}));
}

#[test]
fn text_guide_recolor_and_object_colours_are_kdm_colors_not_strings() {
    let mut s = session();
    let id = rect(&mut s);
    let refused = |s: &mut Session, cmd: &str, p: Value| {
        let e = s.execute(cmd, &p).unwrap_err().to_string();
        assert!(e.contains(r##"{"rgb": "#123456"}"##) && e.contains("not the string"), "{cmd} {p}: {e}");
    };
    // Type.
    refused(&mut s, "text.add", json!({"x": 10, "y": 200, "text": "Hi", "color": "#123456"}));
    refused(&mut s, "text.addInPath", json!({"path": id.0, "text": "Hi", "color": "#123456"}));
    let text = s.execute("text.add", &json!({"x": 10, "y": 200, "text": "Hi", "color": {"rgb": "#123456"}})).unwrap()["id"].as_u64().unwrap();
    refused(&mut s, "text.setStyle", json!({"ids": [text], "fill": "#123456"}));
    s.execute("text.setStyle", &json!({"ids": [text], "fill": {"rgb": "#123456"}})).unwrap();
    refused(&mut s, "text.setRangeStyle", json!({"id": text, "fill": "#123456"}));
    refused(&mut s, "text.setRangeStyle", json!({"id": text, "stroke": "#123456"}));
    s.execute("text.setRangeStyle", &json!({"id": text, "fill": {"rgb": "#123456"}, "stroke": "none"})).unwrap();
    // The colour queries and themes.
    refused(&mut s, "color.harmony", json!({"color": "#123456", "rule": "triad"}));
    refused(&mut s, "color.convert", json!({"color": "#123456", "to": "cmyk"}));
    refused(&mut s, "color.gamutCheck", json!({"colors": [{"rgb": "#ffffff"}, "#123456"]}));
    refused(&mut s, "colorTheme.save", json!({"colors": ["#123456"]}));
    refused(&mut s, "colorTheme.save", json!({"color": "#123456", "rule": "triad"}));
    // Recolor Artwork and its readouts.
    s.execute("select.set", &json!({"ids": [id.0]})).unwrap();
    refused(&mut s, "recolor.apply", json!({"map": [{"from": ["rgb 0 0 0"], "to": "#123456"}]}));
    refused(&mut s, "recolor.apply", json!({"map": {"rgb 0 0 0": "#123456"}}));
    refused(&mut s, "recolor.randomize", json!({"map": [{"from": ["rgb 0 0 0"], "to": "#123456"}]}));
    s.execute("swatch.newGroup", &json!({"name": "Theme", "colors": [{"rgb": "#ffffff"}]})).unwrap();
    refused(&mut s, "recolor.apply", json!({"map": [], "group": "Theme", "groupColors": ["#123456"]}));
    let listed = s.execute("recolor.colors", &json!({})).unwrap();
    assert!(listed["colors"].as_array().unwrap().iter().all(|c| c["color"].is_object() && c.get("hex").is_none()), "{listed}");
    let reduced = s.execute("recolor.reduce", &json!({})).unwrap();
    assert!(reduced["map"].as_array().unwrap().iter().all(|row| row["to"].is_object()), "{reduced}");
    assert!(s.execute("color.convert", &json!({"color": {"rgb": "#123456"}, "to": "cmyk"})).unwrap().get("hex").is_none());
    // Libraries, meshes, symbols, halftones, slices, the document setup and the perspective grid.
    refused(&mut s, "library.add", json!({"kind": "fillColor", "color": "#123456"}));
    refused(&mut s, "object.mesh.setPointColor", json!({"id": id.0, "index": 0, "color": "#123456"}));
    refused(&mut s, "object.mesh.addLine", json!({"id": id.0, "x": 20, "y": 20, "color": "#123456"}));
    refused(&mut s, "symbol.adjust", json!({"tool": "stain", "points": [[20, 20]], "color": "#123456"}));
    refused(&mut s, "object.vectorHalftone", json!({"color": "#123456"}));
    refused(&mut s, "file.setup", json!({"gridColors": {"paper": "#123456", "checker": {"rgb": "#ffffff"}}}));
    refused(&mut s, "perspective.grid.define", json!({"leftColor": "#123456"}));
    s.execute("object.slice.make", &json!({})).unwrap();
    s.execute("select.object.slices", &json!({})).unwrap();
    refused(&mut s, "object.slice.options", json!({"kind": "noImage", "background": {"kind": "color", "color": "#123456"}}));
    s.execute("object.slice.options", &json!({"kind": "noImage", "background": {"kind": "color", "color": {"rgb": "#123456"}}})).unwrap();
}
