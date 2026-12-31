import {Trophy} from 'lucide-react'
import {gameArtwork, valorantAgentPortraitAsset} from '../assets'
import {displayText, formatNumber, t} from '../i18n'
import type {favoriteCharacter} from '../riotProfile'
import type {Rank} from '../types'
import {Icon, Token, Tooltip, VisuallyHidden, type IconType} from '../ui'
import {RankMedia, rankLabel, rankRatingLabel} from './shared'

function ratingFor(rank?: Rank) {
  const value = rank?.rating
  return value != null && Number.isFinite(value) && value >= 0 ? value : undefined
}

export function ValorantProfileHero({rank, peak, act, meta, favorite, showActive}: {
  rank?: Rank
  peak?: Rank
  act?: string
  meta: [IconType, string, string][]
  favorite: ReturnType<typeof favoriteCharacter>
  showActive: boolean
}) {
  const label = rank?.tier.trim() ? rankLabel(rank) : undefined
  const rating = ratingFor(rank)
  const peakRating = ratingFor(peak)
  // Immortal and Radiant use a continuous leaderboard, not a 100 RR division.
  const bounded = label && /^(iron|bronze|silver|gold|platinum|diamond|ascendant)\b/i.test(label)
  const portrait = favorite && valorantAgentPortraitAsset(favorite.id)
  return <section className="pd-val-hero" aria-label={t('Current rating')}>
    <img className="pd-val-hero__scene" src={gameArtwork('VALORANT')} alt="" />
    {portrait ? <img className="pd-val-hero__portrait" data-agent={favorite.name} src={portrait} alt="" /> : null}
    <div className="pd-val-hero__meta">
      {meta.map(([glyph, title, value]) => <Tooltip key={title} content={title}>
        <span><Icon icon={glyph} size="sm" /><VisuallyHidden>{title} </VisuallyHidden>{value}</span>
      </Tooltip>)}
      {act ? <span className="pd-val-hero__act"><VisuallyHidden>{t('Act')} </VisuallyHidden>{act}</span> : null}
      {showActive ? <Token label={t('Active Riot account')} color="green" /> : null}
    </div>
    <div className="pd-val-hero__rank">
      {rank && label ? <RankMedia rank={rank} /> : null}
      <div>
        <h2>{label ? displayText(label) : t('Rank unavailable')}</h2>
        {rating != null ? <div className="pd-val-hero__rating">
          <strong>{rankRatingLabel('VALORANT', rating)}</strong>
          {bounded && rating <= 100 ? <meter aria-label={t('Current rating')} min={0} max={100} value={rating} /> : null}
        </div> : null}
      </div>
    </div>
    <div className="pd-val-hero__footer">
      {peak ? <Tooltip content={t('Peak rating')}>
        <span className="pd-val-hero__peak">
          <Icon icon={Trophy} size="sm" /><VisuallyHidden>{t('Peak rating')} </VisuallyHidden>
          <RankMedia rank={peak} />
          <strong>{displayText(rankLabel(peak))}</strong>
          {peakRating != null ? <span>{rankRatingLabel('VALORANT', peakRating)}</span> : null}
          {rank?.peakSeason ? <span>{rank.peakSeason}</span> : null}
        </span>
      </Tooltip> : null}
      {favorite ? <span className="pd-val-hero__favorite">
        <span>{t('Most played')}</span><strong>{favorite.name} × {formatNumber(favorite.count)}</strong>
      </span> : null}
    </div>
  </section>
}
