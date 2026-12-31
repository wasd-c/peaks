import {accountRegionForGame} from './accountRegions'
import {t, useLocale, displayText} from './i18n'
import {useCallback, useEffect, useMemo, useReducer, useRef, useState} from 'react'
import {Layout as AntLayout} from 'antd'
import {AlertDialog, Button, Center, Heading, MotionPreference, Spinner, Text, useToast, VStack} from './ui'
import {AppNavigation, useSidebarCollapsed, type Page} from './components/AppNavigation'
import {WorkspaceBar} from './components/WorkspaceBar'
import {AddAccountDialog, ConnectDialog} from './components/Dialogs'
import {LockScreen} from './components/LockScreen'
import {OnboardingScreen} from './components/OnboardingScreen'
import {PostMatchReviewDialog} from './components/PostMatchReviewDialog'
import {ShareMatchDialog} from './components/ShareMatchDialog'
import {ReleaseNotesDialog, useReleaseNotes} from './components/ReleaseNotesDialog'
import {PlayerPrivacyProvider, usePlayerPrivacy} from './components/PlayerPrivacy'
import {AutoLockCoordinator, type AutoLockReason, pausesAutoLock} from './autoLock'
import {RESET_APPLICATION_CONFIRMATION, invoke} from './bridge'
import {
  AccountDetailScreen,
  CurrentMatchScreen,
  MatchDetailScreen,
  OverviewScreen,
  PlayerProfileScreen,
  SearchScreen,
  SettingsScreen,
  WatchlistScreen,
  type AuthenticatedView,
} from './screens'
import {persistAccountView, readAccountView} from './accountView'
import {
  clearOnboardingCompletion,
  getOnboardingStorage,
  isFirstRunPreview,
  persistOnboardingCompletion,
  readOnboardingCompletion,
  shouldShowOnboarding,
} from './onboarding'
import {mergeRiotProfile, playerIsWatched} from './playerProfiles'
import {
  clearMatchReportLoading,
  matchReportNeedsRefresh,
  resolveMatchReport,
  startMatchReportRefresh,
  type MatchSelection,
} from './matchReportRefresh'
import {
  advancePostMatchTracker,
  clearReviewedMatches,
  createPostMatchTracker,
  getReviewStorage,
  persistReviewedMatch,
  readReviewedMatches,
  type PostMatchReview,
  type PostMatchTracker,
} from './postMatch'
import type {Account, AppState, Game, Player, RiotMfaSetupResult} from './types'
import {GameChooser} from './components/GameChooser'
import {gameLaunchUpdateMessage} from './gameLaunch'
import {gameLaunchMode} from './components/GameLaunchModeButton'
import {EditAccountDialog} from './components/EditAccountDialog'
import {accountConnectionError, needsSavedRiotSession, riotSignInHint} from './accountConnection'
import {useAccountConnection} from './useAccountConnection'
import {approvedProfileAccount, profileAccount} from './accountProfile'
import {AccountScreen} from './screens/AccountScreen'
import {runningProfileGame} from './riotProfile'
import {AccountArrival} from './components/AccountArrival'
import {WorkspaceHistory} from './components/WorkspaceHistory'
import {initialWorkspaceNavigation, workspaceNavigation} from './workspaceNavigation'
import {riotMfaError} from './mfa'

export function App() {
  useLocale()
  const [state, setState] = useState<AppState | null>(null)
  const [loadError, setLoadError] = useState('')
  const previewFirstRun = typeof window !== 'undefined' && isFirstRunPreview(window.location.search)
  const [onboardingComplete, setOnboardingComplete] = useState(
    () => !previewFirstRun && readOnboardingCompletion(getOnboardingStorage()),
  )

  const load = useCallback(async () => {
    setLoadError('')
    try {
      setState(await invoke<AppState>('state'))
    } catch (error) {
      // Remove Electron's IPC wrapper so displayText can translate service errors.
      const message = error instanceof Error ? error.message.replace(/^Error invoking remote method 'peaks:invoke': (?:Error: )?/, '') : ''
      setLoadError(message || 'Peaks could not start')
    }
  }, [])

  useEffect(() => {
    void load()
  }, [load])

  const submitPin = useCallback(async (pin: string) => {
    const next = await invoke<AppState>('pin', {pin})
    setState(next)
  }, [])

  const finishOnboarding = useCallback(() => {
    persistOnboardingCompletion(getOnboardingStorage())
    setOnboardingComplete(true)
  }, [])

  const resetApplication = useCallback(async () => {
    const next = await invoke<AppState>('reset_application', {
      confirmation: RESET_APPLICATION_CONFIRMATION,
    })
    clearOnboardingCompletion(getOnboardingStorage())
    clearReviewedMatches(getReviewStorage())
    setOnboardingComplete(false)
    setState(next)
  }, [])

  if (!state) {
    return (
      <Center className="boot-screen" minHeight="100dvh" padding={6}>
        {loadError ? (
          <VStack gap={3} align="center">
            <Heading level={1}>{t("Peaks could not start")}</Heading>
            <Text color="secondary">{displayText(loadError)}</Text>
            <Button label={t("Try again")} onClick={() => void load()} variant="primary" />
          </VStack>
        ) : (
          <VStack gap={3} align="center">
            <Spinner size="md" label={t('Opening Peaks…')} />
            <Text color="secondary">{t("Opening Peaks…")}</Text>
          </VStack>
        )}
      </Center>
    )
  }

  if (shouldShowOnboarding(state.hasPasscode, onboardingComplete)) {
    return (
      <OnboardingScreen
        onGetStarted={finishOnboarding}
        reduceMotion={state.settings.reduceMotion}
      />
    )
  }

  if (state.locked || !state.hasPasscode) {
    return (
      <LockScreen
        mode={state.pinMode}
        onReset={resetApplication}
        onSubmit={submitPin}
        reduceMotion={state.settings.reduceMotion}
      />
    )
  }

  return (
    <PlayerPrivacyProvider state={state}>
      <MotionPreference reduce={state.settings.reduceMotion}><AuthenticatedApp state={state} setState={setState} /></MotionPreference>
    </PlayerPrivacyProvider>
  )
}

interface AuthenticatedAppProps {
  state: AppState
  setState: (state: AppState) => void
}

function AuthenticatedApp({state, setState}: AuthenticatedAppProps) {
  const release = useReleaseNotes()
  useLocale()
  const [page, setPage] = useState<Page>('overview')
  const [profileAccountId, setProfileAccountId] = useState<string | null>(null)
  const [accountArrival, setAccountArrival] = useState(0)
  const seenActiveAccount = useRef<string | null>(null)
  const awaitingActiveAccount = useRef<{id: string; until: number} | null>(null)
  const [view, setStoredView] = useState<AuthenticatedView>(() => readAccountView())
  const setView = useCallback((next: AuthenticatedView) => {
    setStoredView(next)
    persistAccountView(next)
  }, [])
  const [selectedAccountId, setSelectedAccountId] = useState<string | null>(null)
  const [navigation, navigate] = useReducer(workspaceNavigation, initialWorkspaceNavigation)
  const activeRoute = navigation.routes.at(-1)
  const selectedMatch = activeRoute?.kind === 'match' ? activeRoute.selection : null
  const selectedPlayer = activeRoute?.kind === 'player' ? activeRoute.player : null
  const setSelectedMatch = useCallback((selection: MatchSelection | null) => navigate(selection ? {type: 'match', selection} : {type: 'back'}), [])
  const setSelectedPlayer = useCallback((player: Player | null) => navigate(player ? {type: 'player', player} : {type: 'back'}), [])
  const openAccountProfile = useCallback((account: Account, fromClient = false) => {
    if (!fromClient) awaitingActiveAccount.current = {id: account.id, until: Date.now() + 60_000}
    setProfileAccountId(account.id)
    setSelectedAccountId(null)
    navigate({type: 'reset'})
    setPage('account')
    setAccountArrival(previous => previous + 1)
  }, [])
  useEffect(() => {
    const active = profileAccount(state, state.activeAccountId)
    const awaiting = awaitingActiveAccount.current
    if (!active && state.riotClient.sessionState === 'signed_out' && (!awaiting || Date.now() >= awaiting.until)) {
      seenActiveAccount.current = null
      awaitingActiveAccount.current = null
      setProfileAccountId(null)
      if (page === 'account') {
        setSelectedAccountId(null)
        navigate({type: 'reset'})
        setPage('overview')
      }
      return
    }
    if (active && awaiting) {
      if (active.id === awaiting.id || Date.now() < awaiting.until) {
        seenActiveAccount.current = active.id
        if (active.id === awaiting.id) awaitingActiveAccount.current = null
        return
      }
      awaitingActiveAccount.current = null
    }
    // An unavailable poll is not proof of a different identity. Never steal
    // navigation again when the same lockfile account becomes readable.
    if (active && active.id !== seenActiveAccount.current) {
      seenActiveAccount.current = active.id
      openAccountProfile(active, true)
    }
  }, [state, openAccountProfile, page])
  const currentProfile = profileAccount(state, profileAccountId)
  const [isSidebarCollapsed, setSidebarCollapsed] = useSidebarCollapsed()
  const [editingAccountId, setEditingAccountId] = useState<string | null>(null)
  const [signingOutAccountId, setSigningOutAccountId] = useState<string | null>(null)
  const [isAddOpen, setAddOpen] = useState(false)
  const [connectAccountId, setConnectAccountId] = useState<string | null>(null)
  const [postMatchReviews, setPostMatchReviews] = useState<PostMatchReview[]>([])
  const [sharedReviewKey, setSharedReviewKey] = useState<string | null>(null)
  const postMatchTracker = useRef<PostMatchTracker | null>(null)
  const activityPending = useRef(false)
  const autoLockCoordinator = useRef<AutoLockCoordinator | null>(null)
  const settingsRef = useRef(state.settings)

  const getAutoLockCoordinator = useCallback(() => {
    if (!autoLockCoordinator.current) {
      autoLockCoordinator.current = new AutoLockCoordinator(Date.now())
    }
    return autoLockCoordinator.current
  }, [])

  const requestLock = useCallback(async (reason: AutoLockReason) => {
    const coordinator = getAutoLockCoordinator()
    if (!coordinator.tryBeginLock(reason, settingsRef.current, Date.now())) return

    try {
      setState(await invoke<AppState>('lock'))
    } catch (error) {
      coordinator.releaseFailedLock(Date.now())
      throw error
    }
  }, [getAutoLockCoordinator, setState])

  const runWithAutoLockPaused = useCallback(async <Result,>(
    operation: () => Promise<Result>,
  ): Promise<Result> => {
    const resume = getAutoLockCoordinator().pause()
    try {
      return await operation()
    } finally {
      resume(Date.now())
    }
  }, [getAutoLockCoordinator])

  useEffect(() => {
    settingsRef.current = state.settings
  }, [state.settings])

  useEffect(() => {
    const tracker = postMatchTracker.current
      ?? createPostMatchTracker(readReviewedMatches(getReviewStorage()))
    const next = advancePostMatchTracker(tracker, state, Date.now())
    postMatchTracker.current = next.tracker
    setPostMatchReviews(previous => {
      const retained = previous.filter(review => state.accounts.some(account => (
        account.id === review.account.id && account.owned !== false
      )))
      return retained.length === previous.length && !next.reviews.length
        ? previous : [...retained, ...next.reviews]
    })
  }, [state])

  useEffect(() => {
    let cancelled = false
    const refreshActivity = async () => {
      const coordinator = getAutoLockCoordinator()
      if (activityPending.current || coordinator.isPaused || coordinator.hasLockPending) return
      activityPending.current = true
      try {
        const next = await invoke<AppState>('activity')
        if (!cancelled && !coordinator.isPaused && !coordinator.hasLockPending) setState(next)
      } catch {
        // Backend diagnostics record the safe stage. Keep the last usable UI
        // snapshot and try again on the next bounded interval.
      } finally {
        activityPending.current = false
      }
    }
    void refreshActivity()
    const interval = window.setInterval(() => void refreshActivity(), 15_000)
    return () => {
      cancelled = true
      window.clearInterval(interval)
    }
  }, [getAutoLockCoordinator, setState])

  useEffect(() => {
    const coordinator = getAutoLockCoordinator()
    const recordActivity = () => coordinator.recordActivity(Date.now())
    const activityEvents = ['keydown', 'pointerdown', 'pointermove', 'touchstart', 'wheel'] as const

    for (const eventName of activityEvents) {
      window.addEventListener(eventName, recordActivity, {passive: true})
    }

    const interval = window.setInterval(() => {
      void requestLock('inactivity').catch(() => undefined)
    }, 1_000)

    return () => {
      for (const eventName of activityEvents) {
        window.removeEventListener(eventName, recordActivity)
      }
      window.clearInterval(interval)
    }
  }, [getAutoLockCoordinator, requestLock])

  const selectedAccount = useMemo(
    () => state.accounts.find(account => account.id === selectedAccountId) ?? null,
    [selectedAccountId, state.accounts],
  )
  const connectAccount = useMemo(
    () => state.accounts.find(account => account.id === connectAccountId) ?? null,
    [connectAccountId, state.accounts],
  )
  const queuedReview = postMatchReviews.find(review => state.accounts.some(account => (
    account.id === review.account.id && account.owned !== false
  )))
  const latestReviewMatch = queuedReview && state.accounts.find(account => account.id === queuedReview.account.id)
    ?.matches?.find(match => match.id === queuedReview.match.id && match.game === queuedReview.match.game)
  const postMatchReview = queuedReview && latestReviewMatch && (latestReviewMatch.roundTimeline?.length
    || (queuedReview.match.enrichmentPending && !latestReviewMatch.enrichmentPending))
    ? {...queuedReview, match: latestReviewMatch} : queuedReview
  const isShareMatchOpen = Boolean(postMatchReview && sharedReviewKey === postMatchReview.key)
  const canShowPostMatch = !isAddOpen && !connectAccount && !release.pending

  const dismissPostMatch = () => {
    if (postMatchReview) persistReviewedMatch(getReviewStorage(), postMatchReview.key)
    setSharedReviewKey(null)
    setPostMatchReviews(previous => previous.filter(review => review.key !== postMatchReview?.key))
  }

  const changePage = (next: Page) => {
    setSelectedAccountId(null)
    navigate({type: 'reset'})
    setPage(next)
  }

  return (
    <AntLayout className={state.settings.reduceMotion ? 'peaks-app reduce-motion' : 'peaks-app'} style={{height: '100vh'}}>
      <AntLayout hasSider style={{flex: 1, minHeight: 0}}>
        <AntLayout.Sider width={isSidebarCollapsed ? 'var(--peaks-sidebar-width)' : 'var(--peaks-sidebar-width-expanded)'} className="peaks-sider">
        <AppNavigation
          profileAccount={currentProfile}
          isCollapsed={isSidebarCollapsed}
          onCollapsedChange={setSidebarCollapsed}
          onEditAccount={account => setEditingAccountId(account.id)}
          onSignOutAccount={account => setSigningOutAccountId(account.id)}
          page={page}
          state={state}
          onLock={() => void requestLock('manual').catch(() => undefined)}
          onPage={changePage}
        />
        </AntLayout.Sider>
        <AntLayout style={{minWidth: 0}}>
        <WorkspaceBar state={state} onStateChange={setState} onPage={changePage} onAdd={() => setAddOpen(true)} onLock={() => void requestLock('manual').catch(() => undefined)} onSelect={account => {
        setPage('overview')
        navigate({type: 'reset'})
        setSelectedAccountId(account.id)
      }} />
        <AntLayout.Content className="peaks-content">
      <Workspace
        profileAccount={currentProfile}
        installedVersion={release.currentVersion}
        accountArrival={accountArrival}
        detailPath={navigation.routes.map(route => route.key)}
        onOpenAccountProfile={openAccountProfile}
        connectAccount={connectAccount}
        isAddOpen={isAddOpen}
        onAddOpen={setAddOpen}
        onClearAccount={() => {
          navigate({type: 'reset'})
          setSelectedAccountId(null)
        }}
        onConnectAccount={setConnectAccountId}
        onRequestLock={() => requestLock('manual')}
        onSelectAccount={account => {
          navigate({type: 'reset'})
          setSelectedAccountId(account.id)
        }}
        onSelectMatch={setSelectedMatch}
        onSelectPlayer={setSelectedPlayer}
        page={page}
        selectedAccount={selectedAccount}
        selectedMatch={selectedMatch}
        selectedPlayer={selectedPlayer}
        setState={setState}
        state={state}
        runWithAutoLockPaused={runWithAutoLockPaused}
        view={view}
        onView={setView}
        editingAccountId={editingAccountId}
        onEditAccount={setEditingAccountId}
        signingOutAccountId={signingOutAccountId}
        onSignOutAccount={setSigningOutAccountId}
      />
        </AntLayout.Content>
        </AntLayout>
      </AntLayout>
      <ReleaseNotesDialog isOpen={release.pending && !isAddOpen && !connectAccount} onClose={() => { void release.dismiss() }}
        currentVersion={release.currentVersion} busy={release.busy} error={release.error} />
      {postMatchReview ? (
        <>
          <PostMatchReviewDialog
            isOpen={canShowPostMatch && !isShareMatchOpen}
            onDismiss={dismissPostMatch}
            onOpenReport={() => {
              navigate({type: 'reset'})
              setSelectedAccountId(null)
              setSelectedMatch({match: postMatchReview.match, region: accountRegionForGame(postMatchReview.account, postMatchReview.match.game), accountId: postMatchReview.account.id})
              dismissPostMatch()
            }}
            onShare={() => setSharedReviewKey(postMatchReview.key)}
            review={postMatchReview}
          />
          <ShareMatchDialog
            account={postMatchReview.account}
            isOpen={canShowPostMatch && isShareMatchOpen}
            match={postMatchReview.match}
            onOpenChange={open => setSharedReviewKey(open ? postMatchReview.key : null)}
          />
        </>
      ) : null}
    </AntLayout>
  )
}

interface WorkspaceProps {
  profileAccount?: Account
  installedVersion: string
  accountArrival: number
  detailPath: string[]
  onOpenAccountProfile: (account: Account) => void
  connectAccount: Account | null
  isAddOpen: boolean
  onAddOpen: (isOpen: boolean) => void
  onClearAccount: () => void
  onConnectAccount: (accountId: string | null) => void
  onRequestLock: () => Promise<void>
  onSelectAccount: (account: Account) => void
  onSelectMatch: (selection: MatchSelection | null) => void
  onSelectPlayer: (player: Player | null) => void
  page: Page
  selectedAccount: Account | null
  selectedMatch: MatchSelection | null
  selectedPlayer: Player | null
  setState: (state: AppState) => void
  state: AppState
  runWithAutoLockPaused: <Result>(operation: () => Promise<Result>) => Promise<Result>
  view: AuthenticatedView
  onView: (view: AuthenticatedView) => void
  editingAccountId: string | null
  onEditAccount: (accountId: string | null) => void
  signingOutAccountId: string | null
  onSignOutAccount: (accountId: string | null) => void
}

function Workspace({
  profileAccount: currentProfile,
  installedVersion,
  accountArrival,
  detailPath,
  onOpenAccountProfile,
  connectAccount,
  isAddOpen,
  onAddOpen,
  onClearAccount,
  onConnectAccount,
  onRequestLock,
  onSelectAccount,
  onSelectMatch,
  onSelectPlayer,
  page,
  selectedAccount,
  selectedMatch,
  selectedPlayer,
  setState,
  state,
  runWithAutoLockPaused,
  view,
  onView,
  editingAccountId,
  onEditAccount: setEditingAccountId,
  signingOutAccountId,
  onSignOutAccount: setSigningOutAccountId,
}: WorkspaceProps) {
  useLocale()
  const showToast = useToast()
  const {redact, displayName} = usePlayerPrivacy()
  const updateGame = state.gameLaunchUpdate?.game
  const updatePhase = state.gameLaunchUpdate?.phase
  useEffect(() => {
    if (!updateGame || !updatePhase) return
    showToast({body: gameLaunchUpdateMessage({game: updateGame, phase: updatePhase}),
      type: updatePhase === 'failed' || updatePhase === 'reconnect' ? 'error' : 'info',
      isAutoHide: true, uniqueID: 'riot-game-update'})
  }, [showToast, updateGame, updatePhase])
  const editingAccount = state.accounts.find(account => account.id === editingAccountId)
  const signingOutAccount = state.accounts.find(account => account.id === signingOutAccountId)
  const [isSigningOut, setSigningOut] = useState(false)
  // Set when the backend finds a game open outside a live match (e.g. in its menus).
  const [mustCloseGame, setMustCloseGame] = useState(false)
  const closesGame = state.gameDetected || mustCloseGame
  const closeSignOut = () => { setSigningOutAccountId(null); setMustCloseGame(false) }
  const [mfaAccountId, setMfaAccountId] = useState<string | null>(null)
  const [stoppedReport, setStoppedReport] = useState<string | null>(null)
  const [profileLookup, setProfileLookup] = useState<{riotId: string; players: Player[]; loading: boolean} | null>(null)
  const [profileRevision, setProfileRevision] = useState(0)
  const profileRiotId = selectedPlayer?.riotId
  useEffect(() => {
    if (!profileRiotId) return
    let cancelled = false
    setProfileLookup({riotId: profileRiotId, players: [], loading: true})
    // The existing keyless lookup uses connected Riot clients when available.
    // Bind the response to this identity so a late response cannot replace
    // another player's profile, or return after the workspace locks.
    void invoke<Player[]>('search', {query: profileRiotId}).then(players => {
      if (!cancelled) setProfileLookup({riotId: profileRiotId, players, loading: false})
    }).catch(() => {
      if (!cancelled) setProfileLookup({riotId: profileRiotId, players: [], loading: false})
    })
    return () => { cancelled = true }
  }, [profileRiotId, profileRevision])
  const lookup = profileLookup?.riotId === profileRiotId ? profileLookup : null
  const riotProfile = selectedPlayer ? mergeRiotProfile(selectedPlayer, state.accounts, state.followed, lookup?.players) : null

  /** Runs a backend command and applies its state; resolves to that state, if any. */
  const runAction = useCallback(async (
    command: string,
    payload: unknown = {},
    propagateError = false,
    quiet = false,
  ): Promise<AppState | undefined> => {
    const execute = async (): Promise<AppState | undefined> => {
      try {
        if (command === 'lock') {
          await onRequestLock()
          return undefined
        }

        const next = await invoke<AppState>(command, payload)
        setState(next)
        const approved = approvedProfileAccount(command, next)
        if (approved) onOpenAccountProfile(approved)
        const successMessages: Record<string, string> = {
          add_account: 'Account added',
          api_key: 'API key saved',
          change_pin: 'Security code changed. Your accounts are preserved.',
          copy_totp: 'Code copied · clipboard clears automatically',
          import_session: 'Riot account connected',
          remove_account: 'Account and its local data deleted',
          refresh: 'Local intelligence refreshed',
        }
        const successMessage = next.addAccountSourceRequired ? undefined : next.operationNotice ?? successMessages[command]
        if (next.operationWarning) {
          showToast({body: redact(displayText(next.operationWarning)), type: 'info', uniqueID: 'game-launch-warning'})
        } else if (successMessage && !quiet) {
          showToast({
            body: redact(displayText(successMessage)),
            type: next.operationNotice ? 'info' : undefined,
            uniqueID: command,
          })
        }
        return next
      } catch (error) {
        if (command === 'change_pin') {
          // A failed vault write may lock the service; mirror that state.
          setState(await invoke<AppState>('state'))
        }
        const hint = command === 'connect_riot_client' || command === 'connect_riot_qr_image'
          ? riotSignInHint(error) : undefined
        const message = redact(displayText(hint ?? (error instanceof Error ? error.message : 'That action could not be completed')))
        if (!quiet && !/Connection cancelled/i.test(message)) showToast({body: message, type: 'error', isAutoHide: true, uniqueID: `error-${command}`})
        if (propagateError) {
          throw error instanceof Error ? error : new Error(message)
        }
        return undefined
      }
    }

    return pausesAutoLock(command) ? runWithAutoLockPaused(execute) : execute()
  }, [onRequestLock, onOpenAccountProfile, redact, runWithAutoLockPaused, setState, showToast])
  const action = useCallback(async (...args: Parameters<typeof runAction>) => { await runAction(...args) }, [runAction])

  const launchChoice = useRef(new Map<string, Game>())
  const [gameChoice, setGameChoice] = useState<{accountId: string; launchOnly: boolean} | null>(null)
  const {connection, connect, cancel: cancelAccountConnection} = useAccountConnection({
    approve: accountId => {
      const game = launchChoice.current.get(accountId)
      launchChoice.current.delete(accountId)
      return action('connect_riot_client', game ? {accountId, game} : {accountId}, true, true)
    },
    onError: error => showToast({body: t(accountConnectionError(error)), type: 'error', uniqueID: 'account-connection', isAutoHide: true}),
  })

  const launchActiveGame = (accountId: string, game?: Game) =>
    action('launch_favorite_game', {accountId, ...(game ? {game} : {})})

  const connectWithGame = (accountId: string, game?: Game | null) => {
    launchChoice.current.clear()
    if (game) launchChoice.current.set(accountId, game)
    void connect(accountId)
  }
  // Taskbar shortcuts sign in directly, in the background: there is no window to ask for a game.
  const knownAccounts = useRef(state.accounts)
  useEffect(() => { knownAccounts.current = state.accounts }, [state.accounts])
  useEffect(() => window.peaks?.onConnectAccount?.(accountId => {
    if (knownAccounts.current.some(account => account.id === accountId && account.canConnectQr)) void connect(accountId)
  }), [connect])

  const profileId = currentProfile?.id
  const [profileLoading, setProfileLoading] = useState(false)
  const loadedProfileMatches = currentProfile?.matches ?? []
  const profilePending = !loadedProfileMatches.length || loadedProfileMatches.some(match => match.enrichmentPending)
  const profileRefresh = useRef({action, pending: profilePending})
  useEffect(() => { profileRefresh.current = {action, pending: profilePending} }, [action, profilePending])
  useEffect(() => {
    if (page !== 'account' || !profileId) return
    // The backend bounds detail requests and caches completed rows. Continue
    // loading a partial page without blocking the initial account arrival.
    let cancelled = false
    let timer: number | undefined
    let attempts = 0
    const refresh = async () => {
      setProfileLoading(true)
      await profileRefresh.current.action('refresh', {accountId: profileId, background: true}, false, true)
      if (!cancelled && ++attempts < 3 && profileRefresh.current.pending) {
        timer = window.setTimeout(() => { void refresh() }, 15_000)
      } else if (!cancelled) setProfileLoading(false)
    }
    void refresh()
    return () => { cancelled = true; window.clearTimeout(timer) }
  }, [page, profileId])

  const enableRiotMfa = (account: Account, useBrowser: boolean): Promise<RiotMfaSetupResult> =>
    runWithAutoLockPaused(async () => {
      try {
        const result = await invoke<RiotMfaSetupResult>('enable_riot_mfa', {accountId: account.id, useBrowser})
        if ('nextStep' in result) return result
        setState(result.state)
        if (!result.seedSaved) throw new Error('MFA setup did not complete')
        if (result.verified && !result.warning) {
          showToast({
            body: t('MFA enabled. Copy a code from the account actions menu.'),
            isAutoHide: true,
            uniqueID: `mfa-${account.id}`,
          })
        }
        return result
      } catch (error) {
        throw new Error(t(riotMfaError(error)), {cause: error})
      }
    })

  const report = selectedMatch
    ? resolveMatchReport(selectedMatch, state.accounts, state.followed, selectedAccount?.id)
    : undefined
  const reportId = selectedPlayer ? undefined : selectedMatch?.match.id
  const reportAccountId = report?.account?.id
  const reportKey = reportId && reportAccountId ? `${reportAccountId}:${reportId}` : null
  const reportPending = Boolean(report && matchReportNeedsRefresh(report.match))
  const reportRefreshState = useRef({action, pending: reportPending})
  useEffect(() => {
    reportRefreshState.current = {action, pending: reportPending}
  }, [action, reportPending])
  useEffect(() => {
    setStoppedReport(null)
    if (!reportId || !reportAccountId || !reportKey) return
    return startMatchReportRefresh({
      refresh: () => reportRefreshState.current.action('refresh', {accountId: reportAccountId, priorityMatchId: reportId}, true, true),
      isPending: () => reportRefreshState.current.pending,
      onStopped: () => setStoppedReport(reportKey),
    })
  }, [reportAccountId, reportId, reportKey])
  const reportMatch = report && (!reportKey || stoppedReport === reportKey)
    ? clearMatchReportLoading(report.match)
    : report?.match

  const screen = riotProfile ? (
    <PlayerProfileScreen
      key={riotProfile.riotId}
      watched={playerIsWatched(riotProfile, state.followed)}
      isLoading={Boolean(profileRiotId) && (lookup?.loading ?? true)}
      onBack={() => onSelectPlayer(null)}
      onRefresh={async () => { setProfileRevision(value => value + 1) }}
      onSelectMatch={match => {
        onSelectMatch({match, region: accountRegionForGame({...riotProfile, ranks: riotProfile.ranks ?? []}, match.game), source: 'player-profile'})
      }}
      onToggleWatchlist={() => action('toggle_watchlist', {player: riotProfile})}
      player={riotProfile}
    />
  ) : selectedMatch ? (
    <MatchDetailScreen
      match={reportMatch ?? selectedMatch.match}
      onBack={() => onSelectMatch(null)}
      onSelectPlayer={onSelectPlayer}
      region={selectedMatch.region}
    />
  ) : selectedAccount ? (
    <AccountDetailScreen
      account={selectedAccount}
      onBack={onClearAccount}
      onConnect={() => onConnectAccount(selectedAccount.id)}
      onOpenRiotAccount={async () => {
        if (!window.peaks) {
          window.open('https://account.riotgames.com/', '_blank', 'noopener,noreferrer')
          showToast({body: t('Saved Riot sessions are available in the desktop app.'), type: 'info', uniqueID: 'riot-account-browser'})
          return
        }
        try {
          const result = await invoke<{signInRequired: boolean}>('open_riot_account', {accountId: selectedAccount.id})
          if (result.signInRequired) showToast({body: t('Riot needs a fresh sign-in for the account website. Continue in the browser.'), type: 'info', uniqueID: 'riot-account-browser'})
        }
        catch { showToast({body: t('Could not open your Riot account in the browser'), type: 'error', uniqueID: 'riot-account-browser'}) }
      }}
      onSetupMfa={() => {
        setMfaAccountId(selectedAccount.id)
        onConnectAccount(selectedAccount.id)
      }}
      onCopy={() => action('copy_totp', {accountId: selectedAccount.id})}
      onDelete={async () => {
        await action('remove_account', {accountId: selectedAccount.id}, true)
        onClearAccount()
      }}
      onRefresh={() => action('refresh', {accountId: selectedAccount.id})}
      onPasteQr={payload => action(
        'connect_riot_qr_image',
        {accountId: selectedAccount.id, ...payload},
        true,
      )}
      onSelectMatch={match => onSelectMatch({match, region: accountRegionForGame(selectedAccount, match.game), accountId: selectedAccount.id})}
      onOpenProfile={() => onOpenAccountProfile(selectedAccount)}
    />
  ) : page === 'account' ? (
    <AccountScreen key={currentProfile?.id ?? 'empty'} account={currentProfile}
      isSynchronizing={profileLoading}
      isActive={Boolean(currentProfile && state.activeAccountId === currentProfile.id)}
      globalFavoriteGame={state.settings.favoriteGame}
      // Signed in and playing: open on that game's profile instead of the Riot overview.
      initialGame={currentProfile && state.activeAccountId === currentProfile.id ? runningProfileGame(state.riotClient.game) : undefined}
      onRefresh={() => action('refresh', {accountId: currentProfile?.id}, true)}
      onSelectMatch={match => onSelectMatch({match, region: currentProfile ? accountRegionForGame(currentProfile, match.game) : '', accountId: currentProfile?.id})}
      onManage={() => { if (currentProfile) onSelectAccount(currentProfile) }}
      onAdd={() => onAddOpen(true)} />
  ) : page === 'overview' ? (
    <OverviewScreen
      onAdd={() => onAddOpen(true)}
      onSelect={onSelectAccount}
      onUse={account => {
        const mode = gameLaunchMode(state, account)
        if (account.id === state.activeAccountId) {
          if (mode === 'favorite') void launchActiveGame(account.id)
          else setGameChoice({accountId: account.id, launchOnly: true})
        } else if (needsSavedRiotSession(account, false)) onConnectAccount(account.id)
        else if (mode === 'ask') setGameChoice({accountId: account.id, launchOnly: false})
        else connectWithGame(account.id)
      }}
      onCancel={() => { void cancelAccountConnection() }}
      onEdit={account => setEditingAccountId(account.id)}
      onSignOut={account => setSigningOutAccountId(account.id)}
      connection={connection}
      onView={onView}
      state={state}
      view={view}
    />
  ) : page === 'search' ? (
    <SearchScreen action={action} invoke={invoke} onSelectPlayer={onSelectPlayer} state={state} />
  ) : page === 'watchlist' ? (
    <WatchlistScreen action={action} onSelectPlayer={onSelectPlayer} state={state} />
  ) : page === 'current' ? (
    <CurrentMatchScreen onSelectPlayer={onSelectPlayer} state={state} onStateChange={setState} />
  ) : (
    <SettingsScreen action={action} state={state} installedVersion={installedVersion} />
  )

  return (
    <>
      <AccountArrival arrival={accountArrival}><WorkspaceHistory path={[
        selectedAccount ? `account-detail:${selectedAccount.id}` : page === 'account' ? `account:${currentProfile?.id ?? 'empty'}` : page,
        ...detailPath,
      ]}>{screen}</WorkspaceHistory></AccountArrival>

      <GameChooser isOpen={Boolean(gameChoice)} canSkip={!gameChoice?.launchOnly} onChoose={game => {
        setGameChoice(null)
        if (!gameChoice) return
        const {accountId, launchOnly} = gameChoice
        if (launchOnly || accountId === state.activeAccountId) {
          if (game) void launchActiveGame(accountId, game)
        } else connectWithGame(accountId, game)
      }} onCancel={() => setGameChoice(null)} />
      <AddAccountDialog
        isOpen={isAddOpen}
        onOpenChange={onAddOpen}
        onConnect={async source => {
          const result = await runAction('add_account', {source}, true)
          return result?.addAccountSourceRequired ? 'choose' : 'complete'
        }}
        onCancel={async () => { await invoke('cancel_connection') }}
      />
      {editingAccount && <EditAccountDialog key={editingAccount.id} account={editingAccount} globalFavorite={state.settings.favoriteGame}
        onClose={() => setEditingAccountId(null)}
        onRefreshIcons={() => action('refresh_equipped_icons', {accountId: editingAccount.id}, false, true)}
        onSave={async preferences => { await action('set_account_icon', {accountId: editingAccount.id, ...preferences}, true) }}
        onDelete={async () => { await action('remove_account', {accountId: editingAccount.id}, true) }} />}
      <AlertDialog isOpen={Boolean(signingOutAccount)} onOpenChange={isOpen => { if (!isOpen && !isSigningOut) closeSignOut() }}
        title={t('Sign out of Riot?')}
        description={t('{{name}} will be signed out of Riot Client. Connect it again from Accounts when you want to play.', {name: signingOutAccount ? displayName(signingOutAccount.riotId) : ''})}
        warning={closesGame ? t('Important: you seem to be in a game. Signing out will close it.') : undefined}
        cancelLabel={t('Cancel')} actionLabel={closesGame ? t('Close game and sign out') : t('Sign out')}
        actionVariant={closesGame ? 'destructive' : 'primary'} isActionLoading={isSigningOut}
        onAction={async () => {
          if (!signingOutAccount) return
          setSigningOut(true)
          let keepOpen = false
          try {
            const next = await runAction('sign_out_riot', {accountId: signingOutAccount.id, closeGame: closesGame})
            // A game is open (even in its menus): ask again, now to close it.
            keepOpen = next?.confirmationRequired === 'close_game' && !closesGame
            if (keepOpen) setMustCloseGame(true)
          } finally {
            setSigningOut(false)
            if (!keepOpen) closeSignOut()
          }
        }} />
      <ConnectDialog
        account={connectAccount}
        isOpen={Boolean(connectAccount)}
        mfaOnly={Boolean(connectAccount && connectAccount.id === mfaAccountId)}
        onConnectQr={account => action('connect_riot_client', {accountId: account.id}, true)}
        onCopyTotp={account => action('copy_totp', {accountId: account.id})}
        onAction={(command, account) => action(command, {accountId: account.id, forceSignIn: true}, true)}
        onCancel={async () => { await invoke('cancel_connection') }}
        onEnableMfa={enableRiotMfa}
        onOpenChange={isOpen => {
          if (isOpen) return
          setMfaAccountId(null)
          onConnectAccount(null)
        }}
      />
    </>
  )
}
