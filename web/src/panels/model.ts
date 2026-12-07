/**
 * The panels' pure parts: the Stroke panel's arrowheads and dash
 * fields, the blending modes, what Align aligns to, and how a swatch is drawn. `node --test`
 * checks them without a browser.
 */
// Imports carry `.ts` so `node --test` loads this module as it is.
import { colorHex, stopsCss, type EngineColor, type EngineStop } from '../color/paint.ts'

/** The blend modes as the engine stores and takes them (`multiply`), each with the label the panel shows. */
export const BLEND_MODES = [
  ['normal', 'Normal'],
  ['darken', 'Darken'],
  ['multiply', 'Multiply'],
  ['colorBurn', 'Color Burn'],
  ['lighten', 'Lighten'],
  ['screen', 'Screen'],
  ['colorDodge', 'Color Dodge'],
  ['overlay', 'Overlay'],
  ['softLight', 'Soft Light'],
  ['hardLight', 'Hard Light'],
  ['difference', 'Difference'],
  ['exclusion', 'Exclusion'],
  ['hue', 'Hue'],
  ['saturation', 'Saturation'],
  ['color', 'Color'],
  ['luminosity', 'Luminosity'],
] as const

/** The arrowheads `stroke.set` knows, in the Stroke panel's order. */
export const ARROWHEADS = [
  'arrow', 'arrowOpen', 'barbed', 'concave', 'doubleArrow', 'halfArrowLeft', 'halfArrowRight', 'chevron', 'feather', 'swallowtail', 'triangle', 'triangleOpen', 'triangleReverse', 'triangleBar',
  'kite', 'leaf', 'drop', 'circle', 'circleOpen', 'halfCircle', 'oval', 'target', 'square', 'squareOpen', 'tag', 'tagOpen', 'diamond', 'diamondOpen', 'hexagon', 'hexagonOpen', 'star',
  'cross', 'plus', 'bar', 'doubleBar', 'dotOnBar', 'slash', 'doubleSlash', 'bracket', 'fork',
] as const

/** The dash pattern's six fields (dash, gap, dash, gap, dash, gap) from a pattern; empty past its end. */
export function dashFields(dash: readonly number[] | null): (number | null)[] {
  return Array.from({ length: 6 }, (_, index) => (dash && index < dash.length ? dash[index] : null))
}

/**
 * The dash pattern with field `index` set to `value` (null: emptied). Fields after the first empty
 * one are dropped, and a dash without its gap takes a gap as long as itself.
 */
export function withDash(dash: readonly number[] | null, index: number, value: number | null): number[] {
  const fields = dashFields(dash)
  fields[index] = value
  const out: number[] = []
  for (let at = 0; at < 6; at += 2) {
    const length = fields[at]
    if (length === null) break
    out.push(length, fields[at + 1] ?? length)
  }
  return out.length ? out : [12, 12]
}

export type AlignTo = 'selection' | 'key' | 'artboard'

/**
 * What Align sends for "align to" `to` with `selected` objects: one object alone aligns to its
 * artboard (aligned to itself it would not move); "selection" leaves it to the engine, which
 * aligns to the key object when the selection has one, as the panel switches to Key Object when
 * one is clicked. Pure.
 */
export function alignTo(to: AlignTo, selected: number): { to?: AlignTo } {
  if (selected === 1) return { to: 'artboard' }
  return to === 'selection' ? {} : { to }
}

/** A swatch as `swatch.list` answers it. */
export type Swatch = { name: string; kind: 'none' | 'color' | 'gradient' | 'pattern' | string; group: string | null; global?: boolean; spot?: boolean; color?: EngineColor; hex?: string; gradient?: string; stops?: EngineStop[]; pattern?: string; tintOf?: string }
export type SwatchList = { swatches?: Swatch[]; groups?: { name: string; swatches: string[] }[] }

/** What a swatch's chip shows: its colour (greys and spot colours too), its gradient's ramp, a pattern's mark, None's slash. */
export function swatchView(swatch: Swatch) {
  switch (swatch.kind) {
    case 'none':
      return { kind: 'none' as const }
    case 'gradient':
      return { kind: 'gradient' as const, css: stopsCss(swatch.stops ?? [], swatch.gradient === 'radial'), radial: swatch.gradient === 'radial' }
    case 'pattern':
      return { kind: 'pattern' as const, name: swatch.pattern ?? swatch.name }
    default: {
      const hex = (swatch.hex && /^#[0-9a-f]{6}$/i.test(swatch.hex) ? swatch.hex.toLowerCase() : null) ?? colorHex(swatch.color)
      return hex ? { kind: 'color' as const, hex } : { kind: 'none' as const }
    }
  }
}


/**
 * What a click on `swatch` sends to `paint.setFill` (or `paint.setStroke`): None as `none`, any
 * other swatch by its name (`swatch`), which links a global colour and fits a gradient or pattern
 * to each object. A gradient swatch's colour was sent before, and the engine refused it.
 */
export function swatchParams(swatch: Pick<Swatch, 'name' | 'kind'>): Record<string, unknown> {
  return swatch.kind === 'none' ? { none: true } : { swatch: swatch.name }
}
