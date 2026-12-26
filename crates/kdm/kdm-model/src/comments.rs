//! Comment threads on a drawing (KitModel M23, KitCommon CM-C): the shared `CommentThread` and
//! `Comment` objects of `kition_kit::kdm::comment`, beside the drawing in its KDM state (nothing in
//! the drawing points at a thread). A `.kvector` file keeps them in its content, and so does the
//! `.kvector` file an SVG carries as its editing data ([`crate::file`]); an SVG without editing
//! data has none.
//!
//! The seven commands are kition-sdk's (`kition_kit::comments`): their ids (`thread:…`,
//! `comment:…`), parameters, answers, author and time are the same in every kit; the drawing
//! gives only its anchor ([`VectorAnchors`]), `kdm.CommentAnchor` with two forms:
//!
//! - on objects: `{ ids: ["shape:…", …], point?, quote?, label? }`; the pin follows the first
//!   object that is still in the drawing: at `point` from its frame's top-left corner, or at its
//!   frame's top-right corner without one. `quote` is the words of the first object's type that
//!   were selected when the thread was made: the thread is on the object and carries them (a
//!   drawing does not anchor a thread to a range of an object's characters).
//! - on an artboard: `{ page: "artboard:…", point, label? }`, `point` from the artboard's
//!   top-left corner.
//!
//! The anchor names objects and artboards by their tool ids (`shape:<n>`, `artboard:<n>`), the ids
//! an agent and the editor read, which a save and an open keep; a thread whose objects (or
//! artboard) are all gone is `orphaned` in `comment.list` and keeps its anchor.

use kition_kit::comments::Anchors;
use kition_kit::kdm::comment::{self, AnchorPoint, CommentAnchor, CommentThread};
use kition_kit::kdm::{ActorId, DocId, KdmError, KdmState, Origin, Tx};
use kition_kit::session::{KitError, KitModel};
use kition_vector_doc::{Document, NodeId};
use serde_json::{Map, Value, json};

/// The longest anchor label, in characters.
pub const MAX_LABEL: usize = 200;
/// The most objects one anchor names.
pub const MAX_ANCHOR_IDS: usize = 100;
/// The longest quote, in characters.
pub const MAX_QUOTE: usize = 2000;
/// The largest coordinate of an anchor's point.
const MAX_COORDINATE: f64 = 1.0e7;

/// The form an anchor is refused with.
const FORM: &str = "`anchor` is { ids: [\"shape:…\"], point?: { x, y }, quote?, label? } on objects, or { page: \"artboard:…\", point: { x, y }, label? } on an artboard";

fn invalid(message: impl std::fmt::Display) -> KitError {
    KitError::new(format!("invalid-params: {message}"))
}

fn not_found(message: impl std::fmt::Display) -> KitError {
    KitError::new(format!("not-found: {message}"))
}

/// The number of `text` written `<prefix><n>`.
fn number(text: &str, prefix: &str) -> Option<u64> {
    text.strip_prefix(prefix).filter(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())).and_then(|n| n.parse().ok())
}

/// The object `id` (`shape:<n>`) names in `doc`, when it is there and is not a layer.
pub fn object(doc: &Document, id: &str) -> Option<NodeId> {
    let node = NodeId(number(id, "shape:")?);
    doc.node(node).filter(|n| !n.is_layer()).map(|_| node)
}

/// The artboard `id` (`artboard:<n>`) names in `doc`, when it is there.
pub fn artboard<'a>(doc: &'a Document, id: &str) -> Option<&'a kition_vector_doc::Artboard> {
    let n = number(id, "artboard:")?;
    doc.artboards.iter().find(|a| u64::from(a.id) == n)
}

/// Where a thread may sit on a drawing (see the module): what the comment commands take as their
/// `anchor`. `doc` is the drawing it is checked against; the catalogue's has none.
#[derive(Clone, Copy, Default)]
pub struct VectorAnchors<'a> {
    pub doc: Option<&'a Document>,
}

impl Anchors for VectorAnchors<'_> {
    fn schema(&self) -> Value {
        json!({
            "type": "object",
            "additionalProperties": false,
            "x-khp-type": "kdm.CommentAnchor",
            "description": "Where the thread is: { ids, point?, quote?, label? } on objects (the pin follows the first one), or { page, point, label? } at a point of an artboard",
            "properties": {
                "ids": { "type": "array", "items": { "type": "string", "description": "an object's `shape:…` id" }, "description": "The objects the thread is about (`shape:…`, as vector_inspect reads them)" },
                "page": { "type": "string", "description": "The artboard (`artboard:…`) the point is on" },
                "point": { "type": "object", "additionalProperties": false, "description": "{ x, y } in px: from the first object's top-left corner, else from the artboard's; the object's top-right corner when absent", "properties": {
                    "x": { "type": "number", "unit": "px", "required": true },
                    "y": { "type": "number", "unit": "px", "required": true },
                } },
                "quote": { "type": "string", "description": "The words of the first object's type the thread is about, as they were when it was made (with `ids` only)" },
                "label": { "type": "string", "description": "A short name of the place, shown with the thread" },
            },
        })
    }

    fn notation(&self) -> String {
        "{ ids: string[], point?: { x, y }, quote?: string, label?: string } | { page: string, point: { x, y }, label?: string }".to_owned()
    }

    fn check(&self, _tx: &Tx<'_>, value: &Value) -> kition_kit::session::Result<CommentAnchor> {
        let doc = self.doc.ok_or_else(|| invalid("no drawing to anchor the thread on"))?;
        anchor(doc, value)
    }
}

/// A drawing's anchor (see the module): objects, or an artboard and a point.
pub fn anchor(doc: &Document, value: &Value) -> kition_kit::session::Result<CommentAnchor> {
    let Value::Object(fields) = value else { return Err(invalid(FORM)) };
    if let Some(key) = fields.keys().filter(|key| !matches!(key.as_str(), "ids" | "page" | "point" | "quote" | "label")).min() {
        return Err(invalid(format!("`anchor.{key}` is not a member of a drawing's anchor: {FORM}")));
    }
    let mut ids: Vec<String> = Vec::new();
    match fields.get("ids") {
        None | Some(Value::Null) => {}
        Some(Value::Array(items)) => {
            if items.len() > MAX_ANCHOR_IDS {
                return Err(invalid(format!("`anchor.ids` names more than {MAX_ANCHOR_IDS} objects")));
            }
            for item in items {
                let text = item.as_str().ok_or_else(|| invalid("`anchor.ids` holds objects' `shape:…` ids (strings)"))?;
                if number(text, "shape:").is_none() {
                    return Err(invalid(format!("`anchor.ids` holds {text}: it takes objects' `shape:…` ids")));
                }
                object(doc, text).ok_or_else(|| not_found(format!("the drawing has no object {text}")))?;
                if !ids.iter().any(|id| id == text) {
                    ids.push(text.to_owned());
                }
            }
        }
        Some(_) => return Err(invalid(FORM)),
    }
    let page = match fields.get("page") {
        None | Some(Value::Null) => None,
        Some(Value::String(page)) => {
            artboard(doc, page).ok_or_else(|| not_found(format!("the drawing has no artboard {page}")))?;
            Some(page.clone())
        }
        Some(_) => return Err(invalid(FORM)),
    };
    let point = match fields.get("point") {
        None | Some(Value::Null) => None,
        Some(Value::Object(point)) if point.keys().all(|key| key == "x" || key == "y") => {
            let member = |key: &str| point.get(key).and_then(Value::as_f64).filter(|value| value.is_finite() && value.abs() <= MAX_COORDINATE);
            let (Some(x), Some(y)) = (member("x"), member("y")) else { return Err(invalid("`anchor.point` is { x, y } in px")) };
            Some(AnchorPoint { x, y })
        }
        Some(_) => return Err(invalid("`anchor.point` is { x, y } in px")),
    };
    if ids.is_empty() && (page.is_none() || point.is_none()) {
        return Err(invalid(FORM));
    }
    let label = match fields.get("label") {
        None | Some(Value::Null) => None,
        Some(Value::String(label)) if label.chars().count() > MAX_LABEL => {
            return Err(invalid(format!("`anchor.label` is longer than {MAX_LABEL} characters")));
        }
        Some(Value::String(label)) => Some(label.clone()).filter(|label| !label.trim().is_empty()),
        Some(_) => return Err(invalid("`anchor.label` is a string")),
    };
    let quote = match fields.get("quote") {
        None | Some(Value::Null) => None,
        Some(Value::String(_)) if ids.is_empty() => return Err(invalid("`anchor.quote` is the words of an object's type: it needs `anchor.ids`")),
        Some(Value::String(quote)) if quote.chars().count() > MAX_QUOTE => {
            return Err(invalid(format!("`anchor.quote` is longer than {MAX_QUOTE} characters")));
        }
        Some(Value::String(quote)) => Some(quote.clone()).filter(|quote| !quote.trim().is_empty()),
        Some(_) => return Err(invalid("`anchor.quote` is a string")),
    };
    // A point on objects is the objects'; the artboard goes with a point on it only.
    let page = if ids.is_empty() { page } else { None };
    Ok(CommentAnchor { ids, point, page, quote, label, ..CommentAnchor::default() })
}

/// Whether a thread's place is still in `doc`: one of its objects, else its artboard.
pub fn placed(doc: &Document, anchor: &CommentAnchor) -> bool {
    if !anchor.ids.is_empty() {
        return anchor.ids.iter().any(|id| object(doc, id).is_some());
    }
    anchor.page.as_deref().is_some_and(|page| artboard(doc, page).is_some())
}

/// `comment.list { resolved?, author? }` → `{ threads }`: kition-sdk's list (each thread's
/// `thread:…` id, its anchor as written, its comments in order with their `comment:…` ids), with
/// `orphaned: true` on a thread whose objects (or artboard) are all gone from `doc` (CM-C4).
pub fn list(doc: &Document, kdm_state: &KdmState, params: &Value) -> kition_kit::session::Result<Value> {
    let mut listed = kition_kit::comments::list(kdm_state, params)?;
    for thread in listed.get_mut("threads").and_then(Value::as_array_mut).into_iter().flatten() {
        let anchor = thread.get("anchor").cloned().and_then(|anchor| serde_json::from_value::<CommentAnchor>(anchor).ok());
        let orphaned = anchor.is_none_or(|anchor| !placed(doc, &anchor));
        if orphaned && let Some(fields) = thread.as_object_mut() {
            fields.insert("orphaned".into(), json!(true));
        }
    }
    Ok(listed)
}

/// The threads `kdm_state` holds, empty when it has none (or no comment types).
pub fn threads(kdm_state: &KdmState) -> Vec<CommentThread> {
    comment::threads(kdm_state).unwrap_or_default()
}

/// `threads` alone in a KDM state of their own: what [`crate::VectorSession::take_comments`] takes
/// them from when no file is at hand.
pub fn state_of(threads: &[CommentThread]) -> kition_kit::session::Result<KdmState> {
    let origin = Origin::system("import");
    KdmState::create_with(crate::VectorModel::schema(), DocId::new(), ActorId::random(), &origin, |tx| write_threads(tx, threads))
        .map(|(kdm_state, ())| kdm_state)
        .map_err(|error| KitError::new(error.to_string()))
}

/// Writes `threads` into the transaction as they are, each thread and comment under its own object
/// id: what a file keeps and a new KDM state of the same drawing starts with. A thread or comment
/// whose id the KDM state holds already is left as it is.
pub fn write_threads(tx: &mut Tx<'_>, threads: &[CommentThread]) -> Result<(), KdmError> {
    for thread in threads {
        if tx.exists(&thread.id) {
            continue;
        }
        let mut fields = Map::new();
        fields.insert("anchor".into(), thread.anchor.clone());
        fields.insert("resolved".into(), Value::Bool(thread.resolved));
        tx.create_with_id(comment::COMMENT_THREAD_TYPE, &thread.id, fields)?;
        let mut at = 0;
        for c in &thread.comments {
            if tx.exists(&c.id) {
                continue;
            }
            let mut fields = Map::new();
            fields.insert("author".into(), Value::String(c.author.clone()));
            if let Some(name) = &c.name {
                fields.insert("name".into(), Value::String(name.clone()));
            }
            if let Some(created) = &c.created {
                fields.insert("created".into(), Value::String(created.clone()));
            }
            tx.create_with_id(comment::COMMENT_TYPE, &c.id, fields)?;
            if !c.body.is_empty() {
                tx.text_insert(&c.id, "body", 0, &c.body)?;
            }
            tx.list_insert(&thread.id, "comments", at, &c.id)?;
            at += 1;
        }
    }
    Ok(())
}
