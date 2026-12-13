// Offline scratch dialogue, cached ElevenLabs takes or a 30-second replacement.
// The game and the film share one 30 fps cue sheet for each locale.
import { execFileSync } from 'node:child_process'
import { existsSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { contact } from './dirtworks-audio.mjs'

const hz = 48000
const frames = 30
const samples = hz * 30
const perFrame = hz / frames
const ff = (args, input) => execFileSync('ffmpeg', ['-nostdin', '-loglevel', 'error',
  ...args, '-ar', String(hz), '-ac', '1', '-f', 'f32le', '-'], { input, maxBuffer: 12 * 1024 ** 2 })
const float = buf => new Float32Array(buf.buffer, buf.byteOffset, buf.length / 4)
const read = path => float(ff(['-i', path, '-af',
  'highpass=f=76,equalizer=f=210:t=q:w=1.1:g=1.5,equalizer=f=3550:t=q:w=1.5:g=-1,lowpass=f=11300']))

function scratch (dir, locale, start, line, source) {
  if (source !== 'say') {
    return read(join(resolve(source), locale, start + '.aiff'))
  }
  const file = join(dir, 'scratch-' + start + '.aiff')
  const name = locale === 'fr-CA' ? 'Amélie' : 'Samantha'
  // In this Quebec idiom the final s in « de plus » must be voiced.
  // This override applies only to the synthetic guide, never the subtitles.
  const spoken = locale === 'fr-CA' ? line.replace('de plus,', 'de plusse,') : line
  if (!existsSync(file)) execFileSync('say', ['-v', name, '-r', spoken === line ? '163' : '156', '-o', file, spoken])
  return read(file)
}

// Remove only the silence outside each line. Leave internal pauses intact.
// Time-compress a long line without pitching the operator up. Short lines
// leave a beat for the action instead of audibly stretching the vowels.
function fit (raw, available) {
  const active = x => Math.abs(x) > 0.003
  const a = raw.findIndex(active)
  const b = raw.findLastIndex(active)
  if (a < 0 || b - a < hz * 0.16) throw new Error('Silent or missing line')
  const line = raw.subarray(Math.max(a - 700, 0), Math.min(b + 1500, raw.length))
  const tempo = Math.max(0.87, line.length / (available - 1700))
  if (tempo > 1.4) throw new Error('Line too long for the shot. Needed tempo ' + tempo.toFixed(2))
  const data = float(ff(['-f', 'f32le', '-ar', String(hz), '-ac', '1', '-i', '-',
    '-af', 'atempo=' + tempo.toFixed(5)], Buffer.from(line.buffer, line.byteOffset, line.byteLength)))
  if (data.length > available) throw new Error('Speech overruns the next cue')
  return data
}

function level (line) {
  let square = 0
  let count = 0
  for (const x of line) {
    if (Math.abs(x) > 0.005) { square += x * x; count++ }
  }
  if (!count) throw new Error('Empty voice performance')
  const gain = 0.131 / Math.sqrt(square / count)
  return Float32Array.from(line, x => 0.75 * Math.tanh(x * gain / 0.75))
}

export function dialogue (source, dir, locale, cues) {
  if (source.endsWith('.wav')) {
    const vo = read(resolve(source))
    if (vo.length !== samples) throw new Error('Supply a 30-second guide-aligned voice track')
    return level(vo)
  }
  const voice = new Float32Array(samples)
  for (const [start, end, line] of cues) {
    const raw = scratch(dir, locale, start, line, source)
    const data = level(fit(raw, (end - start) * perFrame))
    voice.set(data, start * perFrame)
    console.log(locale, (start / frames).toFixed(2), '–', (start / frames + data.length / hz).toFixed(2), line)
  }
  return voice
}

// The tag is off camera. Mixing it separately keeps the host's lips at
// rest and preserves the breath before the gear shift into the closing line.
export function announce (voice, dir, locale, [start, end]) {
  const raw = read(join(dir, 'tag-' + locale + '.mp3'))
  const tag = level(fit(raw, (end - start) * perFrame))
  if (voice.slice(start * perFrame).some(v => Math.abs(v) > 0.015)) throw new Error('Announcer overlaps host')
  voice.set(tag, start * perFrame)
  return voice
}

// Continuous ambience, gravel and electrical whine are procedural. Layer
// actual close transients over that bed, measuring offsets from each take.
export function spotEffects (dir, foley) {
  const bus = new Float32Array(samples * 2)
  const clips = new Map()
  const spot = (name, start, gain, from, to = from, rate = 1, limit = 30) => {
    if (!clips.has(name)) {
      const sound = float(ff(['-i', join(dir, name + '.mp3'), '-af', 'highpass=f=35']))
      clips.set(name, sound)
    }
    const sound = clips.get(name)
    const frames = Math.floor(Math.min(limit * hz, (sound.length - 1) / rate))
    for (let j = 0; j < frames; j++) {
      const i = Math.round(start * hz) + j
      if (i < 0 || i >= samples) continue
      const n = Math.floor(j * rate)
      const pan = from + (to - from) * j / frames
      const edge = Math.min(1, (j + 1) / 125, (frames - j) / 950)
      const v = gain * edge * (sound[n] + (sound[n + 1] - sound[n]) * (j * rate - n))
      bus[i * 2] += Math.sqrt(0.5 - 0.46 * pan) * v
      bus[i * 2 + 1] += Math.sqrt(0.5 + 0.46 * pan) * v
    }
  }
  spot('tyres', 1.19, 0.45, 0.77, -0.75, 1.12, 3.42)
  spot('tyres', contact - 1.87, 0.42, -0.65, 0.87, 0.92, 4.56)
  spot('crunch', contact - 0.219, 0.96, 0.24, 0.56, 0.928)
  spot('gravel', contact - 0.527, 1.28, -0.3, 0.09, 1.06, 1.64)
  spot('bucket', 13.793, 0.235, 0.313)
  spot('scrape', 13.901, 0.98, 0.19, 0.41, 0.891)
  spot('keys', 15.211, 0.395, -0.156, -0.051, 1.088, 1.916)
  spot('casters', 20.202, 0.554, 0.09, 0.23, 1.485, 0.921)
  spot('rivet', 23.131, 3.82, 0.573, 0.157, 0.83)
  spot('forms', 23.619, 1.19, 0.62, -0.18, 0.95, 1.34)
  spot('gravel', 23.834, 1.67, 0.088, 0.287, 1.206, 1.383)
  spot('forms', 25.384, 0.545, -0.17, 0.35, 1.28, 0.531)
  spot('casters', 27.856, 1.21, -0.21, -0.08, 1.311, 1.471)
  spot('collapse', 22.684, 0.61, 0.62, 0.133, 0.922)
  spot('plug', 27.579, 0.71, 0.21)
  spot('wall', 29.391, 0.83, -0.194)
  const result = Buffer.alloc(samples * 4)
  for (let i = 0; i < bus.length; i++) {
    const x = foley.readInt16LE(2 * i) / 32768
    result.writeInt16LE(Math.round(31000 * Math.tanh(x * 0.888 + bus[i])), 2 * i)
  }
  return result
}

export function score (dir) {
  const music = float(execFileSync('ffmpeg', ['-nostdin', '-loglevel', 'error',
    '-i', join(dir, 'score.mp3'), '-af', 'highpass=f=38', '-ar', String(hz), '-ac', '2',
    '-f', 'f32le', '-'], { maxBuffer: 14 * 1024 ** 2 }))
  if (music.length < 2 * samples) throw new Error('Expected a complete 30-second score')
  const pcm = Buffer.alloc(samples * 4)
  for (let i = 0; i < samples; i++) {
    const t = i / hz
    const fade = Math.min(1, t * 4, (30 - t) * 1.8)
    const whisper = Math.min(1, (t - 5.29) * 1.4, (10.71 - t) * 1.47)
    const action = Math.max(0, whisper, Math.min(1, (t - 21.68) * 1.8, (25.361 - t) * 1.37))
    for (let c = 0; c < 2; c++) {
      pcm.writeInt16LE(Math.round(32760 * Math.tanh(music[2 * i + c] * fade * (0.32 - 0.153 * action))), i * 4 + c * 2)
    }
  }
  return pcm
}

export function mix (foley, voice, music) {
  const out = Buffer.alloc(samples * 4)
  const stem = Buffer.alloc(samples * 2)
  let duck = 0
  for (let i = 0; i < samples; i++) {
    const dry = voice[i]
    stem.writeInt16LE(Math.round(dry * 32767), i * 2)
    const preview = Math.min(1, Math.abs(voice[i + 990] || 0) * 12)
    duck += (preview - duck) * (preview > duck ? 0.0067 : 0.000083)
    for (let side = 0; side < 2; side++) {
      const at = i * 4 + side * 2
      const bed = foley.readInt16LE(at) / 32768
      const early = (voice[i - 1064 - 127 * side] || 0) * 0.036 + (voice[i - 2015 + 237 * side] || 0) * 0.022
      const underscore = (music?.readInt16LE(at) ?? 0) / 32768
      const s = (dry + early) * 0.98 + bed * (0.959 - duck * 0.334) + underscore * (1 - 0.39 * duck)
      out.writeInt16LE(Math.round(Math.max(-0.88, Math.min(0.88, s)) * 32767), at)
    }
  }
  return { out, stem }
}
