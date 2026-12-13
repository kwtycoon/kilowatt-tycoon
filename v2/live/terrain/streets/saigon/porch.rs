//! Small signs of occupation at street level and above the shophouses.
//! The pedestrian lanes start 3.06 m beyond the wall, so even scooter
//! mirrors stay behind the overhead wire posts.
use super::*;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

const RUBBER: u32 = 0x1f2022;
const CHROME: u32 = 0xb3b7b9;
const GLASS: u32 = 0x262d31;
const LACQUER: [u32; 5] = [0xa82c21, 0x2b6667, 0xefe3ca, 0x235a82, 0x8d4943];

pub(in super::super) fn scooter(b: &mut Block, x: f32, z: f32, style: usize) {
    let color = LACQUER[style % LACQUER.len()];
    let side = if style.is_multiple_of(2) { 1. } else { -1. };
    let p = |u: f32, h: f32, d: f32| vec3(x + side * u, h + 0.128, z + d);
    let chrome = &mut b.fixtures;
    let tire = Torus::new(0.174, 0.259)
        .mesh()
        .major_resolution(16)
        .minor_resolution(5)
        .build();
    let sphere = Sphere::new(1.).mesh().uv(12, 7);
    let turn = Quat::from_rotation_x(FRAC_PI_2);
    for axle in [-0.631, 0.636] {
        let at = p(axle, 0.26, 0.);
        chrome.add(tire.clone(), at, Vec3::ONE, turn, RUBBER);
        chrome.rod(at - Vec3::Z * 0.047, at + Vec3::Z * 0.047, 0.177, GLASS);
        for i in 0..6 {
            let rot = Quat::from_rotation_z(i as f32 * TAU / 6.);
            chrome.add(
                Cuboid::default().into(),
                at + Vec3::Z * 0.053 + rot * Vec3::Y * 0.111,
                vec3(0.024, 0.129, 0.016),
                rot,
                CHROME,
            );
        }
        chrome.rod(at - Vec3::Z * 0.083, at + Vec3::Z * 0.083, 0.064, CHROME);
    }
    chrome.add(
        sphere.clone(),
        p(-0.445, 0.536, 0.),
        vec3(0.509, 0.224, 0.229),
        Quat::from_rotation_z(-0.116 * side),
        color,
    );
    chrome.add(
        sphere.clone(),
        p(-0.398, 0.718, 0.),
        vec3(0.457, 0.109, 0.209),
        Quat::from_rotation_z(-0.089 * side),
        RUBBER,
    );
    chrome.add(
        sphere.clone(),
        p(-0.814, 0.622, 0.),
        vec3(0.105, 0.074, 0.173),
        Quat::IDENTITY,
        0xdb2b24,
    );
    chrome.add(
        sphere.clone(),
        p(0.433, 0.656, 0.),
        vec3(0.106, 0.412, 0.191),
        Quat::from_rotation_z(0.27 * side),
        color,
    );
    chrome.add(
        sphere.clone(),
        p(0.688, 0.516, 0.),
        vec3(0.238, 0.054, 0.118),
        Quat::from_rotation_z(-0.142 * side),
        color,
    );
    chrome.add(
        sphere.clone(),
        p(-0.554, 0.299, 0.12),
        vec3(0.304, 0.1, 0.073),
        Quat::IDENTITY,
        0x46494a,
    );
    chrome.block(p(0.138, 0.242, 0.).to_array(), [0.642, 0.096, 0.349], color);
    chrome.block(
        p(0.138, 0.308, 0.).to_array(),
        [0.576, 0.041, 0.307],
        RUBBER,
    );
    chrome.rod(p(-0.087, 0.278, 0.101), p(-0.249, 0., 0.284), 0.019, RUBBER);
    chrome.rod(
        p(0.344, 0.986, -0.351),
        p(0.344, 0.986, 0.351),
        0.03,
        RUBBER,
    );
    chrome.add(
        sphere.clone(),
        p(0.387, 1., 0.),
        vec3(0.139, 0.108, 0.213),
        Quat::IDENTITY,
        color,
    );
    chrome.add(
        sphere.clone(),
        p(0.468, 1.02, 0.),
        vec3(0.08, 0.066, 0.146),
        Quat::IDENTITY,
        0xd2d2be,
    );
    for s in [-1., 1.] {
        chrome.rod(
            p(0.636, 0.267, s * 0.081),
            p(0.461, 0.697, s * 0.081),
            0.029,
            CHROME,
        );
        chrome.rod(
            p(0.382, 0.986, s * 0.223),
            p(0.419, 1.189, s * 0.352),
            0.012,
            CHROME,
        );
        chrome.add(
            sphere.clone(),
            p(0.419, 1.217, s * 0.355),
            vec3(0.056, 0.054, 0.08),
            Quat::IDENTITY,
            GLASS,
        );
    }
    // Some delivery riders leave their insulated box on the luggage rack.
    if style.is_multiple_of(4) {
        b.walls.block(
            p(-0.723, 1.019, 0.).to_array(),
            [0.482, 0.424, 0.49],
            0xcc752f,
        );
        chrome.block(
            p(-0.723, 1.244, 0.).to_array(),
            [0.497, 0.055, 0.505],
            RUBBER,
        );
        b.walls.block(
            p(-0.723, 1.01, 0.252).to_array(),
            [0.296, 0.104, 0.022],
            IVORY,
        );
    }
}

pub(in super::super) fn lanterns(b: &mut Block, x: f32, z: f32, w: f32, style: usize) {
    let body = Sphere::new(1.).mesh().uv(10, 5);
    let shades = [0xd94026, 0xe8992e, 0xb82920];
    for i in 0..4 {
        let u = x + w * ((i as f32 - 1.5) * 0.231);
        let y = 2.514 + 0.13 * ((i as f32 - 1.5).abs() - 0.5);
        b.fixtures.post(u, z, y + 0.163, 3.337, 0.017, LAMP);
        b.walls.add(
            body.clone(),
            vec3(u, y, z),
            vec3(0.161, 0.224, 0.161),
            Quat::IDENTITY,
            shades[(i + style) % 3],
        );
        for dy in [-0.177, 0.177] {
            b.walls
                .post(u, z, y + dy - 0.023, y + dy + 0.023, 0.115, 0x7a3821);
        }
        b.walls.post(u, z, y - 0.326, y - 0.19, 0.025, 0xe39548);
    }
}

pub(in super::super) fn balcony(b: &mut Block, x: f32, y: f32, z: f32, w: f32, style: usize) {
    let start = vec3(x - w * 0.378, y + 2.28, z - 0.184);
    let end = start + Vec3::X * (w * 0.756);
    let line = |t: f32| start.lerp(end, t) - Vec3::Y * (t * PI).sin() * 0.177;
    for k in 0..8 {
        beam_between(
            &mut b.fixtures,
            line(k as f32 / 8.),
            line((k + 1) as f32 / 8.),
            0.015,
            STEEL,
        );
    }
    for u in [start, end] {
        b.fixtures
            .post(u.x, u.z, y + 0.091, u.y + 0.118, 0.027, 0x6b756f);
    }
    for k in 0..4 {
        let p = line(0.092 + k as f32 * 0.21);
        let height = 0.681 + 0.117 * ((style + k) % 3) as f32;
        let tint = [0xb86145, 0xd8c7b4, 0x4f7084, 0xe3af54, 0x687f73][(k + style) % 5];
        // Overlap four narrow cloth folds on the line, each with its own hem.
        for i in 0..4 {
            let rot = Quat::from_rotation_x(-0.105 + 0.03 * i as f32);
            let a = p + vec3((i as f32 - 1.5) * 0.133, -height * 0.5, i as f32 * 0.014);
            b.walls.add(
                Cuboid::default().into(),
                a,
                vec3(0.143, height, 0.028),
                rot,
                tint,
            );
            b.walls.add(
                Cuboid::default().into(),
                a - rot * Vec3::Y * (height * 0.5 - 0.07),
                vec3(0.142, 0.034, 0.034),
                rot,
                0xc4b499,
            );
        }
    }
}

// Service tank plumbing and ceiling trellis. The northern row is cropped
// as one obstacle, so all details stay below the existing 16 m cutaway.
pub(in super::super) fn terrace(b: &mut Block, x: f32, z: f32, top: f32, w: f32) {
    for s in [-1., 1.] {
        for t in [-1., 1.] {
            let u = x + s * w * 0.419;
            let v = z + t * 1.081;
            b.fixtures
                .block([u, top + 1.153, v], [0.083, 2.111, 0.081], STEEL);
        }
        b.fixtures.block(
            [x, top + 2.207, z + s * 1.081],
            [w * 0.897, 0.137, 0.124],
            STEEL,
        );
    }
    for i in -5..=5 {
        b.walls.block(
            [x + i as f32 * w * 0.082, top + 2.331, z],
            [0.198, 0.101, 2.437],
            0x825437,
        );
    }
    b.walls.block(
        [x - w * 0.241, top + 0.56, z],
        [w * 0.35, 0.817, 0.689],
        0x957359,
    );
    b.walls.block(
        [x - w * 0.241, top + 1., z],
        [w * 0.38, 0.091, 0.758],
        0xcaaa8a,
    );
}
