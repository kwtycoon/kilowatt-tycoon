//! Narrow gable-front shops, built facing +Z and turned onto either sidewalk.
use super::*;

// Limewash, roof, storefront enamel, trade name.
pub(super) const SHOPS: [(u32, u32, u32, &str); 8] = [
    (0xce9244, 0x30475a, 0x0c4f4f, "CANAL CAFE"),
    (0x9fbdb6, 0x9e4332, 0x932e36, "BAGERI"),
    (0xc9624c, 0x354858, 0x263d5d, "BOKHANDEL"),
    (0xe2c695, 0x36746e, 0x315e4c, "FLORA"),
    (0x649099, 0x9b4234, 0x183954, "HAVN"),
    (0xda7454, 0x345352, 0x743143, "KONDITORI"),
    (0xe9b85f, 0x803938, 0x2c4a56, "CYKEL"),
    (0xc0cfba, 0x384454, 0x935135, "ATELIER"),
];

pub(super) fn roofline(b: &mut Block, ridge: Vec3, span: f32, depth: f32, rise: f32, style: usize) {
    let (lime, slate, _, _) = SHOPS[style % SHOPS.len()];
    let half = span * 0.5;
    let eaves = ridge - Vec3::Y * rise;
    b.walls.add(
        Extrusion::new(
            Triangle2d::new(vec2(-half, 0.), vec2(half, 0.), vec2(0., rise)),
            depth,
        )
        .into(),
        eaves,
        Vec3::ONE,
        Quat::IDENTITY,
        lime,
    );
    for side in [-1., 1.] {
        let mid = ridge + vec3(side * half * 0.5, -rise * 0.5, 0.);
        let rot = Quat::from_rotation_z(-side * rise.atan2(half));
        let slope = half.hypot(rise) + 0.18;
        b.walls.add(
            Cuboid::default().into(),
            mid,
            vec3(slope, 0.25, depth + 0.56),
            rot,
            slate,
        );
        b.walls.add(
            Cuboid::default().into(),
            mid + vec3(0., -0.045, depth * 0.5 + 0.3),
            vec3(slope, 0.18, 0.085),
            rot,
            IVORY,
        );
    }
    b.fixtures
        .block(ridge.to_array(), [0.29, 0.34, depth + 0.67], slate);
    let flue = ridge + vec3(half * 0.49, -rise * 0.24, -depth * 0.26);
    b.brick
        .block(flue.to_array(), [0.92, rise * 0.81, 0.82], 0xecbe9b);
    b.stone.block(
        (flue + Vec3::Y * rise * 0.4).to_array(),
        [1.14, 0.22, 1.03],
        IVORY,
    );
}

fn sash(b: &mut Block, x: f32, y: f32, lit: bool) {
    b.walls.block([x, y, 0.047], [1.64, 2.16, 0.11], IVORY);
    let (pane, tint) = if lit {
        (&mut b.windows, 0xf5bf77)
    } else {
        (&mut b.walls, 0x314759)
    };
    pane.block([x, y, 0.11], [1.38, 1.91, 0.048], tint);
    b.walls.block([x, y, 0.15], [0.067, 1.98, 0.07], IVORY);
    b.walls
        .block([x, y + 0.34, 0.15], [1.45, 0.077, 0.07], IVORY);
    b.stone
        .block([x, y - 1.07, 0.09], [1.89, 0.145, 0.36], 0xf5e2c1);
}

fn flowers(b: &mut Block, p: Vec3, trim: u32) {
    b.walls.block(p.to_array(), [1.68, 0.29, 0.4], trim);
    b.fixtures.block(
        (p + Vec3::Y * 0.12).to_array(),
        [1.76, 0.081, 0.45],
        0xb66e41,
    );
    for i in 0..7 {
        let at = p + vec3((i as f32 - 3.) * 0.22, 0.21, 0.05);
        for (pos, radii, color) in [
            (at, vec3(0.28, 0.21, 0.23), [0x376033, 0x789337][i % 2]),
            (
                at + vec3(0., 0.1 + 0.09 * (i % 2) as f32, 0.14),
                Vec3::splat(0.135),
                [0xfc5b68, 0xe12842, 0xffab6e][i % 3],
            ),
        ] {
            b.walls.add(
                Sphere::new(1.).mesh().ico(0).unwrap(),
                pos,
                radii,
                Quat::IDENTITY,
                color,
            );
        }
    }
}

// The corner shop has a second street elevation, including a painted name
// panel. Only the two exposed ends of a row need this detail.
fn end_wall(b: &mut Block, side: f32, floors: usize, style: usize) {
    let (_, _, enamel, name) = SHOPS[style];
    let mut end = Block::default();
    for level in 0..=floors {
        let y = if level == 0 {
            1.89
        } else {
            2.77 + level as f32 * 3.19
        };
        for col in -2i32..=2 {
            if level == 0 && col.abs() <= 1 {
                continue;
            }
            sash(
                &mut end,
                col as f32 * 2.67,
                y,
                (col + level as i32) % 4 == 0,
            );
        }
    }
    end.walls.block([0., 2.1, 0.09], [7.95, 2.53, 0.18], enamel);
    for s in [-1., 1.] {
        end.walls
            .block([0., 2.1 + s * 1.13, 0.191], [7.68, 0.047, 0.04], 0xe3b161);
    }
    lettering::sign(&mut end, name, vec3(0., 2.15, 0.195), 6.97, 1.21, IVORY);
    turn_row(b, end, vec3(side * 5.96, 0., -7.1), -side);
}

pub(super) fn shop(style: usize, side: f32, first: bool, last: bool) -> Block {
    let mut b = Block::default();
    let (lime, slate, enamel, name) = SHOPS[style];
    let floors = [2, 1, 2, 2, 1, 2, 2, 1][style];
    let top = 4.42 + floors as f32 * 3.19;
    let rise = [3.95, 3.4, 4.78, 3.6][style % 4];
    let w = 11.92;
    let depth = 14.2;
    b.walls.block(
        [0., 1.51, -depth * 0.5 - 0.86],
        [w, 3.02, depth - 1.72],
        lime,
    );
    b.walls.block(
        [0., (3. + top) * 0.5, -depth * 0.5],
        [w, top - 3., depth],
        lime,
    );
    for s in [-1., 1.] {
        b.stone
            .block([s * 5.71, 1.51, -0.86], [0.49, 3.02, 1.73], IVORY);
        b.walls
            .block([s * 5.68, top * 0.5, 0.049], [0.4, top, 0.16], IVORY);
        b.fixtures.post(s * 5.87, 0.24, 0.12, top, 0.079, slate);
    }
    let seat = shopfront::glazing(&mut b, 0., 0., w, style, enamel);
    if style.is_multiple_of(2) {
        shopfront::cafe(&mut b, seat, 1.83);
        shopfront::cafe(&mut b, seat - 2.76, 1.83);
    }
    match style {
        0 | 4 | 6 => retail::bicycle(&mut b, -3.09, 0.83, 0xc24a35),
        1 | 5 => retail::farmstand(&mut b, seat, 0.85),
        3 | 7 => {
            for i in 0..3 {
                flowers(
                    &mut b,
                    vec3(seat + (i as f32 - 1.) * 1.82, 0.38, 0.63),
                    enamel,
                );
            }
        }
        _ => {}
    }
    b.walls.block([0., 3.59, 0.13], [11.43, 1.18, 0.24], enamel);
    b.stone.block([0., 4.215, 0.14], [11.91, 0.18, 0.47], IVORY);
    // Letter board above the leading edge stays legible at eye level.
    let depth = shopfront::awning_depth(style);
    let edge = depth * 0.934;
    if style % 3 != 2 {
        for i in -7..=7 {
            let x = i as f32 * 0.734;
            b.walls.add(
                Cuboid::default().into(),
                vec3(x, 3.44, depth * 0.46),
                vec3(0.321, 0.025, depth),
                Quat::from_rotation_x(0.29),
                IVORY,
            );
            b.walls.block(
                [x, 3.278 - depth * 0.143, edge + 0.041],
                [0.321, 0.26, 0.018],
                IVORY,
            );
        }
    }
    b.walls
        .block([0., 3.676, edge], [6.12, 0.862, 0.096], 0xd8a355);
    b.walls
        .block([0., 3.676, edge + 0.055], [6.01, 0.761, 0.034], enamel);
    lettering::sign(
        &mut b,
        name,
        vec3(0., 3.675, edge + 0.078),
        5.58,
        0.56,
        IVORY,
    );
    for level in 0..floors {
        for i in 0..4 {
            let x = (i as f32 - 1.5) * 2.77;
            let y = 5.96 + level as f32 * 3.19;
            sash(&mut b, x, y, (style + level * 2 + i) % 5 == 1);
            if level == 0 && (i + style).is_multiple_of(2) {
                flowers(&mut b, vec3(x, y - 1.1, 0.34), enamel);
            }
        }
    }
    roofline(&mut b, vec3(0., top + rise, -7.1), w, 14.2, rise, style);
    sash(&mut b, 0., top + 0.78, false);
    for s in [-1., 1.] {
        for k in 1..=6 {
            let x = s * 0.84 * k as f32;
            let y = top + rise * (1. - x.abs() / (w * 0.5));
            b.fixtures
                .block([x, y + 0.161, -7.1], [0.06, 0.078, 14.67], slate);
        }
    }
    for (s, outer) in [(side, first), (-side, last)] {
        if outer {
            end_wall(&mut b, s, floors, style);
        } else {
            // Recessed party-wall detail fits the narrow joint between shops
            // and remains visible when the nearer building is cut away.
            for col in -2..=2 {
                let z = -7.1 + col as f32 * 2.67;
                for level in 0..=floors {
                    let y = if level == 0 {
                        1.89
                    } else {
                        2.77 + level as f32 * 3.19
                    };
                    b.walls.block([s * 5.966, y, z], [0.015, 2.16, 1.61], IVORY);
                    for half in [-1., 1.] {
                        b.walls.block(
                            [s * 5.98, y, z + half * 0.35],
                            [0.015, 1.94, 0.62],
                            0x314759,
                        );
                    }
                }
            }
        }
    }
    b
}
