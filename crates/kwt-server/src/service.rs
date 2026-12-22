//! Supply booked rates and authorize a local dispatch after network travel.
use super::*;
use kwt_engine::driver::Model;
use kwt_engine::{
    headless::{AgreedRate, LabourPercent, StationPhase},
    technician::{Booking, RepairRequest, RepairResolution, ServiceCall, Technician},
};
use std::collections::BTreeMap;

#[derive(Clone, Resource, Default, Serialize, Deserialize)]
pub(super) struct Contracts(BTreeMap<String, f32>);

pub(super) fn install(app: &mut App) {
    app.init_resource::<Contracts>().add_systems(
        Update,
        bind_contracts
            .after(StationPhase::Spawn)
            .in_set(GameSystemSet::DriverSpawn),
    );
}

fn bind_contracts(
    mut commands: Commands,
    drivers: Query<(Entity, &Driver), Added<Driver>>,
    mut contracts: ResMut<Contracts>,
) {
    for (e, d) in &drivers {
        if let Some(price) = contracts.0.remove(&d.id) {
            commands.entity(e).insert(AgreedRate {
                id: d.id.clone(),
                price,
            });
        }
    }
}

/// The car that serves every booking and contract.
pub(super) fn fleet_car() -> &'static Model {
    Model::typical(VehicleType::Sedan)
}

impl Station {
    pub(super) fn fleet(&mut self, id: String, rate: f32, kwh: f32) {
        let world = self.engine.world_mut();
        world.resource_mut::<Contracts>().0.insert(id.clone(), rate);
        world
            .resource_mut::<StationSite>()
            .arrivals
            .drivers
            .push(DriverData {
                max_charge_kw: None,
                arrival_soc: None,
                evcc_id: Some(format!("ABCD{:08X}", crc32fast::hash(id.as_bytes()))),
                id,
                vehicle: VehicleType::Sedan,
                inlet: Some(ConnectorStandard::Ccs1),
                vehicle_name: fleet_car().name.into(),
                arrival_time: 0.,
                target_charger: None,
                patience: PatienceLevel::High,
                charge_needed_kwh: kwh,
                notes: String::new(),
            });
    }

    fn active_request(&self, id: Entity) -> Option<&RepairRequest<LabourPercent>> {
        let w = self.engine.world();
        let request = w.resource::<StationRepairs>().active_for_charger(id)?;
        request
            .matches_charger(w.get::<Charger>(id)?, self.site().id)
            .then_some(request)
    }

    pub fn incident(&self, outlet: usize) -> Option<u64> {
        Some(self.active_request(self.entity(outlet).ok()?)?.id.0)
    }

    /// A missed booking cannot hold a healthy cabinet out of service.
    /// Fault repairs keep their original request for later approval.
    pub(super) fn release_service(&mut self, id: RepairRequestId) {
        let now = self.tick() as f32 / HZ as f32;
        let repairs = self.world().resource::<StationRepairs>();
        let Some(request) = repairs
            .get(id)
            .filter(|r| r.service.is_some() && r.status == RepairRequestStatus::OpenDiscovered)
        else {
            return;
        };
        let entity = request.charger_entity;
        self.world_mut().resource_mut::<StationRepairs>().resolve(
            id,
            now,
            RepairResolution::Cancelled,
        );
        if let Some(mut c) = self.world_mut().get_mut::<Charger>(entity)
            && c.connectors.callout == Some(id)
        {
            c.connectors.callout = None;
            c.rack.revision = c.rack.revision.wrapping_add(1);
        }
        if let Some(index) =
            (0..self.observations().outlets.len()).find(|&index| self.entity(index) == Ok(entity))
        {
            self.sync_outlet(index, entity);
        }
    }

    pub(super) fn send_worker(&mut self, outlet: usize, incident: u64) -> Result<(), &'static str> {
        let job = self
            .active_request(self.entity(outlet)?)
            .filter(|r| r.id.0 == incident)
            .ok_or("incident no longer active")?
            .dispatch();
        let site = self.site().id;
        let world = self.engine.world_mut();
        let mut tech = world.resource_mut::<TechnicianState>();
        if !tech.is_available() {
            return Err("worker busy");
        }
        // The coordinator already advanced inter-site travel. The existing
        // dispatch system quotes zero transfer when at this property.
        tech.current_site_id = Some(site);
        world.write_message(job);
        Ok(())
    }

    pub(super) fn technician(&self) -> &TechnicianState {
        self.engine.world().resource::<TechnicianState>()
    }

    pub(super) fn worker_position(&mut self) -> Option<[f32; 2]> {
        let w = self.engine.world_mut();
        w.query_filtered::<&Transform, With<Technician>>()
            .iter(w)
            .next()
            .map(|t| t.translation.truncate().to_array())
    }
}

impl Network {
    /// Reserve the live cabinet and the shared worker together. Prices come
    /// from Company, never from a client-supplied parts list or duration.
    pub fn book_service(
        &mut self,
        charger: ChargerId,
        estimate: ServiceCall<LabourPercent>,
    ) -> Result<CommandStatus, &'static str> {
        let site = charger.location;
        let station = self.sites.get_mut(&site.0).ok_or("unknown site")?;
        let outlet = station.outlet_index(charger)?;
        let view = &station.observations().outlets[outlet];
        if view.contact.is_some() || view.reservation.is_some() || view.withdrawing {
            return Err("bay occupied");
        }
        let entity = station.entity(outlet)?;
        let now = self.tick as f32 / HZ as f32;
        let request = station
            .world_mut()
            .resource_scope(|w, mut registry: Mut<StationRepairs>| {
                let mut c = w.get_mut::<Charger>(entity)?;
                if c.customer_blocks_work(None) || c.reserved_for_service() || c.is_restarting() {
                    return None;
                }
                registry.reserve_service(
                    &mut c,
                    Booking {
                        entity,
                        site,
                        request: None,
                        estimate,
                        occupied: false,
                    },
                    now,
                )
            })
            .ok_or("service unavailable")?;
        let result = self.dispatch_repair(charger, request.0, 1);
        if result.is_err() {
            self.sites
                .get_mut(&site.0)
                .unwrap()
                .release_service(request);
        }
        self.refresh_charger(charger)?;
        result
    }

    /// Book a field visit with the one network technician within the next
    /// day. Both a game player and an authorized host use these same
    /// calendar operations.
    pub fn dispatch_repair(
        &mut self,
        charger: ChargerId,
        incident: u64,
        priority: u8,
    ) -> Result<CommandStatus, &'static str> {
        let window = (self.tick, self.tick.saturating_add(DAY));
        self.schedule_repair(charger, incident, priority, window)
    }

    /// Book a field visit that may start from `window.0` up to `window.1`,
    /// both network ticks. A window that has ended, or that the technician
    /// cannot reach, is refused and files no order. A cancelled booking can
    /// be made again.
    pub fn schedule_repair(
        &mut self,
        charger: ChargerId,
        incident: u64,
        priority: u8,
        (from, to): (u64, u64),
    ) -> Result<CommandStatus, &'static str> {
        use operations::Status::{Cancelled, NeedsRetry, Requested, Reschedule};
        if from > to || to < self.tick {
            return Err("invalid window");
        }
        let site = charger.location.0;
        let outlet = self
            .sites
            .get(&site)
            .ok_or("unknown site")?
            .outlet_index(charger)?;
        let id = format!("repair-{site}-{incident}");
        // Approval and rebooking reuse the original order. The player can
        // take over a host's job without knowing its original priority.
        let priority = match self.calendar.orders.get(&id) {
            Some(order) if matches!(order.status, NeedsRetry | Reschedule | Cancelled) => {
                order.priority
            }
            _ => priority,
        };
        let filed = self.calendar.orders.contains_key(&id);
        self.apply(&Command::Order {
            id: id.clone(),
            site,
            outlet,
            incident,
            priority,
        })?;
        let order = &self.calendar.orders[&id];
        if !matches!(
            order.status,
            Requested | NeedsRetry | Reschedule | Cancelled
        ) {
            return Err("incident already assigned");
        }
        let revision = order.revision;
        let booked = self.apply(&Command::Dispatch {
            id: id.clone(),
            revision,
            window: Some((from, to)),
        });
        if booked.is_err() && !filed {
            self.calendar.orders.remove(&id);
        }
        booked?;
        Ok(CommandStatus::Pending)
    }
}
