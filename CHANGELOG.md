# Changelog

## Unreleased

- A `.kvector` that carries some of its pictures and has lost others opens with the ones it has; it was refused as damaged. `vector_check` names each picture that is missing, one of a symbol or a pattern too, the canvas crosses out its frame, and a save keeps its place in the file.
- A drawing saves itself a moment after an edit, as the other editors do. A drawing whose tab was closed before Save lost its edits. Only its own file is written so: never one of another format, whatever its name, nor while a pattern is being edited.
- A drawing whose pattern is being edited stays unsaved until Done, after Save too. It counted as saved although no file held the pattern as it was being drawn, and closing the drawing lost that.
- After Save on an SVG that another program made, Open in the notice opens the `.kvector` written beside it. It looked for the file in the wrong folder when the drawing was in one.
- An SVG that another program changed opens as every viewer shows it, and the editor says so, as `vector_inspect` does to an agent. It opened from the editing data stored in it, so the change was dropped.
- An agent's step that would change an SVG another program made is refused before it runs, with what to do instead, in the editor as in the tools, Undo and Redo and a batch of the object model among them. All the steps ran, and only the save at the end was refused.
- A drag still held while a save runs stays unsaved until the next one, and so does what is drawn or commented before the host has written the file. It was lost when the drawing was closed.
- When another program saves the `.kvector` of an open drawing, the drawing takes its comments and other parts too. The next save wrote the old ones back.
- A copy, an export that can be edited again (`.ai`, EPS, SVG and PDF with Preserve Editing) and a print that would lack a picture, or hold only its small preview, are refused with the number missing; a PNG or a plain SVG says it in its warnings, and the editor says it after a save. They were written without a word.
- A copy saved under another name holds the comments. A colour profile kept in a `.kvector` stays in it.
- An agent's `before` puts an object right below the one it names, and several in their order.
- Save on a file of another format that somebody named `.kvector` (a PDF, a picture, another program's SVG) writes a new `.kvector` beside it, and an agent's step on it is refused before it runs. Save replaced the file.
- A space that another program added to or took out of the text of an SVG counts as a change of it, so the SVG opens with that text. Vector dropped the change and wrote the old text back.
- A PDF or an `.ai` whose editing data lost its hash in another program opens as its pages show it, and says so. It opened from the editing data, so what the other program changed was dropped.
- After an undo and a new edit, each Undo takes back one edit. One of them could take an older edit with it.
- Undo is off once there is nothing left it can take back. After more than 100 edits it stayed on and did nothing.

## 0.2.2026122601

- The editor reads only the fonts a drawing is set in, when it opens it, and offers and uses the fonts installed on the computer where the host lends them. Its engine held 8 more (3.0 MB) for every drawing, and text of a file set in a font that came later kept the place another font had given it.
- A host's steps through the tools (`origin: "system"`) take the parameters and ids `vector_commands` lists, on a file that is open too, and answer the same ids. The kit read them as its editor's own calls and refused what the guide shows, such as `shape.rectangle`.
- The summary of a drawing says what is in it (`2 artboards, 1200 × 800 px, 14 objects`, or `empty`). It named the artboards and their size alone.

## 0.2.8

- A picture an agent placed in a `.kvector` is there the next time the drawing is opened: the headless
  kit has no host that keeps the pictures, so the `.kvector` it saves carries them
  (`assets/<sha256>`), and an agent's draft travels with its pictures. Before, the file only named
  them, and the picture was gone after a restart or when another server merged the draft.
- An agent's edit of a `.kvector` you saved keeps your pictures. The file names them and your host keeps
  their bytes, which the headless kit does not have; it saved a drawing that named them no more, and
  they were gone. `image.place` is refused in such a drawing, saying why; `vector_check` says that the
  pixels are not here.
- The editor opens a drawing with the pictures the host kept for it. A drawing opened again in a new
  page lost each picture that only the host had.
- Chinese, Japanese and Korean text shows in the pictures an agent makes: the headless kit carries the
  editor's two fonts for them (6 MB). Every such character was a box.
- The agent's guide and the README say which files the tools open: `.svg` and `.kvector`. An `.ai` or
  an `.eps` opens in the person's editor only.
- Undo is offered and works while you type into a drawing just opened. It was off until the caret
  moved or the typing ended, when nothing had been changed before.
- Korean text shows in the editor: the package carries Nanum Gothic (2 MB), loaded only once a drawing
  has text the other fonts cannot draw; it is in the font menu too. Every syllable was a box. Chinese
  and Japanese text looks as before.
- `kit.json` claims conformance level `agent-ready`; the headless tests run the shared check.
- `file.render` is the kit's render command (`agent.render`). Its `target` takes one of `artboard`,
  `id` (an object, a layer or an artboard) and `objectId` (as a diagnostic gives it): an object or a
  layer is drawn where it stands. The picture is drawn on white with the canvas's edge smoothing (it
  was transparent), and a drawing without an artboard shows all its visible art (it was refused).
- The `txt` export of a drawing without text is one empty line, with a warning (it was an empty file).
- A `.kvector` whose `content.json` holds a host's snapshot (the content with its `version`) is
  refused as `damaged`; it was taken for the file's content.
- The line the tools say about an open drawing is its artboards and their size ("1 artboard, 1200 × 800
  px"); it was the size of the canvas with its margin.
- What a refused command names instead is a thing to use, or "nothing" with the reason, and only
  commands an agent is offered: recolouring, masks and a path's points name the command that does them.
- The frames of `artboard.new`, `artboard.setProps` and an area text in `text.add` are listed without a
  `rotation`, which they refuse.
- `vector_check` and `vector_inspect` list a stored value the schema does not allow as the warning
  `vector.invalid-value`, with its object, what is stored and what is expected; the file still opens
  and saves the same bytes. A tool call with an argument the tool does not have is refused.

## 0.2.7

- An SVG's comments live in the document's comments part (`comments.json`): `kit.json` declares
  `.svg` in `collaboration.comments.home`, and the engine takes the part in once the drawing opened
  (`reconcileComments`).
- Comments keep the people they mention (`Comment.mentions`, `kdm.CommentMentions`).
- One comment permission rule by the person's role (KitCommon CM-C12): the editor sets the role
  (`setCommentRole`) and every comment command runs with it.
- The kit has no template format or template commands of its own: `.vctemplate`,
  `file.newFromTemplate`, `file.saveAsTemplate`, the `template` format of `file.save`, `file.saveAs`
  and `file.serialize`, the `templatesFolder` preference and the drawing setting `template` are
  gone (the host makes a document from another).
- A layer that is locked, dimmed and left out of print and export is a tracing layer: the stored
  member `LayerData.tracing`, the parameter `tracing` (`layer.new`, `layer.newSublayer`,
  `layer.setProps`, `file.place`, `file.place.queue`), the read member `tracing` and the command
  `layer.toggleTracing`.
- Save for Web's lossy GIF amount is `compressionLoss`, a ratio from 0 to 1.

## 0.2.6

- Changes since 0.2.5.

## 0.2.5

- Changes since 0.2.4.

## 0.2.4

- Changes since 0.2.3.

## 0.2.3

- The manifest declares KHP 202612. The document format is unchanged.

## 0.2.2

- The editor uses Kition SDK 0.2.2. Agents use the same commands and data types in the editor and in headless sessions.

## 0.2.0

- Version 0.2.0: Kition's vocabulary unification is an incompatible change, so every Kition
  package moves from 0.1.x to 0.2.0 together. Protocol and format versions stay 1.
- A `.kvector` is kition-sdk's Kition document file (`application/vnd.kition.vector+zip`): a ZIP of
  `mimetype`, `meta.json` and `content.json`, the drawing's replica content, read and written by
  `kition-container`. It holds no bytes: images, previews, placed documents' files and embedded ICC
  profiles are asset references the host keeps; a package carries their bytes under
  `assets/<sha256>`, and the files the engine writes itself are packages. Files of the earlier JSON
  layout are not read. The native save options Create PDF-Compatible File (`pdfCompatible`) and
  `compress`, and the Use Compression preference, are gone (the `.ai` options of those names stay).
- A drawing stores its values in the form every kit uses (KitModel M28, M29): lower camelCase
  member names, marks and words, `kind` on every value of several shapes (node data, paints,
  live shapes, envelopes, repeats, tilings, text layouts, area fits, blend spacing, layer colours,
  dataset values, brushes), no `null`; File Info dates are ISO 8601 UTC, a layer's Dim Images, a
  pattern's Dim Copies and a graph's column and cluster widths are stored as fractions. The JSON
  commands take and answer for these values (paints, arrowheads, text styles' attributes, brush
  options, `file.node`, `file.json`, plug-in paints) is the same. `docs/architecture.md`, "Stored
  values", lists the units.

## 0.1.0

First public version.
