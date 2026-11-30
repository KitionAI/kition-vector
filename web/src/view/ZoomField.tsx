import { useRef, useState, type RefObject } from 'react'
import { Scrollbar, ZoomControl } from '@kition/tessera/ui'
import { Button, TextInput, type KitCanvasHandle, type KitCanvasView } from '@kition/sdk/editor'
import { ZOOM_MAX, ZOOM_MIN, scrollRange, typedZoom } from './model'

type Labels = { out: string; in: string; fit: string; field: string }

/**
 * The status bar's zoom, in place of the frame's: Tessera's zoom out, slider,
 * zoom in and fit, with Vector's percentage. A click on the percentage makes it a field: a typed value
 * (`150`, `150%`) zooms there on Enter or when the field is left, Escape leaves it as it was.
 */
export function ZoomField({ zoom, canvas, onFit, labels }: { zoom: number; canvas: RefObject<KitCanvasHandle | null>; onFit: () => void; labels: Labels }) {
  const [editing, setEditing] = useState<string | null>(null)
  const done = useRef(false)
  const min = 0.05
  const max = ZOOM_MAX
  const zoomTo = (value: number) => canvas.current?.zoomTo(Math.min(ZOOM_MAX, Math.max(ZOOM_MIN, value)))
  const percent = Math.round(zoom * 1000) / 10
  const commit = (text: string) => {
    if (done.current) return
    done.current = true
    setEditing(null)
    const value = typedZoom(text)
    if (value !== null) zoomTo(value)
    // The keyboard goes back to the workspace, as after any field.
    ;(document.querySelector('.kui-app') as HTMLElement | null)?.focus({ preventScroll: true })
  }
  return (
    <ZoomControl
      zoom={zoom}
      onZoom={zoomTo}
      onFit={onFit}
      min={min}
      max={max}
      labels={{ out: labels.out, in: labels.in, fit: labels.fit }}
      testId="vector-zoom"
      renderValue={(text) =>
        editing === null ? (
          <Button
            variant="ghost"
            size="2xs"
            className="kui-zoom-value vector-zoom-value"
            title={labels.field}
            aria-label={labels.field}
            data-testid="vector-zoom-value"
            onClick={() => {
              done.current = false
              setEditing(String(percent))
            }}
          >
            {text}
          </Button>
        ) : (
          <TextInput
            size="2xs"
            mode="property"
            className="vector-zoom-input"
            aria-label={labels.field}
            data-testid="vector-zoom-input"
            value={editing}
            autoFocus
            onFocus={(event) => event.currentTarget.select()}
            onChange={(event) => setEditing(event.target.value)}
            onKeyDown={(event) => {
              event.stopPropagation()
              if (event.key === 'Enter') commit(event.currentTarget.value)
              else if (event.key === 'Escape') {
                done.current = true
                setEditing(null)
                ;(document.querySelector('.kui-app') as HTMLElement | null)?.focus({ preventScroll: true })
              }
            }}
            onBlur={(event) => commit(event.currentTarget.value)}
          />
        )
      }
    />
  )
}

/**
 * The canvas's scrollbars, over its right and bottom edges while the
 * drawing's extent (`width × height` document pixels) is not all in view: the content is the extent
 * and the view together, the thumb the view.
 */
export function CanvasScrollbars({ view, width, height, canvas, labels }: { view: KitCanvasView | null; width: number; height: number; canvas: RefObject<KitCanvasHandle | null>; labels: { horizontal: string; vertical: string } }) {
  if (!view || !(view.zoom > 0)) return null
  const range = scrollRange(view, width, height)
  return (
    <>
      {range.y ? (
        <div className="vector-scroll vector-scroll-y" data-testid="vector-scroll-y">
          <Scrollbar label={labels.vertical} orientation="vertical" value={range.y.value} max={range.y.max} page={range.y.page} onChange={(value) => canvas.current?.panTo(view.x, range.y!.start + value)} />
        </div>
      ) : null}
      {range.x ? (
        <div className="vector-scroll vector-scroll-x" data-testid="vector-scroll-x" data-corner={range.y ? true : undefined}>
          <Scrollbar label={labels.horizontal} orientation="horizontal" value={range.x.value} max={range.x.max} page={range.x.page} onChange={(value) => canvas.current?.panTo(range.x!.start + value, view.y)} />
        </div>
      ) : null}
    </>
  )
}
