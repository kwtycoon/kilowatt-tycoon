// Left-hand title plate for the last two shots. Match the Service Shift
// branding, with the game still running full height on the right.
import { readFile, writeFile } from 'node:fs/promises'
import { resolve } from 'node:path'
import { chromium } from 'playwright'
import sharp from 'sharp'

const asset = file => resolve(import.meta.dirname, '../../assets', file)

export async function endCard (file, french, scale) {
  const mark = await sharp(asset('ui/logo_full.png')).trim().resize(1250).png().toBuffer()
  const font = await readFile(asset('logokit/Fonts/Unbounded-VariableFont_wght.ttf'))
  const browser = await chromium.launch({ headless: true, args: ['--mute-audio', '--disable-gpu'] })
  try {
    const page = await browser.newPage()
    const image = await page.evaluate(draw, {
      french, mark: mark.toString('base64'), font: font.toString('base64')
    })
    const png = Buffer.from(image.split(',')[1], 'base64')
    if (scale === 2) await writeFile(file, png)
    else await sharp(png).resize(1024).png().toFile(file)
  } finally {
    await browser.close()
  }
}

async function draw ({ french, mark, font }) {
  const label = new FontFace('Unbounded', 'url(data:font/ttf;base64,' + font + ')', { weight: '100 900' })
  document.fonts.add(await label.load())
  const logo = new Image()
  logo.src = 'data:image/png;base64,' + mark
  await logo.decode()
  const canvas = document.createElement('canvas')
  canvas.width = 2048
  canvas.height = 2160
  const g = canvas.getContext('2d')
  g.scale(2, 2)
  g.lineJoin = 'round'
  const group = fn => { g.save(); fn(); g.restore() }
  const ramp = (gradient, stops) => {
    for (const [i, stop] of stops.entries()) {
      const [key, color] = Array.isArray(stop) ? stop : [i / (stops.length - 1), stop]
      gradient.addColorStop(key, color)
    }
    return gradient
  }
  const vertical = (h, ...colors) => ramp(g.createLinearGradient(0, 0, 0, h), colors)
  const path = (shape, fill, stroke, weight = 1) => {
    const p = new Path2D(shape)
    if (fill) { g.fillStyle = fill; g.fill(p) }
    if (stroke) { g.strokeStyle = stroke; g.lineWidth = weight; g.stroke(p) }
  }
  function shadow (dy, blur) {
    g.shadowColor = '#000818c4'
    g.shadowBlur = blur * 2
    g.shadowOffsetY = dy * 2
  }
  function type (line, face, x, y, width, height, space, paint) {
    group(() => {
      g.font = face
      g.letterSpacing = space + 'px'
      const box = g.measureText(line)
      const asc = box.actualBoundingBoxAscent
      const sx = width / (box.actualBoundingBoxLeft + box.actualBoundingBoxRight)
      const sy = height / (asc + box.actualBoundingBoxDescent)
      g.translate(x, y)
      g.scale(sx, sy)
      const print = (ink, outline = null, thickness = 0, dx = 0, dy = 0) => {
        const left = box.actualBoundingBoxLeft + dx / sx
        const baseline = asc + dy / sy
        if (outline) {
          g.lineWidth = 2 * thickness / (sx + sy)
          g.strokeStyle = outline
          g.strokeText(line, left, baseline)
        }
        if (ink) { g.fillStyle = ink; g.fillText(line, left, baseline) }
      }
      paint(print, (...colors) => vertical(height / sy, ...colors))
    })
  }
  function title (line, y, height, gold) {
    type(line, '240px Impact, sans-serif', 89, y, 693, height, gold ? 7 : 5, (p, fill) => {
      const depth = gold ? 21 : 16
      const edge = gold ? fill('#a74008', '#f17e09', '#a43f06', '#7e2901')
        : fill('#76e2ff', '#2374ae', '#49adea', '#155181')
      const face = gold ? fill('#fffdb5', [0.12, '#fff170'], [0.48, '#ffdb2d'], [0.53, '#ffbe0b'], [0.94, '#ff9613'], '#ffda3d')
        : fill('#fff', [0.49, '#fffef8'], [0.54, '#d3efff'], '#fff')
      group(() => { shadow(12, 14); p('#031328', '#031328', 32, -4, depth + 3) })
      p('#09264b', fill('#62cfff', '#134b79', '#051b3d'), 26, 0, -1)
      p('#0d3054', '#061731', 23, -2, 7)
      for (let z = depth; z >= 0; z--) p(edge, edge, 3.5, -0.31 * z, z)
      p(face, gold ? '#aa410a' : '#236690', 5, 0, 4)
      p(face, gold ? '#ffb90a' : '#7fc7ec', 4, 1, 2)
      p(face, gold ? '#fff99a' : '#fff', 3.5, 0, -1)
    })
  }
  function ribbon () {
    const tail = vertical(127, '#a21124', '#ff331b', '#8c0e20')
    for (const x of [-1, 1]) group(() => {
      g.scale(x, 1)
      path('M266 44 L344 33 L323 79 L368 117 L258 120 Z', tail, '#770c16', 4)
      path('M282 91 L258 120 L205 77Z', '#680f19')
    })
    const face = 'M-298 12 Q-4 -9 298 12 L289 99 Q-4 78 -289 99Z'
    group(() => {
      shadow(7, 8)
      path(face, vertical(101, '#ffc359', '#ff4328', '#eb1823', '#bf101c', '#ff6124'), '#750f1c', 5)
    })
    path('M-296 17 Q-4 -4 296 17 M-286 93 Q-4 73 286 93', null, '#ffcd80', 2.5)
    for (const x of [-261, 261]) {
      const points = Array.from({ length: 10 }, (_, i) => {
        const theta = Math.PI * (0.2 * i - 0.5)
        const radius = i % 2 ? 9 : 20
        return [x + radius * Math.cos(theta), 51 + radius * Math.sin(theta)]
      })
      path('M' + points.join(' L') + 'Z', vertical(67, '#fffeb9', '#ffbf0a'), '#b44908', 1.7)
    }
    type(french ? 'JOUE GRATUITEMENT' : 'PLAY FOR FREE TODAY', '900 64px Unbounded', -224, 27, 448, 38, 1.1, p => {
      p('#671013', null, 0, 4)
      p('#fffbe6')
    })
  }
  g.fillStyle = ramp(g.createLinearGradient(0, 0, 1024, 0), [
    '#071e33', [0.44, '#062440'], [0.63, '#082543f3'], [0.77, '#081f3aca'], [0.92, '#0b1d3440'], '#0b1d3400'
  ])
  g.fillRect(0, 0, 1024, 1080)
  group(() => {
    shadow(5, 9)
    g.drawImage(logo, 102, 82, 579, 579 * logo.height / logo.width)
  })
  group(() => {
    g.translate(0, 11)
    g.rotate(-0.053)
    g.translate(-20, 0)
    title('DIRTWORKS', 385, 145, false)
    title('DEPOT', 565, 173, true)
    group(() => { g.translate(428, 267); ribbon() })
  })
  // The claim is the nameplate of the single MCS unit in the shot.
  group(() => {
    g.translate(104, 788)
    shadow(4, 7)
    const amber = vertical(90, '#fff783', '#ffcc2d', '#ffa808')
    path('M0 0H667L641 86H-26Z', '#071c30', '#ffcc30', 3)
    g.shadowColor = 'transparent'
    path('M466 0H667L641 86H439Z', amber)
    path('M39 13H69L48 36H63L22 76L32 49H16Z', amber)
    type(french ? 'RECHARGE MCS' : 'MCS CHARGING', '850 64px Unbounded', 82, 23, 347, 40, 1, p => p('#fffdf0'))
    type('1 MW', '900 64px Unbounded', 479, 22, 147, 42, 0.5, p => p('#061b32'))
  })
  group(() => {
    shadow(5, 8)
    g.translate(110, 927)
    for (const dx of [0, 34]) group(() => {
      g.translate(dx, 0)
      path('M0 1H23L53 31L23 62H0L30 31Z', vertical(62, '#fff778', '#ffae0c'))
    })
    type('kwtycoon.com', '800 97px Unbounded', 106, 0, 544, 63, 0.35, p => p('#fff'))
  })
  return canvas.toDataURL()
}
