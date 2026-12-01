import type { RefObject } from 'react'
import { Scrollbar } from '@kition/tessera/ui'
import type { KitCanvasHandle, KitCanvasView } from '@kition/sdk/editor'
import { scrollRange } from './model'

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
