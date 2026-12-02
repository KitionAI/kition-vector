/**
 * File › Export…'s data for the shared export dialog (KitCommon CM-F): the scopes in the kit's
 * nouns (every artboard, the current one, a range, the selection, the whole drawing for the
 * formats that take no artboards), the parameters each adds to `file.export`, the files an answer
 * holds, and the parameters of the preview's picture. The dialog itself, its fields (drawn from
 * `file.export`'s parameters), its notice and the writing are the SDK's. Pure, so `node --test`
 * checks it.
 */

import { decodeBase64, exportFiles, type ExportAnswer } from '../exporting.ts'

/** Formats that take no `pages`: text (its stories) and .ai (a page per artboard, always). */
export const WHOLE_FORMATS: readonly string[] = ['txt', 'ai']

/** What the dialog calls a format where its extension in capitals would read wrong. */
export const FORMAT_LABELS: Readonly<Record<string, string>> = { jpg: 'JPEG', webp: 'WebP', svgz: 'SVGZ', tiff: 'TIFF', txt: 'Text' }

/** The formats a browser shows as a picture, with the type it reads them as. */
export const PICTURE_TYPES: Readonly<Record<string, string>> = { svg: 'image/svg+xml', png: 'image/png', jpg: 'image/jpeg', webp: 'image/webp', gif: 'image/gif', bmp: 'image/bmp' }

/** Raster formats: their size is in pixels. */
export const RASTER_FORMATS: readonly string[] = ['png', 'jpg', 'webp', 'gif', 'tiff', 'bmp', 'tga', 'psd']

/** The scopes: every artboard, the current one, a typed range, the selection, the whole drawing. */
export type ScopeId = 'all' | 'current' | 'range' | 'selection' | 'document'

/** A scope as the dialog offers it, before App gives it its parameters. */
export type ScopeRow = { id: ScopeId; label: string; formats: readonly string[]; range?: boolean; disabled?: boolean }

/** The scopes for `formats` (the manifest's `exports`), named with the kit's nouns. */
export function exportScopes(formats: readonly string[], labels: { all: string; current: string; range: string; selection: string; document: string }, hasSelection: boolean): ScopeRow[] {
  const paged = formats.filter((format) => !WHOLE_FORMATS.includes(format))
  const whole = formats.filter((format) => WHOLE_FORMATS.includes(format))
  return [
    { id: 'all', label: labels.all, formats: paged },
    { id: 'current', label: labels.current, formats: paged },
    { id: 'range', label: labels.range, formats: paged, range: true },
    { id: 'selection', label: labels.selection, formats: paged, disabled: !hasSelection },
    { id: 'document', label: labels.document, formats: whole },
    { id: 'selection', label: labels.selection, formats: whole, disabled: !hasSelection },
  ]
}

/**
 * The parameters scope `scope` adds to `file.export` for `format`: every artboard (`pages: all`),
 * the current one, nothing (a range's `pages` comes from the dialog; the whole drawing), or the
 * selected objects (cropped to their bounds where the format has artboards).
 */
export function scopeParams(scope: ScopeId, format: string, o: { current: number; selection: readonly number[] }): Record<string, unknown> {
  switch (scope) {
    case 'all':
      return { pages: 'all' }
    case 'current':
      return { pages: String(o.current + 1) }
    case 'selection':
      return WHOLE_FORMATS.includes(format) ? { ids: [...o.selection] } : { ids: [...o.selection], useArtboards: false }
    default:
      return {}
  }
}

/** A file the export made, as the editor writes it. */
export type ExportedFileOf = { name: string; bytes: Uint8Array }

/**
 * The files `file.export`'s answer holds, named as the editor names them: `Name.svg`, or for a file
 * per artboard or object `Name - Artboard 1.png` (`artboards`: the names of the artboards when
 * every artboard was asked for; else the part of the engine's name after the drawing's), then the
 * images and image maps it links to under their own names.
 */
export function exportedFilesOf(answer: ExportAnswer, document: { name: string; path: string; title?: string }, format: string, artboards: readonly string[] = []): ExportedFileOf[] {
  const files = answer.files ?? []
  // The engine prefixes its files with the embedded title, even after a host rename.
  const title = document.title ?? document.name
  const stem = title.slice(title.lastIndexOf('/') + 1).replace(/\.[^.]+$/, '')
  const parts = files.map((file) => {
    const bare = file.name.split('/').pop()?.replace(/\.[^.]+$/, '') ?? ''
    return bare.startsWith(`${stem}-`) ? bare.slice(stem.length + 1) : bare
  })
  const names = files.length > 1 && artboards.length === files.length ? artboards : parts
  const main = exportFiles(answer, document, format, names).map((file) => ({ name: file.path.split('/').pop() ?? file.path, bytes: file.bytes }))
  const linked = (answer.linked ?? []).map((file) => ({ name: file.name.split('/').pop() ?? file.name, bytes: decodeBase64(file.dataBase64) }))
  return [...main, ...linked]
}

/**
 * The preview's picture of an export with `params`: the export itself for a format a browser
 * shows, else the same part of the drawing as a small PNG (`width`: the part's width in points,
 * fitted into `box` pixels); null for text, which has no picture.
 */
export function previewParams(params: Record<string, unknown>, width: number, box = 320): Record<string, unknown> | null {
  const format = String(params.format)
  if (format === 'txt') return null
  if (PICTURE_TYPES[format]) return params
  const scale = Math.round(Math.min(2, Math.max(0.05, box / Math.max(1, width))) * 1000) / 1000
  const picture: Record<string, unknown> = { format: 'png', scale, background: 'transparent' }
  if (Array.isArray(params.ids)) picture.ids = params.ids
  if (params.useArtboards === false) picture.useArtboards = false
  // One picture: the first page of what is exported.
  const pages = typeof params.pages === 'string' ? params.pages.trim() : ''
  const first = pages && pages !== 'all' ? pages.split(/[,-]/)[0].trim() : '1'
  if (params.useArtboards !== false) picture.pages = first || '1'
  return picture
}

/** The bytes of a base64 string without decoding it (its length, less the padding). */
export function base64Size(data: string): number {
  const padding = data.endsWith('==') ? 2 : data.endsWith('=') ? 1 : 0
  return Math.max(0, Math.floor((data.length * 3) / 4) - padding)
}

/** The files an export answer holds and their total size. */
export function answerSize(answer: { dataBase64: string; files?: Array<{ dataBase64: string }> }): { files: number; bytes: number } {
  const files = answer.files && answer.files.length > 1 ? answer.files : [{ dataBase64: answer.dataBase64 }]
  return { files: files.length, bytes: files.reduce((total, file) => total + base64Size(file.dataBase64), 0) }
}

/**
 * The parameters the dialog sends for `format` when the person changes nothing: each parameter of
 * `file.export`'s schema with a default that applies to the format (`Formats: …` in its
 * description, KitCommon CM-F3), as the shared dialog sends the defaults it shows.
 */
export function defaultParams(schema: Readonly<Record<string, { default?: unknown; description?: string; type?: string }>>, format: string, shown: (name: string) => boolean = () => true): Record<string, unknown> {
  const out: Record<string, unknown> = {}
  for (const [name, node] of Object.entries(schema)) {
    if (['format', 'path', 'pages', 'ids'].includes(name) || node.default === undefined || !shown(name)) continue
    const match = typeof node.description === 'string' ? node.description.match(/(?:^|[.;]\s+)Formats:\s*([A-Za-z0-9]+(?:\s*,\s*[A-Za-z0-9]+)*)/) : null
    const formats = match ? match[1].split(',').map((item) => item.trim().toLowerCase()) : null
    if (formats && !formats.includes(format)) continue
    if (name === 'dpi' && 'scale' in schema) continue
    out[name] = node.default
  }
  return out
}
