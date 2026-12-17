//! Site storage sits upstream of the charging lineup. Automatic modes
//! preserve a reserve, and refill is subordinate to customers and test loads.
use crate::resources::{BessMode, SiteState, SolarExportPolicy, TouPeriod};

pub(super) fn dispatch(
    site: &mut SiteState,
    end: f32,
    seconds: f32,
    load_kw: f32,
    load_kva: f32,
) -> f32 {
    let limit = site.dispatch_limit_kva();
    let solar = site.solar_state.current_generation_kw;
    let net = (load_kw - solar).max(0.);
    let surplus = (solar - load_kw).max(0.);
    let pf = if load_kva > 0. {
        (load_kw / load_kva).clamp(0., 1.)
    } else {
        1.
    };
    let tariff = &site.site_energy_config;
    let meter = &site.utility_meter;
    let pack = &mut site.bess_state;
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
    let event = site.grid_events.current_export_multiplier() >= 2.;
    let above_limit = (net - limit * pf).max(0.);
    // Only explicit Grid Export may send stored energy past the site meter.
    let desired = match pack.mode {
        BessMode::Manual | BessMode::Backup => return 0.,
        BessMode::GridExport if event => discharge,
        BessMode::PeakShaving => {
            let target = (limit * pf * pack.peak_shave_threshold).min(meter.peak_demand_kw);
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
    let solar_fill = if site.service_strategy.solar_export_policy == SolarExportPolicy::MaxExport {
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
        budget.min(headroom)
    };
    let input = (solar_fill + grid_fill).min(charge);
    if input <= 0. {
        return 0.;
    }
    -pack.charge(input * hours, seconds) / hours
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resources::{GridEventType, SiteArchetype, SiteId};
    fn site(mode: BessMode) -> SiteState {
        let mut site = SiteState::new(
            SiteId(1),
            SiteArchetype::Dirtworks,
            "Test".into(),
            500.,
            1.,
            3,
            (30, 20),
        );
        site.bess_state.add_capacity(200., 60.);
        site.bess_state.mode = mode;
        site
    }
    #[test]
    fn tou_retains_an_emergency_reserve_and_paces_both_directions() {
        let mut s = site(BessMode::TouArbitrage);
        let buy = -dispatch(&mut s, 0., 60., 0., 0.);
        assert!((buy - 100. / 0.9 / 9.).abs() < 0.01);
        s.utility_meter.peak_without_refill_kw = 25.;
        assert!((dispatch(&mut s, 0., 60., 23., 24.) + 2.).abs() < 0.001);
        s.bess_state.soc_kwh = 100.;
        let kw = dispatch(&mut s, 9. * 3600., 60., 100., 105.);
        assert!((kw - 80. / 12.).abs() < 0.01);
        s.grid_events.active_event = Some(GridEventType::Brownout);
        s.bess_state.mode = BessMode::GridExport;
        for _ in 0..100 {
            dispatch(&mut s, 0., 60., 0., 0.);
        }
        assert!((s.bess_state.soc_kwh - 20.).abs() < 0.001);
    }
    #[test]
    fn solar_fills_first_and_refill_cannot_ratchet_its_own_peak() {
        let mut s = site(BessMode::PeakShaving);
        s.utility_meter.peak_without_refill_kw = 40.;
        s.utility_meter.peak_demand_kw = 70.;
        assert!((dispatch(&mut s, 0., 60., 30., 32.) + 10.).abs() < 0.001);
        s.solar_state.current_generation_kw = 45.;
        assert!((dispatch(&mut s, 0., 60., 30., 32.) + 15.).abs() < 0.001);
        s.service_strategy.solar_export_policy = SolarExportPolicy::MaxExport;
        assert_eq!(dispatch(&mut s, 0., 60., 30., 32.), 0.);
    }
}
