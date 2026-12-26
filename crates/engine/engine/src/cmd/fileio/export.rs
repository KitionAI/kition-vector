//! `file.export` (every format the kit exports) and `file.serialize` (the kit's own format).

use std::borrow::Cow;
use std::collections::HashSet;
use std::sync::Arc;

use kition_vector_doc::{Document, Node, NodeId, NodeKind};
use serde_json::{Value, json};

use crate::DocState;

use super::super::*;
use super::encode::single_artboard;
use super::{ARTBOARD_PARAMS, Format, default_name, encode_all, writable, write_encoded};

pub(super) fn serialize(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "file.serialize";
    let given = str_param(p, "format").unwrap_or("kvector");
    if given != "kvector" {
        return Err(bad(C, format!("file.serialize writes the kit's own format (kvector); `{given}` is an export: use file.export")));
    }
    let f = writable(C, Some(given), None)?;
    let st = s.doc()?;
    let doc = &*export_source(st, p)?;
    super::native::copy_here(f, doc, p)?;
    // The comments are the whole drawing's, not a part's.
    let threads = if bool_or(p, "selectedOnly", false)? { vec![] } else { st.comment_threads() };
    let enc = super::native::encode_whole(C, f, doc, p, &threads)?;
    let files = enc.named(doc, &default_name(doc, f.extensions[0]));
    let bytes = files.first().map_or(&[][..], |(_, bytes)| &bytes[..]);
    let mut out = json!({ "dataBase64": kition_vector_format::base64_encode(bytes), "warnings": enc.warnings });
    if files.len() > 1 {
        out["files"] = files.iter().map(|(name, bytes)| json!({ "name": name, "dataBase64": kition_vector_format::base64_encode(bytes) })).collect();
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
const PALETTE_KEYS: &[&str] = &["colors", "reduction", "dither", "ditherAmount", "alphaChannel", "matte"];

/// The formats that hold several pages: without `pages` they write every artboard. Every other
/// format writes one picture: without `pages`, the current artboard ([`current_artboard`]); `txt`
/// and `ai` take no `pages` (the stories of the whole document; a page per artboard, always).
const SEVERAL_PAGES: &[&str] = &["pdf"];

/// Does `key` apply to an export as `f`? Every parameter that does not is refused (KitCommon CM-F3).
fn applies(f: &Format, key: &str) -> bool {
    match key {
        "format" | "path" | "ids" | "perObject" | "acknowledgeLoss" => true,
        // The artboards: every format but text (its stories) and .ai (a page per artboard, always).
        "pages" => !matches!(f.id, "txt" | "ai"),
        "dpi" => f.raster,
        "useArtboards" if matches!(f.id, "pdf" | "dxf") => true,
        // The SVG options are flat parameters, each checked as the others are.
        "svg" => false,
        _ if RENAMED.iter().any(|(old, _)| *old == key) => false,
        _ if matches!(f.id, "pdf" | "ai") && super::pdf::is_setting(key) => true,
        _ => f.options.iter().any(|o| o.name == key),
    }
}

/// The formats of [`EXPORTS`] a `file.export` parameter applies to (PNG's palette options with
/// `colors` count for png), for the schema's `Formats:` sentences (KitCommon CM-F3).
pub fn parameter_formats(key: &str) -> Vec<&'static str> {
    EXPORTS
        .iter()
        .copied()
        .filter(|id| {
            let own = writable("file.export", Some(id), None).is_ok_and(|f| applies(f, key));
            own || (*id == "png" && key == "colors")
        })
        .collect()
}

/// `file.export`'s parameters as the encoders read them: the format (`png` with `colors` is an
/// indexed PNG), `pages` as `range`, `dpi` as `ppi`, without `ids` and `perObject` (the caller
/// keeps those objects); a parameter that does not apply to the format is refused.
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
        let why = if f.id == "kvector" {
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
        if key == "svg" {
            return Err(bad(C, "file.export takes the SVG options as parameters of their own (outlineText, decimals…), not in `svg`"));
        }
        if given == "png" && !palette && PALETTE_KEYS.contains(&key.as_str()) {
            return Err(bad(C, format!("`{key}` applies to png with colors (an indexed PNG) and gif")));
        }
        if !applies(f, &key) {
            return Err(bad(C, format!("`{key}` does not apply to {given}")));
        }
        match key.as_str() {
            "ids" | "perObject" => {}
            "format" => _ = q.insert(key, json!(f.id)),
            "pages" => _ = q.insert("range".into(), value),
            "dpi" => _ = q.insert("ppi".into(), value),
            _ => _ = q.insert(key, value),
        }
    }
    Ok((f, Value::Object(q)))
}

/// The artboard an export of one picture writes when `pages` names none: the one the selection's
/// centre is on, else the first.
fn current_artboard(st: &DocState) -> usize {
    let doc = &st.doc;
    let bounds = st.selection.objects.iter().filter_map(|id| doc.node(*id)?.visual_bounds()).reduce(|a, b| a.union(b));
    bounds
        .and_then(|b| {
            let (cx, cy) = ((b.x0 + b.x1) / 2.0, (b.y0 + b.y1) / 2.0);
            doc.artboards.iter().position(|a| cx >= a.rect.x0 && cx <= a.rect.x1 && cy >= a.rect.y0 && cy <= a.rect.y1)
        })
        .unwrap_or(0)
}

/// The encoders' parameters for the pages of `f`: a format of one picture writes the chosen
/// artboards (default the current one, `current`), a file each; `useArtboards: false` writes the
/// bounds of the visible art instead.
fn with_pages(f: &Format, mut q: Value, current: usize) -> Value {
    if SEVERAL_PAGES.contains(&f.id) || matches!(f.id, "ai" | "txt") {
        return q;
    }
    // `useArtboards: false` keeps the art's bounds; a value that is no boolean is the encoder's to refuse.
    if let Some(o) = q.as_object_mut()
        && matches!(o.get("useArtboards"), None | Some(Value::Null | Value::Bool(true)))
    {
        o.entry("range").or_insert_with(|| json!((current + 1).to_string()));
        o.insert("useArtboards".into(), json!(true));
    }
    q
}

/// `file.export`: the document, its artboards (`pages`) or objects (`ids`, with `perObject` a
/// file each) in another format, written to `path`, or answered as base64 (`dataBase64`, with
/// `files` and `linked` when the export writes several) for the caller to write. Never changes
/// the document.
pub(super) fn export(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "file.export";
    let (f, q) = export_params(p)?;
    let path = str_param(p, "path");
    if let Some(path) = path {
        super::check_not_lossy_overwrite(s.doc()?, path, &q, C)?;
    }
    let ids = ids_param(p, "ids")?;
    let per_object = match p.get("perObject") {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(v) => return Err(bad(C, format!("perObject must be true or false, not {v}"))),
    };
    let expanded = expand_presets(s, C, &q)?;
    let q = &*expanded;
    let st = s.doc()?;
    if let Some(id) = ids.iter().flatten().find(|id| st.doc.node(**id).is_none()) {
        return Err(bad(C, format!("ids: no object {}", id.0)));
    }
    if per_object {
        let Some(ids) = ids.filter(|ids| !ids.is_empty()) else { return Err(bad(C, "perObject writes a file per object of ids: name them in ids")) };
        return export_per_object(&st.doc, f, q, &ids, path);
    }
    let q = with_pages(f, q.clone(), current_artboard(st));
    let doc = match &ids {
        Some(ids) => Cow::Owned(only(&st.doc, ids).ok_or_else(|| bad(C, "ids names no object"))?),
        None => Cow::Borrowed(&*st.doc),
    };
    let enc = encode_all(&doc, f.id, &q)?;
    write_encoded(path, &default_name(&doc, f.extensions[0]), &doc, &enc, json!({ "format": f.id, "warnings": enc.warnings }))
}

/// `file.export` with `perObject`: each object of `ids` alone, cropped to its visual bounds (as a
/// picture of one artboard), a file each named `{stem}-{object}.{ext}` after the object's name
/// (`Object-<id>` when it has none).
fn export_per_object(doc: &Document, f: &Format, q: &Value, ids: &[NodeId], path: Option<&str>) -> Result<Value> {
    const C: &str = "file.export";
    let base = path.map_or_else(|| default_name(doc, f.extensions[0]), str::to_owned);
    let dir = &base[..base.rfind(['/', '\\']).map_or(0, |i| i + 1)];
    let file = std::path::Path::new(&base[dir.len()..]);
    let stem = file.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let ext = file.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    let names =
        super::unique_file_names(ids.iter().map(|id| (doc.node(*id).and_then(|n| n.name.as_deref()).unwrap_or(""), format!("Object-{}", id.0))));
    let q = with_pages(f, without_artboards(q), 0);
    let mut files: Vec<(String, Vec<u8>)> = vec![];
    let mut linked: Vec<(String, Vec<u8>)> = vec![];
    let mut warnings: Vec<String> = vec![];
    for (id, name) in ids.iter().zip(names) {
        let (alone, _) = isolated(doc, &[*id], &name).ok_or_else(|| bad(C, format!("object {} has no visible art to export", id.0)))?;
        let enc = encode_all(&alone, f.id, &q)?;
        warnings.extend(enc.warnings.iter().filter(|w| !warnings.contains(w)).cloned().collect::<Vec<_>>());
        // The object's file, then the images and image maps it links to, beside it.
        for (index, (path, bytes)) in enc.named(&alone, &format!("{dir}{stem}-{name}{ext}")).into_iter().enumerate() {
            let row = (path, bytes.into_owned());
            if index < enc.files.len() {
                files.push(row)
            } else if !linked.iter().any(|(kept, _): &(String, Vec<u8>)| *kept == row.0) {
                linked.push(row)
            }
        }
    }
    let Some((first, bytes)) = files.first() else { return Err(EngineError::Other("the export wrote no file".into())) };
    let row = |(name, bytes): &(String, Vec<u8>)| match path {
        Some(_) => json!(name),
        None => json!({ "name": name, "dataBase64": kition_vector_format::base64_encode(bytes) }),
    };
    if path.is_some() {
        for (p, bytes) in files.iter().chain(&linked) {
            super::write_file(p, bytes)?;
        }
    }
    let mut out = match path {
        Some(_) => json!({ "path": first, "bytes": bytes.len() }),
        None => json!({ "dataBase64": kition_vector_format::base64_encode(bytes), "bytes": bytes.len() }),
    };
    out["files"] = files.iter().map(row).collect();
    if !linked.is_empty() {
        out["linked"] = linked.iter().map(row).collect();
    }
    out["format"] = json!(f.id);
    out["warnings"] = json!(warnings);
    Ok(out)
}

/// Most image pixels per drawing pixel `file.render` draws at.
const RENDER_MAX_SCALE: f64 = 16.0;

/// What `file.render` shows around an object, in drawing pixels.
const RENDER_MARGIN: f64 = 8.0;

/// What `file.render` draws.
enum View {
    /// The artboard at this place of the list.
    Artboard(usize),
    /// The drawing over this area.
    Area(kition_vector_geom::Rect),
}

/// `file.render`: a picture of one artboard, or of one object where it stands, for an agent, as PNG
/// → `{png, width, height, artboard?, scale}`. `target` picks it: `{artboard}` or `{id}` (an
/// artboard's id, `"artboard:<n>"`), `{id}` (an object's, `"shape:<n>"`, or a layer's,
/// `"layer:<n>"`), or `{objectId}` as a diagnostic of `file.check` gives it; by default the current
/// artboard, or all visible art when there is none. `scale` is its image pixels per drawing pixel
/// (default 1), `maxSize` the most pixels of its longer side. The page is white, as on screen.
/// Changes nothing.
pub(super) fn render(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "file.render";
    let st = s.doc()?;
    let doc = &st.doc;
    let view = match p.get("target").filter(|t| !t.is_null()) {
        None => whole_view(st, C)?,
        Some(target) => target_view(st, target, C)?,
    };
    let rect = match &view {
        View::Artboard(index) => doc.artboards[*index].rect,
        View::Area(area) => *area,
    };
    let mut scale = match p.get("scale").filter(|v| !v.is_null()) {
        None => 1.0,
        Some(v) => v
            .as_f64()
            .filter(|x| x.is_finite() && *x > 0.0 && *x <= RENDER_MAX_SCALE)
            .ok_or_else(|| bad(C, format!("`scale` is {v}: image pixels per drawing pixel, more than 0 and at most {RENDER_MAX_SCALE}")))?,
    };
    if let Some(v) = p.get("maxSize").filter(|v| !v.is_null()) {
        let max = v.as_f64().filter(|m| m.is_finite() && *m >= 16.0).ok_or_else(|| bad(C, format!("`maxSize` is {v}: at least 16 pixels")))?;
        let longer = rect.width().max(rect.height()) * scale;
        if longer > max {
            scale *= max / longer;
        }
    }
    // As on screen: white under the art, and each edge smoothed as the canvas smooths it.
    let options = kition_vector_render::RenderOptions { background: Some([255; 4]), skip_tracing: true, precise: true, ..Default::default() };
    kition_vector_render::raster_size(rect, scale).map_err(|why| bad(C, why))?;
    let picture = kition_vector_render::Renderer::new().render_region_with(doc, rect, scale, &options);
    let bytes = picture.to_png().map_err(|why| bad(C, why))?;
    let mut answer = json!({ "png": kition_vector_format::base64_encode(&bytes), "width": picture.width, "height": picture.height, "scale": scale });
    if let View::Artboard(index) = view {
        answer["artboard"] = json!(super::super::layer::artboard_tool_id(&doc.artboards[index]));
    }
    Ok(answer)
}

/// The current artboard, or in a drawing without one all its visible art.
fn whole_view(st: &DocState, cmd: &str) -> Result<View> {
    if !st.doc.artboards.is_empty() {
        return Ok(View::Artboard(current_artboard(st)));
    }
    kition_vector_render::encode::art_bounds(&st.doc)
        .map(|bounds| View::Area(around(bounds)))
        .ok_or_else(|| bad(cmd, "the document has no artboard and no art to draw"))
}

/// `bounds` with [`RENDER_MARGIN`] around it, on whole pixels.
fn around(bounds: kition_vector_geom::Rect) -> kition_vector_geom::Rect {
    bounds.inflate(RENDER_MARGIN, RENDER_MARGIN).expand()
}

/// What `target` names. An object with no place of its own (an empty group) is shown by the group
/// or layer it is in, else by the artboard.
fn target_view(st: &DocState, target: &Value, cmd: &str) -> Result<View> {
    const FORMS: &str =
        "`target` takes one of `artboard` (its id), `id` (an artboard's, a layer's or an object's id) and `objectId` (as a diagnostic gives it)";
    let doc = &st.doc;
    let Some(members) = target.as_object() else {
        return Err(bad(cmd, format!("`target` is {target}: an object such as {{\"artboard\": \"artboard:1\"}}")));
    };
    if let Some(other) = members.keys().find(|key| !["artboard", "id", "objectId"].contains(&key.as_str())) {
        return Err(bad(cmd, format!("`target.{other}` is not a view it draws: {FORMS}")));
    }
    let mut given = members.iter().filter(|(_, value)| !value.is_null());
    let Some((key, value)) = given.next() else { return whole_view(st, cmd) };
    if given.next().is_some() {
        return Err(bad(cmd, format!("`target` names more than one view: {FORMS}")));
    }
    if key == "artboard" || value.as_str().is_some_and(|id| id.starts_with("artboard:")) {
        let n = super::super::layer::artboard_number(value, &format!("target.{key}"), cmd)?;
        return doc.artboards.iter().position(|a| a.id == n).map(View::Artboard).ok_or_else(|| {
            let ids: Vec<String> = doc.artboards.iter().map(super::super::layer::artboard_tool_id).collect();
            bad(cmd, format!("no artboard {value}: the drawing's artboards are {}", ids.join(", ")))
        });
    }
    let number = value.as_str().and_then(|text| {
        // The person's editor reads a diagnostic's object by its number alone.
        let bare = (key == "objectId").then_some(text);
        text.strip_prefix("shape:").or_else(|| text.strip_prefix("layer:")).or(bare)?.parse::<u64>().ok()
    });
    let Some(id) = number.map(NodeId) else {
        return Err(bad(
            cmd,
            format!("`target.{key}` is {value}: an object's `shape:…` id, a layer's `layer:…` id or an artboard's `artboard:…` id"),
        ));
    };
    let node = doc.node(id).filter(|node| {
        let layer = value.as_str().is_some_and(|text| text.starts_with("layer:"));
        let shape = value.as_str().is_some_and(|text| text.starts_with("shape:"));
        if node.is_layer() { !shape } else { !layer }
    });
    let Some(node) = node else {
        return Err(bad(cmd, format!("`target.{key}` is {value}: the drawing has no such object")));
    };
    let mut bounds = node.visual_bounds();
    let mut inside = id;
    while bounds.is_none() {
        let Some(parent) = doc.parent_of(inside) else { return whole_view(st, cmd) };
        bounds = doc.node(parent).and_then(|node| node.visual_bounds());
        inside = parent;
    }
    bounds.map_or_else(|| whole_view(st, cmd), |bounds| Ok(View::Area(around(bounds))))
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
    if !bool_or(p, "selectedOnly", false)? {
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
pub(crate) fn art_over(doc: &Document, rect: kition_vector_geom::Rect) -> Document {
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
