//! One way per thing: what an agent is offered is exactly what the kit takes, through the kits'
//! MCP server's tools on the `kition-vector` executable, as an agent calls them.
//!
//! - The guide's start section stays within 3,500 characters, and every example in the guide runs
//!   as written: each call succeeds and answers what the guide says it answers.
//! - Written forms: each command offered lists exactly the members it takes; each listed member
//!   is taken, an unlisted one is refused naming it; each member of a fill, a stroke, a gradient,
//!   a frame and a text style is taken, and an unlisted one refused.
//! - Each command and parameter `kit.json` keeps for a person (`agent.editorOnly`) is refused,
//!   naming the kept way, and is not listed; every command the kit has is either offered or kept.
//! - Read and write use one name: each object `vector_inspect` reads, its `frame`, `fills`,
//!   `strokes`, `corners`, `d` and text styles written back, reads the same.
//! - On the kit's corpus (`conformance/basic.kvector`, `examples/dusk-poster.kvector`, the editor's
//!   sample): two runs of two steps with `basis` are not refused, and a drawing saves unchanged.
//! - Ids are typed in every read, answer and diagnostic; a bare number or a layer where an object
//!   goes is refused naming the form; `on` names nothing.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::collections::BTreeSet;
use std::path::PathBuf;

use kition_kit::KitDocument;
use kition_kits::tools::{self, CallOptions, KitToolError, KitToolOutput};
use kition_kits::{KitDefinition, KitManager};
use kition_vector_kit::VectorDocument;
use serde_json::{Value, json};

const GUIDE: &str = include_str!("../../../agent/guide.md");
const MANIFEST: &str = include_str!("../../../kit.json");
const AGENT: &str = "agent-one-way";

/// The kit's own drawings: the conformance fixture, the example poster and the editor's sample.
const CORPUS: &[(&str, &[u8])] = &[
    ("basic.kvector", include_bytes!("../../../conformance/basic.kvector")),
    ("dusk-poster.kvector", include_bytes!("../../../examples/dusk-poster.kvector")),
    ("Sample.kvector", include_bytes!("../../../web/public/sample/Sample.kvector")),
];

fn kit() -> &'static KitDefinition {
    KitDefinition::from_manifest_text(MANIFEST).unwrap()
}

/// `agent.editorOnly`: each key with what an agent uses instead.
fn closed() -> Vec<(String, String)> {
    let manifest: Value = serde_json::from_str(MANIFEST).unwrap();
    manifest["agent"]["editorOnly"].as_object().unwrap().iter().map(|(key, instead)| (key.clone(), instead.as_str().unwrap().to_owned())).collect()
}

/// The commands an agent is offered.
fn offered() -> BTreeSet<String> {
    let mut all: BTreeSet<String> = kition_vector_engine::agent::catalog::kept().into_iter().map(|k| k.id.to_owned()).collect();
    all.extend(kition_vector_engine::agent::catalog::PASSTHROUGH.iter().map(|id| (*id).to_owned()));
    all
}

struct Workspace {
    kits: KitManager,
    dir: PathBuf,
}

impl Workspace {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("kition-vector-one-way-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dir = std::fs::canonicalize(dir).unwrap();
        let kits = KitManager::new(Some(dir.clone()), vec![(kit(), Some(PathBuf::from(env!("CARGO_BIN_EXE_kition-vector"))))]);
        Self { kits, dir }
    }

    fn write(&self, name: &str, bytes: &[u8]) {
        std::fs::write(self.dir.join(name), bytes).unwrap();
    }

    fn read(&self, name: &str) -> Vec<u8> {
        std::fs::read(self.dir.join(name)).unwrap()
    }

    async fn call(&self, tool: &str, input: &Value) -> Result<KitToolOutput, KitToolError> {
        tools::call_as(&self.kits, tool, input, CallOptions::default(), AGENT).await.unwrap_or_else(|| panic!("{tool} is no tool"))
    }

    async fn ok(&self, tool: &str, input: Value) -> Value {
        self.call(tool, &input).await.map(|output| output.output).unwrap_or_else(|error| panic!("{tool} {input}: {}", error.structured()))
    }

    async fn refused(&self, tool: &str, input: Value) -> String {
        match self.call(tool, &input).await {
            Ok(output) => panic!("{tool} {input} ran: {}", output.output),
            Err(error) => format!("{} {}", error.message, error.structured()),
        }
    }

    /// One `vector_run` of one step: the step's answer.
    async fn step(&self, path: &str, command: &str, params: Value) -> Value {
        let ran = self.ok("vector_run", json!({ "path": path, "steps": [{ "command": command, "params": params }] })).await;
        ran["completed"][0]["result"].clone()
    }

    async fn step_refused(&self, path: &str, command: &str, params: Value) -> String {
        self.refused("vector_run", json!({ "path": path, "steps": [{ "command": command, "params": params }] })).await
    }

    async fn inspect(&self, path: &str) -> Value {
        self.ok("vector_inspect", json!({ "path": path })).await["details"].clone()
    }

    /// The members `vector_commands` lists for `command`, or `None` when it does not list it.
    async fn listed(&self, path: &str, command: &str) -> Option<Value> {
        let answer = self.ok("vector_commands", json!({ "path": path, "query": command })).await;
        answer["commands"].as_array().unwrap().iter().find(|listed| listed["id"] == command).map(|listed| listed["params"].clone())
    }

    async fn close(self) {
        self.kits.shutdown().await;
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn members(schema: &Value) -> BTreeSet<String> {
    schema["properties"].as_object().map(|properties| properties.keys().cloned().collect()).unwrap_or_default()
}

/// Every object of a read, depth first.
fn objects(details: &Value) -> Vec<Value> {
    fn walk(node: &Value, out: &mut Vec<Value>) {
        if !node["id"].as_str().unwrap_or_default().starts_with("layer:") {
            out.push(node.clone());
        }
        for child in node["children"].as_array().into_iter().flatten() {
            walk(child, out);
        }
    }
    let mut out = Vec::new();
    for layer in details["layers"].as_array().into_iter().flatten() {
        walk(layer, &mut out);
    }
    out
}

// The guide.

fn start() -> &'static str {
    let from = GUIDE.find("<!-- agent-start -->").unwrap() + "<!-- agent-start -->".len();
    let to = GUIDE.find("<!-- /agent-start -->").unwrap();
    GUIDE[from..to].trim()
}

struct Call {
    tool: String,
    input: Value,
    answer: Option<String>,
}

/// Each `json` block of the guide that holds calls: its calls, in order.
fn examples() -> Vec<Vec<Call>> {
    fn finish(text: &mut String, calls: &mut Vec<Call>) {
        let call = std::mem::take(text);
        if call.trim().is_empty() {
            return;
        }
        let (tool, input) = call.trim().split_once(' ').unwrap_or_else(|| panic!("a call is `<tool> <input>`: {call}"));
        let input = serde_json::from_str(input).unwrap_or_else(|error| panic!("{tool}'s input is JSON ({error}): {input}"));
        calls.push(Call { tool: tool.to_owned(), input, answer: None });
    }
    let mut blocks = Vec::new();
    for block in GUIDE.split("```json").skip(1) {
        let block = block.split("```").next().unwrap();
        let (mut calls, mut text) = (Vec::new(), String::new());
        for line in block.lines() {
            if let Some(answer) = line.strip_prefix("→ ") {
                finish(&mut text, &mut calls);
                calls.last_mut().unwrap_or_else(|| panic!("an answer follows a call: {line}")).answer = Some(answer.to_owned());
            } else if line.starts_with("vector_") {
                finish(&mut text, &mut calls);
                text = line.to_owned();
            } else {
                text.push('\n');
                text.push_str(line);
            }
        }
        finish(&mut text, &mut calls);
        if !calls.is_empty() {
            blocks.push(calls);
        }
    }
    blocks
}

fn codes(diagnostics: &Value) -> Vec<String> {
    diagnostics.as_array().unwrap().iter().map(|diagnostic| diagnostic["code"].as_str().unwrap().to_owned()).collect()
}

#[test]
fn the_start_section_stays_within_its_budget() {
    let length = start().chars().count();
    assert!(length <= 3_500, "the start section is {length} characters");
    for said in ["shape:", "layer:", "frame", "fills", "strokes", "\"as\"", "vector_inspect"] {
        assert!(start().contains(said), "the start section says `{said}`");
    }
    for never in ["vector_batch", "select.", "command.batch", "\"on\""] {
        assert!(!GUIDE.contains(never), "the guide does not teach `{never}`");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn every_example_in_the_guide_runs_as_written() {
    let blocks = examples();
    assert!(blocks.len() >= 2, "the start example and the example below it: {}", blocks.len());
    assert!(blocks[0].first().is_some_and(|call| call.tool == "vector_create"), "the start example starts from a new drawing");
    for (n, calls) in blocks.iter().enumerate() {
        let ws = Workspace::new(&format!("example-{n}"));
        for call in calls {
            let got = ws.ok(&call.tool, call.input.clone()).await;
            if call.tool == "vector_run" {
                let steps = call.input["steps"].as_array().unwrap();
                assert_eq!(got["completed"].as_array().map(Vec::len), Some(steps.len()), "example {n}: every step ran: {got}");
                for (index, step) in steps.iter().enumerate() {
                    let result = &got["completed"][index]["result"];
                    if step.get("as").is_some() {
                        assert!(
                            result["id"].as_str().is_some_and(|id| id.starts_with("shape:")),
                            "example {n}: step {index} answers a typed id: {got}"
                        );
                    }
                }
            }
            let Some(said) = call.answer.as_deref() else { continue };
            let said: Value = serde_json::from_str(said).unwrap_or_else(|error| panic!("example {n}: the answer is JSON ({error}): {said}"));
            assert_eq!(codes(&got["diagnostics"]), codes(&said["diagnostics"]), "example {n}: {}: {got}", call.tool);
        }
        ws.close().await;
    }
    // An agent undoes its own last step with `edit.undo {}`.
    let ws = Workspace::new("undo");
    ws.ok("vector_create", json!({ "path": "Undo.svg" })).await;
    ws.step("Undo.svg", "shape.ellipse", json!({ "frame": { "x": 0, "y": 0, "width": 10, "height": 10 } })).await;
    ws.step("Undo.svg", "edit.undo", json!({})).await;
    assert!(objects(&ws.inspect("Undo.svg").await).is_empty(), "the ellipse is undone");
    ws.close().await;
    // The start example: a group of the card, the sun and the title.
    let ws = Workspace::new("example-start");
    for call in &blocks[0] {
        ws.ok(&call.tool, call.input.clone()).await;
    }
    let read = ws.inspect("Badge.svg").await;
    let group = &read["layers"][0]["children"][0];
    assert_eq!(group["kind"], "group", "{read}");
    let kinds: Vec<&str> = group["children"].as_array().unwrap().iter().map(|c| c["kind"].as_str().unwrap()).collect();
    assert_eq!(kinds, ["text", "path", "path"], "top first: {group}");
    assert_eq!(group["children"][1]["fills"][0]["gradient"]["kind"], "radial", "{group}");
    assert_eq!(group["children"][2]["corners"], 24.0, "{group}");
    ws.close().await;
}

// Written forms.

/// Calls that run, together giving every member each offered command lists.
fn written_calls() -> Vec<(&'static str, Value)> {
    let red = json!({ "rgb": "#FF0000" });
    vec![
        (
            "shape.rectangle",
            json!({ "parent": "layer:1", "frame": { "x": 10, "y": 10, "width": 40, "height": 30, "rotation": 15 }, "corners": { "topLeft": 1, "topRight": 2, "bottomRight": 3, "bottomLeft": 4 }, "fills": [{ "color": red }], "strokes": [], "name": "Box" }),
        ),
        (
            "shape.ellipse",
            json!({ "parent": "layer:1", "frame": { "x": 60, "y": 10, "width": 40, "height": 30 }, "fills": [], "strokes": [{ "color": red, "width": 2 }], "name": "Dot" }),
        ),
        (
            "shape.polygon",
            json!({ "parent": "layer:1", "frame": { "x": 10, "y": 60, "width": 40, "height": 40 }, "sides": 5, "fills": [], "strokes": [], "name": "Pentagon" }),
        ),
        (
            "shape.star",
            json!({ "parent": "layer:1", "frame": { "x": 60, "y": 60, "width": 40, "height": 40 }, "points": 6, "innerRadius": 0.4, "fills": [], "strokes": [], "name": "Star" }),
        ),
        (
            "shape.line",
            json!({ "parent": "layer:1", "from": [0, 0], "to": [50, 50], "fills": [], "strokes": [{ "color": red, "width": 1, "end": "arrow" }], "name": "Line" }),
        ),
        ("path.add", json!({ "parent": "layer:1", "d": "M 0 0 L 10 0 L 10 10 Z", "fills": [], "strokes": [], "name": "Tri" })),
        ("text.add", json!({ "parent": "layer:1", "at": [10, 150], "text": "Hello", "style": { "fontSize": 20 }, "name": "Greeting" })),
        ("text.add", json!({ "frame": { "x": 10, "y": 160, "width": 100, "height": 40 }, "text": "Area" })),
    ]
}

#[tokio::test(flavor = "multi_thread")]
async fn each_command_offered_lists_exactly_the_members_it_takes() {
    // Every command the kit has is offered or kept for a person.
    let doc = VectorDocument::create("Plan.kvector", 400, 300).unwrap();
    let kept: BTreeSet<String> = closed().into_iter().map(|(key, _)| key).filter(|key| !key.contains('#')).collect();
    let defaults = ["file.inspect", "file.render", "file.export"];
    for command in doc.commands() {
        assert!(
            offered().contains(&command.id) || kept.contains(&command.id) || defaults.contains(&command.id.as_str()),
            "{} is neither offered nor kept for a person",
            command.id
        );
    }
    assert!(offered().len() >= 40, "{}", offered().len());

    let ws = Workspace::new("written-forms");
    ws.ok("vector_create", json!({ "path": "Plan.svg" })).await;
    for id in offered() {
        let listed = ws.listed("Plan.svg", &id).await.unwrap_or_else(|| panic!("{id} is listed"));
        let Some(kept) = kition_vector_engine::agent::catalog::find(&id) else { continue };
        if matches!(id.as_str(), "edit.undo" | "edit.redo") {
            continue;
        }
        let want: BTreeSet<String> = kept.schema.as_object().unwrap().keys().cloned().collect();
        assert_eq!(members(&listed), want, "{id} lists exactly what it takes: {listed}");
        if !want.is_empty() {
            let refused = ws.step_refused("Plan.svg", &id, json!({ "zzz": 1 })).await;
            assert!(refused.contains("zzz"), "{id}: an unlisted member is refused by name: {refused}");
        }
    }
    // The creates, every member each lists.
    let mut used: BTreeSet<String> = BTreeSet::new();
    for (command, params) in written_calls() {
        let made = ws.step("Plan.svg", command, params.clone()).await;
        assert!(made["id"].as_str().is_some_and(|id| id.starts_with("shape:")), "{command}: {made}");
        used.extend(params.as_object().unwrap().keys().map(|k| format!("{command}.{k}")));
    }
    for command in ["shape.rectangle", "shape.ellipse", "shape.polygon", "shape.star", "shape.line", "path.add", "text.add"] {
        for member in kition_vector_engine::agent::catalog::find(command).unwrap().schema.as_object().unwrap().keys() {
            assert!(used.contains(&format!("{command}.{member}")), "{command}.{member} is written");
        }
    }
    // A fill item, a stroke item and a gradient: each member taken, an unlisted one refused.
    let read = ws.inspect("Plan.svg").await;
    let target = objects(&read).iter().find(|o| o["name"] == "Box").unwrap()["id"].as_str().unwrap().to_owned();
    ws.ok("vector_run", json!({ "path": "Plan.svg", "steps": [{ "command": "swatch.new", "as": "brand", "params": { "name": "Brand", "color": { "rgb": "#2E6FD8" }, "global": true } }] })).await;
    let swatch = ws.inspect("Plan.svg").await["swatches"].as_array().unwrap().iter().find(|s| s["name"] == "Brand").unwrap()["id"].clone();
    let gradient = json!({ "kind": "linear", "stops": [{ "position": 0, "color": { "rgb": "#000000" }, "opacity": 0.5, "midpoint": 0.4 }, { "position": 1, "color": { "rgb": "#FFFFFF" } }], "angle": 30 });
    let placed = json!({ "kind": "radial", "stops": [{ "position": 0, "color": { "rgb": "#000000" } }, { "position": 1, "color": { "rgb": "#FFFFFF" } }], "from": [10, 10], "to": [40, 30], "aspect": 0.5, "focal": [15, 12] });
    let fills = json!([
        { "color": { "cmyk": [0, 1, 1, 0] }, "opacity": 0.5, "blend": "multiply", "hidden": true },
        { "gradient": gradient },
        { "gradient": placed },
        { "swatch": swatch, "tint": 0.4 },
        { "none": true },
    ]);
    let strokes = json!([{ "color": { "gray": 0.2 }, "width": 3, "align": "outside", "cap": "round", "join": "bevel", "miterLimit": 4, "dash": [6, 3], "dashOffset": 1, "start": "dot", "end": "triangleOpen", "opacity": 0.8, "blend": "screen", "hidden": false }]);
    ws.step("Plan.svg", "object.setProps", json!({ "ids": [target], "fills": fills, "strokes": strokes })).await;
    for (member, bad) in [
        ("fills", json!([{ "color": { "rgb": "#000000" }, "width": 2 }])),
        ("fills", json!([{ "kind": "solid", "color": { "rgb": "#000000" } }])),
        ("fills", json!([{ "color": "#000000" }])),
        (
            "fills",
            json!([{ "gradient": { "stops": [{ "offset": 0, "color": { "rgb": "#000000" } }, { "offset": 1, "color": { "rgb": "#FFFFFF" } }] } }]),
        ),
        ("strokes", json!([{ "color": { "rgb": "#000000" }, "strokeWidth": 2 }])),
        ("strokes", json!([{ "color": { "rgb": "#000000" }, "cap": "butt" }])),
    ] {
        let refused = ws
            .step_refused("Plan.svg", "object.setProps", {
                let mut p = json!({ "ids": [target] });
                p[member] = bad.clone();
                p
            })
            .await;
        assert!(refused.contains("is not a member") || refused.contains("one of") || refused.contains("kdm.Color"), "{member} {bad}: {refused}");
    }
    // A frame and a text style: an unlisted member is refused naming the form.
    let refused = ws
        .step_refused("Plan.svg", "object.transform", json!({ "ids": [target], "frame": { "x": 1, "y": 1, "width": 4, "height": 4, "w": 4 } }))
        .await;
    assert!(refused.contains("`frame.w`"), "{refused}");
    let text = objects(&ws.inspect("Plan.svg").await).iter().find(|o| o["name"] == "Greeting").unwrap()["id"].as_str().unwrap().to_owned();
    ws.step(
        "Plan.svg",
        "text.style",
        json!({ "id": text, "range": { "start": 1, "end": 3 }, "style": { "fontFamily": "Inter", "fontStyle": "Bold", "fontSize": 18, "leading": 22, "tracking": 50, "fill": { "color": red() }, "stroke": { "color": red() }, "strokeWidth": 1, "underline": true, "strikethrough": false } }),
    )
    .await;
    let refused = ws.step_refused("Plan.svg", "text.style", json!({ "id": text, "style": { "color": red() } })).await;
    assert!(refused.contains("`style.color` is not a member"), "{refused}");
    ws.close().await;
}

fn red() -> Value {
    json!({ "rgb": "#FF0000" })
}

#[tokio::test(flavor = "multi_thread")]
async fn each_command_kept_for_a_person_is_refused_naming_the_kept_way() {
    let ws = Workspace::new("closed");
    ws.ok("vector_create", json!({ "path": "Plan.svg" })).await;
    let before = ws.read("Plan.svg");
    let closed = closed();
    assert!(closed.len() > 600, "{}", closed.len());
    for (key, instead) in &closed {
        let (command, params) = match key.split_once('#') {
            Some((command, param)) => (command.to_owned(), Value::Object([(param.to_owned(), json!("x"))].into_iter().collect())),
            None => (key.clone(), json!({})),
        };
        let refused = ws.step_refused("Plan.svg", &command, params).await;
        assert!(refused.contains(instead.as_str()), "{key}: the refusal names `{instead}`: {refused}");
        let listed = ws.listed("Plan.svg", &command).await;
        match key.split_once('#') {
            None => assert!(listed.is_none(), "{key} is not listed: {listed:?}"),
            Some((_, param)) => assert!(!listed.is_some_and(|l| members(&l).contains(param)), "{key} is not listed"),
        }
    }
    assert_eq!(ws.read("Plan.svg"), before, "nothing ran");
    ws.close().await;
}

/// A blend mode is a word of the shared `kdm.BlendMode`, of the subset the kit draws: `kit.json`
/// declares that subset (`agent.values`) in the kit's order, and a shared word outside it is
/// refused naming every word the kit takes.
#[tokio::test(flavor = "multi_thread")]
async fn a_blend_mode_outside_the_kits_subset_is_refused_naming_its_words() {
    let words = kition_vector_engine::agent::paint::blend_words();
    let manifest: Value = serde_json::from_str(MANIFEST).unwrap();
    let declared: Vec<&str> = manifest["agent"]["values"]["kdm.BlendMode"].as_array().unwrap().iter().map(|w| w.as_str().unwrap()).collect();
    assert_eq!(declared, words, "kit.json declares the words the kit draws, in its order");
    let shared = kition_kit::kdm::words::BLEND_MODES;
    assert!(words.iter().all(|w| shared.contains(w)), "every word the kit draws is a word of kdm.BlendMode");
    let outside = shared.iter().copied().find(|w| !words.contains(w)).unwrap();

    let ws = Workspace::new("blend");
    ws.ok("vector_create", json!({ "path": "Plan.svg" })).await;
    let made = ws
        .step(
            "Plan.svg",
            "shape.rectangle",
            json!({ "parent": "layer:1", "frame": { "x": 10, "y": 10, "width": 40, "height": 30 }, "fills": [{ "color": red() }], "strokes": [] }),
        )
        .await;
    let target = made["id"].as_str().unwrap().to_owned();
    let before = ws.read("Plan.svg");
    let listed = words.join(", ");
    for params in [json!({ "ids": [target], "blend": outside }), json!({ "ids": [target], "fills": [{ "color": red(), "blend": outside }] })] {
        let refused = ws.step_refused("Plan.svg", "object.setProps", params.clone()).await;
        assert!(refused.contains(outside) && refused.contains(&listed), "{params}: {refused}");
    }
    assert_eq!(ws.read("Plan.svg"), before, "nothing ran");
    for word in &words {
        ws.step("Plan.svg", "object.setProps", json!({ "ids": [target], "blend": word })).await;
    }
    ws.close().await;
}

// Ids.

#[tokio::test(flavor = "multi_thread")]
async fn ids_are_typed_everywhere_and_nothing_else_names_an_object() {
    let ws = Workspace::new("ids");
    ws.write("basic.kvector", CORPUS[0].1);
    let read = ws.inspect("basic.kvector").await;
    assert!(read["layers"][0]["id"].as_str().unwrap().starts_with("layer:"), "{read}");
    assert!(read["artboards"][0]["id"].as_str().unwrap().starts_with("artboard:"), "{read}");
    for keyless in ["selection", "selectionFrame", "currentLayer", "tool", "paint", "typing", "view"] {
        assert!(read.get(keyless).is_none(), "no editor state `{keyless}`: {read}");
    }
    let first = objects(&read)[0]["id"].as_str().unwrap().to_owned();
    let number: u64 = first.trim_start_matches("shape:").parse().unwrap();
    for (given, says) in [
        (json!([number]), "`shape:…`"),
        (json!([number.to_string()]), "`shape:…`"),
        (json!(["layer:1"]), "a layer"),
        (json!(["shape:99999"]), "no object"),
    ] {
        let refused = ws.step_refused("basic.kvector", "edit.delete", json!({ "ids": given })).await;
        assert!(refused.contains(says), "{given}: {refused}");
    }
    let refused = ws.step_refused("basic.kvector", "edit.delete", json!({})).await;
    assert!(refused.contains("`ids` is required"), "no selection stands in: {refused}");
    let refused = ws
        .refused(
            "vector_run",
            json!({ "path": "basic.kvector", "steps": [{ "command": "edit.delete", "on": [first], "params": { "ids": [first] } }] }),
        )
        .await;
    assert!(refused.contains("ids"), "`on` names nothing: {refused}");
    // A diagnostic and its fix name objects as the commands take them.
    ws.write("group.kvector", include_bytes!("../../../conformance/check-empty-group.kvector"));
    let checked = ws.ok("vector_check", json!({ "path": "group.kvector" })).await;
    let found = checked["diagnostics"].as_array().unwrap().iter().find(|d| d["code"] == "vector.empty-group").unwrap().clone();
    assert!(found["target"]["objectId"].as_str().unwrap().starts_with("shape:"), "{found}");
    ws.step("group.kvector", found["fix"]["command"].as_str().unwrap(), found["fix"]["params"].clone()).await;
    ws.close().await;
}

// Read and write.

#[tokio::test(flavor = "multi_thread")]
async fn each_object_read_written_back_reads_the_same() {
    let ws = Workspace::new("read-write");
    ws.ok("vector_create", json!({ "path": "Plan.svg" })).await;
    for (command, params) in written_calls() {
        ws.step("Plan.svg", command, params).await;
    }
    let first = objects(&ws.inspect("Plan.svg").await).iter().find(|o| o["name"] == "Box").unwrap()["id"].as_str().unwrap().to_owned();
    ws.step(
        "Plan.svg",
        "object.setProps",
        json!({ "ids": [first], "opacity": 0.5, "blend": "multiply", "fills": [{ "gradient": { "kind": "linear", "stops": [{ "position": 0, "color": { "rgb": "#000000" } }, { "position": 1, "color": { "rgb": "#FFFFFF" } }], "angle": 45 } }, { "color": red(), "opacity": 0.5 }], "strokes": [{ "color": red(), "width": 2, "dash": [4, 2], "cap": "round" }, { "none": true, "width": 1 }] }),
    )
    .await;
    let read = ws.inspect("Plan.svg").await;
    for object in objects(&read) {
        let id = object["id"].as_str().unwrap();
        let mut props = json!({ "ids": [id], "fills": object.get("fills").cloned().unwrap_or(json!([])), "strokes": object.get("strokes").cloned().unwrap_or(json!([])) });
        if let Some(corners) = object.get("corners") {
            props["corners"] = corners.clone();
        }
        for member in ["opacity", "blend", "name"] {
            if let Some(v) = object.get(member) {
                props[member] = v.clone();
            }
        }
        if object["kind"] == "path" && object.get("shape").is_none() {
            props["d"] = object["d"].clone();
        }
        ws.step("Plan.svg", "object.setProps", props).await;
        ws.step("Plan.svg", "object.transform", json!({ "ids": [id], "frame": object["frame"] })).await;
        for run in object["runs"].as_array().into_iter().flatten() {
            ws.step("Plan.svg", "text.style", json!({ "id": id, "range": run["range"], "style": run["style"] })).await;
        }
    }
    let again = ws.inspect("Plan.svg").await;
    let round = |v: &Value| -> Value {
        // A turned shape rebuilt from its frame reads back to a thousandth of a px.
        let text = v.to_string();
        let mut out = String::new();
        for (i, part) in text.split('.').enumerate() {
            if i > 0 {
                out.push('.');
                let digits: String = part.chars().take_while(char::is_ascii_digit).collect();
                out.push_str(&digits.chars().take(3).collect::<String>());
                out.push_str(&part[digits.len()..]);
            } else {
                out.push_str(part);
            }
        }
        serde_json::from_str(&out).unwrap_or(v.clone())
    };
    assert_eq!(round(&json!(objects(&again))), round(&json!(objects(&read))), "every object reads the same");
    ws.close().await;
}

// The corpus.

#[tokio::test(flavor = "multi_thread")]
async fn two_runs_of_two_steps_with_basis_are_not_refused_on_the_corpus() {
    let ws = Workspace::new("basis");
    for (name, bytes) in CORPUS {
        ws.write(name, bytes);
        let read = ws.ok("vector_inspect", json!({ "path": name })).await;
        let revision = read["revision"].as_str().unwrap_or_else(|| panic!("{name}: a revision: {read}")).to_owned();
        let all = objects(&read["details"]);
        let (a, b) = (all[0]["id"].as_str().unwrap().to_owned(), all[all.len() - 1]["id"].as_str().unwrap().to_owned());
        let ran = ws
            .ok(
                "vector_run",
                json!({ "path": name, "basis": revision, "steps": [
                    { "command": "object.transform", "params": { "ids": [a], "dx": 5, "dy": 5 } },
                    { "command": "shape.rectangle", "params": { "frame": { "x": 10, "y": 10, "width": 20, "height": 20 }, "fills": [{ "color": red() }] } },
                ] }),
            )
            .await;
        let revision = ran["revision"].as_str().unwrap_or_else(|| panic!("{name}: a revision: {ran}")).to_owned();
        ws.ok(
            "vector_run",
            json!({ "path": name, "basis": revision, "steps": [
                { "command": "object.setProps", "params": { "ids": [b], "name": "Checked" } },
                { "command": "arrange.bringToFront", "params": { "ids": [b] } },
            ] }),
        )
        .await;
    }
    ws.close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_drawing_saves_unchanged_and_keeps_its_ids() {
    for (name, bytes) in CORPUS {
        let doc = VectorDocument::open(name, bytes).unwrap();
        assert_eq!(doc.save(Some(name)).unwrap(), *bytes, "{name}: opened and saved, the same bytes");
    }
    let ws = Workspace::new("save-unchanged");
    for (name, bytes) in CORPUS {
        ws.write(name, bytes);
        let before = ws.inspect(name).await;
        let first = objects(&before)[0].clone();
        // A name written as it was read: nothing changes, so nothing is written.
        let mut props = json!({ "ids": [first["id"]] });
        if let Some(n) = first.get("name") {
            props["name"] = n.clone();
        }
        ws.step(name, "object.setProps", props).await;
        let after = ws.inspect(name).await;
        let ids = |read: &Value| objects(read).iter().map(|o| o["id"].clone()).collect::<Vec<_>>();
        assert_eq!(ids(&after), ids(&before), "{name}: the same ids");
        let reopened = VectorDocument::open(name, &ws.read(name)).unwrap();
        assert_eq!(reopened.save(Some(name)).unwrap(), ws.read(name), "{name}: what was saved saves unchanged");
    }
    ws.close().await;
}

// A picture by path, and paragraphs.

fn png(width: u32, height: u32) -> Vec<u8> {
    let mut out = Vec::new();
    image::RgbaImage::from_pixel(width, height, image::Rgba([200, 40, 60, 255]))
        .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
        .unwrap();
    out
}

#[tokio::test(flavor = "multi_thread")]
async fn a_picture_is_placed_from_a_workspace_file_in_the_members_image_place_lists() {
    let ws = Workspace::new("picture");
    ws.ok("vector_create", json!({ "path": "Plan.svg" })).await;
    std::fs::create_dir_all(ws.dir.join("pics")).unwrap();
    ws.write("pics/logo.png", &png(40, 20));
    ws.write("notes.txt", b"not a picture");
    ws.write("fake.png", b"not a picture either");
    let frame = json!({ "x": 10, "y": 20, "width": 80, "height": 40, "rotation": 30 });
    let placed = ws.step("Plan.svg", "image.place", json!({ "path": "pics/logo.png", "parent": "layer:1", "frame": frame, "name": "Logo" })).await;
    let id = placed["id"].as_str().unwrap_or_else(|| panic!("{placed}")).to_owned();
    assert!(id.starts_with("shape:"), "{placed}");
    let read = ws.inspect("Plan.svg").await;
    let image = objects(&read).into_iter().find(|o| o["id"] == id.as_str()).unwrap();
    assert_eq!((image["kind"].as_str(), image["name"].as_str()), (Some("image"), Some("Logo")), "{image}");
    for (member, want) in [("x", 10.0), ("y", 20.0), ("width", 80.0), ("height", 40.0), ("rotation", 30.0)] {
        let got = image["frame"][member].as_f64().unwrap_or_default();
        assert!((got - want).abs() < 1e-3, "frame.{member}: {image}");
    }
    // Left out: its own size; the top layer.
    let natural = ws.step("Plan.svg", "image.place", json!({ "path": "pics/logo.png" })).await;
    let natural = objects(&ws.inspect("Plan.svg").await).into_iter().find(|o| o["id"] == natural["id"]).unwrap();
    assert!(natural["frame"]["width"].as_f64().unwrap() > 0.0 && natural.get("name").is_none(), "{natural}");
    // The image reads and writes as every object does.
    ws.step("Plan.svg", "object.transform", json!({ "ids": [id], "frame": image["frame"] })).await;
    assert_eq!(objects(&ws.inspect("Plan.svg").await).into_iter().find(|o| o["id"] == id.as_str()).unwrap()["frame"], image["frame"]);
    // What it does not take, refused before anything is written.
    let before = ws.read("Plan.svg");
    for (params, says) in [
        (json!({ "path": "notes.txt" }), ".png"),
        (json!({ "path": "fake.png" }), "not an image"),
        (json!({ "path": "../outside.png" }), "workspace"),
        (json!({ "path": "pics/missing.png" }), "missing.png"),
        (json!({ "path": "pics/logo.png", "zzz": 1 }), "zzz"),
        (json!({ "path": "pics/logo.png", "frame": { "x": 0, "y": 0, "width": 4, "height": 4, "w": 4 } }), "`frame.w`"),
        (json!({ "path": "pics/logo.png", "parent": "shape:99999" }), "parent"),
        (json!({}), "path"),
    ] {
        let refused = ws.step_refused("Plan.svg", "image.place", params.clone()).await;
        assert!(refused.contains(says), "{params}: {refused}");
    }
    assert_eq!(ws.read("Plan.svg"), before, "nothing written");
    ws.close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn paragraphs_take_their_alignment_and_indents_and_read_back_as_written() {
    let ws = Workspace::new("paragraphs");
    ws.ok("vector_create", json!({ "path": "Plan.svg" })).await;
    let id = ws.step("Plan.svg", "text.add", json!({ "frame": { "x": 10, "y": 10, "width": 200, "height": 120 }, "text": "One\nTwo\nThree" })).await
        ["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let text = |read: &Value| objects(read).into_iter().find(|o| o["id"] == id.as_str()).unwrap();
    let start = text(&ws.inspect("Plan.svg").await);
    let ranges: Vec<Value> = start["paragraphs"].as_array().unwrap().iter().map(|p| p["range"].clone()).collect();
    assert_eq!(
        ranges,
        [json!({ "start": 0, "end": 3 }), json!({ "start": 4, "end": 7 }), json!({ "start": 8, "end": 13 })],
        "one paragraph between line breaks: {start}"
    );
    // Every member, on the second paragraph only.
    let style = json!({ "align": "justify", "alignLast": "center", "indentLeft": 10.0, "indentRight": 5.0, "indentFirstLine": -8.0 });
    ws.step("Plan.svg", "text.paragraph", json!({ "id": id, "range": { "start": 5, "end": 5 }, "style": style })).await;
    let read = text(&ws.inspect("Plan.svg").await);
    assert_eq!(read["paragraphs"][1]["style"], style, "{read}");
    assert_eq!(read["paragraphs"][0]["style"], start["paragraphs"][0]["style"], "the first stays: {read}");
    assert_eq!(read["paragraphs"][2]["style"], start["paragraphs"][2]["style"], "the last stays: {read}");
    // A member left out keeps its value; no range: every paragraph.
    ws.step("Plan.svg", "text.paragraph", json!({ "id": id, "style": { "align": "right" } })).await;
    let read = text(&ws.inspect("Plan.svg").await);
    for paragraph in read["paragraphs"].as_array().unwrap() {
        assert_eq!(paragraph["style"]["align"], "right", "{read}");
    }
    assert_eq!(read["paragraphs"][1]["style"]["indentLeft"], 10.0, "{read}");
    // Each one read, written back, reads the same.
    for paragraph in read["paragraphs"].as_array().unwrap() {
        ws.step("Plan.svg", "text.paragraph", json!({ "id": id, "range": paragraph["range"], "style": paragraph["style"] })).await;
    }
    assert_eq!(text(&ws.inspect("Plan.svg").await)["paragraphs"], read["paragraphs"]);
    // What it does not take.
    let before = ws.read("Plan.svg");
    for (params, says) in [
        (json!({ "id": id, "style": { "spaceBefore": 4 } }), "`style.spaceBefore` is not a member"),
        (json!({ "id": id, "style": { "align": "middle" } }), "`style.align`"),
        (json!({ "id": id, "style": { "align": "left", "alignLast": "center" } }), "`style.alignLast`"),
        (json!({ "id": id, "style": { "indentLeft": "10" } }), "`style.indentLeft`"),
        (json!({ "id": id, "range": { "start": 0, "end": 99 }, "style": { "align": "left" } }), "`range`"),
        (json!({ "id": id }), "`style`"),
    ] {
        let refused = ws.step_refused("Plan.svg", "text.paragraph", params.clone()).await;
        assert!(refused.contains(says), "{params}: {refused}");
    }
    assert_eq!(ws.read("Plan.svg"), before, "nothing written");
    ws.close().await;
}
