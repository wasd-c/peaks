import {useMemo, useState, type ReactNode} from 'react'
import {Button, EmptyState, Icon, IconButton, ProgressBar, Selector, Text, Tooltip, VStack, VisuallyHidden} from '../ui'
import {ChevronRight, Info} from 'lucide-react'
import {aggregateProfile, filterProfileMatches, profileAgent, profileBreakdown, profileMatches, profileMode, type ProfileFilters} from '../accountProfile'
import {knownValorantMapAsset, valorantAgentAsset, valorantMapName} from '../assets'
import {AccountRankEmblem} from '../components/AccountRankEmblem'
import {HitAccuracy} from '../components/HitAccuracy'
import {displayText, formatNumber, t, useLocale} from '../i18n'
import {matchHistoryRow} from '../matchHistoryRow'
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

/** A titled block of a side rail, in VALORANT's angular frame. */
function Panel({title, aside, children}: {title: string; aside?: ReactNode; children: ReactNode}) {
  return <section className="pd-val-panel" aria-label={title}>
    <header className="pd-val-panel__header"><h3>{title}</h3>{aside}</header>
    {children}
  </section>
}

function Stat({label, value, detail, help}: {label: string; value: string; detail?: string; help?: string}) {
  return <div className="pd-val-stat">
    <dt>{label}{help ? <Tooltip content={help} focusTrigger="always" touchTrigger="tap" hasHoverIndication={false}>
      <IconButton label={t('About {{metric}}', {metric: label})} icon={<Icon icon={Info} size="sm" />} variant="ghost" size="sm" />
    </Tooltip> : null}</dt>
    <dd><b>{value}</b>{detail ? <small>{detail}</small> : null}</dd>
  </div>
}

/** Last results, newest first: the shape of the current streak at a glance. */
function Form({matches, riotId}: {matches: Match[]; riotId: string}) {
  const recent = matches.slice(0, FORM_LENGTH).map(match => matchHistoryRow(match, riotId).result)
  if (!recent.length) return null
  const letter = {Victory: t('W'), Defeat: t('L'), Draw: t('D'), Unknown: '?'}
  return <ol className="pd-val-form" aria-label={t('Last {{count}} results', {count: recent.length})}>
    {recent.map((result, index) => <li key={index} data-result={result} title={t(result === 'Unknown' ? 'Unknown result' : result)}>
      <span aria-hidden>{letter[result]}</span><VisuallyHidden>{t(result === 'Unknown' ? 'Unknown result' : result)}</VisuallyHidden>
    </li>)}
  </ol>
}

/** The match history, the profile's centrepiece: score and RR first, then the player's own line. */
function History({matches, riotId, onSelect}: {matches: Match[]; riotId: string; onSelect: (match: Match) => void}) {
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
      const mode = displayText(profileMode(match))
      return <li key={match.id ?? index}>
        <button type="button" className="pd-val-match" data-result={row.result} onClick={() => onSelect(match)}
          aria-label={t('View match: {{name}} · {{playedAt}} · {{result}}', {name: map, playedAt: displayText(match.playedAt), result: displayText(match.result)})}>
          {art ? <img className="pd-val-match__map" src={art} alt="" loading="lazy" /> : null}
          <span className="pd-val-match__agent">
            <img src={valorantAgentAsset(agent)} alt={displayText(agent)} loading="lazy" />
          </span>
          <span className="pd-val-match__where">
            <strong>{map}</strong>
            <small>{[mode, match.playedAt && displayText(match.playedAt)].filter(Boolean).join(' · ')}</small>
          </span>
          <span className="pd-val-match__score" title={result}>
            {rounds ? <><b>{rounds[1]}</b><i>:</i><b>{rounds[2]}</b></> : <b>{row.score ?? '—'}</b>}
            {result ? scoreExplains ? <VisuallyHidden>{result}</VisuallyHidden> : <small>{result}</small> : null}
          </span>
          <span className="pd-val-match__rating">
            <AccountRankEmblem game="VALORANT" rank={row.rank} tierId={row.rankTier} />
            {row.delta != null ? <b data-direction={Math.sign(row.delta)}>{row.delta > 0 ? '+' : ''}{row.delta}<small> RR</small></b> : null}
          </span>
          <span className="pd-val-match__line">
            <b>{number(stats.kills, 0)}<i>/</i>{number(stats.deaths, 0)}<i>/</i>{number(stats.assists, 0)}</b>
            <small>K/D/A</small>
          </span>
          <span className="pd-val-match__stat"><b>{number(stats.acs, 0)}</b><small>ACS</small></span>
          <span className="pd-val-match__stat"><b>{percent(stats.headshotRate)}</b><small>HS%</small></span>
          <Icon icon={ChevronRight} size="sm" color="secondary" />
        </button>
      </li>
    })}
  </ol>
}

/** Win rate as a thin bar under the row, so lists stay scannable without a table. */
function Share({value}: {value?: number}) {
  return <span className="pd-val-share" aria-hidden><span style={{inlineSize: `${Math.max(0, Math.min(100, value ?? 0))}%`}} /></span>
}

function Agents({matches, riotId}: {matches: Match[]; riotId: string}) {
  const rows = profileBreakdown(matches, riotId, 'agent').slice(0, 5)
  return <ul className="pd-val-list">
    {rows.map(row => <li key={row.label} className="pd-val-list__row">
      <img className="pd-val-list__agent" src={valorantAgentAsset(row.label)} alt="" loading="lazy" />
      <span className="pd-val-list__name"><strong>{displayText(row.label)}</strong><small>{evidence(row.matches)}</small></span>
      <span className="pd-val-list__value"><b>{percent(row.winRate)}</b><small>{t('Win rate')}</small></span>
      <Share value={row.winRate} />
    </li>)}
  </ul>
}

function Maps({matches, riotId}: {matches: Match[]; riotId: string}) {
  const rows = profileBreakdown(matches, riotId, 'map').slice(0, 5)
  return <ul className="pd-val-list">
    {rows.map(row => {
      const art = knownValorantMapAsset(row.label)
      return <li key={row.label} className="pd-val-list__row pd-val-list__row--map">
        {art ? <img className="pd-val-list__art" src={art} alt="" loading="lazy" /> : null}
        <span className="pd-val-list__name"><strong>{displayText(row.label)}</strong><small>{evidence(row.matches)}</small></span>
        <span className="pd-val-list__value"><b>{percent(row.winRate)}</b><small>{t('Win rate')}</small></span>
        <Share value={row.winRate} />
      </li>
    })}
  </ul>
}

function Weapons({weapons}: {weapons: {label: string; kills: number; share: number}[]}) {
  return <ul className="pd-val-list">
    {weapons.slice(0, 5).map(row => <li key={row.label} className="pd-val-list__row pd-val-list__row--plain">
      <span className="pd-val-list__name"><strong>{displayText(row.label)}</strong></span>
      <span className="pd-val-list__value"><b>{formatNumber(row.kills)}</b><small>{t('Kills')}</small></span>
      <Share value={row.share} />
    </li>)}
  </ul>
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
  // Act, agent and map stay compact pickers; one is accented once it narrows the history.
  const picker = (key: 'season' | 'agent' | 'map', label: string, allLabel: string, values: string[]) =>
    <span className="pd-val-picker" data-active={filters[key] !== 'all' || undefined}>
      <Selector label={t(label)} isLabelHidden size="sm" variant="borderless" value={filters[key]} onChange={value => selectFilter(key, value)} options={options(values, allLabel)} />
    </span>
  const filterBar = <div className="pd-val-filters">
    <div className="pd-val-modes" role="group" aria-label={t('Game mode')}>
      {modes.map(mode => <button key={mode} type="button" aria-pressed={filters.mode === mode} onClick={() => selectFilter('mode', mode)}>
        {mode === 'all' ? t('All modes') : displayText(mode)}
      </button>)}
    </div>
    <div className="pd-val-pickers">
      {picker('season', 'Act', 'All acts', [...(account.valorantAct ? [account.valorantAct] : []), ...all.flatMap(match => match.season ? [match.season] : [])])}
      {picker('agent', 'Agent', 'All agents', all.map(match => profileAgent(match, account.riotId)))}
      {picker('map', 'Map', 'All maps', all.map(match => valorantMapName(match.map)))}
    </div>
  </div>

  // The wrapper is the size container: an element cannot query its own width.
  return <div className="pd-val-frame"><div className="pd-val-profile">
    <aside className="pd-val-rail pd-val-rail--start" aria-label={t('Performance')}>
      <Panel title={t('Performance')} aside={<Form matches={matches} riotId={account.riotId} />}>
        <dl className="pd-val-kpis">
          <Stat label={t('Damage / round')} value={number(stats.adr)} detail={evidence(stats.coverage.adr)} />
          <Stat label="K/D" value={number(stats.kd, 2)} detail={evidence(stats.detailed)} />
          <Stat label={t('Headshot %')} value={percent(stats.headshotRate)} detail={evidence(stats.coverage.shots)} />
          <Stat label={t('Win rate')} value={percent(stats.winRate)} detail={t('{{wins}} W · {{losses}} L · {{draws}} D', stats)} />
        </dl>
      </Panel>
      <Panel title={t('Advanced statistics')}>
        <dl className="pd-val-details">
          <Stat label="ACS" value={number(stats.acs)} help={t('Average combat score per round.')} />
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
      <HitAccuracy head={stats.headshots} body={stats.bodyshots} legs={stats.legshots} />
    </aside>

    <main className="pd-val-center" aria-label={t('Matches')}>
      <div className="pd-val-center__bar">
        {filterBar}
        <Text color="secondary" type="supporting" role="status">{t('Detailed statistics · {{detailed}} / {{count}} matches', {detailed: stats.detailed, count: stats.matches})}</Text>
      </div>
      {isSynchronizing ? <ProgressBar label={t('Synchronizing match details…')} isIndeterminate variant="neutral" />
        : matches.some(match => match.enrichmentPending) ? <Text type="supporting" color="secondary">{t('Some match details are unavailable. Refresh to retry.')}</Text> : null}
      {matches.length ? <History matches={matches} riotId={account.riotId} onSelect={onSelectMatch} />
        : <EmptyState title={t('No matches in this selection')} description={t('Refresh with VALORANT running, or select another mode or act.')}
          actions={<Button label={t('Clear filters')} onClick={clear} />} />}
    </main>

    <aside className="pd-val-rail pd-val-rail--end" aria-label={t('Breakdown')}>
      {matches.length ? <>
        <Panel title={t('Agents')}><Agents matches={matches} riotId={account.riotId} /></Panel>
        <Panel title={t('Maps')}><Maps matches={matches} riotId={account.riotId} /></Panel>
        {stats.weapons.length ? <Panel title={t('Weapons')} aside={<Text type="supporting" color="secondary">{evidence(stats.weaponMatches)}</Text>}>
          <Weapons weapons={stats.weapons} />
        </Panel> : null}
      </> : null}
    </aside>
  </div></div>
}
