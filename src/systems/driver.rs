//! Campaign adapters for the shared driver lifecycle.
use crate::components::charger::{Charger, FaultType};
use crate::components::driver::{Driver, DriverState, VehicleType};
use crate::events::{ChargerFaultEvent, ChargingCompleteEvent, DriverLeftEvent};
use crate::resources::{
    BuildState, CharacterKind, EnvironmentState, GameClock, GameState, MultiSiteManager,
    ReputationSource, SiteId, SiteState, TechnicianState, TutorialState, TutorialStep,
    generate_procedural_driver_for_site,
};
use crate::systems::charger::check_connector_jam;
use crate::systems::sprite::spawn_floating_money;
use bevy::prelude::*;
use kwt_engine::charging::{DeliverySite, DeliveryTick, OutletUpdate, StationCharging};
use kwt_engine::lifecycle::{
    Admission, Completion, Entrance, Parking, Patience, VisitSite, VisitSites, Visits,
};
pub use kwt_engine::lifecycle::{
    Connections, MeteredDeparture, PhysicalConnections, ScriptRandom, finish_assisted_departures,
};
use kwt_engine::session::Progress;
pub use kwt_engine::session::ZERO_POWER_TOLERANCE_GAME_SECONDS;

impl DeliverySite for SiteState {
    fn parking(&self) -> Parking<'_> {
        self.parking()
    }
    fn retail_rate(&self, end: f32, seconds: f32) -> f32 {
        self.utility_meter
            .pending()
            .map_or_else(|| self.interval_price(end, seconds), |s| s.retail_price)
    }
}

impl SiteState {
    pub(crate) fn parking(&self) -> Parking<'_> {
        Parking {
            id: self.id,
            grid: &self.grid,
        }
    }
}
impl VisitSites for MultiSiteManager {
    fn visit_site(&mut self, id: SiteId) -> Option<VisitSite<'_>> {
        let site = self.get_site_mut(id)?;
        Some(VisitSite {
            parking: Parking {
                id,
                grid: &site.grid,
            },
            queue: &mut site.charger_queue,
            maintenance: site.service_strategy.maintenance_investment,
        })
    }
}

/// Spawn drivers according to schedule (only when station is open)
///
/// Uses bevy_northstar for pathfinding - spawns vehicles with AgentPos and Pathfind
/// components, letting the pathfinding plugin handle routing.
pub fn driver_spawn_system(
    build_state: Res<BuildState>,
    mut multi_site: ResMut<crate::resources::MultiSiteManager>,
    game_clock: Res<GameClock>,
    time: Res<Time>,
    mut entrance: Entrance<CharacterKind>,
    game_state: Res<GameState>,
    environment: Res<EnvironmentState>,
    profile: Res<crate::resources::PlayerProfile>,
    (mut scripted, mut traffic): (
        Option<ResMut<ScriptRandom>>,
        Option<ResMut<super::ambient_traffic::AmbientTrafficTimer>>,
    ),
    transformers: Query<&crate::components::power::Transformer>,
) {
    // Only spawn drivers when station is open
    if !build_state.is_open {
        return;
    }

    if game_clock.is_paused() {
        return;
    }

    // Don't spawn new drivers during end-of-day wind-down
    if game_clock.day_ending {
        return;
    }

    let Some(viewed_id) = multi_site.viewed_site_id else {
        return;
    };
    let Some(site_state) = multi_site.owned_sites.get_mut(&viewed_id) else {
        return;
    };

    if !site_state.live_supply(&transformers).energized() {
        return;
    }

    let shared_entry = !matches!(
        site_state.archetype,
        crate::resources::SiteArchetype::Marina | crate::resources::SiteArchetype::Frostpeak
    );
    let Some(lot) = entrance.lot(
        Parking {
            id: viewed_id,
            grid: &site_state.grid,
        },
        site_state.root_entity,
        site_state.max_vehicles,
        shared_entry,
        scripted.is_some(),
    ) else {
        return;
    };
    let scheduled = entrance.scheduled(
        &lot,
        &mut site_state.driver_schedule,
        game_clock.game_time,
        scripted.as_deref_mut(),
        |port, matched| site_state.demand_state.connectors.record(port, matched),
        Visibility::default,
    );
    if scheduled == Some(Admission::Blocked) {
        return;
    }
    let spawned_vehicle_this_frame = scheduled == Some(Admission::Spawned);
    // === PROCEDURAL DRIVER GENERATION ===
    if site_state.driver_schedule.next_driver_index >= site_state.driver_schedule.drivers.len()
        && site_state.demand_state.enabled
    {
        let delta_game_seconds = time.delta_secs() * game_clock.speed.multiplier();
        site_state.demand_state.tick(delta_game_seconds);

        // If we already spawned a scheduled driver this frame, don't also spawn
        // a procedural driver onto the same entry tile.
        if !spawned_vehicle_this_frame && site_state.demand_state.should_spawn() {
            // Fleet and scheduled arrivals already had first choice. Leave a
            // gap for a waiting drive-by, keeping this customer due.
            if traffic
                .as_ref()
                .is_some_and(|timer| timer.reserve_entry(viewed_id, game_clock.day))
            {
                return;
            }
            let hour = game_clock.hour();
            let effective_price = site_state.customer_price(game_clock.game_time);
            let base_demand = site_state
                .demand_state
                .calculate_effective_demand_for_archetype(
                    game_state.reputation,
                    environment.current_weather.demand_multiplier(),
                    environment.news_demand_multiplier,
                    site_state.site_upgrades.demand_multiplier(),
                    hour,
                    crate::resources::demand::price_elasticity_factor(effective_price),
                    site_state.archetype,
                );

            // Apply average charger reliability as a demand multiplier.
            // Drivers prefer sites with reliable chargers - word gets around.
            // Calculate average session_attraction across all site chargers.
            let mut total_attraction = 0.0f32;
            let mut charger_count = 0u32;
            for (_, charger, charger_belongs) in &entrance.chargers {
                if charger_belongs.site_id == viewed_id && !charger.is_disabled {
                    total_attraction += charger.session_attraction();
                    charger_count += 1;
                }
            }
            let reliability_multiplier = if charger_count > 0 {
                total_attraction / charger_count as f32
            } else {
                1.0
            };

            // Apply character perk multiplier if CustomerMagnet is active
            let customer_perk_multiplier = match profile.active_perk() {
                Some(crate::resources::CharacterPerk::CustomerMagnet { demand_multiplier }) => {
                    demand_multiplier
                }
                _ => 1.0,
            };
            let capacity_multiplier =
                crate::resources::demand::capacity_demand_multiplier(charger_count);
            let scenario_multiplier = site_state.scenario_effects.demand_multiplier();
            let effective_demand = base_demand
                * reliability_multiplier
                * customer_perk_multiplier
                * capacity_multiplier
                * scenario_multiplier;

            let next_interval = site_state
                .demand_state
                .calculate_spawn_interval(effective_demand);
            site_state.demand_state.reset_timer(next_interval);

            let mut rng = rand::rng();
            let id_counter = site_state.demand_state.next_id();
            let driver_data =
                generate_procedural_driver_for_site(&mut rng, id_counter, site_state.archetype);

            let port = driver_data.port();
            match entrance.retail(&lot, &driver_data, rand::random, Visibility::default()) {
                Admission::Blocked => site_state.demand_state.reset_timer(0.),
                Admission::Incompatible => site_state.demand_state.connectors.record(port, false),
                Admission::Spawned => {
                    site_state.demand_state.connectors.record(port, true);
                    if let Some(timer) = traffic.as_mut() {
                        timer.retail_arrived(viewed_id, game_clock.day);
                    }
                }
            }
        }
    }
}

pub fn driver_arrival_system(
    mut visits: Visits<CharacterKind>,
    fleet: Query<&crate::resources::FleetVehicle>,
    mut sites: ResMut<MultiSiteManager>,
    clock: Res<GameClock>,
    index: Res<crate::hooks::ChargerIndex>,
    mut faults: MessageWriter<ChargerFaultEvent>,
) {
    if !clock.day_ending {
        visits.arrive(
            &mut *sites,
            &index,
            clock.game_time,
            clock.total_game_time,
            |id| {
                !fleet
                    .get(id)
                    .is_ok_and(|booking| clock.game_time < booking.service_from)
            },
            &mut faults,
        );
    }
}

pub fn queue_assignment_system(
    mut visits: Visits<CharacterKind>,
    mut sites: ResMut<MultiSiteManager>,
    clock: Res<GameClock>,
) {
    if !clock.day_ending
        && let Some(id) = sites.viewed_site_id
        && let Some(site) = sites.visit_site(id)
    {
        visits.promote(site, clock.game_time);
    }
}

fn record_failure(game: &mut GameState, penalty: i32) {
    game.record_reputation(ReputationSource::AngryDriver(penalty));
    game.sessions_failed += 1;
    game.daily_history.current_day.sessions_failed_today += 1;
}
pub(super) const INTERRUPTION_REP: i32 = -3;

pub(super) fn record_interruption(game: &mut GameState) {
    record_failure(game, INTERRUPTION_REP);
}

/// One settlement path for full sessions, closing time and a deliberate
/// supply interruption. The latter bills only energy already transferred
/// and never qualifies as a successful customer or contract delivery.
pub(super) fn settle_meter(
    game: &mut GameState,
    charger: &mut Charger,
    site: Option<&mut SiteState>,
    driver: &Driver,
    fleet: Option<&crate::resources::FleetVehicle>,
    time: f32,
) -> f32 {
    let price = site.as_ref().map_or(0., |s| s.customer_price(time));
    let reading = charger.close_meter(
        driver,
        time,
        price,
        fleet.map(|f| (f.contract_id.as_str(), f.contracted_price_per_kwh)),
    );
    let energy = reading.energy_kwh;
    let revenue = reading.revenue;
    let interrupted = reading.interrupted;
    if charger.connectors.instant {
        super::charger::release_connector(charger, time);
    }
    if charger.pending_ad_revenue > 0. {
        game.add_ad_revenue(charger.pending_ad_revenue);
        charger.pending_ad_revenue = 0.;
    }
    if interrupted {
        record_interruption(game);
        if energy <= 0. {
            return 0.;
        }
        if revenue > 0. {
            game.record_charging_payment(revenue);
        }
    } else {
        let recovery = site.as_ref().map_or(1., |s| {
            s.site_upgrades.oem_tier.reliability_recovery_multiplier()
        });
        charger.recover_reliability_session(recovery);
        game.sessions_completed += 1;
        game.record_reputation(ReputationSource::ChargingSession);
        if revenue > 0. || driver.state == DriverState::Complete {
            game.add_charging_revenue(revenue);
        }
    }

    game.total_energy_delivered_kwh += energy;
    if let Some(site) = site {
        site.total_revenue += revenue;
        if !interrupted {
            site.total_sessions += 1;
            site.sessions_today += 1;
        }
        site.energy_delivered_kwh_today += energy;
        site.utility_meter.energy.settled += f64::from(energy);
    }
    revenue
}

/// Handle charging sessions - deliver energy and complete
pub fn charging_system(
    mut commands: Commands,
    mut charging: StationCharging<CharacterKind, crate::resources::FleetVehicle>,
    positions: Query<&GlobalTransform>,
    game_clock: Res<GameClock>,
    time: Res<Time>,
    mut multi_site: ResMut<crate::resources::MultiSiteManager>,
    mut game_state: ResMut<GameState>,
    mut complete_events: MessageWriter<ChargingCompleteEvent>,
    mut left_events: MessageWriter<DriverLeftEvent>,
    mut fault_events: MessageWriter<ChargerFaultEvent>,
    image_assets: Option<Res<crate::resources::ImageAssets>>,
    images: Option<Res<Assets<Image>>>,
    tech_state: Res<TechnicianState>,
    tutorial_state: Option<Res<TutorialState>>,
) {
    if game_clock.is_paused() {
        return;
    }

    // Suppress connector jams during the FixCharger tutorial step
    let tutorial_fix_active = tutorial_state
        .as_ref()
        .is_some_and(|ts| ts.current_step == Some(TutorialStep::FixCharger));

    let delta_game_seconds = game_clock.energy_seconds(time.delta_secs());

    let Some(site) = multi_site.active_site_mut() else {
        return;
    };
    let tick = DeliveryTick {
        seconds: delta_game_seconds,
        end: game_clock.game_time,
        closed: game_clock.energy_closed(),
        waves: Some(&game_clock.lake),
    };
    charging.run(
        site,
        tick,
        |e| tech_state.blocks_charger(e),
        |site_state, update| {
            let OutletUpdate {
                driver_entity,
                charger_entity,
                driver,
                charger,
                contract: fleet,
                progress,
            } = update;
            let delivery = match progress {
                Progress::Paused => return,
                Progress::Interrupted => {
                    let revenue = settle_meter(
                        &mut game_state,
                        charger,
                        Some(site_state),
                        driver,
                        fleet,
                        game_clock.game_time,
                    );
                    left_events.write(driver.departure(driver_entity, revenue));
                    return;
                }
                Progress::Delivered(delivery) => delivery,
            };
            if driver.state == DriverState::LeftAngry {
                record_failure(&mut game_state, -3);
                left_events.write(driver.departure(driver_entity, 0.));
                return;
            }
            // Accumulate video ad revenue if enabled (only while actively charging with power > 0).
            // Revenue is flushed to the ledger at session completion, not per-frame.
            if charger.video_ad_enabled && delivery.power_kw > 0.0 {
                let ad_rate_per_second =
                    site_state.service_strategy.ad_space_price_per_hour / 3600.;
                let ad_revenue_this_frame = ad_rate_per_second * delta_game_seconds;
                charger.total_ad_revenue += ad_revenue_this_frame;
                charger.pending_ad_revenue += ad_revenue_this_frame;

                site_state.total_revenue += ad_revenue_this_frame;
            }

            if delivery.complete {
                // Check for connector jam BEFORE completing the session
                let rf_jam = site_state.rf_environment.jam_multiplier;
                let jammed = check_connector_jam(
                    charger,
                    game_clock.total_game_time,
                    tutorial_fix_active,
                    rf_jam,
                );

                let completion = driver.complete_visit(charger, jammed);
                if jammed && completion == Completion::Assisted {
                    fault_events.write(ChargerFaultEvent {
                        charger_entity,
                        charger_id: charger.id.clone(),
                        fault_type: FaultType::StuckConnector,
                        auto_remediated: false,
                    });
                } else if completion == Completion::Unpaid {
                    record_failure(&mut game_state, -5);
                    completion.release(&mut commands, driver_entity, driver, 0., &mut left_events);
                    // Check if O&M Software is active - if so, emit fault event immediately
                    let has_om_software = site_state.site_upgrades.has_om_software();
                    if has_om_software {
                        // O&M upgrade: immediate notification
                        charger.report_fault(game_clock.total_game_time);
                        let fault_type = charger.current_fault.unwrap(); // Safe because jam just set it
                        fault_events.write(ChargerFaultEvent {
                            charger_entity,
                            charger_id: charger.id.clone(),
                            fault_type,
                            auto_remediated: false,
                        });
                        info!(
                            "  O&M Software detected connector jam immediately on {}",
                            charger.id
                        );
                    } else {
                        info!(
                            "  Connector jam on {} will be discovered when next driver arrives",
                            charger.id
                        );
                    }

                    return;
                }

                // Physical handling has a single release and already made
                // its jam roll above. Preserve the classic post-session event
                // for stations without the physical connection controller.
                if charger.connectors.engaged.is_none()
                    && check_connector_jam(
                        charger,
                        game_clock.total_game_time,
                        tutorial_fix_active,
                        site_state.rf_environment.jam_multiplier,
                    )
                {
                    info!(
                        "Connector jammed on {} after {} session",
                        charger.id, driver.id
                    );
                }

                let is_commercial = matches!(
                    driver.vehicle_type,
                    VehicleType::Bus | VehicleType::Semi | VehicleType::Tractor
                );
                if is_commercial && site_state.archetype.is_fleet() {
                    game_state.fleet_sessions_without_fault += 1;
                }
                let revenue = settle_meter(
                    &mut game_state,
                    charger,
                    Some(site_state),
                    driver,
                    fleet,
                    game_clock.game_time,
                );

                if let (Some(art), Some(images)) = (&image_assets, &images)
                    && let Ok(global_transform) = positions.get(charger_entity)
                {
                    spawn_floating_money(
                        &mut commands,
                        art,
                        images,
                        global_transform.translation(),
                        revenue,
                    );
                }

                if !game_state.first_session_completed {
                    game_state.first_session_completed = true;
                }

                info!(
                    "Session complete: {} charged {:.1} kWh, revenue ${:.2}",
                    driver.id, driver.charge_received_kwh, revenue
                );

                complete_events.write(ChargingCompleteEvent {
                    driver_entity,
                    charger_entity,
                    energy_delivered: driver.charge_received_kwh,
                    revenue,
                });

                completion.release(
                    &mut commands,
                    driver_entity,
                    driver,
                    revenue,
                    &mut left_events,
                );
            }
        },
    );
}

/// Campaign amenities, weather, marketing and reputation affect waiting.
pub fn patience_system(
    patience: Patience<CharacterKind>,
    clock: Res<GameClock>,
    time: Res<Time>,
    mut game: ResMut<GameState>,
    mut sites: ResMut<MultiSiteManager>,
    environment: Res<EnvironmentState>,
) {
    if clock.is_paused() || clock.day_ending {
        return;
    }
    let weather = environment.current_weather;
    let penalty = if weather == crate::resources::WeatherType::Heatwave {
        -5
    } else {
        -3
    };
    patience.advance(
        &mut *sites,
        time.delta_secs() * clock.speed.multiplier(),
        time.delta_secs() * clock.speed.visual_multiplier(),
        |sites, id| {
            let site = sites.get_site_mut(id)?;
            let factor = site.service_strategy.patience_multiplier()
                * weather.patience_multiplier()
                * (1. / site.site_upgrades.demand_multiplier());
            Some((&mut site.charger_queue, factor))
        },
        || record_failure(&mut game, penalty),
    );
}

pub fn frustrated_driver_system(
    mut visits: Visits<CharacterKind>,
    index: Res<crate::hooks::ChargerIndex>,
    mut sites: ResMut<MultiSiteManager>,
    clock: Res<GameClock>,
    time: Res<Time>,
    mut game: ResMut<GameState>,
    mut left: MessageWriter<DriverLeftEvent>,
) {
    if !clock.is_paused() && !clock.day_ending {
        visits.recover(
            &mut *sites,
            &index,
            clock.game_time,
            time.delta_secs() * clock.speed.multiplier(),
            &mut left,
            || record_failure(&mut game, -5),
        );
    }
}
