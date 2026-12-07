/**
 * What the engine's reads (`inspect()`) give in the drawing's stored names and values, turned into
 * the short texts and labels the panels show.
 */

/** A `kdm.Color` as the engine reads it out (`{"rgb": "#RRGGBB"}`, `{"cmyk": [...]}`, ...). */
export type InspectedColor = { rgb?: string; cmyk?: number[]; gray?: number; lab?: number[] }
/** A paint as the drawing stores it (`{"kind": "solid", "color": {...}}`, `{"kind": "none"}`, ...). */
export type InspectedPaint = { kind?: string; color?: InspectedColor; swatch?: string; tint?: number; pattern?: string; gradient?: { kind?: string } }

const KIND_LABELS: Record<string, string> = { layer: 'Layer', group: 'Group', path: 'Path', compound: 'Compound Path', text: 'Type', image: 'Image', symbolInstance: 'Symbol', blend: 'Blend', envelope: 'Envelope', mesh: 'Mesh', repeat: 'Repeat', placedDocument: 'Placed Document' }
const LIVE_LABELS: Record<string, string> = { rectangle: 'Rectangle', ellipse: 'Ellipse', polygon: 'Polygon', line: 'Line', path: 'Path' }
const REPEAT_LABELS: Record<string, string> = { radial: 'Radial Repeat', grid: 'Grid Repeat', mirror: 'Mirror Repeat' }

/** The label the Layers panel shows for a node's stored kind (`Clip Group`, `Ellipse`, `Type`). */
export function kindLabel(node: { kind?: string; live?: { kind?: string }; guide?: boolean; clip?: boolean; repeatKind?: { kind?: string } }): string {
  const kind = node.kind ?? ''
  if (kind === 'group') return node.clip === true ? 'Clip Group' : 'Group'
  if (kind === 'path') return (node.live?.kind && LIVE_LABELS[node.live.kind]) || (node.guide === true ? 'Guide' : 'Path')
  if (kind === 'repeat') return (node.repeatKind?.kind && REPEAT_LABELS[node.repeatKind.kind]) || 'Repeat'
  return KIND_LABELS[kind] ?? kind
}

/**
 * The name the Layers panel shows for a node: the name it was given, else (the engine reads no name
 * for an unnamed object) its first 32 characters of type, or its kind in angle brackets
 * (`<Rectangle>`, `<Type>`).
 */
export function shownNodeName(node: { name?: string; text?: string; kind?: string; live?: { kind?: string }; guide?: boolean; clip?: boolean; repeatKind?: { kind?: string } }): string {
  if (typeof node.name === 'string') return node.name
  const text = typeof node.text === 'string' ? [...node.text].slice(0, 32).join('') : ''
  return text || `<${kindLabel(node)}>`
}

/** A colour's `#rrggbb` (an RGB colour), else its stored form as text. */
export function colorText(color: InspectedColor | undefined): string | null {
  if (!color) return null
  return typeof color.rgb === 'string' ? color.rgb.toLowerCase() : JSON.stringify(color)
}

/** A paint as a short text: `None`, `#rrggbb`, `<swatch> (#rrggbb)`, `<kind> gradient`, `pattern <name>`. */
export function paintText(paint: InspectedPaint | null | undefined): string | null {
  if (!paint || typeof paint !== 'object') return null
  switch (paint.kind) {
    case 'none':
      return 'None'
    case 'solid': {
      const color = colorText(paint.color) ?? ''
      return paint.swatch ? `${paint.swatch} (${color})` : color
    }
    case 'gradient':
      return `${paint.gradient?.kind ?? ''} gradient`.trim()
    case 'pattern':
      return `pattern ${paint.pattern ?? ''}`
    default:
      return null
  }
}
