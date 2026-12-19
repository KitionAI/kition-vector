import { useEffect, useLayoutEffect, useRef } from 'react'
import { KitRpcError } from '@kition/sdk/protocol'
import { kitLeases, withObjectLease, type HostConnection, type KitEngine, type KitPresence, type useKitEditor } from '@kition/sdk/editor'

export type Box = [number, number, number, number]
type Row = { local: number; id: string; parent: string; container: boolean; layer: boolean; text: boolean; bounds: Box | null }
export type Scene = {
  nodes: Row[]
  /** Each artboard: its KDM state id, its `artboard:<n>` id (how the artboard commands name it), bounds and art. */
  boards: { id: string; artboard: string; bounds: Box; art: number[] }[]
  threads: { id: string; frames: number[] }[]
  /** The Artboard tool's options: `active` is the active artboard's id (`artboard:<n>`; null: the first). */
  artboard: { active: string | null; moveArt: boolean; scaleArt: boolean }
  subjects: number[]
  clipboardBoard: boolean
  toolOptions: { size?: number; diameter?: number }
  presence: KitPresence
  activeLayer: number | null
  layerRows: number[]
  tool: string
}
type Scope = { type: 'object'; page: string; id: string } | { type: 'page'; page: string }

export async function sceneOf(doc: KitEngine): Promise<Scene> {
  return JSON.parse(await doc.invoke<string>('collaborationScene'))
}

export function scopeOf(key: string): Scope | null {
  if (!key.startsWith('{')) return null
  try {
    const s = JSON.parse(key)
    if (typeof s.page === 'string' && (s.type === 'page' || (s.type === 'object' && typeof s.id === 'string'))) return s
  } catch { /* Other kit scopes have no drawing geometry. */ }
  return null
}
const page = (page: string): Scope => ({ type: 'page', page })
const object = (page: string, id: string): Scope => ({ type: 'object', page, id })
const boardList = 'drawing.artboards'

function intersects(a: Scope, key: string) {
  if (key === '*') return true
  const b = scopeOf(key)
  if (!b) return false
  if (a.type === 'object' && b.type === 'object') return a.id === b.id
  return a.page === b.page
}

function nodeScopes(scene: Scene, rows: Row[], order: boolean) {
  const scopes: Scope[] = []
  function contents(row: Row) {
    if (!row.container) return
    scopes.push(page(row.id))
    for (const child of scene.nodes.filter(n => n.parent === row.id && n.container)) contents(child)
  }
  for (const row of rows) {
    scopes.push(object(row.parent, row.id))
    if (order) scopes.push(page(row.parent))
    contents(row)
  }
  return scopes
}

type Params = Record<string, unknown>
/**
 * An object or a layer as the scene numbers it: an agent's step names it by its typed id
 * (`shape:<n>`, `layer:<n>`, the number the editor's commands take); an artboard's `artboard:<n>`
 * stays as the artboard commands name it.
 */
const sceneId = (id: unknown) => (typeof id === 'string' && /^(shape|layer):\d+$/.test(id) ? Number(id.slice(id.indexOf(':') + 1)) : id)
type Agent = Parameters<KitEngine['execute']>[3]
function commandScopes(scene: Scene, command: string, params: Params, agent?: Agent): Scope[] {
  if (scene.clipboardBoard && command.startsWith('edit.paste')) return [page(boardList)]
  if (command === 'path.add') return []
  if (command === 'path.freehand' || command === 'brush.freehand') {
    const id = (params.extend as {id?: number} | undefined)?.id
    return nodeScopes(scene, scene.nodes.filter(n => n.local === id), false)
  }
  if (/^shape\.|^(text\.(add|editRange)|symbol\.place|file\.place|edit\.(duplicate|paste|pasteInFront|pasteInBack|undo|redo))$/.test(command)) return []
  const saved = agent?.state.state ? JSON.parse(agent.state.state) : null
  const selection: unknown[] = agent?.set?.on ?? saved?.selection?.objects ?? scene.presence.selection
  const named = [params.ids, params.id, params.source, params.parent, params.before].flat().filter(id => id != null).map(sceneId)
  const active = saved?.currentLayer ?? scene.activeLayer
  const highlighted: unknown[] = saved?.layerRows ?? scene.layerRows
  const base = named.length ? named : command.startsWith('layer.') ? highlighted.length ? highlighted : [active] : selection
  const subjects = agent?.set?.on?.length ? agent.set.on : saved?.selection?.targetObject ? [saved.selection.targetObject] : saved?.selection?.objects ?? scene.subjects
  const targets = !named.length && /^(appearance|transparency|effect)\./.test(command) ? subjects : base
  const rows = scene.nodes.filter(n => targets.includes(n.id) || targets.includes(n.local) || targets.includes(String(n.local)))
  if (command === 'command.batch' && Array.isArray(params.commands)) {
    return params.commands.flatMap((s: { command: string; params?: Params }) => commandScopes(scene, s.command, s.params ?? {}, agent))
  }
  if (command.startsWith('artboard.') || (scene.tool === 'artboard' && ['edit.cut', 'edit.delete'].includes(command))) {
    const board = typeof params.id === 'string' ? scene.boards.find(b => b.artboard === params.id) : activeBoard(scene)
    const structural = params.copy === true || /\.(new|duplicate|rearrange|reorder|convertToArtboards|cut|delete)$/.test(command)
    const scopes: Scope[] = structural ? [page(boardList)] : []
    if (board && command !== 'artboard.new') scopes.push(object(boardList, board.id))
    const movingArt = (command === 'artboard.rearrange' && params.moveArtwork !== false) ||
      (['artboard.move', 'artboard.setProps'].includes(command) && params.moveArt === true && !params.copy) ||
      (command.endsWith('.cut') && (params.art ?? scene.artboard.moveArt))
    if (movingArt) {
      const art = command === 'artboard.rearrange' ? scene.boards.flatMap(b => b.art) : board?.art ?? []
      scopes.push(...nodeScopes(scene, scene.nodes.filter(n => art.includes(n.local)), false))
    }
    return scopes
  }
  const currentLayer = scene.nodes.find(n => n.local === active)
  if (command === 'layer.new') return [page(params.top ? 'drawing' : currentLayer?.parent ?? 'drawing')]
  if (command === 'layer.newSublayer') {
    let parent = rows.at(-1) ?? currentLayer
    while (parent && !parent.layer) {
      const id = parent.parent
      parent = scene.nodes.find(n => n.id === id)
    }
    return [page(parent?.id ?? 'drawing')]
  }
  const order = /^(arrange\.|layer\.(move|delete|merge|flatten|reverse|duplicate|collectInNew|releaseToLayers)|object\.reorder|text\.thread\.)/.test(command)
  if (command === 'layer.flatten') return nodeScopes(scene, scene.nodes.filter(n => n.parent === 'drawing'), true)
  if (['layer.hideOthers', 'layer.lockOthers', 'layer.outlineOthers', 'layer.showAll', 'layer.previewAll', 'layer.unlockAll'].includes(command)) {
    return nodeScopes(scene, scene.nodes.filter(n => n.layer), false)
  }
  const scopes = nodeScopes(scene, rows, order)
  if (command === 'arrange.sendToCurrentLayer' && currentLayer) scopes.push(page(currentLayer.id))
  if (command === 'layer.move') {
    const dest = scene.nodes.find(n => n.local === params.to)
    if (dest) {
      const beside = params.place === 'above' || params.place === 'below'
      const inside = !beside || (dest.parent === 'drawing' && rows.some(n => !n.layer))
      scopes.push(page(inside ? dest.id : dest.parent))
    }
  }
  return scopes
}

// The development host compares page scope strings by equality. Resolve a known page/member
// collision here too. The host still arbitrates requests from different tabs racing to acquire.
type Release = () => Promise<void>
type Grant = { users: number; ready: Promise<void>; close: () => void; finished: Promise<void> }
const grants = new WeakMap<HostConnection, Map<string, Grant>>()

// The SDK releases on callback return. A command made during a drag shares that grant
// until the last local user finishes, including when both requested it in the same tick.
async function reserve(host: HostConnection, scope: Scope, command: string): Promise<Release> {
  const key = JSON.stringify(scope)
  let held = grants.get(host)
  if (!held) grants.set(host, held = new Map())
  let grant = held.get(key)
  if (!grant) {
    const entered = latch(), done = latch()
    const blocking = kitLeases(host).list().find(l => !l.holder.self && intersects(scope, l.scope))
    const finished = withObjectLease(host, blocking?.scope ?? key, async () => {
      entered.resolve()
      await done.promise
    }).then(outcome => {
      if (!outcome.granted) throw new KitRpcError(-32000, (outcome.holder?.name ?? 'Another editor') + ' is editing this object',
        { reason: outcome.reason, holder: outcome.holder, command, scope: key })
    })
    grant = { users: 0, ready: Promise.race([entered.promise, finished]), close: done.resolve, finished }
    held.set(key, grant)
  }
  const mine = grant
  mine.users++
  try {
    await mine.ready
  } catch (error) {
    if (held.get(key) === mine) held.delete(key)
    throw error
  }
  return async () => {
    if (--mine.users === 0) {
      held.delete(key)
      mine.close()
      await mine.finished
    }
  }
}

async function reserveAll(host: HostConnection, scopes: Scope[], command: string): Promise<Release> {
  const releases: Release[] = []
  const drop = async () => { for (const release of releases.splice(0).reverse()) await release() }
  try {
    for (const scope of new Map(scopes.map(s => [JSON.stringify(s), s])).values()) releases.push(await reserve(host, scope, command))
    return drop
  } catch (error) {
    await drop()
    throw error
  }
}

async function guarded<T>(host: HostConnection, scopes: Scope[], edit: () => Promise<T>, command: string): Promise<T> {
  const release = await reserveAll(host, scopes, command)
  try { return await edit() } finally { await release() }
}

function latch() {
  let resolve!: () => void
  const promise = new Promise<void>(r => { resolve = r })
  return { promise, resolve }
}

const previewTokens = new WeakMap<Params, number>()
let nextToken = 0

/** A panel or dialog preview keeps its leases and its uncommitted engine interaction across
 * input updates. Going through session.run retains the usual command and permission checks. */
export function propertyEdit(editor: Pick<ReturnType<typeof useKitEditor>, 'session' | 'host'>) {
  const { session, host } = editor
  const doc = session.doc
  if (!doc || host.readOnly || !host.init.capabilities.includes('lease')) return null
  const token = ++nextToken
  let grants: Promise<Release> | null = null
  let queue = Promise.resolve()
  let shown = false
  let previous = ''
  function ordered(work: () => Promise<void>) {
    const next = queue.then(work)
    queue = next.catch(() => undefined)
    return next
  }
  async function update(command: string, params: Params) {
    const key = JSON.stringify([command, params])
    if (shown && previous === key) return
    grants ??= sceneOf(doc!).then(scene => reserveAll(host, commandScopes(scene, command, params), command))
    await grants
    const values = { ...params }
    previewTokens.set(values, token)
    try {
      const answer = await session.run(command, values)
      if (answer === null) throw new Error('The drawing refused the preview.')
      shown = true
      previous = key
    } finally { previewTokens.delete(values) }
  }
  async function end(keep: boolean) {
    try {
      if (shown) {
        await doc!.invoke('endPropertyPreview', token, keep)
        await session.tool('toolState', [0, 0, '{}', 1], true)
      }
    } finally {
      shown = false
      const acquired = grants
      grants = null
      const release = await acquired?.catch(() => null)
      await release?.()
    }
  }
  return {
    show: (command: string, params: Params) => ordered(() => update(command, params)),
    commit: (command?: string, params: Params = {}) => ordered(async () => {
      try { if (command) await update(command, params) } catch (error) { await end(false); throw error }
      await end(true)
    }),
    cancel: () => ordered(() => end(false)),
  }
}

const strokeCommands: Record<string, string> = { blobBrush: 'path.blob', eraser: 'path.eraseRegion', knife: 'path.knife', join: 'path.joinScrub' }
const byGeometry = new Set([...Object.values(strokeCommands), 'symbol.adjust', 'shaper.select', 'shaper.scribble', 'object.liquify'])
async function pickedRows(doc: KitEngine, scene: Scene, command: string, params: Params, targets: unknown[]) {
  const selection = scene.nodes.filter(n => targets.includes(n.id) || targets.includes(n.local) || targets.includes(String(n.local))).map(n => n.local)
  const ids: number[] = JSON.parse(await doc.invoke<string>('collaborationPicked', command, JSON.stringify(params), JSON.stringify(selection)))
  return scene.nodes.filter(n => ids.includes(n.local))
}

const newArt = /^(rectangle|roundedRectangle|ellipse|polygon|star|flare|line|arc|spiral|rectangularGrid|polarGrid|symbolSprayer)$/
const typeTool = /^(type|areaType|typeOnPath|verticalType|verticalAreaType|verticalTypeOnPath)$/

/** Install at the engine call boundary. Agent context and the ordered input queue are both
 * in place here. A draft has its own engine. Its commands never reserve the shared drawing. */
export function useDrawingLeases(host: HostConnection, doc: KitEngine | null) {
  const removedFrom = useRef<KitEngine | null>(null)
  useLayoutEffect(() => {
    if (!doc || host.readOnly || !host.init.capabilities.includes('live-editing')) return
    const liveUpdate = doc.liveUpdate.bind(doc)
    doc.liveUpdate = async request => {
      const before = doc.info.inspected?.typing as { editing?: number | null } | undefined
      const damage = await liveUpdate(request)
      const after = doc.info.inspected?.typing as { editing?: number | null } | undefined
      if (request.method === 'liveReceive' && before?.editing != null && after?.editing == null) {
        removedFrom.current = doc
      }
      return damage
    }
    return () => { doc.liveUpdate = liveUpdate; removedFrom.current = null }
  }, [doc, host])
  // The session publishes the new revision on refresh. Deliver the notice after that
  // update so hosts with one status line keep the reason the text editor closed.
  useEffect(() => {
    if (doc && removedFrom.current === doc) {
      removedFrom.current = null
      host.notify({ level: 'info', title: 'The text object you were editing was deleted.' })
    }
  })
  useLayoutEffect(() => {
    if (!doc || host.readOnly || !host.init.capabilities.includes('lease')) return
    const execute = doc.execute.bind(doc)
    const tool = doc.tool.bind(doc)
    const catalog = doc.commands().then(commands => new Set(commands.filter(c => c.mutates).map(c => c.id)))
    doc.execute = async (command, params = {}, origin, agent) => {
      const token = previewTokens.get(params)
      if (token !== undefined) {
        const value = await doc.invoke<string>('propertyPreview', token, command, JSON.stringify(params))
        await doc.refreshInfo()
        return value
      }
      const edit = () => execute(command, params, origin, agent)
      if (!(await catalog).has(command) || params.peek === true) return edit()
      const scene = await sceneOf(doc)
      const scopes = commandScopes(scene, command, params, agent)
      if (byGeometry.has(command)) {
        const saved = agent?.state.state ? JSON.parse(agent.state.state) : null
        const selection = agent?.set?.on ?? saved?.selection?.objects ?? scene.presence.selection
        scopes.push(...nodeScopes(scene, await pickedRows(doc, scene, command, params, selection), false))
      }
      return guarded(host, scopes, edit, command)
    }
    let drop: Release | null = null
    let stroke: { scene: Scene; command: string; points: number[][]; held: Set<string>; releases: Release[] } | null = null
    let refused = false
    let closed = false
    async function release() {
      const path = stroke
      stroke = null
      if (path) for (const release of path.releases.reverse()) await release()
      const held = drop
      drop = null
      await held?.()
    }
    doc.tool = async <T,>(method: Parameters<KitEngine['tool']>[0], args: unknown[] = [], settled = false, quiet = false) => {
      const call = () => tool<T>(method, args, settled, quiet)
      const noChange = () => ({ value: null as T, changed: false })
      if (method !== 'pointer') {
        if (method === 'selectTool' || (method === 'toolKey' && args[0] === 'Escape')) {
          try { return await call() } finally { await release(); refused = false }
        }
        if (method === 'toolKey' && ['Delete', 'Backspace', 'Enter', 'ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown'].includes(String(args[0])) && !drop) {
          const scene = await sceneOf(doc)
          if (typeTool.test(scene.tool)) return call()
          const scopes = scene.tool === 'artboard'
            ? commandScopes(scene, args[0] === 'Delete' || args[0] === 'Backspace' ? 'artboard.delete' : 'artboard.move', { id: activeBoard(scene)?.artboard, moveArt: scene.artboard.moveArt })
            : nodeScopes(scene, scene.nodes.filter(n => scene.presence.selection.includes(n.id)), false)
          return guarded(host, scopes, call, scene.tool)
        }
        return call()
      }
      const p = JSON.parse(String(args[0]))
      if (p.action === 'down') {
        await release()
        refused = false
        if (p.button === 'secondary') return call()
        const scene = await sceneOf(doc)
        if (newArt.test(scene.tool) && !p.mods?.command && !p.mods?.control) return call()
        const hit = JSON.parse(await doc.invoke<string>('collaborationHit', p.x, p.y, p.zoom))
        const target = scene.nodes.find(n => n.local === hit.node)
        if (typeTool.test(scene.tool) && !p.mods?.command && !p.mods?.control && (!target || target.text || scene.tool === 'type' || scene.tool === 'verticalType')) return call()
        if (strokeCommands[scene.tool]) {
          stroke = { scene, command: strokeCommands[scene.tool]!, points: [], held: new Set(), releases: [] }
        }
        const selected = scene.nodes.filter(n => scene.presence.selection.includes(n.id))
        const rows = ['pencil', 'paintbrush'].includes(scene.tool) ? scene.nodes.filter(n => n.local === hit.extend)
          : scene.tool === 'pen' && target ? [...selected, target]
          : target && !selected.some(n => n.id === target.id) ? [target] : selected
        const board = scene.boards[hit.artboard]
        const scopes = scene.tool === 'artboard'
          ? commandScopes(scene, board ? 'artboard.move' : 'artboard.new', { id: board?.artboard, copy: p.mods?.alt, moveArt: scene.artboard.moveArt || scene.artboard.scaleArt })
          : nodeScopes(scene, rows, false)
        if (!scopes.length && !stroke) return call()
        try { if (!stroke) drop = await reserveAll(host, scopes, scene.tool) }
        catch (error) {
          if (!(error instanceof KitRpcError)) throw error
          refused = true
          return noChange()
        }
        if (closed) { await release(); return noChange() }
      }
      if (refused && ['drag', 'up', 'doubleClick'].includes(p.action)) return noChange()
      if (stroke && ['down', 'drag', 'up'].includes(p.action)) {
        const hit = JSON.parse(await doc.invoke<string>('collaborationHit', p.x, p.y, p.zoom))
        stroke.points.push(hit.point)
        const scene = await sceneOf(doc)
        const rows = await pickedRows(doc, scene, stroke.command,
          { points: stroke.points, size: stroke.scene.toolOptions.size }, scene.presence.selection)
        const scopes = nodeScopes(scene, rows, false).filter(s => !stroke!.held.has(JSON.stringify(s)))
        try {
          if (scopes.length) stroke.releases.push(await reserveAll(host, scopes, stroke.command))
          for (const s of scopes) stroke.held.add(JSON.stringify(s))
        } catch (error) {
          if (!(error instanceof KitRpcError)) throw error
          refused = true
          try { if (p.action !== 'down') await tool('toolKey', ['Escape', '{}', p.zoom], true) }
          finally { await release() }
          return noChange()
        }
      }
      if (p.action === 'up') {
        try { return await call() } finally { await release() }
      }
      return call()
    }
    return () => { closed = true; void release(); doc.execute = execute; doc.tool = tool }
  }, [doc, host])
}

/** The Artboard tool's active artboard: the one its `active` id names, else the first. */
function activeBoard(scene: Scene) {
  return scene.boards.find((b) => b.artboard === scene.artboard.active) ?? scene.boards[0]
}
