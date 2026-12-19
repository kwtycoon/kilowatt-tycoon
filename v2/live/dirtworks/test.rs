//! Native inspection frames and a full arrival, connection and departure
//! cycle using the direct opening, not a separate test map.
use super::*;
use crate::live::workshop::{self, Action, View, Workshop};
use crate::live::{
    Orbit, Scene,
    traffic::{access::Inlets, quarry},
};
use kilowatt_tycoon::components::VehicleType::*;
use kilowatt_tycoon::resources::SelectedChargerEntity;
use kilowatt_tycoon::ui::input::Interaction;
use std::collections::HashSet;

#[derive(Resource, Default)]
struct Trial {
    ticks: usize,
    frame: usize,
    mockups: Vec<Entity>,
    mcs_session: bool,
    served: HashSet<VehicleType>,
    left: HashSet<VehicleType>,
    seen: HashSet<Entity>,
    boarding: HashSet<(VehicleType, bool, u8)>,
    submitted: usize,
    completed: usize,
}

pub(super) fn install(app: &mut App) {
    app.init_resource::<Trial>()
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
            1. / 24.,
        )))
        .add_systems(Startup, |mut window: Single<&mut Window>| {
            window.resolution.set_scale_factor_override(Some(1.));
            window.resolution.set_physical_resolution(1600, 900);
        })
        .add_systems(
            Update,
            |state: Res<State<AppState>>, mut test: ResMut<Trial>| {
                test.ticks += 1;
                assert!(
                    !matches!(state.get(), AppState::DayEnd | AppState::GameOver)
                        && test.ticks < 3600,
                    "Dirtworks did not settle in {:?}. Charged {:?}, departed {:?}",
                    state.get(),
                    test.served,
                    test.left
                );
            },
        )
        .add_systems(
            Update,
            inspect_lead
                .before(workshop::control)
                .run_if(in_state(AppState::Playing)),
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

// Exercise the real inspector on the paid MCS unit before admitting traffic.
fn inspect_lead(
    trial: Res<Trial>,
    mut selected: ResMut<SelectedChargerEntity>,
    chargers: Query<(Entity, &Charger)>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut buttons: Query<(&Action, &mut Interaction)>,
    active: Query<&Workshop>,
) {
    match trial.frame {
        280 => {
            selected.0 = Some(
                chargers
                    .iter()
                    .find(|(_, c)| c.connector_name() == "MCS")
                    .unwrap()
                    .0,
            );
            keys.press(KeyCode::KeyI);
        }
        281 => keys.release(KeyCode::KeyI),
        291 => {
            let (_, mut interaction) = buttons
                .iter_mut()
                .find(|(action, _)| **action == Action::View(View::Pinout))
                .unwrap();
            *interaction = Interaction::Pressed;
        }
        298 => {
            let w = active.single().unwrap();
            assert_eq!(w.view, View::Pinout);
            assert_eq!(w.inlet, workshop::Family::Mcs);
        }
        303 => keys.press(KeyCode::Escape),
        304 => {
            keys.release(KeyCode::Escape);
            selected.0 = None;
            assert!(active.is_empty());
        }
        _ => {}
    }
}

fn snapshot(commands: &mut Commands, test: &mut Trial, name: &str) {
    test.submitted += 1;
    commands
        .spawn(Screenshot::primary_window())
        .observe(super::save_still("depot", format!("{name}.png")))
        .observe(|_: On<ScreenshotCaptured>, mut trial: ResMut<Trial>| {
            trial.completed += 1;
        });
}

const MACHINES: [VehicleType; 4] = VehicleType::QUARRY_FLEET;
fn spot(i: usize) -> Vec3 {
    vec3(-18. + 12. * i as f32, 0., 13.)
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn inspect(
    mut commands: Commands,
    mut test: ResMut<Trial>,
    scene: Res<Scene>,
    sites: Res<MultiSiteManager>,
    mut chargers: Query<&mut Charger>,
    player: Res<PlayerProfile>,
    stock: Res<quarry::Library>,
    parts: Res<Inlets>,
    mut build: ResMut<BuildState>,
    mut game: ResMut<GameState>,
    mut camera: Single<
        (
            &mut Transform,
            &mut Camera,
            Option<&mut bevy::post_process::dof::DepthOfField>,
        ),
        With<Orbit>,
    >,
    mut hud: Single<&mut Camera, (With<IsDefaultUiCamera>, Without<Orbit>)>,
    mut exit: MessageWriter<AppExit>,
    drivers: Query<(Entity, &Driver, &VehicleMovement)>,
    poses: Res<traffic::Poses>,
    handling: Res<crate::live::handling::Handling>,
) {
    if !scene.active || !stock.ready() {
        return;
    }
    let site = sites.active_site().unwrap();
    assert_eq!(site.archetype, SiteArchetype::Dirtworks);
    assert_eq!(player.character, Some(CharacterKind::Ant));
    assert_eq!(site.grid.get_charger_bays().len(), 6);
    test.frame += 1;
    let f = test.frame;
    hud.is_active = (281..=303).contains(&f);
    camera.1.sub_camera_view = None;

    if f == 1 {
        for (i, kind) in MACHINES.into_iter().enumerate() {
            let rig = commands
                .spawn((
                    Transform::from_translation(spot(i)),
                    Visibility::Inherited,
                    quarry::Action::new(kind),
                ))
                .with_children(|p| stock.spawn(p, &parts, kind, false))
                .id();
            test.mockups.push(rig);
        }
    }
    let mut eye = vec3(-59., 41., 75.);
    let mut aim = vec3(0., 2., -10.);
    if f <= 78 {
        let segment = f.saturating_sub(20) / 12;
        if segment < 4 {
            let machine = MACHINES[segment];
            let focus = spot(segment) + Vec3::Z * if machine == HaulTruck { 2.8 } else { 2.36 };
            let reverse = (f.saturating_sub(20) % 12) >= 6;
            eye = focus
                + if reverse {
                    vec3(9., 5.14, 7.108)
                } else {
                    vec3(-8.97, 3.38, -8.74)
                };
            aim = focus + Vec3::Y * if machine == HaulTruck { 2.06 } else { 1.85 };
            if f >= 20 && f % 6 == 1 {
                snapshot(
                    &mut commands,
                    &mut test,
                    &format!("{machine:?}-{}", if reverse { "aft" } else { "nose" }),
                );
            }
        } else {
            eye = vec3(-10., 13., -22.);
            aim = vec3(-1., 1.2, 15.);
            if f == 75 {
                snapshot(&mut commands, &mut test, "fleet");
            }
        }
    } else if f == 79 {
        for e in test.mockups.drain(..) {
            commands.entity(e).despawn();
        }
    } else if f < 192 {
        let (tag, view, center) = match f {
            144..=147 => (
                "island",
                vec3(-2.14, 3.333, 8.734),
                vec3(-8.186, 3.546, -4.054),
            ),
            148..=151 => {
                let unit = chargers
                    .iter()
                    .find(|c| c.connector_name() == "MCS")
                    .unwrap();
                let base =
                    crate::live::equipment::mounting(&scene, site, unit.grid_position.unwrap());
                (
                    "mcs",
                    base.transform_point(vec3(1.92, 1.74, 3.64)),
                    base.transform_point(vec3(-0.075, 1.08, 0.)),
                )
            }
            80..=87 => ("frontage", vec3(-30., 9.6, 36.), vec3(-3., 4.7, -22.)),
            88..=95 => ("overview", eye, aim),
            96..=103 => ("cabinet", vec3(13., 4.1, 10.), vec3(6., 3.17, 0.)),
            104..=111 => ("substation", vec3(-47., 10., 19.), vec3(-71., 3.3, -2.)),
            112..=119 => ("crusher", vec3(-2.7, 8.3, -7.), vec3(-16., 6.557, -43.)),
            120..=127 => (
                "loading",
                vec3(-19.63, 9.6, -17.951),
                vec3(-11., 2.084, -30.212),
            ),
            128..=135 => ("loader", vec3(39., 4.48, -17.393), vec3(51., 2.41, -32.28)),
            136..=143 => ("pushing", vec3(-16., 4.738, 39.62), vec3(-2., 1.55, 51.65)),
            152..=159 => (
                "service",
                vec3(20.432, 3.752, -14.516),
                vec3(27.255, 3.382, -31.884),
            ),
            160..=167 => (
                "stud",
                vec3(22.772, 1.647, -27.455),
                vec3(24.737, 1.249, -28.913),
            ),
            168..=175 => (
                "module",
                vec3(34.396, 1.517, -27.275),
                vec3(35.145, 1.258, -29.281),
            ),
            176..=183 => (
                "trolley",
                vec3(27.181, 1.74, -27.175),
                vec3(25.469, 1.023, -28.844),
            ),
            184..=191 => ("gantry", vec3(0.119, 4.47, -13.688), vec3(-10., 3.5, 0.)),
            _ => unreachable!(),
        };
        eye = view;
        aim = center;
        if f % 8 == 4 || f == 146 {
            snapshot(&mut commands, &mut test, tag);
        }
    } else if f < 280 {
        // Promotional compositions use the same vehicle rigs on the
        // actual numbered pads. Remove every prop before opening.
        if f == 224 {
            for (kind, x) in [
                (Excavator, -38.),
                (WheelLoader, -22.),
                (HaulTruck, -6.),
                (Bulldozer, 10.),
            ] {
                let pose = Transform::from_xyz(x, 0., -0.424);
                let rig = commands
                    .spawn((pose, Visibility::Inherited, quarry::Action::new(kind)))
                    .with_children(|p| stock.spawn(p, &parts, kind, false))
                    .id();
                test.mockups.push(rig);
            }
        }
        let (tag, view, center) = match f {
            192..=199 => (
                "office",
                vec3(-72.411, 2.424, 23.638),
                vec3(-68.555, 1.763, 17.213),
            ),
            200..=207 => (
                "scale",
                vec3(-85.621, 2.161, 30.159),
                vec3(-66., 4.37, 27.976),
            ),
            208..=215 => (
                "arrival",
                vec3(-82.19, 9.242, 43.232),
                vec3(-55.442, 2.922, 17.763),
            ),
            216..=223 => (
                "loop",
                vec3(47.91, 5.972, 23.881),
                vec3(66.575, 0.181, 1.772),
            ),
            224..=231 => (
                "shift",
                vec3(5.7, 4.817, -13.358),
                vec3(-9.933, 3.477, 0.495),
            ),
            232..=239 => (
                "crew",
                vec3(-19.793, 3.784, -11.853),
                vec3(-7.236, 3.351, 0.374),
            ),
            240..=247 => (
                "unit",
                vec3(-0.946, 2.796, -11.357),
                vec3(-6.716, 3.221, 0.055),
            ),
            248..=255 => (
                "rollcall",
                vec3(18.748, 9.925, -16.067),
                vec3(-2.068, 3.982, 2.097),
            ),
            256..=263 => (
                "panorama",
                vec3(-32.884, 15.256, 33.534),
                vec3(-7.237, 4.039, -16.11),
            ),
            272..=279 => (
                "washroom",
                vec3(-65.432, 1.231, 20.89),
                vec3(-63.61, 1.177, 17.76),
            ),
            _ => (
                "yard",
                vec3(-49.41, 19.328, 40.748),
                vec3(-6.274, 3.291, -12.14),
            ),
        };
        eye = view;
        aim = center;
        if f % 8 == 4 {
            snapshot(&mut commands, &mut test, tag);
        }
    } else {
        if f == 280 {
            for e in test.mockups.drain(..) {
                commands.entity(e).despawn();
            }
        }
        if f < 310 {
            if f == 289 {
                snapshot(&mut commands, &mut test, "mcs-plug");
            }
            if f == 299 {
                snapshot(&mut commands, &mut test, "mcs-pinout");
            }
            return;
        }
        let study = std::env::args().any(|a| a == "--yard-study");
        if !study {
            if f == 310 {
                assert_eq!(site.driver_schedule.drivers.len(), MACHINES.len());
                // Stuck sockets are covered in the dedicated rescue pass.
                for mut c in &mut chargers {
                    c.connector_jam_chance = 0.;
                }
                assert!(kilowatt_tycoon::states::begin_shift(
                    site, &mut build, &mut game
                ));
            }
            // Bevy accepts one readback per window per frame. Two
            // simultaneous arrivals can be on adjacent ladder rungs.
            // Keep tracking departures, but defer other camera requests.
            let mut requested = false;
            for (entity, driver, motion) in &drivers {
                let kind = driver.vehicle_type;
                assert!(kind.is_quarry());
                if !requested
                    && let Some(frame) = handling.get(entity)
                    && let Some(t) = frame.board
                    && (0.185..0.887).contains(&t)
                {
                    let inbound = frame.step == crate::live::handling::VisitStep::Exit;
                    let slot = if inbound { (t * 5.).floor() as u8 } else { 2 };
                    let ladder = quarry::ladder(kind);
                    let focus =
                        ladder.tread(0) + vec3(-0.315, 0.768 + ladder.center.y * (1. - t), 0.);
                    eye = frame
                        .body
                        .transform_point(focus + vec3(-3.105, 0.512, -2.372));
                    aim = frame.body.transform_point(focus);
                    if (inbound || (0.42..0.626).contains(&t))
                        && test.boarding.insert((kind, inbound, slot))
                    {
                        let action = if inbound { "exit" } else { "board" };
                        snapshot(
                            &mut commands,
                            &mut test,
                            &format!("{action}-{kind:?}-{slot}"),
                        );
                        requested = true;
                    }
                }
                if kind == HaulTruck
                    && driver.state == kilowatt_tycoon::components::DriverState::Charging
                {
                    let unit = chargers.get(driver.assigned_charger.unwrap()).unwrap();
                    assert_eq!(unit.connector_name(), "MCS");
                    assert_eq!(unit.connectors.engaged, Some(0));
                    assert_eq!(unit.lead_count(), 1);
                    if !requested && !test.mcs_session && driver.charge_received_kwh > 10. {
                        let base = crate::live::equipment::mounting(
                            &scene,
                            site,
                            unit.grid_position.unwrap(),
                        );
                        eye = base.transform_point(vec3(10.44, 2.35, 3.02));
                        aim = base.transform_point(vec3(0.05, 1.94, 1.92));
                        snapshot(&mut commands, &mut test, "mcs-session");
                        test.mcs_session = true;
                        requested = true;
                    }
                }
                if driver.state == kilowatt_tycoon::components::DriverState::Charging
                    && driver.charge_received_kwh > 0.
                    && let Some(body) = poses.body.get(&entity)
                {
                    test.seen.insert(entity);
                    if !requested && test.served.insert(kind) {
                        aim = body.translation + vec3(-1.74, 1.45, 1.6);
                        eye = aim + vec3(-6.32, 4.056, -7.385);
                        snapshot(&mut commands, &mut test, &format!("plug-{kind:?}"));
                        requested = true;
                    }
                }
                if test.seen.contains(&entity)
                    && matches!(
                        motion.phase,
                        MovementPhase::DepartingHappy | MovementPhase::Exited
                    )
                {
                    test.left.insert(kind);
                }
            }
        }
        if (study || test.left.len() == 4) && test.submitted == test.completed {
            if !study {
                assert!(test.mcs_session, "Haul truck did not draw energy from MCS");
                assert_eq!(test.served.len(), 4, "Missing a charge close-up");
            }
            game.ledger.verify_cash(game.cash).unwrap();
            println!(
                "Verified Dirtworks opening, {} images and {} types of electric plant charged and released.",
                test.completed,
                test.left.len()
            );
            exit.write(AppExit::Success);
        }
    }
    if (148..=151).contains(&f)
        && let Some(lens) = camera.2.as_mut()
    {
        lens.focal_distance = eye.distance(aim) - 0.3;
    }
    *camera.0 = Transform::from_translation(eye).looking_at(aim, Vec3::Y);
}
