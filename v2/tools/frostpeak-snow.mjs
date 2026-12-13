// Seamless wind-packed snow. The same height field drives the low contrast
// albedo on the browser and micro-relief for the native camera.
import sharp from 'sharp'
import { resolve } from 'node:path'

const n = 384
const height = new Float32Array(n * n)
let seed = 72891
const random = () => (seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0) / 2 ** 32 - 0.5
const smooth = (t) => t * t * (3 - 2 * t)
const lerp = (a, b, t) => a + (b - a) * t
for (const [nx, ny, weight] of [
  [4, 8, 0.42],
  [8, 28, 0.25],
  [35, 60, 0.17],
  [80, 110, 0.1],
  [175, 213, 0.08],
]) {
  const data = Float32Array.from({ length: nx * ny }, random)
  const at = (x, y) => data[((x + nx) % nx) + (y % ny) * nx]
  for (let y = 0; y < n; y++) {
    for (let x = 0; x < n; x++) {
      const u = (x * nx) / n + 0.34 * Math.sin((2 * Math.PI * y) / n),
        v = (y * ny) / n
      const i = Math.floor(u),
        j = Math.floor(v)
      const row = (r) => lerp(at(i, r), at(i + 1, r), smooth(u - i))
      height[y * n + x] += weight * lerp(row(j), row(j + 1), smooth(v - j))
    }
  }
}
const sample = (x, y) => height[((n + y) % n) * n + ((n + x) % n)]
const color = Buffer.alloc(n * n * 3),
  normal = Buffer.alloc(n * n * 3)
for (let y = 0; y < n; y++) {
  for (let x = 0; x < n; x++) {
    const i = (y * n + x) * 3
    const v = sample(x, y) * 49 + 237 + random() * 10
    const a = (sample(x - 1, y) - sample(x + 1, y)) * 2.4 + random() * 0.068
    const b = (sample(x, y + 1) - sample(x, y - 1)) * 2.4 + random() * 0.068
    const z = 127 / Math.hypot(a, b, 1)
    color[i] = Math.min(255, v)
    color[i + 1] = Math.min(255, v + 4)
    color[i + 2] = Math.min(255, v + 9)
    normal[i] = 128 + z * a
    normal[i + 1] = 128 + z * b
    normal[i + 2] = 128 + z
  }
}
for (const [name, input] of [
  ['snow', color],
  ['snow-normal', normal],
]) {
  await sharp(input, { raw: { width: n, height: n, channels: 3 } })
    .png({ compressionLevel: 9 })
    .toFile(resolve(import.meta.dirname, '../art/neighborhood', name + '.png'))
}
