//! `kition-vector`: the Vector kit for Kition's agent. The same document the in-page editor
//! runs (`kition-vector-kit`), served headless over the Kit Protocol by `kition-headless`, as the
//! kit's `kit.json` declares it, with the object model
//! (`model.describe`, `model.batch`) over the document's change exchange, and the identity a file
//! carries (`file.identity`, `file.fork`): the kit makes a KDM state under a new id each time it
//! opens a file (a `.kvector`'s `docId` comes from its content, the same for the same drawing), so a
//! file carries no identity of its own and a fork is the same bytes.
//! The host owns every file (KHP A29): the kit reaches none by path.
//!
//! It draws type with the engine's own fonts and those the build compiles in here (`build.rs`: the
//! editor's Chinese and Korean fonts), never the machine's.

use kition_headless::{FileIdentity, Headless, KitInfo};

// `FONTS`: the font files the build compiled in, in the order the editor gives them to its engine.
include!(concat!(env!("OUT_DIR"), "/fonts.rs"));

/// Commands whose file parameter is safe here: `file.export` answers the file's bytes when it is
/// given no path (the agent's export, `agent.export`), and the engine refuses every path while the
/// host owns the files; `image.place` reads its picture through the host, which lends only a file
/// of the workspace.
const SANDBOXED: &[&str] = &["file.export", "image.place"];
/// `inspect()` keys about the editing session rather than the file.
const VOLATILE: &[&str] = kition_vector_kit::EDITOR_STATE;

fn main() -> std::process::ExitCode {
    // What kition-headless's `set_hosting` says once the kit pins a kition-sdk that has it.
    kition_vector_kit::hosting::set_files_only();
    // An agent reaches the drawing through this process: it serves the agent's face.
    kition_vector_kit::hosting::serve_agents();
    // No host keeps attachments for this process: the files it saves carry their images' bytes.
    kition_vector_kit::hosting::package_every_file();
    for font in FONTS {
        kition_vector_kit::add_font(font);
    }
    let kit = match KitInfo::from_manifest(include_str!("../../../kit.json"), SANDBOXED, VOLATILE) {
        Ok(kit) => kit,
        Err(error) => {
            eprintln!("kit: {error}");
            return std::process::ExitCode::from(2);
        }
    };
    // An SVG keeps no comments: their home is the comments part kept beside it (`kit.json`
    // `collaboration.comments.home`), which this serves to `kition mcp` and `kition serve`.
    let backend = Headless::<kition_vector_kit::VectorDocument>::with_kdm_state_port(kit.clone())
        .with_comment_members()
        .with_file_identity(FileIdentity::NotEmbedded);
    kition_headless::serve_backend(&kit, backend)
}
