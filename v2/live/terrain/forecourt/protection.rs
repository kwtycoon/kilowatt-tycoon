//! Moulded rubber kerbs and sleeved steel bollards. Batch all the small
//! parts with the pavement, so a row of them adds no per-bay draw calls.
use super::*;
use bevy::{asset::RenderAssetUsages, mesh::Indices, render::render_resource::PrimitiveTopology};

fn quad(batch: &mut Batch, p: Vec3, vertices: [Vec3; 4], color: u32) {
    let [a, b, _, d] = vertices;
    let normal = (b - a).cross(d - a).normalize();
    let face = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_POSITION,
        vertices.map(|v| v.to_array()).to_vec(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![normal.to_array(); 4])
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_UV_0,
        vec![[0., 1.], [1., 1.], [1., 0.], [0., 0.]],
    )
    .with_inserted_indices(Indices::U32(vec![0, 1, 2, 0, 2, 3]));
    batch.add(face, p, Vec3::ONE, Quat::IDENTITY, color);
}

fn bolt(batch: &mut Batch, at: Vec3, size: f32) {
    for (level, height, radius, n, paint) in [
        (0., 0.004, 0.022, 12, 0x434344),
        (0.004, 0.004, 0.019, 12, 0xaba9a2),
        (0.008, 0.011, 0.014, 6, 0x8c8a83),
        (0.019, 0.002, 0.007, 6, 0x57585b),
    ] {
        batch.add(
            Cylinder::new(radius, height).mesh().resolution(n).build(),
            at + Vec3::Y * (level + height * 0.5) * size,
            Vec3::splat(size),
            Quat::IDENTITY,
            paint,
        );
    }
}

pub(in super::super) fn wheel_stop(b: &mut Block, p: Vec3) {
    // Bevel the ends as well as the load face. Keep the top of the actual
    // section identical to the profile used in the tyre clearance solver.
    let span = |y: f32| bay::HALF_SPAN - (y - 0.022).max(0.) * 0.96;
    let colors = [0x17191b, 0x383837, 0x2b2d2f, 0x454446, 0x38373b];
    for side in [-1., 1.] {
        for (i, edge) in bay::RUBBER.windows(2).enumerate() {
            let (w, y) = edge[0];
            let (d, h) = edge[1];
            let a = span(y);
            let c = span(h);
            let face = |x, y, z| vec3(x * side, y, z * side);
            quad(
                &mut b.walls,
                p,
                [face(-a, y, w), face(a, y, w), face(c, h, d), face(-c, h, d)],
                colors[i],
            );
            quad(
                &mut b.walls,
                p,
                [face(a, y, w), face(a, y, -w), face(c, h, -d), face(c, h, d)],
                colors[i],
            );
        }
    }
    let width = span(bay::CREST);
    let deck = p + Vec3::Y * bay::CREST;
    let top = |x, z| vec3(x, 0., z);
    quad(
        &mut b.walls,
        deck,
        [
            top(-width, 0.044),
            top(width, 0.044),
            top(width, -0.044),
            top(-width, -0.044),
        ],
        0x343337,
    );
    for k in -2..=2 {
        // Wrap the yellow inserts across the angled shoulders. Narrow black
        // grooves divide the facets and a pale strip catches low headlights.
        let x = k as f32 * 0.457;
        let length = if k == 0 { 0.232 } else { 0.191 };
        let shade = if k % 2 == 0 { 0xf0b329 } else { 0xe4a328 };
        for sign in [-1., 1.] {
            let apron = |u: f32, h: f32| {
                vec3(
                    x + sign * (u * length + 0.25 * (h - 0.055)),
                    h,
                    sign * (0.110 - 0.8 * (h - 0.032)),
                )
            };
            for (lo, hi, paint) in [(0.037, 0.071, shade), (0.073, 0.080, 0xffda74)] {
                quad(
                    &mut b.paint,
                    p,
                    [
                        apron(-0.5, lo),
                        apron(0.5, lo),
                        apron(0.5, hi),
                        apron(-0.5, hi),
                    ],
                    paint,
                );
            }
        }
        b.paint
            .block([p.x + x, deck.y, p.z], [length, 0.002, 0.073], shade);
    }
    for side in [-1., 1.] {
        for bolt_x in [0.235, 0.683] {
            let center = deck + Vec3::X * side * bolt_x;
            b.walls.post(
                center.x,
                center.z,
                deck.y - 0.003,
                deck.y + 0.001,
                0.033,
                0x0d1113,
            );
            bolt(&mut b.fixtures, center + Vec3::Y * 0.001, 0.53);
        }
    }
}

pub(super) fn guard(b: &mut Block, x: f32, z: f32) {
    let post = &mut b.fixtures;
    let at = |h| vec3(x, h, z);
    // Through-bolted mounting flange, removable boot, stainless breaks
    // and a double stripe below the domed press-fit weather cap.
    for (lo, hi, r, n, tint) in [
        (0.055, 0.073, 0.166, 20, 0x292d30),
        (0.073, 0.092, 0.158, 24, 0x696762),
        (0.092, 0.138, 0.096, 20, 0x3c4041),
        (0.138, 0.159, 0.100, 24, 0x838483),
        (0.159, 0.17, 0.091, 20, 0x20232a),
        (0.17, 0.213, 0.086, 24, 0xbe7111),
        (0.213, 0.825, 0.086, 24, 0xe59116),
        (0.825, 0.837, 0.087, 24, 0x543a24),
        (0.837, 0.870, 0.087, 24, 0xf3eee2),
        (0.870, 0.888, 0.086, 24, 0xd88919),
        (0.888, 0.958, 0.087, 24, 0xfff8e2),
        (0.958, 0.969, 0.087, 24, 0x583b1f),
        (0.969, 1.05, 0.086, 24, 0xeea81c),
        (1.05, 1.062, 0.085, 24, 0x745941),
        (1.062, 1.080, 0.088, 24, 0xeea11e),
    ] {
        post.add(
            Cylinder::new(r, hi - lo).mesh().resolution(n).build(),
            at((hi + lo) * 0.5),
            Vec3::ONE,
            Quat::IDENTITY,
            tint,
        );
    }
    post.add(
        Sphere::new(1.).mesh().uv(24, 8),
        at(1.079),
        vec3(0.088, 0.037, 0.088),
        Quat::IDENTITY,
        0xffba32,
    );
    for k in 0..4 {
        let (s, c) = (FRAC_PI_2 * (k as f32 + 0.5)).sin_cos();
        bolt(post, at(0.092) + vec3(s * 0.128, 0., c * 0.128), 1.);
    }
}
