//! Cumulative observations survive journal eviction and cabinet retirement.
//! No polling cadence, wall clock or external decision is needed to count them.
use super::*;
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct BusinessReport {
    pub network_id: NetworkId,
    pub since_tick: u64,
    pub tick: u64,
    pub locations: Vec<LocationReport>,
    pub technician: TechnicianTime,
    pub repair_cost_cents: i64,
    pub operating_profit_cents: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct LocationReport {
    pub location: LocationId,
    pub arrivals: usize,
    pub served: u64,
    pub retried: u64,
    pub abandoned: u64,
    pub chargers: Vec<ChargerReport>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ChargerReport {
    pub charger: ChargerId,
    pub installed_tick: u64,
    pub removed_tick: Option<u64>,
    pub successful_attempts: u64,
    pub failed_attempts: u64,
    pub energy_wh: f64,
    pub charging_revenue_cents: i64,
    pub repair_cost_cents: i64,
    pub downtime_ticks: u64,
    pub fault_ticks: u64,
    pub availability: Option<f64>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TechnicianTime {
    pub travel_ticks: u64,
    /// Includes the walk to and from the cabinet and any on-site wait.
    pub on_site_ticks: u64,
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub(super) struct Totals {
    since: u64,
    locations: BTreeMap<u32, Location>,
    pub worker: TechnicianTime,
}

#[derive(Clone, Default, Serialize, Deserialize)]
struct Location {
    served: u64,
    abandoned: u64,
    retried: u64,
    // Release each entry at exit. A driver can retry at a different cabinet.
    visits: BTreeMap<String, Progress>,
    units: BTreeMap<u64, Unit>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
struct Progress {
    retried: bool,
    served: bool,
}

#[derive(Clone, Default, Serialize, Deserialize)]
struct Unit {
    installed: u64,
    removed: Option<u64>,
    state_since: u64,
    status: ChargerStatus,
    downtime: u64,
    faulted: u64,
    success: u64,
    failed: u64,
    wh: f64,
    sales: i64,
    repairs: i64,
    connected: Option<String>,
}

impl Unit {
    fn account_until(&mut self, tick: u64) {
        let elapsed = tick - self.state_since;
        if matches!(
            self.status,
            ChargerStatus::Faulted | ChargerStatus::Unavailable
        ) {
            self.downtime += elapsed;
        }
        if self.status == ChargerStatus::Faulted {
            self.faulted += elapsed;
        }
        self.state_since = tick;
    }
    fn report(&self, charger: ChargerId, tick: u64) -> ChargerReport {
        let mut unit = self.clone();
        let end = self.removed.unwrap_or(tick);
        unit.account_until(end);
        let elapsed = end - self.installed;
        ChargerReport {
            charger,
            installed_tick: self.installed,
            removed_tick: self.removed,
            successful_attempts: self.success,
            failed_attempts: self.failed,
            energy_wh: self.wh,
            charging_revenue_cents: self.sales,
            repair_cost_cents: self.repairs,
            downtime_ticks: unit.downtime,
            fault_ticks: unit.faulted,
            availability: (elapsed > 0).then(|| 1. - unit.downtime as f64 / elapsed as f64),
        }
    }
}

impl Totals {
    pub fn record(&mut self, tick: u64, event: &Transition) {
        use Transition::*;
        let Some(id) = event.charger() else { return };
        let site = self.locations.entry(id.location.0).or_default();
        let unit = site.units.entry(id.serial).or_default();
        match event {
            ChargerInstalled(_) => {
                unit.installed = tick;
                unit.state_since = tick;
            }
            ChargerRemoved { .. } => {
                unit.account_until(tick);
                unit.removed = Some(tick);
            }
            ChargerStatusChanged { status, .. } => {
                unit.account_until(tick);
                unit.status = *status;
            }
            VehicleConnected { visit, .. } => {
                if let Some(v) = site.visits.get_mut(visit) {
                    if !v.retried {
                        site.retried += 1;
                        v.retried = true;
                    }
                } else {
                    site.visits.insert(visit.clone(), Progress::default());
                }
                unit.connected = Some(visit.clone());
            }
            VehicleDisconnected(c) => {
                if c.session.is_none() {
                    unit.failed += 1;
                }
                unit.connected = None;
            }
            MeterUpdated(r) => unit.wh = r.meter_wh,
            ChargingStopped {
                reading,
                interrupted,
                revenue,
                ..
            } => {
                unit.wh = reading.meter_wh;
                if let Some(sale) = revenue {
                    unit.sales += super::network::cents(*sale);
                }
                if *interrupted {
                    unit.failed += 1;
                } else {
                    unit.success += 1;
                    if let Some(v) = unit
                        .connected
                        .as_ref()
                        .and_then(|id| site.visits.get_mut(id))
                        && !v.served
                    {
                        v.served = true;
                        site.served += 1;
                    }
                }
            }
            _ => {}
        }
    }
    pub fn exit(&mut self, site: u32, visit: &str) {
        let site = self.locations.entry(site).or_default();
        if !site.visits.remove(visit).is_some_and(|v| v.served) {
            site.abandoned += 1;
        }
    }
    pub fn repair(&mut self, charger: ChargerId, cents: i64) {
        self.locations
            .entry(charger.location.0)
            .or_default()
            .units
            .entry(charger.serial)
            .or_default()
            .repairs += cents;
    }

    pub fn validate(&mut self, tick: u64, sites: &BTreeMap<u32, Station>) -> Result<(), String> {
        // Earlier v2 saves predate lifetime counts. Preserve installed meters
        // and begin counting visit outcomes at this restoration boundary.
        if self.locations.is_empty() {
            self.since = tick;
            for (&id, s) in sites {
                let site = self.locations.entry(id).or_default();
                for o in &s.observations().outlets {
                    let connected = o.contact.as_ref().map(|c| c.visit.clone());
                    if let Some(v) = &connected {
                        site.visits.insert(v.clone(), Progress::default());
                    }
                    site.units.insert(
                        o.charger_id.serial,
                        Unit {
                            installed: tick,
                            state_since: tick,
                            status: o.status,
                            wh: o.wh,
                            connected,
                            ..default()
                        },
                    );
                }
            }
        }
        if self.since > tick
            || self.locations.len() != sites.len()
            || self
                .worker
                .on_site_ticks
                .saturating_add(self.worker.travel_ticks)
                > tick
        {
            return Err("invalid business report window".into());
        }
        for (&id, s) in sites {
            let site = self.locations.get(&id).ok_or("missing business location")?;
            for (&serial, u) in &site.units {
                if serial == 0
                    || serial >= s.next_charger
                    || u.installed > u.state_since
                    || u.state_since > tick
                    || u.removed.is_some_and(|t| t != u.state_since)
                    || u.downtime > u.state_since - u.installed
                    || u.faulted > u.downtime
                {
                    return Err("invalid cabinet history".into());
                }
            }
            for o in &s.observations().outlets {
                let u = site
                    .units
                    .get(&o.charger_id.serial)
                    .ok_or("missing cabinet history")?;
                if u.removed.is_some()
                    || u.wh != o.wh
                    || u.status != o.status
                    || u.connected.as_deref() != o.contact.as_ref().map(|c| c.visit.as_str())
                {
                    return Err("inconsistent cabinet history".into());
                }
            }
        }
        Ok(())
    }
}

impl Network {
    /// Lifetime readings of all physical installations, including retired
    /// cabinets. Local day rollovers and viewer subscriptions do not reset it.
    pub fn delivered_wh(&self) -> f64 {
        self.journal
            .totals
            .locations
            .values()
            .flat_map(|site| site.units.values())
            .map(|unit| unit.wh)
            .sum()
    }

    /// Net physical earnings include utility costs accrued through this tick.
    /// A campaign adds the game ledger's operating expenses and credits.
    pub fn business_report(&self) -> BusinessReport {
        let totals = &self.journal.totals;
        let mut repair_cost_cents = 0;
        let mut locations = Vec::new();
        let mut profit = self
            .accounts
            .postings
            .iter()
            .filter(|(k, _)| !k.starts_with("company/"))
            .map(|(_, v)| v)
            .sum::<i64>();
        for (&id, s) in &self.sites {
            let site = &totals.locations[&id];
            let location = LocationId(id);
            let mut chargers = Vec::new();
            for (&serial, unit) in &site.units {
                repair_cost_cents += unit.repairs;
                chargers.push(unit.report(ChargerId { location, serial }, self.tick));
            }
            profit -= super::network::cents(s.site().meter.net_bill());
            locations.push(LocationReport {
                location,
                arrivals: s.observations().arrivals,
                served: site.served,
                retried: site.retried,
                abandoned: site.abandoned,
                chargers,
            });
        }
        BusinessReport {
            network_id: self.id().clone(),
            tick: self.tick,
            since_tick: totals.since,
            locations,
            technician: totals.worker,
            repair_cost_cents,
            operating_profit_cents: profit,
        }
    }
}
