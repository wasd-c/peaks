import {renderToStaticMarkup} from 'react-dom/server'
import {expect, it} from 'vitest'
import type {Account, Match} from '../types'
import {AccountMatchHistory} from './AccountMatchHistory'
import {knownValorantMapAsset, rankAsset, valorantRankAsset} from '../assets'
import {championArtwork, tftUnitPortrait} from '../profileAssets'

it('orders dated games across titles and keeps undated records in their original order', () => {
  const base: Match = {game: 'VALORANT', result: 'Unknown'}
  const matches: Match[] = [
    {...base, map: 'First undated'}, {...base, map: 'Ascent', playedAtTimestamp: 10},
    {...base, map: 'Second undated'}, {...base, game: 'Teamfight Tactics', map: 'Latest arena', playedAtTimestamp: 20},
  ]
  const account: Account = {id: 'demo', riotId: 'Owner#TEST', region: 'EUW', ranks: [], peakRanks: [], matches}
  const html = renderToStaticMarkup(<AccountMatchHistory account={account} onSelect={() => undefined} />)
  const matchButtons = Array.from(html.matchAll(/<strong>([^<]+)<\/strong>/g), hit => hit[1])
  expect(matchButtons).toEqual(['Latest arena', 'Ascent', 'First undated', 'Second undated'])
  expect(matches[0].map).toBe('First undated')
})

it('shows the recorded division and round score, including a surrender against the run of play', () => {
  const match: Match = {game: 'VALORANT', mode: 'Competitive', map: 'Sunset', result: 'Defeat', delta: '-11 RR', teams: [
    {name: 'Blue', score: 9, won: false, players: [{name: 'Owner#TEST', self: true, rankTier: 12, currentRank: 'Diamond 3'}]},
    {name: 'Red', score: 5, won: true, players: []},
  ]}
  const account: Account = {id: 'demo', riotId: 'Owner#TEST', region: 'EUW', ranks: [], peakRanks: [], matches: [match]}
  const html = renderToStaticMarkup(<AccountMatchHistory account={account} onSelect={() => undefined} />)
  expect(html).toContain(knownValorantMapAsset('Sunset'))
  expect(html).toContain(valorantRankAsset('Gold 1'))
  expect(html).not.toContain('>Gold 1<')
  expect(html).not.toContain('Diamond 3')
  expect(html).not.toContain('<table')
  expect(html).toMatch(/<b>9<\/b><i>:<\/i><b>5<\/b>/)
  expect(html).toContain('<small>Defeat</small>')
})

it('shows League champion, lane, verdict, farm and vision alongside the recorded division', () => {
  const match: Match = {game: 'League of Legends', mode: '420', result: 'Defeat', delta: '-18 LP', durationSeconds: 1800,
    teams: [{name: 'Blue', won: false, players: [{name: 'Owner#TEST', self: true, agent: '103', role: 'MIDDLE', rank: 'Gold IV',
      currentRank: 'Diamond I', stats: {kills: 12, deaths: 4, assists: 9, minions: 225, vision: 26}}]}]}
  const account: Account = {id: 'demo', riotId: 'Owner#TEST', region: 'EUW', ranks: [], matches: [match]}
  const html = renderToStaticMarkup(<AccountMatchHistory account={account} onSelect={() => undefined} />)
  expect(html).toContain(championArtwork('Ahri'))
  expect(html).toContain('<small>Mid · Ranked solo / duo</small>')
  expect(html).toMatch(/<b>12<\/b><i>\/<\/i><b>4<\/b><i>\/<\/i><b>9<\/b>/)
  expect(html).toContain('<small>Defeat</small>')
  expect(html).toContain('<b>7.5</b><small>CS / min</small>')
  expect(html).toContain('<b>26</b><small>Vision</small>')
  expect(html).toContain(rankAsset('League of Legends', 'Gold IV'))
  expect(html).toContain('−18')
  expect(html).not.toContain('Diamond I')
})

it('shows TFT placement, the account’s recorded board and active traits, and keeps its LP separate from League', () => {
  const playedAtTimestamp = 1_800_000_000_000
  const units = ['TFT17_Jinx', 'TFT17_Belveth', 'TFT17_Belveth', 'TFT17_Illaoi', 'TFT17_Akali', 'TFT17_Bard', 'TFT17_Aurora', 'TFT17_Fiora', 'UnbundledHistoryUnit']
    .map((id, index) => ({id, stars: index === 0 ? 3 : 2, items: index === 0 ? ['TFT_Item_InfinityEdge', 'TFT_Item_Bloodthirster'] : []}))
  const tft: Match = {game: 'Teamfight Tactics', mode: '1100', result: 'Top 4', delta: '+30 LP', playedAtTimestamp,
    teams: [{name: 'Lobby', players: [
      {name: 'Owner#TEST', self: true, rank: 'Emerald II', stats: {placement: 3, damage: 98, level: 9}, composition: {setNumber: 17,
        units, traits: [{id: 'TFT17_AnimaSquad', count: 4, tier: 2}, {id: 'TFT17_ShieldTank', count: 3, tier: 1},
          {id: 'TFT17_PsyOps', count: 2, tier: 1}, {id: 'TFT17_ASTrait', count: 1, tier: 0}]}},
      {name: 'Other#TEST', stats: {placement: 1}, composition: {setNumber: 17, units: [{id: 'TFT17_Briar', stars: 2}]}},
    ]}]}
  const league: Match = {game: 'League of Legends', mode: '420', result: 'Win', delta: '+19 LP', playedAtTimestamp,
    teams: [{name: 'Blue', won: true, players: [{name: 'Owner#TEST', self: true, agent: 'Ahri'}]}]}
  const account: Account = {id: 'demo', riotId: 'Owner#TEST', region: 'EUW', ranks: [], matches: [tft, league]}
  const html = renderToStaticMarkup(<AccountMatchHistory account={account} onSelect={() => undefined} />)
  expect(html).toContain('data-placement="3"')
  expect(html).toContain(tftUnitPortrait('TFT17_Jinx', 17))
  expect(html).toContain('Jinx, 3 stars')
  expect(html).not.toContain(tftUnitPortrait('TFT17_Briar', 17))
  expect(html.match(/class="tft-history-board__unit"/g)).toHaveLength(units.length)
  expect(html).toContain('UnbundledHistoryUnit, 2 stars')
  expect(html).toMatch(/<span class="tft-history-board__stars" data-stars="3"[^>]*>(?:<svg[^>]*>[\s\S]*?<\/svg>){3}<\/span>/)
  expect(html).toMatch(/tft-history-board__traits[\s\S]*Anima · 4[\s\S]*Vanguard · 3[\s\S]*Psionic · 2[\s\S]*tft-history-board__units/)
  expect(html).not.toContain('Challenger · 1')
  expect(html).toMatch(/aria-label="Jinx, 3 stars"[\s\S]*?tft-history-board__items[\s\S]*?aria-label="Infinity Edge"[\s\S]*?aria-label="Bloodthirster"/)
  expect(html).toContain('<b>98</b><small>Damage to players</small>')
  expect(html).toContain('1/1 Top 4')
  expect(html).toContain('1 W · 0 L')
  expect(html).toContain('+30 LP')
  expect(html).toContain('+19 LP')
  expect(html).not.toContain('+49 LP')
})

it('shows a PBE board from a set that has no archived catalog yet', () => {
  const pbe: Match = {game: 'Teamfight Tactics', mode: '1090', result: 'Placement', playedAtTimestamp: 1_800_000_000_000,
    teams: [{name: 'Players', players: [{name: 'Owner#PBE', self: true, stats: {placement: 6},
      composition: {units: [{id: 'DA_Yunara19', stars: 2}, {id: 'DA_Annie19', stars: 1}]}}]}]}
  const reported: Match = {...pbe, teams: [{name: 'Players', players: [{name: 'Owner#PBE', self: true, stats: {placement: 6},
    composition: {setNumber: 19, units: [{id: 'DA_Yunara19', stars: 2}]}}]}]}
  for (const match of [pbe, reported]) {
    const account: Account = {id: 'pbe', riotId: 'Owner#PBE', region: 'PBE', ranks: [], matches: [match]}
    const html = renderToStaticMarkup(<AccountMatchHistory account={account} onSelect={() => undefined} />)
    expect(tftUnitPortrait('DA_Yunara19')).toBeTruthy()
    expect(html).toContain(tftUnitPortrait('DA_Yunara19', 19))
    expect(html).toContain('Yunara, 2 stars')
  }
  expect(tftUnitPortrait('DA_Yunara19', 18)).toBeUndefined()
})

it('retains verified summary fields for a saved League match with no roster', () => {
  const account: Account = {id: 'demo', riotId: 'Owner#TEST', region: 'EUW', ranks: [], matches: [
    {game: 'League of Legends', agent: 'Ahri', mode: '420', result: 'Victory', score: '7 / 0 / 11', delta: '+21 LP'},
  ]}
  const html = renderToStaticMarkup(<AccountMatchHistory account={account} onSelect={() => undefined} />)
  expect(html).toContain('<strong>Ahri</strong>')
  expect(html).toMatch(/<b>7<\/b><i>\/<\/i><b>0<\/b><i>\/<\/i><b>11<\/b>/)
  expect(html).toContain('+21')
  expect(html).not.toContain('CS / min')
})
