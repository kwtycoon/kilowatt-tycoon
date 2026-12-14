//! Passers-by stay on the two off-site sidewalks. These are scenery, with
//! no Driver, charger reservation, navigation obstacle or selectable target.
use super::{Role, rig};
use bevy::{
    camera::{primitives::Aabb, visibility::NoFrustumCulling},
    light::NotShadowCaster,
    prelude::*,
};
use kilowatt_tycoon::resources::{GameClock, MultiSiteManager, SiteArchetype, SiteId};
use std::f32::consts::{FRAC_PI_2, PI};

const RADIUS: f32 = 0.55;
const TURN: f32 = RADIUS * PI;
const HEIGHT: f32 = 0.13;

#[derive(Clone, Copy)]
struct Walk {
    half: f32,
    center: f32,
}

impl Walk {
    fn new(w: f32, d: f32, south: bool) -> Self {
        let center = if south { d + 12.7 + 4.05 } else { -d - 4.05 };
        Self {
            half: w - 2.1,
            center,
        }
    }

    // Two lanes with tangent return arcs. The input is distance in metres,
    // including on the bends, so the stride never changes at the corners.
    fn at(self, metres: f32) -> Transform {
        let span = 2. * self.half;
        let half_lap = span + TURN;
        let t = metres.rem_euclid(2. * half_lap);
        let side = if t < half_lap { 1. } else { -1. };
        let u = t % half_lap;
        let a = ((u - span) / RADIUS).max(0.);
        let x = u.min(span) - self.half + RADIUS * a.sin();
        let z = RADIUS * a.cos();
        Transform::from_xyz(side * x, HEIGHT, self.center + side * z)
            .with_rotation(Quat::from_rotation_y(side * FRAC_PI_2 + a))
    }
}

#[derive(Component)]
struct Walker {
    site: SiteId,
    path: Walk,
    slot: usize,
    look: u8,
    start: f32,
    pace: f32,
    skin: rig::Skin,
}

impl Walker {
    fn sample(&self, time: f32) -> (Transform, f32) {
        let phase = self.slot as f32 * 2.593;
        let distance = self.pace * time + 0.33 * (time * 0.4 + phase).sin();
        let scale = 0.955 + 0.019 * (self.slot % 5) as f32;
        let pose = self
            .path
            .at(self.start + distance)
            .with_scale(Vec3::splat(scale));
        (pose, distance / scale + phase)
    }
}

#[derive(Resource)]
struct Shade(Handle<Mesh>, Handle<StandardMaterial>);

impl FromWorld for Shade {
    fn from_world(world: &mut World) -> Self {
        let image = world
            .resource::<AssetServer>()
            .load("kw://v2/art/contact.png");
        let mesh = world
            .resource_mut::<Assets<Mesh>>()
            .add(Plane3d::default().mesh().size(0.68, 0.89));
        let surface = world
            .resource_mut::<Assets<StandardMaterial>>()
            .add(StandardMaterial {
                base_color_texture: Some(image),
                base_color: Color::WHITE.with_alpha(0.67),
                alpha_mode: AlphaMode::Blend,
                unlit: true,
                ..default()
            });
        Self(mesh, surface)
    }
}

pub(super) fn install(app: &mut App) {
    app.init_resource::<Shade>().add_systems(
        PostUpdate,
        stroll
            .after(super::super::sync_camera)
            .before(TransformSystems::Propagate),
    );
}

// The second row is across the public road. Positive fractions enter from
// the left, negative fractions from the right. The two directions never
// share a lane. Fixed gaps within one side prevent overtaking in a crowd.
fn paths(kind: SiteArchetype) -> [&'static [(u8, f32)]; 2] {
    use SiteArchetype::*;
    match kind {
        Marina => [&[], &[(1, 0.22), (5, -0.35), (4, 0.73), (0, -0.84)]],
        ParkingLot => [
            &[(1, 0.18), (5, 0.22), (2, -0.31), (3, -0.73)],
            &[(0, 0.56), (4, -0.67)],
        ],
        GasStation => [
            &[(0, 0.255), (4, -0.184), (2, -0.73)],
            &[(6, 0.145), (3, 0.19), (1, -0.36), (5, -0.69)],
        ],
        FleetDepot => [&[(5, 0.36), (0, -0.209)], &[(3, -0.63)]],
        ScooterHub => [
            &[
                (5, 0.19),
                (4, 0.456),
                (3, 0.747),
                (2, -0.162),
                (0, -0.37),
                (1, -0.788),
            ],
            &[(6, 0.22), (1, 0.6), (3, -0.43), (0, -0.665)],
        ],
    }
}

#[allow(clippy::too_many_arguments)]
fn stroll(
    mut commands: Commands,
    scene: Res<super::super::Scene>,
    clock: Res<GameClock>,
    sites: Res<MultiSiteManager>,
    library: rig::Library,
    shade: Res<Shade>,
    mut walkers: Query<(Entity, &Walker, &mut Transform)>,
    mut joints: Query<&mut Transform, Without<Walker>>,
) {
    let active = sites
        .active_site()
        .filter(|s| scene.active && scene.site == Some(s.id));
    let mut present = 0u16;
    for (entity, pedestrian, mut transform) in &mut walkers {
        if active.is_none_or(|s| s.id != pedestrian.site) {
            commands.entity(entity).despawn();
            continue;
        }
        present |= 1 << pedestrian.slot;
        let (base, metres) = pedestrian.sample(clock.total_real_time);
        if *transform != base {
            *transform = base;
            let pose = rig::pedestrian(pedestrian.look, &pedestrian.skin, metres);
            for (entity, bone) in pedestrian.skin.joints.iter().zip(pose) {
                *joints.get_mut(*entity).expect("sidewalk joint") = bone;
            }
        }
    }
    let Some(site) = active else { return };
    let (w, d) = (site.grid.width as f32 * 2., site.grid.height as f32 * 2.);
    let mut slot = 0;
    for (side, group) in paths(site.archetype).into_iter().enumerate() {
        let path = Walk::new(w, d, side == 1);
        for &(look, fraction) in group {
            let i = slot;
            slot += 1;
            if present & (1 << i) != 0 {
                continue;
            }
            let Some(skin) = library.spawn(&mut commands, Role::Customer(look)) else {
                continue;
            };
            let start = fraction.abs() * path.half * 2.
                + if fraction < 0. {
                    2. * path.half + TURN
                } else {
                    0.
                };
            let pedestrian = Walker {
                site: site.id,
                path,
                slot: i,
                look,
                start,
                skin,
                pace: if side == 0 { 1.31 } else { 1.23 },
            };
            let (base, metres) = pedestrian.sample(clock.total_real_time);
            let pose = rig::pedestrian(look, &pedestrian.skin, metres);
            let root = commands
                .spawn((Name::new("Passer-by"), base, Visibility::Inherited))
                .id();
            for (&joint, bone) in pedestrian.skin.joints.iter().zip(pose) {
                commands.entity(joint).insert((ChildOf(root), bone));
            }
            commands
                .entity(pedestrian.skin.body)
                .remove::<NoFrustumCulling>()
                .insert((
                    ChildOf(root),
                    Aabb::from_min_max(vec3(-0.57, -0.08, -0.73), vec3(0.57, 1.96, 0.73)),
                ));
            commands.spawn((
                ChildOf(root),
                Mesh3d(shade.0.clone()),
                MeshMaterial3d(shade.1.clone()),
                Transform::from_xyz(0., 0.004, 0.),
                NotShadowCaster,
                Pickable::IGNORE,
            ));
            commands.entity(root).insert(pedestrian);
        }
    }
}

/// Include a shoulder width around the outer edges of the pair of lanes.
#[cfg(test)]
pub(in super::super) fn clearance(w: f32, d: f32, south: bool) -> (Vec3, Vec3) {
    let path = Walk::new(w, d, south);
    let x = path.half + RADIUS + 0.34;
    (
        vec3(-x, HEIGHT + 0.025, path.center - RADIUS - 0.34),
        vec3(x, HEIGHT + 1.94, path.center + RADIUS + 0.34),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn walkers_turn_smoothly_and_keep_to_their_own_side() {
        let path = Walk::new(32., 26., false);
        for i in 0..13000 {
            let t = i as f32 * 0.01;
            let a = path.at(t);
            let b = path.at(t + 0.01);
            let delta = b.translation - a.translation;
            assert!((delta.length() - 0.01).abs() < 0.00004);
            assert!(delta.normalize().dot(a.rotation * Vec3::Z) > 0.999);
            assert!((a.translation.z - path.center).abs() < 0.551);
            assert!(a.translation.x.abs() < 30.46);
        }
    }
}
