/**
 * What the Transform section's X, Y, W and H fields run: `object.setFrame` with the frame that
 * puts the field's value on the reference point the fields measure from (`reference`, 0 to 8 on
 * the 9-point grid; the top-left by default), on the box as it stands on the page, turned with
 * the selection. A new width or height grows away from that point, which stays where it is. A
 * width or height that is not a positive number runs nothing: the field goes back to the value it
 * showed. Pure, so `node --test` checks it.
 */
export type BoundsKey = 'x' | 'y' | 'width' | 'height'

/** The reference point the fields measure from: the top-left of the 9-point grid. */
export const TOP_LEFT = 0

/** The nine points of a box by the word `object.setFrame`'s `origin` takes, row-major from the top-left (0 to 8). */
export const ORIGINS = ['topLeft', 'top', 'topRight', 'left', 'center', 'right', 'bottomLeft', 'bottom', 'bottomRight'] as const

export type FrameParams = { ids: number[]; frame: { x: number; y: number; width: number; height: number }; origin: (typeof ORIGINS)[number] }

/**
 * `object.setFrame`'s parameters for `ids`, whose frame is `bounds`, with `key` set to `value`
 * about reference point `reference` (0 to 8); `proportional` keeps W and H in proportion. Null when
 * the value is refused.
 */
export function frameParams(ids: readonly number[], bounds: Bounds, key: BoundsKey, value: number, reference = TOP_LEFT, proportional = false): FrameParams | null {
  if (!Number.isFinite(value)) return null
  if ((key === 'width' || key === 'height') && value <= 0) return null
  let { width, height } = bounds
  if (key === 'width') {
    if (proportional && bounds.width > 0) height = (bounds.height * value) / bounds.width
    width = value
  } else if (key === 'height') {
    if (proportional && bounds.height > 0) width = (bounds.width * value) / bounds.height
    height = value
  }
  // Where the reference point is to stand on the page, and so where it is on the unturned box of
  // the new size (the frame's x, y with that origin): the box turns about its centre.
  const now = referencePoint(bounds, reference)
  const at = { x: key === 'x' ? value : now.x, y: key === 'y' ? value : now.y }
  const angle = ((bounds.rotation ?? 0) * Math.PI) / 180
  let point = at
  if (angle !== 0) {
    const dx = (width * ((reference % 3) - 1)) / 2
    const dy = (height * (Math.floor(reference / 3) - 1)) / 2
    const [cos, sin] = [Math.cos(angle), Math.sin(angle)]
    point = { x: at.x - (dx * cos - dy * sin) + dx, y: at.y - (dx * sin + dy * cos) + dy }
  }
  return { ids: [...ids], frame: { x: point.x, y: point.y, width, height }, origin: ORIGINS[reference] ?? 'topLeft' }
}

type Bounds = { x: number; y: number; width: number; height: number; rotation?: number }

/**
 * The place on the page of reference point `reference` (0 top left, 4 centre, 8 bottom right) of
 * `bounds`, a frame: the unturned box, turned about its centre by `rotation` (degrees, clockwise).
 */
export function referencePoint(bounds: Bounds, reference: number): { x: number; y: number } {
  const column = reference % 3
  const row = Math.floor(reference / 3)
  const dx = (bounds.width * (column - 1)) / 2
  const dy = (bounds.height * (row - 1)) / 2
  const cx = bounds.x + bounds.width / 2
  const cy = bounds.y + bounds.height / 2
  const angle = ((bounds.rotation ?? 0) * Math.PI) / 180
  if (angle === 0) return { x: cx + dx, y: cy + dy }
  const [cos, sin] = [Math.cos(angle), Math.sin(angle)]
  return { x: cx + dx * cos - dy * sin, y: cy + dx * sin + dy * cos }
}
