//! A drawing as the editor saves it names its pictures (`kition-asset:<sha256>`) and leaves their
//! bytes to the host. Read where the bytes are not at hand, it goes on naming them, and shows them
//! as soon as the host gives them (regressions/issue-host-pictures). A test binary of its own, with
//! one picture a test: a drawing of this process that still holds the bytes would lend them.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use kition_kit::KitDocument;
use kition_kit::kdm::asset::sha256_hex;
use kition_vector_kit::VectorDocument;
use serde_json::json;

const FILE: &str = "Poster.kvector";

fn picture(blue: u8) -> Vec<u8> {
    let picture = image::RgbaImage::from_fn(120, 90, |x, y| image::Rgba([x as u8, y as u8, blue, 255]));
    let mut out = std::io::Cursor::new(Vec::new());
    picture.write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

/// What the host has of a drawing the person saved: its file, its KDM state and that one's blobs.
struct Kept {
    hash: String,
    file: Vec<u8>,
    snapshot: Vec<u8>,
    blobs: Vec<u8>,
    version: Vec<u8>,
    drawn: Vec<u8>,
}

fn saved(blue: u8) -> Kept {
    let picture = picture(blue);
    let mut doc = VectorDocument::create(FILE, 400, 300).unwrap();
    doc.execute("file.place", json!({ "name": "photo.png", "dataBase64": kition_vector_format::base64_encode(&picture), "link": false })).unwrap();
    let hash = sha256_hex(&picture);
    let file = doc.save(None).unwrap();
    assert_eq!(named(&file), std::slice::from_ref(&hash), "the file names the picture");
    assert!(!kition_vector_format::is_package(&kition_vector_format::read(&file).unwrap().extra), "and leaves its bytes to the host");
    let (snapshot, blobs, version) = (doc.snapshot().unwrap(), doc.blobs().unwrap(), doc.version().unwrap());
    Kept { hash, file, snapshot, blobs, version, drawn: drawn(&doc) }
}

fn named(file: &[u8]) -> Vec<String> {
    kdm_model::file::named_assets(&kition_vector_format::read(file).unwrap().content).into_iter().collect()
}

fn drawn(doc: &VectorDocument) -> Vec<u8> {
    doc.render(0.0, 0.0, 1.0, doc.width(), doc.height()).unwrap()
}

#[test]
fn a_picture_that_is_not_at_hand_stays_named_and_shows_when_the_host_gives_it() {
    let kept = saved(41);
    let mut doc = VectorDocument::open(FILE, &kept.file).unwrap();
    assert!(drawn(&doc) != kept.drawn, "the control: the picture is not here");
    assert!(doc.save(None).unwrap() == kept.file, "saved unchanged, the same file");
    doc.execute("layer.new", json!({ "name": "Notes" })).unwrap();
    assert_eq!(named(&doc.save(None).unwrap()), std::slice::from_ref(&kept.hash), "an edit elsewhere leaves the picture named");

    doc.add_blobs(&kept.blobs).unwrap();
    assert!(drawn(&doc) == kept.drawn, "the picture shows once its bytes are here");
    assert_eq!(named(&doc.save(None).unwrap()), [kept.hash]);
}

#[test]
fn the_editor_opens_a_saved_drawing_with_the_pictures_its_host_kept() {
    let kept = saved(42);
    let mut doc = VectorDocument::open_with_kdm_state(FILE, &kept.file, &kept.snapshot, &kept.blobs).unwrap();
    assert!(drawn(&doc) == kept.drawn, "the same drawing");
    assert_eq!(doc.version().unwrap(), kept.version, "the same file wrote nothing to the KDM state");
    assert!(!doc.dirty());
    assert!(doc.save(None).unwrap() == kept.file);
}

/// An agent added a layer while the drawing was closed: the file wins, and its picture is the one the
/// host keeps with the KDM state.
#[test]
fn the_editor_opens_a_drawing_changed_since_with_the_pictures_its_host_kept() {
    let kept = saved(43);
    let changed = {
        let mut elsewhere = VectorDocument::open(FILE, &kept.file).unwrap();
        elsewhere.execute("layer.new", json!({ "name": "Notes" })).unwrap();
        elsewhere.save(None).unwrap()
    };
    let doc = VectorDocument::open_with_kdm_state(FILE, &changed, &kept.snapshot, &kept.blobs).unwrap();
    assert!(drawn(&doc) == kept.drawn);
    let file = doc.save(None).unwrap();
    assert!(file != kept.file, "the control: the file's layer is there");
    assert_eq!(named(&file), [kept.hash]);
}
