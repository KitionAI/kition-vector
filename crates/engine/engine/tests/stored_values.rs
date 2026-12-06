//! The value form of everything a drawing stores (KitModel M28, M29): the content of a drawing
//! that uses every node kind, solid, gradient and pattern paints, effects, brushes, text with
//! character and paragraph styles, symbols, patterns, graphic styles, artboards, a graph, an
//! opacity mask, variables, slices, export assets, guides and a placed image holds no `null`,
//! only lower camelCase member names (marks too) and words, and every value of several shapes is
//! told apart by `kind`; a path, a text object with its marks, a gradient fill and an image are
//! exactly the JSON the rules give (written from the rules, not from the code's output).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]
// The every-feature drawing's JSON nests deeper than `json!` expands by default.
#![recursion_limit = "512"]

use std::path::Path;

use kdm_model::kition_kit::kdm::conformance::{SharedTypes, validate_content};
use kdm_model::kition_kit::kdm::testing::conformance;
use kdm_model::kition_kit::kdm::{ActorId, DocId, Origin, Replica};
use kdm_model::kition_kit::session::{KitModel, MemoryBlobs, sha256_hex};
use kdm_model::{Ids, VectorModel, write_document};
use kition_vector_doc::color::{Color, Gradient, GradientKind, GradientPaint, GradientStop, Paint};
use kition_vector_doc::geom::{Affine, Anchor, AnchorKind, PathData, Point, SubPath};
use kition_vector_doc::{Appearance, CharStyle, Document, Effect, ImageBlob, ImageObject, Node, NodeKind, TextKind, TextObject, TextRun};
use kition_vector_engine::Session;
use kition_vector_testkit::fixtures::{ellipse, exec, id_of, rect, rich_session, select, star};
use serde_json::{Value, json};

/// Members whose strings are a person's text or a name, not words of the format.
const FREE_TEXT: &[&str] = &[
    "name",
    "title",
    "insert",
    "fontFamily",
    "fontStyle",
    "styleName",
    "paraStyleName",
    "symbol",
    "swatch",
    "pattern",
    "brush",
    "currentBrush",
    "currentSymbol",
    "text",
    "series",
    "categories",
    "prefix",
    "suffix",
    "key",
    "preset",
    "language",
    "author",
    "description",
    "uid",
    "path",
    "mime",
    "asset",
    // The variable names a binding lists.
    "bindings[]",
];

/// Members whose keys are not member names but a map's keys: object ids (`objects` of the
/// content, a variable's `bindings`), a dataset's variable names (`values`) and symbol names
/// (`symbolSizes`). Their values are checked as any other (as the member `<map>[]`).
const MAP_KEYS: &[&str] = &["objects", "bindings", "values", "symbolSizes"];

fn lower_camel(s: &str) -> bool {
    let mut chars = s.chars();
    chars.next().is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit()) && chars.all(|c| c.is_ascii_alphanumeric())
}

/// A string that reads as a word of the format written another way: `Capitalised`,
/// `snake_case`.
fn other_word(s: &str) -> bool {
    let capitalised = s.chars().next().is_some_and(|c| c.is_ascii_uppercase()) && s.chars().all(|c| c.is_ascii_alphanumeric());
    let snake = s.contains('_') && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
    capitalised || snake
}

/// Every departure from the value rules in `v` (at `at`, inside member `member`).
fn scan(v: &Value, at: &str, member: &str, out: &mut Vec<String>) {
    match v {
        Value::Null => out.push(format!("{at}: null")),
        Value::String(s) if !FREE_TEXT.contains(&member) && other_word(s) => out.push(format!("{at}: word {s:?}")),
        Value::Array(items) => {
            for (i, item) in items.iter().enumerate() {
                scan(item, &format!("{at}[{i}]"), member, out);
            }
        }
        Value::Object(map) => {
            if let Some(Value::String(tag)) = map.get("type") {
                out.push(format!("{at}: tagged by `type` ({tag:?}), not `kind`"));
            }
            for (key, item) in map {
                if key.starts_with('$') {
                    continue;
                }
                let named = MAP_KEYS.contains(&member);
                if !named && !lower_camel(key) {
                    out.push(format!("{at}: member name {key:?}"));
                }
                let inner = if named { format!("{member}[]") } else { key.clone() };
                scan(item, &format!("{at}.{key}"), &inner, out);
            }
        }
        _ => {}
    }
}

fn png() -> Vec<u8> {
    let picture = image::RgbaImage::from_pixel(2, 2, image::Rgba([40, 120, 200, 255]));
    let mut out = std::io::Cursor::new(Vec::new());
    picture.write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

/// A drawing using what a drawing can hold, built with the kit's commands.
fn everything() -> Document {
    kdm_model::shared_part(&everything_session().active().unwrap().doc).into_owned()
}

/// The session [`everything`] is the drawing of.
fn everything_session() -> Session {
    let mut s = rich_session();
    exec(&mut s, "graph.add", json!({"type": "column", "x": 20, "y": 420, "width": 120, "height": 80, "rows": [[1, 2], [3, 4]]}));
    exec(&mut s, "file.place", json!({"name": "picture.png", "dataBase64": kition_vector_format::base64_encode(&png()), "at": [420, 420]}));
    exec(&mut s, "artboard.new", json!({"x": 600, "y": 0, "width": 200, "height": 200, "name": "Second board"}));
    let styled = rect(&mut s, 450.0, 20.0, 30.0, 30.0);
    exec(&mut s, "effect.apply", json!({"effect": "stylize.dropShadow", "ids": [styled.0]}));
    exec(&mut s, "graphicStyle.new", json!({"name": "Shadowed", "id": styled.0}));
    let words = id_of(&exec(&mut s, "text.add", json!({"x": 20, "y": 520, "text": "Styled words", "size": 16})));
    exec(&mut s, "charStyle.new", json!({"name": "Emphasis", "attrs": {"size": 24.0, "fontStyle": "Bold"}}));
    exec(&mut s, "charStyle.apply", json!({"name": "Emphasis", "id": words.0}));
    exec(&mut s, "paraStyle.new", json!({"name": "Head", "attrs": {"justify": "center", "spaceAfter": 8.0}}));
    exec(&mut s, "paraStyle.apply", json!({"name": "Head", "id": words.0}));
    let dot = ellipse(&mut s, 0.0, 0.0, 6.0, 6.0);
    select(&mut s, &[dot]);
    exec(&mut s, "object.pattern.make", json!({"name": "Dots", "width": 8, "height": 8}));
    exec(&mut s, "object.pattern.done", json!({}));
    let tiled = rect(&mut s, 150.0, 420.0, 60.0, 60.0);
    select(&mut s, &[tiled]);
    exec(&mut s, "paint.setFill", json!({"swatch": "Dots"}));
    let (b1, b2) = (ellipse(&mut s, 220.0, 420.0, 20.0, 20.0), rect(&mut s, 300.0, 420.0, 20.0, 20.0));
    exec(&mut s, "object.blend.make", json!({"ids": [b1.0, b2.0]}));
    let warped = rect(&mut s, 220.0, 460.0, 60.0, 30.0);
    select(&mut s, &[warped]);
    exec(&mut s, "object.envelope.makeWithWarp", json!({"style": "arc", "bend": 50}));
    let meshed = rect(&mut s, 300.0, 460.0, 40.0, 40.0);
    select(&mut s, &[meshed]);
    exec(&mut s, "object.mesh.add", json!({"rows": 2, "cols": 2}));
    let repeated = star(&mut s, 360.0, 480.0, 10.0, 5.0);
    exec(&mut s, "object.repeat.radial", json!({"ids": [repeated.0]}));
    let brushed = id_of(&exec(&mut s, "shape.line", json!({"x1": 20, "y1": 560, "x2": 200, "y2": 580})));
    exec(&mut s, "brush.apply", json!({"name": "3 pt. Round", "ids": [brushed.0]}));
    exec(&mut s, "symbol.place", json!({"name": "Dot", "x": 210, "y": 10}));
    let (masked, mask) = (rect(&mut s, 460.0, 100.0, 30.0, 30.0), ellipse(&mut s, 460.0, 100.0, 30.0, 30.0));
    exec(&mut s, "transparency.makeOpacityMask", json!({"ids": [masked.0, mask.0]}));
    exec(&mut s, "swatch.new", json!({"name": "Brand", "color": "#ff8800"}));
    exec(&mut s, "swatch.newGroup", json!({"name": "Theme", "colors": ["#ff0000", "#00ff00"]}));
    exec(&mut s, "guide.add", json!({"vertical": true, "pos": 100, "artboard": 0}));
    exec(&mut s, "object.slice.make", json!({"ids": [styled.0]}));
    exec(&mut s, "asset.add", json!({"ids": [styled.0]}));
    exec(&mut s, "edit.deselectAll", json!({}));
    s
}

/// A replica holding the drawing as a file of it does.
fn replica(doc: &Document) -> Replica {
    let mut ids = Ids::default();
    let mut blobs = MemoryBlobs::default();
    let actor = ActorId::from_u64(7).unwrap();
    let (replica, ()) = Replica::create_with(VectorModel::schema(), DocId::new(), actor, &Origin::system("import"), |tx| {
        write_document(tx, doc, &mut ids, &mut blobs)?;
        Ok(())
    })
    .unwrap();
    replica
}

/// The drawing's content, as a file of it holds it.
fn content(doc: &Document) -> Value {
    serde_json::from_slice(&replica(doc).content_snapshot().unwrap()).unwrap()
}

/// The content's object holding the node named `name`.
fn node_named<'a>(content: &'a Value, name: &str) -> &'a Value {
    content["objects"].as_object().unwrap().values().find(|o| o["$type"] == "Node" && o["name"] == name).unwrap_or_else(|| panic!("no node {name}"))
}

#[test]
fn a_drawing_holds_no_null_and_only_camel_case_names_words_and_kinds() {
    let doc = everything();
    let kinds: std::collections::BTreeSet<&str> = {
        let mut seen = std::collections::BTreeSet::new();
        doc.walk(|n| {
            seen.insert(match &n.kind {
                NodeKind::Layer { .. } => "layer",
                NodeKind::Group { .. } => "group",
                NodeKind::Path { .. } => "path",
                NodeKind::Compound { .. } => "compound",
                NodeKind::Text(_) => "text",
                NodeKind::Image(_) => "image",
                NodeKind::SymbolInstance { .. } => "symbolInstance",
                NodeKind::Blend { .. } => "blend",
                NodeKind::Envelope { .. } => "envelope",
                NodeKind::Mesh(_) => "mesh",
                NodeKind::Repeat(_) => "repeat",
                NodeKind::PlacedDocument(_) => "placedDocument",
            });
        });
        seen
    };
    for kind in ["layer", "group", "path", "compound", "text", "image", "symbolInstance", "blend", "envelope", "mesh", "repeat"] {
        assert!(kinds.contains(kind), "the drawing has a {kind}: {kinds:?}");
    }
    assert!(!doc.patterns.is_empty() && !doc.symbols.is_empty() && doc.graphic_styles.len() > 1 && doc.artboards.len() > 1);
    assert!(!doc.char_styles.is_empty() && !doc.para_styles.is_empty() && !doc.images.is_empty());
    let content = content(&doc);
    let mut found = Vec::new();
    scan(&content, "content", "", &mut found);
    assert!(found.is_empty(), "values against the rules:\n{}", found.join("\n"));
}

#[test]
fn a_path_text_gradient_and_image_are_stored_as_the_rules_give() {
    let mut doc = Document::new(400.0, 300.0);
    let layer = doc.layers[0].id;
    let red = Color::rgb(1.0, 0.0, 0.0);
    let blue = Color::rgb(0.0, 0.0, 1.0);

    let id = doc.alloc_id();
    let curve = Anchor { p: Point::new(60.0, 0.0), h_in: Point::new(40.0, 0.0), h_out: Point::new(80.0, 0.0), kind: AnchorKind::Smooth };
    let shape = PathData::single(SubPath::new(vec![Anchor::corner(Point::new(10.0, 20.0)), curve, Anchor::corner(Point::new(110.0, 20.0))], true));
    let mut path = Node::path(id, shape, Appearance::basic(Paint::solid(red), Paint::None, 0.0));
    path.name = Some("Exact path".into());
    let path_id = doc.insert(Some(layer), usize::MAX, path).unwrap();

    let id = doc.alloc_id();
    let gradient = Gradient { kind: GradientKind::Linear, stops: vec![GradientStop::new(0.0, red), GradientStop::new(1.0, blue)] };
    let fill = Paint::Gradient(Box::new(GradientPaint::new(gradient)));
    let mut ramp =
        Node::path(id, PathData::single(SubPath::new(vec![Anchor::corner(Point::new(0.0, 0.0))], false)), Appearance::basic(fill, Paint::None, 0.0));
    ramp.name = Some("Ramp".into());
    doc.insert(Some(layer), usize::MAX, ramp).unwrap();

    let id = doc.alloc_id();
    let bold = CharStyle { font_style: "Bold".into(), fill: Paint::solid(red), ..CharStyle::default() };
    let mut words = TextObject::point(Point::new(20.0, 40.0), "Hi ", CharStyle::default());
    words.runs.push(TextRun::new("there", bold));
    let mut text = Node::new(id, NodeKind::Text(Box::new(words)));
    text.name = Some("Words".into());
    let text_id = doc.insert(Some(layer), usize::MAX, text).unwrap();

    let id = doc.alloc_id();
    let bytes = png();
    doc.images.insert("pixels".into(), ImageBlob::new("image/png", bytes.clone()));
    let picture =
        ImageObject { key: "pixels".into(), width: 2, height: 2, xf: Affine::translate((300.0, 40.0)), link: None, placement: Default::default() };
    let mut image = Node::new(id, NodeKind::Image(picture));
    image.name = Some("Picture".into());
    let image_id = doc.insert(Some(layer), usize::MAX, image).unwrap();

    let content = content(&doc);
    let rgb = |r: u8, g: u8, b: u8| json!({"model": "rgb", "r": r, "g": g, "b": b});
    let no_stroke = json!({"kind": "stroke", "paint": {"kind": "none"}, "width": 0});

    assert_eq!(
        *node_named(&content, "Exact path"),
        json!({
            "$type": "Node",
            "id": path_id.0,
            "name": "Exact path",
            "visible": true,
            "locked": false,
            "appearance": {"items": [{"kind": "fill", "paint": {"kind": "solid", "color": rgb(1, 0, 0)}}, no_stroke]},
            "data": {"kind": "path", "path": {"subpaths": [{"anchors": [
                {"p": [10, 20]},
                {"p": [60, 0], "in": [40, 0], "out": [80, 0], "kind": "smooth"},
                {"p": [110, 20]}
            ], "closed": true}]}}
        })
    );

    let stop = |offset: u8, color: Value| json!({"offset": offset, "color": color, "opacity": 1, "midpoint": 0.5});
    assert_eq!(
        node_named(&content, "Ramp")["appearance"],
        json!({"items": [
            {"kind": "fill", "paint": {"kind": "gradient", "gradient": {"kind": "linear", "stops": [stop(0, rgb(1, 0, 0)), stop(1, rgb(0, 0, 1))]}, "angle": 0}},
            no_stroke
        ]})
    );

    // The marks of a character in the default look, and of a paragraph's break.
    let plain = json!({
        "fontFamily": "Source Sans 3", "fontStyle": "Regular", "size": 12, "tracking": 0, "baselineShift": 0, "hScale": 100, "vScale": 100,
        "rotation": 0, "fill": {"kind": "solid", "color": rgb(0, 0, 0)}, "stroke": {"kind": "none"}, "strokeWidth": 0, "underline": false,
        "strikethrough": false, "allCaps": false
    });
    let mut strong = plain.clone();
    strong["fontStyle"] = json!("Bold");
    strong["fill"] = json!({"kind": "solid", "color": rgb(1, 0, 0)});
    let mut end = strong.clone();
    for (mark, value) in [
        ("paraJustify", json!("left")),
        ("paraLeftIndent", json!(0)),
        ("paraRightIndent", json!(0)),
        ("paraFirstLineIndent", json!(0)),
        ("paraSpaceBefore", json!(0)),
        ("paraSpaceAfter", json!(0)),
        ("paraHyphenate", json!(false)),
    ] {
        end[mark] = value;
    }
    assert_eq!(
        *node_named(&content, "Words"),
        json!({
            "$type": "Node",
            "id": text_id.0,
            "name": "Words",
            "visible": true,
            "locked": false,
            "data": {"kind": "text", "textKind": {"kind": "point"}, "xf": [1, 0, 0, 1, 20, 40]},
            "text": [
                {"attributes": plain, "insert": "Hi "},
                {"attributes": strong, "insert": "there"},
                {"attributes": end, "insert": "\n"}
            ]
        })
    );

    assert_eq!(
        *node_named(&content, "Picture"),
        json!({
            "$type": "Node",
            "id": image_id.0,
            "name": "Picture",
            "visible": true,
            "locked": false,
            "data": {"kind": "image", "key": "pixels", "width": 2, "height": 2, "xf": [1, 0, 0, 1, 300, 40]}
        })
    );
    let stored = content["objects"].as_object().unwrap().values().find(|o| o["$type"] == "Image").unwrap();
    assert_eq!(
        *stored,
        json!({
            "$type": "Image",
            "key": "pixels",
            "mime": "image/png",
            "blob": {"asset": format!("kition-asset:{}", sha256_hex(&bytes)), "mime": "image/png", "size": bytes.len()}
        })
    );
}

/// Appends `item` to the list `key` of the drawing's JSON `v` (a list the drawing does not have yet
/// is made).
fn push(v: &mut Value, key: &str, item: Value) {
    if let Some(list) = v.get_mut(key).and_then(Value::as_array_mut) {
        list.push(item);
        return;
    }
    v[key] = json!([item]);
}

/// A small closed path object `id` at `x`, filled red: the art of the objects below.
fn small(id: u64, x: f64) -> Value {
    json!({
        "id": id,
        "appearance": {"items": [{"kind": "fill", "paint": {"kind": "solid", "color": {"model": "rgb", "r": 1, "g": 0, "b": 0}}}]},
        "kind": {"kind": "path", "path": {"subpaths": [{"anchors": [{"p": [x, 600]}, {"p": [x + 10.0, 600]}, {"p": [x + 10.0, 610]}], "closed": true}]}}
    })
}

/// [`everything`] and what its commands leave out: every kind of object and option a file holds
/// (type on a path with every character and paragraph attribute, area type in columns, a blend
/// with its spacing, spine and starts, repeats on a grid and in a mirror, a linked image, every
/// kind of live shape, every stroke option, object attributes, slice options, perspective, Shaper
/// edits, an Image Trace object's settings, a custom layer), every kind of brush, a mesh envelope,
/// a perspective grid, print settings, swatches of every colour model with a freeform gradient, a
/// graphic style with its blending, a pattern on bricks, a user slice, guides, saved views and
/// selections, a thread, embedded profiles, export settings, File Info dates, the settings a
/// drawing holds only when they are not their defaults, foreign data and a key of a newer
/// version. Answers the commands that failed beside it.
fn every_feature() -> (Document, Vec<String>) {
    let mut s = everything_session();
    let mut failed = Vec::new();
    let mut run = |s: &mut Session, id: &str, params: Value| {
        if let Err(error) = s.execute(id, &params) {
            failed.push(format!("`{id}` {params}: {error}"));
        }
    };
    run(&mut s, "print.setup", json!({"settings": {"copies": 2, "marks": {"trim": true}, "output": {"inks": [{"name": "Cyan", "print": false}]}}}));
    run(&mut s, "perspective.grid.show", json!({"visible": true}));
    let meshed = rect(&mut s, 40.0, 660.0, 40.0, 30.0);
    select(&mut s, &[meshed]);
    run(&mut s, "object.envelope.makeWithMesh", json!({"rows": 2, "cols": 2}));
    run(&mut s, "edit.deselectAll", json!({}));
    let mut doc = kdm_model::shared_part(&s.active().unwrap().doc).into_owned();
    let brushes = kition_vector_brush::library(&doc);
    kition_vector_brush::store(&mut doc, &brushes);
    let mut areas = Vec::new();
    doc.walk(|n| {
        if let NodeKind::Text(t) = &n.kind
            && matches!(t.kind, TextKind::Area { .. })
        {
            areas.push(n.id.0);
        }
    });
    if areas.len() < 2 {
        failed.push(format!("the drawing has {} area type objects, not two to thread", areas.len()));
    }
    let picture = doc.images.keys().next().cloned().unwrap_or_default();
    let layer = doc.layers[0].id.0;
    let images = doc.images.clone();

    let mut v = serde_json::to_value(&doc).unwrap();
    let b = v["nextId"].as_u64().unwrap();
    let tri = json!({"subpaths": [{"anchors": [{"p": [0, 0]}, {"p": [10, 0]}, {"p": [10, 10], "in": [10, 5], "out": [10, 15], "kind": "smooth"}], "closed": true}]});
    let red = json!({"model": "rgb", "r": 1, "g": 0, "b": 0});
    let style = json!({
        "fontFamily": "Source Sans 3", "fontVersion": "2.0", "size": 12, "leading": 15, "kerning": -20,
        "fill": {"kind": "solid", "color": {"model": "cmyk", "c": 0, "m": 0.5, "y": 1, "k": 0}},
        "stroke": {"kind": "solid", "color": {"model": "rgb", "r": 0, "g": 0, "b": 0}}, "strokeWidth": 0.5,
        "underline": true, "strikethrough": true, "allCaps": true, "features": ["dlig", "-liga"], "overprintFill": true, "overprintStroke": true,
        "strokeCap": "round", "strokeJoin": "round", "strokeMiterLimit": 4, "strokeDash": {"pattern": [1, 1]},
        "position": {"kind": "superscript", "size": 58.3, "position": 33.3}, "smallCaps": 70, "charAlign": "emBoxCenter"
    });
    let nodes = json!([
        {
            "id": b, "name": "Every stroke option", "opacity": 0.5, "blend": "multiply", "isolate": true, "knockout": "on", "knockoutShape": true,
            "bboxAngle": 15,
            "attrs": {"showCenter": true, "imageMap": "rectangle", "url": "https://example.com", "note": "A note", "data": [{"name": "k", "value": "v"}]},
            "slice": {"kind": "noImage", "text": "Cell", "background": "#336699", "hAlign": "center", "vAlign": "middle"},
            "perspective": {"plane": "left", "depth": 4, "projection": [1, 0, 0, 0, 1, 0, 0, 0, 1]},
            "wrap": {"offset": 6, "invert": true},
            "appearance": {
                "items": [
                    {"kind": "fill", "paint": {"kind": "solid", "color": {"model": "lab", "l": 50, "a": 20, "b": -30}}, "opacity": 0.8, "blend": "screen",
                     "visible": false, "overprint": true, "effects": [{"id": "distort.roughen", "params": {"size": 2}}]},
                    {"kind": "stroke", "paint": {"kind": "solid", "color": {"model": "gray", "k": 0.6}, "swatch": "Brand", "tint": 0.5}, "width": 3,
                     "cap": "round", "join": "bevel", "miterLimit": 4, "align": "inside", "dash": {"pattern": [4, 2], "offset": 1, "alignCorners": true},
                     "startArrow": "circle", "endArrow": "triangle", "arrowScale": [50, 150],
                     "profile": {"points": [{"at": 0, "left": 1, "right": 1}, {"at": 1, "left": 0.5, "right": 0.5}]}, "brush": "3 pt. Round",
                     "opacity": 0.9, "blend": "darken", "arrowAlign": "tip", "overprint": true, "gradientMode": "along",
                     "pressure": {"points": [{"at": 0, "pressure": 0.5}, {"at": 1, "pressure": 1}]}}
                ],
                "effects": [{"id": "stylize.dropShadow"}],
                "contentsIndex": 0
            },
            "kind": {"kind": "path", "path": tri, "rule": "evenOdd",
                     "live": {"kind": "polygon", "radius": 20, "sides": 3, "xf": [1, 0, 0, 1, 60, 620], "radii": [2, 2, 2], "kinds": ["chamfer", "round", "invertedRound"]}}
        },
        {
            "id": b + 1, "name": "On a path",
            "kind": {"kind": "text", "vertical": true,
                     "textKind": {"kind": "onPath", "path": {"subpaths": [{"anchors": [{"p": [0, 700]}, {"p": [200, 700]}], "closed": false}]}, "start": 0.1, "end": 0.9},
                     "xf": [1, 0, 0, 1, 0, 0], "runs": [{"text": "Raised words", "style": style}],
                     "para": {"justify": "justifyAll", "justifyAuto": true, "hyphenate": true, "tabs": [{"position": 40, "align": "decimal", "leader": "."}],
                              "direction": "rightToLeft", "mojikumi": "lineEndHalf", "burasagari": "standard", "kinsoku": "soft", "leadingModel": "emBoxTop"},
                     "pathEffect": "skew", "pathAlign": "center", "pathSpacing": 2}
        },
        {
            "id": b + 2, "name": "Columns",
            "kind": {"kind": "text", "textKind": {"kind": "area", "frame": tri}, "xf": [1, 0, 0, 1, 0, 0],
                     "runs": [{"text": "Two columns", "style": {"fontFamily": "Source Sans 3", "size": 10, "fill": {"kind": "none"}}}],
                     "area": {"rows": 1, "columns": 2, "gutter": 6, "inset": 2, "firstBaseline": "fixed", "firstBaselineMin": 4, "verticalAlign": "justify",
                              "fit": {"kind": "autoHeight"}}}
        },
        {
            "id": b + 3, "name": "Spaced blend",
            "kind": {"kind": "blend", "children": [small(b + 4, 300.0), small(b + 5, 380.0)],
                     "spec": {"spacing": {"kind": "distance", "distance": 5}, "orientation": "alignToPath",
                              "spine": {"subpaths": [{"anchors": [{"p": [300, 600]}, {"p": [390, 600]}], "closed": false}]},
                              "keyAnchors": [0, 1], "starts": [{"key": 1, "anchor": 2}]}}
        },
        {"id": b + 6, "name": "Grid repeat", "kind": {"kind": "repeat", "repeatKind": {"kind": "grid", "hSpacing": 5, "vSpacing": 5, "rows": 2, "cols": 2,
            "gridType": {"kind": "brickByRow", "offset": 0.5}, "flipRows": true}, "source": [small(b + 7, 420.0)]}},
        {"id": b + 8, "name": "Mirror repeat", "kind": {"kind": "repeat", "repeatKind": {"kind": "mirror", "angle": 90, "center": {"x": 500, "y": 600}},
            "source": [small(b + 9, 480.0)]}},
        {"id": b + 10, "name": "Linked picture", "kind": {"kind": "image", "key": picture, "width": 2, "height": 2, "xf": [1, 0, 0, 1, 450, 640],
            "link": {"path": "/pictures/picture.png", "relative": "picture.png", "modified": 1_764_927_000_000_u64, "size": 75, "hash": "00ff", "page": 1},
            "placement": {"preserve": "fit", "align": "topLeft", "clip": true}}},
        {
            "id": b + 11, "name": "Shaper group",
            "shaper": {"faces": [{"selector": {"sources": [0], "anchor": {"x": 0.5, "y": 0.5}}, "erase": false, "eraseEdges": true, "paintSource": 0, "merge": 1,
                                  "paint": {"items": []}}],
                       "edges": [{"source": 0, "sides": [[0], [1]], "anchor": {"x": 1, "y": 1}, "erase": true}]},
            "trace": {"preset": "Custom", "view": "outlines"},
            "kind": {"kind": "group", "children": [small(b + 12, 520.0)], "clip": false}
        },
        {"id": b + 13, "name": "Pie", "appearance": {"items": [{"kind": "fill", "paint": {"kind": "pattern", "pattern": "Dots", "xf": [2, 0, 0, 2, 0, 0]}}]},
         "kind": {"kind": "path", "path": tri, "live": {"kind": "ellipse", "w": 20, "h": 10, "pie": [0, 270], "xf": [1, 0, 0, 1, 0, 0]}}},
        {"id": b + 14, "name": "Rounded guide", "kind": {"kind": "path", "path": tri, "guide": true,
         "live": {"kind": "rectangle", "w": 20, "h": 10, "radii": [1, 2, 3, 4], "kinds": ["round", "chamfer", "invertedRound", "round"], "xf": [1, 0, 0, 1, 0, 0]}}},
        {"id": b + 15, "name": "Live corners", "kind": {"kind": "path", "path": tri, "live": {"kind": "path", "base": tri, "radii": [1, 1, 1], "kinds": ["round", "round", "chamfer"]}}},
        {"id": b + 16, "name": "Live line", "kind": {"kind": "path", "path": tri, "live": {"kind": "line", "a": {"x": 0, "y": 0}, "b": {"x": 10, "y": 10}}}}
    ]);
    let children = v["layers"][0]["kind"]["children"].as_array_mut().unwrap();
    children.extend(nodes.as_array().unwrap().iter().cloned());
    push(
        &mut v,
        "layers",
        json!({
            "id": b + 20, "name": "Custom layer", "visible": false, "locked": true,
            "kind": {"kind": "layer", "color": {"kind": "custom", "color": "#4F80FF"}, "template": false, "printable": false, "children": [], "clip": true, "preview": false,
                     "dimImages": 0.5}
        }),
    );
    push(
        &mut v,
        "patterns",
        json!({
            "name": "Bricks", "tile": {"x0": 0, "y0": 0, "x1": 10, "y1": 10}, "tileType": {"kind": "brickByColumn", "offset": 0.25}, "art": [small(b + 21, 0.0)],
            "overlap": {"rightInFront": true, "bottomInFront": true}, "sizeTileToArt": true, "hSpacing": 1, "vSpacing": 2, "copies": 3, "dimCopies": 0.5,
            "showSwatchBounds": true
        }),
    );
    push(
        &mut v,
        "graphicStyles",
        json!({
            "name": "Faded", "appearance": {"items": []}, "id": 900, "opacity": 0.5, "blend": "multiply", "isolate": true, "knockout": "off", "unitBox": true
        }),
    );
    push(
        &mut v,
        "swatches",
        json!({"name": "Spot ink", "paint": {"kind": "solid", "color": {"model": "lab", "l": 60, "a": 10, "b": 10}}, "global": true, "spot": true}),
    );
    push(
        &mut v,
        "swatches",
        json!({"name": "Process", "paint": {"kind": "solid", "color": {"model": "cmyk", "c": 0.1, "m": 0.2, "y": 0.3, "k": 0.4}}}),
    );
    push(
        &mut v,
        "swatches",
        json!({"name": "Freeform", "paint": {
            "kind": "gradient",
            "gradient": {"kind": "freeform", "stops": [{"offset": 0, "color": red, "swatch": "Brand", "tint": 0.5}, {"offset": 1, "color": {"model": "gray", "k": 1}}]},
            "angle": 0, "geom": {"start": {"x": 0, "y": 0}, "end": {"x": 10, "y": 0}, "aspect": 2, "focal": {"x": 1, "y": 1}},
            "freeform": {"points": [{"at": {"x": 0, "y": 0}, "color": {"model": "rgb", "r": 0, "g": 1, "b": 0}, "opacity": 0.5, "spread": 0.3},
                                    {"at": {"x": 5, "y": 5}, "color": {"model": "rgb", "r": 0, "g": 0, "b": 1}}],
                         "lines": [[0, 1]], "mode": "lines"}
        }}),
    );
    push(
        &mut v,
        "slices",
        json!({"id": b + 22, "rect": {"x0": 0, "y0": 0, "x1": 50, "y1": 50},
        "options": {"kind": "htmlText", "name": "Top", "url": "https://example.com", "target": "_blank", "message": "Hi", "alt": "Alt"}}),
    );
    push(&mut v, "guides", json!({"vertical": false, "pos": 50, "layer": layer}));
    v["textThreads"] = json!([areas.iter().take(2).collect::<Vec<_>>()]);
    v["views"] = json!([{"name": "Close", "center": {"x": 10, "y": 20}, "zoom": 2, "rotation": 15}]);
    v["savedSelections"] = json!([{"name": "Some", "objects": [b, b + 1]}]);
    v["template"] = json!(true);
    v["pageIsolate"] = json!(true);
    v["pageKnockout"] = json!(true);
    v["spotUseLab"] = json!(false);
    v["pasteRemembersLayers"] = json!(true);
    v["slicesClipToArtboard"] = json!(false);
    v["colorProfiles"] = json!({"rgb": "sRGB IEC61966-2.1", "cmyk": "Coated FOGRA39"});
    v["embeddedProfiles"] =
        json!({"Studio RGB": {"asset": format!("kition-asset:{}", sha256_hex(b"an icc profile")), "mime": "application/vnd.iccprofile"}});
    v["exportSettings"] = json!({"formats": [{"format": "png", "scale": "2x"}], "prefix": "icon-"});
    v["metadata"] = json!({"author": "A. Person", "keywords": ["one", "two"], "rating": 3, "copyrightStatus": "copyrighted",
                           "created": "2026-01-02T03:04:05Z", "modified": "2026-02-03T04:05:06Z"});
    v["setup"]["flattenerPreset"] = json!("high");
    v["unknown"]["symbolSizes"] = json!({"Dot": [12, 12]});
    v["unknown"]["currentSymbol"] = json!("Dot");
    v["unknown"]["foreign"] = json!({"a": [1, 2, 3]});
    v["futureFeature"] = json!({"a": 1});
    v["nextId"] = json!(b + 100);
    let mut after: Document = serde_json::from_value(v).unwrap_or_else(|error| panic!("the drawing's JSON: {error}"));
    after.images = images;
    (after, failed)
}

#[test]
fn a_drawing_using_every_feature_conforms_to_the_schema() {
    let (doc, failed) = every_feature();
    let report = conformance(&replica(&doc)).unwrap();
    assert!(report.is_clean(), "{report}");
    // As a file of it holds it, read back and written again.
    let back = kdm_model::file::load(&kdm_model::file::save(&doc)).unwrap();
    let report = conformance(&replica(&back)).unwrap();
    assert!(report.is_clean(), "read back from its file:\n{report}");
    assert!(failed.is_empty(), "commands of the drawing failed:\n{}", failed.join("\n"));
}

/// Drawings in the tree in a form from before the shared container, left for the owner to remove:
/// they do not open (`sample_and_examples_round_trip` reports them).
const OLD_FORM: &[&str] =
    &["examples/feature-sheet.kvector", "examples/neon-drive.kvector", "examples/perspective-city.kvector", "examples/ribbons.kvector"];

/// Every `.kvector` under `dir`, as paths relative to `root`.
fn kvector_files(dir: &Path, root: &Path, out: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if path.is_dir() {
            if !matches!(name.as_str(), "target" | "node_modules" | ".git" | "dist") {
                kvector_files(&path, root, out);
            }
        } else if name.ends_with(".kvector") {
            out.push(path.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/"));
        }
    }
}

#[test]
fn every_committed_drawing_opens_and_its_content_conforms_to_the_schema() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..").canonicalize().unwrap();
    let mut files = Vec::new();
    kvector_files(&root, &root, &mut files);
    files.sort();
    for expected in ["web/public/sample/Sample.kvector", "examples/dusk-poster.kvector", "conformance/basic.kvector"] {
        assert!(files.iter().any(|f| f == expected), "{expected} is among the drawings found: {files:?}");
    }
    let schema = VectorModel::schema();
    let shared = SharedTypes::published().unwrap();
    let mut problems = Vec::new();
    for file in &files {
        if OLD_FORM.contains(&file.as_str()) {
            eprintln!("{file}: an old-form file awaiting removal, not checked");
            continue;
        }
        let bytes = std::fs::read(root.join(file)).unwrap();
        let doc = match kdm_model::file::load(&bytes) {
            Ok(doc) => doc,
            Err(error) => {
                problems.push(format!("{file} does not open: {error}"));
                continue;
            }
        };
        let content: Value = serde_json::from_str(&kdm_model::file::content_text(&bytes)).unwrap();
        problems.extend(validate_content(&schema, &shared, &content).iter().map(|violation| format!("{file}: {violation}")));
        let report = conformance(&replica(&doc)).unwrap();
        if !report.is_clean() {
            problems.push(format!("{file} written again:\n{report}"));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn an_f32_is_stored_as_the_shortest_decimal_that_names_it_and_reads_back_the_same() {
    let mut doc = Document::new(100.0, 100.0);
    let layer = doc.layers[0].id;
    let id = doc.alloc_id();
    let tint = Color::rgb(0.8, 0.15, 0.3);
    let shape = PathData::single(SubPath::new(vec![Anchor::corner(Point::new(0.0, 0.0)), Anchor::corner(Point::new(10.0, 0.0))], false));
    let mut path = Node::path(id, shape, Appearance::basic(Paint::solid(tint), Paint::None, 0.0));
    path.name = Some("Tinted".into());
    path.opacity = 0.15;
    let appearance = path.appearance.clone();
    doc.insert(Some(layer), usize::MAX, path).unwrap();

    let content = content(&doc);
    let node = node_named(&content, "Tinted");
    assert_eq!(node["appearance"]["items"][0]["paint"]["color"], json!({"model": "rgb", "r": 0.8, "g": 0.15, "b": 0.3}));
    assert_eq!(node["props"], json!({"opacity": 0.15}));
    let text = kdm_model::file::content_text(&kdm_model::file::save(&doc));
    assert!(text.contains(r#""r":0.8,"#) || text.contains(r#""r":0.8}"#), "{text}");

    let back = kdm_model::file::load(&kdm_model::file::save(&doc)).unwrap();
    let mut found = None;
    back.walk(|n| {
        if n.name.as_deref() == Some("Tinted") {
            found = Some(n.clone());
        }
    });
    let found = found.expect("the path reads back");
    assert_eq!(found.opacity.to_bits(), 0.15_f32.to_bits());
    assert_eq!(found.appearance, appearance);
}

#[test]
fn embedded_profiles_are_asset_references_and_an_effect_without_parameters_has_none() {
    let mut doc = Document::new(100.0, 100.0);
    let reference = format!("kition-asset:{}", sha256_hex(b"an icc profile"));
    doc.embedded_profiles.insert("Studio RGB".into(), reference.clone());
    let layer = doc.layers[0].id;
    let id = doc.alloc_id();
    let shape = PathData::single(SubPath::new(vec![Anchor::corner(Point::new(0.0, 0.0)), Anchor::corner(Point::new(10.0, 0.0))], false));
    let mut path = Node::path(id, shape, Appearance::basic(Paint::solid(Color::rgb(0.0, 0.0, 0.0)), Paint::None, 0.0));
    path.name = Some("Shadowed".into());
    path.appearance.effects.push(Effect { id: "stylize.dropShadow".into(), params: Value::Null, visible: true });
    doc.insert(Some(layer), usize::MAX, path).unwrap();

    let content = content(&doc);
    assert_eq!(
        content["objects"]["drawing"]["settings"]["embeddedProfiles"],
        json!({"Studio RGB": {"asset": reference, "mime": "application/vnd.iccprofile"}})
    );
    assert_eq!(node_named(&content, "Shadowed")["appearance"]["effects"], json!([{"id": "stylize.dropShadow", "visible": true}]));
    let back = kdm_model::file::load(&kdm_model::file::save(&doc)).unwrap();
    assert_eq!(back.embedded_profiles, doc.embedded_profiles);
}

/// The JSON block under `docs/format.md`'s "A minimal file".
fn minimal_file_on_the_format_page() -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../docs/format.md");
    let page = std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let section = page.split_once("## A minimal file").map_or("", |(_, rest)| rest);
    let block = section.split_once("```json\n").and_then(|(_, rest)| rest.split_once("\n```")).map(|(block, _)| block);
    let block = block.unwrap_or_else(|| panic!("docs/format.md: no ```json block under \"A minimal file\""));
    serde_json::from_str(block).unwrap_or_else(|error| panic!("docs/format.md: the minimal file is not JSON: {error}"))
}

#[test]
fn the_minimal_file_on_the_format_page_is_what_the_kit_stores() {
    // One artboard and one layer holding one filled path, without the swatches and graphic
    // styles a new drawing starts with.
    let mut doc = Document::new(200.0, 100.0);
    doc.swatches.clear();
    doc.swatch_groups.clear();
    doc.graphic_styles.clear();
    doc.title = "Box".into();
    let layer = doc.layers[0].id;
    let id = doc.alloc_id();
    let path: Node = serde_json::from_value(json!({
        "id": id.0, "name": "Box",
        "appearance": {"items": [{"kind": "fill", "paint": {"kind": "solid", "color": {"model": "rgb", "r": 1, "g": 0.5, "b": 0}}}]},
        "kind": {"kind": "path", "path": {"subpaths": [{"anchors": [{"p": [20, 20]}, {"p": [120, 20]}, {"p": [120, 80]}, {"p": [20, 80]}], "closed": true}]}}
    }))
    .unwrap();
    doc.insert(Some(layer), usize::MAX, path).unwrap();
    let file = kdm_model::file::save(&doc);
    let mut stored: Value = serde_json::from_str(&kdm_model::file::content_text(&file)).unwrap();
    let page = minimal_file_on_the_format_page();
    // The document id is the content's hash: the page's stands for it.
    stored["docId"] = page["docId"].clone();
    let pretty = serde_json::to_string_pretty(&stored).unwrap_or_default();
    assert!(stored == page, "docs/format.md's minimal file is not what the kit stores; the kit stores:\n{pretty}");
    let report = conformance(&replica(&kdm_model::file::load(&file).unwrap())).unwrap();
    assert!(report.is_clean(), "{report}");
}
