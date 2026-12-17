//! Two working frontages on every purchase. The porch signs slope toward
//! the orbit camera, while the rooms stay visible through the shop glass.
use super::*;
use std::f32::consts::FRAC_PI_2;

mod roofs;

const IRON: u32 = 0x1c3035;
const OAK: u32 = 0xa36b3b;

struct House {
    kind: TileContent,
    x: f32,
    z: f32,
    w: f32,
    d: f32,
    bays: i32,
    trim: u32,
    accent: u32,
    title: &'static str,
}

pub(in super::super) fn amenity(b: &mut Block, p: Vec3, kind: TileContent) {
    let (sx, sz) = kind.structure_size().unwrap().dimensions();
    let (w, d) = (sx as f32 * 4., sz as f32 * 4.);
    let (x, z) = (p.x + w * 0.5 - 2., p.z - d * 0.5 + 2.);
    let (trim, accent, title) = match kind {
        AmenityWifiRestrooms => (0x12549c, 0x71cbdb, "WI-FI + RESTROOMS"),
        AmenityRestaurant => (0xaf291c, 0xffb54f, "RESTAURANT"),
        AmenityLoungeSnacks => (0x085e48, 0xd5af75, "LOUNGE + SNACKS"),
        AmenityDriverRestLounge => (0x754126, 0xffba60, "DRIVER REST"),
        _ => unreachable!("amenity anchor"),
    };
    b.stone
        .block([x, 0.041, z], [w - 0.061, 0.106, d - 0.061], 0xb1a896);
    let walls = kilowatt_tycoon::helpers::amenity::wall_size_m((sx, sz));
    let house = House {
        kind,
        x,
        z,
        w: walls.x,
        d: walls.y,
        bays: sx * 2 - 1,
        trim,
        accent,
        title,
    };
    house.shell(b);
    roofs::build(&house, b);
    for s in [-1., 1.] {
        house.porch(b, s);
        house.front(b, s);
    }
}

impl House {
    fn shell(&self, b: &mut Block) {
        let &Self {
            x,
            z,
            w,
            d,
            trim,
            title,
            ..
        } = self;
        let wall = match self.kind {
            AmenityRestaurant => 0xb56c4a,
            AmenityWifiRestrooms => 0xf4ebdc,
            _ => 0xd6b384,
        };
        // Leave a 1.72 m deep furnished reveal at each entrance.
        b.walls
            .block([x, 1.605, z], [w - 0.19, 3.187, d - 3.44], 0x734934);
        b.walls.block([x, 3.438, z], [w, 0.975, d], wall);
        b.fixtures
            .block([x, 3.839, z], [w + 0.21, 0.711, d + 0.188], trim);
        for s in [-1., 1.] {
            let u = x + s * (w * 0.5 - 0.159);
            let side = [u, 1.521, z];
            let size = [0.341, 2.983, d + 0.122];
            match self.kind {
                AmenityWifiRestrooms => b.walls.block(side, size, 0xc6dee0),
                AmenityDriverRestLounge => b.walls.block(side, size, OAK),
                _ => b.brick.block(side, size, wall),
            }
            let edge = u + s * 0.198;
            b.fixtures.block(
                [edge, crate::live::mm(318), z],
                [0.103, 0.441, d + 0.132],
                IRON,
            );
            label(
                &mut b.windows,
                title,
                vec3(edge + s * 0.087, 3.816, z),
                vec2(d - 0.659, 0.459),
                Quat::from_rotation_y(s * FRAC_PI_2),
            );
            // A band of clerestories or louvred screens along the ends.
            let n = (d * 0.57) as i32;
            let step = (d - 0.891) / n as f32;
            for i in 0..n {
                let v = z + (i as f32 - (n - 1) as f32 * 0.5) * step;
                let (h, y) = if self.kind == AmenityWifiRestrooms {
                    (0.536, 2.32)
                } else {
                    (1.522, 1.83)
                };
                b.fixtures
                    .block([edge, y, v], [0.094, h + 0.149, step - 0.192], IRON);
                b.windows
                    .block([edge + 0.054 * s, y, v], [0.028, h, step - 0.343], 0x34464b);
                b.glass
                    .block([edge + 0.079 * s, y, v], [0.012, h, step - 0.341], 0xd6e3eb);
                if self.kind == AmenityDriverRestLounge {
                    for k in -3..=3 {
                        b.walls.block(
                            [edge + 0.126 * s, y + k as f32 * 0.216, v],
                            [0.124, 0.111, step - 0.167],
                            OAK,
                        );
                    }
                } else {
                    b.fixtures
                        .block([edge + 0.107 * s, y, v], [0.089, h + 0.067, 0.067], IRON);
                }
            }
            let t = x + s * (w * 0.5 - 0.266);
            b.fixtures
                .post(t, z + d * 0.5 + 0.143, 0.094, 3.081, 0.074, STEEL);
            b.fixtures
                .post(t, z - d * 0.5 - 0.143, 0.094, 3.081, 0.074, STEEL);
        }
    }

    fn porch(&self, b: &mut Block, s: f32) {
        let &Self {
            x,
            z,
            w,
            d,
            trim,
            title,
            accent,
            ..
        } = self;
        let face = z + s * d * 0.5;
        let y = 3.692;
        let q = facing(s) * Quat::from_rotation_x(-0.962);
        let mid = vec3(x, y, face + s * 0.912);
        let at = |u, v, h| mid + q * vec3(u, v, h);
        let awning = w + 0.514;
        // Keep the entrance's service light below the eave at y = 2.896.
        panel(&mut b.fixtures, mid, vec3(awning, 2.057, 0.161), q, trim);
        for v in [-0.956, 0.956] {
            panel(
                &mut b.paint,
                at(0., v, 0.082),
                vec3(awning + 0.019, 0.096, 0.043),
                q,
                accent,
            );
        }
        label(
            &mut b.windows,
            title,
            at(0., 0., 0.099),
            vec2(w * 0.839, 1.003),
            q,
        );
        let lip = face + s * 1.739;
        b.fixtures
            .block([x, 3.031, lip], [awning, 0.234, 0.144], trim);
        b.lights
            .block([x, 2.912, lip], [awning - 0.097, 0.039, 0.113], IVORY);
        // Fabric valance, timber brackets or slim aluminium columns.
        if self.kind == AmenityRestaurant {
            let n = (awning * 2.) as i32;
            for k in 0..n {
                let u = x + awning * ((k as f32 + 0.5) / n as f32 - 0.5);
                b.walls.block(
                    [u, 2.941, lip + s * 0.083],
                    [awning / n as f32, 0.283, 0.047],
                    if k % 2 == 0 { IVORY } else { trim },
                );
            }
        }
        for t in [-1., 1.] {
            let u = x + t * (w * 0.5 - 0.066);
            let p = vec3(u, 3.01, lip);
            b.fixtures.rod(p, vec3(u, 3.627, face), 0.046, STEEL);
            b.fixtures.rod(p, vec3(u, 3.022, face), 0.061, STEEL);
            if self.kind == AmenityLoungeSnacks || self.kind == AmenityDriverRestLounge {
                b.walls.block([u, 1.561, lip], [0.176, 2.987, 0.173], OAK);
                b.fixtures
                    .block([u, 0.217, lip], [0.224, 0.333, 0.214], IRON);
                b.walls
                    .rod(vec3(u, 2.297, lip), p - Vec3::X * t * 0.752, 0.073, OAK);
            }
        }
    }

    fn front(&self, b: &mut Block, s: f32) {
        let &Self {
            x,
            z,
            w,
            d,
            bays,
            trim,
            kind,
            ..
        } = self;
        let face = z + s * d * 0.5;
        let step = (w - 0.518) / bays as f32;
        let n = bays / 2;
        b.windows.block(
            [x, 1.543, face - 1.711 * s],
            [w - 0.61, 2.94, 0.045],
            0xaa7a54,
        );
        b.fixtures.block([x, 2.965, face], [w, 0.147, 0.198], IRON);
        for i in -n..=n {
            let u = x + i as f32 * step;
            let reveal = vec3(u, 0., face);
            b.fixtures
                .block([u - step * 0.5, 1.529, face], [0.074, 2.91, 0.106], IRON);
            b.fixtures
                .block([u, 2.401, face], [step, 0.065, 0.107], IRON);
            if i == 0 {
                entry(b, reveal, s, step, trim);
                continue;
            }
            let privacy = kind == AmenityWifiRestrooms;
            let sill = if privacy { 1.989 } else { 0.409 };
            b.walls.block(
                [u, sill * 0.5, face - 0.051 * s],
                [step - 0.051, sill, 0.152],
                if privacy { 0xe2ded1 } else { trim },
            );
            b.stone.block([u, sill, face], [step, 0.11, 0.258], STONE);
            b.glass.block(
                [u, (2.956 + sill) * 0.5, face],
                [step - 0.034, 2.956 - sill, 0.014],
                0xc8e3ec,
            );
            if privacy {
                b.windows
                    .block([u, 2.421, face - 0.071 * s], [step, 0.913, 0.062], 0x536974);
                if i.abs() == 1 {
                    b.fixtures
                        .block([u, 1.326, face + 0.038 * s], [0.853, 0.536, 0.065], trim);
                    label(
                        &mut b.windows,
                        "WC",
                        reveal + vec3(0., 1.32, 0.091 * s),
                        vec2(0.635, 0.399),
                        facing(s),
                    );
                }
            } else if kind == AmenityDriverRestLounge {
                recliner(b, reveal, s, step);
            } else if kind == AmenityLoungeSnacks && i.abs() == n {
                counter(b, reveal, s, step);
            } else {
                seating(b, reveal, s, kind);
            }
        }
        b.fixtures.block(
            [x + w * 0.5 - 0.259, 1.529, face],
            [0.074, 2.91, 0.106],
            IRON,
        );
        for t in [-1., 1.] {
            let u = x + t * (w * 0.5 - 0.971);
            planter(b, u, 0.094, face + s * 0.584);
            let u = x + t * (w * 0.5 - 2.931);
            if kind == AmenityLoungeSnacks {
                table(b, u, 0.094, face + s * 1.028);
            } else if kind == AmenityRestaurant {
                menu_board(b, x + t * 1.699, face + s * 0.959, s);
            } else {
                bench(b, u, face + s * 0.629, s);
            }
        }
    }
}

fn entry(b: &mut Block, at: Vec3, s: f32, w: f32, trim: u32) {
    let Vec3 { x, z, .. } = at;
    b.glass
        .block([x, 1.521, z], [w - 0.074, 2.858, 0.016], 0xbfddec);
    b.fixtures.block([x, 1.527, z], [0.059, 2.886, 0.104], IRON);
    b.fixtures.block([x, 0.219, z], [w, 0.245, 0.101], trim);
    b.paint
        .block([x, 1.311, z + 0.032 * s], [w - 0.06, 0.062, 0.039], IVORY);
    b.walls.block(
        [x, 1.451, z - 1.671 * s],
        [w - 0.102, 2.703, 0.105],
        0x47382d,
    );
    b.walls
        .block([x, 0.105, z + 0.571 * s], [w + 0.3, 0.03, 0.966], 0x373a36);
    for t in [-1., 1.] {
        b.fixtures
            .post(x + 0.123 * t, z + s * 0.099, 0.963, 1.544, 0.024, IVORY);
        for y in [0.99, 1.521] {
            b.fixtures.block(
                [x + 0.123 * t, y, z + s * 0.058],
                [0.047, 0.048, 0.092],
                IVORY,
            );
        }
    }
}

fn seating(b: &mut Block, at: Vec3, s: f32, kind: TileContent) {
    let Vec3 { x, z, .. } = at;
    let v = z - s * 0.862;
    let leather = match kind {
        AmenityRestaurant => 0xa73526,
        _ => 0x29735a,
    };
    for t in [-1., 1.] {
        let u = x + t * 0.659;
        b.walls.block([u, 0.298, v], [0.479, 0.39, 0.934], IRON);
        b.walls.block([u, 0.537, v], [0.536, 0.164, 1.084], leather);
        b.walls
            .block([u + t * 0.191, 0.806, v], [0.123, 0.741, 1.079], leather);
        b.walls
            .block([u + t * 0.194, 1.091, v], [0.135, 0.037, 1.081], 0xdfb67a);
    }
    b.fixtures.post(x, v, 0.094, 0.854, 0.071, IRON);
    b.walls.block([x, 0.852, v], [0.672, 0.076, 0.967], OAK);
    b.fixtures.post(x, v, 2.354, 2.98, 0.014, IRON);
    b.fixtures.post(x, v, 2.267, 2.371, 0.138, IRON);
    b.lights.post(x, v, 2.19, 2.27, 0.117, IVORY);
    for t in [-1., 1.] {
        // Small place settings in the diner, mugs in the café.
        if kind == AmenityRestaurant {
            b.fixtures.post(x + t * 0.154, v, 0.89, 0.919, 0.141, IVORY);
        } else {
            b.fixtures.post(x + t * 0.182, v, 0.89, 1.011, 0.062, IVORY);
            b.paint.post(x + t * 0.182, v, 1.01, 1.018, 0.053, 0x432519);
        }
    }
}

fn recliner(b: &mut Block, at: Vec3, s: f32, step: f32) {
    let Vec3 { x, z, .. } = at;
    let v = z - 0.882 * s;
    let fabric = 0x456270;
    // Place a reclining chair just inside each window, with a raised
    // headrest, a foot cushion and a timber privacy screen between beds.
    b.fixtures.block([x, 0.288, v], [1.437, 0.397, 0.806], IRON);
    b.walls.block([x, 0.524, v], [1.284, 0.202, 0.953], fabric);
    let tilt = Quat::from_rotation_z(0.87 * s);
    let back = vec3(x + s * 0.563, 0.812, v);
    panel(&mut b.walls, back, vec3(0.938, 0.181, 0.964), tilt, fabric);
    panel(
        &mut b.walls,
        back + tilt * vec3(0.233 * s, 0.126, 0.),
        vec3(0.297, 0.126, 0.738),
        tilt,
        IVORY,
    );
    b.walls
        .block([x - 0.477 * s, 0.647, v], [0.469, 0.088, 0.966], 0xb55c30);
    let screen = x - step * s * 0.5;
    b.walls
        .block([screen, 0.819, v], [0.082, 1.475, 1.421], OAK);
    b.lights
        .block([screen, 1.594, v], [0.088, 0.076, 1.42], 0xffc879);
    for k in 0..7 {
        b.walls.block(
            [x, 2.782 - 0.161 * k as f32, z - s * 0.129],
            [step - 0.073, 0.105, 0.093],
            OAK,
        );
    }
}

fn menu_board(b: &mut Block, x: f32, z: f32, s: f32) {
    for side in [-1., 1.] {
        let q = facing(side) * Quat::from_rotation_x(-0.209);
        let at = |y, f| vec3(x, 0.772, z + side * 0.151) + q * vec3(0., y, f);
        panel(&mut b.walls, at(0., 0.), vec3(0.94, 1.357, 0.064), q, OAK);
        panel(
            &mut b.fixtures,
            at(0.094, 0.033),
            vec3(0.809, 0.993, 0.036),
            q,
            IRON,
        );
        if side == s {
            label(
                &mut b.windows,
                "MENU",
                at(0.418, 0.055),
                vec2(0.673, 0.182),
                q,
            );
            for k in 0..4 {
                panel(
                    &mut b.paint,
                    at(0.177 - k as f32 * 0.126, 0.055),
                    vec3(0.597, 0.026, 0.013),
                    q,
                    0xffd593,
                );
            }
        }
    }
}

fn counter(b: &mut Block, at: Vec3, s: f32, w: f32) {
    let Vec3 { x, z, .. } = at;
    b.walls
        .block([x, 0.554, z - 0.964 * s], [w - 0.101, 0.987, 0.694], OAK);
    b.fixtures
        .block([x, 1.052, z - 0.973 * s], [w - 0.064, 0.105, 0.758], IVORY);
    b.walls.block(
        [x, 1.723, z - 1.56 * s],
        [w - 0.109, 1.291, 0.157],
        0x623d28,
    );
    let colors = [0xb43a22, 0xdaac39, 0xfaf0ba, 0x457e67, 0x966540];
    for i in 0..3 {
        let y = 1.203 + i as f32 * 0.349;
        b.walls
            .block([x, y, z - 1.348 * s], [w - 0.119, 0.051, 0.339], OAK);
        for j in 0..7 {
            b.paint.block(
                [x - 0.681 + j as f32 * 0.224, y + 0.15, z - 1.337 * s],
                [0.174, 0.24, 0.171],
                colors[(i + j) % colors.len()],
            );
        }
    }
    b.lights
        .block([x, 2.343, z - 1.238 * s], [w - 0.215, 0.065, 0.179], IVORY);
}

fn planter(b: &mut Block, x: f32, base: f32, z: f32) {
    let base = base - 0.094;
    b.stone
        .block([x, base + 0.304, z], [1.212, 0.425, 0.757], STONE);
    b.walls
        .block([x, base + 0.529, z], [1.142, 0.056, 0.684], 0x433429);
    let leaves = [0x466531, 0x6a893d, 0x345232, 0x9eaf4d];
    for k in 0..72 {
        let u = x - 0.342 + (k % 3) as f32 * 0.342;
        let theta = k as f32 * 2.398;
        b.foliage.blade(
            vec3(u, base + 0.497, z),
            theta,
            0.64 + 0.57 * theta.sin().abs(),
            0.41 + 0.19 * theta.cos().abs(),
            0.186,
            leaves[k % 4],
        );
    }
}

fn table(b: &mut Block, x: f32, base: f32, z: f32) {
    let base = base - 0.094;
    b.fixtures
        .post(x, z, base + 0.096, base + 0.166, 0.21, IRON);
    b.fixtures
        .post(x, z, base + 0.106, base + 0.886, 0.049, IRON);
    b.walls.post(x, z, base + 0.839, base + 0.91, 0.373, OAK);
    for s in [-1., 1.] {
        let u = x + s * 0.627;
        b.fixtures
            .post(u, z, base + 0.092, base + 0.532, 0.057, IRON);
        b.fixtures
            .post(u, z, base + 0.091, base + 0.146, 0.171, IRON);
        b.walls.post(u, z, base + 0.519, base + 0.579, 0.206, OAK);
    }
}

fn bench(b: &mut Block, x: f32, z: f32, s: f32) {
    for t in [-1., 1.] {
        b.fixtures
            .block([x + 0.654 * t, 0.317, z], [0.085, 0.446, 0.513], IRON);
        b.fixtures.block(
            [x + 0.654 * t, 0.734, z - 0.258 * s],
            [0.072, 0.586, 0.091],
            IRON,
        );
    }
    for k in -1..=1 {
        b.walls
            .block([x, 0.557, z + k as f32 * 0.175], [1.699, 0.078, 0.151], OAK);
        b.walls.block(
            [x, 0.866 + 0.15 * k as f32, z - 0.198 * s],
            [1.699, 0.136, 0.073],
            OAK,
        );
    }
}

fn emblem(batch: &mut Batch, center: Vec3, kind: TileContent) {
    let p = |x, z| center + vec3(x, 0., z);
    let stroke = |batch: &mut Batch, a: Vec3, b: Vec3| batch.rod(a, b, 0.115, IVORY);
    match kind {
        AmenityWifiRestrooms => {
            for radius in [0.784, 1.513, 2.202] {
                let point = |i: i32| {
                    let (s, c) = (i as f32 * 0.173).sin_cos();
                    p(radius * s, 1.136 - radius * c)
                };
                for i in -4..4 {
                    stroke(batch, point(i), point(i + 1));
                }
            }
            batch.post(
                center.x,
                center.z + 1.136,
                center.y - 0.071,
                center.y + 0.113,
                0.219,
                IVORY,
            );
        }
        AmenityRestaurant => {
            for dx in [-0.99, -0.649, -0.308] {
                stroke(batch, p(dx, -1.042), p(dx, -0.136));
            }
            stroke(batch, p(-1.014, -0.136), p(-0.286, -0.136));
            stroke(batch, p(-0.649, -0.146), p(-0.649, 1.188));
            batch.post(
                center.x + 0.624,
                center.z - 0.579,
                center.y - 0.066,
                center.y + 0.097,
                0.435,
                IVORY,
            );
            stroke(batch, p(0.624, -0.614), p(0.624, 1.188));
        }
        AmenityLoungeSnacks => {
            for v in [-0.453, 0.826] {
                stroke(batch, p(-1.018, v), p(0.582, v));
            }
            for u in [-1.018, 0.582] {
                stroke(batch, p(u, -0.453), p(u, 0.826));
            }
            for u in [-0.49, 0.096] {
                stroke(batch, p(u, -1.279), p(u, -0.826));
            }
            let point = |i: i32| {
                let (s, c) = (i as f32 * FRAC_PI_2 / 4.).sin_cos();
                p(0.582 + 0.534 * c, 0.052 + 0.432 * s)
            };
            for i in -4..4 {
                stroke(batch, point(i), point(i + 1));
            }
            stroke(batch, p(-1.117, 1.241), p(0.695, 1.241));
        }
        _ => {
            stroke(batch, p(-1.306, 0.372), p(1.306, 0.372));
            for u in [-1.306, 1.306] {
                stroke(batch, p(u, -0.676), p(u, 0.922));
            }
            batch.block(p(0.373, -0.073).to_array(), [1.696, 0.206, 0.593], IVORY);
            batch.post(
                center.x - 0.812,
                center.z - 0.131,
                center.y - 0.079,
                center.y + 0.094,
                0.291,
                IVORY,
            );
        }
    }
}
