// Vector masters for the overhead view. Regenerate with node v2/tools/frostpeak-sprites.mjs.
import sharp from 'sharp'
import { resolve } from 'node:path'

const save = (name, w, h, art) =>
  sharp(
    Buffer.from(
      `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}" viewBox="0 0 ${w} ${h}">${art}</svg>`
    )
  )
    .png()
    .toFile(resolve(import.meta.dirname, '../../assets', name + '.png'))
const orange = '#ff6524',
  navy = '#172432'
const bar = (x, y, w, h, fill, rx = 0) =>
  `<rect x="${x}" y="${y}" width="${w}" height="${h}" fill="${fill}" rx="${rx}"/>`
const path = (d, fill) => `<path d="${d}" fill="${fill}"/>`
const repeat = (n, f) => Array.from({ length: n }, (_, i) => f(i)).join('')
const mirror = (art) => art + `<g transform="translate(88) scale(-1 1)">${art}</g>`
const snow =
  bar(0, 0, 64, 64, '#d7e7f0') +
  repeat(16, (i) => bar(0, i * 4, 64, 1, '#ebf5f9')) +
  repeat(65, (i) => bar((i * 73) % 64, (i * i + i * 45) % 64, 2, 1, '#bacfdc'))
await save(
  'world/tiles/tile_snow_trail',
  64,
  64,
  snow +
    bar(0, 21, 64, 2, '#c6d9e8') +
    bar(0, 42, 64, 2, '#c6d9e8') +
    repeat(16, (i) => bar(i * 4, 29, 1.5, 7, '#b8d1e1'))
)
await save(
  'world/tiles/tile_sled_bay',
  64,
  64,
  snow +
    repeat(2, (i) => bar(8 + 45 * i, 4, 3, 56, '#29759c', 1)) +
    path('M18 23 L32 8 46 23 38 23 32 17 26 23Z', '#29759c') +
    path('M33 22 L22 44 30 44 27 57 43 36 34 36 39 22Z', '#ed5c26')
)
await save(
  'vehicles/vehicle_snowmobile',
  88,
  192,
  bar(28, 77, 32, 113, navy, 7) +
    repeat(16, (i) => bar(26, 96 + i * 6, 36, 3, '#38414f')) +
    mirror(
      bar(2, 3, 10, 82, navy, 5) +
        bar(4, 6, 5, 20, orange, 2) +
        path('M6 39 L32 45 32 65 6 50Z', '#536578') +
        path('M7 43 L27 48 27 52 7 47Z', '#e2ebf1')
    ) +
    path('M17 87 L20 34 Q44 1 68 34 L71 87 61 136 27 136Z', navy) +
    path('M18 75 L22 33 Q44 6 66 33 L70 75 54 120 34 120Z', orange) +
    path('M22 41 L44 28 66 41 59 45 44 39 29 45Z', '#fffcdb') +
    path('M22 56 Q44 39 66 56 L56 83 32 83Z', '#30516e') +
    path('M24 57 Q44 42 64 57 L35 59Z', '#b0dcec') +
    bar(19, 81, 50, 5, navy, 2) +
    mirror(bar(15, 81, 13, 7, '#364653', 2)) +
    bar(28, 90, 32, 71, '#3c4c59', 10) +
    bar(31, 91, 26, 61, navy, 8) +
    repeat(6, (i) => bar(32, 108 + i * 6, 24, 2, '#334551')) +
    bar(29, 158, 30, 8, orange, 3) +
    bar(35, 161, 18, 4, '#ff2934', 2)
)
