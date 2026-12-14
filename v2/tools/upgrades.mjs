// Rebuild the in-game station upgrade cards from the real renderer.
// First run v2/tools/verify-live.sh parking cast.
import { mkdir } from 'node:fs/promises'
import { resolve } from 'node:path'
import sharp from 'sharp'

const directory = resolve(import.meta.dirname, '../art/upgrades')
await mkdir(directory, { recursive: true })
const scenes = [
  ['blitz', 'parking/row', .43],
  ['marketing', 'parking/night', .38],
  ['pricing', 'parking/console', .57],
  ['load', 'parking/ac', .31],
  ['power', 'parking/station', .42],
  ['detect', 'parking/ultra', .47],
  ['optimize', 'technician', .5],
  ['firewall', 'hacker', .43],
  ['soc', 'hacker-portrait', .54],
]
for (const [card, source, focus] of scenes) {
  const frame = sharp(resolve(import.meta.dirname, '../captures', source + '.png'))
  const { width, height } = await frame.metadata()
  const h = Math.round(width * 228 / 568)
  const top = Math.max(0, Math.min(height - h, Math.round(focus * height - h / 2)))
  await frame.extract({ left: 0, top, width, height: h }).resize(1136, 456)
    .jpeg({ quality: 91, mozjpeg: true }).toFile(resolve(directory, card + '.jpg'))
}
