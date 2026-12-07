//! File → Properties (`file.properties`): editing the metadata as one undo step, the facts it
//! reports, the native round trip, and the PDF, PNG and SVG metadata it writes.

use kition_vector_doc::{CopyrightStatus, DocMetadata};
use serde_json::{Value, json};

use super::*;

fn session() -> Session {
    let mut s = Session::new();
    s.execute("file.new", &json!({"width": 100, "height": 80, "title": "Poster"})).unwrap();
    s
}

fn info() -> Value {
    json!({
        "author": "Ada Lovelace",
        "authorTitle": "Designer",
        "description": "A poster\nfor the fair",
        "keywords": "fair, Poster; print, poster",
        "rating": 4,
        "copyrightStatus": "copyrighted",
        "copyrightNotice": "(c) 2026 Ada",
        "copyrightUrl": "https://example.com/rights",
    })
}

/// `file.properties` setting `metadata`.
fn set(metadata: Value) -> Value {
    json!({ "set": metadata })
}

/// The value of the fact labelled `label` in a `file.properties` answer.
fn fact<'a>(r: &'a Value, label: &str) -> Option<&'a str> {
    r["facts"].as_array()?.iter().find(|f| f["label"] == label)?["value"].as_str()
}

fn b64(v: &Value) -> Vec<u8> {
    kition_vector_format::base64_decode(v["dataBase64"].as_str().unwrap()).unwrap()
}

#[test]
fn file_info_is_one_undo_step_and_reports_everything() {
    let mut s = session();
    let r = s.execute("file.properties", &set(info())).unwrap();
    let m = &r["metadata"];
    assert_eq!(m["keywords"], "fair, Poster, print", "keywords split, trimmed, each once ignoring case");
    assert_eq!((m["rating"].as_str(), m["copyrightStatus"].as_str()), (Some("4"), Some("copyrighted")));
    assert_eq!(m["description"], "A poster\nfor the fair");
    assert!(fact(&r, "Created").is_some_and(|c| c.ends_with('Z')), "a new document has its creation date: {r}");
    assert!(fact(&r, "Modified").is_none(), "never saved");
    assert_eq!(m["title"], "Poster");
    let st = s.doc().unwrap();
    assert_eq!(st.history.undo.len(), 1);
    assert_eq!(st.doc.metadata.author, "Ada Lovelace");
    // The metadata fed back changes nothing.
    let again = s.execute("file.properties", &set(r["metadata"].clone())).unwrap();
    assert_eq!(again, r);
    assert_eq!(s.doc().unwrap().history.undo.len(), 1);
    s.execute("edit.undo", &json!({})).unwrap();
    let m = &s.doc().unwrap().doc.metadata;
    assert_eq!((m.author.as_str(), m.keywords.len()), ("", 0));
    // Clearing a field with null.
    s.execute("edit.redo", &json!({})).unwrap();
    s.execute("file.properties", &set(json!({"author": null, "keywords": []}))).unwrap();
    let m = &s.doc().unwrap().doc.metadata;
    assert_eq!((m.author.as_str(), m.keywords.len(), m.rating), ("", 0, 4));
}

#[test]
fn junk_is_rejected() {
    let mut s = session();
    for bad in [
        json!({"rating": 9}),
        json!({"rating": -1}),
        json!({"rating": "five"}),
        json!({"keywords": 5}),
        json!({"keywords": ["ok", 3]}),
        json!({"copyrightStatus": "maybe"}),
        json!({"copyrightUrl": "not a url"}),
        json!({"author": "two\nlines"}),
        json!({"description": "bell\u{7}"}),
        json!({"title": "  "}),
        json!({"author": 3}),
        json!({"favouriteColour": "blue"}),
        json!([1, 2]),
        json!({"keywords": "x".repeat(300)}),
    ] {
        assert!(s.execute("file.properties", &set(bad.clone())).is_err(), "{bad}");
    }
    assert_eq!(s.doc().unwrap().history.undo.len(), 0);
    assert_eq!(s.doc().unwrap().doc.metadata, DocMetadata { created: s.doc().unwrap().doc.metadata.created, ..Default::default() });
}

#[test]
fn file_info_round_trips_and_old_files_load() {
    let mut s = session();
    s.execute("file.properties", &set(info())).unwrap();
    let d = &s.doc().unwrap().doc;
    let back = kdm_model::file::load(&kdm_model::file::save(d)).unwrap();
    assert_eq!(back.metadata, d.metadata);
    assert_eq!(back.metadata.copyright_status, CopyrightStatus::Copyrighted);
    // Default File Info is written as the defaults: the settings groups are written whole even
    // when they hold their defaults (kdm-model `write::settings`), so it is no other value.
    let mut old = kition_vector_doc::Document::new(10.0, 10.0);
    old.metadata = DocMetadata::default();
    let bytes = kdm_model::file::save(&old);
    let content: Value = serde_json::from_str(&kdm_model::file::content_text(&bytes)).unwrap();
    let written: DocMetadata = serde_json::from_value(content["objects"]["drawing"]["settings"]["metadata"].clone()).unwrap();
    assert_eq!(written, DocMetadata::default(), "default File Info is written as the defaults");
    assert_eq!(kdm_model::file::load(&bytes).unwrap().metadata, DocMetadata::default());
    // A document saved before File Info existed has none, and reads as the defaults.
    let older = kdm_model::file::forge(&old, |_| vec![("metadata".into(), Value::Null)]).unwrap();
    assert!(!kdm_model::file::content_text(&older).contains("\"metadata\""), "the file has no File Info");
    assert_eq!(kdm_model::file::load(&older).unwrap().metadata, DocMetadata::default());
}

#[test]
fn saving_to_a_file_stamps_the_modified_date() {
    let mut s = session();
    let created = s.doc().unwrap().doc.metadata.created;
    let path = std::env::temp_dir().join(format!("vc-fileinfo-{}.kvector", std::process::id()));
    s.execute("file.save", &json!({"path": path.to_string_lossy()})).unwrap();
    let st = s.doc().unwrap();
    assert!(st.doc.metadata.modified.is_some() && st.doc.metadata.created == created);
    assert!(!st.is_dirty(), "the stamped document is the saved one");
    let back = kdm_model::file::load(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(back.metadata.modified, st.doc.metadata.modified);
    let _ = std::fs::remove_file(&path);
    assert!(fact(&s.execute("file.properties", &json!({})).unwrap(), "Modified").is_some());
}

#[test]
fn pdf_info_carries_author_subject_and_keywords() {
    let mut s = session();
    s.execute("file.properties", &set(info())).unwrap();
    let pdf = crate::export_pdf(&s.doc().unwrap().doc, &kition_vector_pdf::PdfOptions::uncompressed()).unwrap();
    let text = String::from_utf8_lossy(&pdf);
    // (The description has a line break, so it is written as UTF-16.)
    for want in ["/Author(Ada Lovelace)", "/Keywords(fair, Poster, print)", "/Title(Poster)", "/Subject<FEFF0041"] {
        assert!(text.contains(want), "PDF Info has {want}");
    }
    // XMP too.
    assert!(text.contains("<dc:creator>") && text.contains("Ada Lovelace"));
}

#[test]
fn png_exports_carry_text_chunks() {
    let mut s = session();
    s.execute("file.properties", &set(info())).unwrap();
    let png = b64(&s.execute("file.export", &json!({"format": "png"})).unwrap());
    let text = crate::cmd::fileio::pngtext::text(&png);
    let get = |k: &str| text.iter().find(|(key, _)| key == k).map(|(_, v)| v.as_str());
    assert_eq!(get("Title"), Some("Poster"));
    assert_eq!(get("Author"), Some("Ada Lovelace"));
    assert_eq!(get("Keywords"), Some("fair, Poster, print"));
    assert_eq!(get("Copyright"), Some("(c) 2026 Ada"));
    assert!(get("Creation Time").is_some_and(|t| t.ends_with('Z')));
    assert!(image::load_from_memory(&png).is_ok(), "still a valid PNG");
}

#[test]
fn svg_metadata_carries_file_info_as_dublin_core() {
    let mut s = session();
    s.execute("file.properties", &set(info())).unwrap();
    let svg = String::from_utf8(b64(&s.execute("file.export", &json!({"format": "svg", "metadata": true})).unwrap())).unwrap();
    for want in [
        "<dc:title>Poster</dc:title>",
        "<dc:creator>Ada Lovelace</dc:creator>",
        "<dc:subject>fair</dc:subject>",
        "<dc:subject>print</dc:subject>",
        "<dc:rights>(c) 2026 Ada</dc:rights>",
        "<dc:rights>https://example.com/rights</dc:rights>",
        "<desc>A poster\nfor the fair</desc>",
    ] {
        assert!(svg.contains(want), "SVG has {want}");
    }
    // Without the option: no <metadata>, but the title and description stay.
    let plain = String::from_utf8(b64(&s.execute("file.export", &json!({"format": "svg"})).unwrap())).unwrap();
    assert!(!plain.contains("<metadata>") && plain.contains("<desc>"));
}

/// Read with no `set`: the document's facts by label and its metadata, every value as text; nothing
/// changes.
#[test]
fn properties_read_facts_and_metadata_as_text() {
    let mut s = session();
    s.execute("shape.rectangle", &json!({"x": 10, "y": 10, "width": 20, "height": 20})).unwrap();
    let steps = s.doc().unwrap().history.undo.len();
    let r = s.execute("file.properties", &json!({})).unwrap();
    for label in ["Artboards", "Artboard size", "Objects", "Color mode", "Units", "Created"] {
        assert!(fact(&r, label).is_some(), "{label}: {r}");
    }
    assert_eq!(fact(&r, "Artboards"), Some("1"));
    assert_eq!(fact(&r, "Color mode"), Some("RGB"));
    let m = r["metadata"].as_object().unwrap();
    for key in ["title", "author", "authorTitle", "description", "keywords", "rating", "copyrightStatus", "copyrightNotice", "copyrightUrl"] {
        assert!(m.get(key).is_some_and(Value::is_string), "{key}: {r}");
    }
    assert_eq!((m["title"].as_str(), m["rating"].as_str(), m["keywords"].as_str()), (Some("Poster"), Some("0"), Some("")));
    assert_eq!(s.doc().unwrap().history.undo.len(), steps, "reading changes nothing");
}

/// `rating` as a string or a number; each set one undo step labelled Properties, undone whole.
#[test]
fn properties_set_and_undo_round_trip() {
    let mut s = session();
    let r = s.execute("file.properties", &set(json!({"rating": "3", "author": "Ann"}))).unwrap();
    assert_eq!((r["metadata"]["rating"].as_str(), r["metadata"]["author"].as_str()), (Some("3"), Some("Ann")));
    let r = s.execute("file.properties", &set(json!({"rating": 5}))).unwrap();
    assert_eq!(r["metadata"]["rating"], "5");
    let st = s.doc().unwrap();
    assert_eq!(st.history.undo.len(), 2);
    assert_eq!(st.history.undo[1].label, "Properties");
    s.execute("edit.undo", &json!({})).unwrap();
    let r = s.execute("file.properties", &json!({})).unwrap();
    assert_eq!((r["metadata"]["rating"].as_str(), r["metadata"]["author"].as_str()), (Some("3"), Some("Ann")));
    s.execute("edit.undo", &json!({})).unwrap();
    let m = &s.doc().unwrap().doc.metadata;
    assert_eq!((m.rating, m.author.as_str()), (0, ""));
}

/// A `set` that is not an object, or names metadata that doesn't exist, is refused and changes nothing.
#[test]
fn properties_refuse_a_bad_set() {
    let mut s = session();
    for bad in [json!({"set": "title"}), json!({"set": [1]}), json!({"set": {"created": "2026-01-01T00:00:00Z"}}), json!({"set": {"colour": "red"}})]
    {
        assert!(s.execute("file.properties", &bad).is_err(), "{bad}");
    }
    assert!(s.doc().unwrap().history.undo.is_empty());
}
