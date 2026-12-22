//! Bounded company activity. Store game facts, never UI entities, read flags
//! or camera choices. The physical journal can turn over in seconds on a
//! busy site, so keep a separate small history without meter samples.
use super::*;
use kwt_server::{Transition, operations::Status};
use std::collections::{BTreeSet, VecDeque};

pub const HISTORY: usize = 48;

#[derive(Clone, Serialize, Deserialize)]
pub struct Activity {
    pub sequence: u64,
    pub tick: u64,
    pub day: u32,
    pub seconds: u32,
    pub site: Option<u32>,
    pub installation: u64,
    pub period: u32,
    pub event: Fact,
}

#[derive(Clone, Serialize, Deserialize)]
pub enum Fact {
    Station(Transition),
    Achievement(AchievementKind),
    Grid {
        event: GridEventType,
        active: bool,
    },
    Demand {
        cost: f32,
        peak: f32,
    },
    Overload {
        active: bool,
        /// Pads that ignited together. Empty for heat warnings and cooling.
        failed: Vec<(i32, i32)>,
    },
    ContractEnded {
        company: String,
        breaches: u32,
        fine: f32,
    },
    RackReset(ChargerId),
    Service {
        charger: ChargerId,
        status: Status,
    },
    Upgrade(UpgradeId),
    PowerApplied {
        sequence: u64,
        offer: PowerOffer,
    },
    Setting(StrategyControl),
    Traffic(TrafficLevel),
    IdleFee {
        charger: ChargerId,
        fee: f32,
    },
}

#[derive(Default, Serialize, Deserialize)]
pub(super) struct ActivityLog {
    sequence: u64,
    cursor: u64,
    recent: VecDeque<Activity>,
    alerts: DemandWarnings,
    jobs: BTreeMap<String, Status>,
    hot: BTreeSet<u32>,
    ended: BTreeSet<String>,
}

// The thermal model owns temperature. Publish one warning per excursion,
// even if nobody is looking at the station when it crosses the threshold.
fn overheating(station: &Station) -> bool {
    if station.site().grid.transformer_outage() {
        return false;
    }
    station
        .site()
        .grid
        .transformers
        .iter()
        .filter_map(|p| station.world().get::<Transformer>(p.entity?))
        .any(|t| t.is_critical() && !t.on_fire && !t.destroyed)
}

impl ActivityLog {
    pub fn visible<'a>(&'a self, sites: &'a [Value]) -> impl Iterator<Item = &'a Activity> {
        self.recent.iter().filter(move |item| {
            item.site
                .is_none_or(|id| sites.iter().any(|s| s["id"].as_u64() == Some(id.into())))
        })
    }

    pub(super) fn record(&mut self, network: &Network, site: Option<u32>, day: u32, event: Fact) {
        let clock = network.clock();
        let station = site.and_then(|id| network.sites.get(&id));
        let offset = station.map_or(0, |s| s.config.offset_seconds());
        let installation = station.map_or(0, |s| s.site().installation);
        let period = station.map_or(0, |s| s.closed_periods().len() as u32);
        self.sequence += 1;
        if self.recent.len() == HISTORY {
            self.recent.pop_front();
        }
        self.recent.push_back(Activity {
            sequence: self.sequence,
            tick: network.tick,
            day,
            site,
            installation,
            period,
            seconds: clock.local_seconds(offset) as u32,
            event,
        });
    }

    pub(super) fn offer(
        &self,
        sequence: u64,
        station: &Station,
    ) -> Result<PowerOffer, &'static str> {
        let item = self
            .recent
            .iter()
            .find(|a| a.sequence == sequence && a.site == Some(station.site().id.0))
            .ok_or("Notice expired")?;
        if item.installation != station.site().installation
            || item.period != station.closed_periods().len() as u32
        {
            return Err("Station or billing period changed");
        }
        let offer = match item.event {
            Fact::Demand { .. } => PowerOffer::Reduce(PowerOffer::LIMITED),
            Fact::Overload { active: true, .. } if overheating(station) => {
                PowerOffer::Reduce(PowerOffer::OVERLOAD)
            }
            Fact::Grid {
                event,
                active: true,
            } => PowerOffer::Export(event),
            _ => return Err("No power recommendation"),
        };
        for later in self
            .recent
            .iter()
            .filter(|a| a.sequence > sequence && a.site == item.site)
        {
            if matches!(later.event,Fact::PowerApplied{sequence:used,..} if sequence==used) {
                return Err("Recommendation already applied");
            }
            if matches!(
                (&item.event, &later.event),
                (Fact::Demand { .. }, Fact::Demand { .. })
                    | (Fact::Overload { .. }, Fact::Overload { .. })
                    | (Fact::Grid { .. }, Fact::Grid { .. })
            ) {
                return Err("A newer notice replaced this one");
            }
        }
        Ok(offer)
    }

    pub(super) fn valid(&self, network: &Network) -> bool {
        let mut previous = 0;
        self.cursor <= network.event_cursor()
            && self.sequence < u64::MAX - 1_000_000
            && self.recent.len() <= HISTORY
            && self.recent.iter().all(|item| {
                let ok = item.sequence > previous
                    && item.sequence <= self.sequence
                    && item.tick <= network.tick
                    && item.seconds < 86400
                    && item.day > 0
                    && item.site.is_none_or(|id| network.sites.contains_key(&id));
                previous = item.sequence;
                ok
            })
    }
}

impl Company {
    pub(super) fn record_fire(&mut self, site: u32, failed: Vec<(i32, i32)>) {
        // The outage supersedes the warning, even if the same sample
        // stopped reporting critical temperature. Do not announce cooling.
        self.campaign.activity.hot.remove(&site);
        self.record(
            Some(site),
            Fact::Overload {
                active: false,
                failed,
            },
        );
    }

    pub(super) fn record(&mut self, site: Option<u32>, event: Fact) {
        self.campaign
            .activity
            .record(&self.network, site, self.campaign.day, event);
    }

    pub(super) fn record_setting(&mut self, command: &GameCommand) {
        let station = &self.network.sites[&command.site];
        let fact = match command.action {
            Action::Upgrade { id } => Fact::Upgrade(id),
            Action::Traffic => Fact::Traffic(station.config.traffic_level),
            // Price changes already have a physical TariffChanged transition.
            Action::Strategy { control, .. } | Action::SetStrategy { control, .. }
                if !control.is_tariff() =>
            {
                Fact::Setting(control)
            }
            _ => return,
        };
        self.record(Some(command.site), fact);
    }

    /// Called at the authoritative boundary, independently of who is watching.
    pub(super) fn capture_activity(&mut self) {
        use Transition::*;
        // As in solo play, only a restart that clears the fault earns credit.
        for station in self.network.sites.values_mut() {
            for _ in 0..station.take_cleared_restarts() {
                self.campaign
                    .game
                    .record_reputation(ReputationSource::Repair);
            }
        }
        let n = &self.network;
        let state = &mut self.campaign;
        let log = &mut state.activity;
        if log.cursor != n.event_cursor()
            && let Ok(batch) = n
                .events_since(log.cursor)
                .or_else(|e| n.events_since(e.oldest_available))
        {
            log.cursor = batch.through;
            for item in batch.events {
                match item.event {
                    MeterUpdated(_)
                    | ChargerLinkChanged { .. }
                    | ChargerStatusChanged { .. }
                    | FaultRaised { .. }
                    | FaultSkipped { .. }
                    | HardwareChanged { .. }
                    | FaultCleared {
                        reported: false,
                        automatic: false,
                        ..
                    } => continue,
                    _ => log.record(
                        n,
                        Some(item.location.0),
                        state.day,
                        Fact::Station(item.event),
                    ),
                }
            }
        }
        for (id, contract) in n.fleet_contracts() {
            if contract.terminated && !log.ended.contains(&contract.def.id) {
                log.ended.insert(contract.def.id.clone());
                log.record(
                    n,
                    Some(id),
                    state.day,
                    Fact::ContractEnded {
                        company: contract.def.company_name.clone(),
                        breaches: contract.breaches_total,
                        fine: contract.def.termination_fine,
                    },
                );
            }
        }
        for (id, job) in &n.calendar.orders {
            if log.jobs.get(id) == Some(&job.status) {
                continue;
            }
            log.jobs.insert(id.clone(), job.status);
            if let Some(unit) = n
                .sites
                .get(&job.site)
                .and_then(|s| s.observations().outlets.get(job.outlet))
            {
                log.record(
                    n,
                    Some(job.site),
                    state.day,
                    Fact::Service {
                        charger: unit.charger_id,
                        status: job.status,
                    },
                );
            }
        }
    }

    pub(super) fn prepare_power(&mut self) {
        use rand::{SeedableRng, rngs::StdRng};
        let day = self.campaign.day;
        let tick = self.network.tick;
        let mut notices = vec![];
        for (&id, station) in &mut self.network.sites {
            let Some(lot) = self.campaign.sites.get_site_mut(SiteId(id)) else {
                continue;
            };
            let now =
                kwt_engine::period::local_ticks(tick, station.config.start) as f32 / HZ as f32;
            let events = &mut lot.grid_events;
            let previous = events.active_event;
            if lot.challenge_level >= 2
                && (now >= events.last_event_roll_time + 3600.
                    || (previous.is_some() && now >= events.event_end_time))
            {
                let seed =
                    station.config.seed ^ u64::from(id).rotate_left(32) ^ tick.rotate_left(11);
                events.tick(
                    lot.challenge_level,
                    now,
                    station.site().weather.current_weather,
                    &mut StdRng::seed_from_u64(seed),
                );
            }
            if previous != events.active_event {
                for (e, active) in [(previous, false), (events.active_event, true)] {
                    if let Some(event) = e {
                        notices.push((id, Fact::Grid { event, active }));
                    }
                }
            }
            let power = &mut station.world_mut().resource_mut::<StationSite>().policy;
            power.power_density = lot.service_strategy.target_power_density;
            power.capacity_reduction = events.active_event.map_or(0., |e| e.capacity_reduction());
            power.import_multiplier = events.current_import_multiplier();
            power.export_multiplier = events.current_export_multiplier();
            let operator = self.campaign.heroes[&id].kind;
            let demand = lot.site_upgrades.demand_multiplier();
            power.traffic_multiplier = demand * operator.walk_in_multiplier();
            power.waiting_cost_factor = lot.service_strategy.patience_multiplier() / demand;
            power.demand_charge_multiplier = operator.demand_charge_multiplier();
        }
        for (site, fact) in notices {
            self.campaign
                .activity
                .record(&self.network, Some(site), day, fact);
        }
    }

    pub(super) fn record_demand(&mut self) {
        let state = &mut self.campaign;
        let n = &self.network;
        for (&id, station) in &n.sites {
            let s = station.site();
            if let Some(lot) = state.sites.get_site_mut(s.id) {
                lot.grid_events.event_import_surcharge_today += s.event_surcharge;
                if lot.grid_events.active_event.is_some() {
                    lot.grid_events.event_revenue_today += s.event_export;
                    lot.grid_events.current_event_revenue += s.event_export;
                }
            }
            let active = overheating(station);
            let hot = &mut state.activity.hot;
            if (active && hot.insert(id)) || (!active && hot.remove(&id)) {
                state.activity.record(
                    n,
                    Some(id),
                    state.day,
                    Fact::Overload {
                        active,
                        failed: Vec::new(),
                    },
                );
            }
            let cost = s.meter.demand_charge;
            if state.activity.alerts.due(
                state.day,
                s.id,
                cost,
                state.game.daily_history.current_day.total_revenue(),
                n.tick as f64 / HZ as f64,
            ) {
                state.activity.record(
                    n,
                    Some(id),
                    state.day,
                    Fact::Demand {
                        cost,
                        peak: s.meter.peak_demand_kw,
                    },
                );
            }
        }
    }
}
