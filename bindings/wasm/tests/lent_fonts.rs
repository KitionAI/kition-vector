//! Regression (`regressions/issue-host-fonts`): a drawing is set in the fonts installed where the host
//! runs. The kit names the families of its text, takes the files the host lends (engine contract
//! E9b), and the font menu offers what it can lend. A test binary of its own, in one test: lent fonts
//! are the process's.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use kition_fontbook::testing::{TestFont, collection};
use kition_kit::KitDocument;
use kition_kit::fonts::{FontFamilyEntry, FontFile, FontUse};
use kition_vector_kit::VectorDocument;
use serde_json::{Value, json};

fn run(doc: &mut VectorDocument, command: &str, params: Value) -> Value {
    doc.execute(command, params).unwrap_or_else(|error| panic!("{command}: {error}"))
}

fn font(font_family: &str, weight: u16, italic: bool) -> FontUse {
    FontUse { font_family: font_family.into(), weight: Some(weight), italic: Some(italic) }
}

fn drawn(doc: &VectorDocument) -> Vec<u8> {
    doc.render(0.0, 0.0, 1.0, 600, 400).unwrap()
}

/// The frame of the drawing's one text.
fn frame(doc: &VectorDocument) -> (f64, f64) {
    fn text(node: &Value) -> Option<&Value> {
        if node["kind"] == "text" { Some(&node["frame"]) } else { node["children"].as_array()?.iter().find_map(text) }
    }
    let read = doc.inspect().unwrap();
    let frame = read["layers"].as_array().unwrap().iter().find_map(text).unwrap();
    (frame["x"].as_f64().unwrap(), frame["width"].as_f64().unwrap())
}

#[test]
fn a_drawing_is_set_in_the_fonts_the_host_lends() {
    let mut doc = VectorDocument::create("Lent.kvector", 600, 400).unwrap();
    assert!(doc.font_families().is_empty());
    run(&mut doc, "text.add", json!({ "x": 40, "y": 80, "text": "中文标题 Q1", "fontSize": 40, "fontFamily": "测试宋体" }));
    run(&mut doc, "text.add", json!({ "x": 40, "y": 180, "text": "Report", "fontSize": 40, "fontFamily": "Test Sans", "fontStyle": "Bold Italic" }));
    let named = [font("测试宋体", 400, false), font("Test Sans", 700, true)];
    assert_eq!(doc.font_families(), named);
    let mut doc = VectorDocument::open("Lent.kvector", &doc.save(None).unwrap()).unwrap();
    assert_eq!(doc.font_families(), named);

    // The fonts a command sets text in, before it runs, one of several run together too.
    let step = json!({ "x": 0, "y": 0, "text": "Total", "fontFamily": "Test Mono", "fontStyle": "SemiBold" });
    assert_eq!(doc.command_fonts("text.add", &step), [font("Test Mono", 600, false)]);
    let batch = json!({ "steps": [{ "command": "text.add", "params": step }, { "command": "text.fontList", "params": {} }, {}] });
    assert_eq!(doc.command_fonts("command.batch", &batch), [font("Test Mono", 600, false)]);
    let replace = json!({ "from": { "fontFamily": "Test Sans" }, "to": { "fontFamily": "Test Mono" } });
    assert_eq!(doc.command_fonts("text.replaceFont", &replace), [font("Test Mono", 400, false)]);
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="600" height="400"><text x="300" y="80" text-anchor="middle" font-size="40" font-family="'Test Mono', serif">AB</text></svg>"#;
    assert_eq!(doc.command_fonts("clipboard.importSvg", &json!({ "svg": svg })), [font("Test Mono", 400, false)]);
    for (command, params) in [
        ("text.fontList", json!({ "fontFamily": "Test Mono" })),
        ("text.add", json!({ "fontFamily": 7 })),
        ("text.add", Value::Null),
        ("clipboard.importSvg", json!({ "svg": "no drawing" })),
    ] {
        assert!(doc.command_fonts(command, &params).is_empty(), "{command} {params}");
    }

    // The menu offers what the host has before a text names it.
    VectorDocument::set_font_families(&[
        FontFamilyEntry { font_family: "Test Song".into(), local_name: Some("测试宋体".into()) },
        FontFamilyEntry { font_family: "Test Mono".into(), local_name: None },
    ]);
    let families = run(&mut doc, "text.fontList", json!({}))["families"].clone();
    let families = families.as_array().unwrap();
    assert!(families.contains(&json!("Test Song")) && families.contains(&json!("Test Mono")));
    let styles = run(&mut doc, "text.fontList", json!({ "fontFamily": "Test Mono" }));
    assert_eq!(styles["styles"], json!(["Regular", "Bold", "Italic", "Bold Italic"]));
    let fonts = |doc: &mut VectorDocument| run(doc, "text.fonts", json!({}));
    assert!(fonts(&mut doc).as_array().unwrap().iter().all(|font| font["missing"] == true), "not lent yet");

    // An SVG whose text is centred by its width; another drawing, whose text names none of them.
    let label = VectorDocument::open("Label.svg", svg.as_bytes()).unwrap();
    let centre = |(x, width): (f64, f64)| x + width / 2.0;
    let before_label = frame(&label);
    assert!((centre(before_label) - 300.0).abs() < 1.0, "{before_label:?}");
    let mut other = VectorDocument::create("Other.kvector", 600, 400).unwrap();
    run(&mut other, "text.add", json!({ "x": 40, "y": 80, "text": "Report 中文 \u{0E01}", "fontSize": 40 }));
    let (before, others) = (drawn(&doc), drawn(&other));

    // One face of a collection, found by its Chinese name.
    let song = collection(&[TestFont::new("Test Hei"), TestFont::new("Test Song").named("测试宋体").chars("中文标题\u{0E01}")]);
    let sans = TestFont::new("Test Sans").style("Bold Italic", 700, true).build();
    let mono = TestFont::new("Test Mono").chars("AB").build();
    let lend = || {
        let file = |bytes: &Vec<u8>, indices| FontFile { bytes: bytes.clone(), indices };
        vec![file(&song, vec![1]), file(&sans, vec![]), file(&mono, vec![])]
    };
    assert_eq!(VectorDocument::add_fonts(lend()), 3);
    assert_eq!(VectorDocument::add_fonts(lend()), 0, "lent again");
    assert!(drawn(&doc) != before, "the open drawing is set in them");
    assert!(fonts(&mut doc).as_array().unwrap().iter().all(|font| font["missing"] == false && font["status"] == "exact"));
    assert!(!run(&mut doc, "text.fontList", json!({}))["families"].as_array().unwrap().contains(&json!("Test Hei")), "the face not lent");
    let lent = frame(&label);
    assert!((lent.1 - before_label.1).abs() > 1.0, "measured in the lent font: {before_label:?} {lent:?}");
    assert!((centre(lent) - 300.0).abs() < 1.0, "and centred in it: {lent:?}");
    assert!(drawn(&other) == others, "a font lent for one drawing draws nothing in another");
}
