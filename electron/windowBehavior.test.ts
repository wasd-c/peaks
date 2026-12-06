import {mkdtempSync, readFileSync, rmdirSync, unlinkSync, writeFileSync} from 'node:fs'
import {tmpdir} from 'node:os'
import path from 'node:path'
import {describe, expect, it} from 'vitest'
import {readWindowBehavior, windowBehaviorUpdate, writeWindowBehavior} from './windowBehavior'

describe('window preferences', () => {
  it('defaults to the tray and upgrades saved close behavior', () => {
    const directory = mkdtempSync(path.join(tmpdir(), 'peaks-window-behavior-'))
    const filename = path.join(directory, 'window-behavior.json')
    try {
      expect(readWindowBehavior(filename)).toEqual({startMinimized: true, minimizeOnClose: true})
      writeFileSync(filename, JSON.stringify({minimizeOnClose: false}))
      const saved = readWindowBehavior(filename)
      expect(saved).toEqual({startMinimized: true, minimizeOnClose: false})
      const updated = {...saved, startMinimized: false}
      expect(writeWindowBehavior(filename, updated)).toEqual(updated)
      expect(readWindowBehavior(filename)).toEqual(updated)
      expect(JSON.parse(readFileSync(filename, 'utf8'))).toEqual(updated)
      writeFileSync(filename, '{broken')
      expect(readWindowBehavior(filename)).toEqual({startMinimized: true, minimizeOnClose: true})
    } finally {
      unlinkSync(filename)
      rmdirSync(directory)
    }
  })

  it('validates single changes before the app updates the file or the login item', () => {
    expect(windowBehaviorUpdate({})).toBeNull()
    expect(windowBehaviorUpdate({startAtLogin: true})).toEqual({key: 'startAtLogin', value: true})
    expect(windowBehaviorUpdate({startMinimized: false})).toEqual({key: 'startMinimized', value: false})
    expect(windowBehaviorUpdate({minimizeOnClose: false})).toEqual({key: 'minimizeOnClose', value: false})
    expect(() => windowBehaviorUpdate({minimizeOnClose: 'false'})).toThrow(TypeError)
    expect(() => windowBehaviorUpdate({startAtLogin: true, startMinimized: false})).toThrow(TypeError)
    expect(() => windowBehaviorUpdate({path: 'other.exe'})).toThrow(TypeError)
  })
})
