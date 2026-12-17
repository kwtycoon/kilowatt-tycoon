//! Site energy resources for power dispatch, utility billing, solar, and battery storage.

mod balance;
pub use balance::{EnergyBalance, EnergyInterval};

use super::game_clock::accumulate_tick;
use bevy::math::ops;
use bevy::prelude::*;
use std::collections::VecDeque;

/// Time-of-use period enumeration
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TouPeriod {
    #[default]
    OffPeak,
    OnPeak,
}

impl TouPeriod {
    pub fn display_name(&self) -> &'static str {
        match self {
            TouPeriod::OffPeak => "Off-Peak",
            TouPeriod::OnPeak => "On-Peak",
        }
    }
}

/// Site energy configuration - tariff rates and day cycle settings
#[derive(Resource, Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SiteEnergyConfig {
    /// Length of a simulated day in game seconds (for solar curve)
    pub day_length_game_seconds: f32,
    /// Demand averaging window in game seconds (900 = 15 minutes)
    pub demand_window_seconds: f32,
    /// Off-peak energy rate ($/kWh)
    pub off_peak_rate: f32,
    /// On-peak energy rate ($/kWh)
    pub on_peak_rate: f32,
    /// Demand charge rate ($/kW of 15-min peak)
    pub demand_rate_per_kw: f32,
    /// Start of on-peak period as fraction of day (0.0-1.0)
    pub on_peak_start: f32,
    /// End of on-peak period as fraction of day (0.0-1.0)
    pub on_peak_end: f32,
    /// Off-peak solar export buyback rate ($/kWh) -- wholesale price
    pub off_peak_export_rate: f32,
    /// On-peak solar export buyback rate ($/kWh) -- higher demand period
    pub on_peak_export_rate: f32,
}

impl Default for SiteEnergyConfig {
    fn default() -> Self {
        Self {
            day_length_game_seconds: 86400.0, // 24 hours = 86400 game seconds
            demand_window_seconds: 900.0,     // 15 minutes
            off_peak_rate: 0.12,
            on_peak_rate: 0.28,
            demand_rate_per_kw: 15.0,
            on_peak_start: 0.375, // 9am in a 24h day
            on_peak_end: 0.875,   // 9pm in a 24h day
            off_peak_export_rate: 0.04,
            on_peak_export_rate: 0.08,
        }
    }
}

impl SiteEnergyConfig {
    /// Vietnam-style two-component tariff for ScooterHub.
    /// Punitive capacity charge and 30-minute demand window force aggressive DLM.
    pub fn scooter_hub() -> Self {
        Self {
            demand_window_seconds: 1800.0, // 30-minute integration window (Vietnam model)
            demand_rate_per_kw: 25.0,      // punitive capacity charge
            on_peak_rate: 0.35,            // higher on-peak rate
            ..Self::default()
        }
    }

    /// Get the current TOU period based on game time
    pub fn current_tou_period(&self, game_time: f32) -> TouPeriod {
        let day_fraction =
            (game_time % self.day_length_game_seconds) / self.day_length_game_seconds;
        let peak = if self.on_peak_start > self.on_peak_end {
            day_fraction >= self.on_peak_start || day_fraction < self.on_peak_end
        } else {
            day_fraction >= self.on_peak_start && day_fraction < self.on_peak_end
        };
        if peak {
            TouPeriod::OnPeak
        } else {
            TouPeriod::OffPeak
        }
    }

    /// Get the current energy rate based on TOU period
    pub fn current_rate(&self, game_time: f32) -> f32 {
        match self.current_tou_period(game_time) {
            TouPeriod::OffPeak => self.off_peak_rate,
            TouPeriod::OnPeak => self.on_peak_rate,
        }
    }

    /// Get the current solar export buyback rate based on TOU period
    pub fn current_export_rate(&self, game_time: f32) -> f32 {
        match self.current_tou_period(game_time) {
            TouPeriod::OffPeak => self.off_peak_export_rate,
            TouPeriod::OnPeak => self.on_peak_export_rate,
        }
    }

    /// Get solar generation factor (0.0-1.0) based on time of day
    /// Uses a bell curve peaking at "noon" (day_fraction = 0.5)
    pub fn solar_generation_factor(&self, game_time: f32) -> f32 {
        let day_fraction =
            (game_time % self.day_length_game_seconds) / self.day_length_game_seconds;

        // Solar only generates during daylight (roughly 6am-6pm, or 0.25-0.75 of day)
        let sunrise = 0.25;
        let sunset = 0.75;

        if day_fraction < sunrise || day_fraction > sunset {
            return 0.0;
        }

        // Normalize to 0-1 within daylight hours
        let daylight_fraction = (day_fraction - sunrise) / (sunset - sunrise);

        // Bell curve: sin^2 for smooth rise/fall
        let angle = daylight_fraction * std::f32::consts::PI;
        let s = ops::sin(angle);
        s * s
    }
}

/// Rolling demand sample for 15-minute average tracking
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct DemandSample {
    /// End of this contiguous interval in game seconds.
    game_time: f32,
    power_kw: f32,
    #[serde(default, skip_serializing_if = "meter_default")]
    refill_kw: f32,
    /// Old saves represented each reading with equal weight.
    #[serde(default = "one_second")]
    seconds: f64,
}

// An unchanged legacy meter or battery must round-trip without adding
// empty readings to a saved company.
pub(super) fn meter_default<T: PartialEq + Default>(value: &T) -> bool {
    *value == T::default()
}

fn at_default_reserve(value: &f32) -> bool {
    *value == default_reserve()
}

fn one_second() -> f64 {
    1.
}

/// Rolling integrals avoid rescanning up to 15 minutes at render rate.
#[derive(Debug, Clone, Default)]
struct DemandWindow {
    seconds: f64,
    kw_seconds: f64,
    refill_seconds: f64,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct MeterCarry {
    off_peak: f64,
    on_peak: f64,
    cost: f64,
    export: f64,
    revenue: f64,
    battery_revenue: f64,
    pub(crate) maintenance: f64,
    pub(crate) amenity: f64,
    pub(crate) warranty: f64,
}

/// Days in a billing period for demand charge amortization.
/// Demand charges are monthly; we project a daily cost by dividing by this.
pub const DAYS_PER_BILLING_PERIOD: f32 = 30.0;

/// Utility meter - tracks grid import and demand peaks
#[derive(Resource, Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct UtilityMeter {
    /// Rolling samples for demand window averaging
    demand_samples: VecDeque<DemandSample>,
    #[serde(skip)]
    window: DemandWindow,
    #[serde(skip)]
    pub(crate) carry: MeterCarry,
    #[serde(default, skip_serializing_if = "meter_default")]
    pub energy: EnergyBalance,
    /// Last completed utility reading, consumed by OpenADR.
    #[serde(skip)]
    pub interval: Option<EnergyInterval>,
    #[serde(skip)]
    pub(crate) pending: Option<EnergyInterval>,
    #[serde(default, skip_serializing_if = "meter_default")]
    pub peak_without_refill_kw: f32,
    #[serde(default, skip_serializing_if = "meter_default")]
    pub battery_export_revenue: f32,
    #[serde(default, skip_serializing_if = "meter_default")]
    partial_demand_charge: f32,
    #[serde(default, skip_serializing_if = "meter_default")]
    partial_kw: f32,
    /// Current rolling average (kW)
    pub current_avg_kw: f32,
    /// Highest complete demand window this session (kW)
    pub peak_demand_kw: f32,
    /// Total energy imported during off-peak (kWh)
    pub off_peak_kwh: f32,
    /// Total energy imported during on-peak (kWh)
    pub on_peak_kwh: f32,
    /// Current grid import (kW) - set by power dispatch
    pub current_grid_import_kw: f32,
    /// Accumulated utility cost this session
    pub total_energy_cost: f32,
    /// Projected daily demand charge (peak_demand_kw * rate / 30).
    /// This is the daily amortized portion of a monthly demand charge.
    /// Flushed to ledger at day-end.
    pub demand_charge: f32,
    /// Total energy exported to the grid (kWh)
    pub total_exported_kwh: f32,
    /// Accumulated credit from both solar and storage exports this session
    pub total_export_revenue: f32,
}

impl Default for UtilityMeter {
    fn default() -> Self {
        Self {
            demand_samples: VecDeque::new(),
            window: default(),
            carry: default(),
            energy: default(),
            interval: None,
            pending: None,
            peak_without_refill_kw: 0.,
            battery_export_revenue: 0.,
            partial_demand_charge: 0.,
            partial_kw: 0.,
            current_avg_kw: 0.0,
            peak_demand_kw: 0.0,
            off_peak_kwh: 0.0,
            on_peak_kwh: 0.0,
            current_grid_import_kw: 0.0,
            total_energy_cost: 0.0,
            demand_charge: 0.0,
            total_exported_kwh: 0.0,
            total_export_revenue: 0.0,
        }
    }
}

impl UtilityMeter {
    /// Uniform single-second readings, useful for fixed-rate telemetry.
    pub fn add_sample(&mut self, game_time: f32, power_kw: f32, window_seconds: f32) {
        self.add_interval(game_time, power_kw, window_seconds, 1.);
    }

    /// Each reading is the average power during one simulation tick.
    /// A frame in service can represent 1/2880 of a frame at Fast.
    pub(crate) fn add_interval(
        &mut self,
        game_time: f32,
        power_kw: f32,
        window_seconds: f32,
        delta_seconds: f32,
    ) {
        self.measure_demand(game_time, power_kw, 0., window_seconds, delta_seconds);
    }

    /// Integrate both total import and the portion excluding battery refill.
    /// Between two sample edges the rolling mean is linear. Check each edge,
    /// including those that expire partway through a Fast tick.
    pub(crate) fn measure_demand(
        &mut self,
        game_time: f32,
        power_kw: f32,
        refill_kw: f32,
        window_seconds: f32,
        delta_seconds: f32,
    ) {
        if delta_seconds <= 0. || window_seconds <= 0. {
            return;
        }
        let window = &mut self.window;
        let samples = &mut self.demand_samples;
        if let Some(last) = samples.back()
            && game_time - last.game_time - delta_seconds
                > (game_time.abs() * f32::EPSILON * 2.).max(0.001)
        {
            // A gap in externally supplied readings ends contiguous coverage.
            samples.clear();
            *window = default();
        }
        if window.seconds == 0. {
            for sample in samples.iter() {
                window.seconds += sample.seconds;
                window.kw_seconds += sample.seconds * f64::from(sample.power_kw);
                window.refill_seconds += sample.seconds * f64::from(sample.refill_kw);
            }
        }

        let width = f64::from(window_seconds);
        let mut left = f64::from(delta_seconds);
        let refill_kw = refill_kw.clamp(0., power_kw.max(0.));
        while left > 1e-10 {
            let room = width - window.seconds;
            let step = if room > 1e-8 {
                left.min(room)
            } else if let Some(first) = samples.front_mut() {
                let drop = left.min(first.seconds);
                window.seconds -= drop;
                window.kw_seconds -= drop * f64::from(first.power_kw);
                window.refill_seconds -= drop * f64::from(first.refill_kw);
                first.seconds -= drop;
                if first.seconds <= 1e-10 {
                    samples.pop_front();
                }
                drop
            } else {
                break;
            };
            window.seconds += step;
            window.kw_seconds += step * f64::from(power_kw);
            window.refill_seconds += step * f64::from(refill_kw);
            left -= step;
            if let Some(last) = samples.back_mut()
                && last.power_kw == power_kw
                && last.refill_kw == refill_kw
            {
                last.game_time = game_time;
                last.seconds += step;
            } else {
                samples.push_back(DemandSample {
                    game_time,
                    power_kw,
                    refill_kw,
                    seconds: step,
                });
            }
            if window.seconds + width * f64::from(f32::EPSILON) >= width {
                self.peak_demand_kw = self.peak_demand_kw.max((window.kw_seconds / width) as f32);
                self.peak_without_refill_kw = self
                    .peak_without_refill_kw
                    .max(((window.kw_seconds - window.refill_seconds) / width) as f32);
            }
        }
        self.current_avg_kw = (window.kw_seconds / window.seconds).max(0.) as f32;
        // Short shifts close with the unused portion of the first window at zero.
        self.partial_kw = if window.seconds < width {
            (window.kw_seconds / width).max(0.) as f32
        } else {
            0.
        };
    }

    /// Demand if the shift ended now, including the first partial window.
    pub fn closing_demand_kw(&self) -> f32 {
        self.peak_demand_kw.max(self.partial_kw)
    }

    pub fn closing_demand_charge(&self) -> f32 {
        self.demand_charge.max(self.partial_demand_charge)
    }

    /// Add imported energy and cost. At service speed individual ticks can
    /// be smaller than the f32 resolution of the accumulated daily total.
    pub fn add_energy(&mut self, kwh: f32, tou_period: TouPeriod, rate: f32) {
        let (counter, leftover) = match tou_period {
            TouPeriod::OffPeak => (&mut self.off_peak_kwh, &mut self.carry.off_peak),
            TouPeriod::OnPeak => (&mut self.on_peak_kwh, &mut self.carry.on_peak),
        };
        accumulate_tick(counter, leftover, kwh);
        accumulate_tick(
            &mut self.total_energy_cost,
            &mut self.carry.cost,
            kwh * rate,
        );
    }

    /// Update demand charge based on current peak (projected daily portion of monthly charge)
    pub fn update_demand_charge(&mut self, demand_rate_per_kw: f32, multiplier: f32) {
        self.partial_demand_charge =
            self.partial_kw * demand_rate_per_kw * multiplier / DAYS_PER_BILLING_PERIOD;
        self.demand_charge =
            self.peak_demand_kw * demand_rate_per_kw * multiplier / DAYS_PER_BILLING_PERIOD;
    }

    /// Add exported energy and revenue
    pub fn add_export(&mut self, kwh: f32, rate: f32) {
        accumulate_tick(&mut self.total_exported_kwh, &mut self.carry.export, kwh);
        accumulate_tick(
            &mut self.total_export_revenue,
            &mut self.carry.revenue,
            kwh * rate,
        );
    }

    pub fn latest(&self, timestamp: f32) -> Option<EnergyInterval> {
        self.interval.filter(|s| s.timestamp == timestamp)
    }

    pub(crate) fn record_battery_export(&mut self, kwh: f32, rate: f32) {
        accumulate_tick(
            &mut self.battery_export_revenue,
            &mut self.carry.battery_revenue,
            kwh * rate,
        );
    }

    /// Get total imported energy (kWh)
    pub fn total_imported_kwh(&self) -> f32 {
        self.off_peak_kwh + self.on_peak_kwh
    }

    /// Get total utility cost (energy + demand)
    pub fn total_cost(&self) -> f32 {
        self.total_energy_cost + self.closing_demand_charge()
    }

    /// The journal posts these three amounts separately. Rounding the net
    /// instead can disagree with the sum of the displayed lines by a cent.
    pub fn net_bill(&self) -> f32 {
        use super::ledger::posted_amount;
        (posted_amount(self.total_energy_cost) + posted_amount(self.closing_demand_charge())
            - posted_amount(self.total_export_revenue)) as f32
    }

    /// Reset meter (for new session)
    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod meter_tests {
    use super::*;

    #[test]
    fn utility_preview_adds_the_posted_cents() {
        let meter = UtilityMeter {
            total_energy_cost: 21.616,
            demand_charge: 131.236,
            total_export_revenue: 0.003,
            ..default()
        };
        assert_eq!(meter.net_bill(), 152.86);
    }

    #[test]
    fn demand_peak_can_occur_between_two_fast_readings() {
        let mut meter = UtilityMeter::default();
        meter.add_interval(600., 0., 900., 600.);
        meter.add_interval(900., 100., 900., 300.);
        meter.add_interval(1800., 50., 900., 900.);
        // At t=1500 the quiet time expires, then the 100 kW load ages out.
        assert!((meter.peak_demand_kw - 200. / 3.).abs() < 0.001);
        assert_eq!(meter.current_avg_kw, 50.);
    }

    #[test]
    fn ninety_percent_of_the_window_at_low_load_keeps_its_weight_during_service() {
        for fps in [30, 120] {
            let mut meter = UtilityMeter::default();
            meter.add_interval(900., 10., 900., 900.);
            for i in 1..=90 * fps {
                let t = 900. + i as f32 / fps as f32;
                meter.add_interval(t, 110., 900., 1. / fps as f32);
            }
            assert!((meter.current_avg_kw - 20.).abs() < 0.001);
            assert!((meter.peak_demand_kw - 20.).abs() < 0.001);
            assert_eq!(meter.demand_samples.len(), 2);
            // The first 45 seconds of heavier demand now fall outside the window.
            meter.add_interval(1845., 10., 900., 855.);
            assert!((meter.current_avg_kw - 15.).abs() < 0.001);
            assert!((meter.peak_demand_kw - 20.).abs() < 0.001);
        }
    }

    #[test]
    fn subsecond_energy_and_money_survive_a_busy_shift() {
        let mut meter = UtilityMeter::default();
        meter.add_energy(8192., TouPeriod::OffPeak, 0.25);
        meter.add_export(8192., 0.125);
        for _ in 0..5400 {
            meter.add_energy(1. / 5400., TouPeriod::OffPeak, 0.25);
            meter.add_export(1. / 5400., 0.125);
        }
        assert_eq!(meter.total_imported_kwh(), 8193.);
        assert_eq!(meter.total_exported_kwh, 8193.);
        assert_eq!(meter.total_energy_cost, 2048.25);
        assert_eq!(meter.total_export_revenue, 1024.125);
    }

    #[test]
    fn solar_and_storage_keep_small_real_time_allocations() {
        let mut battery = BessState::default();
        battery.add_capacity(1024., 50.);
        let mut solar = SolarState::default();
        solar.record_generation(512.);
        let dt = 1. / 120.;
        for _ in 0..5400 {
            solar.record_generation(50. * dt / 3600.);
            battery.charge(50. * dt / 3600., dt);
        }
        assert_eq!(solar.total_generated_kwh, 512.625);
        assert_eq!(battery.soc_kwh, 512.5625);
        assert!((battery.total_charged_kwh - 0.625).abs() < 0.00001);
        for _ in 0..5400 {
            battery.discharge(50. * dt / 3600., dt);
        }
        assert_eq!(battery.soc_kwh, 511.9375);
        assert!((battery.total_discharged_kwh - 0.625).abs() < 0.00001);
    }

    #[test]
    fn meters_from_older_saves_can_resume_with_timed_readings() {
        let mut meter = UtilityMeter::default();
        meter.add_sample(10., 90., 900.);
        let mut data = serde_json::to_value(&meter).unwrap();
        data["demand_samples"][0]
            .as_object_mut()
            .unwrap()
            .remove("seconds");
        let mut restored: UtilityMeter = serde_json::from_value(data).unwrap();
        restored.add_interval(12., 30., 900., 2.);
        assert_eq!(restored.current_avg_kw, 50.);
        assert_eq!(restored.peak_demand_kw, 0.);
    }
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
    generated_carry: f64,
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
    pub(crate) fn record_generation(&mut self, kwh: f32) {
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

#[derive(Debug, Default, Clone)]
struct BatteryCarry {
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
    carry: BatteryCarry,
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
    pub(crate) fn adjust_capacity(&mut self, capacity: f32, power: f32) {
        self.capacity_kwh = capacity;
        self.max_charge_kw = power;
        self.max_discharge_kw = power;
        if self.soc_kwh > capacity {
            self.soc_kwh = capacity * 0.5;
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

    pub(crate) fn stored_kwh(&self) -> f64 {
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

/// Type of grid event that temporarily modifies import and export rates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum GridEventType {
    RecordDemand,
    GeneratorTrip,
    TransmissionConstraint,
    HeatEmergency,
    UnexpectedPlantOutage,
    RenewableShortfall,
    GridCongestion,
    /// Vietnam-style grid brownout: utility capacity temporarily reduced by 40%.
    Brownout,
}

impl GridEventType {
    pub const ALL: &[GridEventType] = &[
        GridEventType::RecordDemand,
        GridEventType::GeneratorTrip,
        GridEventType::TransmissionConstraint,
        GridEventType::HeatEmergency,
        GridEventType::UnexpectedPlantOutage,
        GridEventType::RenewableShortfall,
        GridEventType::GridCongestion,
        GridEventType::Brownout,
    ];

    pub fn name(&self) -> &'static str {
        match self {
            GridEventType::RecordDemand => "Record Demand",
            GridEventType::GeneratorTrip => "Generator Trip",
            GridEventType::TransmissionConstraint => "Transmission Constraint",
            GridEventType::HeatEmergency => "Heat Emergency",
            GridEventType::UnexpectedPlantOutage => "Plant Outage",
            GridEventType::RenewableShortfall => "Renewable Shortfall",
            GridEventType::GridCongestion => "Grid Congestion",
            GridEventType::Brownout => "Brownout",
        }
    }

    pub fn headline(&self, weather: crate::resources::WeatherType) -> &'static str {
        use crate::resources::WeatherType;
        match self {
            GridEventType::RecordDemand => match weather {
                WeatherType::Heatwave | WeatherType::Sunny => {
                    "Everyone's cranking the AC - grid maxed out!"
                }
                WeatherType::Cold => "Heaters on full blast - grid maxed out!",
                _ => "Record energy demand - grid maxed out!",
            },
            GridEventType::GeneratorTrip => "Major generator tripped offline - prices spiking!",
            GridEventType::TransmissionConstraint => "Power lines jammed - local rates surging!",
            GridEventType::HeatEmergency => "Heat wave declared - grid operator calls emergency!",
            GridEventType::UnexpectedPlantOutage => "Power plant down - wholesale prices soaring!",
            GridEventType::RenewableShortfall => {
                "Wind died, clouds rolled in - renewables tanking!"
            }
            GridEventType::GridCongestion => "Grid bottleneck - congestion fees kicking in!",
            GridEventType::Brownout => "Grid brownout declared - utility slashing your capacity!",
        }
    }

    /// Relative weight for this event given the current weather.
    /// A weight of 0.0 means the event cannot occur in that weather.
    pub fn weather_weight(&self, weather: crate::resources::WeatherType) -> f32 {
        use crate::resources::WeatherType;
        match self {
            GridEventType::HeatEmergency => match weather {
                WeatherType::Heatwave => 3.0,
                WeatherType::Sunny => 1.0,
                WeatherType::Overcast => 0.5,
                WeatherType::Rainy | WeatherType::Cold => 0.0,
            },
            GridEventType::RecordDemand => match weather {
                WeatherType::Heatwave => 2.0,
                WeatherType::Sunny => 1.5,
                WeatherType::Overcast => 1.0,
                WeatherType::Rainy | WeatherType::Cold => 0.5,
            },
            GridEventType::RenewableShortfall => match weather {
                WeatherType::Rainy => 2.0,
                WeatherType::Overcast => 1.5,
                WeatherType::Cold => 1.0,
                WeatherType::Sunny | WeatherType::Heatwave => 0.5,
            },
            GridEventType::Brownout => match weather {
                WeatherType::Heatwave => 3.0,
                WeatherType::Sunny => 1.5,
                WeatherType::Overcast => 0.5,
                WeatherType::Rainy | WeatherType::Cold => 0.0,
            },
            GridEventType::GeneratorTrip
            | GridEventType::TransmissionConstraint
            | GridEventType::UnexpectedPlantOutage
            | GridEventType::GridCongestion => 1.0,
        }
    }

    pub fn import_multiplier(&self) -> f32 {
        match self {
            GridEventType::RecordDemand => 1.5,
            GridEventType::GeneratorTrip => 1.3,
            GridEventType::TransmissionConstraint => 1.4,
            GridEventType::HeatEmergency => 2.0,
            GridEventType::UnexpectedPlantOutage => 1.5,
            GridEventType::RenewableShortfall => 1.2,
            GridEventType::GridCongestion => 1.3,
            GridEventType::Brownout => 2.5,
        }
    }

    pub fn export_multiplier(&self) -> f32 {
        match self {
            GridEventType::RecordDemand => 3.0,
            GridEventType::GeneratorTrip => 4.0,
            GridEventType::TransmissionConstraint => 3.5,
            GridEventType::HeatEmergency => 5.0,
            GridEventType::UnexpectedPlantOutage => 6.0,
            GridEventType::RenewableShortfall => 2.5,
            GridEventType::GridCongestion => 2.0,
            GridEventType::Brownout => 8.0,
        }
    }

    /// Fraction of grid capacity removed during this event (0.0 = none).
    /// Only `Brownout` reduces capacity; all others just affect rates.
    pub fn capacity_reduction(&self) -> f32 {
        match self {
            GridEventType::Brownout => 0.40,
            _ => 0.0,
        }
    }
}

/// Per-site grid event state.
///
/// Tracks active grid events that apply temporary multipliers to both
/// import and export TOU rates for sites with `challenge_level >= 2`.
/// Level 1 sites never tick this and use plain TOU rates.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct GridEventState {
    /// Active grid event (if any)
    pub active_event: Option<GridEventType>,
    /// Game time at which the active grid event expires
    pub event_end_time: f32,
    /// Game time of the last grid-event roll (to throttle rolls to ~1/hr)
    pub last_event_roll_time: f32,
    /// Export revenue accumulated during grid events today (reset at day boundary)
    pub event_revenue_today: f32,
    /// Revenue accumulated during the current grid event (reset when event ends)
    pub current_event_revenue: f32,
    /// Import surcharge cost accumulated during grid events today (reset at day boundary)
    pub event_import_surcharge_today: f32,
    /// Best (highest export multiplier) grid event seen today
    pub best_event_type: Option<GridEventType>,
    /// Export multiplier of the best grid event seen today
    pub best_event_export_multiplier: f32,
}

impl Default for GridEventState {
    fn default() -> Self {
        Self {
            active_event: None,
            event_end_time: 0.0,
            last_event_roll_time: 0.0,
            event_revenue_today: 0.0,
            current_event_revenue: 0.0,
            event_import_surcharge_today: 0.0,
            best_event_type: None,
            best_event_export_multiplier: 0.0,
        }
    }
}

impl GridEventState {
    /// Current import multiplier (1.0 when no event is active).
    pub fn current_import_multiplier(&self) -> f32 {
        self.active_event.map_or(1.0, |e| e.import_multiplier())
    }

    /// Current export multiplier (1.0 when no event is active).
    pub fn current_export_multiplier(&self) -> f32 {
        self.active_event.map_or(1.0, |e| e.export_multiplier())
    }

    /// Advance grid event state for this tick.
    ///
    /// `challenge_level`: site difficulty -- controls event probability
    /// `game_time`: current absolute game time (for event timing)
    /// `weather`: current weather, used to weight which events can occur
    /// `rng`: random number generator
    pub fn tick(
        &mut self,
        challenge_level: u8,
        game_time: f32,
        weather: crate::resources::WeatherType,
        rng: &mut impl rand::Rng,
    ) {
        if self.active_event.is_some() && game_time >= self.event_end_time {
            self.active_event = None;
        }

        let event_chance = match challenge_level {
            0..=1 => 0.0,
            2 => 0.05,
            3 => 0.12,
            4 => 0.18,
            _ => 0.25,
        };

        let hours_since_last_roll = (game_time - self.last_event_roll_time) / 3600.0;
        if self.active_event.is_none() && hours_since_last_roll >= 1.0 && event_chance > 0.0 {
            self.last_event_roll_time = game_time;

            let roll: f32 = rng.random();
            if roll < event_chance {
                let total_weight: f32 = GridEventType::ALL
                    .iter()
                    .map(|e| e.weather_weight(weather))
                    .sum();

                if total_weight > 0.0 {
                    let mut pick = rng.random::<f32>() * total_weight;
                    let mut chosen = GridEventType::ALL[0];
                    for &candidate in GridEventType::ALL {
                        let w = candidate.weather_weight(weather);
                        pick -= w;
                        if pick <= 0.0 {
                            chosen = candidate;
                            break;
                        }
                    }

                    let duration_hours: f32 = 2.0 + rng.random::<f32>() * 4.0;
                    let duration_seconds = duration_hours * 3600.0;

                    self.active_event = Some(chosen);
                    self.event_end_time = game_time + duration_seconds;
                    self.current_event_revenue = 0.0;
                }
            }
        }

        if let Some(event) = self.active_event
            && event.export_multiplier() > self.best_event_export_multiplier
        {
            self.best_event_export_multiplier = event.export_multiplier();
            self.best_event_type = Some(event);
        }
    }

    /// Reset daily tracking (call at day boundary)
    pub fn reset_daily(&mut self) {
        self.active_event = None;
        self.event_end_time = 0.0;
        self.last_event_roll_time = 0.0;
        self.event_revenue_today = 0.0;
        self.current_event_revenue = 0.0;
        self.event_import_surcharge_today = 0.0;
        self.best_event_type = None;
        self.best_event_export_multiplier = 0.0;
    }
}

/// Carbon credit market rates for renewable energy incentives
#[derive(Resource, Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct CarbonCreditMarket {
    /// Current rate in dollars per 500 kWh (fluctuates 50-100)
    pub rate_per_500kwh: f32,
}

impl Default for CarbonCreditMarket {
    fn default() -> Self {
        Self {
            rate_per_500kwh: 75.0, // Start at $0.15/kWh
        }
    }
}

impl CarbonCreditMarket {
    /// Rate per kWh ($0.10-$0.20, centered at $0.15)
    pub fn rate_per_kwh(&self) -> f32 {
        self.rate_per_500kwh / 500.0
    }

    /// Randomize rate within bounds (call at start of each day)
    pub fn fluctuate(&mut self, rng: &mut impl rand::Rng) {
        // Random value between 50.0 and 100.0 ($0.10-$0.20 per kWh)
        self.rate_per_500kwh = rng.random_range(50.0..=100.0);
    }
}
