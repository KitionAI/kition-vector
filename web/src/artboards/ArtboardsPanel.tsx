import { useRef, useState } from 'react'
import { ChevronDownIcon as ChevronDown, ChevronUpIcon as ChevronUp, CopyIcon as Copy, EllipsisIcon as Ellipsis, PlusIcon as Plus, SettingsIcon as Settings, TrashIcon as Trash } from '@kition/tessera/icons/react'
import { IconButton, MenuButton, MenuItem, MenuSeparator, PanelFooter, useKitEditor, useReadOnly } from '@kition/sdk/editor'
import { ListBox } from '@kition/tessera/ui'
import { useDialogs } from '../dialogs/DialogHost'
import type { VectorInfo } from '../vector'
import { useArtboardNav } from './nav'
import { reorderTarget } from './order'

/**
 * The Artboards panel: every artboard by number and name. A click makes
 * it the active artboard, a double-click on its number fits it in the window and on its name
 * renames it (as Enter does), the gear opens Artboard Options; a row dragged up or down (or the
 * arrows below) changes the artboards' order; New, Duplicate and Delete below, and the panel menu.
 * The list is Tessera's `ListBox`: Up and Down make the next artboard the active one, F2 renames
 * it too; the keys the list uses stay in it.
 */
export function ArtboardsPanel({ info }: { info: VectorInfo }) {
  const { run, t, phrase, byId, enabled } = useKitEditor()
  const readOnly = useReadOnly()
  const dialogs = useDialogs()
  const nav = useArtboardNav()
  const [renaming, setRenaming] = useState<number | null>(null)
  const dragging = useRef<number | null>(null)
  const count = info.artboards.length
  const active = Math.min(nav.active, Math.max(0, count - 1))
  const activeId = info.artboards[active]?.id
  const title = (command: string) => phrase(byId.get(command)?.title ?? command)
  const can = (command: string) => !readOnly && enabled(command)

  const rename = (index: number, text: string | null) => {
    setRenaming(null)
    const board = info.artboards[index]
    const name = text?.trim()
    if (board && name && name !== board.name) void run('artboard.setProps', { id: board.id, name })
  }
  const reorder = (from: number, to: number) => {
    if (to < 0 || to >= count || to === from) return
    const board = info.artboards[from]
    if (!board) return
    void run('artboard.reorder', { id: board.id, to }).then((done) => {
      if (done !== null) nav.setActive(to)
    })
  }

  return (
    <div className="vector-artboards" data-testid="vector-artboards-panel">
      <ListBox
        className="vector-artboards-list"
        label={phrase('Artboards')}
        rows={info.artboards.map((board, index) => ({
          key: String(index),
          text: board.name,
          lead: (
            <span
              className="vector-artboard-number"
              title={phrase('Fit Artboard in Window')}
              onDoubleClick={(event) => {
                event.stopPropagation()
                nav.show(index)
              }}
              data-testid={`vector-artboard-number-${index}`}
            >
              {index + 1}
            </span>
          ),
          label: (
            <span className="vector-layer-name" title={board.name} data-testid={`vector-artboard-name-${index}`}>
              {board.name}
            </span>
          ),
          trailing: <IconButton icon={Settings} label={phrase('Artboard Options')} disabled={!can('artboard.setProps')} tabIndex={-1} onClick={() => dialogs.artboardOptions(index)} data-testid={`vector-artboard-options-${index}`} />,
          testId: `vector-artboard-row-${index}`,
        }))}
        selected={[String(active)]}
        onSelect={(_, { key }) => {
          if (key !== null) nav.setActive(Number(key))
        }}
        onActivate={(key) => {
          if (!readOnly) setRenaming(Number(key))
        }}
        onRenameRequest={(key) => {
          if (!readOnly) setRenaming(Number(key))
        }}
        renaming={renaming === null ? null : String(renaming)}
        onRename={(key, text) => rename(Number(key), text)}
        renameLabel={t('layers.rename')}
        renameTestId={renaming === null ? undefined : `vector-artboard-rename-${renaming}`}
        rowHeight={26}
        draggable={!readOnly}
        dropPositions="between"
        onDragStart={(key, event) => {
          dragging.current = Number(key)
          event.dataTransfer.effectAllowed = 'move'
          event.dataTransfer.setData('text/plain', info.artboards[Number(key)]?.name ?? '')
        }}
        onDragEnd={() => {
          dragging.current = null
        }}
        canDrop={(target) => dragging.current !== null && target.key !== null}
        onDrop={(target) => {
          const from = dragging.current
          dragging.current = null
          if (from === null || target.key === null) return
          reorder(from, reorderTarget(from, Number(target.key), target.position === 'before' ? 0 : 1))
        }}
        testId="vector-artboards-list"
      />
      <PanelFooter
        start={
          <>
            <IconButton icon={ChevronUp} label={t('artboards.moveUp')} disabled={readOnly || active === 0} onClick={() => reorder(active, active - 1)} data-testid="vector-artboard-up" />
            <IconButton icon={ChevronDown} label={t('artboards.moveDown')} disabled={readOnly || active >= count - 1} onClick={() => reorder(active, active + 1)} data-testid="vector-artboard-down" />
          </>
        }
        end={
          <>
            <IconButton
              icon={Plus}
              label={title('artboard.new')}
              disabled={!can('artboard.new')}
              onClick={() => void run('artboard.new', {}).then((done) => done !== null && nav.setActive(count))}
              data-testid="vector-artboard-new"
            />
            <IconButton
              icon={Copy}
              label={title('artboard.duplicate')}
              disabled={!can('artboard.duplicate')}
              onClick={() => void run('artboard.duplicate', { id: activeId }).then((done) => done !== null && nav.setActive(count))}
              data-testid="vector-artboard-duplicate"
            />
            <IconButton
              icon={Trash}
              label={title('artboard.delete')}
              disabled={!can('artboard.delete') || count < 2}
              onClick={() => void run('artboard.delete', { id: activeId }).then((done) => done !== null && nav.setActive(Math.max(0, active - 1)))}
              data-testid="vector-artboard-delete"
            />
            <MenuButton align="end" trigger={({ toggle }) => <IconButton icon={Ellipsis} label={t('artboards.menu')} onClick={toggle} data-testid="vector-artboards-menu" />}>
              <MenuItem label={title('artboard.new')} disabled={!can('artboard.new')} onSelect={() => void run('artboard.new', {})} testId="vector-artboards-menu-new" />
              <MenuItem label={title('artboard.duplicate')} disabled={!can('artboard.duplicate')} onSelect={() => void run('artboard.duplicate', { id: activeId })} testId="vector-artboards-menu-duplicate" />
              <MenuItem label={title('artboard.delete')} disabled={!can('artboard.delete') || count < 2} onSelect={() => void run('artboard.delete', { id: activeId })} testId="vector-artboards-menu-delete" />
              <MenuItem label={t('layers.rename')} disabled={readOnly} onSelect={() => setRenaming(active)} testId="vector-artboards-menu-rename" />
              <MenuSeparator />
              <MenuItem label={title('artboard.convertToArtboards')} disabled={!can('artboard.convertToArtboards')} onSelect={() => void run('artboard.convertToArtboards', {})} testId="vector-artboards-menu-convert" />
              <MenuItem label={title('artboard.rearrange')} disabled={!can('artboard.rearrange')} onSelect={() => dialogs.invoke('artboard.rearrange')} testId="vector-artboards-menu-rearrange" />
              <MenuItem label={title('artboard.fitToArt')} disabled={!can('artboard.fitToArt')} onSelect={() => void run('artboard.fitToArt', { id: activeId })} testId="vector-artboards-menu-fit-art" />
              <MenuItem label={title('artboard.fitToSelection')} disabled={!can('artboard.fitToSelection')} onSelect={() => void run('artboard.fitToSelection', { id: activeId })} testId="vector-artboards-menu-fit-selection" />
              <MenuSeparator />
              <MenuItem label={phrase('Artboard Options')} disabled={!can('artboard.setProps')} onSelect={() => dialogs.artboardOptions(active)} testId="vector-artboards-menu-options" />
            </MenuButton>
          </>
        }
      />
    </div>
  )
}
