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
      <OverviewScreen state={state} view="grid" onView={noop} onSelect={noop} onAdd={noop} onUse={noop} onEdit={noop} onSignOut={noop} />
    </PlayerPrivacyProvider></LayerProvider>)
    state.accounts.forEach(account => expect(html).toContain(account.riotId))
    expect(html).toContain('Find an account')
    expect(html).toContain('Grid view')
    expect(html).toContain('Carousel view')
    expect(html).not.toContain('Table view')
    expect(html).not.toContain('All games')
    expect(html).not.toContain('role="tab"')
  })

  it('centers the account favorite and shows Roman divisions in the grid', () => {
    const gridState: AppState = {...state, activeAccountId: 'account-1',
      settings: {...state.settings, favoriteGame: 'League of Legends', gameLaunchMode: 'off'}, accounts: [
      {...state.accounts[0], connected: true, ranks: [{game: 'VALORANT' as const, tier: ' unranked '}]},
      {...state.accounts[1], favoriteGame: 'Teamfight Tactics', ranks: [
        {game: 'Teamfight Tactics', tier: 'Emerald', division: 'II'},
        {game: 'League of Legends', tier: 'Diamond', division: 'IV'},
        {game: 'VALORANT', tier: 'Ascendant', division: '2'},
      ]},
    ]}
    const html = renderToStaticMarkup(<LayerProvider><PlayerPrivacyProvider state={gridState}>
      <OverviewScreen state={gridState} view="grid" onView={noop} onSelect={noop} onAdd={noop} onUse={noop} onEdit={noop} onSignOut={noop} />
    </PlayerPrivacyProvider></LayerProvider>)
    expect(html.match(/aria-current="true"/g)).toHaveLength(1)
    expect(html).toMatch(/aria-label="Account1#TEST" aria-current="true"/)
    expect(html).not.toContain('>Signed in<')
    expect(html.match(/class="account-rank-emblem"/g)).toHaveLength(3)
    expect(html.match(/pd-account-tile__rank"/g)).toHaveLength(3)
    expect(html).toContain('aria-label="Teamfight Tactics" style="grid-column:2"')
    for (const [rank, division] of [['Ascendant 2', 'II'], ['Diamond IV', 'IV'], ['Emerald II', 'II']]) {
      expect(html).toMatch(new RegExp(`aria-label="${rank}"[^>]*><img[^>]*><small aria-hidden="true">${division}</small>`))
      expect(html).not.toContain(`>${rank}<`)
    }
    expect(html).not.toContain('>Unranked</span>')
  })

  it('keeps the inherited favorite in the middle slot with only two ranks', () => {
    const gridState: AppState = {...state, settings: {...state.settings, favoriteGame: 'Teamfight Tactics'}, accounts: [
      {...state.accounts[0], ranks: [{game: 'VALORANT', tier: 'Radiant'}, {game: 'Teamfight Tactics', tier: 'Challenger'}]},
    ]}
    const html = renderToStaticMarkup(<LayerProvider><PlayerPrivacyProvider state={gridState}>
      <OverviewScreen state={gridState} view="grid" onView={noop} onSelect={noop} onAdd={noop} onUse={noop} onEdit={noop} onSignOut={noop} />
    </PlayerPrivacyProvider></LayerProvider>)
    expect(html).toContain('aria-label="VALORANT" style="grid-column:1"')
    expect(html).toContain('aria-label="Teamfight Tactics" style="grid-column:2"')
    expect(html).toContain('role="img" aria-label="Radiant"')
    expect(html).toContain('role="img" aria-label="Challenger"')
    expect(html).not.toContain('<small')
  })

  it('loops the carousel around the signed-in account and offers both arrows', () => {
    const carouselState = {...state, activeAccountId: 'account-1'}
    const html = renderToStaticMarkup(<LayerProvider><PlayerPrivacyProvider state={carouselState}>
      <OverviewScreen state={carouselState} view="carousel" onView={noop} onSelect={noop} onAdd={noop} onUse={noop} onEdit={noop} onSignOut={noop} />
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

  it.each([['carousel', 'card'], ['grid', 'icon']] as const)('uses the equipped card’s %s artwork', (view, asset) => {
    const accountState: AppState = {...state, accounts: [{
      ...state.accounts[0],
      accountIcon: {game: 'VALORANT', characterId: '@equipped'},
      equippedIcons: {valorant: 'f0dd8074-4675-88bb-4824-f9b8e9091b30'},
    }]}
    const html = renderToStaticMarkup(<LayerProvider><PlayerPrivacyProvider state={accountState}>
      <OverviewScreen state={accountState} view={view} onView={noop} onSelect={noop} onAdd={noop} onUse={noop} onEdit={noop} onSignOut={noop} />
    </PlayerPrivacyProvider></LayerProvider>)
    expect(html).toContain(`/f0dd8074-4675-88bb-4824-f9b8e9091b30-${asset}.webp`)
    if (view === 'carousel') expect(html).toContain('data-art="banner"')
  })

  it.each(['grid', 'carousel'] as const)('shows launch targets and local-only markers in %s', view => {
    const launchState: AppState = {...state, settings: {...state.settings, gameLaunchMode: 'favorite', favoriteGame: 'VALORANT'},
      accounts: [{...state.accounts[0], favoriteGame: 'Teamfight Tactics', localOnly: true}, state.accounts[1],
        {...state.accounts[2], favoriteGame: 'ask'}]}
    const html = renderToStaticMarkup(<LayerProvider><PlayerPrivacyProvider state={launchState}>
      <OverviewScreen state={launchState} view={view} onView={noop} onSelect={noop} onAdd={noop} onUse={noop} onEdit={noop} onSignOut={noop} />
    </PlayerPrivacyProvider></LayerProvider>)
    expect(html).toContain('aria-label="Start Teamfight Tactics with Account0#TEST"')
    expect(html).toContain('aria-label="Start VALORANT with Account1#TEST"')
    expect(html).toContain('aria-label="Use Account2#TEST"')
    expect(html).toContain('pd-account-local-marker')
  })

  it.each(['grid', 'carousel'] as const)('shows Connect for an inactive local account in %s', view => {
    const localState: AppState = {
      ...state, activeAccountId: 'account-0',
      settings: {...state.settings, gameLaunchMode: 'favorite', favoriteGame: 'VALORANT'},
      accounts: state.accounts.slice(0, 2).map(account => ({...account, canConnectQr: false, localOnly: true})),
    }
    const html = renderToStaticMarkup(<LayerProvider><PlayerPrivacyProvider state={localState}>
      <OverviewScreen state={localState} view={view} onView={noop} onSelect={noop} onAdd={noop} onUse={noop} onEdit={noop} onSignOut={noop} />
    </PlayerPrivacyProvider></LayerProvider>)
    expect(html).toContain('aria-label="Start VALORANT with Account0#TEST"')
    expect(html).toContain('aria-label="Sign out of Riot"')
    expect(html).toContain('aria-label="Connect Account1#TEST"')
    expect(html).not.toContain('aria-label="Start VALORANT with Account1#TEST"')
  })

  it.each(['grid', 'carousel'] as const)('shows dedicated actions for the signed-in account in %s with launch on sign-in off', view => {
    const activeState: AppState = {...state, activeAccountId: 'account-0', settings: {...state.settings, gameLaunchMode: 'off'}}
    const html = renderToStaticMarkup(<LayerProvider><PlayerPrivacyProvider state={activeState}>
      <OverviewScreen state={activeState} view={view} onView={noop} onSelect={noop} onAdd={noop} onUse={noop} onEdit={noop} onSignOut={noop} />
    </PlayerPrivacyProvider></LayerProvider>)
    expect(html).toMatch(/aria-haspopup="dialog"[^>]*aria-label="Start a game with Account0#TEST"/)
    expect(html).toContain('aria-label="Sign out of Riot"')
    expect(html).toContain('aria-label="Edit Account0#TEST"')
    expect(html).toContain('aria-label="Use Account1#TEST"')
    expect(html).not.toContain('aria-label="Use Account0#TEST"')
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
