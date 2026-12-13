//! Campaign policy and scheduling for the engine's charger systems.
use bevy::prelude::*;
pub use kwt_engine::faults::STAFF_DETECTION_DELAY_SECS;
use kwt_engine::{
    faults::{
        ChargerOperations, FaultConditions, FaultDepartures, FaultPace, Inspection, Monitoring,
        StationFaults, WearEvent,
    },
    rf::{RadioConditions, RadioSources},
};
use rand::Rng;

use crate::components::charger::{Charger, FaultType};
use crate::data::LoadedChargers;
use crate::events::{ChargerFaultEvent, DriverLeftEvent};
use crate::resources::game_clock::DAY_LENGTH_SECONDS;
use crate::resources::{
    CharacterKind, EnvironmentState, GameClock, GameState, MultiSiteManager, OemTier, SiteConfig,
    TutorialState, TutorialStep,
};

pub fn rf_environment_system(
    mut sources: RadioSources<CharacterKind>,
    mut multi_site: ResMut<MultiSiteManager>,
    environment: Res<EnvironmentState>,
    game_clock: Res<GameClock>,
    mut seed: Local<Option<[u8; 32]>>,
) {
    let now = game_clock.total_game_time;
    // The tutorial teaches the remote reboot on the first day. No random
    // outage should get in its way.
    let seed = (now > DAY_LENGTH_SECONDS).then(|| *seed.get_or_insert_with(rand::random));
    for site in multi_site.owned_sites.values_mut() {
        let conditions = RadioConditions {
            location: site.archetype.location(),
            temperature_f: environment.temperature_for_site(site.archetype),
            hour: game_clock.hour(),
            now,
            seed,
        };
        site.driver_count = sources.scan(site.id, &site.grid, &mut site.rf_environment, conditions);
    }
}

/// Spawn charger entities from loaded data
pub fn spawn_chargers_system(
    mut commands: Commands,
    loaded_chargers: Option<Res<LoadedChargers>>,
    site_config: Res<SiteConfig>,
    multi_site: Res<crate::resources::MultiSiteManager>,
) {
    let Some(loaded) = loaded_chargers else {
        return;
    };

    info!(
        "Spawning {} chargers for site {}",
        loaded.0.len(),
        site_config.name
    );

    for charger_data in &loaded.0 {
        let scripted_fault = charger_data.scripted_fault.as_ref();

        let charger = Charger {
            id: charger_data.id.clone(),
            charger_type: charger_data.charger_type,
            rated_power_kw: charger_data.rated_power_kw,
            phase: charger_data.phase,
            health: charger_data.health,
            connector_jam_chance: charger_data.connector_jam_chance,
            scripted_fault_time: scripted_fault.map(|f| f.trigger_time),
            scripted_fault_type: scripted_fault.map(|f| f.fault_type),
            ..default()
        };

        // Spawn charger entity with sprite
        let pos = Vec3::new(charger_data.position.x, charger_data.position.y, 0.0);

        // Get active site ID for tagging
        let site_id = multi_site
            .viewed_site_id
            .unwrap_or(crate::resources::SiteId(0));

        commands.spawn((
            charger,
            Transform::from_translation(pos),
            Visibility::default(),
            crate::components::BelongsToSite::new(site_id),
        ));

        info!(
            "  Spawned charger {} at ({}, {}) for site {:?}",
            charger_data.id, charger_data.position.x, charger_data.position.y, site_id
        );
    }
}

pub fn charger_state_system(mut units: ChargerOperations<CharacterKind>, clock: Res<GameClock>) {
    if !clock.is_paused() {
        units.enforce(clock.total_game_time);
    }
}

pub fn charger_cooldown_system(
    mut units: ChargerOperations<CharacterKind>,
    clock: Res<GameClock>,
    time: Res<Time>,
) {
    if !clock.is_paused() {
        units.cooldown(time.delta_secs() * clock.speed.multiplier());
    }
}

pub fn release_connector(charger: &mut Charger, game_time: f32) {
    charger.release_connector(game_time);
}

pub(crate) use kwt_company::systems::charger::toggle_cable_protection;

/// Quote and payment use identical conditions. A service request or customer
/// still handling a lead blocks preventive work on that dispenser.
pub fn connector_quote(
    charger: &Charger,
    head: usize,
    busy: bool,
    game: &GameState,
) -> Result<i32, &'static str> {
    if head >= charger.lead_count() {
        return Err("Lead unavailable");
    }
    if charger.current_fault.is_some() {
        return Err("Repair the charger first");
    }
    if busy || charger.is_charging || charger.connectors.engaged.is_some() {
        return Err("In use");
    }
    if charger.connectors.heads[head].cycles == 0 {
        return Err("New connector");
    }
    let cost = charger.connector_price_for(head);
    if !game.can_afford_build(cost) {
        return Err("Insufficient cash");
    }
    Ok(cost)
}

pub fn replace_connector(
    charger: &mut Charger,
    head: usize,
    busy: bool,
    game: &mut GameState,
) -> Result<i32, &'static str> {
    let cost = connector_quote(charger, head, busy, game)?;
    game.add_repair_parts(cost as f32);
    charger.total_repair_opex += cost as f32;
    charger.fit_new_lead(head);
    Ok(cost)
}

/// Check for scripted fault triggers
pub fn scripted_fault_system(
    mut chargers: Query<(Entity, &mut Charger, &crate::components::BelongsToSite)>,
    game_clock: Res<GameClock>,
    mut game_state: ResMut<GameState>,
    _multi_site: Res<crate::resources::MultiSiteManager>,
    tutorial_state: Option<Res<TutorialState>>,
) {
    // Suppress non-tutorial faults during the FixCharger tutorial step
    if tutorial_state
        .as_ref()
        .is_some_and(|ts| ts.current_step == Some(TutorialStep::FixCharger))
    {
        return;
    }

    for (_entity, mut charger, _belongs_to_site) in &mut chargers {
        // Check scripted fault
        if let (Some(trigger_time), Some(fault_type)) =
            (charger.scripted_fault_time, charger.scripted_fault_type)
            && game_clock.game_time >= trigger_time
            && charger.current_fault.is_none()
        {
            // Trigger the fault and clear all session state immediately
            charger.inject_fault(fault_type, game_clock.total_game_time);

            // Clear the trigger so it doesn't fire again
            charger.scripted_fault_time = None;

            info!(
                "Scripted fault triggered on {}: {:?} (detection pending)",
                charger.id, fault_type
            );

            // NOTE: ChargerFaultEvent is now emitted by fault_detection_system
            // after the detection delay, NOT immediately here.

            // First fault tutorial
            if !game_state.first_fault_seen {
                game_state.first_fault_seen = true;
            }
        }
    }
}

pub fn check_connector_jam(charger: &mut Charger, game_time: f32, tutorial_active: bool) -> bool {
    !tutorial_active && charger.check_connector_jam(game_time, &mut rand::rng())
}

pub(super) fn incident_pace(clock: &GameClock, site: &crate::resources::SiteState) -> FaultPace {
    if clock.campaign_day() == 1 && site.archetype == crate::resources::SiteArchetype::ParkingLot {
        FaultPace::Quiet
    } else {
        FaultPace::Solo
    }
}

pub fn stochastic_fault_system(
    mut units: StationFaults<CharacterKind>,
    game_clock: Res<GameClock>,
    time: Res<Time>,
    mut activity: MessageWriter<ChargerFaultEvent>,
    mut game_state: ResMut<GameState>,
    multi_site: Res<MultiSiteManager>,
    tutorial_state: Option<Res<TutorialState>>,
) {
    if game_clock.is_paused()
        || tutorial_state
            .as_ref()
            .is_some_and(|ts| ts.current_step == Some(TutorialStep::FixCharger))
    {
        return;
    }
    units.wear(
        time.delta_secs() * game_clock.speed.multiplier(),
        game_clock.total_game_time,
        Some(&mut rand::rng()),
        |id| {
            multi_site.get_site(id).map(|s| FaultConditions {
                maintenance_investment: s.service_strategy.maintenance_investment,
                pace: incident_pace(&game_clock, s),
                grid: &s.grid,
            })
        },
        |id, charger, event| {
            if let WearEvent::Recovered(fault_type) = event {
                activity.write(ChargerFaultEvent {
                    charger_entity: id,
                    charger_id: charger.id.clone(),
                    fault_type,
                    auto_remediated: true,
                });
            } else {
                info!(
                    "Random incident on {} after {:.0} operating hours: {event:?}",
                    charger.id, charger.operating_hours
                );
                game_state.first_fault_seen = true;
            }
        },
    );
}

/// First Street teaches a manual repair after the tutorial restart.
/// Prefer a busy cabinet. On a slow opening day, allow an idle one in
/// the last third of the day so light traffic cannot skip the lesson.
pub fn guaranteed_day1_technician_fault_system(
    mut chargers: Query<(Entity, &mut Charger, &crate::components::BelongsToSite)>,
    game_clock: Res<GameClock>,
    mut game_state: ResMut<GameState>,
    multi_site: Res<MultiSiteManager>,
    tutorial_state: Option<Res<TutorialState>>,
    mut faults: MessageWriter<ChargerFaultEvent>,
) {
    if game_clock.is_paused()
        || game_clock.campaign_day() != 1
        || game_clock.day_ending
        || game_state.first_technician_fault_injected
        || tutorial_state
            .as_ref()
            .is_some_and(|ts| ts.current_step == Some(TutorialStep::FixCharger))
    {
        return;
    }
    let mut rng = rand::rng();
    let target = *game_state
        .day1_fault_target_session
        .get_or_insert_with(|| rng.random_range(6..=10));
    let late = game_clock.game_time >= DAY_LENGTH_SECONDS * 2. / 3.;
    if !late && (game_clock.total_real_time < 15. || game_state.sessions_completed < target) {
        return;
    }
    let candidates: Vec<_> = chargers
        .iter()
        .filter(|(_, charger, owner)| {
            multi_site
                .get_site(owner.site_id)
                .is_some_and(|site| site.archetype == crate::resources::SiteArchetype::ParkingLot)
                && (charger.is_charging || (late && charger.can_book()))
                && !charger.reserved_for_service()
                && charger.current_fault.is_none()
                && !charger.is_restarting()
        })
        .map(|(entity, c, _)| (entity, c.is_charging))
        .collect();
    let busy = candidates.iter().any(|(_, active)| *active);
    use rand::seq::IteratorRandom;
    let Some((entity, _)) = candidates
        .into_iter()
        .filter(|(_, active)| *active == busy)
        .choose(&mut rng)
    else {
        return;
    };
    let (_, mut charger, _) = chargers.get_mut(entity).unwrap();
    let now = game_clock.total_game_time;
    charger.inject_fault(FaultType::GroundFault, now);
    // A scripted lesson is reported even when nobody else arrives today.
    charger.report_fault(now);
    faults.write(ChargerFaultEvent {
        charger_entity: entity,
        charger_id: charger.id.clone(),
        fault_type: FaultType::GroundFault,
        auto_remediated: false,
    });
    game_state.first_technician_fault_injected = true;
    game_state.first_fault_seen = true;
}

pub fn kick_drivers_from_faulted_chargers(
    mut departures: FaultDepartures<CharacterKind>,
    mut game_state: ResMut<GameState>,
    mut left_events: MessageWriter<DriverLeftEvent>,
) {
    departures.eject(|event| {
        game_state.record_reputation(crate::resources::ReputationSource::ChargerFault);
        game_state.sessions_failed += 1;
        game_state.daily_history.current_day.sessions_failed_today += 1;
        left_events.write(event);
    });
}

fn monitoring(tier: OemTier, staff: bool) -> Monitoring {
    Monitoring {
        delay_secs: tier.detection_delay_secs(),
        staff,
        remote_recovery: tier
            .has_auto_remediation()
            .then(|| tier.reliability_recovery_multiplier()),
    }
}

fn start_monitored_restart(unit: &mut Charger) {
    use kwt_engine::faults::{RemoteResult, VISIBLE_RESTART_SECS};
    if let Some(action) = unit.automatic_restart()
        && unit.begin_restart(action, VISIBLE_RESTART_SECS, rand::random())
            == RemoteResult::Restarting
    {
        unit.mark_automatic_restart();
    }
}

pub fn fault_detection_system(
    mut units: StationFaults<CharacterKind>,
    game_clock: Res<GameClock>,
    multi_site: Res<MultiSiteManager>,
    mut game_state: ResMut<GameState>,
    mut fault_events: MessageWriter<ChargerFaultEvent>,
) {
    if game_clock.is_paused() {
        return;
    }
    units.detect(
        game_clock.total_game_time,
        |id| {
            multi_site
                .get_site(id)
                .map_or_else(Monitoring::default, |site| {
                    monitoring(site.site_upgrades.oem_tier, site.grid.restaurants() > 0)
                })
        },
        start_monitored_restart,
        |id, event| {
            if multi_site
                .get_site(id)
                .is_some_and(|site| site.archetype.is_fleet())
            {
                game_state.fleet_sessions_without_fault = 0;
            }
            fault_events.write(event);
        },
    );
}

/// When an O&M package is purchased, immediately process pre-existing faults at
/// the site so the player gets the benefit they just paid for:
///
/// - **Detect tier**: detect any still-undetected faults, auto-remediate software
///   faults (including ones previously discovered only by a driver).
/// - **Optimize tier**: auto-dispatch technicians for hardware faults that were
///   already detected but never dispatched.
pub fn handle_oem_upgrade_existing_faults(
    mut oem_events: MessageReader<crate::events::OemUpgradeEvent>,
    mut chargers: Query<(Entity, &mut Charger, &crate::components::BelongsToSite)>,
    game_clock: Res<GameClock>,
    mut fault_events: MessageWriter<ChargerFaultEvent>,
    mut dispatch_events: MessageWriter<crate::events::TechnicianDispatchEvent>,
    mut repair_requests: ResMut<crate::resources::RepairRequestRegistry>,
) {
    for event in oem_events.read() {
        for (entity, mut charger, belongs) in &mut chargers {
            if belongs.site_id != event.site_id {
                continue;
            }

            if let Some(notification) = charger.inspect_fault(
                entity,
                game_clock.total_game_time,
                monitoring(event.new_tier, false),
                Inspection::Upgrade,
            ) {
                fault_events.write(notification);
            }
            start_monitored_restart(&mut charger);
            let Some(fault_type) = charger.current_fault else {
                continue;
            };

            // Auto-dispatch technician for detected hardware faults
            if charger.fault_is_detected
                && event.new_tier.has_auto_dispatch()
                && fault_type.requires_technician()
            {
                let Some(request_id) = repair_requests.observe_fault(
                    entity,
                    belongs.site_id,
                    &charger,
                    game_clock.total_game_time,
                    crate::resources::RepairRequestSource::AutoDispatch,
                ) else {
                    continue;
                };
                let _ = repair_requests.mark_discovered(
                    entity,
                    charger
                        .fault_detected_at
                        .unwrap_or(game_clock.total_game_time),
                    crate::resources::RepairRequestSource::OemDetection,
                );
                dispatch_events.write(crate::events::TechnicianDispatchEvent {
                    request_id,
                    charger_entity: entity,
                    charger_id: charger.id.clone(),
                });

                info!(
                    "O&M upgrade: auto-dispatching technician for {:?} on {}",
                    fault_type, charger.id
                );
            }
        }
    }
}

pub fn reliability_degradation_system(
    mut units: StationFaults<CharacterKind>,
    game_clock: Res<GameClock>,
    time: Res<Time>,
) {
    if !game_clock.is_paused() {
        units.downtime(time.delta_secs() * game_clock.speed.multiplier());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::{Driver, DriverState};
    use crate::resources::{PHOTOVOLTAIC_CANOPY_FAULT_MULTIPLIER, TileContent};
    use kwt_engine::faults::charger_canopy_fault_multiplier;

    fn first_street() -> (App, Entity, Entity) {
        use crate::components::BelongsToSite;
        use crate::resources::{SiteArchetype, SiteId, SiteState};
        let id = SiteId(1);
        let mut sites = MultiSiteManager::default();
        let site = SiteState::new(
            id,
            SiteArchetype::ParkingLot,
            String::new(),
            500.,
            1.,
            1,
            (16, 12),
        );
        sites.owned_sites.insert(id, site);
        let mut app = App::new();
        app.insert_resource(sites)
            .init_resource::<GameClock>()
            .init_resource::<Time>()
            .init_resource::<GameState>()
            .init_resource::<TutorialState>()
            .add_message::<ChargerFaultEvent>()
            .add_systems(
                Update,
                (
                    stochastic_fault_system,
                    guaranteed_day1_technician_fault_system,
                )
                    .chain(),
            );
        let units = ["A", "B"].map(|name| {
            app.world_mut()
                .spawn((
                    Charger {
                        id: name.into(),
                        ..default()
                    },
                    BelongsToSite::new(id),
                ))
                .id()
        });
        (app, units[0], units[1])
    }

    #[test]
    fn opening_day_waits_for_the_tutorial_then_reports_one_ground_fault_on_a_busy_bay() {
        let (mut app, idle, busy) = first_street();
        let world = app.world_mut();
        world.get_mut::<Charger>(busy).unwrap().is_charging = true;
        world.resource_mut::<GameState>().sessions_completed = 10;
        world.resource_mut::<GameClock>().total_real_time = 16.;
        world
            .resource_mut::<TutorialState>()
            .advance_to(TutorialStep::FixCharger);
        app.update();
        assert!(
            app.world()
                .get::<Charger>(busy)
                .unwrap()
                .current_fault
                .is_none()
        );
        app.world_mut().resource_mut::<TutorialState>().complete();
        app.update();
        let unit = app.world().get::<Charger>(busy).unwrap();
        assert_eq!(unit.current_fault, Some(FaultType::GroundFault));
        assert!(unit.fault_discovered && unit.self_test.is_none());
        assert!(unit.next_connection_roll.is_none());
        app.world_mut().resource_mut::<GameClock>().game_time = DAY_LENGTH_SECONDS - 1.;
        app.update();
        assert!(
            app.world()
                .get::<Charger>(idle)
                .unwrap()
                .current_fault
                .is_none()
        );
        assert_eq!(
            app.world().resource::<Messages<ChargerFaultEvent>>().len(),
            1
        );
    }

    #[test]
    fn slow_opening_gets_the_lesson_but_the_next_month_gets_ordinary_rolls() {
        for month in [1, 2] {
            let (mut app, a, b) = first_street();
            app.world_mut().resource_mut::<GameClock>().month = month;
            app.update();
            assert!(
                !app.world()
                    .resource::<GameState>()
                    .first_technician_fault_injected
            );
            app.world_mut().resource_mut::<GameClock>().game_time = DAY_LENGTH_SECONDS * 0.75;
            app.update();
            let cabinets = [a, b].map(|id| app.world().get::<Charger>(id).unwrap());
            assert_eq!(
                cabinets
                    .iter()
                    .filter(|c| c.current_fault.is_some())
                    .count(),
                usize::from(month == 1)
            );
            assert!(
                cabinets
                    .iter()
                    .all(|c| c.next_connection_roll.is_some() == (month == 2))
            );
        }
    }

    #[test]
    fn radio_scan_covers_every_lot_and_spares_the_tutorial_from_outages() {
        use crate::components::{BelongsToSite, VehicleMovement, VehicleType};
        use crate::resources::{SiteArchetype, SiteGrid, SiteId, SiteState};
        use bevy::ecs::system::{LocalBuilder, ParamBuilder, SystemParamBuilder};
        use kwt_engine::{driver::MovementPhase, rf::LinkState};

        let (here, other) = (SiteId(3), SiteId(7));
        let mut sites = MultiSiteManager::default();
        for id in [here, other] {
            let mut site = SiteState::new(
                id,
                SiteArchetype::ParkingLot,
                String::new(),
                500.,
                1.,
                1,
                (16, 12),
            );
            site.grid = SiteGrid::new(16, 12);
            site.grid.entry_pos = (0, 6);
            sites.owned_sites.insert(id, site);
        }
        let mut app = App::new();
        let scan = (
            ParamBuilder,
            ParamBuilder,
            ParamBuilder,
            ParamBuilder,
            LocalBuilder(Some([7_u8; 32])),
        )
            .build_system(rf_environment_system);
        app.insert_resource(sites)
            .init_resource::<EnvironmentState>()
            .init_resource::<GameClock>()
            .add_systems(Update, scan);
        let pad = (12, 6);
        let units = [here, other].map(|site| {
            let unit = Charger {
                grid_position: Some(pad),
                ..default()
            };
            app.world_mut().spawn((unit, BelongsToSite::new(site))).id()
        });
        // A semi parked across the signal path, on one of the two lots.
        let driver = app
            .world_mut()
            .spawn((
                Driver {
                    vehicle_type: VehicleType::Semi,
                    ..default()
                },
                VehicleMovement {
                    phase: MovementPhase::Parked,
                    ..default()
                },
                BelongsToSite::new(other),
                Transform::from_translation(SiteGrid::grid_to_world(10, 6).extend(0.)),
            ))
            .id();
        let read = |app: &App, id| {
            let site = app.world().resource::<MultiSiteManager>().get_site(id);
            let site = site.unwrap();
            (
                site.rf_environment.charger(Some(pad)),
                site.driver_count,
                site.rf_environment.internet_down,
            )
        };
        app.update();
        let (clear, count, _) = read(&app, here);
        let (blocked, parked, _) = read(&app, other);
        assert_eq!((count, parked), (0, 1));
        assert_eq!(clear.blocked_db, 0.);
        assert!(blocked.blocked_db > 10.);
        assert!(blocked.signal_dbm < clear.signal_dbm - 10.);

        // The truck stops counting as soon as it pulls out.
        app.world_mut().get_mut::<Driver>(driver).unwrap().state = DriverState::Leaving;
        app.update();
        assert_eq!(read(&app, other), (clear, 0, false));

        // No drops on the tutorial day. Exercise both sites on a repeatable
        // clock, leaving the distribution checks to the engine.
        let mut down = [0; 2];
        for hour in 0..24 * 365 {
            app.world_mut().resource_mut::<GameClock>().total_game_time = hour as f32 * 3600.;
            app.update();
            for (i, id) in [here, other].into_iter().enumerate() {
                let (.., internet_down) = read(&app, id);
                assert!(!(internet_down && hour <= 24));
                down[i] += u32::from(internet_down);
                if internet_down {
                    let unit = app.world().get::<Charger>(units[i]).unwrap();
                    assert_eq!(unit.link, LinkState::Offline);
                }
            }
        }
        assert!(down.iter().all(|&hours| hours > 0), "{down:?}");
    }

    #[test]
    fn canopy_fault_multiplier_only_applies_to_covered_chargers() {
        let mut grid = crate::resources::SiteGrid::default();
        grid.set_tile_content(5, 5, TileContent::ParkingBaySouth);
        grid.set_tile_content(5, 6, TileContent::Lot);
        grid.place_charger(5, 5, crate::resources::ChargerPadType::DCFC150)
            .expect("charger should place");
        grid.place_photovoltaic_canopy(5, 6)
            .expect("canopy should place");

        let covered = Charger {
            grid_position: Some((5, 6)),
            ..default()
        };
        let uncovered = Charger {
            grid_position: Some((4, 6)),
            ..default()
        };
        let floating = Charger::default();

        assert!(
            (charger_canopy_fault_multiplier(&covered, &grid)
                - PHOTOVOLTAIC_CANOPY_FAULT_MULTIPLIER)
                .abs()
                < f32::EPSILON
        );
        assert!((charger_canopy_fault_multiplier(&uncovered, &grid) - 1.0).abs() < f32::EPSILON);
        assert!((charger_canopy_fault_multiplier(&floating, &grid) - 1.0).abs() < f32::EPSILON);
    }
}
