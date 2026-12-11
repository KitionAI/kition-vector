//! What `vector_inspect` gives an agent: the drawing in the names the agent's commands take
//! (check 1 of the agent-interface standard). Ids are typed ([`super::ids`]), a box is a `frame`
//! (px), a point `[x, y]`, a path its SVG `d`, paints are `fills` and `strokes` ([`super::paint`]),
//! text ranges count Unicode scalar values. No editor state (selection, tool, current layer).

use kition_vector_doc::{CharStyle, Document, LiveShape, Node, NodeKind, ParaStyle, TextKind};
use serde_json::{Map, Value, json};

use super::{ids, paint};
use crate::DocState;

/// A length read to a millionth of a px (no float noise such as 127.29600000000005).
fn fine(v: f64) -> Value {
    let r = (v * 1e6).round() / 1e6;
    json!(if r == 0.0 { 0.0 } else { r })
}

/// Every number of `v` (a frame, a point) to a millionth.
fn fine_all(v: Value) -> Value {
    match v {
        Value::Number(n) => n.as_f64().map_or(Value::Number(n), fine),
        Value::Array(a) => Value::Array(a.into_iter().map(fine_all).collect()),
        Value::Object(o) => Value::Object(o.into_iter().map(|(k, v)| (k, fine_all(v))).collect()),
        other => other,
    }
}

/// The drawing as an agent reads it.
pub fn read(st: &DocState) -> Value {
    let doc = &st.doc;
    let artboards: Vec<Value> = doc
        .artboards
        .iter()
        .map(|a| json!({ "id": ids::artboard(a.id), "name": a.name, "frame": fine_all(json!({ "x": a.rect.x0, "y": a.rect.y0, "width": a.rect.width(), "height": a.rect.height() })) }))
        .collect();
    let layers: Vec<Value> = doc.layers.iter().rev().map(|l| node(doc, l)).collect();
    let swatches: Vec<Value> = doc
        .swatches
        .iter()
        .filter(|s| !s.uid.0.is_empty())
        .map(|s| {
            let mut m = Map::new();
            m.insert("id".into(), json!(ids::keyed("swatch:", &s.uid.0)));
            m.insert("name".into(), json!(s.name));
            m.extend(paint::paint_members(&Document::new(1.0, 1.0), &s.paint));
            if s.global {
                m.insert("global".into(), json!(true));
            }
            if s.spot {
                m.insert("spot".into(), json!(true));
            }
            Value::Object(m)
        })
        .collect();
    let named = |prefix: &str, entries: Vec<(&str, &str)>| -> Vec<Value> {
        entries.into_iter().filter(|(key, _)| !key.is_empty()).map(|(key, name)| json!({ "id": ids::keyed(prefix, key), "name": name })).collect()
    };
    let mut v = json!({
        "units": "px",
        "artboards": artboards,
        "layers": layers,
        "canUndo": !st.history.undo.is_empty(),
        "canRedo": !st.history.redo.is_empty(),
    });
    if !swatches.is_empty() {
        v["swatches"] = json!(swatches);
    }
    let styles = named("style:", doc.graphic_styles.iter().map(|s| (s.uid.0.as_str(), s.name.as_str())).collect());
    if !styles.is_empty() {
        v["styles"] = json!(styles);
    }
    let symbols = named("symbol:", doc.symbols.iter().map(|s| (s.uid.0.as_str(), s.name.as_str())).collect());
    if !symbols.is_empty() {
        v["symbols"] = json!(symbols);
    }
    let patterns = named("pattern:", doc.patterns.iter().map(|s| (s.uid.0.as_str(), s.name.as_str())).collect());
    if !patterns.is_empty() {
        v["patterns"] = json!(patterns);
    }
    v
}

/// A live shape's word.
pub fn shape_word(l: &LiveShape) -> Option<&'static str> {
    serde_json::to_value(l)
        .ok()
        .and_then(|v| {
            v.get("kind").and_then(Value::as_str).map(|k| match k {
                "rectangle" => "rectangle",
                "ellipse" => "ellipse",
                "polygon" => "polygon",
                "star" => "star",
                "line" => "line",
                _ => "",
            })
        })
        .filter(|w| !w.is_empty())
}

/// Four corner radii as one number when they are the same, else by name (D11).
pub fn corners_json(radii: [f64; 4]) -> Value {
    let [tl, tr, br, bl] = radii;
    if tl == tr && tr == br && br == bl { json!(tl) } else { json!({ "topLeft": tl, "topRight": tr, "bottomRight": br, "bottomLeft": bl }) }
}

/// A character style as `text.style` takes it.
pub fn style_json(doc: &Document, s: &CharStyle) -> Value {
    let mut m = Map::new();
    m.insert("fontFamily".into(), json!(s.font_family));
    if !s.font_style.is_empty() {
        m.insert("fontStyle".into(), json!(s.font_style));
    }
    m.insert("fontSize".into(), json!(s.size));
    if let Some(l) = s.leading {
        m.insert("leading".into(), json!(l));
    }
    if s.tracking != 0.0 {
        m.insert("tracking".into(), json!(s.tracking));
    }
    m.insert("fill".into(), Value::Object(paint::paint_members(doc, &s.fill)));
    if !s.stroke.is_none() {
        m.insert("stroke".into(), Value::Object(paint::paint_members(doc, &s.stroke)));
        m.insert("strokeWidth".into(), json!(s.stroke_width));
    }
    if s.underline {
        m.insert("underline".into(), json!(true));
    }
    if s.strikethrough {
        m.insert("strikethrough".into(), json!(true));
    }
    Value::Object(m)
}

/// A paragraph's style as `text.paragraph` takes it: its alignment, and its indents that are not 0.
pub fn paragraph_json(p: &ParaStyle) -> Value {
    let (align, last) = p.justify.split();
    let mut m = Map::new();
    m.insert("align".into(), json!(align.id()));
    if let Some(last) = last {
        m.insert("alignLast".into(), json!(last.id()));
    }
    for (key, v) in [("indentLeft", p.left_indent), ("indentRight", p.right_indent), ("indentFirstLine", p.first_line_indent)] {
        if v != 0.0 {
            m.insert(key.into(), fine(v));
        }
    }
    Value::Object(m)
}

/// One object as an agent reads it, with what it holds (top of the stack first).
pub fn node(doc: &Document, n: &Node) -> Value {
    let mut v = Map::new();
    v.insert("id".into(), json!(ids::node(doc, n.id)));
    let kind = n.kind_word();
    v.insert("kind".into(), json!(kind));
    if let Some(name) = &n.name {
        v.insert("name".into(), json!(name));
    }
    if !n.visible {
        v.insert("hidden".into(), json!(true));
    }
    if n.locked {
        v.insert("locked".into(), json!(true));
    }
    if let NodeKind::Layer { color, template, children, .. } = &n.kind {
        v.insert("color".into(), json!(kition_vector_color::KdmColor::from(*color)));
        if *template {
            v.insert("template".into(), json!(true));
        }
        v.insert("children".into(), json!(children.iter().rev().map(|c| node(doc, c)).collect::<Vec<_>>()));
        return Value::Object(v);
    }
    v.insert("frame".into(), fine_all(crate::inspect::frame_json(n.oriented_box())));
    if n.opacity < 1.0 {
        v.insert("opacity".into(), json!(kition_vector_color::short_f32::short(n.opacity)));
    }
    if n.blend != kition_vector_color::BlendMode::Normal {
        v.insert("blend".into(), json!(n.blend.word()));
    }
    let (fills, strokes) = paint::read(doc, &n.appearance);
    if !fills.is_empty() {
        v.insert("fills".into(), json!(fills));
    }
    if !strokes.is_empty() {
        v.insert("strokes".into(), json!(strokes));
    }
    if let Some(style) = n
        .graphic_style
        .and_then(|g| doc.graphic_styles.iter().find(|s| s.id == g))
        .filter(|s| !s.uid.0.is_empty())
        .map(|s| ids::keyed("style:", &s.uid.0))
    {
        v.insert("style".into(), json!(style));
    }
    match &n.kind {
        NodeKind::Path { path, live, .. } => {
            v.insert("d".into(), json!(path.to_bezpath().to_svg()));
            if let Some(word) = live.as_ref().and_then(shape_word) {
                v.insert("shape".into(), json!(word));
            }
            if let Some(LiveShape::Rectangle { radii, .. }) = live
                && radii.iter().any(|r| *r != 0.0)
            {
                v.insert("corners".into(), corners_json(*radii));
            }
        }
        NodeKind::Group { children, clip } => {
            if *clip {
                v.insert("clip".into(), json!(true));
            }
            v.insert("children".into(), json!(children.iter().rev().map(|c| node(doc, c)).collect::<Vec<_>>()));
        }
        NodeKind::Compound { children, .. } => {
            v.insert("children".into(), json!(children.iter().rev().map(|c| node(doc, c)).collect::<Vec<_>>()));
        }
        NodeKind::SymbolInstance { symbol, .. } => {
            v.insert("symbol".into(), json!(ids::symbol(doc, symbol).unwrap_or_else(|| symbol.clone())));
        }
        NodeKind::Text(t) => {
            v.insert("text".into(), json!(t.plain_text()));
            if matches!(t.kind, TextKind::Point) {
                let o = t.xf.translation();
                v.insert("at".into(), json!([fine(o.x), fine(o.y)]));
            }
            let mut start = 0usize;
            let runs: Vec<Value> = t
                .runs
                .iter()
                .map(|r| {
                    let end = start + r.text.chars().count();
                    let run = json!({ "range": { "start": start, "end": end }, "style": style_json(doc, &r.style) });
                    start = end;
                    run
                })
                .collect();
            v.insert("runs".into(), json!(runs));
            // Each paragraph (the text between line breaks) with its style, as `text.paragraph` takes it.
            let mut start = 0usize;
            let paragraphs: Vec<Value> = t
                .plain_text()
                .split('\n')
                .enumerate()
                .map(|(i, part)| {
                    let end = start + part.chars().count();
                    let paragraph = json!({ "range": { "start": start, "end": end }, "style": paragraph_json(t.para_at(i)) });
                    start = end + 1;
                    paragraph
                })
                .collect();
            v.insert("paragraphs".into(), json!(paragraphs));
        }
        _ => {}
    }
    Value::Object(v)
}
