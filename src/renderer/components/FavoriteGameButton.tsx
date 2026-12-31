import {useRef, useState} from 'react'
import {Button, ButtonGroup, Divider, DropdownMenu, DropdownMenuItem, HStack, Icon, useToast, VisuallyHidden} from '../ui'
import {ChevronDown, HelpCircle} from 'lucide-react'
import {invoke} from '../bridge'
import {displayText, t, useLocale} from '../i18n'
import {gameProfileIcon} from '../profileAssets'
import {favoriteGameFor, PROFILE_GAMES} from '../riotProfile'
import type {AppState, Game} from '../types'
import {GameChooser} from './GameChooser'

const gameIcon = (game: Game) => <img src={gameProfileIcon(game)} alt=""
  style={{width: 'var(--spacing-6)', height: 'var(--spacing-6)', objectFit: 'contain'}} />

export function FavoriteGameButton({state, onStateChange, onSignInRequired}: {
  state: AppState
  onStateChange: (state: AppState) => void
  /** Called instead of launching when no Riot account is signed in. */
  onSignInRequired: () => void
}) {
  useLocale()
  const showToast = useToast()
  const [pending, setPending] = useState<'save' | 'launch' | null>(null)
  const [choosingGameFor, setChoosingGameFor] = useState<string | null>(null)
  const inFlight = useRef(false)
  const globalFavorite = state.settings.favoriteGame ?? 'VALORANT'
  const activeAccount = state.accounts.find(account => account.id === state.activeAccountId)
  const asksForGame = activeAccount?.favoriteGame === 'ask'
  const favorite = favoriteGameFor(activeAccount, globalFavorite)
  const launchLabel = asksForGame ? t('Choose a game to launch') : t('Launch {{game}}', {game: favorite})

  const perform = async (kind: 'save' | 'launch', game?: Game, accountId?: string) => {
    if (inFlight.current || (kind === 'save' && game === globalFavorite)) return
    // Launching without a signed-in account would only open Riot's login
    // screen; send the user to Accounts so they can connect one first.
    if (kind === 'launch' && !state.activeAccountId) {
      onSignInRequired()
      return
    }
    inFlight.current = true
    setPending(kind)
    try {
      const next = await invoke<AppState>(kind === 'save' ? 'settings' : 'launch_favorite_game',
        kind === 'save' ? {favoriteGame: game} : accountId ? {game, accountId} : {})
      onStateChange(next)
      if (next.operationNotice) showToast({body: displayText(next.operationNotice), type: 'info', uniqueID: 'favorite-game'})
    } catch (error) {
      showToast({body: displayText(error instanceof Error ? error.message : 'That action could not be completed'),
        type: 'error', uniqueID: 'favorite-game', isAutoHide: true})
    } finally {
      inFlight.current = false
      setPending(null)
    }
  }

  return <>
    <ButtonGroup label={t('Favorite game')} size="md">
      <Button label={launchLabel} tooltip={launchLabel}
        icon={asksForGame ? <Icon icon={HelpCircle} /> : gameIcon(favorite)}
        isIconOnly variant="ghost" style={{backgroundImage: 'none'}}
        isLoading={pending === 'launch'} isDisabled={pending === 'save'}
        clickAction={() => {
          if (asksForGame) setChoosingGameFor(activeAccount.id)
          else return perform('launch')
        }} />
      <Divider orientation="vertical" variant="strong" aria-hidden="true"
        style={{height: 'var(--spacing-6)', alignSelf: 'center'}} />
      <DropdownMenu presentation="popover" alignment="end" hasChevron={false}
        menuWidth="max-content"
        button={{label: t('Choose global favorite game'), tooltip: t('Choose global favorite game'), isIconOnly: true,
          icon: <Icon icon={ChevronDown} size="sm" />, variant: 'ghost',
          style: {backgroundImage: 'none', borderInlineStart: 'none'}, isDisabled: pending !== null}}>
        {PROFILE_GAMES.map(game => <DropdownMenuItem key={game}
          label={<HStack justify="center" align="center">
            {gameIcon(game)}
            <VisuallyHidden>{game === globalFavorite ? `${game} · ${t('Favorite game')}` : game}</VisuallyHidden>
          </HStack>}
          onClick={() => { void perform('save', game) }} isDisabled={pending !== null}
          style={game === globalFavorite ? {backgroundColor: 'var(--color-overlay-pressed)'} : undefined} />)}
      </DropdownMenu>
    </ButtonGroup>
    <GameChooser isOpen={Boolean(choosingGameFor && choosingGameFor === activeAccount?.id)} canSkip={false}
      onChoose={game => {
        const accountId = choosingGameFor
        setChoosingGameFor(null)
        if (game && accountId === activeAccount?.id) void perform('launch', game, accountId)
      }} onCancel={() => setChoosingGameFor(null)} />
  </>
}
