//! # kition-vector-kit
//!
//! The Vector engine for Kition's in-page editor, on the Kition SDK. [`VectorDocument`]
//! implements [`KitDocument`] for a Kition Vector drawing (`.kvector`, and the formats
//! Kition Vector opens: SVG, PDF, AI, EPS), and [`KitTools`] for Kition Vector's own tools, so the
//! host runs the engine's selection, pen, shape, and type tools unchanged.
//!
//! Document pixels are points, measured from the top-left of the drawing's extent: the artboards'
//! union, grown to take in art that lies off them (the pasteboard, [`pasteboard`]).
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

use std::cell::{Cell, RefCell};

mod address;
pub mod agent_text;
pub mod check;
mod collab;
mod comments;
#[cfg(test)]
mod conformance;
mod cursors;
pub mod document_text;
mod files;
mod fonts;
pub mod gate;
pub mod hosting;
mod live;
mod params;
mod pass;
mod place;
mod rests;
#[cfg(not(target_arch = "wasm32"))]
pub mod sample;
mod selection;
mod typing;
mod viewing;

use kition_kit::raster::{self, Frame};
use kition_kit::tools::{KitTools, PointerAction, ToolInfo, ToolMods, ToolOverlay, ToolPointer, ToolRequest, ToolResponse};
use kition_kit::{KitCommand, KitDocument, MAX_RENDER_SIDE};
use kition_vector_engine::{Session, command_specs};
use kition_vector_engine::{UiRequest, ViewInfo};
use kition_vector_geom::{Affine, Point, Rect};
use kition_vector_render::{RenderOptions, Renderer};
use kition_vector_tools::{Mods, Overlay, PointerEvent, PointerKind, ToolKey};
use serde_json::{Value, json};

/// One open Kition Vector drawing.
pub struct VectorDocument {
    session: fonts::Renewable<Session>,
    name: String,
    renderer: RefCell<Renderer>,
    /// Where the pointer hovers, for the hover highlight.
    hover: Option<Point>,
    #[cfg(target_arch = "wasm32")]
    property_edit: Option<u32>,
    /// The editor states [`KitDocument::editor_state`] answered lately, by their `session`
    /// digest: what the JSON cannot carry (the current paint, Transform Again) comes back from here.
    snapshots: RefCell<Vec<(Value, kition_vector_engine::editor_state::EditorSnapshot)>>,
    /// What the steps of a run the guard is asking about select ([`pass`]).
    pass: pass::Pass,
    /// The extent while a tool's gesture lasts: its top-left stays put, so the document pixels a
    /// drag goes on sending keep meaning the same points ([`VectorDocument::bounds`]).
    held: Cell<Option<Rect>>,
    /// The modifier keys of the last pointer event: the cursor shows what they make a click do.
    mods: Mods,
    /// The keys the active tool takes now ahead of their shortcuts (`toolKeys` in `inspect()`).
    claims: Vec<&'static str>,
    /// The area the last tool event changed, when only the moved selection's ([`KitTools::take_damage`]).
    damage: Option<kition_kit::tools::ToolDamage>,
    /// The view's zoom the last tool event came at.
    zoom: f64,
    /// What the Type tool edits (`typing` in `inspect()`), kept with `claims`.
    editing: typing::Editing,
    /// The View menu's toggles (`view` in `inspect()`, [`viewing`]).
    toggles: viewing::Toggles,
    /// Where the canvas window is, as the page last said.
    screen: Option<viewing::Screen>,
    /// What the opened `.kvector` file held beside the drawing ([`FileParts`]).
    file: FileParts,
    /// The drawing's own file is an SVG carrying its editing data: made as a `.svg`, or opened from
    /// an SVG whose editing data restored it. Its save writes such an SVG again; a drawing read
    /// from any other SVG saves as `.kvector`, never over that file.
    own_svg: bool,
    /// How many times a comment was written ([`comments`]), and how many of these the file has: its
    /// file keeps the threads, so one written since has something to save.
    comments_written: u64,
    comments_saved: u64,
    /// What the last save took ([`Taken`]), until [`KitDocument::mark_saved`] says that it was written.
    taken: RefCell<Option<Taken>>,
    /// What the person the editor serves may do with comments (`setCommentRole`, KitCommon
    /// CM-C12): every comment command runs with it.
    comment_role: kition_kit::comments::Role,
    /// The display name of the person the editor serves (`setCommentName`, KitCommon CM-C12): a
    /// comment whose author is only a name is theirs when it is this name.
    comment_name: Option<String>,
    /// What the drawing was opened from, while fonts its text is set in may still come ([`fonts`]).
    opening: RefCell<Option<fonts::Opening>>,
    /// The fonts there were ([`kition_vector_text::FontDb::generation`]) when its text was laid out.
    fonts: Cell<u64>,
    /// The fonts there were when it last looked for the ones it needs.
    fonts_sought: Cell<Option<u64>>,
}

/// What a save encoded, so that marking the drawing saved counts that and not what the drawing has
/// come to be since: a drag cut short, a live session begun, a comment written.
struct Taken {
    /// The engine's document it is of ([`kition_vector_engine::DocState::uid`]).
    uid: u64,
    drawing: std::sync::Arc<kition_vector_doc::Document>,
    comments_written: u64,
}

/// What a `.kvector` file held beside the drawing, which a save of it writes again: its other
/// entries (kept byte for byte, `KitModel` M25), the ICC files of the profiles it embeds (carried
/// while the drawing names them), and whether it was a package (a copy carrying the
/// bytes of the assets it names, for a process with no host to keep them: a save of it carries them
/// too).
#[derive(Clone, Debug, Default)]
pub(crate) struct FileParts {
    entries: Vec<(String, Vec<u8>)>,
    package: bool,
    /// In a process no host keeps assets for ([`hosting::package_every_file`]): the assets a file
    /// that is no package names, which the person's host keeps.
    named: std::collections::BTreeSet<String>,
}

impl FileParts {
    /// The parts of `bytes` when they are a `.kvector` file, else none.
    pub(crate) fn of(bytes: &[u8]) -> Self {
        match kition_vector_format::read(bytes) {
            Ok(file) => {
                let package = kition_vector_format::is_package(&file.extra);
                let profiles = if package { kdm_model::file::named_profiles(&file.content) } else { Default::default() };
                let kept = |name: &str| name.strip_prefix(kition_vector_format::PACKED).is_none_or(|hash| profiles.contains(hash));
                Self {
                    package,
                    named: if hosting::packages_every_file() && !package { kdm_model::file::named_assets(&file.content) } else { Default::default() },
                    entries: file.extra.into_iter().filter(|(name, _)| kept(name)).collect(),
                }
            }
            Err(_) => Self::default(),
        }
    }

    /// The parts of the file `name` holds: a `.kvector`'s, or those of the `.kvector` file an
    /// SVG carries as its editing data; and, when `name` is such an SVG (its editing data intact
    /// and readable), that `.kvector` file.
    pub(crate) fn of_file(name: &str, bytes: &[u8]) -> (Self, Option<Vec<u8>>) {
        if extension(name) != "svg" {
            return (Self::of(bytes), None);
        }
        match kition_vector_engine::cmd::fileio::svg_editing_package(bytes) {
            Some(native) if kition_vector_format::read(&native).is_ok() => (Self::of(&native), Some(native)),
            _ => (Self::default(), None),
        }
    }
}

/// Why `what`: `count` images of the drawing are only named here ([`VectorDocument::carry`]).
fn images_elsewhere(what: &str, count: usize) -> String {
    let (images, them) = if count == 1 { ("an image", "it") } else { ("images", "them") };
    format!(
        "{what}: it shows {images} whose pixels are not here (the person's editor keeps {them}), and a file cannot carry one image and lack another; open the drawing in the editor to add images"
    )
}

/// Why the file of `state` opened as plain artwork although it carries the drawing's editing data.
fn editing_data_unused(state: &kition_vector_engine::DocState) -> Option<&'static str> {
    state.read_from.as_ref()?.editing_data_unused
}

/// The extension of the file `name`, lower case, without its dot (empty when it has none).
fn extension(name: &str) -> String {
    std::path::Path::new(name).extension().map(|extension| extension.to_string_lossy().to_ascii_lowercase()).unwrap_or_default()
}

/// The places in `inspect()` that are the editing session, not the drawing (Kit Process Protocol
/// section 7a): what an agent's call saves and puts back, and kition-headless's volatile keys.
pub const EDITOR_STATE: &[&str] = &[
    "/currentLayer",
    "/layerRows",
    "/isolation",
    "/selection",
    "/selectionFrame",
    "/targetObject",
    "/tool",
    "/toolKeys",
    "/paint",
    "/typing",
    "/view",
    "/canAutosave",
    "/ownFormat",
    "/editingDataUnused",
    "/imagesMissing",
];

/// The keys a tool may take ahead of their shortcuts (`Tool::claims_key`), as the page names them.
const CLAIMABLE: &[(&str, ToolKey)] = &[
    ("Enter", ToolKey::Enter),
    ("Backspace", ToolKey::Backspace),
    ("Delete", ToolKey::Delete),
    ("ArrowUp", ToolKey::Up),
    ("ArrowDown", ToolKey::Down),
    ("ArrowLeft", ToolKey::Left),
    ("ArrowRight", ToolKey::Right),
    ("Tab", ToolKey::Tab),
    ("Home", ToolKey::Home),
    ("End", ToolKey::End),
    ("[", ToolKey::BracketLeft),
    ("]", ToolKey::BracketRight),
];

/// How far past the artboards art off them may take the extent (points, each side): the
/// pasteboard's size.
const PASTEBOARD_REACH: f64 = 16_384.0;
/// The extent grows past the artboards in steps of this many points, so art nudged about off them
/// seldom moves the document's origin.
const PASTEBOARD_STEP: f64 = 72.0;
/// The margin kept around art off the artboards (points), for its anti-aliased edges.
const PASTEBOARD_MARGIN: f64 = 18.0;

/// The area the canvas shows: the artboards `boards`, grown on each side where `art` lies past
/// them, by whole [`PASTEBOARD_STEP`]s taking in a [`PASTEBOARD_MARGIN`], at most
/// [`PASTEBOARD_REACH`]. Art on the artboards leaves them as they are.
fn pasteboard(boards: Rect, art: Option<Rect>) -> Rect {
    let Some(art) = art.filter(|art| [art.x0, art.y0, art.x1, art.y1].iter().all(|v| v.is_finite())) else { return boards };
    let grow = |past: f64| {
        if past <= 0.0 { 0.0 } else { (((past + PASTEBOARD_MARGIN) / PASTEBOARD_STEP).ceil() * PASTEBOARD_STEP).min(PASTEBOARD_REACH) }
    };
    Rect::new(
        boards.x0 - grow(boards.x0 - art.x0),
        boards.y0 - grow(boards.y0 - art.y0),
        boards.x1 + grow(art.x1 - boards.x1),
        boards.y1 + grow(art.y1 - boards.y1),
    )
}

fn engine_error(error: impl std::fmt::Display) -> String {
    error.to_string()
}

impl VectorDocument {
    /// Refuses a parameter `command` does not take (a typo or a guessed name) before it runs,
    /// naming the one it resembles, instead of running without it (engine rule E7a). The schemas
    /// are the ones the catalogue offers agents, read once.
    pub(crate) fn refuse_unknown(&self, command: &str, params: &Value) -> Result<(), String> {
        static SCHEMAS: std::sync::OnceLock<std::collections::HashMap<String, Value>> = std::sync::OnceLock::new();
        let schemas = SCHEMAS.get_or_init(|| self.commands().into_iter().filter_map(|command| Some((command.id, command.schema?))).collect());
        schemas.get(command).map_or(Ok(()), |schema| kition_kit::schema::refuse_unknown(command, schema, params))
    }

    /// The check kition-headless gives every call, for a call through the person's editor that an
    /// agent (`agent`: the commands an agent is offered) or the host makes: a parameter the
    /// command's schema does not name, or a value in a form it does not take, is refused before
    /// anything changes. A person's own calls keep [`Self::refuse_unknown`] alone.
    pub(crate) fn check_call(&self, command: &str, params: &Value, agent: bool) -> Result<(), String> {
        type Schemas = std::collections::HashMap<String, Value>;
        static OFFERED: std::sync::OnceLock<Schemas> = std::sync::OnceLock::new();
        static LISTED: std::sync::OnceLock<Schemas> = std::sync::OnceLock::new();
        let schemas_of = |list: Vec<KitCommand>| -> Schemas { list.into_iter().filter_map(|command| Some((command.id, command.schema?))).collect() };
        let schemas = if agent || hosting::agent_face() {
            OFFERED.get_or_init(|| schemas_of(self.agent_commands()))
        } else {
            LISTED.get_or_init(|| schemas_of(self.commands()))
        };
        schemas.get(command).map_or(Ok(()), |schema| gate::check_params(command, schema, params))
    }

    /// A document over a session the caller set up (its active drawing is the one shown).
    fn from_session(session: Session, name: &str) -> Self {
        Self {
            session: fonts::Renewable::new(session),
            name: name.to_owned(),
            renderer: RefCell::new(Renderer::new()),
            hover: None,
            #[cfg(target_arch = "wasm32")]
            property_edit: None,
            snapshots: RefCell::new(Vec::new()),
            pass: pass::Pass::default(),
            held: Cell::new(None),
            mods: Mods::default(),
            claims: Vec::new(),
            damage: None,
            zoom: 1.0,
            editing: typing::Editing::default(),
            toggles: viewing::Toggles::default(),
            screen: None,
            file: FileParts::default(),
            own_svg: false,
            comments_written: 0,
            comments_saved: 0,
            taken: RefCell::new(None),
            comment_role: kition_kit::comments::Role::Edit,
            comment_name: None,
            opening: RefCell::new(None),
            fonts: Cell::new(kition_vector_text::FontDb::global().generation()),
            fonts_sought: Cell::new(None),
        }
    }

    /// The drawing the file `name` holds, read with the fonts there are now ([`KitDocument::open`]).
    pub(crate) fn read(name: &str, bytes: &[u8]) -> Result<Self, String> {
        let mut session = kit_session();
        let opened =
            session.execute("file.open", &json!({ "name": name, "dataBase64": kition_vector_format::base64_encode(bytes) })).map_err(engine_error)?;
        let mut doc = Self::from_session(session, name);
        doc.adopt_file(name, bytes, opened.get("restored").and_then(Value::as_bool) == Some(true));
        Ok(doc)
    }

    /// Takes on the file `name` the drawing was opened from: what it held beside the drawing, and
    /// whether it is an SVG carrying the drawing's editing data (`restored`: the engine opened the
    /// drawing from that data), whose save writes such an SVG again, the document's own format.
    pub(crate) fn adopt_file(&mut self, name: &str, bytes: &[u8], restored: bool) {
        let (parts, native) = FileParts::of_file(name, bytes);
        self.file = parts;
        let native = native.filter(|_| restored);
        // The comment threads the file keeps beside the drawing: its first KDM state starts with them.
        let threads = match (&native, extension(name).as_str()) {
            (Some(native), _) => kdm_model::file::threads_of(native),
            (None, "svg") => Vec::new(),
            (None, _) => kdm_model::file::threads_of(bytes),
        };
        if let Some(state) = self.session.active_mut() {
            state.keep_comment_threads(threads);
        }
        self.set_own_svg(native.is_some());
        // The drawing keeps the title its editing data holds, as a `.kvector` drawing keeps its own
        // (the engine names a drawing opened from an SVG after the file): saved again unchanged,
        // the SVG is the same bytes.
        let title = native.and_then(|native| kdm_model::file::load(&native).ok()).map(|drawing| drawing.title).filter(|title| !title.is_empty());
        if let Some(title) = title
            && let Some(state) = self.session.active_mut()
            && state.doc.title != title
        {
            std::sync::Arc::make_mut(&mut state.doc).title = title;
            state.mark_saved();
        }
    }

    /// Makes an SVG with the drawing's editing data the drawing's own file, or not: the format its
    /// save writes, and the engine's own format for it (`file.formatOptions` answers `svg`).
    fn set_own_svg(&mut self, own_svg: bool) {
        self.own_svg = own_svg;
        if let Some(state) = self.session.active_mut() {
            state.format = if own_svg { "svg" } else { "kvector" };
        }
    }

    /// The drawing as a `.kvector` package: the file [`KitDocument::save`] writes, carrying the
    /// bytes of every asset its content names, for a process with no host to keep them (a
    /// conformance fixture, a sample, a case input, a copy for a worker).
    pub fn save_package(&self) -> Result<Vec<u8>, String> {
        let state = self.active()?;
        let extras = kdm_model::file::Extras { entries: &self.file.entries, profiles: None };
        kdm_model::file::encode_with_threads(&state.doc, kdm_model::file::Carry::Everything, extras, &state.comment_threads())
            .map_err(|error| error.to_string())
    }

    /// Which assets the `.kvector` file a save writes carries: none where a host keeps them, every
    /// one in a package. The headless kit writes a package, but for a drawing with images the
    /// person's host keeps and this process lacks: that file goes on naming its images and carries
    /// none, since a host gives a drawing all of its images or none. A package that lacks an image
    /// stays a package: it carries what it has and names the other.
    fn carry(&self, drawing: &kition_vector_doc::Document) -> Result<kdm_model::file::Carry<'static>, String> {
        use kdm_model::file::Carry;
        if !hosting::packages_every_file() {
            return Ok(if self.file.package { Carry::Everything } else { Carry::Nothing });
        }
        let (elsewhere, here) = kdm_model::file::elsewhere_and_here(drawing);
        if elsewhere.is_empty() || self.file.package {
            return Ok(Carry::Everything);
        }
        if here.is_subset(&self.file.named) {
            return Ok(Carry::Nothing);
        }
        Err(images_elsewhere("the drawing cannot be saved with a new image", elsewhere.len()))
    }

    /// Whether the drawing's file carries its images: a package, and an SVG with the drawing's
    /// editing data.
    fn carries_images(&self) -> bool {
        self.file.package || self.own_svg
    }

    /// The drawing's check, for an agent or the person ([`check::check_as`]).
    fn check_as(&self, agent: bool) -> Vec<kition_kit::diagnostics::Diagnostic> {
        let fonts = kition_vector_text::FontDb::global();
        self.active()
            .map(|state| {
                check::check_as(&state.doc, &mut |family| fonts.has_family(family), &mut |c| fonts.can_draw(c), agent, self.carries_images())
            })
            .unwrap_or_default()
    }

    /// The file of the drawing `state` holds, as [`KitDocument::save`] writes it: an SVG carrying its
    /// editing data (`svg`), or a `.kvector` ([`Self::carry`]).
    fn encode(&self, state: &kition_vector_engine::DocState, svg: bool) -> Result<Vec<u8>, String> {
        let extras = kdm_model::file::Extras { entries: &self.file.entries, profiles: None };
        let threads = state.comment_threads();
        let checkpoint = match state.kdm().filter(|kdm_state| kdm_state.live()) {
            Some(kdm_state) => Some(kdm_state.checkpoint_document().map_err(engine_error)?),
            None => None,
        };
        let drawing = checkpoint.as_ref().unwrap_or(&state.doc);
        if svg {
            // The drawing as a read of its file gives it (kdm-model's file form: a symbol's art
            // numbered by the read, graphic styles by position), so the SVG of a drawing opened
            // from it and saved unchanged is the same bytes, markup and editing data alike.
            let package = |drawing: &kition_vector_doc::Document| {
                kdm_model::file::encode_with_threads(drawing, kdm_model::file::Carry::Everything, extras, &threads).map_err(|error| error.to_string())
            };
            let settled = kdm_model::file::load(&package(drawing)?).map_err(|error| error.to_string())?;
            return kition_vector_engine::cmd::fileio::svg_with_editing_data(&settled, &package(&settled)?);
        }
        let carry = self.carry(drawing)?;
        kdm_model::file::encode_with_threads(drawing, carry, extras, &threads).map_err(|error| error.to_string())
    }

    /// The drawing, in the fonts there are now.
    fn active(&self) -> Result<&kition_vector_engine::DocState, String> {
        self.follow_fonts();
        self.session.active().ok_or_else(|| "no document is open".to_owned())
    }

    /// The artboards' union in pixels.
    fn artboards(&self) -> Rect {
        let Ok(state) = self.active() else { return Rect::new(0.0, 0.0, 612.0, 792.0) };
        let mut boards = state.doc.artboards.iter().map(|board| board.rect);
        let first = boards.next().unwrap_or(Rect::new(0.0, 0.0, 612.0, 792.0));
        boards.fold(first, |all, board| all.union(board))
    }

    /// The area document pixels cover, in pixels: the artboards and the art off them
    /// ([`pasteboard`]). While a gesture lasts its top-left holds where the gesture began (the
    /// page goes on sending the drag in those pixels); it may still grow right and down.
    fn bounds(&self) -> Rect {
        let live = pasteboard(self.artboards(), self.active().ok().and_then(|state| state.doc.art_bounds()));
        match self.held.get() {
            Some(held) => Rect::new(held.x0, held.y0, live.x1.max(held.x0 + 1.0), live.y1.max(held.y0 + 1.0)),
            None => live,
        }
    }

    /// The keys the active tool takes ahead of their shortcuts now, and what the Type tool edits,
    /// asked after every event and command, for `inspect()`.
    fn ask_claims(&mut self, zoom: f64) {
        let view = self.view(zoom);
        self.zoom = view.zoom;
        let session = &mut self.session;
        self.claims = CLAIMABLE.iter().filter(|(_, key)| session.tool_claims_key(*key, view)).map(|(name, _)| *name).collect();
        self.editing = typing::editing(session, view);
    }

    /// After a command: it may change the keys the active tool takes (the artboards a Delete
    /// removes, a gradient stop selected).
    pub(crate) fn after_command(&mut self) {
        self.ask_claims(self.zoom);
    }

    /// The format of the file the drawing was read from, where a save of the drawing may write over
    /// that file: what the file is, by its content, is what the save writes. A `.kvector`, an SVG
    /// whose editing data gave the drawing, and the kind a new drawing's name says. `None` for a
    /// file of another format, whatever its name: only an export or a new file holds the drawing.
    fn own_format(&self, state: &kition_vector_engine::DocState) -> Option<&'static str> {
        let extension = extension(&self.name);
        let native = extension.is_empty() || kition_vector_format::is_native_ext(&extension);
        let (as_native, as_svg) = match &state.read_from {
            None => (native, self.own_svg),
            Some(from) if from.format == "kvector" => (native, false),
            Some(from) => (false, self.own_svg && from.format == "svg" && from.restored),
        };
        if as_svg { Some("svg") } else { as_native.then_some("kvector") }
    }

    /// Whether the drawing may be written over its own file with nobody asking for it (the page's
    /// autosave): a new drawing, and one whose file is its own ([`Self::own_format`]). Not while a
    /// pattern is edited: the file would leave its tile out.
    fn may_save_itself(&self, state: &kition_vector_engine::DocState) -> bool {
        state.doc.pattern_edit.is_none() && self.own_format(state).is_some()
    }

    /// Refuses an agent's step that changes a file Vector does not write over, before it runs: an
    /// SVG another program made, and a file of another format somebody named `.kvector`. The save
    /// would fail after the steps. One rule for every call an agent makes, in the headless kit and
    /// through the person's editor, Undo and Redo among them. A person's own steps run: the person
    /// saves the drawing as a new `.kvector`.
    fn refuse_foreign_file(&self, command: &str, params: &Value) -> Result<(), String> {
        let writes = match command {
            "file.properties" => params.get("set").is_some(),
            _ => kition_vector_engine::agent::catalog::is_kept(command),
        };
        if writes { self.refuse_foreign_write() } else { Ok(()) }
    }

    /// The refusal of [`Self::refuse_foreign_file`], for a change that has no command.
    pub(crate) fn refuse_foreign_write(&self) -> Result<(), String> {
        let extension = extension(&self.name);
        let how = "To draw, make a new drawing with vector_create (an .svg or a .kvector); to change this one, ask the person to open it in Vector and save it as a";
        if extension == "svg" && !self.own_svg {
            return Err(format!(
                "not-allowed: `{}` was made or changed by another program, and Vector does not write over it. {how} .kvector",
                self.name
            ));
        }
        if kition_vector_format::is_native_ext(&extension) && self.session.active().is_some_and(|state| self.own_format(state).is_none()) {
            return Err(format!(
                "not-allowed: `{}` is a file of another format in spite of its name, and Vector does not write over it. {how} new .kvector",
                self.name
            ));
        }
        Ok(())
    }

    /// Both command entry points return a working copy under the open file's name.
    fn run_command(&mut self, command: &str, params: Value, origin: Option<&kition_vector_engine::Origin>) -> Result<Value, String> {
        self.settle_type();
        // Comments are beside the drawing: no undo step, and a person who may only comment writes
        // them. They are the person's editor's (an agent is not offered them yet).
        let agent_call = hosting::agent_face() || origin.is_some_and(|o| o.kind == kition_kit::kdm::OriginKind::Agent);
        if comments::is_comment(command) && !agent_call {
            self.pass.reset();
            return self.comment_command(command, &params, origin);
        }
        if self.session.read_only {
            let writes = match command {
                "file.properties" => params.get("set").is_some(),
                // A viewer's screen export skips the saved export settings.
                "file.exportForScreens" => false,
                _ => kition_vector_engine::find_command(command).is_some_and(mutates),
            };
            if writes {
                return Err(format!("read-only: the drawing cannot run {command}"));
            }
        }
        self.pass.reset();
        // The agent's face (the headless kit, and in the person's editor an agent's step, which
        // comes with an agent origin, and a host's through the tools): an offered command runs as
        // one engine call in its one form; a person's command is not run for an agent.
        let for_agent = origin.is_some_and(|o| o.kind == kition_kit::kdm::OriginKind::Agent);
        let in_face = kition_vector_engine::agent::catalog::is_kept(command) || kition_vector_engine::agent::catalog::PASSTHROUGH.contains(&command);
        let listed = in_face && origin.is_some_and(|o| kition_kit::dispatch::takes_listed_form(o.kind));
        // An agent's call of a command it is not offered is refused below as unknown.
        if (in_face || !for_agent)
            && origin.is_some_and(|o| matches!(o.kind, kition_kit::kdm::OriginKind::Agent | kition_kit::kdm::OriginKind::System))
        {
            self.check_call(command, &params, listed)?;
        }
        if command == "image.place" && hosting::packages_every_file() && !self.carries_images() {
            let (elsewhere, _) = kdm_model::file::elsewhere_and_here(&self.active()?.doc);
            if !elsewhere.is_empty() {
                return Err(images_elsewhere("not-allowed: no image is placed in this drawing", elsewhere.len()));
            }
        }
        if for_agent {
            self.refuse_foreign_file(command, &params)?;
        }
        if (hosting::agent_face() || for_agent || listed) && !matches!(command, "edit.undo" | "edit.redo") {
            if kition_vector_engine::agent::catalog::is_kept(command) {
                let call = kition_vector_engine::agent::wrap(command, params);
                let answer = match origin {
                    Some(origin) => self.session.execute_as(kition_vector_engine::agent::CALL, &call, origin),
                    None => self.session.execute(kition_vector_engine::agent::CALL, &call),
                }
                .map_err(engine_error);
                self.after_command();
                return answer;
            }
            if for_agent && !kition_vector_engine::agent::catalog::PASSTHROUGH.contains(&command) {
                return Err(format!(
                    "unknown-command: `{command}` is a command of the person's editor; vector_commands lists the commands an agent runs"
                ));
            }
        }
        self.refuse_unknown(command, &params)?;
        let answer = match origin {
            Some(origin) => self.session.execute_as(command, &params, origin),
            None => self.session.execute(command, &params),
        }
        .map_err(engine_error);
        self.after_command();
        let mut answer = answer?;
        if command == "file.saveCopy" && answer.get("dataBase64").is_some() {
            // The host can open a drawing under a different name from its embedded title.
            let stem = kition_vector_engine::cmd::fileio::file_stem(&self.name);
            answer["name"] = json!(format!("{stem} copy.kvector"));
        }
        Ok(answer)
    }

    /// The visual bounds of the selected objects, in pixels.
    fn selected_bounds(&self) -> Option<Rect> {
        let state = self.active().ok()?;
        state.doc.bounds_of(&state.selection.objects, true)
    }

    fn origin(&self) -> Point {
        let bounds = self.bounds();
        Point::new(bounds.x0, bounds.y0)
    }

    /// `width × height` straight-alpha pixels of the area at document pixel (`x`, `y`), `scale`
    /// screen pixels per drawing pixel, as on screen: artboards white (or the transparency grid), the
    /// View menu's Outline, Pixel Preview, Proof Colors and Overprint Preview.
    fn draw(&self, x: f64, y: f64, scale: f64, width: u32, height: u32) -> Result<Vec<u8>, String> {
        let mut pixels = if self.toggles.pixel_preview && scale > 1.0 {
            self.pixel_preview(x, y, scale, width, height)?
        } else {
            self.draw_art(x, y, scale, width, height)?
        };
        let state = self.active()?;
        if viewing::transparency_grid(state) && !self.toggles.outline {
            let dpr = self.screen.map_or(1.0, |screen| scale / screen.zoom);
            viewing::checker_under(&mut pixels, viewing::Tile { x, y, scale, width, height }, &state.doc, self.origin(), dpr);
        }
        Ok(kition_vector_render::Rendered { width, height, pixels }.to_straight())
    }

    /// The art of the area as [`Self::draw`] shows it, premultiplied, without the transparency grid.
    fn draw_art(&self, x: f64, y: f64, scale: f64, width: u32, height: u32) -> Result<Vec<u8>, String> {
        let state = self.active()?;
        let origin = self.origin();
        let view = Affine::scale(scale) * Affine::translate((-(origin.x + x), -(origin.y + y)));
        let outline = self.toggles.outline;
        let options = RenderOptions {
            // Outline shows the paths on white everywhere (the page draws the artboards' edges);
            // the transparency grid is drawn under the art in place of the artboards' white.
            artboards: !viewing::transparency_grid(state),
            outline,
            background: outline.then_some([255; 4]),
            // In isolation mode everything around the isolated group draws dimmed.
            isolated: state.isolation,
            proof: kition_vector_render::proof::active_proof(),
            overprint_preview: kition_vector_render::proof::overprint_preview_on(),
            mark_missing_images: true,
            ..Default::default()
        };
        let rendered =
            self.renderer.try_borrow_mut().map_err(|_| "the renderer is busy".to_owned())?.render(&state.doc, width, height, view, &options);
        Ok(rendered.pixels)
    }

    /// Pixel Preview zoomed in: the art drawn at one pixel per drawing pixel over the whole pixels the
    /// area covers, each shown as a square of `scale` screen pixels.
    fn pixel_preview(&self, x: f64, y: f64, scale: f64, width: u32, height: u32) -> Result<Vec<u8>, String> {
        let (x0, y0) = (x.floor(), y.floor());
        let span = |from: f64, size: u32| ((from + f64::from(size) / scale).ceil() - from.floor()).clamp(1.0, f64::from(MAX_RENDER_SIDE)) as u32;
        let (w, h) = (span(x, width), span(y, height));
        let art = self.draw_art(x0, y0, 1.0, w, h)?;
        let column = |i: u32| ((x + (f64::from(i) + 0.5) / scale).floor() - x0).clamp(0.0, f64::from(w - 1)) as usize;
        let columns: Vec<usize> = (0..width).map(column).collect();
        let mut out = Vec::with_capacity(width as usize * height as usize * 4);
        for j in 0..height {
            let row = ((y + (f64::from(j) + 0.5) / scale).floor() - y0).clamp(0.0, f64::from(h - 1)) as usize;
            for col in &columns {
                let at = (row * w as usize + col) * 4;
                out.extend_from_slice(art.get(at..at + 4).unwrap_or(&[0; 4]));
            }
        }
        Ok(out)
    }

    /// What the tools see of the view at `zoom`: the View menu's toggles and the canvas window.
    fn view(&self, zoom: f64) -> ViewInfo {
        viewing::info(&self.toggles, self.screen.as_ref(), self.origin(), zoom)
    }

    fn to_engine(&self, x: f64, y: f64) -> Point {
        let origin = self.origin();
        Point::new(origin.x + x, origin.y + y)
    }

    fn respond(&mut self, requests: Vec<UiRequest>, at: Option<Point>, zoom: f64) -> ToolResponse {
        let view = self.view(zoom);
        let origin = self.origin();
        let shown = selection::Shown { bounding_box: self.toggles.bounding_box, edges: self.toggles.edges };
        let mut engine = selection::overlays(&self.session, shown);
        engine.extend(self.session.overlays(view));
        engine.extend(self.hover.and_then(|at| selection::hover(&self.session, at, view.zoom, self.toggles.outline)));
        let overlays = engine.into_iter().filter_map(|overlay| overlay_out(overlay, origin)).collect();
        let mods = self.mods;
        let cursor = at.map_or_else(|| "default".to_owned(), |point| cursors::css(self.session.cursor(point, mods, view)));
        self.ask_claims(zoom);
        ToolResponse {
            requests: requests.into_iter().map(request_out).collect(),
            overlays,
            cursor,
            busy: self.session.tool_busy(),
            wants_text: self.session.tool_wants_text(),
        }
    }
}

/// `file.export`'s schema as KitCommon 1.0 reads it (CM-F2, CM-F3): `format` required, and each
/// parameter that does not apply to every format of `exports` names those it applies to in a
/// sentence `Formats: png, jpg.` (from the engine's own check, which refuses it for the others).
/// `colors` has no default: given, it makes a PNG indexed.
/// `under` with its object ids written as the drawing's tool ids, as the guard matches them
/// against what others changed: a layer `layer:<n>`, any other node `shape:<n>` (the schema's
/// `prefixBy` on `data.kind`, the ids an agent reads), a graphic style `style:<key>` (the schema's
/// prefix; the editor's declarations name it `graphicStyle:<key>`).
fn typed_under(doc: &kition_vector_doc::Document, mut under: kition_kit::Under) -> kition_kit::Under {
    let typed = |v: &mut Value| {
        let n = v.as_u64().or_else(|| v.as_str().and_then(|t| t.parse().ok()));
        if let Some(n) = n {
            *v = json!(kition_vector_engine::agent::ids::node(doc, kition_vector_doc::NodeId(n)));
        } else if let Some(key) = v.as_str().and_then(|t| t.strip_prefix("graphicStyle:")) {
            *v = json!(format!("style:{key}"));
        }
    };
    under.objects.iter_mut().for_each(typed);
    for w in &mut under.within {
        typed(&mut w.parent);
    }
    for o in &mut under.orders {
        typed(&mut o.parent);
        o.objects.iter_mut().for_each(typed);
    }
    for p in &mut under.premises {
        typed(&mut p.id);
    }
    for c in &mut under.content {
        typed(&mut c.id);
    }
    under
}

/// The commands as an agent is offered them ([`kition_vector_engine::agent::catalog`]): each
/// offered command in its one form, with nothing read from the editor's state; the others stay
/// listed for the host, and `kit.json`'s `agent.editorOnly` keeps them from an agent.
fn agent_face(commands: &mut Vec<KitCommand>) {
    for kept in kition_vector_engine::agent::catalog::kept() {
        // Undo and redo keep the engine's own entry: the tools pass their `scope` themselves.
        if matches!(kept.id, "edit.undo" | "edit.redo") {
            continue;
        }
        let notation = format!(
            "{{{}}}",
            kept.schema
                .as_object()
                .map(|m| m.iter().map(|(k, v)| if v["required"] == true { k.clone() } else { format!("{k}?") }).collect::<Vec<_>>().join(", "))
                .unwrap_or_default()
        );
        let at = commands.iter().position(|c| c.id == kept.id);
        let command = match at {
            Some(at) => &mut commands[at],
            None => {
                commands.push(KitCommand { id: kept.id.to_owned(), enabled: true, ..Default::default() });
                let last = commands.len() - 1;
                &mut commands[last]
            }
        };
        // An offered command reads no selection: it can run whenever the drawing is open.
        let enabled = true;
        // The objects it acts on, for the premise guard: `ids` or `id` when they take `shape:` ids
        // (the drawing's tool ids). `kit.json`'s `agent.on: "ranges"` keeps `on` from filling them.
        let names_shapes = |key: &str| {
            let node = &kept.schema[key];
            node.is_object()
                && (node["items"]["description"].as_str().is_some_and(|d| d.contains("`shape:"))
                    || node["description"].as_str().is_some_and(|d| d.contains("a `shape:")))
        };
        let targets = if names_shapes("ids") {
            Some("ids")
        } else if names_shapes("id") {
            Some("id")
        } else {
            None
        };
        *command = KitCommand {
            id: kept.id.to_owned(),
            title: kept.title.to_owned(),
            description: kept.description,
            params: Some(notation),
            schema: Some(kept.schema),
            mutates: kept.mutates,
            enabled,
            targets,
            ..Default::default()
        };
    }
}

fn export_schema(commands: &mut [KitCommand]) {
    use kition_vector_engine::cmd::fileio::{EXPORTS, export_parameter_formats};
    let Some(Some(Value::Object(schema))) = commands.iter_mut().find(|command| command.id == "file.export").map(|command| command.schema.as_mut())
    else {
        return;
    };
    for (name, node) in schema.iter_mut() {
        let Some(node) = node.as_object_mut() else { continue };
        if name == "format" {
            node.insert("required".into(), Value::Bool(true));
            continue;
        }
        if name == "colors" {
            node.remove("default");
        }
        let formats = export_parameter_formats(name);
        if formats.is_empty() || formats.len() == EXPORTS.len() {
            continue;
        }
        let said = node.get("description").and_then(Value::as_str).unwrap_or("").trim().to_owned();
        let mut chars = said.chars();
        let rest = chars
            .next()
            .map_or_else(String::new, |first| format!(" {}{}{}", first.to_uppercase(), chars.as_str(), if said.ends_with('.') { "" } else { "." }));
        node.insert("description".into(), Value::String(format!("Formats: {}.{rest}", formats.join(", "))));
    }
}

/// Journaled commands that change only what the person sees or the session's own state
/// (selection, isolation, the current layer, tool and panel options, the clipboard) or produce
/// bytes: they never commit to the drawing or its KDM state.
const VIEWING: &[&str] = &[
    "file.activate",
    "file.export",
    "file.exportForWeb",
    "file.saveCopy",
    "edit.copy",
    "edit.find",
    "edit.colorSettings",
    "view.drawMode",
    "object.isolate",
    "object.exitIsolation",
    "object.clippingMask.editContents",
    "object.clippingMask.editMask",
    "gradient.selectStop",
    "appearance.setActiveItem",
    "appearance.targetContents",
    "layer.setCurrent",
    "layer.highlight",
    "layer.target",
    "layer.selectAll",
    "layer.locate",
    "eyedropper.setOptions",
    "paint.toggleActive",
    "transparency.toggleNewMasksClipping",
    "transparency.toggleNewMasksInverted",
];

/// Whether running `spec` changes the drawing (the catalog's `mutates`, which read-only documents
/// refuse): the engine journals selection and session commands too.
fn mutates(spec: &kition_vector_engine::CommandSpec) -> bool {
    let selects = spec.id.starts_with("select.") && !matches!(spec.id, "select.save" | "select.editSaved")
        || matches!(spec.id, "edit.selectAll" | "edit.deselectAll");
    spec.journal && !selects && !VIEWING.contains(&spec.id)
}

fn mods_in(mods: ToolMods) -> Mods {
    Mods { shift: mods.shift, alt: mods.alt, cmd: mods.command, ctrl: mods.control, space: mods.space }
}

fn request_out(request: UiRequest) -> ToolRequest {
    match request {
        UiRequest::Dialog(name, params) => ToolRequest::Dialog { name, params },
        UiRequest::SwitchTool(id) => ToolRequest::SwitchTool { id },
        UiRequest::Status(text) => ToolRequest::Status { text },
    }
}

fn rgba([r, g, b]: [u8; 3]) -> [u8; 4] {
    [r, g, b, 255]
}

/// An engine overlay in document pixels.
fn overlay_out(overlay: Overlay, origin: Point) -> Option<ToolOverlay> {
    let at = |point: Point| (point.x - origin.x, point.y - origin.y);
    Some(match overlay {
        Overlay::Marquee(rect) => {
            ToolOverlay::Marquee { x0: rect.x0 - origin.x, y0: rect.y0 - origin.y, x1: rect.x1 - origin.x, y1: rect.y1 - origin.y }
        }
        Overlay::Path { path, color, width, dashed } => {
            let moved = Affine::translate((-origin.x, -origin.y)) * path;
            ToolOverlay::Path { d: moved.to_svg(), color: rgba(color), width, dashed }
        }
        Overlay::Line { a, b, color, dashed } => {
            let ((ax, ay), (bx, by)) = (at(a), at(b));
            ToolOverlay::Line { ax, ay, bx, by, color: rgba(color), dashed }
        }
        Overlay::Anchor { p, color, filled, size } => {
            let (x, y) = at(p);
            ToolOverlay::Anchor { x, y, color: rgba(color), filled, size }
        }
        Overlay::Handle { p, color } => {
            let (x, y) = at(p);
            ToolOverlay::Handle { x, y, color: rgba(color) }
        }
        Overlay::Label { p, text, color } => {
            let (x, y) = at(p);
            ToolOverlay::Label { x, y, text, color: rgba(color) }
        }
        Overlay::Measure { p, text } => {
            let (x, y) = at(p);
            ToolOverlay::Measure { x, y, text }
        }
        Overlay::Highlight { quad, color } => {
            let corner = |point: Point| {
                let (x, y) = at(point);
                [x, y]
            };
            ToolOverlay::Highlight { quad: [corner(quad[0]), corner(quad[1]), corner(quad[2]), corner(quad[3])], color }
        }
        Overlay::Swatch { p, color, selected } => {
            let (x, y) = at(p);
            ToolOverlay::Swatch { x, y, color, selected }
        }
        Overlay::GridLine { a, b, color } => {
            let ((ax, ay), (bx, by)) = (at(a), at(b));
            ToolOverlay::Line { ax, ay, bx, by, color, dashed: false }
        }
    })
}

fn key_in(key: &str) -> Option<ToolKey> {
    Some(match key {
        "Enter" => ToolKey::Enter,
        "Escape" => ToolKey::Escape,
        "Backspace" => ToolKey::Backspace,
        "Delete" => ToolKey::Delete,
        "ArrowUp" | "Up" => ToolKey::Up,
        "ArrowDown" | "Down" => ToolKey::Down,
        "ArrowLeft" | "Left" => ToolKey::Left,
        "ArrowRight" | "Right" => ToolKey::Right,
        "[" => ToolKey::BracketLeft,
        "]" => ToolKey::BracketRight,
        "Tab" => ToolKey::Tab,
        "Home" => ToolKey::Home,
        "End" => ToolKey::End,
        digit if digit.len() == 1 && digit.as_bytes()[0].is_ascii_digit() => ToolKey::Digit(digit.as_bytes()[0] - b'0'),
        _ => return None,
    })
}

/// A session for a kit document: it draws with the kit's fonts and those the host lends, never the
/// machine's, so a drawing renders the same everywhere, and it reaches
/// no file by path (KHP A29, section 10.6): the host opens, saves and exports the document and
/// lends the files it links to, in the page and headless. The engine's host-only mode is on for
/// the session and, since rendering and the engine's worker threads read linked files too, for
/// the whole process ([`kition_vector_engine::file_access`]).
pub(crate) fn kit_session() -> Session {
    kition_vector_text::FontDb::global().set_system_fonts(false);
    kition_vector_engine::file_access::host_files_only_process();
    let mut session = Session::new();
    session.host_files_only = true;
    session
}

impl KitDocument for VectorDocument {
    /// A drawing made from a template (`KitTemplates 1.0` TI4, TI5): the comment threads a
    /// `.kvector` holds, or the editing data of an `.svg`, are left out unless `params.comments`
    /// keeps them; every other byte as it is ([`kdm_model::template::instantiate`]). A file holds
    /// no Kition id of its own, so `fork_file` keeps its default: the bytes as they are.
    fn instantiate_format(
        bytes: &[u8],
        format: &str,
        params: &kition_kit::template::InstantiateFormatParams,
    ) -> Result<kition_kit::template::InstantiatedFormat, kition_kit::template::TemplateError> {
        kdm_model::template::instantiate(bytes, format, params)
    }

    /// A named entry a model batch creates gets its persistent identity in the batch's own
    /// transaction ([`kdm_model::settle_batch`]).
    fn batch_settler(&self) -> Option<kition_kit::BatchSettler> {
        Some(Box::new(kdm_model::settle_batch))
    }

    /// Another program saved the file of this clean drawing: only what it changed is written, as
    /// an import outside both undo histories, so the session's own steps stay undoable and keep
    /// the file's edits ([`Session::reread_file`]). The ids, the editor state and the images stay.
    fn reconcile_reread(&mut self, fresh: &Self) -> Result<bool, String> {
        let read = fresh.active()?;
        // The comments of a `.kvector` are the file's; an SVG's are in the comments part beside it
        // (`collaboration.comments.home` in `kit.json`), which the host brings in itself. They are
        // ready before anything of this drawing changes.
        let native = kition_vector_format::is_native_name(&fresh.name);
        let threads = read.comment_threads();
        let threads = if native && threads != self.active()?.comment_threads() {
            Some(kdm_model::comments::state_of(&threads).map_err(|error| error.to_string())?)
        } else {
            None
        };
        let reread = self.session.reread_file(&read.doc).map_err(engine_error)?;
        if reread {
            // A run's scratch copy is of the drawing before the file's edits, and so is what a save took.
            self.pass.reset();
            self.taken.replace(None);
            if let Some(state) = self.session.active_mut() {
                state.read_from = read.read_from.clone();
            }
            // What the file holds beside the drawing is that file's too. A file with no place for it
            // (an SVG without its editing data) leaves it.
            if fresh.own_svg || native {
                self.file = fresh.file.clone();
            }
            if let Some(threads) = threads {
                self.shared().take_comments(&threads).map_err(engine_error)?;
            }
        }
        // An SVG another app changed no longer carries the drawing's editing data as written: its
        // save goes to a .kvector, never over what that app wrote.
        if self.own_svg && !fresh.own_svg {
            self.set_own_svg(false);
        }
        Ok(reread)
    }

    /// What is wrong with the drawing (KHP A21): see [`check`].
    fn check(&self) -> Vec<kition_kit::diagnostics::Diagnostic> {
        self.check_as(hosting::agent_face())
    }

    /// The check as an agent reads it, in the headless kit and through the person's editor alike:
    /// each object by its typed id (`shape:<n>`) in its target and its fix ([`check::check_as`]).
    fn agent_check(&self) -> Vec<kition_kit::diagnostics::Diagnostic> {
        self.check_as(true)
    }

    /// Opens a `.kvector` drawing, or SVG, PDF, AI, or EPS: `name`'s extension picks the format.
    /// An SVG carrying the drawing's editing data opens as the drawing that data holds, and its
    /// save writes such an SVG again.
    fn open(name: &str, bytes: &[u8]) -> Result<Self, String> {
        let mut doc = Self::read(name, bytes)?;
        doc.wait_for_fonts(bytes, None);
        Ok(doc)
    }

    /// A new drawing with one artboard of `width × height` points. Named `.svg` (what Kition
    /// creates, `kit.json`'s first `creates`), it saves as an SVG carrying its editing data.
    fn create(name: &str, width: u32, height: u32) -> Result<Self, String> {
        let mut session = kit_session();
        let title = std::path::Path::new(name).file_stem().map_or_else(|| "Untitled".to_owned(), |stem| stem.to_string_lossy().into_owned());
        session.execute("file.new", &json!({ "name": title, "width": width, "height": height })).map_err(engine_error)?;
        if let Some(state) = session.active_mut() {
            state.mark_saved();
        }
        let mut doc = Self::from_session(session, name);
        doc.set_own_svg(extension(name) == "svg");
        Ok(doc)
    }

    fn width(&self) -> u32 {
        self.bounds().width().round().max(1.0) as u32
    }

    fn height(&self) -> u32 {
        self.bounds().height().round().max(1.0) as u32
    }

    /// What is in the drawing: its artboards, their size and its objects, groups and what is in them
    /// each counted (`empty` with none). Not the canvas: `width` and `height` add the pasteboard
    /// around the artboards.
    fn summary(&self) -> String {
        let Ok(state) = self.active() else { return "no document is open".to_owned() };
        let mut sizes: Vec<(f64, f64)> = Vec::new();
        for board in &state.doc.artboards {
            let size = (board.rect.width().round(), board.rect.height().round());
            if !sizes.contains(&size) {
                sizes.push(size);
            }
        }
        let count = state.doc.artboards.len();
        let boards = format!("{count} artboard{}", if count == 1 { "" } else { "s" });
        let boards = match sizes.as_slice() {
            [] => "no artboard".to_owned(),
            [(width, height)] => format!("{boards}, {width} × {height} px"),
            [(width, height), others @ ..] => {
                format!("{boards}, {width} × {height} px and {} more size{}", others.len(), if others.len() == 1 { "" } else { "s" })
            }
        };
        let mut objects = 0_usize;
        state.doc.walk(|node| objects += usize::from(!node.is_layer()));
        match objects {
            0 => format!("{boards}, empty"),
            1 => format!("{boards}, 1 object"),
            objects => format!("{boards}, {objects} objects"),
        }
    }

    fn revision(&self) -> u64 {
        self.active().map_or(0, |state| state.revision)
    }

    fn dirty(&self) -> bool {
        self.comments_written != self.comments_saved || self.active().is_ok_and(kition_vector_engine::DocState::is_dirty)
    }

    /// Above 1:1 the art is drawn at the zoom, so it stays sharp; below, it is drawn at 1:1 and
    /// reduced exactly, as the contract requires.
    fn render(&self, x: f64, y: f64, scale: f64, width: u32, height: u32) -> Result<Vec<u8>, String> {
        let (width, height) = (width.clamp(1, MAX_RENDER_SIDE), height.clamp(1, MAX_RENDER_SIDE));
        let scale = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
        if scale >= 1.0 {
            return self.draw(x, y, scale, width, height);
        }
        let x0 = x.floor() as i32;
        let y0 = y.floor() as i32;
        let span_x = ((f64::from(width) / scale).ceil() as i32).max(1);
        let span_y = ((f64::from(height) / scale).ceil() as i32).max(1);
        self.render_area(x0, y0, x0.saturating_add(span_x), y0.saturating_add(span_y), width, height)
    }

    fn render_area(&self, x0: i32, y0: i32, x1: i32, y1: i32, width: u32, height: u32) -> Result<Vec<u8>, String> {
        let (w, h) = (
            u32::try_from(x1.saturating_sub(x0).max(1)).unwrap_or(1).min(MAX_RENDER_SIDE),
            u32::try_from(y1.saturating_sub(y0).max(1)).unwrap_or(1).min(MAX_RENDER_SIDE),
        );
        let full = self.draw(f64::from(x0), f64::from(y0), 1.0, w, h)?;
        Ok(raster::render_area(Frame { rgba: &full, width: w, height: h }, 0, 0, w as i32, h as i32, width, height))
    }

    fn execute(&mut self, command: &str, params: Value) -> Result<Value, String> {
        self.run_command(command, params, None)
    }

    fn font_families(&self) -> Vec<kition_kit::fonts::FontUse> {
        self.fonts_named()
    }

    fn command_fonts(&self, command: &str, params: &Value) -> Vec<kition_kit::fonts::FontUse> {
        fonts::command_fonts(command, params)
    }

    fn add_fonts(files: Vec<kition_kit::fonts::FontFile>) -> usize {
        fonts::add_fonts(files)
    }

    fn set_font_families(families: &[kition_kit::fonts::FontFamilyEntry]) {
        fonts::set_font_families(families);
    }

    fn package_resources(&self) -> Vec<String> {
        kition_kit::resources::paths(kition_kit::resources::FONTS, self.package_fonts_needed())
    }

    fn add_package_resource(path: &str, bytes: Vec<u8>) -> bool {
        kition_kit::resources::file_of(kition_kit::resources::FONTS, path).is_some_and(|file| fonts::add_package_font(file, bytes) > 0)
    }

    /// The drawing as JSON: artboards, layer tree with bounds, selection, history.
    fn inspect(&self) -> Result<Value, String> {
        if hosting::agent_face() {
            return self.agent_inspect();
        }
        let mut inspected = self.peek("file.inspect")?;
        let origin = self.origin();
        // The files the drawing links to and whether they were read (KHP A42), when it links any.
        let links = kition_vector_engine::cmd::links::report(&self.active()?.doc);
        if let Some(object) = inspected.as_object_mut() {
            object.insert("canUndo".into(), Value::Bool(self.can_undo()));
            object.insert("canRedo".into(), Value::Bool(self.can_redo()));
            object.insert("origin".into(), json!([origin.x, origin.y]));
            // The keys the active tool takes now ahead of their shortcuts (the editor gives them to it).
            object.insert("toolKeys".into(), json!(self.claims));
            let state = self.active()?;
            object.insert("exportText".into(), json!(state.doc.setup.export_text.id()));
            object.insert("backgroundContents".into(), json!(state.doc.setup.background.id()));
            // What the Type tool edits, and the attributes the Character and Paragraph panels show.
            object.insert("typing".into(), typing::report(&state.doc, &state.selection, &self.editing, origin));
            // The View menu's toggles and how the page draws the grid and the guides.
            object.insert("view".into(), viewing::report(&self.toggles, &self.session, state));
            object.insert("canAutosave".into(), Value::Bool(self.may_save_itself(state)));
            // The format a Save writes over the drawing's file, or null: it writes a new `.kvector`.
            object.insert("ownFormat".into(), json!(self.own_format(state)));
            if let Some(why) = editing_data_unused(state) {
                let changed = why == kition_vector_engine::cmd::fileio::EDITING_STALE;
                object.insert("editingDataUnused".into(), json!(if changed { "changed" } else { "unreadable" }));
            }
            // How many images the drawing's file goes without, where that file carries them.
            if self.carries_images() {
                let missing = kdm_model::file::missing_images(&state.doc).len();
                if missing > 0 {
                    object.insert("imagesMissing".into(), json!(missing));
                }
            }
            if !links.is_empty() {
                object.insert("links".into(), Value::Array(links));
            }
        }
        Ok(inspected)
    }

    /// The drawing as an agent reads it, in the headless kit and through the person's editor
    /// alike ([`kition_vector_engine::agent::read`]): typed ids, the names the offered commands take.
    fn agent_inspect(&self) -> Result<Value, String> {
        let state = self.active()?;
        let mut read = kition_vector_engine::agent::read::read(state);
        // What reading the file could not use of it: the drawing is only the art the file shows.
        if let (Some(why), Some(object)) = (editing_data_unused(state), read.as_object_mut()) {
            object.insert("warnings".into(), json!([why]));
        }
        Ok(read)
    }

    fn commands(&self) -> Vec<KitCommand> {
        self.listed(hosting::agent_face())
    }

    /// The commands an agent is offered, in the headless kit and through the person's editor
    /// alike: each offered command in its one form ([`agent_face`]).
    fn agent_commands(&self) -> Vec<KitCommand> {
        self.listed(true)
    }

    /// The commands that cannot run now, without building the full list and its schemas: what
    /// Kition asks after every change for menu and shortcut states.
    fn disabled_commands(&self) -> Vec<String> {
        command_specs().iter().filter(|spec| (spec.enabled)(&self.session).is_err()).map(|spec| spec.id.to_owned()).collect()
    }

    /// The drawing as file bytes in the format of `name`'s extension (the drawing's own file's by
    /// default). `.kvector`: the shared container whose content names the images by asset
    /// references; the host keeps their bytes (`blobs()`). Its document id comes from the content,
    /// so the same drawing saves to the same bytes in every session. Entries another program put
    /// in the file are written back as they came, and a drawing opened from a package saves as
    /// one, with the assets it names now, as does every drawing the headless kit saves whose images
    /// are here ([`VectorDocument::carry`]). `.svg`, for a drawing whose own file is an SVG carrying
    /// its editing data (made as one, or opened from one): the first artboard's art as SVG with
    /// that `.kvector` file in `<metadata>`, a package carrying every asset it names, so the SVG
    /// opens as the same drawing anywhere; both are of the drawing in the form a read of the file
    /// gives it, so opening it and saving unchanged writes the same bytes. Every other format is
    /// an export. Under its own name a drawing saves only over a file that is its own
    /// ([`VectorDocument::own_format`]): a PDF somebody named `.kvector` is not written over.
    fn save(&self, name: Option<&str>) -> Result<Vec<u8>, String> {
        let extension = extension(name.unwrap_or(&self.name));
        let svg = extension == "svg" && self.own_svg;
        if !svg && !extension.is_empty() && !kition_vector_format::is_native_ext(&extension) {
            return Err(format!("saving as .{extension} is an export; save the drawing as .kvector"));
        }
        let state = self.active()?;
        if name.is_none_or(|name| name == self.name) && self.own_format(state).is_none() {
            return Err(format!(
                "`{}` is a file of another format in spite of its name, and saving would replace it; save the drawing as a new .kvector",
                self.name
            ));
        }
        let taken = Taken { uid: state.uid, drawing: state.to_save(), comments_written: self.comments_written };
        let file = self.encode(state, svg)?;
        self.taken.replace(Some(taken));
        Ok(file)
    }

    /// `file.text` (KitText 1.0): the drawing's words, a part per artboard in reading order
    /// (see [`document_text`]). It changes nothing.
    fn text(&self, limit: usize) -> Result<kition_kit::text::DocumentText, String> {
        Ok(document_text::document_text(&self.active()?.doc, limit))
    }

    /// The drawing the last save took is the file's now ([`Taken`]); without a save, the one shown.
    fn mark_saved(&mut self) {
        let taken = self.taken.take();
        let written = self.comments_written;
        let Some(state) = self.session.active_mut() else { return };
        match taken.filter(|taken| taken.uid == state.uid) {
            Some(taken) => {
                state.mark_saved_as(&taken.drawing);
                self.comments_saved = taken.comments_written;
            }
            None => {
                state.mark_saved();
                self.comments_saved = written;
            }
        }
    }

    fn editor_state(&self) -> Value {
        let Some(snapshot) = self.session.editor_snapshot() else { return Value::Null };
        let value = snapshot.to_json();
        if let Ok(mut snapshots) = self.snapshots.try_borrow_mut() {
            snapshots.retain(|(kept, _)| *kept != value);
            snapshots.push((value.clone(), snapshot));
            let excess = snapshots.len().saturating_sub(32);
            snapshots.drain(..excess);
        }
        value
    }

    fn restore_editor_state(&mut self, saved: &Value) -> Result<(), String> {
        if saved.is_null() {
            return Ok(());
        }
        let kept = self.snapshots.borrow().iter().rev().find(|(value, _)| value == saved).map(|(_, snapshot)| snapshot.clone());
        let mut snapshot = match kept {
            Some(snapshot) => snapshot,
            // A state this document did not answer (the session's before its file was read
            // again): what its JSON says, over the session as it is, once everything it names is
            // in this drawing; none is silently left out.
            None => {
                if let Some(reason) = kition_vector_engine::editor_state::unresolved(&self.active()?.doc, saved) {
                    return Err(reason);
                }
                self.session.editor_snapshot().ok_or_else(|| "no document is open".to_owned())?
            }
        };
        let ids = |key: &str| -> Vec<kition_vector_doc::NodeId> {
            saved.get(key).and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_u64).map(kition_vector_doc::NodeId).collect()
        };
        let id = |key: &str| saved.get(key).and_then(Value::as_u64).map(kition_vector_doc::NodeId);
        if let Some(selection) = saved.get("selection") {
            snapshot.selection =
                serde_json::from_value(selection.clone()).map_err(|error| format!("invalid-params: the saved selection: {error}"))?;
        }
        snapshot.active_layer = id("currentLayer");
        snapshot.layer_rows = ids("layerRows");
        snapshot.isolation = id("isolation");
        snapshot.variables_highlight = saved.get("variable").and_then(Value::as_str).map(str::to_owned);
        self.session.restore_editor(snapshot);
        Ok(())
    }

    /// `on`, object ids as the inspect lists them, becomes the selection. The drawing has no
    /// current part or time an agent sets: every command that acts on an artboard takes it.
    fn set_context(&mut self, context: &kition_kit::CallContext) -> Result<(), String> {
        if hosting::agent_face() && !context.is_empty() {
            return Err(format!(
                "invalid-params: a step names what it acts on in its command's own parameters (`ids`, `id`, `parent`, an artboard's `id`), not in `{}`",
                context.given().join("`, `")
            ));
        }
        if context.part.is_some() {
            return Err("invalid-params: Kition Vector has no current part; give the command its `artboard`".to_owned());
        }
        if context.time.is_some() {
            return Err("invalid-params: a drawing has no time".to_owned());
        }
        if context.on.is_empty() {
            return Ok(());
        }
        let state = self.session.active_mut().ok_or_else(|| "no document is open".to_owned())?;
        let mut ids = Vec::new();
        for value in &context.on {
            let id = value
                .as_u64()
                .or_else(|| value.as_str().and_then(|text| text.parse().ok()))
                .map(kition_vector_doc::NodeId)
                .ok_or_else(|| format!("invalid-params: {value} is not an object id"))?;
            let node = state.doc.node(id).ok_or_else(|| format!("invalid-params: the drawing has no object {value}"))?;
            if node.is_layer() {
                return Err(format!("invalid-params: {value} is a layer; `on` takes objects (a layer command takes its `ids`)"));
            }
            ids.push(id);
        }
        state.selection = kition_vector_doc::Selection::default();
        state.selection.objects = ids;
        Ok(())
    }

    fn derived(&self, ids: &[Value], names: &[String]) -> Result<Vec<kition_kit::DerivedValues>, String> {
        Ok(place::derived(&self.active()?.doc, ids, names))
    }

    fn under(&self, command: &str, params: &Value) -> Result<Option<kition_kit::Under>, String> {
        if hosting::agent_face() {
            return self.agent_under(command, params);
        }
        let state = self.active()?;
        // The selection an earlier step of the run made, with the one before the run ([`pass`]).
        let mut selection = state.selection.objects.clone();
        for id in self.pass.selected().unwrap_or_default() {
            if !selection.contains(&id) {
                selection.push(id);
            }
        }
        let clipboard: Vec<String> = self.session.clipboard.swatches.iter().map(|swatch| swatch.name.clone()).collect();
        let mut answer = place::under(&self.editor(state, &selection, clipboard.clone()), command, params);
        // And what it rests on in the drawing the earlier steps of the run leave.
        let later = self.pass.with_state(|copy| {
            let selection = copy.selection.objects.clone();
            place::under(&self.editor(copy, &selection, clipboard.clone()), command, params)
        });
        if let (Some(answer), Some(Some(later))) = (answer.as_mut(), later) {
            place::join(answer, later);
        }
        self.pass.ask(state, command, params);
        Ok(answer)
    }

    /// A premise read (`ai/premise` of the person's editor, the guard of the headless kit) is only
    /// ever asked for an agent's write: it is read in the agent's face, the forms an agent's steps
    /// take, wherever the drawing is served.
    fn under_step(&self, command: &str, params: &Value, _step: &kition_kit::PremiseStep) -> Result<Option<kition_kit::Under>, String> {
        self.agent_under(command, params)
    }

    /// No offered command picks by a point: an agent's write names no place the guard asks about.
    fn covered_step(
        &self,
        _command: &str,
        _params: &Value,
        _objects: &[kition_kit::CoveredAsk],
        _history: &dyn kition_kit::HistoricalBlobs,
        _step: &kition_kit::PremiseStep,
    ) -> Result<Option<kition_kit::CoveredAt>, String> {
        Ok(None)
    }

    /// What a picking command's point or stroke named at `basis` ([`place::covered`]).
    fn covered(&self, command: &str, params: &Value, objects: &[kition_kit::CoveredAsk]) -> Result<Option<kition_kit::CoveredAt>, String> {
        let state = self.active()?;
        if hosting::agent_face() {
            // No offered command picks by a point.
            let _ = (command, params, objects);
            return Ok(None);
        }
        let mut selection = state.selection.objects.clone();
        for id in self.pass.asked_selection().unwrap_or_default() {
            if !selection.contains(&id) {
                selection.push(id);
            }
        }
        let clipboard: Vec<String> = self.session.clipboard.swatches.iter().map(|swatch| swatch.name.clone()).collect();
        Ok(place::covered(&self.editor(state, &selection, clipboard), command, params, objects))
    }
}

impl VectorDocument {
    /// An offered call's premises, in the headless kit and for an agent's step through the
    /// person's editor: its engine form's ([`kition_vector_engine::agent::engine_form`]), named by
    /// the drawing's tool ids.
    fn agent_under(&self, command: &str, params: &Value) -> Result<Option<kition_kit::Under>, String> {
        let state = self.active()?;
        let Some(forms) = kition_vector_engine::agent::engine_forms(&state.doc, command, params) else { return Ok(None) };
        let mut answer: Option<kition_kit::Under> = None;
        for form in forms {
            let editor = place::Editor {
                doc: &state.doc,
                selection: &form.selection,
                subjects: &form.selection,
                rows: Vec::new(),
                insertion: form.insertion,
                clipboard: Vec::new(),
            };
            let Some(more) = place::under(&editor, form.command, &form.params) else { continue };
            match answer.as_mut() {
                Some(answer) => place::join(answer, more),
                None => answer = Some(more),
            }
        }
        Ok(answer.map(|under| typed_under(&state.doc, under)))
    }

    /// Every command as the person's editor lists it, or (`agent`) as an agent is offered them.
    fn listed(&self, agent: bool) -> Vec<KitCommand> {
        let mut commands: Vec<kition_kit::KitCommand> = {
            command_specs()
                .iter()
                .map(|spec| {
                    let info = spec.info(&self.session);
                    KitCommand {
                        id: info.id.to_owned(),
                        // The label as the menus show it: a trailing "…" marks a command that asks
                        // for values first, which the editor opens a dialog for.
                        title: info.label.to_owned(),
                        menu: (!info.menu.is_empty()).then(|| info.menu.iter().map(|part| (*part).to_owned()).collect()),
                        shortcut: info.shortcut.map(str::to_owned),
                        params: Some(info.params.to_owned()),
                        mutates: mutates(spec),
                        enabled: info.enabled,
                        ..Default::default()
                    }
                    .with_kit_schema()
                })
                .collect()
        };
        agent_text::apply(&mut commands);
        export_schema(&mut commands);
        for command in &mut commands {
            if let Some(schema) = command.schema.as_mut() {
                params::complete(&command.id, schema);
            }
        }
        for command in &mut commands {
            address::apply(command);
        }
        kition_kit::files::declare(&mut commands, files::FILES);
        if !agent {
            commands.extend(comments::commands());
        }
        if agent {
            agent_face(&mut commands);
            // The agent's picture: a workspace file the host lends (`kition-vector`'s SANDBOXED).
            kition_kit::files::declare(
                &mut commands,
                &[kition_kit::files::FileParam::read("image.place", "path", kition_vector_engine::agent::catalog::IMAGE_FILES)],
            );
        }
        // Served to an agent by a host that owns every file: what needs a folder of its own goes.
        if hosting::files_only() {
            commands.retain(|command| !gate::HOSTED_OFF.contains(&command.id.as_str()));
        }
        commands
    }

    /// The engine state a call's premises are read in ([`place::Editor`]). The guard asks only for
    /// an agent's writes: new art goes where an agent's would ([`kition_vector_engine::DocState::target_parent`]),
    /// nowhere when the agent's call would be refused (the current layer locked or hidden).
    fn editor<'a>(
        &self,
        state: &'a kition_vector_engine::DocState,
        selection: &'a [kition_vector_doc::NodeId],
        clipboard: Vec<String>,
    ) -> place::Editor<'a> {
        let insertion = if state.passed_over_layer().is_some() { None } else { state.target_parent().ok().flatten() };
        let mut rows = state.highlighted_rows();
        if rows.is_empty() {
            rows.extend(state.current_layer());
        }
        place::Editor { doc: &state.doc, selection, subjects: state.selection.subjects(), rows, insertion, clipboard }
    }

    /// Runs a read-only engine query. Queries don't change the document; the engine's API takes
    /// `&mut self` for all commands, so this clones the session's active state cheaply (an
    /// `Arc` document) into a scratch session.
    fn peek(&self, command: &str) -> Result<Value, String> {
        let state = self.active()?;
        let mut scratch = Session::new();
        scratch.host_files_only = self.session.host_files_only;
        // The paint new art gets and the proxy in front: the inspect's `paint` reports them.
        scratch.paint = self.session.paint.clone();
        scratch.fill_active = self.session.fill_active;
        scratch.add_document((*state.doc).clone(), None);
        if let Some(copy) = scratch.active_mut() {
            copy.selection = state.selection.clone();
            // The isolated group too: the inspect reports it (isolation mode on the canvas).
            copy.isolation = state.isolation;
            // The Layers panel's highlighted rows: the inspect reports them (`layerRows`), and the
            // panel draws them. (Not the current layer: `tests/context.rs` asks for the scratch
            // session's own.)
            copy.layer_rows = state.layer_rows.clone();
            copy.revision = state.revision;
            copy.history = state.history.clone();
        }
        scratch.execute(command, &json!({})).map_err(engine_error)
    }
}

impl KitTools for VectorDocument {
    fn tools(&self) -> Vec<ToolInfo> {
        kition_vector_tools::catalog::TOOL_GROUPS
            .iter()
            .enumerate()
            .flat_map(|(group, tools)| {
                tools.iter().map(move |tool| ToolInfo {
                    id: tool.id.to_owned(),
                    label: tool.label.to_owned(),
                    shortcut: tool.shortcut.map(str::to_owned),
                    icon: tool.icon.to_owned(),
                    group,
                })
            })
            .collect()
    }

    fn tool(&self) -> String {
        self.session.tool_id().to_owned()
    }

    fn select_tool(&mut self, id: &str, zoom: f64) -> Result<ToolResponse, String> {
        if kition_vector_tools::tool_info(id).is_none() {
            return Err(format!("no tool {id}"));
        }
        let view = self.view(zoom);
        self.session.select_tool(id, view).map_err(engine_error)?;
        self.held.set(None);
        Ok(self.respond(Vec::new(), None, zoom))
    }

    fn pointer(&mut self, event: &ToolPointer) -> Result<ToolResponse, String> {
        let at = self.to_engine(event.x, event.y);
        // A gesture keeps the origin it began with (see `bounds`).
        if event.action == PointerAction::Down && self.held.get().is_none() {
            self.held.set(Some(self.bounds()));
        }
        self.mods = mods_in(event.mods);
        let kind = match event.action {
            PointerAction::Down => PointerKind::Down,
            PointerAction::Drag => PointerKind::Drag,
            PointerAction::Up => PointerKind::Up,
            PointerAction::Move => PointerKind::Move,
            PointerAction::DoubleClick => PointerKind::DoubleClick,
        };
        self.hover = (event.action == PointerAction::Move).then_some(at);
        let engine_event = PointerEvent { kind, pos: at, mods: self.mods, pressure: event.pressure.clamp(0.0, 1.0) };
        // A drag that moves, scales or rotates the selection changes only the pixels under it,
        // where it was and where it is now: the page repaints just that ([`Self::damage_of`]).
        let before = (kind == PointerKind::Drag && self.session.tool_transforming()).then(|| self.selected_bounds()).flatten();
        let (revision, extent) = (self.revision(), self.bounds());
        let selecting = kition_vector_tools::catalog::is_selection_tool(self.session.tool_id());
        let view = self.view(event.zoom);
        let answer = self.session.pointer(&engine_event, view).map_err(engine_error);
        // A selection tool's double-click on type edits it with the caret where it was clicked:
        // the Type tool takes over at once and gets the click.
        if kind == PointerKind::DoubleClick
            && selecting
            && let Ok(requests) = &answer
            && requests.iter().any(|request| matches!(request, UiRequest::SwitchTool(id) if id == "type"))
        {
            self.caret_at(at, event.zoom).map_err(engine_error)?;
        }
        self.damage = before.and_then(|before| self.damage_of(before, revision, extent));
        if !self.session.tool_busy() {
            self.held.set(None);
        }
        Ok(self.respond(answer?, Some(at), event.zoom))
    }

    fn key(&mut self, key: &str, mods: ToolMods, zoom: f64) -> Result<ToolResponse, String> {
        // The page's requests about the view (the View menu's toggles, the canvas window, a guide
        // dragged out of a ruler): see `viewing`.
        if let Some(body) = key.strip_prefix(viewing::REQUEST) {
            return self.view_request(body, zoom);
        }
        // The page's requests of the Type tool (an input method's marked text, …): see `typing`.
        if let Some(body) = key.strip_prefix(typing::REQUEST) {
            let view = self.view(zoom);
            let requests = typing::request(&mut self.session, body, view)?;
            return Ok(self.respond(requests, None, zoom));
        }
        let Some(engine_key) = key_in(key) else { return Ok(self.respond(Vec::new(), None, zoom)) };
        let view = self.view(zoom);
        let requests = self.session.tool_key(engine_key, mods_in(mods), view).map_err(engine_error);
        // An Escape that dropped the gesture ends what it held.
        if !self.session.tool_busy() {
            self.held.set(None);
        }
        Ok(self.respond(requests?, None, zoom))
    }

    fn text(&mut self, text: &str, zoom: f64) -> Result<ToolResponse, String> {
        let view = self.view(zoom);
        let requests = self.session.tool_text(text, view).map_err(engine_error)?;
        Ok(self.respond(requests, None, zoom))
    }

    fn state(&mut self, x: f64, y: f64, _mods: ToolMods, zoom: f64) -> ToolResponse {
        let at = self.to_engine(x, y);
        self.respond(Vec::new(), Some(at), zoom)
    }

    fn take_damage(&mut self) -> Option<kition_kit::tools::ToolDamage> {
        self.damage.take()
    }
}

impl VectorDocument {
    /// A request about the view ([`viewing::REQUEST`]): set toggles, say where the canvas window
    /// is, or drag a guide out of a ruler (shown as it goes, made where it is released over the
    /// canvas: one undo step).
    fn view_request(&mut self, body: &str, zoom: f64) -> Result<ToolResponse, String> {
        match viewing::request(body)? {
            viewing::Request::Set(set) => self.toggles.set(&set)?,
            viewing::Request::Screen(screen) => self.screen = Some(screen),
            viewing::Request::Ruler { vertical, kind, x, y, on_canvas, shift } => {
                let event = viewing::ruler_event(kind, self.to_engine(x, y), shift);
                let view = self.view(zoom);
                self.session.ruler_guide(vertical, &event, on_canvas, view).map_err(engine_error)?;
            }
        }
        Ok(self.respond(Vec::new(), None, zoom))
    }

    /// Chooses the Type tool and clicks at `at`, which puts the caret there in the type under it.
    /// The click is a first one: the Type tool forgets the clicks it counted when it last edited
    /// there, which would make this one select a word.
    fn caret_at(&mut self, at: Point, zoom: f64) -> kition_vector_engine::Result<()> {
        let view = self.view(zoom);
        self.session.switch_tool("type", view)?;
        self.session.set_tool_option("resetClicks", &serde_json::json!(true));
        for kind in [PointerKind::Down, PointerKind::Up] {
            self.session.pointer(&PointerEvent { kind, pos: at, mods: Mods::default(), pressure: 1.0 }, view)?;
        }
        Ok(())
    }
}

/// Points of margin around a moved selection's repaint: anti-aliased edges and hairlines.
const DAMAGE_MARGIN: f64 = 4.0;

impl VectorDocument {
    /// The document pixels a drag of the selection changed, from its visual bounds `before` the
    /// event to now; `None` (repaint everything) unless the drawing changed and everything that
    /// changed is the moved art: no blend, text wrap, envelope or symbol that other art follows,
    /// and no growth of the extent (its pixels moved).
    fn damage_of(&self, before: Rect, revision: u64, extent: Rect) -> Option<kition_kit::tools::ToolDamage> {
        if self.revision() == revision || !self.session.tool_transforming() || self.bounds() != extent {
            return None;
        }
        let state = self.active().ok()?;
        if !local_edits(&state.doc) {
            return None;
        }
        let after = self.selected_bounds()?;
        let origin = self.origin();
        let area = before.union(after).inflate(DAMAGE_MARGIN, DAMAGE_MARGIN);
        let bounds = self.bounds();
        if !(area.x0.is_finite() && area.y0.is_finite() && area.x1.is_finite() && area.y1.is_finite()) {
            return None;
        }
        Some(kition_kit::tools::ToolDamage {
            x0: (area.x0.max(bounds.x0) - origin.x).floor(),
            y0: (area.y0.max(bounds.y0) - origin.y).floor(),
            x1: (area.x1.min(bounds.x1) - origin.x).ceil(),
            y1: (area.y1.min(bounds.y1) - origin.y).ceil(),
        })
    }
}

/// Whether moving art in `doc` changes the pixels of that art alone: none of its art is drawn from
/// other art (a blend's steps, type wrapping round art, an envelope, a symbol instance, a live
/// paint group, an opacity mask), which a moved object would redraw elsewhere.
fn local_edits(doc: &kition_vector_doc::Document) -> bool {
    fn plain(node: &kition_vector_doc::Node) -> bool {
        use kition_vector_doc::NodeKind;
        let own = matches!(
            node.kind,
            NodeKind::Layer { .. }
                | NodeKind::Group { .. }
                | NodeKind::Path { .. }
                | NodeKind::Compound { .. }
                | NodeKind::Text(_)
                | NodeKind::Image(_)
        ) && node.mask.is_none()
            && node.wrap.is_none()
            && !node.region_paint;
        own && node.children().into_iter().flatten().all(|child| plain(child))
    }
    doc.layers.iter().all(|layer| plain(layer))
}

/// Adds a font file's faces to the engine's (a file the person loads, a font a test gives): text in
/// a family it names, or with characters no other face has, is set in them from then on. Answers
/// how many faces it added (none for bytes that are not a font).
pub fn add_font(bytes: &[u8]) -> usize {
    kition_vector_text::FontDb::global().add_font(bytes.to_vec())
}

impl VectorDocument {
    /// [`add_font`], then the drawing's type laid out again in what it added (no history step; a
    /// saved drawing stays saved): `{faces, families, fontFamilies}`, the families that were new and
    /// every one of the file.
    pub fn add_face(&mut self, bytes: &[u8]) -> Value {
        let before = kition_vector_text::FontDb::global().family_list();
        let faces = add_font(bytes);
        let families: Vec<String> =
            kition_vector_text::FontDb::global().family_list().iter().filter(|family| !before.contains(family)).cloned().collect();
        if faces > 0 {
            self.refresh_type();
        }
        json!({ "faces": faces, "families": families, "fontFamilies": kition_vector_text::families_of(bytes) })
    }

    /// Lays the drawing's type out again in the fonts there are now (after fonts were added): its
    /// bounds follow the faces it is set in. No history step; a saved drawing stays saved.
    pub fn refresh_type(&mut self) -> bool {
        self.follow_fonts();
        let generation = kition_vector_text::FontDb::global().generation();
        self.fonts.replace(generation) == generation || self.session.execute("text.rescanFonts", &json!({})).is_ok()
    }

    /// Whether the host opened the drawing read-only (a viewer's session, Kit UI protocol UI-K7;
    /// the editor's manifest `setup` calls it): commands that only produce output, which a viewer
    /// runs, then leave the drawing as it was (Export for Screens does not remember its settings).
    pub fn set_read_only(&mut self, read_only: bool) {
        self.session.read_only = read_only;
    }
}

kition_kit::export_kit_document!(VectorDocument as "VectorDocument");
kition_kit::export_kit_tools!(VectorDocument as "VectorDocument");
kition_kit::export_comment_members!(__kition_kit_export::WebDocument as "VectorDocument");

/// Vector's own additions to the exported class: the collaboration members (engine contract 2).
/// Shapes mirror `kition-sdk`'s `session::web` (`export_kit_session!` does not apply here; see
/// `crate::collab`).
#[cfg(target_arch = "wasm32")]
pub mod web {
    use kition_kit::wasm_bindgen::prelude::*;
    use serde_json::{Value, json};

    use crate::__kition_kit_export::WebDocument;

    fn error(message: String) -> JsError {
        JsError::new(&message)
    }

    /// An origin in the KDM's commit form, the JSON array `[kind, principal, label]`.
    fn origin_of(origin: &str) -> Result<kition_vector_engine::Origin, JsError> {
        kition_vector_engine::Origin::decode(origin).ok_or_else(|| error(format!("origin is not [kind, principal, label]: {origin}")))
    }

    #[wasm_bindgen(js_class = "VectorDocument", wasm_bindgen = kition_kit::wasm_bindgen)]
    impl WebDocument {
        /// Adds a font file's faces and lays the drawing's type out again in them: `{faces, families, fontFamilies}` as JSON.
        #[wasm_bindgen(js_name = addFace)]
        pub fn add_face(&mut self, bytes: &[u8]) -> String {
            self.0.add_face(bytes).to_string()
        }

        /// Lays the drawing's type out again in the fonts there are now (after some came).
        #[wasm_bindgen(js_name = refreshType)]
        pub fn refresh_type(&mut self) -> bool {
            self.0.refresh_type()
        }

        /// Whether the host opened the drawing read-only: output commands then leave it as it was.
        #[wasm_bindgen(js_name = setReadOnly)]
        pub fn set_read_only(&mut self, read_only: bool) {
            self.0.set_read_only(read_only);
        }

        /// Changes the renderer's session-local view settings without sending an editing tool a key.
        #[wasm_bindgen(js_name = setViewToggles)]
        pub fn set_view_toggles(&mut self, toggles: &str) -> Result<(), JsError> {
            let set = serde_json::from_str(toggles).map_err(|e| JsError::new(&e.to_string()))?;
            self.0.toggles.set(&set).map_err(error)
        }

        /// A property inspector uses the same rebasable interaction as a canvas drag.
        #[wasm_bindgen(js_name = propertyPreview)]
        pub fn property_preview(&mut self, token: u32, command: &str, params: &str) -> Result<String, JsError> {
            let doc = &mut self.0;
            if doc.session.read_only {
                return Err(JsError::new("the drawing is read-only"));
            }
            let params = serde_json::from_str(params).map_err(|e| JsError::new(&e.to_string()))?;
            doc.refuse_unknown(command, &params).map_err(error)?;
            if doc.property_edit != Some(token) {
                if doc.session.in_interaction() {
                    return Err(JsError::new("another gesture is active"));
                }
                doc.session.begin_interaction(command).map_err(|e| JsError::new(&e.to_string()))?;
                doc.property_edit = Some(token);
            }
            let result = doc.session.preview(command, &params);
            if result.is_err() {
                doc.property_edit = None;
                doc.session.cancel_interaction().map_err(|e| JsError::new(&e.to_string()))?;
            }
            doc.after_command();
            result.map(|value| value.to_string()).map_err(|e| JsError::new(&e.to_string()))
        }

        #[wasm_bindgen(js_name = endPropertyPreview)]
        pub fn end_property_preview(&mut self, token: u32, keep: bool) -> Result<(), JsError> {
            let doc = &mut self.0;
            if doc.property_edit == Some(token) {
                doc.property_edit = None;
                let result = if keep { doc.session.commit_interaction() } else { doc.session.cancel_interaction() };
                result.map_err(|e| JsError::new(&e.to_string()))?;
                doc.after_command();
            }
            Ok(())
        }

        #[wasm_bindgen(js_name = collaborationScene)]
        pub fn collaboration_scene(&mut self) -> Result<String, JsError> {
            self.0.collaboration_scene().map(|v| v.to_string()).map_err(error)
        }

        #[wasm_bindgen(js_name = collaborationTextPlaces)]
        pub fn collaboration_text_places(&self, targets: &str) -> Result<String, JsError> {
            let targets: Vec<Value> = serde_json::from_str(targets).map_err(|e| JsError::new(&e.to_string()))?;
            let places: Vec<_> = targets.iter().map(|t| self.0.collaboration_text_places(t)).collect();
            Ok(json!(places).to_string())
        }

        /// The same geometry-based targets the engine's destructive stroke commands use.
        #[wasm_bindgen(js_name = collaborationPicked)]
        pub fn collaboration_picked(&self, command: &str, params: &str, selected: &str) -> Result<String, JsError> {
            let st = self.0.active().map_err(error)?;
            let mut selection = st.selection.clone();
            selection.objects = serde_json::from_str(selected).map_err(|e| JsError::new(&e.to_string()))?;
            let params = serde_json::from_str(params).map_err(|e| JsError::new(&e.to_string()))?;
            let ids = kition_vector_engine::cmd::picks::picked(&st.doc, &selection, command, &params).unwrap_or_default();
            Ok(json!(ids).to_string())
        }

        #[wasm_bindgen(js_name = collaborationHit)]
        pub fn collaboration_hit(&self, x: f64, y: f64, zoom: f64) -> Result<String, JsError> {
            self.0.collaboration_hit(x, y, zoom).map(|v| v.to_string()).map_err(error)
        }

        pub fn version(&mut self) -> Result<Vec<u8>, JsError> {
            self.0.version().map_err(error)
        }

        #[wasm_bindgen(js_name = exportChanges)]
        pub fn export_changes(&mut self, since: &[u8]) -> Result<Vec<u8>, JsError> {
            self.0.export_changes(since).map_err(error)
        }

        #[wasm_bindgen(js_name = importChanges)]
        pub fn import_changes(&mut self, bytes: &[u8]) -> Result<String, JsError> {
            self.0.import_changes(bytes).map(|damage| serde_json::to_string(&damage).unwrap_or_else(|_| "null".to_owned())).map_err(error)
        }

        pub fn snapshot(&mut self) -> Result<Vec<u8>, JsError> {
            self.0.snapshot().map_err(error)
        }

        pub fn undo(&mut self) -> Result<String, JsError> {
            self.0.undo().map(|(done, damage)| json!({ "done": done, "damage": damage }).to_string()).map_err(error)
        }

        pub fn redo(&mut self) -> Result<String, JsError> {
            self.0.redo().map(|(done, damage)| json!({ "done": done, "damage": damage }).to_string()).map_err(error)
        }

        #[wasm_bindgen(js_name = canUndo)]
        pub fn can_undo(&self) -> bool {
            self.0.can_undo()
        }

        #[wasm_bindgen(js_name = canRedo)]
        pub fn can_redo(&self) -> bool {
            self.0.can_redo()
        }

        /// `origin` is the KDM's commit form, the JSON array `[kind, principal, label]`; `published`
        /// says the parameters are in the form the kit's tools list (a host's step from the tools).
        #[wasm_bindgen(js_name = executeAs)]
        pub fn execute_as(&mut self, command: &str, params: &str, origin: &str, published: Option<bool>) -> Result<String, JsError> {
            let params = kition_kit::parse_params(params).map_err(error)?;
            let origin = origin_of(origin)?;
            kition_kit::dispatch::in_page(origin.kind, published.unwrap_or(false), || self.0.execute_as(command, params, &origin))
                .map(|value| value.to_string())
                .map_err(error)
        }

        /// Every blob the KDM state references or can still bring back, for a peer's `addBlobs`.
        pub fn blobs(&mut self) -> Result<Vec<u8>, JsError> {
            self.0.blobs().map_err(error)
        }

        /// Adds a peer's blobs (from their `blobs()`): kept until the next `importChanges`.
        #[wasm_bindgen(js_name = addBlobs)]
        pub fn add_blobs(&mut self, bytes: &[u8]) -> Result<(), JsError> {
            self.0.add_blobs(bytes).map_err(error)
        }

        /// The blobs newly needed since `since` (empty bytes: everything the current state
        /// references), encoded like `blobs()`: for live sync, so a change ships only the blobs
        /// it needs.
        #[wasm_bindgen(js_name = blobsSince)]
        pub fn blobs_since(&mut self, since: &[u8]) -> Result<Vec<u8>, JsError> {
            self.0.blobs_since(since).map_err(error)
        }

        #[wasm_bindgen(js_name = kdmResets)]
        pub fn kdm_resets(&self) -> u32 {
            self.0.kdm_resets()
        }

        /// `model/describe` (KitObjectModel 1.0) as JSON text; a failure's message is the error's
        /// JSON (`{"code", "index", "message"}`).
        #[wasm_bindgen(js_name = modelDescribe)]
        pub fn model_describe(&mut self) -> Result<String, JsError> {
            self.0.model_describe().map(|answer| answer.to_string()).map_err(|failure| error(failure.to_string()))
        }

        /// `model/batch`: the request and the answer as JSON text, one undo step; a failure's
        /// message is the error's JSON (`{"code", "index", "message"}`).
        #[wasm_bindgen(js_name = modelBatch)]
        pub fn model_batch(&mut self, request: &str) -> Result<String, JsError> {
            self.0.model_batch(request).map(|answer| answer.to_string()).map_err(|failure| error(failure.to_string()))
        }

        /// A draft's changes taken in as one undo step, recorded with `origin` (`[kind, principal,
        /// label]`): `{"damage", "summary"}`. A refusal fails with the KDM's message.
        #[wasm_bindgen(js_name = mergeChanges)]
        pub fn merge_changes(&mut self, changes: &[u8], origin: &str) -> Result<String, JsError> {
            let origin = origin_of(origin)?;
            self.0.merge_changes(changes, &origin).map(|answer| answer.to_string()).map_err(error)
        }

        /// What merging a draft's changes would change now, as `StateDiff` JSON; changes nothing.
        #[wasm_bindgen(js_name = compareChanges)]
        pub fn compare_changes(&self, changes: &[u8]) -> Result<String, JsError> {
            self.0.compare_changes(changes).map(|answer| answer.to_string()).map_err(error)
        }

        /// Writes the state a snapshot holds over the drawing as one change of `origin`; answers
        /// the damage JSON.
        #[wasm_bindgen(js_name = restoreState)]
        pub fn restore_state(&mut self, snapshot: &[u8], origin: &str) -> Result<String, JsError> {
            let origin = origin_of(origin)?;
            self.0.restore_state(snapshot, &origin).map(|damage| serde_json::to_string(&damage).unwrap_or_else(|_| "null".to_owned())).map_err(error)
        }

        /// An agent's reply (JSON text) with its object ids named as the tool interface names them.
        #[wasm_bindgen(js_name = modelReply)]
        pub fn model_reply(&self, value: &str) -> Result<String, JsError> {
            self.0.model_reply(value).map_err(error)
        }

        /// What changed since the version `since` (a receipt): `{"changes": StateDiff}`, or
        /// `{"changes": null, "unavailable"}` when the KDM state's log does not hold it.
        #[wasm_bindgen(js_name = changesSince)]
        pub fn changes_since(&self, since: &[u8]) -> String {
            self.0.changes_since(since).to_string()
        }

        /// Opens a file with the KDM state a host stored for it (the Kit UI protocol's `kdm_state`
        /// capability); a KDM state that does not open is ignored and the file opens plainly.
        /// `file_unchanged` is the frame's `fileUnchanged`: the file is the one the KDM state was
        /// stored with, so the KDM state's comments stay; otherwise the file's comments win.
        #[wasm_bindgen(js_name = openWithKdmState)]
        pub fn open_with_kdm_state(
            name: &str,
            bytes: &[u8],
            snapshot: &[u8],
            blobs: &[u8],
            file_unchanged: Option<bool>,
        ) -> Result<WebDocument, JsError> {
            crate::VectorDocument::open_with_kdm_state_keeping(name, bytes, snapshot, blobs, file_unchanged == Some(true)).map(Self).map_err(error)
        }

        /// Whether the drawing has made its KDM state yet (it makes one on the first shared edit).
        #[wasm_bindgen(getter, js_name = hasKdmState)]
        pub fn has_kdm_state(&self) -> bool {
            self.0.has_kdm_state()
        }

        /// The KDM state's own document id, for the Kit UI protocol's `kdmState/info` message.
        /// `undefined` before the drawing has made a KDM state yet.
        #[wasm_bindgen(getter, js_name = docId)]
        pub fn doc_id(&self) -> Option<String> {
            self.0.doc_id()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kition_kit::testing::check_contract;
    use kition_kit::tools::PointerButton;

    /// A 200 × 100 pt drawing with one rectangle.
    fn fixture() -> Vec<u8> {
        let mut doc = VectorDocument::create("Drawing.kvector", 200, 100).unwrap();
        doc.execute("shape.rectangle", json!({ "x": 20, "y": 10, "width": 50, "height": 30 })).unwrap();
        doc.save(None).unwrap()
    }

    #[test]
    fn keeps_the_kit_contract() {
        check_contract::<VectorDocument>(&fixture(), "Drawing.kvector", |doc| {
            doc.execute("shape.ellipse", json!({ "x": 100, "y": 20, "width": 60, "height": 60 })).map(|_| ())
        })
        .unwrap();
    }

    #[test]
    fn renders_the_artboard_and_its_art() {
        let doc = VectorDocument::open("Drawing.kvector", &fixture()).unwrap();
        assert_eq!((doc.width(), doc.height()), (200, 100));
        let pixels = doc.render(0.0, 0.0, 1.0, 200, 100).unwrap();
        let at = |x: usize, y: usize| &pixels[(y * 200 + x) * 4..(y * 200 + x) * 4 + 4];
        assert_eq!(at(5, 5), &[255, 255, 255, 255], "the artboard is white");
        assert!(at(20, 25)[..3].iter().all(|&channel| channel < 160), "the rectangle's dark stroke: {:?}", at(20, 25));
        let sharp = doc.render(18.0, 8.0, 8.0, 64, 64).unwrap();
        assert_eq!(sharp.len(), 64 * 64 * 4, "zoomed in, drawn at the zoom");
        assert!(doc.inspect().unwrap()["canUndo"].is_boolean());
    }

    #[test]
    fn rejects_foreign_native_format_tags_even_under_the_native_extension() {
        let ours = fixture();
        // The same parts in a file whose meta.json names another product's format.
        let parts = kition_vector_format::read(&ours).unwrap();
        let foreign = kition_vector_format::Format { name: "otherapp", ..kition_vector_format::VECTOR }.write(&parts).unwrap();
        assert_ne!(foreign, ours);
        for name in ["Drawing.otherapp", "Drawing.kvector"] {
            assert!(VectorDocument::open(name, &foreign).is_err(), "{name}");
        }
        let doc = VectorDocument::open("Drawing.kvector", &ours).unwrap();
        let saved = doc.save(Some("Drawing.kvector")).unwrap();
        assert!(kdm_model::file::load(&saved).is_ok());
    }

    #[test]
    fn the_engines_rectangle_tool_draws_through_pointer_events() {
        let mut doc = VectorDocument::open("Drawing.kvector", &fixture()).unwrap();
        assert!(doc.tools().iter().any(|tool| tool.id == "rectangle"), "{:?}", doc.tools().iter().map(|tool| tool.id.clone()).collect::<Vec<_>>());
        doc.select_tool("rectangle", 1.0).unwrap();
        let before = doc.revision();
        let event = |action, x, y| ToolPointer {
            action,
            x,
            y,
            mods: ToolMods::default(),
            pressure: 1.0,
            zoom: 1.0,
            button: PointerButton::default(),
            clicks: 1,
        };
        doc.pointer(&event(PointerAction::Down, 100.0, 50.0)).unwrap();
        let dragging = doc.pointer(&event(PointerAction::Drag, 150.0, 80.0)).unwrap();
        assert!(dragging.busy, "the tool is mid-drag");
        doc.pointer(&event(PointerAction::Up, 150.0, 80.0)).unwrap();
        assert!(doc.revision() > before);
        let objects = doc.inspect().unwrap()["objects"].as_u64().unwrap_or(0);
        assert!(objects >= 3, "a second rectangle was drawn ({objects} objects)");
    }

    #[test]
    fn the_selection_shows_as_overlays_in_document_pixels() {
        let mut doc = VectorDocument::open("Drawing.kvector", &fixture()).unwrap();
        doc.select_tool("selection", 1.0).unwrap();
        doc.execute("edit.selectAll", json!({})).unwrap();
        let shown = doc.state(0.0, 0.0, ToolMods::default(), 1.0);
        let paths = shown.overlays.iter().filter(|overlay| matches!(overlay, ToolOverlay::Path { .. })).count();
        let anchors = shown.overlays.iter().filter(|overlay| matches!(overlay, ToolOverlay::Anchor { .. })).count();
        assert!(paths >= 2, "the outline and the bounding box: {:?}", shown.overlays);
        assert_eq!(anchors, 4 + 1 + 8, "four anchors, the centre, and eight box handles");
        assert!(
            shown
                .overlays
                .iter()
                .any(|overlay| matches!(overlay, ToolOverlay::Anchor { x, y, .. } if (*x - 20.0).abs() < 1e-6 && (*y - 10.0).abs() < 1e-6))
        );
        doc.execute("edit.deselectAll", json!({})).unwrap();
        assert!(doc.state(0.0, 0.0, ToolMods::default(), 1.0).overlays.is_empty());
        let hovering = doc
            .pointer(&ToolPointer {
                action: PointerAction::Move,
                x: 20.0,
                y: 25.0,
                mods: ToolMods::default(),
                pressure: 1.0,
                zoom: 1.0,
                button: PointerButton::default(),
                clicks: 1,
            })
            .unwrap();
        assert_eq!(hovering.overlays.len(), 1, "the hover highlight");
    }

    #[test]
    fn mutates_means_the_command_changes_the_drawing() {
        let doc = VectorDocument::open("Drawing.kvector", &fixture()).unwrap();
        let commands = doc.commands();
        let flag = |id: &str| commands.iter().find(|command| command.id == id).map(|command| command.mutates);
        for id in [
            "shape.rectangle",
            "arrange.group",
            "edit.undo",
            "edit.redo",
            "edit.cut",
            "file.new",
            "file.save",
            "command.batch",
            "select.save",
            // Export for Screens remembers its settings in the drawing when the session edits it
            // (a read-only session's runs, as the read-only rules let `file.export*` through, and
            // leaves the drawing alone: `a_viewer_exports_for_screens_and_the_drawing_stays`).
            "file.exportForScreens",
        ] {
            assert_eq!(flag(id), Some(true), "{id} changes the drawing");
        }
        for id in [
            "edit.selectAll",
            "edit.deselectAll",
            "view.drawMode",
            "edit.copy",
            "file.export",
            "file.render",
            "edit.find",
            "file.exportForWeb",
            "file.saveCopy",
            "layer.setCurrent",
            "file.inspect",
        ] {
            assert_eq!(flag(id), Some(false), "{id} does not change the drawing");
        }
        for id in VIEWING {
            assert!(flag(id).is_some(), "{id} is a command");
        }
    }

    #[test]
    fn commands_that_do_not_mutate_leave_the_kdm_state_alone() {
        let mut doc = VectorDocument::open("Drawing.kvector", &fixture()).unwrap();
        doc.execute("shape.ellipse", json!({ "x": 100, "y": 20, "width": 60, "height": 60 })).unwrap();
        let before = doc.version().unwrap();
        for (id, params) in [
            ("edit.selectAll", json!({})),
            ("select.inverse", json!({})),
            ("edit.deselectAll", json!({})),
            ("edit.selectAll", json!({})),
            ("edit.copy", json!({})),
            ("view.drawMode", json!({ "mode": "behind" })),
            ("paint.toggleActive", json!({})),
            ("file.export", json!({ "format": "svg" })),
            ("file.export", json!({ "format": "png", "scale": 2, "background": {"rgb": "#FFFFFF"}, "pages": "1" })),
            ("file.export", json!({ "format": "pdf" })),
            ("file.export", json!({ "format": "eps" })),
            ("file.export", json!({ "format": "dxf" })),
            ("file.exportForWeb", json!({ "format": "png24" })),
        ] {
            assert!(!doc.commands().iter().any(|command| command.id == id && command.mutates), "{id}");
            let _ = doc.execute(id, params);
            assert_eq!(doc.version().unwrap(), before, "{id} committed to the KDM state");
        }
        doc.execute("arrange.group", json!({})).unwrap();
        assert_ne!(doc.version().unwrap(), before, "an edit commits");
    }

    #[test]
    fn viewer_refuses_drawing_commands() {
        let mut viewer = VectorDocument::open("Drawing.kvector", &fixture()).unwrap();
        viewer.set_read_only(true);
        let (version, bytes) = (viewer.version().unwrap(), viewer.save(None).unwrap());
        let commands = viewer.commands();
        for (id, params) in [
            ("object.blend.options", json!({"steps": 4})),
            ("select.editSaved", json!({"name": "detail", "delete": true})),
            ("shape.rectangle", json!({"x": 10, "y": 10, "width": 20, "height": 20})),
            ("command.batch", json!({"commands": [{"command": "edit.delete"}]})),
            ("file.properties", json!({"set": {"title": "changed"}})),
        ] {
            assert!(commands.iter().any(|c| c.id == id && c.mutates), "{id}");
            assert!(viewer.execute(id, params).unwrap_err().contains("read-only"), "{id}");
        }
        for id in ["file.properties", "file.inspect", "edit.selectAll", "edit.copy"] {
            viewer.execute(id, json!({})).unwrap();
        }
        assert_eq!(viewer.save(None).unwrap(), bytes);
        assert_eq!(viewer.version().unwrap(), version);
        assert!(!viewer.dirty());
    }

    #[test]
    fn a_viewer_exports_for_screens_and_the_drawing_stays() {
        let params = json!({ "formats": [{ "format": "png", "scale": 2 }], "prefix": "v-" });
        let mut viewer = VectorDocument::open("Drawing.kvector", &fixture()).unwrap();
        viewer.set_read_only(true);
        let (version, bytes) = (viewer.version().unwrap(), viewer.save(None).unwrap());
        let answer = viewer.execute("file.exportForScreens", params.clone()).unwrap();
        assert!(answer["files"].as_array().is_some_and(|files| !files.is_empty()), "{answer}");
        assert_eq!(viewer.version().unwrap(), version, "the KDM state gained nothing");
        assert_eq!(viewer.save(None).unwrap(), bytes, "the drawing's bytes are as they were");
        assert!(!viewer.dirty(), "nothing unsaved");
        assert_eq!(viewer.execute("file.exportSettings", json!({})).unwrap()["settings"], json!({}));

        // An editing session remembers the settings in the drawing, as before.
        let mut editor = VectorDocument::open("Drawing.kvector", &fixture()).unwrap();
        let version = editor.version().unwrap();
        editor.execute("file.exportForScreens", params).unwrap();
        assert_ne!(editor.version().unwrap(), version, "the settings are document data");
        assert_eq!(
            editor.execute("file.exportSettings", json!({})).unwrap()["settings"],
            json!({ "formats": [{ "format": "png", "scale": 2 }], "prefix": "v-" })
        );
    }

    #[test]
    fn export_answers_the_file_without_a_path() {
        let mut doc = VectorDocument::open("Drawing.kvector", &fixture()).unwrap();
        let answer = doc.execute("file.export", json!({ "format": "png", "scale": 2, "background": {"rgb": "#FFFFFF"}, "pages": "1" })).unwrap();
        assert!(answer["dataBase64"].as_str().is_some_and(|data| data.starts_with("iVBORw0KGgo")), "{answer}");
        let refused = doc.execute("file.export", json!({ "format": "svg", "path": "/tmp/x.svg" })).err().unwrap_or_default();
        assert!(refused.contains("path"), "{refused}");
    }

    fn press(doc: &mut VectorDocument, action: PointerAction, x: f64, y: f64) -> ToolResponse {
        doc.pointer(&ToolPointer { action, x, y, mods: ToolMods::default(), pressure: 1.0, zoom: 1.0, button: PointerButton::default(), clicks: 1 })
            .unwrap()
    }

    /// Art off the artboards stays drawn: the extent takes it in, the
    /// origin moving by whole steps, while the drawing's own coordinates, the ones commands and
    /// `inspect()` give, stay what they were.
    #[test]
    fn art_off_the_artboards_is_on_the_canvas_in_its_own_coordinates() {
        let mut doc = VectorDocument::open("Drawing.kvector", &fixture()).unwrap();
        assert_eq!((doc.width(), doc.height()), (200, 100), "art on the artboard leaves the extent as it was");
        doc.execute("shape.rectangle", json!({ "x": -150, "y": 20, "width": 40, "height": 40 })).unwrap();
        let inspected = doc.inspect().unwrap();
        let x0 = inspected["origin"][0].as_f64().unwrap();
        assert_eq!(inspected["origin"][1].as_f64(), Some(0.0), "nothing above the artboard: the top stays");
        assert!(x0 <= -150.0 - PASTEBOARD_MARGIN && (x0 / PASTEBOARD_STEP).fract() == 0.0, "the origin moved left by whole steps: {x0}");
        assert_eq!(doc.width(), (200.0 - x0) as u32);
        assert_eq!(inspected["selectionFrame"]["x"].as_f64(), Some(-150.0), "the drawing's coordinates are its own");
        // The rectangle is drawn on the pasteboard; around it nothing is (the backdrop shows).
        let (cx, cy) = (-130.0 - x0, 40.0);
        let pixels = doc.render(cx - 1.0, cy - 1.0, 1.0, 2, 2).unwrap();
        assert!(pixels[3] > 0, "the rectangle off the artboard is drawn: {:?}", &pixels[..4]);
        let empty = doc.render(cx + 40.0, cy, 1.0, 2, 2).unwrap();
        assert_eq!(empty[3], 0, "the pasteboard itself is clear");
        let board = doc.render(-x0 + 5.0, 5.0, 1.0, 1, 1).unwrap();
        assert_eq!(board, vec![255, 255, 255, 255], "the artboard is white where it was");
    }

    /// A drag keeps the origin it began with, so its pixels go on meaning the same points; the
    /// release lets the extent take in where the art went.
    #[test]
    fn a_drag_off_the_artboard_keeps_its_origin_until_the_release() {
        let mut doc = VectorDocument::open("Drawing.kvector", &fixture()).unwrap();
        doc.select_tool("selection", 1.0).unwrap();
        press(&mut doc, PointerAction::Down, 45.0, 25.0);
        press(&mut doc, PointerAction::Drag, 0.0, 25.0);
        press(&mut doc, PointerAction::Drag, -100.0, 25.0);
        assert_eq!(doc.origin(), Point::new(0.0, 0.0), "the origin holds while the drag lasts");
        press(&mut doc, PointerAction::Up, -100.0, 25.0);
        let bounds = doc.inspect().unwrap()["selectionFrame"].clone();
        assert_eq!(bounds["x"].as_f64().map(f64::round), Some(-125.0), "moved by the drag: {bounds}");
        assert!(doc.origin().x < -125.0, "after the release the extent takes the rectangle in: {:?}", doc.origin());
    }

    /// A drag that moves the selection names the area it changed (where the art was and is), and
    /// the page repaints only that.
    #[test]
    fn a_drag_of_the_selection_repaints_only_where_it_was_and_is() {
        let mut doc = VectorDocument::open("Drawing.kvector", &fixture()).unwrap();
        doc.select_tool("selection", 1.0).unwrap();
        press(&mut doc, PointerAction::Down, 45.0, 25.0);
        press(&mut doc, PointerAction::Drag, 55.0, 30.0);
        let _ = doc.take_damage();
        press(&mut doc, PointerAction::Drag, 75.0, 35.0);
        let damage = doc.take_damage().expect("the moved rectangle's area");
        assert!(damage.x0 <= 30.0 && damage.y0 <= 15.0 && damage.x1 >= 100.0 && damage.y1 >= 50.0, "{damage:?}");
        assert!(damage.x1 - damage.x0 < 120.0, "not the whole drawing: {damage:?}");
        assert!(doc.take_damage().is_none(), "taken once");
        press(&mut doc, PointerAction::Up, 75.0, 35.0);
        assert!(doc.take_damage().is_none(), "the release repaints everything");
    }

    /// While the Pen draws a path it takes Enter and Backspace ahead of their shortcuts, and says
    /// so in `inspect()`; once Enter ended the path the keys are the shortcuts' again.
    #[test]
    fn the_keys_a_tool_takes_are_in_the_inspect() {
        let mut doc = VectorDocument::open("Drawing.kvector", &fixture()).unwrap();
        doc.select_tool("pen", 1.0).unwrap();
        let keys = |doc: &VectorDocument| doc.inspect().unwrap()["toolKeys"].clone();
        assert_eq!(keys(&doc), json!([]));
        for (x, y) in [(120.0, 60.0), (160.0, 80.0)] {
            press(&mut doc, PointerAction::Down, x, y);
            press(&mut doc, PointerAction::Up, x, y);
        }
        let taken = keys(&doc);
        assert!(taken.as_array().is_some_and(|keys| keys.contains(&json!("Enter")) && keys.contains(&json!("Backspace"))), "{taken}");
        doc.key("Enter", ToolMods::default(), 1.0).unwrap();
        assert_eq!(keys(&doc), json!([]), "the path ended");
    }

    #[test]
    fn bad_input_is_an_error_not_a_panic() {
        assert!(VectorDocument::open("Broken.kvector", b"not a drawing").is_err());
        let mut doc = VectorDocument::open("Drawing.kvector", &fixture()).unwrap();
        assert!(doc.execute("no.such.command", json!({})).is_err());
        assert!(doc.select_tool("no-such-tool", 1.0).is_err());
        assert!(doc.save(Some("Drawing.svg")).is_err());
    }
}
