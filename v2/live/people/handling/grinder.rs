//! Shared presentation for the two cable incidents. The prop lives in
//! the hand even during the approach and escape. Only the active, planted
//! pose can light the shower on the corresponding equipment entity.
use super::*;
use crate::live::equipment::lead;

mod embers;
mod model;

const RADIUS: f32 = 0.071;
const FRONT: Vec3 = vec3(0.126, 0.056, -0.038);
const REAR: Vec3 = vec3(0., 0.057, -0.233);
const FRONT_R: f32 = 0.016;
const REAR_R: f32 = 0.024;

#[derive(Clone, Copy)]
pub(in crate::live::people) struct Target {
    pub center: Vec3,
    pub face: Vec3,
    pub radius: f32,
    contact: Transform,
    normal: Vec3,
}

impl Target {
    pub(in crate::live::people) fn new(base: Transform, model: usize) -> Self {
        let point = lead::cut_point(model);
        let stand = (point + vec3(0.594, 0., 0.254)).with_y(0.);
        Self {
            center: base.translation.with_y(0.),
            face: base.rotation * -stand.normalize(),
            radius: stand.length(),
            contact: placed(base.transform_point(point), base.rotation),
            normal: -(base.rotation * lead::cut_tangent(model)),
        }
    }
}

pub(in crate::live::people) struct Stock {
    models: [(Handle<Mesh>, Handle<StandardMaterial>); 3],
    flame: Handle<StandardMaterial>,
}

impl Stock {
    pub(in crate::live::people) fn new(
        meshes: &mut Assets<Mesh>,
        mats: &mut Assets<StandardMaterial>,
    ) -> Self {
        let [shell, metal, disc] = model::geometry();
        let models = [(shell, 0.39, 0.09), (metal, 0.31, 0.78), (disc, 0.62, 0.15)].map(
            |(mesh, roughness, metallic)| {
                (
                    meshes.add(mesh),
                    mats.add(lot::finish(0xffffff, roughness, metallic)),
                )
            },
        );
        let flame = mats.add(StandardMaterial {
            base_color: Color::linear_rgb(21., 15., 8.),
            unlit: true,
            alpha_mode: AlphaMode::Add,
            cull_mode: None,
            ..default()
        });
        Self { models, flame }
    }

    pub(in crate::live::people) fn spawn(
        &self,
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
    ) -> Kit {
        Kit {
            parts: self.models.each_ref().map(|(mesh, mat)| {
                commands
                    .spawn((
                        Mesh3d(mesh.clone()),
                        MeshMaterial3d(mat.clone()),
                        Pickable::IGNORE,
                    ))
                    .id()
            }),
            shower: embers::Shower::spawn(commands, meshes, self.flame.clone()),
            angle: 0.,
            speed: 0.,
            last: None,
        }
    }
}

pub(in crate::live::people) struct Kit {
    parts: [Entity; 3],
    shower: embers::Shower,
    angle: f32,
    speed: f32,
    last: Option<f32>,
}

impl Kit {
    pub(in crate::live::people) fn remove(&self, commands: &mut Commands) {
        for part in self.parts {
            commands.entity(part).try_despawn();
        }
        self.shower.remove(commands);
    }

    pub(in crate::live::people) fn display(
        &mut self,
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        world: Transform,
        time: f32,
        hit: Option<Transform>,
    ) {
        let dt = self
            .last
            .replace(time)
            .map_or(0., |t| (time - t).clamp(0., 0.25));
        let target = if hit.is_some() { 114. } else { 0. };
        self.speed += (target - self.speed) * (1. - (-dt * 9.).exp());
        self.angle = (self.angle + dt * self.speed) % TAU;
        let rotor =
            world.mul_transform(Transform::from_rotation(Quat::from_rotation_y(self.angle)));
        for (part, t) in self.parts.into_iter().zip([world, world, rotor]) {
            commands.entity(part).insert((t, GlobalTransform::from(t)));
        }
        self.shower.update(commands, meshes, time, hit);
    }
}

fn grips(tool: Transform) -> [Transform; 2] {
    [
        tool.mul_transform(placed(REAR, Quat::from_rotation_x(TAU * 0.25))),
        tool.mul_transform(placed(FRONT, Quat::from_rotation_z(TAU * 0.25))),
    ]
}

fn holding(
    skin: &Skin,
    motion: &Motion,
    root: Transform,
    target: Option<Target>,
) -> (Transform, f32) {
    let phase = motion.stride;
    let t = motion.time;
    let walk = motion.walking;
    let sway = phase.sin() * walk;
    let raised = motion.rush * walk;
    let arm = skin.bind[21].distance(skin.bind[22]) + skin.bind[22].distance(skin.bind[23]);
    let down = vec3(
        -0.336 - 0.019 * walk,
        skin.bind[21].y - arm - 0.049 + raised * 0.169 + 0.046 * sway,
        0.162 - 0.095 * sway + 0.086 * raised,
    );
    let carried = Quat::from_rotation_y(-0.20 + 0.051 * sway)
        * Quat::from_rotation_x(0.426 - 0.15 * sway - 0.29 * raised)
        * Quat::from_rotation_z(0.247 + 0.095 * sway);
    let Some(goal) = target else {
        return (placed(down - carried * REAR, carried), 0.);
    };
    let pivot = local(root, goal.contact.translation);
    let proximity = (1. - ease(pivot.length_squared() - pivot.y * pivot.y, 0.51, 0.92))
        * ease(pivot.z, 0.36, 0.58);
    let lift = ease(motion.working, 0.018, 0.97) * proximity;
    let normal = root.rotation.inverse() * goal.normal;
    let lateral = normal.cross(Vec3::Z).normalize_or(Vec3::X);
    let forward = lateral.cross(normal);
    let yaw = 0.124 + 0.105 * (t * 3.12).sin() + 0.026 * (t * 9.4).sin();
    let press =
        Quat::from_mat3(&Mat3::from_cols(lateral, normal, forward)) * Quat::from_rotation_y(yaw);
    let aim = pivot - press * Vec3::Z * RADIUS;
    // Lift in an arc around the rear grip. During contact the wheel can
    // pivot slightly, with the same point on its rim meeting the jacket.
    let reach = down.lerp(aim + press * REAR, lift)
        + vec3(-0.044, 0.109, 0.045) * (4. * lift * (1. - lift));
    let orientation = carried.slerp(press, lift);
    (placed(reach - orientation * REAR, orientation), lift)
}

pub(in crate::live::people) fn solve(
    skin: &Skin,
    role: Role,
    motion: &Motion,
    root: Transform,
    target: Option<Target>,
) -> (Pose, Option<Transform>, hands::Held) {
    let mut body = Body::new(skin);
    body.stand();
    let (tool, lift) = holding(skin, motion, root, target);
    let walk = (1. - lift) * motion.walking;
    if walk > 0.001
        && let Some(gait) = rig::gait(role, motion.stride, motion.rush > 0.5)
    {
        for (joint, step) in body.j.iter_mut().zip(gait) {
            *joint = blend(*joint, step, walk);
        }
    }
    let [rear, front] = grips(tool);
    let contact = tool.transform_point(Vec3::Z * RADIUS);
    let assist = ease(lift, 0.09, 0.81);
    let hands = [
        (RIGHT, body.around(RIGHT, rear, false, REAR_R), 1.),
        (LEFT, body.around(LEFT, front, false, FRONT_R), assist),
    ];
    let exertion = lift * (0.12 * (motion.time * 4.2).sin() + 0.043 * (motion.time * 10.).sin());
    body.reach(&hands, contact, lift, walk, exertion, 0.31 * lift);
    for (side, hand, amount) in hands {
        body.arm(side, hand, amount);
    }
    body.gaze(contact, lift);
    let mut pose = body.pose();
    pose.prop = tool;
    pose.cable = pose.joints[11].mul_transform(Transform::from_xyz(0., -0.14, -0.459));
    let hit = target
        .filter(|_| lift >= 0.9999 && motion.rush == 0.)
        .map(|goal| goal.contact);
    (
        pose,
        hit,
        hands::Held::handles(front, rear, [FRONT_R, REAR_R], assist),
    )
}

#[cfg(test)]
mod checks {
    use super::super::tests::{finger_contact, skin_asset};
    use super::*;

    #[test]
    fn wheel_contacts_each_jacket_with_all_four_actor_rigs() {
        for (role, name) in [
            (Role::Robber(RobberVariant::Black), "hiker"),
            (Role::Hacker(HackerVariant::Green), "hoodie-teen"),
            (Role::Hacker(HackerVariant::Purple), "teen-girl"),
            (Role::Robber(RobberVariant::Pink), "jungle-explorer"),
        ] {
            let skin = skin_asset(name);
            for model in 1..=5 {
                let base = placed(
                    vec3(-14., 0.055, 7.),
                    Quat::from_rotation_y((model as f32 + 1.) * TAU / 4.),
                );
                let goal = Target::new(base, model);
                let root = placed(
                    base.translation - goal.face * goal.radius,
                    Quat::from_rotation_y(goal.face.x.atan2(goal.face.z)),
                );
                let mut motion = Motion::new(root.translation, 0.);
                motion.working = 1.;
                for tick in 0..64 {
                    motion.time = tick as f32 / 16.;
                    let (mut pose, impact, held) = solve(&skin, role, &motion, root, Some(goal));
                    hands::articulate(&mut pose.joints, &skin.bind, root, None, Some(held));
                    if tick == 0 && model == 1 {
                        let [rear, front] = grips(pose.prop);
                        super::super::tests::surface::tool(
                            role,
                            &skin,
                            &pose,
                            [(front, FRONT_R), (rear, REAR_R)],
                        );
                    }
                    let tool = root.mul_transform(pose.prop);
                    let hit = impact.unwrap().translation;
                    let cable = base.transform_point(charger::retracted(model, 1.)[3]);
                    assert!(hit.distance(cable) < 0.0001);
                    assert!(tool.transform_point(Vec3::Z * RADIUS).distance(hit) < 0.0001);
                    assert!((tool.rotation * Vec3::Y).dot(goal.normal) > 0.999);
                    let [back, front] = grips(tool);
                    finger_contact(root, &pose, RIGHT, back, REAR_R);
                    finger_contact(root, &pose, LEFT, front, FRONT_R);
                    assert!(pose.joints.iter().all(Transform::is_finite));
                }
                motion.working = 0.;
                motion.walking = 1.;
                for running in [0., 1.] {
                    motion.rush = running;
                    for tick in 0..24 {
                        motion.stride = TAU * tick as f32 / 24.;
                        let (pose, hit, _) = solve(&skin, role, &motion, root, Some(goal));
                        assert!(hit.is_none());
                        let [rear, _] = grips(root.mul_transform(pose.prop));
                        finger_contact(root, &pose, RIGHT, rear, REAR_R);
                    }
                }
            }
        }
    }

    #[test]
    fn tool_parts_are_finite_and_the_wheel_runs_true() {
        let parts = model::geometry();
        for (i, mesh) in parts.iter().enumerate() {
            let p = mesh
                .attribute(Mesh::ATTRIBUTE_POSITION)
                .unwrap()
                .as_float3()
                .unwrap();
            assert!(p.len() > 100 && p.iter().all(|&v| Vec3::from_array(v).is_finite()));
            if i == 2 {
                let rim = p
                    .iter()
                    .map(|&v| Vec3::from_array(v).xz().length())
                    .fold(0.0_f32, f32::max);
                assert!((rim - RADIUS).abs() < 0.00001);
            }
        }
    }
}
