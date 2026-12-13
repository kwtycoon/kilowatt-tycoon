//! Visual projection of ChargeOps traffic. All routing, occupancy, site
//! switching, charge state and vehicle lifetimes belong to the core game.
pub(super) mod access;
mod bikes;
pub(in crate::live) use bikes::Fork;
#[cfg(test)]
pub(in crate::live) mod geometry;
pub(in crate::live) mod marine;
mod signals;
mod special;
pub(in crate::live) use special::camper;
pub(in crate::live) use special::quarry;
pub(in crate::live) use special::sled;
mod suspension;
mod trailer;
use super::{
    Scene, bay,
    bends::{Guide, Leg, Stall},
    vehicle,
};
use bevy::{camera::visibility::VisibilitySystems, light::NotShadowCaster, prelude::*};
use bevy_northstar::prelude::{AgentPos, NextPos, Path};
use kilowatt_tycoon::resources::{GameClock, MultiSiteManager, SiteGrid, fleet::FleetVehicle};
use kilowatt_tycoon::{
    components::{BelongsToSite, Driver, DriverState, MovementPhase, VehicleMovement, VehicleType},
    systems::{
        ambient_traffic::AmbientVehicle,
        power::{EmergencyFiretruck, FiretruckPhase},
    },
};
use special::Parts;
#[cfg(not(target_arch = "wasm32"))]
pub(super) use special::tandem;
use std::{
    collections::HashMap,
    f32::consts::{PI, TAU},
};

#[derive(Resource, Default)]
pub(super) struct Ports(pub HashMap<Entity, Vec3>);

#[derive(Resource, Default)]
pub(super) struct Poses {
    pub body: HashMap<Entity, Transform>,
    pub steering: HashMap<Entity, f32>,
    // Keep the trailer addressable by the same source as its tractor.
    pub trailers: HashMap<Entity, Transform>,
    pub parking: HashMap<Entity, Approach>,
}

#[derive(Clone, Copy)]
pub(super) struct Approach {
    pub center: Vec3,
    pub lane: Vec3,
    pub distance: f32,
}

pub(super) const TRACTOR_END: f32 = special::TRACTOR_END;
pub(super) const TRAILER_FRONT: f32 = special::TRAILER_FRONT;

#[derive(SystemSet, Debug, Clone, Copy, Eq, PartialEq, Hash)]
pub(super) struct Track;

#[derive(Component)]
pub(super) struct VehicleSource(pub(super) Entity);

/// Roof swivel in cab space and water outlet in swivel space.
pub(super) const FIRE_MONITOR: Vec3 = vec3(0., 2.931, 0.27);
pub(super) const FIRE_OUTLET: Vec3 = vec3(0., 0.192, -0.450);
#[derive(Component)]
struct FireMonitor;

fn monitor_rotation(pose: &Transform, target: Vec3) -> Quat {
    let offset = target - pose.transform_point(FIRE_MONITOR);
    let local = pose.rotation.inverse() * offset;
    Quat::from_rotation_y((-local.x).atan2(-local.z))
}

fn swivel(
    scene: Res<Scene>,
    poses: Res<Poses>,
    owners: Query<&VehicleSource>,
    responders: Query<&EmergencyFiretruck>,
    mut heads: Query<(&ChildOf, &mut Transform), With<FireMonitor>>,
) {
    for (parent, mut head) in &mut heads {
        let Ok(owner) = owners.get(parent.parent()) else {
            continue;
        };
        let (Ok(response), Some(pose)) = (responders.get(owner.0), poses.body.get(&owner.0)) else {
            continue;
        };
        let yaw = if response.phase == FiretruckPhase::Returning {
            Quat::IDENTITY
        } else {
            monitor_rotation(pose, scene.map(response.target_world))
        };
        if head.rotation != yaw {
            head.rotation = yaw;
        }
    }
}

pub(super) fn install(app: &mut App) {
    access::install(app);
    quarry::install(app);
    marine::install(app);
    app.init_resource::<vehicle::Library>()
        .init_resource::<bikes::Library>()
        .init_resource::<Parts>()
        .init_resource::<marine::Library>()
        .init_resource::<camper::Library>()
        .init_resource::<sled::Library>()
        .init_resource::<Ports>()
        .init_resource::<Poses>()
        .init_resource::<signals::Bulbs>()
        .add_systems(Update, bikes::prepare)
        .add_systems(
            PostUpdate,
            (signals::drive, signals::illuminate, running_lamps)
                .chain()
                .after(Track),
        )
        .add_systems(
            PostUpdate,
            marine::animate
                .in_set(Track)
                .after(project)
                .before(VisibilitySystems::CheckVisibility),
        )
        .add_systems(PostUpdate, swivel.before(TransformSystems::Propagate))
        .add_systems(
            PostUpdate,
            special::sweep_wipers.before(TransformSystems::Propagate),
        )
        .add_systems(
            PostUpdate,
            project
                .in_set(Track)
                .after(TransformSystems::Propagate)
                .after(VisibilitySystems::VisibilityPropagate)
                .before(VisibilitySystems::CheckVisibility),
        );
}

// Daylight running lights come from the LED meshes. Fade in the projected
// beams during twilight. A parked EV switches off its driving beams.
fn running_lamps(
    clock: Res<GameClock>,
    owners: Query<(&VehicleSource, &signals::Signals)>,
    movement: Query<&VehicleMovement>,
    trailers: Query<&ChildOf, With<special::Trailer>>,
    mut lamps: Query<(&ChildOf, &mut SpotLight, &Transform), With<vehicle::AutoLight>>,
) {
    let dusk = (((clock.game_time / 3600. - 12.5).abs() - 4.75) / 2.25).clamp(0., 1.);
    let strength = dusk * dusk * (3. - 2. * dusk);
    for (owner, mut lamp, mount) in &mut lamps {
        let vehicle = trailers
            .get(owner.parent())
            .map_or(owner.parent(), ChildOf::parent);
        let Ok((source, signals)) = owners.get(vehicle) else {
            continue;
        };
        let parked = movement
            .get(source.0)
            .is_ok_and(|m| m.phase == MovementPhase::Parked);
        let flashing = signals.flashing(clock.total_real_time, mount.translation.x.signum() as i8);
        let intensity = if parked {
            0.
        } else if lamp.range > 2. {
            5600. * strength
        } else {
            let tint = if flashing {
                Color::srgb_u8(255, 141, 16)
            } else {
                Color::srgb_u8(255, 35, 12)
            };
            if lamp.color != tint {
                lamp.color = tint;
            }
            let power = if flashing {
                3100.
            } else if signals.braking(clock.total_real_time) {
                3600.
            } else {
                0.
            };
            1400. * strength + power * (0.42 + 0.58 * strength)
        };
        if lamp.intensity != intensity {
            lamp.intensity = intensity;
        }
    }
}

// A single occupied cell is four metres. Compress the passenger fleet
// uniformly so bumpers stay clear of the adjacent cell while parked.
pub(super) const CAR_SCALE: f32 = 0.83;

/// Picking envelope in metres, after the grid scale is applied, before yaw.
/// For passenger variants use the union of the authored GLB bounds.
pub(super) fn bounds(kind: VehicleType) -> (f32, f32, f32) {
    kilowatt_tycoon::helpers::footpaths::passenger_bounds(kind)
        .unwrap_or_else(|| special::bounds(kind))
}

/// Contact points shared by the coachwork and character rigs. Local metres,
/// nose along -Z. The hip point is the cushion surface and the foot points
/// are the soles. Left (-X) precedes right (+X) in each pair.
#[derive(Clone, Copy, Debug)]
pub(super) struct DriverSeat {
    pub hip: Vec3,
    pub grips: [Vec3; 2],
    pub foot: [Vec3; 2],
    /// Absolute local Y of the headliner, including clearance for trim.
    pub head_max: f32,
}

pub(super) fn driver_seat(kind: VehicleType) -> Option<DriverSeat> {
    use VehicleType::*;
    let (hip, hub, radius, floor, head_max) = match kind {
        Speedboat => return Some(marine::driver_seat()),
        machine if machine.is_quarry() => return Some(quarry::seat(machine)),
        CamperVan => return Some(camper::driver_seat()),
        Pickup => (
            vec3(-0.415, 0.781, -0.229),
            vec3(-0.416, 1.18, -0.612),
            0.156,
            0.376,
            1.509,
        ),
        Tractor => (
            vec3(0., 1.211, 0.756),
            vec3(0., 1.509, 0.232),
            0.182,
            0.735,
            2.077,
        ),
        Bus => (
            vec3(-0.491, 1.151, -0.658),
            vec3(-0.49, 1.392, -1.211),
            0.207,
            0.63,
            2.498,
        ),
        Semi | Firetruck => (
            vec3(-0.491, 1.238, -0.658),
            vec3(-0.49, 1.546, -1.211),
            0.207,
            0.738,
            if kind == Semi { 2.479 } else { 2.258 },
        ),
        _ => return None,
    };
    let sides = [-1., 1.];
    Some(DriverSeat {
        hip,
        grips: sides.map(|s| hub + Vec3::X * radius * s),
        foot: sides.map(|s| vec3(hip.x + s * radius * 0.647, floor, hub.z - 0.051)),
        head_max,
    })
}

pub(super) fn parked_nose(kind: VehicleType, nose: Vec3, out: Vec3) -> Vec3 {
    // A long vehicle owns the leading cell. Always leave its trailing
    // occupied cells on the open side, regardless of its Northstar yaw.
    if kind.pulls_through() || kind.footprint_length_tiles() > 1 || nose.dot(out) < -0.5 {
        -out
    } else {
        out
    }
}

pub(super) fn fit(kind: VehicleType, variant: Option<u32>) -> bay::Fit {
    let [front, rear] = if let Some(v) = variant {
        vehicle::hubs(v).map(|p| p * CAR_SCALE)
    } else {
        special::hubs(kind)
    };
    bay::Fit {
        kind,
        front,
        rear,
        long: kind.footprint_length_tiles() > 1,
    }
}

pub(super) fn passenger(kind: VehicleType, id: Entity) -> Option<u32> {
    paint(kind, id.index_u32())
}

pub(super) fn paint(kind: VehicleType, identity: u32) -> Option<u32> {
    let paint = (identity.count_ones() % 2) as usize;
    Some(match kind {
        VehicleType::Compact => 0,
        VehicleType::Sedan => [1, 4][paint],
        VehicleType::Crossover => [3, 4][paint],
        VehicleType::Suv => [2, 5][paint],
        _ => return None,
    })
}

/// Retain the fascia, shadow and the four individual contact patches
/// on scripted cars as well as ordinary customer vehicles.
pub(super) fn coachwork(
    parent: &mut ChildSpawnerCommands,
    models: &vehicle::Models,
    parts: &Parts,
    v: u32,
) {
    models.spawn(parent, v);
    parts.fascia(parent, v);
    parts.shadow(parent, 3.22, 6.37, 0.);
    // Tighter occlusion at each tyre complements the
    // soft chassis shadow, especially on wet paving.
    for hub in vehicle::hubs(v) {
        for x in [-hub.x, hub.x] {
            parent.spawn((
                Mesh3d(parts.plane.clone()),
                MeshMaterial3d(parts.contact.clone()),
                NotShadowCaster,
                vehicle::RoadMount(vec3(x, 0.024, hub.z)),
                Transform::from_xyz(x, 0.024, hub.z).with_scale(vec3(0.72, 1., 0.96)),
            ));
        }
    }
}

pub(super) fn present_inlet(
    parts: &Parts,
    parent: &mut ChildSpawnerCommands,
    kind: VehicleType,
    variant: Option<u32>,
) {
    parts.access(
        parent,
        kind,
        variant,
        kilowatt_tycoon::components::ConnectorStandard::Ccs1,
    );
}

struct Car {
    root: Entity,
    kind: VehicleType,
    inlet: kilowatt_tycoon::components::ConnectorStandard,
    pose: Transform,
    angle: f32,
    travel: f32,
    // Signed path length at each steered hub, measured in model space.
    front_roll: Vec2,
    front: Vec3,
    turned: f32,
    wheelbase: f32,
    steering: f32,
    guide: Guide,
    coupling: trailer::Coupling,
    ride: suspension::Ride,
    moving: bool,
}

/// A spawn can spend a frame at the kerb before its route has a NextPos.
/// Face down the lane immediately, including westbound ambient traffic.
fn entry_heading(position: Vec3, entry: Vec3, exit: Vec3, fallback: f32) -> f32 {
    let lane = if position.distance_squared(entry) < 0.0001 {
        exit - entry
    } else if position.distance_squared(exit) < 0.0001 {
        entry - exit
    } else {
        return fallback;
    };
    if lane.xz().length_squared() < 0.0001 {
        return fallback;
    }
    (-lane.x).atan2(-lane.z)
}

// Speed the rack in driving time. A tangent change at the end of a
// bend must not centre both wheels in a single frame. The cap also
// applies when the last few centimetres of travel finish on the stop.
fn steer_towards(current: f32, target: f32, dt: f32) -> f32 {
    let limit = 1.20 * dt;
    current + (target - current).clamp(-limit, limit)
}

impl Car {
    // Northstar headings are cardinal and can change by a full half-turn
    // when backing out. Keep the heading in reverse and steer through corners
    // according to distance covered, independent of time acceleration.
    fn follow(&mut self, position: Vec3, yaw: f32, wheelbase: f32, dt: f32) {
        let delta = position - self.pose.translation;
        let distance = delta.length();
        if distance < 0.000001 {
            return;
        }
        if !self.moving {
            // Spawners can leave the transform pointing north until the first
            // Northstar step. Start rolling in the actual travel direction.
            self.angle = yaw;
            self.moving = true;
        }
        let mut error = (yaw - self.angle + PI).rem_euclid(TAU) - PI;
        let mut sign = 1.;
        if error.abs() > 0.65 * PI {
            sign = -1.;
            error -= PI * error.signum();
        }
        let step = distance
            * if self.kind.footprint_length_tiles() > 1 {
                0.31
            } else {
                0.86
            };
        let turn = error.clamp(-step, step);
        self.angle += turn;
        self.turned += turn;
        self.wheelbase = wheelbase;
        self.pose.rotation = Quat::from_rotation_y(self.angle);
        self.pose.translation = position;
        // Resolve this chord at its midpoint. A stopped car and one rolling
        // back through the same bend must get exactly opposite increments.
        let half = turn * 0.5;
        let arc = if half.abs() < 0.0001 {
            1.
        } else {
            half / half.sin()
        };
        let motion = Quat::from_rotation_y(half - self.angle) * delta * arc;
        let rolling = motion.z.abs().max(0.5 * distance);
        let desired = (turn * sign * wheelbase / rolling)
            .atan()
            .clamp(-0.72, 0.72);
        let request = self.steering + (desired - self.steering) * (1. - (-rolling * 6.2).exp());
        self.steering = steer_towards(self.steering, request, dt);
        let signed = -rolling * sign;
        let scale = self.pose.scale.x;
        self.travel += signed / scale;
        // As the front axle swings around the turn centre it travels
        // laterally as well as longitudinally. Integrate per increment so
        // straightening the wheels never changes the rotation already made.
        let lateral = motion.x + self.front.z * turn;
        for (side, path) in [(-1., &mut self.front_roll.x), (1., &mut self.front_roll.y)] {
            let longitudinal = signed - side * self.front.x * turn;
            *path += longitudinal.hypot(lateral).copysign(signed) / scale;
        }
    }
}

type Source = Or<(With<Driver>, With<AmbientVehicle>, With<EmergencyFiretruck>)>;
type Replica = (
    Without<Driver>,
    Without<AmbientVehicle>,
    Without<EmergencyFiretruck>,
);

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn project(
    mut commands: Commands,
    scene: Res<Scene>,
    time: Res<Time>,
    clock: Res<GameClock>,
    sites: Res<MultiSiteManager>,
    routes: Query<(&AgentPos, Option<&NextPos>, Option<&Path>)>,
    models: vehicle::Models,
    bikes: bikes::Models,
    (mut parts, mut meshes, boats, campers, plant, mut snow): (
        ResMut<Parts>,
        ResMut<Assets<Mesh>>,
        Res<marine::Library>,
        Res<camper::Library>,
        Res<quarry::Library>,
        ResMut<sled::Library>,
    ),
    mut paints: special::Paints,
    mut ports: ResMut<Ports>,
    mut poses: ResMut<Poses>,
    mut fleet: Local<HashMap<Entity, Car>>,
    sources: Query<
        (
            Entity,
            &GlobalTransform,
            &InheritedVisibility,
            &BelongsToSite,
            Option<&Driver>,
            Option<&AmbientVehicle>,
            Has<EmergencyFiretruck>,
            Option<&FleetVehicle>,
            Option<&kilowatt_tycoon::network::NetworkVehicle>,
        ),
        Source,
    >,
    children: Query<&Children>,
    mut nodes: Query<
        (
            &mut Transform,
            &mut GlobalTransform,
            Option<&vehicle::Wheel>,
            Option<&vehicle::RoadMount>,
            Has<bikes::Fork>,
            Has<special::Trailer>,
            Option<&quarry::Run>,
        ),
        Replica,
    >,
) {
    ports.0.clear();
    poses.body.clear();
    poses.steering.clear();
    poses.trailers.clear();
    poses.parking.clear();
    if scene.active
        && models.ready()
        && let Some(site) = sites.active_site()
    {
        let map = |cell: UVec3| {
            scene.map(site.world_offset() + SiteGrid::grid_to_world(cell.x as i32, cell.y as i32))
        };
        for (id, world, visible, owner, driver, ambient, emergency, contract, network) in &sources {
            if scene.site != Some(owner.site_id) || !visible.get() {
                continue;
            }
            let kind = driver
                .map(|d| d.vehicle_type)
                .or_else(|| ambient.map(|a| a.vehicle_type))
                .unwrap_or(VehicleType::Firetruck);
            if !bikes.ready(kind) || (kind.is_quarry() && !plant.ready()) {
                continue;
            }
            let position = scene.map(world.translation().truncate());
            let yaw = world.rotation().to_euler(EulerRot::ZYX).0;
            // Emergency routes encode +X headings clockwise, opposite to Northstar.
            let yaw = if emergency { -yaw } else { yaw };
            let variant = paint(
                kind,
                network.map_or_else(|| id.index_u32(), |n| n.appearance),
            );
            // Keep the same physical inlet from approach through release.
            let inlet = driver.map(|d| d.port().inlet).unwrap_or_else(|| {
                kilowatt_tycoon::components::VehiclePort::variant(kind, id.index_u32()).inlet
            });
            if let Some(old) = fleet.get(&id)
                && (old.kind != kind || old.inlet != inlet || !nodes.contains(old.root))
                && let Some(old) = fleet.remove(&id)
            {
                commands.entity(old.root).try_despawn();
            }
            let car = fleet.entry(id).or_insert_with(|| {
                let yaw = if ambient.is_some()
                    || driver.is_some_and(|d| d.state == DriverState::Arriving)
                {
                    let at = |(x, y): (i32, i32)| map(UVec3::new(x as u32, y as u32, 0));
                    entry_heading(
                        position,
                        at(site.grid.vehicle_entry(kind)),
                        at(site.grid.vehicle_exit(kind)),
                        yaw,
                    )
                } else {
                    yaw
                };
                let scale = if variant.is_some() { CAR_SCALE } else { 1. };
                let pose = Transform::from_translation(position)
                    .with_rotation(Quat::from_rotation_y(yaw))
                    .with_scale(Vec3::splat(scale));
                let root = commands
                    .spawn((
                        pose,
                        Visibility::Inherited,
                        VehicleSource(id),
                        signals::Signals::default(),
                    ))
                    .with_children(|parent| {
                        if let Some(v) = variant {
                            coachwork(parent, &models, &parts, v);
                            if site.archetype
                                == kilowatt_tycoon::resources::SiteArchetype::Frostpeak
                                && kind == VehicleType::Suv
                            {
                                snow.rack(&mut meshes, &parts, parent);
                            }
                        } else if kind == VehicleType::Snowmobile {
                            let livery = match driver.map(|d| d.vehicle_name.as_str()) {
                                Some("Taiga Nomad") => 0,
                                Some("Taiga Nomad Pro") => 1,
                                _ => id.index_u32() as usize % 3,
                            };
                            snow.spawn(&mut meshes, &parts, parent, livery);
                        } else if kind == VehicleType::Speedboat {
                            boats.spawn(parent, id);
                        } else if kind == VehicleType::CamperVan {
                            campers.spawn(parent, id);
                        } else if kind.is_quarry() {
                            plant.spawn(parent, &parts, kind, true);
                        } else {
                            let livery = contract.map(|v| paints.company(v.company_color));
                            if matches!(kind, VehicleType::Scooter | VehicleType::Motorcycle) {
                                bikes.spawn(parent, kind, livery.as_ref());
                            }
                            parts.special(&mut meshes, parent, kind, livery);
                        }
                        parts.access(parent, kind, variant, inlet);
                    })
                    .id();
                Car {
                    root,
                    inlet,
                    kind,
                    pose,
                    angle: yaw,
                    travel: 0.,
                    front_roll: Vec2::ZERO,
                    front: fit(kind, variant).front,
                    turned: 0.,
                    wheelbase: 0.,
                    steering: 0.,
                    guide: default(),
                    coupling: default(),
                    ride: default(),
                    moving: false,
                }
            });
            let wheelbase = variant.map_or_else(
                || special::wheelbase(kind),
                |v| 2. * vehicle::half_wheelbase(v) * CAR_SCALE,
            );
            // A cell is consumed at the exact centre, leaving one frame
            // where the next reservation may still be in Path. Ignore
            // duplicate joins inserted by local avoidance.
            let leg = routes.get(id).ok().and_then(|(cell, next, path)| {
                let mut ahead = next
                    .map(|n| n.0)
                    .into_iter()
                    .chain(path.into_iter().flat_map(|p| p.path().iter().copied()));
                let end = ahead.find(|p| *p != cell.0)?;
                let next = ahead.find(|p| *p != end).map(map);
                Some(Leg {
                    start: map(cell.0),
                    end: map(end),
                    next,
                })
            });
            let stall = driver.and_then(|d| {
                let (x, y) = d.assigned_bay?;
                let (px, py) = site.grid.get_tile(x, y)?.linked_charger_pad?;
                let center = map(UVec3::new(x as u32, y as u32, 0));
                let pad = map(UVec3::new(px as u32, py as u32, 0));
                Some(Stall {
                    center,
                    out: if kind.pulls_through() {
                        Vec3::Z
                    } else {
                        (center - pad).normalize()
                    },
                    arriving: d.state == DriverState::Arriving,
                    fit: fit(kind, variant),
                })
            });
            let nose = if network.is_some() {
                Quat::from_rotation_y(yaw) * Vec3::NEG_Z
            } else {
                *car.pose.forward()
            };
            if let Some(bay) = stall {
                let delta = (bay.center - position).abs();
                let distance = delta.x + delta.z;
                if distance < 15. {
                    poses.parking.insert(
                        id,
                        Approach {
                            center: bay.center,
                            lane: bay.out,
                            distance,
                        },
                    );
                }
            }
            let parked = stall.filter(|b| b.center.distance_squared(position) < 0.0001);
            let sample = if let Some(bay) = parked {
                car.guide = default();
                let heading = parked_nose(kind, nose, bay.out);
                Some((bay.stop(heading), heading))
            } else {
                // A remote pose already passed through the host's interpolation window.
                if network.is_some() {
                    None
                } else {
                    let sample = car.guide.sample(position, nose, leg, stall, kind);
                    if kind == VehicleType::Semi {
                        sample.map(|p| car.coupling.line_up(&car.pose, p, stall))
                    } else {
                        sample
                    }
                }
            };
            let (body, angle) =
                sample.map_or((position, yaw), |(pos, dir)| (pos, (-dir.x).atan2(-dir.z)));
            let old = car.moving.then_some(car.pose);
            let old_steering = car.steering;
            let dt = time.delta_secs() * clock.speed.visual_multiplier();
            car.follow(body, angle, wheelbase, dt);
            if parked.is_some() || network.is_some() {
                car.pose.translation = body;
                car.steering = steer_towards(old_steering, 0., dt);
                car.moving = true;
                car.angle = angle;
                car.pose.rotation = Quat::from_rotation_y(angle);
            }
            let inlet = access::inlet(kind, variant).translation;
            if kind == VehicleType::Semi {
                if let Some(old) = old {
                    let distance = stall
                        .filter(|s| s.arriving || parked.is_some())
                        .map(|s| position.distance(s.center));
                    car.coupling.advance(&old, &car.pose, distance);
                }
                poses
                    .trailers
                    .insert(id, car.pose.mul_transform(car.coupling.local()));
            }
            poses.body.insert(id, car.pose);
            poses.steering.insert(id, car.steering);
            ports.0.insert(id, car.pose.transform_point(inlet));

            let mut chassis = car.pose;
            if network.is_none()
                && (variant.is_some()
                    || matches!(kind, VehicleType::Pickup | VehicleType::CamperVan))
                && let Some(old) = old
            {
                car.ride.update(&old, &car.pose, dt);
                chassis.rotation *= car.ride.tilt;
            }

            // The core transforms have already propagated. Update this car's
            // small detached hierarchy immediately so tyres, body and cable
            // reach the render world together, even at fast speed.
            if let Ok((mut local, mut global, ..)) = nodes.get_mut(car.root) {
                if *local == chassis && old_steering == car.steering {
                    continue;
                }
                *local = chassis;
                *global = chassis.into();
                let next = *global;
                propagate(
                    car.root,
                    next,
                    car,
                    (car.travel, car.turned),
                    &children,
                    &mut nodes,
                );
            }
        }
    }
    fleet.retain(|id, car| {
        if ports.0.contains_key(id) {
            true
        } else {
            commands.entity(car.root).try_despawn();
            false
        }
    });
}

pub(super) fn steer(angle: f32, offset: f32, wheelbase: f32) -> f32 {
    let tangent = angle.tan();
    (tangent / (1. + tangent * offset / wheelbase)).atan()
}

#[allow(clippy::type_complexity)]
fn propagate(
    parent: Entity,
    base: GlobalTransform,
    car: &Car,
    motion: (f32, f32),
    children: &Query<&Children>,
    nodes: &mut Query<
        (
            &mut Transform,
            &mut GlobalTransform,
            Option<&vehicle::Wheel>,
            Option<&vehicle::RoadMount>,
            Has<bikes::Fork>,
            Has<special::Trailer>,
            Option<&quarry::Run>,
        ),
        Replica,
    >,
) {
    let Ok(kids) = children.get(parent) else {
        return;
    };
    for child in kids.iter() {
        if let Ok((mut local, mut global, wheel, mount, fork, trailer, run)) = nodes.get_mut(child)
        {
            let motion = if trailer {
                *local = car.coupling.local();
                (car.coupling.travel, car.turned + car.coupling.angle)
            } else {
                motion
            };
            if fork {
                local.rotation = Quat::from_rotation_y(car.steering);
            }
            if let Some(anchor) = mount {
                // Rebase the original hub/occlusion decal, never last
                // frame's compensated pose. This also works through pauses.
                local.rotation = car.ride.tilt.inverse();
                local.translation = local.rotation * anchor.0;
            }
            if let Some(run) = run {
                *local = run.roll(motion.0, motion.1);
            }
            if let Some(wheel) = wheel {
                let x = mount.map_or(local.translation.x, |a| a.0.x);
                // Bikes already steer at the fork above the wheel.
                let steer = if wheel.front && car.wheelbase > 0. && car.front.x > 0. {
                    steer(car.steering, x * car.pose.scale.x, car.wheelbase)
                } else {
                    0.
                };
                // Differential travel remains continuous through a 2π
                // turn and unwinds naturally when reversing along the arc.
                let (travel, turned) = motion;
                let roll = if wheel.front {
                    car.front_roll[usize::from(x > 0.)]
                } else {
                    travel - x * turned
                };
                let turn =
                    Quat::from_rotation_y(steer) * Quat::from_rotation_x(roll / wheel.radius);
                local.rotation = if mount.is_some() {
                    local.rotation * turn
                } else {
                    turn
                };
            }
            *global = base.mul_transform(*local);
            let next = *global;
            propagate(child, next, car, motion, children, nodes);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::FRAC_PI_2;

    #[test]
    fn fire_outlet_tracks_the_target_across_cab_headings() {
        let target = vec3(-4., 0., 6.);
        for heading in [0., 0.71, -1.3, PI] {
            let pose =
                Transform::from_xyz(2., 0., 1.).with_rotation(Quat::from_rotation_y(heading));
            let joint = pose.transform_point(FIRE_MONITOR);
            let end =
                pose.transform_point(FIRE_MONITOR + monitor_rotation(&pose, target) * FIRE_OUTLET);
            assert!(
                (end - joint)
                    .xz()
                    .normalize()
                    .dot((target - joint).xz().normalize())
                    > 0.9999
            );
            assert!((end.y - joint.y - FIRE_OUTLET.y).abs() < 0.0001);
        }
    }

    #[test]
    fn driver_contacts_fit_the_cab() {
        use VehicleType::*;
        for kind in [Pickup, Tractor, Semi, Bus, Firetruck] {
            let seat = driver_seat(kind).unwrap();
            assert!(seat.head_max - seat.hip.y > 0.71);
            assert!(seat.grips[0].x < seat.hip.x && seat.hip.x < seat.grips[1].x);
            for (grip, foot) in seat.grips.into_iter().zip(seat.foot) {
                assert!(foot.y < seat.hip.y && seat.hip.y < grip.y && grip.y < seat.head_max);
                assert!(foot.z < grip.z && grip.z < seat.hip.z);
            }
        }
    }

    #[test]
    fn long_vehicles_leave_the_tail_away_from_either_charger_row() {
        for kind in [VehicleType::Semi, VehicleType::Bus, VehicleType::Firetruck] {
            let (front, rear, width) = bounds(kind);
            for out in [Vec3::Z, Vec3::NEG_Z] {
                for nose in [Vec3::X, Vec3::NEG_X, out, -out] {
                    let forward = parked_nose(kind, nose, out);
                    let pad = -out * 4.;
                    assert_eq!(forward, -out);
                    assert!((-forward * front - pad).length() > 2.);
                    assert!((-forward * rear).dot(out) > 0.);
                    assert!(width < 4.);
                }
            }
        }
    }

    fn car() -> Car {
        Car {
            root: Entity::PLACEHOLDER,
            inlet: kilowatt_tycoon::components::ConnectorStandard::Ccs1,
            kind: VehicleType::Sedan,
            pose: Transform::from_scale(Vec3::splat(CAR_SCALE)),
            angle: 0.,
            travel: 0.,
            front_roll: Vec2::ZERO,
            front: vec3(0.71, 0.29, -1.2),
            turned: 0.,
            wheelbase: 0.,
            steering: 0.,
            guide: default(),
            coupling: default(),
            ride: default(),
            moving: false,
        }
    }

    #[test]
    fn trailer_rolls_around_the_depot_entrance_without_cutting_across_the_kerb() {
        // Same four-metre cells as the fleet entrance, including a pause on
        // the corner and frame steps that don't divide a tile evenly.
        for side in [Vec3::Z, Vec3::NEG_Z] {
            for step in [0.125, 0.37, 0.74] {
                let mut rig = car();
                rig.kind = VehicleType::Semi;
                let fit = fit(rig.kind, None);
                rig.front = fit.front;
                rig.pose = Transform::IDENTITY;
                let tile = bay::PITCH;
                let cells = [
                    -2. * tile * Vec3::X,
                    -tile * Vec3::X,
                    Vec3::ZERO,
                    side * tile,
                    side * tile * 2.,
                    side * tile * 3.,
                    side * tile * 4.,
                    side * tile * 5.,
                ];
                let bay = Stall {
                    center: cells[7],
                    out: -side,
                    arriving: true,
                    fit,
                };
                let (_, rear_z, width) = bounds(rig.kind);
                let mut slip = 0.;
                let mut docking_slip = 0.;
                let mut peak = 0_f32;
                let mut d = 0_f32;
                loop {
                    let i = ((d / tile) as usize).min(cells.len() - 2);
                    let leg = Leg {
                        start: cells[i],
                        end: cells[i + 1],
                        next: cells.get(i + 2).copied(),
                    };
                    let raw = leg.start.lerp(leg.end, d / tile - i as f32);
                    let nose = *rig.pose.forward();
                    let sample = rig
                        .guide
                        .sample(raw, nose, Some(leg), Some(bay), rig.kind)
                        .unwrap();
                    if raw == Vec3::ZERO {
                        let held = rig.guide.sample(raw, nose, None, Some(bay), rig.kind);
                        assert_eq!(held, Some(sample));
                    }
                    let (body, tangent) = rig.coupling.line_up(&rig.pose, sample, Some(bay));
                    let old = rig.moving.then_some(rig.pose);
                    rig.follow(
                        body,
                        (-tangent.x).atan2(-tangent.z),
                        fit.rear.z - fit.front.z,
                        1. / 30.,
                    );
                    if let Some(old) = old {
                        let tail = old.mul_transform(rig.coupling.local());
                        let remaining = raw.distance(bay.center);
                        rig.coupling.advance(&old, &rig.pose, Some(remaining));
                        let next = rig.pose.mul_transform(rig.coupling.local());
                        let axle = Vec3::Z * special::BOGIE;
                        let travel = next.transform_point(axle) - tail.transform_point(axle);
                        let lateral = (*tail.right() + *next.right()).normalize();
                        if remaining <= 3. * tile {
                            docking_slip += travel.dot(lateral).abs();
                            assert!(rig.pose.translation.x.abs() < 0.5);
                        } else {
                            slip += travel.dot(lateral).abs();
                        }
                        peak = peak.max(rig.coupling.angle.abs());
                        for x in [-width * 0.5, width * 0.5] {
                            let rear = next.transform_point(vec3(x, 0., rear_z));
                            assert!(rear.dot(side) > -tile * 0.5, "trailer crossed kerb at {d}");
                        }
                    }
                    if raw == bay.center {
                        break;
                    }
                    d = (d + step).min(7. * tile);
                }
                assert!(slip < 0.001, "{slip} m lateral skid with {step} m steps");
                assert!(
                    docking_slip < 0.01,
                    "{docking_slip} m docking skid with {step} m steps"
                );
                assert!((30.0..35.0).contains(&peak.to_degrees()));
                assert!(rig.pose.forward().dot(side) > 0.999);
                assert!(rig.pose.translation.distance(bay.stop(side)) < 0.001);
                assert_eq!(rig.coupling.angle, 0.);
            }
        }
    }

    #[test]
    fn first_pose_already_follows_the_street_before_a_path_exists() {
        for lane in [Vec3::X, Vec3::NEG_X, Vec3::Z] {
            let entry = vec3(-58., 0., 32.);
            let exit = entry + lane * 116.;
            for (point, heading) in [(entry, lane), (exit, -lane)] {
                let first = entry_heading(point, entry, exit, 0.);
                assert!((Quat::from_rotation_y(first) * Vec3::NEG_Z).distance(heading) < 0.0001);
            }
            assert_eq!(entry_heading(entry + lane * 8., entry, exit, 0.37), 0.37);
        }
    }

    #[test]
    fn steering_takes_the_same_time_to_unwind_at_different_frame_rates() {
        for fps in [18, 30, 60, 120] {
            let mut angle = 0.72;
            for _ in 0..fps / 3 {
                angle = steer_towards(angle, 0., 1. / fps as f32);
            }
            assert!((angle - 0.32).abs() < 0.0001);
            assert_eq!(steer_towards(angle, 0., 0.), angle);
            assert_eq!(steer_towards(angle, 0., 1.), 0.);
        }
    }

    #[test]
    fn a_full_left_turn_rolls_each_front_tyre_on_its_own_radius_and_unwinds() {
        let mut ev = car();
        ev.moving = true;
        let (radius, rear) = (3.6_f32, 1.2);
        // Rear axle follows a horizontal circle. The car origin is
        // ahead of it, as in the live reverse-parking manoeuvre.
        let point = |angle| {
            let center = vec3(-radius, 0., rear);
            center + Quat::from_rotation_y(angle) * vec3(radius, 0., -rear)
        };
        for i in 1..=100 {
            let angle = TAU * i as f32 / 100.;
            ev.follow(point(angle), angle, 2.4, 1. / 30.);
        }
        for (i, x) in [-ev.front.x, ev.front.x].into_iter().enumerate() {
            let expected = TAU * (radius + x).hypot(2.4);
            assert!((ev.front_roll[i] * CAR_SCALE + expected).abs() < 0.0001);
            assert!(expected > TAU * (radius + x));
        }
        assert!(ev.front_roll.y < ev.front_roll.x);
        for i in (0..100).rev() {
            let angle = TAU * i as f32 / 100.;
            ev.follow(point(angle), angle + PI, 2.4, 1. / 30.);
        }
        assert!(ev.front_roll.length() < 0.0001 && ev.travel.abs() < 0.0001);
    }

    #[test]
    fn reversing_rolls_backwards_without_spinning_the_body() {
        let mut ev = car();
        ev.follow(Vec3::NEG_Z, 0., 2.4, 1. / 30.);
        assert!((ev.travel * CAR_SCALE + 1.).abs() < 0.0001);
        ev.follow(Vec3::ZERO, PI, 2.4, 1. / 30.);
        assert!(ev.travel.abs() < 0.0001 && ev.angle.abs() < 0.0001);
    }

    #[test]
    fn cornering_depends_on_distance_and_stops_with_the_driver() {
        let mut ev = car();
        ev.moving = true;
        ev.follow(Vec3::X * 0.5, -FRAC_PI_2, 2.4, 1. / 30.);
        assert!(ev.steering < 0. && ev.angle > -FRAC_PI_2);
        let pose = ev.pose;
        ev.follow(Vec3::X * 0.5, -FRAC_PI_2, 2.4, 1. / 30.);
        assert_eq!(ev.pose, pose);
        ev.follow(Vec3::X * 3., -FRAC_PI_2, 2.4, 1. / 30.);
        assert!((ev.pose.rotation * Vec3::NEG_Z).distance(Vec3::X) < 0.0001);
    }
}
