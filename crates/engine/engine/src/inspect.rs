//! Agent-friendly document summaries and view-models for panels.

use kition_vector_doc::{ArrowAlign, Document, LineCap, LineJoin, Node, NodeKind, OrientedBox, StrokeAlign, StrokeLayer, WidthProfile};
use serde_json::{Value, json};

use crate::Session;

/// A rectangle as a `frame` (`{x, y, width, height}`, px), or null.
fn rect_json(r: Option<kition_vector_geom::Rect>) -> Value {
    match r {
        Some(r) => json!({ "x": r.x0, "y": r.y0, "width": r.width(), "height": r.height() }),
        None => Value::Null,
    }
}

/// A bounding box as the `frame` `object.setFrame` takes (`{x, y, width, height, rotation?}`, px
/// and clockwise degrees: the unturned box, turned about its centre), or null. Written back
/// unchanged, it changes nothing.
pub fn frame_json(b: Option<OrientedBox>) -> Value {
    let Some(b) = b else { return Value::Null };
    let [x, y, width, height, rotation] = b.frame();
    let mut v = json!({ "x": x, "y": y, "width": width, "height": height });
    if rotation != 0.0 {
        v["rotation"] = json!(rotation);
    }
    v
}

/// A paint as the drawing stores it (`{"kind": "solid", "color": {"rgb": "#ff0000"}}`,
/// `{"kind": "none"}`, a gradient, a pattern).
fn paint_json(p: &kition_vector_color::Paint) -> Value {
    serde_json::to_value(p).unwrap_or(Value::Null)
}

/// A ratio kept in single precision, as the decimal it was written as (0.4, not 0.4000000059604645),
/// which writes back to the same value.
fn ratio_json(r: f32) -> Value {
    json!(r.to_string().parse::<f64>().unwrap_or(f64::from(r)))
}

/// Only the `kind` tag of a stored kind-tagged value (`{"kind": "rectangle"}` for a live shape).
fn kind_only<T: serde::Serialize>(v: &T) -> Value {
    json!({ "kind": serde_json::to_value(v).ok().and_then(|v| v.get("kind").cloned()).unwrap_or(Value::Null) })
}

/// How much of the subtree a node summary carries.
#[derive(Clone, Copy, Default)]
pub struct SummaryOpts {
    /// Child levels to include (`None`: the whole subtree). `0` is the node alone.
    pub depth: Option<u64>,
    /// Children shown per node (`None`: all, top of the stack first). A level that shows
    /// fewer children than it has reports `childCount`, so truncation is never silent.
    pub child_limit: Option<u64>,
}

/// Compact tree summary of a node (for `file.inspect`): the whole subtree. Its names and values
/// are the stored ones (`kind` is the stored word, a paint and a colour are stored values), with
/// fewer members; `frame` is the object's geometric bounding box, square to its own angle, as
/// `object.setFrame` takes it (`rotation` inside it when the box is turned).
pub fn node_summary(n: &Node) -> Value {
    node_summary_opts(n, SummaryOpts::default())
}

/// The same summary with [`SummaryOpts`] applied.
pub fn node_summary_opts(n: &Node, opts: SummaryOpts) -> Value {
    let mut v = json!({
        "id": n.id.0,
        "kind": n.kind_word(),
        "hidden": !n.visible,
        "locked": n.locked,
    });
    // Only a name someone gave it: an unnamed object has none (the Layers panel labels it by kind).
    if let Some(name) = &n.name {
        v["name"] = json!(name);
    }
    // A layer has no box of its own to set: its objects have.
    if !n.is_layer() {
        v["frame"] = frame_json(n.oriented_box());
    }
    if n.opacity < 1.0 {
        v["opacity"] = ratio_json(n.opacity);
    }
    if let NodeKind::Text(t) = &n.kind {
        // Type shows its characters' paint: the first run's, as paint.proxies and the Stroke
        // options read it. Fills and strokes of the type object itself, above or below its
        // characters, come separately so the two stay apart.
        let default = kition_vector_doc::CharStyle::default();
        let style = t.runs.first().map_or(&default, |r| &r.style);
        v["fill"] = paint_json(&style.fill);
        v["stroke"] = paint_json(&style.stroke);
        v["strokeWidth"] = json!(if style.stroke.is_none() { 0.0 } else { style.stroke_width });
        if n.appearance.fill().is_some() || n.appearance.stroke().is_some() {
            v["objectFill"] = paint_json(&n.appearance.fill_paint());
            v["objectStroke"] = paint_json(&n.appearance.stroke_paint());
            v["objectStrokeWidth"] = json!(n.appearance.stroke_width());
        }
    } else if !n.is_container() || matches!(n.kind, NodeKind::Compound { .. }) {
        // A compound path is painted as one shape, with its own appearance.
        v["fill"] = paint_json(&n.appearance.fill_paint());
        v["stroke"] = paint_json(&n.appearance.stroke_paint());
        v["strokeWidth"] = json!(n.appearance.stroke_width());
    }
    if let Some(st) = node_stroke(n) {
        v["strokeOptions"] = stroke_options(&st);
    }
    match &n.kind {
        NodeKind::Layer { color, template, printable, preview, dim_images, clip, .. } => {
            v["color"] = json!(color);
            v["template"] = json!(template);
            v["printable"] = json!(printable);
            v["preview"] = json!(preview);
            v["dimImages"] = json!(dim_images.map(|d| f64::from(d) / 100.0));
            v["clip"] = json!(clip);
        }
        NodeKind::Group { clip, .. } => v["clip"] = json!(clip),
        NodeKind::Path { path, live, guide, .. } => {
            v["anchors"] = json!(path.anchor_count());
            v["closed"] = json!(path.is_closed());
            if let Some(live) = live {
                v["live"] = kind_only(live);
            }
            if *guide {
                v["guide"] = json!(true);
            }
        }
        NodeKind::Envelope { kind, .. } => v["envelopeKind"] = kind_only(kind),
        NodeKind::Repeat(r) => v["repeatKind"] = kind_only(&r.kind),
        NodeKind::Text(t) => {
            v["text"] = json!(t.plain_text());
            v["textKind"] = kind_only(&t.kind);
            // Area type and type on a path: does the text fit (the red overflow "+")? Area type
            // also reports its fit and Shrink Text's factor (1 unshrunk).
            if !matches!(t.kind, kition_vector_doc::TextKind::Point) {
                let lay = kition_vector_text::layout(kition_vector_text::FontDb::global(), t);
                v["overflow"] = json!(lay.overflow);
                if matches!(t.kind, kition_vector_doc::TextKind::Area { .. }) {
                    v["fit"] = json!(t.area.fit.id());
                    v["fitScale"] = json!(lay.fit_scale);
                }
            }
        }
        _ => {}
    }
    if let Some(ch) = n.children() {
        let total = ch.len();
        let take_n = opts.child_limit.map_or(total, |l| l.min(total as u64) as usize);
        if opts.depth.is_none_or(|d| d > 0) {
            let next = SummaryOpts { depth: opts.depth.map(|d| d.saturating_sub(1)), child_limit: opts.child_limit };
            let compound = matches!(n.kind, NodeKind::Compound { .. });
            v["children"] = Value::Array(
                ch.iter()
                    .rev()
                    .take(take_n)
                    .map(|c| {
                        let mut child = node_summary_opts(c, next);
                        // A compound's members draw with the compound's paint, not their own.
                        if compound {
                            for key in ["fill", "stroke", "strokeWidth"] {
                                if let Some(paint) = v.get(key) {
                                    child[key] = paint.clone();
                                }
                            }
                        }
                        child
                    })
                    .collect(),
            );
        }
        if take_n < total || v.get("children").is_none() {
            v["childCount"] = json!(total);
        }
    }
    v
}

pub fn document(s: &Session) -> Value {
    document_opts(s, SummaryOpts::default())
}

/// The same summary with [`SummaryOpts`] applied to the layer tree (artboards and
/// the rest always come whole): `depth: 0` is the skeleton — top layers with counts.
pub fn document_opts(s: &Session, opts: SummaryOpts) -> Value {
    let Some(st) = s.active() else { return Value::Null };
    let d = &st.doc;
    json!({
        "title": st.title(),
        "path": st.path,
        "dirty": st.is_dirty(),
        "revision": st.revision,
        "units": d.units.key(),
        "colorMode": d.color_mode,
        "artboards": d.artboards.iter().map(|a| json!({"id": format!("artboard:{}", a.id), "name": a.name, "frame": rect_json(Some(a.rect))})).collect::<Vec<_>>(),
        // Top of the stack first, like the Layers panel.
        "layers": d.layers.iter().rev().map(|l| node_summary_opts(l, opts)).collect::<Vec<_>>(),
        "currentLayer": st.active_layer.map(|l| l.0),
        // The rows highlighted in the Layers panel (`layer.setCurrent`, `layer.highlight`).
        "layerRows": st.highlighted_rows().iter().map(|i| i.0).collect::<Vec<_>>(),
        "isolation": st.isolation.map(|l| l.0),
        "selection": st.selection.objects.iter().map(|i| i.0).collect::<Vec<_>>(),
        // The selection's bounding box, square to the angle its objects share, as `object.setFrame`
        // takes it with `ids` (its `rotation`: clockwise degrees, from x+ toward y+).
        "selectionFrame": frame_json(d.oriented_bounds(&st.selection.objects, false)),
        // The layer, group or object targeted through the Layers panel (`layer.target`).
        "targetObject": st.selection.target_object.map(|t| t.0),
        "history": st.history.undo.iter().map(|h| h.label.clone()).collect::<Vec<_>>(),
        "redo": st.history.redo.iter().rev().map(|h| h.label.clone()).collect::<Vec<_>>(),
        "objects": d.node_count(),
        "tool": s.tool_id(),
        "paint": {"fill": paint_json(&s.paint.fill), "stroke": paint_json(&s.paint.stroke), "strokeWidth": s.paint.stroke_width, "fillActive": s.fill_active, "appearanceItem": s.appearance_item()},
        "pasteRemembersLayers": d.paste_remembers_layers,
    })
}

/// What `file.find` matches: every given filter must hit (AND). `name` and `text` are
/// case-insensitive substrings; `kind` is the stored word (`layer`, `group`, `path`, `text`,
/// `image`, ...).
pub struct FindFilter {
    pub name: Option<String>,
    pub kind: Option<String>,
    pub text: Option<String>,
}

impl FindFilter {
    /// True when no effective filter was given (empty strings count as absent).
    pub fn is_empty(&self) -> bool {
        [self.name.as_ref(), self.kind.as_ref(), self.text.as_ref()].iter().all(|f| f.is_none())
    }

    fn hits(&self, n: &Node) -> bool {
        if let Some(needle) = &self.name
            && !n.display_name().to_lowercase().contains(needle)
        {
            return false;
        }
        if let Some(kind) = &self.kind
            && n.kind_word() != kind.as_str()
        {
            return false;
        }
        if let Some(needle) = &self.text {
            let NodeKind::Text(t) = &n.kind else { return false };
            if !t.plain_text().to_lowercase().contains(needle) {
                return false;
            }
        }
        true
    }
}

/// Search the whole layer tree, top of the stack first like the Layers panel.
/// Returns at most `limit` hits as `{id, name, kind, path}` (`path` is the ancestor
/// chain, layer first) plus the total hit count, so a capped reply stays explicit.
pub fn find_nodes(doc: &Document, filter: &FindFilter, limit: u64) -> (Vec<Value>, u64) {
    use std::sync::Arc;
    let mut out = Vec::new();
    let mut total = 0u64;
    let mut ancestors: Vec<u64> = Vec::new();
    fn walk(nodes: &[Arc<Node>], ancestors: &mut Vec<u64>, filter: &FindFilter, limit: u64, out: &mut Vec<Value>, total: &mut u64) {
        for n in nodes.iter().rev() {
            if filter.hits(n) {
                *total += 1;
                if (out.len() as u64) < limit {
                    let mut hit = json!({"id": n.id.0, "kind": n.kind_word(), "path": ancestors});
                    if let Some(name) = &n.name {
                        hit["name"] = json!(name);
                    }
                    out.push(hit);
                }
            }
            if let Some(ch) = n.children() {
                ancestors.push(n.id.0);
                walk(ch, ancestors, filter, limit, out, total);
                ancestors.pop();
            }
        }
    }
    walk(&doc.layers, &mut ancestors, filter, limit, &mut out, &mut total);
    (out, total)
}

/// Cap names as `stroke.set` takes them.
pub const CAPS: [(LineCap, &str); 3] = [(LineCap::Butt, "butt"), (LineCap::Round, "round"), (LineCap::Square, "square")];
/// Join names as `stroke.set` takes them.
pub const JOINS: [(LineJoin, &str); 3] = [(LineJoin::Miter, "miter"), (LineJoin::Round, "round"), (LineJoin::Bevel, "bevel")];
/// Stroke alignment names as `stroke.set` takes them.
pub const ALIGNS: [(StrokeAlign, &str); 3] = [(StrokeAlign::Center, "center"), (StrokeAlign::Inside, "inside"), (StrokeAlign::Outside, "outside")];

fn name_of<T: PartialEq>(table: &[(T, &'static str)], v: T) -> &'static str {
    table.iter().find(|(k, _)| *k == v).map_or("", |(_, n)| n)
}

/// The stroke an object's Stroke panel options describe: type's first run's character stroke,
/// else the topmost stroke of its own (groups and layers too). None without a stroke.
pub fn node_stroke(n: &Node) -> Option<StrokeLayer> {
    match &n.kind {
        NodeKind::Text(t) => Some(t.runs.first().map_or_else(|| kition_vector_doc::CharStyle::default().stroke_layer(), |r| r.style.stroke_layer())),
        _ => n.appearance.stroke().cloned(),
    }
}

/// A stroke's options in `stroke.set` terms: cap, join, miterLimit, align, dash (null when
/// solid), dashOffset, alignDashes, startArrow/endArrow (null for none), arrowAlign and profile,
/// plus widthPoints: the profile's `[t, left, right]` points (width factors; null when uniform)
/// and gradientMode: how a gradient lies on it (`paint.editGradient` strokeMode).
pub fn stroke_options(st: &StrokeLayer) -> Value {
    json!({
        "cap": name_of(&CAPS, st.cap),
        "join": name_of(&JOINS, st.join),
        "miterLimit": st.miter_limit,
        "align": name_of(&ALIGNS, st.align),
        "dash": st.dash.as_ref().map(|d| &d.pattern),
        "dashOffset": st.dash.as_ref().map_or(0.0, |d| d.offset),
        "alignDashes": st.dash.as_ref().is_some_and(|d| d.align_corners),
        "startArrow": st.start_arrow,
        "endArrow": st.end_arrow,
        "arrowAlign": if st.arrow_align == ArrowAlign::Tip { "tip" } else { "extend" },
        "profile": WidthProfile::id_of(st.profile.as_ref()),
        "widthPoints": st.profile.as_ref().map(|p| &p.points),
        "gradientMode": st.gradient_mode.name(),
    })
}

/// Which Stroke panel values the selected objects don't share (their fields show blank), and
/// whether Align Stroke applies to them (no open path or type among them).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StrokeMixed {
    pub weight: bool,
    pub cap: bool,
    pub join: bool,
    pub miter_limit: bool,
    pub align: bool,
    pub dash: bool,
    pub can_align: bool,
}
