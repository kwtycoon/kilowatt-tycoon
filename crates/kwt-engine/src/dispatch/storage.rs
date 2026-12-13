//! Site storage sits upstream of the charging lineup. Automatic modes
//! preserve a reserve, and refill is subordinate to customers and test loads.
use super::{Dispatch, SolarExportPolicy};
use crate::metering::{BessMode, BessState, TouPeriod};

impl Dispatch<'_> {
    pub fn storage(&self, pack: &mut BessState, load_kw: f32, load_kva: f32) -> f32 {
        let limit = self.limit_kva;
        let seconds = self.seconds;
        let solar = self.solar_kw;
        let end = self.end;
        let net = (load_kw - solar).max(0.);
        let surplus = (solar - load_kw).max(0.);
        let pf = if load_kva > 0. {
            (load_kw / load_kva).clamp(0., 1.)
        } else {
            1.
        };
        let tariff = self.tariff;
        let meter = self.meter;
        pack.current_power_kw = 0.;
        let hours = seconds / 3600.;
        if pack.capacity_kwh <= 0. || hours <= 0. || pack.round_trip_efficiency <= 0. {
            return 0.;
        }
        let reserve = pack.capacity_kwh * pack.reserve_fraction.clamp(0., 1.);
        let usable = (pack.soc_kwh - reserve).max(0.);
        let discharge = pack.max_discharge_kw.min(usable / hours);
        let room = pack.available_charge_kwh().max(0.) / pack.round_trip_efficiency;
        let charge = pack.max_charge_kw.min(room / hours);
        let transition = tariff.hours_to_transition(end).max(hours);
        let peak = tariff.current_tou_period(end) == TouPeriod::OnPeak;
        let event = self.export_multiplier >= 2.;
        // The kW import limit binds the site meter, so it binds storage too.
        let import = self.import_limit_kw.unwrap_or(f32::INFINITY);
        let above_limit = (net - (limit * pf).min(import)).max(0.);
        // Only explicit Grid Export may send stored energy past the site meter.
        let desired = match pack.mode {
            BessMode::Manual | BessMode::Backup => return 0.,
            BessMode::GridExport if event => discharge,
            BessMode::PeakShaving => {
                let target = (limit * pf * pack.peak_shave_threshold)
                    .min(meter.peak_demand_kw)
                    .min(import);
                (net - target).max(0.)
            }
            BessMode::TouArbitrage if peak => {
                // Spread the remaining budget over the rest of the peak period.
                // A quiet hour leaves more available for the evening rush.
                above_limit.max(usable / transition).min(net)
            }
            _ => above_limit,
        };
        if desired > 0. {
            return pack.discharge(desired.min(discharge) * hours, seconds) / hours;
        }
        let solar_fill = if self.solar_policy == SolarExportPolicy::MaxExport {
            0.
        } else {
            surplus
        };
        // Charging is unity PF. The on-site load retains its own PF at the meter.
        let headroom = (limit - load_kva + solar.min(load_kw)).max(0.);
        let grid_fill = if peak || event || surplus > 0. || pack.soc_percent() >= 95. {
            0.
        } else {
            let under_peak = (meter.peak_without_refill_kw - net).max(0.);
            let paced = room / transition;
            let budget = match pack.mode {
                BessMode::PeakShaving => {
                    under_peak.min((limit * pack.charge_threshold - load_kva).max(0.))
                }
                // Use the lowest steady rate that can finish by peak time.
                // Once a customer peak exists, never raise it to fill storage.
                _ if meter.peak_without_refill_kw > 0. => under_peak.min(paced),
                _ => paced,
            };
            budget.min(headroom).min((import - net).max(0.))
        };
        let input = (solar_fill + grid_fill).min(charge);
        if input <= 0. {
            return 0.;
        }
        -pack.charge(input * hours, seconds) / hours
    }
}
