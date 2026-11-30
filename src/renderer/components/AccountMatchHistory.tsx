import {Fragment} from 'react'
import {ChevronRight, History} from 'lucide-react'
import {knownValorantMapAsset, valorantMapName} from '../assets'
import {displayText, formatNumber, getLanguage, localeTags, t, useLocale} from '../i18n'
import {matchHistoryRow, type MatchHistoryRow} from '../matchHistoryRow'
import {championArtwork, gameProfileIcon} from '../profileAssets'
import {gameMode} from '../riotProfile'
import type {Account, Game, Match} from '../types'
import {EmptyState, Icon, VisuallyHidden} from '../ui'
import {AccountRankEmblem} from './AccountRankEmblem'
import {TftHistoryBoard} from './TftHistoryBoard'

const valid = (value?: number): value is number => typeof value === 'number' && Number.isFinite(value) && value >= 0
const leagueRoles: Record<string, string> = {TOP: 'Top', JUNGLE: 'Jungle', MIDDLE: 'Mid', BOTTOM: 'Bot', UTILITY: 'Support'}

function MatchOutcome({row, game}: {row: MatchHistoryRow; game: Game}) {
  const result = row.result === 'Unknown' ? undefined : t(row.result)
  if (game === 'Teamfight Tactics') {
    return <span className="account-outcome account-outcome--tft" data-placement={row.placement} data-result={row.result}>
      <VisuallyHidden>{row.placement == null ? t('Placement unavailable') : t('Placement') + ' '}</VisuallyHidden>
      <b className="account-outcome__value">{row.placement == null ? '—' : `#${formatNumber(row.placement)}`}</b>
    </span>
  }

  const rounds = game === 'VALORANT' ? row.score?.match(/^(\d+)-(\d+)$/) : undefined
  if (!row.score) return <span className="account-outcome" data-result={row.result}><b className="account-outcome__value">{result ?? '—'}</b></span>
  if (game === 'League of Legends') return <span className="account-outcome account-outcome--league" data-result={row.result}>
    <VisuallyHidden>K / D / A </VisuallyHidden>
    <span className="account-outcome__kda">{row.score.split('/').map((value, index) => <Fragment key={index}>
      {index > 0 ? <i>/</i> : null}<b>{value}</b>
    </Fragment>)}</span>
    {result ? <small>{result}</small> : null}
  </span>

  // A surrender can contradict the round count.
  const winnerByScore = rounds ? Number(rounds[1]) - Number(rounds[2]) : undefined
  const scoreExplainsResult = winnerByScore != null && row.result ===
    (winnerByScore === 0 ? 'Draw' : winnerByScore > 0 ? 'Victory' : 'Defeat')
  return <span className="account-outcome" data-result={row.result} title={result}>
    {rounds ? <span className="account-outcome__rounds"><b>{rounds[1]}</b><i>:</i><b>{rounds[2]}</b></span>
      : <b className="account-outcome__value">{row.score}</b>}
    {result && (scoreExplainsResult ? <VisuallyHidden>{result}</VisuallyHidden> : <small>{result}</small>)}
  </span>
}

/** The player's own line, in each game's terms. Absent evidence shows nothing rather than zeros. */
function performance(match: Match, {stats, score}: MatchHistoryRow): {value: string; label: string; title?: string}[] {
  if (!stats) return []
  const cells: {value: string; label: string; title?: string}[] = []
  if (match.game === 'VALORANT') {
    const kda = valid(stats.kills) && valid(stats.deaths) && valid(stats.assists)
    if (kda) cells.push({value: `${stats.kills} / ${stats.deaths} / ${stats.assists}`, label: 'K / D / A'})
    if (valid(stats.combatScore) && valid(stats.roundsPlayed) && stats.roundsPlayed > 0) {
      cells.push({value: formatNumber(stats.combatScore / stats.roundsPlayed, {maximumFractionDigits: 0}), label: 'ACS'})
    }
  } else if (match.game === 'League of Legends') {
    if (valid(stats.minions)) {
      const total = formatNumber(stats.minions)
      if (valid(match.durationSeconds) && match.durationSeconds > 0) {
        const perMinute = formatNumber(stats.minions * 60 / match.durationSeconds, {maximumFractionDigits: 1, minimumFractionDigits: 1})
        cells.push({value: perMinute, label: t('CS / min'), title: `${total} CS`})
      } else cells.push({value: total, label: 'CS'})
    }
    if (valid(stats.vision)) cells.push({value: formatNumber(stats.vision), label: t('Vision')})
    else if (score && valid(stats.kills) && valid(stats.deaths) && valid(stats.assists)) {
      cells.push({value: stats.deaths ? formatNumber((stats.kills + stats.assists) / stats.deaths, {maximumFractionDigits: 2}) : t('Perfect'), label: 'KDA'})
    }
  } else {
    if (valid(stats.level)) cells.push({value: formatNumber(stats.level), label: t('Level')})
    if (valid(stats.damage)) cells.push({value: formatNumber(stats.damage), label: t('Damage to players')})
    else if (valid(stats.playersEliminated)) cells.push({value: formatNumber(stats.playersEliminated), label: t('Eliminations')})
  }
  return cells
}

const signed = (value: number) => `${value > 0 ? '+' : value < 0 ? '−' : '±'}${Math.abs(value)}`

function dayLabel(timestamp: number): string {
  const day = new Date(timestamp), today = new Date()
  const start = (date: Date) => new Date(date.getFullYear(), date.getMonth(), date.getDate()).getTime()
  const days = Math.round((start(today) - start(day)) / 86_400_000)
  if (days === 0) return t('Today')
  if (days === 1) return t('Yesterday')
  return new Intl.DateTimeFormat(localeTags[getLanguage()], {weekday: 'long', day: 'numeric', month: 'long',
    ...(day.getFullYear() !== today.getFullYear() ? {year: 'numeric'} : {})}).format(day)
}

interface Entry {match: Match; row: MatchHistoryRow}
interface Day {key: string; label?: string; entries: Entry[]}

/** Calendar days, newest first; undated legacy records stay last in their source order. */
function byDay(entries: Entry[]): Day[] {
  const days: Day[] = []
  for (const entry of entries) {
    const timestamp = entry.match.playedAtTimestamp
    const date = valid(timestamp) && timestamp > 0 ? new Date(timestamp) : undefined
    const key = date ? `${date.getFullYear()}-${date.getMonth()}-${date.getDate()}` : 'undated'
    const last = days.at(-1)
    if (last?.key === key) last.entries.push(entry)
    else days.push({key, label: date ? dayLabel(timestamp!) : undefined, entries: [entry]})
  }
  // A single undated block needs no heading; after dated days it reads as "Earlier".
  for (const day of days) if (day.key === 'undated' && days.length > 1) day.label = t('Earlier')
  return days
}

function DaySummary({entries}: {entries: Entry[]}) {
  const headToHead = entries.filter(entry => entry.match.game !== 'Teamfight Tactics')
  const wins = headToHead.filter(entry => entry.row.result === 'Victory').length
  const losses = headToHead.filter(entry => entry.row.result === 'Defeat').length
  const totals = new Map<Game, {value: number; unit: 'RR' | 'LP'}>()
  for (const {match, row} of entries) {
    if (row.delta == null || !row.deltaUnit) continue
    totals.set(match.game, {value: (totals.get(match.game)?.value ?? 0) + row.delta, unit: row.deltaUnit})
  }
  const sharedLP = [...totals.values()].filter(total => total.unit === 'LP').length > 1
  return <span className="account-history__summary">
    {wins + losses ? <span>{t('{{wins}} W · {{losses}} L', {wins, losses})}</span> : null}
    {([4, 2] as const).map(target => {
      const games = entries.filter(({row}) => row.placementTarget === target)
      const top = games.filter(({row}) => row.result === 'Victory').length
      return games.length ? <span key={target}>{formatNumber(top)}/{formatNumber(games.length)} {t(target === 4 ? 'Top 4' : 'Top 2')}</span> : null
    })}
    {[...totals].map(([game, {value, unit}]) => <b key={game} data-direction={Math.sign(value)}>
      {unit === 'LP' && sharedLP ? <img src={gameProfileIcon(game)} alt={game} title={game} /> : null}
      {signed(value)} {unit}
    </b>)}
  </span>
}

function HistoryEntry({match, row, time, onSelect}: Entry & {time?: string; onSelect: (match: Match) => void}) {
  const {game} = match
  const isTft = game === 'Teamfight Tactics'
  const isLeague = game === 'League of Legends'
  const mode = displayText(gameMode(match))
  const queue = mode !== t('Unknown queue') && !/^\d+$/.test(mode) && mode !== game && !(isTft && /^TFT$/i.test(mode)) ? mode : undefined
  const map = match.map && !/^(unknown( map)?|current match|\d+)$/i.test(match.map) && !(isTft && /^TFT(?:set)?\d/i.test(match.map)) ? match.map : undefined
  const champion = isLeague && row.character ? row.character.names?.[getLanguage()] || row.character.name : undefined
  const title = isTft ? queue || map || game : isLeague ? champion || queue || map || game : (map && valorantMapName(map)) || game
  const role = isLeague && row.role ? leagueRoles[row.role.toUpperCase()] : undefined
  const set = row.composition?.setNumber
  const detail = isTft ? (set && t('Set {{set}}', {set})) :
    [isLeague ? (role && t(role)) || (!queue && map !== title ? displayText(map) : undefined) : row.character?.name,
      queue !== title ? queue : undefined].filter(Boolean).join(' · ')
  const mapArt = game === 'VALORANT' && map ? knownValorantMapAsset(map) : undefined
  const splash = isLeague && row.character ? championArtwork(row.character.characterId) : undefined
  const art = mapArt || splash || row.character?.image
  const line = performance(match, row)
  const duration = match.duration || (valid(match.durationSeconds) ? `${formatNumber(Math.floor(match.durationSeconds / 60))}m` : undefined)
  const logo = gameProfileIcon(game)

  return <button className="account-history__open" type="button" data-result={row.result} data-game={game}
    data-placement={row.placement} onClick={() => onSelect(match)}>
    {isTft ? <MatchOutcome row={row} game={game} /> : <span className="account-history__media" data-art={Boolean(art)}
      data-kind={mapArt ? 'map' : splash ? 'splash' : 'character'}>
      <img src={art ?? logo} alt={art ? '' : game} loading="lazy" />
      {(mapArt || splash) && row.character ? <img className="account-history__portrait" src={row.character.image} alt="" loading="lazy" /> : null}
      {art ? <img className="account-history__game" src={logo} alt={game} /> : null}
    </span>}
    <span className="account-history__match">
      {isTft ? <span className="account-history__heading">
        <img className="account-history__queue-icon" src={logo} alt={game} />
        {title !== game ? <strong>{title}</strong> : detail ? <small>{detail}</small> : null}
      </span> : <strong>{title}</strong>}
      {detail && (!isTft || title !== game) ? <small>{detail}</small> : null}
    </span>
    {isTft ? <TftHistoryBoard composition={row.composition} /> : <MatchOutcome row={row} game={game} />}
    <span className="account-history__line">
      {line.map(cell => <span key={cell.label} title={cell.title}><b>{cell.value}</b><small>{cell.label}</small></span>)}
    </span>
    <span className="account-history__rating">
      <AccountRankEmblem game={game} rank={row.rank} tierId={row.rankTier} />
      {row.delta != null && <b data-direction={Math.sign(row.delta)}>{signed(row.delta)} <small>{row.deltaUnit}</small></b>}
    </span>
    <span className="account-history__when">{time}{duration && <small>{duration}</small>}</span>
    <Icon icon={ChevronRight} size="sm" color="secondary" />
  </button>
}

export function AccountMatchHistory({account, onSelect}: {account: Account; onSelect: (match: Match) => void}) {
  useLocale()
  if (!account.matches?.length) return <EmptyState title={t('No recent matches')} icon={<Icon icon={History} color="secondary" />} />
  // Stable sort keeps the source order for undated legacy entries.
  const matches = [...account.matches].sort((a, b) => (b.playedAtTimestamp ?? 0) - (a.playedAtTimestamp ?? 0))
  const days = byDay(matches.map(match => {
    // Older owned League/TFT entries may have a summary but no participant roster.
    const savedSummary = account.owned !== false && match.game !== 'VALORANT' && !match.teams?.some(team => team.players.length)
    return {match, row: matchHistoryRow(match, savedSummary ? undefined : account.riotId)}
  }))
  const clock = new Intl.DateTimeFormat(localeTags[getLanguage()], {timeStyle: 'short'})
  return <div className="account-history" aria-label={t('Match history')} role="region">
    {days.map(day => <section key={day.key} className="account-history__day" aria-label={day.label}>
      {day.label ? <header className="account-history__day-header">
        <h3>{day.label}</h3>
        <DaySummary entries={day.entries} />
      </header> : null}
      <ol>
        {day.entries.map(({match, row}, index) => {
          const timestamp = match.playedAtTimestamp
          const time = valid(timestamp) && timestamp > 0 ? clock.format(timestamp) : match.playedAt && displayText(match.playedAt)
          return <li key={match.id ?? index}>
            <HistoryEntry match={match} row={row} time={time} onSelect={onSelect} />
          </li>
        })}
      </ol>
    </section>)}
  </div>
}
