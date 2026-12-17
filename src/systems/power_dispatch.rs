//! Power dispatch system - allocates available power to chargers using FCFS policy.
//!
//! This system runs before `charging_system` and sets `allocated_power_kw` on each
//! charger based on site constraints (contracted capacity, transformer rating),
//! solar generation, BESS state, ServiceStrategy, and EnvironmentState.

use bevy::prelude::*;

use crate::components::charger::{Charger, ChargerState};
use crate::components::{BelongsToSite, Driver, DriverState, PowerFlow, VehicleBattery};
use crate::resources::{
    EnergyInterval, EnvironmentState, GameClock, GameState, MultiSiteManager, SiteConfig,
    SolarExportPolicy,
};
use crate::resources::{SiteId, SupplyLimit};
use crate::systems::garage::{
    Board,
    electrical::{self, CabinetSupply, Electrical},
};
use crate::systems::hacker::HACKER_OVERLOAD_POWER_DENSITY;

mod limits;
#[cfg(test)]
mod protection_tests;
mod storage;

struct Request {
    unit: Entity,
    index: usize,
    start: f32,
    duty: f32,
    kw: f32,
    kva: f32,
}

/// Average demand for this simulation step, including the fraction of
/// a final step actually needed to finish a customer's session.
fn session_demand(kw: f32, remaining_kwh: Option<f32>, seconds: f32) -> f32 {
    if seconds > 0.
        && let Some(remaining) = remaining_kwh
    {
        return kw.min(remaining.max(0.) * 3600. / seconds);
    }
    kw
}

/// Power dispatch system - allocates power to chargers within site constraints
/// Now respects ServiceStrategy.target_power_density, EnvironmentState, and per-site grid capacity
pub fn power_dispatch_system(
    mut chargers: Query<(Entity, &mut Charger, &BelongsToSite)>,
    mut multi_site: ResMut<MultiSiteManager>,
    mut game_state: ResMut<GameState>,
    _site_config: Res<SiteConfig>,
    game_clock: Res<GameClock>,
    time: Res<Time>,
    environment: Res<EnvironmentState>,
    drivers: Query<&Driver>,
    technician: Option<Res<crate::resources::TechnicianState>>,
    transformers: Query<&crate::components::Transformer>,
    mut remaining: Local<std::collections::HashMap<Entity, (f32, VehicleBattery)>>,
) {
    if game_clock.is_paused() {
        return;
    }
    let Some(viewed_id) = multi_site.viewed_site_id else {
        return;
    };
    let Some(site_state) = multi_site.owned_sites.get_mut(&viewed_id) else {
        return;
    };
    let site_id = &viewed_id;

    // Keep the last completed interval for the report. Live loads must
    // drop to zero while vehicles clear the lot after midnight.
    if game_clock.energy_closed() {
        site_state.grid_import = default();
        site_state.utility_meter.current_grid_import_kw = 0.;
        site_state.bess_state.current_power_kw = 0.;
        site_state.solar_state.current_generation_kw = 0.;
        for (_, mut unit, owner) in &mut chargers {
            if owner.site_id == viewed_id {
                unit.flow = default();
                unit.current_power_kw = 0.;
                unit.allocated_power_kw = 0.;
            }
        }
        return;
    }
    let delta_game_seconds = game_clock.energy_seconds(time.delta_secs());
    if delta_game_seconds <= 0. {
        return;
    }
    // Sync installed capacity from grid to state resources
    // (This ensures placed solar/battery tiles are reflected in the simulation)
    if (site_state.solar_state.installed_kw_peak - site_state.grid.total_solar_kw).abs() > 0.1 {
        site_state.solar_state.installed_kw_peak = site_state.grid.total_solar_kw;
    }
    if (site_state.bess_state.capacity_kwh - site_state.grid.total_battery_kwh).abs() > 0.1 {
        site_state.bess_state.adjust_capacity(
            site_state.grid.total_battery_kwh,
            site_state.grid.total_battery_kw,
        );
    }

    let site_limit_kva = site_state.dispatch_limit_kva();
    site_state.supply_limit = SupplyLimit::None;

    // The board is small (at most 36 installed units). Rebuild in physical
    // order, including idle cabinets, so a new session never moves a phase.
    let mut directory: Vec<_> = chargers
        .iter()
        .filter(|(_, _, owner)| owner.site_id == *site_id)
        .map(|(id, c, _)| {
            (
                electrical::position(&c.id, c.grid_position),
                id,
                CabinetSupply::from(c),
            )
        })
        .collect();
    directory.sort_by_key(|(key, _, _)| *key);
    let board = Board::new(site_state.grid.get_parking_bays().len(), directory.len(), 0);
    let gear = Electrical::new(site_state, board, directory.iter().map(|d| d.2));
    // The optional smart throttle can be bypassed. A fire shutdown and
    // the hardware limits remain effective even during an overload event.
    let mut throttle = site_state.thermal_throttle_factor;
    if site_state.hacker_overload_remaining_secs > 0. && throttle > 0. {
        throttle = 1.;
    }
    if transformers
        .iter()
        .any(|t| t.site_id == viewed_id && (t.on_fire || t.destroyed))
    {
        throttle = 0.;
    }
    let mut supply = limits::Capacity::new(
        board,
        &gear,
        site_state.grid.total_transformer_capacity(),
        throttle,
    );

    // Update solar generation based on time of day and weather
    let solar_factor = site_state
        .site_energy_config
        .solar_generation_factor(game_clock.energy_end())
        * environment.current_weather.solar_multiplier();
    site_state.solar_state.update_generation(solar_factor);
    let solar_kw = site_state.solar_state.current_generation_kw;

    let mut active_sessions = Vec::with_capacity(directory.len());
    let mut total_requested_kva = 0.0_f32;

    // Calculate effective multipliers
    // Higher power density = faster charging but more heat/stress on equipment.
    // During a hacker overload the density is forced beyond the player's 200% cap.
    let power_density_mult = if site_state.hacker_overload_remaining_secs > 0.0 {
        HACKER_OVERLOAD_POWER_DENSITY
    } else {
        site_state.service_strategy.target_power_density
    };
    let health_mult = environment.current_weather.charger_health_multiplier();
    // Cold temperatures reduce charging speed (battery chemistry limitation)
    let cold_mult = site_state
        .archetype
        .cold_charging_multiplier(environment.temperature_f);
    let effective_mult = power_density_mult * health_mult * cold_mult;

    // Limit demand before grid, solar and storage dispatch so energy sold
    // and purchased are based on the same final interval, even at fast speed.
    remaining.clear();
    for driver in &drivers {
        if driver.state == DriverState::Charging
            && let Some(id) = driver.assigned_charger
        {
            remaining.insert(
                id,
                (
                    driver.charge_needed_kwh - driver.charge_received_kwh,
                    driver.battery(),
                ),
            );
        }
    }
    for (index, (_, entity, _)) in directory.into_iter().enumerate() {
        let Ok((_, mut charger, _)) = chargers.get_mut(entity) else {
            continue;
        };
        if let Some(phase) = gear.branches[index].phase {
            charger.phase = phase;
        }
        // The profile is a per-cabinet maximum, independent of how many
        // customers share its upstream supply on this particular tick.
        let branch = gear.branches[index];
        let mut ceiling = branch.input_kva().min(if branch.phase.is_some() {
            gear.main.phase_kva
        } else {
            site_state.grid.total_transformer_capacity() * throttle
        });
        ceiling = ceiling.min(site_state.grid_capacity_kva);
        let conversion = charger.conversion();
        charger.profile_kw = Some(if !charger.can_deliver_power() || throttle <= 0. {
            0.
        } else {
            charger
                .rated_power_kw
                .min(ceiling * charger.charger_type.power_factor() * conversion.efficiency)
        });
        if charger.is_charging {
            charger
                .opened_at
                .get_or_insert((game_clock.total_game_time - delta_game_seconds).max(0.));
        } else {
            charger.opened_at = None;
        }
        // Booking controls may be off for a service test. A physical
        // disconnect always inhibits both the socket and the test rig.
        let service = !charger.isolated
            && charger.connectors.service
            && !charger.is_charging
            && charger.pulse.seconds_left > 0.;
        let duty = if service {
            (charger.pulse.seconds_left / delta_game_seconds).min(1.)
        } else {
            1.
        };
        charger.allocated_power_kw = 0.;
        charger.flow = PowerFlow {
            settled: true,
            service,
            ..default()
        };
        let (start_time, requested_kw) = if service {
            let request = charger
                .pulse
                .target_kw
                .min(charger.conversion().capacity_kw);
            (f32::INFINITY, request)
        } else if charger.is_charging
            && charger.can_deliver_power()
            && !charger.connectors.interrupted
            && !technician
                .as_ref()
                .is_some_and(|t| t.blocks_charger(entity))
        {
            // A drawer can trip or cool between ticks. Apply the physical
            // limit before density (the game's deliberate overdrive) and
            // before solar, battery dispatch or the final fractional step.
            let request = charger.requested_power_kw.min(charger.get_derated_power());
            // Density can boost a slow station, but the car still limits
            // what can leave the plug. Apply that ceiling before metering.
            let visit = remaining.get(&entity).copied();
            let offer = request * effective_mult;
            let accepted = visit.map_or(offer, |(_, battery)| {
                if charger.head_for(battery.inlet).is_some() {
                    battery.average_kw(
                        charger.charger_type,
                        offer.min(charger.rated_power_kw),
                        delta_game_seconds,
                    )
                } else {
                    0.
                }
            });
            let kw = session_demand(accepted, visit.map(|(kwh, _)| kwh), delta_game_seconds);
            (charger.session_start_game_time.unwrap_or(0.), kw)
        } else {
            continue;
        };
        if requested_kw > 0. {
            charger.flow.request_kw = requested_kw * duty;
            if requested_kw > charger.rated_power_kw {
                site_state.supply_limit = site_state.supply_limit.max(SupplyLimit::Cabinet);
            }
            let kw = requested_kw.min(charger.rated_power_kw);
            let kva = charger.input_kva(kw);
            active_sessions.push(Request {
                unit: entity,
                index,
                start: start_time,
                duty,
                kw,
                kva,
            });
            total_requested_kva += kva * duty;
        }
    }

    // Update cached charger utilization for this site
    {
        let mut enabled = 0u32;
        let mut occupied = 0u32;
        for (_, charger, belongs) in &chargers {
            if belongs.site_id == *site_id && !charger.is_disabled && !charger.isolated {
                enabled += 1;
                if charger.state() == ChargerState::Charging {
                    occupied += 1;
                }
            }
        }
        site_state.charger_utilization = if enabled > 0 {
            occupied as f32 / enabled as f32
        } else {
            0.0
        };
    }

    // Sort by session start time (FCFS - earlier sessions get priority)
    active_sessions.sort_by(|a, b| a.start.total_cmp(&b.start));
    let mut gross_charger_load_kw = 0.;
    let mut gross_charger_load_kva = 0.;
    for request in &mut active_sessions {
        let (kva, limit) = supply.reserve(&gear, request.index, request.kva);
        site_state.supply_limit = site_state.supply_limit.max(limit);
        let ratio = if request.kva > 0. {
            kva / request.kva
        } else {
            0.
        };
        request.kw *= ratio;
        request.kva = kva;
        if let Ok((_, c, _)) = chargers.get(request.unit) {
            gross_charger_load_kw += c.input_kw(request.kw) * request.duty;
        }
        gross_charger_load_kva += kva * request.duty;
    }

    if total_requested_kva > site_limit_kva && site_limit_kva > 0. {
        game_state.grid_overload_triggered = true;
    }
    let start_kwh = site_state.bess_state.stored_kwh();
    let bess_contribution_kw = storage::dispatch(
        site_state,
        game_clock.energy_end(),
        delta_game_seconds,
        gross_charger_load_kw,
        gross_charger_load_kva,
    );

    // Solar and the battery are upstream. Only the utility ceiling is
    // reduced by an event, and only this last constraint sees their offset.
    let mut grid_budget = (site_limit_kva + solar_kw + bess_contribution_kw).max(0.);
    for request in active_sessions {
        if let Ok((_, mut charger, _)) = chargers.get_mut(request.unit) {
            let used = grid_budget.min(request.kva);
            if request.kva - used > 0.001 {
                site_state.supply_limit = site_state.supply_limit.max(SupplyLimit::Grid);
            }
            let ratio = if request.kva > 0. {
                used / request.kva
            } else {
                0.
            };
            let kw = request.kw * ratio * request.duty;
            if !charger.flow.service {
                charger.allocated_power_kw = kw;
            }
            charger.flow.output_kw = kw;
            grid_budget = (grid_budget - used).max(0.);
        }
    }

    // Freeze the conversion point before heating or ageing a drawer.
    // Billing, transformer loading, and the cabinet all consume this same
    // interval. Only the customer term reaches the sales ledger.
    let mut actual_charger_load_kw = 0.;
    let mut actual_charger_load_kva = 0.;
    let mut vehicle_kw = 0.;
    let mut service_kw = 0.;
    for (_, mut charger, belongs) in &mut chargers {
        if belongs.site_id != *site_id {
            continue;
        }
        if !charger.is_charging {
            charger.requested_power_kw = 0.;
        }
        let spec = charger.rack_spec();
        let mut flow = charger.flow;
        if flow.output_kw > 0. {
            let conversion = charger.conversion();
            flow.input_kw = conversion.input_kw(flow.output_kw);
            flow.input_kva = flow.input_kw / charger.charger_type.power_factor();
            flow.slot_kw = conversion.share.map(|v| v * flow.output_kw);
            charger.flow = flow;
        }
        if flow.service {
            service_kw += flow.output_kw;
            charger.pulse.advance(flow, delta_game_seconds);
        } else {
            vehicle_kw += flow.output_kw;
        }
        actual_charger_load_kw += flow.input_kw;
        actual_charger_load_kva += flow.input_kva;
        charger.rack.run(spec, &flow, delta_game_seconds);
    }

    // Update grid import resource for this site (both kW for billing and kVA for infrastructure)
    site_state.grid_import.gross_load_kw = actual_charger_load_kw;
    site_state.grid_import.vehicle_kw = vehicle_kw;
    site_state.grid_import.service_kw = service_kw;
    site_state.grid_import.gross_load_kva = actual_charger_load_kva;
    site_state.grid_import.solar_kw = solar_kw;
    site_state.grid_import.bess_kw = bess_contribution_kw;
    site_state.grid_import.calculate();

    // Never is a solar policy. Preserve an explicit battery export, even
    // at night on a site that has panels installed.
    if site_state.service_strategy.solar_export_policy == SolarExportPolicy::Never {
        site_state.grid_import.export_kw = site_state.grid_import.battery_export_kw();
    }
    site_state.utility_meter.pending = Some(EnergyInterval {
        grid: site_state.grid_import,
        seconds: delta_game_seconds,
        end: game_clock.energy_end(),
        timestamp: game_clock.total_game_time,
        start_kwh,
        end_kwh: site_state.bess_state.stored_kwh(),
        storage_loss_kw: (-bess_contribution_kw).max(0.)
            * (1. - site_state.bess_state.round_trip_efficiency),
        limit_kva: site_limit_kva,
        import_rate: 0.,
        export_rate: 0.,
        retail_price: site_state.interval_price(game_clock.energy_end(), delta_game_seconds),
        import_multiplier: site_state.grid_events.current_import_multiplier(),
        export_multiplier: site_state.grid_events.current_export_multiplier(),
    });

    // Track solar generation
    if delta_game_seconds > 0.0 {
        site_state
            .solar_state
            .record_generation(solar_kw * (delta_game_seconds / 3600.0));
    }
}

/// Fraction of enabled chargers at a site that are actively charging (0.0 - 1.0).
pub fn charger_utilization(
    chargers: &Query<
        (Entity, &Charger, &BelongsToSite),
        Without<crate::components::driver::Driver>,
    >,
    site_id: SiteId,
) -> f32 {
    let mut total = 0u32;
    let mut occupied = 0u32;
    for (_, charger, belongs) in chargers.iter() {
        if belongs.site_id == site_id && !charger.is_disabled && !charger.isolated {
            total += 1;
            if charger.state() == ChargerState::Charging {
                occupied += 1;
            }
        }
    }
    if total == 0 {
        0.0
    } else {
        occupied as f32 / total as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dirtworks_throttles_three_megawatt_loads_and_honors_vehicle_limits_before_billing() {
        use crate::components::{ConnectorStandard::Mcs, LeadSet, VehicleType::*};
        use crate::resources::{GameSpeed, SiteArchetype, SiteState};
        let mut app = App::new();
        let id = SiteId(1);
        let mut site = SiteState::new(
            id,
            SiteArchetype::Dirtworks,
            "Test".into(),
            2500.,
            1.,
            1,
            (30, 20),
        );
        site.grid.place_transformer(2, 2, 2500.).unwrap();
        site.service_strategy.target_power_density = 2.;
        let mut sites = MultiSiteManager::default();
        sites.owned_sites.insert(id, site);
        sites.viewed_site_id = Some(id);
        let mut time = Time::<()>::default();
        time.advance_by(std::time::Duration::from_millis(10));
        app.insert_resource(sites)
            .insert_resource(time)
            .init_resource::<SiteConfig>()
            .init_resource::<GameState>()
            .init_resource::<GameClock>()
            .init_resource::<EnvironmentState>()
            .add_systems(Update, power_dispatch_system);
        app.world_mut()
            .resource_mut::<GameClock>()
            .set_speed(GameSpeed::Normal);
        let mut units = Vec::new();
        for (index, kind) in [Bulldozer, HaulTruck, HaulTruck, HaulTruck]
            .into_iter()
            .enumerate()
        {
            let mut c = Charger {
                leads: Some(LeadSet::single(Mcs)),
                tier: crate::components::ChargerTier::Premium,
                is_charging: true,
                rated_power_kw: 1000.,
                max_power_kw: 1000.,
                session_start_game_time: Some(index as f32),
                ..default()
            };
            let mut d = Driver {
                inlet: Some(Mcs),
                vehicle_type: kind,
                state: DriverState::Charging,
                charge_needed_kwh: 500.,
                ..default()
            };
            c.mate_connector(0, 10.);
            c.requested_power_kw = d.requested_kw(&c);
            let unit = app.world_mut().spawn((c, BelongsToSite::new(id))).id();
            d.assigned_charger = Some(unit);
            app.world_mut().spawn(d);
            units.push(unit);
        }
        app.update();
        let read = |i: usize| app.world().get::<Charger>(units[i]).unwrap();
        assert_eq!(read(0).allocated_power_kw, 450.);
        assert_eq!(read(1).allocated_power_kw, 1000.);
        assert!(read(2).allocated_power_kw < 1000.);
        assert!(read(3).allocated_power_kw < 0.01);
        let total = (0..4).map(|i| read(i).flow.input_kva).sum::<f32>();
        assert!((total - 2500.).abs() < 0.1, "metered {total} kVA");
    }

    #[test]
    fn final_interval_draws_only_the_energy_the_car_can_take() {
        assert_eq!(session_demand(150., Some(0.5), 60.), 30.);
        assert_eq!(session_demand(150., Some(0.), 60.), 0.);
        assert_eq!(session_demand(150., Some(10.), 60.), 150.);
        assert_eq!(session_demand(150., None, 60.), 150.);
        for seconds in [6., 24., 60., 144., 288.] {
            let kwh = session_demand(350., Some(0.4), seconds) * seconds / 3600.;
            assert!((kwh - 0.4).abs() < 0.00001);
        }
    }
}
