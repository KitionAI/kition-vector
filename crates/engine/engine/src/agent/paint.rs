//! An object's paints as an agent reads and writes them (decisions D8, D9, D13): `fills` and
//! `strokes`, two lists, bottom first, every item of the appearance read (not only the top one).
//! A paint is told by the one member that names its shape, as the SDK's `office.Fill`:
//! `{color}`, `{gradient}`, `{swatch, tint?}`, `{pattern}` or `{none: true}`; a fill item adds
//! `opacity`, `blend` and `hidden`, a stroke item the pen (`width`, `align`, `cap`, `join`,
//! `miterLimit`, `dash`, `dashOffset`, `start`, `end`). What a list read gives, written back,
//! changes nothing.

use kition_vector_color::{BlendMode, GradientGeom, GradientKind, GradientPaint, GradientStop, Paint, PaintGradient};
use kition_vector_doc::{Appearance, AppearanceItem, Arrowhead, Dash, Document, FillLayer, LineCap, LineJoin, StrokeAlign, StrokeLayer};
use kition_vector_geom::Point;
use serde_json::{Map, Value, json};

use super::ids;
use crate::Result;
use crate::cmd::{bad, color_param};

/// The one-line form of a paint, said where a paint is refused.
pub const PAINT_FORM: &str =
    "one of {color: kdm.Color}, {gradient: {kind?, stops, …}}, {swatch: \"swatch:…\", tint?}, {pattern: \"pattern:…\"}, {none: true}";

/// A ratio kept in single precision as the decimal it was written as.
fn ratio(r: f32) -> Value {
    json!(kition_vector_color::short_f32::short(r))
}

fn cap_word(c: LineCap) -> &'static str {
    match c {
        LineCap::Butt => "flat",
        LineCap::Round => "round",
        LineCap::Square => "square",
    }
}

fn join_word(j: LineJoin) -> &'static str {
    match j {
        LineJoin::Miter => "miter",
        LineJoin::Round => "round",
        LineJoin::Bevel => "bevel",
    }
}

fn align_word(a: StrokeAlign) -> &'static str {
    match a {
        StrokeAlign::Center => "center",
        StrokeAlign::Inside => "inside",
        StrokeAlign::Outside => "outside",
    }
}

/// An arrowhead's word: the stored one, except the filled circle, which is `dot` in every canvas kit.
pub fn arrow_word(a: Arrowhead) -> String {
    match a {
        Arrowhead::Circle => "dot".to_owned(),
        other => serde_json::to_value(other).ok().and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_default(),
    }
}

/// Every arrowhead word, in the order they are listed.
pub fn arrow_words() -> Vec<String> {
    let all: Vec<Arrowhead> = serde_json::from_value(json!([
        "triangle",
        "triangleOpen",
        "circle",
        "circleOpen",
        "square",
        "squareOpen",
        "bar",
        "diamond",
        "arrow",
        "arrowOpen",
        "barbed",
        "halfArrowLeft",
        "halfArrowRight",
        "concave",
        "doubleBar",
        "feather",
        "dotOnBar",
        "chevron",
        "doubleArrow",
        "target",
        "star",
        "cross",
        "plus",
        "hexagon",
        "hexagonOpen",
        "tag",
        "tagOpen",
        "halfCircle",
        "drop",
        "slash",
        "doubleSlash",
        "diamondOpen",
        "triangleReverse",
        "swallowtail",
        "bracket",
        "fork",
        "leaf",
        "kite",
        "triangleBar",
        "oval"
    ]))
    .unwrap_or_default();
    all.into_iter().map(arrow_word).collect()
}

fn parse_arrow(cmd: &str, member: &str, v: &Value) -> Result<Option<Arrowhead>> {
    let word = v.as_str().unwrap_or_default();
    if word == "none" {
        return Ok(None);
    }
    let stored = match word {
        "dot" => "circle",
        "circle" => "",
        other => other,
    };
    serde_json::from_value::<Arrowhead>(json!(stored))
        .map(Some)
        .map_err(|_| bad(cmd, format!("`{member}` is {v}: an arrowhead is one of none, {}", arrow_words().join(", "))))
}

fn point(p: Point) -> Value {
    json!([p.x, p.y])
}

/// `[x, y]`, two finite numbers: the one form of a point (D12).
pub fn parse_point(cmd: &str, member: &str, v: &Value) -> Result<Point> {
    match v.as_array().map(Vec::as_slice) {
        Some([x, y]) => match (x.as_f64(), y.as_f64()) {
            (Some(x), Some(y)) if x.is_finite() && y.is_finite() && x.abs() <= crate::MAX_COORD && y.abs() <= crate::MAX_COORD => {
                Ok(Point::new(x, y))
            }
            _ => Err(bad(cmd, format!("`{member}` is {v}: a point is [x, y], two finite numbers in px, as [120, 80]"))),
        },
        _ => Err(bad(cmd, format!("`{member}` is {v}: a point is [x, y], two finite numbers in px, as [120, 80]"))),
    }
}

/// A number member in `lo..=hi`, or absent.
pub fn number(cmd: &str, obj: &Map<String, Value>, member: &str, path: &str, lo: f64, hi: f64) -> Result<Option<f64>> {
    match obj.get(member) {
        None => Ok(None),
        Some(v) => match v.as_f64() {
            Some(n) if n.is_finite() && n >= lo && n <= hi => Ok(Some(n)),
            _ => Err(bad(cmd, format!("`{path}` is {v}: a number from {lo} to {hi}"))),
        },
    }
}

fn boolean(cmd: &str, obj: &Map<String, Value>, member: &str, path: &str) -> Result<Option<bool>> {
    match obj.get(member) {
        None => Ok(None),
        Some(Value::Bool(b)) => Ok(Some(*b)),
        Some(v) => Err(bad(cmd, format!("`{path}` is {v}: true or false"))),
    }
}

fn word<'a>(cmd: &str, obj: &'a Map<String, Value>, member: &str, path: &str, words: &[&str]) -> Result<Option<&'a str>> {
    match obj.get(member) {
        None => Ok(None),
        Some(v) => match v.as_str().filter(|w| words.contains(w)) {
            Some(w) => Ok(Some(w)),
            None => Err(bad(cmd, format!("`{path}` is {v}: one of {}", words.join(", ")))),
        },
    }
}

pub fn blend_words() -> Vec<&'static str> {
    BlendMode::ALL.iter().map(|b| b.word()).collect()
}

pub fn parse_blend(cmd: &str, obj: &Map<String, Value>, path: &str) -> Result<Option<BlendMode>> {
    match obj.get("blend") {
        None => Ok(None),
        Some(v) => v
            .as_str()
            .and_then(BlendMode::parse)
            .map(Some)
            .ok_or_else(|| bad(cmd, format!("`{path}` is {v}: a blend mode is one of {}", blend_words().join(", ")))),
    }
}

/// Members of `obj` outside `allowed` are refused, naming the first and the form.
fn only(cmd: &str, obj: &Map<String, Value>, path: &str, allowed: &[&str], form: &str) -> Result<()> {
    match obj.keys().find(|k| !allowed.contains(&k.as_str())) {
        Some(k) => Err(bad(cmd, format!("`{path}.{k}` is not a member: {form}"))),
        None => Ok(()),
    }
}

// ---------- read ----------

/// A gradient as an agent writes it.
pub fn gradient_json(g: &GradientPaint) -> Value {
    let kind = match g.gradient.kind {
        GradientKind::Linear => "linear",
        GradientKind::Radial => "radial",
        GradientKind::Freeform => "freeform",
    };
    let stops: Vec<Value> = g
        .gradient
        .stops
        .iter()
        .map(|s| {
            let mut v = json!({ "position": ratio(s.offset), "color": s.color });
            if s.opacity != 1.0 {
                v["opacity"] = ratio(s.opacity);
            }
            if s.midpoint != 0.5 {
                v["midpoint"] = ratio(s.midpoint);
            }
            v
        })
        .collect();
    let mut v = json!({ "kind": kind, "stops": stops });
    match &g.geom {
        Some(geom) => {
            v["from"] = point(geom.start);
            v["to"] = point(geom.end);
            if geom.aspect != 1.0 {
                v["aspect"] = json!(geom.aspect);
            }
            if let Some(f) = geom.focal {
                v["focal"] = point(f);
            }
        }
        None => {
            let angle = -g.angle;
            if angle != 0.0 {
                v["angle"] = json!(angle);
            }
        }
    }
    v
}

/// The member naming a paint's shape.
pub fn paint_members(doc: &Document, p: &Paint) -> Map<String, Value> {
    let mut m = Map::new();
    match p {
        Paint::None => {
            m.insert("none".into(), json!(true));
        }
        Paint::Solid { color, swatch, tint } => match swatch.as_deref().and_then(|name| ids::swatch(doc, name)) {
            Some(id) => {
                m.insert("swatch".into(), json!(id));
                if *tint != 1.0 {
                    m.insert("tint".into(), ratio(*tint));
                }
            }
            None => {
                m.insert("color".into(), json!(color));
            }
        },
        Paint::Gradient(g) => {
            m.insert("gradient".into(), gradient_json(g));
        }
        Paint::Pattern { pattern, .. } => {
            m.insert("pattern".into(), json!(ids::pattern(doc, pattern).unwrap_or_else(|| pattern.clone())));
        }
    }
    m
}

fn fill_json(doc: &Document, f: &FillLayer) -> Value {
    let mut m = paint_members(doc, &f.paint);
    if f.opacity != 1.0 {
        m.insert("opacity".into(), ratio(f.opacity));
    }
    if f.blend != BlendMode::Normal {
        m.insert("blend".into(), json!(f.blend.word()));
    }
    if !f.visible {
        m.insert("hidden".into(), json!(true));
    }
    Value::Object(m)
}

fn stroke_json(doc: &Document, s: &StrokeLayer) -> Value {
    let mut m = paint_members(doc, &s.paint);
    m.insert("width".into(), json!(s.width));
    if s.align != StrokeAlign::Center {
        m.insert("align".into(), json!(align_word(s.align)));
    }
    if s.cap != LineCap::Butt {
        m.insert("cap".into(), json!(cap_word(s.cap)));
    }
    if s.join != LineJoin::Miter {
        m.insert("join".into(), json!(join_word(s.join)));
    }
    if s.miter_limit != 10.0 {
        m.insert("miterLimit".into(), json!(s.miter_limit));
    }
    if let Some(d) = &s.dash {
        m.insert("dash".into(), json!(d.pattern));
        if d.offset != 0.0 {
            m.insert("dashOffset".into(), json!(d.offset));
        }
    }
    if let Some(a) = s.start_arrow {
        m.insert("start".into(), json!(arrow_word(a)));
    }
    if let Some(a) = s.end_arrow {
        m.insert("end".into(), json!(arrow_word(a)));
    }
    if s.opacity != 1.0 {
        m.insert("opacity".into(), ratio(s.opacity));
    }
    if s.blend != BlendMode::Normal {
        m.insert("blend".into(), json!(s.blend.word()));
    }
    if !s.visible {
        m.insert("hidden".into(), json!(true));
    }
    Value::Object(m)
}

/// `fills` and `strokes` of an appearance, bottom first.
pub fn read(doc: &Document, a: &Appearance) -> (Vec<Value>, Vec<Value>) {
    let mut fills = Vec::new();
    let mut strokes = Vec::new();
    for item in &a.items {
        match item {
            AppearanceItem::Fill(f) => fills.push(fill_json(doc, f)),
            AppearanceItem::Stroke(s) => strokes.push(stroke_json(doc, s)),
        }
    }
    (fills, strokes)
}

// ---------- write ----------

/// The paint `obj` names by its one shape member; `keep` is the paint the item had, whose pattern
/// placement stays when the same pattern is written again.
pub fn parse_paint(doc: &Document, cmd: &str, obj: &Map<String, Value>, path: &str, keep: Option<&Paint>) -> Result<Paint> {
    let shapes: Vec<&str> = ["color", "gradient", "swatch", "pattern", "none"].into_iter().filter(|k| obj.contains_key(*k)).collect();
    let shape = match shapes.as_slice() {
        [one] => *one,
        [] => return Err(bad(cmd, format!("`{path}` names no paint: write {PAINT_FORM}"))),
        _ => return Err(bad(cmd, format!("`{path}` gives {}: a paint is {PAINT_FORM}, exactly one", shapes.join(" and ")))),
    };
    if shape != "swatch" && obj.contains_key("tint") {
        return Err(bad(cmd, format!("`{path}.tint` goes only with `swatch`")));
    }
    Ok(match shape {
        "none" => match obj.get("none") {
            Some(Value::Bool(true)) => Paint::None,
            Some(v) => return Err(bad(cmd, format!("`{path}.none` is {v}: write {{none: true}}, or leave the item out"))),
            None => Paint::None,
        },
        "color" => {
            let v = obj.get("color").unwrap_or(&Value::Null);
            Paint::Solid { color: color_param(v, &format!("{path}.color")).map_err(|e| bad(cmd, e))?, swatch: None, tint: 1.0 }
        }
        "swatch" => {
            let v = obj.get("swatch").unwrap_or(&Value::Null);
            let name = ids::parse_swatch(doc, cmd, &format!("{path}.swatch"), v)?;
            let tint = number(cmd, obj, "tint", &format!("{path}.tint"), 0.0, 1.0)?.unwrap_or(1.0) as f32;
            let sw = doc.swatches.iter().find(|s| s.name == name).ok_or_else(|| bad(cmd, format!("no swatch {v}")))?;
            match &sw.paint {
                Paint::Solid { color, .. } => {
                    let color = if tint < 1.0 { color.tinted(tint) } else { *color };
                    Paint::Solid { color, swatch: Some(name), tint }
                }
                other => {
                    if obj.contains_key("tint") {
                        return Err(bad(cmd, format!("`{path}.tint` goes only with a colour swatch")));
                    }
                    other.clone()
                }
            }
        }
        "pattern" => {
            let v = obj.get("pattern").unwrap_or(&Value::Null);
            let name = ids::parse_pattern(doc, cmd, &format!("{path}.pattern"), v)?;
            let xf = match keep {
                Some(Paint::Pattern { pattern, xf }) if *pattern == name => *xf,
                _ => kurbo::Affine::IDENTITY,
            };
            Paint::Pattern { pattern: name, xf }
        }
        _ => Paint::Gradient(Box::new(parse_gradient(cmd, obj.get("gradient").unwrap_or(&Value::Null), &format!("{path}.gradient"))?)),
    })
}

pub const GRADIENT_FORM: &str = "{kind?: linear|radial, stops: [{position: 0..1, color: kdm.Color, opacity?: 0..1, midpoint?: 0.13..0.87}] (two or more), angle?: deg | from: [x, y], to: [x, y] (px), aspect?: ratio, focal?: [x, y]}";

fn parse_gradient(cmd: &str, v: &Value, path: &str) -> Result<GradientPaint> {
    let Some(obj) = v.as_object() else { return Err(bad(cmd, format!("`{path}` is {v}: a gradient is {GRADIENT_FORM}"))) };
    only(cmd, obj, path, &["kind", "stops", "angle", "from", "to", "aspect", "focal"], &format!("a gradient is {GRADIENT_FORM}"))?;
    let kind = match obj.get("kind").map(|k| k.as_str().unwrap_or_default()) {
        None | Some("linear") => GradientKind::Linear,
        Some("radial") => GradientKind::Radial,
        Some("freeform") => {
            return Err(bad(
                cmd,
                format!("`{path}.kind` is \"freeform\": a freeform gradient is drawn in the person's editor; write a linear or radial one"),
            ));
        }
        Some(_) => return Err(bad(cmd, format!("`{path}.kind` is {}: linear or radial", obj.get("kind").unwrap_or(&Value::Null)))),
    };
    let stops = match obj.get("stops").and_then(Value::as_array) {
        Some(stops) if stops.len() >= 2 => stops,
        _ => return Err(bad(cmd, format!("`{path}.stops` takes two or more stops, each {{position: 0..1, color: kdm.Color}}"))),
    };
    let mut parsed = Vec::with_capacity(stops.len());
    for (i, s) in stops.iter().enumerate() {
        let sp = format!("{path}.stops[{i}]");
        let Some(so) = s.as_object() else { return Err(bad(cmd, format!("`{sp}` is {s}: a stop is {{position: 0..1, color: kdm.Color}}"))) };
        only(
            cmd,
            so,
            &sp,
            &["position", "color", "opacity", "midpoint"],
            "a stop is {position: 0..1, color: kdm.Color, opacity?: 0..1, midpoint?: 0.13..0.87}",
        )?;
        let position =
            number(cmd, so, "position", &format!("{sp}.position"), 0.0, 1.0)?.ok_or_else(|| bad(cmd, format!("`{sp}.position` is missing: 0..1")))?;
        let color = color_param(so.get("color").unwrap_or(&Value::Null), &format!("{sp}.color")).map_err(|e| bad(cmd, e))?;
        let mut stop = GradientStop::new(position as f32, color);
        if let Some(o) = number(cmd, so, "opacity", &format!("{sp}.opacity"), 0.0, 1.0)? {
            stop.opacity = o as f32;
        }
        if let Some(m) = number(cmd, so, "midpoint", &format!("{sp}.midpoint"), 0.13, 0.87)? {
            stop.midpoint = m as f32;
        }
        parsed.push(stop);
    }
    let from = obj.get("from").map(|v| parse_point(cmd, &format!("{path}.from"), v)).transpose()?;
    let to = obj.get("to").map(|v| parse_point(cmd, &format!("{path}.to"), v)).transpose()?;
    let geom = match (from, to) {
        (Some(start), Some(end)) => {
            if obj.contains_key("angle") {
                return Err(bad(
                    cmd,
                    format!(
                        "`{path}` gives `angle` and `from`/`to`: a gradient runs at an `angle` (fitted to the object) or `from` one point `to` another, not both"
                    ),
                ));
            }
            let aspect = number(cmd, obj, "aspect", &format!("{path}.aspect"), 0.01, 100.0)?.unwrap_or(1.0);
            let focal = obj.get("focal").map(|v| parse_point(cmd, &format!("{path}.focal"), v)).transpose()?;
            Some(GradientGeom { start, end, aspect, focal })
        }
        (None, None) => {
            if obj.contains_key("aspect") || obj.contains_key("focal") {
                return Err(bad(cmd, format!("`{path}`: `aspect` and `focal` go with `from` and `to`")));
            }
            None
        }
        _ => return Err(bad(cmd, format!("`{path}` gives only one of `from` and `to`: give both, or `angle`"))),
    };
    let angle = number(cmd, obj, "angle", &format!("{path}.angle"), -3600.0, 3600.0)?.unwrap_or(0.0);
    Ok(GradientPaint { gradient: PaintGradient { kind, stops: parsed }, geom, angle: -angle, swatch: None, freeform: None })
}

pub const FILL_FORM: &str = "a fill item is a paint, one of {color: kdm.Color}, {gradient}, {swatch: \"swatch:…\", tint?}, {pattern: \"pattern:…\"}, {none: true}, with opacity?: 0..1, blend?, hidden?";
pub const STROKE_FORM: &str = "a stroke item is a paint, one of {color: kdm.Color}, {gradient}, {swatch: \"swatch:…\", tint?}, {pattern: \"pattern:…\"}, {none: true}, with width (px), align?: center|inside|outside, cap?: flat|round|square, join?: miter|round|bevel, miterLimit?, dash?: [px, …], dashOffset?, start?, end? (arrowheads), opacity?, blend?, hidden?";

fn list<'a>(cmd: &str, v: &'a Value, member: &str, form: &str) -> Result<&'a Vec<Value>> {
    v.as_array().ok_or_else(|| bad(cmd, format!("`{member}` is {v}: a list, bottom first; {form}")))
}

/// The fill items `v` lists, each built over the item at its place in `old` (what an agent does
/// not write, an item's own effects, stays).
pub fn parse_fills(doc: &Document, cmd: &str, v: &Value, old: &[FillLayer]) -> Result<Vec<FillLayer>> {
    let items = list(cmd, v, "fills", FILL_FORM)?;
    let mut out = Vec::with_capacity(items.len());
    for (i, item) in items.iter().enumerate() {
        let path = format!("fills[{i}]");
        let Some(obj) = item.as_object() else { return Err(bad(cmd, format!("`{path}` is {item}: {FILL_FORM}"))) };
        only(cmd, obj, &path, &["color", "gradient", "swatch", "tint", "pattern", "none", "opacity", "blend", "hidden"], FILL_FORM)?;
        let before = old.get(i);
        let paint = parse_paint(doc, cmd, obj, &path, before.map(|f| &f.paint))?;
        let mut f = before.cloned().unwrap_or_else(|| FillLayer::new(Paint::None));
        f.paint = paint;
        f.opacity = number(cmd, obj, "opacity", &format!("{path}.opacity"), 0.0, 1.0)?.unwrap_or(1.0) as f32;
        f.blend = parse_blend(cmd, obj, &format!("{path}.blend"))?.unwrap_or(BlendMode::Normal);
        f.visible = !boolean(cmd, obj, "hidden", &format!("{path}.hidden"))?.unwrap_or(false);
        out.push(f);
    }
    Ok(out)
}

/// The stroke items `v` lists, each built over the item at its place in `old` (its width
/// profile, brush and effects stay).
pub fn parse_strokes(doc: &Document, cmd: &str, v: &Value, old: &[StrokeLayer]) -> Result<Vec<StrokeLayer>> {
    let items = list(cmd, v, "strokes", STROKE_FORM)?;
    let mut out = Vec::with_capacity(items.len());
    for (i, item) in items.iter().enumerate() {
        let path = format!("strokes[{i}]");
        let Some(obj) = item.as_object() else { return Err(bad(cmd, format!("`{path}` is {item}: {STROKE_FORM}"))) };
        only(
            cmd,
            obj,
            &path,
            &[
                "color",
                "gradient",
                "swatch",
                "tint",
                "pattern",
                "none",
                "width",
                "align",
                "cap",
                "join",
                "miterLimit",
                "dash",
                "dashOffset",
                "start",
                "end",
                "opacity",
                "blend",
                "hidden",
            ],
            STROKE_FORM,
        )?;
        let before = old.get(i);
        let paint = parse_paint(doc, cmd, obj, &path, before.map(|s| &s.paint))?;
        let mut s = before.cloned().unwrap_or_else(|| StrokeLayer::new(Paint::None, 1.0));
        s.paint = paint;
        s.width = number(cmd, obj, "width", &format!("{path}.width"), 0.0, 10_000.0)?.unwrap_or(1.0);
        s.align = match word(cmd, obj, "align", &format!("{path}.align"), &["center", "inside", "outside"])? {
            Some("inside") => StrokeAlign::Inside,
            Some("outside") => StrokeAlign::Outside,
            _ => StrokeAlign::Center,
        };
        s.cap = match word(cmd, obj, "cap", &format!("{path}.cap"), &["flat", "round", "square"])? {
            Some("round") => LineCap::Round,
            Some("square") => LineCap::Square,
            _ => LineCap::Butt,
        };
        s.join = match word(cmd, obj, "join", &format!("{path}.join"), &["miter", "round", "bevel"])? {
            Some("round") => LineJoin::Round,
            Some("bevel") => LineJoin::Bevel,
            _ => LineJoin::Miter,
        };
        s.miter_limit = number(cmd, obj, "miterLimit", &format!("{path}.miterLimit"), 1.0, 500.0)?.unwrap_or(10.0);
        let offset = number(cmd, obj, "dashOffset", &format!("{path}.dashOffset"), -10_000.0, 10_000.0)?;
        s.dash = match obj.get("dash") {
            None => {
                if offset.is_some() {
                    return Err(bad(cmd, format!("`{path}.dashOffset` goes with `dash`")));
                }
                None
            }
            Some(d) => {
                let pattern: Option<Vec<f64>> =
                    d.as_array().and_then(|a| a.iter().map(|n| n.as_f64().filter(|n| n.is_finite() && *n >= 0.0)).collect());
                match pattern {
                    Some(pattern) if !pattern.is_empty() && pattern.iter().any(|n| *n > 0.0) => {
                        let align_corners = before.and_then(|b| b.dash.as_ref()).is_some_and(|d| d.align_corners);
                        Some(Dash { pattern, offset: offset.unwrap_or(0.0), align_corners })
                    }
                    _ => return Err(bad(cmd, format!("`{path}.dash` is {d}: dashes and gaps in px, as [6, 3]; leave it out for a solid line"))),
                }
            }
        };
        s.start_arrow = match obj.get("start") {
            Some(v) => parse_arrow(cmd, &format!("{path}.start"), v)?,
            None => None,
        };
        s.end_arrow = match obj.get("end") {
            Some(v) => parse_arrow(cmd, &format!("{path}.end"), v)?,
            None => None,
        };
        s.opacity = number(cmd, obj, "opacity", &format!("{path}.opacity"), 0.0, 1.0)?.unwrap_or(1.0) as f32;
        s.blend = parse_blend(cmd, obj, &format!("{path}.blend"))?.unwrap_or(BlendMode::Normal);
        s.visible = !boolean(cmd, obj, "hidden", &format!("{path}.hidden"))?.unwrap_or(false);
        out.push(s);
    }
    Ok(out)
}

/// The fill items of `a`, bottom first.
pub fn fills_of(a: &Appearance) -> Vec<FillLayer> {
    a.items.iter().filter_map(|i| if let AppearanceItem::Fill(f) = i { Some(f.clone()) } else { None }).collect()
}

pub fn strokes_of(a: &Appearance) -> Vec<StrokeLayer> {
    a.items.iter().filter_map(|i| if let AppearanceItem::Stroke(s) = i { Some(s.clone()) } else { None }).collect()
}

/// `a` with its fill items replaced by `new`, in place: the n-th new item takes the n-th fill's
/// place, more go just above the last fill (at the bottom when there was none), fewer leave the
/// rest out. The strokes keep their places.
pub fn set_items(a: &mut Appearance, fills: bool, new: Vec<AppearanceItem>) {
    let places: Vec<usize> = a.items.iter().enumerate().filter(|(_, i)| i.is_fill() == fills).map(|(n, _)| n).collect();
    let mut new = new.into_iter();
    for &place in &places {
        if let Some(item) = new.next()
            && let Some(slot) = a.items.get_mut(place)
        {
            *slot = item;
        }
    }
    let rest: Vec<AppearanceItem> = new.collect();
    if !rest.is_empty() {
        let at = match places.last() {
            Some(last) => last + 1,
            None if fills => 0,
            None => a.items.len(),
        };
        for (k, item) in rest.into_iter().enumerate() {
            a.items.insert((at + k).min(a.items.len()), item);
        }
    }
}

/// Replaces the fills (`fills`) or strokes of `a` with `items`, in place ([`set_items`]): a list
/// shorter than before drops the items above it.
pub fn replace(a: &mut Appearance, fills: bool, items: Vec<AppearanceItem>) {
    let places: Vec<usize> = a.items.iter().enumerate().filter(|(_, i)| i.is_fill() == fills).map(|(n, _)| n).collect();
    let keep = items.len();
    for &place in places.iter().skip(keep).rev() {
        if place < a.items.len() {
            a.items.remove(place);
        }
    }
    set_items(a, fills, items);
}
