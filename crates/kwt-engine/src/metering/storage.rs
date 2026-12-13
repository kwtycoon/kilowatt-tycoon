//! Installed generation, storage capacity and energy conservation.
use super::accumulate_tick;
use bevy::prelude::*;
fn at_default_reserve(value: &f32) -> bool {
    *value == default_reserve()
}

/// Solar array state - tracks installed capacity and current generation
#[derive(Resource, Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SolarState {
    /// Total installed solar capacity (kW peak)
    pub installed_kw_peak: f32,
    /// Current generation (kW) - updated by power dispatch
    pub current_generation_kw: f32,
    /// Total energy generated this session (kWh)
    pub total_generated_kwh: f32,
    #[serde(skip)]
    pub(crate) generated_carry: f64,
}

impl Default for SolarState {
    fn default() -> Self {
        Self {
            installed_kw_peak: 0.0,
            current_generation_kw: 0.0,
            total_generated_kwh: 0.0,
            generated_carry: 0.,
        }
    }
}

impl SolarState {
    pub fn record_generation(&mut self, kwh: f32) {
        accumulate_tick(
            &mut self.total_generated_kwh,
            &mut self.generated_carry,
            kwh,
        );
    }

    /// Calculate current generation based on installed capacity and time of day
    pub fn update_generation(&mut self, generation_factor: f32) {
        self.current_generation_kw = self.installed_kw_peak * generation_factor;
    }

    /// Add installed solar capacity
    pub fn add_capacity(&mut self, kw: f32) {
        self.installed_kw_peak += kw;
    }

    /// Remove installed solar capacity
    pub fn remove_capacity(&mut self, kw: f32) {
        self.installed_kw_peak = (self.installed_kw_peak - kw).max(0.0);
    }
}

/// BESS operating mode
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum BessMode {
    #[default]
    PeakShaving,
    /// Charge during off-peak, discharge during on-peak (TOU schedule driven).
    TouArbitrage,
    /// Discharge to grid when a grid event makes export profitable, charge when idle.
    /// Requires challenge_level >= 2 (grid events active).
    GridExport,
    Backup,
    Manual,
}

impl BessMode {
    pub fn display_name(&self) -> &'static str {
        match self {
            BessMode::PeakShaving => "Peak Shaving",
            BessMode::TouArbitrage => "TOU Arbitrage",
            BessMode::GridExport => "Grid Export",
            BessMode::Backup => "Backup",
            BessMode::Manual => "Manual",
        }
    }

    pub fn next(&self) -> Self {
        match self {
            BessMode::PeakShaving => BessMode::TouArbitrage,
            BessMode::TouArbitrage => BessMode::GridExport,
            BessMode::GridExport => BessMode::Backup,
            BessMode::Backup => BessMode::Manual,
            BessMode::Manual => BessMode::PeakShaving,
        }
    }

    pub fn prev(&self) -> Self {
        match self {
            BessMode::PeakShaving => BessMode::Manual,
            BessMode::TouArbitrage => BessMode::PeakShaving,
            BessMode::GridExport => BessMode::TouArbitrage,
            BessMode::Backup => BessMode::GridExport,
            BessMode::Manual => BessMode::Backup,
        }
    }

    /// Returns `(peak_shave_threshold, charge_threshold)` defaults for this mode.
    /// Only `PeakShaving` actually uses these thresholds in the dispatch system.
    pub fn default_thresholds(&self) -> (f32, f32) {
        match self {
            BessMode::PeakShaving => (0.65, 0.35),
            _ => (0.65, 0.35),
        }
    }
}

#[derive(serde::Serialize, serde::Deserialize, Debug, Default, Clone)]
pub(crate) struct BatteryCarry {
    stored: f64,
    charged: f64,
    discharged: f64,
}

/// Battery Energy Storage System (BESS) state
#[derive(Resource, Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct BessState {
    /// Total installed capacity (kWh)
    pub capacity_kwh: f32,
    /// Maximum charge rate (kW)
    pub max_charge_kw: f32,
    /// Maximum discharge rate (kW)
    pub max_discharge_kw: f32,
    /// Current state of charge (kWh)
    pub soc_kwh: f32,
    #[serde(skip)]
    pub(crate) carry: BatteryCarry,
    /// Fraction held back by all automatic dispatch modes.
    #[serde(
        default = "default_reserve",
        skip_serializing_if = "at_default_reserve"
    )]
    pub reserve_fraction: f32,
    /// Round-trip efficiency (0.0-1.0)
    pub round_trip_efficiency: f32,
    /// Current charge/discharge power (positive = discharge, negative = charge)
    pub current_power_kw: f32,
    /// Operating mode
    pub mode: BessMode,
    /// Total energy discharged this session (kWh)
    pub total_discharged_kwh: f32,
    /// Total energy charged this session (kWh)
    pub total_charged_kwh: f32,
    /// Peak shaving threshold as fraction of site capacity (0.0-1.0)
    pub peak_shave_threshold: f32,
    /// Charge threshold as fraction of site capacity (below this, charge during off-peak)
    pub charge_threshold: f32,
}

fn default_reserve() -> f32 {
    0.10
}

impl Default for BessState {
    fn default() -> Self {
        Self {
            capacity_kwh: 0.0,
            max_charge_kw: 0.0,
            max_discharge_kw: 0.0,
            soc_kwh: 0.0,
            carry: default(),
            reserve_fraction: default_reserve(),
            round_trip_efficiency: 0.90,
            current_power_kw: 0.0,
            mode: BessMode::PeakShaving,
            total_discharged_kwh: 0.0,
            total_charged_kwh: 0.0,
            peak_shave_threshold: 0.65,
            charge_threshold: 0.35,
        }
    }
}

impl BessState {
    pub fn adjust_capacity(&mut self, capacity: f32, power: f32) {
        self.capacity_kwh = capacity;
        self.max_charge_kw = power;
        self.max_discharge_kw = power;
        if self.soc_kwh > capacity {
            self.soc_kwh = capacity;
            self.carry.stored = 0.;
        }
    }

    /// Get state of charge as percentage (0-100)
    pub fn soc_percent(&self) -> f32 {
        if self.capacity_kwh > 0.0 {
            (self.soc_kwh / self.capacity_kwh * 100.0).clamp(0.0, 100.0)
        } else {
            0.0
        }
    }

    /// Calculate available discharge energy (kWh)
    pub fn available_discharge_kwh(&self) -> f32 {
        self.soc_kwh
    }

    pub fn stored_kwh(&self) -> f64 {
        f64::from(self.soc_kwh) + self.carry.stored
    }

    /// Calculate available charge headroom (kWh)
    pub fn available_charge_kwh(&self) -> f32 {
        self.capacity_kwh - self.soc_kwh
    }

    /// Discharge the battery (returns actual energy discharged in kWh)
    pub fn discharge(&mut self, requested_kwh: f32, delta_seconds: f32) -> f32 {
        let max_power_kwh = self.max_discharge_kw * (delta_seconds / 3600.0);
        let actual_kwh = requested_kwh.min(max_power_kwh).min(self.soc_kwh);

        if actual_kwh >= self.soc_kwh {
            self.soc_kwh = 0.;
            self.carry.stored = 0.;
        } else {
            accumulate_tick(&mut self.soc_kwh, &mut self.carry.stored, -actual_kwh);
        }
        accumulate_tick(
            &mut self.total_discharged_kwh,
            &mut self.carry.discharged,
            actual_kwh,
        );
        self.current_power_kw = actual_kwh / (delta_seconds / 3600.0);

        actual_kwh
    }

    /// Charge the battery (returns actual energy charged in kWh)
    pub fn charge(&mut self, requested_kwh: f32, delta_seconds: f32) -> f32 {
        let max_power_kwh = self.max_charge_kw * (delta_seconds / 3600.0);
        let headroom = self.available_charge_kwh();
        // Account for efficiency losses during charging
        let actual_kwh = requested_kwh
            .min(max_power_kwh)
            .min(headroom / self.round_trip_efficiency);

        let stored = actual_kwh * self.round_trip_efficiency;
        if stored >= headroom {
            self.soc_kwh = self.capacity_kwh;
            self.carry.stored = 0.;
        } else {
            accumulate_tick(&mut self.soc_kwh, &mut self.carry.stored, stored);
        }
        accumulate_tick(
            &mut self.total_charged_kwh,
            &mut self.carry.charged,
            actual_kwh,
        );
        self.current_power_kw = -(actual_kwh / (delta_seconds / 3600.0));

        actual_kwh
    }

    /// Add installed BESS capacity
    pub fn add_capacity(&mut self, capacity_kwh: f32, max_power_kw: f32) {
        self.capacity_kwh += capacity_kwh;
        self.max_charge_kw += max_power_kw;
        self.max_discharge_kw += max_power_kw;
        // Start at 50% SOC
        self.soc_kwh += capacity_kwh * 0.5;
    }

    /// Remove installed BESS capacity
    pub fn remove_capacity(&mut self, capacity_kwh: f32, max_power_kw: f32) {
        self.capacity_kwh = (self.capacity_kwh - capacity_kwh).max(0.0);
        self.max_charge_kw = (self.max_charge_kw - max_power_kw).max(0.0);
        self.max_discharge_kw = (self.max_discharge_kw - max_power_kw).max(0.0);
        // Clamp SOC to new capacity
        if self.soc_kwh >= self.capacity_kwh {
            self.soc_kwh = self.capacity_kwh;
            self.carry.stored = 0.;
        }
    }

    /// Reset BESS for new session
    pub fn reset(&mut self) {
        self.soc_kwh = self.capacity_kwh * 0.5;
        self.carry = default();
        self.current_power_kw = 0.0;
        self.total_discharged_kwh = 0.0;
        self.total_charged_kwh = 0.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selling_a_battery_keeps_the_energy_the_rest_can_hold() {
        for (stored, kept) in [(300., 200.), (201., 200.), (200., 200.), (120., 120.)] {
            let mut pack = BessState {
                capacity_kwh: 400.,
                soc_kwh: stored,
                ..Default::default()
            };
            pack.adjust_capacity(200., 100.);
            assert_eq!((pack.capacity_kwh, pack.max_discharge_kw), (200., 100.));
            assert_eq!(pack.soc_kwh, kept, "{stored} kWh stored");
            pack.adjust_capacity(0., 0.);
            assert_eq!(pack.soc_kwh, 0.);
        }
    }
}
