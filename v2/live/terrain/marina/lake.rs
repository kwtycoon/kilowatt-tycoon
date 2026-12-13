//! A protected reach of Lake Ontario. Leave the middle of the horizon
//! open so the regatta reads in silhouette against the haze.
use super::*;

const GRANITE: [u32; 6] = [0x897867, 0xb4ab9a, 0x857765, 0x6c675d, 0xa7a493, 0xada393];

fn outcrop(b: &mut Block, rng: &mut StdRng, p: Vec3, radius: f32) {
    let rot = Quat::from_euler(
        EulerRot::YXZ,
        rng.random_range(0.0..TAU),
        rng.random_range(-0.41..0.21),
        rng.random_range(-0.16..0.33),
    );
    let shape = frustum(radius, radius * 0.61, radius * 1.146, 6);
    b.walls.add(
        shape,
        p,
        vec3(1.23, 1., 0.846),
        rot,
        GRANITE[rng.random_range(0..GRANITE.len())],
    );
}

fn breakwater(b: &mut Block, rng: &mut StdRng, a: Vec3, z: Vec3) {
    let count = (a.distance(z) / 1.79).ceil() as i32;
    let side = (z - a).normalize().cross(Vec3::Y);
    // Pale roadway above granite armour on a much darker splash line.
    beam(&mut b.stone, a, z, 2.794, 0.914, 0xb2a690);
    beam(
        &mut b.walls,
        a - Vec3::Y * 0.529,
        z - Vec3::Y * 0.529,
        4.02,
        1.126,
        0x464c46,
    );
    for i in 0..=count {
        for s in [-1., 1.] {
            let at = a.lerp(z, i as f32 / count as f32);
            let p = at + side * s * rng.random_range(1.88..2.76)
                - Vec3::Y * rng.random_range(0.27..0.51);
            let r = rng.random_range(0.784..1.203);
            outcrop(b, rng, p, r);
        }
    }
}

fn beacon(b: &mut Block, q: Vec3) {
    // Octagonal white timber light with a broad red lantern gallery.
    let mut light = Block::default();
    let b0 = &mut light;
    b0.stone
        .block([0., 0.337, 0.], [5.18, 0.822, 5.18], 0xb5ad9c);
    for (y0, y1, r0, r1, tint) in [
        (0.73, 1.381, 2.02, 1.942, 0x777469),
        (1.38, 6.73, 1.908, 1.225, 0xf5edd7),
        (6.72, 6.84, 1.32, 1.94, PORT),
        (6.83, 7.007, 1.94, 1.94, PORT),
        (6.99, 7.61, 1.098, 1.098, 0x9b291e),
        (7.61, 8.769, 1.012, 1.012, 0x364e54),
        (8.756, 8.913, 1.23, 1.23, PORT),
        (8.909, 9.683, 1.219, 0.146, PORT),
    ] {
        b0.paint.add(
            frustum(r0, r1, y1 - y0, 8),
            Vec3::Y * ((y0 + y1) * 0.5),
            Vec3::ONE,
            Quat::from_rotation_y(PI * 0.125),
            tint,
        );
    }
    let red = 0x8d201d;
    for i in 0..8 {
        let a = i as f32 * PI * 0.25;
        let dir = radial(a);
        let turn = Quat::from_rotation_y(FRAC_PI_2 - a);
        let post = radial(a + PI * 0.125);
        let next = radial(a - PI * 0.125);
        b0.fixtures
            .post(1.847 * post.x, 1.847 * post.z, 6.998, 7.963, 0.036, red);
        for y in [7.476, 7.937] {
            let lift = Vec3::Y * y;
            beam(
                &mut b0.fixtures,
                lift + post * 1.846,
                lift + next * 1.846,
                0.058,
                0.053,
                red,
            );
        }
        b0.lights.add(
            Cuboid::default().into(),
            dir * 0.937 + Vec3::Y * 8.18,
            vec3(0.643, 0.92, 0.031),
            turn,
            IVORY,
        );
        if i % 2 == 0 {
            let t = turn * Quat::from_rotation_x(-0.115);
            let at = dir * 1.396 + Vec3::Y * 4.631;
            b0.fixtures.add(
                Cuboid::default().into(),
                at,
                vec3(0.641, 1.03, 0.126),
                t,
                red,
            );
            b0.paint.add(
                Cuboid::default().into(),
                at + dir * 0.08,
                vec3(0.48, 0.87, 0.044),
                t,
                IRON,
            );
            b0.paint.add(
                Cuboid::default().into(),
                at + dir * 0.127,
                vec3(0.035, 0.881, 0.044),
                t,
                MILK,
            );
            b0.paint.add(
                Cuboid::default().into(),
                at + dir * 0.127,
                vec3(0.493, 0.043, 0.044),
                t,
                MILK,
            );
        }
    }
    b0.fixtures.post(0., 0., 9.51, 10.238, 0.044, IRON);
    b0.fixtures
        .block([0., 1.907, 1.735], [1.084, 2.329, 0.453], red);
    b0.fixtures
        .block([0., 3.133, 1.74], [1.34, 0.162, 0.796], IRON);
    for i in 0..3 {
        b0.stone.block(
            [0., 0.49 + 0.073 * i as f32, 2.371 - 0.22 * i as f32],
            [1.372, 0.264, 0.251],
            0x978b7b,
        );
    }
    turn_row(b, light, q, 0.259);
}

/// Flattened, wind-swept tiers of pine foliage keep the summer shore
/// irregular without requiring a full foreground tree for each island.
pub(super) fn pine(b: &mut Block, rng: &mut StdRng, root: Vec3, height: f32) {
    let a = rng.random_range(0.0..TAU);
    let lean = Vec3::X * height * rng.random_range(0.018..0.178);
    let at = |t: f32| root + lean * t * t + Vec3::Y * t * height;
    let mut limbs = [(Vec3::ZERO, 0.); 4];
    for (i, station) in limbs.iter_mut().enumerate() {
        let t = [0., 0.389, 0.726, 1.0][i];
        *station = (at(t), height * (0.024 - 0.021 * t));
    }
    b.walls.limb(&limbs, 5, 0x514035, a);
    const PINE: [u32; 5] = [0x263a29, 0x374e3a, 0x375336, 0x516838, 0x74884d];
    for i in 0..34 {
        let t = i as f32 / 34.;
        let yaw = a + i as f32 * 2.399 + 0.824 * t;
        let branch = at(0.315 + 0.662 * t);
        let reach = height * (0.32 - t * 0.207) * rng.random_range(0.81..1.31);
        let lift = 0.476 * t - 0.19 + rng.random_range(-0.237..0.189);
        let axis = (radial(yaw) + Vec3::Y * lift) * reach;
        let tilt = Quat::from_axis_angle(axis.normalize(), rng.random_range(-1.11..1.11));
        let width = tilt * axis.cross(Vec3::Y).normalize() * reach * 0.652;
        b.foliage.spray(
            branch,
            axis,
            width,
            Vec3::Y,
            PINE[(t * 3.88) as usize + i % 2],
            Spray::Fir,
            i % 4,
        );
    }
}

fn island(b: &mut Block, rng: &mut StdRng, p: Vec3, w: f32, d: f32, trees: usize) {
    for (rise, h, size, r, shade) in [
        (-0.471, 1.874, 1., 0.968, 0x69685c),
        (0.364, 0.976, 0.968, 0.872, 0x999281),
        (0.793, 0.872, 0.872, 0.724, 0x566135),
    ] {
        b.walls.add(
            frustum(1., r, h, 21),
            p + Vec3::Y * rise,
            vec3(w * size, 1., d * size),
            Quat::IDENTITY,
            shade,
        );
    }
    for i in 0..(w * 1.9) as usize {
        let yaw = TAU * i as f32 / (w * 1.9);
        let at = p + vec3(w * yaw.cos(), -0.19, d * yaw.sin());
        let size = rng.random_range(0.747..1.528);
        outcrop(b, rng, at, size);
    }
    for _ in 0..trees {
        let spot = p + vec3(
            rng.random_range(-0.65..0.65) * w,
            1.07,
            rng.random_range(-0.48..0.49) * d,
        );
        let h = rng.random_range(4.2..11.7);
        pine(b, rng, spot, h);
    }
}

fn limestone_tower(b: &mut Block, p: Vec3) {
    // The circular lakeside landmark with a red, seamed winter roof is
    // characteristic of Kingston's waterfront. A low ring of stone blocks
    // and a separate limestone cap give it a silhouette distinct from the light.
    for (bottom, top, r0, r1, tint) in [
        (0.9, 2.68, 7.324, 6.77, 0x887c69),
        (2.655, 8.8, 6.69, 6.16, 0xc2b8a6),
        (8.772, 9.443, 6.343, 6.343, 0xd1c6ab),
        (9.434, 9.657, 6.729, 6.699, 0x5c2926),
        (9.65, 13.167, 6.695, 0.2, 0xad4031),
    ] {
        let material = if bottom < 9. {
            &mut b.stone
        } else {
            &mut b.paint
        };
        material.add(
            frustum(r0, r1, top - bottom, 32),
            p + Vec3::Y * ((top + bottom) * 0.5),
            Vec3::ONE,
            Quat::IDENTITY,
            tint,
        );
    }
    for i in 0..24 {
        let t = i as f32 * TAU / 24.;
        let v = radial(t);
        beam(
            &mut b.fixtures,
            p + v * 6.71 + Vec3::Y * 9.68,
            p + Vec3::Y * 13.272,
            0.057,
            0.048,
            0x90312c,
        );
        if i % 3 == 0 {
            let rot = Quat::from_rotation_y(FRAC_PI_2 - t);
            b.fixtures.add(
                Cuboid::default().into(),
                p + v * 6.418 + Vec3::Y * 5.87,
                vec3(0.37, 1.029, 0.174),
                rot,
                0x352f2a,
            );
            b.stone.add(
                Cuboid::default().into(),
                p + v * 6.486 + Vec3::Y * 5.31,
                vec3(0.657, 0.122, 0.44),
                rot,
                0xb0a48e,
            );
        }
    }
    b.fixtures.post(p.x, p.z, 13.02, 13.59, 0.198, 0x55291b);
}

// A continuous rocky edge, dark understory and a broken stand of pines
// behind the islands. At this distance even a 7 m tree is only a few
// pixels high. Vary the outline and the light on its shoulders instead
// of drawing thousands of sub-pixel branches.
fn north_shore(b: &mut Block, rng: &mut StdRng) {
    let mut shore = Vec::with_capacity(421);
    for i in 0..=420 {
        let u = (i as f32 + rng.random_range(-0.24..0.24)) / 420.;
        let a = (u - 0.5) * 2.41;
        let axis = vec3(a.sin(), 0., -a.cos());
        let bend = 11.7 * (u * 22.).sin()
            + 6.1 * (u * 48.1).cos()
            + 2.6 * (u * 112.6).sin()
            + 1.27 * (u * 191.3).cos();
        let rise =
            3.9 + 1.04 * (u * 20.4).cos() + 0.81 * (u * 73.8).sin() + 0.66 * (u * 191.1).cos();
        let radius = 202. + bend + rng.random_range(-0.54..0.54);
        let shelf = axis * radius;
        let stone = rng.random_range(0.25..1.12);
        let low = rng.random_range(0.3..1.6);
        let high = rng.random_range(0.5..2.2);
        shore.push([
            shelf - Vec3::Y * 2.2,
            shelf + axis * 1.8 + Vec3::Y * stone,
            shelf + axis * 3.8 + Vec3::Y * (1.17 + low),
            shelf + axis * 9.4 + Vec3::Y * (rise + low),
            shelf + axis * 19. + Vec3::Y * (rise + high),
            shelf + axis * 41. - Vec3::Y * 1.5,
        ]);
        if rng.random_bool(0.74) {
            let h = rng.random_range(2.2..5.2);
            let spread = rng.random_range(1.25..2.81);
            let tip = shelf + axis * rng.random_range(7.4..18.) + Vec3::Y * (rise + 0.91 + h);
            let lean = Vec3::X * rng.random_range(-0.24..0.59);
            let evergreen = rng.random_bool(0.47);
            let shoulder = if evergreen { 0.21 } else { 0.84 };
            let crown = [
                (tip - Vec3::Y * (h + 1.87), spread * 0.64),
                (tip - Vec3::Y * (h * 0.76), spread),
                (tip - Vec3::Y * (h * 0.27) + lean * 0.7, spread * shoulder),
                (tip + lean, spread * 0.052),
            ];
            let tint = if evergreen {
                [0x263e35, 0x294337, 0x304537, 0x253b31]
            } else {
                [0x3b5336, 0x324832, 0x3a5131, 0x446039]
            };
            b.walls.limb(&crown, 4, tint[i % 4], u * 84.);
        }
    }
    for (k, shade) in [0x716e5c, 0x495038, 0x2d4331, 0x334e37, 0x304438]
        .into_iter()
        .enumerate()
    {
        let strip = shore.iter().map(|s| [s[k], s[k + 1]]).collect::<Vec<_>>();
        skin(&mut b.walls, &strip, vec3(0., 0.8, 0.6), shade);
    }
}

pub(super) fn coast(b: &mut Block, rng: &mut StdRng) {
    let mut islet = |p, w, d, trees| island(b, rng, p, w, d, trees);
    islet(vec3(-47., 0., -83.), 12.9, 8.6, 0);
    islet(vec3(67., 0., -153.), 49.6, 18.1, 40);
    islet(vec3(-129., 0., -112.), 37., 19.6, 27);
    islet(vec3(-19., 0., -227.), 68.7, 14., 32);
    limestone_tower(b, vec3(-47., 0., -83.));
    for t in 0..6 {
        pine(
            b,
            rng,
            vec3(-56. + 0.56 * t as f32, 0.94, -85.3),
            3.42 + 1.2 * (t % 3) as f32,
        );
    }
    let point = vec3(32., 0.217, -64.);
    breakwater(b, rng, point, vec3(123., 0.217, -51.));
    breakwater(b, rng, vec3(-56., 0.217, -63.), vec3(-139., 0.217, -47.6));
    beacon(b, point);
    for (p, color) in [
        (vec3(24., 0., -56.), 0x23684e),
        (vec3(-46., 0., -51.), PORT),
        (vec3(74., 0., -42.), GOLD),
        (vec3(-69., 0., -42.8), GOLD),
    ] {
        b.paint.add(
            frustum(0.438, 0.336, 0.714, 10),
            p - Vec3::Y * 0.383,
            Vec3::ONE,
            Quat::IDENTITY,
            color,
        );
        b.paint.add(
            frustum(0.154, 0.126, 0.875, 10),
            p + Vec3::Y * crate::live::mm(318),
            Vec3::ONE,
            Quat::IDENTITY,
            color,
        );
        ring(
            &mut b.fixtures,
            p + Vec3::Y * 0.444,
            Vec3::Y,
            0.147,
            0.036,
            MILK,
        );
    }
    north_shore(b, rng);
}
