import {renderToStaticMarkup} from 'react-dom/server'
import {describe, expect, it} from 'vitest'
import type {Account, Match, Rank} from '../types'
import {LayerProvider} from '../ui'
import {ProfileHero} from './AccountScreen'
import {ValorantAccountProfile} from './ValorantAccountProfile'

const account: Account = {id: 'account', riotId: 'Player#TAG', region: 'EU', ranks: []}
const match: Match = {
  id: 'ranked', game: 'VALORANT', result: 'Loss', mode: 'competitive', map: 'Ascent', delta: '-14 RR',
  teams: [
    {name: 'Blue', score: 9, won: false, players: [{name: account.riotId, self: true, agent: 'Skye', rankTier: 22, stats: {kills: 16, deaths: 9, assists: 3}}]},
    {name: 'Red', score: 5, won: true, players: []},
  ],
}

function hero(rank: Omit<Rank, 'game'>) {
  return renderToStaticMarkup(<LayerProvider>
    <ProfileHero account={{...account, ranks: [{...rank, game: 'VALORANT'}]}} game="VALORANT" isActive />
  </LayerProvider>)
}

function profile(matches: Match[], synchronizing = false) {
  return renderToStaticMarkup(<LayerProvider>
    <ValorantAccountProfile account={{...account, matches}} isSynchronizing={synchronizing} onSelectMatch={() => undefined} />
  </LayerProvider>)
}

describe('VALORANT profile', () => {
  it('only uses a 100 RR meter for a bounded division with a known rating', () => {
    const ascendant = hero({tier: 'Ascendant', division: '2', rating: 68})
    expect(ascendant).toContain('Ascendant 2')
    expect(ascendant).toMatch(/<meter [^>]*max="100" value="68"/)
    expect(hero({tier: 'Gold', division: '1', rating: 0})).toContain('0 RR')
    expect(hero({tier: 'Gold', division: '1'})).not.toContain('<meter')
    const immortal = hero({tier: 'Immortal', division: '1', rating: 85})
    expect(immortal).toContain('85 RR')
    expect(immortal).not.toContain('<meter')
    expect(hero({tier: 'Radiant', rating: 753})).not.toContain('<meter')
  })

  it('shows the verdict of a surrender alongside the historical division and signed reward', () => {
    const html = profile([match, {...match, id: 'casual', mode: 'Unrated', map: 'Haven'}])
    expect(html).toContain('aria-label="Ascendant 2"')
    expect(html).toContain('<small>Defeat</small>')
    expect(html).toContain('-14<small> RR</small>')
    expect(html).toContain('data-result="Defeat"')
    expect(html).not.toContain('Haven')
  })

  it('limits form to ten matches, keeping the whole filtered history available', () => {
    const html = profile(Array.from({length: 12}, (_, id) => ({...match, id: String(id)})))
    expect(html).toContain('Last 10 results')
    expect(html).toContain('0 W · 10 L · 0 D')
    expect(html.match(/class="pd-val-match"/g)).toHaveLength(12)
  })

  it('keeps loaded matches available while syncing and waits before declaring an empty selection', () => {
    expect(profile([], true)).not.toContain('No matches in this selection')
    expect(profile([])).toContain('No matches in this selection')
    const html = profile([match], true)
    expect(html).toContain('Synchronizing match details')
    expect(html).toContain('class="pd-val-match"')
  })
})
