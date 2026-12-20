use super::*;
use crate::{
    components::{ConnectorOperation, DriverState, PlugPhase},
    states::day_end::{interactions::on_exit_day_end, report::prepare_day_end_report},
    systems::{
        AmbientTrafficTimer, PhysicalConnections, TransformerSyncRevision,
        northstar_movement::queue_test::{load_site, station_app},
        release_connector, sync_chargers_with_grid, sync_transformers_with_grid,
    },
};
use chrono::Days;
use std::collections::HashSet;

fn week(offset: u64) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 12, 14).unwrap() + Days::new(offset * 7)
}

#[test]
fn practice_replays_the_original_manifest_across_new_year() {
    let mut stations = HashSet::new();
    for i in 0..SiteArchetype::all_variants().len() as u64 {
        let current = Challenge::for_date(week(i), WeeklyChoice::Current);
        let sunday = Challenge::for_date(week(i) + Days::new(6), WeeklyChoice::Current);
        assert_eq!(sunday, current);
        assert!(stations.insert(current.archetype));
        assert!(current.title.chars().count() <= 42);
        assert!(current.description.chars().count() <= 150);
        assert!(current.week.chars().count() <= 30);
        let practice = Challenge::for_date(week(i + 4), WeeklyChoice::Practice(4));
        assert_eq!(practice.monday, current.monday);
        assert_eq!(practice.operator, current.operator);
        assert_eq!(practice.starting_cash, current.starting_cash);
        let mut ids = HashSet::new();
        let mut cars = HashSet::new();
        for day in 1..=DAYS {
            let (schedule, manifest) = current.schedule(day);
            let (replay, _) = practice.schedule(day);
            assert_eq!(
                serde_json::to_string(&schedule).unwrap(),
                serde_json::to_string(&replay).unwrap()
            );
            assert_eq!(
                current.forecast(day).weather,
                practice.forecast(day).weather
            );
            assert_eq!(manifest.len(), schedule.drivers.len());
            for (customer, visit) in schedule.drivers.into_iter().zip(manifest) {
                assert_eq!(customer.id, visit.id);
                assert!(ids.insert(customer.id));
                assert!(cars.insert(customer.evcc_id.unwrap()));
            }
        }
        assert_eq!(ids.len() as u32, current.target);
    }
}

#[test]
fn a_departure_counts_once_only_when_paid_in_full_by_the_cutoff() {
    let challenge = Challenge::for_date(week(0), WeeklyChoice::Current);
    let (schedule, mut departures) = challenge.schedule(1);
    let customer = &schedule.drivers[0];
    let visit = &mut departures[0];
    let kwh = customer.charge_needed_kwh;
    let deadline = WAVES[0].cutoff();
    assert!(!visit.accept(customer.arrival_time - 1., kwh));
    assert!(!visit.accept(deadline + 1., kwh));
    assert!(!visit.accept(deadline, kwh - 0.1));
    assert!(!visit.accept(deadline, f32::NAN));
    assert!(visit.due(&WAVES[0]));
    assert!(visit.accept(deadline, kwh));
    assert!(!visit.due(&WAVES[0]));
    assert!(!visit.accept(deadline, kwh));
}

#[test]
fn returning_from_pause_cannot_replay_an_arrival_or_change_conditions() {
    let challenge = Challenge::for_date(week(1), WeeklyChoice::Practice(1));
    let mut site = load_site(challenge.archetype);
    let mut environment = EnvironmentState::default();
    let mut carbon = CarbonCreditMarket::default();
    let mut run = Run::new(challenge, site.id);
    run.open(1, &mut site, &mut environment, &mut carbon);
    assert_eq!(run.next_deadline(), "1 boat + 1 RV by 9 AM");
    let current = environment.weather;
    environment.roll_weather_change(DAY_LENGTH_SECONDS);
    environment.roll_news_event(DAY_LENGTH_SECONDS);
    assert_eq!(environment.weather, current);
    assert!(environment.active_news.is_none());
    assert_eq!(environment.last_news_change, DAY_LENGTH_SECONDS);
    site.driver_schedule.next_driver_index = 2;
    let energy = site.driver_schedule.drivers[0].charge_needed_kwh;
    assert!(run.departures[0].accept(WAVES[0].cutoff(), energy));
    run.open(1, &mut site, &mut environment, &mut carbon);
    assert_eq!(site.driver_schedule.next_driver_index, 2);
    assert_eq!(run.next_deadline(), "1 RV by 9 AM");
    run.wave = 1;
    assert_eq!(run.next_deadline(), "1 boat + 1 RV by 9 PM");
    run.wave = WAVES.len();
    assert_eq!(run.next_deadline(), "3 missed today");
}

#[test]
fn only_a_better_three_day_finish_can_replace_a_record() {
    let challenge = Challenge::for_date(week(0), WeeklyChoice::Current);
    let first = WeeklyScore {
        served: 13,
        profit: 15.,
    };
    let mut records = WeeklyRecords::default();
    records.best.insert(challenge.monday, first);
    for (played, served, profit, improves) in [
        (challenge.clone(), 12, 1000., false),
        (challenge.clone(), 13, 14.99, false),
        (challenge.clone(), 13, 15.001, false),
        (challenge.clone(), 13, 15.01, true),
        (challenge.clone(), 14, -100., true),
        (
            Challenge::for_date(week(1), WeeklyChoice::Practice(1)),
            17,
            1000.,
            false,
        ),
    ] {
        let mut run = Run::new(played, SiteId(1));
        run.day = 1;
        assert!(!run.close(3, 100., &records));
        assert!(!run.close(1, 1., &records));
        assert!(!run.close(1, 100., &records));
        run.day = 2;
        assert!(!run.close(2, -1., &records));
        run.day = 3;
        run.score.served = served;
        assert_eq!(run.close(3, profit, &records), improves);
        assert!(!run.close(3, 1000., &records));
        assert_eq!(run.score.rank(), (served, cents(profit)));
        let weekly = Weekly(Some(run));
        assert!(weekly.finished() && weekly.active());
        assert_eq!(weekly.new_best(), improves);
    }
    let serialized = serde_json::to_string(&records).unwrap();
    let loaded: WeeklyRecords = serde_json::from_str(&serialized).unwrap();
    assert_eq!(loaded.best(&challenge), Some(first));
    assert_eq!(
        loaded.best(&Challenge::for_date(week(1), WeeklyChoice::Current)),
        None
    );
}

#[test]
fn invalid_starts_leave_the_existing_game_alone() {
    let mut world = World::default();
    let mut game = GameState::default();
    game.reset_with_cash(1234.);
    world.insert_resource(game);
    for choice in [
        WeeklyChoice::Practice(0),
        WeeklyChoice::Practice(5),
        WeeklyChoice::Current,
    ] {
        assert!(start(&mut world, choice).is_err());
        assert_eq!(world.resource::<GameState>().cash, 1234.);
        assert!(!world.contains_resource::<Weekly>());
    }
}

/// Buy one extra plug ahead of each larger convoy. The player pays for it
/// out of that week's budget and yesterday's actual operating result.
fn expand(world: &mut World, kind: SiteArchetype, day: u32) {
    use SiteArchetype::*;
    let (tool, model, pads): (_, _, &[(i32, i32)]) = match (kind, day) {
        (Frostpeak, 2) => (BuildTool::ChargerDCFC50, ChargerPadType::DCFC50, &[(13, 7)]),
        (Frostpeak, 3) => (
            BuildTool::ChargerDCFC50,
            ChargerPadType::DCFC50,
            &[(13, 12)],
        ),
        (Marina, 2) => (BuildTool::ChargerDCFC50, ChargerPadType::DCFC50, &[(4, 13)]),
        (Marina, 3) => (BuildTool::ChargerDCFC50, ChargerPadType::DCFC50, &[(8, 8)]),
        (Curbside, 2) => (BuildTool::ChargerL2, ChargerPadType::L2, &[(6, 9)]),
        (Curbside, 3) => (BuildTool::ChargerL2, ChargerPadType::L2, &[(9, 7)]),
        (ParkingLot, 2) => (BuildTool::ChargerL2, ChargerPadType::L2, &[(6, 5)]),
        (ParkingLot, 3) => (BuildTool::ChargerL2, ChargerPadType::L2, &[(10, 9)]),
        (GasStation, 2) => (BuildTool::ChargerDCFC50, ChargerPadType::DCFC50, &[(4, 1)]),
        (Dirtworks, 2) => (
            BuildTool::ChargerDCFC150,
            ChargerPadType::DCFC150,
            &[(16, 10)],
        ),
        (Dirtworks, 3) => (
            BuildTool::ChargerDCFC150,
            ChargerPadType::DCFC150,
            &[(20, 10)],
        ),
        (FleetDepot, 2) => (
            BuildTool::ChargerDCFC150,
            ChargerPadType::DCFC150,
            &[(6, 16)],
        ),
        (FleetDepot, 3) => (
            BuildTool::ChargerDCFC150,
            ChargerPadType::DCFC150,
            &[(8, 16)],
        ),
        (ScooterHub, 2) => (BuildTool::ChargerL2, ChargerPadType::L2, &[(7, 7)]),
        (ScooterHub, 3) => (
            BuildTool::ChargerL2,
            ChargerPadType::L2,
            &[(11, 7), (13, 7)],
        ),
        _ => return,
    };
    for &(x, y) in pads {
        assert!(
            world
                .resource_mut::<GameState>()
                .try_spend_build(tool.cost())
        );
        let mut sites = world.resource_mut::<MultiSiteManager>();
        let grid = &mut sites.active_site_mut().unwrap().grid;
        let (x, y) = grid.charger_bay_for_pad(x, y).unwrap();
        grid.place_charger(x, y, model).unwrap();
        assert!(grid.validate_for_open().can_open);
    }
}

fn service_worn_leads(mut chargers: Query<&mut Charger>, mut game: ResMut<GameState>) {
    for mut charger in &mut chargers {
        let worn: Vec<_> = charger.worn_leads().collect();
        for head in worn {
            crate::systems::replace_connector(&mut charger, head, false, &mut game)
                .unwrap_or_else(|e| panic!("{} {e} {:?}", charger.id, charger.current_fault));
        }
    }
}

/// The animation controller lives in the 3D binary. Reserve the bay through
/// a conservative walk, plug, release and return here too. Leave the actual
/// dispatch, cable wear, payment and route off the lot to the game.
fn handle_leads(
    mut commands: Commands,
    mut drivers: Query<(Entity, &Driver, &mut ConnectorOperation)>,
    mut chargers: Query<&mut Charger>,
    mut times: Local<std::collections::HashMap<Entity, f32>>,
    clock: Res<GameClock>,
    time: Res<Time>,
) {
    for (id, driver, mut op) in &mut drivers {
        let elapsed = times.entry(id).or_default();
        *elapsed += time.delta_secs() * clock.speed.drama_multiplier();
        match op.phase {
            PlugPhase::Fitting if *elapsed >= 1.5 => {
                chargers.get_mut(op.charger).unwrap().mate_connector(0, 10.);
                op.phase = PlugPhase::Seated;
            }
            PlugPhase::Seated
                if matches!(
                    driver.state,
                    DriverState::Leaving | DriverState::Complete | DriverState::LeftAngry
                ) =>
            {
                release_connector(
                    &mut chargers.get_mut(op.charger).unwrap(),
                    clock.total_game_time,
                );
                op.phase = PlugPhase::Returning;
                *elapsed = 0.;
            }
            PlugPhase::Returning if *elapsed >= 1.5 => {
                commands.entity(id).remove::<ConnectorOperation>();
                times.remove(&id);
            }
            _ => {}
        }
    }
}

/// Exercise the real TMX, paths, metering, payment messages and settlement
/// across all three shifts. No synthetic successes or money top-ups.
#[test]
fn all_weeklies_can_be_completed_with_their_own_cash_and_power() {
    play_weeks(SiteArchetype::all_variants().len() as u64);
}

#[test]
#[ignore = "full rotation of all stations, seven customer groups and four weather patterns"]
fn all_weekly_rotations_are_playable() {
    play_weeks(SiteArchetype::all_variants().len() as u64 * 7 * 4);
}

pub(super) fn station(challenge: &Challenge) -> SiteState {
    let mut site = load_site(challenge.archetype);
    if let Some((x, y)) = site.grid.transformers.first().map(|t| t.pos) {
        site.grid.sell(x, y).unwrap();
    }
    challenge.equip(&mut site).unwrap();
    site
}

fn play_weeks(weeks: u64) {
    play_at_rates(
        weeks,
        &[
            (GameSpeed::Fast, 4, true),
            (GameSpeed::Fast, 24, true),
            (GameSpeed::Normal, 30, true),
            (GameSpeed::Fast, 60, false),
        ],
    );
}

#[test]
fn weekly_slow_frames() {
    let rates = [4, 8, 12, 16, 20]
        .into_iter()
        .flat_map(|fps| [false, true].map(|physical| (GameSpeed::Fast, fps, physical)))
        .collect::<Vec<_>>();
    play_at_rates(SiteArchetype::all_variants().len() as u64, &rates);
}

fn play_at_rates(weeks: u64, rates: &[(GameSpeed, usize, bool)]) {
    let mut missed = Vec::new();
    for (i, speed, fps, physical) in (0..weeks).flat_map(|i| {
        rates
            .iter()
            .map(move |&(speed, fps, physical)| (i, speed, fps, physical))
    }) {
        let challenge = Challenge::for_date(week(i), WeeklyChoice::Current);
        let kind = challenge.archetype;
        let mut app = station_app(station(&challenge), &[], fps, speed);
        if physical {
            app.insert_resource(PhysicalConnections)
                .add_systems(PostUpdate, handle_leads);
        }
        app.init_resource::<WeeklyRecords>()
            .init_resource::<AchievementState>()
            .init_resource::<TransformerSyncRevision>()
            .add_systems(
                PreUpdate,
                (
                    sync_chargers_with_grid,
                    commission_chargers,
                    sync_transformers_with_grid,
                )
                    .chain(),
            )
            .add_systems(
                Update,
                (count_departures.in_set(GameSystemSet::PatienceUpdate),),
            );
        let world = app.world_mut();
        let sites = world.remove_resource::<MultiSiteManager>().unwrap();
        world.init_resource::<crate::states::SetupStep>();
        world.init_resource::<Time<Virtual>>();
        let original_step = world.resource::<Time<Virtual>>().max_delta();
        install(world, challenge.clone(), sites).unwrap();
        // Feed the real Bevy time conversion the frame duration from the
        // test rig. A slow GPU should change wall time, never the manifest.
        let mut raw = Time::<Real>::default();
        raw.advance_by(world.resource::<Time>().delta());
        let mut tick = Time::default();
        bevy::time::update_virtual_time(
            &mut tick,
            &mut world.resource_mut::<Time<Virtual>>(),
            &raw,
        );
        let frame_limit = (94. / tick.delta_secs()).ceil() as usize;
        world.insert_resource(tick);
        assert!(!world.contains_resource::<crate::states::SetupStep>());
        assert!(!world.resource::<BuildState>().is_open);
        assert!(!world.resource::<TutorialState>().is_active());
        assert_eq!(
            world.resource::<PlayerProfile>().character,
            Some(challenge.operator)
        );
        assert_eq!(
            world.resource::<GameState>().cash,
            challenge.starting_cash as f32
        );
        world.resource_mut::<AmbientTrafficTimer>().timer.pause();
        let mut open = Schedule::default();
        open.add_systems((on_enter_playing, next_shift, service_worn_leads).chain());
        let mut report = Schedule::default();
        report.add_systems((prepare_day_end_report, settle).chain());
        let mut advance = Schedule::default();
        advance.add_systems(on_exit_day_end);
        let mut expected = 0;
        for day in 1..=DAYS {
            let world = app.world_mut();
            expand(world, kind, day);
            open.run(world);
            assert!(
                world
                    .resource::<FleetContractManager>()
                    .available
                    .is_empty()
            );
            let site = world.resource::<MultiSiteManager>().active_site().unwrap();
            assert!(!site.demand_state.enabled);
            expected += site.driver_schedule.drivers.len() as u32;
            world.resource_mut::<BuildState>().start_day();
            world.resource_mut::<GameClock>().set_speed(speed);
            for _ in 0..frame_limit {
                app.update();
                if matches!(
                    app.world().resource::<NextState<AppState>>(),
                    NextState::Pending(AppState::DayEnd)
                ) {
                    break;
                }
            }
            let world = app.world_mut();
            assert!(
                matches!(
                    world.resource::<NextState<AppState>>(),
                    NextState::Pending(AppState::DayEnd)
                ),
                "{kind:?} week {i} at {fps} fps did not finish day {day}"
            );
            *world.resource_mut::<NextState<AppState>>() = NextState::Unchanged;
            report.run(world);
            let weekly = world.resource::<Weekly>();
            if weekly.score().served != expected {
                let late: Vec<_> = weekly
                    .0
                    .as_ref()
                    .unwrap()
                    .departures
                    .iter()
                    .filter(|v| v.pending())
                    .map(|v| &v.id)
                    .collect();
                missed.push(format!(
                    "{kind:?} week {i} at {fps} fps (handling {physical}) day {day}, {} of {expected}, missed {late:?}",
                    weekly.score().served
                ));
            }
            assert_eq!(weekly.finished(), day == DAYS);
            assert_eq!(weekly.new_best(), day == DAYS);
            if day == DAYS && weekly.score().served == challenge.target {
                let tip = &world.resource::<DayEndReport>().pro_tip_text;
                assert!(tip.contains("Every departure was on time"));
            }
            assert!(weekly.progress().chars().count() <= 50);
            assert!(weekly.outcome().chars().count() <= 80);
            assert!(world.resource::<AchievementState>().snapshot().is_empty());
            let game = world.resource::<GameState>();
            game.ledger.verify_cash(game.cash).unwrap();
            let best = world.resource::<WeeklyRecords>().best(&challenge);
            assert_eq!(best, (day == DAYS).then_some(weekly.score()));
            if day < DAYS {
                advance.run(world);
            }
        }
        assert_eq!(expected, challenge.target);
        let world = app.world_mut();
        world.resource_mut::<Weekly>().record_error(true);
        assert!(world.resource::<Weekly>().result_error().is_some());
        leave(world);
        assert_eq!(world.resource::<Time<Virtual>>().max_delta(), original_step);
        assert!(!world.resource::<Weekly>().active());
        assert!(world.resource::<WeeklyRecords>().best(&challenge).is_some());
    }
    assert!(missed.is_empty(), "{missed:?}");
}
