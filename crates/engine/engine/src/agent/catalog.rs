//! The commands an agent is offered (one way per thing): their descriptions and parameters as an
//! agent reads them. Every other command of the drawing is a person's (`kit.json`'s
//! `agent.editorOnly`), each family naming the command here it uses instead.

use serde_json::{Value, json};

use super::paint::{FILL_FORM, GRADIENT_FORM, STROKE_FORM};

/// One offered command.
pub struct Kept {
    pub id: &'static str,
    pub title: &'static str,
    pub description: String,
    /// The parameters, a map of name to schema node (`required: true` on the required ones).
    pub schema: Value,
    pub mutates: bool,
}

const UNITS: &str = "Lengths are px in the drawing's space (y down), angles degrees clockwise.";

fn req(mut node: Value) -> Value {
    node["required"] = json!(true);
    node
}

/// A parameter besides the targets that names an object by its typed id (`"x-khp-role": "object"`):
/// the premise guard reads its id, so a write whose `parent` another writer deleted is a conflict
/// naming it.
fn object(mut node: Value) -> Value {
    node["x-khp-role"] = json!("object");
    node
}

fn shape_ids(what: &str) -> Value {
    req(
        json!({ "type": "array", "items": { "description": "a `shape:…` id, as \"shape:4\"" }, "description": format!("{what}: `shape:…` ids, as vector_inspect reads them") }),
    )
}

fn shape_id(what: &str) -> Value {
    req(json!({ "description": format!("{what}: a `shape:…` id, as vector_inspect reads it") }))
}

fn frame(what: &str) -> Value {
    let mut f = frame_partial(what);
    for key in ["x", "y", "width", "height"] {
        f["properties"][key]["required"] = json!(true);
    }
    f
}

/// A frame that may be turned, every member optional.
fn frame_partial(what: &str) -> Value {
    json!({
        "type": "object",
        "x-khp-type": "vector.Frame",
        "description": format!("{what}: {{x, y, width, height, rotation?}}, px; x, y the top-left corner of the unturned box, rotation degrees clockwise about its centre (left out: 0), as vector_inspect reads `frame`"),
        "properties": { "x": { "type": "number" }, "y": { "type": "number" }, "width": { "type": "number" }, "height": { "type": "number" }, "rotation": { "type": "number" } }
    })
}

/// A frame that cannot be turned (an artboard's, an area text's): `rotation` is refused, so it is
/// not offered. With `partial`, a member left out keeps its value.
fn upright_frame(what: &str, partial: bool) -> Value {
    let mut f = if partial { frame_partial(what) } else { frame(what) };
    let form = if partial { "{x?, y?, width?, height?}" } else { "{x, y, width, height}" };
    f["description"] = json!(format!("{what}: {form}, px; x, y the top-left corner; it is not turned"));
    if let Some(members) = f["properties"].as_object_mut() {
        members.remove("rotation");
    }
    f
}

fn point(what: &str) -> Value {
    json!({ "type": "array", "items": { "type": "number" }, "description": format!("{what}: [x, y] in px") })
}

fn parent() -> Value {
    object(
        json!({ "description": "where the new object goes, on top of what it holds: a layer's `layer:…` id or a group's `shape:…` id (left out: the top layer)" }),
    )
}

fn fills() -> Value {
    json!({ "type": "array", "items": { "type": "object" }, "description": format!("the fills, bottom first; {FILL_FORM}; a gradient is {GRADIENT_FORM}; [] for none") })
}

fn strokes() -> Value {
    json!({ "type": "array", "items": { "type": "object" }, "description": format!("the strokes, bottom first; {STROKE_FORM}; [] for none") })
}

fn name() -> Value {
    json!({ "type": "string", "description": "the object's name (left out: none)" })
}

fn corners() -> Value {
    json!({ "description": "corner radii in px: one number for all four, or {topLeft, topRight, bottomRight, bottomLeft}" })
}

fn range() -> Value {
    json!({ "type": "object", "description": "{start, end}: characters counted in Unicode scalar values from 0, end excluded, as vector_inspect reads a run's `range` (left out: all the text)", "properties": { "start": { "type": "integer" }, "end": { "type": "integer" } } })
}

pub const TEXT_STYLE_FORM: &str = "{fontFamily?, fontStyle?, fontSize? (px), leading? (px), tracking? (1/1000 em), fill? (a paint: {color: kdm.Color} | {gradient} | {swatch, tint?} | {none: true}), stroke? (a paint), strokeWidth? (px), underline?, strikethrough?}";

fn text_style() -> Value {
    json!({ "type": "object", "x-khp-type": "vector.TextStyle", "description": format!("character style {TEXT_STYLE_FORM}, as vector_inspect reads a run's `style`; a member left out keeps its value") })
}

pub const PARAGRAPH_FORM: &str = "{align?: auto|left|center|right|justify (auto: as the paragraph's direction starts), alignLast?: left|center|right|justify (a justified paragraph's last line, only with align: justify), indentLeft? (px), indentRight? (px), indentFirstLine? (px from indentLeft; negative: a hanging indent)}";

fn paragraph_style() -> Value {
    json!({ "type": "object", "x-khp-type": "vector.ParagraphStyle", "description": format!("paragraph style {PARAGRAPH_FORM}, as vector_inspect reads a paragraph's `style`; a member left out keeps its value") })
}

/// The picture files `image.place` takes, by extension.
pub const IMAGE_FILES: &[&str] = &["png", "jpg", "jpeg", "gif", "webp", "tif", "tiff", "bmp"];

const NEW_LOOK: &str = "Left out, `fills` is [] and `strokes` is one black 1 px stroke; the person's current paint and preferences play no part.";

fn create(id: &'static str, title: &'static str, what: &str, extra: &[(&str, Value)]) -> Kept {
    let mut schema = json!({ "parent": parent(), "frame": req(frame("the shape's box")) });
    for (key, node) in extra {
        schema[*key] = node.clone();
    }
    schema["fills"] = fills();
    schema["strokes"] = strokes();
    schema["name"] = name();
    Kept { id, title, description: format!("{what} {NEW_LOOK} Answers {{id}}."), schema, mutates: true }
}

/// Every command an agent is offered.
pub fn kept() -> Vec<Kept> {
    let words = |words: &[&str]| words.join("|");
    vec![
        create("shape.rectangle", "Rectangle", "Draws a rectangle filling `frame`, its corners rounded by `corners`.", &[("corners", corners())]),
        create("shape.ellipse", "Ellipse", "Draws an ellipse filling `frame`.", &[]),
        create(
            "shape.polygon",
            "Polygon",
            "Draws a regular polygon with `sides` (3 to 1000, left out: 6), its first vertex straight up, sized to fill `frame`.",
            &[("sides", json!({ "type": "integer", "description": "the number of sides (left out: 6)" }))],
        ),
        create(
            "shape.star",
            "Star",
            "Draws a star with `points` (3 to 1000, left out: 5), its inner radius `innerRadius` times the outer (left out: 0.5), its first point straight up, sized to fill `frame`.",
            &[
                ("points", json!({ "type": "integer", "description": "the number of points (left out: 5)" })),
                ("innerRadius", json!({ "type": "number", "description": "the inner radius as a ratio of the outer, 0.01 to 1 (left out: 0.5)" })),
            ],
        ),
        Kept {
            id: "shape.line",
            title: "Line",
            description: format!("Draws a straight line `from` one point `to` another. {NEW_LOOK} Answers {{id}}."),
            schema: json!({ "parent": parent(), "from": req(point("the start")), "to": req(point("the end")), "fills": fills(), "strokes": strokes(), "name": name() }),
            mutates: true,
        },
        Kept {
            id: "path.add",
            title: "Path",
            description: format!("Draws a path from SVG path data `d` (absolute or relative commands, in the drawing's px), as vector_inspect reads a path's `d`. {NEW_LOOK} Answers {{id}}."),
            schema: json!({ "parent": parent(), "d": req(json!({ "type": "string", "description": "SVG path data, as \"M 10 10 L 90 10 L 50 80 Z\"" })), "fills": fills(), "strokes": strokes(), "name": name() }),
            mutates: true,
        },
        Kept {
            id: "text.add",
            title: "Text",
            description: "Adds text: point text whose first baseline starts `at`, or area text flowing in `frame` (one of the two). The style left out is 12 px black in the drawing's default font. Answers {id}.".into(),
            schema: json!({
                "parent": parent(),
                "text": req(json!({ "type": "string", "x-khp-type": "vector.PlainText", "description": "the characters; \\n starts a new paragraph" })),
                "at": point("point text: where its first baseline starts"),
                "frame": upright_frame("area text: the box it flows in", false),
                "style": text_style(),
                "name": name(),
            }),
            mutates: true,
        },
        Kept {
            id: "symbol.place",
            title: "Place Symbol",
            description: "Places an instance of the symbol `symbol`, filling `frame` (left out: the symbol's own size at the first artboard's centre). Answers {id}.".into(),
            schema: json!({ "symbol": req(object(json!({ "description": "a `symbol:…` id, as vector_inspect reads `symbols`" }))), "parent": parent(), "frame": frame("the instance's box"), "name": name() }),
            mutates: true,
        },
        Kept {
            id: "image.place",
            title: "Place Image",
            description: "Places the picture in the workspace file `path` (PNG, JPEG, GIF, WebP, TIFF or BMP; relative to the drawing's folder) as an image object carrying its pixels, filling `frame` (left out: its own size at the first artboard's centre). Answers {id}.".into(),
            schema: json!({
                "path": req(json!({ "type": "string", "description": "the picture's file: a path in the workspace, relative to the drawing's folder, as \"pictures/logo.png\"" })),
                "parent": parent(),
                "frame": frame("the image's box"),
                "name": name(),
            }),
            mutates: true,
        },
        Kept {
            id: "object.setProps",
            title: "Object Properties",
            description: format!(
                "Changes the objects `ids`: each member given is set, each left out keeps its value. `fills` and `strokes` replace the lists as vector_inspect reads them (an item at the same place keeps what this command does not write, such as its effects); `corners` only for rectangles; `d` (SVG path data, the whole geometry, as vector_inspect reads it) with exactly one id. {UNITS}"
            ),
            schema: json!({
                "ids": shape_ids("the objects"),
                "name": json!({ "type": "string", "description": "the name; \"\" for none" }),
                "hidden": json!({ "type": "boolean" }),
                "locked": json!({ "type": "boolean" }),
                "opacity": json!({ "type": "number", "description": "0 (clear) to 1" }),
                "blend": json!({ "type": "string", "description": format!("the blend mode: {}", words(&super::paint::blend_words())) }),
                "fills": fills(),
                "strokes": strokes(),
                "corners": corners(),
                "d": json!({ "type": "string", "description": "a path's whole geometry as SVG path data (exactly one id)" }),
            }),
            mutates: true,
        },
        Kept {
            id: "object.transform",
            title: "Transform",
            description: format!(
                "Moves, sizes, turns or mirrors the objects `ids`, one change per call: `frame` (exactly one id: its whole box, as vector_inspect reads `frame`), `dx`/`dy` (move by), `rotateBy` (each turns about its own centre), `scaleX`/`scaleY` (the box they cover together scales about its top-left corner; left out: 1), or `flipH`/`flipV` (each mirrors about its own centre; a path keeps the mirrored geometry, so `frame` has no flip). Strokes and corners keep their sizes. {UNITS}"
            ),
            schema: json!({
                "ids": shape_ids("the objects"),
                "frame": frame("the one object's new box"),
                "dx": json!({ "type": "number" }),
                "dy": json!({ "type": "number" }),
                "rotateBy": json!({ "type": "number", "description": "degrees clockwise" }),
                "scaleX": json!({ "type": "number", "description": "a ratio above 0" }),
                "scaleY": json!({ "type": "number", "description": "a ratio above 0" }),
                "flipH": json!({ "type": "boolean", "description": "true: mirror left to right" }),
                "flipV": json!({ "type": "boolean", "description": "true: mirror top to bottom" }),
            }),
            mutates: true,
        },
        Kept {
            id: "arrange.bringToFront",
            title: "Bring to Front",
            description: "Moves the objects `ids` to the top of what holds each.".into(),
            schema: json!({ "ids": shape_ids("the objects") }),
            mutates: true,
        },
        Kept {
            id: "arrange.bringForward",
            title: "Bring Forward",
            description: "Moves the objects `ids` one step up in what holds each.".into(),
            schema: json!({ "ids": shape_ids("the objects") }),
            mutates: true,
        },
        Kept {
            id: "arrange.sendBackward",
            title: "Send Backward",
            description: "Moves the objects `ids` one step down in what holds each.".into(),
            schema: json!({ "ids": shape_ids("the objects") }),
            mutates: true,
        },
        Kept {
            id: "arrange.sendToBack",
            title: "Send to Back",
            description: "Moves the objects `ids` to the bottom of what holds each.".into(),
            schema: json!({ "ids": shape_ids("the objects") }),
            mutates: true,
        },
        Kept {
            id: "object.reparent",
            title: "Move Into",
            description: "Moves the objects `ids` into `parent` (a layer or a group), just behind the object `before` (left out: on top of what it holds), keeping where they are on the canvas.".into(),
            schema: json!({
                "ids": shape_ids("the objects"),
                "parent": req(object(json!({ "description": "a layer's `layer:…` id or a group's `shape:…` id" }))),
                "before": object(json!({ "description": "a `shape:…` id in `parent`: the moved objects go just behind it" })),
            }),
            mutates: true,
        },
        Kept {
            id: "arrange.group",
            title: "Group",
            description: "Groups the objects `ids` (two or more, in one layer or group) where the topmost of them was. Answers {id} of the group.".into(),
            schema: json!({ "ids": shape_ids("the objects") }),
            mutates: true,
        },
        Kept {
            id: "arrange.ungroup",
            title: "Ungroup",
            description: "Takes the objects out of the groups `ids` and removes the groups. Answers {ids} of the objects they held.".into(),
            schema: json!({ "ids": shape_ids("the groups") }),
            mutates: true,
        },
        Kept {
            id: "arrange.align",
            title: "Align",
            description: format!(
                "Aligns the objects `ids` by `edge` ({}) of the box they cover together, or of the artboard `artboard` when given.",
                words(&["left", "center", "right", "top", "middle", "bottom"])
            ),
            schema: json!({
                "ids": shape_ids("the objects"),
                "edge": req(json!({ "type": "string", "enum": ["left", "center", "right", "top", "middle", "bottom"] })),
                "artboard": object(json!({ "description": "an `artboard:…` id: align to it instead" })),
            }),
            mutates: true,
        },
        Kept {
            id: "arrange.distribute",
            title: "Distribute",
            description: "Spaces the objects `ids` (three or more) evenly along `axis`, the outermost staying where they are.".into(),
            schema: json!({ "ids": shape_ids("the objects"), "axis": req(json!({ "type": "string", "enum": ["horizontal", "vertical"] })) }),
            mutates: true,
        },
        Kept {
            id: "object.combine",
            title: "Combine Shapes",
            description: "Combines the objects `ids` (two or more; back to front as they stack) by `operation`: union, subtract (the front ones cut from the backmost), intersect, exclude, or divide, trim, merge, crop, outline, subtractBack (the back ones cut from the frontmost). The result is plain paths. Answers {ids} of the result.".into(),
            schema: json!({
                "ids": shape_ids("the objects"),
                "operation": req(json!({ "type": "string", "enum": ["union", "subtract", "intersect", "exclude", "divide", "trim", "merge", "crop", "outline", "subtractBack"] })),
            }),
            mutates: true,
        },
        Kept {
            id: "edit.delete",
            title: "Delete",
            description: "Deletes the objects `ids` with what they hold.".into(),
            schema: json!({ "ids": shape_ids("the objects") }),
            mutates: true,
        },
        Kept {
            id: "edit.duplicate",
            title: "Duplicate",
            description: "Copies the objects `ids` just above each, moved by `offset` (left out: [0, 0]). Answers {ids} of the copies, in the order given.".into(),
            schema: json!({ "ids": shape_ids("the objects"), "offset": json!({ "type": "array", "items": { "type": "number" }, "description": "[dx, dy] in px" }) }),
            mutates: true,
        },
        Kept {
            id: "text.setText",
            title: "Set Text",
            description: "Replaces the characters `range` of the text object `id` (left out: all of it) with `text`; the new characters take the style of the first one they replace.".into(),
            schema: json!({ "id": shape_id("the text object"), "text": req(json!({ "type": "string", "x-khp-type": "vector.PlainText", "description": "the new characters; \"\" deletes the range" })), "range": range() }),
            mutates: true,
        },
        Kept {
            id: "text.style",
            title: "Character Style",
            description: "Styles the characters `range` of the text object `id` (left out: all of it): each member of `style` given is set, each left out keeps its value.".into(),
            schema: json!({ "id": shape_id("the text object"), "range": range(), "style": req(text_style()) }),
            mutates: true,
        },
        Kept {
            id: "text.paragraph",
            title: "Paragraph",
            description: "Styles the paragraphs of the text object `id` that `range` touches (left out: every paragraph): each member of `style` given is set, each left out keeps its value.".into(),
            schema: json!({ "id": shape_id("the text object"), "range": range(), "style": req(paragraph_style()) }),
            mutates: true,
        },
        Kept {
            id: "artboard.new",
            title: "New Artboard",
            description: "Adds an artboard at `frame`. Answers {id}.".into(),
            schema: json!({ "frame": req(upright_frame("the artboard", false)), "name": json!({ "type": "string", "description": "its name (left out: \"Artboard <n>\")" }) }),
            mutates: true,
        },
        Kept {
            id: "artboard.setProps",
            title: "Artboard Options",
            description: "Renames or moves and sizes the artboard `id`; the art stays where it is.".into(),
            schema: json!({ "id": req(json!({ "description": "an `artboard:…` id" })), "name": json!({ "type": "string" }), "frame": upright_frame("the artboard's new box (a member left out keeps its value)", true) }),
            mutates: true,
        },
        Kept {
            id: "artboard.delete",
            title: "Delete Artboard",
            description: "Deletes the artboard `id`; the art stays.".into(),
            schema: json!({ "id": req(json!({ "description": "an `artboard:…` id" })) }),
            mutates: true,
        },
        Kept {
            id: "layer.new",
            title: "New Layer",
            description: "Adds a layer on top of the layers, or of what `parent` holds (a sublayer). Answers {id}.".into(),
            schema: json!({
                "name": json!({ "type": "string", "description": "its name (left out: \"Layer <n>\")" }),
                "parent": object(json!({ "description": "a `layer:…` id: the new layer is a sublayer of it" })),
                "color": json!({ "description": "the layer's selection colour, a kdm.Color" }),
            }),
            mutates: true,
        },
        Kept {
            id: "layer.setProps",
            title: "Layer Options",
            description: "Changes the layers `ids`: each member given is set, each left out keeps its value.".into(),
            schema: json!({
                "ids": req(json!({ "type": "array", "items": { "description": "a `layer:…` id" }, "description": "`layer:…` ids, as vector_inspect reads them" })),
                "name": json!({ "type": "string" }),
                "hidden": json!({ "type": "boolean" }),
                "locked": json!({ "type": "boolean" }),
                "color": json!({ "description": "the layer's selection colour, a kdm.Color" }),
            }),
            mutates: true,
        },
        Kept {
            id: "layer.move",
            title: "Move Layer",
            description: "Moves the layers `ids` into `parent` (a layer; left out: the top level), just behind the layer `before` (left out: on top).".into(),
            schema: json!({
                "ids": req(json!({ "type": "array", "items": { "description": "a `layer:…` id" }, "description": "`layer:…` ids" })),
                "parent": object(json!({ "description": "a `layer:…` id" })),
                "before": object(json!({ "description": "a `layer:…` id beside the new place: the moved layers go just behind it" })),
            }),
            mutates: true,
        },
        Kept {
            id: "layer.delete",
            title: "Delete Layer",
            description: "Deletes the layers `ids` with everything on them; the last layer stays.".into(),
            schema: json!({ "ids": req(json!({ "type": "array", "items": { "description": "a `layer:…` id" }, "description": "`layer:…` ids" })) }),
            mutates: true,
        },
        Kept {
            id: "swatch.new",
            title: "New Swatch",
            description: "Adds a swatch of `color` or `gradient` (one of the two). A fill or stroke takes it as {swatch: \"swatch:…\"}. Answers {id}.".into(),
            schema: json!({
                "name": json!({ "type": "string", "description": "its name (left out: from its values)" }),
                "color": json!({ "description": "a kdm.Color" }),
                "gradient": json!({ "type": "object", "x-khp-type": "vector.PaintGradient", "description": format!("a gradient {GRADIENT_FORM}") }),
                "global": json!({ "type": "boolean", "description": "true: art using it follows its edits (left out: false)" }),
            }),
            mutates: true,
        },
        Kept {
            id: "swatch.edit",
            title: "Swatch Options",
            description: "Renames the swatch `id` or changes its colour (a global swatch's art follows).".into(),
            schema: json!({ "id": req(json!({ "description": "a `swatch:…` id" })), "name": json!({ "type": "string" }), "color": json!({ "description": "a kdm.Color" }) }),
            mutates: true,
        },
        Kept {
            id: "swatch.delete",
            title: "Delete Swatch",
            description: "Deletes the swatches `ids`; art using them keeps its colour.".into(),
            schema: json!({ "ids": req(json!({ "type": "array", "items": { "description": "a `swatch:…` id" }, "description": "`swatch:…` ids" })) }),
            mutates: true,
        },
        Kept {
            id: "graphicStyle.new",
            title: "New Graphic Style",
            description: "Saves the look of the object `id` (its fills, strokes, effects, opacity and blend) as a graphic style. Answers {id}.".into(),
            schema: json!({ "id": shape_id("the object"), "name": json!({ "type": "string", "description": "its name (left out: \"Graphic Style <n>\")" }) }),
            mutates: true,
        },
        Kept {
            id: "graphicStyle.apply",
            title: "Apply Graphic Style",
            description: "Gives the objects `ids` the look of the graphic style `style` and links them to it.".into(),
            schema: json!({ "ids": shape_ids("the objects"), "style": req(object(json!({ "description": "a `style:…` id" }))) }),
            mutates: true,
        },
        Kept {
            id: "graphicStyle.delete",
            title: "Delete Graphic Style",
            description: "Deletes the graphic styles `ids`; their objects keep their look.".into(),
            schema: json!({ "ids": req(json!({ "type": "array", "items": { "description": "a `style:…` id" }, "description": "`style:…` ids" })) }),
            mutates: true,
        },
        Kept {
            id: "symbol.new",
            title: "New Symbol",
            description: "Makes a symbol of the objects `ids` and puts an instance of it in their place. Answers {id} of the symbol and {instance}.".into(),
            schema: json!({ "ids": shape_ids("the objects"), "name": json!({ "type": "string", "description": "its name (left out: \"New Symbol <n>\")" }) }),
            mutates: true,
        },
        Kept {
            id: "symbol.breakLink",
            title: "Break Link to Symbol",
            description: "Turns the symbol instances `ids` into plain art. Answers {ids} of what they became.".into(),
            schema: json!({ "ids": shape_ids("the instances") }),
            mutates: true,
        },
        Kept {
            id: "symbol.delete",
            title: "Delete Symbol",
            description: "Deletes the symbol `id`; its instances become plain art.".into(),
            schema: json!({ "id": req(json!({ "description": "a `symbol:…` id" })) }),
            mutates: true,
        },
        Kept {
            id: "object.clippingMask.make",
            title: "Make Clipping Mask",
            description: "The topmost of the objects `ids` (a path, compound path or text; two or more objects) clips the others; it loses its paint. Answers {id} of the clip group.".into(),
            schema: json!({ "ids": shape_ids("the objects") }),
            mutates: true,
        },
        Kept {
            id: "object.clippingMask.release",
            title: "Release Clipping Mask",
            description: "The clip groups `ids` become plain groups; their clipping path stays, unpainted.".into(),
            schema: json!({ "ids": shape_ids("the clip groups") }),
            mutates: true,
        },
        Kept {
            id: "object.compoundPath.make",
            title: "Make Compound Path",
            description: "Combines the paths `ids` into one compound path, whose overlaps make holes, painted as the topmost. Answers {id} of the compound path.".into(),
            schema: json!({ "ids": shape_ids("the paths") }),
            mutates: true,
        },
        Kept {
            id: "object.compoundPath.release",
            title: "Release Compound Path",
            description: "Splits the compound paths `ids` into their paths. Answers {ids} of the paths.".into(),
            schema: json!({ "ids": shape_ids("the compound paths") }),
            mutates: true,
        },
        Kept { id: "edit.undo", title: "Undo", description: "Undoes your last step.".into(), schema: json!({}), mutates: true },
        Kept { id: "edit.redo", title: "Redo", description: "Redoes your last undone step.".into(), schema: json!({}), mutates: true },
    ]
}

/// The offered command `id`.
pub fn find(id: &str) -> Option<Kept> {
    kept().into_iter().find(|k| k.id == id)
}

/// Commands offered to an agent in the engine's own form: they name no object, and their one
/// form is the engine's (`file.properties` reads and writes the drawing's title and metadata).
pub const PASSTHROUGH: &[&str] = &["file.properties"];

/// Whether `id` is offered to an agent in a form of its own ([`kept`]).
pub fn is_kept(id: &str) -> bool {
    kept().iter().any(|k| k.id == id)
}
