//! A primary crusher feeds an elevated screen. The belts fan out from
//! there to stockpiles on either side of the working floor.
use super::*;

const SCREEN: Vec3 = vec3(-18., 0., -56.);
const GREEN: u32 = 0x486862;
const CLAD: u32 = 0xb2b2a8;
const DARK: u32 = 0x354247;
const ORANGE: u32 = 0xd8672e;
pub(super) const TIP: Vec3 = vec3(-15., 0., -44.25);
pub(super) const FEED: Vec3 = vec3(46., 0., -44.);
pub(super) const STACKS: [Vec3; 4] = [
    vec3(-60., 13.76, -50.),
    vec3(-39., 9.91, -46.),
    vec3(12., 10.86, -63.),
    vec3(34., 12.822, -61.),
];

pub(super) fn build(b: &mut Block, lamps: &mut Vec<Vec3>) {
    screen(b, SCREEN);
    dump(b, TIP);
    feeder(b, FEED);
    conveyor(b, TIP + vec3(0., 1.54, -3.01), SCREEN + vec3(0., 12., 3.18));
    for (i, head) in STACKS.into_iter().enumerate() {
        let dx = if i < 2 { -4.6 } else { 4.6 };
        let start = SCREEN
            + vec3(
                dx,
                7.9 - 1.25 * (i % 2) as f32,
                if i % 2 == 0 { -2.85 } else { 2.88 },
            );
        conveyor(b, start, head);
        // Support the long boom from the clear ground between the piles,
        // not from the moving cone of crushed rock.
        let tower = start.lerp(head, if i % 2 == 0 { 0.408 } else { 0.37 });
        trestle(b, tower - Vec3::Y * 1.07, 2.12, 2.32, 3);
        let f = &mut b.fixtures;
        let hub = head + Vec3::Y * 0.29;
        f.block(hub.to_array(), [2.49, 1.67, 2.01], ORANGE);
        f.block(
            (hub + Vec3::Y * 0.823).to_array(),
            [2.67, 0.214, 2.18],
            DARK,
        );
        f.post(head.x, head.z, head.y - 1.08, head.y, 0.49, DARK);
        for s in SIDES {
            let p = hub + Vec3::X * 1.27 * s;
            f.rod(p, p + Vec3::X * 0.36 * s, 0.413, GREEN);
        }
    }
    conveyor(b, FEED + vec3(0., 1.316, -2.43), STACKS[3]);
    // Two storage silos and a cyclone dust collector on the service side.
    for (i, x) in [-32., -24.6, 1.47].into_iter().enumerate() {
        silo(b, x, -68., i);
    }
    conveyor(
        b,
        SCREEN + vec3(-0.72, 14.72, -3.672),
        vec3(-26., 20.37, -68.),
    );
    for x in [-47., -25., 6., 48.] {
        flood(b, vec3(x, 0., -40.65), lamps);
    }
}

fn trestle(b: &mut Block, top: Vec3, w: f32, d: f32, rows: usize) {
    let delta = top.y / rows as f32;
    let f = &mut b.fixtures;
    for s in SIDES {
        for t in SIDES {
            let at = top + vec3(w * s * 0.5, 0., d * t * 0.5);
            b.stone
                .block(at.with_y(0.36).to_array(), [1.024, 0.794, 1.024], 0xa8a195);
            f.block(
                at.with_y(top.y * 0.5).to_array(),
                [0.26, top.y, 0.315],
                DARK,
            );
            f.block(at.with_y(0.789).to_array(), [0.674, 0.172, 0.67], IRON);
        }
        for j in 0..rows {
            let y = j as f32 * delta;
            let p = top.with_y(y);
            let upper = Vec3::Y * delta;
            let a = Vec3::X * (w * s * 0.5);
            let b = Vec3::Z * (d * s * 0.5);
            let turn = if j % 2 == 1 { -1. } else { 1. };
            for (shift, cross) in [(a, b), (b, a)] {
                let base = p + shift;
                beam(
                    f,
                    base - cross * turn,
                    base + cross * turn + upper,
                    0.158,
                    0.182,
                    IRON,
                );
                beam(
                    f,
                    base - cross + upper,
                    base + cross + upper,
                    0.214,
                    0.196,
                    DARK,
                );
            }
        }
    }
}

fn railing(b: &mut Block, p: Vec3, q: Vec3) {
    let n = (p.distance(q) / 2.21).ceil() as usize;
    let f = &mut b.fixtures;
    for y in [0.57, 1.073] {
        let rise = Vec3::Y * y;
        beam(f, p + rise, q + rise, 0.058, 0.062, YELLOW);
    }
    for i in 0..=n {
        let foot = p.lerp(q, i as f32 / n as f32);
        f.block(
            (foot + Vec3::Y * 0.519).to_array(),
            [0.065, 1.138, 0.064],
            0xe6a227,
        );
    }
}

fn deck(b: &mut Block, p: Vec3, w: f32, d: f32) {
    b.fixtures.block(p.to_array(), [w, 0.357, d], IRON);
    b.fixtures.block(
        (p + Vec3::Y * 0.167).to_array(),
        [w + 0.031, 0.082, d + 0.036],
        TIN,
    );
    let row = p + Vec3::Y * 0.193;
    for s in SIDES {
        let x = Vec3::X * w * 0.479 * s;
        let z = Vec3::Z * d * 0.479 * s;
        railing(b, row + x - z, row + x + z);
        railing(b, row - x + z, row + x + z);
    }
}

fn conveyor(b: &mut Block, p: Vec3, q: Vec3) {
    let span = q - p;
    let normal = span.cross(Vec3::Y).normalize();
    let up = normal.cross(span).normalize();
    let n = (span.length() / 2.13).ceil() as usize;
    let f = &mut b.fixtures;
    let orient = Quat::from_mat3(&Mat3::from_cols(-normal, up, span.normalize()));
    f.add(
        Cuboid::default().into(),
        p.midpoint(q),
        vec3(1.362, 0.203, span.length()),
        orient,
        INK,
    );
    f.add(
        Cuboid::default().into(),
        p.midpoint(q) - up * 0.806,
        vec3(1.037, 0.079, span.length()),
        orient,
        0x564f48,
    );
    for s in SIDES {
        let off = normal * (s * 0.683);
        for y in [0.092, -0.879] {
            let a = off + up * y;
            beam(
                f,
                p + a,
                q + a,
                0.149,
                0.162,
                if y > 0. { ORANGE } else { DARK },
            );
        }
        for i in 0..n {
            let a = p + off + span * (i as f32 / n as f32);
            let dw = span / n as f32;
            beam(f, a, a - up * 0.875 + dw * 0.5, 0.09, 0.098, IRON);
            beam(f, a - up * 0.875 + dw * 0.5, a + dw, 0.09, 0.098, IRON);
            if s < 0. {
                beam(f, a, a - 2. * off, 0.176, 0.214, 0x6b6861);
            }
        }
    }
    let walk = normal * 1.218;
    f.add(
        Cuboid::default().into(),
        p.midpoint(q) + walk,
        vec3(0.824, 0.095, span.length()),
        orient,
        TIN,
    );
    let rail = walk + normal * 0.389;
    railing(b, p + rail, q + rail);
}

fn screen(b: &mut Block, p: Vec3) {
    trestle(b, p.with_y(13.452), 8.347, 6.67, 3);
    for y in [5.15, 9.335, 13.51, 19.83] {
        deck(b, p.with_y(y), 12.43, 9.748);
    }
    // Sloping screens below the head house and exposed side motors.
    for j in 0..3 {
        let at = p.with_y(7.094 + 2.673 * j as f32);
        b.fixtures.add(
            Cuboid::default().into(),
            at,
            vec3(9.84, 1.53, 6.326),
            Quat::from_rotation_z(0.136 * if j % 2 == 0 { 1. } else { -1. }),
            GREEN,
        );
        for x in [-2.81, 0., 2.81] {
            let a = at + vec3(x, 0., 3.112);
            b.fixtures.rod(a, a + Vec3::Z * 0.724, 0.682, ORANGE);
            b.fixtures.rod(a, a + Vec3::Z * 0.798, 0.439, INK);
        }
    }
    let house = p.with_y(16.713);
    b.walls
        .block(house.to_array(), [10.914, 6.441, 8.489], 0x979f9e);
    for i in -19..=19 {
        let at = house + Vec3::X * (i as f32 * 0.276);
        for s in SIDES {
            b.fixtures.block(
                (at + Vec3::Z * s * 4.257).to_array(),
                [0.076, 6.121, 0.041],
                CLAD,
            );
        }
    }
    for s in SIDES {
        for j in -11..=11 {
            b.fixtures.block(
                (house + vec3(5.47 * s, 0., j as f32 * 0.361)).to_array(),
                [0.067, 6.121, 0.061],
                CLAD,
            );
        }
    }
    for j in -5..=5 {
        b.fixtures.block(
            (house + vec3(j as f32 * 0.929, 2.141, 4.315)).to_array(),
            [0.827, 1.106, 0.171],
            DARK,
        );
        b.glass.block(
            (house + vec3(j as f32 * 0.929, 2.141, 4.414)).to_array(),
            [0.743, 0.965, 0.035],
            IVORY,
        );
    }
    b.fixtures.block(
        (house + vec3(0., -0.474, 4.359)).to_array(),
        [11.71, 3.054, 0.238],
        INK,
    );
    b.fixtures.block(
        (house + vec3(0., -1.952, 4.503)).to_array(),
        [11.76, 0.276, 0.112],
        YELLOW,
    );
    decal(
        b,
        "DIRTWORKS",
        house + vec3(0., 0.047, 4.491),
        vec2(10.832, 1.632),
        Quat::IDENTITY,
        IVORY,
    );
    decal(
        b,
        crate::live::dirtworks::lettering("AGGREGATES", "GRANULATS"),
        house + vec3(0., -1.162, 4.491),
        vec2(8.151, 0.786),
        Quat::IDENTITY,
        YELLOW,
    );
    // The stair tower follows the right face above the transfer belt.
    for i in 0..5 {
        let y = i as f32 * 3.936;
        let dir = if i % 2 == 0 { 1. } else { -1. };
        let a = p + vec3(7.254, y + 0.231, -3.878 * dir);
        let c = p + vec3(7.254, y + 4.166, 3.878 * dir);
        for j in 0..17 {
            let step = a.lerp(c, j as f32 / 17.);
            b.fixtures.block(step.to_array(), [1.619, 0.166, 0.46], TIN);
        }
        for s in SIDES {
            let shift = Vec3::X * 0.743 * s;
            beam(&mut b.fixtures, a + shift, c + shift, 0.138, 0.213, DARK);
            railing(b, a + shift, c + shift);
        }
        b.fixtures
            .block((c - Vec3::X * 0.487).to_array(), [2.742, 0.258, 1.94], IRON);
        b.fixtures.block(
            (c - Vec3::Y * (y * 0.5 + 2.))
                .with_x(p.x + 7.974)
                .to_array(),
            [0.208, y + 4.224, 0.246],
            IRON,
        );
    }
    for s in SIDES {
        b.fixtures
            .post(p.x + s * 5.812, p.z, 19.941, 22.85, 0.067, TIN);
        b.lights
            .post(p.x + s * 5.812, p.z, 22.798, 23.094, 0.093, 0xff5f27);
    }
}

fn silo(b: &mut Block, x: f32, z: f32, index: usize) {
    let h = if index == 2 { 16.4 } else { 19.92 };
    let r = if index == 2 { 2.217 } else { 3.214 };
    trestle(b, vec3(x, 5.802, z), r * 1.31, r * 1.31, 2);
    let f = &mut b.fixtures;
    f.post(x, z, 5.49, h, r, if index == 1 { 0x8c9494 } else { CLAD });
    f.post(
        x,
        z,
        h - 3.58,
        h - 1.138,
        r + 0.023,
        if index == 2 { ORANGE } else { GREEN },
    );
    f.post(x, z, h - 1.03, h - 0.775, r + 0.033, YELLOW);
    f.post(x, z, 2.676, 5.684, r * 0.39, DARK);
    for j in 0..5 {
        let y = 3.11 + j as f32 * 0.475;
        f.post(x, z, y, y + 0.487, r * (0.47 + 0.098 * j as f32), IRON);
    }
    for y in [5.56, 8.72, 12.711, h] {
        f.post(x, z, y - 0.112, y + 0.089, r + 0.143, IRON);
    }
    f.post(x, z, h, h + 1.671, 0.942, DARK);
    for j in 0..12 {
        let at = |t: f32| vec3(x + r * 0.936 * t.sin(), h, z + r * 0.936 * t.cos());
        let p = at(j as f32 * TAU / 12.);
        let q = at((j + 1) as f32 * TAU / 12.);
        f.block(
            (p + Vec3::Y * 0.572).to_array(),
            [0.073, 1.153, 0.073],
            YELLOW,
        );
        for y in [h + 0.62, h + 1.105] {
            beam(f, p.with_y(y), q.with_y(y), 0.062, 0.062, YELLOW);
        }
    }
    for s in SIDES {
        f.post(x + r + 0.258, z + s * 0.341, 0.048, h + 1.162, 0.047, DARK);
        f.post(x - r - 0.315, z + s * 0.218, 0.149, h + 0.591, 0.114, TIN);
    }
    for j in 0..(h * 2.72) as i32 {
        let y = 0.21 + j as f32 / 2.72;
        f.block([x + r + 0.28, y, z], [0.106, 0.055, 0.717], YELLOW);
    }
    decal(
        b,
        &format!("0{}", index + 1),
        vec3(x, h - 2.399, z + r + 0.068),
        vec2(2.815, 1.738),
        Quat::IDENTITY,
        IVORY,
    );
}

fn dump(b: &mut Block, p: Vec3) {
    // The truck backs to the lip from +Z. Its rear tyres remain in front
    // of the wheel stops, and the bed projects into the dark opening.
    b.stone
        .block(p.with_y(0.429).to_array(), [7.842, 0.963, 5.54], 0x928677);
    b.fixtures
        .block(p.with_y(0.953).to_array(), [6.187, 0.144, 4.41], INK);
    for j in -7..=7 {
        let at = p + vec3(j as f32 * 0.374, 1.106, 0.);
        b.fixtures.block(at.to_array(), [0.129, 0.221, 4.298], IRON);
    }
    for s in SIDES {
        let wall = p + vec3(s * 3.477, 1.642, -0.446);
        b.stone
            .block(wall.to_array(), [0.738, 3.474, 6.898], 0x948a7e);
        let upper = wall.with_y(3.364);
        railing(b, upper - Vec3::Z * 3.31, upper + Vec3::Z * 3.31);
        b.fixtures.block(
            (wall + Vec3::Z * 3.505).to_array(),
            [0.611, 3.324, 0.158],
            YELLOW,
        );
        b.fixtures.block(
            (p + vec3(1.491 * s, 0.233, 2.976)).to_array(),
            [1.113, 0.482, 0.461],
            DARK,
        );
    }
    b.fixtures.block(
        (p + vec3(0., 2.042, -3.716)).to_array(),
        [7.688, 3.41, 1.074],
        ORANGE,
    );
    decal(
        b,
        crate::live::dirtworks::lettering("PRIMARY", "CONCASSEUR"),
        p + vec3(0., 3.096, -3.162),
        vec2(5.97, 0.83),
        Quat::IDENTITY,
        IVORY,
    );
}

fn feeder(b: &mut Block, p: Vec3) {
    let f = &mut b.fixtures;
    f.block(p.with_y(0.493).to_array(), [5.624, 1.138, 3.616], DARK);
    for j in 0..6 {
        let t = j as f32;
        f.block(
            p.with_y(1.124 + t * 0.344).to_array(),
            [3.94 + 0.51 * t, 0.402, 2.54 + 0.357 * t],
            if j == 5 { ORANGE } else { GREEN },
        );
    }
    f.block(p.with_y(3.059).to_array(), [5.976, 0.046, 3.986], INK);
    for s in SIDES {
        f.block(
            (p + vec3(3.452 * s, 1.617, 0.)).to_array(),
            [0.268, 3.414, 4.49],
            DARK,
        );
        for y in [0.62, 1.347, 2.049, 2.802] {
            f.block(
                (p + vec3(3.452 * s, y, 2.25)).to_array(),
                [0.267, 0.302, 0.128],
                YELLOW,
            );
        }
    }
}

fn flood(b: &mut Block, p: Vec3, lamps: &mut Vec<Vec3>) {
    let f = &mut b.fixtures;
    b.stone
        .block(p.with_y(0.494).to_array(), [1.28, 1.07, 1.281], 0xada498);
    f.post(p.x, p.z, 0.882, 2.619, 0.327, 0xdb9217);
    f.post(p.x, p.z, 2.156, 12.94, 0.176, TIN);
    f.block(p.with_y(12.482).to_array(), [3.274, 0.179, 0.189], INK);
    for j in -1..=1 {
        let at = p + vec3(j as f32 * 1.067, 12.521, 0.324);
        let rot = Quat::from_rotation_x(0.775);
        f.add(
            Cuboid::default().into(),
            at,
            vec3(0.984, 0.886, 0.37),
            rot,
            IRON,
        );
        b.lights.add(
            Cuboid::default().into(),
            at + rot * Vec3::Z * 0.2,
            vec3(0.866, 0.77, 0.071),
            rot,
            IVORY,
        );
    }
    lamps.push(p + vec3(0., 11.03, 2.541));
}
