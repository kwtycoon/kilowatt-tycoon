//! Deciduous street planting. The wood carries every terminal shoot, so
//! walking under a crown also gives a complete view of the branch structure.
use super::*;
use rand::SeedableRng;
use std::f32::consts::{FRAC_PI_2, TAU};

const TURN: f32 = 2.3999631;

fn flat(angle: f32) -> Vec3 {
    let (z, x) = angle.sin_cos();
    vec3(x, 0., z)
}

fn direction(angle: f32, pitch: f32) -> Vec3 {
    let (up, side) = pitch.sin_cos();
    flat(angle) * side + Vec3::Y * up
}

// Related shoots change colour together, often well before an adjacent
// bough. The leaf blades also receive local shading from the atlas.
struct Crown {
    colours: [u32; 6],
    species: Spray,
    span: f32,
    floor: f32,
    scale: f32,
}

impl Crown {
    fn flush(
        &self,
        leaves: &mut Foliage,
        rng: &mut StdRng,
        node: Vec3,
        heading: f32,
        tint: usize,
        outward: Vec3,
    ) {
        let size = self.scale * rng.random_range(0.80..1.16);
        for i in 0..4 {
            // Alternate two flatter, drooping side sprays with an upright tip.
            let pitch = if i == 0 {
                rng.random_range(0.28..1.32)
            } else {
                rng.random_range(-0.93..0.68)
            };
            let yaw = heading
                + match i {
                    1 => rng.random_range(0.56..1.94),
                    2 => rng.random_range(-1.94..-0.56),
                    3 => rng.random_range(1.94..4.42),
                    _ => rng.random_range(-0.51..0.51),
                };
            let length = size * rng.random_range(0.74..1.13);
            let half = length * rng.random_range(0.323..0.504);
            let mut end = direction(yaw, pitch) * length;
            // Reserve a continuous walking clearance even under small stock.
            end.y = end.y.max(self.floor + half * 1.4 - node.y);
            let roll = rng.random_range(-1.18..1.21);
            let right =
                Quat::from_axis_angle(end.normalize_or(Vec3::Y), roll) * flat(yaw + FRAC_PI_2);
            let tint = (tint + rng.random_range(0..=1) + usize::from(i == 0)).min(5);
            leaves.spray(
                node,
                end,
                right * half,
                outward,
                self.colours[tint],
                self.species,
                rng.random_range(0..8),
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn branch(
        &self,
        b: &mut Block,
        rng: &mut StdRng,
        origin: Vec3,
        yaw: f32,
        r: f32,
        k: f32,
        depth: f32,
    ) {
        let declination = (k - 0.31).abs() * 1.1;
        let reach = self.span * (1. - declination.powf(1.92)) * rng.random_range(0.69..1.12);
        let rise = depth * (0.285 - 0.215 * k) * rng.random_range(0.68..1.22);
        let curl = rng.random_range(-0.43..0.44);
        let mut main = [(origin, r); 5];
        for i in 1..=4 {
            let t = i as f32 * 0.25;
            let bend = flat(yaw + t * curl + rng.random_range(-0.16..0.16));
            let up = rise
                * match i {
                    1 => 0.39,
                    2 => 0.19,
                    3 => 0.14,
                    _ => 0.28,
                };
            let segment = bend * reach * rng.random_range(0.186..0.30) + Vec3::Y * up;
            main[i] = (main[i - 1].0 + segment, r * (1.08 - 0.93 * t));
        }
        b.walls.limb(&main, 8, 0x63493b, yaw);
        let flush = rng.random_range(0..=1) + (k * 1.68) as usize;
        let offset = if rng.random_bool(0.5) { 0. } else { 1. };
        // Scaffold, laterals and terminal forks are rooted on one another.
        // Leave a few dead ends visible beneath the outer leaf mass.
        for i in 0..5 {
            let t = i as f32 * 0.25;
            let j = 1 + (3 * i) / 4;
            let (start, radius) = main[j];
            let sign = if (offset + i as f32) % 2. < 1. {
                1.
            } else {
                -1.
            };
            let angle = yaw
                + curl * t
                + sign
                    * if i == 4 {
                        0.14
                    } else {
                        rng.random_range(0.54..1.51)
                    };
            let length = self.scale * rng.random_range(0.56..1.15) * (1.2 - 0.35 * k);
            let arch = rng.random_range(0.03..1.19);
            let elbow = start + direction(angle, arch) * length * 0.54;
            let fork = elbow + direction(angle + sign * 0.34, arch + 0.17) * length * 0.49;
            let rad = (radius * 0.42).max(0.006);
            b.walls.limb(
                &[(start, rad), (elbow, rad * 0.62), (fork, rad * 0.29)],
                5,
                0x74523a,
                angle,
            );
            if i == 0 && rng.random_bool(0.17) {
                continue;
            }
            let tint = flush + usize::from(i >= 3);
            for shoot in 0..3 {
                let side = match shoot {
                    0 => -1.,
                    1 => 1.,
                    _ => 0.,
                };
                let origin = if shoot == 0 { elbow } else { fork };
                let a = angle + side * rng.random_range(0.84..1.59);
                let aim = direction(a, rng.random_range(-0.22..1.26));
                let node = origin + aim * length * rng.random_range(0.31..0.62);
                b.walls
                    .limb(&[(origin, rad * 0.35), (node, 0.002)], 4, 0x815b39, a);
                let outward = flat(yaw) * 0.66 + aim * 0.39 + Vec3::Y * (k - 0.13);
                self.flush(&mut b.foliage, rng, node, a, tint, outward);
            }
        }
    }
}

pub(in super::super) fn tree(
    b: &mut Block,
    seed: &mut StdRng,
    base: Vec3,
    h: f32,
    palette: [u32; 6],
) {
    let rng = &mut StdRng::seed_from_u64(seed.random());
    let angle = rng.random_range(0.0..TAU);
    let radius = (h * rng.random_range(0.016..0.025)).clamp(0.068, 0.196);
    let bark = [0x513c31, 0x57463b, 0x665342, 0x5a4a42][rng.random_range(0..4)];
    let narrow = palette == FALL[1] && rng.random_bool(0.62);
    let fork = (0.316 * h).max(2.18).min(h * 0.66);
    let depth = h - fork;
    let crown = Crown {
        colours: palette,
        species: if narrow { Spray::Birch } else { Spray::Maple },
        span: (h * if narrow {
            0.162
        } else {
            rng.random_range(0.203..0.282)
        })
        .min(2.34),
        floor: base.y + 1.98,
        scale: (h * 0.106).min(0.876).min(depth * 0.213) * if narrow { 0.93 } else { 1. },
    };

    // The major root flare is continuous with the stem. Smaller buttresses
    // disappear below the mulch at different angles and distances.
    for i in 0..6 {
        let a = angle + i as f32 * 1.047 + rng.random_range(-0.19..0.19);
        let side = flat(a);
        let shoulder = base + radius * (side * 0.62 + Vec3::Y * rng.random_range(1.16..2.65));
        let tip = base + side * (radius * rng.random_range(2.03..3.3)).min(0.61);
        b.walls.limb(
            &[
                (shoulder, radius * 0.38),
                (base + side * radius * 1.37, radius * 0.5),
                (tip - Vec3::Y * 0.067, radius * 0.11),
            ],
            7,
            bark,
            a,
        );
    }
    let lean = flat(angle) * rng.random_range(0.007..0.073);
    let bend = flat(angle + 1.54) * rng.random_range(-0.04..0.053);
    let first = base + (Vec3::Y + lean) * fork;
    let mut trunk = vec![
        (base - Vec3::Y * 0.045, radius * 1.61),
        (base + Vec3::Y * 0.16, radius * 1.19),
        (base + (Vec3::Y + lean + bend) * fork * 0.34, radius),
        (
            base + (Vec3::Y + lean - bend * 0.32) * fork * 0.75,
            radius * 0.9,
        ),
    ];
    let count = rng.random_range(10..=13);
    let mut at = first;
    for n in 0..count {
        let k = n as f32 / (count - 1) as f32;
        let yaw = angle + n as f32 * TURN + rng.random_range(-0.44..0.34);
        let rad = radius * (0.84 - 0.739 * k);
        trunk.push((at, rad));
        crown.branch(b, rng, at, yaw, rad * (0.51 + 0.32 * k), k, depth);
        at += (Vec3::Y + lean + flat(yaw + 1.57) * rng.random_range(0.07..0.38))
            * depth
            * (0.79 / count as f32);
    }
    trunk.push((at, 0.005));
    b.walls.limb(&trunk, 16, bark, angle);
    for i in 0..3 {
        crown.flush(&mut b.foliage, rng, at, angle + i as f32 * TURN, 3, Vec3::Y);
    }
}

pub(in super::super) fn shrubs(b: &mut Block, seed: &mut StdRng, p: Vec3, radius: f32, h: f32) {
    let rng = &mut StdRng::seed_from_u64(seed.random());
    let kind = rng.random_range(0..4);
    let flower = [0xffebbb, 0xf3bb40, 0xd45c22, 0xeff0e2][kind];
    let leaves = [
        [0x25321b, 0x364726, 0x456035, 0x64743d, 0x8d9d59, 0xb6bb69],
        [0x182b20, 0x29452a, 0x405331, 0x577142, 0x738850, 0xaac485],
        [0x372319, 0x562a1b, 0x744019, 0x93662a, 0xb38135, 0xe3ae51],
        [0x1d3024, 0x2a4629, 0x415833, 0x64764f, 0x87a061, 0x9faf73],
    ][kind];
    let phase = rng.random_range(0.0..TAU);
    let blossoms = rng.random_range(0..=9);
    for i in 0..16 {
        let a = phase + i as f32 * TURN;
        let level = (i as f32 + 0.3) / 16.;
        let reach = radius * (0.94 - level * 0.82) * rng.random_range(0.68..1.03);
        let d = flat(a) * reach;
        let height = h * (0.34 + level * 0.49) * rng.random_range(0.87..1.12);
        let joint = p + Vec3::Y * height * 0.39 + d * 0.25;
        let tip = p + Vec3::Y * height + d;
        b.walls.limb(
            &[(p + d * 0.11, 0.011), (joint, 0.007), (tip, 0.003)],
            4,
            0x5a412a,
            a,
        );
        for j in 0..7 {
            let t = j as f32 / 6.;
            let yaw = a + j as f32 * TURN;
            let pitch = rng.random_range(-0.54..0.51) + 0.88 * t;
            let len = (radius + h) * rng.random_range(0.224..0.346);
            let aim = direction(yaw, pitch);
            let base = joint.lerp(tip, t);
            let side =
                Quat::from_axis_angle(aim, rng.random_range(-1.06..1.02)) * flat(yaw + FRAC_PI_2);
            let shade = (level + t * 2.93) as usize + rng.random_range(0..=2);
            b.foliage.spray(
                base,
                aim * len,
                side * (len * 0.407),
                flat(a) + Vec3::Y * t,
                leaves[shade],
                Spray::Shrub,
                rng.random_range(0..8),
            );
        }
        if i >= blossoms {
            continue;
        }
        let crest = tip + Vec3::Y * h * rng.random_range(0.19..0.32);
        b.walls
            .limb(&[(tip, 0.0031), (crest, 0.002)], 3, 0x485523, a);
        let r = rng.random_range(0.021..0.041);
        for j in 0..6 {
            let azimuth = a + j as f32 * TAU / 6.;
            let span = flat(azimuth) * r;
            let w = flat(azimuth + FRAC_PI_2) * r;
            let v = Vec3::Y * r;
            b.foliage.ribbon(
                &[
                    (crest, w * 0.06),
                    (crest + span * 0.53 + v * 0.35, w * 0.31),
                    (crest + span + v * 0.31, w * 0.107),
                ],
                flower,
            );
        }
        b.foliage.blade(crest, a, 1.3, r * 0.67, r * 0.29, 0xe6932c);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn trees_are_grounded_and_clear_the_walkway() {
        for i in 0..15 {
            let h = [3.7, 4.43, 5.42, 7., 9.79][i / 3];
            let mut b = Block::default();
            let mut rng = StdRng::seed_from_u64(261 + i as u64);
            tree(&mut b, &mut rng, Vec3::ZERO, h, FALL[i % 3]);
            let verts = &b.foliage.positions;
            let wood = b.walls.0.unwrap();
            let positions = wood
                .attribute(Mesh::ATTRIBUTE_POSITION)
                .unwrap()
                .as_float3()
                .unwrap();
            assert!(positions.iter().any(|p| p[1] < 0.));
            assert!(
                positions
                    .iter()
                    .all(|p| p[1] >= 1.90 || Vec3::from(*p).xz().length() < 0.73)
            );
            assert!(verts.iter().all(|p| p[1] >= 1.88));
            let highest = verts.iter().map(|p| p[1]).fold(0_f32, f32::max);
            assert!(
                (h * 0.85..h * 1.19).contains(&highest),
                "h={h} top={highest}"
            );
            assert!(b.foliage.indices.len() / 3 + wood.indices().unwrap().len() / 3 < 12000);
            for (&t, &n) in b.foliage.tangents.iter().zip(&b.foliage.normals) {
                let tangent = Vec4::from(t);
                let normal = Vec3::from(n);
                assert!(normal.is_normalized() && tangent.truncate().is_normalized());
                assert!(normal.dot(tangent.truncate()).abs() < 0.001);
                assert_eq!(tangent.w.abs(), 1.);
            }
            assert_eq!(verts.len(), b.foliage.uv.len());
            assert_eq!(verts.len(), b.foliage.tangents.len());
        }
    }
}
