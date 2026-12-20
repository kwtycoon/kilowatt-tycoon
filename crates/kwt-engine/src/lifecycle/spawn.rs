//! Admission and routing for scheduled, generated and contracted traffic.
use super::*;
use crate::{
    driver::{ConnectorOperation, DriverMood, Model, VehicleMovement, VehicleType},
    traffic::VehicleFootprint,
};
use bevy::ecs::system::SystemParam;
use bevy_northstar::prelude::*;

use rand::Rng;
/// Generate a 12-character lowercase hex string resembling a MAC address (e.g. `0a324bef89cd`).
pub fn generate_evcc_mac(rng: &mut impl Rng) -> String {
    let bytes: [u8; 6] = rng.random();
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Only scripted hosts install a repeatable stream for bay ties and roaming.
#[derive(Resource)]
pub struct ScriptRandom(pub rand_chacha::ChaCha12Rng);

/// Northstar rebuilds its blocking map once per pathfinding tick. A fleet
/// arrival can already be at the entrance before that map is refreshed.
pub type RoadTraffic<'w, 's> = Query<
    'w,
    's,
    (
        &'static AgentPos,
        &'static VehicleFootprint,
        &'static BelongsToSite,
        Option<&'static Driver>,
    ),
>;

pub fn entry_is_blocked(site: Parking, blocking: &BlockingMap, vehicles: &RoadTraffic) -> bool {
    access_blocked(site, blocking, vehicles, site.grid.entry_pos)
}

pub fn access_blocked(
    site: Parking,
    blocking: &BlockingMap,
    vehicles: &RoadTraffic,
    (x, y): (i32, i32),
) -> bool {
    let entry = UVec3::new(x as u32, y as u32, 0);
    blocking.0.contains_key(&entry)
        || vehicles.iter().any(|(pos, footprint, owner, driver)| {
            let d = pos.0.x.abs_diff(entry.x) + pos.0.y.abs_diff(entry.y);
            let gap = driver.map_or(f32::from(footprint.length_tiles) + 0.5, |d| {
                d.vehicle_type.following_gap_tiles()
            });
            // A boat called out of the holding pocket sweeps its stern
            // through the entrance before completing the merge.
            let reversing = driver.is_some_and(|v| {
                v.vehicle_type == VehicleType::Speedboat && v.waiting_tile.is_none()
            }) && pos.0.x.abs_diff(entry.x) <= 1
                && pos.0.y < entry.y
                && entry.y - pos.0.y <= 3;
            owner.site_id == site.id && ((d as f32) < gap || reversing)
        })
}

#[derive(SystemParam)]
pub struct Entrance<'w, 's, O: Send + Sync + 'static> {
    commands: Commands<'w, 's>,
    drivers: Query<
        'w,
        's,
        (
            &'static Driver,
            &'static BelongsToSite,
            Has<ConnectorOperation>,
        ),
        With<AgentPos>,
    >,
    pub chargers:
        Query<'w, 's, (Entity, &'static Charger<O>, &'static BelongsToSite), Without<Driver>>,
    arrived: MessageWriter<'w, DriverArrivedEvent>,
    blocking: Res<'w, BlockingMap>,
    traffic: RoadTraffic<'w, 's>,
    index: Res<'w, ChargerIndex>,
    holds: Option<Res<'w, crate::control::VisitHolds>>,
}

pub struct Lot<'a> {
    parking: Parking<'a>,
    root: Option<Entity>,
    bays: Vec<(i32, i32, ChargerPadType)>,
    occupied: Vec<Tile>,
    waiting: Vec<Tile>,
}

#[derive(Debug, PartialEq)]
pub enum Admission {
    Incompatible,
    Blocked,
    Spawned,
}

impl<O: Send + Sync + 'static> Entrance<'_, '_, O> {
    /// Take one snapshot per entrance tick. Deferred spawns become visible
    /// to the next system, so admit at most one vehicle from this snapshot.
    pub fn lot<'a>(
        &self,
        parking: Parking<'a>,
        root: Option<Entity>,
        capacity: usize,
        shared_entry: bool,
        seeded: bool,
    ) -> Option<Lot<'a>> {
        let mut bays = parking.grid.get_charger_bays();
        if bays.is_empty()
            || (shared_entry && entry_is_blocked(parking, &self.blocking, &self.traffic))
        {
            return None;
        }
        if seeded {
            bays.sort_by_key(|&(x, y, _)| (x, y));
        }
        let mut occupied = Vec::new();
        let mut waiting = Vec::new();
        let mut count = 0;
        for (driver, owner, handling) in &self.drivers {
            if owner.site_id != parking.id {
                continue;
            }
            count += 1;
            if driver.reserves_bay(handling) {
                occupied.extend(driver.assigned_bay);
            }
            if !matches!(
                driver.state,
                DriverState::Leaving | DriverState::LeftAngry | DriverState::Complete
            ) {
                waiting.extend(driver.waiting_tile);
            }
        }
        if count >= capacity {
            return None;
        }
        parking.reserve_service_bays(&self.chargers, &mut occupied);
        Some(Lot {
            parking,
            root,
            bays,
            occupied,
            waiting,
        })
    }
    fn unit(&self, parking: Parking, bay: Tile) -> Option<(Entity, &Charger<O>)> {
        let entity = parking.charger_at_bay(&self.index, bay)?;
        let (_, unit, owner) = self.chargers.get(entity).ok()?;
        (owner.site_id == parking.id).then_some((entity, unit))
    }
    /// Skip unsupported scheduled vehicles. A blocked entrance leaves the
    /// current booking due, and a successful spawn consumes this frame.
    pub fn scheduled<B: Bundle>(
        &mut self,
        lot: &Lot,
        schedule: &mut DriverSchedule,
        now: f32,
        mut scripted: Option<&mut ScriptRandom>,
        mut record: impl FnMut(VehiclePort, bool),
        extra: impl Fn() -> B,
    ) -> Option<Admission> {
        while let Some(data) = schedule.drivers.get(schedule.next_driver_index) {
            if data.arrival_time > now {
                break;
            }
            let result = self.admit(
                lot,
                data,
                schedule.plans.get(&data.id).copied(),
                || {
                    scripted
                        .as_mut()
                        .map_or_else(rand::random, |r| rand::Rng::random(&mut r.0))
                },
                extra(),
            );
            if result == Admission::Blocked {
                return Some(result);
            }
            record(data.port(), result == Admission::Spawned);
            schedule.plans.remove(&data.id);
            schedule.next_driver_index += 1;
            if result == Admission::Spawned {
                return Some(result);
            }
        }
        None
    }

    pub fn retail(
        &mut self,
        lot: &Lot,
        data: &DriverData,
        draw: impl FnMut() -> f32,
        extra: impl Bundle,
    ) -> Admission {
        self.admit(lot, data, None, draw, extra)
    }

    fn admit(
        &mut self,
        lot: &Lot,
        data: &DriverData,
        plan: Option<crate::driver::ChargePlan>,
        mut draw: impl FnMut() -> f32,
        extra: impl Bundle,
    ) -> Admission {
        let port = data.port();
        let compatible = lot.parking.compatible(&lot.bays, port);
        if compatible.is_empty() {
            return Admission::Incompatible;
        }
        let grid = lot.parking.grid;
        let entry = grid.vehicle_entry(data.vehicle);
        let Some(root) = lot.root else {
            return Admission::Blocked;
        };
        if access_blocked(lot.parking, &self.blocking, &self.traffic, entry) {
            return Admission::Blocked;
        }
        let held = self.holds.as_ref().and_then(|holds| {
            holds
                .0
                .iter()
                .find_map(|(&unit, owner)| (owner == &data.id).then_some(unit))
        });
        let requested = held.or_else(|| {
            data.target_charger
                .as_deref()
                .and_then(|id| self.index.get_by_id(lot.parking.id, id))
        });
        // Rank only on advertised power. Preserve the order and number of
        // seeded draws, even when a later pad is the requested charger.
        let mut best = None;
        for &bay in &compatible {
            if lot.occupied.contains(&bay) {
                continue;
            }
            let unit = self.unit(lot.parking, bay);
            if let Some((entity, _)) = unit
                && self
                    .holds
                    .as_ref()
                    .is_some_and(|h| !h.allows(entity, &data.id))
            {
                continue;
            }
            if let Some((e, c)) = unit
                && requested == Some(e)
            {
                best = Some((bay, c.rated_power_kw));
                break;
            }
            let score = unit.map_or(0., |(_, c)| c.rated_power_kw) + draw() * 0.01;
            if best.is_none_or(|(_, s)| score > s) {
                best = Some((bay, score));
            }
        }
        let bay = best.map(|(bay, _)| bay);
        let waiting = bay
            .is_none()
            .then(|| grid.find_waiting_tile(&lot.waiting, &lot.occupied, &compatible))
            .flatten();
        let through = bay.is_none() && waiting.is_none();
        let angry = through && draw() < 0.2;
        let mut driver = Driver {
            id: data.id.clone(),
            evcc_id: data
                .evcc_id
                .clone()
                .unwrap_or_else(|| generate_evcc_mac(&mut rand::rng())),
            vehicle_name: data.vehicle_name.clone(),
            vehicle_type: data.vehicle,
            inlet: Some(port.inlet),
            patience_level: data.patience,
            patience: data.patience.initial_patience(),
            arrival_soc: data.arrival_soc,
            charge_needed_kwh: data.charge_needed_kwh,
            max_charge_kw: data.max_charge_kw,
            plan,
            target_charger_id: data.target_charger.clone(),
            assigned_bay: bay,
            waiting_tile: waiting,
            state: DriverState::Arriving,
            is_roaming: !through && draw() < 0.25,
            ..default()
        };
        driver.fit_battery();
        if through {
            driver.state = if angry {
                DriverState::LeftAngry
            } else {
                DriverState::Leaving
            };
            driver.mood = if angry {
                DriverMood::Angry
            } else {
                DriverMood::Neutral
            };
        }
        let movement = VehicleMovement {
            speed: 100. + driver.id.len() as f32 * 5.,
            phase: if through {
                MovementPhase::DepartingHappy
            } else {
                MovementPhase::Arriving
            },
            ..default()
        };
        spawn_vehicle(
            &mut self.commands,
            &mut self.arrived,
            Approach {
                root,
                site: lot.parking.id,
                entry,
                exit: grid.vehicle_exit(data.vehicle),
                movement,
            },
            driver,
            extra,
        );
        Admission::Spawned
    }

    /// Contracts can dispatch another vehicle, or another inlet, before it
    /// leaves the depot.
    pub fn convoy(
        &mut self,
        lot: &Lot,
        mut driver: Driver,
        remaining: u32,
        speed: f32,
        extra: impl Bundle,
    ) -> bool {
        let Some(root) = lot.root else { return false };
        let kind = driver.vehicle_type;
        let Some((port, bays)) = std::iter::once(driver.port())
            .chain(kind.inlets().iter().map(|&i| {
                let sold = Model::all(kind).find(|m| m.inlet == i);
                VehiclePort::of(sold.unwrap_or(driver.model()), Some(i))
            }))
            .find_map(|port| {
                let bays = lot.parking.compatible(&lot.bays, port);
                (!bays.is_empty()).then_some((port, bays))
            })
        else {
            return false;
        };
        let sent = driver.model();
        if port.model != sent {
            // The same stop, in the battery of the vehicle that goes.
            driver.charge_needed_kwh *= port.model.battery_kwh / sent.battery_kwh;
            driver.vehicle_name = port.model.name.into();
        }
        driver.inlet = Some(port.inlet);
        let grid = lot.parking.grid;
        let candidates = bays
            .iter()
            .filter(|bay| !lot.occupied.contains(bay))
            .filter(|&&bay| {
                self.holds.as_ref().is_none_or(|holds| {
                    self.unit(lot.parking, bay)
                        .is_none_or(|(id, _)| holds.allows(id, &driver.id))
                })
            })
            .map(|&bay| {
                let kw = self
                    .unit(lot.parking, bay)
                    .filter(|(_, c)| c.can_book())
                    .map_or(0., |(_, c)| c.rated_power_kw);
                (bay.0, bay.1, kw)
            });
        driver.assigned_bay = convoy_bay(grid.entry_pos, remaining, candidates);
        if driver.assigned_bay.is_none() {
            let all: Vec<_> = lot.bays.iter().map(|&(x, y, _)| (x, y)).collect();
            driver.waiting_tile = grid.find_waiting_tile(&lot.waiting, &lot.occupied, &all);
        }
        let mut movement = VehicleMovement {
            speed,
            rolling_speed: speed,
            phase: MovementPhase::Arriving,
            ..default()
        };
        if driver.assigned_bay.is_none() && driver.waiting_tile.is_none() {
            driver.patience = 0.;
            driver.state = DriverState::LeftAngry;
            driver.mood = DriverMood::Angry;
            movement.phase = MovementPhase::DepartingAngry;
        }
        spawn_vehicle(
            &mut self.commands,
            &mut self.arrived,
            Approach {
                root,
                site: lot.parking.id,
                entry: grid.entry_pos,
                exit: grid.exit_pos,
                movement,
            },
            driver,
            extra,
        );
        true
    }
}

pub struct Approach {
    pub root: Entity,
    pub site: SiteId,
    pub entry: Tile,
    pub exit: Tile,
    pub movement: VehicleMovement,
}
/// Passing traffic has no parking reservation, blocking marker or arrival message.
pub fn spawn_vehicle(
    commands: &mut Commands,
    arrived: &mut MessageWriter<DriverArrivedEvent>,
    approach: Approach,
    driver: Driver,
    extra: impl Bundle,
) {
    let Approach {
        root,
        site,
        entry,
        exit,
        mut movement,
    } = approach;
    let start = SiteGrid::grid_to_world(entry.0, entry.1);
    movement.waypoints = vec![start];
    let destination = driver.assigned_bay.or(driver.waiting_tile);
    let (x, y) = destination.unwrap_or(exit);
    let driver_id = driver.id.clone();
    let footprint = VehicleFootprint {
        length_tiles: driver.vehicle_type.footprint_length_tiles(),
    };
    let mut vehicle = commands.spawn((
        ChildOf(root),
        driver,
        movement,
        footprint,
        extra,
        AgentPos(UVec3::new(entry.0 as u32, entry.1 as u32, 0)),
        Pathfind::new_2d(x as u32, y as u32).mode(PathfindMode::AStar),
        Transform::from_translation(start.extend(1.)),
        GlobalTransform::default(),
        BelongsToSite::new(site),
    ));
    if destination.is_some() {
        vehicle.insert(Blocking);
        arrived.write(DriverArrivedEvent {
            driver_entity: vehicle.id(),
            driver_id,
            target_charger_id: None,
        });
    }
}

pub fn diversion_bay(
    grid: &SiteGrid,
    bays: &[(i32, i32, crate::grid::ChargerPadType)],
    occupied: &[(i32, i32)],
    vehicle: impl Into<VehiclePort>,
    rng: &mut impl rand::Rng,
) -> Option<(i32, i32)> {
    use rand::prelude::IteratorRandom;
    let port = vehicle.into();
    bays.iter()
        .filter(|(x, y, pad)| {
            grid.accepts_visit((*x, *y), *pad, port) && !occupied.contains(&(*x, *y))
        })
        .choose(rng)
        .map(|&(x, y, _)| (x, y))
}

/// Reuse the road entity and its rolling speed while changing its route.
pub fn divert_vehicle(
    commands: &mut Commands,
    entity: Entity,
    movement: &mut VehicleMovement,
    bay: Tile,
    mut driver: Driver,
) {
    driver.assigned_bay = Some(bay);
    driver.state = DriverState::Arriving;
    movement.phase = MovementPhase::Arriving;
    movement.speed = 110.;
    let pathfind = Pathfind::new_2d(bay.0 as u32, bay.1 as u32).mode(PathfindMode::AStar);
    commands
        .entity(entity)
        .try_remove::<Path>()
        .try_insert((driver, pathfind));
}
