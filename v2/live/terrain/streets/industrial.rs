//! Phoenix freight district. Everything is scenery, sharing the ordinary street
//! batches. Inside the first row the public street and both sight lines stay open.
use super::{beam_between as beam, lettering::sign, *};
mod handling;
use handling::{lift_truck, open, pallet, receiving};

const INK: u32 = 0x263846;
const GOLD: u32 = 0xe5a034;
const OXIDE: u32 = 0xaa4e29;
const ZINC: u32 = 0x899194;
const GLAZING: u32 = 0x334751;
const TILT_UP: u32 = 0xc3b9a5;
const CONTAINERS: [u32; 7] = [
    0x276079, 0xae4d31, 0x41665d, 0xbca786, 0x85453b, 0x394d65, 0xb37631,
];

// Base at the centre of a 40-foot container. Recesses on the broad faces are
// four-vertex strips. Only the actual casting, edge rails and door gear need depth.
fn cargo(b: &mut Block, base: Vec3, facing: f32, style: usize) {
    let yaw = Quat::from_rotation_y(facing);
    let p = |x, y, z| base + yaw * vec3(x, y, z);
    let rgb = CONTAINERS[style % CONTAINERS.len()];
    let shade = (rgb & 0xfefefe) / 2 + (rgb & 0xfcfcfc) / 4;
    let mut panel = |at: Vec3, size: Vec3, color| {
        b.walls.add(Cuboid::default().into(), at, size, yaw, color);
    };
    panel(p(0., 1.29, 0.), vec3(12.06, 2.54, 2.37), rgb);
    for s in [-1., 1.] {
        for h in [0.064, 2.516] {
            panel(p(0., h, s * 1.156), vec3(12.17, 0.124, 0.125), shade);
        }
        for end in [-6.02, 6.02] {
            panel(p(end, 1.29, s * 1.138), vec3(0.154, 2.58, 0.16), shade);
        }
        for i in [-0.69, -0.38, 0.38, 0.69] {
            b.fixtures.add(
                Cuboid::default().into(),
                p(s * 6.055, 1.275, i),
                vec3(0.061, 2.31, 0.048),
                yaw,
                ZINC,
            );
        }
        for i in [-0.5, 0.5] {
            b.fixtures.add(
                Cuboid::default().into(),
                p(s * 6.089, 1.04, i),
                vec3(0.026, 0.075, 0.49),
                yaw,
                STEEL,
            );
        }
    }
    // Face the detailed side into the lot, leaving the backs plain.
    for i in -17..=17 {
        b.fixtures.add(
            Rectangle::new(0.088, 2.32).into(),
            p(i as f32 * 0.333, 1.29, 1.198),
            Vec3::ONE,
            yaw,
            shade,
        );
    }
    for j in 0..3 {
        let at = p(-4.92 + j as f32 * 0.317, 1.8, 1.212);
        b.paint.add(
            Rectangle::new(0.178, 0.833).into(),
            at,
            Vec3::ONE,
            yaw * Quat::from_rotation_z(-0.43),
            if j == 0 { GOLD } else { IVORY },
        );
    }
}

fn railing(b: &mut Block, start: Vec3, end: Vec3, tint: u32) {
    for h in [0.54, 1.06] {
        let lift = Vec3::Y * h;
        beam(&mut b.fixtures, start + lift, end + lift, 0.056, tint);
    }
    let count = (start.distance(end) / 2.35).ceil() as i32;
    for i in 0..=count {
        let p = start.lerp(end, i as f32 / count as f32);
        b.fixtures
            .block((p + Vec3::Y * 0.53).to_array(), [0.067, 1.07, 0.067], tint);
    }
}

// Paired travelling portal frames, cross-travel trolley and four-part suspended
// spreader. The crane rails end inside the yard, well before the pedestrian walk.
fn gantry(b: &mut Block, x: f32, z: f32) {
    let paint = 0xd88022;
    let p = |dx, y, dz| vec3(x + dx, y, z + dz);
    for side in [-1., 1.] {
        let foot = 12.6 * side;
        b.fixtures
            .block([x + foot, 0.13, z], [0.226, 0.252, 15.95], STEEL);
        b.fixtures
            .block([x + foot, 0.945, z], [0.735, 0.59, 10.66], paint);
        for toward in [-1., 1.] {
            let end = toward * 4.55;
            for offset in [-0.465, 0.465] {
                let axle = p(foot, 0.521, end + offset);
                b.fixtures
                    .rod(axle - Vec3::X * 0.267, axle + Vec3::X * 0.267, 0.35, INK);
            }
            b.fixtures
                .block([x + foot, 0.745, z + end], [0.902, 0.53, 1.88], INK);
            beam(
                &mut b.fixtures,
                p(foot, 1.04, end),
                p(foot * 0.91, 9.94, toward * 1.23),
                0.772,
                paint,
            );
            beam(
                &mut b.fixtures,
                p(foot, 1.31, end),
                p(foot * 0.958, 5.46, 0.),
                0.192,
                OXIDE,
            );
            b.fixtures
                .block([x + foot, 1.397, z + end], [0.833, 0.285, 1.012], GOLD);
        }
        b.fixtures
            .block([x + foot * 0.914, 9.71, z], [1.07, 0.56, 4.21], OXIDE);
        let rail = z + side * 1.39;
        b.fixtures
            .block([x, 10.61, rail], [29.38, 1.34, 0.623], paint);
        for y in [9.97, 11.28] {
            b.fixtures
                .block([x, y, rail], [29.62, 0.135, 0.765], 0xb76723);
        }
        for k in -6..=6 {
            b.fixtures.block(
                [x + 2.4 * k as f32, 10.627, rail],
                [0.095, 1.245, 0.74],
                0xbd6521,
            );
        }
        b.fixtures
            .block([x + side * 14.17, 11.69, z], [0.734, 0.936, 3.9], INK);
        b.lights
            .block([x + side * 14.17, 12.316, z], [0.228, 0.337, 0.228], GOLD);
        b.lights.block(
            [x + side * 9.21, 9.829, z + 1.39],
            [1.302, 0.162, 0.37],
            IVORY,
        );
    }
    // A caged service walkway and outward-facing operator cab.
    b.fixtures
        .block([x, 10.01, z + 2.21], [28.08, 0.166, 1.044], STEEL);
    railing(b, p(-14., 10.089, 2.675), p(14., 10.089, 2.675), GOLD);
    b.fixtures
        .block([x - 11.5, 8.82, z + 2.274], [2.201, 2.16, 2.422], INK);
    b.windows
        .block([x - 11.5, 8.87, z + 2.368], [2.257, 1.36, 2.361], GLAZING);
    for dx in [-1.11, 0., 1.11] {
        b.fixtures
            .block([x - 11.5 + dx, 8.89, z + 3.56], [0.079, 1.47, 0.084], INK);
    }
    b.fixtures
        .block([x - 11.5, 7.836, z + 2.327], [2.49, 0.287, 2.529], paint);
    // The hoist is offset along the bridge. Lugs line up with the four corners.
    let lift = x + 3.1;
    b.fixtures
        .block([lift, 11.733, z], [8.84, 0.775, 3.946], INK);
    b.fixtures
        .block([lift, 12.607, z], [4.75, 1.09, 2.47], paint);
    for s in [-1., 1.] {
        for t in [-1., 1.] {
            beam(
                &mut b.fixtures,
                vec3(lift + s * 3.98, 11.45, z + t * 0.68),
                vec3(lift + s * 5.59, 6.07, z + t * 1.05),
                0.069,
                STEEL,
            );
        }
        b.fixtures
            .block([lift + s * 5.92, 5.936, z], [0.386, 0.46, 2.45], GOLD);
        b.fixtures
            .block([lift, 6.043, z + s * 1.029], [12.23, 0.287, 0.217], INK);
    }
    cargo(b, vec3(lift, 3.143, z), 0., 0);
    handling::hoist(b, lift, z);
    // Keep the aisle below the suspended load clear. The parked truck
    // is on the front picking apron behind the rail stops.
    lift_truck(b, vec3(x + 6.64, -0.021, z + 5.216), 1.);
    pallet(b, vec3(x + 2.071, -0.021, z + 5.438), 0xd0a263);
    pallet(b, vec3(x + 1.91, -0.021, z + 3.928), 0x9e7048);
    pallet(b, vec3(x + 3.286, -0.021, z + 3.86), 0xbaa782);
    cargo(b, p(-5.09, 0., 5.082), 0., 1);
    cargo(b, p(-5.09, 0., -5.082), 0., 3);
    cargo(b, p(-5.09, 2.58, -5.082), 0., 2);
    b.fixtures
        .block([x + 2., 10.64, z + 2.743], [7.42, 0.943, 0.099], INK);
    sign(b, "SONORA", p(2., 10.64, 2.821), 6.47, 0.63, IVORY);
}

fn dock(b: &mut Block, x: f32, face: f32, number: usize, trim: u32) {
    b.stone
        .block([x, 0.613, face + 0.283], [4.17, 1.163, 0.573], 0x8c897b);
    b.paint
        .block([x, 1.178, face + 0.568], [4.18, 0.127, 0.065], GOLD);
    if open(number) {
        receiving(b, x, face, number);
    } else {
        b.fixtures
            .block([x, 3.055, face + 0.099], [4.055, 3.87, 0.231], 0x252f35);
        let shutter = if number.is_multiple_of(4) {
            0x929fa6
        } else {
            0xbcbdb9
        };
        b.walls
            .block([x, 3.02, face + 0.224], [3.46, 3.55, 0.093], shutter);
        for k in 1..10 {
            b.fixtures.block(
                [x, 1.237 + k as f32 * 0.356, face + 0.271],
                [3.419, 0.022, 0.021],
                0x6e797c,
            );
        }
        b.fixtures
            .block([x, 3.193, face + 0.279], [3.445, 0.367, 0.056], trim);
        for offset in [-1.03, 0., 1.03] {
            let pane = if number.is_multiple_of(3) {
                &mut b.windows
            } else {
                &mut b.fixtures
            };
            pane.block(
                [x + offset, 3.193, face + 0.306],
                [0.883, 0.263, 0.036],
                GLAZING,
            );
        }
    }
    for s in [-1., 1.] {
        let col = x + s * 1.856;
        b.fixtures
            .block([col, 2.935, face + 0.32], [0.291, 3.734, 0.339], 0x303638);
        b.fixtures
            .block([col, 0.749, face + 0.632], [0.322, 0.746, 0.184], 0x221f1c);
        b.fixtures.post(col, face + 1.218, 0., 1.301, 0.118, GOLD);
        b.fixtures
            .post(col, face + 1.218, 0.912, 1.066, 0.123, STEEL);
        beam(
            &mut b.fixtures,
            vec3(col, 5.335, face + 0.159),
            vec3(col, 6.128, face + 1.52),
            0.131,
            trim,
        );
        b.paint.block(
            [x + s * 2.15, 0.149, face + 2.879],
            [0.104, 0.021, 3.84],
            0xe4ba66,
        );
    }
    b.fixtures
        .block([x, 5.57, face + 0.182], [1.36, 0.955, 0.217], INK);
    sign(
        b,
        &format!("{number:02}"),
        vec3(x, 5.569, face + 0.31),
        1.05,
        0.646,
        IVORY,
    );
    b.lights
        .block([x, 6.026, face + 1.094], [1.83, 0.061, 0.201], IVORY);
}

struct Hall {
    label: &'static str,
    bay: usize,
    count: usize,
    trim: u32,
}

fn warehouse(b: &mut Block, x: f32, rear: f32, width: f32, hall: Hall) {
    let Hall {
        label,
        bay,
        count,
        trim,
    } = hall;
    let face = rear - 4.86;
    let z = face - 5.86;
    let h = 8.53 + 0.67 * (bay % 4) as f32;
    let wall = if bay.is_multiple_of(2) {
        0xabb4b2
    } else {
        TILT_UP
    };
    b.stone.block(
        [x, 0.046, rear - 8.61],
        [width + 0.23, 0.18, 17.16],
        0xa19a8c,
    );
    let pitch = (width - 2.54) / count as f32;
    let first = x - width * 0.5 + 1.27 + 0.5 * pitch;
    // Make actual openings in the shell. One partition spans any run
    // of closed doors, so only the receiving bays need extra geometry.
    b.walls
        .block([x, (4.941 + h) * 0.5, z], [width, h - 4.941, 11.72], wall);
    b.walls
        .block([x, 3.072, face - 11.557], [width, 3.789, 0.323], 0x343237);
    let mut start = x - width * 0.5;
    for j in 0..count {
        if open(bay + j) {
            let center = first + pitch * j as f32;
            let end = center - 1.847;
            b.walls.block(
                [(start + end) * 0.5, 3.072, z],
                [end - start, 3.752, 11.72],
                wall,
            );
            start = center + 1.847;
        }
    }
    let end = x + width * 0.5;
    b.walls.block(
        [(start + end) * 0.5, 3.072, z],
        [end - start, 3.752, 11.72],
        wall,
    );
    b.stone
        .block([x, 0.601, z], [width + 0.104, 1.202, 11.878], 0xa29a85);
    super::roof(b, x, z, width, 11.72, h, 0x777a76);
    let ribs = (width / 0.445).floor() as i32;
    for k in 1..ribs {
        let u = x - width * 0.5 + width * k as f32 / ribs as f32;
        let j = ((u - first) / pitch).round().clamp(0., count as f32 - 1.) as usize;
        let bottom = if open(bay + j) && (u - first - pitch * j as f32).abs() < 1.93 {
            4.931
        } else {
            1.4
        };
        b.fixtures.add(
            Rectangle::new(0.084, h - bottom).into(),
            vec3(u, (h + bottom) * 0.5, face + 0.023),
            Vec3::ONE,
            Quat::IDENTITY,
            0x828889,
        );
    }
    for end in [-1., 1.] {
        // The outer ends of a main row directly border a through road.
        if x.abs() < 1. || x * end < 0. {
            handling::endwall(b, x + end * width * 0.5, z, h, trim, end);
        }
        let u = x + end * (width - 0.37) * 0.5;
        b.fixtures
            .block([u, h * 0.5, face + 0.09], [0.34, h, 0.21], trim);
        b.fixtures
            .post(u, face + 0.264, 0.093, h + 0.09, 0.098, ZINC);
        b.fixtures
            .block([u, 3.73, face + 0.386], [0.083, 7.52, 0.108], 0x525b5c);
    }
    b.fixtures
        .block([x, h - 0.274, face + 0.092], [width, 0.561, 0.221], trim);
    b.fixtures
        .block([x, 6.214, face + 0.894], [width - 0.77, 0.182, 1.819], trim);
    b.paint
        .block([x, 6.214, face + 1.794], [width - 0.72, 0.134, 0.048], GOLD);
    for j in 0..count {
        let u = x - width * 0.5 + 1.27 + pitch * (j as f32 + 0.5);
        dock(b, u, face, bay + j, trim);
        let pane = if (j + bay) % 5 <= 1 {
            &mut b.windows
        } else {
            &mut b.fixtures
        };
        pane.block(
            [u, 7.061, face + 0.052],
            [pitch - 0.21, 0.923, 0.067],
            GLAZING,
        );
        for offset in [-1., 0., 1.] {
            b.fixtures.block(
                [u + offset * pitch * 0.247, 7.061, face + 0.102],
                [0.089, 0.969, 0.082],
                ZINC,
            );
        }
    }
    // A high sign band and short rooftop duct run distinguish the tenants.
    let sign_x = x - width * 0.119;
    let sign_y = h - 0.751;
    let span = (width * 0.61).min(20.1);
    b.fixtures
        .block([sign_x, sign_y, face + 0.174], [span, 1.62, 0.324], trim);
    sign(
        b,
        label,
        vec3(sign_x, sign_y, face + 0.367),
        span - 1.84,
        1.061,
        IVORY,
    );
    let u = x - width * 0.313;
    b.fixtures
        .block([u, h + 0.618, z + 1.97], [3.55, 1.21, 2.64], ZINC);
    b.fixtures
        .block([u, h + 1.253, z + 1.97], [3.68, 0.104, 2.78], TILT_UP);
    for k in 0..5 {
        b.fixtures.block(
            [u, h + 0.32 + 0.167 * k as f32, z + 3.313],
            [3.18, 0.103, 0.074],
            STEEL,
        );
    }
    b.fixtures.block(
        [u + 3.811, h + 0.514, z + 1.97],
        [4.24, 0.591, 0.98],
        0xb1b2ad,
    );
    b.fixtures
        .block([u + 5.731, h + 0.291, z + 1.97], [0.81, 0.628, 0.984], ZINC);
}

fn stack(b: &mut Block, x: f32, z: f32, tint: usize) {
    for row in 0..4 {
        for col in 0..2 {
            let n = (row + 2 * col + tint) % 3;
            let base = vec3(
                x + (col as f32 - 0.5) * 12.61,
                0.,
                z + row as f32 * 2.97 - 4.455,
            );
            for level in 0..=n {
                cargo(
                    b,
                    base + Vec3::Y * 2.58 * level as f32,
                    0.,
                    tint + row + col * 4 + level * 2,
                );
            }
        }
    }
}

pub(super) fn frontage(b: &mut Block, w: f32, rear: f32, opposite: bool) {
    // Keep the two gaps at ±(w+8.35) open. The local +Z side faces the
    // station regardless of which end is being constructed.
    let edge = w + 3.64;
    if opposite {
        stack(b, -edge + 14., rear - 10.19, 5);
        warehouse(
            b,
            0.,
            rear,
            59.1,
            Hall {
                label: "COPPER STATE",
                bay: 20,
                count: 9,
                trim: 0x79503b,
            },
        );
        silos(b, edge - 16., rear - 10., 10.63, true);
    } else {
        let west = edge - 12.98;
        warehouse(
            b,
            -edge + west * 0.5,
            rear,
            west,
            Hall {
                label: "MESA FREIGHT",
                bay: 1,
                count: 8,
                trim: 0x29495b,
            },
        );
        gantry(b, 5., rear - 8.69);
        let east = edge - 23.;
        warehouse(
            b,
            edge - east * 0.5,
            rear,
            east,
            Hall {
                label: "COLD STORAGE",
                bay: 10,
                count: 6,
                trim: 0x42716d,
            },
        );
    }
    let corner = w + 33.46;
    let s = if opposite { -1. } else { 1. };
    stack(b, s * corner, rear - 10.12, if opposite { 3 } else { 1 });
    let hall = if opposite {
        Hall {
            label: "PACIFIC",
            bay: 32,
            count: 4,
            trim: INK,
        }
    } else {
        Hall {
            label: "TRANSIT",
            bay: 16,
            count: 4,
            trim: OXIDE,
        }
    };
    warehouse(b, -s * corner, rear, 26.78, hall);
}

// Aggregate bins with an elevated feed line. A transfer bridge carries the pipe
// and both handrails, with the ladder and service deck at the drive end.
fn silos(b: &mut Block, x: f32, z: f32, h: f32, near: bool) {
    b.stone.block([x, 0.192, z], [23.8, 0.41, 9.91], 0x958b7d);
    for i in -1..=1 {
        let u = x + i as f32 * 7.08;
        for (y, depth, radius, tint) in [
            (0.29, h - 0.29, 3.17, 0xbcbbb0),
            (0.6, 0.337, 3.249, STEEL),
            (h * 0.51, 0.128, 3.192, ZINC),
            (h - 2.06, 0.688, 3.194, OXIDE),
            (h - 1.18, 0.268, 3.193, INK),
            (h - 0.26, 0.361, 3.269, ZINC),
            (h, 1.04, 0.76, STEEL),
        ] {
            let shape = Cylinder::new(radius, depth)
                .mesh()
                .resolution(if near { 28 } else { 12 })
                .build();
            b.fixtures.add(
                shape,
                vec3(u, y + depth * 0.5, z),
                Vec3::ONE,
                Quat::IDENTITY,
                tint,
            );
        }
        if !near {
            continue;
        }
        b.fixtures
            .post(u - 1.64, z + 2.911, 0.3, h + 0.3, 0.131, ZINC);
        b.fixtures
            .block([u, h * 0.492, z + 3.201], [2.05, 1.347, 0.219], INK);
        sign(
            b,
            &format!("A{}", i + 2),
            vec3(u, h * 0.492, z + 3.352),
            1.58,
            0.793,
            IVORY,
        );
        beam(
            &mut b.fixtures,
            vec3(u, h + 0.459, z),
            vec3(u, h + 0.459, z + 2.),
            0.27,
            STEEL,
        );
    }
    b.fixtures.post(x - 9.83, z, 0.38, h + 0.91, 0.964, INK);
    b.lights.post(x - 9.84, z, h + 0.9, h + 1.31, 0.136, GOLD);
    b.fixtures.rod(
        vec3(x - 9.83, h + 0.773, z),
        vec3(x + 8.29, h + 0.773, z),
        0.269,
        ZINC,
    );
    if !near {
        return;
    }
    b.fixtures
        .block([x, h + 0.137, z + 2.25], [20.66, 0.25, 1.447], STEEL);
    railing(
        b,
        vec3(x - 10.3, h + 0.256, z + 2.94),
        vec3(x + 10.3, h + 0.256, z + 2.94),
        GOLD,
    );
    for offset in [-0.315, 0.315] {
        b.fixtures
            .post(x + 10.08 + offset, z + 3.08, 0.24, h + 1.31, 0.053, GOLD);
    }
    for j in 1..=(h / 0.437) as i32 {
        b.fixtures.block(
            [x + 10.08, j as f32 * 0.437, z + 3.08],
            [0.64, 0.053, 0.059],
            ZINC,
        );
    }
}

// Gravel islands at the street edge of the yards. Low, pale agaves and the
// staggered forks of a saguaro leave gaps for views of the boxes behind them.
fn median(b: &mut Block, x: f32, z: f32, parcel: usize) {
    b.stone.block([x, 0.104, z], [3.89, 0.265, 9.34], 0xb6a280);
    b.walls.block([x, 0.237, z], [3.58, 0.04, 9.03], 0x9a6749);
    let start = vec3(x, 0.252, z);
    for i in 0..5 {
        let t = i as f32 * 2.4 + parcel as f32;
        let center = start + vec3(t.cos() * 0.89, 0., (i as f32 - 2.) * 1.77);
        for j in 0..18 {
            let a = t + j as f32 * 2.4;
            let r = j as f32 / 18.;
            b.foliage.blade(
                center,
                a,
                0.18 + r * 1.13,
                0.76 - r * 0.31,
                0.136,
                [0x697957, 0x8d996f, 0x698573][j % 3],
            );
        }
    }
    let h = 3.22 + parcel as f32 * 0.328;
    let green = 0x465f40;
    let root = start
        + vec3(
            -0.19,
            0.,
            if parcel.is_multiple_of(2) {
                1.64
            } else {
                -1.64
            },
        );
    let cap = |b: &mut Block, p: Vec3, r: f32| {
        b.walls.add(
            Sphere::new(r).mesh().uv(10, 6),
            p,
            Vec3::ONE,
            Quat::IDENTITY,
            green,
        );
    };
    b.walls.rod(root, root + Vec3::Y * h, 0.209, green);
    cap(b, root + Vec3::Y * h, 0.209);
    for s in [-1., 1.] {
        let p = root + Vec3::Y * (h * 0.5 + s * 0.37);
        let dir = vec3(s * 0.82, 0., 0.34).normalize();
        let end = p + dir * 0.621 + Vec3::Y * (1.16 - s * 0.189);
        let bend = p + dir * 0.491;
        b.walls.rod(p, bend, 0.146, green);
        cap(b, bend, 0.146);
        let elbow = p + dir * 0.621 + Vec3::Y * 0.198;
        b.walls.rod(bend, elbow, 0.146, green);
        b.walls.rod(elbow, end, 0.146, green);
        cap(b, end, 0.146);
    }
}

fn yard(b: &mut Block, x: f32, z: f32, side: f32, parcel: usize) {
    // A marshalling lane separates two lines of full-length boxes. Nothing
    // here exceeds the height of a street light, even at the flanks.
    median(
        b,
        x - side * 11.62,
        z + if parcel.is_multiple_of(2) {
            -9.84
        } else {
            9.84
        },
        parcel,
    );
    let yaw = -side * std::f32::consts::FRAC_PI_2;
    for k in 0..4 {
        let u = x + side * (k as f32 * 3.87 - 5.85);
        for s in [-1., 1.] {
            let v = z + 8.04 * s;
            if (k + parcel) % 4 == usize::from(s > 0.) {
                if s < 0. && parcel.is_multiple_of(2) {
                    lift_truck(b, vec3(u, -0.021, v + 3.416), side);
                }
                continue;
            }
            cargo(b, vec3(u, 0., v), yaw, k + parcel + usize::from(s < 0.) * 4);
            for edge in [-1., 1.] {
                b.paint.block(
                    [u + edge * 1.59, 0.002, v],
                    [0.128, 0.014, 12.764],
                    0xd4b477,
                );
            }
            b.fixtures
                .block([u, 0.145, v + s * 6.491], [2.897, 0.288, 0.328], GOLD);
        }
    }
    // Long cantilever luminaires on a concrete barrier protect the turning lane.
    let edge = x + side * 10.21;
    for i in -2..=2 {
        b.stone.block(
            [edge, 0.418, z + i as f32 * 6.41],
            [0.558, 0.861, 6.312],
            0xa39c89,
        );
        b.paint.block(
            [edge - side * 0.282, 0.613, z + i as f32 * 6.41],
            [0.042, 0.121, 1.617],
            GOLD,
        );
    }
    for s in [-1., 1.] {
        let v = z + s * 10.48;
        b.fixtures.post(edge, v, 0.758, 4.384, 0.09, STEEL);
        b.fixtures
            .block([edge - side * 0.81, 4.408, v], [1.742, 0.122, 0.113], STEEL);
        b.fixtures
            .block([edge - side * 1.56, 4.366, v], [0.439, 0.224, 1.406], INK);
        b.lights
            .block([edge - side * 1.56, 4.255, v], [0.346, 0.086, 1.26], IVORY);
    }
}

// Second row of tilt-up sheds. Each wall has just one clerestory ribbon,
// broken by a few columns. Keep rooftop plant well below the low orbit.
fn shed(b: &mut Block, center: Vec3, size: Vec3, along_x: bool, trim: u32) {
    let w = if along_x { size.x } else { size.z };
    let h = size.y;
    let axis = if along_x { Vec3::Z } else { Vec3::X };
    let normal = -axis * axis.dot(center).signum();
    let u = normal.cross(Vec3::Y);
    let span = axis.dot(size);
    let face = center + normal * (span * 0.5 + 0.047);
    let dims = |length, height, depth| {
        if along_x {
            [length, height, depth]
        } else {
            [depth, height, length]
        }
    };
    b.walls.block(
        (center + Vec3::Y * h * 0.5).to_array(),
        size.to_array(),
        0xaa9e90,
    );
    b.fixtures.block(
        (center + Vec3::Y * h).to_array(),
        dims(w + 0.34, 0.693, span + 0.34),
        trim,
    );
    b.windows.block(
        (face + Vec3::Y * (h - 1.641)).to_array(),
        dims(w - 1.121, 0.98, 0.076),
        GLAZING,
    );
    let segments = (w / 5.).floor() as i32;
    for i in 0..segments {
        let delta = w * ((i as f32 + 0.5) / segments as f32 - 0.5);
        let base = face + u * delta;
        b.fixtures.block(
            (base + Vec3::Y * 0.5 * h).to_array(),
            dims(0.379, h, 0.263),
            trim,
        );
        if i > 0 && i % 3 != 1 {
            let p = base - u * (0.5 * w / segments as f32);
            b.walls.block(
                (p + Vec3::Y * 2.311).to_array(),
                dims(3.947, 4.48, 0.166),
                trim,
            );
            b.walls.block(
                (p + normal * 0.137 + Vec3::Y * 2.177).to_array(),
                dims(3.434, 4.176, 0.132),
                0x828a8c,
            );
            for h in [1.165, 2.416, 3.667] {
                b.fixtures.block(
                    (p + normal * 0.213 + Vec3::Y * h).to_array(),
                    dims(3.426, 0.064, 0.061),
                    STEEL,
                );
            }
            b.walls.block(
                (p + Vec3::Y * 4.497).to_array(),
                dims(4.55, 0.158, 1.725),
                0x646462,
            );
        }
        if i % 3 == 0 {
            let root = center + u * delta;
            b.fixtures.block(
                (root + Vec3::Y * (h + 0.751)).to_array(),
                dims(3.261, 1.072, 4.027),
                ZINC,
            );
            b.fixtures.block(
                (root + Vec3::Y * (h + 1.369)).to_array(),
                dims(3.543, 0.203, 4.37),
                STEEL,
            );
        }
    }
}

pub(super) fn district(b: &mut Block, w: f32, d: f32, road: f32) {
    for s in [-1., 1.] {
        let parcel = usize::from(s > 0.) * 2;
        for (i, (start, end)) in [(-d - 8., road - 5.), (road + 5., d + 4.)]
            .into_iter()
            .enumerate()
        {
            if end - start >= 33. {
                yard(b, s * (w + 33.94), (start + end) * 0.5, s, parcel + i);
            }
        }
        // Forecourt frontage rows extend as far as w + 47. The distant sheds
        // never close either of the two streets through this block.
        let x = s * (w + 64.);
        for (i, (start, end)) in [
            (-d - 45., road - 6.),
            (road + 6., d + 3.),
            (d + 14., d + 45.),
        ]
        .into_iter()
        .enumerate()
        {
            let width = end - start;
            if width > 10. {
                shed(
                    b,
                    vec3(x, 0., (start + end) * 0.5),
                    vec3(17., 7.22 + 1.02 * i as f32, width - 2.),
                    false,
                    [INK, OXIDE, 0x4c6366][i],
                );
            }
        }
        let z = s * (d + 65.);
        for (i, offset) in [-0.505, 0.507].into_iter().enumerate() {
            let h = if i == parcel / 2 { 9.27 } else { 7.14 };
            shed(
                b,
                vec3(offset * w, 0., z),
                vec3(w - 3., h, 18.),
                true,
                if i == 0 { 0x485959 } else { OXIDE },
            );
        }
        for side in [-1., 1.] {
            shed(
                b,
                vec3(side * (w + 38.), 0., z),
                vec3(46., 8.6, 22.),
                true,
                0x5a5b59,
            );
        }
    }
}

pub(super) fn skyline(b: &mut Block, w: f32, d: f32) {
    // Sparse stacks, a transfer bridge and vessel banks remain legible above
    // the roofs even at dusk. No tall structure in the foreground camera arc.
    for s in [-1., 1.] {
        let z = s * (d + 111.);
        let x = s * w * 0.54;
        silos(b, x, z, 18.8, false);
        silos(b, -x * 0.58, z, 15.7, false);
        let start = vec3(x, 19.54, z);
        let end = vec3(-x * 0.58, 16.49, z);
        beam(&mut b.fixtures, start, end, 1.335, STEEL);
        beam(
            &mut b.fixtures,
            start + Vec3::Y * 0.612,
            end + Vec3::Y * 0.612,
            0.597,
            OXIDE,
        );
        for t in [0.279, 0.578, 0.739] {
            let top = start.lerp(end, t);
            for edge in [-1., 1.] {
                beam(
                    &mut b.fixtures,
                    vec3(top.x, 0., top.z + edge * 2.941),
                    top,
                    0.613,
                    STEEL,
                );
            }
        }
        let u = s * (w + 106.);
        for offset in [-1., 1.] {
            silos(b, u, offset * (d + 16.), 15.21 + offset * 2.19, false);
        }
        for (i, h) in [17.2, 21.2, 19.1].into_iter().enumerate() {
            let v = -d - 24. - i as f32 * 5.6;
            b.fixtures.post(u, v, 0., h, 1.62, 0x978578);
            for y in [h - 4.1, h - 1.4] {
                b.fixtures.post(u, v, y, y + 1.43, 1.67, OXIDE);
            }
            b.fixtures.post(u, v, h - 0.6, h + 0.3, 1.736, STEEL);
            b.lights.post(u, v, h + 0.289, h + 0.673, 0.149, GOLD);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bounds(block: &Block, fits: impl Fn(Vec3) -> bool) {
        for batch in [
            &block.walls,
            &block.stone,
            &block.windows,
            &block.lights,
            &block.fixtures,
            &block.paint,
        ] {
            if let Some(mesh) = &batch.0 {
                let positions = mesh
                    .attribute(Mesh::ATTRIBUTE_POSITION)
                    .unwrap()
                    .as_float3()
                    .unwrap();
                for &point in positions {
                    assert!(
                        fits(Vec3::from_array(point)),
                        "outside freight parcel: {point:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn central_fleet_keeps_street_and_camera_clearances() {
        // Half extents for 03_central_fleet_plaza.tmx; tile 10 of 21 is the entry.
        let (w, d, road) = (60., 42., -2.);
        for opposite in [false, true] {
            let mut row = Block::default();
            let rear = -d - if opposite { 20.7 } else { 8. };
            frontage(&mut row, w, rear, opposite);
            bounds(&row, |p| {
                p.z <= rear
                    && p.z >= rear - 17.5
                    && p.y < 16.
                    && (p.x.abs() - w - 8.35).abs() > 4.35
            });
        }
        let mut district_mesh = Block::default();
        district(&mut district_mesh, w, d, road);
        bounds(&district_mesh, |p| {
            let x = p.x.abs() - w;
            (x > 19.5 || p.z.abs() > d + 50.)
                && (p.z - road).abs() >= 5.
                && (p.z - d - 8.35).abs() > 4.35
                && (x - 8.35).abs() > 4.35
                && (x > 50. || p.z.abs() > d + 50. || p.y < 5.)
        });
        let mut horizon = Block::default();
        skyline(&mut horizon, w, d);
        bounds(&horizon, |p| {
            let setback = (p.x.abs() - w).max(p.z.abs() - d);
            p.y < setback * 0.217
        });
    }
}
