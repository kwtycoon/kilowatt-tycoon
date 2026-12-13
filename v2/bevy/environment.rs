use super::scenery::*;
use bevy::prelude::*;
use rand::{Rng, SeedableRng, rngs::StdRng};
pub(super) fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    server: Res<AssetServer>,
) {
    let mut city = Block::default();
    let mut rng = StdRng::seed_from_u64(15208);
    streets(&mut city);
    shop(&mut city, &mut rng);
    street_furniture(&mut city);
    buildings(&mut city, &mut rng);
    landscape(&mut city, &mut rng);

    for (x, y, z) in [
        (12.38, 2.14, -8.8),
        (12.38, 2.14, -5.),
        (14., 2.2, -3.48),
        (18., 2.2, -3.48),
        (12.03, 2.05, -2.42),
        (19.92, 2.05, -2.42),
        (-11.4, 3.96, -7.),
        (8.6, 3.96, -11.6),
        (15., 3.96, 5.4),
    ] {
        commands.spawn((
            PointLight {
                color: Color::srgb_u8(255, 175, 95),
                intensity: if y < 3. { 35000. } else { 75000. },
                range: 6.5,
                radius: 0.42,
                ..default()
            },
            Transform::from_xyz(x, y, z),
        ));
    }
    commands
        .spawn((Transform::default(), Visibility::default()))
        .with_children(|root| bake(city, root, &mut meshes, &mut materials, &server));
}

fn streets(city: &mut Block) {
    let road = &mut city.paving;
    road.block([-15., -0.045, 0.], [8., 0.06, 105.], 0xf1f0ed);
    road.block([15.5, -0.044, 1.], [9., 0.06, 7.65], 0xffffff);
    road.block([22.55, -0.045, 0.], [5.45, 0.06, 105.], 0xe2dedd);
    road.block([0., -0.025, -16.], [105., 0.04, 7.6], 0xe9e8e7);
    let road = &mut city.paint;
    for x in [-15.12, -14.88, 22.55] {
        for (z, len) in [(-29., 18.), (13., 50.)] {
            road.block([x, -0.011, z], [0.091, 0.006, len], 0xf1c456);
        }
    }
    for x in [-13.6, 2.6, 18.5] {
        for j in 0..9 {
            road.block([x, 0., -19. + j as f32 * 0.76], [2., 0.01, 0.36], 0xd3cbb7);
        }
    }
    for i in 0..9 {
        road.block(
            [-18. + i as f32 * 0.77, 0., -11.],
            [0.34, 0.018, 1.95],
            0xe3dac5,
        );
    }
    // Jointed sidewalks with a break at each entrance.
    for i in -23..23 {
        let v = i as f32 * 2. + 1.;
        for x in [-20.1, 26.4] {
            if !(-20.0..-12.0).contains(&v) {
                city.stone.block([x, 0.048, v], [2.26, 0.18, 1.98], STONE);
            }
        }
        for z in [-11.58, 11.72] {
            if (-10.0..16.0).contains(&v) {
                city.stone.block([v, 0.035, z], [1.98, 0.13, 1.15], STONE);
                city.stone
                    .block([v, 0.046, z.signum() * 11.05], [1.98, 0.15, 0.23], 0xafa593);
            }
        }
        if (4.0..12.0).contains(&v.abs()) {
            city.stone
                .block([-11.62, 0.046, v], [1.24, 0.14, 1.98], 0xaa9e8c);
            for x in [-12.22, -11.03] {
                city.stone
                    .block([x, 0.068, v], [0.145, 0.155, 1.981], STONE);
            }
            road.block([-12.43, -0.006, v], [0.098, 0.007, 1.94], 0xd1cbb7);
        }
        // Planting strip along the exit. End before the turning arc.
        if (12.0..18.0).contains(&v) {
            city.stone
                .block([v, 0.046, 4.67], [1.98, 0.14, 1.45], 0xb3a595);
            city.stone
                .block([v, 0.079, 3.997], [1.98, 0.155, 0.164], STONE);
        }
    }
    for z in [-4.51, 4.51] {
        road.block([-10.68, 0.007, z], [0.45, 0.014, 0.8], 0x2b2927);
        for i in -5..=5 {
            road.block(
                [-10.68, 0.018, z + 0.066 * i as f32],
                [0.425, 0.009, 0.031],
                0x676666,
            );
        }
    }
    for i in 0..7 {
        road.block(
            [12.75, 0.003, -1.42 + i as f32 * 0.77],
            [1.66, 0.012, 0.32],
            0xccc6bc,
        );
    }
    for (x, z) in [
        (-11.4, -7.),
        (-19.2, 6.),
        (-19.3, -9.),
        (8.6, -11.6),
        (15., 5.4),
        (25.5, -8.),
    ] {
        let f = &mut city.fixtures;
        f.post(x, z, 0., 0.55, 0.155, STEEL);
        f.post(x, z, 0.54, 3.84, 0.056, STEEL);
        f.post(x, z, 3.76, 3.9, 0.17, STEEL);
        city.lights.post(x, z, 3.9, 4.38, 0.145, IVORY);
        f.post(x, z, 4.38, 4.47, 0.24, STEEL);
        f.post(x, z, 4.47, 4.56, 0.15, STEEL);
        f.post(x, z, 4.56, 4.7, 0.046, STEEL);
        for dx in [-0.115, 0.115] {
            for dz in [-0.115, 0.115] {
                f.post(x + dx, z + dz, 3.88, 4.42, 0.018, STEEL);
            }
        }
    }
    // Overhead distribution lines sag between the wooden poles behind the station.
    for x in [-11., 4., 19.] {
        city.walls.post(x, -20.6, 0., 7.4, 0.12, 0x755035);
        city.walls.block([x, 7., -20.6], [0.17, 0.15, 2.1], WOOD);
        for z in [-21.42, -20.6, -19.78] {
            city.fixtures.post(x, z, 7., 7.26, 0.085, 0x37463f);
            if x < 19. {
                let p = |i: f32| vec3(x + i, 7.23 - 0.012 * i * (15. - i), z);
                for i in 0..8 {
                    city.fixtures.rod(
                        p(i as f32 * 1.875),
                        p((i + 1) as f32 * 1.875),
                        0.017,
                        0x302b27,
                    );
                }
            }
        }
    }
}

// Both window bays look into the same room. Keep the shelving recessed from
// the glazing so the mullions, hanging lights and goods have genuine parallax.
fn buildings(city: &mut Block, rng: &mut StdRng) {
    let w = &mut city.walls;
    for (x, z, stories) in [
        (-25., -26., 4),
        (-14., -26., 3),
        (-3., -26., 4),
        (8., -26., 3),
        (19., -26., 5),
        (30., -26., 3),
        (33., -12., 4),
        (33., 0., 3),
        (33., 12., 3),
        (-26., -12., 3),
        (-26., 0., 4),
        (-26., 12., 3),
        (16., 20., 2),
        (4., 27., 2),
    ] {
        let h = stories as f32 * 3.28;
        let color = [0xfff1eb, 0xffe7bf, 0xc5c7d8, 0xe1b8aa, 0xdfe1b8][rng.random_range(0..5)];
        city.brick.block([x, h / 2., z], [10.8, h, 9.7], color);
        for (offset, thickness, extra, c) in [
            (0.43, 0.86, 0.09, STONE),
            (h - 0.38, 0.19, 0.26, 0x714739),
            (h, 0.28, 0.48, 0x544741),
            (h + 0.16, 0.09, 0.24, 0x948478),
        ] {
            city.stone
                .block([x, offset, z], [10.8 + extra, thickness, 9.7 + extra], c);
        }
        city.brick
            .block([x - 2., h + 0.92, z + 2.8], [0.96, 1.62, 0.96], color);
        w.block([x - 2., h + 1.76, z + 2.8], [1.1, 0.19, 1.1], STONE);
        for side in [false, true] {
            let front = if x > 0. { -1. } else { 1. };
            let window = |w: &mut Batch, u: f32, y: f32, depth: f32, width: f32, height: f32, c| {
                if side {
                    w.block(
                        [x + front * (5.4 + depth), y, z + u],
                        [0.08, height, width],
                        c,
                    );
                } else {
                    w.block([x + u, y, z + 4.85 + depth], [width, height, 0.08], c);
                }
            };
            for floor in 0..stories {
                let y = 2. + floor as f32 * 3.28;
                let span = if side { 9.6 } else { 10.72 };
                window(w, 0., y - 1.37, 0.05, span, 0.081, 0x6e4437);
                window(w, 0., y - 1.28, 0.075, span, 0.09, 0xa27760);
                for pier in -2..=2 {
                    let u = pier as f32 * 2.32;
                    window(&mut city.brick, u, y - 0.07, 0.036, 0.29, 3.24, color);
                    window(w, u, y + 1.40, 0.085, 0.45, 0.148, 0xba856a);
                }
                for n in 0..4 {
                    let u = n as f32 * 2.42 - 3.63;
                    window(w, u, y, 0.02, 1.41, 2.16, 0x583932);
                    if rng.random_bool(0.28) {
                        window(&mut city.windows, u, y, 0.067, 1.24, 1.98, 0x9b7252);
                    } else {
                        window(&mut city.fixtures, u, y, 0.067, 1.24, 1.98, 0x3d4c56);
                    }
                    window(w, u, y, 0.116, 0.055, 2.03, STEEL);
                    window(w, u, y + 0.2, 0.116, 1.26, 0.065, STEEL);
                    window(w, u, y + 0.71, 0.116, 1.26, 0.039, STEEL);
                    window(w, u, y - 0.46, 0.116, 1.26, 0.039, STEEL);
                    window(&mut city.stone, u, y - 1.1, 0.11, 1.65, 0.16, STONE);
                    window(w, u, y + 1.15, 0.11, 1.54, 0.16, 0xc8896d);
                    if rng.random_bool(0.3) {
                        for blind in 0..rng.random_range(2..6) {
                            window(
                                w,
                                u,
                                y + 0.91 - blind as f32 * 0.1,
                                0.09,
                                1.21,
                                0.081,
                                0x847060,
                            );
                        }
                    }
                }
            }
        }
    }
}

// Folded leaf blades share one indexed mesh. Each branch ends in several
// sprays with their own angle, size and autumn colour, leaving sky between them.
fn planter(city: &mut Block, rng: &mut StdRng, x: f32, z: f32, along_street: bool) {
    let point = |u: f32, y: f32, v: f32| {
        if along_street {
            vec3(x + v, y, z + u)
        } else {
            vec3(x + u, y, z + v)
        }
    };
    let size = |w: f32, h: f32, d: f32| if along_street { [d, h, w] } else { [w, h, d] };
    let p = vec3(x, 0., z);
    for (y, w, h, d, c) in [
        (0.245, 2.1, 0.28, 0.69, 0x78695c),
        (0.39, 2.07, 0.06, 0.67, 0x51463c),
        (0.45, 2.16, 0.085, 0.76, 0xbba68f),
        (0.493, 2., 0.028, 0.62, 0x322521),
    ] {
        city.stone
            .block((p + Vec3::Y * y).to_array(), size(w, h, d), c);
    }
    for i in -2..=2 {
        city.stone.block(
            point(i as f32 * 0.418, 0.27, 0.).to_array(),
            size(0.407, 0.25, 0.702),
            0x988472,
        );
    }
    for i in 0..22 {
        let center = point(
            rng.random_range(-0.95..0.95),
            0.51,
            rng.random_range(-0.24..0.24),
        );
        let h = rng.random_range(0.18..0.42);
        for j in 0..26 {
            let a = j as f32 * 2.4 + i as f32;
            let pitch = rng.random_range(0.15..1.49);
            let length = h * rng.random_range(0.5..1.23);
            city.foliage.blade(
                center,
                a,
                pitch,
                length,
                0.045,
                FALL[2][rng.random_range(0..5)],
            );
        }
        let blossom = center + Vec3::Y * h;
        let color = if i % 3 == 0 { 0xffb31d } else { 0xbd4527 };
        for petal in 0..7 {
            city.foliage
                .blade(blossom, petal as f32 * 0.9, 0.42, 0.078, 0.029, color);
        }
    }
    for u in [-0.63, 0., 0.63] {
        let height = rng.random_range(0.33..0.63);
        shrubs(city, rng, point(u, 0.47, 0.), 0.25, height);
    }
}

fn landscape(city: &mut Block, rng: &mut StdRng) {
    for (i, (x, z, h)) in [
        (-10., -11.6, 6.8),
        (-5.2, -11.75, 5.5),
        (3.4, -11.6, 6.2),
        (10.35, -11.6, 7.2),
        (-20., -5., 8.1),
        (-20., 1.8, 7.3),
        (-20., 9., 7.),
        (15., 8., 6.2),
        (13., 13., 6.5),
        (26.5, -7., 8.2),
        (-9., -20.7, 7.),
        (1., -20.7, 8.1),
        (13., -20.7, 7.6),
        (-10.15, 10.9, 3.6),
        (8.55, 11.8, 3.1),
        (-11.68, 7.4, 3.38),
    ]
    .into_iter()
    .enumerate()
    {
        let p = vec3(x, 0., z);
        city.stone.block([x, 0.12, z], [1.35, 0.23, 1.25], STONE);
        city.walls.block([x, 0.24, z], [1.2, 0.05, 1.1], 0x483423);
        tree(city, rng, p, h, FALL[i % 3]);
        if z > -13. && x > -13. && x < 17. {
            for j in 0..4 {
                let (s, c) = (j as f32 * 1.57).sin_cos();
                let size = rng.random_range(0.34..0.69);
                shrubs(
                    city,
                    rng,
                    vec3(x + c * 0.39, 0.265, z + s * 0.39),
                    0.21,
                    size,
                );
            }
        }
    }
    for x in [12.41, 14.92, 17.08, 19.59] {
        let z = -2.44;
        city.fixtures.post(x, z, 0.149, 0.57, 0.225, 0x563c2f);
        city.fixtures.post(x, z, 0.55, 0.63, 0.266, 0x91623f);
        shrubs(city, rng, vec3(x, 0.59, z), 0.244, 0.49);
    }
    for (x, z) in [
        (-8., 11.68),
        (-5.6, 11.68),
        (6., 11.68),
        (10.3, 11.68),
        (12.25, -11.5),
        (-7.49, -11.65),
        (-3.23, -11.58),
        (-0.97, -11.58),
        (1.31, -11.58),
        (13.7, 4.65),
        (16.2, 4.65),
        (-11.59, -5.3),
        (-11.59, 5.66),
        (-11.59, 9.35),
    ] {
        planter(city, rng, x, z, x < -11.);
    }
    // Drift along the curbs, with a thin scatter blown across the two entrances.
    for edge in 0..4 {
        for _ in 0..110 {
            let sign = if edge % 2 == 0 { -1. } else { 1. };
            let center: f32 = rng.random_range(-10.6..10.6);
            let driveway = edge >= 2 && center.abs() < 3.9;
            let dust: f32 = rng.random_range(0.0..1.0);
            let distance = if driveway {
                rng.random_range(8.5..12.4)
            } else {
                10.75 - 6.1 * dust * dust * dust
            };
            let count = if driveway { 1 } else { rng.random_range(2..8) };
            let colors = FALL[rng.random_range(0..2)];
            for _ in 0..count {
                let offset = center + rng.random_range(-0.35..0.35);
                let cross = sign * (distance + rng.random_range(-0.26..0.26));
                let (x, z) = if edge < 2 {
                    (offset, cross)
                } else {
                    (cross, offset)
                };
                let pos = vec3(x, rng.random_range(0.009..0.021), z);
                let length = rng.random_range(0.065..0.163);
                city.foliage.maple(
                    pos,
                    rng.random_range(0.0..std::f32::consts::TAU),
                    length,
                    colors[rng.random_range(1..6)],
                );
            }
        }
    }
}

fn street_furniture(city: &mut Block) {
    let f = &mut city.fixtures;
    // Lidded recycling bins at both ends of the storefront.
    for z in [-10.5, -3.65] {
        f.post(11.4, z, 0.15, 1.03, 0.27, 0x394946);
        f.post(11.4, z, 1.03, 1.175, 0.24, 0x151e1e);
        f.post(11.4, z, 1.175, 1.23, 0.3, 0x4f5c5b);
        f.post(11.4, z, 1.23, 1.26, 0.25, 0x566463);
    }
    // A hydrant on the low curb.
    let (x, z) = (-11.08, 4.4);
    f.post(x, z, 0.1, 0.9, 0.13, 0xc43822);
    for y in [0.23, 0.75, 0.89] {
        f.post(x, z, y, y + 0.05, 0.158, 0xdf5426);
    }
    f.post(x, z, 0.94, 1.02, 0.092, 0xb93018);
    f.rod(
        vec3(x - 0.23, 0.6, z),
        vec3(x + 0.23, 0.6, z),
        0.088,
        0xba3a18,
    );
    // Galvanised hoops and a cycle at the back edge of the plaza.
    for x in [5.25, 6.1, 6.95, 7.8] {
        for z in [-11.94, -11.26] {
            f.post(x, z, 0.1, 0.94, 0.035, 0xa6a8a7);
        }
        f.rod(
            vec3(x, 0.94, -11.94),
            vec3(x, 0.94, -11.26),
            0.035,
            0xa6a8a7,
        );
    }
    let p = |z, y| vec3(6.01, y + 0.1, z - 11.63);
    for z in [-0.56, 0.56] {
        let rim = |i: f32| {
            let (s, c) = (std::f32::consts::TAU * i / 16.).sin_cos();
            p(z + s * 0.33, 0.33 + c * 0.33)
        };
        for i in 0..16 {
            f.rod(rim(i as f32), rim(i as f32 + 1.), 0.027, 0x27221e);
            f.rod(p(z, 0.33), rim(i as f32), 0.006, 0x9d9990);
        }
    }
    let frame = 0xf1a936;
    let a = p(-0.56, 0.33);
    let b = p(-0.21, 0.84);
    let c = p(-0.03, 0.29);
    let d = p(0.42, 0.84);
    for (u, v) in [
        (a, b),
        (b, c),
        (c, a),
        (b, d),
        (d, c),
        (p(0.56, 0.33), p(0.38, 1.08)),
    ] {
        f.rod(u, v, 0.023, frame);
    }
    f.block(p(-0.22, 0.88).to_array(), [0.16, 0.07, 0.25], STEEL);
    f.block(p(0.38, 1.08).to_array(), [0.57, 0.04, 0.045], STEEL);
}
