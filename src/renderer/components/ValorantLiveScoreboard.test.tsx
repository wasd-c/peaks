import {renderToStaticMarkup} from 'react-dom/server'
import {describe, expect, it} from 'vitest'
import type {MatchPlayer} from '../types'
import {ValorantLiveScoreboard} from './ValorantLiveScoreboard'

const render = (players: MatchPlayer[]) => renderToStaticMarkup(
  <ValorantLiveScoreboard match={{game: 'VALORANT', phase: 'live', teams: [{name: 'Blue', players}]}} onSelectPlayer={() => undefined} />,
)
const text = (html: string) => html.replace(/<[^>]*>/g, '')
const displayedKda = (html: string) => [...html.matchAll(/<td class="vls-kda-cell">(.*?)<\/td>/g)].map(match => text(match[1]))

describe('live Valorant scoreboard statistics', () => {
  it('presents the exact rank and agent once and keeps unresolved names legible', () => {
    const html = render([
      {name: 'First#EU', agent: 'Jett', currentRank: 'Ascendant 1'},
      {name: 'Second#EU', agent: 'New agent', currentRank: 'Regional qualifier'},
    ])
    expect(html).toContain('aria-label="Ascendant 1"')
    expect(html).toContain('alt="Jett"')
    const visible = text(html)
    expect(visible).not.toContain('Ascendant 1')
    expect(visible).not.toContain('Jett')
    expect(visible).toContain('New agent')
    expect(visible).toContain('Regional qualifier')
  })

  it('defaults to recent per-game averages when the game has shared only player history', () => {
    const html = render([{name: 'Jett#EU', overallStats: {matchesPlayed: 5, kills: 64, deaths: 50, assists: 25}}])
    expect(displayedKda(html)).toEqual(['12.8 / 10 / 5'])
    // Riot shares no VALORANT stats during a match, so there is no empty "Match" view to pick.
    expect(html).toContain('Averages from recent games')
    expect(html).not.toContain('Statistics source')
  })

  it('shows recent history placeholders instead of match dashes while history loads', () => {
    const html = render([{name: 'Jett#EU', statsLoading: true}, {name: 'Sage#EU'}])
    expect(html).toContain('class="vls-loading"')
    expect(html).not.toContain('Statistics source')
  })

  it('drops the statistics columns when neither the match nor any history has numbers', () => {
    const html = render([{name: 'Jett#EU', currentRank: 'Gold 2'}, {name: 'Sage#EU'}])
    expect(html).not.toContain('K/D/A')
    expect(html).not.toContain('data-metric="ACS"')
  })

  it('keeps every player on the selected match scope even when one has only recent statistics', () => {
    const html = render([
      {name: 'Sage#1', stats: {kills: 0, deaths: 2}, overallStats: {matchesPlayed: 2, kills: 40}},
      {name: 'Omen#2', overallStats: {matchesPlayed: 2, kills: 36, deaths: 22, assists: 10}},
    ])
    expect(displayedKda(html)).toEqual(['0 / 2 / —', '— / — / —'])
  })

  it('preserves a legacy K/D/A summary without inferring combat statistics or exposing hidden identities', () => {
    const html = render([{name: 'PrivateId#EU', hidden: true, score: '8 / 0 / 2', statsLoading: true}])
    expect(displayedKda(html)).toEqual(['8 / 0 / 2'])
    expect(html).not.toContain('PrivateId')
    expect(html).not.toContain('Fetching player statistics')
    expect(html).toContain('Hidden player 1')
    expect(html).toMatch(/<td class="vls-metric" data-metric="ACS">—<\/td>/)
  })
})
