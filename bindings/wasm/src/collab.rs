//! Kition's collaboration members (engine contract 2): the drawing as a KDM state.
//!
//! The engine keeps its own `Session` (the command bridge to the KDM state,
//! `kition_vector_engine::kdm_bridge`), not a `kition_kit::session::KitSession` directly, so
//! `kition_kit::export_kit_session!` does not apply here; these members are added by hand with
//! the exact JS names and shapes `kition-sdk`'s `session::web` gives
//! (`crates/kition-kit/src/session/web.rs`), so Kition's host code is the same for every kit. The
//! wasm bindings live in [`crate::web`].
//!
//! Drawings embed images in the KDM state, so [`VectorDocument::blobs`],
//! [`VectorDocument::add_blobs`] and [`VectorDocument::blobs_since`] move real content, encoded the
//! same way Kition Photo's and Slide's do: `(64-char ASCII-hex sha256, u64 LE length, bytes) * N`.

use std::collections::HashMap;
use std::sync::Arc;

use kition_kit::KitDocument;
use kition_vector_engine::{Damage, MemoryBlobs, Origin, Session, Version};
use serde_json::{Value, json};

use crate::fonts::Stored;
use crate::{VectorDocument, engine_error};

impl VectorDocument {
    /// Opens a file with the KDM state a host stored for it (the Kit UI protocol's `kdm_state`
    /// capability: `.kvector` and SVG cannot carry their own KDM state): the drawing is the KDM state's, so
    /// it keeps its KDM identity across saves. The host vouches that the KDM state was saved with
    /// these bytes; when they disagree (an older save, a file edited outside the KDM state) the
    /// engine records the file on top as one import. A KDM state that does not open
    /// (damaged, a newer schema) is ignored and the file opens as [`VectorDocument::open`] opens
    /// it.
    ///
    /// Empty `bytes` mean there is no file yet, only the KDM state (a host opening a shared
    /// drawing for the first time from its sync room's snapshot, to save it as a new file):
    /// the drawing is the KDM state's alone.
    ///
    /// A `.kvector`, and an SVG carrying its editing data, hold their comments: their comment
    /// threads replace the KDM state's (the file wins), as
    /// [`VectorDocument::open_with_kdm_state_keeping`] with `file_unchanged` false.
    pub fn open_with_kdm_state(name: &str, bytes: &[u8], snapshot: &[u8], blobs: &[u8]) -> Result<Self, String> {
        Self::open_with_kdm_state_keeping(name, bytes, snapshot, blobs, false)
    }

    /// [`VectorDocument::open_with_kdm_state`] told whether the file is unchanged since the KDM state
    /// was stored (the frame's `fileUnchanged`, the fifth argument of `openWithKdmState`): when it
    /// is, the KDM state's comments stay (a commenter's live there alone); when it is not, the
    /// comment threads of a file that holds them (a `.kvector`, an SVG with its editing data)
    /// replace them. A file with no place for comments (a plain SVG) leaves them as they are.
    pub fn open_with_kdm_state_keeping(name: &str, bytes: &[u8], snapshot: &[u8], blobs: &[u8], file_unchanged: bool) -> Result<Self, String> {
        let stored = Stored { snapshot, blobs, file_unchanged };
        let mut doc = Self::read_with_kdm_state(name, bytes, stored)?;
        doc.wait_for_fonts(bytes, Some(stored));
        Ok(doc)
    }

    /// The drawing of the file `name` and its KDM state, read with the fonts there are now.
    pub(crate) fn read_with_kdm_state(name: &str, bytes: &[u8], stored: Stored<'_>) -> Result<Self, String> {
        let Stored { snapshot, blobs, file_unchanged } = stored;
        let restored = (|| -> Result<Session, String> {
            let blobs = decode_blobs(blobs)?;
            let mut session = crate::kit_session();
            // The new drawing is the active one, as after `open`.
            session.open_with_kdm_state(name, bytes, snapshot, blobs).map_err(engine_error)?;
            if !file_unchanged && !bytes.is_empty() {
                // Where the file keeps its comments, as `adopt_file` reads them.
                let (_, native) = crate::FileParts::of_file(name, bytes);
                let package = match native {
                    Some(native) => Some(native),
                    None if crate::extension(name) == "svg" => None,
                    None => Some(bytes.to_vec()),
                };
                if let Some(package) = package {
                    session.take_file_comments(&package).map_err(engine_error)?;
                }
            }
            Ok(session)
        })();
        match restored {
            Ok(session) => {
                let mut doc = Self::from_session(session, name);
                if bytes.is_empty() {
                    // No file yet: the new file is the kind its name says, as a new drawing's.
                    doc.set_own_svg(crate::extension(name) == "svg");
                } else {
                    // The drawing is the KDM state's; an SVG whose editing data was read saves as one
                    // again. One whose data did not read opened as the art it shows.
                    let restored = doc.session.active().and_then(|state| state.read_from.as_ref()).is_some_and(|from| from.restored);
                    doc.adopt_file(name, bytes, restored);
                }
                Ok(doc)
            }
            Err(_) => Self::read(name, bytes),
        }
    }

    /// Whether the drawing has made its KDM state yet: it makes one lazily, on the first
    /// shared edit or when asked for it ([`VectorDocument::version`] and the rest).
    pub fn has_kdm_state(&self) -> bool {
        self.session.active().is_some_and(|state| state.kdm().is_some())
    }

    /// The KDM state's own document id (a `kition-sdk` `DocId`, stable across saves and across
    /// opening another KDM state of the same document — never Kition Vector's own `.kvector`
    /// path/name): Kit UI's generic runtime reads this for the Kit UI protocol's `kdmState/info`
    /// message. `None` (`undefined` in JS, through [`crate::web`]) before the drawing has
    /// made a KDM state yet ([`VectorDocument::has_kdm_state`]).
    pub fn doc_id(&self) -> Option<String> {
        self.session.doc_id()
    }

    /// The drawing's KDM state version (empty before it has made one).
    pub fn version(&mut self) -> Result<Vec<u8>, String> {
        Ok(self.shared().version().map_err(engine_error)?.encode())
    }

    /// The drawing's changes since `since` (empty bytes: every change).
    pub fn export_changes(&mut self, since: &[u8]) -> Result<Vec<u8>, String> {
        let since = if since.is_empty() { Version::empty() } else { Version::decode(since).map_err(engine_error)? };
        self.shared().export_changes(&since).map_err(engine_error)
    }

    /// Imports a peer's (or stored) changes; add their blobs first with
    /// [`VectorDocument::add_blobs`]. Answers what went stale on screen.
    pub fn import_changes(&mut self, bytes: &[u8]) -> Result<Damage, String> {
        let damage = self.shared().import_changes(bytes).map_err(engine_error)?;
        self.after_command();
        Ok(damage)
    }

    /// The drawing's KDM state as a snapshot, for a peer to open as a new KDM state of the same
    /// drawing ([`VectorDocument::open`]'ing the saved bytes does not: `.kvector` carries
    /// no KDM state).
    pub fn snapshot(&mut self) -> Result<Vec<u8>, String> {
        self.shared().snapshot().map_err(engine_error)
    }

    /// Undoes the drawing's last local step on its KDM state. `done` is `false`, not an error,
    /// when there is nothing to undo.
    pub fn undo(&mut self) -> Result<(bool, Damage), String> {
        let done = self.can_undo();
        if done {
            self.execute("edit.undo", json!({}))?;
        }
        Ok((done, if done { Damage::Full } else { Damage::None }))
    }

    pub fn redo(&mut self) -> Result<(bool, Damage), String> {
        let done = self.can_redo();
        if done {
            self.execute("edit.redo", json!({}))?;
        }
        Ok((done, if done { Damage::Full } else { Damage::None }))
    }

    pub fn can_undo(&self) -> bool {
        self.session.active().is_some_and(|state| state.can_undo())
    }

    pub fn can_redo(&self) -> bool {
        self.session.active().is_some_and(|state| state.can_redo())
    }

    /// Runs a command as `origin` (a person, an agent): the KDM state records it as theirs, and it
    /// undoes as that KDM state's own step. Contract 1's [`VectorDocument::execute`](kition_kit::KitDocument::execute)
    /// is this with the local person.
    pub fn execute_as(&mut self, command: &str, params: Value, origin: &Origin) -> Result<Value, String> {
        self.run_command(command, params, Some(origin))
    }

    /// Every blob the drawing's KDM state references or can still bring back, as one buffer a
    /// peer feeds straight into [`VectorDocument::add_blobs`].
    pub fn blobs(&mut self) -> Result<Vec<u8>, String> {
        let blobs = self.shared().blobs().map_err(engine_error)?;
        Ok(encode_blobs(&blobs))
    }

    /// Adds a peer's blobs (from their [`VectorDocument::blobs`]): kept until the next
    /// [`VectorDocument::import_changes`], which a host calls right after.
    pub fn add_blobs(&mut self, bytes: &[u8]) -> Result<(), String> {
        let blobs = decode_blobs(bytes)?;
        self.shared().add_blobs(&blobs).map_err(engine_error)
    }

    /// The blobs the drawing's KDM state has newly needed since `since` (empty bytes: every
    /// blob the current state references), encoded the same way as [`VectorDocument::blobs`]: for
    /// live sync, so one change ships only the blobs it needs rather than the whole store.
    pub fn blobs_since(&mut self, since: &[u8]) -> Result<Vec<u8>, String> {
        let since = if since.is_empty() { Version::empty() } else { Version::decode(since).map_err(engine_error)? };
        let blobs = self.shared().blobs_since(&since).map_err(engine_error)?;
        Ok(encode_blobs(&blobs))
    }

    /// The replicated state, the KDM state made first if there is none yet.
    pub(crate) fn replicated_state(&mut self) -> Result<Value, String> {
        self.shared().version().map_err(engine_error)?;
        let kdm = self.session.kdm().ok_or("the drawing has no KDM state")?;
        kdm.kdm_state().state_json().map_err(engine_error)
    }

    /// Takes a draft's changes (from a KDM state forked from this one) in as one undo step of the
    /// person, even when `origin` is an agent's (the person accepted the draft, KitModel M12a;
    /// `mergeChanges`, as `kition-sdk`'s `export_kit_session!` answers it): the engine's drawing
    /// follows, and the person's Undo takes the whole draft back. Add the draft's blobs first.
    /// Answers `{"damage", "summary", "scope"}`, `summary` the `StateDiff` of the replicated state
    /// before and after, `scope` the undo scope the merge's step went to (`"person"`, or `null`
    /// for none). A refused merge changes nothing and fails with the KDM's message.
    pub fn merge_changes(&mut self, bytes: &[u8], origin: &Origin) -> Result<Value, String> {
        self.pass.reset();
        let before = self.replicated_state()?;
        let (scope, damage) = self.shared().merge_changes(bytes, origin).map_err(engine_error)?;
        let after = self.replicated_state()?;
        Ok(json!({
            "damage": damage,
            "summary": kition_kit::kdm::diff::diff_states(&before, &after).to_json(),
            "scope": scope.map(|scope| scope.as_str()),
        }))
    }

    /// What merging a draft's changes would change in the drawing now, the drawing's repair of
    /// the merged state included, as `StateDiff` JSON; nothing changes. Refuses what [`VectorDocument::merge_changes`] refuses.
    pub fn compare_changes(&self, bytes: &[u8]) -> Result<Value, String> {
        let kdm = self.session.kdm().ok_or("the drawing has no KDM state, so no draft of it")?;
        let before = kdm.kdm_state().state_json().map_err(engine_error)?;
        // The drawing's repair runs on the preview's copy: the preview is what accepting gives.
        let after = kdm.merged_state(bytes).map_err(engine_error)?;
        Ok(kition_kit::kdm::diff::diff_states(&before, &after).to_json())
    }

    /// Writes the state a snapshot holds (a checkpoint of this drawing, the Kit UI protocol's
    /// `kdmState/restore`) over the drawing by object id, as one undo step of `origin`'s scope: the
    /// engine's drawing follows. Add the blobs it references first. Nothing changes when the
    /// states are equal; another document's snapshot is refused.
    pub fn restore_state(&mut self, snapshot: &[u8], origin: &Origin) -> Result<Damage, String> {
        self.pass.reset();
        self.shared().restore_state(snapshot, origin).map_err(engine_error)
    }

    /// An agent's reply (JSON text) with every object id it holds as a value or a key named as
    /// the tool interface names it (its tool id, KitObjectModel OM9); unchanged without a KDM state,
    /// when it names no object, or when the schema declares no tool ids. The drawing keeps its own
    /// ids.
    ///
    /// The editor asks this for every agent reply (`ai/inspect`, `document/check`, `ai/run`): the
    /// tool ids are read for the objects the reply names alone (`KdmState::tool_ids_of`), not for
    /// the whole drawing's.
    pub fn model_reply(&self, value: &str) -> Result<String, String> {
        let value: Value = serde_json::from_str(value).map_err(|error| format!("the reply is not JSON: {error}"))?;
        let Some(kdm) = self.session.kdm() else { return Ok(value.to_string()) };
        let kdm_state = kdm.kdm_state();
        let mut named = std::collections::BTreeSet::new();
        objects_named(&value, &|text| Some(kition_kit::kdm::ObjectId::from_string(text)).filter(|id| kdm_state.exists(id)), &mut named);
        if named.is_empty() {
            return Ok(value.to_string());
        }
        let ids = kdm_state.tool_ids_of(&named);
        Ok(if ids.is_active() { ids.show_json(&value) } else { value }.to_string())
    }

    /// What changed since the version `since` (empty bytes: since the KDM state began), a receipt as
    /// `kition-sdk`'s `changesSince` answers it: `{"changes": StateDiff}`, or `{"changes": null,
    /// "unavailable": "<why>"}` when the kdm_state's log does not hold `since` (or there is no
    /// KDM state yet), never an empty change set in its place.
    pub fn changes_since(&self, since: &[u8]) -> Value {
        let Some(kdm) = self.session.kdm() else { return json!({ "changes": null, "unavailable": "the drawing has no KDM state yet" }) };
        let kdm_state = kdm.kdm_state();
        let since = if since.is_empty() { Ok(Version::empty()) } else { Version::decode(since) };
        match since.and_then(|since| kdm_state.changes_since(&since)) {
            Ok(changes) => json!({ "changes": changes.to_recorded_json(kdm_state.schema()) }),
            Err(error) => json!({ "changes": null, "unavailable": error.to_string() }),
        }
    }

    /// `model/describe` (KitObjectModel 1.0) as the in-page engine answers it: the same exchange
    /// `kition-vector` serves headless (`kition_kit::session::model::Exchange`).
    pub fn model_describe(&mut self) -> Result<Value, Value> {
        kition_kit::session::model::Exchange::new().describe(self).map_err(|failure| failure.to_json())
    }

    /// `model/batch`: one undo step; a failure is the error's JSON (`{"code", "index", "message"}`).
    pub fn model_batch(&mut self, request: &str) -> Result<Value, Value> {
        let request: Value = serde_json::from_str(request)
            .map_err(|failure| json!({ "code": "invalid-op", "index": null, "message": format!("the batch is not JSON: {failure}") }))?;
        kition_kit::session::model::Exchange::new().batch(self, &request, false).map_err(|failure| failure.to_json())
    }

    /// How many times the drawing left its KDM state because it refused a write or an undo (a
    /// drawing it cannot hold, or a bug). The drawing keeps working, undoing from its
    /// own history; the next shared edit makes a fresh KDM state, which collaborators must resync
    /// (its full [`VectorDocument::snapshot`]). Hosts watch this.
    pub fn kdm_resets(&self) -> u32 {
        u32::try_from(self.session.kdm_resets()).unwrap_or(u32::MAX)
    }
}

/// The objects `value` names: every string and key in it, and each `:`-separated part of one, that
/// `object` takes for an object of the drawing.
fn objects_named(
    value: &Value,
    object: &dyn Fn(&str) -> Option<kition_kit::kdm::ObjectId>,
    out: &mut std::collections::BTreeSet<kition_kit::kdm::ObjectId>,
) {
    fn add(text: &str, object: &dyn Fn(&str) -> Option<kition_kit::kdm::ObjectId>, out: &mut std::collections::BTreeSet<kition_kit::kdm::ObjectId>) {
        out.extend(object(text));
        if text.contains(':') {
            out.extend(text.split(':').filter(|part| !part.is_empty()).filter_map(object));
        }
    }
    match value {
        Value::String(text) => add(text, object, out),
        Value::Array(items) => items.iter().for_each(|item| objects_named(item, object, out)),
        Value::Object(map) => {
            for (key, item) in map {
                add(key, object, out);
                objects_named(item, object, out);
            }
        }
        _ => {}
    }
}

/// Whether an agent made one of the changes an engine exported as `bytes` (each names its origin).
fn changed_by_agent(bytes: &[u8]) -> bool {
    let changes = serde_json::from_slice::<Value>(bytes).unwrap_or_default();
    let origin = |change: &Value| Origin::decode(&change.get("origin")?.to_string());
    changes
        .get("changes")
        .and_then(Value::as_array)
        .is_some_and(|changes| changes.iter().filter_map(origin).any(|origin| origin.kind == kition_kit::kdm::OriginKind::Agent))
}

/// Encodes blobs for one wasm call's worth of blob transfer
/// ([`VectorDocument::blobs`]/[`VectorDocument::add_blobs`]): `(64-byte ASCII-hex hash, u64 LE
/// length, bytes) * N`. Every hash the KDM model produces is a 64-char hex SHA-256, so the hash
/// field needs no length prefix of its own.
fn encode_blobs(blobs: &MemoryBlobs) -> Vec<u8> {
    let mut out = Vec::new();
    let mut entries: Vec<_> = blobs.0.iter().collect();
    entries.sort_unstable_by_key(|(hash, _)| *hash);
    for (hash, data) in entries {
        out.extend_from_slice(hash.as_bytes());
        out.extend_from_slice(&(data.len() as u64).to_le_bytes());
        out.extend_from_slice(data);
    }
    out
}

/// Reverses [`encode_blobs`]; truncated or malformed input is an error, never a panic.
fn decode_blobs(bytes: &[u8]) -> Result<MemoryBlobs, String> {
    let mut map = HashMap::new();
    let mut i = 0usize;
    while i < bytes.len() {
        let hash_end = i.checked_add(64).ok_or("blob bundle: overflow")?;
        let hash = bytes.get(i..hash_end).ok_or("truncated blob bundle: hash")?;
        let hash = std::str::from_utf8(hash).map_err(|_| "blob bundle: hash is not ASCII".to_owned())?.to_owned();
        let len_end = hash_end.checked_add(8).ok_or("blob bundle: overflow")?;
        let len_bytes: [u8; 8] =
            bytes.get(hash_end..len_end).ok_or("truncated blob bundle: length")?.try_into().map_err(|_| "blob bundle: length".to_owned())?;
        let len = usize::try_from(u64::from_le_bytes(len_bytes)).map_err(|_| "blob bundle: length too large".to_owned())?;
        let data_end = len_end.checked_add(len).ok_or("blob bundle: overflow")?;
        let data = bytes.get(len_end..data_end).ok_or("truncated blob bundle: data")?;
        map.insert(hash, Arc::from(data));
        i = data_end;
    }
    Ok(MemoryBlobs(map))
}

/// The object model (`KitObjectModel 1.0`) over the document's change exchange: `kition-vector` serves
/// `model.describe` and `model.batch` headless through `kition_kit::session::model::Exchange`.
impl kition_kit::session::model::KdmStatePort for VectorDocument {
    fn model_schema(&self) -> std::sync::Arc<kition_kit::kdm::Schema> {
        <kdm_model::VectorModel as kition_kit::session::KitModel>::schema()
    }

    fn model_export(&mut self, since: &[u8]) -> Result<Vec<u8>, String> {
        self.export_changes(since)
    }

    /// The changes of a batch's model operations, among others. An agent's are refused in a file
    /// Vector does not write over, as its commands are ([`VectorDocument::refuse_foreign_write`]):
    /// nothing has changed yet, and the batch answers the refusal.
    fn model_import(&mut self, bytes: &[u8]) -> Result<(), String> {
        if let Err(refusal) = self.refuse_foreign_write()
            && changed_by_agent(bytes)
        {
            return Err(refusal);
        }
        self.import_changes(bytes).map(|_| ())
    }

    /// The images' bytes beside the changes: an agent's draft is stored, opened and merged with them,
    /// and no host keeps them for the headless kit.
    fn model_add_blobs(&mut self, blobs: &[u8]) -> Result<(), String> {
        self.add_blobs(blobs)
    }

    fn model_blobs_since(&mut self, since: &[u8]) -> Result<Vec<u8>, String> {
        self.blobs_since(since)
    }

    /// Every call kition-headless runs for the agent or the host, and every `command` operation of
    /// `model.batch`: the agent's gate first ([`crate::gate`]), and for the commands it runs in
    /// turn (a batch's steps).
    fn model_command(&mut self, command: &str, params: Value, origin: &Origin) -> Result<Value, String> {
        crate::gate::learn(|| self.commands());
        crate::gate::may_run(command, &params)?;
        let outer = self.session.step_gate.replace(crate::gate::step_gate());
        let answer = self.execute_as(command, params, origin);
        self.session.step_gate = outer;
        answer
    }

    fn model_commands(&self) -> Vec<kition_kit::KitCommand> {
        self.commands()
    }

    /// A shared drawing with no file yet (a server's headless kit opening a sync room): the
    /// KDM state alone, failing rather than falling back to an empty drawing.
    fn model_open_kdm_state(name: &str, snapshot: &[u8], blobs: &[u8]) -> Result<Self, String> {
        let blobs = decode_blobs(blobs)?;
        let mut session = crate::kit_session();
        session.open_with_kdm_state(name, &[], snapshot, blobs).map_err(engine_error)?;
        let mut doc = Self::from_session(session, name);
        doc.set_own_svg(crate::extension(name) == "svg");
        Ok(doc)
    }
}

/// The comment members (`reconcileComments`, `setCommentRole`, `setCommentName`), exported by
/// `kition_kit::export_comment_members!` beside `export_kit_document!`.
impl kition_kit::comments::CommentMembers for VectorDocument {
    /// Brings the comment threads in line with the comments part `part` the host stored (Kit UI
    /// protocol UI-R8): an SVG's part is their home, a `.kvector`'s only gives back user ids.
    fn reconcile_comments(&mut self, part: &kition_kit::kdm::comments_part::KitionComments) -> Result<Value, String> {
        let changed = self.session.reconcile_comments(part)?;
        self.keep_comments_part(part);
        Ok(json!({ "kind": if changed { "full" } else { "none" } }))
    }

    /// What the person the editor serves may do with comments (KitCommon CM-C12).
    fn set_comment_role(&mut self, role: kition_kit::comments::Role) {
        self.comment_role = role;
    }

    /// The display name of the person the editor serves: a comment whose author is only that name
    /// is theirs (KitCommon CM-C12, `kition_kit::comments::is_own`).
    fn set_comment_name(&mut self, name: &str) {
        self.comment_name = (!name.trim().is_empty()).then(|| name.to_owned());
    }
}

#[cfg(test)]
mod tests {
    use kition_kit::KitDocument;
    use serde_json::json;

    use super::*;

    fn fixture() -> Vec<u8> {
        let mut doc = VectorDocument::create("Logo.kvector", 400, 300).unwrap();
        doc.execute("shape.rectangle", json!({ "x": 40, "y": 40, "width": 120, "height": 80 })).unwrap();
        doc.save(None).unwrap()
    }

    fn extra_edit(doc: &mut VectorDocument) {
        doc.execute("shape.ellipse", json!({ "x": 200, "y": 150, "width": 60, "height": 60 })).unwrap();
        doc.execute("paint.setFill", json!({ "color": {"rgb": "#0000ff"} })).unwrap();
    }

    #[test]
    fn version_and_snapshot_force_a_kdm_state_lazily() {
        let mut doc = VectorDocument::open("Logo.kvector", &fixture()).unwrap();
        assert!(!doc.has_kdm_state(), "opening a .kvector plainly makes no KDM state");
        let version = doc.version().unwrap();
        assert!(doc.has_kdm_state());
        assert_eq!(doc.version().unwrap(), version, "asking twice makes no further KDM state");
        let snap = doc.snapshot().unwrap();
        assert!(!snap.is_empty());
    }

    #[test]
    fn undo_redo_report_done_and_damage() {
        let mut doc = VectorDocument::open("Logo.kvector", &fixture()).unwrap();
        assert!(!doc.can_undo());
        doc.execute("shape.ellipse", json!({ "x": 10, "y": 10, "width": 20, "height": 20 })).unwrap();
        assert!(doc.can_undo());
        let (done, damage) = doc.undo().unwrap();
        assert!(done);
        assert_ne!(damage, Damage::None);
        assert!(!doc.can_undo());
        assert!(doc.can_redo());
        let (done, _) = doc.redo().unwrap();
        assert!(done);
        // Undoing with nothing to undo is a normal `false`, not an error.
        doc.undo().unwrap();
        let (done, damage) = doc.undo().unwrap();
        assert!(!done);
        assert_eq!(damage, Damage::None);
    }

    #[test]
    fn execute_as_records_the_given_origin() {
        let mut doc = VectorDocument::open("Logo.kvector", &fixture()).unwrap();
        let origin = Origin::person("user:agent-1");
        doc.execute_as("shape.ellipse", json!({ "x": 10, "y": 10, "width": 20, "height": 20 }), &origin).unwrap();
        assert!(doc.can_undo());
    }

    /// An agent's and the host's calls through the person's editor get the check kition-headless
    /// gives every call: a value in a form the command's schema does not take is refused, naming
    /// the parameter, and nothing changes.
    #[test]
    fn an_agents_and_the_hosts_calls_are_checked_against_the_schema() {
        let mut doc = VectorDocument::open("Logo.kvector", &fixture()).unwrap();
        let before = doc.version().unwrap();
        for origin in [Origin::agent("agent:helper"), Origin::system("host")] {
            let refused = doc.execute_as("layer.new", json!({ "name": 5 }), &origin).unwrap_err();
            assert!(refused.contains("`layer.new`") && refused.contains("name"), "{refused}");
            assert_eq!(doc.version().unwrap(), before, "a refused call changes nothing");
        }
        doc.execute_as("layer.new", json!({ "name": "Notes" }), &Origin::system("host")).unwrap();
        assert_ne!(doc.version().unwrap(), before, "the declared form runs");
    }

    /// `docId` is `None` before any KDM state exists, and the KDM state's own id (not the file's
    /// `name`, and stable across a save/reopen with that same KDM state) once one does.
    #[test]
    fn doc_id_is_none_until_a_kdm_state_exists_then_the_kdm_state_own_id() {
        let mut doc = VectorDocument::open("Logo.kvector", &fixture()).unwrap();
        assert_eq!(doc.doc_id(), None, "no KDM state yet");
        doc.version().unwrap(); // makes the KDM state lazily
        let id = doc.doc_id().unwrap_or_else(|| panic!("doc_id should be set once a KDM state exists"));
        assert!(!id.is_empty());
        assert_eq!(doc.doc_id().as_deref(), Some(id.as_str()), "stable across further asks");

        let bytes = doc.save(None).unwrap();
        let snapshot = doc.snapshot().unwrap();
        let blobs = doc.blobs().unwrap();
        let reopened = VectorDocument::open_with_kdm_state("Logo.kvector", &bytes, &snapshot, &blobs).unwrap();
        assert_eq!(reopened.doc_id(), Some(id), "the reopened KDM state keeps the same document id");
    }

    /// With no file yet (empty bytes), the KDM state alone opens: a peer's full change export
    /// becomes the same drawing, same identity, and it saves as a new `.kvector`.
    #[test]
    fn a_kdm_state_opens_without_a_file() {
        let mut a = VectorDocument::open("Logo.kvector", &fixture()).unwrap();
        extra_edit(&mut a);
        let changes = a.export_changes(&[]).unwrap();
        let mut b = VectorDocument::open_with_kdm_state("Shared.kvector", &[], &changes, &a.blobs().unwrap()).unwrap();
        assert_eq!(b.doc_id(), a.doc_id());
        assert_eq!(b.version().unwrap(), a.version().unwrap());
        assert!(!b.dirty());
        assert!(VectorDocument::open("Shared.kvector", &b.save(None).unwrap()).is_ok());
        assert!(VectorDocument::open_with_kdm_state("Shared.kvector", &[], b"not a KDM state", &[]).is_err());
    }

    #[test]
    fn blobs_round_trip_through_encode_and_decode() {
        let mut a = MemoryBlobs::default();
        a.0.insert("a".repeat(64), Arc::from(b"hello".as_slice()));
        a.0.insert("b".repeat(64), Arc::from(b"".as_slice()));
        let bytes = encode_blobs(&a);
        let b = decode_blobs(&bytes).unwrap();
        assert_eq!(b.0.len(), 2);
        assert_eq!(b.0.get(&"a".repeat(64)).map(|v| v.as_ref()), Some(b"hello".as_ref()));
        assert_eq!(b.0.get(&"b".repeat(64)).map(|v| v.as_ref()), Some(b"".as_ref()));
    }

    /// How many objects the drawing shows, layers and groups included.
    fn object_count(doc: &VectorDocument) -> usize {
        fn walk(node: &Value) -> usize {
            1 + node["children"].as_array().into_iter().flatten().map(walk).sum::<usize>()
        }
        doc.inspect().unwrap()["layers"].as_array().into_iter().flatten().map(walk).sum()
    }

    /// A draft of `doc` (a KDM state opened from its snapshot) with one more ellipse, and its
    /// changes since the fork.
    fn draft_changes(doc: &mut VectorDocument) -> Vec<u8> {
        let base = doc.version().unwrap();
        let mut draft = VectorDocument::open_with_kdm_state("Logo.kvector", &[], &doc.snapshot().unwrap(), &doc.blobs().unwrap()).unwrap();
        assert!(draft.has_kdm_state());
        draft.execute("shape.ellipse", json!({ "x": 300, "y": 200, "width": 30, "height": 30 })).unwrap();
        draft.export_changes(&base).unwrap()
    }

    /// The engine's own drawing, id-blind, as the KDM state holds it.
    fn view(doc: &VectorDocument) -> Value {
        kdm_model::normalize(&kdm_model::shared_part(&doc.session.active().unwrap().doc))
    }

    /// The kinds of the objects of the drawing's first layer, bottom first.
    fn kinds(doc: &VectorDocument) -> Vec<String> {
        let d = &doc.session.active().unwrap().doc;
        d.layers[0].children().unwrap().iter().map(|n| n.kind_label().to_owned()).collect()
    }

    /// A draft merges in as one step of the person's Undo: the engine's drawing follows, the edits
    /// made here meanwhile stay (a recolour, and an ellipse added to the layer the draft adds a
    /// rectangle to: both land, this side's first, data model 6.6 D6/D7), Undo gives back the
    /// exact state before and Redo the exact merged state, and a refused merge changes nothing.
    #[test]
    fn a_draft_merges_in_as_one_undo_step_and_the_drawing_follows() {
        let mut doc = VectorDocument::open("Logo.kvector", &fixture()).unwrap();
        let base = doc.version().unwrap();
        let mut draft = VectorDocument::open_with_kdm_state("Logo.kvector", &[], &doc.snapshot().unwrap(), &doc.blobs().unwrap()).unwrap();
        draft.execute("shape.rectangle", json!({ "x": 300, "y": 200, "width": 30, "height": 30 })).unwrap();
        let changes = draft.export_changes(&base).unwrap();
        // Meanwhile, here: the fixture's rectangle is recoloured, and an ellipse is added.
        doc.execute("edit.selectAll", json!({})).unwrap();
        doc.execute("paint.setFill", json!({ "color": {"rgb": "#00ff00"} })).unwrap();
        doc.execute("edit.deselectAll", json!({})).unwrap();
        doc.execute("shape.ellipse", json!({ "x": 200, "y": 150, "width": 60, "height": 60 })).unwrap();
        doc.execute("edit.deselectAll", json!({})).unwrap();
        assert_eq!(kinds(&doc), ["Rectangle", "Ellipse"]);
        let (state, drawing) = (doc.replicated_state().unwrap(), view(&doc));
        let before = object_count(&doc);
        let origin = Origin::person("person:local");
        let answer = doc.merge_changes(&changes, &origin).unwrap();
        assert_ne!(answer["damage"], json!("none"), "{answer}");
        assert!(answer["summary"].is_object(), "{answer}");
        assert_eq!(object_count(&doc), before + 1, "the engine's drawing follows the merge");
        assert_eq!(kinds(&doc), ["Rectangle", "Ellipse", "Rectangle"], "both are there, this side's first");
        let (merged, merged_drawing) = (doc.replicated_state().unwrap(), view(&doc));
        assert!(doc.dirty());
        assert!(doc.undo().unwrap().0);
        assert_eq!(object_count(&doc), before, "one undo takes the whole draft back");
        assert_eq!(doc.replicated_state().unwrap()["objects"], state["objects"], "the edit made here stays");
        assert_eq!(doc.replicated_state().unwrap(), state, "undo gives back the exact state before");
        assert_eq!(view(&doc), drawing, "and the engine's drawing before");
        assert!(doc.redo().unwrap().0);
        assert_eq!(object_count(&doc), before + 1, "redo brings the draft back");
        assert_eq!(doc.replicated_state().unwrap(), merged, "redo gives back the exact merged state");
        assert_eq!(view(&doc), merged_drawing);
        let at = doc.version().unwrap();
        assert!(doc.merge_changes(b"not changes", &origin).is_err());
        assert_eq!(doc.version().unwrap(), at, "a refused merge changes nothing");
    }

    /// An agent's draft merges as one step of the person's Undo (KitModel M12a), the origin the
    /// editor passes (`draft/merge` records the agent): the person's Undo takes it back, the
    /// agent's has nothing to take.
    #[test]
    fn an_agents_draft_is_one_step_of_the_persons_undo() {
        let mut doc = VectorDocument::open("Logo.kvector", &fixture()).unwrap();
        let changes = draft_changes(&mut doc);
        let state = doc.replicated_state().unwrap();
        let agent = Origin::agent("agent:helper");
        let answer = doc.merge_changes(&changes, &agent).unwrap();
        assert_eq!(answer["scope"], json!("person"), "{answer}");
        let merged = doc.replicated_state().unwrap();
        assert!(doc.execute_as("edit.undo", json!({}), &agent).is_err(), "the agent's Undo has nothing to take");
        assert_eq!(doc.replicated_state().unwrap(), merged);
        assert!(doc.undo().unwrap().0, "the person's Undo takes the draft");
        assert_eq!(doc.replicated_state().unwrap(), state);
        let kdm = doc.session.kdm().unwrap();
        assert_eq!(kdm.steps(kition_vector_engine::UndoScope::Agent), (0, 0), "the KDM state holds no step of the agent");
        assert_eq!(kdm.steps(kition_vector_engine::UndoScope::Person).1, 1, "the person's Redo holds the draft");
    }

    /// Comparing a draft names what merging it would do and changes nothing.
    #[test]
    fn comparing_a_draft_names_what_the_merge_does_and_changes_nothing() {
        let mut doc = VectorDocument::open("Logo.kvector", &fixture()).unwrap();
        let changes = draft_changes(&mut doc);
        let (version, before) = (doc.version().unwrap(), object_count(&doc));
        let preview = doc.compare_changes(&changes).unwrap();
        assert_eq!(doc.version().unwrap(), version, "comparing changes nothing");
        assert_eq!(object_count(&doc), before);
        let answer = doc.merge_changes(&changes, &Origin::person("person:local")).unwrap();
        assert_eq!(answer["summary"], preview, "the comparison named what the merge did: {answer}");
        assert!(doc.compare_changes(b"not changes").is_err());
    }

    /// The id of the drawing's layer named `name`.
    fn layer_named(doc: &VectorDocument, name: &str) -> u64 {
        let d = &doc.session.active().unwrap().doc;
        d.layers.iter().find(|l| l.name.as_deref() == Some(name)).map(|l| l.id.0).unwrap_or_else(|| panic!("no layer {name}"))
    }

    /// regressions/issue-draft-preview-repaired: the preview runs the drawing's repair. A draft
    /// adds an ellipse and a guide on the layer "Notes", which is deleted here meanwhile; the
    /// merge's repair drops the guide on the deleted layer, and the preview names what the merge
    /// does (the ellipse alone), not what the draft's changes alone would.
    #[test]
    fn comparing_a_draft_runs_the_drawings_repair() {
        let mut doc = VectorDocument::open("Logo.kvector", &fixture()).unwrap();
        doc.execute("layer.new", json!({ "name": "Notes" })).unwrap();
        let base = doc.version().unwrap();
        let mut draft = VectorDocument::open_with_kdm_state("Logo.kvector", &[], &doc.snapshot().unwrap(), &doc.blobs().unwrap()).unwrap();
        let notes = layer_named(&draft, "Notes");
        draft.execute("guide.add", json!({ "vertical": true, "position": 120, "layer": notes })).unwrap();
        // The ellipse goes on the first layer, which stays.
        let first = draft.session.active().unwrap().doc.layers.iter().find(|l| l.name.as_deref() != Some("Notes")).map(|l| l.id.0).unwrap();
        draft.execute("layer.setCurrent", json!({ "id": first })).unwrap();
        draft.execute("shape.ellipse", json!({ "x": 300, "y": 200, "width": 30, "height": 30 })).unwrap();
        let changes = draft.export_changes(&base).unwrap();
        let notes = layer_named(&doc, "Notes");
        doc.execute("layer.delete", json!({ "id": notes })).unwrap();
        let guides = doc.session.active().unwrap().doc.guides.len();

        let kdm = doc.session.kdm().unwrap();
        let now = kdm.kdm_state().state_json().unwrap();
        let unrepaired = kition_kit::kdm::diff::diff_states(&now, &kdm.kdm_state().merged_state(&changes).unwrap()).to_json();
        let preview = doc.compare_changes(&changes).unwrap();
        assert_ne!(preview, unrepaired, "the repair changes what the merge does");
        let merged = doc.session.kdm().unwrap().merged_state(&changes).unwrap();
        let answer = doc.merge_changes(&changes, &Origin::person("person:local")).unwrap();
        assert_eq!(answer["summary"], preview, "the preview named what the merge did: {answer}");
        assert_eq!(doc.replicated_state().unwrap(), merged, "the preview's merged state is the state after merging");
        assert_eq!(doc.session.active().unwrap().doc.guides.len(), guides, "the guide on the deleted layer went");
    }

    /// An earlier state (a checkpoint's snapshot) is written over the drawing by object id as one
    /// undo step: the KDM state holds that state again, with the same ids, and Undo takes it back.
    #[test]
    fn a_restored_state_keeps_the_ids_and_undoes_as_one_step() {
        use kition_kit::kdm::{ActorId, KdmState};
        use kition_kit::session::KitModel;
        let mut doc = VectorDocument::open("Logo.kvector", &fixture()).unwrap();
        doc.version().unwrap();
        let checkpoint = doc.snapshot().unwrap();
        let before = object_count(&doc);
        extra_edit(&mut doc);
        assert_eq!(object_count(&doc), before + 1);
        let (edited, edited_drawing) = (doc.replicated_state().unwrap(), view(&doc));
        let origin = Origin::person("person:local");
        assert_ne!(doc.restore_state(&checkpoint, &origin).unwrap(), Damage::None);
        assert_eq!(object_count(&doc), before, "the engine's drawing follows the restore");
        let then = KdmState::load(<kdm_model::VectorModel as KitModel>::schema(), &checkpoint, ActorId::random()).unwrap().state_json().unwrap();
        assert_eq!(doc.replicated_state().unwrap()["objects"], then["objects"], "the checkpoint's objects, under their ids");
        let at = doc.version().unwrap();
        let (restored, restored_drawing) = (doc.replicated_state().unwrap(), view(&doc));
        assert_eq!(doc.restore_state(&checkpoint, &origin).unwrap(), Damage::None, "the same state again changes nothing");
        assert_eq!(doc.version().unwrap(), at);
        assert!(doc.undo().unwrap().0);
        assert_eq!(object_count(&doc), before + 1, "one undo takes the restore back");
        assert_eq!(doc.replicated_state().unwrap(), edited, "undo gives back the exact state before the restore");
        assert_eq!(view(&doc), edited_drawing, "and the engine's drawing before");
        assert!(doc.redo().unwrap().0);
        assert_eq!(doc.replicated_state().unwrap(), restored, "redo gives back the exact restored state");
        assert_eq!(view(&doc), restored_drawing);
        let mut other = VectorDocument::open("Logo.kvector", &fixture()).unwrap();
        assert!(doc.restore_state(&other.snapshot().unwrap(), &origin).is_err(), "another document's state is refused");
    }

    /// An agent's reply names objects by their tool ids; text that merely holds an id stays.
    #[test]
    fn a_reply_names_objects_by_their_tool_ids() {
        let mut doc = VectorDocument::open("Logo.kvector", &fixture()).unwrap();
        let state = doc.replicated_state().unwrap();
        let artboard = state["objects"]
            .as_object()
            .unwrap()
            .iter()
            .find(|(_, object)| object["$type"] == "Artboard")
            .map(|(id, _)| id.clone())
            .unwrap_or_else(|| panic!("an artboard object: {state}"));
        let shown: Value =
            serde_json::from_str(&doc.model_reply(&json!({ "target": artboard, "note": format!("about {artboard}") }).to_string()).unwrap()).unwrap();
        assert!(shown["target"].as_str().is_some_and(|id| id.starts_with("artboard:")), "{shown}");
        assert_eq!(shown["note"], json!(format!("about {artboard}")), "text that holds an id stays");
        assert!(doc.model_reply("not json").is_err());
    }

    /// `modelReply` reads the tool ids of the objects a reply names alone: in a drawing of many
    /// objects, a reply naming one, or every one, gives the ids the whole drawing's give; a reply
    /// naming none comes back unchanged.
    #[test]
    fn a_reply_names_the_objects_it_holds_as_the_whole_drawings_ids_do() {
        let mut doc = VectorDocument::open("Logo.kvector", &fixture()).unwrap();
        for k in 0..200 {
            doc.execute("shape.rectangle", json!({ "x": k % 20 * 15, "y": k / 20 * 15, "width": 10, "height": 10 })).unwrap();
        }
        let state = doc.replicated_state().unwrap();
        let objects: Vec<String> = state["objects"].as_object().unwrap().keys().cloned().collect();
        assert!(objects.len() > 200, "{}", objects.len());
        let whole = |doc: &VectorDocument, reply: &Value| {
            kition_kit::kdm::tool_ids::ToolIds::of_kdm_state(doc.session.kdm().unwrap().kdm_state()).show_json(reply)
        };
        let node =
            objects.iter().find(|id| state["objects"][id.as_str()]["$type"] == "Node").unwrap_or_else(|| panic!("a node object: {state}")).clone();
        for reply in [
            json!({ "target": node, "note": format!("about {node}") }),
            json!({ "objects": objects }),
            json!({ "changed": Value::Object([(node.clone(), json!({ "objectId": node }))].into_iter().collect()) }),
        ] {
            let shown: Value = serde_json::from_str(&doc.model_reply(&reply.to_string()).unwrap()).unwrap();
            assert_eq!(shown, whole(&doc, &reply), "the same tool ids as the whole drawing's");
            assert_ne!(shown, reply, "the reply names objects: {shown}");
        }
        let plain = json!({ "summary": "Logo", "names": ["Rectangle", "Ellipse"], "count": 201 });
        assert_eq!(serde_json::from_str::<Value>(&doc.model_reply(&plain.to_string()).unwrap()).unwrap(), plain, "a reply naming none stays");
    }

    /// A receipt names what changed since a version; one the drawing has no KDM state for, or a
    /// version that is no version, is unavailable, never an empty change set.
    #[test]
    fn changes_since_a_version_answer_what_changed() {
        let mut doc = VectorDocument::open("Logo.kvector", &fixture()).unwrap();
        let none = doc.changes_since(&[]);
        assert!(none["changes"].is_null() && none["unavailable"].is_string(), "{none}");
        let since = doc.version().unwrap();
        extra_edit(&mut doc);
        let answer = doc.changes_since(&since);
        assert!(answer["changes"].is_object(), "{answer}");
        let now = doc.version().unwrap();
        let nothing = doc.changes_since(&now);
        assert!(nothing["changes"].is_object(), "{nothing}");
        assert_ne!(answer["changes"], nothing["changes"], "the edit is in the receipt since before it");
        let refused = doc.changes_since(b"not a version");
        assert!(refused["changes"].is_null() && refused["unavailable"].is_string(), "{refused}");
    }

    /// `modelDescribe` answers the object model with the engine's commands.
    #[test]
    fn model_describe_answers_the_object_model() {
        let mut doc = VectorDocument::open("Logo.kvector", &fixture()).unwrap();
        let described = doc.model_describe().unwrap();
        assert_eq!(described["capability"], "KitObjectModel 1.0");
        assert!(described["commands"].as_array().unwrap().iter().any(|command| command["id"] == "shape.ellipse"));
    }

    /// `modelBatch` runs a batch's command on the engine's drawing, which Undo takes back, and
    /// refuses a request that is not JSON.
    #[test]
    fn model_batch_runs_its_command_on_the_drawing() {
        let mut doc = VectorDocument::open("Logo.kvector", &fixture()).unwrap();
        let before = object_count(&doc);
        let request = json!({ "ops": [{ "op": "command", "id": "shape.ellipse", "params": { "x": 10, "y": 10, "width": 20, "height": 20 } }] });
        doc.model_batch(&request.to_string()).unwrap();
        assert_eq!(object_count(&doc), before + 1);
        assert!(doc.undo().unwrap().0);
        assert_eq!(object_count(&doc), before, "undo takes the batch's command back");
        let refused = doc.model_batch("not json").unwrap_err();
        assert_eq!(refused["code"], "invalid-op", "{refused}");
    }

    #[test]
    fn decode_blobs_rejects_truncated_input_without_panicking() {
        assert!(decode_blobs(&[1, 2, 3]).is_err());
        assert!(decode_blobs(&"a".repeat(64).into_bytes()).is_err(), "hash with no length");
        let mut malformed = "a".repeat(64).into_bytes();
        malformed.extend_from_slice(&u64::MAX.to_le_bytes());
        assert!(decode_blobs(&malformed).is_err(), "a length claiming more data than exists");
    }

    /// A `.kvector` saved with its KDM state reopens as that KDM state: same version, same
    /// rendered pixels, not dirty, and it takes new edits (which undo) at once.
    #[test]
    fn a_drawing_reopens_with_its_stored_kdm_state() {
        let mut a = VectorDocument::open("Logo.kvector", &fixture()).unwrap();
        extra_edit(&mut a);
        let bytes = a.save(None).unwrap();
        let (snapshot, blobs) = (a.snapshot().unwrap(), a.blobs().unwrap());
        let version = a.version().unwrap();

        let mut b = VectorDocument::open_with_kdm_state("Logo.kvector", &bytes, &snapshot, &blobs).unwrap();
        assert!(b.has_kdm_state());
        assert_eq!(b.version().unwrap(), version);
        assert_eq!(b.render(0.0, 0.0, 1.0, b.width(), b.height()).unwrap(), a.render(0.0, 0.0, 1.0, a.width(), a.height()).unwrap());
        assert!(!b.dirty());
        assert!(!b.can_undo());
        extra_edit(&mut b);
        assert!(b.dirty());
        assert_ne!(b.version().unwrap(), version);
        assert!(b.undo().unwrap().0);
        assert!(VectorDocument::open("Logo.kvector", &b.save(None).unwrap()).is_ok(), "it still saves as .kvector");
    }

    /// A damaged (or missing) stored KDM state never stops the file from opening: it opens plainly,
    /// never as a blank drawing.
    #[test]
    fn a_damaged_stored_kdm_state_opens_the_file_plainly() {
        let bytes = fixture();
        let a = VectorDocument::open("Logo.kvector", &bytes).unwrap();
        for (snapshot, blobs) in [(&b"not a snapshot"[..], &[][..]), (&[][..], &[1u8, 2, 3][..])] {
            let doc = VectorDocument::open_with_kdm_state("Logo.kvector", &bytes, snapshot, blobs).unwrap();
            assert_eq!((doc.width(), doc.height()), (a.width(), a.height()));
            assert!(!doc.has_kdm_state(), "the file opened plainly");
        }
        assert!(VectorDocument::open_with_kdm_state("Logo.kvector", b"not a drawing", b"not a snapshot", &[]).is_err());
    }

    /// `a` saves with its KDM state; `b` opens with it, so both start from the same KDM state
    /// identity. `a` edits further;
    /// `b.importChanges(a.exportChanges(b.version()))` converges `b` to the same replicated
    /// state as `a`, through the public SDK surface alone.
    #[test]
    fn two_documents_converge_through_export_and_import_changes() {
        let mut a = VectorDocument::open("Logo.kvector", &fixture()).unwrap();
        extra_edit(&mut a);
        let bytes = a.save(None).unwrap();
        let snapshot = a.snapshot().unwrap();
        let blobs = a.blobs().unwrap();

        let mut b = VectorDocument::open_with_kdm_state("Logo.kvector", &bytes, &snapshot, &blobs).unwrap();
        assert_eq!(b.version().unwrap(), a.version().unwrap(), "b starts from a's own KDM state");

        a.execute("shape.rectangle", json!({ "x": 300, "y": 200, "width": 50, "height": 50 })).unwrap();

        let since = b.version().unwrap();
        let changes = a.export_changes(&since).unwrap();
        b.add_blobs(&a.blobs().unwrap()).unwrap();
        b.import_changes(&changes).unwrap();

        assert_eq!(a.version().unwrap(), b.version().unwrap());
        assert_eq!(
            a.render(0.0, 0.0, 1.0, a.width(), a.height()).unwrap(),
            b.render(0.0, 0.0, 1.0, b.width(), b.height()).unwrap(),
            "converged KDM states render the same drawing"
        );
    }
    /// `kition-vector` serves the object model through `KdmStatePort`: a command and a model edit in
    /// batches reach the engine, and a read-only batch refuses writes.
    #[test]
    fn serves_the_object_model_over_its_change_exchange() {
        use kition_kit::session::model::{Exchange, ModelErrorCode};
        use serde_json::{Value, json};

        let mut doc = VectorDocument::open("Logo.kvector", &fixture()).unwrap();
        let mut exchange = Exchange::new();
        let described = exchange.describe(&mut doc).unwrap();
        assert_eq!(described["capability"], "KitObjectModel 1.0");
        assert!(described["commands"].as_array().unwrap().iter().any(|command| command["id"] == "shape.ellipse"));

        let command = json!({ "ops": [{ "op": "command", "id": "shape.ellipse", "params": { "x": 10, "y": 10, "width": 20, "height": 20 } }] });
        assert_eq!(exchange.batch(&mut doc, &command, true).unwrap_err().code, ModelErrorCode::ReadOnly);
        let before = doc.version().unwrap();
        exchange.batch(&mut doc, &command, false).unwrap();
        assert_ne!(doc.version().unwrap(), before, "the command ran in the engine");

        let load = |exchange: &mut Exchange, doc: &mut VectorDocument, target: &str, field: &str| -> Value {
            let answer = exchange.batch(doc, &json!({ "ops": [], "load": [{ "target": target, "fields": [field] }] }), false).unwrap();
            answer["loaded"][0]["fields"][field].clone()
        };
        let nodes = load(&mut exchange, &mut doc, "root", "nodes");
        let node = nodes[0]["object"].as_str().unwrap().to_owned();
        let lock = json!({ "ops": [{ "op": "set", "target": node, "field": "locked", "value": true }] });
        exchange.batch(&mut doc, &lock, false).unwrap();
        assert_eq!(load(&mut Exchange::new(), &mut doc, &node, "locked"), true);
    }
}
