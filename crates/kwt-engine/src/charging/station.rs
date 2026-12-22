//! Deliver the power allocated by dispatch. Apply contact wear before
//! handing the visit back to the host for settlement and presentation.
use crate::{
    charger::{CableMotion, Charger},
    driver::{Driver, DriverState, VehicleType},
    grid::TileContent,
    lifecycle::Parking,
    session::{ChargeStep, ClosingReading, OutletReceipt, Progress},
    site::BelongsToSite,
};
use bevy::{ecs::system::SystemParam, prelude::*};

pub fn berth(x: i32, y: i32, width: i32, height: i32) -> Transform {
    // Same four metre grid as the 3D world. All marina slips face land.
    Transform::from_xyz(
        (2 * x + 1 - width) as f32 * 2.,
        0.,
        (height - 2 * y - 1) as f32 * 2.,
    )
    .with_rotation(Quat::from_rotation_y(std::f32::consts::PI))
}

pub trait DeliverySite {
    fn parking(&self) -> Parking<'_>;
    /// The pending dispatch fixes the retail rate. Hosts running isolated
    /// charging steps can supply their own rate when the meter is empty.
    fn retail_rate(&self, end: f32, seconds: f32) -> f32;
}

pub struct DeliveryTick<'a> {
    pub seconds: f32,
    pub end: f32,
    pub closed: bool,
    pub waves: Option<&'a dyn CableMotion>,
}

pub struct OutletUpdate<'a, O, F> {
    pub driver_entity: Entity,
    pub charger_entity: Entity,
    pub driver: &'a mut Driver,
    pub charger: &'a mut Charger<O>,
    pub contract: Option<&'a F>,
    pub progress: Progress,
}

/// F is a host's optional contract marker. A contracted driver is billed
/// at the agreed rate at settlement, independently of the retail meter.
#[derive(SystemParam)]
pub struct StationCharging<'w, 's, O: Send + Sync + 'static, F: Component> {
    drivers: Query<
        'w,
        's,
        (
            Entity,
            &'static mut Driver,
            &'static BelongsToSite,
            Option<&'static F>,
        ),
    >,
    chargers: Query<'w, 's, (&'static mut Charger<O>, &'static BelongsToSite)>,
}

impl<O: Send + Sync + 'static, F: Component> StationCharging<'_, '_, O, F> {
    pub fn run<S: DeliverySite>(
        &mut self,
        site: &mut S,
        tick: DeliveryTick,
        blocked: impl Fn(Entity) -> bool,
        mut observe: impl FnMut(&mut S, OutletUpdate<O, F>),
    ) {
        let site_id = site.parking().id;
        for (driver_entity, mut driver, owner, contract) in &mut self.drivers {
            if driver.state != DriverState::Charging || owner.site_id != site_id {
                continue;
            }
            let Some((charger_entity, mut charger)) = driver.assigned_charger.and_then(|e| {
                let (unit, tag) = self.chargers.get_mut(e).ok()?;
                (tag.site_id == site_id).then_some((e, unit))
            }) else {
                driver.lost_outlet();
                continue;
            };
            let spec = charger.rack_spec();
            let step = ChargeStep {
                mode: charger.charger_type,
                allocated_kw: charger.allocated_power_kw,
                rated_kw: spec.rated_kw * spec.efficiency,
                seconds: tick.seconds,
                interrupted: charger.connectors.interrupted,
                faulted: charger
                    .current_fault
                    .is_some_and(|fault| fault.stops_charging())
                    || charger.is_restarting(),
                closed: tick.closed,
                servicing: blocked(charger_entity),
                operational: charger.can_deliver_power(),
            };
            let mut progress = driver.advance_charge(step, || {
                contract
                    .is_none()
                    .then(|| site.retail_rate(tick.end, tick.seconds))
            });
            match &progress {
                Progress::Paused => continue,
                Progress::Interrupted => {}
                Progress::Delivered(delivery) => {
                    charger.requested_power_kw = driver.requested_kw(&*charger);
                    charger.current_power_kw = delivery.power_kw;
                    charger.apply_contact_load(delivery.energy_kwh, delivery.power_kw);
                    // A connected boat flexes the cable even at zero power.
                    if driver.vehicle_type == VehicleType::Speedboat
                        && let Some((x, y)) = driver.assigned_bay
                        && let Some(waves) = tick.waves
                    {
                        let grid = site.parking().grid;
                        if grid.get_content(x, y) == TileContent::BoatSlip {
                            charger.apply_wave_load(
                                waves,
                                berth(x, y, grid.width, grid.height),
                                delivery.connected_fraction,
                            );
                        }
                    }
                    if delivery.gave_up {
                        // Account for the last interval above, then use the
                        // same partial sale path in both hosts.
                        charger.connectors.interrupted = true;
                        progress = Progress::Interrupted;
                    } else if driver.state == DriverState::LeftAngry {
                        charger.stop_session();
                    }
                }
            }
            observe(
                site,
                OutletUpdate {
                    driver_entity,
                    charger_entity,
                    driver: &mut driver,
                    charger: &mut charger,
                    contract,
                    progress,
                },
            );
        }
    }
}

impl<O> Charger<O> {
    /// Freeze the outlet reading before releasing the cable. Company and
    /// site accounts consume the same kWh, amount and interruption flag.
    pub fn close_meter(
        &mut self,
        driver: &mut Driver,
        time: f32,
        price: f32,
        contract: Option<(&str, f32)>,
    ) -> &OutletReceipt {
        let interrupted = std::mem::take(&mut self.connectors.interrupted);
        let receipt = driver.receipt(
            ClosingReading {
                previous_serial: self.receipt.as_ref().map_or(0, |r| r.serial),
                opened_at: self.opened_at.take().unwrap_or(time),
                opening_kwh: self.total_energy_delivered_kwh,
                head: self.last_head(),
                interrupted,
            },
            price,
            contract,
        );
        driver.settle();
        self.stop_session();
        // The opening reading above excludes this sale. Advance physical
        // totals once, including partial delivery on an interruption.
        self.total_energy_delivered_kwh += receipt.energy_kwh;
        self.energy_delivered_kwh_today += receipt.energy_kwh;
        self.total_revenue += receipt.revenue;
        if !interrupted {
            self.session_count += 1;
        }
        self.receipt.insert(receipt)
    }
}
