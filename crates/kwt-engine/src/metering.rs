//! Utility rates, demand windows and interval billing shared by both hosts.
use crate::energy::{EnergyBalance, EnergyInterval};
mod station;
pub use station::*;
mod storage;
mod tariff;
use bevy::prelude::*;
use rust_decimal::Decimal;
use std::collections::VecDeque;
#[cfg(feature = "northstar")]
pub(crate) use storage::BatteryCarry;
pub use storage::{BessMode, BessState, SolarState};
pub use tariff::{SiteEnergyConfig, TouPeriod};

/// Keep the fraction lost on rounding each frame. During a long shift a
/// service tick can be smaller than one step on a clock or a power meter.
pub fn accumulate_tick(counter: &mut f32, leftover: &mut f64, delta: f32) {
    let total = f64::from(*counter) + f64::from(delta) + *leftover;
    *counter = total as f32;
    *leftover = total - f64::from(*counter);
}

/// Apply the same cent rounding as a journal posting to estimates and receipts.
pub fn posted_amount(value: f32) -> f64 {
    use rust_decimal::prelude::ToPrimitive;
    to_decimal(value).to_f64().unwrap_or(0.)
}

pub fn to_decimal(value: f32) -> Decimal {
    Decimal::from_f32_retain(value)
        .unwrap_or(Decimal::ZERO)
        .round_dp(2)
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
pub fn meter_default<T: PartialEq + Default>(value: &T) -> bool {
    *value == T::default()
}

fn one_second() -> f64 {
    1.
}

/// Rolling integrals avoid rescanning up to 15 minutes at render rate.
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, Default)]
pub(crate) struct DemandWindow {
    seconds: f64,
    kw_seconds: f64,
    refill_seconds: f64,
}

#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, Default)]
pub(crate) struct MeterCarry {
    off_peak: f64,
    on_peak: f64,
    cost: f64,
    export: f64,
    revenue: f64,
    battery_revenue: f64,
}

/// Fractional remainders for the site's operating expenses. Reset with the meter.
#[derive(serde::Serialize, serde::Deserialize, Default, Debug, Clone)]
pub struct CostCarry {
    pub maintenance: f64,
    pub amenity: f64,
    pub warranty: f64,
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
    pub(crate) window: DemandWindow,
    #[serde(skip)]
    pub(crate) carry: MeterCarry,
    #[serde(skip)]
    pub cost_carry: CostCarry,
    #[serde(default, skip_serializing_if = "meter_default")]
    pub energy: EnergyBalance,
    /// Last completed utility reading, consumed by OpenADR.
    #[serde(skip)]
    pub interval: Option<EnergyInterval>,
    #[serde(skip)]
    pending: Option<EnergyInterval>,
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
            cost_carry: default(),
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
    /// Current readings for a read-only consumer. A checkpoint always keeps
    /// the complete meter, including the private rolling demand window.
    pub fn readings(&self) -> Self {
        Self {
            demand_samples: default(),
            window: default(),
            carry: default(),
            cost_carry: default(),
            pending: None,
            ..*self
        }
    }

    pub fn stage(&mut self, sample: EnergyInterval) {
        self.pending = Some(sample);
    }

    pub fn pending(&self) -> Option<&EnergyInterval> {
        self.pending.as_ref()
    }

    /// Consume one dispatch exactly once. The host supplies energy still held
    /// by open visits and receives each tariff period's event totals in order.
    pub fn bill_pending(
        &mut self,
        tariff: &SiteEnergyConfig,
        demand_multiplier: f32,
        open_energy: impl FnOnce() -> f64,
        mut event_charges: impl FnMut(f32, f32),
    ) -> Option<EnergyInterval> {
        let mut sample = self.pending.take()?;
        self.energy.record(&sample);
        self.energy.open = open_energy().min(self.energy.unsettled_kwh());
        let grid = sample.grid;
        let grid_kw = grid.current_kw;
        self.current_grid_import_kw = grid_kw;
        let refill = (grid_kw - (grid.gross_load_kw - grid.solar_kw).max(0.)).max(0.);
        self.measure_demand(
            sample.end,
            grid_kw,
            refill,
            tariff.demand_window_seconds,
            sample.seconds,
        );

        for (period, seconds) in tariff.tariff_parts(sample.end, sample.seconds) {
            if seconds <= 0. {
                continue;
            }
            let hours = seconds / 3600.;
            let buy = tariff.rate(period);
            let sell = match period {
                TouPeriod::OnPeak => tariff.on_peak_export_rate,
                TouPeriod::OffPeak => tariff.off_peak_export_rate,
            };
            let imported = grid_kw * hours;
            let buy_rate = buy * sample.import_multiplier;
            self.add_energy(imported, period, buy_rate);
            sample.import_rate += buy_rate * (seconds / sample.seconds);
            let surcharge = imported * buy * (sample.import_multiplier - 1.).max(0.);
            let exported = grid.export_kw * hours;
            let price = sell * sample.export_multiplier;
            sample.export_rate += price * (seconds / sample.seconds);
            self.add_export(exported, price);
            self.record_battery_export(grid.battery_export_kw() * hours, price);
            event_charges(surcharge, exported * price);
        }
        self.interval = Some(sample);
        self.update_demand_charge(tariff.demand_rate_per_kw, demand_multiplier);
        Some(sample)
    }

    /// Uniform single-second readings, useful for fixed-rate telemetry.
    pub fn add_sample(&mut self, game_time: f32, power_kw: f32, window_seconds: f32) {
        self.add_interval(game_time, power_kw, window_seconds, 1.);
    }

    /// Each reading is the average power during one simulation tick.
    /// A frame in service can represent 1/2880 of a frame at Fast.
    pub fn add_interval(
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
    fn measure_demand(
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

    fn record_battery_export(&mut self, kwh: f32, rate: f32) {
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
    fn a_tariff_boundary_is_billed_exactly_once() {
        let tariff = SiteEnergyConfig::default();
        let mut meter = UtilityMeter::default();
        meter.stage(EnergyInterval {
            grid: crate::energy::GridImport {
                current_kw: 60.,
                gross_load_kw: 60.,
                ..default()
            },
            end: tariff.day_length_game_seconds * tariff.on_peak_start + 30.,
            seconds: 60.,
            import_multiplier: 1.,
            export_multiplier: 1.,
            ..default()
        });
        let sample = meter.bill_pending(&tariff, 1., || 0., |_, _| {}).unwrap();
        assert_eq!((meter.on_peak_kwh, meter.off_peak_kwh), (0.5, 0.5));
        assert_eq!(
            sample.import_rate,
            (tariff.off_peak_rate + tariff.on_peak_rate) / 2.
        );
        assert!(
            meter
                .bill_pending(&tariff, 1., || panic!(), |_, _| panic!())
                .is_none()
        );
        assert_eq!(meter.total_imported_kwh(), 1.);
    }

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
