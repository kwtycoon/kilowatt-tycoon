//! Read-only projections of site dispatch and billing. Keep kVA infrastructure
//! loads separate from the real power that passes through the utility meter.
use kilowatt_tycoon::resources::{GameClock, SiteId, SiteState};
use std::collections::{HashMap, VecDeque};

pub(super) struct Readings {
    pub supply: [f32; 3],
    /// Charger AC input, export, battery charging and unused surplus.
    pub uses: [f32; 4],
    /// The three destinations of charger input. The service rig has no paying driver.
    pub chargers: [f32; 3],
    pub limit_kva: f32,
    pub loading: Option<f32>,
    pub buy_rate: f32,
    pub sell_rate: f32,
    pub daily_demand_rate: Option<f32>,
    pub net_cost: f32,
}

impl Readings {
    pub fn from_site(site: &SiteState, time: f32) -> Self {
        let g = &site.grid_import;
        let tariff = &site.site_energy_config;
        let meter = &site.utility_meter;
        let limit_kva = site.dispatch_limit_kva();
        // Positive BESS output displaces import. Charging is metered at
        // the input before the battery's round-trip losses are applied.
        let supply = [g.current_kw, g.solar_kw, g.bess_kw.max(0.)];
        let mut uses = [g.gross_load_kw, g.export_kw, 0_f32.max(-g.bess_kw), 0.];
        // Dispatch zeros export under Never after calculating the surplus.
        // Don't credit that residual to the grid or count it as EV charging.
        let residual = supply.iter().sum::<f32>() - uses.iter().sum::<f32>();
        if residual > 0.001 {
            uses[3] = residual;
        }
        // Only conversion at the charger belongs in this loss. Battery
        // efficiency is already reflected in the change in stored energy.
        let loss = (g.gross_load_kw - g.vehicle_kw - g.service_kw).max(0.);
        Self {
            supply,
            uses,
            chargers: [g.vehicle_kw, g.service_kw, loss],
            limit_kva,
            loading: (limit_kva > 0.).then(|| g.current_kva / limit_kva),
            buy_rate: tariff.current_rate(time) * site.grid_events.current_import_multiplier(),
            sell_rate: tariff.current_export_rate(time)
                * site.grid_events.current_export_multiplier(),
            // The meter already amortizes the demand charge and includes perks.
            daily_demand_rate: (meter.peak_demand_kw > 0.)
                .then(|| meter.demand_charge / meter.peak_demand_kw),
            net_cost: meter.total_cost() - meter.total_export_revenue,
        }
    }
}

/// Tenths of a kW, for text only. The meters and bars keep full precision.
pub(super) struct DisplayPower {
    pub supply: [i32; 3],
    pub uses: [i32; 4],
    pub chargers: [i32; 3],
    pub total: i32,
}

impl Readings {
    pub fn display_power(&self) -> DisplayPower {
        // Keep the utility reading fixed. Split the remaining available
        // tenths among generation and storage, then reconcile consumption
        // and the nested charger split against their own totals.
        let [grid, solar, battery] = self.supply;
        let total = tenths(self.supply.iter().sum());
        let import = tenths(grid);
        let [pv, out] = distribute([solar, battery], total - import);
        let uses = distribute(self.uses, total);
        DisplayPower {
            supply: [import, pv, out],
            uses,
            chargers: distribute(self.chargers, uses[0]),
            total,
        }
    }
}

fn tenths(kw: f32) -> i32 {
    (f64::from(kw) * 10.).round_ties_even() as i32
}

/// Resolve a last-digit mismatch by giving a tenth to the reading rounded
/// furthest down (or taking one from the reading rounded furthest up).
/// An idle battery, no export or an inactive test always stays at zero.
fn distribute<const N: usize>(kw: [f32; N], total: i32) -> [i32; N] {
    let mut displayed = kw.map(tenths);
    let diff = total - displayed.iter().sum::<i32>();
    let step = diff.signum();
    for _ in 0..diff.unsigned_abs().min(N as u32) {
        let score = |i: usize| (f64::from(kw[i]) * 10. - f64::from(displayed[i])) * f64::from(step);
        let Some(i) = (0..N)
            .filter(|&i| kw[i] > 0. && (step > 0 || displayed[i] > 0))
            .max_by(|&a, &b| score(a).total_cmp(&score(b)))
        else {
            break;
        };
        displayed[i] += step;
    }
    displayed
}

pub(super) const COLUMNS: usize = 48;

#[derive(Default)]
pub(super) struct History {
    day: (u32, u32, u32),
    sites: HashMap<SiteId, VecDeque<(f32, f32)>>,
}

impl History {
    pub fn record(&mut self, clock: &GameClock, site: &SiteState) {
        let date = (clock.year, clock.month, clock.day);
        if self.day != date {
            self.sites.clear();
            self.day = date;
        }
        let values = self.sites.entry(site.id).or_default();
        let at = clock.game_time;
        if let Some(&(last, _)) = values.back() {
            if at < last {
                values.clear();
            } else if (at / 20.).floor() == (last / 20.).floor() {
                // Preserve the latest actual reading in each 20 s interval.
                values.pop_back();
            }
        }
        values.push_back((at, site.utility_meter.current_avg_kw));
        if values.len() > COLUMNS {
            values.pop_front();
        }
    }

    pub fn chart(&self, id: SiteId) -> Chart {
        let mut chart = Chart {
            times: None,
            count: 0,
            kw: [None; COLUMNS],
        };
        let Some(values) = self.sites.get(&id) else {
            return chart;
        };
        let first = values[0].0;
        let last = values[values.len() - 1].0;
        chart.times = Some((first, last));
        chart.count = values.len();
        // Position each sample by game time rather than frame number.
        // Missing readings (e.g. while viewing another site) leave empty bins.
        for &(time, kw) in values {
            let fraction = (time - first) / (last - first).max(0.001);
            let i = (fraction * (chart.count - 1) as f32).round() as usize;
            chart.kw[i] = Some(kw);
        }
        chart
    }
}

pub(super) struct Chart {
    pub times: Option<(f32, f32)>,
    pub count: usize,
    pub kw: [Option<f32>; COLUMNS],
}

#[cfg(test)]
mod tests {
    use super::*;
    use kilowatt_tycoon::resources::{GridEventType, SiteArchetype, SiteEnergyConfig};

    fn site() -> SiteState {
        SiteState::new(
            SiteId(1),
            SiteArchetype::ParkingLot,
            "Test".into(),
            1000.,
            1.,
            1,
            (16, 13),
        )
    }

    #[test]
    fn battery_direction_and_curtailment_balance_the_flows() {
        let mut s = site();
        s.grid_import.gross_load_kw = 20.;
        s.grid_import.vehicle_kw = 19.;
        s.grid_import.solar_kw = 50.;
        s.grid_import.bess_kw = -10.;
        s.grid_import.calculate();
        let export = Readings::from_site(&s, 0.);
        assert_eq!(export.supply, [0., 50., 0.]);
        assert_eq!(export.chargers, [19., 0., 1.]);
        assert_eq!(export.uses, [20., 20., 10., 0.]);
        s.grid_import.export_kw = 0.;
        assert_eq!(Readings::from_site(&s, 0.).uses, [20., 0., 10., 20.]);
        s.grid_import.solar_kw = 0.;
        s.grid_import.bess_kw = 12.;
        s.grid_import.calculate();
        let discharge = Readings::from_site(&s, 0.);
        assert_eq!(discharge.supply, [8., 0., 12.]);
        assert_eq!(discharge.uses, [20., 0., 0., 0.]);
    }

    #[test]
    fn service_draw_and_unused_generation_never_become_driver_output() {
        let mut s = site();
        let g = &mut s.grid_import;
        g.gross_load_kw = 104.;
        g.vehicle_kw = 80.;
        g.service_kw = 16.;
        g.solar_kw = 150.;
        g.bess_kw = -11.;
        g.calculate();
        g.export_kw = 7.;
        let r = Readings::from_site(&s, 0.);
        assert_eq!(r.supply, [0., 150., 0.]);
        assert_eq!(r.uses, [104., 7., 11., 28.]);
        assert_eq!(r.chargers, [80., 16., 8.]);
        assert_eq!(r.net_cost, 0.);
        s.grid_import.vehicle_kw = 0.;
        s.grid_import.gross_load_kw = 17.;
        s.grid_import.solar_kw = 0.;
        s.grid_import.bess_kw = 0.;
        s.grid_import.calculate();
        let only_test = Readings::from_site(&s, 0.);
        assert_eq!(only_test.supply, [17., 0., 0.]);
        assert_eq!(only_test.chargers, [0., 16., 1.]);
    }

    #[test]
    fn displayed_splits_reconcile_to_the_last_tenth_for_every_battery_direction() {
        let mut s = site();
        for solar in [0., 0.049, 18.55, 57.55, 85.23] {
            for battery in [-10.13, 0., 10.13] {
                for test in [0., 3.85] {
                    let g = &mut s.grid_import;
                    g.gross_load_kw = 53.485;
                    g.vehicle_kw = 47.426;
                    g.service_kw = test;
                    g.solar_kw = solar;
                    g.bess_kw = battery;
                    g.calculate();
                    let expected_import = tenths(g.current_kw);
                    let d = Readings::from_site(&s, 0.).display_power();
                    assert_eq!(d.supply[0], expected_import);
                    assert_eq!(d.supply.iter().sum::<i32>(), d.total);
                    assert_eq!(d.uses.iter().sum::<i32>(), d.total);
                    assert_eq!(d.chargers.iter().sum::<i32>(), d.uses[0]);
                    assert_eq!(d.uses[3], 0);
                    assert_eq!(d.chargers[1] == 0, test == 0.);
                }
            }
        }
    }

    #[test]
    fn brownout_updates_rates_and_limit_but_never_reprices_past_energy() {
        let mut s = site();
        s.site_energy_config = SiteEnergyConfig::scooter_hub();
        s.grid_events.active_event = Some(GridEventType::Brownout);
        s.grid_import.current_kva = 300.;
        s.utility_meter.peak_demand_kw = 120.;
        s.utility_meter
            .update_demand_charge(s.site_energy_config.demand_rate_per_kw, 0.75);
        s.utility_meter.total_energy_cost = 10.;
        s.utility_meter.add_export(20., 0.05);
        let r = Readings::from_site(&s, 12. * 3600.);
        assert!((r.buy_rate - 0.875).abs() < 0.001);
        assert!((r.sell_rate - 0.64).abs() < 0.001);
        assert_eq!(r.loading, Some(0.5));
        assert_eq!(r.daily_demand_rate, Some(0.625));
        assert_eq!(r.net_cost, 84.); // 10 energy + 75 daily demand - 1 export
        s.grid_capacity_kva = 0.;
        assert_eq!(Readings::from_site(&s, 0.).loading, None);
    }

    #[test]
    fn graph_uses_real_rolling_samples_and_preserves_gaps_and_site_boundaries() {
        let mut h = History::default();
        let mut s = site();
        let mut clock = GameClock::default();
        for (t, power) in [(5., 40.), (6., 10.), (26., 100.), (46., 110.), (610., 300.)] {
            clock.game_time = t;
            s.utility_meter.add_sample(t, power, 900.);
            h.record(&clock, &s);
        }
        let chart = h.chart(s.id);
        assert_eq!(chart.times, Some((6., 610.)));
        assert_eq!(chart.count, 4);
        assert_eq!(chart.kw[1], None);
        assert_eq!(chart.kw[3], Some(112.));
        assert_eq!(h.chart(SiteId(2)).count, 0);
        clock.start_new_day();
        h.record(&clock, &s);
        assert_eq!(h.chart(s.id).count, 1);
    }
}
