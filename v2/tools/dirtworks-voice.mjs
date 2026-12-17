// Offline scratch dialogue, cached ElevenLabs takes or a 30-second replacement.
// The game and the film share one 30 fps cue sheet for each locale.
import { execFileSync } from 'node:child_process'
import { existsSync } from 'node:fs'
import { join, resolve } from 'node:path'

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

// Continuous ambience, gravel and electrical whine are procedural. Layer
// actual close transients over that bed, measuring offsets from each take.
export function spotEffects (dir, foley) {
  const bus = new Float32Array(samples * 2)
  const clips = new Map()
  const spot = (name, start, gain, from, to = from, rate = 1) => {
    if (!clips.has(name)) {
      const sound = float(ff(['-i', join(dir, name + '.mp3'), '-af', 'highpass=f=35']))
      clips.set(name, sound)
    }
    const sound = clips.get(name)
    const frames = Math.floor((sound.length - 1) / rate)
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
  spot('tyres', 0.05, 0.56, 0.77, -0.75)
  spot('tyres', 4.98, 0.72, -0.65, 0.87, 0.823)
  spot('crunch', 6.631, 0.96, 0.24, 0.56, 0.928)
  spot('scrape', 13.901, 1.29, 0.19, 0.41, 0.891)
  spot('collapse', 21.807, 0.61, 0.62, 0.133, 0.922)
  spot('plug', 27.579, 0.71, 0.21)
  spot('wall', 29.114, 0.77, -0.194)
  const result = Buffer.alloc(samples * 4)
  for (let i = 0; i < bus.length; i++) {
    const x = foley.readInt16LE(2 * i) / 32768
    result.writeInt16LE(Math.round(31000 * Math.tanh(x * 0.888 + bus[i])), 2 * i)
  }
  return result
}

export function mix (foley, voice) {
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
      const s = (dry + early) * 0.91 + bed * (1 - duck * 0.31)
      out.writeInt16LE(Math.round(Math.max(-0.88, Math.min(0.88, s)) * 32767), at)
    }
  }
  return { out, stem }
}
