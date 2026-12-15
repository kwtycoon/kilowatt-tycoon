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
    render::view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk},
    time::TimeUpdateStrategy,
};
use kilowatt_tycoon::{
    components::*,
    helpers::{GamePointer, WorldProjection},
    resources::*,
    states::AppState,
    systems::{AmbientTrafficTimer, GameSystemSet},
    ui::{RadialMenuAction, RadialMenuButton},
};
use std::{path::PathBuf, time::Duration};

#[derive(Resource, Default)]
struct Trial {
    elapsed: u32,
    phase: u32,
    t: u32,
    guarded: Option<Entity>,
    intruder: Option<Entity>,
    contact: usize,
    worked: usize,
    preparing: usize,
    assisted: usize,
    owed: f32,
    shots: u32,
    saved: u32,
    snap: Option<&'static str>,
    phase_start: usize,
    group_stop: Option<Vec3>,
}

impl Trial {
    fn next(&mut self) {
        self.phase += 1;
        self.t = 0;
        println!("Hero stage {} at tick {}", self.phase, self.elapsed);
    }
}

pub(super) fn install(app: &mut App) {
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
        1. / 30.,
    )))
    .init_resource::<Trial>()
    .add_systems(OnEnter(AppState::Loading), choose.after(super::profile))
    .add_systems(
        Update,
        stage
            .after(drive)
            .before(photo::toggle)
            .before(GameSystemSet::TimeUpdate)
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
    (actors, hosts, patrol, hero, contact, notices): (
        Res<Actors>,
        Query<&Transform, With<Host>>,
        Res<Patrol>,
        Res<HeroAssignment>,
        Res<ServiceContact>,
        Query<&kilowatt_tycoon::ui::fire_toasts::CableCutNotice>,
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
    (hackers, robbers, leads, technicians): (
        Query<&Hacker>,
        Query<&Robber>,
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
    if (phase == 3 && t >= 50) || (phase == 4 && t < 25) || (phase == 5 && (19..=44).contains(&t)) {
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
        KeyCode::KeyH,
        KeyCode::KeyF,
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
                        name.is_some_and(|name| name.as_str() == "Watch operator")
                    })
                    .expect("walk status must offer Watch");
                *watch = Interaction::Pressed;
            }
            68 | 120 => press(KeyCode::F8, &mut keys),
            95 => {
                assert!(mode.photo.is_some() && patrol.walking_to(a));
                let p = at.translation + Vec3::Y * 0.94;
                let axis = (orbit.focus - orbit.eye()).normalize();
                assert!(
                    axis.dot((p - orbit.eye()).normalize()) > 0.97,
                    "visit camera lost the walking operator"
                );
                trial.snap = Some("stride");
            }
            98 => press(KeyCode::KeyC, &mut keys),
            117 => {
                assert_eq!(mode.portrait, Some(crate::live::host::Shot::Face));
                let face = at.transform_point(vec3(0., 1.62, 0.105));
                assert!(
                    orbit.focus.distance(face) < 0.035,
                    "moving close-up is {:.3} m from the operator's face",
                    orbit.focus.distance(face)
                );
                trial.snap = Some("on-patrol");
            }
            124 => {
                trial.group_stop = Some(at.translation);
                press(KeyCode::KeyG, &mut keys);
            }
            149 => {
                assert!(mode.group_photo && patrol.walking_to(a));
                assert_eq!(trial.group_stop, Some(at.translation));
                trial.snap = Some("group");
            }
            151 => press(KeyCode::KeyG, &mut keys),
            156 => {
                assert!(
                    !mode.group_photo && at.translation.distance(trial.group_stop.unwrap()) > 0.05
                );
                press(KeyCode::KeyO, &mut keys);
            }
            _ if hero.guards(site.id, a) => {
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
            if t == 18 {
                trial.intruder = Some(intruder(&mut commands, site, c, 8, false, 178.5));
                trial.contact = 0;
            }
            if t == 22 {
                press(KeyCode::KeyF, &mut keys);
            }
            if t > 22 {
                let id = trial.intruder.unwrap();
                if let Some(&p) = actors.grinding.get(&id) {
                    let frame = pad(8);
                    assert!(
                        p.distance(frame.transform_point(equipment::lead::cut_point(3))) < 0.035
                    );
                    trial.contact += 1;
                    trial.snap = match trial.contact {
                        8 => Some("approach"),
                        44 => Some("grinder"),
                        71 => Some("sparks"),
                        102 => Some("grind-close"),
                        _ => None,
                    };
                }
                if units.get(c).unwrap().1.current_fault == Some(FaultType::CableDamage) {
                    assert!(trial.contact >= 65);
                    assert!(leads.severed(c) && !leads.severed(b));
                    trial.next();
                }
            }
        }
        3 => {
            if t == 10 {
                assert!(mode.follow.enabled && leads.severed(c));
                trial.snap = Some("break");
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
                assert!(patrol.walking_to(c) && !mode.drawer);
                trial.snap = Some("en-route");
            }
            if t == 115 {
                selected.0 = None;
            }
            if hero.activity == HeroActivity::Preparing {
                trial.preparing += 1;
                assert_eq!(hero.progress(), 0.);
                assert!(leads.severed(c));
                if trial.preparing == 7 {
                    trial.snap = Some("tester");
                }
            }
            if hero.activity == HeroActivity::Repairing {
                assert!(hero.guards(site.id, c));
                assert!(trial.preparing > 0);
                assert_eq!(contact.panel, Some(c));
                assert_eq!(hero.cost, trial.owed);
                trial.next();
            }
        }
        4 => {
            if t == 3 {
                selected.0 = Some(c);
            }
            if t == 14 {
                trial.snap = Some("progress");
            }
            if t == 19 {
                selected.0 = None;
            }
            if (22..=43).contains(&t) {
                let base = pad(8);
                let center = base.transform_point(vec3(0., 0.55, 0.63));
                shot(
                    &mut orbit,
                    center + base.rotation * vec3(-3.65, 8.5, 10.4),
                    center,
                );
                if t == 36 {
                    trial.snap = Some("repair-map");
                }
            }
            if t == 44 {
                press(KeyCode::F8, &mut keys);
            }
            if t >= 45 {
                mode.focus = None;
                let base = pad(8);
                let center = base.transform_point(vec3(-0.20, 0.99, 0.38));
                shot(
                    &mut orbit,
                    center + base.rotation * vec3(-3.10, 0.76, 0.52),
                    center,
                );
            }
            if t == 56 {
                trial.snap = Some("repair");
            }
            if t == 74 {
                trial.snap = Some("repair-stroke");
            }
            if t >= 80 {
                let base = pad(8);
                let center = base.transform_point(vec3(0.04, 1.22, 0.39));
                shot(
                    &mut orbit,
                    center + base.rotation * vec3(0.51, 0.29, 0.96),
                    center,
                );
                if t == 91 {
                    trial.snap = Some("reader");
                }
            }
            if hero.activity == HeroActivity::Repairing {
                assert_eq!(contact.panel, Some(c));
                assert!(!notices.iter().any(|notice| notice.0 == c));
                assert!(leads.severed(c));
                trial.worked += 1;
            } else {
                assert!(trial.worked > 36 && hero.guards(site.id, c));
                assert!(units.get(c).unwrap().1.current_fault.is_none());
                assert!(!leads.severed(c));
                game.ledger.verify_cash(game.cash).unwrap();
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
                if hero.activity == HeroActivity::Assisting {
                    assert_eq!(contact.panel, Some(c));
                    assert!(hero.progress() > 0.);
                    trial.assisted += 1;
                    if trial.assisted == 4 {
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
                            staff.distance(at.translation) > 0.51,
                            "operator and technician overlap"
                        );
                        trial.snap = Some("assist");
                    }
                } else if trial.assisted > 0 {
                    assert!(trial.assisted >= 4);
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
        trial.elapsed < 2600 && trial.t < 580,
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
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("v2/captures/hero");
        std::fs::create_dir_all(&dir).unwrap();
        println!("At frame {} {label}", film.frames());
        if !film.active() {
            trial.shots += 1;
            commands
                .spawn(Screenshot::primary_window())
                .observe(save_to_disk(dir.join(format!("{name}-{label}.png"))))
                .observe(|_: On<ScreenshotCaptured>, mut report: ResMut<Trial>| {
                    report.saved += 1;
                });
        }
    }
    if film.active() && trial.phase < 7 && (trial.t > 0 || trial.phase > 0) {
        if trial.t == 1 {
            trial.phase_start = film.frames();
            println!("Phase {} starts frame {}", trial.phase, trial.phase_start);
        }
        film.frame(&mut commands);
    }
    if trial.phase == 7 && trial.saved == trial.shots && film.complete() {
        assert!(trial.assisted > 0 && trial.contact >= 65 && trial.owed > 0.);
        println!(
            "Verified {:?}, ground orders, charger guard, blocked theft, interrupted hacker, grinder contact, severed cable, ${:.2} solo repair, restored jacket, technician assistance and recall.",
            profile.character, trial.owed
        );
        exit.write(AppExit::Success);
    }
}
