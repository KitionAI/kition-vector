//! Effect → Document Raster Effects Settings (`file.rasterEffectsSettings`): the settings, the
//! raster effect images they make (PDF export, Expand Appearance) and the Rasterize defaults.

use kition_vector_doc::{Background, Document, NodeId, NodeKind, RasterColorModel, RasterEffectsSettings};
use serde_json::{Value, json};

use super::*;

const C: &str = "file.rasterEffectsSettings";

fn session() -> Session {
    let mut s = Session::new();
    s.execute("file.new", &json!({"width": 300, "height": 300})).unwrap();
    s
}

fn id(v: &Value) -> NodeId {
    NodeId(v["id"].as_u64().unwrap())
}

/// A red rectangle with a drop shadow.
fn shadowed(s: &mut Session) -> NodeId {
    let r = id(&s.execute("shape.rectangle", &json!({"x": 50, "y": 50, "width": 100, "height": 100})).unwrap());
    s.execute("paint.setFill", &json!({"color": "#ff0000", "ids": [r.0]})).unwrap();
    s.execute("effect.apply", &json!({"effect": "stylize.dropShadow", "ids": [r.0]})).unwrap();
    r
}

/// The decoded pixels of the first raster effect image of `doc` flattened for output.
fn effect_image(doc: &Document) -> image::RgbaImage {
    let flat = crate::flatten_raster_effects(doc).unwrap();
    let kids = flat.layers[0].children().unwrap();
    let NodeKind::Group { children, .. } = &kids[0].kind else { panic!("a shadow becomes a group") };
    let NodeKind::Image(im) = &children[0].kind else { panic!("the image goes under the object") };
    image::load_from_memory(&flat.images[&im.key].bytes).unwrap().to_rgba8()
}

#[test]
fn settings_report_change_in_one_step_and_reject_junk() {
    let mut s = session();
    let r = s.execute(C, &json!({})).unwrap();
    assert_eq!(
        r,
        json!({"resolution": 96.0, "colorModel": "document", "background": "transparent", "antiAlias": true, "clippingMask": false, "addAround": 0.0, "preserveSpotColors": true})
    );
    let r = s
        .execute(C, &json!({"resolution": "high", "colorModel": "grayscale", "background": "white", "antiAlias": false, "clippingMask": true, "addAround": 36}))
        .unwrap();
    assert_eq!((r["resolution"].as_f64(), r["colorModel"].as_str(), r["addAround"].as_f64()), (Some(300.0), Some("grayscale"), Some(36.0)));
    assert_eq!(s.doc().unwrap().history.undo.len(), 1);
    // The report fed back is no change.
    s.execute(C, &r).unwrap();
    assert_eq!(s.doc().unwrap().history.undo.len(), 1);
    for bad in [
        json!({"colorModel": "cmyk"}),
        json!({"colorModel": "rgb"}),
        json!({"colorModel": "gray"}),
        json!({"colorModel": "lab"}),
        json!({"background": "pink"}),
        json!({"antiAlias": "yes"}),
        json!({"addAround": -1}),
        json!({"addAround": 5000}),
        json!({"resolution": 0}),
        json!({"dpi": 300}),
    ] {
        assert!(s.execute(C, &bad).is_err(), "{bad}");
    }
    s.execute("edit.undo", &json!({})).unwrap();
    let d = &s.doc().unwrap().doc;
    assert_eq!((d.raster_effects_ppi, &d.raster_effects), (96.0, &RasterEffectsSettings::default()));
    // A CMYK document's raster effects are in its own mode too: `document`, not `cmyk`.
    let mut s = Session::new();
    s.execute("file.new", &json!({"colorMode": "cmyk"})).unwrap();
    assert_eq!(s.execute(C, &json!({"colorModel": "document"})).unwrap()["colorModel"], "document");
    let e = s.execute(C, &json!({"colorModel": "cmyk"})).unwrap_err().to_string();
    assert!(e.contains("colorModel") && e.contains("`document`") && e.contains("`grayscale`") && e.contains("`bitmap`"), "{e}");
}

#[test]
fn settings_read_write_back_unchanged() {
    for mode in ["rgb", "cmyk"] {
        let mut s = Session::new();
        s.execute("file.new", &json!({"colorMode": mode})).unwrap();
        for change in [json!({}), json!({"colorModel": "grayscale", "background": "white", "addAround": 12}), json!({"colorModel": "bitmap"})] {
            s.execute(C, &change).unwrap();
            let read = s.execute(C, &json!({})).unwrap();
            let (undo, doc) = (s.doc().unwrap().history.undo.len(), s.doc().unwrap().doc.clone());
            // What the command reads is what the file stores, and written back it changes nothing.
            let bytes = kdm_model::file::save(&doc);
            let content: Value = serde_json::from_str(&kdm_model::file::content_text(&bytes)).unwrap();
            assert_eq!(content["objects"]["drawing"]["settings"]["rasterEffects"]["colorModel"], read["colorModel"], "{mode} {change}");
            assert_eq!(s.execute(C, &read).unwrap(), read, "{mode} {change}");
            assert_eq!(s.doc().unwrap().history.undo.len(), undo, "{mode} {change}: no undo step");
            assert_eq!(s.doc().unwrap().doc.raster_effects, doc.raster_effects);
            assert_eq!(kdm_model::file::load(&bytes).unwrap().raster_effects, doc.raster_effects);
        }
    }
}

#[test]
fn a_white_background_makes_effect_images_opaque() {
    let mut s = session();
    shadowed(&mut s);
    let clear = effect_image(&s.doc().unwrap().doc);
    assert_eq!(clear.get_pixel(0, 0)[3], 0, "transparent by default");
    s.execute(C, &json!({"background": "white"})).unwrap();
    let white = effect_image(&s.doc().unwrap().doc);
    assert!(white.pixels().all(|p| p[3] == 255), "every pixel is opaque");
    assert_eq!(white.get_pixel(0, 0).0, [255, 255, 255, 255]);
    // With a clipping mask, the white stays under the art only.
    s.execute(C, &json!({"clippingMask": true})).unwrap();
    assert_eq!(effect_image(&s.doc().unwrap().doc).get_pixel(0, 0)[3], 0);
}

#[test]
fn add_around_grows_the_effect_image() {
    let mut s = session();
    shadowed(&mut s);
    let before = effect_image(&s.doc().unwrap().doc);
    s.execute(C, &json!({"addAround": 36})).unwrap();
    let after = effect_image(&s.doc().unwrap().doc);
    // 36 px on every side at 96 ppi.
    assert_eq!((after.width() - before.width(), after.height() - before.height()), (72, 72));
}

#[test]
fn the_color_model_and_anti_alias_reach_the_pixels() {
    let mut s = session();
    shadowed(&mut s);
    s.execute(C, &json!({"colorModel": "bitmap", "antiAlias": false})).unwrap();
    let img = effect_image(&s.doc().unwrap().doc);
    assert!(img.pixels().filter(|p| p[3] > 0).all(|p| p[0] == p[1] && p[1] == p[2] && (p[0] == 0 || p[0] == 255)), "black and white");
    // Anti-alias off: Rasterize leaves no partly covered pixel on a circle's edge.
    let e = id(&s.execute("shape.ellipse", &json!({"x": 180, "y": 180, "width": 50, "height": 50})).unwrap());
    s.execute("select.set", &json!({"ids": [e.0]})).unwrap();
    let out = s.execute("object.rasterize", &json!({"colorModel": "document"})).unwrap();
    let d = &s.doc().unwrap().doc;
    let NodeKind::Image(im) = &d.node(id(&out)).unwrap().kind else { panic!("an image") };
    let img = image::load_from_memory(&d.images[&im.key].bytes).unwrap().to_rgba8();
    assert!(img.pixels().all(|p| p[3] == 0 || p[3] == 255), "hard edges");
    assert!(img.pixels().any(|p| p[3] == 0) && img.pixels().any(|p| p[3] == 255));
}

#[test]
fn rasterize_takes_the_document_settings_as_defaults() {
    let mut s = session();
    s.execute(C, &json!({"background": "white", "colorModel": "grayscale", "addAround": 10})).unwrap();
    let r = id(&s.execute("shape.rectangle", &json!({"x": 50, "y": 50, "width": 40, "height": 40})).unwrap());
    s.execute("paint.setFill", &json!({"color": "#ff0000", "ids": [r.0]})).unwrap();
    s.execute("paint.setStroke", &json!({"none": true, "ids": [r.0]})).unwrap();
    s.execute("select.set", &json!({"ids": [r.0]})).unwrap();
    let out = s.execute("object.rasterize", &json!({"ppi": 96})).unwrap();
    assert_eq!((out["width"].as_u64(), out["height"].as_u64()), (Some(60), Some(60)), "10 px around");
    let d = &s.doc().unwrap().doc;
    let NodeKind::Image(im) = &d.node(id(&out)).unwrap().kind else { panic!("an image") };
    let img = image::load_from_memory(&d.images[&im.key].bytes).unwrap().to_rgba8();
    assert_eq!(img.get_pixel(0, 0).0, [255, 255, 255, 255], "white around the art");
    let p = img.get_pixel(30, 30).0;
    assert!(p[0] == p[1] && p[1] == p[2] && p[0] < 128, "red in grayscale: {p:?}");
    // Params win; a clipping mask makes a clip group with the art's outline.
    s.execute("edit.undo", &json!({})).unwrap();
    s.execute("select.set", &json!({"ids": [r.0]})).unwrap();
    let out = s.execute("object.rasterize", &json!({"ppi": 72, "padding": 0, "clippingMask": true, "background": "transparent"})).unwrap();
    let d = &s.doc().unwrap().doc;
    let NodeKind::Group { children, clip: true } = &d.node(id(&out)).unwrap().kind else { panic!("a clip group") };
    let clip = children[0].geometric_bounds().unwrap();
    assert!((clip.width() - 40.0).abs() < 1e-6 && matches!(children[1].kind, NodeKind::Image(_)));
    assert_eq!(s.doc().unwrap().selection.objects.to_vec(), [id(&out)]);
    assert!(s.execute("object.rasterize", &json!({"colorModel": "lab"})).is_err());
}

#[test]
fn raster_settings_round_trip_and_old_files_load() {
    let mut d = Document::new(10.0, 10.0);
    d.raster_effects =
        RasterEffectsSettings { color_model: RasterColorModel::Bitmap, background: Background::White, add_around: 12.0, ..Default::default() };
    let back = kdm_model::file::load(&kdm_model::file::save(&d)).unwrap();
    assert_eq!(back.raster_effects, d.raster_effects);
    // Default settings are written as the defaults: the settings groups are written whole even
    // when they hold their defaults (kdm-model `write::settings`), so they are no other value.
    let old = Document::new(10.0, 10.0);
    let bytes = kdm_model::file::save(&old);
    let content: Value = serde_json::from_str(&kdm_model::file::content_text(&bytes)).unwrap();
    let written: RasterEffectsSettings = serde_json::from_value(content["objects"]["drawing"]["settings"]["rasterEffects"].clone()).unwrap();
    assert_eq!(written, RasterEffectsSettings::default(), "default settings are written as the defaults");
    let back = kdm_model::file::load(&bytes).unwrap();
    assert_eq!((back.raster_effects_ppi, back.raster_effects), (96.0, RasterEffectsSettings::default()));
    // Saved before the settings existed: only the resolution.
    let older = kdm_model::file::forge(&old, |_| vec![("rasterEffects".into(), Value::Null)]).unwrap();
    let text = kdm_model::file::content_text(&older);
    assert!(!text.contains("\"rasterEffects\"") && text.contains("\"rasterEffectsPpi\""), "the file has only the resolution");
    let back = kdm_model::file::load(&older).unwrap();
    assert_eq!((back.raster_effects_ppi, back.raster_effects), (96.0, RasterEffectsSettings::default()));
}
