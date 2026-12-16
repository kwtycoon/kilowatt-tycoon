//! Short original foley, generated once. A damped shell, the higher note
//! of the pawl and a filtered friction bed respond to the same impulse.
//! No ambient loop and no per-frame audio synthesis during play.
use super::{Cue, RATE};
use std::f32::consts::TAU;

struct Source {
    samples: Vec<f32>,
    seed: u32,
    pitch: f32,
}

impl Source {
    fn strike(&mut self, at: f32, strength: f32, pitch: f32) {
        let hz = pitch * self.pitch;
        let mut prev = 0.;
        for (i, out) in self
            .samples
            .iter_mut()
            .skip(index(at))
            .take(index(0.17))
            .enumerate()
        {
            let t = i as f32 / RATE as f32;
            let noise = random(&mut self.seed);
            let hit = (noise - 0.52 * prev) * (-t * 660.).exp();
            prev = noise;
            let mut ring = 0.;
            for (freq, amount, decay) in [
                (226., 0.56, 48.),
                (413., 0.32, 74.),
                (758., 0.24, 100.),
                (1693., 0.18, 86.),
                (3187., 0.14, 172.),
                (5621., 0.07, 240.),
            ] {
                ring += (TAU * hz * freq * t).sin() * amount * (-t * decay).exp();
            }
            *out += strength * (ring + hit * 0.88) * (t * 8100.).min(1.);
        }
    }

    fn rub(&mut self, start: f32, length: f32, strength: f32, clicks: f32) {
        let (mut high, mut low) = (0., 0.);
        let mut cycle = 0.;
        for (i, out) in self
            .samples
            .iter_mut()
            .skip(index(start))
            .take(index(length))
            .enumerate()
        {
            let u = i as f32 / index(length) as f32;
            let t = (TAU * 0.5 * u).sin();
            let noise = random(&mut self.seed);
            cycle += clicks * self.pitch * (0.45 + t) / RATE as f32;
            high += (noise - high) * (0.09 + 0.2 * t);
            low += (high - low) * 0.035;
            let tick = (-cycle.fract() * 6.).exp();
            *out += (high - low) * (0.51 + 1.38 * tick) * t * strength;
        }
    }
}

fn random(seed: &mut u32) -> f32 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 17;
    *seed ^= *seed << 5;
    (*seed as f32 / u32::MAX as f32) * 2. - 1.
}

fn index(seconds: f32) -> usize {
    (seconds * RATE as f32).round() as usize
}

pub(super) fn samples(cue: Cue, light: bool) -> Vec<f32> {
    let mut body = Source {
        samples: vec![
            0.;
            index(match cue {
                Cue::Bristles => 0.59,
                Cue::SpinUp => 0.34,
                Cue::Sever | Cue::Coast => 0.86,
                Cue::Reel => 0.67,
                Cue::Withdraw => 0.32,
                _ => 0.26,
            })
        ],
        seed: 0xfa11_234a ^ ((cue as u32 + 1) * 543),
        pitch: if light { 1.24 } else { 1. },
    };
    match cue {
        Cue::SpinUp | Cue::Sever | Cue::Coast => {
            let rise = cue == Cue::SpinUp;
            let mut phase = 0.;
            let size = body.samples.len() as f32;
            for (i, sample) in body.samples.iter_mut().enumerate() {
                let t = i as f32 / RATE as f32;
                let speed = if rise {
                    1. - (-14. * t).exp()
                } else {
                    (-4.2 * t).exp()
                };
                phase += TAU * 184. * speed / RATE as f32;
                let gain = (t * 120.).min(1.) * speed * ((1. - i as f32 / size) * 5.).min(1.);
                *sample = gain
                    * (0.036 * phase.sin()
                        + 0.022 * (phase * 5.).sin()
                        + 0.015 * (phase * 9.).sin()
                        + 0.026 * random(&mut body.seed));
            }
            if cue == Cue::Sever {
                body.strike(0.003, 0.17, 0.84);
                body.strike(0.026, 0.092, 1.68);
                body.rub(0.008, 0.23, 0.095, 47.);
                body.strike(0.446, 0.091, 0.41);
                body.rub(0.445, 0.22, 0.038, 27.);
            }
        }
        Cue::Click => {
            body.strike(0., 0.102, 1.94);
            body.strike(0.012, 0.076, 2.31);
            body.strike(0.023, 0.026, 1.21);
        }
        Cue::Contactors => {
            // The cabinet is several metres behind the driver. Two dull
            // knocks, quieter than the catch immediately under the lens.
            body.strike(0.003, 0.074, 0.59);
            body.strike(0.071, 0.056, 0.53);
        }
        Cue::Unlock => {
            body.rub(0., 0.102, 0.107, 126.);
            body.strike(0.083, 0.126, 1.63);
            body.strike(0.096, 0.086, 0.92);
        }
        Cue::Seat => {
            body.rub(0., 0.060, 0.12, 110.);
            body.strike(0.021, 0.24, 0.69);
            body.strike(0.034, 0.081, 0.937);
            body.strike(0.055, 0.146, 1.69);
            body.strike(0.062, 0.069, 1.39);
            body.strike(0.083, 0.024, 0.817);
        }
        Cue::Footfall => {
            body.rub(0., 0.118, 0.083, 11.);
            body.strike(0.018, 0.093, 0.279);
            body.strike(0.042, 0.044, 0.387);
            body.rub(0.073, 0.142, 0.039, 31.);
        }
        Cue::Withdraw => {
            body.rub(0., 0.156, 0.17, 93.);
            body.strike(0.042, 0.106, 0.86);
            body.strike(0.112, 0.081, 1.62);
            body.strike(0.133, 0.024, 2.03);
        }
        Cue::Bind => {
            body.rub(0., 0.169, 0.226, 37.);
            for (i, t) in [0.023, 0.038, 0.047, 0.061, 0.077, 0.098, 0.137]
                .into_iter()
                .enumerate()
            {
                body.strike(t, 0.061 - i as f32 * 0.006, 1.02 + i as f32 * 0.138);
            }
        }
        Cue::Reel => {
            body.rub(0., 0.638, 0.089, 25.);
            for (i, t) in [
                0.018, 0.106, 0.153, 0.191, 0.226, 0.26, 0.302, 0.356, 0.422, 0.506,
            ]
            .into_iter()
            .enumerate()
            {
                body.strike(
                    t,
                    0.009 + i as f32 * 0.001,
                    0.51 + (i as f32 * 1.817).sin() * 0.067,
                );
            }
        }
        Cue::FilterTap => {
            // A dull glove impact, then the sprung lip hitting its stops.
            body.strike(0., 0.178, 0.54);
            body.strike(0.012, 0.052, 1.24);
            body.strike(0.071, 0.046, 0.83);
            body.rub(0.009, 0.201, 0.086, 67.);
        }
        Cue::Bristles => {
            // The stiff leading edge catches on individual pleats.
            body.rub(0., 0.551, 0.126, 41.);
            body.rub(0.035, 0.481, 0.088, 109.);
        }
        Cue::Cover => {
            body.strike(0., 0.095, 1.36);
            body.strike(0.008, 0.057, 1.14);
            body.strike(0.051, 0.028, 1.61);
        }
    }
    body.samples
}
