import {describe, expect, it} from 'vitest'
import {riotMfaError} from './mfa'

describe('MFA user-facing failures', () => {
  it('helps recover a wrong-account browser sign-in without exposing the signed-in identity', () => {
    expect(riotMfaError(new Error('The Riot browser session does not match the selected account: Private#EUW')))
      .toBe('The Riot window was signed in to a different account. Continue with the account shown above.')
  })

  it.each([
    'Riot could not complete the account connection. Please try again',
    'Riot rejected authenticator enrollment (HTTP 403). Sign in and check email MFA.',
  ])('does not mistake an HTTP rejection for an expired session: %s', message => {
    expect(riotMfaError(new Error(message)))
      .toBe('Riot could not complete the account connection. Please try again.')
  })

  it('distinguishes a blocked request from an account verification request', () => {
    expect(riotMfaError(new Error('Riot blocked the account connection. Please try again later')))
      .toBe('Riot blocked the account connection. Please try again later.')
  })

  it('explains the email prerequisite without displaying a response body', () => {
    expect(riotMfaError(new Error('Enable email multi-factor authentication in Riot account security, then try again')))
      .toBe('Enable email MFA in your Riot account first, then try again.')
  })

  it('explains existing authenticators will not be replaced', () => {
    expect(riotMfaError(new Error('Riot Mobile authentication is already enabled; Peaks will not rotate it')))
      .toBe('An authenticator is already enabled on this Riot account. Peaks will not replace it.')
  })

  it('does not claim a saved code proves the authenticator is active', () => {
    expect(riotMfaError(new Error('An authenticator secret is already saved for this account; Peaks will not replace it')))
      .toBe('An authenticator is already saved for this account. Copy its code from the account actions menu.')
  })

  it.each([new Error('HTTP 502 body=secret identity=Private#EUW'), 'opaque response', null])(
    'never displays unknown internal error details', error => {
      expect(riotMfaError(error)).toBe('MFA could not be enabled. Please try again.')
    },
  )
})
