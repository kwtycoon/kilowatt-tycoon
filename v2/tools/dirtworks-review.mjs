// Group two separate UHD captures for review. Both takes have localized
// scenery, so keep both clean plates as well as the two finished mixes.
import { constants } from 'node:fs'
import { copyFile, mkdir, mkdtemp, readFile, rename, rm } from 'node:fs/promises'
import { join, resolve } from 'node:path'

const [english, french, dest] = process.argv.slice(2)
if (!english || !french) throw new Error('Usage: node v2/tools/dirtworks-review.mjs <en> <fr-CA> [out]')
const out = resolve(dest || join(import.meta.dirname, '../captures/dirtworks/master'))
await mkdir(out, { recursive: true })
const staging = await mkdtemp(join(out, '.proof.'))
const copies = []
async function add (from, file, as = file) {
  await copyFile(join(from, file), join(staging, as), constants.COPYFILE_FICLONE)
  copies.push(as)
}

try {
  for (const [locale, src] of [['en', english], ['fr-CA', french]]) {
    const name = 'zero-emissions-minor-incident-' + locale
    for (const suffix of ['', '-4k']) {
      await add(src, name + suffix + '.mp4')
      await add(src, 'dirtworks-clean' + suffix + '.mp4', 'dirtworks-clean-' + locale + suffix + '.mp4')
    }
    await add(src, name + '.srt')
    await add(src, 'dirtworks-' + locale + '-voice.wav')
  }
  for (const stem of ['score', 'foley']) {
    const file = 'dirtworks-' + stem + '.wav'
    const [a, b] = await Promise.all([english, french].map(dir => readFile(join(dir, file))))
    if (a.equals(b)) await add(english, file)
    else {
      await add(english, file, 'dirtworks-en-' + stem + '.wav')
      await add(french, file, 'dirtworks-fr-CA-' + stem + '.wav')
    }
  }
  await add(import.meta.dirname, 'dirtworks-review.html', 'index.html')
  for (const file of copies) await rename(join(staging, file), join(out, file))
  console.log('Review both cuts in', join(out, 'index.html'))
} finally {
  await rm(staging, { recursive: true, force: true })
}
