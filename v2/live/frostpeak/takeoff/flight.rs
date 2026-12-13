//! Seven drakes in loose echelon. The rearmost bird turns towards the
//! lens and interrupts one wingbeat, then accelerates to regain formation.
use super::*;
use crate::live::scenery::Batch;

#[derive(Component, Clone, Copy)]
pub(super) enum Part {
    Bird(usize),
    Head(usize),
    Wing(usize, f32),
    Tips(usize, f32),
}

const FRIEND: usize = 5;
const GREEN: u32 = 0x145544;
const BILL: u32 = 0xffac22;
const INK: u32 = 0x1a2336;

pub(super) fn oval(b: &mut Batch, p: Vec3, r: Vec3, rot: Quat, c: u32) {
    b.add(Sphere::new(1.).mesh().uv(18, 13), p, r, rot, c);
}

fn duck() -> Batch {
    let mut b = Batch::default();
    let flat = Quat::from_rotation_x(-0.026);
    oval(
        &mut b,
        Vec3::ZERO,
        vec3(0.107, 0.091, 0.259),
        flat,
        0xd1cfc6,
    );
    oval(
        &mut b,
        vec3(0., 0.002, 0.147),
        vec3(0.099, 0.095, 0.136),
        flat,
        0x8e462e,
    );
    oval(
        &mut b,
        vec3(0., 0.013, 0.252),
        vec3(0.055, 0.061, 0.029),
        flat,
        0xfff6e3,
    );
    oval(
        &mut b,
        vec3(0., 0.013, 0.276),
        vec3(0.05, 0.057, 0.055),
        flat,
        GREEN,
    );
    oval(
        &mut b,
        vec3(0., 0.008, -0.221),
        vec3(0.092, 0.063, 0.087),
        flat,
        INK,
    );
    for side in [-1., 1.] {
        for j in 0..4 {
            let yaw = side * 0.103 * j as f32;
            let q = Quat::from_rotation_y(yaw);
            oval(
                &mut b,
                q * vec3(0., 0.036, -0.278),
                vec3(0.023, 0.011, 0.094),
                q,
                if j < 2 { INK } else { 0xe5e2cf },
            );
        }
        oval(
            &mut b,
            vec3(0.053 * side, -0.045, -0.254),
            vec3(0.019, 0.012, 0.055),
            flat,
            0xe68117,
        );
    }
    b
}

fn head() -> Batch {
    let mut b = Batch::default();
    let q = Quat::IDENTITY;
    oval(
        &mut b,
        vec3(0., 0.026, 0.045),
        vec3(0.076, 0.074, 0.093),
        q,
        GREEN,
    );
    oval(
        &mut b,
        vec3(0., 0.056, 0.053),
        vec3(0.069, 0.049, 0.08),
        q,
        0x133d38,
    );
    for s in [-1., 1.] {
        let p = vec3(s * 0.069, 0.049, 0.081);
        oval(&mut b, p, Vec3::splat(0.014), q, 0x804522);
        oval(
            &mut b,
            p + vec3(s * 0.003, 0., 0.002),
            Vec3::splat(0.012),
            q,
            0x0b1016,
        );
        oval(
            &mut b,
            p + vec3(s * 0.011, 0.006, 0.008),
            Vec3::splat(0.0035),
            q,
            0xffffff,
        );
    }
    for (y, h, c) in [
        (-0.012, 0.011, 0xe78117),
        (-0.004, 0.006, 0x5c3218),
        (0.003, 0.016, BILL),
    ] {
        oval(
            &mut b,
            vec3(0., y, 0.151),
            vec3(0.048, h, 0.086),
            Quat::from_rotation_x(0.058),
            c,
        );
    }
    for s in [-1., 1.] {
        oval(
            &mut b,
            vec3(0.021 * s, 0.016, 0.168),
            vec3(0.005, 0.003, 0.008),
            q,
            0x753c09,
        );
    }
    b
}

fn wing(side: f32, tip: bool) -> Batch {
    let mut b = Batch::default();
    if tip {
        for i in 0..10 {
            let t = i as f32 / 9.;
            let len = 0.104 + 0.069 * (1. - t).sqrt();
            let q = Quat::from_rotation_y(side * (0.12 + 0.93 * t));
            let start = vec3(0.003 * side, 0., 0.068 - t * 0.102);
            oval(
                &mut b,
                start + q * Vec3::X * side * len * 0.74,
                vec3(len, 0.009, 0.021),
                q,
                if i % 2 == 0 { 0x3d4557 } else { 0x313947 },
            );
        }
        oval(
            &mut b,
            vec3(0.093 * side, 0., 0.014),
            vec3(0.139, 0.023, 0.074),
            Quat::from_rotation_y(side * 0.337),
            0x615849,
        );
    } else {
        oval(
            &mut b,
            vec3(side * 0.13, 0., 0.),
            vec3(0.198, 0.036, 0.107),
            Quat::IDENTITY,
            0x766d62,
        );
        for i in 0..12 {
            let p = vec3((0.01 + i as f32 * 0.022) * side, 0., -0.085);
            for (z, width, c) in [
                (-0.024, 0.077, INK),
                (-0.017, 0.068, 0xfcfff9),
                (-0.004, 0.056, 0x244ca8),
            ] {
                oval(
                    &mut b,
                    p + Vec3::Z * z,
                    vec3(0.016, 0.013 + width * -0.06, width),
                    Quat::from_rotation_y(-side * 0.27),
                    c,
                );
            }
        }
    }
    b
}

pub(super) fn build(
    root: &mut ChildSpawnerCommands,
    meshes: &mut Assets<Mesh>,
    mats: &mut Assets<StandardMaterial>,
) {
    let mat = mats.add(StandardMaterial {
        perceptual_roughness: 0.69,
        ..default()
    });
    let body = meshes.add(duck().0.unwrap());
    let head = meshes.add(head().0.unwrap());
    let wings = [-1., 1.].map(|s| {
        (
            s,
            meshes.add(wing(s, false).0.unwrap()),
            meshes.add(wing(s, true).0.unwrap()),
        )
    });
    for i in 0..7 {
        root.spawn((
            Part::Bird(i),
            Mesh3d(body.clone()),
            MeshMaterial3d(mat.clone()),
        ))
        .with_children(|p| {
            p.spawn((
                Part::Head(i),
                Mesh3d(head.clone()),
                MeshMaterial3d(mat.clone()),
            ));
            for (s, a, z) in &wings {
                p.spawn((
                    Part::Wing(i, *s),
                    Mesh3d(a.clone()),
                    MeshMaterial3d(mat.clone()),
                ))
                .with_children(|wing| {
                    wing.spawn((
                        Part::Tips(i, *s),
                        Mesh3d(z.clone()),
                        MeshMaterial3d(mat.clone()),
                    ));
                });
            }
        });
    }
}

fn formation(i: usize, t: f32) -> Vec3 {
    let row = i.div_ceil(2) as f32;
    let side = if i.is_multiple_of(2) { -1. } else { 1. };
    let base = if t < CUT {
        vec3(-8. + (t - 19.) * 5.9, 19.62, -32. + (t - 19.) * 2.)
    } else {
        vec3(-6.21 + (t - CUT) * 7.6, 4.38, -36.9 + (t - CUT) * 1.02)
    };
    // Tighten the V as the birds descend. Keep the last duck clear of
    // the closing title and the first duck above the trail sign.
    let spacing = if t < CUT { 1.531 } else { 1.021 };
    let wave = if i == FRIEND {
        ramp(t, 20.74, 21.49) - ramp(t, 22.68, 23.75)
    } else {
        0.
    };
    base + vec3(
        -row * 1.284 - 0.46 * wave,
        0.093 * (t * 4.27 + i as f32).sin() - 0.26 * wave,
        row * side * spacing + wave * 0.675,
    )
}

pub(super) fn animate(take: Res<Take>, mut birds: Query<(&Part, &mut Transform)>) {
    let t = take.time;
    // Leave the sky clear on the crane shot.
    let offstage = t < START;
    for (&part, mut pose) in &mut birds {
        let i = match part {
            Part::Bird(i) | Part::Head(i) | Part::Wing(i, _) | Part::Tips(i, _) => i,
        };
        let wave = if i == FRIEND {
            ramp(t, 21., 21.404) - ramp(t, 22.58, 22.979)
        } else {
            0.
        };
        let beat = (t * (4.09 + i as f32 * 0.052) + 0.377 * i as f32) * TAU;
        let lift = 0.07 + 0.842 * beat.sin();
        match part {
            Part::Bird(_) => {
                *pose = Transform::from_translation(if offstage {
                    Vec3::Y * -100.
                } else {
                    formation(i, t)
                })
                .with_rotation(Quat::from_euler(
                    EulerRot::YXZ,
                    1.241 - 0.294 * wave,
                    -0.058 + 0.048 * beat.cos(),
                    0.129 * wave,
                ))
            }
            Part::Head(_) => {
                *pose = Transform::from_xyz(0., 0.022, 0.275).with_rotation(Quat::from_euler(
                    EulerRot::YXZ,
                    -0.652 * wave,
                    0.287 * wave,
                    -0.189 * wave,
                ))
            }
            Part::Wing(_, s) => {
                let angle = lift.lerp(if s < 0. { 1.186 } else { -0.247 }, wave);
                *pose = Transform::from_xyz(0.058 * s, 0.034, 0.037)
                    .with_rotation(Quat::from_rotation_z(angle * s));
            }
            Part::Tips(_, s) => {
                let tip = (-0.214 - 0.363 * beat.cos()).lerp(
                    if s < 0. {
                        0.373 + 0.591 * ((t - 21.34) * 10.21).sin()
                    } else {
                        0.023
                    },
                    wave,
                );
                *pose = Transform::from_xyz(0.245 * s, 0., 0.016)
                    .with_rotation(Quat::from_rotation_z(s * tip));
            }
        }
    }
}

pub(super) fn lens(t: f32) -> (Vec3, Vec3, f32) {
    let close = ramp(t, 19.62, 21.35);
    let at = formation(0, t) + vec3(-1.963, 0., 0.);
    let aim = at.lerp(formation(FRIEND, t) + vec3(0.073, 0.104, 0.), close);
    let eye = aim + vec3(2.66, -5.15, 13.3).lerp(vec3(0.95, -0.48, 2.48), close);
    (eye, aim, 0.56 - 0.133 * close)
}
