import {renderToStaticMarkup} from 'react-dom/server'
import {describe, expect, it} from 'vitest'
import {emptyActivity} from '../activityAnalytics'
import type {ProfileActivity} from '../types'
import {RankHistoryChart} from './RankHistoryChart'

const render = (activity: ProfileActivity) => renderToStaticMarkup(<RankHistoryChart game="VALORANT" activity={activity} />)

describe('VALORANT rank progression', () => {
  it('totals the latest 30 recorded rewards and provides one keyboard stop for the series', () => {
    const activity = emptyActivity(Array.from({length: 31}, (_, index) => ({
      id: String(index), game: 'VALORANT' as const, result: 'Win', mode: 'Competitive', map: 'Bind',
      playedAtTimestamp: 1_700_000_000_000 + index * 3_600_000, delta: index ? '+2 RR' : '+12 RR',
    })).reverse())
    const html = render(activity)
    expect(html).toContain('+60 RR')
    expect(html).not.toContain('+12 RR')
    expect(html.match(/type="range"/g)).toHaveLength(1)
    expect(html).toMatch(/aria-valuetext="[^"]*Bind · \+2 RR"/)
  })

  it('keeps observations distinct from rewards and includes promotions in their net change', () => {
    const activity = emptyActivity()
    activity.ranks.push({game: 'VALORANT', tier: 'Gold', division: '2', rating: 90, observedAt: 1_700_000_000_000})
    const first = render(activity)
    expect(first).toContain('Rank snapshots')
    expect(first).toContain('Gold 2 · 90 RR')
    expect(first).not.toContain('Net rating change')
    expect(first).not.toContain('type="range"')
    activity.ranks.push({game: 'VALORANT', tier: 'Gold', division: '3', rating: 6, observedAt: 1_700_003_600_000})
    const second = render(activity)
    expect(second).toContain('+16 RR')
    expect(second).toContain('Observed increases')
    expect(second).not.toContain('-84 RR')
  })

  it('does not present a zero total for missing history', () => {
    const html = render(emptyActivity())
    expect(html).toContain('No RR changes yet.')
    expect(html).not.toContain('0 RR')
  })
})
