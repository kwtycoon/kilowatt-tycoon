//! A small downtown block around the actual site's boundaries. The entry lane
//! determines where both sidewalks break and the public road continues.
use super::*;
mod climate;
mod curbside;
pub(super) use climate::desert_bed;
pub(super) use curbside::{Gardens, canal_bank, curbside, lantern};
mod first;
mod harbor;
mod industrial;
pub(super) mod lettering;
mod northeast;
mod outfitter;
pub(super) mod outskirts;
mod palms;
mod retail;
mod saigon;
mod shopfront;
mod waterfront;
pub(super) use first::{Clock, install};

const CONCRETE: u32 = 0xa39e95;
const ASPHALT_WHITE: u32 = 0xccc7b8;
const LAMP: u32 = 0x283234;
const COPING: u32 = 0xc8bca8;

// Reorient a frontage or prop authored facing +Z, keeping the material
// batches intact. The two side streets run perpendicular to the storefronts.
pub(super) fn turn_row(b: &mut Block, row: Block, at: Vec3, side: f32) {
    let rot = Quat::from_rotation_y(-side * std::f32::consts::FRAC_PI_2);
    for (src, dst) in [
        (row.walls, &mut b.walls),
        (row.mulch, &mut b.mulch),
        (row.gravel, &mut b.gravel),
        (row.stone, &mut b.stone),
        (row.timber, &mut b.timber),
        (row.brick, &mut b.brick),
        (row.fixtures, &mut b.fixtures),
        (row.windows, &mut b.windows),
        (row.glass, &mut b.glass),
        (row.lights, &mut b.lights),
        (row.paint, &mut b.paint),
    ] {
        if let Some(mut mesh) = src.0 {
            mesh.transform_by(Transform::from_translation(at).with_rotation(rot));
            if let Some(batch) = &mut dst.0 {
                batch.merge(&mesh).expect("matching street surfaces");
            } else {
                dst.0 = Some(mesh);
            }
        }
    }
}

pub(super) fn market_sign(b: &mut Block, pos: Vec3, text: &str, tint: u32) {
    let mut board = Block::default();
    board
        .fixtures
        .block([0., 0., 0.], [3.49, 0.605, 0.101], tint);
    for t in [-1., 1.] {
        board
            .paint
            .block([0., t * 0.263, 0.061], [3.447, 0.021, 0.027], 0xf1b744);
        board
            .fixtures
            .block([t * 1.185, -0.243, -0.202], [0.066, 0.203, 0.372], STEEL);
    }
    lettering::sign(&mut board, text, vec3(0., 0., 0.061), 3.12, 0.429, IVORY);
    turn_row(b, board, pos, -1.);
}

fn beam_between(batch: &mut Batch, a: Vec3, b: Vec3, width: f32, color: u32) {
    let direction = b - a;
    batch.add(
        Cuboid::default().into(),
        a.midpoint(b),
        vec3(width, width, direction.length()),
        Quat::from_rotation_arc(Vec3::Z, direction.normalize()),
        color,
    );
}

fn crossing(b: &mut Block, w: f32, side: f32, road: f32) {
    let x = side * (w + 2.);
    for along in [-1., 1.] {
        let z = road + along * 4.396;
        // A recessed row of tactile pavers beside the crosswalk.
        b.stone.block([x, 0.127, z], [2.87, 0.032, 0.571], 0xbb702d);
        for i in -11..=11 {
            b.stone.block(
                [x + i as f32 * 0.124, 0.145, z],
                [0.039, 0.016, 0.515],
                0xe59b44,
            );
        }
        let edge = side * (w + 4.32);
        let drain = road + along * 7.27;
        b.fixtures
            .block([edge, -0.019, drain], [0.524, 0.024, 1.07], 0x1a1e21);
        for i in -5..=5 {
            b.fixtures.block(
                [edge, -0.003, drain + i as f32 * 0.094],
                [0.48, 0.016, 0.039],
                0x474c49,
            );
        }
    }

    // Short iron hydrant beside the public access, outside the thru lane.
    let x = side * (w + 3.21);
    let z = road - side * 6.48;
    let red = 0xa52816;
    for (y, h, r, tint) in [
        (0.114, 0.235, 0.217, LAMP),
        (0.23, 0.99, 0.139, red),
        (0.414, 0.49, 0.17, red),
        (0.866, 0.93, 0.189, red),
        (0.971, 1.04, 0.128, red),
        (1.027, 1.084, 0.084, red),
        (1.081, 1.132, 0.042, 0xccac6b),
    ] {
        b.fixtures.post(x, z, y, h, r, tint);
    }
    for axis in [Vec3::Z, -Vec3::Z, Vec3::X * side] {
        let p = vec3(x, 0.681, z);
        b.fixtures.rod(p, p + axis * 0.195, 0.079, red);
        b.fixtures
            .rod(p + axis * 0.186, p + axis * 0.232, 0.092, 0xbd7a34);
    }
}

/// The same pole recurs around the block. Instance its geometry separately
/// from the light source so passing a lamp never puts the lens inside it.
pub(super) fn lamps(
    parent: &mut ChildSpawnerCommands,
    points: &[Vec3],
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) {
    if points.is_empty() {
        return;
    }
    let mut b = Block::default();
    let (x, z) = (0., 0.);
    let f = &mut b.fixtures;
    for (base, top, r) in [
        (0.09, 0.23, 0.248),
        (0.23, 0.93, 0.152),
        (0.89, 1.05, 0.18),
        (1.05, 4.17, 0.068),
        (4.1, 4.25, 0.116),
        (4.25, 4.33, 0.196),
        (4.85, 4.94, 0.299),
        (4.94, 5.05, 0.217),
        (5.05, 5.21, 0.069),
    ] {
        f.post(x, z, base, top, r, LAMP);
    }
    b.lights.post(x, z, 4.33, 4.86, 0.17, IVORY);
    for dx in [-0.133, 0.133] {
        for dz in [-0.133, 0.133] {
            f.post(x + dx, z + dz, 4.31, 4.88, 0.017, LAMP);
        }
    }
    let pole = (
        Mesh3d(meshes.add(b.fixtures.0.unwrap())),
        MeshMaterial3d(materials.add(StandardMaterial {
            perceptual_roughness: 0.38,
            metallic: 0.33,
            ..default()
        })),
    );
    let bulb = (
        Mesh3d(meshes.add(b.lights.0.unwrap())),
        MeshMaterial3d(materials.add(StandardMaterial {
            perceptual_roughness: 0.35,
            metallic: 0.1,
            emissive: LinearRgba::rgb(9.6, 4.6, 1.6),
            ..default()
        })),
    );
    for point in points {
        let base = vec3(point.x, 0., point.z);
        parent
            .spawn((
                Transform::from_translation(base),
                Visibility::Inherited,
                Obstacle::post(base + Vec3::Y * 2.65, 0.64, 5.3, 0.64),
            ))
            .with_children(|p| {
                p.spawn(pole.clone());
                p.spawn(bulb.clone());
            });
    }
}

/// Give each street tree its own distance fade. A low tracking camera
/// passes straight through the crowns alongside the entry road. Keep the
/// planter, ground cover and the rest of the block visible during the pass.
#[derive(Default)]
pub(super) struct Trees(Vec<(Vec3, Block)>);

impl Trees {
    pub(super) fn plant(&mut self, p: Vec3, rng: &mut StdRng, kind: SiteArchetype, index: usize) {
        let h = 5.;
        let group = self.at(p, h);
        match kind {
            SiteArchetype::ScooterHub | SiteArchetype::FleetDepot => {
                palms::palm(group, p, Vec3::X, h, kind == SiteArchetype::ScooterHub)
            }
            SiteArchetype::Marina
            | SiteArchetype::GasStation
            | SiteArchetype::Dirtworks
            | SiteArchetype::Frostpeak => northeast::site_tree(group, rng, p, h),
            SiteArchetype::ParkingLot | SiteArchetype::Curbside => {
                tree(group, rng, p, h, FALL[index % 3])
            }
        }
    }

    pub(super) fn at(&mut self, base: Vec3, height: f32) -> &mut Block {
        let center = base + Vec3::Y * height * 0.57;
        self.0.push((center, Block::default()));
        &mut self.0.last_mut().unwrap().1
    }

    pub(super) fn spawn(
        self,
        parent: &mut ChildSpawnerCommands,
        meshes: &mut Assets<Mesh>,
        materials: &trees::Materials,
    ) {
        use bevy::camera::visibility::VisibilityRange;
        for (center, block) in self.0 {
            // Both meshes use one origin so the trunk and foliage dither
            // together. Bevy uses the model origin in the GPU fade pass.
            let Some(mut wood) = block.walls.0 else {
                continue;
            };
            if !cfg!(target_arch = "wasm32") {
                wood.generate_tangents().expect("bark texture coordinates");
            }
            for (mesh, material) in [
                (wood, &materials.bark),
                (block.foliage.mesh(), &materials.leaves),
            ] {
                parent.spawn((
                    Mesh3d(meshes.add(mesh.translated_by(-center))),
                    MeshMaterial3d(material.clone()),
                    Transform::from_translation(center),
                    VisibilityRange {
                        // WebGL2 cannot bind Bevy 0.17's dither uniform
                        // (64 vec4s in WGSL, one in its pipeline layout).
                        // Keep CPU near-culling at the fade midpoint.
                        #[cfg(target_arch = "wasm32")]
                        start_margin: 3.35..3.35,
                        #[cfg(not(target_arch = "wasm32"))]
                        start_margin: 2.45..4.25,
                        end_margin: 900.0..900.0,
                        use_aabb: false,
                    },
                ));
            }
        }
    }
}

fn bed(
    b: &mut Block,
    trees: &mut Trees,
    rng: &mut StdRng,
    pos: Vec2,
    along_z: bool,
    height: f32,
    kind: SiteArchetype,
) {
    let (x, z) = (pos.x, pos.y);
    let along = if along_z { Vec3::Z } else { Vec3::X };
    let p = vec3(x, 0., z);
    let dim = |w, h, d| if along_z { [d, h, w] } else { [w, h, d] };
    b.stone
        .block([x, 0.177, z], dim(3.72, 0.19, 1.61), 0x786b61);
    let edge = along.cross(Vec3::Y);
    for sign in [-1., 1.] {
        let corner = p + along * (sign * 1.815) + Vec3::Y * 0.313;
        b.stone
            .block(corner.to_array(), dim(0.131, 0.136, 1.427), STONE);
        for i in -2..=2 {
            let center = p + along * (0.758 * i as f32) + Vec3::Y * 0.313 + edge * (sign * 0.78);
            b.stone
                .block(center.to_array(), dim(0.749, 0.136, 0.133), STONE);
        }
    }
    let (bed, tint) = if kind == SiteArchetype::FleetDepot {
        (&mut b.gravel, 0xf4c99c)
    } else {
        (&mut b.mulch, 0xd1c3b3)
    };
    bed.block([x, 0.293, z], dim(3.501, 0.086, 1.429), tint);
    if cfg!(target_arch = "wasm32") && kind == SiteArchetype::ParkingLot {
        // The larger leaf clusters already used beyond the first block
        // preserve the canopy silhouette without baking each twig.
        let base = p + Vec3::Y * 0.31;
        distant_tree(trees.at(base, height), rng, base, height, kind);
        return;
    }
    let tropical = kind == SiteArchetype::ScooterHub;
    if kind == SiteArchetype::GasStation {
        northeast::bed(b, trees, rng, p + Vec3::Y * 0.337, along, height);
        return;
    }
    if kind == SiteArchetype::FleetDepot {
        climate::desert_bed(b, p + Vec3::Y * 0.337, along, rng);
        // Fan palms along the side streets, clear of the loading bays.
        if along_z && height > 6.87 {
            palms::palm(
                trees.at(p, height),
                p + Vec3::Y * 0.31,
                along,
                height,
                tropical,
            );
        }
        return;
    }
    if tropical {
        palms::palm(
            trees.at(p, height),
            p + Vec3::Y * 0.31,
            along,
            height,
            tropical,
        );
        palms::tropical_bed(b, p + Vec3::Y * 0.337, along, rng);
        return;
    }
    if height > 0. {
        let variety = [0, 1, 0, 1, 2][rng.random_range(0..5)];
        let palette = FALL[variety];
        tree(
            trees.at(p, height),
            rng,
            p + Vec3::Y * 0.31,
            height,
            palette,
        );
    }
    for j in -2..=2 {
        let c = p + along * (j as f32 * 0.701) + Vec3::Y * 0.34;
        let h = rng.random_range(0.43..0.89);
        shrubs(b, rng, c, 0.499, h);
    }
    for _ in 0..37 {
        let along_pos = rng.random_range(-2.5..2.5);
        let offset = rng.random_range(0.96..1.52) * if rng.random_bool(0.5) { 1. } else { -1. };
        let pos = p + along * along_pos + along.cross(Vec3::Y) * offset + Vec3::Y * 0.149;
        b.foliage.maple(
            pos,
            rng.random_range(0.0..std::f32::consts::TAU),
            rng.random_range(0.093..0.213),
            FALL[rng.random_range(0..2)][rng.random_range(1..6)],
        );
    }
}

fn bench(b: &mut Block, x: f32, z: f32) {
    for sign in [-1., 1.] {
        let u = x + sign * 0.86;
        b.fixtures.block([u, 0.36, z], [0.075, 0.46, 0.48], LAMP);
        b.fixtures
            .block([u, 0.824, z - 0.241], [0.065, 0.615, 0.063], LAMP);
    }
    for k in 0..4 {
        b.walls.block(
            [x, 0.609, z - 0.186 + 0.131 * k as f32],
            [2.01, 0.05, 0.118],
            WOOD,
        );
        b.walls.block(
            [x, 0.743 + k as f32 * 0.113, z - 0.196],
            [2.01, 0.091, 0.047],
            WOOD,
        );
    }
    b.fixtures.post(x + 1.59, z, 0.14, 0.97, 0.25, LAMP);
    b.fixtures.post(x + 1.59, z, 0.97, 1.12, 0.201, 0x111a1f);
    b.fixtures.post(x + 1.59, z, 1.12, 1.181, 0.275, LAMP);
}

// Dimensions are the outside of the parapet. Keep the mechanical plant
// recessed from the edges even on a small retail unit.
pub(super) fn roof(b: &mut Block, x: f32, z: f32, w: f32, d: f32, y: f32, color: u32) {
    b.stone.block([x, y + 0.054, z], [w, 0.108, d], color);
    for sign in [-1., 1.] {
        b.stone.block(
            [x, y + 0.204, z + sign * (d - 0.26) / 2.],
            [w, 0.214, 0.261],
            COPING,
        );
        b.stone.block(
            [x + sign * (w - 0.26) / 2., y + 0.204, z],
            [0.256, 0.214, d - 0.53],
            COPING,
        );
    }
    // Standing seams and a short service run to a capped vent.
    for k in 1..(w / 1.23) as i32 {
        b.fixtures.block(
            [x - w / 2. + 1.23 * k as f32, y + 0.116, z],
            [0.041, 0.031, d - 0.57],
            0x565b61,
        );
    }
    let u = x + w * 0.21;
    let v = z - d * 0.12;
    b.fixtures
        .block([u, y + 0.473, v], [2.36, 0.68, 1.44], 0xaca9a0);
    b.fixtures
        .block([u, y + 0.839, v], [2.45, 0.067, 1.52], 0xd1cab8);
    for side in [-1., 1.] {
        b.fixtures
            .post(u + side * 0.584, v, y + 0.861, y + 0.886, 0.489, STEEL);
        for i in -3..=3 {
            b.fixtures.block(
                [u + side * 0.584 + i as f32 * 0.106, y + 0.896, v],
                [0.021, 0.024, 0.76],
                0x959797,
            );
        }
    }
    b.fixtures
        .block([x, y + 0.186, v], [0.42 * w, 0.122, 0.156], 0x83817d);
    b.fixtures
        .post(x - w * 0.219, v, y + 0.08, y + 0.734, 0.172, STEEL);
    b.fixtures
        .post(x - w * 0.219, v, y + 0.734, y + 0.812, 0.252, 0x878a87);
}

fn storefront(
    b: &mut Block,
    rng: &mut StdRng,
    x: f32,
    face: f32,
    w: f32,
    style: usize,
    exposed: f32,
) -> Option<Vec3> {
    let floors = [2, 3, 2, 1, 3, 2, 4][style % 7];
    let h = 3.84 + (floors - 1) as f32 * 3.22;
    let depth = rng.random_range(9.8..13.3);
    let z = face - depth * 0.5;
    let tint = [0xffece2, 0xdda392, 0xdfccbd, 0xb8a9a4, 0xd89f75, 0xe3c5b1][style % 6];
    let trim = [0x315357, 0x87322b, 0x344f71, 0x644536, 0x315342][style % 5];
    // Set back the street-level wall to leave real space under the lintel.
    b.brick
        .block([x, 1.51, z - 0.86], [w, 3.02, depth - 1.72], tint);
    b.brick
        .block([x, (h + 3.02) * 0.5, z], [w, h - 3.02, depth], tint);
    for side in [-1., 1.] {
        let u = x + side * (w * 0.5 - 0.248);
        b.brick
            .block([u, 1.51, face - 0.86], [0.496, 3.02, 1.73], tint);
        b.stone
            .block([u, 0.38, face - 0.817], [0.537, 0.77, 1.806], 0xb5a697);
    }
    shopfront::retail(b, x, face, w, style, trim);
    let clock = first::shop(b, x, face, w, style, trim, h);
    b.stone
        .block([x, h - 0.13, face + 0.12], [w, 0.23, 0.34], COPING);
    b.fixtures
        .block([x, h - 0.36, face + 0.085], [w, 0.121, 0.19], 0x59433b);
    roof(
        b,
        x,
        z,
        w,
        depth,
        h,
        [0x514e4e, 0x5d6263, 0x756f6a][style % 3],
    );
    if style.is_multiple_of(3) {
        let u = x - w * 0.237;
        b.brick
            .block([u, h + 0.779, z + 2.], [1.12, 1.48, 0.76], tint);
        b.stone
            .block([u, h + 1.54, z + 2.], [1.21, 0.166, 0.92], STONE);
    }
    let count = (w / 2.4).floor() as i32;
    let step = (w - 1.12) / count as f32;
    for level in 1..floors {
        let y = 5.21 + (level - 1) as f32 * 3.22;
        // Cast-stone string course and lintels break up the brickwork.
        b.stone
            .block([x, y - 1.255, face + 0.043], [w, 0.15, 0.184], 0xa78f77);
        for i in 0..count {
            let u = x + (i as f32 - (count - 1) as f32 * 0.5) * step;
            let width = step * 0.57;
            b.fixtures
                .block([u, y, face + 0.037], [width + 0.153, 2.089, 0.12], LAMP);
            let glass = if rng.random_bool(0.27) {
                &mut b.windows
            } else {
                &mut b.fixtures
            };
            glass.block([u, y, face + 0.106], [width, 1.94, 0.045], 0x445461);
            b.glass
                .block([u, y, face + 0.193], [width, 1.94, 0.012], 0xa1b1bf);
            if rng.random_bool(0.39) {
                let h = rng.random_range(0.268..0.812);
                b.walls.block(
                    [u, y + 0.968 - h * 0.5, face + 0.152],
                    [width, h, 0.019],
                    0xad9471,
                );
            }
            for u in [u - width * 0.51, u, u + width * 0.51] {
                b.fixtures
                    .block([u, y, face + 0.217], [0.056, 1.989, 0.076], STEEL);
            }
            for dy in [-0.192, 0.52] {
                b.fixtures
                    .block([u, y + dy, face + 0.228], [width, 0.052, 0.064], LAMP);
            }
            b.stone.block(
                [u, y - 1.048, face + 0.157],
                [width + 0.34, 0.151, 0.392],
                COPING,
            );
            b.stone.block(
                [u, y + 1.098, face + 0.093],
                [width + 0.248, 0.19, 0.23],
                0xc9ab92,
            );
            if style.is_multiple_of(2) {
                b.stone
                    .block([u, y + 1.108, face + 0.202], [0.213, 0.29, 0.11], STONE);
            }
        }
    }
    if exposed != 0. {
        let end = x + exposed * (w * 0.5 + 0.074);
        for level in 0..floors {
            let y = if level == 0 {
                1.79
            } else {
                5.21 + (level - 1) as f32 * 3.22
            };
            for mul in [-1., 0., 1.] {
                let v = z + mul * depth * 0.261;
                b.fixtures.block([end, y, v], [0.182, 2.01, 1.42], LAMP);
                let panes = if mul == 0. && level == 0 {
                    &mut b.windows
                } else {
                    &mut b.fixtures
                };
                panes.block([end + exposed * 0.116, y, v], [0.059, 1.8, 1.22], 0x405266);
                b.fixtures
                    .block([end + exposed * 0.156, y, v], [0.067, 1.88, 0.072], LAMP);
                b.fixtures.block(
                    [end + exposed * 0.158, y + 0.201, v],
                    [0.054, 0.069, 1.25],
                    LAMP,
                );
                b.stone
                    .block([end, y - 1.052, v], [0.388, 0.131, 1.58], STONE);
            }
        }
        b.fixtures
            .post(end, face - 0.843, 0.12, h - 0.119, 0.076, STEEL);
        b.stone
            .block([end, h - 0.119, z], [0.311, 0.222, depth], COPING);
    }
    for sign in [-1., 1.] {
        let u = x + sign * (w * 0.5 - 0.27);
        b.brick
            .block([u, h / 2., face + 0.063], [0.409, h - 0.45, 0.227], tint);
        b.fixtures
            .block([u, 2.27, face + 0.266], [0.286, 0.456, 0.21], LAMP);
        b.lights
            .block([u, 2.26, face + 0.346], [0.171, 0.306, 0.106], IVORY);
    }
    clock
}

// Nearer apartments have lintels and recessed double sashes. Keep their
// accents flat on the two visible faces and leave the far row simple.
fn skyline_windows(
    b: &mut Block,
    rng: &mut StdRng,
    face: Vec3,
    normal: Vec3,
    span: f32,
    (levels, pitch): (i32, f32),
    near: bool,
) {
    let rotation = Quat::from_rotation_y(normal.x.atan2(normal.z));
    let along = rotation * Vec3::X;
    let columns = (span / rng.random_range(2.8..4.2)).round() as i32;
    let step = (span - 1.45) / columns as f32;
    let width = step * rng.random_range(0.44..0.75);
    let warmth = rng.random_range(0.16..0.42);
    let height = rng.random_range(1.35..1.97);
    let shape = Mesh::from(Rectangle::new(width, height));
    let trim = if face.x.sin() + face.z.cos() > 0. {
        0xac947c
    } else {
        0x483d36
    };
    for floor in 0..levels {
        let y = pitch * (0.536 + floor as f32);
        if near && (floor == 0 || floor == levels - 1) {
            b.walls.add(
                Cuboid::default().into(),
                face + normal * 0.069 + Vec3::Y * (y + 1.126),
                vec3(span, 0.124, 0.198),
                rotation,
                trim,
            );
        }
        for k in 0..columns {
            let dx = (k as f32 - (columns - 1) as f32 * 0.5) * step;
            let p = face + along * dx + Vec3::Y * y;
            if near {
                b.walls.add(
                    Rectangle::new(width + 0.194, height + 0.213).into(),
                    p + normal * 0.035,
                    Vec3::ONE,
                    rotation,
                    trim,
                );
                b.walls.add(
                    Rectangle::new(0.08, height).into(),
                    p + normal * 0.094,
                    Vec3::ONE,
                    rotation,
                    LAMP,
                );
                b.fixtures.add(
                    Rectangle::new(width, 0.532).into(),
                    p + normal * 0.076 + Vec3::Y * (height * 0.5 - 0.264),
                    Vec3::ONE,
                    rotation,
                    0x354149,
                );
            }
            let pane = if rng.random_bool(warmth) {
                &mut b.windows
            } else {
                &mut b.fixtures
            };
            pane.add(
                shape.clone(),
                p + normal * 0.064,
                Vec3::ONE,
                rotation,
                0x35434d,
            );
        }
    }
}

// Broad, clustered sprays are enough to silhouette the far trees through
// haze. This is much smaller than the close-up mesh lining the sidewalks.
fn distant_tree(b: &mut Block, rng: &mut StdRng, base: Vec3, height: f32, kind: SiteArchetype) {
    if kind == SiteArchetype::GasStation {
        northeast::distant(b, rng, base, height);
        return;
    }
    let tropical = matches!(kind, SiteArchetype::FleetDepot | SiteArchetype::ScooterHub);
    let palette = if tropical {
        [0x173421, 0x244c2d, 0x355d2d, 0x537833, 0x819740, 0xb5b967]
    } else {
        FALL[rng.random_range(0..3)]
    };
    let phase = rng.random_range(0.0..std::f32::consts::TAU);
    let spread = if tropical {
        rng.random_range(0.146..0.172)
    } else {
        rng.random_range(0.182..0.266)
    };
    let axis = vec3(phase.sin() * 0.047, 1., phase.cos() * 0.047) * height;
    b.walls.limb(
        &[
            (base, 0.024 * height),
            (base + axis * 0.35, height * 0.016),
            (base + axis * 0.83, 0.024),
        ],
        6,
        0x523b31,
        phase,
    );
    for branch in 0..11 {
        let t = branch as f32 / 10.;
        let (s, c) = (phase + branch as f32 * 2.4).sin_cos();
        let reach = spread * rng.random_range(0.74..1.12) * (1. - (t - 0.35).powi(2) * 1.75);
        let origin = base + axis * (0.23 + 0.49 * t);
        let tip = origin + height * vec3(c * reach, 0.153, s * reach);
        b.walls
            .limb(&[(origin, 0.049), (tip, 0.015)], 4, 0x624534, phase);
        let tint = branch / 4;
        for j in 0..6 {
            let (sz, cx) = (phase + j as f32 * 2.4 + s).sin_cos();
            let dir = vec3(cx, rng.random_range(-0.54..1.71), sz).normalize();
            let size = height
                * if tropical {
                    rng.random_range(0.154..0.211)
                } else {
                    rng.random_range(0.172..0.291)
                };
            let side = Quat::from_axis_angle(dir, rng.random_range(-1.1..1.3)) * vec3(-sz, 0., cx);
            b.foliage.spray(
                tip,
                dir * size,
                side * size * 0.62,
                vec3(c, t, s) + dir * 0.5,
                palette[tint + rng.random_range(0..=3)],
                if tropical { Spray::Shrub } else { Spray::Maple },
                rng.random_range(0..8),
            );
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Downtown {
    Parks,
    Skyline(usize),
}

const SIDES: [Vec3; 4] = [Vec3::Z, Vec3::X, Vec3::NEG_Z, Vec3::NEG_X];

impl Downtown {
    pub(super) fn start(kind: SiteArchetype) -> Option<Self> {
        (kind == SiteArchetype::ParkingLot).then_some(Self::Parks)
    }

    pub(super) fn build(self, b: &mut Block, w: f32, d: f32, road: f32) -> Option<Self> {
        match self {
            Self::Parks => {
                first::park(b, w, d, road);
                Some(Self::Skyline(0))
            }
            Self::Skyline(side) => {
                downtown(b, w, d, road, side);
                (side + 1 < SIDES.len()).then_some(Self::Skyline(side + 1))
            }
        }
    }
}

fn downtown(b: &mut Block, w: f32, d: f32, road: f32, side: usize) {
    let mut rng = StdRng::seed_from_u64(17235 + side as u64);
    // Distinct streets give sight lines to the second block. Larger maps
    // push the nearest walls out to keep the lowest camera orbit clear.
    let normal = SIDES[side];
    let (along, depth, flank, roads) = if normal.x == 0. {
        (Vec3::X, d, w, [-w - 8.35, w + 8.35])
    } else {
        (Vec3::Z, w, d, [road, d + 8.35])
    };
    let size = |width, height, length| {
        if normal.x == 0. {
            [width, height, length]
        } else {
            [length, height, width]
        }
    };
    for (far, radius, gap) in [(false, 82_f32, 53.), (true, 124., 76.)] {
        let start = depth + gap;
        let set_back = start.max(radius);
        let span = (flank + gap).max(radius);
        let streets = if far {
            vec![(-span, span)]
        } else {
            vec![
                (-span, roads[0] - 4.85),
                (roads[0] + 4.85, roads[1] - 4.85),
                (roads[1] + 4.85, span),
            ]
        };
        for (mut left, right) in streets {
            if right - left < 7. {
                continue;
            }
            let middle = (left + right) * 0.5;
            let center = along * middle - normal * set_back;
            b.stone
                .block(center.to_array(), size(right - left, 0.23, 27.), 0x86817b);
            while left + 6. < right {
                let width = if right - left < 28. {
                    right - left
                } else {
                    rng.random_range(12.5..21.)
                };
                let u = left + 0.5 * width;
                let length = rng.random_range(8.1..12.6);
                let distance = set_back + rng.random_range(0.1..7.8);
                let origin = along * u - normal * (distance + length * 0.5);
                // At the minimum pitch, the view rises ~22 cm per metre
                // outside the lot. Leave room below that line for vents.
                let max_floors = (((distance - depth) * 0.217 - 1.9) / 3.07).floor() as i32;
                let floors = rng.random_range(if far { 4 } else { 2 }..=max_floors);
                let h = 0.94 + 3.07 * floors as f32;
                let wall = [0x976350, 0x765040, 0x8b7870, 0x847370, 0x776455, 0x625c5c]
                    [rng.random_range(0..6)];
                b.walls.block(
                    (origin + Vec3::Y * (h * 0.5)).to_array(),
                    size(width, h, length),
                    wall,
                );
                b.fixtures.block(
                    (origin + Vec3::Y * h).to_array(),
                    size(width + 0.31, 0.32, length + 0.31),
                    0x665d56,
                );
                b.walls.block(
                    (origin + Vec3::Y * (h + 0.18)).to_array(),
                    size(width + 0.11, 0.118, length + 0.11),
                    0xb4a398,
                );
                if rng.random_bool(0.72) {
                    let plant = origin + along * width * 0.19 + Vec3::Y * (h + 0.88);
                    b.walls
                        .block(plant.to_array(), size(4.1, 1.31, 3.35), 0x756966);
                    b.fixtures.block(
                        (plant + Vec3::Y * 0.734).to_array(),
                        size(4.32, 0.2, 3.56),
                        0x534d49,
                    );
                }
                // On WebGL retain the light pattern without individual sash trim.
                let trim = !far && !cfg!(target_arch = "wasm32");
                skyline_windows(
                    b,
                    &mut rng,
                    origin + normal * length * 0.5,
                    normal,
                    width,
                    (floors, 3.07),
                    trim,
                );
                if u.abs() > 18. {
                    let side = along * -u.signum();
                    skyline_windows(
                        b,
                        &mut rng,
                        origin + side * width * 0.5,
                        side,
                        length,
                        (floors, 3.07),
                        trim,
                    );
                }
                let clearance = (distance - depth) * 0.212 - h;
                if clearance > 4.72 && (u * 0.23).sin() > 0.58 {
                    first::cistern(b, origin - along * width * 0.233 + Vec3::Y * (h + 0.24));
                }
                if !far {
                    for i in [-1., 0., 1.] {
                        let p = along * (u + i * width * 0.31)
                            - normal * (set_back - rng.random_range(6.6..11.));
                        let h = rng.random_range(4.8..8.45);
                        distant_tree(b, &mut rng, p, h, SiteArchetype::ParkingLot);
                    }
                }
                left += width + rng.random_range(0.5..4.8);
            }
        }
    }
}

pub(super) fn layout(
    b: &mut Block,
    lamps: &mut Vec<Vec3>,
    w: f32,
    d: f32,
    road: f32,
    kind: SiteArchetype,
) -> Trees {
    let canal = kind == SiteArchetype::Curbside;
    let mut trees = Trees::default();
    let tropical = kind == SiteArchetype::ScooterHub;
    let mut rng = StdRng::seed_from_u64(1966 + kind as u64);
    let north = canal || matches!(kind, SiteArchetype::GasStation | SiteArchetype::Marina);
    // One continuous street, just below the station asphalt datum. Sidewalks
    // stop at the public lanes, even for sites with a mid-block entrance.
    if !north && kind != SiteArchetype::Dirtworks {
        b.paving
            .block([0., -0.161, 0.], [380., 0.28, 380.], 0xdddddf);
    }
    match kind {
        SiteArchetype::Dirtworks | SiteArchetype::Frostpeak => return trees,
        SiteArchetype::FleetDepot => {
            industrial::district(b, w, d, road);
            industrial::skyline(b, w, d);
        }
        SiteArchetype::ScooterHub => saigon::district(b, w, d, road),
        SiteArchetype::Marina => {
            super::marina::district(b, &mut trees, lamps, &mut rng);
            return trees;
        }
        SiteArchetype::GasStation => waterfront::district(b, lamps, w, d, road),
        SiteArchetype::Curbside => waterfront::channel(b, lamps, w, d),
        SiteArchetype::ParkingLot => {} // Parks and skyline follow the storefronts.
    }
    let front = d + 4.;
    let rear = -d - 8.;
    for sign in [-1., 1.] {
        if north && !canal {
            northeast::verge(b, &mut rng, w, d, road, sign);
        }
        crossing(b, w, sign, road);
        boulevard(b, w, d, road, sign);
        let mut n = 0;
        let mut z = rear + 1.;
        while z < front {
            if (z - road).abs() > 4. {
                b.stone
                    .block([sign * (w + 2.), 0.02, z], [4., 0.22, 1.977], CONCRETE);
                b.stone
                    .block([sign * (w + 3.911), 0.054, z], [0.179, 0.184, 1.97], COPING);
                // Reserve enough clear sidewalk for all three operators.
                let gathering =
                    sign < 0. && (z - road - super::super::host::MEETING_POINT).abs() < 5.;
                if !gathering && (z - road).abs() > 7. && z > rear + 4. && z < front - 4. {
                    let x = sign * (w + 2.48);
                    if n % 5 == 2 {
                        let h = rng.random_range(5.6..8.2);
                        bed(b, &mut trees, &mut rng, vec2(x, z), true, h, kind);
                    } else if n % 10 == 0 {
                        lamps.push(vec3(x, 4.43, z));
                    }
                }
            }
            z += 2.;
            n += 1;
        }
        // North-south streets align with the cross street on the active map.
        let lane = sign * (w + 8.35);
        let downtown = kind == SiteArchetype::ParkingLot;
        let reach = if downtown { 110.0_f32.max(d + 62.) } else { 0. };
        let segments = if downtown {
            ((reach + road.abs()) / 5.2).ceil() as i32
        } else {
            16
        };
        for k in -segments..=segments {
            let z = road + k as f32 * 5.2;
            if downtown && z.abs() + 2.6 > reach {
                continue;
            }
            if (z - road).abs() < 7. || (z - front - 4.35).abs() < 7. {
                continue;
            }
            for dx in [-0.119, 0.119] {
                b.paint
                    .block([lane + dx, -0.018, z], [0.102, 0.013, 5.19], 0xdcb04c);
            }
        }
        for k in 0..10 {
            let x = sign * (w + 0.32 + 0.358 * k as f32);
            b.paint
                .block([x, -0.018, road], [0.183, 0.013, 7.54], ASPHALT_WHITE);
        }
        for k in 0..20 {
            let x = sign * (w + 14.67 + 4. * k as f32);
            if downtown {
                if x.abs() > 108_f32.max(w + 60.) {
                    break;
                }
                b.paint
                    .block([x, -0.018, front + 4.35], [2.32, 0.013, 0.127], 0xe9be4d);
            }
            b.paint
                .block([x, -0.018, road], [2.32, 0.013, 0.127], 0xe9be4d);
        }
        for k in 0..8 {
            let x = lane + (k as f32 - 3.5) * 1.01;
            for edge in [-1., 1.] {
                b.paint.block(
                    [x, -0.018, road + edge * 5.38],
                    [0.48, 0.013, 2.14],
                    ASPHALT_WHITE,
                );
            }
        }
        // A planted verge breaks up the paved space across each side street.
        for k in 0..((front - rear) / 4.) as i32 {
            let z = rear + 2. + k as f32 * 4.;
            if (z - road).abs() < 5. {
                continue;
            }
            b.stone
                .block([sign * (w + 16.1), 0.02, z], [6.8, 0.22, 3.973], CONCRETE);
            if k % 3 == 0 && (z - road).abs() > 8. {
                let h = rng.random_range(6.9..9.8);
                bed(
                    b,
                    &mut trees,
                    &mut rng,
                    vec2(sign * (w + 16.), z),
                    true,
                    h,
                    kind,
                );
            }
        }
    }
    for k in 0..w as i32 {
        let x = -w + 1. + 2. * k as f32;
        let slab = [0xa79e91, 0xa49e93, 0xaaa499, 0xa0958d][k as usize % 4];
        for (z, depth, tint) in [
            (-d - 1., 2., slab),
            (-d - 3., 2., CONCRETE),
            (-d - 5., 2., slab),
            (-d - 7., 2., CONCRETE),
            (d + 1., 2., CONCRETE),
            (d + 3., 2., slab),
        ] {
            b.stone
                .block([x, 0.02, z], [1.978, 0.22, depth - 0.022], tint);
        }
        for z in [-d - 0.098, d + 3.902] {
            b.stone.block([x, 0.055, z], [1.978, 0.184, 0.185], COPING);
        }
        if k % 4 == 2 {
            let h = rng.random_range(7.1..9.45);
            bed(b, &mut trees, &mut rng, vec2(x, -d - 2.1), false, h, kind);
            if k % 12 != 6 {
                let front_h = rng.random_range(3.7..5.4);
                bed(
                    b,
                    &mut trees,
                    &mut rng,
                    vec2(x, d + 2.26),
                    false,
                    front_h,
                    kind,
                );
            }
        }
        if k % 8 == 0 && k > 0 {
            // Group seating and lampposts between the planters, leaving
            // two uninterrupted walking lanes behind the furniture.
            lamps.push(vec3(x - 1.57, 4.42, -d - 1.56));
            if kind != SiteArchetype::FleetDepot {
                bench(b, x, -d - 2.1);
            }
        }
        if k % 8 == 0 && k > 0 {
            lamps.push(vec3(x, 4.42, d + 2.821));
        }
        if k % 8 == 4 {
            bench(b, x, d + 1.13);
        }
        if north || tropical || kind == SiteArchetype::FleetDepot {
            continue;
        }
        // Windrows against the lip of the sidewalk. Keep the traffic
        // surface and its interactive markers untouched.
        let mut wind = StdRng::seed_from_u64(k as u64 + 1983);
        for z in [-d - 0.41, d + 3.61] {
            for _ in 0..wind.random_range(2..15) {
                let p = vec3(
                    x + wind.random_range(-0.95..0.95),
                    0.138,
                    z + wind.random_range(-0.15..0.15),
                );
                b.foliage.maple(
                    p,
                    wind.random_range(0.0..std::f32::consts::TAU),
                    wind.random_range(0.08..0.19),
                    FALL[wind.random_range(0..2)][wind.random_range(0..6)],
                );
            }
        }
    }
    for i in 0..(w / 2.) as i32 {
        let x = -w + 2. + 4. * i as f32;
        b.paint
            .block([x, -0.018, front + 4.35], [2.18, 0.013, 0.12], 0xe5ba4c);
    }
    // A second sidewalk and shop windows across the southern road. Keep
    // the two north-south streets open through both blocks, including the
    // crosswalks on the far side of the intersection.
    let curb = front + 8.7;
    for k in 0..(w as i32 + 4) {
        let x = -w - 3. + 2. * k as f32;
        for i in 0..4 {
            b.stone.block(
                [x, 0.02, curb + 1. + i as f32 * 2.],
                [1.978, 0.22, 1.978],
                if (i + k) % 3 == 0 { 0xa59f96 } else { CONCRETE },
            );
        }
        b.stone
            .block([x, 0.055, curb + 0.098], [1.978, 0.184, 0.185], COPING);
        if k % 5 == 2 {
            let h = rng.random_range(5.1..8.2);
            bed(b, &mut trees, &mut rng, vec2(x, curb + 2.2), false, h, kind);
        } else if k % 10 == 0 && k > 0 {
            lamps.push(vec3(x, 4.42, curb + 1.21));
        }
    }
    for sign in [-1., 1.] {
        for z in [rear - 21., curb + 21.] {
            if north && z < rear {
                continue;
            }
            b.stone
                .block([sign * (w + 16.1), 0.02, z], [6.8, 0.22, 41.98], CONCRETE);
        }
        for i in 0..2 {
            let x = sign * (w + 26.5 + i as f32 * 14.);
            if !north {
                b.stone
                    .block([x, 0.02, rear - 2.], [13.98, 0.22, 3.98], CONCRETE);
            }
            b.stone
                .block([x, 0.02, curb + 6.], [13.98, 0.22, 11.98], CONCRETE);
            let h = rng.random_range(6.2..9.5);
            bed(b, &mut trees, &mut rng, vec2(x, curb + 3.), false, h, kind);
        }
    }
    trees
}

/// Model both blocks facing local +Z. The southern block rotates as a
/// whole so shop signs, stock and windows all face the public pavement.
pub(super) fn frontage(
    back: &mut Block,
    w: f32,
    rear: f32,
    kind: SiteArchetype,
    opposite: bool,
) -> Clock {
    match kind {
        SiteArchetype::FleetDepot => industrial::frontage(back, w, rear, opposite),
        SiteArchetype::ScooterHub => saigon::frontage(back, w, rear, opposite),
        SiteArchetype::Marina | SiteArchetype::Dirtworks | SiteArchetype::Frostpeak => {}
        SiteArchetype::GasStation => retail::frontage(back, w, rear, opposite),
        SiteArchetype::Curbside => {}
        SiteArchetype::ParkingLot => return shopping_street(back, w, rear, opposite),
    }
    Clock::default()
}

fn shopping_street(back: &mut Block, w: f32, rear: f32, opposite: bool) -> Clock {
    let kind = SiteArchetype::ParkingLot;
    let mut clock = Clock::default();
    let mut rng = StdRng::seed_from_u64(19135 + kind as u64 + if opposite { 97 } else { 0 });
    let mut start = -w - 4.;
    let mut style = if opposite { 4 } else { 0 };
    while start < w + 4. {
        let remaining = w + 4. - start;
        let width = if remaining < 20. {
            remaining
        } else {
            rng.random_range(9.5..14.5)
        };
        let face = rear - rng.random_range(0.14..0.71);
        let end = if start == -w - 4. {
            -1.
        } else if width == remaining {
            1.
        } else {
            0.
        };
        clock.0 = storefront(
            back,
            &mut rng,
            start + width / 2.,
            face,
            width - 0.119,
            style,
            end,
        )
        .or(clock.0);
        start += width;
        style += 1;
    }
    for sign in [-1., 1.] {
        for i in 0..2 {
            let u = sign * (w + 26.5 + i as f32 * 14.);
            clock.0 = storefront(
                back,
                &mut rng,
                u,
                rear - 4.,
                13.92,
                style,
                if i == 0 { -sign } else { sign },
            )
            .or(clock.0);
            style += 1;
        }
    }
    clock
}

pub(super) fn towers(b: &mut Block, w: f32, d: f32) {
    saigon::skyline(b, w, d);
}

// Mark the public shoulders and side-street approaches. Leave the entire
// eight-metre crossing clear, including the ends of the two playable lanes.
fn boulevard(b: &mut Block, w: f32, d: f32, road: f32, side: f32) {
    let lane = (w + 8.35) * side;
    let front = d + 8.35;
    for z in [road, front] {
        for i in 0..8 {
            // The original crossing only covered the station access.
            let u = lane + (i as f32 - 3.5) * 1.01;
            if z == front {
                for edge in [-1., 1.] {
                    b.paint.block(
                        [u, -0.015, z + edge * 5.466],
                        [0.469, 0.009, 2.118],
                        ASPHALT_WHITE,
                    );
                }
            }
            let center = z + (i as f32 - 3.5) * 0.936;
            b.paint.block(
                [lane + side * 5.894, -0.015, center],
                [2.098, 0.009, 0.436],
                ASPHALT_WHITE,
            );
            if z == front {
                b.paint.block(
                    [lane - side * 5.894, -0.015, center],
                    [2.098, 0.009, 0.436],
                    ASPHALT_WHITE,
                );
            }
        }
        for direction in [-1., 1.] {
            let x = lane - 1.967 * direction;
            b.paint.block(
                [x, -0.015, z + direction * 7.46],
                [3.588, 0.009, 0.231],
                ASPHALT_WHITE,
            );
        }
    }
    let start = road + 6.924;
    let end = front - 6.924;
    if end > start {
        for dx in [-3.986, 3.986] {
            b.paint.block(
                [lane + dx, -0.013, (start + end) / 2.],
                [0.119, 0.009, end - start],
                ASPHALT_WHITE,
            );
        }
    }
    for dz in [-3.737, 3.737] {
        let x = (w + 33.06) * side;
        for z in [road, front] {
            b.paint
                .block([x, -0.016, z + dz], [36., 0.012, 0.119], ASPHALT_WHITE);
        }
    }
    // A two-sided reflector sign placed entirely on the pavement. Keep
    // the camera side low enough to see the last pair of open stalls.
    // The western route to the panel runs 1.32 m from the property line.
    // Stand the sign on the curb side, clear of the running lane.
    let x = side * (w + if side < 0. { 2.94 } else { 1.16 });
    let z = road + 5.096;
    b.fixtures.post(x, z, 0.12, 0.281, 0.154, STEEL);
    b.fixtures.post(x, z, 0.26, 2.782, 0.057, 0x72706c);
    b.fixtures
        .block([x, 2.357, z], [1.171, 1.415, 0.129], IVORY);
    b.walls
        .block([x, 2.357, z], [1.071, 1.316, 0.137], 0x214c6c);
    for face in [-1., 1.] {
        let v = z + face * 0.079;
        b.windows.block([x, 2.445, v], [0.575, 0.286, 0.035], IVORY);
        for pin in [-1., 1.] {
            b.windows
                .block([x + pin * 0.146, 2.69, v], [0.077, 0.227, 0.033], IVORY);
        }
        b.windows.block([x, 2.269, v], [0.259, 0.092, 0.037], IVORY);
        b.windows.block([x, 2.103, v], [0.081, 0.276, 0.033], IVORY);
        b.windows
            .block([x + 0.147, 1.966, v], [0.373, 0.082, 0.033], IVORY);
    }
}

#[cfg(test)]
#[test]
fn storefronts_leave_two_unbroken_walking_lanes() {
    use SiteArchetype::*;
    // Both pedestrian paths are off-map, so the simulation's normal tile
    // checks cannot catch a new bench, sandwich board or cart in their way.
    for (kind, w, d, road) in [
        (ParkingLot, 32., 26., -20.),
        (GasStation, 32., 26., -20.),
        (FleetDepot, 60., 42., -2.),
        (ScooterHub, 60., 42., 30.),
    ] {
        let check = |block: &Block, south: bool, mirror: bool| {
            let (lo, hi) = super::super::people::clearance(w, d, south);
            for batch in [
                &block.stone,
                &block.walls,
                &block.fixtures,
                &block.paint,
                &block.brick,
                &block.glass,
            ] {
                let Some(mesh) = &batch.0 else { continue };
                for tri in mesh.triangles().unwrap() {
                    let [a, b, c] = tri
                        .vertices
                        .map(|v| if mirror { vec3(-v.x, v.y, -v.z) } else { v });
                    let min = a.min(b).min(c);
                    let max = a.max(b).max(c);
                    assert!(
                        !max.cmpgt(lo).all() || !min.cmplt(hi).all(),
                        "{kind:?} south={south} mirror={mirror} obstruction between {min:?} and {max:?}"
                    );
                }
            }
        };
        let mut block = Block::default();
        let trees = layout(&mut block, &mut Vec::new(), w, d, road, kind);
        for south in [false, true] {
            check(&block, south, false);
            for (_, tree) in &trees.0 {
                check(tree, south, false);
            }
            if south || kind != GasStation {
                let mut row = Block::default();
                frontage(&mut row, w, -d - if south { 20.7 } else { 8. }, kind, south);
                check(&row, south, south);
            }
        }
    }
}

#[test]
fn first_street_builds_the_parks_and_both_city_rows_on_every_side() {
    let first = Downtown::start(SiteArchetype::ParkingLot).unwrap();
    let mut parks = Block::default();
    let mut next = first.build(&mut parks, 32., 26., -22.);
    assert!(parks.paint.0.is_some() && parks.brick.0.is_some());
    for normal in SIDES {
        let pass = next.unwrap();
        let mut block = Block::default();
        next = pass.build(&mut block, 32., 26., -22.);
        let mut near = false;
        let mut far = false;
        for &p in block
            .windows
            .0
            .unwrap()
            .attribute(Mesh::ATTRIBUTE_POSITION)
            .unwrap()
            .as_float3()
            .unwrap()
        {
            let depth = -Vec3::from_array(p).dot(normal);
            assert!(depth > 80., "apartment intrudes on foreground {p:?}");
            near |= depth < 110.;
            far |= depth > 120.;
        }
        assert!(near && far, "missing lit windows facing {normal:?}");
    }
    assert!(next.is_none());
    assert!(Downtown::start(SiteArchetype::GasStation).is_none());
}
