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
mod clearance;
pub use clearance::BayStatus;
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

    fn matches(&self, c: &Charger) -> bool {
        self.name == c.id
            && self.pad == c.grid_position
            && self.model == c.charger_type
            && self.kw == c.rated_power_kw
    }
}

pub struct Order {
    pub unit: Entity,
    pub adjacent: Option<Entity>,
    pub site: SiteId,
    pub work: Work,
    cabinet: Cabinet,
    peer: Option<Cabinet>,
    installed: [u32; 2],
    can_park: bool,
    disabled: [bool; 2],
    closed: bool,
}

pub fn eligible(c: &Charger) -> bool {
    matches!(
        c.current_fault,
        None | Some(FaultType::CableDamage | FaultType::CableTheft)
    ) && !c.connectors.jammed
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
    visitors: clearance::Visitors<'w, 's>,
    handling: Query<'w, 's, &'static ConnectorOperation>,
    cuts: Query<'w, 's, (), With<SeveredCable>>,
    morning: overnight::Boundary<'w>,
}

impl Desk<'_, '_> {
    /// Build one fixed two-way directory from equipment IDs on the same
    /// property. It remains fixed while the worker walks between targets.
    pub fn adjacent(&self, id: Entity) -> Option<Entity> {
        let (_, _, owner) = self.units.get(id).ok()?;
        let mut list: Vec<_> = self
            .units
            .iter()
            .filter(|(_, c, b)| b.site_id == owner.site_id && c.grid_position.is_some())
            .map(|(e, c, _)| {
                (
                    c.id.strip_prefix("chg_")
                        .and_then(|s| s.parse::<usize>().ok())
                        .unwrap_or(0),
                    &c.id,
                    e,
                )
            })
            .collect();
        list.sort_unstable();
        let i = list.iter().position(|(_, _, e)| *e == id)?;
        list.get(i ^ 1).map(|x| x.2)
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
                .any(|(_, unit, _)| unit.connectors.service)
        {
            return Err("Finish the current service job first.");
        }
        let peer = self.adjacent(id);
        let adjacent = peer
            .and_then(|e| self.units.get(e).ok())
            .map(|(_, unit, _)| Cabinet::new(unit));
        let (_, mut c, owner) = self.units.get_mut(id).map_err(|_| "Charger removed.")?;
        if owner.site_id != site.id
            || c.grid_position.is_none()
            || !eligible(&c)
            || c.connectors.interrupted
        {
            return Err("Choose a working charger or a cable fault.");
        }
        if self.tech.is_charger_queued(id) {
            return Err("This unit already has a dispatched crew.");
        }
        if tech && !self.tech.is_available() {
            return Err("Technician busy. Choose your operator.");
        }
        // Reconciliation can lag a cabinet swap by one frame. A prepaid
        // occurrence never transfers to the next fault on the same entity.
        if let Some(prior) = self.registry.active_for_charger(id)
            && (prior.site_id != site.id
                || prior.charger_id != c.id
                || Some(prior.fault_type) != c.current_fault
                || c.fault_occurred_at
                    .is_some_and(|at| prior.occurred_at != at))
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

        c.connectors.service = true;
        Ok(Order {
            site: site.id,
            unit: id,
            adjacent: peer,
            cabinet: Cabinet::new(&c),
            peer: adjacent,
            installed: c.connectors.revision,
            can_park: true,
            disabled: [c.is_disabled, false],
            work: Work::new(&c, quote, tech, peer.is_some()),
            closed: false,
        })
    }

    fn current(&self, order: &Order) -> bool {
        let w = &order.work;
        if self.sites.active_site().is_none_or(|s| s.id != order.site)
            || (w.tech && self.tech.manual != Some(order.unit))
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
            || w.power.rack.modules.map(|m| m.revision) != c.rack.modules.map(|m| m.revision)
            || c.is_disabled != (order.disabled[0] || w.blocked())
            || w.quote.fault != c.current_fault
            || w.quote.occurred != c.fault_occurred_at
            || (w.quote.fault.is_some() && c.service_head() != w.quote.target)
        {
            return false;
        }
        if let Some(peer) = order.adjacent
            && !self.units.get(peer).is_ok_and(|(_, unit, site)| {
                site.site_id == order.site
                    && order.peer.as_ref().is_some_and(|p| p.matches(unit))
                    && !unit.connectors.service
                    && (!w.neighbour_off() || unit.is_disabled)
            })
        {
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
                    && Some(request.fault_type) == w.quote.fault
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
        if w.power.rack.modules.map(|m| m.revision) != c.rack.modules.map(|m| m.revision) {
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
        let w = &mut order.work;
        settle_labour(&mut self.tech, &mut self.game, order.unit, order.site, w);
        if let Ok((_, mut c, owner)) = self.units.get_mut(order.unit)
            && c.connectors.service
        {
            c.connectors.service = false;
            c.pulse = default();
            if owner.site_id == order.site && order.cabinet.matches(&c) {
                if w.blocked() {
                    c.is_disabled = order.disabled[0];
                }
                c.total_repair_opex += w.labour();
            }
        }
        if w.neighbour_off()
            && let Some(peer) = order.adjacent
            && let Ok((_, mut unit, site)) = self.units.get_mut(peer)
            && site.site_id == order.site
            && order.peer.as_ref().is_some_and(|p| p.matches(&unit))
            && !unit.connectors.service
        {
            unit.is_disabled = order.disabled[1];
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
        true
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
        if action == Action::Cancel && self.cancel_if_stale(order) {
            return Ok(());
        }
        if order.closed || self.clock.is_paused() {
            return Err("Work paused.");
        }
        if !self.clock.in_service() || !self.current(order) {
            return Err("The ticket changed. Close this work order.");
        }
        self.read_power(order);
        let id = order.unit;
        let w = &mut order.work;
        let site = self.sites.get_site(order.site).ok_or("Site unavailable.")?;
        if (matches!(
            action,
            Action::Door | Action::ContinueLive | Action::Barriers | Action::Suspend
        ) || action == Action::Switch && !w.off && w.circuit != Circuit::Neighbour)
            && !w.door
            && self.busy(id)
        {
            return Err("The bay is occupied. Wait until the vehicle has left.");
        }
        let (_, mut c, _) = self.units.get_mut(id).map_err(|_| "Charger unavailable.")?;
        let i = w.head;
        let before = w.parts;
        let first_fit = !w.slots[i].purchased;
        let zone = w.skipped_zone;
        let adjacent_off = w.neighbour_off();
        let opened = w.opened;
        w.act(action, self.game.cash, roll)?;
        if matches!(
            action,
            Action::Shield
                | Action::Drawer(_)
                | Action::ModuleSwitch(_)
                | Action::ReplaceModule(_)
                | Action::Retainer
                | Action::Guide
                | Action::Remove
                | Action::Fit
                | Action::FitProud
                | Action::Seat
                | Action::Refit
        ) {
            order.can_park = true;
        }
        if !opened && w.opened {
            // A customer may have departed during the briefing. Refitting
            // the original must preserve the wear from that last visit.
            w.original = c.connectors.heads;
        }
        if matches!(action, Action::ReplaceModule(_) | Action::ModuleSwitch(_)) {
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
                let factor = lead.power_factor(c.charger_type == ChargerType::DcFast);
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
                standard -= technician::parts_bill(
                    &mut self.game,
                    fault,
                    c.cable_replacement_cost(),
                    w.quote.warranty,
                );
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
        c.is_disabled = order.disabled[0] || w.blocked();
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
                c.is_disabled = order.disabled[0];
                c.connectors.service = false;
            }
            order.closed = true;
        }

        if w.neighbour_off() != adjacent_off
            && let Some(peer) = order.adjacent
            && let Ok((_, mut unit, _)) = self.units.get_mut(peer)
        {
            if w.neighbour_off() {
                order.disabled[1] = unit.is_disabled;
            }
            if w.neighbour_off() && unit.is_charging && !unit.connectors.interrupted {
                w.interrupted += 1;
                unit.connectors.interrupted = true;
                unit.current_power_kw = 0.;
                unit.allocated_power_kw = 0.;
                unit.requested_power_kw = 0.;
            }
            unit.is_disabled = order.disabled[1] || w.neighbour_off();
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
    game.add_repair_labor(gross);
    if gross > work.labour() {
        game.add_warranty_recovery(gross - work.labour());
    }
    if tech.manual == Some(unit) {
        tech.manual = None;
        tech.current_site_id = Some(site);
    }
}
