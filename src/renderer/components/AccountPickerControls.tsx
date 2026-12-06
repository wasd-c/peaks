import {Asterisk, LogIn} from 'lucide-react'
import {needsSavedRiotSession} from '../accountConnection'
import {t} from '../i18n'
import {gameProfileIcon} from '../profileAssets'
import type {Account, Game} from '../types'
import {Button, Icon, Tooltip} from '../ui'

export function LocalAccountMarker() {
  const label = t('Local account · Sign in with Riot to save a reconnectable session')
  return <Tooltip content={label}>
    <span className="pd-account-local-marker" role="img" aria-label={label}>
      <Icon icon={Asterisk} size="lg" />
    </span>
  </Tooltip>
}

export function AccountUseButton({account, identity, isActive, game, className, isDisabled, onClick}: {
  account: Account
  identity: string
  isActive: boolean
  game?: Game
  className: string
  isDisabled: boolean
  onClick: () => void
}) {
  const needsSession = needsSavedRiotSession(account, isActive)
  if (needsSession) {
    return <Button className={className} variant="primary" isDisabled={isDisabled} onClick={onClick}
      icon={<Icon icon={LogIn} />} label={t('Connect {{name}}', {name: identity})}>{t('Connect')}</Button>
  }
  return <Button className={className} variant="primary" isDisabled={isDisabled} onClick={onClick}
    icon={game ? <img className="pd-account-start-logo" src={gameProfileIcon(game)} alt="" /> : <Icon icon={LogIn} />}
    label={game ? t('Start {{game}} with {{name}}', {game: t(game), name: identity}) : t('Use {{name}}', {name: identity})}>
    {game ? <span className="pd-account-start-label">{t('Start')}</span> : t('Use')}
  </Button>
}
