//! Trigger known events in a disposable station. The ordinary game handles
//! arrivals, effects, escape, equipment failure, dispatch and cleanup.
use super::super::{
    Orbit, Scene, ViewMode, people::Actors, photo, terrain::Housing, traffic::Poses,
};
use super::{PLAN, Run, drive, record::Recording};
use bevy::{prelude::*, render::view::screenshot::Screenshot, time::TimeUpdateStrategy};
use kilowatt_tycoon::{
    components::*,
    helpers::{GamePointer, WorldProjection},
    resources::*,
    states::AppState,
    systems::{
        AmbientTrafficTimer, GameSystemSet,
        power::{EmergencyFiretruck, FiretruckPhase},
    },
    ui::{NoticeHistory, NoticeKind},
};
use std::time::Duration;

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
    penalties_before: f32,
    spraying: usize,
    returned: bool,
    aftermath: usize,
    disconnected_kva: Option<f32>,
    replacement: Option<((i32, i32), f32)>,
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
    .add_systems(Last, (verify, verify_supply));
}

#[allow(clippy::too_many_arguments)]
fn verify_supply(
    test: Res<Events>,
    sites: Res<MultiSiteManager>,
    banks: Query<&Transformer>,
    signals: Query<(&Name, &Visibility)>,
    dark: Query<&MeshMaterial3d<StandardMaterial>, With<crate::live::lighting::DarkFixture>>,
    materials: Res<Assets<StandardMaterial>>,
    masts: Query<&SpotLight, With<crate::live::lighting::AreaLight>>,
    work: Query<&crate::live::lighting::WorkLight>,
) {
    if test.frame < 180 {
        return;
    }
    let off = test.replacement.is_some()
        || banks.iter().any(|bank| bank.on_fire || bank.destroyed)
        || test.disconnected_kva.is_some();
    let site = sites.active_site().unwrap();
    assert_eq!(site.supply.energized(), !off);
    assert_eq!(site.voltage_state.current_voltage_pct == 0., off);
    let mut bays = 0;
    for (name, visibility) in &signals {
        if name.as_str() == "Bay signals" {
            bays += 1;
            assert_eq!(*visibility == Visibility::Hidden, off);
        }
    }
    assert!(bays > 0 && !masts.is_empty());
    assert_eq!(dark.is_empty(), !off);
    if off {
        assert!(work.is_empty());
        assert!(masts.iter().all(|lamp| lamp.intensity == 0.));
        assert!(
            dark.iter()
                .all(|h| materials.get(&h.0).unwrap().emissive == LinearRgba::BLACK)
        );
    } else if test.aftermath > 105 {
        assert!(!work.is_empty());
        assert!(masts.iter().all(|lamp| lamp.intensity > 0.));
    }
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
    mut banks: Query<&mut Transformer>,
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
    if let Some(((x, y), kva)) = test.replacement {
        assert!(banks.is_empty() && !site.supply.energized());
        if test.aftermath == 109 {
            site.grid.place_transformer(x, y, kva).unwrap();
            test.replacement = None;
        }
        return;
    }
    let mut power = banks.single_mut().unwrap();
    if test.aftermath > 0 {
        let (x, y) = power.grid_pos;
        let center = SiteGrid::multi_tile_center(x, y, StructureSize::TwoByTwo);
        orbit.focus = scene.map(site.world_offset() + center) + Vec3::Y * 1.6;
        orbit.pitch = 0.46;
        orbit.distance = 15.;
        if test.aftermath == 92 {
            clock.game_time = 20. * 3600.;
        }
        if (92..114).contains(&test.aftermath) {
            orbit.distance = 44.;
            orbit.pitch = 0.64;
            orbit.focus = Vec3::ZERO;
        }
        if test.aftermath == 104 {
            // Leave the pad empty for several live updates before rebuilding.
            test.replacement = Some((power.grid_pos, power.rating_kva));
            site.grid.sell(x, y).unwrap();
        }
        // Disconnect the utility with healthy equipment and no meter ticks.
        if test.aftermath == 119 {
            assert!(!power.destroyed && !power.on_fire && site.supply.energized());
            clock.pause();
            test.disconnected_kva = Some(std::mem::take(&mut site.grid_capacity_kva));
        } else if test.aftermath == 123 {
            assert!(clock.is_paused() && !site.supply.energized());
            site.grid_capacity_kva = test.disconnected_kva.take().unwrap();
        } else if test.aftermath == 125 {
            assert!(clock.is_paused() && site.supply.energized());
            clock.resume();
        }
        return;
    }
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
            test.penalties_before = game.ledger.daily_totals(game.ledger.current_date).penalties;
            power.current_temp_c = 110.;
            power.overload_seconds = Transformer::FIRE_IGNITION_OVERLOAD_SECONDS - 0.1;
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
    (sites, game, notices): (Res<MultiSiteManager>, Res<GameState>, Query<&NoticeHistory>),
    actors: Res<Actors>,
    leads: Res<crate::live::equipment::lead::Leads>,
    bodies: Res<Poses>,
    mode: Res<ViewMode>,
    chargers: Query<&Charger>,
    thieves: Query<&Robber>,
    hackers: Query<&Hacker>,
    engines: Query<(Entity, &EmergencyFiretruck)>,
    (transformers, models): (Query<&Transformer>, Query<&Housing>),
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
        commands
            .spawn(Screenshot::primary_window())
            .observe(super::save_still("", format!("{label}.png")));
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
        if test.engine.is_none() {
            assert_eq!(truck.phase, FiretruckPhase::Responding);
            assert!(transformers.get(truck.transformer_entity).unwrap().on_fire);
            test.engine = Some(id);
        }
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
        test.aftermath += 1;
        if test.replacement.is_some() {
            assert!(models.is_empty() && transformers.is_empty());
            assert!(!sites.active_site().unwrap().supply.energized());
            if test.aftermath == 108 {
                snap("site-wreck-removed");
            }
            return;
        }
        let model = models.single().unwrap();
        let unit = transformers.get(model.unit).unwrap();
        assert_eq!(model.destroyed, unit.destroyed);
        assert!(!unit.on_fire);
        if test.aftermath <= 104 {
            assert!(model.destroyed);
            if test.aftermath == 101 {
                snap("site-blackout");
            }
            if test.aftermath == 90 {
                snap("transformer-burned");
            }
            return;
        }
        assert!(!model.destroyed);
        if test.aftermath == 113 {
            snap("site-restored");
        }
        if test.aftermath == 117 {
            snap("transformer-replaced");
        }
        if test.aftermath < 127 {
            return;
        }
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
        let penalties = game.ledger.daily_totals(game.ledger.current_date).penalties;
        assert_eq!(penalties - test.penalties_before, 5_000.);
        let mut fires = notices
            .single()
            .unwrap()
            .recent()
            .iter()
            .filter(|n| n.kind == NoticeKind::Fire);
        assert!(fires.next().unwrap().detail.contains("$5,000"));
        assert!(fires.next().is_none());
        println!(
            "Verified theft, price event, tracked intruder, both escapes, overload, $5,000 fire fine, suppression, fire engine return, burned housing, continued blackout after wreck removal, restoration after replacement and independent loss of utility service while paused."
        );
        exit.write(AppExit::Success);
    }
}
