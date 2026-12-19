//! Derive motion from the same hull pose as picking and the connector.
//! Northstar owns the horizontal trajectory. Only the ride on the water,
//! mooring hardware and the wake are computed here.
use super::*;
use crate::live::{
    Scene,
    traffic::{Ports, Poses},
};
use bevy::camera::visibility::NoFrustumCulling;
use kilowatt_tycoon::{
    components::{Driver, MovementPhase, VehicleMovement},
    resources::{GameClock, MultiSiteManager, SiteGrid, marina::Waves},
};

#[derive(Component)]
pub(in crate::live) struct Fenders;

#[derive(Default)]
struct Ride {
    previous: Option<Transform>,
    speed: f32,
    surge: f32,
    bank: f32,
    trail: wake::Wake,
}

#[derive(Component)]
pub(in crate::live) struct HullMotion {
    id: Entity,
    last_slip: Option<Vec3>,
    ride: Ride,
}

pub(super) fn spawn(p: &mut ChildSpawnerCommands, id: Entity, material: Handle<wake::Surface>) {
    p.spawn((
        HullMotion {
            id,
            last_slip: None,
            ride: default(),
        },
        Mesh3d::default(),
        MeshMaterial3d(material),
        Visibility::Hidden,
        NoFrustumCulling,
        NotShadowCaster,
        Pickable::IGNORE,
    ));
}

#[derive(Clone, Copy)]
struct Dock {
    fenders: bool,
    tied: bool,
    free: f32,
}
fn alongside(flat: Transform, slip: Option<Vec3>, parked: bool) -> Dock {
    let offset = slip
        .map(|p| flat.translation - p)
        .unwrap_or(Vec3::splat(100.));
    let distance = offset.xz().length();
    let alignment = flat.forward().dot(Vec3::Z);
    let fenders = offset.x.abs() < 0.45 && distance < 6.4 && alignment > 0.968;
    let tied = parked && distance < 0.025 && alignment > 0.9999;
    let ramp = ((distance - 0.07) / 3.46).clamp(0., 1.);
    let free = if tied {
        0.
    } else {
        ramp * ramp * (3. - 2. * ramp)
    };
    Dock {
        fenders,
        tied,
        free,
    }
}

impl Ride {
    fn update(&mut self, flat: Transform, dock: Dock, dt: f32, waves: Waves) -> Transform {
        let last = self.previous.replace(flat).unwrap_or(flat);
        if dt > 0. {
            let chord = flat.translation - last.translation;
            let direction = (*last.forward() + *flat.forward()).normalize_or(*flat.forward());
            let forward = (direction.dot(chord) / dt).clamp(-9., 12.);
            let yaw = last.rotation.inverse() * *flat.forward();
            let rate = (-yaw.x).atan2(-yaw.z) / dt;
            let speed = if dock.tied { 0. } else { forward };
            let gain = 1. - (-dt * 6.15).exp();
            let accel = ((speed - self.speed) * 0.43).clamp(-1., 1.);
            self.surge += (accel - self.surge) * gain;
            self.speed += (speed - self.speed) * gain;
            // Inboard heel is proportional to the signed turn rate and
            // longitudinal speed, damped so successive steering steps blend.
            let lean = (rate * self.speed * 0.0097).clamp(-0.069, 0.069);
            self.bank += (lean - self.bank) * (1. - (-dt * 4.3).exp());
            self.trail.advance(flat, dt, speed);
        }
        let lift = (self.speed / 7.1).clamp(-0.34, 1.);
        let throttle = vec3(
            0.041 * lift + 0.019 * self.surge,
            0.025 * lift.abs(),
            self.bank,
        );
        waves.hull(flat, dock.free, throttle)
    }
}

fn descendants(
    root: Entity,
    parent: GlobalTransform,
    children: &Query<&Children>,
    transforms: &mut Query<(&mut Transform, &mut GlobalTransform)>,
) {
    let Ok(nodes) = children.get(root) else {
        return;
    };
    for child in nodes.iter() {
        if let Ok((local, mut global)) = transforms.get_mut(child) {
            let next = parent.mul_transform(*local);
            global.set_if_neq(next);
            descendants(child, next, children, transforms);
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(in crate::live) fn animate(
    scene: Res<Scene>,
    sites: Res<MultiSiteManager>,
    time: Res<Time>,
    clock: Res<GameClock>,
    mut poses: ResMut<Poses>,
    mut ports: ResMut<Ports>,
    drivers: Query<(&Driver, Option<&VehicleMovement>)>,
    mut boats: Query<(Entity, &ChildOf, &mut HullMotion, &mut Mesh3d)>,
    library: Res<Library>,
    mut lines: Query<&mut Mesh3d, (With<Mooring>, Without<HullMotion>)>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut transforms: Query<(&mut Transform, &mut GlobalTransform)>,
    children: Query<&Children>,
    mut gear: Query<(
        &mut Visibility,
        &mut InheritedVisibility,
        Has<Mooring>,
        Has<Fenders>,
    )>,
) {
    if boats.is_empty() || !scene.active {
        return;
    }
    let dt = time.delta_secs() * clock.speed.visual_multiplier();
    for (foam, parent, mut motion, mut handle) in &mut boats {
        let id = motion.id;
        let root = parent.parent();
        let Some(pose) = poses.body.get_mut(&id) else {
            continue;
        };
        let flat = *pose;
        let driver = drivers.get(id).ok();
        let slip = driver.and_then(|(d, _)| d.assigned_bay).and_then(|(x, y)| {
            sites
                .active_site()
                .map(|site| scene.map(site.world_offset() + SiteGrid::grid_to_world(x, y)))
        });
        if slip.is_some() {
            motion.last_slip = slip;
        }
        // Keep fenders until clear even if the assignment is released
        // at the start of backing out. Never show lines without the slip.
        let parked = slip.is_some()
            && driver.is_some_and(|(_, m)| m.is_some_and(|m| m.phase == MovementPhase::Parked));
        let dock = alongside(flat, motion.last_slip, parked);
        let body = motion.ride.update(flat, dock, dt, clock.lake.now);
        *pose = body;
        ports
            .0
            .insert(id, body.transform_point(inlet().translation));

        // Project runs after normal transform propagation. Apply the same
        // frame to body, matching hardware and the attached water mesh.
        if let Ok((mut local, mut world)) = transforms.get_mut(root) {
            let global = GlobalTransform::from(body);
            local.set_if_neq(body);
            world.set_if_neq(global);
            descendants(root, global, &children, &mut transforms);
        }
        let ride = &motion.ride;
        let wash = ride.trail.active();
        if wash && dt > 0. {
            let mesh = ride.trail.mesh(flat, body, ride.speed, clock.lake.now);
            if handle.0 != Handle::default()
                && let Some(mut active) = meshes.get_mut(&handle.0)
            {
                *active = mesh;
            } else {
                handle.0 = meshes.add(mesh);
            }
        }
        if let Ok(nodes) = children.get(root) {
            for child in nodes.iter() {
                let Ok((mut visibility, mut inherited, rope, fender)) = gear.get_mut(child) else {
                    continue;
                };
                let on = if rope {
                    if dock.tied
                        && let Ok(mut rope_mesh) = lines.get_mut(child)
                        && (dt > 0. || rope_mesh.0 == library.mesh[LINE.0])
                    {
                        library.tension(&mut meshes, &mut rope_mesh, flat, body);
                    }
                    dock.tied
                } else if fender {
                    dock.fenders
                } else if child == foam {
                    wash
                } else {
                    continue;
                };
                // Visibility propagation also ran earlier this frame. These
                // three independent mesh leaves have no child hierarchy.
                visibility.set_if_neq(if on {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                });
                inherited.set_if_neq(if on {
                    InheritedVisibility::VISIBLE
                } else {
                    InheritedVisibility::HIDDEN
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parking_requires_the_slip_and_faces_the_fixed_pier() {
        let at = vec3(6., 0., -14.);
        let pose = Transform::from_translation(at).with_rotation(Quat::from_rotation_y(PI));
        let parked = alongside(pose, Some(at), true);
        assert!(parked.fenders && parked.tied);
        assert!(!alongside(pose, None, true).tied);
        assert!(!alongside(pose, Some(at), false).tied);
        assert!(!alongside(Transform::from_translation(at), Some(at), true).fenders);
        let outbound = Transform::from_translation(at - Vec3::Z * 5.).with_rotation(pose.rotation);
        let approach = alongside(outbound, Some(at), true);
        assert!(approach.fenders && !approach.tied);
        let away = Transform::from_translation(at - Vec3::Z * 8.).with_rotation(pose.rotation);
        assert!(!alongside(away, Some(at), true).fenders);
        let mut ride = Ride::default();
        ride.update(outbound, approach, 0.06, Waves::default());
        let mut excursions = vec2(0., 0.);
        for k in 0..1200 {
            let t = k as f32 * 0.025;
            let waves = Waves {
                seconds: t,
                ..default()
            };
            let moored = ride.update(pose, parked, 0.075, waves);
            let shift = moored.translation - pose.translation;
            assert!(shift.y.abs() < 0.12 && shift.xz().length() < 0.009);
            assert!(moored.rotation.angle_between(pose.rotation) < 0.022);
            assert_eq!(ride.update(pose, parked, 0., waves), moored);
            excursions = vec2(excursions.x.min(shift.y), excursions.y.max(shift.y));
        }
        assert!(excursions.y - excursions.x > 0.084);
    }

    #[test]
    fn water_stays_level_during_a_turn_and_freezes_on_pause() {
        let mut ride = Ride::default();
        let mut flat = Transform::IDENTITY;
        let mut hull = flat;
        let waves = |seconds| Waves {
            seconds,
            ..default()
        };
        for i in 0..24 {
            let a = i as f32 * 0.047;
            flat = Transform::from_xyz(4. * (a.cos() - 1.), 0., -4. * a.sin())
                .with_rotation(Quat::from_rotation_y(a));
            hull = ride.update(
                flat,
                alongside(flat, None, false),
                0.04,
                waves(i as f32 / 75.),
            );
        }
        assert!(ride.trail.active());
        assert!(ride.bank > 0.01);
        assert_eq!(
            ride.update(flat, alongside(flat, None, false), 0., waves(23. / 75.)),
            hull
        );
        let mesh = ride.trail.mesh(flat, hull, ride.speed, waves(23. / 75.));
        assert!(mesh.count_vertices() > 120 && mesh.count_vertices() < 3750);
        for &v in mesh
            .attribute(Mesh::ATTRIBUTE_POSITION)
            .unwrap()
            .as_float3()
            .unwrap()
        {
            let p = hull.transform_point(Vec3::from_array(v));
            assert!((0.010..0.326).contains(&(p.y - waves(23. / 75.).level(p))));
        }
        for _ in 0..100 {
            ride.update(flat, alongside(flat, None, false), 0.08, waves(1.));
        }
        assert!(!ride.trail.active());
    }
}
