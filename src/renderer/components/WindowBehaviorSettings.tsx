import {useEffect, useState} from 'react'
import {MonitorDown, Power} from 'lucide-react'
import type {WindowBehaviorPreference, WindowBehaviorState} from '../../../electron/windowBehaviorTypes'
import {invoke} from '../bridge'
import {t, useLocale} from '../i18n'
import {Icon, List, ListItem, Switch, Text} from '../ui'

export function WindowBehaviorSettings() {
  useLocale()
  const [settings, setSettings] = useState<WindowBehaviorState | null>(null)
  const [saving, setSaving] = useState<WindowBehaviorPreference | null>(null)
  const [error, setError] = useState<'load' | 'save' | null>(null)

  useEffect(() => {
    let active = true
    void invoke<WindowBehaviorState>('window_behavior').then(value => {
      if (active) setSettings(value)
    }, () => {
      if (active) setError('load')
    })
    return () => { active = false }
  }, [])

  const update = async (preference: WindowBehaviorPreference, value: boolean) => {
    setSaving(preference)
    setError(null)
    try {
      setSettings(await invoke<WindowBehaviorState>('window_behavior', {[preference]: value}))
    } catch {
      setError('save')
    } finally {
      setSaving(null)
    }
  }
  const control = (preference: WindowBehaviorPreference, label: string) => <Switch label={label}
    isLabelHidden size="sm" value={settings?.[preference] ?? (preference !== 'startAtLogin')}
    isDisabled={!settings || saving !== null} isLoading={saving === preference || (!settings && !error)}
    changeAction={value => update(preference, value)} />

  const startupLabel = t('Start with the computer')
  const minimizedLabel = t('Start minimized')
  const closeLabel = t('Minimize on close')

  return <List className="pd-settings-group" hasDividers>
    {settings?.startupAvailable && <ListItem startContent={<Icon icon={Power} />}
      label={startupLabel} endContent={control('startAtLogin', startupLabel)} />}
    {settings?.startAtLogin && <ListItem className="pd-settings-subsetting"
      label={minimizedLabel} description={t('Open in the system tray at sign-in.')}
      endContent={control('startMinimized', minimizedLabel)} />}
    <ListItem startContent={<Icon icon={MonitorDown} />}
      label={closeLabel} description={t('Keep running in the system tray when the window closes.')}
      endContent={control('minimizeOnClose', closeLabel)} />
    {error && <li className="pd-settings-inline-form">
      <Text role="alert" color="error">{error === 'load'
        ? t('Could not load this preference. Reopen Settings to retry.')
        : t('Could not save window preference. Try again.')}</Text>
    </li>}
  </List>
}
