import {beforeEach, describe, expect, it, vi} from 'vitest'
import {emptyActivity} from './activityAnalytics'
import {invoke} from './bridge'
import type {Match} from './types'
import {archivedIds, readArchivedMatches} from './useProfileActivity'

vi.mock('./bridge', () => ({invoke: vi.fn()}))
const matches: Match[] = Array.from({length: 65}, (_, index) => ({
  id: String(index), game: 'VALORANT', result: 'Win', mode: 'competitive',
}))

describe('saved account history', () => {
  beforeEach(() => vi.mocked(invoke).mockReset())

  it('loads all older reports in bounded batches, excluding recent and unrelated games', async () => {
    const activity = emptyActivity([...matches, {id: 'tft', game: 'Teamfight Tactics', result: 'Top 4'}])
    const recent = matches.slice(0, 20)
    expect(archivedIds(activity, recent, 'riot')).toEqual([])
    expect(archivedIds(activity, recent, 'all')).toHaveLength(46)
    const ids = archivedIds(activity, recent, 'VALORANT')
    vi.mocked(invoke).mockResolvedValueOnce(matches.slice(20, 60)).mockResolvedValueOnce(matches.slice(60))
    const reports = await readArchivedMatches('owner', ids, 40, () => false)
    expect([...recent, ...reports]).toEqual(matches)
    expect(invoke).toHaveBeenCalledTimes(2)
    expect(invoke).toHaveBeenLastCalledWith('account_match', {accountId: 'owner', matchIds: ['60', '61', '62', '63', '64']})
  })

  it('stops issuing requests when leaving the account', async () => {
    vi.mocked(invoke).mockResolvedValueOnce(matches[0])
    await readArchivedMatches('owner', ['0', '1'], undefined, () => vi.mocked(invoke).mock.calls.length > 0)
    expect(invoke).toHaveBeenCalledTimes(1)
    expect(invoke).toHaveBeenCalledWith('account_match', {accountId: 'owner', matchId: '0'})
  })
})
