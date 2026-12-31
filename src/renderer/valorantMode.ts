import type {Match} from './types'

// Queue IDs stay intact on match records. Resolve their display names before localization.
const names = new Map([
  ['abilitydraftarena', 'Gauntlet: Glitched'],
  ['competitive', 'Competitive'],
  ['custom', 'Custom'],
  ['deathmatch', 'Deathmatch'],
  ['fortcollins', 'Retake'],
  ['ggteam', 'Escalation'],
  ['gungame', 'Escalation'],
  ['hurm', 'Team Deathmatch'],
  ['onefa', 'Replication'],
  ['premier', 'Premier'],
  ['skirmish', 'Skirmish'],
  ['spikerush', 'Spike Rush'],
  ['swiftplay', 'Swiftplay'],
  ['unrated', 'Unrated'],
  ['unknown', 'Unknown mode'],
])
const keysByName = new Map([...names].map(([id, name]) => [name.toLowerCase(), id]))

type ModeSource = Pick<Match, 'mode' | 'freeForAll'>

export function valorantModeKey({mode, freeForAll}: ModeSource): string {
  const key = mode?.trim().toLowerCase().replace(/^console_/, '')
  // The bridge uses "Match" when neither the queue nor a mode was saved.
  if (!key || key === 'match' || key === 'unknown') return freeForAll ? 'deathmatch' : 'unknown'
  // Preview and older records can already contain the display name.
  return keysByName.get(key) ?? key
}

export function valorantModeName(match: ModeSource): string {
  return names.get(valorantModeKey(match)) ?? match.mode?.trim() ?? 'Unknown mode'
}
