//! What a `.kvector` holds beside its artwork (comments, other programs' entries, an ICC profile, the
//! pictures' bytes) and where a save, a copy and a file changed by another program take it from
//! (regressions/issue-reread-file-parts, regressions/issue-copy-keeps-comments,
//! regressions/issue-embedded-profile-kept, regressions/issue-pictures-missing-copy,
//! regressions/issue-missing-picture-alone, regressions/issue-svg-reread-comments); and that the
//! KDM state a host stored never stands in for a file that does not open
//! (regressions/issue-newer-file-kept).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::collections::BTreeMap;

use kition_kit::KitDocument;
use kition_kit::kdm::asset::sha256_hex;
use kition_vector_kit::VectorDocument;
use serde_json::{Value, json};

const FILE: &str = "Poster.kvector";

fn run(doc: &mut VectorDocument, command: &str, params: Value) -> Value {
    doc.execute(command, params).unwrap_or_else(|error| panic!("{command}: {error}"))
}

fn picture(blue: u8) -> Vec<u8> {
    let picture = image::RgbaImage::from_fn(40, 30, |x, y| image::Rgba([x as u8, y as u8, blue, 255]));
    let mut out = std::io::Cursor::new(Vec::new());
    picture.write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

fn place(doc: &mut VectorDocument, picture: &[u8]) {
    let data = kition_vector_format::base64_encode(picture);
    run(doc, "file.place", json!({ "name": "photo.png", "dataBase64": data, "link": false }));
}

/// The bodies of the drawing's comments, sorted.
fn comments(doc: &mut VectorDocument) -> Vec<String> {
    let listed = run(doc, "comment.list", json!({}));
    let mut all: Vec<String> = listed["threads"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|thread| {
            thread["comments"].as_array().unwrap().iter().map(|comment| comment["body"].as_str().unwrap().to_owned()).collect::<Vec<_>>()
        })
        .collect();
    all.sort();
    all
}

fn add_comment(doc: &mut VectorDocument, body: &str) -> Value {
    let board = doc.inspect().unwrap()["artboards"][0]["id"].as_str().map_or_else(|| "artboard:1".to_owned(), str::to_owned);
    run(doc, "comment.add", json!({ "anchor": { "page": board, "point": { "x": 30, "y": 25 } }, "body": body }))["id"].clone()
}

fn entries(file: &[u8]) -> BTreeMap<String, Vec<u8>> {
    kition_vector_format::read(file).unwrap().extra.into_iter().collect()
}

/// `file` with its other entries changed by `change`, as another program writes them.
fn with_entries(file: &[u8], change: impl FnOnce(&mut Vec<(String, Vec<u8>)>)) -> Vec<u8> {
    let mut parts = kition_vector_format::read(file).unwrap();
    change(&mut parts.extra);
    kition_vector_format::write(&parts).unwrap()
}

#[test]
fn a_file_another_program_saved_brings_its_entries_and_its_packaging() {
    let photo = picture(11);
    let packed = format!("assets/{}", sha256_hex(&photo));
    let mut made = VectorDocument::create(FILE, 400, 300).unwrap();
    place(&mut made, &photo);
    let file = with_entries(&made.save(None).unwrap(), |extra| extra.push(("notes/old.txt".into(), b"old".to_vec())));
    let mut live = VectorDocument::open(FILE, &file).unwrap();
    let elsewhere = with_entries(&file, |extra| {
        extra.retain(|(name, _)| name != "notes/old.txt");
        extra.push(("notes/new.txt".into(), b"new".to_vec()));
        extra.push((packed.clone(), photo.clone()));
    });
    assert!(live.reconcile_reread(&VectorDocument::open(FILE, &elsewhere).unwrap()).unwrap());
    assert!(!live.dirty());
    run(&mut live, "layer.new", json!({ "name": "Notes" }));
    let saved = entries(&live.save(None).unwrap());
    assert_eq!(saved.get("notes/new.txt").map(Vec::as_slice), Some(&b"new"[..]), "the entry it added stays");
    assert_eq!(saved.get("notes/old.txt"), None, "the entry it dropped stays dropped");
    assert_eq!(saved.get(&packed), Some(&photo), "a package stays one");
}

#[test]
fn a_file_another_program_saved_brings_its_comments() {
    let mut made = VectorDocument::create(FILE, 400, 300).unwrap();
    let gone = add_comment(&mut made, "Deleted elsewhere");
    let kept = add_comment(&mut made, "Kept");
    let file = made.save(None).unwrap();
    let mut live = VectorDocument::open(FILE, &file).unwrap();
    assert_eq!(comments(&mut live), ["Deleted elsewhere", "Kept"]);
    let mut other = VectorDocument::open(FILE, &file).unwrap();
    run(&mut other, "comment.delete", json!({ "id": gone }));
    run(&mut other, "comment.reply", json!({ "id": kept, "body": "Answered elsewhere" }));
    let elsewhere = other.save(None).unwrap();
    assert!(live.reconcile_reread(&VectorDocument::open(FILE, &elsewhere).unwrap()).unwrap());
    assert!(!live.dirty(), "the drawing is the file as saved");
    assert_eq!(comments(&mut live), ["Answered elsewhere", "Kept"]);
    run(&mut live, "layer.new", json!({ "name": "Notes" }));
    assert_eq!(comments(&mut VectorDocument::open(FILE, &live.save(None).unwrap()).unwrap()), ["Answered elsewhere", "Kept"]);
}

/// Save a Copy, and the `.kvector` a drawing read from another format is saved as, hold the
/// discussion as the drawing's own save does.
#[test]
fn a_copy_keeps_the_comments() {
    let svg =
        br##"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="100"><rect x="10" y="10" width="80" height="60" fill="#1e3a5f"/></svg>"##;
    let drawings = [VectorDocument::create(FILE, 400, 300).unwrap(), VectorDocument::open("Logo.svg", svg).unwrap()];
    for mut doc in drawings {
        let id = add_comment(&mut doc, "Which blue?");
        run(&mut doc, "comment.reply", json!({ "id": id, "body": "The dark one." }));
        for (command, params) in [("file.saveCopy", json!({})), ("file.serialize", json!({ "format": "kvector" }))] {
            let answer = run(&mut doc, command, params);
            let bytes = kition_vector_format::base64_decode(answer["dataBase64"].as_str().unwrap()).unwrap();
            assert_eq!(comments(&mut VectorDocument::open(FILE, &bytes).unwrap()), ["The dark one.", "Which blue?"], "{command}");
        }
    }
}

/// A profile a package carries is in the file as long as the drawing names it, and a computer
/// without that profile reads it there.
#[test]
fn a_profile_the_file_carries_is_written_back() {
    let icc = b"an icc profile".to_vec();
    let profiles = BTreeMap::from([("Studio RGB".to_owned(), icc.clone())]);
    let photo = picture(12);
    let mut made = VectorDocument::create(FILE, 400, 300).unwrap();
    place(&mut made, &photo);
    let drawing = kdm_model::file::load(&made.save_package().unwrap()).unwrap();
    let extras = kdm_model::file::Extras { entries: &[], profiles: Some(&profiles) };
    let file = kdm_model::file::encode_with(&drawing, kdm_model::file::Carry::Everything, extras).unwrap();
    let carried = |bytes: &[u8]| entries(bytes).into_keys().filter(|name| name.starts_with("assets/")).collect::<Vec<_>>();
    assert_eq!(carried(&file).len(), 2, "the picture and the profile");
    let mut doc = VectorDocument::open(FILE, &file).unwrap();
    run(&mut doc, "layer.new", json!({ "name": "Notes" }));
    let saved = doc.save(None).unwrap();
    assert_eq!(entries(&saved).get(&format!("assets/{}", sha256_hex(&icc))), Some(&icc));
    assert_eq!(carried(&saved), carried(&file));
    assert_eq!(kdm_model::file::decode(&saved).unwrap().profiles, profiles);
}

/// The bytes of two pictures are with the host still, a third is placed here: a copy would lack two of
/// three, so none is written; the drawing's own file names them all and, asked to carry them,
/// carries the one that is here.
#[test]
fn a_copy_is_refused_while_pictures_have_not_loaded() {
    let (file, blobs, hashes) = {
        let mut made = VectorDocument::create(FILE, 400, 300).unwrap();
        let photos = [picture(13), picture(14)];
        photos.iter().for_each(|photo| place(&mut made, photo));
        (made.save(None).unwrap(), made.blobs().unwrap(), photos.map(|photo| sha256_hex(&photo)))
    };
    let mut doc = VectorDocument::open(FILE, &file).unwrap();
    let here = picture(15);
    place(&mut doc, &here);
    let named = |bytes: &[u8]| kdm_model::file::named_assets(&kition_vector_format::read(bytes).unwrap().content);
    for (command, params) in [("file.saveCopy", json!({})), ("file.serialize", json!({ "format": "kvector" }))] {
        let error = doc.execute(command, params).expect_err("a copy without its pictures");
        assert!(error.contains("2 images whose pixels are not here"), "{command}: {error}");
    }
    let all = [&hashes[..], &[sha256_hex(&here)]].concat().into_iter().collect();
    assert_eq!(named(&doc.save(None).unwrap()), all, "the drawing's own file names every picture");
    let package = doc.save_package().unwrap();
    assert_eq!(named(&package), all, "so does one asked to carry them");
    let (carried, mut missing) = carried_and_missing(&package);
    missing.sort();
    let mut gone = hashes.to_vec();
    gone.sort();
    assert_eq!((carried, missing), (vec![sha256_hex(&here)], gone), "which holds the picture that is here");
    assert!(VectorDocument::open(FILE, &package).is_ok(), "and opens");
    // Once they are here, a copy holds the three.
    doc.add_blobs(&blobs).unwrap();
    let answer = run(&mut doc, "file.saveCopy", json!({}));
    let copy = kition_vector_format::base64_decode(answer["dataBase64"].as_str().unwrap()).unwrap();
    assert_eq!(entries(&copy).into_keys().filter(|name| name.starts_with("assets/")).count(), 3);
}

/// The hashes of the pictures whose bytes the file holds, and of those it only names.
fn carried_and_missing(file: &[u8]) -> (Vec<String>, Vec<String>) {
    let parts = kition_vector_format::read(file).unwrap();
    let carried: Vec<String> = kition_vector_format::packed_assets(&parts.extra).into_iter().map(|(hash, _)| hash).collect();
    let missing = kdm_model::file::named_assets(&parts.content).into_iter().filter(|hash| !carried.contains(hash)).collect();
    (carried, missing)
}

/// One picture is with the host still and the other one here: the drawing's own file, where it
/// carries its pictures (a package, an SVG with its editing data), is written all the same, holds
/// the one that is here and goes on naming the other.
#[test]
fn a_picture_nobody_has_does_not_hold_back_the_drawings_own_file() {
    let (file, gone) = {
        let mut made = VectorDocument::create(FILE, 400, 300).unwrap();
        place(&mut made, &picture(16));
        (made.save(None).unwrap(), sha256_hex(&picture(16)))
    };
    let (package, here) = {
        let mut doc = VectorDocument::open(FILE, &file).unwrap();
        place(&mut doc, &picture(17));
        (doc.save_package().unwrap(), sha256_hex(&picture(17)))
    };
    let whole = (vec![here], vec![gone]);
    assert_eq!(carried_and_missing(&package), whole);
    let drawing = kdm_model::file::load(&package).unwrap();
    let svg = kition_vector_engine::cmd::fileio::svg_with_editing_data(&drawing, &package).unwrap();
    drop(drawing);
    for (name, own) in [(FILE, &package), ("Poster.svg", &svg)] {
        let mut doc = VectorDocument::open(name, own).unwrap();
        run(&mut doc, "layer.new", json!({ "name": "Notes" }));
        assert_eq!(doc.inspect().unwrap()["imagesMissing"], 1, "{name}: the page can say so");
        let found: Vec<_> = doc.check().into_iter().filter(|found| found.code == "vector.missing-image").collect();
        assert!(matches!(&found[..], [one] if one.message.contains("the drawing's file lacks")), "{name}: {found:?}");
        let saved = doc.save(None).unwrap_or_else(|error| panic!("{name} is not held back: {error}"));
        doc.mark_saved();
        assert!(!doc.dirty(), "{name}");
        drop(doc);
        let again = VectorDocument::open(name, &saved).unwrap();
        assert_eq!(carried_and_missing(&again.save_package().unwrap()), whole, "{name}");
    }
}

/// The comments of an SVG are in the comments part beside it (`collaboration.comments.home` in
/// `kit.json`), not in the file: a reread of the SVG leaves the discussion alone.
#[test]
fn a_reread_of_an_svg_keeps_the_comments_beside_it() {
    let file = {
        let mut made = VectorDocument::create("Badge.svg", 400, 300).unwrap();
        run(&mut made, "shape.rectangle", json!({ "x": 20, "y": 20, "width": 80, "height": 60 }));
        made.save(None).unwrap()
    };
    let mut live = VectorDocument::open("Badge.svg", &file).unwrap();
    let id = add_comment(&mut live, "Which blue?");
    run(&mut live, "comment.reply", json!({ "id": id, "body": "The dark one." }));
    live.mark_saved();
    let mut other = VectorDocument::open("Badge.svg", &file).unwrap();
    run(&mut other, "layer.new", json!({ "name": "Notes" }));
    let elsewhere = other.save(None).unwrap();
    assert!(live.reconcile_reread(&VectorDocument::open("Badge.svg", &elsewhere).unwrap()).unwrap());
    assert_eq!(live.inspect().unwrap()["layers"].as_array().unwrap().len(), 2, "the file's edit is here");
    assert_eq!(comments(&mut live), ["The dark one.", "Which blue?"], "and so is the discussion");
}

/// A file a newer Kition Vector wrote, or a damaged one, is refused with its own reason: the KDM
/// state the host stored for an earlier save is not opened in its place, to be saved over it.
#[test]
fn a_stored_state_never_stands_in_for_a_file_that_does_not_open() {
    let mut made = VectorDocument::create(FILE, 400, 300).unwrap();
    run(&mut made, "layer.new", json!({ "name": "Notes" }));
    let file = made.save(None).unwrap();
    let (snapshot, blobs) = (made.snapshot().unwrap(), made.blobs().unwrap());
    let changed = |change: &dyn Fn(&mut kition_vector_format::Container)| {
        let mut parts = kition_vector_format::read(&file).unwrap();
        change(&mut parts);
        kition_vector_format::write(&parts).unwrap()
    };
    let newer = changed(&|parts| {
        let content = String::from_utf8(parts.content.clone()).unwrap();
        let version = format!("\"schemaVersion\":{}", parts.meta.schema_version);
        assert!(content.contains(&version), "{}", &content[..200.min(content.len())]);
        parts.content = content.replacen(&version, "\"schemaVersion\":99", 1).into_bytes();
        parts.meta.schema_version = 99;
    });
    let damaged = changed(&|parts| parts.content = b"{}".to_vec());
    for (bytes, reason) in [(newer, "too-new"), (damaged, "damaged"), (file[..file.len() / 2].to_vec(), "damaged")] {
        for unchanged in [false, true] {
            let error =
                VectorDocument::open_with_kdm_state_keeping(FILE, &bytes, &snapshot, &blobs, unchanged).err().expect("a file that does not open");
            assert!(error.contains(reason), "{reason}, unchanged {unchanged}: {error}");
        }
    }
}
