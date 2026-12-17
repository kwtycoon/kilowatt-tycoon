//! Twin cantilever rails, independent counterweight reels and the feeder
//! yard. Everything structural stays when the operator sells a dispenser.
use super::*;
use crate::live::{
    bay::DECK,
    equipment::lead::{Leads, Suspension},
};

#[derive(Component)]
struct Drum {
    base: Vec3,
    side: f32,
}

pub(super) fn install(app: &mut App) {
    app.add_systems(Update, wind);
}

const RADIUS: f32 = 0.239;

fn wind(lead: Res<Leads>, mut drums: Query<(&Drum, &mut Transform)>) {
    for (drum, mut t) in &mut drums {
        let angle = lead.payout(drum.base, drum.side) / RADIUS;
        let rotation = Quat::from_rotation_z(angle);
        if rotation != t.rotation {
            t.rotation = rotation;
        }
    }
}

pub(super) fn gantry(
    yard: &mut Yard,
    b: &mut Block,
    lane: Lane,
    i: usize,
    lamps: &mut Vec<Vec3>,
    lenses: &dispatch::Lenses,
) {
    let p = lane.base;
    let x = p.x;
    // The stepped cap meets the pad on the downstream edge. Keep the
    // approach to the connector flat and clear for the driver's feet.
    b.stone
        .block([x - 1.476, 0.062, 0.], [1.198, 0.144, 3.56], 0x96928c);
    b.stone
        .block([x - 1.49, 0.141, 0.], [1.09, 0.104, 3.45], 0xc9bfb0);
    for s in SIDES {
        let z = 1.45 * s;
        b.stone.post(x - 1.49, z, 0.115, 0.294, 0.276, STONE);
        b.fixtures.post(x - 1.49, z, 0.292, 0.356, 0.217, INK);
        b.fixtures.post(x - 1.49, z, 0.348, 1.579, 0.156, YELLOW);
        for y in [0.86, 1.27] {
            b.fixtures.post(x - 1.49, z, y, y + 0.188, 0.158, INK);
        }
        b.fixtures.post(x - 1.49, z, 1.578, 1.613, 0.146, 0xffcf5d);
        for j in 0..4 {
            let t = j as f32 * FRAC_PI_2;
            b.fixtures.post(
                x - 1.49 + t.cos() * 0.191,
                z + t.sin() * 0.191,
                0.354,
                0.38,
                0.022,
                TIN,
            );
        }
    }
    duct(b, x);
    let mut upright = Block::default();
    let f = &mut upright.fixtures;
    for s in SIDES {
        let z = 0.827 * s;
        f.block([x - 1.489, 0.241, z], [0.655, 0.1, 0.661], INK);
        f.block([x - 1.489, 3.314, z], [0.267, 6.11, 0.315], IRON);
        for k in SIDES {
            f.block(
                [x - 1.489 + k * 0.151, 3.307, z],
                [0.046, 6.088, 0.397],
                0x657077,
            );
            for m in SIDES {
                f.post(
                    x - 1.489 + 0.248 * k,
                    z + m * 0.252,
                    0.286,
                    0.337,
                    0.038,
                    TIN,
                );
            }
        }
        f.block([x - 1.49, 4.232, z], [0.39, 0.446, 0.389], INK);
        beam(
            f,
            vec3(x - 1.449, 4.171, z),
            vec3(x + 0.343, 6.261, z),
            0.153,
            0.153,
            IRON,
        );
        beam(
            f,
            vec3(x - 1.449, 4.287, z + s * 0.091),
            vec3(x + 0.344, 6.347, z + s * 0.091),
            0.041,
            0.054,
            TIN,
        );
        f.block([x - 1.49, 1.421, z], [0.39, 0.167, 0.428], YELLOW);
        f.block([x - 1.49, 1.207, z], [0.39, 0.094, 0.428], INK);
        f.post(x - 1.694, z, 0.203, 6.421, 0.037, INK);
        f.post(x - 1.69, z - 0.106, 0.214, 6.396, 0.03, TIN);
    }
    for j in 0..=3 {
        let y = 0.82 + 1.524 * j as f32;
        f.block([x - 1.499, y, 0.], [0.162, 0.13, 1.634], IRON);
        beam(
            f,
            vec3(x - 1.504, y, -0.733),
            vec3(x - 1.504, y + 1.485, 0.733),
            0.099,
            0.115,
            0x728087,
        );
    }
    f.block([x - 1.755, 2.427, 0.], [0.381, 1.604, 1.08], 0x657077);
    f.block([x - 1.958, 2.441, 0.], [0.054, 1.547, 1.04], TIN);
    for j in 0..8 {
        f.block(
            [x - 1.991, 1.784 + j as f32 * 0.055, 0.],
            [0.032, 0.032, 0.754],
            IRON,
        );
    }
    let sign = format!("DC {i:02}");
    decal(
        &mut upright,
        &sign,
        vec3(x - 1.995, 2.826, 0.),
        vec2(0.929, 0.252),
        Quat::from_rotation_y(-FRAC_PI_2),
        INK,
    );
    let mast = Obstacle::new(vec3(x - 1.458, 3.15, 0.), 1.03, 6.33, 2.);
    yard.parent
        .spawn((Transform::IDENTITY, Visibility::Inherited, mast))
        .with_children(|root| {
            bake(upright, root, yard.meshes, yard.materials, yard.server);
        });

    let mut crown = Block::default();
    for side in SIDES {
        let z = side * 0.827;
        let f = &mut crown.fixtures;
        for y in [6.241, 6.79] {
            f.block([x + 0.266, y, z], [4.29, 0.078, 0.433], 0xdc8113);
            f.block([x + 0.255, y + 0.026, z], [4.28, 0.046, 0.444], 0xffc448);
        }
        f.block([x + 0.259, 6.51, z], [4.263, 0.546, 0.111], YELLOW);
        for j in 0..6 {
            let dx = -1.803 + 0.801 * j as f32;
            f.block([x + dx, 6.52, z], [0.052, 0.482, 0.362], 0xe88d1a);
        }
        f.block([x + 2.31, 6.509, z], [0.192, 0.675, 0.45], INK);
        for y in [6.374, 6.637] {
            f.block([x + 2.417, y, z], [0.023, 0.132, 0.45], YELLOW);
        }
        f.rod(
            vec3(x - 1.736, 6.948, z),
            vec3(x + 1.832, 6.948, z),
            0.04,
            INK,
        );
        for j in [-1.68, -0.77, 0.19, 1.17, 1.837] {
            f.block([x + j, 6.889, z], [0.086, 0.153, 0.163], IRON);
        }
        f.block(
            [x - 0.53, 6.514, z + side * 0.185],
            [2.059, 0.525, 0.101],
            INK,
        );
        decal(
            &mut crown,
            &sign,
            vec3(x - 0.53, 6.514, z + side * 0.243),
            vec2(1.721, 0.336),
            Quat::from_rotation_y(if side > 0. { 0. } else { PI }),
            IVORY,
        );
        crown
            .lights
            .block([x + 1.997, 6.18, z], [0.341, 0.057, 0.277], IVORY);
        crown
            .fixtures
            .block([x + 1.995, 6.224, z], [0.437, 0.083, 0.352], INK);
    }
    for x in [x - 1.487, x + 2.248] {
        crown
            .fixtures
            .block([x, 6.51, 0.], [0.262, 0.356, 1.633], IRON);
    }
    let base = p + Vec3::Y * DECK;
    let obstruction = Obstacle::new(vec3(x + 0.248, 6.347, 0.), 4.301, 1.476, 2.182);
    yard.parent
        .spawn((Transform::IDENTITY, Visibility::Inherited, obstruction))
        .with_children(|root| {
            for side in SIDES {
                let pin = base + Quat::from_rotation_y(FRAC_PI_2) * Suspension::overhead(side);
                let axis = pin + vec3(-RADIUS, 0.316, 0.);
                let z = axis.z;
                let f = &mut crown.fixtures;
                f.block([axis.x, 6.164, z], [0.966, 0.191, 0.54], IRON);
                f.block([axis.x, 5.991, z], [0.758, 0.204, 0.428], INK);
                f.rod(pin, pin + Vec3::Y * 0.121, 0.051, TIN);
                for sign in SIDES {
                    f.block(
                        [axis.x, axis.y + 0.161, z + 0.194 * sign],
                        [0.167, 0.584, 0.05],
                        IRON,
                    );
                    f.rod(
                        axis + Vec3::Z * (0.154 * sign),
                        axis + Vec3::Z * (0.248 * sign),
                        0.062,
                        INK,
                    );
                }
                root.spawn((
                    Drum { base, side },
                    Transform::from_translation(axis),
                    Visibility::Inherited,
                ))
                .with_children(|drum| {
                    let mut model = Block::default();
                    let hub = &mut model.fixtures;
                    hub.rod(-Vec3::Z * 0.142, Vec3::Z * 0.142, RADIUS, 0x242629);
                    for s in SIDES {
                        hub.rod(Vec3::Z * 0.114 * s, Vec3::Z * 0.157 * s, 0.292, YELLOW);
                        hub.rod(Vec3::Z * 0.157 * s, Vec3::Z * 0.171 * s, 0.112, INK);
                        for j in 0..5 {
                            let a = j as f32 * TAU / 5.;
                            let pt = vec3(0.199 * a.sin(), 0.199 * a.cos(), 0.157 * s);
                            hub.rod(
                                pt,
                                pt + Vec3::Z * 0.007 * s,
                                0.041,
                                if j == 0 { IVORY } else { RUST },
                            );
                        }
                    }
                    bake(model, drum, yard.meshes, yard.materials, yard.server);
                });
            }
            lenses.over_lane(root, &mut crown, lane);
            bake(crown, root, yard.meshes, yard.materials, yard.server);
        });
    lamps.push(p + vec3(1.83, 5.98, 0.));
}

fn duct(b: &mut Block, x: f32) {
    // The feeder is below grade. Only the jointing boxes and inspection
    // covers should be visible from the playing surface.
    let x = x - 1.47;
    let z = -2.976;
    b.fixtures.block([x, 0.004, z], [1.425, 0.018, 0.63], INK);
    b.fixtures
        .block([x, 0.017, z], [1.36, 0.019, 0.581], 0x7b7772);
    for s in SIDES {
        for j in 0..7 {
            b.fixtures.block(
                [x + s * (0.294 + 0.048 * j as f32), 0.029, z],
                [0.026, 0.009, 0.465],
                IRON,
            );
        }
    }
    decal(
        b,
        "HV",
        vec3(x, 0.027, z),
        vec2(0.384, 0.203),
        Quat::from_rotation_x(-FRAC_PI_2),
        YELLOW,
    );
    for j in 0..3 {
        let x = x + 0.342 * (j as f32 - 1.);
        b.fixtures.post(x, -1.662, 0.13, 0.426, 0.066, INK);
        b.fixtures.post(x, -1.662, 0.33, 0.39, 0.071, 0xd55514);
        b.fixtures
            .rod(vec3(x, 0.429, -1.662), vec3(x, 0.532, -1.321), 0.065, IRON);
        b.fixtures
            .rod(vec3(x, 0.532, -1.321), vec3(x, 0.532, -0.688), 0.065, IRON);
    }
    for i in 0..4 {
        let at = vec3(x - 2. - i as f32 * 3.99, 0.005, z);
        stripe(b, at, vec2(0.61, 0.044), 0., YELLOW);
        stripe(b, at, vec2(0.043, 0.167), 0., YELLOW);
    }
}
