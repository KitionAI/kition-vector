//! The `.kvector` file (`kdm_model::file`): the shared container holding the replica's content,
//! asset references instead of bytes, a package carrying the bytes, the drawing alone, the same
//! bytes for the same drawing, round trips of rich and random drawings, and damaged files refused
//! without a panic.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use kdm_model::file::{Carry, Extras, decode, encode, encode_with, load, save};
use kition_kit::kdm::asset::sha256_hex;
use kition_vector_doc::{Document, ImageBlob, ImageObject, LinkInfo, Node, NodeKind, OpacityMask, Symbol};
use kition_vector_format::{Container, ContainerError, Meta, VECTOR, packed_assets, read, write};
use kition_vector_geom::Affine;
use kition_vector_testkit::fixtures;
use kition_vector_testkit::invariants::{check_document, check_native_roundtrip, check_native_roundtrip_exact, doc_json, json_approx_eq};
use kition_vector_testkit::strategies::arb_ops;
use proptest::prelude::*;
use serde_json::{Value, json};

fn rich_doc() -> Document {
    (*fixtures::rich_session().doc().unwrap().doc).clone()
}

fn image(d: &mut Document, key: &str, link: Option<LinkInfo>) -> Node {
    let id = d.alloc_id();
    let im = ImageObject { key: key.into(), width: 2, height: 2, xf: Affine::IDENTITY, link, placement: Default::default() };
    Node::new(id, NodeKind::Image(im))
}

fn place(d: &mut Document, n: Node) {
    let layer = d.layers[0].id;
    d.insert(Some(layer), 0, n).unwrap();
}

/// The asset hashes a file carries.
fn carried(bytes: &[u8]) -> BTreeSet<String> {
    packed_assets(&read(bytes).unwrap().extra).into_iter().map(|(hash, _)| hash).collect()
}

fn content(bytes: &[u8]) -> String {
    String::from_utf8(read(bytes).unwrap().content).unwrap()
}

#[test]
fn rich_document_round_trips_bit_exact() {
    let d = rich_doc();
    check_native_roundtrip(&d).unwrap();
    check_native_roundtrip_exact(&d).unwrap();
    let mut d = Document::new(126.862_915_010_152_39, 214.694_631_307_311_82);
    d.raster_effects_ppi = 0.1 + 0.2;
    check_native_roundtrip_exact(&d).unwrap();
}

/// The file is the shared container: `meta.json` names the drawing's format and kit and the
/// document its content holds, and the content is the replica's content.
#[test]
fn the_file_is_the_shared_container_of_the_content() {
    let bytes = save(&rich_doc());
    assert!(kition_vector_format::sniff(&bytes));
    let file = read(&bytes).unwrap();
    assert_eq!((file.meta.format.as_str(), file.meta.kit.as_str(), file.meta.kdm, file.meta.schema_version), ("kition.vector", "kit.vector", 1, 1));
    let text = content(&bytes);
    assert!(
        text.starts_with(&format!("{{\"kdm\":1,\"kit\":\"kit.vector\",\"docId\":\"{}\",\"schemaVersion\":1,\"objects\":{{\n", file.meta.doc_id)),
        "{}",
        &text[..120]
    );
    assert!(text.contains("\"$type\":\"Drawing\""));
}

/// The same drawing gives the same bytes; a file read once (a symbol's art takes the ids a read
/// gives it) saves to itself when opened and saved unchanged; another drawing has another document
/// id.
#[test]
fn the_same_drawing_saves_the_same_bytes() {
    let d = rich_doc();
    let (a, b) = (encode(&d, Carry::Nothing).unwrap(), encode(&d, Carry::Nothing).unwrap());
    assert!(a == b, "two saves of one drawing differ");
    let settled = encode(&load(&save(&d)).unwrap(), Carry::Nothing).unwrap();
    let again = encode(&load(&settled).unwrap(), Carry::Nothing).unwrap();
    assert!(again == settled, "opened and saved again, an unchanged drawing differs");
    let other = encode(&Document::new(10.0, 10.0), Carry::Nothing).unwrap();
    assert_ne!(read(&other).unwrap().meta.doc_id, read(&a).unwrap().meta.doc_id);
}

/// A file holds the drawing only: the three parts (and a package's assets), nothing of one
/// person's editing (view, open Layers rows, selection), no preview.
#[test]
fn a_file_holds_the_drawing_only() {
    let bytes = encode(&rich_doc(), Carry::Nothing).unwrap();
    assert!(read(&bytes).unwrap().extra.is_empty());
    let text = content(&bytes);
    for key in ["last_view", "lastView", "layers_open", "layersOpen", "\"preview\"", "\"selection\""] {
        assert!(!text.contains(key), "{key} in the file");
    }
    // An entry another program put in the file is written back as it came.
    let entries = vec![("notes/readme.txt".to_owned(), b"kept".to_vec())];
    let with = encode_with(&rich_doc(), Carry::Nothing, Extras { entries: &entries, profiles: None }).unwrap();
    let opened = decode(&with).unwrap();
    assert_eq!(opened.entries, entries);
    assert!(!opened.package);
}

/// The plain file names an image's bytes and holds none; a package carries them, and they read
/// back byte for byte. Opened again in this process, the plain file finds the bytes a drawing
/// still holds.
#[test]
fn images_are_asset_references_and_a_package_carries_their_bytes() {
    let mut d = Document::new(10.0, 10.0);
    let pixels = vec![1u8, 2, 3, 250, 0, 7];
    d.images.insert("k".into(), ImageBlob::new("image/png", pixels.clone()));
    let n = image(&mut d, "k", None);
    place(&mut d, n);
    let plain = encode(&d, Carry::Nothing).unwrap();
    assert!(read(&plain).unwrap().extra.is_empty(), "the plain file holds no bytes");
    assert!(content(&plain).contains(&format!("kition-asset:{}", sha256_hex(&pixels))), "the content names the bytes");
    let package = save(&d);
    assert_eq!(carried(&package), BTreeSet::from([sha256_hex(&pixels)]));
    let opened = decode(&package).unwrap();
    assert!(opened.package);
    assert_eq!(opened.document.images["k"].bytes.as_slice(), pixels.as_slice());
    assert_eq!(load(&plain).unwrap().images["k"].bytes.as_slice(), pixels.as_slice(), "recalled while `d` holds them");
}

/// Images nothing names are left out; those image objects, masks, symbols and foreign data name
/// are kept.
#[test]
fn unused_images_are_left_out() {
    let mut d = Document::new(100.0, 100.0);
    for (k, b) in [("used", &[1u8, 2][..]), ("unused", &[3, 4]), ("in symbol", &[5]), ("in brush", &[6]), ("in mask", &[7])] {
        d.images.insert(k.into(), ImageBlob::new("image/png", b.to_vec()));
    }
    let mut n = image(&mut d, "used", None);
    n.mask = Some(Box::new(OpacityMask::new(image(&mut d, "in mask", None), false)));
    place(&mut d, n);
    let art = image(&mut d, "in symbol", None);
    d.symbols.push(Symbol { uid: Default::default(), name: "S".into(), art: Arc::new(art) });
    d.unknown.insert("brushes".into(), json!([{"art": {"type": "image", "key": "in brush"}}]));
    let back = load(&save(&d)).unwrap();
    let keys: Vec<&str> = back.images.keys().map(String::as_str).collect();
    assert_eq!(keys, ["in brush", "in mask", "in symbol", "used"]);
    assert_eq!(back.images["used"].bytes.as_slice(), &[1, 2]);
}

/// A linked image's details round-trip; when only linked images show it, its preview travels in
/// a package without the file's own bytes and stands in for them until the file is read.
#[test]
fn linked_images_travel_as_their_preview() {
    let mut d = Document::new(100.0, 100.0);
    let link =
        LinkInfo { relative: Some("art/photo.jpg".into()), modified: Some(1_700_000_000_000), size: Some(4), ..LinkInfo::new("/work/art/photo.jpg") };
    let full = vec![1u8, 2, 3, 4];
    let preview = vec![0x89, b'P', b'N', b'G', 9, 9];
    d.images.insert("linked".into(), ImageBlob { proxy: Some(Arc::new(preview.clone())), ..ImageBlob::new("image/jpeg", full.clone()) });
    let n = image(&mut d, "linked", Some(link.clone()));
    place(&mut d, n);
    let left = BTreeSet::from([sha256_hex(&full)]);
    let bytes = encode(&d, Carry::Except(&left)).unwrap();
    assert_eq!(carried(&bytes), BTreeSet::from([sha256_hex(&preview)]), "the preview alone");
    let back = decode(&bytes).unwrap().document;
    let linked = &back.images["linked"];
    assert_eq!((linked.bytes.as_slice(), linked.is_proxy()), (preview.as_slice(), true), "the preview stands in until the file is read");
    let mut links = vec![];
    back.visit_images(|_, im| links.push(im.link.clone()));
    assert_eq!(links, [Some(link)]);
    // Everything: the file's own bytes too.
    assert_eq!(carried(&encode(&d, Carry::Everything).unwrap()), BTreeSet::from([sha256_hex(&preview), sha256_hex(&full)]));
    // A package by default: the preview in the file's place.
    assert_eq!(carried(&save(&d)), BTreeSet::from([sha256_hex(&preview)]));
}

/// A link to a graphic style the drawing lacks (a file damaged elsewhere) survives a save and an
/// open, so the check that reports it still sees it.
#[test]
fn a_link_to_a_missing_graphic_style_survives() {
    let mut d = Document::new(100.0, 100.0);
    let id = d.alloc_id();
    let mut n = Node::path(
        id,
        kition_vector_geom::shapes::rectangle(kition_vector_geom::Rect::new(0.0, 0.0, 10.0, 10.0)),
        kition_vector_doc::Appearance::default_art(),
    );
    n.graphic_style = Some(77);
    place(&mut d, n);
    let back = load(&save(&d)).unwrap();
    assert_eq!(back.node(id).unwrap().graphic_style, Some(77));
    let again = load(&encode(&back, Carry::Nothing).unwrap()).unwrap();
    assert_eq!(again.node(id).unwrap().graphic_style, Some(77));
}

/// Keys a newer version wrote (`Document::extra`) and foreign data (`Document::unknown`) are kept.
#[test]
fn keys_from_newer_versions_and_foreign_data_round_trip() {
    let mut d = rich_doc();
    d.extra.insert("futureFeature".into(), json!({"a": [1, 2, 3], "b": "x"}));
    d.unknown.insert("foreign".into(), json!({"a": [1, 2, 3]}));
    let back = load(&save(&d)).unwrap();
    assert_eq!(back.extra["futureFeature"], d.extra["futureFeature"]);
    assert_eq!(back.unknown["foreign"]["a"], json!([1, 2, 3]));
    check_native_roundtrip(&d).unwrap();
}

/// Embedded profiles: the content names them, a package carries their ICC files, and they read
/// back; asked for none, the drawing names none.
#[test]
fn embedded_profiles_are_named_and_carried() {
    let d = Document::new(10.0, 10.0);
    let icc = b"an icc profile".to_vec();
    let profiles = BTreeMap::from([("Studio RGB".to_owned(), icc.clone())]);
    let bytes = encode_with(&d, Carry::Everything, Extras { entries: &[], profiles: Some(&profiles) }).unwrap();
    assert!(carried(&bytes).contains(&sha256_hex(&icc)));
    let opened = decode(&bytes).unwrap();
    assert_eq!(opened.profiles, profiles);
    let none = encode_with(&opened.document, Carry::Everything, Extras { entries: &[], profiles: Some(&BTreeMap::new()) }).unwrap();
    assert!(decode(&none).unwrap().document.embedded_profiles.is_empty());
}

/// Refused, opening nothing: bytes that are not a drawing's file, another format's, a `meta.json`
/// naming another document than the content, content that is not the KDM's.
#[test]
fn files_that_are_not_a_drawings_are_refused() {
    let code = |bytes: &[u8]| decode(bytes).unwrap_err().to_string();
    assert!(code(b"{\"format\":\"kvector\",\"version\":1,\"document\":{}}").starts_with("not-a-vector"));
    let bytes = save(&Document::new(10.0, 10.0));
    let parts = read(&bytes).unwrap();
    let other = kition_vector_format::Format { name: "kition.other", ..VECTOR }.write(&parts).unwrap();
    assert!(code(&other).starts_with("not-a-vector"), "{}", code(&other));
    let renamed =
        write(&Container { meta: Meta { doc_id: "0193a5c4-0000-7000-8000-000000000001".into(), ..parts.meta.clone() }, ..parts.clone() }).unwrap();
    assert!(code(&renamed).starts_with("damaged"), "{}", code(&renamed));
    let junk = write(&Container { content: b"{}".to_vec(), ..parts.clone() }).unwrap();
    assert!(code(&junk).starts_with("damaged"), "{}", code(&junk));
    assert!(matches!(read(&bytes[..bytes.len() / 2]), Err(ContainerError::Damaged(_) | ContainerError::NotOurs { .. })));
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 48, failure_persistence: None, ..ProptestConfig::default() })]

    /// Arbitrary bytes are refused (or, if they happen to read, give a valid drawing): never a panic.
    #[test]
    fn garbage_never_panics(bytes in prop::collection::vec(any::<u8>(), 0..512)) {
        if let Ok(d) = load(&bytes) {
            check_document(&d).map_err(TestCaseError::fail)?;
        }
    }

    /// Flipped bytes and cuts in a file never panic the reader.
    #[test]
    fn mutated_files_never_panic(cut in 0usize..4000, flips in prop::collection::vec((0usize..4000, any::<u8>()), 0..8)) {
        let mut bytes = save(&rich_doc());
        for (i, b) in flips {
            let n = bytes.len();
            bytes[i % n] = b;
        }
        bytes.truncate(cut.min(bytes.len()));
        let _ = load(&bytes);
    }

    /// Drawings made by random editing survive save and load (numbers to 1e-12), as the plain
    /// file and as a package.
    #[test]
    fn random_documents_round_trip(ops in arb_ops(5..30)) {
        let mut s = fixtures::session();
        for op in &ops {
            let _ = op.apply(&mut s);
        }
        let d = s.doc().unwrap().doc.clone();
        check_native_roundtrip(&d).map_err(TestCaseError::fail)?;
        let a: Value = doc_json(&load(&save(&d)).unwrap());
        let b: Value = doc_json(&load(&encode(&d, Carry::Nothing).unwrap()).unwrap());
        prop_assert!(json_approx_eq(&a, &b, 1e-12));
    }
}
