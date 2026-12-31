import {EventEmitter} from 'node:events'
import {PassThrough} from 'node:stream'
import path from 'node:path'
import {pathToFileURL} from 'node:url'
import {expect, it, vi} from 'vitest'

it.each(['win32', 'darwin'])('keeps state requests retryable on %s when a packaged service is missing or refuses a profile lease', async platform => {
  vi.resetModules()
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
  let serviceExists = false
  class FixtureChild extends EventEmitter {
    stdin = new PassThrough()
    stdout = new PassThrough()
    stderr = new PassThrough()
    exitCode: number | null = null
    kill = vi.fn()
    exit(code: number) {
      this.exitCode = code
      this.emit('exit', code)
    }
  }
  const children: FixtureChild[] = []
  vi.doMock('node:child_process', () => ({
    spawn: () => {
      const fixture = new FixtureChild()
      children.push(fixture)
      return fixture
    },
  }))
  vi.doMock('node:fs', async importOriginal => {
    const actual = await importOriginal<typeof import('node:fs')>()
    return {
      ...actual,
      existsSync: (filename: Parameters<typeof actual.existsSync>[0]) =>
        typeof filename === 'string' && ['PeaksBridge.exe', 'PeaksBridge'].includes(path.basename(filename))
          ? serviceExists
          : actual.existsSync(filename),
    }
  })
  vi.stubGlobal('process', Object.create(process, {
    resourcesPath: {value: 'unused'}, platform: {value: platform},
  }))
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

    // A real startup refusal may race the request write. The fake pipe
    // fails first, and the known child exit must win with its public reason.
    serviceExists = true
    const contended = invoke(event, 'state')
    const busy = expect(contended).rejects.toThrow('Another Peaks instance is using this profile')
    expect(children).toHaveLength(1)
    children[0].stdin.emit('error', new Error('fixture pipe'))
    children[0].exit(73)
    await busy

    const unavailable = invoke(event, 'state')
    const refused = expect(unavailable).rejects.toThrow('could not secure exclusive access')
    expect(children).toHaveLength(2)
    // An obsolete child must not reject the pending request for a new one.
    children[0].exit(1)
    children[1].exit(74)
    await refused

    const retry = invoke(event, 'state')
    expect(children).toHaveLength(3)
    const request = JSON.parse(String(children[2].stdin.read()))
    expect(request.command).toBe('state')
    children[2].stdout.write(JSON.stringify({id: request.id, result: {fixture: true}}) + '\n')
    await expect(retry).resolves.toEqual({fixture: true})
    expect(app.quit).not.toHaveBeenCalled()
  } finally {
    app.emit('before-quit')
    vi.unstubAllEnvs()
    vi.unstubAllGlobals()
    vi.doUnmock('electron')
    vi.doUnmock('electron-updater')
    vi.doUnmock('./stdio')
    vi.doUnmock('node:child_process')
    vi.doUnmock('node:fs')
  }
})
