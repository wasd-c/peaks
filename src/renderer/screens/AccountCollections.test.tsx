import {renderToStaticMarkup} from 'react-dom/server'
import {LayerProvider} from '../ui'
import {describe, expect, it} from 'vitest'
import {AccountTable} from '../components/AccountTable'
import {PlayerPrivacyProvider} from '../components/PlayerPrivacy'
import type {AppState, Game} from '../types'
import {OverviewScreen} from './OverviewScreen'
import {WatchlistScreen} from './FollowedScreen'

const games: Game[] = ['VALORANT', 'League of Legends', 'Teamfight Tactics']
const state: AppState = {
  locked: false, hasPasscode: true, pinMode: 'unlock', pinError: '',
  accounts: games.map((game, index) => ({id: `account-${index}`, riotId: `Account${index}#TEST`, region: 'EUW', ranks: [{game, tier: 'Unranked'}]})),
  followed: games.map((game, index) => ({id: `player-${index}`, riotId: `Watched${index}#TEST`, region: 'EUW', game})),
  searchHistory: [], currentMatch: {}, gameDetected: false,
  settings: {autoLockMinutes: 0, lockOnBlur: false, streamerMode: false, reduceMotion: true, riotApiConfigured: false, clipboardClearSeconds: 15},
  riotClient: {detected: false, label: 'Offline'},
}
const noop = () => undefined

describe('account and watched-player collections', () => {
  it('renders a real table, defaults to recent connections and keeps icon and actions unsortable', () => {
    const tableState = {...state, accounts: state.accounts.map((account, index) => ({...account, nickname: index === 1 ? 'My account' : undefined, lastConnectedAt: index === 1 ? Date.UTC(2026, 8, 21) : undefined}))}
    const html = renderToStaticMarkup(<LayerProvider><PlayerPrivacyProvider state={tableState}>
      <AccountTable accounts={tableState.accounts} onSelect={noop} onUse={noop} onEdit={noop} />
    </PlayerPrivacyProvider></LayerProvider>)
    expect(html).toContain('<table')
    const headers = html.match(/<thead[\s\S]*?<\/thead>/)?.[0] ?? ''
    expect(headers).toContain('Name')
    expect(headers).toContain('Last connection date')
    expect(headers.match(/ant-table-column-has-sorters/g)).toHaveLength(2)
    expect(headers).not.toContain('Icon')
    const body = html.match(/<tbody[\s\S]*?<\/tbody>/)?.[0] ?? ''
    expect(body.indexOf('My account')).toBeLessThan(body.indexOf('Account0'))
    expect(body).toContain('Not recorded')
    expect(body).toContain('Use')
    expect(body).toContain('Edit')
  })
  it('shows accounts from every game without a game selector', () => {
    const html = renderToStaticMarkup(<LayerProvider><PlayerPrivacyProvider state={state}>
      <OverviewScreen state={state} view="grid" onView={noop} onSelect={noop} onAdd={noop} onUse={noop} onEdit={noop} />
    </PlayerPrivacyProvider></LayerProvider>)
    state.accounts.forEach(account => expect(html).toContain(account.riotId))
    expect(html).toContain('Find an account')
    expect(html).toContain('Grid view')
    expect(html).toContain('Carousel view')
    expect(html).not.toContain('Table view')
    expect(html).not.toContain('All games')
    expect(html).not.toContain('role="tab"')
  })

  it('shows ranked games and marks only the current Riot session in the grid', () => {
    const gridState = {...state, activeAccountId: 'account-1', accounts: [
      {...state.accounts[0], connected: true, ranks: [{game: 'VALORANT' as const, tier: ' unranked '}]},
      {...state.accounts[1], ranks: [
        {game: 'Teamfight Tactics' as const, tier: 'Emerald', division: 'II'},
        {game: 'League of Legends' as const, tier: 'Diamond', division: 'IV'},
        {game: 'VALORANT' as const, tier: 'Ascendant', division: '2'},
      ]},
    ]}
    const html = renderToStaticMarkup(<LayerProvider><PlayerPrivacyProvider state={gridState}>
      <OverviewScreen state={gridState} view="grid" onView={noop} onSelect={noop} onAdd={noop} onUse={noop} onEdit={noop} />
    </PlayerPrivacyProvider></LayerProvider>)
    expect(html.match(/aria-current="true"/g)).toHaveLength(1)
    expect(html).toMatch(/aria-label="Account1#TEST" aria-current="true"/)
    expect(html).not.toContain('>Signed in<')
    expect(html.match(/class="account-rank-emblem"/g)).toHaveLength(3)
    expect(html.match(/pd-account-tile__rank"/g)).toHaveLength(3)
    for (const rank of ['Ascendant 2', 'Diamond IV', 'Emerald II']) expect(html).toContain(`>${rank}</span>`)
    expect(html).not.toContain('>Unranked</span>')
  })

  it('loops the carousel around the signed-in account and offers both arrows', () => {
    const carouselState = {...state, activeAccountId: 'account-1'}
    const html = renderToStaticMarkup(<LayerProvider><PlayerPrivacyProvider state={carouselState}>
      <OverviewScreen state={carouselState} view="carousel" onView={noop} onSelect={noop} onAdd={noop} onUse={noop} onEdit={noop} />
    </PlayerPrivacyProvider></LayerProvider>)
    expect(html).toContain('pd-account-carousel__track')
    // Repeats on either side make the loop; only one copy is exposed to assistive technology.
    expect(html.match(/role="listitem"/g)).toHaveLength(state.accounts.length)
    expect(html.match(/pd-account-carousel__slide/g)!.length).toBeGreaterThan(state.accounts.length * 2)
    const current = html.match(/<div[^>]*aria-current="true"[^>]*>/)?.[0] ?? ''
    expect(current).toContain('aria-label="Account1#TEST"')
    expect(current).toContain('data-active="true"')
    expect(html).toContain('Signed in')
    expect(html).toContain('aria-label="Previous account"')
    expect(html).toContain('aria-label="Next account"')
    expect(html).toContain('Carousel view')
  })

  it('keeps all watched players available without a game picker', () => {
    const html = renderToStaticMarkup(<LayerProvider><PlayerPrivacyProvider state={state}>
      <WatchlistScreen state={state} action={async () => undefined} onSelectPlayer={noop} />
    </PlayerPrivacyProvider></LayerProvider>)
    state.followed.forEach(player => expect(html).toContain(player.riotId))
    expect(html).toContain('Filter watched players')
    expect(html).not.toContain('Filter by game')
    expect(html).not.toContain('role="combobox"')
  })
})
