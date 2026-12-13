//! One stable first-come dispatch for customer sessions and service pulses.
//! The caller supplies hardware in physical order, even for idle cabinets.
use crate::{
    energy::GridImport,
    metering::{BessState, SiteEnergyConfig, UtilityMeter},
    rack::{Conversion, PowerFlow},
};
use bevy::prelude::Entity;
mod board;
mod panel;
mod station;
pub use board::*;
pub use panel::*;
pub use station::*;
mod electrical;
mod limits;
mod storage;
pub use electrical::*;
pub use limits::Capacity;

/// Policy controlling when excess solar generation is exported to the grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum SolarExportPolicy {
    /// No export; excess solar is curtailed (wasted).
    #[default]
    Never,
    /// Export only surplus after self-consumption and BESS charging.
    ExcessOnly,
    /// Prioritize grid export over BESS charging (skips storing excess solar in battery).
    MaxExport,
}

impl SolarExportPolicy {
    pub fn display_name(&self) -> &'static str {
        match self {
            SolarExportPolicy::Never => "Never",
            SolarExportPolicy::ExcessOnly => "Excess Only",
            SolarExportPolicy::MaxExport => "Max Export",
        }
    }

    pub fn next(&self) -> Self {
        match self {
            SolarExportPolicy::Never => SolarExportPolicy::ExcessOnly,
            SolarExportPolicy::ExcessOnly => SolarExportPolicy::MaxExport,
            SolarExportPolicy::MaxExport => SolarExportPolicy::Never,
        }
    }

    pub fn prev(&self) -> Self {
        match self {
            SolarExportPolicy::Never => SolarExportPolicy::MaxExport,
            SolarExportPolicy::ExcessOnly => SolarExportPolicy::Never,
            SolarExportPolicy::MaxExport => SolarExportPolicy::ExcessOnly,
        }
    }
}

/// A single connected cabinet's peak request. Reserve peak capacity before
/// averaging a short service pulse over the tick.
pub struct Request {
    pub unit: Entity,
    pub index: usize,
    pub start: f32,
    pub branch: Branch,
    pub conversion: Conversion,
    pub power_factor: f32,
    pub duty: f32,
    pub kw: f32,
    pub kva: f32,
}

impl Request {
    pub fn deliver(self, flow: &mut PowerFlow) {
        flow.output_kw = self.kw * self.duty;
        flow.input_kw = self.conversion.input_kw(flow.output_kw);
        flow.input_kva = flow.input_kw / self.power_factor;
        flow.slot_kw = self.conversion.share.map(|v| v * flow.output_kw);
    }
}

impl GridImport {
    /// Accumulate in the caller's fixed equipment order, independent of
    /// the order in which sessions claimed the available capacity.
    pub fn add_flow(&mut self, flow: PowerFlow) {
        if flow.service {
            self.service_kw += flow.output_kw;
        } else {
            self.vehicle_kw += flow.output_kw;
        }
        self.gross_load_kw += flow.input_kw;
        self.gross_load_kva += flow.input_kva;
    }
    pub fn finish(&mut self, policy: SolarExportPolicy) {
        self.calculate();
        if policy == SolarExportPolicy::Never {
            self.export_kw = self.battery_export_kw();
        }
    }
}

pub struct Dispatch<'a> {
    pub tariff: &'a SiteEnergyConfig,
    pub meter: &'a UtilityMeter,
    pub end: f32,
    pub seconds: f32,
    pub solar_kw: f32,
    pub solar_policy: SolarExportPolicy,
    pub export_multiplier: f32,
    pub limit_kva: f32,
    pub import_limit_kw: Option<f32>,
}
impl Dispatch<'_> {
    /// Mutate the battery once. Return real storage contribution and
    /// the binding constraint, keeping utility kW and kVA limits distinct.
    pub fn allocate(
        &self,
        mut supply: Capacity,
        pack: &mut BessState,
        active_sessions: &mut [Request],
    ) -> (f32, SupplyLimit) {
        // Sort by session start time (FCFS - earlier sessions get priority)
        let mut limit = SupplyLimit::None;
        active_sessions.sort_by(|a, b| a.start.total_cmp(&b.start));
        let mut gross_charger_load_kw = 0.;
        let mut gross_charger_load_kva = 0.;
        for request in active_sessions.iter_mut() {
            let (kva, binding) = supply.reserve(request.branch, request.index, request.kva);
            limit = limit.max(binding);
            let ratio = if request.kva > 0. {
                kva / request.kva
            } else {
                0.
            };
            request.kw *= ratio;
            request.kva = kva;
            gross_charger_load_kw += request.conversion.input_kw(request.kw) * request.duty;
            gross_charger_load_kva += kva * request.duty;
        }
        let bess_contribution_kw =
            self.storage(pack, gross_charger_load_kw, gross_charger_load_kva);
        let site_limit_kva = self.limit_kva;
        let solar_kw = self.solar_kw;

        // Solar and the battery are upstream. Only the utility ceiling is
        // reduced by an event, and only this last constraint sees their offset.
        let mut grid_budget = (site_limit_kva + solar_kw + bess_contribution_kw).max(0.);
        let mut real_budget = self
            .import_limit_kw
            .map(|limit| (limit + solar_kw + bess_contribution_kw).max(0.));
        for request in active_sessions {
            let mut used = grid_budget.min(request.kva);
            if let Some(remaining) = &mut real_budget {
                let pf = request.power_factor;
                used = used.min(*remaining / pf);
                *remaining = (*remaining - used * pf).max(0.);
            }
            if request.kva - used > 0.001 {
                limit = limit.max(SupplyLimit::Grid);
            }
            let ratio = if request.kva > 0. {
                used / request.kva
            } else {
                0.
            };
            request.kw *= ratio;
            grid_budget = (grid_budget - used).max(0.);
        }
        (bess_contribution_kw, limit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::metering::BessMode;

    #[test]
    fn customers_keep_arrival_order_ahead_of_service_under_a_real_power_cap() {
        let request = |index, start| Request {
            unit: Entity::PLACEHOLDER,
            index,
            start,
            branch: Branch {
                breaker: Breaker {
                    volts: 480,
                    poles: Poles::Three,
                    amps: 100,
                    zone: Zone::Land,
                },
                input_amps: 80,
                phase: None,
            },
            conversion: Conversion {
                efficiency: 1.,
                ..Default::default()
            },
            power_factor: 0.8,
            duty: 1.,
            kw: 8.,
            kva: 10.,
        };
        let mut requests = [
            request(0, f32::INFINITY),
            request(1, 5.),
            request(2, 2.),
            request(3, 5.),
        ];
        let supply = Capacity::new(4, 100., [100.].into_iter(), 100., 1.);
        let dispatch = Dispatch {
            tariff: &SiteEnergyConfig::default(),
            meter: &UtilityMeter::default(),
            end: 60.,
            seconds: 60.,
            solar_kw: 2.,
            solar_policy: SolarExportPolicy::Never,
            export_multiplier: 1.,
            limit_kva: 100.,
            import_limit_kw: Some(10.),
        };
        let (_, limit) = dispatch.allocate(supply, &mut BessState::default(), &mut requests);
        assert_eq!(limit, SupplyLimit::Grid);
        assert_eq!(
            requests.map(|r| (r.index, r.kw)),
            [(2, 8.), (1, 4.), (3, 0.), (0, 0.)]
        );
    }

    /// One large customer ahead of a battery. Return storage kW (negative
    /// while charging), customer kW and the power imported at the site meter.
    fn limited(
        mode: BessMode,
        hour: f32,
        load: f32,
        solar_kw: f32,
        import_limit_kw: Option<f32>,
        stored: f32,
    ) -> (f32, f32, f32) {
        let pf = 0.95;
        let mut requests = [Request {
            unit: Entity::PLACEHOLDER,
            index: 0,
            start: 1.,
            branch: Branch {
                breaker: Breaker {
                    volts: 480,
                    poles: Poles::Three,
                    amps: 400,
                    zone: Zone::Land,
                },
                input_amps: 320,
                phase: None,
            },
            conversion: Conversion {
                efficiency: 1.,
                ..Default::default()
            },
            power_factor: pf,
            duty: 1.,
            kw: load,
            kva: load / pf,
        }];
        let mut pack = BessState {
            capacity_kwh: 200.,
            max_charge_kw: 100.,
            max_discharge_kw: 100.,
            soc_kwh: stored,
            mode,
            ..Default::default()
        };
        let mut meter = UtilityMeter::default();
        meter.peak_demand_kw = 150.;
        meter.peak_without_refill_kw = 150.;
        let dispatch = Dispatch {
            tariff: &SiteEnergyConfig::default(),
            meter: &meter,
            end: hour * 3600.,
            seconds: 1. / 30.,
            solar_kw,
            solar_policy: SolarExportPolicy::Never,
            export_multiplier: 1.,
            limit_kva: 500.,
            import_limit_kw,
        };
        let supply = Capacity::new(1, 500., [500.].into_iter(), 500., 1.);
        let (storage, _) = dispatch.allocate(supply, &mut pack, &mut requests);
        let cars = requests[0].kw;
        (storage, cars, cars - solar_kw - storage)
    }

    #[test]
    fn storage_never_breaks_an_import_limit_or_charges_ahead_of_customers() {
        for mode in [
            BessMode::PeakShaving,
            BessMode::TouArbitrage,
            BessMode::GridExport,
            BessMode::Backup,
            BessMode::Manual,
        ] {
            for hour in [3., 8., 12., 18., 22.] {
                for load in [0., 20., 120.] {
                    for solar in [0., 15., 60.] {
                        for stored in [0., 20., 50., 190.] {
                            for cap in [0., 10., 45.] {
                                let (storage, cars, import) =
                                    limited(mode, hour, load, solar, Some(cap), stored);
                                let case = format!(
                                    "{mode:?} at {hour}:00, {load} kW, {solar} kW solar, {stored} kWh, {cap} kW limit: storage {storage}, cars {cars}, import {import}"
                                );
                                assert!(import <= cap + 0.01, "{case}");
                                assert!(storage >= 0. || cars >= load - 0.01, "{case}");
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn storage_charges_within_the_import_limit_and_covers_a_curtailment() {
        let near = |(a, b, c): (f32, f32, f32), (x, y, z): (f32, f32, f32)| {
            assert!(
                (a - x).abs() < 0.05 && (b - y).abs() < 0.05 && (c - z).abs() < 0.05,
                "storage {a}, cars {b}, import {c}"
            );
        };
        let shave = BessMode::PeakShaving;
        // Overnight, only the room left under the limit goes to storage.
        near(
            limited(shave, 5., 20., 0., Some(45.), 50.),
            (-25., 20., 45.),
        );
        // In the evening, storage covers the power the limit takes away.
        for mode in [shave, BessMode::TouArbitrage, BessMode::GridExport] {
            near(
                limited(mode, 18., 120., 0., Some(45.), 190.),
                (75., 120., 45.),
            );
        }
        // Without an import limit the original policy is unchanged.
        near(limited(shave, 5., 20., 0., None, 50.), (-100., 20., 120.));
        near(limited(shave, 18., 120., 0., None, 190.), (0., 120., 120.));
        // At the reserve there is nothing to give, so the limit cuts the car.
        near(
            limited(shave, 18., 120., 0., Some(45.), 20.),
            (0., 45., 45.),
        );
    }
}
