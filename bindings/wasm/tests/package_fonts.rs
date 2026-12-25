//! Regression (`regressions/issue-package-fonts`): the page has the kit's fonts as files (engine
//! contract E9c). A drawing is drawn, measured and read as with every one of them in memory, and
//! reads only those its text is set in. A test binary of its own, in one test: fonts are the
//! process's.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::path::{Path, PathBuf};

use kition_kit::KitDocument;
use kition_kit::tools::KitTools;
use kition_vector_doc::{CharStyle, Document, Node, NodeKind, TextObject};
use kition_vector_geom::Point;
use kition_vector_kit::VectorDocument;
use kition_vector_text::PACKAGE;
use serde_json::{Value, json};

/// The font files a document needs of the kit's package, by name.
trait FontsWanted {
    fn fonts_wanted(&self) -> Vec<String>;
}

impl FontsWanted for VectorDocument {
    fn fonts_wanted(&self) -> Vec<String> {
        font_files(self.package_resources())
    }
}

fn font_files(paths: Vec<String>) -> Vec<String> {
    paths.iter().map(|path| kition_kit::resources::file_of(kition_kit::resources::FONTS, path).expect("a font of the package").to_owned()).collect()
}

/// Gives the engine a font file of the kit's package: whether it has something new.
fn give_font(file: &str, bytes: Vec<u8>) -> bool {
    VectorDocument::add_package_resource(&format!("{}/{file}", kition_kit::resources::FONTS), bytes)
}

/// The bytes of a file of the package, which `web/scripts/build-engine.sh` copies from the
/// repository and from its kition-fonts checkout.
fn read(file: &str) -> Option<Vec<u8>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let fonts = std::env::var_os("KITION_FONTS_DIR").map_or_else(|| root.join("../kition-fonts"), PathBuf::from).join("fonts");
    let folders = std::fs::read_dir(fonts).into_iter().flatten().flatten().map(|entry| entry.path());
    std::iter::once(root.join("assets/fonts")).chain(folders).find_map(|folder| std::fs::read(folder.join(file)).ok())
}

/// Gives the engine what it asks for until it needs nothing new, as the editor does before it shows
/// a drawing. Answers the files it read, in order.
fn settle(doc: &VectorDocument) -> Vec<String> {
    let mut given = Vec::new();
    loop {
        let files = doc.fonts_wanted();
        if files.is_empty() {
            return given;
        }
        for file in files {
            assert!(give_font(&file, read(&file).unwrap()), "{file}");
            given.push(file);
        }
    }
}

fn run(doc: &mut VectorDocument, command: &str, params: Value) -> Value {
    doc.execute(command, params).unwrap_or_else(|error| panic!("{command}: {error}"))
}

/// A drawing that says each `(family, style, text)`, a line for each, as a file: nothing has laid it
/// out, so no font was asked for.
fn drawing(lines: &[(&str, &str, &str)]) -> Vec<u8> {
    let mut doc = Document::new(600.0, 400.0);
    let layer = doc.layers[0].id;
    for (at, (font_family, font_style, text)) in lines.iter().enumerate() {
        let style = CharStyle { font_family: (*font_family).into(), font_style: (*font_style).into(), size: 36.0, ..CharStyle::default() };
        let text = TextObject::point(Point::new(40.0, 60.0 + 60.0 * at as f64), text, style);
        let id = doc.alloc_id();
        doc.insert(Some(layer), usize::MAX, Node::new(id, NodeKind::Text(Box::new(text)))).unwrap();
    }
    kdm_model::file::save(&doc)
}

fn open(name: &str, bytes: &[u8]) -> VectorDocument {
    VectorDocument::open(name, bytes).unwrap()
}

fn drawn(doc: &VectorDocument) -> Vec<u8> {
    doc.render(0.0, 0.0, 1.0, 600, 400).unwrap()
}

/// Where each text of the drawing stands, by what the layers list.
fn frames(doc: &VectorDocument) -> Vec<Value> {
    fn walk(node: &Value, out: &mut Vec<Value>) {
        if node["kind"] == "text" {
            out.push(node["frame"].clone());
        }
        node["children"].as_array().into_iter().flatten().for_each(|child| walk(child, out));
    }
    let mut out = Vec::new();
    doc.inspect().unwrap()["layers"].as_array().unwrap().iter().for_each(|layer| walk(layer, &mut out));
    assert!(!out.is_empty() && out.iter().all(Value::is_object), "{}", doc.inspect().unwrap()["layers"]);
    out
}

#[test]
fn a_drawing_reads_the_fonts_its_text_is_set_in_and_looks_as_with_all_of_them() {
    if read("Lora-Variable.ttf").is_none() {
        eprintln!("skipped: no kition-fonts checkout next to the repository");
        return;
    }
    let report = drawing(&[
        ("Inter", "SemiBold", "Quarterly report"),
        ("Lora", "Bold", "Results 中文 1/3"),
        ("Source Sans 3", "Regular", "The face that is always here"),
    ]);
    let korean = drawing(&[("Source Sans 3", "Regular", "안녕하세요")]);
    let grotesque = drawing(&[("Bricolage Grotesque", "Regular", "Harvest")]);
    let sans = drawing(&[("Source Sans 3", "Regular", "Harvest")]);
    // Its first line is placed by its width.
    let label = br##"<svg xmlns="http://www.w3.org/2000/svg" width="600" height="400"><text x="300" y="60" text-anchor="middle" font-size="40" font-family="Tinos" font-weight="700">Centred label</text><text x="20" y="200" font-size="24" font-family="JetBrains Mono">let x = 1</text></svg>"##;
    kition_vector_text::fonts_from_package();

    // Listing the fonts reads none, and neither does a drawing without text.
    let mut lists = VectorDocument::create("Lists.kvector", 600, 400).unwrap();
    let families = run(&mut lists, "text.fontList", json!({}))["families"].clone();
    let all = [
        "Arimo",
        "Bricolage Grotesque",
        "Cousine",
        "Droid Sans Fallback",
        "Inter",
        "JetBrains Mono",
        "Lora",
        "Ma Shan Zheng",
        "NanumGothic",
        "Source Sans 3",
        "Source Serif 4",
        "Tinos",
    ];
    assert_eq!(families, json!(all));
    assert_eq!(run(&mut lists, "text.fontList", json!({ "fontFamily": "Lora" }))["styles"], json!(["Regular", "Medium", "SemiBold", "Bold"]));
    assert!(lists.fonts_wanted().is_empty());

    // The files of the text, named when the drawing opened.
    let report_doc = open("Fonts.kvector", &report);
    assert_eq!(report_doc.fonts_wanted(), ["Inter-SemiBold.ttf", "DroidSansFallbackFull.ttf", "Lora-Variable.ttf"]);
    assert_eq!(settle(&report_doc).len(), 3);
    let (picture, places) = (drawn(&report_doc), frames(&report_doc));
    assert!(report_doc.fonts_wanted().is_empty() && !report_doc.dirty());

    // Korean text asks for its font, and an open drawing is drawn again with it.
    let korean_doc = open("Korean.kvector", &korean);
    let waiting = drawn(&korean_doc);
    assert_eq!(settle(&korean_doc), ["NanumGothic-Regular.ttf"]);
    assert!(drawn(&korean_doc) != waiting);

    // An SVG is read again with the fonts it is placed by; what the person chose meanwhile stays.
    let mut label_doc = open("Label.svg", label);
    let first = run(&mut label_doc, "edit.selectAll", json!({}));
    let _ = label_doc.select_tool("pen", 1.0).unwrap();
    let (state, revision) = (label_doc.editor_state(), label_doc.revision());
    assert_eq!(settle(&label_doc), ["JetBrainsMono-Regular.ttf", "Tinos-Bold.ttf"], "{first}");
    assert!(label_doc.revision() > revision, "views draw it again");
    assert_eq!(label_doc.editor_state(), state);
    assert!(!label_doc.dirty() && !label_doc.can_undo());
    run(&mut label_doc, "edit.deselectAll", json!({}));
    let (label_picture, label_places) = (drawn(&label_doc), frames(&label_doc));
    // The layers list the topmost first.
    let centre = label_places[1]["x"].as_f64().unwrap() + label_places[1]["width"].as_f64().unwrap() / 2.0;
    assert!((centre - 300.0).abs() < 1.0, "{label_places:?}");

    // Text a command sets, and a file it places, need their fonts while it runs.
    let mut doc = VectorDocument::create("Commands.kvector", 600, 400).unwrap();
    let add = json!({ "x": 40, "y": 60, "text": "Total", "fontFamily": "Cousine", "fontStyle": "Bold" });
    let uses = doc.command_fonts("text.add", &add);
    assert_eq!((uses.len(), uses[0].font_family.as_str(), uses[0].weight), (1, "Cousine", Some(700)));
    assert_eq!(settle(&doc), ["Cousine-Bold.ttf"]);
    run(&mut doc, "text.add", add);
    assert!(
        doc.command_fonts("clipboard.importSvg", &json!({ "svg": String::from_utf8_lossy(label).replace("Tinos", "Source Serif 4") })).len() == 2
    );
    assert_eq!(settle(&doc), ["SourceSerif4-Regular.ttf"]);
    doc.command_fonts("edit.find", &json!({ "text": "Ω", "fontFamily": "Source Sans 3" }));
    assert!(settle(&doc).is_empty());

    // Text set before its font came is laid out once it is here, without a step.
    let steps = |doc: &VectorDocument| doc.inspect().unwrap()["history"].as_array().unwrap().len();
    run(&mut doc, "text.add", json!({ "x": 40, "y": 160, "text": "Late", "fontFamily": "Arimo", "fontStyle": "Bold", "fontSize": 40 }));
    let (estimated, before) = (frames(&doc), steps(&doc));
    assert_eq!(settle(&doc), ["Arimo-Variable.ttf"]);
    assert!(doc.refresh_type());
    assert!(frames(&doc) != estimated && steps(&doc) == before);
    run(&mut doc, "edit.deselectAll", json!({}));
    let commands = (drawn(&doc), frames(&doc), doc.save(None).unwrap());

    // One that cannot be read leaves its text to the font everything falls back to.
    let grotesque_doc = open("Grotesque.kvector", &grotesque);
    assert_eq!(grotesque_doc.fonts_wanted(), ["BricolageGrotesque-Variable.ttf"]);
    assert!(!give_font("BricolageGrotesque-Variable.ttf", Vec::new()));
    assert!(grotesque_doc.fonts_wanted().is_empty());
    assert!(drawn(&grotesque_doc) == drawn(&open("Sans.kvector", &sans)));

    // The files that are left change nothing: a drawing is the same whichever came first.
    for font in PACKAGE {
        give_font(font.file, read(font.file).unwrap());
    }
    for (name, bytes, picture, places) in [
        ("Fonts.kvector", &report[..], &picture, &places),
        ("Label.svg", label, &label_picture, &label_places),
        ("Commands.kvector", &commands.2, &commands.0, &commands.1),
    ] {
        let again = open(name, bytes);
        assert!(again.fonts_wanted().is_empty(), "{name}");
        assert_eq!(&frames(&again), places, "{name}");
        assert!(drawn(&again) == *picture, "{name}");
    }
    assert!(drawn(&report_doc) == picture && drawn(&label_doc) == label_picture);
}
