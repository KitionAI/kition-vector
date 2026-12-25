//! `kition-vector` draws with the fonts the kit brings (KHP A39), as its editor does, with no environment
//! variable naming a font folder. They are files the kit's lock lists, beside the executable or in the
//! machine's folder for all kits; the executable holds the one face every engine has compiled in and
//! no other. (Chinese, Japanese and Korean type: tests/cjk_text.rs.)

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::path::{Path, PathBuf};

use kition_kits::tools::{self, CallOptions};
use kition_kits::{KitDefinition, KitManager};
use serde_json::{Value, json};

const PROGRAM: &str = env!("CARGO_BIN_EXE_kition-vector");

/// The face compiled in: what type is drawn with before a file came.
const COMPILED_IN: &str = "fonts/source-sans-3/SourceSans3-Regular.ttf";

async fn call(kits: &KitManager, tool: &str, input: Value) -> Value {
    let answer = tools::call_as(kits, tool, &input, CallOptions::default(), "agent-fonts").await.unwrap_or_else(|| panic!("{tool} is no tool"));
    answer.map(|output| output.output).unwrap_or_else(|error| panic!("{tool} {input}: {}", error.structured()))
}

/// The PNG `kition-vector` exports of a drawing that says `text` in `family`, and the diagnostics of its
/// check; a kit's process is started with an empty environment.
async fn exported(kits: &KitManager, dir: &Path, name: &str, family: &str, text: &str) -> (Vec<u8>, Value) {
    let (drawing, picture) = (format!("{name}.kvector"), format!("{name}.png"));
    call(kits, "vector_create", json!({ "path": drawing })).await;
    let step = json!({ "command": "text.add", "params": { "at": [40, 200], "text": text, "style": { "fontSize": 90, "fontFamily": family } } });
    call(kits, "vector_run", json!({ "path": drawing, "steps": [step] })).await;
    call(kits, "vector_export", json!({ "path": drawing, "to": picture })).await;
    let found = call(kits, "vector_check", json!({ "path": drawing })).await;
    (std::fs::read(dir.join(picture)).unwrap(), found["diagnostics"].clone())
}

#[tokio::test(flavor = "multi_thread")]
async fn type_is_drawn_with_the_kits_fonts_without_an_environment_variable() {
    let root = std::env::temp_dir().join(format!("kition-vector-fonts-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let root = std::fs::canonicalize(root).unwrap();
    let kit = KitDefinition::from_manifest_text(include_str!("../../../kit.json")).unwrap();
    let kits = KitManager::new(Some(root.clone()), vec![(kit, Some(PathBuf::from(PROGRAM)))]);
    // A family of the editor's font menu draws in its own face, and Arabic text in a face that has it.
    let (sans, _) = exported(&kits, &root, "sans", "Source Sans 3", "Harvest").await;
    for (name, family, text) in [("lora", "Lora", "Harvest"), ("mincho", "BIZ UDMincho", "Harvest"), ("arabic", "Source Sans 3", "سلام")] {
        let (picture, diagnostics) = exported(&kits, &root, name, family, text).await;
        assert!(picture != sans, "{name} is drawn in the face compiled in");
        assert!(diagnostics.as_array().unwrap().iter().all(|one| one["code"] != "vector.missing-glyphs"), "{name}: {diagnostics}");
    }
    kits.shutdown().await;
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn the_executable_holds_no_font_but_the_one_compiled_in() {
    let program = std::fs::read(PROGRAM).unwrap();
    let files = kition_resources::RepositoryFiles::of(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")).unwrap();
    for path in files.paths() {
        let font = files.read(path).unwrap();
        // A stretch from its middle, where outlines are: no other file has the same.
        let part = &font[font.len() / 2..font.len() / 2 + 64];
        let held = program.windows(part.len()).any(|window| window == part);
        assert_eq!(held, path == COMPILED_IN, "{path}");
    }
}
