import {Button, HStack, Icon, Spinner, Text, VStack} from '../ui'
import {Check, LogIn, Pencil, UserRound} from 'lucide-react'
import type {Account} from '../types'
import {resolveAccountIcon} from '../accountIcons'
import {accountRegionForGame} from '../accountRegions'
import type {AccountConnection} from '../accountConnection'
import {t, useLocale} from '../i18n'
import {gameProfileIcon} from '../profileAssets'
import {PROFILE_GAMES} from '../riotProfile'
import {rankLabel} from '../screens/shared'
import {AccountRankEmblem} from './AccountRankEmblem'
import {usePlayerPrivacy} from './PlayerPrivacy'

export function AccountSelectionTile({account, isActive = false, phase, isBusy, onUse, onEdit, onSelect}: {
  account: Account
  isActive?: boolean
  phase?: AccountConnection['phase']
  isBusy: boolean
  onUse: () => void
  onEdit: () => void
  onSelect: () => void
}) {
  useLocale()
  const {displayName, enabled: privateMode} = usePlayerPrivacy()
  const identity = displayName(account.riotId)
  const name = privateMode ? identity : account.nickname?.trim() || identity.split('#')[0]
  const artwork = resolveAccountIcon(account)
  const region = accountRegionForGame(account, 'League of Legends') ?? accountRegionForGame(account, 'VALORANT')
  const ranks = PROFILE_GAMES.map(game => account.ranks.find(rank => {
    const tier = rank.tier.trim().toLowerCase()
    return rank.game === game && tier && tier !== 'unranked'
  })).filter(rank => rank !== undefined)

  return <VStack className="pd-account-tile" role="listitem" data-phase={phase ?? 'idle'} data-active={isActive}
    aria-label={identity} aria-current={isActive ? 'true' : undefined}>
    <VStack className="pd-account-tile__content" align="center" gap={4} inert={Boolean(phase)}>
      <div className="pd-account-tile__art">
        <Button className="pd-account-tile__portrait" variant="ghost" label={t('Open profile for {{name}}', {name: identity})} onClick={onSelect}>
          {artwork ? <img src={artwork.image} alt="" loading="lazy" draggable={false} /> : <Icon icon={UserRound} size="lg" />}
        </Button>
      </div>
      <VStack className="pd-account-tile__identity" align="center" width="100%" gap={0}>
        <Text className="pd-account-tile__name" weight="semibold" aria-hidden="true">{name}</Text>
        <HStack className="pd-account-tile__full-name" align="center" justify="center" gap={1.5} width="100%">
          <Text className="pd-account-tile__riot-id" weight="semibold">{identity}</Text>
          {region && <Text className="pd-account-tile__region" type="supporting">{region}</Text>}
        </HStack>
      </VStack>
      {ranks.length > 0 && <div className="pd-account-tile__ranks">
        {ranks.map(rank => <div key={rank.game} className="pd-account-tile__rank" role="group" aria-label={t(rank.game)}>
          <img className="pd-account-tile__game" src={gameProfileIcon(rank.game)} alt="" />
          <AccountRankEmblem game={rank.game} rank={rankLabel(rank)} showLabel />
        </div>)}
      </div>}
      <HStack className="pd-account-tile__actions" gap={2} width="100%">
        <Button className="pd-account-tile__use" variant="primary" icon={<Icon icon={LogIn} />} label={t('Use {{name}}', {name: identity})}
          onClick={onUse} isDisabled={isBusy} style={{flex: 1}}>{t('Use')}</Button>
        <Button variant="secondary" icon={<Icon icon={Pencil} />} isIconOnly label={t('Edit {{name}}', {name: identity})} tooltip={t('Edit')} onClick={onEdit} isDisabled={isBusy} />
      </HStack>
    </VStack>
    {phase && <VStack className="pd-account-tile__status" align="center" justify="center" gap={3} role="status" aria-live="polite"
      aria-label={phase === 'pending' ? t('Waiting for Riot approval') : t('Approved by Riot')}>
      {phase === 'pending' ? <Spinner size="xl" aria-label={t('Waiting for Riot approval')} /> : <Icon className="pd-account-tile__check" icon={Check} size="lg" />}
      {phase === 'pending' && <Text weight="semibold">{t('Connecting…')}</Text>}
    </VStack>}
  </VStack>
}
