//! `template.instantiate` (`KitTemplates 1.0`, the kits' engine row of section 12) on the vector
//! kit, as a host calls it: kition-headless's conformance check (`template_ready`) with sample
//! drawings. A drawing's file holds no Kition id of its own (the kit makes a KDM state under a new
//! id each time it opens one), so a new drawing made from a template is a fork with the same
//! bytes; the comment threads a `.kvector` keeps in its content, or an `.svg` in its editing data,
//! are left out by default and kept on request (TI4, TI5), every other byte of the SVG as it is; a
//! template that shows an attachment (`kition-asset:<sha256>`) comes as a package of its objects
//! and the new drawing keeps them (TA1 to TA4); a file of another format and a package of another
//! kit's document are refused, and an existing target is never replaced (TI6). The editor's own
//! steps (`VectorDocument::fork_file` and `instantiate_format`) are checked on the same samples
//! (`check_with_page`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

mod given_fonts;

use kition_headless::template_ready::{self, Object, Page, Template, TemplateProbe};
use kition_headless::{FileIdentity, Headless, KitInfo};
use kition_kit::KitDocument;
use kition_kit::session::sha256_hex;
use kition_vector_kit::VectorDocument;
use serde_json::json;

const MANIFEST: &str = include_str!("../../../kit.json");

/// A 1x1 PNG: the logo a letterhead shows.
const LOGO: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01,
    0x08, 0x06, 0x00, 0x00, 0x00, 0x1f, 0x15, 0xc4, 0x89, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0xf8, 0xcf, 0xc0, 0xf0,
    0x1f, 0x00, 0x05, 0x00, 0x01, 0xff, 0x89, 0x99, 0x3d, 0x1d, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
];

/// The comments a drawing holds: `Comment` objects in a `.kvector`'s content or in an SVG's
/// editing data.
struct Probe;

impl TemplateProbe for Probe {
    fn comments(&self, file: &[u8], _format: &str) -> Result<usize, String> {
        let Some(drawing) = kdm_model::template::drawing_file(file) else { return Ok(0) };
        let kdm_state = kdm_model::file::kdm_state_of(&drawing).ok_or("the drawing does not read")?;
        Ok(kdm_state.objects_of_type(kition_kit::kdm::comment::COMMENT_TYPE).len())
    }
}

/// A badge: a rectangle and a word, saved as `name` (`.kvector`, or an `.svg` with its editing data).
fn badge(name: &str) -> VectorDocument {
    let mut doc = VectorDocument::create(name, 400, 300).unwrap();
    doc.execute("shape.rectangle", json!({"x": 20, "y": 20, "width": 160, "height": 60})).unwrap();
    doc.execute("text.add", json!({"x": 30, "y": 60, "text": "Name"})).unwrap();
    doc
}

/// `name`'s badge with one comment on its rectangle.
fn reviewed(name: &str) -> Vec<u8> {
    let mut doc = VectorDocument::create(name, 400, 300).unwrap();
    let rect = doc.execute("shape.rectangle", json!({"x": 20, "y": 20, "width": 160, "height": 60})).unwrap()["id"].as_u64().unwrap();
    doc.execute("comment.add", json!({"anchor": {"ids": [format!("shape:{rect}")]}, "body": "Put the guest's name here."})).unwrap();
    doc.save(Some(name)).unwrap()
}

/// A letterhead that shows the logo, an attachment the workspace keeps (the plain file names it).
fn letterhead() -> Vec<u8> {
    let mut doc = VectorDocument::create("Letterhead.kvector", 400, 300).unwrap();
    doc.execute("file.place", json!({"name": "logo.png", "dataBase64": kition_vector_format::base64_encode(LOGO)})).unwrap();
    doc.save(Some("Letterhead.kvector")).unwrap()
}

#[test]
fn drawings_instantiate_as_templates_by_the_rules() {
    given_fonts::give();
    let hash = sha256_hex(LOGO);
    let letterhead = letterhead();
    assert!(kdm_model::file::content_text(&letterhead).contains(&hash), "the letterhead names the logo");
    let logo = Object { bytes: LOGO.to_vec(), mime: "image/png".into() };
    let templates = [
        Template::new("badge.kvector", badge("badge.kvector").save(Some("badge.kvector")).unwrap()),
        Template::new("review.kvector", reviewed("review.kvector")).comments(1),
        Template::new("letterhead.kvector", letterhead).objects([(hash, logo)]),
        Template::new("badge.svg", badge("badge.svg").save(Some("badge.svg")).unwrap()),
        Template::new("review.svg", reviewed("review.svg")).comments(1),
    ];
    let kit = || {
        let info = KitInfo::from_manifest(MANIFEST, &["file.export", "image.place"], kition_vector_kit::EDITOR_STATE).unwrap();
        Headless::<VectorDocument>::with_kdm_state_port(info).with_comment_members().with_file_identity(FileIdentity::NotEmbedded)
    };
    if let Err(failures) = template_ready::check_with_page(MANIFEST, &templates, &Probe, Page::of::<VectorDocument>(), kit) {
        panic!("template.instantiate breaks the rules:\n{}", failures.join("\n"));
    }
}
