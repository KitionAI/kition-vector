//! SVG Options through the engine: every option changes the output, artboards write one file
//! each, junk is rejected, and Save writes SVG with remembered options.

use serde_json::{Value, json};

use super::*;

fn session(artboards: usize) -> Session {
    let mut s = Session::new();
    s.execute("file.new", &json!({"width": 200, "height": 100, "artboards": artboards})).unwrap();
    s.execute("shape.rectangle", &json!({"x": 10.123456, "y": 10, "width": 50, "height": 40})).unwrap();
    s
}

/// `file.export {format: svg}` with the SVG options `p`, as text. A `range` names the artboards as
/// `pages`; with none named, the first artboard (`useArtboards: true` alone: every artboard;
/// `useArtboards: false`: the bounds of the art).
pub(super) fn svg(s: &mut Session, p: Value) -> String {
    let p = svg_params(p, "svg");
    svg_text(&s.execute("file.export", &p).unwrap_or_else(|e| panic!("{p}: {e}")))
}

/// `p` as `file.export {format}` takes it (see [`svg`]).
pub(super) fn svg_params(p: Value, format: &str) -> Value {
    let mut o = p.as_object().cloned().unwrap_or_default();
    if let Some(range) = o.remove("range") {
        o.insert("pages".into(), range);
    }
    if !o.contains_key("pages") {
        match o.get("useArtboards").and_then(Value::as_bool) {
            Some(false) => {}
            Some(true) => _ = o.insert("pages".into(), json!("all")),
            None => _ = o.insert("pages".into(), json!("1")),
        }
    }
    o.insert("format".into(), json!(format));
    Value::Object(o)
}

/// The SVG text of an export's answer (or of one of its `files`), whatever its encoding.
pub(super) fn svg_text(v: &Value) -> String {
    let bytes = kition_vector_format::base64_decode(v["dataBase64"].as_str().expect("dataBase64")).unwrap();
    kition_vector_svg::text_of(&bytes).unwrap().into_owned()
}

fn tmp_dir(tag: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("vc-svgopts-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// A session whose document holds one embedded 2×2 PNG.
pub(super) fn image_session() -> Session {
    let mut png = Vec::new();
    image::RgbaImage::from_pixel(2, 2, image::Rgba([10, 200, 30, 255]))
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();
    let mut s = Session::new();
    s.execute("file.open", &json!({"name": "dot.png", "dataBase64": kition_vector_format::base64_encode(&png)})).unwrap();
    s
}

#[test]
fn every_option_changes_the_output() {
    let mut s = session(1);
    let plain = svg(&mut s, json!({}));
    assert!(plain.contains("fill=\"#") && plain.contains(" width=\"200\"") && plain.contains("id=\"Layer_1\""), "{plain}");
    let changed = |s: &mut Session, p: Value, check: &dyn Fn(&str) -> bool| {
        let out = svg(s, p.clone());
        assert_ne!(out, plain, "{p} changed nothing");
        assert!(check(&out), "{p}:\n{out}");
    };
    changed(&mut s, json!({"styling": "style"}), &|o| o.contains("style=\"fill:#"));
    changed(&mut s, json!({"styling": "entities"}), &|o| o.contains("<!ENTITY st1 ") && o.contains("style=\"&st1;\""));
    changed(&mut s, json!({"styling": "css"}), &|o| o.contains("<style>") && o.contains("class=\"cls-1\""));
    changed(&mut s, json!({"objectIds": "minimal"}), &|o| !o.contains(" id=\""));
    changed(&mut s, json!({"objectIds": "unique"}), &|o| o.contains(" id=\"u") && o.contains("-Layer_1\""));
    changed(&mut s, json!({"decimals": 1}), &|o| o.contains("x=\"10.1\"") && !o.contains("10.123"));
    changed(&mut s, json!({"decimals": 6}), &|o| o.contains("10.123456"));
    changed(&mut s, json!({"minify": true}), &|o| !o.trim_end().contains('\n') && !o.contains("<?xml"));
    changed(&mut s, json!({"responsive": true}), &|o| !o.contains(" width=\"200\"") && o.contains("viewBox=\"0 0 200 100\""));
    changed(&mut s, json!({"useArtboards": false}), &|o| !o.contains("viewBox=\"0 0 200 100\""));
    changed(&mut s, json!({"metadata": true}), &|o| o.contains("<metadata>") && o.contains("<dc:format>image/svg+xml</dc:format>"));
    changed(&mut s, json!({"preserveEditing": true}), &|o| o.contains(kition_vector_svg::EDITING_NS));
    s.execute("text.add", &json!({"x": 20, "y": 80, "text": "Hi"})).unwrap();
    let with_text = svg(&mut s, json!({}));
    assert!(with_text.contains("<text"));
    assert!(!svg(&mut s, json!({"outlineText": true})).contains("<text"), "Fonts → outlines");
    // The SVG options are flat: a nested `svg` object is refused.
    assert!(svg(&mut s, json!({"styling": "css"})).contains("<style>"));
    assert!(s.execute("file.export", &json!({"format": "svg", "svg": {"styling": "css"}})).is_err());

    let mut s = image_session();
    assert!(svg(&mut s, json!({})).contains("href=\"data:image/png;base64,"));
    let r = s.execute("file.export", &json!({"format": "svg", "images": "link"})).unwrap();
    let name = r["linked"][0]["name"].as_str().unwrap().to_string();
    assert!(name.ends_with(".png") && svg_text(&r).contains(&format!("href=\"{name}\"")), "{r}");
}

#[test]
fn junk_options_are_rejected() {
    let mut s = session(1);
    for p in [
        json!({"styling": "fancy"}),
        json!({"objectIds": true}),
        json!({"decimals": 0}),
        json!({"decimals": 8}),
        json!({"svg": {"bogus": 1}}),
        json!({"svg": "css"}),
        json!({"images": "inline"}),
        json!({"useArtboards": "yes"}),
    ] {
        let mut q = p.clone();
        q["format"] = json!("svg");
        assert!(s.execute("file.export", &q).is_err(), "{p} was accepted");
    }
    // The PNG encoder ignores the SVG options; file.export refuses an option of another format.
    assert!(super::encode(&s.doc().unwrap().doc, "png", &json!({"styling": "fancy"})).is_ok());
    assert!(s.execute("file.export", &json!({"format": "png", "styling": "fancy"})).is_err());
}

#[test]
fn several_artboards_write_one_file_each() {
    let mut s = session(3);
    s.execute("artboard.setProps", &json!({"id": "artboard:1", "name": "Cover"})).unwrap();
    let dir = tmp_dir("boards");
    let path = dir.join("art.svg").to_string_lossy().to_string();
    let r = s.execute("file.export", &json!({"format": "svg", "path": path, "pages": "all"})).unwrap();
    let files: Vec<&str> = r["files"].as_array().unwrap().iter().map(|f| f.as_str().unwrap()).collect();
    let names: Vec<&str> = files.iter().map(|f| f.rsplit(['/', '\\']).next().unwrap()).collect();
    assert_eq!(names, ["art-Cover.svg", "art-Artboard-2.svg", "art-Artboard-3.svg"]);
    for f in &files {
        assert!(std::fs::read_to_string(f).unwrap().contains("viewBox=\"0 0 200 100\""), "{f}");
    }
    let r = s.execute("file.export", &json!({"format": "svg", "pages": "2-3"})).unwrap();
    assert_eq!(r["files"].as_array().unwrap().len(), 2, "{r}");
    let r = s.execute("file.export", &json!({"format": "svg", "pages": "all"})).unwrap();
    assert_eq!(r["files"].as_array().unwrap().len(), 3);
    assert!(svg_text(&r["files"][2]).starts_with("<?xml"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn linked_images_are_written_next_to_the_svg() {
    let mut s = image_session();
    let dir = tmp_dir("linked");
    let path = dir.join("pic.svg").to_string_lossy().to_string();
    let r = s.execute("file.export", &json!({"format": "svg", "path": path, "images": "link"})).unwrap();
    let linked = r["linked"][0].as_str().unwrap();
    assert!(image::load_from_memory(&std::fs::read(linked).unwrap()).is_ok(), "{linked}");
    let text = std::fs::read_to_string(&path).unwrap();
    let name = std::path::Path::new(linked).file_name().unwrap().to_string_lossy().to_string();
    assert!(text.contains(&format!("href=\"{name}\"")), "{text}");
    // The selected objects alone link their images too, handed back with the file.
    let ids: Vec<u64> = s.doc().unwrap().doc.layers[0].children().unwrap().iter().map(|n| n.id.0).collect();
    let r = s.execute("file.export", &json!({"format": "svg", "ids": ids, "useArtboards": false, "images": "link"})).unwrap();
    assert_eq!(r["linked"].as_array().map(Vec::len), Some(1), "{r}");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn preserve_editing_reopens_the_native_document() {
    let mut s = session(2);
    s.execute("artboard.setProps", &json!({"id": "artboard:2", "name": "Back"})).unwrap();
    let text = svg(&mut s, json!({"preserveEditing": true}));
    let r = s.execute("file.open", &json!({"name": "both.svg", "dataBase64": kition_vector_format::base64_encode(text.as_bytes())})).unwrap();
    assert_eq!(r["format"], "svg");
    let doc = &s.doc().unwrap().doc;
    assert_eq!(doc.artboards.len(), 2, "both artboards came back");
    assert_eq!(doc.artboards[1].name, "Back");
    assert_eq!(doc.title, "both.svg");
    // Without it the SVG is imported (one artboard).
    let text = svg(&mut s, json!({}));
    s.execute("file.open", &json!({"name": "plain.svg", "dataBase64": kition_vector_format::base64_encode(text.as_bytes())})).unwrap();
    assert_eq!(s.doc().unwrap().doc.artboards.len(), 1);
}

#[test]
fn save_writes_svg_and_remembers_its_options() {
    let mut s = session(1);
    let dir = tmp_dir("save");
    let path = dir.join("doc.svg").to_string_lossy().to_string();
    let r = s.execute("file.save", &json!({"path": path, "svg": {"styling": "css", "decimals": 2}})).unwrap();
    assert_eq!(r["path"], json!(path));
    assert!(std::fs::read_to_string(&path).unwrap().contains("<style>"));
    let st = s.doc().unwrap();
    assert_eq!(st.path.as_deref(), Some(path.as_str()));
    assert!(!st.is_dirty());
    s.execute("shape.ellipse", &json!({"x": 100, "y": 10, "width": 30, "height": 30})).unwrap();
    s.execute("file.save", &json!({})).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    // The live rectangle and ellipse are written as `<rect>` and `<circle>`.
    assert!(text.contains("<style>") && text.matches("<rect").count() + text.matches("<circle").count() == 2, "Save reuses the options: {text}");
    assert!(s.execute("file.save", &json!({"path": dir.join("x.png").to_string_lossy()})).is_err(), "PNG is an export");
    // A native save switches back.
    let native = dir.join("doc.kvector").to_string_lossy().to_string();
    s.execute("file.save", &json!({"path": native})).unwrap();
    assert!(kition_vector_format::sniff(&std::fs::read(&native).unwrap()));
    assert!(s.doc().unwrap().save_options.is_empty(), "a native save remembers no options");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn formats_list_the_svg_options_with_their_defaults() {
    let mut s = Session::new();
    let r = s.execute("file.formats", &json!({})).unwrap();
    let svg = r["formats"].as_array().unwrap().iter().find(|f| f["id"] == "svg").unwrap();
    let defaults = serde_json::to_value(kition_vector_svg::ExportOptions::default()).unwrap();
    for (k, v) in defaults.as_object().unwrap() {
        assert_eq!(&svg["options"][k]["default"], v, "{k}");
    }
    for k in ["useArtboards", "range", "svg"] {
        assert!(svg["options"].get(k).is_some(), "{k}");
    }
}

#[test]
fn fewer_tspans_reaches_the_writer() {
    let mut s = Session::new();
    let src = r##"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="100"><text x="10" y="40" font-size="12">plain <tspan fill="#ff0000">red</tspan> plain</text></svg>"##;
    s.execute("file.open", &json!({"name": "two-runs.svg", "dataBase64": kition_vector_format::base64_encode(src.as_bytes())})).unwrap();
    let placed = |svg: &str| svg.matches("<tspan x=").count();
    assert_eq!(placed(&svg(&mut s, json!({}))), 3, "a tspan per style run");
    assert_eq!(placed(&svg(&mut s, json!({"fewerTspans": true}))), 1, "a tspan per line");
}

/// Gunzip SVGZ bytes.
fn gunzip(bytes: &[u8]) -> String {
    assert!(kition_vector_svg::is_svgz(bytes), "gzip magic");
    kition_vector_svg::text_of(bytes).unwrap().into_owned()
}

#[test]
fn svgz_is_the_svg_export_gzipped() {
    let mut s = session(2);
    let opts = json!({"styling": "css", "range": "2"});
    let p = svg_params(opts.clone(), "svgz");
    let svgz = kition_vector_format::base64_decode(s.execute("file.export", &p).unwrap()["dataBase64"].as_str().unwrap()).unwrap();
    assert_eq!(gunzip(&svgz), svg(&mut s, opts));
    // file.export writes it too, and Save writes it by the extension.
    let dir = tmp_dir("svgz");
    let path = dir.join("art.svgz").to_string_lossy().to_string();
    s.execute("file.export", &json!({"format": "svgz", "path": path, "pages": "all"})).unwrap();
    assert!(gunzip(&std::fs::read(dir.join("art-Artboard-1.svgz")).unwrap()).contains("<svg"));
    let saved = dir.join("saved.svgz").to_string_lossy().to_string();
    s.execute("file.save", &json!({"path": saved, "svg": {}})).unwrap();
    assert!(gunzip(&std::fs::read(&saved).unwrap()).contains("<svg"));
    assert_eq!(s.doc().unwrap().path.as_deref(), Some(saved.as_str()));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn svgz_opens_and_pastes_like_svg() {
    let mut s = session(1);
    s.execute("shape.ellipse", &json!({"x": 100, "y": 20, "width": 40, "height": 30})).unwrap();
    let text = svg(&mut s, json!({}));
    let open = |s: &mut Session, name: &str, bytes: &[u8]| {
        s.execute("file.open", &json!({"name": name, "dataBase64": kition_vector_format::base64_encode(bytes)})).unwrap();
        let mut doc = (*s.doc().unwrap().doc).clone();
        doc.title.clear();
        kdm_model::file::save(&doc)
    };
    let plain = open(&mut s, "a.svg", text.as_bytes());
    // Detected by the magic bytes whatever the name says.
    assert_eq!(open(&mut s, "a.svg", &kition_vector_svg::compress(&text)), plain);
    assert_eq!(open(&mut s, "a.svgz", &kition_vector_svg::compress(&text)), plain);
    let r =
        s.execute("clipboard.importSvg", &json!({"dataBase64": kition_vector_format::base64_encode(&kition_vector_svg::compress(&text))})).unwrap();
    assert_eq!(r["count"], 2);
    assert!(s.execute("file.open", &json!({"name": "bad.svgz", "dataBase64": kition_vector_format::base64_encode(&[0x1f, 0x8b, 1, 2])})).is_err());
}
