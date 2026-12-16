//! An arriving or parked customer owns the bay until the lead has been
//! stowed and the vehicle has pulled clear. Dismissal changes the driver's
//! destination, never the position of the vehicle or the plug.
use super::*;
use crate::{
    components::{DriverMood, DriverState},
    events::DriverLeftEvent,
    resources::FleetVehicle,
    systems::driver,
};
use bevy_northstar::prelude::AgentPos;

pub(super) type Visitors<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static BelongsToSite,
        Option<&'static AgentPos>,
        Option<&'static FleetVehicle>,
    ),
    With<Driver>,
>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BayStatus {
    Free,
    /// Tying the button to a particular customer prevents a stale click
    /// sending away the next booking or charging the same penalty twice.
    Occupied(Entity, DriverState),
    Clearing,
}

impl BayStatus {
    pub const REPUTATION: i32 = driver::INTERRUPTION_REP;
}

/// The briefing and the dispatcher must agree on the last instant of a
/// visit, including stowing the cable and reversing out of the stall.
#[derive(SystemParam)]
pub struct Clearance<'w, 's> {
    visitors: Visitors<'w, 's>,
    handling: Query<'w, 's, &'static ConnectorOperation>,
}

impl Clearance<'_, '_> {
    pub(crate) fn status(
        &self,
        id: Entity,
        c: &Charger,
        site: &SiteState,
        drivers: &Query<&Driver>,
    ) -> BayStatus {
        let bay = driver::linked_bay(site, c);
        let mut occupied = c.is_charging
            || c.connectors.engaged.is_some()
            || self.handling.iter().any(|op| op.charger == id);
        for (entity, b, pos, _) in &self.visitors {
            if b.site_id != site.id {
                continue;
            }
            let Ok(d) = drivers.get(entity) else {
                continue;
            };
            if d.assigned_charger != Some(id) && (bay.is_none() || d.assigned_bay != bay) {
                continue;
            }
            if matches!(
                d.state,
                DriverState::Leaving | DriverState::LeftAngry | DriverState::Complete
            ) {
                occupied |= d.reserves_bay(false)
                    || pos
                        .zip(bay)
                        .is_some_and(|(at, (x, y))| at.0.x as i32 == x && at.0.y as i32 == y);
            } else {
                return BayStatus::Occupied(entity, d.state);
            }
        }
        if occupied {
            BayStatus::Clearing
        } else {
            BayStatus::Free
        }
    }
}
impl Desk<'_, '_> {
    pub fn bay_status(&self, id: Entity) -> BayStatus {
        let Ok((_, c, owner)) = self.units.get(id) else {
            return BayStatus::Clearing;
        };
        let Some(site) = self.sites.get_site(owner.site_id) else {
            return BayStatus::Clearing;
        };
        self.clearance
            .status(id, c, site, &self.drivers.as_readonly())
    }

    pub fn busy(&self, id: Entity) -> bool {
        self.bay_status(id) != BayStatus::Free
    }

    /// Leave an occupied briefing without cancelling its next-booking hold.
    /// A visit can finish between drawing the button and accepting the click.
    /// In that case the player is already in the right place to start work.
    pub fn after_visit(
        &mut self,
        order: &mut Order,
        commands: &mut Commands,
    ) -> Result<(), &'static str> {
        if order.closed
            || order.work.tech
            || order.work.elapsed != 0.
            || order.work.walking.is_some()
            || !self.current(order)
            || self.clock.day_ending
        {
            return Err("This job can no longer be put on hold.");
        }
        if !self.busy(order.unit) {
            return Err("The bay is clear. Choose who will work on it.");
        }
        let hold = ServiceHold {
            head: order.work.head,
            task: order.work.power.task,
        };
        self.act(order, Action::Cancel, commands, rand::random)?;
        self.units
            .get_mut(order.unit)
            .unwrap()
            .1
            .connectors
            .after_visit = Some(hold);
        Ok(())
    }

    /// Commit the driver's receipt now, before the technician or a second
    /// gesture can claim the bay. Normal connector and traffic systems
    /// perform the release, walk back, reverse and drive to the exit.
    pub fn send_away(
        &mut self,
        order: &mut Order,
        visitor: Entity,
        commands: &mut Commands,
    ) -> Result<(), &'static str> {
        if order.closed
            || !self.clock.in_service()
            || self.clock.is_paused()
            || !self.current(order)
        {
            return Err("The job is no longer active.");
        }
        if !matches!(self.bay_status(order.unit), BayStatus::Occupied(id, _) if id == visitor) {
            return Err("This driver has already left.");
        }
        let (_, _, _, fleet) = self
            .clearance
            .visitors
            .get(visitor)
            .map_err(|_| "Driver unavailable.")?;
        let mut d = self
            .drivers
            .get_mut(visitor)
            .map_err(|_| "Driver unavailable.")?;
        let (_, mut unit, _) = self
            .units
            .get_mut(order.unit)
            .map_err(|_| "Charger unavailable.")?;
        let site = self
            .sites
            .get_site_mut(order.site)
            .ok_or("Site unavailable.")?;
        let revenue = if d.state == DriverState::Charging {
            if d.assigned_charger != Some(order.unit) || !unit.is_charging {
                return Err("The driver's session changed.");
            }
            unit.connectors.interrupted = true;
            driver::settle_meter(
                &mut self.game,
                &mut unit,
                Some(site),
                &d,
                fleet,
                self.clock.game_time,
            )
        } else {
            driver::record_interruption(&mut self.game);
            0.
        };
        site.charger_queue.leave_all_queues(visitor);
        d.state = DriverState::LeftAngry;
        d.mood = DriverMood::Angry;
        d.waiting_tile = None;
        commands.write_message(DriverLeftEvent {
            driver_entity: visitor,
            driver_id: d.id.clone(),
            angry: true,
            revenue,
        });
        order.work.interrupted += 1;
        Ok(())
    }
}
