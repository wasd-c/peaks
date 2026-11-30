import {Buffer} from 'node:buffer'
import {spawn} from 'node:child_process'
import {createHash} from 'node:crypto'
import {cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, realpathSync, renameSync, rmSync, statSync, writeFileSync} from 'node:fs'
import {createRequire} from 'node:module'
import {constants} from 'node:os'
import path from 'node:path'
import process from 'node:process'

const require = createRequire(import.meta.url)
const root = path.resolve(import.meta.dirname, '..')
const upstream = require('electron')

function windowsExecutable() {
  const icon = readFileSync(path.join(root, 'src', 'renderer', 'assets', 'peaks-mark.ico'))
  const {size, mtimeMs} = statSync(upstream)
  const revision = createHash('sha256')
    .update(JSON.stringify([upstream, size, mtimeMs]))
    .update(icon)
    .update(readFileSync(import.meta.filename))
    .digest('hex').slice(0, 16)
  const cache = path.join(root, 'build', 'electron-dev')
  const directory = path.join(cache, revision)
  const filename = 'Peaks.exe'
  const executable = path.join(directory, filename)
  if (existsSync(executable)) return executable

  const {Data, NtExecutable, NtExecutableResource, Resource} = require('resedit')
  const image = NtExecutable.from(readFileSync(upstream), {ignoreCert: true})
  const resources = NtExecutableResource.from(image)
  for (const version of Resource.VersionInfo.fromEntries(resources.entries)) {
    for (const language of version.getAllLanguagesForStringValues()) {
      version.setStringValues(language, {
        FileDescription: 'Peaks',
        ProductName: 'Peaks',
        InternalName: 'Peaks',
        OriginalFilename: filename,
      })
    }
    version.outputToResourceEntries(resources.entries)
  }
  const icons = Data.IconFile.from(icon).icons.map(entry => entry.data)
  for (const group of Resource.IconGroupEntry.fromEntries(resources.entries)) {
    Resource.IconGroupEntry.replaceIconsForResource(resources.entries, group.id, group.lang, icons)
  }
  resources.outputResource(image)

  mkdirSync(cache, {recursive: true})
  // Publish a complete runtime so simultaneous launches can share it.
  const staging = mkdtempSync(path.join(realpathSync(cache), 'staging-'))
  try {
    cpSync(path.dirname(upstream), staging, {recursive: true, filter: file => file !== upstream})
    const crashReporter = path.join(staging, 'electron_wer.dll')
    if (existsSync(crashReporter)) renameSync(crashReporter, path.join(staging, 'Peaks_wer.dll'))
    writeFileSync(path.join(staging, filename), Buffer.from(image.generate()))
    try {
      renameSync(staging, directory)
    } catch (error) {
      if (!existsSync(executable)) throw error
    }
  } finally {
    rmSync(staging, {recursive: true, force: true})
  }
  return executable
}

const executable = process.platform === 'win32' ? windowsExecutable() : upstream
const child = spawn(executable, [root, ...process.argv.slice(2)], {stdio: 'inherit'})
for (const signal of ['SIGINT', 'SIGTERM', 'SIGUSR2']) {
  process.on(signal, () => child.kill(signal))
}
child.once('exit', (code, signal) => {
  process.exitCode = code ?? 128 + constants.signals[signal]
})
