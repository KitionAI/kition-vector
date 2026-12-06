//! The native `.kvector` file: the Kition document file of kition-sdk's `KitModel` (M25 to M27),
//! read and written by kition-sdk's `kition-container` for the drawing's format ([`VECTOR`]). A
//! ZIP whose entries are, in this order,
//!
//! | Entry | Compression | Content |
//! | --- | --- | --- |
//! | `mimetype` | STORE, first, no extra field | the ASCII bytes `application/vnd.kition.vector+zip` |
//! | `meta.json` | DEFLATE | [`Meta`] (`format` `kition.vector`, `formatVersion`, `kit` `kit.vector`, `kdm`, `schemaVersion`, `docId`) |
//! | `content.json` | DEFLATE (level 6) | the drawing's content: the KDM content encoding (kition-sdk data model 7.4), its state and nothing else |
//!
//! The file holds no history (rule M16b), nothing of one person's editing (the view, the open
//! Layers rows, the selection), no preview and no asset bytes: the content names an image's
//! bytes (and a linked image's preview) by asset references (`kition-asset:<sha256>`, `KitModel`
//! M30), and the host keeps them (the kit asset standard). Any other entry with a safe name is
//! kept byte for byte and written back ([`Container::extra`]).
//!
//! A **package** is such a file with the bytes of the assets its content names beside the
//! content, under `assets/<sha256>` ([`pack`], read back by [`packed_assets`]): a copy for a
//! process that has no host to keep the assets (a file the engine writes itself, the drawing an
//! SVG, PDF, `.ai` or EPS carries for Preserve Editing, a library graphic, a conformance fixture,
//! a sample, a case input). The entries are ones the container keeps as it keeps any other.
//!
//! This crate knows bytes only: what `content.json` holds is the KDM's business (`kdm-model`'s
//! `file` module writes and reads it). The reader refuses, opening nothing and never panicking,
//! what `kition-container` refuses (`not-a-vector`: no stored `mimetype` first entry naming the
//! drawing's media type, or a `meta.json` naming another format; `damaged`: a missing part, an
//! unsafe or duplicate entry name, encryption, ZIP64, a limit broken; `too-new`: a newer
//! `formatVersion`) and, on top of it (`damaged`), a `meta.json` naming another kit or no
//! document, and any `blobs/` entry (asset bytes outside a package's `assets/`); the writer leaves
//! such an entry out. The same parts give the same bytes.
//!
//! The crate also holds what every writer of the kit shares: saving a file to disk without ever
//! leaving a damaged one ([`write_atomic`]) and base64, the encoding of `dataBase64` parameters.
#![forbid(unsafe_code)]

#[cfg(not(target_arch = "wasm32"))]
mod atomic;

#[cfg(not(target_arch = "wasm32"))]
pub use atomic::{write_atomic, write_atomic_with, write_new_with};
pub use kition_container::{Container, ContainerError, FORMAT_VERSION, Format, Meta};

use kition_kit::kdm::asset::{is_asset_hash, sha256_hex};

/// The file's media type, also its `mimetype` entry (`kit.json`'s format).
pub const MIME: &str = "application/vnd.kition.vector+zip";
/// `meta.json`'s `format`.
pub const FORMAT: &str = "kition.vector";
/// `meta.json`'s `kit`.
pub const KIT: &str = "kit.vector";
pub const EXTENSION: &str = "kvector";

/// Kition Vector's file format.
pub const VECTOR: Format =
    Format { media_type: MIME, name: FORMAT, kit: KIT, product: "Kition Vector", not_ours: "not-a-vector", too_new: "too-new" };

/// The entries a drawing file never holds: asset bytes outside a package's `assets/`.
const BLOBS: &str = "blobs/";
/// Where a package keeps the bytes of the assets its content names.
pub const PACKED: &str = "assets/";

/// Is `ext` (without the dot, any case) a native document extension?
pub fn is_native_ext(ext: &str) -> bool {
    ext.eq_ignore_ascii_case(EXTENSION)
}

/// Does the file name or path end in a native document extension?
pub fn is_native_name(name: &str) -> bool {
    std::path::Path::new(name).extension().and_then(|e| e.to_str()).is_some_and(is_native_ext)
}

/// Whether the bytes start like a `.kvector` file: a ZIP whose first local entry is a stored
/// `mimetype` holding the drawing's media type (the ODF and EPUB check, without unzipping).
pub fn sniff(bytes: &[u8]) -> bool {
    VECTOR.is_container(bytes)
}

/// Reads a `.kvector` file's parts. Never writes, never panics on bad input.
pub fn read(bytes: &[u8]) -> Result<Container, ContainerError> {
    let container = VECTOR.read(bytes)?;
    if container.meta.kit != KIT {
        return Err(ContainerError::Damaged(format!("meta.json names the kit {:?}, not {KIT}", container.meta.kit)));
    }
    if container.meta.doc_id.is_empty() {
        return Err(ContainerError::Damaged("meta.json names no document".into()));
    }
    if let Some((name, _)) = container.extra.iter().find(|(name, _)| name.starts_with(BLOBS)) {
        return Err(ContainerError::Damaged(format!("{name}: a drawing file holds no asset bytes outside a package's assets/")));
    }
    Ok(container)
}

/// Writes a `.kvector` file: the entries in the order of the module docs, other entries last (a
/// `blobs/` entry left out). `meta.format`, `meta.formatVersion` and `meta.kit` are set here.
pub fn write(container: &Container) -> Result<Vec<u8>, ContainerError> {
    if container.extra.iter().any(|(name, _)| name.starts_with(BLOBS)) {
        let extra = container.extra.iter().filter(|(name, _)| !name.starts_with(BLOBS)).cloned().collect();
        return VECTOR.write(&Container { extra, ..container.clone() });
    }
    VECTOR.write(container)
}

/// `container` packed with `assets` (each `(sha256, bytes)`) beside its content, as
/// `assets/<sha256>` entries sorted by name; entries it already has and empty assets are left out.
pub fn pack(container: &mut Container, assets: impl IntoIterator<Item = (String, Vec<u8>)>) {
    for (hash, bytes) in assets {
        let name = format!("{PACKED}{hash}");
        if !bytes.is_empty() && is_asset_hash(&hash) && !container.extra.iter().any(|(known, _)| *known == name) {
            container.extra.push((name, bytes));
        }
    }
    container.extra.sort_by(|a, b| a.0.cmp(&b.0));
}

/// Whether `extra` (a file's other entries) holds a package's assets.
pub fn is_package(extra: &[(String, Vec<u8>)]) -> bool {
    extra.iter().any(|(name, _)| name.starts_with(PACKED))
}

/// The assets a package carries (`assets/<sha256>`), as `(sha256, bytes)`; entries whose bytes do
/// not hash to their name are left out.
pub fn packed_assets(extra: &[(String, Vec<u8>)]) -> Vec<(String, Vec<u8>)> {
    extra
        .iter()
        .filter_map(|(name, bytes)| {
            let hash = name.strip_prefix(PACKED).filter(|hash| is_asset_hash(hash))?;
            (sha256_hex(bytes) == hash).then(|| (hash.to_owned(), bytes.clone()))
        })
        .collect()
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn base64_encode(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        out.push(B64[(n >> 18) as usize & 63] as char);
        out.push(B64[(n >> 12) as usize & 63] as char);
        out.push(if c.len() > 1 { B64[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if c.len() > 2 { B64[n as usize & 63] as char } else { '=' });
    }
    out
}

pub fn base64_decode(s: &str) -> Option<Vec<u8>> {
    let val = |c: u8| B64.iter().position(|&b| b == c).map(|p| p as u32);
    let clean: Vec<u8> = s.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if !clean.len().is_multiple_of(4) {
        return None;
    }
    let mut out = Vec::with_capacity(clean.len() / 4 * 3);
    for c in clean.chunks(4) {
        let mut n = 0u32;
        let mut pad = 0;
        for &b in c {
            n <<= 6;
            if b == b'=' {
                pad += 1;
            } else {
                n |= val(b)?;
            }
        }
        out.push((n >> 16) as u8);
        if pad < 2 {
            out.push((n >> 8) as u8);
        }
        if pad < 1 {
            out.push(n as u8);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::indexing_slicing)]

    use super::*;

    fn sample() -> Container {
        Container {
            meta: Meta { kdm: 1, schema_version: 1, doc_id: "doc".into(), ..Meta::default() },
            content: b"content bytes".to_vec(),
            extra: Vec::new(),
        }
    }

    #[test]
    fn only_the_native_extension_and_format_are_recognised() {
        assert!(is_native_name("old/Poster.kvector") && is_native_name("new.kvector") && !is_native_name("x.svg"));
        assert!(matches!(read(b"{\"format\":\"kvector\",\"version\":1,\"document\":{}}"), Err(ContainerError::NotOurs { code: "not-a-vector", .. })));
        assert!(!sniff(b"{\"format\":\"kvector\"}"));
    }

    #[test]
    fn a_file_round_trips_byte_for_byte() {
        let bytes = write(&sample()).unwrap();
        assert!(sniff(&bytes));
        let back = read(&bytes).unwrap();
        assert_eq!(back.content, b"content bytes");
        assert_eq!((back.meta.format.as_str(), back.meta.kit.as_str(), back.meta.format_version), (FORMAT, KIT, FORMAT_VERSION));
        assert_eq!(write(&back).unwrap(), bytes);
    }

    /// The file holds the content and what identifies it: a `blobs/` entry is left out when
    /// writing and makes a file damaged when reading.
    #[test]
    fn a_file_holds_no_blobs() {
        let file = Container { extra: vec![(format!("blobs/{}", "a".repeat(64)), b"pixels".to_vec())], ..sample() };
        let bytes = write(&file).unwrap();
        assert!(read(&bytes).unwrap().extra.is_empty(), "a blob is left out");
        let foreign = Container { meta: Meta { kit: "kit.other".into(), ..sample().meta }, ..sample() };
        // The writer sets the kit, so a file naming another kit is made by hand.
        let mut bytes = kition_container::Format { kit: "kit.other", ..VECTOR }.write(&foreign).unwrap();
        assert!(matches!(read(&bytes), Err(ContainerError::Damaged(_))), "another kit's file");
        bytes.truncate(bytes.len() / 2);
        assert!(read(&bytes).is_err(), "a cut file");
        let nameless = Container { meta: Meta { doc_id: String::new(), ..sample().meta }, ..sample() };
        assert!(matches!(read(&write(&nameless).unwrap()), Err(ContainerError::Damaged(_))), "a file that names no document");
    }

    /// An entry the kit does not know is kept byte for byte and written back after the content.
    #[test]
    fn unknown_entries_are_written_back_unchanged() {
        let file = Container { extra: vec![("notes/readme.txt".into(), b"kept".to_vec())], ..sample() };
        let bytes = write(&file).unwrap();
        let back = read(&bytes).unwrap();
        assert_eq!(back.extra, file.extra);
        assert_eq!(write(&back).unwrap(), bytes);
        assert!(!is_package(&back.extra));
    }

    #[test]
    fn a_package_carries_its_assets_and_they_read_back_checked() {
        let pixels = b"pixel bytes".to_vec();
        let hash = sha256_hex(&pixels);
        let mut container = sample();
        pack(&mut container, [(hash.clone(), pixels.clone()), (sha256_hex(b"x"), Vec::new())]);
        let bytes = write(&container).unwrap();
        let back = read(&bytes).unwrap();
        assert!(is_package(&back.extra));
        assert_eq!(back.extra, vec![(format!("assets/{hash}"), pixels.clone())], "an empty asset is left out");
        assert_eq!(packed_assets(&back.extra), vec![(hash.clone(), pixels)]);
        assert!(packed_assets(&[(format!("assets/{hash}"), b"other".to_vec())]).is_empty(), "bytes that do not hash to their name");
    }

    #[test]
    fn base64() {
        for s in [&b""[..], b"f", b"fo", b"foo", b"foob", b"fooba", b"foobar"] {
            assert_eq!(base64_decode(&base64_encode(s)).unwrap(), s);
        }
        assert_eq!(base64_encode(b"foobar"), "Zm9vYmFy");
    }
}
