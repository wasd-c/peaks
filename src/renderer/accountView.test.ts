import {describe, expect, it} from 'vitest'
import {ACCOUNT_VIEW_STORAGE_KEY, persistAccountView, readAccountView} from './accountView'
import {loopCopies} from './components/AccountCarousel'

const memoryStorage = () => {
  const values = new Map<string, string>()
  return {getItem: (key: string) => values.get(key) ?? null, setItem: (key: string, value: string) => { values.set(key, value) }}
}

describe('account view memory', () => {
  it('opens in the grid until a view is picked', () => {
    expect(readAccountView(memoryStorage())).toBe('grid')
    expect(readAccountView(null)).toBe('grid')
  })

  it('reopens the last picked view', () => {
    const storage = memoryStorage()
    persistAccountView('carousel', storage)
    expect(readAccountView(storage)).toBe('carousel')
    persistAccountView('grid', storage)
    expect(readAccountView(storage)).toBe('grid')
  })

  it('opens the grid while the saved table view is unavailable', () => {
    const storage = memoryStorage()
    storage.setItem(ACCOUNT_VIEW_STORAGE_KEY, 'list')
    expect(readAccountView(storage)).toBe('grid')
  })

  it('ignores unknown or unreadable values', () => {
    const storage = memoryStorage()
    storage.setItem(ACCOUNT_VIEW_STORAGE_KEY, 'mosaic')
    expect(readAccountView(storage)).toBe('grid')
    expect(readAccountView({getItem: () => { throw new Error('denied') }, setItem: () => undefined})).toBe('grid')
  })
})

describe('carousel loop', () => {
  it('keeps an odd number of copies with enough accounts on both sides', () => {
    expect(loopCopies(0)).toBe(1)
    expect(loopCopies(1)).toBe(1)
    for (const count of [2, 3, 4, 5, 6, 12]) {
      const copies = loopCopies(count)
      expect(copies % 2).toBe(1)
      expect(Math.floor(copies / 2) * count).toBeGreaterThanOrEqual(6)
    }
  })
})
