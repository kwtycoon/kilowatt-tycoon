// Small, high-contrast map badges. Run node v2/tools/reactions.mjs to rebuild.
// The outside dark keyline reads against snow. The inner warm rim reads at night.
import { mkdir } from 'node:fs/promises'
import { fileURLToPath } from 'node:url'
import sharp from 'sharp'

const dir = new URL('../art/reactions/', import.meta.url)
await mkdir(dir, { recursive: true })

async function icon(name, art, size = 128) {
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="${size}" height="${size}" viewBox="0 0 100 100"
    stroke-linejoin="round" stroke-linecap="round">${art}</svg>`
  await sharp(Buffer.from(svg)).png().toFile(fileURLToPath(new URL(name + '.png', dir)))
}

const ink = '#101c30'
const ivory = '#fffdf1'
const face = (name, light, base, edge, expression) => icon(name, `
  <defs>
    <radialGradient id="gel" cx=".36" cy=".16" r=".84">
      <stop stop-color="${light}"/>
      <stop offset=".69" stop-color="${base}"/>
      <stop offset="1" stop-color="${edge}"/>
    </radialGradient>
  </defs>
  <path d="M50 4a41.5 41.5 0 0 0 -12 81.2L50 97l12-11.8A41.5 41.5 0 0 0 50 4Z"
        fill="${ink}" stroke="${ink}" stroke-width="5"/>
  <circle cx="50" cy="45" r="38" fill="url(#gel)" stroke="${ivory}" stroke-width="5"/>
  <path d="M27 25 Q36 15 51 16" fill="none" stroke="white" stroke-opacity=".62" stroke-width="3.6"/>
  <g fill="${ink}" stroke="${ink}">${expression}</g>`)

await face('happy', '#d4ffb4', '#62f3ac', '#12bc92', `
  <path d="M25 40Q32 25 39 40M61 40Q68 25 75 40" stroke-width="7.3" fill="none"/>
  <path d="M28 50Q50 56 72 50C70 78 30 78 28 50Z" stroke-width="4"/>
  <path d="M35 54Q50 57 65 54Q63 64 37 59Z" stroke="none" fill="${ivory}"/>
  <path d="M42 66Q50 61 58 66Q50 70 42 66" stroke="none" fill="#ff8577"/>`)

await face('impatient', '#fff5ad', '#ffce4b', '#ff9025', `
  <path d="M24 35L39 28M61 28L76 35" fill="none" stroke-width="6.6"/>
  <ellipse cx="35" cy="42" rx="4.6" ry="6.2"/><ellipse cx="65" cy="42" rx="4.6" ry="6.2"/>
  <path d="M33 65Q49 48 67 65" stroke-width="8" fill="none"/>`)

await face('angry', '#ffbb79', '#ff735c', '#ef3852', `
  <path d="M24 29L41 37M59 37L76 29" fill="none" stroke-width="8"/>
  <ellipse cx="35" cy="41" rx="5" ry="6"/><ellipse cx="65" cy="41" rx="5" ry="6"/>
  <path d="M31 66 Q50 43 69 66" stroke-width="8.8" fill="none"/>`)

// Shape as well as colour separates equipment from a driver's expression.
await icon('fault', `
  <defs><linearGradient id="red" x2="0" y2="1">
    <stop stop-color="#ff7737"/><stop offset=".62" stop-color="#ff3d36"/><stop offset="1" stop-color="#d6264c"/>
  </linearGradient></defs>
  <path d="M50 8L92 50L50 92L8 50Z" stroke="${ink}" stroke-width="15" fill="${ink}"/>
  <path d="M50 12L88 50L50 88L12 50Z" stroke="${ivory}" stroke-width="10" fill="none"/>
  <path d="M50 15L85 50L50 85L15 50Z" stroke="#fe5032" stroke-width="5" fill="url(#red)"/>
  <path d="M43 30Q50 27 57 30L55 53Q50 55 45 53Z" fill="${ivory}"/>
  <circle cx="50" cy="65" r="6" fill="${ivory}"/>`)

// A soft underbody light, with a darker centre for the existing contact
// shadow. The body occupies 60% × 74% of the image. Leave the corners
// transparent to avoid colouring the stripes of the neighbouring bay.
const size = 192
const light = Buffer.alloc(size * size * 4, 255)
for (let y = 0; y < size; y++) {
  for (let x = 0; x < size; x++) {
    const u = Math.abs((2 * x + 1) / size - 1) / 0.60
    const v = Math.abs((2 * y + 1) / size - 1) / 0.74
    const edge = (u ** 3.5 + v ** 3.5) ** (1 / 3.5)
    const falloff = Math.exp(-(((edge - 0.89) / 0.26) ** 2))
    light[(y * size + x) * 4 + 3] = Math.round(255 * falloff * Math.min(1, (1 - 0.74 * v) * 7))
  }
}
await sharp(light, { raw: { width: size, height: size, channels: 4 } })
  .png().toFile(fileURLToPath(new URL('pool.png', dir)))

await icon('alarm', `
  <defs>
    <radialGradient id="alarm">
      <stop stop-color="#ff3326" stop-opacity=".28"/>
      <stop offset=".4" stop-color="#ff3d25" stop-opacity=".72"/>
      <stop offset=".63" stop-color="#ff5122" stop-opacity=".98"/>
      <stop offset=".72" stop-color="#ff6b34" stop-opacity=".77"/>
      <stop offset=".85" stop-color="#ff3723" stop-opacity=".24"/>
      <stop offset="1" stop-color="#ff2d27" stop-opacity="0"/>
    </radialGradient>
  </defs>
  <circle cx="50" cy="50" r="50" fill="url(#alarm)"/>
  <g fill="none">
    <circle cx="50" cy="50" r="30" stroke="#ffe691" stroke-width="1.7"/>
    <circle cx="50" cy="50" r="37" stroke="#ffb258" stroke-width="2.4" stroke-dasharray="22 7.06" transform="rotate(5 50 50)"/>
  </g>`, 192)
