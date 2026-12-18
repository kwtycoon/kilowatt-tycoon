//! Reuse the campaign's on-site dispatch, Northstar walk, access checks,
//! repair and parts guard. Only the network may start a trip.
use super::*;
use crate::components::Technician;
use crate::events::{
    ChargerFaultResolvedEvent, RepairCompleteEvent, RepairFailedEvent, TechnicianDispatchEvent,
};
use std::collections::BTreeMap;

#[derive(Resource, Default)]
struct Contracts(BTreeMap<String, f32>);

pub(super) fn install(app: &mut App) {
    app.init_resource::<RepairRequestRegistry>()
        .init_resource::<TechnicianApproach>()
        .init_resource::<Contracts>()
        .add_message::<TechnicianDispatchEvent>()
        .add_message::<RepairCompleteEvent>()
        .add_message::<RepairFailedEvent>()
        .add_message::<ChargerFaultResolvedEvent>()
        .add_systems(
            Update,
            (
                (
                    sync_viewed_technician_avatar_system,
                    walk,
                    technician_arrival_detection,
                    cleanup_exited_technicians,
                    recover_orphaned_leaving_technician_system,
                )
                    .chain()
                    .in_set(GameSystemSet::MovementUpdate),
                (
                    reconcile_repair_requests_system,
                    dispatch_technician_system,
                    technician_travel_system,
                    technician_repair_system,
                )
                    .chain()
                    .in_set(GameSystemSet::ActionExecution),
                bind_contracts
                    .after(driver_spawn_system)
                    .in_set(GameSystemSet::DriverSpawn),
            ),
        );
}

fn bind_contracts(
    mut commands: Commands,
    drivers: Query<(Entity, &Driver), Added<Driver>>,
    mut contracts: ResMut<Contracts>,
) {
    for (e, d) in &drivers {
        if let Some(price) = contracts.0.remove(&d.id) {
            commands.entity(e).insert(FleetVehicle {
                contract_id: d.id.clone(),
                company_color: Color::WHITE,
                contracted_price_per_kwh: price,
                service_from: 0.,
                outcome_recorded: false,
            });
        }
    }
}

impl Station {
    pub(super) fn fleet(&mut self, id: String, rate: f32, kwh: f32) {
        let world = self.app.world_mut();
        world.resource_mut::<Contracts>().0.insert(id.clone(), rate);
        let mut sites = world.resource_mut::<MultiSiteManager>();
        sites
            .active_site_mut()
            .unwrap()
            .driver_schedule
            .drivers
            .push(DriverData {
                evcc_id: Some(format!("ABCD{:08X}", crc32fast::hash(id.as_bytes()))),
                id,
                vehicle: VehicleType::Sedan,
                inlet: Some(ConnectorStandard::Ccs1),
                vehicle_name: "Fleet".into(),
                arrival_time: 0.,
                target_charger: None,
                patience: PatienceLevel::High,
                charge_needed_kwh: kwh,
                notes: String::new(),
            });
    }

    pub(super) fn incident(&self, outlet: usize) -> Option<u64> {
        let id = self.entity(outlet).ok()?;
        let w = self.app.world();
        let request = w
            .resource::<RepairRequestRegistry>()
            .active_for_charger(id)?;
        request
            .matches_charger(w.get::<Charger>(id)?, self.site().id)
            .then_some(request.id.0)
    }

    pub(super) fn send_worker(&mut self, outlet: usize, incident: u64) -> Result<(), &'static str> {
        let e = self.entity(outlet)?;
        if self.incident(outlet) != Some(incident) {
            return Err("incident no longer active");
        }
        let site = self.site().id;
        let world = self.app.world_mut();
        let mut tech = world.resource_mut::<TechnicianState>();
        if !tech.is_available() {
            return Err("worker busy");
        }
        // The coordinator already advanced inter-site travel. The existing
        // dispatch system quotes zero transfer when at this property.
        tech.current_site_id = Some(site);
        let charger_id = world.get::<Charger>(e).unwrap().id.clone();
        world.write_message(TechnicianDispatchEvent {
            request_id: RepairRequestId(incident),
            charger_entity: e,
            charger_id,
        });
        Ok(())
    }

    pub(super) fn technician(&self) -> &TechnicianState {
        self.app.world().resource::<TechnicianState>()
    }

    pub(super) fn worker_position(&mut self) -> Option<[f32; 2]> {
        let w = self.app.world_mut();
        w.query_filtered::<&Transform, With<Technician>>()
            .iter(w)
            .next()
            .map(|t| t.translation.truncate().to_array())
    }
}

// The headless host uses the site's driveable tiles for the final approach.
fn walk(crew: kwt_engine::technician::Pedestrians, sites: Res<MultiSiteManager>) {
    let grid = &sites.active_site().unwrap().grid;
    crew.advance(|n| {
        grid.get_tile(n.x, n.y)
            .is_some_and(|tile| tile.content.is_driveable())
    });
}
