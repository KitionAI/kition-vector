# Architecture

How the Vector engine is built. Day-to-day rules (other vendors' products, never crash, quality gates) are in
[development.md](development.md).

## Shape

A Cargo workspace of engine crates under `crates/`, the headless kit executable `bindings/headless` and
`xtask`, pure Rust. `bindings/wasm` compiles the same engine to
WebAssembly for Kition's in-page editor (`web/`); `bindings/headless` serves the same engine headless, over
Kition's Kit Protocol, for Kition's agent.

## Layers

`cargo xtask layers` (part of `cargo xtask ci`) enforces that a crate depends only on lower layers. Table: `tools/xtask/src/layers.rs`.

| Layer | Crates | Role |
|---|---|---|
| L0 | `geom`, `color`; `affinity` (standalone, no workspace deps) | curves and transforms (on `kurbo`), colour models, ICC and conversions; the Affinity reader |
| L1 | `doc` | the document model: artboards, layers, objects, appearance, text, symbols; pure data + serde, structural sharing |
| L2 | `pathops`, `brush`, `trace`, `text`, `effects`, `plugins`, `three-d` | booleans/Shape Builder/offset/outline; brushes; Image Trace; fonts, shaping (HarfRust, skrifa), bidi and layout; live effects and the pixel-filter pipeline; sandboxed WebAssembly plug-ins (wasmi); 3D surfaces of revolution, projection and shading (`three-d`, on `geom` only) |
| L3 | `render`, `svg`, `pdf`, `format`, `eps`, `cad`, `metafile` | document to pixels (`vello_cpu`, multithreaded); SVG, PDF, native JSON, EPS/PostScript (with its own interpreter), DXF, EMF/WMF readers and writers |
| L4 | `tools` | tool state machines: pointer events in, commands and overlays out (Pen, Direct Selection, smart guides…) |
| L4 | `kdm-model` | Kition's own: the drawing as a `kit.vector` KDM state (layer tree, per-object registers, type objects' and threaded stories' rich text, symbols' art trees, named lists, guides, settings, images: an `Image`'s `blob` and `proxy` hold the shared asset reference `{"asset": "kition-asset:<sha256>", "mime", "size"}` of bytes kept beside the KDM state), its reader, diff writer and post-merge repair, and `VectorSession` for the engine's command bridge |
| L5 | `engine` | sessions, history (unlimited undo by structural sharing), selection, the command registry (721 commands), file I/O, the panic guard |
| L6 | `kition-vector-kit` | Kition's in-page Vector engine, compiled to WebAssembly |
| L7 | `bindings/headless`, `xtask` | the headless kit executable for Kition's agent; build tooling |

`testkit` holds test helpers (fixtures, generators, render comparison) and is only a dev-dependency.

## Everything is a command

Every user-visible action is a `CommandSpec` in `crates/engine/engine/src/cmd/*` (id, label, menu path, shortcut,
params doc, `enabled`, `run`, journal flag). Tools emit commands (begin, preview, commit). The editor and
Kition's agent both reach the same registry, so anything a user can do an agent can do. `command.batch` runs
several as one undo step.

## Editor

The kit draws its own editor: `web/` is a React app on `@kition/sdk/editor` (the shared kit UI library
in kition-sdk's `@kition/sdk`) with the menu bar, the tool rail with flyouts, the artboard canvas, and the
Properties, Layers, Swatches, Align and Pathfinder panels. A host (Kition, or `web/dev.html` for
development) shows it in an iframe and talks to it over the Kit UI protocol (`kition-kit-ui/1`,
kition-sdk's `docs/platform/reference/ui-protocol.md`). Labels and command titles are English,
translated by the catalogs in `web/src/i18n/upstream/` and, where those lack a label, by `PHRASES` in
`web/src/strings.ts` (beside the editor's own `en-US` and `zh-CN` strings). Files go only through the
host.

The editor is thin: its panels read engine state and act through commands, and it is styled only with
the host's theme tokens and `@kition/sdk/editor` components. Tools run in the engine (`KitTools`):
pointer, key and text events in; requests, overlays and a cursor out. Editor chrome is never drawn into
the rendered pixels.

`bindings/wasm` compiles the engine to WebAssembly on the kition-sdk crate. The contract and the Kition
platform rules are kition-sdk's (`docs/platform/kits/engine.md`,
`docs/platform/reference/ui-protocol.md`), and the agent protocol is KHP's
([kitharness](https://github.com/kitharness/kitharness)); they change there, not here.
`kition-vector-kit` keeps passing `kition_kit::testing::check_contract`, and `kit.json` passes
kition-sdk's `tools/check-manifest.mjs`.

### Comments

A drawing's comment threads are kition-sdk's shared `CommentThread` and `Comment` objects in its
KDM state, beside the drawing (`crates/kdm/kdm-model/src/comments.rs`): nothing in the drawing points
at a thread. The commands are kition-sdk's shared `comment.*` (`kition_kit::comments`) with the
drawing's anchor, `kdm.CommentAnchor` in two forms: on objects, `{ ids: ["shape:…"], point?, quote?,
label? }` (the pin at the first object's frame's top-right corner, or at `point` from its top-left
corner; `quote` the words selected in type when the thread was made: a thread is on the object,
never on a range of its characters), or at a point of an artboard, `{ page: "artboard:…", point,
label? }` (from the artboard's top-left corner). The anchor names objects and artboards by their
tool ids, which a save and an open keep. A comment write is one transaction of its caller that is no
undo step (`VectorSession::write_comments`), so Undo never takes a comment back; `comment.list`
marks a thread whose objects (or artboard) are all gone `orphaned`, and it keeps its anchor, so Undo
of the deletion gives it its place again. The editor's `comment.goto`, `comment.next` and
`comment.previous` answer a thread and its anchor. A comment keeps the people it mentions
(`mentions`, KitCommon CM-C13). A person who may only comment runs the writes on a read-only drawing
(the engine manifest's `commentCommands`, kit.json `collaboration.comments`). Who may change or
delete a comment is KitCommon CM-C12's one rule, by the comment role the editor sets when the
drawing opens (`setCommentRole`, kept by `VectorDocument` since the KDM state is made lazily): its
author changes its text, one who may edit deletes any comment, a commenter only their own. The
document's comments part (`comments.json`, Kit UI protocol UI-R8) is the home of an SVG's comments
(kit.json `collaboration.comments.home`: `.svg`) and a mirror of a `.kvector`'s; the editor brings
it into the drawing once it opened (`reconcileComments`, `VectorSession::reconcile_comments`). An
agent is not offered the comment commands yet (`agent.editorOnly`).

In the editor (`web/src/canvas/CommentPins.tsx`, `web/src/canvas/comments.ts`; by hand:
`web/tests/comments-by-hand.mjs`) New Comment comes from the frame's comments panel, the canvas
menu (on objects, on type being edited and on the empty canvas) and Cmd/Ctrl+Alt+Shift+M
(Cmd/Ctrl+Alt+M is Object › Envelope Distort › Make with Mesh…). It goes at the point the menu was
opened at on the empty canvas; on the type being edited, quoting its selected words; on the
selected objects; else the editor asks for a place (a crosshair and a hint; a press puts it there,
Escape cancels). While it is written its place stays marked (the objects outlined with a dashed
line, or a dashed dot). Each open thread has a pin; a press shows its thread beside the pin, on its
right (a pin too near the canvas's right edge moves the view first, so the thread does not cover
the object); a thread selected in the panel moves the view to its place, keeping the zoom, and
selects its objects. A resolved thread has no pin unless it is selected in the panel; a thread
whose objects are gone has none, and the panel marks it.

## Rendering

The canvas is rasterized on the CPU by `vello_cpu`, with caches per object and per effect: multithreaded in
native builds, single-threaded in the WebAssembly build, which the editor runs in a Web Worker, off the page's
thread. The editor draws the rendered pixels on a 2D canvas (`@kition/sdk/editor`). Raster effects are rendered
offscreen per object and cached while panning. See [hardware-parity.md](parity/hardware-parity.md).

### Fonts

The kit never draws with the machine's fonts itself. The engine has one font compiled in, Source
Sans 3 Regular, which everything falls back to: in a page and in the `kition-vector` executable alike.
The others are files the kit brings (`kit.json` `resources`), which `resources.lock.json` lists with
their SHA-256, licence and package. No package of the kit holds one; the host lends each when a text
needs it (kition-sdk's engine contract, E9c). Of each the engine knows the names, the styles and the
characters (`crates/support/text/src/to_come.rs`): it picks the face of a text as if every file were here, and asks
for the file of a face text is shaped, measured or drawn with (`packageResources()`). So a drawing reads only
the fonts it is set in and looks the same whichever came first, and a list of families reads none. Text
whose fonts are to come is laid out once they are here.

A character the font of a text lacks is drawn in the first of the kit's fonts that has it, in one order
for every host: the kit's own, Droid Sans Fallback (Chinese and Japanese), Nanum Gothic (Korean), the
other families of the font menu, then the Japanese and Arabic ones. Nothing in a drawing says the
language of a text, so Japanese is drawn in the Chinese font unless it names one of the Japanese fonts.

A process with no host to lend them (a test, a tool) has the font compiled in and the installed ones.
The crates' tests turn on the feature `test-fonts` of `kition-vector-text`, in `[dev-dependencies]`
only: with it the database also has the Latin fonts of the kit's default styles, out of this repository
and its kition-resources checkout. They are read, not compiled in, so no build of the executable holds them.

The fonts installed where the host runs are the host's to lend (E9b): the kit names the families a
drawing's text uses (`fontFamilies()`), and those a command sets text in before it runs
(`commandFonts()`). A lent face comes before one of the same name the kit has, and draws only text that
names its family. `text.fontList` offers what the host can lend beside the kit's own.

Reading an SVG, a PDF or an EPS file places its text by its width. A drawing opened before a font of its
text came is therefore read again from the same file and KDM state once that font is here
(`bindings/wasm/src/fonts.rs`), as long as nothing was changed or shared since; after that its text is
laid out again where it stands.

## Files

A `.kvector` file is kition-sdk's Kition document file (`KitModel` M25 to M27), read and written by
`kition-container` for the drawing's format (`crates/formats/format`): a ZIP whose entries are a stored
`mimetype` (`application/vnd.kition.vector+zip`, the media type `kit.json` declares), `meta.json`
(`format` `kition.vector`, `formatVersion` 1, `kit` `kit.vector`, `kdm`, `schemaVersion`, `docId`) and
`content.json`, the drawing's KDM state content in the KDM content encoding (C1 to C16), written by
`kdm-model`'s `file` module. The file holds no history, nothing of one person's editing, no preview and
no bytes: an image, a linked image's preview, a placed document's file and an embedded ICC profile are
asset references (`kition-asset:<sha256>`, M30) whose bytes the host keeps. A **package** is the same
file with the bytes of the assets its content names under `assets/<sha256>`: what the engine writes
itself (Save to a path, Preserve Editing in SVG, PDF, `.ai` and EPS, library graphics, packaged
documents), what the headless kit saves (no host keeps attachments for it:
`kition_vector_kit::hosting::package_every_file`), and what the committed conformance drawings, case inputs and the editor's sample are. A
drawing opened from a package saves as one, and the editor's save writes back the other entries a file held. The
document id comes from the content (a UUID of its SHA-256), so the same drawing saves to the same
bytes in every session. A file that is not the drawing's is refused with `not-a-vector`, `damaged` or
`too-new`; nothing of an earlier layout is read. Saves are atomic. The `FORMATS` table in
`crates/engine/engine/src/cmd/fileio/mod.rs`
lists every format read or written; importers are fuzzed (`crates/engine/engine/tests/import_fuzz.rs`). See
[file-format-parity.md](parity/file-format-parity.md).

Kition creates a drawing as an SVG (`kit.json`'s first `creates` entry; `.kvector` is the second): an
SVG whose `<metadata>` carries the drawing's `.kvector` file as its editing data, a package with every
asset it names and the other entries the file held, beside the first artboard's art as Save writes it.
Opening such an SVG restores the drawing from that data, so it loses nothing a `.kvector` keeps, and a
drawing whose own file is such an SVG (made as `.svg`, or opened from one whose data restored it) saves
as one again (`VectorDocument::save`; the engine's `file.formatOptions` answers `svg` for it). An SVG
whose markup another app changed since, or one with no editing data, opens as its artwork and saves
as a `.kvector`, never over that SVG. `.svg` is also among `exports` (KHP K5 allows an edit format
there): File › Export and the agent's export write a plain SVG, without the editing data, as a new
file that is not the open document.

The file's content also holds the drawing's comment threads ([Comments](#comments)), each thread
and comment under its own id, so a drawing saved and opened again has the same threads; an SVG
carrying the drawing's editing data holds them in that `.kvector` file.

### Stored values

What a drawing's KDM state holds (and a native file's `content.json` with it) follows kition-sdk's
`KitModel` M28 to M30, and it is the same JSON that commands take and answer, `file.json` and
`file.node` report, plug-ins receive and the editor reads (one value, one JSON form). The engine's
Rust types carry it in their serde attributes; `kition_vector_doc::stored` holds the values whose
JSON differs from their Rust shape. The interchange formats (SVG, PDF, `.ai`, EPS, EMF/WMF,
Affinity, DXF) are written from the Rust values, so their output does not follow from this JSON.

- **Form.** Member names are lower camelCase (`fontFamily`, `strokeWidth`, `knockoutShape`,
  `graphicStyle`, `swatchGroups`, `rasterEffectsPpi`); so are the keys of the `Drawing.settings`
  map (`colorMode`, `savedSelections`, `rasterEffects`, `printSetup`) and the marks of a story's
  text (`fontFamily`, `hScale`, …; a paragraph's attribute `leftIndent` is the mark
  `paragraphLeftIndent`). Words are lower camelCase (`"nonZero"`, `"triangleOpen"`, `"colorBurn"`,
  `"feetInches"`, `"onPath"`, `"symbolInstance"`). A value of several shapes names its shape by
  `kind`: a node's data (`{"kind":"path",…}`), a paint (`{"kind":"solid","color":{…}}`,
  `{"kind":"gradient",…}`, `{"kind":"pattern","pattern":"Dots"}`, `{"kind":"none"}`), an
  appearance item, a live shape, an envelope (`envelopeKind`), a repeat (`repeatKind`), a pattern
  tiling, a text's layout (`textKind`), an area fit, a blend's spacing
  (`{"kind":"steps","steps":4}`), a dataset value (`{"kind":"text","text":"…"}`), a brush
  and its colorization and scale. No `null` is written: an unset member is left out, an unset
  register is not in the content, and a reader takes a missing member as unset; an image whose
  preview goes away loses its `proxy` register. Lists whose entries may be unset are written as
  the entries that are set: a graph's `seriesKinds` (`[{"series":1,"kind":"line"}]`), a blend's
  `starts` (`[{"key":0,"anchor":3}]`); a width profile's points are `{"at","left","right"}`, a
  recorded pressure's `{"at","pressure"}`, an object's data attributes `{"name","value"}`.
- **Shared print forms.** A colour is the shared `kdm.Color` (`{"rgb":"#RRGGBB"}`, `{"cmyk":[…]}`,
  `{"gray":level}`, `{"lab":[…]}`), a gradient
  `{"kind","stops":[{"position","color","opacity","midpoint"}]}` and a path
  `{"subpaths":[{"anchors":[{"p":[x,y],"in"?,"out"?,"kind"?}],"closed"}]}`, the forms kition-layout
  stores too; only their names and words follow the rules above.
- **Assets.** An image's bytes and a linked image's preview are asset references (an `Image`'s
  `blob` and `proxy`, `{"asset":"kition-asset:<sha256>","mime","size"}`, `KitModel` M30), and so
  is an embedded ICC profile (`embeddedProfiles`, `{"asset","mime"}` by profile name).
- **Numbers.** An `f32` (a colour component, an opacity, a gradient stop) is stored as the
  shortest decimal that names it (`0.15`, not `0.15000000596046448`) and reads back as the same
  `f32`. `docs/format.md` describes every stored value; the schema says the same
  (`KitModel` M31), and a test checks a drawing using every feature against it.

Units:

| Value | Unit |
| --- | --- |
| A position, a size, a stroke width, a dash, a font size, leading, an indent, a spacing, a baseline shift, a guide's position, an inset or offset | px (SVG user units, 96 to the inch), in the drawing's space, whose y axis points down |
| A transform (`xf`) | an affine matrix `{a, b, c, d, e, f}`, `e` and `f` in px |
| An angle (a gradient's `angle`, a character's `rotation`, `bboxAngle`, a repeat's angles, a live ellipse's `pie`, a brush's angle) | degrees, from x+ toward y+ (clockwise on the y-down page) |
| Opacity, a tint, a gradient stop's `position`, `opacity` and `midpoint`, a position along a path (`start`, `end`), a width profile's points, a pen pressure, a layer's `dimImages`, a pattern's `dimCopies`, a graph's `columnWidth` and `clusterWidth`, a character's `hScale` and `vScale`, `smallCaps`, superscript and subscript `size` and `position`, Shrink Text to Fit's `minScale`, a stroke's `arrowScale`, a warp's `bend` and distortions, a brush's proportions | a ratio, 1 being 100% |
| Tracking and kerning | 1/1000 em |
| A colour | the shared `kdm.Color`: `{"rgb": "#RRGGBB"}`, `{"cmyk": [c, m, y, k]}` (0 … 1), `{"gray": level}` (0 black … 1 white), `{"lab": [l, a, b]}` (CIE L\*a\*b\*, D50) |
| An image object's `width` and `height` | pixels of the image |
| The resolution of raster effects (`rasterEffectsPpi`) | pixels per inch |
| A date (File Info's `created`, `modified`, a link's `modified`) | ISO 8601 UTC (`2026-12-05T09:30:00Z`) |

Commands take and answer the same units. A calligraphic brush's `variation` and `modes` name
their members (`{angle, roundness, size}`), and so do a scatter brush's ranges (`{min, max}`) and
`modes` (`{size, spacing, scatter, rotation}`).

## Agent control

Kition's agent drives the same engine as the editor through `bindings/headless`, the headless kit executable,
over Kition's Kit Protocol (see kition-sdk's `docs/platform/`).

## Robustness

No panics in shipped code (workspace clippy lints ban `unwrap`, `expect`, `panic!` and friends outside tests);
`kition_vector_engine::guard` catches a panic at every entry point and rolls the document back. See
[development.md](development.md#never-crash-no-panics-in-shipped-code).

## Live co-editing

Vector opens the file and its stored KDM snapshot together. With ordered editing enabled, the
host starts the engine at its checkpoint sequence, submits the pending bytes, delivers remote
batches in server order and acknowledges the exact bytes accepted. Personal Undo produces
another batch. The engine uses the SDK document macro for these operations and for the
per-batch object identities used by history. A drawing has no grid axes.

The drawing owns a tree of nodes and a separate ordered artboard list. Layers and groups own
nodes. An artboard is a rectangle and art can cross its edge. The host uses page-class leases
with the following JSON scope strings.

| Operation | Scope | Held during |
|---|---|---|
| Move, resize, restyle or delete existing artwork | `{"type":"object","page":"<parent>","id":"<node>"}` for each target | Command, pointer gesture, panel scrub or dialog preview |
| Edit or remove a layer or group | Its object scope and `{"type":"page","page":"<container>"}` for its subtree's containers | Command or gesture |
| Reorder artwork, create or delete a layer | Its parent's page scope. The root layer order is `drawing`. Existing targets also take their object scopes. | Structural edit, including the source and destination when reparenting |
| Change artboard order or membership | Page `drawing.artboards`. An affected existing artboard takes its own object scope on that page. | Structural edit |
| Move or change an artboard | Its object scope on `drawing.artboards` | Command or gesture |
| Add fresh artwork or type into a text story | No lease | Text merges in the node's or thread's marked text field |

Presence uses durable KDM IDs. For text it includes Unicode character offsets and both ends of
the selection. The SDK collaboration overlay locates object bounds, text carets and selected
text through the drawing layout and the current canvas transform. Export, print and thumbnail
rendering read the engine drawing. Remote deletion prunes the selection and closes an active
text edit on the removed object and tells the editor. A property preview follows the merged
drawing and commits as one step on release or confirmation. Freehand extensions use the
existing path, and strokes that cut or erase reserve the artwork they reach. A shared native
checkpoint is serialized with the IDs a fresh reader assigns to the KDM state. Existing
sessions retain their own numeric tool handles during concurrent object creation.
