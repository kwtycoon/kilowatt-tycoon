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

pub(super) fn install(app: &mut App) {
    sky::install(app);
    #[cfg(target_arch = "wasm32")]
    {
        use bevy::render::{RenderApp, mesh::allocator::MeshAllocatorSettings};
        // Bound shared WebGL index buffers so a small changing mesh cannot
        // invalidate the entire neighborhood's indices. Keep the allocator's
        // padding for small, odd-length u16 index lists from glTF.
        app.sub_app_mut(RenderApp)
            .insert_resource(MeshAllocatorSettings {
                min_slab_size: 512 * 1024,
                max_slab_size: 512 * 1024,
                ..default()
            });
    }
}

// The world, overhead view and non-clearing UI must agree on the format.
// A regular color target also works without WebGL float color attachments.
pub(super) fn target() -> impl Bundle {
    (
        Msaa::Off,
        #[cfg(not(target_arch = "wasm32"))]
        bevy::render::view::Hdr,
    )
}

pub(super) fn studio(_thickness: f32) -> impl Bundle {
    (
        target(),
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
    bevy::anti_alias::fxaa::Fxaa::default()
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn antialiasing() -> impl Bundle {
    bevy::anti_alias::taa::TemporalAntiAliasing::default()
}

pub(super) fn lens() -> impl Bundle {
    (
        antialiasing(),
        Tonemapping::TonyMcMapface,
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
            perceptual_roughness_threshold: 0.17,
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
            &mut EnvironmentMapLight,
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
    mut ambient: ResMut<AmbientLight>,
    sky: Single<&MeshMaterial3d<sky::Sky>>,
    mut skies: ResMut<Assets<sky::Sky>>,
    clock: Res<GameClock>,
    weather: Res<EnvironmentState>,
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
        let sun_factor = weather.current_weather.solar_multiplier().min(1.);
        let cloud = 1. - sun_factor;
        let freezing = 1. - ramp(weather.temperature_for_site(site.archetype), 20., 37.);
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
        let storm = if weather.current_weather == WeatherType::Rainy {
            1.
        } else {
            0.
        };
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
        fog.directional_light_color = Color::NONE;
        fog.falloff = FogFalloff::Linear {
            start: orbit.distance + 14. - storm * 10.,
            end: orbit.distance + 112. - storm * 49. - freezing * 16.,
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
        key.shadow_normal_bias = 1.42;
        key.shadow_depth_bias = 0.018;
        env.intensity = 920. + daylight * (1590. + cloud * 690.);
        ambient.color = lot::color(0xabcfff);
        ambient.brightness = 152. + daylight * 128.;
        // Pooled lights point down through the service face. Only enable
        // them at twilight and in bad weather. Daytime LEDs are emissive.
        let strength = (1. - daylight).max(cloud * 0.52).max(golden * 0.38);
        for (rated, mut lamp) in &mut masts {
            let intensity = rated.0 * (1. - daylight).max(0.16 * cloud);
            if lamp.intensity != intensity {
                lamp.intensity = intensity;
            }
        }
        if strength > 0.005 {
            for (charger, owner) in &chargers {
                if owner.site_id != site.id || charger.is_disabled {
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
