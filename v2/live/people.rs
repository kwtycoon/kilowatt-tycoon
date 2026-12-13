//! Actors follow the original simulation entities. Meshes live outside
//! the 2D hierarchy so a mirrored sprite never flips or scales a 3D body.
use super::{Scene, lot, traffic};
mod cabin;
mod cast;
mod crew;
pub(super) use cast::{FITTER, FOREMAN};
pub(super) use crew::{Contact, Headgear, PlantDriver, Worker};
mod handling;
use handling::grinder;
#[cfg(not(target_arch = "wasm32"))]
pub(super) use handling::work_order;
pub(crate) use handling::{Action as ServiceAction, Signal, door_open};
mod network;
#[cfg(not(target_arch = "wasm32"))]
pub(super) mod portraits;
mod rig;
mod sidewalk;
#[cfg(test)]
pub(super) use sidewalk::clearance;
#[cfg(target_arch = "wasm32")]
pub(super) use sidewalk::install_walkers;
mod hands;
mod tailor;
use bevy::{camera::visibility::VisibilitySystems, prelude::*};
use kilowatt_tycoon::{
    components::{
        BelongsToSite, Charger, Driver, DriverMood, DriverState, Hacker, HackerAttackType,
        HackerPhase, HackerTarget, HackerVariant, MovementPhase, Robber, RobberPhase,
        RobberVariant, StolenCable, Technician, TechnicianPhase, VehicleMovement, VehicleType,
    },
    resources::{
        GameClock, HeroAssignment, MultiSiteManager, SiteGrid, TechnicianApproach,
        TechnicianGender, TechnicianState,
    },
    systems::{ambient_traffic::AmbientVehicle, power::EmergencyFiretruck},
};
use std::{
    collections::{HashMap, HashSet},
    f32::consts::TAU,
};
use tailor::geometry;

pub(super) struct Loot {
    pub carrier: Entity,
    pub elapsed: f32,
    pub lead: super::equipment::lead::Deployment,
}

/// Live 3D roots indexed by original ECS identity (including seated riders).
#[derive(Resource, Default)]
pub(super) struct Actors {
    pub exterior: HashMap<Entity, Transform>,
    /// Wheel/jacket contact in world space, only while the actor is working.
    pub grinding: HashMap<Entity, Vec3>,
    /// A wheel can be spinning before the first spark.
    pub motors: HashMap<Entity, Entity>,
    /// Active groove by dispenser. Dropping contact restores an unbroken lead.
    pub cuts: HashMap<Entity, super::equipment::lead::Grind>,
    /// The original plug in the successful thief’s hand, by cabinet.
    pub loot: HashMap<Entity, Loot>,
    /// Hip, knee, ankle and toe of each leg in the solver's world frame.
    pub legs: HashMap<Entity, [[Vec3; 4]; 2]>,
    /// Enclosed drivers stay separate so clicks on a windscreen select the car.
    pub cabin: HashMap<Entity, Transform>,
    /// A customer beside a parked vehicle, or a worker in reach of the panel.
    /// The follow camera waits until the approach and turn have finished.
    pub stationed: HashSet<Entity>,
}

/// The native acceptance checks must inspect the actual customer at this
/// inlet. Nearby pedestrians use the same palette.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Component)]
pub(super) struct WornBy(pub Entity);

#[cfg(not(target_arch = "wasm32"))]
pub(super) const PALETTE_SIZE: usize = rig::N;

#[derive(SystemSet, Debug, Copy, Clone, Eq, PartialEq, Hash)]
pub(super) struct SkinStage;

pub(super) fn install(app: &mut App) {
    if app
        .world()
        .contains_resource::<kilowatt_tycoon::network::Session>()
    {
        network::install(app);
    } else {
        sidewalk::install(app);
        crew::install(app);
    }
    app.init_resource::<rig::Shade>()
        .init_resource::<Actors>()
        .init_resource::<TechnicianApproach>()
        .add_systems(Startup, rig::preload)
        .add_systems(
            PostUpdate,
            sync.in_set(SkinStage)
                .after(super::handling::Stage)
                .before(VisibilitySystems::CheckVisibility),
        );
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Role {
    Technician(TechnicianGender),
    Robber(RobberVariant),
    Hacker(HackerVariant),
    Customer(u8),
    Cabin(u8),
    Rider(VehicleType, u8),
}

#[derive(Clone, Copy)]
enum Bone {
    Helmet,
    Visor,
    Prop,
}

struct Motion {
    position: Vec3,
    yaw: f32,
    stride: f32,
    walking: f32,
    working: f32,
    since: f32,
    time: f32,
    rush: f32,
    work_face: Option<Vec3>,
    touch: Vec3,
    brace: Vec3,
    impatience: f32,
    steering: f32,
    /// Weight transfer over the running boards, in metres.
    unweight: f32,
    helmet: bool,
    cabin: Option<traffic::DriverSeat>,
}

impl Motion {
    fn new(position: Vec3, time: f32) -> Self {
        Self {
            position,
            yaw: 0.,
            stride: 0.,
            walking: 0.,
            working: 0.,
            since: time,
            time,
            rush: 0.,
            work_face: None,
            touch: vec3(0., 1.1, 0.54),
            brace: vec3(-0.05, 0.95, 0.5),
            impatience: 0.,
            steering: 0.,
            unweight: 0.,
            helmet: false,
            cabin: None,
        }
    }

    fn update(
        &mut self,
        role: Role,
        pos: Vec3,
        target: Option<Vec3>,
        task: bool,
        radius: f32,
        time: f32,
    ) {
        let dt = (time - self.time).clamp(0., 0.25);
        if dt == 0. {
            return;
        }
        let mut position = pos;
        let mut facing = pos - self.position;
        // A 2D actor can occupy the exact same point as a charger. Stop at the
        // front of its housing in 3D. A linked bay can instead be one tile away.
        if let Some(target) = target {
            let distance = pos.distance(target);
            if distance < radius || (task && distance < 4.6) {
                let approach = (target - self.position)
                    .try_normalize()
                    .or_else(|| (target - pos).try_normalize())
                    .unwrap_or(Vec3::NEG_Z);
                // Cross the service island around, never through, the cabinet.
                // Accelerated clocks can cover the remaining arc in a frame.
                let toward = self.work_face.unwrap_or(approach);
                let angle = approach.cross(toward).y.atan2(approach.dot(toward));
                let step = (4.25 * dt / radius).min(TAU * 0.5);
                let radial = if self.working == 1. && self.walking == 0. {
                    toward
                } else {
                    Quat::from_rotation_y(angle.clamp(-step, step)) * approach
                };
                position = target - radial * radius;
                facing = radial;
            }
        }
        if facing.length_squared() > 0.00001 {
            let angle = facing.x.atan2(facing.z);
            let difference = angle - self.yaw;
            self.yaw += difference.sin().atan2(difference.cos()) * (dt * 17.).min(1.);
        }
        // Northstar stops at the linked parking tile. Cover the last few
        // metres to the cabinet with a step instead of snapping to the pad.
        let destination = position;
        if task || self.working > 0.01 {
            position = self.position + (position - self.position).clamp_length_max(4.25 * dt);
        }
        let step = position.distance(self.position);
        let blend = (dt * 9.).min(1.);
        let on_task = task
            && position.distance_squared(destination) < 0.01
            && self.work_face.is_none_or(|goal| goal.dot(facing) > 0.998);
        self.walking += ((if step > 0.001 && !on_task { 1. } else { 0. }) - self.walking) * blend;
        if on_task && self.work_face.is_some() && matches!(role, Role::Hacker(_) | Role::Robber(_))
        {
            // A controlled two-handed lift. The tool solver eases both ends.
            self.working = (self.working + dt / 0.49).min(1.);
        } else {
            self.working += ((if on_task { 1. } else { 0. }) - self.working) * blend;
        }
        // At accelerated simulation speeds, cap the leg cadence for readability.
        let pace = if self.rush > 0.5 { 5.6 } else { 2.9 };
        let cycle = rig::stride(role, self.rush > 0.5);
        self.stride = (self.stride + step.min(pace * dt) * TAU / cycle) % TAU;
        self.position = position;
        self.time = time;
    }
}

struct Actor {
    role: Role,
    pose: Motion,
    skin: rig::Skin,
    parts: Vec<(Bone, Entity)>,
    meter_stowed: bool,
    cutter: Option<grinder::Kit>,
    contact: Vec<Entity>,
    seen: bool,
}

impl Actor {
    fn remove(&self, commands: &mut Commands) {
        if let Some(kit) = &self.cutter {
            kit.remove(commands);
        }
        for part in self
            .parts
            .iter()
            .map(|(_, entity)| *entity)
            .chain(self.contact.iter().copied())
            .chain(self.skin.joints)
            .chain([self.skin.body])
        {
            commands.entity(part).try_despawn();
        }
    }
}

#[derive(Default)]
struct Cast {
    actors: HashMap<Entity, Actor>,
    meshes: HashMap<Role, Vec<(Bone, Handle<Mesh>)>>,
    fabric: Option<Handle<StandardMaterial>>,
    lacquer: Option<Handle<StandardMaterial>>,
    glass: Option<Handle<StandardMaterial>>,
    tools: Option<grinder::Stock>,
}

fn helmet_fit(role: Role, head: Transform) -> Transform {
    // Place the shell and visor over the same fitted skull.
    let (dx, dy, dz, h) = match role.costume().0 {
        cast::Model::Pilot => (0.003, -0.012, -0.063, 0.975),
        cast::Model::Skater => (0.003, -0.019, -0.071, 0.94),
        cast::Model::Mechanic => (0., -0.009, -0.062, 0.99),
        _ => (0., 0., 0., 1.),
    };
    head.mul_transform(Transform::from_xyz(dx, dy, dz).with_scale(vec3(1., h, 1.)))
}

fn rider_finish(glass: bool) -> StandardMaterial {
    let (coat, roughness, metal) = if glass {
        (0.9, 0.136, 0.42)
    } else {
        (0.66, 0.258, 0.18)
    };
    StandardMaterial {
        clearcoat: coat,
        clearcoat_perceptual_roughness: if glass { 0.106 } else { 0.19 },
        ..lot::finish(0xffffff, roughness, metal)
    }
}

fn actor_meshes(role: Role, meshes: &mut Assets<Mesh>) -> Vec<(Bone, Handle<Mesh>)> {
    let parts = match role {
        Role::Rider(..) => vec![Bone::Helmet, Bone::Visor],
        Role::Cabin(_) | Role::Robber(_) => vec![],
        Role::Customer(_) | Role::Hacker(_) | Role::Technician(_) => vec![Bone::Prop],
    };
    parts
        .into_iter()
        .map(|bone| (bone, meshes.add(geometry(bone, role))))
        .collect()
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn sync(
    mut commands: Commands,
    scene: Res<Scene>,
    clock: Res<GameClock>,
    (staff, hero, mut approach, mut contact): (
        Res<TechnicianState>,
        Res<HeroAssignment>,
        ResMut<TechnicianApproach>,
        ResMut<kilowatt_tycoon::resources::ServiceContact>,
    ),
    sites: Res<MultiSiteManager>,
    poses: Res<traffic::Poses>,
    (ports, work, garage): (
        Res<traffic::Ports>,
        Res<super::handling::Handling>,
        Res<super::garage::Garage>,
    ),
    mut live: ResMut<Actors>,
    people: Query<
        (
            Entity,
            &BelongsToSite,
            &GlobalTransform,
            Option<&Technician>,
            Has<super::garage::Mechanic>,
            Option<&Robber>,
            Option<&Hacker>,
            Option<&HackerTarget>,
            Option<&Driver>,
            Option<&AmbientVehicle>,
            Option<&VehicleMovement>,
            Option<&kilowatt_tycoon::network::NetworkVehicle>,
        ),
        Or<(
            With<Technician>,
            With<super::garage::Mechanic>,
            With<Robber>,
            With<Hacker>,
            With<Driver>,
            With<AmbientVehicle>,
            With<EmergencyFiretruck>,
        )>,
    >,
    transforms: Query<(&GlobalTransform, Option<&Charger>)>,
    stolen: Query<&StolenCable>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut cast: Local<Cast>,
    shade: Res<rig::Shade>,
    library: rig::Library,
) {
    let Cast {
        actors,
        meshes: cache,
        fabric,
        lacquer,
        glass,
        tools,
    } = &mut *cast;
    live.exterior.clear();
    live.grinding.clear();
    live.cuts.clear();
    live.loot.clear();
    live.motors.clear();
    live.legs.clear();
    live.cabin.clear();
    live.stationed.clear();
    approach.0 = None;
    let locate = |gt: &GlobalTransform| scene.map(gt.translation().truncate());
    let charger = |entity| transforms.get(entity).ok().map(|(gt, _)| locate(gt));
    for (
        entity,
        site,
        gt,
        tech,
        manual,
        robber,
        hacker,
        attack,
        driver,
        ambient,
        movement,
        network,
    ) in &people
    {
        let seconds = if manual {
            garage.active.as_ref().map_or(0., |s| s.work().elapsed)
        } else {
            clock.total_real_time
        };
        let identity = network.map_or_else(|| entity.index_u32(), |n| n.appearance);
        let time = seconds + (identity % 53) as f32 * 0.423;
        let mut fixed = None;
        let mut service = None;
        let mut cabin = None;
        if !scene.active || scene.site != Some(site.site_id) {
            continue;
        }
        let cutting =
            robber.is_some() || hacker.is_some_and(|h| h.attack_type == HackerAttackType::CableCut);
        let machine = tech
            .map(|t| t.target_charger)
            .or_else(|| robber.map(|t| t.target_charger))
            .or_else(|| attack.filter(|_| cutting).map(|a| a.0))
            .and_then(|e| transforms.get(e).ok()?.1);
        let model = machine.map(super::equipment::model_for);
        let cut = machine.filter(|_| cutting).and_then(|charger| {
            let base =
                super::equipment::mounting(&scene, sites.active_site()?, charger.grid_position?);
            Some(grinder::Target::new(base, model?))
        });
        let (role, task, target, radius) = if manual {
            let Some(s) = garage.active.as_ref().filter(|s| s.show_worker()) else {
                continue;
            };
            if !s.travelling() {
                fixed = Some(s.worker_pose);
            }
            (Role::Technician(staff.gender), false, None, 0.)
        } else if let Some(tech) = tech {
            if tech.phase == TechnicianPhase::Exited {
                continue;
            }
            (
                Role::Technician(staff.gender),
                tech.phase == TechnicianPhase::Working,
                charger(tech.target_charger),
                model.map_or(0.82, |m| super::charger::size(m).depth * 0.5 + 0.545),
            )
        } else if let Some(robber) = robber {
            if robber.phase == RobberPhase::Gone {
                continue;
            }
            (
                Role::Robber(robber.variant),
                robber.phase == RobberPhase::Stealing,
                charger(robber.target_charger),
                0.87,
            )
        } else if let Some(hacker) = hacker {
            if hacker.phase == HackerPhase::Gone {
                continue;
            }
            let radius = match hacker.attack_type {
                HackerAttackType::TransformerOverload => 3.5,
                HackerAttackType::PriceSlash | HackerAttackType::CableCut => 0.89,
            };
            (
                Role::Hacker(hacker.variant),
                hacker.phase == HackerPhase::Hacking,
                Some(
                    attack
                        .and_then(|target| charger(target.0))
                        .unwrap_or_else(|| scene.map(hack_target(hacker, &sites))),
                ),
                radius,
            )
        } else {
            let Some(body) = poses.body.get(&entity) else {
                continue;
            };
            let kind = driver
                .map(|d| d.vehicle_type)
                .or_else(|| ambient.map(|v| v.vehicle_type))
                .unwrap_or(VehicleType::Firetruck);
            // A waiting or frustrated driver stays in the cabin until
            // the unit is available. A snapshot without live hardware may
            // still have the original parked customer and no controller.
            let parked = driver
                .is_some_and(|d| d.assigned_bay.is_some() && d.state == DriverState::Charging)
                && movement.is_none_or(|m| m.phase == MovementPhase::Parked);
            let ride = matches!(
                kind,
                VehicleType::Scooter | VehicleType::Motorcycle | VehicleType::Snowmobile
            );
            let variant = actors
                .get(&entity)
                .and_then(|a| a.role.look())
                .unwrap_or_else(|| {
                    if network.is_some() {
                        return (identity % u32::from(cast::DRIVERS)) as u8;
                    }
                    let seed = (identity.wrapping_mul(2654435761) >> 24) as u8;
                    let active = actors.values().map(|a| a.role);
                    if kind == VehicleType::Firetruck {
                        cast::FIRE
                    } else if kind.is_quarry() {
                        cast::quarry(seed, active)
                    } else if ride {
                        cast::rider(seed, active)
                    } else {
                        cast::customer(
                            seed,
                            active,
                            kind == VehicleType::Speedboat,
                            sites.active_site().map(|s| s.archetype),
                        )
                    }
                });
            let outside = if ride {
                Role::Rider(kind, variant)
            } else {
                Role::Customer(variant)
            };
            if let Some(frame) = work.get(entity) {
                service = Some((frame, kind, variant));
                fixed = Some(frame.root);
                (outside, false, None, 0.)
            } else if parked {
                let inlet = ports.0.get(&entity).copied().unwrap_or(body.translation);
                let charger = driver.and_then(|d| d.assigned_charger).and_then(charger);
                fixed = Some(beside(*body, inlet, charger, variant, kind));
                (outside, false, None, 0.)
            } else if ride {
                fixed = Some(
                    Transform::from_translation(body.translation)
                        .with_rotation(body.rotation * Quat::from_rotation_y(TAU * 0.5)),
                );
                (outside, false, None, 0.)
            } else if let Some((root, seat)) = cabin::driver(kind, entity, *body, variant) {
                fixed = Some(root);
                cabin = Some(seat);
                (Role::Cabin(variant), false, None, 0.)
            } else {
                continue;
            }
        };
        let release = tech.and_then(|_| work.rescuer(super::handling::Helper::Technician(entity)));
        let at_inlet =
            release.is_some() || (tech.is_some() && machine.is_some_and(|c| c.connectors.jammed));
        let target = cut.map(|c| c.center).or(target).filter(|_| !at_inlet);
        let radius = cut.map_or(radius, |c| c.radius);
        if actors
            .get(&entity)
            .is_some_and(|old| old.role != role || old.cutter.is_some() != cutting)
            && let Some(old) = actors.remove(&entity)
        {
            old.remove(&mut commands);
        }
        // Moving incident sprites offset Y for their 2D bob. Ground the 3D
        // gait at its unmodified world position. Stationary actors may be
        // parented to the site, so keep their propagated transform intact.
        let mut anchor = gt.translation().truncate();
        if let Some(r) = robber
            && matches!(
                r.phase,
                RobberPhase::WalkingToCharger | RobberPhase::Fleeing
            )
        {
            anchor.y = r.base_y;
        } else if let Some(h) = hacker
            && matches!(h.phase, HackerPhase::Infiltrating | HackerPhase::Fleeing)
        {
            anchor.y = h.base_y;
        }
        let pos = if manual {
            garage.active.as_ref().unwrap().worker_pose.translation
        } else {
            scene.map(anchor)
        };
        let actor = match actors.entry(entity) {
            std::collections::hash_map::Entry::Occupied(entry) => entry.into_mut(),
            std::collections::hash_map::Entry::Vacant(entry) => {
                let Some(skin) = library.outdoor(&mut commands, role, &mut meshes, &mut mats)
                else {
                    continue;
                };
                #[cfg(not(target_arch = "wasm32"))]
                commands.entity(skin.body).insert(WornBy(entity));
                let surface = if matches!(role, Role::Rider(..)) {
                    lacquer.get_or_insert_with(|| mats.add(rider_finish(false)))
                } else {
                    fabric.get_or_insert_with(|| mats.add(lot::finish(0xffffff, 0.435, 0.096)))
                };
                let model = cache
                    .entry(role)
                    .or_insert_with(|| actor_meshes(role, &mut meshes));
                let parts = model
                    .iter()
                    .filter(|(bone, _)| !cutting || !matches!(bone, Bone::Prop))
                    .map(|(bone, mesh)| {
                        let material = if matches!(bone, Bone::Visor) {
                            glass
                                .get_or_insert_with(|| mats.add(rider_finish(true)))
                                .clone()
                        } else {
                            surface.clone()
                        };
                        let id = commands
                            .spawn((
                                Mesh3d(mesh.clone()),
                                MeshMaterial3d(material),
                                Pickable::IGNORE,
                            ))
                            .id();
                        (*bone, id)
                    })
                    .collect();
                let mut pose = Motion::new(pos, time - 0.25);
                pose.working = if task { 1. } else { 0. };
                let contact = if matches!(role, Role::Cabin(_)) {
                    Vec::new()
                } else {
                    vec![shade.spawn(&mut commands), shade.spawn(&mut commands)]
                };
                entry.insert(Actor {
                    skin,
                    role,
                    pose,
                    parts,
                    meter_stowed: false,
                    cutter: cutting.then(|| {
                        tools
                            .get_or_insert_with(|| grinder::Stock::new(&mut meshes, &mut mats))
                            .spawn(&mut commands, &mut meshes)
                    }),
                    contact,
                    seen: true,
                })
            }
        };
        actor.seen = true;
        let pose = &mut actor.pose;
        pose.cabin = cabin;
        pose.helmet = matches!(role, Role::Rider(..));
        pose.rush = if robber.is_some_and(|r| r.phase == RobberPhase::Fleeing)
            || hacker.is_some_and(|h| h.phase == HackerPhase::Fleeing)
        {
            1.
        } else {
            0.
        };
        let impatient = if driver.is_some_and(|d| {
            matches!(d.mood, DriverMood::Impatient | DriverMood::Angry)
                || d.state == DriverState::Frustrated
        }) {
            1.
        } else {
            0.
        };
        pose.impatience += (impatient - pose.impatience) * ((time - pose.time) * 6.).clamp(0., 1.);
        let taking = stolen.get(entity).ok().zip(cut).zip(robber);
        let root = if let Some(root) = fixed {
            pose.time = time;
            pose.steering = poses.steering.get(&entity).copied().unwrap_or(0.);
            root
        } else if let Some(((loot, goal), thief)) = taking {
            goal.depart(
                pose,
                role,
                pos,
                scene.map(thief.move_target),
                loot.elapsed,
                time,
            )
        } else {
            let drawing_back = !task && actor.cutter.as_ref().is_some_and(|kit| kit.withdraw(time));
            let planted = task || drawing_back;
            pose.work_face = if let Some(goal) = cut {
                planted.then_some(goal.face)
            } else {
                target.filter(|_| task && radius < 2.).and_then(|pad| {
                    let site = sites.active_site()?;
                    let map = super::input::SiteProjection {
                        center: scene.center,
                    };
                    let (x, y) = SiteGrid::world_to_grid(map.world(pad) - site.world_offset());
                    let (_, bay_y) = site.grid.get_tile(x, y)?.linked_parking_bay?;
                    let sign = if bay_y > y { -1. } else { 1. };
                    // A hero works at the left edge of the control panel.
                    // Use the right side for a second pair of hands.
                    let pair = tech.is_some_and(|t| hero.guards(site.id, t.target_charger));
                    Some(vec3(if pair { -0.54 } else { 0.26 }, 0., -1.).normalize() * sign)
                })
            };
            pose.update(
                role,
                if drawing_back { pose.position } else { pos },
                target,
                planted && !at_inlet,
                radius,
                time,
            );
            if let Some(t) = tech
                && (t.phase == TechnicianPhase::WalkingToCharger
                    || (task && !at_inlet && pose.working < 0.88))
            {
                approach.0 = Some(t.target_charger);
            }
            if let Some(model) = model.filter(|_| tech.is_some())
                && let Some(face) = pose.work_face
            {
                let size = super::charger::size(model);
                let contact = if model == 1 {
                    vec3(0., 1.08, 0.5 * size.depth + 0.033)
                } else {
                    vec3(-0.07, 1.19, 0.5 * size.depth + 0.057)
                };
                let sign = -face.z.signum();
                let turn = Quat::from_rotation_y(-face.x.atan2(face.z));
                let local = |p: Vec3| Vec3::Z * radius + turn * (p * vec3(sign, 1., sign));
                pose.touch = local(contact);
                pose.brace = local(vec3(
                    -0.32 * size.width,
                    size.grip - 0.17,
                    size.depth * 0.5 + 0.012,
                ));
            }
            let floor = if at_inlet {
                0.
            } else if task && radius > 3. {
                0.16
            } else if planted {
                0.055
            } else {
                0.
            };
            Transform::from_translation(pose.position + Vec3::Y * floor * pose.working)
                .with_rotation(Quat::from_rotation_y(pose.yaw))
        };
        let helper_frame = release.map(|(_, _, frame, r)| r.grip(*frame));
        let mut tool = None;
        let (root, mut solved) = if let Some((frame, kind, look)) = service {
            if let Some(t) = frame.board {
                handling::board(
                    &actor.skin,
                    look,
                    kind,
                    entity,
                    frame.body,
                    frame.root,
                    t,
                    pose,
                )
            } else {
                (
                    root,
                    handling::visit(
                        &actor.skin,
                        look,
                        root,
                        pose,
                        frame.action,
                        |distance| work.path_frame(entity, distance),
                        |point| work.floor(entity, point),
                    ),
                )
            }
        } else if let (Some(frame), Some((_, _, _, r))) = (helper_frame, release) {
            // Turn to the port, put the tool away and take the weight
            // under the barrel before squeezing the latch with the thumb.
            let turn = (r.elapsed / 0.33).min(1.);
            let face = root
                .rotation
                .slerp(frame.root.rotation, turn * turn * (3. - 2. * turn));
            let at = frame.root.with_rotation(face);
            if turn >= 1. {
                let dir = face * Vec3::Z;
                pose.yaw = dir.x.atan2(dir.z);
            }
            pose.position = at.translation;
            let solved = handling::visit(&actor.skin, 0, at, pose, frame.action, |_| None, |_| 0.);
            (at, solved)
        } else if let Some(kit) = &mut actor.cutter {
            let remaining = robber
                .map(|r| r.steal_timer)
                .or_else(|| hacker.map(|h| h.hack_timer));
            let cut = cut.map(|goal| kit.advance(goal, remaining.filter(|_| task), pose));
            let take = taking.map(|((loot, goal), _)| goal.take(root, pose, loot.elapsed));
            let (solved, hit, grip) = grinder::solve(&actor.skin, role, pose, root, cut, take);
            if let (Some(take), Some(((loot, _), thief))) = (take, taking) {
                let legs = [1, 5].map(|i| {
                    std::array::from_fn(|k| root.transform_point(solved.joints[i + k].translation))
                });
                live.loot.insert(
                    thief.target_charger,
                    Loot {
                        carrier: entity,
                        elapsed: loot.elapsed,
                        lead: take.deployment(root, legs),
                    },
                );
            }
            tool = Some(grip);
            let actual = hit.filter(|_| task);
            let unit = robber
                .map(|r| r.target_charger)
                .or_else(|| attack.map(|a| a.0));
            let powered = task && pose.working > 0.16 && cut.is_some();
            if powered && let Some(unit) = unit {
                live.motors.insert(entity, unit);
                if let (Some(anchor), Some(goal)) = (actual, cut) {
                    live.grinding.insert(entity, anchor.translation);
                    live.cuts.insert(unit, goal.grind);
                }
            }
            kit.display(
                &mut commands,
                &mut meshes,
                root.mul_transform(solved.prop),
                time,
                actual,
                powered,
            );
            (root, solved)
        } else {
            (root, pose.solve(role, &actor.skin.bind))
        };
        let on_foot = service.is_some_and(|(frame, ..)| frame.board.is_none_or(|t| t > 0.48));
        if cabin.is_some() || (service.is_some() && !on_foot && !matches!(role, Role::Rider(..))) {
            live.cabin.insert(entity, root);
        } else {
            live.exterior.insert(entity, root);
            if service.map_or(matches!(role, Role::Customer(_)), |(frame, ..)| {
                frame.stationed()
            }) || (task && pose.working > 0.85)
                || release.is_some()
            {
                live.stationed.insert(entity);
            }
        }
        if on_foot || release.is_some() {
            live.legs.insert(
                entity,
                [1, 5].map(|i| {
                    std::array::from_fn(|k| root.transform_point(solved.joints[i + k].translation))
                }),
            );
        }
        // Move each contact patch from heel to toe as the shoe rolls.
        // The shoe entering the cab must not cast a floating dark disc.
        let standing = if service.is_some() {
            on_foot
        } else {
            !matches!(role, Role::Cabin(_) | Role::Rider(..))
        };
        let feet = standing.then(|| {
            rig::shade(
                role,
                &solved.joints,
                root,
                |point| {
                    if service.is_some() {
                        work.floor(entity, point)
                    } else {
                        root.translation.y
                    }
                },
                0.014,
            )
        });
        for (i, &shadow) in actor.contact.iter().enumerate() {
            let transform = feet.map_or(Transform::IDENTITY, |pair| pair[i]);
            let visible = standing && transform.scale.x > 0.025;
            let visible = if visible {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            };
            commands
                .entity(shadow)
                .insert((transform, GlobalTransform::from(transform), visible));
        }
        // Propagation already ran. Write the joint palette in world space so
        // the main and shadow passes sample the current vehicle transform.
        let mut place = |entity, local| {
            let world = root.mul_transform(local);
            commands
                .entity(entity)
                .insert((world, GlobalTransform::from(world)));
        };
        let close = service.map(|(f, ..)| f).or(helper_frame.as_ref());
        let held = if let Some(t) = close.and_then(|f| f.board) {
            // Release the controls with the same opening as the wrists.
            let t = handling::leave_controls(t);
            (t < 1.).then_some(hands::Held::Steering(1. - t))
        } else if tool.is_none() && !at_inlet && !actor.meter_stowed {
            hands::Held::new(role, pose, solved.prop, close.map(|f| f.action.wait))
        } else {
            tool
        };
        hands::articulate(&mut solved.joints, &actor.skin.bind, root, close, held);
        if let (Some(frame), Some((unit, driver, _, r))) = (helper_frame, release)
            && r.engaged()
            && (hands::gap(&solved.joints, root, &frame) - hands::PAD).abs() < 0.004
        {
            contact.technician = Some((unit, driver));
        }
        for (joint, local) in actor.skin.joints.into_iter().zip(solved.joints) {
            place(joint, local);
        }
        for &(bone, part) in &actor.parts {
            let local = match bone {
                Bone::Helmet | Bone::Visor => helmet_fit(role, solved.joints[17]),
                Bone::Prop => solved.prop,
            };
            place(part, local);
        }
        if let Some(tech) = tech {
            // Pocket the meter on the way to a rescue. Do not materialize
            // it in the hand that just let go as the worker turns to leave.
            if tech.phase != TechnicianPhase::WalkingToExit {
                actor.meter_stowed = at_inlet;
            }
            for &(_, part) in &actor.parts {
                commands.entity(part).insert(if actor.meter_stowed {
                    Visibility::Hidden
                } else {
                    Visibility::Inherited
                });
            }
        }
        if matches!(role, Role::Customer(_)) {
            for &(bone, part) in &actor.parts {
                if matches!(bone, Bone::Prop) {
                    commands.entity(part).insert(
                        if service.is_some_and(|(f, ..)| !role.phone() || f.action.wait <= 0.28) {
                            Visibility::Hidden
                        } else {
                            Visibility::Inherited
                        },
                    );
                }
            }
        }
    }
    actors.retain(|_, actor| {
        if std::mem::take(&mut actor.seen) {
            return true;
        }
        actor.remove(&mut commands);
        false
    });
}
/// Older untagged price events can target the parking bay. Resolve that
/// bay's appliance to keep the operator outside the parked vehicle.
fn hack_target(h: &Hacker, sites: &MultiSiteManager) -> Vec2 {
    if h.attack_type == HackerAttackType::PriceSlash
        && let Some(site) = sites.active_site()
    {
        let offset = site.world_offset();
        let (x, y) = SiteGrid::world_to_grid(h.target_pos - offset);
        if let Some((a, b)) = site.grid.get_tile(x, y).and_then(|t| t.linked_charger_pad) {
            return SiteGrid::grid_to_world(a, b) + offset;
        }
    }
    h.target_pos
}

fn beside(
    car: Transform,
    inlet: Vec3,
    charger: Option<Vec3>,
    variant: u8,
    kind: VehicleType,
) -> Transform {
    let lateral = car.rotation * Vec3::X;
    let side = if (inlet - car.translation).dot(lateral) > 0. {
        -1.
    } else {
        1.
    };
    let gap = match kind {
        VehicleType::Scooter | VehicleType::Motorcycle | VehicleType::Snowmobile => 0.86,
        VehicleType::Bus | VehicleType::Semi | VehicleType::Firetruck => 1.53,
        _ => 1.38,
    };
    // Some long vehicles use an offset pad. Keep the person parallel to
    // the body even when that pad is a little off the centreline.
    let axis = car.rotation * Vec3::Z;
    let toward = if charger.is_some_and(|p| (p - car.translation).dot(axis) < 0.) {
        -axis
    } else {
        axis
    };
    // Stance variation is independent of the number of outfits.
    let stance = usize::from(variant % 8);
    let point = car.translation
        + lateral * side * gap
        + toward * [0.1, 0.53, -0.41, 1.02, 0.52, -0.17, 0.73, 0.23][stance];
    let face =
        toward * [0.98, 0.61, -1., 0.91, 0.25, -0.75, 0.96, 0.7][stance] - lateral * side * 0.39;
    let size = [1.0, 1.02, 1.016, 0.99, 0.99, 1.03, 0.975, 1.015][stance];
    Transform::from_translation(point)
        .with_rotation(Quat::from_rotation_y(face.x.atan2(face.z)))
        .with_scale(Vec3::splat(size))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parked_people_avoid_the_cable_and_stay_inside_the_bay() {
        for yaw in [0., TAU * 0.5] {
            let car = Transform::from_rotation(Quat::from_rotation_y(yaw));
            for look in 0..cast::DRIVERS {
                let port = car.transform_point(vec3(-0.74, 0.49, 1.36));
                let person = beside(car, port, Some(Vec3::Z * 4.), look, VehicleType::Sedan);
                let side = car.rotation.inverse() * person.translation;
                assert!(side.x > 1.19 && side.x < 1.5 && side.z.abs() < 1.1);
                assert_eq!(person.translation.y, 0.);
            }
        }
    }

    #[test]
    fn operator_walks_around_the_cabinet_before_reaching_the_display() {
        let mut pose = Motion::new(Vec3::Z, 0.);
        pose.work_face = Some(Vec3::Z);
        for step in 1..=90 {
            pose.update(
                Role::Technician(TechnicianGender::Male),
                Vec3::ZERO,
                Some(Vec3::ZERO),
                true,
                0.9,
                step as f32 / 30.,
            );
            assert!(pose.position.length() > 0.86);
        }
        assert!(pose.position.distance(-0.9 * Vec3::Z) < 0.001);
        assert!(pose.working > 0.98);
    }

    #[test]
    fn movement_uses_the_original_clock_and_stops_outside_the_cabinet() {
        let mut pose = Motion::new(Vec3::X * 3., 0.);
        pose.update(
            Role::Technician(TechnicianGender::Male),
            Vec3::X * 2.,
            Some(Vec3::ZERO),
            false,
            0.9,
            0.2,
        );
        assert!(pose.walking > 0.);
        let step = pose.stride;
        pose.update(
            Role::Technician(TechnicianGender::Male),
            Vec3::X * 2.,
            Some(Vec3::ZERO),
            false,
            0.9,
            0.2,
        );
        assert_eq!(pose.stride, step);
        pose.update(
            Role::Technician(TechnicianGender::Male),
            Vec3::ZERO,
            Some(Vec3::ZERO),
            true,
            0.9,
            0.4,
        );
        assert!(pose.position.x > 0.9);
        pose.update(
            Role::Technician(TechnicianGender::Male),
            Vec3::ZERO,
            Some(Vec3::ZERO),
            true,
            0.9,
            0.6,
        );
        assert!((pose.position.x - 0.9).abs() < 0.001);
        assert_eq!(pose.working, 1.);
        assert_eq!(pose.walking, 0.);
    }
}
