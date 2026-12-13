// Original, quiet location effects for the rehearsal, regenerated offline.
// No sample files, voice synthesis, network requests or music.
const hz = 48000
const seconds = 30
// First tyre contact in blocking.rs. Allow the question to finish in both languages.
export const contact = 8.25
const samples = hz * seconds
const pcm = new Float32Array(samples * 2)
let seed = 55
const rand = () => {
  seed = (Math.imul(1664525, seed) + 1013904223) >>> 0
  return seed / 0x100000000
}
const noise = () => rand() * 2 - 1
const tau = 2 * Math.PI
const sin = Math.sin
const clamp = x => Math.min(1, Math.max(0, x))
const ease = x => clamp(x) ** 2 * (3 - 2 * clamp(x))
const mix = (start, duration, amp, pan, source) => {
  const begin = Math.round(start * hz)
  const end = Math.min(samples, Math.round((start + duration) * hz))
  for (let i = begin; i < end; i++) {
    const t = (i - begin) / hz
    const u = t / duration
    const p = typeof pan === 'number' ? pan : pan(u)
    const v = amp * source(t, u) * ease(t / 0.004) * ease((duration - t) / 0.024)
    pcm[i * 2] += Math.sqrt(0.5 - 0.46 * p) * v
    pcm[i * 2 + 1] += Math.sqrt(0.5 + 0.46 * p) * v
  }
}

function band (low, high) {
  const a = 1 - Math.exp(-tau * low / hz)
  const b = 1 - Math.exp(-tau * high / hz)
  let x = 0
  let y = 0
  return () => {
    const n = noise()
    x += (n - x) * a
    y += (n - y) * b
    return y - x
  }
}

function strike (time, freq, amp, tail, pan, density = 0.32) {
  const grit = band(420, 4800)
  mix(time, tail, amp, pan, (t, u) => Math.exp(-u * 6.3) * (
    sin(tau * freq * t) * 0.51 + 0.26 * sin(tau * (freq * 1.472 - u * 3) * t) +
    0.21 * sin(tau * freq * 2.597 * t) + density * grit() * Math.exp(-u * 9)
  ))
}

function drive (start, length, pan, scale, speed) {
  let cycle = 0
  const tire = band(51, 463)
  const sandy = band(410, 3780)
  mix(start, length, scale, pan, (t, u) => {
    const s = speed(u)
    cycle += tau * (211 + s * 379 + 3.3 * sin(t * 6.7)) / hz
    return (0.1 * sin(cycle) + 0.039 * sin(cycle * 2.006) + tire() * 3.4 +
      sandy() * (0.17 + 0.123 * sin(cycle / 11))) * s * ease(u * 9) * ease((1 - u) * 6)
  })
  for (let i = 0; i < length * 72; i++) {
    const u = rand()
    strike(start + length * u, 100 + rand() ** 2 * 917, scale * speed(u) * rand() * 0.294, 0.047 + rand() * 0.098, pan(u), 1.14)
  }
}

function spill (start, duration, scale, pan, low, high) {
  const sound = band(low, high)
  mix(start, duration, scale, pan, (t, u) => sound() * ease(t * 9) * (1 - u) ** 1.49 * (1 + 0.15 * sin(t * 9.53)))
}

export function locationSound () {
  for (const side of [-0.77, 0.77]) {
    const air = band(50, 447)
    const belt = band(690, 2378)
    mix(0, seconds, 0.016, side, (t) =>
      (air() * (1.4 + sin(t * 0.828) * 0.4) + belt() * 0.161 +
      0.056 * sin(tau * (53.2 + side * 0.055) * t)) * ease(t * 3) * ease((29.86 - t) * 2.1))
  }
  drive(0, 4.85, u => 0.78 - 1.39 * u, 0.093, u => (0.18 + 0.82 * ease(u * 2)) * (1 - ease((u - 0.54) / 0.42)))
  drive(contact - 1.34, 4.24, u => u * 1.38 - 0.55, 0.086, u => sin(Math.PI * u * 0.89))
  // A thin hollow shell, roof and panel landing separately.
  for (const [offset, note, a, d] of [[0, 84, 0.18, 0.33], [0.174, 113, 0.23, 0.38], [0.26, 187, 0.14, 0.24], [0.58, 145, 0.12, 0.19], [0.783, 177, 0.09, 0.32]]) {
    strike(contact + 0.133 + offset, note, a, d, 0.43, 1.213)
  }
  spill(contact + 0.062, 0.738, 0.179, 0.391, 725, 4201)
  for (let i = 0; i < 9; i++) strike(11.63 + i * 0.631, 93 + rand() * 18, 0.068, 0.174, -0.33, 0.66)
  drive(12.47, 4.981, u => 0.1 + 0.5 * u, 0.037, () => 0.72)
  strike(14.036, 213, 0.18, 0.444, 0.18)
  spill(14.071, 3.15, 0.142, 0.213, 41, 1883)
  for (const t of [14.38, 14.508, 14.86, 15.665, 15.974, 16.792]) {
    strike(t, 81 + rand() * 172, 0.105, 0.371, 0.18 + rand() * 0.22, 1.07)
  }
  drive(18.52, 6.929, u => 0.84 - u, 0.094, u => 0.45 + 0.48 * sin(u * Math.PI))
  for (let i = 0; i < 47; i++) strike(19.182 + i * 0.0873, 103 + 10 * rand(), 0.057, 0.129, 0.573 - i * 0.012, 0.91)
  // Sheet metal buckling, loose stone and a last, much quieter, wall.
  strike(20.177, 691, 0.049, 0.092, -0.16, 1.34)
  // The inside push bar, the door stop and the two soles on the apron.
  strike(22.01, 215, 0.068, 0.079, -0.65, 1.38)
  strike(22.408, 124, 0.062, 0.17, -0.77, 1.13)
  for (const t of [22.776, 23.047]) {
    strike(t, 81, 0.109, 0.126, -0.68, 1.06)
    spill(t, 0.26, 0.082, -0.68, 249, 3127)
  }
  spill(23.131, 2.596, 0.138, 0.232, 36, 1492)
  for (let i = 0; i < 36; i++) {
    const u = rand()
    strike(23.14 + 1.762 * u, 36 + rand() ** 3 * 462, 0.132 * (1 - u * 0.452), 0.225 + rand() * 0.583, 0.681 - 0.8 * u, 0.819)
  }
  spill(25.492, 0.474, 0.087, -0.191, 2114, 7390)
  drive(25.226, 1.649, u => u * 0.76, 0.047, u => Math.sqrt(u))
  spill(26.911, 1.123, 0.068, 0.062, 86, 1568)
  for (const [t, f] of [[27.903, 152], [28.053, 770], [28.174, 107]]) strike(t, f, 0.144, 0.148, 0.357, 1.517)
  strike(29.457, 71, 0.183, 0.478, -0.148, 1.1)
  spill(29.461, 0.449, 0.088, -0.211, 86, 1168)
  // Airstream and the brief change in room tone as the lens passes
  // the mast. Leave the last few metres clear for Ant to drop her voice.
  for (const side of [-1, 1]) {
    const wind = band(59, 535)
    const grit = band(627, 2194)
    mix(0, 3.159, 0.075, side * 0.78, (t, u) =>
      (wind() + 0.065 * grit()) * (0.43 + 0.57 * ease(u * 1.6)) * ease(t * 4) * ease((1 - u) * 3.4))
  }
  const mast = band(84, 986)
  mix(1.876, 1.157, 0.073, u => 0.2 - 1.13 * u,
    (t, u) => mast() * sin(u * Math.PI) ** 3)
  // Pat carries on walking during the reply.
  for (const [t, gain] of [[7.82, 0.053], [8.49, 0.04], [9.51, 0.061], [10.46, 0.046]]) {
    strike(t, 98, gain, 0.13, -0.1, 0.81)
    spill(t + 0.019, 0.182, gain * 0.8, -0.14, 235, 3841)
  }
  const out = Buffer.alloc(samples * 4)
  pcm.forEach((v, i) => out.writeInt16LE(Math.round(32760 * Math.tanh(v * 1.69)), i * 2))
  return out
}
