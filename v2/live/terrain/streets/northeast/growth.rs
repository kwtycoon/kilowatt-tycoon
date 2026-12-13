//! Tree architecture for the river valley. Street trees have woody lateral
//! branches and individual sprays. Across the river one spray stands in
//! for an entire bough, with the same crown profile and lighting.
use super::*;

const TURN: f32 = 2.399_963;

fn slope(angle: f32, pitch: f32) -> Vec3 {
    let (rise, run) = pitch.sin_cos();
    radial(angle) * run + Vec3::Y * rise
}

/// Clip the sides of a low crown at the footpath. Keep its full reach
/// along the bed, and allow branches above head height to overhang it.
#[derive(Clone, Copy)]
pub(super) struct Planting {
    p: Vec3,
    across: Option<Vec3>,
}

impl Planting {
    pub(super) fn street(p: Vec3, along: Vec3) -> Self {
        Self {
            p,
            across: Some(along.cross(Vec3::Y)),
        }
    }

    pub(super) fn wild(p: Vec3) -> Self {
        Self { p, across: None }
    }

    fn trim(self, v: Vec3) -> Vec3 {
        let Some(normal) = self.across else { return v };
        let span = (v - self.p).dot(normal);
        let width = 0.69 + (v.y - 2.54).max(0.) * 1.28;
        v + normal * (span.clamp(-width, width) - span)
    }

    #[allow(clippy::too_many_arguments)]
    fn shoot(
        self,
        b: &mut Block,
        rng: &mut StdRng,
        from: Vec3,
        to: Vec3,
        width: f32,
        roll: f32,
        style: Spray,
        color: u32,
    ) {
        let end = self.trim(to.with_y(to.y.max(self.p.y + 0.17)));
        let axis = end - from;
        let Some(dir) = axis.try_normalize() else {
            return;
        };
        let tangent = dir.cross(Vec3::Y).normalize_or(Vec3::Z);
        let side = Quat::from_axis_angle(dir, roll) * tangent;
        let normal = side.cross(dir);
        let vertical = (side.y.abs() + 0.54 * normal.y.abs()).max(0.01);
        let mut half = (axis.length() * width).min((from.y.min(end.y) - self.p.y) / vertical);
        if let Some(across) = self.across
            && from.y.min(end.y) < 2.54 + 1.16 * half
        {
            // Only prune the width that would extend into the walking
            // lane. Account for the curl at the two corners of the card.
            let reach = (side.dot(across).abs() + 0.54 * normal.dot(across).abs()).max(0.01);
            for center in [from, from.lerp(end, 0.5), end] {
                let room = 0.912 - (center - self.p).dot(across).abs();
                let clearance = center.y - 2.4;
                half = half.min((room / reach).max(clearance / vertical));
            }
        }
        if half < 0.006 {
            return;
        }
        b.foliage.spray(
            from,
            axis,
            side * half,
            normal,
            color,
            style,
            rng.random_range(0..4),
        );
    }

    fn roots(self, b: &mut Block, bark: u32, phase: f32, r: f32) {
        for i in 0..5 {
            let yaw = phase + i as f32 * 1.257;
            let out = radial(yaw) * r;
            b.walls.limb(
                &[
                    (self.p + out * 0.72 + Vec3::Y * r * 1.32, r * 0.55),
                    (self.p + out * 1.51 + Vec3::Y * r * 0.16, r * 0.4),
                    (
                        self.p + radial(yaw + 0.23) * r * 2.83 - Vec3::Y * r * 0.19,
                        r * 0.1,
                    ),
                ],
                5,
                bark,
                yaw,
            );
        }
    }

    /// A paper birch has several pale, gently bowed leaders. Older bark is
    /// dark at the foot and interrupted by short horizontal scars.
    pub(super) fn birch(self, b: &mut Block, rng: &mut StdRng, h: f32) {
        let mut rng = StdRng::seed_from_u64(rng.random());
        let street = self.across.is_some();
        let copper = !street && rng.random_bool(0.47);
        let leaves = if copper { Spray::Maple } else { Spray::Birch };
        let crown = if copper {
            FALL[0]
        } else if rng.random_bool(0.29) {
            FALL[1]
        } else {
            BIRCH
        };
        let phase = rng.random_range(0.0..TAU);
        let drift = radial(phase) * h * rng.random_range(0.009..0.04);
        let r = h * rng.random_range(0.012..0.018);
        let fork = self.p + drift + Vec3::Y * h * rng.random_range(0.212..0.285);
        let stem = |u: f32| self.p.lerp(fork, u);
        let bark = if copper { 0x645348 } else { 0xb9ae95 };
        b.walls.limb(
            &[
                (stem(-0.04), r * 1.52),
                (stem(0.213), r),
                (stem(0.801), r * 0.81),
                (fork, r * 0.72),
            ],
            if street { 10 } else { 5 },
            bark,
            phase,
        );
        if street {
            self.roots(b, 0x796353, phase, r);
            for i in 0..12 {
                let u = 0.214 + i as f32 * 0.061;
                let yaw = phase + TURN * i as f32;
                let ring = r * (1.073 - u * 0.369);
                let thick = r * rng.random_range(0.038..0.095);
                b.walls.limb(
                    &[
                        (stem(u) + radial(yaw - 0.67) * ring, thick * 0.45),
                        (stem(u + 0.004) + radial(yaw) * ring, thick),
                        (stem(u - 0.005) + radial(yaw + 0.64) * ring, thick * 0.38),
                    ],
                    4,
                    0x493c30,
                    yaw,
                );
            }
        }
        let boughs = if street && h >= 4. { 6 } else { 4 };
        for i in 0..3 {
            let yaw = phase + i as f32 * 2.094 + rng.random_range(-0.23..0.284);
            let run = radial(yaw);
            let extent = h * (0.075 + 0.043 * i as f32);
            let height = h * (0.653 - 0.071 * i as f32);
            let crook = self.trim(fork + run * extent * 0.77 + Vec3::Y * height * 0.52);
            let top = fork + radial(yaw + 0.135) * extent + Vec3::Y * height + drift;
            let color = if copper {
                0x695341
            } else {
                [0xd2cab7, 0xc9bba7, 0xbdae9a][i]
            };
            b.walls.limb(
                &[(fork, r * 0.521), (crook, r * 0.297), (top, r * 0.058)],
                if street { 7 } else { 4 },
                color,
                yaw,
            );
            for k in 0..boughs {
                let t = k as f32 / boughs as f32;
                let u = 0.087 + t + rng.random_range(-0.027..0.019);
                let start = if u < 0.52 {
                    fork.lerp(crook, u / 0.52)
                } else {
                    crook.lerp(top, (u - 0.52) / 0.48)
                };
                let dir = yaw + k as f32 * TURN + rng.random_range(-0.52..0.47);
                let span = h * rng.random_range(0.152..0.241) * (1. - 0.59 * t * t);
                let elbow = self.trim(start + slope(dir, 0.772) * span * 0.58);
                let tip = self.trim(elbow + slope(dir + 0.325, 0.27) * span * 0.53);
                let radius = r * (0.262 - t * 0.077);
                b.walls.limb(
                    &[
                        (start, radius),
                        (elbow, radius * 0.708),
                        (tip, radius * 0.394),
                    ],
                    4,
                    if k < 2 { 0x87705c } else { 0x69503f },
                    dir,
                );
                let tint = (t * 2.41) as usize + rng.random_range(0..2);
                let twigs = if street { 3 } else { 2 };
                for j in 0..twigs {
                    let origin = match j {
                        0 => start.lerp(elbow, 0.656),
                        1 => tip,
                        _ => elbow.lerp(tip, 0.382),
                    };
                    let turn = dir + j as f32 * 2.094 + rng.random_range(-0.34..0.34);
                    let twig = if street {
                        let end = self.trim(origin + slope(turn, 0.791) * h * 0.063);
                        b.walls.limb(
                            &[(origin, radius * 0.49), (end, radius * 0.24)],
                            4,
                            0x69503f,
                            turn,
                        );
                        end
                    } else {
                        origin
                    };
                    let shoots = if street { 6 } else { 3 };
                    for m in 0..shoots {
                        let angle = turn + m as f32 * TURN + rng.random_range(-0.26..0.24);
                        let dip = if m == 0 {
                            1.04
                        } else {
                            rng.random_range(-1.21..0.49)
                        };
                        let size = if street {
                            (h * rng.random_range(0.056..0.117)).clamp(0.261, 0.723)
                        } else {
                            h * rng.random_range(0.107..0.163)
                        };
                        // Keep the split near the woody axis visible even when
                        // the individual twigs fall below subpixel coverage.
                        // A terminal spray continues up the supporting twig,
                        // with smaller lateral sprays staggered along it.
                        let base = if m == 0 {
                            origin
                        } else {
                            origin.lerp(twig, 0.6 + 0.08 * m as f32)
                        };
                        let tip = twig + slope(angle, dip) * size;
                        let roll = rng.random_range(-1.02..1.09);
                        let light = usize::from(dip > 0.25);
                        let shade = (tint + light + rng.random_range(0..=1)).min(5);
                        self.shoot(b, &mut rng, base, tip, 0.442, roll, leaves, crown[shade]);
                    }
                }
            }
            for j in 0..if street { 8 } else { 3 } {
                let start = crook.lerp(top, 0.758 + 0.034 * j as f32);
                let axis = slope(yaw + j as f32 * TURN, rng.random_range(0.584..1.33))
                    * h
                    * rng.random_range(0.068..0.126);
                self.shoot(
                    b,
                    &mut rng,
                    start,
                    start + axis,
                    0.427,
                    0.272 * j as f32,
                    leaves,
                    crown[3 + j % 3],
                );
            }
        }
    }

    pub(super) fn spruce(self, b: &mut Block, rng: &mut StdRng, h: f32) {
        let mut rng = StdRng::seed_from_u64(rng.random());
        let street = self.across.is_some();
        let small = h < 4.;
        let blue = rng.random_bool(0.52);
        let shades = if blue { SPRUCE } else { FIR };
        let phase = rng.random_range(0.0..TAU);
        let leader = (Vec3::Y + radial(phase) * rng.random_range(0.005..0.036)) * h;
        let at = |fraction: f32| self.p + leader * fraction;
        let radius = h * rng.random_range(0.011..0.015);
        b.walls.limb(
            &[
                (at(-0.01), radius * 1.53),
                (at(0.066), radius),
                (at(0.35), radius * 0.87),
                (at(0.72), radius * 0.44),
                (at(0.994), radius * 0.065),
            ],
            if street { 10 } else { 5 },
            0x574137,
            phase,
        );
        if street {
            self.roots(b, 0x604b3b, phase, radius);
        }

        let spread = (h * rng.random_range(0.248..0.306)).min(if street { 2.12 } else { 3.7 });
        let low = if small {
            0.153
        } else {
            rng.random_range(0.193..0.246)
        };
        let layers = if !street || small { 8 } else { 13 };
        let profile = if blue { 0.673 } else { 0.563 };
        for i in 0..layers {
            let t = i as f32 / layers as f32;
            let count = if !street || small || t > 0.87 { 6 } else { 8 };
            let turn = phase + i as f32 * TURN;
            let tier = low + (0.972 - low) * t;
            let mut radius = spread * (1. - 0.95 * t).powf(profile);
            if i == 0 {
                radius *= 0.86;
            }
            for j in 0..count {
                let yaw = turn + (j as f32 + rng.random_range(-0.241..0.214)) * TAU / count as f32;
                let strength = 1. + 0.112 * (phase - yaw).cos();
                let length = radius * strength * rng.random_range(0.82..1.11);
                let pitch = -0.26 + 0.698 * t * t + rng.random_range(-0.144..0.142);
                let origin = at(tier + rng.random_range(-0.021..0.019));
                let elbow = self.trim(origin + slope(yaw, pitch) * length * 0.57);
                let bend = yaw + rng.random_range(-0.18..0.19);
                let rise = pitch + rng.random_range(0.27..0.44);
                let tip = self.trim(elbow + slope(bend, rise) * length * 0.43);
                let shade = (t * 2.36) as usize + rng.random_range(0..2);
                let roll = rng.random_range(-0.94..0.94);
                if !street {
                    // Interlock hanging, side-on and upward sprays so the
                    // silhouette survives a low camera as well as a flyover.
                    let tilt = pitch - if (j + i) % 2 == 1 { 0.28 } else { -0.22 };
                    let length = length * 1.25;
                    self.shoot(
                        b,
                        &mut rng,
                        origin,
                        origin + slope(yaw, tilt) * length,
                        0.665,
                        roll * 1.23,
                        Spray::Fir,
                        shades[shade + 1],
                    );
                    continue;
                }
                let r = (length * 0.016).clamp(0.004, 0.026);
                b.walls.limb(
                    &[(origin, r), (elbow, r * 0.57), (tip, r * 0.095)],
                    4,
                    0x574339,
                    yaw,
                );
                // One wide, shaded fan along the core of the limb. The
                // offshoots break up its outline into smaller fingers of
                // needles so it still reads in silhouette from the river.
                self.shoot(
                    b,
                    &mut rng,
                    origin,
                    origin.lerp(tip, 0.9) - Vec3::Y * length * 0.128,
                    0.573,
                    roll + 0.37 * yaw.cos(),
                    Spray::Fir,
                    shades[shade],
                );
                // Drooping combs hang from the lower sides of each bough.
                // Their tips and terminal buds turn back into the light.
                let forks = if small || t > 0.87 { 2 } else { 3 };
                for k in 0..forks {
                    for sign in [-1., 1.] {
                        let u = (k as f32 + rng.random_range(0.26..0.65)) / forks as f32;
                        let base = if u < 0.57 {
                            origin.lerp(elbow, u / 0.57)
                        } else {
                            elbow.lerp(tip, (u - 0.57) / 0.43)
                        };
                        let bearing =
                            yaw + sign * (1.12 - u * 0.66 + rng.random_range(-0.129..0.112));
                        let dip = pitch - 0.671 + u * 0.838 + rng.random_range(-0.27..0.34);
                        let reach = length * (0.665 - u * 0.373) * rng.random_range(0.86..1.21);
                        let tint = (shade + rng.random_range(0..2) + usize::from(k > 1)).min(5);
                        self.shoot(
                            b,
                            &mut rng,
                            base,
                            base + slope(bearing, dip) * reach,
                            0.521,
                            roll + sign * 0.67,
                            Spray::Fir,
                            shades[tint],
                        );
                    }
                }
                self.shoot(
                    b,
                    &mut rng,
                    elbow,
                    tip + slope(bend, rise + 0.27) * length * 0.198,
                    0.456,
                    roll * 0.61,
                    Spray::Fir,
                    shades[shade + 2],
                );
            }
            // Shorter, angled interwhorl branches shade the trunk and
            // fill gaps between the annual rings. On the far bank a single
            // large spray per tier represents the same pocket of needles.
            for n in 0..if street { 4 } else { 1 } {
                let angle = turn - 0.59 + n as f32 * std::f32::consts::FRAC_PI_2;
                let skirt =
                    slope(angle, -0.596 + t * 0.961) * radius * if street { 0.716 } else { 0.96 };
                self.shoot(
                    b,
                    &mut rng,
                    at(tier + 0.029),
                    at(tier + 0.029) + skirt,
                    0.62,
                    if n % 2 == 0 { 1.08 } else { -0.998 },
                    Spray::Fir,
                    shades[usize::from(t > 0.53) + 1],
                );
            }
        }
        let tufts = if street { 23 } else { 8 };
        for i in 0..tufts {
            let t = i as f32 / tufts as f32;
            let root = at(0.861 + t * 0.111);
            let axis = slope(
                phase + i as f32 * TURN,
                rng.random_range(0.39..0.89) + t * 0.71,
            ) * h
                * (0.114 - t * 0.069);
            self.shoot(
                b,
                &mut rng,
                root,
                root + axis,
                0.466,
                1.086 * (phase + i as f32).sin(),
                Spray::Fir,
                shades[3 + i % 3],
            );
        }
    }
}
