import {EventEmitter} from 'node:events'
import path from 'node:path'
import {pathToFileURL} from 'node:url'
import {expect, it, vi} from 'vitest'

it('keeps state requests retryable when a packaged service is missing at startup', async () => {
  const ready = Promise.withResolvers<void>()
  const app = Object.assign(new EventEmitter(), {
    isPackaged: true, requestSingleInstanceLock: () => true, whenReady: () => ready.promise,
    setAppUserModelId: vi.fn(), setJumpList: () => 'ok', getLocale: () => 'en',
    getLoginItemSettings: () => ({wasOpenedAtLogin: false}),
    getVersion: () => '1.0.0', getPath: () => 'unused', getAppPath: () => process.cwd(), quit: vi.fn(),
  })
  const handle = vi.fn()
  const loadFile = vi.fn()
  const mainFrame = {url: pathToFileURL(path.resolve('dist/index.html')).href}
  const sender = Object.assign(new EventEmitter(), {
    mainFrame, session: {setPermissionCheckHandler: vi.fn(), setPermissionRequestHandler: vi.fn()},
    setWindowOpenHandler: vi.fn(), focus: vi.fn(),
  })
  class BrowserWindow extends EventEmitter {
    webContents = sender
    loadFile = loadFile
    isDestroyed = () => false
    isMinimized = () => false
    show = vi.fn()
    focus = vi.fn()
  }
  vi.stubGlobal('process', Object.assign(Object.create(process), {resourcesPath: 'unused'}))
  vi.stubEnv('PEAKS_DEMO', '1')
  vi.doMock('./stdio', () => ({protectStdio: vi.fn()}))
  vi.doMock('electron-updater', () => ({
    NsisUpdater: class extends EventEmitter { checkForUpdates = vi.fn() },
  }))
  vi.doMock('electron', () => ({
    app, BrowserWindow, ipcMain: {handle}, nativeTheme: {}, clipboard: {}, dialog: {showErrorBox: vi.fn()},
    Tray: class { constructor() { throw new Error('Missing tray icon') } },
  }))
  try {
    await import('./main')
    app.emit('second-instance', {}, ['Peaks'])
    expect(loadFile).not.toHaveBeenCalled()
    ready.resolve()
    await ready.promise
    expect(handle).toHaveBeenCalledExactlyOnceWith('peaks:invoke', expect.any(Function))
    expect(handle.mock.invocationCallOrder[0]).toBeLessThan(loadFile.mock.invocationCallOrder[0])
    app.emit('second-instance', {}, ['Peaks'])
    expect(loadFile).toHaveBeenCalledOnce()

    const invoke = handle.mock.calls[0][1]
    const event = {sender, senderFrame: mainFrame}
    await expect(invoke({...event, senderFrame: {}}, 'state')).rejects.toThrow('untrusted')
    await expect(invoke(event, 'state')).rejects.toThrow('The Peaks service is missing')
    await expect(invoke(event, 'state')).rejects.toThrow('The Peaks service is missing')
    expect(app.quit).not.toHaveBeenCalled()
  } finally {
    app.emit('before-quit')
    vi.unstubAllEnvs()
    vi.unstubAllGlobals()
    vi.doUnmock('electron')
    vi.doUnmock('electron-updater')
    vi.doUnmock('./stdio')
  }
})
