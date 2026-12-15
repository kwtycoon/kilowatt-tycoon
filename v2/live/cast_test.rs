//! Exercise actual entity types in a disposable paused station. The staged
//! incidents and fleet visits never affect a user's save or random encounters.
use super::super::{Orbit, input::SiteProjection, people::Actors, photo, traffic::Poses};
use super::{Run, drive};
use bevy::{
    prelude::*,
    render::view::screenshot::{Screenshot, save_to_disk},
};
use kilowatt_tycoon::{
    components::*,
    resources::{GameClock, MultiSiteManager, SiteGrid, TILE_SIZE},
    systems::{
        ambient_traffic::{AmbientVehicle, TrafficDirection},
        power::{EmergencyFiretruck, FiretruckPhase},
    },
};
use std::{f32::consts::FRAC_PI_2, path::PathBuf};

/// Individual views after the group shots. Each vehicle occupies the same
/// stretch of lane to keep comparisons free from foreground obstructions.
struct Portrait {
    vehicle: VehicleType,
    name: &'static str,
    focus: Vec3,
    distance: f32,
    yaw: f32,
    pitch: f32,
}
const PORTRAITS: [Portrait; 6] = {
    use VehicleType::*;
    [
        Portrait {
            vehicle: Pickup,
            name: "pickup",
            focus: vec3(-1.786, 0.78, -1.6),
            distance: 5.43,
            yaw: -0.466,
            pitch: 0.190,
        },
        Portrait {
            vehicle: Bus,
            name: "bus",
            focus: vec3(-0.689, 1.327, -1.6),
            distance: 9.12,
            yaw: -0.672,
            pitch: 0.261,
        },
        Portrait {
            vehicle: Tractor,
            name: "farm-tractor",
            focus: vec3(-1.726, 1.142, -1.6),
            distance: 6.21,
            yaw: -0.864,
            pitch: 0.253,
        },
        Portrait {
            vehicle: Firetruck,
            name: "fire-engine",
            focus: vec3(-0.724, 1.396, -1.6),
            distance: 9.47,
            yaw: -0.642,
            pitch: 0.267,
        },
        Portrait {
            vehicle: Motorcycle,
            name: "motorcycle",
            focus: vec3(-1.582, 0.835, -1.6),
            distance: 3.94,
            yaw: -0.602,
            pitch: 0.173,
        },
        Portrait {
            vehicle: Scooter,
            name: "scooter",
            focus: vec3(-1.582, 0.787, -1.6),
            distance: 3.77,
            yaw: -0.819,
            pitch: 0.158,
        },
    ]
};
const FIRST: usize = 181;
const SETTLE: usize = 18;
const FINISHED: usize = FIRST + PORTRAITS.len() * SETTLE;

#[derive(Default)]
struct Study {
    frame: usize,
    walkers: Vec<Entity>,
    vehicles: Vec<Entity>,
    retired: Vec<Entity>,
}

pub(super) fn install(app: &mut App) {
    app.add_systems(Update, stage.after(drive).before(photo::toggle));
}

#[allow(clippy::too_many_arguments)]
fn stage(
    run: Res<Run>,
    mut study: Local<Study>,
    mut commands: Commands,
    mut clock: ResMut<GameClock>,
    mut staff: ResMut<kilowatt_tycoon::resources::TechnicianState>,
    sites: Res<MultiSiteManager>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut camera: Single<(&mut Orbit, &SiteProjection)>,
    bodies: Res<Poses>,
    actors: Res<Actors>,
    drivers: Query<(Entity, &Driver)>,
    chargers: Query<(Entity, &Charger)>,
    transformers: Query<Entity, With<Transformer>>,
    mut exit: MessageWriter<AppExit>,
) {
    if !run.capture {
        return;
    }
    study.frame += 1;
    let frame = study.frame;
    let portrait = frame
        .checked_sub(FIRST)
        .and_then(|f| PORTRAITS.get(f / SETTLE));
    let site = sites.active_site().unwrap();
    let (orbit, projection) = &mut *camera;
    let base = |p: Vec2, angle: f32| {
        (
            Transform::from_translation(p.extend(2.)).with_rotation(Quat::from_rotation_z(angle)),
            BelongsToSite::new(site.id),
            ChildOf(site.root_entity.unwrap()),
            Visibility::Inherited,
        )
    };
    let aim = |orbit: &mut Orbit, focus, distance, yaw, pitch| {
        orbit.focus = focus;
        orbit.distance = distance;
        orbit.yaw = yaw;
        orbit.pitch = pitch;
    };
    let capture = |commands: &mut Commands, name: &str| {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("v2/captures");
        std::fs::create_dir_all(&path).unwrap();
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(path.join(format!("{name}.png"))));
    };
    let remove = |ids: Vec<Entity>, commands: &mut Commands| {
        for e in ids {
            commands.entity(e).despawn();
        }
    };
    match frame {
        1 => {
            keys.press(KeyCode::F8);
            clock.game_time = 16.9 * 3600.;
            for kind in [
                VehicleType::Compact,
                VehicleType::Sedan,
                VehicleType::Suv,
                VehicleType::Crossover,
            ] {
                assert!(
                    drivers.iter().any(|(e, d)| d.vehicle_type == kind
                        && actors.exterior.contains_key(&e)
                        && bodies.body.contains_key(&e)),
                    "parked customer {kind:?}"
                );
            }
            for (index, (x, y)) in [(6, 5), (8, 5), (4, 5), (8, 9), (6, 9)]
                .into_iter()
                .enumerate()
            {
                let target_charger = chargers
                    .iter()
                    .find(|(_, c)| c.grid_position == Some((x, y)))
                    .unwrap()
                    .0;
                let target_pos = SiteGrid::grid_to_world(x, y) + site.world_offset();
                let p = target_pos - site.world_offset() + vec2(-0.20, -0.15) * TILE_SIZE;
                let mut actor = commands.spawn(base(p, 0.));
                match index {
                    0 | 3 => {
                        actor.insert(Hacker {
                            target_site: site.id,
                            target_pos,
                            phase: HackerPhase::Hacking,
                            attack_type: HackerAttackType::PriceSlash,
                            hack_timer: 99.,
                            move_target: target_pos,
                            name: "Zero Cool",
                            variant: if index == 0 {
                                HackerVariant::Green
                            } else {
                                HackerVariant::Purple
                            },
                            anim_timer: 0.,
                            base_y: p.y,
                        });
                    }
                    1 | 4 => {
                        actor.insert(Robber {
                            target_charger,
                            phase: RobberPhase::Stealing,
                            steal_timer: 99.,
                            move_target: target_pos,
                            name: "Copper Jack",
                            variant: if index == 1 {
                                RobberVariant::Black
                            } else {
                                RobberVariant::Pink
                            },
                            anim_timer: 0.,
                            base_y: p.y,
                        });
                    }
                    _ => {
                        staff.set_same_site_job(
                            kilowatt_tycoon::resources::RepairRequestId(1),
                            target_charger,
                            site.id,
                            600.,
                        );
                        assert!(staff.begin_repairing());
                        actor.insert(Technician {
                            target_charger,
                            phase: TechnicianPhase::Working,
                            work_timer: 0.,
                            target_bay: None,
                        });
                    }
                }
                study.walkers.push(actor.id());
            }
        }
        2 => keys.release(KeyCode::F8),
        5 => {
            let actor = actors.exterior[&study.walkers[0]];
            let view = Quat::from_rotation_y(-0.96) * actor.rotation * Vec3::Z;
            aim(
                orbit,
                actor.translation + Vec3::Y * 1.35,
                3.4,
                view.x.atan2(view.z),
                0.20,
            );
        }
        13 => capture(&mut commands, "hacker-portrait"),
        14 | 22 | 39 => {
            for (i, e) in study.walkers.iter().enumerate() {
                assert!(
                    actors.exterior.contains_key(e),
                    "missing actor {i} on {frame}"
                );
            }
            let i = (frame - 5) / 17;
            let p = actors.exterior[&study.walkers[i]].translation;
            aim(orbit, p + Vec3::Y * 0.97, 4.5, 0.97, 0.17);
        }
        21 => capture(&mut commands, "hacker"),
        38 => capture(&mut commands, "theft"),
        55 => capture(&mut commands, "technician"),
        f if matches!(f, 56 | 74 | 92)
            || ((FIRST..FINISHED).contains(&f) && (f - FIRST).is_multiple_of(SETTLE)) =>
        {
            let old = std::mem::take(&mut study.vehicles);
            study.retired.extend_from_slice(&old);
            remove(old, &mut commands);
            if frame == 56 {
                staff.set_idle();
                let old = std::mem::take(&mut study.walkers);
                study.retired.extend_from_slice(&old);
                remove(old, &mut commands);
            }
            use VehicleType::*;
            let fleet: &[(VehicleType, f32)] = match frame {
                56 => &[
                    (Scooter, -5.05),
                    (Motorcycle, -2.69),
                    (Scooter, -0.32),
                    (Motorcycle, 2.05),
                ],
                74 => &[(Pickup, -6.4), (Tractor, -0.7), (Firetruck, 5.3)],
                92 => &[(Bus, -8.), (Semi, 2.)],
                _ => &[(portrait.unwrap().vehicle, -1.6)],
            };
            for &(kind, x) in fleet {
                let p = projection.world(vec3(x, 0., -1.6)) - site.world_offset();
                let mut source = commands.spawn(base(
                    p,
                    if kind == Firetruck {
                        -FRAC_PI_2
                    } else {
                        FRAC_PI_2
                    },
                ));
                if kind == Firetruck {
                    source.insert(EmergencyFiretruck {
                        site_id: site.id,
                        transformer_entity: transformers.iter().next().unwrap(),
                        target_world: projection.world(vec3(x - 4., 0., -1.6)),
                        exit_world: p + site.world_offset(),
                        phase: FiretruckPhase::Responding,
                        spray_seconds_remaining: 10.,
                        spray_spawn_cooldown: 0.,
                        speed: 300.,
                        waypoints: vec![p],
                        current_waypoint: 0,
                    });
                } else {
                    source.insert(AmbientVehicle {
                        vehicle_type: kind,
                        direction: TrafficDirection::RightToLeft,
                        mood: DriverMood::Neutral,
                        is_interested: false,
                        original_speed: 80.,
                    });
                }
                study.vehicles.push(source.id());
            }
            if let Some(view) = portrait {
                aim(orbit, view.focus, view.distance, view.yaw, view.pitch);
            } else if frame == 56 {
                aim(orbit, vec3(-1.5, 0.87, -1.6), 9.85, -0.62, 0.196);
            } else {
                aim(orbit, vec3(-0.6, 1.05, -1.6), 22.6, -0.30, 0.35);
            }
        }
        73 | 91 | 109 => {
            for e in &study.vehicles {
                assert!(
                    bodies.body.contains_key(e),
                    "missing specialty vehicle at {frame}"
                );
                if frame == 73 {
                    assert!(
                        actors.exterior[e]
                            .translation
                            .distance(bodies.body[e].translation)
                            < 0.05
                    );
                } else {
                    assert!(actors.cabin.contains_key(e), "empty driver's seat in {e:?}");
                }
            }
            capture(
                &mut commands,
                match frame {
                    73 => "riders",
                    91 => "response",
                    _ => "freight",
                },
            );
        }
        110 => {
            let bus = study.vehicles.remove(0);
            remove(vec![bus], &mut commands);
            study.retired.push(bus);
            let cab = bodies.body[&study.vehicles[0]].translation;
            aim(orbit, cab + vec3(2.70, 1.52, 0.), 11.5, -0.365, 0.423);
        }
        127 => capture(&mut commands, "tractor-unit"),
        128 => {
            let cab = bodies.body[&study.vehicles[0]].translation;
            aim(orbit, cab + vec3(0.748, 1.48, 0.), 9.55, -0.818, 0.20);
        }
        145 => capture(&mut commands, "truck"),
        146 => {
            let old = std::mem::take(&mut study.vehicles);
            study.retired.extend_from_slice(&old);
            remove(old, &mut commands);
        }
        147 | 164 => {
            let car = if frame == 147 {
                "local-4-5"
            } else {
                "local-6-5"
            };
            let id = drivers.iter().find(|(_, d)| d.id == car).unwrap().0;
            let root = actors.exterior[&id];
            let away = (root.translation - bodies.body[&id].translation).normalize();
            let view = (root.rotation * Vec3::Z + 1.19 * away).normalize();
            aim(
                orbit,
                root.translation + Vec3::Y * 1.18,
                3.74,
                view.x.atan2(view.z),
                0.145,
            );
        }
        163 => capture(&mut commands, "driver-compact"),
        180 => capture(&mut commands, "driver-sedan"),
        f if (FIRST..FINISHED).contains(&f) && (f + 1 - FIRST).is_multiple_of(SETTLE) => {
            let view = portrait.unwrap();
            let id = study.vehicles[0];
            assert!(bodies.body.contains_key(&id));
            assert!(actors.exterior.contains_key(&id) || actors.cabin.contains_key(&id));
            capture(&mut commands, view.name);
        }
        FINISHED => {
            let old = std::mem::take(&mut study.vehicles);
            study.retired.extend_from_slice(&old);
            remove(old, &mut commands);
        }
        f if f == FINISHED + 10 => {
            for e in &study.retired {
                assert!(
                    !actors.exterior.contains_key(e)
                        && !actors.cabin.contains_key(e)
                        && !bodies.body.contains_key(e)
                );
            }
            println!(
                "Verified all eleven road vehicle classes, seated riders, charging customers, technician, both hacker and robber variants, emergency response and cleanup."
            );
            exit.write(AppExit::Success);
        }
        _ => {}
    }
}
