import {renderToStaticMarkup} from 'react-dom/server'
import {LayerProvider} from '../ui'
import {describe, expect, it} from 'vitest'
import {CurrentMatchScreen} from './CurrentMatchScreen'
import type {AppState, CurrentMatch, Game, SessionPhase} from '../types'

const render = (match: CurrentMatch, detected = true, onStateChange?: (state: AppState) => void) => {
  const state: AppState = {
    locked: false, hasPasscode: true, pinMode: 'unlock', pinError: '', accounts: [], followed: [], searchHistory: [],
    currentMatch: match, gameDetected: detected,
    settings: {autoLockMinutes: 0, lockOnBlur: false, reduceMotion: false, riotApiConfigured: false, clipboardClearSeconds: 15},
    riotClient: {detected: true, label: 'Connected'},
  }
  return renderToStaticMarkup(<LayerProvider><CurrentMatchScreen state={state} onSelectPlayer={() => undefined} onStateChange={onStateChange} /></LayerProvider>)
}

const stages: [Game, SessionPhase, string][] = [
  ['VALORANT', 'lobby', 'Lobby'], ['League of Legends', 'matchmaking', 'In queue'],
  ['Teamfight Tactics', 'readycheck', 'Match found'], ['VALORANT', 'pregame', 'Agent select'],
  ['League of Legends', 'pregame', 'Champion select'], ['Teamfight Tactics', 'pregame', 'Getting ready'],
  ['Teamfight Tactics', 'live', 'In game'],
]

describe('Current match session stages', () => {
  it.each([true, false])('never uses a game artwork banner, detected=%s', detected => {
    const html = render({game: 'VALORANT', map: 'Ascent', teams: []}, detected)
    expect(html).not.toContain('background-image')
    expect(html).toContain('peaks-screen--current-match')
  })
  it.each(stages)('labels %s %s accurately', (game, phase, label) => {
    const html = render({game, phase, teams: []})
    expect(html).toContain(label)
    expect(html).not.toContain('Unknown map')
    if (game === 'Teamfight Tactics') expect(html).not.toContain('Deathmatch')
    if (phase !== 'live') expect(html).not.toContain('This match')
  })

  it('aligns recent averages under the agent lineup without repeating labels or displaying stale scores', () => {
    const html = render({game: 'VALORANT', phase: 'pregame', map: 'Lotus', mode: 'competitive', elapsed: 'Live', teams: [{
      name: 'Blue', players: ['Clove', 'Iso', 'Sova', 'Jett', 'Chamber'].map((agent, index) => ({
        agent, name: `Player${index}#EU`, self: index === 2, currentRankTier: 22, peakRankTier: 24, peakRankSeason: 'V26:A1',
        overallStats: {matchesPlayed: 5, kills: 114, deaths: 85, assists: 22, roundsPlayed: 100, combatScore: 25300,
          damage: 17000, headshots: 78, bodyshots: 112, legshots: 10, wins: 4},
        stats: {kills: 51, deaths: 42, assists: 11}, score: '51 / 42 / 11',
      })),
    }]})
    expect(html).toContain('aria-label="Your team"')
    expect(html.match(/class="vas-art"/g)).toHaveLength(5)
    expect(html.match(/draggable="true"/g)).toHaveLength(5)
    expect(html).toContain('aria-label="Ascendant 2"')
    expect(html).toContain('aria-label="Peak · V26:A1 · Immortal 1"')
    expect(html).toContain('Headshot merchant')
    expect(html).toContain('Win collector')
    for (const label of ['K/D/A', 'K/D', 'ACS', 'ADR', 'HS%']) {
      expect(html.split(`data-stat="${label}"`)).toHaveLength(2)
    }
    const visible = html.replace(/<[^>]*>/g, '')
    expect(visible).toContain('22.8 / 17 / 4.4')
    expect(visible).toContain('1.34')
    expect(visible).not.toContain('51 / 42 / 11')
    expect(visible).not.toContain('Live')
    expect(visible.match(/Recent 5 games/g)).toHaveLength(1)
    expect(visible).not.toContain('Drag cards to arrange')
  })

  it('keeps incognito stats private and distinguishes waiting for a pick from fetching history', () => {
    const html = render({game: 'VALORANT', phase: 'pregame', elapsed: '00:23', teams: [{name: 'Blue', players: [
      {name: 'Private#EU', self: true, hidden: true, currentRank: 'Gold 1', agent: 'Sova', statsLoading: true, overallStats: {kills: 999}},
      {name: 'PrivateAlly#EU', hidden: true, agent: 'Iso'},
      {name: 'Friend#EU', agent: 'Agent not selected', statsLoading: true},
    ]}]})
    expect(html).not.toMatch(/Private(Ally)?#EU|999|Agent not selected/)
    expect(html).toContain('00:23')
    expect(html).toContain('Choosing agent')
    expect(html).toContain('Reorder You, position 1')
    expect(html).toContain('Hidden player 2')
    expect(html).toContain('aria-label="Gold 1"')
    expect(html.match(/aria-busy="true"/g)).toHaveLength(1)
    expect(html.match(/class="vas-unavailable"/g)).toHaveLength(2)
    expect(html).toContain('ant-skeleton')
  })

  it('keeps both teams in agent select and omits unavailable rows and duplicate sample counts', () => {
    const html = render({game: 'VALORANT', phase: 'pregame', isStale: true, teams: [
      {name: 'Red', players: [{name: 'Other#EU', overallStats: {matchesPlayed: 3, kills: 30, deaths: 24}}]},
      {name: 'Blue', players: [{name: 'Self#EU', self: true, overallStats: {matchesPlayed: 5, kills: 84, deaths: 60}}]},
    ]})
    expect(html.indexOf('Self#EU')).toBeLessThan(html.indexOf('Other#EU'))
    expect(html.match(/<table/g)).toHaveLength(2)
    expect(html).toContain('Awaiting update')
    expect(html).toContain('Averages from recent games')
    expect(html).not.toContain('data-stat="ADR"')
    expect(html).not.toContain('draggable="true"')
  })

  it('shows party readiness only until the ready check', () => {
    const party = {game: 'VALORANT' as const, partySize: 1, partyMax: 5, teams: [{name: 'Party', players: [
      {name: 'PrivateSelf#EU', hidden: true, self: true, leader: true, ready: true},
    ]}]}
    const lobby = render({...party, phase: 'lobby'})
    expect(lobby).toContain('1 / 5 player in your party')
    expect(lobby).toContain('Your party')
    expect(lobby).toContain('Leader')
    expect(lobby).toContain('Ready')
    expect(lobby).not.toContain('PrivateSelf')
    expect(lobby).not.toContain('Choosing agent')
    const ready = render({...party, phase: 'readycheck'})
    expect(ready).toContain('Accept the match in your game client.')
    expect(ready).not.toContain('>Ready<')
  })

  it('uses the actual party count and queue mode without inventing a map, timer, or five-player team', () => {
    const html = render({
      game: 'Teamfight Tactics', phase: 'lobby', mode: 'Normal', queue: '1090', partySize: 3, partyMax: 8,
      teams: [{name: 'Party', players: [{name: 'You#EUW', self: true}, {name: 'One#EUW'}, {name: 'Two#EUW'}]}],
    })
    expect(html).toContain('3 / 8 players in your party')
    expect(html).toContain('Your lobby')
    expect(html).toContain('Normal')
    expect(html).not.toContain('1090')
    expect(html).not.toContain('Just started')
    expect(html).not.toContain('Agent unavailable')
    expect(html).not.toContain('Opponents')
    expect(html.match(/class="[^"]*pmc-card pmc-card--/g)).toHaveLength(3)
  })

  it('does not mistake party readiness for acceptance of a found match', () => {
    const html = render({game: 'League of Legends', phase: 'readycheck', elapsed: '00:42', teams: [{
      name: 'Party', score: 12, players: [{name: 'You#EUW', self: true, ready: true}, {name: 'Friend#EUW', ready: false}],
    }]})
    expect(html).toContain('00:42')
    expect(html).not.toContain('Accepted')
    expect(html).not.toContain('Pending')
    expect(html).toContain('Accept the match in your game client.')
    expect(html).not.toContain('pmc-team__score')
  })

  it('keeps the map, team score, and reordering without the tag legend in an active game', () => {
    const html = render({game: 'VALORANT', phase: 'live', mode: 'competitive', map: 'Ascent', elapsed: '18:20', teams: [
      {name: 'Blue', score: 9, players: [{name: 'You#EUW', self: true}, {name: 'Friend#EUW'}]},
      {name: 'Red', score: 5, players: [{name: 'Opponent#EUW'}]},
    ]})
    expect(html).toContain('Ascent')
    expect(html).toContain('Competitive')
    expect(html.replace(/<[^>]+>/g, '')).toContain('9 : 5')
    expect(html).not.toContain('pmc-legend')
    expect(html).not.toContain('This match')
    expect(html).not.toContain('Past games')
    expect(html).toContain('Reorder You#EUW')
  })

  it.each(['VALORANT', 'League of Legends'] as const)('keeps the friendly score green when %s supplies opponents first', game => {
    const html = render({game, phase: 'live', teams: [
      {name: 'Red', score: 1, players: [{name: 'Opponent#EUW'}]},
      {name: 'Blue', score: 4, players: [{name: 'You#EUW', self: true}]},
    ]})
    expect(html.replace(/<[^>]+>/g, '')).toContain('4 : 1')
    expect(html).toMatch(/class="[^"]*pmc-score--ally[^"]*"[^>]*>4</)
    expect(html).toMatch(/class="[^"]*pmc-score--enemy[^"]*"[^>]*>1</)
    // The header's display size comes from CSS; no inline body size may pin it small.
    expect(html).toContain('<span class="pmc-match-banner__score">')
  })

  it('keeps scores neutral if the local player is not identified', () => {
    const html = render({game: 'VALORANT', phase: 'live', teams: [
      {name: 'Blue', score: 4, players: [{name: 'Player#EUW'}]},
      {name: 'Red', score: 1, players: [{name: 'Opponent#EUW'}]},
    ]})
    expect(html).not.toContain('pmc-score--ally')
    expect(html).not.toContain('pmc-score--enemy')
  })

  it('does not enable card movement while a roster is stale', () => {
    const html = render({game: 'League of Legends', phase: 'pregame', isStale: true, teams: [{name: 'Blue', players: [{name: 'You#EUW'}, {name: 'Other#EUW'}]}]})
    expect(html).toContain('Awaiting update')
    expect(html).not.toContain('Reorder You#EUW')
  })

  it('names all supported games in the empty session state', () => {
    const html = render({}, false)
    for (const game of ['VALORANT', 'League of Legends', 'Teamfight Tactics']) expect(html).toContain(game)
    expect(html).toContain('No active session')
  })

  it.each([
    ['without a session', {}, false],
    ['in a live game', {game: 'VALORANT', phase: 'live', teams: [{name: 'Blue', players: [{name: 'You#EUW', self: true}]}]}, true],
  ] as const)('offers the Streamer Mode switch on the header line %s', (_label, match, detected) => {
    const html = render(match as CurrentMatch, detected, () => undefined)
    expect(html).toContain('pd-streamer-toggle')
    expect(html).toContain('aria-label="Streamer Mode"')
  })
})
