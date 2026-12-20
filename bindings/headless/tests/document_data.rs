//! The comments of an `.svg` live beside it (its `kit.json` names `.svg` a comments `home`: the
//! format has no place for them). The person's editor writes them and the workspace's document
//! data keeps them; the headless `kition-vector` process, as `kition mcp` runs it, serves the
//! agent's face, which offers no comment command yet (`kit.json` `agent.editorOnly`) and saves no
//! `.svg` (an export). What it serves is the document data (`with_comment_members`): the host
//! brings the stored comments part into the drawing it opens from the file
//! (`model.reconcileComments`), and reads the drawing's KDM state to store with the part
//! (`model.state`). Before, neither was served: the host held the part for the session.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::path::PathBuf;
use std::time::Duration;

use kition_kit::KitDocument;
use kition_kit::kdm::comments_part::{CommentsRole, KitionComments};
use kition_kit::session::sha256_hex;
use kition_kit_host::{HeadlessKit, LaunchOptions};
use kition_vector_kit::VectorDocument;
use serde_json::{Value, json};

const FILE: &str = "Plan.svg";
const LIMIT: Duration = Duration::from_secs(30);

fn workspace() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("kition-vector-document-data-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::canonicalize(dir).unwrap()
}

/// An empty drawing as another program wrote it (no editing data), and the comments part the
/// person's editor keeps beside it once the person wrote a thread at a point of its artboard.
fn drawn() -> (Vec<u8>, Value) {
    let bytes = br#"<svg xmlns="http://www.w3.org/2000/svg" width="400" height="300"></svg>"#.to_vec();
    let mut doc = VectorDocument::open(FILE, &bytes).unwrap();
    let anchor = json!({"page": "artboard:1", "point": {"x": 20, "y": 20}});
    doc.execute("comment.add", json!({"anchor": anchor, "body": "Keep the margin."})).unwrap();
    let listed = doc.execute("comment.list", json!({})).unwrap();
    let part = KitionComments::from_list(CommentsRole::Home, &sha256_hex(&bytes), &listed).unwrap();
    (bytes, serde_json::from_slice(&part.to_json()).unwrap())
}

#[tokio::test(flavor = "multi_thread")]
async fn the_comments_part_kept_beside_an_svg_is_brought_into_the_headless_drawing() {
    let dir = workspace();
    let (bytes, part) = drawn();
    assert!(!String::from_utf8_lossy(&bytes).contains("Keep the margin."), "the SVG holds no comments");
    assert_eq!(part["role"], "home", "{part}");
    assert_eq!(part["threads"][0]["comments"][0]["body"], "Keep the margin.", "{part}");
    std::fs::write(dir.join(FILE), &bytes).unwrap();

    let mut options = LaunchOptions::new(env!("CARGO_BIN_EXE_kition-vector"));
    options.workspace = Some(dir.clone());
    let kit = HeadlessKit::launch(options).await.unwrap();
    let opened = kit.open(FILE, false, LIMIT).await.unwrap();
    let document_id = opened["documentId"].as_str().unwrap().to_owned();
    let before = kit.request("model.state", json!({ "documentId": document_id }), LIMIT).await.unwrap();

    let reconciled = kit.request("model.reconcileComments", json!({ "documentId": document_id, "part": part }), LIMIT).await.unwrap();
    assert!(reconciled.get("damage").is_some(), "the part is brought in: {reconciled}");
    let after = kit.request("model.state", json!({ "documentId": document_id }), LIMIT).await.unwrap();
    assert!(after["snapshot"].as_str().is_some_and(|snapshot| !snapshot.is_empty()), "{after}");
    assert_ne!(after["snapshot"], before["snapshot"], "the drawing's KDM state holds the thread now");

    // The person's thread is the person's: the agent's face still offers no comment command.
    let listed = kit.request("command.execute", json!({ "documentId": document_id, "command": "comment.list", "params": {} }), LIMIT).await;
    assert!(listed.is_err(), "{listed:?}");
    kit.shutdown(LIMIT).await;
    let _ = std::fs::remove_dir_all(dir);
}
