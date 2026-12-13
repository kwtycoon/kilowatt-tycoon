//! Static detailing in metres. The game still owns the original 4 m cells,
//! cabinet anchors, driveable graph and picking surfaces.
use super::*;
use crate::live::bay;
use std::f32::consts::{FRAC_PI_2, TAU};
mod protection;
mod reserve;
pub(super) use protection::wheel_stop;

const STRIPE: u32 = 0xe9e6d8;
const OCHRE: u32 = 0xf5ac25;
// The front corner of a turning pickup swings to 4.12 m before it
// reverses into the curbside row. Leave pavement under the entire arc.
const RECESS: f32 = 2.28;
#[cfg(test)]
use kilowatt_tycoon::helpers::parking::{HEAD, MOUTH};

fn seed(i: i32, j: i32) -> StdRng {
    StdRng::seed_from_u64((i as u64 * 3571 + j as u64 * 2381) ^ 7159)
}

// Two triangles per paint stroke, rather than six faces casting a raised shadow.
fn line(b: &mut Batch, a: Vec3, c: Vec3, width: f32, rgb: u32) {
    let v = c - a;
    b.add(
        Rectangle::new(v.length(), width).into(),
        (a + c) * 0.5,
        Vec3::ONE,
        Quat::from_rotation_y(-v.z.atan2(v.x)) * Quat::from_rotation_x(-FRAC_PI_2),
        rgb,
    );
}

// UV1 is measured in metres from the bay centre. Positive V points to the
// dispenser in either row. Combine every stall into one draw call.
fn seal(berths: &mut Batch, center: Vec3, sign: f32, head: f32, mouth: f32) {
    let offset = 0.5 * (head - mouth);
    let mut panel = Mesh::from(Rectangle::new(2. * bay::HALF_WIDTH, head + mouth));
    let positions = panel
        .attribute(Mesh::ATTRIBUTE_POSITION)
        .unwrap()
        .as_float3()
        .unwrap();
    let local = positions
        .iter()
        .map(|p| [p[0], offset + p[1]])
        .collect::<Vec<_>>();
    panel.insert_attribute(Mesh::ATTRIBUTE_UV_1, local);
    let yaw = if sign > 0. { std::f32::consts::PI } else { 0. };
    berths.add(
        panel,
        center + vec3(0., 0.0045, sign * offset),
        Vec3::ONE,
        Quat::from_rotation_y(yaw) * Quat::from_rotation_x(-FRAC_PI_2),
        0xffffff,
    );
}

fn plug(b: &mut Batch, p: Vec3, sign: f32) {
    // The blades point to the supply side on both bay orientations.
    let at = |x: f32, z: f32| p + vec3(x * sign * 1.16, 0.011, z * sign * 1.16);
    let mut path = |points: &[(f32, f32)]| {
        for pair in points.windows(2) {
            let a = at(pair[0].0, pair[0].1);
            let c = at(pair[1].0, pair[1].1);
            let tangent = (c - a).normalize() * 0.019;
            line(b, a - tangent, c + tangent, 0.084, STRIPE);
        }
    };
    path(&[
        (-0.41, 0.31),
        (0.41, 0.31),
        (0.41, 0.03),
        (0.375, -0.12),
        (0.29, -0.22),
        (0.15, -0.29),
        (0.074, -0.29),
        (0.074, -0.39),
        (-0.074, -0.39),
        (-0.074, -0.29),
        (-0.15, -0.29),
        (-0.29, -0.22),
        (-0.375, -0.12),
        (-0.41, 0.03),
        (-0.41, 0.31),
    ]);
    for x in [-0.205, 0.205] {
        path(&[(x, 0.31), (x, 0.59)]);
    }
    path(&[
        (0., -0.39),
        (0., -0.49),
        (0.04, -0.58),
        (0.12, -0.62),
        (0.33, -0.62),
        (0.41, -0.67),
    ]);
    // Two strokes cut a lightning flash in the open centre.
    path(&[
        (-0.079, 0.192),
        (0.045, 0.022),
        (-0.052, 0.022),
        (0.072, -0.156),
    ]);
}

// Open corners leave the direction of approach unrestricted. Keep the
// clock and brackets on the same flush paint layer as the charging bays.
pub(super) fn waiting_space(paint: &mut Batch, p: Vec3) {
    let amber = 0xe6b454;
    let center = p + Vec3::Y * 0.011;
    let at = |x, z| center + vec3(x, 0., z);
    for sx in [-1., 1.] {
        for sz in [-1., 1.] {
            let (x, z) = (1.518 * sx, 1.518 * sz);
            line(paint, at(x, 1.461 * sz), at(x, 0.819 * sz), 0.114, amber);
            line(paint, at(1.575 * sx, z), at(0.819 * sx, z), 0.114, amber);
        }
    }
    paint.add(
        Annulus::new(0.533, 0.642).into(),
        center,
        Vec3::ONE,
        Quat::from_rotation_x(-FRAC_PI_2),
        amber,
    );
    line(paint, at(0., -0.417), at(0., 0.048), 0.103, amber);
    line(paint, center, at(0.283, 0.166), 0.103, amber);
}

pub(super) fn stall(
    b: &mut Block,
    berths: &mut Batch,
    grid: &SiteGrid,
    i: i32,
    j: i32,
    p: Vec3,
    kind: SiteArchetype,
) {
    let t = grid.get_content(i, j);
    let sign = if t == ParkingBaySouth { -1. } else { 1. };
    let (head, mouth) = stall_extent(grid, i, j, kind);
    let at = |u: f32, v: f32| p + vec3(u, 0.009, v * sign);
    let mut rng = seed(i, j);
    for s in [-1., 1.] {
        let x = s * bay::HALF_WIDTH;
        line(&mut b.paint, at(x, -mouth), at(x, head), 0.113, STRIPE);
        // A few dark chips in the paint concentrate along the wheel path.
        for _ in 0..9 {
            let u = x + rng.random_range(-0.05..0.05);
            let v = rng.random_range(-mouth..head - 0.18);
            let length = rng.random_range(0.026..0.137);
            let lift = Vec3::Y * 0.002;
            line(
                &mut b.paint,
                at(u, v) + lift,
                at(u + 0.008, v + length) + lift,
                rng.random_range(0.007..0.026),
                0x86837d,
            );
        }
    }
    line(
        &mut b.paint,
        at(-1.812, head),
        at(1.812, head),
        0.112,
        STRIPE,
    );
    let (paint, weight) = match kind {
        SiteArchetype::FleetDepot => (OCHRE, 0.278),
        SiteArchetype::ScooterHub => (0x33b2aa, 0.199),
        _ => (STRIPE, 0.112),
    };
    // An open threshold identifies the entrance at a glance. A full
    // cross-stripe on each end made the free sites read as closed boxes.
    if t.is_parking() {
        seal(berths, p, sign, head, mouth);
        for side in [-1., 1.] {
            let edge = -mouth + 0.5 * (weight - 0.112);
            line(
                &mut b.paint,
                at(1.812 * side, edge),
                at(1.184 * side, edge),
                weight,
                paint,
            );
            line(
                &mut b.paint,
                at(1.504 * side, 0.16),
                at(1.504 * side, 1.94_f32.min(head - 0.12)),
                0.059,
                paint,
            );
            for step in 0..4 {
                let v = 0.23 + 0.385 * step as f32;
                line(
                    &mut b.paint,
                    at(1.512 * side, v),
                    at(1.707 * side, v + 0.194),
                    0.064,
                    paint,
                );
            }
        }
    } else {
        line(
            &mut b.paint,
            at(-1.812, -mouth),
            at(1.812, -mouth),
            weight,
            paint,
        );
    }
    if kind == SiteArchetype::FleetDepot && mouth > 4. {
        for side in [-1., 1.] {
            line(
                &mut b.paint,
                at(side * 0.785, -mouth + 0.509),
                at(0., -mouth + 1.132),
                0.167,
                STRIPE,
            );
            line(
                &mut b.paint,
                at(side * 1.517, -mouth + 0.456),
                at(side * 1.517, -mouth + 2.791),
                0.102,
                OCHRE,
            );
        }
    } else if kind == SiteArchetype::ScooterHub {
        // Short teal registration marks for scooters inside the universal bay.
        for side in [-1., 1.] {
            for rank in [-1., 1.] {
                let along = 1.296 * rank;
                line(
                    &mut b.paint,
                    at(side * 0.873, along),
                    at(side * 0.431, along),
                    0.105,
                    paint,
                );
                line(
                    &mut b.paint,
                    at(side * 0.873, along),
                    at(side * 0.873, rank * 0.729),
                    0.105,
                    paint,
                );
            }
        }
    }
    if t.is_parking() {
        plug(&mut b.paint, p - Vec3::Z * sign * 0.35, sign);
        let pad = grid.get_content(i, j + if sign > 0. { -1 } else { 1 });
        if pad != WheelStop {
            wheel_stop(b, p + Vec3::Z * sign * bay::STOP);
        }
    }
}

fn drain(b: &mut Block, p: Vec3) {
    let (x, z) = (p.x, p.z);
    b.fixtures
        .block([x, 0.004, z], [0.77, 0.008, 0.429], 0x46433e);
    b.walls
        .block([x, 0.009, z], [0.719, 0.004, 0.376], 0x161a1c);
    for i in -7..=7 {
        b.fixtures.block(
            [x + 0.047 * i as f32, 0.013, z],
            [0.021, 0.009, 0.369],
            0x635f58,
        );
    }
    b.fixtures
        .block([x, 0.014, z], [0.725, 0.008, 0.033], 0x655d54);
    for s in [-1., 1.] {
        b.foliage.maple(
            p + vec3(s * 0.29, 0.021, 0.16 * s),
            s * 1.2,
            0.119,
            0xca7524,
        );
    }
}

pub(super) fn island(b: &mut Block, grid: &SiteGrid, i: i32, j: i32, p: Vec3) {
    let (x, z) = (p.x, p.z);
    let sign = if grid.get_content(i, j + 1) == ParkingBayNorth {
        -1.
    } else {
        1.
    };
    // Exposed slab lip, a dark expansion joint and a level seat matching
    // equipment.rs. All detailing stays within the single existing pad.
    b.walls.block([x, 0.007, z], [3.36, 0.014, 1.87], 0x464341);
    b.stone.block([x, 0.027, z], [3.302, 0.041, 1.81], 0x928d87);
    b.stone
        .block([x, 0.041, z], [3.245, 0.028, 1.758], 0xbeb9b1);
    for s in [-1., 1.] {
        protection::guard(b, x + bay::POST.x * s, z + sign * bay::POST.y);
        b.walls
            .block([x + 0.854 * s, 0.055, z], [0.012, 0.003, 1.748], 0x746e66);
        b.paint
            .block([x + 1.579 * s, 0.055, z], [0.068, 0.004, 1.643], 0xe5b354);
        b.paint.block(
            [x + 1.318 * s, 0.055, z + sign * 0.781],
            [0.455, 0.004, 0.062],
            0xe5b354,
        );
    }
    if grid
        .get_tile(i, j)
        .is_some_and(|t| t.charger_type.is_none())
    {
        // Recessed mounting flange below the build-mode guide (y=0.125).
        b.fixtures.post(x, z, 0.054, 0.066, 0.544, 0x4c5556);
        b.fixtures.post(x, z, 0.066, 0.075, 0.464, 0xa2a7a1);
        b.fixtures.post(x, z, 0.075, 0.079, 0.374, 0x2e363b);
        for n in 0..6 {
            let (s, c) = (n as f32 * TAU / 6.).sin_cos();
            b.fixtures
                .post(x + s * 0.419, z + c * 0.419, 0.076, 0.092, 0.032, 0xddd8c4);
        }
        for side in [-1., 1.] {
            b.windows.block(
                [x + side * 0.782, 0.062, z],
                [0.084, 0.022, 0.869],
                0xf8d987,
            );
        }
    }
    if (i / 2 + j) % 2 == 0 {
        drain(b, p + vec3(-0.82, 0., -1.465 * sign));
    }
}

// Keep the bumper clear of a grass verge. Include the intervening drive
// tiles so a bank of stalls has a single, continuous curb.
fn setback(grid: &SiteGrid, i: i32, j: i32, dy: i32) -> f32 {
    let facing = if dy > 0 {
        ParkingBaySouth
    } else {
        ParkingBayNorth
    };
    let next = grid.get_content(i, j + dy);
    if next == facing
        || (next == Lot
            && [-1, 1]
                .iter()
                .any(|dx| grid.get_content(i + dx, j + dy) == facing))
    {
        RECESS
    } else {
        0.
    }
}

fn planting(b: &mut Block, rng: &mut StdRng, p: Vec3, out: Vec3, along: Vec3) {
    let center = p - out * 0.82 + Vec3::Y * 0.067;
    let span = if along.x == 0. {
        [1.04, 0.034, 3.987]
    } else {
        [3.987, 0.034, 1.04]
    };
    b.walls
        .block((center - Vec3::Y * 0.012).to_array(), span, 0x392d28);
    for _ in 0..102 {
        let at =
            center + along * rng.random_range(-1.97..1.97) + out * rng.random_range(-0.48..0.48);
        let chips = [0x38251b, 0x4b3028, 0x674736, 0x332317, 0x805031, 0x8e6629];
        b.foliage.maple(
            at + Vec3::Y * 0.007,
            rng.random_range(0.0..TAU),
            rng.random_range(0.075..0.248),
            chips[rng.random_range(0..chips.len())],
        );
    }
    let phase = rng.random_range(-0.25..0.25);
    let h = rng.random_range(0.42..0.74);
    shrubs(b, rng, center + along * (phase + 0.68), 0.42, h);
    // Fountain grass, ochre seed heads, drifts of red groundcover.
    let palette = if rng.random_bool(0.38) {
        FALL[0]
    } else {
        FALL[2]
    };
    for n in 0..25 {
        let offset = (n % 13) as f32 * 0.295 - 1.77 + rng.random_range(-0.085..0.085);
        let origin = center
            + along * offset
            + out * (if n < 13 { -0.22_f32 } else { 0.22 } + rng.random_range(-0.17..0.17));
        for k in 0..24 {
            let angle = k as f32 * 2.4 + origin.z;
            let pitch = rng.random_range(0.18..1.53);
            let length = rng.random_range(0.146..0.432);
            let width = if n % 3 == 0 { 0.019 } else { 0.071 };
            b.foliage.blade(
                origin,
                angle,
                pitch,
                length,
                width,
                palette[rng.random_range(0..6)],
            );
        }
    }
    // Mounds of small late-season flowers between the taller stems.
    let petals = if rng.random_bool(0.5) {
        0xf5b128
    } else {
        0xdd5220
    };
    for k in 0..29 {
        let a = k as f32 * 2.4;
        let radius = (k as f32 / 29.).sqrt();
        let base =
            center + along * (-1.43 + 0.4 * a.cos() * radius) + out * (0.32 * a.sin() * radius);
        let height = 0.46 - 0.19 * radius.powi(2) + rng.random_range(-0.041..0.041);
        b.foliage.blade(base, a, 1.49, height, 0.035, 0x425428);
        for (h, &tone) in FALL[2][..5].iter().enumerate() {
            let y = height * h as f32 / 6.3;
            b.foliage.blade(
                base + Vec3::Y * y,
                a + 2.3 * h as f32,
                0.32,
                0.142,
                0.057,
                tone,
            );
        }
        let tip = base + Vec3::Y * height;
        for petal in 0..8 {
            b.foliage
                .blade(tip, a + petal as f32 * 2.4, 0.36, 0.076, 0.031, petals);
        }
        b.foliage.maple(tip + Vec3::Y * 0.012, a, 0.053, 0xffdd88);
    }
    for k in 0..19 {
        let angle = k as f32 * 2.4;
        let origin = center - along * 0.74 + vec3(0.15 * angle.sin(), 0., 0.15 * angle.cos());
        let length = rng.random_range(0.39..0.72);
        let pitch = rng.random_range(0.90..1.47_f32);
        let tip = origin
            + vec3(
                pitch.cos() * angle.cos(),
                pitch.sin(),
                pitch.cos() * angle.sin(),
            ) * length;
        b.foliage
            .blade(origin, angle, pitch, length, 0.012, 0xaba054);
        b.foliage
            .blade(tip, angle, pitch - 0.3, 0.132, 0.021, 0xe5ba6c);
    }
}

pub(super) fn verge(
    b: &mut Block,
    lawn: &mut Batch,
    grid: &SiteGrid,
    i: i32,
    j: i32,
    p: Vec3,
    kind: SiteArchetype,
) {
    let north = setback(grid, i, j, 1);
    let south = setback(grid, i, j, -1);
    let depth = 4. - north - south;
    let center = p + Vec3::Z * (north - south) * 0.5;
    let mut rng = seed(i, j);
    // Phoenix reserves the unbuilt area as compacted aggregate. Surface
    // dressing follows live cell occupancy so equipment replaces it cleanly.
    let desert = kind == SiteArchetype::FleetDepot;
    let tint = if desert {
        0xe9e3de
    } else if kind == SiteArchetype::ScooterHub {
        0xc8f8d8
    } else if i % 2 == 0 {
        0xd6ebe5
    } else {
        0xdaf0e8
    };
    lawn.block(center.to_array(), [4., 0.098, depth], tint);
    if depth > 3.95 {
        reserve::edges(b, grid, (i, j), p, kind);
    }
    let tufts = if desert {
        if i == 0 || j == 0 || i == grid.width - 1 {
            rng.random_range(2..6)
        } else {
            usize::from(rng.random_bool(0.17))
        }
    } else {
        16
    };
    let colors = if desert {
        [0x7c6137, 0x91783d, 0xa8824b, 0xac9150, 0xcda773, 0xe1c692]
    } else {
        FALL[2]
    };
    for _ in 0..tufts {
        let extent = depth * 0.5 - 0.18;
        let at = center
            + vec3(
                rng.random_range(-1.78..1.78),
                0.051,
                rng.random_range(-extent..extent),
            );
        for k in 0..6 {
            b.foliage.blade(
                at,
                k as f32 * 2.4 + at.z,
                rng.random_range(0.29..1.32),
                rng.random_range(0.061..0.136),
                0.018,
                colors[rng.random_range(0..5)],
            );
        }
    }
    for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
        let next = grid.get_content(i + dx, j + dy);
        if !grid.is_valid(i + dx, j + dy) || matches!(next, Empty | Grass) {
            continue;
        }
        let out = vec3(dx as f32, 0., -dy as f32);
        let along = vec3(-out.z, 0., out.x);
        let face = center + out * (if dx == 0 { depth * 0.5 } else { 2. });
        if desert && dy == 1 && next.is_public_road() && reserve::crossing(b, i, grid.width, face) {
            continue;
        }
        let span = if dx == 0 { 4. } else { depth };
        let size = if dx == 0 {
            [0.986, 0.152, 0.211]
        } else {
            [0.211, 0.152, span * 0.25 - 0.014]
        };
        for n in 0..4 {
            let mid = face + along * (n as f32 - 1.5) * span * 0.25 - out * 0.106;
            b.stone.block(
                (mid + Vec3::Y * 0.063).to_array(),
                size,
                if rng.random_bool(0.6) {
                    0xc4bbac
                } else {
                    0xb6ad9d
                },
            );
        }
        if dx == 0 && setback(grid, i, j, dy) > 0. {
            for side in [-1, 1] {
                if matches!(grid.get_content(i + side, j), Empty | Grass)
                    && setback(grid, i + side, j, dy) == 0.
                {
                    let mid = face + Vec3::X * (side as f32 * 2.102) + out * (0.5 * RECESS);
                    b.stone.block(
                        (mid + Vec3::Y * 0.061).to_array(),
                        [0.201, 0.151, RECESS - 0.016],
                        0xb9afa0,
                    );
                }
            }
        }
        if desert {
            continue;
        }
        let garden = (next.is_parking() || matches!(next, Lot | ChargerPad)) && span >= 3.9;
        if garden {
            planting(b, &mut rng, face, out, along);
        }
        if kind == SiteArchetype::ScooterHub {
            continue;
        }
        for _ in 0..if garden { 32 } else { 12 } {
            let t = rng.random_range(-0.475..0.475);
            let pos = if garden && rng.random_bool(0.5) {
                face + out * rng.random_range(0.13..0.42) + Vec3::Y * 0.012
            } else {
                face - out * rng.random_range(0.34..0.89)
                    + Vec3::Y * if garden { 0.074 } else { 0.052 }
            };
            b.foliage.maple(
                pos + along * (span * t),
                rng.random_range(0.0..TAU),
                rng.random_range(0.084..0.165),
                FALL[rng.random_range(0..2)][rng.random_range(1..6)],
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tyre_marks_register_to_both_rows_of_stops_in_a_single_mesh() {
        let mut b = Batch::default();
        for sign in [-1., 1.] {
            seal(&mut b, vec3(8., 0., -4. * sign), sign, HEAD, MOUTH);
        }
        let mesh = b.0.unwrap();
        let points = mesh
            .attribute(Mesh::ATTRIBUTE_POSITION)
            .unwrap()
            .as_float3()
            .unwrap();
        let Some(bevy::mesh::VertexAttributeValues::Float32x2(marks)) =
            mesh.attribute(Mesh::ATTRIBUTE_UV_1)
        else {
            panic!("the asphalt shader requires metre coordinates");
        };
        assert_eq!(marks.len(), 8);
        for (&[x, _, z], &[u, v]) in points.iter().zip(marks) {
            assert!(((x - 8.).abs() - u.abs()).abs() < 0.0001);
            assert!((4. - z.abs() - v).abs() < 0.0001);
            assert!((v - HEAD).abs() < 0.0001 || (v + MOUTH).abs() < 0.0001);
        }
    }

    #[test]
    fn waiting_paint_fits_inside_one_tile() {
        let mut paint = Batch::default();
        let center = vec3(-30., 0., 4.);
        waiting_space(&mut paint, center);
        let mesh = paint.0.unwrap();
        let points = mesh
            .attribute(Mesh::ATTRIBUTE_POSITION)
            .unwrap()
            .as_float3()
            .unwrap();
        for &point in points {
            let delta = Vec3::from(point) - center;
            assert!(delta.x.abs() < 2. && delta.z.abs() < 2.);
            assert!((0.01..0.012).contains(&delta.y));
        }
    }

    #[test]
    fn stripes_clear_the_curb_and_the_pad_on_both_sides() {
        for (bay, dy) in [(ParkingBaySouth, 1), (ParkingBayNorth, -1)] {
            let mut grid = SiteGrid::new(8, 10);
            grid.set_tile_content(3, 4, bay);
            grid.set_tile_content(3, 4 + dy, ChargerPad);
            let (head, mouth) = stall_extent(&grid, 3, 4, SiteArchetype::ParkingLot);
            let curb = 2. + setback(&grid, 3, 4 - dy, dy);
            assert!(mouth + 0.056 < curb);
            assert!(head + 0.056 < 4. - 1.87 * 0.5);
            assert!(head + mouth > 5.2);
            grid.set_tile_content(3, 4 - dy, TransformerPad);
            assert!(stall_extent(&grid, 3, 4, SiteArchetype::ParkingLot).1 + 0.056 < 2.);
        }
    }
}
