//! Meter boundary is the AC utility connection. Imports and exports are
//! positive, storage is measured inside the pack, sales at the outlet.
use super::{GridImport, SiteEnergyConfig, TouPeriod};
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

    pub(crate) fn record(&mut self, i: &EnergyInterval) {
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
#[derive(Clone, Copy, Debug, Default)]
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

impl SiteEnergyConfig {
    /// Split the average metered energy when one Fast frame straddles
    /// a tariff change. No time slicing of the equipment state is needed.
    pub(crate) fn tariff_parts(&self, end: f32, seconds: f32) -> [(TouPeriod, f32); 2] {
        let start = end - seconds;
        let overlap = |a: f32, b: f32| {
            (end.min(b * self.day_length_game_seconds)
                - start.max(a * self.day_length_game_seconds))
            .clamp(0., seconds)
        };
        let on = match (self.current_tou_period(start), self.current_tou_period(end)) {
            (TouPeriod::OnPeak, TouPeriod::OnPeak) => seconds,
            _ if self.on_peak_end < self.on_peak_start => {
                seconds - overlap(self.on_peak_end, self.on_peak_start)
            }
            _ => overlap(self.on_peak_start, self.on_peak_end),
        };
        [(TouPeriod::OffPeak, seconds - on), (TouPeriod::OnPeak, on)]
    }

    pub fn hours_to_transition(&self, time: f32) -> f32 {
        let day = self.day_length_game_seconds;
        if self.on_peak_start == self.on_peak_end {
            return day / 3600.;
        }
        let edge = match self.current_tou_period(time) {
            TouPeriod::OffPeak => self.on_peak_start,
            TouPeriod::OnPeak => self.on_peak_end,
        } * day;
        (edge - time).rem_euclid(day) / 3600.
    }
}
