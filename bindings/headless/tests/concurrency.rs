//! Concurrency protection still works, by typed id (agent-interface standard, section 4): for each
//! write an agent is offered, one per handler, through the kits' MCP tools with `basis`, while
//! another program (this kit's engine, an instance of its own) rewrites the `.kvector` file between
//! the agent's inspect and its write:
//!
//! - (a) the other program changes what the write reads, on the same object: the agent's write is
//!   refused as a conflict naming that object by its typed id, and the file is left as the other
//!   program saved it;
//! - (b) the other program changes an unrelated object: the write applies, and the file holds both
//!   changes.
//!
//! A layer is `layer:<n>` in everything the kit reads and takes, while the premise guard names it
//! by the drawing's tool id, `shape:<n>` (one KDM type, `Node`, one prefix: the SDK has no prefix
//! chosen by a field of the object). [`guarded_layer`] is that form; the kit's premise answers name
//! layers by it, so the guard matches them.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use kition_kit::KitDocument;
use kition_kits::tools::{self, CallOptions, Guard};
use kition_kits::{KitDefinition, KitManager};
use kition_vector_kit::VectorDocument;
use serde_json::{Value, json};

const ME: &str = "agent-concurrency";
const BASE: &str = "Base.kvector";

fn kit() -> &'static KitDefinition {
    KitDefinition::from_manifest_text(include_str!("../../../kit.json")).unwrap()
}

struct Workspace {
    kits: KitManager,
    dir: PathBuf,
}

impl Workspace {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!("kition-vector-concurrency-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dir = std::fs::canonicalize(dir).unwrap();
        let kits = KitManager::new(Some(dir.clone()), vec![(kit(), Some(PathBuf::from(env!("CARGO_BIN_EXE_kition-vector"))))]);
        Self { kits, dir }
    }

    async fn call(&self, tool: &str, input: Value) -> Result<Value, Value> {
        let options = CallOptions { guard: Guard::Premise, ..CallOptions::default() };
        match tools::call_as(&self.kits, tool, &input, options, ME).await {
            Some(Ok(output)) => Ok(output.output),
            Some(Err(error)) => Err(error.structured()),
            None => panic!("{tool} is no tool"),
        }
    }

    async fn ok(&self, tool: &str, input: Value) -> Value {
        let shown = input.to_string();
        self.call(tool, input).await.unwrap_or_else(|error| panic!("{tool} {shown}: {error}"))
    }
}

/// Another program: this kit's engine, its own instance, opening the file, running `steps` (engine
/// commands, numeric ids) and saving it back.
fn colleague(file: &Path, steps: &[(&str, Value)]) {
    let at = std::fs::metadata(file).unwrap().modified().unwrap();
    let mut doc = VectorDocument::open(BASE, &std::fs::read(file).unwrap()).unwrap();
    for (command, params) in steps {
        doc.execute(command, params.clone()).unwrap_or_else(|error| panic!("colleague's {command} {params}: {error}"));
    }
    std::fs::write(file, doc.save(None).unwrap()).unwrap();
    std::fs::File::options().write(true).open(file).unwrap().set_modified(at - Duration::from_secs(3600)).unwrap();
}

/// Object `id`'s name in the file as saved.
fn name_on_disk(file: &Path, id: u64) -> Value {
    let mut doc = VectorDocument::open(BASE, &std::fs::read(file).unwrap()).unwrap();
    doc.execute("file.node", json!({ "id": id })).map_or(Value::Null, |node| node["name"].clone())
}

/// A layer as the premise guard names it: the drawing's tool id (see the module's notes).
fn guarded_layer(n: u64) -> String {
    format!("shape:{n}")
}

/// Writes refused, but not as a conflict, after the other program's change: a sublayer's parent
/// only has to exist, and its deletion is seen by the kit's check of `parent` (`layer:<n>`), since
/// the guard names the deleted layer `shape:<n>` and so matches no parameter of the step. It
/// becomes a conflict once the SDK names a layer `layer:<n>` (a prefix chosen by the node's kind).
const NOT_AS_CONFLICT: &[&str] = &["layer.new sublayer"];

/// What the agent reads of the base drawing: objects and layers by name, and the typed ids of its
/// artboards, swatch, graphic style and symbol.
struct Ids {
    n: BTreeMap<String, u64>,
    artboards: Vec<String>,
    swatch: String,
    style: String,
    symbol: String,
    instance: u64,
}

impl Ids {
    fn read(details: &Value) -> Self {
        fn walk(node: &Value, n: &mut BTreeMap<String, u64>, instance: &mut u64) {
            let number = node["id"].as_str().and_then(|id| id.split_once(':')).and_then(|(_, n)| n.parse().ok());
            if let (Some(name), Some(id)) = (node["name"].as_str(), number) {
                n.insert(name.to_owned(), id);
            }
            if node.get("symbol").is_some()
                && let Some(id) = number
            {
                *instance = id;
            }
            for child in node["children"].as_array().into_iter().flatten() {
                walk(child, n, instance);
            }
        }
        let (mut n, mut instance) = (BTreeMap::new(), 0);
        for layer in details["layers"].as_array().into_iter().flatten() {
            walk(layer, &mut n, &mut instance);
        }
        let named = |list: &str, name: &str| -> String {
            details[list].as_array().unwrap().iter().find(|e| e["name"] == name).unwrap_or_else(|| panic!("{list} {name}: {details}"))["id"]
                .as_str()
                .unwrap()
                .to_owned()
        };
        let artboards = details["artboards"].as_array().unwrap().iter().map(|a| a["id"].as_str().unwrap().to_owned()).collect();
        Self { n, artboards, swatch: named("swatches", "Brand"), style: named("styles", "GS"), symbol: named("symbols", "Sym"), instance }
    }

    fn id(&self, name: &str) -> u64 {
        *self.n.get(name).unwrap_or_else(|| panic!("no object {name}: {:?}", self.n))
    }

    fn shape(&self, name: &str) -> String {
        format!("shape:{}", self.id(name))
    }

    fn layer(&self, name: &str) -> String {
        format!("layer:{}", self.id(name))
    }
}

/// One write of an agent: its step, what another program changes that the step reads (engine
/// commands), and the typed id the conflict names. `same` empty: the write reads nothing another
/// program can change before it (a create on the top level of the drawing), so only (b) is checked.
struct Case {
    name: &'static str,
    step: Value,
    same: Vec<(&'static str, Value)>,
    on: String,
}

fn step(command: &str, params: Value) -> Value {
    json!({ "command": command, "params": params })
}

fn moved(id: u64) -> Vec<(&'static str, Value)> {
    vec![("select.set", json!({ "ids": [id] })), ("object.move", json!({ "dx": 7, "dy": 3 })), ("edit.deselectAll", json!({}))]
}

fn painted(id: u64) -> Vec<(&'static str, Value)> {
    vec![("paint.setFill", json!({ "ids": [id], "color": { "rgb": "#00AA00" } }))]
}

fn renamed(id: u64) -> Vec<(&'static str, Value)> {
    vec![("object.setProps", json!({ "ids": [id], "name": "Theirs" }))]
}

fn locked(layer: u64) -> Vec<(&'static str, Value)> {
    vec![("layer.setProps", json!({ "ids": [layer], "locked": true }))]
}

fn text_edited(id: u64) -> Vec<(&'static str, Value)> {
    vec![("text.editRange", json!({ "id": id, "start": 0, "end": 0, "insert": "X" }))]
}

fn frame(x: f64, y: f64) -> Value {
    json!({ "x": x, "y": y, "width": 30, "height": 20 })
}

/// Every write an agent is offered, one per handler (the creates share one; each is named).
fn cases(i: &Ids) -> Vec<Case> {
    let red = json!({ "rgb": "#FF0000" });
    let (l2, l3) = (i.id("L2"), i.id("L3"));
    vec![
        Case {
            name: "shape.rectangle",
            step: step("shape.rectangle", json!({ "parent": i.layer("L2"), "frame": frame(500.0, 500.0), "corners": 2 })),
            same: locked(l2),
            on: guarded_layer(l2),
        },
        Case {
            name: "path.add",
            step: step("path.add", json!({ "parent": i.layer("L2"), "d": "M 500 500 L 520 500 L 510 520 Z" })),
            same: locked(l2),
            on: guarded_layer(l2),
        },
        Case {
            name: "text.add",
            step: step("text.add", json!({ "parent": i.layer("L2"), "at": [500, 500], "text": "New" })),
            same: locked(l2),
            on: guarded_layer(l2),
        },
        Case {
            name: "symbol.place",
            step: step("symbol.place", json!({ "parent": i.layer("L2"), "symbol": i.symbol })),
            same: locked(l2),
            on: guarded_layer(l2),
        },
        Case {
            name: "image.place",
            step: step("image.place", json!({ "parent": i.layer("L2"), "path": "pic.png", "frame": frame(500.0, 500.0) })),
            same: locked(l2),
            on: guarded_layer(l2),
        },
        Case {
            name: "object.setProps name",
            step: step("object.setProps", json!({ "ids": [i.shape("R1")], "name": "Mine" })),
            same: renamed(i.id("R1")),
            on: i.shape("R1"),
        },
        Case {
            name: "object.setProps fills",
            step: step("object.setProps", json!({ "ids": [i.shape("R1")], "fills": [{ "color": red }] })),
            same: painted(i.id("R1")),
            on: i.shape("R1"),
        },
        Case {
            name: "object.transform",
            step: step("object.transform", json!({ "ids": [i.shape("R1")], "dx": 5, "dy": 0 })),
            same: moved(i.id("R1")),
            on: i.shape("R1"),
        },
        Case {
            name: "arrange.bringToFront",
            step: step("arrange.bringToFront", json!({ "ids": [i.shape("R1")] })),
            same: vec![("select.set", json!({ "ids": [i.id("R1")] })), ("arrange.sendToBack", json!({})), ("edit.deselectAll", json!({}))],
            on: i.shape("R1"),
        },
        Case {
            name: "object.reparent",
            step: step("object.reparent", json!({ "ids": [i.shape("R1")], "parent": i.shape("G") })),
            same: vec![("select.set", json!({ "ids": [i.id("R1")] })), ("arrange.sendToBack", json!({})), ("edit.deselectAll", json!({}))],
            on: i.shape("R1"),
        },
        Case {
            name: "arrange.group",
            step: step("arrange.group", json!({ "ids": [i.shape("R1"), i.shape("R2")] })),
            same: vec![("select.set", json!({ "ids": [i.id("R1")] })), ("arrange.sendToBack", json!({})), ("edit.deselectAll", json!({}))],
            on: i.shape("R1"),
        },
        // Moving a group moves what it holds: the conflict names its members.
        Case { name: "arrange.ungroup", step: step("arrange.ungroup", json!({ "ids": [i.shape("G")] })), same: moved(i.id("G")), on: i.shape("G0") },
        Case {
            name: "arrange.align",
            step: step("arrange.align", json!({ "ids": [i.shape("R1"), i.shape("R2")], "edge": "left" })),
            same: moved(i.id("R1")),
            on: i.shape("R1"),
        },
        Case {
            name: "arrange.distribute",
            step: step("arrange.distribute", json!({ "ids": [i.shape("R1"), i.shape("R2"), i.shape("R4")], "axis": "horizontal" })),
            same: moved(i.id("R2")),
            on: i.shape("R2"),
        },
        Case {
            name: "object.combine",
            step: step("object.combine", json!({ "ids": [i.shape("R1"), i.shape("R2")], "operation": "union" })),
            same: moved(i.id("R1")),
            on: i.shape("R1"),
        },
        Case { name: "edit.delete", step: step("edit.delete", json!({ "ids": [i.shape("R1")] })), same: renamed(i.id("R1")), on: i.shape("R1") },
        Case {
            name: "edit.duplicate",
            step: step("edit.duplicate", json!({ "ids": [i.shape("R1")], "offset": [10, 10] })),
            same: painted(i.id("R1")),
            on: i.shape("R1"),
        },
        Case {
            name: "text.setText",
            step: step("text.setText", json!({ "id": i.shape("T"), "text": "Mine" })),
            same: text_edited(i.id("T")),
            on: i.shape("T"),
        },
        Case {
            name: "text.style",
            step: step("text.style", json!({ "id": i.shape("T"), "style": { "fontSize": 20 } })),
            same: text_edited(i.id("T")),
            on: i.shape("T"),
        },
        Case {
            name: "text.paragraph",
            step: step("text.paragraph", json!({ "id": i.shape("T"), "style": { "align": "center" } })),
            same: text_edited(i.id("T")),
            on: i.shape("T"),
        },
        Case {
            name: "artboard.new",
            step: step("artboard.new", json!({ "frame": { "x": 1200, "y": 0, "width": 50, "height": 50 } })),
            same: vec![],
            on: String::new(),
        },
        Case {
            name: "artboard.setProps",
            step: step("artboard.setProps", json!({ "id": i.artboards[0], "name": "Mine" })),
            same: vec![("artboard.setProps", json!({ "id": i.artboards[0], "name": "Theirs" }))],
            on: i.artboards[0].clone(),
        },
        Case {
            name: "artboard.delete",
            step: step("artboard.delete", json!({ "id": i.artboards[1] })),
            same: vec![("artboard.setProps", json!({ "id": i.artboards[1], "name": "Theirs" }))],
            on: i.artboards[1].clone(),
        },
        Case { name: "layer.new", step: step("layer.new", json!({ "name": "Mine" })), same: vec![], on: String::new() },
        Case {
            name: "layer.new sublayer",
            step: step("layer.new", json!({ "name": "Mine", "parent": i.layer("L2") })),
            same: vec![("layer.delete", json!({ "ids": [l2] }))],
            on: guarded_layer(l2),
        },
        Case {
            name: "layer.setProps",
            step: step("layer.setProps", json!({ "ids": [i.layer("L2")], "name": "Mine" })),
            same: vec![("layer.setProps", json!({ "ids": [l2], "name": "Theirs" }))],
            on: guarded_layer(l2),
        },
        Case {
            name: "layer.move",
            step: step("layer.move", json!({ "ids": [i.layer("L3")], "before": i.layer("L2") })),
            same: vec![("node.move", json!({ "id": l3, "parent": null, "index": 0 }))],
            on: guarded_layer(l3),
        },
        Case {
            name: "layer.delete",
            step: step("layer.delete", json!({ "ids": [i.layer("L3")] })),
            same: vec![("layer.setProps", json!({ "ids": [l3], "name": "Theirs" }))],
            on: guarded_layer(l3),
        },
        Case { name: "swatch.new", step: step("swatch.new", json!({ "name": "Mine", "color": red })), same: vec![], on: String::new() },
        Case {
            name: "swatch.edit",
            step: step("swatch.edit", json!({ "id": i.swatch, "color": red })),
            same: vec![("swatch.edit", json!({ "name": "Brand", "color": { "rgb": "#00FF00" } }))],
            on: i.swatch.clone(),
        },
        Case {
            name: "swatch.delete",
            step: step("swatch.delete", json!({ "ids": [i.swatch] })),
            same: vec![("swatch.edit", json!({ "name": "Brand", "color": { "rgb": "#00FF00" } }))],
            on: i.swatch.clone(),
        },
        Case {
            name: "graphicStyle.new",
            step: step("graphicStyle.new", json!({ "id": i.shape("R1"), "name": "Mine" })),
            same: painted(i.id("R1")),
            on: i.shape("R1"),
        },
        Case {
            name: "graphicStyle.apply",
            step: step("graphicStyle.apply", json!({ "ids": [i.shape("R1")], "style": i.style })),
            same: painted(i.id("R1")),
            on: i.shape("R1"),
        },
        Case {
            name: "graphicStyle.delete",
            step: step("graphicStyle.delete", json!({ "ids": [i.style] })),
            same: vec![("graphicStyle.apply", json!({ "name": "GS", "ids": [i.id("R1")] }))],
            on: i.shape("R1"),
        },
        Case { name: "symbol.new", step: step("symbol.new", json!({ "ids": [i.shape("R1")] })), same: renamed(i.id("R1")), on: i.shape("R1") },
        Case {
            name: "symbol.breakLink",
            step: step("symbol.breakLink", json!({ "ids": [format!("shape:{}", i.instance)] })),
            same: moved(i.instance),
            on: format!("shape:{}", i.instance),
        },
        Case {
            name: "symbol.delete",
            step: step("symbol.delete", json!({ "id": i.symbol })),
            same: moved(i.instance),
            on: format!("shape:{}", i.instance),
        },
        Case {
            name: "object.clippingMask.make",
            step: step("object.clippingMask.make", json!({ "ids": [i.shape("R1"), i.shape("R2")] })),
            same: painted(i.id("R1")),
            on: i.shape("R1"),
        },
        Case {
            name: "object.clippingMask.release",
            step: step("object.clippingMask.release", json!({ "ids": [i.shape("K")] })),
            same: moved(i.id("K")),
            on: i.shape("K0"),
        },
        Case {
            name: "object.compoundPath.make",
            step: step("object.compoundPath.make", json!({ "ids": [i.shape("R1"), i.shape("R2")] })),
            same: painted(i.id("R1")),
            on: i.shape("R1"),
        },
        Case {
            name: "object.compoundPath.release",
            step: step("object.compoundPath.release", json!({ "ids": [i.shape("C")] })),
            same: painted(i.id("C")),
            on: i.shape("C"),
        },
        Case {
            name: "file.properties",
            step: step("file.properties", json!({ "set": { "title": "Mine" } })),
            same: vec![("file.properties", json!({ "set": { "title": "Theirs" } }))],
            on: "drawing".to_owned(),
        },
    ]
}

/// The base drawing, made by the agent's own commands: rectangles `R0`…`R5`, a group `G`, a text
/// `T` of two paragraphs, a compound path `C`, a clip group `K`, a symbol `Sym` with one instance,
/// the swatch `Brand`, the graphic style `GS`, two artboards, and the layers `L2` and `L3` above
/// the first.
async fn base(ws: &Workspace) -> Vec<u8> {
    ws.ok("vector_create", json!({ "path": BASE })).await;
    let mut steps = Vec::new();
    for n in 0..6 {
        let x = 20.0 + 40.0 * f64::from(n);
        steps.push(json!({ "command": "shape.rectangle", "params": { "frame": frame(x, 20.0), "name": format!("R{n}") } }));
    }
    steps.extend([
        json!({ "command": "shape.ellipse", "as": "g0", "params": { "frame": frame(20.0, 100.0), "name": "G0" } }),
        json!({ "command": "shape.ellipse", "as": "g1", "params": { "frame": frame(60.0, 100.0), "name": "G1" } }),
        json!({ "command": "arrange.group", "as": "g", "params": { "ids": ["$g0", "$g1"] } }),
        json!({ "command": "object.setProps", "params": { "ids": ["$g"], "name": "G" } }),
        json!({ "command": "text.add", "params": { "at": [20, 200], "text": "Hello\nWorld", "name": "T" } }),
        json!({ "command": "path.add", "as": "p0", "params": { "d": "M 200 100 L 260 100 L 260 160 Z" } }),
        json!({ "command": "path.add", "as": "p1", "params": { "d": "M 210 110 L 240 110 L 240 140 Z" } }),
        json!({ "command": "object.compoundPath.make", "as": "c", "params": { "ids": ["$p0", "$p1"] } }),
        json!({ "command": "object.setProps", "params": { "ids": ["$c"], "name": "C" } }),
        json!({ "command": "shape.rectangle", "as": "k0", "params": { "frame": frame(300.0, 100.0), "name": "K0" } }),
        json!({ "command": "shape.ellipse", "as": "k1", "params": { "frame": frame(305.0, 105.0) } }),
        json!({ "command": "object.clippingMask.make", "as": "k", "params": { "ids": ["$k0", "$k1"] } }),
        json!({ "command": "object.setProps", "params": { "ids": ["$k"], "name": "K" } }),
        json!({ "command": "shape.rectangle", "as": "s0", "params": { "frame": frame(400.0, 100.0) } }),
        json!({ "command": "symbol.new", "params": { "ids": ["$s0"], "name": "Sym" } }),
        json!({ "command": "swatch.new", "params": { "name": "Brand", "color": { "rgb": "#2E6FD8" }, "global": true } }),
        json!({ "command": "graphicStyle.new", "params": { "id": "$g0", "name": "GS" } }),
        json!({ "command": "artboard.new", "params": { "frame": { "x": 900, "y": 0, "width": 100, "height": 100 }, "name": "B2" } }),
        json!({ "command": "layer.new", "params": { "name": "L2" } }),
        json!({ "command": "layer.new", "params": { "name": "L3" } }),
    ]);
    ws.ok("vector_run", json!({ "path": BASE, "steps": steps })).await;
    std::fs::read(ws.dir.join(BASE)).unwrap()
}

fn png() -> Vec<u8> {
    let mut out = Vec::new();
    image::RgbaImage::from_pixel(4, 2, image::Rgba([20, 40, 60, 255]))
        .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
        .unwrap();
    out
}

#[tokio::test(flavor = "multi_thread")]
async fn each_kept_write_is_refused_after_a_change_of_what_it_reads_and_applies_beside_an_unrelated_one() {
    let ws = Workspace::new();
    std::fs::write(ws.dir.join("pic.png"), png()).unwrap();
    let base = base(&ws).await;
    let read = ws.ok("vector_inspect", json!({ "path": BASE })).await;
    let names = Ids::read(&read["details"]);
    let all = cases(&names);
    // Every write an agent is offered is a case here (undo and redo take back the agent's own).
    let mut offered: Vec<&str> =
        kition_vector_engine::agent::catalog::kept().iter().map(|k| k.id).filter(|id| !matches!(*id, "edit.undo" | "edit.redo")).collect();
    offered.extend(kition_vector_engine::agent::catalog::PASSTHROUGH);
    let creates_alike = ["shape.ellipse", "shape.polygon", "shape.star", "shape.line"];
    let kept_writes = ["arrange.bringForward", "arrange.sendBackward", "arrange.sendToBack"];
    for id in offered {
        assert!(
            all.iter().any(|case| case.step["command"] == id) || creates_alike.contains(&id) || kept_writes.contains(&id),
            "{id} has a case, or shares the handler of one"
        );
    }
    let mut failures = Vec::new();
    for (number, case) in all.iter().enumerate() {
        let command = case.step["command"].as_str().unwrap();
        // (a) Another program changes what the write reads, on the same object.
        if !case.same.is_empty() {
            let path = format!("same-{number}.kvector");
            let file = ws.dir.join(&path);
            std::fs::write(&file, &base).unwrap();
            let basis = ws.ok("vector_inspect", json!({ "path": path })).await["revision"].as_str().unwrap().to_owned();
            colleague(&file, &case.same);
            let theirs = std::fs::read(&file).unwrap();
            match ws.call("vector_run", json!({ "path": path, "basis": basis, "steps": [case.step] })).await {
                Ok(ran) => failures.push(format!("{} (a): applied over another's change of what it reads: {ran}", case.name)),
                Err(refused) if NOT_AS_CONFLICT.contains(&case.name) => {
                    if !refused["error"]["message"].as_str().is_some_and(|m| m.contains("the drawing has no layer")) {
                        failures.push(format!("{} (a): not refused naming the deleted layer: {refused}", case.name));
                    }
                }
                Err(refused) => {
                    let named = refused["conflicts"].as_array().into_iter().flatten().any(|c| c["id"].as_str() == Some(case.on.as_str()));
                    if refused["error"]["code"] != "conflict" || !named {
                        failures.push(format!("{} (a): not a conflict on {}: {refused}", case.name, case.on));
                    }
                }
            }
            if std::fs::read(&file).unwrap() != theirs {
                failures.push(format!("{} (a): the file changed", case.name));
            }
        }
        // (b) Another program renames an unrelated object.
        let path = format!("other-{number}.kvector");
        let file = ws.dir.join(&path);
        std::fs::write(&file, &base).unwrap();
        let basis = ws.ok("vector_inspect", json!({ "path": path })).await["revision"].as_str().unwrap().to_owned();
        let unrelated = names.id("R0");
        colleague(&file, &renamed(unrelated));
        let theirs = std::fs::read(&file).unwrap();
        match ws.call("vector_run", json!({ "path": path, "basis": basis, "steps": [case.step] })).await {
            Err(refused) => failures.push(format!("{} (b): refused beside an unrelated change: {refused}", case.name)),
            Ok(_) => {
                if std::fs::read(&file).unwrap() == theirs {
                    failures.push(format!("{} (b): `{command}` wrote nothing", case.name));
                }
                if name_on_disk(&file, unrelated) != "Theirs" {
                    failures.push(format!("{} (b): the other program's rename is lost", case.name));
                }
            }
        }
    }
    ws.kits.shutdown().await;
    let _ = std::fs::remove_dir_all(&ws.dir);
    assert!(failures.is_empty(), "{} of {} cases:\n{}", failures.len(), all.len(), failures.join("\n"));
}
