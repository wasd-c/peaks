/** The current host is the migration oracle; no window, real clipboard or worker. */
import {EventEmitter} from 'node:events'
import path from 'node:path'
import {PassThrough} from 'node:stream'
import {pathToFileURL} from 'node:url'
import {afterAll, beforeAll, describe, expect, it, vi} from 'vitest'
import contract from '../native/rune/fixtures/bridge-contract.json'
import {BACKEND_COMMANDS} from './security'

interface Host {
  invoke: (command: string, payload?: unknown) => Promise<unknown>
  onConnectAccount: (listener: (id: string) => void) => () => void
}
type Request = {id: number; command: string; payload: unknown}
const sent: Request[] = []
const clipboard = {readText: vi.fn(), writeText: vi.fn(), clear: vi.fn(), writeImage: vi.fn()}
const child = Object.assign(new EventEmitter(), {
  stdout: new PassThrough(), stderr: new PassThrough(), kill: vi.fn(),
  stdin: Object.assign(new EventEmitter(), {write: (line: string) => {
    expect(line.split('\n')).toHaveLength(2)
    expect(line.endsWith('\n')).toBe(true)
    sent.push(JSON.parse(line))
  }}),
})
const app = Object.assign(new EventEmitter(), {
  whenReady: () => Promise.resolve(), requestSingleInstanceLock: () => true,
  getLoginItemSettings: () => ({openAtLogin: false}), setAppUserModelId: vi.fn(),
  isPackaged: false, getVersion: () => '0.0.0', getLocale: () => 'en', quit: vi.fn(),
  getPath: () => path.resolve('node_modules/.cache/peaks-test-profile-does-not-exist'),
  getAppPath: () => process.cwd(), setJumpList: () => 'ok',
})
const mainFrame = {url: pathToFileURL(path.resolve('dist/index.html')).href}
const sender = Object.assign(new EventEmitter(), {
  mainFrame, session: {setPermissionCheckHandler: vi.fn(), setPermissionRequestHandler: vi.fn()},
  setWindowOpenHandler: vi.fn(),
})
let dispatch: (event: unknown, ...args: unknown[]) => Promise<unknown>
const handle = vi.fn()
const ipcRenderer = Object.assign(new EventEmitter(), {
  invoke: (channel: string, ...args: unknown[]) => {
    expect(channel).toBe('peaks:invoke')
    return dispatch({sender, senderFrame: mainFrame}, ...args)
  },
})
let host: Host

beforeAll(async () => {
  vi.stubEnv('PEAKS_DEMO', '1')
  vi.stubEnv('PEAKS_SCREENSHOT', '')
  vi.stubEnv('VITE_DEV_SERVER_URL', '')
  vi.doMock('node:child_process', () => ({spawn: () => child}))
  vi.doMock('./stdio', () => ({protectStdio: vi.fn()}))
  vi.doMock('electron-updater', () => ({}))
  vi.doMock('electron', () => ({
    app, clipboard, ipcRenderer, ipcMain: {handle}, nativeTheme: {}, dialog: {showErrorBox: vi.fn()},
    contextBridge: {exposeInMainWorld: (key: string, api: Host) => { expect(key).toBe('peaks'); host = api }},
    Tray: class { constructor() { throw new Error('No OS tray in test') } },
    BrowserWindow: class extends EventEmitter {
      webContents = sender
      loadFile = vi.fn()
      setAppDetails = vi.fn()
      isDestroyed = () => false
      isVisible = () => true
    },
  }))
  await import('./main')
  await import('./preload')
  expect(handle).toHaveBeenCalledExactlyOnceWith('peaks:invoke', expect.any(Function))
  dispatch = handle.mock.calls[0][1]
  expect(app.quit).not.toHaveBeenCalled()
})

afterAll(() => {
  app.emit('before-quit')
  child.stdout.end()
  child.stderr.end()
  vi.unstubAllEnvs()
  for (const name of ['electron', 'electron-updater', 'node:child_process', './stdio']) vi.doUnmock(name)
})

function reply(id: number, response: object) {
  const line = JSON.stringify({...response, id}) + '\n'
  // Preserve UTF-8 even when OS pipe chunks split a multi-byte codepoint.
  const bytes = Buffer.from(line)
  const split = Math.max(1, bytes.indexOf('雪') + 1)
  child.stdout.write(bytes.subarray(0, split))
  child.stdout.write(bytes.subarray(split))
}

describe('Rune migration: reference Electron wire contract', () => {
  it('pins the entry points and authorized command names', () => {
    expect(contract.version).toBe(1)
    expect([...BACKEND_COMMANDS].sort()).toEqual(contract.bridgeCommands)
    expect(Object.keys(host).sort()).toEqual(['invoke', 'onConnectAccount'])
  })

  it.each(contract.cases)('$name: dispatches the same request and returns its matching reply', async ({request, response}) => {
    const index = sent.length
    const result = host.invoke(request.command, request.payload)
    expect(sent).toHaveLength(index + 1)
    const {id} = sent[index]
    expect(sent[index]).toEqual({...request, id})
    expect(Number.isSafeInteger(id) && id > 0).toBe(true)
    reply(id, response)
    if ('error' in response) await expect(result).rejects.toThrow(response.error)
    else await expect(result).resolves.toEqual(response.result)
  })

  it('delivers replies by id, not FIFO, and drops unmapped replies', async () => {
    const a = host.invoke('state')
    const b = host.invoke('search', {query: '雪Éclair#KR'})
    const [first, second] = sent.slice(-2)
    expect(first.payload).toEqual({})
    expect(first.id).not.toBe(second.id)
    reply(-1, {result: 'stale'})
    reply(second.id, {result: []})
    reply(first.id, {result: {locked: true}})
    await expect(Promise.all([a, b])).resolves.toEqual([{locked: true}, []])
  })

  it('never sends host-only, unsupported or untrusted calls to the worker', async () => {
    const count = sent.length
    for (const command of contract.rejected) await expect(host.invoke(command)).rejects.toThrow('unsupported')
    for (const command of contract.nativeCommands) {
      // Dev updater is disabled; the empty image intentionally fails before native decoding.
      if (command === 'copy_match_image') await expect(host.invoke(command)).rejects.toThrow('PNG')
      else await expect(host.invoke(command)).resolves.toBeDefined()
    }
    await expect(dispatch({sender, senderFrame: {}}, 'state')).rejects.toThrow('untrusted')
    expect(sent).toHaveLength(count)
  })

  it('keeps ephemeral clipboard material entirely outside the renderer', async () => {
    const result = host.invoke('copy_totp', {accountId: 'account-synthetic'})
    reply(sent.at(-1)!.id, {result: {code: 'synthetic-only', state: {locked: false}}})
    await expect(result).resolves.toEqual({locked: false})
    expect(clipboard.writeText).toHaveBeenCalledExactlyOnceWith('synthetic-only')
  })

  it('forwards only string taskbar events and detaches the same listener', () => {
    const listener = vi.fn()
    const off = host.onConnectAccount(listener)
    const [event] = contract.events
    ipcRenderer.emit(event, {}, 123)
    ipcRenderer.emit(event, {}, 'account-synthetic')
    off()
    ipcRenderer.emit(event, {}, 'stale')
    expect(listener).toHaveBeenCalledExactlyOnceWith('account-synthetic')
  })

  it('coalesces duplicate activity but starts a fresh poll across the lock boundary', async () => {
    const index = sent.length
    const a = host.invoke('activity')
    const b = host.invoke('activity')
    const lock = host.invoke('lock')
    const c = host.invoke('activity')
    expect(sent.slice(index).map(entry => entry.command)).toEqual(['activity', 'lock', 'activity'])
    const [old, locking, latest] = sent.slice(index)
    reply(locking.id, {result: {locked: true}})
    reply(latest.id, {result: {locked: true}})
    reply(old.id, {result: {locked: false}})
    await expect(Promise.all([a, b, lock, c])).resolves.toEqual([
      {locked: false}, {locked: false}, {locked: true}, {locked: true},
    ])
  })

  it('rejects all outstanding requests on service loss', async () => {
    const results = Promise.allSettled([host.invoke('state'), host.invoke('activity')])
    child.emit('exit', 1)
    expect((await results).map(result => result.status)).toEqual(['rejected', 'rejected'])
  })
})
