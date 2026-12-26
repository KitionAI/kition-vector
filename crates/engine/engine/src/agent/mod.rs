//! The drawing as an agent sees it: one way per thing (the agent interface standard, kition-sdk
//! `docs/standards/agent-interface.md`). A small set of commands that name objects by typed ids
//! ([`ids`]) and take their values in one form ([`paint`], frames, `[x, y]` points, SVG `d`),
//! listed in [`catalog`] and run by [`run`]; a read in the same names ([`read`]). The person's
//! editor keeps every command as it is: the kit's headless executable serves this face, and
//! `kit.json`'s `agent.editorOnly` keeps every other command from an agent.
//!
//! A call runs as the hidden engine command [`CALL`], so it is one undo step that a failure takes
//! back whole, and it leaves the person's selection, isolation and current layer as they were.

pub mod catalog;
pub mod ids;
pub mod paint;
pub mod read;
mod run;

use serde_json::{Value, json};

use crate::cmd::{CommandSpec, bad, has_doc};
use crate::{Result, Session};

/// The engine command an agent's call runs as: `{command, params}`.
pub const CALL: &str = "agent.call";

/// [`CALL`]'s spec: found by id, never listed.
pub static SPEC: CommandSpec = CommandSpec {
    id: CALL,
    label: "Agent",
    menu: &[],
    shortcut: None,
    params: "{command, params}",
    enabled: has_doc,
    run: call_spec,
    journal: false,
};

fn call_spec(s: &mut Session, p: &Value) -> Result<Value> {
    let command = p.get("command").and_then(Value::as_str).unwrap_or_default().to_owned();
    let params = p.get("params").cloned().unwrap_or_else(|| json!({}));
    call(s, &command, &params)
}

/// The params of an agent's call of `command` for [`CALL`].
pub fn wrap(command: &str, params: Value) -> Value {
    json!({ "command": command, "params": params })
}

/// Runs the offered command `command` as one undo step.
pub fn call(s: &mut Session, command: &str, params: &Value) -> Result<Value> {
    let kept = catalog::find(command).ok_or_else(|| bad(command, "is not a command an agent runs"))?;
    let (selection, isolation, layer) = {
        let st = s.doc()?;
        (st.selection.clone(), st.isolation, st.active_layer)
    };
    s.begin_interaction(kept.title)?;
    let result = run::run(s, command, params);
    let st = s.doc_mut()?;
    match &result {
        Ok(_) => {
            if let Some(it) = st.interaction.take() {
                st.keep_interaction(it);
            }
            let exists = |id: &kition_vector_doc::NodeId| st.doc.node(*id).is_some();
            let mut kept_selection = selection;
            kept_selection.objects.retain(|id| exists(id));
            let isolation = isolation.filter(|id| exists(id));
            let layer = layer.filter(|id| exists(id));
            st.selection = if kept_selection.objects.is_empty() { kition_vector_doc::Selection::default() } else { kept_selection };
            st.isolation = isolation;
            st.active_layer = layer;
        }
        Err(_) => {
            st.undo_interaction();
            st.selection = selection;
            st.isolation = isolation;
            st.active_layer = layer;
        }
    }
    result
}

/// The engine forms of an offered call ([`engine_form`]), one for each engine step that rests on
/// something of its own: `layer.move` moves each layer as one `node.move`. Their premises are read
/// in `doc`, the stack as it is before any of the moves, so every layer's place is the gap right
/// below the named one there (on top without one), not the place [`index_below`] counts out while
/// the moves are made.
pub fn engine_forms(doc: &kition_vector_doc::Document, command: &str, params: &Value) -> Option<Vec<EngineForm>> {
    if command != "layer.move" {
        return engine_form(doc, command, params).map(|form| vec![form]);
    }
    let list = ids::parse_layers(doc, command, params).ok()?;
    let parent = params.get("parent").map(|v| ids::parse_layer(doc, command, "parent", v)).transpose().ok()?;
    let before = params.get("before").map(|v| ids::parse_layer(doc, command, "before", v)).transpose().ok()?;
    let index = match before {
        Some(b) => doc.position(b).map(|(_, i, _)| i).unwrap_or(0),
        None => doc.children(parent).map_or(0, Vec::len),
    };
    Some(
        list.into_iter()
            .map(|id| EngineForm {
                command: "node.move",
                params: json!({ "id": id.0, "parent": parent.map(|p| p.0), "index": index }),
                selection: vec![],
                insertion: None,
            })
            .collect(),
    )
}

/// Where `node.move` puts `id` in `parent` to have it right below `before`, or on top without one.
/// `node.move` counts in the stack without the moved node: from below the named one, that is one
/// place less than where the named one is now. `before` itself stays where it is.
pub(super) fn index_below(
    doc: &kition_vector_doc::Document,
    id: kition_vector_doc::NodeId,
    parent: Option<kition_vector_doc::NodeId>,
    before: Option<kition_vector_doc::NodeId>,
) -> usize {
    let Some(before) = before else { return doc.children(parent).map_or(0, Vec::len) };
    let named = doc.position(before).map_or(0, |(_, index, _)| index);
    match doc.position(id) {
        Some((held, index, _)) if held == parent && index < named => named - 1,
        _ => named,
    }
}

/// The engine's own form of an offered call, for the premises a basis write rests on: the engine
/// command it runs, its parameters with engine ids, the objects it runs on as its selection, and
/// where new art goes. `None` for a call that names nothing the engine can tell more of (the
/// guard then holds every field of each object the call names).
pub struct EngineForm {
    pub command: &'static str,
    pub params: Value,
    pub selection: Vec<kition_vector_doc::NodeId>,
    pub insertion: Option<kition_vector_doc::NodeId>,
}

pub fn engine_form(doc: &kition_vector_doc::Document, command: &str, params: &Value) -> Option<EngineForm> {
    let shapes = || ids::parse_shapes(doc, command, params).ok();
    let numbers = |list: &[kition_vector_doc::NodeId]| json!(list.iter().map(|i| i.0).collect::<Vec<_>>());
    let on = |engine: &'static str, list: Vec<kition_vector_doc::NodeId>| {
        Some(EngineForm { command: engine, params: json!({}), selection: list, insertion: None })
    };
    match command {
        "arrange.bringToFront"
        | "arrange.bringForward"
        | "arrange.sendBackward"
        | "arrange.sendToBack"
        | "arrange.group"
        | "arrange.ungroup"
        | "symbol.breakLink"
        | "object.clippingMask.make"
        | "object.clippingMask.release"
        | "object.compoundPath.make"
        | "object.compoundPath.release" => {
            let engine: &'static str = catalog::kept().into_iter().find(|k| k.id == command)?.id;
            on(engine, shapes()?)
        }
        "object.combine" => {
            let engine = match params.get("operation").and_then(Value::as_str)? {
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
            on(engine, shapes()?)
        }
        "arrange.align" => {
            let list = shapes()?;
            let edge = params.get("edge").and_then(Value::as_str)?;
            let (key, word) = match edge {
                "left" | "center" | "right" => ("horizontal", edge),
                "top" => ("vertical", "top"),
                "middle" => ("vertical", "center"),
                _ => ("vertical", "bottom"),
            };
            let to = if params.get("artboard").is_some() { "artboard" } else { "selection" };
            Some(EngineForm { command: "object.align", params: json!({ key: word, "to": to }), selection: list, insertion: None })
        }
        "arrange.distribute" => on("object.distribute", shapes()?),
        "object.transform" => {
            let list = shapes()?;
            let engine = if params.get("frame").is_some() {
                return Some(EngineForm {
                    command: "object.setFrame",
                    params: json!({ "ids": numbers(&list), "frame": params["frame"] }),
                    selection: vec![],
                    insertion: None,
                });
            } else if params.get("rotateBy").is_some() {
                "object.rotate"
            } else if params.get("scaleX").is_some() || params.get("scaleY").is_some() {
                "object.scale"
            } else if params.get("flipH").is_some() || params.get("flipV").is_some() {
                "object.reflect"
            } else {
                "object.move"
            };
            on(engine, list)
        }
        "object.setProps" => {
            let list = shapes()?;
            let mut p = json!({ "ids": numbers(&list) });
            for key in ["name", "hidden", "locked", "opacity", "blend"] {
                if let Some(v) = params.get(key) {
                    p[key] = v.clone();
                }
            }
            if params.get("corners").is_some() || params.get("d").is_some() {
                return None;
            }
            if params.get("fills").is_some() || params.get("strokes").is_some() {
                // A paint write: as the engine's fill, which rests on the appearance only.
                return Some(EngineForm {
                    command: "paint.setFill",
                    params: json!({ "ids": numbers(&list), "color": { "rgb": "#000000" } }),
                    selection: vec![],
                    insertion: None,
                });
            }
            Some(EngineForm { command: "object.setProps", params: p, selection: vec![], insertion: None })
        }
        "edit.delete" => {
            let list = shapes()?;
            Some(EngineForm { command: "edit.delete", params: json!({ "ids": numbers(&list) }), selection: vec![], insertion: None })
        }
        // A copy rests on every field of what it copies: the guard's default.
        "edit.duplicate" => None,
        "swatch.edit" => {
            let name = ids::parse_swatch(doc, command, "id", params.get("id")?).ok()?;
            let mut p = json!({ "name": name });
            if let Some(c) = params.get("color") {
                p["color"] = c.clone();
            }
            if let Some(n) = params.get("name") {
                p["newName"] = n.clone();
            }
            Some(EngineForm { command: "swatch.edit", params: p, selection: vec![], insertion: None })
        }
        // Passed through: the engine's own form (the settings it writes, `setting_fields`).
        "file.properties" => Some(EngineForm { command: "file.properties", params: params.clone(), selection: vec![], insertion: None }),
        // The named resources by their names, as the engine's own commands take them.
        "swatch.delete" | "graphicStyle.delete" => {
            let list = params.get("ids")?.as_array()?;
            let names: Option<Vec<String>> = list
                .iter()
                .map(|v| {
                    if command == "swatch.delete" { ids::parse_swatch(doc, command, "ids", v) } else { ids::parse_style(doc, command, "ids", v) }.ok()
                })
                .collect();
            let p = if command == "swatch.delete" { json!({ "names": names?, "unlink": true }) } else { json!({ "names": names? }) };
            Some(EngineForm {
                command: if command == "swatch.delete" { "swatch.delete" } else { "graphicStyle.delete" },
                params: p,
                selection: vec![],
                insertion: None,
            })
        }
        "symbol.delete" => {
            let name = ids::parse_symbol(doc, command, "id", params.get("id")?).ok()?;
            Some(EngineForm {
                command: "symbol.delete",
                params: json!({ "name": name, "expandInstances": true }),
                selection: vec![],
                insertion: None,
            })
        }
        "layer.setProps" => {
            let list = ids::parse_layers(doc, command, params).ok()?;
            let mut p = params.clone();
            p["ids"] = numbers(&list);
            Some(EngineForm { command: "layer.setProps", params: p, selection: vec![], insertion: None })
        }
        "layer.delete" => {
            let list = ids::parse_layers(doc, command, params).ok()?;
            Some(EngineForm { command: "layer.delete", params: json!({ "ids": numbers(&list) }), selection: vec![], insertion: None })
        }
        "layer.new" => {
            let mut p = json!({});
            for key in ["name", "color"] {
                if let Some(v) = params.get(key) {
                    p[key] = v.clone();
                }
            }
            match params.get("parent") {
                Some(v) => {
                    p["parent"] = json!(ids::parse_layer(doc, command, "parent", v).ok()?.0);
                    Some(EngineForm { command: "layer.newSublayer", params: p, selection: vec![], insertion: None })
                }
                None => {
                    p["top"] = json!(true);
                    Some(EngineForm { command: "layer.new", params: p, selection: vec![], insertion: None })
                }
            }
        }
        "artboard.setProps" | "artboard.delete" => {
            let engine: &'static str = if command == "artboard.delete" { "artboard.delete" } else { "artboard.setProps" };
            Some(EngineForm { command: engine, params: params.clone(), selection: vec![], insertion: None })
        }
        "shape.rectangle" | "shape.ellipse" | "shape.polygon" | "shape.star" | "shape.line" | "path.add" | "text.add" | "symbol.place"
        | "image.place" => {
            let parent = match params.get("parent") {
                Some(v) => ids::parse_parent(doc, command, "parent", v).ok()?,
                None => doc.layers.last()?.id,
            };
            Some(EngineForm { command: "path.add", params: json!({ "d": "M0 0 L1 1" }), selection: vec![], insertion: Some(parent) })
        }
        _ => None,
    }
}
