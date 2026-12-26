# The vector file format

What a Kition Vector file holds. The sections outside the generated part are written by hand; see
kition-sdk's `docs/platform/kit-format-page.md` for what each holds, and
`docs/platform/data-architecture.md` for the layers they build on.

## The file and its entries

Kition Vector edits **`.kvector`**, Kition's own drawing file, media type
`application/vnd.kition.vector+zip`. It is the Kition document file of `KitModel` M25 to M27, read
and written by kition-sdk's `kition-container` (`crates/formats/format` holds this format's
parameters; `kdm-model`'s `file` module writes and reads the content). A ZIP whose entries are, in
this order:

| Entry | Compression | Content |
| --- | --- | --- |
| `mimetype` | stored, first, no extra field | `application/vnd.kition.vector+zip` |
| `meta.json` | DEFLATE | `format` (`kition.vector`), `formatVersion` (1), `kit` (`kit.vector`), `kdm` (1), `schemaVersion` (the drawing's minimum schema version), `docId` |
| `content.json` | DEFLATE | the drawing's content in the KDM content encoding: the objects below, their state and nothing else |

The document id is a UUID made from the SHA-256 of the content, so the same drawing saves to the
same bytes. The file holds no history, nothing of one person's editing (the opacity-mask and pattern
editing modes, the applied dataset, warp pins), no view of the drawing (the zoom, the open Layers
rows) and no bytes: an image, a linked image's preview, a placed document's file and an embedded ICC
profile are asset references (`{"asset": "kition-asset:<sha256>", "mime": …}`, `KitModel` M30)
whose bytes the host keeps. A **package**, the same file with the bytes of the assets its content
names under `assets/<sha256>`, is what the engine writes itself (a save to a path, Preserve Editing
in SVG, PDF, `.ai` and EPS, library graphics) and what the committed drawings are. Any other entry
with a safe name is kept byte for byte and written back after these; a `blobs/` entry is refused. An
image whose bytes a reader does not have, a package's too, stays named when it saves the drawing
again; its preview shows when that is here, else its frame crossed out on the canvas and nothing in
an export (`vector.missing-image`); a package with an asset whose bytes are not the
ones its name hashes is refused (`damaged`).

A reader refuses a file, opening nothing, with one of three codes: `not-a-vector` (no stored
`mimetype` first entry naming the drawing's media type, or a `meta.json` that names another
format), `too-new` (a newer `formatVersion`, or a minimum schema version newer than the kit's) and
`damaged` (a missing entry, an unsafe or repeated entry name, encryption, ZIP64, a limit broken, a
`meta.json` naming another kit or another document than its content, a `content.json` that holds a
`version`, which is a host's snapshot).

The kit also opens SVG and SVGZ (and `.ai` and EPS, read for their art) as drawings, and writes
them among its exports; what each keeps is under "Round trip".

## The kit's own value types

The kit stores no shared office type: its colours, paints, gradients and paths are its own, in the
forms below. Every member is lower camel case and every word lower camel case (`KitModel` M28); a
member that is not set is left out, and a value of several shapes names its shape by `kind` (a
colour by `model`).

A **node** (`Node`) is one object of the layer tree: its `name`, `hidden`, `locked`, its
`appearance` (fills, strokes and effects), its `data` (what it is and its geometry, without its
children, which are its children in the `Drawing.nodes` tree) and its `props` (everything else). A
filled path:

```json
"data": { "kind": "path", "path": { "subpaths": [{ "anchors": [{ "p": [20, 20] }, { "p": [60, 0], "in": [40, 0], "out": [80, 0], "kind": "smooth" }, { "p": [120, 80] }], "closed": true }] } }
"appearance": { "items": [{ "kind": "fill", "paint": { "kind": "solid", "color": { "rgb": "#FF8000" } } },
                          { "kind": "stroke", "paint": { "kind": "none" }, "width": 0 }] }
"props": { "opacity": 0.6, "blend": "multiply" }
```

A **colour** is the shared `kdm.Color`: `{"rgb": "#RRGGBB"}` (8 bits a channel: an RGB colour is
kept to the 1/255 its hex form holds), `{"cmyk": [c, m, y, k]}` (fractions), `{"gray": level}` (0
black to 1 white: a grey of 40% ink is `{"gray": 0.6}`) or `{"lab": [l, a, b]}` (CIE L\*a\*b\*, D50). A
**paint** is `{"kind": "none"}`, `{"kind": "solid", "color": …}`,
`{"kind": "gradient", "gradient": {"kind": "linear", "stops": […]}, "angle": 0}` or
`{"kind": "pattern", "pattern": …}`. A paint, a gradient stop or an inline graphic that names a
swatch, a pattern or a symbol by name holds `{"ref": "<object id>", "name": "<name>"}` while the
name names one of the drawing's (so it follows a rename by another person), and the plain name
otherwise:

```json
{ "kind": "solid", "color": { "cmyk": [0, 0.6, 1, 0] }, "swatch": { "ref": "swatch-0086b59e2a22", "name": "Sunset" }, "tint": 0.5 }
```

A **type object**'s characters are its `Node.text` (a threaded story's, the `Thread.text` its
frames share): the plain text and one final `\n`, every character carrying its run's character
attributes as marks (`fontFamily`, `fontSize`, `fill`, …) and every paragraph break its paragraph's
attributes, prefixed `paragraph` (`paragraphAlign`, `paragraphLeftIndent`, …); an inline graphic is one U+FFFC
with the mark `inline`. Its geometry (`textKind`, `xf`, area and path options) stays in `data`:

```json
"data": { "kind": "text", "textKind": { "kind": "point" }, "xf": { "a": 1, "b": 0, "c": 0, "d": 1, "e": 20, "f": 40 } }
"text": [{ "insert": "Hi", "attributes": { "fontFamily": "Source Sans 3", "fontStyle": "Regular", "fontSize": 12, "fill": { "kind": "solid", "color": { "gray": 0 } }, … } },
         { "insert": "\n", "attributes": { …, "paragraphAlign": "left", "paragraphSpaceAfter": 0 } }]
```

Artboards, swatches (alone and in groups), graphic styles, character and paragraph styles,
symbols, patterns, slices, export assets, images, guides and threads are objects of their own,
listed in order by the drawing. Art that is data of something else (an opacity mask, a pattern's
tile, a brush) is written whole, children inside it (`Art` under "Definitions"). Every other
setting is one entry of `Drawing.settings`: Document Setup, File Info, the raster effects settings,
the print settings changed from their defaults, the grid, saved views and selections, variables,
and the kit's data kept in `unknown` (its brushes, the perspective grid). A reference to an object
inside a value (a saved selection, a variable binding, an asset's art, a node's graphic style) is
the object id it names.

## Units

A position, a size, a stroke width, a dash, a font size, leading, an indent, a spacing, a baseline
shift, a guide's position, an inset or an offset is in **pixels** (`px`, SVG user units: 96 per inch,
so 1 pt is 4/3 px), in the drawing's space, whose y axis points down; a rectangle is a `frame`
`{x, y, width, height}`; a transform (`xf`) is an affine matrix `{a, b, c, d, e, f}` with `e` and `f`
in px; an angle is in degrees, positive from x+ toward y+ (clockwise on the page); a ratio (an
opacity, a tint, a scale, a gradient stop's `position`, `opacity` and `midpoint`, a position along a
path, a width profile's position, a pen pressure, a character's `hScale`, `vScale`, `smallCaps`,
superscript and subscript `size` and `position`, Document Setup's `smallCapsSize`, Shrink Text to
Fit's `minScale`, a stroke's `arrowScale`, a warp's `bend` and distortions, a brush's proportions, a
layer's `dimImages`, a pattern's `dimCopies`, the perspective grid's `opacity`, a graph's
`columnWidth` and `clusterWidth`, a colour component of RGB, CMYK or gray) is a fraction, 1 being
100%; a date (File Info's `created` and `modified`, a linked file's `modified`) is an ISO 8601 UTC
string. The files the kit reads and writes in points (PDF, `.ai`, EPS, EMF, WMF, DXF and print)
take 0.75 pt for each px. The kit's own other units:

| Value | Unit |
| --- | --- |
| An image object's `width` and `height`, Image Trace's `strokeWidth` | pixels of the image |
| `rasterEffectsPpi` | pixels per inch |
| Tracking and kerning | thousandths of an em |
| A Lab colour's `l`, `a`, `b` | CIE L\*a\*b\* (D50): `l` 0 to 100, `a` and `b` about −128 to 127 |
| A miter limit, a width profile's `left` and `right`, an inline graphic's `scale` | a multiple of the stroke width, of half of it, of the type size |
| An envelope's `fidelity`, Image Trace's `colorDetail`, `paths`, `corners` | 0 to 100 |

An effect's `params` are as the effect catalogue (`effect.list`) documents each effect, in the
units it gives.

## Kept members

Members the kit keeps for another program or a newer version and writes back unchanged; an editor
or an agent does not read them:

| Where | What |
| --- | --- |
| `Drawing.settings`, a key not listed under "Object types" | a setting a newer version of the kit wrote |
| `Drawing.settings.unknown`, a key not listed under `KitData` | data a file of another program carried, kept as it was read |
| a `.kvector`'s other entries | written back after `content.json`, byte for byte |

## What can be linked to

The kit declares no `view` members of its own yet: a link names the drawing. The objects its tools
name by tool id are a node (`shape:<id>`; a layer, `data.kind` `layer`, is `layer:<id>`), an artboard (`artboard:<id>`), a swatch, swatch
group, graphic style, character or paragraph style, symbol or pattern (`swatch:<key>`,
`swatchGroup:<key>`, `style:<key>`, `charStyle:<key>`, `paraStyle:<key>`, `symbol:<key>`,
`pattern:<key>`), a slice and an export asset (their `id`).

## Round trip

**SVG and SVGZ.** Read into the model: what the file draws, as paths, groups, type, paints,
gradients, patterns, clipping, masks, opacity and blending, symbols and images. Written: the
drawing as SVG elements; what SVG has no element for is written as the art it draws. With Preserve
Editing on, the file also carries the drawing as a `.kvector` package, and opening it restores the
drawing whole. `docs/parity/file-format-parity.md` lists the details.

**PDF, `.ai` and EPS.** Read for their art (and, for `.ai` and EPS, the structure of their editing
data); written as print-ready files, with the drawing as a `.kvector` package beside the page when
Preserve Editing is on. `docs/parity/file-format-parity.md` lists what each format keeps.

**`.kvector`.** Everything above, as the content the generated part describes; a drawing saved
unchanged is the same bytes.

<!-- kition-format:begin (generated by kition-sdk tools/format-page.mjs from the schema; edit the schema, not this text) -->

## Object types

Generated from the kit's `model/schema.json` (`kit.vector`, schema version 1). The root type is `Drawing`. A field left out of an object is empty (KitModel M5); a value's kinds are KitModel's field kinds, and a described value has the shape given here (KitModel M31).

### `Drawing`

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `artboards` | list | `Artboard` |  |
| `assets` | list | `Asset` |  |
| `charStyles` | list | `CharStyle` |  |
| `graphicStyles` | list | `GraphicStyle` |  |
| `guides` | list | `Guide` |  |
| `images` | list | `Image` |  |
| `nodes` | tree | `Node` |  |
| `paragraphStyles` | list | `ParaStyle` |  |
| `patterns` | list | `Pattern` |  |
| `settings` | map | entries `version`, `title`, `units`, `colorMode`, `views`, `savedSelections`, `variables`, `grid` and 15 more | Every other setting of the drawing, one entry each. |
| `slices` | list | `Slice` |  |
| `swatchGroups` | list | `SwatchGroup` |  |
| `swatches` | list | `Swatch` |  |
| `symbols` | list | `Symbol` |  |
| `threads` | list | `Thread` |  |

`Drawing.settings` entries:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `version` | integer |  | required | The drawing's format version, 1. |
| `title` | string |  | required |  |
| `units` | one of `points`, `picas`, `inches`, `millimeters`, `centimeters`, `pixels`, `feetInches`, `meters`, `yards`, `feet` |  | required | The unit the rulers and panels show. |
| `colorMode` | one of `rgb`, `cmyk` |  | required |  |
| `views` | array of [`SavedView`](#savedview) |  |  | Saved views. |
| `savedSelections` | array of object: `name`, `objects` |  |  | Saved selections. |
| `variables` | [`Variables`](#variables) |  |  |  |
| `grid` | object: `spacing`, `subdivisions` |  | required | The grid. |
| `rasterEffectsPpi` | number |  | required | The resolution of raster effects, pixels per inch. |
| `unknown` | [`KitData`](#kitdata) |  |  |  |
| `pageIsolate` | boolean |  |  |  |
| `pageKnockout` | boolean |  |  |  |
| `spotUseLab` | boolean |  |  | Off: spot colours show from their process values instead of Lab. |
| `setup` | [`DocSetup`](#docsetup) |  | required |  |
| `pasteRemembersLayers` | boolean |  |  |  |
| `metadata` | [`DocMetadata`](#docmetadata) |  | required |  |
| `rasterEffects` | [`RasterEffects`](#rastereffects) |  | required |  |
| `colorProfiles` | object: `rgb`, `cmyk` |  |  | The profiles the drawing is tagged with, by name. |
| `embeddedProfiles` | object of [`kdm.AssetRef`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#kdmassetref) |  |  | The ICC files of embedded profiles, by profile name. |
| `exportSettings` | object of  |  |  | The Export for Screens settings of the last export: the parameters of `file.exportForScreens` without `zip` and `assets`. |
| `slicesClipToArtboard` | boolean |  |  |  |
| `printSetup` | [`PrintSetup`](#printsetup) |  | required |  |
| `*` |  |  | required | A setting a newer version wrote, kept as it was. |

`Drawing.settings.savedSelections[]` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `name` | string |  | required |  |
| `objects` | array of string |  | required | Object ids. |

`Drawing.settings.grid` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `spacing` | number | pixels | required |  |
| `subdivisions` | integer |  | required |  |

`Drawing.settings.colorProfiles` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `rgb` | string |  |  |  |
| `cmyk` | string |  |  |  |

`Drawing.settings.embeddedProfiles` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `*` | [`kdm.AssetRef`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#kdmassetref) |  | required |  |

`Drawing.settings.exportSettings` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `*` |  |  | required | A parameter of `file.exportForScreens`. |

### `Artboard`

tool id `artboard:` + `id`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `frame` | json | [`Frame`](#frame) | optional |
| `id` | integer |  | optional, read-only |
| `props` | json | members `name`, `showCenterMark`, `showCrossHairs` | optional |

`Artboard.props` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `name` | string |  | required |  |
| `showCenterMark` | boolean |  | required |  |
| `showCrossHairs` | boolean |  | required |  |

### `Asset`

tool id `` + `id`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `id` | integer |  | optional, read-only |
| `props` | json | members `name`, `nodes` | optional |

`Asset.props` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `name` | string |  | required |  |
| `nodes` | array of string |  | required | The art the asset collects. |

### `CharStyle`

tool id `charStyle:` + `key`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `key` | string |  | optional, read-only |
| `name` | string |  | optional |
| `props` | json | members `attrs` | optional |

`CharStyle.props` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `attrs` | [`CharAttrs`](#charattrs) |  | required | The attributes the style sets. |

### `Comment`

tool id `comment:` + `$id`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `author` | string |  |  |
| `body` | text | plain text |  |
| `created` | string |  | optional, When it was written, ISO 8601 UTC; left out when the time is not known. |
| `mentions` | json | [`kdm.CommentMentions`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#kdmcommentmentions) | optional |
| `name` | string |  | optional |

### `CommentThread`

tool id `thread:` + `$id`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `anchor` | json | [`kdm.CommentAnchor`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#kdmcommentanchor) |  |
| `comments` | list | `Comment` |  |
| `resolved` | boolean |  | optional |

### `GraphicStyle`

tool id `style:` + `key`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `key` | string |  | optional, read-only |
| `name` | string |  | optional |
| `props` | json | members `appearance`, `opacity`, `blend`, `isolate`, `knockout`, `unitBox` | optional |

`GraphicStyle.props` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `appearance` | [`Appearance`](#appearance) |  | required |  |
| `opacity` | number | fraction | `1` |  |
| `blend` | [`kdm.BlendMode`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#kdmblendmode) |  | `"normal"` |  |
| `isolate` | boolean |  | `false` |  |
| `knockout` | one of `neutral`, `off`, `on` |  | `"neutral"` |  |
| `unitBox` | boolean |  | `false` | Scaled to the object's box. |

### `Guide`

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `artboard` | ref | `Artboard` | optional |
| `layer` | ref | `Node` | optional |
| `position` | number |  | optional |
| `vertical` | boolean |  | optional |

### `Image`

read-only (kept as read).

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `blob` | blob | [`kdm.AssetRef`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#kdmassetref) | optional |
| `key` | string |  | optional |
| `mime` | string |  | optional |
| `proxy` | blob | [`kdm.AssetRef`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#kdmassetref) | optional |

### `Node`

tool id `shape:` + `id`; `layer:` where `data.kind` is `layer`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `appearance` | json | [`Appearance`](#appearance) | optional |
| `data` | json | [`NodeData`](#nodedata) | optional |
| `hidden` | boolean |  | optional, "hidden" |
| `id` | integer |  | optional, read-only |
| `locked` | boolean |  | optional, "locked" |
| `name` | string |  | optional |
| `props` | json | [`NodeProps`](#nodeprops) | optional |
| `text` | text | rich text (marks below) |  |

`Node.text` marks:

| Mark | Grows | Value | Unit |
| --- | --- | --- | --- |
| `allCaps` | after | boolean |  |
| `baselineShift` | after | number | pixels |
| `charAlign` | after | one of `romanBaseline`, `emBoxTop`, `emBoxCenter`, `emBoxBottom`, `icfTop`, `icfBottom` |  |
| `features` | after | array of string |  |
| `fill` | after | [`Paint`](#paint) |  |
| `fontFamily` | after | string |  |
| `fontSize` | after | number | pixels |
| `fontStyle` | after | string |  |
| `fontVersion` | after | string |  |
| `hScale` | after | number | fraction |
| `inline` | none | [`InlineArt`](#inlineart) |  |
| `kerning` | after | [`EmThousandths`](#emthousandths) |  |
| `leading` | after | number | pixels |
| `overprintFill` | after | boolean |  |
| `overprintStroke` | after | boolean |  |
| `paragraphAlign` | none | one of `auto`, `left`, `center`, `right`, `justify` |  |
| `paragraphAlignLast` | none | one of `left`, `center`, `right`, `justify` |  |
| `paragraphBurasagari` | none | one of `none`, `standard`, `forced` |  |
| `paragraphComposer` | none | one of `singleLine`, `everyLine` |  |
| `paragraphDirection` | none | one of `leftToRight`, `rightToLeft` |  |
| `paragraphFirstLineIndent` | none | number | pixels |
| `paragraphHyphenate` | none | boolean |  |
| `paragraphKinsoku` | none | one of `none`, `hard`, `soft` |  |
| `paragraphLeadingModel` | none | one of `romanBaseline`, `emBoxTop` |  |
| `paragraphLeftIndent` | none | number | pixels |
| `paragraphMojikumi` | none | one of `none`, `lineEndHalf` |  |
| `paragraphRightIndent` | none | number | pixels |
| `paragraphSpaceAfter` | none | number | pixels |
| `paragraphSpaceBefore` | none | number | pixels |
| `paragraphStyleName` | none | string |  |
| `paragraphTabs` | none | array of [`TabStop`](#tabstop) |  |
| `position` | after | [`CharPosition`](#charposition) |  |
| `rotation` | after | number | degrees |
| `smallCaps` | after | number | fraction |
| `strikethrough` | after | boolean |  |
| `stroke` | after | [`Paint`](#paint) |  |
| `strokeCap` | after | one of `flat`, `round`, `square` |  |
| `strokeDash` | after | [`Dash`](#dash) |  |
| `strokeJoin` | after | one of `miter`, `round`, `bevel` |  |
| `strokeMiterLimit` | after | [`Multiple`](#multiple) |  |
| `strokeWidth` | after | number | pixels |
| `styleName` | after | string |  |
| `tracking` | after | [`EmThousandths`](#emthousandths) |  |
| `underline` | after | boolean |  |
| `vScale` | after | number | fraction |

### `ParaStyle`

tool id `paraStyle:` + `key`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `key` | string |  | optional, read-only |
| `name` | string |  | optional |
| `props` | json | members `attrs` | optional |

`ParaStyle.props` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `attrs` | [`ParaAttrs`](#paraattrs) |  | required | The attributes the style sets. |

### `Pattern`

tool id `pattern:` + `key`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `key` | string |  | optional, read-only |
| `name` | string |  | optional |
| `props` | json | members `tile`, `tileType`, `art`, `overlap`, `sizeTileToArt`, `hSpacing`, `vSpacing`, `copies` and 3 more | optional |

`Pattern.props` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `tile` | [`Frame`](#frame) |  | required | The tile, in the art's space. |
| `tileType` | [`TileType`](#tiletype) |  | required |  |
| `art` | array of [`Art`](#art) |  | required |  |
| `overlap` | object: `rightInFront`, `bottomInFront` |  | required |  |
| `sizeTileToArt` | boolean |  | required |  |
| `hSpacing` | number | pixels | required |  |
| `vSpacing` | number | pixels | required |  |
| `copies` | integer |  | required | Pattern editing's copies per side. |
| `dimCopies` | number | fraction | required | The opacity of pattern editing's copies. |
| `showTileEdge` | boolean |  | required |  |
| `showSwatchBounds` | boolean |  | `false` |  |

`Pattern.props.overlap` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `rightInFront` | boolean |  | required |  |
| `bottomInFront` | boolean |  | required |  |

### `Slice`

tool id `` + `id`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `id` | integer |  | optional, read-only |
| `props` | json | members `frame`, `options` | optional |

`Slice.props` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `frame` | [`Frame`](#frame) |  | required |  |
| `options` | [`SliceOptions`](#sliceoptions) |  |  |  |

### `Swatch`

tool id `swatch:` + `key`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `key` | string |  | optional, read-only |
| `name` | string |  | optional |
| `props` | json | members `paint`, `global`, `spot` | optional |
| `role` | enum | one of `builtIn` | optional, read-only |

`Swatch.props` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `paint` | [`Paint`](#paint) |  | required |  |
| `global` | boolean |  | required | Edits to the swatch update every object that uses it. |
| `spot` | boolean |  | required | A spot colour. |

### `SwatchGroup`

tool id `swatchGroup:` + `key`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `key` | string |  | optional, read-only |
| `name` | string |  | optional |
| `swatches` | list | `Swatch` |  |

### `Symbol`

tool id `symbol:` + `key`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `key` | string |  | optional, read-only |
| `name` | string |  | optional |
| `nodes` | tree | `Node` |  |

### `Thread`

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `frames` | list | `Node` |  |
| `text` | text | rich text (marks below) |  |

`Thread.text` marks:

| Mark | Grows | Value | Unit |
| --- | --- | --- | --- |
| `allCaps` | after | boolean |  |
| `baselineShift` | after | number | pixels |
| `charAlign` | after | one of `romanBaseline`, `emBoxTop`, `emBoxCenter`, `emBoxBottom`, `icfTop`, `icfBottom` |  |
| `features` | after | array of string |  |
| `fill` | after | [`Paint`](#paint) |  |
| `fontFamily` | after | string |  |
| `fontSize` | after | number | pixels |
| `fontStyle` | after | string |  |
| `fontVersion` | after | string |  |
| `hScale` | after | number | fraction |
| `inline` | none | [`InlineArt`](#inlineart) |  |
| `kerning` | after | [`EmThousandths`](#emthousandths) |  |
| `leading` | after | number | pixels |
| `overprintFill` | after | boolean |  |
| `overprintStroke` | after | boolean |  |
| `paragraphAlign` | none | one of `auto`, `left`, `center`, `right`, `justify` |  |
| `paragraphAlignLast` | none | one of `left`, `center`, `right`, `justify` |  |
| `paragraphBurasagari` | none | one of `none`, `standard`, `forced` |  |
| `paragraphComposer` | none | one of `singleLine`, `everyLine` |  |
| `paragraphDirection` | none | one of `leftToRight`, `rightToLeft` |  |
| `paragraphFirstLineIndent` | none | number | pixels |
| `paragraphHyphenate` | none | boolean |  |
| `paragraphKinsoku` | none | one of `none`, `hard`, `soft` |  |
| `paragraphLeadingModel` | none | one of `romanBaseline`, `emBoxTop` |  |
| `paragraphLeftIndent` | none | number | pixels |
| `paragraphMojikumi` | none | one of `none`, `lineEndHalf` |  |
| `paragraphRightIndent` | none | number | pixels |
| `paragraphSpaceAfter` | none | number | pixels |
| `paragraphSpaceBefore` | none | number | pixels |
| `paragraphStyleName` | none | string |  |
| `paragraphTabs` | none | array of [`TabStop`](#tabstop) |  |
| `position` | after | [`CharPosition`](#charposition) |  |
| `rotation` | after | number | degrees |
| `smallCaps` | after | number | fraction |
| `strikethrough` | after | boolean |  |
| `stroke` | after | [`Paint`](#paint) |  |
| `strokeCap` | after | one of `flat`, `round`, `square` |  |
| `strokeDash` | after | [`Dash`](#dash) |  |
| `strokeJoin` | after | one of `miter`, `round`, `bevel` |  |
| `strokeMiterLimit` | after | [`Multiple`](#multiple) |  |
| `strokeWidth` | after | number | pixels |
| `styleName` | after | string |  |
| `tracking` | after | [`EmThousandths`](#emthousandths) |  |
| `underline` | after | boolean |  |
| `vScale` | after | number | fraction |

## Definitions

The value shapes the schema defines once and names by `type` (KitModel M31):

### `Affine`

An affine transform `{a, b, c, d, e, f}` mapping (x, y) to (a·x + c·y + e, b·x + d·y + f).

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `a` | number |  | required |  |
| `b` | number |  | required |  |
| `c` | number |  | required |  |
| `d` | number |  | required |  |
| `e` | number | pixels | required | The horizontal move. |
| `f` | number | pixels | required | The vertical move. |

### `Anchor`

An anchor point with its handles.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `p` | [`XY`](#xy) |  | required | The anchor point. |
| `in` | [`XY`](#xy) |  |  | The handle on the side of the previous anchor; left out: on the anchor point. |
| `out` | [`XY`](#xy) |  |  | The handle on the side of the next anchor; left out: on the anchor point. |
| `kind` | one of `corner`, `smooth` |  | `"corner"` | Smooth: the handles stay in line. |

### `Appearance`

Fills, strokes and effects.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `items` | array of [`AppearanceItem`](#appearanceitem) |  | required | Fills and strokes, bottom first. |
| `effects` | array of [`Effect`](#effect) |  |  | Effects on the whole object, in order. |
| `contentsIndex` | integer |  |  | Groups, layers and type: how many items paint below the contents; left out: every item paints above them. |

### `AppearanceItem`

Value: object tagged by `kind`: `fill`, `stroke`.

Told apart by `kind`:

- `fill`: [`FillLayer`](#filllayer)
- `stroke`: [`StrokeLayer`](#strokelayer)

### `AreaFit`

Value: object tagged by `kind`: `none`, `autoHeight`, `shrinkText`.

Told apart by `kind`:

- `none`: no further members
- `autoHeight`: no further members
- `shrinkText`: `minScale`: number

### `AreaOptions`

Area Type Options.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `rows` | integer |  | required |  |
| `columns` | integer |  | required |  |
| `gutter` | number | pixels | required |  |
| `inset` | number | pixels | required |  |
| `firstBaseline` | one of `ascent`, `capHeight`, `xHeight`, `leading`, `fixed` |  | required |  |
| `firstBaselineMin` | number | pixels | required |  |
| `verticalAlign` | one of `top`, `center`, `bottom`, `justify` |  | required |  |
| `fit` | [`AreaFit`](#areafit) |  | `{"kind":"none"}` |  |

### `Art`

An object written whole, its children inside its `kind`: the art of an opacity mask, a pattern or a brush.

Also has every member of [`NodeProps`](#nodeprops).

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `id` | integer |  | required |  |
| `name` | string |  |  |  |
| `hidden` | boolean |  | `false` |  |
| `locked` | boolean |  | `false` |  |
| `appearance` | [`Appearance`](#appearance) |  |  |  |
| `kind` | [`NodeData`](#nodedata) |  | required | What the object is, its geometry and its children. |

### `ArtScale`

Value: object tagged by `kind`: `proportional`, `stretch`, `betweenGuides`.

Told apart by `kind`:

- `proportional`: no further members
- `stretch`: no further members
- `betweenGuides`: `start`: number; `end`: number

### `BlendData`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `children` | array of [`Art`](#art) |  |  | The key objects. Left out of a Node's `data`: there they are the node's children in the tree. |
| `spec` | [`BlendSpec`](#blendspec) |  | required |  |

### `BlendSpacing`

Value: object tagged by `kind`: `smoothColor`, `steps`, `distance`.

Told apart by `kind`:

- `smoothColor`: no further members
- `steps`: `steps`: integer
- `distance`: `distance`: number

### `BlendSpec`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `spacing` | [`BlendSpacing`](#blendspacing) |  | required |  |
| `orientation` | one of `alignToPage`, `alignToPath` |  | required |  |
| `spine` | [`PathData`](#pathdata) |  |  |  |
| `keyAnchors` | array of integer |  |  | The spine anchor each key object sits on. |
| `starts` | array of object: `key`, `anchor` |  |  | The anchor each key object's blend starts from, for the keys that have one. |

`BlendSpec.starts[]` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `key` | integer |  | required |  |
| `anchor` | integer |  | required |  |

### `Brush`

A brush definition.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `name` | string |  | required |  |

Told apart by `kind`:

- `calligraphic`: `angle`: number; `roundness`: number; `size`: number; `variation`: object: `angle`, `roundness`, `size`; `modes`: object: `angle`, `roundness`, `size` (optional)
- `scatter`: `art`: [`Art`](#art); `size`: object: `min`, `max`; `spacing`: object: `min`, `max`; `scatter`: object: `min`, `max`; `rotation`: object: `min`, `max`; `rotationRelativeToPath`: boolean; `colorization`: [`Colorization`](#colorization); `modes`: object: `size`, `spacing`, `scatter`, `rotation` (optional)
- `art`: `art`: [`Art`](#art); `direction`: one of `leftToRight`, `rightToLeft`, `topToBottom`, `bottomToTop`; `scale`: [`ArtScale`](#artscale); `width`: number; `flipAlong`: boolean; `flipAcross`: boolean; `colorization`: [`Colorization`](#colorization)
- `pattern`: `side`: [`Art`](#art); `outerCorner`: [`Art`](#art) (optional); `innerCorner`: [`Art`](#art) (optional); `start`: [`Art`](#art) (optional); `end`: [`Art`](#art) (optional); `scale`: number; `spacing`: number; `fit`: one of `stretch`, `addSpace`, `approximate`; `flipAlong`: boolean; `flipAcross`: boolean; `colorization`: [`Colorization`](#colorization)
- `bristle`: `shape`: one of `roundPoint`, `flatPoint`, `roundBlunt`, `flatBlunt`, `roundCurve`, `flatCurve`, `roundAngle`, `flatAngle`, `roundFan`, `flatFan`; `size`: number; `length`: number; `density`: number; `thickness`: number; `opacity`: number; `stiffness`: number

`Brush.variation` members (variant `calligraphic`):

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `angle` | number | degrees | required |  |
| `roundness` | number | fraction | required |  |
| `size` | number | pixels | required |  |

`Brush.modes` members (variant `calligraphic`):

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `angle` | [`Variation`](#variation) |  | required |  |
| `roundness` | [`Variation`](#variation) |  | required |  |
| `size` | [`Variation`](#variation) |  | required |  |

`Brush.size` members (variant `scatter`):

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `min` | number | fraction | required |  |
| `max` | number | fraction | required |  |

`Brush.spacing` members (variant `scatter`):

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `min` | number | fraction | required |  |
| `max` | number | fraction | required |  |

`Brush.scatter` members (variant `scatter`):

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `min` | number | fraction | required |  |
| `max` | number | fraction | required |  |

`Brush.rotation` members (variant `scatter`):

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `min` | number | degrees | required |  |
| `max` | number | degrees | required |  |

`Brush.modes` members (variant `scatter`):

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `size` | [`Variation`](#variation) |  | required |  |
| `spacing` | [`Variation`](#variation) |  | required |  |
| `scatter` | [`Variation`](#variation) |  | required |  |
| `rotation` | [`Variation`](#variation) |  | required |  |

### `CellBackground`

What a No Image or HTML Text cell shows behind its text.

Value: object tagged by `kind`: `none`, `matte`, `color`.

Told apart by `kind`:

- `none`: no further members
- `matte`: no further members
- `color`: `color`: [`kdm.Color`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#kdmcolor)

### `CharAttrs`

Character attributes. A run's style holds every attribute without a default; a character style holds the attributes it sets.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `fontFamily` | string |  |  |  |
| `fontStyle` | string |  | `"Regular"` |  |
| `fontVersion` | string |  |  | The installed version of the font, when several are installed and the text was set in one the family and style alone would not pick. |
| `fontSize` | number | pixels |  | The type size. |
| `leading` | number | pixels |  | Left out: Auto (120% of the size). |
| `tracking` | [`EmThousandths`](#emthousandths) |  | `0` |  |
| `kerning` | [`EmThousandths`](#emthousandths) |  |  | Manual kerning; left out: from the font's metrics. |
| `baselineShift` | number | pixels | `0` |  |
| `hScale` | number | fraction | `1` | Horizontal scale. |
| `vScale` | number | fraction | `1` | Vertical scale. |
| `rotation` | number | degrees | `0` | Clockwise: from x+ toward y+ on the y-down page. |
| `fill` | [`Paint`](#paint) |  |  |  |
| `stroke` | [`Paint`](#paint) |  | `{"kind":"none"}` |  |
| `strokeWidth` | number | pixels | `0` |  |
| `underline` | boolean |  | `false` |  |
| `strikethrough` | boolean |  | `false` |  |
| `allCaps` | boolean |  | `false` |  |
| `features` | array of string |  |  | OpenType features that differ from the defaults: `dlig` on, `-liga` off. |
| `styleName` | string |  |  | The character style these attributes come from. |
| `overprintFill` | boolean |  | `false` |  |
| `overprintStroke` | boolean |  | `false` |  |
| `strokeCap` | one of `flat`, `round`, `square` |  | `"flat"` |  |
| `strokeJoin` | one of `miter`, `round`, `bevel` |  | `"miter"` |  |
| `strokeMiterLimit` | [`Multiple`](#multiple) |  | `10` | A multiple of the stroke width. |
| `strokeDash` | [`Dash`](#dash) |  |  |  |
| `position` | [`CharPosition`](#charposition) |  | `{"kind":"normal"}` |  |
| `smallCaps` | number | fraction |  | Small caps at this fraction of the size; left out: off. |
| `charAlign` | one of `romanBaseline`, `emBoxTop`, `emBoxCenter`, `emBoxBottom`, `icfTop`, `icfBottom` |  | `"romanBaseline"` |  |

### `CharPosition`

Superscript or subscript.

Value: object tagged by `kind`: `normal`, `superscript`, `subscript`.

Told apart by `kind`:

- `normal`: no further members
- `superscript`: [`ScriptMetrics`](#scriptmetrics)
- `subscript`: [`ScriptMetrics`](#scriptmetrics)

### `Colorization`

Value: object tagged by `kind`: `none`, `tints`, `tintsAndShades`, `hueShift`.

Told apart by `kind`:

- `none`: no further members
- `tints`: no further members
- `tintsAndShades`: no further members
- `hueShift`: `key`: [`kdm.Color`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#kdmcolor)

### `CompoundData`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `children` | array of [`Art`](#art) |  |  | The member paths. Left out of a Node's `data`: there they are the node's children in the tree. |
| `rule` | one of `nonZero`, `evenOdd` |  | required |  |

### `CornerKind`

A live corner's shape.

Value: one of `round`, `invertedRound`, `chamfer`.

### `Dash`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `pattern` | array of number |  | required | Dash, gap, dash, gap... |
| `offset` | number | pixels | required |  |
| `alignCorners` | boolean |  | required | Dashes are adjusted to fit corners and path ends. |

### `DataValue`

Value: object tagged by `kind`: `text`, `visibility`.

Told apart by `kind`:

- `text`: `text`: string
- `visibility`: `hidden`: boolean

### `DocMetadata`

File Info.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `author` | string |  | required |  |
| `authorTitle` | string |  | required |  |
| `description` | string |  | required |  |
| `keywords` | array of string |  | required |  |
| `rating` | integer |  | required | 0 to 5. |
| `copyrightStatus` | one of `unknown`, `copyrighted`, `publicDomain` |  | required |  |
| `copyrightNotice` | string |  | required |  |
| `copyrightUrl` | string |  | required |  |
| `created` | string |  |  | An ISO 8601 UTC date. |
| `modified` | string |  |  | An ISO 8601 UTC date. |

### `DocSetup`

Document Setup.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `bleed` | object: `top`, `bottom`, `left`, `right` |  | required |  |
| `outlineImages` | boolean |  | required |  |
| `highlightSubstitutedFonts` | boolean |  | required |  |
| `highlightSubstitutedGlyphs` | boolean |  | required |  |
| `gridSize` | one of `small`, `medium`, `large` |  | required |  |
| `gridColors` | [`GridColors`](#gridcolors) |  | required |  |
| `simulatePaper` | boolean |  | required |  |
| `flattenerPreset` | string |  |  |  |
| `discardWhiteOverprint` | boolean |  | required |  |
| `language` | string |  | required |  |
| `quotes` | object: `double`, `single` |  | required |  |
| `typographersQuotes` | boolean |  | required |  |
| `superscript` | [`ScriptMetrics`](#scriptmetrics) |  | required |  |
| `subscript` | [`ScriptMetrics`](#scriptmetrics) |  | required |  |
| `smallCapsSize` | number | fraction | required | Of the type size. |
| `exportText` | one of `editable`, `appearance` |  | required |  |
| `background` | one of `transparent`, `white` |  | required |  |

`DocSetup.bleed` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `top` | number | pixels | required |  |
| `bottom` | number | pixels | required |  |
| `left` | number | pixels | required |  |
| `right` | number | pixels | required |  |

`DocSetup.quotes` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `double` | [`QuotePair`](#quotepair) |  | required |  |
| `single` | [`QuotePair`](#quotepair) |  | required |  |

### `Effect`

A live effect.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `id` | string |  | required | The effect: `distort.roughen`, `stylize.dropShadow`, `plugin.<id>`, ... (the effect catalogue, `effect.list`). |
| `params` | object of  |  |  | The effect's parameters by name; a parameter left out takes the effect's default. |
| `hidden` | boolean |  | `false` |  |

`Effect.params` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `*` |  |  | required | A parameter, as the effect catalogue documents it. |

### `EmThousandths`

Thousandths of an em (of the type size).

Value: number.

### `EnvelopeData`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `content` | array of [`Art`](#art) |  |  | The distorted art. Left out of a Node's `data`: there they are the node's children in the tree. |
| `envelopeKind` | [`EnvelopeKind`](#envelopekind) |  | required |  |
| `fidelity` | number |  | required | 0 to 100. |
| `editing` | boolean |  | required | The contents are being edited. |
| `options` | [`EnvelopeOptions`](#envelopeoptions) |  |  |  |
| `frame` | [`Affine`](#affine) |  |  |  |

### `EnvelopeKind`

Value: object tagged by `kind`: `warp`, `mesh`, `topObject`.

Told apart by `kind`:

- `warp`: `style`: string; `bend`: number; `horizontalDistortion`: number; `verticalDistortion`: number; `orientation`: one of `horizontal`, `vertical`
- `mesh`: `rows`: integer; `columns`: integer; `points`: array of [`Point`](#point); `handles`: array of [`MeshHandles`](#meshhandles) (optional)
- `topObject`: `path`: [`PathData`](#pathdata)

### `EnvelopeOptions`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `antiAlias` | boolean |  | required |  |
| `preserveShape` | one of `clippingMask`, `transparency` |  | required |  |
| `distortAppearance` | boolean |  | required |  |
| `distortLinearGradients` | boolean |  | required |  |
| `distortPatternFills` | boolean |  | required |  |

### `FillLayer`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `paint` | [`Paint`](#paint) |  | required |  |
| `opacity` | number | fraction | `1` |  |
| `blend` | [`kdm.BlendMode`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#kdmblendmode) |  | `"normal"` |  |
| `hidden` | boolean |  | `false` |  |
| `effects` | array of [`Effect`](#effect) |  |  |  |
| `overprint` | boolean |  | `false` |  |

### `Frame`

A rectangle by its top-left corner and size, in the drawing's space (y down).

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `x` | number | pixels | required | Left. |
| `y` | number | pixels | required | Top. |
| `width` | number | pixels | required |  |
| `height` | number | pixels | required |  |

### `Freeform`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `points` | array of [`FreeformPoint`](#freeformpoint) |  | required |  |
| `lines` | array of array of integer |  |  | Each line a smooth curve through the points at these indexes. |
| `mode` | one of `points`, `lines` |  | `"points"` |  |

### `FreeformPoint`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `at` | [`Point`](#point) |  | required |  |
| `color` | [`kdm.Color`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#kdmcolor) |  | required |  |
| `opacity` | number | fraction | required |  |
| `spread` | number | fraction | required | The radius of the disc of pure colour around the point. |

### `GradientGeom`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `start` | [`Point`](#point) |  | required |  |
| `end` | [`Point`](#point) |  | required |  |
| `aspect` | number |  | required | A radial gradient's height over its width (1: a circle). |
| `focal` | [`Point`](#point) |  |  | A radial gradient's focal point; left out: `start`. |

### `GradientStop`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `position` | number | fraction | required | Where along the gradient. |
| `color` | [`kdm.Color`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#kdmcolor) |  | required |  |
| `opacity` | number | fraction | required |  |
| `midpoint` | number | fraction | required | The midpoint to the next stop (0.13 to 0.87). |
| `swatch` | [`NameRef`](#nameref) |  |  | The swatch the stop's colour is linked to. |
| `tint` | number | fraction | `1` | The tint of the linked swatch. |

### `GraphKind`

Value: one of `column`, `stackedColumn`, `bar`, `stackedBar`, `line`, `area`, `scatter`, `pie`, `radar`.

### `GraphSpec`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `seriesPaints` | array of object: `fill`, `stroke`, `strokeWidth` |  | required | By series. |
| `kind` | [`GraphKind`](#graphkind) |  | required |  |
| `seriesKinds` | array of object: `series`, `kind` |  |  | The series drawn as another kind. |
| `frame` | [`Frame`](#frame) |  | required | The plot rectangle. |
| `series` | array of string |  | required |  |
| `categories` | array of string |  | required |  |
| `rows` | array of array of number |  | required | The data, by category. |
| `blanks` | array of object: `category`, `series` |  |  | Blank cells. |
| `columnWidth` | number | fraction | required |  |
| `clusterWidth` | number | fraction | required |  |
| `legend` | boolean |  | required |  |
| `ticks` | integer |  | required |  |
| `axisMin` | number |  |  |  |
| `axisMax` | number |  |  |  |
| `valueAxis` | one of `left`, `right`, `both` |  | `"left"` |  |
| `separateScales` | boolean |  | `false` |  |
| `rightSeries` | array of integer |  |  |  |
| `rightTicks` | integer |  | `0` |  |
| `rightAxisMin` | number |  |  |  |
| `rightAxisMax` | number |  |  |  |
| `tickLength` | [`TickLength`](#ticklength) |  | `"short"` |  |
| `tickMarks` | integer |  |  |  |
| `rightTickLength` | [`TickLength`](#ticklength) |  | `"short"` |  |
| `rightTickMarks` | integer |  |  |  |
| `categoryTickLength` | [`TickLength`](#ticklength) |  | `"none"` |  |
| `categoryTickMarks` | integer |  |  |  |
| `ticksBetweenLabels` | boolean |  | `false` |  |
| `prefix` | string |  |  |  |
| `suffix` | string |  |  |  |
| `rightPrefix` | string |  |  |  |
| `rightSuffix` | string |  |  |  |
| `markPoints` | boolean |  | required |  |
| `connectPoints` | boolean |  | required |  |
| `edgeToEdge` | boolean |  | required |  |
| `placed` | [`Frame`](#frame) |  |  | The art's bounds when it was last generated. |

`GraphSpec.seriesPaints[]` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `fill` | [`Paint`](#paint) |  |  |  |
| `stroke` | [`Paint`](#paint) |  |  |  |
| `strokeWidth` | number | pixels |  |  |

`GraphSpec.seriesKinds[]` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `series` | integer |  | required |  |
| `kind` | [`GraphKind`](#graphkind) |  | required |  |

`GraphSpec.blanks[]` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `category` | integer |  | required |  |
| `series` | integer |  | required |  |

### `GridColors`

The transparency grid's colours: a preset by its word, or two colours of the document's own that its squares alternate.

Value: one of `light`, `medium`, `dark`, `red`, `orange`, `green`, `blue`, `purple`, or object: `paper`, `checker`.

### `GroupData`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `children` | array of [`Art`](#art) |  |  | The members, bottom first. Left out of a Node's `data`: there they are the node's children in the tree. |
| `clip` | boolean |  | required | A clip group. |

### `ImageData`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `key` | string |  | required | The `key` of the Image object with the bytes. |
| `width` | number | pixels | required | The image's width. |
| `height` | number | pixels | required | The image's height. |
| `xf` | [`Affine`](#affine) |  | required | The image's pixels to the drawing (a pixel is a point at 100%). |
| `link` | [`LinkInfo`](#linkinfo) |  |  | A linked image's file. |
| `placement` | [`PlacementOptions`](#placementoptions) |  |  |  |

### `InlineArt`

An inline graphic: a symbol set in the text as one character.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `symbol` | [`NameRef`](#nameref) |  | required | The symbol drawn in the text. |
| `scale` | [`Multiple`](#multiple) |  | required | The art's height, a multiple of the type size. |
| `baselineShift` | number | pixels | required | Positive is up. |

### `KitData`

The kit's data kept beside the drawing, and foreign data kept as read.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `brushes` | array of [`Brush`](#brush) |  |  | The drawing's brushes. |
| `currentBrush` | string |  |  | The brush new strokes take. |
| `currentSymbol` | string |  |  | The symbol the Symbol Sprayer places. |
| `symbolSizes` | object of object: `width`, `height` |  |  | By symbol name. |
| `perspectiveGrid` | [`PerspectiveGrid`](#perspectivegrid) |  |  |  |
| `*` |  |  | required | Data a file of another program carried, kept as it was read. |

`KitData.symbolSizes` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `*` | object: `width`, `height` |  | required |  |

### `LayerData`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `color` | [`kdm.Color`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#kdmcolor) |  | required | The layer's highlight colour. |
| `tracing` | boolean |  | required | A tracing layer: locked, dimmed, left out of print and export. |
| `printable` | boolean |  | required |  |
| `children` | array of [`Art`](#art) |  |  | The layer's contents, bottom first. Left out of a Node's `data`: there they are the node's children in the tree. |
| `clip` | boolean |  | `false` | The first object clips the rest. |
| `preview` | boolean |  | `true` | Off: the layer shows as outlines. |
| `dimImages` | number | fraction |  | Images on the layer are shown at this opacity. |

### `LinkInfo`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `path` | string |  | required | The file's absolute path. |
| `relative` | string |  |  | The path relative to the drawing's folder. |
| `modified` | string |  |  | The file's modification time when last read, an ISO 8601 UTC date (to the millisecond). |
| `size` | integer |  |  | The file's size in bytes when last read. |
| `hash` | string |  |  | The hash of the file's bytes when last read. |
| `page` | integer |  |  | The page shown (1-based). |

### `LiveShape`

A live shape.

Value: object tagged by `kind`: `rectangle`, `ellipse`, `polygon`, `line`, `path`.

Told apart by `kind`:

- `rectangle`: `width`: number; `height`: number; `radii`: object: `topLeft`, `topRight`, `bottomRight`, `bottomLeft`; `kinds`: object: `topLeft`, `topRight`, `bottomRight`, `bottomLeft` (optional); `xf`: [`Affine`](#affine)
- `ellipse`: `width`: number; `height`: number; `pie`: object: `start`, `end` (optional); `xf`: [`Affine`](#affine)
- `polygon`: `radius`: number; `sides`: integer; `xf`: [`Affine`](#affine); `radii`: array of number (optional); `kinds`: array of [`CornerKind`](#cornerkind) (optional)
- `line`: `a`: [`Point`](#point); `b`: [`Point`](#point)
- `path`: `base`: [`PathData`](#pathdata); `radii`: array of number (optional); `kinds`: array of [`CornerKind`](#cornerkind) (optional)

`LiveShape.radii` members (variant `rectangle`):

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `topLeft` | number | pixels | required |  |
| `topRight` | number | pixels | required |  |
| `bottomRight` | number | pixels | required |  |
| `bottomLeft` | number | pixels | required |  |

`LiveShape.kinds` members (variant `rectangle`):

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `topLeft` | [`CornerKind`](#cornerkind) |  | required |  |
| `topRight` | [`CornerKind`](#cornerkind) |  | required |  |
| `bottomRight` | [`CornerKind`](#cornerkind) |  | required |  |
| `bottomLeft` | [`CornerKind`](#cornerkind) |  | required |  |

`LiveShape.pie` members (variant `ellipse`):

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `start` | number | degrees | required |  |
| `end` | number | degrees | required |  |

### `MeshData`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `rows` | integer |  | required |  |
| `columns` | integer |  | required |  |
| `points` | array of [`MeshPoint`](#meshpoint) |  | required | (rows + 1) × (columns + 1) points, row by row. |

### `MeshHandles`

A mesh point's four handles, as offsets from the point.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `right` | [`Vec2`](#vec2) |  | required | Towards the next column. |
| `left` | [`Vec2`](#vec2) |  | required | Towards the previous column. |
| `down` | [`Vec2`](#vec2) |  | required | Towards the next row. |
| `up` | [`Vec2`](#vec2) |  | required | Towards the previous row. |

### `MeshPoint`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `p` | [`Point`](#point) |  | required |  |
| `color` | [`kdm.Color`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#kdmcolor) |  | required |  |
| `opacity` | number | fraction | required |  |
| `handles` | [`MeshHandles`](#meshhandles) |  | required | Tangent handles as offsets from `p`. |

### `Multiple`

A multiple of another length, named where it is used.

Value: number.

### `NameRef`

A reference by name to a swatch, a symbol or a pattern: `{ref, name}` while the name names one of the drawing's (it follows a rename), else the name as written.

Value: string, or object: `ref`, `name`.

### `NodeData`

What an object is and its geometry.

Value: object tagged by `kind`: `layer`, `group`, `path`, `compound`, `text`, `image`, `symbolInstance`, `blend`, `envelope`, `mesh`, `repeat`, `placedDocument`.

Told apart by `kind`:

- `layer`: [`LayerData`](#layerdata)
- `group`: [`GroupData`](#groupdata)
- `path`: [`PathNodeData`](#pathnodedata)
- `compound`: [`CompoundData`](#compounddata)
- `text`: [`TextData`](#textdata)
- `image`: [`ImageData`](#imagedata)
- `symbolInstance`: [`SymbolInstanceData`](#symbolinstancedata)
- `blend`: [`BlendData`](#blenddata)
- `envelope`: [`EnvelopeData`](#envelopedata)
- `mesh`: [`MeshData`](#meshdata)
- `repeat`: [`RepeatData`](#repeatdata)
- `placedDocument`: [`PlacedDocumentData`](#placeddocumentdata)

### `NodeProps`

Everything of an object besides its name, visibility, lock, appearance and data.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `opacity` | number | fraction | `1` |  |
| `blend` | [`kdm.BlendMode`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#kdmblendmode) |  | `"normal"` |  |
| `isolate` | boolean |  | `false` | Isolate Blending. |
| `knockout` | one of `neutral`, `off`, `on` |  | `"neutral"` | Knockout Group. |
| `knockoutShape` | boolean |  | `false` |  |
| `mask` | [`OpacityMask`](#opacitymask) |  |  |  |
| `trace` | [`Trace`](#trace) |  |  |  |
| `wrap` | [`TextWrap`](#textwrap) |  |  | Area type below flows around the object. |
| `graph` | [`GraphSpec`](#graphspec) |  |  | A graph object's data and options. |
| `seriesIndex` | integer |  |  | A graph's series this art draws. |
| `regionPaint` | boolean |  | `false` |  |
| `shaper` | [`ShaperSpec`](#shaperspec) |  |  |  |
| `graphicStyle` | [`ObjectRef`](#objectref) |  |  | The graphic style the object is linked to. |
| `attrs` | [`ObjectAttributes`](#objectattributes) |  |  |  |
| `slice` | [`SliceOptions`](#sliceoptions) |  |  | An object slice. |
| `bboxAngle` | number | degrees | `0` | The angle of the object's bounding box. Clockwise: from x+ toward y+ on the y-down page. |
| `perspective` | [`PerspectiveAttachment`](#perspectiveattachment) |  |  |  |

### `ObjectAttributes`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `showCenter` | boolean |  |  |  |
| `imageMap` | one of `none`, `rectangle`, `polygon` |  | `"none"` |  |
| `url` | string |  |  |  |
| `note` | string |  |  |  |
| `data` | array of object: `name`, `value` |  |  |  |

`ObjectAttributes.data[]` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `name` | string |  | required |  |
| `value` | string |  | required |  |

### `ObjectRef`

An object of the drawing by its object id; a link a damaged file holds to a graphic style the drawing lacks keeps that style's own number.

Value: string, or integer.

### `OpacityMask`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `art` | [`Art`](#art) |  | required |  |
| `clip` | boolean |  | required |  |
| `invert` | boolean |  | required |  |
| `disabled` | boolean |  | required |  |
| `linked` | boolean |  | required |  |

### `Paint`

A fill or stroke paint.

Value: object tagged by `kind`: `none`, `solid`, `gradient`, `pattern`.

Told apart by `kind`:

- `none`: no further members
- `solid`: `color`: [`kdm.Color`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#kdmcolor); `swatch`: [`NameRef`](#nameref) (optional); `tint`: number (optional)
- `gradient`: `gradient`: [`PaintGradient`](#paintgradient); `geometry`: [`GradientGeom`](#gradientgeom) (optional); `angle`: number; `swatch`: [`NameRef`](#nameref) (optional); `freeform`: [`Freeform`](#freeform) (optional)
- `pattern`: `pattern`: [`NameRef`](#nameref); `xf`: [`Affine`](#affine) (optional)

### `PaintGradient`

A gradient's kind and colour stops.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `kind` | one of `linear`, `radial`, `freeform` |  | required |  |
| `stops` | array of [`GradientStop`](#gradientstop) |  | required |  |

### `ParaAttrs`

Paragraph attributes. A paragraph style holds the attributes it sets.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `align` | one of `auto`, `left`, `center`, `right`, `justify` |  | `"left"` |  |
| `alignLast` | one of `left`, `center`, `right`, `justify` |  |  | Where a justified paragraph's last line goes (align justify only). |
| `leftIndent` | number | pixels | `0` |  |
| `rightIndent` | number | pixels | `0` |  |
| `firstLineIndent` | number | pixels | `0` |  |
| `spaceBefore` | number | pixels | `0` |  |
| `spaceAfter` | number | pixels | `0` |  |
| `hyphenate` | boolean |  | `false` |  |
| `composer` | one of `singleLine`, `everyLine` |  | `"everyLine"` |  |
| `tabs` | array of [`TabStop`](#tabstop) |  |  | Tab stops by position. |
| `styleName` | string |  |  | The paragraph style these attributes come from. |
| `mojikumi` | one of `none`, `lineEndHalf` |  | `"none"` |  |
| `direction` | one of `leftToRight`, `rightToLeft` |  |  | Left out: from each paragraph's first strong character. |
| `leadingModel` | one of `romanBaseline`, `emBoxTop` |  | `"romanBaseline"` |  |
| `burasagari` | one of `none`, `standard`, `forced` |  | `"none"` |  |
| `kinsoku` | one of `none`, `hard`, `soft` |  | `"hard"` |  |

### `PathData`

A path: its subpaths in order.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `subpaths` | array of [`SubPath`](#subpath) |  | required |  |

### `PathNodeData`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `path` | [`PathData`](#pathdata) |  | required |  |
| `rule` | one of `nonZero`, `evenOdd` |  | `"nonZero"` |  |
| `live` | [`LiveShape`](#liveshape) |  |  | The live shape the path is drawn from. |
| `clipping` | boolean |  | `false` | The clipping path of a clip group. |
| `guide` | boolean |  | `false` | A guide made of the path. |

### `PerspectiveAttachment`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `plane` | one of `left`, `right`, `ground` |  |  |  |
| `depth` | number | pixels | `0` |  |
| `projection` | object: `m11`, `m12`, `m13`, `m21`, `m22`, `m23`, `m31`, `m32` and 1 more |  |  | The projective map, `m<row><column>`: (x, y) goes to ((m11·x + m12·y + m13) / w, (m21·x + m22·y + m23) / w) with w = m31·x + m32·y + m33. |

`PerspectiveAttachment.projection` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `m11` | number |  | required |  |
| `m12` | number |  | required |  |
| `m13` | number |  | required |  |
| `m21` | number |  | required |  |
| `m22` | number |  | required |  |
| `m23` | number |  | required |  |
| `m31` | number |  | required |  |
| `m32` | number |  | required |  |
| `m33` | number |  | required |  |

### `PerspectiveGrid`

The perspective grid.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `kind` | one of `onePoint`, `twoPoint`, `threePoint` |  | `"twoPoint"` | 1, 2 or 3-point perspective. |
| `origin` | [number, number] |  | required | Where the planes meet at ground level. |
| `horizon` | number | pixels | required | The horizon's height (y). |
| `vpLeft` | number | pixels | required | The left vanishing point's x. |
| `vpRight` | number | pixels | required | The right vanishing point's x. |
| `vpVertical` | [number, number] |  | required | The third vanishing point. |
| `distance` | number | pixels | required | The viewing distance. |
| `cell` | number | pixels | required | A gridline every this much. |
| `extent` | number | pixels | required |  |
| `height` | number | pixels | required |  |
| `hidden` | boolean |  | `false` |  |
| `plane` | one of `left`, `right`, `ground`, `none` |  | required | The active plane. |
| `attached` | object of one of `left`, `right`, `ground`, `none` |  |  | The plane of each attached object, by its number. |
| `name` | string |  |  | The preset the grid came from. |
| `angle` | number | degrees |  | The viewing angle. |
| `units` | string |  | `"points"` | The unit Define Grid measures in. |
| `scale` | object: `artboard`, `realWorld` |  | `{"artboard":1,"realWorld":1}` | `realWorld` real-world lengths are drawn as `artboard`. |
| `leftColor` | [`kdm.Color`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#kdmcolor) |  | required |  |
| `rightColor` | [`kdm.Color`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#kdmcolor) |  | required |  |
| `groundColor` | [`kdm.Color`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#kdmcolor) |  | required |  |
| `opacity` | number | fraction | required | Of the gridlines. |
| `leftOffset` | number | pixels | `0` |  |
| `rightOffset` | number | pixels | `0` |  |
| `groundOffset` | number | pixels | `0` |  |
| `locked` | boolean |  | `false` |  |
| `lockStation` | boolean |  | `false` |  |
| `snap` | boolean |  | required |  |
| `rulers` | boolean |  | `false` |  |
| `extentRight` | number | pixels |  |  |

`PerspectiveGrid.attached` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `*` | one of `left`, `right`, `ground`, `none` |  | required |  |

`PerspectiveGrid.scale` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `artboard` | number |  | required |  |
| `realWorld` | number |  | required |  |

### `PlacedDocumentData`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `link` | [`LinkInfo`](#linkinfo) |  | required | The file; its `page` is the artboard shown. |
| `key` | string |  | required | The `key` of the Image object with the file's bytes. |
| `bounding` | boolean |  | `false` | The art's bounds instead of the artboard. |
| `width` | number | pixels | required | The artboard's (or the art's) width at 100%. |
| `height` | number | pixels | required |  |
| `xf` | [`Affine`](#affine) |  | required |  |
| `placement` | [`PlacementOptions`](#placementoptions) |  |  |  |

### `PlacementOptions`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `preserve` | one of `transforms`, `bounds`, `fileDimensions`, `fit`, `fill` |  | required |  |
| `align` | one of `topLeft`, `top`, `topRight`, `left`, `center`, `right`, `bottomLeft`, `bottom`, `bottomRight` |  | required |  |
| `clip` | boolean |  | `false` |  |

### `Point`

A point in the drawing's space (y down).

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `x` | number | pixels | required |  |
| `y` | number | pixels | required |  |

### `PressureProfile`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `points` | array of object: `at`, `pressure` |  | required |  |

`PressureProfile.points[]` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `at` | number | fraction | required | The position along the path. |
| `pressure` | number | fraction | required |  |

### `PrintSetup`

The print settings the drawing changed from the defaults.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `copies` | integer |  |  |  |
| `collate` | boolean |  |  |  |
| `reverse` | boolean |  |  |  |
| `artboards` | one of `all`, `range`, `ignore` |  |  |  |
| `range` | string |  |  | Artboards, 1-based (`1-3, 5`). |
| `skipBlank` | boolean |  |  |  |
| `media` | one of `letter`, `legal`, `tabloid`, `a3`, `a4`, `a5`, `b4`, `b5`, `custom` |  |  |  |
| `width` | number | pixels |  | A custom paper's width. |
| `height` | number | pixels |  |  |
| `orientation` | one of `portrait`, `landscape`, `portraitFlipped`, `landscapeFlipped` |  |  |  |
| `autoRotate` | boolean |  |  |  |
| `transverse` | boolean |  |  |  |
| `printLayers` | one of `visiblePrintable`, `visible`, `all` |  |  |  |
| `placement` | object: `origin`, `x`, `y` |  |  |  |
| `scaling` | one of `none`, `fit`, `custom`, `tileFull`, `tileImageable` |  |  |  |
| `scale` | object: `width`, `height` |  |  |  |
| `overlap` | number | pixels |  |  |
| `tileRange` | string |  |  |  |
| `margin` | number | pixels |  |  |
| `marks` | object: `trim`, `registration`, `colorBars`, `pageInfo`, `kind`, `strokeWidth`, `offset` |  |  |  |
| `bleed` | object: `useDocument`, `top`, `bottom`, `left`, `right` |  |  |  |
| `output` | object: `mode`, `emulsion`, `image`, `spotsToProcess`, `inks` |  |  |  |
| `graphics` | object: `autoFlatness`, `flatness`, `fonts` |  |  |  |
| `color` | object: `intent`, `preserveNumbers`, `profile` |  |  |  |
| `tileOrigin` | object: `placed`, `x`, `y` |  |  |  |
| `advanced` | object: `printAsBitmap`, `overprints`, `flattenerPreset` |  |  |  |

`PrintSetup.placement` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `origin` | one of `topLeft`, `top`, `topRight`, `left`, `center`, `right`, `bottomLeft`, `bottom`, `bottomRight` |  |  |  |
| `x` | number | pixels |  |  |
| `y` | number | pixels |  |  |

`PrintSetup.scale` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `width` | number | fraction |  |  |
| `height` | number | fraction |  |  |

`PrintSetup.marks` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `trim` | boolean |  |  |  |
| `registration` | boolean |  |  |  |
| `colorBars` | boolean |  |  |  |
| `pageInfo` | boolean |  |  |  |
| `kind` | one of `roman`, `japanese` |  |  |  |
| `strokeWidth` | number | pixels |  |  |
| `offset` | number | pixels |  |  |

`PrintSetup.bleed` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `useDocument` | boolean |  |  |  |
| `top` | number | pixels |  |  |
| `bottom` | number | pixels |  |  |
| `left` | number | pixels |  |  |
| `right` | number | pixels |  |  |

`PrintSetup.output` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `mode` | one of `composite`, `separations` |  |  |  |
| `emulsion` | one of `up`, `down` |  |  |  |
| `image` | one of `positive`, `negative` |  |  |  |
| `spotsToProcess` | boolean |  |  |  |
| `inks` | array of object: `name`, `print`, `frequency`, `angle` |  |  |  |

`PrintSetup.graphics` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `autoFlatness` | boolean |  |  |  |
| `flatness` | number |  |  | Device pixels. |
| `fonts` | one of `none`, `subset`, `complete` |  |  |  |

`PrintSetup.color` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `intent` | one of `perceptual`, `relativeColorimetric`, `saturation`, `absoluteColorimetric` |  |  |  |
| `preserveNumbers` | boolean |  |  |  |
| `profile` | string |  |  |  |

`PrintSetup.tileOrigin` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `placed` | boolean |  |  |  |
| `x` | number | pixels |  |  |
| `y` | number | pixels |  |  |

`PrintSetup.advanced` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `printAsBitmap` | boolean |  |  |  |
| `overprints` | one of `preserve`, `discard`, `simulate` |  |  |  |
| `flattenerPreset` | string |  |  |  |

### `QuotePair`

An opening and a closing quote.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `open` | one character |  | required |  |
| `close` | one character |  | required |  |

### `RasterEffects`

Document Raster Effects Settings besides the resolution.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `colorMode` | one of `document`, `grayscale`, `bitmap` |  | required |  |
| `background` | one of `transparent`, `white` |  | required |  |
| `antiAlias` | boolean |  | required |  |
| `clippingMask` | boolean |  | required |  |
| `addAround` | number | pixels | required |  |
| `preserveSpotColors` | boolean |  | required |  |

### `RepeatData`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `repeatKind` | [`RepeatKind`](#repeatkind) |  | required |  |
| `source` | array of [`Art`](#art) |  |  | The repeated art. Left out of a Node's `data`: there they are the node's children in the tree. |

### `RepeatKind`

Value: object tagged by `kind`: `radial`, `grid`, `mirror`.

Told apart by `kind`:

- `radial`: `instances`: integer; `radius`: number; `center`: [`Point`](#point); `reverseOverlap`: boolean; `startAngle`: number; `endAngle`: number
- `grid`: `hSpacing`: number; `vSpacing`: number; `rows`: integer; `columns`: integer; `gridType`: [`TileType`](#tiletype); `flipRows`: boolean; `flipColumns`: boolean
- `mirror`: `angle`: number; `center`: [`Point`](#point)

### `SavedView`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `name` | string |  | required |  |
| `center` | [`Point`](#point) |  | required |  |
| `zoom` | number | fraction | required |  |
| `rotation` | number | degrees | required |  |

### `ScriptMetrics`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `size` | number | fraction | required | Of the type size. |
| `position` | number | fraction | required | The baseline offset, of the type size. |

### `ShaperSpec`

A Shaper group's edits over its source paths.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `faces` | array of object: `selector`, `erase`, `eraseEdges`, `paintSource`, `merge`, `paint` |  | required |  |
| `edges` | array of object: `source`, `sides`, `anchor`, `erase`, `paint` |  | required |  |

`ShaperSpec.faces[]` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `selector` | object: `sources`, `anchor` |  | required |  |
| `erase` | boolean |  | required |  |
| `eraseEdges` | boolean |  | required |  |
| `paintSource` | integer |  |  |  |
| `merge` | integer |  |  |  |
| `paint` | [`Appearance`](#appearance) |  |  |  |

`ShaperSpec.edges[]` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `source` | integer |  | required |  |
| `sides` | array of array of integer |  | required | The source paths of the two faces either side of the edge, one list each, sorted (the order means nothing). |
| `anchor` | [`Point`](#point) |  | required |  |
| `erase` | boolean |  | required |  |
| `paint` | [`Appearance`](#appearance) |  |  |  |

### `SliceOptions`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `kind` | one of `image`, `noImage`, `htmlText` |  | `"image"` |  |
| `name` | string |  |  |  |
| `url` | string |  |  |  |
| `target` | string |  |  |  |
| `message` | string |  |  |  |
| `altText` | string |  |  |  |
| `text` | string |  |  |  |
| `background` | [`CellBackground`](#cellbackground) |  | `{"kind":"none"}` |  |
| `align` | one of `default`, `left`, `center`, `right` |  | `"default"` |  |
| `verticalAlign` | one of `default`, `top`, `center`, `baseline`, `bottom` |  | `"default"` |  |

### `StrokeLayer`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `paint` | [`Paint`](#paint) |  | required |  |
| `width` | number | pixels | required | The stroke width. |
| `cap` | one of `flat`, `round`, `square` |  | `"flat"` |  |
| `join` | one of `miter`, `round`, `bevel` |  | `"miter"` |  |
| `miterLimit` | [`Multiple`](#multiple) |  | `10` | The miter limit, a multiple of the stroke width. |
| `align` | one of `center`, `inside`, `outside` |  | `"center"` |  |
| `dash` | [`Dash`](#dash) |  |  |  |
| `startArrow` | one of `triangle`, `triangleOpen`, `circle`, `circleOpen`, `square`, `squareOpen`, `bar`, `diamond`, `arrow`, `arrowOpen`, `barbed`, `halfArrowLeft` and 28 more |  |  |  |
| `endArrow` | one of `triangle`, `triangleOpen`, `circle`, `circleOpen`, `square`, `squareOpen`, `bar`, `diamond`, `arrow`, `arrowOpen`, `barbed`, `halfArrowLeft` and 28 more |  |  |  |
| `arrowScale` | object: `start`, `end` |  | `{"start":1,"end":1}` | The arrowheads' scale at the start and at the end. |
| `profile` | [`WidthProfile`](#widthprofile) |  |  |  |
| `brush` | string |  |  | The brush applied to the stroke, by name. |
| `opacity` | number | fraction | `1` |  |
| `blend` | [`kdm.BlendMode`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#kdmblendmode) |  | `"normal"` |  |
| `hidden` | boolean |  | `false` |  |
| `effects` | array of [`Effect`](#effect) |  |  |  |
| `arrowAlign` | one of `extend`, `tip` |  | `"extend"` |  |
| `overprint` | boolean |  | `false` |  |
| `gradientMode` | one of `within`, `along`, `across` |  | `"within"` |  |
| `pressure` | [`PressureProfile`](#pressureprofile) |  |  | The pen pressure the stroke was drawn with. |

`StrokeLayer.arrowScale` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `start` | number | fraction | required |  |
| `end` | number | fraction | required |  |

### `SubPath`

One subpath: its anchor points in order, and whether it closes back to the first.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `anchors` | array of [`Anchor`](#anchor) |  | required |  |
| `closed` | boolean |  | required |  |

### `SymbolInstanceData`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `symbol` | [`NameRef`](#nameref) |  | required |  |
| `xf` | [`Affine`](#affine) |  | required |  |

### `TabStop`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `position` | number | pixels | required |  |
| `align` | one of `left`, `center`, `right`, `decimal` |  | required |  |
| `leader` | string |  |  | Leader characters repeated across the gap. |
| `alignOn` | one character |  | required | A decimal tab aligns on this character. |

### `TextData`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `vertical` | boolean |  | `false` |  |
| `textKind` | [`TextKind`](#textkind) |  | required |  |
| `xf` | [`Affine`](#affine) |  | required | Text space to the drawing. |
| `runs` | array of [`TextRun`](#textrun) |  |  | The characters. Left out of a Node's `data`: there they are its `text`. |
| `paragraph` | [`ParaAttrs`](#paraattrs) |  |  | The attributes of every paragraph `paragraphs` does not list. Left out of a Node's `data`. |
| `paragraphs` | array of [`ParaAttrs`](#paraattrs) |  |  | Each paragraph's attributes. Left out of a Node's `data`. |
| `area` | [`AreaOptions`](#areaoptions) |  |  |  |
| `pathEffect` | one of `rainbow`, `skew`, `ribbon3d`, `stairStep`, `gravity` |  | `"rainbow"` |  |
| `pathAlign` | one of `ascender`, `descender`, `center`, `baseline` |  | `"baseline"` |  |
| `pathSpacing` | number | pixels | `0` |  |
| `wrap` | array of [`WrapShape`](#wrapshape) |  |  | Objects the area type wraps around, as the engine resolved them. |

### `TextKind`

Point type, area type or type on a path.

Value: object tagged by `kind`: `point`, `area`, `onPath`.

Told apart by `kind`:

- `point`: no further members
- `area`: `frame`: [`PathData`](#pathdata)
- `onPath`: `path`: [`PathData`](#pathdata); `start`: number; `end`: number (optional)

### `TextRun`

Characters sharing one style, or one inline graphic.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `text` | string |  | required |  |
| `style` | [`CharAttrs`](#charattrs) |  | required |  |
| `inline` | [`InlineArt`](#inlineart) |  |  |  |

### `TextWrap`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `offset` | number | pixels | required | The distance kept between the text and the object. |
| `invert` | boolean |  | required | Text flows inside the object. |

### `TickLength`

Value: one of `none`, `short`, `full`.

### `TileType`

Value: object tagged by `kind`: `grid`, `brickByRow`, `brickByColumn`, `hexByColumn`, `hexByRow`.

Told apart by `kind`:

- `grid`: no further members
- `brickByRow`: `offset`: number
- `brickByColumn`: `offset`: number
- `hexByColumn`: no further members
- `hexByRow`: no further members

### `Trace`

An Image Trace object's settings.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `preset` | string |  |  | The tracing preset. |
| `params` | [`TraceParams`](#traceparams) |  |  |  |
| `view` | one of `tracingResult`, `tracingResultWithOutlines`, `outlines`, `outlinesWithSourceImage`, `sourceImage` |  |  |  |

### `TraceParams`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `mode` | one of `blackAndWhite`, `grayscale`, `color`, `logo` |  | required |  |
| `threshold` | integer |  | required | 0 to 255. |
| `palette` | one of `limited`, `fullTone`, `automatic`, `documentLibrary` |  | required |  |
| `colors` | integer |  | required |  |
| `colorDetail` | number |  | required | 0 to 100. |
| `library` | string |  | required |  |
| `paths` | number |  | required | 0 to 100. |
| `corners` | number |  | required | 0 to 100. |
| `noise` | integer |  | required | In pixels. |
| `method` | one of `abutting`, `overlapping` |  | required |  |
| `ignoreWhite` | boolean |  | required |  |
| `snapCurvesToLines` | boolean |  | required |  |
| `fills` | boolean |  | required |  |
| `strokes` | boolean |  | required |  |
| `strokeWidth` | number | pixels | required |  |
| `logoColors` | array of `#RRGGBB` |  | required |  |

### `Variables`

Variables, datasets and bindings.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `variables` | array of object: `name`, `kind` |  |  |  |
| `datasets` | array of object: `name`, `values` |  |  |  |
| `bindings` | object of array of string |  |  | By object id. |

`Variables.variables[]` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `name` | string |  | required |  |
| `kind` | one of `text`, `visibility` |  | required |  |

`Variables.datasets[]` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `name` | string |  | required |  |
| `values` | object of [`DataValue`](#datavalue) |  |  | By variable name. |

`Variables.bindings` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `*` | array of string |  | required | The variables bound to the object. |

### `Variation`

Value: one of `fixed`, `random`, `pressure`.

### `Vec2`

An offset in the drawing's space (y down).

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `x` | number | pixels | required |  |
| `y` | number | pixels | required |  |

### `WidthProfile`

A variable width profile, in order along the path.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `points` | array of object: `at`, `left`, `right` |  | required |  |

`WidthProfile.points[]` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `at` | number | fraction | required | The position along the path. |
| `left` | [`Multiple`](#multiple) |  | required | The width on the left, a multiple of half the stroke width. |
| `right` | [`Multiple`](#multiple) |  | required | The width on the right, a multiple of half the stroke width. |

### `WrapShape`

An object area type wraps around, in text space.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `path` | [`PathData`](#pathdata) |  | required |  |
| `offset` | number | pixels | required |  |
| `invert` | boolean |  | required |  |

### `XY`

A point as `[x, y]` (y down).

Value: [number, number].

## Shared types

The shared types this format stores, defined in kition-sdk:

- [`kdm.AssetRef`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#kdmassetref)
- [`kdm.BlendMode`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#kdmblendmode)
- [`kdm.Color`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#kdmcolor)
- [`kdm.CommentAnchor`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#kdmcommentanchor)
- [`kdm.CommentMentions`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#kdmcommentmentions)

## Not yet described

The schema describes every value.

<!-- kition-format:end -->

## A minimal file

The `content.json` of a drawing of one 200 × 100 px artboard and one layer holding one filled
path, without the swatches and graphic styles a new drawing starts with (a test checks that this
is what the kit stores, its document id aside):

```json
{
  "kdm": 1,
  "kit": "kit.vector",
  "docId": "00000000-0000-8000-8000-000000000000",
  "schemaVersion": 1,
  "objects": {
    "artboard-1": {
      "$type": "Artboard",
      "frame": { "height": 100, "width": 200, "x": 0, "y": 0 },
      "id": 1,
      "props": { "name": "Artboard 1", "showCenterMark": false, "showCrossHairs": false }
    },
    "drawing": {
      "$type": "Drawing",
      "artboards": ["artboard-1"],
      "nodes": [[0, "node-1"], [1, "node-2"]],
      "settings": {
        "colorMode": "rgb",
        "grid": { "spacing": 72, "subdivisions": 8 },
        "metadata": {
          "author": "", "authorTitle": "", "copyrightNotice": "", "copyrightStatus": "unknown", "copyrightUrl": "",
          "description": "", "keywords": [], "rating": 0
        },
        "printSetup": {},
        "rasterEffects": {
          "addAround": 0, "antiAlias": true, "background": "transparent", "clippingMask": false, "colorMode": "document",
          "preserveSpotColors": true
        },
        "rasterEffectsPpi": 96,
        "setup": {
          "background": "transparent",
          "bleed": { "bottom": 0, "left": 0, "right": 0, "top": 0 },
          "discardWhiteOverprint": true,
          "exportText": "editable",
          "gridColors": "light",
          "gridSize": "medium",
          "highlightSubstitutedFonts": true,
          "highlightSubstitutedGlyphs": false,
          "language": "en-US",
          "outlineImages": false,
          "quotes": { "double": { "close": "”", "open": "“" }, "single": { "close": "’", "open": "‘" } },
          "simulatePaper": false,
          "smallCapsSize": 0.7,
          "subscript": { "position": 0.333, "size": 0.583 },
          "superscript": { "position": 0.333, "size": 0.583 },
          "typographersQuotes": true
        },
        "title": "Box",
        "units": "pixels",
        "version": 1
      }
    },
    "node-1": {
      "$type": "Node",
      "data": { "color": { "rgb": "#4F80FF" }, "kind": "layer", "printable": true, "tracing": false },
      "hidden": false,
      "id": 1,
      "locked": false,
      "name": "Layer 1"
    },
    "node-2": {
      "$type": "Node",
      "appearance": { "items": [{ "kind": "fill", "paint": { "color": { "rgb": "#FF8000" }, "kind": "solid" } }] },
      "data": {
        "kind": "path",
        "path": { "subpaths": [{ "anchors": [{ "p": [20, 20] }, { "p": [120, 20] }, { "p": [120, 80] }, { "p": [20, 80] }], "closed": true }] }
      },
      "hidden": false,
      "id": 2,
      "locked": false,
      "name": "Box"
    }
  }
}
```

- `kdm`, `kit`, `docId`, `schemaVersion`: the KDM version, the kit, the document's id (the one
  `meta.json` names, a UUID of the content's hash) and its minimum schema version.
- `objects`: every object by its id; `drawing` is the root. An object made from a file is named
  after its tool id (`node-2`, `artboard-1`), or a hash of its name.
- The artboard: its number (`id`, its tool id `artboard:1`), its name and options in `props`, its
  place and size in px in `frame`.
- The drawing: `artboards` lists its artboards in order; `nodes` is the layer tree, each entry
  `[depth, object id]` in order (the layer at depth 0, its path inside it); `settings` holds one
  entry per setting: the colour mode, the grid, File Info, the print settings changed from their
  defaults (none), the raster effects settings and resolution, Document Setup, the title, the ruler
  units and the format version.
- The layer: its `data` is its kind and options (a preset highlight colour, not a tracing
  layer, printable); its members are its children in the tree.
- The path: its `id` is its tool id, `appearance` its one fill, `data` its kind and outline, the
  anchor points in px.
