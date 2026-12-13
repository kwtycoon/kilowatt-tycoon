//! Ottawa-style portable washroom. The skids, pressed panels, door
//! and canopy have their own contact points in the reversing shot.
use super::*;
mod shell;

const PURPLE: u32 = 0x814abb;
const RIB: u32 = 0x995fc0;
const EDGE: u32 = 0x633383;
const SEAM: f32 = 1.009;
const DECK: f32 = 0.117;

#[derive(Clone, Copy)]
pub enum Part {
    Sill,
    Lower,
    Upper,
    Cap,
    Door,
}

fn base() -> Block {
    let mut b = Block::default();
    let f = &mut b.fixtures;
    f.block([0., 0.092, 0.], [1.118, 0.049, 1.125], INK);
    for s in SIDES {
        f.block([s * 0.489, 0.054, 0.], [0.168, 0.104, 1.16], 0x28242a);
        for dx in [-0.033, 0.033] {
            f.block(
                [s * 0.489 + dx, 0.035, 0.582],
                [0.047, 0.058, 0.01],
                0x121216,
            );
        }
        f.block([s * 0.488, 0.115, 0.], [0.093, 0.024, 1.136], STEEL);
    }
    for i in -7..=7 {
        f.block(
            [0.054 * i as f32, 0.117, 0.189],
            [0.032, 0.011, 0.74],
            0x434349,
        );
    }
    b
}

fn hardware(b: &mut Block) {
    let f = &mut b.fixtures;
    for y in [0.173, 0.756, 1.342, 1.913] {
        f.block([-0.356, y, 0.613], [0.064, 0.087, 0.009], TIN);
        for j in -1..=1 {
            let y = y + 0.026 * j as f32;
            f.post(
                -0.359,
                0.621,
                y - 0.012,
                y + 0.012,
                0.009,
                if j == 0 { STEEL } else { IVORY },
            );
        }
        for s in SIDES {
            f.rod(
                vec3(-0.336, y + s * 0.028, 0.612),
                vec3(-0.336, y + s * 0.028, 0.625),
                0.005,
                INK,
            );
        }
    }
    let p = vec3(0.239, 1.014, 0.624);
    f.block(p.to_array(), [0.14, 0.124, 0.027], 0x3a3643);
    f.block(
        (p + Vec3::Z * 0.015).to_array(),
        [0.121, 0.111, 0.022],
        0xaba9a2,
    );
    f.block(
        (p + vec3(0.041, 0., 0.03)).to_array(),
        [0.032, 0.106, 0.022],
        INK,
    );
    f.post(0.296, 0.678, 0.964, 1.066, 0.013, STEEL);
    for (z, r, tint) in [(0.65, 0.033, INK), (0.656, 0.025, 0x2fdd88)] {
        f.rod(vec3(0.212, p.y, z), vec3(0.212, p.y, z + 0.008), r, tint);
    }
    // Hinge-side serial plate and inspection sticker.
    f.block([-0.282, 0.308, 0.617], [0.098, 0.059, 0.003], IVORY);
    for i in 0..10 {
        f.block(
            [-0.316 + i as f32 * 0.0074, 0.309, 0.619],
            [0.002 + 0.001 * (i % 3) as f32, 0.039, 0.002],
            INK,
        );
    }
}

/// Shift Relief hires out the site's crew facilities. The hard hat,
/// brim and lettering travel on the skin all the way to the ground.
fn badge(b: &mut Block) {
    let white = 0xfffdf5;
    for (word, y) in [("SHIFT", 1.573), ("RELIEF", 1.423)] {
        decal(
            b,
            word,
            vec3(0., y, 0.602),
            vec2(0.526, 0.124),
            Quat::IDENTITY,
            white,
        );
    }
    let f = &mut b.paint;
    let amber = 0xffba2d;
    for i in -14..=14 {
        let x = 0.008 * i as f32;
        let height = 0.088 * (1. - (x / 0.118).powi(2)).sqrt();
        f.block(
            [x, 1.719 + 0.5 * height, 0.599],
            [0.0081, height, 0.003],
            amber,
        );
    }
    f.block([0., 1.772, 0.603], [0.034, 0.094, 0.002], GOLD);
    f.block([0., 1.708, 0.601], [0.269, 0.019, 0.004], amber);
    for s in SIDES {
        f.block([0.209 * s, 1.711, 0.601], [0.082, 0.013, 0.003], white);
        f.block([0.188 * s, 1.747, 0.601], [0.048, 0.013, 0.003], white);
    }
    f.block([0., 1.329, 0.601], [0.525, 0.012, 0.003], amber);
}

pub(super) fn parts() -> Vec<(Part, Block)> {
    let mut parts = vec![(Part::Sill, base())];
    for (part, lo, hi) in [(Part::Lower, DECK, SEAM), (Part::Upper, SEAM, 2.061)] {
        let mut b = Block::default();
        shell::sides(&mut b, lo, hi);
        parts.push((part, b));
    }
    let mut b = Block::default();
    shell::door(&mut b);
    hardware(&mut b);
    badge(&mut b);
    parts.push((Part::Door, b));
    parts.push((Part::Cap, shell::cap()));
    parts
}

impl Part {
    pub(super) fn local(self, t: f32) -> Transform {
        let k = crush(t);
        let since = t - CONTACT;
        let skid = Vec3::X * (0.143 * k);
        // Let the bottom edge slide under load. Both folds meet at the
        // belt line. The shell loses width as it goes under the wheel.
        let shrink = vec3(1. - 0.926 * k, 1. - 0.131 * k, 1. - 0.087 * k);
        let roll = -1.496 * k;
        let anchor = skid + Vec3::Y * (DECK - 0.569 * roll.sin() * shrink.x);
        let tilted = |base: Vec3, lo: f32, tilt: f32| {
            let q = Quat::from_rotation_z(tilt);
            Transform::from_translation(base - q * (Vec3::Y * lo * shrink))
                .with_rotation(q)
                .with_scale(shrink)
        };
        let lower = tilted(anchor, DECK, roll);
        match self {
            Self::Sill => Transform::from_translation(skid),
            Self::Lower => lower,
            Self::Upper => tilted(
                lower.transform_point(Vec3::Y * SEAM),
                SEAM,
                roll - 0.111 * k,
            ),
            Self::Door => {
                // The hardware follows the shell up to the shear point.
                let at_release = Self::Lower.local(t.min(CONTACT + 0.123));
                let spin = ramp(since, 0.123, 0.883);
                let hinge = vec3(-0.36, 1.116, 0.588);
                let p = vec3(0., 1.116, 0.588);
                let swing = ramp(since, 0.085, 0.352);
                let yaw = -1.014 * swing + 0.519 * spin;
                let q = at_release.rotation.slerp(Quat::IDENTITY, spin)
                    * Quat::from_euler(
                        EulerRot::YXZ,
                        yaw,
                        -FRAC_PI_2 * spin,
                        -0.326 * (PI * spin).sin(),
                    );
                let start = at_release.transform_point(hinge)
                    + at_release.rotation * Quat::from_rotation_y(yaw) * (p - hinge);
                let drop = vec3(1.047, 0.052, 1.462);
                let bounce = 0.072 * (PI * ramp(since, 0.883, 1.143)).sin();
                let at = start.lerp(drop, spin) + Vec3::Y * (0.389 * (PI * spin).sin() + bounce);
                Transform::from_translation(at - q * p).with_rotation(q)
            }
            Self::Cap => {
                let at_release = Self::Upper.local(t.min(CONTACT + 0.136));
                let k = ramp(since, 0.136, 1.091);
                let p = vec3(0., 2.171, 0.);
                let q = at_release.rotation.slerp(Quat::IDENTITY, k)
                    * Quat::from_euler(EulerRot::YXZ, 2.1 * k, PI * k, -0.178 * (PI * k).sin());
                let bounce = 0.099 * (PI * ramp(since, 1.091, 1.424)).sin();
                let center = at_release
                    .transform_point(p)
                    .lerp(vec3(2.526, 0.169, 1.169), k)
                    + Vec3::Y * (0.643 * (PI * k).sin() + bounce);
                Transform::from_translation(center - q * p).with_rotation(q)
            }
        }
    }
}

#[cfg(test)]
#[test]
fn wall_folds_on_the_pressed_seam() {
    for f in 222..302 {
        let t = f as f32 / 30.;
        let a = Part::Lower.local(t);
        let b = Part::Upper.local(t);
        let seam = Vec3::Y * SEAM;
        assert!(a.transform_point(seam).distance(b.transform_point(seam)) < 1e-5);
        for side in SIDES {
            assert!(a.transform_point(vec3(side * 0.55, DECK, 0.)).y >= DECK - 0.001);
            assert!(b.transform_point(vec3(side * 0.55, 2.06, 0.)).y > 0.);
        }
    }
}
