/** Bundled with the app so the notes work offline. Update before each release. */
export const releaseNotes = {
  summary: 'Set up Riot MFA from Peaks and launch your game when Riot Client finishes updating it.',
  added: [
    'Start Riot MFA setup from your account and finish after any required verification in Riot’s browser window.',
    'Use your equipped League profile icon or VALORANT player card for your Peaks account.',
    'Choose whether Peaks opens at sign-in and starts minimized.',
  ],
  fixed: [
    'Recover QR sign-in when Riot Client restarts.',
    'Wait for Riot Client to finish updating your selected game, then launch it automatically.',
  ],
  changed: [
    'Add accounts in the browser when Riot Client is signed out, and connect local accounts from the account picker.',
  ],
  removed: [],
  knownIssues: [],
} satisfies {summary: string; added: string[]; fixed: string[]; changed: string[]; removed: string[]; knownIssues: string[]}

export const releaseNoteSections = [
  {key: 'added', label: 'New features'},
  {key: 'fixed', label: 'Bug fixes'},
  {key: 'changed', label: 'Changes'},
  {key: 'removed', label: 'Removed'},
  {key: 'knownIssues', label: 'Known issues'},
] as const
