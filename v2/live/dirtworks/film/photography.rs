//! Native rehearsal only. Keep the game's dawn sky and moving key,
//! but meter and focus at the actual lens, independent of the lot orbit.
use super::*;
use bevy::{
    anti_alias::taa::TemporalAntiAliasing,
    light::{CascadeShadowConfig, DirectionalLightShadowMap, EnvironmentMapLight},
    pbr::{DistanceFog, FogFalloff},
    post_process::dof::DepthOfField,
    render::view::ColorGrading,
};

pub(super) fn install(app: &mut App) {
    app.add_systems(
        PostUpdate,
        expose
            .after(super::view)
            .after(crate::live::lighting::update)
            .before(bevy::camera::CameraUpdateSystems)
            .before(TransformSystems::Propagate),
    );
}

#[derive(Default)]
struct Settings {
    grade: Option<ColorGrading>,
    circle: f32,
    shadow_size: usize,
    time: f32,
}

// The station light system restores the sun, atmosphere and environment
// each tick. Restore our additional lens settings on the first game frame.
#[allow(clippy::type_complexity)]
fn expose(
    take: Option<Res<Take>>,
    mut previous: Local<Settings>,
    mut shadows: ResMut<DirectionalLightShadowMap>,
    mut sunlight: Single<(&mut DirectionalLight, &mut CascadeShadowConfig)>,
    mut camera: Single<
        (
            &mut ColorGrading,
            &mut DepthOfField,
            &mut DistanceFog,
            &mut TemporalAntiAliasing,
            Option<&mut EnvironmentMapLight>,
        ),
        With<Orbit>,
    >,
) {
    let (grade, focus, haze, taa, sky) = &mut *camera;
    let Some(take) = take.filter(|take| take.running()) else {
        if let Some(before) = previous.grade.take() {
            **grade = before;
            focus.max_circle_of_confusion_diameter = previous.circle;
            shadows.size = previous.shadow_size;
            taa.reset = true;
        }
        return;
    };
    if previous.grade.is_none() {
        previous.grade = Some((**grade).clone());
        previous.shadow_size = shadows.size;
        previous.circle = focus.max_circle_of_confusion_diameter;
        shadows.size = shadows.size.max(4096);
        focus.max_circle_of_confusion_diameter =
            if std::env::var("KW_FILM_UHD").as_deref() == Ok("1") {
                31.
            } else {
                15.5
            };
        grade.global.post_saturation = 1.045;
        grade.global.exposure = -0.245;
        grade.shadows.saturation = 0.81;
        grade.shadows.gamma = 0.95;
        grade.midtones.contrast = 1.065;
        grade.highlights.saturation = 0.92;
        taa.reset = true;
    }
    if camera::cut(take.time, previous.time) {
        taa.reset = true;
    }
    previous.time = take.time;
    let (sun, cascades) = &mut *sunlight;
    sun.shadow_depth_bias = 0.007;
    sun.shadow_normal_bias = 1.08;
    sun.illuminance = 22_800.;
    sun.color = Color::srgb(1., 0.798, 0.593);
    if let Some(sky) = sky {
        sky.intensity = 2830.;
    }
    cascades.bounds.copy_from_slice(&[5.4, 16.6, 43., 155.]);
    // Backlit mineral dust gives successive ridges a different value
    // without lifting the blacks of the machinery close to camera.
    haze.color = Color::srgba(0.63, 0.681, 0.744, 0.471);
    // Keep the same density around the quarry while the camera itself
    // is further out. Retain separation between rock, plant and ridge.
    let high = 1. - ramp(take.time, 1.03, 3.283);
    haze.falloff = FogFalloff::Linear {
        start: 11. + 65. * high,
        end: 148. + 161. * high,
    };
}
