//! A signed Garage estimate goes onto the ordinary technician's queue.
//! Identity and the price ceiling follow the request, even across closing.
//! Only the worker finishing the job may change the hardware or post charges.
use super::*;
use crate::{
    components::{MODULES, PowerRack},
    resources::{PlayerProfile, RepairRequest, RepairRequestStatus, TechnicianRate},
};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ServiceCall {
    pub task: ServiceTask,
    pub head: usize,
    pub swivel: bool,
    pub replace_filter: bool,
    modules: [bool; MODULES],
    lead_revisions: [u32; 2],
    module_revisions: [u32; MODULES],
    filter_revision: u32,
    pad: Option<(i32, i32)>,
    model: ChargerType,
    kw: f32,
    pub parts: f32,
    pub warranty: WarrantyTier,
    #[serde(default)]
    pub rate: TechnicianRate,
    pub travel: f32,
    pub work_seconds: f32,
    pub paid: Option<f32>,
    /// Lock the labour minimum at booking. Earlier signed estimates had no minimum.
    #[serde(default)]
    pub minimum_work_minutes: u16,
}

impl ServiceCall {
    fn quote(
        c: &Charger,
        w: &Work,
        site: &SiteState,
        profile: &PlayerProfile,
        travel: f32,
        rate: TechnicianRate,
    ) -> Self {
        let task = w.power.task;
        let head = w.quote.target;
        let swivel = task == ServiceTask::Cable && w.stock[head] && !w.guides[head];
        let replace_filter =
            task == ServiceTask::Filter && c.rack.filter.embedded >= PowerRack::FILTER_SERVICE;
        let modules = std::array::from_fn(|i| {
            task == ServiceTask::Power && i < w.power.spec.count && c.rack.modules[i].worn()
        });
        let (parts, seconds) = match task {
            ServiceTask::Cable => (
                w.quote.net + if swivel { GUIDE_PRICE } else { 0. },
                w.quote
                    .fault
                    .unwrap_or(FaultType::CableDamage)
                    .repair_duration_secs(),
            ),
            ServiceTask::Power => {
                let count = modules.iter().filter(|&&worn| worn).count() as f32;
                (count * w.power.spec.module_price(), 900. + 300. * count)
            }
            ServiceTask::Filter => (
                if replace_filter {
                    w.power.spec.filter_price()
                } else {
                    0.
                },
                600.,
            ),
        };
        Self {
            task,
            head,
            swivel,
            replace_filter,
            modules,
            lead_revisions: c.connectors.revision,
            module_revisions: c.rack.modules.map(|m| m.revision),
            filter_revision: c.rack.filter.revision,
            model: c.charger_type,
            pad: c.grid_position,
            kw: c.rated_power_kw,
            parts,
            warranty: w.quote.warranty,
            travel,
            rate,
            work_seconds: technician::work_duration(seconds, Some(site), profile),
            paid: None,
            minimum_work_minutes: if task == ServiceTask::Filter { 30 } else { 0 },
        }
    }

    pub fn replacements(self) -> usize {
        self.modules.iter().filter(|&&swap| swap).count()
    }

    /// The meter includes travel. Only the work at the bay has a minimum,
    /// and a shorter shared trip still reduces the bill.
    fn billable_labour(self, metered: f32) -> f32 {
        if self.minimum_work_minutes == 0 {
            return metered;
        }
        let work = self.work_seconds / 3600. * self.rate.hourly();
        let minimum = f32::from(self.minimum_work_minutes) / 60. * self.rate.hourly();
        let travel = (metered - work).max(0.);
        travel + work.max(minimum)
    }

    fn gross_labour(self) -> f32 {
        self.billable_labour((self.travel + self.work_seconds) / 3600. * self.rate.hourly())
    }

    pub fn travel_cost(self) -> f32 {
        self.travel / 3600. * self.rate.hourly() * self.warranty.labor_cost_multiplier()
    }

    pub fn labour(self) -> f32 {
        self.gross_labour() * self.warranty.labor_cost_multiplier()
    }

    pub fn total(self) -> f32 {
        self.parts + self.labour()
    }

    pub(crate) fn matches(self, r: &RepairRequest, c: &Charger, site: SiteId) -> bool {
        r.status.is_open()
            && r.site_id == site
            && r.charger_id == c.id
            && c.connectors.callout == Some(r.id)
            && eligible(c)
            && !c.connectors.service
            && r.fault_type == c.current_fault
            && (r.fault_type.is_none()
                || (self.task == ServiceTask::Cable
                    && Some(r.occurred_at) == c.fault_occurred_at
                    && self.head == c.service_head()))
            && self.head < c.lead_count()
            && self.model == c.charger_type
            && self.pad == c.grid_position
            && self.kw == c.rated_power_kw
            && self.lead_revisions == c.connectors.revision
            && self.module_revisions == c.rack.modules.map(|m| m.revision)
            && self.filter_revision == c.rack.filter.revision
            && self.paid.is_none()
            && self.total().is_finite()
            && self.parts >= 0.
            && self.work_seconds > 0.
            && self.travel >= 0.
    }

    /// Apply only the approved scope to the *live* installation. A real
    /// cable fault gets its one replacement from CompletedRepairs::finish.
    pub(crate) fn finish(
        &mut self,
        c: &mut Charger,
        game: &mut GameState,
        labour: f32,
        prepaid: bool,
    ) -> f32 {
        let mut extra = self.parts;
        match self.task {
            ServiceTask::Cable => {
                if let Some(fault) = c.current_fault {
                    if !prepaid {
                        extra -= technician::parts_bill(
                            game,
                            fault,
                            c.cable_replacement_cost(),
                            self.warranty,
                        );
                    }
                } else {
                    c.fit_new_lead(self.head);
                }
                c.connectors.reinforced_guide[self.head] |= self.swivel;
            }
            ServiceTask::Power => {
                for (m, swap) in c.rack.modules.iter_mut().zip(self.modules) {
                    if swap {
                        let revision = m.revision.saturating_add(1);
                        *m = default();
                        m.revision = revision;
                    }
                }
            }
            ServiceTask::Filter if self.replace_filter => {
                let revision = c.rack.filter.revision.saturating_add(1);
                c.rack.filter = default();
                c.rack.filter.revision = revision;
            }
            ServiceTask::Filter => c.rack.filter.sweep(),
        }
        // Reset cool tripped drawers at commissioning. Wear, deliberate
        // standby and unaffected parts survive a cable or filter visit.
        let count = c.rack_spec().count;
        for m in &mut c.rack.modules[..count] {
            if m.tripped && m.heat <= 0.8 {
                m.tripped = false;
            }
            if self.task == ServiceTask::Power {
                m.isolated = false;
            }
        }
        if extra > 0. {
            game.add_repair_parts(extra);
        }
        // A shared trip can lower the agreed maximum. The host's
        // location and other assignments never affect this bill.
        let gross = self
            .billable_labour(labour * self.rate.multiplier())
            .min(self.gross_labour());
        let theft = c.current_fault == Some(FaultType::CableTheft);
        let cost = self.parts + technician::labour_bill(game, theft, gross, self.warranty);
        c.total_repair_opex += cost;
        self.paid = Some(cost);
        c.connectors.callout = None;
        cost
    }
}

impl Desk<'_, '_> {
    pub fn request(&self, id: RepairRequestId) -> Option<&RepairRequest> {
        self.registry.get(id)
    }

    pub fn estimate(&self, order: &Order, profile: &PlayerProfile) -> Option<ServiceCall> {
        let site = self.sites.get_site(order.site)?;
        let (_, c, _) = self.units.get(order.unit).ok()?;
        let origin = self
            .tech
            .dispatch_queue
            .back()
            .map(|q| q.site_id)
            .or_else(|| self.tech.active_site_id())
            .or(self.tech.current_site_id);
        let travel = technician::travel_seconds(origin, order.site, &self.sites);
        let rate = TechnicianRate::quote(
            c,
            profile.character,
            self.hero.guards(order.site, order.unit),
        );
        Some(ServiceCall::quote(
            c,
            &order.work,
            site,
            profile,
            travel,
            rate,
        ))
    }

    /// Don't promise the same cash to two jobs before either bill posts.
    /// A quote alone never reserves funds or touches the company ledger.
    pub fn can_cover(&self, estimate: ServiceCall) -> bool {
        let committed: f32 = self
            .registry
            .iter()
            .filter(|r| r.status.is_open())
            .filter_map(|r| r.service)
            .map(ServiceCall::total)
            .sum();
        self.game.cash >= committed + estimate.total()
    }

    pub fn hire(
        &mut self,
        order: &mut Order,
        profile: &PlayerProfile,
        estimate: ServiceCall,
    ) -> Result<RepairRequestId, &'static str> {
        let id = order.unit;
        if order.closed
            || order.work.tech
            || order.work.elapsed != 0.
            || order.work.opened
            || !order.work.can_cancel()
            || !self.clock.in_service()
            || self.clock.day_ending
            || !self.current(order)
        {
            return Err("Reopen Garage for a fresh quote.");
        }
        let occupied = self.busy(id);
        if self.tech.is_charger_queued(id) {
            return Err("This bay already has a technician.");
        }
        if self.estimate(order, profile) != Some(estimate) {
            return Err("The estimate changed. Review the new price.");
        }
        if !self.can_cover(estimate) {
            return Err("Short on cash. Do the work yourself to save labour.");
        }
        let (_, mut c, _) = self.units.get_mut(id).map_err(|_| "Charger removed.")?;
        let now = self.clock.total_game_time;
        let source = RepairRequestSource::ManualDispatch;
        let request = match order.work.quote.request {
            Some(req)
                if self.registry.get(req).is_some_and(|r| {
                    matches!(
                        r.status,
                        RepairRequestStatus::OpenUndiscovered
                            | RepairRequestStatus::OpenDiscovered
                            | RepairRequestStatus::NeedsRetry
                    )
                }) =>
            {
                req
            }
            Some(_) => return Err("This ticket already has a crew."),
            None => self
                .registry
                .open(id, c.id.clone(), order.site, None, now, source),
        };
        self.registry.mark_discovered(id, now, source);
        if occupied {
            // Hold the next opening without tying up the only technician.
            // Recovery admits this request once the whole visit has cleared.
            self.registry
                .set_status(request, RepairRequestStatus::WaitingForBay);
        } else {
            // Both resources are borrowed exclusively and checked above.
            let queued = self.registry.queue(request, now, source);
            let booked = self
                .tech
                .queue_dispatch(request, id, c.id.clone(), order.site);
            debug_assert!(queued && booked);
        }
        self.registry
            .get_mut(request)
            .expect("booked request")
            .service = Some(estimate);
        self.game.record_dispatch();
        c.connectors.callout = Some(request);
        c.connectors.service = false;
        order.closed = true;
        order.work.status = Status::Cancelled;
        Ok(request)
    }
}
