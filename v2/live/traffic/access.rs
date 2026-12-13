//! Boarding and connector contacts, in chassis metres (-Z forward, +X right).
//! Car-specific scale is included. The final grid scale belongs to Poses.body.
pub(in crate::live) use super::special::Parts as Inlets;
use super::{driver_seat, vehicle};
use bevy::prelude::*;
use kilowatt_tycoon::components::VehicleType::{self, *};
pub(in crate::live) const INSPECTION_LAYER: usize = 12;

#[cfg(test)]
mod clearance;
#[cfg(test)]
pub(in crate::live) use clearance::panels;

/// A car keeps its combo inlet when it stops at a Level 2 dispenser.
/// Use the same vehicle rule for the body, flap and inspection bench.
pub(in crate::live) fn combo_inlet(kind: VehicleType) -> bool {
    kind.is_compatible_with(kilowatt_tycoon::components::ChargerType::DcFast)
}

/// Reuse the vehicle's actual open receptacle on the inspection bench.
/// At 1:1 scale, (0,0,0) is the mating face and +Z points at the plug.
/// Return the two light pipes so the bench can drive them with its latch.
pub(in crate::live) fn sample_inlet(
    parent: &mut ChildSpawnerCommands,
    inlet: kilowatt_tycoon::components::ConnectorStandard,
    parts: &Inlets,
) -> Entity {
    parts.sample_inlet(parent, inlet)
}

/// The exposed terminal at its installed depth, centred in the XY plane.
pub(in crate::live) fn sample_pin(parent: &mut ChildSpawnerCommands, index: usize, parts: &Inlets) {
    parts.sample_pin(parent, index);
}

#[derive(Clone, Copy, Debug)]
pub(in crate::live) struct Doorway {
    pub seat: Vec3,
    pub sill: Vec3,
    pub step: Option<Vec3>,
    pub ground: Vec3,
    pub handle: Vec3,
    pub grab: Vec3,
    pub hinged: bool,
    pub(super) pivot: Vec3,
    pub(super) angle: f32,
    pub(super) slide: Vec3,
}

impl Doorway {
    pub fn handle_at(self, open: f32) -> Vec3 {
        self.motion(open).transform_point(self.handle)
    }

    pub(super) fn motion(self, open: f32) -> Transform {
        let t = open.clamp(0., 1.);
        let rotation = Quat::from_rotation_y(self.angle * t);
        let slide = vec3(self.slide.x * (t * 4.).min(1.), 0., self.slide.z * t);
        Transform::from_translation(self.pivot - rotation * self.pivot + slide)
            .with_rotation(rotation)
    }
}

pub(in crate::live) fn door(kind: VehicleType, variant: Option<u32>) -> Doorway {
    if kind.is_quarry() {
        return super::quarry::door(kind);
    }
    if kind == CamperVan {
        return super::camper::door();
    }
    if kind == Speedboat {
        use super::marine::*;
        return Doorway {
            seat: driver_seat().hip,
            sill: SILL,
            step: None,
            ground: GROUND,
            handle: GRAB,
            grab: GRAB,
            hinged: false,
            pivot: Vec3::ZERO,
            angle: 0.,
            slide: Vec3::ZERO,
        };
    }
    if let Some(v) = variant {
        let (scale, hip, sill, latch, pin) = match v % 6 {
            0 => (
                1.,
                vec3(-0.36, 0.544, 0.103),
                vec3(-0.782, 0.321, -0.042),
                vec3(-0.899, 0.836, 0.119),
                vec3(-0.865, 0., -0.794),
            ),
            1 => (
                0.945,
                vec3(-0.36, 0.545, 0.168),
                vec3(-0.795, 0.321, -0.033),
                vec3(-0.919, 0.857, 0.103),
                vec3(-0.884, 0., -0.771),
            ),
            2 | 5 => (
                0.915,
                vec3(-0.41, 0.782, 0.082),
                vec3(-0.865, 0.486, -0.092),
                vec3(-0.989, 0.964, 0.063),
                vec3(-0.958, 0., -0.827),
            ),
            _ => (
                0.98,
                vec3(-0.37, 0.548, 0.108),
                vec3(-0.814, 0.323, -0.082),
                vec3(-0.904, 0.801, 0.054),
                vec3(-0.885, 0., -0.889),
            ),
        };
        return Doorway {
            seat: hip * scale,
            sill: sill * scale,
            step: None,
            ground: vec3(-1.34, 0., 0.23),
            handle: latch * scale,
            grab: vec3(sill.x, latch.y + 0.149, latch.z + 0.105) * scale,
            hinged: true,
            pivot: pin * scale,
            angle: -1.07,
            slide: Vec3::ZERO,
        };
    }
    if matches!(kind, Scooter | Motorcycle | Snowmobile) {
        let (seat, sill, grip) = if kind == Snowmobile {
            (
                vec3(0., 0.817, 0.25),
                vec3(-0.245, 0.306, 0.047),
                vec3(-0.339, 1.095, -0.235),
            )
        } else if kind == Scooter {
            (
                vec3(0., 0.815, 0.24),
                vec3(-0.145, 0.343, -0.05),
                vec3(-0.303, 0.976, -0.21),
            )
        } else {
            (
                vec3(0., 0.841, 0.25),
                vec3(-0.21, 0.32, 0.08),
                vec3(-0.33, 1.07, -0.30),
            )
        };
        return Doorway {
            seat,
            sill,
            step: None,
            ground: vec3(if kind == Snowmobile { -0.92 } else { -0.65 }, 0., 0.1),
            handle: grip,
            grab: grip,
            hinged: false,
            pivot: Vec3::ZERO,
            angle: 0.,
            slide: Vec3::ZERO,
        };
    }
    if let Some(seat) = driver_seat(kind) {
        let (sill, step, ground, handle, grab, pivot, angle) = match kind {
            Pickup => (
                vec3(-0.836, 0.501, -0.275),
                Some(vec3(-1.001, 0.302, -0.274)),
                vec3(-1.34, 0., -0.11),
                vec3(-0.932, 0.944, -0.24),
                vec3(-0.848, 1.12, -0.074),
                vec3(-0.878, 0., -0.805),
                -1.19,
            ),
            Tractor => (
                vec3(-0.636, 0.873, 0.146),
                Some(vec3(-0.942, 0.367, -0.022)),
                vec3(-1.23, 0., 0.32),
                vec3(-0.718, 1.5, 0.427),
                vec3(-0.796, 1.42, 0.595),
                vec3(-0.659, 0., 0.024),
                -1.22,
            ),
            Bus => (
                vec3(0.835, 0.758, 0.921),
                Some(vec3(1.082, 0.444, 0.921)),
                vec3(1.46, 0., 0.921),
                vec3(1.15, 1.328, 0.558),
                vec3(0.972, 1.38, 0.421),
                Vec3::ZERO,
                0.,
            ),
            _ => (
                vec3(-0.959, 0.975, -0.369),
                Some(vec3(-1.177, 0.484, -0.189)),
                vec3(-1.45, 0., -0.23),
                vec3(-1.111, 1.318, -0.291),
                vec3(-1.109, 1.31, -0.089),
                vec3(-1.053, 0., -1.484),
                -0.636,
            ),
        };
        return Doorway {
            seat: seat.hip,
            sill,
            step,
            ground,
            handle,
            grab,
            hinged: kind != Bus,
            pivot,
            angle,
            slide: if kind == Bus {
                vec3(0.137, 0., 0.969)
            } else {
                Vec3::ZERO
            },
        };
    }
    door(kind, Some(default_variant(kind)))
}

fn default_variant(kind: VehicleType) -> u32 {
    match kind {
        Sedan => 1,
        Suv => 2,
        Crossover => 3,
        _ => 0,
    }
}

/// Surface sampled on the painted panel. Origin is the mating face, with
/// the outward connector axis along +Z and the key at local twelve o'clock.
pub(in crate::live) fn inlet(kind: VehicleType, variant: Option<u32>) -> Transform {
    let (surface, normal) = match kind {
        Snowmobile => (super::sled::PORT, Vec3::NEG_X),
        Speedboat => return super::marine::inlet(),
        CamperVan => return super::camper::inlet(),
        HaulTruck | WheelLoader | Excavator | Bulldozer => (super::quarry::port(kind), Vec3::NEG_X),
        Compact | Sedan | Suv | Crossover => {
            match variant.unwrap_or_else(|| default_variant(kind)) % 6 {
                0 => (vec3(0.886, 0.76, -1.02), vec3(1., 0.08, 0.04)),
                1 => (vec3(-0.91, 0.85, 1.68) * 0.945, vec3(-0.92, 0.38, 0.06)),
                // Keep the bottom of the gasket above the open wheel arch.
                2 | 5 => (vec3(0.995, 0.997, 1.62) * 0.915, vec3(1., 0., 0.02)),
                _ => (vec3(-0.927, 0.85, 1.68) * 0.98, vec3(-0.94, 0.33, 0.05)),
            }
        }
        Scooter => (vec3(-0.230, 0.567, 0.452), vec3(-0.98, 0.17, -0.05)),
        // The upper edge stays on the orange panel below the tank return.
        Motorcycle => (vec3(-0.204, 0.822, -0.28), vec3(-0.986, 0.15, -0.07)),
        Pickup => (vec3(0.908, 0.89, 1.0), Vec3::X),
        Tractor => (vec3(0.582, 1.03, -0.38), vec3(1., 0.075, 0.)),
        Bus => (vec3(-1.113, 0.83, 0.3), Vec3::NEG_X),
        Semi => (vec3(-1.075, 1.18, 0.33), Vec3::NEG_X),
        Firetruck => (vec3(-1.105, 1.18, 0.33), Vec3::NEG_X),
    };
    let normal = normal.normalize();
    let right = Vec3::Y.cross(normal).normalize();
    let up = normal.cross(right);
    Transform::from_translation(surface + normal * 0.045)
        .with_rotation(Quat::from_mat3(&Mat3::from_cols(right, up, normal)))
}

/// Both hand tracking and the model use this physical hinge and pull lip.
pub(super) struct Cover {
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Cover {
    pub fn new(bike: bool) -> Self {
        let (y, width, height) = if bike {
            // Leave room above the round inlet for the raised latch.
            // The lower edge and pull lip stay in the rider's reach.
            (0.0055, 0.119, 0.134)
        } else {
            (-0.025, 0.154, 0.194)
        };
        Self { y, width, height }
    }
    pub fn pin(&self) -> Vec3 {
        vec3(0., self.y + self.height * 0.5 + 0.001, 0.006)
    }
    pub fn pull(&self) -> Vec3 {
        vec3(0., self.y - self.height * 0.435, 0.018)
    }
}

/// Fingertip on the visible face of the lower metal lip, in metres.
/// The incoming world-space mating frame has unit scale, even on cars.
pub(in crate::live) fn hatch(socket: Transform, lid: f32, kind: VehicleType) -> Vec3 {
    let cover = Cover::new(!combo_inlet(kind));
    Motion::Cover(socket, cover.pin())
        .pose(lid)
        .transform_point(cover.pull() + Vec3::Z * 0.002)
}

#[derive(Component)]
pub(super) enum Motion {
    Door(VehicleType),
    Cover(Transform, Vec3),
    Stand(Transform, VehicleType),
}

impl Motion {
    pub(super) fn pose(&self, amount: f32) -> Transform {
        match self {
            Self::Door(kind) => door(*kind, None).motion(amount),
            Self::Cover(base, pivot) => {
                let rotation = Quat::from_rotation_x(-1.93 * amount.clamp(0., 1.));
                base.mul_transform(
                    Transform::from_translation(*pivot - rotation * *pivot).with_rotation(rotation),
                )
            }
            Self::Stand(base, kind) => {
                base.with_rotation(super::bikes::stand_rotation(*kind, amount) * base.rotation)
            }
        }
    }
}

pub(super) fn install(app: &mut App) {
    app.init_resource::<vehicle::LiveDoors>()
        .add_systems(Update, vehicle::prepare_doors)
        .add_systems(
            PostUpdate,
            (animate, illuminate)
                .after(crate::live::handling::Stage)
                .before(bevy::camera::visibility::VisibilitySystems::CheckVisibility),
        );
}

#[derive(Component)]
pub(super) struct Indicator;

fn illuminate(
    handling: Res<crate::live::handling::Handling>,
    take: Option<Res<crate::live::dirtworks::film::Take>>,
    staged: Query<&crate::live::dirtworks::film::Rig>,
    parts: Res<super::special::Parts>,
    roots: Query<&super::VehicleSource>,
    mut indicators: Query<
        (
            &ChildOf,
            &mut Visibility,
            &mut MeshMaterial3d<StandardMaterial>,
        ),
        With<Indicator>,
    >,
) {
    for (parent, mut visibility, mut material) in &mut indicators {
        let closing = take.as_ref().and_then(|t| {
            let rig = staged.get(parent.parent()).ok()?;
            (*rig == crate::live::dirtworks::film::Rig::Plug)
                .then(|| t.handoff())
                .flatten()
        });
        let frame = roots
            .get(parent.parent())
            .ok()
            .and_then(|source| handling.get(source.0))
            .or(closing.as_ref());
        let Some(pose) = frame.filter(|s| s.lid > 0.05) else {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        let state = pose.indicator();
        if material.0 != parts.indicators[state] {
            material.0 = parts.indicators[state].clone();
        }
        visibility.set_if_neq(Visibility::Inherited);
    }
}

// Traffic projects the chassis after TransformSystems::Propagate. Update
// only changed access pivots and their direct mesh children in this frame.
#[allow(clippy::type_complexity)]
fn animate(
    handling: Res<crate::live::handling::Handling>,
    take: Option<Res<crate::live::dirtworks::film::Take>>,
    staged: Query<&crate::live::dirtworks::film::Rig>,
    roots: Query<&super::VehicleSource>,
    pivots: Query<
        (
            Entity,
            &ChildOf,
            Option<&vehicle::FrontDoor>,
            Option<&Motion>,
            &Children,
        ),
        Or<(With<vehicle::FrontDoor>, With<Motion>)>,
    >,
    mut nodes: Query<(&mut Transform, &mut GlobalTransform)>,
) {
    for (id, parent, car_door, motion, children) in &pivots {
        let staged_pose;
        let visit = if let Ok(source) = roots.get(parent.parent()) {
            handling.get(source.0)
        } else if let Some(take) = take.as_ref()
            && matches!(
                staged.get(parent.parent()),
                Ok(crate::live::dirtworks::film::Rig::Plug)
            )
        {
            staged_pose = take.handoff();
            staged_pose.as_ref()
        } else {
            continue;
        };
        let next = match (car_door, motion) {
            (Some(d), _) => door(Sedan, Some(d.0)).motion(visit.map_or(0., |s| s.door)),
            (_, Some(m)) => m.pose(visit.map_or(0., |s| match m {
                Motion::Door(_) => s.door,
                Motion::Cover(..) => s.lid,
                Motion::Stand(..) => s.board.unwrap_or(1.),
            })),
            _ => continue,
        };
        let Ok((chassis, _)) = nodes.get(parent.parent()) else {
            continue;
        };
        let base = GlobalTransform::from(*chassis);
        let Ok((mut local, mut global)) = nodes.get_mut(id) else {
            continue;
        };
        if *local == next {
            continue;
        }
        *local = next;
        *global = base.mul_transform(next);
        let pose = *global;
        for child in children.iter() {
            if let Ok((transform, mut world)) = nodes.get_mut(child) {
                *world = pose.mul_transform(*transform);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn access_frames_match_the_vehicle_side_and_stay_inside_the_bay() {
        let variants = [
            (Compact, Some(0)),
            (Sedan, Some(1)),
            (Sedan, Some(4)),
            (Suv, Some(2)),
            (Suv, Some(5)),
            (Crossover, Some(3)),
            (Crossover, Some(4)),
            (Pickup, None),
            (Semi, None),
            (Firetruck, None),
            (Tractor, None),
            (Bus, None),
            (Motorcycle, None),
            (Scooter, None),
            (Snowmobile, None),
        ];
        for (kind, variant) in variants {
            let pose = inlet(kind, variant);
            let normal = pose.rotation * Vec3::Z;
            let side = pose.translation.x.signum();
            assert_eq!(pose.scale, Vec3::ONE);
            assert!(normal.is_normalized() && normal.x * side > 0.8);
            assert!((pose.rotation * Vec3::Y).y > 0.8);
            let scale = if variant.is_some() {
                super::super::CAR_SCALE
            } else {
                1.
            };
            let (front, rear, _) = super::super::bounds(kind);
            assert!((front..rear).contains(&(pose.translation.z * scale)));
            let entry = door(kind, variant);
            let outside = if kind == Bus { 1. } else { -1. };
            assert!(entry.ground.x * outside > entry.sill.x * outside);
            assert!(entry.ground.x.abs() * scale < 1.6);
            assert!(entry.ground.y.abs() < 0.001 && entry.sill.y < entry.seat.y);
            if let Some(step) = entry.step {
                assert!((0.1..entry.sill.y).contains(&step.y));
            }
            assert!(entry.handle_at(0.).distance(entry.handle) < 1e-5);
            for n in 0..=24 {
                let t = n as f32 / 24.;
                let point = entry.handle_at(t);
                assert!(point.x.abs() * scale < 1.95 && point.is_finite());
                if entry.hinged {
                    assert!(point.x <= entry.handle.x + 0.001);
                    assert!(
                        (point.distance(entry.pivot) - entry.handle.distance(entry.pivot)).abs()
                            < 1e-5
                    );
                }
            }
            if matches!(kind, Scooter | Motorcycle | Snowmobile) {
                assert_eq!(entry.handle_at(1.), entry.handle);
            } else {
                assert!(entry.handle.distance(entry.handle_at(1.)) > 0.45);
            }
        }
    }
}
