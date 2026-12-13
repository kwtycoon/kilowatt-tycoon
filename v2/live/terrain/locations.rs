//! Cosmetic tile groups share Grass/Concrete collision semantics in SiteGrid.
//! Read the source art ID only to resolve the individual visible pieces.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Fixed {
    Bin,
    Market,
    Gas,
    Cover,
    Tent,
    Part,
}

pub(super) fn fixed(id: u32) -> Option<Fixed> {
    Some(match id {
        92 => Fixed::Cover,
        // The top two sprites are reversed on Fleet. Both bins have the
        // same bottom-left tile, which is also the game's anchor convention.
        99 => Fixed::Bin,
        102 => Fixed::Market,
        114 => Fixed::Gas,
        146 => Fixed::Tent,
        98..=149 => Fixed::Part,
        _ => return None,
    })
}

pub(super) fn cover(b: &mut Block, x: f32, z: f32) {
    // Flush tank-access lids with a dark expansion joint, raised tread
    // and six inset key bolts. Keep the highest cleats below the curb.
    let disc = Cylinder::new(1., 1.).mesh().resolution(40).build();
    for (a, h, r, color) in [
        (0., 0.019, 1.037, 0x34302f),
        (0.019, 0.032, 0.992, 0x9e9a8e),
        (0.019, 0.036, 0.961, 0x746f64),
        (0.036, 0.046, 0.794, STEEL),
        (0.046, 0.054, 0.727, 0x66645e),
    ] {
        b.fixtures.add(
            disc.clone(),
            vec3(x, (a + h) * 0.5, z),
            vec3(r, h - a, r),
            Quat::IDENTITY,
            color,
        );
    }
    for k in 0..6 {
        let (s, c) = (k as f32 * std::f32::consts::FRAC_PI_3).sin_cos();
        let u = x + s * 0.865;
        let v = z + c * 0.865;
        b.fixtures.post(u, v, 0.035, 0.039, 0.061, 0x272624);
        b.fixtures.post(u, v, 0.038, 0.046, 0.036, 0xa29e94);
    }
    for k in -4..=4 {
        let offset = k as f32 * 0.137;
        let chord = 2. * (0.456 - offset * offset).sqrt();
        for (width, depth, color) in [(0.058, 0.007, 0x383936), (0.033, 0.014, 0x8d8a80)] {
            b.fixtures.block(
                [x, 0.054 + depth * 0.5, z + offset],
                [chord, depth, width],
                color,
            );
        }
    }
    for s in [-1., 1.] {
        b.fixtures
            .block([x + 0.52 * s, 0.059, z], [0.123, 0.026, 0.306], STEEL);
        b.fixtures
            .block([x + 0.52 * s, 0.075, z], [0.064, 0.013, 0.161], 0x1e2221);
    }
}

pub(super) fn bin(b: &mut Block, x: f32, z: f32) {
    b.stone.block([x, 0.037, z], [7.76, 0.094, 7.76], 0x837f79);
    // Slatted refuse enclosure and two lidded bins on casters.
    for k in 0..7 {
        let y = 0.28 + k as f32 * 0.269;
        for s in [-1., 1.] {
            b.walls
                .block([x + 3.55 * s, y, z], [0.132, 0.221, 6.98], 0x785238);
        }
        b.walls
            .block([x, y, z - 3.49], [7.19, 0.221, 0.134], 0x785238);
    }
    b.fixtures.post(x, z - 3.49, 0.071, 2.091, 0.098, STEEL);
    b.walls
        .block([x, 2.053, z - 3.491], [7.39, 0.107, 0.249], 0x5f412e);
    for s in [-1., 1.] {
        b.fixtures.post(x + s * 3.54, z, 0.071, 2.091, 0.098, STEEL);
        b.walls
            .block([x + s * 3.54, 2.053, z], [0.252, 0.107, 7.155], 0x5f412e);
        for t in [-1., 1.] {
            b.fixtures
                .post(x + s * 3.54, z + t * 3.48, 0.07, 2.091, 0.114, STEEL);
            b.fixtures
                .post(x + s * 3.54, z + t * 3.48, 2.089, 2.156, 0.132, STEEL);
        }
        let u = x + s * 1.52;
        let tint = if s < 0. { 0x24473b } else { 0x214460 };
        b.fixtures.block([u, 0.97, z], [2.56, 1.459, 1.97], tint);
        for h in [0.317, 1.584] {
            b.fixtures.block([u, h, z], [2.651, 0.091, 2.061], tint);
        }
        for i in [-1., 1.] {
            let handle = vec3(u + i * 0.646, 1.713, z + 1.076);
            b.fixtures
                .block([u + i * 0.646, 1.743, z], [1.269, 0.175, 2.071], STEEL);
            b.fixtures
                .block(handle.to_array(), [0.439, 0.056, 0.162], 0x626867);
            b.fixtures
                .block([u + i * 1.271, 1.142, z], [0.342, 0.263, 1.713], tint);
            b.fixtures.block(
                [u + i * 1.271, 1.139, z + 0.857],
                [0.243, 0.174, 0.045],
                0x1b2525,
            );
            b.paint.block(
                [u + i * 0.959, 1.46, z + 0.993],
                [0.294, 0.077, 0.031],
                0xe4a437,
            );
            for t in [-1., 1.] {
                let axle = vec3(u + i, 0.194, z + t * 0.769);
                b.fixtures.block(
                    (axle + Vec3::Y * 0.095).to_array(),
                    [0.191, 0.156, 0.155],
                    0x706e62,
                );
                b.walls.rod(
                    axle - Vec3::X * 0.075,
                    axle + Vec3::X * 0.075,
                    0.111,
                    0x252624,
                );
                b.fixtures.rod(
                    axle - Vec3::X * 0.081,
                    axle + Vec3::X * 0.081,
                    0.052,
                    0xa29e94,
                );
            }
        }
        for n in -5..=5 {
            b.fixtures.block(
                [u + n as f32 * 0.219, 1.84, z],
                [0.067, 0.045, 1.82],
                0x4a5153,
            );
        }
        b.paint
            .block([u, 1.08, z + 0.997], [0.83, 0.46, 0.031], 0xd2cdad);
        for (dy, width) in [(0.106, 0.593), (-0.012, 0.475), (-0.102, 0.384)] {
            b.paint
                .block([u, 1.08 + dy, z + 1.018], [width, 0.043, 0.027], tint);
        }
    }
}

// The three APAC planter tiles represent greens, lemons and tomatoes.
// Individual packing crates sit on a trestle. Keep them inside the
// authored 4 m tile and low enough to see a rider on the next row.
pub(super) fn produce(b: &mut Block, x: f32, z: f32, id: u32) {
    let colors = match id {
        154 => [0x688934, 0x8fa847, 0xabc766, 0x68953b],
        158 => [0xe8a625, 0xf1c43a, 0xdeb735, 0xf2cc52],
        _ => [0xb82d15, 0xea582a, 0xb93824, 0xc84b28],
    };
    b.stone
        .block([x, 0.042, z], [3.981, 0.096, 3.981], 0xa08d74);
    let fruit = Sphere::new(1.).mesh().ico(0).unwrap();
    // Offset the table heights with a deterministic seed per tile.
    let seed = x * 8.22 + z * 12.76;
    for side in [-1., 1.] {
        let u = x + side * 0.753;
        let y = 0.796 + 0.102 * (seed * side + side * 3.92).sin();
        for t in [-1., 1.] {
            for leg in [-1., 1.] {
                b.walls.block(
                    [u + leg * 0.575, y * 0.5, z + t * 1.047],
                    [0.127, y, 0.129],
                    0x664834,
                );
            }
            b.walls
                .block([u + t * 0.586, 0.315, z], [0.096, 0.118, 2.173], 0x745239);
            b.walls.block(
                [u + t * 0.657, y - 0.114, z],
                [0.115, 0.223, 2.652],
                0x82512e,
            );
        }
        b.walls.block([u, y, z], [1.455, 0.121, 2.709], 0xb28251);
        for t in [-1., 1.] {
            let v = z + t * 0.672;
            let wood = if side == t { 0x895b33 } else { 0xaf7342 };
            b.walls
                .block([u, y + 0.167, v], [1.338, 0.241, 1.199], 0x4f4729);
            for a in [-1., 1.] {
                b.walls
                    .block([u + a * 0.664, y + 0.196, v], [0.081, 0.267, 1.223], wood);
                for row in [0.128, 0.273] {
                    b.walls
                        .block([u, y + row, v + a * 0.622], [1.409, 0.118, 0.062], wood);
                }
            }
            for i in 0usize..5 {
                for j in 0..4 {
                    let k = i * 4 + j;
                    let f = seed * side + t * 2.37 + k as f32 * 2.397;
                    let offset = (i as f32 - 2.).abs() * 0.018 + (j as f32 - 1.5).abs() * 0.026;
                    let p = vec3(
                        u + (i as f32 - 2.) * 0.244 + f.sin() * 0.019,
                        y + 0.382 - offset + f.cos() * 0.024,
                        v + (j as f32 - 1.5) * 0.268 + f.cos() * 0.018,
                    );
                    let turn = Quat::from_euler(EulerRot::YXZ, f, 0.518 * f.sin(), 0.617 * f.cos());
                    let height = match id {
                        154 => 0.172,
                        158 => 0.151,
                        _ => 0.118,
                    };
                    b.walls.add(
                        fruit.clone(),
                        p,
                        vec3(0.141, height, 0.139),
                        turn,
                        colors[(k * 5 + i / 2) % 4],
                    );
                    if (k + i).is_multiple_of(5) {
                        b.walls.add(
                            fruit.clone(),
                            p + Vec3::Y * (height * 0.796),
                            vec3(0.096, 0.026, 0.054),
                            turn,
                            0x38612d,
                        );
                    }
                }
            }
        }
        // A handwritten tag clipped to the long side of the crate.
        let sticker = vec3(u + side * 0.713, y + 0.278, z + side * 0.621);
        b.walls
            .block(sticker.to_array(), [0.025, 0.183, 0.277], 0xe7d6a7);
        for k in -1..=1 {
            b.paint.block(
                (sticker + vec3(side * 0.017, k as f32 * 0.042, 0.)).to_array(),
                [0.017, 0.021, if k == 0 { 0.193 } else { 0.118 }],
                0x493522,
            );
        }
    }
}

pub(super) fn tent(b: &mut Block, x: f32, z: f32) {
    // The northern two-by-two tent is the fruit vendor on Scooter Alley.
    let blue = z < -12.;
    let cloth = if blue { 0x285c94 } else { 0x256961 };
    let under = if blue { 0x1d4366 } else { 0x164840 };
    b.stone.block([x, 0.015, z], [7.987, 0.061, 7.98], 0x9a836b);
    for s in [-1., 1.] {
        for t in [-1., 1.] {
            let p = vec3(x + s * 2.861, 2.841, z + t * 2.53);
            b.fixtures.post(p.x, p.z, 0.039, 3.146, 0.052, STEEL);
            b.fixtures.post(p.x, p.z, 0.031, 0.309, 0.141, 0x766557);
            b.fixtures
                .rod(p - Vec3::Y * 0.683, p - Vec3::X * s * 0.793, 0.032, STEEL);
            b.fixtures
                .rod(p - Vec3::Y * 0.683, p - Vec3::Z * t * 0.793, 0.032, STEEL);
        }
        let roof = Quat::from_rotation_x(0.357 * s);
        let center = vec3(x, 3.432, z + s * 1.436);
        b.walls.add(
            Cuboid::default().into(),
            center,
            vec3(6.76, 0.087, 3.08),
            roof,
            cloth,
        );
        b.walls
            .block([x, 2.78, z + s * 2.86], [6.76, 0.281, 0.103], under);
        b.lights
            .block([x, 2.859, z + s * 2.546], [4.61, 0.052, 0.12], IVORY);
        b.fixtures
            .block([x + s * 2.869, 2.849, z], [0.088, 0.113, 5.716], STEEL);
        for i in -4..=4 {
            let u = x + i as f32 * 0.754;
            b.walls
                .block([u, 2.773, z + s * 2.922], [0.297, 0.26, 0.04], 0xe1d3b5);
            b.walls.add(
                Cuboid::default().into(),
                center + vec3(u - x, 0.046, 0.),
                vec3(0.303, 0.024, 3.075),
                roof,
                0xd7ccb8,
            );
        }
        for i in -3..=3 {
            let u = x + i as f32 * 0.956;
            b.fixtures
                .post(u, z + s * 2.542, 2.648, 2.835, 0.024, STEEL);
            b.windows
                .post(u, z + s * 2.542, 2.487, 2.682, 0.093, 0xf2ad52);
        }
    }
    b.fixtures
        .block([x, 4.013, z], [6.872, 0.101, 0.163], under);
    streets::market_sign(
        b,
        vec3(x + 3.227, crate::live::mm(3142), z),
        if blue { "TRÁI CÂY" } else { "RAU CỦ" },
        under,
    );
    // Scale, weighing bowl and a pair of stacking bins face the aisle.
    let p = vec3(x + 2.293, 0.742, z + 0.828);
    for dy in [-0.461, -0.133] {
        b.walls
            .block((p + Vec3::Y * dy).to_array(), [0.784, 0.328, 0.741], under);
        b.walls.block(
            (p + Vec3::Y * (dy + 0.139)).to_array(),
            [0.833, 0.062, 0.794],
            0x326784,
        );
    }
    b.fixtures.block(
        (p + Vec3::Y * 0.053).to_array(),
        [0.619, 0.131, 0.547],
        0xa63527,
    );
    b.fixtures.rod(
        p + vec3(-0.109, 0.348, 0.),
        p + vec3(0.166, 0.348, 0.),
        0.233,
        0x902b22,
    );
    b.walls.rod(
        p + vec3(0.165, 0.348, 0.),
        p + vec3(0.184, 0.348, 0.),
        0.201,
        IVORY,
    );
    b.paint.rod(
        p + vec3(0.195, 0.348, 0.),
        p + vec3(0.195, 0.488, 0.072),
        0.012,
        0x8e231a,
    );
    b.fixtures
        .post(p.x, p.z, p.y + 0.488, p.y + 0.703, 0.078, STEEL);
    b.fixtures.post(
        p.x,
        p.z,
        p.y + 0.677,
        p.y + 0.756,
        crate::live::mm(318),
        0xb4b1a1,
    );
    b.fixtures
        .post(p.x, p.z, p.y + 0.748, p.y + 0.825, 0.382, 0x8d999d);
    produce(b, x, z + 1.994, if blue { 158 } else { 154 });
    produce(b, x, z - 1.994, if blue { 162 } else { 158 });
}

// Running-bond concrete pavers. The TMX has clay on the public drive
// (A), grey inside the yard (B), and four kinds of decorative units (C–F).
// Use the latter as individual inlaid stones so blocks of contrasting
// colour never compete with bay numbers or suggest a driving restriction.
pub(super) fn paving(tiles: &mut Batch, p: Vec3, id: u32, plain: bool) {
    let grey = [0x676662, 0x656560, 0x63635f, 0x686765, 0x666460, 0x636360];
    let clay = [0x706359, 0x6b5f58, 0x6e6056, 0x6e6159, 0x716358, 0x6f635b];
    // A tiles form a continuous band on the drive but occur singly as
    // well. In the yard keep only the centre stones in their clay colour.
    let palette = if plain && (166..=169).contains(&id) {
        clay
    } else {
        grey
    };
    let inlay = match id {
        166..=169 => 0x706359,
        174 => 0x636b6d, // slate
        175 => 0x756c5f, // sandstone
        176 => 0x735f56, // fired clay
        _ => 0x716955,   // ochre
    };
    let seed = (p.x as i32 * 31 + p.z as i32 * 13) as u32 ^ id.wrapping_mul(0x9e3779b9);
    let mut rng = StdRng::seed_from_u64(seed as u64);
    // A full plaza has over 20,000 stones. Cache the cut pattern once,
    // merging a single mesh per tile on placement or sale.
    static FIELD: std::sync::LazyLock<(Mesh, Vec<bool>)> = std::sync::LazyLock::new(paver_field);
    let (template, accents) = &*FIELD;
    let mut mesh = template.clone().translated_by(p);
    let mut colors = Vec::with_capacity(mesh.count_vertices());
    for &accent in accents {
        let mut tint = palette[rng.random_range(0..palette.len())];
        if !plain && matches!(id, 166..=169 | 174..=177) && accent {
            tint = inlay;
        }
        let c = Color::srgb_u8((tint >> 16) as u8, (tint >> 8) as u8, tint as u8).to_linear();
        colors.extend([[c.red, c.green, c.blue, 1.]; 4]);
    }
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    if let Some(batch) = &mut tiles.0 {
        batch.merge(&mesh).expect("matching paver courses");
    } else {
        tiles.0 = Some(mesh);
    }
}

fn paver_field() -> (Mesh, Vec<bool>) {
    let mut field = Batch::default();
    let mut accents = Vec::new();
    let flat = Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2);
    let stone = Mesh::from(Rectangle::new(1., 1.));
    // Units of 40 cm across. Half blocks at each expansion
    // joint finish alternate courses. The surface is 3 mm above the
    // asphalt, below all paint, marker insets and utility covers.
    for j in 0_i32..8 {
        let offset = j % 2;
        for i in 0..5 + offset {
            let left = (2 * i - offset).max(0);
            let right = (2 * i - offset + 2).min(10);
            let center = (left + right) as f32 * 0.2 - 2.;
            let size = vec3((right - left) as f32 * 0.4 - 0.009, 0.491, 1.);
            let position = vec3(center, 0.003, j as f32 * 0.5 - 1.75);
            field.add(stone.clone(), position, size, flat, 0xffffff);
            accents.push(matches!((i, j), (2, 2 | 4) | (2 | 3, 3)));
        }
    }
    (field.0.unwrap(), accents)
}

pub(super) fn fleet(b: &mut Block, grid: &SiteGrid, x: i32, y: i32, p: Vec3) {
    if grid.get_content(x, y) != Lot {
        return;
    }
    if grid.get_content(x - 1, y) == ChargerPad && grid.get_content(x + 1, y) == ChargerPad {
        for k in -3..=3 {
            b.paint.add(
                Rectangle::new(1.48, 0.12).into(),
                p + vec3(0., 0.011, k as f32 * 0.51),
                Vec3::ONE,
                Quat::from_rotation_y(0.551) * Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2),
                0xd99928,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saigon_paving_meets_paint_and_expansion_joint_clearances() {
        for id in 166..=177 {
            let mut tiles = Batch::default();
            paving(&mut tiles, Vec3::ZERO, id, id <= 169);
            let stone = tiles.tiled(2.67);
            let mut area = 0.;
            for triangle in stone.triangles().unwrap() {
                let [a, b, c] = triangle.vertices;
                for p in [a, b, c] {
                    assert!(p.x.abs() < 2. && p.z.abs() < 2. && (0.002..0.004).contains(&p.y));
                }
                let normal = (b - a).cross(c - a);
                assert!(normal.y > 0.);
                area += normal.y * 0.5;
            }
            // Less than 4% of the driving surface is joint compound.
            assert!((15.36..16.).contains(&area));
        }
    }

    #[test]
    fn market_and_service_meshes_fit_their_authored_tiles() {
        let check = |b: Block, z: f32, radius: f32, height: f32| {
            for batch in [b.walls, b.paint, b.stone, b.fixtures, b.windows, b.lights] {
                let Some(mesh) = batch.0 else { continue };
                for &[x, y, v] in mesh
                    .attribute(Mesh::ATTRIBUTE_POSITION)
                    .unwrap()
                    .as_float3()
                    .unwrap()
                {
                    assert!(
                        x.abs().max((v - z).abs()) < radius && (-0.02..=height).contains(&y),
                        "decoration outside its footprint at ({x}, {y}, {v})"
                    );
                }
            }
        };
        for id in [154, 158, 162] {
            let mut b = Block::default();
            produce(&mut b, 0., 0., id);
            check(b, 0., 2., 1.6);
        }
        for z in [-18., -2.] {
            let mut b = Block::default();
            tent(&mut b, 0., z);
            check(b, z, 4., 4.1);
        }
        let mut b = Block::default();
        bin(&mut b, 0., 0.);
        check(b, 0., 4., 2.2);
        let mut b = Block::default();
        cover(&mut b, 0., 0.);
        check(b, 0., 2., 0.09);
    }

    fn anchors(csv: &str) -> Vec<(Fixed, usize, usize)> {
        let data = csv
            .split_once("<data encoding=\"csv\">")
            .unwrap()
            .1
            .split_once("</data>")
            .unwrap()
            .0;
        let mut found = Vec::new();
        for (row, line) in data.trim().lines().enumerate() {
            for (col, s) in line.trim().trim_end_matches(',').split(',').enumerate() {
                let id = s.trim().parse::<u32>().unwrap() - 1;
                if let Some(part) = fixed(id)
                    && part != Fixed::Part
                {
                    found.push((part, col, row));
                }
            }
        }
        found
    }
    #[test]
    fn all_tmx_sprite_groups_resolve_once_at_their_authored_anchor() {
        use Fixed::*;
        assert!(anchors(include_str!("../../../assets/maps/01_first_street.tmx")).is_empty());
        assert_eq!(
            anchors(include_str!(
                "../../../assets/maps/02_quick_charge_express.tmx"
            )),
            [
                (Gas, 4, 3),
                (Cover, 14, 4),
                (Cover, 14, 5),
                (Cover, 14, 6),
                (Market, 6, 8),
                (Bin, 0, 11)
            ]
        );
        assert_eq!(
            anchors(include_str!(
                "../../../assets/maps/03_central_fleet_plaza.tmx"
            )),
            [(Bin, 28, 1)]
        );
        assert_eq!(
            anchors(include_str!("../../../assets/maps/04_scooter_alley.tmx")),
            [(Tent, 0, 5), (Tent, 0, 9)]
        );
    }
}
