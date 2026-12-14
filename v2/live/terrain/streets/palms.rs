//! Street palms in metres. Wood and leaves go into the same two batches as
//! the other street trees, preserving the near-camera fade of the whole crown.
use super::*;
use std::f32::consts::{PI, TAU};

const SPIRAL: f32 = 2.3999631;

fn radial(angle: f32) -> Vec3 {
    let (s, c) = angle.sin_cos();
    vec3(c, 0., s)
}

struct Crown {
    origin: Vec3,
    across: Vec3,
    size: f32,
    phase: f32,
    reach: f32,
}

impl Crown {
    // Young palms sit close to the curb. Curl their low fronds back over
    // the bed and allow the full crown above the vehicle clearance plane.
    fn at(&self, offset: Vec3) -> Vec3 {
        let arm = offset * self.size;
        let u = arm.dot(self.across);
        let excess = (u.abs() - 0.88).max(0.);
        // The two long shophouse rows carry overhead wires. Prune back
        // just that side of each crown, leaving the street side broad.
        let reach = if self.across.z * u * self.origin.z > 0. {
            self.reach.min(2.77)
        } else {
            self.reach
        };
        let bend = excess * excess / (excess + reach - 0.88);
        self.origin + arm - self.across * (u.signum() * bend)
    }
}

pub(super) fn palm(b: &mut Block, base: Vec3, along: Vec3, h: f32, tropical: bool) {
    // Independent of the district's RNG: adding a split leaflet must not
    // move a neighbouring tree, drain or street furnishing.
    let seed = u64::from(base.x.to_bits()) << 32 | u64::from(base.z.to_bits());
    let mut rng = StdRng::seed_from_u64(seed);
    let phase = rng.random_range(0.0..TAU);
    let size = (h / 7.9).clamp(0.46, 1.09);
    let across = along.cross(Vec3::Y);
    let length = h - size * if tropical { 1.386 } else { 1.76 };
    let lean = if tropical {
        rng.random_range(0.082..0.163)
    } else {
        rng.random_range(0.027..0.072)
    };
    let bend = along * (phase.cos().signum() * lean * length);
    let spine = |t: f32| {
        base + Vec3::Y * (length * t)
            + bend * (t * (1.75 - 0.75 * t))
            + across * (phase.sin() * t * (0.607 - 0.516 * t))
    };
    let crown = Crown {
        origin: spine(1.),
        size,
        phase,
        across,
        reach: 1.38 + 9. * ((spine(1.).y - 4.26 - 2.38 * size) / 0.91).clamp(0., 1.),
    };
    let radius = if tropical { 0.159 } else { 0.244 } * (0.737 + size * 0.263);
    let girth =
        |t: f32| radius * (1.041 - 0.289 * t + 0.604 * (1. - t).powi(13) + 0.328 * t.powi(18));
    // Continuous stem. Each old leaf scar has a slightly swollen heel
    // over a narrow, recessed underside, wider near the base.
    let rings = (length / if tropical { 0.296 } else { 0.341 }).round() as i32;
    let mut wood = vec![(spine(0.), girth(0.))];
    for i in 1..rings {
        let t = (i as f32 + rng.random_range(-0.133..0.133)) / rings as f32;
        let r = girth(t);
        wood.push((spine(t - 0.026 / length), r * 0.973));
        wood.push((spine(t), r + 0.014));
        wood.push((spine(t + 0.046 / length), r));
    }
    wood.push((spine(1.), girth(1.)));
    b.walls
        .limb(&wood, 10, if tropical { 0x886c52 } else { 0x92745a }, phase);
    boots(b, &crown, radius, tropical, &mut rng);
    if tropical {
        coconut(b, &crown, &mut rng);
    } else {
        fan(b, &crown, &mut rng);
    }
    for i in 0..9 {
        let dir = radial(phase + SPIRAL * i as f32);
        let side = dir.cross(Vec3::Y);
        let h = rng.random_range(1.127..1.61);
        let l = rng.random_range(0.184..0.675);
        let tip = |t: f32| crown.at(dir * (l * t * t) + Vec3::Y * (h * t * (1.32 - 0.32 * t)));
        let width = side * size * rng.random_range(0.042..0.076);
        b.foliage.ribbon(
            &[
                (tip(0.), width * 0.227),
                (tip(0.446), width),
                (tip(0.713), width * 0.85),
                (tip(0.894), width * 0.539),
                (tip(1.), width * 0.027),
            ],
            [0x8eae48, 0x6d943c, 0xabbd61][i % 3],
        );
    }
}

fn boots(b: &mut Block, c: &Crown, r: f32, tropical: bool, rng: &mut StdRng) {
    // Old leaf bases spiral into the neck. The inner stubs are still green
    // while the older heels below them have dried and folded against the bark.
    let rows = if tropical { 16 } else { 28 };
    let scale = c.size;
    for k in 0..rows {
        let dir = radial(c.phase + k as f32 * SPIRAL);
        let side = dir.cross(Vec3::Y);
        let age = k as f32 / rows as f32;
        let collar = c.origin - Vec3::Y * ((0.19 + 0.83 * age) * scale);
        let heel = collar + dir * r * 1.03 + Vec3::Y * 0.084;
        let end =
            heel + dir * (r * (0.26 + 0.51 * (1. - age))) + Vec3::Y * rng.random_range(0.05..0.177);
        let color = if k < 6 {
            [0x626331, 0x97913f, 0x7c7537][k % 3]
        } else {
            [0x815632, 0x945e32, 0x66462b, 0x9b7245][k % 4]
        };
        b.walls.limb(
            &[
                (collar + dir * (0.63 * r), r * 0.328),
                (heel, r * 0.353),
                (end, r * 0.184),
            ],
            5,
            color,
            c.phase,
        );
        if tropical || k >= 18 {
            continue;
        }

        // A spent fan folds over its petiole and shreds into narrow strips.
        // Vary both the heel and the split so there's no horizontal fringe.
        let fall = rng.random_range(0.738..1.276) * scale;
        let reach = rng.random_range(0.177..0.414) * scale;
        let strands = rng.random_range(6..10);
        for n in 0..strands {
            let u = 2. * n as f32 / (strands - 1) as f32 - 1.;
            let offset = side * (u * 0.216 * scale);
            let tip = end
                + dir * (reach * rng.random_range(0.51..1.17))
                + offset * rng.random_range(0.87..1.29)
                - Vec3::Y * (fall * rng.random_range(0.726..1.17));
            let knuckle =
                end + dir * reach * 0.81 + offset * 0.467 + Vec3::Y * rng.random_range(-0.07..0.06);
            let width = (side + dir * rng.random_range(-0.47..0.47))
                * (scale * rng.random_range(0.018..0.04));
            let curl = dir * rng.random_range(0.08..0.17) + offset * 0.21;
            b.foliage.ribbon(
                &[
                    (end, width * 0.39),
                    (knuckle, width * 0.89),
                    (knuckle.lerp(tip, 0.238) + curl, width),
                    (knuckle.lerp(tip, 0.641) + curl * 0.68, width * 0.691),
                    (tip, width * 0.038),
                ],
                [0x917046, 0xb1884e, 0x76603e, 0xb79a66, 0x755532][rng.random_range(0..5)],
            );
        }
    }
}

fn coconut(b: &mut Block, c: &Crown, rng: &mut StdRng) {
    let count = if c.size < 0.71 { 17 } else { 20 };
    for i in 0..count {
        let age = (i as f32 + 0.4) / count as f32;
        let dir = radial(c.phase + i as f32 * SPIRAL + rng.random_range(-0.159..0.159));
        let side = dir.cross(Vec3::Y);
        let length = (0.755 + 2.153 * (age * 2.48).sin()) * rng.random_range(0.937..1.068);
        let twist = rng.random_range(-0.32..0.368);
        let drop = 1.43 - 2.65 * age + rng.random_range(-0.105..0.107);
        let arch = rng.random_range(2.75..3.431) - age * 1.53;
        let root = -Vec3::Y * age * 0.154;
        let at = |t: f32| {
            root + dir * (length * t * (1.28 - 0.28 * t))
                + Vec3::Y * (drop * t + arch * t * (1. - t))
                + side * (twist * t * t)
        };
        let ribs: [(Vec3, f32); 10] = std::array::from_fn(|j| {
            let t = j as f32 / 9.;
            (c.at(at(t)), c.size * (0.037 - 0.034 * t))
        });
        b.walls.limb(
            &ribs,
            4,
            if age > 0.817 { 0x95793b } else { 0x809843 },
            c.phase,
        );
        let shades = if age < 0.24 {
            [0x92a946, 0x749538, 0x698c39, 0x8fa842]
        } else if age < 0.67 {
            [0x3e732f, 0x598533, 0x497f38, 0x446e2c]
        } else if age < 0.9 {
            [0x375f35, 0x436a32, 0x365b30, 0x506a2c]
        } else {
            [0x6a6f2b, 0x7d8236, 0x777331, 0x466125]
        };

        // The angle the pinnae make with the rib closes at its tip. Each
        // half-row follows a common sweep, with tiny tears and local kinks.
        let pairs = (10. + 6.5 * length * c.size.min(1.)) as usize;
        let roll = rng.random_range(-0.21..0.21);
        for j in 0..pairs {
            for sign in [-1., 1.] {
                if age > 0.64 && rng.random_bool(0.064) {
                    continue;
                }
                let shift = 0.5 + sign * 0.167 + rng.random_range(-0.111..0.111);
                let t = 0.081 + 0.91 * (j as f32 + shift) / pairs as f32;
                let k = (9. * t) as usize;
                let joint = ribs[k].0.lerp(ribs[k + 1].0, 9. * t - k as f32);
                let tangent = (ribs[k + 1].0 - ribs[k].0).normalize();
                let fan = (PI * t).sin().sqrt();
                let spread =
                    (0.079 + fan * 0.515) * (1.114 - 0.294 * t) * rng.random_range(0.914..1.128);
                let sweep = 0.134 + 0.259 * t + rng.random_range(-0.037..0.041);
                let hang = (0.107 + 0.337 * age + 0.062 * t)
                    * (0.638 + 0.455 * fan)
                    * rng.random_range(0.821..1.24);
                let reach = side * (sign * spread) + tangent * sweep;
                let lift = 0.283 + roll * sign + rng.random_range(-0.068..0.053);
                let pin = |v: f32| {
                    let curve = v * ((1. - v) * lift - v * hang);
                    c.at(at(t) + reach * v + Vec3::Y * curve)
                };
                let radius = c.size * (0.014 + length * 0.34 / pairs as f32) * (0.65 + 0.35 * fan);
                // Roll the outer blade away from the rib as its tip sags.
                let edge = tangent * (-sign * radius);
                let flick = Vec3::Y * (radius * rng.random_range(-0.415..0.512));
                let tint = if age > 0.881 && rng.random_bool(0.285) {
                    0x92713d
                } else {
                    shades[rng.random_range(0..4)]
                };
                b.foliage.ribbon(
                    &[
                        (joint, edge * 0.694),
                        (pin(0.303), edge + flick * 0.25),
                        (pin(0.671), edge * 0.728 + flick),
                        (pin(1.), (edge + flick) * 0.026),
                    ],
                    tint,
                );
            }
        }
    }
    // A small cluster in the axil, gently tipped toward the drooping side.
    for k in 0..6 {
        let dir = radial(c.phase + 0.564 * k as f32);
        let fruit =
            c.at(
                dir * (0.253 + 0.055 * (k % 2) as f32) - Vec3::Y * (0.221 + 0.157 * (k % 2) as f32)
            );
        b.walls
            .limb(&[(c.origin, 0.021), (fruit, 0.011)], 4, 0x6a712a, c.phase);
        b.walls.add(
            Sphere::new(1.).mesh().uv(7, 4),
            fruit,
            vec3(0.104, 0.138, 0.104) * c.size,
            Quat::from_rotation_arc(Vec3::Y, (Vec3::Y - dir * 0.396).normalize()),
            [0x816e32, 0x92902e, 0x758131][k % 3],
        );
    }
}

fn fan(b: &mut Block, c: &Crown, rng: &mut StdRng) {
    let count = if c.size < 0.71 { 23 } else { 28 };
    for i in 0..count {
        let age = (i as f32 + 0.21) / count as f32;
        let dir = radial(c.phase + i as f32 * SPIRAL + rng.random_range(-0.108..0.118));
        let pitch = 1.33 - age * 1.974 + rng.random_range(-0.094..0.088);
        let (v, h) = pitch.sin_cos();
        let axis = dir * h + Vec3::Y * v;
        let side =
            Quat::from_axis_angle(axis, rng.random_range(-0.293..0.293)) * dir.cross(Vec3::Y);
        let normal = side.cross(axis);
        let base = -Vec3::Y * (age * 0.174);
        let heel = base + axis * rng.random_range(0.617..0.976);
        let petiole = |t: f32| c.at(base.lerp(heel, t) + normal * (t * (1. - t) * 0.39));
        b.walls.limb(
            &[
                (petiole(0.), 0.049 * c.size),
                (petiole(0.344), 0.038 * c.size),
                (petiole(0.701), 0.028 * c.size),
                (petiole(1.), 0.021 * c.size),
            ],
            5,
            if age > 0.796 { 0x957542 } else { 0x7b9048 },
            c.phase,
        );
        let shades = if age < 0.23 {
            [0x94a954, 0x7c973f, 0x89a34e]
        } else if age < 0.58 {
            [0x547d38, 0x4d7533, 0x648a3e]
        } else if age < 0.81 {
            [0x51713d, 0x476633, 0x526d36]
        } else if age < 0.941 {
            [0x676831, 0x75763f, 0x836934]
        } else {
            [0x93723d, 0xa3844c, 0x80673e]
        };
        // Fold a fan about its costa. Joined pleats near the heel separate
        // into arching fingers with rolled, gravity-bent ends. Dry lower
        // fans split further back, with some strands curling under the disc.
        let opening = rng.random_range(1.109..1.394);
        let radius = rng.random_range(0.947..1.141);
        let segments = if age < 0.22 || c.size < 0.71 { 17 } else { 23 };
        let curl = rng.random_range(0.252..0.476);
        for k in 0..segments {
            let t = (k as f32 + 0.5) * 2. / segments as f32 - 1.;
            let (s, co) = (t * opening).sin_cos();
            let ray = axis * co + side * s;
            let across = side * co - axis * s;
            let crease = if k % 2 == 0 { 0.20 } else { -0.20 };
            let l = radius * (1. - t.abs() * 0.26);
            let half = opening * l * c.size / segments as f32;
            let fold = (across + normal * crease) * half;
            let roll = normal * (half * rng.random_range(-0.417..0.524));
            let hang = (0.121 + 0.354 * age + 0.067 * t.abs()) * rng.random_range(0.732..1.189);
            let split = 0.59 - 0.212 * age + rng.random_range(-0.061..0.065);
            let reach = rng.random_range(0.916..1.079);
            let bend = rng.random_range(-0.035..0.034);
            let point = |q: f32| {
                let f = ((q - split) / (1. - split)).max(0.);
                c.at(heel
                    + ray * (l * q * (1. - 0.122 * f * f))
                    + normal * (q * (1. - q) * curl - t * t * q * 0.131)
                    + across * (bend * f)
                    - Vec3::Y * (hang * f * f))
            };
            let end = point(reach);
            b.foliage.ribbon(
                &[
                    (c.at(heel), fold * 0.064),
                    (point(0.282), fold * 0.322),
                    (point(split), fold * (split * 1.087)),
                    (
                        point(split + (reach - split) * 0.518),
                        fold * 0.599 + roll * 0.32,
                    ),
                    (end, (fold + roll) * 0.034),
                ],
                shades[rng.random_range(0..3)],
            );
            if age > 0.57 && rng.random_bool(0.136) {
                let strand =
                    end + dir * 0.044 - Vec3::Y * (c.size * rng.random_range(0.097..0.219));
                b.foliage.ribbon(
                    &[
                        (point(reach - 0.119), fold * 0.168),
                        (end, fold * 0.089),
                        (strand, fold * 0.016),
                    ],
                    0xaa874e,
                );
            }
        }
    }
}

/// Broad leaves, red ginger and soft mondo grass at the edge of the bed.
/// Keep the central root flare and both parallel walking lanes free.
pub(super) fn tropical_bed(b: &mut Block, p: Vec3, along: Vec3, rng: &mut StdRng) {
    let across = along.cross(Vec3::Y);
    let phase = rng.random_range(0.0..TAU);
    for sign in [-1., 1.] {
        for group in [0, 1] {
            let base = p
                + along * (sign * if group == 0 { 1.025 } else { 0.506 })
                + across * (if group == 0 { -0.056 } else { 0.164 } * sign);
            for i in 0..13 {
                let a = phase + SPIRAL * i as f32 + sign + group as f32;
                let dir = radial(a);
                let side = dir.cross(Vec3::Y);
                let length = rng.random_range(0.451..0.673);
                let height = rng.random_range(0.527..0.953);
                let size = if group == 0 { 1. } else { 0.744 };
                let leaf = |t: f32| {
                    base + (dir * (length * t * t) + Vec3::Y * (height * t * (1.871 - 1.17 * t)))
                        * size
                };
                let half = side * size * rng.random_range(0.099..0.149);
                let twist = Vec3::Y * size * (0.087 * a.sin());
                b.foliage.ribbon(
                    &[
                        (leaf(0.), half * 0.065),
                        (leaf(0.283), half * 0.181),
                        (leaf(0.472), half * 0.793),
                        (leaf(0.648), half + twist * 0.384),
                        (leaf(0.833), half * 0.692 + twist * 0.763),
                        (leaf(1.), (half + twist) * 0.021),
                    ],
                    [0x24522b, 0x36763c, 0x589743, 0x225d35][i % 4],
                );
            }
            if group > 0 {
                continue;
            }
            for i in -1..=1 {
                let foot = base + along * (i as f32 * 0.171);
                let stalk = foot
                    + Vec3::Y * rng.random_range(0.689..0.995)
                    + along * (i as f32 * 0.176)
                    + across * ((phase + i as f32).sin() * 0.166);
                let knee = foot.lerp(stalk, 0.61) - along * (i as f32 * 0.048);
                b.walls.limb(
                    &[(foot, 0.017), (knee, 0.011), (stalk, 0.008)],
                    5,
                    0x597437,
                    phase,
                );
                for k in 0..16 {
                    let dir = radial(phase + i as f32 + SPIRAL * k as f32);
                    let t = k as f32 / 16.;
                    let spur = knee.lerp(stalk, 0.465 + t * 0.531);
                    let side = dir.cross(Vec3::Y) * (0.042 - 0.017 * t);
                    let out = dir * (0.083 - 0.055 * t);
                    let up = Vec3::Y * (0.061 + 0.017 * t);
                    b.foliage.ribbon(
                        &[
                            (spur, side * 0.214),
                            (spur + out * 0.614 + up * 0.239, side),
                            (spur + out * 0.798 + up * 0.768, side * 0.697),
                            (spur + out + up, side * 0.081),
                        ],
                        [0xac2b31, 0xd63b2a, 0xed5032, 0xf48c37][k / 4],
                    );
                }
            }
        }
        // Scattered runners interrupt the row of taller grass at the front.
        for j in -3..=3 {
            let a = phase + j as f32 * 1.934 + sign;
            let clump = p
                + along * (j as f32 * 0.463 + a.sin() * 0.076)
                + across * sign * (0.409 + 0.061 * a.cos());
            for k in 0..13 {
                let dir = radial(k as f32 * SPIRAL + a);
                let pitch = rng.random_range(0.212_f32..1.506);
                let length = rng.random_range(0.196..0.308);
                let start = clump + dir * 0.022;
                let end = start + (dir * pitch.cos() + Vec3::Y * pitch.sin()) * length;
                let width = dir.cross(Vec3::Y) * (0.013 + 0.004 * (a + k as f32).cos());
                let bow = Vec3::Y * (0.144 - 0.067 * pitch);
                b.foliage.ribbon(
                    &[
                        (start, width * 0.561),
                        (start.lerp(end, 0.312) + bow * 0.81, width),
                        (start.lerp(end, 0.688) + bow, width * 0.617),
                        (end, width * 0.032),
                    ],
                    [0x477535, 0x669747, 0x30613a][k % 3],
                );
                if k % 3 == 0 {
                    let ground = clump - along * (0.203 * (j as f32).signum());
                    let edge = dir.cross(Vec3::Y) * 0.051;
                    b.foliage.ribbon(
                        &[
                            (ground, edge * 0.217),
                            (ground + dir * 0.079 + Vec3::Y * 0.124, edge),
                            (ground + dir * 0.174 + Vec3::Y * 0.089, edge * 0.09),
                        ],
                        [0x44793b, 0x355f31][k % 2],
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(tree: &Mesh, mut inspect: impl FnMut(Vec3)) -> usize {
        for &p in tree
            .attribute(Mesh::ATTRIBUTE_POSITION)
            .unwrap()
            .as_float3()
            .unwrap()
        {
            let p = Vec3::from_array(p);
            assert!(p.is_finite());
            inspect(p);
        }
        for &n in tree
            .attribute(Mesh::ATTRIBUTE_NORMAL)
            .unwrap()
            .as_float3()
            .unwrap()
        {
            assert!(Vec3::from_array(n).is_normalized());
        }
        tree.indices().unwrap().len() / 3
    }

    #[test]
    fn crowns_clear_the_sidewalk_and_stay_inside_the_street_mesh_budget() {
        for (i, h) in [3.7, 4.56, 5., 5.39, 5.61, 6.35, 6.88, 7.52, 8.19, 9.8]
            .into_iter()
            .enumerate()
        {
            let base = vec3(i as f32 * 3.172, 0.31, 3.171 - i as f32);
            for along in [Vec3::X, Vec3::Z] {
                let across = along.cross(Vec3::Y);
                for tropical in [true, false] {
                    // The forecourt also uses five-metre palms for both sites.
                    if !tropical && h < 6.87 && h != 5. {
                        continue;
                    }
                    let mut tree = Block::default();
                    palm(&mut tree, base, along, h, tropical);
                    let wood = check(&tree.walls.0.unwrap(), |p| {
                        if p.y < 2.2 {
                            assert!((p - base).dot(across).abs() < 0.78);
                            assert!((p - base).dot(along).abs() < 1.74);
                        }
                    });
                    let foliage = check(&tree.foliage.mesh(), |p| {
                        assert!(p.y > 2.3, "low frond on {h} m palm at {p:?}");
                        if along == Vec3::X {
                            let toward_rail = (p.z - base.z) * base.z.signum();
                            assert!(toward_rail < 2.31, "utility crossarm at {p:?}");
                        }
                        if p.y < 4.16 {
                            assert!(
                                (p - base).dot(across).abs() < 1.53,
                                "frond over roadway at {p:?}"
                            );
                        }
                    });
                    assert!(
                        wood + foliage < if h < 5.6 { 12_000 } else { 17_500 },
                        "{wood} wood + {foliage} leaf triangles"
                    );
                }
            }
        }
    }

    #[test]
    fn both_understories_fit_the_planter_and_leave_the_paths_free() {
        let mut rng = StdRng::seed_from_u64(142);
        for along in [Vec3::X, Vec3::Z] {
            for tropical in [true, false] {
                let mut bed = Block::default();
                let p = vec3(13., 0.337, 19.);
                if tropical {
                    tropical_bed(&mut bed, p, along, &mut rng);
                } else {
                    climate::desert_bed(&mut bed, p, along, &mut rng);
                }
                let mut triangles = 0;
                for mesh in [bed.walls.0.unwrap(), bed.foliage.mesh()] {
                    triangles += check(&mesh, |v| {
                        let local = v - p;
                        assert!(local.dot(along).abs() < 1.847);
                        assert!(local.dot(along.cross(Vec3::Y)).abs() < 0.798);
                        assert!(local.y < 1.53);
                    });
                }
                if tropical {
                    assert!(bed.gravel.0.is_none());
                } else {
                    let rocks = bed.gravel.0.expect("gravel in the desert bed");
                    triangles += check(&rocks, |v| {
                        let local = v - p;
                        assert!(local.dot(along).abs() < 1.75);
                        assert!(local.dot(along.cross(Vec3::Y)).abs() < 0.71);
                    });
                    let points = rocks
                        .attribute(Mesh::ATTRIBUTE_POSITION)
                        .unwrap()
                        .as_float3()
                        .unwrap();
                    let n = points.len() / 26;
                    assert_eq!(points.len(), 26 * n);
                    for rock in points.chunks_exact(n) {
                        assert!(rock.iter().any(|v| v[1] < p.y));
                        assert!(rock.iter().any(|v| v[1] > p.y));
                    }
                }
                assert!(triangles < 8_000, "{triangles} bed triangles");
            }
        }
    }
}
