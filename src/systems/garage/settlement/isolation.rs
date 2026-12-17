//! Interlocks belong to the physical equipment. A bookings flag, an old
//! verification result or a change in the repair registry cannot release one.
use super::*;
use crate::resources::CharacterKind;

#[derive(Clone, Copy)]
pub(super) enum Worker {
    Operator(Option<CharacterKind>),
    Technician,
}

impl Worker {
    pub(super) fn new(tech: bool, operator: Option<CharacterKind>) -> Self {
        if tech {
            Self::Technician
        } else {
            Self::Operator(operator)
        }
    }
}

impl Charger {
    /// Stop the present interval immediately, including any service load.
    /// The ordinary billing system settles the interrupted customer once.
    pub(super) fn isolate(&mut self) -> bool {
        self.isolated = true;
        self.is_disabled = true;
        self.current_power_kw = 0.;
        self.allocated_power_kw = 0.;
        self.requested_power_kw = 0.;
        self.flow = default();
        self.pulse = default();
        let first = self.is_charging && !self.connectors.interrupted;
        self.connectors.interrupted |= self.is_charging;
        first
    }
}

impl Desk<'_, '_> {
    pub(super) fn owns_lock(&self, order: &Order) -> bool {
        match order.worker {
            Worker::Technician => order.work.tech && self.tech.manual == Some(order.unit),
            Worker::Operator(owner) => {
                !order.work.tech
                    && (!order.work.off && !order.work.recovery || owner == self.morning.operator())
            }
        }
    }

    /// Reject a re-numbered breaker even when the old entity is still
    /// present. Adding an occupant to an isolated row changes its boundary.
    pub(super) fn same_directory(&self, order: &Order) -> bool {
        // Unchanged identities and keys imply the same sort order. Compare
        // in place rather than allocating and sorting a second board per frame.
        let Some(site) = self.sites.get_site(order.site) else {
            return false;
        };
        let n = self
            .units
            .iter()
            .filter(|(_, c, b)| b.site_id == order.site && c.grid_position.is_some())
            .count();
        let slots = site
            .grid
            .iter_tiles()
            .filter(|(_, tile)| tile.content.is_parking())
            .count();
        let board = order.work.board;
        n == order.board.len()
            && board == Board::new(slots, n, board.ticket)
            && order.board.iter().all(|(id, cabinet)| {
                self.units
                    .get(*id)
                    .is_ok_and(|(_, c, b)| b.site_id == order.site && cabinet.matches(c))
            })
    }

    /// The qualified worker's one check includes an attempted restart, a
    /// check for residual output and an independent feed check at the bay.
    /// Solar/storage are always upstream. A loaded or restarting cabinet
    /// fails even when the selected isolator appears to be open.
    pub(super) fn verify_point(&self, order: &Order) -> bool {
        self.units.get(order.unit).is_ok_and(|(_, c, _)| {
            c.isolated
                && !c.can_book()
                && !c.can_deliver_power()
                && !c.is_charging
                && c.current_power_kw == 0.
                && c.allocated_power_kw == 0.
                && c.flow.input_kva == 0.
                && c.flow.input_kw == 0.
                && c.flow.output_kw == 0.
                && c.flow.slot_kw.iter().all(|&kw| kw == 0.)
                && c.pulse.seconds_left == 0.
                && c.pulse.output_kw == 0.
        })
    }

    /// A superseding ticket may strand the original crew mid-gesture. Stop
    /// the repair, leave all affected circuits out, and retain the owner.
    pub(super) fn hold_for_owner(&mut self, order: &mut Order) {
        let w = &mut order.work;
        if !w.recovery {
            w.recovery = true;
            if w.voltage.take().is_some() {
                w.last = None;
                w.remaining = 0.;
            }
            w.recheck = false;
            w.verified = false;
            w.test = Test::Pending;
            w.status = Status::Working;
            w.facts = "Ticket changed. Only the original worker can release this lock.";
            order.can_park = false;
        }
        if w.off {
            // Use the original pads, never newly sorted bay positions. A
            // different installation here stays closed after the release.
            for (_, mut c, owner) in &mut self.units {
                if owner.site_id == order.site
                    && w.board.range(w.circuit).is_some_and(|mut range| {
                        range.any(|i| order.board[i].1.pad == c.grid_position)
                    })
                {
                    w.interrupted += usize::from(c.isolate());
                }
            }
        }
    }

    /// Only reversible actions on the original switch are available. Do
    /// not post parts, clear a new fault, refit a different unit or bill
    /// anyone twice. This also works after removal of the ticketed unit.
    pub(super) fn recover(
        &mut self,
        order: &mut Order,
        action: Action,
    ) -> Result<(), &'static str> {
        if !self.owns_lock(order)
            || !self.clock.in_service()
            || self.sites.viewed_site_id != Some(order.site)
        {
            return Err("Wait for the original lock owner at this site.");
        }
        if order.work.recovery_step() != Some(action) {
            return Err("Finish the safety handback before starting another job.");
        }
        if matches!(action, Action::Tag | Action::Lock | Action::Switch)
            && self.units.contains(order.unit)
            && self.busy(order.unit)
        {
            return Err("Clear the work bay before restoring power.");
        }
        let previous = order.work.circuit;
        order.work.act(action, 0., || {
            unreachable!("recovery cannot expose a live part")
        })?;
        if action == Action::Switch {
            self.restore_outages(order);
            for (id, mut c, owner) in &mut self.units {
                if owner.site_id == order.site
                    && c.isolated
                    && order
                        .work
                        .board
                        .range(previous)
                        .is_some_and(|mut r| r.any(|i| order.board[i].1.pad == c.grid_position))
                {
                    c.isolated = false;
                    // No service transfer to a newly installed unit.
                    if id != order.unit || !order.cabinet.matches(&c) {
                        c.is_disabled = true;
                    }
                }
            }
            // A trip at the work bay can coexist with a lock on a wrong
            // branch. Releasing the latter leaves the former open until the
            // owner operates the local disconnect as a separate action.
            if order.work.off {
                self.hold_for_owner(order);
            }
        } else if action == Action::Cancel {
            self.end_stale(order);
        }
        Ok(())
    }
}
