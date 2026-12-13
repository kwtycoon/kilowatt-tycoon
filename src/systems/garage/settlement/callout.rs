//! A signed Garage estimate goes onto the ordinary technician's queue.
//! Identity and the price ceiling follow the request, even across closing.
//! Only the worker finishing the job may change the hardware or post charges.
use super::*;
use crate::resources::{PlayerProfile, RepairRequest, TechnicianRate};
use kwt_engine::technician::{Booking, Estimate};
pub type ServiceCall = kwt_engine::technician::ServiceCall<TechnicianRate>;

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
        let work = &order.work;
        let head = work.quote.target;
        Some(ServiceCall::quote(
            c,
            Estimate {
                task: work.power.task,
                head,
                add_guide: work.stock[head] && !work.guides[head],
                guide_price: GUIDE_PRICE,
                cable_parts: work.quote.net,
                warranty: work.quote.warranty,
                rate,
                travel,
            },
            |seconds| technician::work_duration(seconds, Some(site), profile),
        ))
    }

    /// Don't promise the same cash to two jobs before either bill posts.
    /// A quote alone never reserves funds or touches the company ledger.
    pub fn can_cover(&self, estimate: ServiceCall) -> bool {
        self.game.cash >= self.registry.committed_cost() + estimate.total()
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
        let request = self
            .registry
            .book(
                &mut self.tech,
                &mut c,
                Booking {
                    entity: id,
                    site: order.site,
                    request: order.work.quote.request,
                    estimate,
                    occupied,
                },
                self.clock.total_game_time,
            )
            .ok_or("This ticket already has a crew.")?;
        self.game.record_dispatch();
        order.closed = true;
        order.work.status = Status::Cancelled;
        Ok(request)
    }
}
