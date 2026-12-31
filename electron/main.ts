import {app, BrowserWindow, clipboard, dialog, ipcMain, Menu, nativeImage, nativeTheme, Notification, shell, Tray, type IpcMainInvokeEvent, type JumpListCategory} from 'electron'
import {spawn, type ChildProcessWithoutNullStreams} from 'node:child_process'
import {existsSync, writeFileSync} from 'node:fs'
import path from 'node:path'
import readline from 'node:readline'
import {pathToFileURL} from 'node:url'
import {
  developmentRendererUrl,
  developmentServerUrl,
  decodePastedQrImagePayload,
  decodeMatchImagePayload,
  isAllowedRendererUrl,
  isBackendCommand,
  localRiotConnectPayload,
} from './security'
import {backendExitError, rejectPendingBackendRequests, resolveBackendLaunch} from './runtime'
import {createSensitiveClipboard} from './sensitiveClipboard'
import {DiscordPresence} from './discordPresence'
import {DiscordActivityHeartbeat} from './discordActivityHeartbeat'
import {Telemetry} from './telemetry'
import {typedError} from './telemetryErrorTypes'
import {CancellationToken, NsisUpdater} from 'electron-updater'
import {PEAKS_RELEASE_PROVIDER, PeaksUpdater} from './appUpdater'
import {ReleaseHistory} from './releaseHistory'
import {protectStdio} from './stdio'
import {defaultWindowBehavior, readWindowBehavior, windowBehaviorUpdate, writeWindowBehavior} from './windowBehavior'
import type {WindowBehaviorState} from './windowBehaviorTypes'
import {connectAccountSwitch, recentAccountShortcuts, requestedAccountConnection, shortcutsSignature, type RecentAccountShortcut} from './accountJumpList'

protectStdio()

let window: BrowserWindow | null = null
let openRequested = false
let tray: Tray | null = null
let quitting = false
let windowBehavior = defaultWindowBehavior
const quitSwitch = '--quit-peaks'
const loginSwitch = '--peaks-startup'
// Electron reports a renamed executable as packaged even when it loads the app from source.
const isPackaged = app.isPackaged && !process.defaultApp
const windowsAppId = isPackaged ? 'local.peaks.desktop' : 'local.peaks.desktop.dev'
const startupAvailable = process.platform === 'win32' || (process.platform === 'darwin' && isPackaged)
if (process.platform === 'win32') app.setAppUserModelId(windowsAppId)
const singleInstance = app.requestSingleInstanceLock()
let backend: ChildProcessWithoutNullStreams | null = null
let serial = 0
let discordPresence: DiscordPresence | null = null
let discordHeartbeat: DiscordActivityHeartbeat | null = null
let telemetry: Telemetry | null = null
let appUpdater: PeaksUpdater | null = null
let releaseHistory: ReleaseHistory | null = null
let activityRequest: {epoch: number | undefined; promise: Promise<unknown>} | null = null
let gameLaunchPending = false
const totpClipboard = createSensitiveClipboard(clipboard)
let recentAccounts: RecentAccountShortcut[] = []
let jumpListSignature: string | null = null
// Connections started from the taskbar, so a failure is reported natively while hidden.
const taskbarConnections = new Set<string>()
const pending = new Map<number, {resolve: (value: unknown) => void, reject: (error: Error) => void, presenceEpoch: number | undefined}>()

function startBackend() {
  const launch = resolveBackendLaunch({
    appPath: app.getAppPath(),
    environment: process.env,
    isPackaged,
    platform: process.platform,
    resourcesPath: process.resourcesPath,
    virtualenvExists: existsSync,
  })
  if (isPackaged && !existsSync(launch.command)) {
    telemetry?.track('backend.failed', {reason: 'ENOENT'})
    throw typedError('The Peaks service is missing. Quit Peaks and run the latest installer again.', 'BackendUnavailable')
  }
  let child: ChildProcessWithoutNullStreams
  try {
    child = spawn(launch.command, launch.args, {
      env: launch.environment,
      stdio: ['pipe', 'pipe', 'pipe'], windowsHide: true,
    })
  } catch (error) {
    telemetry?.track('backend.failed', {reason: (error as NodeJS.ErrnoException).code})
    throw typedError('Peaks service could not start', 'BackendUnavailable')
  }
  backend = child
  child.once('spawn', () => telemetry?.track('backend.started'))
  readline.createInterface({input: child.stdout}).on('line', line => {
    try {
      const response = JSON.parse(line)
      const request = pending.get(response.id)
      if (!request) return
      pending.delete(response.id)
      // The backend names its failure from reviewed exception types; telemetry re-validates it.
      if (response.error) request.reject(typedError(String(response.error), typeof response.errorType === 'string' ? response.errorType : 'Unclassified'))
      else {
        if (typeof response.result?.gameLaunchPending === 'boolean') gameLaunchPending = response.result.gameLaunchPending
        // Resolve callers normally, but a reply dispatched before a privacy
        // clear must never restore the old Discord activity.
        if (request.presenceEpoch !== undefined) discordPresence?.observe(response.result, request.presenceEpoch)
        const shortcuts = recentAccountShortcuts(response.result)
        if (shortcuts) updateJumpList(shortcuts)
        request.resolve(response.result)
      }
    } catch { /* malformed backend output is ignored */ }
  })
  // Python writes sanitized diagnostics to its rotating peaks.log. Do not copy
  // arbitrary library stderr/tracebacks (which can contain credentials) to Electron.
  child.stderr.resume()
  // The process may refuse a profile lease while a first state request is
  // being written. Do not crash the shell on the broken stdin pipe, and let
  // the exit event provide the more useful refusal reason. If a pipe fails
  // without process exit, bound the wait and stop only this owned child.
  let pipeFailure: NodeJS.Timeout | undefined
  child.stdin.on('error', () => {
    if (pipeFailure || backend !== child) return
    pipeFailure = setTimeout(() => {
      if (backend !== child) return
      backend = null
      gameLaunchPending = false
      discordPresence?.clear()
      rejectPendingBackendRequests(pending, backendExitError(child.exitCode))
      child.kill()
    }, 1000)
    pipeFailure.unref()
  })
  child.on('error', error => {
    clearTimeout(pipeFailure)
    if (backend !== child) return
    telemetry?.track('backend.failed', {reason: (error as NodeJS.ErrnoException).code})
    discordPresence?.clear()
    console.error('[backend] launch failed')
    backend = null
    gameLaunchPending = false
    rejectPendingBackendRequests(pending, typedError('Peaks service could not start', 'BackendUnavailable'))
  })
  child.on('exit', code => {
    clearTimeout(pipeFailure)
    if (backend !== child) return
    telemetry?.track('backend.stopped', {reason: quitting ? 'quit' : code === 0 ? 'clean' : 'error'})
    discordPresence?.clear()
    backend = null
    gameLaunchPending = false
    rejectPendingBackendRequests(pending, backendExitError(code))
  })
}

function callBackend(command: string, payload: unknown, presenceEpoch: number | undefined) {
  if (command === 'activity') {
    discordHeartbeat?.noteActivityRequest()
    // A background heartbeat and a waking renderer can request the same poll.
    // Never share a pre-lock request with a caller from a new privacy epoch.
    if (activityRequest && activityRequest.epoch === presenceEpoch) return activityRequest.promise
  }
  if (!backend) startBackend()
  const promise = new Promise((resolve, reject) => {
    const id = ++serial
    pending.set(id, {resolve, reject, presenceEpoch})
    backend!.stdin.write(`${JSON.stringify({id, command, payload})}\n`)
  })
  if (command === 'activity') {
    const request = {epoch: presenceEpoch, promise}
    activityRequest = request
    const finished = () => { if (activityRequest === request) activityRequest = null }
    void promise.then(finished, finished)
  }
  return promise
}

interface QrWindowCapture {
  encoding: 'bgra-base64'
  height: number
  pixels: string
  width: number
}

function capturePastedQrImage(value: unknown): QrWindowCapture {
  const encodedImage = decodePastedQrImagePayload(value)
  try {
    const decodedImage = nativeImage.createFromBuffer(encodedImage, {scaleFactor: 1})
    if (decodedImage.isEmpty()) {
      throw new Error('The selected file is not a readable QR image')
    }
    const {width, height} = decodedImage.getSize()
    if (
      width <= 0
      || height <= 0
      || width > 4096
      || height > 4096
      || width * height > 16_000_000
    ) {
      throw new Error('The QR image dimensions are too large')
    }
    const pixels = decodedImage.toBitmap()
    if (pixels.length !== width * height * 4) {
      pixels.fill(0)
      throw new Error('The selected file is not a readable QR image')
    }
    const capture = {
      encoding: 'bgra-base64' as const,
      height,
      pixels: pixels.toString('base64'),
      width,
    }
    pixels.fill(0)
    return capture
  } finally {
    encodedImage.fill(0)
  }
}

function packagedRendererUrl() {
  return pathToFileURL(path.join(app.getAppPath(), 'dist', 'index.html')).href
}

function trustedRendererUrl(candidate: string) {
  return isAllowedRendererUrl(
    candidate,
    developmentServerUrl(isPackaged, process.env.VITE_DEV_SERVER_URL),
    packagedRendererUrl(),
  )
}

function isTrustedSender(event: IpcMainInvokeEvent) {
  return Boolean(
    window
    && event.sender === window.webContents
    && event.senderFrame === window.webContents.mainFrame
    && trustedRendererUrl(event.senderFrame.url),
  )
}

function brandIcon(extension: 'png' | 'ico') {
  const directory = isPackaged
    ? path.join(process.resourcesPath, 'brand')
    : path.join(app.getAppPath(), 'src', 'renderer', 'assets')
  return path.join(directory, `peaks-mark.${extension}`)
}

function createWindow(showOnReady = true) {
  nativeTheme.themeSource = 'dark'
  const icon = brandIcon('png')
  window = new BrowserWindow({width: 1440, height: 900, minWidth: 1080, minHeight: 680, icon, backgroundColor: '#090909', titleBarStyle: 'hiddenInset', show: false, webPreferences: {preload: path.join(__dirname, 'preload.js'), contextIsolation: true, nodeIntegration: false, sandbox: true}})
  if (process.platform === 'win32' && !isPackaged) {
    window.setAppDetails({
      appId: windowsAppId,
      appIconPath: brandIcon('ico'),
      relaunchCommand: `"${process.execPath}" "${app.getAppPath()}"`,
      relaunchDisplayName: 'Peaks',
    })
  }
  // show() alone can leave the page without keyboard focus on Windows, so the
  // lock screen's passcode field would not take typing until clicked.
  if (showOnReady) window.once('ready-to-show', focusWindow)
  window.on('close', event => {
    if (quitting) return
    if (tray && windowBehavior.minimizeOnClose) {
      event.preventDefault()
      window?.hide()
      return
    }
    quitting = true
    app.quit()
  })
  window.once('closed', () => { discordPresence?.clear(); window = null })
  window.webContents.on('render-process-gone', (_event, details) => { discordPresence?.clear(); telemetry?.track('renderer.failed', {reason: details.reason}) })
  window.webContents.session.setPermissionCheckHandler(() => false)
  window.webContents.session.setPermissionRequestHandler((_webContents, _permission, callback) => callback(false))
  window.webContents.on('will-attach-webview', event => event.preventDefault())
  window.webContents.setWindowOpenHandler(({url}) => { if (/^https:\/\//.test(url)) shell.openExternal(url); return {action: 'deny'} })
  window.webContents.on('will-navigate', (event, url) => {
    if (!trustedRendererUrl(url)) event.preventDefault()
  })
  window.webContents.on('will-redirect', (event, url) => {
    if (!trustedRendererUrl(url)) event.preventDefault()
  })
  const devUrl = developmentRendererUrl(
    developmentServerUrl(isPackaged, process.env.VITE_DEV_SERVER_URL),
    process.env.PEAKS_ONBOARD_PREVIEW === '1',
  )
  void (devUrl ? window.loadURL(devUrl) : window.loadFile(path.join(app.getAppPath(), 'dist', 'index.html')))
  if (process.env.PEAKS_SCREENSHOT) window.webContents.once('did-finish-load', () => setTimeout(async () => {
    const shot = await window!.webContents.capturePage()
    writeFileSync(process.env.PEAKS_SCREENSHOT!, shot.toPNG())
    app.quit()
  }, 1200))
}

function showWindow() {
  // A second launch can arrive before IPC is installed. Only startup and
  // macOS activation may create windows, both after registering the handler.
  if (!window || window.isDestroyed()) { openRequested = true; return }
  focusWindow()
}

function focusWindow() {
  if (!window || window.isDestroyed()) return
  if (window.isMinimized()) window.restore()
  window.show()
  window.focus()
  window.webContents.focus()
}

function loginItemOptions() {
  // Electron 43 parses the Windows lookup path as a command line.
  return process.platform === 'win32'
    ? {path: `"${process.execPath}"`, args: isPackaged ? [loginSwitch] : [app.getAppPath(), loginSwitch]}
    : {}
}

function startsAtLogin() {
  if (!startupAvailable) return false
  const settings = app.getLoginItemSettings(loginItemOptions())
  if (process.platform !== 'win32') return settings.openAtLogin
  return settings.openAtLogin && settings.launchItems.some(item =>
    item.scope === 'user' && item.name === windowsAppId && item.enabled)
}

function windowBehaviorState(filename: string, payload: unknown): WindowBehaviorState {
  const update = windowBehaviorUpdate(payload)
  if (update?.key === 'startAtLogin') {
    if (!startupAvailable) throw new Error('Startup settings are unavailable')
    app.setLoginItemSettings({...loginItemOptions(), openAtLogin: update.value})
  } else if (update) {
    windowBehavior = writeWindowBehavior(filename, {...windowBehavior, [update.key]: update.value})
  }
  const startAtLogin = startsAtLogin()
  if (update?.key === 'startAtLogin' && startAtLogin !== update.value) {
    throw new Error('Could not update the login item')
  }
  return {...windowBehavior, startupAvailable, startAtLogin}
}

function nativeWindowLabels() {
  const locale = app.getLocale().toLowerCase()
  if (locale.startsWith('fr')) return {open: 'Ouvrir Peaks', quit: 'Quitter Peaks', quitDescription: 'Fermer complètement Peaks', recent: 'Comptes récents', connect: 'Se connecter à ce compte Riot', connectFailed: 'Connexion impossible'}
  if (locale.startsWith('ko')) return {open: 'Peaks 열기', quit: 'Peaks 종료', quitDescription: 'Peaks 완전히 종료', recent: '최근 계정', connect: '이 Riot 계정으로 로그인', connectFailed: '로그인할 수 없음'}
  return {open: 'Open Peaks', quit: 'Quit Peaks', quitDescription: 'Close Peaks completely', recent: 'Recent accounts', connect: 'Sign in to this Riot account', connectFailed: 'Could not sign in'}
}

/** Relaunch arguments for a taskbar shortcut; development builds also name the app folder. */
function shortcutArguments(argument: string) {
  return isPackaged ? argument : `"${app.getAppPath()}" ${argument}`
}

function updateJumpList(shortcuts: RecentAccountShortcut[]) {
  recentAccounts = shortcuts
  if (process.platform !== 'win32' || !singleInstance) return
  const signature = shortcutsSignature(shortcuts)
  if (signature === jumpListSignature) return
  jumpListSignature = signature
  const labels = nativeWindowLabels()
  const iconPath = brandIcon('ico')
  const accounts = shortcuts.map(({accountId, title}) => ({
    type: 'task' as const,
    program: process.execPath,
    args: shortcutArguments(`${connectAccountSwitch}=${accountId}`),
    iconPath,
    iconIndex: 0,
    title,
    description: labels.connect,
  }))
  const quit = {
    type: 'task' as const,
    program: process.execPath,
    args: shortcutArguments(quitSwitch),
    iconPath,
    iconIndex: 0,
    title: labels.quit,
    description: labels.quitDescription,
  }
  const categories: JumpListCategory[] = [
    ...(accounts.length ? [{type: 'custom' as const, name: labels.recent, items: accounts}] : []),
    {type: 'tasks', items: [quit]},
  ]
  try {
    // Windows refuses a custom category holding an entry the user removed;
    // keep the accounts reachable as tasks instead.
    if (app.setJumpList(categories) !== 'ok') app.setJumpList([{type: 'tasks', items: [...accounts, quit]}])
  } catch {
    jumpListSignature = null
  }
}

function connectFromTaskbar(accountId: string) {
  const ready = window && !window.isDestroyed() && !window.webContents.isLoading()
  if (!ready || !recentAccounts.some(account => account.accountId === accountId)) { showWindow(); return }
  taskbarConnections.add(accountId)
  window!.webContents.send('peaks:connect-account', accountId)
}

function reportTaskbarConnectionFailure(error: unknown) {
  if (window?.isVisible() && window.isFocused()) return
  if (!Notification.isSupported()) return
  const notification = new Notification({
    title: nativeWindowLabels().connectFailed,
    body: error instanceof Error ? error.message : '',
    silent: false,
  })
  notification.on('click', showWindow)
  notification.show()
}

function createTray() {
  const labels = nativeWindowLabels()
  tray = new Tray(brandIcon(process.platform === 'win32' ? 'ico' : 'png'))
  tray.setToolTip('Peaks')
  tray.setContextMenu(Menu.buildFromTemplate([
    {label: labels.open, click: showWindow},
    {type: 'separator'},
    {label: labels.quit, click: () => { quitting = true; app.quit() }},
  ]))
  tray.on('click', showWindow)
}

app.on('second-instance', (_event, commandLine) => {
  if (commandLine.includes(quitSwitch)) { quitting = true; app.quit(); return }
  if (commandLine.includes(loginSwitch)) return
  const accountId = requestedAccountConnection(commandLine)
  if (accountId) { connectFromTaskbar(accountId); return }
  showWindow()
})

app.whenReady().then(() => {
  if (!singleInstance || process.argv.includes(quitSwitch)) { app.quit(); return }
  const userData = app.getPath('userData')
  const windowBehaviorFile = path.join(userData, 'window-behavior.json')
  windowBehavior = readWindowBehavior(windowBehaviorFile)
  const startHidden = windowBehavior.startMinimized && (process.argv.includes(loginSwitch)
    || (process.platform === 'darwin' && startupAvailable && app.getLoginItemSettings().wasOpenedAtLogin))
  // Detect upgrades from builds that predate release-history.json before any
  // services or renderer create preferences. Inspect file existence only.
  const existingInstallation = ['discord-presence.json', 'telemetry.json', path.join('Local Storage', 'leveldb', 'CURRENT')]
    .some(filename => existsSync(path.join(userData, filename)))
  releaseHistory = new ReleaseHistory(path.join(userData, 'release-history.json'), app.getVersion(), isPackaged && process.env.PEAKS_DEMO !== '1', existingInstallation)
  telemetry = new Telemetry({filename: path.join(app.getPath('userData'), 'telemetry.json'), version: app.getVersion(), platform: process.platform, available: isPackaged && process.env.PEAKS_DEMO !== '1'})
  appUpdater = new PeaksUpdater(isPackaged && process.platform === 'win32' ? new NsisUpdater(PEAKS_RELEASE_PROVIDER) : null, app.getVersion(), () => new CancellationToken(), phase => telemetry?.track('update.state', {state: phase === 'ready' ? 'downloaded' : phase}))
  appUpdater.start()
  discordPresence = new DiscordPresence(path.join(app.getPath('userData'), 'discord-presence.json'), process.env.PEAKS_DEMO === '1', process.env.PEAKS_DISCORD_APPLICATION_ID)
  try {
    createTray()
  } catch {
    // A damaged tray icon must not leave the only window hidden or unreachable.
    tray?.destroy()
    tray = null
  }
  if (process.platform === 'win32') {
    // Accounts appear once the vault is unlocked and the first state arrives.
    updateJumpList([])
  }
  // Keep match capture running when the renderer is throttled in the tray.
  discordHeartbeat = new DiscordActivityHeartbeat({
    canRefresh: () => Boolean(window && !window.isDestroyed() && (
      gameLaunchPending || !window.isVisible() || (backend && discordPresence?.canRefreshActivity())
    )),
    isBusy: () => pending.size > 0,
    refresh: () => telemetry!.runCommand('activity', () => callBackend('activity', {}, discordPresence?.captureSnapshotEpoch())),
  })
  // callBackend starts the service on demand, so a failed launch is reported
  // to the first state request and Try again can start a fresh service.
  ipcMain.handle('peaks:invoke', (event, command: unknown, payload: unknown) =>
    handleInvoke(windowBehaviorFile, event, command, payload))
  createWindow(!startHidden || openRequested || !tray)
  app.on('activate', () => {
    if (!window || window.isDestroyed()) createWindow()
    else focusWindow()
  })
}).catch(() => {
  // Never leave a half-initialized process holding the single-instance lock.
  dialog.showErrorBox('Peaks could not start', 'Restart Peaks. If the problem continues, run the latest installer again.')
  app.quit()
})

async function handleInvoke(windowBehaviorFile: string, event: IpcMainInvokeEvent, command: unknown, payload: unknown) {
  if (!isTrustedSender(event)) {
    throw new Error('Peaks rejected an untrusted renderer request')
  }
  if (command === 'window_behavior') return windowBehaviorState(windowBehaviorFile, payload)
  if (command === 'telemetry_settings') return telemetry!.handle(payload ?? {})
  return telemetry!.runCommand(command, () => dispatchCommand(command, payload))
}

async function dispatchCommand(command: unknown, payload: unknown) {
  if (command === 'discord_presence') return discordPresence!.handle(payload ?? {})
  if (command === 'update_status' || command === 'update_check' || command === 'update_install') return appUpdater!.handle(command, payload)
  if (command === 'release_history' || command === 'release_history_ack') return releaseHistory!.handle(command, payload ?? {})
  if (command === 'copy_match_image') {
    const imageBytes = decodeMatchImagePayload(payload)
    const image = nativeImage.createFromBuffer(imageBytes)
    const {width, height} = image.getSize()
    if (image.isEmpty() || width <= 0 || height <= 0 || width > 2400 || height > 2400) {
      throw new Error('The match image could not be copied')
    }
    clipboard.writeImage(image)
    return {copied: true}
  }
  if (!isBackendCommand(command)) {
    throw typedError('Peaks rejected an unsupported request', 'UnsupportedRequest')
  }
  if (command === 'lock' || command === 'reset_application'
    || (command === 'settings' && payload && typeof payload === 'object' && 'streamerMode' in payload && payload.streamerMode === true)) {
    discordPresence?.clear()
  }
  // Capture after this command's own privacy clear, before any async native
  // capture: closing or locking the window during it also invalidates the reply.
  const presenceEpoch = discordPresence?.captureSnapshotEpoch()
  let backendPayload = payload
  if (command === 'connect_riot_client') {
    // The Python service obtains Riot's own local challenge after validating
    // the chosen identity. The renderer cannot supply a challenge or endpoint.
    backendPayload = localRiotConnectPayload(payload)
    const accountId = (backendPayload as {accountId: string}).accountId
    if (taskbarConnections.delete(accountId)) {
      try {
        return await callBackend(command, backendPayload, presenceEpoch)
      } catch (error) {
        reportTaskbarConnectionFailure(error)
        throw error
      }
    }
  } else if (command === 'connect_riot_qr_image') {
    const safePayload = payload && typeof payload === 'object' && !Array.isArray(payload)
      ? payload as Record<string, unknown>
      : {}
    const capture = capturePastedQrImage(safePayload.qrImage)
    backendPayload = {
      accountId: typeof safePayload.accountId === 'string' ? safePayload.accountId : '',
      qrCaptures: [capture],
      qrCaptureState: 'ready',
    }
  }
  const result = await callBackend(command, backendPayload, presenceEpoch) as {code?: string, clearAfter?: number, state?: unknown}
  if (command === 'copy_totp' && result.code) {
    totpClipboard.copy(result.code, (result.clearAfter || 15) * 1000)
    return result.state
  }
  return result
}

app.on('window-all-closed', () => { if (process.platform !== 'darwin') app.quit() })
app.on('before-quit', () => {
  quitting = true
  // Stale shortcuts would only reopen Peaks; do not leave Riot IDs in the taskbar.
  updateJumpList([])
  tray?.destroy()
  tray = null
  telemetry?.dispose()
  appUpdater?.dispose()
  discordHeartbeat?.dispose()
  discordPresence?.dispose()
  totpClipboard.dispose()
  backend?.kill()
})
