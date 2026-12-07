/**
 * The document's units for the dialogs: the engine keeps lengths in
 * pixels (CSS pixels, 96 an inch) and names the document's unit (`inspect().units`, as File › Document Setup sets it); a
 * dialog shows and reads lengths in that unit. Pure, so `node --test` checks it.
 */

/** Pixels per unit, by the engine's unit words (`Unit::key`). */
const PIXELS: Readonly<Record<string, number>> = {
  points: 4 / 3,
  pixels: 1,
  picas: 16,
  inches: 96,
  feetInches: 96,
  feet: 1152,
  yards: 3456,
  millimeters: 96 / 25.4,
  centimeters: 96 / 2.54,
  meters: 9600 / 2.54,
}

/** The units the engine knows, in Document Setup's order. */
export const UNITS: readonly string[] = ['points', 'picas', 'inches', 'millimeters', 'centimeters', 'pixels', 'feetInches', 'meters', 'yards', 'feet']

/** The engine's word for `unit`, read as the engine reads it: any case, spaces and punctuation ignored (`Feet & Inches`). */
export function unitKey(unit: string) {
  const letters = (text: string) => text.replace(/[^a-z0-9]/gi, '').toLowerCase()
  return UNITS.find((key) => letters(key) === letters(unit)) ?? 'pixels'
}

/** Pixels per one `unit` (a unit the engine does not name counts as pixels). */
export function pixelsPer(unit: string) {
  return PIXELS[unitKey(unit)] ?? 1
}

/** `pixels` in `unit`, rounded to what the unit shows. */
export function fromPixels(pixels: number, unit: string) {
  const value = pixels / pixelsPer(unit)
  const scale = 10 ** unitDecimals(unit)
  return Math.round(value * scale) / scale
}

/** `value` in `unit` as pixels. */
export function toPixels(value: number, unit: string) {
  return value * pixelsPer(unit)
}

/** Decimals a length keeps in `unit`: a fine unit two, a coarse one three or four. */
export function unitDecimals(unit: string) {
  const per = pixelsPer(unit)
  return per >= 500 ? 4 : per >= 16 ? 3 : 2
}

/** The short name of `unit` (`px`, `mm`), the label beside a length. */
export function unitAbbreviation(unit: string) {
  switch (unitKey(unit)) {
    case 'points':
      return 'pt'
    case 'picas':
      return 'pc'
    case 'inches':
    case 'feetInches':
      return 'in'
    case 'feet':
      return 'ft'
    case 'yards':
      return 'yd'
    case 'millimeters':
      return 'mm'
    case 'centimeters':
      return 'cm'
    case 'meters':
      return 'm'
    default:
      return 'px'
  }
}
