//! On-site tasks share the skinned operator palette with drivers. Each
//! task passes contacts in the worker's frame, in metres. The tool, the
//! bolt it fits and the two hands never run on separate animation clocks.
use super::*;
use rig::{N, Skin, align, hinge, palm_frame, placed};

#[derive(Clone, Copy, PartialEq)]
pub(in crate::live) struct Contact {
    pub at: Vec3,
    pub along: Vec3,
    pub inside: Vec3,
    pub grip: f32,
}
impl Contact {
    pub(in crate::live) fn grasp(at: Vec3, side: f32) -> Self {
        Self {
            at,
            along: Vec3::Z,
            inside: Vec3::X * -side,
            grip: 1.036,
        }
    }
}

#[derive(Component, Clone, PartialEq)]
pub(in crate::live) struct Worker {
    pub look: u8,
    pub time: f32,
    pub metres: Option<f32>,
    pub hands: [Option<Contact>; 2],
    pub lean: f32,
    pub gaze: Vec2,
    /// A trail rider keeps the same protective gear while plugging in.
    pub sled: Option<(f32, f32)>,
    /// Transition from the chair to the walking cycle, before hand IK.
    pub rise: f32,
    /// Crouch on landing and floor height relative to the actor.
    pub landing: f32,
    pub floor: Option<f32>,
    pub seated: bool,
    /// Boot frame on the ground, expressed relative to the moving waist.
    pub feet: Option<Transform>,
}

impl Worker {
    pub(in crate::live) fn rider(index: u8, time: f32) -> Self {
        let mut worker = Self::new(cast::BIKE + index % cast::KITS, time);
        worker.sled = Some((0., 0.));
        worker
    }

    fn role(&self) -> Role {
        if self.sled.is_some() {
            Role::Rider(VehicleType::Snowmobile, self.look)
        } else {
            Role::Cabin(self.look)
        }
    }

    pub(in crate::live) fn new(look: u8, time: f32) -> Self {
        Self {
            look,
            time,
            metres: None,
            hands: [None; 2],
            lean: 0.,
            gaze: Vec2::ZERO,
            sled: None,
            rise: 0.,
            landing: 0.,
            floor: None,
            seated: false,
            feet: None,
        }
    }
}

#[derive(Component)]
pub(in crate::live) struct Headgear;

#[derive(Component)]
struct Body(Skin, Option<[Entity; 2]>);

pub(super) fn install(app: &mut App) {
    app.add_systems(
        PostUpdate,
        (dress, pose).chain().before(TransformSystems::Propagate),
    );
}

fn dress(
    mut commands: Commands,
    wardrobe: rig::Library,
    shade: Res<rig::Shade>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    jobs: Query<(Entity, &Worker), Without<Body>>,
) {
    for (id, worker) in &jobs {
        let Some(skin) =
            wardrobe.outdoor(&mut commands, worker.role(), &mut meshes, &mut materials)
        else {
            continue;
        };
        if worker.sled.is_some() {
            for (bone, mesh) in actor_meshes(worker.role(), &mut meshes) {
                let finish = rider_finish(matches!(bone, Bone::Visor));
                commands.spawn((
                    ChildOf(id),
                    Headgear,
                    Mesh3d(mesh),
                    MeshMaterial3d(materials.add(finish)),
                    Pickable::IGNORE,
                ));
            }
        }
        commands.entity(skin.body).insert(ChildOf(id));
        for &joint in &skin.joints {
            commands
                .entity(joint)
                .insert((ChildOf(id), Transform::IDENTITY));
        }
        let shadows = worker.floor.map(|_| {
            std::array::from_fn(|_| {
                let stamp = shade.spawn(&mut commands);
                commands.entity(stamp).insert(ChildOf(id));
                stamp
            })
        });
        commands.entity(id).insert(Body(skin, shadows));
    }
}

fn reach(arm: usize, contact: Contact, bind: &[Vec3; N], joints: &mut [Transform; N]) {
    let (side, k) = if arm == 13 { (1., 24) } else { (-1., 26) };
    let upper = bind[arm + 1] - bind[arm];
    let lower = bind[arm + 2] - bind[arm + 1];
    let rest = bind[k] - bind[arm + 2];
    let q = palm_frame(contact.along.normalize(), contact.inside.normalize())
        * palm_frame(rest, -side * Vec3::X).inverse();
    let target = contact.at - q * rest;
    let mut shoulder = joints[arm].translation;
    let d = target - shoulder;
    let len = upper.length() + lower.length();
    let extension = (d - d.clamp_length_max(0.965 * len)).clamp_length_max(0.063);
    let clavicle = shoulder - joints[arm - 1].translation;
    joints[arm - 1].rotation = align(clavicle, clavicle + extension) * joints[arm - 1].rotation;
    shoulder += extension;
    let wrist = shoulder + (target - shoulder).clamp_length_max(0.991 * len);
    let elbow = hinge(
        shoulder,
        wrist,
        vec3(side * 0.63, -0.83, -0.95),
        upper.length(),
        lower.length(),
    );
    joints[arm] = placed(shoulder, align(upper, elbow - shoulder));
    joints[arm + 1] = placed(elbow, align(lower, wrist - elbow));
    joints[arm + 2] = placed(wrist, q);
    rig::fingers(joints, bind, side, contact.grip);
}

fn solve(job: &Worker, skin: &Skin) -> [Transform; N] {
    let mut joints = if let Some(metres) = job.metres.filter(|_| !job.seated) {
        rig::pedestrian(job.look, skin, metres)
    } else {
        let mut motion = Motion::new(Vec3::ZERO, job.time);
        motion.working = job.lean;
        if job.seated {
            motion.cabin = Some(traffic::DriverSeat {
                hip: Vec3::ZERO,
                foot: [vec3(0.158, -0.494, 0.324), vec3(-0.159, -0.494, 0.315)],
                grips: [vec3(0.175, 0.31, 0.492), vec3(-0.175, 0.31, 0.492)],
                head_max: 1.036,
            });
        }
        motion.solve(Role::Cabin(job.look), &skin.bind).joints
    };
    // The cabin solver works in seat space. Place the whole skeleton
    // on the cushion before reaching for the desk in floor coordinates.
    if job.seated {
        for frame in &mut joints {
            frame.translation.y += 0.494;
        }
        if job.rise > 0. {
            let walk = rig::pedestrian(job.look, skin, job.metres.unwrap_or(0.));
            for (joint, end) in joints.iter_mut().zip(walk) {
                joint.translation = joint.translation.lerp(end.translation, job.rise);
                joint.rotation = joint.rotation.slerp(end.rotation, job.rise);
            }
            // Shoulders pass over the feet before the hips leave the cushion.
            // Hands and neck are solved below, from this shifted torso.
            let transfer = (std::f32::consts::PI * job.rise).sin();
            let roll = Quat::from_rotation_x(0.235 * transfer);
            let waist = joints[0].translation;
            joints[0].translation.y -= 0.031 * transfer;
            for j in &mut joints[9..] {
                j.translation =
                    waist + roll * (j.translation - waist) + vec3(0., -0.031, 0.018) * transfer;
                j.rotation = roll * j.rotation;
            }
        }
    }
    // The hips absorb the landing. Never lower the soles underneath the floor.
    let dip = if job.seated {
        0.031 * (std::f32::consts::PI * job.rise).sin()
    } else {
        job.landing
    };
    if job.landing > 0. {
        joints[0].translation.y -= dip;
        for j in &mut joints[9..] {
            j.translation.y -= dip;
        }
    }
    if dip > 0. {
        for hip in [1, 5] {
            let bind = &skin.bind;
            let thigh = bind[hip + 1] - bind[hip];
            let shin = bind[hip + 2] - bind[hip + 1];
            joints[hip].translation.y -= dip;
            let pelvis = joints[hip].translation;
            let ankle = joints[hip + 2].translation;
            let knee = hinge(pelvis, ankle, Vec3::Z, thigh.length(), shin.length());
            joints[hip] = placed(pelvis, align(thigh, knee - pelvis));
            joints[hip + 1] = placed(knee, align(shin, ankle - knee));
        }
    }
    if let Some(mark) = job.feet {
        // Stagger the boots for leverage. Flex the knees as the socket
        // travels below the axle. The floor mark itself never follows it.
        let squat = 0.024 + 0.224 * job.lean.powi(2);
        for j in &mut joints {
            j.translation += vec3(0., -squat, -squat * 0.296);
        }
        for (i, side) in [(1, 1.), (5, -1.)] {
            let bind = &skin.bind;
            let thigh = bind[i + 1] - bind[i];
            let shin = bind[i + 2] - bind[i + 1];
            let hip = joints[i].translation;
            let foot = mark.transform_point(bind[i + 2] + vec3(0.076 * side, 0., -0.074 * side));
            let axis = mark.rotation * Quat::from_rotation_y(side * 0.215);
            let knee = hinge(hip, foot, axis * Vec3::Z, thigh.length(), shin.length());
            joints[i] = placed(hip, align(thigh, knee - hip));
            joints[i + 1] = placed(knee, align(shin, foot - knee));
            joints[i + 2] = placed(foot, axis);
            joints[i + 3] = placed(foot + axis * (bind[i + 3] - bind[i + 2]), axis);
        }
    }
    let neck = joints[17].translation;
    let look = Quat::from_euler(EulerRot::YXZ, job.gaze.x, job.gaze.y, 0.);
    for i in 17..20 {
        joints[i] = placed(neck + look * (skin.bind[i] - skin.bind[17]), look);
    }
    for (arm, contact) in [13, 21].into_iter().zip(job.hands) {
        if let Some(target) = contact {
            reach(arm, target, &skin.bind, &mut joints);
        }
    }
    hands::articulate(&mut joints, &skin.bind, Transform::IDENTITY, None, None);
    joints
}

#[cfg(test)]
impl Worker {
    pub(in crate::live) fn contact_test(look: u8) -> impl Fn(&Worker) -> ([Vec3; 2], [f32; 2]) {
        let skin = handling::skin(look);
        move |job| {
            let joints = solve(job, &skin);
            let feet = [3, 7].map(|i| joints[i].translation);
            let errors = std::array::from_fn(|i| {
                job.hands[i].map_or(0., |hand| hand.at.distance(joints[[24, 26][i]].translation))
            });
            (feet, errors)
        }
    }
}

type NeedsPose = Or<(Changed<Worker>, Added<Body>)>;

fn pose(
    jobs: Query<
        (
            &Worker,
            &Body,
            &Children,
            Option<&crate::live::handling::Demonstration>,
        ),
        NeedsPose,
    >,
    mut parts: Query<&mut Transform>,
    headgear: Query<(), With<Headgear>>,
) {
    for (work, body, children, demo) in &jobs {
        let skin = &body.0;
        let palette = if let Some(frame) = demo.and_then(|s| s.frame.as_ref()) {
            let motion = Motion::new(frame.root.translation, work.time);
            let mut customer = handling::visit(
                skin,
                work.look,
                frame.root,
                &motion,
                frame.action,
                |_| None,
                |_| 0.,
            );
            hands::articulate(
                &mut customer.joints,
                &skin.bind,
                frame.root,
                Some(frame),
                None,
            );
            customer.joints
        } else if let Some((steer, lift)) = work.sled {
            let mut motion = Motion::new(Vec3::ZERO, work.time);
            motion.helmet = true;
            motion.steering = steer;
            motion.unweight = lift;
            let mut rider = motion.solve(work.role(), &skin.bind);
            hands::articulate(
                &mut rider.joints,
                &skin.bind,
                Transform::IDENTITY,
                None,
                Some(hands::Held::Steering(1.)),
            );
            rider.joints
        } else {
            solve(work, skin)
        };
        if let (Some(stamps), Some(y)) = (body.1, work.floor) {
            let feet = rig::shade(
                Role::Cabin(work.look),
                &palette,
                Transform::IDENTITY,
                |_| y,
                0.006,
            );
            for (id, frame) in stamps.into_iter().zip(feet) {
                if let Ok(mut t) = parts.get_mut(id) {
                    t.set_if_neq(frame);
                }
            }
        }
        for child in children.iter() {
            if headgear.contains(child)
                && let Ok(mut prop) = parts.get_mut(child)
            {
                let head = if work.sled.is_some() {
                    helmet_fit(work.role(), palette[17])
                } else {
                    palette[17]
                };
                prop.set_if_neq(head);
            }
        }
        for (bone, &frame) in skin.joints.iter().zip(&palette) {
            if let Ok(mut t) = parts.get_mut(*bone) {
                t.set_if_neq(frame);
            }
        }
    }
}
