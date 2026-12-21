//! Time spent waiting, abandoned visits and release after settlement.
use super::*;
use crate::driver::{ConnectorOperation, FaultRetry, VehicleMovement, VehicleType};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Completion {
    Assisted,
    Normal,
}

impl Driver {
    /// A lost outlet ends the power request, not the visit.
    pub fn lost_outlet(&mut self) {
        self.assigned_charger = None;
        self.state = DriverState::WaitingForCharger;
    }

    /// The host supplies the combined amenity, weather and marketing factor.
    /// Only power observed during this session affects satisfaction.
    pub fn patience_expired(
        &mut self,
        minutes: f32,
        manoeuvre_seconds: f32,
        mut multiplier: f32,
        delivered_ratio: f32,
    ) -> bool {
        if delivered_ratio < 0.5 {
            multiplier *= 2.;
        } else if delivered_ratio < 0.75 {
            multiplier *= 1.5;
        }
        let rate = self.patience_level.depletion_rate();
        let depletion = match self.state {
            DriverState::WaitingForCharger | DriverState::Queued => {
                // Boats wait on the manoeuvring clock while a slip clears.
                let waited =
                    if self.vehicle_type == VehicleType::Speedboat && self.waiting_tile.is_some() {
                        manoeuvre_seconds
                    } else {
                        minutes
                    };
                rate * waited * multiplier
            }
            DriverState::Charging if multiplier > 1.2 => rate * minutes * (multiplier - 1.) * 0.3,
            DriverState::Charging => 0.,
            _ => return false,
        };
        self.patience = (self.patience - depletion).max(0.);
        self.patience <= 0.
    }
    /// End a visit while the movement and plug systems retain physical control.
    pub fn dismiss(&mut self, id: Entity, queue: &mut ChargerQueue) {
        self.state = DriverState::LeftAngry;
        self.waiting_tile = None;
        queue.leave_all_queues(id);
    }
    /// The charger this driver uses has failed. They look for another one
    /// the first time, and leave after that.
    pub fn eject_on_fault(&mut self, id: Entity, unit: Entity) -> Option<DriverLeftEvent> {
        if self.assigned_charger != Some(unit)
            || self.fault_retry == FaultRetry::Seeking
            || !matches!(
                self.state,
                DriverState::Charging | DriverState::WaitingForCharger
            )
        {
            return None;
        }
        self.after_fault();
        (self.state == DriverState::LeftAngry).then(|| self.departure(id, 0.))
    }

    /// A fault ended this driver's charge. Settle the meter first.
    pub fn after_fault(&mut self) {
        if self.fault_retry == FaultRetry::None {
            self.fault_retry = FaultRetry::Seeking;
            self.state = DriverState::WaitingForCharger;
        } else {
            self.state = DriverState::LeftAngry;
        }
        self.waiting_tile = None;
    }

    /// Billed for a charge a fault ended, and still on site to find another.
    pub fn seeking_after_fault(&self) -> bool {
        self.fault_retry == FaultRetry::Seeking && self.state == DriverState::WaitingForCharger
    }

    pub fn abandon(
        &mut self,
        id: Entity,
        movement: &mut VehicleMovement,
        queue: &mut ChargerQueue,
        attached: bool,
    ) -> DriverLeftEvent {
        self.dismiss(id, queue);
        if !attached {
            movement.phase = MovementPhase::DepartingAngry;
        }
        movement.speed = 280.;
        self.departure(id, 0.)
    }
    pub fn departure(&self, id: Entity, revenue: f32) -> DriverLeftEvent {
        DriverLeftEvent {
            driver_entity: id,
            driver_id: self.id.clone(),
            angry: self.state == DriverState::LeftAngry,
            revenue,
        }
    }
    /// The physical controller can hold a paid customer for assistance.
    /// Every completed delivery closes its meter, including instant handoffs.
    pub fn complete_visit<O>(&mut self, charger: &Charger<O>) -> Completion {
        self.state = DriverState::Complete;
        if charger.connectors.jammed {
            Completion::Assisted
        } else {
            Completion::Normal
        }
    }

    /// Return whether traffic is still draining. Post the partial meter
    /// before changing state so repeated closing ticks settle exactly once.
    pub fn wind_down(
        &mut self,
        phase: MovementPhase,
        settle: impl FnOnce(&mut Self, Entity),
    ) -> bool {
        match self.state {
            DriverState::Charging => {
                if let Some(e) = self.assigned_charger {
                    settle(self, e);
                }
                self.state = DriverState::Leaving;
            }
            DriverState::Arriving if phase != MovementPhase::Parked => {}
            DriverState::Queued
            | DriverState::WaitingForCharger
            | DriverState::Frustrated
            | DriverState::Arriving => {
                self.waiting_tile = None;
                self.state = DriverState::Leaving;
            }
            DriverState::Complete => {}
            DriverState::Leaving | DriverState::LeftAngry => return phase != MovementPhase::Exited,
        }
        true
    }
}
impl Completion {
    pub fn release(
        self,
        commands: &mut Commands,
        id: Entity,
        driver: &mut Driver,
        revenue: f32,
        left: &mut MessageWriter<DriverLeftEvent>,
    ) {
        if self == Self::Assisted {
            commands.entity(id).try_insert(MeteredDeparture(revenue));
            return;
        }
        if self == Self::Normal {
            driver.state = DriverState::Leaving;
        }
        left.write(driver.departure(id, revenue));
    }
}

/// The meter closes at the agreed price, even when the driver subsequently
/// needs assistance. Keep the receipt until the actual departure so a change
/// of tariff or the end of the day cannot settle the same kWh a second time.
#[derive(Component)]
pub struct MeteredDeparture(f32);

pub fn finish_assisted_departures(
    mut commands: Commands,
    mut drivers: Query<(Entity, &mut Driver, &MeteredDeparture), Without<ConnectorOperation>>,
    mut left: MessageWriter<DriverLeftEvent>,
) {
    for (id, mut driver, receipt) in &mut drivers {
        driver.state = DriverState::Leaving;
        left.write(driver.departure(id, receipt.0));
        commands.entity(id).try_remove::<MeteredDeparture>();
    }
}
