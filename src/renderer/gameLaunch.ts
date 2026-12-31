import {t} from './i18n'
import type {Game, GameLaunchUpdate} from './types'

export const launchableGames: readonly Game[] = ['VALORANT', 'League of Legends', 'Teamfight Tactics']

export const RIOT_SIGN_IN_REQUIRED = 'Unlock Peaks to sign back in to Riot.'

const updateMessages = {
  waiting: '{{game}} has an update. Peaks will launch it when Riot Client is ready.',
  launched: '{{game}} is up to date. Launch request sent to Riot Client.',
  failed: '{{game}} could not launch after the update. Check Riot Client.',
  reconnect: RIOT_SIGN_IN_REQUIRED,
} as const

export function gameLaunchUpdateMessage({game, phase}: GameLaunchUpdate) {
  return t(updateMessages[phase], {game})
}
