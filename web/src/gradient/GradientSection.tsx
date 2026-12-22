import { useRef, useState, type PointerEvent as ReactPointerEvent } from 'react'
import { ArrowLeftRightIcon as ArrowLeftRight, TrashIcon as Trash } from '@kition/tessera/icons/react'
import { Button, IconButton, PanelSection, Segmented, useKitEditor, useReadOnly } from '@kition/sdk/editor'
import { GradientStops } from '@kition/tessera/ui'
import { useColorPicker } from '../color/ColorPickerHost'
import { colorCmyk, colorParam, type Proxies } from '../color/paint'
import { PaintChip, PanelNumber } from '../panels/fields'
import { useProxies } from '../panels/usePaint'
import { useLive } from '../panels/useLive'
import type { VectorInfo } from '../vector'
import { addStop, engineStops, fromPaint, MIDPOINT_MAX, MIDPOINT_MIN, moveStop, removeStop, reversed, setMidpoint, setStop, type GradientDraft, type GradientKind } from './gradient'

/** How far (px) above or below the bar a dragged stop is taken away on release. */
const DRAG_OFF = 28

/** The gradient behind the proxy in front, as `paint.proxies` answers it. */
export function activeGradient(proxies: Proxies | null) {
  const stroke = proxies?.fillActive === false
  return { stroke, draft: fromPaint(stroke ? proxies?.stroke : proxies?.fill) }
}

/**
 * Properties › Gradient: the gradient behind the Fill or Stroke proxy in
 * front, of the selection (or of what new art gets). Its type, angle, a ramp with its colour stops
 * (Tessera's GradientStops: a press under the ramp adds one there and drags it on, a click on the ramp
 * adds one, a stop drags along it and off it, above or below, to go, a diamond moves the midpoint
 * between two; a stop takes the keyboard: arrows move it, Delete removes it, Enter or a double-click
 * opens its colour; Escape during a drag puts it back), the selected stop's colour (the Color
 * Picker), opacity and location, and Reverse. Every edit is `paint.editGradient`, which keeps the gradient where it is on the
 * objects; a drag or a colour chosen in the picker shows live and leaves one history step. Setting a
 * stop's colour never replaces the gradient with a flat colour.
 */
export function GradientSection({ info }: { info: VectorInfo }) {
  const { run, phrase: p, t } = useKitEditor()
  const readOnly = useReadOnly()
  const proxies = useProxies(info)
  const pick = useColorPicker()
  const live = useLive()
  const { stroke, draft: engineDraft } = activeGradient(proxies)
  // The draft a gesture works on: its stops keep their order (each stop's key is its place in it) while
  // one is dragged past another; the engine gets them sorted. Without a gesture it is the engine's
  // draft, sorted, so a key is also the stop's place on the bar.
  const [dragging, setDragging] = useState<GradientDraft | null>(null)
  const [selected, setSelected] = useState(0)
  const work = useRef<GradientDraft | null>(null)
  // A live gesture not ended yet (`added`: it began by adding a stop, which a release keeps).
  const pending = useRef<{ added: boolean } | null>(null)
  const pressing = useRef(false)
  const draft = dragging ?? engineDraft
  const index = draft ? Math.min(selected, draft.stops.length - 1) : 0
  const stop = draft?.stops[index]
  const selectedKey = useRef(index)
  selectedKey.current = index

  const edit = (params: Record<string, unknown>) => void run('paint.editGradient', { stroke, ...params })
  const stopsOf = (next: GradientDraft) => ({ stroke, stops: engineStops(next) })
  const sortedPlace = (next: GradientDraft, key: number) => {
    const moved = next.stops[key]
    return moved ? Math.max(0, [...next.stops].sort((a, b) => a.position - b.position).indexOf(moved)) : 0
  }
  const base = () => work.current ?? draft
  const show = (next: GradientDraft) => {
    work.current = next
    setDragging(next)
  }
  const done = (key: number | null) => {
    work.current = null
    pending.current = null
    if (key !== null) setSelected(key)
    setDragging(null)
  }
  /** The gesture's last draft as one history step; the stop `key` stays chosen where it sorts. */
  const commit = (next: GradientDraft, key: number | null) => {
    pending.current = null
    const place = key === null ? null : sortedPlace(next, key)
    void live.commit('paint.editGradient', stopsOf(next)).finally(() => done(place))
  }
  const preview = (next: GradientDraft, added = false) => {
    show(next)
    pending.current = { added: added || pending.current?.added === true }
    live.set('paint.editGradient', stopsOf(next))
  }
  const cancel = () => {
    void live.cancel().finally(() => done(null))
    pending.current = null
  }

  const moveTo = (key: string, at: number, final: boolean) => {
    const from = base()
    const k = Number(key)
    if (!from || !from.stops[k]) return
    const next = { ...from, stops: from.stops.map((item, i) => (i === k ? { ...item, position: at } : item)) }
    if (final) commit(next, k)
    else preview(next)
  }
  /**
   * A click on the bar, or a press under it: a stop of the colour the gradient has there. The press
   * drags it on (Tessera's `trackAdds`) and a release keeps it, one step; a click adds it, one step.
   */
  const add = (at: number) => {
    const from = base()
    if (readOnly || !from) return undefined
    const added = addStop(from, at)
    setSelected(added.index)
    if (!pressing.current) {
      edit({ stops: engineStops(added.draft) })
      return undefined
    }
    preview(added.draft, true)
    return String(added.index)
  }
  const remove = (key: string) => {
    const from = base()
    const fewer = from ? removeStop(from, Number(key)) : null
    if (!fewer) return
    setSelected(0)
    if (pending.current?.added) cancel()
    else if (pending.current) commit(fewer, null)
    else edit({ stops: engineStops(fewer) })
  }
  const moveMidpoint = (segment: number, fraction: number, final: boolean) => {
    const from = base()
    if (!from) return
    const next = setMidpoint(from, segment, fraction)
    if (final) commit(next, null)
    else preview(next)
  }
  /**
   * A press on the bar's parts: once it is let go of, a gesture Tessera ended without a final value
   * (a stop or midpoint let go where it began) leaves no step; a stop added by the press is kept.
   * Tessera's own listeners (capturing) have run by then.
   */
  const pressBar = (event: ReactPointerEvent<HTMLDivElement>) => {
    if (event.button !== 0 || readOnly) return
    pressing.current = true
    const release = () => {
      window.removeEventListener('pointerup', release)
      window.removeEventListener('pointercancel', release)
      pressing.current = false
      const open = pending.current
      if (!open) return
      if (open.added && work.current) commit(work.current, selectedKey.current)
      else cancel()
    }
    window.addEventListener('pointerup', release)
    window.addEventListener('pointercancel', release)
  }
  const pickStop = (at: number) => {
    const stop = draft?.stops[at]
    if (!pick || !draft || !stop) return
    const start = draft
    const cmyk = colorCmyk(typeof stop.color === 'string' ? null : stop.color)
    void pick({
      title: t('gradient.stopColor'),
      value: { kind: 'color', hex: stop.hex, ...(cmyk ? { cmyk } : {}) },
      onLive: (picked) => {
        if (picked.kind !== 'color') return
        live.set('paint.editGradient', stopsOf(setStop(start, at, { color: colorParam(picked), hex: picked.hex })))
      },
    }).then((picked) => {
      if (picked?.kind === 'color') void live.commit('paint.editGradient', stopsOf(setStop(start, at, { color: colorParam(picked), hex: picked.hex })))
      else void live.cancel()
    })
  }

  const kinds: { value: GradientKind; label: string }[] = [
    { value: 'linear', label: t('gradient.linear') },
    { value: 'radial', label: t('gradient.radial') },
    { value: 'freeform', label: t('gradient.freeform') },
  ]
  return (
    <PanelSection title={p('Gradient')} testId="vector-gradient">
      {draft ? (
        <div className="vector-gradient" data-kind={draft.kind}>
          <div className="vector-field" data-wide>
            <span className="vector-field-label">{t('gradient.type')}</span>
            <Segmented label={t('gradient.type')} value={draft.kind} segments={kinds} disabled={readOnly} onChange={(kind) => edit({ kind })} testId="vector-gradient-kind" />
          </div>
          <div className="vector-fields">
            {draft.kind === 'linear' ? (
              <PanelNumber
                label="∠"
                title={t('dialog.angle')}
                // The engine's angle is clockwise; the field shows it counter-clockwise.
                value={Math.round(0 - draft.angle * 100) / 100}
                unit="°"
                decimals={2}
                onSet={(angle) => edit({ angle: 0 - angle })}
                onScrub={(angle, final) => (final ? void live.commit('paint.editGradient', { stroke, angle: 0 - angle }) : live.set('paint.editGradient', { stroke, angle: 0 - angle }))}
                onScrubCancel={() => void live.cancel()}
                testId="vector-gradient-angle"
              />
            ) : (
              <span />
            )}
            <IconButton icon={ArrowLeftRight} label={t('gradient.reverse')} disabled={readOnly} onClick={() => edit({ stops: engineStops(reversed(draft)) })} data-testid="vector-gradient-reverse" />
          </div>
          <div onPointerDownCapture={pressBar}>
            <GradientStops
              stops={draft.stops.map((item, key) => ({ key: String(key), at: item.position, color: item.hex, alpha: item.opacity, testId: `vector-gradient-stop-${sortedPlace(draft, key)}` }))}
              midpoints={[...draft.stops].sort((a, b) => a.position - b.position).slice(0, -1).map((item) => item.midpoint)}
              selected={String(index)}
              onSelect={(key) => setSelected(Number(key))}
              onMove={moveTo}
              onAdd={add}
              trackAdds
              onRemove={remove}
              removeOff="away"
              removeDistance={DRAG_OFF}
              onMidpoint={moveMidpoint}
              midpointRange={[MIDPOINT_MIN, MIDPOINT_MAX]}
              onActivate={(key) => {
                setSelected(Number(key))
                pickStop(Number(key))
              }}
              onCancel={cancel}
              barTitle={t('gradient.addStop')}
              disabled={readOnly}
              testId="vector-gradient-stops"
            />
          </div>
          {stop ? (
            <div className="vector-fields">
              <div className="vector-field">
                <span className="vector-field-label">{t('gradient.stopColor')}</span>
                <PaintChip view={{ kind: 'color', hex: stop.hex }} label={t('gradient.stopColor')} onOpen={() => pickStop(index)} disabled={readOnly} testId="vector-gradient-stop-color" />
              </div>
              <IconButton icon={Trash} label={t('gradient.deleteStop')} disabled={readOnly || draft.stops.length <= 2} onClick={() => {
                const fewer = removeStop(draft, index)
                if (fewer) {
                  setSelected(0)
                  edit({ stops: engineStops(fewer) })
                }
              }} data-testid="vector-gradient-delete-stop" />
              <PanelNumber label={t('gradient.opacity')} value={Math.round(stop.opacity * 100)} unit="%" decimals={0} min={0} max={100} onSet={(value) => edit({ stops: engineStops(setStop(draft, index, { opacity: value / 100 })) })} testId="vector-gradient-stop-opacity" />
              <PanelNumber
                label={t('gradient.location')}
                value={Math.round(stop.position * 1000) / 10}
                unit="%"
                decimals={1}
                min={0}
                max={100}
                onSet={(value) => {
                  const shifted = moveStop(draft, index, value / 100)
                  setSelected(shifted.index)
                  edit({ stops: engineStops(shifted.draft) })
                }}
                testId="vector-gradient-stop-location"
              />
            </div>
          ) : null}
        </div>
      ) : (
        <div className="vector-gradient-none">
          <p className="vector-empty kui-muted">{t(stroke ? 'gradient.noneStroke' : 'gradient.noneFill')}</p>
          <Button variant="secondary" disabled={readOnly} onClick={() => edit({})} data-testid="vector-gradient-apply">
            {t('gradient.apply')}
          </Button>
        </div>
      )}
    </PanelSection>
  )
}
