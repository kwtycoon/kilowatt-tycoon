//! Campaign policy and scheduling for the engine's charger systems.
use bevy::prelude::*;
pub use kwt_engine::faults::STAFF_DETECTION_DELAY_SECS;
use kwt_engine::{
    faults::{
        ChargerOperations, FaultConditions, FaultDepartures, Inspection, Monitoring, StationFaults,
    },
    rf::RadioSources,
};
use rand::Rng;

use crate::components::charger::{Charger, FaultType};
use crate::data::LoadedChargers;
use crate::events::{ChargerFaultEvent, DriverLeftEvent};
use crate::resources::{
    CharacterKind, EnvironmentState, GameClock, GameState, MultiSiteManager, OemTier, SiteConfig,
    TutorialState, TutorialStep,
};

pub fn rf_environment_system(
    sources: RadioSources<CharacterKind>,
    mut multi_site: ResMut<MultiSiteManager>,
    environment: Res<EnvironmentState>,
    game_clock: Res<GameClock>,
) {
    for site in multi_site.owned_sites.values_mut() {
        site.driver_count = sources.scan(
            site.id,
            &site.grid,
            &mut site.rf_environment,
            environment.temperature_for_site(site.archetype),
            game_clock.hour(),
        );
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

/// Both inspectors use the same equipment account and resale rule.
pub(crate) fn toggle_cable_protection(charger: &mut Charger, game: &mut GameState) -> bool {
    let price = charger.anti_theft_cable_price();
    if charger.anti_theft_cable {
        game.refund_build(price);
    } else if !game.try_spend_build(price) {
        return false;
    }
    charger.anti_theft_cable = !charger.anti_theft_cable;
    true
}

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

pub fn check_connector_jam(
    charger: &mut Charger,
    game_time: f32,
    tutorial_active: bool,
    rf_jam_multiplier: f32,
) -> bool {
    !tutorial_active && charger.check_connector_jam(game_time, rf_jam_multiplier, &mut rand::rng())
}

pub fn stochastic_fault_system(
    mut units: StationFaults<CharacterKind>,
    game_clock: Res<GameClock>,
    time: Res<Time>,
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
    units.wear(time.delta_secs()*game_clock.speed.multiplier(), game_clock.total_game_time,
        Some(&mut rand::rng()),
        |id| multi_site.get_site(id).map(|s|FaultConditions {
            maintenance_investment:s.service_strategy.maintenance_investment,
            grid:&s.grid, radio:&s.rf_environment,
        }),
        |id,charger,fault| {
            if fault == FaultType::CommunicationError {
                if let Some(site) = multi_site.get_site(id) {
                    let link = site.rf_environment.charger(charger.grid_position);
                    info!("RF comm fault on {} (signal {:.1} dBm, noise {:.1} dBm, SINR {:.1} dB)",
                        charger.id,link.signal_dbm,link.noise_dbm,link.sinr_db());
                }
            } else {
                info!("Hardware fault on {} (tier {:?}, {:.0} operating hours): {:?} (detection pending)",
                    charger.id,charger.tier,charger.operating_hours,fault);
            }
            game_state.first_fault_seen = true;
        });
}

/// Guaranteed Day 1 technician fault - ensures players experience the technician dispatch mechanic.
///
/// On Day 1 only, after sufficient gameplay (15+ real seconds and 6-10 completed sessions),
/// this system injects a `GroundFault` (requires technician dispatch) on a random
/// charging charger. This guarantees players learn about technician dispatch.
pub fn guaranteed_day1_technician_fault_system(
    mut chargers: Query<(Entity, &mut Charger, &crate::components::BelongsToSite)>,
    game_clock: Res<GameClock>,
    mut game_state: ResMut<GameState>,
    _multi_site: Res<crate::resources::MultiSiteManager>,
    tutorial_state: Option<Res<TutorialState>>,
) {
    // Only run on Day 1
    if game_clock.day != 1 {
        return;
    }

    // Suppress non-tutorial faults during the FixCharger tutorial step
    if tutorial_state
        .as_ref()
        .is_some_and(|ts| ts.current_step == Some(TutorialStep::FixCharger))
    {
        return;
    }

    // Skip if already injected this fault
    if game_state.first_technician_fault_injected {
        return;
    }

    // Initialize target session count if not yet determined (random 6-10)
    let mut rng = rand::rng();
    let target_sessions = *game_state
        .day1_fault_target_session
        .get_or_insert_with(|| rng.random_range(6..=10));

    // Wait until at least 15 seconds of real wall clock time has passed
    const MIN_REAL_TIME: f32 = 15.0;
    if game_clock.total_real_time < MIN_REAL_TIME {
        return;
    }

    // Wait until the random target number of sessions have been completed
    if game_state.sessions_completed < target_sessions {
        return;
    }

    // Collect all charging chargers without existing faults
    let charging_chargers: Vec<_> = chargers
        .iter_mut()
        .filter(|(_, charger, _)| charger.is_charging && charger.current_fault.is_none())
        .collect();

    // Wait until at least one charger is actively charging
    if charging_chargers.is_empty() {
        return;
    }

    // Pick a random charging charger
    let index = rng.random_range(0..charging_chargers.len());

    // Need to re-query to get mutable access to just the selected charger
    let selected_entity = {
        let charging_entities: Vec<_> = chargers
            .iter()
            .filter(|(_, charger, _)| charger.is_charging && charger.current_fault.is_none())
            .map(|(e, _, _)| e)
            .collect();

        if charging_entities.is_empty() {
            return;
        }
        charging_entities[index % charging_entities.len()]
    };

    // Inject ground fault on the selected charger
    if let Ok((_entity, mut charger, _belongs_to_site)) = chargers.get_mut(selected_entity) {
        // Use GroundFault - requires technician (15 min repair)
        charger.inject_fault(FaultType::GroundFault, game_clock.total_game_time);

        info!(
            "Day 1 guaranteed technician fault triggered on {} after {} sessions: GroundFault (detection pending)",
            charger.id, game_state.sessions_completed
        );

        // NOTE: ChargerFaultEvent is now emitted by fault_detection_system
        // after the detection delay, NOT immediately here.

        // Mark as injected so it doesn't trigger again
        game_state.first_technician_fault_injected = true;

        // Also mark first fault seen for tutorial purposes
        if !game_state.first_fault_seen {
            game_state.first_fault_seen = true;
        }
    }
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
                    monitoring(
                        site.site_upgrades.oem_tier,
                        site.rf_environment.staff_detection_bonus,
                    )
                })
        },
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
    use kwt_engine::faults::{charger_canopy_fault_multiplier, stochastic_fault_probabilities};

    #[test]
    fn rf_sources_follow_power_vehicle_positions_and_site_ownership() {
        use crate::components::BelongsToSite;
        use crate::resources::{SiteArchetype, SiteGrid, SiteId, SiteState};
        let mut sites = MultiSiteManager::default();
        let here = SiteId(3);
        let other = SiteId(7);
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
        app.insert_resource(sites)
            .init_resource::<EnvironmentState>()
            .init_resource::<GameClock>()
            .add_systems(Update, rf_environment_system);
        let pad = (12, 6);
        let near = (1, 6);
        let unit = app
            .world_mut()
            .spawn((
                Charger {
                    grid_position: Some(pad),
                    rated_power_kw: 150.,
                    current_power_kw: 150.,
                    is_charging: true,
                    ..default()
                },
                BelongsToSite::new(here),
            ))
            .id();
        app.world_mut().spawn((
            Charger {
                grid_position: Some(near),
                ..default()
            },
            BelongsToSite::new(here),
        ));
        let driver = app
            .world_mut()
            .spawn((
                Driver::default(),
                BelongsToSite::new(other),
                Transform::from_translation(SiteGrid::grid_to_world(12, 6).extend(0.)),
            ))
            .id();
        let read = |app: &App, id, pad| {
            app.world()
                .resource::<MultiSiteManager>()
                .get_site(id)
                .unwrap()
                .rf_environment
                .charger(Some(pad))
        };
        app.update();
        let active = read(&app, here, pad);
        let vehicle = read(&app, other, pad);
        assert_eq!(active.bars(), 1);
        assert_eq!(vehicle.bars(), 2);
        let site = app
            .world()
            .resource::<MultiSiteManager>()
            .get_site(here)
            .unwrap();
        assert_eq!(site.driver_count, 0);
        let coverage = site.rf_environment.coverage();
        assert_eq!((coverage.pad, coverage.weakest), (Some(pad), active));
        let prob = |link: crate::resources::RfReading| {
            stochastic_fault_probabilities(0.01, link.comm_fault_multiplier(), 1., 1., 1.)
        };
        let (busy_comm, busy_hw) = prob(active);
        let (quiet_comm, quiet_hw) = prob(read(&app, here, near));
        assert!(busy_comm > quiet_comm);
        assert_eq!(busy_hw, quiet_hw);

        app.world_mut()
            .get_mut::<Charger>(unit)
            .unwrap()
            .is_disabled = true;
        app.world_mut().get_mut::<Driver>(driver).unwrap().state = DriverState::Leaving;
        app.update();
        let quiet = read(&app, here, pad);
        assert_eq!(quiet, read(&app, other, pad));
        assert_eq!(quiet.signal_dbm, active.signal_dbm);
        assert!(quiet.noise_dbm < vehicle.noise_dbm);
        assert_eq!(quiet.bars(), 3);

        app.world_mut().entity_mut(unit).despawn();
        app.update();
        let rf = &app
            .world()
            .resource::<MultiSiteManager>()
            .get_site(here)
            .unwrap()
            .rf_environment;
        assert_eq!(rf.coverage().pad, Some(near));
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

    #[test]
    fn canopy_fault_multiplier_reduces_both_fault_probabilities() {
        let (comm_uncovered, hw_uncovered) =
            stochastic_fault_probabilities(0.2, 0.5, 0.8, 0.9, 1.0);
        let (comm_covered, hw_covered) = stochastic_fault_probabilities(
            0.2,
            0.5,
            0.8,
            0.9,
            PHOTOVOLTAIC_CANOPY_FAULT_MULTIPLIER,
        );

        assert!(comm_covered < comm_uncovered);
        assert!(hw_covered < hw_uncovered);
        assert!(
            (comm_covered - comm_uncovered * PHOTOVOLTAIC_CANOPY_FAULT_MULTIPLIER).abs() < 0.0001
        );
        assert!((hw_covered - hw_uncovered * PHOTOVOLTAIC_CANOPY_FAULT_MULTIPLIER).abs() < 0.0001);
    }
}
