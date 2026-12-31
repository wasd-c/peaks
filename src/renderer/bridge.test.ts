import {describe, expect, it} from 'vitest'
import {invoke} from './bridge'
import type {AppState, TotpSetupProposal, TotpSetupResult} from './types'

Object.defineProperty(globalThis, 'window', {
  configurable: true,
  value: {},
})

describe('web bridge account connection', () => {
  it('saves an account nickname alongside its icon without changing the Riot ID', async () => {
    const before = await invoke<AppState>('pin', {pin: '2580'})
    const account = before.accounts[0]
    const changed = await invoke<AppState>('set_account_icon', {
      accountId: account.id, icon: null, nickname: '  Ranked main  ',
    })
    expect(changed.accounts[0]).toMatchObject({riotId: account.riotId, nickname: 'Ranked main'})
    const iconOnly = await invoke<AppState>('set_account_icon', {accountId: account.id, icon: null})
    expect(iconOnly.accounts[0].nickname).toBe('Ranked main')
    const cleared = await invoke<AppState>('set_account_icon', {accountId: account.id, icon: null, nickname: ''})
    expect(cleared.accounts[0].nickname).toBeUndefined()
  })

  it.each(['Teamfight Tactics', 'ask'])('saves and clears a favorite of %s for just the edited account', async favoriteGame => {
    const before = await invoke<AppState>('pin', {pin: '2580'})
    const [account, ...others] = before.accounts
    const payload = {accountId: account.id, icon: null}
    const changed = await invoke<AppState>('set_account_icon', {...payload, favoriteGame})
    expect(changed.accounts[0].favoriteGame).toBe(favoriteGame)
    expect(changed.accounts.slice(1)).toEqual(others)
    expect(changed.settings.favoriteGame).toBe(before.settings.favoriteGame)

    const cleared = await invoke<AppState>('set_account_icon', {...payload, favoriteGame: null})
    expect(cleared.accounts[0].favoriteGame).toBeUndefined()
  })

  it('changes the code only after verifying the current code and preserves accounts', async () => {
    const before = await invoke<AppState>('pin', {pin: '2580'})
    await expect(invoke('change_pin', {oldPin: '9999', newPin: '2468', confirmPin: '2468'})).rejects.toThrow('current passcode')
    await expect(invoke('change_pin', {oldPin: '2580', newPin: '2468', confirmPin: '1357'})).rejects.toThrow('do not match')
    const changed = await invoke<AppState>('change_pin', {oldPin: '2580', newPin: '2468', confirmPin: '2468'})
    expect(changed.accounts).toEqual(before.accounts)
    await invoke('lock')
    await expect(invoke('pin', {pin: '2580'})).rejects.toThrow('not recognized')
    await invoke('pin', {pin: '2468'})
    await invoke('change_pin', {oldPin: '2468', newPin: '2580', confirmPin: '2580'})
  })

  it('uses the Watchlist command while retaining the legacy toggle alias', async () => {
    const unlocked = await invoke<AppState>('pin', {pin: '2580'})
    const player = unlocked.followed[0]

    const unwatched = await invoke<AppState>('toggle_watchlist', {player})
    expect(unwatched.followed.some(candidate => candidate.id === player.id)).toBe(false)
    expect(unwatched.operationNotice).toBe('Removed from Watchlist')

    const watched = await invoke<AppState>('toggle_follow', {player})
    expect(watched.followed.some(candidate => candidate.id === player.id)).toBe(true)
    expect(watched.operationNotice).toBe('Added to Watchlist')
  })

  it('adds an authenticated account without user-entered identity data', async () => {
    const unlocked = await invoke<AppState>('pin', {pin: '2580'})
    const next = await invoke<AppState>('add_account', {})
    const account = next.accounts[next.accounts.length - 1]

    expect(next.accounts).toHaveLength(unlocked.accounts.length + 1)
    expect(account).toMatchObject({
      connected: true,
      owned: true,
      region: 'EUW',
    })
    expect(account.riotId).toMatch(/#EUW$/)
  })

  it('removes an account from local renderer state', async () => {
    const unlocked = await invoke<AppState>('pin', {pin: '2580'})
    const account = unlocked.accounts[0]

    const next = await invoke<AppState>('remove_account', {accountId: account.id})

    expect(next.accounts.some(candidate => candidate.id === account.id)).toBe(false)
    await expect(invoke<AppState>('remove_account', {accountId: account.id})).rejects.toThrow(
      'That account is no longer available',
    )
  })

  it('keeps the legacy authenticator confirmation command compatible', async () => {
    const unlocked = await invoke<AppState>('pin', {pin: '2580'})
    const account = unlocked.accounts.find(candidate => !candidate.hasTotp)
    expect(account).toBeDefined()

    const proposal = await invoke<TotpSetupProposal>('prepare_totp_setup', {
      accountId: account?.id,
    })
    const unchanged = await invoke<AppState>('state')
    expect(unchanged.accounts.find(candidate => candidate.id === account?.id)?.hasTotp).toBe(false)

    const result = await invoke<TotpSetupResult>('confirm_totp_setup', {
      accountId: proposal.accountId,
      confirmationId: proposal.confirmationId,
    })
    expect(result.seedSaved).toBe(true)
    expect(result.verified).toBe(true)
    expect(result.state.accounts.find(candidate => candidate.id === account?.id)?.hasTotp).toBe(true)
  })

  it('enables MFA for the selected account in one request without a proposal or secret response', async () => {
    await invoke('pin', {pin: '2580'})
    const before = await invoke<AppState>('add_account')
    const account = before.accounts[before.accounts.length - 1]
    const result = await invoke<TotpSetupResult>('enable_riot_mfa', {accountId: account.id})
    expect(result).toMatchObject({seedSaved: true, verified: true, warning: null})
    expect(result.state.accounts.find(candidate => candidate.id === account.id))
      .toMatchObject({hasTotp: true, canSetupMfa: false})
    expect(result.state.accounts.filter(candidate => candidate.id !== account.id))
      .toEqual(before.accounts.filter(candidate => candidate.id !== account.id))
    expect(Object.keys(result).sort()).toEqual(['seedSaved', 'state', 'verified', 'warning'])
    await expect(invoke('enable_riot_mfa', {accountId: account.id})).rejects.toThrow('already saved')
  })

  it('opens the browser add flow while signed out of Riot Client', async () => {
    const current = await invoke<AppState>('pin', {pin: '2580'})
    const signedOut = await invoke<AppState>('sign_out_riot', {accountId: current.accounts[0].id, closeGame: true})
    expect(signedOut.riotClient.sessionState).toBe('signed_out')
    const next = await invoke<AppState>('add_account', {source: 'automatic'})
    expect(next.addAccountSourceRequired).toBeUndefined()
    expect(next.accounts).toHaveLength(signedOut.accounts.length + 1)
    expect(next.accounts.at(-1)).toMatchObject({id: next.openedAccountId, connected: true})
  })

  it('requires the vault to be unlocked before one-click MFA', async () => {
    await invoke('lock')
    await expect(invoke('enable_riot_mfa', {accountId: 'any'})).rejects.toThrow('Unlock Peaks')
    await invoke('pin', {pin: '2580'})
  })
})
