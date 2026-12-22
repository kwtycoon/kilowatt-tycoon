//! Station automation uses the same shared calendar as a manual call.
//! Quotes belong to physical repair requests and survive travel and retries.
use super::*;
use kwt_engine::{
    charger::ServiceTask,
    faults::Inspection,
    headless::{LabourPercent, RepairBill, StationRepairs},
    technician::{
        Estimate, FieldQuote, RepairRequestId, RepairRequestStatus, ServiceCall, ServiceSites,
    },
};

pub use kwt_engine::charger::RackWork;

/// The client echoes the offer shown for this installation. The engine
/// recomputes the job and Company rechecks the ceiling before accepting.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RackOffer {
    pub work: RackWork,
    pub revision: u64,
    pub max_cents: u32,
}

/// Approval of a specific failed visit. A future failure on the same
/// incident needs a new decision, even if its price is unchanged.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReturnVisit {
    pub incident: u64,
    pub revision: u64,
    pub estimated_cents: i64,
}

/// Why a trusted host's technician booking or return-visit approval was
/// refused. The command outcome carries the snake_case name as its reason.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RepairRefusal {
    /// No charger with this id is installed now.
    UnknownCharger,
    /// The incident is not the charger's open incident. It may be repaired.
    UnknownIncident,
    /// The window starts after it ends, or ends before the current tick.
    InvalidWindow,
    /// The technician cannot arrive in the window, around the bookings that
    /// go first, or cannot finish before the shift ends.
    TechnicianUnavailable,
    /// The technician is already booked, travelling or on site for it.
    AlreadyScheduled,
    /// The site's operator is on the way to this incident or working on it.
    OperatorHelping,
    /// A visit failed. Approve the return visit instead.
    NeedsApproval,
    /// No failed visit waits for approval on this incident.
    NotAwaitingApproval,
    /// The order revision or the return visit estimate has changed.
    VisitChanged,
}

impl RepairRefusal {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::UnknownCharger => "unknown_charger",
            Self::UnknownIncident => "unknown_incident",
            Self::InvalidWindow => "invalid_window",
            Self::TechnicianUnavailable => "technician_unavailable",
            Self::AlreadyScheduled => "already_scheduled",
            Self::OperatorHelping => "operator_helping",
            Self::NeedsApproval => "needs_approval",
            Self::NotAwaitingApproval => "not_awaiting_approval",
            Self::VisitChanged => "visit_changed",
        }
    }

    /// Name a refusal from the shared calendar path the player also uses.
    pub(super) fn of(reason: &'static str) -> Self {
        match reason {
            "unknown site" | "unknown or retired charger" => Self::UnknownCharger,
            "invalid window" => Self::InvalidWindow,
            "technician unavailable" => Self::TechnicianUnavailable,
            "operator already helping" => Self::OperatorHelping,
            "incident already assigned" | "conflicting order" | "stale or active order" => {
                Self::AlreadyScheduled
            }
            reason => {
                debug_assert!(
                    matches!(reason, "unknown incident" | "already repaired"),
                    "unnamed repair refusal: {reason}"
                );
                Self::UnknownIncident
            }
        }
    }
}

fn labour_rate(hero: &Hero, station: &Station, outlet: usize, charger: ChargerId) -> LabourPercent {
    let previous = hero.has_serviced(charger.serial).then_some(hero.kind);
    let watching = station
        .entity(outlet)
        .is_ok_and(|entity| hero.assignment.guards(charger.location, entity));
    let quote = TechnicianRate::for_service(previous, Some(hero.kind), watching);
    LabourPercent((quote.multiplier() * 100.).round() as u16)
}

impl Company {
    pub(super) fn return_visit(&self, site: u32, incident: u64) -> Option<ReturnVisit> {
        let station = self.network.sites.get(&site)?;
        let request = station
            .world()
            .resource::<StationRepairs>()
            .get(RepairRequestId(incident))?;
        if request.status != RepairRequestStatus::NeedsRetry || !request.dispatch_costs_recorded {
            return None;
        }
        // Cancelling an approved return visit does not approve the next one.
        // An open order for the incident takes precedence over a cancelled one.
        use kwt_server::operations::Status;
        let job = self
            .network
            .calendar
            .orders
            .values()
            .filter(|o| o.site == site && o.incident == incident)
            .max_by_key(|o| o.status != Status::Cancelled)
            .filter(|o| matches!(o.status, Status::NeedsRetry | Status::Cancelled))?;
        let mut estimate = RepairBill::default();
        request.return_visit_bill(
            &mut estimate,
            station.site().policy(SiteId(site)),
            self.network.technician_travel_seconds(site)?,
        )?;
        Some(ReturnVisit {
            incident,
            revision: job.revision,
            estimated_cents: estimate.net_cents(),
        })
    }

    pub(super) fn rack_offer(
        &self,
        site: u32,
        outlet: usize,
    ) -> Option<(RackOffer, Option<ServiceCall<LabourPercent>>)> {
        let station = self.network.sites.get(&site)?;
        let c = station
            .world()
            .get::<Charger>(station.entity(outlet).ok()?)?;
        let work = c.rack_work()?;
        let revision = c.rack.revision;
        if work == RackWork::Reset {
            return Some((
                RackOffer {
                    work,
                    revision,
                    max_cents: 0,
                },
                None,
            ));
        }
        let view = station.observations().outlets.get(outlet)?;
        if view.contact.is_some() || view.reservation.is_some() || view.withdrawing {
            return None;
        }
        let policy = station.site().policy(SiteId(site));
        let estimate = ServiceCall::quote(
            c,
            Estimate {
                task: if work == RackWork::ServiceModules {
                    ServiceTask::Power
                } else {
                    ServiceTask::Filter
                },
                head: c.inspection_head(),
                add_guide: false,
                guide_price: 0.,
                cable_parts: 0.,
                warranty: policy.warranty,
                rate: labour_rate(
                    self.campaign.heroes.get(&site)?,
                    station,
                    outlet,
                    view.charger_id,
                ),
                travel: self.network.technician_travel_seconds(site)?,
            },
            |seconds| policy.duration(seconds),
        );
        let max_cents = (estimate.total() * 100.).ceil() as u32;
        Some((
            RackOffer {
                work,
                revision,
                max_cents,
            },
            Some(estimate),
        ))
    }

    pub(super) fn service_rack(
        &mut self,
        charger: ChargerId,
        outlet: usize,
        offer: RackOffer,
    ) -> Result<CommandStatus, &'static str> {
        let site = charger.location.0;
        let (_, estimate) = self
            .rack_offer(site, outlet)
            .filter(|(current, _)| *current == offer)
            .ok_or("rack service changed")?;
        if let Some(call) = estimate {
            let committed: f32 = self
                .network
                .sites
                .values()
                .map(|s| s.world().resource::<StationRepairs>().committed_cost())
                .sum();
            if self.campaign.game.cash < committed + call.total() {
                return Err("insufficient funds");
            }
            let status = self.network.book_service(charger, call)?;
            self.campaign.game.record_dispatch();
            self.account();
            self.unlock();
            Ok(status)
        } else {
            let station = self.network.sites.get_mut(&site).ok_or("unknown site")?;
            let entity = station.entity(outlet)?;
            station
                .world_mut()
                .get_mut::<Charger>(entity)
                .ok_or("missing charger")?
                .reset_modules()?;
            self.network.refresh_charger(charger)?;
            self.record(Some(site), Fact::RackReset(charger));
            Ok(CommandStatus::Applied)
        }
    }

    pub(super) fn quote_repair(&mut self, site: u32, incident: u64) {
        let Some(station) = self.network.sites.get_mut(&site) else {
            return;
        };
        let hero = &self.campaign.heroes[&site];
        let Some((outlet, unit)) = station
            .observations()
            .outlets
            .iter()
            .enumerate()
            .find(|(i, _)| station.incident(*i) == Some(incident))
        else {
            return;
        };
        let rate = labour_rate(hero, station, outlet, unit.charger_id);
        let warranty = station.site().policy.repair.warranty;
        let mut registry = station.world_mut().resource_mut::<StationRepairs>();
        if let Some(request) = registry.get_mut(RepairRequestId(incident)) {
            request
                .field_quote
                .get_or_insert(FieldQuote { rate, warranty });
        }
    }

    /// Inspect the existing installation as soon as a monitoring contract
    /// starts. The regular fault system handles future discoveries.
    pub(super) fn inspect_upgrade(&mut self, site: u32) {
        let station = self.network.sites.get_mut(&site).unwrap();
        let now = station.tick() as f32 / HZ as f32;
        let policy = station.site().monitoring;
        let mut changed = Vec::new();
        for index in 0..station.observations().outlets.len() {
            let outlet = &station.observations().outlets[index];
            if outlet.active_fault.is_none() {
                continue;
            }
            let charger = outlet.charger_id;
            let Ok(entity) = station.entity(index) else {
                continue;
            };
            if let Some(mut c) = station.world_mut().get_mut::<Charger>(entity) {
                c.inspect_fault(entity, now, policy, Inspection::Upgrade);
                changed.push(charger);
            }
        }
        for charger in changed {
            // Each id came from the same checked installation above.
            let _ = self.network.refresh_charger(charger);
        }
    }

    pub(super) fn automatic_service(&mut self) {
        let mut needed = Vec::new();
        for (&id, station) in &self.network.sites {
            if !station.site().policy.repair.auto_dispatch {
                continue;
            }
            for (index, unit) in station.observations().outlets.iter().enumerate() {
                if unit.active_fault.is_none() || !unit.fault_reported {
                    continue;
                }
                let Some(incident) = station.incident(index) else {
                    continue;
                };
                if self.operator_helping(id, index, incident) {
                    continue;
                }
                // Respect manual dispatch, cancellation, and host scheduling.
                // A failed visit waits for the player to approve another.
                if self
                    .network
                    .calendar
                    .orders
                    .values()
                    .any(|job| job.site == id && job.incident == incident)
                {
                    continue;
                }
                needed.push((unit.charger_id, incident));
            }
        }
        for (charger, incident) in needed {
            if self.network.dispatch_repair(charger, incident, 1).is_ok() {
                self.quote_repair(charger.location.0, incident);
                self.campaign.game.record_dispatch();
            }
        }
    }
}
