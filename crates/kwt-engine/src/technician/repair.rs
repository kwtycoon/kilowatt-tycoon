//! Validation and settlement for a single technician visit.
use super::*;
use crate::{
    charger::{Charger, FaultType},
    handling::ConnectorOperation,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Assignment {
    pub id: RepairRequestId,
    pub entity: Entity,
    pub site: SiteId,
}

#[derive(Debug)]
pub struct RepairOutcome {
    pub assignment: Assignment,
    pub charger_id: String,
    pub result: Attempt,
}

#[derive(Debug, PartialEq)]
pub enum Attempt {
    Repaired {
        cost: f32,
    },
    Serviced {
        cost: f32,
    },
    /// The fault is still there. Another visit waits for the player's
    /// approval, see [`RepairRequestRegistry::approve_retry`].
    Failed {
        labour: f32,
    },
}

impl<O> Charger<O> {
    /// The visit starts at the car, by freeing a trapped plug. This holds for
    /// any fault, because a jam can sit behind a hardware fault. The driver's
    /// own retry comes first.
    pub fn needs_release(&self) -> bool {
        self.current_fault.is_some_and(|fault| {
            fault.is_rescue() || (self.connectors.jammed && self.connectors.retry.is_none())
        })
    }

    pub fn customer_blocks_work(&self, phase: Option<PlugPhase>) -> bool {
        customer_blocks_phase(
            self.is_charging,
            self.needs_release(),
            self.connectors.jammed,
            self.connectors.engaged.is_some(),
            phase,
        )
    }
}

impl<R: LabourRate> RepairRequest<R> {
    /// Post the estimated labour of a return visit to `ledger`, on the terms
    /// [`FieldService::finish`] bills it, and return the price after warranty.
    /// The first visit paid for the parts. None unless a visit has failed.
    pub fn return_visit_bill(
        &self,
        ledger: &mut impl RepairLedger,
        policy: RepairPolicy,
        travel: f32,
    ) -> Option<f32> {
        let fault = self
            .fault_type
            .filter(|_| self.status == RepairRequestStatus::NeedsRetry)?;
        let quote = self.agreed_quote(policy);
        let hours = (policy.duration(fault.repair_duration_secs()) + travel) / 3600.;
        Some(labour_bill(
            ledger,
            fault.is_theft(),
            hours * quote.rate.hourly(),
            quote.warranty,
        ))
    }

    fn agreed_quote(&self, policy: RepairPolicy) -> FieldQuote<R> {
        self.field_quote.unwrap_or(FieldQuote {
            rate: R::default(),
            warranty: policy.warranty,
        })
    }
}

impl<R: LabourRate> RepairRequestRegistry<R> {
    /// Hardware reset shared by the field worker and local operator.
    /// Freeing a driver does not renew the life of the cabinet.
    pub fn complete_fault<O>(&mut self, id: Entity, c: &mut Charger<O>, now: f32, recovery: f32) {
        let downtime = now - c.fault_occurred_at.unwrap_or(now);
        c.recover_reliability_fast_fix(downtime, recovery);
        if let Some(fault) = c.current_fault.take() {
            c.repair_connector(fault);
            if !fault.is_rescue() {
                c.operating_hours = 0.;
            }
        }
        c.fault_discovered = false;
        c.recovery = Default::default();
        c.fault_occurred_at = None;
        c.fault_detected_at = None;
        c.fault_is_detected = true;
        self.resolve_for_charger(id, now, RepairResolution::Resolved);
    }

    /// A booked job or rescue can be served off screen by a pedestrian
    /// host. Finish any active work that would otherwise block it.
    pub(super) fn reachable(
        &self,
        tech: &TechnicianState,
        viewed: Option<SiteId>,
        on_foot: bool,
    ) -> bool {
        (tech.active_site_id().is_some() && tech.active_site_id() == viewed)
            || (on_foot
                && (tech.active_request_id().is_some_and(|id| self.priority(id))
                    || tech
                        .dispatch_queue
                        .iter()
                        .any(|q| self.priority(q.request_id))))
    }
}

impl<O: Send + Sync + 'static, R: LabourRate> FieldService<'_, '_, O, R> {
    fn validate(&self) -> Result<Assignment, Option<RepairResolution>> {
        let id = self.tech.active_request_id().ok_or(None)?;
        let entity = self.tech.active_charger().ok_or(None)?;
        let site = self.tech.destination_site_id().ok_or(None)?;
        let request = self.registry.get(id).ok_or(None)?;
        if !request.status.is_open() || request.charger_entity != entity || request.site_id != site
        {
            return Err(None);
        }
        let (unit, owner) = self
            .units
            .get(entity)
            .map_err(|_| Some(RepairResolution::Cancelled))?;
        if owner.site_id != site {
            return Err(None);
        }
        if request.job(unit, site).is_none() {
            return Err(Some(
                if unit.current_fault.is_none() && request.service.is_none() {
                    RepairResolution::Resolved
                } else {
                    RepairResolution::Cancelled
                },
            ));
        }
        Ok(Assignment { id, entity, site })
    }

    /// Recheck identity at travel and repair time. A stale worker cannot
    /// cancel or resolve the replacement request at the same cabinet.
    pub(super) fn active(
        &mut self,
        sites: &impl ServiceSites,
        ledger: &mut impl RepairLedger,
        now: f32,
    ) -> Option<Assignment> {
        match self.validate() {
            Ok(a) => Some(a),
            Err(resolution) => {
                if let (Some(id), Some(resolution)) = (self.tech.active_request_id(), resolution) {
                    self.registry.resolve(id, now, resolution);
                }
                self.restart(sites, ledger, now);
                None
            }
        }
    }

    pub(super) fn restart(
        &mut self,
        sites: &impl ServiceSites,
        ledger: &mut impl RepairLedger,
        now: f32,
    ) {
        self.tech.set_idle();
        self.registry
            .start_next(&mut self.tech, &mut self.units, sites, ledger, now);
    }

    /// Charge for actual work on every attempt. Signed estimates and
    /// connector releases are guaranteed, and never consume a failure draw.
    pub(super) fn finish(
        &mut self,
        a: Assignment,
        ledger: &mut impl RepairLedger,
        policy: RepairPolicy,
        now: f32,
        roll: impl FnOnce() -> f32,
    ) -> RepairOutcome {
        let (mut c, _) = self.units.get_mut(a.entity).expect("validated charger");
        let request = self.registry.get_mut(a.id).expect("validated request");
        let base = self.tech.calculate_job_cost();

        let quote = request.agreed_quote(policy);
        let labour = base * quote.rate.multiplier();
        let releasing = c.current_fault.is_some_and(FaultType::is_rescue);
        let cost = if let Some(service) = &mut request.service {
            let paid = service.finish(&mut c, ledger, base, request.dispatch_costs_recorded);
            request.dispatch_costs_recorded = true;
            paid
        } else {
            let paid = labour_bill(
                ledger,
                c.current_fault.is_some_and(FaultType::is_theft),
                labour,
                quote.warranty,
            );
            c.total_repair_opex += paid;
            paid
        };
        let result = if request.service.is_none() && !releasing && roll() < policy.failure_chance {
            self.registry.mark_retry_needed(a.id, Some(now));
            self.tech.clear_active_request();
            Attempt::Failed { labour }
        } else if c.current_fault.is_none() {
            self.registry.resolve(a.id, now, RepairResolution::Resolved);
            Attempt::Serviced { cost }
        } else {
            self.registry
                .complete_fault(a.entity, &mut c, now, policy.recovery);
            Attempt::Repaired { cost }
        };
        self.tech.complete_job_at(a.site);
        RepairOutcome {
            assignment: a,
            charger_id: c.id.clone(),
            result,
        }
    }
}

/// A connector may move during the visit. Recheck the physical handoff on
/// every tick, including the identity of the driver requesting a rescue.
pub(super) fn accessible<O>(
    a: Assignment,
    c: &Charger<O>,
    op: Option<(Entity, &ConnectorOperation)>,
    contact: Option<&ServiceContact>,
) -> bool {
    if c.connectors.service || c.customer_blocks_work(op.map(|(_, op)| op.phase)) {
        return false;
    }
    if c.needs_release()
        && let (Some((driver, _)), Some(contact)) = (op, contact)
    {
        return contact.permits(a.site, a.entity, driver, true);
    }
    true
}
