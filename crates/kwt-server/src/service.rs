//! Supply booked rates and authorize a local dispatch after network travel.
use super::*;
use kwt_engine::driver::Model;
use kwt_engine::{
    headless::{AgreedRate, LabourPercent, StationPhase},
    technician::{RepairRequest, Technician},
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
    /// Book a field visit with the one network technician. Both a game
    /// player and an authorized host use these same calendar operations.
    pub fn dispatch_repair(
        &mut self,
        charger: ChargerId,
        incident: u64,
        priority: u8,
    ) -> Result<CommandStatus, &'static str> {
        let site = charger.location.0;
        let outlet = self
            .sites
            .get(&site)
            .ok_or("unknown site")?
            .outlet_index(charger)?;
        let id = format!("repair-{site}-{incident}");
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
            operations::Status::Requested
                | operations::Status::NeedsRetry
                | operations::Status::Reschedule
        ) {
            return Err("incident already assigned");
        }
        let revision = order.revision;
        self.apply(&Command::Dispatch {
            id,
            revision,
            window: Some((self.tick, self.tick.saturating_add(DAY))),
        })?;
        Ok(CommandStatus::Pending)
    }
}
