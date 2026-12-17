// A shared, tileable wear layer. Paint, bare steel, concrete and clay
// still get the colour of the object beneath. Normal maps are generated
// from the same relief and only requested by the native material.
import sharp from 'sharp'
import { resolve } from 'node:path'
import { wrap, hash, smooth, noise } from './quarry-noise.mjs'

const root = resolve(import.meta.dirname, '../art/neighborhood')
const byte = x => Math.min(255, Math.max(0, Math.round(x)))
const clamp = x => Math.min(1, Math.max(0, x))
const ramp = (x, a, b) => smooth(clamp((x - a) / (b - a)))

async function finish (name, n, scale, field, marks) {
  const grey = new Float32Array(n * n)
  const height = new Float32Array(n * n)
  const at = (i, j) => wrap(i, n) + wrap(j, n) * n
  for (let j = 0; j < n; j++) {
    for (let i = 0; i < n; i++) {
      const [value, depth] = field(i / n, j / n, hash(i, j, 16) - 0.5)
      grey[at(i, j)] = value
      height[at(i, j)] = depth
    }
  }
  // Swept scratches and spalled grit. Short cuts carry bright edges
  // where fresh metal is exposed, deep cuts accumulate dark material.
  const stroke = (x, y, angle, length, width, shade, depth) => {
    const dx = Math.cos(angle)
    const dy = Math.sin(angle)
    for (let i = 0; i <= Math.ceil(length); ++i) {
      const a = i / (length + 1)
      const radius = width * (0.27 + 0.73 * Math.sin(a * Math.PI))
      for (let k = -Math.ceil(radius); k <= Math.ceil(radius); k++) {
        const p = at(Math.round(x + i * dx - k * dy), Math.round(y + i * dy + k * dx))
        const t = clamp(1.25 - Math.abs(k / radius)) * (0.45 + 0.55 * hash(p, k, 300))
        grey[p] += t * shade
        height[p] += t * depth
      }
    }
  }
  marks(stroke, n)
  const rgb = Buffer.alloc(n * n * 3)
  for (let j = 0; j < n; j++) {
    for (let i = 0; i < n; i++) {
      const dx = (height[at(i - 1, j)] - height[at(i + 1, j)]) * scale
      const dy = (height[at(i, j + 1)] - height[at(i, j - 1)]) * scale
      const k = at(i, j) * 3
      const size = 127 / Math.hypot(dx, dy, 1)
      rgb[k] = byte(128 + dx * size)
      rgb[k + 1] = byte(128 + dy * size)
      rgb[k + 2] = byte(128 + size)
    }
  }
  const image = (data, channels) => sharp(data, { raw: { width: n, height: n, channels } })
  await image(Buffer.from(grey.map(byte)), 1).toColourspace('b-w').png({ compressionLevel: 9 }).toFile(resolve(root, name + '.png'))
  await image(rgb, 3).png({ compressionLevel: 9 }).toFile(resolve(root, name + '-normal.png'))
}

function wear (u, v, grit) {
  const film = noise(u, v, 5, 9, 438) + noise(u, v, 18, 11, 39) * 0.47
  const flakes = noise(u, v, 68, 62, 302) + 0.31 * noise(u, v, 150, 155, 17)
  const water = noise(u + film * 0.0018, v, 171, 7, 61) * 0.42 + noise(u, v, 43, 5, 91)
  const oxide = ramp(water + film * 0.61 + flakes * 0.26, 0.09, 0.9)
  const pock = ramp(0.15 * film - 0.36 * flakes + grit, 0.494, 0.63)
  const chip = ramp(film * 0.58 + flakes + grit * 0.14, 0.578, 0.713)
  return [242 - oxide * 82 - pock * 49 - chip * 106 + grit * 17 + flakes * 19 + film * 23,
    0.091 * flakes + 0.03 * grit - chip * 0.23 - pock * 0.14 + 0.21 * film + 0.046 * water]
}

function abrasion (stroke, n) {
  for (let i = 1; i <= 552; i++) {
    const x = hash(i, 0, 1) * n
    const y = hash(i, 0, 2) * n
    const angle = (hash(i, 0, 3) - 0.5) * 0.58
    const length = 2 + 134 * hash(i, 0, 4) ** 6
    const width = 0.52 + 0.97 * hash(i, 0, 5)
    stroke(x, y, angle, length, width, -21 - 71 * hash(i, 0, 6), -0.131)
    stroke(x, y + width, angle, length, 0.65, 44, 0.066)
  }
  for (let i = 1; i <= 85; i++) {
    stroke(hash(i, 3, 5) * n, hash(i, 3, 7) * n, Math.PI * 0.5 + 0.014 * hash(i, 4, 2),
      6 + hash(i, 3, 8) ** 2 * 81, 1 + hash(i, 4, 6) ** 2 * 5, -32, 0.002)
  }
}

function apron (u, v, grit) {
  const cloud = noise(u, v, 7, 7, 98) + noise(u, v, 17, 19, 43) * 0.56
  const dust = noise(u, v, 37, 43, 329) + noise(u, v, 96, 103, 11) * 0.43
  const fines = noise(u, v, 161, 165, 813)
  const pores = ramp(0.18 * cloud + 0.24 * dust + grit + 0.24 * fines, 0.424, 0.623)
  const ridges = 0.35 * noise(u, v + dust * 0.001, 5, 273, 78)
  return [235 + 21 * cloud + 18 * dust + 20 * grit + 15 * fines + ridges * 33 - 65 * pores,
    0.03 * grit + 0.144 * fines - 0.32 * pores + 0.23 * dust + 0.22 * ridges]
}

function pits (stroke, n) {
  for (let i = 1; i <= 1534; i++) {
    const r = 1 + 5 * hash(i, 11, 391) ** 8
    stroke(n * hash(i, 11, 4), n * hash(i, 11, 7), 3.1 * hash(i, 12, 4), 1.37 * r, r, -42, -0.23)
  }
}

await finish('mill', 512, 1.08, wear, abrasion)
await finish('apron', 640, 0.73, apron, pits)

