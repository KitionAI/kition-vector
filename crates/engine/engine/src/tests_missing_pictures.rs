//! A picture nobody here has the bytes of (the host never handed them over, or its file lost them):
//! what has its bytes goes into every file the drawing's own save and Data Recovery write, the missing one stays named, and
//! a copy, an editable export and a print are refused only when what they hold lacks one
//! (regressions/issue-missing-picture-alone).

use std::sync::Arc;

use kdm_model::file::named_assets;
use kdm_model::kition_kit::kdm::asset::{asset_ref, sha256_hex};
use kition_vector_doc::{AssetRef, Document};
use serde_json::{Value, json};

use super::*;
use crate::cmd::recovery::{MemoryStore, RecoveryStore};

/// A picture of one colour, the same bytes every time.
fn picture(blue: u8) -> Vec<u8> {
    let mut out = std::io::Cursor::new(Vec::new());
    image::RgbaImage::from_pixel(40, 30, image::Rgba([200, 30, blue, 255])).write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

/// The hash of bytes nobody has.
fn nobody(n: u8) -> String {
    sha256_hex(&[n, 0xee])
}

fn place(s: &mut Session, blue: u8, at: [f64; 2]) -> u64 {
    let data = kition_vector_format::base64_encode(&picture(blue));
    let placed = s.execute("file.place", &json!({"name": "photo.png", "dataBase64": data, "at": at, "link": false})).unwrap();
    placed["ids"][0].as_u64().unwrap()
}

/// Leaves the drawing with only the name (`hash`) of the picture `blue`: its bytes are the host's.
fn lose(s: &mut Session, blue: u8, hash: &str) {
    let bytes = picture(blue);
    let st = s.doc_mut().unwrap();
    let doc = Arc::make_mut(&mut st.doc);
    let lost = doc.images.values_mut().find(|image| *image.bytes == bytes).unwrap();
    lost.bytes = Arc::default();
    lost.stored.bytes = Some(AssetRef { asset: asset_ref(hash), mime: "image/png".into(), ..AssetRef::default() });
}

/// A 200 × 200 artboard with the picture `first`, and one of the same size to its right with the
/// picture `first + 1`, which only the host has.
fn session(first: u8) -> Session {
    let mut s = Session::new();
    s.execute("file.new", &json!({"width": 200, "height": 200})).unwrap();
    s.execute("artboard.new", &json!({"frame": {"x": 300, "y": 0, "width": 200, "height": 200}, "name": "Second"})).unwrap();
    place(&mut s, first, [100.0, 100.0]);
    place(&mut s, first + 1, [400.0, 100.0]);
    lose(&mut s, first + 1, &nobody(first + 1));
    s
}

fn bytes_of(answer: &Value) -> Vec<u8> {
    kition_vector_format::base64_decode(answer["dataBase64"].as_str().expect("dataBase64")).unwrap()
}

/// The hashes of the pictures the file carries, and those of the ones it only names.
fn carried_and_missing(file: &[u8]) -> (Vec<String>, Vec<String>) {
    let parts = kition_vector_format::read(file).unwrap();
    let carried: Vec<String> = kition_vector_format::packed_assets(&parts.extra).into_iter().map(|(hash, _)| hash).collect();
    let missing = named_assets(&parts.content).into_iter().filter(|hash| !carried.contains(hash)).collect();
    (carried, missing)
}

/// That `doc` has the bytes of the picture `here` and only the name `gone`.
fn holds(doc: &Document, here: &[u8], gone: &str) {
    let shown: Vec<_> = doc.images.values().filter(|image| !image.bytes.is_empty()).map(|image| image.bytes.as_slice()).collect();
    assert_eq!(shown, [here], "the picture that is here shows");
    let named: Vec<_> = doc.images.values().filter(|image| image.is_elsewhere()).filter_map(|image| image.stored.bytes.as_ref()).collect();
    assert_eq!(named.iter().map(|reference| reference.asset.as_str()).collect::<Vec<_>>(), [asset_ref(gone)], "the other one is still named");
}

fn warned(answer: &Value) -> bool {
    answer["warnings"].as_array().unwrap().iter().any(|text| text.as_str().unwrap().contains("1 image whose pixels are not here"))
}

#[test]
fn the_drawings_own_file_takes_the_pictures_that_are_here() {
    let mut s = session(41);
    let (here, gone) = (picture(41), nobody(42));
    let file = bytes_of(&s.execute("file.save", &json!({})).unwrap());
    assert_eq!(carried_and_missing(&file), (vec![sha256_hex(&here)], vec![gone.clone()]), "one missing picture takes no other with it");
    let doc = kdm_model::file::load(&file).unwrap();
    holds(&doc, &here, &gone);
    assert_eq!(carried_and_missing(&kdm_model::file::save(&doc)), carried_and_missing(&file), "and so in the next save");
}

/// A preview that stands in for a picture is not that picture: a copy is refused all the same, but
/// for a linked one, whose preview is what a file carries.
#[test]
fn a_preview_does_not_make_up_for_its_picture() {
    let mut s = session(43);
    let preview = Arc::new(picture(200));
    let doc = Arc::make_mut(&mut s.doc_mut().unwrap().doc);
    let lost = doc.images.values_mut().find(|image| image.is_elsewhere()).unwrap();
    (lost.bytes, lost.proxy) = (preview.clone(), Some(preview));
    let error = s.execute("file.saveCopy", &json!({})).expect_err("it would hold only the preview").to_string();
    assert!(error.contains("1 image whose pixels are not here"), "{error}");
    let doc = Arc::make_mut(&mut s.doc_mut().unwrap().doc);
    let key = doc.images.iter().find(|(_, image)| image.is_proxy()).map(|(key, _)| key.clone()).unwrap();
    doc.update_images(|image| image.key == key, |image| image.link = Some(kition_vector_doc::LinkInfo::new("/work/photo.png")));
    assert!(s.execute("file.saveCopy", &json!({})).is_ok(), "the linked file is read again");
}

/// The profile of a drawing whose ICC file is not here keeps its reference when the file is written.
#[test]
fn a_profile_whose_file_is_not_here_stays_named() {
    let name = "A profile nobody here has";
    let mut s = Session::new();
    s.execute("file.new", &json!({"width": 100, "height": 100})).unwrap();
    let doc = Arc::make_mut(&mut s.doc_mut().unwrap().doc);
    doc.color_profiles.rgb = Some(name.to_owned());
    doc.embedded_profiles.insert(name.to_owned(), asset_ref(&nobody(1)));
    let saved = kdm_model::file::load(&bytes_of(&s.execute("file.save", &json!({})).unwrap())).unwrap();
    assert_eq!(saved.embedded_profiles.get(name), Some(&asset_ref(&nobody(1))), "the drawing goes on naming its profile's file");
    let error = s.execute("file.saveCopy", &json!({})).expect_err("a copy is to embed it").to_string();
    assert!(error.contains(name) && error.contains("embedProfiles: false"), "{error}");
    assert!(s.execute("file.saveCopy", &json!({"embedProfiles": false})).is_ok(), "which it does not when asked not to");
}

#[test]
fn a_copy_and_an_editable_export_are_refused_and_a_picture_of_the_art_says_what_it_lacks() {
    let mut s = session(45);
    let refused = [
        ("file.saveCopy", json!({})),
        ("file.serialize", json!({"format": "kvector"})),
        ("file.export", json!({"format": "ai"})),
        ("file.export", json!({"format": "eps"})),
        ("file.export", json!({"format": "svg", "preserveEditing": true})),
        ("file.export", json!({"format": "pdf", "preserveEditing": true})),
    ];
    for (command, params) in refused {
        let error = s.execute(command, &params).expect_err("it holds the drawing to edit again").to_string();
        assert!(
            error.contains("1 image whose pixels are not here") && error.contains("it would lack it"),
            "{command} {params}: {error}"
        );
        assert_eq!(error.contains("preserveEditing: false"), params["preserveEditing"] == true, "the way out: {error}");
    }
    for params in [json!({"format": "png"}), json!({"format": "svg", "preserveEditing": false})] {
        let answer = s.execute("file.export", &params).unwrap();
        assert!(warned(&answer), "{params}: {}", answer["warnings"]);
    }
    let answer = session(47).execute("file.export", &json!({"format": "png"})).unwrap();
    assert!(warned(&answer), "{}", answer["warnings"]);
    // With every picture here nothing is said.
    let mut whole = Session::new();
    whole.execute("file.new", &json!({"width": 200, "height": 200})).unwrap();
    place(&mut whole, 49, [100.0, 100.0]);
    assert!(!warned(&whole.execute("file.export", &json!({"format": "png"})).unwrap()));
    assert!(whole.execute("file.export", &json!({"format": "eps"})).is_ok());
}

/// A print is refused while what it shows lacks a picture, and only then: not for one on an artboard
/// or a layer that does not print, or in a symbol nobody uses.
#[test]
fn a_print_is_refused_for_the_pictures_it_shows() {
    let first = json!({"settings": {"artboards": "range", "range": "1"}});
    let second = json!({"settings": {"artboards": "range", "range": "2"}});
    let refused = |s: &mut Session, p: &Value| s.execute("file.print", p).err().map(|error| error.to_string());
    let mut s = session(51);
    for p in [&json!({}), &second] {
        let error = refused(&mut s, p).expect("the second artboard shows it");
        assert!(error.contains("1 image whose pixels are not here"), "{error}");
    }
    assert_eq!(refused(&mut s, &first), None, "the first artboard is whole");
    // On a layer that is hidden, and printed all the same with every layer.
    let layer = s.doc().unwrap().doc.layers[0].id.0;
    s.execute("layer.setProps", &json!({"id": layer, "hidden": true})).unwrap();
    assert_eq!(refused(&mut s, &json!({})), None, "a hidden layer does not print");
    assert!(refused(&mut s, &json!({"settings": {"printLayers": "all"}})).is_some(), "but does with every layer");
}

#[test]
fn a_print_sees_the_pictures_inside_symbols_that_are_used() {
    let mut s = Session::new();
    s.execute("file.new", &json!({"width": 200, "height": 200})).unwrap();
    let id = place(&mut s, 53, [100.0, 100.0]);
    s.execute("select.set", &json!({"ids": [id]})).unwrap();
    let used = s.execute("symbol.new", &json!({"name": "Badge"})).unwrap()["id"].as_u64().unwrap();
    lose(&mut s, 53, &nobody(53));
    let error = s.execute("file.print", &json!({})).expect_err("the symbol shows it").to_string();
    assert!(error.contains("1 image whose pixels are not here"), "{error}");
    s.execute("shape.rectangle", &json!({"x": 10, "y": 10, "width": 50, "height": 20})).unwrap();
    s.execute("select.set", &json!({"ids": [used]})).unwrap();
    s.execute("edit.delete", &json!({})).unwrap();
    assert_eq!(s.doc().unwrap().doc.symbols.len(), 1);
    assert!(s.execute("file.print", &json!({})).is_ok(), "nothing printed uses the symbol now");
}

/// A recovery copy is all that is left after a crash: it is written with what there is, and says what
/// it lacks, when it is written and when it is restored.
#[test]
fn a_recovery_copy_is_written_with_what_there_is() {
    let store = Arc::new(MemoryStore::default());
    let mut s = session(55);
    s.recovery.set_store(store.clone());
    let answer = s.execute("file.recovery.save", &json!({})).unwrap();
    let copy = &answer["saved"][0];
    assert!(warned(copy), "{answer}");
    let (here, gone) = (picture(55), nobody(56));
    let file = store.read(&format!("{}.kvector", copy["file"].as_str().unwrap())).unwrap();
    assert_eq!(carried_and_missing(&file), (vec![sha256_hex(&here)], vec![gone.clone()]));
    drop(s);
    let mut s = Session::new();
    s.recovery.set_store(store);
    let answer = s.execute("file.recovery.restore", &json!({})).unwrap();
    assert!(warned(&answer["restored"][0]), "{answer}");
    holds(&s.doc().unwrap().doc, &here, &gone);
}
