//! Project the station's committed receipts and billing periods into the
//! same double-entry ledger, day history and achievements used by solo play.
use super::*;
use kwt_engine::{metering::OperatingCosts, period::DAY};
use rust_decimal::prelude::ToPrimitive;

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
            }
        }
    }

    pub(super) fn settle(&mut self) {
        let state = &mut self.campaign;
        let game = &mut state.game;
        // Utility costs are closed before this interval's first delivery.
        for (key, cents) in self.network.accounts.recent() {
            let mut parts = key.split('/');
            let station = parts.next().unwrap_or_default();
            let kind = parts.next().unwrap_or_default();
            let amount = *cents as f32 / 100.;
            if station == "contract" {
                if amount > 0. {
                    game.add_fleet_contract_revenue(amount, kind);
                } else {
                    game.add_fleet_penalty(-amount, kind);
                }
            } else if let Ok(id) = station.parse::<u32>()
                && let Some(site) = state.sites.get_site_mut(SiteId(id))
            {
                match kind {
                    "utility" => {
                        if let Some(meter) = self.network.sites[&id].closed_periods().last() {
                            site.utility_meter.clone_from(meter);
                            game.flush_site(site);
                            site.reset_for_new_day();
                        }
                    }
                    "repair" if amount < 0. => game.add_repair_labor(-amount),
                    _ => {}
                }
            }
        }
        let boundary = self.network.tick - 1 + u64::from(state.utc_start) * HZ;
        if self.network.tick > 1 && boundary.is_multiple_of(DAY) {
            let clock = calendar(state.day);
            let day = &game.daily_history.current_day;
            let mut record = DailyRecord::from_ledger(
                &game.ledger.daily_totals(game.ledger.current_date),
                clock.day,
                clock.month,
                clock.year,
                SiteId(0),
                day.sessions,
                day.sessions_failed_today,
                day.dispatches,
                game.reputation - day.starting_reputation,
            );
            for station in self.network.sites.values() {
                if let Some(meter) = station.closed_periods().last() {
                    record.energy += meter.energy;
                }
            }
            game.daily_history.records.push(record);
            state.day += 1;
            game.ledger.current_date = calendar(state.day).ledger_date();
            game.daily_history.current_day = CurrentDayTracker {
                starting_reputation: game.reputation,
                ..Default::default()
            };
        }

        for (&id, station) in &mut self.network.sites {
            let Some(site) = state.sites.get_site_mut(SiteId(id)) else {
                continue;
            };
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
                game.total_energy_delivered_kwh += sample.grid.vehicle_kw * sample.seconds / 3600.;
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
        self.account();
        self.unlock();
    }
}

pub(crate) fn calendar(day: u32) -> GameClock {
    let mut clock = GameClock::default();
    for _ in 1..day {
        clock.start_new_day();
    }
    clock
}
