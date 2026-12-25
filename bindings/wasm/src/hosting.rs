//! How a host runs this kit's documents (KHP A29, section 10.6).
//!
//! Every kit document reaches no file by path, in the page and headless: [`crate::VectorDocument`]
//! turns on the engine's host-only mode ([`kition_vector_engine::file_access`]) for its session
//! and for the process when it makes the session. What this module adds is whether a host that
//! serves the kit to an agent runs it (`kition-vector`, the headless kit): then the commands that
//! cannot work without a folder of their own ([`crate::gate::HOSTED_OFF`]) leave the command list.
//!
//! The kit's pinned kition-sdk has no hosting signal yet, so the headless `main` calls
//! [`set_files_only`] before it serves. Newer kition-sdk revisions set
//! `kition_kit::host::set_hosting` in kition-headless and tell each document through
//! `KitDocument::hosted`; once the kit pins one, [`files_only`] reads
//! `kition_kit::host::hosting().files_only`, and [`set_files_only`] and its call in `main` go.

use std::sync::atomic::{AtomicBool, Ordering};

static FILES_ONLY: AtomicBool = AtomicBool::new(false);

/// Says a host serves this process's documents to an agent, owning every file: what
/// kition-headless's `set_hosting` will say. It also turns on the engine's host-only mode for the
/// whole process, which draws with the files the kit brings from then on
/// ([`kition_vector_text::fonts_from_package`]).
pub fn set_files_only() {
    FILES_ONLY.store(true, Ordering::SeqCst);
    kition_vector_text::fonts_from_package();
    kition_vector_engine::file_access::host_files_only_process();
}

/// Whether a host serves this process's documents to an agent ([`set_files_only`]).
pub fn files_only() -> bool {
    FILES_ONLY.load(Ordering::SeqCst)
}

static EVERY_FILE_A_PACKAGE: AtomicBool = AtomicBool::new(false);

/// Says no host keeps the assets this process's drawings name (`kition-vector`, the headless kit):
/// every `.kvector` it saves is a package, carrying the bytes of its images (kit-assets standard
/// K3, K4), unless the drawing names images a person's host keeps, which this process lacks: it goes
/// on naming those. In the page the host keeps them, and only a drawing opened from a package saves as one.
pub fn package_every_file() {
    EVERY_FILE_A_PACKAGE.store(true, Ordering::SeqCst);
}

/// Whether every `.kvector` this process saves is a package ([`package_every_file`]).
pub fn packages_every_file() -> bool {
    EVERY_FILE_A_PACKAGE.load(Ordering::SeqCst)
}

static AGENT_FACE: AtomicBool = AtomicBool::new(false);

/// Says this process serves its documents to agents through the kits' tools (`kition-vector`,
/// the headless kit): a document then lists, runs and reads the agent's face of the drawing
/// ([`kition_vector_engine::agent`]): typed ids, the offered commands in their one form, the
/// read in the same names. The person's editor (the page) never turns it on: there each call says
/// whose it is, and an agent's (`agentInspect`, `agentCommands`, a step with an agent origin, a
/// premise read) meets the same face.
pub fn serve_agents() {
    AGENT_FACE.store(true, Ordering::SeqCst);
}

/// Whether this process serves the agent's face ([`serve_agents`]).
pub fn agent_face() -> bool {
    AGENT_FACE.load(Ordering::SeqCst)
}
