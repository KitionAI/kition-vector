//! The value form of everything a drawing stores (KitModel M28, M29): the content of a drawing
//! that uses every node kind, solid, gradient and pattern paints, effects, brushes, text with
//! character and paragraph styles, symbols, patterns, graphic styles, artboards, a graph, an
//! opacity mask, variables, slices, export assets, guides and a placed image holds no `null`,
//! only lower camelCase member names (marks too) and words, and every value of several shapes is
//! told apart by `kind`; a path, a text object with its marks, a gradient fill and an image are
//! exactly the JSON the rules give (written from the rules, not from the code's output).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use kdm_model::kition_kit::kdm::{ActorId, DocId, Origin, Replica};
use kdm_model::kition_kit::session::{KitModel, MemoryBlobs, sha256_hex};
use kdm_model::{Ids, VectorModel, write_document};
use kition_vector_doc::color::{Color, Gradient, GradientKind, GradientPaint, GradientStop, Paint};
use kition_vector_doc::geom::{Affine, Anchor, AnchorKind, PathData, Point, SubPath};
use kition_vector_doc::{Appearance, CharStyle, Document, ImageBlob, ImageObject, Node, NodeKind, TextObject, TextRun};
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
    kdm_model::shared_part(&s.active().unwrap().doc).into_owned()
}

/// The drawing's content, as a file of it holds it.
fn content(doc: &Document) -> Value {
    let mut ids = Ids::default();
    let mut blobs = MemoryBlobs::default();
    let actor = ActorId::from_u64(7).unwrap();
    let (replica, ()) = Replica::create_with(VectorModel::schema(), DocId::new(), actor, &Origin::system("import"), |tx| {
        write_document(tx, doc, &mut ids, &mut blobs)?;
        Ok(())
    })
    .unwrap();
    serde_json::from_slice(&replica.content_snapshot().unwrap()).unwrap()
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
