//! Project the station's committed receipts and billing periods into the
//! same double-entry ledger, day history and achievements used by solo play.
use super::*;
use chrono::Datelike;
use kwt_engine::{
    energy::EnergyBalance,
    metering::OperatingCosts,
    period::{DAY, EnergyCarry},
};
use rust_decimal::prelude::ToPrimitive;

#[derive(Default, Serialize, Deserialize)]
pub(super) struct ReportingMeter {
    energy: EnergyBalance,
    carry: EnergyCarry,
}

pub(super) fn balance(game: &GameState) -> i64 {
    (game.ledger.cash_balance() * rust_decimal::Decimal::from(100))
        .round()
        .to_i64()
        .expect("game cash fits in cents")
}

impl Company {
    /// Value the open period by closing copies through the same ledger
    /// functions used at midnight. Repeated queries never post a payment.
    pub fn business_report(&self) -> kwt_server::BusinessReport {
        let mut report = self.network.business_report();
        let mut game = self.campaign.game.clone();
        for (&id, station) in &self.network.sites {
            if let Some(mut site) = self.campaign.sites.get_site(SiteId(id)).cloned() {
                site.utility_meter.clone_from(&station.site().meter);
                game.flush_site(&mut site);
            }
        }
        let net = game.ledger.net_revenue();
        report.operating_profit_cents = (net * rust_decimal::Decimal::from(100))
            .round()
            .to_i64()
            .expect("ledger fits cents");
        report
    }

    /// Record only the net effect of game-specific transactions. The
    /// network already posted the physical receipts and utility totals.
    pub(super) fn account(&mut self) {
        let campaign = &mut self.campaign;
        let accounts = &mut self.network.accounts;
        let delta = balance(&campaign.game) - accounts.cash_cents;
        if delta != 0 {
            campaign.journal += 1;
            accounts
                .post(format!("company/{}", campaign.journal), delta)
                .expect("unique company journal entry");
        }
    }

    pub(super) fn unlock(&mut self) {
        let state = &mut self.campaign;
        let context = AchievementContext {
            game_state: &state.game,
            multi_site: &state.sites,
        };
        for &kind in AchievementKind::ALL {
            if !state.achievements.is_unlocked(kind) && kind.is_met(&context) {
                state.achievements.unlock(kind);
                state
                    .activity
                    .record(&self.network, None, state.day, Fact::Achievement(kind));
            }
        }
    }

    pub(super) fn settle(&mut self) {
        let state = &mut self.campaign;
        let game = &mut state.game;
        // Utility costs are closed before this interval's first delivery.
        use kwt_server::operations::PostingKind;
        for posting in self.network.accounts.recent_postings() {
            match posting.kind {
                PostingKind::Contract { id } => {
                    let amount = posting.cents as f32 / 100.;
                    if amount > 0. {
                        game.add_fleet_contract_revenue(amount, id);
                    } else {
                        game.add_fleet_penalty(-amount, id);
                    }
                }
                PostingKind::Utility { site: id } => {
                    if let Some(site) = state.sites.get_site_mut(SiteId(id))
                        && let Some(meter) = self.network.sites[&id].closed_periods().last()
                    {
                        site.utility_meter.clone_from(meter);
                        game.flush_site(site);
                        site.reset_for_new_day();
                    }
                }
                PostingKind::Repair { site } => {
                    use kwt_engine::technician::RepairLedger;
                    let bill = &self.network.sites[&site].site().repair_bill;
                    debug_assert_eq!(bill.net_cents(), -posting.cents);
                    for &(kind, gross, recovery) in bill.expenses() {
                        game.expense(kind, gross, recovery);
                    }
                }
                // Sales need the itemized receipt collected below.
                PostingKind::Sale { .. } | PostingKind::Company | PostingKind::Other => {}
            }
        }
        let mut payments = Vec::new();
        for (&id, station) in &mut self.network.sites {
            let Some(site) = state.sites.get_site_mut(SiteId(id)) else {
                continue;
            };
            settle_extras(station, site, game, &mut payments);
            let report = state.reporting.entry(id).or_default();
            let source = station.site();
            site.total_sessions = source.sessions.min(i32::MAX as u64) as i32;
            site.total_revenue = source.revenue as f32;
            site.driver_count = station.observations().active.len();
            site.energy_delivered_kwh_today = source.meter.energy.vehicle as f32;
            for (i, outlet) in station.observations().outlets.iter().enumerate() {
                let Some(revenue) = outlet.sale else { continue };
                let receipt = station
                    .entity(i)
                    .ok()
                    .and_then(|e| station.world().get::<Charger>(e))
                    .and_then(|c| c.receipt.as_ref());
                if let Some(r) = receipt {
                    let prior = report.carry.settle(&r.evcc_id, |index, kwh| {
                        let previous = &mut game.daily_history.records[index].energy;
                        previous.open = (previous.open - kwh).max(0.);
                        previous.settled += kwh;
                    });
                    report.energy.settled += (f64::from(r.energy_kwh) - prior).max(0.);
                }
                if receipt.is_some_and(|r| r.interrupted) {
                    game.record_charging_payment(revenue);
                } else {
                    site.sessions_today += 1;
                    game.sessions_completed += 1;
                    game.first_session_completed = true;
                    game.add_charging_revenue(revenue);
                    game.record_reputation(ReputationSource::ChargingSession);
                }
            }
            if let Some(sample) = source.meter.interval {
                report.energy.record(&sample);
                site.power_history
                    .record(sample.end, source.meter.current_avg_kw);
                let strategy = &site.service_strategy;
                let warranty = strategy.hourly_warranty_cost_for_chargers(
                    source
                        .pads
                        .iter()
                        .filter_map(|&(x, y)| source.grid.get_tile(x, y)?.charger_type)
                        .map(|model| (model.to_charger_type(), model.power_kw())),
                );
                let mut source = station.world_mut().resource_mut::<StationSite>();
                OperatingCosts {
                    maintenance: &mut site.pending_maintenance,
                    amenity: &mut site.pending_amenity,
                    warranty: &mut site.pending_warranty,
                }
                .accrue(
                    &mut source.meter,
                    &sample,
                    strategy.hourly_maintenance_cost(),
                    strategy.amenity_cost_per_hour(),
                    warranty,
                );
            }
        }
        for (charger, fee) in payments {
            // Refresh hardware totals at the same tick, including for a
            // checkpoint or inspector opened on the disconnect frame.
            self.network
                .refresh_charger(charger)
                .expect("installed cabinet");
            state.activity.record(
                &self.network,
                Some(charger.location.0),
                state.day,
                Fact::IdleFee { charger, fee },
            );
        }
        // Use the same registers as OCPP, OCPI and the business report.
        game.total_energy_delivered_kwh = (self.network.delivered_wh() / 1000.) as f32;
        // A failed attempt can still succeed on another lead. The server
        // classifies the visit once, at exit, including on unobserved sites.
        let failed = self.network.abandoned_visits().min(i32::MAX as u64) as i32;
        game.daily_history.current_day.sessions_failed_today += failed - game.sessions_failed;
        game.sessions_failed = failed;
        // The sample and any sale ending at midnight belong to the day
        // just completed. A site's utility day is an independent boundary.
        if self.network.utc_ticks().is_multiple_of(DAY) {
            self.close_reporting_day();
        }
        self.account();
        self.unlock();
    }

    pub(super) fn validate_reporting(&self) -> Result<(), String> {
        let state = &self.campaign;
        let clock = self.network.clock();
        let records = state.game.daily_history.records.len();
        let failed = self.network.abandoned_visits().min(i32::MAX as u64) as i32;
        if state.game.sessions_failed != failed
            || !(0..=failed).contains(&state.game.daily_history.current_day.sessions_failed_today)
        {
            return Err("inconsistent unserved visit count".into());
        }
        if u64::from(state.day) != clock.utc_day
            || !state.game.ledger.utc_dates
            || state.game.ledger.current_date != clock.utc.date_naive()
            || records as u64 + 1 != clock.utc_day
            || !state.reporting.keys().eq(self.network.sites.keys())
            || state
                .reporting
                .values()
                .any(|meter| !meter.carry.valid_for(records))
        {
            return Err("inconsistent company reporting clock".into());
        }
        Ok(())
    }

    fn close_reporting_day(&mut self) {
        use rand::{SeedableRng, rngs::StdRng};

        let state = &mut self.campaign;
        let game = &mut state.game;
        let date = game.ledger.current_date;
        // Credit the energy delivered during this UTC reporting day, even
        // for visits still charging. The utility meters close on local days.
        let delivered = state
            .reporting
            .values()
            .map(|m| m.energy.vehicle)
            .sum::<f64>();
        let mut market = CarbonCreditMarket::default();
        if state.day > 1 {
            // Same first-day rate as solo. Subsequent market quotes depend
            // on the reporting date so replay never rolls a different rate.
            market.fluctuate(&mut StdRng::seed_from_u64(date.num_days_from_ce() as u64));
        }
        game.add_carbon_credit_revenue(delivered as f32 * market.rate_per_kwh());
        let day = &game.daily_history.current_day;
        let mut record = DailyRecord::from_ledger(
            &game.ledger.daily_totals(game.ledger.current_date),
            date.day(),
            date.month(),
            date.year() as u32,
            SiteId(0),
            day.sessions,
            day.sessions_failed_today,
            day.dispatches,
            game.reputation - day.starting_reputation,
        );
        for (&id, station) in &mut self.network.sites {
            let meter = state.reporting.entry(id).or_default();
            let mut energy = std::mem::take(&mut meter.energy);
            energy.open = meter
                .carry
                .close(station.world_mut(), game.daily_history.records.len())
                .min(energy.unsettled_kwh());
            record.energy += energy;
        }
        game.daily_history.records.push(record);
        state.day += 1;
        game.ledger.current_date = self.network.clock().utc.date_naive();
        game.daily_history.current_day = CurrentDayTracker {
            starting_reputation: game.reputation,
            ..Default::default()
        };
    }
}

/// These are game revenues. The network already settled energy and counted
/// the visit. Never replay a sale or advance gameplay while displaying a bill.
fn settle_extras(
    station: &mut Station,
    site: &SiteState,
    game: &mut GameState,
    payments: &mut Vec<(ChargerId, f32)>,
) {
    let now = station.tick() as f64 / HZ as f64;
    let mut extra = 0.;
    for index in 0..station.observations().outlets.len() {
        let outlet = &station.observations().outlets[index];
        let charger = outlet.charger_id;
        let sale = outlet.sale.is_some();
        if !sale && outlet.kw <= 0. && (outlet.engaged.is_some() || outlet.receipts == 0) {
            continue;
        }
        let kw = outlet.kw;
        let Ok(entity) = station.entity(index) else {
            continue;
        };
        let Some(mut c) = station.world_mut().get_mut::<Charger>(entity) else {
            continue;
        };
        if c.video_ad_enabled {
            extra += site.service_strategy.accrue_ads(&mut c, 1. / HZ as f32, kw);
            if sale && c.pending_ad_revenue > 0. {
                game.add_ad_revenue(std::mem::take(&mut c.pending_ad_revenue));
            }
        }
        if sale {
            c.begin_idle(now, site.service_strategy.idle_fee_min);
        }
        if c.idle.is_some_and(|i| i.end.is_none())
            && let Some(fee) = c.collect_idle(now)
            && fee > 0.
        {
            payments.push((charger, fee));
            game.record_idle_fee(fee);
            extra += fee;
        }
    }
    if extra > 0. {
        station.world_mut().resource_mut::<StationSite>().revenue += f64::from(extra);
    }
}
