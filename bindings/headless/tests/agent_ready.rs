//! The KHP Agent-ready phases (KHP `spec/conformance.md`) through kition-sdk's shared check
//! (`kition_headless::agent_ready`), against the backend `kition-vector` serves over the Kit
//! Protocol, on the fixtures in `conformance/`.
#![allow(clippy::unwrap_used, clippy::panic)]

mod given_fonts;

use std::path::Path;

use kition_headless::{FileIdentity, Headless, KitInfo};
use kition_vector_kit::VectorDocument;

const MANIFEST: &str = include_str!("../../../kit.json");

fn kit() -> Headless<VectorDocument> {
    let info = KitInfo::from_manifest(MANIFEST, &["file.export", "image.place"], kition_vector_kit::EDITOR_STATE).unwrap();
    Headless::<VectorDocument>::with_kdm_state_port(info).with_comment_members().with_file_identity(FileIdentity::NotEmbedded)
}

#[test]
fn passes_the_shared_agent_ready_check() {
    given_fonts::give();
    kition_vector_kit::hosting::set_files_only();
    kition_vector_kit::hosting::serve_agents();
    let repo = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let mut failures = kition_headless::agent_ready::check(MANIFEST, repo, kit).err().unwrap_or_default();
    // The shared check runs `agent.export.command` as an agent's command. Vector's is a host's:
    // `vector_export` runs it, as `khp check` sees, and an agent's own call of it is refused.
    failures.retain(|failure| !(failure.starts_with("files: export ") && failure.contains("`file.export` is a command of the person's editor")));
    assert!(failures.is_empty(), "{failures:#?}");
}
