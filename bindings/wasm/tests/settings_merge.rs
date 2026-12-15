//! issue-settings-keys on the editor's own path: a drawing open in a session takes another
//! program's save of the file (`KitDocument::reconcile_reread`), which changed one setting of a
//! settings group; the session then writes another setting of the same group. The saved file
//! keeps both: Document Setup's bleed beside the language and the units, one raster effects
//! option beside another, one print option beside another, the tiling origin beside the copies.
//! (The agent's tools no longer run these commands, decision 2026-12-11: this asserts the merge
//! the agent-path tests in `bindings/headless/tests/settings_keys.rs` asserted before.)
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use kition_kit::KitDocument;
use kition_vector_kit::VectorDocument;
use serde_json::{Value, json};

const FILE: &str = "Settings.kvector";

fn drawing() -> Vec<u8> {
    let mut doc = VectorDocument::create(FILE, 800, 600).unwrap();
    doc.execute("shape.rectangle", json!({"x": 20, "y": 20, "width": 20, "height": 20})).unwrap();
    doc.save(None).unwrap()
}

/// The session's `mine` after another program's `theirs`; `query` on the saved file.
fn both_kept(what: &str, theirs: (&str, Value), mine: (&str, Value), query: &str, check: impl Fn(&Value) -> bool) {
    let file = drawing();
    let mut session = VectorDocument::open(FILE, &file).unwrap();
    let mut other = VectorDocument::open(FILE, &file).unwrap();
    other.execute(theirs.0, theirs.1).unwrap_or_else(|e| panic!("{what}: theirs: {e}"));
    let fresh = VectorDocument::open(FILE, &other.save(None).unwrap()).unwrap();
    assert_eq!(session.reconcile_reread(&fresh), Ok(true), "{what}: the session takes the other program's save");
    session.execute(mine.0, mine.1).unwrap_or_else(|e| panic!("{what}: mine: {e}"));
    let mut saved = VectorDocument::open(FILE, &session.save(None).unwrap()).unwrap();
    let got = saved.execute(query, json!({})).unwrap();
    assert!(check(&got), "{what}: the saved file lost a change: {got}");
}

#[test]
fn document_setup_bleed_beside_their_language() {
    both_kept(
        "file.setup bleed after their language",
        ("file.setup", json!({"language": "de-DE"})),
        ("file.setup", json!({"bleed": 9})),
        "file.setup",
        |v| v["language"] == "de-DE" && v["bleed"]["top"] == 9.0,
    );
}

#[test]
fn document_setup_bleed_beside_their_units() {
    both_kept(
        "file.setup bleed after their units",
        ("file.setup", json!({"units": "millimeters"})),
        ("file.setup", json!({"bleed": 9})),
        "file.setup",
        |v| v["units"] == "millimeters" && v["bleed"]["top"] == 9.0,
    );
}

#[test]
fn raster_effects_anti_alias_beside_their_clipping_mask() {
    both_kept(
        "file.rasterEffectsSettings antiAlias after their clippingMask",
        ("file.rasterEffectsSettings", json!({"clippingMask": true})),
        ("file.rasterEffectsSettings", json!({"antiAlias": false})),
        "file.rasterEffectsSettings",
        |v| v["clippingMask"] == true && v["antiAlias"] == false,
    );
}

#[test]
fn print_setup_collate_beside_their_copies() {
    both_kept(
        "print.setup collate after their copies",
        ("print.setup", json!({"settings": {"copies": 3}})),
        ("print.setup", json!({"settings": {"collate": false}})),
        "print.setup",
        |v| v["settings"]["copies"] == 3 && v["settings"]["collate"] == false,
    );
}

#[test]
fn print_tiling_origin_beside_their_copies() {
    both_kept(
        "print.tiling.set after their copies",
        ("print.setup", json!({"settings": {"copies": 3}})),
        ("print.tiling.set", json!({"origin": [30, 30]})),
        "print.setup",
        |v| v["settings"]["copies"] == 3 && v["settings"]["tileOrigin"]["placed"] == true,
    );
}
