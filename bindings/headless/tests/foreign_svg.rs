//! An SVG another program made, through the kits' MCP server's tools on the `kition-vector`
//! executable: it is read, checked and exported, and no step changes it, because Vector does not
//! write over it. A run that writes is refused at its first write, before it changes anything,
//! and says what to do (regressions/issue-foreign-svg-agent-write).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::path::PathBuf;

use kition_kits::tools::{self, CallOptions};
use kition_kits::{KitDefinition, KitManager};
use serde_json::{Value, json};

const FOREIGN: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="100"><rect id="card" x="10" y="10" width="80" height="60" fill="#1e3a5f"/></svg>"##;

struct Workspace {
    kits: KitManager,
    dir: PathBuf,
}

impl Workspace {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("kition-vector-foreign-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dir = std::fs::canonicalize(dir).unwrap();
        std::fs::write(dir.join("Logo.svg"), FOREIGN).unwrap();
        let kit = KitDefinition::from_manifest_text(include_str!("../../../kit.json")).unwrap();
        let kits = KitManager::new(Some(dir.clone()), vec![(kit, Some(PathBuf::from(env!("CARGO_BIN_EXE_kition-vector"))))]);
        Self { kits, dir }
    }

    async fn call(&self, tool: &str, input: Value) -> Result<Value, Value> {
        let answer = tools::call_as(&self.kits, tool, &input, CallOptions::default(), "agent-foreign").await;
        answer.unwrap_or_else(|| panic!("{tool} is no tool")).map(|output| output.output).map_err(|error| error.structured())
    }

    async fn ok(&self, tool: &str, input: Value) -> Value {
        self.call(tool, input.clone()).await.unwrap_or_else(|error| panic!("{tool} {input}: {error}"))
    }

    fn files(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(&self.dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|name| !name.starts_with('.'))
            .collect();
        names.sort();
        names
    }

    async fn close(self) {
        self.kits.shutdown().await;
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn square(x: f64) -> Value {
    json!({ "command": "shape.rectangle", "params": { "frame": { "x": x, "y": 5, "width": 10, "height": 10 } } })
}

#[tokio::test(flavor = "multi_thread")]
async fn a_write_to_another_programs_svg_is_refused_at_its_first_step() {
    let ws = Workspace::new("write");
    let read = ws.ok("vector_inspect", json!({ "path": "Logo.svg" })).await;
    let card = read["details"]["layers"][0]["children"][0]["id"].clone();
    assert!(card.is_string(), "{read}");
    for steps in [
        json!([square(5.0), square(25.0)]),
        json!([{ "command": "object.setProps", "params": { "ids": [card], "opacity": 0.5 } }]),
        // A read before the write runs; the write does not.
        json!([{ "command": "file.properties", "params": {} }, square(5.0)]),
    ] {
        let refused = ws.call("vector_run", json!({ "path": "Logo.svg", "steps": steps })).await.expect_err("Vector does not write over it");
        let text = refused.to_string();
        assert!(text.contains("another program"), "says why: {text}");
        assert!(text.contains(".kvector"), "says what to do: {text}");
        assert!(!text.contains("is an export"), "refused before the save: {text}");
        let writes = steps.as_array().unwrap().iter().position(|step| step["command"] != "file.properties").unwrap();
        assert_eq!(refused["error"]["index"], json!(writes), "at the first write: {text}");
    }
    assert_eq!(std::fs::read_to_string(ws.dir.join("Logo.svg")).unwrap(), FOREIGN);
    assert_eq!(ws.files(), ["Logo.svg"]);
    let again = ws.ok("vector_inspect", json!({ "path": "Logo.svg" })).await;
    assert_eq!(again["details"], read["details"], "nothing ran");
    ws.close().await;
}

/// What only reads goes on: the check, and a run whose steps change nothing.
#[tokio::test(flavor = "multi_thread")]
async fn another_programs_svg_is_read_and_exported() {
    let ws = Workspace::new("read");
    ws.ok("vector_check", json!({ "path": "Logo.svg" })).await;
    ws.ok("vector_run", json!({ "path": "Logo.svg", "steps": [{ "command": "file.properties", "params": {} }] })).await;
    ws.ok("vector_export", json!({ "path": "Logo.svg", "to": "Logo.png" })).await;
    assert_eq!(std::fs::read_to_string(ws.dir.join("Logo.svg")).unwrap(), FOREIGN);
    ws.close().await;
}

/// A drawing made in Vector as an SVG carries its editing data: it is written as before.
#[tokio::test(flavor = "multi_thread")]
async fn an_svg_made_here_is_written() {
    let ws = Workspace::new("own");
    ws.ok("vector_create", json!({ "path": "Badge.svg" })).await;
    ws.ok("vector_run", json!({ "path": "Badge.svg", "steps": [square(5.0)] })).await;
    let read = ws.ok("vector_inspect", json!({ "path": "Badge.svg" })).await;
    assert_eq!(read["details"]["layers"][0]["children"].as_array().unwrap().len(), 1, "{read}");
    ws.close().await;
}

/// An SVG made here and then changed by another program opens as the art it shows, without the
/// drawing it carries: the agent that reads it is told (regressions/issue-editing-data-unused-told).
#[tokio::test(flavor = "multi_thread")]
async fn a_read_says_that_the_editing_data_was_not_used() {
    let ws = Workspace::new("unused");
    ws.ok("vector_create", json!({ "path": "Badge.svg" })).await;
    ws.ok("vector_run", json!({ "path": "Badge.svg", "steps": [square(5.0)] })).await;
    let whole = ws.ok("vector_inspect", json!({ "path": "Badge.svg" })).await;
    assert_eq!(whole["details"].get("warnings"), None, "{whole}");
    let file = std::fs::read_to_string(ws.dir.join("Badge.svg")).unwrap();
    let changed = file.replacen("</svg>", "<rect x=\"100\" y=\"10\" width=\"20\" height=\"20\"/></svg>", 1);
    assert_ne!(changed, file);
    std::fs::write(ws.dir.join("Changed.svg"), changed).unwrap();
    let read = ws.ok("vector_inspect", json!({ "path": "Changed.svg" })).await;
    let warnings = read["details"]["warnings"].as_array().unwrap_or_else(|| panic!("says nothing: {read}"));
    assert!(warnings.iter().any(|text| text.as_str().unwrap().contains("changed in another app")), "{read}");
    ws.close().await;
}
