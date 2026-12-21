//! Admission and dispatch for one worker. The durable request authorizes
//! the work. A message only identifies the request to consider.
use super::*;
use crate::{
    charger::{Charger, FaultType},
    grid::SiteGrid,
    lifecycle::ChargerFaultEvent,
    site::BelongsToSite,
};
use bevy::ecs::system::SystemParam;

pub struct ServiceSite<'a> {
    pub grid: &'a SiteGrid,
    pub offset: Vec2,
    pub root: Option<Entity>,
}

#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub struct RepairPolicy {
    pub warranty: WarrantyTier,
    pub operator_time: f32,
    pub equipment_time: f32,
    pub fixed_duration_secs: Option<f32>,
    pub failure_chance: f32,
    pub recovery: f32,
    pub auto_dispatch: bool,
}
impl Default for RepairPolicy {
    fn default() -> Self {
        Self {
            warranty: default(),
            operator_time: 1.,
            equipment_time: 1.,
            fixed_duration_secs: None,
            failure_chance: 0.20,
            recovery: 1.,
            auto_dispatch: false,
        }
    }
}
impl RepairPolicy {
    pub fn duration(self, seconds: f32) -> f32 {
        self.fixed_duration_secs
            .unwrap_or(seconds * self.operator_time * self.equipment_time)
    }
}

/// The network sets the worker's location after inter-site travel. A
/// worker already on the property incurs no second travel charge.
pub trait ServiceSites {
    fn viewed(&self) -> Option<SiteId>;
    fn site(&self, id: SiteId) -> Option<ServiceSite<'_>>;
    fn policy(&self, id: SiteId) -> RepairPolicy;
    fn between(&self, from: SiteId, to: SiteId) -> f32;
    fn travel(&self, from: Option<SiteId>, to: SiteId) -> f32 {
        travel_seconds(from, to, |a, b| self.between(a, b))
    }
}

pub fn travel_seconds(
    from: Option<SiteId>,
    to: SiteId,
    between: impl FnOnce(SiteId, SiteId) -> f32,
) -> f32 {
    match from {
        None => BASE_TRAVEL_TIME,
        Some(id) if id == to => 0.,
        Some(id) => between(id, to),
    }
}

#[derive(Clone, Copy)]
pub(super) enum Job {
    Fault(FaultType),
    Service(f32),
}
impl Job {
    pub(super) fn priority(self) -> bool {
        matches!(
            self,
            Self::Fault(FaultType::StuckConnector) | Self::Service(_)
        )
    }
}

impl<R: LabourRate> RepairRequest<R> {
    pub fn dispatch(&self) -> TechnicianDispatchEvent {
        TechnicianDispatchEvent {
            request_id: self.id,
            charger_entity: self.charger_entity,
            charger_id: self.charger_id.clone(),
        }
    }
    /// Approved work only. A failed visit waits for the player.
    fn recoverable(&self) -> bool {
        use RepairRequestStatus::*;
        matches!(self.status, WaitingForBay | Queued)
            || self.status == OpenDiscovered && self.last_dispatch_at.is_some()
    }
    pub(super) fn job<O>(&self, c: &Charger<O>, site: SiteId) -> Option<Job> {
        if !self.status.is_open() || !self.matches_charger(c, site) {
            return None;
        }
        if let Some(call) = self.service {
            return call
                .matches(self, c, site)
                .then_some(Job::Service(call.work_seconds));
        }
        self.fault_type
            .filter(FaultType::requires_technician)
            .map(Job::Fault)
    }
    fn matches_dispatch(&self, q: &QueuedDispatch) -> bool {
        self.status.is_open()
            && self.charger_entity == q.charger_entity
            && self.site_id == q.site_id
            && self.charger_id == q.charger_id
    }
}

impl<R: LabourRate> RepairRequestRegistry<R> {
    pub fn reconcile<O>(&mut self, id: Entity, mut c: Mut<'_, Charger<O>>, site: SiteId, now: f32) {
        if let Some(r) = self.active_for_charger(id)
            && let Some(call) = r.service
        {
            if call.matches(r, &c, site) {
                return;
            }
            self.resolve_for_charger(id, now, RepairResolution::Cancelled);
        }
        if c.connectors.callout.is_some() {
            c.connectors.callout = None;
        }
        let Some(fault) = c.current_fault else {
            self.resolve_for_charger(id, now, RepairResolution::Resolved);
            return;
        };
        if !fault.requires_technician() || c.self_test.is_some() {
            self.resolve_for_charger(id, now, RepairResolution::Cancelled);
            return;
        }
        self.observe_fault(id, site, &c, now, RepairRequestSource::Reconciliation);
        if c.fault_discovered || c.fault_is_detected {
            let source = if c.fault_is_detected {
                RepairRequestSource::OemDetection
            } else {
                RepairRequestSource::DriverDiscovery
            };
            self.mark_discovered(id, c.fault_detected_at.unwrap_or(now), source);
        }
    }

    pub fn automatic<O>(
        &mut self,
        event: &ChargerFaultEvent,
        c: &Charger<O>,
        site: SiteId,
        guarded: bool,
    ) -> Option<TechnicianDispatchEvent> {
        if (event.fault_type == FaultType::StuckConnector && guarded)
            || self
                .active_for_charger(event.charger_entity)
                .is_some_and(|r| r.status == RepairRequestStatus::NeedsRetry)
            || event.charger_id != c.id
            || c.current_fault != Some(event.fault_type)
        {
            return None;
        }
        let now = c.fault_detected_at.unwrap_or_default();
        let id = self.observe_fault(
            event.charger_entity,
            site,
            c,
            now,
            RepairRequestSource::AutoDispatch,
        )?;
        self.mark_discovered(event.charger_entity, now, RepairRequestSource::OemDetection);
        Some(self.get(id)?.dispatch())
    }

    pub fn enqueue<O>(
        &mut self,
        tech: &mut TechnicianState,
        event: &TechnicianDispatchEvent,
        c: &Charger<O>,
        site: SiteId,
        now: f32,
        quote: impl FnOnce() -> FieldQuote<R>,
    ) -> bool {
        if c.connectors.service
            || event.charger_id != c.id
            || !self
                .active_for_charger(event.charger_entity)
                .is_some_and(|r| {
                    r.id == event.request_id
                        && match r.job(c, site) {
                            Some(Job::Fault(_)) => c.connectors.callout.is_none(),
                            Some(Job::Service(_)) => c.connectors.callout == Some(r.id),
                            None => false,
                        }
                })
        {
            return false;
        }
        let source = RepairRequestSource::ManualDispatch;
        self.mark_discovered(
            event.charger_entity,
            c.fault_detected_at.unwrap_or(now),
            source,
        );
        if !self.queue(event.request_id, now, source) {
            return false;
        }
        self.get_mut(event.request_id)
            .unwrap()
            .field_quote
            .get_or_insert_with(quote);
        tech.queue_dispatch(
            event.request_id,
            event.charger_entity,
            event.charger_id.clone(),
            site,
        )
    }

    /// Recover approved work in booking order. An occupied bay keeps its
    /// reservation without holding up the worker or authorizing new work.
    pub fn recover<O: Send + Sync + 'static>(
        &mut self,
        tech: &mut TechnicianState,
        units: &Query<(&Charger<O>, &BelongsToSite)>,
        now: f32,
        mut clear: impl FnMut(&RepairRequest<R>, &Charger<O>) -> bool,
    ) {
        let mut ids: Vec<_> = self
            .active()
            .filter(|r| r.recoverable() && !tech.is_charger_queued(r.charger_entity))
            .map(|r| r.id)
            .collect();
        ids.sort_unstable_by_key(|id| id.0);
        for id in ids {
            let Some(r) = self.get(id) else {
                continue;
            };
            let Ok((c, owner)) = units.get(r.charger_entity) else {
                continue;
            };
            if c.connectors.service
                || (r.status == RepairRequestStatus::WaitingForBay && !clear(r, c))
                || r.job(c, owner.site_id).is_none()
            {
                continue;
            }
            let (entity, name, site) = (r.charger_entity, r.charger_id.clone(), r.site_id);
            let source = if r.status == RepairRequestStatus::NeedsRetry {
                RepairRequestSource::Retry
            } else {
                r.source
            };
            if r.status == RepairRequestStatus::Queued || self.queue(id, now, source) {
                tech.queue_dispatch(id, entity, name, site);
            }
        }
    }

    pub(super) fn priority(&self, id: RepairRequestId) -> bool {
        self.get(id).is_some_and(|r| {
            r.status.is_open()
                && (r.service.is_some() || r.fault_type == Some(FaultType::StuckConnector))
        })
    }
    pub(super) fn rescue(&self, tech: &TechnicianState) -> Option<usize> {
        tech.dispatch_queue.iter().position(|q| {
            self.get(q.request_id).is_some_and(|r| {
                r.status.is_open() && r.fault_type == Some(FaultType::StuckConnector)
            })
        })
    }

    pub(super) fn queued_job<O>(
        &self,
        q: &QueuedDispatch,
        c: &Charger<O>,
        site: SiteId,
    ) -> Option<Job> {
        let request = self.get(q.request_id)?;
        if !request.matches_dispatch(q) || q.site_id != site {
            return None;
        }
        request.job(c, site)
    }

    /// Accepted estimates settle at handback. Field dispatch buys parts
    /// once per incident, including across retries and saved shifts.
    pub(super) fn start<O>(
        &mut self,
        id: RepairRequestId,
        job: Job,
        unit: &mut Charger<O>,
        policy: RepairPolicy,
        ledger: &mut impl RepairLedger,
    ) -> f32 {
        match job {
            Job::Service(seconds) => seconds,
            Job::Fault(fault) => {
                if self.mark_dispatch_costs_recorded(id) {
                    let coverage = self
                        .get(id)
                        .and_then(|r| r.field_quote)
                        .map_or(policy.warranty, |q| q.warranty);
                    field_parts(ledger, unit, fault, coverage);
                    ledger.dispatched();
                }
                policy.duration(fault.repair_duration_secs())
            }
        }
    }
}

#[derive(SystemParam)]
pub struct FieldService<'w, 's, O: Send + Sync + 'static, R: LabourRate = ()> {
    pub tech: ResMut<'w, TechnicianState>,
    pub registry: ResMut<'w, RepairRequestRegistry<R>>,
    pub(super) units: Query<'w, 's, (&'static mut Charger<O>, &'static BelongsToSite)>,
}

impl<O: Send + Sync + 'static, R: LabourRate> FieldService<'_, '_, O, R> {
    pub fn admit(
        &mut self,
        event: &TechnicianDispatchEvent,
        now: f32,
        quote: impl FnOnce(&Charger<O>, SiteId) -> FieldQuote<R>,
    ) {
        if let Ok((c, owner)) = self.units.get(event.charger_entity) {
            self.registry
                .enqueue(&mut self.tech, event, c, owner.site_id, now, || {
                    quote(c, owner.site_id)
                });
        }
    }
    pub fn dispatch(
        &mut self,
        sites: &impl ServiceSites,
        ledger: &mut impl RepairLedger,
        now: f32,
    ) {
        if let Some(viewed) = sites.viewed() {
            self.reprioritize(viewed);
        }
        self.registry
            .start_next(&mut self.tech, &mut self.units, sites, ledger, now);
    }

    fn reprioritize(&mut self, viewed: SiteId) {
        let tech = &mut self.tech;
        if !tech.has_queued_dispatch_for_site(viewed)
            || !matches!(
                tech.status(),
                TechStatus::EnRoute | TechStatus::WaitingAtSite
            )
            || tech.active_site_id().is_none_or(|s| s == viewed)
        {
            return;
        }
        let (Some(id), Some(entity)) = (tech.active_request_id(), tech.active_charger()) else {
            return;
        };
        let Ok((c, owner)) = self.units.get(entity) else {
            return;
        };
        if self.registry.priority(id) || !self.registry.set_status(id, RepairRequestStatus::Queued)
        {
            return;
        }
        tech.set_idle();
        tech.queue_dispatch_front(id, entity, c.id.clone(), owner.site_id);
    }
}

impl<R: LabourRate> RepairRequestRegistry<R> {
    pub fn start_next<O: Send + Sync + 'static>(
        &mut self,
        tech: &mut TechnicianState,
        units: &mut Query<(&mut Charger<O>, &BelongsToSite)>,
        sites: &impl ServiceSites,
        ledger: &mut impl RepairLedger,
        now: f32,
    ) {
        if !tech.is_available() {
            return;
        }
        while let Some(q) = self
            .rescue(tech)
            .and_then(|i| tech.dispatch_queue.remove(i))
            .or_else(|| tech.pop_next_dispatch_for_site(sites.viewed()))
        {
            let Some(request) = self.get(q.request_id) else {
                continue;
            };
            if !request.matches_dispatch(&q) {
                continue;
            }
            let Ok((mut c, owner)) = units.get_mut(q.charger_entity) else {
                self.resolve(q.request_id, now, RepairResolution::Cancelled);
                continue;
            };
            let site = owner.site_id;
            let Some(job) = self.queued_job(&q, &c, site) else {
                let resolution = if c.current_fault.is_none() && request.service.is_none() {
                    RepairResolution::Resolved
                } else {
                    RepairResolution::Cancelled
                };
                self.resolve(q.request_id, now, resolution);
                continue;
            };
            let travel = sites.travel(tech.current_site_id, site);
            self.set_status(q.request_id, RepairRequestStatus::EnRoute);
            let duration = self.start(q.request_id, job, &mut c, sites.policy(site), ledger);
            tech.begin_en_route(q.request_id, q.charger_entity, site, travel, duration);
            break;
        }
    }
}

/// An approved estimate. The host checks the budget and bay occupancy
/// before transferring the cabinet from the operator to the technician.
pub struct Booking<R = ()> {
    pub entity: Entity,
    pub site: SiteId,
    pub request: Option<RepairRequestId>,
    pub estimate: ServiceCall<R>,
    pub occupied: bool,
}

impl<R: LabourRate> RepairRequestRegistry<R> {
    pub fn committed_cost(&self) -> f32 {
        self.iter()
            .filter(|r| r.status.is_open())
            .filter_map(|r| r.service)
            .map(ServiceCall::total)
            .sum()
    }

    pub fn book<O>(
        &mut self,
        tech: &mut TechnicianState,
        c: &mut Charger<O>,
        booking: Booking<R>,
        now: f32,
    ) -> Option<RepairRequestId> {
        let Booking {
            entity,
            site,
            occupied,
            ..
        } = booking;
        if tech.is_charger_queued(entity) {
            return None;
        }
        let id = self.reserve_service(c, booking, now)?;
        let source = RepairRequestSource::ManualDispatch;
        if occupied {
            self.set_status(id, RepairRequestStatus::WaitingForBay);
        } else {
            let queued = self.queue(id, now, source);
            let booked = tech.queue_dispatch(id, entity, c.id.clone(), site);
            debug_assert!(queued && booked);
        }
        Some(id)
    }

    /// Sign the parts and labour ceiling and hold the equipment. Hosts
    /// with a network calendar admit the worker only after travel.
    pub fn reserve_service<O>(
        &mut self,
        c: &mut Charger<O>,
        booking: Booking<R>,
        now: f32,
    ) -> Option<RepairRequestId> {
        let Booking {
            entity,
            site,
            request,
            estimate,
            ..
        } = booking;
        if !estimate.installed(c) || c.connectors.callout.is_some() {
            return None;
        }
        let source = RepairRequestSource::ManualDispatch;
        let id = match (request, self.active_for_charger(entity)) {
            (Some(id), Some(r))
                if r.id == id
                    && r.matches_charger(c, site)
                    && matches!(
                        r.status,
                        RepairRequestStatus::OpenUndiscovered
                            | RepairRequestStatus::OpenDiscovered
                            | RepairRequestStatus::NeedsRetry
                    ) =>
            {
                id
            }
            (None, None) if c.current_fault.is_none() => {
                self.open(entity, c.id.clone(), site, None, now, source)
            }
            _ => return None,
        };
        self.mark_discovered(entity, now, source);
        self.get_mut(id).expect("booked request").service = Some(estimate);
        c.connectors.callout = Some(id);
        c.connectors.service = false;
        Some(id)
    }
}
