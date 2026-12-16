//! Shared presentation for the two cable incidents. The prop lives in
//! the hand even during the approach and escape. Only the active, planted
//! pose can light the shower on the corresponding equipment entity.
use super::*;
use crate::live::equipment::lead;

mod embers;
mod model;
mod theft;
use theft::Take;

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
    base: Transform,
    contact: Transform,
    model: usize,
    pub grind: lead::Grind,
    pullback: f32,
    normal: Vec3,
}

impl Target {
    pub(in crate::live::people) fn new(base: Transform, model: usize) -> Self {
        let point = lead::cut_point(model);
        let stand = (point + vec3(0.594, 0., 0.254)).with_y(0.);
        Self {
            base,
            center: base.translation.with_y(0.),
            face: base.rotation * -stand.normalize(),
            radius: stand.length(),
            contact: placed(base.transform_point(point), base.rotation),
            model,
            grind: lead::Grind::new(model, 0., 0.),
            pullback: 0.,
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
            initial: None,
            last_stroke: None,
        }
    }
}

pub(in crate::live::people) struct Kit {
    parts: [Entity; 3],
    shower: embers::Shower,
    angle: f32,
    speed: f32,
    last: Option<f32>,
    initial: Option<f32>,
    last_stroke: Option<(f32, lead::Grind)>,
}

impl Kit {
    pub(in crate::live::people) fn withdraw(&self, time: f32) -> bool {
        self.last_stroke.is_some_and(|(t, _)| time - t < 0.46)
    }

    // Hacker and theft countdowns use different clocks. Measure the
    // remaining fraction from the first planted stroke on either clock.
    pub(in crate::live::people) fn advance(
        &mut self,
        mut goal: Target,
        remaining: Option<f32>,
        pose: &Motion,
    ) -> Target {
        if let Some(left) = remaining {
            if pose.working >= 0.965 {
                let start = *self.initial.get_or_insert(left.max(0.001));
                let p = 1. - left / start;
                goal.grind =
                    lead::Grind::new(goal.model, p + 0.022 * (p * TAU * 4.).sin(), pose.time);
                self.last_stroke = Some((pose.time, goal.grind));
            }
        } else {
            self.initial = None;
            if let Some((time, grind)) = self.last_stroke {
                goal.grind = grind;
                goal.pullback = 1. - (1. - ((pose.time - time) / 0.21).clamp(0., 1.)).powi(2);
            }
        }
        goal
    }

    pub(in crate::live::people) fn remove(&self, commands: &mut Commands) {
        for part in self.parts {
            commands.entity(part).try_despawn();
        }
        self.shower.remove(commands);
    }

    #[allow(clippy::too_many_arguments)]
    pub(in crate::live::people) fn display(
        &mut self,
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        world: Transform,
        time: f32,
        hit: Option<Transform>,
        powered: bool,
    ) {
        let dt = self
            .last
            .replace(time)
            .map_or(0., |t| (time - t).clamp(0., 0.25));
        // Spool up during the lift, bog slightly under load, then coast.
        let target = if hit.is_some() {
            -99. + 6. * (time * 5.7).sin()
        } else if powered {
            -127.
        } else {
            0.
        };
        let response = if powered { 14. } else { 4.2 };
        self.speed += (target - self.speed) * (1. - (-dt * response).exp());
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
    let base = root.rotation.inverse() * goal.contact.rotation;
    let forward = base * goal.grind.kerf.feed;
    let lateral = normal.cross(forward);
    let yaw = 0.18 * (t * 3.12).sin() + 0.037 * (t * 9.4).sin();
    let press =
        Quat::from_mat3(&Mat3::from_cols(lateral, normal, forward)) * Quat::from_rotation_y(yaw);
    // Pivot about the spindle. The motor can swing through the stroke
    // without slewing the disc through uncut rubber.
    let rim = pivot + base * goal.grind.rim_offset(goal.model);
    let aim = rim - forward * (RADIUS + 0.07 * (1. - lift) + 0.168 * goal.pullback)
        + Vec3::Y * (0.063 * goal.pullback);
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
    take: Option<Take>,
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
    let hit = target
        .filter(|_| lift >= 0.9999 && motion.rush == 0.)
        .map(|goal| {
            // Intersect the moving disc and the jacket in the cut plane.
            // Chips leave the exit edge, even when the leading rim is buried.
            let r = charger::radius(goal.model);
            let d = RADIUS + r - goal.grind.kerf.depth;
            let along = (d * d + r * r - RADIUS * RADIUS) / (2. * d);
            let across = (r * r - along * along).max(0.).sqrt();
            let feed = goal.contact.rotation * goal.grind.kerf.feed;
            let center = goal.contact.transform_point(goal.grind.flex);
            let edge = center - feed * along - goal.normal.cross(feed) * across;
            placed(edge, goal.contact.rotation)
        });
    let contact = hit.map_or_else(
        || tool.transform_point(Vec3::Z * RADIUS),
        |h| local(root, h.translation),
    );
    let assist = ease(lift, 0.09, 0.81);
    let (front, radius, assist, focus, lean) = take
        .map_or((front, FRONT_R, assist, contact, lift), |take| {
            take.transfer(front, assist, contact, lift)
        });
    let hands = [
        (RIGHT, body.around(RIGHT, rear, false, REAR_R), 1.),
        (
            LEFT,
            body.around(LEFT, front, false, radius),
            if take.is_some() { 1. } else { assist },
        ),
    ];
    let exertion =
        lift * (-0.24 - 0.21 * (motion.time * 5.7).sin() + 0.06 * (motion.time * 10.).sin());
    body.reach(&hands, focus, lean, walk, exertion, 0.31 * lift);
    for (side, hand, amount) in hands {
        body.arm(side, hand, amount);
    }
    body.gaze(focus, lean);
    let mut pose = body.pose();
    pose.prop = tool;
    (
        pose,
        hit,
        hands::Held::handles(front, rear, [radius, REAR_R], assist),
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
                let mut goal = Target::new(base, model);
                let root = placed(
                    base.translation - goal.face * goal.radius,
                    Quat::from_rotation_y(goal.face.x.atan2(goal.face.z)),
                );
                let mut motion = Motion::new(root.translation, 0.);
                motion.working = 1.;
                for tick in 0..64 {
                    motion.time = tick as f32 / 16.;
                    goal.grind = lead::Grind::new(model, tick as f32 / 63., motion.time);
                    let (mut pose, impact, held) =
                        solve(&skin, role, &motion, root, Some(goal), None);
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
                    let center = cable + base.rotation * goal.grind.flex;
                    let depth = RADIUS - tool.translation.distance(center);
                    let radius = charger::radius(model);
                    assert!((depth - radius * (2. * tick as f32 / 63. - 1.)).abs() < 0.0001);
                    assert!((tool.translation.distance(hit) - RADIUS).abs() < 0.0001);
                    assert!((hit.distance(center) - radius).abs() < 0.0001);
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
                        let (pose, hit, _) = solve(&skin, role, &motion, root, Some(goal), None);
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
