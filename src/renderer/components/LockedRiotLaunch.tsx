import {useEffect, useRef, useState} from 'react'
import {ChevronUp, LogOut, Play} from 'lucide-react'
import {findAccountIcon} from '../accountIcons'
import {invoke} from '../bridge'
import {gameLaunchUpdateMessage, launchableGames, RIOT_SIGN_IN_REQUIRED} from '../gameLaunch'
import {displayText, t, useLocale} from '../i18n'
import {gameProfileIcon} from '../profileAssets'
import type {AppState, Game, LockedGameLaunchResult, LockedRiotStatus} from '../types'
import {ActionDropdown, AlertDialog, Button, HStack, Icon, Text, VStack} from '../ui'
import {RiotAccountBadge} from './RiotAccountBadge'

export function LockedRiotLaunch() {
  useLocale()
  const [status, setStatus] = useState<LockedRiotStatus>()
  const [notice, setNotice] = useState('')
  const [gameAction, setGameAction] = useState<{game: Game; closing: boolean}>()
  const [menuOpen, setMenuOpen] = useState(false)
  const [signOut, setSignOut] = useState<{id: string; identity: string; closeGame: boolean}>()
  const [signingOut, setSigningOut] = useState(false)
  const busy = useRef(false)
  const actionInProgress = Boolean(gameAction || signingOut)

  useEffect(() => {
    let disposed = false
    let checking = false
    const refresh = async () => {
      if (checking || busy.current || document.visibilityState === 'hidden') return
      checking = true
      try {
        const next = await invoke<LockedRiotStatus>('locked_riot_status')
        if (!disposed && !busy.current) setStatus(next)
      } catch {
        if (!disposed && !busy.current) {
          setStatus(previous => previous && {...previous, sessionState: 'unavailable'})
        }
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
  }, [actionInProgress])

  const account = status?.account
  const runningGames = status?.runningGames ?? []
  const update = status?.gameLaunchUpdate
  const isWaiting = update?.phase === 'waiting'
  const runGameAction = async (game: Game, closing: boolean) => {
    if (busy.current || (!closing && (!account || isWaiting))) return
    busy.current = true
    setGameAction({game, closing})
    setNotice('')
    try {
      const result = await invoke<LockedGameLaunchResult>(closing ? 'close_locked_game' : 'launch_locked_game',
        closing ? {game} : {game, accountId: account?.id})
      setStatus(previous => previous && {
        ...previous,
        ...(result.gameLaunchUpdate?.phase === 'reconnect' ? {account: null, sessionState: 'signed_out'} as const : {}),
        runningGames: result.runningGames ?? previous.runningGames,
        gameLaunchUpdate: result.gameLaunchUpdate,
      })
      setNotice(result.operationNotice ?? '')
    } catch (error) {
      setNotice(error instanceof Error ? error.message : closing ? 'Could not close the game. Try again.' : 'Could not launch the game. Try again.')
    } finally {
      busy.current = false
      setGameAction(undefined)
    }
  }

  const confirmSignOut = async () => {
    if (!signOut || busy.current) return
    busy.current = true
    setSigningOut(true)
    setNotice('')
    try {
      const next = await invoke<AppState>('sign_out_riot', {accountId: signOut.id, closeGame: signOut.closeGame})
      if (next.confirmationRequired === 'close_game') {
        setSignOut({...signOut, closeGame: true})
        return
      }
      setStatus({account: null, sessionState: 'signed_out', runningGames: []})
      setSignOut(undefined)
    } catch (error) {
      setNotice(error instanceof Error ? error.message : 'Could not sign out of Riot. Try again.')
      setSignOut(undefined)
    } finally {
      busy.current = false
      setSigningOut(false)
    }
  }

  const feedback = gameAction ? t(gameAction.closing ? 'Closing {{game}}…' : 'Launching {{game}}…', {game: gameAction.game})
    : status?.sessionState === 'signed_out' ? t(RIOT_SIGN_IN_REQUIRED)
    : notice ? displayText(notice)
    : update ? gameLaunchUpdateMessage(update) : ''
  const identity = account?.riotId ?? t('Active Riot account')
  const isOnline = status?.sessionState === 'active'
  const presence = t(isOnline ? 'Online' : 'Riot session temporarily unavailable')

  return <VStack className="pd-lock-riot" gap={2} onPointerDown={event => event.stopPropagation()}>
    <Text role="status" className="pd-lock-riot__feedback" type="supporting" color="secondary">{feedback}</Text>
    <HStack className="pd-lock-riot__controls" gap={4} align="center" wrap>
      {account && <div className="pd-sidebar-account">
        <ActionDropdown trigger={['click']} placement="topLeft" open={menuOpen} onOpenChange={setMenuOpen} autoFocus menu={{
          items: [{key: 'sign-out', label: t('Sign out of Riot'), icon: <Icon icon={LogOut} size="sm" />,
            disabled: actionInProgress, onClick: () => {
              setMenuOpen(false)
              setSignOut({id: account.id, identity, closeGame: runningGames.length > 0})
            }}],
        }}>
          <button type="button" className="pd-sidebar-account__main" aria-haspopup="menu" aria-expanded={menuOpen}
            aria-label={`${t('Account options')} · ${identity} · ${presence}`}>
            <RiotAccountBadge identity={identity} status={presence} isOnline={isOnline}
              image={findAccountIcon(account.accountIcon, account.equippedIcons)?.image} />
            <span className="pd-sidebar-account__menu"><Icon icon={ChevronUp} size="sm" /></span>
          </button>
        </ActionDropdown>
      </div>}
      {(account || runningGames.length > 0) && <HStack gap={2} align="center">
        {launchableGames.filter(game => account || runningGames.includes(game)).map(game => {
          const running = runningGames.includes(game)
          const label = t(running ? 'Close {{game}}' : 'Launch {{game}}', {game})
          return <Button key={game} className="pd-lock-riot__game" variant="ghost" label={label} tooltip={label}
            isDisabled={actionInProgress || (!running && isWaiting)} onClick={() => void runGameAction(game, running)}>
            <img className="pd-lock-riot__game-icon" src={gameProfileIcon(game)} alt="" />
            <span className="pd-lock-riot__game-action" data-running={running || undefined} aria-hidden="true">
              <Icon icon={running ? LogOut : Play} size="sm" />
            </span>
          </Button>
        })}
      </HStack>}
    </HStack>
    <AlertDialog isOpen={Boolean(signOut)} onOpenChange={isOpen => { if (!isOpen && !signingOut) setSignOut(undefined) }}
      title={t('Sign out of Riot?')}
      description={t('{{name}} will be signed out of Riot Client. Connect it again from Accounts when you want to play.', {name: signOut?.identity ?? ''})}
      warning={signOut?.closeGame ? t('Important: you seem to be in a game. Signing out will close it.') : undefined}
      cancelLabel={t('Cancel')} actionLabel={t(signOut?.closeGame ? 'Close game and sign out' : 'Sign out')}
      actionVariant={signOut?.closeGame ? 'destructive' : 'primary'} isActionLoading={signingOut}
      onAction={() => void confirmSignOut()} />
  </VStack>
}
