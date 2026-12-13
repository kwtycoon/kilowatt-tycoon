// The windows have real reveals. Recess the warm back walls far enough
// for the lamps, shutters and café tables to move in parallax from the trail.
use super::*;

pub(super) const DEPTH: f32 = 1.66;

pub(super) fn rooms(b: &mut Block, x: f32, z: f32, w: f32, eaves: f32, main: bool) {
    let pitch = w * 0.185;
    let sill = 0.698;
    for s in [-1., 1.] {
        let u = x + s * (w * 0.5 - 0.149);
        b.timber
            .block([u, 0.5 * eaves, z - 0.66], [0.42, eaves, 2.06], BARK);
    }
    for (floor, ceiling) in [(0.496, 3.46), (3.766, eaves)] {
        let top = ceiling - 0.49;
        let lower = if floor < 1. { sill } else { ceiling - 2.69 };
        let height = top - lower;
        let middle = (lower + top) * 0.5;
        let upper = floor > 1.;
        let inside = z - DEPTH + 0.14;
        let y = floor + 0.5 * (ceiling - floor);
        b.timber
            .block([x, floor, z - 0.72], [w, 0.14, 1.96], TIMBER);
        b.timber.block(
            [x, (top + ceiling) * 0.5, z - 0.639],
            [w, ceiling - top, 1.975],
            BARK,
        );
        b.timber.block(
            [x, lower * 0.5 + floor * 0.5, z - 0.622],
            [w, lower - floor, 1.781],
            TIMBER,
        );
        b.timber
            .block([x, top + 0.123, z + 0.324], [w, 0.151, 0.287], COPPER);
        for j in -2i32..=2 {
            let u = x + j as f32 * pitch;
            let width = pitch - 0.176;
            let style = (j + 2 + if upper { 1 } else { 0 } + if x < X { 1 } else { 0 }) % 4;
            // Piers isolate each reveal. Keep the warm light on the far
            // side of each room, behind everything on the sill.
            b.windows.block(
                [u, y, inside],
                [pitch + 0.01, ceiling - floor, 0.087],
                if style == 0 { 0xe89e5a } else { 0xbf702d },
            );
            for s in [-1., 1.] {
                b.timber.block(
                    [u + s * (width + 0.082) * 0.5, y, z - 0.537],
                    [0.103, ceiling - floor, 1.769],
                    BARK,
                );
            }
            if main && !upper && j == 0 {
                // Pairs of pull handles flank the central meeting stile.
                for s in [-1., 1.] {
                    let p = u + s * 0.535;
                    for after in [-1., 1.] {
                        b.timber.block(
                            [p + after * 0.478, 1.878, z + 0.389],
                            [0.119, 2.734, 0.208],
                            BARK,
                        );
                    }
                    b.timber
                        .block([p, 0.693, z + 0.386], [1.031, 0.34, 0.202], BARK);
                    b.glass
                        .block([p, 1.961, z + 0.35], [0.861, 2.20, 0.04], IVORY);
                    b.fixtures
                        .post(u + s * 0.211, z + 0.56, 1.29, 1.839, 0.038, DARK);
                    for h in [1.33, 1.79] {
                        b.fixtures.block(
                            [u + s * 0.211, h, z + 0.473],
                            [0.074, 0.079, 0.196],
                            DARK,
                        );
                    }
                }
                b.timber
                    .block([u, 2.875, z + 0.376], [2.09, 0.106, 0.173], BARK);
                continue;
            }
            let pane = z + 0.211;
            b.glass
                .block([u, middle, pane], [width, height, 0.025], 0xabc5d0);
            b.timber
                .block([u, middle, pane + 0.091], [0.081, height, 0.097], BARK);
            b.timber.block(
                [u, middle + height * 0.205, pane + 0.094],
                [width, 0.087, 0.104],
                BARK,
            );
            b.timber.block(
                [u, lower - 0.083, pane + 0.103],
                [width + 0.19, 0.15, 0.407],
                COPPER,
            );
            b.walls.block(
                [u, lower + 0.016, pane + 0.178],
                [width + 0.18, 0.067, 0.306],
                SNOW,
            );
            // Pendant lights, with different drops above the tables and counter.
            let lamp = u + if style % 2 == 0 { -0.341 } else { 0.422 };
            let base = top - 0.171 - style as f32 * 0.146;
            b.fixtures
                .post(lamp, z - 0.71, base, top + 0.046, 0.022, BARK);
            b.fixtures
                .post(lamp, z - 0.71, base - 0.048, base + 0.047, 0.14, 0x5e4e30);
            b.lights
                .post(lamp, z - 0.71, base - 0.203, base - 0.052, 0.189, 0xffc768);
            b.fixtures
                .post(lamp, z - 0.71, base - 0.247, base - 0.209, 0.218, 0x6e361d);
            if style % 2 == 0 {
                let side = if style == 0 { 1. } else { -1. };
                for fold in 0..4 {
                    let y0 = lower + 0.036;
                    b.walls.block(
                        [
                            u + side * (width * 0.5 - fold as f32 * 0.092 - 0.06),
                            (y0 + top) * 0.5,
                            z - fold as f32 * 0.014,
                        ],
                        [0.107, top - y0, 0.123],
                        if fold % 2 == 0 { 0xb53e21 } else { 0x8e2419 },
                    );
                }
                // Cabins upstairs have a little framed trail print.
                let h = middle - 0.031;
                b.timber
                    .block([u + side * 0.19, h, z - 1.39], [0.68, 0.578, 0.076], BARK);
                b.walls
                    .block([u + side * 0.19, h, z - 1.343], [0.579, 0.47, 0.047], IVORY);
                b.walls
                    .block([u + side * 0.19, h, z - 1.31], [0.504, 0.362, 0.035], BLUE);
                for s in [-1., 1.] {
                    beam(
                        &mut b.walls,
                        vec3(u + side * 0.19, h + 0.09, z - 1.28),
                        vec3(u + side * 0.19 + s * 0.226, h - 0.125, z - 1.28),
                        0.047,
                        0.046,
                        SNOW,
                    );
                }
            }
            let level = lower + if upper { 0.389 } else { 0.608 };
            if style == 1 {
                // Mugs and bottles on a pair of shelves in the café.
                for k in 0..2 {
                    let base = level + k as f32 * 0.517;
                    b.timber
                        .block([u, base, z - 1.157], [width, 0.087, 0.591], BARK);
                    for i in 0..5 {
                        let p = u - 0.546 + i as f32 * 0.275;
                        let col = [DARK, IVORY, 0x38402c, 0x883b24, 0x466139][i];
                        let h = base + 0.238 + 0.058 * ((i + k) % 3) as f32;
                        b.walls.block(
                            [p, (base + h) * 0.5, z - 1.125],
                            [0.135, h - base, 0.135],
                            col,
                        );
                        b.walls
                            .block([p, h + 0.042, z - 1.125], [0.07, 0.099, 0.07], col);
                    }
                }
            } else {
                // A coffee table between upholstered chairs.
                b.timber
                    .block([u, level, z - 0.753], [0.789, 0.088, 0.662], COPPER);
                b.fixtures
                    .block([u, level - 0.372, z - 0.771], [0.135, 0.743, 0.142], DARK);
                for s in [-1., 1.] {
                    let pos = u + s * 0.512;
                    let col = if style == 3 { 0x762423 } else { 0x2e4c53 };
                    b.walls
                        .block([pos, level - 0.269, z - 0.806], [0.439, 0.198, 0.584], col);
                    b.walls.block(
                        [pos + s * 0.194, level - 0.063, z - 0.806],
                        [0.111, 0.585, 0.585],
                        col,
                    );
                    b.walls.block(
                        [u + s * 0.223, level + 0.124, z - 0.791],
                        [0.113, 0.158, 0.102],
                        IVORY,
                    );
                }
            }
        }
    }
}

/// A snow crystal carved into the centre of the gable.
pub(super) fn star(b: &mut Block, at: Vec3, r: f32) {
    for i in 0..6 {
        let aim = Quat::from_rotation_z(i as f32 * TAU / 6.);
        let tip = at + aim * Vec3::Y * r;
        beam(&mut b.walls, at, tip, r * 0.076, r * 0.091, IVORY);
        for side in [-1., 1.] {
            beam(
                &mut b.walls,
                at.lerp(tip, 0.51),
                at + aim * vec3(0.213 * side, 0.726, 0.) * r,
                r * 0.073,
                r * 0.091,
                IVORY,
            );
        }
    }
    b.fixtures.rod(
        at - Vec3::Z * 0.11,
        at + Vec3::Z * 0.085,
        r * 0.14,
        0xc27735,
    );
}
