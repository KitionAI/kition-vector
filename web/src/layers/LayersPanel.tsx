import { useEffect, useMemo, useRef, useState, type KeyboardEvent as ReactKeyboardEvent, type MouseEvent as ReactMouseEvent } from 'react'
import {
  CircleIcon as Circle,
  CrosshairIcon as Crosshair,
  EllipsisIcon as Ellipsis,
  LockIcon as Lock,
  LockOpenIcon as LockOpen,
  PlusIcon as Plus,
  SquareDashedIcon as SquareDashed,
  SquareIcon as Square,
  SquarePlusIcon as SquarePlus,
  TrashIcon as Trash,
} from '@kition/tessera/icons/react'
import { ContextMenu, EyeButton, IconButton, MenuButton, MenuItem, MenuSeparator, PanelFooter, useKitEditor, useReadOnly } from '@kition/sdk/editor'
import { TreeView, type ListDropTarget, type ListHandle, type ListSelectHow } from '@kition/tessera/ui'
import { useDialogs } from '../dialogs/DialogHost'
import type { VectorInfo, VectorNode } from '../vector'
import { ancestorsOf, canDrop, dropPlace, findNode, objectsAmong, openByDefault, selectionMarks, shownName, visibleRows, type Row } from './tree'
import { layerOptionsDialog } from './options'

/** A row's height in CSS pixels (the list draws only the rows in view). */
const ROW_HEIGHT = 26

/** The engine's places (`layer.move`) for Tessera's drop positions, and back. */
const PLACE = { before: 'above', inside: 'inside', after: 'below' } as const
const POSITION = { above: 'before', inside: 'inside', below: 'after' } as const

/** The panel menu's rows: engine commands, in menu order; `---` separates. */
const PANEL_MENU = [
  'layer.new',
  'layer.newSublayer',
  'layer.duplicate',
  'layer.delete',
  'layer.setProps',
  '---',
  'layer.clippingMask.toggle',
  'layer.locate',
  'layer.collectInNew',
  'layer.releaseToLayers',
  'layer.releaseToLayersBuild',
  'layer.reverse',
  '---',
  'layer.toggleTracing',
  'layer.merge',
  'layer.flatten',
  '---',
  'layer.pasteRemembersLayers',
] as const

/** A row's right-click menu: what acts on it and the rows around it (short enough for a small window). */
const ROW_MENU = [
  'layer.setProps',
  'layer.duplicate',
  'layer.delete',
  '---',
  'layer.new',
  'layer.newSublayer',
  'layer.collectInNew',
  '---',
  'layer.hideOthers',
  'layer.lockOthers',
  'layer.outlineOthers',
  'layer.showAll',
  'layer.unlockAll',
  'layer.previewAll',
] as const

/**
 * The Layers panel: the drawing's tree (layer → sublayer → group →
 * object) with an eye, a lock and a disclosure triangle on every row, the layer's colour, the
 * name (double-click, F2 or Enter renames it), the target circle and the selection square in the
 * layer's colour. A click highlights a row (a layer becomes the current layer; an object is
 * selected too), Shift a range and Cmd one more, among rows of its kind (layers or objects); a row
 * dragged lands above, below or inside another (one undo step, Alt copies); right-click opens the
 * panel's menu on it. The rows are Tessera's `TreeView`, which draws only the rows in view; a
 * layer of hundreds of objects opens closed.
 */
export function LayersPanel({ info }: { info: VectorInfo }) {
  const editor = useKitEditor()
  const { run, t, phrase, byId, enabled } = editor
  const readOnly = useReadOnly()
  const dialogs = useDialogs()
  const [open, setOpen] = useState<ReadonlyMap<number, boolean>>(() => new Map())
  const [renaming, setRenaming] = useState<number | null>(null)
  const [menuAt, setMenuAt] = useState<{ x: number; y: number } | null>(null)
  const list = useRef<ListHandle>(null)

  // A row the person has not opened or closed keeps the state it had when it first showed: a layer
  // that grows past hundreds of objects while open stays open.
  const firstSeen = useRef(new Map<number, boolean>())
  const rows = useMemo(() => {
    const opened = new Map(firstSeen.current)
    const remember = (nodes: readonly VectorNode[]) => {
      for (const node of nodes) {
        if (!opened.has(node.id) && node.children.length) {
          opened.set(node.id, openByDefault(node))
          firstSeen.current.set(node.id, openByDefault(node))
        }
        remember(node.children)
      }
    }
    remember(info.layers)
    for (const [id, state] of open) opened.set(id, state)
    return visibleRows(info.layers, opened)
  }, [info.layers, open])
  const byKey = useMemo(() => new Map(rows.map((row) => [String(row.node.id), row])), [rows])
  const marks = useMemo(() => selectionMarks(info.layers, info.selection), [info.layers, info.selection])
  const highlighted = useMemo(() => new Set(info.layerRows), [info.layerRows])

  // Locate Object, a new layer or sublayer, a row dropped inside another: the layers around the row
  // open and it scrolls into view, once the drawing holds it (a new layer arrives after the answer).
  const [located, setLocated] = useState<number | null>(null)
  useEffect(() => {
    if (located === null) return
    const above = ancestorsOf(info.layers, located)
    if (above === null) return
    const closed = above.filter((ancestor) => !(open.get(ancestor) ?? firstSeen.current.get(ancestor) ?? true))
    if (closed.length) {
      setOpen((current) => {
        const next = new Map(current)
        for (const ancestor of closed) next.set(ancestor, true)
        return next
      })
      return
    }
    if (!byKey.has(String(located))) return
    setLocated(null)
    list.current?.scrollTo(String(located))
  }, [located, info.layers, open, byKey])
  const reveal = (id: number) => setLocated(id)

  const toggleOpen = (row: Row, to: boolean, deep: boolean) => {
    setOpen((current) => {
      const next = new Map(current)
      next.set(row.node.id, to)
      if (deep) {
        const walk = (node: VectorNode) => {
          for (const child of node.children) {
            if (child.children.length) next.set(child.id, to)
            walk(child)
          }
        }
        walk(row.node as VectorNode)
      }
      return next
    })
  }

  /**
   * The list's selection gesture on a row: one row highlights it (and selects it on the canvas when
   * it is an object; a layer becomes the current one), Cmd adds or takes one away, Shift (and
   * Cmd+A in the list) highlights the run the list gives and selects the objects in it.
   */
  const choose = async (keys: readonly string[], key: string | null, how: ListSelectHow) => {
    if (how === 'range' || how === 'all') {
      const ids = keys.map(Number)
      if (!ids.length) return
      await run('layer.highlight', { ids, mode: 'set' })
      const objects = objectsAmong(info.layers, ids)
      if (objects.length) await run('select.set', { ids: objects })
      return
    }
    const row = key === null ? undefined : byKey.get(key)
    if (!row) return
    const id = row.node.id
    if (how === 'toggle') {
      await run('layer.highlight', { ids: [id], mode: 'toggle' })
      if (row.node.kind !== 'Layer') {
        const selected = info.selection.includes(id) ? info.selection.filter((other) => other !== id) : [...info.selection, id]
        await run(selected.length ? 'select.set' : 'edit.deselectAll', selected.length ? { ids: selected } : {})
      }
      return
    }
    if (row.node.kind !== 'Layer') await run('select.set', { ids: [id] })
    await run('layer.setCurrent', { id })
  }

  /** Where a row dragged over `key` at `fraction` of its height lands (below the last row: under it). */
  const dropAt = (key: string | null, fraction: number): ListDropTarget | null => {
    const row = key === null ? rows.at(-1) : byKey.get(key)
    if (!row) return null
    return { key: String(row.node.id), position: POSITION[dropPlace(row.node, key === null ? 1 : fraction)] }
  }
  // The highlighted rows move together when the one dragged is among them.
  const carried = (key: string) => {
    const id = Number(key)
    return (highlighted.has(id) && highlighted.size > 1 ? [...highlighted] : [id]).map(String)
  }

  // The eye column: a press shows or hides a row, a sweep down the column gives the others the same.
  const sweepTo = useRef(true)
  const setVisible = (node: VectorNode, visible: boolean) => {
    if (node.visible !== visible) void run('layer.setProps', { id: node.id, hidden: !visible })
  }

  const rename = (id: number) => {
    if (!readOnly && findNode(info.layers, id)) setRenaming(id)
  }
  const finishRename = (key: string, text: string | null) => {
    setRenaming(null)
    const node = findNode(info.layers, Number(key))
    const name = text?.trim()
    if (node && name && text !== node.name) void run('layer.setProps', { id: node.id, name })
  }

  /** Layer Options… (a layer) or the object's options (name, show, lock) for the highlighted row. */
  const options = (id: number | null = panelRow(info)) => {
    const node = id === null ? null : findNode(info.layers, id)
    if (!node || readOnly) return
    dialogs.ask(layerOptionsDialog(node as VectorNode, phrase(node.kind === 'Layer' ? 'Layer Options' : 'Options'), 'layer.options'))
  }

  const runRow = (command: string) => {
    switch (command) {
      case 'layer.setProps':
        return options()
      // New Layer, New Sublayer and Locate Object answer the row's id (`{"id": …}`): it is revealed.
      case 'layer.new':
      case 'layer.newSublayer':
      case 'layer.locate':
        return void run(command, {}).then((done) => {
          const id = answeredId(done)
          if (id !== null) reveal(id)
        })
      default:
        return void run(command, {})
    }
  }
  const optionsLabel = () => {
    const id = panelRow(info)
    const node = id === null ? null : findNode(info.layers, id)
    return node && node.kind !== 'Layer' ? `${phrase('Options')}…` : phrase(byId.get('layer.setProps')?.title ?? 'Layer Options…')
  }
  const menuRows = (rowsOf: readonly string[], testPrefix: string) =>
    rowsOf.map((command, index) =>
      command === '---' ? (
        <MenuSeparator key={`sep-${index}`} />
      ) : (
        <MenuItem
          key={command}
          label={command === 'layer.setProps' ? optionsLabel() : phrase(byId.get(command)?.title ?? command)}
          disabled={readOnly || !enabled(command)}
          checked={command === 'layer.pasteRemembersLayers' ? info.pasteRemembersLayers : command === 'layer.toggleTracing' ? isTracing(info) : undefined}
          onSelect={() => runRow(command)}
          testId={`${testPrefix}-${command}`}
        />
      ),
    )

  const layerCount = info.layers.length
  const selectedRow = info.layerRows.at(-1) ?? null
  const chosen = rows.filter((row) => highlighted.has(row.node.id) || marks.get(row.node.id) === 'self').map((row) => String(row.node.id))
  return (
    <div className="vector-layers" data-testid="vector-layers-panel">
      <TreeView
        className="vector-layers-list"
        label={phrase('Layers')}
        selection="multiple"
        handle={list}
        rows={rows.map((row) => {
          const { node } = row
          const mark = marks.get(node.id)
          const isLayer = node.kind === 'Layer'
          const name = shownName(node.name, node.kind, phrase)
          return {
            key: String(node.id),
            // The row's accessible name and type-ahead text is the name shown; a rename starts from the engine's.
            text: renaming === node.id ? node.name : name,
            kind: isLayer ? 'layer' : 'object',
            depth: row.depth,
            expanded: row.expandable ? row.expanded : undefined,
            muted: !node.visible || row.hiddenAbove,
            className: 'vector-layer-row',
            start: (
              <>
                <span className="vector-layer-eye" data-above={row.hiddenAbove ? 'true' : undefined}>
                  <EyeButton
                    visible={node.visible}
                    label={node.visible ? t('hideLayer') : t('showLayer')}
                    onPress={(alt) => {
                      if (readOnly) return
                      if (alt && isLayer) return void run('layer.hideOthers', { ids: [node.id] })
                      sweepTo.current = !node.visible
                      setVisible(node as VectorNode, sweepTo.current)
                    }}
                    sweep={{
                      id: String(node.id),
                      group: 'vector-layers',
                      onOver: (other) => {
                        const target = findNode(info.layers, Number(other))
                        if (target && !readOnly) setVisible(target as VectorNode, sweepTo.current)
                      },
                    }}
                    tabIndex={-1}
                    testId={`vector-layer-visibility-${node.id}`}
                  />
                </span>
                <span className="vector-layer-lock" data-above={row.lockedAbove ? 'true' : undefined}>
                  <IconButton
                    icon={node.locked ? Lock : LockOpen}
                    label={node.locked ? t('layers.unlock') : t('layers.lock')}
                    pressed={node.locked}
                    disabled={readOnly}
                    tabIndex={-1}
                    onClick={(event) => {
                      if (event.altKey && isLayer) void run('layer.lockOthers', { ids: [node.id] })
                      else void run('layer.setProps', { id: node.id, locked: !node.locked })
                    }}
                    data-testid={`vector-layer-lock-${node.id}`}
                  />
                </span>
                <span className="vector-layer-color" style={{ background: row.color ?? 'transparent' }} aria-hidden="true" />
              </>
            ),
            label: (
              <span
                className="vector-layer-name"
                data-layer={isLayer ? 'true' : undefined}
                onDoubleClick={(event) => {
                  event.stopPropagation()
                  rename(node.id)
                }}
                title={name}
                data-testid={`vector-layer-name-${node.id}`}
              >
                {name}
              </span>
            ),
            trailing: (
              <>
                <IconButton
                  icon={Circle}
                  size="5xs"
                  className="vector-layer-target"
                  data-targeted={info.targetObject === node.id || mark === 'self' ? 'true' : undefined}
                  label={t('layers.target')}
                  tabIndex={-1}
                  disabled={readOnly}
                  onClick={(event) => void run('layer.target', { id: node.id, ...(event.shiftKey ? { add: true } : {}) })}
                  data-testid={`vector-layer-target-${node.id}`}
                />
                <IconButton
                  icon={Square}
                  size="5xs"
                  className="vector-layer-select"
                  data-mark={mark}
                  style={{ color: mark ? (row.color ?? 'var(--kit-primary)') : undefined }}
                  label={t('layers.selectArt')}
                  tabIndex={-1}
                  onClick={(event) => void run('layer.selectAll', { id: node.id, ...(event.shiftKey ? { add: true } : {}) })}
                  data-testid={`vector-layer-select-${node.id}`}
                />
              </>
            ),
            testId: `vector-layer-${node.id}`,
            toggleTestId: `vector-layer-toggle-${node.id}`,
          }
        })}
        rowHeight={ROW_HEIGHT}
        virtual
        // A press on a row selects it and leaves the keyboard where it was (the canvas keeps its
        // keys, as before the list was Tessera's); Tab still brings the keyboard into the list.
        keepFocus
        // The row with the keyboard went (deleted, folded away): the list keeps it, on the row that
        // took its place.
        onFocusLost={() => list.current?.focus()}
        indent={12}
        selected={chosen}
        onSelect={(keys, { key, how }) => void choose(keys, key, how)}
        onToggle={(key, to, { deep }) => {
          const row = byKey.get(key)
          if (row) toggleOpen(row, to, deep)
        }}
        // Enter renames, as F2 does; a double-click renames on the name only (above).
        onActivate={(key, event) => {
          if (event.type === 'keydown') rename(Number(key))
        }}
        onRenameRequest={(key) => rename(Number(key))}
        renaming={renaming === null ? null : String(renaming)}
        onRename={finishRename}
        renameLabel={t('layers.rename')}
        renameTestId={renaming === null ? undefined : `vector-layer-rename-${renaming}`}
        onContextMenu={(_key, event: ReactMouseEvent | ReactKeyboardEvent) => {
          const box = event.target instanceof Element ? event.target.getBoundingClientRect() : null
          setMenuAt('clientX' in event ? { x: event.clientX, y: event.clientY } : { x: box?.left ?? 0, y: box?.bottom ?? 0 })
        }}
        dropPositions="any"
        resolveDrop={({ key, fraction }) => dropAt(key, fraction)}
        pointerDrag={
          readOnly
            ? undefined
            : {
                keys: carried,
                canDrop: (target, drag) => target.key !== null && canDrop(info.layers, drag.keys.map(Number), Number(target.key), PLACE[target.position]),
                onDrop: (target, drag) => {
                  if (target.key === null) return
                  const into = Number(target.key)
                  const place = PLACE[target.position]
                  void run('layer.move', { ids: drag.keys.map(Number), to: into, place, ...(drag.event.altKey ? { copy: true } : {}) }).then((done) => {
                    if (done !== null && place === 'inside') reveal(into)
                  })
                },
              }
        }
        testId="vector-layers-list"
      />
      <PanelFooter
        start={
          <span className="vector-layers-count" data-testid="vector-layers-count">
            {t(layerCount === 1 ? 'layers.countOne' : 'layers.count', { count: layerCount })}
          </span>
        }
        end={
          <>
            <IconButton icon={Crosshair} label={phrase('Locate Object')} disabled={readOnly || !enabled('layer.locate')} onClick={() => runRow('layer.locate')} data-testid="vector-layer-locate" />
            <IconButton icon={SquareDashed} label={phrase(byId.get('layer.clippingMask.toggle')?.title ?? 'Make/Release Clipping Mask')} disabled={readOnly || !enabled('layer.clippingMask.toggle')} onClick={() => runRow('layer.clippingMask.toggle')} data-testid="vector-layer-clip" />
            <IconButton icon={SquarePlus} label={t('layers.newSublayer')} disabled={readOnly || !enabled('layer.newSublayer')} onClick={() => runRow('layer.newSublayer')} data-testid="vector-new-sublayer" />
            <IconButton icon={Plus} label={t('newLayer')} disabled={readOnly || !enabled('layer.new')} onClick={() => runRow('layer.new')} data-testid="vector-new-layer" />
            <IconButton icon={Trash} label={t('layers.delete')} disabled={readOnly || !enabled('layer.delete') || (selectedRow === null && layerCount < 2)} onClick={() => runRow('layer.delete')} data-testid="vector-delete-layer" />
            <MenuButton align="end" trigger={({ toggle }) => <IconButton icon={Ellipsis} label={t('layers.menu')} onClick={toggle} data-testid="vector-layers-menu" />}>
              {menuRows(PANEL_MENU, 'vector-layers-menu')}
            </MenuButton>
          </>
        }
      />
      <ContextMenu at={menuAt} onClose={() => setMenuAt(null)} label={phrase('Layers')} testId="vector-layers-context">
        <MenuItem label={t('layers.rename')} disabled={readOnly || selectedRow === null} onSelect={() => {
          if (selectedRow !== null) rename(selectedRow)
        }} testId="vector-layers-context-rename" />
        <MenuSeparator />
        {menuRows(ROW_MENU, 'vector-layers-context')}
      </ContextMenu>
    </div>
  )
}

/** The `id` a command answered (its result is JSON text), or null. */
function answeredId(done: string | null): number | null {
  if (!done) return null
  try {
    const id = (JSON.parse(done) as { id?: unknown } | null)?.id
    return typeof id === 'number' ? id : null
  } catch {
    return null
  }
}

/** Whether the highlighted rows' layer (else the current layer) is a tracing layer: Tracing's check mark. */
function isTracing(info: VectorInfo) {
  const id = panelRow(info)
  const node = id === null ? null : findNode(info.layers, id)
  return node?.kind === 'Layer' ? (node as VectorNode).tracing : false
}

/**
 * The row the panel's Options and Tracing act on: the last highlighted row, else the layer of the
 * first selected object, else the top layer (the engine's own fallback is its current layer, which
 * the inspect does not report yet).
 */
function panelRow(info: VectorInfo): number | null {
  const last = info.layerRows.at(-1)
  if (last !== undefined) return last
  const first = info.selection[0]
  if (first !== undefined) {
    const above = ancestorsOf(info.layers, first)
    if (above?.length) return above[0]
  }
  return info.layers[0]?.id ?? null
}
