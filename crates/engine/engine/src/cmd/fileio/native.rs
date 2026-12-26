//! The native format's save options, which native and `.ai` files share: each artboard to a
//! separate file, Include Linked Files and Embed ICC Profiles. A native file the engine writes is
//! a package (`kdm_model::file`): it carries the bytes of the assets its content names, since no
//! host keeps them for it.

use std::collections::{BTreeMap, BTreeSet};

use kdm_model::file::{Carry, Extras};
use kdm_model::kition_kit::kdm::comment::CommentThread;
use kition_vector_color::cms;
use kition_vector_doc::Document;
use serde::Deserialize;
use serde_json::Value;

use super::super::*;
use super::{Encoded, Format, FormatOption};

/// The options `file.save` and the native encoder read.
pub const OPTIONS: &[FormatOption] = &[SEPARATE_ARTBOARDS, SEPARATE_RANGE, INCLUDE_LINKED, EMBED_PROFILES];

const SEPARATE_ARTBOARDS: FormatOption = FormatOption {
    name: "separateArtboards",
    ty: "boolean",
    default: "false",
    description: "also save each artboard (of range) to a file of its own beside this one, <name>-<artboard>.<ext>, holding that artboard and the art on it",
};
const SEPARATE_RANGE: FormatOption = FormatOption {
    name: "range",
    ty: "string",
    default: "null",
    description: "with separateArtboards: the artboards saved separately, 1-based such as \"1-3, 5\", or \"all\" (default)",
};
const INCLUDE_LINKED: FormatOption = FormatOption {
    name: "includeLinked",
    ty: "boolean",
    default: "false",
    description: "keep the linked files' own pixels in the file (they stay linked), not just a preview: the document shows them in full where the files can't be found",
};
const EMBED_PROFILES: FormatOption = FormatOption {
    name: "embedProfiles",
    ty: "boolean",
    default: "true",
    description: "carry the ICC profiles the document is tagged with that were loaded from files (Edit → Assign Profile), so the document keeps them where they aren't installed",
};

/// The save options of a `.ai` file (a PDF carrying the native document; its PDF options come on
/// top, see file.pdfSettings).
pub const AI_OPTIONS: &[FormatOption] = &[
    SEPARATE_ARTBOARDS,
    SEPARATE_RANGE,
    INCLUDE_LINKED,
    EMBED_PROFILES,
    FormatOption {
        name: "pdfCompatible",
        ty: "boolean",
        default: "true",
        description: "write the artwork as PDF pages that other apps show; false keeps only the native document (smaller, faster; other apps show empty pages)",
    },
    FormatOption {
        name: "compress",
        ty: "boolean",
        default: "true",
        description: "compress the PDF's content and the native document it carries (the PDF option compression.compressText)",
    },
];

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct NativeOptions {
    include_linked: bool,
    embed_profiles: Option<bool>,
}

/// What a native save writes beside the drawing.
pub(super) struct SaveOptions {
    /// Include Linked Files: linked images keep the file's own bytes, not just their preview.
    include_linked: bool,
    /// Embed ICC Profiles: ICC files by profile name.
    profiles: BTreeMap<String, Vec<u8>>,
}

/// The options in `p` for saving `doc`, checked, with the profiles to embed.
pub(super) fn save_options(f: &Format, doc: &Document, p: &Value) -> Result<SaveOptions> {
    let o: NativeOptions = super::encode::options(f, p)?;
    let profiles = if o.embed_profiles.unwrap_or(true) { embedded_profiles(doc) } else { BTreeMap::new() };
    Ok(SaveOptions { include_linked: o.include_linked, profiles })
}

/// The hashes of the bytes of linked images only linked images show, whose preview travels in
/// their place (the engine reads the linked file again when the drawing opens).
pub(crate) fn linked_bytes(doc: &Document) -> BTreeSet<String> {
    kdm_model::file::linked_bytes(doc)
}

/// The `.kvector` package of `doc` as `so` says, with the comment `threads` beside the drawing.
fn write(cmd: &str, doc: &Document, so: &SaveOptions, threads: &[CommentThread]) -> Result<Vec<u8>> {
    // Include Linked Files keeps placed documents' files.
    let full = if so.include_linked { crate::cmd::place::document::full_documents(doc).0 } else { std::borrow::Cow::Borrowed(doc) };
    let doc = &*full;
    let left = if so.include_linked { BTreeSet::new() } else { linked_bytes(doc) };
    let carry = if left.is_empty() { Carry::Everything } else { Carry::Except(&left) };
    let extras = Extras { entries: &[], profiles: Some(&so.profiles) };
    kdm_model::file::encode_with_threads(doc, carry, extras, threads).map_err(|e| bad(cmd, e.to_string()))
}

/// The `.kvector` package of `doc` with no options: linked images travel as their previews and no
/// profile is embedded. What Preserve Editing, a library graphic and a copy on the clipboard carry.
pub(crate) fn package(doc: &Document) -> Vec<u8> {
    kdm_model::file::save(doc)
}

/// The `.kvector` file of `doc` with the options in `p`.
pub(super) fn encode(cmd: &str, f: &Format, doc: &Document, p: &Value) -> Result<Vec<u8>> {
    let so = save_options(f, doc, p)?;
    write(cmd, doc, &so, &[])
}

/// [`encode`] of the whole drawing (a save, a copy, `file.serialize`): its comment `threads` go
/// with it, as they do in the file the editor hands its host.
pub(super) fn encode_whole(cmd: &str, f: &Format, doc: &Document, p: &Value, threads: &[CommentThread]) -> Result<Encoded> {
    let so = save_options(f, doc, p)?;
    Ok(Encoded::one(write(cmd, &doc.without_edit_modes(), &so, threads)?))
}

/// Refuses a file that carries its pictures while the bytes of some of `doc`'s are still with the
/// host: it would lack them.
pub(super) fn pictures_here(doc: &Document) -> Result<()> {
    let missing = match kdm_model::file::elsewhere_and_here(doc).0.len() {
        0 => return Ok(()),
        1 => "1 of its pictures, which has not loaded".to_owned(),
        count => format!("{count} of its pictures, which have not loaded"),
    };
    Err(crate::EngineError::Other(format!(
        "This drawing is missing {missing}, so no file was written: it would lack them. Try again once they show in the editor."
    )))
}

/// The ICC files of the profiles `doc` is tagged with that were loaded from files (the built-in
/// ones are there wherever Kition Vector runs).
fn embedded_profiles(doc: &Document) -> BTreeMap<String, Vec<u8>> {
    [&doc.color_profiles.rgb, &doc.color_profiles.cmyk]
        .into_iter()
        .flatten()
        .filter_map(|name| cms::profile(name).filter(|p| !p.builtin))
        .filter_map(|p| Some((p.name.clone(), cms::icc_bytes(&p.name).ok()?.to_vec())))
        .collect()
}

/// Most profiles read from one file.
const MAX_PROFILES: usize = 8;

/// Make the profiles a file carries available (those not installed here), named as in the file →
/// a warning per profile that can't be used.
pub(super) fn install_profiles(profiles: BTreeMap<String, Vec<u8>>) -> Vec<String> {
    // A document is tagged with an RGB and a CMYK profile at most: more is junk.
    profiles
        .into_iter()
        .take(MAX_PROFILES)
        .filter(|(name, _)| cms::profile(name).is_none())
        .filter_map(|(name, icc)| {
            cms::register_icc(&icc, Some(name.clone())).err().map(|e| format!("the colour profile “{name}” the file carries can't be used: {e}"))
        })
        .collect()
}

/// The native document a `.ai` file carries, with the options in `p` that apply to it
/// (`includeLinked`, `embedProfiles`).
pub(super) fn ai_native(cmd: &str, f: &Format, doc: &Document, p: &Value) -> Result<Vec<u8>> {
    let mut q = p.clone();
    if let Some(o) = q.as_object_mut() {
        o.retain(|k, _| !matches!(k.as_str(), "compress" | "pdfCompatible"));
    }
    let so = save_options(f, doc, &q)?;
    write(cmd, doc, &so, &[])
}
