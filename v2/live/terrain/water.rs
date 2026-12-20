//! The river and harbour share the scene's sun, fog, bridge shadows,
//! street lights and reflections. Only the harbour needs a displaced grid.
use super::super::lighting;
use super::*;
use bevy::{
    asset::RenderAssetUsages,
    light::NotShadowCaster,
    mesh::{Indices, PrimitiveTopology},
    pbr::{ExtendedMaterial, MaterialExtension},
    render::render_resource::AsBindGroup,
    shader::ShaderRef,
};
use kilowatt_tycoon::resources::{EnvironmentState, GameClock, WeatherType};

pub(super) const WIDTH: f32 = 30.;
pub(super) const LEVEL: f32 = -1.15;
pub(super) const LIMIT: f32 = 190.;

use kilowatt_tycoon::resources::marina::{DATUM, HEIGHT, KX, KZ, RATE};

#[derive(Component)]
struct Lake;

#[derive(Asset, AsBindGroup, Reflect, Clone, Debug)]
pub(in super::super) struct Current {
    /// Channel centre Z, half-width, distance to each bridge axis, flow.
    #[uniform(100)]
    reach: Vec4,
    /// Pause-aware time, previous time, cloud, rain.
    #[uniform(100)]
    air: Vec4,
    #[uniform(100)]
    sun: Vec4,
    #[uniform(100)]
    kx: Vec4,
    #[uniform(100)]
    kz: Vec4,
    #[uniform(100)]
    rate: Vec4,
    #[uniform(100)]
    height: Vec4,
}

impl Current {
    fn new(reach: Vec4) -> Self {
        Self {
            reach,
            air: Vec4::ZERO,
            sun: Vec4::Y,
            kx: KX,
            kz: KZ,
            rate: RATE,
            height: HEIGHT,
        }
    }
}

impl MaterialExtension for Current {
    fn vertex_shader() -> ShaderRef {
        "kw://v2/art/neighborhood/river.wesl".into()
    }

    fn prepass_vertex_shader() -> ShaderRef {
        Self::vertex_shader()
    }

    fn deferred_vertex_shader() -> ShaderRef {
        Self::vertex_shader()
    }

    fn deferred_fragment_shader() -> ShaderRef {
        Self::vertex_shader()
    }

    fn fragment_shader() -> ShaderRef {
        Self::vertex_shader()
    }
}

pub(super) type Surface = ExtendedMaterial<StandardMaterial, Current>;

pub(in super::super) fn install(app: &mut App) {
    app.add_plugins(MaterialPlugin::<Surface>::default())
        .add_systems(
            PostUpdate,
            conditions
                .after(lighting::update)
                .before(TransformSystems::Propagate),
        );
}

fn conditions(
    lakes: Query<&MeshMaterial3d<Surface>, With<Lake>>,
    clock: Res<GameClock>,
    environment: Res<EnvironmentState>,
    light: Single<&Transform, (With<DirectionalLight>, Without<lighting::WorkLight>)>,
    mut surfaces: ResMut<Assets<Surface>>,
) {
    let Ok(lake) = lakes.single() else { return };
    let Some(surface) = surfaces.get(&lake.0) else {
        return;
    };
    let prev = &surface.extension;
    let cloud = 1.
        - environment
            .weather
            .current_weather
            .solar_multiplier()
            .min(1.);
    let rain = if environment.weather.current_weather == WeatherType::Rainy {
        1.
    } else {
        0.
    };
    let time = clock.lake.now.seconds;
    let height = HEIGHT * clock.lake.now.strength;
    let air = vec4(time, prev.air.x, cloud, rain);
    let noon = (clock.game_time / 3600. - 12.5).abs();
    let u = ((7. - noon) * 0.5).clamp(0., 1.);
    let sun = light.back().as_vec3().extend(u * u * (3. - 2. * u));
    if prev.sun != sun || prev.air != air || prev.height != height {
        let live = &mut surfaces.get_mut(&lake.0).unwrap().extension;
        live.air = air;
        live.height = height;
        live.sun = sun;
    }
}

pub(super) fn spawn(
    parent: &mut ChildSpawnerCommands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<Surface>,
    w: f32,
    d: f32,
    canal: bool,
) {
    let z = -d - 8. - WIDTH * 0.5;
    let material = Surface {
        base: StandardMaterial {
            base_color: lot::color(if canal { 0x086385 } else { 0x244e55 }),
            perceptual_roughness: 0.134,
            reflectance: if canal { 0.19 } else { 0.45 },
            ..default()
        },
        extension: Current::new(vec4(z, WIDTH * 0.5, w + 8.35, 0.42)),
    };
    parent.spawn((
        Name::new(if canal { "Canal" } else { "Mill River" }),
        Mesh3d(meshes.add(Plane3d::default().mesh().size(LIMIT * 2., WIDTH + 0.12))),
        MeshMaterial3d(materials.add(material)),
        Transform::from_xyz(0., LEVEL, z),
        NotShadowCaster,
        Pickable::IGNORE,
    ));
}

// A single continuous grid. Resolve the short waves inside the breakwater,
// then grow cell spacing smoothly out past the islands. No patch seams,
// LOD transitions or per-frame mesh uploads, even at a low photo angle.
fn spacing(i: usize, near: usize, far: usize, dense: f32, end: f32) -> f32 {
    let step = dense / near as f32;
    let u = i.saturating_sub(near) as f32 / (far - near) as f32;
    i as f32 * step + (end - far as f32 * step) * u * u * u
}

fn basin() -> Mesh {
    const SIDE: usize = 210;
    const COLS: usize = SIDE * 2 + 1;
    const ROWS: usize = 197;
    let mut points = Vec::with_capacity(COLS * ROWS);
    let mut triangles = Vec::with_capacity((COLS - 1) * (ROWS - 1) * 6);
    for row in 0..ROWS {
        let z = -8. - spacing(row, 138, ROWS - 1, 44., 330.);
        for col in 0..COLS {
            let u = spacing(col.abs_diff(SIDE), 162, SIDE, 54., 272.);
            points.push([if col < SIDE { -u } else { u }, 0., z]);
            if row + 1 < ROWS && col + 1 < COLS {
                let a = (row * COLS + col) as u32;
                let b = a + COLS as u32;
                triangles.extend([a, a + 1, b, a + 1, b + 1, b]);
            }
        }
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0., 1., 0.]; points.len()])
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, points)
    .with_inserted_indices(Indices::U32(triangles))
}

pub(super) fn lake(
    parent: &mut ChildSpawnerCommands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<Surface>,
) {
    let material = Surface {
        base: StandardMaterial {
            base_color: lot::color(0x103946),
            perceptual_roughness: 0.13,
            reflectance: 0.39,
            ..default()
        },
        extension: Current::new(Vec4::ZERO),
    };
    parent.spawn((
        Lake,
        Name::new("Lake Ontario"),
        Mesh3d(meshes.add(basin())),
        MeshMaterial3d(materials.add(material)),
        Transform::from_xyz(0., DATUM, 0.),
        NotShadowCaster,
        Pickable::IGNORE,
    ));
}

#[cfg(test)]
#[test]
fn basin_grid_tracks_wake_contacts_and_shelters_boats_at_the_quay() {
    let lake = basin();
    assert!(lake.count_vertices() < 90_000);
    let mut swell = 0_f32;
    let mut sheltered = 0_f32;
    for face in lake.triangles().unwrap() {
        let [a, b, c] = face.vertices;
        assert!((b - a).cross(c - a).y > 0.);
        let center = (a + b + c) / 3.;
        if center.x.abs() > 52. || center.z < -50. {
            continue;
        }
        // The spray is positioned from the continuous wave, but the
        // rendered surface is linear across each triangle. Keep that
        // difference below the foam's offset, even away from mesh points.
        for t in [0., 7.11, 3584.13] {
            let waves = kilowatt_tycoon::resources::marina::Waves {
                seconds: t,
                ..default()
            };
            let at = |p| waves.level(p);
            let y = at(center);
            let discrepancy = ((at(a) + at(b) + at(c)) / 3. - y).abs();
            assert!(discrepancy < 0.006, "wake clearance at {center:?}");
            swell = swell.max((y - DATUM).abs());
            if center.z >= -20. {
                sheltered = sheltered.max((y - DATUM).abs());
                assert!(discrepancy < 0.003, "berth clearance at {center:?}");
            }
        }
    }
    assert!((0.110..=0.1521).contains(&swell));
    assert!((0.074..0.092).contains(&sheltered));
}
