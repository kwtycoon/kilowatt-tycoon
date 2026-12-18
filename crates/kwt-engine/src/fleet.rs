//! Shared contract terms, delivery windows and daily performance.
//! Hosts choose site identities, issue offers and post payments.
use crate::driver::VehicleType;
use serde::Deserialize;

/// A time window during which fleet vehicles arrive.
#[derive(Debug, Clone, Deserialize, serde::Serialize)]
pub struct FleetTimeWindow {
    pub start_hour: u32,
    pub end_hour: u32,
    pub vehicle_count: u32,
}

impl FleetTimeWindow {
    /// Divide [start,end) into equal slots, with a vehicle due at the start
    /// of each. The previous floor(count * progress) only reached count
    /// *after* the window had closed. Count today's slots, even if a window
    /// wraps past midnight and the daily counters were reset in the middle.
    pub fn vehicles_due(&self, seconds: f32) -> u32 {
        let start = self.start_hour as f32 * 3600.;
        let end = self.end_hour as f32 * 3600.;
        let day = 86_400.0;
        let inside = if start <= end {
            (start..end).contains(&seconds)
        } else {
            (start..day).contains(&seconds) || (0.0..end).contains(&seconds)
        };
        if !inside || self.vehicle_count == 0 {
            return 0;
        }
        let duration = if end > start {
            end - start
        } else {
            day - start + end
        };
        let spacing = duration / self.vehicle_count as f32;
        (0..self.vehicle_count)
            .filter(|&n| (start + n as f32 * spacing).rem_euclid(day) <= seconds)
            .count() as u32
    }
}

/// Serialisable color for JSON data files.
#[derive(Debug, Clone, Deserialize, serde::Serialize)]
pub struct SrgbColor {
    pub r: f32,
    pub g: f32,
    pub b: f32,
}

/// A fleet contract definition loaded from JSON.
#[derive(Debug, Clone, Deserialize, serde::Serialize)]
pub struct FleetContractDef<S> {
    pub id: String,
    pub company_name: String,
    pub company_color: SrgbColor,
    pub vehicle_types: Vec<VehicleType>,
    pub vehicles_per_day: u32,
    pub time_windows: Vec<FleetTimeWindow>,
    pub contracted_price_per_kwh: f32,
    pub daily_payment: f32,
    pub penalty_per_miss: f32,
    pub reputation_penalty_per_miss: i32,
    pub max_breaches_before_termination: u32,
    pub termination_fine: f32,
    pub site_archetype: S,
}

/// Runtime state for an accepted fleet contract.
#[derive(Debug, Clone, serde::Serialize, Deserialize)]
pub struct ActiveFleetContract<S> {
    pub def: FleetContractDef<S>,

    pub vehicles_spawned_today: u32,
    pub vehicles_charged_today: u32,
    pub vehicles_missed_today: u32,

    /// Per-window spawn tracking for the current day.
    pub window_spawned: Vec<u32>,

    /// Cumulative breaches across ALL days.
    pub breaches_total: u32,
    pub terminated: bool,
    pub day_accepted: u32,
}

impl<S> ActiveFleetContract<S> {
    pub fn new(def: FleetContractDef<S>, day: u32) -> Self {
        let window_count = def.time_windows.len();
        Self {
            def,
            vehicles_spawned_today: 0,
            vehicles_charged_today: 0,
            vehicles_missed_today: 0,
            window_spawned: vec![0; window_count],
            breaches_total: 0,
            terminated: false,
            day_accepted: day,
        }
    }

    pub fn reset_daily(&mut self) {
        self.vehicles_spawned_today = 0;
        self.vehicles_charged_today = 0;
        self.vehicles_missed_today = 0;
        self.window_spawned.fill(0);
    }

    /// Returns `true` if this breach caused contract termination.
    pub fn record_breach(&mut self) -> bool {
        self.vehicles_missed_today += 1;
        self.breaches_total += 1;
        if self.breaches_total >= self.def.max_breaches_before_termination {
            self.terminated = true;
        }
        self.terminated
    }

    pub fn record_charged(&mut self) {
        self.vehicles_charged_today += 1;
    }

    pub fn breaches_remaining(&self) -> u32 {
        self.def
            .max_breaches_before_termination
            .saturating_sub(self.breaches_total)
    }

    pub fn retainer_earned(&self) -> f32 {
        if self.terminated {
            0.0
        } else {
            self.def.daily_payment
        }
    }

    pub fn penalties_today(&self) -> f32 {
        let fine = if self.terminated && self.vehicles_missed_today > 0 {
            self.def.termination_fine
        } else {
            0.0
        };
        self.vehicles_missed_today as f32 * self.def.penalty_per_miss + fine
    }
}
