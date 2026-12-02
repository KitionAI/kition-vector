import { useLayoutEffect } from 'react'
import { KitRpcError } from '@kition/sdk/protocol'
import { kitLeases, withObjectLease, type HostConnection, type KitEngine, type KitPresence } from '@kition/sdk/editor'

export type Box = [number, number, number, number]
type Row = { local: number; id: string; parent: string; container: boolean; bounds: Box | null }
export type Scene = { nodes: Row[]; boards: { id: string; bounds: Box }[]; presence: KitPresence; activeLayer: number | null; layerRows: number[]; tool: string }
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
type Agent = Parameters<KitEngine['execute']>[3]
function commandScopes(scene: Scene, command: string, params: Params, agent?: Agent) {
  if (/^shape\.|^(text\.(add|editRange)|symbol\.place|file\.place|edit\.(duplicate|paste|pasteInFront|pasteInBack|undo|redo))$/.test(command)) return []
  const saved = agent?.state.state ? JSON.parse(agent.state.state) : null
  const selection: unknown[] = agent?.set?.on ?? saved?.selection?.objects ?? scene.presence.selection
  const named = [params.ids, params.id, params.target, params.parent].flat().filter(id => id != null)
  const active = saved?.currentLayer ?? scene.activeLayer
  const highlighted: unknown[] = saved?.layerRows ?? scene.layerRows
  const base = named.length ? named : command.startsWith('layer.') ? highlighted.length ? highlighted : [active] : selection
  const rows = scene.nodes.filter(n => base.includes(n.id) || base.includes(n.local))
  if (command.startsWith('artboard.')) {
    const board = scene.boards[Number(params.index ?? 0)]
    const structural = /\.(new|duplicate|rearrange|reorder|convertToArtboards|cut|delete)$/.test(command)
    const scopes: Scope[] = structural ? [page(boardList)] : []
    if (board && command !== 'artboard.new') scopes.push(object(boardList, board.id))
    return scopes
  }
  if (command === 'layer.new') return [page('drawing')]
  if (command === 'layer.newSublayer') return [page(rows[0]?.id ?? 'drawing')]
  const order = /^(arrange\.|layer\.(move|delete|merge|flatten|reverse|duplicate|collectInNew|releaseToLayers)|object\.reorder|text\.thread\.)/.test(command)
  const scopes = nodeScopes(scene, rows, order)
  if (command === 'layer.move' && params.position === 'inside') {
    const dest = rows.find(n => n.local === params.target)
    if (dest) scopes.push(page(dest.id))
  }
  return scopes
}

// The development host compares page scope strings by equality. Resolve a known page/member
// collision here too. The host still arbitrates requests from different tabs racing to acquire.
async function guarded<T>(host: HostConnection, scopes: Scope[], edit: () => Promise<T>, command: string): Promise<T> {
  const unique = [...new Set(scopes.map(s => JSON.stringify(s)))].sort()
  async function take(index: number): Promise<T> {
    if (index === unique.length) return edit()
    const scope = unique[index]!
    const blocking = kitLeases(host).list().find(l => !l.holder.self && intersects(JSON.parse(scope), l.scope))
    let value!: T
    const outcome = await withObjectLease(host, blocking?.scope ?? scope, async () => { value = await take(index + 1) })
    if (!outcome.granted) {
      const name = outcome.holder?.name ?? 'another editor'
      throw new KitRpcError(-32000, name + ' is editing this object', { reason: outcome.reason, holder: outcome.holder, command, scope })
    }
    return value
  }
  return take(0)
}

function latch() {
  let resolve!: () => void
  const promise = new Promise<void>(r => { resolve = r })
  return { promise, resolve }
}

const newArt = /^(rectangle|roundedRectangle|ellipse|polygon|star|flare|line|arc|spiral|rectangularGrid|polarGrid|pencil|paintbrush|blobBrush|symbolSprayer)$/
const typeTool = /^(type|areaType|typeOnPath|verticalType|verticalAreaType|verticalTypeOnPath)$/

/** Install at the engine call boundary. Agent context and the ordered input queue are both
 * in place here. A draft has its own engine. Its commands never reserve the shared drawing. */
export function useDrawingLeases(host: HostConnection, doc: KitEngine | null) {
  useLayoutEffect(() => {
    if (!doc || host.readOnly || !host.init.capabilities.includes('lease')) return
    const liveUpdate = doc.liveUpdate.bind(doc)
    doc.liveUpdate = async request => {
      const before = doc.info.inspected?.typing as { editing?: number | null } | undefined
      const damage = await liveUpdate(request)
      const after = doc.info.inspected?.typing as { editing?: number | null } | undefined
      if (request.method === 'liveReceive' && before?.editing != null && after?.editing == null) {
        host.notify({ level: 'info', title: 'The text object you were editing was deleted.' })
      }
      return damage
    }
    const execute = doc.execute.bind(doc)
    const tool = doc.tool.bind(doc)
    const catalog = doc.commands().then(commands => new Set(commands.filter(c => c.mutates).map(c => c.id)))
    doc.execute = async (command, params = {}, origin, agent) => {
      const edit = () => execute(command, params, origin, agent)
      if (!(await catalog).has(command) || params.peek === true) return edit()
      const scopes = commandScopes(await sceneOf(doc), command, params, agent)
      return guarded(host, scopes, edit, command)
    }
    let end: ReturnType<typeof latch> | null = null
    let finished: Promise<void> | null = null
    let refused = false
    let closed = false
    async function release() {
      end?.resolve()
      end = null
      await finished
      finished = null
    }
    doc.tool = async <T,>(method: Parameters<KitEngine['tool']>[0], args: unknown[] = [], settled = false, quiet = false) => {
      const call = () => tool<T>(method, args, settled, quiet)
      const noChange = () => ({ value: null as T, changed: false })
      if (method !== 'pointer') {
        if (method === 'selectTool' || (method === 'toolKey' && args[0] === 'Escape')) {
          try { return await call() } finally { await release(); refused = false }
        }
        return call()
      }
      const p = JSON.parse(String(args[0]))
      if (p.action === 'down') {
        await release()
        refused = false
        if (p.button === 'secondary') return call()
        const scene = await sceneOf(doc)
        if (typeTool.test(scene.tool) || newArt.test(scene.tool)) return call()
        const hit = JSON.parse(await doc.invoke<string>('collaborationHit', p.x, p.y, p.zoom))
        const target = scene.nodes.find(n => n.local === hit.node)
        const selected = scene.nodes.filter(n => scene.presence.selection.includes(n.id))
        const rows = target && !selected.some(n => n.id === target.id) ? [target] : selected
        const board = scene.boards[hit.artboard]
        const scopes = scene.tool === 'artboard' ? [board ? object(boardList, board.id) : page(boardList)] : nodeScopes(scene, rows, false)
        if (!scopes.length) return call()
        const ready = latch(), done = latch()
        end = done
        finished = guarded(host, scopes, async () => { ready.resolve(); await done.promise }, scene.tool)
          .catch(error => { refused = true; ready.resolve(); if (!(error instanceof KitRpcError)) throw error })
        await ready.promise
        if (closed || refused) return noChange()
      }
      if (refused && ['drag', 'up', 'doubleClick'].includes(p.action)) return noChange()
      if (p.action === 'up') {
        try { return await call() } finally { await release() }
      }
      return call()
    }
    return () => { closed = true; void release(); doc.execute = execute; doc.tool = tool; doc.liveUpdate = liveUpdate }
  }, [doc, host])
}
