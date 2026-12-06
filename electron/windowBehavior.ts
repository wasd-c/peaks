import {readFileSync, renameSync, writeFileSync} from 'node:fs'
import type {WindowBehavior} from './windowBehaviorTypes'

export const defaultWindowBehavior: WindowBehavior = {
  startMinimized: true,
  minimizeOnClose: true,
}

export function readWindowBehavior(filename: string): WindowBehavior {
  try {
    const saved = JSON.parse(readFileSync(filename, 'utf8')) as Partial<Record<keyof WindowBehavior, unknown>> | null
    return {
      startMinimized: typeof saved?.startMinimized === 'boolean' ? saved.startMinimized : defaultWindowBehavior.startMinimized,
      minimizeOnClose: typeof saved?.minimizeOnClose === 'boolean' ? saved.minimizeOnClose : defaultWindowBehavior.minimizeOnClose,
    }
  } catch { /* A missing or malformed preference uses the default. */ }
  return {...defaultWindowBehavior}
}

export function windowBehaviorUpdate(payload: unknown) {
  if (payload === undefined) return null
  if (!payload || typeof payload !== 'object' || Array.isArray(payload)) {
    throw new TypeError('Choose a valid window behavior')
  }
  const entries = Object.entries(payload)
  if (entries.length === 0) return null
  const [key, value] = entries[0]
  if (entries.length !== 1 || typeof value !== 'boolean'
    || (key !== 'startAtLogin' && key !== 'startMinimized' && key !== 'minimizeOnClose')) {
    throw new TypeError('Choose a valid window behavior')
  }
  return {key, value} as const
}

export function writeWindowBehavior(filename: string, behavior: WindowBehavior) {
  const temporary = `${filename}.tmp`
  writeFileSync(temporary, JSON.stringify(behavior), {encoding: 'utf8', mode: 0o600})
  renameSync(temporary, filename)
  return behavior
}
