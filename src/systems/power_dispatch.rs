//! Translate campaign operating conditions into one shared dispatch interval.
use crate::resources::{
    CharacterKind, EnvironmentState, GameClock, GameState, MultiSiteManager, SiteState,
    TechnicianState,
};
use crate::systems::hacker::HACKER_OVERLOAD_POWER_DENSITY;
use bevy::prelude::*;
use kwt_engine::dispatch::{DispatchSettings, DispatchSite, Service, StationDispatch};

impl SiteState {
    pub(crate) fn live_supply(
        &self,
        banks: &Query<&crate::components::Transformer>,
    ) -> crate::resources::SiteSupply {
        Service::from(self).supply(self.id, banks.iter())
    }

    fn dispatch_site(&mut self) -> DispatchSite<'_> {
        DispatchSite {
            id: self.id,
            service: Service {
                grid: &self.grid,
                kind: self.archetype.into(),
                grid_capacity_kva: self.grid_capacity_kva,
            },
            solar: &mut self.solar_state,
            battery: &mut self.bess_state,
            meter: &mut self.utility_meter,
            tariff: &self.site_energy_config,
            pricing: &self.service_strategy.pricing,
        }
    }
}

/// Refresh after construction and after protection operates. Neither depends
/// on a session, a positive meter reading, or the clock being unpaused.
pub fn sync_site_supply(
    mut sites: ResMut<MultiSiteManager>,
    banks: Query<&crate::components::Transformer>,
) {
    let Some(site) = sites.active_site_mut() else {
        return;
    };
    for bank in &banks {
        if bank.site_id == site.id && (bank.on_fire || bank.destroyed) {
            site.grid.record_transformer_failure(bank.grid_pos);
        }
    }
    let supply = site.live_supply(&banks);
    if !supply.energized() {
        site.voltage_state.current_voltage_pct = 0.;
        site.supply_limit = crate::resources::SupplyLimit::Shutdown;
    } else if !site.supply.energized() {
        // Thermal protection also recorded zero on the last faulted interval.
        // Don't carry that trip into the first interval with replacement gear.
        if site.thermal_throttle_factor == 0. {
            site.thermal_throttle_factor = 1.;
        }
        if site.voltage_state.current_voltage_pct == 0. {
            site.voltage_state.current_voltage_pct = 100.;
        }
        if site.supply_limit == crate::resources::SupplyLimit::Shutdown {
            site.supply_limit = crate::resources::SupplyLimit::None;
        }
    }
    site.supply = supply;
}

pub fn power_dispatch_system(
    mut dispatch: StationDispatch<CharacterKind>,
    mut multi_site: ResMut<MultiSiteManager>,
    mut game_state: ResMut<GameState>,
    game_clock: Res<GameClock>,
    time: Res<Time>,
    environment: Res<EnvironmentState>,
    technician: Option<Res<TechnicianState>>,
) {
    if game_clock.is_paused() {
        return;
    }
    let Some(site) = multi_site.active_site_mut() else {
        return;
    };
    if game_clock.energy_closed() {
        dispatch.close(site.dispatch_site());
        site.grid_import = default();
        return;
    }
    let overload = site.hacker_overload_remaining_secs > 0.;
    let density = if overload {
        HACKER_OVERLOAD_POWER_DENSITY
    } else {
        site.service_strategy.target_power_density
    };
    let settings = DispatchSettings {
        seconds: game_clock.energy_seconds(time.delta_secs()),
        end: game_clock.energy_end(),
        timestamp: game_clock.total_game_time,
        limit_kva: site.dispatch_limit_kva(),
        throttle: site.thermal_throttle_factor,
        bypass_throttle: overload,
        demand_multiplier: density
            * environment.current_weather.charger_health_multiplier()
            * site
                .archetype
                .cold_charging_multiplier(environment.temperature_f),
        sunlight: environment.current_weather.solar_multiplier(),
        solar_policy: site.service_strategy.solar_export_policy,
        import_multiplier: site.grid_events.current_import_multiplier(),
        export_multiplier: site.grid_events.current_export_multiplier(),
    };
    if let Some(result) = dispatch.run(site.dispatch_site(), settings, |e| {
        technician.as_ref().is_some_and(|t| t.blocks_charger(e))
    }) {
        site.grid_import = result.grid;
        site.supply_limit = result.limit;
        site.charger_utilization = result.utilization;
        if result.overloaded {
            game_state.grid_overload_triggered = true;
        }
    }
}

/// Compatibility helper for callers with a filtered game query.
pub fn charger_utilization(
    chargers: &Query<
        (
            Entity,
            &crate::components::Charger,
            &crate::components::BelongsToSite,
        ),
        Without<crate::components::Driver>,
    >,
    site_id: crate::resources::SiteId,
) -> f32 {
    kwt_engine::dispatch::charger_utilization(
        chargers
            .iter()
            .filter(|(_, _, owner)| owner.site_id == site_id)
            .map(|(_, c, _)| c),
    )
}

#[cfg(test)]
use crate::{
    components::{BelongsToSite, Charger, Driver, DriverState},
    resources::{SiteConfig, SiteId, SupplyLimit},
};
#[cfg(test)]
mod protection_tests;
#[cfg(test)]
mod storage;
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
}
