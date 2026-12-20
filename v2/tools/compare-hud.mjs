// Review archived HUD images without launching the game or modifying either run.
import { mkdir, readFile } from 'node:fs/promises'
import { join } from 'node:path'
import { writeReview } from '../tests/hud-report.mjs'

const [reference, actual, out, extra] = process.argv.slice(2)
if (!reference || !actual || !out || extra !== undefined) {
  throw new Error('Usage: node v2/tools/compare-hud.mjs REFERENCE ACTUAL NEW_OUTPUT')
}
const report = JSON.parse(await readFile(join(actual, 'captures.json'), 'utf8'))
await mkdir(out) // Fail if a previous run, symlink or other output already exists.
await writeReview(out, report, reference, actual)
console.log('No pixel changes. Review', join(out, 'index.html'))
