//! The comments of an `.svg` live beside it (its `kit.json` names `.svg` a comments `home`: the
//! format has no place for them). Through the real `kition-vector` process with a workspace, as
//! `kition mcp` runs it, a thread written in one session is kept in the workspace's document data
//! when the drawing is saved (`model.state`: no entry was stored yet) and is back in the next
//! session's drawing (`model.reconcileComments`); before, both were unserved and the thread was
//! lost when the session ended.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::path::{Path, PathBuf};

use kition_kits::{Caller, KitDefinition, KitManager};
use serde_json::{Map, Value, json};

const FILE: &str = "Plan.svg";

fn kits(dir: &Path) -> KitManager {
    let kit = KitDefinition::from_manifest_text(include_str!("../../../kit.json")).unwrap();
    KitManager::new(Some(dir.to_path_buf()), vec![(kit, Some(PathBuf::from(env!("CARGO_BIN_EXE_kition-vector"))))])
}

fn params(value: Value) -> Map<String, Value> {
    value.as_object().cloned().unwrap_or_default()
}

/// The comments parts stored under `dir`.
fn parts(dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            found.extend(parts(&path));
        } else if path.file_name().is_some_and(|name| name == "comments.json") {
            found.push(path);
        }
    }
    found
}

async fn bodies(kits: &KitManager) -> Vec<String> {
    let view = kits.open(Caller::User, FILE).await.unwrap();
    let listed = kits.execute(Caller::User, view.kit_id, &view.document_id, "comment.list", Map::new()).await.unwrap().result.unwrap();
    listed["threads"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|thread| thread["comments"].as_array().cloned().unwrap_or_default())
        .filter_map(|comment| comment["body"].as_str().map(str::to_owned))
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_thread_on_an_svg_outlives_the_headless_session() {
    let dir = std::env::temp_dir().join(format!("kition-vector-document-data-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let dir = std::fs::canonicalize(dir).unwrap();
    std::fs::write(dir.join(FILE), r#"<svg xmlns="http://www.w3.org/2000/svg" width="400" height="300"></svg>"#).unwrap();

    let first = kits(&dir);
    let view = first.open(Caller::User, FILE).await.unwrap();
    let rect = first
        .execute(Caller::User, view.kit_id, &view.document_id, "shape.rectangle", params(json!({"x": 20, "y": 20, "width": 80, "height": 50})))
        .await
        .unwrap()
        .result
        .unwrap()["id"]
        .as_u64()
        .unwrap();
    let thread = json!({"anchor": {"ids": [format!("shape:{rect}")]}, "body": "Keep the margin."});
    first.execute(Caller::User, view.kit_id, &view.document_id, "comment.add", params(thread)).await.unwrap();
    first.save(Caller::User, view.kit_id, &view.document_id).await.unwrap();
    first.shutdown().await;
    assert!(!std::fs::read_to_string(dir.join(FILE)).unwrap().contains("Keep the margin."), "an SVG holds no comments");
    let stored = parts(&dir.join(".kition"));
    assert_eq!(stored.len(), 1, "the save keeps the comments part beside the drawing: {stored:?}");
    let part: Value = serde_json::from_slice(&std::fs::read(&stored[0]).unwrap()).unwrap();
    assert_eq!(part["role"], "home", "{part}");

    let second = kits(&dir);
    assert_eq!(bodies(&second).await, ["Keep the margin."], "the next session's drawing has the thread back");
    second.shutdown().await;
    let _ = std::fs::remove_dir_all(dir);
}
