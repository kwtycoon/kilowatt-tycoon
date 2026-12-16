//! Utility silhouettes are sized for orbit views. Service panels, glazing and
//! mechanical details are part of those same batches when viewed up close.
use super::*;

const TEAL: u32 = 0x08746f;
const SHELL: u32 = 0xeeeadd;
const SLATE: u32 = 0x152d39;
const ZINC: u32 = 0x99a6a6;

pub(in super::super) fn battery(b: &mut Block, x: f32, z: f32) {
    apron(b, x, z);
    // Deep insulated doors along both service aisles. The teal spine is
    // fixed enclosure branding, not a state-of-charge gauge.
    b.fixtures.block([x, 1.531, z], [5.81, 2.72, 3.15], SLATE);
    for y in [0.242, 2.902] {
        b.fixtures.block([x, y, z], [5.98, 0.193, 3.47], TEAL);
    }
    for s in [-1., 1.] {
        let face = z + s * 1.62;
        for k in [-2., -1., 1., 2.] {
            let u = x + k * 1.132;
            b.fixtures
                .block([u, 1.565, face], [1.103, 2.41, 0.135], SHELL);
            for y in [0.643, 2.288] {
                b.fixtures
                    .block([u, y, face + s * 0.078], [0.839, 0.424, 0.033], STEEL);
                for j in -2..=2 {
                    b.fixtures.block(
                        [u, y + 0.078 * j as f32, face + s * 0.103],
                        [0.815, 0.027, 0.041],
                        ZINC,
                    );
                }
            }
            b.fixtures.block(
                [u + s * 0.37, 1.365, face + s * 0.092],
                [0.082, 0.337, 0.069],
                SLATE,
            );
            b.paint.block(
                [u - s * 0.298, 1.817, face + s * 0.072],
                [0.217, 0.104, 0.019],
                0xe7991a,
            );
            b.paint
                .block([u, 0.988, face + s * 0.072], [1.099, 0.117, 0.019], TEAL);
        }
        b.fixtures
            .block([x, 1.56, face], [1.111, 2.42, 0.195], TEAL);
        let panel = face + s * 0.099;
        b.fixtures
            .block([x, 1.43, panel], [0.65, 0.45, 0.084], SLATE);
        b.windows
            .block([x, 1.43, panel + s * 0.053], [0.51, 0.304, 0.029], 0x13272a);
        for k in -1..=1 {
            b.paint.block(
                [x - 0.053, 1.43 + k as f32 * 0.063, panel + s * 0.076],
                [0.302, 0.021, 0.023],
                0x79eac8,
            );
        }
        b.fixtures.rod(
            vec3(x, 0.981, panel),
            vec3(x, 0.981, panel + s * 0.067),
            0.112,
            0xfabc25,
        );
        b.fixtures.rod(
            vec3(x, 0.981, panel),
            vec3(x, 0.981, panel + s * 0.112),
            0.063,
            0xb62015,
        );
        label(
            &mut b.windows,
            "200 kWh",
            vec3(x, 2.296, panel + s * 0.013),
            vec2(0.999, 0.222),
            facing(s),
        );

        // Carry the roof cap down to the plinth and mark the lift points.
        for t in [-1., 1.] {
            let corner = x + t * 2.911;
            b.fixtures
                .block([corner, 1.57, face], [0.132, 2.514, 0.205], TEAL);
            for y in [0.436, 2.677] {
                b.fixtures
                    .block([corner, y, face + s * 0.107], [0.122, 0.121, 0.021], ZINC);
                b.paint
                    .block([corner, y, face + s * 0.122], [0.066, 0.055, 0.014], SLATE);
            }
        }
        let u = x + s * 2.93;
        b.fixtures
            .block([u, 1.575, z], [0.128, 2.395, 3.216], SHELL);
        for k in -5..=5 {
            b.fixtures.block(
                [u + s * 0.07, 1.569, z + k as f32 * 0.268],
                [0.059, 2.34, 0.089],
                0xb5bfb8,
            );
        }
        b.fixtures
            .block([u + s * 0.107, 1.78, z], [0.071, 0.833, 3.211], TEAL);
        label(
            &mut b.windows,
            "BATTERY",
            vec3(u + s * 0.154, 1.78, z),
            vec2(2.73, 0.471),
            Quat::from_rotation_y(s * std::f32::consts::FRAC_PI_2),
        );
        fan(b, vec3(x + 1.752 * s, 2.996, z), 0.892);
    }
    b.fixtures.block([x, 3.026, z], [1.453, 0.097, 3.36], SLATE);
    // White lightning mark inset in the raised central bus cover.
    for (dx, dz, l, r) in [
        (-0.14, -0.462, 1.19, -0.569),
        (0., 0., 0.981, std::f32::consts::FRAC_PI_2),
        (0.14, 0.462, 1.19, -0.569),
    ] {
        panel(
            &mut b.windows,
            vec3(x + dx, 3.094, z + dz),
            vec3(0.213, 0.045, l),
            Quat::from_rotation_y(r),
            SHELL,
        );
    }
}

pub(in super::super) fn security(b: &mut Block, x: f32, z: f32) {
    apron(b, x, z);
    // A wraparound glazed booth with its own sliding end door. The console
    // sits behind the glass, so it moves relative to the posts on orbit.
    b.stone.block([x, 0.264, z], [3.99, 0.263, 2.889], STONE);
    b.fixtures
        .block([x, 0.761, z], [3.773, 0.828, 2.674], SLATE);
    b.fixtures.block([x, 1.163, z], [3.923, 0.096, 2.822], ZINC);
    b.fixtures.block([x, 2.72, z], [4.292, 0.413, 3.219], NAVY);
    b.fixtures.block([x, 2.952, z], [4.46, 0.118, 3.39], SHELL);
    b.lights.block([x, 2.493, z], [1.958, 0.064, 0.593], IVORY);
    for s in [-1., 1.] {
        let end = x + 1.847 * s;
        let face = z + s * 1.322;
        b.glass
            .block([x, 1.854, face], [3.681, 1.32, 0.023], 0xa7bec8);
        b.glass
            .block([end, 1.854, z], [0.023, 1.32, 2.659], 0xa7bec8);
        b.fixtures
            .block([end, 1.858, z], [0.084, 1.341, 0.074], ZINC);
        b.fixtures
            .block([x + s * 0.749, 1.858, face], [0.072, 1.331, 0.072], ZINC);
        for t in [-1., 1.] {
            b.fixtures
                .block([end, 1.849, z + t * 1.306], [0.118, 1.38, 0.119], SLATE);
        }
        b.paint
            .block([x, 0.636, face + s * 0.024], [3.74, 0.136, 0.035], 0xffaf1f);
        let q = facing(s);
        label(
            &mut b.windows,
            "SECURITY",
            vec3(x, crate::live::mm(2718), z + s * 1.63),
            vec2(3.035, 0.298),
            q,
        );
        label(
            &mut b.windows,
            "SECURITY",
            vec3(x + s * 2.162, crate::live::mm(2718), z),
            vec2(2.756, 0.293),
            Quat::from_rotation_y(std::f32::consts::FRAC_PI_2 * s),
        );
        b.lights
            .block([x, 2.526, z + s * 1.613], [4.244, 0.036, 0.051], IVORY);

        let screen = x + s * 0.386;
        b.fixtures.post(screen, z, 1.196, 1.621, 0.055, STEEL);
        b.fixtures
            .block([screen, 1.593, z], [0.697, 0.417, 0.078], SLATE);
        b.windows
            .block([screen, 1.593, z + 0.048], [0.624, 0.361, 0.029], 0x182b37);

        let u = x + s * 1.056;
        b.fixtures.post(u, z, 4.62, 4.88, 0.084, ZINC);
        camera(b, vec3(u, 4.947, z), s);
    }
    let door = x + 1.931;
    b.fixtures
        .block([door, 0.862, z + 0.622], [0.089, 1.257, 1.107], NAVY);
    for off in [0.08, 1.161] {
        b.fixtures
            .block([door, 1.938, z + off], [0.086, 1.151, 0.054], NAVY);
    }
    b.fixtures
        .post(door + 0.06, z + 0.208, 1.143, 1.48, 0.037, IVORY);
    b.stone.block(
        [door + 0.246, 0.213, z + 0.631],
        [0.563, 0.165, 1.358],
        STONE,
    );
    b.fixtures.post(x, z, 3., 3.218, 0.286, ZINC);
    b.fixtures.post(x, z, 3.154, 4.78, 0.127, SLATE);
    b.fixtures
        .block([x, 4.597, z], [2.466, 0.143, 0.194], SLATE);
    for s in [-1., 1.] {
        b.fixtures
            .rod(vec3(x, 3.925, z), vec3(x + 0.79 * s, 4.581, z), 0.045, ZINC);
    }
}

fn camera(b: &mut Block, p: Vec3, s: f32) {
    let rot =
        Quat::from_rotation_y(if s > 0. { 0.52 } else { -2.622 }) * Quat::from_rotation_x(0.291);
    let at = |y, z| p + rot * vec3(0., y, z);
    b.fixtures.rod(at(0., -0.397), at(0., 0.345), 0.198, SHELL);
    b.fixtures.rod(at(0., -0.334), at(0., -0.269), 0.203, SLATE);
    b.fixtures
        .rod(at(0., 0.339), at(0., 0.372), 0.171, 0x0e1622);
    b.fixtures.rod(at(0., 0.37), at(0., 0.412), 0.102, ZINC);
    b.fixtures.rod(at(0., 0.4), at(0., 0.433), 0.08, 0x1e3651);
    panel(
        &mut b.fixtures,
        at(0.201, 0.081),
        vec3(0.412, 0.062, 0.942),
        rot,
        SHELL,
    );
}

pub(in super::super) fn booster(b: &mut Block, x: f32, z: f32) {
    b.stone.block([x, 0.048, z], [3.24, 0.136, 3.24], STONE);
    // Keep the cabinet in front of the lattice, clear of the cross braces.
    let cabinet = z + 0.872;
    let z = z - 0.369;
    let origin = vec3(x, 0., z);
    let arm = |i: i32| {
        let angle = std::f32::consts::TAU * i as f32 / 3.;
        vec3(angle.sin(), 0., -angle.cos())
    };
    // Three tapered truss legs, with each bay's web meeting the next leg.
    let point =
        |i, k| origin + Vec3::Y * (0.161 + k as f32 * 0.791) + arm(i) * (1.051 - k as f32 * 0.113);
    for i in 0..3 {
        let a = point(i, 0);
        b.fixtures.post(a.x, a.z, 0.114, 0.265, 0.188, SLATE);
        b.fixtures.rod(a, point(i, 6), 0.065, ZINC);
        for k in 0..6 {
            let t = i32::from(k % 2 == 0);
            b.fixtures
                .rod(point(i + t, k), point(i + 1 - t, k + 1), 0.038, STEEL);
            b.fixtures.rod(
                point(i, k + 1),
                point(i + 1, k + 1),
                0.047,
                if k == 3 { 0xcc3c22 } else { ZINC },
            );
        }
        let dir = arm(i);
        let q = Quat::from_rotation_y(dir.x.atan2(dir.z));
        for level in [4.656, 5.49] {
            b.fixtures.rod(
                vec3(x, level, z),
                vec3(x, level, z) + dir * 0.753,
                0.067,
                STEEL,
            );
        }
        let p = vec3(x, 5.042, z) + dir * 0.806;
        panel(&mut b.fixtures, p, vec3(0.561, 1.891, 0.229), q, SHELL);
        panel(
            &mut b.paint,
            p + dir * 0.121 + Vec3::Y * 0.638,
            vec3(0.558, 0.201, 0.036),
            q,
            0xc44125,
        );
        panel(
            &mut b.fixtures,
            p - dir * 0.161,
            vec3(0.31, 1.607, 0.144),
            q,
            SLATE,
        );
    }
    b.fixtures.post(x, z, 0.116, 6.294, 0.106, STEEL);
    b.fixtures
        .rod(vec3(x, 0.219, z), vec3(x, 0.219, cabinet), 0.061, STEEL);
    b.lights.post(x, z, 6.274, 6.398, 0.116, 0xffb833);
    b.fixtures
        .block([x, 0.733, cabinet], [1.164, 1.235, 0.812], SLATE);
    for s in [-1., 1.] {
        let v = cabinet + s * 0.413;
        b.fixtures
            .block([x, 0.741, v], [1.102, 1.139, 0.086], 0xe1ded0);
        b.paint
            .block([x, 1., v + s * 0.045], [1.086, 0.379, 0.038], NAVY);
        label(
            &mut b.windows,
            "RF",
            vec3(x, 1., v + s * 0.073),
            vec2(0.911, 0.259),
            facing(s),
        );
        for k in 0..4 {
            b.fixtures.block(
                [x, 0.356 + 0.081 * k as f32, v + s * 0.048],
                [0.751, 0.041, 0.061],
                STEEL,
            );
        }
    }
}
