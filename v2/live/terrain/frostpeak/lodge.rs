//! The warming house faces the charging row. The central glass gable is
//! wide enough for a readable sign behind the host at ground level.
use super::*;
mod interior;

const X: f32 = -25.;
const FRONT: f32 = -40.8;
pub(super) const TUBS: [Vec3; 2] = [vec3(-35.3, 1.27, -36.91), vec3(-30.85, 1.27, -36.98)];
pub(super) const FLUES: [Vec3; 2] = [vec3(-32.07, 13.22, -46.59), vec3(-18.84, 14.27, -49.02)];

pub(super) fn build(set: &mut Resort, b: &mut Block, snow: &mut Surface) {
    // Three interlocking wings. The flanking chimneys continue through
    // the roof and the two end balconies wrap around the corners.
    for s in [-1., 1.] {
        wing(
            b,
            X + s * 10.65,
            FRONT - 2.62,
            9.92,
            11.2,
            6.94,
            3.31,
            false,
        );
    }
    wing(b, X, FRONT, 12.1, 15.65, 8.35, 5.07, true);
    for p in FLUES {
        b.stone
            .block([p.x, p.y * 0.5 - 0.28, p.z], [1.85, p.y, 2.19], 0x8f7970);
        b.fixtures
            .block([p.x, p.y - 0.28, p.z], [2.24, 0.178, 2.49], DARK);
        b.walls
            .block([p.x, p.y - 0.14, p.z], [2.28, 0.142, 2.53], SNOW);
        for t in [-0.41, 0.41] {
            b.fixtures
                .post(p.x + t, p.z, p.y - 0.13, p.y + 0.31, 0.308, DARK);
            b.fixtures
                .post(p.x + t, p.z, p.y + 0.31, p.y + 0.35, 0.377, STEEL);
        }
    }
    // Timber terrace, hot tubs and blanket rails.
    b.stone
        .block([X, 0.175, -39.3], [32.3, 0.53, 8.47], 0x796258);
    for j in 0..33 {
        b.timber.block(
            [X, 0.479, -43.4 + j as f32 * 0.253],
            [32.31, 0.1, 0.246],
            [0x945733, 0x81452e, 0x915031][j % 3],
        );
    }
    for p in TUBS {
        b.walls.post(p.x, p.z, 0.523, p.y, 1.605, TIMBER);
        for h in [0.58, 1.05] {
            b.fixtures.post(p.x, p.z, h, h + 0.072, 1.648, DARK);
        }
        for j in 0..28 {
            let (s, c) = (j as f32 * TAU / 28.).sin_cos();
            b.walls.post(
                p.x + s * 1.544,
                p.z + c * 1.544,
                0.525,
                1.197,
                0.087,
                COPPER,
            );
        }
        b.walls.post(p.x, p.z, 1.219, p.y, 1.652, IVORY);
        b.windows.post(p.x, p.z, p.y, p.y + 0.018, 1.359, 0x2a98be);
        for j in 0..18 {
            let (s, c) = (j as f32 * TAU / 18.).sin_cos();
            b.walls.post(
                p.x + s * 1.13,
                p.z + c * 1.13,
                p.y + 0.019,
                p.y + 0.036,
                0.063,
                0x86dfec,
            );
        }
    }
    for s in [-1., 1.] {
        rail(b, X + 9.4 * s, 0.53, -35.16, 13.07);
        b.fixtures.rod(
            vec3(X + s * 2.6, 1.45, -35.24),
            vec3(X + s * 2.6, 0.86, -33.7),
            0.052,
            DARK,
        );
        b.fixtures.post(X + 2.6 * s, -33.7, 0., 0.86, 0.049, DARK);
    }
    for j in 0..4 {
        let h = 0.132 * (4 - j) as f32;
        b.walls.block(
            [X, h * 0.5, -34.92 + j as f32 * 0.367],
            [5.35, h, 0.381],
            TIMBER,
        );
        b.paint.block(
            [X, h, -34.78 + j as f32 * 0.367],
            [5.36, 0.013, 0.043],
            IVORY,
        );
    }
    ski_rack(b, vec3(-15.2, 0.537, -36.87));
    ski_rack(b, vec3(-21.02, 0.537, -35.89));
    for x in [-40.41, -27.89, -22.1, -9.82] {
        let z = -35.13;
        b.walls.post(x, z, 0.45, 2.54, 0.106, BARK);
        b.fixtures.block([x, 2.76, z], [0.375, 0.533, 0.375], DARK);
        b.lights.block([x, 2.75, z], [0.381, 0.344, 0.38], 0xffdb9a);
        b.walls.block([x, 3.13, z], [0.568, 0.19, 0.568], SNOW);
    }
    for s in [-1., 1.] {
        bank(
            snow,
            vec3(X + 3.6 * s, 0., -34.94),
            vec3(X + 16.5 * s, 0., -34.94),
            0.77,
            0.78,
        );
    }
    // Warm spill on the entry stairs. Indoor panes supply the distant glow.
    set.parent.spawn((
        PointLight {
            intensity: 104000.,
            range: 8.,
            radius: 0.59,
            color: lot::color(0xffad60),
            ..default()
        },
        Transform::from_xyz(X, 3.28, -38.65),
    ));
}

#[allow(clippy::too_many_arguments)]
fn wing(b: &mut Block, x: f32, z: f32, w: f32, d: f32, eaves: f32, rise: f32, main: bool) {
    let mid = z - 0.5 * d;
    let core = mid - 0.5 * interior::DEPTH;
    let depth = d - interior::DEPTH;
    b.timber
        .block([x, eaves * 0.5, core], [w, eaves, depth], TIMBER);
    b.stone
        .block([x, 1.46, core], [w + 0.05, 3.05, depth + 0.06], 0x8b7261);
    for i in 0..22 {
        let y = 3.04 + i as f32 * 0.233;
        if y > eaves {
            break;
        }
        b.timber.block(
            [x, y, core],
            [w + 0.103, 0.218, depth + 0.104],
            [0xa45a31, 0x864429, 0x954c2f, 0x81472b][i % 4],
        );
    }
    for side in [-1., 1.] {
        for k in 0..4 {
            let u = x + side * (w * 0.5 + 0.065);
            let v = z - (k as f32 + 0.57) * d * 0.25;
            b.stone.block([u, 1.84, v], [0.18, 3.71, 0.561], 0x937968);
            b.windows
                .block([u, 4.958, v], [0.064, 1.66, 1.415], 0xdc904b);
            b.walls
                .block([u + side * 0.063, 4.957, v], [0.065, 1.722, 0.095], BARK);
        }
    }
    let ridge = eaves + rise;
    let slope = rise.atan2(w * 0.5);
    // Timber infill behind the triangular window.
    for i in 0..30 {
        let t = (i as f32 + 0.5) / 30.;
        b.walls.block(
            [x, eaves + t * rise, mid],
            [w * (1. - t), rise / 30. + 0.008, d],
            BARK,
        );
    }
    for side in [-1., 1.] {
        let under = vec3(
            x + side * (w * 0.5 + 0.986),
            eaves - 0.986 * slope.tan(),
            z + 1.025,
        );
        let peak = vec3(x, ridge, z + 1.025);
        let length = under.distance(peak);
        let q = Quat::from_rotation_z(-side * slope);
        let top = (under + peak) * 0.5 - Vec3::Z * (d * 0.5 + 1.025);
        for (h, t, col) in [
            (0., 0.403, TIMBER),
            (0.232, 0.115, DARK),
            (0.481, 0.407, SNOW),
        ] {
            b.walls.add(
                Cuboid::default().into(),
                top + q * Vec3::Y * h,
                vec3(length + 0.19, t, d + 2.21),
                q,
                col,
            );
        }
        for i in 0..20 {
            let u = (i as f32 + 0.5) / 20.;
            let end = under.lerp(peak, u);
            b.lights.rod(
                end + Vec3::Z * 0.124,
                end + Vec3::Z * 0.177,
                0.048,
                0xffdf91,
            );
            if i % 3 == 1 {
                let start = end + Vec3::Z * 0.072 - Vec3::Y * 0.18;
                b.paint.rod(
                    start,
                    start - Vec3::Y * (0.09 + 0.077 * (i % 5) as f32),
                    0.021,
                    0xccdeef,
                );
            }
        }
        let post = x + side * (w * 0.5 - 0.41);
        b.timber.block(
            [post, eaves * 0.5, z + 0.51],
            [0.355, eaves + 0.01, 0.335],
            COPPER,
        );
        b.stone
            .block([post, 1.66, z + 0.51], [0.87, 3.4, 0.852], 0x9c7d68);
        beam(
            &mut b.timber,
            vec3(x, ridge - 0.37, z + 0.46),
            vec3(post, eaves - 0.21, z + 0.46),
            0.256,
            0.255,
            COPPER,
        );
        beam(
            &mut b.timber,
            vec3(x + side * 0.38, eaves, z + 0.41),
            vec3(post, eaves + 0.21, z + 0.41),
            0.212,
            0.237,
            COPPER,
        );
    }
    for i in -5i32..=5 {
        let y = rise * (0.92 - i.abs() as f32 / 6.) - 0.135;
        if y > 0.12 {
            b.windows.block(
                [x + i as f32 * w / 12., eaves + y * 0.5, z + 0.092],
                [w / 12. - 0.118, y, 0.065],
                0xffb257,
            );
        }
    }
    let star = vec3(x, eaves + 0.316 * rise, z + 0.718);
    for s in [-1., 1.] {
        let foot = vec3(x + s * w * 0.314, eaves + 0.176, z + 0.377);
        beam(
            &mut b.timber,
            foot,
            vec3(x, eaves + rise * 0.765, z + 0.377),
            0.15,
            0.16,
            COPPER,
        );
        beam(
            &mut b.timber,
            foot,
            vec3(x + s * w * 0.45, eaves + rise * 0.033, z + 0.377),
            0.133,
            0.137,
            BARK,
        );
    }
    b.timber.block(
        [x, eaves + 0.39 * rise, z + 0.398],
        [0.169, rise * 0.839, 0.298],
        TIMBER,
    );
    interior::star(b, star, if main { 1.217 } else { 0.766 });
    interior::rooms(b, x, z, w, eaves, main);
    b.timber
        .block([x, 3.63, z + 0.631], [w, 0.278, 1.84], TIMBER);
    rail(b, x, 3.766, z + 1.461, w);
    if main {
        b.fixtures
            .block([x, 4.067, z + 1.595], [9.719, 1.287, 0.197], BARK);
        b.paint
            .block([x, 4.072, z + 1.699], [9.613, 1.137, 0.018], BLUE);
        b.walls
            .block([x, 4.733, z + 1.599], [9.788, 0.123, 0.387], SNOW);
        decal(
            b,
            "FROSTPEAK",
            vec3(x, 4.071, z + 1.733),
            vec2(9.16, 0.899),
            Quat::IDENTITY,
            IVORY,
        );
    }
}

fn rail(b: &mut Block, x: f32, y: f32, z: f32, w: f32) {
    let n = (w / 0.346).ceil() as i32;
    for k in 0..=n {
        let u = x + (k as f32 / n as f32 - 0.5) * w;
        b.walls
            .block([u, y + 0.492, z], [0.106, 0.985, 0.128], TIMBER);
    }
    b.walls
        .block([x, y + 0.967, z], [w + 0.21, 0.12, 0.196], BARK);
    b.walls
        .block([x, y + 1.056, z], [w + 0.21, 0.061, 0.196], SNOW);
}

fn ski_rack(b: &mut Block, at: Vec3) {
    for d in [-1., 1.] {
        let p = at + Vec3::X * 1.454 * d;
        for sign in [-1., 1.] {
            beam(
                &mut b.timber,
                p + Vec3::Z * 0.41 * sign,
                p + Vec3::Y * 1.252,
                0.102,
                0.097,
                TIMBER,
            );
        }
    }
    b.fixtures.block(
        (at + Vec3::Y * 1.141).to_array(),
        [3.55, 0.131, 0.166],
        DARK,
    );
    for (i, col) in [CORAL, BLUE, 0x489d99, 0xe3af21, 0x86243b, CORAL, 0x182d3f]
        .into_iter()
        .enumerate()
    {
        for j in [-1., 1.] {
            let a = at + vec3(-1.196 + i as f32 * 0.398 + j * 0.068, 0., 0.354);
            let end = a + vec3(0.012 * j, 1.679 + 0.076 * (i % 3) as f32, -0.335);
            beam(&mut b.paint, a, end, 0.121, 0.053, col);
            b.fixtures.block(
                (a + Vec3::Y * 0.74 - Vec3::Z * 0.116).to_array(),
                [0.134, 0.197, 0.087],
                DARK,
            );
        }
    }
}
