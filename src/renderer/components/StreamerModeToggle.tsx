import {Eye, EyeOff} from 'lucide-react'
import {invoke} from '../bridge'
import {t, useLocale} from '../i18n'
import type {AppState} from '../types'
import {HStack, Icon, Switch, Tooltip} from '../ui'

/** Streamer Mode at hand where it matters most: hides player names while in a game. */
export function StreamerModeToggle({state, onStateChange}: {state: AppState; onStateChange: (state: AppState) => void}) {
  useLocale()
  const enabled = Boolean(state.settings.streamerMode)
  const description = t(enabled ? 'Streamer Mode enabled' : 'Streamer Mode')
  return <Tooltip content={description}>
    <HStack className="pd-streamer-toggle" gap={2} align="center" data-enabled={enabled || undefined}>
      <Icon icon={enabled ? EyeOff : Eye} color={enabled ? 'accent' : 'secondary'} />
      <Switch label={t('Streamer Mode')} isLabelHidden size="sm" value={enabled}
        changeAction={async value => onStateChange(await invoke<AppState>('settings', {streamerMode: value}))} />
    </HStack>
  </Tooltip>
}
