// Two pairs of bent boughs. Individual needles make the soft lower edge.
// The matching snow mask sits above it on a different curved surface.
import { writeFile } from 'node:fs/promises'
import { resolve } from 'node:path'
import sharp from 'sharp'
import { foliageAtlas } from './foliage-atlas.mjs'

let seed = 1056
const next = () => (seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0) / 4294967296
const rand = (a, b) => a + next() * (b - a)
const grey = (x) =>
  'rgb(' +
  Array(3)
    .fill(Math.round(Math.min(255, x)))
    .join(',') +
  ')'
function bough(variant) {
  const twigs = [],
    powder = []
  const slash = (x, y, u, v, w, col) =>
    twigs.push(
      '<path stroke="' +
        grey(col) +
        '" stroke-width="' +
        w +
        '" d="M ' +
        x +
        ' ' +
        y +
        ' L ' +
        u +
        ' ' +
        v +
        '"/>'
    )
  const tuft = (x, y, w, h, c) =>
    powder.push(
      '<ellipse cx="' + x + '" cy="' + y + '" rx="' + w + '" ry="' + h + '" fill="' + grey(c) + '"/>'
    )
  slash(128, 0, 128, 239, 9, 126)
  for (let i = 0; i < 23; i++) {
    const v = i / 23,
      base = v * 204 - 16
    for (const s of [-1, 1]) {
      const reach = (1 - v * v * 0.74) * rand(65, 92)
      const slope = rand(37, 54)
      const row = rand(0, 11) + base
      const density = rand(92, 164)
      const draw = (t) => [128 + s * reach * t, row + slope * t ** 1.42]
      const [cx, cy] = draw(1)
      slash(128, row, cx, cy, 4.5, density)
      for (let a = 0; a < 46; a++) {
        const t = next(),
          [x, y] = draw(t)
        const dx = rand(7, 26),
          dy = rand(-3, 27)
        const weight = rand(1, 3.9)
        slash(x, y, x + dx * s, y + dy, weight, rand(density, 255))
      }
      if (i % 5 !== variant) {
        // The underneath of each overhang catches blue bounce light.
        for (let a = 7; a >= 0; a--) {
          const t = a / 9,
            [x, y] = draw(t)
          const w = rand(13, 21),
            h = rand(9, 17)
          tuft(x, y + 2, w + 1, h + 3, rand(153, 189))
          tuft(x, y, w, h, rand(211, 244))
          tuft(x - 1, y - 3, w - 3, h - 3, rand(227, 255))
        }
      }
    }
  }
  for (let j = 0; j < 58; j++) {
    const i = next(),
      x = rand(-18, 18) * (1 - i)
    slash(128, 194 + 36 * i, 128 + x, 218 + 27 * i, rand(1, 4), rand(153, 233))
  }
  return [twigs, powder].map((elements) =>
    Buffer.from(
      '<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 256 256">' +
        elements.join('') +
        '</svg>'
    )
  )
}
const tiles = []
for (let i = 0; i < 2; i++) {
  for (const [j, svg] of bough(i).entries()) {
    const input = await sharp(svg).resize(248, 248).png().toBuffer()
    tiles.push({ input, left: j * 256 + 4, top: i * 256 + 4 })
  }
}
const sheet = sharp({ create: { width: 512, height: 512, channels: 4, background: '#00000000' } })
const source = await sheet.composite(tiles).raw().toBuffer()
// Reserve the upper-left patch for bark.
for (let x = 0; x < 28; x++)
  for (let y = 0; y < 28; y++) source.fill(255, (y * 512 + x) * 4, (y * 512 + x + 1) * 4)
const { bytes } = foliageAtlas(source, 512, 2)
await writeFile(resolve(import.meta.dirname, '../art/botany/balsam.ktx2'), bytes)
