import {t, useLocale, displayText} from '../i18n'
import {useState, useSyncExternalStore, type ReactNode} from 'react'
import {Tabs} from 'antd'
import {Button, FormLayout, HStack, Icon, List, ListItem, Selector, Switch, Text, TextInput, Tooltip, VStack, type IconType} from '../ui'
import {Check, CircleAlert, ClipboardCheck, Database, Download, EyeOff, FileText, Gamepad2, KeyRound, Languages, LockKeyhole, MessageCircle, Monitor, Pencil, Power, RefreshCw, Rocket, Save, Search, ShieldCheck, Sparkles} from 'lucide-react'
import {version} from '../../../package.json'
import type {AppState} from '../types'
import {gameProfileIcon} from '../profileAssets'
import {DiscordPresenceSettings} from '../components/DiscordPresenceSettings'
import {TelemetrySettings} from '../components/TelemetrySettings'
import {WindowBehaviorSettings} from '../components/WindowBehaviorSettings'
import {LanguageSelector} from '../components/LanguageSelector'
import {ReleaseNotesDialog} from '../components/ReleaseNotesDialog'
import {passcodeErrorMessage} from '../passcodeMessages'
import type {UpdateState} from '../updateState'
import {AuthenticatedScreen, type ActionCallback} from './shared'
import './settings.css'

const autoLockOptions = () => [{label: t('On app close'), value: '0'}, ...[1, 5, 15, 30, 60].map(minutes => ({
  label: t('{{count}} minutes', {count: minutes}),
  value: String(minutes),
}))]

const compactSettings = '(width <= 56rem)'
function subscribeToCompactSettings(onChange: () => void) {
  const media = window.matchMedia(compactSettings)
  media.addEventListener('change', onChange)
  return () => media.removeEventListener('change', onChange)
}
const isCompactSettings = () => window.matchMedia(compactSettings).matches
const settingsServerLayout = () => false

export interface SettingsScreenProps {
  state: AppState
  action: ActionCallback
  installedVersion?: string
}

function ApiKeyControl({action}: {action: ActionCallback}) {
  useLocale()
  const [key, setKey] = useState('')
  const [busy, setBusy] = useState(false)
  const save = async () => {
    if (busy || !key.trim()) return
    setBusy(true)
    try {
      await action('api_key', {key: key.trim()}, true)
      setKey('')
    } catch { /* The action reports the error. Keep the entered key available for retry. */ }
    finally { setBusy(false) }
  }
  return <form onSubmit={event => { event.preventDefault(); void save() }}>
    <HStack align="end" className="pd-settings-api-control" gap={2}>
      <TextInput isLabelHidden label={t('Riot developer API key')} type="password" autoComplete="off"
        onChange={setKey} placeholder="RGAPI-••••••••" isDisabled={busy} value={key} />
      <Button type="submit" label={t('Save key')} isIconOnly variant="primary" icon={<Icon icon={Save} />}
        isDisabled={!key.trim() || busy} isLoading={busy} />
    </HStack>
  </form>
}

export function ChangeSecurityCode({action, startEditing = false, onDone}: {action: ActionCallback; startEditing?: boolean; onDone?: () => void}) {
  useLocale()
  const [editing, setEditingState] = useState(startEditing)
  const setEditing = (value: boolean) => { setEditingState(value); if (!value) onDone?.() }
  const [oldPin, setOldPin] = useState('')
  const [newPin, setNewPin] = useState('')
  const [confirmPin, setConfirmPin] = useState('')
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  const clear = () => { setOldPin(''); setNewPin(''); setConfirmPin(''); setError('') }
  const valid = [oldPin, newPin, confirmPin].every(value => /^[0-9]{4}$/.test(value))
  const save = async () => {
    if (busy || !valid) return
    if (newPin !== confirmPin) { setError('The new passcodes do not match.'); return }
    if (oldPin === newPin) { setError('Choose a different passcode.'); return }
    setBusy(true)
    setError('')
    try {
      await action('change_pin', {oldPin, newPin, confirmPin}, true)
      clear()
      setEditing(false)
    } catch (failure) {
      setOldPin('')
      setError(passcodeErrorMessage(failure, 'Could not change the password. Try again.'))
    } finally {
      setBusy(false)
    }
  }
  if (!editing) return <Button icon={<Icon icon={Pencil} />} isIconOnly label={t('Change security code')} onClick={() => setEditing(true)} />
  return (
    <VStack gap={4}>
      <FormLayout>
        <TextInput label={t("Current security code")} type="password" hasAutoFocus
          isDisabled={busy} value={oldPin} onChange={value => { if (/^[0-9]{0,4}$/.test(value)) setOldPin(value) }} />
        <TextInput label={t("New security code")} type="password"
          description={t("Choose four digits.")} isDisabled={busy} value={newPin} onChange={value => { if (/^[0-9]{0,4}$/.test(value)) setNewPin(value) }} />
        <TextInput label={t("Confirm new security code")} type="password"
          isDisabled={busy} value={confirmPin} onChange={value => { if (/^[0-9]{0,4}$/.test(value)) setConfirmPin(value) }} onEnter={() => { void save() }} />
      </FormLayout>
      {error ? <Text role="alert" color="error">{displayText(error)}</Text> : null}
      <HStack gap={2}>
        <Button label={t("Save new code")} variant="primary" isDisabled={!valid} isLoading={busy} clickAction={save} />
        <Button label={t("Cancel")} variant="ghost" isDisabled={busy} clickAction={() => { clear(); setEditing(false) }} />
      </HStack>
    </VStack>
  )
}

function SettingsStatus({label, icon}: {label: string; icon: IconType}) {
  return <Tooltip content={label}>
    <span className="pd-settings-status" role="img" aria-label={label} tabIndex={0}><Icon icon={icon} /></span>
  </Tooltip>
}

const updateMessages: Partial<Record<UpdateState['phase'], string>> = {
  idle: 'Up to date',
  downloading: 'Downloading update…',
  ready: 'Update verified. Restarting…',
  installing: 'Restarting…',
}

function UpdateSettings() {
  useLocale()
  const [result, setResult] = useState<Pick<UpdateState, 'phase' | 'message' | 'version'> | null>(null)
  const [checking, setChecking] = useState(false)
  const check = async () => {
    if (!window.peaks) {
      setResult({phase: 'unsupported', message: 'Updates are available in the installed Windows app.'})
      return
    }
    setChecking(true)
    try { setResult(await window.peaks.invoke<UpdateState>('update_check')) }
    catch { setResult({phase: 'error', message: 'Could not check for updates. Try again.'}) }
    finally { setChecking(false) }
  }
  const phase = checking ? 'checking' : result?.phase
  const positive = phase === 'idle' || phase === 'available' || phase === 'ready'
  const tone = phase === 'error' ? 'error' : positive ? 'success' : phase === 'checking' ? 'progress' : undefined
  const message = checking ? t('Checking for updates…')
    : result?.phase === 'available' && result.version ? t('Version {{version}} is available.', {version: result.version})
    : result ? displayText(updateMessages[result.phase] ?? (result.message === 'Peaks could not restart. Retry the update.'
      ? 'Could not restart. Retry the update.' : result.message)) : ''
  const glyph = phase === 'error' ? CircleAlert : phase === 'available' ? Download : positive ? Check : RefreshCw
  return <ListItem className={tone ? `pd-settings-row--${tone}` : undefined}
    startContent={<Icon icon={glyph} />}
    label={t('Software updates')}
    description={<span className="pd-settings-update-message" role="status">{message}</span>}
    endContent={<Button label={t('Check for updates')} icon={<Icon icon={RefreshCw} />} isIconOnly isLoading={checking} onClick={() => { void check() }} />}
  />
}

export function SettingsScreen({state, action, installedVersion = version}: SettingsScreenProps) {
  useLocale()
  const compact = useSyncExternalStore(subscribeToCompactSettings, isCompactSettings, settingsServerLayout)
  const [notesOpen, setNotesOpen] = useState(false)
  const [editingCode, setEditingCode] = useState(false)
  const settings = state.settings
  const favoriteGame = settings.favoriteGame ?? 'VALORANT'
  const section = (children: ReactNode) => <List className="pd-settings-group" hasDividers>{children}</List>
  const tabs = [
    {key: 'privacy', icon: ShieldCheck, label: t('Privacy & security'), children: section(<>
        <ListItem className="pd-settings-row--success" startContent={<Icon icon={LockKeyhole} />} label={t('Automatic lock')}
          endContent={<Selector isLabelHidden label={t("Automatic lock interval")} size="sm" options={autoLockOptions()}
            value={String(settings.autoLockMinutes)} onChange={value => { void action('settings', {autoLockMinutes: Number(value)}) }} />} />
        <ListItem className={settings.streamerMode ? 'pd-settings-row--success' : undefined} startContent={<Icon icon={EyeOff} />} label={t('Streamer Mode')}
          description={t('Replace player names with aliases such as Player 1.')}
          endContent={<Switch label={t("Streamer Mode")} isLabelHidden size="sm" value={Boolean(settings.streamerMode)}
            changeAction={value => action('settings', {streamerMode: value}, true)} />} />
        <ListItem startContent={<Icon icon={ClipboardCheck} />} label={t('Clipboard safety')}
          description={t('Copied authentication codes clear after {{count}} seconds.', {count: settings.clipboardClearSeconds})}
          endContent={<SettingsStatus icon={ShieldCheck} label={t('Always on')} />} />
        <ListItem className="pd-settings-row--caution" startContent={<Icon icon={KeyRound} />} label={t('Security code')}
          endContent={editingCode ? null : <Button icon={<Icon icon={Pencil} />} isIconOnly label={t('Change security code')} onClick={() => setEditingCode(true)} />} />
        {editingCode && <li className="pd-settings-inline-form"><ChangeSecurityCode action={action} startEditing onDone={() => setEditingCode(false)} /></li>}
        <TelemetrySettings />
    </>)},
    {key: 'appearance', icon: Monitor, label: t('Appearance'), children: section(<>
      <ListItem startContent={<Icon icon={Languages} />} label={t('Language')} endContent={<LanguageSelector isLabelHidden />} />
      <ListItem startContent={<Icon icon={Sparkles} />} label={t('Reduce motion')} description={t('Limit animations and ambient effects.')}
        endContent={<Switch label={t("Reduce motion")} isLabelHidden size="sm" value={settings.reduceMotion}
          changeAction={value => action('settings', {reduceMotion: value})} />} />
    </>)},
    {key: 'startup', icon: Power, label: t('Startup & window'), children: <WindowBehaviorSettings />},
    {key: 'games', icon: Gamepad2, label: t('Games'), children: section(
      <ListItem startContent={<Icon icon={Rocket} />} label={t('Game launch on sign-in')}
        description={<span className="pd-settings-favorite"><img src={gameProfileIcon(favoriteGame)} alt="" />{t('Favorite game: {{game}}', {game: t(favoriteGame)})}</span>}
        endContent={<Selector label={t('Game launch on sign-in')} isLabelHidden size="sm"
          value={settings.gameLaunchMode ?? (settings.autoLaunchFavoriteGame ? 'favorite' : 'off')}
          onChange={value => { void action('settings', {gameLaunchMode: value}, true) }}
          options={[
            {value: 'favorite', label: t('Favorite game')},
            {value: 'ask', label: t('Ask every time')},
            {value: 'off', label: t('No game')},
          ]} />} />,
    )},
    {key: 'data', icon: Database, label: t('Riot data'), children: section(<>
      <ListItem startContent={<Icon icon={Search} />} label={t('Player search')} description={t('Uses your signed-in Riot client. No API key needed.')} />
      <ListItem className={settings.riotApiConfigured ? 'pd-settings-row--success' : 'pd-settings-row--caution'}
        startContent={<Icon icon={KeyRound} />} label={t('Developer API key')}
        description={t('Optional key for more League and TFT stats.')}
        endContent={settings.riotApiConfigured ? <SettingsStatus icon={Check} label={t('Configured')} /> : null} />
      <li className="pd-settings-inline-form"><ApiKeyControl action={action} /></li>
    </>)},
    {key: 'discord', icon: MessageCircle, label: 'Discord', children: <DiscordPresenceSettings />},
    {key: 'updates', icon: RefreshCw, label: t('Updates'), children: section(<UpdateSettings />)},
  ]
  return (
    <AuthenticatedScreen screen="settings" title={t('Settings')} contentWidth="calc(var(--spacing-12) * 22)">
      <Tabs className="pd-settings-tabs" tabPlacement={compact ? 'top' : 'start'} aria-label={t('Preference sections')}
        items={tabs.map(({key, icon: Glyph, label, children}) => ({key, forceRender: true, label, icon: <Glyph size={16} aria-hidden />, children}))} />
      <HStack as="footer" className="pd-settings-footer" align="center" justify="end" gap={2}>
        <Text type="supporting" color="secondary" hasTabularNumbers>{t('Version {{version}}', {version: installedVersion})}</Text>
        <Button label={t('What’s new')} isIconOnly icon={<Icon icon={FileText} />} variant="ghost" onClick={() => setNotesOpen(true)} />
      </HStack>
      <ReleaseNotesDialog isOpen={notesOpen} currentVersion={installedVersion} onClose={() => setNotesOpen(false)} />
    </AuthenticatedScreen>
  )
}
