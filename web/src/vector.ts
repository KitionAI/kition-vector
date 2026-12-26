import type { KitEngineInfo } from '@kition/sdk/editor'
import { colorText, kindLabel, paintText, shownNodeName, type InspectedColor, type InspectedPaint } from './inspected.ts'
import { typingOf, type Typing } from './type/typing.ts'

/** One row of the Layers panel: a layer or an object in it. */
export type VectorNode = {
  id: number
  name: string
  kind: string
  visible: boolean
  locked: boolean
  color: string | null
  fill: string | null
  stroke: string | null
  strokeWidth: number | null
  /** The stroke's width points, `[t, left, right]` (the sides as factors of half the weight), or null for a uniform stroke. */
  widthPoints: number[][] | null
  /** The Stroke panel's options of the object (cap, join, dashes, arrowheads, profile), or null for a layer. */
  strokeOptions: StrokeOptions | null
  /** The object's frame (its bounds) in the drawing's px, or null. */
  bounds: Bounds | null
  /** A layer's options (Layer Options): tracing, printable, preview (off: outline), images dimmed to a percentage or null. */
  tracing: boolean
  printable: boolean
  preview: boolean
  dimImages: number | null
  /** A type object's characters, or null. */
  text: string | null
  children: VectorNode[]
}

/** An object's stroke options as `inspect()` reports them (`stroke.set`'s parameters). */
export type StrokeOptions = {
  cap: string
  join: string
  miterLimit: number
  align: string
  dash: number[] | null
  dashOffset: number
  alignDashes: boolean
  startArrow: string | null
  endArrow: string | null
  arrowAlign: string
  profile: string
}

/** A frame: the unturned box, turned about its centre by `rotation` (degrees, clockwise; absent: 0). */
export type Bounds = { x: number; y: number; width: number; height: number; rotation?: number }

/** What the editor reads from the engine's `inspect()`. */
export type VectorInfo = {
  layers: VectorNode[]
  selection: number[]
  selectionBounds: Bounds | null
  /** Each artboard, in order: its `id` (`artboard:<n>`, how the artboard commands name it), name and frame. */
  artboards: Array<Bounds & { id: string; name: string }>
  /** Top-level objects in the layers (a group counts once). */
  objects: number
  paint: { fill: string | null; stroke: string | null; strokeWidth: number; fillActive: boolean }
  units: string
  outlineSvgText: boolean
  rasterBackground: 'transparent' | '#ffffff'
  /** The drawing's point at document pixel (0, 0): the extent's top-left (the pasteboard grows it). */
  origin: readonly [number, number]
  /** The isolated group or layer, or null. */
  isolation: number | null
  /** The keys the active tool takes now, ahead of their shortcuts (Delete on a selected gradient stop). */
  toolKeys: readonly string[]
  /** The selection's rotation in degrees (its bounding box's angle; 0 for none). */
  rotation: number
  /** The Layers panel's highlighted rows, in the order they were clicked (what its buttons act on). */
  layerRows: number[]
  /** The layer, group or object targeted through its target circle, or null. */
  targetObject: number | null
  /** The undo steps' names, oldest first, and the redo steps', next first. */
  history: string[]
  redo: string[]
  /** Paste Remembers Layers (the Layers panel menu's option). */
  pasteRemembersLayers: boolean
  /** What the Type tool edits and the type panels act on. */
  typing: Typing
  /** Whether the drawing may be written over its own file with nobody asking for it, as the engine answers. */
  canAutosave: boolean
  /** The format a Save writes over the drawing's own file, or null when that file is of another format or another program's: Save writes a new `.kvector`. */
  ownFormat: 'kvector' | 'svg' | null
  /** Why the file opened as the art it shows although it carries the drawing's editing data, or null. */
  editingDataUnused: 'changed' | 'unreadable' | null
  /** How many of its pictures the drawing's own file goes without: they have not loaded. */
  imagesMissing: number
}

/** A node as `file.inspect` reads it: the stored names (`kind` is the stored word, a live shape's `live.kind`, a group's `clip`). */
type InspectedNode = { id?: number; name?: string; kind?: string; live?: { kind?: string }; guide?: boolean; clip?: boolean; repeatKind?: { kind?: string }; hidden?: boolean; locked?: boolean; color?: InspectedColor; tracing?: boolean; printable?: boolean; preview?: boolean; dimImages?: number | null; text?: string; fill?: InspectedPaint | null; stroke?: InspectedPaint | null; strokeWidth?: number; strokeOptions?: Partial<StrokeOptions> & { widthPoints?: number[][] | null }; frame?: Bounds; children?: InspectedNode[] }

/** The stroke options of `node`, with the engine's defaults where it leaves one out. */
function strokeOptionsOf(options: InspectedNode['strokeOptions']): StrokeOptions | null {
  if (!options) return null
  return {
    cap: options.cap ?? 'flat',
    join: options.join ?? 'miter',
    miterLimit: typeof options.miterLimit === 'number' ? options.miterLimit : 10,
    align: options.align ?? 'center',
    dash: Array.isArray(options.dash) ? options.dash.filter((value): value is number => typeof value === 'number') : null,
    dashOffset: typeof options.dashOffset === 'number' ? options.dashOffset : 0,
    alignDashes: options.alignDashes === true,
    startArrow: typeof options.startArrow === 'string' ? options.startArrow : null,
    endArrow: typeof options.endArrow === 'string' ? options.endArrow : null,
    arrowAlign: options.arrowAlign ?? 'extend',
    profile: options.profile ?? 'uniform',
  }
}

function nodeOf(node: InspectedNode): VectorNode {
  return {
    id: node.id ?? -1,
    name: shownNodeName(node),
    kind: kindLabel(node),
    visible: node.hidden !== true,
    locked: node.locked === true,
    color: colorText(node.color),
    fill: paintText(node.fill),
    stroke: paintText(node.stroke),
    strokeWidth: typeof node.strokeWidth === 'number' ? node.strokeWidth : null,
    widthPoints: Array.isArray(node.strokeOptions?.widthPoints) ? node.strokeOptions.widthPoints : null,
    strokeOptions: strokeOptionsOf(node.strokeOptions),
    bounds: node.frame && typeof node.frame.x === 'number' ? node.frame : null,
    tracing: node.tracing === true,
    printable: node.printable !== false,
    preview: node.preview !== false,
    // The engine answers a ratio (0..1); the panels show percent.
    dimImages: typeof node.dimImages === 'number' ? Math.round(node.dimImages * 100) : null,
    text: typeof node.text === 'string' ? node.text : null,
    children: (node.children ?? []).map(nodeOf),
  }
}

const count = (nodes: readonly VectorNode[]): number => nodes.reduce((total, node) => total + (node.kind === 'Layer' ? count(node.children) : 1), 0)

export function describe(info: KitEngineInfo): VectorInfo {
  const inspected = info.inspected as {
    layers?: InspectedNode[]
    selection?: number[]
    selectionFrame?: Bounds | null
    artboards?: Array<{ id: string; name: string; frame: Bounds }>
    paint?: { fill?: InspectedPaint | null; stroke?: InspectedPaint | null; strokeWidth?: number; fillActive?: boolean }
    units?: string
    exportText?: string
    backgroundContents?: string
    origin?: [number, number]
    isolation?: number | null
    toolKeys?: string[]
    layerRows?: number[]
    targetObject?: number | null
    history?: unknown[]
    redo?: unknown[]
    pasteRemembersLayers?: boolean
    typing?: unknown
    canAutosave?: boolean
    ownFormat?: string | null
    editingDataUnused?: string
    imagesMissing?: number
  }
  const layers = (inspected.layers ?? []).map(nodeOf)
  const selection = inspected.selection ?? []
  // The paint shown: the first selected object's own, else what new objects get.
  const find = (nodes: readonly VectorNode[]): VectorNode | null => {
    for (const node of nodes) {
      if (selection.includes(node.id) && node.kind !== 'Layer') return node
      const inside = find(node.children)
      if (inside) return inside
    }
    return null
  }
  const selected = find(layers)
  const paint = { fill: paintText(inspected.paint?.fill), stroke: paintText(inspected.paint?.stroke), strokeWidth: inspected.paint?.strokeWidth ?? 1, fillActive: inspected.paint?.fillActive !== false }
  return {
    layers,
    selection,
    selectionBounds: inspected.selectionFrame ?? null,
    artboards: (inspected.artboards ?? []).map((board) => ({ id: board.id, name: board.name, ...board.frame })),
    objects: count(layers),
    paint: selected ? { ...paint, fill: selected.fill, stroke: selected.stroke, strokeWidth: selected.strokeWidth ?? paint.strokeWidth } : paint,
    units: inspected.units ?? 'pixels',
    outlineSvgText: inspected.exportText === 'appearance',
    rasterBackground: inspected.backgroundContents === 'white' ? '#ffffff' : 'transparent',
    origin: Array.isArray(inspected.origin) && inspected.origin.length === 2 ? [Number(inspected.origin[0]) || 0, Number(inspected.origin[1]) || 0] : [0, 0],
    isolation: typeof inspected.isolation === 'number' ? inspected.isolation : null,
    toolKeys: Array.isArray(inspected.toolKeys) ? inspected.toolKeys.filter((key): key is string => typeof key === 'string') : [],
    // The engine answers clockwise degrees (the selection frame's rotation); the Transform panel shows them counter-clockwise.
    rotation: typeof inspected.selectionFrame?.rotation === 'number' && Number.isFinite(inspected.selectionFrame.rotation) ? 0 - inspected.selectionFrame.rotation : 0,
    layerRows: Array.isArray(inspected.layerRows) ? inspected.layerRows.filter((id): id is number => typeof id === 'number') : [],
    targetObject: typeof inspected.targetObject === 'number' ? inspected.targetObject : null,
    history: Array.isArray(inspected.history) ? inspected.history.map(String) : [],
    redo: Array.isArray(inspected.redo) ? inspected.redo.map(String) : [],
    pasteRemembersLayers: inspected.pasteRemembersLayers === true,
    typing: typingOf(inspected.typing),
    canAutosave: inspected.canAutosave === true,
    ownFormat: inspected.ownFormat === 'kvector' || inspected.ownFormat === 'svg' ? inspected.ownFormat : null,
    editingDataUnused: inspected.editingDataUnused === 'changed' || inspected.editingDataUnused === 'unreadable' ? inspected.editingDataUnused : null,
    imagesMissing: typeof inspected.imagesMissing === 'number' ? inspected.imagesMissing : 0,
  }
}

/** The selected objects (not layers), in the layers' order. */
export function selectedNodes(info: Pick<VectorInfo, 'layers' | 'selection'>): VectorNode[] {
  const out: VectorNode[] = []
  const walk = (nodes: readonly VectorNode[]) => {
    for (const node of nodes) {
      if (node.kind !== 'Layer' && info.selection.includes(node.id)) out.push(node)
      walk(node.children)
    }
  }
  walk(info.layers)
  return out
}

/** The node `id` and the names from its layer down to it, or null. */
export function nodePath(layers: readonly VectorNode[], id: number): { node: VectorNode; names: string[] } | null {
  for (const node of layers) {
    if (node.id === id) return { node, names: [node.name] }
    const inside = nodePath(node.children, id)
    if (inside) return { node: inside.node, names: [node.name, ...inside.names] }
  }
  return null
}

export const MENU_ORDER = ['File', 'Edit', 'Object', 'Type', 'Select', 'Effect', 'View', 'Window', 'Help']

/** The engine commands each menu tab shows in Single line's row, by menu. */
export const VECTOR_PRIMARY: Record<string, readonly string[]> = {
  // File's own rows (New…, Export…) are Kition's, marked primary where App adds them.
  File: [],
  Edit: ['edit.undo', 'edit.redo', 'edit.cut', 'edit.copy', 'edit.paste', 'edit.pasteInFront', 'edit.delete', 'edit.findReplace'],
  Object: ['arrange.group', 'arrange.ungroup', 'arrange.bringForward', 'arrange.sendBackward', 'object.move', 'object.rotate', 'object.scale', 'object.reflect', 'object.path.outlineStroke', 'object.compoundPath.make', 'object.clippingMask.make', 'object.lock'],
  Type: ['text.convertToOutlines', 'text.changeCase', 'text.areaOptions'],
  Select: ['edit.selectAll', 'edit.deselectAll', 'select.inverse', 'select.reselect', 'select.nextAbove', 'select.nextBelow'],
  Effect: ['kit:effect.stylize.dropShadow', 'kit:effect.stylize.roundCorners', 'kit:effect.blur.gaussian'],
  View: ['view.guides.make', 'view.guides.lock', 'view.transparencyGrid', 'view.proofColors'],
  Window: ['object.pathfinder.unite', 'object.pathfinder.minusFront', 'object.pathfinder.intersect', 'object.pathfinder.exclude'],
}

/**
 * Tools left off the rail: they need panels or dialogs this editor does not have yet (graphs,
 * symbols, perspective grids), or rotate a view the host keeps square (Rotate View, Print Tiling).
 */
export const HIDDEN_TOOLS = [
  'columnGraph', 'stackedColumnGraph', 'barGraph', 'stackedBarGraph', 'lineGraph', 'areaGraph', 'scatterGraph', 'pieGraph', 'radarGraph',
  'symbolSprayer', 'symbolShifter', 'symbolScruncher', 'symbolSizer', 'symbolSpinner', 'symbolStainer', 'symbolScreener', 'symbolStyler',
  'perspectiveGrid', 'perspectiveSelection', 'rotateView', 'printTiling',
  // Touch Type has no engine tool yet: on the rail it would do nothing.
  'touchType',
]

