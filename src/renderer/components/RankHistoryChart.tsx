import {useId, useState} from 'react'
import {ArrowDownRight, ArrowUpRight} from 'lucide-react'
import {HStack, Icon, Text, Tooltip, VisuallyHidden} from '../ui'
import {rankDelta, rankPoints} from '../activityAnalytics'
import {valorantMapName} from '../assets'
import {displayText, formatNumber, localeTags, t, useLocale} from '../i18n'
import type {Game, ProfileActivity} from '../types'
import {ChartSection} from './RiotActivity'
import './valorantRankChart.css'

interface RankPoint {
  at: number
  value: number
  delta: number
  label: string
}

const signed = (value: number) => formatNumber(value, {signDisplay: 'exceptZero'})

function ValorantRankChart({rows, actualRewards, gained, lost, maximumDelta}: {
  rows: RankPoint[]; actualRewards: boolean; gained: number; lost: number; maximumDelta: number
}) {
  const locale = useLocale()
  const fill = useId()
  const [cursor, setCursor] = useState<number | null>(null)
  const title = t('Rank progression')
  if (!rows.length) return <section className="pd-val-rr">
    <h3>{title}</h3>
    <div className="pd-val-rr__empty">{t('No {{unit}} changes yet.', {unit: 'RR'})}</div>
  </section>

  const first = rows[0], last = rows.at(-1)!
  const single = rows.length === 1
  const net = gained - lost
  // Both sources plot change over the window. A snapshot is an observation, not a match reward.
  const values = rows.map(row => row.value - (actualRewards ? 0 : first.value))
  const high = Math.max(0, ...values), low = Math.min(0, ...values)
  const x = (index: number) => single ? 300 : 10 + index * 580 / (rows.length - 1)
  const y = (value: number) => high === low ? 40 : 6 + (high - value) * 68 / (high - low)
  const points = values.map((value, index) => `${x(index)},${y(value)}`).join(' ')
  const active = Math.min(cursor ?? rows.length - 1, rows.length - 1)
  const selected = rows[active]
  const date = new Intl.DateTimeFormat(localeTags[locale], {dateStyle: 'medium', timeStyle: 'short'})
  const start = new Date(first.at), end = new Date(last.at)
  const axis = new Intl.DateTimeFormat(localeTags[locale], start.toDateString() === end.toDateString()
    ? {timeStyle: 'short'} : {month: 'short', day: 'numeric', year: start.getFullYear() === end.getFullYear() ? undefined : 'numeric'})
  const detail = `${date.format(selected.at)} · ${selected.label}`
  const gainLabel = t(actualRewards ? 'Gained' : 'Observed increases')
  const lossLabel = t(actualRewards ? 'Lost' : 'Observed decreases')
  return <section className="pd-val-rr" aria-label={title}>
    <header>
      <h3>{title}</h3>
      <span>{actualRewards ? t('{{count}} matches', {count: rows.length}) : t('Rank snapshots')}</span>
      {actualRewards || !single ? <Tooltip content={t('Net rating change')}>
        <strong data-direction={Math.sign(net)}><VisuallyHidden>{t('Net rating change')} </VisuallyHidden>{signed(net)} RR</strong>
      </Tooltip> : null}
    </header>
    <div className="pd-val-rr__chart">
      <svg viewBox="0 0 600 120" preserveAspectRatio="none" aria-hidden>
        <defs>
          <linearGradient id={fill} x1="0" x2="0" y1="0" y2="1">
            <stop stopColor="var(--color-accent)" stopOpacity=".22" />
            <stop offset="1" stopColor="var(--color-accent)" stopOpacity="0" />
          </linearGradient>
        </defs>
        <path d="M0 6H600 M0 40H600 M0 74H600 M0 100H600" fill="none" stroke="var(--color-border)" vectorEffect="non-scaling-stroke" />
        {!single ? <>
          <polygon fill={`url(#${fill})`} points={`10,82 ${points} 590,82`} />
          <polyline points={points} fill="none" stroke="var(--color-accent)" strokeWidth="2.25" strokeLinejoin="round" vectorEffect="non-scaling-stroke" />
        </> : null}
        {rows.map((row, index) => {
          const height = Math.abs(row.delta) / maximumDelta * 17
          return <rect key={index} x={x(index) - 5} y={row.delta > 0 ? 100 - height : 100} width="10" height={height} rx="1.5"
            fill={row.delta > 0 ? 'var(--color-success)' : 'var(--color-error)'} opacity={index === active ? 1 : .72}>
            <title>{`${date.format(row.at)} · ${row.label}`}</title>
          </rect>
        })}
        {cursor != null ? <line x1={x(active)} x2={x(active)} y2="120" stroke="var(--color-text-secondary)" strokeDasharray="3 3" /> : null}
      </svg>
      <span className="pd-val-rr__marker" style={{left: `${x(active) / 6}%`, top: `${y(values[active]) / 1.2}%`}} />
      {!single ? <input type="range" aria-label={title} aria-valuetext={detail} min={1} max={rows.length} value={active + 1}
        onFocus={() => setCursor(active)} onBlur={() => setCursor(null)}
        onChange={event => setCursor(event.currentTarget.valueAsNumber - 1)}
        onPointerMove={event => {
          const {left, width} = event.currentTarget.getBoundingClientRect()
          const fraction = Math.max(0, Math.min(1, ((event.clientX - left) / width * 600 - 10) / 580))
          setCursor(Math.round(fraction * (rows.length - 1)))
        }}
        onPointerLeave={event => { if (!event.currentTarget.matches(':focus-visible')) setCursor(null) }} /> : null}
    </div>
    <footer>
      {cursor != null || single ? <span className="pd-val-rr__detail">{detail}</span> : <>
        <span>{axis.format(first.at)}</span>
        <Tooltip content={gainLabel}><span data-direction="1"><Icon icon={ArrowUpRight} label={gainLabel} />{signed(gained)} RR</span></Tooltip>
        <Tooltip content={lossLabel}><span data-direction="-1"><Icon icon={ArrowDownRight} label={lossLabel} />{signed(-lost)} RR</span></Tooltip>
        <span>{axis.format(last.at)}</span>
      </>}
    </footer>
  </section>
}

export function RankHistoryChart({game, activity}: {game: Game; activity: ProfileActivity}) {
  const locale = useLocale()
  const matches = activity.matches.filter(match => match.game === game && match.playedAtTimestamp && rankDelta(match.delta) != null).sort((a, b) => a.playedAtTimestamp! - b.playedAtTimestamp!).slice(-30)
  const observations = activity.ranks.filter(rank => rank.game === game && rankPoints(rank) != null).sort((a, b) => a.observedAt - b.observedAt).slice(-30)
  const actualRewards = matches.length > 0
  const unit = game === 'VALORANT' ? 'RR' : 'LP'
  let cumulative = 0
  const rows = actualRewards ? matches.map(match => {
    const delta = rankDelta(match.delta)!
    cumulative += delta
    const map = game === 'VALORANT' && match.map ? valorantMapName(match.map) : match.map
    return {at: match.playedAtTimestamp!, value: cumulative, delta, label: [displayText(map), `${delta > 0 ? '+' : ''}${delta} ${unit}`].filter(Boolean).join(' · ')}
  }) : observations.map((rank, index) => ({at: rank.observedAt, value: rankPoints(rank)!, delta: index ? rankPoints(rank)! - rankPoints(observations[index - 1])! : 0, label: `${displayText(rank.tier)} ${rank.division ?? ''} · ${rank.rating} ${unit}`}))
  const maximumDelta = Math.max(1, ...rows.map(row => Math.abs(row.delta)))
  const gained = rows.reduce((sum, row) => sum + Math.max(0, row.delta), 0), lost = rows.reduce((sum, row) => sum + Math.max(0, -row.delta), 0)
  if (game === 'VALORANT') return <ValorantRankChart rows={rows} actualRewards={actualRewards} gained={gained} lost={lost} maximumDelta={maximumDelta} />
  const min = Math.min(0, ...rows.map(row => row.value)), max = Math.max(1, ...rows.map(row => row.value))
  const x = (i: number) => rows.length > 1 ? 12 + i / (rows.length - 1) * 576 : 300
  const y = (value: number) => 105 - (value - min) / (max - min || 1) * 90
  const date = new Intl.DateTimeFormat(localeTags[locale], {dateStyle: 'medium', timeStyle: 'short'})
  return <ChartSection title={t('Rank progression')} detail={actualRewards ? t('Match gains · {{unit}}', {unit}) : t('Rank snapshots')}>
    {rows.length ? <>
      <HStack gap={6} wrap="wrap"><Text style={{color: 'var(--color-text-green)'}}>+{formatNumber(gained)} {unit} · {t(actualRewards ? 'Gained' : 'Observed increases')}</Text><Text style={{color: 'var(--color-text-red)'}}>−{formatNumber(lost)} {unit} · {t(actualRewards ? 'Lost' : 'Observed decreases')}</Text></HStack>
      <svg className="pd-rank-history" viewBox="0 0 600 200" role="img" aria-label={t('Rank progression')}>
        <line x1="0" x2="600" y1="150" y2="150" stroke="var(--color-border)" />
        <polyline className="pd-chart-line" points={rows.map((row, index) => `${x(index)},${y(row.value)}`).join(' ')} fill="none" stroke="var(--color-accent)" strokeWidth="2" pathLength="1" />
        {rows.map((row, index) => <g key={`${row.at}-${index}`} tabIndex={0} role="img" aria-label={`${date.format(row.at)} · ${row.label}`}>
          <title>{`${date.format(row.at)} · ${row.label}`}</title>
          <rect className="pd-chart-bar" x={x(index) - Math.min(9, 240 / rows.length)} width={Math.min(18, 480 / rows.length)} y={row.delta > 0 ? 150 - row.delta / maximumDelta * 38 : 150} height={Math.abs(row.delta) / maximumDelta * 38} fill={row.delta >= 0 ? 'var(--color-text-green)' : 'var(--color-text-red)'} />
          <circle cx={x(index)} cy={y(row.value)} r="4" fill="var(--color-accent)" />
        </g>)}
      </svg><HStack justify="between"><Text type="supporting" color="secondary">{date.format(rows[0].at)}</Text><Text type="supporting" color="secondary">{date.format(rows.at(-1)!.at)}</Text></HStack>
    </> : <Text color="secondary">{t('No {{unit}} changes yet.', {unit})}</Text>}
  </ChartSection>
}
