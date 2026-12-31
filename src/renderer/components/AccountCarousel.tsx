import {useCallback, useEffect, useId, useLayoutEffect, useRef, useState, type KeyboardEvent} from 'react'
import {ArrowUpRight, Check, ChevronLeft, ChevronRight, UserRound} from 'lucide-react'
import type {Account, Game} from '../types'
import type {AccountConnection} from '../accountConnection'
import {resolveAccountIcon} from '../accountIcons'
import {accountRegionForGame} from '../accountRegions'
import {valorantAgentPortraitAsset} from '../assets'
import {formatNumber, t, useLocale} from '../i18n'
import {championArtwork, gameProfileIcon} from '../profileAssets'
import {rankLabel} from '../screens/shared'
import {Button, HStack, Icon, Spinner, StatusDot, Text, VStack} from '../ui'
import {AccountRankEmblem} from './AccountRankEmblem'
import {AccountActions, LocalAccountMarker} from './AccountPickerControls'
import {usePlayerPrivacy} from './PlayerPrivacy'
import {RiotAccountName} from './RiotAccountName'
import './accountCarousel.css'

/** How far, in slides, the depth effect reaches on either side of the centre. */
const REACH = 2.5
/** Slides kept on each side of the middle copy so the ends never show while looping. */
const FILL = 6

/** How many copies of the list the track holds so it can loop: always odd, the middle one is home. */
export function loopCopies(count: number) {
  return count > 1 ? Math.max(3, 2 * Math.ceil(FILL / count) + 1) : 1
}

export function AccountCarousel({accounts, activeAccountId, connection, launchGameFor, onSelect, onUse, onEdit, onSignOut}: {
  accounts: Account[]
  activeAccountId?: string | null
  connection?: AccountConnection | null
  launchGameFor?: (account: Account) => Game | undefined
  onSelect: (account: Account) => void
  onUse: (account: Account) => void
  onEdit: (account: Account) => void
  onSignOut: (account: Account) => void
}) {
  useLocale()
  const {displayName} = usePlayerPrivacy()
  const trackId = useId()
  const trackRef = useRef<HTMLDivElement>(null)
  const frame = useRef(0)
  const count = accounts.length
  const copies = loopCopies(count)
  const home = Math.floor(copies / 2) * count
  const loops = copies > 1
  const [current, setCurrent] = useState(() => home + Math.max(0, accounts.findIndex(account => account.id === activeAccountId)))
  const currentRef = useRef(current)

  const slides = () => Array.from(trackRef.current?.querySelectorAll<HTMLElement>('.pd-account-carousel__slide') ?? [])

  /** Measures each slide's distance from the centre and feeds it to CSS as --d / --ad. */
  const measure = useCallback(() => {
    const track = trackRef.current
    const items = slides()
    if (!track || items.length === 0) return
    const centre = track.scrollLeft + track.clientWidth / 2
    const first = items[0]
    const stride = (items.length > 1 ? items[1].offsetLeft - first.offsetLeft : first.offsetWidth) || 1
    const position = (centre - (first.offsetLeft + first.offsetWidth / 2)) / stride
    const nearest = Math.max(0, Math.min(items.length - 1, Math.round(position)))
    items.forEach((slide, index) => {
      const clamped = Math.max(-REACH, Math.min(REACH, index - position))
      slide.style.setProperty('--d', clamped.toFixed(3))
      slide.style.setProperty('--ad', Math.abs(clamped).toFixed(3))
    })
    if (nearest !== currentRef.current) {
      currentRef.current = nearest
      setCurrent(nearest)
    }
  }, [])

  const schedule = useCallback(() => {
    if (!frame.current) frame.current = requestAnimationFrame(() => {
      frame.current = 0
      measure()
    })
  }, [measure])

  const scrollToIndex = useCallback((index: number, behavior: ScrollBehavior = 'smooth') => {
    const track = trackRef.current
    const items = slides()
    const slide = items[Math.max(0, Math.min(items.length - 1, index))]
    if (!track || !slide) return
    if (behavior === 'smooth' && (track.closest('.reduce-motion') || window.matchMedia?.('(prefers-reduced-motion: reduce)').matches)) behavior = 'instant'
    track.scrollTo({left: slide.offsetLeft + slide.offsetWidth / 2 - track.clientWidth / 2, behavior})
  }, [])

  /** When a scroll settles in an outer copy, jump to the same account in the middle copy. The copies look identical, so nothing visibly moves. */
  const recentre = useCallback(() => {
    const track = trackRef.current
    if (!track || !loops) return
    const index = currentRef.current
    const target = home + (index % count)
    const items = slides()
    if (index === target || !items[index] || !items[target]) return
    track.scrollTo({left: track.scrollLeft + items[target].offsetLeft - items[index].offsetLeft, behavior: 'instant'})
    measure()
  }, [count, home, loops, measure])

  // Open on the signed-in account, centred in the middle copy, without an entrance scroll.
  useLayoutEffect(() => {
    scrollToIndex(currentRef.current, 'instant')
    measure()
    // Only on first layout: later changes to the active account shouldn't yank the view.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [])

  useEffect(() => {
    const track = trackRef.current
    if (!track) return
    const resize = typeof ResizeObserver === 'undefined' ? null : new ResizeObserver(() => {
      scrollToIndex(currentRef.current, 'instant')
      schedule()
    })
    resize?.observe(track)
    // Recentre after the snap, with a fallback for browsers without scrollend.
    let settle = 0
    const settled = () => { measure(); recentre() }
    const scrolled = () => {
      window.clearTimeout(settle)
      settle = window.setTimeout(settled, 160)
    }
    const endEvent = 'onscrollend' in window ? 'scrollend' : 'scroll'
    track.addEventListener(endEvent, endEvent === 'scrollend' ? settled : scrolled, {passive: true})
    // A vertical wheel steps one account at a time; trackpads' horizontal swipes scroll natively.
    let pending = 0
    let lockedUntil = 0
    const wheel = (event: WheelEvent) => {
      if (Math.abs(event.deltaX) >= Math.abs(event.deltaY)) return
      event.preventDefault()
      const now = performance.now()
      pending += event.deltaY
      if (now < lockedUntil || Math.abs(pending) < 24) return
      scrollToIndex(currentRef.current + Math.sign(pending))
      pending = 0
      lockedUntil = now + 260
    }
    if (loops) track.addEventListener('wheel', wheel, {passive: false})
    return () => {
      resize?.disconnect()
      track.removeEventListener(endEvent, endEvent === 'scrollend' ? settled : scrolled)
      track.removeEventListener('wheel', wheel)
      window.clearTimeout(settle)
      if (frame.current) cancelAnimationFrame(frame.current)
      frame.current = 0
    }
  }, [loops, measure, recentre, schedule, scrollToIndex])

  // Filtering changes the list and the number of copies: stay on the same account while it's still there.
  const previousAccounts = useRef(accounts)
  useLayoutEffect(() => {
    const previous = previousAccounts.current
    previousAccounts.current = accounts
    if (previous.length === count && previous.every((account, index) => account.id === accounts[index].id)) return
    const oldIndex = currentRef.current % (previous.length || 1)
    const retained = accounts.findIndex(account => account.id === previous[oldIndex]?.id)
    const index = retained >= 0 ? retained : Math.min(oldIndex, count - 1)
    currentRef.current = home + Math.max(0, index)
    setCurrent(currentRef.current)
    scrollToIndex(currentRef.current, 'instant')
    measure()
  }, [accounts, count, home, measure, scrollToIndex])

  const step = (delta: number) => scrollToIndex(current + delta)
  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    const target = event.key === 'ArrowLeft' ? current - 1 : event.key === 'ArrowRight' ? current + 1
      : event.key === 'Home' ? home : event.key === 'End' ? home + count - 1 : null
    if (target == null || !loops || (event.target as HTMLElement).closest('input, textarea')) return
    event.preventDefault()
    if (trackRef.current?.contains(event.target as HTMLElement)) event.currentTarget.focus({preventScroll: true})
    scrollToIndex(target)
  }

  const position = count ? current % count : 0
  const positionLabel = `${formatNumber(position + 1)} / ${formatNumber(count)}`
  const currentAccount = accounts[position]
  const track = Array.from({length: copies * count}, (_, index) => ({index, account: accounts[index % count], copy: Math.floor(index / count)}))
  return <div className="pd-account-carousel" data-single={!loops} role="region" aria-roledescription={t('carousel')}
    aria-label={t('Your Riot accounts')} tabIndex={-1} onKeyDown={onKeyDown}>
    <div ref={trackRef} id={trackId} className="pd-account-carousel__track" role="list" onScroll={schedule}>
      {track.map(({index, account, copy}) => <AccountSlide key={`${copy}:${account.id}`} account={account}
        index={index % count} count={count} isHidden={index !== current && (copy !== Math.floor(copies / 2) || account.id === currentAccount?.id)}
        isCurrent={index === current} isActive={account.id === activeAccountId} launchGame={launchGameFor?.(account)}
        phase={connection?.accountId === account.id ? connection.phase : undefined} isBusy={Boolean(connection)}
        onFocus={() => scrollToIndex(index)} onSelect={() => onSelect(account)} onUse={() => onUse(account)}
        onEdit={() => onEdit(account)} onSignOut={() => onSignOut(account)} />)}
    </div>
    {loops ? <HStack className="pd-account-carousel__navigation" align="center" justify="center" gap={3}>
      <Button className="pd-account-carousel__arrow" variant="secondary" isIconOnly aria-controls={trackId}
        icon={<Icon icon={ChevronLeft} />} label={t('Previous account')} onClick={() => step(-1)} />
      <div className="pd-account-carousel__position">
        <Text type="inherit" hasTabularNumbers aria-hidden="true">{positionLabel}</Text>
        <input type="range" min={1} max={count} value={position + 1} aria-label={t('Account position')}
          aria-valuetext={`${positionLabel} · ${displayName(currentAccount.riotId)}`} aria-controls={trackId}
          onChange={event => {
            scrollToIndex(home + event.currentTarget.valueAsNumber - 1, 'instant')
            measure()
          }} />
      </div>
      <Button className="pd-account-carousel__arrow" variant="secondary" isIconOnly aria-controls={trackId}
        icon={<Icon icon={ChevronRight} />} label={t('Next account')} onClick={() => step(1)} />
    </HStack> : null}
  </div>
}

function AccountSlide({account, index, count, isHidden, isCurrent, isActive, launchGame, phase, isBusy, onFocus, onSelect, onUse, onEdit, onSignOut}: {
  account: Account
  index: number
  count: number
  isHidden: boolean
  isCurrent: boolean
  isActive: boolean
  launchGame?: Game
  phase?: AccountConnection['phase']
  isBusy: boolean
  onFocus: () => void
  onSelect: () => void
  onUse: () => void
  onEdit: () => void
  onSignOut: () => void
}) {
  const {displayName, enabled: privateMode} = usePlayerPrivacy()
  const identity = displayName(account.riotId)
  const name = privateMode ? identity : account.nickname?.trim() || identity.split('#')[0]
  // A nickname hides the Riot ID, so show it in full; otherwise only the tagline is new.
  const [gameName, tagLine] = identity.split('#')
  const secondary = privateMode ? '' : name === gameName ? (tagLine ? `#${tagLine}` : '') : identity
  const artwork = resolveAccountIcon(account)
  const splash = artwork?.game === 'League of Legends' ? championArtwork(artwork.characterId) : undefined
  const portrait = artwork?.game === 'VALORANT' ? valorantAgentPortraitAsset(artwork.characterId) : undefined
  const banner = artwork?.bannerImage
  const image = banner ?? splash ?? portrait ?? artwork?.image
  const artStyle = banner ? 'banner' : splash ? 'splash' : portrait ? 'agent' : image ? 'icon' : 'empty'
  const profileLabel = t('Open profile for {{name}}', {name: identity})
  const region = accountRegionForGame(account, 'League of Legends') ?? accountRegionForGame(account, 'VALORANT')
  const ranks = account.ranks.filter(rank => rank.tier && rank.tier.toLowerCase() !== 'unranked')

  return <div className="pd-account-carousel__slide" {...isHidden
    ? {'aria-hidden': true}
    : {role: 'listitem', 'aria-label': identity, 'aria-roledescription': t('slide'), 'aria-posinset': index + 1, 'aria-setsize': count}}
    aria-current={isCurrent ? 'true' : undefined} data-current={isCurrent} data-active={isActive}
    onClick={event => { if (!isCurrent) { event.preventDefault(); onFocus() } }}>
    <div className="pd-account-carousel__card" inert={!isCurrent}>
      <div className="pd-account-carousel__art" data-art={artStyle} data-local-only={account.localOnly || undefined}>
        <Button className="pd-account-carousel__portrait" variant="ghost" label={profileLabel}
          tooltip={isCurrent && profileLabel} onClick={onSelect} isDisabled={Boolean(phase)}>
          {image ? <img className="pd-account-carousel__image" src={image} alt="" loading="lazy" referrerPolicy="no-referrer" draggable={false} />
            : <Icon className="pd-account-carousel__placeholder" icon={UserRound} />}
          <span className="pd-account-carousel__open"><Icon icon={ArrowUpRight} size="lg" /></span>
        </Button>
        {account.localOnly && <LocalAccountMarker />}
        {isActive ? <HStack className="pd-account-carousel__badge" align="center" gap={1.5}>
          <span aria-hidden="true"><StatusDot variant="success" label={t('Active Riot account')} /></span>
          <Text type="inherit" weight="semibold" color="inherit">{t('Signed in')}</Text>
        </HStack> : null}
      </div>
      <VStack className="pd-account-carousel__content" gap={3}>
        <Text type="display-3" weight="bold" title={name} style={{lineHeight: 1.12}}>
          <RiotAccountName name={name} hasTotp={account.hasTotp} />
        </Text>
        <HStack className="pd-account-carousel__identity" align="center" gap={2}>
          {secondary ? <Text className="pd-account-carousel__tag" type="inherit" color="secondary" title={secondary}>{secondary}</Text> : null}
          {region ? <Text className="pd-account-carousel__region" type="label" weight="semibold" color="secondary">{region}</Text> : null}
        </HStack>
        <HStack className="pd-account-carousel__ranks" align="center" gap={3}>
          {ranks.map(rank => <HStack key={rank.game} className="pd-account-carousel__rank" align="center" gap={1}
            role="group" aria-label={t(rank.game)}>
            <img className="pd-account-carousel__game" src={gameProfileIcon(rank.game)} alt="" />
            <AccountRankEmblem game={rank.game} rank={rankLabel(rank)} />
          </HStack>)}
        </HStack>
        {phase && isCurrent ? <HStack className="pd-account-carousel__status" align="center" justify="center" gap={2} role="status">
          {phase === 'pending' ? <Spinner label={t('Waiting for Riot approval')} /> : <Icon icon={Check} color="success" />}
          <Text type="inherit" weight="semibold">{phase === 'pending' ? t('Connecting…') : t('Approved by Riot')}</Text>
        </HStack> : <AccountActions className="pd-account-carousel__actions" useClassName="pd-account-carousel__use"
          editClassName="pd-account-carousel__edit" account={account} identity={identity} isActive={isActive}
          game={launchGame} isDisabled={isBusy} onUse={onUse} onEdit={onEdit} onSignOut={onSignOut} />}
      </VStack>
    </div>
  </div>
}
