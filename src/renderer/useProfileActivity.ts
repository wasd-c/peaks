import {useEffect, useMemo, useState} from 'react'
import {emptyActivity} from './activityAnalytics'
import {invoke} from './bridge'
import type {Account, Game, Match, ProfileActivity} from './types'

export function useProfileActivity(account: Account | undefined, owned: boolean, revision: number, provided?: ProfileActivity) {
  const [stored, setStored] = useState<{id: string; activity: ProfileActivity} | null>(null)
  const [failedId, setFailedId] = useState<string>()
  const id = account?.id
  // Polling replaces account objects, so depend on evidence changes rather than object identity.
  const evidence = JSON.stringify([account?.matches?.map(match => [
    match.id, match.game, match.playedAtTimestamp, match.durationSeconds,
    match.result, match.mode, match.map, match.delta,
  ]), account?.ranks])
  useEffect(() => {
    if (!id || !owned) return
    let cancelled = false
    void invoke<ProfileActivity>('account_activity', {accountId: id}).then(activity => {
      if (!Array.isArray(activity.matches) || !Array.isArray(activity.connectionDays) || !Array.isArray(activity.ranks) || !Array.isArray(activity.identities)) throw new Error('Invalid activity response')
      if (!cancelled) { setStored({id, activity}); setFailedId(undefined) }
    }).catch(() => { if (!cancelled) setFailedId(id) })
    return () => { cancelled = true }
  }, [id, owned, evidence, revision])
  const fallback = useMemo(() => emptyActivity(account?.matches), [account?.matches])
  const failed = owned && Boolean(id) && failedId === id
  const saved = stored?.id === id ? stored?.activity : undefined
  return {
    activity: owned ? saved ?? fallback : provided ?? fallback,
    loading: owned && Boolean(id) && !saved && !failed,
    failed,
  }
}

type HistoryScope = Game | 'all' | 'riot'
const matchKey = (match: Match) => `${match.game}:${match.id}`

export function archivedIds(activity: ProfileActivity, recent: Match[], scope: HistoryScope) {
  const loaded = new Set(recent.map(matchKey))
  return activity.matches.flatMap(match =>
    match.id && (scope === 'all' || match.game === scope) && !loaded.has(matchKey(match)) ? [match.id] : [])
}

export async function readArchivedMatches(accountId: string, ids: string[], batchSize: number | undefined, cancelled: () => boolean) {
  const reports: Match[] = []
  for (let start = 0; start < ids.length && !cancelled(); start += batchSize || 1) {
    if (batchSize) {
      const matchIds = ids.slice(start, start + batchSize)
      const page = await invoke<Match[]>('account_match', {accountId, matchIds})
      if (page.length !== matchIds.length) throw new Error('Incomplete saved history')
      reports.push(...page)
    } else {
      // An already running desktop backend can still serve individual reports.
      const report = await invoke<Match | null>('account_match', {accountId, matchId: ids[start]})
      if (!report) throw new Error('Missing saved report')
      reports.push(report)
    }
  }
  return reports
}

/** Keep full reports out of the global polling state and the Riot overview. */
export function useAccountHistory(account: Account | undefined, scope: HistoryScope, revision: number, owned = account?.owned !== false, provided?: ProfileActivity) {
  const {activity, failed, loading} = useProfileActivity(account, owned, revision, provided)
  const id = account?.id
  const batchSize = activity.matchBatchSize
  // A poll can replace all recent objects without changing the set of missing reports.
  const missing = owned && id && scope !== 'riot' ? JSON.stringify(archivedIds(activity, account.matches ?? [], scope)) : '[]'
  const request = useMemo(() => ({id, ids: JSON.parse(missing) as string[], batchSize}), [id, missing, batchSize])
  const [stored, setStored] = useState<{request: typeof request; reports: Match[]; failed: boolean}>()
  useEffect(() => {
    if (!request.id || !request.ids.length) return
    let cancelled = false
    void readArchivedMatches(request.id, request.ids, request.batchSize, () => cancelled).then(reports => {
      if (!cancelled) setStored({request, reports, failed: false})
    }).catch(() => { if (!cancelled) setStored({request, reports: [], failed: true}) })
    return () => { cancelled = true }
  }, [request, revision])
  const current = stored?.request === request ? stored : undefined
  const matches = useMemo(() => current?.reports.length
    ? [...(account?.matches ?? []), ...current.reports].sort((a, b) => (b.playedAtTimestamp ?? 0) - (a.playedAtTimestamp ?? 0))
    : account?.matches, [account?.matches, current])
  return {activity, matches, failed: failed || Boolean(current?.failed), loading: loading || (request.ids.length > 0 && !current)}
}
