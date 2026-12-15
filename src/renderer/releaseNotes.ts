/** Bundled with the app so the notes work offline. Update before each release. */
export const releaseNotes = {
  summary: 'Fixes a startup error that could appear after an update.',
  added: [],
  fixed: [
    'If the Peaks service is missing, Peaks now explains how to repair the installation. You can try again once the service is available.',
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
