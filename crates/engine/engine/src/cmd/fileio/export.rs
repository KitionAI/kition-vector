//! `file.export`, `file.serialize`, `file.exportSelection`, `file.exportForOffice`.

use std::borrow::Cow;
use std::collections::HashSet;
use std::sync::Arc;

use kition_vector_doc::{Document, Node, NodeId, NodeKind};
use serde_json::{Value, json};

use crate::DocState;

use super::super::*;
use super::encode::single_artboard;
use super::{ARTBOARD_PARAMS, Format, default_name, encode, encode_all, encode_with_warnings, merge, writable, write_encoded, write_or_return};

pub(super) fn serialize(s: &mut Session, p: &Value) -> Result<Value> {
    let f = writable("file.serialize", Some(str_param(p, "format").unwrap_or("kvector")), None)?;
    let expanded = expand_presets(s, "file.serialize", p)?;
    let p = &*expanded;
    let doc = &*source(s, f, p, "file.serialize")?;
    let enc = encode_all(doc, f.id, p)?;
    let files = enc.named(doc, &default_name(doc, f.extensions[0]));
    let (main, linked) = files.split_at(enc.files.len());
    // Text formats come back as text; an SVG in UTF-16 or ISO 8859-1 also as its bytes.
    let data = |bytes: &[u8]| match f.id {
        "svg" => {
            let text = kition_vector_svg::text_of(bytes).unwrap_or_else(|_| String::from_utf8_lossy(bytes));
            let mut v = json!({ "text": text });
            if text.as_bytes() != bytes {
                v["dataBase64"] = json!(kition_vector_format::base64_encode(bytes));
            }
            v
        }
        _ => json!({ "dataBase64": kition_vector_format::base64_encode(bytes) }),
    };
    let mut out = merge(data(main.first().map_or(&[][..], |m| &m.1)), json!({ "warnings": enc.warnings }));
    if main.len() > 1 {
        out["files"] = main.iter().map(|(name, bytes)| merge(json!({ "name": name }), data(bytes))).collect();
    }
    if !linked.is_empty() {
        out["linked"] =
            linked.iter().map(|(name, bytes)| json!({ "name": name, "dataBase64": kition_vector_format::base64_encode(bytes) })).collect();
    }
    Ok(out)
}

/// The formats `file.export` writes, each named by its extension (the manifest's `exports`, and
/// the values `format` takes). The kit's own `.kvector` is not an export: `file.saveCopy` writes it.
pub const EXPORTS: &[&str] =
    &["svg", "svgz", "pdf", "ai", "png", "jpg", "webp", "gif", "tiff", "bmp", "tga", "psd", "txt", "dxf", "eps", "emf", "wmf"];

/// The encoders' own names for what `file.export` names otherwise (`file.serialize`, Save As and
/// the other exports keep them): refused here, each with the parameter to use.
const RENAMED: &[(&str, &str)] =
    &[("range", "pages"), ("artboard", "pages"), ("artboards", "pages"), ("ppi", "dpi"), ("selectedOnly", "ids"), ("selectionOnly", "ids")];

/// The palette options PNG takes with `colors` (an indexed PNG), as GIF does.
const PALETTE_KEYS: &[&str] = &["colors", "reduction", "dither", "ditherAmount", "transparency", "matte"];

/// Does `key` apply to an export as `f`? Every parameter that does not is refused (KitCommon CM-F3).
fn applies(f: &Format, key: &str) -> bool {
    match key {
        "format" | "path" | "ids" | "acknowledgeLoss" => true,
        // The artboards: every format but text (its stories) and .ai (a page per artboard, always).
        "pages" => !matches!(f.id, "txt" | "ai"),
        "dpi" => f.raster,
        "useArtboards" if matches!(f.id, "pdf" | "dxf") => true,
        _ if RENAMED.iter().any(|(old, _)| *old == key) => false,
        _ if matches!(f.id, "pdf" | "ai") && super::pdf::is_setting(key) => true,
        _ => f.options.iter().any(|o| o.name == key),
    }
}

/// `file.export`'s parameters as the encoders read them: the format (`png` with `colors` is an
/// indexed PNG), `pages` as `range`, `dpi` as `ppi`, without `ids` (the caller keeps those objects);
/// a parameter that does not apply to the format is refused.
fn export_params(p: &Value) -> Result<(&'static Format, Value)> {
    const C: &str = "file.export";
    let Some(given) = str_param(p, "format") else {
        // A path whose extension names a format nothing writes says what to use instead.
        if let Some(path) = str_param(p, "path") {
            writable(C, None, Some(path))?;
        }
        return Err(bad(C, format!("format is required: one of {}", EXPORTS.join(", "))));
    };
    if !EXPORTS.contains(&given) {
        // Formats that can't be written, or not at all, say why (and what to use instead).
        let f = writable(C, Some(given), None)?;
        let why = if matches!(f.id, "kvector" | "template") {
            format!("{} is the kit's own format: file.saveCopy writes a copy", f.label)
        } else {
            format!("`{given}` is not an export format")
        };
        return Err(bad(C, format!("{why}; format is one of {}", EXPORTS.join(", "))));
    }
    let o = p.as_object().cloned().unwrap_or_default();
    let palette = given == "png" && o.get("colors").is_some_and(|v| !v.is_null());
    let f = writable(C, Some(if palette { "png8" } else { given }), None)?;
    let mut q = serde_json::Map::new();
    for (key, value) in o {
        if let Some((_, now)) = RENAMED.iter().find(|(old, _)| *old == key) {
            return Err(bad(C, format!("file.export takes `{now}`, not `{key}`")));
        }
        if given == "png" && !palette && PALETTE_KEYS.contains(&key.as_str()) {
            return Err(bad(C, format!("`{key}` applies to png with colors (an indexed PNG) and gif")));
        }
        if !applies(f, &key) {
            return Err(bad(C, format!("`{key}` does not apply to {given}")));
        }
        match key.as_str() {
            "ids" => {}
            "format" => _ = q.insert(key, json!(f.id)),
            "pages" => _ = q.insert("range".into(), value),
            "dpi" => _ = q.insert("ppi".into(), value),
            _ => _ = q.insert(key, value),
        }
    }
    Ok((f, Value::Object(q)))
}

/// `file.export`: the document, its artboards (`pages`) or objects (`ids`) in another format,
/// written to `path`, or answered as base64 (`dataBase64`, with `files` and `linked` when the
/// format writes several) for the caller to write. Never changes the document.
pub(super) fn export(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "file.export";
    let (f, q) = export_params(p)?;
    let path = str_param(p, "path");
    if let Some(path) = path {
        super::check_not_lossy_overwrite(s.doc()?, path, &q, C)?;
    }
    let ids = ids_param(p, "ids")?;
    let expanded = expand_presets(s, C, &q)?;
    let q = &*expanded;
    let st = s.doc()?;
    let doc = match &ids {
        Some(ids) => {
            if let Some(id) = ids.iter().find(|id| st.doc.node(**id).is_none()) {
                return Err(bad(C, format!("ids: no object {}", id.0)));
            }
            Cow::Owned(only(&st.doc, ids).ok_or_else(|| bad(C, "ids names no object"))?)
        }
        None => Cow::Borrowed(&*st.doc),
    };
    let enc = encode_all(&doc, f.id, q)?;
    write_encoded(path, &default_name(&doc, f.extensions[0]), &doc, &enc, json!({ "format": f.id, "warnings": enc.warnings }))
}

/// An export in the encoders' own terms (`range`, `ppi`, `selectedOnly`, the format from the
/// path), for the commands of one format that still take them (`file.exportDxf`,
/// `file.exportEps`): written to `path`, or answered as base64 without one.
pub(super) fn export_as(s: &mut Session, p: &Value, cmd: &str) -> Result<Value> {
    let path = str_param(p, "path");
    if let Some(path) = path {
        super::check_not_lossy_overwrite(s.doc()?, path, p, cmd)?;
    }
    let f = writable(cmd, str_param(p, "format"), path)?;
    let expanded = expand_presets(s, cmd, p)?;
    let p = &*expanded;
    let doc = &*source(s, f, p, cmd)?;
    let enc = encode_all(doc, f.id, p)?;
    write_encoded(path, &default_name(doc, f.extensions[0]), doc, &enc, json!({ "format": f.id, "warnings": enc.warnings }))
}

/// `doc` with only the objects `ids` (each in its layers and groups, a clipping group with its
/// clipping path), `None` when none of them is in it.
fn only(doc: &Document, ids: &[NodeId]) -> Option<Document> {
    let keep: HashSet<NodeId> = edit::roots_of(doc, ids.to_vec()).into_iter().collect();
    if keep.is_empty() {
        return None;
    }
    let mut d = doc.clone();
    d.layers = doc.layers.iter().filter_map(|l| selected_part(l, &keep)).map(Arc::new).collect();
    Some(d)
}

/// The document an export of `st` writes: the whole document, or with `selectedOnly` just the
/// selected objects, each in its layers and groups (a clipping group keeps its clipping path).
pub fn export_source<'a>(st: &'a DocState, p: &Value) -> Result<Cow<'a, Document>> {
    if !bool_or(p, "selectedOnly", false) {
        return Ok(Cow::Borrowed(&*st.doc));
    }
    let keep: HashSet<NodeId> = edit::roots_of(&st.doc, st.selection.in_paint_order(&st.doc)).into_iter().collect();
    if keep.is_empty() {
        return Err(bad("file.export", "select something to export (or turn off selectedOnly)"));
    }
    let mut d = Document::clone(&st.doc);
    d.layers = st.doc.layers.iter().filter_map(|l| selected_part(l, &keep)).map(Arc::new).collect();
    Ok(Cow::Owned(d))
}

/// `n` with only the parts in `keep` (whole, with everything inside them), `None` when none is.
fn selected_part(n: &Node, keep: &HashSet<NodeId>) -> Option<Node> {
    if keep.contains(&n.id) {
        return Some(n.clone());
    }
    let children = n.children()?;
    let mut kept: Vec<Arc<Node>> = children.iter().filter_map(|c| selected_part(c, keep).map(Arc::new)).collect();
    if kept.is_empty() {
        return None;
    }
    let clip = matches!(n.kind, NodeKind::Group { clip: true, .. } | NodeKind::Layer { clip: true, .. });
    if let Some(first) = children.first().filter(|f| clip && kept.first().is_none_or(|k| k.id != f.id)) {
        kept.insert(0, first.clone());
    }
    let mut out = n.clone();
    *out.children_mut()? = kept;
    Some(out)
}

/// `doc` with only the art over `rect` (an artboard): objects whose visual bounds miss it are left
/// out, at any depth of layers and sublayers, and objects that reach it stay whole (the file's
/// bounds clip them), as DXF's crop leaves them. A clipping layer keeps every object, its clipping
/// path among them. An artboard's file then holds its own art, not a whole document of artboards.
pub(super) fn art_over(doc: &Document, rect: kition_vector_geom::Rect) -> Document {
    fn kept(n: &Arc<Node>, rect: kition_vector_geom::Rect) -> Option<Arc<Node>> {
        if matches!(n.kind, NodeKind::Layer { clip: false, .. }) {
            let mut layer = Node::clone(n);
            let children = layer.children_mut()?;
            *children = children.iter().filter_map(|c| kept(c, rect)).collect();
            return Some(Arc::new(layer));
        }
        let over = |b: kition_vector_geom::Rect| b.x0 <= rect.x1 && rect.x0 <= b.x1 && b.y0 <= rect.y1 && rect.y0 <= b.y1;
        n.visual_bounds().is_none_or(over).then(|| n.clone())
    }
    let mut d = doc.clone();
    d.layers = doc.layers.iter().filter_map(|l| kept(l, rect)).collect();
    d
}

/// `p` without its artboard choice, also inside its SVG options (for documents made of one
/// synthetic artboard, and for callers that pick the artboard themselves).
pub(super) fn without_artboards(p: &Value) -> Value {
    let strip = |o: &mut serde_json::Map<String, Value>| ARTBOARD_PARAMS.iter().for_each(|k| _ = o.remove(*k));
    let mut q = p.clone();
    if let Some(o) = q.as_object_mut() {
        strip(o);
        if let Some(svg) = o.get_mut("svg").and_then(Value::as_object_mut) {
            strip(svg);
        }
    }
    q
}

/// `p` with the saved presets it names (PDF, flattener) written out as options, for the encoders,
/// which know only the built-in ones.
fn expand_presets<'a>(s: &Session, cmd: &str, p: &'a Value) -> Result<Cow<'a, Value>> {
    super::pdf::expand_preset(s, cmd, p)
}

/// The document an export of `f` writes: the active one (see [`export_source`]), or for text
/// with `selectionOnly` the selected objects alone.
fn source<'a>(s: &'a mut Session, f: &Format, p: &Value, cmd: &str) -> Result<Cow<'a, Document>> {
    if f.id == "txt" && bool_or(p, "selectionOnly", false) {
        return Ok(Cow::Owned(selection(s, cmd)?.0));
    }
    export_source(s.doc()?, p)
}

/// The selected objects (not on template layers) alone on one layer, with one artboard: their
/// visual bounds.
fn selection(s: &mut Session, cmd: &str) -> Result<(Document, kition_vector_geom::Rect)> {
    let ids = edit::selected_roots(s)?;
    let st = s.doc()?;
    let is_template = |id| st.doc.node(id).is_some_and(|l| matches!(l.kind, NodeKind::Layer { template: true, .. }));
    // On a template layer or sublayer, at any depth.
    let on_template = |id| st.doc.ancestry(id).is_some_and(|a| a.into_iter().any(is_template));
    let ids: Vec<NodeId> = ids.into_iter().filter(|id| !on_template(*id)).collect();
    isolated(&st.doc, &ids, "Selection").ok_or_else(|| bad(cmd, "select something to export"))
}

/// Objects `ids` of `doc` alone on one layer (in that order, back to front), with one artboard
/// named `name`: their visual bounds (`None` when they have none).
pub(crate) fn isolated(doc: &Document, ids: &[NodeId], name: &str) -> Option<(Document, kition_vector_geom::Rect)> {
    let nodes: Vec<Arc<Node>> = ids.iter().filter_map(|id| doc.node(*id).cloned().map(Arc::new)).collect();
    let bounds = nodes.iter().filter_map(|n| n.visual_bounds()).reduce(|a, b| a.union(b))?;
    let mut d = single_artboard(doc, bounds, name);
    let mut layer = Node::layer(d.alloc_id(), name, kition_vector_doc::LayerColor::Preset(0));
    if let Some(ch) = layer.children_mut() {
        *ch = nodes;
    }
    d.layers = vec![Arc::new(layer)];
    Some((d, bounds))
}

/// File → Export Selection: the selected objects alone, cropped to their visual bounds. Objects on
/// template layers are guides, not artwork, and are left out.
pub(super) fn export_selection(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "file.exportSelection";
    if let Some(path) = str_param(p, "path") {
        super::check_not_lossy_overwrite(s.doc()?, path, p, C)?;
    }
    let path = str_param(p, "path");
    let f = writable(C, str_param(p, "format"), path)?;
    let expanded = expand_presets(s, C, p)?;
    let p = &*expanded;
    let (d, bounds) = selection(s, C)?;
    // The encoder's warnings (options accepted but not applied, features approximated or left
    // out), as file.export reports them.
    let (bytes, warnings) = encode_with_warnings(&d, f.id, &without_artboards(p))?;
    write_or_return(path, &bytes, json!({ "format": f.id, "warnings": warnings, "bounds": [bounds.x0, bounds.y0, bounds.width(), bounds.height()] }))
}

/// File → Save for Office Documents: one artboard as a PNG at `ppi`, on white unless
/// `transparent`.
pub(super) fn export_for_office(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "file.exportForOffice";
    if let Some(path) = str_param(p, "path") {
        super::check_not_lossy_overwrite(s.doc()?, path, p, C)?;
    }
    let path = str_param(p, "path");
    let ppi = f64_or(p, "ppi", 150.0);
    let doc = &s.doc()?.doc;
    let artboard = match p.get("artboard") {
        None | Some(Value::Null) => 0,
        Some(v) => v.as_u64().and_then(|i| usize::try_from(i).ok()).ok_or_else(|| bad(C, "artboard is a 0-based index"))?,
    };
    if artboard >= doc.artboards.len() {
        return Err(bad(C, format!("no artboard {artboard} (0-based; the document has {})", doc.artboards.len())));
    }
    let background = if bool_or(p, "transparent", false) { "transparent" } else { "white" };
    let bytes = encode(doc, "png", &json!({ "ppi": ppi, "background": background, "artboard": artboard }))?;
    // The pixel size, from the PNG header.
    let side = |at: usize| bytes.get(at..at + 4).and_then(|b| b.try_into().ok()).map_or(0, u32::from_be_bytes);
    write_or_return(path, &bytes, json!({ "width": side(16), "height": side(20) }))
}
