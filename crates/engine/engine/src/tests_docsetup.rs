//! File → Document Setup (`file.setup`): validation, one undo step, round-trips, and the
//! options other commands read (typographer's quotes, superscript/subscript, SVG text export).

use kition_vector_color::Color;
use kition_vector_doc::{CharPosition, DocSetup, ExportText, GridColors, GridSize, NodeId, NodeKind, ScriptMetrics, TextObject, TextStyleDef, Unit};
use kition_vector_tools::{PointerEvent, PointerKind, ToolKey};
use serde_json::{Value, json};

use super::*;

fn session() -> Session {
    let mut s = Session::new();
    s.execute("file.new", &json!({"width": 400, "height": 300})).unwrap();
    s
}

fn setup(s: &Session) -> &DocSetup {
    &s.doc().unwrap().doc.setup
}

fn text(s: &Session, id: NodeId) -> TextObject {
    match &s.doc().unwrap().doc.node(id).unwrap().kind {
        NodeKind::Text(t) => (**t).clone(),
        _ => panic!("not text"),
    }
}

fn create_text(s: &mut Session, t: &str) -> NodeId {
    NodeId(s.execute("text.add", &json!({"x": 10, "y": 50, "text": t, "fontSize": 20})).unwrap()["id"].as_u64().unwrap())
}

/// Click with the Type tool at (x, y) and type `keys` one at a time; returns the new text object.
fn type_at(s: &mut Session, x: f64, y: f64, keys: &[&str]) -> NodeId {
    let v = ViewInfo::default();
    s.select_tool("type", v).unwrap();
    for k in [PointerKind::Down, PointerKind::Up] {
        s.pointer(&PointerEvent::new(k, x, y), v).unwrap();
    }
    let id = s.doc().unwrap().selection.objects[0];
    for k in keys {
        s.tool_text(k, v).unwrap();
    }
    s.tool_key(ToolKey::Escape, Default::default(), v).unwrap();
    id
}

#[test]
fn query_reports_the_defaults_and_accepts_them_back() {
    let mut s = session();
    let q = s.execute("file.setup", &json!({})).unwrap();
    assert_eq!(q["units"], "pixels");
    assert_eq!(q["bleed"], json!({"top": 0.0, "bottom": 0.0, "left": 0.0, "right": 0.0}));
    assert_eq!(q["gridColors"], "light");
    assert_eq!(q["flattenerPreset"], "medium");
    assert_eq!(q["backgroundContents"], "transparent");
    assert_eq!(q["quotes"], json!({"double": {"open": "“", "close": "”"}, "single": {"open": "‘", "close": "’"}}));
    assert_eq!(q["typographersQuotes"], true);
    assert_eq!(q["superscript"], json!({"size": 0.583, "position": 0.333}));
    // Feeding the report back changes nothing (and records no undo step).
    assert_eq!(s.execute("file.setup", &q).unwrap(), q);
    assert!(s.doc().unwrap().history.undo.is_empty());
    assert_eq!(*setup(&s), DocSetup::default());
}

#[test]
fn many_settings_are_one_undo_step() {
    let mut s = session();
    let before = s.doc().unwrap().doc.clone();
    let r = s
        .execute(
            "file.setup",
            &json!({
                "units": "millimeters", "bleed": {"top": 9, "right": 4.5}, "gridSize": "large", "gridColors": "blue",
                "simulatePaper": true, "flattenerPreset": "high", "discardWhiteOverprint": false,
                "outlineImages": true, "highlightSubstitutedGlyphs": true, "exportText": "appearance",
                "superscript": {"size": 0.6}, "subscript": {"position": 0.2}, "smallCapsSize": 0.75,
            }),
        )
        .unwrap();
    assert_eq!(r["gridColors"], "blue");
    let d = &s.doc().unwrap().doc;
    assert_eq!(d.units, Unit::Millimeters);
    let st = &d.setup;
    assert_eq!(st.bleed, [9.0, 0.0, 0.0, 4.5]);
    assert_eq!((st.grid_size, st.simulate_paper, st.outline_images, st.highlight_substituted_glyphs), (GridSize::Large, true, true, true));
    assert_eq!((st.flattener(), st.discard_white_overprint, st.export_text), ("high", false, ExportText::Appearance));
    assert_eq!((st.superscript, st.subscript), (ScriptMetrics { size: 60.0, position: 33.3 }, ScriptMetrics { size: 58.3, position: 20.0 }));
    assert_eq!(st.small_caps_size, 75.0);
    let undo: Vec<&str> = s.doc().unwrap().history.undo.iter().map(|e| e.label.as_str()).collect();
    assert_eq!(undo, ["Document Setup"]);
    s.execute("edit.undo", &json!({})).unwrap();
    assert_eq!(*s.doc().unwrap().doc, *before);
}

#[test]
fn bad_values_are_rejected_and_change_nothing() {
    let mut s = session();
    for p in [
        json!({"bleed": 97}),
        json!({"bleed": [1, 2, 3]}),
        json!({"bleed": {"middle": 2}}),
        json!({"bleed": -1}),
        json!({"gridSize": "huge"}),
        json!({"gridColors": {"paper": {"rgb": "#ffffff"}}}),
        json!({"gridColors": "Plaid"}),
        json!({"gridColors": "Blue"}),
        json!({"language": "Klingon"}),
        json!({"quotes": {"double": {"open": "“”"}}}),
        json!({"quotes": {"triple": {"open": "“", "close": "”"}}}),
        json!({"superscript": {"size": 0}}),
        json!({"exportText": "pdf"}),
        json!({"flattenerPreset": "Ultra"}),
        json!({"backgroundContents": "grey"}),
        json!({"simulatePaper": "yes"}),
        json!({"units": "furlongs"}),
        json!({"bleed": 9, "nonsense": true}),
        json!([1, 2]),
    ] {
        assert!(s.execute("file.setup", &p).is_err(), "{p}");
    }
    assert_eq!(*setup(&s), DocSetup::default());
    assert!(s.doc().unwrap().history.undo.is_empty());
}

#[test]
fn set_units_is_an_alias() {
    let mut s = session();
    s.execute("file.setUnits", &json!({"units": "inches"})).unwrap();
    assert_eq!(s.doc().unwrap().doc.units, Unit::Inches);
    assert_eq!(s.execute("file.setup", &json!({})).unwrap()["units"], "inches");
    assert!(s.execute("file.setUnits", &json!({"units": "parsecs"})).is_err());
}

#[test]
fn language_picks_its_quotes_unless_quotes_are_given() {
    let mut s = session();
    s.execute("file.setup", &json!({"language": "de-DE"})).unwrap();
    assert_eq!(setup(&s).language, "de-DE");
    assert_eq!(setup(&s).quotes.double, ['„', '“']);
    s.execute("file.setup", &json!({"language": "fr-FR", "quotes": {"double": {"open": "“", "close": "”"}}})).unwrap();
    assert_eq!((setup(&s).quotes.double, setup(&s).quotes.single), (['“', '”'], ['‹', '›']));
}

#[test]
fn typographers_quotes_setting_changes_typed_quotes() {
    let mut s = session();
    let id = type_at(&mut s, 50.0, 50.0, &["\"", "H", "i", "\"", " ", "i", "t", "'", "s"]);
    assert_eq!(text(&s, id).plain_text(), "“Hi” it’s");
    // The document's quote style.
    s.execute("file.setup", &json!({"language": "de-DE"})).unwrap();
    let id = type_at(&mut s, 50.0, 150.0, &["\"", "a", "\""]);
    assert_eq!(text(&s, id).plain_text(), "„a“");
    // Straight quotes with the option off.
    s.execute("file.setup", &json!({"typographersQuotes": false})).unwrap();
    let id = type_at(&mut s, 50.0, 250.0, &["\"", "b", "'"]);
    assert_eq!(text(&s, id).plain_text(), "\"b'");
}

#[test]
fn smart_punctuation_uses_the_document_quotes() {
    let mut s = session();
    s.execute("file.setup", &json!({"language": "fr-FR"})).unwrap();
    let id = create_text(&mut s, "\"oui\" 'non'");
    s.execute("text.smartPunctuation", &json!({"scope": "document"})).unwrap();
    assert_eq!(text(&s, id).plain_text(), "«oui» ‹non›");
}

#[test]
fn superscript_and_small_caps_use_and_follow_the_setup_sizes() {
    let mut s = session();
    let id = create_text(&mut s, "E=mc2");
    s.execute("file.setup", &json!({"superscript": {"size": 0.5, "position": 0.4}})).unwrap();
    s.execute("text.setRangeStyle", &json!({"id": id.0, "start": 4, "end": 5, "position": "superscript"})).unwrap();
    s.execute("text.setFormat", &json!({"ids": [id.0], "smallCaps": true})).unwrap();
    let t = text(&s, id);
    assert_eq!(t.runs.last().unwrap().style.position, CharPosition::Superscript(ScriptMetrics { size: 50.0, position: 40.0 }));
    assert!(t.runs.iter().all(|r| r.style.small_caps == Some(70.0)));
    let narrow = t.cached_bounds.unwrap();
    // A Document Setup change restyles the text in the same undo step.
    let undo = s.doc().unwrap().history.undo.len();
    s.execute("file.setup", &json!({"superscript": {"size": 1}, "smallCapsSize": 1})).unwrap();
    assert_eq!(s.doc().unwrap().history.undo.len(), undo + 1);
    let t = text(&s, id);
    assert_eq!(t.runs.last().unwrap().style.position, CharPosition::Superscript(ScriptMetrics { size: 100.0, position: 40.0 }));
    assert!(t.runs.iter().all(|r| r.style.small_caps == Some(100.0)));
    assert!(t.cached_bounds.unwrap().width() > narrow.width(), "bounds follow the bigger glyphs");
    s.execute("text.setFormat", &json!({"ids": [id.0], "position": "normal", "smallCaps": false})).unwrap();
    assert!(text(&s, id).runs.iter().all(|r| r.style.position == CharPosition::Normal && r.style.small_caps.is_none()));
    assert!(s.execute("text.setFormat", &json!({"ids": [id.0], "position": "sideways"})).is_err());
}

#[test]
fn character_styles_follow_the_setup_sizes() {
    let mut s = session();
    let attrs = json!({"position": {"kind": "subscript", "size": 0.583, "position": 0.333}, "smallCaps": 0.7});
    Arc::make_mut(&mut s.doc_mut().unwrap().doc).char_styles.push(TextStyleDef {
        uid: Default::default(),
        name: "Note".into(),
        attrs: attrs.as_object().unwrap().clone(),
    });
    s.execute("file.setup", &json!({"subscript": {"size": 0.4}, "smallCapsSize": 0.8})).unwrap();
    let def = &s.doc().unwrap().doc.char_styles[0];
    assert_eq!(def.attrs["position"], json!({"kind": "subscript", "size": 0.4, "position": 0.333}));
    assert_eq!(def.attrs["smallCaps"], json!(0.8));
}

#[test]
fn setup_survives_save_and_load() {
    let mut s = session();
    s.execute(
        "file.setup",
        &json!({"bleed": {"top": 9, "bottom": 9, "left": 18, "right": 18}, "gridColors": {"paper": {"rgb": "#ff0000"}, "checker": {"rgb": "#00ff00"}}, "language": "ja-JP", "exportText": "appearance"}),
    )
    .unwrap();
    let d = &s.doc().unwrap().doc;
    let back = kdm_model::file::load(&kdm_model::file::save(d)).unwrap();
    assert_eq!(back.setup, d.setup);
    assert_eq!(back.setup.grid_colors, GridColors::Custom([Color::rgb8(255, 0, 0), Color::rgb8(0, 255, 0)]));
    assert_eq!(s.execute("file.setup", &json!({})).unwrap()["gridColors"], json!({"paper": {"rgb": "#FF0000"}, "checker": {"rgb": "#00FF00"}}));
}

#[test]
fn svg_text_export_follows_the_export_text_setting() {
    let mut s = session();
    create_text(&mut s, "Hello");
    let svg = |s: &mut Session, p: Value| {
        let mut p = p;
        p["format"] = json!("svg");
        let r = s.execute("file.export", &p).unwrap();
        String::from_utf8(kition_vector_format::base64_decode(r["dataBase64"].as_str().unwrap()).unwrap()).unwrap()
    };
    assert!(svg(&mut s, json!({})).contains("<text"));
    s.execute("file.setup", &json!({"exportText": "appearance"})).unwrap();
    assert!(!svg(&mut s, json!({})).contains("<text"));
    // An explicit option still wins.
    assert!(svg(&mut s, json!({"outlineText": false})).contains("<text"));
}

#[test]
fn discard_white_overprint_keeps_white_overprints_in_overprint_preview() {
    let mut s = session();
    let rect = |s: &mut Session, color: &str| {
        let id = s.execute("shape.rectangle", &json!({"x": 0, "y": 0, "width": 40, "height": 40})).unwrap()["id"].as_u64().unwrap();
        s.execute("paint.setFill", &json!({"ids": [id], "color": {"rgb": color}})).unwrap();
        s.execute("paint.setStroke", &json!({"ids": [id], "none": true})).unwrap();
        id
    };
    rect(&mut s, "#ff0000");
    let white = rect(&mut s, "#ffffff");
    s.execute("object.setOverprint", &json!({"fill": true, "ids": [white]})).unwrap();
    let centre = |s: &Session| {
        let opts = kition_vector_render::RenderOptions { background: Some([255; 4]), overprint_preview: true, ..Default::default() };
        kition_vector_render::Renderer::new().render(&s.doc().unwrap().doc, 40, 40, kition_vector_geom::Affine::IDENTITY, &opts).pixel(20, 20)
    };
    // On by default: the white knocks out as it will print.
    assert_eq!(centre(&s), [255, 255, 255, 255]);
    s.execute("file.setup", &json!({"discardWhiteOverprint": false})).unwrap();
    let [r, g, b, _] = centre(&s);
    assert!(r > 200 && g < 60 && b < 60, "a white overprint vanishes: {:?}", [r, g, b]);
}

#[test]
fn saved_flattener_presets_and_background_contents() {
    let mut s = session();
    s.execute("flattener.presets.save", &json!({"name": "Proofs", "preset": "high"})).unwrap();
    assert_eq!(s.execute("file.setup", &json!({"flattenerPreset": "proofs"})).unwrap()["flattenerPreset"], "Proofs");
    assert_eq!(s.execute("file.setup", &json!({"flattenerPreset": "medium"})).unwrap()["flattenerPreset"], "medium");
    assert_eq!(setup(&s).flattener_preset, None, "the default is not stored");
    let r = s.execute("file.setup", &json!({"backgroundContents": "white"})).unwrap();
    assert_eq!(r["backgroundContents"], "white");
    assert_eq!(setup(&s).background, kition_vector_doc::Background::White);
}
