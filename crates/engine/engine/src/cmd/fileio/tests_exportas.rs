//! Export As: `useArtboards` writes one file per artboard (all or a range) or, off, the bounds of
//! the visible art.

use serde_json::{Value, json};

use super::*;

fn session(width: f64, height: f64, artboards: usize) -> Session {
    let mut s = Session::new();
    s.execute("file.new", &json!({"width": width, "height": height, "artboards": artboards})).unwrap();
    s
}

fn b64(v: &Value) -> Vec<u8> {
    kition_vector_format::base64_decode(v["dataBase64"].as_str().expect("dataBase64")).unwrap()
}

fn rgba(bytes: &[u8]) -> image::RgbaImage {
    image::load_from_memory(bytes).unwrap().to_rgba8()
}

fn tmp_dir(tag: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("vc-exportas-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn use_artboards_writes_one_file_per_artboard_in_the_range() {
    let mut s = session(60.0, 40.0, 5);
    let dir = tmp_dir("range");
    let path = dir.join("Logo.png").to_string_lossy().to_string();
    let r = s.execute("file.export", &json!({"format": "png", "path": path, "useArtboards": true, "pages": "1-3,5"})).unwrap();
    let files: Vec<&str> = r["files"].as_array().unwrap().iter().map(|f| f.as_str().unwrap()).collect();
    let names: Vec<&str> = files.iter().map(|f| f.rsplit(['/', '\\']).next().unwrap()).collect();
    assert_eq!(names, ["Logo-Artboard-1.png", "Logo-Artboard-2.png", "Logo-Artboard-3.png", "Logo-Artboard-5.png"], "{r}");
    assert_eq!(r["path"], files[0]);
    for f in files {
        assert_eq!(rgba(&std::fs::read(f).unwrap()).dimensions(), (60, 40));
    }
    // Every artboard; without a path the files come back named after the document.
    let r = s.execute("file.export", &json!({"format": "jpg", "useArtboards": true, "pages": "all"})).unwrap();
    let files = r["files"].as_array().unwrap();
    assert_eq!(files.len(), 5);
    assert_eq!(files[0]["name"], "Untitled-1-Artboard-1.jpg");
    assert_eq!(&b64(&files[4])[..2], [0xFF, 0xD8]);
    // One artboard is one file, written where asked; a PDF holds the range as pages of one file.
    let r = s.execute("file.export", &json!({"format": "webp", "useArtboards": true, "pages": "4"})).unwrap();
    assert!(r.get("files").is_none() && !b64(&r).is_empty(), "{r}");
    let r = s.execute("file.export", &json!({"format": "pdf", "useArtboards": true, "pages": "2-4"})).unwrap();
    assert_eq!(kition_vector_pdf::import(&b64(&r)).unwrap().artboards.len(), 3);
    // Several artboards without Use Artboards: a raster file each too.
    let r = s.execute("file.export", &json!({"format": "png", "pages": "1-2"})).unwrap();
    assert_eq!(r["files"].as_array().map(Vec::len), Some(2), "{r}");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn per_artboard_names_keep_the_folder_and_extension() {
    let mut s = session(20.0, 20.0, 3);
    s.execute("artboard.setProps", &json!({"id": "artboard:1", "name": "Hero / Wide"})).unwrap();
    s.execute("artboard.setProps", &json!({"id": "artboard:2", "name": "hero---wide"})).unwrap();
    let doc = s.doc().unwrap().doc.clone();
    let enc = encode_all(&doc, "jpg", &json!({"useArtboards": true})).unwrap();
    let names: Vec<String> = enc.named(&doc, "C:\\out\\shot.jpeg").into_iter().map(|(n, _)| n).collect();
    assert_eq!(names, ["C:\\out\\shot-Hero---Wide.jpeg", "C:\\out\\shot-hero---wide-2.jpeg", "C:\\out\\shot-Artboard-3.jpeg"]);
}

#[test]
fn bad_artboard_choices_error() {
    let mut s = session(20.0, 20.0, 3);
    for p in [
        json!({"format": "png", "useArtboards": true, "pages": ""}),
        json!({"format": "png", "useArtboards": true, "pages": "4"}),
        json!({"format": "png", "useArtboards": true, "artboards": []}),
        json!({"format": "png", "useArtboards": "yes"}),
        json!({"format": "pdf", "useArtboards": "yes"}),
    ] {
        assert!(s.execute("file.export", &p).is_err(), "{p}");
    }
}

#[test]
fn without_artboards_the_export_covers_the_visible_art() {
    let mut s = session(200.0, 100.0, 1);
    s.execute("paint.setStroke", &json!({"none": true})).unwrap();
    s.execute("shape.rectangle", &json!({"x": 20, "y": 10, "width": 30, "height": 20})).unwrap();
    s.execute("shape.rectangle", &json!({"x": 90, "y": 40, "width": 40, "height": 35})).unwrap();
    let hidden = s.execute("shape.rectangle", &json!({"x": 150, "y": 0, "width": 40, "height": 99})).unwrap()["id"].as_u64().unwrap();
    s.execute("select.set", &json!({"ids": [hidden]})).unwrap();
    s.execute("object.hide", &json!({})).unwrap();
    // The union of the two visible rectangles: 20..130 × 10..75.
    let png = b64(&s.execute("file.export", &json!({"format": "png", "useArtboards": false})).unwrap());
    let img = rgba(&png);
    assert_eq!(img.dimensions(), (110, 65));
    assert_eq!(img.get_pixel(0, 0)[3], 255, "the art starts at the corner");
    assert_eq!(rgba(&b64(&s.execute("file.export", &json!({"format": "png", "useArtboards": false, "dpi": 192})).unwrap())).dimensions(), (220, 130));
    // A PDF takes the art's bounds too (SVG has its own `useArtboards` option).
    let pdf = kition_vector_pdf::import(&b64(&s.execute("file.export", &json!({"format": "pdf", "useArtboards": false})).unwrap())).unwrap();
    let page = pdf.artboards[0].rect;
    assert_eq!((page.width().round(), page.height().round()), (110.0, 65.0));
    let mut empty = session(50.0, 50.0, 1);
    let e = empty.execute("file.export", &json!({"format": "png", "useArtboards": false})).unwrap_err().to_string();
    assert!(e.contains("no visible art"), "{e}");
}

#[test]
fn formats_list_use_artboards() {
    let mut s = Session::new();
    let r = s.execute("file.formats", &json!({})).unwrap();
    let opts = |id: &str| r["formats"].as_array().unwrap().iter().find(|f| f["id"] == id).unwrap()["options"].clone();
    for id in ["svg", "pdf", "png", "jpg", "webp"] {
        assert!(opts(id).get("useArtboards").is_some(), "{id} lists useArtboards");
        assert!(opts(id).get("range").is_some(), "{id} lists range");
    }
    assert!(opts("kvector").get("useArtboards").is_none());
}

#[test]
fn export_bytes_answers_the_file_in_data_and_writes_none() {
    let mut s = session(60.0, 40.0, 2);
    s.execute("shape.rectangle", &json!({"x": 5, "y": 5, "width": 20, "height": 10})).unwrap();
    let before = std::sync::Arc::clone(&s.doc().unwrap().doc);
    let data = |v: &Value| kition_vector_format::base64_decode(v["dataBase64"].as_str().expect("dataBase64")).unwrap();
    let svg = s.execute("file.export", &json!({"format": "svg", "pages": "1"})).unwrap();
    assert_eq!(svg["format"], "svg");
    assert!(String::from_utf8(data(&svg)).unwrap().contains("<svg"), "{svg}");
    assert!(svg.get("data").is_none() && svg.get("path").is_none());
    let pdf = s.execute("file.export", &json!({"format": "pdf"})).unwrap();
    assert!(data(&pdf).starts_with(b"%PDF-"));
    let png = s
        .execute("file.export", &json!({"format": "png", "useArtboards": true, "pages": "all", "scale": 2, "background": {"rgb": "#FFFFFF"}}))
        .unwrap();
    assert!(data(&png).starts_with(b"\x89PNG"));
    let files = png["files"].as_array().expect("one file per artboard");
    assert_eq!(files.len(), 2);
    assert!(files.iter().all(|f| f["name"].is_string() && f.get("data").is_none()));
    assert_eq!(rgba(&kition_vector_format::base64_decode(files[1]["dataBase64"].as_str().unwrap()).unwrap()).dimensions(), (120, 80));
    let svgs = s.execute("file.export", &json!({"format": "svg", "useArtboards": true, "pages": "all"})).unwrap();
    assert_eq!(svgs["files"].as_array().map(Vec::len), Some(2), "one SVG per artboard");
    assert!(s.execute("file.export", &json!({"format": "nope"})).is_err());
    assert!(std::sync::Arc::ptr_eq(&before, &s.doc().unwrap().doc), "an export changes nothing");
}

#[test]
fn export_takes_the_svg_options_flat_only() {
    let mut s = session(40.0, 30.0, 1);
    s.execute("shape.rectangle", &json!({"x": 5, "y": 5, "width": 10, "height": 10})).unwrap();
    let e = s.execute("file.export", &json!({"format": "svg", "svg": {"decimals": 2}})).unwrap_err().to_string();
    assert!(e.contains("`svg`"), "{e}");
    let flat = s.execute("file.export", &json!({"format": "svg", "decimals": 2})).unwrap();
    assert!(String::from_utf8(b64(&flat)).unwrap().contains("<svg"));
}

#[test]
fn per_object_writes_a_file_per_object_cropped_to_it() {
    let mut s = session(100.0, 100.0, 1);
    s.execute("paint.setStroke", &json!({"none": true})).unwrap();
    let a = s.execute("shape.rectangle", &json!({"x": 10, "y": 10, "width": 20, "height": 10})).unwrap()["id"].as_u64().unwrap();
    let b = s.execute("shape.rectangle", &json!({"x": 50, "y": 50, "width": 30, "height": 40})).unwrap()["id"].as_u64().unwrap();
    s.edit("Name", |d, _| {
        if let Some(n) = d.node_mut(kition_vector_doc::NodeId(a)) {
            n.name = Some("Star".into());
        }
        Ok(())
    })
    .unwrap();
    let r = s.execute("file.export", &json!({"format": "png", "ids": [a, b], "perObject": true})).unwrap();
    let files = r["files"].as_array().unwrap();
    let names: Vec<&str> = files.iter().map(|f| f["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["Untitled-1-Star.png".to_string(), format!("Untitled-1-Object-{b}.png")], "{r}");
    assert_eq!(rgba(&b64(&files[0])).dimensions(), (20, 10));
    assert_eq!(rgba(&b64(&files[1])).dimensions(), (30, 40));
    assert_eq!(b64(&r), b64(&files[0]), "the first file is the answer's own");
    // Written to a path: a file each beside it.
    let dir = tmp_dir("perobject");
    let path = dir.join("icon.svg").to_string_lossy().to_string();
    let r = s.execute("file.export", &json!({"format": "svg", "path": path, "ids": [a, b], "perObject": true})).unwrap();
    let written: Vec<&str> = r["files"].as_array().unwrap().iter().map(|f| f.as_str().unwrap()).collect();
    assert_eq!(written.len(), 2);
    assert!(written[0].ends_with("icon-Star.svg") && std::fs::read_to_string(written[0]).unwrap().contains("<svg"), "{r}");
    let _ = std::fs::remove_dir_all(dir);
    // perObject names its objects in ids.
    assert!(s.execute("file.export", &json!({"format": "png", "perObject": true})).is_err());
    assert!(s.execute("file.export", &json!({"format": "png", "ids": [], "perObject": true})).is_err());
    assert!(s.execute("file.export", &json!({"format": "png", "ids": [a], "perObject": "yes"})).is_err());
}

#[test]
fn without_pages_a_picture_is_of_the_current_artboard() {
    let mut s = session(60.0, 40.0, 2);
    let second = s.doc().unwrap().doc.artboards[1].rect.x0;
    s.execute("paint.setStroke", &json!({"none": true})).unwrap();
    s.execute("paint.setFill", &json!({"color": {"rgb": "#ff0000"}})).unwrap();
    // Selected: the rectangle on the second artboard.
    s.execute("shape.rectangle", &json!({"x": second + 10.0, "y": 10, "width": 20, "height": 20})).unwrap();
    let red = |png: &[u8]| rgba(png).get_pixel(15, 15).0 == [255, 0, 0, 255];
    let rects =
        |s: &mut Session| String::from_utf8(b64(&s.execute("file.export", &json!({"format": "svg"})).unwrap())).unwrap().matches("<rect").count();
    let png = b64(&s.execute("file.export", &json!({"format": "png"})).unwrap());
    assert_eq!(rgba(&png).dimensions(), (60, 40));
    assert!(red(&png), "the second artboard, which the selection is on");
    assert_eq!(rects(&mut s), 1, "the art over the second artboard");
    assert_eq!(s.execute("file.render", &json!({})).unwrap()["artboard"], "artboard:2");
    // Nothing selected: the first artboard.
    s.execute("edit.deselectAll", &json!({})).unwrap();
    assert!(!red(&b64(&s.execute("file.export", &json!({"format": "png"})).unwrap())));
    assert_eq!(rects(&mut s), 0, "no art over the first artboard");
    assert_eq!(s.execute("file.render", &json!({})).unwrap()["artboard"], "artboard:1");
    // A PDF holds every artboard.
    let pdf = b64(&s.execute("file.export", &json!({"format": "pdf"})).unwrap());
    assert_eq!(kition_vector_pdf::import(&pdf).unwrap().artboards.len(), 2);
}

#[test]
fn render_draws_one_artboard_within_max_size() {
    let mut s = session(200.0, 100.0, 2);
    s.execute("shape.rectangle", &json!({"x": 10, "y": 10, "width": 50, "height": 40})).unwrap();
    let before = std::sync::Arc::clone(&s.doc().unwrap().doc);
    let png = |v: &Value| rgba(&kition_vector_format::base64_decode(v["png"].as_str().expect("png")).unwrap());
    let r = s.execute("file.render", &json!({})).unwrap();
    assert_eq!((&r["width"], &r["height"], &r["artboard"], &r["scale"]), (&json!(200), &json!(100), &json!("artboard:1"), &json!(1.0)), "{r}");
    assert_eq!(png(&r).dimensions(), (200, 100));
    let r = s.execute("file.render", &json!({"maxSize": 50})).unwrap();
    let (w, h) = (r["width"].as_u64().unwrap(), r["height"].as_u64().unwrap());
    assert!(w <= 50 && h <= 50 && w == 50, "{r}");
    assert!(r["scale"].as_f64().unwrap() < 1.0, "the scale is lowered: {r}");
    assert_eq!(png(&r).dimensions(), (w as u32, h as u32));
    let r = s.execute("file.render", &json!({"target": {"artboard": "artboard:2"}, "scale": 0.5})).unwrap();
    assert_eq!((&r["artboard"], &r["width"], &r["height"]), (&json!("artboard:2"), &json!(100), &json!(50)), "{r}");
    for bad in [
        json!({"target": {"artboard": "artboard:3"}}),
        json!({"target": {"artboard": 0}}),
        json!({"target": {"page": 1}}),
        json!({"target": 1}),
        json!({"scale": 0}),
        json!({"scale": 17}),
        json!({"maxSize": 8}),
    ] {
        assert!(s.execute("file.render", &bad).is_err(), "{bad}");
    }
    assert!(std::sync::Arc::ptr_eq(&before, &s.doc().unwrap().doc), "rendering changes nothing");
}

#[test]
fn render_draws_an_object_where_it_stands() {
    let mut s = session(200.0, 100.0, 1);
    let shape = |s: &mut Session, x: f64, fill: &str| {
        let made = s.execute("shape.rectangle", &json!({"x": x, "y": 10, "width": 40, "height": 20})).unwrap();
        s.execute("paint.setFill", &json!({"color": {"rgb": fill}})).unwrap();
        made["id"].as_u64().unwrap()
    };
    let (red, blue) = (shape(&mut s, 10.0, "#ff0000"), shape(&mut s, 500.0, "#0000ff"));
    let png = |v: &Value| rgba(&kition_vector_format::base64_decode(v["png"].as_str().expect("png")).unwrap());
    let has = |v: &Value, colour: [u8; 3]| png(v).pixels().any(|p| p.0[..3] == colour && p.0[3] == 255);
    let on = s.execute("file.render", &json!({"target": {"id": format!("shape:{red}")}})).unwrap();
    assert!(has(&on, [255, 0, 0]) && !has(&on, [0, 0, 255]), "the red one alone is there");
    assert!(on["artboard"].is_null(), "it is no artboard's picture: {on}");
    let (width, height) = png(&on).dimensions();
    assert!((56..=60).contains(&width) && (36..=40).contains(&height), "the object and a margin: {width} x {height}");
    let off = s.execute("file.render", &json!({"target": {"objectId": format!("shape:{blue}")}, "scale": 2})).unwrap();
    assert!(has(&off, [0, 0, 255]), "an object off every artboard is drawn");
    assert_eq!(png(&off).dimensions(), (width * 2, height * 2));
    let bare = s.execute("file.render", &json!({"target": {"objectId": blue.to_string()}, "scale": 2})).unwrap();
    assert_eq!(bare["png"], off["png"], "the editor's own number names it too");
    let board = s.execute("file.render", &json!({"target": {"id": "artboard:1"}})).unwrap();
    assert_eq!(board["png"], s.execute("file.render", &json!({"target": {"artboard": "artboard:1"}})).unwrap()["png"]);
    for (bad, member) in [
        (json!({"id": "shape:99999"}), "target.id"),
        (json!({"id": format!("layer:{red}")}), "target.id"),
        (json!({"id": red}), "target.id"),
        (json!({"objectId": "Badge"}), "target.objectId"),
        (json!({"id": "artboard:9"}), "artboard:9"),
        (json!({"id": format!("shape:{red}"), "artboard": "artboard:1"}), "more than one"),
    ] {
        let error = s.execute("file.render", &json!({"target": bad})).unwrap_err().to_string();
        assert!(error.contains(member), "{bad}: {error}");
    }
}

#[test]
fn save_copy_writes_the_kit_s_own_format_only() {
    let mut s = session(40.0, 30.0, 1);
    let dir = tmp_dir("savecopy");
    let svg = dir.join("copy.svg").to_string_lossy().to_string();
    let e = s.execute("file.saveCopy", &json!({"path": svg})).unwrap_err().to_string();
    assert!(e.contains("file.export"), "{e}");
    assert!(!std::path::Path::new(&svg).exists());
    let r = s.execute("file.saveCopy", &json!({})).unwrap();
    assert_eq!(r["format"], "kvector");
    assert!(kition_vector_format::sniff(&b64(&r)));
    let _ = std::fs::remove_dir_all(dir);
}
