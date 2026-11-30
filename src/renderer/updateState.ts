import type {UpdateState} from '../../electron/updaterTypes'

export type {UpdateState} from '../../electron/updaterTypes'

export function updateControl(state: UpdateState) {
  const busy = ['checking', 'downloading', 'ready', 'installing'].includes(state.phase)
  const install = state.phase === 'available' || state.phase === 'error' && state.retry === 'install'
  return {
    visible: install || (busy && state.phase !== 'checking'),
    busy,
    install,
    label: install ? `Update to Peaks ${state.version} and restart` : state.message,
    caption: state.phase === 'available' ? 'Update'
      : state.phase === 'error' ? 'Retry'
      : state.phase === 'downloading' ? `${state.percent ?? 0}%`
      : state.phase === 'ready' || state.phase === 'installing' ? 'Restarting'
      : '',
  }
}
