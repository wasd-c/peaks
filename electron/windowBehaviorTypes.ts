export interface WindowBehavior {
  startMinimized: boolean
  minimizeOnClose: boolean
}

export interface WindowBehaviorState extends WindowBehavior {
  startupAvailable: boolean
  startAtLogin: boolean
}

export type WindowBehaviorPreference = keyof WindowBehavior | 'startAtLogin'
