import { useEffect, useRef } from 'react'
import { Button, resourceAddress, toast, useEngineQuery, useHostPick, useKitEditor, useKitStore } from '@kition/sdk/editor'
import { ComboInput } from '@kition/tessera/ui'
import { engineManifest } from '../engine'
import { toWorkspace } from '../panels/fields'
import { fontList, recentOf, withRecent, type FontState } from './catalog'
import { loadFontFile, showFamily, useFontsAdded } from './fonts'

/** The font files "Load Font File…" offers. */
const FONT_FILES = ['ttf', 'otf', 'ttc', 'woff', 'woff2']

/** The families the engine offers (`text.fontList`), asked again when fonts were added. */
export function useFamilies(): string[] {
  return useEngineQuery<{ families?: string[] }>('text.fontList', {}, useFontsAdded())?.families ?? []
}

/** A family's styles (`text.fontList {fontFamily}`), or none for a family the engine does not have. */
export function useStyles(family: string | null): string[] {
  const added = useFontsAdded()
  const answer = useEngineQuery<{ styles?: string[] }>('text.fontList', family ? { fontFamily: family } : {}, `${family}|${added}`)
  return family ? (answer?.styles ?? []) : []
}

/**
 * The font menu, Tessera's `ComboInput`: a box showing the family, in
 * which a family can be typed (Enter sets the one it names, or the first that starts with it), and
 * an arrow that opens a searchable list of every family the engine offers (the kit's, those the
 * host lends, those the person loaded), each drawn in its own face where the page has it, the
 * recently used ones first. The engine reads a font once type is set in it; "Load Font File…" under
 * the list gives it one from the workspace through the host. Once a family is set the keyboard goes
 * back to the workspace.
 */
export function FontPicker({ value, onPick, disabled, label, testId }: { value: string | null; onPick: (family: string) => void; disabled?: boolean; label: string; testId: string }) {
  const { session, t, report } = useKitEditor()
  const engine = useFamilies()
  const host = useHostPick()
  const [recent, setRecent] = useKitStore('kit.vector', 'recentFonts', { initial: [] as string[], validate: recentOf })
  const field = useRef<HTMLSpanElement>(null)
  const list = fontList(engine, value ?? '')
  const known = new Map(list.map((row) => [row.family.toLowerCase(), row]))
  const recentRows = recent.map((family) => known.get(family.toLowerCase())).filter((row): row is { family: string; state: FontState } => !!row)

  useEffect(() => {
    if (value) showFamily(value, (path) => resourceAddress(engineManifest(), path))
  }, [value])

  const choose = (family: string) => {
    setRecent(withRecent(recent, family))
    onPick(family)
  }
  /** A family typed or picked: the one it names (any case), else the first that starts with it. */
  const commit = (text: string) => {
    const typed = text.trim().toLowerCase()
    if (!typed || typed === (value ?? '').toLowerCase()) return
    const row = known.get(typed) ?? list.find((item) => item.family.toLowerCase().startsWith(typed))
    if (row) choose(row.family)
  }
  const loadFile = async () => {
    const doc = session.doc
    const file = await host.pick('font', FONT_FILES)
    if (!file || !doc) return
    try {
      const families = await loadFontFile(doc, file.name, new Uint8Array(file.bytes))
      if (!families.length) return void toast('error', t('type.notAFont', { name: file.name }))
      toast('success', t('type.fontLoaded', { families: families.join(', ') }))
      setRecent(withRecent(recent, families[0]))
      onPick(families[0])
    } catch (error) {
      report(t('type.notAFont', { name: file.name }), error)
    }
  }
  const face = (family: string) => ({ fontFamily: `"${family}", var(--kit-font-sans), sans-serif` })
  const option = (prefix: string, group: string) => (item: { family: string; state: FontState }) => ({
    value: item.family,
    group,
    label: (
      <span className="vector-font-row">
        <span className="vector-font-name" style={face(item.family)}>
          {item.family}
        </span>
        <span className="vector-font-sample" style={face(item.family)} aria-hidden="true">
          Aa 永
        </span>
        {item.state === 'missing' ? <span className="vector-font-state">{t('type.missing')}</span> : null}
      </span>
    ),
    testId: `${testId}-${prefix}-${item.family.replace(/\s+/g, '-')}`,
  })
  return (
    <span ref={field} className="vector-font-field">
      <ComboInput
        value={value ?? ''}
        placeholder={value === null ? t('paint.mixed') : undefined}
        options={[...recentRows.map(option('recent', t('type.recent'))), ...list.map(option('font', t('type.allFonts')))]}
        onCommit={commit}
        label={label}
        size="xs"
        disabled={disabled}
        filter
        search={{ placeholder: t('type.searchFonts'), results: (query) => list.filter((item) => item.family.toLowerCase().includes(query.toLowerCase())).map(option('font', t('type.allFonts'))) }}
        emptyText={t('type.noFonts')}
        footer={
          host.can
            ? (close) => (
                <Button
                  variant="ghost"
                  size="xs"
                  className="vector-font-load"
                  onClick={() => {
                    close()
                    void loadFile()
                  }}
                  data-testid={`${testId}-load`}
                >
                  {t('type.loadFont')}
                </Button>
              )
            : undefined
        }
        onDone={() => {
          if (field.current) toWorkspace(field.current)
        }}
        className="vector-font-combo"
        testId={testId}
      />
    </span>
  )
}
