//! Film effects are evaluated from the timeline. Jumping directly to the
//! final frame yields the same flattened office as running the whole shot.
use super::*;
use crate::live::{response::Dust, terrain::windrow};

pub(super) fn build(
    root: &mut ChildSpawnerCommands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    server: &AssetServer,
) {
    root.spawn(Dust::default());
    let load = windrow(meshes, materials, server);
    let chips: [Mesh3d; 6] =
        std::array::from_fn(|i| Mesh3d(meshes.add(crate::live::terrain::aggregate::spray(i))));
    let count = if cfg!(target_arch = "wasm32") { 24 } else { 71 };
    for i in 0..count {
        root.spawn((
            Piece::Scree(i),
            chips[i % chips.len()].clone(),
            load.1.clone(),
            Visibility::Hidden,
        ));
    }
    for piece in [
        Piece::Blade,
        Piece::Grade,
        Piece::Spill(-1.),
        Piece::Spill(1.),
    ] {
        root.spawn((piece, load.clone(), Visibility::Hidden));
    }
    let mut batch = Batch::default();
    // Uneven curl along both long edges. The sheet sits on the shoulder
    // seam for eleven frames before the gauntlet brushes it away.
    let at = |i: f32| vec3(i * 0.038, -0.091 * i * i * 0.058, 0.);
    for i in -3..3 {
        let p = at(i as f32);
        let q = at((i + 1) as f32);
        batch.add(
            Cuboid::default().into(),
            p.midpoint(q),
            vec3(p.distance(q) + 0.001, 0.003, 0.305),
            Quat::from_rotation_z((q.y - p.y).atan2(q.x - p.x)),
            WHITE,
        );
    }
    for i in 0..7 {
        let p = at(0.);
        batch.block(
            (p + vec3(0., 0.002, -0.081 + 0.018 * i as f32)).to_array(),
            [0.069, 0.002, 0.006],
            if i == 0 { TEAL } else { TIN },
        );
    }
    let page = Mesh3d(meshes.add(batch.0.unwrap()));
    let paper = MeshMaterial3d(materials.add(StandardMaterial {
        perceptual_roughness: 0.89,
        ..default()
    }));
    for i in 0..51 {
        root.spawn((
            Piece::Page(i),
            page.clone(),
            paper.clone(),
            Visibility::Hidden,
        ));
    }
    root.spawn((
        Piece::OfficeLight,
        PointLight {
            intensity: 144_000.,
            color: Color::srgb_u8(255, 221, 172),
            radius: 0.46,
            range: 4.17,
            ..default()
        },
        Visibility::Hidden,
    ));
}

fn shoulder(t: f32) -> Transform {
    let at = host(25.).0.transform_point(vec3(0.233, 1.386, 0.047));
    let u = ramp(t, HIT + 0.508, 25.106);
    let kick = ramp(t, 25.589, 25.881);
    let fall = (t - 25.726).max(0.);
    let lift = 3.23 * (PI * u).sin();
    let start = vec3(20.43, 1.93, -6.997);
    let p = start.lerp(at, u)
        + vec3(0.594 * lift, lift, 0.129 * lift)
        + vec3(0.266, 0.201, 0.021) * kick
        + vec3(0.876 * fall, -2.413 * fall * fall, 0.46 * fall);
    let rot = Quat::from_euler(
        EulerRot::YXZ,
        4. * PI * u + 0.219 - 2.3 * fall,
        0.99 * (u * 20.).sin() * (1. - u) + 0.137 + fall * 7.12,
        -0.148 - (1. - u) * (8. * PI * u).cos() + kick * 1.82 + fall * 7.18,
    );
    Transform::from_translation(p.with_y(p.y.max(0.026))).with_rotation(rot)
}

pub(super) fn page(i: usize, t: f32) -> Option<Transform> {
    if !(HIT + 0.108..CHARGE).contains(&t) {
        return None;
    }
    if i == 0 {
        return (t > HIT + 0.508).then(|| shoulder(t));
    }
    let unit = |s: usize| ((i * 317 + s * 709 + i * s * 91) % 271) as f32 / 271.;
    let age = t - HIT - 0.133 - unit(5) * 0.497;
    if age < 0. {
        return None;
    }
    let u = (age / (1.921 + unit(0) * 1.721)).min(1.);
    let drift = 1. - (1. - u).powi(3);
    let x = 20.881 + 1.389 * unit(4) + (unit(1) * 10.21 - 7.277) * drift;
    let z = -7.743 + 1.464 * unit(2) + drift * (1.75 + unit(4) * 4.292);
    let y = 0.036 + 1.891 * (1. - u) + (1.604 + unit(7) * 2.976) * (PI * u.powf(0.756)).sin();
    let flap = ramp(u, 0.03, 0.29) - ramp(u, 0.764, 1.);
    let pos = vec3(
        x + 0.568 * (u * 16. + unit(4) * TAU).cos() * flap,
        y,
        z + 0.424 * (u * 13. + i as f32).sin() * flap,
    );
    let q = Quat::from_euler(
        EulerRot::YXZ,
        TAU * unit(2) + u * 6.94,
        1.308 * (18. * u + i as f32).sin() * flap,
        flap * 0.83 * (12. * u + unit(9) * 8.3).cos(),
    );
    Some(Transform::from_translation(pos).with_rotation(q))
}

pub(super) fn earth(t: f32, fallout: bool) -> Option<Transform> {
    if t < 18.436 {
        return None;
    }
    let crush = fold(t);
    if fallout {
        if crush < 0.002 {
            return None;
        }
        let scale = vec3(3.352 * crush, 0.638 * crush, 1.641);
        return Some(Transform::from_xyz(23.763, 0.134 * crush, -9.081).with_scale(scale));
    }
    let settle = ramp(t, HIT + 1.591, 27.224);
    let p = Rig::Push.tip(t.min(STOP)).with_y(-0.021);
    let k = ramp(t, 18.4, 21.938);
    // The advancing toe of the pile cannot keep travelling through the
    // walls. Spread the material sideways and under the floor as the
    // available gap closes, then flatten the rest on the apron.
    let clearance = gap(t);
    let spread = ramp(-clearance, -2.082, -0.018);
    let length = (0.419 + 0.413 * k).min((clearance / 2.62).max(0.221));
    let squeeze = ramp(-clearance, -0.967, 0.069);
    let crest = (0.737 + 0.837 * k) * (1. - 0.752 * squeeze);
    let load = vec3(
        length + 0.891 * settle + 0.41 * crush,
        crest.lerp(0.241, settle),
        1. + spread * 0.245,
    );
    Some(Transform::from_translation(p).with_scale(load))
}

// Two windrows curl off the shoulders of the blade. Their toes stay on
// the ground after the dozer reverses. Each transform is seekable.
pub(super) fn shoulder_pile(t: f32, side: f32) -> Option<Transform> {
    if t < BANK - 0.16 {
        return None;
    }
    let spread = ramp(-gap(t), -1.961, 0.172);
    if spread < 0.003 {
        return None;
    }
    let settle = ramp(t, HIT + 0.258, HIT + 1.833);
    let tip = Rig::Push.tip(HIT);
    let toe = tip + vec3(0.859 - 1.337 * fold(t), 0., side * (1.383 + 0.157 * spread));
    let press = vec3(
        0.699 * spread,
        spread * (0.864 - 0.53 * settle),
        0.379 + 0.348 * fold(t),
    );
    let axis = Quat::from_rotation_y(side * 1.072);
    Some(
        Transform::from_translation(toe.with_y(-0.017))
            .with_rotation(axis)
            .with_scale(press),
    )
}

// Gravel rolls down the face in front of the blade. Speed follows the
// actual displacement and each batch decelerates into the foot of the pile.
pub(super) fn rolling(i: usize, t: f32) -> Option<Transform> {
    if !(18.519..24.791).contains(&t) {
        return None;
    }
    let pile = earth(t, false)?;
    let unit = |n: usize| ((i * 73 + n * 31 + i * n * 27) % 251) as f32 / 251.;
    let travel = 38.94 - pile.translation.x;
    let phase = (unit(1) + travel * (0.234 + unit(7) * 0.141)).fract();
    let u = 0.153 + phase * phase * 0.943;
    let v = (unit(11) - 0.5) * (1.736 + phase * 0.38);
    let at = crate::live::terrain::aggregate::crest(u, v);
    let bounce = (at.y + 0.019 + 0.053 * (phase * 21. + i as f32).sin().abs()).max(0.031);
    let p = pile.transform_point(at.with_y(bounce));
    let q = Quat::from_euler(
        EulerRot::XYZ,
        unit(14) * 12. + phase * 7.,
        v * 4.,
        8.22 * phase,
    );
    let k = (0.52 + 0.744 * unit(19))
        * ramp(phase, 0., 0.146)
        * (1. - ramp(phase, 0.879, 1.))
        * (1. - ramp(t, HIT + 0.702, HIT + 1.665));
    if k < 0.007 {
        return None;
    }
    Some(
        Transform::from_translation(p)
            .with_rotation(q)
            .with_scale(Vec3::splat(k)),
    )
}

pub(super) fn dust(t: f32, d: &mut Dust) {
    d.clear();
    if t < WALK {
        for i in 0..8 {
            let age = (t + 0.313 * i as f32).rem_euclid(2.501);
            let past = t - age;
            let p = Rig::Pass.pose(past).0.transform_point(vec3(
                -1.392,
                0.076,
                if i % 2 == 0 { 5.66 } else { 0.12 },
            ));
            let speed = (Rig::Pass.pose(past + 0.084).0.translation.x
                - Rig::Pass.pose(past).0.translation.x)
                .abs();
            if past > 0. {
                d.burst(p, age, 0.996, 0.519 * speed, i + 35);
            }
        }
        d.burst(WC, t - CONTACT - 0.095, 1.081, 0.566, 23);
        d.burst(
            WC + vec3(1.329, 0., 1.106),
            t - CONTACT - 0.542,
            0.818,
            0.396,
            1,
        );
    } else {
        for i in 0..7 {
            let start = 14.116 + i as f32 * 0.432;
            let point = TRAILER + drag(start) + vec3(-3. + (i % 3) as f32 * 1.946, 0., 1.602);
            d.burst(point, t - start, 0.876, 0.385, i + 58);
        }
        d.burst(vec3(15.764, 0., -10.029), t - 15.66, 0.992, 0.483, 27);
        for i in 0..15 {
            let start = 20.261 + i as f32 * 0.259;
            let lip = Rig::Push.tip(start).with_y(0.09);
            d.burst(
                lip + vec3(-0.693, 0., 1.611),
                t - start,
                1.125,
                0.267,
                92 + i,
            );
        }
        for i in 0..13 {
            let start = BANK + 0.144 * i as f32;
            let p = vec3(
                22.914 - i as f32 * 0.572,
                0.536 + 0.34 * (i % 3) as f32,
                -6.738 + 0.293 * (i as f32).sin(),
            );
            d.burst(
                p,
                t - start,
                2.016,
                if i < 4 { 0.149 } else { 0.383 },
                i + 132,
            );
        }
        d.burst(vec3(21.971, 0., -7.156), t - 29.396, 0.667, 0.585, 189);
    }
}
