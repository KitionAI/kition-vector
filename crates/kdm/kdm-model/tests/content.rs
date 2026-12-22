//! What the reader of a `.kvector` file refuses in the place of the file's content (kition-sdk data
//! model 7.4, C10): a host's snapshot, which is the content with the `version` of a line of changes
//! the file does not hold.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use kdm_model::file::{Carry, decode, encode, kdm_state_of};
use kdm_model::template::{instantiate, kdm_content};
use kition_kit::template::InstantiateFormatParams;
use kition_vector_format::{Container, read, write};
use kition_vector_testkit::fixtures;

#[test]
fn a_file_holding_a_hosts_snapshot_is_refused() {
    let file = encode(&(*fixtures::rich_session().doc().unwrap().doc).clone(), Carry::Nothing).unwrap();
    let parts = read(&file).unwrap();
    let holding = |content: Vec<u8>| write(&Container { content, ..parts.clone() }).unwrap();
    let params = InstantiateFormatParams { now: "2026-12-22T00:00:00Z".into(), ..Default::default() };
    // The control: the same container with the file's own content opens and makes a drawing.
    let own = holding(parts.content.clone());
    assert!(decode(&own).is_ok());
    assert!(kdm_content(&own).unwrap().is_some());
    assert!(instantiate(&own, "kvector", &params).is_ok());

    let snapshot = kdm_state_of(&file).unwrap().snapshot().unwrap();
    let mut keys: serde_json::Map<String, serde_json::Value> = serde_json::from_slice(&snapshot).unwrap();
    let version = keys.remove("version").expect("a snapshot holds its version");
    keys.insert("version".into(), version);
    for held in [snapshot, serde_json::to_vec(&keys).unwrap()] {
        let bytes = holding(held);
        let refusals = [decode(&bytes).err().map(|error| error.to_string()), kdm_content(&bytes).err().map(|error| error.to_string())];
        for refusal in refusals {
            let refusal = refusal.expect("a snapshot is not a file's content");
            assert!(refusal.starts_with("damaged: "), "{refusal}");
        }
        assert!(kdm_state_of(&bytes).is_none(), "its comments are not taken either");
        assert!(instantiate(&bytes, "kvector", &params).is_err(), "a drawing made from it as a template");
    }
}
