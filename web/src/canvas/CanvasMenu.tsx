import { ArrowLeftIcon as ArrowLeft } from '@kition/tessera/icons/react'
import { ContextMenu, IconButton, MenuItem, MenuSeparator, clipboardItems, useKitEditor, type ContextMenuPoint } from '@kition/sdk/editor'
import type { ContextRow } from './contextRows'

/** The rows the shared clipboard rows draw (KitCommon CM-S4), by the row of `clipboardItems` each is. */
const CLIPBOARD = { 'edit.cut': 'cut', 'edit.copy': 'copy', 'edit.paste': 'paste' } as const

/**
 * The canvas's right-click menu at `at`: `rows` as `contextRows` gave
 * them, each label in the editor's language, a command the engine refuses now greyed. With
 * something selected it starts with the shared Cut, Copy, Paste and Delete (KitCommon CM-S4),
 * which reach the system clipboard as the menus' rows do. A choice goes to `onChoose`; a press
 * outside, Escape or a choice closes it.
 */
export function CanvasMenu({ at, rows, onChoose, onClose }: { at: ContextMenuPoint | null; rows: readonly ContextRow[]; onChoose: (row: Extract<ContextRow, { kind: 'item' }>) => void; onClose: () => void }) {
  const { enabled, phrase, t } = useKitEditor()
  type Item = Extract<ContextRow, { kind: 'item' }>
  const first = rows.findIndex((row) => row.kind === 'separator')
  const lead = (first < 0 ? rows : rows.slice(0, first)) as readonly ContextRow[]
  const clipboard = lead.length > 0 && lead.every((row) => row.kind === 'item' && row.command in CLIPBOARD) ? (lead as readonly Item[]) : null
  const own = clipboard ? rows.slice(first < 0 ? rows.length : first + 1) : rows
  const shared = (command: keyof typeof CLIPBOARD) => {
    const row = clipboard?.find((item) => item.command === command)
    return row ? { onSelect: () => onChoose(row), disabled: !enabled(command) } : false
  }
  return (
    <ContextMenu at={at} onClose={onClose} label={t('canvasMenu')} testId="vector-canvas-menu">
      {clipboard ? clipboardItems({ cut: shared('edit.cut'), copy: shared('edit.copy'), paste: shared('edit.paste') }) : null}
      {own.map((row, index) =>
        row.kind === 'separator' ? (
          <MenuSeparator key={`sep-${index}`} />
        ) : (
          <MenuItem key={`${row.command}-${index}`} label={row.own ? t(row.label) : phrase(row.label)} disabled={!enabled(row.command)} onSelect={() => onChoose(row)} testId={`vector-canvas-menu-${row.command.replace(/[:.]/g, '-')}`} />
        ),
      )}
    </ContextMenu>
  )
}

/**
 * Isolation mode's bar over the canvas: the path to the isolated group
 * (its layer, then each group), and a button back out; Escape and a double-click on the
 * pasteboard leave it too.
 */
export function IsolationBar({ path, onExit }: { path: readonly string[]; onExit: () => void }) {
  const { t } = useKitEditor()
  return (
    <div className="vector-isolation" data-testid="vector-isolation" role="navigation" aria-label={t('isolation.bar')}>
      <IconButton icon={ArrowLeft} label={t('isolation.exit')} onClick={onExit} data-testid="vector-isolation-exit" />
      <span className="vector-isolation-path">
        {path.map((name, index) => (
          <span key={`${name}-${index}`} className="vector-isolation-step" data-current={index === path.length - 1 || undefined}>
            {index ? <span className="vector-isolation-sep" aria-hidden="true">›</span> : null}
            {name}
          </span>
        ))}
      </span>
    </div>
  )
}
