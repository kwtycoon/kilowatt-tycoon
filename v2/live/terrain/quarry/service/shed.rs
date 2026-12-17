//! Open-front maintenance hall with a clear-span trussed roof, travelling
//! crane, daylight clerestory and an apron sloping down to the haul road.
use super::*;

const X: f32 = 28.;
const Z: f32 = -34.;
const END: f32 = -27.548;
const STEPS: usize = 10;

#[expect(clippy::approx_constant, reason = "Model dimensions in metres")]
pub(super) fn build(b: &mut Block, roof: &mut Block, lamps: &mut Vec<Vec3>) {
    let f = &mut b.fixtures;
    b.walls
        .block([X, 3.831, Z - 6.36], [22.064, 7.665, 0.148], TEAL);
    for i in 0..89 {
        let x = 17.07 + i as f32 * 0.247;
        f.block([x, 3.831, Z - 6.266], [0.029, 7.662, 0.035], 0x475852);
    }
    for s in SIDES {
        let x = X + s * 10.891;
        b.walls
            .block([x, 3.074, Z], [0.127, 6.153, 12.711], 0xd3c7ac);
        b.walls.block([x, 0.875, Z], [0.15, 1.681, 12.711], TEAL);
        b.glass
            .block([x, 6.798, Z], [0.12, 1.215, 12.711], 0xe3f9ff);
        for i in 0..18 {
            let z = Z - 6.058 + i as f32 * 0.701;
            f.block([x, 3.77, z], [0.214, 7.56, 0.047], 0xabb1a9);
        }
        for i in 0..4 {
            let z = Z - 6.254 + i as f32 * 4.17;
            f.block([x, 3.82, z], [0.324, 7.55, 0.256], IRON);
            f.block([x, 0.268, z], [0.555, 0.419, 0.591], TIN);
            f.block([x, 1.164, z], [0.352, 1.643, 0.267], YELLOW);
            for j in 0..4 {
                f.block([x, 0.624 + j as f32 * 0.385, z], [0.358, 0.172, 0.277], INK);
            }
        }
    }
    let f = &mut roof.fixtures;
    for z in [Z - 6.157, Z - 2., Z + 2.108, END] {
        f.block([X, 7.69, z], [22.416, 0.302, 0.204], IRON);
        f.block([X, 6.638, z], [22.416, 0.24, 0.221], IRON);
        for i in 0..STEPS {
            let x = X - 10.932 + 2.185 * i as f32;
            let tip = vec3(x + 1.091, 7.684, z);
            beam(f, vec3(x, 6.619, z), tip, 0.121, 0.11, IRON);
            beam(f, vec3(x + 2.184, 6.619, z), tip, 0.121, 0.11, IRON);
        }
        for s in SIDES {
            let x = X + s * 5.25;
            f.block([x, 6.48, z], [2.812, 0.158, 0.443], STEEL);
            for off in [-0.092, 0.092] {
                roof.lights
                    .block([x, 6.391, z + off], [2.619, 0.034, 0.064], IVORY);
            }
        }
    }
    roof.walls
        .block([X, 7.95, Z], [23.179, 0.235, 13.481], 0x77938f);
    for i in 0..56 {
        let x = 16.658 + i as f32 * 0.412;
        f.block([x, 8.08, Z], [0.054, 0.045, 13.472], 0x96aaa1);
    }
    f.block([X, 7.752, END + 0.318], [23.157, 0.67, 0.118], TEAL);
    f.block([X, 7.332, END + 0.328], [23.157, 0.211, 0.126], AMBER);
    f.block([X, 7.351, END + 0.442], [11.718, 1.416, 0.182], INK);
    for x in [X - 5.34, X + 5.34] {
        f.block([x, 7.336, END + 0.543], [0.214, 1.123, 0.065], AMBER);
    }
    let f = &mut b.fixtures;
    // Underhung trolley and spring balance directly above the wheel gun.
    f.block([X, 6.188, -28.894], [21.763, 0.372, 0.26], YELLOW);
    for y in [5.977, 6.411] {
        f.block([X, y, -28.894], [21.789, 0.095, 0.557], YELLOW);
    }
    let x = 24.734;
    f.block([x, 5.881, -28.894], [0.761, 0.536, 0.769], STEEL);
    f.rod(vec3(x, 5.884, -29.3), vec3(x, 5.884, -28.442), 0.331, AMBER);
    f.rod(
        vec3(x, 5.884, -28.461),
        vec3(x, 5.884, -28.416),
        0.196,
        IRON,
    );
    // Separate jib, chain block and hook at the spares end.
    for (x, z) in [(33.11, -29.125), (33.44, -28.671)] {
        f.post(x, z, 3.331, 6.211, 0.032, STEEL);
    }
    f.block([33.277, 5.88, -28.937], [1.22, 0.628, 0.93], IRON);
    f.block([33.277, 3.224, -28.937], [0.682, 0.612, 0.618], AMBER);
    for j in 0..4 {
        f.add(
            Cuboid::default().into(),
            vec3(33.109 + j as f32 * 0.135, 3.225, -28.613),
            vec3(0.072, 0.513, 0.014),
            Quat::from_rotation_z(-0.278),
            INK,
        );
    }
    let hook = |a: f32| vec3(33.422 + a.cos() * 0.145, 2.718 + a.sin() * 0.186, -28.946);
    for j in 0..12 {
        f.rod(
            hook(PI + 0.301 * j as f32),
            hook(PI + 0.301 * (j + 1) as f32),
            0.042,
            STEEL,
        );
    }
    f.post(33.277, -28.946, 2.711, 3.115, 0.043, STEEL);
    // Storage racks, spare cassettes and fluid drums.
    for (x, n) in [(18.53, 5), (31.619, 4)] {
        for j in 0..=n {
            f.block(
                [x + j as f32 * 1.41, 2.094, -38.816],
                [0.074, 4., 0.959],
                0x25415d,
            );
        }
        for row in 0..4 {
            let y = 0.245 + row as f32 * 1.031;
            f.block(
                [x + 0.705 * n as f32, y, -38.815],
                [n as f32 * 1.41, 0.106, 1.116],
                AMBER,
            );
            for i in 0..n {
                let xx = x + 0.711 + 1.41 * i as f32;
                let color = [0x9f734c, TIN, 0x3a7c8a, 0x6c6959][(i + row * 3) % 4];
                f.block([xx, y + 0.387, -38.827], [1.216, 0.683, 0.969], color);
                f.block(
                    [xx - 0.237, y + 0.486, -38.335],
                    [0.453, 0.186, 0.023],
                    CREAM,
                );
            }
        }
    }
    for i in 0..4 {
        let x = 18.072 + i as f32 * 0.729;
        let z = -29.455 - 0.118 * (i % 2) as f32;
        f.post(
            x,
            z,
            DECK,
            DECK + 0.936,
            0.314,
            if i < 2 { TEAL } else { RED },
        );
        for y in [0.108, 0.371, 0.634, 1.02] {
            f.post(x, z, y - 0.014, y + 0.014, 0.326, TIN);
        }
        f.block([x, 0.515, z + 0.304], [0.221, 0.147, 0.016], CREAM);
    }
    decal(
        roof,
        crate::live::dirtworks::lettering("FLEET SERVICE", "ATELIER MÉCANIQUE"),
        vec3(X, 7.331, END + 0.542),
        vec2(9.801, 0.783),
        Quat::IDENTITY,
        IVORY,
    );
    for x in [22.171, 30.14, 35.719] {
        lamps.push(vec3(x, 5.879, -30.038));
    }
}

pub(super) fn apron(b: &mut Block) {
    b.stone
        .block([28., 0.018, -33.316], [23.814, 0.13, 14.512], 0xb6b1a6);
    b.stone.add(
        Cuboid::default().into(),
        vec3(28., -0.027, -25.624),
        vec3(23.817, 0.127, 0.947),
        Quat::from_rotation_x(0.09),
        0xa8a69b,
    );
    for x in [16.4, 19.8, 33.758, 39.504] {
        stripe(
            b,
            vec3(x, DECK + 0.002, -33.31),
            vec2(0.129, 14.167),
            0.,
            YELLOW,
        );
    }
    for i in 0..48 {
        stripe(
            b,
            vec3(16.519 + i as f32 * 0.486, DECK + 0.003, -26.536),
            vec2(0.249, 0.718),
            0.361,
            YELLOW,
        );
    }
    for x in [17.083, 19.73, 37.911, 38.937] {
        let z = -27.005;
        b.fixtures.post(x, z, DECK, 1.138, 0.148, YELLOW);
        for y in [0.401, 0.907] {
            b.fixtures.post(x, z, y, y + 0.128, 0.156, INK);
        }
        b.fixtures.post(x, z, DECK, 0.142, 0.224, IRON);
    }
    for s in SIDES {
        for j in SIDES {
            let p = TRUCK + vec3(5.66 + j * 0.785, 0.155, s * 1.534);
            b.fixtures.add(
                Cuboid::default().into(),
                p,
                vec3(0.282, 0.257, 0.495),
                Quat::from_rotation_z(-j * 0.57),
                AMBER,
            );
        }
    }
}
