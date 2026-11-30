import {BarChart3} from 'lucide-react'
import {t, useLocale, displayText} from '../i18n'
import {useEffect, useRef, useState} from 'react'
import {Icon, ListItem, Switch, Text} from '../ui'
import {invoke} from '../bridge'

interface TelemetryStatus {enabled: boolean; available: boolean}

export function TelemetrySettings() {
  useLocale()
  const [status, setStatus] = useState<TelemetryStatus | null>(null)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  const active = useRef(false)
  const saving = useRef(false)
  useEffect(() => {
    active.current = true
    let cancelled = false
    const load = async () => {
      try {
        const value = await invoke<TelemetryStatus>('telemetry_settings')
        if (!cancelled) setStatus(value)
      } catch {
        if (!cancelled) setError('Could not load this preference. Reopen Settings to retry.')
      }
    }
    void load()
    return () => {cancelled = true; active.current = false}
  }, [])
  const update = async (enabled: boolean) => {
    if (saving.current) return
    saving.current = true
    setBusy(true)
    setError('')
    try {
      const value = await invoke<TelemetryStatus>('telemetry_settings', {enabled})
      if (active.current) setStatus(value)
    } catch {
      if (active.current) setError('Could not save this preference. Please try again.')
    } finally {
      saving.current = false
      if (active.current) setBusy(false)
    }
  }
  return <ListItem
    className={error ? 'pd-settings-row--error' : undefined}
    startContent={<Icon icon={BarChart3} />}
    label={t("Share app diagnostics")}
    description={error ? <Text type="inherit" color="error" role="alert">{displayText(error)}</Text>
      : t('Shares performance and error counts. Account and match data stay private.')}
    endContent={<Switch label={t('Share app diagnostics')} isLabelHidden size="sm" value={status?.enabled ?? false}
      isDisabled={!status || busy || !status.available} isLoading={busy || (!status && !error)} changeAction={update} />}
  />
}
