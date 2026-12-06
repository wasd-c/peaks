/** Refresh the VALORANT card artwork bundled with Peaks. Run with Node from this checkout. */
import {Buffer} from 'node:buffer'
import {log} from 'node:console'
import {existsSync} from 'node:fs'
import {mkdir, rename, rm, writeFile} from 'node:fs/promises'
import path from 'node:path'
import process from 'node:process'
import {setTimeout as delay} from 'node:timers/promises'
import sharp from 'sharp'

const catalogueUrl = 'https://valorant-api.com/v1/playercards'
const mediaRoot = 'https://media.valorant-api.com/playercards'
const destination = path.join(import.meta.dirname, '../src/renderer/assets/account-icons/valorant-cards')
const cardIdPattern = /^[a-f0-9]{8}-(?:[a-f0-9]{4}-){3}[a-f0-9]{12}$/
const refresh = process.argv.includes('--refresh')

async function download(url, byteLimit) {
  for (let attempt = 1; ; attempt++) {
    try {
      const response = await globalThis.fetch(url, {redirect: 'error', signal: globalThis.AbortSignal.timeout(20_000)})
      if (!response.ok || !response.body) throw new Error(`HTTP ${response.status}: ${url}`)
      const chunks = []
      let size = 0
      for await (const chunk of response.body) {
        size += chunk.byteLength
        if (size > byteLimit) throw new Error(`Asset exceeds the size limit: ${url}`)
        chunks.push(chunk)
      }
      return Buffer.concat(chunks, size)
    } catch (error) {
      if (attempt === 3) throw error
      await delay(attempt * 350)
    }
  }
}

const catalogue = JSON.parse(await download(catalogueUrl, 4 * 1024 * 1024))
if (!Array.isArray(catalogue.data) || !catalogue.data.length) throw new Error('Empty VALORANT card catalogue')

const icon = {field: 'smallArt', path: 'smallart.png', suffix: 'icon', width: 128, height: 128}
const portrait = {field: 'largeArt', path: 'largeart.png', suffix: 'card', width: 360, height: 840}
const wide = {field: 'wideArt', path: 'wideart.png', suffix: 'card', width: 560, height: 160}
const artwork = new Map()
for (const card of catalogue.data) {
  const id = card.uuid?.toLowerCase()
  if (typeof id !== 'string' || id.length !== 36 || !cardIdPattern.test(id)) throw new Error('Invalid VALORANT card ID')
  for (const format of [icon, card.largeArt ? portrait : wide]) {
    const url = card[format.field]
    if (!url) continue
    if (url !== `${mediaRoot}/${id}/${format.path}`) throw new Error(`Unexpected ${format.field} URL for ${id}`)
    artwork.set(`${id}-${format.suffix}.webp`, {url, width: format.width, height: format.height})
  }
}

await mkdir(destination, {recursive: true})
let downloaded = 0
const entries = [...artwork]
let next = 0
const workers = Array.from({length: 12}, async () => {
  while (next < entries.length) {
    const [filename, {url, width, height}] = entries[next++]
    const output = path.join(destination, filename)
    if (!refresh && existsSync(output)) continue
    const png = await download(url, 24 * 1024 * 1024)
    const asset = sharp(png, {limitInputPixels: 24 * 1024 * 1024})
    if ((await asset.metadata()).format !== 'png') throw new Error(`Expected a PNG: ${url}`)
    const encoded = await asset
      .resize({width, height, fit: 'inside', withoutEnlargement: true})
      .webp({quality: 88, alphaQuality: 100}).toBuffer()
    const temporary = `${output}.${process.pid}.tmp`
    try {
      await writeFile(temporary, encoded)
      await rename(temporary, output)
      downloaded++
    } finally {
      await rm(temporary, {force: true})
    }
  }
})
const failure = (await Promise.allSettled(workers)).find(result => result.status === 'rejected')
if (failure) throw failure.reason
log(`Bundled ${artwork.size} images for ${catalogue.data.length} VALORANT cards (${downloaded} downloaded).`)
