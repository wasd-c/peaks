import type {AuthenticatedView} from './screens/shared'

/** The Accounts screen opens in the view last picked: grid, table or carousel. */
export const ACCOUNT_VIEW_STORAGE_KEY = 'peaks.accountView'
const VIEWS: readonly AuthenticatedView[] = ['grid', 'list', 'carousel']

type ViewStorage = Pick<Storage, 'getItem' | 'setItem'>

const defaultStorage = (): ViewStorage | null => {
  try {
    return typeof window === 'undefined' ? null : window.localStorage
  } catch {
    return null
  }
}

export function readAccountView(storage: ViewStorage | null = defaultStorage()): AuthenticatedView {
  try {
    const saved = storage?.getItem(ACCOUNT_VIEW_STORAGE_KEY)
    return VIEWS.find(view => view === saved) ?? 'grid'
  } catch {
    return 'grid'
  }
}

export function persistAccountView(view: AuthenticatedView, storage: ViewStorage | null = defaultStorage()) {
  try { storage?.setItem(ACCOUNT_VIEW_STORAGE_KEY, view) } catch { /* Session-only when storage is unavailable. */ }
}
