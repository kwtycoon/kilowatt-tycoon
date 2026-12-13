//! Gather a site's physical loads and stage a single interval for charging,
//! transformer heating and billing. The host supplies time and policy.
use super::{
    Board, CabinetSupply, Capacity, Dispatch, Electrical, Request, Service, SolarExportPolicy,
    SupplyLimit, position,
};
use crate::{
    charger::{Charger, ChargerState, PowerFlow},
    charging::customer_demand,
    control::{ImportLimit, OutletControl},
    driver::{Driver, DriverState, VehicleBattery},
    energy::{EnergyInterval, GridImport},
    metering::{BessState, SiteEnergyConfig, SolarState, UtilityMeter},
    power::Transformer,
    pricing::DynamicPricingConfig,
    site::{BelongsToSite, SiteId},
};
use bevy::{ecs::system::SystemParam, prelude::*};
use std::collections::HashMap;

pub struct DispatchSite<'a> {
    pub id: SiteId,
    pub service: Service<'a>,
    pub solar: &'a mut SolarState,
    pub battery: &'a mut BessState,
    pub meter: &'a mut UtilityMeter,
    pub tariff: &'a SiteEnergyConfig,
    pub pricing: &'a DynamicPricingConfig,
}

pub struct DispatchSettings {
    pub seconds: f32,
    pub end: f32,
    pub timestamp: f32,
    pub limit_kva: f32,
    pub throttle: f32,
    pub bypass_throttle: bool,
    pub demand_multiplier: f32,
    pub sunlight: f32,
    pub solar_policy: SolarExportPolicy,
    pub import_multiplier: f32,
    pub export_multiplier: f32,
}

pub struct DispatchResult {
    pub grid: GridImport,
    pub limit: SupplyLimit,
    pub utilization: f32,
    pub overloaded: bool,
}

#[derive(SystemParam)]
pub struct StationDispatch<'w, 's, O: Send + Sync + 'static> {
    chargers: Query<'w, 's, (Entity, &'static mut Charger<O>, &'static BelongsToSite)>,
    drivers: Query<'w, 's, &'static Driver>,
    controls: Query<'w, 's, &'static OutletControl>,
    import_limit: Option<Res<'w, ImportLimit>>,
    transformers: Query<'w, 's, &'static Transformer>,
    remaining: Local<'s, HashMap<Entity, (f32, VehicleBattery)>>,
}

impl<O: Send + Sync + 'static> StationDispatch<'_, '_, O> {
    /// Clear live readings without changing the last interval used for reporting.
    pub fn close(&mut self, site: DispatchSite) {
        site.meter.current_grid_import_kw = 0.;
        site.battery.current_power_kw = 0.;
        site.solar.current_generation_kw = 0.;
        for (_, mut unit, owner) in &mut self.chargers {
            if owner.site_id == site.id {
                unit.flow = default();
                unit.current_power_kw = 0.;
                unit.allocated_power_kw = 0.;
            }
        }
    }

    pub fn run(
        &mut self,
        site: DispatchSite,
        settings: DispatchSettings,
        blocked: impl Fn(Entity) -> bool,
    ) -> Option<DispatchResult> {
        let Self {
            chargers,
            drivers,
            controls,
            import_limit,
            transformers,
            remaining,
        } = self;
        let delta_game_seconds = settings.seconds;
        if delta_game_seconds <= 0. {
            return None;
        }
        let site_id = site.id;
        let service = site.service;
        let grid = service.grid;
        let mut limit = SupplyLimit::None;
        // Reconcile installed generation and storage before measuring the interval.
        if (site.solar.installed_kw_peak - grid.total_solar_kw).abs() > 0.1 {
            site.solar.installed_kw_peak = grid.total_solar_kw;
        }
        if (site.battery.capacity_kwh - grid.total_battery_kwh).abs() > 0.1 {
            site.battery
                .adjust_capacity(grid.total_battery_kwh, grid.total_battery_kw);
        }

        let site_limit_kva = settings.limit_kva;

        // The board is small (at most 36 installed units). Rebuild in physical
        // order, including idle cabinets, so a new session never moves a phase.
        let mut directory: Vec<_> = chargers
            .iter()
            .filter(|(_, _, owner)| owner.site_id == site_id)
            .map(|(id, c, _)| (position(&c.id, c.grid_position), id, CabinetSupply::from(c)))
            .collect();
        directory.sort_by_key(|(key, _, _)| *key);
        let transformer_kva = grid.total_transformer_capacity();
        let board = Board::new(grid.get_parking_bays().len(), directory.len(), 0);
        let gear = Electrical::new(service, board, directory.iter().map(|d| d.2));
        // The optional smart throttle can be bypassed. A fire shutdown and
        // the hardware limits remain effective even during an overload event.
        let mut throttle = settings.throttle;
        if settings.bypass_throttle && throttle > 0. {
            throttle = 1.;
        }
        if !service.supply(site_id, transformers.iter()).energized() {
            limit = SupplyLimit::Shutdown;
            throttle = 0.;
        }
        let supply = Capacity::new(
            board.columns(),
            gear.main.phase_kva,
            gear.rows.iter().map(|r| r.phase_kva),
            transformer_kva,
            throttle,
        );

        let solar_factor = site.tariff.solar_generation_factor(settings.end) * settings.sunlight;
        site.solar.update_generation(solar_factor);
        let solar_kw = site.solar.current_generation_kw;
        let mut active_sessions = Vec::with_capacity(directory.len());
        let mut total_requested_kva = 0.0_f32;

        // Limit demand before grid, solar and storage dispatch so energy sold
        // and purchased are based on the same final interval, even at fast speed.
        remaining.clear();
        for driver in drivers.iter() {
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
        let lineup = Lineup {
            panel: &gear,
            throttle,
            grid_capacity_kva: service.grid_capacity_kva,
            transformer_kva,
            settings: &settings,
        };
        for (index, &(_, entity, _)) in directory.iter().enumerate() {
            let Ok((_, mut charger, _)) = chargers.get_mut(entity) else {
                continue;
            };
            if let Some((request, clipped)) = lineup.request(
                index,
                entity,
                &mut charger,
                controls.get(entity).ok(),
                remaining.get(&entity).copied(),
                blocked(entity),
            ) {
                if clipped {
                    limit = limit.max(SupplyLimit::Cabinet);
                }
                total_requested_kva += request.kva * request.duty;
                active_sessions.push(request);
            }
        }

        let utilization = charger_utilization(
            chargers
                .iter()
                .filter(|(_, _, owner)| owner.site_id == site_id)
                .map(|(_, unit, _)| unit),
        );
        let overloaded = total_requested_kva > site_limit_kva && site_limit_kva > 0.;
        let start_kwh = site.battery.stored_kwh();
        let dispatch = Dispatch {
            tariff: site.tariff,
            meter: site.meter,
            end: settings.end,
            seconds: delta_game_seconds,
            solar_kw,
            solar_policy: settings.solar_policy,
            export_multiplier: settings.export_multiplier,
            limit_kva: site_limit_kva,
            import_limit_kw: import_limit.as_ref().and_then(|l| l.effective_kw()),
        };
        let (bess_contribution_kw, binding) =
            dispatch.allocate(supply, site.battery, &mut active_sessions);
        limit = limit.max(binding);
        for request in active_sessions {
            if let Ok((_, mut charger, _)) = chargers.get_mut(request.unit) {
                request.deliver(&mut charger.flow);
                if !charger.flow.service {
                    charger.allocated_power_kw = charger.flow.output_kw;
                }
            }
        }

        // Freeze the conversion point before heating or ageing a drawer.
        // Billing, transformer loading, and the cabinet all consume this same
        // interval. Only the customer term reaches the sales ledger.
        let mut grid = GridImport {
            solar_kw,
            bess_kw: bess_contribution_kw,
            ..default()
        };
        // Reuse board order for the floating-point sums. Reattaching
        // controls after a checkpoint can reorder the ECS query.
        for (_, entity, _) in directory {
            let Ok((_, mut charger, _)) = chargers.get_mut(entity) else {
                continue;
            };
            if !charger.is_charging {
                charger.requested_power_kw = 0.;
            }
            let spec = charger.rack_spec();
            let flow = charger.flow;
            grid.add_flow(flow);
            if flow.service {
                charger.pulse.advance(flow, delta_game_seconds);
            }
            charger.rack.run(spec, &flow, delta_game_seconds);
        }
        grid.finish(settings.solar_policy);

        site.meter.stage(EnergyInterval {
            grid,
            seconds: delta_game_seconds,
            end: settings.end,
            timestamp: settings.timestamp,
            start_kwh,
            end_kwh: site.battery.stored_kwh(),
            storage_loss_kw: (-bess_contribution_kw).max(0.)
                * (1. - site.battery.round_trip_efficiency),
            limit_kva: site_limit_kva,
            import_rate: 0.,
            export_rate: 0.,
            retail_price: site.pricing.interval_price(
                site.tariff,
                settings.end,
                delta_game_seconds,
                settings.import_multiplier,
                utilization,
            ),
            import_multiplier: settings.import_multiplier,
            export_multiplier: settings.export_multiplier,
        });

        site.solar
            .record_generation(solar_kw * (delta_game_seconds / 3600.0));
        Some(DispatchResult {
            grid,
            limit,
            utilization,
            overloaded,
        })
    }
}

/// Fraction of enabled chargers serving customers. Exclude disconnected cabinets.
pub fn charger_utilization<'a, O: 'a>(units: impl Iterator<Item = &'a Charger<O>>) -> f32 {
    let mut total = 0u32;
    let mut occupied = 0u32;
    for charger in units {
        if !charger.is_disabled && !charger.isolated {
            total += 1;
            if charger.state() == ChargerState::Charging {
                occupied += 1;
            }
        }
    }
    if total == 0 {
        0.
    } else {
        occupied as f32 / total as f32
    }
}

/// Per-cabinet limits depend on the complete installed panel. Inactive
/// cabinets retain their phase even when no driver requests power.
struct Lineup<'a> {
    panel: &'a Electrical,
    settings: &'a DispatchSettings,
    transformer_kva: f32,
    grid_capacity_kva: f32,
    throttle: f32,
}

impl Lineup<'_> {
    fn request<O>(
        &self,
        index: usize,
        entity: Entity,
        charger: &mut Charger<O>,
        control: Option<&OutletControl>,
        vehicle: Option<(f32, VehicleBattery)>,
        blocked: bool,
    ) -> Option<(Request, bool)> {
        if let Some(phase) = self.panel.branches[index].phase {
            charger.phase = phase;
        }
        // The profile is a per-cabinet maximum, independent of how many
        // customers share its upstream supply on this particular tick.
        let branch = self.panel.branches[index];
        let mut ceiling = branch.input_kva().min(if branch.phase.is_some() {
            self.panel.main.phase_kva
        } else {
            self.transformer_kva * self.throttle
        });
        ceiling = ceiling.min(self.grid_capacity_kva);
        let conversion = charger.conversion();
        charger.profile_kw = Some(if !charger.can_deliver_power() || self.throttle <= 0. {
            0.
        } else {
            charger
                .rated_power_kw
                .min(ceiling * charger.charger_type.power_factor() * conversion.efficiency)
        });
        if charger.is_charging {
            charger
                .opened_at
                .get_or_insert((self.settings.timestamp - self.settings.seconds).max(0.));
        } else if !charger.connectors.interrupted {
            charger.opened_at = None;
        }
        // Booking controls may be off for a service test. A physical
        // disconnect always inhibits both the socket and the test rig.
        let service = !charger.isolated
            && charger.connectors.service
            && !charger.is_charging
            && charger.pulse.seconds_left > 0.;
        let duty = if service {
            (charger.pulse.seconds_left / self.settings.seconds).min(1.)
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
            let request = charger.pulse.target_kw.min(conversion.capacity_kw);
            (f32::INFINITY, request)
        } else if charger.is_charging
            && charger.can_deliver_power()
            && !charger.connectors.interrupted
            && !blocked
        {
            // A drawer can trip or cool between ticks. Apply the physical
            // limit before density (the game's deliberate overdrive) and
            // before solar, battery dispatch or the final fractional step.
            let request = charger.requested_power_kw.min(charger.get_derated_power());
            let kw = customer_demand(
                charger.charger_type,
                charger.lead_set(),
                charger.rated_power_kw,
                request * self.settings.demand_multiplier,
                control,
                vehicle,
                self.settings.seconds,
            );
            (charger.session_start_game_time.unwrap_or(0.), kw)
        } else {
            return None;
        };
        if requested_kw > 0. {
            charger.flow.request_kw = requested_kw * duty;

            let kw = requested_kw.min(charger.rated_power_kw);
            let kva = charger.input_kva(kw);
            Some((
                Request {
                    unit: entity,
                    branch,
                    conversion,
                    power_factor: charger.charger_type.power_factor(),
                    index,
                    start: start_time,
                    duty,
                    kw,
                    kva,
                },
                requested_kw > charger.rated_power_kw,
            ))
        } else {
            None
        }
    }
}
