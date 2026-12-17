//! Short-lived mineral dust from tyre tracks, spills and bucket impacts.
//! Use the existing weather atlas and transparent pass, never an entity or
//! a texture per wisp. A seek reconstructs each cloud from its birth time.
use super::*;

#[derive(Component, Default)]
pub(in crate::live) struct Dust(Vec<Particle>);

impl Dust {
    pub(in crate::live) fn clear(&mut self) {
        self.0.clear();
    }

    pub(in crate::live) fn burst(
        &mut self,
        base: Vec3,
        age: f32,
        size: f32,
        alpha: f32,
        seed: u32,
    ) {
        let span = 0.91 + size * 0.68;
        if age < 0. || age > span + 0.234 || alpha <= 0. {
            return;
        }
        for i in 0..if size < 1.2 { 4 } else { 10 } {
            let k = seed * 5789 + i * 137;
            let t = (age - 0.23 * unit(k)) / span;
            if !(0.0..1.).contains(&t) {
                continue;
            }
            let ray = TAU * unit(k + 1);
            let force = (1. - (-3.326 * t).exp()) * (0.37 + 0.592 * unit(k + 2)) * size;
            let p = base
                + vec3(
                    ray.cos() * force + size * 0.38 * t,
                    0.126 + force * (0.278 + 0.81 * unit(k + 3)) + 0.255 * t * size,
                    ray.sin() * force,
                );
            let width = size * (0.31 + 0.693 * unit(k + 4) + 1.147 * t);
            let fall = (1. - t).powf(1.33) * (12.5 * t).min(1.) * alpha;
            let pigment = 0.542 + unit(k + 7) * 0.457;
            self.0.push(Particle {
                center: p,
                tile: i % 2,
                span: vec2(width * 1.34, width),
                tilt: ray + t * (unit(k + 5) - 0.5) * 2.266,
                color: [0.79 * pigment, 0.427 * pigment, 0.207 * pigment, fall],
            });
        }
    }

    pub(super) fn append(&self, sprites: &mut Plume, hour: f32, wet: bool) {
        let noon = (hour - 12.).abs();
        let daylight = 0.083 + 0.917 * ((7. - noon) / 2.65).clamp(0., 1.);
        for particle in &self.0 {
            let [r, g, b, a] = particle.color;
            sprites.add(
                particle.tile,
                particle.center,
                particle.span,
                particle.tilt,
                [
                    r * daylight,
                    g * daylight,
                    b * daylight,
                    a * if wet { 0.124 } else { 1. },
                ],
            );
        }
    }
}
