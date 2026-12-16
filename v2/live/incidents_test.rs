//! Trigger known events in a disposable station. The ordinary game handles
//! arrivals, effects, escape, equipment failure, dispatch and cleanup.
use super::super::{Orbit, Scene, ViewMode, people::Actors, photo, traffic::Poses};
use super::{PLAN, Run, drive, record::Recording};
use bevy::{
    prelude::*,
    render::view::screenshot::{Screenshot, save_to_disk},
    time::TimeUpdateStrategy,
};
use kilowatt_tycoon::{
    components::*,
    helpers::{GamePointer, WorldProjection},
    resources::*,
    states::AppState,
    systems::{
        AmbientTrafficTimer, GameSystemSet,
        power::{EmergencyFiretruck, FiretruckPhase},
    },
};
use std::{path::PathBuf, time::Duration};

#[derive(Resource, Default)]
struct Events {
    frame: usize,
    elapsed: usize,
    thief: Option<Entity>,
    hacker: Option<Entity>,
    stolen_from: Option<Entity>,
    engine: Option<Entity>,
    working: [bool; 2],
    escaping: [bool; 2],
    slashed: bool,
    carried: bool,
    spraying: usize,
    returned: bool,
}

pub(super) fn install(app: &mut App) {
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
        1. / 30.,
    )))
    .init_resource::<Events>()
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

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn stage(
    run: Res<Run>,
    mut test: ResMut<Events>,
    mut commands: Commands,
    mut clock: ResMut<GameClock>,
    (mut build, mut selected, mut game, mut ambient): (
        ResMut<BuildState>,
        ResMut<SelectedChargerEntity>,
        ResMut<GameState>,
        ResMut<AmbientTrafficTimer>,
    ),
    mut sites: ResMut<MultiSiteManager>,
    chargers: Query<(Entity, &Charger)>,
    mut power: Single<&mut Transformer>,
    actors: Res<Actors>,
    mut pointer: ResMut<GamePointer>,
    projection: WorldProjection,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut orbit: Single<&mut Orbit>,
    scene: Res<Scene>,
) {
    if run.frame < PLAN.len() + 46 {
        return;
    }
    test.frame += 1;
    let site = sites.active_site_mut().unwrap();
    let pos = |x, y| SiteGrid::grid_to_world(x, y) + site.world_offset();
    let base = |p: Vec2| {
        (
            Transform::from_translation(p.extend(15.)),
            BelongsToSite::new(site.id),
            Visibility::Inherited,
        )
    };
    match test.frame {
        1 => {
            let charger = chargers
                .iter()
                .find(|(_, c)| c.grid_position == Some((4, 9)))
                .unwrap()
                .0;
            let start = pos(0, 9);
            test.stolen_from = Some(charger);
            test.thief = Some(
                commands
                    .spawn((
                        base(start),
                        Robber {
                            target_charger: charger,
                            phase: RobberPhase::WalkingToCharger,
                            steal_timer: 2550.,
                            move_target: pos(4, 9),
                            name: "Copper Jack",
                            variant: RobberVariant::Black,
                            anim_timer: 0.,
                            base_y: start.y,
                        },
                    ))
                    .id(),
            );
            let start = pos(15, 5);
            test.hacker = Some(
                commands
                    .spawn((
                        base(start),
                        Hacker {
                            target_site: site.id,
                            target_pos: pos(10, 5),
                            phase: HackerPhase::Infiltrating,
                            attack_type: HackerAttackType::PriceSlash,
                            hack_timer: 2300.,
                            move_target: pos(10, 5),
                            name: "Zero Cool",
                            variant: HackerVariant::Green,
                            anim_timer: 0.,
                            base_y: start.y,
                        },
                    ))
                    .id(),
            );
            selected.0 = None;
            game.first_technician_fault_injected = true;
            clock.game_time = 9.25 * 3600.;
            clock.total_game_time = clock.game_time;
            clock.set_speed(GameSpeed::Normal);
            ambient.timer.pause();
            site.demand_state.enabled = false;
            site.driver_schedule = DriverSchedule::default();
            build.start_day();
        }
        10 => {
            let p = actors.exterior[&test.hacker.unwrap()].translation;
            let view = projection.active().unwrap();
            pointer.screen_position = view.screen(view.site.unwrap().world(p).extend(0.), 1.1);
            pointer.just_pressed = true;
        }
        78 => keys.press(KeyCode::Escape),
        79 => keys.release(KeyCode::Escape),
        185 => {
            power.current_temp_c = 110.;
            power.overload_seconds = 30.5;
            keys.press(KeyCode::F8);
        }
        186 => {
            keys.release(KeyCode::F8);
            let (x, y) = power.grid_pos;
            let target =
                SiteGrid::multi_tile_center(x, y, StructureSize::TwoByTwo) + site.world_offset();
            orbit.focus = scene.map(target) + vec3(1.8, 1.76, 0.);
            orbit.pitch = 0.30;
            orbit.yaw = 0.62;
            orbit.distance = 21.;
        }
        _ => {}
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn verify(
    mut test: ResMut<Events>,
    mut commands: Commands,
    state: Res<State<AppState>>,
    mut next: ResMut<NextState<AppState>>,
    sites: Res<MultiSiteManager>,
    actors: Res<Actors>,
    leads: Res<crate::live::equipment::lead::Leads>,
    bodies: Res<Poses>,
    mode: Res<ViewMode>,
    chargers: Query<&Charger>,
    thieves: Query<&Robber>,
    hackers: Query<&Hacker>,
    engines: Query<(Entity, &EmergencyFiretruck)>,
    transformers: Query<&Transformer>,
    mut exit: MessageWriter<AppExit>,
    mut recording: ResMut<Recording>,
) {
    test.elapsed += 1;
    assert!(
        test.elapsed < 1300 && test.frame < 920,
        "incident test timeout at {}",
        test.frame
    );
    if *state.get() == AppState::MainMenu {
        next.set(AppState::Loading);
    }
    if test.frame < 5 {
        return;
    }
    if recording.active()
        && ((14..=76).contains(&test.frame)
            || (test.frame > 194 && test.spraying < 115 && !test.returned))
    {
        recording.frame(&mut commands);
    }
    let mut snap = |label: &str| {
        if recording.active() {
            return;
        }
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("v2/captures");
        std::fs::create_dir_all(&dir).unwrap();
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(dir.join(format!("{label}.png"))));
    };
    let (thief, hacker) = (test.thief.unwrap(), test.hacker.unwrap());
    if let Ok(r) = thieves.get(thief) {
        assert!(actors.exterior.contains_key(&thief));
        test.working[0] |= r.phase == RobberPhase::Stealing;
        test.escaping[0] |= r.phase == RobberPhase::Fleeing;
        if let Some(load) = actors.loot.get(&r.target_charger) {
            assert_eq!(r.phase, RobberPhase::Fleeing);
            assert_eq!(load.carrier, thief);
            let [stub, tail] = leads
                .loose_ends(r.target_charger)
                .expect("two separate cut faces");
            if load.elapsed > StolenCable::PICKUP {
                assert!(
                    actors.exterior[&thief]
                        .translation
                        .distance(load.lead.plug.translation)
                        < 1.65
                );
                test.carried |= stub.distance(tail) > 2.;
            }
        }
    }
    if let Ok(h) = hackers.get(hacker) {
        assert!(actors.exterior.contains_key(&hacker));
        test.working[1] |= h.phase == HackerPhase::Hacking;
        test.escaping[1] |= h.phase == HackerPhase::Fleeing;
    }
    test.slashed |= sites
        .active_site()
        .unwrap()
        .service_strategy
        .pricing
        .hacker_price_override
        .is_some();
    match test.frame {
        65 => {
            assert_eq!(mode.follow.target, Some(hacker));
            assert!(mode.follow.person && test.working == [true, true]);
            snap("incident");
        }
        183 => {
            assert_eq!(test.escaping, [true, true]);
            assert!(test.slashed);
            let fault = chargers
                .get(test.stolen_from.unwrap())
                .unwrap()
                .current_fault;
            assert_eq!(fault, Some(FaultType::CableTheft));
        }
        _ => {}
    }
    if let Ok((id, truck)) = engines.single() {
        test.engine.get_or_insert(id);
        assert_eq!(test.engine, Some(id));
        assert!(bodies.body.contains_key(&id));
        assert!(actors.cabin.contains_key(&id));
        match truck.phase {
            FiretruckPhase::Responding => {}
            FiretruckPhase::Spraying => {
                test.spraying += 1;
                if test.spraying == 58 {
                    snap("response-live");
                }
            }
            FiretruckPhase::Returning => test.returned = true,
        }
    } else if test.returned && recording.complete() && thieves.get(thief).is_err() {
        // A loaded runner can have further to travel than the engine.
        // Wait for both arrivals before checking the abandoned rack.
        let unit = test.stolen_from.unwrap();
        assert!(test.carried && !actors.loot.contains_key(&unit));
        assert!(leads.severed(unit) && leads.loose_ends(unit).is_none());
        let id = test.engine.unwrap();
        assert!(test.spraying > 50);
        assert!(!bodies.body.contains_key(&id) && !actors.cabin.contains_key(&id));
        assert!(thieves.is_empty() && hackers.is_empty());
        assert!(!actors.exterior.contains_key(&thief) && !actors.exterior.contains_key(&hacker));
        let grid = transformers.single().unwrap();
        assert!(grid.destroyed && !grid.on_fire);
        println!(
            "Verified active theft, price event, tracked intruder, both escapes, overload, suppression, fire engine return and scene cleanup."
        );
        exit.write(AppExit::Success);
    }
}
