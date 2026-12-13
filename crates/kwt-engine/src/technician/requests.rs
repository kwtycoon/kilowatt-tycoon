//! Durable requests for technician repairs and elective Garage visits.

use std::collections::HashMap;

use bevy::prelude::*;

use crate::charger::{Charger, FaultType};
use crate::site::SiteId;

use super::{
    LabourRate, RepairRequestId, RepairRequestSource, RepairRequestStatus, RepairResolution,
    ServiceCall, WarrantyTier, placeholder,
};
#[derive(Event, Message, Debug, Clone)]
pub struct TechnicianDispatchEvent {
    pub request_id: RepairRequestId,
    pub charger_entity: Entity,
    pub charger_id: String,
}

/// Agreed together at dispatch, including time spent in the queue.
/// Later plan changes apply only to new incidents.
#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub struct FieldQuote<R> {
    pub rate: R,
    pub warranty: WarrantyTier,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(
    deny_unknown_fields,
    bound(deserialize = "R: serde::Deserialize<'de> + Default")
)]
pub struct RepairRequest<R = ()> {
    pub id: RepairRequestId,
    #[serde(skip, default = "placeholder")]
    pub charger_entity: Entity,
    pub charger_id: String,
    pub site_id: crate::site::SiteId,
    /// Elective service has no fault, downtime or repair reputation.
    pub fault_type: Option<FaultType>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub service: Option<ServiceCall<R>>,
    /// Regular dispatch is billed on actual time, unlike a Garage estimate.
    /// Solo saves from before coverage was quoted hold an empty field_rate.
    #[serde(default, alias = "field_rate", skip_serializing_if = "Option::is_none")]
    pub field_quote: Option<FieldQuote<R>>,
    pub occurred_at: f32,
    pub discovered_at: Option<f32>,
    pub status: RepairRequestStatus,
    pub attempt_count: u32,
    pub last_dispatch_at: Option<f32>,
    pub resolved_at: Option<f32>,
    pub resolution: Option<RepairResolution>,
    pub source: RepairRequestSource,
    pub dispatch_costs_recorded: bool,
}

impl<R> RepairRequest<R> {
    /// Bay numbers repeat across sites and a new fault can occur on the
    /// same entity. Some older companies have no occurrence timestamp.
    pub fn matches_charger<O>(&self, charger: &Charger<O>, site: SiteId) -> bool {
        self.site_id == site
            && self.charger_id == charger.id
            && self.fault_type == charger.current_fault
            && charger
                .fault_occurred_at
                .is_none_or(|at| self.occurred_at == at)
    }
}

#[derive(Resource, Debug, Default, Clone)]
pub struct RepairRequestRegistry<R: LabourRate = ()> {
    next_id: u64,
    requests: HashMap<RepairRequestId, RepairRequest<R>>,
    active_by_charger: HashMap<Entity, RepairRequestId>,
}

impl<R: LabourRate> RepairRequestRegistry<R> {
    /// Restore a request only after mapping its site-local cabinet ID to this
    /// world's entity. Billing flags, attempt counts and request IDs survive.
    pub fn restore(&mut self, request: RepairRequest<R>) {
        if request.status.is_open() {
            self.active_by_charger
                .insert(request.charger_entity, request.id);
        }
        self.next_id = self.next_id.max(request.id.0.saturating_add(1));
        self.requests.insert(request.id, request);
    }

    pub fn get(&self, id: RepairRequestId) -> Option<&RepairRequest<R>> {
        self.requests.get(&id)
    }

    pub fn get_mut(&mut self, id: RepairRequestId) -> Option<&mut RepairRequest<R>> {
        self.requests.get_mut(&id)
    }

    pub fn active_for_charger(&self, charger_entity: Entity) -> Option<&RepairRequest<R>> {
        let request_id = self.active_by_charger.get(&charger_entity)?;
        self.requests.get(request_id)
    }

    pub fn active_request_id_for_charger(&self, charger_entity: Entity) -> Option<RepairRequestId> {
        self.active_by_charger.get(&charger_entity).copied()
    }

    pub fn iter(&self) -> impl Iterator<Item = &RepairRequest<R>> {
        self.requests.values()
    }

    /// Only live work belongs in frame-by-frame checks. Keep the full
    /// history for reporting and checkpoints, even after years of play.
    pub fn active(&self) -> impl Iterator<Item = &RepairRequest<R>> {
        self.active_by_charger.values().map(|id| &self.requests[id])
    }

    /// Observe a live fault without transferring an approval, a locked
    /// hourly rate or a previous parts purchase to a different incident.
    /// If a legacy charger lacks a time, retain its first observation.
    pub fn observe_fault<O>(
        &mut self,
        entity: Entity,
        site: SiteId,
        charger: &Charger<O>,
        now: f32,
        source: RepairRequestSource,
    ) -> Option<RepairRequestId> {
        let fault = charger
            .current_fault
            .filter(FaultType::requires_technician)?;
        if let Some(request) = self.active_for_charger(entity)
            && request.matches_charger(charger, site)
        {
            return Some(request.id);
        }
        Some(self.create_or_update_for_fault(
            entity,
            charger.id.clone(),
            site,
            fault,
            charger.fault_occurred_at.unwrap_or(now),
            source,
        ))
    }

    pub fn create_or_update_for_fault(
        &mut self,
        charger_entity: Entity,
        charger_id: String,
        site_id: crate::site::SiteId,
        fault_type: FaultType,
        occurred_at: f32,
        source: RepairRequestSource,
    ) -> RepairRequestId {
        if let Some(old) = self.active_for_charger(charger_entity) {
            if old.site_id == site_id
                && old.charger_id == charger_id
                && old.fault_type == Some(fault_type)
                && old.occurred_at == occurred_at
            {
                return old.id;
            }
            self.resolve_for_charger(charger_entity, occurred_at, RepairResolution::Cancelled);
        }

        self.open(
            charger_entity,
            charger_id,
            site_id,
            Some(fault_type),
            occurred_at,
            source,
        )
    }

    pub fn open(
        &mut self,
        charger_entity: Entity,
        charger_id: String,
        site_id: crate::site::SiteId,
        fault_type: Option<FaultType>,
        occurred_at: f32,
        source: RepairRequestSource,
    ) -> RepairRequestId {
        debug_assert!(!self.active_by_charger.contains_key(&charger_entity));
        // An imported high ID must never wrap onto an existing receipt.
        while self.requests.contains_key(&RepairRequestId(self.next_id)) {
            self.next_id = self.next_id.wrapping_add(1);
        }
        let request_id = RepairRequestId(self.next_id);
        self.next_id = self.next_id.wrapping_add(1);
        let request = RepairRequest {
            id: request_id,
            charger_entity,
            charger_id,
            site_id,
            fault_type,
            service: None,
            field_quote: None,
            occurred_at,
            discovered_at: None,
            status: RepairRequestStatus::OpenUndiscovered,
            attempt_count: 0,
            last_dispatch_at: None,
            resolved_at: None,
            resolution: None,
            source,
            dispatch_costs_recorded: false,
        };
        self.requests.insert(request_id, request);
        self.active_by_charger.insert(charger_entity, request_id);
        request_id
    }

    pub fn mark_discovered(
        &mut self,
        charger_entity: Entity,
        discovered_at: f32,
        source: RepairRequestSource,
    ) -> Option<RepairRequestId> {
        let request_id = self.active_by_charger.get(&charger_entity).copied()?;
        let request = self.requests.get_mut(&request_id)?;
        if request.discovered_at.is_none() {
            request.discovered_at = Some(discovered_at);
        }
        // Detection must not erase a failed attempt. The host retries it.
        if request.status == RepairRequestStatus::OpenUndiscovered {
            request.status = RepairRequestStatus::OpenDiscovered;
        }
        request.source = source;
        Some(request_id)
    }

    pub fn queue(
        &mut self,
        request_id: RepairRequestId,
        dispatched_at: f32,
        source: RepairRequestSource,
    ) -> bool {
        let Some(request) = self.requests.get_mut(&request_id) else {
            return false;
        };
        if !request.status.is_open() {
            return false;
        }
        if matches!(
            request.status,
            RepairRequestStatus::Queued
                | RepairRequestStatus::EnRoute
                | RepairRequestStatus::WaitingAtSite
                | RepairRequestStatus::WalkingOnSite
                | RepairRequestStatus::Repairing
        ) {
            return false;
        }
        request.status = RepairRequestStatus::Queued;
        request.last_dispatch_at = Some(dispatched_at);
        request.source = source;
        true
    }

    pub fn set_status(&mut self, request_id: RepairRequestId, status: RepairRequestStatus) -> bool {
        let Some(request) = self.requests.get_mut(&request_id) else {
            return false;
        };
        // Only resolve() can close a request. It also records the outcome
        // and releases the charger from the active index.
        if !request.status.is_open() || !status.is_open() {
            return false;
        }
        request.status = status;
        true
    }

    pub fn mark_retry_needed(
        &mut self,
        request_id: RepairRequestId,
        dispatched_at: Option<f32>,
    ) -> bool {
        let Some(request) = self.requests.get_mut(&request_id) else {
            return false;
        };
        if !request.status.is_open() {
            return false;
        }
        request.attempt_count += 1;
        request.status = RepairRequestStatus::NeedsRetry;
        if let Some(at) = dispatched_at {
            request.last_dispatch_at = Some(at);
        }
        true
    }

    /// Failed visits waiting for the player to send someone again.
    pub fn awaiting_approval(&self) -> impl Iterator<Item = &RepairRequest<R>> {
        self.active()
            .filter(|r| r.status == RepairRequestStatus::NeedsRetry)
    }

    /// The player agrees to another visit after a failed one. Admit the
    /// returned dispatch as for a first visit. Nothing is charged until the
    /// work is done.
    pub fn approve_retry(&self, request_id: RepairRequestId) -> Option<TechnicianDispatchEvent> {
        let request = self.get(request_id)?;
        (request.status == RepairRequestStatus::NeedsRetry).then(|| request.dispatch())
    }

    pub fn dispatch_costs_recorded(&self, request_id: RepairRequestId) -> bool {
        self.requests
            .get(&request_id)
            .map(|request| request.dispatch_costs_recorded)
            .unwrap_or(false)
    }

    pub fn mark_dispatch_costs_recorded(&mut self, request_id: RepairRequestId) -> bool {
        let Some(request) = self.requests.get_mut(&request_id) else {
            return false;
        };
        if !request.status.is_open() || request.dispatch_costs_recorded {
            return false;
        }
        request.dispatch_costs_recorded = true;
        true
    }

    /// Normalize in-flight technician work to a re-dispatchable state at day end.
    ///
    /// We preserve the durable request and its billing history, but clear runtime-only
    /// execution states so the next day can rebuild technician work from a clean slate.
    pub fn reset_for_new_day(&mut self) {
        for request in self.requests.values_mut() {
            if !request.status.is_open() {
                continue;
            }

            request.status = match request.status {
                RepairRequestStatus::Queued
                | RepairRequestStatus::EnRoute
                | RepairRequestStatus::WaitingAtSite
                | RepairRequestStatus::WalkingOnSite
                | RepairRequestStatus::Repairing => RepairRequestStatus::OpenDiscovered,
                status => status,
            };

            if request.discovered_at.is_none() {
                request.discovered_at = request.last_dispatch_at.or(Some(request.occurred_at));
            }
        }
    }

    pub fn resolve(
        &mut self,
        request_id: RepairRequestId,
        resolved_at: f32,
        resolution: RepairResolution,
    ) -> bool {
        let Some(request) = self.requests.get_mut(&request_id) else {
            return false;
        };
        if !request.status.is_open() {
            return false;
        }
        request.resolved_at = Some(resolved_at);
        request.resolution = Some(resolution);
        request.status = match resolution {
            RepairResolution::Resolved => RepairRequestStatus::Resolved,
            RepairResolution::Cancelled => RepairRequestStatus::Cancelled,
        };
        if self.active_by_charger.get(&request.charger_entity) == Some(&request_id) {
            self.active_by_charger.remove(&request.charger_entity);
        }
        true
    }

    pub fn resolve_for_charger(
        &mut self,
        charger_entity: Entity,
        resolved_at: f32,
        resolution: RepairResolution,
    ) -> bool {
        let Some(request_id) = self.active_by_charger.get(&charger_entity).copied() else {
            return false;
        };
        self.resolve(request_id, resolved_at, resolution)
    }
}
