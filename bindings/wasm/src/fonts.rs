//! The fonts a drawing is set in that the engine has not got: those installed where the host runs,
//! which it lends (engine contract E9b), and the files of the kit's own package (E9c).
//!
//! Reading an SVG, a PDF or an EPS file places its text by its width, so a drawing opened before a
//! font of its text came is read again once it is here ([`VectorDocument::follow_fonts`]).

use std::cell::OnceCell;
use std::ops::{Deref, DerefMut};
use std::sync::Arc;

use kition_kit::fonts::{FontFamilyEntry, FontFile, FontUse};
use kition_kit::kdm::comments_part::KitionComments;
use kition_vector_doc::{CharStyle, Document, Node, NodeKind, TextObject};
use kition_vector_engine::cmd::fileio;
use kition_vector_text::{FontDb, need_fonts, style_italic, style_weight};
use serde_json::Value;

use crate::VectorDocument;

/// A value another takes the place of behind a shared reference: a host asks what a drawing shows
/// without changing it, and fonts may have come since. The one it follows is dropped at the next
/// change.
pub(crate) struct Renewable<T> {
    value: T,
    next: OnceCell<Box<Renewable<T>>>,
}

impl<T> Renewable<T> {
    pub fn new(value: T) -> Self {
        Self { value, next: OnceCell::new() }
    }

    fn last(&self) -> &Self {
        let mut last = self;
        while let Some(next) = last.next.get() {
            last = next;
        }
        last
    }

    fn renew(&self, value: T) {
        // The last one has no next.
        let _ = self.last().next.set(Box::new(Self::new(value)));
    }

    fn into_inner(mut self) -> T {
        while let Some(next) = self.next.take() {
            self = *next;
        }
        self.value
    }
}

impl<T> Deref for Renewable<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.last().value
    }
}

impl<T> DerefMut for Renewable<T> {
    fn deref_mut(&mut self) -> &mut T {
        while let Some(next) = self.next.take() {
            *self = *next;
        }
        &mut self.value
    }
}

/// The KDM state a host stored for a file, as [`VectorDocument::open_with_kdm_state_keeping`] takes it.
#[derive(Clone, Copy)]
pub(crate) struct Stored<'a> {
    pub snapshot: &'a [u8],
    pub blobs: &'a [u8],
    pub file_unchanged: bool,
}

/// What a drawing was opened from, kept while fonts it is set in may still come.
pub(crate) struct Opening {
    bytes: Vec<u8>,
    stored: Option<(Vec<u8>, Vec<u8>, bool)>,
    /// The comments parts brought in since.
    comments: Vec<KitionComments>,
    /// The drawing as it was opened: once it is another one, it is not read again.
    drawing: Arc<Document>,
}

fn font_use(style: &CharStyle) -> FontUse {
    FontUse {
        font_family: style.font_family.clone(),
        weight: Some(style_weight(&style.font_style) as u16),
        italic: Some(style_italic(&style.font_style)),
    }
}

/// Runs `each` on every text of the drawing's layers and symbols.
fn each_text<'a>(doc: &'a Document, mut each: impl FnMut(&'a TextObject)) {
    let mut of = |node: &'a Node| {
        if let NodeKind::Text(text) = &node.kind {
            each(text);
        }
    };
    doc.walk(&mut of);
    doc.symbols.iter().for_each(|symbol| symbol.art.walk(&mut of));
}

/// The families the drawing's text names, each with its weights and slants.
fn named(doc: &Document) -> Vec<FontUse> {
    let mut uses: Vec<FontUse> = Vec::new();
    each_text(doc, |text| {
        for run in text.runs.iter().filter(|run| !run.style.font_family.is_empty()) {
            let font = font_use(&run.style);
            if !uses.contains(&font) {
                uses.push(font);
            }
        }
    });
    uses
}

/// Commands whose `text` is set nowhere: what they look for or describe.
const NOT_SET: &[&str] = &["edit.find", "edit.replace", "object.slice.options"];

/// The fonts of the text `command` sets, whose size its answer and the drawing keep: the families
/// it names, for the host, and what the kit's own package has for the text, which
/// [`VectorDocument::package_fonts_needed`] names then.
pub(crate) fn command_fonts(command: &str, params: &Value) -> Vec<FontUse> {
    let mut uses = Vec::new();
    // It lists styles and sets nothing.
    if command != "text.fontList" {
        needed_by(command, params, &mut uses);
    }
    uses
}

fn needed_by(command: &str, params: &Value, uses: &mut Vec<FontUse>) {
    let fonts = FontDb::global();
    match params {
        Value::Object(fields) => {
            let given = |name: &str| fields.get(name).and_then(Value::as_str).filter(|value| !value.is_empty());
            // One of several commands run together.
            if let (Some(step), Some(params)) = (given("command"), fields.get("params")) {
                return needed_by(step, params, uses);
            }
            let family = given("fontFamily");
            let font_style = given("fontStyle").unwrap_or("Regular");
            if let Some(family) = family {
                uses.push(font_use(&CharStyle { font_family: family.to_owned(), font_style: font_style.to_owned(), ..Default::default() }));
            }
            // With a family the host has, no stand-in for it is read.
            let shipped = family.filter(|family| !fonts.is_lendable(family) && fonts.has_family(family));
            let text = given("replacement").or(given("text").filter(|_| !NOT_SET.contains(&command)));
            if shipped.is_some() || text.is_some() {
                let mut style = CharStyle { font_style: font_style.to_owned(), ..Default::default() };
                if let Some(family) = shipped {
                    style.font_family = family.to_owned();
                }
                need_fonts(fonts, &TextObject::point(kition_vector_geom::Point::ZERO, text.unwrap_or(" "), style));
            }
            let file = given("dataBase64").and_then(kition_vector_format::base64_decode).map(|bytes| (given("name").unwrap_or("Untitled"), bytes));
            for (name, bytes) in file.into_iter().chain(given("svg").map(|svg| ("Clipboard.svg", svg.as_bytes().to_vec()))) {
                needed_by_file(name, &bytes, uses);
            }
            // The font a command replaces is the drawing's.
            let nested = fields.iter().filter(|(name, value)| *name != "from" && (value.is_object() || value.is_array()));
            nested.for_each(|(_, value)| needed_by(command, value, uses));
        }
        Value::Array(values) => values.iter().for_each(|value| needed_by(command, value, uses)),
        _ => {}
    }
}

/// The fonts of the text of a file a command brings in, which is placed by its width as it is read.
fn needed_by_file(name: &str, bytes: &[u8], uses: &mut Vec<FontUse>) {
    if fileio::detect(name, bytes).is_none_or(|format| format.raster) {
        return;
    }
    // One it cannot read is refused by the command.
    let Ok(file) = fileio::load(name, bytes) else { return };
    each_text(&file.doc, |text| {
        need_fonts(FontDb::global(), text);
    });
    uses.extend(named(&file.doc));
}

pub(crate) fn add_fonts(files: Vec<FontFile>) -> usize {
    FontDb::global().add_lent_fonts(files.into_iter().map(|file| (file.bytes, file.indices)).collect())
}

pub(crate) fn set_font_families(families: &[FontFamilyEntry]) {
    FontDb::global().set_lendable(families.iter().map(|entry| (entry.font_family.clone(), entry.local_name.clone())).collect());
}

pub(crate) fn add_package_font(file: &str, bytes: Vec<u8>) -> usize {
    FontDb::global().add_package_font(file, bytes)
}

impl VectorDocument {
    /// The families the drawing's text names.
    pub(crate) fn fonts_named(&self) -> Vec<FontUse> {
        self.session.active().map(|state| named(&state.doc)).unwrap_or_default()
    }

    /// The files of the package's `resources/fonts/` folder the drawing needs and the engine has not got.
    pub(crate) fn package_fonts_needed(&self) -> Vec<String> {
        self.follow_fonts();
        self.seek_fonts();
        FontDb::global().package_wants().into_iter().map(str::to_owned).collect()
    }

    /// Asks for the files of the package the drawing's text is set in, once for each change of the
    /// fonts there are. An edit lays its text out right away, which asks for what it needs.
    fn seek_fonts(&self) {
        let fonts = FontDb::global();
        let now = fonts.generation();
        if fonts.is_from_package() && self.fonts_sought.replace(Some(now)) != Some(now) {
            let Some(state) = self.session.active() else { return };
            each_text(&state.doc, |text| {
                need_fonts(fonts, text);
            });
        }
    }

    /// After the drawing was opened from `bytes` (and the KDM state `stored`): keeps them when a
    /// font of its text is not here, for [`Self::follow_fonts`].
    pub(crate) fn wait_for_fonts(&mut self, bytes: &[u8], stored: Option<Stored<'_>>) {
        let fonts = FontDb::global();
        self.seek_fonts();
        self.fonts.set(fonts.generation());
        let Some(state) = self.session.active() else { return };
        let waits = !fonts.package_wants().is_empty() || named(&state.doc).iter().any(|font| !fonts.has_family(&font.font_family));
        self.opening = std::cell::RefCell::new(waits.then(|| Opening {
            bytes: bytes.to_vec(),
            stored: stored.map(|stored| (stored.snapshot.to_vec(), stored.blobs.to_vec(), stored.file_unchanged)),
            comments: Vec::new(),
            drawing: Arc::clone(&state.doc),
        }));
    }

    /// A comments part was brought into the drawing: also when it is read again.
    pub(crate) fn keep_comments_part(&mut self, part: &KitionComments) {
        if let Some(opening) = self.opening.get_mut() {
            opening.comments.push(part.clone());
            if let Some(state) = self.session.active() {
                opening.drawing = Arc::clone(&state.doc);
            }
        }
    }

    /// The session, for what a host keeps of the drawing's KDM state or writes to it: from then on
    /// the drawing is that state's, and is not read again.
    pub(crate) fn shared(&mut self) -> &mut kition_vector_engine::Session {
        self.opening.get_mut().take();
        &mut self.session
    }

    /// Reads the drawing again as it was opened when fonts came that its text is set in, once all it
    /// needs are here: its text is then placed and measured in them, as if they had been here all
    /// along. A drawing that was changed since keeps its place ([`Self::refresh_type`] lays its text
    /// out again).
    pub(crate) fn follow_fonts(&self) {
        let fonts = FontDb::global();
        if self.fonts.get() == fonts.generation() {
            return;
        }
        let Ok(mut opening) = self.opening.try_borrow_mut() else { return };
        let Some(from) = opening.as_ref() else { return };
        let Some(state) = self.session.active() else { return };
        if !Arc::ptr_eq(&state.doc, &from.drawing) || state.can_undo() || state.can_redo() {
            *opening = None;
            return;
        }
        self.seek_fonts();
        // In the middle of a gesture nothing moves under the pointer.
        if !fonts.package_wants().is_empty() || self.session.tool_busy() {
            return;
        }
        let read = match &from.stored {
            Some((snapshot, blobs, file_unchanged)) => {
                Self::read_with_kdm_state(&self.name, &from.bytes, Stored { snapshot, blobs, file_unchanged: *file_unchanged })
            }
            None => Self::read(&self.name, &from.bytes),
        };
        let Ok(mut again) = read else { return };
        for part in &from.comments {
            // What it could not take in then, it cannot now.
            let _ = again.session.reconcile_comments(part);
        }
        let mut session = again.session.into_inner();
        session.go_on_from(&self.session);
        self.session.renew(session);
        self.fonts.set(fonts.generation());
        self.renderer.replace(kition_vector_render::Renderer::new());
        self.snapshots.borrow_mut().clear();
        if let (Some(from), Some(state)) = (opening.as_mut(), self.session.active()) {
            from.drawing = Arc::clone(&state.doc);
        }
    }

    /// Before a command or a tool event: text already laid out follows the fonts that came since.
    pub(crate) fn settle_type(&mut self) {
        self.follow_fonts();
        let fonts = FontDb::global();
        if fonts.is_from_package() && self.fonts.get() != fonts.generation() {
            self.refresh_type();
        }
    }
}
