//! The ids an agent reads and writes (decision D1): `shape:<n>` for every object on the canvas
//! (a path, a text, a group, an image, a symbol instance, …), `layer:<n>` for a layer or sublayer,
//! `artboard:<n>`, and `swatch:<key>`, `style:<key>`, `symbol:<key>`, `pattern:<key>` for the
//! drawing's named resources (`<key>` is the resource's persistent identity). A bare number, a
//! name or the selection names nothing for an agent.

use kition_vector_doc::{Document, NodeId, NodeKind};
use serde_json::Value;

use crate::Result;
use crate::cmd::bad;

/// An object's typed id: `layer:<n>` for a layer, `shape:<n>` for anything else.
pub fn node(doc: &Document, id: NodeId) -> String {
    match doc.node(id) {
        Some(n) if n.is_layer() => layer(id),
        _ => shape(id),
    }
}

pub fn shape(id: NodeId) -> String {
    format!("shape:{}", id.0)
}

pub fn layer(id: NodeId) -> String {
    format!("layer:{}", id.0)
}

/// The number of `text` written `<prefix><n>`.
fn number(text: &str, prefix: &str) -> Option<u64> {
    text.strip_prefix(prefix).filter(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())).and_then(|n| n.parse().ok())
}

/// What a value that names no object of the expected kind is told: the one form.
fn refused(cmd: &str, member: &str, v: &Value, form: &str) -> crate::EngineError {
    bad(cmd, format!("`{member}` is {v}: it takes {form}, as vector_inspect reads it"))
}

/// An object (`shape:<n>`) of the drawing.
pub fn parse_shape(doc: &Document, cmd: &str, member: &str, v: &Value) -> Result<NodeId> {
    let Some(text) = v.as_str() else { return Err(refused(cmd, member, v, "an object's `shape:…` id")) };
    if number(text, "layer:").is_some() {
        return Err(bad(cmd, format!("`{member}` is {text}, a layer: it takes an object's `shape:…` id (a layer command takes the layer)")));
    }
    let id = number(text, "shape:").map(NodeId).ok_or_else(|| refused(cmd, member, v, "an object's `shape:…` id"))?;
    match doc.node(id) {
        Some(n) if !n.is_layer() => Ok(id),
        _ => Err(bad(cmd, format!("`{member}` is {text}: the drawing has no object {text}; read the ids again with vector_inspect"))),
    }
}

/// A layer or sublayer (`layer:<n>`) of the drawing.
pub fn parse_layer(doc: &Document, cmd: &str, member: &str, v: &Value) -> Result<NodeId> {
    let Some(text) = v.as_str() else { return Err(refused(cmd, member, v, "a layer's `layer:…` id")) };
    let id = number(text, "layer:").map(NodeId).ok_or_else(|| refused(cmd, member, v, "a layer's `layer:…` id"))?;
    match doc.node(id) {
        Some(n) if n.is_layer() => Ok(id),
        _ => Err(bad(cmd, format!("`{member}` is {text}: the drawing has no layer {text}; read the ids again with vector_inspect"))),
    }
}

/// Where new objects go: a layer (`layer:…`) or a group (`shape:…` of a group).
pub fn parse_parent(doc: &Document, cmd: &str, member: &str, v: &Value) -> Result<NodeId> {
    let text = v.as_str().unwrap_or_default();
    if text.starts_with("layer:") {
        return parse_layer(doc, cmd, member, v);
    }
    let id = parse_shape(doc, cmd, member, v).map_err(|_| refused(cmd, member, v, "a layer's `layer:…` id or a group's `shape:…` id"))?;
    match doc.node(id).map(|n| &n.kind) {
        Some(NodeKind::Group { .. }) => Ok(id),
        _ => Err(bad(cmd, format!("`{member}` is {text}, which holds no objects: it takes a layer's `layer:…` id or a group's `shape:…` id"))),
    }
}

/// The required `ids`: one or more objects, each once.
pub fn parse_shapes(doc: &Document, cmd: &str, p: &Value) -> Result<Vec<NodeId>> {
    let list = match p.get("ids") {
        Some(Value::Array(list)) if !list.is_empty() => list,
        Some(v) => return Err(bad(cmd, format!("`ids` is {v}: it takes a list of one or more `shape:…` ids, as [\"shape:4\"]"))),
        None => return Err(bad(cmd, "`ids` is missing: name the objects as a list of `shape:…` ids, as [\"shape:4\"]")),
    };
    let mut ids = Vec::with_capacity(list.len());
    for v in list {
        let id = parse_shape(doc, cmd, "ids", v)?;
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    Ok(ids)
}

/// The required `ids`: one or more layers, each once.
pub fn parse_layers(doc: &Document, cmd: &str, p: &Value) -> Result<Vec<NodeId>> {
    let list = match p.get("ids") {
        Some(Value::Array(list)) if !list.is_empty() => list,
        Some(v) => return Err(bad(cmd, format!("`ids` is {v}: it takes a list of one or more `layer:…` ids, as [\"layer:1\"]"))),
        None => return Err(bad(cmd, "`ids` is missing: name the layers as a list of `layer:…` ids, as [\"layer:1\"]")),
    };
    let mut ids = Vec::with_capacity(list.len());
    for v in list {
        let id = parse_layer(doc, cmd, "ids", v)?;
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    Ok(ids)
}

/// The required single object `id`.
pub fn parse_one(doc: &Document, cmd: &str, p: &Value) -> Result<NodeId> {
    match p.get("id") {
        Some(v) => parse_shape(doc, cmd, "id", v),
        None => Err(bad(cmd, "`id` is missing: name the object by its `shape:…` id, as \"shape:4\"")),
    }
}

/// An artboard (`artboard:<n>`): the form the engine's artboard commands take, checked.
pub fn parse_artboard(doc: &Document, cmd: &str, member: &str, v: &Value) -> Result<String> {
    let text = v.as_str().unwrap_or_default();
    match number(text, "artboard:") {
        Some(n) if doc.artboards.iter().any(|a| u64::from(a.id) == n) => Ok(text.to_owned()),
        Some(_) => Err(bad(cmd, format!("`{member}` is {text}: the drawing has no artboard {text}; read the ids again with vector_inspect"))),
        None => Err(refused(cmd, member, v, "an artboard's `artboard:…` id")),
    }
}

pub fn artboard(id: u32) -> String {
    format!("artboard:{id}")
}

/// A named resource's typed id: `<prefix><key>`, the key its persistent identity.
pub fn keyed(prefix: &str, key: &str) -> String {
    format!("{prefix}{key}")
}

/// The name of the resource `v` names (`<prefix><key>`) among `(key, name)` pairs.
pub fn parse_keyed<'a>(
    cmd: &str,
    member: &str,
    v: &Value,
    prefix: &str,
    what: &str,
    mut entries: impl Iterator<Item = (&'a str, &'a str)>,
) -> Result<String> {
    let text = v.as_str().unwrap_or_default();
    let Some(key) = text.strip_prefix(prefix).filter(|key| !key.is_empty()) else {
        return Err(bad(cmd, format!("`{member}` is {v}: it takes a {what}'s `{prefix}…` id, as vector_inspect reads it")));
    };
    entries
        .find(|(k, _)| *k == key)
        .map(|(_, name)| name.to_owned())
        .ok_or_else(|| bad(cmd, format!("`{member}` is {text}: the drawing has no {what} {text}; read the ids again with vector_inspect")))
}

pub fn parse_swatch(doc: &Document, cmd: &str, member: &str, v: &Value) -> Result<String> {
    parse_keyed(cmd, member, v, "swatch:", "swatch", doc.swatches.iter().map(|s| (s.uid.0.as_str(), s.name.as_str())))
}

pub fn parse_style(doc: &Document, cmd: &str, member: &str, v: &Value) -> Result<String> {
    parse_keyed(cmd, member, v, "style:", "graphic style", doc.graphic_styles.iter().map(|s| (s.uid.0.as_str(), s.name.as_str())))
}

pub fn parse_symbol(doc: &Document, cmd: &str, member: &str, v: &Value) -> Result<String> {
    parse_keyed(cmd, member, v, "symbol:", "symbol", doc.symbols.iter().map(|s| (s.uid.0.as_str(), s.name.as_str())))
}

pub fn parse_pattern(doc: &Document, cmd: &str, member: &str, v: &Value) -> Result<String> {
    parse_keyed(cmd, member, v, "pattern:", "pattern", doc.patterns.iter().map(|s| (s.uid.0.as_str(), s.name.as_str())))
}

/// The typed id of the swatch named `name`, if it has one.
pub fn swatch(doc: &Document, name: &str) -> Option<String> {
    doc.swatches.iter().find(|s| s.name == name && !s.uid.0.is_empty()).map(|s| keyed("swatch:", &s.uid.0))
}

pub fn style(doc: &Document, name: &str) -> Option<String> {
    doc.graphic_styles.iter().find(|s| s.name == name && !s.uid.0.is_empty()).map(|s| keyed("style:", &s.uid.0))
}

pub fn symbol(doc: &Document, name: &str) -> Option<String> {
    doc.symbols.iter().find(|s| s.name == name && !s.uid.0.is_empty()).map(|s| keyed("symbol:", &s.uid.0))
}

pub fn pattern(doc: &Document, name: &str) -> Option<String> {
    doc.patterns.iter().find(|s| s.name == name && !s.uid.0.is_empty()).map(|s| keyed("pattern:", &s.uid.0))
}
