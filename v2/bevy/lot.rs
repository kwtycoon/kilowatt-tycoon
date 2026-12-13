//! The static forecourt and lighting rig. All measurements are in metres.
pub(super) use super::surfaces::*;
use super::{Game, plaza::Site};
use bevy::prelude::*;
#[derive(Component)]
pub(super) struct Lot;
pub(super) fn sun(
    game: Res<Game>,
    mut sun: Single<&mut DirectionalLight>,
    mut ambient: ResMut<AmbientLight>,
    mut sky: Single<&mut bevy::light::EnvironmentMapLight>,
    mut grade: Single<&mut bevy::render::view::ColorGrading>,
) {
    let night = (((game.view.minute as f32 - 720.).abs() - 360.) / 75.).clamp(0., 1.);
    sun.illuminance = 18300. - night * 16500.;
    sun.color = Color::srgb(1. - 0.57 * night, 0.73 - 0.18 * night, 0.47 + 0.53 * night);
    ambient.color = color(0xc1d8ff);
    ambient.brightness = 240. - night * 100.;
    sky.intensity = 2350. - night * 1550.;
    grade.global.exposure = night * 0.52;
}

pub(super) fn populate(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    site: Res<Site>,
    server: Res<AssetServer>,
    old: Query<Entity, With<Lot>>,
) {
    if !site.is_changed() {
        return;
    }
    for id in &old {
        commands.entity(id).despawn();
    }
    let cube = meshes.add(Cuboid::default());
    let cyl = meshes.add(Cylinder::new(0.5, 1.).mesh().resolution(36));
    let dome = meshes.add(Sphere::new(0.5).mesh().uv(20, 12));
    let asphalt = mats.add(wet_asphalt(&server));
    let pad = meshes.add(
        Plane3d::default()
            .mesh()
            .size(22., 22.)
            .build()
            .with_generated_tangents()
            .expect("asphalt UVs"),
    );
    let pavement = mats.add(StandardMaterial {
        uv_transform: bevy::math::Affine2::from_scale(Vec2::splat(7.)),
        ..wet_asphalt(&server)
    });
    let paint = mats.add(finish(0xcec8bb, 0.39, 0.));
    let amber = mats.add(finish(0xffb91c, 0.27, 0.14));
    let black = mats.add(finish(0x24262b, 0.58, 0.22));
    let silver = mats.add(finish(0xe0dcd7, 0.25, 0.79));
    let red = mats.add(finish(0xc91414, 0.25, 0.20));
    let glass = mats.add(finish(0x1a2644, 0.205, 0.27));
    let lit = mats.add(StandardMaterial {
        emissive: LinearRgba::rgb(5.5, 3.2, 1.5),
        ..finish(0xfff0d6, 0.38, 0.)
    });
    let lamp = mats.add(StandardMaterial {
        emissive: LinearRgba::rgb(45., 24., 9.),
        ..finish(0xfff5d1, 0.21, 0.03)
    });
    let sign = mats.add(StandardMaterial {
        base_color_texture: Some(server.load("v2/art/sign.png")),
        alpha_mode: AlphaMode::Mask(0.5),
        emissive: LinearRgba::rgb(4., 2.8, 1.6),
        ..default()
    });
    commands
        .spawn((Lot, Transform::default(), Visibility::default()))
        .with_children(|root| {
            let mut add = |mesh: &Handle<Mesh>,
                           mat: &Handle<StandardMaterial>,
                           x: f32,
                           y: f32,
                           z: f32,
                           a: f32,
                           b: f32,
                           c: f32| {
                root.spawn((
                    Mesh3d(mesh.clone()),
                    MeshMaterial3d(mat.clone()),
                    Transform::from_xyz(x, y, z).with_scale(vec3(a, b, c)),
                ));
            };
            add(&pad, &pavement, 0., -0.068, 0., 7., 1., 7.);
            add(&pad, &asphalt, 0., 0., 0., 1., 1., 1.);
            for side in [-1., 1.] {
                for i in -2..=2 {
                    add(
                        &cube,
                        &paint,
                        i as f32 * site.spacing,
                        0.005,
                        side * 6.35,
                        0.084,
                        0.01,
                        6.,
                    );
                }
                add(
                    &cube,
                    &paint,
                    0.,
                    0.005,
                    side * 9.35,
                    site.spacing * 4.,
                    0.01,
                    0.08,
                );
            }
            for id in 1..=8 {
                let c = site.charger(id);
                let x = site.car(id).x;
                let z = site.car(id).z.signum() * 8.76;
                add(&cube, &black, x, 0.084, z, 1.7, 0.16, 0.19);
                for d in [-0.57, 0., 0.57] {
                    add(&cube, &amber, x + d, 0.091, z, 0.25, 0.16, 0.2);
                }
                for sign in [-1., 1.] {
                    let z = c.z + sign * 0.82;
                    add(&cyl, &black, c.x, 0.04, z, 0.22, 0.08, 0.22);
                    add(&cyl, &amber, c.x, 0.47, z, 0.124, 0.89, 0.124);
                    add(&cyl, &paint, c.x, 0.79, z, 0.127, 0.047, 0.127);
                    add(&cyl, &silver, c.x, 0.89, z, 0.126, 0.011, 0.126);
                    add(&dome, &amber, c.x, 0.914, z, 0.124, 0.095, 0.124);
                    add(&cyl, &amber, c.x, 0.071, z, 0.24, 0.045, 0.24);
                    for (dx, dz) in [(0.086, 0.), (-0.086, 0.), (0., 0.086), (0., -0.086)] {
                        add(&cyl, &silver, c.x + dx, 0.098, z + dz, 0.021, 0.016, 0.021);
                    }
                }
            }
            let lane_paint = mats.add(finish(0xdbceac, 0.82, 0.));
            for x in [-8.5, 0., 8.5] {
                add(&cube, &lane_paint, x - 0.27, 0.005, 0., 1.88, 0.009, 0.17);
            }
            let z = site.canopy_center;
            let hw = site.spacing * 2. + 0.65;
            for x in [
                -hw + 0.31,
                hw - 0.31,
                -site.spacing * 0.5,
                site.spacing * 0.5,
            ] {
                add(&cyl, &silver, x, 2.2, z - 1.44, 0.25, 4.4, 0.25);
                add(&cyl, &black, x, 0.32, z - 1.44, 0.34, 0.64, 0.34);
            }
            // Curved automotive enamel and stainless reveals. The interior
            // sheets close the roof and soffit without coplanar seams.
            let body = meshes.add(fascia(
                hw,
                &[
                    (3.94, 0.38, -1.),
                    (3.95, 0.45, -0.71),
                    (3.99, 0.50, -0.37),
                    (4.06, 0.52, 0.),
                    (4.67, 0.52, 0.),
                    (4.75, 0.50, 0.38),
                    (4.80, 0.455, 0.75),
                    (4.82, 0.38, 1.),
                ],
                0.,
            ));
            add(&body, &red, 0., 0., z, 1., 1., 1.);
            for (height, thick, radius, gap, mat) in [
                (4.04, 0.028, 0.526, 0., &silver),
                (4.29, 0.056, 0.526, 3.28, &lit),
                (4.437, 0.052, 0.526, 3.28, &lit),
                (4.688, 0.026, 0.524, 0., &silver),
            ] {
                let strip = meshes.add(fascia(
                    hw,
                    &[(height, radius, 0.), (height + thick, radius, 0.)],
                    gap,
                ));
                add(&strip, mat, 0., 0., z, 1., 1., 1.);
            }
            for (y, mat) in [(3.96, &paint), (4.80, &red)] {
                add(&cube, mat, 0., y, z, 2. * hw, 0.04, 4.12);
                add(&cube, mat, 0., y + 0.002, z, 2. * hw + 0.76, 0.04, 3.36);
                for x in [-hw, hw] {
                    for dz in [-1.68, 1.68] {
                        add(&cyl, mat, x, y + 0.004, z + dz, 0.76, 0.04, 0.76);
                    }
                }
            }
            add(&cube, &black, 0., 4.85, z, 16.87, 0.068, 3.49);
            add(&cube, &silver, 0., 4.89, z, 16.86, 0.042, 3.46);
            for i in -8..=8 {
                let x = i as f32 * 0.983;
                for d in [-0.84, 0.84] {
                    add(&cube, &glass, x, 4.93, z + d, 0.958, 0.065, 1.64);
                    add(&cube, &silver, x, 4.968, z + d, 0.009, 0.012, 1.64);
                    for j in -2..=2 {
                        add(
                            &cube,
                            &silver,
                            x,
                            4.968,
                            z + d + j as f32 * 0.28,
                            0.95,
                            0.012,
                            0.007,
                        );
                    }
                }
            }
            for x in [5, 6, 7, 8].map(|id| site.car(id).x) {
                for dx in [-0.92, 0.92] {
                    add(&cube, &black, x + dx, 3.921, z + 1.83, 0.66, 0.055, 0.25);
                    add(&cube, &lamp, x + dx, 3.885, z + 1.83, 0.52, 0.036, 0.166);
                }
            }
            for x in [-8.5, 0., 8.5] {
                for side in [-1., 1.] {
                    root.spawn((
                        Mesh3d(cube.clone()),
                        MeshMaterial3d(lane_paint.clone()),
                        Transform::from_xyz(x + 0.37, 0.006, side * 0.275)
                            .with_scale(vec3(0.893, 0.01, 0.177))
                            .with_rotation(Quat::from_rotation_y(side * 0.72)),
                    ));
                }
            }
            let number = meshes.add(Plane3d::default().mesh().size(0.72, 0.56));
            for id in 1..=8 {
                let car = site.car(id);
                let sticker = mats.add(StandardMaterial {
                    base_color_texture: Some(server.load(format!("v2/art/bay{id}.png"))),
                    alpha_mode: AlphaMode::Blend,
                    ..finish(0xd8d4c9, 0.9, 0.)
                });
                root.spawn((
                    Mesh3d(number.clone()),
                    MeshMaterial3d(sticker),
                    bevy::light::NotShadowCaster,
                    Transform::from_xyz(car.x, 0.014, car.z.signum() * 3.27),
                ));
            }
            root.spawn((
                Mesh3d(meshes.add(Rectangle::new(5.85, 0.51))),
                MeshMaterial3d(sign),
                Transform::from_xyz(0., 4.38, z + 2.208),
            ));
            for x in [5, 6, 7, 8].map(|id| site.car(id).x) {
                root.spawn((
                    PointLight {
                        intensity: 400000.,
                        range: 7.,
                        radius: 0.33,
                        color: color(0xffb975),
                        ..default()
                    },
                    Transform::from_xyz(x, 3.69, z + 1.68),
                ));
                root.spawn((
                    PointLight {
                        intensity: 165000.,
                        range: 6.,
                        radius: 0.45,
                        color: color(0xffd5ac),
                        ..default()
                    },
                    Transform::from_xyz(x, 4., 8.5),
                ));
            }
        });
}
