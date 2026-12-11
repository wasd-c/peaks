/** Bundled with the app so the notes work offline. Update before each release. */
export const releaseNotes = {
  summary: 'Riot sign-in and MFA fixes, plus an account viewer on the lock screen.',
  added: [
    'See the active Riot account at the bottom left of the Peaks lock screen.',
  ],
  fixed: [
    'Recover QR sign-in when Riot Client is running in the background.',
    'Verify the signed-in Riot account before starting its game or update.',
    'Continue Riot MFA setup in the browser when Riot requires it, with clearer feedback if verification fails.',
  ],
  changed: [],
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
