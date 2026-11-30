import {CircleHelp, Star} from 'lucide-react'
import {formatNumber, t} from '../i18n'
import {tftAssetLabel, tftSpriteStyle, tftUnitCost, tftUnitPortrait} from '../profileAssets'
import type {TftComposition} from '../types'
import {Icon} from '../ui'
import './tftHistoryBoard.css'

type Unit = NonNullable<TftComposition['units']>[number]

function BoardUnit({unit, cost, setNumber}: {unit: Unit; cost?: number; setNumber?: number}) {
  const portrait = tftUnitPortrait(unit.id, setNumber)
  const sprite = portrait ? undefined : tftSpriteStyle('champion', unit.id)
  const name = tftAssetLabel('champion', unit.id, setNumber)
  const label = t('{{unit}}, {{stars}} stars', {unit: name, stars: unit.stars})

  return <span className="tft-history-board__unit" role="listitem">
    <span className="tft-history-board__stars" data-stars={unit.stars} aria-hidden="true">
      {Array.from({length: unit.stars}, (_, index) => <Icon key={index} icon={Star} size={12} />)}
    </span>
    <span className="tft-history-board__portrait" data-cost={cost && Math.min(cost, 5)}
      style={sprite} role="img" aria-label={label} title={label}>
      {portrait ? <img src={portrait} alt="" loading="lazy" /> : !sprite ? <Icon icon={CircleHelp} /> : null}
    </span>
    <span className="tft-history-board__items" role={unit.items?.length ? 'group' : undefined}
      aria-label={unit.items?.length ? t('Equipped items') : undefined}>
      {unit.items?.map((id, index) => {
        const icon = tftSpriteStyle('item', id)
        const item = tftAssetLabel('item', id)
        return <span key={`${id}-${index}`} className="tft-history-board__item" style={icon} title={item} role="img" aria-label={item}>
          {!icon ? <Icon icon={CircleHelp} size={10} /> : null}
        </span>
      })}
    </span>
    <span className="tft-history-board__name" title={name} aria-hidden="true">{name}</span>
  </span>
}

export function TftHistoryBoard({composition}: {composition?: TftComposition}) {
  const setNumber = composition?.setNumber
  const units = (composition?.units ?? []).map((unit, index) => ({unit, index, cost: tftUnitCost(unit.id, setNumber)}))
    .sort((a, b) => (b.unit.items?.length ?? 0) - (a.unit.items?.length ?? 0) || b.unit.stars - a.unit.stars || (b.cost ?? 0) - (a.cost ?? 0))
  const traits = (composition?.traits ?? []).filter(({tier, count}) => tier > 0 && count > 0)
    .sort((a, b) => b.tier - a.tier || b.count - a.count)

  if (!units.length && !traits.length) return <small className="tft-history-board tft-history-board--empty">{t('Composition unavailable for this match.')}</small>

  return <span className="tft-history-board">
    {traits.length > 0 ? <span className="tft-history-board__traits" role="group" aria-label={t('Active traits')}>
      {traits.map(({id, count}, index) => {
        const icon = tftSpriteStyle('trait', id)
        const name = tftAssetLabel('trait', id)
        const label = `${name} · ${formatNumber(count)}`
        return <span className="tft-history-board__trait" key={`${id}-${index}`} title={label}>
          {icon ? <span className="tft-history-board__trait-icon" style={icon} role="img" aria-label={name} /> : <span>{name}</span>}
          <b>{formatNumber(count)}</b>
        </span>
      })}
    </span> : null}
    {units.length > 0 ? <span className="tft-history-board__units" role="list" aria-label={t('Final board')}>
      {units.map(({unit, cost, index}) => <BoardUnit key={`${unit.id}-${index}`} unit={unit} cost={cost} setNumber={setNumber} />)}
    </span> : <small className="tft-history-board--empty">{t('Composition unavailable for this match.')}</small>}
  </span>
}
