//! Dressing for the undeveloped parts of a station. All of this belongs to
//! the tile below it, so placing a real utility clears the ground immediately.
//! Keep the centre free and preserve sightlines over the outer boundary.
use super::*;

const SOIL: f32 = 0.049;
const GALV: u32 = 0x667070;

// Steel security panels with a low kick rail, pressed caps and corner bolts.
// Short independent sections leave clean breaks at utility installations.
fn panel(b: &mut Block, base: Vec3, along: Vec3, high: bool) {
    let top = if high { 1.42 } else { 0.74 };
    let bar = |t: f32, y: f32| base + along * t + Vec3::Y * y;
    for t in [-1.944, 1.944] {
        let p = bar(t, 0.);
        b.stone.block(
            (p + Vec3::Y * 0.036).to_array(),
            [0.164, 0.092, 0.164],
            0x9b9183,
        );
        b.fixtures
            .block(bar(t, top * 0.5).to_array(), [0.079, top, 0.079], 0x3c4649);
        b.fixtures
            .block(bar(t, top).to_array(), [0.102, 0.051, 0.102], GALV);
        if high {
            b.paint.block(
                bar(t, top - 0.158).to_array(),
                [0.085, 0.093, 0.085],
                0xe68a2d,
            );
        }
    }
    for y in [0.205, top - 0.068] {
        b.fixtures.rod(bar(-1.94, y), bar(1.94, y), 0.026, GALV);
    }
    let count = if high { 28 } else { 18 };
    for i in 0..count {
        let t = 3.87 * ((i as f32 + 0.5) / count as f32 - 0.5);
        b.fixtures.block(
            bar(t, 0.5 * top + 0.066).to_array(),
            [0.022, top - 0.148, 0.022],
            0x495153,
        );
    }
}

fn scrub(b: &mut Block, center: Vec3, rng: &mut StdRng) {
    // Windblown stones around the roots and dry grass at their shaded edges.
    for i in 0..17 {
        let a = i as f32 * 2.4;
        let r = (i as f32 / 17.).sqrt();
        let c = center + vec3(a.sin(), 0., a.cos()) * r * 0.83;
        let size = (1. - r) * rng.random_range(0.13..0.44) + 0.047;
        let color = [0x936951, 0xb8896e, 0x996249, 0xcb9675][i % 4];
        b.walls.add(
            Sphere::new(1.).mesh().ico(1).unwrap(),
            c,
            vec3(size, size * 0.67, size * 0.81),
            Quat::from_rotation_y(a) * Quat::from_rotation_z(r * 0.23),
            color,
        );
        if i % 3 != 0 {
            continue;
        }
        for k in 0..17 {
            b.foliage.blade(
                c,
                a + k as f32 * 2.4,
                rng.random_range(0.41..1.56),
                rng.random_range(0.24..0.56),
                0.022,
                [0xb7813b, 0x997a40, 0x706333, 0xd5a867][k % 4],
            );
        }
    }
}

// Broad pointed leaves, a fan of arching leaflets, then upright red bracts.
// The tropical groundcover stays clear of the nearby scooter path.
fn tropical(b: &mut Block, base: Vec3, rng: &mut StdRng) {
    for i in -1..=1 {
        let p = base + Vec3::X * (i as f32 * 1.12);
        for k in 0..27 {
            b.foliage.blade(
                p,
                k as f32 * 2.4 + p.x,
                rng.random_range(0.16..1.49),
                rng.random_range(0.38..0.77),
                0.135,
                [0x145539, 0x38874a, 0x659c42, 0x417a45][k % 4],
            );
        }
        for k in 0..9 {
            let a = k as f32 * 2.4 + p.x;
            let out = vec3(a.cos(), 0., a.sin());
            let stalk = p + Vec3::Y * rng.random_range(0.64..0.92);
            let tip = stalk + out * rng.random_range(0.42..0.60);
            b.fixtures.rod(p, stalk, 0.014, 0x416336);
            b.fixtures.rod(stalk, tip, 0.009, 0x548244);
            for n in 0..10 {
                let t = n as f32 * 0.095;
                for s in [-1., 1.] {
                    let shade = [0x448641, 0x255e36, 0x628d41, 0x366b31][(k + n) % 4];
                    b.foliage.blade(
                        stalk.lerp(tip, t),
                        a + s * (1.25 - 0.52 * t),
                        0.29 - 0.83 * t,
                        0.25 - 0.094 * t,
                        0.041,
                        shade,
                    );
                }
            }
        }
        let stem = p + Vec3::X * 0.27;
        let h = rng.random_range(0.74..1.12);
        b.fixtures.rod(stem, stem + Vec3::Y * h, 0.012, 0x485a26);
        for k in 0..7 {
            b.foliage.blade(
                stem + Vec3::Y * (h - 0.234 + k as f32 * 0.039),
                k as f32 * std::f32::consts::PI,
                0.42,
                0.128,
                0.064,
                [0xe1451f, 0xf39726, 0xb93627][k % 3],
            );
        }
    }
}

pub(super) fn edges(b: &mut Block, grid: &SiteGrid, at: (i32, i32), p: Vec3, kind: SiteArchetype) {
    let (i, j) = at;
    let mut rng = seed(i, j);
    let p = p + Vec3::Y * SOIL;
    let edge = i.min(grid.width - i - 1);
    if kind == SiteArchetype::FleetDepot {
        let across = i - grid.width / 2;
        if j == 0 {
            if !(-1..=0).contains(&across) {
                panel(b, p + Vec3::Z * 1.79, Vec3::X, true);
            }
            if i % 5 == 1 || edge == 0 {
                streets::desert_bed(b, p + Vec3::Z * 0.57, Vec3::X, &mut rng);
            } else if i % 3 == 1 {
                scrub(b, p + Vec3::Z * 0.37, &mut rng);
            }
        } else if edge == 0 {
            let sign = if i == 0 { -1. } else { 1. };
            panel(b, p + Vec3::X * sign * 1.79, Vec3::Z, true);
            if j % 2 == 0 {
                streets::desert_bed(b, p + Vec3::X * sign * 0.56, Vec3::Z, &mut rng);
            } else {
                scrub(b, p + Vec3::X * sign * 0.24, &mut rng);
            }
        } else if grid.get_content(i, j + 1).is_public_road() && edge > 2 {
            if i % 4 == 1 {
                streets::desert_bed(b, p - Vec3::Z * 0.84, Vec3::X, &mut rng);
            } else if i % 4 == 2 {
                scrub(b, p - Vec3::Z * 0.59, &mut rng);
            }
        } else if edge > 4 && j > 3 && rng.random_bool(0.066) {
            scrub(b, p, &mut rng);
        }
    } else if j == 0 && kind == SiteArchetype::ScooterHub {
        if matches!(i % 6, 1..=3) {
            tropical(b, p + Vec3::Z * 0.42, &mut rng);
        }
        if i % 6 != 5 {
            panel(b, p + Vec3::Z * 1.62, Vec3::X, false);
        }
    } else if j == 0 && kind == SiteArchetype::ParkingLot && edge > 0 {
        if i % 5 == 1 || i % 5 == 2 {
            planting(b, &mut rng, p.with_y(0.) + Vec3::Z * 1.94, Vec3::Z, Vec3::X);
        } else if i % 5 == 3 {
            shrubs(b, &mut rng, p + Vec3::Z * 0.95, 0.73, 0.62);
        }
    }
}

pub(super) fn crossing(b: &mut Block, i: i32, width: i32, face: Vec3) -> bool {
    let edge = i.min(width - i - 1);
    if edge == 1 || edge == 2 {
        // Dropped kerb, with its two ends on the centre of the graded tracks.
        b.stone.block(
            (face + vec3(0., 0.026, 0.215)).to_array(),
            [3.995, 0.055, 0.425],
            0xbca48d,
        );
        return true;
    }
    if i % 4 == 1 {
        drain(b, face - Vec3::Z * 0.34);
    }
    if edge == 0 || edge == 3 {
        let s = (face.x).signum() * if edge == 0 { -1. } else { 1. };
        let p = face + vec3(s * 1.56, 0., 0.54);
        b.fixtures.post(p.x, p.z, 0.04, 1.16, 0.064, 0xdb7625);
        for h in [0.71, 0.97] {
            b.paint.post(p.x, p.z, h, h + 0.124, 0.066, 0xece1c7);
        }
        b.fixtures.post(p.x, p.z, 0.04, 0.123, 0.149, 0x363032);
    }
    false
}
