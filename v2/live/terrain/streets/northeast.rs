//! Roadside landscaping and timber stores beyond the QuickCharge parcel.
//! All geometry shares the existing district batches and the same sun/weather.
use super::*;
use crate::live::scenery::Spray;
use growth::Planting;
use std::f32::consts::TAU;

mod growth;

const SPRUCE: [u32; 6] = [0x203d36, 0x2c5041, 0x36644e, 0x48775f, 0x608c75, 0x7ea086];
const FIR: [u32; 6] = [0x233a27, 0x2d4d33, 0x41603d, 0x557949, 0x708c53, 0x8b9e63];
const BIRCH: [u32; 6] = [0x794122, 0x9c5019, 0xb56712, 0xd29021, 0xe9af35, 0xf1cc70];

pub(super) fn site_tree(b: &mut Block, rng: &mut StdRng, p: Vec3, h: f32) {
    Planting::street(p, Vec3::X).birch(b, rng, h);
}

fn radial(yaw: f32) -> Vec3 {
    let (s, c) = yaw.sin_cos();
    vec3(c, 0., s)
}

fn ground_cover(b: &mut Block, rng: &mut StdRng, p: Vec3, span: f32, needles: bool) {
    for i in 0..19 {
        let a = i as f32 * 2.4 + rng.random_range(-0.26..0.22);
        let pitch: f32 = rng.random_range(0.246..0.59) + i as f32 * 0.043;
        let length = span * rng.random_range(0.609..1.021);
        let root = p + radial(a) * length * 0.22;
        let aim = radial(a) * pitch.cos() + Vec3::Y * pitch.sin();
        let right = Quat::from_axis_angle(aim, rng.random_range(-0.684..0.63))
            * radial(a + std::f32::consts::FRAC_PI_2);
        let (kind, colors) = if needles {
            (Spray::Fir, SPRUCE)
        } else {
            (Spray::Shrub, FALL[2])
        };
        b.foliage.spray(
            root,
            aim * length,
            right * length * 0.411,
            right.cross(aim),
            colors[rng.random_range(1..5)],
            kind,
            rng.random_range(0..4),
        );
    }
}

// The convenience store and both charging bays are toward the south edge.
// Limit foreground beds to low junipers and occasional young conifers.
pub(super) fn bed(
    b: &mut Block,
    trees: &mut super::Trees,
    rng: &mut StdRng,
    p: Vec3,
    along: Vec3,
    height: f32,
) {
    let south = along == Vec3::X && p.z > 0.;
    let planting = Planting::street(p, along);
    let slot = ((p.dot(along) / 8.).round() as i32 + i32::from(p.x < 0. && along == Vec3::Z))
        .rem_euclid(5);
    if south {
        if slot == 2 || slot == 0 {
            let h = (height * 0.58).min(2.61);
            planting.spruce(trees.at(p, h), rng, h);
        }
    } else if slot == 1 && along == Vec3::Z {
        let h = height * 0.784;
        tree(trees.at(p, h), rng, p, h, FALL[0]);
    } else if slot == 3 || slot == 1 {
        planting.birch(trees.at(p, height * 0.806), rng, height * 0.806);
    } else {
        planting.spruce(trees.at(p, height * 0.947), rng, height * 0.947);
    }
    // Blue-green ground cover, tufts of dried grass and a few spent leaves.
    for j in -4..=4 {
        let at =
            p + along * (j as f32 * 0.368) + along.cross(Vec3::Y) * rng.random_range(-0.33..0.33);
        if j % 3 == 0 {
            for n in 0..28 {
                let a = n as f32 * 2.4;
                let length = rng.random_range(0.194..0.442);
                let pitch: f32 = rng.random_range(0.53..1.37);
                let color = [0x826638, 0xb79960, 0xd5bc86][n % 3];
                let out = radial(a);
                let root = at + out * 0.086;
                let mid = root + (out * 0.118 + Vec3::Y * 0.477) * length;
                let tip = mid + (out * pitch.cos() + Vec3::Y * pitch.sin()) * length * 0.54;
                let right = out.cross(Vec3::Y);
                b.foliage.ribbon(
                    &[
                        (root, right * 0.004),
                        (mid, right * 0.007),
                        (tip, right * 0.0005),
                    ],
                    color,
                );
            }
        } else {
            ground_cover(b, rng, at, 0.383, true);
        }
        b.foliage.maple(
            at + along.cross(Vec3::Y) * 1.16 - Vec3::Y * 0.20,
            j as f32 * 2.4,
            0.124,
            BIRCH[rng.random_range(1..5)],
        );
    }
}

pub(super) fn distant(b: &mut Block, rng: &mut StdRng, p: Vec3, h: f32) {
    Planting::wild(p).spruce(b, rng, h);
}

pub(super) fn copse(b: &mut Block, rng: &mut StdRng, p: Vec3, h: f32) {
    Planting::wild(p).birch(b, rng, h);
}

// The textured verge starts 19.5 m outside the parcel boundary. The west
// shopfront meets the pavement, the east side gets two planted islands.
pub(super) fn verge(b: &mut Block, rng: &mut StdRng, w: f32, d: f32, road: f32, side: f32) {
    retail::cross_street(b, w, d, road, side);
    let x = |off: f32| side * (w + off);
    let center = (road + d + 8.) * 0.5;
    let granite = [0x897e71, 0x7d8182, 0x6b7170, 0x93918a];
    let west = side < 0.;
    for direction in [-1., 1.] {
        for i in 0..if west { 2 } else { 8 } {
            let k = i as f32;
            let at = center
                + direction
                    * (if west {
                        5.43 + k * 10.2
                    } else {
                        2.897 + k * 2.159
                    });
            let z = if west { 2.672 } else { 2.149 };
            let h = if west { 0.37 } else { 0.264 };
            let u = if west { 20.751 } else { 21.526 };
            let width = if west { 1.183 } else { 3.493 };
            b.stone
                .block([x(u), h * 0.5, at], [width, h, z], granite[i % 4]);
            b.mulch.block(
                [x(u), h + 0.017, at],
                [width - 0.179, 0.063, z - 0.057],
                0xd3c5b4,
            );
            let p = vec3(x(u), h + 0.039, at);
            if west {
                shrubs(b, rng, p - Vec3::Z * 0.712, 0.384, 0.562);
                shrubs(b, rng, p + Vec3::Z * 0.703, 0.376, 0.491);
            } else {
                if i % 3 == 1 {
                    let height = rng.random_range(2.875..3.351);
                    let planting = Planting::street(p, Vec3::X);
                    if i == 4 {
                        planting.birch(b, rng, height);
                    } else {
                        planting.spruce(b, rng, height);
                    }
                }
                for j in -1..=1 {
                    let q = p + vec3(j as f32 * 0.907, 0., rng.random_range(-0.533..0.498));
                    ground_cover(b, rng, q, 0.541, i % 3 == 1);
                }
            }
        }
    }
    // Set tall trees back from the road so the 0.18 radian camera can
    // still look over them to the outermost selectable charging bays.
    for i in 0..42 {
        let dx = rng.random_range(52.8..77.2);
        let z = rng.random_range((road + 7.6)..(d + 0.4));
        let p = vec3(x(dx), 0.016, z);
        let h = rng.random_range(5.8..9.2) + 0.126 * (dx - 54.);
        if i % 7 == 1 {
            copse(b, rng, p, h * 0.882);
        } else {
            distant(b, rng, p, h);
        }
    }
    // The north verge is only four metres wide. Keep its paving flush
    // with the riverside promenade and clear of both bridge approaches.
    let bank = -d - 4.;
    let count = ((road - 4. - bank) * 0.5).floor() as i32;
    if count > 0 {
        let mut u = 20.037;
        while u < 69. {
            let v = vec3(x(u), 0.029, bank + count as f32);
            if u < 50. {
                shrubs(b, rng, v, 0.675, 0.661);
            } else {
                let h = rng.random_range(4.1..7.6);
                distant(b, rng, v, h);
            }
            u += rng.random_range(2.92..4.04);
        }
    }
}

// Narrow Main Street shops. The timber upper storey sits over the same
// occupied retail windows, with a steep standing-seam roof and masonry flue.
pub(super) fn shop(b: &mut Block, x: f32, face: f32, w: f32, style: usize) {
    let paint = [0x5e7883, 0x88948a, 0xad6245, 0xbda67f, 0x607673][style % 5];
    let trim = [0x183f3e, 0x423533, 0x304668][style % 3];
    let slate = [0x414a51, 0x3f5455, 0x394552, 0x534c48][style % 4];
    let depth = 9.74 + (style % 3) as f32 * 0.71;
    let z = face - depth * 0.5;
    let eave = 6.72 + (style % 2) as f32 * 0.417;
    let rake = 0.442 + (style % 3) as f32 * 0.045;
    let rise = w * 0.5 * rake;
    let peak = eave + rise;
    let casing = 0xe6ddc9;
    b.brick
        .block([x, 1.512, z - 0.856], [w, 3.024, depth - 1.712], 0xdbbea2);
    b.walls
        .block([x, (eave + 3.) * 0.5, z], [w, eave - 3., depth], paint);
    for side in [-1., 1.] {
        let post = x + side * (w * 0.5 - 0.171);
        b.stone
            .block([post, 1.535, face - 0.786], [0.367, 3.07, 1.77], 0xc6b69e);
        b.walls.block(
            [post, eave * 0.5 + 1.5, face + 0.093],
            [0.227, eave - 3., 0.216],
            casing,
        );
        b.fixtures.post(
            x + side * (w * 0.5 - 0.072),
            face - 0.114,
            0.157,
            eave,
            0.061,
            trim,
        );
    }
    shopfront::retail(b, x, face, w, style, trim);
    let step = 0.176;
    for i in 0..((peak - 3.38) / step) as i32 {
        let y = 3.414 + (i as f32 + 0.5) * step;
        let width = w - 2. * (y - eave).max(0.) / rake;
        if width > 0.05 {
            b.walls
                .block([x, y, face + 0.047], [width, step - 0.009, 0.103], paint);
        }
        if y >= eave - 0.084 && width > 0.05 {
            b.walls
                .block([x, y, z], [width, step + 0.004, depth], paint);
        }
    }
    for y in [3.655, eave] {
        b.walls
            .block([x, y, face + 0.119], [w + 0.068, 0.166, 0.253], casing);
    }
    // Deep sill, divided sash, and paired shutters.
    let count = (w / 3.).round() as i32;
    for j in 0..count {
        let u = x + w * ((j as f32 + 0.5) / count as f32 - 0.5);
        let y = eave - 1.607;
        b.walls
            .block([u, y, face + 0.13], [1.336, 2.095, 0.122], casing);
        let panes = if (style + j as usize).is_multiple_of(3) {
            &mut b.windows
        } else {
            &mut b.fixtures
        };
        panes.block([u, y, face + 0.202], [1.135, 1.925, 0.029], 0x3a4b5a);
        b.walls
            .block([u, y, face + 0.23], [0.043, 1.946, 0.06], casing);
        for k in -1..=1 {
            b.walls.block(
                [u, y + 0.479 * k as f32, face + 0.239],
                [1.201, 0.052, 0.054],
                casing,
            );
        }
        for side in [-1., 1.] {
            b.walls.block(
                [u + side * 0.873, y, face + 0.137],
                [0.373, 2.008, 0.071],
                trim,
            );
            for dy in [-0.768, 0.768] {
                b.walls.block(
                    [u + side * 0.873, y + dy, face + 0.184],
                    [0.367, 0.069, 0.043],
                    STEEL,
                );
            }
        }
        b.stone
            .block([u, y - 1.043, face + 0.218], [1.53, 0.133, 0.383], STONE);
    }
    let pitch = rake.atan();
    let run = (w * 0.5 + 0.262) / pitch.cos();
    for side in [-1., 1.] {
        let rot = Quat::from_rotation_z(-side * pitch);
        let mid = vec3(x, peak, z) + rot * Vec3::X * (side * run * 0.5);
        b.fixtures.add(
            Cuboid::default().into(),
            mid,
            vec3(run, 0.162, depth + 0.956),
            rot,
            slate,
        );
        b.walls.add(
            Cuboid::default().into(),
            mid + Vec3::Z * (depth * 0.5 + 0.471),
            vec3(run, 0.235, 0.109),
            rot,
            casing,
        );
        for j in 0..15 {
            let u = mid + Vec3::Y * 0.097 + Vec3::Z * ((j as f32 - 7.) * depth / 14.);
            b.fixtures.add(
                Cuboid::default().into(),
                u,
                vec3(run, 0.048, 0.047),
                rot,
                0x626e71,
            );
        }
        b.fixtures.block(
            [x + side * (w * 0.5 + 0.238), eave - 0.151, z],
            [0.116, 0.152, depth + 0.95],
            0x4c5b5d,
        );
    }
    b.fixtures
        .block([x, peak + 0.076, z], [0.226, 0.123, depth + 0.973], slate);
    let u = x + w * 0.248;
    let flue = peak - rise * 0.5 + 0.883;
    b.brick
        .block([u, flue - 0.37, z - 1.43], [0.751, 2.337, 0.858], 0xd3aca1);
    b.stone
        .block([u, flue + 0.783, z - 1.43], [0.91, 0.17, 0.985], STONE);
    b.fixtures
        .block([u, flue + 0.894, z - 1.43], [0.618, 0.163, 0.631], LAMP);
    // Slatted attic vent under the gable.
    b.walls.block(
        [x, eave + rise * 0.43, face + 0.159],
        [0.924, 0.868, 0.115],
        casing,
    );
    for k in -3..=3 {
        b.fixtures.block(
            [x, eave + rise * 0.43 + k as f32 * 0.099, face + 0.239],
            [0.704, 0.072, 0.082],
            trim,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn riverbank_trees_have_complete_attributes_and_keep_the_distant_budget() {
        let mut rng = StdRng::seed_from_u64(473921);
        for tree in [distant, copse] {
            let mut b = Block::default();
            tree(&mut b, &mut rng, Vec3::ZERO, 8.7);
            let crown = b.foliage.mesh();
            // One shared nine-vertex patch per spray, no individual leaf
            // geometry for the hundreds of trees beyond the water.
            assert!((300..=900).contains(&crown.count_vertices()));
            for mesh in [crown, b.walls.0.unwrap()] {
                let normals = mesh
                    .attribute(Mesh::ATTRIBUTE_NORMAL)
                    .unwrap()
                    .as_float3()
                    .unwrap();
                assert!(normals.iter().all(|&v| Vec3::from_array(v).is_normalized()));
                assert_eq!(
                    mesh.attribute(Mesh::ATTRIBUTE_UV_0).unwrap().len(),
                    mesh.count_vertices()
                );
            }
        }
    }

    #[test]
    fn spruce_crowns_carry_needles_around_the_leader_and_clear_both_footpaths() {
        let p = Vec3::Y * 0.337;
        let mut rng = StdRng::seed_from_u64(761);
        for along in [Vec3::X, Vec3::Z] {
            let across = along.cross(Vec3::Y);
            for h in [2.27, 2.61, 6.4, 8.6, 9.8] {
                let mut b = Block::default();
                Planting::street(p, along).spruce(&mut b, &mut rng, h);
                let mesh = b.foliage.mesh();
                let points = mesh
                    .attribute(Mesh::ATTRIBUTE_POSITION)
                    .unwrap()
                    .as_float3()
                    .unwrap();
                assert!(points.len() < 8200);
                let mut upper = [0_f32; 4];
                for &xyz in points {
                    let q = Vec3::from(xyz);
                    assert!(q.y >= p.y - 0.001);
                    if q.y < 2.4 {
                        assert!(q.dot(across).abs() < 0.95, "low branch at {q:?}");
                    }
                    if q.y > p.y + h * 0.76 {
                        for (reach, r) in upper.iter_mut().zip([q.x, -q.x, q.z, -q.z]) {
                            *reach = reach.max(r);
                        }
                    }
                }
                assert!(upper.iter().all(|&r| r > h * 0.038), "{h}: {upper:?}");
            }
        }
    }

    #[test]
    fn street_trees_leave_room_for_walkers_on_both_promenades() {
        // The nearer lane runs 1.4 m from the north planters and 1.3 m
        // from the south planters. Allow for a shoulder and the stride.
        let mut rng = StdRng::seed_from_u64(854);
        for (side, room, heights) in [
            (-1., 1.1, [7.1, 8.2, 9.45, 7.1]),
            (1., 1.0, [5.1, 6.7, 8.2, 6.3]),
        ] {
            for (x, height) in [0., 8., 16., 24.].into_iter().zip(heights) {
                let p = vec3(x, 0.337, side * 28.);
                let mut trees = super::super::Trees::default();
                let mut bed_frame = Block::default();
                bed(&mut bed_frame, &mut trees, &mut rng, p, Vec3::X, height);
                let foliage = trees
                    .0
                    .into_iter()
                    .map(|(_, b)| b.foliage)
                    .chain([bed_frame.foliage]);
                for plant in foliage {
                    let mesh = plant.mesh();
                    let points = mesh
                        .attribute(Mesh::ATTRIBUTE_POSITION)
                        .unwrap()
                        .as_float3()
                        .unwrap();
                    for &[_, y, z] in points {
                        // Leaves lying on the pavement at 13 cm are intentional.
                        if (0.18..2.2).contains(&y) {
                            assert!(side * (z - p.z) < room, "intrusion at height {y}, z {z}");
                        }
                    }
                }
            }
        }
    }
}
