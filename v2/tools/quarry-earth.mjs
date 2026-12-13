// Periodic strata, fissures and stone fines. Both maps come from the
// same height field, so the normals follow the seams in the exposed face.
import sharp from 'sharp'
import { resolve } from 'node:path'

const root = resolve(import.meta.dirname, '../art/neighborhood')
const N = 768
import { wrap, hash, noise } from './quarry-noise.mjs'

// Distance to two nearest inclusions. The ridge of the difference
// creates mineral veins without seams at the edges of the tile.
function fault (x, y, w, h) {
  const a = x * w
  const b = y * h
  let near = 1e3
  let far = 1e3
  for (let j = Math.floor(b) - 1; j <= Math.floor(b) + 1; j++) {
    for (let i = Math.floor(a) - 1; i <= Math.floor(a) + 1; i++) {
      const u = wrap(i, w)
      const v = wrap(j, h)
      const dx = i + 0.12 + hash(u, v, 198) * 0.76 - a
      const dy = j + 0.12 + hash(u, v, 40) * 0.76 - b
      const r = dx * dx + dy * dy
      if (r < near) {
        far = near
        near = r
      } else if (r < far) {
        far = r
      }
    }
  }
  return Math.sqrt(far) - Math.sqrt(near)
}

function surface (u, v) {
  const grain = noise(u, v, 373, 448)
  const rubble = noise(u, v, 146, 192, 291)
  const chips = noise(u, v, 69, 86)
  const wind = noise(u, v, 4, 9)
  const x = u + noise(u, v, 12, 17) * 0.027 + rubble * 0.008
  const y = v + wind * 0.042 + noise(u, v, 23, 9) * 0.011 + chips * 0.004
  const layers = noise(x, y, 4, 61) * 0.28 + noise(x, y, 13, 153) * 0.18
  const cleavage = Math.max(0, 1 - fault(x, y, 7, 11) * 14) ** 1.54
  const loose = Math.min(1, fault(x, y, 37, 61) * 3.5) - 0.6
  const seams = Math.max(0, noise(x, y, 3, 38, 850) - 0.15)
  const mass = noise(x, y, 17, 19) * 0.52 + noise(x, y, 6, 9) * 0.67
  const face = mass + layers + 0.25 * chips + 0.13 * rubble + 0.08 * grain + 0.11 * loose
  const height = face - 0.157 * cleavage - seams * 0.54
  const value = 211 + 98 * face - 57 * cleavage - 123 * seams + 29 * grain + 12 * wind
  return [value, height]
}

const gray = Buffer.alloc(N * N)
const normal = Buffer.alloc(N * N * 3)
const heights = new Float32Array(N * N)
const byte = x => Math.max(0, Math.min(255, Math.round(x)))
for (let j = 0; j < N; j++) {
  for (let i = 0; i < N; i++) {
    const [albedo, z] = surface(i / N, j / N)
    gray[j * N + i] = byte(albedo)
    heights[j * N + i] = z
  }
}
const z = (i, j) => heights[wrap(j, N) * N + wrap(i, N)]
for (let j = 0; j < N; j++) {
  for (let i = 0; i < N; i++) {
    const k = (j * N + i) * 3
    const dx = 6.4 * (z(i - 1, j) - z(i + 1, j))
    const dy = 6.4 * (z(i, j + 1) - z(i, j - 1))
    const size = 127 / Math.hypot(dx, dy, 1)
    normal[k] = byte(128 + dx * size)
    normal[k + 1] = byte(128 + dy * size)
    normal[k + 2] = byte(128 + size)
  }
}
const texture = (data, channels) => sharp(data, { raw: { width: N, height: N, channels } })
await texture(gray, 1).png({ compressionLevel: 9 }).toFile(resolve(root, 'quarry.png'))
await texture(normal, 3).png({ compressionLevel: 9 }).toFile(resolve(root, 'quarry-normal.png'))
