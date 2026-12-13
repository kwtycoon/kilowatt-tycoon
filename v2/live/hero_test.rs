//! Real station, existing customer / incident schedule and normal controls.
//! Supply deterministic intruders, never an animation, success or invoice.
use super::{PLAN, Run, drive, record::Recording};
use crate::live::{
    Orbit, Scene, ViewMode,
    equipment::{self, lead::Leads},
    host::{Host, Order, Patrol},
    people::Actors,
    photo,
};
use bevy::{
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
    time::TimeUpdateStrategy,
};
use kilowatt_tycoon::ui::input::Interaction;
use kilowatt_tycoon::{
    components::*,
    helpers::{GamePointer, WorldProjection},
    resources::*,
    states::AppState,
    systems::{AmbientTrafficTimer, GameSystemSet},
    ui::{RadialMenuAction, RadialMenuButton},
};
use std::time::Duration;

// The dedicated film samples 90 Hz through the break, then eases back
// to 30 Hz. The extra frames cover the same amount of simulated time.
const EXTRA_DROP: u32 = 18;

fn film_rate(commands: &mut Commands, normal: f32) {
    let u = normal.clamp(0., 1.);
    let seconds = (1. + 2. * u * u * (3. - 2. * u)) / 90.;
    commands.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(
        seconds,
    )));
}

#[derive(Resource, Default)]
struct Trial {
    cut_film: bool,
    theft: bool,
    prevention: bool,
    elapsed: u32,
    phase: u32,
    t: u32,
    guarded: Option<Entity>,
    intruder: Option<Entity>,
    contact: usize,
    worked: usize,
    prepared: bool,
    tech_frames: usize,
    owed: f32,
    shots: u32,
    saved: u32,
    snap: Option<&'static str>,
    phase_start: usize,
    stride_start: Option<Vec3>,
}

impl Trial {
    // Let the previous guard's success notification expire before
    // introducing a new incident in the visible Follow interface.
    fn incident_tick(&self) -> u32 {
        self.t.saturating_sub(if self.prevention { 36 } else { 0 })
    }

    fn next(&mut self) {
        self.phase += 1;
        self.t = 0;
        println!("Hero stage {} at tick {}", self.phase, self.elapsed);
    }
}

pub(super) fn install(app: &mut App) {
    if std::env::args().any(|arg| arg == "--film-work-order") {
        use crate::live::people::work_order;
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
            1. / 30.,
        )))
        .add_systems(OnEnter(AppState::Loading), choose.after(super::profile))
        .add_systems(
            Update,
            set_location
                .after(drive)
                .before(photo::toggle)
                .before(GameSystemSet::TimeUpdate)
                .run_if(in_state(AppState::Playing)),
        )
        .add_systems(Last, export_short);
        work_order::install(app);
        return;
    }
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
        1. / 30.,
    )))
    .insert_resource(Trial {
        cut_film: std::env::args().any(|arg| matches!(arg.as_str(), "--film-cut" | "--film-theft")),
        theft: std::env::args().any(|arg| arg == "--film-theft"),
        prevention: std::env::args().any(|arg| arg == "--film-prevention"),
        ..default()
    })
    .add_systems(OnEnter(AppState::Loading), choose.after(super::profile))
    .add_systems(
        Update,
        stage
            .after(drive)
            .before(crate::live::garage::control)
            .before(photo::toggle)
            .before(GameSystemSet::TimeUpdate)
            .run_if(in_state(AppState::Playing)),
    )
    .add_systems(
        PostUpdate,
        prevention_shot
            .after(crate::live::observe::track)
            .before(crate::live::sync_camera)
            .run_if(in_state(AppState::Playing)),
    )
    .add_systems(Last, verify);
}

pub(super) fn choose(mut profile: ResMut<PlayerProfile>) {
    profile.character = Some(match std::env::var("KW_HERO").as_deref() {
        Ok("ant") => CharacterKind::Ant,
        Ok("mallard") => CharacterKind::Mallard,
        _ => CharacterKind::Raccoon,
    });
}

fn shot(orbit: &mut Orbit, eye: Vec3, point: Vec3) {
    let dir = eye - point;
    orbit.focus = point;
    orbit.yaw = dir.x.atan2(dir.z);
    orbit.pitch = (dir.y / dir.length()).asin();
    orbit.distance = dir.length();
}

// Stay in normal Follow through the escape. Finish with an inspection
// of the intact lead and the operator still on guard.
fn prevention_shot(
    trial: Res<Trial>,
    scene: Res<Scene>,
    sites: Res<MultiSiteManager>,
    mut mode: ResMut<ViewMode>,
    mut orbit: Single<&mut Orbit>,
) {
    if !trial.prevention || trial.phase != 3 || trial.t < 60 {
        return;
    }
    let base = equipment::mounting(&scene, sites.active_site().unwrap(), (8, 9));
    let t = trial.t;
    let (focus, offset) = if t < 107 {
        let u = (t - 60) as f32 / 47.;
        (
            vec3(0.426, 0.71, 0.042),
            vec3(1.48 + 0.36 * u, 0.22, 1.22 + 0.12 * u),
        )
    } else {
        let u = ((t - 107) as f32 / 53.).min(1.);
        (
            vec3(-0.30, 0.945, 0.23),
            vec3(1.21 + 0.46 * u, 0.42, 3.24 + 0.31 * u),
        )
    };
    let center = base.transform_point(focus);
    shot(&mut orbit, center + base.rotation * offset, center);
    mode.focus = Some(**orbit);
}

fn intruder(
    commands: &mut Commands,
    site: &SiteState,
    unit: Entity,
    x: i32,
    robber: bool,
    timer: f32,
) -> Entity {
    let pos = |x, y| SiteGrid::grid_to_world(x, y) + site.world_offset();
    let target = pos(x, 9);
    let start = pos(x + 2, 8);
    let mut actor = commands.spawn((
        Transform::from_translation(start.extend(15.)),
        BelongsToSite::new(site.id),
        Visibility::Inherited,
    ));
    if robber {
        actor.insert(Robber {
            target_charger: unit,
            phase: RobberPhase::WalkingToCharger,
            steal_timer: timer,
            move_target: target,
            name: "Copper Jack",
            variant: RobberVariant::Black,
            anim_timer: 0.,
            base_y: start.y,
        });
    } else {
        actor.insert((
            Hacker {
                target_site: site.id,
                target_pos: target,
                phase: HackerPhase::Infiltrating,
                attack_type: HackerAttackType::CableCut,
                hack_timer: timer,
                move_target: target,
                name: "Static",
                variant: HackerVariant::Purple,
                anim_timer: 0.,
                base_y: start.y,
            },
            HackerTarget(unit),
        ));
    }
    actor.id()
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn stage(
    run: Res<Run>,
    mut trial: ResMut<Trial>,
    mut commands: Commands,
    mut clock: ResMut<GameClock>,
    (mut build, mut game, mut ambient): (
        ResMut<BuildState>,
        ResMut<GameState>,
        ResMut<AmbientTrafficTimer>,
    ),
    mut sites: ResMut<MultiSiteManager>,
    mut units: Query<(Entity, &mut Charger)>,
    (actors, hosts, patrol, hero, contact, garage, tech, approach, profile): (
        Res<Actors>,
        Query<&Transform, With<Host>>,
        Res<Patrol>,
        Res<HeroAssignment>,
        Res<ServiceContact>,
        Res<crate::live::garage::Garage>,
        Res<TechnicianState>,
        Res<TechnicianApproach>,
        Res<PlayerProfile>,
    ),
    (mut pointer, projection): (ResMut<GamePointer>, WorldProjection),
    mut keys: ResMut<ButtonInput<KeyCode>>,
    (mut orbit, mut mode): (Single<&mut Orbit>, ResMut<ViewMode>),
    scene: Res<Scene>,
    mut selected: ResMut<SelectedChargerEntity>,
    mut buttons: Query<(
        &mut Interaction,
        Option<&Order>,
        Option<&RadialMenuButton>,
        Option<&Name>,
    )>,
    (hackers, mut robbers, leads, technicians): (
        Query<&Hacker>,
        Query<&mut Robber>,
        Res<Leads>,
        Query<(Entity, &Technician)>,
    ),
    mut faults: MessageWriter<kilowatt_tycoon::events::ChargerFaultEvent>,
) {
    if run.frame < PLAN.len() + 48 {
        return;
    }
    let Ok(at) = hosts.single() else { return };
    let site = sites.active_site_mut().unwrap();
    let id = |x| {
        units
            .iter()
            .find(|(_, c)| c.grid_position == Some((x, 9)))
            .unwrap()
            .0
    };
    let [a, b, c] = [id(4), id(6), id(8)];
    let target = |x, y| SiteGrid::grid_to_world(x, y) + site.world_offset();
    let pad = |x| equipment::mounting(&scene, site, (x, 9));
    let mut click = |p: Vec2, height: f32| {
        let view = projection.active().unwrap();
        pointer.screen_position = Some(view.screen(p.extend(0.), height).unwrap());
        pointer.just_pressed = true;
    };
    trial.t += 1;
    let t = trial.t;
    let phase = trial.phase;
    // Leaving the incident camera restores the original guard post. Keep
    // the number and broken lead of the quoted charger beside its price.
    if (phase == 3 && t >= 50 && !trial.cut_film && !trial.prevention)
        || (phase == 4 && t < 25)
        || (phase == 5 && (19..=44).contains(&t))
    {
        mode.focus = None;
        let base = pad(8);
        let center = base.transform_point(vec3(0.62, 0.98, 0.14));
        shot(
            &mut orbit,
            center + base.rotation * vec3(1.88, 0.87, 3.45),
            center,
        );
    }
    let press = |key, keys: &mut ButtonInput<KeyCode>| {
        keys.press(key);
    };
    for key in [
        KeyCode::Enter,
        KeyCode::KeyH,
        KeyCode::KeyF,
        KeyCode::KeyN,
        KeyCode::KeyO,
        KeyCode::KeyC,
        KeyCode::KeyG,
        KeyCode::Escape,
        KeyCode::F8,
    ] {
        keys.release(key);
    }
    match phase {
        0 => match t {
            1 => {
                selected.0 = None;
                game.first_technician_fault_injected = true;
                clock.game_time = 6.9 * 3600.;
                clock.total_game_time = clock.game_time;
                clock.set_speed(GameSpeed::Normal);
                ambient.timer.pause();
                site.demand_state.enabled = false;
                site.driver_schedule = DriverSchedule::default();
                build.start_day();
                mode.drawer = false;
            }
            6 => {
                // A previous placement has ended, leaving Build open.
                mode.drawer = true;
                press(KeyCode::KeyH, &mut keys);
            }
            10 => {
                assert!(patrol.choosing && !mode.drawer);
                trial.snap = Some("choose");
            }
            14 => click(target(3, 10), 0.),
            19 => {
                assert!(hero.target().is_none() && !patrol.choosing);
                trial.snap = Some("move");
            }
            21 => {
                let (mut i, ..) = buttons
                    .iter_mut()
                    .find(|(_, cmd, ..)| cmd == &Some(&Order::Move))
                    .expect("hero control");
                *i = Interaction::Pressed;
            }
            22 => {
                for (mut i, cmd, ..) in &mut buttons {
                    if cmd == Some(&Order::Move) {
                        *i = Interaction::None;
                    }
                }
            }
            25 => {
                assert!(patrol.choosing);
                click(target(4, 9), 1.);
            }
            30 => {
                assert!(
                    patrol.walking_to(a),
                    "map tap missed the charger, selected {:?}, choosing {}, pose {:?}, target {:?}",
                    selected.0,
                    patrol.choosing,
                    at.translation,
                    hero.target()
                );
                assert_eq!(hero.target(), None);
            }
            40 => {
                let (mut watch, ..) = buttons
                    .iter_mut()
                    .find(|(_, _, _, name)| {
                        name.is_some_and(|name| name.as_str() == "View operator")
                    })
                    .expect("walk status must offer View");
                *watch = Interaction::Pressed;
            }
            // The open lawn is a direct route. Complete both moving
            // portraits and leave photo mode before the hero reaches A.
            45 | 97 => press(KeyCode::F8, &mut keys),
            72 => {
                assert!(mode.photo.is_some() && patrol.walking_to(a));
                let p = at.translation + Vec3::Y * 0.94;
                let axis = (orbit.focus - orbit.eye()).normalize();
                assert!(
                    axis.dot((p - orbit.eye()).normalize()) > 0.97,
                    "visit camera lost the walking operator"
                );
                trial.snap = Some("stride");
            }
            75 => press(KeyCode::KeyC, &mut keys),
            94 => {
                assert_eq!(mode.portrait, Some(crate::live::host::Shot::Face));
                let face = at.transform_point(vec3(0., 1.62, 0.105));
                assert!(
                    orbit.focus.distance(face) < 0.035,
                    "moving close-up is {:.3} m from the operator's face",
                    orbit.focus.distance(face)
                );
                trial.snap = Some("on-patrol");
            }
            101 => {
                trial.stride_start = Some(at.translation);
                press(KeyCode::KeyG, &mut keys);
            }
            107 => {
                // G belongs to the garage guide. It must not interrupt patrol.
                assert!(mode.photo.is_none() && patrol.walking_to(a));
                assert!(at.translation.distance(trial.stride_start.unwrap()) > 0.05);
                trial.snap = Some("resume");
                press(KeyCode::KeyO, &mut keys);
            }
            _ if hero.guards(site.id, a) => {
                assert!(
                    t > 107 && mode.photo.is_none(),
                    "guard arrived during portrait"
                );
                assert!(at.translation.distance(pad(4).translation) < 1.45);
                trial.next();
            }
            _ => {}
        },
        1 => {
            let base = pad(4);
            let pt = base.transform_point(vec3(-0.39, 0.90, 0.25));
            if t < 24 {
                shot(
                    &mut orbit,
                    pt + base.rotation * vec3(-2.36, 1.04, -3.30),
                    pt,
                );
            }
            if t == 16 {
                trial.snap = Some("guard");
            }
            if t == 20 {
                trial.guarded = Some(intruder(&mut commands, site, a, 4, true, 2500.));
                trial.intruder = Some(intruder(&mut commands, site, b, 6, false, 540.));
            }
            if t == 24 {
                assert!(
                    robbers
                        .get(trial.guarded.unwrap())
                        .is_ok_and(|r| r.phase == RobberPhase::Fleeing)
                        || robbers.get(trial.guarded.unwrap()).is_err()
                );
                assert_eq!(units.get(a).unwrap().1.current_fault, None);
                assert!(!hero.guards(site.id, b));
                press(KeyCode::KeyF, &mut keys);
            }
            if t > 24 {
                let id = trial.intruder.unwrap();
                if actors.grinding.contains_key(&id) {
                    trial.contact += 1;
                    if trial.contact == 41 {
                        trial.snap = Some("intervene");
                    }
                    if trial.contact == 48 {
                        assert_eq!(mode.follow.target, Some(id));
                        assert!(hero.guards(site.id, a));
                        press(KeyCode::KeyH, &mut keys);
                    }
                }
                if patrol.walking_to(b) {
                    assert!(hero.target().is_none());
                }
                if hero.guards(site.id, b)
                    && hackers
                        .get(id)
                        .is_ok_and(|h| h.phase == HackerPhase::Fleeing)
                {
                    assert_eq!(units.get(b).unwrap().1.current_fault, None);
                    assert!(!leads.severed(b));
                    assert!(trial.contact >= 48);
                    if mode.follow.enabled {
                        press(KeyCode::Escape, &mut keys);
                    }
                    trial.next();
                }
            }
        }
        2 => {
            let t = trial.incident_tick();
            if t == 18 {
                let duration = if trial.prevention {
                    4500. // Upper end of the ordinary theft countdown.
                } else if trial.theft {
                    5.2 * clock.speed.multiplier()
                } else if trial.cut_film {
                    234.
                } else {
                    178.5
                };
                trial.intruder = Some(intruder(
                    &mut commands,
                    site,
                    c,
                    8,
                    trial.theft || trial.prevention,
                    duration,
                ));
                trial.contact = 0;
            }
            if t == 22 {
                // The first Escape can dismiss the intervention notice
                // while Follow still tracks the previous visitor. In that
                // case advance to the next subject instead of toggling off.
                let key = if mode.follow.enabled {
                    KeyCode::KeyN
                } else {
                    KeyCode::KeyF
                };
                press(key, &mut keys);
            }
            if t == 24 {
                assert_eq!(mode.follow.target, trial.intruder);
            }
            if trial.prevention && t == 34 {
                // Slow the whole simulation equally for both actors.
                film_rate(&mut commands, 0.25);
            }
            if trial.cut_film && t == 24 {
                press(KeyCode::F8, &mut keys);
            }
            if t > 22 {
                let id = trial.intruder.unwrap();
                if let Some(&p) = actors.grinding.get(&id) {
                    if trial.cut_film {
                        let seconds = if trial.theft {
                            robbers.get(id).unwrap().steal_timer / clock.speed.multiplier()
                        } else {
                            hackers.get(id).unwrap().hack_timer / clock.speed.hack_multiplier()
                        };
                        if seconds < 0.4 {
                            film_rate(&mut commands, (seconds - 0.16) / 0.24);
                        }
                    }
                    let frame = pad(8);
                    assert!(
                        p.distance(frame.transform_point(equipment::lead::cut_point(3))) < 0.035
                    );
                    trial.contact += 1;
                    if trial.prevention {
                        match trial.contact {
                            40 => {
                                assert_eq!(mode.follow.target, Some(id));
                                assert!(hero.guards(site.id, b));
                                press(KeyCode::KeyH, &mut keys);
                            }
                            68 => assert!(patrol.walking_to(c)),
                            _ => {}
                        }
                    }
                    trial.snap = match trial.contact {
                        8 => Some("approach"),
                        44 => Some("grinder"),
                        71 => Some("sparks"),
                        102 => Some("grind-close"),
                        _ => None,
                    };
                }
                if trial.prevention {
                    assert!(units.get(c).unwrap().1.current_fault.is_none());
                    if let Ok(mut thief) = robbers.get_mut(id)
                        && thief.phase == RobberPhase::Fleeing
                    {
                        assert!(hero.guards(site.id, c) && thief.steal_timer > 0.);
                        assert!(trial.contact > 68 && !leads.severed(c));
                        // Choose an exit down the clear aisle for the shot.
                        let map = crate::live::input::SiteProjection {
                            center: scene.center,
                        };
                        thief.move_target = map.world(pad(8).transform_point(vec3(40., 0., 14.)));
                        trial.next();
                    }
                    return;
                }
                let fault = if trial.theft {
                    FaultType::CableTheft
                } else {
                    FaultType::CableDamage
                };
                if units.get(c).unwrap().1.current_fault == Some(fault) {
                    if trial.theft {
                        // Pick the open aisle for the tracking shot. The
                        // simulation owns the success, pickup and run.
                        let mut thief = robbers.get_mut(id).unwrap();
                        assert_eq!(thief.phase, RobberPhase::Fleeing);
                        let map = crate::live::input::SiteProjection {
                            center: scene.center,
                        };
                        thief.move_target = map.world(pad(8).transform_point(vec3(21., 0., 40.)));
                        assert!(actors.loot.contains_key(&c));
                    }
                    assert!(trial.contact >= 65);
                    assert!(leads.severed(c) && !leads.severed(b));
                    trial.next();
                }
            }
        }
        3 => {
            if trial.prevention {
                assert!(hero.guards(site.id, c));
                assert!(units.get(c).unwrap().1.current_fault.is_none());
                assert!(!leads.severed(c) && !actors.loot.contains_key(&c));
                assert!(!actors.cuts.contains_key(&c));
                if t == 60 {
                    let runner = actors.exterior[&trial.intruder.unwrap()];
                    assert!(runner.translation.distance(pad(8).translation) > 2.);
                    mode.follow = default();
                    press(KeyCode::F8, &mut keys);
                    film_rate(&mut commands, 1.);
                }
                return;
            }
            if t == 10 {
                assert!(mode.follow.enabled && leads.severed(c));
                trial.snap = Some("break");
            }
            if trial.cut_film {
                if trial.theft {
                    let id = trial.intruder.unwrap();
                    let base = pad(8);
                    if (18..=36).contains(&t) {
                        film_rate(&mut commands, 0.38 * (t - 18) as f32 / 18.);
                    }
                    if (96..=126).contains(&t) {
                        film_rate(&mut commands, 0.38 + 0.62 * (t - 96) as f32 / 30.);
                    }
                    if t <= 171 {
                        let loot = actors.loot.get(&c).expect("successful thief has the lead");
                        assert_eq!(loot.carrier, id);
                        let take = loot.lead;
                        let [stub, loose] = leads.loose_ends(c).unwrap();
                        let at = actors.exterior[&id].translation;
                        if t == 45 {
                            assert!(
                                take.plug.translation.distance(base.transform_point(
                                    crate::live::charger::holster(3, 1.).translation
                                )) < 0.001
                            );
                        }
                        if t > 125 {
                            assert!(at.distance(take.plug.translation) < 1.6);
                            assert!(loose.distance(stub) > 1.5);
                            assert!(
                                loose.distance(base.rotation.inverse() * (at - base.translation))
                                    < 2.1
                            );
                        }
                        return;
                    }
                    mode.follow = default();
                    mode.focus = None;
                    let [stub, loose] = leads.loose_ends(c).expect("lead travels with thief");
                    assert!(stub.distance(loose) > 4.);
                    let (focus, offset) = if t <= 214 {
                        let u = (t - 172) as f32 / 42.;
                        (
                            stub + vec3(0., 0.009, 0.),
                            vec3(0.134 - u * 0.066, -0.154, -0.131),
                        )
                    } else {
                        let u = ((t - 215) as f32 / 51.).min(1.);
                        (
                            vec3(0.396, 1.015, 0.014),
                            vec3(1.018 + 0.714 * u, 0.182, 0.729 + 0.48 * u),
                        )
                    };
                    let center = base.transform_point(focus);
                    shot(&mut orbit, center + base.rotation * offset, center);
                    mode.focus = Some(**orbit);
                    return;
                }
                if (18..=36).contains(&t) {
                    film_rate(&mut commands, (t - 18) as f32 / 18.);
                }
                if t < 25 + EXTRA_DROP {
                    return;
                }
                let t = t - EXTRA_DROP;
                // Stay on the two physical ends after the actor leaves.
                // The detail shots use the live solver, including settling.
                mode.follow = default();
                mode.focus = None;
                let base = pad(8);
                let [stub, tail] = leads.loose_ends(c).expect("both halves still mounted");
                let (focus, offset) = if t < 75 {
                    let u = (t - 25) as f32 / 50.;
                    (vec3(0.54, 0.56, 0.13), vec3(1.72, 0.39, 1.22 - 0.53 * u))
                } else if t < 124 {
                    let u = (t - 75) as f32 / 49.;
                    (
                        stub + vec3(0., 0.009, 0.),
                        vec3(0.134 - u * 0.066, -0.154, -0.131),
                    )
                } else if t < 166 {
                    let u = (t - 124) as f32 / 42.;
                    (
                        tail + vec3(0., 0.019, 0.),
                        vec3(0.165, -0.069, 0.227 - u * 0.074),
                    )
                } else {
                    let u = ((t - 166) as f32 / 54.).min(1.);
                    (
                        vec3(0.36, 0.68, 0.12),
                        vec3(1.55 + 0.24 * u, 0.48, 1.94 + 0.38 * u),
                    )
                };
                let center = base.transform_point(focus);
                shot(&mut orbit, center + base.rotation * offset, center);
                // Keep the scripted lens while the manual photo controls
                // would otherwise clamp the eye to a three-metre orbit.
                mode.focus = Some(**orbit);
                return;
            }
            if t == 26 && mode.follow.enabled {
                press(KeyCode::Escape, &mut keys);
            }
            if t == 29 {
                press(KeyCode::F8, &mut keys);
            }
            if (30..=48).contains(&t) {
                mode.focus = None;
                let base = pad(8);
                let center = base.transform_point(vec3(0.57, 0.59, 0.18));
                shot(
                    &mut orbit,
                    center + base.rotation * vec3(2.68, 0.72, 1.35),
                    center,
                );
            }
            if t == 17 {
                trial.snap = Some("drop");
            }
            if t == 40 {
                trial.snap = Some("severed");
            }
            if t == 49 {
                press(KeyCode::F8, &mut keys);
            }
            if t == 55 {
                selected.0 = Some(c);
            }
            if t == 65 {
                assert!(leads.severed(c));
                trial.owed = HeroAssignment::quote(site, units.get(c).unwrap().1).unwrap();
                trial.snap = Some("quote");
            }
            // Leave the parts quote readable for a second and a half.
            if t == 102 {
                // The Send button stays live if the inspector and Build
                // are side by side. One press should close Build and send.
                mode.drawer = true;
                let (mut i, ..) = buttons
                    .iter_mut()
                    .find(|(_, cmd, ..)| cmd == &Some(&Order::Unit))
                    .expect("send from inspector");
                *i = Interaction::Pressed;
            }
            if t == 110 {
                let s = garage
                    .active
                    .as_ref()
                    .expect("manual repair from inspector");
                assert!(s.briefing && !mode.drawer && s.unit() == c);
                assert_eq!(s.work().next_price(), trial.owed);
                trial.snap = Some("service-order");
                trial.next();
            }
        }
        4 => {
            if let Some(s) = garage.active.as_ref() {
                let w = s.work();
                assert_eq!(s.unit(), c);
                assert!(!w.tech && hero.activity != HeroActivity::Repairing);
                if s.travelling() && t == 25 {
                    trial.snap = Some("en-route");
                }
                if w.verified && w.door && !w.shield_out && w.remaining <= 0. && !trial.prepared {
                    trial.prepared = true;
                    trial.snap = Some("repair");
                }
                if w.shield_out {
                    trial.worked += 1;
                    if trial.worked == 21 {
                        trial.snap = Some("repair-stroke");
                    }
                }
                if w.complete() {
                    assert!(w.tested() && w.exposures == 0 && w.parts == trial.owed);
                }
                if !s.tool_input(&mut keys)
                    && !s.travelling()
                    && w.remaining <= 0.
                    && t.is_multiple_of(5)
                {
                    press(KeyCode::Enter, &mut keys);
                }
            } else {
                assert!(trial.prepared && trial.worked > 36 && hero.guards(site.id, c));
                let unit = units.get(c).unwrap().1;
                assert!(unit.current_fault.is_none());
                assert_eq!(unit.last_hero_service, profile.character);
                assert!(!leads.severed(c));
                game.ledger.verify_cash(game.cash).unwrap();
                selected.0 = None;
                press(KeyCode::F8, &mut keys);
                trial.next();
            }
        }
        5 => {
            if t <= 17 {
                let base = pad(8);
                let center = base.transform_point(vec3(0.57, 0.59, 0.18));
                shot(
                    &mut orbit,
                    center + base.rotation * vec3(2.68, 0.72, 1.35),
                    center,
                );
                if t == 14 {
                    trial.snap = Some("repaired");
                }
            }
            if t == 18 {
                press(KeyCode::F8, &mut keys);
            }
            if t == 23 {
                let (_, mut unit) = units.get_mut(c).unwrap();
                unit.current_fault = Some(FaultType::GroundFault);
                unit.fault_discovered = true;
                unit.fault_is_detected = true;
                unit.fault_occurred_at = Some(clock.total_game_time);
                faults.write(kilowatt_tycoon::events::ChargerFaultEvent {
                    charger_entity: c,
                    charger_id: unit.id.clone(),
                    fault_type: FaultType::GroundFault,
                    auto_remediated: false,
                });
                selected.0 = Some(c);
            }
            if t == 33 {
                let (mut i, ..) = buttons
                    .iter_mut()
                    .find(|(_, _, b, _)| {
                        b.is_some_and(|cmd| cmd.action == RadialMenuAction::Dispatch)
                    })
                    .expect("tech control");
                *i = Interaction::Pressed;
            }
            if t == 44 {
                selected.0 = None;
            }
            if t > 44 {
                let base = pad(8);
                let center = base.transform_point(vec3(0.03, 1., 0.59));
                shot(
                    &mut orbit,
                    center + base.rotation * vec3(-1.46, 1.32, 3.87),
                    center,
                );
                assert_eq!(hero.activity, HeroActivity::Guarding);
                assert_ne!(contact.panel, Some(c));
                if tech.status() == TechStatus::Repairing && approach.0 != Some(c) {
                    trial.tech_frames += 1;
                    if trial.tech_frames == 4 {
                        let (e, _) = technicians
                            .iter()
                            .find(|(_, t)| t.target_charger == c)
                            .unwrap();
                        let staff = actors
                            .exterior
                            .get(&e)
                            .expect("visible technician")
                            .translation;
                        assert!(
                            staff.distance(base.translation) < 1.25,
                            "technician still crossing the bay"
                        );
                        assert!(
                            staff.distance(at.translation) > 1.,
                            "operator must leave the technician a clear work area"
                        );
                        let look = (at.rotation * Vec3::Z).xz();
                        assert!(look.dot((staff - at.translation).xz().normalize()) > 0.9);
                        trial.snap = Some("watching");
                    }
                } else if trial.tech_frames > 0 {
                    assert!(trial.tech_frames >= 4);
                    press(KeyCode::KeyH, &mut keys);
                    trial.next();
                }
            }
        }
        6 => {
            if t == 4 {
                assert!(patrol.choosing);
                press(KeyCode::Escape, &mut keys);
            }
            if t == 6 {
                assert!(!patrol.choosing && hero.guards(site.id, c));
            }
            if t == 8 {
                let (mut i, ..) = buttons
                    .iter_mut()
                    .find(|(_, cmd, ..)| cmd == &Some(&Order::Recall))
                    .expect("recall control");
                *i = Interaction::Pressed;
            }
            if t == 13 {
                assert!(hero.target().is_none());
                trial.next();
            }
        }
        _ => {}
    }
}

#[allow(clippy::too_many_arguments)]
fn verify(
    mut trial: ResMut<Trial>,
    state: Res<State<AppState>>,
    mut next: ResMut<NextState<AppState>>,
    profile: Res<PlayerProfile>,
    mut commands: Commands,
    mut film: ResMut<Recording>,
    mut exit: MessageWriter<AppExit>,
    hero: Res<HeroAssignment>,
    clock: Res<GameClock>,
    tech: Res<TechnicianState>,
    mode: Res<ViewMode>,
) {
    trial.elapsed += 1;
    if *state.get() == AppState::MainMenu {
        next.set(AppState::Loading);
    }
    assert!(
        trial.elapsed < 6200 && trial.t < if trial.phase == 4 { 3600 } else { 580 },
        "hero stalled {}:{} at {} hero {:?} tech {:?} follow {:?} day {:.2}",
        trial.phase,
        trial.t,
        trial.elapsed,
        hero.activity,
        tech.status(),
        mode.follow.target,
        clock.game_time / 3600.
    );
    if let Some(label) = trial.snap.take() {
        let name = std::env::var("KW_HERO").unwrap_or_else(|_| "doc".into());
        println!("At frame {} {label}", film.frames());
        if !film.active() {
            trial.shots += 1;
            commands
                .spawn(Screenshot::primary_window())
                .observe(super::save_still("hero", format!("{name}-{label}.png")))
                .observe(|_: On<ScreenshotCaptured>, mut report: ResMut<Trial>| {
                    report.saved += 1;
                });
        }
    }
    if trial.cut_film || trial.prevention {
        let end = if trial.prevention {
            160
        } else if trial.theft {
            266
        } else {
            220 + EXTRA_DROP
        };
        if (trial.phase == 2 && trial.incident_tick() >= 36) || (trial.phase == 3 && trial.t <= end)
        {
            film.frame(&mut commands);
        } else if trial.phase == 3 && trial.t > end && film.complete() {
            assert!(
                trial.contact >= 100 && film.frames() >= if trial.prevention { 300 } else { 350 }
            );
            println!(
                "Verified grinder contact and {} in {} frames.",
                if trial.prevention {
                    "H dispatch, arrival before the break, empty-handed escape and intact cable"
                } else if trial.theft {
                    "escape with the severed lead"
                } else {
                    "both settled cable ends"
                },
                film.frames()
            );
            exit.write(AppExit::Success);
        }
        return;
    }
    if film.active() && trial.phase < 7 && (trial.t > 0 || trial.phase > 0) {
        if trial.t == 1 {
            trial.phase_start = film.frames();
            println!("Phase {} starts frame {}", trial.phase, trial.phase_start);
        }
        film.frame(&mut commands);
    }
    if trial.phase == 7 && trial.saved == trial.shots && film.complete() {
        assert!(trial.tech_frames > 0 && trial.contact >= 65 && trial.owed > 0.);
        println!(
            "Verified {:?}, ground orders, charger guard, blocked theft, interrupted hacker, grinder contact, severed cable, ${:.2} solo repair, restored jacket, technician dispatch and recall.",
            profile.character, trial.owed
        );
        exit.write(AppExit::Success);
    }
}

// The French short shares the real station setup and native frame recorder,
// but has its own cast blocking and never creates a game incident.
#[allow(clippy::too_many_arguments)]
fn set_location(
    run: Res<Run>,
    mut take: ResMut<crate::live::people::work_order::Take>,
    mut clock: ResMut<GameClock>,
    mut build: ResMut<BuildState>,
    mut game: ResMut<GameState>,
    mut ambient: ResMut<AmbientTrafficTimer>,
    mut sites: ResMut<MultiSiteManager>,
    scene: Res<Scene>,
    mut mode: ResMut<ViewMode>,
    mut selected: ResMut<SelectedChargerEntity>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
) {
    if run.frame < PLAN.len() + 48 {
        return;
    }
    let site = sites.active_site_mut().unwrap();
    if take.tick == 0 {
        take.base = equipment::mounting(&scene, site, (8, 9));
        selected.0 = None;
        game.first_technician_fault_injected = true;
        clock.set_speed(GameSpeed::Normal);
        ambient.timer.pause();
        site.demand_state.enabled = false;
        site.driver_schedule = DriverSchedule::default();
        build.start_day();
        mode.drawer = false;
    }
    clock.game_time = 12.5 * 3600.;
    clock.total_game_time = clock.game_time;
    take.tick += 1;
    if take.tick == 8 {
        keys.press(KeyCode::F8);
    }
    if take.tick == 9 {
        keys.release(KeyCode::F8);
    }
}

fn export_short(
    take: Res<crate::live::people::work_order::Take>,
    state: Res<State<AppState>>,
    mut next: ResMut<NextState<AppState>>,
    mut commands: Commands,
    mut film: ResMut<Recording>,
    mut exit: MessageWriter<AppExit>,
) {
    if *state.get() == AppState::MainMenu {
        next.set(AppState::Loading);
    }
    if let Some(index) = take.tick.checked_sub(45) {
        if index < 450 {
            if index % 60 == 0 {
                println!("Work order frame {index}");
            }
            film.frame(&mut commands);
        } else if film.complete() {
            assert_eq!(film.frames(), 450);
            println!("Verified 450 frames of the work order short.");
            exit.write(AppExit::Success);
        }
    }
}
