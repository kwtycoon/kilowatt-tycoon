//! Mill River runs along QuickCharge's north boundary. A pair of road
//! bridges carry the existing streets across the channel. The promenade,
//! stands of spruce and mill-town storefronts stay outside the play grid.
use super::*;
use water::{LIMIT, WIDTH};

const OXIDE: u32 = 0x963f2d;
const TEAL: u32 = 0x355959;
const IRON: u32 = 0x253335;
const ASH: u32 = 0x89867e;

fn beam(b: &mut Batch, p: Vec3, q: Vec3, width: f32, height: f32, rgb: u32) {
    let axis = q - p;
    b.add(
        Cuboid::default().into(),
        (p + q) * 0.5,
        vec3(width, height, axis.length()),
        Quat::from_rotation_arc(Vec3::Z, axis.normalize()),
        rgb,
    );
}

fn railing(b: &mut Block, a: Vec3, c: Vec3, color: u32) {
    let count = (a.distance(c) / 1.63).round().max(1.) as usize;
    for (y, h, r) in [
        (0.232, 0.076, 0.072),
        (0.965, 0.085, 0.081),
        (1.144, 0.058, 0.094),
    ] {
        let lift = Vec3::Y * y;
        let axis = (c - a).normalize();
        let size = axis.abs() * a.distance(c) + axis.cross(Vec3::Y).abs() * r + Vec3::Y * h;
        b.fixtures
            .block(((a + c) * 0.5 + lift).to_array(), size.to_array(), color);
    }
    for i in 0..=count {
        let p = a.lerp(c, i as f32 / count as f32);
        b.fixtures
            .block((p + Vec3::Y * 0.61).to_array(), [0.092, 1.18, 0.092], color);
        b.fixtures.block(
            (p + Vec3::Y * 0.086).to_array(),
            [0.173, 0.17, 0.173],
            color,
        );
        if i == count {
            break;
        }
        for k in 1..5 {
            let q = a.lerp(c, (i as f32 + k as f32 * 0.2) / count as f32);
            b.fixtures.block(
                (q + Vec3::Y * 0.58).to_array(),
                [0.033, 0.679, 0.033],
                color,
            );
        }
    }
}

fn bridge(b: &mut Block, lamps: &mut Vec<Vec3>, x: f32, near: f32) {
    let middle = near - WIDTH * 0.5;
    let far = near - WIDTH;
    let steel = if x > 0. { TEAL } else { OXIDE };
    // Asphalt and the two yellow lines carry across the expansion joints.
    b.paving
        .block([x, -0.161, middle], [8.7, 0.28, WIDTH], 0xcfd3d7);
    b.stone
        .block([x, -0.42, middle], [11.92, 0.32, WIDTH], 0x8c8981);
    for z in [near - 0.083, far + 0.083] {
        b.fixtures.block([x, -0.016, z], [8.67, 0.016, 0.15], IRON);
    }
    for s in [-1., 1.] {
        let u = x + s * 5.241;
        for tile in 0..15 {
            let z = near - tile as f32 * 2. - 1.;
            b.stone.block([u, 0.021, z], [1.78, 0.218, 1.982], 0xb0a892);
            b.stone
                .block([x + s * 4.428, 0.072, z], [0.186, 0.178, 1.981], COPING);
        }
        let outer = x + s * 6.03;
        b.fixtures
            .block([outer, -0.24, middle], [0.211, 0.667, WIDTH + 0.1], steel);
        for y in [-0.549, 0.069] {
            b.fixtures
                .block([outer, y, middle], [0.337, 0.058, WIDTH + 0.13], steel);
        }
        railing(b, vec3(outer, 0.13, far), vec3(outer, 0.13, near), IRON);
        for z in [near + 0.494, far - 0.494] {
            b.stone.block([outer, 0.737, z], [0.812, 1.534, 1.103], ASH);
            b.stone
                .block([outer, 1.526, z], [0.931, 0.19, 1.209], COPING);
            b.fixtures
                .block([outer, 1.63, z], [0.713, 0.056, 0.984], IRON);
            lamps.push(vec3(x + s * 5.351, 4.42, z + (z - middle).signum() * 1.23));
        }
        // Each riveted bowstring is a parabola in the plane of its girders.
        let rise = if x > 0. { 3.38 } else { 5.18 };
        let arch = |i: i32| {
            let t = i as f32 / 16.;
            vec3(outer, 0.56 + rise * 4. * t * (1. - t), near - WIDTH * t)
        };
        for i in 0..16 {
            let (p, q) = (arch(i), arch(i + 1));
            let brace = |a: Vec3| vec3(outer, 0.12, a.z);
            beam(&mut b.fixtures, p, q, 0.251, 0.321, steel);
            for dy in [-0.156, 0.156] {
                beam(
                    &mut b.fixtures,
                    p + Vec3::Y * dy,
                    q + Vec3::Y * dy,
                    0.346,
                    0.052,
                    steel,
                );
            }
            beam(&mut b.fixtures, brace(p), p, 0.12, 0.137, steel);
            if (1..15).contains(&i) {
                let (a, z) = if i < 8 { (p, brace(q)) } else { (q, brace(p)) };
                beam(&mut b.fixtures, a, z, 0.083, 0.095, steel);
            }
            b.fixtures.block(p.to_array(), [0.289, 0.353, 0.285], steel);
            for dx in [-1., 1.] {
                b.fixtures.block(
                    (p + Vec3::X * dx * 0.151).to_array(),
                    [0.035, 0.087, 0.082],
                    IRON,
                );
            }
            if i % 4 == 2 {
                b.lights
                    .block([outer, 0.174, p.z], [0.281, 0.07, 0.267], IVORY);
            }
        }
    }
    for s in [-1., 1.] {
        let u = x + s * 3.97;
        b.paint.block(
            [u, -0.016, middle],
            [0.108, 0.012, WIDTH - 0.32],
            ASPHALT_WHITE,
        );
    }
}

fn quay(b: &mut Block, w: f32, near: f32) {
    let far = near - WIDTH;
    for (z, land) in [(near, 1.), (far, -1.)] {
        // Stepped masonry retaining wall, darkened at water level.
        for (y, h, width, offset, color) in [
            (-1.43, 0.921, 0.5, 0.23, 0x454b49),
            (-0.423, 1.147, 0.451, 0.217, 0x827e71),
            (0.133, 0.169, 0.57, 0.207, 0xb0a999),
        ] {
            b.stone
                .block([0., y, z + land * offset], [2. * LIMIT, h, width], color);
        }
        for i in -33..=33 {
            let x = i as f32 * 3.1;
            b.stone
                .block([x, -0.478, z + land * 0.1], [0.462, 1.294, 0.414], 0x7d7b70);
            if i % 2 == 0 {
                b.fixtures
                    .post(x, z - land * 0.07, -1.326, 0.169, 0.117, 0x4e3829);
                b.fixtures
                    .post(x, z - land * 0.07, 0.156, 0.204, 0.134, IRON);
            }
        }
        for s in [-1., 1.] {
            let gap = s * w * 0.628;
            let walk = |x: f32| vec3(x, 0.13, z + land * 0.534);
            if land > 0. {
                railing(b, walk(0.), walk(s * (w + 2.1)), IRON);
            } else {
                railing(b, walk(0.), walk(gap - s * 1.14), IRON);
                railing(b, walk(gap + s * 1.14), walk(s * (w + 2.1)), IRON);
            }
            railing(b, walk(s * (w + 14.69)), walk(s * (w + 42.9)), IRON);
        }
    }
    // A continuous walk on the far bank. Keep the two pier approaches open.
    for side in [-1., 1.] {
        b.stone.block(
            [side * (w + 2.) * 0.5, 0.02, far - 2.54],
            [w + 1.994, 0.22, 5.08],
            0xa39989,
        );
        for lane in [-1., 1.] {
            let edge = side * (w + 8.35) + lane * 5.242;
            b.stone
                .block([edge, 0.021, far - 15.], [1.78, 0.218, 30.], CONCRETE);
        }
        b.stone.block(
            [side * (w + 32.27), 0.02, far - 2.54],
            [35.53, 0.22, 5.08],
            0x958e84,
        );
        b.stone.block(
            [side * (w + 32.27), 0.02, near + 1.983],
            [35.53, 0.22, 3.966],
            0x9c9486,
        );
        // Painted life ring with an open centre, on the path side of the rail.
        for x in [side * 10.3, side * 28.2] {
            let p = vec3(x, 0.828, near + 0.691);
            for k in 0..24 {
                let point = |i: i32| {
                    let (a, c) = (i as f32 * std::f32::consts::TAU / 24.).sin_cos();
                    p + vec3(c, a, 0.) * 0.302
                };
                b.fixtures.rod(
                    point(k),
                    point(k + 1),
                    0.076,
                    if k % 6 < 2 { IVORY } else { 0xe64a17 },
                );
            }
            b.fixtures
                .block([x, 0.607, near + 0.607], [0.087, 0.972, 0.092], IRON);
        }
    }
}

// Fold the land into the flat verge before the road. Use the same vertex
// samples for the tree roots and the soil, including on the steep side.
pub(super) fn wooded_bank(
    b: &mut Block,
    rng: &mut StdRng,
    center: Vec3,
    radii: Vec3,
    count: usize,
) {
    const STEPS: u32 = 32;
    let grass = Color::srgb_u8(0x68, 0x73, 0x44).to_linear();
    let point = |x: f32, z: f32| {
        let px = center.x + x * radii.x;
        let pz = center.z + z * radii.z;
        let swale = (0.189 * px + 0.093 * pz).sin();
        let fold = (0.277 * pz - 0.11 * px).cos();
        let cover = (1. - x * x - z * z).max(0.);
        let y = center.y + radii.y * cover * (0.89 + 0.21 * swale + 0.11 * fold);
        vec3(px, y, pz)
    };
    let mut slope = Plane3d::default()
        .mesh()
        .size(2., 2.)
        .subdivisions(STEPS - 1)
        .build();
    let mut colors = Vec::with_capacity(slope.count_vertices());
    let positions = slope
        .attribute(Mesh::ATTRIBUTE_POSITION)
        .unwrap()
        .as_float3()
        .unwrap()
        .iter()
        .map(|&[x, _, z]| {
            let p = point(x, z);
            let leaf_litter = (0.62 * p.x - 0.93 * p.z).sin() * (0.78 * p.z).cos();
            // Match the surrounding turf at the foot of the hill. Darken the
            // interior below the canopy without leaving a bright rim.
            let shade = 0.57 - (p.y * 0.38).clamp(0., 1.) * (0.12 + 0.164 * leaf_litter);
            colors.push([
                grass.red * shade,
                grass.green * shade,
                grass.blue * shade,
                1.,
            ]);
            p.to_array()
        })
        .collect::<Vec<_>>();
    slope.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    slope.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    slope.compute_smooth_normals();
    if let Some(walls) = &mut b.walls.0 {
        walls.merge(&slope).expect("indexed terrain surface");
    } else {
        b.walls.0 = Some(slope);
    }
    for i in 0..count {
        let angle = i as f32 * 2.39996 + rng.random_range(-0.12..0.12);
        let r = ((i as f32 + 0.5) / count as f32).sqrt() * 0.977;
        let scale = STEPS as f32 * 0.5;
        let sample = (Vec2::from_angle(angle) * r * scale).round() / scale;
        let mut root = point(sample.x, sample.y);
        root.y = root.y.max(0.033) - 0.106;
        let h = rng.random_range(4.7..10.2);
        if i % 7 == 3 {
            northeast::copse(b, rng, root, h);
        } else {
            northeast::distant(b, rng, root, h);
        }
    }
}

pub(super) fn channel(b: &mut Block, lamps: &mut Vec<Vec3>, w: f32, d: f32) {
    let near = -d - 8.;
    let far = near - WIDTH;
    for (start, end) in [(-LIMIT, far), (near, LIMIT)] {
        b.paving.block(
            [0., -0.161, (start + end) * 0.5],
            [2. * LIMIT, 0.28, end - start],
            0xdddddf,
        );
    }
    quay(b, w, near);
    for sign in [-1., 1.] {
        bridge(b, lamps, sign * (w + 8.35), near);
    }
}

pub(super) fn district(b: &mut Block, lamps: &mut Vec<Vec3>, w: f32, d: f32, road: f32) {
    channel(b, lamps, w, d);
    let near = -d - 8.;
    let far = near - WIDTH;
    let mut rng = StdRng::seed_from_u64(473921);
    // Road continuation up the valley, interrupted only by a footpath
    // behind the sheds. Both sidewalks meet the existing bridge aprons.
    let grass = 0x687344;
    let depth = LIMIT + far - 5.06;
    b.walls.block(
        [0., -0.075, far - 5.06 - depth * 0.5],
        [2. * (w + 2.), 0.217, depth],
        grass,
    );
    b.stone.block(
        [0., 0.026, far - 15.2],
        [2. * (w + 2.), 0.127, 2.374],
        0xae9b81,
    );
    wooded_bank(
        b,
        &mut rng,
        vec3(0., -0.417, far - 40.3),
        vec3(w - 1.3, 6.2, 23.67),
        64,
    );
    for s in [-1., 1.] {
        let span = LIMIT - w - 14.57;
        b.walls.block(
            [s * (LIMIT - span * 0.5), -0.075, far - 5.06 - depth * 0.5],
            [span, 0.217, depth],
            grass,
        );
        wooded_bank(
            b,
            &mut rng,
            vec3(s * (w + 45.6), -0.411, far - 32.5),
            vec3(29.6, 9.9, 25.65),
            46,
        );
        for x in [w - 1.636, 9.325, 12.01] {
            let h = rng.random_range(5.161..7.859);
            northeast::copse(b, &mut rng, vec3(x * s, 0.013, far - 9.63), h);
        }
        for i in 0..13 {
            let u = (w + 8.35) * s;
            // Continue the existing sixteen dashes from the entry road.
            let v = road - (17 + i) as f32 * 5.2;
            for shift in [-0.119, 0.119] {
                b.paint
                    .block([u + shift, -0.018, v], [0.102, 0.013, 5.19], 0xdcb04c);
            }
        }
    }
    // Service roads lead into a wooded valley. Clusters break toward the
    // river ends so the water remains visible under either bridge.
    for i in 0..105 {
        let ring = i as f32 * std::f32::consts::TAU / 105.;
        let radius = rng.random_range(93.0..157.);
        let p = vec3(ring.sin(), 0., ring.cos()) * radius;
        if (far - 62.0..near + 0.2).contains(&p.z)
            || (p.x.abs() - w - 8.35).abs() < 5.9
            || (p.z - road).abs() < 5.3
            || (p.z - d - 8.35).abs() < 5.3
        {
            continue;
        }
        let h = rng.random_range(6.3..13.8);
        northeast::distant(b, &mut rng, p, h);
    }
    for s in [-1., 1.] {
        for i in 0..3 {
            let x = (i as f32 * 2.458 + 1.306) * s;
            let h = [6., 9., 5.5][i];
            northeast::distant(b, &mut rng, vec3(x, 0.013, far - 7.9), h);
        }
        for i in 0..14 {
            let x = s * (w + 17.4 + i as f32 * 3.87);
            let p = vec3(x, 0.012, far - rng.random_range(5.55..7.03));
            let h = rng.random_range(5.2..10.2);
            northeast::distant(b, &mut rng, p, h);
        }
        lamps.push(vec3(6.867 * s, 4.42, far - 1.419));
        lamps.push(vec3(31.1 * s, 4.42, far - 1.536));
    }
    retail::bank(b, w, far - 5.);
    harbor::high_street(b, w, near, far);
}
