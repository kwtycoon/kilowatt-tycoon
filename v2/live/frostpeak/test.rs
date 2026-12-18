//! Inspect the actual map and drive the same company through opening and payment.
use super::*;
use crate::live::{
    Orbit, Scene,
    handling::{Handling, VisitStep},
    traffic::Poses,
};
use kilowatt_tycoon::components::{DriverState, VehicleType::*};
use std::collections::HashSet;

#[derive(Resource, Default)]
struct Trial {
    ticks: usize,
    frame: usize,
    seen: HashSet<String>,
    saved: usize,
    charged: HashSet<Entity>,
    departed: HashSet<Entity>,
}

pub(super) fn install(app: &mut App) {
    app.init_resource::<Trial>()
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
            1. / 24.,
        )))
        .add_systems(Startup, |mut window: Single<&mut Window>| {
            window.resolution.set_scale_factor_override(Some(1.));
            if std::env::var("KW_FILM_UHD").as_deref() == Ok("1") {
                window.resolution.set_physical_resolution(3840, 2160);
            } else {
                window.resolution.set_physical_resolution(1600, 900);
            }
        })
        .add_systems(
            Update,
            |state: Res<State<AppState>>, mut test: ResMut<Trial>| {
                test.ticks += 1;
                assert!(
                    test.ticks < 3000
                        && !matches!(state.get(), AppState::DayEnd | AppState::GameOver),
                    "Frostpeak trial stalled in {:?}, charged {}, departed {}",
                    state.get(),
                    test.charged.len(),
                    test.departed.len()
                );
            },
        )
        .add_systems(
            PostUpdate,
            inspect
                .after(crate::live::garage::ServiceCamera)
                .after(crate::live::sync_camera)
                .before(bevy::camera::CameraUpdateSystems)
                .before(TransformSystems::Propagate)
                .run_if(in_state(AppState::Playing)),
        );
}

fn photo(commands: &mut Commands, test: &mut Trial, label: &str) {
    if test.seen.insert(label.to_owned()) {
        commands
            .spawn(Screenshot::primary_window())
            .observe(super::save_still("frostpeak", format!("{label}.png")))
            .observe(|_: On<ScreenshotCaptured>, mut test: ResMut<Trial>| test.saved += 1);
    }
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn inspect(
    mut commands: Commands,
    mut test: ResMut<Trial>,
    scene: Res<Scene>,
    sites: Res<MultiSiteManager>,
    player: Res<PlayerProfile>,
    mut chargers: Query<&mut Charger>,
    mut build: ResMut<BuildState>,
    (mut game, mut clock): (ResMut<GameState>, ResMut<GameClock>),
    mut camera: Single<(
        &mut Transform,
        &mut Camera,
        Option<&mut bevy::post_process::dof::DepthOfField>,
        &mut Orbit,
    )>,
    mut hud: Single<&mut Camera, (With<IsDefaultUiCamera>, Without<Orbit>)>,
    mut exit: MessageWriter<AppExit>,
    drivers: Query<(Entity, &Driver, &VehicleMovement)>,
    poses: Res<Poses>,
    handling: Res<Handling>,
) {
    if !scene.active {
        return;
    }
    let site = sites.active_site().unwrap();
    assert_eq!(site.archetype, SiteArchetype::Frostpeak);
    assert_eq!(player.character, Some(CharacterKind::Mallard));
    assert_eq!(site.grid.get_charger_bays().len(), 10);
    test.frame += 1;
    let f = test.frame;
    if f == 1 && std::env::args().any(|a| a == "--scout") && std::env::args().any(|a| a == "--dusk")
    {
        clock.game_time = 18.63 * 3600.;
    }
    hud.is_active = f < 18;
    if f < 18 {
        if f == 15 {
            photo(&mut commands, &mut test, "opening");
        }
        return;
    }
    camera.1.sub_camera_view = None;
    camera.3.pitch = 0.1;
    let views = [
        ("valley", vec3(-8.5, 14.32, 91.), vec3(3.5, 21.2, -15.)),
        ("plaza", vec3(-16., 4., 28.), vec3(-6., 3.6, -5.)),
        ("lodge", vec3(-21., 5.67, -19.8), vec3(-23., 5.5, -44.)),
        ("circuit", vec3(46.8, 2.15, -8.17), vec3(54.1, 3.28, -13.3)),
        ("aerial", vec3(-55., 79., 117.), vec3(10., 6., -27.)),
        ("trail", vec3(-13.6, 2.85, -6.), vec3(-2., 1.41, -14.)),
        ("piste", vec3(3., 3.56, -40.), vec3(1., 9.31, -71.)),
        ("village", vec3(4., 11.6, -8.), vec3(27., 10.8, -51.)),
        ("clock", vec3(33.4, 13.06, -29.7), vec3(21.84, 14.2, -44.)),
        (
            "street",
            vec3(33.366, 1.869, -46.82),
            vec3(31.43, 5.27, -60.17),
        ),
        ("auberge", vec3(-15., 11., -6.), vec3(-49., 9.22, -51.)),
        ("cabin", vec3(34.42, 8.05, -49.44), vec3(30.14, 7.04, -59.8)),
        ("belvedere", vec3(-34., 29.6, 53.), vec3(9., 12.35, -36.)),
        ("lift", vec3(5., 5.81, -39.), vec3(11.7, 4., -51.)),
        ("face", vec3(-26.8, 2.02, -28.), vec3(-25., 3.76, -40.)),
        ("cafe", vec3(29.1, 2.11, -35.64), vec3(39.11, 2.19, -42.31)),
        (
            "bakery",
            vec3(26.8, 1.751, -35.92),
            vec3(21.8, 1.97, -42.12),
        ),
        ("promenade", vec3(36., 8.3, -29.4), vec3(27.17, 7.1, -42.)),
        ("summit", vec3(28.7, 11., -76.3), vec3(31., 3.2, -42.)),
        ("ridge", vec3(10., 17., 67.), vec3(-2.8, 12.1, -20.)),
        ("glade", vec3(87.1, 7.35, 7.2), vec3(79.2, 1.41, 2.43)),
    ];
    let i = (f - 18) / 6;
    let (mut eye, mut aim) = (views[0].1, views[0].2);
    if let Some(&(tag, from, to)) = views.get(i) {
        (eye, aim) = (from, to);
        if f % 6 == 4 {
            photo(&mut commands, &mut test, tag);
        }
    } else if std::env::args().any(|a| a == "--scout") {
        if test.seen.len() == test.saved {
            exit.write(AppExit::Success);
        }
    } else {
        if f == 18 + 6 * views.len() {
            for mut c in &mut chargers {
                c.connector_jam_chance = 0.;
            }
            assert!(kilowatt_tycoon::states::begin_shift(
                site, &mut build, &mut game
            ));
        }
        let mut shot = false;
        for (id, d, m) in &drivers {
            let kind = d.vehicle_type;
            let Some(body) = poses.body.get(&id) else {
                continue;
            };
            if let Some((i, j)) = d.assigned_bay {
                assert!(site.grid.get_content(i, j).accepts_vehicle(kind));
            }
            let mut tag = None;
            let mut focus = vec3(-0.85, 0.95, -0.26);
            let mut offset = vec3(-3.55, 1.37, -3.49);
            if let Some(step) = handling.get(id).map(|f| f.step)
                && kind == Snowmobile
            {
                tag = match step {
                    VisitStep::Insert => Some("plug"),
                    VisitStep::Board => Some("mount"),
                    VisitStep::Carry => Some("lead"),
                    _ => None,
                };
            }
            if d.state == DriverState::Charging && d.charge_received_kwh > 0. {
                let charger = chargers.get(d.assigned_charger.unwrap()).unwrap();
                assert!(charger.connectors.engaged.is_some());
                test.charged.insert(id);
                if kind == Snowmobile {
                    tag = Some("sled");
                    focus = vec3(-0.45, 0.71, 0.);
                    offset = vec3(-2.54, 0.62, -3.83);
                } else if kind == Suv {
                    tag = Some("suv");
                    focus = vec3(0., 1.36, 0.);
                    offset = vec3(5.2, 2.08, 6.3);
                }
            }
            if matches!(
                m.phase,
                MovementPhase::DepartingHappy | MovementPhase::Exited
            ) && test.charged.contains(&id)
            {
                test.departed.insert(id);
            }
            if let Some(tag) = tag
                && !shot
                && !test.seen.contains(tag)
            {
                aim = body.transform_point(focus);
                eye = body.transform_point(focus + offset);
                photo(&mut commands, &mut test, tag);
                shot = true;
            }
        }
        if test.departed.len() == 4 && test.saved == test.seen.len() {
            game.ledger.verify_cash(game.cash).unwrap();
            assert_eq!(site.sessions_today, 4);
            for key in ["sled", "suv", "plug", "mount"] {
                assert!(test.seen.contains(key), "missing {key}");
            }
            println!(
                "Verified Frostpeak. Four paid charges, four departures, {} captures.",
                test.saved
            );
            exit.write(AppExit::Success);
        }
    }
    if let Some(lens) = camera.2.as_mut() {
        lens.focal_distance = eye.distance(aim);
    }
    *camera.0 = Transform::from_translation(eye).looking_at(aim, Vec3::Y);
}
