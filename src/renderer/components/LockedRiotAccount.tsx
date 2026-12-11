import {useEffect, useState} from 'react'
import {findAccountIcon} from '../accountIcons'
import {invoke} from '../bridge'
import {t} from '../i18n'
import type {LockedRiotStatus} from '../types'
import {RiotAccountBadge} from './RiotAccountBadge'

export function LockedRiotAccount() {
  const [status, setStatus] = useState<LockedRiotStatus>()

  useEffect(() => {
    let disposed = false
    let checking = false
    const refresh = async () => {
      if (checking || document.visibilityState === 'hidden') return
      checking = true
      try {
        const next = await invoke<LockedRiotStatus>('locked_riot_status')
        if (!disposed) setStatus(next)
      } catch {
        if (!disposed) setStatus(previous => previous && {...previous, sessionState: 'unavailable'})
      } finally {
        checking = false
      }
    }
    void refresh()
    const interval = window.setInterval(refresh, 5_000)
    window.addEventListener('focus', refresh)
    document.addEventListener('visibilitychange', refresh)
    return () => {
      disposed = true
      window.clearInterval(interval)
      window.removeEventListener('focus', refresh)
      document.removeEventListener('visibilitychange', refresh)
    }
  }, [])

  if (!status?.account) return null
  const {account, sessionState} = status
  const isOnline = sessionState === 'active'
  return <div className="pd-sidebar-account pd-lock-riot-account">
    <div className="pd-sidebar-account__main">
      <RiotAccountBadge identity={account.riotId ?? t('Active Riot account')}
        image={findAccountIcon(account.accountIcon, account.equippedIcons)?.image}
        status={t(isOnline ? 'Online' : 'Riot session temporarily unavailable')} isOnline={isOnline} />
    </div>
  </div>
}
