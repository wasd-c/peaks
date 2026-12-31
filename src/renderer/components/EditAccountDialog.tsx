import {useEffect, useId, useRef, useState} from 'react'
import {Avatar, Button, Dialog, DialogHeader, Grid, HStack, Icon, IconButton, Layout, LayoutContent, LayoutFooter, Text, TextInput, VStack} from '../ui'
import {Check, Globe, HelpCircle, ImageOff, RotateCcw, Search, Trash2} from 'lucide-react'
import {accountGameIcon, accountIconOptions, EQUIPPED_ACCOUNT_ICON, equippedAccountIcon, findAccountIcon, resolveAccountIcon, type AccountIconGame} from '../accountIcons'
import {t, useLocale} from '../i18n'
import {gameProfileIcon} from '../profileAssets'
import {PROFILE_GAMES} from '../riotProfile'
import type {Account, AccountFavoriteGame, AccountIconSelection, EquippedAccountIcons, Game} from '../types'
import {usePlayerPrivacy} from './PlayerPrivacy'

export interface EditAccountDialogProps {
  account: Account
  globalFavorite?: Game
  onClose: () => void
  onRefreshIcons?: () => Promise<void>
  onSave: (changes: {icon: AccountIconSelection | null; nickname: string; favoriteGame: AccountFavoriteGame | null}) => Promise<void>
  onDelete: () => Promise<void>
}

const searchable = (value: string) => value.normalize('NFKD').replace(/[\u0300-\u036f]/g, '').toLowerCase()
const games: AccountIconGame[] = ['League of Legends', 'VALORANT']
const favoriteGameChoices = [null, ...PROFILE_GAMES, 'ask'] as const

export function AccountIconPicker({selection, initialGame, equippedIcons, refreshingIcons, onSelect, onClose}: {
  selection: AccountIconSelection | null
  initialGame: AccountIconGame
  equippedIcons?: EquippedAccountIcons
  refreshingIcons?: boolean
  onSelect: (icon: AccountIconSelection | null) => void
  onClose: () => void
}) {
  const language = useLocale()
  const [game, setGame] = useState(initialGame)
  const [search, setSearch] = useState('')
  const [failedImage, setFailedImage] = useState<string>()
  const panelId = useId()
  const selected = findAccountIcon(selection, equippedIcons)
  const equipped = equippedAccountIcon(game, equippedIcons)
  const equippedImage = equipped?.image !== failedImage ? equipped?.image : undefined
  const equippedLabel = t('Equipped icon')
  const iconKnown = game === 'VALORANT' ? Boolean(equippedIcons?.valorant) : equippedIcons?.league != null
  const equippedStatus = !equippedImage && t(refreshingIcons ? 'Loading'
    : iconKnown ? 'Unavailable' : 'Open the game with this account to load its equipped icon.')
  const query = searchable(search.trim())
  const characters = accountIconOptions(game).filter(option => !query
    || [option.name, option.characterId, ...Object.values(option.names ?? {})]
      .some(value => searchable(value).includes(query)))

  return <Dialog className="pd-dialog pd-account-picker" isOpen purpose="info"
    onOpenChange={open => { if (!open) onClose() }} padding={0}
    width="calc(var(--spacing-12) * 10)" maxHeight="calc(100dvh - var(--spacing-8))">
    <Layout height="auto" padding={4}
      header={<DialogHeader title={t('Choose an icon')} onOpenChange={open => { if (!open) onClose() }} />}
      content={<LayoutContent padding={4} isScrollable>
        <HStack gap={3} align="start">
          <VStack className="pd-account-picker__games" gap={2} as="nav" aria-label={t('Choose an icon')}>
            {games.map(value => <Button key={value} className="pd-account-picker__game-button"
              label={value} isIconOnly variant="ghost" aria-pressed={game === value} aria-controls={panelId}
              icon={<img className={`pd-account-picker__game${value === 'League of Legends' ? ' pd-account-picker__game--league' : ''}`}
                src={accountGameIcon(value)} alt="" />}
              onClick={() => { setGame(value); setSearch('') }} />)}
          </VStack>
          <VStack className="pd-account-picker__content" gap={3} minHeight={0} width="100%">
            <TextInput label={t('Search characters')} isLabelHidden placeholder={t('Search characters')}
              startIcon={Search} value={search} onChange={setSearch} hasClear />
            <VStack className="pd-account-picker__roster" id={panelId} role="region"
              aria-label={game} minHeight={0} key={game}>
              <Grid columns={4} gap={2}>
                <Button label={equippedStatus ? `${equippedLabel}. ${equippedStatus}` : equippedLabel}
                  className="pd-account-picker__character pd-account-picker__equipped" variant="ghost"
                  aria-pressed={selection?.game === game && selection.characterId === EQUIPPED_ACCOUNT_ICON}
                  aria-busy={refreshingIcons && !equippedImage} isDisabled={!equippedImage} tooltip={equippedStatus || equippedLabel}
                  onClick={() => onSelect({game, characterId: EQUIPPED_ACCOUNT_ICON})}>
                  <VStack gap={1} align="center">
                    {equippedImage ? <img src={equippedImage} alt="" decoding="async" referrerPolicy="no-referrer"
                      onError={() => setFailedImage(equippedImage)} />
                      : <span className="pd-account-picker__equipped-placeholder" aria-hidden="true"><Icon icon={ImageOff} /></span>}
                    <Text type="supporting">{equippedLabel}</Text>
                  </VStack>
                </Button>
                {characters.map(option => {
                  const active = selected?.game === option.game && selected.characterId === option.characterId
                  const label = option.names?.[language] ?? option.name
                  return <Button key={option.characterId} label={label} className="pd-account-picker__character"
                    variant="ghost" aria-pressed={active} onClick={() => onSelect({game: option.game, characterId: option.characterId})}>
                    <VStack gap={1} align="center">
                      <img src={option.image} alt="" loading="lazy" decoding="async" />
                      <Text type="supporting">{label}</Text>
                    </VStack>
                  </Button>
                })}
              </Grid>
              {!characters.length && <VStack padding={6} align="center"><Text color="secondary" role="status">{t('No characters found')}</Text></VStack>}
            </VStack>
          </VStack>
        </HStack>
      </LayoutContent>}
      footer={<LayoutFooter padding={4}>
        <Button label={t('Use latest character')} variant="ghost" size="sm" icon={<Icon icon={RotateCcw} />}
          aria-pressed={selection === null} onClick={() => onSelect(null)} />
      </LayoutFooter>} />
  </Dialog>
}

/** Account-keyed state prevents a saved draft leaking into another account. */
export function EditAccountDialog(props: EditAccountDialogProps) {
  return <AccountEditor key={props.account.id} {...props} />
}

function AccountEditor({account, globalFavorite = 'VALORANT', onClose, onRefreshIcons, onSave, onDelete}: EditAccountDialogProps) {
  useLocale()
  const {displayName, enabled: privateMode} = usePlayerPrivacy()
  const name = displayName(account.riotId)
  const [draft, setDraft] = useState<AccountIconSelection | null>(account.accountIcon ?? null)
  const [nickname, setNickname] = useState(account.nickname ?? '')
  const [favoriteGame, setFavoriteGame] = useState<AccountFavoriteGame | null>(account.favoriteGame ?? null)
  const favoriteGameLabelId = useId()
  const [pickerOpen, setPickerOpen] = useState(false)
  const [refreshingIcons, setRefreshingIcons] = useState(false)
  const [confirmDelete, setConfirmDelete] = useState(false)
  const [pending, setPending] = useState<'save' | 'delete' | null>(null)
  const busy = useRef(false)
  const cancelRef = useRef<HTMLButtonElement>(null)
  const avatarRef = useRef<HTMLButtonElement>(null)
  const preview = resolveAccountIcon({...account, accountIcon: draft ?? undefined})

  useEffect(() => {
    if (confirmDelete) cancelRef.current?.focus()
  }, [confirmDelete])

  const close = () => { if (!busy.current) onClose() }
  const openPicker = () => {
    setPickerOpen(true)
    if (!onRefreshIcons || refreshingIcons) return
    setRefreshingIcons(true)
    void onRefreshIcons().finally(() => setRefreshingIcons(false))
  }
  const closePicker = () => {
    setPickerOpen(false)
    requestAnimationFrame(() => avatarRef.current?.focus())
  }
  const apply = async (action: 'save' | 'delete') => {
    if (busy.current) return
    busy.current = true
    setPending(action)
    try {
      if (action === 'save') await onSave({icon: draft, nickname: nickname.trim(), favoriteGame})
      else await onDelete()
      onClose()
    } catch {
      // The owner presents the localized error toast; preserve this draft for retry.
    } finally {
      busy.current = false
      setPending(null)
    }
  }

  return <>
    <Dialog className="pd-dialog pd-account-editor" isOpen={!pickerOpen}
      onOpenChange={open => { if (!open && !pickerOpen) close() }} purpose={pending ? 'required' : 'form'} padding={0}
      width="calc(var(--spacing-12) * 8)" maxHeight="calc(100dvh - var(--spacing-8))">
      <Layout height="auto" padding={5}
        header={<DialogHeader title={t(confirmDelete ? 'Delete account?' : 'Edit account')}
          onOpenChange={pending ? undefined : open => { if (!open) close() }} />}
        content={<LayoutContent padding={5} isScrollable>
          {confirmDelete ? <VStack gap={4} paddingBlock={3}>
            <Text weight="semibold">{name}</Text>
            <Text color="secondary">{t('This removes the account from Peaks. Your Riot account will not be deleted.')}</Text>
          </VStack> : <VStack gap={5}>
            <VStack gap={3} align="center">
              <Button ref={avatarRef} className="pd-account-editor__avatar" variant="ghost" label={t('Choose an icon')}
                isDisabled={Boolean(pending)} onClick={openPicker}>
                <Avatar name={name} src={preview?.image} size="xl" shape="rounded" tooltip={false} />
              </Button>
              <Text className="pd-account-editor__identity" weight="semibold">{name}</Text>
            </VStack>
            {!privateMode && <TextInput label={t('Nickname')} isOptional value={nickname} autoComplete="off"
              placeholder={name.split('#')[0]} onChange={setNickname} hasClear isDisabled={Boolean(pending)}
              onEnter={() => void apply('save')} />}
            <VStack gap={2}>
              <Text id={favoriteGameLabelId} weight="semibold">{t('Favorite game')}</Text>
              <HStack role="group" aria-labelledby={favoriteGameLabelId} gap={2} wrap>
                {favoriteGameChoices.map(game => {
                  const isSelected = game === favoriteGame
                  const label = t(game === 'ask' ? 'Ask every time' : game ?? 'Use global favorite')
                  const icon = game && game !== 'ask'
                    ? <img className="pd-account-editor__favorite-logo" src={gameProfileIcon(game)} alt="" />
                    : <Icon icon={game === 'ask' ? HelpCircle : Globe} />
                  return <IconButton key={game ?? 'global'} className="pd-account-editor__favorite-game"
                    variant={isSelected ? 'primary' : 'secondary'} label={label} aria-pressed={isSelected}
                    tooltip={game === null ? t('Global favorite · {{game}}', {game: t(globalFavorite)}) : label}
                    icon={<>{icon}{isSelected && <span className="pd-account-editor__favorite-check"><Icon icon={Check} size="xsm" /></span>}</>}
                    isDisabled={Boolean(pending)} onClick={() => setFavoriteGame(game)} />
                })}
              </HStack>
              {favoriteGame === null && <Text type="supporting" color="secondary">{t('Global favorite · {{game}}', {game: t(globalFavorite)})}</Text>}
              {favoriteGame === 'ask' && <Text type="supporting" color="secondary">{t('Ask every time')}</Text>}
            </VStack>
          </VStack>}
        </LayoutContent>}
        footer={<LayoutFooter padding={5}>
          {confirmDelete ? <VStack gap={2}>
            <Button label={t('Delete account')} variant="destructive" width="100%" icon={<Icon icon={Trash2} />}
              isDisabled={Boolean(pending)} isLoading={pending === 'delete'} onClick={() => void apply('delete')} />
            <Button ref={cancelRef} label={t('Cancel')} variant="secondary" width="100%" isDisabled={Boolean(pending)}
              onClick={() => setConfirmDelete(false)} />
          </VStack> : <VStack gap={2}>
            <Button label={t('Save')} variant="primary" width="100%" isDisabled={Boolean(pending)}
              isLoading={pending === 'save'} onClick={() => void apply('save')} />
            <Button label={t('Delete account')} variant="ghost" width="100%" isDisabled={Boolean(pending)}
              onClick={() => setConfirmDelete(true)} />
          </VStack>}
        </LayoutFooter>} />
    </Dialog>
    {pickerOpen && <AccountIconPicker selection={draft} initialGame={draft?.game ?? preview?.game ?? 'VALORANT'}
      equippedIcons={account.equippedIcons} refreshingIcons={refreshingIcons} onClose={closePicker} onSelect={icon => { setDraft(icon); closePicker() }} />}
  </>
}
