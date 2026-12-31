/** Bundled with the app so the notes work offline. Update before each release. */
export const releaseNotes = {
  summary: 'Peaks 1.0 brings the native Rune interface to Windows.',
  added: [
    'Choose a portrait grid, cards or a carousel for your accounts.',
  ],
  fixed: [],
  changed: [
    'On Windows, Rune copies your Electron profile on first use and keeps the original. Existing Rune profiles stay separate.',
    'Windows browser sign-in uses your installed Chrome or Edge.',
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
