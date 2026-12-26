//! What [`KitDocument::check`](kition_kit::KitDocument::check) reports on a drawing (KHP
//! A21): images whose pixels the drawing does not hold, linked files that were not read (outside
//! the workspace, or missing), symbol instances and graphic styles
//! that name nothing, art that lies off every artboard, empty groups and text, stray points,
//! characters no font here can draw, and fonts drawn with a substitute. Objects are named as `object:<id>` (the ids the engine's
//! commands take in `ids`).
//!
//! Codes: `vector.no-artboard`, `vector.missing-image`, `vector.missing-symbol`,
//! `vector.missing-graphic-style`, `vector.missing-link`, `vector.off-artboard`, `vector.missing-glyphs`, `vector.font-substituted`,
//! `vector.empty-group`, `vector.empty-text`, `vector.stray-point`, and `vector.truncated` when a
//! code is found more often than [`PER_CODE`].

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use kition_kit::diagnostics::{Diagnostic, Severity, Target};
use kition_vector_doc::{Document, ImageBlob, ImageObject, Node, NodeKind};
use kition_vector_geom::Rect;
use serde_json::{Value, json};

/// At most this many diagnostics of one code; the rest are counted in one `vector.truncated`.
pub const PER_CODE: usize = 100;

/// One code the check reports: its severity and a one-sentence summary for the catalogue.
pub struct Entry {
    pub code: &'static str,
    pub severity: Severity,
    pub summary: &'static str,
}

const fn entry(code: &'static str, severity: Severity, summary: &'static str) -> Entry {
    Entry { code, severity, summary }
}

/// Every code [`check`] reports, errors first: the catalogue shipped as `agent/checks.json` (KHP
/// A38), with one conformance fixture per code (`conformance/check-<name>.kvector`).
pub const CATALOGUE: &[Entry] = &[
    entry("vector.missing-image", Severity::Error, "An image shows pixels the drawing does not hold, so it draws nothing."),
    entry("vector.missing-symbol", Severity::Error, "A symbol instance names a symbol the drawing does not define, so it draws nothing."),
    entry("vector.no-artboard", Severity::Warning, "The drawing has no artboard, so nothing is placed on a page for export or print."),
    entry("vector.missing-graphic-style", Severity::Warning, "An object is linked to a graphic style the drawing no longer has."),
    entry(
        "vector.missing-link",
        Severity::Warning,
        "A linked file was not read, because it is missing or lies outside the workspace, so the drawing shows its saved preview or a placeholder.",
    ),
    entry("vector.off-artboard", Severity::Warning, "Art lies outside every artboard, so exports and prints leave it out."),
    entry(
        "vector.missing-glyphs",
        Severity::Warning,
        "Text has characters no font here can draw, so they are left out until a font that has them is added.",
    ),
    entry("vector.font-substituted", Severity::Info, "A text font is not available here, so its text is drawn with a substitute."),
    entry("vector.empty-group", Severity::Info, "A group holds nothing; removing it changes nothing on the artboard."),
    entry("vector.empty-text", Severity::Info, "A text object has no text; removing it changes nothing on the artboard."),
    entry("vector.stray-point", Severity::Info, "A path with a single point paints nothing; removing it changes nothing on the artboard."),
    entry("vector.truncated", Severity::Info, "One code was found more often than the check lists; the rest are counted in one diagnostic."),
];

/// The catalogue as `agent/checks.json` holds it: code, severity, summary, and its fixture.
pub fn catalogue_json() -> serde_json::Value {
    serde_json::Value::Array(
        CATALOGUE
            .iter()
            .map(|entry| {
                json!({
                    "code": entry.code,
                    "severity": entry.severity,
                    "summary": entry.summary,
                    "fixture": format!("check-{}.kvector", entry.code.trim_start_matches("vector.")),
                })
            })
            .collect(),
    )
}

/// Everything worth fixing in the drawing, errors first. `has_font` says whether a family can be
/// drawn here and `can_draw` whether some font here has a character (the engine's font database).
/// Objects are named as the process reads them: the agent's `shape:<n>` where the headless kit
/// serves agents ([`crate::hosting::agent_face`]), else the engine's number.
#[cfg(test)]
pub fn check(doc: &Document, has_font: &mut dyn FnMut(&str) -> bool, can_draw: &mut dyn FnMut(char) -> bool) -> Vec<Diagnostic> {
    check_as(doc, has_font, can_draw, crate::hosting::agent_face(), false)
}

/// [`check`], each object named as an agent reads it (`shape:<n>`, in its target and its fix) when
/// `agent`: what an agent reads in the headless kit and through the person's editor
/// (`KitDocument::agent_check`) alike; else by the engine's number, as the person's editor reads it.
/// `package`: the drawing's file carries its images, so one that is not here is lost.
pub fn check_as(
    doc: &Document,
    has_font: &mut dyn FnMut(&str) -> bool,
    can_draw: &mut dyn FnMut(char) -> bool,
    agent: bool,
    package: bool,
) -> Vec<Diagnostic> {
    let mut found = Found { agent, ..Found::default() };
    if doc.artboards.is_empty() {
        found.push(Diagnostic::new(
            "vector.no-artboard",
            Severity::Warning,
            "The drawing has no artboard, so nothing is placed on a page for export or print.",
        ));
    }
    let symbols: BTreeSet<&str> = doc.symbols.iter().map(|symbol| symbol.name.as_str()).collect();
    let styles: BTreeSet<u32> = doc.graphic_styles.iter().map(|style| style.id).filter(|id| *id != 0).collect();
    let mut fonts: BTreeMap<String, u64> = BTreeMap::new();
    // The characters of each text object, for the glyphs no font here has.
    let mut texts: Vec<(u64, String, String)> = Vec::new();
    // An instance of each symbol.
    let mut instances: BTreeMap<&str, u64> = BTreeMap::new();
    doc.walk(|node| {
        let id = node.id.0;
        let name = label(node);
        if let NodeKind::SymbolInstance { symbol, .. } = &node.kind {
            instances.entry(symbol.as_str()).or_insert(id);
        }
        match &node.kind {
            NodeKind::Image(image) => {
                if let Some(what) = missing_image(doc, image, package) {
                    found.push(Diagnostic::new("vector.missing-image", Severity::Error, format!("{name} shows {what}.")).on(on(id, agent)));
                }
            }
            NodeKind::SymbolInstance { symbol, .. } if !symbols.contains(symbol.as_str()) => found.push(
                Diagnostic::new(
                    "vector.missing-symbol",
                    Severity::Error,
                    format!("{name} is an instance of the symbol \"{symbol}\", which the drawing does not define."),
                )
                .on(on(id, agent)),
            ),
            NodeKind::Group { children, .. } if children.is_empty() => found.push(
                Diagnostic::new("vector.empty-group", Severity::Info, format!("{name} is an empty group."))
                    .on(on(id, agent))
                    .fix("edit.delete", Some(json!({ "ids": [object(id, agent)] }))),
            ),
            NodeKind::Text(text) => {
                if text.runs.iter().all(|run| run.text.trim().is_empty() && run.inline.is_none()) {
                    found.push(
                        Diagnostic::new("vector.empty-text", Severity::Info, format!("{name} is a text object without text."))
                            .on(on(id, agent))
                            .fix("edit.delete", Some(json!({ "ids": [object(id, agent)] }))),
                    );
                }
                // One diagnostic per family, on the first object that uses it.
                for run in &text.runs {
                    fonts.entry(run.style.font_family.clone()).or_insert(id);
                }
                texts.push((id, name.clone(), text.runs.iter().map(|run| run.text.as_str()).collect()));
            }
            NodeKind::Path { guide: false, .. } if node.geometric_bounds().is_some_and(|bounds| bounds.width() == 0.0 && bounds.height() == 0.0) => {
                found.push(
                    Diagnostic::new("vector.stray-point", Severity::Info, format!("{name} is a path with a single point: it paints nothing."))
                        .on(on(id, agent))
                        .fix("edit.delete", Some(json!({ "ids": [object(id, agent)] }))),
                )
            }
            _ => {}
        }
        if let Some(style) = node.graphic_style
            && style != 0
            && !styles.contains(&style)
        {
            found.push(
                Diagnostic::new(
                    "vector.missing-graphic-style",
                    Severity::Warning,
                    format!("{name} is linked to a graphic style the drawing no longer has."),
                )
                .on(on(id, agent)),
            );
        }
    });
    for (place, target, art) in art_elsewhere(doc, &instances) {
        let mut lost = BTreeSet::new();
        art.walk_all(&mut |node| {
            if let NodeKind::Image(image) = &node.kind {
                lost.extend(missing_image(doc, image, package));
            }
        });
        for what in lost {
            let one = Diagnostic::new("vector.missing-image", Severity::Error, format!("{place} shows {what}."));
            found.push(if let Some(id) = target { one.on(on(id, agent)) } else { one });
        }
    }
    // Links the host did not lend (KHP A42): the link stays as data, its file unread.
    for link in kition_vector_engine::cmd::links::report(doc) {
        if link["exists"] == json!(false) {
            let target = link["target"].as_str().unwrap_or_default();
            let id = link["id"].as_u64();
            let name = id.and_then(|id| doc.node(kition_vector_doc::NodeId(id))).map_or_else(|| "A linked object".to_owned(), label);
            let mut diagnostic = Diagnostic::new(
                "vector.missing-link",
                Severity::Warning,
                format!(
                    "{name} links to \"{target}\", which was not read: it is missing, or not a path inside the workspace relative to the drawing. With the file in the workspace beside the drawing, linkedFile.update reads it; linkedFile.list lists every link."
                ),
            );
            if let Some(id) = id {
                diagnostic = diagnostic.on(on(id, agent));
            }
            found.push(diagnostic);
        }
    }
    off_artboard(doc, &mut found);
    for (id, name, characters) in texts {
        let mut missing: Vec<char> = characters.chars().filter(|c| !can_draw(*c)).collect();
        missing.sort_unstable();
        missing.dedup();
        if !missing.is_empty() {
            let shown: String = missing.iter().take(8).collect();
            found.push(
                Diagnostic::new(
                    "vector.missing-glyphs",
                    Severity::Warning,
                    format!("{name} has {} characters no font here can draw ({shown}); add a font that has them.", missing.len()),
                )
                .on(on(id, agent)),
            );
        }
    }
    for (family, id) in fonts {
        if !family.is_empty() && !has_font(&family) {
            found.push(
                Diagnostic::new(
                    "vector.font-substituted",
                    Severity::Info,
                    format!("The font \"{family}\" is not available here, so its text is drawn with a substitute."),
                )
                .on(on(id, agent)),
            );
        }
    }
    found.finish()
}

#[derive(Default)]
struct Found {
    /// Objects named as an agent reads them ([`check_as`]).
    agent: bool,
    list: Vec<Diagnostic>,
    counts: BTreeMap<String, usize>,
}

impl Found {
    fn push(&mut self, diagnostic: Diagnostic) {
        let count = self.counts.entry(diagnostic.code.clone()).or_default();
        *count += 1;
        if *count <= PER_CODE {
            self.list.push(diagnostic);
        }
    }

    fn finish(mut self) -> Vec<Diagnostic> {
        for (code, count) in &self.counts {
            if *count > PER_CODE {
                self.list.push(Diagnostic::new(
                    "vector.truncated",
                    Severity::Info,
                    format!("{} more `{code}` diagnostics are not listed.", count - PER_CODE),
                ));
            }
        }
        self.list.sort_by_key(|diagnostic| diagnostic.severity);
        self.list
    }
}

/// What an image object shows in place of its image, when that is not here.
fn missing_image(doc: &Document, image: &ImageObject, package: bool) -> Option<&'static str> {
    let blob = doc.images.get(&image.key);
    let held = blob.is_some_and(|blob| !blob.bytes.is_empty() || blob.proxy.as_ref().is_some_and(|proxy| !proxy.is_empty()));
    let named = blob.is_some_and(|blob| blob.stored.bytes.is_some());
    match (held, named, package) {
        (false, true, true) => Some("an image whose pixels the drawing's file lacks, so it draws nothing"),
        (false, true, false) => Some("an image whose pixels are not here (the person's editor keeps them), so it draws nothing here"),
        (false, false, _) => Some("an image the drawing does not hold, so it draws nothing"),
        // A linked image shows its preview until the linked file is read.
        (true, true, true) if image.link.is_none() && blob.is_some_and(ImageBlob::is_proxy) => {
            Some("the small preview of an image whose pixels the drawing's file lacks")
        }
        _ => None,
    }
}

/// The art that is no object of a layer: of each symbol (with an instance of it, to go to), of each
/// pattern swatch, and the opacity masks'. How a finding names it, and the object it is on.
fn art_elsewhere<'a>(doc: &'a Document, instances: &BTreeMap<&str, u64>) -> Vec<(Rc<str>, Option<u64>, &'a Node)> {
    let mut out = Vec::new();
    for symbol in &doc.symbols {
        out.push((format!("The symbol \"{}\"", symbol.name).into(), instances.get(symbol.name.as_str()).copied(), &*symbol.art));
    }
    for pattern in &doc.patterns {
        let name: Rc<str> = format!("The pattern swatch \"{}\"", pattern.name).into();
        out.extend(pattern.art.iter().map(|art| (name.clone(), None, &**art)));
    }
    doc.walk(|node| {
        if let Some(mask) = &node.mask {
            out.push((format!("The opacity mask of {}", label(node)).into(), Some(node.id.0), &*mask.art));
        }
    });
    out
}

/// The object a finding is about: its id as the drawing's objects are known (`file.inspect`'s `id`,
/// the id `set` and the commands take; an agent's `shape:<n>` when `agent`), with no path of its own.
fn on(id: u64, agent: bool) -> Target {
    Target { object_id: Some(object(id, agent).as_str().map_or_else(|| id.to_string(), str::to_owned).into()), ..Target::default() }
}

/// An object as a finding names it: the agent's `shape:<n>` when `agent`, else the engine's number.
fn object(id: u64, agent: bool) -> Value {
    if agent { json!(kition_vector_engine::agent::ids::shape(kition_vector_doc::NodeId(id))) } else { json!(id) }
}

fn label(node: &Node) -> String {
    match node.name.as_deref().filter(|name| !name.trim().is_empty()) {
        Some(name) => format!("\"{name}\""),
        None => format!("Object {}", node.id.0),
    }
}

/// Whether `a` and `b` share some area (touching edges do not count).
fn overlaps(a: Rect, b: Rect) -> bool {
    a.x0 < b.x1 && b.x0 < a.x1 && a.y0 < b.y1 && b.y0 < a.y1
}

/// Visible art directly inside a layer (or a sublayer) that lies off every artboard. Objects
/// inside groups move with their group, so only the outermost one is reported.
fn off_artboard(doc: &Document, found: &mut Found) {
    if doc.artboards.is_empty() {
        return;
    }
    fn visit(nodes: &[std::sync::Arc<Node>], doc: &Document, found: &mut Found) {
        for node in nodes {
            if !node.visible {
                continue;
            }
            match &node.kind {
                NodeKind::Layer { children, .. } => visit(children, doc, found),
                NodeKind::Path { guide: true, .. } => {}
                _ => {
                    let Some(bounds) = node.visual_bounds() else { continue };
                    if !doc.artboards.iter().any(|board| overlaps(bounds, board.rect)) {
                        found.push(
                            Diagnostic::new(
                                "vector.off-artboard",
                                Severity::Warning,
                                format!("{} lies outside every artboard, so exports and prints leave it out.", label(node)),
                            )
                            .on(on(node.id.0, found.agent)),
                        );
                    }
                }
            }
        }
    }
    visit(&doc.layers, doc, found);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::VectorDocument;
    use kition_kit::KitDocument;

    fn drawing() -> VectorDocument {
        VectorDocument::create("Drawing.kvector", 200, 100).expect("drawing")
    }

    fn doc_of(drawing: &VectorDocument) -> &Document {
        &drawing.session.active().expect("open").doc
    }

    fn doc_mut(drawing: &mut VectorDocument) -> &mut Document {
        std::sync::Arc::make_mut(&mut drawing.session.active_mut().expect("open").doc)
    }

    fn codes(drawing: &VectorDocument) -> Vec<String> {
        check(doc_of(drawing), &mut |_| true, &mut |_| true).into_iter().map(|d| d.code).collect()
    }

    fn rect(drawing: &mut VectorDocument, x: f64, y: f64) -> u64 {
        let made = drawing.execute("shape.rectangle", json!({ "x": x, "y": y, "width": 20, "height": 10 })).expect("rectangle");
        made["id"].as_u64().expect("id")
    }

    #[test]
    fn a_drawing_on_its_artboard_is_clean() {
        let mut drawing = drawing();
        rect(&mut drawing, 20.0, 10.0);
        assert_eq!(codes(&drawing), Vec::<String>::new());
        assert_eq!(drawing.check(), Vec::new());
    }

    #[test]
    fn reports_art_off_every_artboard() {
        let mut drawing = drawing();
        let id = rect(&mut drawing, 500.0, 10.0);
        let found = check(doc_of(&drawing), &mut |_| true, &mut |_| true);
        assert_eq!(found.iter().map(|d| d.code.as_str()).collect::<Vec<_>>(), ["vector.off-artboard"]);
        assert_eq!(
            (found[0].target.object_id.as_ref().and_then(|id| id.as_str()), found[0].target.path.as_deref()),
            (Some(id.to_string().as_str()), None)
        );
        doc_mut(&mut drawing).artboards.clear();
        assert_eq!(codes(&drawing), ["vector.no-artboard"]);
    }

    /// Through the person's editor an agent reads the check as the headless kit answers it
    /// (`agent_check`): the object by its typed id in the target and the fix, and the fix runs as
    /// the agent; the person's check keeps the engine's numbers.
    #[test]
    fn an_agent_reads_each_object_of_the_check_by_its_typed_id() {
        let mut drawing = drawing();
        let id = rect(&mut drawing, 20.0, 10.0);
        let doc = doc_mut(&mut drawing);
        let mut group = doc.node(kition_vector_doc::NodeId(id)).expect("rectangle").clone();
        group.id = kition_vector_doc::NodeId(id + 1000);
        group.kind = NodeKind::Group { children: Vec::new(), clip: false };
        let NodeKind::Layer { children, .. } = &mut std::sync::Arc::make_mut(&mut doc.layers[0]).kind else { panic!("a layer") };
        children.push(std::sync::Arc::new(group));
        let empty = |found: Vec<Diagnostic>| found.into_iter().find(|d| d.code == "vector.empty-group").expect("an empty group");
        let person = empty(drawing.check());
        let shape = format!("shape:{}", id + 1000);
        assert_eq!(person.target.object_id.as_ref().and_then(|id| id.as_str()), Some((id + 1000).to_string().as_str()));
        assert_eq!(person.fix.as_ref().and_then(|fix| fix.params.clone()), Some(json!({ "ids": [id + 1000] })));
        let agent = empty(drawing.agent_check());
        assert_eq!(agent.target.object_id.as_ref().and_then(|id| id.as_str()), Some(shape.as_str()));
        let fix = agent.fix.expect("a fix");
        assert_eq!((fix.command.as_str(), fix.params.clone()), ("edit.delete", Some(json!({ "ids": [shape] }))));
        drawing
            .execute_as(&fix.command, fix.params.unwrap_or_default(), &kition_kit::kdm::Origin::agent("agent:check"))
            .expect("the fix runs as the agent");
        assert!(!drawing.agent_check().iter().any(|d| d.code == "vector.empty-group"));
    }

    #[test]
    fn reports_missing_images_symbols_and_styles_errors_first() {
        let mut drawing = drawing();
        let id = rect(&mut drawing, 20.0, 10.0);
        let doc = doc_mut(&mut drawing);
        let node = doc.node(kition_vector_doc::NodeId(id)).expect("rectangle").clone();
        let mut styled = node.clone();
        styled.id = kition_vector_doc::NodeId(id + 1000);
        styled.graphic_style = Some(77);
        let mut instance = node.clone();
        instance.id = kition_vector_doc::NodeId(id + 1001);
        instance.kind = NodeKind::SymbolInstance { symbol: "Star".into(), xf: kition_vector_geom::Affine::IDENTITY };
        let mut image = node.clone();
        image.id = kition_vector_doc::NodeId(id + 1002);
        image.kind = NodeKind::Image(kition_vector_doc::ImageObject {
            key: "gone".into(),
            width: 10,
            height: 10,
            xf: kition_vector_geom::Affine::IDENTITY,
            link: None,
            placement: Default::default(),
        });
        let NodeKind::Layer { children, .. } = &mut std::sync::Arc::make_mut(&mut doc.layers[0]).kind else { panic!("a layer") };
        children.extend([styled, instance, image].map(std::sync::Arc::new));
        let found = check(doc_of(&drawing), &mut |_| true, &mut |_| true);
        let codes: Vec<_> = found.iter().map(|d| (d.code.as_str(), d.severity)).collect();
        assert_eq!(
            codes,
            [
                ("vector.missing-symbol", Severity::Error),
                ("vector.missing-image", Severity::Error),
                ("vector.missing-graphic-style", Severity::Warning)
            ]
        );
        kition_kit::diagnostics::check_diagnostics(&found).expect("valid diagnostics");
    }

    /// A package that lacks the bytes of one of its two images: the check names the object that shows
    /// that image, and nothing of the other.
    #[test]
    fn a_package_names_the_object_of_the_image_it_lacks_and_no_other() {
        let mut drawing = drawing();
        let id = rect(&mut drawing, 20.0, 10.0);
        let doc = doc_mut(&mut drawing);
        let node = doc.node(kition_vector_doc::NodeId(id)).expect("rectangle").clone();
        let bytes = [("kept", b"the bytes it has".to_vec()), ("lost", b"the bytes a package lost".to_vec())];
        let mut pictures = Vec::new();
        for (number, (key, bytes)) in (id + 1000..).zip(&bytes) {
            doc.images.insert((*key).into(), kition_vector_doc::ImageBlob::new("image/png", bytes.clone()));
            let mut picture = node.clone();
            picture.id = kition_vector_doc::NodeId(number);
            picture.kind = NodeKind::Image(kition_vector_doc::ImageObject {
                key: (*key).into(),
                width: 10,
                height: 10,
                xf: kition_vector_geom::Affine::IDENTITY,
                link: None,
                placement: Default::default(),
            });
            pictures.push(std::sync::Arc::new(picture));
        }
        let NodeKind::Layer { children, .. } = &mut std::sync::Arc::make_mut(&mut doc.layers[0]).kind else { panic!("a layer") };
        children.extend(pictures);
        let missing = |file: &[u8]| {
            let opened = VectorDocument::open("Drawing.kvector", file).expect("opens");
            let mut shows = BTreeMap::new();
            doc_of(&opened).walk(|node| {
                if let NodeKind::Image(image) = &node.kind {
                    shows.insert(node.id.0.to_string(), image.key.clone());
                }
            });
            assert_eq!(shows.len(), 2);
            let found = opened.check().into_iter().filter(|found| found.code == "vector.missing-image");
            found
                .map(|found| {
                    let object = found.target.object_id.expect("an object");
                    (shows[object.as_str().expect("an id")].clone(), found.message)
                })
                .collect::<Vec<_>>()
        };
        let whole = drawing.save_package().expect("a package");
        assert_eq!(missing(&whole), Vec::new());
        let mut parts = kition_vector_format::read(&whole).expect("reads");
        let lost = kition_kit::kdm::asset::sha256_hex(&bytes[1].1);
        parts.extra.retain(|(name, _)| !name.ends_with(&lost));
        let found = missing(&kition_vector_format::write(&parts).expect("writes"));
        assert_eq!(found.iter().map(|(key, _)| key.as_str()).collect::<Vec<_>>(), ["lost"]);
        assert!(found[0].1.contains("the drawing's file lacks"), "{}", found[0].1);
    }

    /// An image only a symbol shows is no object of a layer: the check names the symbol, on an
    /// instance of it. A preview in place of the image is told as one.
    #[test]
    fn a_missing_image_of_a_symbol_and_one_that_shows_its_preview_are_named() {
        let mut drawing = drawing();
        rect(&mut drawing, 20.0, 10.0);
        let doc = doc_mut(&mut drawing);
        let picture = |id: u64, key: &str| {
            let image = ImageObject {
                key: key.into(),
                width: 10,
                height: 10,
                xf: kition_vector_geom::Affine::IDENTITY,
                link: None,
                placement: Default::default(),
            };
            std::sync::Arc::new(Node::new(kition_vector_doc::NodeId(id), NodeKind::Image(image)))
        };
        let (in_symbol, small) = (b"an image of a symbol".to_vec(), b"an image with a preview".to_vec());
        doc.images.insert("logo".into(), ImageBlob::new("image/png", in_symbol.clone()));
        doc.images.insert(
            "photo".into(),
            ImageBlob { proxy: Some(std::sync::Arc::new(b"preview".to_vec())), ..ImageBlob::new("image/png", small.clone()) },
        );
        // The one with a preview first: it hides nothing of the other.
        let both = NodeKind::Group { children: vec![picture(2004, "photo"), picture(2001, "logo")], clip: false };
        let art = std::sync::Arc::new(Node::new(kition_vector_doc::NodeId(2005), both));
        doc.symbols.push(kition_vector_doc::Symbol { uid: Default::default(), name: "Logo".into(), art });
        let instance = NodeKind::SymbolInstance { symbol: "Logo".into(), xf: kition_vector_geom::Affine::translate((40.0, 40.0)) };
        let NodeKind::Layer { children, .. } = &mut std::sync::Arc::make_mut(&mut doc.layers[0]).kind else { panic!("a layer") };
        children.push(std::sync::Arc::new(Node::new(kition_vector_doc::NodeId(2002), instance)));
        children.push(picture(2003, "photo"));
        let whole = drawing.save_package().expect("a package");
        let missing = |file: &[u8]| {
            let opened = VectorDocument::open("Drawing.kvector", file).expect("opens");
            let mut kinds = BTreeMap::new();
            doc_of(&opened).walk(|node| _ = kinds.insert(node.id.0.to_string(), node.kind_word()));
            let found = opened.check().into_iter().filter(|found| found.code == "vector.missing-image");
            found
                .map(|found| {
                    let object = found.target.object_id.expect("an object");
                    (kinds[object.as_str().expect("an id")], found.message)
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(missing(&whole), Vec::new());
        let mut parts = kition_vector_format::read(&whole).expect("reads");
        let lost = [&in_symbol, &small].map(|bytes| kition_kit::kdm::asset::sha256_hex(bytes));
        parts.extra.retain(|(name, _)| !lost.iter().any(|hash| name.ends_with(hash)));
        let without = kition_vector_format::write(&parts).expect("writes");
        let found = missing(&without);
        assert_eq!(found.iter().map(|(kind, _)| *kind).collect::<BTreeSet<_>>(), BTreeSet::from(["image", "symbolInstance"]), "{found:?}");
        assert!(found.iter().any(|(_, message)| message.starts_with("The symbol \"Logo\" shows an image")), "{found:?}");
        for place in ["The symbol \"Logo\"", "Object 2003"] {
            let preview = format!("{place} shows the small preview of an image");
            assert!(found.iter().any(|(_, message)| message.starts_with(&preview)), "{place}: {found:?}");
        }

        // The images are in the file again: a reread takes them, and the next save holds them.
        let mut open = VectorDocument::open("Drawing.kvector", &without).expect("opens");
        assert_eq!(open.reconcile_reread(&VectorDocument::open("Drawing.kvector", &whole).expect("opens")), Ok(true));
        let saved = open.save_package().expect("a package");
        assert_eq!(missing(&saved), Vec::new());
        let held = kition_vector_format::read(&saved).expect("reads").extra;
        assert!(lost.iter().all(|hash| held.iter().any(|(name, _)| name.ends_with(hash))));
    }

    #[test]
    fn reports_empty_groups_stray_points_and_missing_fonts() {
        let mut drawing = drawing();
        let id = rect(&mut drawing, 20.0, 10.0);
        let doc = doc_mut(&mut drawing);
        let node = doc.node(kition_vector_doc::NodeId(id)).expect("rectangle").clone();
        let mut group = node.clone();
        group.id = kition_vector_doc::NodeId(id + 1000);
        group.kind = NodeKind::Group { children: Vec::new(), clip: false };
        let mut point = node.clone();
        point.id = kition_vector_doc::NodeId(id + 1001);
        if let NodeKind::Path { path, .. } = &mut point.kind {
            let mut bez = kition_vector_geom::BezPath::new();
            bez.move_to((30.0, 30.0));
            *path = kition_vector_geom::PathData::from_bezpath(&bez);
        }
        let NodeKind::Layer { children, .. } = &mut std::sync::Arc::make_mut(&mut doc.layers[0]).kind else { panic!("a layer") };
        children.extend([group, point].map(std::sync::Arc::new));
        let mut found = codes(&drawing);
        found.sort();
        assert_eq!(found, ["vector.empty-group", "vector.stray-point"]);

        let mut drawing = self::drawing();
        drawing.execute("text.add", json!({ "x": 20, "y": 40, "text": "Hello" })).expect("text");
        assert_eq!(codes(&drawing), Vec::<String>::new());
        let missing: Vec<_> = check(doc_of(&drawing), &mut |_| false, &mut |_| true).into_iter().map(|d| d.code).collect();
        assert_eq!(missing, ["vector.font-substituted"]);
    }

    #[test]
    fn caps_each_code_and_says_how_many_more() {
        let mut drawing = drawing();
        let id = rect(&mut drawing, 20.0, 10.0);
        let doc = doc_mut(&mut drawing);
        let node = doc.node(kition_vector_doc::NodeId(id)).expect("rectangle").clone();
        let groups: Vec<_> = (0..PER_CODE as u64 + 3)
            .map(|n| {
                let mut group = node.clone();
                group.id = kition_vector_doc::NodeId(id + 1000 + n);
                group.kind = NodeKind::Group { children: Vec::new(), clip: false };
                std::sync::Arc::new(group)
            })
            .collect();
        let NodeKind::Layer { children, .. } = &mut std::sync::Arc::make_mut(&mut doc.layers[0]).kind else { panic!("a layer") };
        children.extend(groups);
        let found = check(doc_of(&drawing), &mut |_| true, &mut |_| true);
        assert_eq!(found.iter().filter(|d| d.code == "vector.empty-group").count(), PER_CODE);
        let truncated: Vec<_> = found.iter().filter(|d| d.code == "vector.truncated").collect();
        assert_eq!(truncated.len(), 1);
        assert!(truncated[0].message.starts_with("3 more `vector.empty-group`"));
    }
}
