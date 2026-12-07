import { IconButton, useKitEditor, useKitTools, useReadOnly } from '@kition/sdk/editor'
import { FamilyAndStyle, SizeField } from '../type/TypePanels'
import { paintView } from '../color/paint'
import type { VectorInfo } from '../vector'
import { ALIGN } from './AlignSection'
import { alignTo } from './model'
import { PaintChip, PanelNumber } from './fields'
import { usePaintPicker, useProxies, useTransparency } from './usePaint'
import { useLive } from './useLive'

/**
 * The control bar, in the frame's tool-options row: the fill and stroke
 * (each chip opens the Color Picker), the stroke width, and with objects selected their opacity
 * and the six Align buttons (one object aligns to its artboard). With nothing selected the fill,
 * stroke and stroke width are what the next object drawn gets. With type selected or edited, and with a
 * Type tool chosen, its font family, style and size come first.
 */
export function ControlBar({ info }: { info: VectorInfo }) {
  const { run, phrase: p, t } = useKitEditor()
  const readOnly = useReadOnly()
  const proxies = useProxies(info)
  const transparency = useTransparency(info)
  const picker = usePaintPicker()
  const live = useLive()
  const count = info.selection.length
  const active = useKitTools()?.active ?? ''
  const typeControls = info.typing.character !== null || (count === 0 && /type/i.test(active))
  const strokeWidth = (value: number) => ({ strokeWidth: Math.round(value * 1000) / 1000 })
  // The field shows percent; `transparency.set` takes a ratio (0..1).
  const opacity = (value: number) => ({ opacity: Math.round(value * 100) / 10000 })
  return (
    <div className="vector-control-bar" data-testid="vector-control-bar">
      <span className="vector-control-what">{count ? t('selectedCount', { count }) : t('control.newArt')}</span>
      {typeControls ? (
        <span className="vector-control-type" data-testid="vector-control-type">
          <FamilyAndStyle info={info} compact prefix="vector-control" />
          <SizeField info={info} prefix="vector-control" />
        </span>
      ) : null}
      <span className="vector-control-item">
        <span className="vector-field-label">{t('fill')}</span>
        <PaintChip view={paintView(proxies?.fill, proxies?.fillMixed === true)} label={t('fill')} onOpen={() => picker('fill', proxies?.fill)} disabled={readOnly} testId="vector-control-fill" />
      </span>
      <span className="vector-control-item">
        <span className="vector-field-label">{t('stroke')}</span>
        <PaintChip view={paintView(proxies?.stroke, proxies?.strokeMixed === true)} label={t('stroke')} onOpen={() => picker('stroke', proxies?.stroke)} disabled={readOnly} stroke testId="vector-control-stroke" />
      </span>
      <PanelNumber
        label={t('control.strokeWidth')}
        title={t('strokeWidth')}
        value={info.paint.strokeWidth}
        unit="px"
        decimals={3}
        min={0}
        max={1000}
        step={0.5}
        lengths
        onSet={(value) => void run('stroke.set', strokeWidth(value))}
        onScrub={(value, final) => (final ? void live.commit('stroke.set', strokeWidth(value)) : live.set('stroke.set', strokeWidth(value)))}
        onScrubCancel={() => void live.cancel()}
        testId="vector-control-strokeWidth"
      />
      {count ? (
        <>
          <PanelNumber
            label={t('appearance.opacity')}
            value={transparency?.opacity == null ? null : Math.round(transparency.opacity * 10000) / 100}
            unit="%"
            decimals={0}
            min={0}
            max={100}
            onSet={(value) => void run('transparency.set', opacity(value))}
            onScrub={(value, final) => (final ? void live.commit('transparency.set', opacity(value)) : live.set('transparency.set', opacity(value)))}
            onScrubCancel={() => void live.cancel()}
            testId="vector-control-opacity"
          />
          <span className="vector-control-align">
            {ALIGN.map((item) => (
              <IconButton key={item.label} icon={item.icon} label={p(item.label)} disabled={readOnly} onClick={() => void run('object.align', { ...item.params, ...alignTo('selection', count) })} data-testid={`vector-control-align-${Object.values(item.params)[0]}`} />
            ))}
          </span>
        </>
      ) : null}
    </div>
  )
}
