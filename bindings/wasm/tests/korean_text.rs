//! Korean text of a drawing draws with the fonts the editor gives the engine (its lazy fonts, in their
//! order: Droid Sans Fallback, then NanumGothic; regressions/issue-korean-text). A test binary of its
//! own: fonts are the process's.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::path::PathBuf;

use kition_kit::KitDocument;
use kition_vector_kit::VectorDocument;
use serde_json::{Value, json};

fn give(file: &str) {
    let dir = std::env::var_os("KITION_FONTS_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../kition-fonts")));
    let font = std::fs::read(dir.join("fonts").join(file)).expect("needs the kition-fonts checkout");
    assert!(kition_vector_kit::add_font(&font) > 0, "{file}");
}

/// A drawing that says `text`.
fn drawing(text: &str) -> VectorDocument {
    let mut doc = VectorDocument::create("Korean.kvector", 400, 200).unwrap();
    doc.execute("text.add", json!({ "x": 40, "y": 120, "text": text, "fontSize": 72, "fontFamily": "Inter" })).unwrap();
    doc.execute("edit.deselectAll", json!({})).unwrap();
    doc
}

fn drawn(doc: &VectorDocument) -> Vec<u8> {
    doc.render(0.0, 0.0, 1.0, 600, 400).unwrap()
}

/// How many of the drawing's characters no face has.
fn missing(doc: &mut VectorDocument) -> i64 {
    let fonts = doc.execute("text.fonts", json!({})).unwrap();
    fonts.as_array().unwrap().iter().filter_map(|row| row["noGlyph"].as_i64()).sum()
}

#[test]
fn korean_text_draws_in_the_korean_face_and_chinese_text_stays_in_the_chinese_one() {
    give("droid-sans-fallback/DroidSansFallbackFull.ttf");
    // Ideographs, a kana and the one syllable the Chinese face has.
    let mut chinese = drawing("\u{4E2D}\u{6587}\u{3042}\u{AC00}");
    let in_droid = drawn(&chinese);
    assert_eq!(missing(&mut chinese), 0);
    assert!(!kition_vector_kit::wants_fonts(), "the Chinese face has them");

    let (mut an, mut nyeong) = (drawing("\u{C548}"), drawing("\u{B155}"));
    let boxes = (drawn(&an), drawn(&nyeong));
    assert!(boxes.0 == boxes.1, "the control: one missing-glyph box for both");
    assert_eq!(missing(&mut an), 1);
    assert!(kition_vector_kit::wants_fonts(), "Korean without a Korean face wants fonts");

    give("nanum-gothic/NanumGothic-Regular.ttf");
    for doc in [&mut an, &mut nyeong, &mut chinese] {
        doc.refresh_type();
        assert_eq!(missing(doc), 0);
    }
    let glyphs = (drawn(&an), drawn(&nyeong));
    assert!(glyphs.0 != glyphs.1 && glyphs.0 != boxes.0 && glyphs.1 != boxes.1, "each syllable is its own glyph");
    assert!(drawn(&chinese) == in_droid, "what the Chinese face draws stays in it");
    // Every syllable a person can type.
    let mut all = drawing(&(0xAC00..=0xD7A3).step_by(97).filter_map(char::from_u32).collect::<String>());
    assert_eq!(missing(&mut all), 0);
    assert!(!kition_vector_kit::wants_fonts());
}

/// The editor's list of lazy fonts, which the build copies into the package.
#[test]
fn the_editor_serves_the_korean_face_after_the_chinese_one() {
    let list = include_str!("../../../web/src/lazyFonts.ts");
    let (droid, nanum) = (list.find("'droid-sans-fallback/DroidSansFallbackFull.ttf'"), list.find("'nanum-gothic/NanumGothic-Regular.ttf'"));
    assert!(droid.is_some() && nanum > droid, "{list}");
    let script = include_str!("../../../web/scripts/build-engine.sh");
    let served: Value = script.lines().find_map(|line| line.strip_prefix("served=")).unwrap().trim_matches('"').split(' ').collect();
    assert!(served.as_array().unwrap().contains(&json!("nanum-gothic")), "{served}");
}
