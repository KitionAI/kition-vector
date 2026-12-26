//! [`VectorSession`]: one drawing's KDM state, its [`VectorModel`] view and its blobs, for the
//! engine's command bridge.
//!
//! It is `kition_kit::session::KitSession<VectorModel>`'s flow (transactions, per-actor undo, the
//! change exchange, the post-merge repair through [`KitModel::validate`], the view patched through
//! [`KitModel::apply`]) on concrete parts, as Kition Photo's and Slide's sessions do: the engine
//! must enumerate, ship and garbage-collect the image blobs, which `KitSession`'s boxed blob store
//! does not allow. Edits are diff-bridged: the engine changes its own [`Document`], and
//! [`VectorSession::record`] writes what changed as one transaction ([`write_changes`]), then
//! adopts it as the view. Everything here is `Send`. The documents it takes are the
//! [`crate::shared_part`] of the engine's (the caller strips the editing person's own layers).

use std::collections::BTreeSet;
use std::sync::Arc;

use kition_kit::kdm::comment::CommentThread;
use kition_kit::kdm::{ActorId, DocId, KdmError, KdmState, ObjectId, Origin, Tx, UndoScope, Version};
use kition_kit::session::{BlobSource, Damage, KitModel, MemoryBlobs};
use kition_vector_doc::Document;

use crate::blob_gc::{BlobIndex, Moved};
use crate::{Ids, Result, VectorModel, kit_err, normalize, read_document, write_changes, write_document};

/// One open drawing as a KDM state and the engine's view of it. See the module docs.
pub struct VectorSession {
    kdm_state: KdmState,
    live: bool,
    model: VectorModel,
    blobs: MemoryBlobs,
    /// Which blobs are still needed ([`crate::blob_gc`]); the rest are dropped after each change.
    index: BlobIndex,
    /// The hashes each record, import, undo and redo started referencing, with the version right
    /// after it, for [`VectorSession::blobs_since`] (chronological, so `since` cleanly splits it
    /// into "already has" and "needs"; trimmed with the store).
    blob_log: Vec<(Version, Vec<String>)>,
}

impl std::fmt::Debug for VectorSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VectorSession").field("doc", &self.kdm_state.doc_id()).field("actor", &self.kdm_state.actor()).finish_non_exhaustive()
    }
}

impl VectorSession {
    /// A new KDM state holding `document`, written in its creating transaction (not an undo step).
    /// The view is `document` itself, with its own local ids.
    pub fn create(document: &Arc<Document>) -> Result<Self> {
        Self::create_with_threads(document, &[])
    }

    /// [`VectorSession::create`] holding `threads` too, each under its own ids: the comment
    /// threads of the drawing's file, or of the KDM state this one takes the place of.
    pub fn create_with_threads(document: &Arc<Document>, threads: &[CommentThread]) -> Result<Self> {
        let mut blobs = MemoryBlobs::default();
        let mut ids = Ids::default();
        let (mut kdm_state, ()) = KdmState::create_with(VectorModel::schema(), DocId::new(), ActorId::random(), &Origin::system("create"), |tx| {
            write_document(tx, document, &mut ids, &mut blobs)?;
            crate::comments::write_threads(tx, threads)
        })
        .map_err(kit_err)?;
        kdm_state.take_changed();
        let index = BlobIndex::build(&kdm_state);
        let model = VectorModel::from_parts(document.clone(), ids);
        Ok(Self { kdm_state, live: false, model, blobs, index, blob_log: Vec::new() })
    }

    /// Opens a snapshot (or a full change export) of another KDM state as a new KDM state of a fresh
    /// actor. `blobs` must hold the blobs it references.
    pub fn open_snapshot(bytes: &[u8], blobs: MemoryBlobs) -> Result<Self> {
        let mut kdm_state = KdmState::load(VectorModel::schema(), bytes, ActorId::random()).map_err(kit_err)?;
        kdm_state.take_changed();
        let model = VectorModel::load(&kdm_state, &blobs)?;
        let mut index = BlobIndex::build(&kdm_state);
        // Blobs handed over beside the snapshot may be for changes replayed next (a host's
        // stored commits): they wait like blobs a peer adds.
        index.protect(blobs.0.keys().cloned());
        let mut session = Self { kdm_state, live: false, model, blobs, index, blob_log: Vec::new() };
        session.index.collect_garbage(&mut session.blobs);
        Ok(session)
    }

    /// The view: the drawing as of the last record, undo, redo or import.
    pub fn document(&self) -> &Arc<Document> {
        self.model.document()
    }

    /// A checkpoint uses the same local IDs a cold reader assigns in tree order.
    /// The open editor keeps its own handles, including IDs shared by concurrent creations.
    pub fn checkpoint_document(&self) -> Result<Document> {
        read_document(&self.kdm_state, &self.blobs).map(|(drawing, _)| drawing).map_err(kit_err)
    }

    pub fn model(&self) -> &VectorModel {
        &self.model
    }

    /// Writes what differs between the view and `after` as one transaction of `origin`, then
    /// makes `after` the view. Answers how many undo steps that made: 1, or 0 when nothing
    /// replicated changed or `origin` is a `system`/`import` one (never an undo step). On failure
    /// nothing is written and the view is unchanged.
    pub fn record(&mut self, origin: &Origin, after: &Arc<Document>) -> Result<u32> {
        let mut ids = self.model.ids().clone();
        let before = self.kdm_state.version();
        let (model, blobs) = (&self.model, &mut self.blobs);
        let result = self.kdm_state.transact(origin, |tx| write_changes(tx, model.document(), after, &mut ids, blobs).map(|_| ()));
        let changed = self.kdm_state.take_changed();
        if let Err(error) = result {
            self.index.collect_garbage(&mut self.blobs);
            return Err(kit_err(error));
        }
        let moved = self.index.update(&self.kdm_state, &changed);
        self.model.adopt(after.clone(), ids);
        let wrote = self.kdm_state.version() != before;
        let scope = UndoScope::of(origin.kind).filter(|_| wrote);
        self.log_added(moved.added.iter().cloned());
        if let Some(scope) = scope {
            self.index.push_step(scope, moved);
        }
        self.index.collect_garbage(&mut self.blobs);
        Ok(u32::from(scope.is_some()))
    }

    /// Writes comment threads ([`crate::comments`]) as one transaction of `origin`, which is no
    /// undo step of anyone's whatever its kind (comments are not part of the drawing's undo): `f`
    /// gets the view the anchors are checked against. The view is unchanged. On failure nothing
    /// is written.
    pub fn write_comments<R>(&mut self, origin: &Origin, f: impl FnOnce(&VectorModel, &mut Tx<'_>) -> Result<R>) -> Result<R> {
        let origin = Origin::new(kition_kit::kdm::OriginKind::System, origin.principal.clone()).with_label("comment");
        let model = &self.model;
        let mut failed = None;
        let result = self.kdm_state.transact(&origin, |tx| {
            f(model, tx).map_err(|error| {
                let reason = error.to_string();
                failed = Some(error);
                KdmError::Engine(reason)
            })
        });
        let changed = self.kdm_state.take_changed();
        self.index.update(&self.kdm_state, &changed);
        self.index.collect_garbage(&mut self.blobs);
        result.map_err(|error| failed.unwrap_or_else(|| kit_err(error)))
    }

    /// Makes this KDM state's comment threads and comments those of `file` (a `.kvector` file's
    /// content, opened as a KDM state of the same document: [`crate::file::kdm_state_of`]): the
    /// threads `file` lacks are deleted, its own are written, as one `system` transaction labelled
    /// `import` that is no undo step. The drawing is untouched. What a host's reopen does when the
    /// file changed since the KDM state was stored: a `.kvector` holds its comments, and the file
    /// wins (data model 7.3). Answers whether anything changed.
    pub fn take_comments(&mut self, file: &KdmState) -> Result<bool> {
        use kition_kit::session::{state, write_state};
        let is_comment = |object: &serde_json::Value| {
            kition_kit::kdm::comment::is_comment_type(object.get("$type").and_then(serde_json::Value::as_str).unwrap_or_default())
        };
        let before = state(&self.kdm_state)?;
        let mut after = before.clone();
        after.retain(|_, object| !is_comment(object));
        after.extend(state(file)?.into_iter().filter(|(_, object)| is_comment(object)));
        if before == after {
            return Ok(false);
        }
        let schema = VectorModel::schema();
        let result = self
            .kdm_state
            .transact(&Origin::system("import"), |tx| write_state(tx, &schema, &before, &after).map_err(|error| KdmError::Engine(error.to_string())));
        let changed = self.kdm_state.take_changed();
        self.index.update(&self.kdm_state, &changed);
        self.index.collect_garbage(&mut self.blobs);
        result.map_err(kit_err)?;
        Ok(true)
    }

    /// Brings the comment threads in line with the comments part the host stored
    /// ([`kition_kit::comments::reconciled`]: the part wins for `home`, an SVG's; it only gives back
    /// user ids for `mirror`, a `.kvector`'s), as one `system` transaction labelled `comments` that
    /// is no undo step. The drawing is untouched. Answers whether anything changed.
    pub fn reconcile_comments(&mut self, part: &kition_kit::kdm::comments_part::KitionComments) -> Result<bool> {
        use kition_kit::session::{state, write_state};
        let before = state(&self.kdm_state)?;
        let schema = VectorModel::schema();
        let after = kition_kit::comments::reconciled(&before, &schema, part)?;
        if before == after {
            return Ok(false);
        }
        let result = self.kdm_state.transact(&Origin::system("comments"), |tx| {
            write_state(tx, &schema, &before, &after).map_err(|error| KdmError::Engine(error.to_string()))
        });
        let changed = self.kdm_state.take_changed();
        self.index.update(&self.kdm_state, &changed);
        self.index.collect_garbage(&mut self.blobs);
        result.map_err(kit_err)?;
        Ok(true)
    }

    /// The comment threads the KDM state holds ([`crate::comments::threads`]).
    pub fn threads(&self) -> Vec<CommentThread> {
        crate::comments::threads(&self.kdm_state)
    }

    /// Whether the KDM state holds `document`'s content, compared id-blind ([`normalize`]) as
    /// [`read_document`] reads both back. Errs if `document` cannot be written to a KDM state.
    pub fn holds(&self, document: &Document) -> Result<bool> {
        let mut blobs = MemoryBlobs::default();
        let mut ids = Ids::default();
        let (scratch, ()) = KdmState::create_with(VectorModel::schema(), DocId::new(), ActorId::random(), &Origin::system("create"), |tx| {
            write_document(tx, document, &mut ids, &mut blobs).map(|_| ())
        })
        .map_err(kit_err)?;
        let (theirs, _) = read_document(&scratch, &blobs).map_err(kit_err)?;
        let (mine, _) = read_document(&self.kdm_state, &self.blobs).map_err(kit_err)?;
        Ok(normalize(&theirs) == normalize(&mine))
    }

    /// Makes `document` the view when it holds exactly the view's content with the view's ids
    /// (see [`VectorModel::adopt_equal`]). Answers whether it did.
    pub fn adopt_equal(&mut self, document: &Arc<Document>) -> bool {
        self.model.adopt_equal(document)
    }

    /// Undoes this KDM state's last undo step in `scope` (never imports or repairs, and never the
    /// other scope's steps, Kition platform KitModel 1.1 M12a), repairs the result and patches the
    /// view. Answers whether there was one, and the damage.
    pub fn undo_in(&mut self, scope: UndoScope) -> Result<(bool, Damage)> {
        self.step_in(scope, true).map(|(steps, damage)| (steps > 0, damage))
    }

    pub fn redo_in(&mut self, scope: UndoScope) -> Result<(bool, Damage)> {
        self.step_in(scope, false).map(|(steps, damage)| (steps > 0, damage))
    }

    /// [`VectorSession::undo_in`] (`undo`) or [`VectorSession::redo_in`], answering how many of
    /// `scope`'s steps the KDM state took off its stack: the steps it passed over (they changed
    /// nothing any more) and the one it took back, or 0 when it took none. A caller that keeps a
    /// history of its own beside the KDM state's counts its steps with it.
    pub fn step_in(&mut self, scope: UndoScope, undo: bool) -> Result<(usize, Damage)> {
        let can = if undo { self.can_undo_in(scope) } else { self.can_redo_in(scope) };
        if !can {
            return Ok((0, Damage::None));
        }
        let outcome = if undo { self.kdm_state.undo_in(scope) } else { self.kdm_state.redo_in(scope) }.map_err(kit_err)?;
        let (damage, moved) = self.settle();
        let steps = if outcome.is_done() { outcome.steps() } else { 0 };
        if steps > 0 {
            self.log_added(moved.added.iter().cloned());
            // The steps passed over joined the one taken back: one step moves to the other stack.
            for _ in 1..steps {
                self.index.drop_top(scope, undo);
            }
            if undo {
                self.index.undone(scope, moved);
            } else {
                self.index.redone(scope, moved);
            }
        }
        self.index.collect_garbage(&mut self.blobs);
        Ok((steps, damage?))
    }

    /// Whether `scope` has an undo step to take: one of this KDM state's, not trimmed by
    /// [`VectorSession::retain_steps`].
    pub fn can_undo_in(&self, scope: UndoScope) -> bool {
        self.kdm_state.can_undo_in(scope) && self.index.undo_steps(scope) > 0
    }

    pub fn can_redo_in(&self, scope: UndoScope) -> bool {
        self.kdm_state.can_redo_in(scope) && self.index.redo_steps(scope) > 0
    }

    /// Keeps only the newest `undo` undo steps and the next `redo` redo steps of `scope` reachable
    /// (the engine history's own) and drops the blobs only older steps needed: this is what keeps a
    /// long session's images bounded.
    pub fn retain_steps(&mut self, scope: UndoScope, undo: usize, redo: usize) {
        self.index.retain(scope, undo, redo);
        self.index.collect_garbage(&mut self.blobs);
        let blobs = &self.blobs;
        self.blob_log.retain(|(_, hashes)| hashes.iter().any(|hash| blobs.0.contains_key(hash)));
    }

    /// Undo and redo steps of `scope` reachable: those [`VectorSession::retain_steps`] left that
    /// the KDM state still holds (it keeps the newest of each scope only).
    pub fn steps(&self, scope: UndoScope) -> (usize, usize) {
        let kdm_state = &self.kdm_state;
        (self.index.undo_steps(scope).min(kdm_state.undo_depth(scope)), self.index.redo_steps(scope).min(kdm_state.redo_depth(scope)))
    }

    /// Imports remote or stored changes (their blobs added first, [`VectorSession::add_blobs`]),
    /// repairs the merged state and patches the view. An import whose repair or view load fails
    /// has still imported its changes: [`VectorSession::view_loaded`] tells whether the view
    /// followed.
    pub fn import_changes(&mut self, bytes: &[u8]) -> Result<Damage> {
        use kition_kit::kdm::live_port::LiveRequest;
        if let Some(request) = LiveRequest::from_import(bytes) {
            request.apply(&mut self.kdm_state, |tx, changed| crate::validate::validate(tx, changed).map(drop)).map_err(kit_err)?;
            self.live = true;
            let changed = self.kdm_state.take_changed();
            let moved = self.index.update(&self.kdm_state, &changed);
            self.log_added(moved.added);
            return self.refresh(&changed);
        }
        self.kdm_state.import_changes(bytes).map_err(kit_err)?;
        let (damage, moved) = self.settle();
        self.log_added(moved.added.iter().cloned());
        self.index.imported();
        self.index.collect_garbage(&mut self.blobs);
        damage
    }

    /// Takes a draft's changes (made on a fork of this KDM state) in as one transaction of `origin`
    /// (`KdmState::merge_changes_repaired`), the drawing's repair of the merged state inside it: one
    /// undo step of the person (data model 6.6 D9, KitModel M12a: also for an agent's draft, the
    /// person accepted it) unless `origin` is a `system` or `import` one, so one undo gives back the
    /// exact state before. Patches the view as an import does; add the draft's blobs first
    /// ([`VectorSession::add_blobs`]). Answers the undo scope the step went to and the damage. A
    /// refused merge, or one whose repair fails, changes nothing.
    pub fn merge_changes(&mut self, bytes: &[u8], origin: &Origin) -> Result<(Option<UndoScope>, Damage)> {
        let merged = self
            .kdm_state
            .merge_changes_repaired(bytes, origin, |tx, changed| crate::validate::validate(tx, changed).map(|_| ()))
            .map_err(kit_err)?;
        self.took_in(merged.scope)
    }

    /// Writes the state `snapshot` holds (a snapshot or content of this drawing, as a host's
    /// checkpoint keeps it) over the KDM state as one transaction of `origin`, keyed by object id
    /// (`kition_kit::session::write_state`), so every object the two share keeps its id, the
    /// drawing's repair inside it: one undo step of its scope unless `origin` is a `system` or
    /// `import` one. Nothing changes when the states are equal. Refuses another document's
    /// snapshot. Add the blobs it references first.
    pub fn restore_state(&mut self, snapshot: &[u8], origin: &Origin) -> Result<(Option<UndoScope>, Damage)> {
        let schema = VectorModel::schema();
        let loaded = KdmState::load(Arc::clone(&schema), snapshot, ActorId::random()).map_err(kit_err)?;
        if loaded.doc_id() != self.kdm_state.doc_id() {
            return Err(kit_err(KdmError::WrongDocument { expected: self.kdm_state.doc_id().to_string(), found: loaded.doc_id().to_string() }));
        }
        let (now, then) = (kition_kit::session::state(&self.kdm_state)?, kition_kit::session::state(&loaded)?);
        if now == then {
            return Ok((None, Damage::None));
        }
        // A restore whose repair takes back all it wrote records nothing: no change, no step.
        let result = self.kdm_state.transact_unless_unchanged(origin, |tx| {
            kition_kit::session::write_state(tx, &schema, &now, &then).map_err(crate::kdm_err)?;
            // The drawing's validation reads the whole state, not the objects changed.
            crate::validate::validate(tx, &BTreeSet::new()).map(|_| ())
        });
        match result {
            Ok(((), changed)) => self.took_in(UndoScope::of(origin.kind).filter(|_| changed)),
            Err(error) => {
                self.kdm_state.take_changed();
                Err(kit_err(error))
            }
        }
    }

    /// The replicated state merging `bytes` (a draft's changes) would give, the drawing's repair
    /// included as [`VectorSession::merge_changes`] runs it (`KdmState::merged_state_repaired`), so
    /// a draft's preview is what accepting it gives. Nothing changes.
    pub fn merged_state(&self, bytes: &[u8]) -> Result<serde_json::Value> {
        self.kdm_state.merged_state_repaired(bytes, |tx, changed| crate::validate::validate(tx, changed).map(|_| ())).map_err(kit_err)
    }

    /// After a merge or a restore wrote its one transaction (its repair in it): patches the view
    /// as an import does, and counts the transaction as an undo step of `scope`, the scope the
    /// KDM state recorded the step in (`None`: no step, for a `system` or `import` origin or a merge
    /// or restore that changed nothing). A failed view load is the error, as an import's is: the
    /// transaction stays ([`VectorSession::view_loaded`] tells whether the view followed).
    fn took_in(&mut self, scope: Option<UndoScope>) -> Result<(Option<UndoScope>, Damage)> {
        let (damage, moved) = self.settle();
        self.log_added(moved.added.iter().cloned());
        if let Some(scope) = scope {
            self.index.push_step(scope, moved);
        }
        self.index.imported();
        self.index.collect_garbage(&mut self.blobs);
        damage.map(|damage| (scope, damage))
    }

    /// Whether the view matches the KDM state as it is now (its own read succeeds).
    pub fn view_loaded(&self) -> bool {
        read_document(&self.kdm_state, &self.blobs).is_ok()
    }

    /// The blobs a peer at `since` needs to reach this session's current state: the hashes
    /// logged for a version `since` does not include, still in the store. An empty `since`
    /// answers every blob the current state references (a creating transaction or a snapshot is
    /// never logged).
    pub fn blobs_since(&self, since: &Version) -> Vec<(String, Arc<[u8]>)> {
        if *since == Version::empty() {
            return self.index.referenced().into_iter().filter_map(|hash| self.blobs.0.get(&hash).cloned().map(|bytes| (hash, bytes))).collect();
        }
        let mut seen = BTreeSet::new();
        let mut out = Vec::new();
        for (version, hashes) in &self.blob_log {
            if since.includes(version) {
                continue;
            }
            for hash in hashes {
                if seen.insert(hash.clone())
                    && let Some(bytes) = self.blobs.0.get(hash)
                {
                    out.push((hash.clone(), bytes.clone()));
                }
            }
        }
        out
    }

    fn log_added(&mut self, added: impl IntoIterator<Item = String>) {
        let added: Vec<String> = added.into_iter().collect();
        if !added.is_empty() {
            self.blob_log.push((self.kdm_state.version(), added));
        }
    }

    pub fn export_changes(&self, since: &Version) -> Result<Vec<u8>> {
        self.kdm_state.export_changes(since).map_err(kit_err)
    }

    pub fn version(&self) -> Version {
        self.kdm_state.version()
    }

    pub fn snapshot(&self) -> Result<Vec<u8>> {
        self.kdm_state.snapshot().map_err(kit_err)
    }

    pub fn state_hash(&self) -> Result<String> {
        self.kdm_state.state_hash().map_err(kit_err)
    }

    pub fn doc_id(&self) -> DocId {
        self.kdm_state.doc_id()
    }

    pub fn live(&self) -> bool {
        self.live
    }

    pub fn kdm_state(&self) -> &KdmState {
        &self.kdm_state
    }

    /// The blobs the KDM state references or an undo, redo or pending import can still need.
    pub fn blobs(&self) -> &MemoryBlobs {
        &self.blobs
    }

    /// Adds blobs (from a peer, before importing its changes): kept until changes reference them
    /// (or for a while, see `BlobIndex::imported`). Blobs the state already references that were
    /// missing (they arrived after their changes) reload the images that show them; answers
    /// whether the view changed.
    pub fn add_blobs(&mut self, blobs: &MemoryBlobs) -> bool {
        let mut late = false;
        for (hash, bytes) in &blobs.0 {
            if !self.blobs.0.contains_key(hash) {
                late |= self.index.references(hash);
                self.blobs.0.insert(hash.clone(), bytes.clone());
            }
        }
        self.index.protect(blobs.0.keys().cloned());
        if !late {
            return false;
        }
        let images: BTreeSet<ObjectId> = self.kdm_state.objects_of_type("Image").into_iter().collect();
        self.refresh(&images).is_ok()
    }

    /// As `KitSession`'s: repairs what changed in a `system` transaction (not an undo step), then
    /// patches the view with both; the view follows the KDM state even if the repair fails. Also
    /// answers which blobs moved (the index is updated either way).
    fn settle(&mut self) -> (Result<Damage>, Moved) {
        let mut changed = self.kdm_state.take_changed();
        let repaired = if changed.is_empty() {
            Ok(())
        } else {
            let mut kit_error = None;
            let result = self.kdm_state.transact(&Origin::system("repair"), |tx: &mut Tx<'_>| {
                VectorModel::validate(tx, &changed).map(|_| ()).map_err(|error| {
                    let message = error.to_string();
                    kit_error = Some(error);
                    KdmError::Engine(message)
                })
            });
            match (result, kit_error) {
                (_, Some(error)) => Err(error),
                (result, None) => result.map_err(kit_err),
            }
        };
        changed.extend(self.kdm_state.take_changed());
        let moved = self.index.update(&self.kdm_state, &changed);
        let damage = self.refresh(&changed).and_then(|damage| repaired.map(|()| damage));
        (damage, moved)
    }

    fn refresh(&mut self, changed: &BTreeSet<ObjectId>) -> Result<Damage> {
        if changed.is_empty() {
            return Ok(Damage::None);
        }
        let blobs: &dyn BlobSource = &self.blobs;
        self.model.apply(&self.kdm_state, changed, blobs)
    }
}
