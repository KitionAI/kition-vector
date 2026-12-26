//! The `.kvector` file (`kdm_model::file`): the shared container holding the KDM state's content,
//! asset references instead of bytes, a package carrying the bytes, the drawing alone, the same
//! bytes for the same drawing, round trips of rich and random drawings, and damaged files refused
//! without a panic.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use kdm_model::file::{Carry, Extras, decode, encode, encode_with, forge, load, save};
use kdm_model::{file_form, normalize};
use kition_kit::kdm::asset::sha256_hex;
use kition_vector_doc::{
    Appearance, CharStyle, Composer, Document, ExportAsset, Guide, ImageBlob, ImageObject, LinkInfo, Node, NodeId, NodeKind, OpacityMask,
    SavedSelection, Symbol, TextObject, TextRun,
};
use kition_vector_format::{Container, ContainerError, Meta, VECTOR, packed_assets, read, write};
use kition_vector_geom::{Affine, Point, Rect, shapes};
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

/// A rectangle path with id `id`.
fn shape(id: NodeId) -> Node {
    Node::path(id, shapes::rectangle(Rect::new(0.0, 0.0, 10.0, 10.0)), Appearance::default_art())
}

/// The `Image` object of the content of `bytes` whose key is `key`.
fn image_object(bytes: &[u8], key: &str) -> Value {
    let v: Value = serde_json::from_str(&content(bytes)).unwrap();
    v["objects"].as_object().unwrap().values().find(|o| o["$type"] == "Image" && o["key"] == key).cloned().unwrap_or_else(|| panic!("no image {key}"))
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
/// document its content holds, and the content is the KDM state's content.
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
    #![proptest_config(ProptestConfig { cases: 128, failure_persistence: None, ..ProptestConfig::default() })]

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

    /// Flipped bytes and cuts in a file carrying ICC profiles (one of them empty) never panic the
    /// reader; what reads is a valid drawing.
    #[test]
    fn mutated_files_with_profiles_never_panic(cut in 0usize..3000, flips in prop::collection::vec((0usize..3000, any::<u8>()), 0..8)) {
        let profiles = BTreeMap::from([("Studio RGB".to_owned(), vec![1u8, 2, 3]), ("Press".to_owned(), Vec::new())]);
        let mut bytes = encode_with(&Document::new(100.0, 100.0), Carry::Everything, Extras { entries: &[], profiles: Some(&profiles) }).unwrap();
        for (i, b) in flips {
            let n = bytes.len();
            bytes[i % n] = b;
        }
        bytes.truncate(cut.min(bytes.len()));
        if let Ok(opened) = decode(&bytes) {
            check_document(&opened.document).map_err(TestCaseError::fail)?;
        }
    }

    /// Drawings made by random editing survive save and load (numbers to 1e-12, ids and
    /// references exactly), as the plain file and as a package, which read to the same drawing.
    #[test]
    fn random_documents_round_trip(ops in arb_ops(5..40)) {
        let mut s = fixtures::session();
        for op in &ops {
            let _ = op.apply(&mut s);
        }
        let d = s.doc().unwrap().doc.clone();
        check_native_roundtrip(&d).map_err(TestCaseError::fail)?;
        let a: Value = doc_json(&load(&save(&d)).unwrap());
        let b: Value = doc_json(&load(&encode(&d, Carry::Nothing).unwrap()).unwrap());
        prop_assert_eq!(a, b);
    }

    /// An image's bytes (none at all included) come back exactly under a key holding quotes,
    /// backslashes and spaces, from a package and from the plain file.
    #[test]
    fn image_bytes_round_trip(data in prop::collection::vec(any::<u8>(), 0..2000), key in "[a-z \"\\\\]{1,8}") {
        let mut d = Document::new(10.0, 10.0);
        d.images.insert(key.clone(), ImageBlob::new("image/png", data.clone()));
        let n = image(&mut d, &key, None);
        place(&mut d, n);
        for bytes in [save(&d), encode(&d, Carry::Nothing).unwrap()] {
            let back = load(&bytes).map_err(|e| TestCaseError::fail(e.to_string()))?;
            prop_assert_eq!(back.images.get(&key).map(|b| b.bytes.as_ref().clone()), Some(data.clone()));
            let mut keys = vec![];
            back.visit_images(|_, im| keys.push(im.key.clone()));
            prop_assert_eq!(keys, vec![key.clone()]);
        }
    }
}

/// The comparison a round trip uses ([`file_form`]) sees what an id-blind one ([`normalize`])
/// does not: another id for an object, a reference to another object, a reference dropped.
#[test]
fn the_file_form_sees_ids_and_references() {
    let drawing = |first: u64, second: u64, saved: &[u64]| {
        let mut d = Document::new(100.0, 100.0);
        for id in [first, second] {
            place(&mut d, shape(NodeId(id)));
        }
        d.saved_selections.push(SavedSelection { name: "Saved".into(), objects: saved.iter().copied().map(NodeId).collect() });
        d.fix_next_id();
        d
    };
    let d = drawing(5, 6, &[5]);
    assert_eq!(file_form(&d), file_form(&d.clone()));
    let renumbered = drawing(7, 8, &[7]);
    assert_eq!(normalize(&renumbered), normalize(&d), "the same content to an id-blind comparison");
    assert_ne!(file_form(&renumbered), file_form(&d), "another id");
    assert_ne!(file_form(&drawing(5, 6, &[6])), file_form(&d), "a reference to another object");
    assert_ne!(file_form(&drawing(5, 6, &[])), file_form(&d), "a reference dropped");
    check_native_roundtrip_exact(&d).unwrap();
    let back = load(&save(&d)).unwrap();
    assert_eq!(fixtures::all_ids(&back), fixtures::all_ids(&d), "every object keeps its id");
    assert_eq!(back.saved_selections[0].objects, [NodeId(5)]);
}

/// What [`file_form`] puts in the form a read gives it is what a file changes by design: a
/// symbol's art numbered by the read, graphic styles numbered by position (links following),
/// references to nothing left out, the id counter the read's, neighbouring runs of one look
/// merged, whole doubles as integers. Everything else (the objects' own ids) is kept.
#[test]
fn a_file_changes_only_what_it_changes_by_design() {
    let mut d = Document::new(100.0, 100.0);
    let layer = d.layers[0].id;
    // A symbol whose art has ids of its own.
    let art = Node::group(NodeId(50), vec![std::sync::Arc::new(shape(NodeId(51)))]);
    d.symbols.push(Symbol { uid: Default::default(), name: "S".into(), art: std::sync::Arc::new(art) });
    // Graphic styles numbered out of order (7, 5, ...), an object linked to the second.
    assert!(d.graphic_styles.len() >= 2, "a new drawing has graphic styles");
    assert!(d.graphic_styles.len() <= 6);
    for (g, id) in d.graphic_styles.iter_mut().zip([7, 5, 12, 13, 14, 15]) {
        g.id = id;
    }
    let linked = d.alloc_id();
    let mut n = shape(linked);
    n.graphic_style = Some(5);
    place(&mut d, n);
    // A type object of two runs with one look.
    let text = d.alloc_id();
    let mut t = TextObject::point(Point::new(10.0, 10.0), "ab", CharStyle::default());
    t.runs.push(TextRun::new("cd", CharStyle::default()));
    place(&mut d, Node::new(text, NodeKind::Text(Box::new(t))));
    // References to an object the drawing lacks.
    let missing = NodeId(999);
    d.saved_selections.push(SavedSelection { name: "Saved".into(), objects: vec![linked, missing] });
    let asset = d.alloc_id().0;
    d.assets.push(ExportAsset { id: asset, name: "Asset".into(), nodes: vec![linked, missing] });
    d.guides.push(Guide { vertical: true, pos: 5.0, artboard: None, layer: Some(layer) });
    d.guides.push(Guide { vertical: true, pos: 7.0, artboard: None, layer: Some(missing) });
    // A whole double in foreign data, and ids the counter gave nothing.
    d.unknown.insert("angle".into(), json!(45.0));
    d.alloc_id();
    d.alloc_id();
    let max = fixtures::all_ids(&d).into_iter().map(|NodeId(i)| i).chain([asset]).max().unwrap();
    assert!(d.peek_next_id() > max + 1);

    let back = load(&save(&d)).unwrap();
    assert_eq!(file_form(&back), file_form(&d));
    assert_ne!(doc_json(&back), doc_json(&d), "the read differs from the drawing, as listed below");
    // Kept: every object's own id.
    assert_eq!(fixtures::all_ids(&back), fixtures::all_ids(&d));
    assert_eq!(back.assets[0].id, asset);
    // The symbol's art is numbered by the read.
    assert_eq!((back.symbols[0].art.id, back.symbols[0].art.children().unwrap()[0].id), (NodeId(1), NodeId(2)));
    // Graphic styles by position, the link following.
    assert_eq!((back.graphic_styles[0].id, back.graphic_styles[1].id), (1, 2));
    assert_eq!(back.node(linked).unwrap().graphic_style, Some(2));
    // References to nothing are left out.
    assert_eq!(back.saved_selections[0].objects, [linked]);
    assert_eq!(back.assets[0].nodes, [linked]);
    assert_eq!(back.guides, [Guide { vertical: true, pos: 5.0, artboard: None, layer: Some(layer) }]);
    // The counter is the one after the ids read.
    assert_eq!(back.peek_next_id(), max + 1);
    // One run for the two of one look.
    let NodeKind::Text(t) = &back.node(text).unwrap().kind else { panic!("type") };
    assert_eq!(t.runs.iter().map(|r| r.text.as_str()).collect::<Vec<_>>(), ["abcd"]);
    // A whole double as an integer.
    assert!(back.unknown["angle"].is_u64() && back.unknown["angle"] == json!(45));
}

/// Saved selections come from the file: none are written when there are none, and a hostile list
/// is cut down to what the Select menu can list, with names that fit and ids the drawing has.
#[test]
fn saved_selections_from_a_file_are_tidied() {
    let d = rich_doc();
    let bytes = save(&d);
    assert!(!content(&bytes).contains("savedSelections"), "nothing written when there are none");
    assert!(load(&bytes).unwrap().saved_selections.is_empty());
    let id = fixtures::all_ids(&d).into_iter().next().unwrap();
    let file = forge(&d, |ids| {
        let real = Value::String(ids.node(id).unwrap().as_str().to_owned());
        let mut list = vec![
            json!({"name": format!("  {}  ", "x".repeat(1000)), "objects": [real.clone(), "node-missing", real.clone()]}),
            json!({"name": "   ", "objects": [real.clone()]}),
            json!({"name": "Dup", "objects": []}),
            json!({"name": "Dup", "objects": [real.clone()]}),
        ];
        list.extend((0..100).map(|i| json!({"name": format!("S{i}"), "objects": [real.clone()]})));
        vec![("savedSelections".into(), Value::Array(list))]
    })
    .unwrap();
    let back = load(&file).unwrap();
    let saved = &back.saved_selections;
    assert_eq!(saved.len(), SavedSelection::MAX);
    assert_eq!(saved[0].name, "x".repeat(SavedSelection::MAX_NAME));
    assert_eq!(saved[0].objects, vec![id], "a missing id is dropped, a repeated one kept once");
    assert_eq!((saved[1].name.as_str(), saved[1].objects.len()), ("Dup", 0), "blank names go, the first of a name stays");
    assert_eq!(saved[2].name, "S0");
    // What loads saves and loads again unchanged.
    assert_eq!(&load(&save(&back)).unwrap().saved_selections, saved);
    // Junk in the member is refused, not a crash.
    let junk = forge(&d, |_| vec![("savedSelections".into(), json!([{"name": 5, "objects": "x"}]))]).unwrap();
    assert!(load(&junk).is_err());
}

/// Damaged image data is refused (`damaged`): a package whose asset is not the bytes its name
/// hashes. Bytes that are not there are no damage: a package lacking an image's opens with the
/// others, and a plain file lacks them by design (the host keeps them).
#[test]
fn damaged_image_data_is_refused() {
    let mut d = Document::new(10.0, 10.0);
    let (k, j) = (vec![1u8, 2, 3, 4], vec![5u8, 6]);
    d.images.insert("k".into(), ImageBlob::new("image/png", k.clone()));
    d.images.insert("j".into(), ImageBlob::new("image/png", j.clone()));
    for key in ["k", "j"] {
        let n = image(&mut d, key, None);
        place(&mut d, n);
    }
    let parts = read(&save(&d)).unwrap();
    assert_eq!(carried(&write(&parts).unwrap()).len(), 2);
    let code = |extra: Vec<(String, Vec<u8>)>| decode(&write(&Container { extra, ..parts.clone() }).unwrap()).map(|_| ()).map_err(|e| e.to_string());
    let entry = |bytes: &[u8], of: &[u8]| (format!("assets/{}", sha256_hex(of)), bytes.to_vec());
    assert!(code(vec![entry(&j, &j), entry(&k, &k)]).is_ok());
    let wrong = code(vec![entry(&j, &j), entry(&[9, 9, 9], &k)]).unwrap_err();
    assert!(wrong.starts_with("damaged"), "wrong bytes: {wrong}");
    assert!(code(vec![entry(&j, &j)]).is_ok(), "a missing image");
    assert!(code(Vec::new()).is_ok(), "a plain file");
}

/// A package that lacks the bytes of one image opens with the others: that image is only named, and
/// a save names it again beside the ones it carries.
#[test]
fn a_package_that_lacks_an_image_opens_and_keeps_naming_it() {
    let mut d = Document::new(10.0, 10.0);
    let (lost, kept) = (b"the bytes a package lost".to_vec(), b"the bytes it has".to_vec());
    for (key, bytes) in [("lost", &lost), ("kept", &kept)] {
        d.images.insert(key.into(), ImageBlob::new("image/png", bytes.clone()));
        let n = image(&mut d, key, None);
        place(&mut d, n);
    }
    let whole = save(&d);
    drop(d);
    let parts = read(&whole).unwrap();
    let extra = parts.extra.iter().filter(|(name, _)| !name.ends_with(&sha256_hex(&lost))).cloned().collect();
    let opened = decode(&write(&Container { extra, ..parts.clone() }).unwrap()).unwrap();
    assert!(opened.package);
    assert!(opened.document.images["lost"].is_elsewhere(), "named, its bytes not here");
    assert_eq!(*opened.document.images["kept"].bytes, kept);
    let again = encode(&opened.document, Carry::Everything).unwrap();
    assert_eq!(content(&again), content(&whole), "both images are still named");
    assert_eq!(carried(&again), BTreeSet::from([sha256_hex(&kept)]));
}

/// A package that lacks an image it has a preview of shows the preview, and a save goes on naming the
/// image itself beside the preview: the drawing finds it again when the bytes are back.
#[test]
fn a_preview_that_stands_in_does_not_take_the_images_place_in_the_file() {
    let (full, preview) = (vec![0xffu8, 0xd8, 5, 6, 7], vec![0x89u8, b'P', b'N', b'G', 8]);
    let mut d = Document::new(10.0, 10.0);
    d.images.insert("both".into(), ImageBlob { proxy: Some(Arc::new(preview.clone())), ..ImageBlob::new("image/jpeg", full.clone()) });
    for link in [Some(LinkInfo::new("/work/b.jpg")), None] {
        let n = image(&mut d, "both", link);
        place(&mut d, n);
    }
    let whole = save(&d);
    drop(d);
    let parts = read(&whole).unwrap();
    let extra = parts.extra.iter().filter(|(name, _)| !name.ends_with(&sha256_hex(&full))).cloned().collect();
    let opened = decode(&write(&Container { extra, ..parts.clone() }).unwrap()).unwrap();
    let shown = &opened.document.images["both"];
    assert_eq!((shown.bytes.as_slice(), shown.is_proxy()), (preview.as_slice(), true), "the preview shows meanwhile");
    let again = encode(&opened.document, Carry::Everything).unwrap();
    assert_eq!(content(&again), content(&whole), "the image and its preview are still named");
    assert_eq!(carried(&again), BTreeSet::from([sha256_hex(&preview)]));
    let mut back = read(&again).unwrap();
    back.extra.extend(parts.extra.iter().filter(|(name, _)| name.ends_with(&sha256_hex(&full))).cloned());
    let found = load(&write(&back).unwrap()).unwrap();
    assert_eq!((found.images["both"].bytes.as_slice(), found.images["both"].is_proxy()), (full.as_slice(), false));
}

/// Linked images: one only linked images show travels as its preview (of its own type), one an
/// embedded image shows too or that has no preview as its full bytes; saved again without the
/// linked file read, the preview stays the preview; Include Linked Files with only the preview
/// loaded (the file was never found) writes the preview, marked as one.
#[test]
fn linked_images_save_their_preview_where_only_links_show_them() {
    let mut d = Document::new(100.0, 100.0);
    let blob =
        |full: &[u8], proxy: Option<&[u8]>| ImageBlob { proxy: proxy.map(|p| Arc::new(p.to_vec())), ..ImageBlob::new("image/jpeg", full.to_vec()) };
    let (full, preview) = (vec![0xffu8, 0xd8, 1, 2, 3, 4], vec![0x89u8, b'P', b'N', b'G', 9, 9]);
    let (both, both_preview, small) = (vec![0xffu8, 0xd8, 5, 6, 7], vec![0x89u8, b'P', b'N', b'G', 8], vec![0xffu8, 0xd8, 4, 4]);
    d.images.insert("linked".into(), blob(&full, Some(preview.as_slice())));
    d.images.insert("both".into(), blob(&both, Some(both_preview.as_slice())));
    d.images.insert("small".into(), blob(&small, None));
    for (key, link) in [
        ("linked", Some(LinkInfo::new("/work/a.jpg"))),
        ("both", Some(LinkInfo::new("/work/b.jpg"))),
        ("both", None),
        ("small", Some(LinkInfo::new("/work/s.jpg"))),
    ] {
        let n = image(&mut d, key, link);
        place(&mut d, n);
    }
    let bytes = save(&d);
    let has = carried(&bytes);
    assert!(has.contains(&sha256_hex(&preview)) && !has.contains(&sha256_hex(&full)), "only linked images show it: the preview");
    assert!(has.contains(&sha256_hex(&both)), "an embedded image shows it too: the full bytes");
    assert!(has.contains(&sha256_hex(&small)), "no preview: the full bytes");
    let linked = image_object(&bytes, "linked");
    assert_eq!((linked["mime"].as_str(), linked["blob"]["mime"].as_str()), (Some("image/jpeg"), Some("image/jpeg")));
    assert_eq!(linked["proxy"]["mime"].as_str(), Some("image/png"), "the preview is of its own type");
    let back = load(&bytes).unwrap();
    let shown = &back.images["linked"];
    assert_eq!((shown.bytes.as_slice(), shown.is_proxy()), (preview.as_slice(), true), "the preview stands in until the file is read");
    assert_eq!((back.images["both"].bytes.as_slice(), back.images["both"].is_proxy()), (both.as_slice(), false));
    assert_eq!(back.images["small"].bytes.as_slice(), small.as_slice());
    // Saved again without the linked file read: the preview stays the preview, of its own type.
    let again = save(&back);
    assert_eq!(carried(&again), has.iter().filter(|h| **h != sha256_hex(&full)).cloned().collect::<BTreeSet<_>>());
    let linked = image_object(&again, "linked");
    assert_eq!(linked["proxy"]["asset"], json!(format!("kition-asset:{}", sha256_hex(&preview))));
    assert_eq!(linked["proxy"]["mime"].as_str(), Some("image/png"), "the preview is of its own type");
    let reopened = load(&again).unwrap();
    let shown = &reopened.images["linked"];
    assert_eq!((shown.bytes.as_slice(), shown.is_proxy()), (preview.as_slice(), true));
    // Include Linked Files (everything) with only the preview loaded: the preview, marked as one.
    let mut missing = Document::new(100.0, 100.0);
    let loaded = Arc::new(preview.clone());
    missing.images.insert("k".into(), ImageBlob { mime: "image/png".into(), bytes: loaded.clone(), proxy: Some(loaded), stored: Default::default() });
    let n = image(&mut missing, "k", Some(LinkInfo::new("/art/photo.png")));
    place(&mut missing, n);
    let out = encode(&missing, Carry::Everything).unwrap();
    assert_eq!(carried(&out), BTreeSet::from([sha256_hex(&preview)]));
    assert_eq!(image_object(&out, "k")["proxy"]["asset"], json!(format!("kition-asset:{}", sha256_hex(&preview))));
    let reopened = load(&out).unwrap();
    let shown = &reopened.images["k"];
    assert_eq!((shown.bytes.as_slice(), shown.is_proxy()), (preview.as_slice(), true));
}

/// The paragraph composer: Single-line is written as a mark of its text and reads back; the
/// default (Every-line) is not written.
#[test]
fn the_default_composer_is_not_written() {
    let d = rich_doc();
    let composers = |d: &Document| {
        let mut v = vec![];
        d.walk(|n| {
            if let NodeKind::Text(t) = &n.kind {
                v.push(t.para.composer);
            }
        });
        v
    };
    // The point type set to Single-line comes first; the fixture's other type keeps the default.
    let c = composers(&d);
    assert!(c.len() > 1 && c[0] == Composer::SingleLine && c[1..].iter().all(|c| *c == Composer::EveryLine), "{c:?}");
    let bytes = save(&d);
    let text = content(&bytes);
    assert!(text.contains("\"paragraphComposer\":\"singleLine\""));
    assert!(!text.contains("everyLine"), "the default isn't written");
    assert_eq!(composers(&load(&bytes).unwrap()), c);
    let mut every = Document::new(100.0, 100.0);
    let id = every.alloc_id();
    place(&mut every, Node::new(id, NodeKind::Text(Box::new(TextObject::point(Point::new(10.0, 10.0), "Hi", CharStyle::default())))));
    assert!(!content(&save(&every)).contains("paragraphComposer"), "Every-line text has no composer mark");
}

/// The comparison of drawings with a tolerance holds for a drawing and itself at none, and tells
/// two drawings apart.
#[test]
fn approx_equal_documents_compare_equal() {
    let d = rich_doc();
    assert!(json_approx_eq(&doc_json(&d), &doc_json(&d), 0.0));
    let mut other = d.clone();
    other.raster_effects_ppi += 1.0;
    assert!(!json_approx_eq(&doc_json(&other), &doc_json(&d), 1e-12));
}
