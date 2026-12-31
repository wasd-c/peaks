import {describe, expect, it} from 'vitest'
import {accountConnectionError} from './accountConnection'
import en from './i18n/locales/en.json'
import fr from './i18n/locales/fr.json'
import ko from './i18n/locales/ko.json'

const noQr = 'No QR code found. Display the Riot Client sign-in QR and try again.'
const expired = 'Sign in to Riot again from this account’s profile, then retry.'
const forbidden = 'Riot refused sign-in (HTTP 403). If you use a VPN, try disconnecting it or excluding both Peaks and Riot Client from the VPN.'
const rejected = 'Riot could not approve the connection. Refresh the QR code and try again.'
const fallback = 'Connection failed. Please try again.'
const switchBlocked = 'Riot cannot switch accounts right now. Finish the current game or sign out, then retry.'
const notInstalled = 'Install Riot Client, then try Connect again.'
const notReady = 'Riot Client is not ready. Wait a moment and try Connect again.'
const restartBlocked = 'Riot Client could not restart. A game may still be starting. Close Riot Client, then try Connect again.'

describe('account connection notifications', () => {
  it.each([
    'Riot could not verify the pending QR session (HTTP 403). Refresh the QR in Riot Client and try again.',
    'Riot Client sign-in was not approved (HTTP 403).',
    'Riot session authorization failed (HTTP 403)',
    forbidden,
  ])('suggests checking both VPN routes for a sign-in refusal: %s', message => {
    const error = new Error(`Error invoking remote method 'peaks:invoke': Error: ${message} private-detail`)
    expect(accountConnectionError(error)).toBe(forbidden)
  })

  it.each([
    ['Riot Client could not switch accounts. private-detail', switchBlocked],
    ['Riot Client was not found. Install it, then try again.', notInstalled],
    ['Riot Client is taking too long to open.', notReady],
    ['Riot Client could not prepare QR sign-in.', notReady],
    ['Riot Client has not finished signing out.', notReady],
    ['Riot Client has not finished closing. A game may still be starting.', restartBlocked],
    ['Riot Client could not restart after sign-out. Close it and try Connect again.', restartBlocked],
  ])('explains automatic connection failures safely: %s', (message, expected) => {
    expect(accountConnectionError(new Error(message))).toBe(expected)
  })
  it.each([
    'No readable Riot sign-in QR was found',
    'Riot Client window was not found. Open Riot Client, show its QR code',
    'Riot Client was found, but its sign-in window could not be captured.',
    'Peaks could not capture Riot Client',
    'Missing trusted window capture',
    'The image is not a valid Riot sign-in QR',
  ])('explains missing QR capture without leaking native errors: %s', message => {
    expect(accountConnectionError(new Error(`Error invoking remote method 'peaks:invoke': Error: ${message}`))).toBe(noQr)
  })

  it.each([
    'This identity needs a reusable Riot session before QR Connect.',
    'Riot requires sign-in again for this account.',
    'Reauthentication is required',
    'The saved session has expired',
  ])('asks for sign-in when a saved session needs renewal: %s', message => {
    expect(accountConnectionError(new Error(message))).toBe(expired)
  })

  it.each([
    'Riot could not verify the pending QR session',
    'Riot could not verify the pending QR session (HTTP 503).',
    'Riot Client sign-in was not approved (HTTP 4030).',
    'Riot Client sign-in was not approved',
    'The selected Riot session changed while connecting.',
  ])('distinguishes approval failure from missing QR capture: %s', message => {
    expect(accountConnectionError(new Error(message))).toBe(rejected)
  })

  it.each([
    new Error('Private#EUW token=private-token C:\\Users\\Private\\account.json'),
    'private raw error', {message: 'private details'}, null, undefined,
  ])('uses a safe fallback for unrecognized failures', error => {
    expect(accountConnectionError(error)).toBe(fallback)
  })

  it('has a complete translated notification for each outcome', () => {
    for (const message of [noQr, expired, forbidden, rejected, fallback, switchBlocked, notInstalled, notReady, restartBlocked]) {
      for (const catalog of [en, fr, ko]) {
        expect(catalog[message as keyof typeof en]?.trim()).toBeTruthy()
      }
      expect(fr[message as keyof typeof en]).not.toBe(message)
      expect(ko[message as keyof typeof en]).not.toBe(message)
    }
  })
})
