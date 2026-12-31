import {hasExactValorantRankAsset, rankAsset} from '../assets'
import {displayText, useLocale} from '../i18n'
import type {Game} from '../types'
import {Tooltip} from '../ui'
import './accountRankEmblem.css'

const valorantTiers = ['Iron', 'Bronze', 'Silver', 'Gold', 'Platinum', 'Diamond', 'Ascendant', 'Immortal']
const leagueRank = /^(iron|bronze|silver|gold|platinum|emerald|diamond|master|grandmaster|challenger)(?:\s+(IV|III|II|I|[1-4]))?$/i

function valorantLabel(rank: string, tierId?: number) {
  const label = rank.replace(/\s+(I{1,3})$/i, (_, division: string) => ` ${division.length}`)
  if (label && hasExactValorantRankAsset(label)) return label
  // Some reports supply only the verified numeric tier or omit the division name.
  if (!rank && tierId === 27) return 'Radiant'
  if (tierId != null && Number.isInteger(tierId) && tierId >= 3 && tierId <= 26) {
    const tier = valorantTiers[Math.floor((tierId - 3) / 3)]
    if (!rank || tier.toLowerCase() === rank.toLowerCase()) return `${tier} ${(tierId - 3) % 3 + 1}`
  }
  return rank
}

export function AccountRankEmblem({game, rank, tierId, romanDivision, caption}: {game: Game; rank?: string; tierId?: number; romanDivision?: boolean; caption?: string}) {
  useLocale()
  const name = (rank ?? '').trim().replace(/^(unknown|unavailable|rank unavailable|—|-)$/i, '')
  const label = game === 'VALORANT' ? valorantLabel(name, tierId) : name
  if (!label) return null
  const league = game !== 'VALORANT' && leagueRank.exec(label)
  const localized = displayText(label)
  const description = caption ? `${caption} · ${localized}` : localized
  if (!league && !(game === 'VALORANT' && hasExactValorantRankAsset(label))) return <span title={description}>{localized}</span>
  const division = league ? league[2] : romanDivision ? /\s+([1-3])$/.exec(label)?.[1] : undefined
  const numeral = romanDivision && division ? ['I', 'II', 'III', 'IV'][Number(division) - 1] ?? division : division
  return <Tooltip content={description}>
    <span className="account-rank-emblem" role="img" aria-label={description}>
      <img src={rankAsset(game, label)} alt="" />
      {numeral ? <small aria-hidden="true">{numeral.toUpperCase()}</small> : null}
    </span>
  </Tooltip>
}
