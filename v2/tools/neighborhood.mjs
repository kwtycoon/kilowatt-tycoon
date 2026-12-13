// Seamless clay brick and cast stone, with matching tangent-space normals.
// Batch::tiled projects one repeat over 2.24 m. At 768 px one pixel
// represents 2.92 mm, including in the relief used for the normal map.
import sharp from 'sharp'
import { mkdir } from 'node:fs/promises'
import { fileURLToPath } from 'node:url'

const folder = fileURLToPath(new URL('../art/neighborhood/', import.meta.url))
await mkdir(folder, { recursive: true })
const size = 768
const raw = { width: size, height: size, channels: 3 }
const rgb = new Uint8ClampedArray(size * size * 3)
const relief = new Float32Array(size * size)
const wrap = (x, n) => (x % n + n) % n
const index = (x, y) => wrap(y, size) * size + wrap(x, size)
const clamp = t => Math.max(0, Math.min(1, t))
const smooth = x => clamp(x) ** 2 * (3 - 2 * clamp(x))
const mix = (a, b, t) => a + (b - a) * t
let seed = 307
const random = () => (seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0) / 2 ** 32
const samples = Float32Array.from({ length: size * size }, () => random() - 0.5)

// Periods must divide the image in both axes. The same lattice is
// sampled for colour and elevation so embedded chips have actual relief.
function grain(x, y, px, py = px) {
  const u = x / px, v = y / py
  const i = Math.floor(u), j = Math.floor(v)
  const at = (a, b) => samples[wrap(b, size / py) * size + wrap(a, size / px)]
  const row = y => mix(at(i, y), at(i + 1, y), smooth(u - i))
  return mix(row(j), row(j + 1), smooth(v - j))
}

// Stagger the headers. Small offsets in the bedding vary from course
// to course, but the two bricks on each side of a joint share the edge.
const tones = [[163, 81, 59], [171, 85, 56], [174, 93, 68], [139, 69, 57], [186, 98, 66], [149, 75, 52]]
const clay = Array.from({ length: 8 * 24 }, () => ({
  color: tones[Math.floor(random() * tones.length)],
  thickness: random() * 0.81,
  fired: random() - 0.5,
  offset: random() * 4 - 2,
}))
const joint = Array.from({ length: 24 }, () => ({ run: random() * 3 - 1.5, rise: random() * 1.36 - 0.68 }))
const mortar = [162, 147, 128]
const block = (row, col) => clay[wrap(row, 24) * 8 + wrap(col, 8)]

function brick(x, y, pixel) {
  const grit = samples[pixel]
  const trowel = grain(x + 151, y, 12, 4)
  const cloud = grain(x, y, 48)
  const stone = grain(x, y, 3)
  const v = y + 0.87 * trowel + grain(x, y, 96, 32)
  const row = Math.floor(v / 32)
  const jointY = joint[wrap(row, 24)]
  const u = x + 48 * (row & 1) + jointY.run + grain(x, y, 8) + 0.53 * stone
  const col = Math.floor(u / 96)
  const unit = block(row, col)
  const left = wrap(u, 96), down = wrap(v, 32)
  const dx = Math.min(left - unit.offset, 96 - left + block(row, col + 1).offset)
  const dy = Math.min(down - jointY.rise, 32 - down + joint[wrap(row + 1, 24)].rise)
  const chip = 2.6 * smooth((grain(x - 53, y, 4) - 0.213) / 0.257)
  const edge = Math.min(dx, dy) - 0.53 * grit - chip
  const body = smooth((edge - 0.98) / 1.43)
  const bevel = smooth((edge - 0.61) / 3.15)
  const pore = smooth((stone + 0.24 * grit - 0.339) * 7.6)
  const lime = smooth((grain(x, y, 12, 24) * 0.73 + cloud * 0.57 - 0.192) * 4.2)
  const light = 12 * grit + 16 * stone + 17 * trowel + 24 * cloud + 15 * unit.fired
    - 28 * pore + 22 * lime - 14 * (1 - bevel)
  const bed = 15 * grain(x, y, 6) + 26 * grit - 37 * pore
  for (let c = 0; c < 3; c++) {
    rgb[pixel * 3 + c] = mix(mortar[c] + bed, unit.color[c] + light, body)
  }
  relief[pixel] = bevel * (1.14 + unit.thickness) + 0.16 * grit + 0.39 * stone
    + 0.38 * trowel + 0.61 * cloud - 0.47 * pore
}

function castStone(x, y, pixel) {
  const dust = samples[pixel]
  const pebble = grain(x, y, 3)
  const fines = grain(x, y, 6)
  const cloud = grain(x, y, 24) + 1.17 * grain(x, y, 64) + grain(x, y, 192)
  const voids = smooth((pebble - 0.18 * dust - 0.335) * 7.22)
  const flecks = smooth((dust * 0.35 + grain(x + 25, y, 2) - 0.28) * 6.14)
  const brightness = 229 + 12 * dust + 12 * pebble + 12 * fines + 22 * cloud - 42 * voids - 23 * flecks
  rgb.fill(brightness, pixel * 3, pixel * 3 + 3)
  relief[pixel] = 0.123 * dust + 0.202 * pebble + 0.32 * fines + 0.44 * cloud - 0.39 * voids + 0.13 * flecks
}

for (const [name, surface] of [['stone', castStone], ['brick', brick]]) {
  for (let y = 0; y < size; y++) {
    for (let x = 0; x < size; x++) surface(x, y, index(x, y))
  }
  await sharp(rgb, { raw }).png().toFile(folder + name + '.png')
  for (let y = 0; y < size; y++) {
    for (let x = 0; x < size; x++) {
      const dx = relief[index(x - 1, y)] - relief[index(x + 1, y)]
      const dy = relief[index(x, y + 1)] - relief[index(x, y - 1)]
      const scale = 127 / Math.hypot(dx, dy, 2)
      rgb.set([128 + scale * dx, 128 + scale * dy, 128 + scale * 2], 3 * index(x, y))
    }
  }
  await sharp(rgb, { raw }).png().toFile(folder + name + '-normal.png')
}
