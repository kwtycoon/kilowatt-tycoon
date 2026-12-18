// All titles, effects and score are local. Keep the untouched camera take
// so the dialogue can be replaced without rerendering the 3D performance.
import { execFileSync } from 'node:child_process'
import { mkdtemp, readFile, rm, writeFile, rename } from 'node:fs/promises'
import { join, resolve } from 'node:path'
import { pathToFileURL } from 'node:url'
import { chromium } from 'playwright'
import sharp from 'sharp'

const root = resolve(import.meta.dirname, '../..')
const asset = (path) => join(root, 'assets', path)
const ff = (file, args) => execFileSync(file, args, { encoding: 'utf8', stdio: ['ignore', 'pipe', 'inherit'] })
// Frame numbers also drive Mallard’s bill during the performance.
async function dialogue(locale, start) {
  const file = join(root, 'v2/live/frostpeak/takeoff', 'dialogue.' + locale + '.json')
  const lines = JSON.parse(await readFile(file, 'utf8'))
  return lines.filter(([frame]) => frame >= start)
}

function subtitles(captions, start) {
  const at = (frame) => {
    const ms = Math.round(((frame - start) * 1000) / 30)
    return '00:00:' + String(Math.floor(ms / 1000)).padStart(2, '0') + ',' + String(ms % 1000).padStart(3, '0')
  }
  return captions
    .map(([a, b, text], i) => i + 1 + '\n' + at(a) + ' --> ' + at(b) + '\n' + text + '\n')
    .join('\n')
}

async function draw({ font, logo, brand, lines, fr, scale, extended }) {
  for (const [name, file, weight] of [
    ['Lato', font, '700'],
    ['Unbounded', brand, '100 900'],
  ]) {
    const face = new FontFace(name, 'url(data:font/ttf;base64,' + file + ')', { weight })
    document.fonts.add(await face.load())
  }
  const mark = new Image()
  mark.src = 'data:image/png;base64,' + logo
  await mark.decode()
  const card = (w, h, f) => {
    const canvas = document.createElement('canvas')
    canvas.width = w * scale
    canvas.height = h * scale
    const g = canvas.getContext('2d')
    g.scale(scale, scale)
    g.textAlign = 'center'
    g.textBaseline = 'middle'
    f(g)
    return canvas.toDataURL('image/png').split(',')[1]
  }
  const titles = lines.map((line) =>
    card(1720, 110, (g) => {
      g.font = '700 52px Lato'
      const w = Math.ceil(g.measureText(line).width) + 62
      g.fillStyle = 'rgba(8,23,39,.87)'
      g.beginPath()
      g.roundRect((1720 - w) / 2, 12, w, 86, 16)
      g.fill()
      g.fillStyle = '#ffffff'
      g.fillText(line, 860, 56)
    })
  )
  if (extended) {
    const closing = card(1920, 1080, (g) => {
      const wash = g.createLinearGradient(0, 580, 1130, 493)
      wash.addColorStop(0, 'rgba(5,22,41,.99)')
      wash.addColorStop(0.44, 'rgba(7,27,49,.92)')
      wash.addColorStop(0.72, 'rgba(10,35,55,.73)')
      wash.addColorStop(1, 'rgba(10,35,55,0)')
      g.fillStyle = wash
      g.fillRect(0, 0, 1920, 1080)
      g.textAlign = 'left'
      const h = (703 * mark.height) / mark.width
      g.shadowColor = '#05122590'
      g.shadowBlur = 25 * scale
      g.shadowOffsetY = 9 * scale
      g.drawImage(mark, 117, 498 - h, 703, h)
      g.shadowBlur = 0
      g.shadowOffsetY = 0
      g.fillStyle = '#ffca49'
      g.font = '750 55px Unbounded'
      g.fillText(fr ? 'Joue gratuitement!' : 'Play for free today!', 116, 605, 729)
      g.fillStyle = '#f5fbff'
      g.font = '600 37px Unbounded'
      g.fillText('kwtycoon.com', 119, 699)
      g.strokeStyle = '#ffca49'
      g.lineCap = g.lineJoin = 'round'
      g.lineWidth = 5
      const x = g.measureText('kwtycoon.com').width + 150
      g.beginPath()
      g.moveTo(x, 700)
      g.lineTo(x + 35, 700)
      g.moveTo(x + 21, 686)
      g.lineTo(x + 35, 700)
      g.lineTo(x + 21, 714)
      g.stroke()
    })
    return [...titles, closing]
  }
  const tag = card(760, 168, (g) => {
    const plate = g.createLinearGradient(30, 16, 670, 144)
    plate.addColorStop(0, '#102c40')
    plate.addColorStop(1, '#071325')
    g.fillStyle = plate
    g.shadowColor = '#03112066'
    g.shadowBlur = 20 * scale
    g.shadowOffsetY = 5 * scale
    g.beginPath()
    g.roundRect(24, 20, 711, 116, 26)
    g.fill()
    g.shadowBlur = 0
    g.shadowOffsetY = 0
    const h = Math.min(87, (304 * mark.height) / mark.width)
    const w = (h * mark.width) / mark.height
    g.drawImage(mark, 190 - w * 0.5, 78 - h * 0.5, w, h)
    g.fillStyle = '#b7d5f44f'
    g.fillRect(354, 47, 2, 62)
    g.fillStyle = '#ffcd4c'
    g.font = '750 27px Unbounded'
    g.fillText(fr ? 'Joue gratuitement' : 'Play for free today!', 542, 59, 330)
    g.font = '600 22px Unbounded'
    g.fillStyle = '#ffffff'
    g.fillText('kwtycoon.com', 542, 99)
  })
  return [...titles, tag]
}

async function graphics(dir, lines, fr, scale, extended) {
  const browser = await chromium.launch({ headless: true, args: ['--mute-audio', '--disable-gpu'] })
  try {
    const page = await browser.newPage()
    const pngs = await page.evaluate(draw, {
      lines,
      fr,
      scale,
      extended,
      font: (await readFile(join(root, 'v2/art/Lato-Bold.ttf'))).toString('base64'),
      brand: (await readFile(asset('logokit/Fonts/Unbounded-VariableFont_wght.ttf'))).toString('base64'),
      logo: (await sharp(asset('ui/logo_full.png')).trim().resize(890).png().toBuffer()).toString('base64'),
    })
    return await Promise.all(
      pngs.map(async (base64, i) => {
        const path = join(dir, i + '.png')
        await writeFile(path, Buffer.from(base64, 'base64'))
        return path
      })
    )
  } finally {
    await browser.close()
  }
}

// One extended camera take per language can supply every delivery. Trim
// on input so a 30-second spot gets its own voice and brass cue, and
// resize before adding titles to keep lettering sharp in both sizes.
async function cut(source, flags) {
  const spec = source.match(/frostpeak-(takeoff|film)-(en|fr-CA)(-extended)?(-4k)?-clean\.mp4$/)
  if (!spec) throw Error('Expected a camera take from record-frostpeak.sh')
  const studio = flags.has('--studio')
  const scale = spec[4] && !flags.has('--hd') ? 2 : 1
  const fr = spec[2] === 'fr-CA'
  const extended = Boolean(spec[3]) && !flags.has('--spot')
  if (extended && !studio) throw Error('The sung tag requires --studio')
  const opening = spec[1] === 'takeoff' ? 19 : 0
  const start = flags.has('--takeoff') ? 19 : opening
  const duration = (extended ? 33 : 30) - start
  const captions = await dialogue(spec[2], start * 30)
  const out =
    source.slice(0, spec.index) +
    'frostpeak-' +
    (start ? 'takeoff-' : 'film-') +
    spec[2] +
    (extended ? '-extended' : '') +
    (scale === 2 ? '-4k' : '') +
    '.mp4'
  const dir = await mkdtemp(out + '.mix-')
  try {
    const effects = join(dir, 'sound.wav')
    const levels = ff(process.env.PYTHON || 'python3', [
      join(root, 'tools/audio/frostpeak_take.py'),
      effects,
      ...(start ? ['--takeoff'] : []),
      ...(studio ? ['--studio', spec[2]] : []),
      ...(extended ? ['--extended'] : []),
    ])
    console.log(levels.trim())
    const layers = await graphics(
      dir,
      captions.map((c) => c[2]),
      fr,
      scale,
      extended
    )
    const downsample = spec[4] && scale === 1
    const graph = downsample ? ['[0:v]scale=1920:1080:flags=lanczos[v0]'] : []
    for (let i = 0; i < layers.length; i++) {
      const tag = i === captions.length
      const [a, b] = tag ? (extended ? [900, 990] : [843, 900]) : captions[i]
      const [x, y] = tag ? (extended ? [0, 0] : [1112, 14]) : [100, 898]
      const first = a - start * 30
      const end = b - start * 30
      graph.push(
        '[' +
          (i || downsample ? 'v' + i : '0:v') +
          '][' +
          (2 + i) +
          ':v]overlay=' +
          x * scale +
          ':' +
          y * scale +
          ":enable='gte(round(30*t)," +
          first +
          ')*lt(round(30*t),' +
          end +
          ")'[v" +
          (i + 1) +
          ']'
      )
    }
    const target = join(dir, 'mix.mp4')
    ff('ffmpeg', [
      '-nostdin',
      '-loglevel',
      'error',
      '-ss',
      String(start - opening),
      '-t',
      String(duration),
      '-i',
      source,
      '-i',
      effects,
      ...layers.flatMap((f) => ['-i', f]),
      '-filter_complex_threads',
      '4',
      '-filter_complex',
      graph.join(';'),
      '-map',
      '[v' + layers.length + ']',
      '-map',
      '1:a:0',
      '-c:v',
      'libx264',
      '-pix_fmt',
      'yuv420p',
      '-preset',
      'fast',
      '-crf',
      '16',
      '-threads',
      '4',
      '-colorspace',
      'bt709',
      '-color_trc',
      'bt709',
      '-color_primaries',
      'bt709',
      '-c:a',
      'aac',
      '-b:a',
      '224k',
      '-movflags',
      '+faststart',
      '-metadata',
      'title=' + (fr ? 'Mallard McCharge — La saison morte' : 'Mallard McCharge — The Off-Season'),
      '-metadata:s:a:0',
      'language=' + (fr ? 'fra' : 'eng'),
      target,
    ])
    const streams = JSON.parse(ff('ffprobe', ['-v', 'error', '-show_streams', '-of', 'json', target])).streams
    const picture = streams.find((s) => s.codec_type === 'video'),
      sound = streams.find((s) => s.codec_type === 'audio')
    if (
      !picture ||
      !sound ||
      +picture.nb_frames !== duration * 30 ||
      +picture.width !== 1920 * scale ||
      +picture.height !== 1080 * scale ||
      picture.avg_frame_rate !== '30/1' ||
      sound.channels !== 2 ||
      !Number.isFinite(+sound.duration) ||
      Math.abs(+sound.duration - duration) > 0.05
    )
      throw Error('Unexpected video dimensions, timing or audio channels')
    await rename(target, out)
    if (studio) {
      if (extended) captions.push([848, 914, '♪ Kilowatt Tycoon ♪'])
      captions.push([
        extended ? 915 : 843,
        (duration + start) * 30,
        fr ? 'Joue à Kilowatt Tycoon, c’est gratuit!' : 'Play Kilowatt Tycoon for free!',
      ])
    }
    await writeFile(out.replace(/\.mp4$/, '.srt'), subtitles(captions, start * 30))
    console.log(out)
  } finally {
    await rm(dir, { recursive: true, force: true })
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const [src, ...flags] = process.argv.slice(2)
  if (!src || flags.some((k) => !['--studio', '--spot', '--hd', '--takeoff'].includes(k)))
    throw Error('Usage: frostpeak-cut.mjs <camera-take> [--studio] [--spot] [--hd] [--takeoff]')
  await cut(resolve(src), new Set(flags))
}
