//! Bridge to the same repair registry, warranty, technician, charger,
//! reputation and financial ledger as dispatched repairs.
use super::*;
use crate::{
    components::{BelongsToSite, ChargerType, ConnectorOperation, Driver, SeveredCable},
    resources::{
        GameClock, HeroAssignment, MultiSiteManager, RepairRequestRegistry, RepairRequestSource,
        RepairResolution, SiteId, TechnicianState,
    },
    systems::{CompletedRepairs, technician},
};
use bevy::{ecs::system::SystemParam, prelude::*};
mod callout;
pub use callout::ServiceCall;
mod clearance;
pub use clearance::{BayStatus, Clearance};
mod isolation;
use isolation::Worker;
mod overnight;
pub(crate) use overnight::HeldWork;
pub use overnight::MorningWork;

/// Owns input until all active work has been handed back.
#[derive(Component)]
pub struct OnSite;

/// The only garage state from which the morning checkpoint can be loaded.
/// Tied to the original unit so a new company cannot inherit permission.
#[derive(Component)]
pub(crate) struct ServiceFatality;

/// An entity can be reused for replacement hardware at the same property.
/// Never charge the new installation or energize a different branch.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Cabinet {
    name: String,
    pad: Option<(i32, i32)>,
    model: ChargerType,
    kw: f32,
}

impl Cabinet {
    fn new(c: &Charger) -> Self {
        Self {
            name: c.id.clone(),
            pad: c.grid_position,
            model: c.charger_type,
            kw: c.rated_power_kw,
        }
    }

    fn key(&self) -> electrical::Position {
        electrical::position(&self.name, self.pad)
    }

    fn matches(&self, c: &Charger) -> bool {
        self.name == c.id
            && self.pad == c.grid_position
            && self.model == c.charger_type
            && self.kw == c.rated_power_kw
    }
}

pub struct Order {
    pub unit: Entity,
    pub site: SiteId,
    pub work: Work,
    worker: Worker,
    cabinet: Cabinet,
    /// Previous owner settings for each other bay isolated by this order.
    outages: Vec<(usize, bool)>,
    /// Stable ordering for the physical breakers. Keep entities out of saves.
    board: Vec<(Entity, Cabinet)>,
    installed: [u32; 2],
    can_park: bool,
    disabled: bool,
    closed: bool,
}

impl Order {
    pub fn electrical(&self, site: &SiteState) -> electrical::Electrical {
        electrical::Electrical::new(
            site,
            self.work.board,
            self.board.iter().map(|(_, c)| electrical::CabinetSupply {
                model: c.model,
                kw: c.kw,
                pad: c.pad,
            }),
        )
    }

    /// Numbered branches in the same order as the labels on the door.
    pub fn breakers(&self) -> impl ExactSizeIterator<Item = (Entity, Circuit)> + '_ {
        self.board
            .iter()
            .enumerate()
            .map(|(i, (id, _))| (*id, self.work.board.branch(i)))
    }

    pub fn affected(&self) -> impl Iterator<Item = Entity> + '_ {
        self.work
            .board
            .range(self.work.circuit)
            .into_iter()
            .flatten()
            .map(|i| self.board[i].0)
    }

    /// Opening an order never overrides an owner's manual shutdown.
    pub fn was_disabled(&self) -> bool {
        self.disabled
    }
}

pub fn eligible(c: &Charger) -> bool {
    kwt_engine::technician::eligible(c)
}

#[derive(SystemParam)]
pub struct Desk<'w, 's> {
    pub units: Query<'w, 's, (Entity, &'static mut Charger, &'static BelongsToSite)>,
    pub sites: ResMut<'w, MultiSiteManager>,
    pub tech: ResMut<'w, TechnicianState>,
    pub hero: ResMut<'w, HeroAssignment>,
    pub game: ResMut<'w, GameState>,
    pub clock: ResMut<'w, GameClock>,
    registry: ResMut<'w, RepairRequestRegistry>,
    complete: CompletedRepairs<'w>,
    pub drivers: Query<'w, 's, &'static mut Driver>,
    clearance: Clearance<'w, 's>,
    cuts: Query<'w, 's, (), With<SeveredCable>>,
    morning: overnight::Boundary<'w>,
}

impl Desk<'_, '_> {
    fn directory(&self, site: SiteId) -> Vec<(Entity, Cabinet)> {
        let mut board: Vec<_> = self
            .units
            .iter()
            .filter(|(_, c, b)| b.site_id == site && c.grid_position.is_some())
            .map(|(e, c, _)| (e, Cabinet::new(c)))
            .collect();
        board.sort_unstable_by_key(|(_, c)| c.key());
        board
    }

    pub fn start(&mut self, id: Entity, head: usize, tech: bool) -> Result<Order, &'static str> {
        let Some(site) = self.sites.active_site() else {
            return Err("Select a site.");
        };
        // A briefing reserves the next booking while an existing driver
        // finishes. Dispatch and physical work still need a clear bay.
        if tech && self.busy(id) {
            return Err("Wait for the driver and cable to clear.");
        }
        if self.morning.has_hold()
            || self
                .units
                .iter()
                .any(|(_, unit, _)| unit.connectors.service || unit.isolated)
        {
            return Err("Finish the current service job first.");
        }
        let board = self.directory(site.id);
        let ticket = board
            .iter()
            .position(|(e, _)| *e == id)
            .ok_or("Choose an installed charger at this site.")?;
        let directory = Board::new(site.grid.get_parking_bays().len(), board.len(), ticket);
        let (_, mut c, owner) = self.units.get_mut(id).map_err(|_| "Charger removed.")?;
        if owner.site_id != site.id
            || c.grid_position.is_none()
            || !eligible(&c)
            || c.connectors.interrupted
        {
            return Err("Choose a working charger or a cable fault.");
        }
        if c.connectors.callout.is_some() || self.tech.is_charger_queued(id) {
            return Err("This unit already has a dispatched crew.");
        }
        if tech && !self.tech.is_available() {
            return Err("Technician busy. Choose your operator.");
        }
        // Reconciliation can lag a cabinet swap by one frame. A prepaid
        // occurrence never transfers to the next fault on the same entity.
        if let Some(prior) = self.registry.active_for_charger(id)
            && !prior.matches_charger(&c, site.id)
        {
            self.registry.resolve_for_charger(
                id,
                self.clock.total_game_time,
                RepairResolution::Cancelled,
            );
        }
        let request = c.current_fault.map(|f| {
            let at = *c.fault_occurred_at.get_or_insert_with(|| {
                self.registry
                    .active_for_charger(id)
                    .map_or(self.clock.total_game_time, |r| r.occurred_at)
            });
            self.registry.create_or_update_for_fault(
                id,
                c.id.clone(),
                site.id,
                f,
                at,
                RepairRequestSource::Reconciliation,
            )
        });
        let mut quote = Quote::new(
            &c,
            site,
            head,
            request.is_some_and(|r| self.registry.dispatch_costs_recorded(r)),
        );
        quote.request = request;
        if tech {
            self.tech.manual = Some(id);
            self.game.record_dispatch();
        }

        // Convert the advance reservation only after every check succeeds.
        // A failed attempt to start work must not lose the player's place.
        let work = Work::new(&c, quote, tech, directory);
        c.connectors.after_visit = None;
        c.connectors.service = true;
        Ok(Order {
            site: site.id,
            unit: id,
            worker: Worker::new(tech, self.morning.operator()),
            cabinet: Cabinet::new(&c),
            outages: Vec::new(),
            board,
            installed: c.connectors.revision,
            can_park: true,
            disabled: c.is_disabled,
            work,
            closed: false,
        })
    }

    fn matches_breaker(&self, order: &Order, circuit: Circuit) -> bool {
        let w = &order.work;
        let Some(mut positions) = w.board.range(circuit) else {
            return false;
        };
        positions.all(|i| {
            let Some((id, cabinet)) = order.board.get(i) else {
                return false;
            };
            if *id == order.unit {
                return i == w.board.ticket;
            }
            self.units.get(*id).is_ok_and(|(_, unit, owner)| {
                owner.site_id == order.site
                    && cabinet.matches(unit)
                    && !unit.connectors.service
                    && (!w.off || (unit.is_disabled && unit.isolated))
            })
        })
    }

    /// Restore each interrupted bay to its own pre-switch state. A stale job
    /// cannot re-enable a replacement in the same physical position.
    fn restore_outages(&mut self, order: &mut Order) {
        for (i, previous) in order.outages.drain(..) {
            let (id, cabinet) = &order.board[i];
            if let Ok((_, mut c, owner)) = self.units.get_mut(*id)
                && owner.site_id == order.site
                && !c.connectors.service
            {
                c.isolated = false;
                if cabinet.matches(&c) {
                    c.is_disabled = previous;
                }
            }
        }
    }

    fn current(&self, order: &Order) -> bool {
        let w = &order.work;
        if self.sites.active_site().is_none_or(|s| s.id != order.site)
            || w.recovery
            || !self.owns_lock(order)
            || !self.same_directory(order)
            || (w.verified || w.measuring().is_some_and(|m| !m.live && !w.local_trip))
                && (!w.lock
                    || !w.tag
                    || !w.off
                    || !w.feeds_ticket()
                    || w.local_trip
                    || !self.verify_point(order))
        {
            return false;
        }
        let Ok((_, c, owner)) = self.units.get(order.unit) else {
            return false;
        };
        if owner.site_id != order.site
            || !order.cabinet.matches(c)
            || !c.connectors.service
            || !eligible(c)
            || c.connectors.revision != order.installed
            || !w.power.same_hardware(c)
            || c.is_disabled != (order.disabled || w.blocked())
            || c.isolated != (w.off && w.feeds_ticket())
            || w.quote.fault != c.current_fault
            || w.quote.occurred != c.fault_occurred_at
            || (w.quote.fault.is_some() && c.service_head() != w.quote.target)
        {
            return false;
        }
        if !self.matches_breaker(order, w.circuit) {
            return false;
        }
        match (
            w.quote.request,
            self.registry.active_for_charger(order.unit),
        ) {
            (Some(id), Some(request)) => {
                id == request.id
                    && request.charger_entity == order.unit
                    && request.site_id == order.site
                    && request.charger_id == c.id
                    && request.fault_type == w.quote.fault
                    && Some(request.occurred_at) == w.quote.occurred
                    && request.dispatch_costs_recorded == w.quote.prepaid
            }
            (None, None) => w.quote.fault.is_none(),
            _ => false,
        }
    }

    /// The cabinet may cool while the operator walks over to it, or have
    /// served a final customer in the briefing. Retain the meter after the
    /// test ends, including low output caused by other customers' priority.
    pub fn read_power(&self, order: &mut Order) {
        if order.closed {
            return;
        }
        let Ok((_, c, _)) = self.units.get(order.unit) else {
            return;
        };
        let w = &mut order.work;
        if !w.power.same_hardware(c) {
            return;
        }
        w.power.rack = c.rack;
        w.power.spec = c.rack_spec();
        if w.pulse.is_some() {
            w.pulse = Some(c.pulse);
            if w.test == Test::Loaded && w.remaining <= 0. && c.pulse.peak_kw == 0. {
                w.test = Test::Startup;
                w.facts = "No power available. Test again or release without a load test.";
            }
        }
    }

    /// A sale, a reassignment or a superseding repair may arrive between
    /// gestures. Release only this order's holds. Never overwrite a newer
    /// fault, restore an old serial, or acknowledge the replacement ticket.
    pub fn cancel_if_stale(&mut self, order: &mut Order) -> bool {
        if order.closed || self.clock.in_service() && self.current(order) {
            return false;
        }
        if order.work.recovery || order.work.lock || order.work.tag || order.work.off {
            self.hold_for_owner(order);
            return false;
        }
        self.end_stale(order);
        true
    }

    fn end_stale(&mut self, order: &mut Order) {
        self.restore_outages(order);
        let w = &mut order.work;
        settle_labour(&mut self.tech, &mut self.game, order.unit, order.site, w);
        if let Ok((_, mut c, owner)) = self.units.get_mut(order.unit)
            && c.connectors.service
        {
            c.connectors.service = false;
            c.pulse = default();
            c.isolated = false;
            if owner.site_id == order.site && order.cabinet.matches(&c) {
                if w.blocked() || w.recovery {
                    c.is_disabled = order.disabled;
                }
                c.total_repair_opex += w.labour();
            }
        }
        w.status = Status::Cancelled;
        w.walking = None;
        w.remaining = 0.;
        w.off = false;
        w.lock = false;
        w.tag = false;
        w.local_trip = false;
        w.verified = false;
        w.barriers = false;
        w.suspended = false;
        w.test = Test::Pending;
        w.facts = "The equipment or ticket changed. The crew left the site.";
        order.closed = true;
    }

    /// Validate the occurrence, commit the action and publish its side
    /// effects in the same system. No render frame owns a transaction.
    pub fn act(
        &mut self,
        order: &mut Order,
        action: Action,
        commands: &mut Commands,
        roll: impl FnOnce() -> f32,
    ) -> Result<(), &'static str> {
        if order.closed || self.clock.is_paused() {
            return Err("Work paused.");
        }
        if order.work.recovery {
            return self.recover(order, action);
        }
        if !self.clock.in_service() || !self.current(order) {
            if order.work.lock || order.work.tag || order.work.off {
                self.hold_for_owner(order);
            } else if action == Action::Cancel && self.cancel_if_stale(order) {
                return Ok(());
            }
            return Err("The ticket changed. Secure the work area.");
        }
        if action == Action::Check
            && order.work.feeds_ticket()
            && order.work.off
            && !self.verify_point(order)
        {
            order.work.verified = false;
            return Err("Isolation failed. Check for a restart or residual power at the bay.");
        }
        if matches!(action, Action::Tag | Action::Lock | Action::Switch)
            && order.work.off
            && order.work.feeds_ticket()
            && self.busy(order.unit)
        {
            return Err("Clear the work bay before handling the disconnect.");
        }
        self.read_power(order);
        if let Action::SelectCircuit(circuit) = action
            && !self.matches_breaker(order, circuit)
        {
            return Err("That breaker no longer matches the installed bays.");
        }
        let previous_circuit = order.work.off.then_some(order.work.circuit);
        let id = order.unit;
        let w = &mut order.work;
        if (matches!(
            action,
            Action::Door | Action::ContinueLive | Action::Barriers | Action::Suspend
        ) || action == Action::Switch && !w.off && w.feeds_ticket())
            && !w.door
            && self.busy(id)
        {
            return Err("The bay is occupied. Wait until the vehicle has left.");
        }
        let (_, mut c, _) = self.units.get_mut(id).map_err(|_| "Charger unavailable.")?;
        let site = self
            .sites
            .get_site_mut(order.site)
            .ok_or("Site unavailable.")?;
        // The tools stay at the bay while the operator visits the panel.
        // Hired crews bring their own equipment.
        let spare = if w.tech
            || matches!(
                action,
                Action::Select(_)
                    | Action::Plan(_)
                    | Action::Finish(_)
                    | Action::Upgrade
                    | Action::Cancel
                    | Action::Back
                    | Action::Suspend
                    | Action::Barriers
                    | Action::Go(_)
                    | Action::Directory
                    | Action::SelectCircuit(_)
                    | Action::Switch
                    | Action::Lock
                    | Action::Tag
            ) {
            None
        } else {
            if !site.parts_cart.at(c.grid_position) {
                return Err("Bring the parts cart to this bay first.");
            }
            let spare = w.spare_for(action);
            if let Some(part) = spare
                && !site.parts_cart.has(part)
            {
                return Err(part.missing());
            }
            spare
        };
        let i = w.head;
        let before = w.parts;
        let first_fit = !w.slots[i].purchased;
        let zone = w.skipped_zone;
        let opened = w.opened;
        let prior_slot = w.slots[i];
        w.act(action, self.game.cash, roll)?;
        if let Some(part) = spare {
            site.parts_cart.consume(part);
        }
        if previous_circuit.is_none() && w.off {
            order.worker = Worker::new(w.tech, self.morning.operator());
        }
        let serviced_rack = matches!(
            action,
            Action::ReplaceModule(_)
                | Action::ModuleSwitch(_)
                | Action::CleanFilter
                | Action::KnockFilter(_)
                | Action::ReplaceFilter
        );
        // Looking at a quote or opening a door isn't a repair. Record
        // actual work, even if the customer later has to redo the job.
        if !w.tech
            && (serviced_rack || w.slots[i] != prior_slot)
            && let Some(hero) = self.morning.operator()
        {
            c.last_hero_service = Some(hero);
        }
        if serviced_rack
            || matches!(
                action,
                Action::Shield
                    | Action::RearDoor
                    | Action::BranchGuard
                    | Action::Filter
                    | Action::Drawer(_)
                    | Action::Retainer
                    | Action::Guide
                    | Action::Remove
                    | Action::Fit
                    | Action::FitProud
                    | Action::Seat
                    | Action::Refit
            )
        {
            order.can_park = true;
        }
        if !opened && w.opened {
            // A customer may have departed during the briefing. Refitting
            // the original must preserve the wear from that last visit.
            w.original = c.connectors.heads;
        }
        if serviced_rack {
            c.rack = w.power.rack;
            let parts = w.parts - before;
            if parts > 0. {
                self.game.add_repair_parts(parts);
                c.total_repair_opex += parts;
            }
        }
        if action == Action::LoadTest {
            // This is a separate consumer, not a synthetic driver. A closed
            // site has no dispatch clock and can only perform a bench check.
            c.pulse = default();
            if self.morning.open_for_load() && !self.clock.day_ending {
                let lead = c.connectors.heads[w.quote.target];
                let factor = lead.power_factor(c.lead_set().standard(w.quote.target));
                c.pulse = crate::components::LoadPulse {
                    seconds_left: action.duration(),
                    target_kw: w.power.available_kw() * factor,
                    ..default()
                };
                w.pulse = Some(c.pulse);
            } else {
                w.pulse = None;
                if w.test == Test::Loaded {
                    w.facts = "Bench check only. The site's meter is closed.";
                }
            }
        }
        if matches!(action, Action::Fit | Action::FitProud) && first_fit {
            let mut standard = w.parts - before;
            if i == w.quote.target
                && let Some(fault) = w.quote.fault
                && !w.quote.prepaid
            {
                standard -= technician::parts_bill(&mut *self.game, fault, &c, w.quote.warranty);
            }
            if standard > 0. {
                self.game.add_repair_parts(standard);
            }
            c.total_repair_opex += w.parts - before;
        }
        let penalty = if w.skipped_zone && !zone { 40. } else { 0. }
            + match w.status {
                Status::Incident(Incident::Damage) => 260.,
                Status::Incident(Incident::Injury) => 650.,
                _ => 0.,
            };
        if penalty > 0. {
            self.game.add_repair_labor(penalty);
            w.fees += penalty;
            c.total_repair_opex += penalty;
        }
        if matches!(action, Action::Fit | Action::FitProud | Action::Refit) {
            let replacement = w.slots[i].assembly == Assembly::Replacement;
            c.connectors.heads[i] = if replacement {
                default()
            } else {
                w.original[i]
            };
            c.connectors.revision[i] = w.revision[i].saturating_add(u32::from(replacement));
            order.installed[i] = c.connectors.revision[i];
            c.connectors.reinforced_guide[i] = if replacement { w.stock[i] } else { w.guides[i] };
        }
        if action == Action::Finish(w.finish) {
            c.connectors.finish = w.finish;
        }
        c.is_disabled = order.disabled || w.blocked();
        if w.off && w.feeds_ticket() {
            if !c.isolated {
                w.interrupted += usize::from(c.isolate());
            }
        } else {
            c.isolated = false;
        }
        if w.complete() {
            c.pulse = default();
            settle_labour(&mut self.tech, &mut self.game, id, order.site, w);
            c.total_repair_opex += w.labour();
            if w.status == Status::HandedBack {
                if w.quote.request.is_some() {
                    self.complete.finish(
                        commands,
                        id,
                        &mut c,
                        Some(site),
                        self.clock.total_game_time,
                        &mut self.game,
                        &mut self.registry,
                        w.parts + w.labour() + w.fees,
                    );
                }
                // A skipped loaded test can leave a pinched jacket. The
                // evidence is physical wear on that head, never its twin.
                for (j, slot) in w.slots.iter().enumerate() {
                    if slot.free {
                        let lead = &mut c.connectors.heads[j];
                        lead.flex = (lead.flex + 0.35).min(1.);
                    }
                }
            }
            if w.status == Status::Incident(Incident::Fatal) {
                self.clock.pause();
                commands.entity(id).insert(ServiceFatality);
            } else {
                c.is_disabled = order.disabled;
                c.connectors.service = false;
            }
            order.closed = true;
        }

        // A trip can replace a wrong branch with the work bay in one
        // gesture. Release the old scope before recording the new outage.
        let after = w.off.then_some(w.circuit);
        if previous_circuit != after {
            self.restore_outages(order);
            if let Some(circuit) = after {
                let schedule = order.work.board;
                for position in schedule.range(circuit).expect("validated breaker") {
                    if position == schedule.ticket {
                        continue;
                    }
                    let (_, mut unit, _) = self
                        .units
                        .get_mut(order.board[position].0)
                        .expect("breaker membership validated before switching");
                    order.outages.push((position, unit.is_disabled));
                    order.work.interrupted += usize::from(unit.isolate());
                }
            }
        }
        Ok(())
    }
}

fn settle_labour(
    tech: &mut TechnicianState,
    game: &mut GameState,
    unit: Entity,
    site: SiteId,
    work: &Work,
) {
    if !work.tech {
        return;
    }
    let gross = work.elapsed * TECHNICIAN_HOURLY_RATE / 3600.;
    // A superseded job can outlive its charger. Use the fault the player
    // authorized, even if the bay now holds a different ticket.
    let theft = work.quote.fault.is_some_and(FaultType::is_theft);
    technician::labour_bill(game, theft, gross, work.quote.warranty);
    if tech.manual == Some(unit) {
        tech.manual = None;
        tech.current_site_id = Some(site);
    }
}
