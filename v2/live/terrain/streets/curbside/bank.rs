//! Merchant houses on the opposite quay. These are seen across the water,
//! so use flat window reveals in place of full interiors and shop fittings.
use super::*;

fn mooring(b: &mut Block, x: f32, edge: f32, side: f32) {
    // A timber landing fills each opening in the promenade railing.
    let deck = water::LEVEL + 0.53;
    let z = edge + 6.25;
    b.timber
        .block([x, deck - 0.15, edge + 4.95], [1.89, 0.3, 6.32], WOOD);
    let ramp = vec3(0., deck - 0.13, 2.18);
    b.timber.add(
        Cuboid::default().into(),
        vec3(x, 0.05, edge) + ramp * 0.5,
        vec3(1.83, 0.147, ramp.length()),
        Quat::from_rotation_arc(Vec3::Z, ramp.normalize()),
        WOOD,
    );
    for dz in [2.4, 5., 7.8] {
        for s in [-1., 1.] {
            let px = x + s * 0.93;
            b.timber.post(
                px,
                edge + dz,
                water::LEVEL - 0.7,
                deck + 0.39,
                0.114,
                0x694a35,
            );
            b.fixtures
                .post(px, edge + dz, deck + 0.39, deck + 0.45, 0.129, IVORY);
        }
    }
    let length = if side < 0. { 9.7 } else { 11.4 };
    let hull_x = x - side * (1.38 + length * 0.162);
    let paint = if side < 0. { 0x9a382d } else { 0x214773 };
    turn_row(
        b,
        marina::clubhouse_sloop(length, paint, false),
        vec3(hull_x, water::LEVEL, z),
        if side > 0. { 2. } else { 0. },
    );
    for s in [-1., 1.] {
        b.fixtures.rod(
            vec3(x - side * 0.93, deck + 0.34, edge + 5.1 + s * 2.7),
            vec3(
                hull_x + side * 0.44,
                water::LEVEL + 0.92,
                z + s * length * 0.4,
            ),
            0.026,
            IVORY,
        );
    }
}

fn house(b: &mut Block, x: f32, z: f32, span: f32, style: usize) {
    let (lime, _, trim, _) = shops::SHOPS[style];
    let floors = [3, 3, 4, 2, 3, 4, 3, 2][style];
    let top = 3.3 * floors as f32 + 0.44;
    let rise = span * if style.is_multiple_of(3) { 0.53 } else { 0.38 };
    b.walls
        .block([x, top * 0.5, z - 6.], [span, top, 12.], lime);
    shops::roofline(b, vec3(x, top + rise, z - 6.), span, 12., rise, style);
    for y in [0.41, 3.51, top] {
        b.stone.block([x, y, z], [span, 0.18, 0.36], IVORY);
    }
    b.walls
        .block([x, top + 1.1, z + 0.055], [1.09, 1.41, 0.14], trim);
    for level in 0..floors {
        for column in -1..=1 {
            let u = x + column as f32 * span * 0.31;
            let y = 1.97 + 3.3 * level as f32;
            if level == 0 && column == 0 {
                b.walls.block([x, 1.57, z + 0.08], [1.85, 3.07, 0.19], trim);
                b.windows
                    .block([x, 2.64, z + 0.2], [1.56, 0.62, 0.1], 0xfad497);
                continue;
            }
            b.walls.block([u, y, z + 0.055], [1.48, 2.25, 0.127], IVORY);
            let lit = (style as i32 + level * 2 + column) % 5 == 0;
            let (batch, tint) = if lit {
                (&mut b.windows, 0xf2bf80)
            } else {
                (&mut b.walls, 0x314759)
            };
            batch.block([u, y, z + 0.129], [1.24, 1.96, 0.046], tint);
            b.walls.block([u, y, z + 0.16], [0.08, 1.96, 0.04], IVORY);
            b.walls
                .block([u, y + 0.3, z + 0.16], [1.24, 0.093, 0.044], IVORY);
        }
    }
}

pub(in super::super::super) fn canal_bank(b: &mut Block, w: f32, z: f32) -> Clock {
    let mut rng = StdRng::seed_from_u64(1847);
    for s in [-1., 1.] {
        mooring(b, s * w * 0.628, z + 5.1, s);
    }
    // Leave the axes of both bridges open, including on multi-block streets.
    for (start, end) in [(-w - 50., -w - 15.), (-w - 1., w + 1.), (w + 15., w + 50.)] {
        let n = ((end - start) / 8.6).round() as usize;
        let step = (end - start) / n as f32;
        for i in 0..n {
            let x = start + (i as f32 + 0.5) * step;
            house(b, x, z, step - 0.14, (i * 3 + 4) % 8);
            if i % 3 == 0 {
                distant_tree(
                    b,
                    &mut rng,
                    vec3(x - step * 0.44, 0.14, z + 2.35),
                    6.8,
                    SiteArchetype::ParkingLot,
                );
            }
        }
    }
    // A second street behind the warehouses closes the view down the canal.
    let count = ((w + 80.) / 14.).ceil() as i32;
    for i in -count..=count {
        let x = i as f32 * 14.;
        let levels = if i == 0 { 3 } else { rng.random_range(2..=4) };
        let height = 3.4 * levels as f32;
        let face = z - rng.random_range(19.0..29.);
        let color = [0xa38b7c, 0xa7a497, 0xb6856a, 0x869794][i.rem_euclid(4) as usize];
        b.walls
            .block([x, height * 0.5, face - 8.], [13.7, height, 16.], color);
        b.walls
            .block([x, height, face - 8.], [13.94, 0.48, 16.36], 0x394d58);
        skyline_windows(
            b,
            &mut rng,
            vec3(x, 0., face),
            Vec3::Z,
            13.7,
            (levels, 3.4),
            false,
        );
    }
    let tower = first::clock(b, 0., z - 30., 3. * 3.4);
    Clock::dials(b, tower, true)
}
