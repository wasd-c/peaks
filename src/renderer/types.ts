export type Game = 'League of Legends' | 'VALORANT' | 'Teamfight Tactics'
export type AccountFavoriteGame = Game | 'ask'

export interface Rank {
  game: Game
  tier: string
  division?: string
  rating?: number
  icon?: string
  peakTier?: string
  peakDivision?: string
  peakRating?: number
  peakSeason?: string
}

export interface PlayerStats {
  kills?: number
  deaths?: number
  assists?: number
  combatScore?: number
  roundsPlayed?: number
  headshots?: number
  bodyshots?: number
  legshots?: number
  damage?: number
  gold?: number
  minions?: number
  vision?: number
  level?: number
  placement?: number
  playersEliminated?: number
  /** Current tactician HP supplied by a live TFT source; never a postgame value. */
  health?: number
  /** Periodic TFT snapshot, never a final placement while the match is active. */
  standing?: number
  boardUnits?: number
  augmentCount?: number
  /** Source snapshot Unix time in seconds; does not imply frame-by-frame updates. */
  observedAt?: number
  /** Bounded recent history; these fields never imply lifetime coverage. */
  matchesPlayed?: number
  wins?: number
  scope?: 'recent'
  source?: 'authenticated-client-history'
  /** Newest-first per-game evidence; aggregates alone cannot prove a streak. */
  recentKda?: Array<{kills: number; deaths: number}>
  /** Actual weapon kill counts from detailed match events. */
  weaponUsage?: Array<{weapon: string; kills: number}>
  /** Each entry is the player's elimination count in one recorded round. */
  roundKills?: number[]
  /** Complete event rounds, excluding explicit event-empty surrender awards. */
  roundsAnalyzed?: number
  impactRounds?: number
  kastRounds?: number
  damageReceived?: number
  firstKills?: number
  firstDeaths?: number
  flawlessRounds?: number
  aces?: number
}

export interface TftComposition {
  setNumber?: number
  setVariant?: string
  units?: Array<{id: string; stars: number; items?: string[]}>
  traits?: Array<{id: string; count: number; tier: number}>
  augments?: string[]
}

export interface MatchPlayer {
  composition?: TftComposition
  name: string
  riotId?: string
  region?: string
  rank?: string
  rankTier?: number
  currentRank?: string
  currentRankTier?: number
  peakRank?: string
  peakRankTier?: number
  peakRankSeason?: string
  accountLevel?: number
  /** Presentation-only grouping key, never the raw Riot party identifier. */
  partyId?: string
  /** Only supplied when the connected client exposes the lobby state. */
  ready?: boolean
  leader?: boolean
  role?: string
  agent?: string
  score?: string
  stats?: PlayerStats
  /** Historical totals, kept separate from this match's evidence. */
  overallStats?: PlayerStats
  /** True only while the backend is fetching eligible player statistics. */
  statsLoading?: boolean
  self?: boolean
  hidden?: boolean
}

export interface MatchTeam {
  name: string
  /** Verified Double Up pair, or players whose pairing is not exposed. */
  grouping?: 'duo' | 'unassigned'
  score?: number | string | null
  won?: boolean | null
  players: MatchPlayer[]
}

export type ValorantRoundEvent = 'kill' | 'headshot' | 'plant' | 'defuse'

export interface ValorantRound {
  won: boolean | null
  events: ValorantRoundEvent[]
}

export interface Match {
  id?: string
  game: Game
  result: string
  mode?: string
  map?: string
  agent?: string
  score?: string
  playedAt?: string
  /** Actual match start time (Unix milliseconds), used for cross-game ordering. */
  playedAtTimestamp?: number
  duration?: string
  durationSeconds?: number
  season?: string
  delta?: string
  performance?: string
  positive?: boolean
  freeForAll?: boolean
  teamMode?: 'duos'
  enrichmentPending?: boolean
  /** Chronological, relative to the account player for this completed report. */
  roundTimeline?: ValorantRound[]
  teams?: MatchTeam[]
}

export interface PlayerContext {
  label: string
  matchId?: string
  map?: string
  result?: string
  team?: string
  character?: string
  score?: string
  stats?: PlayerStats
}

export interface Player {
  id: string
  riotId: string
  region: string
  currentRank?: string
  peakRank?: string
  game?: Game
  games?: Game[]
  followed?: boolean
  lastGame?: string
  lastUpdated?: string
  initials?: string
  level?: number
  leagueLevel?: number
  valorantLevel?: number
  leagueRegion?: string | null
  valorantRegion?: string | null
  valorantAct?: string
  equippedIcons?: EquippedAccountIcons
  ranks?: Rank[]
  peakRanks?: Rank[]
  matches?: Match[]
  context?: PlayerContext
  activity?: ProfileActivity
  cachedAt?: number
}

export interface AccountIconSelection {
  game: 'VALORANT' | 'League of Legends'
  characterId: string
}

export interface EquippedAccountIcons {
  league?: number
  valorant?: string
}

export interface Account {
  id: string
  riotId: string
  /** Legacy League/TFT route. Prefer the explicit game regions for display. */
  region: string
  leagueRegion?: string | null
  valorantRegion?: string | null
  level?: number
  valorantLevel?: number
  leagueLevel?: number
  valorantAct?: string
  avatar?: string
  accountIcon?: AccountIconSelection
  equippedIcons?: EquippedAccountIcons
  nickname?: string
  favoriteGame?: AccountFavoriteGame
  /** Last observed Riot connection, in Unix milliseconds. Never a stats refresh. */
  lastConnectedAt?: number | null
  ranks: Rank[]
  peakRanks?: Rank[]
  matches?: Match[]
  hasTotp?: boolean
  connected?: boolean
  canConnectQr?: boolean
  canSaveRiotSession?: boolean
  localOnly?: boolean
  canSetupMfa?: boolean
  owned?: boolean
  initials?: string
  lastUpdated?: string
}

export interface ProfileActivity {
  matches: Match[]
  matchBatchSize?: number
  totalStoredMatches?: number
  historyLimit?: number
  connectionDays: string[]
  identities: Array<{riotId: string; observedAt: number}>
  ranks: Array<Rank & {observedAt: number}>
}

export type SessionPhase = 'lobby' | 'matchmaking' | 'readycheck' | 'pregame' | 'live'

export interface CurrentMatch {
  freeForAll?: boolean
  teamMode?: 'duos'
  queue?: string
  modeId?: string
  /** Authenticated party membership, independent of team size. */
  partySize?: number
  partyMax?: number
  id?: string
  phase?: SessionPhase
  accountId?: string
  isStale?: boolean
  game?: Game
  map?: string
  mode?: string
  elapsed?: string
  status?: string
  streamerMode?: boolean
  privacyNote?: string
  artwork?: string
  teams?: MatchTeam[]
}

export type GameLaunchMode = 'favorite' | 'ask' | 'off'

export interface Settings {
  autoLockMinutes: number
  favoriteGame?: Game
  autoLaunchFavoriteGame?: boolean
  /** What happens to games when an account is used: launch the favorite, ask which one, or none. */
  gameLaunchMode?: GameLaunchMode
  streamerMode?: boolean
  lockOnBlur: boolean
  reduceMotion: boolean
  riotApiConfigured: boolean
  clipboardClearSeconds: number
}

export interface GameLaunchUpdate {
  game: Game
  phase: 'waiting' | 'launched' | 'failed' | 'reconnect'
}

export interface LockedGameLaunchResult {
  gameLaunchUpdate?: GameLaunchUpdate | null
  operationNotice?: string
  runningGames?: Game[]
}

export interface LockedRiotStatus extends LockedGameLaunchResult {
  account: {id: string; riotId?: string; accountIcon?: AccountIconSelection; equippedIcons?: EquippedAccountIcons} | null
  sessionState: 'active' | 'signed_out' | 'unavailable'
  runningGames: Game[]
}

export interface AppState {
  locked: boolean
  hasPasscode: boolean
  pinMode: 'create' | 'confirm' | 'unlock'
  pinError: string
  accounts: Account[]
  followed: Player[]
  searchHistory: string[]
  currentMatch: CurrentMatch
  gameDetected: boolean
  settings: Settings
  riotClient: {detected: boolean; label: string; game?: string; sessionState?: 'active' | 'signed_out' | 'unavailable'}
  gameLaunchUpdate?: GameLaunchUpdate | null
  operationNotice?: string
  /** The command needs the user's go-ahead first, e.g. closing a running game to sign out. */
  confirmationRequired?: 'close_game'
  operationWarning?: string
  /** Opaque local handle bound to the verified Riot Client identity. */
  activeAccountId?: string | null
  /** One-shot navigation result from a successful sign-in or QR approval. */
  openedAccountId?: string
  /** Automatic add needs the user to choose a sign-in method. */
  addAccountSourceRequired?: boolean
}

export interface TotpSetupProposal {
  confirmationId: string
  accountId: string
  riotId: string
  expiresInSeconds: number
}

export interface TotpSetupResult {
  state: AppState
  seedSaved: boolean
  verified: boolean
  warning?: string | null
}

export type RiotMfaSetupResult = TotpSetupResult | {nextStep: 'browser' | 'sign_in' | 'email' | 'cancelled'}

declare global {
  interface Window {
    peaks?: {
      invoke<T>(command: string, payload?: unknown): Promise<T>
      onConnectAccount?(listener: (accountId: string) => void): () => void
    }
  }
}
