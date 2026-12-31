import {useState, type CSSProperties} from 'react'
import {
  ChartNoAxesColumn, Crosshair, Crown, EyeOff, Flame, HandHeart, History, Layers,
  ScanFace, Shield, Swords, Tags, Target, Trophy, UserRound, UsersRound, Zap,
} from 'lucide-react'
import {valorantAgentAsset, valorantAgentName, valorantAgentPortraitAsset} from '../assets'
import {displayText, t, useLocale} from '../i18n'
import {historicalPerformanceTags} from '../matchAnalytics'
import {hasNumbers, statsRows} from '../matchStatRows'
import type {CategorizedTag} from '../performanceTags'
import type {MatchPlayer, SessionPhase} from '../types'
import {Button, HStack, Icon, Skeleton, StatusDot, Token, Tooltip, VisuallyHidden} from '../ui'
import {AccountRankEmblem} from './AccountRankEmblem'
import {LiveRoster, type LiveGameProps, type LiveRosterGroup, type LiveRosterRow} from './LiveRoster'
import './valorantLineup.css'

const tagIcons = {aim: Crosshair, impact: Flame, rounds: Layers, support: HandHeart, weapon: Target, form: Trophy}
const metrics = [
  {label: 'K/D/A', icon: Swords},
  {label: 'K/D', icon: Crosshair, help: 'Kills per death'},
  {label: 'ACS', icon: ChartNoAxesColumn, help: 'Average combat score'},
  {label: 'ADR', icon: Zap, help: 'Average damage per round'},
  {label: 'HS%', icon: ScanFace, help: 'Headshot %'},
  {label: 'Score', icon: ChartNoAxesColumn, help: 'Score'},
  {label: 'Damage', icon: Zap, help: 'Damage'},
]
const kda = ['Kills', 'Deaths', 'Assists']

function playerColumn(row: LiveRosterRow) {
  const {player} = row
  const history = player.hidden ? undefined : player.overallStats
  const loading = Boolean(player.statsLoading && !player.hidden)
  const values = new Map(statsRows(history).map(stat => [stat.label, stat.overall]))
  const tags = historicalPerformanceTags(player, 'VALORANT')
  return {...row, loading, values, tags, count: history?.matchesPlayed, available: hasNumbers(history) || loading}
}

type Column = ReturnType<typeof playerColumn>

function PlayerHeading({column, phase, compact}: {column: Column; phase?: SessionPhase; compact: boolean}) {
  const {player, name, onSelect, rowProps, party, reorderHandle, loading} = column
  const choosing = phase === 'pregame'
  const agent = choosing && player.agent !== 'Agent not selected' ? valorantAgentName(player.agent) : undefined
  const portrait = compact ? valorantAgentAsset(agent) : valorantAgentPortraitAsset(agent)
  const level = player.accountLevel != null ? t('Level {{level}}', {level: player.accountLevel}) : ''
  const split = name.indexOf('#')
  const identity = <span className="vas-name">
    <strong>{split > 0 ? name.slice(0, split) : name}</strong>
    {split > 0 && <small>{name.slice(split)}</small>}
  </span>
  const sample = column.count ? t('Recent {{count}} games', {count: column.count}) : undefined
  const hint = [name, agent, level, player.role && displayText(player.role), sample].filter(Boolean).join(' · ')
  const partyLabel = party && t('Party {{number}}', {number: party.number})
  const readiness = phase !== 'readycheck' && player.ready != null ? t(player.ready ? 'Ready' : 'Not ready') : undefined
  return <th scope="col" {...rowProps} data-self={player.self || undefined} aria-busy={loading} aria-label={hint}>
    <div className="vas-player">
      {portrait ? <img className="vas-art" src={portrait} draggable={false} alt={compact ? agent : ''} />
        : <Icon icon={UserRound} className="vas-placeholder" />}
      <HStack className="vas-controls" align="center" gap={1}>
        {player.self && !player.hidden && <Token className="vas-you" label={t('You')} />}
        {party && choosing && <Tooltip content={partyLabel}><span className="vas-party" data-color={party.color} aria-label={partyLabel}>
          <Icon icon={UsersRound} size="sm" />{party.number}
        </span></Tooltip>}
        {!choosing && player.leader && <Tooltip content={t('Leader')}><span className="vas-leader"><Icon icon={Crown} label={t('Leader')} /></span></Tooltip>}
        {reorderHandle}
      </HStack>
      <div className="vas-identity">
        {choosing && <span className="vas-agent" data-pending={!agent || undefined}>{agent || t('Choosing agent')}</span>}
        {onSelect ? <Button variant="ghost" label={name} tooltip={hint} className="vas-profile" onClick={onSelect}>{identity}</Button>
          : <Tooltip content={hint}>{identity}</Tooltip>}
        {readiness || (!choosing && level) ? <HStack gap={1} align="center" justify="center" className="vas-status">
          {readiness && <StatusDot variant={player.ready ? 'success' : 'neutral'} label={readiness} />}
          {readiness ?? level}
        </HStack> : null}
      </div>
      {loading && <VisuallyHidden role="status" aria-live="off">{t('Fetching stats')}</VisuallyHidden>}
    </div>
  </th>
}

function Ranks({player}: {player: MatchPlayer}) {
  const current = Boolean(player.currentRank || player.currentRankTier != null)
  const peak = [t('Peak'), player.peakRankSeason].filter(Boolean).join(' · ')
  return <HStack className="vas-ranks" align="center" justify="center" gap={3}>
    <span className="vas-current">
      <AccountRankEmblem game="VALORANT" rank={current ? player.currentRank : player.rank}
        tierId={current ? player.currentRankTier : player.rankTier} romanDivision />
    </span>
    <span className="vas-peak">
      <Icon icon={Trophy} size="sm" />
      <AccountRankEmblem game="VALORANT" rank={player.peakRank} tierId={player.peakRankTier} caption={peak} romanDivision />
    </span>
  </HStack>
}

function MetricValue({column, label}: {column: Column; label: string}) {
  const fields = label === 'K/D/A' ? kda : [label]
  return fields.map((field, index) => {
    const value = column.values.get(field)
    return <span key={field}>{index > 0 && <i> / </i>}{value ?? (column.loading
      ? <Skeleton width="var(--spacing-5)" height="var(--spacing-2)" radius="var(--radius-inner)" />
      : '—')}</span>
  })
}

interface TagState {
  active: string | null
  toggle: (id: string, open: boolean) => void
}

function TagIcon({tag, id, state}: {tag: CategorizedTag; id: string; state: TagState}) {
  return <Token className="vas-tag" icon={<Icon icon={tagIcons[tag.category]} />}
    label={<VisuallyHidden>{tag.label}</VisuallyHidden>} description={tag.detail}
    clickTooltip={{
      content: <><strong>{tag.label}</strong><div>{tag.detail}</div></>,
      isOpen: state.active === id, onOpenChange: open => state.toggle(id, open),
    }} />
}

function TeamComparison({group, columns, phase, compact, tagState}: {
  group: LiveRosterGroup; columns: Column[]; phase?: SessionPhase; compact: boolean; tagState: TagState
}) {
  const showTags = columns.some(column => column.tags.length)
  const rows = metrics.filter(({label}) => columns.some(({loading, values}) =>
    (loading && label !== 'Score' && label !== 'Damage') || (label === 'K/D/A' ? kda.some(key => values.has(key)) : values.has(label))))
  return <table className="vas-table" data-side={group.tone} aria-label={group.heading}
    style={{'--stat-count': Math.max(5, rows.length)} as CSSProperties}>
    <colgroup><col className="vas-key" />{columns.map(column => <col key={column.key} data-self={column.player.self || undefined} />)}</colgroup>
    <thead><tr>
      <th className="vas-team"><span>{group.heading}</span></th>
      {columns.map(column => <PlayerHeading key={column.key} column={column} phase={phase} compact={compact} />)}
    </tr></thead>
    <tbody>
      <tr className="vas-rank-row">
        <th scope="row"><Icon icon={Shield} />{t('Rank')}</th>
        {columns.map(({key, player}) => <td key={key}><Ranks player={player} /></td>)}
      </tr>
      {rows.map(({label, icon, help}, index) => <tr key={label} data-stat={label}>
        <th scope="row"><Tooltip content={help ? t(help) : kda.map(key => t(key)).join(' / ')}>
          <span><Icon icon={icon} />{t(label)}</span>
        </Tooltip></th>
        {columns.map(column => {
          if (!column.available) return index === 0 ? <td key={column.key} className="vas-unavailable" rowSpan={rows.length}>
            <Tooltip content={t('Statistics unavailable')}><span><Icon icon={EyeOff} size="lg" label={t('Statistics unavailable')} /></span></Tooltip>
          </td> : null
          return <td key={column.key}><MetricValue column={column} label={label} /></td>
        })}
      </tr>)}
      {showTags && <tr className="vas-tags">
        <th scope="row"><Tooltip content={t('Tags from past games')}><span><Icon icon={Tags} label={t('Performance tags')} /></span></Tooltip></th>
        {columns.map(column => <td key={column.key}><HStack justify="center" gap={1}>
          {column.tags.map(tag => <TagIcon key={tag.category} tag={tag} state={tagState} id={column.key + tag.category} />)}
        </HStack></td>)}
      </tr>}
    </tbody>
  </table>
}

function HistorySource({columns}: {columns: Column[]}) {
  const samples = new Set(columns.filter(column => column.values.size > 0).map(column => column.count))
  const count = samples.size === 1 ? [...samples][0] : undefined
  if (!samples.size) return <span>{t(columns.some(column => column.loading) ? 'Fetching player statistics' : 'Statistics unavailable')}</span>
  const description = count ? t('Recent {{count}} games · kills, deaths, and assists averaged per game', {count}) : t('Averages from recent games')
  return <Tooltip content={description}>
    <HStack align="center" gap={2}><Icon icon={History} size="sm" />{count ? t('Recent {{count}} games', {count}) : description}</HStack>
  </Tooltip>
}

export function ValorantLineup({match, onSelectPlayer, phaseLabel}: LiveGameProps & {phaseLabel: string}) {
  useLocale()
  const [active, setActive] = useState<string | null>(null)
  const tagState: TagState = {active, toggle: (id, open) => setActive(current => open ? id : current === id ? null : current)}
  return <LiveRoster match={match} onSelectPlayer={onSelectPlayer} phaseLabel={phaseLabel} onMove={() => setActive(null)}>
    {({groups, resetOrder}) => {
      const teams = groups.map(group => group.rows.map(playerColumn))
      return <section className="vas" data-compact={groups.length > 1 || undefined} data-party={match.phase !== 'pregame' || undefined}>
        {groups.map((group, index) => <TeamComparison key={group.team.name + index} group={group} columns={teams[index]}
          phase={match.phase} compact={groups.length > 1} tagState={tagState} />)}
        <HStack align="center" justify="between" className="vas-foot">
          <HistorySource columns={teams.flat()} />
          {resetOrder}
        </HStack>
      </section>
    }}
  </LiveRoster>
}
