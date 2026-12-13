//! One purchased module per bay. Neighbouring modules can share an enamel
//! surround over an empty aisle. Only purchased modules carry solar cells.
use super::*;
use crate::live::bay;
use bevy::light::NotShadowCaster;

const SETBACK: f32 = 1.36;
const POST_Z: f32 = bay::PV_POST.y - (bay::PITCH - SETBACK);
const PANEL_HEIGHT: f32 = 4.90;

/// A single fascia may span several bays. Only the purchased panels above
/// the individual chargers are selectable, never the walkway between them.
#[derive(Component)]
pub(in crate::live) struct CanopyDeck {
    panels: Vec<((i32, i32), Vec2)>,
}

impl CanopyDeck {
    pub(in crate::live) fn hit(&self, ray: Ray3d) -> Option<(i32, i32)> {
        if ray.direction.y >= 0. {
            return None;
        }
        let t = ray.intersect_plane(Vec3::Y * PANEL_HEIGHT, InfinitePlane3d::new(Vec3::Y))?;
        let at = ray.get_point(t).xz();
        self.panels.iter().find_map(|&(pad, center)| {
            (at - center)
                .abs()
                .cmple(vec2(1.97, 3.5))
                .all()
                .then_some(pad)
        })
    }
}

#[cfg(test)]
#[test]
fn a_joined_roof_selects_each_bay_but_not_the_walkway_or_underside() {
    let roof = CanopyDeck {
        panels: vec![((8, 9), vec2(-4., 0.)), ((10, 9), vec2(4., 0.))],
    };
    let down = |x| Ray3d::new(vec3(x, 14., 0.), Dir3::NEG_Y);
    assert_eq!(roof.hit(down(-4.)), Some((8, 9)));
    assert_eq!(roof.hit(down(4.)), Some((10, 9)));
    assert_eq!(roof.hit(down(0.)), None);
    assert_eq!(roof.hit(down(6.1)), None);
    assert_eq!(roof.hit(Ray3d::new(vec3(4., 1., 0.), Dir3::Y)), None);
    assert_eq!(roof.hit(Ray3d::new(vec3(4., 1., 0.), Dir3::NEG_Y)), None);
}

fn join(grid: &SiteGrid, left: (i32, i32, i32), right: (i32, i32, i32)) -> bool {
    let (y, dy, x) = left;
    let (v, dv, u) = right;
    y == v
        && dy == dv
        && (u == x + 1
            || (u == x + 2
                && [y, y + dy].into_iter().all(|j| {
                    let t = grid.get_content(x + 1, j);
                    t.is_driveable() && !t.is_public_road()
                })))
}

pub(in super::super) fn build(
    grid: &SiteGrid,
    center: impl Fn(i32, i32) -> Vec3,
    parent: &mut ChildSpawnerCommands,
    meshes: &mut Assets<Mesh>,
    mats: &mut Assets<StandardMaterial>,
    server: &AssetServer,
) {
    let mut modules: Vec<_> = grid
        .photovoltaic_canopies
        .iter()
        .flat_map(|c| {
            c.covered_bay_positions
                .iter()
                .zip(&c.covered_charger_positions)
                .map(|(&(x, y), &(_, j))| (y, j - y, x))
        })
        .collect();
    if modules.is_empty() {
        return;
    }
    // Share the geometry, but cut away each post independently. A camera
    // looking in from one side should still see the other side of the bay.
    let support = Mesh3d(meshes.add(column()));
    let finish = MeshMaterial3d(mats.add(StandardMaterial {
        perceptual_roughness: 0.38,
        metallic: 0.33,
        ..default()
    }));
    modules.sort_unstable();
    for row in modules.chunk_by(|&a, &b| join(grid, a, b)) {
        let (y, dy, x) = row[0];
        let end = row.last().unwrap().2;
        let pivot = (center(x, y) + center(end, y)) * 0.5 - Vec3::Z * (dy as f32) * SETBACK;
        let rotation = Quat::from_rotation_y(if dy > 0 { 0. } else { std::f32::consts::PI });
        let radius = ((end - x) as f32 * bay::PITCH + 3.94) / 2.;
        parent
            .spawn((
                Transform::from_translation(pivot).with_rotation(rotation),
                Visibility::default(),
            ))
            .with_children(|root| {
                let mut frame = Block::default();
                let mut pv = Batch::default();
                for &(_, _, i) in row {
                    let local_x = (center(i, y).x - pivot.x) * dy as f32;
                    for side in [-1., 1.] {
                        let local = vec3(local_x + side * bay::PV_POST.x, 0., POST_Z);
                        root.spawn((
                            Transform::from_translation(local),
                            support.clone(),
                            finish.clone(),
                            Obstacle::canopy_post(pivot + rotation * local),
                        ));
                    }
                    module(&mut frame, &mut pv, root, local_x);
                }
                for gap in row.windows(2) {
                    let left = gap[0].2;
                    if gap[1].2 == left + 2 {
                        let u = (center(left + 1, y).x - pivot.x) * dy as f32;
                        walkway(&mut frame, u);
                    }
                }
                // Insulated steel deck and recessed underside.
                for (h, t, color) in [(4.01, 0.10, 0xeee6d8), (4.75, 0.08, 0x4b4b51)] {
                    frame
                        .fixtures
                        .block([0., h, 0.], [2. * radius - 0.35, t, 6.42], color);
                    frame
                        .fixtures
                        .block([0., h + 0.004, 0.], [2. * radius - 0.82, t, 6.99], color);
                }
                for dz in -8..=8 {
                    frame.fixtures.block(
                        [0., 3.952, dz as f32 * 0.37],
                        [2. * radius - 0.52, 0.018, 0.029],
                        0x908781,
                    );
                }
                for side in [-1., 1.] {
                    // Continuous drain channel with rolled edges. The
                    // longitudinal light strips are mounted on the fascia.
                    for (z, y, depth, h, paint) in [
                        (3.333, 4.80, 0.241, 0.025, 0x2f3439),
                        (3.217, 4.84, 0.033, 0.082, 0xaeb8be),
                        (3.449, 4.83, 0.034, 0.071, 0x8c969f),
                    ] {
                        frame.fixtures.block(
                            [0., y, side * z],
                            [2. * radius - 0.89, h, depth],
                            paint,
                        );
                    }
                }
                root.spawn((
                    Transform::IDENTITY,
                    Visibility::Inherited,
                    Obstacle::new(pivot + Vec3::Y * 4.39, radius * 2., 1.19, 7.3),
                    CanopyDeck {
                        panels: row
                            .iter()
                            .map(|&(j, dy, i)| ((i, j + dy), vec2(center(i, j).x, pivot.z)))
                            .collect(),
                    },
                ))
                .with_children(|deck| {
                    bake(frame, deck, meshes, mats, server);
                    deck.spawn((
                        Mesh3d(meshes.add(pv.0.expect("a purchased solar module"))),
                        MeshMaterial3d(mats.add(StandardMaterial {
                            metallic: 0.43,
                            perceptual_roughness: 0.20,
                            reflectance: 0.62,
                            ..default()
                        })),
                    ));
                    trim(deck, meshes, mats, server, radius);
                });
            });
    }
}

fn column() -> Mesh {
    let mut metal = Batch::default();
    for (start, top, radius, tint) in [
        (0., 0.074, bay::PV_FOOT, 0x575351),
        (0.074, 0.095, 0.209, 0x777775),
        (0.095, 0.16, 0.149, 0x363938),
        (0.16, 0.26, 0.173, 0x303132),
        (0.26, 0.708, 0.168, 0x44494c),
        (0.708, 0.772, 0.171, 0xf4ac23),
        (0.772, 0.808, 0.171, 0xe3dfd2),
        (0.808, 0.842, 0.173, 0x2f3137),
        (0.842, 3.814, 0.128, 0xbeb6a9),
        (3.814, 3.877, 0.156, 0x5a5e5e),
    ] {
        metal.post(0., 0., start, top, radius, tint);
    }
    for k in 0..4 {
        let (s, c) = ((k as f32 + 0.5) * std::f32::consts::FRAC_PI_2).sin_cos();
        metal.post(0.181 * s, 0.181 * c, 0.095, 0.134, 0.017, 0xaaaeb1);
    }
    // Rainwater pipe and straps down the back of the post.
    metal.post(0., -0.18, 0.1, 3.86, 0.042, 0x999996);
    for h in [0.83, 1.89, 3.17] {
        metal.post(0., -0.18, h, h + 0.059, 0.049, STEEL);
        metal.block([0., h + 0.03, -0.136], [0.082, 0.04, 0.105], STEEL);
    }
    metal.0.unwrap()
}

// Only gaps between purchased modules receive these unpowered service
// decks. Interrupted standing seams leave room for the inspection hatch.
fn walkway(b: &mut Block, x: f32) {
    let deck = &mut b.fixtures;
    for n in -3..=3 {
        let u = x + n as f32 * 0.568;
        deck.block(
            [u, 4.801, 0.],
            [0.551, 0.028, 6.394],
            if n % 2 == 0 { 0x555b64 } else { 0x5a6068 },
        );
        deck.block([u + 0.266, 4.835, 0.], [0.026, 0.055, 6.39], 0x858b95);
    }
    for side in [-1., 1.] {
        deck.block(
            [x + side * 2.031, 4.826, 0.],
            [0.162, 0.081, 6.41],
            0x888f98,
        );
        deck.block([x + side * 1.947, 4.842, 0.], [0.031, 0.09, 6.41], 0xbac2c5);
    }
    deck.block([x, 4.87, -1.99], [1.274, 0.047, 1.48], 0x343b42);
    deck.block([x, 4.911, -1.99], [1.219, 0.044, 1.423], 0x8d9195);
    for n in -4..=4 {
        deck.block(
            [x, 4.94, -1.99 + 0.115 * n as f32],
            [0.997, 0.02, 0.05],
            0x44494e,
        );
    }
}

fn module(b: &mut Block, glass: &mut Batch, root: &mut ChildSpawnerCommands, x: f32) {
    // Columns stand either side of the equipment, clear of both doors.
    for side in [-1., 1.] {
        let u = x + side * bay::PV_POST.x;
        let z = POST_Z;
        b.fixtures
            .block([u, 3.88, -0.12], [0.21, 0.15, 6.12], STEEL);
        b.fixtures
            .rod(vec3(u, 3.03, z), vec3(u, 3.85, z + 1.49), 0.079, 0x817f7b);
        for p in [-1.98, 1.88] {
            b.fixtures
                .block([x + side * 0.98, 3.918, p], [0.88, 0.069, 0.32], 0x343233);
            b.lights
                .block([x + side * 0.98, 3.872, p], [0.76, 0.029, 0.235], IVORY);
            for k in -2..=2 {
                b.fixtures.block(
                    [x + side * 0.98 + k as f32 * 0.15, 3.852, p],
                    [0.019, 0.02, 0.295],
                    0x525451,
                );
            }
        }
    }
    root.spawn((
        PointLight {
            color: lot::color(0xffc786),
            intensity: 740000.,
            radius: 0.5,
            range: 6.75,
            ..default()
        },
        Transform::from_xyz(x, 3.49, 1.58),
    ));
    b.fixtures
        .block([x, 4.834, 0.], [3.65, 0.084, 6.38], 0x9eabb4);
    for lane in 0..4 {
        let u = x + (lane as f32 - 1.5) * 0.905;
        for rank in -1..=1 {
            let v = rank as f32 * 2.11;
            utilities::laminate(
                glass,
                vec3(u, PANEL_HEIGHT, v),
                vec2(0.888, 2.082),
                Quat::IDENTITY,
                (lane + rank + 1) as usize,
            );
        }
    }
}

fn trim(
    root: &mut ChildSpawnerCommands,
    meshes: &mut Assets<Mesh>,
    mats: &mut Assets<StandardMaterial>,
    server: &AssetServer,
    radius: f32,
) {
    let width = radius - 0.52;
    let sign_width = (width * 1.46).min(7.28);
    let paint = mats.add(StandardMaterial {
        clearcoat: 0.72,
        emissive: LinearRgba::rgb(0.114, 0.004, 0.006),
        clearcoat_perceptual_roughness: 0.13,
        ..lot::finish(0xd11b24, 0.27, 0.27)
    });
    let chrome = mats.add(lot::finish(0xddd6c6, 0.23, 0.75));
    let band = mats.add(StandardMaterial {
        emissive: LinearRgba::rgb(11.5, 5.9, 2.1),
        ..lot::finish(0xffda9c, 0.29, 0.12)
    });
    let scale = Transform::from_scale(vec3(1., 1., 1.645));
    root.spawn((
        Mesh3d(meshes.add(lot::fascia(
            width,
            &[
                (3.94, 0.38, -1.),
                (3.96, 0.45, -0.71),
                (4., 0.50, -0.37),
                (4.065, 0.52, 0.),
                (4.68, 0.52, 0.),
                (4.75, 0.50, 0.38),
                (4.80, 0.455, 0.75),
                (4.82, 0.38, 1.),
            ],
            0.,
        ))),
        MeshMaterial3d(paint),
        scale,
    ));
    let gap = sign_width / 2. + 0.22;
    for (h, t, gap, mat) in [
        (4.06, 0.035, 0., chrome.clone()),
        (4.28, 0.049, gap, band.clone()),
        (4.43, 0.049, gap, band),
        (4.663, 0.036, 0., chrome),
    ] {
        root.spawn((
            Mesh3d(meshes.add(lot::fascia(
                width,
                &[(h, 0.527, 0.), (h + t, 0.527, 0.)],
                gap,
            ))),
            MeshMaterial3d(mat),
            scale,
        ));
    }
    root.spawn((
        Mesh3d(meshes.add(Rectangle::new(sign_width, (sign_width * 0.092).min(0.54)))),
        MeshMaterial3d(mats.add(StandardMaterial {
            base_color_texture: Some(server.load("kw://v2/art/sign.png")),
            alpha_mode: AlphaMode::Mask(0.5),
            emissive: LinearRgba::rgb(5.7, 3.9, 2.2),
            ..default()
        })),
        Transform::from_xyz(0., 4.367, 3.64),
        NotShadowCaster,
    ));
}
