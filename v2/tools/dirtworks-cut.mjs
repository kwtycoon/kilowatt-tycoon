// Run separately to re-time the captions or rebuild the sound bed without
// re-rendering any frames. Input and output durations are both 900 frames.
import { execFileSync } from 'node:child_process'
import { mkdir, mkdtemp, readFile, rename, rm, writeFile } from 'node:fs/promises'
import { join, resolve } from 'node:path'
import sharp from 'sharp'
import { locationSound } from './dirtworks-audio.mjs'
import { endCard } from './dirtworks-card.mjs'
import { announce, dialogue, mix, score, spotEffects } from './dirtworks-voice.mjs'

const out = resolve(process.argv[2] ?? join(import.meta.dirname, '../captures/dirtworks'))
const scale = process.env.KW_FILM_UHD === '1' ? 2 : 1
const suffix = scale === 2 ? '-4k' : ''
const width = 1920 * scale
const height = 1080 * scale
const locale = process.env.KW_FILM_LOCALE || 'en'
if (!['en', 'fr-CA'].includes(locale)) throw new Error('Choose en or fr-CA')
const french = locale === 'fr-CA'
const voice = process.env.KW_FILM_VOICE
const source = resolve(process.env.KW_FILM_PLATE || join(out, 'dirtworks-clean' + suffix + '.mp4'))
const title = french ? 'Zéro émission. Petit incident.' : 'Zero Emissions. Minor Incident.'
const name = 'zero-emissions-minor-incident' + (voice || french ? '-' + locale : '')
const fontfile = resolve(import.meta.dirname, '../art/Lato-Bold.ttf')
const tag = JSON.parse(await readFile(resolve(import.meta.dirname, 'dirtworks-tag.json'), 'utf8'))[locale]
// [first frame, first frame after the line, text]. Let the sound of the
// shell, the fallen air conditioner and the wall land in the gaps.
const cues = JSON.parse(await readFile(resolve(import.meta.dirname, french ? '../live/dirtworks/film/dialogue.fr-CA.json' : '../live/dirtworks/film/dialogue.json'), 'utf8'))

function time (n) {
  return new Date(Math.round(n * 1000 / 30)).toISOString().slice(11, 23).replace('.', ',')
}
async function caption (text, file) {
  const canvas = { width, height: 128 * scale, channels: 4, background: '#00000000' }
  const frame = sharp({ create: canvas })
  if (text) {
    const line = await sharp({ text: {
      text: `<span foreground="#ffffff">${text}</span>`,
      font: 'Lato Bold ' + 44 * scale, fontfile, rgba: true
    } }).png().toBuffer({ resolveWithObject: true })
    const w = line.info.width + 68 * scale
    if (w > 1750 * scale) throw new Error('Line extends outside the title safe area')
    const panel = `<svg width="${w}" height="${86 * scale}"><rect width="${w}" height="${86 * scale}" rx="${13 * scale}" fill="#0b1723" fill-opacity=".86"/></svg>`
    frame.composite([{ input: Buffer.from(panel) }, { input: line.data }])
  }
  await frame.png().toFile(file)
}
async function render (dir) {
  // The announcer cue goes in the SRT. Its on-screen copy is the offer
  // ribbon in the closing graphic, clear of the connector and the chair.
  const lines = voice === 'elevenlabs' ? [...cues, tag] : cues
  const cuesheet = lines.map(([a, b, text], i) => `${i + 1}\n${time(a)} --> ${time(b)}\n${text}\n`).join('\n')
  await writeFile(join(dir, name + '.srt'), cuesheet)
  const takes = resolve(import.meta.dirname, '../../.local-audio/dirtworks')
  const recorded = voice === 'elevenlabs'
  const foley = recorded ? spotEffects(takes, locationSound()) : locationSound()
  const outputs = [name + '.srt', 'dirtworks-foley.wav']
  await writeFile(join(dir, 'sound.pcm'), foley)
  if (voice) {
    const actor = recorded ? join(takes, 'ant-' + locale + '.wav') : voice
    const music = recorded && process.env.KW_FILM_SCORE !== '0' ? score(takes) : null
    if (music) {
      const scoreFile = 'dirtworks-score.wav'
      execFileSync('ffmpeg', ['-nostdin', '-loglevel', 'error', '-f', 's16le', '-ar', '48000',
        '-ac', '2', '-i', '-', '-c:a', 'pcm_s16le', scoreFile], { cwd: dir, input: music })
      outputs.push(scoreFile)
    }
    const track = dialogue(actor, dir, locale, cues)
    if (recorded) announce(track, takes, locale, tag)
    const { out, stem } = mix(foley, track, music)
    await writeFile(join(dir, 'mix.pcm'), out)
    const file = 'dirtworks-' + locale + '-voice.wav'
    execFileSync('ffmpeg', ['-nostdin', '-loglevel', 'error', '-f', 's16le', '-ar', '48000',
      '-ac', '1', '-i', '-', '-c:a', 'pcm_s16le', file], { cwd: dir, input: stem })
    outputs.push(file)
  }
  await caption('', join(dir, 'blank.png'))
  const cuts = ['ffconcat version 1.0']
  const add = (file, duration) => {
    if (duration > 0) cuts.push('file ' + file, 'option framerate 30', 'duration ' + (duration / 30).toFixed(8))
  }
  let prev = 0
  for (const [a, b, line] of cues) {
    add('blank.png', a - prev)
    const file = `line-${a}.png`
    await caption(line, join(dir, file))
    add(file, b - a)
    prev = b
  }
  add('blank.png', 900 - prev)
  cuts.push('file blank.png', 'option framerate 30', '')
  await writeFile(join(dir, 'cues.ffconcat'), cuts.join('\n'))
  await endCard(join(dir, 'end.png'), french, scale)
  // Off-centre the optical axis for the offer without shrinking the action.
  const offset = 332 * scale
  const offerFrame = 806
  const clip = name + suffix + '.mp4'
  execFileSync('ffmpeg', ['-nostdin', '-loglevel', 'error', '-threads', '3', '-i', source,
    '-f', 'concat', '-safe', '0', '-i', 'cues.ffconcat', '-i', 'end.png',
    '-f', 's16le', '-ar', '48000', '-ac', '2', '-i', voice ? 'mix.pcm' : 'sound.pcm',
    '-filter_complex_threads', '2', '-filter_complex',
    `[0:v][1:v]overlay=0:H-h-44*${scale}[story];` +
      `[story]pad=iw+${offset}:ih:${offset}:0,crop=${width}:ih:'if(lt(n,${offerFrame}),${offset},0)':0[right];` +
      `[right][2:v]overlay=0:0:enable='gte(t,${offerFrame}/30)'[picture]`,
    '-map', '[picture]', '-map', '3:a:0', '-c:v', 'libx264', '-threads', '3',
    '-preset', 'veryfast', '-crf', '15', '-pix_fmt', 'yuv420p', '-colorspace', 'bt709', '-color_primaries', 'bt709',
    '-color_trc', 'bt709', '-c:a', 'aac', '-b:a', '192k', '-movflags', '+faststart',
    '-metadata:s:a:0', 'language=' + (french ? 'fra' : 'eng'),
    '-metadata', 'title=' + title, '-metadata', 'artist=Antonia Watts · Kilowatt Tycoon', '-t', '30', clip], { cwd: dir, stdio: 'inherit' })
  const info = JSON.parse(execFileSync('ffprobe', ['-v', 'error', '-show_streams', '-of', 'json', clip], { cwd: dir }))
  const video = info.streams.find(s => s.codec_type === 'video')
  const audio = info.streams.find(s => s.codec_type === 'audio')
  if (+video?.nb_frames !== 900 || video.width !== width || video.height !== height ||
      video.r_frame_rate !== '30/1' || !audio || Math.abs(+audio.duration - 30) > 0.1) {
    throw new Error('Expected 900 frames of picture and 30 seconds of stereo sound')
  }
  outputs.push(clip)
  execFileSync('ffmpeg', ['-nostdin', '-loglevel', 'error', '-f', 's16le', '-ar', '48000',
    '-ac', '2', '-i', 'sound.pcm', '-c:a', 'pcm_s16le', 'dirtworks-foley.wav'], { cwd: dir })
  if (scale === 2) {
    for (const [input, result] of [[source, 'dirtworks-clean.mp4'], [clip, name + '.mp4']]) {
      execFileSync('ffmpeg', ['-nostdin', '-loglevel', 'error', '-threads', '3', '-i', input,
        '-filter_threads', '2', '-vf', 'scale=1920:1080:flags=lanczos', '-c:v', 'libx264', '-preset', 'veryfast',
        '-threads', '3', '-crf', '15', '-pix_fmt', 'yuv420p', '-colorspace', 'bt709', '-color_primaries', 'bt709',
        '-color_trc', 'bt709', '-c:a', 'copy', '-movflags', '+faststart', result], { cwd: dir, stdio: 'inherit' })
      outputs.push(result)
    }
  }
  for (const file of outputs) await rename(join(dir, file), join(out, file))
  console.log('Dirtworks rehearsal saved in', out)
}

await mkdir(out, { recursive: true })
const dir = await mkdtemp(join(out, '.mix.'))
try { await render(dir) } finally { await rm(dir, { recursive: true, force: true }) }
