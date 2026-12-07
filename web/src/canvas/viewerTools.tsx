import { useLayoutEffect, useMemo, useState } from 'react'
import { HAND_TOOL, Select, useKitEditor, useUi, type KitEditor, type KitPointer, type KitTool, type RasterDecoration } from '@kition/sdk/editor'
import { fromPixels, unitAbbreviation } from '../dialogs/units'
import { VECTOR_ZOOM_TOOL } from './zoomTool'

const LABELS = { selection: 'Selection Tool', hand: 'Hand Tool', zoom: 'Zoom Tool', measure: 'Measure Tool' } as const
type Choice = keyof typeof LABELS
type Line = { x: number; y: number; dx: number; dy: number }

/** The viewer uses the drawing's hit test. A drag only moves the viewport or measures a distance. */
export function useViewerTools(editor: KitEditor, units: string) {
  const [choice, choose] = useState<Choice>('selection')
  const [line, setLine] = useState<Line | null>(null)
  const { session, run } = editor
  const { doc, inOrder } = session
  const tool = useMemo<KitTool>(() => {
    if (choice === 'hand') return HAND_TOOL
    if (choice === 'zoom') return VECTOR_ZOOM_TOOL
    if (choice === 'measure') return {
      id: 'measure', cursor: 'crosshair',
      begin(start) {
        const measure = (p: KitPointer) => {
          let dx = p.x - start.x
          let dy = p.y - start.y
          if (p.shift) {
            const angle = Math.round(Math.atan2(dy, dx) / (Math.PI / 4)) * Math.PI / 4
            const distance = Math.hypot(dx, dy)
            dx = distance * Math.cos(angle)
            dy = distance * Math.sin(angle)
          }
          setLine({ x: start.x, y: start.y, dx, dy })
        }
        setLine(null)
        return { move: measure, end: measure, cancel: () => setLine(null) }
      },
    }
    return {
      id: 'selection', cursor: 'default',
      begin(start, context) {
        const pan = HAND_TOOL.begin(start, context)
        let dragged = false
        return {
          move(p, ctx) {
            dragged ||= Math.hypot(p.clientX - start.clientX, p.clientY - start.clientY) > 4
            if (dragged) pan?.move?.(p, ctx)
          },
          end(p, { viewport }) {
            if (dragged || !doc) return
            void inOrder(async () => {
              const hit = JSON.parse(await doc.invoke<string>('collaborationHit', p.x, p.y, viewport.view.zoom))
              if (typeof hit.node === 'number') {
                await run(p.shift ? 'select.toggle' : 'select.set', { ids: [hit.node] }, { inOrder: true })
              } else if (!p.shift) await run('edit.deselectAll', {}, { inOrder: true })
            }).catch(error => editor.report?.(editor.t('error.title'), error))
          },
        }
      },
    }
  }, [choice, doc, inOrder, run, editor.report, editor.t])
  const measuring = choice === 'measure' ? line : null
  const decorate = useMemo<RasterDecoration | null>(() => measuring && ((ctx, toScreen) => {
    const { x, y, dx, dy } = measuring
    const a = toScreen(x, y)
    const b = toScreen(x + dx, y + dy)
    ctx.save()
    ctx.strokeStyle = getComputedStyle(document.documentElement).getPropertyValue('--kit-primary')
    ctx.beginPath()
    ctx.moveTo(a.x, a.y)
    ctx.lineTo(b.x, b.y)
    ctx.stroke()
    ctx.restore()
  }), [measuring])
  const length = (n: number) => `${fromPixels(n, units)} ${unitAbbreviation(units)}`
  const reading = measuring && `D: ${length(Math.hypot(measuring.dx, measuring.dy))} · ${(-Math.atan2(measuring.dy, measuring.dx) * 180 / Math.PI).toFixed(1)}° · Δx ${length(measuring.dx)} · Δy ${length(measuring.dy)}`
  return { tool, choice, choose, decorate, reading }
}

export function ViewerToolPicker({ choice, choose }: Pick<ReturnType<typeof useViewerTools>, 'choice' | 'choose'>) {
  const { phrase, t } = useKitEditor()
  const ui = useUi()
  const allowed = (Object.keys(LABELS) as Choice[]).filter(id => !ui.state(`tool:${id}`).denied)
  const fallback = allowed[0] ?? 'hand'
  useLayoutEffect(() => {
    if (ui.state(`tool:${choice}`).denied) choose(fallback)
  }, [choice, choose, fallback, ui])
  if (!allowed.length) return null
  return <Select size="2xs" aria-label={t('help.tools')} data-testid="vector-viewer-tool" value={choice} onChange={event => choose(event.target.value as Choice)}>
    {Object.entries(LABELS).filter(([id]) => !ui.state(`tool:${id}`).hidden).map(([id, label]) =>
      <option key={id} value={id} disabled={ui.state(`tool:${id}`).disabled}>{phrase(label)}</option>,
    )}
  </Select>
}
