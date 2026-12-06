//! Native files: the shared container, `file.save {preview}` (no preview), atomic writes, unused
//! images left out, keys from newer releases and colour profiles kept.

use std::path::PathBuf;
use std::sync::Arc;

use kition_vector_format::sniff;
use serde_json::{Value, json};

use super::*;

fn session() -> Session {
    let mut s = Session::new();
    s.execute("file.new", &json!({"width": 400, "height": 200})).unwrap();
    s.execute("shape.rectangle", &json!({"x": 10, "y": 10, "width": 100, "height": 50})).unwrap();
    s
}

fn tmp_dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("vc-native-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn bytes_of(r: &Value) -> Vec<u8> {
    kition_vector_format::base64_decode(r["dataBase64"].as_str().expect("dataBase64")).unwrap()
}

/// The file `file.save` (no path) gives back with `p`.
fn saved(s: &mut Session, p: Value) -> Vec<u8> {
    bytes_of(&s.execute("file.save", &p).unwrap())
}

fn open(s: &mut Session, name: &str, bytes: &[u8]) -> Value {
    s.execute("file.open", &json!({"name": name, "dataBase64": kition_vector_format::base64_encode(bytes)})).unwrap()
}

/// The parts of a native file.
fn parts(bytes: &[u8]) -> kition_vector_format::Container {
    kition_vector_format::read(bytes).unwrap()
}

/// How many assets a native file the engine wrote carries (it is a package: no host keeps them).
fn assets(bytes: &[u8]) -> usize {
    kition_vector_format::packed_assets(&parts(bytes).extra).len()
}

#[test]
fn saves_open_by_their_content() {
    let mut s = session();
    let file = saved(&mut s, json!({}));
    assert!(sniff(&file));
    // Recognised by its content, whatever the name says.
    for name in ["a.kvector", "a.svgz", "a.bin"] {
        let r = open(&mut s, name, &file);
        assert_eq!(r["format"], "kvector", "{name}");
        assert_eq!(s.doc().unwrap().doc.node_count(), 2);
    }
}

#[test]
fn saves_write_the_shared_container() {
    let mut s = session();
    let bytes = saved(&mut s, json!({}));
    let file = parts(&bytes);
    assert_eq!((file.meta.format.as_str(), file.meta.format_version, file.meta.kit.as_str()), ("kition.vector", 1, "kit.vector"));
    assert!(String::from_utf8_lossy(&file.content).starts_with(&format!("{{\"kdm\":1,\"kit\":\"kit.vector\",\"docId\":\"{}\"", file.meta.doc_id)));
    open(&mut s, "again.kvector", &bytes);
    assert_eq!(s.doc().unwrap().doc.node_count(), 2);
    // A file whose meta.json names another format is refused.
    let other = kition_vector_format::Format { name: "kition.other", ..kition_vector_format::VECTOR }.write(&file).unwrap();
    let r = s.execute("file.open", &json!({"name": "other.kvector", "dataBase64": kition_vector_format::base64_encode(&other)}));
    assert!(r.is_err(), "another format");
    let formats = s.execute("file.formats", &json!({})).unwrap();
    let native = formats["formats"].as_array().unwrap().iter().find(|f| f["id"] == "kvector").unwrap();
    assert!(native["options"].get("version").is_none(), "no version to choose");
    assert!(native["options"].get("preview").is_none(), "a file embeds no preview (a PNG is an export)");
}

#[test]
fn a_native_save_embeds_no_preview() {
    let mut s = session();
    // An old option is not one any more: the file is the drawing only.
    let file = parts(&saved(&mut s, json!({"preview": true})));
    assert!(file.extra.is_empty(), "{:?}", file.extra.iter().map(|(name, _)| name).collect::<Vec<_>>());
    // A PNG of the drawing is an export.
    let png = s.execute("file.export", &json!({"format": "png"})).unwrap();
    let png = kition_vector_format::base64_decode(png["dataBase64"].as_str().expect("dataBase64")).unwrap();
    assert!(png.starts_with(b"\x89PNG"));
}

#[test]
fn saving_writes_through_a_temporary_file() {
    let d = tmp_dir("atomic");
    let path = d.join("doc.kvector");
    std::fs::write(&path, b"an older version of the file").unwrap();
    let mut s = session();
    s.execute("file.save", &json!({"path": path.to_string_lossy()})).unwrap();
    assert!(sniff(&std::fs::read(&path).unwrap()));
    let names: Vec<String> = std::fs::read_dir(&d).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().to_string()).collect();
    assert_eq!(names, ["doc.kvector"], "no temporary file left behind");
    assert!(!s.doc().unwrap().is_dirty());
    // A save that can't be written fails, and the document stays modified.
    s.execute("shape.rectangle", &json!({"x": 0, "y": 0, "width": 5, "height": 5})).unwrap();
    let missing = d.join("missing").join("doc.kvector");
    assert!(s.execute("file.save", &json!({"path": missing.to_string_lossy()})).is_err());
    assert!(s.doc().unwrap().is_dirty());
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn unused_images_are_left_out_of_saves() {
    let mut s = session();
    let mut png = vec![];
    image::RgbaImage::from_pixel(4, 4, image::Rgba([1, 2, 3, 255])).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
    let r = s.execute("file.place", &json!({"name": "a.png", "dataBase64": kition_vector_format::base64_encode(&png)})).unwrap();
    let id = r["ids"][0].as_u64().unwrap();
    assert_eq!(assets(&saved(&mut s, json!({}))), 1);
    s.execute("edit.delete", &json!({"ids": [id]})).unwrap();
    assert_eq!(s.doc().unwrap().doc.images.len(), 1, "kept in memory (undo can bring the image back)");
    assert_eq!(assets(&saved(&mut s, json!({}))), 0);
    s.execute("edit.undo", &json!({})).unwrap();
    let bytes = saved(&mut s, json!({}));
    open(&mut s, "back.kvector", &bytes);
    assert_eq!(s.doc().unwrap().doc.images.len(), 1);
}

#[test]
fn newer_keys_survive_open_and_save() {
    let mut s = session();
    Arc::make_mut(&mut s.doc_mut().unwrap().doc).extra.insert("fromTheFuture".into(), json!({"x": 1}));
    Arc::make_mut(&mut s.doc_mut().unwrap().doc).color_profiles.rgb = Some("sRGB IEC61966-2.1".into());
    let bytes = saved(&mut s, json!({}));
    open(&mut s, "newer.kvector", &bytes);
    let d = &s.doc().unwrap().doc;
    assert_eq!(d.extra["fromTheFuture"], json!({"x": 1}));
    assert_eq!(cmd::colormgmt::doc_profiles(d).0.as_deref(), Some("sRGB IEC61966-2.1"));
    let again = saved(&mut s, json!({}));
    open(&mut s, "again.kvector", &again);
    assert_eq!(s.doc().unwrap().doc.extra["fromTheFuture"], json!({"x": 1}));
}
