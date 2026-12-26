import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react'
import { BanIcon as Ban } from '@kition/tessera/icons/react'
import {
  EditorFrame,
  HAND_TOOL,
  IconButton,
  KitDocumentCanvas,
  KitEditorProvider,
  commandForShortcut,
  commandMenuTabs,
  createKitStrings,
  fileTab,
  shortcutMatches,
  toast,
  useEngineTools,
  useKitEditor,
  useKitEditorState,
  useKitSession,
  useKitStore,
  type CommentAnchor,
  type CommentsOptions,
  type FrameTab,
  type DockAreaHandle,
  type KitFrameKey,
  type FileMenuRow,
  type HostConnection,
  type KitCanvasHandle,
  type KitShortcutRow,
  type MenuRow,
  type Phrases,
  type RasterRect,
  type RasterView,
} from '@kition/sdk/editor'
import { PaintPair } from '@kition/tessera/ui'
import manifest from '../../kit.json'
import { DrawingCollaboration } from './Collaboration'
import { useDrawingLeases } from './leases'
import { engineManifest } from './engine'
import { CATALOGS } from './strings'
import { MENU_ORDER, HIDDEN_TOOLS, describe, nodePath, type VectorInfo } from './vector'
import { HomeTab } from './HomeTab'
import { DialogsProvider, VectorDialogs, type Dialogs } from './dialogs/DialogHost'
import { APPLY_LAST, EFFECT_ROW, LAST_DIALOG, effectRows } from './dialogs/effects'
import { withoutEllipsis } from './dialogs/routes'
import type { EffectEntry } from './dialogs/params'
import { HelpDialog, type HelpTopic } from './menus/HelpDialog'
import { isHiddenEverywhere, isHiddenRow } from './menus/hidden'
import { errorMessage } from './io/errors'
import { installFocusGuard } from './canvas/focusGuard'
import { canvasKey, singleKeyCommands } from './canvas/keys'
import { toolDialog } from './canvas/toolDialogs'
import { contextRows, type ContextRow } from './canvas/contextRows'
import { CanvasMenu, IsolationBar } from './canvas/CanvasMenu'
import { VECTOR_ZOOM_TOOL, wheelFactor } from './canvas/zoomTool'
import { artboardMarks, drawReadout } from './canvas/decorations'
import { useViewerTools, ViewerToolPicker } from './canvas/viewerTools'
import { VectorToolRail } from './canvas/VectorToolRail'
import { CommentPins, type PlaceRequest } from './canvas/CommentPins'
import { objectLabel, objectOf, pinSpot, pointAnchor, shapeId, utf8Slice, type PinAnchor, type Point } from './canvas/comments'
import { TOOL_DIALOGS } from './canvas/railActions'
import { ColorPickerOutlet, ColorPickerProvider } from './color/ColorPickerHost'
import { colorHex, paintView, type EngineColor } from './color/paint'
import { paintSample } from './panels/fields'
import { StopPicker, type PickStop } from './gradient/StopPicker'
import { ControlBar } from './panels/ControlBar'
import { usePaintPicker, useProxies } from './panels/usePaint'
import { VectorDock } from './panels/dock'
import { DEFAULT_SHOWN, groupOf, shownOf, windowCommand, windowRows, windowShown, windowTab, type DockTabs } from './panels/dockModel'
import { ArtboardNavProvider, ArtboardNavigator, type ArtboardNav } from './artboards/nav'
import { blinkingCaret } from './type/caret'
import { useTypeEditing } from './type/useTypeEditing'
import { useDrawingFonts } from './type/useDrawingFonts'
import { RevealPanel } from './type/TypeSection'
import { useView } from './view/useView'
import { both, viewMarks } from './view/decorations'
import { Ruler, type RulerDrag } from './view/Rulers'
import { CanvasScrollbars } from './view/Scrollbars'
import { ZOOM_MAX, ZOOM_MIN, isToggle, viewChecked, viewKey, viewRowOf, viewRows, type ViewZoom } from './view/model'
import { VectorFileIo, fileAbilities, type FileIo } from './io/VectorFileIo'
import { Busy } from './io/busy'
import { BusyIndicator } from './io/BusyIndicator'
import { savesInPlace } from './io/files'
import { useVectorExport } from './io/useVectorExport'

/** The view tools are the host's (the Zoom tool Kition Vector's own, with its marquee); the engine's other tools run in the engine. */
const HOST_TOOLS = { hand: HAND_TOOL, zoom: VECTOR_ZOOM_TOOL }
const HIDDEN = new Set(HIDDEN_TOOLS)
const round = (value: number) => Math.round(value * 100) / 100
/** The engine's overlays as the editor draws them: readouts on two lines, a blinking text caret. */
const DRAW_OVERLAY = blinkingCaret(drawReadout)
/** Menus kept in a read-only document. */
const VIEW_MENUS = ['View', 'Window', 'Help']
// These commands have a place in the viewer's menus, palette or shortcuts.
const VIEWER_COMMANDS = new Set([
  'edit.copy', 'edit.selectAll', 'edit.deselectAll', 'edit.find', 'file.print', 'file.export',
  'object.isolate', 'object.exitIsolation', 'view.proofSetup', 'view.proofColors',
  'view.overprintPreview', 'view.slices.hide', 'view.transparencyGrid',
  // Comments: the frame offers the writes only to a person who may comment.
  'comment.list', 'comment.goto', 'comment.next', 'comment.previous',
  'comment.add', 'comment.reply', 'comment.edit', 'comment.resolve', 'comment.move', 'comment.delete',
])
/**
 * New Comment's key. Cmd/Ctrl+Alt+M, the shared one, is Object › Envelope Distort › Make with
 * Mesh… here (the engine's catalogue gives it that key), so the frame leaves it to that command.
 */
const NEW_COMMENT_KEY = 'Cmd+Alt+Shift+M'
const VIEWER_TOGGLES = new Set(['outline', 'pixelPreview', 'rulers', 'guides', 'grid'])
/** File › Document Setup…'s shortcut. */
const DOCUMENT_SETUP_KEY = 'Cmd+Alt+P'
/** File › Place… and Save a Copy…'s shortcuts. */
const PLACE_KEY = 'Cmd+Shift+P'
const SAVE_COPY_KEY = 'Cmd+Alt+S'
const HELP_PALETTE = 'kit:help.palette'
const HELP_SHORTCUTS = 'kit:help.shortcuts'
const HELP_ABOUT = 'kit:help.about'
/** File's own rows (its fourth group, KitCommon CM-S1): the drawing's files through the host, and its setup. */
const FILE_NEW = 'kit:file.new'
const FILE_OPEN = 'kit:file.open'
const FILE_SAVE = 'kit:file.save'
const FILE_SETUP = 'kit:file.documentSetup'

/** The editor's workspace: where the keyboard belongs when no field has it. */
const workspace = () => document.querySelector<HTMLElement>('.kui-app')

/** The artboards' union in document pixels (the drawing's points less the extent's origin). */
function artboardsArea(info: VectorInfo | null): RasterRect | null {
  if (!info?.artboards.length) return null
  const [ox, oy] = info.origin
  const x0 = Math.min(...info.artboards.map((board) => board.x)) - ox
  const y0 = Math.min(...info.artboards.map((board) => board.y)) - oy
  const x1 = Math.max(...info.artboards.map((board) => board.x + board.width)) - ox
  const y1 = Math.max(...info.artboards.map((board) => board.y + board.height)) - oy
  return { x0, y0, x1, y1 }
}

/** The artboard the selection's centre is on, or null (nothing selected, or off every artboard). */
function selectionArtboard(info: VectorInfo | null) {
  const bounds = info?.selectionBounds
  if (!info || !bounds) return null
  const [cx, cy] = [bounds.x + bounds.width / 2, bounds.y + bounds.height / 2]
  const index = info.artboards.findIndex((board) => cx >= board.x && cx <= board.x + board.width && cy >= board.y && cy <= board.y + board.height)
  return index < 0 ? null : index
}

/** Artboard `index` in document pixels (the drawing's points less the extent's origin), or null. */
function boardArea(info: VectorInfo | null, index: number): RasterRect | null {
  const board = info?.artboards[index]
  if (!info || !board) return null
  const [ox, oy] = info.origin
  return { x0: board.x - ox, y0: board.y - oy, x1: board.x + board.width - ox, y1: board.y + board.height - oy }
}

/** A colour of the engine's (a `kdm.Color`) as `#rrggbb`, or null. */
function hexOf(color: unknown): string | null {
  return colorHex(color as EngineColor | string | null)
}

export function App({ host, phrase }: { host: HostConnection; phrase: Phrases }) {
  const t = useMemo(() => createKitStrings(CATALOGS, host.init.locale), [host])
  const manifestNow = useMemo(() => engineManifest(host.readOnly === true), [host])
  const session = useKitSession(host, manifestNow, describe)
  // The engine's errors in the editor's words (`io/errors.ts`).
  const editorOptions = useMemo(() => ({ report: (title: string, error: unknown) => void toast('error', title || t('error.title'), errorMessage(t, error)) }), [t])
  const editor = useKitEditorState(session, host, t, 'vector', phrase, undefined, editorOptions)
  const readOnly = host.readOnly === true
  const { doc, change, state } = session
  useDrawingLeases(host, doc)
  // A tool's dialog request (a shape tool's click, an Alt-click with Rotate, a gradient stop's
  // double-click) opens its dialog (`canvas/toolDialogs.ts`).
  const onToolDialog = useRef<(name: string, params: unknown) => void>(() => undefined)
  const stopPicker = useRef<PickStop | null>(null)
  const toolOptions = useMemo(() => ({ initial: 'selection', hostTools: HOST_TOOLS, hidden: HIDDEN, onDialog: (name: string, params: unknown) => onToolDialog.current(name, params), drawOverlay: DRAW_OVERLAY }), [])
  const tools = useEngineTools(session.tool, doc != null && !readOnly, change, toolOptions)
  const canvas = useRef<KitCanvasHandle>(null)
  const viewMemory = useRef<RasterView | null>(null)
  const [zoom, setZoom] = useState(1)
  // Moves with every change of the view: what is laid over the canvas follows it.
  const [viewTick, setViewTick] = useState(0)
  // The View menu's toggles, the canvas window, the ruler guides.
  const view = useView({
    doc,
    readOnly,
    info: state,
    inspectedView: session.info?.inspected?.view,
    tool: session.tool as (name: 'toolKey', args: unknown[], settled?: boolean) => Promise<unknown>,
    refreshTools: tools.refresh,
    canvas,
    query: editor.query,
    revision: change.revision,
  })
  const viewNow = useRef(view)
  viewNow.current = view
  const viewer = useViewerTools(editor, state?.units ?? 'pixels')
  const bounds = state?.selectionBounds
  const commands = useMemo(() => readOnly ? editor.commands.filter(({ id }) => VIEWER_COMMANDS.has(id)) : editor.commands, [editor.commands, readOnly])
  const viewerById = useMemo(() => readOnly ? new Map(commands.map(command => [command.id, command])) : editor.byId, [commands, editor.byId, readOnly])
  // Files in and out: open, save, place, the system clipboard, drops; slow jobs' progress.
  const fileIo = useRef<FileIo | null>(null)
  const busy = useMemo(() => new Busy(), [])
  const abilities = fileAbilities(host)
  const [help, setHelp] = useState<HelpTopic | null>(null)

  // The effect catalogue, read once the drawing is open: Effect's menu is made from it.
  const [effects, setEffects] = useState<EffectEntry[]>([])
  const [lastEffect, setLastEffect] = useState<EffectEntry | null>(null)
  const queryNow = useRef(editor.query)
  queryNow.current = editor.query
  useEffect(() => {
    if (!doc) return
    let live = true
    void queryNow.current<{ catalog?: EffectEntry[] }>('effect.list', {}).then((answer) => {
      if (live && answer?.catalog) setEffects(answer.catalog)
    })
    return () => {
      live = false
    }
  }, [doc])

  // The format the drawing's own Save writes, read once it is open: an SVG made as one or carrying
  // the drawing's editing data saves over itself; a drawing read from another SVG, a PDF or an EPS
  // saves as a .kvector beside it.
  const [ownFormat, setOwnFormat] = useState<string | null>(null)
  useEffect(() => {
    if (!doc) return
    let live = true
    void queryNow.current<{ id?: string }>('file.formatOptions', {}).then((answer) => {
      if (live) setOwnFormat(answer?.id ?? null)
    })
    return () => {
      live = false
    }
  }, [doc])
  const native = savesInPlace(session.path, ownFormat)
  // An SVG whose editing data was not used (another program changed it since, or it does not read)
  // opened as the art it shows: said once, when it is open or when the file changes while it is.
  const unused = state?.editingDataUnused ?? null
  useEffect(() => {
    if (doc && unused) toast('warning', t('file.editingUnused'), t(unused === 'changed' ? 'file.editingChanged' : 'file.editingUnreadable'))
  }, [doc, unused, t])
  // A file that carries its images was saved without some whose pixels are not here: said once a drawing.
  const missing = state?.imagesMissing ?? 0
  const saves = useRef({ doc, saving: false, told: false })
  useEffect(() => {
    if (saves.current.doc !== doc) saves.current = { doc, saving: false, told: false }
    const saved = saves.current.saving && !session.saving
    saves.current.saving = session.saving
    if (!saved || session.dirty || !missing || saves.current.told) return
    saves.current.told = true
    toast('warning', t('file.imagesMissing', { count: missing }), t('file.imagesMissingWhy'))
  }, [doc, session.saving, session.dirty, missing, t])
  // The frame's Save and Cmd+S on a drawing read from another SVG, a PDF or an EPS are File › Save's:
  // a .kvector beside it, never over the file.
  const frameEditor = readOnly
    ? { ...editor, commands, byId: viewerById }
    : native
      ? editor
      : { ...editor, save: async () => fileIo.current?.save() }

  // The dialog host (`VectorDialogs`, inside the editor's provider) answers through `dialogApi`;
  // the menus, built out here, reach it through `dialogs`. A "…" row opens its dialog instead of running.
  const dialogApi = useRef<Dialogs | null>(null)
  const runNow = useRef(editor.run)
  runNow.current = editor.run
  const dialogs = useMemo<Dialogs>(
    () => ({
      invoke: (command) => {
        // Copy, Cut and Paste reach the system clipboard too (`io/VectorFileIo.tsx`).
        if (fileIo.current?.handles(command)) return fileIo.current.run(command)
        return dialogApi.current ? dialogApi.current.invoke(command) : void runNow.current(command)
      },
      open: (command, values) => dialogApi.current?.open(command, values) ?? false,
      asks: (command) => dialogApi.current?.asks(command) ?? false,
      ask: (dialog) => dialogApi.current?.ask(dialog) ?? false,
      effectRow: (row) => dialogApi.current?.effectRow(row),
      newDocument: () => dialogApi.current?.newDocument(),
      documentSetup: () => dialogApi.current?.documentSetup(),
      artboardOptions: (index, values) => dialogApi.current?.artboardOptions(index, values),
    }),
    [],
  )
  onToolDialog.current = (name, params) => {
    const info = state
    // The Artboard tool's options: Artboard Options, with its presets and orientation.
    if (name === 'artboardOptions') {
      const record = (params && typeof params === 'object' ? params : {}) as Record<string, unknown>
      const index = Math.max(0, info?.artboards.findIndex((board) => board.id === record.id) ?? 0)
      const start = Object.fromEntries(['name', 'x', 'y', 'width', 'height'].filter((key) => key in record).map((key) => [key, record[key]]))
      return dialogs.artboardOptions(index, start)
    }
    const open = (stopColor: string | null) => {
      const dialog = toolDialog(name, params, {
        stopColor: () => stopColor,
        widthPoint: (id, index) => {
          const node = info ? nodePath(info.layers, id)?.node : null
          const point = node?.widthPoints?.[index]
          const half = (node?.strokeWidth ?? 1) / 2
          return point && point.length >= 3 ? { t: point[0], left: point[1] * half, right: point[2] * half } : null
        },
      })
      if (!dialog) return
      if (dialog.kind === 'open') dialogs.open(dialog.command, dialog.values)
      else dialogs.ask({ ...dialog, title: t(`toolDialog.${name}`), memory: `tool:${name}` })
    }
    if (name !== 'gradientStop') return open(null)
    // A gradient stop's colour: the Color Picker on it, starting from the stop's colour in the
    // gradient behind the active proxy.
    const index = typeof (params as { index?: unknown })?.index === 'number' ? (params as { index: number }).index : 0
    void editor
      .query<{ fill?: { gradient?: { stops?: Array<{ color?: unknown }> } }; stroke?: { gradient?: { stops?: Array<{ color?: unknown }> } }; fillActive?: boolean }>('paint.proxies', {})
      .then((proxies) => {
        const paint = proxies?.fillActive === false ? proxies?.stroke : proxies?.fill
        stopPicker.current?.(index, hexOf(paint?.gradient?.stops?.[index]?.color))
      })
      .catch(() => stopPicker.current?.(index, null))
  }

  // The keyboard is the editor's from the start, and never falls to the page's body: after a
  // panel button, Enter in a field or a dialog it goes back to the workspace (`canvas/focusGuard.ts`).
  useEffect(() => installFocusGuard(workspace), [])
  const focused = useRef(false)
  useEffect(() => {
    if (!state || focused.current) return
    focused.current = true
    const active = document.activeElement
    if (active && active !== document.body && active !== document.documentElement) return
    window.focus()
    workspace()?.focus({ preventScroll: true })
  }, [state])
  // Text typed on the canvas ended (Escape, Cmd+Enter, a click elsewhere): the keyboard leaves the
  // text field for the workspace, so V and the other tool keys pick tools again.
  const typing = tools.wantsText
  const typingNow = useRef(typing)
  typingNow.current = typing
  useEffect(() => {
    if (typing) return
    const active = document.activeElement
    if (active instanceof HTMLTextAreaElement && active.classList.contains('kui-text-sink')) workspace()?.focus({ preventScroll: true })
  }, [typing])

  // Text typed on the canvas: an input method's composition in place, its candidate window at the
  // caret, copy and paste of characters, triple-click timing, the blinking caret.
  const typeEditing = useTypeEditing({ info: state, wantsText: tools.wantsText, activeTool: tools.active, tool: session.tool, refresh: tools.refresh, canvas, view: viewTick })
  // The fonts the drawing needs: its type is laid out again in one that comes after it was shown.
  useDrawingFonts(doc)

  // Art off the artboards widens the extent and may move its origin: the view moves with it, so
  // the drawing stays where it is on the screen.
  const origin = state?.origin
  const lastOrigin = useRef<readonly [number, number] | null>(null)
  useLayoutEffect(() => {
    if (!origin) return
    const before = lastOrigin.current
    lastOrigin.current = origin
    const view = canvas.current?.view()
    if (!before || !view || (before[0] === origin[0] && before[1] === origin[1])) return
    canvas.current?.panTo(view.x + (before[0] - origin[0]), view.y + (before[1] - origin[1]))
  }, [origin?.[0], origin?.[1]])

  const boards = artboardsArea(state)
  const initialArea = useMemo(() => boards, [boards?.x0, boards?.y0, boards?.x1, boards?.y1])

  // The active artboard: chosen in the Artboards panel or the status
  // bar, or the one the selection moves onto; Cmd+0 and the navigation fit it in the window.
  const [activeBoard, setActiveBoard] = useState(0)
  const boardCount = state?.artboards.length ?? 0
  const active = Math.min(activeBoard, Math.max(0, boardCount - 1))
  const onBoard = selectionArtboard(state)
  useEffect(() => {
    if (onBoard !== null) setActiveBoard(onBoard)
  }, [onBoard])
  const stateForNav = useRef(state)
  stateForNav.current = state
  const nav = useMemo<ArtboardNav>(
    () => ({
      active,
      setActive: setActiveBoard,
      show: (index) => {
        setActiveBoard(index)
        const area = boardArea(stateForNav.current, index)
        if (area) canvas.current?.show(area)
      },
      fitAll: () => {
        const area = artboardsArea(stateForNav.current)
        if (area) canvas.current?.show(area)
        else canvas.current?.fit()
      },
    }),
    [active],
  )
  const marks = useMemo(() => (state ? artboardMarks({ boards: state.artboards, current: active, origin: state.origin }) : null), [state?.artboards, state?.origin, active])
  // Over the art, under the engine's overlays: the grid, the pixel grid, the guides.
  const { toggles, looks, guides } = view
  const viewDecoration = useMemo(
    () => (state && (toggles.grid || toggles.pixelPreview || guides?.length) ? viewMarks({ origin: state.origin, looks, grid: toggles.grid, pixelPreview: toggles.pixelPreview, guides }) : null),
    [state?.origin, looks, toggles.grid, toggles.pixelPreview, guides],
  )
  const underArt = useMemo(() => both(marks, viewDecoration), [marks, viewDecoration])
  /** The View menu's zoom rows (and Cmd+1, Cmd+0, Cmd+Alt+0). */
  const zoomView = (to: ViewZoom) => {
    if (to === 'zoomIn') canvas.current?.zoomBy(1.25)
    else if (to === 'zoomOut') canvas.current?.zoomBy(1 / 1.25)
    else if (to === 'actualSize') canvas.current?.zoomTo(1)
    else if (to === 'fitAll' || !boards) canvas.current?.fit()
    else nav.show(active)
  }
  const zoomNow = useRef(zoomView)
  zoomNow.current = zoomView
  /** A guide dragged out of a ruler (unless the drawing is read-only). */
  const onRulerGuide = (drag: RulerDrag) => {
    if (!host.readOnly) view.rulerDrag(drag)
  }

  // The panel dock and the Window menu's panel rows: which groups show
  // is kept in the kit's store, the dock keeps each group's tab, height and collapse.
  const dock = useRef<DockAreaHandle>(null)
  const [shown, setShown] = useKitStore('kit.vector', 'dockShown', { initial: DEFAULT_SHOWN, validate: shownOf })
  const dockTabs: DockTabs = (group) => dock.current?.activeTab(group) ?? null
  // A Window row shows its group with its tab in front (the dock opens a group it does not show yet on that tab), or hides it.
  const windowRow = (command: string) => {
    const next = windowCommand(shown, command, dockTabs)
    setShown(next.shown)
    if (next.reveal) dock.current?.showTab(next.reveal)
  }
  const windowNow = useRef(windowRow)
  windowNow.current = windowRow
  // A panel brought forward (Properties' Character and Paragraph buttons): its group shown, its tab in front.
  const revealPanel = useCallback(
    (tab: string) => {
      const group = groupOf(tab)
      if (!group) return
      setShown({ ...shownNow.current, [group]: true })
      window.setTimeout(() => dock.current?.showTab(tab), 0)
    },
    [setShown],
  )
  const shownNow = useRef(shown)
  shownNow.current = shown

  // Cmd (Ctrl) or Alt with the mouse wheel zooms at the pointer by at most 1.2 times a notch (the canvas's
  // own would take 2.7 times); a trackpad's pinch, in small steps, zooms as smoothly as before.
  const region = useRef<HTMLDivElement>(null)
  useEffect(() => {
    const element = region.current
    if (!element) return undefined
    const wheel = (event: WheelEvent) => {
      // Cmd (Ctrl) or Alt with the wheel zooms.
      if (!(event.ctrlKey || event.metaKey || event.altKey) || !(event.target instanceof HTMLCanvasElement)) return
      const view = canvas.current?.view()
      if (!view) return
      event.preventDefault()
      event.stopPropagation()
      const box = event.target.getBoundingClientRect()
      const [sx, sy] = [event.clientX - box.left, event.clientY - box.top]
      const [px, py] = [view.x + sx / view.zoom, view.y + sy / view.zoom]
      canvas.current?.zoomTo(view.zoom * wheelFactor(event.deltaY, event.deltaMode))
      const zoomed = canvas.current?.view()
      if (zoomed) canvas.current?.panTo(px - sx / zoomed.zoom, py - sy / zoomed.zoom)
    }
    element.addEventListener('wheel', wheel, { capture: true, passive: false })
    return () => element.removeEventListener('wheel', wheel, { capture: true })
  }, [])

  // The canvas's right-click menu, by what is selected (`canvas/contextRows.ts`).
  const [menuAt, setMenuAt] = useState<{ x: number; y: number } | null>(null)
  const stateNow = useRef(state)
  stateNow.current = state
  useEffect(() => {
    const menu = (event: MouseEvent) => {
      const target = event.target
      if (!(target instanceof Element) || target.getAttribute('data-testid') !== 'kit-canvas-surface') return
      event.preventDefault()
      event.stopPropagation()
      setMenuAt({ x: event.clientX, y: event.clientY })
    }
    window.addEventListener('contextmenu', menu, true)
    return () => window.removeEventListener('contextmenu', menu, true)
  }, [])
  const canComment = (host.init.document.comments ? host.init.document.comments.canComment === true : !readOnly) && editor.byId.has('comment.add')
  const menuRows = useMemo<ContextRow[]>(() => {
    if (!menuAt || !state) return []
    const kinds = state.selection.map((id) => nodePath(state.layers, id)?.node.kind ?? 'Path')
    return contextRows({ kinds, only: state.selection.length === 1 ? state.selection[0] : null, isolated: state.isolation !== null }, readOnly, canComment)
  }, [menuAt, state, readOnly, canComment])

  // Comments (KitCommon CM-C; comments-by-hand-1216): the frame's button and panel over the
  // engine's `comment.*`; the pins are the canvas's (`canvas/CommentPins.tsx`), and a press on one
  // shows its thread beside it. A new thread goes, in this order, at the point of the drawing the
  // canvas menu was opened at with nothing selected; on the type being edited, carrying the words
  // selected in it as its quote; on the selected objects; else at a place the person presses on
  // the canvas (Escape cancels). Selecting a thread in the panel shows its place and selects its objects.
  const [placeRequest, setPlaceRequest] = useState<PlaceRequest | null>(null)
  // The drawing point the canvas menu was opened at, for a New Comment chosen there with nothing selected.
  const commentAt = useRef<Point | null>(null)
  const pointToAnchor = useCallback((point: Point): CommentAnchor | null => {
    const boards = stateNow.current?.artboards ?? []
    return pointAnchor(point, boards)
  }, [])
  /** Asks the person for a place: the anchor at the point they press on the canvas, or null. */
  const askPlace = useCallback(
    () =>
      new Promise<CommentAnchor | null>((resolve) => {
        const request: PlaceRequest = {
          hint: t('comment.place'),
          answer: (point) => {
            setPlaceRequest((now) => (now === request ? null : now))
            resolve(point ? pointToAnchor(point) : null)
          },
        }
        setPlaceRequest(request)
      }),
    [pointToAnchor, t],
  )
  /** Shows a thread's place (the view moves to it, keeping the zoom) and selects its objects. */
  const goToThread = useCallback((anchor: PinAnchor) => {
    const info = stateNow.current
    if (!info) return
    const frame = (id: number) => nodePath(info.layers, id)?.node.bounds ?? null
    const spot = pinSpot(anchor, frame, info.artboards)
    const view = canvas.current?.view()
    if (spot && view) {
      const [ox, oy] = info.origin
      canvas.current?.panTo(spot.x - ox - view.width / view.zoom / 2, spot.y - oy - view.height / view.zoom / 2)
    }
    const ids = (anchor.ids ?? []).map(objectOf).filter((id): id is number => id !== null && frame(id) !== null)
    if (ids.length) void runNow.current('select.set', { ids })
  }, [])
  const commentOptions = useMemo<CommentsOptions>(
    () => ({
      markerVariant: () => 'pin',
      markers: 'kit',
      selectionAnchor: () => {
        const info = stateNow.current
        const at = commentAt.current
        commentAt.current = null
        if (!info) return null
        if (at) return pointToAnchor(at)
        const label = (id: number) => {
          const node = nodePath(info.layers, id)?.node
          return objectLabel(node?.text, node?.name || t('comment.object'))
        }
        const typing = info.typing
        if (typing.editing !== null && nodePath(info.layers, typing.editing)) {
          const text = nodePath(info.layers, typing.editing)?.node.text ?? ''
          const quote = typing.end > typing.start ? utf8Slice(text, typing.start, typing.end).trim() : ''
          return { ids: [shapeId(typing.editing)], ...(quote ? { quote } : {}), label: label(typing.editing) }
        }
        const ids = info.selection.filter((id) => nodePath(info.layers, id)).slice(0, 100)
        if (ids.length) return { ids: ids.map(shapeId), label: label(ids[0]) }
        return askPlace()
      },
      onActivate: (thread) => goToThread(thread.anchor),
    }),
    [askPlace, goToThread, pointToAnchor, t],
  )
  /** Moves the view `dx` screen pixels right, keeping the zoom (a pin's thread gets room beside it). */
  const scrollCanvas = useCallback((dx: number) => {
    const view = canvas.current?.view()
    if (view) canvas.current?.panTo(view.x + dx / view.zoom, view.y)
  }, [])
  /** New Comment from the canvas menu: at `at` (nothing selected), or on what is selected. */
  const newComment = useCallback((at: Point | null) => {
    commentAt.current = at
    void runNow.current('comment.add')
  }, [])
  const frameKeys = useMemo<KitFrameKey[]>(() => (canComment ? [{ key: NEW_COMMENT_KEY, run: () => void runNow.current('comment.add') }] : []), [canComment])

  /** Gives `key` to the active tool, which takes it now (`toolKeys`), and shows its answer. */
  const toTool = (key: string, mods: { shift: boolean; alt: boolean; command?: boolean }) => {
    const zoom = canvas.current?.view()?.zoom ?? 1
    void session.tool('toolKey', [key, JSON.stringify({ shift: mods.shift, alt: mods.alt, command: mods.command === true, control: false, space: false }), zoom], true).then(() => tools.refresh())
  }
  const singleKeys = useMemo(() => singleKeyCommands(commands.filter((command) => !isHiddenEverywhere(command.id))), [commands])
  const isolationPath = state?.isolation != null ? (nodePath(state.layers, state.isolation)?.names ?? []) : null
  const exitIsolation = () => void editor.run('object.exitIsolation', {}).then(() => workspace()?.focus({ preventScroll: true }))

  const kitCommand = useCallback(
    (command: string) => {
      if (command.startsWith(EFFECT_ROW)) return dialogs.effectRow(command)
      if (windowTab(command)) return windowNow.current(command)
      if (command === HELP_PALETTE || command === HELP_SHORTCUTS) return dialogs.invoke(command)
      if (command === HELP_ABOUT) return setHelp('about')
      if (command === FILE_NEW) return dialogs.newDocument()
      if (command === FILE_OPEN) return fileIo.current?.open()
      if (command === FILE_SAVE) return fileIo.current?.save()
      if (command === FILE_SETUP) return dialogs.documentSetup()
      const row = viewRowOf(command)
      if (row) return isToggle(row) ? viewNow.current.toggle(row) : zoomNow.current(row)
    },
    [dialogs],
  )

  const lastName = lastEffect ? withoutEllipsis(phrase(lastEffect.label)) : null
  // The list of keyboard shortcuts (the frame's, from the commands' keys) with the tools' letters
  // and the keys of Kition's own rows.
  const toolList = tools.tools
  const shortcutRows = useMemo<KitShortcutRow[]>(() => {
    const byKey = new Map<string, string[]>()
    for (const tool of toolList ?? []) if (tool.shortcut && !HIDDEN.has(tool.id)) byKey.set(tool.shortcut, [...(byKey.get(tool.shortcut) ?? []), phrase(tool.label)])
    return [
      ...[...byKey].map(([key, labels]) => ({ group: t('help.tools'), label: labels.join(', '), keys: [key] })),
      { group: phrase('File'), label: withoutEllipsis(t('dialog.documentSetupMenu')), keys: [DOCUMENT_SETUP_KEY] },
      { group: phrase('Effect'), label: t('effect.lastDialogPlain'), keys: ['Cmd+Alt+Shift+E'] },
      { group: phrase('Edit'), label: t('comment.new'), keys: [NEW_COMMENT_KEY] },
    ]
  }, [toolList, phrase, t])
  // Home first (its own ribbon; a drop-down panel in Menus), then the engine's menus (without the
  // rows `menus/hidden.ts` leaves out, each "…" row opening its dialog), File starting with
  // Kition's own New…, Document Setup… and Export…, Effect made from the effect catalogue, and Help.
  // The File menu (KitCommon CM-S1): Place…, Save a Copy…, Export…, Print… and
  // Properties… in the shared order, with Kition's own rows (New…, Open…, Save, Document Setup…,
  // Document Color Mode) in the fourth group; the rows that pick or write files go through the host.
  const fileRows = useMemo<FileMenuRow[]>(
    () => [
      { label: t('dialog.newDocumentMenu'), command: FILE_NEW },
      ...(abilities.open ? [{ label: t('file.openMenu'), command: FILE_OPEN }] : []),
      ...(abilities.edit ? [{ label: native ? t('file.saveMenu') : t('file.saveNativeMenu'), command: FILE_SAVE }] : []),
      { label: t('dialog.documentSetupMenu'), command: FILE_SETUP, shortcut: DOCUMENT_SETUP_KEY },
      ...(commands.some((command) => command.id === 'file.documentColorMode') ? [{ label: phrase('Document Color Mode'), rows: [{ label: phrase('Document Color Mode'), command: 'file.documentColorMode' }] }] : []),
    ],
    [t, phrase, commands, abilities.open, abilities.edit, native],
  )
  const fileCommand = useCallback(
    (command: string) => {
      if (command === 'file.place') return abilities.pick && abilities.edit ? fileIo.current?.place() : undefined
      return dialogs.invoke(command)
    },
    [dialogs, abilities.pick, abilities.edit],
  )
  const tabs = useMemo<FrameTab[]>(() => {
    const engineTabs = commandMenuTabs(commands, {
      order: MENU_ORDER,
      phrase,
      view: VIEW_MENUS,
      hidden: isHiddenRow,
      onCommand: dialogs.invoke,
      onKitCommand: kitCommand,
    })
    const files = fileTab(editor, { own: fileRows, onCommand: fileCommand, onKitCommand: kitCommand })
    const effectMenu = effectRows(effects, lastName, {
      applyLast: (name) => (name ? t('effect.applyLast', { name }) : t('effect.applyLastPlain')),
      lastDialog: (name) => (name ? t('effect.lastDialog', { name }) : t('effect.lastDialogPlain')),
    })
    // Window lists the panels first (their check marks: shown with their tab in front), then Pathfinder's rows.
    const panelRows = windowRows().map((row) => ({ ...row, label: phrase(row.label) }))
    const withEffects = engineTabs.map((tab) => {
      if (tab.id === 'File') return files
      if (tab.id === 'Effect' && tab.menu) return { ...tab, menu: { ...tab.menu, rows: [...effectMenu.slice(0, 2), ...tab.menu.rows, ...effectMenu.slice(2)] as MenuRow[] } }
      // View lists its own toggles and zooms among the engine's view commands, with check marks.
      if (tab.id === 'View' && tab.menu)
        return { ...tab, menu: { ...tab.menu, rows: viewRows(tab.menu.rows).filter(({ command }) => {
          const own = viewRowOf(command)
          return !readOnly || (own ? !isToggle(own) || VIEWER_TOGGLES.has(own) : VIEWER_COMMANDS.has(command))
        }), checked: (command: string) => viewChecked(command, viewNow.current.toggles, viewNow.current.engine) } }
      if (tab.id === 'Window' && tab.menu) return { ...tab, menu: { ...tab.menu, rows: [...panelRows, ...tab.menu.rows] as MenuRow[], checked: (command: string) => windowShown(shownNow.current, command, (group) => dock.current?.activeTab(group) ?? null) } }
      return tab
    })
    const helpRows: MenuRow[] = [
      { path: ['Help'], label: t('commandPalette'), command: HELP_PALETTE },
      { path: ['Help'], label: t('keyboardShortcuts'), command: HELP_SHORTCUTS },
      { path: ['Help'], label: t('help.aboutMenu'), command: HELP_ABOUT },
    ]
    return [
      { id: 'home', label: t('homeTab'), ribbon: <HomeTab /> },
      ...withEffects,
      { id: 'Help', label: phrase('Help'), view: true, menu: { rows: helpRows, onKitCommand: kitCommand } },
    ]
  }, [commands, phrase, t, dialogs, kitCommand, effects, lastName, shown, view.toggles, view.engine, editor, fileRows, fileCommand, readOnly])
  const exportOptions = useVectorExport(editor, state, active)
  const [findId, setFindId] = useState<number | null>(null)
  const inspectedNode = readOnly && state?.selection.length === 1 ? nodePath(state.layers, state.selection[0])?.node : null
  const matchBounds = (findId !== null && state ? nodePath(state.layers, findId)?.node.bounds : null) ?? (readOnly ? bounds : null)
  const canvasView = canvas.current?.view()

  return (
    <KitEditorProvider editor={frameEditor} tools={readOnly ? null : tools}>
      <ArtboardNavProvider value={nav}>
      <DialogsProvider value={dialogs}>
        <ColorPickerProvider>
        <EditorFrame
          // An edit saves itself a moment later (KitCommon CM-S11): the top bar says Saved, and Save
          // shows only while an edit waits. Only where the engine says that the file may be written with
          // nobody asking: not over a file of another format, whatever its name, and not while a
          // pattern is edited, whose tile the file would leave out.
          autosave={!readOnly && state?.canAutosave === true}
          tabs={tabs}
          defaultTab="home"
          canvas={canvas}
          zoom={state ? zoom : null}
          // Fit (the status bar's menu, Cmd+0) fits the active artboard; Fit All is View's and Cmd+Alt+0.
          onFit={() => zoomNow.current('fitArtboard')}
          zoomControl={{ min: ZOOM_MIN, sliderMin: 0.05, max: ZOOM_MAX, onActualSize: () => zoomNow.current('actualSize'), testIds: { value: 'vector-zoom-value', in: 'vector-zoom-in', out: 'vector-zoom-out' } }}
          exportOptions={exportOptions}
          commentOptions={commentOptions}
          frameKeys={frameKeys}
          saveCopy={readOnly ? false : { extension: 'kvector' }}
          findOptions={{ onMatch: (match) => setFindId(typeof match?.id === 'number' ? match.id : null) }}
          ownKeys={manifest.ui.keys}
          shortcuts={readOnly ? [] : shortcutRows}
          hiddenCommands={isHiddenEverywhere}
          onKeyDown={(event) => {
            // An input method's keys are its own while it composes.
            if (event.key === 'Process' || (event as { nativeEvent?: KeyboardEvent }).nativeEvent?.isComposing) return false
            const plain = !event.metaKey && !event.ctrlKey && !event.altKey && !event.shiftKey
            // Escape a busy tool did not take deselects (which also ends a pen path, as the path being
            // drawn is the one selected), then leaves isolation mode; taken (default prevented) only
            // then, so in Focus an Escape with nothing to cancel still leaves Focus (KitPointer 4.4).
            if (event.key === 'Escape') {
              if (!plain || !state) return false
              if (state.selection.length) void editor.run('edit.deselectAll', {})
              else if (state.isolation !== null) exitIsolation()
              else return false
              return true
            }
            // The View menu's own keys (Cmd+Y Outline, Cmd+U Smart Guides, Cmd+R rulers…).
            const viewToggle = viewKey(event)
            if (viewToggle) {
              if (!readOnly || VIEWER_TOGGLES.has(viewToggle)) view.toggle(viewToggle)
              return true
            }
            // The canvas's own keys (`canvas/keys.ts`): what the tool takes now, the arrows, the
            // single-key commands, actual size and fitting the artboards, ending typed text.
            const own = state
              ? canvasKey(event, {
                  toolKeys: state.toolKeys,
                  editingText: tools.wantsText,
                  selection: state.selection.length > 0,
                  singleKeys,
                  toolLetter: (key, shift) => tools.toolForKey(key, shift) !== null,
                })
              : null
            if (readOnly && own?.kind !== 'zoom') return false
            if (own) {
              switch (own.kind) {
                case 'tool':
                  toTool(own.key, { shift: event.shiftKey, alt: event.altKey })
                  break
                case 'endText':
                  toTool('Escape', { shift: false, alt: false })
                  break
                case 'textKey':
                  toTool(own.key, { shift: event.shiftKey, alt: event.altKey, command: true })
                  break
                case 'nudge':
                  void editor.run('object.nudge', { dx: own.dx, dy: own.dy, big: own.big, copy: own.copy })
                  break
                case 'command':
                  if (!host.readOnly) void editor.run(own.id, {})
                  break
                case 'pickTool':
                  tools.select(own.id)
                  break
                case 'zoom': {
                  // Cmd+0 fits the active artboard, Cmd+Alt+0 everything.
                  zoomView(own.to === 'actual' ? 'actualSize' : own.to === 'all' ? 'fitAll' : 'fitArtboard')
                  break
                }
              }
              return true
            }
            // Enter with a Selection or transform tool opens its dialog on the selection (Move…, Rotate…).
            if (plain && event.key === 'Enter' && state?.selection.length && !tools.wantsText && !host.readOnly) {
              const command = TOOL_DIALOGS[tools.active ?? '']
              if (command && dialogs.open(command)) return true
            }
            if (plain) return false
            if (shortcutMatches(PLACE_KEY, event) && abilities.pick && abilities.edit) {
              fileIo.current?.place()
              return true
            }
            if (shortcutMatches(SAVE_COPY_KEY, event)) {
              void editor.run('file.saveCopy')
              return true
            }
            // Kition's own rows' shortcuts: Document Setup…, Apply Last Effect, Last Effect….
            if (shortcutMatches(DOCUMENT_SETUP_KEY, event)) {
              dialogs.documentSetup()
              return true
            }
            if (shortcutMatches('Cmd+Shift+E', event)) {
              dialogs.effectRow(APPLY_LAST)
              return true
            }
            if (shortcutMatches('Cmd+Alt+Shift+E', event)) {
              dialogs.effectRow(LAST_DIALOG)
              return true
            }
            // A command's shortcut opens its dialog as its menu row does (Move…'s Cmd+Shift+M).
            const command = commandForShortcut(
              commands.filter((item) => !isHiddenEverywhere(item.id)),
              event,
            )
            if (command && dialogs.asks(command.id)) {
              dialogs.open(command.id)
              return true
            }
            return false
          }}
          status={
            <span data-testid="vector-status">
              {viewer.reading ?? inspectedNode?.name ?? (tools.status ? phrase(tools.status) : state ? t(state.artboards.length === 1 ? 'summaryOne' : 'summary', { objects: state.objects, artboards: state.artboards.length }) : '')}
            </span>
          }
          statusEnd={
            <span className="vector-status-end">
              {readOnly && state ? <ViewerToolPicker choice={viewer.choice} choose={viewer.choose} /> : null}
              {bounds ? (
                <span className="tabular-nums" data-testid="vector-selection-size">
                  {t('size', { width: round(bounds.width), height: round(bounds.height) })}
                </span>
              ) : null}
              {state ? <ArtboardNavigator info={state} /> : null}
            </span>
          }
          rail={readOnly ? null :
            <div className="vector-rail">
              <VectorToolRail hidden={HIDDEN_TOOLS} onView={(to) => zoomNow.current(to)} />
              {state ? <Proxies info={state} readOnly={host.readOnly === true} /> : null}
            </div>
          }
          options={state && !readOnly ? <ControlBar info={state} /> : null}
          panels={
            state && !readOnly ? (
              <RevealPanel.Provider value={revealPanel}>
                <VectorDock info={state} shown={shown} dock={dock} />
              </RevealPanel.Provider>
            ) : null
          }
        >
          <div className="kui-row vector-canvas-area" ref={region} data-rulers={view.toggles.rulers && state ? true : undefined}>
            {view.toggles.rulers && state ? (
              <>
                <div className="vector-ruler-corner" />
                <Ruler axis="x" canvas={canvas} area={region} tick={viewTick} origin={state.origin} unit={state.units} label={t('view.rulerTop')} onGuide={readOnly ? undefined : onRulerGuide} />
                <Ruler axis="y" canvas={canvas} area={region} tick={viewTick} origin={state.origin} unit={state.units} label={t('view.rulerLeft')} onGuide={readOnly ? undefined : onRulerGuide} />
              </>
            ) : null}
            <KitDocumentCanvas
              canvas={canvas}
              viewMemory={viewMemory}
              framed={false}
              initialArea={initialArea}
              tool={readOnly ? viewer.tool : undefined}
              decorate={readOnly ? viewer.decorate : undefined}
              decorateUnder={underArt}
              animated={typeEditing.collapsed}
              onView={(canvasView) => {
                setZoom(canvasView.zoom)
                setViewTick((tick) => tick + 1)
                view.onView(canvasView)
              }}
            >
              {doc && state && (host.init.capabilities.includes('presence') || host.init.capabilities.includes('lease') || host.historyAuthors) ? (
                <DrawingCollaboration doc={doc} tick={state} view={canvas.current?.view() ?? null} origin={state.origin} />
              ) : null}
              {matchBounds && canvasView && origin ? (
                <div className="vector-find-match" aria-hidden="true" style={{
                  left: (matchBounds.x - origin[0] - canvasView.x) * canvasView.zoom,
                  top: (matchBounds.y - origin[1] - canvasView.y) * canvasView.zoom,
                  width: matchBounds.width * canvasView.zoom,
                  height: matchBounds.height * canvasView.zoom,
                }} />
              ) : null}
              {state ? <CommentPins info={state} view={viewTick >= 0 ? (canvas.current?.view() ?? null) : null} place={placeRequest} scroll={scrollCanvas} /> : null}
              {isolationPath ? <IsolationBar path={isolationPath} onExit={exitIsolation} /> : null}
              <BusyIndicator busy={busy} t={t} />
              {session.info ? (
                <CanvasScrollbars
                  view={viewTick >= 0 ? (canvas.current?.view() ?? null) : null}
                  width={session.info.width}
                  height={session.info.height}
                  canvas={canvas}
                  labels={{ horizontal: t('view.scrollHorizontal'), vertical: t('view.scrollVertical') }}
                />
              ) : null}
            </KitDocumentCanvas>
          </div>
          <CanvasMenu
            at={menuAt}
            rows={menuRows}
            onChoose={(row) => {
              setMenuAt(null)
              if (row.command === 'comment.add') {
                // With nothing selected and no type edited, the thread goes where the menu was opened.
                const info = stateNow.current
                const view = canvas.current?.view()
                const area = region.current?.querySelector('[data-testid="kit-canvas-surface"]')?.getBoundingClientRect()
                const blank = info && !info.selection.length && info.typing.editing === null
                newComment(blank && menuAt && view && area ? { x: view.x + (menuAt.x - area.left) / view.zoom + info.origin[0], y: view.y + (menuAt.y - area.top) / view.zoom + info.origin[1] } : null)
              } else if (row.params) void editor.run(row.command, row.params)
              else dialogs.invoke(row.command)
            }}
            onClose={() => setMenuAt(null)}
          />
          <VectorDialogs api={dialogApi} info={state} effects={effects} onEffectApplied={setLastEffect} />
          {state ? <VectorFileIo api={fileIo} native={native} area={region} canvas={canvas} origin={state.origin} busy={busy} editing={() => typingNow.current} selection={() => stateNow.current?.selectionBounds ?? null} /> : null}
          {help ? <HelpDialog topic={help} version={manifest.version} onClose={() => setHelp(null)} /> : null}
          <ColorPickerOutlet />
          <StopPicker api={stopPicker} />
        </EditorFrame>
        </ColorPickerProvider>
      </DialogsProvider>
      </ArtboardNavProvider>
    </KitEditorProvider>
  )
}

/**
 * The Fill and Stroke proxies at the foot of the rail, Tessera's
 * PaintPair: each shows its paint as it is (a colour, a gradient's ramp, None's slash, a pattern's
 * mark, a mixed selection's "?"); a click brings one to the front (what the swatches and the colour
 * fields paint), a double-click opens the Color Picker on it; Swap and Default at the pair's corners,
 * None below it.
 */
function Proxies({ info, readOnly }: { info: VectorInfo; readOnly: boolean }) {
  const { run, t } = useKitEditor()
  const proxies = useProxies(info)
  const picker = usePaintPicker()
  const side = info.paint.fillActive === false ? 'stroke' : 'fill'
  return (
    <div className="vector-proxies">
      <PaintPair
        fill={paintSample(paintView(proxies?.fill, proxies?.fillMixed === true))}
        stroke={paintSample(paintView(proxies?.stroke, proxies?.strokeMixed === true))}
        active={side}
        onActiveChange={(to) => void run('paint.toggleActive', { fill: to === 'fill' })}
        // Only a double-click opens the Color Picker: a click on the paint in front keeps it there.
        openOn="double-click"
        onOpen={(which) => {
          if (!readOnly) picker(which, which === 'fill' ? proxies?.fill : proxies?.stroke)
        }}
        // Read-only: Swap and Default stay at their corners, disabled.
        swapDisabled={readOnly}
        defaultDisabled={readOnly}
        onSwap={() => void run('paint.swap', {})}
        onDefault={() => void run('paint.default', {})}
        labels={{ fill: t('fill'), stroke: t('stroke'), swap: t('swapColors'), default: t('defaultColors') }}
        size={40}
        testId="vector-proxy"
      />
      <IconButton icon={Ban} label={t('noneColor')} size="3xs" disabled={readOnly} onClick={() => void run('paint.none', {})} data-testid="vector-proxy-none" />
    </div>
  )
}
