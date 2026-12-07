/**
 * File › Export… (KitCommon CM-F): the options the editor frame's shared export dialog takes for
 * this kit. The formats are plain SVG and the manifest's `exports`; the fields are `file.export`'s parameters;
 * this adds the scopes (every artboard, the current one, a range, the selection; the whole drawing
 * for text and .ai), the labels of the fields a person reads most, a preview of what Export writes
 * (the file itself for a format a browser shows, a picture of the same part otherwise) with its
 * size, and the run that names the files when an export writes one per artboard or object.
 */
import { useEffect, useMemo, useRef, useState } from 'react'
import { exportFields, exportParams, type ExportField, type ExportOptions, type ExportScopeOption, type KitEditor } from '@kition/sdk/editor'
import type { ExportValue } from '@kition/tessera/ui'
import type { VectorInfo } from '../vector'
import { exportStem, type ExportAnswer } from '../exporting'
import { FORMAT_LABELS, PICTURE_TYPES, RASTER_FORMATS, answerSize, exportScopes, exportedFilesOf, previewParams, scopeParams } from './exportOptions'
import { formatBytes } from './files'
import { errorMessage } from './errors'

/** How long the values rest before the preview is made, ms. */
const PREVIEW_MS = 300
/** The preview's longest side, px. */
const PREVIEW_BOX = 320

type Made = { key: string; url: string | null; width?: number; height?: number; bytes: number; files: number; error?: string }

/** The pixel size of a picture the browser reads. */
function pictureSize(url: string): Promise<{ width: number; height: number } | null> {
  return new Promise((resolve) => {
    const image = new Image()
    image.onload = () => resolve({ width: image.naturalWidth, height: image.naturalHeight })
    image.onerror = () => resolve(null)
    image.src = url
  })
}

const bytesOf = (base64: string) => Uint8Array.from(atob(base64), (char) => char.charCodeAt(0))

/**
 * The export dialog's options for the drawing `info`, whose current artboard is `current`
 * (`editor`: the editor's state, `labels`: the kit's words).
 */
export function useVectorExport(editor: KitEditor, info: VectorInfo | null, current: number): ExportOptions {
  const { t, host } = editor
  // Plain SVG first: an SVG is a file the kit edits in place (`kit.json` `formats`), so the
  // manifest cannot also list it as an export (KHP K5), and Export still writes one as a new file,
  // without the editing data.
  const exports = useMemo(() => ['svg', ...(host.exports ?? []).map((entry) => entry.extension.toLowerCase()).filter((extension) => extension !== 'svg')], [host])
  const command = editor.byId.get('file.export')
  const schemaFields = useMemo(() => exportFields(command, { formats: exports, ppi: 72 }), [command, exports])
  const selection = info?.selection ?? []
  const now = useRef({ info, current, selection })
  now.current = { info, current, selection }

  const board = info?.artboards[current]
  const scopes = useMemo<ExportScopeOption[]>(() => {
    const rows = exportScopes(
      exports,
      {
        all: t('exportAllArtboards'),
        current: board?.name || t('exportArtboard', { number: current + 1 }),
        range: t('exportRange'),
        selection: t('exportSelection'),
        document: t('exportWholeDrawing'),
      },
      selection.length > 0,
    )
    return rows.map((row) => ({ ...row, params: () => scopeParams(row.id, row.formats[0] ?? '', { current: now.current.current, selection: now.current.selection }) }))
    // The rows change with the artboard's name, the selection's presence and the strings.
  }, [exports, t, board?.name, current, selection.length > 0])

  // The preview, made a while after the values rest, for the values the dialog shows now.
  const [made, setMade] = useState<Made | null>(null)
  const wanted = useRef<string | null>(null)
  const timer = useRef<number | undefined>(undefined)
  const madeNow = useRef<Made | null>(null)
  madeNow.current = made
  useEffect(
    () => () => {
      window.clearTimeout(timer.current)
      if (madeNow.current?.url) URL.revokeObjectURL(madeNow.current.url)
    },
    [],
  )
  const make = (params: Record<string, unknown>, key: string) => {
    const at = now.current
    const width = params.ids ? (at.info?.selectionBounds?.width ?? PREVIEW_BOX) : (at.info?.artboards[at.current]?.width ?? PREVIEW_BOX)
    void (async () => {
      let next: Made
      try {
        const text = await editor.session.run('file.export', params)
        const answer = (text ? JSON.parse(text) : null) as ExportAnswer | null
        if (!answer?.dataBase64) throw new Error(t('exportNoFile'))
        const size = answerSize(answer)
        const picture = previewParams(params, width, PREVIEW_BOX)
        let url: string | null = null
        let pixels: { width: number; height: number } | null = null
        if (picture) {
          const format = String(picture.format)
          const shown = picture === params ? answer : ((await editor.session.run('file.export', picture).then((own) => (own ? JSON.parse(own) : null))) as ExportAnswer | null)
          const data = shown?.files && shown.files.length > 1 ? shown.files[0].dataBase64 : shown?.dataBase64
          if (data) url = URL.createObjectURL(new Blob([bytesOf(data)], { type: PICTURE_TYPES[format] ?? 'image/png' }))
          if (url && picture === params && RASTER_FORMATS.includes(String(params.format))) pixels = await pictureSize(url)
        }
        next = { key, url, bytes: size.bytes, files: size.files, ...(pixels ?? {}) }
      } catch (error) {
        next = { key, url: null, bytes: 0, files: 0, error: errorMessage(t, error) }
      }
      if (wanted.current !== key) {
        if (next.url) URL.revokeObjectURL(next.url)
        return
      }
      setMade((before) => {
        if (before?.url && before.url !== next.url) URL.revokeObjectURL(before.url)
        return next
      })
    })()
  }

  const fields = useMemo(() => {
    const overrides: Record<string, Partial<ExportField> | null> = {
      // The scope rows say what is exported; a copy over the source file is not an export's.
      useArtboards: null,
      acknowledgeLoss: null,
      outlineText: { label: t('exportOutlineText') },
      embedFonts: { label: t('exportEmbedFonts') },
      decimals: { label: t('exportDecimals'), min: 1, max: 7 },
      minify: { label: t('exportMinify') },
      responsive: { label: t('exportResponsive') },
      background: { label: t('exportBackground'), default: info?.rasterBackground ?? 'transparent' },
      quality: { label: t('exportQuality') },
      antiAlias: { label: t('exportAntiAlias'), default: 'art' },
      // The 1×, 2×, 3× row is a picture's size: DXF's drawing units per unit stay an agent's parameter.
      scale: { label: t('exportScale'), presets: [0.5, 1, 2, 3, 4], formats: RASTER_FORMATS.filter((format) => exports.includes(format)) },
    }
    return (value: ExportValue, scope: string | undefined, made: readonly ExportField[]) => {
      const svg = value.format === 'svg' || value.format === 'svgz'
      const outlineText = value.outlineText ?? now.current.info?.outlineSvgText ?? false
      const shown = { ...overrides }
      if (svg) {
        shown.outlineText = { ...shown.outlineText, default: now.current.info?.outlineSvgText ?? false }
        if (outlineText) shown.embedFonts = null
      }
      if (scope !== 'selection') shown.perObject = null
      if (value.format === 'jpg') shown.background = { label: t('exportBackground'), kind: 'color', transparent: false, default: '#ffffff' }
      return made
        .filter((field) => shown[field.name] !== null)
        .map((field) => (shown[field.name] ? ({ ...field, ...shown[field.name] } as ExportField) : field))
    }
  }, [t, exports, info?.rasterBackground])

  return useMemo<ExportOptions>(
    () => ({
      scopes,
      defaultScope: 'all',
      ppi: 72,
      formatLabels: FORMAT_LABELS,
      baseName: () => exportStem(host.init.document.name),
      fields,
      preview: (value, scope) => {
        if (!value.format) return undefined
        const chosen = scopes.find((row) => row.id === scope && row.formats?.includes(value.format))
        const params = exportParams(value, { fields: fields(value, scope, schemaFields), command, scope: chosen, ppi: 72 })
        const key = JSON.stringify([editor.session.path, editor.session.change.revision, params])
        if (wanted.current !== key) {
          wanted.current = key
          window.clearTimeout(timer.current)
          timer.current = window.setTimeout(() => make(params, key), PREVIEW_MS)
        }
        const shown = made
        const pending = shown?.key !== key
        if (!shown) return { content: <span className="vector-export-note">{t('exportPreviewing')}</span>, pending: true }
        const caption = shown.error ? null : shown.files > 1 ? t('exportSizeFiles', { size: formatBytes(shown.bytes), files: shown.files }) : t('exportSize', { size: formatBytes(shown.bytes) })
        return {
          content: (
            <figure className="vector-export-preview" data-testid="vector-export-preview">
              {shown.url ? <img src={shown.url} alt={t('exportPreview')} data-testid="vector-export-preview-image" /> : <span className="vector-export-note">{shown.error ?? t('exportNoPicture')}</span>}
              {caption ? (
                <figcaption className="tabular-nums" data-testid="vector-export-size">
                  {caption}
                </figcaption>
              ) : null}
            </figure>
          ),
          ...(shown.width && shown.height ? { width: shown.width, height: shown.height } : {}),
          ...(shown.error ? { error: shown.error } : { bytes: shown.bytes }),
          pending,
        }
      },
      run: async (params, { signal, progress, editor }) => {
        const at = now.current.info
        const title = editor.session.info?.inspected?.title
        progress({ fraction: null, phrase: t('busy.export') })
        const text = await editor.session.run('file.export', params)
        if (signal.aborted) throw new DOMException('The export was stopped', 'AbortError')
        const answer = (text ? JSON.parse(text) : null) as ExportAnswer | null
        if (!answer?.dataBase64) throw new Error(t('exportNoFile'))
        const every = params.pages === 'all' && !params.ids ? (at?.artboards.map((artboard) => artboard.name) ?? []) : []
        return exportedFilesOf(answer, { ...host.init.document, ...(typeof title === 'string' ? { title } : {}) }, String(params.format), every)
      },
    }),
    // `made` redraws the preview once it is ready.
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [scopes, fields, schemaFields, command, editor.session.change.revision, editor.session.path, made, t, host],
  )
}
