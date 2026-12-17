import { useEffect, useRef, useState, type PointerEvent as ReactPointerEvent } from 'react'
import { CommentMarker, CommentSelectionButton, useFrameComments, type CommentAnchor, type KitCanvasView } from '@kition/sdk/editor'
import { nodePath, selectedNodes, type VectorInfo } from '../vector'
import { objectOf, pinSpot, type Point } from './comments'

/** New Comment asking for a place: answered with the drawing point pressed, or null (Escape, or the field closed). */
export type PlaceRequest = { hint: string; answer: (point: Point | null) => void }

type Props = {
  info: VectorInfo
  /** The canvas's view now (document pixels), or null before it is laid out. */
  view: KitCanvasView | null
  /** New Comment asks for a place on the drawing. */
  place: PlaceRequest | null
  /** Moves the view `dx` screen pixels to the right (the drawing goes left), keeping the zoom. */
  scroll: (dx: number) => void
}

/** A pin's size (Tessera's `CommentMarker`); pins on one spot step aside by this. */
const PIN = 24
/** How far the mark of a place being commented keeps out from its object (screen pixels). */
const PENDING_GAP = 4
/** The room a thread takes beside its pin, on the pin's right (screen pixels). */
const THREAD_ROOM = 340

/** The field of the panel's new thread, which takes the keyboard once its place is chosen. */
const focusComposer = () =>
  window.setTimeout(() => document.querySelector<HTMLTextAreaElement>('[data-testid$="-comments-panel-composer-input"]')?.focus({ preventScroll: true }), 0)

/**
 * The comment marks over the canvas (KitCommon CM-C8; comments-by-hand-1216, H2-H7):
 *
 * - a pin (Tessera's `CommentMarker`) for each open thread at its anchor, its bottom-left corner on
 *   the spot: a point of its first object (the frame's top-right corner without one), so it
 *   follows the object as it moves and is resized, or a point of an artboard. A resolved thread
 *   has none, unless the person selected it in the panel after it was resolved; the selected
 *   thread's pin is drawn stronger. A thread whose objects are gone has none (the panel says so).
 * - A press on a pin shows its thread beside the pin (`markers: 'kit'`, Tessera's popover, on the
 *   pin's right: away from the object it is about) and selects it in the panel; closing it lets go
 *   of the selection.
 * - While a new comment is written its place stays marked: its objects outlined, or a pending
 *   spot at its point.
 * - New Comment with nothing selected asks for a place: a press on the canvas answers it, Escape
 *   cancels it (and the new comment with it); the pointer is a crosshair and a hint says so.
 * - The shared comment button beside the selection (H3, `CommentSelectionButton`) below the end of
 *   the selected objects' frame, while no comment is being written.
 */
export function CommentPins({ info, view, place, scroll }: Props) {
  const comments = useFrameComments()
  // The thread shown beside its pin. A pin too near the canvas's right edge for its thread to show
  // on its right moves the view first (the thread would otherwise open over the object it is
  // about), then its thread opens.
  const [open, setOpen] = useState<string | null>(null)
  const pending = (comments?.panelProps.newThread ?? null) as CommentAnchor | null
  const cancelNew = comments?.panelProps.onCancelNew
  // The new comment's field closed (sent or cancelled): a place still asked for is not any more.
  const writing = pending !== null
  const armed = useRef(place)
  armed.current = place
  const wasWriting = useRef(writing)
  useEffect(() => {
    if (wasWriting.current && !writing) armed.current?.answer(null)
    wasWriting.current = writing
  }, [writing])
  // Escape while a place is asked for cancels it, and the new comment with it.
  useEffect(() => {
    if (!place) return undefined
    const key = (event: KeyboardEvent) => {
      if (event.key !== 'Escape') return
      event.preventDefault()
      event.stopPropagation()
      place.answer(null)
      cancelNew?.()
    }
    window.addEventListener('keydown', key, true)
    return () => window.removeEventListener('keydown', key, true)
  }, [place, cancelNew])
  // The resolved thread the person selected (in the panel or by a pin), whose pin shows while it
  // stays selected and resolved.
  const selected = comments?.selected ?? null
  const selectedResolved = selected !== null && comments?.threads.find((thread) => thread.id === selected)?.resolved === true
  const [revealed, setRevealed] = useState<string | null>(null)
  const lastSelected = useRef(selected)
  useEffect(() => {
    if (lastSelected.current !== selected) {
      lastSelected.current = selected
      setRevealed(selected !== null && selectedResolved ? selected : null)
    } else if (!selectedResolved) setRevealed(null)
  }, [selected, selectedResolved])
  if (!comments || !view) return null
  const [ox, oy] = info.origin
  const frame = (id: number) => {
    const node = nodePath(info.layers, id)?.node
    return node && node.visible ? node.bounds : null
  }
  const toScreen = (point: Point) => ({ x: (point.x - ox - view.x) * view.zoom, y: (point.y - oy - view.y) * view.zoom })
  const taken = new Map<string, number>()
  const pins = comments.threads.flatMap((thread) => {
    if (thread.resolved && thread.id !== revealed) return []
    const spot = pinSpot(thread.anchor, frame, info.artboards)
    if (!spot) return []
    const { x, y } = toScreen(spot)
    if (x < -PIN || y < 0 || x > view.width || y > view.height + PIN) return []
    const key = `${Math.round(x)},${Math.round(y)}`
    const stack = taken.get(key) ?? 0
    taken.set(key, stack + 1)
    return [{ thread: thread.id, x: x + stack * (PIN + 2), y }]
  })
  // The place of the comment being written: its objects, or its point.
  const outlines = pending?.ids?.length
    ? pending.ids.flatMap((id) => {
        const object = objectOf(id)
        const box = object === null ? null : frame(object)
        if (!box) return []
        const a = toScreen({ x: box.x, y: box.y })
        return [{ id, x: a.x - PENDING_GAP, y: a.y - PENDING_GAP, width: box.width * view.zoom + 2 * PENDING_GAP, height: box.height * view.zoom + 2 * PENDING_GAP }]
      })
    : []
  // The selected objects' frame on screen, for the comment button beside it.
  const chosen = writing || place ? [] : selectedNodes(info).flatMap((node) => (node.visible && node.bounds ? [node.bounds] : []))
  const selectionRect = chosen.length
    ? (() => {
        const left = Math.min(...chosen.map((box) => box.x))
        const top = Math.min(...chosen.map((box) => box.y))
        const right = Math.max(...chosen.map((box) => box.x + box.width))
        const bottom = Math.max(...chosen.map((box) => box.y + box.height))
        const a = toScreen({ x: left, y: top })
        const b = toScreen({ x: right, y: bottom })
        return b.x < 0 || b.y < 0 || a.x > view.width || a.y > view.height ? null : { x: a.x, y: a.y, width: b.x - a.x, height: b.y - a.y }
      })()
    : null
  const pendingPoint = pending && !pending.ids?.length ? pinSpot(pending, frame, info.artboards) : null
  const pendingSpot = pendingPoint ? toScreen(pendingPoint) : null
  // The thread beside its pin closed: it is not the selected one any more.
  const openChange = (thread: string) => (now: boolean) => {
    setOpen((was) => (now ? thread : was === thread ? null : was))
    if (!now && comments.selected === thread) comments.select(null)
  }
  const roomFor = (thread: string, x: number) => (event: ReactPointerEvent<HTMLSpanElement>) => {
    event.stopPropagation()
    const short = x + PIN + THREAD_ROOM - view.width
    if (short <= 0 || open === thread) return
    // Taken before the pin's own press: the view moves, then the thread opens beside the pin.
    event.preventDefault()
    scroll(short + PIN)
    const select = comments.select
    window.setTimeout(() => {
      setOpen(thread)
      select(thread)
    }, 120)
  }
  const press = (event: ReactPointerEvent<HTMLDivElement>) => {
    const request = armed.current
    if (!request) return
    event.preventDefault()
    event.stopPropagation()
    const area = event.currentTarget.getBoundingClientRect()
    request.answer({ x: view.x + (event.clientX - area.left) / view.zoom + ox, y: view.y + (event.clientY - area.top) / view.zoom + oy })
    focusComposer()
  }
  return (
    <>
      {pins.length || outlines.length || pendingSpot ? (
        <div className="vector-comment-pins" data-testid="vector-comment-pins">
          {pins.map(({ thread, x, y }) => {
            const props = comments.markerProps(thread, { threadOpen: open === thread, onThreadOpenChange: openChange(thread) })
            return props ? (
              <span key={thread} className="vector-comment-pin" data-thread={thread} style={{ left: x, top: y }} onPointerDownCapture={roomFor(thread, x)} onPointerDown={(event) => event.stopPropagation()} onDoubleClick={(event) => event.stopPropagation()}>
                <CommentMarker {...props} />
              </span>
            ) : null
          })}
          {outlines.map((outline) => (
            <span key={outline.id} className="vector-comment-pending vector-comment-pending-object" data-testid="vector-comment-pending" data-object={outline.id} style={{ left: outline.x, top: outline.y, width: outline.width, height: outline.height }} />
          ))}
          {pendingSpot ? <span className="vector-comment-pending vector-comment-pending-spot" data-testid="vector-comment-pending" style={{ left: pendingSpot.x, top: pendingSpot.y }} /> : null}
        </div>
      ) : null}
      {selectionRect ? <CommentSelectionButton rect={selectionRect} testId="vector-selection-comment" /> : null}
      {place ? (
        <div className="vector-comment-place" data-testid="vector-comment-place" onPointerDown={press}>
          <span className="vector-comment-place-hint">{place.hint}</span>
        </div>
      ) : null}
    </>
  )
}
