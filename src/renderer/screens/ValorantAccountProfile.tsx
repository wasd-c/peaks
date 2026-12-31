import {useMemo, useState, type ReactNode} from 'react'
import {Button, EmptyState, Icon, IconButton, Selector, Text, Tooltip, VStack, VisuallyHidden, type IconType} from '../ui'
import {Activity, BarChart3, CalendarRange, ChevronRight, Crosshair, FilterX, History as HistoryIcon, Info, Map as MapIcon, Medal, Swords, Trophy, UserRound, UsersRound, Zap} from 'lucide-react'
import {aggregateProfile, filterProfileMatches, profileAgent, profileBreakdown, profileMatches, profileMode, type ProfileFilters} from '../accountProfile'
import {knownValorantMapAsset, valorantAgentAsset, valorantMapName} from '../assets'
import {AccountRankEmblem} from '../components/AccountRankEmblem'
import {HitAccuracy} from '../components/HitAccuracy'
import {displayText, formatNumber, t, useLocale} from '../i18n'
import {matchHistoryRow} from '../matchHistoryRow'
import {valorantModeName} from '../valorantMode'
import type {Account, Match} from '../types'
import './valorantProfile.css'

const number = (value?: number, digits = 1) => value == null ? '—' : formatNumber(value, {maximumFractionDigits: digits})
const percent = (value?: number) => value == null ? '—' : `${number(value)}%`
const evidence = (count: number) => t('{{count}} matches', {count})
const FORM_LENGTH = 10

export function ProfileMetric({label, value, detail, help, prominent = false}: {label: string; value: string; detail?: string; help?: string; prominent?: boolean}) {
  const explanation = [help, !prominent ? detail : undefined].filter(Boolean).join(' ')
  return <VStack gap={1} padding={4}>
    <span className="pd-profile-metric-heading">
      <Text color="secondary" type="supporting">{label}</Text>
      {explanation ? <Tooltip content={explanation} focusTrigger="always" touchTrigger="tap" hasHoverIndication={false}>
        <IconButton label={t('About {{metric}}', {metric: label})} icon={<Icon icon={Info} />} variant="ghost" size="sm" />
      </Tooltip> : null}
    </span>
    <Text className={prominent ? 'pd-profile-metric' : undefined} weight="semibold" hasTabularNumbers>{value}</Text>
    {prominent && detail ? <Text type="supporting" color="secondary">{detail}</Text> : null}
  </VStack>
}

function Panel({title, icon, aside, children}: {title: string; icon: IconType; aside?: ReactNode; children: ReactNode}) {
  return <section className="pd-val-panel" aria-label={title}>
    <header><h3><Icon icon={icon} />{title}</h3>{aside}</header>
    {children}
  </section>
}

function Stat({label, value, help, icon}: {label: string; value: string; help?: string; icon?: IconType}) {
  const name = <span>{icon ? <Icon icon={icon} size="sm" /> : null}{label}</span>
  return <div className="pd-val-stat">
    <dt>{icon && help ? <Tooltip content={help}>{name}</Tooltip> : name}
      {help && !icon ? <IconButton label={t('About {{metric}}', {metric: label})} tooltip={help} icon={<Icon icon={Info} size="sm" />} variant="ghost" size="sm" /> : null}
    </dt>
    <dd>{value}{icon && help ? <VisuallyHidden>{help}</VisuallyHidden> : null}</dd>
  </div>
}

type PerformanceStats = ReturnType<typeof aggregateProfile>

/** The same filtered sample drives the form strip, the figures and the history. */
function Performance({matches, stats, riotId}: {matches: Match[]; stats: PerformanceStats; riotId: string}) {
  const recent = matches.slice(0, FORM_LENGTH).map(match => ({match, row: matchHistoryRow(match, riotId)}))
  const record = {
    wins: recent.filter(({row}) => row.result === 'Victory').length,
    losses: recent.filter(({row}) => row.result === 'Defeat').length,
    draws: recent.filter(({row}) => row.result === 'Draw').length,
  }
  const letter = {Victory: t('W'), Defeat: t('L'), Draw: t('D'), Unknown: '?'}
  return <section className="pd-val-performance" aria-label={t('Performance')}>
    <dl className="pd-val-metrics">
      <Stat icon={Trophy} label={t('Win rate')} value={percent(stats.winRate)} help={t('{{wins}} W · {{losses}} L · {{draws}} D', stats)} />
      <Stat icon={Swords} label="K/D" value={number(stats.kd, 2)} help={evidence(stats.detailed)} />
      <Stat icon={Zap} label={t('Damage / round')} value={number(stats.adr)} help={evidence(stats.coverage.adr)} />
      <Stat icon={Crosshair} label={t('Headshot %')} value={percent(stats.headshotRate)} help={evidence(stats.coverage.shots)} />
      <Stat icon={BarChart3} label="ACS" value={number(stats.acs)} help={t('Average combat score per round.') + ' ' + evidence(stats.coverage.acs)} />
    </dl>
    <div className="pd-val-recent">
      <div><span>{t('Recent form')}</span><strong>{t('{{wins}} W · {{losses}} L · {{draws}} D', record)}</strong></div>
      <ol className="pd-val-form" aria-label={t('Last {{count}} results', {count: recent.length})}>
        {recent.map(({match, row: {result, score}}, index) => {
          const label = [t(result === 'Unknown' ? 'Unknown result' : result), score, displayText(valorantMapName(match.map)), displayText(match.playedAt)].filter(Boolean).join(' · ')
          return <Tooltip key={match.id ?? index} content={label}>
            <li data-result={result}><span aria-hidden>{letter[result]}</span><VisuallyHidden>{label}</VisuallyHidden></li>
          </Tooltip>
        })}
      </ol>
    </div>
  </section>
}

function AgentImage({agent}: {agent: string}) {
  const image = valorantAgentAsset(agent)
  return image ? <img src={image} alt={displayText(agent)} loading="lazy" /> : <Icon icon={UserRound} label={displayText(agent)} />
}

function History({matches, riotId, showMode, onSelect}: {matches: Match[]; riotId: string; showMode: boolean; onSelect: (match: Match) => void}) {
  return <ol className="pd-val-history" aria-label={t('VALORANT match history')}>
    {matches.map((match, index) => {
      const row = matchHistoryRow(match, riotId)
      const stats = aggregateProfile([match], riotId)
      const agent = profileAgent(match, riotId)
      const map = valorantMapName(match.map)
      const art = knownValorantMapAsset(map)
      const rounds = row.score?.match(/^(\d+)-(\d+)$/)
      // A surrender can contradict the round count: say the verdict when it does.
      const byScore = rounds ? Math.sign(Number(rounds[1]) - Number(rounds[2])) : undefined
      const scoreExplains = byScore != null && row.result === (byScore === 0 ? 'Draw' : byScore > 0 ? 'Victory' : 'Defeat')
      const result = row.result === 'Unknown' ? undefined : t(row.result)
      const context = [showMode && displayText(valorantModeName(match)), displayText(match.playedAt)].filter(Boolean).join(' · ')
      return <li key={match.id ?? index}>
        <button type="button" className="pd-val-match" data-result={row.result} onClick={() => onSelect(match)}>
          <span className="pd-val-match__where">
            {art ? <img className="pd-val-match__map" src={art} alt="" loading="lazy" /> : null}
            <span className="pd-val-match__agent"><AgentImage agent={agent} /></span>
            <span className="pd-val-match__context">
              <strong>{displayText(map)}</strong>
              <small title={context}>{context}</small>
            </span>
          </span>
          <span className="pd-val-match__score" title={result}>
            <span>{rounds ? <><b>{rounds[1]}</b><i>:</i>{rounds[2]}</> : row.score ?? '—'}</span>
            {result ? scoreExplains ? <VisuallyHidden>{result}</VisuallyHidden> : <small>{result}</small> : null}
          </span>
          <span className="pd-val-match__rating">
            <AccountRankEmblem game="VALORANT" rank={row.rank} tierId={row.rankTier} />
            {row.delta != null ? <b data-direction={Math.sign(row.delta)}>{row.delta > 0 ? '+' : ''}{row.delta}<small> RR</small></b> : null}
            {row.delta == null && !row.rank && !row.rankTier ? '—' : null}
          </span>
          <span className="pd-val-match__line">
            <VisuallyHidden>K/D/A </VisuallyHidden>
            {stats.kills == null ? '—' : <>{number(stats.kills, 0)}<i>/</i>{number(stats.deaths, 0)}<i>/</i>{number(stats.assists, 0)}</>}
          </span>
          <span className="pd-val-match__acs"><VisuallyHidden>ACS </VisuallyHidden>{number(stats.acs, 0)}</span>
          <span className="pd-val-match__hs"><VisuallyHidden>{t('Headshot %')} </VisuallyHidden>{percent(stats.headshotRate)}</span>
          <Icon icon={ChevronRight} size="sm" color="secondary" />
        </button>
      </li>
    })}
  </ol>
}

function Share({value}: {value?: number}) {
  return <span className="pd-val-share" aria-hidden><span style={{inlineSize: `${Math.max(0, Math.min(100, value ?? 0))}%`}} /></span>
}

function Breakdown({matches, riotId, by}: {matches: Match[]; riotId: string; by: 'agent' | 'map'}) {
  const rows = profileBreakdown(matches, riotId, by).slice(0, 5)
  return <Panel title={by === 'agent' ? t('Agents') : t('Maps')} icon={by === 'agent' ? UsersRound : MapIcon} aside={t('Win rate')}>
    <ul className="pd-val-list">
      {rows.map(row => {
        const art = by === 'map' && knownValorantMapAsset(row.label)
        return <li key={row.label}>
          <span className="pd-val-list__image">
            {by === 'agent' ? <AgentImage agent={row.label} /> : art ? <img src={art} alt="" loading="lazy" /> : <Icon icon={MapIcon} />}
          </span>
          <span className="pd-val-list__name"><strong>{displayText(row.label)}</strong><small>{evidence(row.matches)}</small></span>
          <span className="pd-val-list__value">{percent(row.winRate)}<Share value={row.winRate} /></span>
        </li>
      })}
    </ul>
  </Panel>
}

function AdvancedStats({stats}: {stats: PerformanceStats}) {
  return <Panel title={t('Advanced statistics')} icon={Activity}>
    <dl className="pd-val-details">
      <Stat label="KAST" value={percent(stats.kast)} help={t('Rounds with a kill, assist, survival or a trade within 5 seconds. {{coverage}}', {coverage: evidence(stats.coverage.kast)})} />
      <Stat label={t('DDA / round')} value={number(stats.damageDelta)} help={t('Damage dealt minus damage received, per round.')} />
      <Stat label={t('Round win %')} value={percent(stats.roundWinRate)} />
      <Stat label="(K + A) / D" value={number(stats.kad, 2)} />
      <Stat label={t('Kills / round')} value={number(stats.killsPerRound, 2)} />
      <Stat label={t('First kills')} value={number(stats.firstKills, 0)} />
      <Stat label={t('First deaths')} value={number(stats.firstDeaths, 0)} />
      <Stat label={t('Flawless rounds')} value={number(stats.flawless, 0)} />
      <Stat label={t('Aces')} value={number(stats.aces, 0)} />
      <Stat label={t('Playtime')} value={stats.seconds != null ? `${number(stats.seconds / 3600)} h` : '—'} />
    </dl>
  </Panel>
}

export function ValorantAccountProfile({account, isSynchronizing = false, onSelectMatch}: {
  account: Account
  isSynchronizing?: boolean
  onSelectMatch: (match: Match) => void
}) {
  useLocale()
  const [filters, setFilters] = useState<ProfileFilters>({mode: 'competitive', season: 'all', agent: 'all', map: 'all'})
  const all = useMemo(() => profileMatches(account.matches ?? []), [account.matches])
  const matches = useMemo(() => filterProfileMatches(all, account.riotId, filters), [all, account.riotId, filters])
  const stats = useMemo(() => aggregateProfile(matches, account.riotId), [matches, account.riotId])
  const selectFilter = (key: keyof ProfileFilters, value: string) => setFilters(previous => ({...previous, [key]: value}))
  const options = (values: string[], label: string) => [{value: 'all', label: t(label)}, ...[...new Set(values)].sort().map(value => ({value, label: displayText(value)}))]
  const clear = () => setFilters({mode: 'all', season: 'all', agent: 'all', map: 'all'})

  const modes = ['all', ...new Set(['competitive', ...all.map(profileMode)])]
  const narrowed = [filters.season, filters.agent, filters.map].some(value => value !== 'all')
  const coverage = t('Detailed statistics · {{detailed}} / {{count}} matches', {detailed: stats.detailed, count: stats.matches})
  const pending = matches.some(match => match.enrichmentPending)
  const notice = isSynchronizing ? t('Synchronizing match details…')
    : pending ? t('Some match details are unavailable. Refresh to retry.')
    : stats.detailed < stats.matches ? coverage : undefined
  const picker = (key: 'season' | 'agent' | 'map', glyph: IconType, label: string, allLabel: string, values: string[]) =>
    <Tooltip content={filters[key] === 'all' ? t(allLabel) : displayText(filters[key])}>
      <span className="pd-val-picker" data-active={filters[key] !== 'all' || undefined}>
        <Selector label={t(label)} isLabelHidden size="sm" variant="borderless" value={filters[key]} onChange={value => selectFilter(key, value)}
          options={options(values, allLabel).map(option => ({value: option.value, label: <span className="pd-val-option"><Icon icon={glyph} size="sm" /><span>{option.label}</span></span>}))} />
      </span>
    </Tooltip>

  return <div className="pd-val-frame">
    <div className="pd-val-filters">
      <div className="pd-val-modes" role="group" aria-label={t('Game mode')}>
        {modes.map(mode => <button key={mode} type="button" aria-pressed={filters.mode === mode} onClick={() => selectFilter('mode', mode)}>
          {mode === 'competitive' ? <Icon icon={Medal} size="sm" /> : null}
          {mode === 'all' ? t('All modes') : displayText(valorantModeName({mode}))}
        </button>)}
      </div>
      <div className="pd-val-pickers">
        {picker('season', CalendarRange, 'Act', 'All acts', [...(account.valorantAct ? [account.valorantAct] : []), ...all.flatMap(match => match.season ? [match.season] : [])])}
        {picker('agent', UserRound, 'Agent', 'All agents', all.map(match => profileAgent(match, account.riotId)))}
        {picker('map', MapIcon, 'Map', 'All maps', all.map(match => valorantMapName(match.map)))}
        {narrowed ? <IconButton label={t('Clear filters')} icon={<Icon icon={FilterX} />} variant="ghost" size="sm" onClick={clear} /> : null}
      </div>
    </div>

    {matches.length ? <>
      <Performance matches={matches} stats={stats} riotId={account.riotId} />
      <div className="pd-val-profile" data-short={matches.length < 5 || undefined}>
        <section className="pd-val-center" aria-label={t('Matches')} aria-busy={isSynchronizing}>
          <div className="pd-val-columns">
            <h3><Icon icon={HistoryIcon} />{t('Match history')}</h3>
            <span>{t('Score')}</span>
            <span>{t('Rank')} / RR</span>
            <span>K/D/A</span>
            <span className="pd-val-match__acs">ACS</span>
            <span className="pd-val-match__hs">HS%</span>
            <Tooltip content={coverage}><span className="pd-val-coverage" role="status" tabIndex={0}><Icon icon={Info} size="sm" label={coverage} /></span></Tooltip>
          </div>
          {notice ? <div className="pd-val-notice" role="status">{notice}</div> : null}
          <History matches={matches} riotId={account.riotId} showMode={filters.mode === 'all'} onSelect={onSelectMatch} />
        </section>

        <aside className="pd-val-rail" aria-label={t('Breakdown')}>
          <Breakdown matches={matches} riotId={account.riotId} by="agent" />
          <Breakdown matches={matches} riotId={account.riotId} by="map" />
        </aside>
      </div>
      <div className="pd-val-analysis">
        <AdvancedStats stats={stats} />
        <HitAccuracy head={stats.headshots} body={stats.bodyshots} legs={stats.legshots} />
        {stats.weapons.length ? <Panel title={t('Weapons')} icon={Crosshair} aside={evidence(stats.weaponMatches)}>
          <ul className="pd-val-list">
            {stats.weapons.slice(0, 5).map(row => <li key={row.label}>
              <span className="pd-val-list__name"><strong>{displayText(row.label)}</strong></span>
              <span className="pd-val-list__value">{formatNumber(row.kills)} {t('Kills')}<Share value={row.share} /></span>
            </li>)}
          </ul>
        </Panel> : null}
      </div>
    </> : isSynchronizing ? <div className="pd-val-notice" role="status">{t('Synchronizing match details…')}</div>
      : <EmptyState title={t('No matches in this selection')} description={t('Refresh with VALORANT running, or select another mode or act.')}
        actions={<Button label={t('Clear filters')} onClick={clear} />} />}
  </div>
}
