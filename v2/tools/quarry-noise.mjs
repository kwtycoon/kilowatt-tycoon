// Tileable fields shared by the rock face, rolled steel and poured concrete.
const wrap = (x, n) => ((x % n) + n) % n
const hash = (x, y, salt) => {
  let u = Math.imul(x ^ salt, 0x9e3779b1) ^ Math.imul(y, 0x21f0aaad)
  u = Math.imul(u ^ (u >>> 15), 0x85ebca6b)
  u = Math.imul(u ^ (u >>> 13), 0xc2b2ae35)
  return ((u ^ (u >>> 16)) >>> 0) / 4294967296
}
const mix = (a, b, t) => a + (b - a) * t
const smooth = t => t * t * (3 - 2 * t)
function noise (x, y, w, h, seed = 97) {
  const i = Math.floor(x * w)
  const j = Math.floor(y * h)
  const u = smooth(x * w - i)
  const v = smooth(y * h - j)
  const get = (a, b) => hash(wrap(a, w), wrap(b, h), seed)
  return mix(mix(get(i, j), get(i + 1, j), u),
    mix(get(i, j + 1), get(i + 1, j + 1), u), v) - 0.5
}

export { wrap, hash, smooth, mix, noise }
