//! A picture an agent placed is there the next time the drawing is opened (kit-assets standard K3,
//! K4): no host keeps attachments for the `kition-vector` executable, so the `.kvector` it writes
//! carries the bytes of the images its content names (`assets/<sha256>`). Through the kits' MCP
//! server's tools on the executable, as an agent calls them; each `Desk` is a server of its own.
//! A picture the person's host keeps is not the executable's to lose: the file goes on naming it.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::path::{Path, PathBuf};

use kition_kit::KitDocument;
use kition_kit::kdm::asset::sha256_hex;
use kition_kits::tools::{self, CallOptions, Guard};
use kition_kits::{KitDefinition, KitManager, drafts};
use kition_vector_kit::VectorDocument;
use serde_json::{Value, json};

const FILE: &str = "Poster.kvector";
const PICTURE: &str = "photo.png";

/// A folder of the test's own, removed when it ends.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("kition-vector-pictures-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(PICTURE), picture()).unwrap();
        Self(std::fs::canonicalize(dir).unwrap())
    }

    fn file(&self) -> Vec<u8> {
        std::fs::read(self.0.join(FILE)).unwrap()
    }

    /// The hashes of the images the drawing's file names, carried or not.
    fn named(&self) -> Vec<String> {
        kdm_model::file::named_assets(&kition_vector_format::read(&self.file()).unwrap().content).into_iter().collect()
    }

    /// The hashes of the images the drawing's file carries, each entry's bytes hashing to its name.
    fn carried(&self) -> Vec<String> {
        let file = kition_vector_format::read(&self.file()).unwrap();
        let of = |(name, bytes): &(String, Vec<u8>)| {
            let hash = name.strip_prefix("assets/")?;
            assert_eq!(sha256_hex(bytes), hash, "{name}");
            Some(hash.to_owned())
        };
        file.extra.iter().filter_map(of).collect()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn picture() -> Vec<u8> {
    let picture = image::RgbaImage::from_fn(240, 240, |x, y| image::Rgba([x as u8, y as u8, 97, 255]));
    let mut out = std::io::Cursor::new(Vec::new());
    picture.write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

/// One `kition mcp` server on a folder, with a kit process of its own.
struct Desk(KitManager);

impl Desk {
    fn open(folder: &Path) -> Self {
        let kit = KitDefinition::from_manifest_text(include_str!("../../../kit.json")).unwrap();
        let kits = KitManager::new(Some(folder.to_path_buf()), vec![(kit, Some(PathBuf::from(env!("CARGO_BIN_EXE_kition-vector"))))]);
        Self(kits.with_headless_drafts())
    }

    /// The desks of a test share one process, and with it what the tools remember of the file: to
    /// the second one the first one's edits are someone else's, so its writes are not held for them.
    async fn ok(&self, tool: &str, input: Value) -> Value {
        let options = CallOptions { guard: Guard::Off, ..CallOptions::default() };
        match tools::call_as(&self.0, tool, &input, options, "agent-pictures").await {
            Some(Ok(output)) => output.output,
            Some(Err(error)) => panic!("{tool} {input}: {}", error.structured()),
            None => panic!("{tool} is no tool"),
        }
    }

    /// The words a step is refused with.
    async fn refused(&self, command: &str, params: Value) -> String {
        let input = json!({ "path": FILE, "steps": [{ "command": command, "params": params }] });
        let options = CallOptions { guard: Guard::Off, ..CallOptions::default() };
        match tools::call_as(&self.0, "vector_run", &input, options, "agent-pictures").await {
            Some(Err(error)) => error.structured().to_string(),
            other => panic!("{command} {params} ran: {}", other.is_some()),
        }
    }

    async fn run(&self, draft: bool, command: &str, params: Value) -> Value {
        let ran = self.ok("vector_run", json!({ "path": FILE, "draft": draft, "steps": [{ "command": command, "params": params }] })).await;
        ran["completed"][0]["result"].clone()
    }

    async fn drawn(&self, folder: &Folder, to: &str) -> Vec<u8> {
        self.ok("vector_export", json!({ "path": FILE, "to": to })).await;
        std::fs::read(folder.0.join(to)).unwrap()
    }

    async fn codes(&self) -> Vec<String> {
        let found = self.ok("vector_check", json!({ "path": FILE })).await;
        found["diagnostics"].as_array().unwrap().iter().map(|one| one["code"].as_str().unwrap().to_owned()).collect()
    }

    async fn close(self) {
        self.0.shutdown().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_placed_picture_is_there_when_the_drawing_opens_again() {
    let folder = Folder::new("kept");
    let hash = sha256_hex(&picture());

    let desk = Desk::open(&folder.0);
    desk.ok("vector_create", json!({ "path": FILE })).await;
    let empty = desk.drawn(&folder, "empty.png").await;
    let placed = desk.run(false, "image.place", json!({ "path": PICTURE })).await;
    let before = desk.drawn(&folder, "before.png").await;
    assert_ne!(before, empty, "the control: the picture is drawn");
    desk.close().await;
    // The picture is the drawing's now, not the workspace's file.
    std::fs::remove_file(folder.0.join(PICTURE)).unwrap();
    assert_eq!(folder.carried(), [hash], "the file carries the picture");

    let desk = Desk::open(&folder.0);
    assert!(desk.drawn(&folder, "after.png").await == before, "the same drawing after a restart");
    assert!(!desk.codes().await.contains(&"vector.missing-image".to_owned()));
    // Off the drawing, it leaves the file.
    desk.run(false, "edit.delete", json!({ "ids": [placed["id"]] })).await;
    desk.close().await;
    assert_eq!(folder.carried(), Vec::<String>::new());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_draft_keeps_its_pictures_until_another_server_merges_it() {
    let folder = Folder::new("draft");
    let desk = Desk::open(&folder.0);
    desk.ok("vector_create", json!({ "path": FILE })).await;
    desk.run(false, "image.place", json!({ "path": PICTURE })).await;
    let before = desk.drawn(&folder, "before.png").await;
    let file = folder.file();
    desk.run(true, "layer.new", json!({ "name": "Notes" })).await;
    desk.close().await;
    assert!(folder.file() == file, "a draft leaves the file as it is");

    let desk = Desk::open(&folder.0);
    let merged = drafts::merge(&desk.0, FILE, false, None).await.unwrap_or_else(|error| panic!("merge: {}", error.message));
    assert_eq!(merged["merged"], true, "{merged}");
    assert!(!desk.codes().await.contains(&"vector.missing-image".to_owned()));
    assert!(desk.drawn(&folder, "after.png").await == before, "the same drawing after the merge");
    desk.close().await;
    assert!(folder.file() != file, "the draft's layer is in the file");
    assert_eq!(folder.carried(), [sha256_hex(&picture())]);
}

/// The drawing as the person's editor saved it: its file names the picture, their host keeps the
/// bytes, which this executable never sees. An agent's edit leaves the picture named, so it shows
/// where the host gives the bytes. A file cannot carry one picture and only name another (it would
/// not open), so a picture is not placed beside one that is not here.
#[tokio::test(flavor = "multi_thread")]
async fn a_picture_the_persons_host_keeps_stays_named() {
    let folder = Folder::new("named");
    let hash = sha256_hex(&picture());
    let drawn = |doc: &VectorDocument| doc.render(0.0, 0.0, 1.0, doc.width(), doc.height()).unwrap();
    let (blobs, before, shown) = {
        let mut doc = VectorDocument::create(FILE, 400, 300).unwrap();
        let data = kition_vector_format::base64_encode(&picture());
        let placed = doc.execute("file.place", json!({ "name": PICTURE, "dataBase64": data, "link": false })).unwrap();
        std::fs::write(folder.0.join(FILE), doc.save(None).unwrap()).unwrap();
        (doc.blobs().unwrap(), drawn(&doc), placed["ids"][0].clone())
    };
    assert_eq!((folder.named(), folder.carried()), (vec![hash.clone()], Vec::new()), "the control: named, not carried");

    let desk = Desk::open(&folder.0);
    desk.run(false, "layer.new", json!({ "name": "Notes" })).await;
    assert_eq!((folder.named(), folder.carried()), (vec![hash.clone()], Vec::new()), "the edit leaves the picture named");
    let file = folder.file();
    {
        let mut doc = VectorDocument::open(FILE, &file).unwrap();
        doc.add_blobs(&blobs).unwrap();
        assert!(drawn(&doc) == before, "the host's bytes show it again");
    }

    let logo = image::RgbaImage::from_pixel(32, 32, image::Rgba([200, 30, 30, 255]));
    logo.save(folder.0.join("logo.png")).unwrap();
    let why = desk.refused("image.place", json!({ "path": "logo.png" })).await;
    assert!(why.contains("not here"), "{why}");
    assert!(folder.file() == file, "a refused step leaves the file as it is");
    // Without the other one, the drawing's pictures are all here.
    desk.run(false, "edit.delete", json!({ "ids": [format!("shape:{shown}")] })).await;
    desk.run(false, "image.place", json!({ "path": "logo.png" })).await;
    desk.close().await;
    let logo = sha256_hex(&std::fs::read(folder.0.join("logo.png")).unwrap());
    assert_eq!((folder.named(), folder.carried()), (vec![logo.clone()], vec![logo]));
}
