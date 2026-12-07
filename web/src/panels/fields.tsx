import { useRef, useState, type ReactNode } from 'react'
import { Grid3x3Icon as Grid3x3 } from '@kition/tessera/icons/react'
import { TextInput, useKitEditor, useReadOnly } from '@kition/sdk/editor'
import { NumberField, SwatchButton } from '@kition/tessera/ui'
import { normalHex } from '../color/colorMath'
import type { PaintView } from '../color/paint'
import { evaluate, formatNumber } from './arithmetic'

/** The editor's workspace, where the keyboard goes back to once a field is done. */
export const toWorkspace = (from: Element) => (from.closest('.kui-app') as HTMLElement | null)?.focus({ preventScroll: true })

/**
 * A panel's number field, Tessera's `NumberField`: it reads arithmetic
 * (`50+25`) and lengths with a unit (`10 mm`), sets on Enter, on Tab (the keyboard moves on to the
 * next field, as it should) and when it loses focus; Escape puts the value back. Enter and Escape
 * give the keyboard back to the workspace. Up and Down step it (Shift ten times), quick presses
 * stepping on from the value sent. Its label, when the field has `onScrub`, drags the value left
 * and right, live on the canvas and one history step on release (Escape during it puts the value
 * back, with no step). `value` null shows the field empty (a mixed selection); with `onClear` an
 * emptied field means "automatic".
 *
 * `onSet` answers false when the value is refused (a width of 0): the field shows its value again.
 */
export function PanelNumber({
  label,
  title,
  value,
  unit,
  decimals = 2,
  min = -Infinity,
  max = Infinity,
  step = 1,
  pixelsPerUnit = 1,
  lengths = false,
  placeholder,
  onSet,
  onClear,
  onScrub,
  onScrubCancel,
  disabled,
  wide,
  testId,
}: {
  label: string
  title?: string
  value: number | null
  unit?: string
  decimals?: number
  min?: number
  max?: number
  step?: number
  /** Pixels in one of the field's units, for the lengths typed with a unit. */
  pixelsPerUnit?: number
  /** Whether the field is a length (units may be typed). */
  lengths?: boolean
  placeholder?: string
  onSet: (value: number) => boolean | void
  /** Called when the field is emptied (a field whose empty value means "automatic"). */
  onClear?: () => void
  onScrub?: (value: number, final: boolean) => void
  /** A scrub cancelled (Escape, the system took the pointer, let go of where it began): put the value back, no step. */
  onScrubCancel?: () => void
  disabled?: boolean
  wide?: boolean
  testId?: string
}) {
  const readOnly = useReadOnly()
  const field = useRef<HTMLElement>(null)
  // A drag of the label sends previews, then one final value: that one ends the scrub.
  const scrubbing = useRef(false)
  return (
    <NumberField
      label={label}
      name={title}
      value={value}
      unit={unit}
      precision={decimals}
      format={(shown) => formatNumber(shown, decimals)}
      parse={(text) => evaluate(text, pixelsPerUnit, lengths)}
      min={Number.isFinite(min) ? min : undefined}
      max={Number.isFinite(max) ? max : undefined}
      step={step}
      placeholder={placeholder}
      onEmpty={onClear}
      leadScrub={Boolean(onScrub)}
      onChange={(next, final) => {
        if (!final) {
          scrubbing.current = true
          onScrub?.(next, false)
          return undefined
        }
        if (scrubbing.current) {
          scrubbing.current = false
          onScrub?.(next, true)
          return undefined
        }
        if (value !== null && Math.abs(next - value) < 10 ** -(decimals + 2)) return undefined
        return onSet(next) === false ? false : undefined
      }}
      // A cancelled scrub lands no value (and leaves no empty step): the live value is taken away.
      onCancel={
        onScrub
          ? () => {
              scrubbing.current = false
              onScrubCancel?.()
            }
          : undefined
      }
      // Escape in a field is the field's: the editor around it does not also deselect.
      onKeyDown={(event) => {
        if (event.key === 'Escape') event.stopPropagation()
      }}
      onDone={() => {
        if (field.current) toWorkspace(field.current)
      }}
      fieldRef={field}
      disabled={disabled || readOnly}
      size="xs"
      className="vector-field vector-number"
      data={{ wide: wide || undefined }}
      inputTestId={testId}
      // The label's test id as before (`${testId}-label`); the field's own test id is the input's.
      leadData={testId ? { testid: `${testId}-label` } : undefined}
    />
  )
}

/** A pattern's sample: the muted surface under its mark (not None's slash). */
const PATTERN_PAINT = 'linear-gradient(var(--kit-surface-muted), var(--kit-surface-muted))'

/**
 * How Tessera's swatches (`SwatchButton`, `PaintPair`, `ColorGrid`) draw a paint: its colour, a
 * gradient's ramp, a pattern's mark on the muted surface, a mixed selection's "?"; None is no colour
 * (the red slash).
 */
export function paintSample(view: PaintView): { color: string | null; paint?: string; mark?: ReactNode; mixed?: boolean } {
  switch (view.kind) {
    case 'color':
      return { color: view.hex }
    case 'gradient':
      return { color: null, paint: view.css }
    case 'pattern':
      return { color: null, paint: PATTERN_PAINT, mark: <Grid3x3 size={12} aria-hidden="true" /> }
    case 'mixed':
      return { color: null, mixed: true }
    default:
      return { color: null }
  }
}

/**
 * A paint as a chip (Tessera's `SwatchButton`): its colour, a gradient's ramp, None's slash, a
 * pattern's mark, a mixed selection's "?", a stroke as a ring. A click opens it (`onOpen`).
 */
export function PaintChip({ view, label, onOpen, disabled, stroke, testId }: { view: PaintView; label: string; onOpen?: () => void; disabled?: boolean; stroke?: boolean; testId?: string }) {
  return (
    <SwatchButton
      {...paintSample(view)}
      ring={stroke}
      size="3xs"
      className="vector-chip"
      data-kind={view.kind}
      data-none={view.kind === 'none' || undefined}
      data-stroke={stroke || undefined}
      title={label}
      aria-label={label}
      disabled={disabled}
      onClick={() => onOpen?.()}
      data-testid={testId}
    />
  )
}

/** The words a colour field shows instead of a hex code: None, a gradient, a pattern, mixed. */
export function paintWords(view: PaintView, t: (key: string) => string) {
  switch (view.kind) {
    case 'none':
      return t('color.none')
    case 'mixed':
      return t('paint.mixed')
    case 'gradient':
      return t(view.radial ? 'paint.radial' : 'paint.linear')
    case 'pattern':
      return view.name ? `${t('paint.pattern')} · ${view.name}` : t('paint.pattern')
    default:
      return ''
  }
}

/**
 * A fill or stroke: its chip (a click opens the Color Picker) and its hex code, which can be typed
 * (set as soon as it is six digits, or on Enter). None, a gradient, a pattern or a mixed selection
 * show as words in the field, never as a colour they are not.
 */
export function PaintField({ label, view, onPick, onHex, disabled, testId }: { label: string; view: PaintView; onPick: () => void; onHex: (hex: string) => void; disabled?: boolean; testId: string }) {
  const { t } = useKitEditor()
  const readOnly = useReadOnly()
  const [typing, setTyping] = useState<string | null>(null)
  const hex = view.kind === 'color' ? view.hex : ''
  const set = (text: string, loose: boolean) => {
    const full = /^#?[0-9a-f]{6}$/i.test(text.trim())
    const next = full || loose ? normalHex(text) : null
    if (!next) return false
    setTyping(null)
    if (next !== hex) onHex(next)
    return true
  }
  return (
    <div className="vector-field vector-paint-field" data-wide>
      <span className="vector-field-label">{label}</span>
      <PaintChip view={view} label={label} onOpen={onPick} disabled={disabled || readOnly} stroke={testId.includes('stroke')} testId={`${testId}-chip`} />
      <TextInput
        size="xs"
        mode="property"
        className="tabular-nums"
        type="text"
        maxLength={7}
        value={typing ?? hex}
        placeholder={paintWords(view, t)}
        disabled={disabled || readOnly}
        aria-label={label}
        onChange={(event) => {
          setTyping(event.target.value)
          set(event.target.value, false)
        }}
        onKeyDown={(event) => {
          if (event.key === 'Enter') {
            if (typing !== null) set(typing, true)
            setTyping(null)
            toWorkspace(event.currentTarget)
          } else if (event.key === 'Escape') {
            setTyping(null)
            toWorkspace(event.currentTarget)
          }
        }}
        onBlur={() => {
          if (typing !== null) set(typing, true)
          setTyping(null)
        }}
        data-kind={view.kind}
        data-testid={testId}
      />
    </div>
  )
}
