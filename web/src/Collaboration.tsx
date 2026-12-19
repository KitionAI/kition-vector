import { useEffect, useState } from 'react'
import { CollaborationOverlay, useHistoryAuthors, useKitEditor, useLeases, usePresence, type CollaborationLocate, type KitEngine, type RasterView } from '@kition/sdk/editor'
import { sceneOf, scopeOf, type Box, type Scene } from './leases'

type Target = Parameters<CollaborationLocate>[0]

export function DrawingCollaboration({ doc, tick, view, origin }: { doc: KitEngine; tick: unknown; view: RasterView | null; origin: readonly number[] }) {
  const { host } = useKitEditor()
  const [scene, setScene] = useState<Scene | null>(null)
  useEffect(() => {
    let current = true
    async function readScene() {
      // A standalone native file gets its durable IDs on the first KDM state read.
      // In a viewer, the geometry query itself must leave the KDM state unchanged.
      if (host.readOnly && !doc.info.kdmState) await doc.kdmStateVersion()
      const next = await sceneOf(doc)
      if (current) setScene(next)
    }
    void readScene()
    return () => { current = false }
  }, [doc, host.readOnly, tick])
  const local = scene && { ...scene.presence, ...(view && { viewport: { ...view } }) }
  const { peers } = usePresence(host, local)
  const { leases } = useLeases()
  const authors = useHistoryAuthors(host.historyAuthors)
  const targets = peers.flatMap(p => [p.caret, p.textRange, p.textRange?.focus].filter(Boolean))
  const keys = JSON.stringify(targets)
  const [textPlaces, setTextPlaces] = useState<Map<string, Box[]>>(new Map())
  useEffect(() => {
    let current = true
    const items: Target[] = JSON.parse(keys)
    if (items.length) void doc.invoke<string>('collaborationTextPlaces', keys).then(raw => {
      const places = JSON.parse(raw)
      if (current) setTextPlaces(new Map(items.map((item, i) => [JSON.stringify(item), places[i]])))
    })
    return () => { current = false }
  }, [doc, tick, keys])
  if (!scene || !view || !(peers.length || leases.length || authors.length)) return null
  const locate: CollaborationLocate = target => {
    let boxes: Box[]
    if (typeof target === 'string') {
      const scope = scopeOf(target)
      const id = scope ? scope.type === 'page' ? scope.page : scope.id : target
      const bounds = scene.nodes.find(n => n.id === id)?.bounds ?? scene.boards.find(b => b.id === id)?.bounds
      const frames = scene.threads.find(thread => thread.id === id)?.frames ?? []
      boxes = bounds ? [bounds] : ['*', 'drawing', 'drawing.artboards'].includes(id)
        ? scene.boards.map(b => b.bounds)
        : scene.nodes.flatMap(n => frames.includes(n.local) && n.bounds ? [n.bounds] : [])
    } else boxes = textPlaces.get(JSON.stringify(target)) ?? []
    return boxes.map(([x,y,w,h]) => ({ x: (x - origin[0]! - view.x) * view.zoom, y: (y - origin[1]! - view.y) * view.zoom, width: w * view.zoom, height: Math.max(1, h * view.zoom) }))
  }
  return <CollaborationOverlay locate={locate} />
}
