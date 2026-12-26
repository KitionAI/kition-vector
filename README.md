<div align="center">

# Kition Vector

**Kition Vector: a vector graphics editor, for people and AI agents**

Illustrations on artboards · SVG, PDF and PNG export · `.svg`, `.ai` and `.eps` for viewing · Tools for agents

[![License: Apache-2.0](https://img.shields.io/badge/license-Apache--2.0-5645d4)](LICENSE)
[![npm: @kition/sdk](https://img.shields.io/npm/v/@kition/sdk?label=%40kition%2Fsdk&color=5645d4)](https://www.npmjs.com/package/@kition/sdk)
[![KHP 202612](https://img.shields.io/badge/KHP-202612-5645d4)](https://github.com/kitharness/kitharness)
[![Engine: Rust](https://img.shields.io/badge/engine-Rust%20%2B%20WebAssembly-5645d4)](bindings/wasm)

[Use it in Kition](https://kition.ai) · [Embed it](#embed-it-in-your-app) · [Give it to your agent](#give-it-to-your-agent) · [Showcase](https://github.com/KitionAI/kition-showcase/tree/main/vector) · [Developer docs](https://developer.kition.ai) · [KHP](https://github.com/kitharness/kitharness)

</div>

An illustration or an icon set usually lives in one desktop program, in a file only that program
edits well. You send a PNG round for comments and carry every change back by hand. An AI assistant
can suggest a colour or a layout, but it cannot open the drawing and change it.

Vector puts a vector illustration editor in a browser tab, on an SVG drawing: the tools, the
artboards and the layers in one view. The same engine runs headless for an AI agent: it reads every
layer and object, works with the editor's own commands, and runs the same check. An agent can work
in a draft that you review before anything changes in your file.

<img src="assets/readme/hero.png" alt="The Vector editor on a flat landscape illustration of mountains, a low sun and pines by a lake, with the tool rail, the ribbon and the Layers panel." width="100%" />

## What it does

### Why Vector

- **Your drawing is one file.** A new drawing is an `.svg` that every browser and vector app shows,
  and it carries Vector's editing data: the artboards, the layers and every object, so it opens
  again exactly as you left it. A `.kvector` holds the same and stays a choice. Open it, save it,
  save a copy or revert to the saved version.
- **Look at other SVG, AI and EPS files.** Open an `.svg` from another app, an `.ai` or an `.eps`
  file in the same editor; Save keeps your work as a `.kvector` beside it, never over that file.
- **Export what you share.** File › Export writes an SVG, a PDF or a PNG: the whole drawing or one
  artboard, a PNG at the size you choose.
- **Your agent works on the same drawing.** An AI agent reads every layer and object, adds
  artboards, and fixes what the check reports. It can work in a draft that you review before it
  changes the file.
- **Find a drawing by its words.** The words on each artboard, in reading order, go to the host
  for search.
- **Room to draw, or every panel.** Classic shows the ribbon and the panels, Single line keeps the
  commands on one row, and Focus shows the drawing alone.

### See it

<table>
<tr>
<td width="50%"><img src="assets/readme/see-1.png" alt="The sun of the landscape selected with its handles, and the Transform and Appearance panels showing its position, its 140 by 140 size and its cream fill." /><br /><b>Selection</b>: click the sun; its handles appear, and Transform and Appearance show its place, size and fill.</td>
<td width="50%"><img src="assets/readme/see-2.png" alt="The landscape zoomed out beside a second, empty artboard, with the status bar reading 22 objects and 2 artboards." /><br /><b>Artboards</b>: New Artboard adds one beside the last; an agent adds them with the same command.</td>
</tr>
<tr>
<td width="50%"><img src="assets/readme/see-3.png" alt="The Export dialog over the landscape, set to export Artboard 1 as a PNG at twice its size with a transparent background." /><br /><b>Export</b>: File › Export writes SVG, PDF or PNG; here one artboard as a PNG at 2×.</td>
<td width="50%"><img src="assets/readme/see-4.png" alt="A set of eight weather icons opened from an SVG file, with its Labels and Icons layers listed in the side panel." /><br /><b>SVG for viewing</b>: an <code>.svg</code> opened in the editor, here the weather icons exported from Vector.</td>
</tr>
</table>

### Made with Vector

<table>
<tr>
<td width="25%"><a href="https://github.com/KitionAI/kition-showcase/tree/main/vector/isometric-corner-bookshop"><img src="assets/readme/made-1.png" alt="An isometric corner bookshop with a red brick facade, a striped sign and two trees." /></a></td>
<td width="25%"><a href="https://github.com/KitionAI/kition-showcase/tree/main/vector/reading-owl-mascot"><img src="assets/readme/made-2.png" alt="A die-cut sticker of a blue owl with round glasses on a branch, for a reading club." /></a></td>
<td width="25%"><a href="https://github.com/KitionAI/kition-showcase/tree/main/vector/saltmarsh-bay-trail-map"><img src="assets/readme/made-3.png" alt="An illustrated walking map of a bay with parks, roads, a dashed trail and map pins." /></a></td>
<td width="25%"><a href="https://github.com/KitionAI/kition-showcase/tree/main/vector/retro-diner-lettering"><img src="assets/readme/made-4.png" alt="Neon diner lettering reading Moonlight Diner, with a crescent moon and stars in a pink frame." /></a></td>
</tr>
</table>

Every sample is built with Vector's own commands. [See all of them](https://github.com/KitionAI/kition-showcase/tree/main/vector).

### Formats

| Opens | Creates | Exports |
| --- | --- | --- |
| `.svg` (an SVG Vector wrote saves as itself), `.kvector`; in the editor, `.ai` and `.eps` for viewing | `.svg`, `.kvector` | Drawings: `.svg`, `.svgz`, `.pdf`, `.ai`, `.eps`, `.dxf`, `.emf`, `.wmf`<br />Pictures: `.png`, `.jpg`, `.webp`, `.gif`, `.tiff`, `.bmp`, `.tga`, `.psd`<br />Text: `.txt` |

## Quick start

### Use it in Kition

Create a vector drawing in Kition, or open an `.svg` or `.kvector` file, and it opens in this
editor. Kition's agent works on the same drawing, with the same commands. [Download Kition](https://github.com/KitionAI/kition/releases/latest).

### Embed it in your app

Vector's editor is a static package you host yourself, mounted into your page with
[`@kition/sdk/embed`](https://www.npmjs.com/package/@kition/sdk). Download the editor package from
npm, `@kition/vector` (`npm pack @kition/vector`), and serve the `vector-ui/` folder inside it on
its own origin, with the headers in the
[embed reference](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/reference/embed.md).
Then:

```ts
import { KitionEmbed } from '@kition/sdk/embed'

const editor = await KitionEmbed.mount(document.getElementById('vector')!, {
  kit: { id: 'kit.vector', url: 'https://kits.example.com/vector-ui/' }, // the package you host
  file: { id: 'poster-2026', name: 'Poster.kvector' },
  storage: {
    read: async (id) => api.read(id),                                     // { bytes, version }
    write: async (id, bytes, { expectedVersion }) => api.write(id, bytes, expectedVersion), // refuse a stale version
    create: async (name, bytes) => api.create(name, bytes),              // exports (SVG, PDF, PNG) become new files
  },
})
```

Every save carries the version it read, so an edit made elsewhere is never written over. The
[embed guide](https://github.com/KitionAI/kition-sdk/blob/main/docs/sdk/embed.md) adds people and
permissions, co-editing, and an agent working in the open editor.

### Give it to your agent

The engine also runs headless, and `kition`, the Kition SDK's command line, serves it as MCP tools
(`vector_inspect`, `vector_run`, `vector_check`, ...) on a folder of `.svg` and `.kvector` drawings,
for any MCP client.
Nothing is compiled: you need neither Rust nor the Kition app. Install `kition`, then connect your
agent in the folder:

```sh
npm install -g @kition/cli        # Node.js 20 or later; gives the kition command
kition agent add claude           # or codex, cursor: registers kition's MCP server
```

Without installing it:
`claude mcp add kition -- npx -y @kition/cli mcp --workspace "$PWD"`. Without Node.js, install
`kition` with `curl -fsSL https://unpkg.com/@kition/cli/dist/install.sh | sh`
(Windows: `irm https://unpkg.com/@kition/cli/dist/install.ps1 | iex`)
and run the same `kition agent add`.

`kition` holds no kit. The first time the agent opens a `.kvector` file, through the `kit_inspect`
tool the server offers until Vector is installed, `kition` downloads Vector's headless executable
into `~/.kition/kits` and the vector tools appear. `kition kit install vector` downloads it ahead of
time, and `kition kit upgrade` moves it to the newest version. Claude Desktop, Cursor, Codex and the
other commands are in the SDK's
[agent guide](https://github.com/KitionAI/kition-sdk/blob/main/docs/sdk/agent.md#connect-your-agent)
and [`kition` guide](https://github.com/KitionAI/kition-sdk/blob/main/docs/sdk/cli.md). To run a
build of your own (working on the kit itself), see
[docs/development.md](docs/development.md#run-the-headless-kit-for-an-agent).

A real session on a copy of the landscape above, trimmed:

```text
> vector_inspect {"path":"lake.kvector"}
Opened `lake.kvector`: 1 artboard, 1200 × 800 px
{…,"details":{"artboards":[{"frame":{"height":800.0,"width":1200.0,"x":0.0,"y":0.0},"id":"artboard:1","name":"Artboard 1"}],
  "layers":[{"children":[{…,"id":"shape:27","kind":"path","strokes":[{"cap":"round","color":{"rgb":"#2B2D6E"},"join":"round","width":3.0}]},…],
    …,"id":"layer:19","kind":"layer","name":"Forest"},{…,"id":"layer:11",…,"name":"Lake"},{…,"name":"Near Range"},{…,"name":"Far Range"},
    {…,"name":"Sky"}],…},…,"revision":"dcw0",…}

> vector_run {"path":"lake.kvector","basis":"dcw0","steps":[
    {"command":"artboard.new","params":{"name":"Square","frame":{"x":1260,"y":0,"width":800,"height":800}}}]}
Ran 1 commands on `lake.kvector` (saved): 2 artboards, 1200 × 800 px and 1 more size Changes: objects 1 created, 1 changed.
{"changes":{"changed":[{"edits":[{"after":[1,2],"before":[1],"field":"~artboards"}],…,"id":"drawing","type":"Drawing"}],
  "created":[{"at":{"field":"artboards","index":1,"parent":"drawing"},"id":"artboard:2","type":"Artboard"}],…},
  "completed":[{"command":"artboard.new","result":{"id":"artboard:2"}}],"diagnostics":{"new":[],"resolved":[]},
  …,"revision":"dcw1","saved":true}

> vector_check {"path":"lake.kvector"}
Checked `lake.kvector`: the kit found nothing wrong.
{"diagnostics":[]}
```

The agent read the landscape's five layers and their objects, then added a square artboard, Square,
800 by 800, beside the first one. The check found nothing wrong. The agent's guide is
[agent/guide.md](agent/guide.md).

## Maturity

Version 0.2.2026122601 · KHP 202612, conformance level `agent-ready`.

| Works today | Partly there | Not yet |
| --- | --- | --- |
| Opening, saving, saving a copy and reverting `.svg` and `.kvector` drawings | The pen and shape tools, and editing anchors | Recording and playing back actions |
| Opening other `.svg`, `.ai` and `.eps` files | Fill, stroke, swatches and gradients | Scripting over the editor's commands |
| Export to SVG, PDF and PNG | Layers, groups, stacking order and transforms | 3D beyond a first Revolve |
| An agent that reads the drawing, adds artboards, fixes what the check reports and works in a draft | Point, area and path type with character and paragraph formats | Generative AI features |
| Classic, Single line and Focus display modes | Artboards, Pathfinder and the other Object menu commands | Some preferences: stored, not acted on yet |

Known gaps: [docs/gaps.md](docs/gaps.md). What's next: [docs/roadmap.md](docs/roadmap.md).

## Build and contribute

Build and test instructions are in [docs/development.md](docs/development.md). Read
[CONTRIBUTING.md](.github/CONTRIBUTING.md) before opening a pull request, and ask questions in
[Discussions](https://github.com/KitionAI/kition/discussions) or on [Discord](https://discord.gg/xKu4UZp3q8).

<!-- kition-family:begin (generated by kition-sdk from templates/community/repositories.json, its family; edit the data there, not this text) -->
## The Kition family

Kition is the open pro suite for AI: 16 kits, editors that people and AI agents use on the same files, and the products around them ([all repositories](https://github.com/KitionAI)).

| Product | What it is | Links |
| --- | --- | --- |
| Kition Desktop | The open pro suite for AI: 16 editors and an agent in one desktop app | [GitHub](https://github.com/KitionAI/kition) · [kition.ai](https://kition.ai) |
| Kition Showcase | Sample files for every kit | [GitHub](https://github.com/KitionAI/kition-showcase) · [kition.ai/showcase](https://kition.ai/showcase) |
| Kition SDK | Put Kition's editors in your product, and give the same files to your AI agent | [GitHub](https://github.com/KitionAI/kition-sdk) · [developer.kition.ai](https://developer.kition.ai) |
| `kition` command line | Install kits on demand and run them for your agent: `npx @kition/cli` | [developer.kition.ai](https://developer.kition.ai) · [Guide](https://github.com/KitionAI/kition-sdk/blob/main/docs/sdk/cli.md) |
| Kition One | A self-hosted team workspace built on Kition's kits, with real-time co-editing | [one.kition.ai](https://one.kition.ai) |
| Kit Harness Protocol (KHP) | The open protocol between a kit and its host | [GitHub](https://github.com/kitharness/kitharness) · [kitharness.org](https://kitharness.org) |
| Kition Tessera | The design system for kits | [GitHub](https://github.com/KitionAI/kition-tessera) · [tessera.kition.ai](https://tessera.kition.ai) |
| Kition Universe | A 3D map of the kits and what they make | [GitHub](https://github.com/KitionAI/kition-universe) · [universe.kition.ai](https://universe.kition.ai) |
| Kition Resources | The open fonts and the recordings of instruments the editors use | [GitHub](https://github.com/KitionAI/kition-resources) |

| Product line | Kits |
| --- | --- |
| Office | [Note](https://github.com/KitionAI/kition-note) · [Table](https://github.com/KitionAI/kition-table) · [Board](https://github.com/KitionAI/kition-board) · [Doc](https://github.com/KitionAI/kition-doc) · [Sheet](https://github.com/KitionAI/kition-sheet) · [Slide](https://github.com/KitionAI/kition-slide) · [PDF](https://github.com/KitionAI/kition-pdf) · [HTML](https://github.com/KitionAI/kition-html) |
| Design | [Photo](https://github.com/KitionAI/kition-photo) · **Vector** · [Layout](https://github.com/KitionAI/kition-layout) · [Design](https://github.com/KitionAI/kition-design) |
| Media | [Film](https://github.com/KitionAI/kition-film) · [Motion](https://github.com/KitionAI/kition-motion) |
| Engineering | [CAD](https://github.com/KitionAI/kition-cad) · [Scene](https://github.com/KitionAI/kition-scene) |
<!-- kition-family:end -->

## License

Apache-2.0 ([LICENSE](LICENSE)). Third-party licenses and notices are listed in [NOTICE](NOTICE)
and [docs/attribution.md](docs/attribution.md).

Portions of this kit are derived from a project dual-licensed under MIT or Apache-2.0, used here
under the MIT License and credited in [NOTICE](NOTICE).
