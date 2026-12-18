//! Resume each active visit once. From this point on it uses the same
//! dispatch, payment, connector release and Northstar departure as an arrival.
use super::{Pending, Position, Row};
use bevy::prelude::*;
use bevy_northstar::prelude::{AgentPos, Blocking};
use kilowatt_tycoon::{
    components::{
        BelongsToSite, Charger, ConnectorOperation, Driver, DriverState, FaultType, MovementPhase,
        PlugPhase, SeveredCable, VehicleFootprint, VehicleMovement, VehicleType,
    },
    hooks::ChargerIndex,
    resources::*,
};
use kwt_engine::control::OutletControl;

// Read back the spawned entities after deferred commands run. Keep CSMS
// identifiers out of this receipt. The launcher joins by the original slot.
#[derive(serde::Serialize)]
struct Installed {
    slot: usize,
    pad: super::Cell,
    leads: Vec<&'static str>,
    engaged: Option<usize>,
    vehicle: Option<VehicleType>,
    fault: Option<FaultType>,
    fault_head: Option<usize>,
}

#[cfg(test)]
#[derive(Resource)]
pub(super) struct Receipt(pub serde_json::Value);

fn publish(world: &mut World, installed: Vec<(usize, super::Cell, Entity, Option<Entity>)>) {
    let receipt: Vec<_> = installed
        .into_iter()
        .filter_map(|(slot, pad, cabinet, driver)| {
            let charger = world.get::<Charger>(cabinet)?;
            let leads = charger.lead_set();
            let vehicle = driver
                .and_then(|entity| world.get::<Driver>(entity))
                .filter(|driver| driver.assigned_charger == Some(cabinet))
                .map(|driver| driver.vehicle_type);
            Some(Installed {
                slot,
                pad,
                leads: (0..leads.count())
                    .map(|i| leads.standard(i).name())
                    .collect(),
                engaged: charger.connectors.engaged,
                vehicle,
                fault: charger.current_fault,
                fault_head: charger
                    .connectors
                    .damaged_head
                    .or_else(|| charger.connectors.jammed.then_some(charger.last_head())),
            })
        })
        .collect();
    #[cfg(target_arch = "wasm32")]
    if let Some(window) = web_sys::window()
        && js_sys::Reflect::has(&window, &"kwSiteOpening".into()).unwrap_or(false)
        && let Ok(json) = serde_json::to_string(&receipt)
    {
        let _ = js_sys::Reflect::set(&window, &"kwSiteReport".into(), &json.into());
    }
    #[cfg(test)]
    world.insert_resource(Receipt(serde_json::to_value(receipt).unwrap()));
    #[cfg(not(any(test, target_arch = "wasm32")))]
    drop(receipt);
}

pub(super) fn resume(
    mut commands: Commands,
    pending: Res<Pending>,
    sites: Res<MultiSiteManager>,
    index: Res<ChargerIndex>,
    clock: Res<GameClock>,
    mut chargers: Query<&mut Charger>,
) {
    let Some(site) = sites.get_site(pending.site) else {
        return;
    };
    let Some(root) = site.root_entity else { return };
    let mut installed = Vec::with_capacity(pending.cabinets.len());
    for (pos, row) in &pending.cabinets {
        let Some(id) = index.get_by_position(site.id, pos.pad.0, pos.pad.1) else {
            continue;
        };
        let Ok(mut unit) = chargers.get_mut(id) else {
            continue;
        };
        // The same control component used by the simulator limits this
        // cabinet across visits, without supervising or authorizing starts.
        if let Some(kw) = row.limit_kw {
            commands.entity(id).insert(OutletControl {
                ceiling_kw: Some(kw),
                ..default()
            });
        }
        let driver = row.restore(site, *pos, id, &mut unit, clock.total_game_time);
        if unit.current_fault == Some(FaultType::CableDamage) {
            commands.entity(id).insert(SeveredCable);
        }
        let Some(driver) = driver else {
            installed.push((row.slot, pos.pad, id, None));
            continue;
        };
        let (x, y) = pos.bay;
        let point = SiteGrid::grid_to_world(x, y);
        let vehicle = commands
            .spawn((
                ChildOf(root),
                BelongsToSite::new(site.id),
                AgentPos(UVec3::new(x as u32, y as u32, 0)),
                Blocking,
                VehicleFootprint {
                    length_tiles: driver.vehicle_type.footprint_length_tiles(),
                },
                VehicleMovement {
                    phase: MovementPhase::Parked,
                    waypoints: vec![point],
                    ..default()
                },
                Transform::from_translation(point.extend(1.)),
                Visibility::Inherited,
                driver,
            ))
            .id();
        if unit.connectors.jammed {
            commands.entity(vehicle).insert(ConnectorOperation {
                charger: id,
                phase: PlugPhase::Stuck,
            });
        }
        installed.push((row.slot, pos.pad, id, Some(vehicle)));
    }
    commands.queue(move |world: &mut World| publish(world, installed));
    commands.remove_resource::<Pending>();
}

impl Row {
    fn restore(
        &self,
        site: &SiteState,
        pos: Position,
        cabinet: Entity,
        unit: &mut Charger,
        time: f32,
    ) -> Option<Driver> {
        // Keep the grid's unique ID. Hooks and protocol feeds index it.
        unit.name.clone_from(&self.uid);
        unit.max_power_kw = self.rating();
        unit.rated_power_kw = self.rating();
        let head = self.head(unit);
        let visit_limit = match self.status.as_str() {
            "CHARGING" => match (self.kw, self.lead_kw) {
                (Some(kw), Some(lead)) => Some(kw.min(lead)),
                (a, b) => a.or(b),
            },
            // An occupied bay can have no energy transfer. Keep its vehicle
            // and lead until the game's normal zero-power departure.
            "OCCUPIED" | "SUSPENDED" | "FINISHED" => Some(0.),
            "AVAILABLE" => return None,
            "OUTOFORDER" => {
                let fault = self.fault.unwrap_or(FaultType::CableDamage);
                unit.current_fault = Some(fault);
                unit.fault_occurred_at = Some(time);
                unit.fault_is_detected = true;
                unit.fault_discovered = true;
                unit.fault_detected_at = Some(time);
                if matches!(fault, FaultType::CableDamage | FaultType::CableTheft) {
                    unit.connectors.damaged_head = Some(head);
                }
                if fault != FaultType::StuckConnector {
                    return None;
                }
                Some(0.)
            }
            _ => {
                unit.is_disabled = true;
                return None;
            }
        };

        let plug = unit.lead_set().standard(head);
        let kind = self.vehicle(site, pos.bay);
        let (vehicle_type, inlet) = [kind, VehicleType::Sedan, VehicleType::Semi]
            .into_iter()
            .filter(|v| v.is_compatible_with(unit.charger_type))
            .find_map(|v| Some((v, v.inlet_for(plug)?)))?;
        let mut driver = Driver {
            id: format!("opening_{}", self.slot),
            evcc_id: generate_evcc_mac(&mut rand::rng()),
            vehicle_name: vehicle_type.sprite_name().replace('_', " "),
            vehicle_type,
            inlet: Some(inlet),
            assigned_bay: Some(pos.bay),
            assigned_charger: Some(cabinet),
            state: DriverState::Charging,
            ..default()
        };
        driver.resume_charge(
            self.kwh.unwrap_or_default(),
            self.soc.map(|p| p / 100.),
            self.target_soc.map(|p| p / 100.),
            self.capacity_kwh,
            visit_limit,
        );
        // The existing 3D handling system recognizes an already charging
        // driver and takes ownership of the mated lead on its first frame.
        unit.mate_connector(head, site.service_strategy.maintenance_investment);
        if unit.current_fault == Some(FaultType::StuckConnector) {
            // A stuck visit has already closed its meter. The standard
            // rescue and disconnection systems own it from here on.
            unit.connectors.jammed = true;
            driver.state = DriverState::Complete;
            return Some(driver);
        }
        unit.is_charging = true;
        unit.session_start_game_time = Some(time);
        unit.requested_power_kw = driver.requested_kw(unit);
        Some(driver)
    }
}
