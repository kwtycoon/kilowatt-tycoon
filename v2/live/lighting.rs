//! The solar rig uses the game's clock and weather. There is no simulated
//! production here. All light levels are purely for rendering.
use super::{Orbit, Scene, lot};
use bevy::{
    core_pipeline::tonemapping::Tonemapping,
    light::{CascadeShadowConfig, EnvironmentMapLight},
    pbr::{DistanceFog, FogFalloff},
    post_process::dof::DepthOfField,
    prelude::*,
    render::view::{ColorGrading, ColorGradingGlobal, ColorGradingSection},
};
use kilowatt_tycoon::{
    components::{BelongsToSite, Charger},
    resources::{EnvironmentState, GameClock, MultiSiteManager, SiteGrid, WeatherType},
};

mod sky;
mod supply;
#[cfg(not(target_arch = "wasm32"))]
pub(super) use supply::DarkFixture;
pub(super) use supply::SiteLighting;

// A stable WESL package path lets both embedded and kw:// shaders import
// this module independently of the live view's Rust source directory.
#[derive(Resource)]
struct ForwardLighting {
    _module: Handle<Shader>,
}

pub(super) fn install(app: &mut App) {
    sky::install(app);
    app.add_systems(
        PostUpdate,
        supply::switch
            .after(super::terrain::draw)
            .before(TransformSystems::Propagate),
    );
    let module = app
        .world_mut()
        .resource_mut::<Assets<Shader>>()
        .add(Shader::from_wesl(
            include_str!("lighting/forward.wesl"),
            "embedded://kilowatt_tycoon/forward.wesl",
        ));
    app.insert_resource(ForwardLighting { _module: module });
    #[cfg(target_arch = "wasm32")]
    {
        use bevy::render::{RenderApp, mesh::allocator::MeshAllocatorSettings};
        if super::web_assets::full_quality() {
            // Keep the standard forward shader, tangents and material maps.
            app.add_systems(PostStartup, full_web_lighting);
            return;
        }
        app.add_systems(Startup, warm_station)
            .add_systems(Last, (web_standard_shader, web_mesh_layout));
        // Bound shared WebGL index buffers so a small changing mesh cannot
        // invalidate the entire neighborhood's indices. Keep the allocator's
        // padding for small, odd-length u16 index lists from glTF.
        let mut allocator = MeshAllocatorSettings::default();
        allocator.min_slab_size = 512 * 1024;
        allocator.max_slab_size = 512 * 1024;
        app.sub_app_mut(RenderApp).insert_resource(allocator);
    }
}

// WebGL has one sun cascade. The regular camera bounds below still apply.
#[cfg(target_arch = "wasm32")]
fn full_web_lighting(
    mut commands: Commands,
    camera: Single<Entity, With<Orbit>>,
    mut sun: Single<&mut DirectionalLight, Without<WorkLight>>,
    server: Res<AssetServer>,
) {
    sun.shadow_maps_enabled = true;
    commands.entity(*camera).insert(EnvironmentMapLight {
        diffuse_map: server.load("kw://v2/art/lighting/street-diffuse.ktx2"),
        specular_map: server.load("kw://v2/art/lighting/street-specular.ktx2"),
        intensity: 2600.,
        ..default()
    });
}

// Link the common station programs with the other required shaders while
// loading. These samples never enter the picker or the gameplay world.
#[cfg(target_arch = "wasm32")]
fn warm_station(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut binds: ResMut<Assets<bevy::mesh::skinning::SkinnedMeshInverseBindposes>>,
) {
    use bevy::mesh::morph::{MeshMorphWeights, MorphAttributes};
    use bevy::mesh::{VertexAttributeValues, skinning::SkinnedMesh};
    use kilowatt_tycoon::states::AppState;
    // Ant and Mallard have morphing eyelids. Linking that vertex program
    // when a delayed portrait arrives can stall an already playable lot.
    let mut lids = Mesh::from(Cuboid::default());
    let count = lids.count_vertices();
    let poses = (0..2)
        .map(|_| (0..count).map(|_| MorphAttributes::new(Vec3::ZERO, Vec3::ZERO, Vec3::ZERO)));
    lids.set_morph_targets(poses.flatten().collect());
    commands.spawn((
        DespawnOnExit(AppState::Loading),
        Mesh3d(meshes.add(lids)),
        MeshMaterial3d(materials.add(StandardMaterial {
            cull_mode: None,
            double_sided: true,
            ..default()
        })),
        MeshMorphWeights::Value {
            weights: vec![0.; 2],
        },
    ));
    // People use a different vertex program for the moving limbs.
    let joint = commands
        .spawn((Transform::IDENTITY, DespawnOnExit(AppState::Loading)))
        .id();
    let mut arm = Mesh::from(Cuboid::default());
    let n = arm.count_vertices();
    arm.insert_attribute(
        Mesh::ATTRIBUTE_JOINT_INDEX,
        VertexAttributeValues::Uint16x4(vec![[0; 4]; n]),
    );
    arm.insert_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT, vec![[1., 0., 0., 0.]; n]);
    commands.spawn((
        DespawnOnExit(AppState::Loading),
        Mesh3d(meshes.add(arm)),
        MeshMaterial3d(materials.add(StandardMaterial::default())),
        SkinnedMesh {
            inverse_bindposes: binds.add(vec![Mat4::IDENTITY]),
            joints: vec![joint],
        },
    ));
    for (alpha_mode, stall) in [
        (AlphaMode::Opaque, false),
        (AlphaMode::Opaque, true),
        (AlphaMode::Blend, false),
        (AlphaMode::Mask(0.42), false),
    ] {
        let mut mesh = Mesh::from(Cuboid::default());
        if stall {
            mesh.insert_attribute(Mesh::ATTRIBUTE_UV_1, vec![[0.; 2]; mesh.count_vertices()]);
        }
        commands.spawn((
            DespawnOnExit(AppState::Loading),
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(materials.add(StandardMaterial {
                alpha_mode,
                cull_mode: if matches!(alpha_mode, AlphaMode::Mask(_)) {
                    None
                } else {
                    default::<StandardMaterial>().cull_mode
                },
                ..default()
            })),
        ));
    }
}

// Each combination of vertex inputs otherwise forces a separate WebGL
// program. Supply neutral values for missing pigment and texture coordinates
// before the first render extraction, without touching the mesh indices.
#[cfg(target_arch = "wasm32")]
fn web_mesh_layout(mut events: MessageReader<AssetEvent<Mesh>>, mut meshes: ResMut<Assets<Mesh>>) {
    for event in events.read() {
        let AssetEvent::Added { id } = *event else {
            continue;
        };
        let Some(mesh) = meshes.get_mut_untracked(id) else {
            continue;
        };
        if !mesh.contains_attribute(Mesh::ATTRIBUTE_NORMAL) {
            continue;
        }
        // Generated foliage and inspection panels also carry the tangent
        // frame used by the native renderer's normal maps.
        mesh.remove_attribute(Mesh::ATTRIBUTE_TANGENT);
        let n = mesh.count_vertices();
        if !mesh.contains_attribute(Mesh::ATTRIBUTE_COLOR) {
            mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, vec![[1.; 4]; n]);
        }
        if !mesh.contains_attribute(Mesh::ATTRIBUTE_UV_0) {
            mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.; 2]; n]);
        }
    }
}

// Keep the StandardMaterial handles used by glTF, equipment and the garage.
// Replace only the forward fragment entry point before its Added event is
// extracted. Using the material's own path avoids hardcoding a Bevy asset id.
#[cfg(target_arch = "wasm32")]
fn web_standard_shader(
    mut added: MessageReader<AssetEvent<Shader>>,
    assets: Res<AssetServer>,
    mut shaders: ResMut<Assets<Shader>>,
) {
    if added.is_empty() {
        return;
    }
    let bevy::shader::ShaderRef::Path(path) = StandardMaterial::fragment_shader() else {
        return;
    };
    for event in added.read() {
        if let AssetEvent::Added { id } = *event
            && assets.get_path(id).as_ref() == Some(&path)
            && let Some(shader) = shaders.get_mut_untracked(id)
        {
            *shader = Shader::from_wesl(
                include_str!("lighting/web_standard.wesl"),
                shader.path.clone(),
            );
        }
    }
}

// The world, overhead view and non-clearing UI must agree on the format.
// A regular color target also works without WebGL float color attachments.
pub(super) fn target() -> impl Bundle {
    (
        Msaa::Off,
        #[cfg(not(target_arch = "wasm32"))]
        bevy::camera::Hdr,
    )
}

pub(super) fn studio(_thickness: f32) -> impl Bundle {
    (
        target(),
        #[cfg(target_arch = "wasm32")]
        web_light_clusters(),
        Tonemapping::TonyMcMapface,
        #[cfg(not(target_arch = "wasm32"))]
        (
            bevy::core_pipeline::prepass::DeferredPrepass,
            // An operator preview can disappear again in the same frame.
            // Give the camera its lighting pass on spawn so Bevy never
            // queues a later insert for a discarded preview.
            bevy::pbr::deferred::PbrDeferredLightingDepthId::default(),
            bevy::pbr::ScreenSpaceAmbientOcclusion {
                constant_object_thickness: _thickness,
                ..default()
            },
        ),
    )
}

// WebGL2 has no compute passes or motion-vector prepass. FXAA works on
// the resolved image without either of those inputs.
#[cfg(target_arch = "wasm32")]
pub(super) fn antialiasing() -> impl Bundle {
    bevy::anti_alias::fxaa::Fxaa {
        enabled: !crate::low_quality(),
        ..default()
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn antialiasing() -> impl Bundle {
    bevy::anti_alias::taa::TemporalAntiAliasing::default()
}

// On some mobile WebGL drivers the lamp contribution flashes in rectangles
// matching the camera's light grid. Share one list across the view, including
// studio cameras. Keep resolution, FXAA and asset quality independent of this.
#[cfg(target_arch = "wasm32")]
fn web_light_clusters() -> bevy::light::cluster::ClusterConfig {
    use bevy::light::cluster::ClusterConfig;

    if crate::low_quality()
        || web_sys::window().is_some_and(|window| {
            // WebKit and Firefox can report zero touch points even when
            // the device exposes a coarse pointer and accepts real taps.
            window.navigator().max_touch_points() > 0
                || window
                    .match_media("(any-pointer: coarse)")
                    .ok()
                    .flatten()
                    .is_some_and(|query| query.matches())
        })
    {
        ClusterConfig::Single
    } else {
        ClusterConfig::default()
    }
}

pub(super) fn lens() -> impl Bundle {
    (
        antialiasing(),
        #[cfg(target_arch = "wasm32")]
        web_light_clusters(),
        if cfg!(target_arch = "wasm32") {
            Tonemapping::Linear
        } else {
            Tonemapping::TonyMcMapface
        },
        ColorGrading {
            global: ColorGradingGlobal {
                post_saturation: 1.11,
                exposure: -0.08,
                ..default()
            },
            shadows: ColorGradingSection {
                saturation: 0.88,
                gamma: 0.89,
                ..default()
            },
            midtones: ColorGradingSection {
                contrast: 1.036,
                ..default()
            },
            highlights: ColorGradingSection {
                saturation: 0.95,
                ..default()
            },
        },
        DistanceFog::default(),
        #[cfg(not(target_arch = "wasm32"))]
        native_lens(),
    )
}

#[cfg(not(target_arch = "wasm32"))]
fn native_lens() -> impl Bundle {
    (
        bevy::light::ShadowFilteringMethod::Temporal,
        // Recover fine type, rubber edges and fabric after the temporal
        // resolve. Keep enough headroom for the bright metal highlights.
        bevy::anti_alias::contrast_adaptive_sharpening::ContrastAdaptiveSharpening {
            sharpening_strength: 0.43,
            ..default()
        },
        bevy::pbr::ScreenSpaceAmbientOcclusion {
            constant_object_thickness: 0.6,
            ..default()
        },
        bevy::pbr::ScreenSpaceReflections {
            max_perceptual_roughness: 0.15..0.17,
            linear_steps: 28,
            thickness: 0.36,
            ..default()
        },
        bevy::post_process::bloom::Bloom {
            intensity: 0.058,
            ..bevy::post_process::bloom::Bloom::OLD_SCHOOL
        },
        DepthOfField {
            sensor_height: 0.036,
            aperture_f_stops: 1.8,
            max_circle_of_confusion_diameter: 9.,
            ..default()
        },
    )
}

fn ramp(x: f32, start: f32, end: f32) -> f32 {
    let t = ((x - start) / (end - start)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

#[derive(Component)]
pub(super) struct WorkLight;

#[derive(Component)]
pub(super) struct AreaLight(pub f32);

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn update(
    scene: Res<Scene>,
    sites: Res<MultiSiteManager>,
    mut camera: Single<
        (
            &Orbit,
            Option<&mut EnvironmentMapLight>,
            Option<&mut DepthOfField>,
            &mut DistanceFog,
            &mut Camera,
        ),
        With<Camera3d>,
    >,
    mut sun: Single<
        (
            &mut DirectionalLight,
            &mut Transform,
            &mut CascadeShadowConfig,
        ),
        Without<WorkLight>,
    >,
    mut ambient: ResMut<GlobalAmbientLight>,
    sky: Single<&MeshMaterial3d<sky::Sky>>,
    mut skies: ResMut<Assets<sky::Sky>>,
    clock: Res<GameClock>,
    environment: Res<EnvironmentState>,
    chargers: Query<(&Charger, &BelongsToSite)>,
    mut lights: Query<(&mut Transform, &mut SpotLight), With<WorkLight>>,
    mut masts: Query<(&AreaLight, &mut SpotLight), Without<WorkLight>>,
    mut pool: Local<Vec<Entity>>,
    mut commands: Commands,
) {
    let mut used = 0;
    if scene.active
        && let Some(site) = sites.active_site()
    {
        let hour = clock.game_time / 3600.;
        let noon = (hour - 12.5).abs();
        let daylight = 1. - ramp(noon, 5., 7.);
        let sun_factor = environment
            .weather
            .current_weather
            .solar_multiplier()
            .min(1.);
        let cloud = 1. - sun_factor;
        let freezing = 1. - ramp(environment.temperature_for_site(site.archetype), 20., 37.);
        let golden = ramp(noon, 1., 5.8) * sun_factor * (1. - 0.4 * freezing);
        let (orbit, env, lens, fog, camera) = &mut *camera;
        // Keep the subject sharp during focus moves. At station scale the
        // lens stops down so the buildable area stays completely legible.
        if let Some(lens) = lens {
            lens.focal_distance = orbit.distance;
            // At arm's length the inlet, wrist and mating face sit on three
            // different focal planes. Stop down as we come in close.
            lens.aperture_f_stops = 2.35
                + 2.25 * (1. - ramp(orbit.distance, 1.8, 6.))
                + 4. * ramp(orbit.distance, 16., 54.);
        }
        let storm = if environment.weather.current_weather == WeatherType::Rainy {
            1.
        } else {
            0.
        };
        let alpine = site.archetype == kilowatt_tycoon::resources::SiteArchetype::Frostpeak;
        let mist = 0.43 + storm * 0.28 + 0.12 * freezing;
        fog.color = Color::srgba(
            0.21 + daylight * (0.50 - cloud * 0.24),
            0.29 + daylight * (0.38 - cloud * 0.11),
            0.47 + daylight * (0.17 + 0.07 * freezing),
            mist,
        );
        let sky_tint = lot::color(0xaac9e9)
            .mix(&lot::color(0xffb479), golden)
            .mix(&lot::color(0x8397ad), cloud)
            .mix(&lot::color(0xc8d7e8), freezing * 0.64);
        let horizon = lot::color(0x17243e).mix(&sky_tint, daylight);
        camera.clear_color = ClearColorConfig::Custom(horizon);
        if alpine {
            fog.color = Color::srgba(
                0.17 + daylight * 0.49,
                0.27 + daylight * 0.54,
                0.42 + daylight * 0.53,
                0.74 + 0.16 * storm,
            );
        }
        fog.directional_light_color = Color::NONE;
        fog.falloff = FogFalloff::Linear {
            start: orbit.distance + 14. - storm * 10.,
            end: orbit.distance
                + if alpine {
                    394. - storm * 201.
                } else {
                    112. - storm * 49. - freezing * 16.
                },
        };
        let (key, direction, shadows) = &mut *sun;
        // Budget the nearest shadow map for skin, mirrors and panel trim
        // at inspection range. The overview also needs a far cascade
        // beyond the opposite corner of the 120 m commercial forecourts.
        #[cfg(not(target_arch = "wasm32"))]
        let bounds = if orbit.distance < 18. {
            [8.25, 19., 46., 135.]
        } else if orbit.distance < 60. {
            [15., 34., 76., 170.]
        } else {
            [49., 106., 178., 312.]
        };
        // Bevy's WebGL light uniform has room for one cascade.
        #[cfg(target_arch = "wasm32")]
        let bounds = [if orbit.distance < 18. {
            32.
        } else if orbit.distance < 60. {
            106.
        } else {
            312.
        }];
        if shadows.bounds != bounds {
            shadows.bounds = bounds.to_vec();
            shadows.overlap_proportion = 0.18;
        }
        let angle = (hour - 12.5).clamp(-6., 6.) * 0.28;
        let azimuth = vec3(-angle.sin(), 0.78 - golden * 0.39, -angle.cos());
        let atmosphere = sky::Sky::new(azimuth, daylight, golden, cloud, site.archetype);
        if skies.get(&sky.0) != Some(&atmosphere) {
            *skies.get_mut(&sky.0).expect("sky material") = atmosphere;
        }
        **direction = Transform::from_translation(azimuth * 30.).looking_at(Vec3::ZERO, Vec3::Y);
        let warm = Color::srgb(1., 0.855 - 0.19 * golden, 0.705 - 0.32 * golden);
        let sky_light = warm.mix(
            &lot::color(0xdceaff),
            (cloud * 0.78 + freezing * 0.53).min(1.),
        );
        key.color = lot::color(0x8eabff).mix(&sky_light, daylight);
        key.illuminance = 2200. + daylight * (23500. - golden * 7000.) * sun_factor;
        if cfg!(target_arch = "wasm32") && alpine {
            key.illuminance *= 1. - 0.39 * daylight;
        }
        key.shadow_normal_bias = 1.42;
        key.shadow_depth_bias = 0.018;
        if let Some(env) = env {
            env.intensity = 920. + daylight * (1590. + cloud * 690.);
        }
        ambient.color = lot::color(0xabcfff);
        ambient.brightness = 152. + daylight * 128.;
        // Pooled lights point down through the service face. Only enable
        // them at twilight and in bad weather. Daytime LEDs are emissive.
        let strength = (1. - daylight).max(cloud * 0.52).max(golden * 0.38);
        for (rated, mut lamp) in &mut masts {
            let intensity = if site.supply.energized() {
                rated.0 * (1. - daylight).max(0.16 * cloud)
            } else {
                0.
            };
            if lamp.intensity != intensity {
                lamp.intensity = intensity;
            }
        }
        if strength > 0.005 {
            for (charger, owner) in &chargers {
                if owner.site_id != site.id || charger.is_disabled || !site.supply.feeds(charger) {
                    continue;
                }
                let Some((x, y)) = charger.grid_position else {
                    continue;
                };
                let sign = site
                    .grid
                    .get_tile(x, y)
                    .and_then(|t| t.linked_parking_bay)
                    .map_or(1., |(_, by)| if by > y { -1. } else { 1. });
                let base = scene.map(site.world_offset() + SiteGrid::grid_to_world(x, y));
                let pos = base
                    + vec3(
                        0.,
                        if charger.rated_power_kw < 25. {
                            1.22
                        } else {
                            1.89
                        },
                        0.46 * sign,
                    );
                let transform = Transform::from_translation(pos)
                    .looking_at(base + Vec3::Z * sign * 1.45, Vec3::Y);
                let intensity = 290000. * strength;
                if let Some(&id) = pool.get(used) {
                    if let Ok((mut t, mut lamp)) = lights.get_mut(id) {
                        t.set_if_neq(transform);
                        lamp.intensity = intensity;
                    }
                } else {
                    pool.push(
                        commands
                            .spawn((
                                WorkLight,
                                transform,
                                SpotLight {
                                    color: lot::color(0xffdda6),
                                    intensity,
                                    range: 5.6,
                                    radius: 0.17,
                                    inner_angle: 0.38,
                                    outer_angle: 0.98,
                                    ..default()
                                },
                            ))
                            .id(),
                    );
                }
                used += 1;
            }
        }
    }
    for id in pool.drain(used..) {
        commands.entity(id).try_despawn();
    }
}
