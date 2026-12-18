//! A cart run is separate from the operator's walk to a breaker. Keep the
//! real work order, locks, cleared bay, paid parts and clock throughout.
use super::*;
use crate::live::cart::{Haul, Stop};
use kilowatt_tycoon::resources::{CartStop, PartsCart, Spare};

pub(super) struct Delivery {
    pub stock: PartsCart,
    pub parked: Stop,
    pub dock: Stop,
    pub locker: Stop,
    pub run: Option<Haul>,
}

impl Session {
    pub(in crate::live) fn docked(&self) -> bool {
        self.work().tech || self.delivery.stock.stop == self.delivery.dock.address
    }

    pub(in crate::live) fn repair_tray(&self) -> Option<(Transform, usize)> {
        // Parking doesn't open the cases. Set out the repair tray while
        // the operator is at the rear test hatch (or opens the unit live).
        let w = self.work();
        (self.docked() && (w.tech || w.verified || w.door || w.skipped_check() || w.serviced()))
            .then_some((self.delivery.dock.cart, self.model))
    }

    pub(in crate::live) fn transfer(&self) -> Option<crate::live::cart::Transfer> {
        self.delivery.run.as_ref().and_then(Haul::transfer)
    }

    pub(in crate::live) fn pushing_cart(&self) -> bool {
        self.delivery.run.as_ref().is_some_and(Haul::pushing)
    }

    pub(in crate::live) fn parking(&self) -> Option<f32> {
        self.delivery.run.as_ref()?.parking_at_bay()
    }

    pub(super) fn placing(&self) -> bool {
        !self.briefing
            && !self.docked()
            && self.delivery.run.is_none()
            && !self.packing()
            && !self.work().complete()
            && !self.work().recovery
    }

    pub(super) fn missing(&self, w: &Work, action: Action) -> Option<Spare> {
        w.spare_for(action)
            .filter(|&part| !w.tech && !self.delivery.stock.has(part))
    }

    pub(super) fn shortage(&self, part: Spare) -> &'static str {
        if !self.work().door {
            return part.missing();
        }
        match part {
            Spare::Cable => "No cable. Refit loose parts and latch the door to restock.",
            Spare::Module => "No module. Stow the drawer and latch the door to restock.",
            Spare::Filter => "No filter. Stow the tray and latch the door to restock.",
            Spare::Kit => part.missing(),
        }
    }

    pub(super) fn short_cable(&self) -> bool {
        let w = self.work();
        !w.tech
            && w.power.task == ServiceTask::Cable
            && !w.slots[w.quote.target].purchased
            && !self.delivery.stock.has(Spare::Cable)
    }

    /// A cable ticket needs a replacement. A module can still be reset
    /// and a filter can still be cleaned when the matching bin is empty.
    pub(super) fn empty_at_bay(&self) -> bool {
        self.docked() && self.short_cable() && self.can_restock() && self.detail.is_none()
    }

    pub(super) fn can_restock(&self) -> bool {
        let w = self.work();
        !self.briefing
            && !w.tech
            && !self.delivery.stock.full()
            && !self.travelling()
            && !self.packing()
            && !self.paused
            && !self.wide
            && !w.recovery
            && !w.recheck
            && w.enclosed()
            && w.location == Location::Bay
            && w.status == Status::Working
            && w.remaining <= 0.
            && self.tool.is_none()
    }

    pub(super) fn dispatch_cart(&mut self, destination: Stop) {
        let mut floor = self.floor.clone();
        if self.work().barriers {
            floor.barricade(self.barriers(), panel::barrier_half_size(self.berth));
        }
        let pickup = self.delivery.parked;
        if floor
            .path(self.worker_pose.translation.xz(), pickup.feet)
            .is_none()
            || floor.path(pickup.feet, destination.feet).is_none()
        {
            self.note("Path blocked. Clear the route to the cart.");
            return;
        }
        self.delivery.run = Some(Haul::new(pickup, destination, self.delivery.stock));
        self.approach = None;
        self.note = None;
        self.order.work.walking = Some(Location::Bay);
        self.frame();
    }

    pub(super) fn move_cart(&mut self, dt: f32, input: &Input, desk: &mut Desk) {
        let gate = self
            .work()
            .barriers
            .then(|| (self.barriers(), panel::barrier_half_size(self.berth)));
        let Some(run) = self.delivery.run.as_mut() else {
            return;
        };
        let Some(site) = desk.sites.get_site_mut(self.order.site) else {
            return;
        };
        let done = run.advance(
            dt,
            host::walk::TravelView::Garage,
            &mut self.worker_pose,
            &mut site.parts_cart,
            &self.floor,
            |open| {
                if let Some((pose, size)) = gate {
                    open.barricade(pose, size);
                }
                open.traffic(&input.traffic, &desk.drivers.as_readonly(), &input.handling);
            },
        );
        self.delivery.stock = site.parts_cart;
        if done {
            self.delivery.parked = run.to;
            self.delivery.run = None;
            if self.delivery.stock.stop == CartStop::Locker {
                self.frame();
                self.order.work.walking = None;
                self.feedback = Some(Click::Detent);
                if self.leaving() {
                    self.dispatch_cart(self.delivery.dock);
                }
            } else {
                self.arrive(Location::Bay);
                self.feedback = Some(Click::Detent);
            }
        }
    }
}
