//! AC utility meter, pack storage and outlet sales use distinct energy boundaries.
use bevy::prelude::Resource;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EnergyBalance {
    pub imported: f64,
    pub solar: f64,
    pub opening_storage: f64,
    pub closing_storage: f64,
    pub vehicle: f64,
    /// Outlet energy for settled visits, including paid interruptions.
    pub settled: f64,
    /// Delivered to drivers who can still finish or resume a session.
    pub open: f64,
    pub service: f64,
    pub cabinet_loss: f64,
    pub storage_loss: f64,
    pub curtailed: f64,
    pub solar_export: f64,
    pub battery_export: f64,
    pub seconds: f64,
}

impl std::ops::AddAssign for EnergyBalance {
    fn add_assign(&mut self, other: Self) {
        self.imported += other.imported;
        self.solar += other.solar;
        self.opening_storage += other.opening_storage;
        self.closing_storage += other.closing_storage;
        self.vehicle += other.vehicle;
        self.settled += other.settled;
        self.open += other.open;
        self.service += other.service;
        self.cabinet_loss += other.cabinet_loss;
        self.storage_loss += other.storage_loss;
        self.curtailed += other.curtailed;
        self.solar_export += other.solar_export;
        self.battery_export += other.battery_export;
        self.seconds += other.seconds;
    }
}

impl EnergyBalance {
    /// Pending delivery while open, waived or abandoned delivery at close.
    pub fn unsettled_kwh(&self) -> f64 {
        (self.vehicle - self.settled).max(0.)
    }

    /// Outlet energy left behind by departures without settlement.
    pub fn unbilled_kwh(&self) -> f64 {
        (self.unsettled_kwh() - self.open).max(0.)
    }

    pub fn residual_kwh(&self) -> f64 {
        self.imported + self.solar + self.opening_storage
            - self.closing_storage
            - self.vehicle
            - self.service
            - self.cabinet_loss
            - self.storage_loss
            - self.curtailed
            - self.solar_export
            - self.battery_export
    }

    pub fn record(&mut self, i: &EnergyInterval) {
        let g = i.grid;
        let hours = f64::from(i.seconds) / 3600.;
        if self.seconds == 0. {
            self.opening_storage = i.start_kwh;
        }
        self.closing_storage = i.end_kwh;
        self.seconds += f64::from(i.seconds);
        self.imported += hours * f64::from(g.current_kw);
        self.solar += hours * f64::from(g.solar_kw);
        self.vehicle += hours * f64::from(g.vehicle_kw);
        self.service += hours * f64::from(g.service_kw);
        self.cabinet_loss += hours * f64::from(g.cabinet_loss_kw());
        self.storage_loss += hours * f64::from(i.storage_loss_kw);
        self.curtailed += hours * f64::from(g.curtailed_kw());
        self.solar_export += hours * f64::from(g.solar_export_kw());
        self.battery_export += hours * f64::from(g.battery_export_kw());
    }
}

impl GridImport {
    pub fn cabinet_loss_kw(&self) -> f32 {
        (self.gross_load_kw - self.vehicle_kw - self.service_kw).max(0.)
    }
    /// Local solar serves the site first. Only its surplus can be a solar sale.
    pub fn battery_export_kw(&self) -> f32 {
        (self.bess_kw - (self.gross_load_kw - self.solar_kw).max(0.))
            .clamp(0., self.export_kw.max(0.))
    }
    pub fn solar_export_kw(&self) -> f32 {
        self.export_kw - self.battery_export_kw()
    }
    pub fn curtailed_kw(&self) -> f32 {
        (self.solar_kw - self.gross_load_kw - (-self.bess_kw).max(0.) - self.solar_export_kw())
            .max(0.)
    }
}

/// Immutable sample shared by utility billing and site telemetry. Asset
/// changes, pause and day-end must never replay an earlier sample.
#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Debug, Default)]
pub struct EnergyInterval {
    pub grid: GridImport,
    pub seconds: f32,
    pub end: f32,
    pub timestamp: f32,
    pub start_kwh: f64,
    pub end_kwh: f64,
    pub storage_loss_kw: f32,
    pub limit_kva: f32,
    pub retail_price: f32,
    /// Time-weighted prices billed for the completed interval. Price signals
    /// at the end of the interval may already refer to the next tariff.
    pub import_rate: f32,
    pub export_rate: f32,
    pub import_multiplier: f32,
    pub export_multiplier: f32,
}

/// Resource tracking the computed grid import after solar/BESS contributions
/// Tracks both real power (kW) for billing and apparent power (kVA) for infrastructure.
#[derive(Resource, Debug, Clone, Copy, Default, serde::Serialize, serde::Deserialize)]
pub struct GridImport {
    /// Current grid import real power (kW) - what the utility meters for billing
    pub current_kw: f32,
    /// Current grid import apparent power (kVA) - what stresses infrastructure
    pub current_kva: f32,
    /// AC input to the chargers, before solar and storage (kW).
    pub gross_load_kw: f32,
    /// Vehicle-side output excludes converter losses and service tests.
    #[serde(default)]
    pub vehicle_kw: f32,
    /// Output to an on-site test load, with no corresponding driver sale.
    #[serde(default)]
    pub service_kw: f32,
    /// Site load before solar/BESS - apparent power (kVA)
    pub gross_load_kva: f32,
    /// Solar contribution (kW) - solar produces real power
    pub solar_kw: f32,
    /// BESS contribution (kW, positive = discharge reducing import)
    pub bess_kw: f32,
    /// Power being exported to the grid (kW) - excess solar sold back
    pub export_kw: f32,
}

impl GridImport {
    /// Calculate grid import from components (both kW and kVA)
    /// Note: Solar and BESS inject real power (kW), which reduces grid import
    /// but the power factor of the remaining load still applies.
    pub fn calculate(&mut self) {
        // Net real power = gross load - solar - BESS discharge
        // (BESS charging adds to grid import, so bess_kw negative = charging)
        let net_kw = self.gross_load_kw - self.solar_kw - self.bess_kw;

        if net_kw >= 0.0 {
            self.current_kw = net_kw;
            self.export_kw = 0.0;
        } else {
            // Surplus generation: export the excess
            self.current_kw = 0.0;
            self.export_kw = -net_kw;
        }

        // The battery charger has its own unity-PF supply. Import for
        // storage still registers when every breaker in the Garage is open.
        let ev_import = self.current_kw.min(self.gross_load_kw);
        self.current_kva = self.current_kw - ev_import;
        if self.gross_load_kw > 0. {
            self.current_kva += self.gross_load_kva * (ev_import / self.gross_load_kw);
        }
    }
}
