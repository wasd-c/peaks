import {LayerProvider} from '../ui'
import {renderToStaticMarkup} from 'react-dom/server'
import {describe, expect, it} from 'vitest'
import {AccountIconPicker, EditAccountDialog} from './EditAccountDialog'
import {AccountSelectionTile} from './AccountSelectionTile'
import {PlayerPrivacyProvider} from './PlayerPrivacy'
import type {AccountFavoriteGame, AppState} from '../types'

const state: AppState = {
  locked: false, hasPasscode: true, pinMode: 'unlock', pinError: '',
  accounts: [{id: 'private-account', riotId: 'PrivateOwner#SECRET', nickname: 'PrivateNickname', region: 'EUW', ranks: [],
    accountIcon: {game: 'League of Legends', characterId: 'Ahri'},
  }],
  followed: [], searchHistory: [], currentMatch: {}, gameDetected: false,
  settings: {autoLockMinutes: 0, lockOnBlur: false, streamerMode: true, reduceMotion: true,
    riotApiConfigured: false, clipboardClearSeconds: 15},
  riotClient: {detected: false, label: 'Offline'},
}

describe('account icon editor privacy', () => {
  const render = (privateMode: boolean, favoriteGame?: AccountFavoriteGame) => renderToStaticMarkup(<LayerProvider>
    <PlayerPrivacyProvider state={{...state, settings: {...state.settings, streamerMode: privateMode}}}>
      <EditAccountDialog account={{...state.accounts[0], favoriteGame}} onClose={() => undefined}
        onSave={async () => undefined} onDelete={async () => undefined} />
    </PlayerPrivacyProvider>
  </LayerProvider>)

  it('redacts visible and accessible account identity while preserving character selection', () => {
    const privateHtml = render(true)
    expect(privateHtml).not.toContain('PrivateOwner')
    expect(privateHtml).not.toContain('SECRET')
    expect(privateHtml).toContain('Player 1')
    expect(privateHtml).not.toContain('PrivateNickname')
    expect(privateHtml).not.toContain('Nickname')
    const normalHtml = render(false)
    expect(normalHtml).toContain('PrivateOwner#SECRET')
    expect(normalHtml).toContain('value="PrivateNickname"')
    expect(normalHtml).toContain('Choose an icon')
    expect(normalHtml).not.toContain('Automatic icon')
    expect(normalHtml).not.toContain('Search characters')
    expect(normalHtml).not.toContain('pd-account-picker__character')
  })

  it.each([undefined, 'VALORANT', 'League of Legends', 'Teamfight Tactics', 'ask'] as const)(
    'renders five icon buttons and marks the saved favorite when it is %s', favoriteGame => {
      const html = render(false, favoriteGame)
      const choices = ['Use global favorite', 'VALORANT', 'League of Legends', 'Teamfight Tactics', 'Ask every time']
      const selected = favoriteGame === 'ask' ? 'Ask every time' : favoriteGame ?? choices[0]
      expect(html).not.toContain('role="combobox"')
      expect(html.match(/<img class="pd-account-editor__favorite-logo"/g)).toHaveLength(3)
      for (const label of choices) {
        expect(html).toMatch(new RegExp(`<button(?=[^>]*aria-label="${label}")(?=[^>]*aria-pressed="${label === selected}")[^>]*>`))
      }
    },
  )

  it('keeps the character grid behind its own picker, with both game choices and a reset option', () => {
    const html = renderToStaticMarkup(<LayerProvider>
      <AccountIconPicker selection={state.accounts[0].accountIcon ?? null} initialGame="League of Legends"
        onSelect={() => undefined} onClose={() => undefined} />
    </LayerProvider>)
    expect(html).toContain('data-columns="4"')
    expect(html).toContain('Search characters')
    expect(html).toContain('League of Legends')
    expect(html).toContain('VALORANT')
    expect(html).toContain('Use latest character')
    expect(html).toContain('Ahri')
    expect(html).not.toContain('PrivateOwner')
    expect(html).not.toContain('PrivateNickname')
  })

  it.each([
    ['League of Legends', '/profile-icons/685.jpg'],
    ['VALORANT', '/f0dd8074-4675-88bb-4824-f9b8e9091b30-icon.webp'],
  ] as const)('shows the equipped %s icon before the character choices', (game, assetPath) => {
    const html = renderToStaticMarkup(<LayerProvider>
      <AccountIconPicker selection={{game, characterId: '@equipped'}} initialGame={game}
        equippedIcons={{league: 685, valorant: 'f0dd8074-4675-88bb-4824-f9b8e9091b30'}}
        onSelect={() => undefined} onClose={() => undefined} />
    </LayerProvider>)
    const options = html.match(/<button[^>]+pd-account-picker__character[^>]*>.*?<\/button>/g) ?? []
    expect(options.length).toBeGreaterThan(1)
    expect(options[0]).toContain('aria-label="Equipped icon"')
    expect(options[0]).toContain('aria-pressed="true"')
    expect(options[0]).toContain(assetPath)
    expect(html).toMatch(/ant-input-prefix[^>]*><svg[^>]*lucide-search/)
    expect(html).not.toContain('>search</')
  })

  const tile = (privateMode: boolean, phase?: 'pending' | 'approved' | 'leaving') => renderToStaticMarkup(
    <LayerProvider><PlayerPrivacyProvider state={{...state, settings: {...state.settings, streamerMode: privateMode}}}>
      <AccountSelectionTile account={state.accounts[0]} isBusy={Boolean(phase)} phase={phase}
        onUse={() => undefined} onEdit={() => undefined} onSignOut={() => undefined} onSelect={() => undefined} />
    </PlayerPrivacyProvider></LayerProvider>,
  )

  it('shows the nickname on the tile while retaining the Riot ID, and hides both under Streamer Mode', () => {
    const normalHtml = tile(false)
    expect(normalHtml).toContain('>PrivateNickname</')
    expect(normalHtml).toContain('>PrivateOwner#SECRET</')
    const privateHtml = tile(true)
    expect(privateHtml).toContain('Player 1')
    expect(privateHtml).not.toContain('PrivateNickname')
    expect(privateHtml).not.toContain('PrivateOwner')
    expect(privateHtml).not.toContain('SECRET')
  })

  it.each(['approved', 'leaving'] as const)('shows only a check after approval in %s, with an accessible status', phase => {
    const html = tile(false, phase)
    expect(html).toContain('pd-account-tile__check')
    expect(html).toContain('aria-label="Approved by Riot"')
    expect(html).not.toMatch(/>Approved by Riot</)
    expect(html).not.toContain('Connecting…')
  })

  it('keeps a visible pending message while waiting for Riot', () => {
    const html = tile(false, 'pending')
    expect(html).toContain('Connecting…')
    expect(html).not.toContain('pd-account-tile__check')
  })
})
