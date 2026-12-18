// The outfitter on Mallard's hat is fictional. Draw the two badges in
// thread colours, using the game font and a single southbound bird.
import { readFile } from 'node:fs/promises'
import { resolve } from 'node:path'
import { chromium } from 'playwright'
import sharp from 'sharp'

async function sew({ font, fr }) {
  const type = await new FontFace('Lato', 'url(data:font/ttf;base64,' + font + ')').load()
  document.fonts.add(type)
  const canvas = document.createElement('canvas')
  canvas.width = canvas.height = 2048
  const g = canvas.getContext('2d')
  g.scale(2.048, 2.048)
  g.translate(500, 500)
  g.lineJoin = g.lineCap = 'round'
  const cream = '#fff2d1',
    ink = '#132735',
    pine = '#105553',
    sky = '#87c3cc'
  const gold = '#ffb02e',
    red = '#b61926'
  function disk(r, fill, x = 0, y = 0) {
    g.fillStyle = fill
    g.beginPath()
    g.arc(x, y, r, 0, 2 * Math.PI)
    g.fill()
  }
  function shape(d, fill, stroke, width) {
    const p = new Path2D(d)
    if (stroke) {
      g.strokeStyle = stroke
      g.lineWidth = width
      g.stroke(p)
    }
    g.fillStyle = fill
    g.fill(p)
  }
  function stitches(r, n, length, w, color) {
    g.save()
    g.strokeStyle = color
    g.lineWidth = w
    for (let i = 0; i < n; ++i) {
      g.rotate((2 * Math.PI) / n)
      g.beginPath()
      g.moveTo(-length / 2, -r)
      g.lineTo(length / 2, -r - 1)
      g.stroke()
    }
    g.restore()
  }
  function lettering(s, size, radius, angle, sign) {
    g.font = size + 'px Lato'
    g.textAlign = 'center'
    g.fillStyle = g.strokeStyle = ink
    g.lineWidth = size * 0.054
    const widths = [...s].map((c) => g.measureText(c).width)
    const span = (angle * Math.PI) / 180
    const pad = (radius * span - widths.reduce((a, b) => a + b, 0)) / (s.length - 1)
    let cursor = -0.5 * span
    for (let i = 0; i < s.length; i++) {
      g.save()
      g.rotate(sign * (cursor + (0.5 * widths[i]) / radius))
      const y = -sign * radius + size * 0.356
      g.strokeText(s[i], 0, y)
      g.fillText(s[i], 0, y)
      g.restore()
      cursor += (widths[i] + pad) / radius
    }
  }

  g.fillStyle = red
  g.fillRect(-500, -500, 1000, 1000)
  disk(482, '#801625')
  disk(471, cream)
  disk(452, red)
  disk(445, cream)
  disk(307, red)
  disk(294, cream)
  disk(283, ink)
  stitches(436, 143, 10, 3, '#d6b68d')
  // Twin gold chevrons point down between the words.
  for (const x of [-378, 378]) {
    g.save()
    g.translate(x, 0)
    for (let i = 0; i < 2; i++) {
      shape('M-47 -36 L0 -15 L47 -36 V-10 L0 12 L-47 -10 Z', red)
      g.translate(0, 38)
    }
    g.restore()
  }
  lettering(fr ? 'CANARD DU NORD' : 'CANADA DUCK', fr ? 94 : 114, 373, 150, 1)
  lettering(fr ? 'CAP AU SUD' : 'SOUTHBOUND DIVISION', fr ? 108 : 76, 374, fr ? 126 : 154, -1)
  g.save()
  g.beginPath()
  g.arc(0, 0, 266, 0, 2 * Math.PI)
  g.clip()
  disk(270, sky)
  disk(171, gold, 92, -95)
  shape('M-300 -21 L-190 -124 L-98 -56 L49 -114 L132 -22 L229 -102 L285 -38 V299 H-300 Z', cream)
  shape('M-292 86 L-192 -91 L-152 -15 L-40 30 L59 -75 L135 8 L240 -72 L288 28 V275 H-300 Z', '#487c89')
  shape('M-300 150 Q-224 74 -85 125 T280 69 V300 H-300 Z', pine)
  for (const [x, y, s] of [
    [-207, 119, 34],
    [-79, 152, 92],
    [31, 204, 109],
    [127, 135, 82],
    [-84, 231, 46],
  ]) {
    shape('M' + x + ' ' + y + ' q' + s + ' -18 ' + s * 1.62 + ' 0 q-' + s + ' 15 -' + s * 1.62 + ' 0', cream)
  }
  g.restore()

  // A gold bill, bottle-green head and a white collar. One wing sweeps
  // across the sun, the other passes behind the neck.
  const bird =
    'M-223 6 L-123 9 L-77 -16 Q-115 -46 -140 -90 L-174 -167 L-113 -147 L-160 -216 Q-13 -192 58 -66 L82 -47 Q115 -102 164 -87 Q197 -79 202 -51 L258 -30 L252 -17 L190 -14 Q162 7 127 5 Q93 12 62 60 Q2 133 -136 74 L-198 93 L-167 54 Z'
  shape(bird, ink, cream, 29)
  shape('M-140 -198 Q-2 -169 52 -69 L20 -74 Q-68 -94 -140 -198', pine)
  shape('M-153 -149 Q-7 -109 48 -15 Q-54 25 -111 -65 L-44 -39 Q-121 -85 -153 -149', cream)
  shape('M-84 -83 Q-23 -75 13 -22 Q-36 -39 -84 -83', red)
  shape('M-150 37 Q-87 20 -71 10 Q-38 30 -1 21 L-10 72 Q-82 97 -150 37', cream)
  shape('M-53 33 L4 5 Q30 -13 71 -21 L93 2 Q31 105 -26 73 Z', '#ac3924')
  shape('M57 -26 L79 -35 L106 1 L85 24 Z', cream)
  shape('M83 -35 Q128 -95 168 -69 Q206 -46 171 -20 Q138 -5 106 -10 Z', pine)
  shape('M181 -48 L248 -28 L182 -25 Z', gold)
  disk(9, cream, 159, -51)
  disk(5, ink, 161, -51)
  return canvas.toDataURL('image/png').split(',')[1]
}
const out = resolve(import.meta.dirname, '../art/operators')
const font = (await readFile(resolve(out, '../Lato-Bold.ttf'))).toString('base64')
const browser = await chromium.launch({ headless: true, args: ['--mute-audio', '--disable-gpu'] })
try {
  const page = await browser.newPage()
  for (const lang of ['en', 'fr-CA']) {
    const png = await page.evaluate(sew, { font, fr: lang === 'fr-CA' })
    await sharp(Buffer.from(png, 'base64'))
      .resize(512)
      .removeAlpha()
      .jpeg({ quality: 94, chromaSubsampling: '4:4:4', mozjpeg: true })
      .toFile(resolve(out, 'duck-' + lang + '.jpg'))
  }
} finally {
  await browser.close()
}
