//! What an agent is told is so, through the kits' MCP server's tools on the `kition-vector`
//! executable:
//!
//! - A refused command names what the agent runs instead, in words that read after "use", and only
//!   commands it is offered.
//! - A frame that cannot be turned is not listed with a `rotation`.
//! - The one line on an open drawing says its artboards and their size, not the canvas around them.
//! - The guide says which files the tools open, and which only the person's editor does.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::collections::BTreeSet;
use std::path::PathBuf;

use kition_kits::tools::{self, CallOptions, KitToolError, KitToolOutput};
use kition_kits::{KitDefinition, KitManager};
use serde_json::{Value, json};

const MANIFEST: &str = include_str!("../../../kit.json");
const GUIDE: &str = include_str!("../../../agent/guide.md");

/// A folder with `Logo.kvector`, the conformance drawing, served by the tools.
struct Workspace {
    kits: KitManager,
    dir: PathBuf,
}

impl Workspace {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("kition-vector-told-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dir = std::fs::canonicalize(dir).unwrap();
        std::fs::write(dir.join("Logo.kvector"), include_bytes!("../../../conformance/basic.kvector")).unwrap();
        let kit = KitDefinition::from_manifest_text(MANIFEST).unwrap();
        let kits = KitManager::new(Some(dir.clone()), vec![(kit, Some(PathBuf::from(env!("CARGO_BIN_EXE_kition-vector"))))]);
        Self { kits, dir }
    }

    async fn call(&self, tool: &str, input: &Value) -> Result<KitToolOutput, KitToolError> {
        tools::call_as(&self.kits, tool, input, CallOptions::default(), "agent-told").await.unwrap_or_else(|| panic!("{tool} is no tool"))
    }

    async fn done(&self, tool: &str, input: Value) -> KitToolOutput {
        self.call(tool, &input).await.unwrap_or_else(|error| panic!("{tool} {input}: {}", error.structured()))
    }

    /// The message a call is refused with.
    async fn refused(&self, tool: &str, input: Value) -> String {
        match self.call(tool, &input).await {
            Ok(ran) => panic!("{tool} {input} ran: {}", ran.output),
            Err(refused) => refused.message,
        }
    }

    /// The commands the tools list.
    async fn offered(&self) -> BTreeSet<String> {
        let listed = self.done("vector_commands", json!({ "path": "Logo.kvector" })).await.output;
        listed["commands"].as_array().unwrap().iter().map(|command| command["id"].as_str().unwrap().to_owned()).collect()
    }

    /// `command` as the tools list it, in detail.
    async fn listed(&self, command: &str) -> Value {
        let found = self.done("vector_commands", json!({ "path": "Logo.kvector", "query": command, "detail": true })).await.output;
        found["commands"].as_array().unwrap().iter().find(|listed| listed["id"] == command).unwrap_or_else(|| panic!("{command} is offered")).clone()
    }

    async fn close(self) {
        self.kits.shutdown().await;
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// The command ids a text names (`layer.add`, `table.*`), not a stored field (`kind.props`), a type
/// (`kdm.Color`) nor a sentence's end.
fn named(text: &str) -> Vec<&str> {
    text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '.' || c == '*'))
        .map(|word| word.trim_end_matches('.'))
        .filter(|word| {
            word.split_once('.').is_some_and(|(space, name)| {
                space.starts_with(|c: char| c.is_ascii_lowercase()) && !name.is_empty() && !["kind", "kdm"].contains(&space)
            })
        })
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refusal_names_what_an_agent_runs_in_words_that_read_after_use() {
    let ws = Workspace::new("refusals");
    let offered = ws.offered().await;
    let runs = |command: &str| {
        command.strip_suffix(".*").map_or_else(|| offered.contains(command), |space| offered.iter().any(|id| id.starts_with(&format!("{space}."))))
    };
    let manifest: Value = serde_json::from_str(MANIFEST).unwrap();
    let mut wrong = Vec::new();
    for (key, text) in manifest["agent"]["editorOnly"].as_object().unwrap().iter().filter_map(|(key, text)| Some((key, text.as_str()?))) {
        // "use {text}": a thing to use, or "nothing: <why>"; never a sentence of its own.
        let first = text.split([' ', ':']).next().unwrap();
        if ["give", "leave", "name", "write", "an"].contains(&first) || (first == "nothing" && !text.starts_with("nothing: ")) {
            wrong.push(format!("{key}: \"use {text}\" is no phrase"));
        }
        for command in named(text).into_iter().filter(|command| !runs(command)) {
            wrong.push(format!("{key}: names {command}, which an agent is not offered"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    let refused =
        |command: &'static str| ws.refused("vector_run", json!({ "path": "Logo.kvector", "steps": [{ "command": command, "params": {} }] }));
    assert!(refused("object.maskImage").await.contains("then object.clippingMask.make {ids}"));
    assert!(refused("edit.colors.invert").await.contains("use object.setProps {ids, fills?, strokes?}"));
    assert!(refused("brush.new").await.contains("nothing: a tool of the person's editor"));
    ws.close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_frame_that_cannot_turn_is_listed_without_a_rotation() {
    let ws = Workspace::new("frames");
    let frame = json!({ "x": 0, "y": 0, "width": 40, "height": 30 });
    let mut turned = frame.clone();
    turned["rotation"] = json!(10);
    let step = |command: &str, frame: &Value| {
        let mut params = json!({ "frame": frame });
        match command {
            "text.add" => params["text"] = json!("Word"),
            "artboard.setProps" => params["id"] = json!("artboard:1"),
            _ => {}
        }
        json!({ "path": "Logo.kvector", "save": false, "steps": [{ "command": command, "params": params }] })
    };
    // Whether a frame is listed with a `rotation` is whether the command takes one.
    for (command, turns) in [
        ("artboard.new", false),
        ("artboard.setProps", false),
        ("text.add", false),
        ("shape.ellipse", true),
        ("shape.polygon", true),
        ("shape.rectangle", true),
        ("shape.star", true),
    ] {
        let listed = ws.listed(command).await["params"]["properties"]["frame"].clone();
        assert_eq!(listed["properties"].get("rotation").is_some(), turns, "{command}: {listed}");
        assert_eq!(listed["description"].as_str().unwrap().contains("rotation"), turns, "{command}: {listed}");
        assert_eq!(ws.call("vector_run", &step(command, &turned)).await.is_ok(), turns, "{command} with a rotation");
        ws.done("vector_run", step(command, &frame)).await;
    }
    ws.close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_drawing_is_summed_up_by_its_artboards() {
    let ws = Workspace::new("summary");
    ws.done("vector_create", json!({ "path": "New.kvector", "size": { "width": 1200, "height": 800 } })).await;
    let seen = ws.done("vector_inspect", json!({ "path": "New.kvector" })).await;
    assert!(seen.summary.contains("1 artboard, 1200 × 800 px"), "{}", seen.summary);
    let board = |x: u32, width: u32| json!({ "command": "artboard.new", "params": { "frame": { "x": x, "y": 0, "width": width, "height": 800 } } });
    let ran = ws.done("vector_run", json!({ "path": "New.kvector", "steps": [board(1300, 1200)] })).await;
    assert!(ran.summary.contains("2 artboards, 1200 × 800 px"), "{}", ran.summary);
    let ran = ws.done("vector_run", json!({ "path": "New.kvector", "steps": [board(2600, 800)] })).await;
    assert!(ran.summary.contains("3 artboards, 1200 × 800 px and 1 more size"), "{}", ran.summary);
    ws.close().await;
}

/// The formats the manifest only views (`.ai`, `.eps`) are the person's editor's: the tools refuse
/// such a file, naming what they open, and the guide says so rather than that they open it.
#[tokio::test(flavor = "multi_thread")]
async fn the_guide_says_which_files_the_tools_open() {
    let ws = Workspace::new("files");
    let manifest: Value = serde_json::from_str(MANIFEST).unwrap();
    let of = |role: &str| -> Vec<String> {
        let formats = manifest["formats"].as_array().unwrap().iter().filter(|format| format["role"] == role);
        formats.flat_map(|format| format["extensions"].as_array().unwrap()).map(|extension| extension.as_str().unwrap().to_owned()).collect()
    };
    let guide = GUIDE.split_whitespace().collect::<Vec<_>>().join(" ");
    let views = of("view").iter().map(|extension| format!("`.{extension}`")).collect::<Vec<_>>().join(" or ");
    assert!(guide.contains(&format!("The tools open no other file: an {views} opens only in the person's editor")), "{views}");
    for extension in of("view") {
        let path = format!("Art.{extension}");
        std::fs::write(ws.dir.join(&path), b"%!PS-Adobe-3.0 EPSF-3.0\n%%BoundingBox: 0 0 10 10\n%%EOF\n").unwrap();
        for tool in ["vector_inspect", "vector_check"] {
            let refused = ws.refused(tool, json!({ "path": path })).await;
            assert!(refused.contains("is not a vector drawing (SVG or .kvector)"), "{refused}");
        }
    }
    for extension in of("edit") {
        assert!(guide.contains(&format!("`.{extension}`")) || guide.contains(&format!("an {}", extension.to_uppercase())), "{extension}");
        let path = format!("New.{extension}");
        ws.done("vector_create", json!({ "path": path })).await;
        ws.done("vector_inspect", json!({ "path": path })).await;
    }
    ws.close().await;
}
