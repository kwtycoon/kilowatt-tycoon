//! Travel, access checks, billable work and routing to the next job.
use super::*;
use crate::{charger::Charger, grid::SiteGrid, handling::ConnectorOperation};
use bevy::ecs::system::SystemParam;

/// Both intervals come from one host tick. Hands-on work may run more
/// slowly than the site clock for a physical rescue or commissioned visit.
#[derive(Debug, Clone, Copy)]
pub struct ServiceTick {
    pub now: f32,
    pub seconds: f32,
    pub hands_on_seconds: f32,
}

#[derive(SystemParam)]
pub struct ServiceAccess<'w, 's> {
    positions: Query<'w, 's, &'static Transform>,
    global: Query<'w, 's, &'static GlobalTransform>,
    operations: Query<'w, 's, (Entity, &'static ConnectorOperation)>,
    approach: Option<Res<'w, TechnicianApproach>>,
    contact: Option<Res<'w, ServiceContact>>,
}

#[derive(Clone, Copy, Debug)]
pub struct WalkToJob {
    pub entity: Entity,
    pub site: SiteId,
    pub root: Entity,
    pub entry: (i32, i32),
    pub bay: (i32, i32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NextStop {
    Charger { entity: Entity, bay: (i32, i32) },
    Exit((i32, i32)),
    Offscreen,
}

impl ServiceAccess<'_, '_> {
    pub fn on_foot(&self) -> bool {
        self.approach.is_some()
    }

    fn bay<O>(
        &self,
        site: &ServiceSite,
        entity: Entity,
        c: &Charger<O>,
        chain: bool,
    ) -> Option<(i32, i32)> {
        let pad = if let Some(p) = c.grid_position {
            p
        } else {
            let world = if chain {
                self.global.get(entity).ok()?.translation()
            } else {
                self.positions.get(entity).ok()?.translation
            };
            SiteGrid::world_to_grid(world.truncate() - site.offset)
        };
        Some(
            site.grid
                .get_tile(pad.0, pad.1)
                .and_then(|t| t.linked_parking_bay)
                .unwrap_or(pad),
        )
    }
}

impl<O: Send + Sync + 'static, R: LabourRate> FieldService<'_, '_, O, R> {
    pub fn visible(&self, viewed: Option<SiteId>, access: &ServiceAccess) -> bool {
        !matches!(self.tech.status(), TechStatus::Idle | TechStatus::EnRoute)
            && self
                .registry
                .reachable(&self.tech, viewed, access.on_foot())
    }

    fn start_walking(&mut self) {
        if self.tech.begin_walking_on_site()
            && let Some(id) = self.tech.active_request_id()
        {
            self.registry
                .set_status(id, RepairRequestStatus::WalkingOnSite);
        }
    }

    fn destination<'a>(
        &self,
        sites: impl FnOnce(SiteId) -> Option<ServiceSite<'a>>,
        access: &ServiceAccess,
    ) -> Option<WalkToJob> {
        let entity = self.tech.active_charger()?;
        let site = self.tech.destination_site_id()?;
        let location = sites(site)?;
        let (c, owner) = self.units.get(entity).ok()?;
        if owner.site_id != site {
            return None;
        }
        Some(WalkToJob {
            entity,
            site,
            root: location.root?,
            entry: location.grid.entry_pos,
            bay: access.bay(&location, entity, c, false)?,
        })
    }

    pub fn resume<'a>(
        &mut self,
        sites: impl FnOnce(SiteId) -> Option<ServiceSite<'a>>,
        access: &ServiceAccess,
    ) -> Option<WalkToJob> {
        if self.tech.status() == TechStatus::WaitingAtSite {
            self.start_walking();
        }
        self.destination(sites, access)
    }

    pub fn travel(
        &mut self,
        sites: &impl ServiceSites,
        ledger: &mut impl RepairLedger,
        access: &ServiceAccess,
        tick: ServiceTick,
    ) -> Option<WalkToJob> {
        if self.tech.status() != TechStatus::EnRoute {
            return None;
        }
        let a = self.active(sites, ledger, tick.now)?;
        if self.tech.tick_travel(tick.seconds)? > 0. {
            return None;
        }
        if sites.site(a.site).is_some()
            && !self
                .registry
                .reachable(&self.tech, sites.viewed(), access.on_foot())
        {
            self.tech.complete_job_at(a.site);
            self.tech.begin_waiting_at_site();
            self.registry
                .set_status(a.id, RepairRequestStatus::WaitingAtSite);
            return None;
        }
        let Some(dest) = self.destination(|id| sites.site(id), access) else {
            self.registry
                .set_status(a.id, RepairRequestStatus::NeedsRetry);
            self.restart(sites, ledger, tick.now);
            return None;
        };
        self.start_walking();
        Some(dest)
    }

    /// The host proves the worker's physical arrival. Billing cannot
    /// advance through a blocked approach, a service hold or live handling.
    pub fn repair(
        &mut self,
        sites: &impl ServiceSites,
        ledger: &mut impl RepairLedger,
        access: &ServiceAccess,
        tick: ServiceTick,
        ready: impl FnOnce(Assignment) -> bool,
        roll: impl FnOnce() -> f32,
    ) -> Option<(RepairOutcome, NextStop)> {
        if self.tech.status() != TechStatus::Repairing {
            return None;
        }
        let a = self.active(sites, ledger, tick.now)?;
        if access.approach.as_ref().and_then(|a| a.0) == Some(a.entity)
            || !self
                .registry
                .reachable(&self.tech, sites.viewed(), access.on_foot())
            || !ready(a)
        {
            return None;
        }
        let (c, _) = self.units.get(a.entity).ok()?;
        let op = access
            .operations
            .iter()
            .find(|(_, op)| op.charger == a.entity);
        if !super::repair::accessible(a, c, op, access.contact.as_deref()) {
            return None;
        }
        let seconds = if self.registry.priority(a.id) {
            tick.hands_on_seconds
        } else {
            tick.seconds
        };
        if self.tech.tick_repair(seconds)? > 0. {
            return None;
        }
        let outcome = self.finish(a, ledger, sites.policy(a.site), tick.now, roll);
        let next = self
            .chain(sites, ledger, access, a.site)
            .unwrap_or_else(|| {
                self.tech.begin_leaving_site(a.site);
                if sites.viewed() == Some(a.site) {
                    NextStop::Exit(sites.site(a.site).map_or((15, 11), |s| s.grid.exit_pos))
                } else {
                    NextStop::Offscreen
                }
            });
        Some((outcome, next))
    }

    /// An older trapped driver at another site outranks a local job.
    /// Leave the next request queued until both its identity and route check out.
    fn chain(
        &mut self,
        sites: &impl ServiceSites,
        ledger: &mut impl RepairLedger,
        access: &ServiceAccess,
        site: SiteId,
    ) -> Option<NextStop> {
        let i = match self.registry.rescue(&self.tech) {
            Some(i) => (self.tech.dispatch_queue[i].site_id == site).then_some(i)?,
            None => self.tech.find_same_site_dispatch_index(site)?,
        };
        let q = &self.tech.dispatch_queue[i];
        let (mut c, owner) = self.units.get_mut(q.charger_entity).ok()?;
        let job = self.registry.queued_job(q, &c, owner.site_id)?;
        let bay = access.bay(&sites.site(site)?, q.charger_entity, &c, true)?;
        let walking = sites.viewed() == Some(site) || (access.on_foot() && job.priority());
        let status = if walking {
            RepairRequestStatus::WalkingOnSite
        } else {
            RepairRequestStatus::WaitingAtSite
        };
        if !self.registry.set_status(q.request_id, status) {
            return None;
        }
        let q = self.tech.dispatch_queue.remove(i)?;
        let seconds = self
            .registry
            .start(q.request_id, job, &mut c, sites.policy(site), ledger);
        if walking {
            self.tech
                .set_same_site_job(q.request_id, q.charger_entity, site, seconds);
            Some(NextStop::Charger {
                entity: q.charger_entity,
                bay,
            })
        } else {
            self.tech
                .set_waiting_at_site_job(q.request_id, q.charger_entity, site, seconds);
            Some(NextStop::Offscreen)
        }
    }
}
