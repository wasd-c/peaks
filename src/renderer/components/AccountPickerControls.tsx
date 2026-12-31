import {Asterisk, LogIn, LogOut, Pencil, Play} from 'lucide-react'
import {needsSavedRiotSession} from '../accountConnection'
import {t} from '../i18n'
import {gameProfileIcon} from '../profileAssets'
import type {Account, Game} from '../types'
import {Button, HStack, Icon, Tooltip, VStack} from '../ui'

export function LocalAccountMarker() {
  const label = t('Local account · Sign in with Riot to save a reconnectable session')
  return <Tooltip content={label}>
    <span className="pd-account-local-marker" role="img" aria-label={label}>
      <Icon icon={Asterisk} size="lg" />
    </span>
  </Tooltip>
}

export function AccountActions({account, identity, isActive, game, className, useClassName, editClassName, isDisabled, onUse, onEdit, onSignOut}: {
  account: Account
  identity: string
  isActive: boolean
  game?: Game
  className: string
  useClassName: string
  editClassName?: string
  isDisabled: boolean
  onUse: () => void
  onEdit: () => void
  onSignOut: () => void
}) {
  const needsSession = needsSavedRiotSession(account, isActive)
  const startsGame = isActive || Boolean(game && !needsSession)
  const useLabel = needsSession ? t('Connect {{name}}', {name: identity})
    : game ? t('Start {{game}} with {{name}}', {game: t(game), name: identity})
      : isActive ? t('Start a game with {{name}}', {name: identity}) : t('Use {{name}}', {name: identity})
  const useButton = <Button className={useClassName} variant="primary" isDisabled={isDisabled} onClick={onUse}
    icon={game && !needsSession ? <img className="pd-account-start-logo" src={gameProfileIcon(game)} alt="" />
      : <Icon icon={isActive ? Play : LogIn} />} label={useLabel} aria-haspopup={isActive && !game ? 'dialog' : undefined}>
    {startsGame ? <span className="pd-account-start-label">{t('Start')}</span> : t(needsSession ? 'Connect' : 'Use')}
  </Button>
  return <HStack className={className} align="center" gap={2} width="100%">
    {isActive ? <VStack className="pd-account-active-actions" gap={1}>
      {useButton}
      <Button className="pd-account-sign-out" variant="ghost" isDisabled={isDisabled} onClick={onSignOut}
        icon={<Icon icon={LogOut} size="sm" />} label={t('Sign out of Riot')} aria-haspopup="dialog">{t('Sign out')}</Button>
    </VStack> : useButton}
    <Button className={editClassName} variant="secondary" icon={<Icon icon={Pencil} />} isIconOnly
      label={t('Edit {{name}}', {name: identity})} tooltip={t('Edit')} onClick={onEdit} isDisabled={isDisabled} />
  </HStack>
}
