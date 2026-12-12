//! How each offered command runs: its agent parameters checked and turned into the engine's own
//! commands and edits, its answer in typed ids. Every step runs inside the one undo step
//! [`super::call`] opens, so a failed call changes nothing.

use kition_vector_color::{BlendMode, Color, Paint};
use kition_vector_doc::{Appearance, AppearanceItem, NodeId, NodeKind, Selection, StrokeLayer};
use kition_vector_geom::{BezPath, PathData};
use serde_json::{Map, Value, json};

use super::{catalog, ids, paint};
use crate::cmd::bad;
use crate::{Result, Session};

/// Runs the engine command `cmd` as a step of the call.
fn step(s: &mut Session, cmd: &str, p: Value) -> Result<Value> {
    // A step that ended the call's undo step (as a drag's commit does) gets it again.
    s.begin_interaction("Agent")?;
    s.execute_step(cmd, &p).map(|(v, _)| v)
}

/// Runs `cmd` on `ids` as its selection (the engine's selection commands), as a step.
fn on(s: &mut Session, ids: &[NodeId], cmd: &str, p: Value) -> Result<Value> {
    let st = s.doc_mut()?;
    st.selection = Selection::default();
    st.selection.objects = ids.to_vec();
    step(s, cmd, p)
}

fn obj<'a>(cmd: &str, p: &'a Value) -> Result<&'a Map<String, Value>> {
    p.as_object().ok_or_else(|| bad(cmd, "the parameters are an object"))
}

/// The parameters the command lists; any other is refused, naming it.
fn known(cmd: &str, p: &Map<String, Value>) -> Result<()> {
    let Some(kept) = catalog::find(cmd) else { return Ok(()) };
    let listed = kept.schema.as_object().map(|m| m.keys().cloned().collect::<Vec<_>>()).unwrap_or_default();
    match p.keys().find(|k| !listed.contains(k)) {
        Some(k) => Err(bad(cmd, format!("`{k}` is not a parameter of {cmd}; it takes {}", listed.join(", ")))),
        None => Ok(()),
    }
}

fn finite(cmd: &str, v: &Value, member: &str) -> Result<f64> {
    v.as_f64().filter(|n| n.is_finite()).ok_or_else(|| bad(cmd, format!("`{member}` is {v}: a number")))
}

/// A frame `{x, y, width, height, rotation?}`: all four required unless `partial`.
fn frame(cmd: &str, v: &Value, member: &str, partial: bool, turns: bool) -> Result<Map<String, Value>> {
    let form = if turns { "{x, y, width, height, rotation?}" } else { "{x, y, width, height}" };
    let Some(f) = v.as_object() else { return Err(bad(cmd, format!("`{member}` is {v}: a frame is {form} in px"))) };
    let allowed: &[&str] = if turns { &["x", "y", "width", "height", "rotation"] } else { &["x", "y", "width", "height"] };
    if let Some(k) = f.keys().find(|k| !allowed.contains(&k.as_str())) {
        return Err(bad(cmd, format!("`{member}.{k}` is not a member of a frame; write {form}")));
    }
    let mut out = Map::new();
    for key in allowed {
        match f.get(*key) {
            Some(n) => {
                let n = finite(cmd, n, &format!("{member}.{key}"))?;
                if (*key == "width" || *key == "height") && n < 0.0 {
                    return Err(bad(cmd, format!("`{member}.{key}` is {n}: a size is 0 or more")));
                }
                if n.abs() > crate::MAX_COORD {
                    return Err(bad(cmd, format!("`{member}.{key}` is {n}: out of the canvas")));
                }
                out.insert((*key).to_owned(), json!(n));
            }
            None if partial || *key == "rotation" => {}
            None => return Err(bad(cmd, format!("`{member}.{key}` is missing; a frame is {form} in px"))),
        }
    }
    Ok(out)
}

fn num(f: &Map<String, Value>, key: &str) -> f64 {
    f.get(key).and_then(Value::as_f64).unwrap_or(0.0)
}

/// The top layer that takes new art when `parent` is left out. New art never goes anywhere else:
/// a `parent` that is locked or hidden (or in a locked or hidden layer) is refused, naming it.
fn insertion(s: &Session, cmd: &str, p: &Map<String, Value>) -> Result<NodeId> {
    let doc = &s.doc()?.doc;
    let parent = match p.get("parent") {
        Some(v) => ids::parse_parent(doc, cmd, "parent", v)?,
        None => doc.layers.last().map(|l| l.id).ok_or_else(|| bad(cmd, "the drawing has no layer; add one with layer.new"))?,
    };
    if !doc.is_editable(parent) {
        let node = doc.node(parent);
        let typed = if node.is_some_and(|n| n.is_layer()) { ids::layer(parent) } else { ids::shape(parent) };
        let named = node.and_then(|n| n.name.as_deref()).map(|name| format!("\"{name}\" ")).unwrap_or_default();
        let given = if p.contains_key("parent") { "`parent`" } else { "the top layer, where `parent` left out puts it," };
        return Err(bad(
            cmd,
            format!(
                "{given} {named}({typed}) is locked or hidden, or in a layer that is: show and unlock it (layer.setProps), or give another `parent`"
            ),
        ));
    }
    Ok(parent)
}

/// Runs the engine create `engine` with its new art going into `parent`, and gives the new object
/// the agent's look: `fills`, `strokes` (left out: none, and one black 1 px stroke), no opacity,
/// blend or graphic style of the person's.
fn create(s: &mut Session, cmd: &str, p: &Map<String, Value>, parent: NodeId, engine: &str, params: Value) -> Result<NodeId> {
    let (isolation, mode) = (s.doc()?.isolation, s.draw_mode);
    s.doc_mut()?.isolation = Some(parent);
    s.draw_mode = crate::DrawMode::Normal;
    let made = step(s, engine, params);
    s.doc_mut()?.isolation = isolation;
    s.draw_mode = mode;
    let made = made?;
    let id = made.get("id").and_then(crate::cmd::node_id_of).ok_or_else(|| bad(cmd, "the engine made no object"))?;
    look(s, cmd, p, id, true)?;
    Ok(id)
}

/// Sets `fills`, `strokes` and `name` of `id` from `p`; `new` gives the fixed defaults to what is left out.
fn look(s: &mut Session, cmd: &str, p: &Map<String, Value>, id: NodeId, new: bool) -> Result<()> {
    let doc = s.doc()?.doc.clone();
    let node = doc.node(id).ok_or(crate::EngineError::NoNode(id))?;
    let base = if new { Appearance::default() } else { node.appearance.clone() };
    let fills = match p.get("fills") {
        Some(v) => Some(paint::parse_fills(&doc, cmd, v, &paint::fills_of(&base))?),
        None if new => Some(vec![]),
        None => None,
    };
    let strokes = match p.get("strokes") {
        Some(v) => Some(paint::parse_strokes(&doc, cmd, v, &paint::strokes_of(&base))?),
        None if new && !matches!(node.kind, NodeKind::Text(_)) => {
            Some(vec![StrokeLayer::new(Paint::Solid { color: Color::BLACK, swatch: None, tint: 1.0 }, 1.0)])
        }
        None if new => Some(vec![]),
        None => None,
    };
    let name = match p.get("name") {
        Some(Value::String(n)) => Some(n.clone()),
        Some(v) => return Err(bad(cmd, format!("`name` is {v}: a string"))),
        None => None,
    };
    s.edit("Appearance", |d, _| {
        let n = d.node_mut(id).ok_or(crate::EngineError::NoNode(id))?;
        let mut a = base;
        if let Some(f) = fills {
            paint::replace(&mut a, true, f.into_iter().map(AppearanceItem::Fill).collect());
        }
        if let Some(st) = strokes {
            paint::replace(&mut a, false, st.into_iter().map(AppearanceItem::Stroke).collect());
        }
        n.appearance = a;
        if new {
            n.opacity = 1.0;
            n.blend = BlendMode::Normal;
            n.graphic_style = None;
        }
        if let Some(name) = name {
            n.name = (!name.is_empty()).then_some(name);
        }
        Ok(())
    })
}

/// Sizes `id` to `frame` exactly (strokes and corners keep their sizes).
fn set_frame(s: &mut Session, id: NodeId, frame: Map<String, Value>) -> Result<()> {
    step(
        s,
        "object.setFrame",
        json!({ "ids": [id.0], "frame": frame, "origin": "topLeft", "measure": "geometric", "strokes": false, "corners": false }),
    )?;
    Ok(())
}

fn count(cmd: &str, p: &Map<String, Value>, key: &str, default: u64, lo: u64, hi: u64) -> Result<u64> {
    match p.get(key) {
        None => Ok(default),
        Some(v) => v.as_u64().filter(|n| (lo..=hi).contains(n)).ok_or_else(|| bad(cmd, format!("`{key}` is {v}: a whole number from {lo} to {hi}"))),
    }
}

/// Corner radii, one number or by name, as `[topLeft, topRight, bottomRight, bottomLeft]`.
fn corners(cmd: &str, v: &Value) -> Result<[f64; 4]> {
    let ok = |n: Option<f64>, m: &str| {
        n.filter(|n| n.is_finite() && *n >= 0.0).ok_or_else(|| bad(cmd, format!("`corners{m}` is {v}: a radius is a number of px, 0 or more")))
    };
    match v {
        Value::Number(_) => {
            let r = ok(v.as_f64(), "")?;
            Ok([r; 4])
        }
        Value::Object(o) => {
            if let Some(k) = o.keys().find(|k| !["topLeft", "topRight", "bottomRight", "bottomLeft"].contains(&k.as_str())) {
                return Err(bad(cmd, format!("`corners.{k}` is not a corner: one number, or {{topLeft, topRight, bottomRight, bottomLeft}}")));
            }
            let at = |k: &str| match o.get(k) {
                Some(n) => ok(n.as_f64(), &format!(".{k}")),
                None => Err(bad(cmd, format!("`corners.{k}` is missing: give all four, or one number for all"))),
            };
            Ok([at("topLeft")?, at("topRight")?, at("bottomRight")?, at("bottomLeft")?])
        }
        _ => Err(bad(cmd, format!("`corners` is {v}: one number, or {{topLeft, topRight, bottomRight, bottomLeft}}"))),
    }
}

fn set_corners(s: &mut Session, cmd: &str, id: NodeId, radii: [f64; 4]) -> Result<()> {
    let is_rect =
        matches!(s.doc()?.doc.node(id).map(|n| &n.kind), Some(NodeKind::Path { live: Some(kition_vector_doc::LiveShape::Rectangle { .. }), .. }));
    if !is_rect {
        return Err(bad(cmd, format!("`corners` goes only with a rectangle; {} is not one", ids::shape(id))));
    }
    let mut groups: Vec<(f64, Vec<usize>)> = Vec::new();
    for (i, r) in radii.iter().enumerate() {
        match groups.iter_mut().find(|(g, _)| g == r) {
            Some((_, list)) => list.push(i),
            None => groups.push((*r, vec![i])),
        }
    }
    for (r, list) in groups {
        step(s, "object.setLiveShape", json!({ "ids": [id.0], "radius": r, "kind": "round", "corners": list }))?;
    }
    Ok(())
}

/// The Unicode-scalar `range` of `text` as byte offsets.
fn byte_range(cmd: &str, p: &Map<String, Value>, text: &str) -> Result<(usize, usize)> {
    let chars = text.chars().count();
    let (start, end) = match p.get("range") {
        None => (0, chars),
        Some(Value::Object(r)) => {
            if let Some(k) = r.keys().find(|k| !["start", "end"].contains(&k.as_str())) {
                return Err(bad(cmd, format!("`range.{k}` is not a member: a range is {{start, end}}")));
            }
            let at = |k: &str| {
                r.get(k)
                    .and_then(Value::as_u64)
                    .map(|n| n as usize)
                    .ok_or_else(|| bad(cmd, format!("`range.{k}` is missing or not a whole number: a range is {{start, end}}, characters from 0")))
            };
            (at("start")?, at("end")?)
        }
        Some(v) => return Err(bad(cmd, format!("`range` is {v}: {{start, end}}, characters counted from 0, end excluded"))),
    };
    if start > end || end > chars {
        return Err(bad(cmd, format!("`range` is {start}..{end}: the text has {chars} characters, so 0 <= start <= end <= {chars}")));
    }
    let byte = |c: usize| text.char_indices().nth(c).map_or(text.len(), |(b, _)| b);
    Ok((byte(start), byte(end)))
}

fn text_of(s: &Session, cmd: &str, id: NodeId) -> Result<String> {
    match s.doc()?.doc.node(id).map(|n| &n.kind) {
        Some(NodeKind::Text(t)) => Ok(t.plain_text()),
        _ => Err(bad(cmd, format!("`id` is {}: not a text object", ids::shape(id)))),
    }
}

/// Applies a character style (`text.style`'s `style`) to bytes `a..b` of the text `id`.
fn style_text(s: &mut Session, cmd: &str, id: NodeId, (a, b): (usize, usize), style: &Value) -> Result<()> {
    let doc = s.doc()?.doc.clone();
    let Some(o) = style.as_object() else { return Err(bad(cmd, format!("`style` is {style}: {}", catalog::TEXT_STYLE_FORM))) };
    let allowed = ["fontFamily", "fontStyle", "fontSize", "leading", "tracking", "fill", "stroke", "strokeWidth", "underline", "strikethrough"];
    if let Some(k) = o.keys().find(|k| !allowed.contains(&k.as_str())) {
        return Err(bad(cmd, format!("`style.{k}` is not a member: a style is {}", catalog::TEXT_STYLE_FORM)));
    }
    let text = |k: &str| -> Result<Option<String>> {
        match o.get(k) {
            None => Ok(None),
            Some(Value::String(t)) if !t.is_empty() => Ok(Some(t.clone())),
            Some(v) => Err(bad(cmd, format!("`style.{k}` is {v}: a name"))),
        }
    };
    let family = text("fontFamily")?;
    let font_style = text("fontStyle")?;
    let size = paint::number(cmd, o, "fontSize", "style.fontSize", 0.1, 1296.0)?;
    let leading = paint::number(cmd, o, "leading", "style.leading", 0.0, 5000.0)?;
    let tracking = paint::number(cmd, o, "tracking", "style.tracking", -1000.0, 10_000.0)?;
    let stroke_width = paint::number(cmd, o, "strokeWidth", "style.strokeWidth", 0.0, 1000.0)?;
    let paint_of = |k: &str| -> Result<Option<Paint>> {
        match o.get(k) {
            None => Ok(None),
            Some(Value::Object(m)) => {
                if let Some(x) = m.keys().find(|x| !["color", "gradient", "swatch", "tint", "pattern", "none"].contains(&x.as_str())) {
                    return Err(bad(cmd, format!("`style.{k}.{x}` is not a member: {}", paint::PAINT_FORM)));
                }
                paint::parse_paint(&doc, cmd, m, &format!("style.{k}"), None).map(Some)
            }
            Some(v) => Err(bad(cmd, format!("`style.{k}` is {v}: {}", paint::PAINT_FORM))),
        }
    };
    let fill = paint_of("fill")?;
    let stroke = paint_of("stroke")?;
    let flag = |k: &str| -> Result<Option<bool>> {
        match o.get(k) {
            None => Ok(None),
            Some(Value::Bool(b)) => Ok(Some(*b)),
            Some(v) => Err(bad(cmd, format!("`style.{k}` is {v}: true or false"))),
        }
    };
    let (underline, strike) = (flag("underline")?, flag("strikethrough")?);
    s.edit("Character Style", |d, _| {
        let Some(NodeKind::Text(t)) = d.node_mut(id).map(|n| &mut n.kind) else { return Err(crate::EngineError::NoNode(id)) };
        let whole = a == 0 && b == kition_vector_text::edit::runs_len(&t.runs);
        let apply = |cs: &mut kition_vector_doc::CharStyle| {
            if let Some(f) = &family {
                cs.font_family.clone_from(f);
            }
            if let Some(f) = &font_style {
                cs.font_style.clone_from(f);
            }
            if let Some(n) = size {
                cs.size = n;
            }
            if let Some(n) = leading {
                cs.leading = Some(n);
            }
            if let Some(n) = tracking {
                cs.tracking = n;
            }
            if let Some(p) = &fill {
                cs.fill = p.clone();
            }
            if let Some(p) = &stroke {
                cs.stroke = p.clone();
            }
            if let Some(n) = stroke_width {
                cs.stroke_width = n;
            }
            if let Some(u) = underline {
                cs.underline = u;
            }
            if let Some(u) = strike {
                cs.strikethrough = u;
            }
        };
        if whole && a == b {
            // An empty text: its one run takes the style.
            t.runs.iter_mut().for_each(|r| apply(&mut r.style));
        } else {
            kition_vector_text::edit::style_range(&mut t.runs, a, b, apply);
        }
        crate::cmd::typecmd::refresh_bounds(t);
        Ok(())
    })
}

/// Sets paragraph attributes (`text.paragraph`'s `style`) of the paragraphs of text `id` that
/// bytes `range` touch (`None`: every paragraph).
fn paragraph_text(s: &mut Session, cmd: &str, id: NodeId, range: Option<(usize, usize)>, style: &Value) -> Result<()> {
    use kition_vector_doc::{Align, AlignLast, Justify};
    let Some(o) = style.as_object() else { return Err(bad(cmd, format!("`style` is {style}: {}", catalog::PARAGRAPH_FORM))) };
    let allowed = ["align", "alignLast", "indentLeft", "indentRight", "indentFirstLine"];
    if let Some(k) = o.keys().find(|k| !allowed.contains(&k.as_str())) {
        return Err(bad(cmd, format!("`style.{k}` is not a member: a paragraph style is {}", catalog::PARAGRAPH_FORM)));
    }
    let word = |k: &str, words: &[&str]| -> Result<Option<String>> {
        match o.get(k) {
            None => Ok(None),
            Some(Value::String(w)) if words.contains(&w.as_str()) => Ok(Some(w.clone())),
            Some(v) => Err(bad(cmd, format!("`style.{k}` is {v}: one of {}", words.join(", ")))),
        }
    };
    let align = word("align", &Align::ALL.map(Align::id))?;
    let last = word("alignLast", &AlignLast::ALL.map(AlignLast::id))?;
    let align = align.and_then(|w| Align::ALL.into_iter().find(|a| a.id() == w));
    let last = last.and_then(|w| AlignLast::ALL.into_iter().find(|a| a.id() == w));
    const MAX: f64 = 1296.0;
    let left = paint::number(cmd, o, "indentLeft", "style.indentLeft", -MAX, MAX)?;
    let right = paint::number(cmd, o, "indentRight", "style.indentRight", -MAX, MAX)?;
    let first = paint::number(cmd, o, "indentFirstLine", "style.indentFirstLine", -MAX, MAX)?;
    s.edit("Paragraph", |d, _| {
        let Some(NodeKind::Text(t)) = d.node_mut(id).map(|n| &mut n.kind) else { return Err(crate::EngineError::NoNode(id)) };
        let span = range.map(|(a, b)| t.paragraphs_in(a, b));
        let mut refused = None;
        t.edit_paras(span, |para| {
            if align.is_some() || last.is_some() {
                let (now, now_last) = para.justify.split();
                let a = align.unwrap_or(now);
                // A justified paragraph keeps where its last line goes unless it is given.
                let l = match (align, last) {
                    (_, Some(l)) => Some(l),
                    (Some(Align::Justify) | None, None) => now_last,
                    (Some(_), None) => None,
                };
                match Justify::join(a, l) {
                    Some(j) => para.justify = j,
                    None => refused = Some(a),
                }
            }
            if let Some(v) = left {
                para.left_indent = v;
            }
            if let Some(v) = right {
                para.right_indent = v;
            }
            if let Some(v) = first {
                para.first_line_indent = v;
            }
        });
        if let Some(a) = refused {
            return Err(bad(
                cmd,
                format!("`style.alignLast` places a justified paragraph's last line: give it with `align: \"justify\"`, not `{}`", a.id()),
            ));
        }
        crate::cmd::typecmd::refresh_bounds(t);
        Ok(())
    })
}

fn answer_ids(doc: &kition_vector_doc::Document, list: &[NodeId]) -> Value {
    json!(list.iter().map(|id| ids::node(doc, *id)).collect::<Vec<_>>())
}

fn ids_in(v: &Value) -> Vec<NodeId> {
    v.as_array().into_iter().flatten().filter_map(crate::cmd::node_id_of).collect()
}

/// Runs the offered command `cmd` with the agent's parameters `p`.
pub fn run(s: &mut Session, cmd: &str, p: &Value) -> Result<Value> {
    let p = obj(cmd, p)?;
    known(cmd, p)?;
    let doc = s.doc()?.doc.clone();
    match cmd {
        "shape.rectangle" | "shape.ellipse" | "shape.polygon" | "shape.star" => {
            let parent = insertion(s, cmd, p)?;
            let f = frame(cmd, p.get("frame").unwrap_or(&Value::Null), "frame", false, true)?;
            let (x, y, w, h, rot) = (num(&f, "x"), num(&f, "y"), num(&f, "width"), num(&f, "height"), num(&f, "rotation"));
            let (cx, cy, r) = (x + w / 2.0, y + h / 2.0, w.max(h).max(0.01) / 2.0);
            let (engine, params) = match cmd {
                "shape.rectangle" => ("shape.rectangle", json!({ "x": x, "y": y, "width": w, "height": h, "rotation": rot })),
                "shape.ellipse" => ("shape.ellipse", json!({ "x": x, "y": y, "width": w, "height": h, "rotation": rot })),
                "shape.polygon" => ("shape.polygon", json!({ "cx": cx, "cy": cy, "radius": r, "sides": count(cmd, p, "sides", 6, 3, 1000)? })),
                _ => {
                    let inner = paint::number(cmd, p, "innerRadius", "innerRadius", 0.01, 1.0)?.unwrap_or(0.5);
                    ("shape.star", json!({ "cx": cx, "cy": cy, "radius1": r, "radius2": r * inner, "points": count(cmd, p, "points", 5, 3, 1000)? }))
                }
            };
            if cmd == "shape.rectangle" && p.contains_key("corners") {
                corners(cmd, p.get("corners").unwrap_or(&Value::Null))?;
            } else if p.contains_key("corners") {
                return Err(bad(cmd, "`corners` goes only with shape.rectangle"));
            }
            let id = create(s, cmd, p, parent, engine, params)?;
            if matches!(cmd, "shape.polygon" | "shape.star") {
                set_frame(s, id, f)?;
            }
            if let Some(v) = p.get("corners") {
                let radii = corners(cmd, v)?;
                set_corners(s, cmd, id, radii)?;
            }
            Ok(json!({ "id": ids::shape(id) }))
        }
        "shape.line" => {
            let parent = insertion(s, cmd, p)?;
            let a = paint::parse_point(cmd, "from", p.get("from").ok_or_else(|| bad(cmd, "`from` is missing: [x, y] in px"))?)?;
            let b = paint::parse_point(cmd, "to", p.get("to").ok_or_else(|| bad(cmd, "`to` is missing: [x, y] in px"))?)?;
            let id = create(s, cmd, p, parent, "shape.line", json!({ "x1": a.x, "y1": a.y, "x2": b.x, "y2": b.y }))?;
            Ok(json!({ "id": ids::shape(id) }))
        }
        "path.add" => {
            let parent = insertion(s, cmd, p)?;
            let d = p
                .get("d")
                .and_then(Value::as_str)
                .filter(|d| !d.trim().is_empty())
                .ok_or_else(|| bad(cmd, "`d` is missing: SVG path data, as \"M 10 10 L 90 10 L 50 80 Z\""))?;
            BezPath::from_svg(d).map_err(|e| bad(cmd, format!("`d` is not SVG path data ({e}): write it as \"M 10 10 L 90 10 L 50 80 Z\"")))?;
            let id = create(s, cmd, p, parent, "path.add", json!({ "d": d }))?;
            Ok(json!({ "id": ids::shape(id) }))
        }
        "text.add" => {
            let parent = insertion(s, cmd, p)?;
            let text = p.get("text").and_then(Value::as_str).ok_or_else(|| bad(cmd, "`text` is missing: the characters, a string"))?;
            let params = match (p.get("at"), p.get("frame")) {
                (Some(at), None) => {
                    let at = paint::parse_point(cmd, "at", at)?;
                    json!({ "x": at.x, "y": at.y, "text": text, "fontSize": 12 })
                }
                (None, Some(f)) => {
                    let f = frame(cmd, f, "frame", false, false)?;
                    json!({ "x": num(&f, "x"), "y": num(&f, "y"), "text": text, "fontSize": 12, "area": { "width": num(&f, "width"), "height": num(&f, "height"), "fit": "none" } })
                }
                (Some(_), Some(_)) => {
                    return Err(bad(cmd, "`at` and `frame` are both given: point text takes `at`, area text `frame`, one of the two"));
                }
                (None, None) => return Err(bad(cmd, "`at` or `frame` is missing: point text starts `at` [x, y]; area text flows in `frame`")),
            };
            let id = create(s, cmd, p, parent, "text.add", params)?;
            let len = text_of(s, cmd, id)?.len();
            let black = json!({ "fill": { "color": { "rgb": "#000000" } }, "stroke": { "none": true }, "fontSize": 12 });
            style_text(s, cmd, id, (0, len), &black)?;
            if let Some(style) = p.get("style") {
                style_text(s, cmd, id, (0, len), style)?;
            }
            Ok(json!({ "id": ids::shape(id) }))
        }
        "symbol.place" => {
            let parent = insertion(s, cmd, p)?;
            let name = ids::parse_symbol(&doc, cmd, "symbol", p.get("symbol").unwrap_or(&Value::Null))?;
            let f = p.get("frame").map(|f| frame(cmd, f, "frame", false, true)).transpose()?;
            let (isolation, mode) = (s.doc()?.isolation, s.draw_mode);
            s.doc_mut()?.isolation = Some(parent);
            s.draw_mode = crate::DrawMode::Normal;
            let made = step(s, "symbol.place", json!({ "name": name }));
            s.doc_mut()?.isolation = isolation;
            s.draw_mode = mode;
            let id = made?.get("id").and_then(crate::cmd::node_id_of).ok_or_else(|| bad(cmd, "no instance was placed"))?;
            if let Some(f) = f {
                set_frame(s, id, f)?;
            }
            if let Some(n) = p.get("name") {
                let n = n.as_str().ok_or_else(|| bad(cmd, format!("`name` is {n}: a string")))?.to_owned();
                s.edit("Name", |d, _| {
                    if let Some(node) = d.node_mut(id) {
                        node.name = (!n.is_empty()).then_some(n);
                    }
                    Ok(())
                })?;
            }
            Ok(json!({ "id": ids::shape(id) }))
        }
        "image.place" => {
            let parent = insertion(s, cmd, p)?;
            let path = match p.get("path") {
                Some(Value::String(path)) if !path.trim().is_empty() => path.clone(),
                Some(v) => return Err(bad(cmd, format!("`path` is {v}: a picture file of the workspace, as \"pictures/logo.png\""))),
                None => return Err(bad(cmd, "`path` is missing: a picture file of the workspace, as \"pictures/logo.png\"")),
            };
            let extension = path.rsplit('/').next().and_then(|file| file.rsplit_once('.')).map(|(_, e)| e.to_ascii_lowercase());
            if !extension.as_deref().is_some_and(|e| catalog::IMAGE_FILES.contains(&e)) {
                return Err(bad(cmd, format!("`path` is {path}: it takes a PNG, JPEG, GIF, WebP, TIFF or BMP file")));
            }
            let f = p.get("frame").map(|f| frame(cmd, f, "frame", false, true)).transpose()?;
            let name = match p.get("name") {
                None => None,
                Some(Value::String(n)) => Some(n.clone()),
                Some(v) => return Err(bad(cmd, format!("`name` is {v}: a string"))),
            };
            let (isolation, mode) = (s.doc()?.isolation, s.draw_mode);
            s.doc_mut()?.isolation = Some(parent);
            s.draw_mode = crate::DrawMode::Normal;
            // Read through the host, which lends a file of the workspace only; placed from its bytes.
            let bytes = crate::cmd::fileio::read_file(&path);
            let made = bytes.and_then(|bytes| {
                let name = path.rsplit('/').next().unwrap_or(&path).to_owned();
                step(s, "file.place", json!({ "name": name, "dataBase64": kition_vector_format::base64_encode(&bytes), "link": false }))
            });
            s.doc_mut()?.isolation = isolation;
            s.draw_mode = mode;
            let made = made.map_err(|e| bad(cmd, format!("`path` is {path}: {e}")))?;
            let id = ids_in(&made["ids"]).first().copied().ok_or_else(|| bad(cmd, "no image was placed"))?;
            if !matches!(s.doc()?.doc.node(id).map(|n| &n.kind), Some(NodeKind::Image(_))) {
                return Err(bad(cmd, format!("`path` is {path}: not a picture; it takes a PNG, JPEG, GIF, WebP, TIFF or BMP file")));
            }
            if let Some(f) = f {
                set_frame(s, id, f)?;
            }
            s.edit("Name", |d, _| {
                if let Some(node) = d.node_mut(id) {
                    node.name = name.filter(|n| !n.is_empty());
                }
                Ok(())
            })?;
            Ok(json!({ "id": ids::shape(id) }))
        }
        "object.setProps" => {
            let list = ids::parse_shapes(&doc, cmd, &Value::Object(p.clone()))?;
            if p.contains_key("d") && list.len() != 1 {
                return Err(bad(
                    cmd,
                    format!("`d` sets one path's geometry, with exactly one id, and `ids` names {}: give one id per call", list.len()),
                ));
            }
            let opacity = paint::number(cmd, p, "opacity", "opacity", 0.0, 1.0)?;
            let blend = paint::parse_blend(cmd, p, "blend")?;
            let flag = |k: &str| -> Result<Option<bool>> {
                match p.get(k) {
                    None => Ok(None),
                    Some(Value::Bool(b)) => Ok(Some(*b)),
                    Some(v) => Err(bad(cmd, format!("`{k}` is {v}: true or false"))),
                }
            };
            let (hidden, locked) = (flag("hidden")?, flag("locked")?);
            let path = match p.get("d") {
                None => None,
                Some(d) => {
                    let text = d.as_str().unwrap_or_default();
                    let bp = BezPath::from_svg(text)
                        .map_err(|e| bad(cmd, format!("`d` is not SVG path data ({e}): write it as \"M 10 10 L 90 10 Z\"")))?;
                    let target = list.first().copied().unwrap_or_default();
                    if !matches!(doc.node(target).map(|n| &n.kind), Some(NodeKind::Path { .. })) {
                        return Err(bad(cmd, format!("`d` goes only with a path; {} is not one", ids::shape(target))));
                    }
                    Some(PathData::from_bezpath(&bp))
                }
            };
            let radii = p.get("corners").map(|v| corners(cmd, v)).transpose()?;
            for id in &list {
                let mut each = p.clone();
                each.retain(|k, _| ["fills", "strokes", "name"].contains(&k.as_str()));
                look(s, cmd, &each, *id, false)?;
            }
            s.edit("Object Properties", |d, _| {
                for id in &list {
                    let n = d.node_mut(*id).ok_or(crate::EngineError::NoNode(*id))?;
                    if let Some(h) = hidden {
                        n.visible = !h;
                    }
                    if let Some(l) = locked {
                        n.locked = l;
                    }
                    if let Some(o) = opacity {
                        n.opacity = o as f32;
                    }
                    if let Some(b) = blend {
                        n.blend = b;
                    }
                    if let (Some(new), NodeKind::Path { path, live, .. }) = (&path, &mut n.kind) {
                        *path = new.clone();
                        *live = None;
                    }
                }
                Ok(())
            })?;
            if let Some(radii) = radii {
                for id in &list {
                    set_corners(s, cmd, *id, radii)?;
                }
            }
            Ok(json!({}))
        }
        "object.transform" => {
            let list = ids::parse_shapes(&doc, cmd, &Value::Object(p.clone()))?;
            let groups: Vec<&str> = [
                ("frame", &["frame"][..]),
                ("dx/dy", &["dx", "dy"][..]),
                ("rotateBy", &["rotateBy"][..]),
                ("scaleX/scaleY", &["scaleX", "scaleY"][..]),
                ("flipH/flipV", &["flipH", "flipV"][..]),
            ]
            .iter()
            .filter(|(_, keys)| keys.iter().any(|k| p.contains_key(*k)))
            .map(|(name, _)| *name)
            .collect();
            const RULE: &str =
                "object.transform makes one change per call: `frame` (one object), `dx`/`dy`, `rotateBy`, `scaleX`/`scaleY`, or `flipH`/`flipV`";
            match groups.as_slice() {
                [_] => {}
                [] => return Err(bad(cmd, format!("nothing to change: {RULE}"))),
                _ => return Err(bad(cmd, format!("{} are given together: {RULE}", groups.join(" and ")))),
            }
            match groups.first().copied().unwrap_or_default() {
                "frame" => {
                    if list.len() != 1 {
                        return Err(bad(
                            cmd,
                            format!(
                                "`frame` sets one object's box, with exactly one id, and `ids` names {}: give one id per call, or move several by `dx`/`dy`",
                                list.len()
                            ),
                        ));
                    }
                    let f = frame(cmd, p.get("frame").unwrap_or(&Value::Null), "frame", false, true)?;
                    // The frame as read, written back: nothing changes (no gradient is pinned).
                    let now = crate::inspect::frame_json(doc.node(list[0]).and_then(kition_vector_doc::Node::oriented_box));
                    let same = ["x", "y", "width", "height", "rotation"]
                        .iter()
                        .all(|k| (num(&f, k) - now.get(*k).and_then(Value::as_f64).unwrap_or(0.0)).abs() < 1e-6);
                    if !same {
                        set_frame(s, list[0], f)?;
                    }
                }
                "dx/dy" => {
                    let dx = p.get("dx").map(|v| finite(cmd, v, "dx")).transpose()?.unwrap_or(0.0);
                    let dy = p.get("dy").map(|v| finite(cmd, v, "dy")).transpose()?.unwrap_or(0.0);
                    on(s, &list, "object.move", json!({ "dx": dx, "dy": dy, "patterns": true }))?;
                }
                "rotateBy" => {
                    let a = finite(cmd, p.get("rotateBy").unwrap_or(&Value::Null), "rotateBy")?;
                    for id in &list {
                        on(s, &[*id], "object.rotate", json!({ "angle": a, "patterns": true }))?;
                    }
                }
                "scaleX/scaleY" => {
                    let k = |key: &str| -> Result<f64> {
                        match p.get(key) {
                            None => Ok(1.0),
                            Some(v) => v
                                .as_f64()
                                .filter(|n| n.is_finite() && *n > 0.0 && *n <= 1000.0)
                                .ok_or_else(|| bad(cmd, format!("`{key}` is {v}: a ratio above 0 (1: the same size)"))),
                        }
                    };
                    let (sx, sy) = (k("scaleX")?, k("scaleY")?);
                    on(
                        s,
                        &list,
                        "object.scale",
                        json!({ "sx": sx, "sy": sy, "origin": "topLeft", "strokes": false, "corners": false, "patterns": true }),
                    )?;
                }
                _ => {
                    let flag = |k: &str| -> Result<bool> {
                        match p.get(k) {
                            None => Ok(false),
                            Some(Value::Bool(b)) => Ok(*b),
                            Some(v) => Err(bad(cmd, format!("`{k}` is {v}: true or false"))),
                        }
                    };
                    let (h, v) = (flag("flipH")?, flag("flipV")?);
                    for id in &list {
                        if h {
                            on(s, &[*id], "object.reflect", json!({ "axis": "vertical", "patterns": true }))?;
                        }
                        if v {
                            on(s, &[*id], "object.reflect", json!({ "axis": "horizontal", "patterns": true }))?;
                        }
                    }
                }
            }
            Ok(json!({}))
        }
        "arrange.bringToFront" | "arrange.bringForward" | "arrange.sendBackward" | "arrange.sendToBack" => {
            let list = ids::parse_shapes(&doc, cmd, &Value::Object(p.clone()))?;
            on(s, &list, cmd, json!({}))?;
            Ok(json!({}))
        }
        "object.reparent" => {
            let list = ids::parse_shapes(&doc, cmd, &Value::Object(p.clone()))?;
            let parent = ids::parse_parent(
                &doc,
                cmd,
                "parent",
                p.get("parent").ok_or_else(|| bad(cmd, "`parent` is missing: a layer's `layer:…` id or a group's `shape:…` id"))?,
            )?;
            if list.iter().any(|id| *id == parent || doc.ancestry(parent).is_some_and(|a| a.contains(id))) {
                return Err(bad(cmd, "`parent` is one of the moved objects or inside one: an object cannot hold itself"));
            }
            let before = p.get("before").map(|v| ids::parse_shape(&doc, cmd, "before", v)).transpose()?;
            if let Some(b) = before
                && doc.parent_of(b) != Some(parent)
            {
                return Err(bad(
                    cmd,
                    format!("`before` is {}, which is not in {}: name an object `parent` holds", ids::shape(b), ids::node(&doc, parent)),
                ));
            }
            for id in &list {
                let now = &s.doc()?.doc;
                let index = match before {
                    Some(b) => now.position(b).map(|(_, i, _)| i).unwrap_or(0),
                    None => usize::MAX,
                };
                let index = if index == usize::MAX { now.children(Some(parent)).map_or(0, Vec::len) } else { index };
                step(s, "node.move", json!({ "id": id.0, "parent": parent.0, "index": index }))?;
            }
            Ok(json!({}))
        }
        "layer.move" => {
            let list = ids::parse_layers(&doc, cmd, &Value::Object(p.clone()))?;
            let parent = p.get("parent").map(|v| ids::parse_layer(&doc, cmd, "parent", v)).transpose()?;
            let before = p.get("before").map(|v| ids::parse_layer(&doc, cmd, "before", v)).transpose()?;
            if let Some(b) = before
                && doc.parent_of(b) != parent
            {
                return Err(bad(cmd, format!("`before` is {}, which is not in the place `parent` names", ids::layer(b))));
            }
            for id in &list {
                let now = &s.doc()?.doc;
                let index = match before {
                    Some(b) => now.position(b).map(|(_, i, _)| i).unwrap_or(0),
                    None => now.children(parent).map_or(0, Vec::len),
                };
                step(s, "node.move", json!({ "id": id.0, "parent": parent.map(|p| p.0), "index": index }))?;
            }
            Ok(json!({}))
        }
        "arrange.group" => {
            let list = ids::parse_shapes(&doc, cmd, &Value::Object(p.clone()))?;
            if list.len() < 2 {
                return Err(bad(cmd, "`ids` names one object: a group holds two or more"));
            }
            let made = on(s, &list, "arrange.group", json!({}))?;
            let id = made.get("id").and_then(crate::cmd::node_id_of).ok_or_else(|| bad(cmd, "no group was made"))?;
            Ok(json!({ "id": ids::shape(id) }))
        }
        "arrange.ungroup" => {
            let list = ids::parse_shapes(&doc, cmd, &Value::Object(p.clone()))?;
            let mut members = Vec::new();
            for id in &list {
                match doc.node(*id).map(|n| &n.kind) {
                    Some(NodeKind::Group { children, .. }) => members.extend(children.iter().map(|c| c.id)),
                    _ => return Err(bad(cmd, format!("`ids` names {}, which is not a group", ids::shape(*id)))),
                }
            }
            on(s, &list, "arrange.ungroup", json!({}))?;
            let now = &s.doc()?.doc;
            members.retain(|m| now.node(*m).is_some());
            Ok(json!({ "ids": answer_ids(now, &members) }))
        }
        "arrange.align" => {
            let list = ids::parse_shapes(&doc, cmd, &Value::Object(p.clone()))?;
            let edge = paint_word(cmd, p, "edge", &["left", "center", "right", "top", "middle", "bottom"])?;
            let reference = match p.get("artboard") {
                Some(v) => {
                    let a = ids::parse_artboard(&doc, cmd, "artboard", v)?;
                    doc.artboards.iter().find(|b| ids::artboard(b.id) == a).map(|b| b.rect)
                }
                None => {
                    if list.len() < 2 {
                        return Err(bad(cmd, "`ids` names one object: align two or more to each other, or one to an `artboard`"));
                    }
                    doc.bounds_of(&list, false)
                }
            }
            .ok_or_else(|| bad(cmd, "the objects have no extent to align"))?;
            for id in &list {
                let Some(b) = s.doc()?.doc.bounds_of(&[*id], false) else { continue };
                let (dx, dy) = match edge {
                    "left" => (reference.x0 - b.x0, 0.0),
                    "center" => (reference.center().x - b.center().x, 0.0),
                    "right" => (reference.x1 - b.x1, 0.0),
                    "top" => (0.0, reference.y0 - b.y0),
                    "middle" => (0.0, reference.center().y - b.center().y),
                    _ => (0.0, reference.y1 - b.y1),
                };
                if dx != 0.0 || dy != 0.0 {
                    on(s, &[*id], "object.move", json!({ "dx": dx, "dy": dy, "patterns": true }))?;
                }
            }
            Ok(json!({}))
        }
        "arrange.distribute" => {
            let list = ids::parse_shapes(&doc, cmd, &Value::Object(p.clone()))?;
            let axis = paint_word(cmd, p, "axis", &["horizontal", "vertical"])?;
            if list.len() < 3 {
                return Err(bad(cmd, "`ids` names fewer than three objects: distributing spaces three or more"));
            }
            let mut boxes: Vec<(NodeId, kition_vector_geom::Rect)> =
                list.iter().filter_map(|id| doc.bounds_of(&[*id], false).map(|b| (*id, b))).collect();
            let h = axis == "horizontal";
            boxes.sort_by(|a, b| {
                let (ka, kb) = if h { (a.1.center().x, b.1.center().x) } else { (a.1.center().y, b.1.center().y) };
                ka.total_cmp(&kb)
            });
            let n = boxes.len();
            if n >= 3 {
                let first = if h { boxes[0].1.center().x } else { boxes[0].1.center().y };
                let last = if h { boxes[n - 1].1.center().x } else { boxes[n - 1].1.center().y };
                let gap = (last - first) / (n - 1) as f64;
                for (i, (id, b)) in boxes.iter().enumerate().take(n - 1).skip(1) {
                    let want = first + gap * i as f64;
                    let now = if h { b.center().x } else { b.center().y };
                    let (dx, dy) = if h { (want - now, 0.0) } else { (0.0, want - now) };
                    if dx != 0.0 || dy != 0.0 {
                        on(s, &[*id], "object.move", json!({ "dx": dx, "dy": dy, "patterns": true }))?;
                    }
                }
            }
            Ok(json!({}))
        }
        "object.combine" => {
            let list = ids::parse_shapes(&doc, cmd, &Value::Object(p.clone()))?;
            let op = paint_word(
                cmd,
                p,
                "operation",
                &["union", "subtract", "intersect", "exclude", "divide", "trim", "merge", "crop", "outline", "subtractBack"],
            )?;
            if list.len() < 2 && op != "outline" && op != "divide" {
                return Err(bad(cmd, "`ids` names one object: combining takes two or more"));
            }
            let engine = match op {
                "union" => "object.pathfinder.unite",
                "subtract" => "object.pathfinder.minusFront",
                "intersect" => "object.pathfinder.intersect",
                "exclude" => "object.pathfinder.exclude",
                "divide" => "object.pathfinder.divide",
                "trim" => "object.pathfinder.trim",
                "merge" => "object.pathfinder.merge",
                "crop" => "object.pathfinder.crop",
                "outline" => "object.pathfinder.outline",
                _ => "object.pathfinder.minusBack",
            };
            let made = on(s, &list, engine, json!({}))?;
            let now = &s.doc()?.doc;
            Ok(json!({ "ids": answer_ids(now, &ids_in(made.get("ids").unwrap_or(&Value::Null))) }))
        }
        "edit.delete" => {
            let list = ids::parse_shapes(&doc, cmd, &Value::Object(p.clone()))?;
            step(s, "edit.delete", json!({ "ids": list.iter().map(|i| i.0).collect::<Vec<_>>() }))?;
            Ok(json!({}))
        }
        "edit.duplicate" => {
            let list = ids::parse_shapes(&doc, cmd, &Value::Object(p.clone()))?;
            let (dx, dy) = match p.get("offset") {
                None => (0.0, 0.0),
                Some(v) => {
                    let pt = paint::parse_point(cmd, "offset", v)?;
                    (pt.x, pt.y)
                }
            };
            let made = step(s, "edit.duplicate", json!({ "ids": list.iter().map(|i| i.0).collect::<Vec<_>>(), "dx": dx, "dy": dy }))?;
            let now = &s.doc()?.doc;
            Ok(json!({ "ids": answer_ids(now, &ids_in(made.get("ids").unwrap_or(&Value::Null))) }))
        }
        "text.setText" => {
            let id = ids::parse_one(&doc, cmd, &Value::Object(p.clone()))?;
            let text = text_of(s, cmd, id)?;
            let insert = p.get("text").and_then(Value::as_str).ok_or_else(|| bad(cmd, "`text` is missing: the new characters, a string"))?;
            let (a, b) = byte_range(cmd, p, &text)?;
            step(s, "text.editRange", json!({ "id": id.0, "start": a, "end": b, "insert": insert }))?;
            Ok(json!({}))
        }
        "text.style" => {
            let id = ids::parse_one(&doc, cmd, &Value::Object(p.clone()))?;
            let text = text_of(s, cmd, id)?;
            let range = byte_range(cmd, p, &text)?;
            let style = p.get("style").ok_or_else(|| bad(cmd, format!("`style` is missing: {}", catalog::TEXT_STYLE_FORM)))?;
            style_text(s, cmd, id, range, style)?;
            Ok(json!({}))
        }
        "text.paragraph" => {
            let id = ids::parse_one(&doc, cmd, &Value::Object(p.clone()))?;
            let text = text_of(s, cmd, id)?;
            let range = if p.contains_key("range") { Some(byte_range(cmd, p, &text)?) } else { None };
            let style = p.get("style").ok_or_else(|| bad(cmd, format!("`style` is missing: {}", catalog::PARAGRAPH_FORM)))?;
            paragraph_text(s, cmd, id, range, style)?;
            Ok(json!({}))
        }
        "artboard.new" => {
            let f = frame(cmd, p.get("frame").unwrap_or(&Value::Null), "frame", false, false)?;
            let mut params = json!({ "frame": f });
            if let Some(n) = p.get("name") {
                params["name"] = n.clone();
            }
            let made = step(s, "artboard.new", params)?;
            Ok(json!({ "id": made.get("id").cloned().unwrap_or(Value::Null) }))
        }
        "artboard.setProps" => {
            let a = ids::parse_artboard(&doc, cmd, "id", p.get("id").unwrap_or(&Value::Null))?;
            let mut params = json!({ "id": a });
            if let Some(f) = p.get("frame") {
                params["frame"] = json!(frame(cmd, f, "frame", true, false)?);
            }
            if let Some(n) = p.get("name") {
                params["name"] = n.clone();
            }
            step(s, "artboard.setProps", params)?;
            Ok(json!({}))
        }
        "artboard.delete" => {
            let a = ids::parse_artboard(&doc, cmd, "id", p.get("id").unwrap_or(&Value::Null))?;
            step(s, "artboard.delete", json!({ "id": a }))?;
            Ok(json!({}))
        }
        "layer.new" => {
            let mut params = Map::new();
            if let Some(n) = p.get("name") {
                params.insert("name".into(), n.clone());
            }
            if let Some(c) = p.get("color") {
                params.insert("color".into(), c.clone());
            }
            let made = match p.get("parent") {
                Some(v) => {
                    let parent = ids::parse_layer(&doc, cmd, "parent", v)?;
                    params.insert("parent".into(), json!(parent.0));
                    step(s, "layer.newSublayer", Value::Object(params))?
                }
                None => {
                    params.insert("top".into(), json!(true));
                    step(s, "layer.new", Value::Object(params))?
                }
            };
            let id = made.get("id").and_then(crate::cmd::node_id_of).ok_or_else(|| bad(cmd, "no layer was made"))?;
            Ok(json!({ "id": ids::layer(id) }))
        }
        "layer.setProps" => {
            let list = ids::parse_layers(&doc, cmd, &Value::Object(p.clone()))?;
            let mut params = p.clone();
            params.insert("ids".into(), json!(list.iter().map(|i| i.0).collect::<Vec<_>>()));
            step(s, "layer.setProps", Value::Object(params))?;
            Ok(json!({}))
        }
        "layer.delete" => {
            let list = ids::parse_layers(&doc, cmd, &Value::Object(p.clone()))?;
            step(s, "layer.delete", json!({ "ids": list.iter().map(|i| i.0).collect::<Vec<_>>() }))?;
            Ok(json!({}))
        }
        "swatch.new" => {
            let name =
                p.get("name").map(|n| n.as_str().map(str::to_owned).ok_or_else(|| bad(cmd, format!("`name` is {n}: a string")))).transpose()?;
            let global = match p.get("global") {
                None => false,
                Some(Value::Bool(b)) => *b,
                Some(v) => return Err(bad(cmd, format!("`global` is {v}: true or false"))),
            };
            let made_name = match (p.get("color"), p.get("gradient")) {
                (Some(c), None) => {
                    crate::cmd::color_param(c, "color").map_err(|e| bad(cmd, e))?;
                    let mut params = json!({ "color": c, "global": global });
                    if let Some(n) = &name {
                        params["name"] = json!(n);
                    }
                    let made = step(s, "swatch.new", params)?;
                    made.get("name").and_then(Value::as_str).map(str::to_owned).ok_or_else(|| bad(cmd, "no swatch was made"))?
                }
                (None, Some(g)) => {
                    let mut m = Map::new();
                    m.insert("gradient".into(), g.clone());
                    let gradient = paint::parse_paint(&doc, cmd, &m, "", None)?;
                    let base = name.unwrap_or_else(|| "Gradient".to_owned());
                    let unique = (1..)
                        .map(|n| if n == 1 { base.clone() } else { format!("{base} {n}") })
                        .find(|n| !doc.swatches.iter().any(|s| &s.name == n))
                        .unwrap_or(base);
                    let chosen = unique.clone();
                    s.edit("New Swatch", |d, _| {
                        d.swatches.push(kition_vector_color::Swatch {
                            uid: kition_vector_color::Uid::default(),
                            name: chosen,
                            paint: gradient,
                            global: false,
                            spot: false,
                        });
                        Ok(())
                    })?;
                    unique
                }
                _ => return Err(bad(cmd, "give `color` or `gradient`, one of the two")),
            };
            let now = &s.doc()?.doc;
            Ok(json!({ "id": ids::swatch(now, &made_name) }))
        }
        "swatch.edit" => {
            let name = ids::parse_swatch(&doc, cmd, "id", p.get("id").unwrap_or(&Value::Null))?;
            let mut params = json!({ "name": name });
            if let Some(n) = p.get("name") {
                params["newName"] = n.clone();
            }
            if let Some(c) = p.get("color") {
                crate::cmd::color_param(c, "color").map_err(|e| bad(cmd, e))?;
                params["color"] = c.clone();
            }
            step(s, "swatch.edit", params)?;
            Ok(json!({}))
        }
        "swatch.delete" => {
            let names = keyed_list(cmd, p, |v| ids::parse_swatch(&doc, cmd, "ids", v))?;
            step(s, "swatch.delete", json!({ "names": names, "unlink": true }))?;
            Ok(json!({}))
        }
        "graphicStyle.new" => {
            let id = ids::parse_one(&doc, cmd, &Value::Object(p.clone()))?;
            let mut params = json!({ "id": id.0 });
            if let Some(n) = p.get("name") {
                params["name"] = n.clone();
            }
            let made = step(s, "graphicStyle.new", params)?;
            let name = made.get("name").and_then(Value::as_str).unwrap_or_default().to_owned();
            let now = &s.doc()?.doc;
            Ok(json!({ "id": ids::style(now, &name) }))
        }
        "graphicStyle.apply" => {
            let list = ids::parse_shapes(&doc, cmd, &Value::Object(p.clone()))?;
            let name = ids::parse_style(&doc, cmd, "style", p.get("style").unwrap_or(&Value::Null))?;
            step(s, "graphicStyle.apply", json!({ "name": name, "ids": list.iter().map(|i| i.0).collect::<Vec<_>>() }))?;
            Ok(json!({}))
        }
        "graphicStyle.delete" => {
            let names = keyed_list(cmd, p, |v| ids::parse_style(&doc, cmd, "ids", v))?;
            step(s, "graphicStyle.delete", json!({ "names": names }))?;
            Ok(json!({}))
        }
        "symbol.new" => {
            let list = ids::parse_shapes(&doc, cmd, &Value::Object(p.clone()))?;
            let mut params = json!({ "ids": list.iter().map(|i| i.0).collect::<Vec<_>>() });
            if let Some(n) = p.get("name") {
                params["name"] = n.clone();
            }
            let made = step(s, "symbol.new", params)?;
            let name = made.get("name").and_then(Value::as_str).unwrap_or_default().to_owned();
            let instance = made.get("id").and_then(crate::cmd::node_id_of);
            let now = &s.doc()?.doc;
            Ok(json!({ "id": ids::symbol(now, &name), "instance": instance.map(ids::shape) }))
        }
        "symbol.breakLink" => {
            let list = ids::parse_shapes(&doc, cmd, &Value::Object(p.clone()))?;
            if let Some(id) = list.iter().find(|id| !matches!(doc.node(**id).map(|n| &n.kind), Some(NodeKind::SymbolInstance { .. }))) {
                return Err(bad(cmd, format!("`ids` names {}, which is not a symbol instance", ids::shape(*id))));
            }
            let made = on(s, &list, "symbol.breakLink", json!({}))?;
            let now = &s.doc()?.doc;
            Ok(json!({ "ids": answer_ids(now, &ids_in(made.get("ids").unwrap_or(&Value::Null))) }))
        }
        "symbol.delete" => {
            let name = ids::parse_symbol(&doc, cmd, "id", p.get("id").unwrap_or(&Value::Null))?;
            step(s, "symbol.delete", json!({ "name": name, "expandInstances": true }))?;
            Ok(json!({}))
        }
        "object.clippingMask.make" | "object.compoundPath.make" => {
            let list = ids::parse_shapes(&doc, cmd, &Value::Object(p.clone()))?;
            if list.len() < 2 {
                return Err(bad(cmd, "`ids` names one object: this takes two or more"));
            }
            let made = on(s, &list, cmd, json!({}))?;
            let now = &s.doc()?.doc;
            let id = made
                .get("id")
                .and_then(crate::cmd::node_id_of)
                .or_else(|| list.iter().find_map(|i| now.parent_of(*i)).filter(|p| !now.node(*p).is_some_and(|n| n.is_layer())));
            Ok(json!({ "id": id.map(ids::shape) }))
        }
        "object.clippingMask.release" => {
            let list = ids::parse_shapes(&doc, cmd, &Value::Object(p.clone()))?;
            if let Some(id) = list.iter().find(|id| !matches!(doc.node(**id).map(|n| &n.kind), Some(NodeKind::Group { clip: true, .. }))) {
                return Err(bad(cmd, format!("`ids` names {}, which is not a clip group", ids::shape(*id))));
            }
            on(s, &list, cmd, json!({}))?;
            Ok(json!({}))
        }
        "object.compoundPath.release" => {
            let list = ids::parse_shapes(&doc, cmd, &Value::Object(p.clone()))?;
            let mut members = Vec::new();
            for id in &list {
                match doc.node(*id).map(|n| &n.kind) {
                    Some(NodeKind::Compound { children, .. }) => members.extend(children.iter().map(|c| c.id)),
                    _ => return Err(bad(cmd, format!("`ids` names {}, which is not a compound path", ids::shape(*id)))),
                }
            }
            on(s, &list, cmd, json!({}))?;
            let now = &s.doc()?.doc;
            members.retain(|m| now.node(*m).is_some());
            Ok(json!({ "ids": answer_ids(now, &members) }))
        }
        other => Err(bad(other, "is not a command an agent runs")),
    }
}

fn paint_word<'a>(cmd: &str, p: &'a Map<String, Value>, key: &str, words: &[&str]) -> Result<&'a str> {
    match p.get(key) {
        Some(v) => v.as_str().filter(|w| words.contains(w)).ok_or_else(|| bad(cmd, format!("`{key}` is {v}: one of {}", words.join(", ")))),
        None => Err(bad(cmd, format!("`{key}` is missing: one of {}", words.join(", ")))),
    }
}

/// The names of the resources `ids` lists, each by its typed id.
fn keyed_list(cmd: &str, p: &Map<String, Value>, parse: impl Fn(&Value) -> Result<String>) -> Result<Vec<String>> {
    match p.get("ids") {
        Some(Value::Array(list)) if !list.is_empty() => list.iter().map(parse).collect(),
        Some(v) => Err(bad(cmd, format!("`ids` is {v}: a list of one or more ids, as vector_inspect reads them"))),
        None => Err(bad(cmd, "`ids` is missing: a list of one or more ids, as vector_inspect reads them")),
    }
}
