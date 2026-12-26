//! A drawing as a `.kvector` file (`kition_vector_format`): the content of a KDM state holding it
//! (`KdmState::content_snapshot`, `KitModel` M16b), in the shared container.
//!
//! [`encode`] writes the drawing into a KDM state of its own whose document id comes from what it
//! holds, so the same drawing gives the same file in every session, and the object ids are the
//! ones a read of the file gives (each object's id follows from its tool id). The file names an
//! image's bytes, a linked image's preview and an embedded ICC profile by asset references and
//! holds no bytes; a package ([`Carry`]) carries the bytes of the assets its content names under
//! `assets/<sha256>`, for a process that has no host to keep them.
//!
//! [`decode`] reads a file back: the drawing its content holds, with the bytes its package carries
//! and those a drawing of this process still holds ([`recall`]: a file opened again in the same
//! process finds them as it would in the host's store). An image whose bytes are neither stays
//! named: a save writes its reference again ([`kition_vector_doc::StoredImage`]). A file that is not
//! a drawing's is refused
//! with the container's codes (`not-a-vector`, `damaged`, `too-new`); nothing of an earlier layout
//! is read.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Arc, Mutex, OnceLock, Weak};

use kition_kit::kdm::asset::{asset_hash_of, asset_ref, is_asset_hash, sha256_hex};
use kition_kit::kdm::comment::CommentThread;
use kition_kit::kdm::{ActorId, DocId, KdmError, KdmState, Origin};
use kition_kit::session::{BlobSource, KitError, KitModel, MemoryBlobs};
use kition_vector_doc::{AssetRef, Document, ImageBlob};
use kition_vector_format::{Container, ContainerError, Meta};
use serde_json::Value;

use crate::{Ids, Result, VectorModel, kit_err, read_document, shared_part, write_document};

/// The KDM version `meta.json` copies.
const KDM: u32 = 1;

/// The document id the content is first written under, before its own is known.
const SEED: &str = "00000000-0000-8000-8000-000000000000";

/// The MIME type of an embedded ICC profile.
pub const ICC_MIME: &str = "application/vnd.iccprofile";

/// Which assets a file of a drawing carries beside its content.
#[derive(Clone, Copy, Debug)]
pub enum Carry<'a> {
    /// None: the host keeps them (the file the editor hands its host).
    Nothing,
    /// Every asset the content names: a package.
    Everything,
    /// A package without these assets (by hash): a linked image's own bytes, which the engine
    /// reads from the linked file again, when only its preview is to travel.
    Except(&'a BTreeSet<String>),
}

/// What a save writes beside the drawing.
#[derive(Clone, Copy, Debug)]
pub struct Extras<'a> {
    /// The file's other entries, written back as they came (the container's rule, M25). Of a
    /// package's assets among them, those the content still names are carried when the drawing
    /// has not their bytes itself (an embedded profile's ICC file).
    pub entries: &'a [(String, Vec<u8>)],
    /// Embed ICC Profiles: the profiles' ICC files by name (named in the content, carried by a
    /// package; one without bytes stays named as the drawing names it); `None` keeps what the
    /// drawing names.
    pub profiles: Option<&'a BTreeMap<String, Vec<u8>>>,
}

impl Extras<'_> {
    pub const NONE: Extras<'static> = Extras { entries: &[], profiles: None };
}

/// The asset bytes drawings of this process hold, by hash, as long as one does: every copy noted,
/// since copies of the same bytes come and go apart (two drawings, or a drawing and a passing
/// read of it, each with its own), and the bytes stay found while any copy lives.
type Held = HashMap<String, Vec<Weak<Vec<u8>>>>;

fn held() -> &'static Mutex<Held> {
    static HELD: OnceLock<Mutex<Held>> = OnceLock::new();
    HELD.get_or_init(Default::default)
}

/// Notes that a drawing of this process holds `bytes`, the asset `hash`.
pub(crate) fn remember(hash: &str, bytes: &Arc<Vec<u8>>) {
    let Ok(mut held) = held().lock() else { return };
    if held.len() >= 256 && held.len().is_power_of_two() {
        held.retain(|_, copies| copies.iter().any(|copy| copy.strong_count() > 0));
    }
    let copies = held.entry(hash.to_owned()).or_default();
    copies.retain(|copy| copy.strong_count() > 0);
    let this = Arc::downgrade(bytes);
    if !copies.iter().any(|copy| copy.ptr_eq(&this)) {
        copies.push(this);
    }
}

/// The bytes of the asset `hash`, when a drawing of this process still holds them.
pub fn recall(hash: &str) -> Option<Arc<Vec<u8>>> {
    held().lock().ok()?.get(hash)?.iter().find_map(Weak::upgrade)
}

/// Every asset hash `v` names (`"kition-asset:<sha256>"` strings at any depth).
fn asset_hashes(v: &Value, out: &mut BTreeSet<String>) {
    match v {
        Value::String(s) => {
            if let Some(hash) = asset_hash_of(s) {
                out.insert(hash.to_owned());
            }
        }
        Value::Array(items) => items.iter().for_each(|item| asset_hashes(item, out)),
        Value::Object(map) => map.values().for_each(|item| asset_hashes(item, out)),
        _ => {}
    }
}

/// Every string a `key` member holds in `v`, at any depth.
fn keys(v: &Value, out: &mut BTreeSet<String>) {
    match v {
        Value::Array(items) => items.iter().for_each(|item| keys(item, out)),
        Value::Object(map) => {
            for (name, item) in map {
                if let (true, Value::String(key)) = (name == "key", item) {
                    out.insert(key.clone());
                }
                keys(item, out);
            }
        }
        _ => {}
    }
}

/// The hashes of the assets `content` (a `content.json`) names.
pub fn named_assets(content: &[u8]) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    if let Ok(v) = serde_json::from_slice::<Value>(content) {
        asset_hashes(&v, &mut out);
    }
    out
}

/// The hashes of the ICC files `content` (a `content.json`) names for its embedded profiles.
pub fn named_profiles(content: &[u8]) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let parsed = serde_json::from_slice::<Value>(content).ok();
    if let Some(profiles) = parsed.as_ref().and_then(|v| v.pointer("/objects/drawing/settings/embeddedProfiles")) {
        asset_hashes(profiles, &mut out);
    }
    out
}

/// A UUID (version 8, RFC 9562) of the first 128 bits of a SHA-256 in hexadecimal.
fn uuid_of(hash: &str) -> String {
    let h = |range: std::ops::Range<usize>| hash.get(range).unwrap_or("0");
    let variant = match h(16..17) {
        "0" | "4" | "8" | "c" => "8",
        "1" | "5" | "9" | "d" => "9",
        "2" | "6" | "a" | "e" => "a",
        _ => "b",
    };
    format!("{}-{}-8{}-{variant}{}-{}", h(0..8), h(8..12), h(13..16), h(17..20), h(20..32))
}

/// The drawing a file holds of `doc`: without the editing person's own state ([`shared_part`])
/// and the resources only exporting adds, naming the embedded profiles `profiles` gives.
fn file_part(doc: &Document, profiles: Option<&BTreeMap<String, Vec<u8>>>) -> Document {
    let mut d = shared_part(doc).into_owned();
    d.drop_placed_resources();
    // A guide on a layer or artboard the drawing lacks goes, as it goes with its layer or
    // artboard (and as a read drops one): written, it would lose what it is on and show across the
    // whole canvas.
    let on_something: Vec<bool> = d
        .guides
        .iter()
        .map(|g| g.layer.is_none_or(|l| d.node(l).is_some()) && g.artboard.is_none_or(|a| d.artboards.iter().any(|b| b.id == a)))
        .collect();
    let mut keep = on_something.into_iter();
    d.guides.retain(|_| keep.next().unwrap_or(true));
    // Only the images something names (image objects, placed documents, wherever they are:
    // layers, symbols, patterns, masks, foreign data) by their `key`: an image a deleted object
    // showed stays in memory for undo, not in the file.
    if !d.images.is_empty() {
        let images = std::mem::take(&mut d.images);
        let mut used = BTreeSet::new();
        if let Ok(v) = serde_json::to_value(&d) {
            keys(&v, &mut used);
        }
        d.images = images.into_iter().filter(|(key, _)| used.contains(key)).collect();
    }
    if let Some(profiles) = profiles {
        let named = std::mem::take(&mut d.embedded_profiles);
        d.embedded_profiles = profiles
            .iter()
            .filter_map(|(name, icc)| {
                let reference = if icc.is_empty() { named.get(name)?.clone() } else { asset_ref(&sha256_hex(icc)) };
                Some((name.clone(), reference))
            })
            .collect();
    }
    d
}

/// The content of `doc` (written into a KDM state of its own) and the blobs it names; the document
/// id comes from the content itself.
fn content_of(doc: &Document, threads: &[CommentThread]) -> Result<(Vec<u8>, String, MemoryBlobs)> {
    content_with(doc, threads, |_| Vec::new())
}

/// [`content_of`] with the settings `settings` gives (from the ids the write gave the objects)
/// set in the drawing's settings map as they are after the write (`null` deletes one).
fn content_with(
    doc: &Document,
    threads: &[CommentThread],
    settings: impl FnOnce(&Ids) -> Vec<(String, Value)>,
) -> Result<(Vec<u8>, String, MemoryBlobs)> {
    let mut blobs = MemoryBlobs::default();
    let mut ids = Ids::default();
    let seed = DocId::parse(SEED).map_err(kit_err)?;
    let (kdm_state, ()) = KdmState::create_with(VectorModel::schema(), seed, ActorId::random(), &Origin::system("import"), |tx| {
        let root = write_document(tx, doc, &mut ids, &mut blobs)?;
        for (key, value) in settings(&ids) {
            if value.is_null() {
                tx.map_delete(&root, "settings", &key)?;
            } else {
                tx.map_set(&root, "settings", &key, value)?;
            }
        }
        crate::comments::write_threads(tx, threads)
    })
    .map_err(kit_err)?;
    let content = kdm_state.content_snapshot().map_err(kit_err)?;
    let id = uuid_of(&sha256_hex(&content));
    // The header (the first line, rule C2) names the document; nothing else holds the seed.
    let header = content.iter().position(|&b| b == b'\n').unwrap_or(content.len());
    let (head, rest) = content.split_at(header);
    let head = String::from_utf8_lossy(head).replacen(&format!("\"docId\":\"{SEED}\""), &format!("\"docId\":\"{id}\""), 1);
    let mut out = head.into_bytes();
    out.extend_from_slice(rest);
    Ok((out, id, blobs))
}

/// The `.kvector` file of `doc`: the plain file (`Carry::Nothing`) or a package.
pub fn encode(doc: &Document, carry: Carry<'_>) -> Result<Vec<u8>> {
    encode_with(doc, carry, Extras::NONE)
}

/// [`encode`] with the file's other entries and the profiles to embed.
pub fn encode_with(doc: &Document, carry: Carry<'_>, extras: Extras<'_>) -> Result<Vec<u8>> {
    encode_with_threads(doc, carry, extras, &[])
}

/// [`encode_with`] with the drawing's comment threads ([`crate::comments`]), which the content
/// keeps beside the drawing, each under its own ids.
pub fn encode_with_threads(doc: &Document, carry: Carry<'_>, extras: Extras<'_>, threads: &[CommentThread]) -> Result<Vec<u8>> {
    // An image whose bytes are not here stays named, in a package too.
    let d = file_part(doc, extras.profiles);
    let (content, doc_id, mut blobs) = content_of(&d, threads)?;
    let meta = Meta { kdm: KDM, schema_version: VectorModel::schema().schema_version, doc_id, ..Meta::default() };
    let entries = extras.entries.iter().filter(|(name, _)| !name.starts_with(kition_vector_format::PACKED)).cloned().collect();
    let mut container = Container { meta, content, extra: entries };
    let keep = |hash: &str| match carry {
        Carry::Nothing => false,
        Carry::Everything => true,
        Carry::Except(left) => !left.contains(hash),
    };
    for icc in extras.profiles.into_iter().flat_map(BTreeMap::values) {
        blobs.0.entry(sha256_hex(icc)).or_insert_with(|| Arc::from(icc.as_slice()));
    }
    for (hash, bytes) in kition_vector_format::packed_assets(extras.entries) {
        blobs.0.entry(hash).or_insert_with(|| Arc::from(bytes));
    }
    let assets: Vec<(String, Vec<u8>)> = named_assets(&container.content)
        .into_iter()
        .filter(|hash| keep(hash))
        .filter_map(|hash| blobs.get(&hash).map(|bytes| (hash, bytes.to_vec())))
        .collect();
    kition_vector_format::pack(&mut container, assets);
    kition_vector_format::write(&container).map_err(kit_err)
}

/// The images `doc` shows whose bytes are not here, only named ([`ImageBlob::is_elsewhere`]), by
/// key, and the hashes of those that are here.
pub fn elsewhere_and_here(doc: &Document) -> (BTreeSet<String>, BTreeSet<String>) {
    if !doc.images.values().any(ImageBlob::is_elsewhere) {
        return Default::default();
    }
    let shown = file_part(doc, None).images;
    let elsewhere = shown.iter().filter(|(_, image)| image.is_elsewhere()).map(|(key, _)| key.clone()).collect();
    (elsewhere, shown.values().filter(|image| !image.bytes.is_empty()).map(|image| sha256_hex(&image.bytes)).collect())
}

/// The images `doc` shows whose own bytes are not here, by key: those it only names, and those a
/// preview stands in for. One that only linked images show lacks nothing while its preview is here,
/// which a file carries in its place ([`linked_bytes`]).
pub fn missing_images(doc: &Document) -> BTreeSet<String> {
    let lacks = |image: &ImageBlob| image.is_elsewhere() || (image.is_proxy() && image.stored.bytes.is_some());
    if !doc.images.values().any(lacks) {
        return BTreeSet::new();
    }
    let linked = doc.linked_only_images();
    let preview = |image: &ImageBlob| image.proxy.as_ref().is_some_and(|preview| !preview.is_empty());
    let shown = file_part(doc, None).images.into_iter();
    shown.filter(|(key, image)| lacks(image) && !(linked.contains(key) && preview(image))).map(|(key, _)| key).collect()
}

/// Gives `doc` the bytes `blobs` has of the images it only names (read where they were not at hand).
pub fn fill_images(doc: &mut Document, blobs: &dyn BlobSource) {
    let found = |stored: &mut Option<AssetRef>| {
        let hash = stored.as_ref()?.hash()?.to_owned();
        let bytes = Arc::new(blobs.get(&hash)?.to_vec());
        remember(&hash, &bytes);
        *stored = None;
        Some(bytes)
    };
    for image in doc.images.values_mut() {
        if let Some(bytes) = found(&mut image.stored.bytes) {
            image.bytes = bytes;
        }
        if let Some(preview) = found(&mut image.stored.proxy) {
            image.proxy = Some(if preview == image.bytes { image.bytes.clone() } else { preview });
        }
    }
}

/// The hashes of the own bytes of linked images only linked images show and whose preview is
/// loaded: a package without Include Linked Files carries the preview in their place (the engine
/// reads the linked file again when the drawing opens).
pub fn linked_bytes(doc: &Document) -> BTreeSet<String> {
    doc.linked_only_images()
        .iter()
        .filter_map(|key| doc.images.get(key))
        .filter(|blob| blob.proxy.is_some() && !blob.is_proxy() && !blob.bytes.is_empty())
        .map(|blob| sha256_hex(&blob.bytes))
        .collect()
}

/// The package of `doc`: every asset it names beside the content, a linked image's own bytes
/// aside when its preview travels in their place ([`linked_bytes`]). A file for a process without
/// a host to keep the assets. Empty if the drawing cannot be written (it always can).
pub fn save(doc: &Document) -> Vec<u8> {
    let left = linked_bytes(doc);
    let carry = if left.is_empty() { Carry::Everything } else { Carry::Except(&left) };
    encode(doc, carry).unwrap_or_default()
}

/// A `.kvector` file read.
#[derive(Debug)]
pub struct Opened {
    pub document: Document,
    /// The file's other entries, a package's `assets/` left out: a save writes them back.
    pub entries: Vec<(String, Vec<u8>)>,
    /// The file carried assets (a package): a copy saved from it carries them too.
    pub package: bool,
    /// The ICC files of the profiles the drawing embeds that the file or this process has.
    pub profiles: BTreeMap<String, Vec<u8>>,
}

/// Reads a `.kvector` file: the drawing its content holds, with the bytes of the assets it
/// carries and those a drawing of this process still holds ([`recall`]). Refuses (`damaged`) a
/// file whose `meta.json` names another document than its content, a host's snapshot (the content
/// with its `version`) in the content's place and a package with a damaged asset
/// ([`check_package`]), and (`too-new`) content of a newer schema. An image whose bytes a package
/// lacks opens as one that is only named ([`ImageBlob::is_elsewhere`]): the drawing opens without
/// it, `vector.missing-image` says which it is, and a save names it again.
pub fn decode(bytes: &[u8]) -> Result<Opened> {
    let container = kition_vector_format::read(bytes).map_err(kit_err)?;
    let package = kition_vector_format::is_package(&container.extra);
    let mut blobs = MemoryBlobs::default();
    for (hash, bytes) in kition_vector_format::packed_assets(&container.extra) {
        blobs.0.insert(hash, Arc::from(bytes));
    }
    let kdm_state = KdmState::load_content(VectorModel::schema(), &container.content, ActorId::random()).map_err(|error| match error {
        KdmError::NewerSchema { .. } => KitError::new(format!("too-new: {error}")),
        other => KitError::new(format!("damaged: {other}")),
    })?;
    if kdm_state.doc_id().to_string() != container.meta.doc_id {
        return Err(kit_err(ContainerError::Damaged(format!(
            "meta.json names the document {}, its content {}",
            container.meta.doc_id,
            kdm_state.doc_id()
        ))));
    }
    if package {
        check_package(&container)?;
    }
    // A package carries what it means to (a linked image's own bytes may be left out on purpose);
    // a plain file's assets are the host's, or this process's.
    for hash in named_assets(&container.content).into_iter().filter(|_| !package) {
        if !blobs.0.contains_key(&hash)
            && let Some(bytes) = recall(&hash)
        {
            blobs.0.insert(hash, Arc::from(bytes.as_slice()));
        }
    }
    let (mut document, _) = read_document(&kdm_state, &blobs).map_err(|error| KitError::new(format!("damaged: {error}")))?;
    document.fix_next_id();
    // Untrusted: a name twice in a table would make a write by that name pick one.
    document.unique_names();
    // Untrusted: capped, named and pointing at objects the file has.
    document.tidy_saved_selections();
    let profiles = document
        .embedded_profiles
        .iter()
        .filter_map(|(name, reference)| Some((name.clone(), blobs.get(asset_hash_of(reference)?)?.to_vec())))
        .collect();
    let entries = container.extra.into_iter().filter(|(name, _)| !name.starts_with(kition_vector_format::PACKED)).collect();
    Ok(Opened { document, entries, package, profiles })
}

/// Refuses (`damaged`) a package with an asset whose bytes are not the ones its name hashes, which
/// the container cannot see.
fn check_package(container: &Container) -> Result<()> {
    for (name, bytes) in &container.extra {
        if let Some(hash) = name.strip_prefix(kition_vector_format::PACKED).filter(|hash| is_asset_hash(hash))
            && sha256_hex(bytes) != hash
        {
            return Err(kit_err(ContainerError::Damaged(format!("the package's asset {hash} is not the bytes its name hashes"))));
        }
    }
    Ok(())
}

/// The comment threads a `.kvector` file holds beside its drawing ([`crate::comments`]); none
/// when it is not a drawing's file or holds none.
pub fn threads_of(bytes: &[u8]) -> Vec<CommentThread> {
    kdm_state_of(bytes).map(|kdm_state| crate::comments::threads(&kdm_state)).unwrap_or_default()
}

/// The content of the `.kvector` file `bytes` as a KDM state (of a fresh actor), its comment
/// threads among it; `None` when the bytes are not a drawing's file.
pub fn kdm_state_of(bytes: &[u8]) -> Option<KdmState> {
    kition_vector_format::read(bytes)
        .ok()
        .and_then(|container| KdmState::load_content(VectorModel::schema(), &container.content, ActorId::random()).ok())
}

/// The drawing a `.kvector` file holds ([`decode`]).
pub fn load(bytes: &[u8]) -> Result<Document> {
    decode(bytes).map(|opened| opened.document)
}

/// The `content.json` of a `.kvector` file as text (empty when the bytes are not one): what a
/// test or a tool searches for a member the file writes or leaves out.
pub fn content_text(bytes: &[u8]) -> String {
    kition_vector_format::read(bytes).map(|file| String::from_utf8_lossy(&file.content).into_owned()).unwrap_or_default()
}

/// A package of the drawing `bytes` holds with `edit` applied to the drawing as the engine's
/// document JSON: what a test or a tool uses to make a drawing another program could have written.
/// An image keeps its bytes unless the edit names other ones.
pub fn rewrite(bytes: &[u8], edit: impl FnOnce(&mut Value)) -> Result<Vec<u8>> {
    let before = load(bytes)?;
    let mut v = serde_json::to_value(&before).map_err(kit_err)?;
    edit(&mut v);
    let mut after: Document = serde_json::from_value(v).map_err(kit_err)?;
    for (key, image) in &mut after.images {
        if let Some(old) = before.images.get(key)
            && image.bytes.is_empty()
        {
            image.bytes = old.bytes.clone();
            image.proxy = old.proxy.clone();
            image.stored = old.stored.clone();
        }
    }
    of_document(after)
}

/// A package of the drawing the engine's document JSON `v` describes (an image without bytes);
/// an id `v` holds twice is given to its first holder (a KDM state holds each once).
pub fn from_document_json(v: &Value) -> Result<Vec<u8>> {
    of_document(serde_json::from_value(v.clone()).map_err(kit_err)?)
}

/// A package of `doc` written as it is, the editing person's own state included (an
/// opacity-mask editing layer stays a layer), with the settings `settings` gives (from the ids the
/// write gave the objects: [`Ids::node`]) set in the drawing's settings map as they are (`null`
/// deletes one): what a test uses to make a file an older or another program could have written
/// and [`encode`] never writes (a mask's editing record and layer, saved selections naming objects
/// the drawing lacks, a settings group left out).
pub fn forge(doc: &Document, settings: impl FnOnce(&Ids) -> Vec<(String, Value)>) -> Result<Vec<u8>> {
    let (content, doc_id, blobs) = content_with(doc, &[], settings)?;
    let meta = Meta { kdm: KDM, schema_version: VectorModel::schema().schema_version, doc_id, ..Meta::default() };
    let mut container = Container { meta, content, extra: Vec::new() };
    let assets: Vec<(String, Vec<u8>)> =
        named_assets(&container.content).into_iter().filter_map(|hash| blobs.get(&hash).map(|bytes| (hash, bytes.to_vec()))).collect();
    kition_vector_format::pack(&mut container, assets);
    kition_vector_format::write(&container).map_err(kit_err)
}

fn of_document(mut doc: Document) -> Result<Vec<u8>> {
    crate::ids::dedupe(&mut doc);
    encode(&doc, Carry::Everything)
}
