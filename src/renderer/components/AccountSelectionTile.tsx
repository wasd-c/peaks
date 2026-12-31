import {Button, HStack, Icon, Spinner, Text, VStack} from '../ui'
import {Check, UserRound} from 'lucide-react'
import type {Account, Game} from '../types'
import {resolveAccountIcon} from '../accountIcons'
import {accountRegionForGame} from '../accountRegions'
import type {AccountConnection} from '../accountConnection'
import {t, useLocale} from '../i18n'
import {gameProfileIcon} from '../profileAssets'
import {favoriteGameFor, profileRankGames} from '../riotProfile'
import {rankLabel} from '../screens/shared'
import {AccountRankEmblem} from './AccountRankEmblem'
import {AccountActions, LocalAccountMarker} from './AccountPickerControls'
import {usePlayerPrivacy} from './PlayerPrivacy'
import {RiotAccountName} from './RiotAccountName'

export function AccountSelectionTile({account, isActive = false, globalFavoriteGame, launchGame, phase, isBusy, onUse, onEdit, onSignOut, onSelect}: {
  account: Account
  isActive?: boolean
  globalFavoriteGame?: Game
  launchGame?: Game
  phase?: AccountConnection['phase']
  isBusy: boolean
  onUse: () => void
  onEdit: () => void
  onSignOut: () => void
  onSelect: () => void
}) {
  useLocale()
  const {displayName, enabled: privateMode} = usePlayerPrivacy()
  const identity = displayName(account.riotId)
  const name = privateMode ? identity : account.nickname?.trim() || identity.split('#')[0]
  const artwork = resolveAccountIcon(account)
  const region = accountRegionForGame(account, 'League of Legends') ?? accountRegionForGame(account, 'VALORANT')
  const favoriteGame = favoriteGameFor(account, globalFavoriteGame)
  const ranks = profileRankGames(favoriteGame).map(game => account.ranks.find(rank => {
    const tier = rank.tier.trim()
    return rank.game === game && tier && !/^(unranked|unknown|unavailable|rank unavailable|—|-)$/i.test(tier)
  }))

  return <VStack className="pd-account-tile" role="listitem" data-phase={phase ?? 'idle'} data-active={isActive}
    aria-label={identity} aria-current={isActive ? 'true' : undefined}>
    <VStack className="pd-account-tile__content" align="center" gap={4} inert={Boolean(phase)}>
      <div className="pd-account-tile__art">
        <Button className="pd-account-tile__portrait" variant="ghost" label={t('Open profile for {{name}}', {name: identity})} onClick={onSelect}>
          {artwork ? <img src={artwork.image} alt="" loading="lazy" draggable={false} /> : <Icon icon={UserRound} size="lg" />}
        </Button>
        {account.localOnly && <LocalAccountMarker />}
      </div>
      <VStack className="pd-account-tile__identity" align="center" width="100%" gap={0}>
        <HStack className="pd-account-tile__short-name" align="center" justify="center" gap={1.5} width="100%" aria-hidden="true">
          <Text className="pd-account-tile__name" weight="semibold"><RiotAccountName name={name} hasTotp={account.hasTotp} /></Text>
        </HStack>
        <HStack className="pd-account-tile__full-name" align="center" justify="center" gap={1.5} width="100%">
          <Text className="pd-account-tile__name" weight="semibold"><RiotAccountName name={identity} hasTotp={account.hasTotp} /></Text>
          {region && <Text className="pd-account-tile__region" type="supporting">{region}</Text>}
        </HStack>
      </VStack>
      {ranks.some(Boolean) && <div className="pd-account-tile__ranks">
        {ranks.map((rank, index) => rank && <div key={rank.game} className="pd-account-tile__rank" role="group"
          aria-label={t(rank.game)} style={{gridColumn: index + 1}}>
          <img className="pd-account-tile__game" src={gameProfileIcon(rank.game)} alt="" />
          <AccountRankEmblem game={rank.game} rank={rankLabel(rank)} romanDivision />
        </div>)}
      </div>}
      <AccountActions className="pd-account-tile__actions" useClassName="pd-account-tile__use"
        account={account} identity={identity} isActive={isActive} game={launchGame} isDisabled={isBusy}
        onUse={onUse} onEdit={onEdit} onSignOut={onSignOut} />
    </VStack>
    {phase && <VStack className="pd-account-tile__status" align="center" justify="center" gap={3} role="status" aria-live="polite"
      aria-label={phase === 'pending' ? t('Waiting for Riot approval') : t('Approved by Riot')}>
      {phase === 'pending' ? <Spinner size="xl" aria-label={t('Waiting for Riot approval')} /> : <Icon className="pd-account-tile__check" icon={Check} size="lg" />}
      {phase === 'pending' && <Text weight="semibold">{t('Connecting…')}</Text>}
    </VStack>}
  </VStack>
}
