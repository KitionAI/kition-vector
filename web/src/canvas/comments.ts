/**
 * Comment anchors on a drawing (the engine's `kdm_model::comments`, KitCommon CM-C3): a thread is
 * on objects (`ids`, their `shape:…` ids; `point` from the first one's frame's top-left corner,
 * the frame's top-right corner without one), or at a `point` of an artboard (`page`, its
 * `artboard:…` id; the point from the artboard's top-left corner). So a pin goes where its object
 * goes. Pure, so it is tested without a browser.
 */
import type { Bounds } from '../vector.ts'

/** What of a thread's anchor places it (the frame's threads hold their ids read-only). */
export type PinAnchor = { readonly ids?: readonly string[]; readonly page?: string; readonly point?: { readonly x: number; readonly y: number } }

/** A drawing point (px). */
export type Point = { x: number; y: number }

/** An artboard as the editor reads it. */
export type Board = Bounds & { id: string; name: string }

/** The `shape:…` id of object `id`. */
export const shapeId = (id: number) => `shape:${id}`

/** The object a `shape:…` id names, or null. */
export function objectOf(id: string): number | null {
  const match = /^shape:(\d+)$/.exec(id)
  return match ? Number(match[1]) : null
}

/**
 * Where a thread's pin is (drawing px), or null when its place is gone: on the first of its
 * objects still there, else at its point of its artboard.
 */
export function pinSpot(anchor: PinAnchor, frame: (id: number) => Bounds | null, boards: readonly Board[]): Point | null {
  const point = anchor.point && Number.isFinite(anchor.point.x) && Number.isFinite(anchor.point.y) ? anchor.point : null
  if (anchor.ids?.length) {
    for (const id of anchor.ids) {
      const object = objectOf(id)
      const found = object === null ? null : frame(object)
      if (!found) continue
      return point ? { x: found.x + point.x, y: found.y + point.y } : { x: found.x + found.width, y: found.y }
    }
    return null
  }
  const board = boards.find((item) => item.id === anchor.page)
  return board && point ? { x: board.x + point.x, y: board.y + point.y } : null
}

/** The artboard a point is on, else the nearest one; null without artboards. */
export function boardAt(point: Point, boards: readonly Board[]): Board | null {
  let best: Board | null = null
  let distance = Infinity
  for (const board of boards) {
    const dx = Math.max(board.x - point.x, 0, point.x - (board.x + board.width))
    const dy = Math.max(board.y - point.y, 0, point.y - (board.y + board.height))
    const d = Math.hypot(dx, dy)
    if (d < distance) {
      distance = d
      best = board
    }
  }
  return best
}

/** The anchor of a point of the drawing: on the artboard it is on (or the nearest), from its top-left corner. */
export function pointAnchor(point: Point, boards: readonly Board[]): { page: string; point: Point; label: string } | null {
  const board = boardAt(point, boards)
  if (!board) return null
  return { page: board.id, point: { x: Math.round(point.x - board.x), y: Math.round(point.y - board.y) }, label: board.name }
}

/** Characters `start`..`end` of `text`, counted in bytes of its UTF-8 (as the Type tool counts them). */
export function utf8Slice(text: string, start: number, end: number): string {
  const bytes = new TextEncoder().encode(text)
  return new TextDecoder().decode(bytes.slice(Math.max(0, start), Math.max(start, end)))
}

/** A short name of an object for a thread's place: its first line of type, else its name; at most 40 characters. */
export function objectLabel(text: string | null | undefined, name: string): string {
  const line = (text ?? '').split('\n').map((part) => part.trim()).find(Boolean) ?? name
  const chars = [...line]
  return chars.length > 40 ? `${chars.slice(0, 39).join('')}…` : line
}
