/** Bundled with the app so the notes work offline. Update before each release. */
export const releaseNotes = {
  summary: 'See ranks in the account grid, set a favorite game per account, and find the installed version in Settings.',
  added: [
    'Choose a favorite game for each saved Riot account.',
    'Check for updates manually in Settings. Automatic checks run in the background.',
  ],
  fixed: [
    'Keep Settings open when Reduce Motion changes.',
    'Keep tracking standalone TFT when the League client is also open.',
    'Label your own hidden VALORANT player as You and keep match-tag tooltips open on click.',
  ],
  changed: [
    'See ranked games beneath each account and a green cloud around the signed-in portrait.',
    'Use a simpler Settings layout with icon actions, clearer status colors, and the installed version in the footer.',
    'Player Search and Watchlist are labeled Experimental.',
  ],
  removed: ['Table view is temporarily hidden from the account picker.'],
  knownIssues: ['Set up MFA through your Riot account for now.'],
} satisfies {summary: string; added: string[]; fixed: string[]; changed: string[]; removed: string[]; knownIssues: string[]}

export const releaseNoteSections = [
  {key: 'added', label: 'New features'},
  {key: 'fixed', label: 'Bug fixes'},
  {key: 'changed', label: 'Changes'},
  {key: 'removed', label: 'Removed'},
  {key: 'knownIssues', label: 'Known issues'},
] as const
