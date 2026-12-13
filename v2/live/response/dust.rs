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

impl Dust {
    /// A speech-length puff in the crosswind. Leave the speaker's
    /// eyes clear by letting the condensed air rise only as it fades.
    pub(in crate::live) fn breath(&mut self, mouth: Vec3, dir: Vec3, elapsed: f32) {
        if !(0.0..1.21).contains(&elapsed) {
            return;
        }
        for i in 0..13 {
            let key = 517 * i;
            let t = (elapsed - 0.029 * i as f32) / 0.826;
            if !(0.0..1.).contains(&t) {
                continue;
            }
            let drift = 1. - (-t * 3.4).exp();
            let width = (0.048 + t * 0.393) * (0.85 + 0.518 * unit(key));
            let offset = vec3(
                -0.455 * drift - 0.215 * t * unit(key + 1),
                -0.1 * drift + 0.293 * t * t + 0.092 * t * (unit(key + 2) - 0.5),
                0.,
            );
            let a = (1. - t).powi(2) * (t * 13.).min(1.);
            self.0.push(Particle {
                center: mouth + offset + dir * drift * (0.281 + 0.123 * unit(key + 3)),
                span: vec2(width * 1.39, width),
                tilt: unit(key + 4) * TAU + t,
                tile: i % 2,
                color: [1.34, 1.51, 1.76, 0.071 * a],
            });
        }
    }

    /// Steam curls above the water while the flues feed a narrower column.
    pub(in crate::live) fn vapour(&mut self, origin: Vec3, time: f32, id: u32, hot: bool) {
        for i in 0..23 {
            let key = (i + 47 * id) * 3891;
            let t = (time * if hot { 0.19 } else { 0.394 } + unit(key)).fract();
            let width =
                (if hot { 0.48 + 2.78 * t } else { 1.2 + 1.48 * t }) * (0.7 + unit(key + 1));
            let side = if hot { 0.74 } else { 2.16 };
            let pos = origin
                + vec3(
                    (unit(key + 2) - 0.5) * side + t * t * if hot { 5.2 } else { 1.52 },
                    t * if hot { 7.5 } else { 1.73 },
                    (unit(key + 3) - 0.5) * side + 0.4 * (t * 7. + time).sin(),
                );
            self.0.push(Particle {
                center: pos,
                tile: i % 2,
                span: vec2(width, width * 1.31),
                tilt: unit(key + 4) * TAU + t,
                color: [
                    0.96,
                    0.971,
                    0.999,
                    (1. - t).powf(1.33) * (t * 12.).min(1.) * 0.38,
                ],
            });
        }
    }

    /// Rebuild from birth time rather than integrating each frame, so a
    /// pause, a slow frame or a film seek leaves exactly the same wake.
    pub(in crate::live) fn powder(
        &mut self,
        time: f32,
        id: u32,
        sample: impl Fn(f32) -> (Transform, f32),
    ) {
        let span = 1.12;
        for i in 0..41 {
            let age = (time + span * i as f32 / 41.).rem_euclid(span);
            let (body, force) = sample(time - age);
            if force <= 0. {
                continue;
            }
            for side in [-1., 1.] {
                let key = 5121 * id + i * 383 + if side > 0. { 1982 } else { 0 };
                let t = age / span;
                let spread = side * (0.104 + (1. - (-age * 3.7).exp()) * (0.47 + 1.06 * unit(key)));
                let loft = (age * (2.81 + 3.03 * unit(key + 1)) - 4.905 * age * age).max(0.);
                let p = body.transform_point(vec3(spread, 0.092, 1.08 + 1.66 * t)) + Vec3::Y * loft;
                let width = (0.597 + 3.43 * t) * (0.61 + unit(key + 2));
                self.0.push(Particle {
                    center: p,
                    tile: i % 2,
                    span: vec2(width * 1.24, width),
                    tilt: unit(key + 3) * TAU - side * t * 2.84,
                    color: [
                        1.68,
                        2.21,
                        2.96,
                        (1. - t).powf(1.47) * (1.28 * force).min(1.),
                    ],
                });
                // Individual flecks catch the sun as they break clear of
                // the plume. Keep the fine grains close to the rear tread.
                if age < 0.51 {
                    for j in 0..3 {
                        let k = key + 421 * j;
                        let h = age * (1.36 + unit(k + 17) * 5.91) - 4.905 * age * age;
                        let r = 0.013 + 0.046 * unit(k + 18);
                        let p = body.transform_point(vec3(
                            spread * unit(k + 19),
                            0.137,
                            1.12 + age * (1.1 + unit(k + 20) * 2.4),
                        ));
                        self.0.push(Particle {
                            center: p + Vec3::Y * h,
                            tile: j % 2,
                            span: vec2(r, r * 1.81),
                            tilt: unit(k + 21) * TAU,
                            color: [2.04, 2.53, 3.45, (1. - age / 0.51) * force.min(1.)],
                        });
                    }
                }
            }
        }
    }
}

impl Dust {
    /// The leading curtain sheds sifting snow. The centre then bursts
    /// at hat height, followed by the two much wider ground level fans.
    pub(in crate::live) fn whump(&mut self, base: Vec3, age: f32) {
        if !(-0.635..1.3).contains(&age) {
            return;
        }
        for i in 0..193 {
            let key = i * 919;
            let x = (unit(key + 1) - 0.5) * 7.85;
            let t = age + 0.619 - 0.039 * x.abs() - 0.315 * unit(key + 2);
            if !(0.0..0.76).contains(&t) {
                continue;
            }
            let fall = t * (0.33 + t * 4.846);
            let r = (0.045 + 0.451 * t) * (0.61 + 1.01 * unit(key + 8));
            let a = (t * 13.).min(1.) * (1. - t / 0.76);
            self.0.push(Particle {
                center: base
                    + vec3(
                        x + 0.22 * (unit(key + 4) - 0.5),
                        4.294 - fall,
                        0.067 + 0.751 * t,
                    ),
                span: vec2(r * 1.21, r * 1.34),
                tilt: TAU * unit(key + 3),
                tile: i % 2,
                color: [1.24, 1.45, 1.64, a * 0.393],
            });
        }
        if age < 0. {
            return;
        }
        // Brief dense core where the leading piece strikes the hat.
        // It stays behind the flying fragments and dissipates before
        // the portrait. The lens never needs a white overlay.
        for i in 0..105 {
            let k = i * 2658;
            let t = age - 0.123 * unit(k);
            if !(0.0..0.456).contains(&t) {
                continue;
            }
            let x = (unit(k + 1) - 0.5) * (0.527 + 7.64 * t);
            let y = 1.837 + (unit(k + 2) - 0.5) * (0.33 + 6.01 * t) - 2.128 * t;
            let r = 0.139 + t * 3.522;
            self.0.push(Particle {
                center: base + vec3(x, y, 0.46 + t * (1.581 + 3.172 * unit(k + 3))),
                span: vec2(r, r * 0.955),
                tilt: TAU * unit(k + 4) + t,
                tile: i % 2,
                color: [
                    1.13,
                    1.41,
                    1.645,
                    (1. - t / 0.456).powf(1.8) * (t * 38.).min(1.),
                ],
            });
        }
        for i in 0..484 {
            let key = i * 173;
            let centre = i < 116;
            let start = if centre {
                0.102 * unit(key)
            } else {
                0.126 + 0.157 * unit(key)
            };
            let dt = age - start;
            let life = if centre { 0.468 } else { 0.598 };
            if !(0.0..life).contains(&dt) {
                continue;
            }
            let u = dt / life;
            let angle = unit(key + 1) * TAU;
            let power = 0.46 + unit(key + 2);
            let x = angle.cos();
            let offset = if centre {
                0.
            } else {
                x.signum() * (0.24 + 2.846 * unit(key + 6))
            };
            let spread = 0.125 + (1. - (-4.75 * dt).exp()) * power * 2.59;
            let y = if centre {
                1.76 + dt * (1.03 + 2.9 * unit(key + 4)) - 7.73 * dt * dt
            } else {
                0.269 + dt * (2.7 + 5.1 * unit(key + 4)) - 5.41 * dt * dt
            };
            let pos = base
                + vec3(
                    offset + x * spread,
                    y,
                    0.298 + spread * (0.511 + angle.sin() * 0.69),
                );
            let rough = i % 5 == 1;
            let r = if rough {
                0.056 + unit(key + 5) * 0.082
            } else {
                0.146 + dt * if centre { 3.26 } else { 4.58 }
            };
            let fade = (1. - u).powf(1.723) * (dt * 36.).min(1.);
            let tint = 0.893 + unit(key + 7) * 0.324;
            self.0.push(Particle {
                center: pos,
                span: vec2(r * 1.13, r * 0.918),
                tilt: angle - dt,
                tile: i % 2,
                color: [1.336 * tint, 1.54 * tint, 1.836 * tint, fade],
            });
        }
        // Crystals in the foreground cross the camera, then the sun
        // catches the tips of the quieter flakes settling behind him.
        for i in 0..360 {
            let key = i * 823;
            let t = age - 0.067 - 0.281 * unit(key);
            if !(0.0..0.86).contains(&t) {
                continue;
            }
            let angle = unit(key + 1) * TAU;
            let speed = 1.95 + unit(key + 2) * 6.27;
            let r = 0.009 + unit(key + 5) * 0.063;
            let offset = vec3(
                (t * speed + 1.8) * angle.cos(),
                1.141 + 1.58 * unit(key + 3) + t * (4.15 * unit(key + 4) - 4.905 * t),
                angle.sin() * t * speed * 1.661,
            );
            self.0.push(Particle {
                center: base + offset,
                span: vec2(r, r * 1.25),
                tilt: angle + t,
                tile: i % 2,
                color: [2.041, 2.21, 2.58, (1. - t / 0.86).sqrt()],
            });
        }
    }
}
