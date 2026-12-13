//! Repeatable, HUD-free inspection of the same working stations as the
//! lighting test. The camera is the only thing staged after settlement.
use super::{Run, drive};
use crate::live::{Orbit, ViewMode, photo, traffic::Poses};
use bevy::{
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk},
};
use kilowatt_tycoon::{
    components::{Charger, Driver, VehicleMovement},
    resources::{EnvironmentState, GameClock, WeatherType},
};
use std::path::PathBuf;
#[path = "parking_test/clearance.rs"]
mod clearance;

/// Check the rendered axle as well as the simulation tile. The centre
/// offset varies by vehicle, but a parked tyre must always stop short of
/// the rubber and both wheel centres must be parallel to the moulding.
pub(super) fn check_stop(id: Entity, driver: &Driver, pose: Transform, center: Vec3, pad: Vec3) {
    use crate::live::{bay, traffic};
    let toward = (pad - center).normalize();
    let fit = traffic::fit(
        driver.vehicle_type,
        traffic::passenger(driver.vehicle_type, id),
    );
    let reversed = pose.forward().dot(toward) < 0.;
    let hub = if reversed { fit.rear } else { fit.front };
    assert!(
        pose.forward().dot(toward).abs() > 0.99999,
        "off-axis car {pose:?}"
    );
    assert!(
        pose.translation
            .distance(center + toward * fit.pull_in(reversed))
            < 0.0001
    );
    for sign in [-1., 1.] {
        let tire = pose.translation + pose.rotation * vec3(sign * hub.x, hub.y, hub.z);
        let offset = (tire - center).dot(toward);
        let gap = bay::STOP - offset - bay::rolling_clearance(hub.y);
        assert!(
            (0.026..0.32).contains(&gap),
            "incorrect tyre gap {gap} on {:?}",
            driver.vehicle_type
        );
    }
}

pub(super) fn install(app: &mut App) {
    app.world_mut().resource_mut::<Run>().lighting = true;
    app.init_resource::<Study>()
        .add_systems(Update, inspect.after(drive).before(photo::toggle));
}

#[derive(Resource, Default)]
struct Study {
    frame: usize,
    saved: usize,
}

// Focus, distance, pitch and bearing in the same metre space as Orbit.
const VIEWS: &[(&str, Vec3, f32, f32, f32, f32, WeatherType)] = &[
    (
        "station",
        vec3(-1., 0.7, 2.),
        38.,
        0.63,
        -0.42,
        15.5,
        WeatherType::Sunny,
    ),
    (
        "row",
        vec3(1.1, 1.1, 6.85),
        14.1,
        0.29,
        0.87,
        16.6,
        WeatherType::Sunny,
    ),
    (
        "island",
        vec3(2., 0.97, 4.31),
        5.4,
        0.25,
        -1.06,
        15.8,
        WeatherType::Sunny,
    ),
    (
        "console",
        vec3(2., 1.43, 4.22),
        1.86,
        0.055,
        -0.52,
        15.8,
        WeatherType::Sunny,
    ),
    (
        "bumper",
        vec3(2.43, 0.25, 6.44),
        2.66,
        0.19,
        1.18,
        15.8,
        WeatherType::Sunny,
    ),
    (
        "ac",
        vec3(-14., 0.86, 4.14),
        4.36,
        0.13,
        1.01,
        16.1,
        WeatherType::Sunny,
    ),
    (
        "ultra",
        vec3(-6., 1.13, -11.71),
        5.25,
        0.12,
        0.92,
        17.6,
        WeatherType::Sunny,
    ),
    (
        "canopy",
        vec3(-4., 1.15, -9.),
        18.2,
        0.24,
        -0.70,
        17.65,
        WeatherType::Sunny,
    ),
    (
        "rear",
        vec3(-2., 1.06, 4.),
        11.3,
        0.38,
        2.57,
        17.,
        WeatherType::Sunny,
    ),
    (
        "rain",
        vec3(1.1, 0.97, 6.85),
        12.6,
        0.225,
        0.79,
        14.5,
        WeatherType::Rainy,
    ),
    (
        "night",
        vec3(-4., 1.15, -9.),
        17.4,
        0.27,
        -0.61,
        21.,
        WeatherType::Sunny,
    ),
];

#[allow(clippy::too_many_arguments)]
fn inspect(
    run: Res<Run>,
    mut study: ResMut<Study>,
    mut clock: ResMut<GameClock>,
    mut weather: ResMut<EnvironmentState>,
    mut actions: Single<&mut Interaction, With<photo::PhotoButton>>,
    mode: Res<ViewMode>,
    mut orbit: Single<&mut Orbit>,
    hud: Single<&Camera, With<IsDefaultUiCamera>>,
    chargers: Query<&Charger>,
    mut commands: Commands,
    mut exit: MessageWriter<AppExit>,
) {
    if !run.capture {
        return;
    }
    if study.frame == 0 {
        **actions = Interaction::Pressed;
    }
    let index = study.frame / 16;
    let frame = study.frame % 16;
    study.frame += 1;
    if let Some(&(name, focus, distance, pitch, yaw, hour, climate)) = VIEWS.get(index) {
        if frame == 1 {
            **orbit = Orbit {
                focus,
                distance,
                pitch,
                yaw,
                fit: orbit.fit,
            };
            clock.game_time = hour * 3600.;
            weather.current_weather = climate;
            weather.temperature_f = 62.;
        } else if frame == 15 {
            assert!(mode.photo.is_some() && !hud.is_active);
            assert_eq!(
                chargers.iter().filter(|c| c.current_power_kw > 0.).count(),
                7
            );
            let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("v2/captures/parking");
            std::fs::create_dir_all(&dir).unwrap();
            commands
                .spawn(Screenshot::primary_window())
                .observe(save_to_disk(dir.join(format!("{name}.png"))))
                .observe(|_: On<ScreenshotCaptured>, mut study: ResMut<Study>| study.saved += 1);
        }
    } else if study.saved == VIEWS.len() {
        println!(
            "Verified {} parking views during seven metered sessions",
            study.saved
        );
        exit.write(AppExit::Success);
    }
}

/// The same native route can be inspected for yaw and wheel clearance
/// without taking a GPU readback at every simulation frame.
pub(super) fn trace_if_requested(app: &mut App) {
    use bevy_northstar::prelude::{AgentPos, NextPos, Path};
    use kilowatt_tycoon::resources::SiteGrid;
    if std::env::args().any(|s| {
        matches!(
            s.as_str(),
            "--verify-bays" | "--verify-traffic" | "--verify-sites" | "--verify-fleet"
        )
    }) {
        app.add_systems(Last, clearance::inspect);
    }
    if std::env::var_os("KW_BAY_TRACE").is_none() {
        return;
    }
    app.add_systems(
        Last,
        |poses: Res<Poses>,
         drivers: Query<(Entity, &Driver, &VehicleMovement)>,
         lanes: Query<(&AgentPos, Option<&NextPos>, Option<&Path>, &Transform)>,
         mut frame: Local<u32>| {
            *frame += 1;
            for (id, driver, movement) in &drivers {
                let Some(body) = poses.body.get(&id) else {
                    continue;
                };
                let Some((x, y)) = driver.assigned_bay else {
                    continue;
                };
                let steer = poses.steering[&id];
                if movement.phase != kilowatt_tycoon::components::MovementPhase::Parked
                    && let Ok((start, next, path, t)) = lanes.get(id)
                {
                    let origin = SiteGrid::grid_to_world(start.0.x as i32, start.0.y as i32);
                    let along = origin.distance(t.translation.truncate())
                        / kilowatt_tycoon::resources::TILE_SIZE;
                    let route = std::iter::once(start.0)
                        .chain(next.map(|p| p.0))
                        .chain(path.into_iter().flat_map(|p| p.path().iter().copied()))
                        .take(6)
                        .map(|p| (p.x, p.y))
                        .collect::<Vec<_>>();
                    println!(
                        "Lane {} {} {id} {along:.2} {} {} {route:?}",
                        *frame,
                        driver.id,
                        next.is_some(),
                        movement.backing_out
                    );
                }
                println!(
                    "Motion,{},{},{:?},{:?},{},{},{:.5},{:.5},{:.5},{:.5},{:.5},{}",
                    *frame,
                    driver.id,
                    driver.vehicle_type,
                    movement.phase,
                    x,
                    y,
                    body.translation.x,
                    body.translation.z,
                    body.forward().x,
                    body.forward().z,
                    steer,
                    crate::live::traffic::passenger(driver.vehicle_type, id)
                        .map_or(-1, |v| v as i32)
                );
            }
        },
    );
}
