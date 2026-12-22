//! Local pilot. Each site's simulation resources are isolated. Only account
//! deltas, commitments and observations cross the world boundary.
use super::*;
use crate::operations::{Accounts, Booking, Calendar, Order, Shift, Status};
use chrono::{DateTime, Timelike, Utc};
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Command {
    Operate {
        network_id: NetworkId,
        operation: Operation,
    },
    Site {
        site: u32,
        input: Input,
    },
    Order {
        id: String,
        site: u32,
        outlet: usize,
        incident: u64,
        priority: u8,
    },
    Dispatch {
        id: String,
        revision: u64,
        window: Option<(u64, u64)>,
    },
    Contract {
        definition: Box<FleetContractDef>,
        kwh: f32,
    },
    Fleet {
        id: String,
        eligible: Vec<u32>,
        due: u64,
        kwh: f32,
        price: f32,
    },
    /// Trusted host only. Add a driver to the running company. Refusal
    /// reasons are the names of `ArrivalRefusal`.
    Arrive {
        arrival: Arrival,
    },
    /// Trusted host only. Queue a fault on a running company. Refusal
    /// reasons are the names of `FaultRefusal`.
    Fault {
        fault: ScheduledFault,
    },
    Drain,
}

pub struct Network {
    pub(super) id: NetworkId,
    pub(super) journal: events::Journal,
    pub tick: u64,
    pub sites: BTreeMap<u32, Station>,
    pub accounts: Accounts,
    pub calendar: Calendar,
    pub fleet: BTreeMap<String, Booking>,
    pub draining: bool,
    pub(super) agreements: contracts::Agreements,
    pub(super) epoch: DateTime<Utc>,
    pub(super) scenario: Option<Scenario>,
}

pub(super) fn cents(amount: f32) -> i64 {
    (posted_amount(amount) * 100.).round() as i64
}

fn technician_trip(
    sites: &BTreeMap<u32, Station>,
    plan: Option<&TechnicianPlan>,
    origin: Option<u32>,
    to: u32,
) -> u64 {
    if let Some(plan) = plan {
        return if origin == Some(to) {
            0
        } else {
            plan.travel_ticks
        };
    }
    match origin {
        None => BASE_TRAVEL_TIME as u64 * HZ,
        Some(from) if from == to => 0,
        Some(from)
            if sites[&from].config.layout.parking_lot()
                == sites[&to].config.layout.parking_lot() =>
        {
            5 * 60 * HZ
        }
        Some(_) => 10 * 60 * HZ,
    }
}

/// Without a scenario plan the technician answers at any hour, so a visit
/// can wait for tomorrow or run past midnight.
fn technician_shift(plan: Option<&TechnicianPlan>) -> Shift {
    plan.map_or_else(Shift::default, |plan| Shift {
        from: plan.available_from,
        until: Some(plan.available_until),
    })
}

fn incident_open(sites: &BTreeMap<u32, Station>, o: &Order) -> bool {
    sites.get(&o.site).is_some_and(|s| {
        s.incident(o.outlet) == Some(o.incident)
            && o.charger_id == s.observations().outlets[o.outlet].charger_id
    })
}

impl Network {
    /// The current trip sets a price ceiling. A shared visit may cost less.
    pub fn technician_travel_seconds(&self, site: u32) -> Option<f32> {
        self.sites.get(&site)?;
        let plan = self.scenario.as_ref().and_then(|s| s.technician.as_ref());
        let origin = self
            .calendar
            .active
            .as_ref()
            .map(|id| self.calendar.orders[id].site)
            .or(self.calendar.location);
        Some(technician_trip(&self.sites, plan, origin, site) as f32 / HZ as f32)
    }

    pub fn new(configs: Vec<Config>) -> Result<Self, String> {
        Self::with_id(NetworkId::default(), configs)
    }

    pub fn with_id(id: NetworkId, configs: Vec<Config>) -> Result<Self, String> {
        let start = configs.first().ok_or("empty network")?.utc_start;
        Self::build(id, clock::default_epoch(start), configs)
    }

    /// Tick zero has a single UTC date and time. Site offsets determine
    /// local time, defaulting to UTC. Legacy local starts use with_id.
    pub fn with_epoch(
        id: NetworkId,
        epoch: DateTime<Utc>,
        mut configs: Vec<Config>,
    ) -> Result<Self, String> {
        if epoch.nanosecond() != 0 {
            return Err("tick zero must be a whole UTC second".into());
        }
        for config in &mut configs {
            config.set_epoch(epoch)?;
        }
        Self::build(id, epoch, configs)
    }

    fn build(id: NetworkId, epoch: DateTime<Utc>, configs: Vec<Config>) -> Result<Self, String> {
        let mut sites = BTreeMap::new();
        let utc_start = epoch.num_seconds_from_midnight();
        if configs.is_empty() {
            return Err("empty network".into());
        }
        for config in configs {
            if config.utc_start != utc_start || utc_start >= 86400 {
                return Err("inconsistent UTC anchor".into());
            }
            if config.site == 0 || config.start >= 86400 || sites.contains_key(&config.site) {
                return Err("invalid or duplicate site".into());
            }
            let id = config.site;
            let station = Station::new(config).map_err(|e| format!("site {id}: {e}"))?;
            sites.insert(id, station);
        }
        let mut journal = events::Journal::default();
        for s in sites.values() {
            for outlet in &s.observations().outlets {
                journal.push(
                    0,
                    s.site().id,
                    Transition::ChargerInstalled(outlet.equipment()),
                );
            }
        }
        Ok(Self {
            id,
            journal,
            tick: 0,
            sites,
            accounts: Accounts::new(100_000_000),
            calendar: Calendar::default(),
            fleet: default(),
            draining: false,
            agreements: default(),
            epoch,
            scenario: None,
        })
    }
    /// All command entry points (including the game) commit through here.
    pub fn apply_checked(&mut self, command: &Command) -> Result<CommandStatus, &'static str> {
        match *command {
            Command::Operate {
                ref network_id,
                ref operation,
            } => {
                if network_id != &self.id {
                    return Err("wrong network");
                }
                let station = self
                    .sites
                    .get_mut(&operation.location().0)
                    .ok_or("unknown site")?;
                let status = station.operate(operation)?;
                self.journal.collect(station);
                return Ok(status);
            }
            Command::Site { site, ref input } => {
                let station = self.sites.get_mut(&site).ok_or("unknown site")?;
                let status = station.apply_control(input)?;
                self.journal.collect(station);
                return Ok(status);
            }
            Command::Order {
                ref id,
                site,
                outlet,
                incident,
                priority,
            } => {
                if id.is_empty() || id.len() > 64 {
                    return Err("empty order");
                }
                let s = self.sites.get(&site).ok_or("unknown site")?;
                if s.incident(outlet) != Some(incident) {
                    return Err("unknown incident");
                }
                let c = s.engine.world().get::<Charger>(s.entity(outlet)?).unwrap();
                let request = s
                    .world()
                    .resource::<StationRepairs>()
                    .get(RepairRequestId(incident))
                    .ok_or("unknown incident")?;
                let work = if let Some(call) = request.service {
                    (call.work_seconds * HZ as f32).round().max(1.) as u64
                } else {
                    let fault = c.current_fault.ok_or("already repaired")?;
                    s.site()
                        .fixed_repair_ticks
                        .map(u64::from)
                        .unwrap_or_else(|| {
                            let seconds = s
                                .site()
                                .policy
                                .repair
                                .duration(fault.repair_duration_secs());
                            (seconds * HZ as f32).ceil() as u64
                        })
                };
                self.calendar.request(Order {
                    id: id.clone(),
                    site,
                    outlet,
                    charger_id: s.observations().outlets[outlet].charger_id,
                    invoice_cents: None,
                    incident,
                    priority,
                    trapped: c.connectors.jammed,
                    filed: self.tick,
                    revision: 1,
                    status: Status::Requested,
                    earliest: 0,
                    latest: 0,
                    eta: None,
                    attempt: 0,
                    work,
                })
            }
            Command::Dispatch {
                ref id,
                revision,
                window,
            } => {
                let previous = self.calendar.orders.get(id).cloned();
                self.calendar.schedule(id, revision, window)?;
                if window.is_some() {
                    let refusal = if !incident_open(&self.sites, &self.calendar.orders[id]) {
                        Some("unknown incident")
                    } else if !self.can_attend(id) {
                        Some("technician unavailable")
                    } else {
                        None
                    };
                    if let Some(reason) = refusal {
                        self.calendar
                            .orders
                            .extend(previous.map(|o| (id.clone(), o)));
                        return Err(reason);
                    }
                } else {
                    let order = &self.calendar.orders[id];
                    if let Some(s) = self.sites.get_mut(&order.site) {
                        s.release_service(RepairRequestId(order.incident));
                    }
                }
                Ok(())
            }
            Command::Contract {
                ref definition,
                kwh,
            } => self.subscribe(definition, kwh),
            Command::Fleet {
                ref id,
                ref eligible,
                due,
                price,
                kwh,
            } => {
                if self.draining
                    || id.is_empty()
                    || id.len() > 64
                    || id.contains('/')
                    || !(0.1..=2.).contains(&price)
                    || !(0.01..=crate::service::fleet_car().battery_kwh).contains(&kwh)
                {
                    return Err("invalid booking");
                }
                let site = *eligible
                    .iter()
                    .filter(|id| self.sites.contains_key(id))
                    .min()
                    .ok_or("no eligible site")?;
                if let Some(b) = self.fleet.get(id) {
                    return if (b.site, b.due, b.price, b.kwh) == (site, due, price, kwh) {
                        Ok(CommandStatus::Applied)
                    } else {
                        Err("conflicting booking")
                    };
                }
                self.fleet.insert(
                    id.clone(),
                    Booking {
                        id: id.clone(),
                        contract: None,
                        site,
                        due,
                        price,
                        kwh,
                        dispatched: false,
                        completed: None,
                    },
                );
                Ok(())
            }
            Command::Arrive { ref arrival } => {
                return self.arrive(arrival).map_err(ArrivalRefusal::as_str);
            }
            Command::Fault { ref fault } => {
                return self.inject_fault(fault).map_err(FaultRefusal::as_str);
            }
            Command::Drain => {
                self.draining = true;
                for site in self.sites.values_mut() {
                    site.config.arrivals_until = 0;
                }
                Ok(())
            }
        }
        .map(|()| CommandStatus::Applied)
    }

    /// Whether the technician can reach this booking within its window.
    fn can_attend(&self, id: &str) -> bool {
        let plan = self.scenario.as_ref().and_then(|s| s.technician.as_ref());
        self.calendar
            .can_attend(id, self.tick, technician_shift(plan), |origin, to| {
                technician_trip(&self.sites, plan, origin, to)
            })
    }

    fn commitments(&mut self) {
        self.contracts();
        for b in self.fleet.values_mut() {
            if !self.draining && !b.dispatched && self.tick >= b.due {
                self.sites.get_mut(&b.site).unwrap().fleet(
                    format!("fleet-{}", b.id),
                    b.price,
                    b.kwh,
                );
                b.dispatched = true;
            }
        }
        let sites = &self.sites;
        let plan = self.scenario.as_ref().and_then(|s| s.technician.as_ref());
        let travel = |origin, to| technician_trip(sites, plan, origin, to);
        let valid = |o: &Order| incident_open(sites, o);
        let shift = technician_shift(plan);
        let from = self.calendar.location;
        if let Some(order) = self.calendar.advance(self.tick, shift, travel, valid) {
            let transfer = travel(from, order.site);
            let station = self.sites.get_mut(&order.site).unwrap();
            if station.send_worker(order.outlet, order.incident).is_err() {
                self.calendar
                    .release(&order.id, order.attempt, Status::Cancelled);
            } else {
                station.engine.site_mut().repair_travel_ticks = transfer;
            }
        }
    }

    pub fn step(&mut self) {
        self.accounts.recent.clear();
        self.commitments();
        self.schedule_inputs();
        if let Some(active) = &self.calendar.active {
            match self.calendar.orders[active].status {
                Status::Travelling => self.journal.totals.worker.travel_ticks += 1,
                Status::OnSite => self.journal.totals.worker.on_site_ticks += 1,
                _ => {}
            }
        }
        for (&site, s) in &mut self.sites {
            // A missed shift invalidates an elective quote, freeing the
            // cabinet immediately for customers or a new booking.
            let expired: Vec<_> = s
                .world()
                .resource::<StationRepairs>()
                .active()
                .filter(|r| r.service.is_some() && r.status == RepairRequestStatus::OpenDiscovered)
                .filter_map(|r| {
                    let order = self
                        .calendar
                        .orders
                        .get(&format!("repair-{site}-{}", r.id.0))?;
                    matches!(order.status, Status::Cancelled | Status::Reschedule).then_some(r.id)
                })
                .collect();
            for id in expired {
                s.release_service(id);
            }
            let periods = s.engine.periods.len();
            s.engine
                .world_mut()
                .resource_mut::<Observations>()
                .trace
                .clear();
            s.step();
            self.journal.collect(s);
            assert_eq!(
                s.observations().tick,
                self.tick + 1,
                "incomplete interval at site {site}"
            );
            for e in &s.observations().trace {
                if e.state.stage == "exit" {
                    self.journal.totals.exit(site, &e.visit);
                }
                if e.state.stage == "exit"
                    && let Some(id) = e.visit.strip_prefix("fleet-")
                    && let Some(b) = self.fleet.get_mut(id)
                {
                    self.agreements.finish(b, false);
                }
            }
            if periods != s.engine.periods.len() {
                self.accounts
                    .post(
                        format!("{site}/utility/{periods}"),
                        -cents(s.engine.periods[periods].net_bill()),
                    )
                    .unwrap();
            }
            for (index, outlet) in s.observations().outlets.iter().enumerate() {
                if outlet.sale.is_none() {
                    continue;
                }
                let id = s.entity(index).unwrap();
                let c = s.engine.world().get::<Charger>(id).unwrap();
                if let Some(r) = &c.receipt {
                    let key = if let Some(id) = &outlet.ledger_key {
                        format!("{site}/sale/{id}/{}", outlet.receipts)
                    } else {
                        format!("{site}/sale/{index}/{}", outlet.receipts)
                    };
                    if self.accounts.post(key, cents(r.revenue)).unwrap()
                        && let Some(booking) =
                            r.contract.as_deref().and_then(|k| k.strip_prefix("fleet-"))
                        && let Some(b) = self.fleet.get_mut(booking)
                    {
                        self.agreements.finish(b, !r.interrupted);
                    }
                }
            }
        }
        if let Some(id) = &self.calendar.active {
            let o = &self.calendar.orders[id];
            let s = &self.sites[&o.site];
            if o.status == Status::OnSite && s.technician().is_available() {
                let request = s
                    .engine
                    .world()
                    .resource::<StationRepairs>()
                    .get(RepairRequestId(o.incident));
                let result = match request.map(|r| r.status) {
                    Some(RepairRequestStatus::Resolved) => Status::Resolved,
                    Some(RepairRequestStatus::NeedsRetry) => Status::NeedsRetry,
                    _ => Status::Cancelled,
                };
                let charge = s.site().repair_bill.net_cents();
                let key = s.observations().outlets[o.outlet]
                    .ledger_key
                    .clone()
                    .unwrap_or_else(|| o.outlet.to_string());
                let prefix = format!("{}/repair/{key}/", o.site);
                if self
                    .accounts
                    .post(format!("{prefix}{}/{}", o.incident, o.attempt), -charge)
                    .unwrap()
                {
                    self.journal
                        .totals
                        .repair(s.observations().outlets[o.outlet].charger_id, charge);
                }
                self.calendar
                    .finish(&id.clone(), o.attempt, result, Some(charge));
            }
        }
        self.tick += 1;
        let now = self.utc_ticks();
        if now.is_multiple_of(DAY) {
            self.close_contract_day(now / DAY - 1);
        }
    }

    /// Build a single consistent view with the transitions since this
    /// subscriber's last confirmed cursor, filtered to those same sites.
    pub fn snapshot_since(
        &mut self,
        after: u64,
        include: impl Fn(u32) -> bool,
    ) -> Result<Value, CursorError> {
        let batch = self.events_for(after, &include)?;
        let mut snapshot = self.snapshot_for(include);
        snapshot["transitions"] = json!(batch);
        Ok(snapshot)
    }

    pub fn snapshot(&mut self) -> Value {
        self.snapshot_for(|_| true)
    }

    /// Filter presentation only. Every site has already advanced at 30 Hz,
    /// including those with no active subscription.
    pub fn snapshot_for(&mut self, include: impl Fn(u32) -> bool) -> Value {
        let clock = self.clock();
        let mut sites = vec![];
        for (&id, s) in &mut self.sites {
            if !include(id) {
                continue;
            }
            let worker = s.worker_position();
            let w = s.engine.world_mut();
            let tokens: BTreeMap<_, _> = w
                .query::<&Driver>()
                .iter(w)
                .map(|d| (d.id.clone(), d.evcc_id.clone()))
                .collect();
            let o = s.observations();
            let incidents: Vec<_> = (0..o.outlets.len()).map(|i| s.incident(i)).collect();
            let state = s.site();
            sites.push(json!({"id":id,"name":state.name,"tick":s.tick(),"main_breaker_open":o.main_breaker_open,"outlets":o.outlets,"incidents":incidents,
                "installation":state.installation,"layout":s.config.layout,"layout_revision":s.engine.layout_revision(),"utc_offset_seconds":s.config.offset_seconds(),"local_seconds":clock.local_seconds(s.config.offset_seconds()),
                "visits":o.active,"driver_tokens":tokens,"events":o.trace,"arrivals":o.arrivals,"exits":o.exits,"sessions":state.sessions,
                "weather":state.weather,"price":state.pricing.flat.price_kwh,"tariff":state.pricing,
                "import_limit_kw":s.import_limits().effective_kw(),"import_limits":s.import_limits(),
                "grid":state.grid_import,"phases":state.phases,"voltage":state.voltage,"limit":state.capacity,"energy":state.meter.energy,
                "period":s.engine.periods.len(),"utility":state.meter.net_bill(),
                "technician":{"position":worker,"state":s.technician().status(),"remaining":s.technician().repair_remaining()}}));
            if state.installation > 0 {
                sites.last_mut().unwrap()["lot"] = json!(state.grid);
            }
        }
        json!({"network_id":self.id,"event_cursor":self.event_cursor(),"tick":self.tick,"clock":clock,"sites":sites,"delivered_wh":self.delivered_wh(),"cash_cents":self.accounts.cash_cents,"postings":self.accounts.postings.len(),
            "fleet":self.fleet,"contracts":self.agreements.active,"calendar":self.calendar,"draining":self.draining})
    }
}
