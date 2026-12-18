//! The lower square and uphill promenade. Only the clock hands and the
//! travelling cabins have their own transforms. Trim joins the shop meshes.
use super::*;

pub(super) fn build(set: &mut Resort, b: &mut Block, snow: &mut Surface) {
    clock(b).spawn(set.parent, set.meshes, set.materials);
    walk(b, snow);
    for p in [
        vec3(21.4, 3.59, -41.1),
        vec3(39.8, 3.61, -40.1),
        vec3(-52., 3.57, -40.),
        vec3(31., 4.15, -53.),
    ] {
        set.parent.spawn((
            PointLight {
                intensity: 60600.,
                range: 8.92,
                radius: 0.38,
                color: lot::color(0xffb462),
                ..default()
            },
            Transform::from_translation(p),
        ));
    }
}

fn clock(b: &mut Block) -> Clock {
    let p = DIAL;
    let ledge = |b: &mut Batch, h: f32, width: f32, t: f32, col| {
        b.block((p + Vec3::Y * h).to_array(), [width, t, width], col);
    };
    ledge(&mut b.timber, -2.29, 3.97, 4.82, 0xf1aa43);
    ledge(&mut b.timber, 2.203, 3.151, 3.96, 0xf6c761);
    for (y, w, h, tint) in [
        (-3.98, 4.74, 0.295, LINEN),
        (-0.018, 4.37, 0.391, RED),
        (0.224, 4.45, 0.154, SNOW),
        (0.46, 3.73, 0.289, LINEN),
        (3.682, 3.72, 0.299, LINEN),
        (3.962, 4.41, 0.29, GREEN),
        (4.19, 4.94, 0.213, LINEN),
    ] {
        ledge(&mut b.walls, y, w, h, tint);
    }
    for s in [-1., 1.] {
        for t in [-1., 1.] {
            b.walls.block(
                (p + vec3(s * 1.487, 2.08, t * 1.487)).to_array(),
                [0.41, 3.48, 0.41],
                LINEN,
            );
            b.walls.block(
                (p + vec3(s * 1.843, -2.02, t * 1.843)).to_array(),
                [0.421, 4.05, 0.421],
                LINEN,
            );
        }
    }
    for side in 0..4 {
        let q = Quat::from_rotation_y(side as f32 * FRAC_PI_2);
        for x in [-0.5, 0.5] {
            let at = p + q * vec3(x, -1.907, 2.01);
            b.walls.add(
                Cuboid::default().into(),
                at,
                vec3(0.882, 2.204, 0.115),
                q,
                LINEN,
            );
            b.windows.add(
                Cuboid::default().into(),
                at + q * Vec3::Z * 0.072,
                vec3(0.684, 2.029, 0.094),
                q,
                GOLD,
            );
            for y in -3..=3 {
                b.fixtures.add(
                    Cuboid::default().into(),
                    at + q * vec3(0., y as f32 * 0.251, 0.151),
                    vec3(0.723, 0.127, 0.151),
                    q * Quat::from_rotation_x(0.252),
                    GREEN,
                );
            }
        }
    }
    // A low kicked eave, steep standing-seam roof and lantern. Square
    // sections share a corner so the copper ridges meet at each bend.
    let mut last = (4.27, 3.75);
    for (h, r, color) in [
        (4.61, 3.22, RED),
        (4.78, 2.99, SNOW),
        (5.38, 2.37, RED),
        (8.36, 0.974, RED),
        (8.61, 1.211, LINEN),
        (8.77, 1.23, SNOW),
        (9.85, 0.804, GREEN),
        (10.073, 1.1, SNOW),
        (11.66, 0.041, RED),
    ] {
        let (lo, lr) = last;
        let roof = bevy::math::primitives::ConicalFrustum {
            radius_bottom: lr,
            radius_top: r,
            height: h - lo,
        }
        .mesh()
        .resolution(4)
        .build();
        b.paint.add(
            roof,
            p + Vec3::Y * ((lo + h) * 0.5),
            Vec3::ONE,
            Quat::from_rotation_y(PI * 0.25),
            color,
        );
        if color == RED {
            for s in [-1., 1.] {
                for t in [-1., 1.] {
                    let dir = vec3(s, 0., t).normalize();
                    b.fixtures.rod(
                        p + dir * lr + Vec3::Y * lo,
                        p + dir * r + Vec3::Y * h,
                        0.051,
                        0xcf7346,
                    );
                }
            }
        }
        last = (h, r);
    }
    let top = p + Vec3::Y * 11.87;
    b.fixtures
        .post(p.x, p.z, top.y - 0.4, top.y + 1.32, 0.046, IRON);
    b.paint.add(
        Sphere::new(0.204).mesh().ico(1).unwrap(),
        top,
        Vec3::ONE,
        Quat::IDENTITY,
        GOLD,
    );
    b.fixtures
        .block((top + Vec3::Y * 0.82).to_array(), [1.97, 0.065, 0.07], IRON);
    b.paint.add(
        Triangle3d::new(
            vec3(-0.33, -0.267, 0.),
            vec3(0.33, 0., 0.),
            vec3(-0.33, 0.267, 0.),
        )
        .into(),
        top + vec3(1.042, 0.823, 0.),
        Vec3::ONE,
        Quat::IDENTITY,
        GOLD,
    );
    Clock::dials(b, p, true)
}

fn lamp(b: &mut Block, p: Vec3) {
    let at = |y| p + Vec3::Y * y;
    for (lo, hi, r, tint) in [
        (0., 0.54, 0.137, IRON),
        (0.51, 3.19, 0.063, IRON),
        (2.82, 2.975, 0.13, GOLD),
    ] {
        b.fixtures.rod(at(lo), at(hi), r, tint);
    }
    b.lights
        .block(at(3.385).to_array(), [0.316, 0.538, 0.316], 0xffe0ad);
    b.fixtures
        .block(at(3.075).to_array(), [0.47, 0.097, 0.47], IRON);
    for i in [-1., 1.] {
        for j in [-1., 1.] {
            b.fixtures.block(
                (at(3.36) + vec3(i * 0.158, 0., j * 0.158)).to_array(),
                [0.035, 0.652, 0.035],
                IRON,
            );
        }
    }
    for (y, r, c) in [(3.772, 0.451, IRON), (3.869, 0.411, SNOW)] {
        b.walls.add(
            Cone::new(r, 0.354).mesh().resolution(4).build(),
            at(y),
            Vec3::ONE,
            Quat::from_rotation_y(0.25 * PI),
            c,
        );
    }
}

fn garland(b: &mut Block, start: Vec3, end: Vec3) {
    let count = (start.distance(end) * 2.45).round() as i32;
    let mut a = start;
    for i in 1..=count {
        let u = i as f32 / count as f32;
        let p = start.lerp(end, u) - Vec3::Y * (3.3 * u * (1. - u));
        b.fixtures.rod(a, p, 0.016, IRON);
        b.lights.add(
            Sphere::new(0.064).mesh().ico(0).unwrap(),
            p - Vec3::Y * 0.058,
            Vec3::ONE,
            Quat::IDENTITY,
            0xffd69e,
        );
        a = p;
    }
}

fn walk(b: &mut Block, snow: &mut Surface) {
    let z0 = -35.37;
    // Clear pavers in front of the bakery, with a band of light aggregate.
    b.stone
        .block([30.84, -0.096, -38.63], [28.68, 0.203, 6.55], 0xc49d87);
    b.stone
        .block([-59.72, -0.098, -38.37], [34.83, 0.199, 6.04], 0xd2b39d);
    let p = |side: f32, z: f32| vec3(LANE + side, hill(z), z);
    for j in 0..=28 {
        let a = -41.67 - 2. * j as f32;
        let z = a - 2.;
        let angle = ((hill(z) - hill(a)) / 2.).atan();
        for (x, w, col) in [
            (-3.96, 2.68, 0xd4b69e),
            (0., 5.16, 0x98847b),
            (3.96, 2.68, 0xd4b69e),
        ] {
            b.stone.add(
                Cuboid::default().into(),
                p(x, a).lerp(p(x, z), 0.5) - Vec3::Y * 0.064,
                vec3(w, 0.192, 2.004 / angle.cos()),
                Quat::from_rotation_x(angle),
                col,
            );
        }
    }
    let mut prev: Option<[Vec3; 2]> = None;
    for j in 0..=6 {
        let z = -43. - j as f32 * 8.;
        let posts = [p(-3.47, z), p(3.47, z)];
        for at in posts {
            lamp(b, at);
        }
        if let Some([left, right]) = prev {
            for (a, b1) in [(left, posts[0]), (right, posts[1])] {
                garland(b, a + Vec3::Y * 3.57, b1 + Vec3::Y * 3.57);
            }
        }
        prev = Some(posts);
    }
    for (x, z) in [
        (18.13, -36.36),
        (43.52, -36.42),
        (-43.5, -35.68),
        (-59.1, -35.73),
        (-68., -34.89),
    ] {
        lamp(b, vec3(x, 0., z));
    }
    for (x, z, w) in [
        (21.68, z0, 5.71),
        (39.47, z0, 8.49),
        (-50.88, z0, 12.48),
        (-64.36, z0, 6.39),
    ] {
        bank(
            snow,
            vec3(x - w * 0.5, 0., z),
            vec3(x + w * 0.5, 0., z),
            0.57,
            0.562,
        );
    }
    for x in [-68., -57., -46.] {
        let start = vec3(x, 4.712, -40.);
        b.fixtures.post(x, start.z, 0., 4.911, 0.063, IRON);
        if x < -46. {
            garland(b, start, start + Vec3::X * 11.);
        }
    }
}
