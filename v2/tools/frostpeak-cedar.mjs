// Quartersawn cedar, with narrow dark latewood and deflected grain around
// knots. Use wrapped distances and integral ring counts for seamless beams.
import sharp from 'sharp'
import { resolve } from 'node:path'

const n = 384,
  tau = Math.PI * 2
const wood = new Float32Array(n * n)
const knots = [
  [0.138, 0.591, 0.079],
  [0.764, 0.12, 0.06],
  [0.61, 0.9, 0.114],
  [0.43, 0.337, 0.047],
]
const wrap = (v) => v - Math.round(v)
for (let y = 0; y < n; y++) {
  for (let x = 0; x < n; x++) {
    const u = x / n,
      v = y / n
    let h = v + 0.0042 * Math.sin(tau * (u * 2 + v)) + 0.003 * Math.cos(tau * (u + v * 4))
    let knot = 0
    for (const [cx, cy, r] of knots) {
      const dx = wrap(u - cx) / r,
        dy = (wrap(v - cy) * 1.98) / r
      const d = Math.hypot(dx, dy)
      h -= 0.023 * dy * Math.exp(-d * d * 0.74)
      knot += Math.exp(-d * d * 7) * (1 + 0.35 * Math.cos(51 * d))
    }
    const growth = h * tau * 48 + Math.cos(tau * h * 11 + Math.sin(tau * u))
    const band = Math.pow(0.5 + 0.5 * Math.sin(growth), 6)
    const split = Math.pow(0.5 + 0.5 * Math.cos(tau * (h * 131 + 2 * u)), 4)
    const grain = 0.17 * Math.cos(32 * tau * h) + 0.123 * Math.sin(8 * tau * h)
    wood[x + n * y] = grain - band * 0.44 - 0.22 * split - knot
  }
}
const at = (x, y) => wood[((y + n) % n) * n + ((x + n) % n)]
const albedo = Buffer.alloc(n * n * 3),
  normal = Buffer.alloc(n * n * 3)
for (let y = 0; y < n; y++) {
  for (let x = 0; x < n; x++) {
    const i = (x + y * n) * 3
    const c = Math.min(254, 237 + 61 * at(x, y))
    const a = (at(x - 1, y) - at(x + 1, y)) * 0.38
    const b = (at(x, y + 1) - at(x, y - 1)) * 0.38
    const k = 127 / Math.hypot(a, b, 1)
    albedo[i] = c + 1
    albedo[i + 1] = c
    albedo[i + 2] = c - 5
    normal[i] = 128 + a * k
    normal[i + 1] = 128 + b * k
    normal[i + 2] = 128 + k
  }
}
for (const [name, data] of [
  ['cedar', albedo],
  ['cedar-normal', normal],
]) {
  await sharp(data, { raw: { width: n, height: n, channels: 3 } })
    .png({ compressionLevel: 9 })
    .toFile(resolve(import.meta.dirname, '../art/neighborhood', name + '.png'))
}
